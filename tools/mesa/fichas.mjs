// As peças tiradas das fichas e das criaturas, pelo WebAssembly do servidor: cada resposta, byte a byte, contra a do
// nativo (`crates/centelha-fichas-wasm/tests/fixtures/pecas.json`), e toda criatura do bestiário responde sem erro.
//
//   node tools/mesa/fichas.mjs [pkg]
//   deno run --allow-read tools/mesa/fichas.mjs [pkg]
//
// Carrega a cola de `cargo xtask fichas` (padrão `target/fichas/pkg`). Mostra também o tempo da primeira conta e das
// seguintes e a memória do módulo.
import { readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import process from 'node:process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = resolve(fileURLToPath(new URL('../..', import.meta.url)));
const pkg = resolve(process.argv[2] ?? join(ROOT, 'target/fichas/pkg'));
const json = (...p) => JSON.parse(readFileSync(join(ROOT, ...p), 'utf8'));

const cola = await import(pathToFileURL(join(pkg, 'centelha_fichas.js')).href);
const modulo = readFileSync(join(pkg, 'centelha_fichas_bg.wasm'));
const fixture = json('crates/centelha-fichas-wasm/tests/fixtures/pecas.json');
const fichas = new Map(json('tests/parity/sheets.json').sheets.map((s) => [s.id, JSON.stringify(s.ficha)]));

const falhas = [];
let conferidas = 0;
function confere(nome, veio, esperado) {
  conferidas += 1;
  if (veio !== esperado) falhas.push(`${nome}\n  esperado: ${esperado}\n  veio:     ${veio}`);
}

const inicio = performance.now();
const { memory } = cola.initSync({ module: modulo });
const pronto = performance.now();
const tempos = [];
for (const [id, esperado] of Object.entries(fixture.fichas)) {
  const antes = performance.now();
  const veio = cola.numeros_da_ficha(fichas.get(id));
  tempos.push(performance.now() - antes);
  confere(`ficha ${id}`, veio, esperado);
}
for (const [id, esperado] of Object.entries(fixture.criaturas)) {
  confere(`criatura ${id}`, cola.numeros_da_criatura(id), esperado);
}
const ids = readdirSync(join(ROOT, 'content/data/bestiario')).filter((n) => n.endsWith('.json')).map((n) => n.slice(0, -5));
for (const id of ids) {
  const peca = JSON.parse(cola.numeros_da_criatura(id));
  if (peca.erro) falhas.push(`criatura ${id}: ${peca.erro}`);
}
confere('criatura que não existe', JSON.parse(cola.numeros_da_criatura('nada')).erro, 'criatura_desconhecida');

const [primeira, ...outras] = tempos;
outras.sort((a, b) => a - b);
const ms = (v) => `${v.toFixed(1)} ms`;
console.log(
  `módulo ${ms(pronto - inicio)}, primeira ficha ${ms(primeira)}, mediana das outras ${ms(outras[outras.length >> 1])}, `
    + `memória ${(memory.buffer.byteLength / 1048576).toFixed(1)} MB`,
);
if (falhas.length || !ids.length || conferidas < 50) {
  console.error(`FALHA: ${falhas.length} de ${conferidas}\n${falhas.slice(0, 5).join('\n')}`);
  process.exit(1);
}
console.log(`${conferidas} respostas iguais às do nativo, e ${ids.length} criaturas sem erro`);
