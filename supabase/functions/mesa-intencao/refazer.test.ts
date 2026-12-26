// O refazer do Mestre pela função (`restaurar` e o evento `restaurado`), contra o Postgres de teste.
//
//  * desfazer e refazer: os eventos, a linha da peça, os bases, o lote e o mapa dos jogadores;
//  * a peça posta escondida e o fechamento do Tick voltam inteiros, e o que o grupo não via não manda nada;
//  * um gesto no meio, do Mestre ou de um jogador, e não há o que refazer;
//  * a descida pelos bases, os tetos, as recusas, a repetição da rede e a corrida, também do mesmo pedido.

import type { Config } from "./nucleo.ts";
import {
  assert,
  assertEquals,
  bases,
  chamar,
  criarDeps,
  estado,
  jwtUsuario,
  lerFixture,
  MESA_URL,
  motor as real,
  novaMesa,
  rpcComo,
  servir,
  sql,
  U,
} from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL }; // os que trocam a configuração ou contam as chamadas do motor

// --------------------------------------------------------------------- a cena

const CHAVE: string = lerFixture("lotes/00.json").chave;
const PECA_1 = lerFixture("cenario/02-por-a-peca-1.json").intencao; // do jogador 7, em (300, 200)
const SOLTA = { tipo: "improvisada", raciocinio: 2, prontidao: 1, destreza: 3 };

async function cena(config: Partial<Config> = {}) {
  const deps = criarDeps(config);
  const pedidos = { n: 0 }; // as chamadas da `desfazer` do motor, uma por base
  deps.nucleo.motor = { ...real, desfazer: (...a) => (pedidos.n++, real.desfazer(...a)) };
  const s = servir(deps);
  const jwt = await jwtUsuario(U.mestre);
  const { mesa, mapa } = await novaMesa();
  const aberto = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(aberto.status, 201, aberto.texto);
  const combate = aberto.corpo.combate as string;
  await sql(`update public.grid_chave set chave = decode('${CHAVE}', 'hex') where combate_id = '${combate}'`);
  const pede = (i: unknown, id = crypto.randomUUID(), quem = jwt, acao = "intencao") =>
    chamar(s.url, quem, { acao, combate, id }, JSON.stringify(i));
  const tenta = (i: unknown) => pede(i).then((r) => (assertEquals(r.status, 200, r.texto), r.corpo));
  return {
    ...s, deps, jwt, mesa, combate, pedidos, pede, tenta,
    /** A intenção do Mestre que tem de entrar: os eventos. */
    faz: async (i: unknown): Promise<any[]> => {
      const c = await tenta(i);
      assert(c.eventos, JSON.stringify([i, c]));
      return c.eventos;
    },
    por: async (resto: Record<string, unknown>): Promise<any[]> => {
      const r = await pede({ peca: 40, nome: "Peça", pos: [300, 380], direcao: [1, 0], lado: 1, dono: "mestre",
        escondida: false, origem: SOLTA, ...resto }, undefined, undefined, "por_peca");
      assert(r.corpo.eventos, r.texto);
      return r.corpo.eventos;
    },
    seq: async () => (await estado(combate)).seq,
    linhas: async () => JSON.stringify(await sql(`select p.* from public.grid_peca p where p.combate_id = '${combate}' order by p.peca`)),
    /** Tudo o que o jogador recebeu: a abertura, os lotes e o canal. */
    jogador: async () => {
      const abriu = (await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate })).corpo;
      const lotes = (await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: combate, p_aseq: 0 })).corpo;
      const canal = (await sql(`select public.teste_canal('${combate}') as m`) as any[])[0].m;
      return { abriu, lotes, canal };
    },
  };
}
const desfazer = (evento: number, ate?: number) => ({ v: 1, tipo: "desfazer", evento, ...(ate ? { ate } : {}) });
const restaurar = (evento: number) => ({ v: 1, tipo: "restaurar", evento });
const porta = (acao: string) => ({ v: 1, tipo: "porta", peca: null, muro: 2, acao });
const virar = (peca: number, direcao: number[]) => ({ v: 1, tipo: "virar", peca, direcao });
const marcas = (eventos: any[]) => eventos.map((e) => [e.seq, e.tipo, e.evento]);

