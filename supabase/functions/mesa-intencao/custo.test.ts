// O custo de CPU de uma intenção na função, no pior caso (ADR 0018, seção Medida).
//
// O teto da Edge do Supabase é de 2 s de CPU por worker, sem contar o IO. Aqui o
// banco é de mentira (devolve a carga pronta e aceita a gravação), então o tempo
// medido é só o da função: a decodificação do base64, o motor em WebAssembly
// (`intencao` ou `desfazer`, e o `filtrar`), o JSON e a base64 de volta.
//
// O estado é o do `the_view_worst_case` do motor (crates/centelha-grid/tests/
// board_view.rs): um mapa de 8000 por 3200 cm com um muro no meio e 200 portas
// longe da vista, 512 peças do grupo de um lado do muro e 512 do Mestre do
// outro, sem nenhum par à vista, com a vista que o servidor guardou já cheia
// (512 peças e 200 portas). Monta-se pelas intenções `por` do próprio motor.
//
// O teto de 600 ms é o dos 2 s com folga de 3 (a CPU do Edge é compartilhada e a
// do runner do CI é lenta). O número sai no log; a prova é o teto.

import { intencao, PADRAO } from "./nucleo.ts";
import type { Banco, Carga, Evento } from "./tipos.ts";
import { assert, assertEquals, criarDeps, motor, U } from "./teste_apoio.ts";

const TETO_MS = 600;
const CHAVE = "000102030405060708090a0b0c0d0e0f";

function paraBase64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
const deBase64 = (t: string) => Uint8Array.from(atob(t), (c) => c.charCodeAt(0));

function mapaDoPiorCaso(): string {
  const portas = Array.from(
    { length: 200 },
    (_, i) =>
      `{"de":[7900,${i * 15}],"ate":[7900,${i * 15 + 15}],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"}`,
  ).join(",");
  return `{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":8000,"altura":3200,` +
    `"regioes":[{"tipo":"piso","pontos":[[0,0],[8000,0],[8000,3200],[0,3200]]}],` +
    `"muros":[{"de":[3000,0],"ate":[3000,3200],"espessura":10,"tapa":true},` +
    `{"de":[7000,0],"ate":[7000,3200],"espessura":10,"tapa":true},${portas}],"beiras":[]}`;
}

function por(i: number, pos?: [number, number]): string {
  const grupo = i < 512;
  const col = Math.floor((i % 512) / 32);
  const linha = i % 32;
  const x = grupo ? 100 + col * 100 : 3100 + col * 100;
  return JSON.stringify({
    v: 1,
    tipo: "por",
    peca: i,
    corpo: {
      pos: pos ?? [x, 50 + linha * 100],
      raio: 25,
      direcao: [1, 0],
      de_pe: true,
      lado: grupo ? 0 : 1,
      fah: 10,
      alcance: 100,
      altura: 170,
      apoio: "bipede",
      dono: grupo ? i % 4 : "mestre",
      passos: { batalha: 250, arranque: 600, corrida: 900 },
      chaves: null,
    },
  });
}

function resposta(texto: string): { eventos: Evento[]; instantaneo: string; hash: string } {
  const r = JSON.parse(texto);
  assert(r.eventos !== undefined, texto.slice(0, 300));
  return r;
}

interface Pior {
  mapa: string;
  /** O estado com as 1024 peças. */
  base: { instantaneo: string; seq: number; hash: string };
  /** O mesmo estado, depois de uma intenção `virar` do Mestre numa peça do grupo, e os eventos dela. */
  depois: { instantaneo: string; seq: number; hash: string; eventos: Evento[] };
  /** Com ele, o base mais novo é o do próprio estado, sem evento depois: a função desce ao `base`. */
  baseNoFim?: boolean;
  /** Os bases gravados, do mais novo ao mais velho: cada um é lido com os eventos que vieram depois dele. */
  bases?: { instantaneo: string; seq: number; hash: string }[];
  /** A vista que o servidor guardou para cada um dos dois estados. */
  vista: string;
  vistaDepois: string;
}

