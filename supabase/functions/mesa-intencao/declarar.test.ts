// Os gestos com que o Mestre declara por todos, contra o Postgres de teste com todas as
// migrações do Grid, com o WebAssembly da mesa.
//
//  * declarar, desistir, virar, a ordem com alvo, as ações fora de hora e o que o Mestre
//    julga (espelho, limiar, sem alvo, queda), nas peças de jogador e nas dele: o evento
//    que volta é o gravado, e o estado se refaz por ele;
//  * a recusa vem com o código e não grava nada, e o desfazer tira a declaração;
//  * o grupo lê a ação e a fase das peças dele, e da peça do Mestre não sabe que declarou.

import { assert, assertEquals, chamar, criarDeps, estado, jwtUsuario, lerFixture, motor, novaMesa, rpcComo, servir, sql, U } from "./teste_apoio.ts";

const PECA_1 = lerFixture("cenario/02-por-a-peca-1.json").intencao; // do jogador 7, em (300, 200)
const PECA_2 = lerFixture("cenario/03-por-a-peca-2.json").intencao; // do jogador 8, em (300, 550)
const PECA_4 = { ...lerFixture("cenario/30-por-escondida.json").intencao, v: 1, tipo: "por" }; // do Mestre, à vista em (300, 380)

const ataque = (regua: [number, number, number]) => ({
  regua,
  tipo: "ataque",
  investida: false,
  saltando: false,
  guarda_outra_mao: false,
  dupla: false,
  distancia: false,
  recarga: false,
});
const declarar = (peca: number, regua: [number, number, number]) => ({ v: 1, tipo: "declarar", peca, acao: ataque(regua) });
const FECHAR = { v: 1, tipo: "fechar_tick" };

/** Uma luta com as peças 1 e 2, de jogador, e a 4, do Mestre, as três livres no Tick 1. */
async function luta() {
  const s = servir(criarDeps());
  const jwt = await jwtUsuario(U.mestre);
  const { mesa, mapa } = await novaMesa();
  const combate = (await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" })).corpo.combate as string;
  const pedir = async (intencao: unknown) => {
    const r = await chamar(s.url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify(intencao));
    assertEquals(r.status, 200, JSON.stringify(r.corpo));
    return r.corpo;
  };
  const c = {
    combate,
    parar: s.parar,
    /** O gesto aceito: os eventos, sem `v` e `seq`, que têm de ser os gravados. */
    faz: async (intencao: unknown) => {
      const { eventos } = await pedir(intencao);
      assert(Array.isArray(eventos), JSON.stringify(intencao));
      const gravados = await sql(`select evento from public.grid_evento where combate_id = '${combate}'
        and seq >= ${eventos[0].seq} order by seq`) as { evento: unknown }[];
      assertEquals(gravados.map((x) => x.evento), eventos);
      return eventos.map(({ v: _v, seq: _s, ...e }: any) => e);
    },
    /** O gesto recusado: o código, e nada gravado. */
    recusa: async (intencao: unknown) => {
      const antes = await estado(combate);
      const r = await pedir(intencao);
      assertEquals(await estado(combate), antes);
      return r.recusa as string;
    },
    /** O que um jogador lê ao abrir. */
    grupo: async () => (await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: combate })).corpo,
  };
  for (const p of [PECA_1, PECA_2, PECA_4]) await c.faz(p);
  await c.faz({ v: 1, tipo: "iniciativa", rolagens: [1, 2, 4].map((peca) => ({ peca, iniciativa: 12, d6: 3 })) });
  return c;
}

const relogio = (peca: number, evento: string, resto = {}) => [{ tipo: "relogio", peca, evento, ...resto }];