// ------------------------------------------------------------------- as provas

Deno.test("desfazer e refazer o pôr: a peça, a linha dela e a vista voltam, e o combate segue", async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    const [posta] = await c.por({});
    const n = posta.seq as number;
    const linhas = await c.linhas();
    const vista = (await c.jogador()).abriu.vista;
    for (const volta of [1, 2]) {
      const s = await c.seq();
      assertEquals(marcas(await c.faz(desfazer(n))), [[s + 1, "desfeito", n]], `desfazer, volta ${volta}`);
      assertEquals(await c.linhas(), "[]");
      assert((await c.jogador()).abriu.vista !== vista, "o grupo deixou de ver a peça");
      assertEquals(marcas(await c.faz(restaurar(n))), [[s + 2, "restaurado", n]], `refazer, volta ${volta}`);
      assertEquals(await c.linhas(), linhas, "a linha volta igual");
      const j = await c.jogador();
      assertEquals(j.abriu.vista, vista, "e a vista do grupo também");
      assertEquals(JSON.parse(j.lotes.lotes.at(-1).lote).tipo, "vista", "a vista vai inteira");
      assert(!JSON.stringify(j).includes("restaurado"), "e nada diz que foi refeito");
    }
    // O estado gravado serve para o próximo lance, na peça que voltou.
    assertEquals((await c.faz(virar(40, [0, 1]))).map((e) => e.tipo), ["virada"]);
    assertEquals((await rpcComo(U.mestre, "grid_pecas_do_mestre", { p_combate: c.combate })).corpo.map((p: any) => p.peca), [40]);
  } finally {
    await c.parar();
  }
});

Deno.test("a peça posta escondida volta inteira, e o jogador não recebe nem um byte", async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    const antes = await c.jogador();
    const n = (await c.por({ escondida: true }))[0].seq as number;
    const linhas = await c.linhas();
    const s = await c.seq();
    assertEquals(s, n + 1);
    for (const t of [s, s + 4]) {
      assertEquals(marcas(await c.faz(desfazer(n + 1))), [[t + 1, "desfeito", n + 1], [t + 2, "desfeito", n]]);
      assertEquals(await c.linhas(), "[]");
      assertEquals(marcas(await c.faz(restaurar(n))), [[t + 3, "restaurado", n], [t + 4, "restaurado", n + 1]]);
      assertEquals(await c.linhas(), linhas);
      assertEquals(await c.jogador(), antes);
    }
  } finally {
    await c.parar();
  }
});

Deno.test("a porta secreta revelada: refazer troca o mapa dos jogadores, com o aseq do lote", async () => {
  const c = await cena();
  try {
    await c.faz(porta("revelar"));
    const revelado = (await c.jogador()).abriu.mapa;
    await c.faz(desfazer(1));
    const fechado = (await c.jogador()).abriu.mapa;
    assert(fechado.t !== revelado.t);
    const canal = (await c.jogador()).canal.length;
    await c.faz(restaurar(1));
    const j = await c.jogador();
    assertEquals(j.abriu.mapa, { m: fechado.m + 1, a: fechado.a + 1, t: revelado.t });
    assertEquals(j.canal.slice(canal).map((m: any) => m.evento), ["mapa", "lote"]);
  } finally {
    await c.parar();
  }
});

