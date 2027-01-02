// As fixtures da mesa pelo WebAssembly do servidor: cada resposta, byte a byte.
//
//   node tools/mesa/fixtures.mjs [pkg]
//   deno run --allow-read tools/mesa/fixtures.mjs [pkg]
//
// Carrega a cola de `cargo xtask mesa` (padrão `target/mesa/pkg`) com `initSync`
// e passa pelas chamadas cada fixture com resposta de
// `crates/centelha-grid/tests/fixtures/mesa/`, como o `LEIA-ME.md` de lá
// descreve: o cenário em ordem (o instantâneo de entrada, o `base_passo` e o
// histórico), as recusas, as aceitas, as vistas, os lotes, o número, a intenção, o mapa dos jogadores e o chão visto. Cada resposta tem de ser o texto exato da
// fixture; e o `JSON.stringify` da `resposta` lida também, que é o que o
// LEIA-ME promete ao servidor. Para na primeira diferença, com o arquivo e o
// byte.
//
// O mesmo arquivo roda no Node e no Deno: só usa os módulos `node:`, que os
// dois têm. A única diferença entre os dois está em `runtime()`, que diz em
// qual rodou.
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import process from 'node:process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = resolve(fileURLToPath(new URL('../..', import.meta.url)));
const FIXTURES = join(ROOT, 'crates/centelha-grid/tests/fixtures/mesa');

function runtime() {
  return typeof globalThis.Deno === 'undefined'
    ? `node ${process.version}`
    : `deno ${globalThis.Deno.version.deno}`;
}

function fail(msg) {
  console.error(`FALHA ${msg}`);
  process.exit(1);
}

const read = (dir, name) => readFileSync(join(FIXTURES, dir, name), 'utf8');
const list = (dir) => readdirSync(join(FIXTURES, dir)).filter((n) => n.endsWith('.json')).sort();

/** O texto da `resposta` como está no arquivo: é sempre o último campo. */
function rawReply(file, text) {
  const key = '"resposta":';
  const at = text.lastIndexOf(key);
  if (at < 0 || !text.endsWith('}')) fail(`${file}: sem "resposta" no fim`);
  return text.slice(at + key.length, -1);
}

function same(file, got, want) {
  if (got === want) return;
  let i = 0;
  while (i < got.length && got[i] === want[i]) i += 1;
  fail(
    `${file}: a resposta difere no caractere ${i}\n` +
      `  esperado: ${want.slice(Math.max(0, i - 40), i + 80)}\n` +
      `  veio:     ${got.slice(Math.max(0, i - 40), i + 80)}`,
  );
}

function bytes(b64) {
  return Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
}

const pkg = resolve(process.argv[2] ?? join(ROOT, 'target/mesa/pkg'));
const mesa = await import(pathToFileURL(join(pkg, 'centelha_mesa.js')).href);
mesa.initSync({ module: readFileSync(join(pkg, 'centelha_mesa_bg.wasm')) });

const map = read('', 'mapa.json');
let checked = 0;

/** Confere a resposta da chamada contra a fixture e devolve a resposta lida. */
function check(file, text, got) {
  const raw = rawReply(file, text);
  const parsed = JSON.parse(text).resposta;
  same(file, got, raw);
  same(`${file} (JSON.stringify)`, JSON.stringify(parsed), raw);
  checked += 1;
  return parsed;
}

