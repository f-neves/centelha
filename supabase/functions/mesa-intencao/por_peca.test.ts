// Pôr a peça pela ficha, pela criatura ou improvisada, contra o Postgres de teste com todas
// as migrações do Grid, com os WebAssembly da mesa e das fichas.
//
//  * as respostas gravadas que a tela usa (`por-peca.json`) são as da função, na ordem, e a
//    leitura das peças do Mestre no fim também;
//  * a ficha de outra mesa e a que não existe são a mesma resposta, e quem não é o Mestre
//    recebe a do combate que não existe;
//  * a ficha que muda entre a leitura e a gravação recusa, e nada fica gravado;
//  * a repetição da rede, o conflito e o combate encerrado;
//  * o jogador não recebe a origem, os números nem os nomes, e não distingue de onde a peça
//    veio;
//  * o módulo das fichas só abre quando há o que calcular.

import { ErroBanco } from "./banco.ts";
import { type Config, EVENTOS_DEMAIS, intencao, PADRAO } from "./nucleo.ts";
import { porPeca } from "./por_peca.ts";
import type { Banco, Fichas } from "./tipos.ts";
import { limparFichas, provarPorPeca } from "../../../tools/mesa-banco/por-peca.mjs";
import {
  assert,
  assertEquals,
  bases,
  chamar,
  criarDeps,
  estado,
  FIXTURES,
  jwtUsuario,
  lerFixture,
  MESA_URL,
  novaMesa,
  porComo,
  restComo,
  rpcComo,
  servir,
  sql,
  U,
} from "./teste_apoio.ts";

const dentro = { ignore: !!MESA_URL }; // os que trocam o banco ou o módulo da função
const DAS_FICHAS = new URL("../../../crates/centelha-fichas-wasm/tests/fixtures/", import.meta.url);
const ler = (nome: string) => JSON.parse(Deno.readTextFileSync(new URL(nome, DAS_FICHAS)));
const GRAVADO = ler("por-peca.json");
const FICHAS = ler("por-peca-fichas.json") as { id: string; ficha: Record<string, unknown>; letras: number | null }[];
const CHAVE: string = lerFixture("lotes/00.json").chave;
const INEXISTENTE = { erro: "combate_inexistente" };

const texto = (v: unknown) => typeof v === "string" ? v : JSON.stringify(v);
/** Um texto dentro de um comando SQL. */
const aspas = (v: unknown) => `'${texto(v).replaceAll("'", "''")}'`;

interface Cena {
  url: string;
  deps: ReturnType<typeof criarDeps>;
  parar: () => Promise<void>;
  mesa: string;
  combate: string;
  jwt: string;
  /** Pede a peça, como o Mestre se não disser outro. */
  por: (pedido: unknown, id?: string, jwt?: string, combate?: string) => ReturnType<typeof chamar>;
  /** A intenção do Mestre, que tem de ser aceita. */
  mestre: (i: unknown) => Promise<any>;
  /** A linha de `grid_peca` de cada peça e o que o combate tem gravado. */
  gravado: () => Promise<unknown>;
}

async function cena(banco?: Banco, config: Partial<Config> = {}): Promise<Cena> {
  const deps = criarDeps(config, banco);
  const s = servir(deps);
  const jwt = await jwtUsuario(U.mestre);
  const { mesa, mapa } = await novaMesa();
  const r = await chamar(s.url, jwt, { acao: "novo_combate", mesa, mapa, sistema: "pgr" });
  assertEquals(r.status, 201, JSON.stringify(r.corpo));
  const combate = r.corpo.combate as string;
  // A chave das fixtures: os números de peça do jogador ficam iguais entre dois combates.
  await sql(`update public.grid_chave set chave = decode('${CHAVE}', 'hex') where combate_id = '${combate}'`);
  return {
    url: s.url,
    deps,
    parar: s.parar,
    mesa,
    combate,
    jwt,
    por: (pedido, id = crypto.randomUUID(), quem = jwt, onde = combate) =>
      chamar(s.url, quem, { acao: "por_peca", combate: onde, id }, texto(pedido)),
    mestre: async (i) => {
      const x = await chamar(s.url, jwt, { acao: "intencao", combate, id: crypto.randomUUID() }, texto(i));
      assert(x.status === 200 && x.corpo.eventos, `${texto(i)}: ${JSON.stringify(x.corpo)}`);
      return x.corpo;
    },
    gravado: () =>
      sql(`select c.seq, c.hash,
          (select count(*) from public.grid_evento e where e.combate_id = c.id) as eventos,
          (select count(*) from public.grid_intencao i where i.combate_id = c.id) as intencoes,
          (select count(*) from public.grid_lote l where l.combate_id = c.id) as lotes,
          (select jsonb_agg(to_jsonb(p) order by p.peca) from public.grid_peca p where p.combate_id = c.id) as pecas
        from public.grid_combate c where c.id = '${combate}'`),
  };
}

