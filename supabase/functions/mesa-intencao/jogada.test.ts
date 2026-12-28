// A intenção de um jogador (`?acao=jogada`) contra o Postgres de teste com todas as
// migrações do Grid, atrás de um PostgREST de verdade, com o WebAssembly da mesa.
//
//  * as fixtures `jogador/` do motor, na partida do cenário: o que sai ao jogador é o
//    `jogador` delas, byte a byte, e o estado gravado é o do cenário;
//  * quem entra: só a conta com papel `jogador` na mesa do combate; o papel e o N são
//    do banco, e nada do pedido os muda;
//  * dois jogadores ao mesmo tempo: nada se perde, e cada evento aponta quem o fez;
//  * a repetição da rede, o limite de pedidos e o conflito;
//  * o combate encerrado: nada se grava, com um 409 só, e a leitura e a repetição seguem;
//  * toda falha do servidor sai como `erro_do_servidor`, sem dizer qual;
//  * dois mundos: com peças do Mestre a mais, escondidas ou atrás de muro, a mesma
//    sequência de pedidos dá as mesmas respostas, o mesmo canal e a mesma leitura; e
//    nada do que é do Mestre aparece no que o jogador recebe.

import { ErroBanco } from "./banco.ts";
import { jogada, JOGADA_GRANDE } from "./jogada.ts";
import { EVENTOS_DEMAIS } from "./nucleo.ts";
import type { Banco, Carga, Motor } from "./tipos.ts";
import { comDono, INICIATIVA_DO_JOGADOR, lerPasso, mapaComQuarto, NA_PORTA_DO_CANTO, PASSOS_DO_MESTRE, porPecaDoJogador, textoDesfazer, textoOrdemAPorta, textoVirar } from "../../../tools/mesa-banco/passos.mjs";
import {
  assert,
  assertEquals,
  chamar,
  criarDeps,
  estado,
  FIXTURES,
  jwtUsuario,
  lerFixture,
  MESA_URL,
  motor,
  novaMesa,
  porComo,
  restOk,
  rpcComo,
  servir,
  sql,
  U,
} from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const listar = (pasta: string) =>
  [...Deno.readDirSync(new URL(`${pasta}/`, FIXTURES))].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
const PASSOS = listar("cenario");
const DE_JOGADOR = listar("jogador");
const CHAVE: string = lerFixture("lotes/00.json").chave;
const INEXISTENTE = { erro: "combate_inexistente" };
const FALHA = { erro: "erro_do_servidor" };

// ------------------------------------------------------------------ apoio

/** O número da peça na audiência dos jogadores, com a chave das fixtures. */
const au = (peca: number): number => JSON.parse(motor.numero(CHAVE, "jogadores", peca)).numero;

/** Troca a chave sorteada do combate pela das fixtures, para os números de peça serem os delas. */
const porChave = (combate: string) =>
  sql(`update public.grid_chave set chave = decode('${CHAVE}', 'hex') where combate_id = '${combate}'`);

/** Enche o limite de pedidos de todos na mesa. */
const encher = (mesa: string) =>
  sql(`update public.grid_jogador set fichas = 10, fichas_em = clock_timestamp() where mesa_id = '${mesa}'`);

/** O N de quem fez cada evento, em ordem de `seq` (nulo: o Mestre). */
async function quemFez(combate: string): Promise<(number | null)[]> {
  const l = await sql(`select j.n from public.grid_evento e left join public.grid_jogada j
    on j.combate_id = e.combate_id and e.seq between j.seq_de and j.seq_ate
    where e.combate_id = '${combate}' order by e.seq`) as { n: number | null }[];
  return l.map((x) => x.n);
}

interface Cena {
  url: string;
  deps: ReturnType<typeof criarDeps>;
  parar: () => Promise<void>;
  mesa: string;
  combate: string;
  jwt: { mestre: string; j7: string; j8: string };
  /** A intenção do Mestre, que tem de ser aceita. */
  mestre: (intencao: unknown) => Promise<any>;
  /** A jogada, com o que voltou. */
  joga: (jwt: string, intencao: unknown, id?: string) => ReturnType<typeof chamar>;
}

async function cena(opcoes: { banco?: Banco; config?: object; motor?: Partial<Motor>; jogador?: boolean; mapa?: string } = {}): Promise<Cena> {
  const deps = criarDeps(opcoes.config, opcoes.banco);
  if (opcoes.motor) deps.nucleo.motor = { ...deps.nucleo.motor, ...opcoes.motor };
  if (opcoes.jogador !== undefined) deps.jogador = opcoes.jogador;
  const s = servir(deps);
  const jwt = { mestre: await jwtUsuario(U.mestre), j7: await jwtUsuario(U.jogador), j8: await jwtUsuario(U.jogador2) };
  const { mesa, mapa } = await novaMesa(opcoes.mapa);
  const r = await chamar(s.url, jwt.mestre, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(r.status, 201, JSON.stringify(r.corpo));
  const combate = r.corpo.combate as string;
  await porChave(combate);
  const texto = (i: unknown) => typeof i === "string" ? i : JSON.stringify(i);
  return {
    url: s.url,
    deps,
    parar: s.parar,
    mesa,
    combate,
    jwt,
    mestre: async (intencao) => {
      const x = await chamar(s.url, jwt.mestre, { acao: "intencao", combate, id: crypto.randomUUID() }, texto(intencao));
      assert(x.status === 200 && x.corpo.eventos, `${texto(intencao)}: ${JSON.stringify(x.corpo)}`);
      return x.corpo;
    },
    joga: (quem, intencao, id = crypto.randomUUID()) =>
      chamar(s.url, quem, { acao: "jogada", combate, id }, texto(intencao)),
  };
}

/** Os passos do Mestre que põem a peça 1 (do 7) e a 2 (do 8). */
const PECA_1 = lerFixture("cenario/02-por-a-peca-1.json").intencao;
const PECA_2 = lerFixture("cenario/03-por-a-peca-2.json").intencao;
const PECA_3 = lerFixture("cenario/04-por-a-peca-3.json").intencao; // do Mestre, atrás do muro
const PECA_4 = lerFixture("cenario/30-por-escondida.json").intencao; // do Mestre, escondida em (300, 380)

const virar = (peca: number, i: number) => ({
  v: 1,
  tipo: "virar",
  peca: au(peca),
  direcao: [[-1, 1], [0, 1], [-1, 0], [0, -1]][i % 4],
});

/** O console.error da função, recolhido enquanto `f` roda. */
async function comErros(f: (linhas: string[]) => Promise<void>): Promise<void> {
  const original = console.error;
  const linhas: string[] = [];
  console.error = (...a: unknown[]) => void linhas.push(a.map(String).join(" "));
  try {
    await f(linhas);
  } finally {
    console.error = original;
  }
}

// --------------------------------------------------------------- as provas

Deno.test("a partida das fixtures com os jogadores pela porta deles: a resposta é o `jogador` da fixture, byte a byte", async () => {
  const c = await cena();
  try {
    const doCenario = DE_JOGADOR.filter((n) => /^\d\d-/.test(n));
    const avulsas = DE_JOGADOR.filter((n) => !/^\d\d-/.test(n));
    const feitas: string[] = [];
    const quem: (number | null)[] = [];
    for (const nome of PASSOS) {
      const d = lerFixture(`cenario/${nome}`);
      if (d.chamada !== "intencao" && d.chamada !== "desfazer") continue;
      const antes = await estado(c.combate);
      const doMestre = d.papel === "mestre";
      if (doMestre) {
        const r = await chamar(c.url, c.jwt.mestre, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() }, JSON.stringify(d.intencao));
        assertEquals(r.status, 200, nome);
      } else {
        const f = lerFixture(`jogador/${nome}`);
        assertEquals(f.papel, d.papel);
        await encher(c.mesa);
        const r = await c.joga(d.papel === "jogador:7" ? c.jwt.j7 : c.jwt.j8, f.intencao);
        assertEquals([r.status, r.texto], [200, JSON.stringify(f.resposta.jogador)], nome);
        feitas.push(nome);
      }
      const depois = await estado(c.combate);
      if (d.resposta.recusa !== undefined) assertEquals(depois, antes, `${nome}: a recusa não grava`);
      else {
        assertEquals([depois.hash, depois.instantaneo], [d.resposta.hash, d.resposta.instantaneo], nome);
        const n = doMestre ? null : Number(d.papel.slice(8));
        quem.push(...d.resposta.eventos.map(() => n));
      }
      if (!nome.startsWith("04-")) continue;
      // As fixtures avulsas são no estado depois do passo 4.
      for (const x of avulsas) {
        const f = lerFixture(`jogador/${x}`);
        if (f.papel === "mestre" || f.chave !== CHAVE) continue; // o banco nunca dá isso: ver a prova das falhas
        await encher(c.mesa);
        const r = await c.joga(c.jwt.j7, f.intencao_texto);
        if (f.resposta.recusa === "intencao_grande") assertEquals([r.status, r.corpo], [413, { erro: "intencao_grande" }], x);
        else assertEquals([r.status, r.texto], [200, JSON.stringify(f.resposta.jogador)], x);
        assertEquals(await estado(c.combate), depois, `${x}: não grava`);
        feitas.push(x);
      }
    }
    assertEquals(feitas.sort(), DE_JOGADOR.filter((n) => n !== "papel-do-mestre.json" && n !== "chave-invalida.json"));
    assert(doCenario.length >= 16 && avulsas.length >= 6, "as fixtures do jogador sumiram");
    assertEquals(await quemFez(c.combate), quem, "cada evento aponta quem o fez");
  } finally {
    await c.parar();
  }
});

