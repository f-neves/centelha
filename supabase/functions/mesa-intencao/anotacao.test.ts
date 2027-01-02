// A anotação do Mestre na peça (`?acao=anotacao`) e o aviso quando um jogador
// esbarra nela, contra o Postgres de teste com todas as migrações do Grid.
//
//  * a leitura do texto (`lerAnotacao`): o que vale, o que apaga e o que não vale;
//  * só o Mestre do combate anota; o resto recebe o 404 do combate que não existe;
//  * a partida das fixtures até a rota que esbarra: o aviso vem na resposta, na
//    repetição da rede e no que o Mestre lê, e em nada do que o jogador alcança;
//  * vários `esbarrou` numa resposta só (o fechamento do Tick), e a partida inteira;
//  * o papel que não é o do Mestre não recebe aviso, e a falha da leitura dos
//    avisos não vira erro de uma intenção que já está gravada.

import { ErroBanco } from "./banco.ts";
import { intencao, lerAnotacao } from "./nucleo.ts";
import type { Banco } from "./tipos.ts";
import {
  assert,
  assertEquals,
  chamar,
  criarDeps,
  FIXTURES,
  jwtUsuario,
  lerFixture,
  MESA_URL,
  novaMesa,
  restOk,
  rpcComo,
  servir,
  U,
} from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const CANARIO = "CANARIO-ANOTACAO: ataca quem encostar";
const BATIDA = "43-rota-que-esbarra.json";
const PASSOS = [...Deno.readDirSync(new URL("cenario/", FIXTURES))].map((e) => e.name)
  .filter((n) => n.endsWith(".json")).sort();

Deno.test("a anotação: o que vale, o que apaga e o que não vale", () => {
  assertEquals(lerAnotacao("Ataca.\n\tDepois foge."), { texto: "Ataca.\n\tDepois foge." });
  assertEquals(lerAnotacao(" x "), { texto: " x " });
  // O teto conta letras, não unidades de UTF-16.
  assertEquals(lerAnotacao("🐺".repeat(2000)), { texto: "🐺".repeat(2000) });
  for (const vazia of ["", " ", "\n\t "]) assertEquals(lerAnotacao(vazia), { texto: null });
  for (const ruim of ["x".repeat(2001), "a\rb", "a\u0000b", "a\u007fb", "a\u0085b"]) {
    assertEquals(typeof lerAnotacao(ruim), "string", JSON.stringify(ruim.slice(0, 10)));
  }
});