/** Uma ficha na mesa; devolve o id. */
async function ficha(
  mesa: string,
  f: unknown,
  extra: { id?: string; nome?: string; dono?: string; status?: string; vaga?: string | null } = {},
): Promise<string> {
  const id = extra.id ?? crypto.randomUUID();
  await sql(`insert into public.personagens (id, nome, dono_id, mesa_id, status, vaga, ficha) values ('${id}',
    ${aspas(extra.nome ?? "Ficha")}, '${extra.dono ?? U.jogador}', '${mesa}', '${extra.status ?? "aprovado"}',
    ${extra.vaga == null ? "null" : aspas(extra.vaga)}, ${aspas(f)}::jsonb)`);
  return id;
}

const HUMANO = {
  raca: "humano",
  corpo: { altura: 1.8, massa: 80 },
  atributos: { raciocinio: 3, destreza: 4, forca: 3, vigor: 3 },
  habilidades: { prontidao: 2, atletismo: 2 },
  equipamento: {},
};
const pedido = (origem: unknown, resto: Record<string, unknown> = {}) => ({
  peca: 40,
  nome: "Peça",
  pos: [300, 200],
  direcao: [1, 0],
  lado: 1,
  dono: "mestre",
  escondida: false,
  origem,
  ...resto,
});
const daFicha = (id: string, resto = {}) => pedido({ tipo: "ficha", id }, resto);
const criatura = (id: string, resto = {}) => pedido({ tipo: "criatura", id }, resto);
const SOLTA = { tipo: "improvisada", raciocinio: 2, prontidao: 1, destreza: 3 };

// --------------------------------------------------------------- as provas

Deno.test("as respostas gravadas que a tela usa são as da função, uma depois da outra, e a lista também", async () => {
  const c = await cena();
  try {
    // Os ids das fichas são os do arquivo: sobra de outra rodada sai antes.
    const ids = [...FICHAS.map((f) => f.id), "00000000-0000-4000-8000-000000000199"];
    await sql(`delete from public.personagens where id in (${ids.map((i) => `'${i}'`).join()})`);
    for (const { id, ficha: f, letras } of FICHAS) {
      const linha = GRAVADO.fichas.find((x: any) => x.id === id);
      const conteudo = letras === null ? f : { ...f, notas: "a".repeat(letras) };
      const dono = linha.dono_id.endsWith("7") ? U.jogador : U.mestre;
      await ficha(c.mesa, conteudo, { id, nome: linha.nome, dono, status: linha.status, vaga: linha.vaga });
    }
    for (const nome of [...Deno.readDirSync(new URL("cenario/", FIXTURES))].map((e) => e.name).sort()) {
      if (Number(nome.slice(0, 2)) > GRAVADO.partida.passo) break;
      const d = lerFixture(`cenario/${nome}`);
      if (d.chamada !== "intencao" && d.chamada !== "desfazer") continue;
      const p = { combate: c.combate, id: crypto.randomUUID(), texto: JSON.stringify(d.intencao) };
      assertEquals((await intencao(c.deps.nucleo, U.mestre, p, d.papel)).status, 200, nome);
    }
    const { seq, hash } = await estado(c.combate);
    assertEquals([seq, hash], [GRAVADO.partida.seq, GRAVADO.partida.hash]);

    let desconhecida;
    for (const { nome, pedido, resposta } of GRAVADO.respostas) {
      const antes = await c.gravado();
      const r = await c.por(pedido);
      assertEquals([r.status, r.corpo], [200, resposta], nome);
      if (resposta.recusa !== undefined) assertEquals(await c.gravado(), antes, `${nome}: a recusa não grava`);
      if (nome === "ficha-desconhecida") desconhecida = { pedido, r };
    }
    const lista = await rpcComo(U.mestre, "grid_pecas_do_mestre", { p_combate: c.combate });
    assertEquals([lista.status, lista.corpo], [200, GRAVADO.lista]);

    // A ficha que existe, mas é de outra mesa, é a mesma resposta da que não existe.
    const outra = await novaMesa();
    await ficha(outra.mesa, HUMANO, { id: desconhecida!.pedido.origem.id });
    const r = await c.por(desconhecida!.pedido);
    const cabecalhos = (x: { cabecalhos: Headers }) => [...x.cabecalhos].filter(([k]) => k !== "date");
    assertEquals([r.status, r.texto, cabecalhos(r)], [200, desconhecida!.r.texto, cabecalhos(desconhecida!.r)]);
  } finally {
    await c.parar();
  }
});

