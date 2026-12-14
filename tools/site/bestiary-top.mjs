// Gera `tools/site/bestiary-top.json`: o texto do topo de cada card do
// bestiário do site atual (o `BestaCard.astro`), na ordem da página, lido do
// HTML gravado (as 40 abertas e as que estão em `<template>`). A P2
// (`checkBestiaryTop`, em `hydration.mjs`) lê a página em Rust com o mesmo
// `READ_TOP` e compara.
//   BASE=/centelha-rpg/ node tools/site/bestiary-top.mjs <dist do site atual>
// (o BASE certo importa desde a fatia 4: sem ele o script da página não roda, as
// fichas adiadas não montam e o auto-link não marca nada)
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
// "Sem imagem": ele depende de haver arquivo de imagem, e até o ADR 0012 a
// galeria inteira não vinha para cá (R43).
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';
import { fonteDoDist } from './fonte.mjs';

const APPROVED_CREATURES = JSON.parse(readFileSync(new URL('../parity/approved-changes.json', import.meta.url), 'utf8')).creatures;

/** Os 15 atributos do card que o filtro e a ordem leem (`CardRow::ATTRIBUTES`, na
 * ordem do motor). */
export const ROW_ATTRS = ['id', 'data-tipo', 'data-porte', 'data-centelha', 'data-terreno', 'data-clima', 'data-caminhos', 'data-artes', 'data-txt', 'data-nome', 'data-en', 'data-pv', 'data-defesa', 'data-ameaca', 'data-semimg'];
/** Os atributos do `<article>` que a comparação pula, por nome:
 * - `data-permalink`, `data-categoria` e `data-besta`, do site atual: nada os lê
 *   (o permalink está desligado no `Base.astro`, e nenhum script da fonte olha a
 *   categoria ou o `data-besta`, um JSON só com o id);
 * - os `data-ord-*` daqui (`CardRanks::ATTRIBUTES`), que o site atual não tem:
 *   um teste do gerador os confere contra o `sort_ranks`. */
