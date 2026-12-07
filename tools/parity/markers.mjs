// markers.mjs · a página `marcadores/` (`src/pages/marcadores.astro`): a lista que o script escreve para os
// ids marcados, e os dados que ela precisa de cada Técnica e de cada Arte.
//
// Usado por gen-references.mjs. O trecho do script da página (a base, os dois índices e a função `render`) é
// CORTADO do arquivo da fonte (a âncora tem de ser única e o fim do trecho tem de ser o esperado: se a fonte
// mudar, o gerador para), passa pelo esbuild (só tira os tipos) e é EXECUTADO com um documento e uma lista de
// marcadores de mentira: o que ele escreve em `#mk-out` é o `out` de cada caso. Nenhuma saída é escrita à mão.
//
//   lista   o HTML de `#mk-out` para uma lista de marcadores (vazia, uma só, todas, fora de ordem, ids que o
//           catálogo não tem, repetidos, e uma sequência fixa de listas variadas)
//   dados   o que a lista lê de cada Técnica (id, nome, caminho, nível) e de cada Arte (id, nome, categoria),
//           na ordem dos arquivos: é o bloco que o gerador do Rust escreve na página

import fs from 'node:fs';

const FILE = 'src/pages/marcadores.astro';
const BASE_URL = '/centelha-rpg/';

export async function buildMarkerCases({ srcDir, transform, tecnicas, artes }) {
  const all = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8').split('\n');
  const anchor = 'const base = import.meta.env.BASE_URL';
  const hits = all.map((l, i) => (l.trim().startsWith(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${FILE}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  const from = hits[0];
  const fn = all.findIndex((l, i) => i > from && l.startsWith('  function render() {'));
  if (fn < 0) throw new Error(`${FILE}: não achei a função render`);
  let end = fn + 1;
  while (end < all.length && all[end] !== '  }') end++;
  if (end >= all.length) throw new Error(`${FILE}: não achei o fim da função render`);
  const code = all.slice(from, end + 1).join('\n').replace('import.meta.env.BASE_URL', `'${BASE_URL}'`);
  const place = { what: 'a base, os índices e a função render do script da página', file: FILE, line: from + 1, anchor: 'const base = import.meta.env.BASE_URL', lines: end - from + 1 };

  const js = (await transform(`function make(tecnicas, artes, window, document, localStorage) {\n${code}\nreturn render;\n}`, { loader: 'ts' })).code;
  const make = new Function(`${js}\nreturn make;`)();
  const render = (ids) => {
    const out = { innerHTML: '' };
    const doc = { getElementById: () => out };
    make(tecnicas, artes, { marcadores: { get: () => ids } }, doc, { getItem: () => '[]' })();
    return out.innerHTML;
  };

  const tec = tecnicas.map((t) => `tecnica:${t.id}`);
  const art = artes.map((a) => `arte:${a.id}`);
  const lists = [
    [], [tec[0]], [art[0]], [tec[0], art[0]], [art[0], tec[0]], [tec[1], art[1], tec[2], art[2], tec[3]],
    tec, art, [...art].reverse(), [...tec, ...art],
    ['x:1'], ['tecnica:nao-existe'], ['arte:nao-existe', 'tecnica:nao-existe'], ['tecnica:', 'arte:'], [tec[0], tec[0]], [art[1], art[1], art[0]],
    ['tecnica:' + tecnicas.at(-1).id], ['arte:' + artes.at(-1).id], ['TECNICA:' + tecnicas[0].id], ['tecnica:' + tecnicas[0].id.toUpperCase()],
  ];
  let seed = 7;
  const next = (n) => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return seed % n; };
  const pool = [...tec, ...art, 'tecnica:nao-existe', 'arte:nao-existe', 'outro:coisa'];
  for (let i = 0; i < 60; i++) lists.push(Array.from({ length: 1 + next(30) }, () => pool[next(pool.length)]));
  const cases = lists.map((ids) => ({ fn: 'lista', args: [ids], out: render(ids) }));

  const data = {
    tecnicas: tecnicas.map((t) => [t.id, t.nome, t.caminho, t.nivel]),
    artes: artes.map((a) => [a.id, a.nome, a.categoria]),
  };
  return { places: [place], cases, data };
}