/** Uma partida das fixtures, em ordem: o estado e os eventos de cada passo. */
function play(dir) {
  const snapshots = [];
  const events = [];
  const log = (from, to) =>
    `[${events.slice(from + 1, to + 1).flat().map((e) => JSON.stringify(e)).join(',')}]`;
  const steps = list(dir);
  if (steps.length === 0) fail(`nenhum passo em ${dir}/`);
  // o novo combate diz o mapa, quando não é o `mapa.json`
  const map = read('', JSON.parse(read(dir, steps[0])).mapa ?? 'mapa.json');
  for (const [n, name] of steps.entries()) {
    if (!name.startsWith(String(n).padStart(2, '0'))) fail(`${dir}/${name}: fora da ordem`);
    const file = `${dir}/${name}`;
    const text = read(dir, name);
    const step = JSON.parse(text);
    const now = snapshots[n - 1];
    let got;
    switch (step.chamada) {
      case 'novo_combate':
        got = mesa.novo_combate(map, step.sistema);
        break;
      case 'intencao':
        got = mesa.intencao(now, map, step.papel, JSON.stringify(step.intencao));
        break;
      case 'desfazer':
        got = mesa.desfazer(
          snapshots[step.base_passo],
          map,
          step.papel,
          log(step.base_passo, n - 1),
          JSON.stringify(step.intencao),
        );
        break;
      case 'refazer':
        got = mesa.refazer(snapshots[step.base_passo], map, log(step.base_passo, n - 1));
        break;
      case 'aplicar':
        got = mesa.aplicar(snapshots[step.instantaneo_passo], map, JSON.stringify(step.evento));
        break;
      case 'vista':
        got = mesa.vista(now, map, step.audiencia, step.vista_anterior === null ? '' : JSON.stringify(step.vista_anterior), step.chave);
        break;
      default:
        fail(`${file}: chamada desconhecida ${step.chamada}`);
    }
    const reply = check(file, text, got);
    snapshots.push(reply.instantaneo === undefined ? now : bytes(reply.instantaneo));
    events.push(reply.eventos ?? []);
  }
  return { snapshots, events, log };
}

const { snapshots, events, log } = play('cenario');
// a partida curta em que completar revela a secreta
play('cenario-completar');
// a do desfazer e do refazer de uma peça só, com uma recusa no meio
play('cenario-uma-peca');
// a de quem passa pela janela aberta
play('cenario-janela');
// as duas que só diferem numa porta que o grupo não vê
play('cenario-porta-fechada');
play('cenario-porta-aberta');
// a da porta que o Mestre tranca, fere, quebra e conserta
play('cenario-porta-ajustada');
play('cenario-porta-golpeada');
// as dos objetos, no mapa da versão 6
play('cenario-objetos');
play('cenario-objetos-golpe');
// a de quem cai e se levanta
play('cenario-caido');
// a de quem se fere e se cura
play('cenario-vida');
// a de quem persegue por um beco, no mapa dela
play('cenario-perseguicao');

// As recusas.
for (const name of list('recusas')) {
  const file = `recusas/${name}`;
  const text = read('recusas', name);
  const r = JSON.parse(text);
  let got;
  if (r.chamada === 'intencao') {
    got = mesa.intencao(snapshots[4], map, r.papel, r.intencao_texto + ' '.repeat(r.espacos_no_fim));
  } else if (r.chamada === 'vista') {
    got = mesa.vista(
      snapshots[r.instantaneo_passo],
      map,
      r.audiencia,
      r.vista_anterior_texto,
      r.chave,
    );
  } else if (r.chamada === 'filtrar') {
    got = mesa.filtrar(
      r.vista_anterior_texto,
      snapshots[r.instantaneo_passo],
      map,
      r.audiencia,
      r.eventos_texto,
      r.chave,
    );
  } else if (r.chamada === 'aplicar_lote') {
    got = mesa.aplicar_lote(JSON.stringify(r.vista), r.lote_texto);
  } else if (r.chamada === 'mapa_jogadores') {
    const other = r.mapa_outro === null ? map : JSON.stringify(r.mapa_outro);
    got = mesa.mapa_jogadores(bytes(r.instantaneo_base64), other);
  } else if (r.chamada === 'desfazer') {
    got = mesa.desfazer(
      snapshots[r.base_passo],
      map,
      r.papel,
      log(r.base_passo, r.ate_passo),
      r.intencao_texto,
    );
  } else {
    fail(`${file}: chamada desconhecida ${r.chamada}`);
  }
  check(file, text, got);
}

