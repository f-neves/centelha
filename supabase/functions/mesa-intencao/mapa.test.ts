// O mapa dos jogadores (ADR 0018, item 12) e a primeira vista, na função
// `mesa-intencao`, contra o Postgres de teste atrás de um PostgREST de verdade, com o
// WebAssembly de `cargo xtask mesa`.
//
// O que se prova aqui:
//  * o combate já nasce com a vista e o mapa das fixtures, byte a byte, e o jogador os
//    lê antes da primeira intenção;
//  * na partida inteira, o mapa guardado é sempre o que o motor daria no estado de agora,
//    e o `mseq` só anda quando o texto muda;
//  * o Mestre revela, desfaz e revela: a mensagem do mapa sai antes do lote, com o
//    `aseq` dele, e as portas da vista são as aberturas do mapa;
//  * o Mestre completa a ação que abre a secreta à vista, desfaz e refaz: o mapa troca nos
//    três, e o jogador não fica sabendo que foi completada;
//  * a secreta que ninguém revelou não aparece em nada do que o jogador lê, nem aberta;
//  * a falha do motor não grava nada; o combate de antes ganha o mapa na primeira
//    intenção, do Mestre ou de um jogador.

import { mapaDosJogadores, mexeNoMapa, primeiraVista } from "./projecao.ts";
import type { Evento, Motor } from "./tipos.ts";
import {
  assert,
  assertEquals,
  chamar,
  criarDeps,
  estado,
  jwtUsuario,
  lerFixture,
  MAPA_TEXTO,
  MESA_URL,
  motor,
  novaMesa,
  rpcComo,
  servir,
  sql,
  U,
} from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const MAPA_FECHADO = JSON.stringify(lerFixture("mapa-jogadores/00.json").resposta.mapa);
const REVELADA = lerFixture("mapa-jogadores/revelada.json");
const MAPA_REVELADO = JSON.stringify(REVELADA.resposta.mapa);
const PASSOS = [...Deno.readDirSync(new URL("../../../crates/centelha-grid/tests/fixtures/mesa/cenario/", import.meta.url))]
  .map((e) => e.name).filter((n) => n.endsWith(".json")).sort();

interface Cena {
  url: string;
  parar: () => Promise<void>;
  mesa: string;
  mapa: string;
  combate: string;
  jwt: string;
  mestre: (intencao: unknown) => Promise<any>;
}

async function cena(troca: Partial<Motor> = {}): Promise<Cena> {
  const deps = criarDeps();
  deps.nucleo.motor = { ...deps.nucleo.motor, ...troca };
  const s = servir(deps);
  const jwt = await jwtUsuario(U.mestre);
  const { mesa, mapa } = await novaMesa();
  const r = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(r.status, 201, JSON.stringify(r.corpo));
  const combate = r.corpo.combate as string;
  return {
    url: s.url,
    parar: s.parar,
    mesa,
    mapa,
    combate,
    jwt,
    mestre: async (i) => {
      const x = await chamar(s.url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify(i));
      assert(x.status === 200 && x.corpo.eventos, `${JSON.stringify(i)}: ${JSON.stringify(x.corpo)}`);
      return x.corpo;
    },
  };
}

const porta = (acao: string) => ({ v: 1, tipo: "porta", peca: null, muro: 2, acao });
const desfazer = (evento: number) => ({ v: 1, tipo: "desfazer", evento });

async function abrir(combate: string): Promise<any> {
  const r = await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate });
  assertEquals(r.status, 200, JSON.stringify(r.corpo));
  return r.corpo;
}

async function canal(combate: string): Promise<{ evento: string; payload: any }[]> {
  return ((await sql(`select public.teste_canal('${combate}') as m`)) as any[])[0].m;
}

/** O que o motor dá no estado de agora, sem passar pela função. */
async function doMotor(combate: string): Promise<string> {
  const e = await estado(combate);
  const r = JSON.parse(motor.mapa_jogadores(Uint8Array.from(atob(e.instantaneo), (ch) => ch.charCodeAt(0)), MAPA_TEXTO));
  return JSON.stringify(r.mapa);
}