Deno.test("os bases: refazer tira o que ficou entre os dois, e a função desce até o que serve", dentro, async () => {
  // Um base por gravação: o do desfazer é o mais novo, e o refazer não acha o evento depois dele.
  const c = await cena({ baseACada: 1 });
  try {
    await c.faz(PECA_1);
    await c.faz(virar(1, [0, 1]));
    await c.faz(virar(1, [1, 0]));
    await c.faz(desfazer(3));
    assertEquals(await bases(c.combate), [4, 2, 0]);
    c.pedidos.n = 0;
    assertEquals(marcas(await c.faz(restaurar(3))), [[5, "restaurado", 3]]);
    assertEquals(c.pedidos.n, 2, "o base 4 não serve, o 2 serve");
    assertEquals(await bases(c.combate), [5, 2, 0], "o 4 saiu, e entrou o do refazer");
    // Com o base do refazer no lugar, os três seguem: desfazer, refazer e um lance.
    await c.faz(desfazer(3));
    await c.faz(restaurar(3));
    await c.faz(virar(1, [-1, 0]));
    // O instantâneo que se perde se refaz pela lista, com os `restaurado` dentro.
    const certo = await estado(c.combate);
    const h = await c.deps.nucleo.banco.historico(c.combate, 0);
    const r = JSON.parse(c.deps.nucleo.motor.refazer(
      Uint8Array.from(atob(h!.base.instantaneo), (x) => x.charCodeAt(0)),
      (await sql(`select m.texto from public.grid_mapa m join public.grid_combate c on c.mapa_id = m.id where c.id = '${c.combate}'`) as any[])[0].texto,
      JSON.stringify(h!.eventos)));
    assertEquals([r.hash, r.instantaneo], [certo.hash, certo.instantaneo]);
  } finally {
    await c.parar();
  }
});

Deno.test("o fechamento do Tick com esbarrão volta inteiro: o estado, a vista e o Tick seguinte", async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    await c.faz({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 3 }] });
    // Uma peça escondida no caminho: quem anda para nela, e só o Mestre sabe.
    await c.por({ escondida: true, pos: [300, 380] });
    await c.faz({ v: 1, tipo: "ordem", peca: 1, ordem: { tipo: "caminho", pontos: [[300, 460]], passo: 300, salto: false } });
    const fecho = await c.faz({ v: 1, tipo: "fechar_tick" });
    assertEquals(fecho.map((e) => e.tipo), ["tick", "esbarrou"]);
    const [n, m] = fecho.map((e) => e.seq as number);
    const vista = (await c.jogador()).abriu.vista;
    const linhas = await c.linhas();
    assertEquals(await bases(c.combate), [m, 0]);
    await c.faz(desfazer(n, m));
    assert((await c.jogador()).abriu.vista !== vista);
    assertEquals(marcas(await c.faz(restaurar(n))), [[m + 3, "restaurado", n], [m + 4, "restaurado", m]]);
    const j = await c.jogador();
    assertEquals([j.abriu.vista, await c.linhas()], [vista, linhas]);
    assert(!JSON.stringify(j).includes("esbarrou"), "o esbarrão continua só do Mestre");
    assertEquals(await bases(c.combate), [0]);
    assertEquals((await c.faz({ v: 1, tipo: "fechar_tick" }))[0].tipo, "tick");
  } finally {
    await c.parar();
  }
});

Deno.test("um gesto no meio, do Mestre ou de um jogador, e não há o que refazer: nada se grava", async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    const jogador = await jwtUsuario(U.jogador);
    const au = JSON.parse(real.numero(CHAVE, "jogadores", 1)).numero;
    const gestos: (() => Promise<unknown>)[] = [
      () => c.faz(virar(1, [0, 1])),
      async () => {
        const r = await c.pede(virar(au, [1, 0]), undefined, jogador, "jogada");
        assertEquals([r.status, r.corpo], [200, { ok: true }]);
      },
    ];
    for (const gesto of gestos) {
      const n = (await c.por({}))[0].seq as number;
      await c.faz(desfazer(n));
      await gesto();
      const antes = await estado(c.combate);
      assertEquals((await c.tenta(restaurar(n))).recusa, "nada_a_refazer");
      assertEquals(await estado(c.combate), antes);
      assertEquals(await sql(`select count(*)::int as n from public.grid_peca_guardada where combate_id = '${c.combate}'`), [{ n: 0 }]);
    }
  } finally {
    await c.parar();
  }
});

