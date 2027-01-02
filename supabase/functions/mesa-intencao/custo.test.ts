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
    danoDaFicha: () => Promise.reject(new Error("não")),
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

/**
 * Gente perseguindo num mapa de becos, todos com a reta barrada: `quantas` peças no mapa, `atras` delas atrás de outra do outro lado
 * dos muros, a mesma para cada dez ou uma para cada.
 */
function tickDaPerseguicao(quantas: number, atras: number, juntas: boolean) {
  return tickNosBecos(quantas, atras, (i) => {
    const alvo = juntas ? quantas - 1 - Math.floor(i / 10) : (i + 17) % quantas;
    return { tipo: "encontro", alvo, passo: 250, salto: false };
  });
}

/**
 * O mapa de becos com `quantas` peças, e a ordem de cada uma das `mandadas` primeiras, pelo número e pelo lugar dela. Com `presas`, um
 * muro separa os 20 primeiros becos dos outros, e cada peça é de um tamanho.
 */
function tickNosBecos(quantas: number, mandadas: number, ordem: (i: number, onde: [number, number]) => unknown, presas = false) {
  const becos: string[] = presas ? [`{"de":[4020,0],"ate":[4020,3200],"espessura":10,"tapa":true}`] : [];
  for (let x = 0; x < 10; x++) {
    for (let y = 0; y < 4; y++) {
      const [a, b] = [200 + x * 780, 100 + y * 780];
      for (const [de, ate] of [[[a, b], [a + 500, b]], [[a + 500, b], [a + 500, b + 600]], [[a, b + 600], [a + 500, b + 600]]]) {
        becos.push(`{"de":[${de}],"ate":[${ate}],"espessura":10,"tapa":true}`);
      }
    }
  }
  const mapa = `{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":8000,"altura":3200,` +
    `"regioes":[{"tipo":"piso","pontos":[[0,0],[8000,0],[8000,3200],[0,3200]]}],"muros":[${becos.join(",")}],"beiras":[]}`;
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
  // 26 por beco, dentro dele
  const onde = (i: number): [number, number] => {
    const beco = i % 40;
    const k = Math.floor(i / 40);
    return [200 + Math.floor(beco / 4) * 780 + 70 + (k % 6) * 70, 100 + (beco % 4) * 780 + 80 + Math.floor(k / 6) * 90];
  };
  for (let i = 0; i < quantas; i++) {
    const corpo = JSON.parse(por(i, onde(i)));
    corpo.corpo.dono = i % 10 === 0 ? i % 4 : "mestre";
    corpo.corpo.lado = i % 10 === 0 ? 0 : 1;
    if (presas) Object.assign(corpo.corpo, { raio: 10 + i % 16, altura: 60 + Math.floor(i / 16) });
    aplica(JSON.stringify(corpo));
  }
  const rolagens = Array.from({ length: quantas }, (_, i) => ({ peca: i, iniciativa: 10, d6: 0 }));
  aplica(JSON.stringify({ v: 1, tipo: "iniciativa", rolagens }));
  for (let i = 0; i < mandadas; i++) {
    aplica(JSON.stringify({ v: 1, tipo: "ordem", peca: i, ordem: ordem(i, onde(i)) }));
  }
  const v = JSON.parse(motor.vista(instantaneo, mapa, "jogadores", "chao", CHAVE));
  return { mapa, estado: { instantaneo: paraBase64(instantaneo), seq, hash }, vista: JSON.stringify(v.vista) };
}

