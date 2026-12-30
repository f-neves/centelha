// Os objetos do mapa (`MESA_OBJETOS`), na função `mesa-intencao`, contra o Postgres de teste, com o WebAssembly de
// `cargo xtask mesa`.
//
//  * com a chave desligada, nenhum combate nasce no mapa da versão 6, e nenhum gesto grava o instantâneo da versão 5, também com
//    o `MESA_CHAO` ligado, como na produção; o combate que já tem objeto segue;
//  * o `cenario-objetos` inteiro no banco: o evento, o instantâneo e a vista das fixtures, o desfazer e o refazer;
//  * o objeto que o grupo não vê não muda nada do que o jogador recebe: a abertura (com a vista, o hash dela, o mapa e a
//    sequência), os lotes, o canal e as respostas, byte a byte, com ele, sem ele, e com o Mestre mexendo nele;
//  * o que mudou longe da vista segue na memória como o grupo o viu, e nada sai;
//  * a conta de `combates_com_objetos.sql` acha o combate que a função de antes não lê, também depois de o objeto sair;
//  * o que o jogador lê nunca traz o peso, a Absorção, a Vida nem o material.

import { OBJETOS_DESLIGADOS } from "./nucleo.ts";
import { cena, CHAVE, PECA_1, virar } from "./teste_cena.ts";
import { assert, assertEquals, chamar, criarDeps, estado, FIXTURES, jwtUsuario, lerFixture, MAPA_TEXTO, MESA_URL, motor, novaMesa, rpcComo, servir, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
/** A função montada tem a chave do ambiente com que subiu. */
const MONTADA = Deno.env.get("MESA_OBJETOS") === "1";
const LIGADA = { objetos: true };
const PASTA = "cenario-objetos";
const PASSOS = [...Deno.readDirSync(new URL(`${PASTA}/`, FIXTURES))].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
const COM_OBJETOS = Deno.readTextFileSync(new URL("mapa-objetos.json", FIXTURES));
const NUMERO: number = JSON.parse(motor.numero(CHAVE, "jogadores", 1)).numero;
/** A versão do instantâneo: o byte depois de `CGB`. */
const versao = (b64: string) => atob(b64).charCodeAt(3);
const CADEIRA = lerFixture("intencoes/por-objeto.json");
const DO_MESTRE = ["peso", "absorcao", "resta", "ferida", "posto", "giro", "mesa-de-carvalho", "ajustar_objeto"];

type Cena = Awaited<ReturnType<typeof cena>>;

/** Tudo o que o jogador lê, sem o que é sorteado: a abertura, os lotes, o canal e o mapa pedido à parte. */
async function lido(c: Cena): Promise<string> {
  const { abriu, lotes, canal } = await c.jogador();
  const doJogador = (await rpcComo(U.jogador, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: 0, p_nseq: 0, p_mseq: 0 })).corpo;
  assert(doJogador.mapa?.t, "o mapa pedido à parte vem");
  const mensagens = canal.map((m: any) => [m.evento, { ...m.payload, id: null }]);
  return JSON.stringify([abriu, lotes, doJogador, mensagens]).replaceAll(c.combate, "este").replaceAll("\\", "");
}

const retangulo = (x: number, y: number, w: number, h: number) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
/** O mapa das fixtures, na versão 6, com estes objetos; sem nenhum, o texto de sempre. */
function mapaCom(objetos: unknown[]): string {
  return objetos.length === 0 ? MAPA_TEXTO : JSON.stringify({ ...JSON.parse(MAPA_TEXTO), version: 6, objetos });
}
const ajustar = (objeto: number, centro: number[], resta: number | null = null) => ({ v: 2, tipo: "ajustar_objeto", objeto, centro, giro: [1, 0], tombado: null, resta });
const porta = (acao: string) => ({ v: 1, tipo: "porta", peca: null, muro: 1, acao });
const vai = (destino: number[]) => ({ v: 1, tipo: "reposicionar", peca: 1, destino });