Deno.test("quem entra: só o jogador da mesa; o resto recebe o 404 do combate que não existe, e o tamanho se corta antes de tudo", async () => {
  const c = await cena();
  try {
    await c.mestre(PECA_1);
    const antes = await estado(c.combate);
    const p = (combate = c.combate, id: string = crypto.randomUUID()) => ({ acao: "jogada", combate, id });
    const corpo = JSON.stringify(virar(1, 0));
    const grande = "x".repeat(8 * 1024 + 1);
    // O tamanho, antes do token.
    for (const jwt of [null, "torto", c.jwt.j7]) {
      const r = await chamar(c.url, jwt, p(), grande);
      assertEquals([r.status, r.corpo], [413, { erro: "intencao_grande" }]);
    }
    assertEquals((await chamar(c.url, null, p(), corpo)).corpo, { erro: "sem_jwt" });
    assertEquals((await chamar(c.url, "torto", p(), corpo)).corpo, { erro: "jwt_invalido" });
    assertEquals((await chamar(c.url, await jwtUsuario(U.jogador, { expira: 1 }), p(), corpo)).status, 401);
    for (const ruim of [p("x"), p(c.combate, "x"), { acao: "jogada", combate: c.combate }]) {
      const r = await chamar(c.url, c.jwt.j7, ruim as Record<string, string>, corpo);
      assertEquals([r.status, r.corpo], [400, { erro: "pedido_invalido" }]);
    }
    assertEquals((await chamar(c.url, c.jwt.j7, p(), new Uint8Array([0xff, 0xfe]))).corpo, { erro: "utf8_invalido" });
    // Os dois Mestres, quem é de fora, e o combate que não existe: o mesmo.
    const respostas = [await chamar(c.url, c.jwt.j7, p(crypto.randomUUID()), corpo)];
    for (const sub of [U.mestre, U.mestre2, U.fora]) respostas.push(await chamar(c.url, await jwtUsuario(sub), p(), corpo));
    for (const r of respostas) assertEquals([r.status, r.corpo], [404, INEXISTENTE]);
    assertEquals(await sql(`select n from public.grid_jogador where mesa_id = '${c.mesa}' order by n`), [{ n: 7 }, { n: 8 }]);
    // Quem sai da mesa perde a entrada na hora; quem volta tem o mesmo N.
    await sql(`delete from public.mesa_membros where mesa_id = '${c.mesa}' and user_id = '${U.jogador}'`);
    assertEquals((await c.joga(c.jwt.j7, virar(1, 0))).status, 404);
    assertEquals(await estado(c.combate), antes, "nada gravou");
    await sql(`insert into public.mesa_membros (mesa_id, user_id, papel) values ('${c.mesa}', '${U.jogador}', 'jogador')`);
    assertEquals((await c.joga(c.jwt.j7, virar(1, 0))).texto, '{"ok":true}');
  } finally {
    await c.parar();
  }
});

Deno.test("sem a mesa aberta aos jogadores, a ação não existe", dentro, async () => {
  const c = await cena({ jogador: false });
  try {
    const r = await c.joga(c.jwt.j7, virar(1, 0));
    const x = await chamar(c.url, c.jwt.j7, { acao: "qualquer", combate: c.combate, id: crypto.randomUUID() }, "{}");
    assertEquals([r.status, r.texto], [x.status, x.texto]);
    assertEquals([r.status, r.corpo], [400, { erro: "acao_desconhecida" }]);
  } finally {
    await c.parar();
  }
});

