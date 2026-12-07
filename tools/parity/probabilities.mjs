// probabilities.mjs · as probabilidades da Área do Mestre (`src/pages/mestre.astro`): a distribuição da soma
// de dados de seis faces, as tabelas da página e os textos em código que acompanham.
//
// Usado por gen-references.mjs. A página não tem script: calcula tudo no build, com ponto flutuante de 64 bits e
// uma convolução somada na ordem do laço. Cada trecho é CORTADO do arquivo da fonte (a âncora tem de ser única e o
// fim do trecho tem de ser o esperado: se a fonte mudar, o gerador para), passa pelo esbuild (só tira os tipos) e é
// EXECUTADO. Nenhuma saída é escrita à mão.
//
//   distN       a distribuição de n dados (n de 0 a 8)
//   totais      `[valor, probabilidade]` de cada soma de jogada (de 0 a 20)
//   pGE, pSucesso  a chance de `>= X` e de `> D`, em cada soma de 2 a 16 e em cada X ou D em volta da faixa
//   dadosStr    "3d6 +2" (de 0 a 20)
//   alvo        a Regra A, para as chances 80, 50 e 25% e mais algumas (para o desempate)
//   tables      as tabelas da página: probRows, reguaRows, heatRows (com as cores), legenda, degraus (de
//               `regras.dificuldade`), e as listas de exemplos (exFisicas, exSociais) e DESC_DIF

import fs from 'node:fs';

const FILE = 'src/pages/mestre.astro';

function lines(srcDir) {
  return fs.readFileSync(`${srcDir}/${FILE}`, 'utf8').split('\n');
}

/** O trecho entre a linha da âncora (única) e a primeira linha depois dela que `end` aceita. */
function cutBlock(all, anchor, end, what) {
  const hits = all.map((l, i) => (l.startsWith(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${FILE}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  let j = hits[0];
  while (j < all.length && !end(all[j], j - hits[0])) j++;
  if (j >= all.length) throw new Error(`${FILE}: não achei o fim de ${what}`);
  return { code: all.slice(hits[0], j + 1).join('\n'), line: hits[0] + 1, lines: j - hits[0] + 1 };
}

export async function buildProbabilityCases({ srcDir, transform, regras }) {
  const all = lines(srcDir);
  const places = [];
  const take = (anchor, end, what) => {
    const b = cutBlock(all, anchor, end, what);
    places.push({ what, file: FILE, line: b.line, anchor, lines: b.lines });
    return b.code;
  };
  const probs = take('function distN', (l) => l.startsWith('const legenda ='), 'as probabilidades (de distN até a legenda)');
  const desc = take('const DESC_DIF', (l) => l.startsWith('}));'), 'os degraus (DESC_DIF e degraus)');
  const fis = take('const exFisicas = [', (l) => l === '];', 'os exemplos físicos');
  const soc = take('const exSociais = [', (l) => l === '];', 'os exemplos sociais');

  const strip = async (code) => (await transform(code, { loader: 'ts' })).code;
  const js = `${await strip(probs)}\n${await strip(desc)}\n${await strip(fis)}\n${await strip(soc)}
    return { distN, totais, pGE, pSucesso, dadosStr, alvo, somas, probRows, reguaRows, difs, heatRows, legenda, DESC_DIF, degraus, exFisicas, exSociais };`;
  const m = new Function('regras', js)(regras);

  const cases = [];
  const add = (fn, args, out) => cases.push({ fn, args, out });
  for (let n = 0; n <= 8; n++) add('distN', [n], m.distN(n));
  for (let s = 0; s <= 20; s++) {
    add('totais', [s], m.totais(s));
    add('dadosStr', [s], m.dadosStr(s));
  }
  for (const s of m.somas) {
    const t = m.totais(s);
    const lo = t[0][0], hi = t[t.length - 1][0];
    for (let x = lo - 1; x <= hi + 1; x++) add('pGE', [s, x], m.pGE(s, x));
    for (let d = 0; d <= 32; d++) add('pSucesso', [s, d], m.pSucesso(s, d));
    for (const a of [0.8, 0.5, 0.25, 0.1, 0.9, 0.75, 0.33, 0.6]) add('alvo', [s, a], m.alvo(s, a));
  }
  const tables = {
    somas: m.somas, difs: m.difs, probRows: m.probRows, reguaRows: m.reguaRows, heatRows: m.heatRows, legenda: m.legenda,
    DESC_DIF: m.DESC_DIF, degraus: m.degraus, exFisicas: m.exFisicas, exSociais: m.exSociais,
  };
  return { places, cases, tables };
}
