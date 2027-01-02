// A Vida e as condições das peças (`MESA_VIDA`, ADR 0021), na função `mesa-intencao`, contra o Postgres de teste, com o WebAssembly
// de `cargo xtask mesa`.
//
//  * com a chave desligada, nenhum gesto se grava; o combate que já tem Vida segue, com o levantar-se junto;
//  * a peça entra com a Vida da ficha, da criatura, do enxame ou a que o Mestre digitou, e a `metade` fica só com ele;
//  * o que o grupo não vê da Vida não muda a vista, o `aseq` nem o canal, e não aparece em resposta, erro ou log;
//  * a conta de `combates_com_vida.sql` acha o combate que a função de antes não lê.

import { criarBanco } from "./banco.ts";
import { CAIDO_DESLIGADO, lerChaves, temCaido, VIDA_DESLIGADA } from "./nucleo.ts";
import { cena, desfazer, PECA_1, restaurar, virar } from "./teste_cena.ts";
import { assert, assertEquals, estado, FIXTURES, jwtUsuario, lerFixture, MESA_URL, motor, restComo, rpcComo, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
/** A função montada tem as chaves do ambiente com que subiu. */
const MONTADA = Deno.env.get("MESA_VIDA") === "1" && Deno.env.get("MESA_CAIDO") === "1";
const desligada = { ignore: MONTADA };
const ligada = { ignore: !!MESA_URL && !MONTADA };
const LIGADA = { caido: true, vida: true };

const GESTOS = [
  "ferir",
  "ferir-so-derrubar",
  "curar",
  "curar-agravado",
  "ajustar-vida",
  "ajustar-vida-tirar",
  "marcar",
  "marcar-oculta",
  "desmarcar",
  "nao-desmaia",
  "nao-desmaia-desligar",
  "mostrar-vida",
  "por-com-vida",
].map((nome) => lerFixture(`intencoes/${nome}.json`));
const POR_COM_VIDA = GESTOS.at(-1);

const versao = (b64: string) => atob(b64).charCodeAt(3);
const inteira = (maxima: number) => ({ maxima, nao_letal: 0, letal: 0, agravado: 0 });
const ferir = (peca: number, dano: number) => ({ v: 2, tipo: "ferir", peca, dano, marca: "letal", so_derrubar: false });
const curar = (peca: number, cura: number) => ({ v: 2, tipo: "curar", peca, cura, agravado: false });
const ajustar = (peca: number, vida: unknown) => ({ v: 2, tipo: "ajustar_vida", peca, vida });
const marcar = (peca: number, a_vista: boolean) => ({ v: 2, tipo: "marcar", peca, condicao: "sangrando", a_vista });
const naoDesmaia = (peca: number, sim: boolean) => ({ v: 2, tipo: "nao_desmaia", peca, sim });
const levantar = (peca: number, como = "acao") => ({ v: 2, tipo: "levantar", peca, como });
const aPeca = (tipo: string, peca: number) => ({ v: 1, tipo, peca });
const improvisada = (vida?: unknown) => ({ tipo: "improvisada", raciocinio: 2, prontidao: 1, destreza: 3, ...(vida === undefined ? {} : { vida }) });
const criatura = (id: string) => ({ tipo: "criatura", id });
/** Do outro lado do muro: a peça 1 não a vê. */
const LONGE = [800, 200];
const PERTO = [420, 200];

type Cena = Awaited<ReturnType<typeof cena>>;

/** Tudo o que o jogador lê, sem o que é sorteado. */
async function lido(c: Cena): Promise<string> {
  const { abriu, lotes, canal } = await c.jogador();
  const mensagens = canal.map((m: any) => [m.evento, { ...m.payload, id: null }]);
  return JSON.stringify([abriu, lotes, mensagens]).replaceAll(c.combate, "este");
}

async function doJogador(c: Cena, i: Record<string, unknown> & { peca: number }) {
  const numero = JSON.parse(motor.numero(lerFixture("lotes/00.json").chave, "jogadores", i.peca)).numero;
  return await c.pede({ ...i, peca: numero }, undefined, await jwtUsuario(U.jogador), "jogada");
}

const daPeca = (c: Cena, resto: Record<string, unknown>) =>
  c.pede({ peca: 40, nome: "Peça", pos: PERTO, direcao: [1, 0], lado: 1, dono: "mestre", escondida: false, origem: improvisada(), ...resto },
    undefined, undefined, "por_peca");

function desligar(c: Cena, config = { caido: false, vida: false }): { leituras: number } {
  const conta = { leituras: 0 };
  const { nucleo } = c.deps, { banco } = nucleo;
  nucleo.config = { ...nucleo.config, ...config };
  nucleo.banco = { ...banco, historico: (...a) => (conta.leituras++, banco.historico(...a)) };
  return conta;
}

// ------------------------------------------------------------------- a chave

Deno.test("a chave só liga com o valor 1 e com a de cair, e sozinha avisa no log", () => {
  const avisos: string[] = [];
  const { warn } = console;
  console.warn = (...a) => void avisos.push(a.join(" "));
  try {
    const chaves = (env: Record<string, string>) => lerChaves((n) => env[n]);
    const nada = { chao: false, objetos: false, caido: false, vida: false, parede: false };
    assertEquals(chaves({}), nada);
    assertEquals(chaves({ MESA_VIDA: "true", MESA_CAIDO: "1" }), { ...nada, caido: true });
    assertEquals(chaves({ MESA_VIDA: "1", MESA_CAIDO: "1", MESA_CHAO: "1" }), { ...nada, chao: true, caido: true, vida: true });
    assertEquals(avisos, []);
    assertEquals(chaves({ MESA_VIDA: "1", MESA_OBJETOS: "1" }), { ...nada, objetos: true });
    assertEquals(avisos.length, 1);
    // a da parede, só com as duas
    const duas = { MESA_VIDA: "1", MESA_CAIDO: "1" };
    assertEquals(chaves({ ...duas, MESA_PAREDE: "1" }), { ...nada, caido: true, vida: true, parede: true });
    assertEquals(chaves({ ...duas, MESA_PAREDE: "sim" }), { ...nada, caido: true, vida: true });
    assertEquals(avisos.length, 1);
    assertEquals(chaves({ MESA_CAIDO: "1", MESA_PAREDE: "1" }), { ...nada, caido: true });
    assertEquals(avisos.length, 2);
  } finally {
    console.warn = warn;
  }
});

for (const [nome, config] of [["desligada", {}], ["sem a de cair", { vida: true }]] as const) {
  Deno.test(`com a chave ${nome}, nenhum gesto da Vida nem das condições se grava`, desligada, async () => {
    const c = await cena(config);
    try {
      await c.faz(PECA_1);
      const antes = await estado(c.combate);
      for (const i of GESTOS) assertEquals(await c.tenta(i), VIDA_DESLIGADA, i.tipo);
      assertEquals(await c.tenta({ ...POR_COM_VIDA, v: 2, tipo: "por_escondida" }), VIDA_DESLIGADA);
      assertEquals((await daPeca(c, { origem: improvisada(30) })).corpo, VIDA_DESLIGADA);
      assertEquals(await estado(c.combate), antes);
      // ao jogador responde o motor, o mesmo na peça dele e na que não existe
      for (const peca of [1, 9]) {
        const r = await c.pede({ ...GESTOS[0], peca }, undefined, await jwtUsuario(U.jogador), "jogada");
        assertEquals([r.status, r.corpo.recusa], [200, "so_mestre"]);
      }
      assertEquals(await estado(c.combate), antes);
      // sem a Vida no corpo, a peça entra como sempre
      const { vida: _, ...corpo } = POR_COM_VIDA.corpo;
      assertEquals((await c.faz({ ...POR_COM_VIDA, corpo })).map((e) => e.tipo), ["colocada"]);
      const [e] = await c.por({ peca: 8, pos: LONGE, origem: criatura("goblin") });
      assertEquals([e.tipo, "vida" in e.corpo], ["colocada", false]);
      assertEquals(versao((await estado(c.combate)).instantaneo), 3);
    } finally {
      await c.parar();
    }
  });
}

Deno.test("as chaves desligadas depois não param o combate que já tem Vida: a desmaiada acorda e se levanta", dentro, async () => {
  for (const quem of ["mestre", "jogador"]) {
    const c = await cena(LIGADA);
    try {
      await c.faz(PECA_1);
      await c.faz(ajustar(1, inteira(20)));
      const [e] = await c.faz(ferir(1, 25));
      assertEquals(e.caiu, true);
      const conta = desligar(c);
      const manda = async (i: any) => (quem === "mestre" ? await c.pede(i) : await doJogador(c, i)).corpo;
      assertEquals((await manda(levantar(1))).recusa, "desmaiada", quem);
      await c.faz(curar(1, 10));
      const r = await manda(levantar(1));
      assertEquals(r.recusa, undefined, JSON.stringify(r));
      assertEquals(conta.leituras, 2, "só o levantar-se lê o histórico");
      // derrubar pelo Cair segue recusado; a Vida derruba, e a peça nova entra com a dela
      assertEquals(await c.tenta({ v: 2, tipo: "cair", peca: 1 }), CAIDO_DESLIGADO);
      const leu = conta.leituras;
      assertEquals((await c.faz(ferir(1, 10)))[0].caiu, true);
      assertEquals(conta.leituras, leu, "o gesto da Vida não lê o histórico");
      const [posta] = await c.por({ peca: 8, pos: LONGE, origem: improvisada(30) });
      assertEquals(posta.corpo.vida, inteira(30));
      // sem Vida nenhuma, a chave volta a valer
      await c.faz(ajustar(8, null));
      await c.faz(ajustar(1, null));
      assertEquals(await c.tenta(ajustar(1, inteira(20))), VIDA_DESLIGADA);
    } finally {
      await c.parar();
    }
  }
});

Deno.test("com as chaves desligadas, a resposta ao jogador não diz que há Vida, queda ou marca de outra peça", dentro, async () => {
  const CAIDA = { ...PECA_1, corpo: { ...PECA_1.corpo, de_pe: false } };
  const recebe = async (antes: unknown[], semVista = false) => {
    const c = await cena(LIGADA);
    try {
      await c.faz(CAIDA);
      await c.por({ peca: 5, pos: PERTO });
      for (const i of antes) await c.faz(i);
      if (semVista) await sql(`update public.grid_vista set vista = '{}' where combate_id = '${c.combate}'`);
      const conta = desligar(c);
      const respostas = [];
      for (const peca of [1, 5, 99]) {
        const r = await doJogador(c, levantar(peca));
        respostas.push([r.status, r.texto]);
      }
      return [respostas, conta.leituras];
    } finally {
      await c.parar();
    }
  };
  const igual = [200, JSON.stringify(CAIDO_DESLIGADO)];
  const segredos = [[ajustar(5, inteira(30)), ferir(5, 4)], [marcar(5, false)], [marcar(1, false)], [ajustar(5, inteira(5)), ferir(5, 9)]];
  for (const semVista of [false, true]) {
    const nada = await recebe([], semVista);
    assertEquals(nada, [[igual, igual, igual], semVista ? 3 : 1]);
    for (const s of segredos) assertEquals(await recebe(s, semVista), nada, JSON.stringify(s));
  }
});

Deno.test("a queda se reconhece em cada evento da Vida que derruba ou levanta", dentro, () => {
  const evento = (nome: string) => lerFixture(`eventos/${nome}.json`);
  for (const n of ["caida", "de-pe", "relogio-levantar", "vida-caiu", "nao-desmaia-caiu", "nao-desmaia-de-pe"]) assert(temCaido([evento(n)]), n);
  const outros = ["colocada", "colocada-com-vida", "vida-letal", "vida-curar", "vida-tirada", "nao-desmaia", "condicao-a-vista",
    "vida-dos-inimigos", "peca-devolvida", "peca-devolvida-com-vida", "peca-devolvida-nao-desmaia", "peca-devolvida-tirada", "tick"];
  for (const n of outros) assert(!temCaido([evento(n)]), n);
  const vida = { ...inteira(30), nao_letal: 10, letal: 20 };
  const entra = evento("colocada-com-vida"), volta = evento("peca-devolvida-com-vida");
  assert(temCaido([{ ...entra, corpo: { ...entra.corpo, vida } }]), "entra desmaiada");
  assert(temCaido([{ ...volta, estado: { ...volta.estado, vida } }]), "volta desmaiada");
  assert(!temCaido([{ ...volta, estado: { ...volta.estado, vida, nao_desmaia: true } }]), "volta de pé, sem desmaiar");
});

// --------------------------------------------------------------- pôr a peça

Deno.test("a peça entra com a Vida dela, e a metade fica só com o Mestre", ligada, async () => {
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    const id = crypto.randomUUID();
    const ficha = { raca: "orc", corpo: { altura: 1.8, massa: 90 }, atributos: { raciocinio: 3, destreza: 4, forca: 3, vigor: 4 }, equipamento: {} };
    await sql(`insert into public.personagens (id, nome, dono_id, mesa_id, status, ficha)
      values ('${id}', 'Ficha', '${U.jogador}', '${c.mesa}', 'aprovado', '${JSON.stringify(ficha)}'::jsonb)`);
    // o orc: 25 + Vigor × 3, e o Vigor outra vez
    const casos: [number, unknown, number, number][] = [
      [10, { tipo: "ficha", id }, 41, 20],
      [11, criatura("goblin"), 26, 13],
      [12, criatura("enxame-de-ratos"), 28, 14],
      [13, improvisada(35), 35, 18],
      [14, improvisada(10_000), 10_000, 5_000],
    ];
    let y = 100;
    for (const [peca, origem, maxima, metade] of casos) {
      const r = await daPeca(c, { peca, origem, pos: [400, y += 70], escondida: peca === 13 });
      const colocada = r.corpo.eventos?.[0];
      assertEquals([colocada?.tipo, colocada?.corpo.vida], ["colocada", inteira(maxima)], r.texto);
      assertEquals(r.corpo.peca.numeros.vida, { maxima, metade });
      assert(!JSON.stringify(r.corpo.eventos).includes("metade"));
    }
    // a improvisada sem Vida entra sem ela
    const sem = await daPeca(c, { peca: 15, pos: LONGE });
    assertEquals(["vida" in sem.corpo.eventos[0].corpo, sem.corpo.peca.numeros.vida], [false, null]);
    const antes = await estado(c.combate);
    for (const vida of [0, -1, 10_001]) {
      const r = await daPeca(c, { peca: 16, pos: LONGE, origem: improvisada(vida) });
      assertEquals([r.status, r.corpo.recusa], [200, "improvisada_fora_do_limite"], `${vida}`);
    }
    for (const vida of [2.5, "30", null, { maxima: 3 }]) {
      const r = await daPeca(c, { peca: 16, pos: LONGE, origem: improvisada(vida) });
      assertEquals([r.status, r.corpo.erro], [400, "por_peca_invalida"], JSON.stringify(vida));
    }
    assertEquals((await daPeca(c, { peca: 16, origem: { ...criatura("goblin"), vida: 3 } })).status, 400);
    assertEquals(await estado(c.combate), antes);
    // o grupo não lê a Vida de nenhuma, e desfazer o pôr leva a Vida junto
    const doGrupo = await lido(c);
    for (const x of ["metade", "maxima"]) assert(!doGrupo.includes(x), x);
    const [posta] = await c.por({ peca: 17, pos: [800, 400], origem: improvisada(9) });
    await c.faz(desfazer(posta.seq));
    const semPeca = (await c.tenta(ferir(99, 1))).recusa;
    assertEquals([(await c.tenta(ferir(17, 1))).recusa, semPeca !== undefined], [semPeca, true]);
  } finally {
    await c.parar();
  }
});