Deno.test("com a chave desligada, não nasce combate no mapa com objetos, e pôr ou golpear um objeto é recusado sem gravar nada", { ignore: MONTADA }, async () => {
  const s = servir(criarDeps());
  try {
    const jwt = await jwtUsuario(U.mestre);
    // o motor aceita um BOM no começo do mapa, e a chave também
    for (const texto of [COM_OBJETOS, `\uFEFF${COM_OBJETOS}`]) {
      const { mesa, mapa } = await novaMesa(texto);
      const r = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
      assertEquals([r.status, r.corpo], [200, OBJETOS_DESLIGADOS]);
      assertEquals(await sql(`select 1 from public.grid_combate where mesa_id = '${mesa}'`), []);
    }
    const { mesa, mapa } = await novaMesa(`\uFEFF${MAPA_TEXTO}`);
    const r = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
    assertEquals([r.status, typeof r.corpo.combate], [201, "string"], r.texto);
  } finally {
    await s.parar();
  }
  const c = await cena();
  try {
    await c.faz(PECA_1);
    // a função montada tem a chave do chão com que subiu: esta prova vale com ela ligada e desligada
    if (MESA_URL) assertEquals("chao" in JSON.parse((await c.jogador()).abriu.vista), Deno.env.get("MESA_CHAO") === "1");
    const antes = [await estado(c.combate), await lido(c)];
    assertEquals(await c.tenta(CADEIRA), OBJETOS_DESLIGADOS);
    assertEquals([await estado(c.combate), await lido(c)], antes);
    // o golpe no objeto que não há é recusado pelo motor, ao Mestre e ao jogador
    const golpe = lerFixture("intencoes/golpear-objeto.json");
    assertEquals((await c.tenta({ ...golpe, peca: 1 })).recusa, "objeto_fora_da_vista");
    const doJogador = await c.pede({ ...golpe, peca: NUMERO }, undefined, await jwtUsuario(U.jogador), "jogada");
    assertEquals([doJogador.status, doJogador.corpo.recusa], [200, "objeto_fora_da_vista"], doJogador.texto);
    assertEquals([await estado(c.combate), await lido(c)], antes);
    await c.faz(virar(1, [0, 1]));
    assertEquals(versao((await estado(c.combate)).instantaneo), 3);
  } finally {
    await c.parar();
  }
});

Deno.test("com a chave ligada, o combate nasce no mapa com objetos e o Mestre põe mais um", { ignore: !!MESA_URL && !MONTADA }, async () => {
  const c = await cena(LIGADA, COM_OBJETOS);
  try {
    assertEquals(versao((await estado(c.combate)).instantaneo), 3);
    await c.faz(CADEIRA);
    assertEquals(versao((await estado(c.combate)).instantaneo), 5);
  } finally {
    await c.parar();
  }
});

Deno.test("a chave desligada depois não para o combate que já tem objeto, no mapa ou posto pelo Mestre", dentro, async () => {
  const casos: [string, unknown[]][] = [
    [MAPA_TEXTO, [CADEIRA]],
    [COM_OBJETOS, []],
  ];
  for (const [mapa, antes] of casos) {
    const c = await cena(LIGADA, mapa);
    try {
      for (const i of antes) await c.faz(i);
      c.deps.nucleo.config = { ...c.deps.nucleo.config, objetos: false };
      await c.faz({ ...CADEIRA, corpo: { ...CADEIRA.corpo, pontos: retangulo(60, 800, 45, 45) } });
      assertEquals(versao((await estado(c.combate)).instantaneo), 5);
    } finally {
      await c.parar();
    }
  }
});

Deno.test("o cenário dos objetos inteiro, no banco: os eventos, a versão 5 do instantâneo e a vista", dentro, async () => {
  const c = await cena(LIGADA, COM_OBJETOS);
  try {
    const j7 = await jwtUsuario(U.jogador);
    const versoes = new Set<number>();
    assertEquals((await estado(c.combate)).instantaneo, lerFixture(`${PASTA}/${PASSOS[0]}`).resposta.instantaneo);
    for (const nome of PASSOS.slice(1)) {
      const d = lerFixture(`${PASTA}/${nome}`);
      const antes = await lido(c), tinha = await estado(c.combate);
      if (d.chamada === "vista") {
        assertEquals((await c.jogador()).abriu.vista, JSON.stringify(d.resposta.vista), nome);
        continue;
      }
      if (d.papel !== "mestre") {
        const r = await c.pede({ ...d.intencao, peca: NUMERO }, undefined, j7, "jogada");
        assert(r.corpo?.ok !== true, `${nome}: ${r.texto}`);
      } else {
        const r = await c.tenta(d.intencao);
        if (d.resposta.recusa) assertEquals(r, { recusa: d.resposta.recusa, frase: d.resposta.frase }, nome);
        else assertEquals([r.eventos, r.hash], [d.resposta.eventos, d.resposta.hash], nome);
      }
      const e = await estado(c.combate);
      if (d.resposta.recusa) {
        assertEquals([e, await lido(c)], [tinha, antes], `${nome}: a recusa não grava nem manda nada`);
        continue;
      }
      assertEquals([e.hash, e.instantaneo], [d.resposta.hash, d.resposta.instantaneo], nome);
      versoes.add(versao(e.instantaneo));
      if (nome.startsWith("07-")) assertEquals(await lido(c), antes, "o que ninguém vê não manda nada ao jogador");
    }
    assertEquals([...versoes].sort(), [3, 5]);
    const fim = await lido(c);
    assert(fim.includes('"tipo":"barril"'), "o barril à vista chega a ele");
    for (const x of DO_MESTRE) assert(!fim.includes(`"${x}"`), `o jogador leu ${x}`);
  } finally {
    await c.parar();
  }
});

