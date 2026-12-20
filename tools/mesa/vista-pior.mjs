// A medida da vista no pior caso, pelo WebAssembly do servidor (ADR 0018, seção Medida).
//
//   VISTA_PIOR=<pasta> cargo test --release -p centelha-grid --test board_view the_view_worst_case -- --ignored --nocapture
//   cargo xtask mesa
//   node tools/mesa/vista-pior.mjs <pasta> [pkg]
//   deno run --allow-read tools/mesa/vista-pior.mjs <pasta> [pkg]
//
// O teste grava na pasta o mapa (`mapa.json`), o instantâneo (`instantaneo.bin`) e a vista que o motor nativo
// projeta (`vista.json`): 512 peças do grupo contra 512 do Mestre, sem nenhum par à vista, e 200 portas longe da
// vista. Este script chama a `vista` do WebAssembly (padrão `target/mesa/pkg`) cinco vezes, confere que a vista
// é a do nativo, byte a byte, e mostra o tempo de cada chamada. Não tem teto: o número vai para o relatório.
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import process from 'node:process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = resolve(fileURLToPath(new URL('../..', import.meta.url)));

const dir = process.argv[2];
if (!dir) {
  console.error('uso: vista-pior.mjs <pasta do VISTA_PIOR> [pkg]');
  process.exit(1);
}
const pkg = resolve(process.argv[3] ?? join(ROOT, 'target/mesa/pkg'));
const mesa = await import(pathToFileURL(join(pkg, 'centelha_mesa.js')).href);
mesa.initSync({ module: readFileSync(join(pkg, 'centelha_mesa_bg.wasm')) });

const map = readFileSync(join(dir, 'mapa.json'), 'utf8');
const snapshot = new Uint8Array(readFileSync(join(dir, 'instantaneo.bin')));
const want = readFileSync(join(dir, 'vista.json'), 'utf8');

const times = [];
let reply = '';
for (let i = 0; i < 5; i += 1) {
  const start = performance.now();
  reply = mesa.vista(snapshot, map, 'jogadores', '');
  times.push(performance.now() - start);
}
const got = JSON.stringify(JSON.parse(reply).vista);
if (got !== want) {
  console.error('FALHA a vista do WebAssembly difere da do nativo');
  process.exit(1);
}
console.log(`vista do pior caso no WebAssembly, igual à do nativo: ${times.map((t) => t.toFixed(0)).join(' ')} ms`);
