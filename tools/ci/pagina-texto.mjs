// Confere a comparação de `tools/site/pagina-texto.mjs` (o que ela chama de igual e de diferente) sobre leituras
// de mentira, sem navegador, e que a referência `tools/site/pagina-texto.json` está inteira: as páginas que o
// gerador lê, cada uma com título e blocos, sem a troca do nome de papel por fazer.
//   node tools/ci/pagina-texto.mjs
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { PAGES, applyPurpose, comparePage } from '../site/pagina-texto.mjs';
import { diffTops, hasName, printBlocks, printField, ROW_ATTRS } from '../site/bestiary-top.mjs';
import { traitReference } from '../site/sheet-trait-modal.mjs';

const problems = [];
let count = 0;
const check = (ok, what) => {
  count++;
  if (!ok) problems.push(what);
};
const page = (blocos, titulo = 'T') => ({ titulo, blocos });
const b = (t, k = 'p', c = '', l) => ({ k, c, t, ...(l ? { l } : {}) });

const base = page([b('Um', 'h1'), b('Dois  textos', 'p', 'lead', [['x', 'a/b#c']])]);
check(comparePage('p', base, JSON.parse(JSON.stringify(base))).length === 0, 'páginas iguais passam');
// o marcador (U+0001) é onde um elemento começa ou acaba: o espaço ali é opcional por padrão e conta com --espacos
const U = '\u0001';
const sp = page([b('Um', 'h1'), b(`Dois ${U}textos${U}`, 'p', 'lead', [['x', 'a/b#c']])]);
const glued = page([b('Um', 'h1'), b(`Dois${U}textos${U}`, 'p', 'lead', [['x', 'a/b#c']])]);
check(comparePage('p', sp, glued, { data: null }).length === 0, 'o espaço entre os elementos não conta por padrão');
check(comparePage('p', sp, glued, { spaces: true }).length > 0, 'com --espacos, o espaço entre os elementos conta');
check(comparePage('p', page([b('Vida e', 'p')]), page([b('Vidae', 'p')])).length > 0, 'a palavra colada dentro do mesmo texto reprova');
check(comparePage('p', page([b('Vida  e ', 'p')]), page([b('Vida e', 'p')])).length === 0, 'a sequência de espaços e as pontas se normalizam');
check(comparePage('p', base, page([b('Um', 'h1'), b('Dois textos!', 'p', 'lead', [['x', 'a/b#c']])])).length > 0, 'um texto diferente reprova');
check(comparePage('p', base, page([b('Um', 'h1'), b('Dois textos', 'p', 'lead', [['x', 'a/b#d']])])).length > 0, 'um link diferente reprova');
check(comparePage('p', base, page([b('Um', 'h1')])).length > 0, 'um bloco a menos reprova');
check(comparePage('p', base, page([b('Um', 'h1'), b('Dois textos', 'p', 'lead', [['x', 'a/b#c']])], 'Outro')).length > 0, 'o título diferente reprova');
check(comparePage('p', base, page([b('Um', 'h1'), b('Dois textos', 'div', 'lead', [['x', 'a/b#c']])])).length > 0, 'a tag diferente reprova');
check(comparePage('p', base, page([b('Um', 'h1'), b('Dois textos', 'p', 'outra', [['x', 'a/b#c']])])).length === 0, 'a classe só conta com --classes');
check(comparePage('p', base, page([b('Um', 'h1'), b('Dois textos', 'p', 'outra', [['x', 'a/b#c']])]), { classes: true }).length > 0, 'com --classes, a classe conta');
check(comparePage('p', base, { erro: 'HTTP 404' }).length === 1, 'a página que não abre reprova');

const ref = JSON.parse(readFileSync(new URL('../site/pagina-texto.json', import.meta.url), 'utf8'));
// os contadores do Rust: fora da comparação com o site atual, e conferidos contra o dado
const techniques = ref.paginas.tecnicas;
const approvedTechniques = applyPurpose('tecnicas', techniques, techniques).want;
const withCounter = (n) => ({ ...approvedTechniques, blocos: [...approvedTechniques.blocos, b(`${n} Técnicas`, 'p')] });
const dataOf = () => Array.from({ length: 480 });
check(comparePage('tecnicas', techniques, withCounter(480), { data: dataOf }).length === 0, 'o contador do Rust igual ao dado passa, sem linha no site atual');
check(comparePage('tecnicas', techniques, withCounter(479), { data: dataOf }).length === 1, 'o contador diferente do dado reprova');
check(comparePage('tecnicas', techniques, approvedTechniques, { data: dataOf }).length === 1, 'sem contador reprova');
check(comparePage('tecnicas', techniques, withCounter(480)).length === 1, 'o contador do Rust sem o dado para conferir reprova');