Deno.test("o papel e o N são do banco: nada do pedido os muda", async () => {
  const c = await cena();
  try {
    await c.mestre(PECA_1);
    await c.mestre(PECA_2);
    const antes = await estado(c.combate);
    const alheia = virar(1, 0); // a peça é do 7, e quem pede é o 8
    const negada = JSON.stringify({ recusa: "nao_e_sua", frase: "esta peça não é sua" });
    assertEquals((await c.joga(c.jwt.j8, alheia)).texto, negada);
    const p = { acao: "jogada", combate: c.combate, id: crypto.randomUUID() };
    const extra = { papel: "jogador:7", n: "7", usuario: U.jogador, chave: CHAVE, conta: "false" };
    assertEquals((await chamar(c.url, c.jwt.j8, { ...p, ...extra }, JSON.stringify(alheia))).texto, negada, "pela URL");
    const cab = await chamar(c.url, null, p, undefined, {
      headers: { authorization: `Bearer ${c.jwt.j8}`, "x-papel": "mestre", papel: "jogador:7", "x-usuario": U.jogador },
      body: JSON.stringify(alheia),
    });
    assertEquals(cab.texto, negada, "pelo cabeçalho");
    await encher(c.mesa);
    for (const campo of [{ papel: "jogador:7" }, { papel: "mestre" }, { n: 7 }, { dono: 8 }]) {
      const r = await c.joga(c.jwt.j8, { ...alheia, ...campo });
      assert(r.status === 200 && r.corpo.recusa && !("ok" in r.corpo), JSON.stringify(r.corpo));
    }
    // O que é só do Mestre, com o número certo da peça do próprio jogador; e a ação do Mestre, com o token dele.
    await encher(c.mesa);
    for (const so of [{ v: 1, tipo: "tirar", peca: au(2) }, { v: 1, tipo: "fechar_tick" }, PECA_4, { v: 1, tipo: "desfazer", evento: 1 }]) {
      const r = await c.joga(c.jwt.j8, so);
      assert(r.status === 200 && r.corpo.recusa && !("ok" in r.corpo), `${JSON.stringify(so)}: ${r.texto}`);
    }
    const porOutra = await chamar(c.url, c.jwt.j8, { ...p, acao: "intencao" }, JSON.stringify(virar(2, 0)));
    assertEquals([porOutra.status, porOutra.corpo], [404, INEXISTENTE]);
    assertEquals(await estado(c.combate), antes, "nada gravou");
    // O número do motor não é o da audiência.
    assert((await c.joga(c.jwt.j8, { ...virar(2, 0), peca: 2 })).corpo.recusa === "nao_e_sua");
    assertEquals((await c.joga(c.jwt.j8, virar(2, 0))).texto, '{"ok":true}');
  } finally {
    await c.parar();
  }
});

Deno.test("dois jogadores e o Mestre ao mesmo tempo: nada se perde, e cada evento aponta quem o fez", async () => {
  const c = await cena({ config: { prazoConflitoMs: 20_000 } });
  try {
    await c.mestre(PECA_1);
    await c.mestre(PECA_2);
    await c.mestre(PECA_3);
    const pede = async (quem: "j7" | "j8" | "mestre", i: number) => {
      const id = crypto.randomUUID();
      for (;;) {
        const r = quem === "mestre"
          ? await chamar(c.url, c.jwt.mestre, { acao: "intencao", combate: c.combate, id }, JSON.stringify({ ...virar(3, i), peca: 3 }))
          : await c.joga(c.jwt[quem], virar(quem === "j7" ? 1 : 2, i), id);
        if (r.status === 409) continue; // a função montada tem o prazo de sempre: a tela manda de novo com o mesmo id
        assertEquals(r.status, 200, r.texto);
        assert(quem === "mestre" ? r.corpo.eventos : r.corpo.ok, r.texto);
        return;
      }
    };
    const emOrdem = async (quem: "j7" | "j8" | "mestre") => {
      for (let i = 0; i < 4; i++) await pede(quem, i);
    };
    await Promise.all([emOrdem("j7"), emOrdem("j8"), emOrdem("mestre")]);
    const quem = await quemFez(c.combate);
    assertEquals(quem.length, 3 + 12);
    for (const n of [7, 8]) assertEquals(quem.filter((x) => x === n).length, 4);
    // O jogador lê o próprio N, e a vista é a do último lote.
    const abriu = await rpcComo(U.jogador2, "grid_abrir_do_jogador", { p_combate: c.combate });
    assertEquals([abriu.status, abriu.corpo.eu], [200, 8]);
    assertEquals(JSON.parse(abriu.corpo.vista).pecas.length, 2, "as duas do grupo, sem a do Mestre");
  } finally {
    await c.parar();
  }
});

Deno.test("a repetição da rede responde o mesmo sem gravar de novo, e o identificador de outro não serve", async () => {
  const c = await cena();
  try {
    await c.mestre(PECA_1);
    await c.mestre(PECA_2);
    const id = crypto.randomUUID();
    assertEquals((await c.joga(c.jwt.j7, virar(1, 0), id)).texto, '{"ok":true}');
    const depois = await estado(c.combate);
    // Mesmo com outra intenção no corpo: o que vale é o que já se gravou.
    assertEquals((await c.joga(c.jwt.j7, virar(1, 1), id)).texto, '{"ok":true}');
    const r = await c.joga(c.jwt.j8, virar(2, 0), id);
    assertEquals([r.status, r.corpo], [500, FALHA]);
    assertEquals(await estado(c.combate), depois);
  } finally {
    await c.parar();
  }
});

Deno.test("a repetição que grava entre as duas leituras da outra: as duas respondem que a jogada entrou", dentro, async () => {
  const c = await cena();
  try {
    await c.mestre({ ...PECA_1, corpo: { ...PECA_1.corpo, pos: [450, 450] } }); // ao lado da porta
    await c.mestre({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 3 }] });
    const real = c.deps.nucleo.banco;
    const abrir = { v: 1, tipo: "porta", peca: au(1), muro: 1, acao: "abrir" };
    const id = crypto.randomUUID();
    const contas: boolean[] = [];
    let primeira: any;
    // A primeira carga diz que a jogada não foi feita e traz o estado de depois dela, como o banco nessa ordem.
    const banco: Banco = {
      ...real,
      carregarJogador: async (a, b, i, conta) => {
        contas.push(conta);
        const carga = await real.carregarJogador(a, b, i, conta);
        if (contas.length > 1) return carga;
        assert(carga !== null && "instantaneo" in carga, "a jogada ainda não tinha entrado");
        primeira = await c.joga(c.jwt.j7, abrir, id);
        const depois = await real.carregar(a, U.mestre, null);
        assert(depois !== null && depois.seq > carga.seq, "o estado é o de depois");
        return { ...depois, papel: carga.papel };
      },
    };
    const r = await jogada({ ...c.deps.nucleo, banco }, U.jogador, { combate: c.combate, id, texto: JSON.stringify(abrir) });
    assertEquals([primeira.status, primeira.texto], [200, '{"ok":true}']);
    assertEquals(r, { status: 200, corpo: { ok: true } });
    assertEquals(contas, [true, false], "a segunda leitura não conta no limite");
    // Outra jogada, com a peça ocupada: a recusa segue.
    const outra = await c.joga(c.jwt.j7, abrir);
    assertEquals([outra.status, outra.corpo.recusa], [200, "passo_porta"], outra.texto);
  } finally {
    await c.parar();
  }
});

