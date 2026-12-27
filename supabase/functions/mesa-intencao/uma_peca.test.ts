// O desfazer e o refazer de uma peça só pela função (`desfazer_peca`, `refazer_peca` e o evento `peca_devolvida`), contra
// o Postgres de teste.
//
//  * a cena das fixtures, passo a passo, e o que o jogador lê dela;
//  * a linha da peça, o nome e a arte para o grupo e a anotação ficam enquanto ela está fora, e estão lá quando volta;
//  * o desfazer de todos por cima, e o gesto de outra peça no meio;
//  * a descida pelos bases, as recusas, a repetição da rede, e o mapa dos jogadores, que não muda.

import { assert, assertEquals, bases, chamar, estado, jwtUsuario, lerFixture, MAPA_TEXTO, MESA_URL, motor, rpcComo, sql, U } from "./teste_apoio.ts";
import { cena, CHAVE, desfazer, marcas, PECA_1, porta, restaurar, virar } from "./teste_cena.ts";

const dentro = { ignore: !!MESA_URL }; // os que trocam a configuração ou contam as chamadas do motor
const FICHAS = new URL("../../../crates/centelha-fichas-wasm/tests/fixtures/por-peca-fichas.json", import.meta.url);
const soDela = (peca: number) => ({ v: 1, tipo: "desfazer_peca", peca });
const denovo = (peca: number) => ({ v: 1, tipo: "refazer_peca", peca });
const tirar = (peca: number) => ({ v: 1, tipo: "tirar", peca });

/** O jogador nada lê do evento, nem do estado que ele leva. */
function semRastro(lido: unknown) {
  const texto = JSON.stringify(lido).replaceAll("\\", "");
  // O `estado` que ele lê é só o das portas.
  for (const x of ["peca_devolvida", '"estado":{', '"refaz"', "restaurado", "desfeito"]) assert(!texto.includes(x), `o jogador leu ${x}`);
  assert(texto.includes('"pecas"'), "leu a vista");
}

Deno.test("a cena das fixtures: os eventos e o hash são os do motor, e cada volta chega à vista do jogador", async () => {
  const c = await cena();
  try {
    const dir = new URL("../../../crates/centelha-grid/tests/fixtures/mesa/cenario-uma-peca/", import.meta.url);
    const nomes = [...Deno.readDirSync(dir)].map((e) => e.name).filter((n) => n.endsWith(".json")).sort();
    // Onde o jogador vê a peça depois de cada volta. A 3 está escondida: dela não chega nada, nem um lote.
    const voltas: Record<string, [number, number[] | null]> = {
      "07-desfazer-so-a-1.json": [1, [300, 550]],
      "08-refazer-so-a-1.json": [1, [300, 625]],
      "12-desfazer-so-a-3.json": [3, null],
      "13-agora-a-1-volta.json": [1, [300, 625]],
    };
    const conferidas: string[] = [];
    const naVista = async (peca: number) => {
      const j = await c.jogador();
      const numero = JSON.parse(motor.numero(CHAVE, "jogadores", peca)).numero;
      const dela = JSON.parse(j.abriu.vista).pecas.find((p: any) => p.peca === numero);
      return { pos: dela?.pos ?? null, lotes: j.lotes.lotes.length, mensagens: j.canal.filter((m: any) => m.evento === "lote").length };
    };
    for (const nome of nomes.slice(1)) {
      const d = lerFixture(`cenario-uma-peca/${nome}`);
      const antes = await estado(c.combate);
      const volta = voltas[nome];
      const via = volta && await naVista(volta[0]);
      const r = await c.tenta(d.intencao);
      if (d.resposta.recusa) {
        assertEquals([r, await estado(c.combate)], [d.resposta, antes], nome);
        continue;
      }
      assertEquals([r.eventos, r.hash], [d.resposta.eventos, d.resposta.hash], nome);
      if (r.eventos.some((e: any) => e.tipo === "peca_devolvida")) conferidas.push(nome);
      if (!volta) continue;
      const [peca, pos] = volta;
      const ve = await naVista(peca);
      const novo = pos === null ? 0 : 1;
      assertEquals(ve, { pos, lotes: via!.lotes + novo, mensagens: via!.mensagens + novo }, nome);
      if (pos !== null) assert(JSON.stringify(via!.pos) !== JSON.stringify(pos), `${nome}: a peça mudou de lugar`);
    }
    assertEquals(conferidas, Object.keys(voltas));
    semRastro(await c.jogador());
  } finally {
    await c.parar();
  }
});

