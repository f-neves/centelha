// O roteiro do visor da arte, do cartão flutuante e do voltar ao topo do
// bestiário (fatia 7, tarefa 054): cliques de verdade (o mouse do navegador),
// o `Esc` e a rolagem, com o estado da página depois de cada passo.
//
// Rodado no site atual, grava a referência:
//   BASE=/centelha-rpg/ node tools/site/bestiary-viewer.mjs <dist do site atual> [arquivo]
// (o arquivo padrão é `tools/site/bestiary-viewer.json`). A P2
// (`checkBestiaryViewer`, em `hydration.mjs`) roda o mesmo roteiro na página
// em Rust e compara passo a passo.
//
// Até o ADR 0012, o conteúdo do repositório em Rust não tinha quase nenhuma
// imagem da galeria (só as de 5 criaturas; agora vem inteira): nas
// outras, o card mostra a `imagens[0]` da criatura, e a imagem do visor e a
// do cartão são outras. Por isso cada passo grava também a imagem do card
// (`cardArt`, `cardFull`); onde ela é outra nos dois sites, a comparação pula
// a imagem e o `alt` (o resto, nome, legenda, moldura, texto, se compara).
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';
import { fonteDoDist } from './fonte.mjs';

/** As criaturas do visor: as três sem carrossel com a mesma imagem nos dois
 * sites (a do índice com legenda, deitada, e duas da `imagens[0]`, sem), e
 * três em que a imagem é outra, das quais só nome, legenda e moldura se
 * comparam (aqui, uma deitada, uma em pé e uma quadrada). */
export const VIEWER_IDS = ['aboleth', 'cao-de-guerra-nessiano', 'lamia', 'aguia-gigante', 'medusa', 'corvo'];

/** As criaturas do cartão: quatro com a imagem igual nos dois sites, três
 * com Forma (arconte-cao, lobisomem e dragao-dourado-adulto), e as que não têm Poderes ou Informações (o botão que falta fica
 * registrado). Desde a cópia 0f0c6e3e, também uma com o selo "sem regra ainda"
 * (bodak) e um dos elementais novos (elemental-do-fogo-grande). */
export const CARD_IDS = ['aasimar', 'aboleth', 'arconte-cao', 'lamia', 'cao-de-guerra-nessiano', 'lobisomem', 'djinn', 'dragao-dourado-adulto', 'goblin', 'plesiossauro', 'aguia-real', 'bodak', 'elemental-do-fogo-grande'];

/** Os três botões do cartão, pelo seletor e pelo nome do passo. */
export const CARD_BUTTONS = [
  ['mech', '.besta-foot .besta-info.besta-mech'],
  ['treino', '.besta-foot .besta-info.besta-treino'],
  ['lore', '.besta-foot .besta-info:not(.besta-mech):not(.besta-treino):not(.besta-editar):not(.besta-mesa)'],
];

const SETTLED = `new Promise((ok) => { const t0 = performance.now(); const go = () => { if ((!document.querySelector('template.besta-adiada') && document.querySelector('.bf-count')?.textContent) || performance.now() - t0 > 20000) requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(true), 50))); else setTimeout(go, 50); }; go(); })`;
const AFTER = 'new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(true), 20))))';

/** O caminho de uma URL sem a origem e sem a base (`/centelha-rpg/` ou
 * `/centelha/`), para comparar os dois sites. */
const REL = `(u) => { if (!u) return u; try { u = new URL(u, location.href).pathname; } catch { return u; } return u.replace(/^\\/centelha(-rpg)?\\//, '/'); }`;

/** Quem tem o foco, numa linha: a tag, a classe principal e, dentro de uma
 * ficha, o id dela. */
const FOCUS = `(() => { const e = document.activeElement; if (!e || e === document.body) return 'body'; const card = e.closest('.besta'); return e.tagName.toLowerCase() + (e.className && typeof e.className === 'string' ? '.' + e.className.trim().split(/\\s+/).join('.') : '') + (card ? '@' + card.id : '') + (e.closest('#infobox') ? '@infobox' : '') + (e.closest('#lightbox') ? '@lightbox' : ''); })()`;