export const SKIPPED_ATTRS = ['data-permalink', 'data-categoria', 'data-besta', 'data-ord-nome', 'data-ord-en', 'data-ord-pv', 'data-ord-defesa', 'data-ord-centelha', 'data-ord-ameaca', 'data-ord-desempate'];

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
      // a fatia 4: os 15 atributos do CardRow, em ordem, e os outros que o
      // \`<article>\` tiver fora das listas (nenhum, nos dois lados)
      dados: ${JSON.stringify(ROW_ATTRS)}.map((n) => [n, a.getAttribute(n)]),
      // o \`data-semimg\` diz o mesmo que o selo "Sem imagem" (os dois dependem de
      // haver o arquivo da imagem; o valor não se compara, ver \`printField\`)
      semimg: (a.getAttribute('data-semimg') === '1') === !!a.querySelector('.badge.sem-img'),
      outros: a.getAttributeNames().filter((n) => n !== 'class' && !${JSON.stringify([...ROW_ATTRS, ...SKIPPED_ATTRS])}.includes(n)),
    };
  });
})()`;

/** O topo da página (fatia 4), do HTML gravado: o \`.lead\` e os avisos (que na
 * fonte 0f0c6e3e saíram para a página do guia) e o link do guia, bloco a bloco,
 * e o painel de filtros, controle a controle. */
export const READ_PAGE = `(async () => {
  const html = await (await fetch(location.href)).text();
  const doc = new DOMParser().parseFromString(html, 'text/html');
  const norm = (t) => (t || '').replace(/\\s+/g, ' ').trim();
  const cls = (e) => e.tagName.toLowerCase() + (e.className ? '.' + e.className.trim().split(/ +/).join('.') : '');
  const links = (e) => [...e.querySelectorAll('a[href]:not(.ref)')].map((x) => x.getAttribute('href').replace(/^\\/[^/]+\\//, ''));
  const f = doc.querySelector('main .filtros');
  const opts = (s) => (s ? [...s.options].map((o) => [o.value, norm(o.textContent)]) : null);
  return {
    topo: [...doc.querySelectorAll('main p.lead, main p.guia-link, main .callout')].map((e) => [cls(e), norm(e.textContent), links(e)]),
    filtros: f && {
      classe: f.className,
      controles: [...f.children].map((c) => {
        if (c.tagName === 'FIELDSET') return ['fieldset.' + c.className, norm(c.querySelector('legend')?.textContent), [...c.querySelectorAll('input')].map((i) => [i.type, i.dataset.bf ?? '', i.value, norm(i.parentElement.textContent)])];
        if (c.tagName === 'LABEL') return ['label.' + c.className, norm(c.firstChild?.textContent), [...c.querySelectorAll('input, select, button')].map((x) => [x.tagName.toLowerCase(), x.id || x.dataset.bf || '', x.getAttribute('type') ?? '', x.getAttribute('placeholder') ?? x.title ?? '', opts(x.tagName === 'SELECT' ? x : null) ?? norm(x.textContent)])];
        return [cls(c), c.id, norm(c.textContent), c.getAttribute('type') ?? ''];
      }),
    },
  };
})()`;

/** As marcas do glossário (\`a.ref\`) da página viva (fatia 4): as de fora da
 * lista e as de cada card, em ordem, \`data-ref:texto\`, contando as fichas que
 * ainda estão em \`<template class="besta-adiada">\`. No site atual, o auto-link
 * roda uma vez no idle, sobre o main vivo, depois de as fichas adiadas estarem
 * montadas: o gerador da referência espera por ele. Os cartões do rodapé não
 * entram (o auto-link não entra no \`<template>\`, e \`marcas\` já confere). */
export const READ_REFS = `(() => {
  const list = document.querySelector('.besta-list');
  if (!list) return null;
  const key = (a) => a.dataset.ref + ':' + a.textContent;
  const topo = [...document.querySelectorAll('main a.ref')].filter((a) => !list.contains(a)).map(key);
  const arts = [...list.querySelectorAll('article.besta')];
  for (const t of list.querySelectorAll('template.besta-adiada')) arts.push(...t.content.querySelectorAll('article.besta'));
  const cards = {};
  for (const a of arts) cards[a.id] = [...a.querySelectorAll('a.ref')].map(key);
  return { topo, cards, adiadas: list.querySelectorAll('template.besta-adiada').length };
})()`;

// A cópia inicial do conteúdo trocou, nas notas de revisão do bestiário, o nome de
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

/** Os campos longos da fatia 4 como a referência os guarda: o `data-txt` pela
 * impressão (o resto dos atributos como está), e as marcas pela conta e pela
 * impressão da lista. */
export function printField(key, value) {
  // O `data-semimg` vai sem o valor, como o selo "Sem imagem" (fora desde a
  // fatia 1): ele depende de haver o arquivo da imagem, e até o ADR 0012 a
  // galeria inteira não vinha para cá (R43). O campo `semimg`
  // confere que o atributo e o selo dizem o mesmo.
  if (key === 'dados') return value.map(([n, v]) => [n, n === 'data-semimg' ? null : n === 'data-txt' && v != null ? textPrint(v) : v]);
  if (key === 'refs') return [value.length, textPrint(value.join('|'))];
  return value;
}

/** As diferenças do topo da página (o `.lead`, os avisos, o painel de filtros e as
 * marcas de fora da lista), uma linha por parte. */
export function diffPage(want, got, refs) {
  const out = [];
  const w = want.topo; const g = got?.topo ?? [];
  for (let i = 0; i < Math.max(w.length, g.length); i++) {
    if (JSON.stringify(w[i]) !== JSON.stringify(g[i])) out.push(`o topo, bloco ${i}: ${JSON.stringify(w[i] ?? null).slice(0, 300)} no site atual, ${JSON.stringify(g[i] ?? null).slice(0, 300)} aqui`);
  }
  const wf = want.filtros; const gf = got?.filtros;
  if (JSON.stringify(wf?.classe) !== JSON.stringify(gf?.classe)) out.push(`o painel de filtros: classe ${JSON.stringify(wf?.classe)} no site atual, ${JSON.stringify(gf?.classe)} aqui`);
  const wc = wf?.controles ?? []; const gc = gf?.controles ?? [];
  for (let i = 0; i < Math.max(wc.length, gc.length); i++) {
    if (JSON.stringify(wc[i]) !== JSON.stringify(gc[i])) out.push(`o painel de filtros, controle ${i}: ${JSON.stringify(wc[i] ?? null).slice(0, 400)} no site atual, ${JSON.stringify(gc[i] ?? null).slice(0, 400)} aqui`);
  }
  if (JSON.stringify(want.refs) !== JSON.stringify(refs)) out.push(`as marcas fora da lista: ${want.refs.join(', ')} no site atual, ${(refs ?? []).join(', ')} aqui`);
  return out;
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
    const current = byId.get(w.id);
    if (!current) continue;
    const changes = APPROVED_CREATURES[w.id];
    const g = changes ? structuredClone(current) : current;
    // Repõe os trechos nos blocos antes de calcular suas impressões.
    for (const { question, before, after, top = [] } of changes ?? []) {
      for (const path of top) {
        const keys = path.slice(1).split('/');
        const key = keys.pop();
        const parent = keys.reduce((value, part) => value?.[part], g);
        const text = parent?.[key];
        const inSearch = path === '/dados/8/1';
        const expected = inSearch ? after.toLowerCase() : after;
        const original = inSearch ? before.toLowerCase() : before;
        if (typeof text !== 'string' || text.split(expected).length !== 2) {
          out.push(`${w.id}${path}: esperava o trecho da decisão ${question}`);
          continue;
        }
        parent[key] = text.replace(expected, original);
      }
    }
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
      } else if (k === 'dados' || k === 'refs') {
        const mine = printField(k, g[k] ?? []);
        if (JSON.stringify(w[k]) !== JSON.stringify(mine)) {
          if (k === 'refs') {
            out.push(`${w.id}.refs: ${w[k][0]} marcas no site atual (impressão ${w[k][1]}), ${mine[0]} aqui: ${(g[k] ?? []).join(', ').slice(0, 300)}`);
          } else {
            const at = w[k].findIndex((x, i) => JSON.stringify(x) !== JSON.stringify(mine[i]));
            const raw = (g[k] ?? [])[at];
            out.push(`${w.id}.dados: ${JSON.stringify(w[k][at])} no site atual, ${JSON.stringify(raw?.[0] === 'data-txt' ? [raw[0], (raw[1] ?? '').slice(0, 200) + '...'] : raw)} aqui`);
          }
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
  const fonte = fonteDoDist(dist);
  const base = process.env.BASE || detectBase(resolve(dist));
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  // numa janela própria: numa aba de fundo o requestAnimationFrame para, e as
  // fichas adiadas do site atual não montam
  const page = await browser.newPage({ newWindow: true });
  await page.send('Page.enable');
  // A primeira marca do glossário, vista por um observador posto antes dos
  // scripts da página: quantas fichas ainda estavam adiadas quando ela entrou.
  // A amostra de 500 ms do laço abaixo só vê o que cai nela.
  await page.send('Page.addScriptToEvaluateOnNewDocument', {
    source: "window.__primeiraMarca = null; new MutationObserver((l, o) => { if (document.querySelector('main a.ref')) { window.__primeiraMarca = document.querySelectorAll('template.besta-adiada').length; o.disconnect(); } }).observe(document, { childList: true, subtree: true });",
  });
  await page.goto(`${server.origin}${base}bestiario/`);
  const cards = await page.eval(READ_TOP);
  const top = await page.eval(READ_PAGE);
  // As marcas: espera o auto-link do site atual (no idle, depois de montadas as
  // fichas adiadas) e a conta parar de mudar por 2 s.
  let refs = null;
  let last = -1;
  let still = 0;
  for (let i = 0; i < 120 && still < 4; i++) {
    await new Promise((ok) => setTimeout(ok, 500));
    refs = await page.eval(READ_REFS);
    const n = refs.topo.length + Object.values(refs.cards).reduce((s, l) => s + l.length, 0);
    // O HTML do site atual não tem marca nenhuma: marca com ficha ainda adiada
    // é o auto-link que rodou antes de a montagem acabar, e a referência sairia
    // parcial (as adiadas sem marca). Não grava.
    if (refs.adiadas > 0 && n > 0) {
      await browser.close();
      await server.close();
      console.error(`FALHA o auto-link rodou antes da montagem (${n} marcas com ${refs.adiadas} fichas ainda adiadas); o arquivo não foi gravado`);
      process.exit(1);
    }
    still = refs.adiadas === 0 && n > 0 && n === last ? still + 1 : 0;
    last = n;
  }
  const firstMark = await page.eval('window.__primeiraMarca');
  await browser.close();
  await server.close();
  if (firstMark > 0) {
    console.error(`FALHA o auto-link rodou antes da montagem (a primeira marca entrou com ${firstMark} fichas ainda adiadas); o arquivo não foi gravado`);
    process.exit(1);
  }
  if (!cards?.length) throw new Error('sem cards na página');
  if (still < 4) throw new Error(`as marcas do site atual não pararam de mudar (${refs?.adiadas} fichas ainda adiadas: o script da página rodou? confira o BASE, ${base})`);
  for (const c of cards) c.refs = refs.cards[c.id] ?? [];
  let neutral;
  let pagina;
  try {
    neutral = neutralizeCards(cards);
    [pagina] = neutralizeCards([{ id: 'topo da página', ...top, refs: refs.topo }]);
    delete pagina.id;
  } catch (e) {
    console.error(`FALHA ${e.message}; o arquivo não foi gravado`);
    process.exit(1);
  }
  for (const c of neutral) {
    c.painel = panelPrint(c.painel);
    c.formas = printBlocks('formas', c.formas);
    c.cartoes = printBlocks('cartoes', c.cartoes);
    c.dados = printField('dados', c.dados);
    c.refs = printField('refs', c.refs);
  }
  writeFileSync('tools/site/bestiary-top.json', JSON.stringify({
    note: 'O bestiário do site atual: o topo da página (o .lead e os avisos até a fonte 30d35272, o link do guia desde a 0f0c6e3e, e o painel de filtros, do HTML gravado, e as marcas do glossário de fora da lista, da página viva) e o card de cada criatura (BestaCard.astro), do HTML gravado, na ordem da página, com os atributos que o filtro e a ordem leem e as marcas do glossário da página viva (depois do auto-link). Os nomes de papel das notas vão trocados por revisão, como na cópia do conteúdo (ADR 0005); do painel, do data-txt e das marcas, só a impressão. Gerado por tools/site/bestiary-top.mjs a partir do dist do site atual.',
    fonte,
    pagina,
    count: neutral.length,
    cards: neutral,
  }, null, 0) + '\n');
  console.log(`${cards.length} cards`);
}