Deno.test("desfazer e refazer o pôr e o tirar de uma peça só: tudo o que é dela fica, e volta com ela", async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    // Pela ficha: a linha leva o vínculo, e é lida do banco a cada passo.
    const ficha = crypto.randomUUID();
    const { ficha: conteudo } = JSON.parse(Deno.readTextFileSync(FICHAS))[0];
    await sql(`insert into public.personagens (id, nome, dono_id, mesa_id, status, ficha) values
      ('${ficha}', 'Lobo', '${U.jogador}', '${c.mesa}', 'aprovado', '${JSON.stringify(conteudo).replaceAll("'", "''")}'::jsonb)`);
    const n = (await c.por({ nome: "Lobo", origem: { tipo: "ficha", id: ficha } }))[0].seq as number;
    const manda = async (acao: string, corpo: string) => {
      const r = await chamar(c.url, c.jwt, { acao, combate: c.combate, peca: "40" }, corpo);
      assertEquals(r.status, 200, r.texto);
    };
    await manda("aparencia", JSON.stringify({ nome: { modo: "proprio", texto: "Vulto" }, arte: { modo: "oculta" } }));
    await manda("anotacao", "esconde uma faca");
    /** O que é da peça no banco, inteiro, e o que a lista do Mestre diz. */
    const dela = async () => JSON.stringify([
      await c.linhas(),
      await sql(`select a.* from public.grid_aparencia a where a.combate_id = '${c.combate}'`),
      await sql(`select a.* from public.grid_anotacao a where a.combate_id = '${c.combate}'`),
      (await rpcComo(U.mestre, "grid_pecas_do_mestre", { p_combate: c.combate })).corpo,
    ]);
    const inteira = await dela();
    for (const x of ["Lobo", "Vulto", "esconde uma faca", ficha]) assert(inteira.includes(x), x);
    const ver = async () => (await c.jogador()).abriu;
    const com = await ver();
    assert(JSON.stringify(com.aparencias).includes("Vulto"));

    /** O gesto, que devolve ou tira a peça: a vista do grupo é a de antes ou perde a peça, e nada dela muda no banco. */
    const gesto = async (i: unknown, no_mapa: boolean, evento: number, refaz: boolean) => {
      const [e, ...resto] = await c.faz(i);
      assertEquals([e.tipo, e.peca, e.evento, e.refaz ?? false, "estado" in e, resto], ["peca_devolvida", 40, evento, refaz, no_mapa, []]);
      assertEquals(await dela(), inteira, JSON.stringify(i));
      const v = await ver();
      assertEquals([v.vista === com.vista, JSON.stringify(v.aparencias).includes("Vulto")], [no_mapa, no_mapa]);
    };
    await gesto(soDela(40), false, n, false);
    await gesto(denovo(40), true, n, true);
    // Com a peça de fora, outra anda: o refazer dela continua valendo.
    await gesto(soDela(40), false, n, false);
    await c.faz(virar(1, [0, 1]));
    await c.faz(virar(1, [1, 0]));
    await gesto(denovo(40), true, n, true);
    const [t] = await c.faz(tirar(40));
    await gesto(soDela(40), true, t.seq, false);
    await gesto(denovo(40), false, t.seq, true);
    await gesto(soDela(40), true, t.seq, false);
    semRastro(await c.jogador());
    // E a peça que voltou joga.
    assertEquals((await c.faz(virar(40, [0, 1]))).map((e) => e.tipo), ["virada"]);
  } finally {
    await c.parar();
  }
});