/** As pontas das aberturas do mapa e as das portas da vista, com o número do muro: têm de ser as mesmas. */
function conferirPortas(aberto: any, quando: string): void {
  const doMapa = JSON.parse(aberto.mapa.t).muros
    .map((m: any, muro: number) => ({ muro, pontas: [m.de, m.ate], tipo: m.tipo }))
    .filter((m: any) => m.tipo !== undefined).map(({ muro, pontas }: any) => ({ muro, pontas }));
  const daVista = JSON.parse(aberto.vista).portas.map(({ muro, pontas }: any) => ({ muro, pontas }));
  assertEquals(daVista, doMapa, `${quando}: as portas da vista são as aberturas do mapa`);
}

Deno.test("o combate nasce com a vista e o mapa das fixtures, e o jogador os lê antes da primeira intenção", async () => {
  const c = await cena();
  try {
    const a = await abrir(c.combate);
    const f = lerFixture("vistas/00.json").resposta;
    assertEquals([a.aseq, a.vista, a.hash_visao], [0, JSON.stringify(f.vista), f.hash_visao]);
    assertEquals(a.mapa, { m: 1, a: 0, t: MAPA_FECHADO });
    conferirPortas(a, "ao abrir");
    assertEquals(await canal(c.combate), [], "abrir não manda mensagem");
  } finally {
    await c.parar();
  }
});

Deno.test("revelar, desfazer e revelar: o mapa troca com o aseq do lote, e a mensagem sai antes dele", async () => {
  const c = await cena();
  try {
    // Abrir a secreta sem ninguém ver não muda nada para os jogadores.
    await c.mestre(porta("abrir"));
    assertEquals((await abrir(c.combate)).mapa.m, 1);
    await c.mestre(porta("fechar"));
    assertEquals(await canal(c.combate), [], "a secreta que abre e fecha não deixa rastro");

    const passos: [unknown, number, string][] = [
      [porta("revelar"), 2, MAPA_REVELADO],
      [desfazer(3), 3, MAPA_FECHADO],
      [porta("revelar"), 4, MAPA_REVELADO],
    ];
    let aseq = 0;
    for (const [intencao, m, texto] of passos) {
      const antes = (await canal(c.combate)).length;
      await c.mestre(intencao);
      aseq++;
      const quando = `mseq ${m}`;
      const novas = (await canal(c.combate)).slice(antes);
      assertEquals(novas.map((x) => x.evento), ["mapa", "lote"], quando);
      const { id: _, ...payload } = novas[0].payload;
      assertEquals(payload, { m, a: aseq, t: texto }, quando);
      assertEquals(novas[1].payload.a, aseq, quando);
      const a = await abrir(c.combate);
      assertEquals([a.aseq, a.mapa], [aseq, { m, a: aseq, t: texto }], quando);
      conferirPortas(a, quando);
    }
    // Quem perdeu o canal alcança pelo mesmo pedido dos lotes.
    const lotes = (m: number | null) =>
      rpcComo(U.jogador, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: 0, p_nseq: null, p_mseq: m });
    const atras = (await lotes(1)).corpo;
    assertEquals([atras.lotes.length, atras.mseq, atras.mapa], [3, 4, { m: 4, a: 3, t: MAPA_REVELADO }]);
    assertEquals((await lotes(4)).corpo.mapa, null, "quem tem o de agora não o recebe de novo");
  } finally {
    await c.parar();
  }
});