Deno.test("o combate encerrado: tudo o que grava dá o mesmo 409, a leitura e a repetição seguem, e reabrir devolve tudo", async () => {
  const c = await cena();
  try {
    const { combate, mesa } = c;
    const encerrar = (p_encerrar: boolean) => rpcComo(U.mestre, "grid_encerrar_combate", { p_combate: combate, p_encerrar });
    const mostrar = (p_nome: string | null) => rpcComo(U.mestre, "grid_mostrar_combate", { p_combate: combate, p_nome });
    const doMestre = (params: Record<string, string>, corpo: unknown, jwt = c.jwt.mestre) =>
      chamar(c.url, jwt, { combate, ...params }, typeof corpo === "string" ? corpo : JSON.stringify(corpo));
    const nome = { nome: { modo: "proprio", texto: "Vulto" }, arte: { modo: "oculta" } };
    const [idMestre, idJogada] = [crypto.randomUUID(), crypto.randomUUID()];
    const posta = await doMestre({ acao: "intencao", id: idMestre }, PECA_1);
    assertEquals([posta.status, (await c.joga(c.jwt.j7, virar(1, 0), idJogada)).texto], [200, '{"ok":true}']);
    assertEquals((await doMestre({ acao: "aparencia", peca: "1" }, nome)).status, 200, "a escolha vale antes de encerrar");
    const ler = async () => [
      await rpcComo(U.mestre, "grid_visao_atual", { p_combate: combate }),
      await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate }),
    ];
    const antes = await ler();
    /** O que se lê depois de `n` trocas: só a marca e o contador do canal mudam. */
    const lido = (encerrado: boolean, n: number) => [
      { ...antes[0], corpo: { ...antes[0].corpo, encerrado } },
      { ...antes[1], corpo: { ...antes[1].corpo, encerrado, nseq: antes[1].corpo.nseq + n } },
    ];
    assertEquals(antes, lido(false, 0), "aberto, as duas leituras dizem que está aberto");
    const avisos = async () =>
      ((await restOk("/rpc/teste_canal", { method: "POST", body: JSON.stringify({ p_combate: combate }) })) as any[])
        .filter((m) => m.evento === "combate").map(({ privado, payload: { id: _, ...resto } }) => [privado, resto]);
    const repetir = async () => [
      (await doMestre({ acao: "intencao", id: idMestre }, PECA_1)).texto,
      (await c.joga(c.jwt.j7, virar(1, 0), idJogada)).texto,
    ];
    const repetidas = await repetir();
    assertEquals(JSON.parse(repetidas[0]), posta.corpo);
    const { seq } = await estado(combate);

    /** Cada gravação, com um lance que valeria no combate aberto. */
    const gravar = async () => [
      await doMestre({ acao: "intencao", id: crypto.randomUUID() }, PECA_2),
      await doMestre({ acao: "intencao", id: crypto.randomUUID() }, { v: 1, tipo: "desfazer", evento: seq }),
      await c.joga(c.jwt.j7, virar(1, 1)),
      await doMestre({ acao: "aparencia", peca: "1" }, { ...nome, nome: { modo: "proprio", texto: "Outro" } }),
      await doMestre({ acao: "anotacao", peca: "1" }, "a rainha"),
    ].map((r) => [r.status, r.texto]);
    const RECUSA = [409, '{"erro":"combate_encerrado"}'];
    assertEquals((await encerrar(true)).status, 200);
    assertEquals(await gravar(), Array(5).fill(RECUSA), "sem estar na lista dos jogadores");
    const naoMostra = await mostrar("A ponte");
    assertEquals([naoMostra.status, naoMostra.corpo.code, naoMostra.corpo.message], [409, "PT409", "combate_encerrado"]);
    const peca = () => porComo(U.mestre, "/grid_peca", [{ combate_id: combate, peca: 1, nome: "Guarda" }]);
    const naoPoe = await peca();
    assertEquals([naoPoe.status, naoPoe.corpo.code, naoPoe.corpo.message], [409, "PT409", "combate_encerrado"]);
    assertEquals(await ler(), lido(true, 1), "nada mudou além da marca, e o Mestre e o jogador leem o mesmo");
    const { aseq: a, nseq: n } = antes[1].corpo;
    assertEquals(await avisos(), [[true, { e: true, a, n: n + 1 }]], "o canal avisa quem está com a tela aberta");

    // A repetição de um lance já gravado: a mesma resposta de antes de encerrar, byte a byte.
    assertEquals(await repetir(), repetidas);

    // Quem não podia gravar recebe o 404 de sempre.
    const fora = await jwtUsuario(U.fora);
    for (const jwt of [fora, c.jwt.j7, await jwtUsuario(U.mestre2)]) {
      const r = await doMestre({ acao: "intencao", id: crypto.randomUUID() }, PECA_2, jwt);
      assertEquals([r.status, r.corpo], [404, INEXISTENTE]);
    }
    assertEquals((await c.joga(fora, virar(1, 1))).corpo, INEXISTENTE);

    // Reaberto, mostrado e encerrado de novo: o mesmo 409, e a marca na lista.
    assertEquals([(await encerrar(false)).corpo, (await mostrar("A ponte")).status], [{ encerrado_em: null }, 200]);
    await encerrar(true);
    assertEquals(await gravar(), Array(5).fill(RECUSA), "e na lista dos jogadores");
    const lista = await rpcComo(U.jogador, "grid_combates_da_mesa", { p_mesa: mesa });
    assertEquals(lista.corpo.map((x: any) => [x.id, x.nome, x.encerrado]), [[combate, "A ponte", true]]);
    assertEquals([(await mostrar(null)).status, (await rpcComo(U.jogador, "grid_combates_da_mesa", { p_mesa: mesa })).corpo], [200, []]);

    // Reabrir na mesa com 100 abertos é o 413 do teto; com um lugar, volta tudo.
    await sql(`insert into public.grid_combate (mesa_id, mapa_id, sistema, mestre_id, seq, instantaneo, hash)
      select mesa_id, mapa_id, sistema, mestre_id, 0, '\\x01', hash from public.grid_combate, generate_series(1, 100) where id = '${combate}'`);
    const cheia = await encerrar(false);
    assertEquals([cheia.status, cheia.corpo.code, cheia.corpo.message], [413, "PT413", "combates_demais"]);
    await sql(`delete from public.grid_combate where mesa_id = '${mesa}' and id <> '${combate}'`);
    assertEquals((await encerrar(false)).corpo, { encerrado_em: null });
    assertEquals(await ler(), lido(false, 4), "reaberto, tudo como estava");
    assertEquals((await avisos()).map(([, x]) => [x.e, x.n - n]), [[true, 1], [false, 2], [true, 3], [false, 4]], "o reabrir recusado não avisa");
    await encher(mesa);
    assertEquals((await gravar()).map((r) => r[0]), Array(5).fill(200), "e tudo volta a gravar");
    assertEquals((await peca()).status, 201);
  } finally {
    await c.parar();
  }
});