Deno.test("só o Mestre do combate põe: outro Mestre, o jogador, quem é de fora e o combate que não existe recebem o mesmo, sem gravar", async () => {
  const c = await cena();
  try {
    const f = await ficha(c.mesa, HUMANO);
    const antes = await c.gravado();
    const nada = crypto.randomUUID();
    const respostas = new Set<string>();
    for (const p of [daFicha(f), daFicha(nada), criatura("lobo"), pedido(SOLTA)]) {
      for (const quem of [U.mestre2, U.jogador, U.jogador2, U.fora]) {
        const r = await c.por(p, undefined, await jwtUsuario(quem));
        assertEquals([r.status, r.corpo], [404, INEXISTENTE]);
        respostas.add(r.texto);
      }
      const r = await c.por(p, undefined, undefined, nada);
      assertEquals([r.status, r.corpo], [404, INEXISTENTE]);
      respostas.add(r.texto);
    }
    assertEquals(respostas.size, 1);
    const sem = await chamar(c.url, null, { acao: "por_peca", combate: c.combate, id: nada }, texto(pedido(SOLTA)));
    assertEquals([sem.status, sem.corpo], [401, { erro: "sem_jwt" }]);
    assertEquals(await c.gravado(), antes);
  } finally {
    await c.parar();
  }
});

Deno.test("o pedido torto é recusado com a frase, antes do banco", async () => {
  const c = await cena();
  try {
    const antes = await c.gravado();
    const bom = pedido(SOLTA);
    const sem = (campo: string) => Object.fromEntries(Object.entries(bom).filter(([k]) => k !== campo));
    const tortos: unknown[] = [
      "", "{", "[]", "null", "1", '"x"', {},
      ...Object.keys(bom).map(sem),
      { ...bom, numeros: {} }, { ...bom, v: 1 }, { ...bom, __proto__x: 1 },
      ...[-1, 1.5, "1", null, 4294967296].map((peca) => ({ ...bom, peca })),
      ...["", 1, null, "a".repeat(81), "a\u0000b", "a\nb"].map((nome) => ({ ...bom, nome })),
      ...[[1], [1, 2, 3], [1.5, 2], ["1", 2], null, {}, [2147483648, 0]].flatMap((x) => [{ ...bom, pos: x }, { ...bom, direcao: x }]),
      ...[-1, 0.5, "0"].map((lado) => ({ ...bom, lado })),
      ...["jogador", 0, -7, 7.5, null, "7"].map((dono) => ({ ...bom, dono })),
      ...["true", 1, null].map((escondida) => ({ ...bom, escondida })),
      ...[
        null, "ficha", [], {}, { tipo: "outra" }, { tipo: "ficha" }, { tipo: "ficha", id: "1" }, { tipo: "ficha", id: 1 },
        { tipo: "ficha", id: crypto.randomUUID(), texto: "{}" }, { tipo: "criatura", id: "" }, { tipo: "criatura", id: "../lobo" },
        { tipo: "criatura", id: "Lobo" }, { tipo: "criatura", id: "lobo", raio: 1 }, { ...SOLTA, raio: 1 },
        { ...SOLTA, destreza: 2.5 }, { ...SOLTA, destreza: "3" }, { ...SOLTA, prontidao: null }, { tipo: "improvisada" },
      ].map((origem) => ({ ...bom, origem })),
      // O alcance é só da criatura, e só da que não o tem na fonte.
      { ...bom, alcance: 100 }, criatura("lobo", { alcance: 100 }),
      ...[0, -1, 1.5, "120", null, 100001].map((alcance) => criatura("xorn", { alcance })),
    ];
    for (const t of tortos) {
      const r = await c.por(t);
      assertEquals([r.status, r.corpo.erro], [400, "por_peca_invalida"], texto(t).slice(0, 200));
      assert(r.corpo.frase.length > 0, texto(t));
    }
    const params = { acao: "por_peca", combate: c.combate, id: crypto.randomUUID() };
    const grande = await c.por({ ...bom, nome: "a".repeat(PADRAO.tetoPorPeca) });
    assertEquals([grande.status, grande.corpo], [413, { erro: "por_peca_grande" }]);
    const bytes = await chamar(c.url, c.jwt, params, new Uint8Array([0x22, 0xff, 0x22]));
    assertEquals([bytes.status, bytes.corpo], [400, { erro: "utf8_invalido" }]);
    for (const troca of [{ combate: "x" }, { id: "x" }, { id: "" }]) {
      const r = await chamar(c.url, c.jwt, { ...params, ...troca }, texto(bom));
      assertEquals([r.status, r.corpo], [400, { erro: "pedido_invalido" }]);
    }
    // O motor também recusa, com o código dele, e o dono que não é da mesa é do banco.
    const recusa = async (p: unknown) => (await c.por(p)).corpo.recusa;
    assertEquals(await recusa({ ...bom, direcao: [0, 0] }), "json_invalido");
    assertEquals(await recusa({ ...bom, dono: 99 }), "dono_invalido");
    assertEquals(await c.gravado(), antes);
  } finally {
    await c.parar();
  }
});