Deno.test("o Mestre declara, desiste e vira por qualquer peça, e o que não vale é recusado sem gravar", async () => {
  const c = await luta();
  try {
    for (const peca of [1, 4]) {
      assertEquals(await c.faz(declarar(peca, [2, 1, 2])), relogio(peca, "declarar", { acao: ataque([2, 1, 2]) }));
      assertEquals(await c.recusa(declarar(peca, [2, 1, 2])), "relogio_ocupada");
      assertEquals(await c.recusa({ v: 1, tipo: "fora_de_hora", peca, ticks: 1 }), "relogio_preparo_nao_reage");
      assertEquals(await c.faz({ v: 1, tipo: "virar", peca, direcao: [0, 1] }), [{ tipo: "virada", peca, direcao: [0, 1] }]);
      assertEquals(await c.faz({ v: 1, tipo: "desistir", peca }), relogio(peca, "desistir"));
      assertEquals(await c.recusa({ v: 1, tipo: "desistir", peca }), "relogio_sem_acao");
    }
    assertEquals(await c.recusa({ v: 1, tipo: "virar", peca: 99, direcao: [0, 1] }), "peca_desconhecida");
    assertEquals(await c.recusa({ v: 1, tipo: "virar", peca: 1, direcao: [0, 0] }), "json_invalido");
    // O golpe não leva alvo: o campo a mais é recusado, e não ignorado.
    assertEquals(await c.recusa({ ...declarar(2, [2, 1, 2]), alvo: 4 }), "json_invalido");
    assertEquals(await c.recusa({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 2, iniciativa: 9, d6: 1 }] }), "ja_na_luta");
    // Livre, a peça só sai de uma área; e, com a dívida disso, não reage antes da primeira ação dela.
    const andar = { v: 1, tipo: "andar_fora_de_hora", peca: 2, rota: [[300, 550], [300, 600]], visto: [300, 550], area: false };
    assertEquals(await c.recusa(andar), "relogio_sem_fora_de_hora_agora");
    await c.faz({ ...andar, area: true });
    assertEquals(await c.recusa({ ...andar, rota: [[300, 600], [300, 550]], visto: [300, 600] }), "relogio_antes_da_primeira_acao");
    // Quem cai pode estar livre: a queda se aceita sem ação em curso.
    assertEquals(await c.faz({ v: 1, tipo: "queda", peca: 4, recuperacao: 1 }), relogio(4, "queda", { recuperacao: 1 }));
  } finally {
    await c.parar();
  }
});

Deno.test("a ordem com alvo anda ao fechar o Tick, e o desfazer tira a declaração", async () => {
  const c = await luta();
  try {
    for (const ordem of [{ tipo: "seguir", alvo: 4, passo: 100 }, { tipo: "encontro", alvo: 4, passo: 100, salto: false }]) {
      assertEquals(await c.faz({ v: 1, tipo: "ordem", peca: 2, ordem }), [{ tipo: "ordem", peca: 2, ordem }]);
    }
    const seguir = (peca: number, alvo: number) => ({ v: 1, tipo: "ordem", peca, ordem: { tipo: "seguir", alvo, passo: 100 } });
    assertEquals(await c.recusa(seguir(2, 99)), "ordem_invalida");
    assertEquals(await c.recusa(seguir(99, 4)), "peca_desconhecida");
    const [tick] = await c.faz(FECHAR);
    assertEquals([tick.tipo, tick.posicoes.map((p: any) => p.peca)], ["tick", [2]]);
    assert(tick.posicoes[0].pos[1] < 550, "a peça 2 vai de encontro à 4");
    const antes = await estado(c.combate);
    await c.faz(declarar(1, [2, 1, 2]));
    const { seq } = await estado(c.combate);
    // Só o último evento que vale se desfaz: nem o que não existe, nem o primeiro.
    for (const evento of [99999, 1]) assertEquals(await c.recusa({ v: 1, tipo: "desfazer", evento }), "nao_e_o_ultimo");
    assertEquals(await c.faz({ v: 1, tipo: "desfazer", evento: seq }), [{ tipo: "desfeito", evento: seq }]);
    // O hash leva o `seq`, que não volta: a prova é que a peça está livre de novo.
    assertEquals([(await estado(c.combate)).seq, seq], [antes.seq + 2, antes.seq + 1]);
    await c.faz(declarar(1, [1, 1, 1]));
  } finally {
    await c.parar();
  }
});

