// A medida da conferência do alvo que sai da vista no pior caso, pelo WebAssembly do servidor (ADR 0018, item 11).
//
//   VALIDA_PIOR=<pasta> cargo test --release -p centelha-grid --test board_view the_lost_target_worst_case -- --ignored --nocapture
//   cargo xtask mesa
//   node tools/mesa/conversao-pior.mjs <pasta> [pkg]
//
// O teste grava na pasta o mapa (`mapa.json`), com a parede toda como uma porta aberta, o instantâneo
// (`instantaneo.bin`), com as 512 peças do grupo no relógio, cada uma seguindo uma das 512 do Mestre, e as duas
// intenções do Mestre: pôr uma peça dele noutro lugar (`intencao.json`, confere os alvos sem perder nenhum) e fechar
// a porta (`intencao-perde.json`, os 512 alvos saem da vista). Este script chama a `intencao` do WebAssembly
// (padrão `target/mesa/pkg`) cinco vezes para cada uma e mostra o tempo de cada chamada. Não tem teto: o número
// vai para o relatório.
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import process from 'node:process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = resolve(fileURLToPath(new URL('../..', import.meta.url)));

const dir = process.argv[2];
if (!dir) {
  console.error('uso: conversao-pior.mjs <pasta do VALIDA_PIOR> [pkg]');
  process.exit(1);
}
const pkg = resolve(process.argv[3] ?? join(ROOT, 'target/mesa/pkg'));
const mesa = await import(pathToFileURL(join(pkg, 'centelha_mesa.js')).href);
mesa.initSync({ module: readFileSync(join(pkg, 'centelha_mesa_bg.wasm')) });

const map = readFileSync(join(dir, 'mapa.json'), 'utf8');
const snapshot = new Uint8Array(readFileSync(join(dir, 'instantaneo.bin')));

// a intenção, o número de eventos que ela dá e o nome na saída
const cases = [
  ['intencao.json', 1, 'nenhum alvo sai da vista'],
  ['intencao-perde.json', 513, 'a porta fecha e os 512 alvos saem da vista'],
];
for (const [file, count, name] of cases) {
  const intent = readFileSync(join(dir, file), 'utf8');
  const times = [];
  let reply = '';
  for (let i = 0; i < 5; i += 1) {
    const start = performance.now();
    reply = mesa.intencao(snapshot, map, 'mestre', intent);
    times.push(performance.now() - start);
  }
  const events = JSON.parse(reply).eventos;
  if (!Array.isArray(events) || events.length !== count) {
    console.error(`FALHA ${file} devia dar ${count} evento(s): ${reply.slice(0, 200)}`);
    process.exit(1);
  }
  console.log(`${name}, no WebAssembly: ${times.map((t) => t.toFixed(0)).join(' ')} ms`);
}