Deno.test("a partida das fixtures inteira: o mapa guardado é o do motor a cada passo, e só anda quando muda", async () => {
  const c = await cena();
  try {
    let antes = (await abrir(c.combate)).mapa;
    let passos = 0;
    for (const nome of PASSOS) {
      const d = lerFixture(`cenario/${nome}`);
      if ((d.chamada !== "intencao" && d.chamada !== "desfazer") || d.papel !== "mestre") continue;
      const r = await chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() }, JSON.stringify(d.intencao));
      assertEquals(r.status, 200, `${nome}: ${JSON.stringify(r.corpo)}`);
      const a = await abrir(c.combate);
      assertEquals(a.mapa.t, await doMotor(c.combate), nome);
      assertEquals(a.mapa.m, antes.m + (a.mapa.t === antes.t ? 0 : 1), `${nome}: o mseq só anda com o texto`);
      conferirPortas(a, nome);
      antes = a.mapa;
      passos++;
    }
    assert(passos >= 25, `só ${passos} passos do Mestre`);
  } finally {
    await c.parar();
  }
});

Deno.test("completar a ação que revela a secreta, desfazer e refazer: o mapa troca nos três, com o aseq do lote", async () => {
  const c = await cena();
  try {
    const dir = new URL("../../../crates/centelha-grid/tests/fixtures/mesa/cenario-completar/", import.meta.url);
    const nomes = [...Deno.readDirSync(dir)].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
    const trocas: string[] = [];
    let antes = (await abrir(c.combate)).mapa;
    for (const nome of nomes.slice(1)) {
      const d = lerFixture(`cenario-completar/${nome}`);
      const mensagens = (await canal(c.combate)).length;
      const r = await c.mestre(d.intencao);
      assertEquals([r.eventos, r.hash], [d.resposta.eventos, d.resposta.hash], nome);
      const a = await abrir(c.combate);
      assertEquals(a.mapa.t, await doMotor(c.combate), nome);
      conferirPortas(a, nome);
      const vieram = (await canal(c.combate)).slice(mensagens);
      const novas = vieram.map((x) => x.evento);
      if (a.mapa.t !== antes.t) {
        trocas.push(d.resposta.eventos[0].tipo);
        assertEquals([a.mapa.m, a.mapa.a, novas], [antes.m + 1, a.aseq, ["mapa", "lote"]], nome);
        assertEquals(vieram.map((x) => x.payload.a), [a.aseq, a.aseq], `${nome}: as duas mensagens são do mesmo lote`);
        assertEquals(a.mapa.t, trocas.length === 2 ? MAPA_FECHADO : MAPA_REVELADO, nome);
      } else {
        assertEquals([a.mapa, novas.includes("mapa")], [antes, false], nome);
      }
      antes = a.mapa;
    }
    assertEquals(trocas, ["completada", "desfeito", "restaurado"]);
    const lotes = await rpcComo(U.jogador, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: 0 });
    assert(lotes.status === 200 && lotes.corpo.lotes.length > 0, `o jogador lê os lotes: ${JSON.stringify(lotes)}`);
    const lido = JSON.stringify([await abrir(c.combate), lotes.corpo, await canal(c.combate)]);
    for (const x of ["completada", "restaurado", "caminhos"]) assert(!lido.includes(x), `o jogador leu ${x}`);
  } finally {
    await c.parar();
  }
});

Deno.test("a secreta não revelada, aberta ou fechada, não aparece em nada do que o jogador lê", async () => {
  const c = await cena();
  const nomeSecreto = ["[500,500],[500,600]", '"ate":[500,600]', '"secreta":true'];
  try {
    const tudo = async () =>
      JSON.stringify([
        await abrir(c.combate),
        (await rpcComo(U.jogador, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: 0 })).corpo,
        await canal(c.combate),
      ]).replaceAll("\\", "");
    await c.mestre(porta("abrir"));
    await c.mestre(lerFixture("cenario/02-por-a-peca-1.json").intencao);
    const fechado = await tudo();
    for (const x of nomeSecreto) assert(!fechado.includes(x), `o jogador leu ${x}`);
    // E a prova de que a procura acha: revelada, as pontas aparecem.
    await c.mestre(porta("revelar"));
    const aberto = await tudo();
    assert(aberto.includes(nomeSecreto[0]) && aberto.includes(nomeSecreto[1]) && !aberto.includes(nomeSecreto[2]));
  } finally {
    await c.parar();
  }
});