Deno.test("a peça de quem não é jogador da mesa é recusada com a frase, sem gravar; a repetição e o desfazer seguem valendo", async () => {
  const c = await cena();
  try {
    const RECUSA = '{"recusa":"dono_invalido","frase":"O dono da peça não é um jogador desta mesa."}';
    const por = (dono: number, id: string = crypto.randomUUID()) =>
      chamar(c.url, c.jwt.mestre, { acao: "intencao", combate: c.combate, id }, JSON.stringify({ ...PECA_1, corpo: { ...PECA_1.corpo, dono } }));
    const antes = await estado(c.combate);
    // O 9 seria de quem entrasse em seguida.
    for (const n of [9, 0, 4294967295]) {
      const r = await por(n);
      assertEquals([r.status, r.texto], [200, RECUSA], `${n}`);
    }
    assertEquals(await estado(c.combate), antes, "nada gravado");
    const id = crypto.randomUUID();
    const posta = await por(7, id);
    assert(posta.corpo.eventos, posta.texto);
    const tirada = await c.mestre({ v: 1, tipo: "tirar", peca: 1 });
    // O 7 sai da mesa: a peça dele não entra de novo, e a que já entrou volta pelo desfazer.
    await sql(`delete from public.mesa_membros where mesa_id = '${c.mesa}' and user_id = '${U.jogador}'`);
    assertEquals((await por(7)).texto, RECUSA);
    assertEquals((await por(7, id)).corpo, posta.corpo, "a repetição devolve o que gravou");
    await c.mestre({ v: 1, tipo: "desfazer", evento: tirada.seq });
    const vista = JSON.parse((await rpcComo(U.jogador2, "grid_abrir_do_jogador", { p_combate: c.combate })).corpo.vista);
    assertEquals(vista.pecas.map((p: any) => p.dono), [7]);
  } finally {
    await c.parar();
  }
});

Deno.test("a recusa do dono pede o código e a mensagem do banco: só um dos dois é uma falha, 500", dentro, async () => {
  const c = await cena();
  try {
    const nucleo = c.deps.nucleo;
    const casos: [string, string, number][] = [
      ["23503", "grid_anexar_com_mapa: dono_invalido", 200],
      ["23503", 'grid_anexar_com_mapa: violates foreign key constraint "segredo"', 500],
      ["XX000", "grid_anexar_com_mapa: dono_invalido", 500],
    ];
    for (const [codigo, mensagem, status] of casos) {
      c.deps.nucleo = { ...nucleo, banco: { ...nucleo.banco, anexar: () => Promise.reject(new ErroBanco(409, codigo, mensagem)) } };
      await comErros(async () => {
        const r = await chamar(c.url, c.jwt.mestre, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() }, JSON.stringify(PECA_1));
        const esperado = status === 200 ? "dono_invalido" : "erro_interno";
        assertEquals([r.status, r.corpo.recusa ?? r.corpo.erro], [status, esperado], `${codigo} ${mensagem}`);
        assert(!r.texto.includes("segredo"), r.texto);
      });
    }
  } finally {
    await c.parar();
  }
});

Deno.test("mais de 1.100 eventos numa intenção: o banco recusa, nada se grava, e o Mestre lê o que fazer", dentro, async () => {
  const c = await cena();
  try {
    const nucleo = c.deps.nucleo;
    const { banco } = nucleo;
    const antes = await estado(c.combate);
    // O mesmo evento do motor, `n` vezes em sequência: o banco de verdade conta.
    const comEventos = (n: number) => {
      c.deps.nucleo = { ...nucleo, banco: { ...banco, anexar: (g) => banco.anexar({ ...g, eventos: Array.from({ length: n }, (_, i) => ({ ...g.eventos[0], seq: antes.seq + 1 + i })) }) } };
    };
    const fechar = () => chamar(c.url, c.jwt.mestre, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() }, '{"v":1,"tipo":"fechar_tick"}');
    comEventos(1101);
    const r = await fechar();
    assertEquals([r.status, r.corpo], [200, EVENTOS_DEMAIS]);
    assertEquals(await estado(c.combate), antes, "nada gravado");
    comEventos(1100);
    assertEquals((await fechar()).status, 200);
    assertEquals((await estado(c.combate)).seq, antes.seq + 1100);
    // Outro erro com o mesmo código segue sendo falha.
    c.deps.nucleo = { ...nucleo, banco: { ...banco, anexar: () => Promise.reject(new ErroBanco(400, "22023", "grid_anexar_com_mapa: desfeito_invalido")) } };
    await comErros(async () => assertEquals((await fechar()).status, 500));
  } finally {
    await c.parar();
  }
});

Deno.test("o limite: o décimo primeiro pedido seguido dá 429, as recusas contam, e o outro jogador segue", async () => {
  const c = await cena();
  try {
    await c.mestre(PECA_1);
    // O relógio adiante: nada volta enquanto o teste roda (o primeiro pedido o acerta, então ele se repõe a cada um).
    const parar = () => sql(`update public.grid_jogador set fichas_em = clock_timestamp() + interval '1 hour' where mesa_id = '${c.mesa}'`);
    await encher(c.mesa);
    for (let i = 0; i < 10; i++) {
      await parar();
      assertEquals((await c.joga(c.jwt.j7, i % 2 ? virar(1, i) : virar(2, i))).status, 200, `pedido ${i}`);
    }
    await parar();
    const antes = await estado(c.combate);
    const r = await c.joga(c.jwt.j7, virar(1, 0));
    assertEquals([r.status, r.corpo], [429, { erro: "muitos_pedidos" }]);
    assertEquals(await estado(c.combate), antes);
    assertEquals((await c.joga(c.jwt.j8, virar(1, 0))).status, 200);
    await encher(c.mesa);
    assertEquals((await c.joga(c.jwt.j7, virar(1, 2))).status, 200);
  } finally {
    await c.parar();
  }
});

Deno.test("o conflito: recarrega e grava na vez seguinte, contando um pedido só; o que não passa dá 409", dentro, async () => {
  const c = await cena({ config: { prazoConflitoMs: 200 } });
  try {
    await c.mestre(PECA_1);
    const real = c.deps.nucleo.banco;
    const contas: boolean[] = [];
    let conflitos = 1;
    const banco: Banco = {
      ...real,
      carregarJogador: (a, b, i, conta) => {
        contas.push(conta);
        return real.carregarJogador(a, b, i, conta);
      },
      anexarDoJogador: (a) => real.anexarDoJogador(conflitos-- > 0 ? { ...a, esperado: a.esperado - 1 } : a),
    };
    const pede = () =>
      jogada({ ...c.deps.nucleo, banco }, U.jogador, { combate: c.combate, id: crypto.randomUUID(), texto: JSON.stringify(virar(1, 0)) });
    assertEquals(await pede(), { status: 200, corpo: { ok: true } });
    assertEquals(contas, [true, false]);
    const antes = await estado(c.combate);
    conflitos = Infinity;
    assertEquals(await pede(), { status: 409, corpo: { erro: "fila_ocupada" } });
    assertEquals(contas.filter((x) => x).length, 2);
    assertEquals(await estado(c.combate), antes);
  } finally {
    await c.parar();
  }
});

