// Nenhum botão dentro de link no `dist/` (tarefa 061): nenhum `<button>` e
// nenhum elemento com `role="button"` dentro de um `<a>`, em nenhuma página
// (o `<template>` conta: o que está nele vira página quando a ilha o põe).
// Botão dentro de link é defeito de acessibilidade: o teclado, o leitor de
// tela e o toque não sabem qual dos dois acionar. A marca do glossário era o
// caso conhecido (um `span.ref` com `role="button"` dentro do cartão que é
// link inteiro), e o gerador já não a cria dentro de link.
//
//   node tools/ci/botao-em-link.mjs <dist>
//   node tools/ci/botao-em-link.mjs --autoteste
//
// Falha (código 1) dizendo a página e o trecho, até 20 por página.
import { appendFileSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const MAX = 20;

/** O HTML sem comentários e sem o corpo de `<script>` e `<style>`. */
function markup(html) {
  return html
    .replace(/<!--[\s\S]*?-->/g, '')
    .replace(/(<script\b[^>]*>)[\s\S]*?<\/script>/gi, '$1</script>')
    .replace(/(<style\b[^>]*>)[\s\S]*?<\/style>/gi, '$1</style>');
}

/** Os botões dentro de link de um HTML: o trecho de cada um, desde o `<a` que o contém. */
export function buttonsInLinks(html) {
  const text = markup(html);
  const found = [];
  const open = []; // posições dos `<a` abertos
  for (const m of text.matchAll(/<(\/?)([a-zA-Z][a-zA-Z0-9-]*)\b([^>]*)>/g)) {
    const [tag, close, rawName, attrs] = m;
    const name = rawName.toLowerCase();
    if (name === 'a') {
      if (close) open.pop();
      else if (!/\/\s*$/.test(attrs)) open.push(m.index);
      continue;
    }
    if (close || !open.length) continue;
    if (name === 'button' || /\srole\s*=\s*["']?button\b/i.test(' ' + attrs)) {
      const from = open[open.length - 1];
      const snippet = text.slice(from, Math.min(m.index + tag.length + 60, from + 300)).replace(/\s+/g, ' ');
      found.push(snippet);
    }
  }
  return found;
}

function htmlFiles(dir) {
  const out = [];
  for (const name of readdirSync(dir).sort()) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) out.push(...htmlFiles(p));
    else if (name.endsWith('.html')) out.push(p);
  }
  return out;
}

function selfTest() {
  const cases = [
    ['marca do glossário no cartão', '<a class="panel" href="/x/"><div><span class="ref" role="button" tabindex="0" data-ref="forca">Força</span></div></a>', 1],
    ['button dentro de link', '<p><a href="/x"><button type="button">X</button></a></p>', 1],
    ['role com aspas simples', "<a href='/x'><i role='button'>X</i></a>", 1],
    ['dentro de template', '<template><a href="/x"><span role="button">X</span></a></template>', 1],
    ['botão fora do link', '<p><a href="/x">X</a><button>Y</button><span role="button">Z</span></p>', 0],
    ['link dentro de botão não é este caso', '<button><a href="/x">X</a></button>', 0],
    ['role parecido', '<a href="/x"><span role="buttonish">X</span><span data-role="button">Y</span></a>', 0],
    ['no script não conta', '<a href="/x">X</a><script>const s = \'<a href="#"><button>\';</script>', 0],
    ['abbr e area não abrem link', '<abbr title="t">A</abbr><span role="button">Z</span>', 0],
    ['dois links seguidos', '<a href="/1">um</a> <a href="/2"><b role="button">dois</b></a>', 1],
  ];
  const bad = cases.filter(([, html, n]) => buttonsInLinks(html).length !== n).map(([name, html]) => `${name}: ${JSON.stringify(buttonsInLinks(html))}`);
  if (bad.length) {
    console.error(`botao-em-link, autoteste falhou:\n  ${bad.join('\n  ')}`);
    process.exit(1);
  }
  console.log(`ok: botao-em-link, autoteste (${cases.length} casos)`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  if (process.argv.includes('--autoteste')) selfTest();
  else {
    const dist = resolve(process.argv[2] ?? 'dist');
    const files = htmlFiles(dist);
    const lines = [];
    let total = 0;
    for (const f of files) {
      const found = buttonsInLinks(readFileSync(f, 'utf8'));
      if (!found.length) continue;
      total += found.length;
      lines.push(`FALHA ${relative(dist, f).split(sep).join('/')}: ${found.length} botão(ões) dentro de link`);
      for (const s of found.slice(0, MAX)) lines.push(`    ${s}`);
      if (found.length > MAX) lines.push(`    ... e mais ${found.length - MAX}`);
    }
    const summary = total
      ? `${total} botão(ões) dentro de link em ${lines.filter((l) => l.startsWith('FALHA')).length} de ${files.length} páginas`
      : `nenhum botão dentro de link nas ${files.length} páginas`;
    for (const l of lines) console.log(l);
    console.log(summary);
    if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `### Botão dentro de link\n\n${summary}.\n\n`);
    if (total) process.exit(1);
  }
}