Deno.test("o enxame sem alcance na fonte entra sem a função pedir um; a criatura sem ele, não", async () => {
  const c = await cena();
  try {
    assertEquals((await c.por(criatura("xorn"))).corpo.recusa, "falta_alcance");
    const r = await c.por(criatura("enxame-de-aranhas"));
    assertEquals([r.status, r.corpo.eventos?.[0].corpo.alcance], [200, 0], r.texto);
    const { ataques, avisos } = r.corpo.peca.numeros;
    assertEquals(ataques.map((a: any) => a.no_espaco), [true]);
    assertEquals(avisos, [{ codigo: "corpo_de_um_individuo" }]);
    assertEquals((await c.por(criatura("enxame-de-aranhas", { peca: 41, alcance: 100 }))).status, 400);
  } finally {
    await c.parar();
  }
});

Deno.test("a repetição da rede devolve a mesma peça, mesmo com a ficha mudada ou apagada, e nula depois de desfeita", async () => {
  const c = await cena();
  try {
    const f = await ficha(c.mesa, HUMANO);
    const id = crypto.randomUUID();
    const primeira = await c.por(daFicha(f, { dono: 7, lado: 0 }), id);
    assertEquals(primeira.corpo.eventos.map((e: any) => e.tipo), ["colocada"]);
    const depois = await c.gravado();
    const repete = async () => (await c.por(daFicha(f, { dono: 7, lado: 0 }), id)).corpo;
    assertEquals(await repete(), primeira.corpo);
    await sql(`update public.personagens set ficha = '{"atributos": {}}' where id = '${f}'`);
    assertEquals(await repete(), primeira.corpo);
    assertEquals(await c.gravado(), depois);
    // Apagar a ficha no site não tira a peça: só o vínculo.
    await sql(`delete from public.personagens where id = '${f}'`);
    assertEquals(await repete(), { ...primeira.corpo, peca: { ...primeira.corpo.peca, ficha: null } });
    // O mesmo identificador noutro pedido também é repetição, e não põe nada.
    assertEquals((await c.por(criatura("lobo", { peca: 41 }), id)).corpo.eventos, primeira.corpo.eventos);
    await c.mestre({ v: 1, tipo: "desfazer", evento: primeira.corpo.seq });
    assertEquals(await repete(), { ...primeira.corpo, peca: null });
    assertEquals((await rpcComo(U.mestre, "grid_pecas_do_mestre", { p_combate: c.combate })).corpo, []);
  } finally {
    await c.parar();
  }
});

Deno.test("desfazer o pôr escondida, num pedido sem `ate`: saem os dois eventos, a linha e os bases, e o jogador não recebe nada", dentro, async () => {
  const PECA_1 = lerFixture("cenario/02-por-a-peca-1.json").intencao; // do jogador 7, em (300, 200)
  // Um base por intenção, para ele cair no par; e o de sempre. O par feito em dois gestos deixa um base entre os dois.
  for (const [baseACada, gestos] of [[1, 1], [PADRAO.baseACada, 1], [1, 2]]) {
    const c = await cena(undefined, { baseACada });
    try {
      await c.mestre(PECA_1);
      await c.por(pedido(SOLTA, { peca: 41, nome: "Vizinha", pos: [900, 900] }));
      const deJogador = async () => [
        (await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: c.combate })).corpo,
        (await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 })).corpo,
        (await sql(`select public.teste_canal('${c.combate}') as m`) as any[])[0].m,
      ];
      const pecas = async () => (await c.gravado() as any[])[0].pecas;
      const antes = { jogador: await deJogador(), pecas: await pecas(), bases: await bases(c.combate) };

      const posta = await c.por(pedido(SOLTA, { pos: [300, 380], escondida: gestos === 1 }));
      if (gestos === 1) assertEquals(await deJogador(), antes.jogador, "pôr escondida não manda nada");
      else await c.mestre({ v: 2, tipo: "esconder", peca: 40, marca: false });
      const n = posta.corpo.eventos[0].seq as number;
      assertEquals((await estado(c.combate)).seq, n + 1);
      assertEquals((await pecas()).length, 2);
      const comEla = await deJogador();

      const id = crypto.randomUUID();
      const desfaz = () => chamar(c.url, c.jwt, { acao: "intencao", combate: c.combate, id }, texto({ v: 1, tipo: "desfazer", evento: n + 1 }));
      const r = await desfaz();
      assertEquals(r.corpo.eventos?.map((e: any) => [e.seq, e.tipo, e.evento]), [[n + 2, "desfeito", n + 1], [n + 3, "desfeito", n]], r.texto);
      assertEquals(await pecas(), antes.pecas, "só a linha dela sai");
      assertEquals(await deJogador(), gestos === 1 ? antes.jogador : comEla, "o desfazer não manda nada ao jogador");
      const ficam = await bases(c.combate);
      assert(!ficam.includes(n) && !ficam.includes(n + 1), `base de um evento desfeito: ${ficam}`);
      assertEquals(ficam.includes(n + 3), baseACada === 1);
      const depois = await c.gravado();
      assertEquals((await desfaz()).corpo.eventos, r.corpo.eventos, "a repetição da rede devolve os dois");
      assertEquals(await c.gravado(), depois);

      // O número fica livre, a peça nova traz a linha dela, e o próximo desfazer acha o caminho.
      const outra = await c.por(pedido(SOLTA, { nome: "Outra", pos: [300, 380], escondida: true }));
      assertEquals(outra.corpo.peca.nome, "Outra");
      await c.mestre({ v: 1, tipo: "desfazer", evento: n + 5 });
      await c.mestre({ v: 1, tipo: "desfazer", evento: n - 1 });
      assertEquals(await pecas(), null);
    } finally {
      await c.parar();
    }
  }
});