let _pior: Pior | null = null;
function pior(): Pior {
  if (_pior) return _pior;
  const mapa = mapaDoPiorCaso();
  const novo = JSON.parse(motor.novo_combate(mapa, "pgr"));
  let instantaneo: Uint8Array = deBase64(novo.instantaneo);
  let seq = 0;
  let hash = novo.hash as string;
  for (let i = 0; i < 1024; i++) {
    const r = resposta(motor.intencao(instantaneo, mapa, "mestre", por(i)));
    instantaneo = deBase64(r.instantaneo);
    seq += r.eventos.length;
    hash = r.hash;
  }
  const base = { instantaneo: paraBase64(instantaneo), seq, hash };
  const virar = resposta(
    motor.intencao(instantaneo, mapa, "mestre", JSON.stringify({ v: 1, tipo: "virar", peca: 0, direcao: [0, 1] })),
  );
  const depois = {
    instantaneo: virar.instantaneo,
    seq: seq + virar.eventos.length,
    hash: virar.hash,
    eventos: virar.eventos,
  };
  const v = JSON.parse(motor.vista(instantaneo, mapa, "jogadores", "", CHAVE));
  assertEquals(v.vista.pecas.length, 512, "o pior caso: 512 peças do grupo na vista");
  assertEquals(v.vista.portas.length, 200, "e as 200 portas");
  const w = JSON.parse(motor.vista(deBase64(depois.instantaneo), mapa, "jogadores", "", CHAVE));
  return (_pior = { mapa, base, depois, vista: JSON.stringify(v.vista), vistaDepois: JSON.stringify(w.vista) });
}

/** Um banco de mentira que devolve a carga pronta e aceita a gravação (sem IO: o tempo é só da função). */
function bancoDeMentira(p: Pior, estado: { instantaneo: string; seq: number; hash: string }, vista: string) {
  const gravado: { lote: string | null; vista: string | null }[] = [];
  const carga: Carga = {
    mesa: "m",
    sistema: "pgr",
    papel: "mestre",
    seq: estado.seq,
    hash: estado.hash,
    instantaneo: estado.instantaneo,
    mapa: p.mapa,
    base: null,
    repetida: null,
    chave: CHAVE,
    vista,
    aseq: 3,
    tem_mapa: true,
  };
  const banco: Banco = {
    carregar: () => Promise.resolve(structuredClone(carga)),
    mapaDoMestre: () => Promise.resolve(null),
    abrirCombate: () => Promise.reject(new Error("não")),
    chaveDoMestre: () => Promise.resolve(null),
    definirAparencia: () => Promise.reject(new Error("não")),
    definirAnotacao: () => Promise.reject(new Error("não")),
    avisos: () => Promise.reject(new Error("não")),
    imagensOrfas: () => Promise.reject(new Error("não")),
    carregarParaPor: () => Promise.reject(new Error("não")),
    anexarPeca: () => Promise.reject(new Error("não")),
    carregarJogador: () => Promise.reject(new Error("não")),
    anexarDoJogador: () => Promise.reject(new Error("não")),
    carregarPedir: () => Promise.reject(new Error("não")),
    gravarPedido: () => Promise.reject(new Error("não")),
    carregarConfirmar: () => Promise.reject(new Error("não")),
    anexarDoPedido: () => Promise.reject(new Error("não")),
    historico: (_combate, desde) => {
      const base = p.bases?.find((b) => desde === null || b.seq === desde);
      if (base) return Promise.resolve({ base, eventos: p.depois.eventos.filter((e) => e.seq > base.seq), bases: p.bases!.map((b) => b.seq) });
      return Promise.resolve(p.baseNoFim && desde === null ? { base: estado, eventos: [], bases: [estado.seq, p.base.seq] } : {
        base: { seq: p.base.seq, hash: p.base.hash, instantaneo: p.base.instantaneo },
        eventos: p.depois.eventos,
        bases: [p.base.seq],
      });
    },
    anexar: (a) => {
      gravado.push({ lote: a.lote, vista: a.vista });
      return Promise.resolve({
        ok: true as const,
        repetida: false,
        seq: a.esperado + a.eventos.length,
        seq_de: a.esperado + 1,
        seq_ate: a.esperado + a.eventos.length,
        hash: a.hash,
        base: a.base,
      });
    },
  };
  return { banco, gravado };
}

