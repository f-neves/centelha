// Confere a comparação de `tools/site/pagina-texto.mjs` (o que ela chama de igual e de diferente) sobre leituras
// de mentira, sem navegador, e que a referência `tools/site/pagina-texto.json` está inteira: as páginas que o
// gerador lê, cada uma com título e blocos, sem a troca do nome de papel por fazer.
//   node tools/ci/pagina-texto.mjs
import { readFileSync } from 'node:fs';
import { PAGES, comparePage } from '../site/pagina-texto.mjs';
import { hasName } from '../site/bestiary-top.mjs';

const problems = [];
const check = (ok, what) => { if (!ok) problems.push(what); };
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

// os contadores do Rust: fora da comparação com o site atual, e conferidos contra o dado
const withCounter = (n) => page([b('Técnicas', 'h1'), b(`${n} Técnicas`, 'p')]);
const dataOf = () => Array.from({ length: 480 });
check(comparePage('tecnicas', page([b('Técnicas', 'h1')]), withCounter(480), { data: dataOf }).length === 0, 'o contador do Rust igual ao dado passa, sem linha no site atual');
check(comparePage('tecnicas', page([b('Técnicas', 'h1')]), withCounter(479), { data: dataOf }).length === 1, 'o contador diferente do dado reprova');
check(comparePage('tecnicas', page([b('Técnicas', 'h1')]), page([b('Técnicas', 'h1')]), { data: dataOf }).length === 1, 'sem contador reprova');
check(comparePage('tecnicas', page([b('Técnicas', 'h1')]), withCounter(480)).length === 1, 'o contador do Rust sem o dado para conferir reprova');

const ref = JSON.parse(readFileSync(new URL('../site/pagina-texto.json', import.meta.url), 'utf8'));
for (const rel of PAGES) {
  const name = rel || '(inicial)';
  const p = ref.paginas[name];
  check(p && !p.erro && p.titulo && p.blocos.length > 0, `a referência não tem a página ${name}`);
}
check(!hasName(JSON.stringify(ref.paginas)), 'a referência tem nome de papel');
// a referência vem do mesmo commit do conteúdo (o `origem.mjs` não cobre este arquivo): depois de uma cópia, ela fica velha sem aviso
const origem = (readFileSync(new URL('../../content/ORIGEM.txt', import.meta.url), 'utf8').match(/^commit: ([0-9a-f]{40})$/m) || [])[1];
check(origem && ref.fonte === origem, `a referência é do commit ${ref.fonte} e o content/ORIGEM.txt diz ${origem}: gere a referência de novo (tools/site/pagina-texto.mjs)`);

if (problems.length) {
  for (const p of problems) console.error(`FALHA ${p}`);
  process.exit(1);
}
console.log(`ok: ${18} comparações e ${PAGES.length} páginas na referência`);
