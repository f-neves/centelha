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
// nota da linha de PV e a linha "Com o equipamento" (fatia 1); Fraqueza,
// Resiste e Imune (com o `title`), os Atributos, a Vontade, a Aparência, as
// Virtudes (com o `title`), o Veneno, os ataques, os poderes naturais, o Como
// luta e os Sentidos (fatia 2); a impressão do texto inteiro do painel, para
// pegar o que ficar solto entre as partes; o seletor de Forma, as outras formas
// e os cartões do rodapé (os três `<template>`), bloco a bloco, com os links e
// a impressão do texto de cada bloco, e os botões do rodapé (fatia 3). Fica de
// fora o selo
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
  // um bloco: a etiqueta com as classes, o texto e os links (sem a base). As
  // marcas do glossário não contam: nas outras formas, que ficam no main vivo, o
  // site atual as põe depois, no idle; nos cartões não há nenhuma (o auto-link
  // não entra no \`<template>\` e o modal só clona), o que \`marcas\` confere.
  const blk = (e) => [e.tagName.toLowerCase() + (e.className ? '.' + e.className.trim().split(/ +/).join('.') : ''), norm(e.textContent), [...e.querySelectorAll('a[href]:not(.ref)')].map((x) => x.getAttribute('href').replace(/^\\/[^/]+\\//, ''))];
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
      // a fatia 2: o resto do card fechado
      elementos: [...(sec?.querySelectorAll(':scope > .besta-elem > .el-linha') ?? [])].map((l) => [norm(l.textContent), l.title]),
      atributos: [...(sec?.querySelectorAll(':scope > .besta-atrib .atr') ?? [])].map((x) => [x.title, norm(x.querySelector('.atr-ab')?.textContent), norm(x.querySelector('.atr-full')?.textContent), norm(x.querySelector('.atr-v')?.textContent)]),
      tracos: one('.besta-tracos > .tr-linha'),
      virtudes: (() => { const v = sec?.querySelector(':scope > .besta-tracos > .tr-virt'); return v ? [norm(v.textContent), v.title] : null; })(),
      veneno: one('.besta-veneno'),
      ataques: [...(sec?.querySelectorAll(':scope > .besta-atk > li') ?? [])].map((li) => [...li.children].map((x) => [x.className, norm(x.textContent)])),
      poderes: [...(sec?.querySelectorAll(':scope > .besta-poderes > li') ?? [])].map((li) => [...li.children].map((x) => [x.className, norm(x.textContent)])),
      listas: [...(sec?.querySelectorAll(':scope > h4') ?? [])].map((h) => [norm(h.textContent), [...(h.nextElementSibling?.matches('ul') ? h.nextElementSibling.children : [])].map((li) => norm(li.textContent))]),
      // o texto inteiro do painel, em ordem (pega texto solto, como um "0" do
      // JSX); a referência guarda só a impressão dele (\`panelPrint\`)
      painel: (() => { if (!sec) return ''; const c = sec.cloneNode(true); c.querySelectorAll('.sem-img').forEach((b) => b.remove()); return norm(c.textContent); })(),
      // a fatia 3: o seletor de Forma, as outras formas, o rodapé e os cartões
      seletor: (() => { const l = a.querySelector('.besta-corpo > label'); const s = l?.querySelector('select'); return l ? [norm(l.firstChild?.textContent), s?.getAttribute('aria-label') ?? '', [...(s?.options ?? [])].map((o) => [o.value, norm(o.textContent)])] : null; })(),
      formas: [...a.querySelectorAll('.besta-corpo > section[data-forma-painel]')].slice(1).map((f) => [f.dataset.formaPainel, f.hasAttribute('hidden'), [...f.children].map(blk)]),
      rodape: [...a.querySelectorAll('.besta-foot > button')].map((b) => [b.className, norm(b.textContent), b.title || '']),
      cartoes: [...a.querySelectorAll('.besta-foot template')].map((t) => [t.className, [...t.content.children].map(blk)]),
      // as marcas do glossário dentro dos cartões: zero no site atual
      marcas: [...a.querySelectorAll('.besta-foot template')].reduce((n, t) => n + t.content.querySelectorAll('a.ref').length, 0),
    };
  });
})()`;

// A cópia do conteúdo troca, nas notas de revisão do bestiário, o nome de
// papel por "revisão", com o artigo no feminino (ADR 0005, `xtask/src/notes.rs`).
// O site atual tem o nome; a referência leva a mesma troca, para comparar com o
// que o `content/` dá. Os nomes vão montados por partes, como no `notes.rs`.
// As duas cópias rodam a mesma lista, `tools/parity/neutralize-cases.txt`.
export const ROLE_NAMES = ['Arqui' + 'teto', 'Bestia' + 'rista'];
const ARTICLES = { do: 'da', Do: 'Da', pelo: 'pela', Pelo: 'Pela', da: 'da', Da: 'Da', pela: 'pela', Pela: 'Pela', a: 'a', A: 'A', o: 'a', O: 'A' };

/** A troca do `notes.rs`: `<artigo> <nome>[-N]` vira `<artigo no feminino> revisão`.
 * Tudo ou nada, como o `notes.rs`, que aborta a cópia: se depois da troca
 * sobrar o nome inteiro (sem letra colada, em qualquer caixa), devolve o texto
 * como veio, e a comparação com a referência acusa. */
export function neutralize(text) {
  const out = swapNames(text);
  return hasName(out) ? text : out;
}

/** Cada `<artigo> <nome>[-N]` da tabela trocado, sem o tudo ou nada. */
function swapNames(text) {
  const re = new RegExp(`(^|[^\\p{L}])(\\p{L}+) (?:${ROLE_NAMES.join('|')})(?:-[0-9]+)?(?![\\p{L}0-9-])`, 'giu');
  return text.replace(re, (all, pre, word) => (Object.hasOwn(ARTICLES, word) ? `${pre}${ARTICLES[word]} revisão` : all));
}

/** O nome inteiro no texto (sem letra colada, em qualquer caixa): a mesma
 * fronteira do tudo ou nada do `neutralize`. */
export function hasName(text) {
  return new RegExp(`(?<!\\p{L})(?:${ROLE_NAMES.join('|')})(?!\\p{L})`, 'iu').test(text);
}

/** O texto com cada nome trocado por `{A}`, `{B}`..., para mensagens. */
function maskNames(text) {
  return ROLE_NAMES.reduce((acc, n, i) => acc.replace(new RegExp(n, 'giu'), `{${String.fromCharCode(65 + i)}}`), text);
}

/** A troca nos cards, campo a campo: cada `string` do objeto passa pelo
 * `neutralize` sozinha. Aplicar no JSON do todo não serve: uma sobra
 * devolveria o arquivo inteiro com o nome, e o `\n` do `JSON.stringify` cola a
 * letra seguinte ao artigo (`nDo`). Se o nome sobrar num campo, lança um erro
 * com o card, o caminho do campo e a palavra antes do nome, sem o nome; o
 * nome numa chave também é erro. */
export function neutralizeCards(cards) {
  const walk = (v, id, path) => {
    if (typeof v === 'string') {
      const out = neutralize(v);
      if (hasName(out)) {
        // a palavra antes da primeira ocorrência que a troca não pegou
        const at = new RegExp(`(\\S*)\\s*(?<!\\p{L})(?:${ROLE_NAMES.join('|')})(?!\\p{L})`, 'iu').exec(swapNames(v));
        throw new Error(maskNames(`card ${id}, campo ${path}: nome de papel sem troca (palavra antes: "${at?.[1] ?? ''}"); a troca não é feita às cegas (ADR 0005)`));
      }
      return out;
    }
    if (Array.isArray(v)) return v.map((x, i) => walk(x, id, `${path}[${i}]`));
    if (v && typeof v === 'object') {
      return Object.fromEntries(Object.entries(v).map(([k, x]) => {
        const at = path ? `${path}.${k}` : k;
        // a chave não se troca (o READ_TOP as fixa): o nome numa delas é erro
        if (hasName(k)) throw new Error(maskNames(`card ${id}, chave ${at}: nome de papel numa chave; a troca não é feita às cegas (ADR 0005)`));
        return [k, walk(x, id, at)];
      }));
    }
    return v;
  };
  return cards.map((c) => walk(c, c?.id ?? '?', ''));
}

/** A impressão do texto do painel: o FNV-1a de 32 bits do texto sem os
 * espaços (os que ficam entre os blocos o Astro deixa onde quer, e os de
 * dentro de cada linha os outros campos já conferem). A referência guarda só
 * ela, para não repetir o texto inteiro de cada card; quando ela difere e
 * nenhum outro campo, o que mudou está fora das partes conhecidas. */
export function panelPrint(text) {
  let h = 0x811c9dc5;
  for (const ch of text.replace(/\s+/g, '')) {
    h ^= ch.codePointAt(0);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, '0');
}

/** A impressão de um texto com os espaços (FNV-1a de 32 bits). */
function textPrint(text) {
  let h = 0x811c9dc5;
  for (const ch of text) {
    h ^= ch.codePointAt(0);
    h = Math.imul(h, 0x01000193) >>> 0;
  }
  return h.toString(16).padStart(8, '0');
}

/** As formas e os cartões com o texto de cada bloco trocado pela impressão
 * dele (a referência não repete o texto longo dos poderes e da história). */
export function printBlocks(key, value) {
  const blocks = (list) => list.map(([tag, text, links]) => [tag, textPrint(text), links]);
  if (key === 'formas') return value.map(([id, hidden, list]) => [id, hidden, blocks(list)]);
  if (key === 'cartoes') return value.map(([cls, list]) => [cls, blocks(list)]);
  return value;
}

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
      if (k === 'painel') {
        if (w[k] !== panelPrint(g[k] ?? '')) out.push(`${w.id}.painel: o texto do painel difere do site atual (${JSON.stringify((g[k] ?? '').slice(0, 200))}...)`);
      } else if (k === 'formas' || k === 'cartoes') {
        const mine = printBlocks(k, g[k] ?? []);
        if (JSON.stringify(w[k]) !== JSON.stringify(mine)) {
          // aponta o primeiro bloco que difere, com o texto daqui
          const flat = (v) => (k === 'formas' ? v.flatMap(([id, , l]) => l.map((b) => [id, ...b])) : v.flatMap(([c, l]) => l.map((b) => [c, ...b])));
          const fw = flat(w[k]); const fg = flat(mine); const raw = flat(g[k] ?? []);
          const at = fw.findIndex((b, i) => JSON.stringify(b) !== JSON.stringify(fg[i]));
          if (at < 0 && fw.length === fg.length) {
            // os blocos batem: difere a lista das formas ou o `hidden` de alguma
            const head = (v) => v.map(([id, hidden]) => [id, hidden]);
            out.push(`${w.id}.${k}: ${JSON.stringify(head(w[k]))} no site atual, ${JSON.stringify(head(mine))} aqui (forma e se está escondida)`);
            continue;
          }
          const here = at < 0 ? '' : JSON.stringify(raw[at] ?? null).slice(0, 300);
          out.push(`${w.id}.${k}: difere do site atual no bloco ${at} (${JSON.stringify(fw[at] ?? null)} lá; ${here} aqui; ${fw.length} blocos lá, ${fg.length} aqui)`);
        }
      } else if (JSON.stringify(w[k]) !== JSON.stringify(g[k])) {
        out.push(`${w.id}.${k}: ${JSON.stringify(w[k])} no site atual, ${JSON.stringify(g[k])} aqui`);
      }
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
  let neutral;
  try {
    neutral = neutralizeCards(cards);
  } catch (e) {
    console.error(`FALHA ${e.message}; o arquivo não foi gravado`);
    process.exit(1);
  }
  for (const c of neutral) {
    c.painel = panelPrint(c.painel);
    c.formas = printBlocks('formas', c.formas);
    c.cartoes = printBlocks('cartoes', c.cartoes);
  }
  writeFileSync('tools/site/bestiary-top.json', JSON.stringify({
    note: 'O card fechado de cada criatura do bestiário do site atual (BestaCard.astro), lido do HTML gravado, na ordem da página, com os nomes de papel das notas trocados por revisão, como na cópia do conteúdo (ADR 0005); do painel, só a impressão (panelPrint). Gerado por tools/site/bestiary-top.mjs a partir do dist do site atual.',
    count: neutral.length,
    cards: neutral,
  }, null, 0) + '\n');
  console.log(`${cards.length} cards`);
}