Deno.test("a ficha que muda de mesa, some ou vira vaga entre a leitura e a gravação: recusa, e nada fica", dentro, async () => {
  const c = await cena();
  try {
    const outra = await novaMesa();
    const real = c.deps.nucleo.banco;
    for (const [codigo, muda] of [
      ["ficha_desconhecida", (f: string) => `update public.personagens set mesa_id = '${outra.mesa}' where id = '${f}'`],
      ["ficha_desconhecida", (f: string) => `delete from public.personagens where id = '${f}'`],
      ["vaga_sem_jogador", (f: string) => `update public.personagens set vaga = 'Arqueiro' where id = '${f}'`],
    ] as const) {
      const f = await ficha(c.mesa, HUMANO);
      const antes = await c.gravado();
      const banco: Banco = {
        ...real,
        anexarPeca: async (a) => {
          await sql(muda(f));
          return await real.anexarPeca(a);
        },
      };
      const p = { combate: c.combate, id: crypto.randomUUID(), corpo: texto(daFicha(f, { dono: 7 })) };
      const r = await porPeca({ ...c.deps.nucleo, banco }, U.mestre, p);
      const { recusa, frase } = r.corpo as { recusa: string; frase: string };
      assertEquals([r.status, recusa], [200, codigo]);
      // A mesma frase de quem chega depois da mudança.
      assertEquals({ recusa, frase }, (await c.por(daFicha(f, { dono: 7 }))).corpo);
      assertEquals(await c.gravado(), antes, codigo);
    }
  } finally {
    await c.parar();
  }
});

Deno.test("mais de 1.100 eventos ao pôr: a recusa do Mestre, e nada fica", dentro, async () => {
  const c = await cena();
  try {
    const real = c.deps.nucleo.banco;
    const { seq } = (await c.gravado() as { seq: number }[])[0];
    const antes = await c.gravado();
    const banco: Banco = { ...real, anexarPeca: (a) => real.anexarPeca({ ...a, eventos: Array.from({ length: 1101 }, (_, i) => ({ ...a.eventos[0], seq: seq + 1 + i })) }) };
    const r = await porPeca({ ...c.deps.nucleo, banco }, U.mestre, { combate: c.combate, id: crypto.randomUUID(), corpo: texto(pedido(SOLTA)) });
    assertEquals([r.status, r.corpo], [200, EVENTOS_DEMAIS]);
    assertEquals(await c.gravado(), antes);
  } finally {
    await c.parar();
  }
});

Deno.test("o conflito: grava na vez seguinte sem refazer a conta; o que não passa dá 409; e o encerrado também", dentro, async () => {
  const c = await cena();
  try {
    const f = await ficha(c.mesa, HUMANO);
    const real = c.deps.nucleo.banco;
    let [contas, conflitos] = [0, 1];
    const banco: Banco = {
      ...real,
      anexarPeca: (a) => real.anexarPeca(conflitos-- > 0 ? { ...a, esperado: a.esperado - 1 } : a),
    };
    const fichas = async (): Promise<Fichas> => {
      const m = await c.deps.nucleo.fichas();
      return { ...m, numeros_da_ficha: (t) => (contas++, m.numeros_da_ficha(t)) };
    };
    const deps = { ...c.deps.nucleo, banco, fichas, config: { ...PADRAO, prazoConflitoMs: 200 } };
    const pede = (peca: number, x: number) =>
      porPeca(deps, U.mestre, { combate: c.combate, id: crypto.randomUUID(), corpo: texto(daFicha(f, { peca, pos: [x, 200] })) });
    const r = await pede(40, 300);
    assertEquals([r.status, (r.corpo as any).peca.peca, contas, conflitos], [200, 40, 1, -1]);
    const antes = await c.gravado();
    conflitos = Infinity;
    assertEquals(await pede(41, 400), { status: 409, corpo: { erro: "fila_ocupada" } });
    assertEquals(contas, 2);
    assertEquals(await c.gravado(), antes);
    // O estado que passa dos tetos do motor para antes de a conta começar.
    for (const [codigo, config] of [["estado_grande", { tetoInstantaneo: 10 }], ["mapa_grande", { tetoMapa: 10 }]] as const) {
      c.deps.nucleo.config = { ...PADRAO, ...config };
      const x = await c.por(daFicha(f, { peca: 41, pos: [400, 200] }));
      assertEquals([x.status, x.corpo], [413, { erro: codigo }]);
    }
    c.deps.nucleo.config = PADRAO;
    await rpcComo(U.mestre, "grid_encerrar_combate", { p_combate: c.combate, p_encerrar: true });
    const fim = await c.por(daFicha(f, { peca: 42, pos: [400, 200] }));
    assertEquals([fim.status, fim.corpo], [409, { erro: "combate_encerrado" }]);
    assertEquals(await c.gravado(), antes);
  } finally {
    await c.parar();
  }
});