Deno.test("o desfazer de todos por cima do de uma peça só: a linha segue o pôr", async () => {
  const c = await cena();
  try {
    await c.faz(PECA_1);
    const n = (await c.por({}))[0].seq as number;
    const linhas = await c.linhas();
    const vista = async () => (await c.jogador()).abriu.vista;
    const com = await vista();
    const [d] = await c.faz(soDela(40));
    assertEquals(marcas(await c.faz(desfazer(d.seq))), [[d.seq + 1, "desfeito", d.seq]]);
    assertEquals([await c.linhas(), await vista()], [linhas, com], "a peça está de volta");
    await c.faz(desfazer(n));
    assertEquals(await c.linhas(), "[]", "desfeito o pôr, a linha sai");
    // Desfeito por todos, o pôr não conta mais como mudança dela.
    assertEquals((await c.tenta(denovo(40))).recusa, "nada_a_refazer");
    await c.faz(restaurar(n));
    assertEquals(await c.linhas(), linhas, "refeito, volta igual");
    await c.faz(restaurar(d.seq));
    assertEquals([await c.linhas(), await vista() === com], [linhas, false], "a peça sai de novo, e a linha fica");
    assertEquals((await c.faz(denovo(40)))[0].evento, n);
    assertEquals([await c.linhas(), await vista()], [linhas, com]);
  } finally {
    await c.parar();
  }
});

Deno.test("a volta de uma peça que vê a secreta aberta não a revela: o mapa dos jogadores não muda", async () => {
  const c = await cena();
  try {
    // A secreta aberta pelo Mestre, sem ninguém do grupo no mapa: segue por revelar.
    await c.faz(porta("abrir"));
    await c.faz({ ...PECA_1, corpo: { ...PECA_1.corpo, pos: [400, 550] } });
    const antes = (await c.jogador()).abriu.mapa;
    for (const i of [soDela(1), denovo(1)]) {
      const canal = (await c.jogador()).canal.length;
      await c.faz(i);
      const j = await c.jogador();
      assertEquals(j.abriu.mapa, antes);
      assert(!j.canal.slice(canal).some((m: any) => m.evento === "mapa"), "nem uma mensagem do mapa");
      const e = await estado(c.combate);
      const doMotor = JSON.parse(motor.mapa_jogadores(Uint8Array.from(atob(e.instantaneo), (x) => x.charCodeAt(0)), MAPA_TEXTO));
      assertEquals(antes.t, JSON.stringify(doMotor.mapa), "e é o que o motor daria");
    }
  } finally {
    await c.parar();
  }
});

Deno.test("os bases, as recusas e a repetição da rede", dentro, async () => {
  const c = await cena({ baseACada: 1 });
  try {
    await c.faz(PECA_1);
    const n = (await c.por({}))[0].seq as number;
    for (const d of [[0, 1], [1, 0], [0, 1]]) await c.faz(virar(1, d));
    const s = await c.seq();
    assertEquals(await bases(c.combate), [s, s - 1, 0]);
    // A última mudança da 40 está antes dos dois bases novos: a função desce até o 0.
    c.pedidos.n = 0;
    const id = crypto.randomUUID();
    const r = await c.pede(soDela(40), id);
    assertEquals([marcas(r.corpo.eventos ?? [r.corpo]), c.pedidos.n], [[[s + 1, "peca_devolvida", n]], 3]);
    assertEquals((await c.pede(soDela(40), id)).corpo.eventos, r.corpo.eventos, "a repetição devolve o mesmo evento");
    assertEquals([c.pedidos.n, await c.seq()], [3, s + 1], "sem passar pelo motor");

    const antes = await estado(c.combate);
    assertEquals((await c.tenta(soDela(77))).recusa, "peca_desconhecida");
    assertEquals((await c.tenta(denovo(1))).recusa, "nada_a_refazer");
    const outro = await c.pede(soDela(1), undefined, await jwtUsuario(U.mestre2));
    assertEquals([outro.status, outro.corpo], [404, { erro: "combate_inexistente" }]);
    for (const i of [soDela(1), denovo(1)]) {
      const jogada = await c.pede(i, undefined, await jwtUsuario(U.jogador), "jogada");
      assert(jogada.status === 200 && jogada.corpo.recusa, jogada.texto);
    }
    const { config } = c.deps.nucleo;
    c.deps.nucleo.config = { ...config, maxEventosHistorico: 0 };
    for (const [i, verbo] of [[soDela(1), "desfazer"], [denovo(40), "refazer"]] as const) {
      const recusa = await c.tenta(i);
      // O base do fim não tem evento depois; quem não cabe é o de antes.
      assertEquals([recusa.recusa, recusa.frase.endsWith(`para ${verbo}.`)], ["historico_longo", true]);
    }
    c.deps.nucleo.config = config;
    assertEquals(await estado(c.combate), antes);
  } finally {
    await c.parar();
  }
});