Deno.test("fora de hora, uma por ação; e o espelho, o limiar, o sem alvo e a queda, que o Mestre julga", async () => {
  const c = await luta();
  const sair = { v: 1, tipo: "andar_fora_de_hora", peca: 1, rota: [[300, 200], [300, 150]], visto: [300, 200], area: true };
  try {
    // Sem ação em curso não há o que atrasar, interromper nem perder.
    for (const gesto of [{ tipo: "espelho", ticks: 1 }, { tipo: "limiar" }, { tipo: "sem_alvo" }]) {
      assertEquals(await c.recusa({ v: 1, peca: 1, ...gesto }), "relogio_sem_acao", gesto.tipo);
    }
    // A queda não passa do teto da régua.
    assertEquals(await c.recusa({ v: 1, tipo: "queda", peca: 1, recuperacao: 1001 }), "relogio_longa_demais");
    await c.faz(declarar(1, [1, 1, 3]));
    assertEquals(await c.recusa(sair), "relogio_preparo_nao_reage");
    await c.faz(declarar(2, [3, 1, 2]));
    await c.faz(declarar(4, [3, 1, 2]));
    assertEquals(await c.faz({ v: 1, tipo: "espelho", peca: 2, ticks: 1 }), relogio(2, "espelho", { ticks: 1 }));
    assertEquals(await c.faz({ v: 1, tipo: "limiar", peca: 4 }), relogio(4, "limiar"));
    await c.faz(FECHAR);
    assertEquals(await c.faz({ v: 1, tipo: "sem_alvo", peca: 1 }), relogio(1, "sem_alvo"));
    await c.faz(FECHAR);
    assertEquals(await c.recusa({ v: 1, tipo: "fora_de_hora", peca: 1, ticks: 0 }), "relogio_sem_ticks");
    assertEquals(await c.faz({ v: 1, tipo: "fora_de_hora", peca: 1, ticks: 1 }), relogio(1, "fora_de_hora", { ticks: 1 }));
    assertEquals(await c.recusa({ v: 1, tipo: "fora_de_hora", peca: 1, ticks: 1 }), "relogio_uma_fora_de_hora_por_acao");
    // O desvio de área não conta no limite de uma: o relógio cobra e a peça anda, na mesma intenção.
    const andou = await c.faz(sair);
    assertEquals(andou.map((e: any) => e.evento ?? e.tipo), ["sair_da_area", "movida"]);
    assertEquals(await c.faz({ v: 1, tipo: "queda", peca: 2, recuperacao: 2 }), relogio(2, "queda", { recuperacao: 2 }));
  } finally {
    await c.parar();
  }
});

Deno.test("o grupo lê a ação e a fase das peças dele, e não sabe que a do Mestre declarou", async () => {
  const c = await luta();
  try {
    const [{ chave }] = await sql(`select encode(chave, 'hex') as chave from public.grid_chave where combate_id = '${c.combate}'`) as { chave: string }[];
    const au = (peca: number): number => JSON.parse(motor.numero(chave, "jogadores", peca)).numero;
    const antes = await c.grupo();
    const ve = (abriu: any, peca: number) => JSON.parse(abriu.vista).pecas.find((p: any) => p.peca === au(peca));
    assert(ve(antes, 4), "a peça do Mestre está à vista");
    // A do Mestre declara: nem lote, nem número novo, nem um byte diferente.
    await c.faz(declarar(4, [3, 1, 2]));
    assertEquals(await c.grupo(), antes);
    // A do jogador 7 declara: o grupo inteiro lê a ação e a fase dela, e só ela muda.
    await c.faz(declarar(1, [2, 1, 2]));
    const depois = await c.grupo();
    assertEquals([depois.aseq, ve(depois, 1).fase, ve(depois, 1).tempo.acao.acao], [antes.aseq + 1, "preparo", ataque([2, 1, 2])]);
    for (const peca of [2, 4]) assertEquals(ve(depois, peca), ve(antes, peca));
    const lotes = await rpcComo(U.jogador2, "grid_lotes_do_jogador", { p_combate: c.combate, p_aseq: antes.aseq });
    assertEquals(lotes.corpo.lotes.length, 1);
    assert(JSON.stringify(lotes.corpo.lotes).includes("declarar"), "a declaração vem narrada no lote");
  } finally {
    await c.parar();
  }
});