Deno.test("a falha do motor no mapa recusa tudo, na abertura e na revelação, sem gravar", dentro, async () => {
  const tortos: [string, Partial<Motor>][] = [
    ["erro do motor", { mapa_jogadores: () => '{"erro":"mapa_errado","frase":"x"}' }],
    ["resposta cortada", { mapa_jogadores: () => '{"mapa":{"version":3}' }],
    ["resposta com sobra", { mapa_jogadores: () => '{"mapa":{"version":3},"x":1}' }],
    ["mapa que não é objeto", { mapa_jogadores: () => '{"mapa":null}' }],
    ["erro na vista", { vista: () => '{"erro":"mapa_errado","frase":"x"}' }],
    ["vista cortada", { vista: () => '{"vista":{"pecas":[],"marcas":[]}}' }],
    ["vista com peça", { vista: () => '{"vista":{"pecas":[{"peca":1}],"marcas":[]},"hash_visao":"0123456789abcdef"}' }],
  ];
  const original = console.error;
  const log: string[] = [];
  console.error = (...a: unknown[]) => void log.push(a.join(" "));
  try {
    for (const [nome, troca] of tortos) {
      const deps = criarDeps();
      deps.nucleo.motor = { ...deps.nucleo.motor, ...troca };
      const s = servir(deps);
      try {
        const { mesa, mapa } = await novaMesa();
        const r = await chamar(s.url, await jwtUsuario(U.mestre), { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
        assertEquals([r.status, r.corpo], [500, { erro: "projecao" }], nome);
        assertEquals(await sql(`select id from public.grid_combate where mesa_id = '${mesa}'`), [], nome);
        const codigo = nome.startsWith("erro") ? "mapa_errado" : nome === "vista com peça" ? "nasceu_com_peca" : "resposta_torta";
        assertEquals(log.splice(0), [`mesa-intencao: projecao ${codigo}`], `${nome}: o log diz o código`);
      } finally {
        await s.parar();
      }
    }
    // Na revelação: o motor que abriu o combate direito falha depois.
    let falha = false;
    const c = await cena({ mapa_jogadores: (i, m) => falha ? '{"erro":"mapa_errado"}' : motor.mapa_jogadores(i, m) });
    try {
      falha = true;
      const antes = [await abrir(c.combate), (await estado(c.combate)).seq];
      const r = await chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id: crypto.randomUUID() }, JSON.stringify(porta("revelar")));
      assertEquals([r.status, r.corpo], [500, { erro: "projecao" }]);
      assertEquals([await abrir(c.combate), (await estado(c.combate)).seq], antes, "nada gravado");
      // A intenção que não mexe no mapa nem chama o motor para ele.
      await c.mestre(porta("abrir"));
    } finally {
      await c.parar();
    }
  } finally {
    console.error = original;
  }
});