/** O estado do visor: aberto, a imagem (caminho), o `alt`, a legenda, a
 * moldura e a imagem (tamanho na tela, se cabem na janela, se a imagem cabe
 * inteira na moldura e mantém a proporção), o `overflow` do corpo, o foco e a
 * imagem da ficha. */
export const READ_VIEWER = (id) => `(() => {
  const rel = ${REL};
  const lb = document.getElementById('lightbox');
  const img = document.getElementById('lb-img');
  const fr = document.querySelector('#lightbox .lb-moldura');
  const card = document.getElementById(${JSON.stringify(id)});
  const ci = card?.querySelector('.arte img');
  const r = (e) => { const b = e.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height }; };
  // \`div\` no site atual, \`<dialog>\` aqui (tarefa 058)
  const open = !!lb && (lb.tagName === 'DIALOG' ? lb.open : !lb.hidden && getComputedStyle(lb).display !== 'none');
  let frame = null;
  if (open && img && fr) {
    const a = r(img); const f = r(fr); const W = innerWidth; const H = innerHeight;
    const nat = img.naturalWidth && img.naturalHeight ? img.naturalWidth / img.naturalHeight : null;
    // com object-fit: contain a imagem desenhada cabe na caixa do img; a
    // caixa tem de caber na moldura e a moldura na janela
    const inside = (p, q) => p.x >= q.x - 0.5 && p.y >= q.y - 0.5 && p.x + p.w <= q.x + q.w + 0.5 && p.y + p.h <= q.y + q.h + 0.5;
    frame = {
      img: [Math.round(a.w), Math.round(a.h)], frame: [Math.round(f.w), Math.round(f.h)],
      fit: getComputedStyle(img).objectFit,
      ratio: nat && a.h ? Math.abs(a.w / a.h - nat) < 0.02 : null,
      inFrame: inside(a, f), inWindow: inside(f, { x: 0, y: 0, w: W, h: H }),
    };
  }
  const cr = card?.getBoundingClientRect();
  return {
    open, src: open ? rel(img.getAttribute('src')) : null, alt: open ? img.alt : null,
    caption: open ? document.getElementById('lb-cap')?.textContent : null, frame,
    overflow: document.body.style.overflow, focus: ${FOCUS},
    cardInView: cr ? cr.bottom > 0 && cr.top < innerHeight : null,
    cardFull: rel(ci?.dataset.full ?? null), cardArt: rel(ci?.getAttribute('src') ?? null),
  };
})()`;

/** O estado do cartão: aberto (o `div` sem `hidden` no site atual, o
 * `<dialog open>` aqui), o nome, o subtítulo, a arte (caminho, `alt`,
 * escondida), o texto do corpo, o `overflow` do corpo, o foco e a arte da
 * ficha. */
export const READ_CARD = (id) => `(() => {
  const rel = ${REL};
  const ib = document.getElementById('infobox');
  const open = !!ib && (ib.tagName === 'DIALOG' ? ib.open : !ib.hidden);
  const art = document.getElementById('ib-art');
  const body = document.getElementById('ib-body');
  const ci = document.getElementById(${JSON.stringify(id)})?.querySelector('.arte img');
  return {
    open,
    name: open ? document.getElementById('ib-nome')?.textContent : null,
    sub: open ? document.getElementById('ib-sub')?.textContent : null,
    art: open ? [art.hidden ? null : rel(art.getAttribute('src')), art.alt, art.hidden] : null,
    body: open ? body.innerText.replace(/\\s+/g, ' ').trim() : null,
    children: body ? body.children.length : null,
    overflow: document.body.style.overflow, focus: ${FOCUS},
    cardArt: rel(ci?.getAttribute('src') ?? null),
  };
})()`;

/** O voltar ao topo: escondido, com a classe `show`, e a rolagem. */
const READ_TOP = `(() => { const b = document.getElementById('ao-topo'); return { hidden: b ? b.hidden : null, show: b ? b.classList.contains('show') : null, y: Math.round(scrollY) }; })()`;

/** Rola um elemento para o meio da tela, sem animação, espera o lugar dele
 * parar (as imagens que chegam acima dele empurram a página) e clica no
 * centro com o mouse do navegador. Devolve `true` se o clique caiu nele; falso
 * se ele não existe; ou o que cobre o ponto, ou onde o clique caiu. */