for (const [quantas, atras, juntas] of [[220, 200, true], [220, 200, false], [1024, 200, true], [1024, 1024, false]] as const) {
  const nome = `${quantas} peças, ${atras} perseguindo, ${juntas ? "dez por alvo" : "um alvo cada"}`;
  Deno.test(`o fechamento do Tick de quem contorna cabe no teto de 600 ms: ${nome}`, async () => {
    const c = tickDaPerseguicao(quantas, atras, juntas);
    const p = { ...pior(), mapa: c.mapa };
    const r = await medir(`a perseguição, ${nome}`, p, c.estado, c.vista, JSON.stringify({ v: 1, tipo: "fechar_tick" }), 3);
    const eventos = (r.ultima.corpo as { eventos?: Evento[] }).eventos;
    assert(eventos !== undefined && eventos.some((e) => e.tipo === "tick"), "o Tick fechou");
    assert(r.mediana <= TETO_MS, `a mediana de ${r.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
  });
}

Deno.test("o fechamento do Tick de 1.024 perseguidoras sem passagem, cada uma de um tamanho, cabe no teto de 600 ms", async () => {
  const c = tickNosBecos(1024, 1024, (i) => ({ tipo: "encontro", alvo: (i + 20) % 1024, passo: 250, salto: false }), true);
  const p = { ...pior(), mapa: c.mapa };
  const r = await medir("as 1.024 sem passagem", p, c.estado, c.vista, JSON.stringify({ v: 1, tipo: "fechar_tick" }), 3);
  const eventos = (r.ultima.corpo as { eventos?: Evento[] }).eventos;
  assert(eventos !== undefined && eventos.some((e) => e.tipo === "tick"), "o Tick fechou");
  assert(r.mediana <= TETO_MS, `a mediana de ${r.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
});

Deno.test("o fechamento do Tick de 400 peças em zigue-zague, com 250 pontos cada, cabe no teto de 600 ms", async () => {
  const c = tickNosBecos(400, 400, (_, [x, y]) => {
    const pontos = Array.from({ length: 250 }, (_, j) => [x + 3 * (j % 2), y + Math.floor(j / 8)]);
    return { tipo: "caminho", pontos, passo: 250, salto: false };
  });
  const p = { ...pior(), mapa: c.mapa };
  const r = await medir("o zigue-zague de 400 peças", p, c.estado, c.vista, JSON.stringify({ v: 1, tipo: "fechar_tick" }), 3);
  const eventos = (r.ultima.corpo as { eventos?: Evento[] }).eventos;
  assert(eventos !== undefined && eventos.some((e) => e.tipo === "tick"), "o Tick fechou");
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

/**
 * O chão visto na vista: o que ele soma ao `filtrar`. O limite de cada passada (`FLOOR_WORK`, no motor) sai desta medida:
 * no pior caso real, menos de 100 ms a mais.
 */
function mapaDeSalas(): string {
  const muros: string[] = [];
  const muro = (a: number, b: number, c: number, d: number, topo = "") =>
    muros.push(`{"de":[${a},${b}],"ate":[${c},${d}],"espessura":10,"tapa":true${topo}}`);
  for (let i = 1; i < 8; i++) {
    for (let j = 0; j < 8; j++) {
      const [k, o] = [i * 500, j * 500];
      muro(k, o, k, o + 190);
      muro(k, o + 310, k, o + 500);
      muro(o, k, o + 190, k);
      muro(o + 310, k, o + 500, k);
    }
  }
  // muretas de 40 cm fora da sala em que o grupo começa
  let r = 7;
  const sorteia = (n: number) => (r = (r * 1103515245 + 12345) % 2147483648, (r >> 8) % n);
  while (muros.length < 500) {
    const [x, y, deitada] = [sorteia(3900), sorteia(3900), sorteia(2) === 1];
    if (x >= 500 || y >= 500) muro(x, y, deitada ? x + 40 : x, deitada ? y : y + 40, ',"topo":120');
  }
  const pisos: string[] = [];
  for (let i = 0; i < 8; i++) {
    for (let j = 0; j < 8; j++) {
      if ((i * 5 + j * 3) % 3 !== 0) continue;
      const [x, y, z] = [i * 500, j * 500, [50, -250, 100, 250][(i + j) % 4]];
      pisos.push(`{"tipo":"piso","altura":${z},"pontos":[[${x},${y}],[${x + 500},${y}],[${x + 500},${y + 500}],[${x},${y + 500}]]}`);
    }
  }
  return `{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":4000,"altura":4000,"regioes":[${pisos}],"muros":[${muros}],"beiras":[]}`;
}

Deno.test("o chão visto soma menos de 100 ms à vista de um grupo de 12 que anda sem parar", () => {
  const mapa = mapaDeSalas();
  let instantaneo: Uint8Array = deBase64(JSON.parse(motor.novo_combate(mapa, "pgr")).instantaneo);
  const lugares = Array.from({ length: 12 }, (_, i): [number, number] => [190 + (i % 3) * 60, 160 + Math.floor(i / 3) * 60]);
  lugares.forEach((pos, i) => {
    instantaneo = deBase64(resposta(motor.intencao(instantaneo, mapa, "mestre", por(i, pos))).instantaneo);
  });
  const vistas = ["", "chao"].map((v) => JSON.stringify(JSON.parse(motor.vista(instantaneo, mapa, "jogadores", v, CHAVE)).vista));
  const mais: number[] = [];
  let r = 5;
  for (let passo = 0; passo < 30; passo++) {
    const eventos: Evento[] = [];
    lugares.forEach((pos, i) => {
      r = (r * 1103515245 + 12345) % 2147483648;
      const [dx, dy] = [[250, 0], [-250, 0], [0, 250], [0, -250]][(r >> 8) % 4];
      const destino: [number, number] = [pos[0] + dx, pos[1] + dy];
      const t = JSON.parse(motor.intencao(instantaneo, mapa, "mestre", JSON.stringify({ v: 1, tipo: "reposicionar", peca: i, destino })));
      if (t.eventos === undefined) return;
      instantaneo = deBase64(t.instantaneo);
      eventos.push(...t.eventos);
      lugares[i] = destino;
    });
    const tempos = vistas.map((antes, k) => {
      const inicio = performance.now();
      const texto = motor.filtrar(antes, instantaneo, mapa, "jogadores", JSON.stringify(eventos), CHAVE);
      const ms = performance.now() - inicio;
      const nova = JSON.parse(texto);
      assert(nova.vista !== undefined, texto.slice(0, 200));
      assertEquals(nova.vista.chao !== undefined, k === 1);
      vistas[k] = JSON.stringify(nova.vista);
      return ms;
    });
    mais.push(tempos[1] - tempos[0]);
  }
  mais.sort((a, b) => a - b);
  // o maior pode ser um soluço da máquina do CI: a prova é o terceiro
  console.log(`custo do chão visto, 12 peças: a mais, mediana ${mais[15].toFixed(0)} ms, terceiro maior ${mais[27].toFixed(0)}, maior ${mais[29].toFixed(0)}; a vista tem ${vistas[1].length} bytes`);
  assert(mais[27] < 100, `${mais[27].toFixed(0)} ms a mais`);
});

/**
 * Um mapa de 100 m com 900 pisos de alturas diferentes. `forma`: aberto; cem salas, com um vão de 2 m em cada parede;
 * aberto com os pisos em rampa e em losango, que pedem uma conta mais cara do raio;
 * 900 pisos um dentro do outro, a 5 cm; ou um piso só em pente, com 400 lados
 * (os dois últimos ninguém desenha à mão).
 */
type Forma = "aberto" | "cem salas" | "rampas e losangos" | "encaixados" | "pente";
function mapaDePisos(forma: Forma): string {
  const L = 10000, s = L / 30;
  const regioes: unknown[] = [{ tipo: "piso", pontos: [[0, 0], [L, 0], [L, L], [0, L]] }];
  for (let y = 0; y < 30 && forma !== "pente" && forma !== "encaixados"; y++) {
    for (let x = 0; x < 30; x++) {
      const [a, b, c, d] = [x * s, y * s, (x + 1) * s, (y + 1) * s].map(Math.round);
      const [mx, my, z] = [(a + c) >> 1, (b + d) >> 1, 5 * ((x * 5 + y * 3) % 9)];
      const caixa = [[a, b], [c, b], [c, d], [a, d]];
      if (forma !== "rampas e losangos") regioes.push({ tipo: "piso", altura: z, pontos: caixa });
      else if ((x + y) % 2 === 0) regioes.push({ tipo: "piso", rampa: { de: [a, my, z], ate: [c, my, z + 20] }, pontos: caixa });
      else regioes.push({ tipo: "piso", altura: z, pontos: [[mx, b], [c, my], [mx, d], [a, my]] });
    }
  }
  for (let y = 0; y < 10; y++) {
    for (let x = 0; x < 10; x++) {
      const [a, b] = [x * 1000, y * 1000];
      regioes.push({ tipo: "terreno-dificil", pontos: [[a + 100, b + 100], [a + 850, b + 150], [a + 800, b + 250], [a + 150, b + 200]] });
    }
  }
  for (let k = 1; k < 900 && forma === "encaixados"; k++) {
    const [a, b] = [k * 5, L - k * 5];
    regioes.push({ tipo: "piso", altura: (k * 7) % 50, pontos: [[a, a], [b, a], [b, b], [a, b]] });
  }
  if (forma === "pente") {
    const pontos = [[0, 5200], [L, 5200]];
    for (let j = 199; j >= 0; j--) pontos.push([j * 50 + 25, j % 2 ? 9000 : 5400], [j * 50, j % 2 ? 9000 : 5400]);
    regioes.push({ tipo: "piso", altura: 50, pontos });
  }
  const muros: unknown[] = [];
  for (let k = 1; k < 10 && forma === "cem salas"; k++) {
    for (let q = 0; q < 10; q++) {
      for (const [de, ate] of [[0, 400], [600, 1000]]) {
        muros.push({ de: [k * 1000, q * 1000 + de], ate: [k * 1000, q * 1000 + ate], espessura: 10, tapa: true });
        muros.push({ de: [q * 1000 + de, k * 1000], ate: [q * 1000 + ate, k * 1000], espessura: 10, tapa: true });
      }
    }
  }
  return JSON.stringify({ version: 4, nome: "m", fonte: "Centelha", licenca: "x", largura: L, altura: L, regioes, beiras: [], muros });
}

/**
 * O teto de uma vista com o chão visto num mapa grande, em ms. O dos "encaixados" subiu de 400 para 800 em 28/12/2026 (PR 636):
 * é forma de estresse, e o mesmo motor deu 162 ms de mediana numa rodada do CI e 392 (459 no terceiro maior) numa máquina mais lenta.
 * Com 800, segue abaixo de 1 s de CPU por instância.
 */
const TETO_CHAO: [Forma, number][] = [["aberto", 400], ["cem salas", 400], ["rampas e losangos", 400], ["encaixados", 800], ["pente", 800]];

/**
 * O tempo de uma conta que nunca muda, para o log dizer se a máquina do CI estava lenta: o melhor de três, em ms. Não é prova: só
 * vai ao lado da medida.
 */
function referencia(): string {
  const melhor = (conta: () => number) =>
    Math.min(...[1, 2, 3].map(() => {
      const inicio = performance.now();
      const n = conta();
      const ms = performance.now() - inicio;
      assert(Number.isInteger(n));
      return ms;
    }));
  const numero = melhor(() => {
    let r = 1;
    for (let i = 0; i < 20_000_000; i++) r = (Math.imul(r, 1103515245) + 12345) | 0;
    return r;
  });
  return `referência ${numero.toFixed(1)} ms`;
}

for (const [forma, teto] of TETO_CHAO) {
  Deno.test(`o chão visto num mapa de 100 m cabe em ${teto} ms: ${forma}`, () => {
    const mapa = mapaDePisos(forma);
    const vazia: Uint8Array = deBase64(JSON.parse(motor.novo_combate(mapa, "pgr")).instantaneo);
    const pede = (de: Uint8Array, intencao: string) => deBase64(resposta(motor.intencao(de, mapa, "mestre", intencao)).instantaneo);
    const olha = (de: Uint8Array, antes: string): [string, number] => {
      const inicio = performance.now();
      const texto = motor.vista(de, mapa, "jogadores", antes, CHAVE);
      const ms = performance.now() - inicio;
      const { vista } = JSON.parse(texto);
      assert(vista?.chao !== undefined, texto.slice(0, 200));
      return [JSON.stringify(vista), ms];
    };
    // o primeiro olhar de uma peça só, que confere quase o mapa todo; o melhor de três, sem o soluço da máquina
    const uma = pede(vazia, por(0, [200, 470]));
    const primeiro = Math.min(...[1, 2, 3].map(() => olha(uma, "chao")[1]));
    // doze que atravessam o mapa
    const lugares = Array.from({ length: 12 }, (_, i): [number, number] =>
      i < 10 ? [200, 470 + 1000 * i] : [5200, 530 + 1000 * [2, 7][i - 10]]);
    let agora = vazia;
    lugares.forEach((pos, i) => agora = pede(agora, por(i, pos)));
    let [vista] = olha(agora, "chao");
    const tempos: number[] = [];
    for (let passo = 0; passo < 36; passo++) {
      lugares.forEach((de, i) => {
        const destino: [number, number] = [Math.min(de[0] + 250, 9800), de[1]];
        if (destino[0] === de[0]) return;
        agora = pede(agora, JSON.stringify({ v: 1, tipo: "reposicionar", peca: i, destino }));
        lugares[i] = destino;
      });
      const [nova, ms] = olha(agora, vista);
      vista = nova;
      tempos.push(ms);
    }
    tempos.sort((a, b) => a - b);
    console.log(`custo do chão visto, 100 m, ${forma}: primeiro olhar ${primeiro.toFixed(0)} ms; 12 peças, mediana ${tempos[18].toFixed(0)}, terceiro maior ${tempos[33].toFixed(0)}, maior ${tempos[35].toFixed(0)}; ${referencia()}`);
    assert(primeiro <= teto, `${primeiro.toFixed(0)} ms no primeiro olhar`);
    assert(tempos[33] <= teto, `${tempos[33].toFixed(0)} ms com 12 peças`);
  });
}

Deno.test("o fechamento do Tick com 1.024 peças e o chão visto cabe no teto de 600 ms", async () => {
  const p = pior();
  const t = tickPior(p);
  const vista = JSON.stringify(JSON.parse(motor.vista(deBase64(t.instantaneo), p.mapa, "jogadores", "chao", CHAVE)).vista);
  const r = await medir("fechar o Tick de 1.024 peças com o chão visto", p, t, vista, JSON.stringify({ v: 1, tipo: "fechar_tick" }), 3);
  assert(r.gravado.at(-1)!.vista!.includes('"chao":'), "o chão segue na vista");
  assert(r.mediana <= TETO_MS, `a mediana de ${r.mediana.toFixed(0)} ms passa de ${TETO_MS} ms`);
});

/** Um mapa de 20 m com `n` objetos de 45 cm em fileiras, e o corredor das peças livre entre elas. */
function mapaDeObjetos(n: number): string {
  const tipos = ["estante", "caixote", "mesa", "barril"];
  const objetos = Array.from({ length: n }, (_, i) => {
    const [x, y] = [40 + (i % 20) * 95, 60 + Math.floor(i / 20) * 190];
    return { tipo: tipos[i % 4], pontos: [[x, y], [x + 45, y], [x + 45, y + 45], [x, y + 45]], altura: 90 + 30 * (i % 4) };
  });
  const base = { nome: "m", fonte: "Centelha", licenca: "x", largura: 2000, altura: 2000, regioes: [], muros: [], beiras: [] };
  return JSON.stringify(n === 0 ? { version: 4, ...base } : { version: 6, ...base, objetos });
}

/** Metade das 1.024 peças caídas, cada uma embaixo de uma de pé, coladas umas nas outras: quase ninguém acha lugar. */
Deno.test("512 peças se levantando no mesmo Tick, apertadas, cabem no teto de 600 ms", () => {
  const mapa = mapaDeObjetos(0).replaceAll("2000", "10000");
  let agora: Uint8Array = deBase64(JSON.parse(motor.novo_combate(mapa, "pgr")).instantaneo);
  const pede = (i: unknown) => agora = deBase64(resposta(motor.intencao(agora, mapa, "mestre", JSON.stringify(i))).instantaneo);
  for (let i = 0; i < 1024; i++) {
    const { corpo, ...resto } = JSON.parse(por(i, [100 + (i % 32) * 50, 100 + Math.floor((i % 512) / 32) * 50]));
    pede({ ...resto, corpo: { ...corpo, de_pe: i >= 512, dono: i % 2 ? "mestre" : i % 4 } });
  }
  pede({ v: 1, tipo: "iniciativa", rolagens: Array.from({ length: 1024 }, (_, i) => ({ peca: i, iniciativa: 10, d6: 0 })) });
  const levantar = (peca: number) => ({ v: 2, tipo: "levantar", peca, como: "acao" });
  const recusa = () => JSON.parse(motor.intencao(agora, mapa, "mestre", JSON.stringify(levantar(0)))).recusa;
  for (let n = 0; n < 30 && recusa(); n++) pede({ v: 1, tipo: "fechar_tick" });
  for (let i = 0; i < 512; i++) pede(levantar(i));
  pede({ v: 1, tipo: "fechar_tick" });
  const vista = JSON.stringify(JSON.parse(motor.vista(agora, mapa, "jogadores", "", CHAVE)).vista);
  const tempos = Array.from({ length: 5 }, () => {
    const inicio = performance.now();
    const tick = resposta(motor.intencao(agora, mapa, "mestre", '{"v":1,"tipo":"fechar_tick"}'));
    motor.filtrar(vista, deBase64(tick.instantaneo), mapa, "jogadores", JSON.stringify(tick.eventos), CHAVE);
    const { levantaram, sem_lugar } = tick.eventos[0] as unknown as { levantaram: number[]; sem_lugar: number[] };
    assertEquals(levantaram.length + sem_lugar.length, 512);
    return performance.now() - inicio;
  }).sort((a, b) => a - b);
  console.log(`custo de 512 se levantando: mediana ${tempos[2].toFixed(0)} ms, maior ${tempos[4].toFixed(0)}; ${referencia()}`);
  assert(tempos[2] <= TETO_MS, `${tempos[2].toFixed(0)} ms passa de ${TETO_MS} ms`);
});

Deno.test("um mapa cheio, com 200 objetos e 20 peças andando: o Tick e a vista cabem em 400 ms", () => {
  const TETO_OBJETOS = 400;
  for (const n of [0, 200]) {
    const mapa = mapaDeObjetos(n);
    let agora: Uint8Array = deBase64(JSON.parse(motor.novo_combate(mapa, "pgr")).instantaneo);
    const pede = (i: unknown) => agora = deBase64(resposta(motor.intencao(agora, mapa, "mestre", JSON.stringify(i))).instantaneo);
    const lugar = (i: number): [number, number] => [60 + (i % 10) * 180, 170 + Math.floor(i / 10) * 950];
    for (let i = 0; i < 20; i++) {
      const { corpo, ...resto } = JSON.parse(por(i, lugar(i)));
      pede({ ...resto, corpo: { ...corpo, dono: i < 6 ? i : "mestre", lado: i < 6 ? 0 : 1 } });
    }
    // metade fora do lugar do mapa: o estado e o instantâneo levam o guardado
    for (let i = 0; i < n; i += 2) {
      const [x, y] = [62 + (i % 20) * 95, 82 + Math.floor(i / 20) * 190];
      pede({ v: 2, tipo: "ajustar_objeto", objeto: i, centro: [x + 5, y], giro: [1, 0], tombado: null, resta: null });
    }
    pede({ v: 1, tipo: "iniciativa", rolagens: Array.from({ length: 20 }, (_, i) => ({ peca: i, iniciativa: 10, d6: 3 })) });
    for (let i = 0; i < 20; i++) {
      const [x, y] = lugar(i);
      pede({ v: 1, tipo: "ordem", peca: i, ordem: { tipo: "ir", destino: [x + 80, y], passo: 80, salto: false } });
    }
    const vista = JSON.stringify(JSON.parse(motor.vista(agora, mapa, "jogadores", "", CHAVE)).vista);
    const tempos = Array.from({ length: 9 }, () => {
      const inicio = performance.now();
      const tick = resposta(motor.intencao(agora, mapa, "mestre", '{"v":1,"tipo":"fechar_tick"}'));
      const meio = performance.now();
      const texto = motor.filtrar(vista, deBase64(tick.instantaneo), mapa, "jogadores", JSON.stringify(tick.eventos), CHAVE);
      const fim = performance.now();
      assert(JSON.parse(texto).vista !== undefined, texto.slice(0, 200));
      return [meio - inicio, fim - meio, fim - inicio];
    });
    const mediana = (k: number) => tempos.map((t) => t[k]).sort((a, b) => a - b)[4];
    const vistos = JSON.parse(vista).objetos?.length ?? 0;
    console.log(`custo com ${n} objetos e 20 peças: Tick ${mediana(0).toFixed(1)} ms, filtrar ${mediana(1).toFixed(1)} ms; ${vistos} à vista, vista de ${vista.length} bytes, instantâneo de ${agora.length} bytes; ${referencia()}`);
    assertEquals(vistos > 0, n > 0);
    assert(mediana(2) <= TETO_OBJETOS, `${mediana(2).toFixed(0)} ms passa de ${TETO_OBJETOS} ms`);
  }
});

/** O pior desenho para a visão: 200 objetos de 9 m por 4 num mapa de 100 m, cada um tapado por vários. */
function mapaDeObjetosGrandes(): string {
  const objetos = Array.from({ length: 200 }, (_, i) => {
    const [x, y] = [100 + (i % 10) * 980, 100 + Math.floor(i / 10) * 490];
    return { tipo: "caixote", pontos: [[x, y], [x + 900, y], [x + 900, y + 400], [x, y + 400]], altura: 250 };
  });
  return JSON.stringify({ version: 6, nome: "m", fonte: "Centelha", licenca: "x", largura: 10000, altura: 10000, regioes: [], muros: [], beiras: [], objetos });
}

Deno.test("200 objetos de 9 m e muitos olhos de jogador: a vista cabe em 600 ms", () => {
  const mapa = mapaDeObjetosGrandes();
  for (const [olhos, memoria] of [[6, ""], [6, "chao"], [20, ""], [20, "chao"]] as const) {
    let agora: Uint8Array = deBase64(JSON.parse(motor.novo_combate(mapa, "pgr")).instantaneo);
    const pede = (i: unknown) => resposta(motor.intencao(agora, mapa, "mestre", JSON.stringify(i)));
    for (let i = 0; i < olhos; i++) {
      const { corpo, ...resto } = JSON.parse(por(i, [50 + (i % 10) * 980, 50 + ((i * 7) % 20) * 490]));
      agora = deBase64(pede({ ...resto, corpo: { ...corpo, dono: i, lado: 0 } }).instantaneo);
    }
    const vista = JSON.stringify(JSON.parse(motor.vista(agora, mapa, "jogadores", memoria, CHAVE)).vista);
    const passo = pede({ v: 1, tipo: "virar", peca: 0, direcao: [0, 1] });
    const tempos = Array.from({ length: 5 }, () => {
      const inicio = performance.now();
      const texto = motor.filtrar(vista, deBase64(passo.instantaneo), mapa, "jogadores", JSON.stringify(passo.eventos), CHAVE);
      const fim = performance.now() - inicio;
      assert(JSON.parse(texto).vista !== undefined, texto.slice(0, 200));
      return fim;
    }).sort((a, b) => a - b);
    console.log(`custo da vista com 200 objetos de 9 m e ${olhos} olhos${memoria ? ", com o chão" : ""}: mediana ${tempos[2].toFixed(0)} ms, maior ${tempos[4].toFixed(0)}; ${referencia()}`);
    assert(tempos[2] <= TETO_MS, `${tempos[2].toFixed(0)} ms passa de ${TETO_MS} ms`);
  }
});

/**
 * O que o jogador espera do motor ao andar: o pedido dele e a vista que sai, com o chão na vista. No pior desenho, com todo objeto
 * que coube girado e metade tombada, e na taverna.
 */
Deno.test("com muitos objetos e muitos olhos, andar e receber a vista cabem em 600 ms", () => {
  const taverna = Deno.readTextFileSync(new URL("../../../crates/centelha-grid/maps/taverna/mapa.json", import.meta.url));
  for (const [nome, mapa, olhos] of [["girados", mapaDeObjetosGrandes(), 12], ["girados", mapaDeObjetosGrandes(), 25], ["taverna", taverna, 25]] as const) {
    let agora: Uint8Array = deBase64(JSON.parse(motor.novo_combate(mapa, "pgr")).instantaneo);
    const tenta = (i: unknown): boolean => {
      const r = JSON.parse(motor.intencao(agora, mapa, "mestre", JSON.stringify(i)));
      if (r.eventos !== undefined) agora = deBase64(r.instantaneo);
      return r.eventos !== undefined;
    };
    const { objetos, largura, altura } = JSON.parse(mapa);
    let tombados = 0;
    for (let i = 0; nome === "girados" && i < objetos.length; i++) {
      const [a, , c] = objetos[i].pontos;
      const gira = { v: 2, tipo: "ajustar_objeto", objeto: i, centro: [(a[0] + c[0]) >> 1, (a[1] + c[1]) >> 1], giro: [3, 1], tombado: null, resta: null };
      // o da beira não cabe tombado, e fica só girado
      if (i % 2 === 1 && tenta({ ...gira, tombado: i % 4 === 1 ? [1, 3] : [-1, -3] })) tombados++;
      else tenta(gira);
    }
    const lugares: [number, number][] = [];
    for (let k = 1; lugares.length < olhos; k++) {
      assert(k < 5000, `só ${lugares.length} olhos couberam`);
      const pos: [number, number] = [30 + (k * 7919) % (largura - 60), 30 + (k * 6101) % (altura - 60)];
      const { corpo, ...resto } = JSON.parse(por(lugares.length, pos));
      if (tenta({ ...resto, corpo: { ...corpo, dono: lugares.length, lado: 0 } })) lugares.push(pos);
    }
    const vista = JSON.stringify(JSON.parse(motor.vista(agora, mapa, "jogadores", "chao", CHAVE)).vista);
    const peca = JSON.parse(motor.numero(CHAVE, "jogadores", 0)).numero;
    const [x, y] = lugares[0];
    const pede = (rota: number[][]) => JSON.parse(motor.intencao_jogador_vista(agora, mapa, "jogador:0", JSON.stringify({ v: 1, tipo: "mover", peca, rota, visto: [x, y] }), CHAVE, vista));
    const rota = [[30, 0], [-30, 0], [0, 30], [0, -30]].map(([dx, dy]) => [[x, y], [x + dx, y + dy]]).find((r) => pede(r).eventos !== undefined);
    assert(rota, "a peça anda para algum lado");
    const tempos = Array.from({ length: 5 }, () => {
      const inicio = performance.now();
      const andou = pede(rota);
      const texto = motor.filtrar(vista, deBase64(andou.instantaneo), mapa, "jogadores", JSON.stringify(andou.eventos), CHAVE);
      const fim = performance.now() - inicio;
      assert(JSON.parse(texto).vista !== undefined, texto.slice(0, 200));
      return fim;
    }).sort((a, b) => a - b);
    console.log(`custo de andar e receber a vista, ${nome}, ${objetos.length} objetos (${tombados} tombados) e ${olhos} olhos: mediana ${tempos[2].toFixed(0)} ms, maior ${tempos[4].toFixed(0)}; ${referencia()}`);
    assert(nome !== "girados" || tombados > 50, `${tombados} tombados`);
    assert(tempos[2] <= TETO_MS, `${tempos[2].toFixed(0)} ms passa de ${TETO_MS} ms`);
  }
});