async function abrir(url: string, jwt: string): Promise<string> {
  const { mesa, mapa } = await novaMesa();
  const r = await chamar(url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(r.status, 201);
  return r.corpo.combate;
}

const doMestre = async (combate: string) => (await rpcComo(U.mestre, "grid_anotacoes_do_mestre", { p_combate: combate })).corpo;

Deno.test("só o Mestre do combate anota; troca, apaga, e o pedido é conferido antes do banco", async () => {
  const s = servir(criarDeps());
  try {
    const jwt = await jwtUsuario(U.mestre);
    const combate = await abrir(s.url, jwt);
    const p = (peca: string, c = combate) => ({ acao: "anotacao", combate: c, peca });
    assertEquals((await chamar(s.url, null, p("3"), "x")).status, 401);
    for (const sub of [U.jogador, U.mestre2, U.fora]) {
      const r = await chamar(s.url, await jwtUsuario(sub), p("3"), "x");
      assertEquals([r.status, r.corpo], [404, { erro: "combate_inexistente" }], sub);
    }
    const fantasma = await chamar(s.url, jwt, p("3", crypto.randomUUID()), "x");
    assertEquals([fantasma.status, fantasma.corpo], [404, { erro: "combate_inexistente" }]);
    for (const peca of ["", "-1", "1.5", "01", "4294967296"]) {
      assertEquals((await chamar(s.url, jwt, p(peca), "x")).status, 400, `peça ${peca}`);
    }
    const longa = await chamar(s.url, jwt, p("3"), "x".repeat(2001));
    assertEquals([longa.status, longa.corpo.erro, typeof longa.corpo.frase], [400, "anotacao_invalida", "string"]);
    assertEquals((await chamar(s.url, jwt, p("3"), new Uint8Array([0xff, 0xfe]))).corpo, { erro: "utf8_invalido" });
    const enorme = await chamar(s.url, jwt, p("3"), "x".repeat(9 * 1024));
    assertEquals([enorme.status, enorme.corpo], [413, { erro: "anotacao_grande" }]);
    assertEquals(await doMestre(combate), [], "nenhuma recusa gravou");

    // O maior texto que vale passa pelo teto do corpo.
    const maior = await chamar(s.url, jwt, p("3"), "🐺".repeat(2000));
    assertEquals([maior.status, maior.corpo], [200, { ok: true }]);
    assertEquals((await chamar(s.url, jwt, p("3"), "Ataca.\nDepois foge.")).status, 200);
    assertEquals((await chamar(s.url, jwt, p("4"), "outra")).status, 200);
    assertEquals(await doMestre(combate), [{ peca: 3, texto: "Ataca.\nDepois foge." }, { peca: 4, texto: "outra" }]);
    assertEquals((await chamar(s.url, jwt, p("4"), "")).corpo, { ok: true });
    assertEquals(await doMestre(combate), [{ peca: 3, texto: "Ataca.\nDepois foge." }], "o corpo vazio apaga");

    // O teto de 1.024, com o código dele (e não o das aparências).
    const linhas = Array.from({ length: 1023 }, (_, i) => ({ combate_id: combate, peca: 1000 + i, texto: "n", desde_seq: 0 }));
    await restOk("/grid_anotacao", { method: "POST", body: JSON.stringify(linhas) });
    const nova = await chamar(s.url, jwt, p("9000"), "x");
    assertEquals([nova.status, nova.corpo], [413, { erro: "anotacoes_demais" }]);
    assertEquals((await chamar(s.url, jwt, p("3"), "ainda vale")).status, 200);
  } finally {
    await s.parar();
  }
});

/** A partida das fixtures até antes do passo que esbarra, com a peça em que ele esbarra anotada (se `texto`). */
async function ateABatida(texto: string | null) {
  const deps = criarDeps();
  const s = servir(deps);
  const jwt = await jwtUsuario(U.mestre);
  const combate = await abrir(s.url, jwt);
  for (const nome of PASSOS) {
    if (nome === BATIDA) break;
    const d = lerFixture(`cenario/${nome}`);
    if (d.chamada !== "intencao" && d.chamada !== "desfazer") continue;
    const r = await intencao(deps.nucleo, U.mestre, { combate, id: crypto.randomUUID(), texto: JSON.stringify(d.intencao) }, d.papel);
    assertEquals(r.status, 200, `${nome}: ${JSON.stringify(r.corpo)}`);
    assert(!("avisos" in (r.corpo as object)), nome);
  }
  const d = lerFixture(`cenario/${BATIDA}`);
  const esbarrou = d.resposta.eventos.find((e: any) => e.tipo === "esbarrou");
  const peca = esbarrou.em.peca as number;
  if (texto !== null) {
    const r = await chamar(s.url, jwt, { acao: "anotacao", combate, peca: String(peca) }, texto);
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
  }
  /** O passo que esbarra: a intenção é do jogador (o papel do motor), pelo núcleo. */
  const bater = async (id: string, banco: Banco = deps.nucleo.banco) => {
    const r = await intencao({ ...deps.nucleo, banco }, U.mestre, { combate, id, texto: JSON.stringify(d.intencao) }, d.papel);
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
    return r.corpo as any;
  };
  return { deps, combate, bater, peca, seq: esbarrou.seq as number, parar: s.parar };
}

Deno.test("o esbarrou numa peça anotada avisa o Mestre, na resposta, na repetição e na leitura; o jogador nada vê", dentro, async () => {
  const c = await ateABatida(CANARIO);
  try {
    const id = crypto.randomUUID();
    const r = await c.bater(id);
    const avisos = [{ seq: c.seq, peca: c.peca, texto: CANARIO }];
    assertEquals(r.eventos.at(-1).tipo, "esbarrou");
    assertEquals(r.eventos.at(-1).seq, c.seq);
    assertEquals(r.avisos, avisos);
    // A repetição da rede (sem o motor) traz o mesmo.
    const rep = await c.bater(id);
    assertEquals([rep.seq, rep.avisos], [r.seq, avisos]);
    // O que o Mestre lê: a página de eventos com os avisos, e o evento gravado sem o texto.
    const lido = await rpcComo(U.mestre, "grid_eventos_com_avisos", { p_combate: c.combate, p_seq: 0 });
    assertEquals([lido.status, lido.corpo.avisos], [200, avisos]);
    assert(!JSON.stringify(lido.corpo.eventos).includes("CANARIO"), "o evento gravado não leva a anotação");
    // O jogador: nem na vista, nem nos lotes, nem no canal, nem nas leituras do Mestre.
    const tudo = [
      await rpcComo(U.jogador, "grid_visao_jogador", { p_combate: c.combate }),
      await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 }),
      await restOk("/rpc/teste_canal", { method: "POST", body: JSON.stringify({ p_combate: c.combate }) }),
    ];
    for (const nome of ["grid_anotacoes_do_mestre", "grid_eventos_com_avisos"]) {
      const args = (combate: string) => nome === "grid_anotacoes_do_mestre" ? { p_combate: combate } : { p_combate: combate, p_seq: 0 };
      const x = await rpcComo(U.jogador, nome, args(c.combate));
      const f = await rpcComo(U.jogador, nome, args(crypto.randomUUID()));
      assertEquals([x.status, x.corpo], [f.status, f.corpo], nome);
      tudo.push(x);
    }
    assert(!JSON.stringify(tudo).includes("CANARIO"), "a anotação chegou ao jogador");
  } finally {
    await c.parar();
  }
});