Deno.test("o mapa dos jogadores acima do teto não abre combate", dentro, async () => {
  const deps = criarDeps();
  const grande = `{"mapa":{"nome":"${"é".repeat(2 * 1024 * 1024)}"}}`; // 4 MiB só de nome, em UTF-8
  deps.nucleo.motor = { ...deps.nucleo.motor, mapa_jogadores: () => grande };
  const s = servir(deps);
  try {
    const { mesa, mapa } = await novaMesa();
    const r = await chamar(s.url, await jwtUsuario(U.mestre), { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
    assertEquals([r.status, r.corpo], [413, { erro: "mapa_grande" }]);
  } finally {
    await s.parar();
  }
});

Deno.test("o combate de antes do mapa ganha o dele na primeira intenção, do Mestre ou de um jogador", async () => {
  const c = await cena();
  try {
    const n = ((await rpcComo(U.mestre, "grid_jogadores_da_mesa", { p_mesa: c.mesa })).corpo as any[])
      .find((x) => x.usuario === U.jogador).n;
    const peca = structuredClone(lerFixture("cenario/02-por-a-peca-1.json").intencao);
    const texto = JSON.stringify(peca).replace(/"dono":7\b/, `"dono":${n}`);
    const apagar = () => sql(`delete from public.grid_mapa_jogadores where combate_id = '${c.combate}'`);
    await apagar();
    assertEquals((await abrir(c.combate)).mapa, null);
    await c.mestre(JSON.parse(texto));
    assertEquals((await abrir(c.combate)).mapa, { m: 1, a: 1, t: MAPA_FECHADO });
    await apagar();
    const minha = JSON.parse((await abrir(c.combate)).vista).pecas.find((p: any) => p.dono === n);
    assert(minha, "a peça é do jogador");
    const r = await chamar(c.url, await jwtUsuario(U.jogador), { acao: "jogada", combate: c.combate, id: crypto.randomUUID() },
      JSON.stringify({ v: 1, tipo: "virar", peca: minha.peca, direcao: [-1, 1] }));
    assertEquals([r.status, r.corpo], [200, { ok: true }]);
    assertEquals((await abrir(c.combate)).mapa, { m: 1, a: 2, t: MAPA_FECHADO });
  } finally {
    await c.parar();
  }
});

Deno.test("a primeira vista não depende da chave, e o texto do mapa sai sem reescrever", dentro, () => {
  const novo = JSON.parse(motor.novo_combate(MAPA_TEXTO, "simplificado"));
  const p = primeiraVista(motor, MAPA_TEXTO, novo.instantaneo, false);
  const bytes = Uint8Array.from(atob(novo.instantaneo), (ch) => ch.charCodeAt(0));
  for (const chave of ["000102030405060708090a0b0c0d0e0f", "f".repeat(32)]) {
    assertEquals(motor.vista(bytes, MAPA_TEXTO, "jogadores", "", chave),
      `{"vista":${p.vista},"hash_visao":"${p.hashVisao}"}`, "com qualquer chave, a mesma vista");
  }
  assertEquals(`{"mapa":${mapaDosJogadores(motor, MAPA_TEXTO, novo.instantaneo, false)}}`, motor.mapa_jogadores(bytes, MAPA_TEXTO));
  const comEspaco = { ...motor, mapa_jogadores: () => '{"mapa":{ "nome" : "a}\\"b" }}' };
  assertEquals(mapaDosJogadores(comEspaco, MAPA_TEXTO, novo.instantaneo, false), '{ "nome" : "a}\\"b" }');

  const e = (x: object) => ({ v: 1, seq: 1, ...x }) as Evento;
  assert(mexeNoMapa([e({ tipo: "movida" }), e({ tipo: "porta", revelou: true })]));
  assert(mexeNoMapa([e({ tipo: "desfeito", evento: 1 })]) && mexeNoMapa([e({ tipo: "restaurado", evento: 1 })]));
  // a secreta que o Mestre quebra à vista do grupo
  assert(mexeNoMapa([e({ tipo: "porta_ajustada", revelou: true })]) && !mexeNoMapa([e({ tipo: "porta_ajustada", revelou: false })]));
  assert(mexeNoMapa([e({ tipo: "porta_golpeada", revelou: true })]) && !mexeNoMapa([e({ tipo: "porta_golpeada", revelou: false })]));
  // a secreta que se revela no fechamento do Tick
  const tick = (portas: unknown) => mexeNoMapa([e({ tipo: "tick", portas })]);
  assert(tick([[1, "fechada", false], [2, "aberta", true]]));
  assert(!tick([[1, "fechada", false]]) && !tick([]) && !tick(undefined));
  // e na ação que o Mestre completa
  assert(mexeNoMapa([e({ tipo: "completada", peca: 3, portas: [[2, "aberta", true]] })]));
  assert(!mexeNoMapa([e({ tipo: "completada", peca: 3, portas: [[1, "fechada", false]] }), e({ tipo: "completada", peca: 3 })]));
  assert(!mexeNoMapa([e({ tipo: "movida", portas: [[2, "aberta", true]] })]));
  assert(!mexeNoMapa([e({ tipo: "porta", revelou: false }), e({ tipo: "movida", revelou: true })]) && !mexeNoMapa([]));
});