export async function clickAt(page, selector) {
  // O site atual às vezes anda entre a medida e o clique (as fichas com
  // `content-visibility` ganham a altura de verdade ao entrar na tela): o
  // clique cai noutro lugar. Aí fecha o que ele tenha aberto (Esc) e tenta de
  // novo, até três vezes; o resultado é o da última. Coberto também tenta de
  // novo, sem o Esc: o que cobre pode estar só de passagem (a página se
  // rearruma depois de a janela mudar de tamanho).
  let r;
  for (let i = 0; i < 3; i++) {
    r = await clickOnce(page, selector);
    if (r === true || r === false) return r;
    if (process.env.P2_CLICK_LOG) console.log(`clique em ${selector}, tentativa ${i + 1}: ${r}`);
    if (!r.startsWith('coberto')) await press(page, 'Escape', 'Escape', 27);
  }
  return r;
}

async function clickOnce(page, selector) {
  const sel = JSON.stringify(selector);
  const rect = await page.eval(`new Promise((ok) => {
    const e = document.querySelector(${sel}); if (!e) return ok(null);
    const b0 = e.getBoundingClientRect();
    if (b0.top < 0 || b0.bottom > innerHeight) e.scrollIntoView({ block: 'center', behavior: 'instant' });
    let last = ''; let same = 0; const t0 = performance.now();
    const go = () => {
      const b = e.getBoundingClientRect(); const k = [b.x, b.y, b.width, b.height].map(Math.round).join();
      same = k === last ? same + 1 : 0; last = k;
      if (same < 2 && performance.now() - t0 < 4000) { if (same === 0 && (b.top < 0 || b.bottom > innerHeight)) e.scrollIntoView({ block: 'center', behavior: 'instant' }); return requestAnimationFrame(go); }
      const x = b.x + b.width / 2; const y = b.y + b.height / 2; const h = document.elementFromPoint(x, y);
      if (!(h && (h === e || e.contains(h)))) return ok({ cover: h ? h.outerHTML.slice(0, 120) : 'nada' });
      window.__hit = null;
      document.addEventListener('mousedown', (ev) => { window.__hit = e.contains(ev.target) ? true : (ev.target.outerHTML || '').slice(0, 120); }, { capture: true, once: true });
      ok({ x, y });
    };
    go();
  })`);
  if (!rect || rect.cover) return rect?.cover ? `coberto por ${rect.cover}` : false;
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x: rect.x, y: rect.y, button: 'left', clickCount: 1 });
  }
  const hit = await page.eval(`${AFTER}.then(() => window.__hit)`);
  return hit === true ? true : `caiu em ${hit}`;
}

export async function press(page, key, code, keyCode, shift = false) {
  for (const type of ['keyDown', 'keyUp']) {
    await page.send('Input.dispatchKeyEvent', { type, key, code, windowsVirtualKeyCode: keyCode, modifiers: shift ? 8 : 0 });
  }
  await page.eval(AFTER);
}

const escape = (page) => press(page, 'Escape', 'Escape', 27);

/** Rola até `y` e espera a página reagir, por condição e não por tempo: o
 * evento `scroll` (a ilha ouve o mesmo, e antes), dois quadros (o `show` entra
 * num `requestAnimationFrame`), o fim das transições do botão e mais dois
 * quadros (o `transitionend`, que devolve o `hidden`, sai no quadro seguinte
 * ao fim). Teto de 5 s, para não travar se nada acontecer. */
export const SCROLL_TO = (y) => `new Promise((ok) => {
  const b = document.getElementById('ao-topo'); const t0 = performance.now();
  const frames = (f) => requestAnimationFrame(() => requestAnimationFrame(f));
  const settle = () => frames(function go() { if (!b || !b.getAnimations().length || performance.now() - t0 > 5000) frames(() => ok(Math.round(scrollY))); else requestAnimationFrame(go); });
  if (Math.round(scrollY) === ${y}) return settle();
  addEventListener('scroll', settle, { once: true });
  scrollTo({ top: ${y}, behavior: 'instant' });
})`;