const approved = JSON.parse(readFileSync(new URL('../parity/approved-changes.json', import.meta.url), 'utf8'));
for (const [name, entries] of Object.entries(approved.pages)) {
  const original = ref.paginas[name];
  check(original && entries.length > 0, `decisões sem página ou sem trechos: ${name}`);
  if (!original) continue;
  const { want, diffs } = applyPurpose(name, original, original);
  check(diffs.length === 0, `trechos originais de ${name}: ${diffs.join(', ')}`);
  check(comparePage(name, original, want).length === 0, `texto aprovado de ${name} passa`);
  check(comparePage(name, original, original).length > 0, `texto antigo de ${name} reprova`);
}
const services = 'regras/custo-servicos';
const oldServices = ref.paginas[services];
const newServices = applyPurpose(services, oldServices, oldServices).want;
const example = newServices.blocos.findIndex((block) => block.t.includes('Exemplo com viagem'));
check(example >= 0, 'a decisão 176 acrescenta o exemplo com viagem');
if (example >= 0) {
  const changed = structuredClone(newServices);
  changed.blocos[example].t = changed.blocos[example].t.replace('1.520', '1.521');
  check(comparePage(services, oldServices, changed).length > 0, 'valor diferente no exemplo aprovado reprova');
  changed.blocos[example] = newServices.blocos[example];
  changed.blocos[0].t += ' texto inesperado';
  check(comparePage(services, oldServices, changed).length > 0, 'mudança fora do trecho aprovado reprova');
}
const diagrams = JSON.parse(readFileSync(new URL('../../content/data/diagramas.json', import.meta.url), 'utf8'));
for (const { question, chapter, beforeKey, key, labels } of approved.diagrams) {
  const markdown = readFileSync(new URL(`../../content/chapters/${chapter}.md`, import.meta.url), 'utf8').replaceAll('\r\n', '\n');
  const source = [...markdown.matchAll(/^```mermaid\n([\s\S]*?)^```$/gm)]
    .map(([, code]) => code.trimEnd())
    .find((code) => createHash('sha1').update(code).digest('hex').slice(0, 12) === key);
  check(source && diagrams[key] && !diagrams[beforeKey], `decisão ${question}: chave do diagrama em ${chapter}`);
  for (const { before, after } of labels) {
    check(source?.includes(`"${after}"`) && diagrams[key]?.includes(`<p>${after}</p>`) && !diagrams[key]?.includes(`<p>${before}</p>`),
      `decisão ${question}: rótulo do diagrama em ${chapter}`);
  }
}

const traits = traitReference().traits;
const glossary = JSON.parse(readFileSync(new URL('../../content/data/glossario.json', import.meta.url), 'utf8'));
const rules = JSON.parse(readFileSync(new URL('../../content/data/regras.json', import.meta.url), 'utf8'));
const backgrounds = JSON.parse(readFileSync(new URL('../../content/data/antecedentes.json', import.meta.url), 'utf8'));
const spark = traits.find((t) => t.kind === 'centelha').modal;
check(spark.descricao === glossary.find((g) => g.id === 'centelha').definicao, 'o modal da Centelha segue o glossário');
check(traits.find((t) => t.key === 'recursos').modal.descricao === backgrounds.find((a) => a.id === 'recursos').descricao,
  'o modal de Recursos segue o catálogo');
for (const level of [4, 6, 7]) {
  const step = rules.escalaCentelha.find((s) => s.nivel === level);
  check(spark.niveis.find(([n]) => n === String(level))[2] === `${step.rotulo} · ${step.texto}`, `o modal da Centelha ${level} segue a escala`);
}

const id = 'basidirond';
const [cloud] = approved.creatures[id];
const top = (text) => ({
  id,
  dados: ROW_ATTRS.map((n) => [n, n === 'data-txt' ? text.toLowerCase() : null]),
  cartoes: [['mech-tpl', [['h4', 'Poderes', []], ['ul.ib-hab', text, []]]]],
});
const oldTop = top(cloud.before);
oldTop.dados = printField('dados', oldTop.dados);
oldTop.cartoes = printBlocks('cartoes', oldTop.cartoes);
check(diffTops([oldTop], [top(cloud.after)]).length === 0, 'o texto aprovado do cartão e da busca passa');
check(diffTops([oldTop], [top(cloud.before)]).length > 0, 'o texto antigo do cartão e da busca reprova');
check(diffTops([oldTop], [top(`${cloud.after} texto inesperado`)]).length > 0, 'mudança fora do trecho aprovado do cartão reprova');

for (const rel of PAGES) {
  const name = rel || '(inicial)';
  const p = ref.paginas[name];
  check(p && !p.erro && p.titulo && p.blocos.length > 0, `a referência não tem a página ${name}`);
}
check(!hasName(JSON.stringify(ref.paginas)), 'a referência tem nome de papel');
// A referência continua vinculada ao commit de partida, também conferido em origem.mjs.
const origem = (readFileSync(new URL('../../content/ORIGEM.txt', import.meta.url), 'utf8').match(/^commit: ([0-9a-f]{40})$/m) || [])[1];
check(origem && ref.fonte === origem, `a referência é do commit ${ref.fonte} e o content/ORIGEM.txt diz ${origem}: gere a referência de novo (tools/site/pagina-texto.mjs)`);

if (problems.length) {
  for (const p of problems) console.error(`FALHA ${p}`);
  process.exit(1);
}
console.log(`ok: ${count} verificações e ${PAGES.length} páginas na referência`);
