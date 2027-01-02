// A parede e o teto (`MESA_PAREDE`, ADR 0024), na função `mesa-intencao`, contra o Postgres de teste, com o WebAssembly de
// `cargo xtask mesa`.
//
//  * com a chave desligada, nenhum combate nasce no mapa da versão 7, e nenhuma peça entra com a escalada;
//  * o mapa da 7 sem objeto não precisa da chave dos objetos, e o que tem algum precisa;
//  * o combate que já tem quem escale segue sem a chave;
//  * a conta de `combates_com_parede.sql` acha o combate que a função de antes não lê.

import { OBJETOS_DESLIGADOS, PAREDE_DESLIGADA } from "./nucleo.ts";
import { cena, PECA_1, virar } from "./teste_cena.ts";
import { assert, assertEquals, chamar, criarDeps, estado, FIXTURES, jwtUsuario, lerFixture, MAPA_TEXTO, MESA_URL, motor, novaMesa, servir, sql, U } from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL };
const LIGADA = { caido: true, vida: true, parede: true };
/** O mapa das fixtures na versão 7, com teto em todo piso. */
function comTeto(mais: Record<string, unknown> = {}): string {
  const m = JSON.parse(MAPA_TEXTO);
  const regioes = m.regioes.map((r: any) => (r.tipo === "piso" ? { ...r, teto: 600 } : r));
  return JSON.stringify({ ...m, version: 7, regioes, ...mais });
}
const OBJETOS = JSON.parse(Deno.readTextFileSync(new URL("mapa-objetos.json", FIXTURES))).objetos;
const ESCALADA = { batalha: 200, arranque: 200, corrida: 200, teto: true };
const QUE_ESCALA = { ...PECA_1, peca: 3, corpo: { ...PECA_1.corpo, pos: [300, 300], dono: "mestre", escalada: ESCALADA } };
const versao = (b64: string) => atob(b64).charCodeAt(3);

async function nasce(config: Record<string, boolean>, texto: string) {
  const s = servir(criarDeps(config));
  try {
    const { mesa, mapa } = await novaMesa(texto);
    const r = await chamar(s.url, await jwtUsuario(U.mestre), { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
    const gravou = (await sql(`select 1 from public.grid_combate where mesa_id = '${mesa}'`)) as unknown[];
    assertEquals(gravou.length, r.status === 201 ? 1 : 0);
    return r.status === 201 ? "nasceu" : r.corpo;
  } finally {
    await s.parar();
  }
}

Deno.test("com a chave desligada, não nasce combate no mapa com teto, e a peça que escala é recusada sem gravar nada", async () => {
  for (const texto of [comTeto(), `\uFEFF${comTeto()}`, comTeto({ objetos: OBJETOS })]) {
    assertEquals(await nasce({ objetos: true }, texto), PAREDE_DESLIGADA);
  }
  const c = await cena();
  try {
    await c.faz(PECA_1);
    const antes = await estado(c.combate);
    assertEquals(await c.tenta(QUE_ESCALA), PAREDE_DESLIGADA);
    assertEquals(await c.tenta({ ...QUE_ESCALA, v: 2, tipo: "por_escondida" }), PAREDE_DESLIGADA);
    assertEquals(await estado(c.combate), antes);
  } finally {
    await c.parar();
  }
});

Deno.test("com a chave ligada, o combate nasce no mapa com teto, e o objeto dele ainda pede a dos objetos", dentro, async () => {
  assertEquals(await nasce(LIGADA, comTeto()), "nasceu");
  assertEquals(await nasce(LIGADA, comTeto({ objetos: OBJETOS })), OBJETOS_DESLIGADOS);
  assertEquals(await nasce({ ...LIGADA, objetos: true }, comTeto({ objetos: OBJETOS })), "nasceu");
  // sem objeto no mapa da 7, pôr o primeiro segue pedindo a chave
  const c = await cena(LIGADA, comTeto());
  try {
    assertEquals(await c.tenta(lerFixture("intencoes/por-objeto.json")), OBJETOS_DESLIGADOS);
  } finally {
    await c.parar();
  }
});

Deno.test("o combate que já tem quem escale segue sem a chave, e a conta da volta o acha", dentro, async () => {
  const conta = Deno.readTextFileSync(new URL("../../../../../supabase/tests/combates_com_parede.sql", FIXTURES)).replace(/^--.*$/gm, "");
  const c = await cena(LIGADA);
  const acha = async () => ((await sql(conta)) as { id: string }[] | null ?? []).some((l) => l.id === c.combate);
  try {
    await c.faz(PECA_1);
    assert(!await acha(), "sem quem escale, fora da lista");
    // nenhum pedido dá a escalada ainda: o motor de faz de conta a põe no evento, e o de verdade o aplica
    const real = c.deps.nucleo.motor;
    const { escalada, ...corpo } = QUE_ESCALA.corpo;
    c.deps.nucleo.motor = {
      ...real,
      intencao_vista: (antes, mapa, papel) => {
        const r = JSON.parse(real.intencao(antes, mapa, papel, JSON.stringify({ ...QUE_ESCALA, corpo })));
        r.eventos[0].corpo.escalada = escalada;
        return JSON.stringify({ ...JSON.parse(motor.aplicar(antes, mapa, JSON.stringify(r.eventos[0]))), eventos: r.eventos });
      },
    };
    await c.faz(QUE_ESCALA);
    c.deps.nucleo.motor = real;
    assertEquals(versao((await estado(c.combate)).instantaneo), 8);
    c.deps.nucleo.config = { ...c.deps.nucleo.config, parede: false };
    await c.faz(virar(3, [0, 1]));
    assert((await c.tenta(QUE_ESCALA)).recusa !== PAREDE_DESLIGADA.recusa);
    assert(await acha(), "com quem escala, na lista");
    await c.faz({ v: 1, tipo: "tirar", peca: 3 });
    assertEquals(versao((await estado(c.combate)).instantaneo), 3);
    assert(await acha(), "o histórico ainda o traz");
  } finally {
    await c.parar();
  }
  const m = await cena(LIGADA, comTeto());
  try {
    const linhas = (await sql(conta)) as { id: string }[];
    assert(linhas.some((l) => l.id === m.combate), "o mapa com teto, sem ninguém nele");
  } finally {
    await m.parar();
  }
});