/** As partes do roteiro, na ordem: o visor, o cartão e o voltar ao topo. */
/** As criaturas de cada parte do cartão: a primeira metade de `CARD_IDS` (com o
 * ✕ e o fundo) e a segunda. Em depuração, o cartão inteiro numa entrada só da
 * P2 passou de 60 s (73,5 s no CI da tarefa 055, com 13 criaturas). */
const CARD_HALF = Math.ceil(CARD_IDS.length / 2);
export const CARD_PARTS = { 'cartão': CARD_IDS.slice(0, CARD_HALF), 'cartão 2': CARD_IDS.slice(CARD_HALF) };

export const PARTS = ['visor', 'cartão', 'cartão 2', 'topo'];

/** O roteiro, na página `page` já aberta no bestiário (1280 x 900), só com
 * as partes pedidas (`PARTS`; o nome de cada passo começa pelo da parte).
 * Devolve os passos: `{ step, state }`. */
export async function runViewer(page, parts = PARTS) {
  await page.eval(SETTLED);
  const steps = [];
  // com P2_CLICK_LOG, o tempo de cada passo (desde o anterior)
  let t = Date.now();
  const add = (step, state) => {
    steps.push({ step, state });
    if (process.env.P2_CLICK_LOG) { console.log(`passo "${step}": ${Date.now() - t} ms`); t = Date.now(); }
  };
  if (parts.includes('visor')) await runLightbox(page, add);
  const cardIds = ['cartão', 'cartão 2'].filter((p) => parts.includes(p)).flatMap((p) => CARD_PARTS[p]);
  if (cardIds.length) await runCard(page, add, cardIds, parts.includes('cartão'));
  if (parts.includes('topo')) await runTop(page, add);
  return steps;
}

/** A parte de um passo: o começo do nome, e no cartão, a metade da criatura. */
function partOf(step) {
  const part = step.split(/[ :]/)[0];
  if (part !== 'cartão') return part;
  const id = step.slice('cartão '.length).split(/[ :]/)[0];
  return CARD_PARTS['cartão 2'].includes(id) ? 'cartão 2' : 'cartão';
}

/** Os passos de `steps` das partes pedidas (para comparar uma parte só). */
export const stepsOf = (steps, parts) => steps.filter((s) => parts.includes(partOf(s.step)));

// o visor: abre pela arte, fecha no Esc; abre de novo, fecha no ✕ e no fundo
async function runLightbox(page, add) {
  for (const id of VIEWER_IDS) {
    const sel = `#${id} .arte img`;
    const clicked = await clickAt(page, sel);
    add(`visor ${id}: clique na arte`, { clicked, ...(await page.eval(READ_VIEWER(id))) });
    await escape(page);
    add(`visor ${id}: Esc`, await page.eval(READ_VIEWER(id)));
  }
  const first = VIEWER_IDS[0];
  await clickAt(page, `#${first} .arte img`);
  add(`visor ${first}: clique no ✕`, { clicked: await clickAt(page, '#lightbox .lb-fechar'), ...(await page.eval(READ_VIEWER(first))) });
  await clickAt(page, `#${first} .arte img`);
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x: 8, y: 450, button: 'left', clickCount: 1 });
  }
  await page.eval(AFTER);
  add(`visor ${first}: clique no fundo`, await page.eval(READ_VIEWER(first)));
  // o clique na legenda (fora da imagem): fecha desde 16/12/2026 (antes, não fechava)
  await clickAt(page, `#${first} .arte img`);
  await clickAt(page, '#lightbox figcaption');
  add(`visor ${first}: clique na legenda`, await page.eval(READ_VIEWER(first)));
  await escape(page);
}