Deno.test("toda falha do servidor é a mesma para o jogador, e o log só leva o código", dentro, async () => {
  const c = await cena();
  try {
    await c.mestre(PECA_1);
    const antes = await estado(c.combate);
    const { nucleo } = c.deps;
    const real = nucleo.banco;
    const com = (troca: (x: Carga) => Partial<Carga>): Partial<Banco> => ({
      carregarJogador: async (...a) => {
        const x = await real.carregarJogador(...a);
        return x !== null && "instantaneo" in x ? { ...x, ...troca(x) } : x;
      },
    });
    const rejeita = (e: unknown): Partial<Banco> => ({ carregarJogador: () => Promise.reject(e) });
    const responde = (r: unknown): Partial<Motor> => ({ intencao_jogador_vista: () => JSON.stringify(r) });
    const aceita = { eventos: [{ v: 1, seq: 2, tipo: "virada" }], hash: antes.hash, instantaneo: antes.instantaneo, jogador: { ok: true } };
    const casos: [string, Partial<Banco>, Partial<Motor>, string][] = [
      ["o estado acima do teto", com(() => ({ instantaneo: "AAAA".repeat(1_500_000) })), {}, "jogada estado_grande"],
      ["o mapa acima do teto", com(() => ({ mapa: "x".repeat(4 * 1024 * 1024 + 1) })), {}, "jogada mapa_grande"],
      ["o mapa de outro combate", com(() => ({ mapa: "{}" })), {}, "jogada mapa_"],
      ["a chave torta", com(() => ({ chave: "xx" })), {}, "jogada chave_invalida"],
      ["a chave que falta", com(() => ({ chave: null })), {}, "jogada chave_invalida"],
      ["o papel do Mestre", com(() => ({ papel: "mestre" })), {}, "jogada nao_e_jogador"],
      ["o motor sem o `jogador`", {}, responde({ recusa: "so_mestre", frase: "segredo" }), "jogada so_mestre"],
      ["o motor que erra", {}, responde({ erro: "interno", frase: "segredo" }), "jogada interno"],
      ["o motor sem eventos", {}, responde({ ...aceita, eventos: [] }), "jogada motor_sem_eventos"],
      ["o motor que quebra", {}, { intencao_jogador_vista: () => { throw new Error("panico"); } }, "Error: panico"],
      ["a projeção", {}, { ...responde(aceita), filtrar: () => '{"erro":"estado_torto","frase":"segredo"}' }, "projecao estado_torto"],
      ["a rede", rejeita(new ErroBanco(503, "rede", "caiu")), {}, "banco rede"],
      ["o banco", rejeita(new ErroBanco(500, "XX000", "combate_sem_chave")), {}, "banco XX000"],
      ["o teto do banco", rejeita(new ErroBanco(500, "54000", "x")), {}, "banco 54000"],
      ["a gravação", { anexarDoJogador: () => Promise.reject(new ErroBanco(500, "23514", "x")) }, {}, "banco 23514"],
    ];
    for (const [nome, banco, trocaMotor, log] of casos) {
      await encher(c.mesa);
      c.deps.nucleo = { ...nucleo, banco: { ...real, ...banco }, motor: { ...nucleo.motor, ...trocaMotor } };
      await comErros(async (linhas) => {
        const r = await c.joga(c.jwt.j7, virar(1, 0));
        assertEquals([r.status, r.texto], [500, JSON.stringify(FALHA)], nome);
        const tudo = linhas.join("\n");
        assert(tudo.includes(log), `${nome}: ${tudo}`);
        assert(!tudo.includes(CHAVE) && !tudo.includes("segredo"), `${nome}: ${tudo}`);
      });
    }
    // Quem sai da mesa entre o carregar e o gravar: o 404 de sempre.
    c.deps.nucleo = { ...nucleo, banco: { ...real, anexarDoJogador: () => Promise.reject(new ErroBanco(403, "42501", "sem_permissao")) } };
    await comErros(async () => {
      const r = await c.joga(c.jwt.j7, virar(1, 0));
      assertEquals([r.status, r.corpo], [404, INEXISTENTE]);
    });
    // Mais de 1.100 eventos: a recusa, com a frase que não fala de peças. O banco de verdade conta.
    const muitos: Banco["anexarDoJogador"] = (g) => real.anexarDoJogador({ ...g, eventos: Array.from({ length: 1101 }, (_, i) => ({ ...g.eventos[0], seq: antes.seq + 1 + i })) });
    c.deps.nucleo = { ...nucleo, banco: { ...real, anexarDoJogador: muitos } };
    await encher(c.mesa);
    const cheia = await c.joga(c.jwt.j7, virar(1, 0));
    assertEquals([cheia.status, cheia.corpo], [200, JOGADA_GRANDE]);
    assert(cheia.corpo.recusa === "eventos_demais" && !/peça/i.test(cheia.corpo.frase), cheia.texto);
    c.deps.nucleo = nucleo;
    assertEquals(await estado(c.combate), antes, "nenhuma falha gravou");
  } finally {
    await c.parar();
  }
});

Deno.test("o instantâneo gravado que o motor recusa: o estado se refaz pelos eventos, e a jogada entra", dentro, async () => {
  const c = await cena();
  try {
    await c.mestre(PECA_1);
    await sql(`update public.grid_combate set instantaneo = '\\x00' where id = '${c.combate}'`);
    assertEquals((await c.joga(c.jwt.j7, virar(1, 0))).texto, '{"ok":true}');
    assertEquals((await estado(c.combate)).seq, 2);
    // Sem o base não há como refazer: a falha do servidor.
    await sql(`update public.grid_combate set instantaneo = '\\x00' where id = '${c.combate}'`);
    await sql(`delete from public.grid_base where combate_id = '${c.combate}'`);
    await comErros(async (linhas) => {
      const r = await c.joga(c.jwt.j7, virar(1, 1));
      assertEquals([r.status, r.corpo], [500, FALHA]);
      assertEquals(linhas, ["mesa-intencao: jogada sem_base"]);
    });
  } finally {
    await c.parar();
  }
});