Deno.test("o módulo das fichas só abre quando há o que calcular, e a falha dele é 500 sem nada da ficha no log", dentro, async () => {
  const c = await cena();
  const original = console.error;
  const linhas: string[] = [];
  try {
    let abriu = 0;
    const real = c.deps.nucleo.fichas;
    c.deps.nucleo.fichas = () => (abriu++, real());
    const f = await ficha(c.mesa, { ...HUMANO, notas: "CANARIO-FICHA" }, { nome: "CANARIO-NOME" });
    const vaga = await ficha(c.mesa, HUMANO, { vaga: "Arqueiro", dono: U.mestre });
    await c.mestre(lerFixture("cenario/02-por-a-peca-1.json").intencao);
    await c.mestre({ v: 1, tipo: "virar", peca: 1, direcao: [0, 1] });
    await c.por("{");
    await c.por(daFicha(crypto.randomUUID()));
    await c.por(daFicha(vaga, { dono: 7 }));
    await c.por(daFicha(f), undefined, await jwtUsuario(U.jogador));
    await c.por(pedido({ ...SOLTA, destreza: 8 }));
    assertEquals(abriu, 0);
    const id = crypto.randomUUID();
    const longe = { pos: [300, 550] };
    assert((await c.por(daFicha(f, longe), id)).corpo.eventos);
    assertEquals(abriu, 1);
    await c.por(daFicha(f, longe), id);
    assertEquals(abriu, 1);

    console.error = (...a: unknown[]) => void linhas.push(a.map(String).join(" "));
    const antes = await c.gravado();
    const tabelas = JSON.stringify({ v: 1, erro: "tabelas_invalidas", detalhe: "as tabelas não abrem" });
    for (const [codigo, falha] of [
      ["erro_interno", () => Promise.reject(new Error("o módulo não abre"))],
      ["motor", () => Promise.resolve({ numeros_da_ficha: () => tabelas, numeros_da_criatura: () => tabelas })],
    ] as [string, () => Promise<Fichas>][]) {
      c.deps.nucleo.fichas = falha;
      const r = await c.por(daFicha(f, { peca: 41, pos: [300, 700], nome: "CANARIO-PECA" }));
      assertEquals([r.status, r.corpo], [500, { erro: codigo }]);
    }
    // O erro do banco que só parece uma das recusas é falha, não recusa.
    c.deps.nucleo.fichas = real;
    for (const e of [new ErroBanco(409, "23503", "outra_chave"), new ErroBanco(400, "22023", "ficha_desconhecida")]) {
      c.deps.nucleo.banco = { ...c.deps.nucleo.banco, anexarPeca: () => Promise.reject(e) };
      const r = await c.por(daFicha(f, { peca: 41, pos: [300, 700], nome: "CANARIO-PECA" }));
      assertEquals([r.status, r.corpo], [500, { erro: "erro_interno" }]);
    }
    assertEquals(await c.gravado(), antes);
    assertEquals(linhas.length, 4);
    for (const s of ["CANARIO", f]) assert(!linhas.join("\n").includes(s), linhas.join("\n"));
  } finally {
    console.error = original;
    await c.parar();
  }
});