// o cartão: os três botões de cada criatura de `ids`, fechando no Esc; com
// `close`, também o ✕ e o fundo
async function runCard(page, add, ids, close) {
  for (const id of ids) {
    for (const [name, button] of CARD_BUTTONS) {
      const sel = `#${id} ${button}`;
      const exists = await page.eval(`!!document.querySelector(${JSON.stringify(sel)})`);
      if (!exists) { add(`cartão ${id} ${name}`, { absent: true }); continue; }
      const clicked = await clickAt(page, sel);
      add(`cartão ${id} ${name}`, { clicked, ...(await page.eval(READ_CARD(id))) });
      await escape(page);
      const s = await page.eval(READ_CARD(id));
      add(`cartão ${id} ${name}: Esc`, { open: s.open, children: s.children, overflow: s.overflow });
    }
  }
  if (!close) return;
  // fecha no ✕ e no fundo
  const id = CARD_IDS[0];
  await clickAt(page, `#${id} ${CARD_BUTTONS[0][1]}`);
  add(`cartão ${id}: clique no ✕`, { clicked: await clickAt(page, '#infobox .ib-fechar'), open: (await page.eval(READ_CARD(id))).open });
  await clickAt(page, `#${id} ${CARD_BUTTONS[0][1]}`);
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x: 8, y: 450, button: 'left', clickCount: 1 });
  }
  await page.eval(AFTER);
  add(`cartão ${id}: clique no fundo`, { open: (await page.eval(READ_CARD(id))).open });
}

// o voltar ao topo: escondido até 600 px, à vista depois; o clique rola ao alto
async function runTop(page, add) {
  for (const y of [0, 500, 601, 700, 300, 0]) {
    await page.eval(SCROLL_TO(y));
    add(`topo: rolagem ${y}`, await page.eval(READ_TOP));
  }
  await page.eval(SCROLL_TO(3000));
  const clicked = await clickAt(page, '#ao-topo');
  // a rolagem suave até 0, e o botão some no fim dela
  await page.eval("new Promise((ok) => { const t0 = performance.now(); const b = document.getElementById('ao-topo'); const frames = (f) => requestAnimationFrame(() => requestAnimationFrame(f)); (function go() { if ((scrollY === 0 && !b.getAnimations().length) || performance.now() - t0 > 6000) frames(() => ok(true)); else requestAnimationFrame(go); })(); })");
  add('topo: clique', { clicked, ...(await page.eval(READ_TOP)) });
}

/** As diferenças entre a referência e a página, por passo. Onde a imagem da
 * ficha é outra nos dois sites (o conteúdo), a imagem e o `alt` não se
 * comparam. `skip`: chaves que não se comparam (com o motivo, no chamador). */