Deno.test("dois mundos de ponta a ponta: a peça do Mestre que só existe num deles não muda nada do que o jogador recebe", async () => {
  const a = await cena();
  const b = await cena();
  const CANARIOS = ["CANARIO-NOME", "CANARIO-ANOTACAO", "CANARIO-ENDERECO", CHAVE];
  try {
    const recebido: string[] = [];
    /** O que o jogador lê e o que o canal mandou, sem o que é só do teste (o combate e o `id` da mensagem). */
    const leitura = async (c: Cena) => {
      const abriu = await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: c.combate });
      const lotes = await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 });
      const canal = await sql(`select public.teste_canal('${c.combate}') as m`) as any[];
      const mensagens = canal[0].m.map((m: any) => {
        const { id: _, ...payload } = m.payload;
        return { evento: m.evento, topico: m.topico, payload };
      });
      assertEquals([abriu.status, lotes.status], [200, 200]);
      const t = JSON.stringify([abriu.corpo, lotes.corpo, mensagens]).replaceAll(c.combate, "<combate>");
      if (c === b) recebido.push(t);
      return t;
    };
    const iguais = async (nome: string) => assertEquals(await leitura(b), await leitura(a), nome);
    /** O mesmo pedido nos dois mundos: o mesmo código, os mesmos cabeçalhos e o mesmo corpo. */
    const nosDois = async (quem: "j7" | "j8", intencao: unknown) => {
      const rs = [];
      for (const c of [a, b]) {
        await encher(c.mesa);
        const r = await c.joga(c.jwt[quem], intencao);
        const cabecalhos = [...r.cabecalhos].filter(([k]) => k !== "date");
        rs.push({ status: r.status, texto: r.texto, cabecalhos });
      }
      const nome = JSON.stringify(intencao).slice(0, 120);
      assertEquals(rs[1], rs[0], nome);
      recebido.push(JSON.stringify(rs[1]));
      return rs[1];
    };

    for (const c of [a, b]) for (const i of [PECA_1, PECA_2]) await c.mestre(i);
    // Só no B: a 3 atrás do muro e a 4 escondida no meio do grupo, com nome, arte e anotação do Mestre.
    await b.mestre(PECA_3);
    await b.mestre(PECA_4);
    await sql(`insert into public.grid_peca (combate_id, peca, nome, ilustracao) values
      ('${b.combate}', 3, 'CANARIO-NOME um', 'CANARIO-ENDERECO'), ('${b.combate}', 4, 'CANARIO-NOME dois', 'CANARIO-ENDERECO')`);
    for (const peca of ["3", "4"]) {
      const r = await chamar(b.url, b.jwt.mestre, { acao: "anotacao", combate: b.combate, peca }, "CANARIO-ANOTACAO: morde");
      assertEquals(r.status, 200);
      const nome = { nome: { modo: "proprio", texto: "CANARIO-NOME escolhido" }, arte: { modo: "oculta" } };
      const s = await chamar(b.url, b.jwt.mestre, { acao: "aparencia", combate: b.combate, peca }, JSON.stringify(nome));
      assertEquals([s.status, s.corpo], [200, { ok: true, mudou: false }]);
    }
    await iguais("antes de jogar");

    const mover = (peca: number, rota: number[][]) => ({ v: 1, tipo: "mover", peca, rota, visto: rota[0] });
    const corrida = {
      regua: [2, 1, 2], tipo: "corrida",
      investida: false, saltando: false, guarda_outra_mao: false, dupla: false, distancia: false, recarga: false,
    };
    const DO_MESTRE_DECLARAR = ["declarar", "desistir", "fora_de_hora", "andar_fora_de_hora"];
    const recusas = new Set<string>();
    for (const [quem, i] of [
      ["j7", virar(1, 1)],
      ["j7", virar(2, 0)], ["j7", virar(3, 0)], ["j7", virar(4, 0)], ["j7", virar(99, 0)],
      ["j7", { ...virar(1, 0), peca: 3 }], ["j7", { ...virar(1, 0), peca: 4 }],
      ["j7", mover(au(3), [[700, 200], [700, 260]])], ["j7", mover(au(4), [[300, 380], [300, 420]])],
      ["j7", mover(au(1), [[300, 200], [700, 200]])],
      ["j7", mover(au(1), [[300, 200], [200, 200], [200, 300]])],
      ["j8", { v: 1, tipo: "porta", peca: au(2), muro: 2, acao: "abrir" }],
      ["j8", { v: 1, tipo: "porta", peca: au(2), muro: 1, acao: "abrir" }],
      ["j8", { v: 1, tipo: "porta", peca: au(4), muro: 1, acao: "abrir" }],
      // O que só o Mestre declara: a peça dele, a escondida e a que não existe.
      ...[1, 4, 99].flatMap((peca) => [
        ["j7", { v: 1, tipo: "declarar", peca: au(peca), acao: corrida }],
        ["j7", { v: 1, tipo: "desistir", peca: au(peca) }],
        ["j7", { v: 1, tipo: "fora_de_hora", peca: au(peca), ticks: 1 }],
        ["j7", { v: 1, tipo: "andar_fora_de_hora", peca: au(peca), rota: [[300, 200], [300, 150]], visto: [300, 200], area: false }],
      ]),
      ["j8", { v: 1, tipo: "tirar", peca: au(4) }], ["j8", { v: 1, tipo: "tirar", peca: au(99) }],
      ["j8", { v: 1, tipo: "por", peca: 4, corpo: PECA_1.corpo }],
      ["j8", { v: 2, tipo: "mostrar", peca: au(4) }], ["j8", { v: 2, tipo: "mostrar", peca: au(99) }],
      ["j8", "{"], ["j8", "x".repeat(9000)],
    ] as ["j7" | "j8", unknown][]) {
      const r = await nosDois(quem, i);
      const j = JSON.parse(r.texto);
      const tipo = (i as { tipo?: string }).tipo ?? "";
      if (DO_MESTRE_DECLARAR.includes(tipo)) assertEquals(j.recusa, "mestre_declara", JSON.stringify(i));
      recusas.add(j.recusa ?? j.erro ?? "ok");
    }
    for (const esperada of ["ok", "nao_e_sua", "bloqueado", "porta_nao_e_abertura", "nao_alcanca", "so_mestre", "mestre_declara", "json_invalido", "intencao_grande"]) {
      assert(recusas.has(esperada), `nenhum pedido deu ${esperada}: ${[...recusas]}`);
    }
    await iguais("depois dos pedidos");

    // Na luta: o alvo escondido, o que está atrás do muro e o que não existe são a mesma recusa.
    const rolar = (pecas: number[]) => ({ v: 1, tipo: "iniciativa", rolagens: pecas.map((peca) => ({ peca, iniciativa: 12, d6: peca })) });
    await a.mestre(rolar([1, 2]));
    await b.mestre(rolar([1, 2, 3, 4]));
    const ordem = (alvo: number) => ({ v: 1, tipo: "ordem", peca: au(1), ordem: { tipo: "encontro", alvo, passo: 100, salto: false } });
    const alvos = [];
    for (const alvo of [au(3), au(4), au(99)]) alvos.push((await nosDois("j7", ordem(alvo))).texto);
    assert(alvos[0] === alvos[1] && alvos[1] === alvos[2] && alvos[0].includes("ordem_invalida"), alvos.join());
    assertEquals((await nosDois("j7", ordem(au(2)))).texto, '{"ok":true}');
    await iguais("com a ordem dada");

    const ateAqui = recebido.join("\n");
    for (const peca of [3, 4]) assert(!ateAqui.includes(String(au(peca))), `o número da peça ${peca} chegou ao jogador`);
    const hashes = (await sql(`select hash from public.grid_intencao where combate_id = '${b.combate}'`) as { hash: string }[]).map((x) => x.hash);
    assert(hashes.length > 5);
    for (const segredo of [...CANARIOS, ...hashes, "instantaneo", "eventos", "esbarrou", "esbarroes_omitidos", '"seq"']) {
      assert(!ateAqui.includes(segredo), `${segredo} chegou ao jogador`);
    }
  } finally {
    await a.parar();
    await b.parar();
  }
});