Deno.test("o cenário inteiro, no banco: os eventos, o instantâneo e a vista das fixtures", dentro, async () => {
  const pasta = "cenario-vida";
  const passos = [...Deno.readDirSync(new URL(`${pasta}/`, FIXTURES))].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
  const c = await cena(LIGADA);
  try {
    for (const nome of passos.slice(1)) {
      const d = lerFixture(`${pasta}/${nome}`);
      if (d.chamada === "vista") {
        assertEquals((await c.jogador()).abriu.vista, JSON.stringify(d.resposta.vista), nome);
        continue;
      }
      const antes = await estado(c.combate);
      const r = d.papel === "mestre" ? await c.pede(d.intencao)
        : d.intencao.peca === undefined ? await c.pede(d.intencao, undefined, await jwtUsuario(U.jogador), "jogada")
        : await doJogador(c, d.intencao);
      const e = await estado(c.combate);
      if (d.resposta.recusa) assertEquals([r.corpo.recusa, e], [d.resposta.recusa, antes], nome);
      else assertEquals([e.hash, e.instantaneo], [d.resposta.hash, d.resposta.instantaneo], nome);
    }
  } finally {
    await c.parar();
  }
});

// ------------------------------------------------------------------ o sigilo

Deno.test("o que o grupo não vê da Vida deixa a vista, o aseq e o canal parados, também ao desfazer", ligada, async () => {
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    await c.por({ peca: 5, pos: PERTO, origem: improvisada(7777) });
    await c.por({ peca: 6, pos: LONGE, origem: improvisada(7777) });
    await c.por({ peca: 7, pos: [300, 380], escondida: true, origem: improvisada(7777) });
    const { pecas } = JSON.parse((await c.jogador()).abriu.vista);
    assertEquals(pecas.length, 2, "o jogador vê a dele e a 5");
    let antes = await lido(c);
    const parado = async (i: unknown) => {
      const eventos = await c.faz(i);
      assertEquals(await lido(c), antes, JSON.stringify(i));
      return eventos;
    };
    for (const peca of [5, 6, 7]) {
      // ferir sem chegar a zero, curar, ajustar e a marca oculta, e desfazer e refazer por todos e pela peça
      for (const i of [ferir(peca, 100), curar(peca, 30), ajustar(peca, inteira(6666)), marcar(peca, false), naoDesmaia(peca, true)]) {
        const [e] = await parado(i);
        await parado(desfazer(e.seq));
        await parado(restaurar(e.seq));
        await parado(aPeca("desfazer_peca", peca));
        await parado(aPeca("refazer_peca", peca));
      }
      await parado(naoDesmaia(peca, false));
    }
    // a que o grupo não vê desmaia, leva mais, acorda, e se desfaz
    for (const peca of [6, 7]) {
      const [e] = await parado(ferir(peca, 9000));
      assertEquals(e.caiu, true);
      await parado(ferir(peca, 5));
      await parado(marcar(peca, true));
      await parado(aPeca("desfazer_peca", peca));
      await parado(curar(peca, 9005));
      await parado(aPeca("desfazer_peca", peca));
    }
    // a prova de que a conta enxerga: a queda da que ele vê chega, e só ela
    await c.faz(ferir(5, 9000));
    const caiu = await lido(c);
    assert(caiu !== antes && caiu.includes("desmaiada"));
    antes = caiu;
    await parado(ferir(5, 5));
    await parado(curar(5, 3));
    await parado({ v: 2, tipo: "desmarcar", peca: 5, condicao: "sangrando" });
    await parado(aPeca("desfazer_peca", 5));
    for (const x of ["7777", "6666", "maxima", "sangrando", "metade"]) assert(!caiu.includes(x), `o jogador leu ${x}`);
  } finally {
    await c.parar();
  }
});

