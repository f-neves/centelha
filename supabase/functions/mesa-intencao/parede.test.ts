// A parede e o teto (`MESA_PAREDE`, ADR 0024), na função `mesa-intencao`, contra o Postgres de teste, com o WebAssembly de
// `cargo xtask mesa`.
//
//  * com a chave desligada, nenhum combate nasce no mapa da versão 7, e nenhuma peça entra com a escalada;
//  * o mapa da 7 sem objeto não precisa da chave dos objetos, e o que tem algum precisa;
//  * o combate que já tem quem escale segue sem a chave;
//  * `por_peca` põe a criatura com a escalada da fonte, ou com a que o Mestre diz; com a chave desligada, sem ela;
//  * o jogador dá a ordem por trechos à peça dele;
//  * quem cai do alto sem achar lugar fica Caído mesmo com a `MESA_CAIDO` desligada, e depois se levanta;
//  * a conta de `combates_com_parede.sql` acha o combate que a função de antes não lê.

import { OBJETOS_DESLIGADOS, PAREDE_DESLIGADA } from "./nucleo.ts";
import { cena, CHAVE, PECA_1, virar } from "./teste_cena.ts";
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
    await c.faz(QUE_ESCALA);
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

const aranha = (peca: number, resto = {}) => ({
  peca, nome: "Aranha", pos: [300, 300 + 20 * peca], direcao: [1, 0], lado: 1, dono: "mestre", escondida: false,
  origem: { tipo: "criatura", id: "aranha-gigante" }, ...resto,
});

Deno.test("a criatura entra com a escalada da fonte ou com a do Mestre, e com a chave desligada, sem ela", dentro, async () => {
  const daFonte = { batalha: 200, arranque: 200, corrida: 200, teto: true };
  const doMestre = { batalha: 150, arranque: 0, corrida: 300, teto: false };
  const c = await cena(LIGADA);
  const poe = async (p: unknown) => (await c.pede(p, undefined, undefined, "por_peca"));
  try {
    for (const [pedido, esperada] of [
      [aranha(4), daFonte],
      [aranha(8, { escondida: true, escalada: doMestre }), doMestre],
      [aranha(12, { escalada: null }), undefined],
      [aranha(16, { origem: { tipo: "improvisada", raciocinio: 2, prontidao: 1, destreza: 3 }, escalada: doMestre }), doMestre],
      [aranha(20, { origem: { tipo: "criatura", id: "lobo" } }), undefined],
    ]) {
      const r = await poe(pedido);
      assertEquals([r.corpo.eventos?.[0].corpo.escalada, r.corpo.peca?.numeros.escalada], [esperada, esperada], r.texto);
    }
    for (const escalada of [{}, 1, { ...doMestre, batalha: 0 }, { ...doMestre, corrida: 1.5 }, { ...doMestre, teto: 1 }, { ...doMestre, a: 1 },
      { ...doMestre, arranque: 100_001 }]) {
      assertEquals((await poe(aranha(24, { escalada }))).corpo.erro, "por_peca_invalida");
    }
  } finally {
    await c.parar();
  }
  const d = await cena();
  try {
    const antes = await estado(d.combate);
    const r = await d.pede(aranha(8, { escalada: doMestre }), undefined, undefined, "por_peca");
    assertEquals([r.status, r.corpo], [200, PAREDE_DESLIGADA]);
    assertEquals(await estado(d.combate), antes);
    for (const p of [aranha(4), aranha(8, { escalada: null })]) {
      const posta = await d.pede(p, undefined, undefined, "por_peca");
      assert(posta.corpo.eventos && !posta.texto.includes("escalada"), posta.texto);
    }
    assertEquals(versao((await estado(d.combate)).instantaneo), 3);
  } finally {
    await d.parar();
  }
});