Deno.test("o jogador não sabe de onde a peça do Mestre veio: com o mesmo corpo à vista, tudo o que ele recebe é igual", async () => {
  const CANARIOS = ["CANARIO-PECA", "CANARIO-FICHA", "CANARIO-ARMA"];
  const PECA_1 = lerFixture("cenario/02-por-a-peca-1.json").intencao; // do jogador 7, em (300, 200)
  const armado = {
    ...HUMANO,
    equipamento: { conjuntos: [{ ativo: true, maoHabil: { ref: "c", nome: "CANARIO-ARMA", item: {
      nome: "CANARIO-ARMA", tipo: "arma", arma: { classe: "haste", ticks: 7, dado: 5, danoBonus: 0, tipoDano: "corte" } } } }] },
  };
  /** Um combate com a peça 40 posta por esta origem; devolve o que o jogador recebeu, e o que não pode estar lá. */
  const mundo = async (origem: (mesa: string) => Promise<unknown>, escondida: boolean) => {
    const c = await cena();
    try {
      await c.mestre(PECA_1);
      const o = await origem(c.mesa) as { tipo: string; id?: string };
      const r = await c.por(pedido(o, { nome: "CANARIO-PECA", pos: [300, 380], escondida }));
      assert(r.corpo.eventos, JSON.stringify(r.corpo));
      const j7 = await jwtUsuario(U.jogador);
      // O jogador joga, tenta a peça e tenta a ação do Mestre.
      const au = (peca: number) => JSON.parse(c.deps.nucleo.motor.numero(CHAVE, "jogadores", peca)).numero;
      const joga = [];
      for (const i of [
        { v: 1, tipo: "virar", peca: au(1), direcao: [0, 1] },
        { v: 1, tipo: "virar", peca: au(40), direcao: [0, 1] },
        { v: 1, tipo: "mover", peca: au(1), rota: [[300, 200], [300, 260]], visto: [300, 200] },
      ]) {
        const x = await chamar(c.url, j7, { acao: "jogada", combate: c.combate, id: crypto.randomUUID() }, texto(i));
        joga.push([x.status, x.texto]);
      }
      const p = await c.por(pedido(SOLTA), undefined, j7);
      const abriu = await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: c.combate });
      const lotes = await rpcComo(U.jogador, "grid_lotes_desde", { p_combate: c.combate, p_aseq: 0 });
      assertEquals([abriu.status, lotes.status], [200, 200]);
      const lista = await rpcComo(U.jogador, "grid_pecas_do_mestre", { p_combate: c.combate });
      const tabela = await restComo(U.jogador, `/grid_peca?combate_id=eq.${c.combate}`);
      assertEquals(lista.corpo.message, "combate_inexistente");
      assertEquals([tabela.status, tabela.corpo], [200, []]);
      const canal = (await sql(`select public.teste_canal('${c.combate}') as m`) as any[])[0].m;
      const mensagens = canal.map((m: any) => {
        const { id: _, ...payload } = m.payload;
        return { evento: m.evento, topico: m.topico, payload };
      });
      const recebido = JSON.stringify([abriu.corpo, lotes.corpo, mensagens, joga, [p.status, p.texto], tabela.corpo])
        .replaceAll(c.combate, "<combate>");
      assert(mensagens.length > 0 && recebido.includes("300"));
      for (const s of [...CANARIOS, "origem", "criatura", "improvisada", "numeros", "ataques", "avisos", "regua", "jogada", "dano"]) {
        assert(!recebido.includes(s), `${s} chegou ao jogador`);
      }
      if (o.id) assert(!recebido.includes(o.id), `${o.id} chegou ao jogador`);
      // A improvisada não tem jogada nem dano; as outras têm, e só o Mestre os lê.
      const { jogada, dano } = r.corpo.peca.numeros.ataques[0];
      assertEquals([typeof jogada, typeof dano], o.tipo === "improvisada" ? ["undefined", "undefined"] : ["string", "string"]);
      // Entre aspas, soltas ou dentro de outro JSON: sem elas, "3d6" casa com um pedaço de UUID.
      for (const t of [jogada, dano].filter((t) => t !== undefined)) {
        assert(!recebido.includes(`"${t}"`) && !recebido.includes(`"${t}\\"`), `${t} chegou ao jogador`);
      }
      return { recebido, numeros: r.corpo.peca.numeros };
    } finally {
      await c.parar();
    }
  };
  const bicho = (id: string) => () => Promise.resolve({ tipo: "criatura", id });
  const deFicha = (f: unknown) => async (mesa: string) => ({ tipo: "ficha", id: await ficha(mesa, f, { nome: "CANARIO-FICHA" }) });
  const baixo = { ...HUMANO, corpo: { altura: 1.7, massa: 60 } };
  for (const escondida of [false, true]) {
    // Cada grupo tem o mesmo raio, altura e apoio (o que a vista mostra), e o resto diferente.
    for (const grupo of [
      [deFicha(armado), bicho("nabasu"), bicho("bodak"), bicho("rakshasa")],
      [deFicha(baixo), bicho("zumbi-humano"), bicho("trogloditas"), () => Promise.resolve(SOLTA)],
    ]) {
      const mundos = [];
      for (const o of grupo) mundos.push(await mundo(o, escondida));
      const corpo = (m: { numeros: any }) => [m.numeros.raio, m.numeros.altura, m.numeros.apoio];
      const resto = (m: { numeros: any }) => JSON.stringify([m.numeros.raciocinio, m.numeros.destreza, m.numeros.fah, m.numeros.passos, m.numeros.alcance]);
      for (const m of mundos.slice(1)) {
        assertEquals(corpo(m), corpo(mundos[0]));
        assertEquals(m.recebido, mundos[0].recebido);
      }
      assertEquals(new Set(mundos.map(resto)).size, mundos.length, "os números têm de ser outros");
    }
  }
});