async function medir(
  nome: string,
  p: Pior,
  estado: { instantaneo: string; seq: number; hash: string },
  vista: string,
  texto: string,
  vezes = 5,
) {
  const { banco, gravado } = bancoDeMentira(p, estado, vista);
  const deps = criarDeps({}, banco).nucleo;
  const tempos: number[] = [];
  let ultima: Awaited<ReturnType<typeof intencao>> | null = null;
  for (let i = 0; i < vezes; i++) {
    const inicio = performance.now();
    ultima = await intencao(deps, U.mestre, { combate: "c", id: crypto.randomUUID(), texto });
    tempos.push(performance.now() - inicio);
    assertEquals(ultima.status, 200, JSON.stringify(ultima.corpo).slice(0, 300));
  }
  const ordenados = [...tempos].sort((a, b) => a - b);
  const mediana = ordenados[Math.floor(ordenados.length / 2)];
  console.log(
    `custo ${nome}: ${tempos.map((t) => t.toFixed(0)).join(" ")} ms (mediana ${mediana.toFixed(0)} ms, teto ${TETO_MS} ms)`,
  );
  return { mediana, tempos, ultima: ultima!, gravado };
}

/**
 * O maior evento: o fechamento do Tick com as 1.024 peças no relógio, cada uma com a ordem de andar (o `tick` leva
 * a posição de cada uma e o que mais mudou). Monta pelas intenções do próprio motor: a iniciativa de todas, uma
 * ordem `ir` por peça, e o estado fica pronto para o `fechar_tick`.
 */
let _tick: { instantaneo: string; seq: number; hash: string; vista: string; eventos: Evento[] } | null = null;
function tickPior(p: Pior) {
  if (_tick) return _tick;
  let instantaneo = deBase64(p.base.instantaneo);
  let seq = p.base.seq;
  let hash = p.base.hash;
  const eventos: Evento[] = [];
  const aplica = (texto: string) => {
    const r = resposta(motor.intencao(instantaneo, p.mapa, "mestre", texto));
    eventos.push(...r.eventos);
    instantaneo = deBase64(r.instantaneo);
    seq += r.eventos.length;
    hash = r.hash;
  };
  aplica(JSON.stringify({
    v: 1,
    tipo: "iniciativa",
    rolagens: Array.from({ length: 1024 }, (_, i) => ({ peca: i, iniciativa: 10, d6: 0 })),
  }));
  for (let i = 0; i < 1024; i++) {
    const grupo = i < 512;
    const col = Math.floor((i % 512) / 32);
    const x = (grupo ? 100 + col * 100 : 3100 + col * 100) + 30;
    aplica(JSON.stringify({
      v: 1,
      tipo: "ordem",
      peca: i,
      ordem: { tipo: "ir", destino: [x, 50 + (i % 32) * 100], passo: 150, salto: false },
    }));
  }
  const v = JSON.parse(motor.vista(instantaneo, p.mapa, "jogadores", "", CHAVE));
  return (_tick = { instantaneo: paraBase64(instantaneo), seq, hash, vista: JSON.stringify(v.vista), eventos });
}