Deno.test("o fechamento do Tick com vários esbarrou: um aviso por batida em peça anotada, em ordem, na resposta ao Mestre", dentro, async () => {
  // O motor só devolve o que o teste manda (o Tick do Mestre que para várias peças): aqui se prova o cruzamento.
  const deps = criarDeps();
  const real = deps.nucleo.motor;
  const bateu = (peca: number, em: unknown) => ({ v: 2, tipo: "esbarrou", peca, em, pos: [250, 380] });
  const eventos = [
    { v: 1, tipo: "tick" },
    bateu(1, { peca: 4 }),
    bateu(2, { peca: 9 }), // sem anotação
    bateu(3, { peca: 7 }),
    bateu(5, { muro: 4 }), // porta: o número é de outro mundo
    bateu(6, { peca: 4 }), // a segunda batida na mesma peça
  ];
  let estadoDado = "";
  deps.nucleo.motor = {
    ...real,
    novo_combate: (m, sistema) => (estadoDado = real.novo_combate(m, sistema)),
    intencao_vista: () => {
      const { hash, instantaneo } = JSON.parse(estadoDado);
      return JSON.stringify({ eventos: eventos.map((e, i) => ({ ...e, seq: i + 1 })), hash, instantaneo });
    },
    filtrar: () => '{"lote":null,"vista":null,"hash_visao":null}',
  };
  const s = servir(deps);
  try {
    const jwt = await jwtUsuario(U.mestre);
    const combate = await abrir(s.url, jwt);
    for (const [peca, texto] of [["4", "morde"], ["7", "grita"], ["8", "ninguém bateu"]]) {
      assertEquals((await chamar(s.url, jwt, { acao: "anotacao", combate, peca }, texto)).status, 200);
    }
    const avisos = [
      { seq: 2, peca: 4, texto: "morde" },
      { seq: 4, peca: 7, texto: "grita" },
      { seq: 6, peca: 4, texto: "morde" },
    ];
    const p = { acao: "intencao", combate, id: crypto.randomUUID() };
    for (const vez of ["a gravação", "a repetição"]) {
      const r = await chamar(s.url, jwt, p, "{}");
      assertEquals([r.status, r.corpo.eventos.length, r.corpo.avisos], [200, 6, avisos], vez);
    }
    const lido = await rpcComo(U.mestre, "grid_eventos_com_avisos", { p_combate: combate, p_seq: 2 });
    assertEquals(lido.corpo.avisos, avisos.slice(1), "a leitura a partir do 2 traz só os avisos da página");
  } finally {
    await s.parar();
  }
});