Deno.test("o jogador que esbarra na peça escondida recebe só o ok; o Mestre lê o aviso com o texto dele", async () => {
  const c = await cena();
  try {
    await c.mestre(PECA_2);
    await c.mestre(PECA_4);
    const texto = "CANARIO-ANOTACAO: ataca quem encostar";
    assertEquals((await chamar(c.url, c.jwt.mestre, { acao: "anotacao", combate: c.combate, peca: "4" }, texto)).status, 200);
    const antes = (await estado(c.combate)).seq;
    const r = await c.joga(c.jwt.j8, { v: 1, tipo: "mover", peca: au(2), rota: [[300, 550], [300, 200]], visto: [300, 550] });
    assertEquals([r.status, r.texto], [200, '{"ok":true}']);
    const lido = await rpcComo(U.mestre, "grid_eventos_com_avisos", { p_combate: c.combate, p_seq: antes });
    const bateu = lido.corpo.eventos.find((e: any) => e.tipo === "esbarrou");
    assertEquals(bateu.em, { peca: 4 });
    assertEquals(lido.corpo.avisos, [{ seq: bateu.seq, peca: 4, texto }]);
    const doJogador = JSON.stringify([
      await rpcComo(U.jogador2, "grid_abrir_do_jogador", { p_combate: c.combate }),
      await rpcComo(U.jogador2, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 }),
      await sql(`select public.teste_canal('${c.combate}') as m`),
    ]);
    assert(!doJogador.includes("CANARIO"), "a anotação chegou ao jogador");
  } finally {
    await c.parar();
  }
});

Deno.test("o N: o Mestre lista e escolhe o dono, e o jogador que chega antes ganha o dele na primeira jogada ou ao abrir", async () => {
  const deps = criarDeps();
  const s = servir(deps);
  try {
    const jwt = await jwtUsuario(U.mestre);
    const { mesa, mapa } = await novaMesa(undefined, false);
    const combate = (await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" })).corpo.combate;
    // O jogador 2 manda antes de o Mestre listar: a recusa é a comum, e o N dele é o primeiro.
    const cedo = await chamar(s.url, await jwtUsuario(U.jogador2), { acao: "jogada", combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "virar", peca: 1, direcao: [0, 1] }));
    assertEquals([cedo.status, cedo.corpo.recusa], [200, "nao_e_sua"]);
    // O outro só abre, também antes da lista. O pedido não escolhe o N, e o Mestre só assiste.
    const comN = await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate, n: 9, papel: "jogador" });
    assertEquals([comN.status, comN.corpo.code], [404, "PGRST202"]);
    const eu = async (sub: string) => (await rpcComo(sub, "grid_abrir_do_jogador", { p_combate: combate })).corpo.eu;
    assertEquals([await eu(U.jogador), await eu(U.mestre), await eu(U.jogador)], [2, null, 2]);
    const lista = await rpcComo(U.mestre, "grid_jogadores_da_mesa", { p_mesa: mesa });
    assertEquals([lista.status, lista.corpo], [200, [
      { n: 1, usuario: U.jogador2, na_mesa: true },
      { n: 2, usuario: U.jogador, na_mesa: true },
    ]]);
    for (const sub of [U.jogador, U.fora, null]) {
      const r = await rpcComo(sub, "grid_jogadores_da_mesa", { p_mesa: mesa });
      assert(r.status >= 400 && !JSON.stringify(r.corpo).includes(U.jogador2), `${sub}`);
    }
    // O N da lista é o dono que o motor confere.
    const r = await chamar(s.url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() },
      JSON.stringify({ ...PECA_1, corpo: { ...PECA_1.corpo, dono: 2 } }));
    assert(r.corpo.eventos, JSON.stringify(r.corpo));
    const abriu = (await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate })).corpo;
    const minha = JSON.parse(abriu.vista).pecas.find((p: any) => p.dono === abriu.eu);
    const pede = async (sub: string) =>
      (await chamar(s.url, await jwtUsuario(sub), { acao: "jogada", combate, id: crypto.randomUUID() },
        JSON.stringify({ v: 1, tipo: "virar", peca: minha.peca, direcao: [0, 1] }))).texto;
    assertEquals(await pede(U.jogador), '{"ok":true}');
    assert((await pede(U.jogador2)).includes("nao_e_sua"));
  } finally {
    await s.parar();
  }
});

Deno.test("a sequência da prova real para o jogador: a peça dele entra depois da partida do Mestre, a jogada é aceita, e só o Mestre sabe da porta em que ela esbarra", async () => {
  const pasta = decodeURIComponent(FIXTURES.pathname).replace(/^\/([A-Za-z]:)/, "$1");
  const { texto: mapa, portaDoCanto } = mapaComQuarto(Deno.readTextFileSync(`${pasta}/mapa.json`));
  const c = await cena({ mapa });
  try {
    let ultimo = 0;
    for (const passo of PASSOS_DO_MESTRE) {
      ultimo = (await c.mestre(passo.desfazer_ultimo ? textoDesfazer(ultimo) : comDono(lerPasso(pasta, passo.arquivo!).texto, 8))).seq;
    }
    await c.mestre(porPecaDoJogador(pasta, 8));
    // A 50 da prova real, do Mestre, à vista do grupo.
    await c.mestre({ ...PECA_3, peca: 50, corpo: { ...PECA_3.corpo, pos: [350, 250] } });
    const { eu, vista, mapa: doJogo } = (await rpcComo(U.jogador2, "grid_abrir_do_jogador", { p_combate: c.combate })).corpo;
    const { pecas, portas } = JSON.parse(vista);
    // A porta que ele nunca viu está no mapa e na vista dele, como as outras: a prova real confere o mesmo.
    assertEquals(portas.map((p: any) => [p.muro, ...p.pontas]),
      JSON.parse(doJogo.t).muros.flatMap((m: any, i: number) => m.tipo === undefined ? [] : [[i, m.de, m.ate]]));
    assertEquals(portas.length, 3);
    // As peças de jogador da partida também são do 8: a da prova é a que está em (100, 900).
    const minha = pecas.find((p: any) => p.dono === eu && p.pos[1] === 900);
    const alheia = pecas.find((p: any) => typeof p.dono !== "number");
    assertEquals((await c.joga(c.jwt.j8, textoVirar(minha.peca, [0, 1]))).texto, '{"ok":true}');
    assertEquals((await c.joga(c.jwt.j8, textoVirar(alheia.peca, [0, 1]))).corpo.recusa, "nao_e_sua");
    // A porta do canto, fechada e fora da vista do grupo, barra a peça no fechar do Tick.
    await c.mestre(INICIATIVA_DO_JOGADOR);
    assertEquals((await c.joga(c.jwt.j8, textoOrdemAPorta(minha.peca))).texto, '{"ok":true}');
    const { eventos } = await c.mestre({ v: 1, tipo: "fechar_tick" });
    assertEquals(eventos.filter((e: any) => e.tipo === "esbarrou").map((e: any) => [e.peca, e.em, e.pos]),
      [[60, { muro: portaDoCanto }, NA_PORTA_DO_CANTO]]);
    const depois = (await rpcComo(U.jogador2, "grid_abrir_do_jogador", { p_combate: c.combate })).corpo;
    assertEquals(JSON.parse(depois.vista).pecas.find((p: any) => p.peca === minha.peca).pos, NA_PORTA_DO_CANTO);
    const doJogador = JSON.stringify([
      depois,
      await rpcComo(U.jogador2, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 }),
      await sql(`select public.teste_canal('${c.combate}') as m`),
    ]);
    assert(doJogador.includes("tick") && !doJogador.includes("esbarrou"), "o esbarrou é só do Mestre");
  } finally {
    await c.parar();
  }
});