Deno.test("o golpe no objeto, no banco: o do jogador e o do Mestre dão o das fixtures, e o jogador não lê os números", dentro, async () => {
  const pasta = "cenario-objetos-golpe";
  const passos = [...Deno.readDirSync(new URL(`${pasta}/`, FIXTURES))].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
  const c = await cena(LIGADA, COM_OBJETOS);
  try {
    const j7 = await jwtUsuario(U.jogador);
    for (const nome of passos.slice(1)) {
      const d = lerFixture(`${pasta}/${nome}`);
      if (d.chamada === "vista") {
        const { objetos } = JSON.parse((await c.jogador()).abriu.vista);
        assertEquals(objetos, d.resposta.vista.objetos, nome);
        continue;
      }
      const antes = await estado(c.combate);
      if (d.papel === "mestre") {
        const r = await c.tenta(d.intencao);
        assertEquals([r.eventos, r.hash], [d.resposta.eventos, d.resposta.hash], nome);
        continue;
      }
      const r = await c.pede({ ...d.intencao, peca: NUMERO }, undefined, j7, "jogada");
      if (d.resposta.recusa) {
        assertEquals([r.status, r.corpo.recusa, await estado(c.combate)], [200, d.resposta.recusa, antes], nome);
      } else {
        assertEquals([r.status, r.texto], [200, '{"ok":true}'], nome);
        assertEquals((await estado(c.combate)).instantaneo, d.resposta.instantaneo, nome);
      }
    }
    const fim = await lido(c);
    for (const x of [...DO_MESTRE, "objeto_golpeado", "bonus", "arma", "machado"]) assert(!fim.includes(`"${x}"`), `o jogador leu ${x}`);
  } finally {
    await c.parar();
  }
});

/** O canto que não se vê de (300, 200), nem com a porta 1 aberta, e o que o Mestre põe lá. */
const NO_CANTO = { tipo: "estante", pontos: retangulo(800, 40, 120, 40), altura: 200 };
const BARRIL = { tipo: "barril", pontos: retangulo(680, 420, 60, 60), altura: 90 };

Deno.test("o objeto que o grupo não vê não muda nada do que o jogador recebe, com ele, sem ele, e com o Mestre mexendo nele", dentro, async () => {
  const jogar = async (objetos: unknown[], doMestre: unknown[]) => {
    const c = await cena(LIGADA, mapaCom(objetos));
    const j7 = await jwtUsuario(U.jogador);
    const joga = async (i: unknown) => {
      await sql(`update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp() where mesa_id = '${c.mesa}'`);
      const r = await chamar(c.url, j7, { acao: "jogada", combate: c.combate, id: crypto.randomUUID() }, JSON.stringify(i));
      return [r.status, r.texto, r.texto.length];
    };
    try {
      const recebeu = [await lido(c)];
      const passo = async (f: () => Promise<unknown>) => recebeu.push(JSON.stringify(await f()), await lido(c));
      await c.faz(PECA_1);
      for (const i of doMestre) {
        const antes = await lido(c);
        await c.faz(i);
        assertEquals(await lido(c), antes, `${JSON.stringify(i)}: nada sai`);
      }
      await passo(() => joga({ v: 1, tipo: "virar", peca: NUMERO, direcao: [1, 0] }));
      await passo(() => c.faz(porta("abrir")).then(() => null));
      await passo(() => joga({ v: 1, tipo: "mover", peca: NUMERO, rota: [[300, 200], [350, 300]], visto: [300, 200] }));
      await c.faz({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 6 }] });
      await passo(() => c.faz({ v: 1, tipo: "fechar_tick" }).then(() => null));
      await passo(() => joga({ v: 1, tipo: "ordem", peca: NUMERO, ordem: { tipo: "caminho", pontos: [[350, 300], [400, 450]], passo: 250, salto: false } }));
      await passo(() => c.faz({ v: 1, tipo: "fechar_tick" }).then(() => null));
      // E a prova de que a diferença existe: quem vai até lá a vê.
      await c.faz(vai([750, 250]));
      return { recebeu, la: (await c.jogador()).abriu.vista as string };
    } finally {
      await c.parar();
    }
  };
  const sem = await jogar([], []);
  const casos: [string, unknown[], unknown[]][] = [
    ["um objeto no mapa", [NO_CANTO], []],
    ["outros números", [{ ...NO_CANTO, peso: 777, absorcao: 88, vida: 999 }], []],
    ["movido e quebrado", [NO_CANTO], [ajustar(0, [850, 100]), ajustar(0, [850, 100], 0)]],
    ["posto pelo Mestre", [], [{ v: 2, tipo: "por_objeto", corpo: NO_CANTO }]],
  ];
  for (const [nome, objetos, doMestre] of casos) {
    const com = await jogar(objetos, doMestre);
    assertEquals(com.recebeu, sem.recebeu, nome);
    assert(com.la.includes('"estante"') && !sem.la.includes('"estante"'), `${nome}: de perto, a estante aparece`);
  }
});

