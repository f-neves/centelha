// Confere o `neutralize` de `tools/site/bestiary-top.mjs` (a troca do nome de
// papel na referência do bestiário) contra a lista de casos que o
// `xtask/src/notes.rs` também roda (`cargo test -p xtask`, teste
// `shared_cases`): os dois lados dão o mesmo resultado.
//   node tools/ci/neutralize.mjs [lista]
// Onde o Rust aborta a cópia, a ferramenta em JavaScript não tem como parar
// (ela lê o site atual inteiro), mas precisa ao menos deixar o texto como está.
import { readFileSync } from 'node:fs';
import { ROLE_NAMES, neutralize } from '../site/bestiary-top.mjs';

const file = process.argv[2] || new URL('../parity/neutralize-cases.txt', import.meta.url);
const names = [];
const base = [];
const problems = [];
let cases = 0;
readFileSync(file, 'utf8').split(/\r?\n/).forEach((raw, i) => {
  const line = raw.trim();
  if (!line || line.startsWith('#')) return;
  const parts = line.split('|').map((s) => s.trim());
  const place = `linha ${i + 1}: ${parts[1]}`;
  if (parts.length !== 3) return problems.push(`linha ${i + 1}: esperava 3 partes`);
  if (parts[0] === 'nome') {
    // {A} é o nome; {a} e {AA}, calculados, são ele em caixa baixa e alta.
    const [k, v] = [parts[1], parts[2].replaceAll('+', '')];
    base.push(v);
    return names.push([`{${k}}`, v], [`{${k.toLowerCase()}}`, v.toLowerCase()], [`{${k}${k}}`, v.toUpperCase()]);
  }
  const fill = (s) => names.reduce((acc, [k, v]) => acc.replaceAll(k, v), s);
  // As mensagens de falha mostram os marcadores no lugar dos nomes.
  const mask = (s) => names.reduce((acc, [k, v]) => acc.replaceAll(v, k), s);
  const text = fill(parts[1]);
  const got = neutralize(text);
  if (parts[0] === 'troca') {
    if (got !== fill(parts[2])) problems.push(`${place}: deu "${mask(got)}", esperava "${parts[2]}"`);
  } else if (parts[0] === 'igual' || parts[0] === 'aborta') {
    if (got !== text) problems.push(`${place}: trocou ("${mask(got)}")${parts[0] === 'aborta' ? '; o Rust aborta, o JS precisa deixar como está' : ''}`);
  } else {
    problems.push(`${place}: tipo desconhecido "${parts[0]}"`);
  }
  cases++;
});
if (JSON.stringify(base) !== JSON.stringify(ROLE_NAMES)) problems.push('os nomes da lista e os do bestiary-top.mjs diferem');
if (cases < 30) problems.push(`só ${cases} casos`);
if (problems.length) {
  for (const p of problems) console.error(`FALHA ${p}`);
  process.exit(1);
}
console.log(`neutralize: ${cases} casos, o mesmo resultado do notes.rs`);