// As aceitas: o texto dado e o canônico dão a mesma resposta.
for (const name of list('aceitas')) {
  const file = `aceitas/${name}`;
  const text = read('aceitas', name);
  const a = JSON.parse(text);
  const snap = snapshots[a.instantaneo_passo];
  let call;
  if (a.leitura === 'evento') {
    call = (t) => mesa.aplicar(snap, map, t);
  } else if (a.leitura === 'intencao') {
    call = (t) => mesa.intencao(snap, map, a.papel, t);
  } else {
    fail(`${file}: leitura desconhecida ${a.leitura}`);
  }
  check(file, text, call(a.texto));
  check(`${file} (canônico)`, text, call(a.canonico));
}

// As vistas dos jogadores, uma por passo do cenário, com a vista anterior.
for (const name of list('vistas')) {
  const file = `vistas/${name}`;
  const text = read('vistas', name);
  const v = JSON.parse(text);
  if (v.chamada !== 'vista') fail(`${file}: chamada desconhecida ${v.chamada}`);
  const before = v.vista_anterior === null ? '' : JSON.stringify(v.vista_anterior);
  check(file, text, mesa.vista(snapshots[v.instantaneo_passo], map, v.audiencia, before, v.chave));
}

// Os lotes dos jogadores, um por passo do cenário, encadeados pela vista guardada; e cada lote aplicado à vista
// anterior pelo `aplicar_lote` dá a vista nova, byte a byte.
for (const name of list('lotes')) {
  const file = `lotes/${name}`;
  const text = read('lotes', name);
  const l = JSON.parse(text);
  if (l.chamada !== 'filtrar') fail(`${file}: chamada desconhecida ${l.chamada}`);
  const before = l.vista_anterior === null ? '' : JSON.stringify(l.vista_anterior);
  const evs = `[${events[l.eventos_passo].map((e) => JSON.stringify(e)).join(',')}]`;
  const reply = check(
    file,
    text,
    mesa.filtrar(before, snapshots[l.instantaneo_passo], map, l.audiencia, evs, l.chave),
  );
  if (reply.lote === null) {
    same(`${file} (lote nulo)`, JSON.stringify(reply.vista), before);
  } else if (before !== '') {
    same(
      `${file} (aplicar_lote)`,
      mesa.aplicar_lote(before, JSON.stringify(reply.lote)),
      JSON.stringify({ vista: reply.vista, hash_visao: reply.hash_visao }),
    );
    checked += 1;
  }
}

// O número da peça por audiência: o vetor fixo da permutação, e a volta.
{
  const file = 'numero/vetor.json';
  const vector = JSON.parse(read('numero', 'vetor.json'));
  if (vector.length === 0) fail(`${file}: vazio`);
  for (const [i, x] of vector.entries()) {
    same(`${file} [${i}]`, mesa.numero(x.chave, x.audiencia, x.peca), JSON.stringify({ numero: x.numero }));
    checked += 1;
  }
}
for (const name of list('numero').filter((n) => n !== 'vetor.json')) {
  const file = `numero/${name}`;
  const text = read('numero', name);
  const n = JSON.parse(text);
  if (n.chamada !== 'peca_do_numero') fail(`${file}: chamada desconhecida ${n.chamada}`);
  check(file, text, mesa.peca_do_numero(n.chave, n.audiencia, n.numero));
}

// A intenção do jogador, nos números da audiência, no estado do passo de antes dela; ao jogador vai só o `jogador`.
for (const name of list('jogador')) {
  const file = `jogador/${name}`;
  const text = read('jogador', name);
  const j = JSON.parse(text);
  if (j.chamada !== 'intencao_jogador') fail(`${file}: chamada desconhecida ${j.chamada}`);
  const intent = j.intencao_texto ?? JSON.stringify(j.intencao);
  check(file, text, mesa.intencao_jogador(snapshots[j.instantaneo_passo], map, j.papel, intent, j.chave));
}

// A outra ação, que o Mestre declara quando aceita o que o jogador descreveu.
for (const name of list('outra')) {
  const file = `outra/${name}`;
  const text = read('outra', name);
  const o = JSON.parse(text);
  if (o.chamada !== 'intencao') fail(`${file}: chamada desconhecida ${o.chamada}`);
  check(file, text, mesa.intencao(snapshots[o.instantaneo_passo], map, o.papel, JSON.stringify(o.intencao)));
}