Deno.test("o custo do maior evento, o fechamento do Tick com 1.024 peças andando, cabe no teto de 600 ms", async () => {
  const p = pior();
  const t = tickPior(p);
  const r = await medir("fechar o Tick de 1.024 peças", p, t, t.vista, JSON.stringify({ v: 1, tipo: "fechar_tick" }), 3);
  const eventos = (r.ultima.corpo as { eventos?: Evento[] }).eventos;
  assert(eventos !== undefined && eventos.some((e) => e.tipo === "tick"), "o Tick fechou");
  console.log(`o evento do Tick tem ${JSON.stringify(eventos).length} bytes`);
  assert(r.mediana <= TETO_MS, `a mediana de ${r.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
});

/**
 * O refazer nos piores históricos, com as 1.024 peças. Ele relê tudo desde o base, e o base sai com o evento desfeito:
 * sobra o do Tick anterior, ou o de 10.000 eventos atrás.
 */
Deno.test("o refazer do Mestre no pior histórico cabe no teto de 600 ms", async () => {
  const p = pior();
  const t = tickPior(p);
  const tick = resposta(motor.intencao(deBase64(t.instantaneo), p.mapa, "mestre", '{"v":1,"tipo":"fechar_tick"}')).eventos;
  assertEquals(tick.map((e) => e.tipo), ["tick"]);
  const desfeito = (seq: number, evento: number): Evento => ({ v: 1, seq, tipo: "desfeito", evento });

  // 1. O Tick em que todas andam, fechado e desfeito 40 vezes: nenhum deixa base, e a lista leva os 40.
  const ticks = [...t.eventos];
  for (let s = t.seq + 1; s < t.seq + 80; s += 2) ticks.push({ ...tick[0], seq: s }, desfeito(s + 1, s));
  // 2. Os 10.000 gestos de fora da luta, até o base seguinte, que o desfazer do último grava: a função desce um.
  const gestos: Evento[] = Array.from({ length: PADRAO.baseACada - 1 }, (_, k) => (
    { ...p.depois.eventos[0], seq: p.base.seq + 1 + k, peca: k % 512, direcao: (k >> 9) % 2 ? [1, 0] : [0, 1] }
  ));
  const fim = gestos.at(-1)!.seq;
  gestos.push(desfeito(fim + 1, fim));

  for (const [nome, eventos, baseNoFim] of [["40 Ticks desfeitos", ticks, false], ["10.000 gestos", gestos, true]] as const) {
    const r = JSON.parse(motor.refazer(deBase64(p.base.instantaneo), p.mapa, JSON.stringify(eventos)));
    const estado = { instantaneo: r.instantaneo as string, seq: eventos.at(-1)!.seq, hash: r.hash as string };
    const v = JSON.parse(motor.vista(deBase64(estado.instantaneo), p.mapa, "jogadores", "", CHAVE));
    const alvo = eventos.at(-1)!.evento as number;
    const m = await medir(`refazer depois de ${nome}`, { ...p, depois: { ...estado, eventos }, baseNoFim }, estado,
      JSON.stringify(v.vista), JSON.stringify({ v: 1, tipo: "restaurar", evento: alvo }));
    assertEquals((m.ultima.corpo as { eventos?: Evento[] }).eventos, [{ v: 1, seq: estado.seq + 1, tipo: "restaurado", evento: alvo }]);
    assert(m.gravado.at(-1)!.lote !== null, "o grupo vê a mudança: a vista inteira vai");
    assert(m.mediana <= TETO_MS, `a mediana de ${m.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
  }
});

/**
 * O desfazer de uma peça só no pior histórico que o motor aceita (2.000.000 de bytes de JSON), com as 1.024 peças: a
 * mudança dela é a primeira de todas, e a função lê a lista três vezes, do base mais novo ao mais velho. O tempo do
 * banco e da rede não entra aqui.
 */
Deno.test("o desfazer de uma peça só no pior histórico cabe no teto de 600 ms", async () => {
  const p = pior();
  const eventos: Evento[] = [{ ...p.depois.eventos[0], seq: p.base.seq + 1, peca: 1023, direcao: [0, 1] }];
  for (let k = 0, bytes = 200; bytes < 1_999_000; k++) {
    const e = { ...eventos[0], seq: p.base.seq + 2 + k, peca: k % 512, direcao: (k >> 9) % 2 ? [1, 0] : [0, 1] };
    bytes += JSON.stringify(e).length + 1;
    eventos.push(e);
  }
  /** O base que ficou gravado depois de `n` eventos. */
  const em = (n: number) => {
    const r = JSON.parse(motor.refazer(deBase64(p.base.instantaneo), p.mapa, JSON.stringify(eventos.slice(0, n))));
    return { instantaneo: r.instantaneo as string, seq: p.base.seq + n, hash: r.hash as string };
  };
  const cada = PADRAO.baseACada;
  const cheios = Math.floor(eventos.length / cada) * cada;
  const bases = [em(cheios), em(cheios - cada), p.base];
  const estado = em(eventos.length);
  const v = JSON.parse(motor.vista(deBase64(estado.instantaneo), p.mapa, "jogadores", "", CHAVE));
  const m = await medir(`desfazer só uma peça depois de ${eventos.length} gestos`, { ...p, depois: { ...estado, eventos }, bases }, estado,
    JSON.stringify(v.vista), JSON.stringify({ v: 1, tipo: "desfazer_peca", peca: 1023 }));
  const [e] = (m.ultima.corpo as { eventos: Evento[] }).eventos;
  assertEquals([e.tipo, e.evento], ["peca_devolvida", p.base.seq + 1]);
  assert(m.mediana <= TETO_MS, `a mediana de ${m.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
});

/**
 * O Tick com coladas: as 1.024 peças em pares encostados (a de número ímpar 50 cm abaixo da par, parada). As pares
 * andam 45 cm de lado, rente às coladas, sem invadi-las: o Tick confere o ponto inteiro de cada instante contra
 * elas, o caminho inteiro, o pior caso da colada.
 */
function tickColado() {
  const mapa = mapaDoPiorCaso();
  const novo = JSON.parse(motor.novo_combate(mapa, "pgr"));
  let instantaneo: Uint8Array = deBase64(novo.instantaneo);
  let seq = 0;
  let hash = novo.hash as string;
  const aplica = (texto: string) => {
    const r = resposta(motor.intencao(instantaneo, mapa, "mestre", texto));
    instantaneo = deBase64(r.instantaneo);
    seq += r.eventos.length;
    hash = r.hash;
  };
  const onde = (i: number): [number, number] => {
    const k = i >> 1;
    const col = Math.floor((k % 256) / 16);
    const x = i < 512 ? 100 + col * 100 : 3100 + col * 100;
    return [x, 50 + (k % 16) * 100 * 2 + (i % 2) * 50];
  };
  for (let i = 0; i < 1024; i++) aplica(por(i, onde(i)));
  aplica(JSON.stringify({
    v: 1,
    tipo: "iniciativa",
    rolagens: Array.from({ length: 1024 }, (_, i) => ({ peca: i, iniciativa: 10, d6: 0 })),
  }));
  for (let i = 0; i < 1024; i += 2) {
    const [x, y] = onde(i);
    aplica(JSON.stringify({ v: 1, tipo: "ordem", peca: i, ordem: { tipo: "ir", destino: [x + 45, y], passo: 150, salto: false } }));
  }
  const v = JSON.parse(motor.vista(instantaneo, mapa, "jogadores", "", CHAVE));
  const estado = { instantaneo: paraBase64(instantaneo), seq, hash };
  return { mapa, estado, vista: JSON.stringify(v.vista) };
}

Deno.test("o fechamento do Tick com 1.024 peças e as coladas cabe no teto de 600 ms", async () => {
  const c = tickColado();
  const p = { ...pior(), mapa: c.mapa };
  const r = await medir("fechar o Tick com coladas", p, c.estado, c.vista, JSON.stringify({ v: 1, tipo: "fechar_tick" }), 3);
  const eventos = (r.ultima.corpo as { eventos?: Evento[] }).eventos;
  assert(eventos !== undefined && eventos.some((e) => e.tipo === "tick"), "o Tick fechou");
  console.log(`o Tick com coladas: ${JSON.stringify(eventos).slice(0, 160)}`);
  assert(r.mediana <= TETO_MS, `a mediana de ${r.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
});

Deno.test("o custo de CPU da intenção no pior caso cabe no teto de 600 ms (2 s da Edge, com folga de 3)", async () => {
  const p = pior();
  assertEquals(PADRAO.tetoInstantaneo > 0, true);

  // 1. Uma intenção do Mestre numa peça do grupo: a vista muda (um `mudou`), o lote sai.
  const grupo = await medir("intenção que muda a vista", p, p.base, p.vista,
    JSON.stringify({ v: 1, tipo: "virar", peca: 1, direcao: [0, 1] }));
  assert(grupo.gravado.at(-1)!.lote !== null, "a peça do grupo virou: há lote");
  assert(grupo.mediana <= TETO_MS, `a mediana de ${grupo.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);

  // 2. Uma intenção do Mestre longe da vista (peça atrás do muro): lote nulo, mas o `filtrar` roda inteiro.
  const longe = await medir("intenção longe da vista (lote nulo)", p, p.base, p.vista,
    JSON.stringify({ v: 1, tipo: "virar", peca: 600, direcao: [0, 1] }));
  assertEquals(longe.gravado.at(-1)!.lote, null);
  assert(longe.mediana <= TETO_MS, `a mediana de ${longe.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);

  // 3. O desfazer: refaz a partir do base e manda a vista inteira.
  const desfazer = await medir("desfazer (vista inteira)", p, p.depois, p.vistaDepois,
    JSON.stringify({ v: 1, tipo: "desfazer", evento: p.depois.seq }));
  assert(desfazer.gravado.at(-1)!.lote !== null, "o desfazer que muda a vista manda a vista inteira");
  assertEquals(JSON.parse(desfazer.gravado.at(-1)!.lote!).tipo, "vista");
  assert(desfazer.mediana <= TETO_MS, `a mediana de ${desfazer.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
});
