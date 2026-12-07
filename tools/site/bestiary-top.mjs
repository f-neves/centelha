// Gera `tools/site/bestiary-top.json`: o texto do topo de cada card do
// bestiário do site atual (o `BestaCard.astro`), na ordem da página, lido do
// HTML gravado (as 40 abertas e as que estão em `<template>`). A P2
// (`checkBestiaryTop`, em `hydration.mjs`) lê a página em Rust com o mesmo
// `READ_TOP` e compara.
//   node tools/site/bestiary-top.mjs <dist do site atual>   (BASE no ambiente)
//
// O que entra, de cada card: a Ameaça e a Centelha (texto e `title`), o nome,
// os selos, as linhas de porte (Tamanho, Segundo Tamanho, Desloc.), a
// descrição, o `dl.besta-stats` (rótulo, valor e `title` de cada linha), a
// nota da linha de PV e a linha "Com o equipamento". Fica de fora o selo
// "Sem imagem": ele depende de haver arquivo de imagem, e o site atual tem a
// galeria inteira, que aqui só chega com o domínio (R43).
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';

/** Lê o HTML gravado da página (não o DOM vivo, que a ilha monta e reordena)
 * e devolve o topo de cada card, em ordem. */
export const READ_TOP = `(async () => {
  const html = await (await fetch(location.href)).text();
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const norm = (t) => (t || '').replace(/\\s+/g, ' ').trim();
  const list = doc.querySelector('.besta-list');
  if (!list) return null;
  const cards = [];
  for (const el of list.children) {
    const a = el.matches('article.besta') ? el : el.content?.querySelector('article.besta');
    if (a) cards.push(a);
  }
  return cards.map((a) => {
    const sec = a.querySelector('section[data-forma-painel]');
    const one = (sel) => norm(sec?.querySelector(':scope > ' + sel)?.textContent);
    const threat = a.querySelector('.arte-ameaca');
    const spark = a.querySelector('.arte-cent');
    return {
      id: a.id,
      ameaca: [norm(threat?.textContent), threat?.title ?? ''],
      centelha: spark ? [norm(spark.textContent), spark.title] : null,
      nome: norm(a.querySelector('.besta-nome')?.textContent),
      selos: [...(sec?.querySelectorAll(':scope > .besta-badges .badge:not(.sem-img)') ?? [])].map((b) => norm(b.textContent)),
      porte: [...(sec?.querySelectorAll(':scope > .besta-porte') ?? [])].map((p) => norm(p.textContent)),
      descricao: one('.besta-con'),
      stats: [...(sec?.querySelectorAll(':scope > .besta-stats > div') ?? [])].map((d) => [norm(d.querySelector('dt')?.textContent), norm(d.querySelector('dd')?.textContent), d.title || '']),
      linhapv: one('.besta-linhapv'),
      vestida: one('.besta-vestida'),
    };
  });
})()`;

/** As diferenças entre dois topos, uma linha por campo, no máximo `max`. */
export function diffTops(want, got, max = 30) {
  const out = [];
  const ids = (l) => l.map((c) => c.id).join(' ');
  if (ids(want) !== ids(got)) {
    const w = want.map((c) => c.id);
    const g = got.map((c) => c.id);
    const missing = w.filter((id) => !g.includes(id));
    const extra = g.filter((id) => !w.includes(id));
    const at = w.findIndex((id, i) => g[i] !== id);
    out.push(`a ordem difere na posição ${at} (${w[at]} esperado, ${g[at]} na página); faltam ${missing.join(', ') || 'nenhum'}; sobram ${extra.join(', ') || 'nenhum'}`);
  }
  const byId = new Map(got.map((c) => [c.id, c]));
  for (const w of want) {
    const g = byId.get(w.id);
    if (!g) continue;
    for (const k of Object.keys(w)) {
      if (JSON.stringify(w[k]) !== JSON.stringify(g[k])) out.push(`${w.id}.${k}: ${JSON.stringify(w[k])} no site atual, ${JSON.stringify(g[k])} aqui`);
    }
  }
  return out.slice(0, max).concat(out.length > max ? [`... e mais ${out.length - max}`] : []);
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1'))) {
  const [dist] = process.argv.slice(2);
  if (!dist) throw new Error('uso: node tools/site/bestiary-top.mjs <dist do site atual>');
  const base = process.env.BASE || detectBase(resolve(dist));
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  const page = await browser.newPage();
  await page.send('Page.enable');
  await page.goto(`${server.origin}${base}bestiario/`);
  const cards = await page.eval(READ_TOP);
  await browser.close();
  await server.close();
  if (!cards?.length) throw new Error('sem cards na página');
  writeFileSync('tools/site/bestiary-top.json', JSON.stringify({
    note: 'O topo de cada card do bestiário do site atual (BestaCard.astro), lido do HTML gravado, na ordem da página. Gerado por tools/site/bestiary-top.mjs a partir do dist do site atual.',
    count: cards.length,
    cards,
  }, null, 0) + '\n');
  console.log(`${cards.length} cards`);
}