Deno.test("a partida INTEIRA das fixtures, com o motor de verdade: todo esbarrou em peça anotada vira aviso, e só ele", dentro, async () => {
  const deps = criarDeps();
  const s = servir(deps);
  try {
    const jwt = await jwtUsuario(U.mestre);
    const combate = await abrir(s.url, jwt);
    let comAviso = 0;
    for (const nome of PASSOS) {
      const d = lerFixture(`cenario/${nome}`);
      if (d.chamada !== "intencao" && d.chamada !== "desfazer") continue;
      // As peças em que este passo esbarra ganham a anotação logo antes dele.
      const batidas = (d.resposta.eventos ?? []).filter((e: any) => e.tipo === "esbarrou" && e.em.peca !== undefined);
      for (const e of batidas) {
        const r = await chamar(s.url, jwt, { acao: "anotacao", combate, peca: String(e.em.peca) }, `peça ${e.em.peca}`);
        assertEquals(r.status, 200, nome);
      }
      const r = await intencao(deps.nucleo, U.mestre, { combate, id: crypto.randomUUID(), texto: JSON.stringify(d.intencao) }, d.papel);
      assertEquals(r.status, 200, nome);
      const avisos = batidas.map((e: any) => ({ seq: e.seq, peca: e.em.peca, texto: `peça ${e.em.peca}` }));
      assertEquals((r.corpo as any).avisos, avisos.length > 0 ? avisos : undefined, nome);
      if (avisos.length > 0) comAviso++;
    }
    assert(comAviso >= 1, "nenhum passo das fixtures esbarra numa peça");
  } finally {
    await s.parar();
  }
});

Deno.test("sem anotação, a resposta do esbarrou é a de sempre", dentro, async () => {
  const c = await ateABatida(null);
  try {
    assertEquals(Object.keys(await c.bater(crypto.randomUUID())).sort(), ["eventos", "hash", "seq"]);
  } finally {
    await c.parar();
  }
});

Deno.test("o papel que não é o do Mestre não recebe aviso, e a falha da leitura dos avisos não derruba a intenção gravada", dentro, async () => {
  const c = await ateABatida(CANARIO);
  const original = console.error;
  const linhas: string[] = [];
  console.error = (...a: unknown[]) => void linhas.push(a.map(String).join(" "));
  try {
    const real = c.deps.nucleo.banco;
    const id = crypto.randomUUID();
    let pedidos = 0;
    // O papel que o banco dá a um jogador, na gravação e na repetição: nem pergunta pelos avisos.
    const deJogador: Banco = {
      ...real,
      carregar: async (combate, u, i) => {
        const r = await real.carregar(combate, u, i);
        return r && { ...r, papel: "jogador:7" };
      },
      avisos: (...a) => {
        pedidos++;
        return real.avisos(...a);
      },
    };
    for (let k = 0; k < 2; k++) {
      const r = await c.bater(id, deJogador);
      assertEquals(r.eventos.at(-1).tipo, "esbarrou");
      assert(!("avisos" in r));
    }
    assertEquals(pedidos, 0);
    // A leitura que falha: 200, com os eventos e `avisos` nulo; o log só tem o código.
    for (const falha of [new ErroBanco(503, "rede", "segredo"), new SyntaxError("segredo")]) {
      const r = await c.bater(id, { ...real, avisos: () => Promise.reject(falha) });
      assertEquals([r.eventos.length > 0, r.avisos], [true, null]);
    }
    assertEquals(linhas, ["mesa-intencao: avisos rede", "mesa-intencao: avisos resposta_torta"]);
  } finally {
    console.error = original;
    await c.parar();
  }
});