// O mapa dos jogadores no estado de um passo (ou depois da intenção do Mestre em `antes`); sem secreta revelada,
// é o `mapa-jogadores.json` da prévia, byte a byte.
const playersMap = read('', 'mapa-jogadores.json');
for (const name of list('mapa-jogadores')) {
  const file = `mapa-jogadores/${name}`;
  const text = read('mapa-jogadores', name);
  const p = JSON.parse(text);
  if (p.chamada !== 'mapa_jogadores') fail(`${file}: chamada desconhecida ${p.chamada}`);
  let snap = snapshots[p.instantaneo_passo];
  if (p.antes !== undefined) {
    const r = JSON.parse(mesa.intencao(snap, map, p.antes.papel, JSON.stringify(p.antes.intencao)));
    if (r.instantaneo === undefined) fail(`${file}: a intenção de antes foi recusada`);
    snap = bytes(r.instantaneo);
  }
  const reply = check(file, text, mesa.mapa_jogadores(snap, map));
  const revealed = events.slice(0, p.instantaneo_passo + 1).flat().some((e) => e.revelou === true);
  if (p.antes === undefined && !revealed) {
    same(`${file} (mapa-jogadores.json)`, JSON.stringify(reply.mapa), playersMap);
    checked += 1;
  }
}

// Quem persegue por um chão que o grupo não viu: o fechamento do Tick com a vista guardada.
{
  const pit = read('', 'mapa-fosso.json');
  for (const name of list('chao-perseguicao')) {
    const file = `chao-perseguicao/${name}`;
    const text = read('chao-perseguicao', name);
    const c = JSON.parse(text);
    if (c.chamada !== 'intencao_vista') fail(`${file}: chamada desconhecida ${c.chamada}`);
    const intent = JSON.stringify(c.intencao);
    check(file, text, mesa.intencao_vista(bytes(c.instantaneo_base64), pit, c.papel, intent, c.chave, c.vista_texto));
  }
}

// O chão visto: os lotes encadeados desde a palavra `chao`, no mapa dele, e o mapa dos jogadores sem o chão.
{
  const floorMap = read('', 'mapa-chao.json');
  let before = 'chao';
  for (const name of list('chao')) {
    const file = `chao/${name}`;
    const text = read('chao', name);
    const c = JSON.parse(text);
    const snap = bytes(c.instantaneo_base64);
    if (c.chamada === 'mapa_jogadores_sem_chao') {
      check(file, text, mesa.mapa_jogadores_sem_chao(snap, floorMap));
      continue;
    }
    if (c.chamada !== 'filtrar') fail(`${file}: chamada desconhecida ${c.chamada}`);
    const evs = JSON.stringify(c.eventos);
    const reply = check(file, text, mesa.filtrar(before, snap, floorMap, c.audiencia, evs, c.chave));
    const view = JSON.stringify(reply.vista);
    if (reply.lote !== null && before !== 'chao') {
      const applied = JSON.parse(mesa.aplicar_lote(before, JSON.stringify(reply.lote)));
      same(`${file} (aplicar_lote)`, JSON.stringify(applied.vista), view);
      checked += 1;
    }
    before = view;
  }
  // o pedido do jogador com a vista que o servidor guardou
  for (const name of list('chao-ordem')) {
    const file = `chao-ordem/${name}`;
    const text = read('chao-ordem', name);
    const o = JSON.parse(text);
    if (o.chamada !== 'intencao_jogador_vista') fail(`${file}: chamada desconhecida ${o.chamada}`);
    const call = [bytes(o.instantaneo_base64), floorMap, o.papel, JSON.stringify(o.intencao), o.chave];
    check(file, text, mesa.intencao_jogador_vista(...call, o.vista_texto));
    if (o.vista_texto === '') {
      same(`${file} (intencao_jogador)`, mesa.intencao_jogador(...call), JSON.stringify(o.resposta));
      checked += 1;
    }
  }
}
console.log(`${checked} respostas iguais às fixtures da mesa (${runtime()}, ${pkg})`);