Deno.test("o erro e o log não levam a Vida", dentro, async () => {
  const c = await cena(LIGADA);
  const log: string[] = [];
  const guardados = { error: console.error, warn: console.warn, log: console.log };
  try {
    await c.faz(PECA_1);
    await c.por({ peca: 5, pos: PERTO, origem: improvisada(7777) });
    const antes = await estado(c.combate);
    for (const k of ["error", "warn", "log"] as const) console[k] = (...a: unknown[]) => void log.push(a.map(String).join(" "));
    const { motor: bom, banco } = c.deps.nucleo;
    const torto = '{"erro":"instantaneo_invalido","frase":"a peça 5 tem 7777 de Vida"}';
    // o banco conta a linha inteira nos detalhes
    const recusa = () => Promise.resolve(Response.json(
      { code: "23514", message: "violates check constraint", details: "Failing row contains (7777, 3456)", hint: "7777" }, { status: 400 }));
    const respostas = [];
    for (const nucleo of [
      { motor: { ...bom, filtrar: () => torto } },
      { motor: { ...bom, intencao_vista: () => torto } },
      { banco: { ...banco, anexar: criarBanco({ urlRest: "http://banco", chave: "x", fetch: recusa }).anexar } },
    ]) {
      Object.assign(c.deps.nucleo, { motor: bom, banco }, nucleo);
      const r = await c.pede(ferir(5, 4321));
      respostas.push(r.texto);
      assert(r.status >= 500, r.texto);
    }
    Object.assign(c.deps.nucleo, { motor: bom, banco });
    respostas.push((await doJogador(c, ferir(5, 4321))).texto, (await doJogador(c, levantar(5))).texto);
    assert(log.length > 0);
    for (const t of [...log, ...respostas]) for (const x of ["7777", "4321", "3456"]) assert(!t.includes(x), t);
    assertEquals(await estado(c.combate), antes);
  } finally {
    Object.assign(console, guardados);
    await c.parar();
  }
});