export function diffViewer(want, got, { skip = [] } = {}) {
  const out = [];
  let contentSkips = 0;
  // Diferença de propósito (tarefa 058): com o visor fechado, o foco fica na
  // lupa do card (no site atual, a criatura de uma imagem só não tem lupa, e
  // o foco ia para o \`body\`). \`focusOnLens\` conta os passos.
  let focusOnLens = 0;
  // E com o visor aberto (um diálogo modal), o foco fica dentro dele (no site
  // atual, aberto pelo clique, ficava no `body`). `focusInDialog` conta.
  let focusInDialog = 0;
  if (want.length !== got.length) out.push(`${got.length} passos em vez de ${want.length}`);
  for (let i = 0; i < Math.min(want.length, got.length); i++) {
    const w = want[i].state;
    const g = got[i].state;
    const at = `passo "${want[i].step}"`;
    if (want[i].step !== got[i].step) { out.push(`passo ${i}: "${got[i].step}" em vez de "${want[i].step}"`); break; }
    // Pedido do autor de 16/12/2026 (PR 368): o clique fora da imagem fecha o
    // visor, a legenda também. No site anterior a legenda o deixava aberto.
    if (/: clique na legenda$/.test(want[i].step)) {
      if (g.open !== false || g.overflow !== '') out.push(`${at}: o clique na legenda não fechou o visor (open ${JSON.stringify(g.open)}, overflow ${JSON.stringify(g.overflow)})`);
      continue;
    }
    const otherArt = ('cardArt' in w && w.cardArt !== g.cardArt) || ('cardFull' in w && w.cardFull !== g.cardFull);
    if (otherArt) {
      contentSkips++;
      // a imagem é outra nos dois sites, mas tem de ser a do próprio card: o
      // visor mostra o `data-full` dele, e o cartão, a arte dele
      if (w.src != null && g.src !== g.cardFull) out.push(`${at}: o visor mostra ${JSON.stringify(g.src)}, e o data-full do card é ${JSON.stringify(g.cardFull)}`);
      if (w.art && (!g.art || g.art[0] !== g.cardArt)) out.push(`${at}: o cartão mostra ${JSON.stringify(g.art?.[0])}, e a arte do card é ${JSON.stringify(g.cardArt)}`);
    }
    for (const k of Object.keys(w)) {
      if (skip.includes(k) || k === 'cardArt' || k === 'cardFull') continue;
      if (k === 'focus' && 'cardFull' in w && g.open === false && w.focus !== g.focus) {
        focusOnLens++;
        if (!/^button\.arte-lupa@/.test(g.focus)) out.push(`${at}: com o visor fechado, o foco em ${JSON.stringify(g.focus)}, e não na lupa do card`);
        continue;
      }
      // com o visor aberto, o foco fica dentro dele em todo passo
      if (k === 'focus' && g.open === true) {
        if (w.focus !== g.focus) focusInDialog++;
        // o visor da arte (#lightbox) ou o cartão da criatura (#infobox)
        if (typeof g.focus !== 'string' || !/@(lightbox|infobox)$/.test(g.focus)) out.push(`${at}: com o visor aberto, o foco em ${JSON.stringify(g.focus)}, e não dentro dele`);
        continue;
      }
      // O visor grande (pedido do autor de 16/12/2026, PR 368): a imagem ocupa
      // quase a tela, então o tamanho da moldura e da imagem é outro que o do
      // site anterior. Continua valendo o resto: contain, a proporção, a imagem
      // dentro da moldura e a moldura dentro da janela.
      if (!otherArt && k === 'frame' && w.frame && g.frame) {
        for (const f of ['fit', 'inFrame', 'inWindow', 'ratio']) if (w.frame[f] !== g.frame[f]) out.push(`${at}: moldura.${f} ${JSON.stringify(g.frame[f])} em vez de ${JSON.stringify(w.frame[f])}`);
        continue;
      }
      if (otherArt && ['src', 'alt', 'art', 'frame'].includes(k)) {
        // a imagem é outra: da moldura, só o que não depende dela
        if (k === 'frame' && w.frame && g.frame) {
          for (const f of ['fit', 'inFrame', 'inWindow', 'ratio']) if (w.frame[f] !== g.frame[f]) out.push(`${at}: moldura.${f} ${JSON.stringify(g.frame[f])} em vez de ${JSON.stringify(w.frame[f])}`);
        } else if (k === 'art' && w.art && g.art) {
          if (w.art[1] !== g.art[1] || w.art[2] !== g.art[2]) out.push(`${at}: arte ${JSON.stringify(g.art)} em vez de ${JSON.stringify(w.art)}`);
        } else if (JSON.stringify(w[k] === null) !== JSON.stringify(g[k] === null)) out.push(`${at}: ${k} ${JSON.stringify(g[k])} em vez de ${JSON.stringify(w[k])}`);
        continue;
      }
      if (JSON.stringify(w[k]) !== JSON.stringify(g[k])) out.push(`${at}: ${k} ${JSON.stringify(g[k])} em vez de ${JSON.stringify(w[k])}`);
    }
  }
  return { diffs: out, contentSkips, focusOnLens, focusInDialog };
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1'))) {
  const [dist, file = 'tools/site/bestiary-viewer.json'] = process.argv.slice(2);
  if (!dist) throw new Error('uso: node tools/site/bestiary-viewer.mjs <dist> [arquivo]');
  const fonte = fonteDoDist(dist);
  const base = process.env.BASE || detectBase(resolve(dist));
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  const page = await browser.newPage({ newWindow: true });
  await page.send('Page.enable');
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await page.goto(`${server.origin}${base}bestiario/`);
  const steps = await runViewer(page);
  await browser.close();
  await server.close();
  writeFileSync(file, JSON.stringify({
    note: 'O roteiro do visor, do cartão flutuante e do voltar ao topo do bestiário no site atual: o estado da página depois de cada passo. Gerado por tools/site/bestiary-viewer.mjs a partir do dist do site atual.',
    fonte,
    steps,
  }, null, 0) + '\n');
  console.log(`${steps.length} passos`);
}