Deno.test("o que o Mestre muda longe da vista segue na memória como o grupo o viu, e nada sai", dentro, async () => {
  const jogar = async (doMestre: unknown[]) => {
    const c = await cena(LIGADA, mapaCom([BARRIL]));
    try {
      await c.faz(PECA_1);
      await c.faz(porta("abrir"));
      await c.faz(vai([440, 450]));
      assert((await c.jogador()).abriu.vista.includes('"barril"'), "da porta, o barril se vê");
      await c.faz(vai([300, 200]));
      await c.faz(porta("fechar"));
      const antes = await lido(c);
      assert(antes.includes('"lembrado":true'), "e fica na memória");
      for (const i of doMestre) {
        await c.faz(i);
        assertEquals(await lido(c), antes, JSON.stringify(i));
      }
      await c.faz(virar(1, [0, 1]));
      return await lido(c);
    } finally {
      await c.parar();
    }
  };
  const parado = await jogar([]);
  for (const g of [ajustar(0, [850, 850]), ajustar(0, [710, 450], 0), { v: 2, tipo: "tirar_objeto", objeto: 0 }]) {
    assertEquals(await jogar([g]), parado, JSON.stringify(g));
  }
});

Deno.test("a conta para voltar à função anterior acha o combate com objeto, também depois de ele sair, e não acha os outros", dentro, async () => {
  const conta = Deno.readTextFileSync(new URL("../../../../../supabase/tests/combates_com_objetos.sql", FIXTURES)).replace(/^--.*$/gm, "");
  const achados = async () => ((await sql(conta)) as { id: string; encerrado: boolean }[] | null ?? []).map((l) => l.id);
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    assert(!(await achados()).includes(c.combate), "sem objeto, fora da lista");
    await c.faz(CADEIRA);
    assert((await achados()).includes(c.combate), "com a cadeira, na lista");
    const golpe = { v: 2, tipo: "golpear_objeto", peca: 1, pontos: CADEIRA.corpo.pontos, dano: 4, bonus: 0, arma: "projetil", preco: null };
    assertEquals((await c.tenta(golpe)).eventos?.map((e: any) => e.tipo), ["objeto_golpeado"]);
    await c.faz({ v: 2, tipo: "tirar_objeto", objeto: 0 });
    assertEquals(versao((await estado(c.combate)).instantaneo), 3);
    assert((await achados()).includes(c.combate), "o histórico ainda a traz");
    // e só pelo golpe, sem contar o evento dos gestos do Mestre
    const soGolpe = conta.replace("'objeto', ", "");
    assert(soGolpe !== conta, "a conta mudou de escrita");
    const linhas = (await sql(soGolpe)) as { id: string }[] | null ?? [];
    assert(linhas.some((l) => l.id === c.combate), "o golpe no histórico basta");
  } finally {
    await c.parar();
  }
  const m = await cena(LIGADA, COM_OBJETOS);
  try {
    assert((await achados()).includes(m.combate), "o mapa da versão 6, sem nada mexido");
  } finally {
    await m.parar();
  }
});