Deno.test("o jogador não lê o seq do combate, que contaria as mudanças escondidas", ligada, async () => {
  const c = await cena(LIGADA);
  try {
    await c.faz(PECA_1);
    await c.por({ peca: 5, pos: PERTO, origem: improvisada(30) });
    const le = async () => {
      const p = { p_combate: c.combate };
      const rpcs: [string, Record<string, unknown>][] = [
        ["grid_visao_atual", p], ["grid_eventos_desde", { ...p, p_seq: 0 }], ["grid_eventos_com_avisos", { ...p, p_seq: 0 }],
        ["grid_pecas_do_mestre", p], ["grid_historico", { ...p, p_base: null }], ["grid_combates_do_mestre", { p_mesa: c.mesa }],
        ["grid_combates_da_mesa", { p_mesa: c.mesa }], ["grid_visao_jogador", p], ["grid_abrir_do_jogador", p],
        ["grid_lotes_desde", { ...p, p_aseq: 0 }], ["grid_lotes_do_jogador", { ...p, p_aseq: 0 }], ["grid_pedidos", p],
      ];
      const saiu = [];
      for (const [nome, args] of rpcs) saiu.push([nome, await rpcComo(U.jogador, nome, args)]);
      for (const t of ["grid_combate", "grid_evento", "grid_base", "grid_intencao", "grid_peca", "grid_vista", "grid_lote", "grid_jogada", "grid_mapa_jogadores"]) {
        const r = await restComo(U.jogador, `/${t}?select=*`);
        assert(r.status >= 400 || r.corpo.length === 0, `${t}: ${r.status}`);
        saiu.push([t, r.status]);
      }
      return JSON.stringify(saiu);
    };
    const antes = await le();
    assert(!antes.includes('"seq"'), "nenhuma resposta traz o campo");
    for (let n = 0; n < 3; n++) await c.faz(ferir(5, 1));
    assertEquals(await le(), antes);
    // nem a resposta da função: a recusa e o feito não trazem número
    const r = await doJogador(c, { ...virar(1, [0, 1]), peca: 1 });
    assertEquals([r.status, r.texto], [200, '{"ok":true}']);
  } finally {
    await c.parar();
  }
});