Deno.test("o trecho da prova real que põe a peça roda aqui também, contra o banco de teste", async () => {
  const c = await cena();
  try {
    const contas: Record<string, string> = { mestre: U.mestre, jogador: U.jogador };
    const recebido: string[] = [];
    const guardar = (quem: string, v: unknown) => (quem === "mestre" || recebido.push(JSON.stringify(v)), v);
    const vista = async () => {
      const { corpo } = await rpcComo(U.jogador, "grid_abrir_do_jogador", { p_combate: c.combate });
      recebido.push(JSON.stringify(corpo));
      return corpo;
    };
    const falhas: string[] = [];
    const fichas: string[] = [];
    const anotado: string[] = [];
    let conferidas = 0;
    await provarPorPeca({
      conferir: (ok: boolean, t: string) => (conferidas++, ok || falhas.push(t)),
      funcao: async (quem: string, params: Record<string, string>, corpo: string) =>
        guardar(quem, await chamar(c.url, await jwtUsuario(contas[quem]), params, corpo)),
      rpc: async (quem: string, nome: string, args: Record<string, unknown>) => guardar(quem, await rpcComo(contas[quem], nome, args)),
      // A ficha entra pelo dono do banco: a RLS dela é do site, que o molde não copia.
      rest: async (quem: string, caminho: string, init: RequestInit) => {
        const linha = JSON.parse(init.body as string);
        if (caminho === "/personagens") assert(anotado.some((t) => t.includes(linha.id)), "o id se anota antes de a ficha existir");
        if (caminho !== "/personagens") return await porComo(contas[quem], caminho, [linha]);
        return { status: 201, corpo: [{ id: await ficha(linha.mesa_id, linha.ficha, { id: linha.id, nome: linha.nome, dono: linha.dono_id }) }] };
      },
      raiz: decodeURIComponent(new URL("../../../", import.meta.url).pathname).replace(/^\/(?=[A-Za-z]:)/, ""),
      mesa: c.mesa,
      combate: c.combate,
      eu: (await vista()).eu,
      idDoMestre: U.mestre,
      outros: ["jogador"],
      receber: async () => (await vista()).vista,
      visto: () => recebido.join("\n").replaceAll("\\", ""),
      fichas,
      anotar: (t: string) => anotado.push(t),
    });
    assertEquals(falhas, []);
    assertEquals([conferidas, fichas.length], [14, 1]);
    assertEquals(anotado, [`ficha a criar: ${fichas[0]}, na mesa ${c.mesa}`]);

    // A limpeza só apaga a ficha da prova: a do jogador, a de outra mesa e a de outro nome ficam.
    const outra = await novaMesa();
    const nome = "PROVA ficha (apagar)";
    const alheias = [
      await ficha(c.mesa, HUMANO, { nome }),
      await ficha(outra.mesa, HUMANO, { nome, dono: U.mestre }),
      await ficha(c.mesa, HUMANO, { nome: "Kael", dono: U.mestre }),
    ];
    let recusadas: string[] = [];
    let apagou = 0;
    let antesDeApagar = "";
    const limpar = (quais: string[]) => (recusadas = [], apagou = 0, limparFichas({
      conferir: (ok: boolean, t: string) => ok || recusadas.push(t),
      rest: async (_: string, caminho: string, init?: RequestInit) => {
        const onde = [...new URL(caminho, "http://x").searchParams].filter(([k]) => k !== "select").map(([k, v]) => `${k} = ${aspas(v.replace(/^eq\./, ""))}`).join(" and ");
        const linhas = ((await sql(`select id, dono_id, mesa_id, nome from public.personagens where ${onde}`)) ?? []) as unknown[];
        if (init?.method !== "DELETE") return { status: 200, corpo: linhas };
        apagou++;
        if (antesDeApagar) await sql(antesDeApagar);
        const saem = ((await sql(`select id from public.personagens where ${onde}`)) ?? []) as unknown[];
        await sql(`delete from public.personagens where ${onde}`);
        return { status: 200, corpo: saem };
      },
      anotar: (t: string) => anotado.push(t),
      fichas: quais,
      idDoMestre: U.mestre,
      mesa: c.mesa,
    }));
    const restam = async () => ((await sql(`select id from public.personagens where id in (${[...alheias, ...fichas].map(aspas).join()})`)) as { id: string }[]).map((x) => x.id).sort();
    // A que muda entre a leitura e o apagar também fica: o apagar leva as quatro condições.
    for (const [muda, volta] of [
      ["nome = 'Kael'", `nome = '${nome}'`],
      [`mesa_id = '${outra.mesa}'`, `mesa_id = '${c.mesa}'`],
      [`dono_id = '${U.jogador}'`, `dono_id = '${U.mestre}'`],
    ]) {
      antesDeApagar = `update public.personagens set ${muda} where id = '${fichas[0]}'`;
      await limpar(fichas);
      assertEquals([apagou, recusadas.length, (await restam()).length], [1, 1, 4], `${muda}: ${recusadas.join("; ")}`);
      await sql(`update public.personagens set ${volta} where id = '${fichas[0]}'`);
    }
    antesDeApagar = "";
    await limpar([...alheias, ...fichas]);
    assertEquals([apagou, recusadas.length], [1, 3], recusadas.join("; "));
    assertEquals(await restam(), [...alheias].sort());
    assertEquals(anotado.slice(1), [`ficha apagada: ${fichas[0]}`]);
  } finally {
    await c.parar();
  }
});