Deno.test("o jogador dá a ordem por trechos à peça dele que escala, e a que não escala a recusa", dentro, async () => {
  const c = await cena(LIGADA);
  const jwt = await jwtUsuario(U.jogador);
  const numero = (peca: number) => JSON.parse(motor.numero(CHAVE, "jogadores", peca)).numero;
  const ordena = async (peca: number) => {
    const ordem = { tipo: "trechos", trechos: [{ em: "chao", pontos: [[330, 200]] }], passo: 100 };
    const r = await c.pede({ v: 1, tipo: "ordem", peca: numero(peca), ordem }, undefined, jwt, "jogada");
    return r.corpo;
  };
  try {
    await c.faz({ ...PECA_1, corpo: { ...PECA_1.corpo, escalada: ESCALADA } });
    await c.faz({ ...PECA_1, peca: 2, corpo: { ...PECA_1.corpo, pos: [300, 300] } });
    await c.faz({ v: 1, tipo: "iniciativa", rolagens: [1, 2].map((peca) => ({ peca, iniciativa: 12, d6: 4 })) });
    assertEquals(await ordena(1), { ok: true });
    assertEquals((await ordena(2)).recusa, "ordem_invalida");
  } finally {
    await c.parar();
  }
});

Deno.test("quem perde o apoio sem ter onde parar fica Caído com a chave do caído desligada, e se levanta", dentro, async () => {
  const conta = Deno.readTextFileSync(new URL("../../../../../supabase/tests/combates_com_caidos.sql", FIXTURES)).replace(/^--.*$/gm, "");
  // uma cela de 70 cm com uma secreta em cima: só cabe uma peça de pé, e quem escala é baixo para caber na parede
  const cantos = [[260, 160], [340, 160], [340, 240], [260, 240], [260, 160]];
  const { muros } = JSON.parse(MAPA_TEXTO);
  const secreta = muros.length;
  const cela = cantos.slice(1).map((ate, i) => ({
    de: cantos[i], ate, espessura: 10, ...(i === 0 ? { tipo: "porta", estado: "fechada", secreta: true, quem_abre: "mestre" } : { tapa: true }),
  }));
  for (const quem of ["mestre", "jogador"]) {
    const c = await cena(LIGADA, comTeto({ muros: [...muros, ...cela] }));
    try {
      await c.faz({ ...PECA_1, corpo: { ...PECA_1.corpo, altura: 50, escalada: ESCALADA } });
      await c.faz({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 1, iniciativa: 12, d6: 4 }] });
      const trechos = [{ em: "chao", pontos: [[300, 190]] }, { em: "parede", muro: secreta, lado: "direita", pontos: [[40, 400]] }];
      await c.faz({ v: 1, tipo: "ordem", peca: 1, ordem: { tipo: "trechos", trechos, passo: 200 } });
      for (let n = 0; n < 8; n++) await c.faz({ v: 1, tipo: "fechar_tick" });
      await c.faz({ ...PECA_1, peca: 5, corpo: { ...PECA_1.corpo, dono: "mestre" } });
      c.deps.nucleo.config = { ...c.deps.nucleo.config, caido: false };
      const eventos = await c.faz({ v: 1, tipo: "porta", peca: null, muro: secreta, acao: "revelar" });
      const { quedas } = eventos.find((e) => e.tipo === "despencou") ?? { quedas: [] };
      assertEquals(quedas.map((q: any) => [q.peca, q.caida]), [[1, true]], JSON.stringify(eventos));
      assert(((await sql(conta)) as { id: string }[] | null ?? []).some((l) => l.id === c.combate), "na lista da volta");
      assertEquals((await c.tenta({ v: 2, tipo: "cair", peca: 5 })).recusa, "caido_desligado");
      await c.faz({ v: 1, tipo: "tirar", peca: 5 });
      const numero = JSON.parse(motor.numero(CHAVE, "jogadores", 1)).numero;
      const levantar = { v: 2, tipo: "levantar", peca: quem === "mestre" ? 1 : numero, como: "acao" };
      const r = quem === "mestre" ? await c.pede(levantar) : await c.pede(levantar, undefined, await jwtUsuario(U.jogador), "jogada");
      assertEquals([r.status, r.corpo.recusa], [200, undefined], quem);
    } finally {
      await c.parar();
    }
  }
});
