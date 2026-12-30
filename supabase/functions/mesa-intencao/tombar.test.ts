// Tombar um objeto (`MESA_OBJETOS` e `MESA_CAIDO`, as duas), na função `mesa-intencao`, contra o Postgres de teste, com o WebAssembly de
// `cargo xtask mesa`.
//
//  * sem uma das chaves, ninguém tomba nada, e nada se grava, nem se diz o que o grupo não vê; o combate em que algo já tombou segue;
//  * o `cenario-tombar` inteiro no banco: os eventos, o instantâneo e a vista das fixtures, o desfazer do Tick e o que o jogador não lê;
//  * o maior Tick de quedas, 64 objetos e 960 peças embaixo de todos, grava-se e desfaz-se inteiro;
//  * a conta de `combates_com_caidos.sql` acha o combate que a função de antes não lê.

import { deBase64 } from "./motor.ts";
import { CAIDO_DESLIGADO, prepararGravacao, TOMBAR_DESLIGADO } from "./nucleo.ts";
import { cena, desfazer, PECA_1 } from "./teste_cena.ts";
import { assert, assertEquals, estado, FIXTURES, jwtUsuario, lerFixture, MAPA_TEXTO, MESA_URL, motor, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
/** A função montada tem as chaves do ambiente com que subiu. */
const MONTADA = Deno.env.get("MESA_CAIDO") === "1" && Deno.env.get("MESA_OBJETOS") === "1";
const SO_OBJETOS = Deno.env.get("MESA_OBJETOS") === "1";
const LIGADAS = { objetos: true, caido: true };
const COM_OBJETOS = Deno.readTextFileSync(new URL("mapa-objetos.json", FIXTURES));
const PASTA = "cenario-tombar";
const TOMBAR = lerFixture("intencoes/tombar.json");
const BARRIL = [[680, 420], [740, 420], [740, 480], [680, 480]];
const FECHAR = { v: 1, tipo: "fechar_tick" };
const peca = (n: number, pos: number[], dono: string | number) => ({ ...PECA_1, peca: n, corpo: { ...PECA_1.corpo, pos, dono } });
const NA_LUTA = (...pecas: number[]) => ({ v: 1, tipo: "iniciativa", rolagens: pecas.map((p) => ({ peca: p, iniciativa: 12, d6: 6 })) });

type Cena = Awaited<ReturnType<typeof cena>>;

/** Tudo o que o jogador lê, sem o que é sorteado. */
async function lido(c: Cena): Promise<string> {
  const { abriu, lotes, canal } = await c.jogador();
  const mensagens = canal.map((m: any) => [m.evento, { ...m.payload, id: null }]);
  return JSON.stringify([abriu, lotes, mensagens]).replaceAll(c.combate, "este");
}

async function doJogador(c: Cena, i: Record<string, unknown>) {
  const numero = JSON.parse(motor.numero(lerFixture("lotes/00.json").chave, "jogadores", 1)).numero;
  return await c.pede({ ...i, peca: numero }, undefined, await jwtUsuario(U.jogador), "jogada");
}

/** Pede `i` até o relógio deixar. */
async function quandoDer(c: Cena, i: unknown): Promise<any[]> {
  for (let n = 0; n < 30; n++) {
    const r = await c.tenta(i);
    if (r.eventos) return r.eventos;
    assert(String(r.recusa).startsWith("relogio"), JSON.stringify(r));
    await c.faz(FECHAR);
  }
  throw new Error("o relógio não deixou");
}

/** Fecha Ticks até um deles ter `tipo`: os eventos dele. */
async function ate(c: Cena, tipo: string): Promise<any[]> {
  for (let n = 0; n < 10; n++) {
    const e = await c.faz(FECHAR);
    if (e.some((x) => x.tipo === tipo)) return e;
  }
  throw new Error(`nenhum ${tipo}`);
}

Deno.test("sem uma das duas chaves, ninguém tomba nada, e a resposta não diz o que o grupo não vê", { ignore: MONTADA }, async () => {
  const configs = MESA_URL ? [{ objetos: SO_OBJETOS }] : [{}, { objetos: true }, { caido: true }];
  for (const config of configs) {
    // com objetos no mapa só onde a chave deles deixa abrir
    const c = await cena(config, "objetos" in config && config.objetos ? COM_OBJETOS : MAPA_TEXTO);
    try {
      await c.faz(peca(1, [400, 390], 7));
      const antes = [await estado(c.combate), await lido(c)];
      // a mesa à vista, o barril que o grupo não vê, e o que não existe
      for (const pontos of [TOMBAR.pontos, BARRIL, [[600, 600], [660, 600], [660, 660], [600, 660]]]) {
        const i = { ...TOMBAR, pontos };
        assertEquals(await c.tenta(i), TOMBAR_DESLIGADO);
        const r = await doJogador(c, i);
        assertEquals([r.status, r.corpo], [200, TOMBAR_DESLIGADO]);
      }
      assertEquals([await estado(c.combate), await lido(c)], antes);
    } finally {
      await c.parar();
    }
  }
});

Deno.test("com as duas chaves, o jogador tomba a mesa", { ignore: !!MESA_URL && !MONTADA }, async () => {
  const c = await cena(LIGADAS, COM_OBJETOS);
  try {
    await c.faz(peca(1, [400, 390], 7));
    const r = await doJogador(c, TOMBAR);
    assertEquals([r.status, r.texto], [200, '{"ok":true}']);
    const { abriu } = await c.jogador();
    assert(JSON.stringify(abriu).replaceAll("\\", "").includes('"tombado":true'));
  } finally {
    await c.parar();
  }
});

Deno.test("as chaves desligadas depois não param o combate em que algo já tombou, nem prendem no chão quem foi pego", dentro, async () => {
  const c = await cena(LIGADAS, COM_OBJETOS);
  try {
    await c.faz(peca(1, [400, 390], 7));
    await c.faz(NA_LUTA(1));
    await quandoDer(c, TOMBAR);
    // só com a declaração, e a queda ainda por vir
    c.deps.nucleo.config = { ...c.deps.nucleo.config, caido: false, objetos: false };
    await ate(c, "tombou");
    await c.faz({ v: 2, tipo: "cair", peca: 1 });
    await quandoDer(c, { v: 2, tipo: "levantar", peca: 1, como: "agora" });
  } finally {
    await c.parar();
  }
  // já caiu alguém, mas nada tombou: cair segue, e tombar não
  const d = await cena(LIGADAS, COM_OBJETOS);
  try {
    await d.faz(peca(1, [400, 390], 7));
    await d.faz({ v: 2, tipo: "cair", peca: 1 });
    d.deps.nucleo.config = { ...d.deps.nucleo.config, caido: false };
    await d.faz({ v: 2, tipo: "levantar", peca: 1, como: "agora" });
    assertEquals(await d.tenta(TOMBAR), TOMBAR_DESLIGADO);
  } finally {
    await d.parar();
  }
  const e = await cena({ objetos: true }, COM_OBJETOS);
  try {
    await e.faz(peca(1, [400, 390], 7));
    assertEquals(await e.tenta({ v: 2, tipo: "cair", peca: 1 }), CAIDO_DESLIGADO);
  } finally {
    await e.parar();
  }
});

Deno.test("o cenário do tombar, no banco: os eventos, o instantâneo, a vista e o desfazer do Tick", dentro, async () => {
  const passos = [...Deno.readDirSync(new URL(`${PASTA}/`, FIXTURES))].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
  const c = await cena(LIGADAS, COM_OBJETOS);
  try {
    for (const nome of passos.slice(1)) {
      const d = lerFixture(`${PASTA}/${nome}`);
      if (d.chamada === "vista") {
        assertEquals((await c.jogador()).abriu.vista, JSON.stringify(d.resposta.vista), nome);
        continue;
      }
      const antes = await estado(c.combate);
      const r = d.papel === "mestre" ? await c.pede(d.intencao) : await doJogador(c, d.intencao);
      const e = await estado(c.combate);
      if (d.resposta.recusa) {
        assertEquals([r.corpo.recusa, e], [d.resposta.recusa, antes], nome);
        continue;
      }
      assertEquals([e.hash, e.instantaneo], [d.resposta.hash, d.resposta.instantaneo], nome);
    }
    const { abriu, lotes, canal } = await c.jogador();
    const fim = JSON.stringify([abriu, lotes, canal]).replaceAll("\\", "");
    assert(fim.includes('"tipo":"tombar"'), "a ação da peça dele, ele vê");
    for (const x of ["tombou", "nao_tombou", "pegas", "sem_lugar", "peso", "rumo"]) assert(!fim.includes(`"${x}"`), `o jogador leu ${x}`);
  } finally {
    await c.parar();
  }
});

Deno.test("a peça que o grupo não vê tomba o que ele não vê, e nada chega ao jogador", dentro, async () => {
  const c = await cena(LIGADAS, COM_OBJETOS);
  try {
    await c.faz(peca(1, [400, 390], 7));
    const forte = peca(5, [640, 450], "mestre");
    await c.faz({ ...forte, corpo: { ...forte.corpo, fah: 60, lado: 1 } });
    const antes = await lido(c);
    const e = await c.faz({ ...TOMBAR, peca: 5, pontos: BARRIL, rumo: [1, 0] });
    assertEquals(e.map((x) => x.tipo), ["tombou"]);
    assertEquals(await lido(c), antes);
  } finally {
    await c.parar();
  }
});

/** 64 estantes, cada uma com quem a tombe, e 960 peças enormes que as 64 faixas pegam: ninguém tem lugar, e cada `tombou` leva todas. */
Deno.test("o maior Tick de quedas grava-se e desfaz-se inteiro", dentro, async () => {
  const canto = (k: number) => [2100 + (k % 8) * 600, 2100 + Math.floor(k / 8) * 400];
  const contorno = (k: number) => {
    const [x, y] = canto(k);
    return [[x, y], [x + 40, y], [x + 40, y + 100], [x, y + 100]];
  };
  const mapa = JSON.stringify({ version: 4, nome: "m", fonte: "Centelha", licenca: "x", largura: 9000, altura: 9000, regioes: [], muros: [], beiras: [] });
  const c = await cena(LIGADAS, mapa);
  try {
    const { banco } = c.deps.nucleo;
    const carregar = async () => (await banco.carregar(c.combate, U.mestre, crypto.randomUUID()))!;
    // a montagem, direto no motor: uma chamada da função por peça levaria minutos
    let agora = (await estado(c.combate)).instantaneo, hash = "", juntos: any[] = [];
    const gravar = async () => {
      const carga = await carregar();
      const g = prepararGravacao(c.deps.nucleo, carga, { eventos: juntos, hash, instantaneo: agora });
      assert(typeof g !== "string", String(g));
      const r = await banco.anexar({ ...g, combate: c.combate, autor: U.mestre, intencao: crypto.randomUUID() });
      assert(r.ok, JSON.stringify(r));
      juntos = [];
    };
    const pede = async (i: unknown) => {
      const r = JSON.parse(motor.intencao(deBase64(agora), mapa, "mestre", JSON.stringify(i)));
      assert(r.eventos, JSON.stringify([i, r]));
      [agora, hash] = [r.instantaneo, r.hash];
      juntos.push(...r.eventos);
      if (juntos.length >= 1000) await gravar();
      return r.eventos;
    };
    for (let i = 0; i < 1024; i++) {
      const tomba = i >= 960, [x, y] = canto(i - 960);
      const p = peca(i, tomba ? [x - 30, y + 50] : [4300, 3500], i % 2 ? "mestre" : 7);
      await pede({ ...p, corpo: { ...p.corpo, raio: tomba ? 25 : 3400, de_pe: tomba, fah: tomba ? 1000 : 10, chaves: null } });
    }
    for (let k = 0; k < 64; k++) await pede({ v: 2, tipo: "por_objeto", corpo: { tipo: "estante", pontos: contorno(k), altura: 200 } });
    await pede(NA_LUTA(...Array.from({ length: 1024 }, (_, i) => i)));
    const tombar = (k: number) => ({ v: 2, tipo: "tombar", peca: 960 + k, pontos: contorno(k), rumo: [1, 0] });
    const recusa = () => JSON.parse(motor.intencao(deBase64(agora), mapa, "mestre", JSON.stringify(tombar(0)))).recusa;
    for (let n = 0; n < 30 && recusa(); n++) await pede(FECHAR);
    for (let k = 0; k < 64; k++) await pede(tombar(k));
    for (let n = 0; n < 2; n++) await pede(FECHAR);
    await gravar();
    // daqui em diante, pela função
    const eventos = await c.faz(FECHAR);
    assertEquals(eventos.map((e) => e.tipo), ["tick", ...Array(64).fill("tombou")]);
    assertEquals(eventos.slice(1).map((e) => e.pegas.length), Array(64).fill(960));
    const bytes = eventos.map((e) => JSON.stringify(e).length);
    console.log(`o maior Tick de quedas: ${eventos.length} eventos, o maior de ${Math.max(...bytes)} bytes, ${bytes.reduce((a, b) => a + b)} no lote`);
    const volta = await c.faz(desfazer(eventos[0].seq, eventos.at(-1).seq));
    assertEquals(volta.length, 65);
    // o hash leva o `seq`, e não volta; o mesmo Tick, de novo, dá as mesmas quedas
    const semSeq = (l: any[]) => l.map((e) => ({ ...e, seq: 0 }));
    assertEquals(semSeq(await c.faz(FECHAR)), semSeq(eventos));
  } finally {
    await c.parar();
  }
});

Deno.test("a conta para voltar à função anterior acha o combate em que algo tombou, e o que só começou a tombar", dentro, async () => {
  const conta = Deno.readTextFileSync(new URL("../../../../../supabase/tests/combates_com_caidos.sql", FIXTURES)).replace(/^--.*$/gm, "");
  const acha = async (c: Cena) => ((await sql(conta)) as { id: string }[] | null ?? []).some((l) => l.id === c.combate);
  for (const luta of [false, true]) {
    const c = await cena(LIGADAS, COM_OBJETOS);
    try {
      await c.faz(peca(1, [400, 390], 7));
      if (luta) await c.faz(NA_LUTA(1));
      assert(!await acha(c), "antes, fora da lista");
      const e = await quandoDer(c, TOMBAR);
      assertEquals(e.map((x) => x.tipo), [luta ? "relogio" : "tombou"]);
      assert(await acha(c), "na lista");
    } finally {
      await c.parar();
    }
  }
});