Deno.test("as recusas, os tetos, a repetição da rede e a corrida", dentro, async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    await c.faz(virar(1, [0, 1]));
    await c.faz(virar(1, [1, 0]));
    await c.faz(desfazer(3));
    await c.faz(desfazer(2));
    const antes = await estado(c.combate);
    assertEquals((await c.tenta(restaurar(3))).recusa, "nao_e_o_ultimo_desfeito");
    assertEquals(await estado(c.combate), antes);
    // Só o Mestre: o outro Mestre recebe o do combate que não existe, e a jogada não conhece o pedido.
    const outro = await c.pede(restaurar(2), undefined, await jwtUsuario(U.mestre2));
    assertEquals([outro.status, outro.corpo], [404, { erro: "combate_inexistente" }]);
    const jogada = await c.pede(restaurar(2), undefined, await jwtUsuario(U.jogador), "jogada");
    assert(jogada.status === 200 && jogada.corpo.recusa, jogada.texto);
    assertEquals(await estado(c.combate), antes);
    // A lista longa demais.
    const { config } = c.deps.nucleo;
    c.deps.nucleo.config = { ...config, maxEventosHistorico: 1 };
    assertEquals(await c.tenta(restaurar(2)), {
      recusa: "historico_longo",
      frase: "A lista dos eventos desde o último ponto de volta ficou grande demais para refazer.",
    });
    c.deps.nucleo.config = config;
    // A repetição devolve os mesmos eventos sem passar pelo motor.
    const id = crypto.randomUUID();
    const r = await c.pede(restaurar(2), id);
    assertEquals(marcas(r.corpo.eventos), [[6, "restaurado", 2]]);
    c.pedidos.n = 0;
    assertEquals((await c.pede(restaurar(2), id)).corpo.eventos, r.corpo.eventos);
    assertEquals([c.pedidos.n, await c.seq()], [0, 6]);
    // Dois pedidos iguais ao mesmo tempo: um refaz, e o outro relê e recusa. Nunca os dois.
    const dois = await Promise.all([c.pede(restaurar(3)), c.pede(restaurar(3))]);
    assertEquals(dois.map((x) => x.corpo.eventos ? "entrou" : x.corpo.recusa ?? x.corpo.erro).sort(), ["entrou", "nada_a_refazer"]);
    assertEquals(await c.seq(), 7);
  } finally {
    await c.parar();
  }
});

Deno.test("o mesmo pedido duas vezes ao mesmo tempo: as duas respostas trazem o evento, e ele entra uma vez", dentro, async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    await c.faz(virar(1, [0, 1]));
    const { banco } = c.deps.nucleo;
    let seq = 2;
    for (const [pedido, tipo] of [[desfazer(2), "desfeito"], [restaurar(2), "restaurado"]] as const) {
      const id = crypto.randomUUID();
      // A primeira chamada já carregou o combate quando a segunda entra e grava; só então ela lê o histórico.
      let segunda: Promise<any> | null = null;
      c.deps.nucleo.banco = {
        ...banco,
        historico: async (combate, base) => {
          if (segunda === null) await (segunda = c.pede(pedido, id));
          return await banco.historico(combate, base);
        },
      };
      const primeira = await c.pede(pedido, id);
      c.deps.nucleo.banco = banco;
      seq += 1;
      assertEquals(marcas(primeira.corpo.eventos ?? [primeira.corpo]), [[seq, tipo, 2]]);
      assertEquals((await segunda!).corpo, primeira.corpo);
      assertEquals(await c.seq(), seq);
      // E sem ninguém segurar nenhuma das duas.
      const outro = crypto.randomUUID();
      const inverso = tipo === "desfeito" ? restaurar(2) : desfazer(2);
      const [x, y] = await Promise.all([c.pede(inverso, outro), c.pede(inverso, outro)]);
      seq += 1;
      assertEquals(marcas(x.corpo.eventos ?? [x.corpo]), [[seq, tipo === "desfeito" ? "restaurado" : "desfeito", 2]]);
      assertEquals(y.corpo, x.corpo);
      assertEquals(await c.seq(), seq);
      if (tipo === "desfeito") seq += (await c.faz(desfazer(2))).length;
    }
  } finally {
    await c.parar();
  }
});