// -------------------------------------------------------------------- a volta

Deno.test("a conta para voltar à função anterior acha o combate com Vida, também a desfeita, e não acha os outros", ligada, async () => {
  const conta = Deno.readTextFileSync(new URL("../../../../../supabase/tests/combates_com_vida.sql", FIXTURES)).replace(/^--.*$/gm, "");
  const { vida: _, ...semVida } = POR_COM_VIDA.corpo;
  const casos: [unknown[], boolean][] = [
    [[{ ...POR_COM_VIDA, corpo: semVida }, { v: 2, tipo: "cair", peca: 3 }], false],
    [[POR_COM_VIDA], true],
    [[{ ...POR_COM_VIDA, corpo: semVida }, marcar(3, false)], true],
    [[{ v: 2, tipo: "mostrar_vida", inimigos: true }], true],
  ];
  for (const [passos, esperado] of casos) {
    const c = await cena(LIGADA);
    try {
      const acha = async () => ((await sql(conta)) as { id: string }[] | null ?? []).some((l) => l.id === c.combate);
      assert(!await acha(), "vazio");
      let ultimo;
      for (const i of passos) [ultimo] = await c.faz(i);
      assertEquals(await acha(), esperado, JSON.stringify(passos));
      if (!esperado) continue;
      await c.faz(desfazer(ultimo.seq));
      assert(versao((await estado(c.combate)).instantaneo) < 7);
      assert(await acha(), "desfeito, segue na lista");
    } finally {
      await c.parar();
    }
  }
});
