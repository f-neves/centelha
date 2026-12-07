// Confere o `neutralize` de `tools/site/bestiary-top.mjs` (a troca do nome de
// papel na referência do bestiário) contra a lista de casos que o
// `xtask/src/notes.rs` também roda (`cargo test -p xtask`, teste
// `shared_cases`): os dois lados dão o mesmo resultado.
//   node tools/ci/neutralize.mjs [lista]
// Onde o Rust aborta a cópia, o `neutralize` deixa o texto como está. Depois da
// lista, a troca nos cards (`neutralizeCards`, campo a campo), que é o que gera
// a referência: ali a sobra vira erro, sem o nome na mensagem.
import { readFileSync } from 'node:fs';
import { ROLE_NAMES, hasName, neutralize, neutralizeCards } from '../site/bestiary-top.mjs';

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

// A troca nos cards. Os nomes saem do bestiary-top.mjs, nunca por extenso.
const [A, B] = ROLE_NAMES;
// 1. Quebra de linha antes do artigo: troca (no JSON do todo, o `\n` colava o
// "n" ao artigo e o arquivo inteiro voltava com o nome).
try {
  const [c] = neutralizeCards([{ id: 'x', descricao: `Altura estimada.\nDo ${A}: 2 m.\npela ${B}-2` }]);
  if (c.descricao !== 'Altura estimada.\nDa revisão: 2 m.\npela revisão') problems.push(`cards, quebra de linha: deu ${JSON.stringify(c.descricao.replaceAll(A, '{A}').replaceAll(B, '{B}'))}`);
} catch (e) {
  problems.push(`cards, quebra de linha: lançou (${e.message})`);
}
// 2. Sobra num campo: erro com o card, o caminho e a palavra antes, sem o nome
// (nem o que vier no id do card, que aqui o tem colado, de propósito: colado
// não é sobra, mas não pode sair na mensagem).
try {
  neutralizeCards([{ id: 'ok', nome: 'Cão' }, { id: `lobo${A.toLowerCase()}`, stats: [['PV', '12', ''], ['Altura', `2 m (do ${A}); segundo ${A.toUpperCase()}`, '']] }]);
  problems.push('cards, sobra: não lançou o erro');
} catch (e) {
  const want = 'card lobo{A}, campo stats[1][1]: nome de papel sem troca (palavra antes: "segundo")';
  if (ROLE_NAMES.some((n) => e.message.toLowerCase().includes(n.toLowerCase()))) problems.push('cards, sobra: o nome aparece na mensagem do erro');
  else if (!e.message.startsWith(want)) problems.push(`cards, sobra: mensagem "${e.message}", esperava começar por "${want}"`);
}
// 3. Card normal: cada texto, em qualquer profundidade, troca; o resto fica.
try {
  const card = { id: 'urso', centelha: null, marcas: 0, oculto: false, nome: 'Urso', stats: [['Altura', `3 m (estimativa do ${A})`, `Conta da ${B}`]], ataques: [[['atk-nome', 'Garra'], ['atk-nota', `pelo ${A}-3`]]] };
  const want = { id: 'urso', centelha: null, marcas: 0, oculto: false, nome: 'Urso', stats: [['Altura', '3 m (estimativa da revisão)', 'Conta da revisão']], ataques: [[['atk-nome', 'Garra'], ['atk-nota', 'pela revisão']]] };
  const got = neutralizeCards([card])[0];
  if (JSON.stringify(got) !== JSON.stringify(want)) problems.push('cards, card normal: a troca não deu o card esperado');
  if (card.stats[0][1] !== `3 m (estimativa do ${A})`) problems.push('cards, card normal: o card de entrada foi alterado');
} catch (e) {
  problems.push(`cards, card normal: lançou (${e.message})`);
}
// 4. O nome numa chave do objeto: erro com o card e a chave, sem o nome.
try {
  neutralizeCards([{ id: 'corvo', extra: { [`nota do ${A}`]: 'x' } }]);
  problems.push('cards, chave: não lançou o erro');
} catch (e) {
  const want = 'card corvo, chave extra.nota do {A}: nome de papel numa chave';
  if (ROLE_NAMES.some((n) => e.message.toLowerCase().includes(n.toLowerCase()))) problems.push('cards, chave: o nome aparece na mensagem do erro');
  else if (!e.message.startsWith(want)) problems.push(`cards, chave: mensagem "${e.message}", esperava começar por "${want}"`);
}
if (problems.length) {
  for (const p of problems) console.error(`FALHA ${p}`);
  process.exit(1);
}
console.log(`neutralize: ${cases} casos, o mesmo resultado do notes.rs; a troca nos cards: 4 conferências`);
