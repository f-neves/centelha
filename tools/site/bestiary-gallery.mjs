// O roteiro do carrossel das imagens e do andar entre criaturas do bestiário
// (fatia 8, tarefa 056): cliques do mouse do navegador, o teclado e o toque,
// com o estado da página depois de cada passo.
//
// Rodado no site atual, grava a referência:
//   BASE=/centelha-rpg/ node tools/site/bestiary-gallery.mjs <dist do site atual> [arquivo]
// (o arquivo padrão é `tools/site/bestiary-gallery.json`). A P2
// (`checkBestiaryGallery`, em `hydration.mjs`) roda o mesmo roteiro na página
// em Rust e compara passo a passo.
//
// Até o ADR 0012, o conteúdo do repositório em Rust só trazia as imagens da
// galeria de uma amostra de criaturas (R43), e só elas tinham carrossel aqui
// (`GALLERY_IDS`). Desde então a galeria vem inteira; a tolerância abaixo
// ficou e quase não age mais. No andar entre criaturas, a vizinha pode ser uma
// delas: lá abre o carrossel, aqui o visor. Por isso cada passo grava também
// se a ficha aberta tem carrossel (`hasGallery`); onde isso é diferente nos
// dois sites, a comparação fica com o nome, os botões de andar e o `overflow`.
//
// Nenhuma criatura da amostra passa de 8 imagens, então "Ver todas" e a grade
// não apareceriam: a parte `todas` troca, nos dois sites, o `data-galeria` do
// aasimar por um de 10 imagens (as quatro dele repetidas, duas sem legenda)
// antes de abrir.
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';
import { fonteDoDist } from './fonte.mjs';
import { clickAt, press } from './bestiary-viewer.mjs';

/** As criaturas com carrossel nos dois sites (a amostra do `content/`). */
export const GALLERY_IDS = ['aasimar', 'arconte-cao', 'arqueiro', 'zumbi-humano'];

/** As partes do roteiro: o carrossel em cada criatura e o toque; o andar
 * entre criaturas (com filtro e com outra ordem) e "Ver todas". */
export const PARTS = ['carrossel', 'toque', 'andar', 'todas'];

const SETTLED = `new Promise((ok) => { const t0 = performance.now(); const go = () => { if ((!document.querySelector('template.besta-adiada') && document.querySelector('.bf-count')?.textContent) || performance.now() - t0 > 20000) requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(true), 50))); else setTimeout(go, 50); }; go(); })`;
const AFTER = 'new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(true), 20))))';

const REL = `(u) => { if (!u) return u; try { u = new URL(u, location.href).pathname; } catch { return u; } return u.replace(/^\\/centelha(-rpg)?\\//, '/'); }`;

/** Quem tem o foco: a tag, as classes, o id e, dentro de uma ficha, a ficha;
 * dentro do carrossel ou do visor, qual. */
const FOCUS = `(() => { const e = document.activeElement; if (!e || e === document.body) return 'body'; const card = e.closest('.besta'); return e.tagName.toLowerCase() + (e.id ? '#' + e.id : '') + (e.className && typeof e.className === 'string' ? '.' + e.className.trim().split(/\\s+/).join('.') : '') + (card ? '@' + card.id : '') + (e.closest('#galeria') ? '@galeria' : '') + (e.closest('#lightbox') ? '@lightbox' : ''); })()`;

/** O estado do carrossel e do visor: o que está aberto, a imagem, a
 * contagem, as miniaturas, "Ver todas" e a grade, os botões de andar (desligado,
 * o nome da vizinha, `aria-label`, `title`), a moldura (a imagem inteira, no
 * quadro 3:2), o `overflow` do corpo, o foco e a ficha aberta. */
export const READ = `(() => {
  const rel = ${REL};
  const $ = (id) => document.getElementById(id);
  // o carrossel e o visor: \`div\` no site atual, \`<dialog>\` aqui (tarefa 058)
  const shown = (e) => !!e && (e.tagName === 'DIALOG' ? e.open : !e.hidden && getComputedStyle(e).display !== 'none');
  const g = $('galeria'); const lb = $('lightbox');
  const open = shown(g); const lbOpen = shown(lb);
  const nav = (p) => ['ant', 'prox'].map((k) => { const b = $(p + '-crt-' + k); return b ? [b.disabled, b.querySelector('.crt-nome')?.textContent ?? null, b.getAttribute('aria-label'), b.title] : null; });
  const r = (e) => { const b = e.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height }; };
  const inside = (p, q) => p.x >= q.x - 0.5 && p.y >= q.y - 0.5 && p.x + p.w <= q.x + q.w + 0.5 && p.y + p.h <= q.y + q.h + 0.5;
  let frame = null;
  if (open && !$('gal-corpo').hidden) {
    const q = r($('gal-quadro')); const i = r($('gal-img'));
    frame = { fit: getComputedStyle($('gal-img')).objectFit, ratio: q.h ? Math.abs(q.w / q.h - 1.5) < 0.02 : null, inFrame: inside(i, q), inWindow: inside(q, { x: 0, y: 0, w: innerWidth, h: innerHeight }) };
  }
  const name = open ? $('gal-nome').textContent : lbOpen ? $('lb-cap').textContent : null;
  const art = name == null ? null : [...document.querySelectorAll('.besta .arte img[data-full]')].find((i) => i.dataset.nome === name);
  return {
    open, name,
    src: open ? rel($('gal-img').getAttribute('src')) : null, alt: open ? $('gal-img').alt : null,
    count: open ? $('gal-cont').textContent : null,
    minis: open ? [...$('gal-minis').querySelectorAll('.gal-mini')].map((b) => [rel(b.querySelector('img')?.getAttribute('src')), b.classList.contains('atual'), b.getAttribute('aria-current'), b.getAttribute('aria-label')]) : null,
    todas: open ? [$('gal-todas').hidden, $('gal-todas').textContent] : null,
    grade: open && !$('gal-grade').hidden ? [...$('gal-grade').querySelectorAll('.gal-celula')].map((c) => [rel(c.querySelector('img')?.getAttribute('src')), c.getAttribute('aria-label')]) : null,
    voltar: open ? $('gal-voltar').hidden : null, corpo: open ? $('gal-corpo').hidden : null,
    frame, nav: open ? nav('gal') : lbOpen ? nav('lb') : null,
    lb: lbOpen ? [rel($('lb-img').getAttribute('src')), $('lb-img').alt, $('lb-cap').textContent] : null,
    overflow: document.body.style.overflow, focus: ${FOCUS},
    card: art ? art.closest('.besta')?.id ?? null : null, hasGallery: art ? !!art.dataset.galeria : null, full: art ? rel(art.dataset.full) : null,
  };
})()`;

const escape = (page) => press(page, 'Escape', 'Escape', 27);
const arrow = (page, right, shift = false) => press(page, right ? 'ArrowRight' : 'ArrowLeft', right ? 'ArrowRight' : 'ArrowLeft', right ? 39 : 37, shift);

/** O botão de andar do visor que está aberto. */
const NAV_BUTTON = (next) => `#galeria:is(dialog[open], div:not([hidden])) #gal-crt-${next ? 'prox' : 'ant'}, #lightbox:is(dialog[open], div:not([hidden])) #lb-crt-${next ? 'prox' : 'ant'}`;

/** Um clique no ponto (x, y) com o mouse do navegador. */
async function clickPoint(page, x, y) {
  for (const type of ['mousePressed', 'mouseReleased']) {
    await page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
  }
  await page.eval(AFTER);
}

/** A primeira e a última ficha à vista que têm arte, na ordem da página. */
const ENDS = `(() => { const v = [...document.querySelectorAll('.besta-list .besta')].filter((c) => c.style.display !== 'none' && c.querySelector('.arte img[data-full]')); return v.length ? [v[0].id, v[v.length - 1].id, v.length] : null; })()`;

/** O `data-galeria` de 10 imagens para o aasimar (a parte `todas`). */
const TEN = `(() => {
  const img = document.querySelector('#aasimar .arte img[data-galeria]'); if (!img) return false;
  const d = JSON.parse(img.dataset.galeria);
  const it = d.itens;
  d.itens = [...it, ...it, [it[0][0], it[0][1], '', null], [it[1][0], it[1][1], '', null]];
  d.total = d.itens.length;
  img.dataset.galeria = JSON.stringify(d);
  return d.total;
})()`;

/** O roteiro, na página já aberta no bestiário (1280 x 900), só com as partes
 * pedidas (`PARTS`; o nome de cada passo começa pelo da parte). */
export async function runGallery(page, parts = PARTS) {
  await page.eval(SETTLED);
  const steps = [];
  let t = Date.now();
  const add = async (step, extra = {}) => {
    steps.push({ step, state: { ...extra, ...(await page.eval(READ)) } });
    if (process.env.P2_CLICK_LOG) { console.log(`passo "${step}": ${Date.now() - t} ms`); t = Date.now(); }
  };
  if (parts.includes('carrossel')) await runCarousel(page, add);
  if (parts.includes('toque')) await runTouch(page, add);
  if (parts.includes('andar')) await runWalk(page, add);
  if (parts.includes('todas')) await runAll(page, add);
  return steps;
}

export const stepsOf = (steps, parts) => steps.filter((s) => parts.includes(s.step.split(/[ :]/)[0]));

// o carrossel de cada criatura da amostra: as setas da tela e do teclado, uma
// miniatura e o Esc; no aasimar, também a lupa, o ✕, o fundo, a imagem que
// abre o visor por cima, o Esc na ordem (visor, depois carrossel) e o Tab
async function runCarousel(page, add) {
  for (const id of GALLERY_IDS) {
    const at = `carrossel ${id}`;
    await add(`${at}: clique na arte`, { clicked: await clickAt(page, `#${id} .arte img`) });
    await add(`${at}: próxima`, { clicked: await clickAt(page, '#gal-prox') });
    await arrow(page, true);
    await add(`${at}: seta →`);
    await arrow(page, false);
    await arrow(page, false);
    await add(`${at}: seta ← duas vezes`);
    await add(`${at}: anterior`, { clicked: await clickAt(page, '#gal-ant') });
    await add(`${at}: miniatura 2`, { clicked: await clickAt(page, '#gal-minis .gal-mini:nth-child(2)') });
    await escape(page);
    await add(`${at}: Esc`);
  }
  const at = 'carrossel aasimar';
  await add(`${at}: lupa`, { clicked: await clickAt(page, '#aasimar .arte-lupa') });
  await add(`${at}: ✕`, { clicked: await clickAt(page, '#gal-fechar') });
  await clickAt(page, '#aasimar .arte-lupa');
  await clickPoint(page, 6, 450);
  await add(`${at}: fundo`);
  await clickAt(page, '#aasimar .arte-lupa');
  await add(`${at}: clique na imagem`, { clicked: await clickAt(page, '#gal-img') });
  await escape(page);
  await add(`${at}: Esc com o visor por cima`);
  await escape(page);
  await add(`${at}: Esc`);
  // o Tab: no site atual o carrossel não prende o foco
  await clickAt(page, '#aasimar .arte-lupa');
  const tabs = [];
  for (let i = 0; i < 7; i++) {
    await press(page, 'Tab', 'Tab', 9);
    tabs.push(await page.eval(FOCUS));
  }
  // o oitavo sai do carrossel (para onde, depende do resto da página)
  await press(page, 'Tab', 'Tab', 9);
  // depois do último botão, o diálogo modal passa o foco pela barra do
  // navegador (o `body` na página) e volta a ele: isso não é sair
  const leaves = await page.eval("(() => { const a = document.activeElement; return !!a && a !== document.body && !a.closest('#galeria'); })()");
  await page.eval("(document.getElementById('gal-fechar')?.focus(), true)");
  await add(`${at}: Tab 8 vezes`, { tabs, leaves });
  await page.eval("(document.getElementById('gal-fechar')?.focus(), true)");
  await escape(page);
}

// o arrasto do dedo no quadro: 41 px troca, 39 não; o clique logo depois do
// arrasto não abre o visor, e um pouco depois abre
async function runTouch(page, add) {
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
  await clickAt(page, '#arqueiro .arte img');
  const box = await page.eval("(() => { const b = document.getElementById('gal-quadro').getBoundingClientRect(); return { x: Math.round(b.x + b.width / 2), y: Math.round(b.y + b.height / 2) }; })()");
  const swipe = async (dx) => {
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: box.x, y: box.y }] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: box.x + dx, y: box.y + 2 }] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.eval(AFTER);
  };
  await swipe(-41);
  await add('toque: arrasto de 41 px para a esquerda');
  await swipe(-39);
  await add('toque: arrasto de 39 px para a esquerda');
  // o intervalo entre o fim do arrasto e o clique, medido na página: o
  // `touchend` e o `click` anotados por ouvintes na captura da janela, que
  // rodam antes dos do carrossel (o relógio dele começa no `touchend`). Num
  // executor lento o clique pode chegar depois dos 400 ms mesmo colado ao
  // arrasto: aí o gesto se repete, e sem conseguir o passo reprova dizendo
  // que não provou.
  await page.eval("(() => { const t = window.__p2toque = { end: NaN, click: NaN }; const o = { capture: true, passive: true }; t.onEnd = () => { t.end = performance.now(); }; t.onClick = () => { t.click = performance.now(); }; addEventListener('touchend', t.onEnd, o); addEventListener('click', t.onClick, o); return true; })()");
  // NaN (o clique ou o fim do arrasto não chegou) vira -1, que não prova nada
  const gap = () => page.eval('(() => { const g = Math.round(window.__p2toque.click - window.__p2toque.end); return Number.isFinite(g) ? g : -1; })()');
  const LB_OPEN = "!!document.getElementById('lightbox')?.open || !!document.querySelector('div#lightbox:not([hidden])')";
  const SOON = 380;
  const TRIES = 5;
  const gaps = [];
  let soon = null;
  await swipe(41);
  await add('toque: arrasto de 41 px para a direita');
  // o gesto do "logo depois": volta uma imagem e arrasta de novo para a
  // direita com o clique colado no fim do arrasto, sem ler nada da página no
  // meio (ler o estado entre os dois levava segundos no Repetir com abas em
  // paralelo). Termina na mesma imagem do passo de cima.
  // O clique sai logo que o navegador responde pelo fim do arrasto, sem ler
  // nada da página no meio; o apertar e o soltar do botão vão em fila. Mandar
  // o fim do arrasto junto, em fila, não serve: o navegador entrega o clique
  // do mouse antes do toque (o CI mediu o clique 230 a 700 ms antes do
  // `touchend`).
  const fast = async (x, y) => {
    await page.eval("(window.__p2toque.end = NaN, window.__p2toque.click = NaN, true)");
    await page.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [{ x: x + 41, y: y + 2 }] });
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await Promise.all([
      page.send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 }),
      page.send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 }),
    ]);
    await page.eval(AFTER);
  };
  for (let i = 0; i < TRIES && soon === null; i++) {
    // desfaz a tentativa atrasada: fecha o visor, se abriu
    if (i > 0 && (await page.eval(LB_OPEN))) await escape(page);
    await swipe(-41);
    await fast(box.x, box.y);
    const g = await gap();
    gaps.push(g);
    const opened = await page.eval(LB_OPEN);
    // no log da prova, o intervalo real de cada tentativa: um clique abaixo
    // de 380 ms que abre o visor é defeito da ilha, e o passo reprova pela
    // comparação (o visor aberto em vez de fechado)
    console.log(`   carrossel, toque: tentativa ${i + 1}, clique ${g} ms depois do fim do arrasto, visor ${opened ? 'aberto' : 'fechado'}`);
    if (g >= 0 && g < SOON) soon = true;
  }
  await add('toque: clique logo depois do arrasto', { soon: soon ?? `não provou: o clique chegou ${gaps.join(', ')} ms depois do arrasto, em ${TRIES} tentativas (o limite é ${SOON})` });
  // o clique só conta passados 400 ms do arrasto (pela hora, não pelo estado),
  // medidos na página desde o último `touchend`
  await page.eval('new Promise((ok) => { const go = () => (performance.now() - window.__p2toque.end > 450 ? ok(true) : setTimeout(go, 20)); go(); })');
  await clickPoint(page, box.x, box.y);
  console.log(`   carrossel, toque: o clique de depois, ${await gap()} ms depois do fim do arrasto`);
  await add('toque: clique 450 ms depois');
  await page.eval("(() => { const t = window.__p2toque; const o = { capture: true }; removeEventListener('touchend', t.onEnd, o); removeEventListener('click', t.onClick, o); delete window.__p2toque; return true; })()");
  await escape(page);
  await escape(page);
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
}

// o andar entre criaturas: da primeira (anterior desligado), com os botões e
// com Shift e as setas, até a última (próxima desligada); com a busca ligada;
// e com a ordem por Ameaça
async function runWalk(page, add) {
  const walk = async (label) => {
    const ends = await page.eval(ENDS);
    if (!ends) { await add(`andar ${label}: nenhuma ficha`); return; }
    const [first, last, n] = ends;
    await add(`andar ${label}: a primeira`, { clicked: await clickAt(page, `#${first} .arte img`), visible: n });
    await add(`andar ${label}: próxima (botão)`, { clicked: await clickAt(page, NAV_BUTTON(true)) });
    await arrow(page, true, true);
    await add(`andar ${label}: Shift →`);
    await arrow(page, true, true);
    await add(`andar ${label}: Shift → de novo`);
    await add(`andar ${label}: anterior (botão)`, { clicked: await clickAt(page, NAV_BUTTON(false)) });
    await arrow(page, false, true);
    await add(`andar ${label}: Shift ←`);
    await escape(page);
    await add(`andar ${label}: Esc`);
    await add(`andar ${label}: a última`, { clicked: await clickAt(page, `#${last} .arte img`) });
    await arrow(page, true, true);
    await add(`andar ${label}: Shift → na última`);
    await escape(page);
  };
  await walk('na ordem');
  // a busca: "zumbi"
  await page.eval("(() => { const q = document.querySelector('[data-bf=\"q\"]'); q.value = 'zumbi'; q.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
  await page.eval(AFTER);
  await walk('com a busca');
  await page.eval("(() => { const q = document.querySelector('[data-bf=\"q\"]'); q.value = ''; q.dispatchEvent(new Event('input', { bubbles: true })); return true; })()");
  await page.eval(AFTER);
  // a ordem por Ameaça
  await page.eval("(() => { const k = document.getElementById('ord-key'); k.value = 'ameaca'; k.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await page.eval(AFTER);
  await walk('por Ameaça');
  await page.eval("(() => { const k = document.getElementById('ord-key'); k.value = 'nome'; k.dispatchEvent(new Event('change', { bubbles: true })); return true; })()");
  await page.eval(AFTER);
}

// "Ver todas": o aasimar com 10 imagens
async function runAll(page, add) {
  const total = await page.eval(TEN);
  await add('todas: abrir', { clicked: await clickAt(page, '#aasimar .arte img'), total });
  await arrow(page, false);
  await add('todas: seta ← volta à oitava');
  await add('todas: ver todas', { clicked: await clickAt(page, '#gal-todas') });
  await arrow(page, true);
  await add('todas: seta → na grade');
  await add('todas: célula 10', { clicked: await clickAt(page, '#gal-grade .gal-celula:nth-child(10)') });
  await escape(page);
  await add('todas: Esc com o visor por cima');
  await add('todas: voltar ao carrossel', { clicked: await clickAt(page, '#gal-voltar') });
  await escape(page);
  await add('todas: Esc');
}

/** As diferenças de propósito da tarefa 058, que a comparação deixa de
 * conferir contra o site atual e confere pelo comportamento novo (`exceptions`
 * conta quantos passos cada uma pulou):
 * - `Tab preso`: no passo do Tab, o site atual deixa o oitavo Tab sair do
 *   carrossel; aqui os oito ficam dentro dele;
 * - `foco na lupa`: com tudo fechado, o foco fica na lupa do card (no site
 *   atual, aberto pela arte, ia para o `body`; e a criatura de uma imagem só
 *   não tinha lupa);
 * - `foco no diálogo`: com o carrossel ou o visor aberto, o foco fica dentro
 *   do diálogo de cima (no site atual, aberto pelo clique, ficava no `body`,
 *   atrás da janela). */
export const GALLERY_EXCEPTIONS = ['Tab preso', 'foco na lupa', 'foco no diálogo', 'visor fica', 'setas do visor'];

/** As diferenças entre a referência e a página, por passo. Até o ADR 0012, o
 * conteúdo do repositório não trazia as imagens da galeria de quase nenhuma
 * criatura (R43); a galeria agora vem inteira, e isso mudava três coisas, que a comparação deixa passar e conta
 * (`contentSkips`):
 * - a ficha aberta tem carrossel num site e no outro não: fica a comparação
 *   do nome, dos botões de andar, do `overflow` e da ficha; e, no passo
 *   seguinte que fecha tudo, o foco (a lupa só existe onde há carrossel);
 * - no visor, a imagem é outra (a `imagens[0]` da criatura no lugar da do
 *   índice): o visor tem de mostrar o `data-full` do próprio card, e a
 *   legenda (o nome) se compara;
 * - quantas fichas à vista têm arte (`visible`): aqui são menos, porque as
 *   criaturas que só têm imagem na galeria ficam sem arte. */
export function diffGallery(want, got) {
  const out = [];
  let contentSkips = 0;
  let lastOther = false;
  const exceptions = Object.fromEntries(GALLERY_EXCEPTIONS.map((e) => [e, 0]));
  if (want.length !== got.length) out.push(`${got.length} passos em vez de ${want.length}`);
  for (let i = 0; i < Math.min(want.length, got.length); i++) {
    const w = want[i].state;
    const g = got[i].state;
    const at = `passo "${want[i].step}"`;
    if (want[i].step !== got[i].step) { out.push(`passo ${i}: "${got[i].step}" em vez de "${want[i].step}"`); break; }
    const other = w.hasGallery !== g.hasGallery;
    const closedAfterOther = w.card == null && g.card == null && lastOther;
    if (w.card != null || g.card != null) lastOther = other;
    let keys = other ? ['name', 'nav', 'overflow', 'card', 'clicked'] : Object.keys(w).filter((k) => k !== 'visible' && k !== 'full');
    // O visor do bestiário (pedido do autor de 16/12/2026): andar de criatura
    // com o visor aberto abre a vizinha no próprio visor, com as imagens dela
    // ao lado; no site atual, a de carrossel abria o carrossel. Fica a
    // comparação da criatura, dos botões de andar, do `overflow` e da ficha,
    // e o visor tem de mostrar o nome dela. Só no passo de andar com o visor
    // já aberto (no passo anterior, visor sem carrossel): o clique na arte de
    // uma criatura de carrossel continua abrindo o carrossel.
    const before = i > 0 ? got[i - 1].state : null;
    if (w.open && !w.lb && !g.open && g.lb && before?.lb && !before.open) {
      keys = keys.filter((k) => ['name', 'nav', 'overflow', 'card', 'clicked', 'focus'].includes(k));
      exceptions['visor fica']++;
      if (g.lb[2] !== g.name) out.push(`${at}: o visor mostra ${JSON.stringify(g.lb[2])}, e a criatura é ${JSON.stringify(g.name)}`);
    }
    // No visor, as setas sozinhas andam de criatura: o `title` dos botões diz
    // "←" e "→" (no carrossel e no site atual, "Shift + ←"). O resto do botão
    // se compara.
    if (g.lb && !g.open && keys.includes('nav') && Array.isArray(g.nav) && Array.isArray(w.nav)) {
      keys = keys.filter((k) => k !== 'nav');
      exceptions['setas do visor']++;
      const cut = (n) => n.map((b) => (b ? b.slice(0, 3) : b));
      if (JSON.stringify(cut(w.nav)) !== JSON.stringify(cut(g.nav))) out.push(`${at}: nav ${JSON.stringify(g.nav)} em vez de ${JSON.stringify(w.nav)}`);
      if (!g.nav.every((b, k) => !b || b[3] === `${k ? 'Próxima criatura (→)' : 'Criatura anterior (←)'}`)) out.push(`${at}: o title dos botões do visor ${JSON.stringify(g.nav.map((b) => b?.[3]))}`);
    }
    if (closedAfterOther) keys = keys.filter((k) => k !== 'focus');
    if (want[i].step.endsWith('Tab 8 vezes')) {
      keys = keys.filter((k) => k !== 'tabs' && k !== 'leaves');
      exceptions['Tab preso']++;
      if (g.leaves !== false || !Array.isArray(g.tabs) || !g.tabs.every((t) => t.endsWith('@galeria'))) out.push(`${at}: o Tab saiu do carrossel (${JSON.stringify(g.tabs)}, o oitavo fora ${g.leaves})`);
    }
    if (!g.open && !g.lb && w.focus !== g.focus && keys.includes('focus')) {
      keys = keys.filter((k) => k !== 'focus');
      exceptions['foco na lupa']++;
      if (!/^button\.arte-lupa@/.test(g.focus)) out.push(`${at}: com tudo fechado, o foco em ${JSON.stringify(g.focus)}, e não na lupa de um card`);
    }
    // com um diálogo aberto, o foco fica dentro do de cima em todo passo
    // (mesmo onde o site atual também deixava o foco fora, no `body`)
    if ((g.open || g.lb) && keys.includes('focus')) {
      keys = keys.filter((k) => k !== 'focus');
      if (w.focus !== g.focus) exceptions['foco no diálogo']++;
      const top = g.lb ? '@lightbox' : '@galeria';
      if (typeof g.focus !== 'string' || !g.focus.endsWith(top)) out.push(`${at}: com o ${g.lb ? 'visor' : 'carrossel'} aberto, o foco em ${JSON.stringify(g.focus)}, e não dentro dele`);
    }
    const otherArt = !other && w.lb && g.lb && w.lb[0] !== g.lb[0];
    if (otherArt) {
      keys = keys.filter((k) => k !== 'lb');
      if (g.lb[0] !== g.full) out.push(`${at}: o visor mostra ${JSON.stringify(g.lb[0])}, e o data-full do card é ${JSON.stringify(g.full)}`);
      if (w.lb[2] !== g.lb[2]) out.push(`${at}: a legenda do visor ${JSON.stringify(g.lb[2])} em vez de ${JSON.stringify(w.lb[2])}`);
    }
    if (other || closedAfterOther || otherArt || w.visible !== g.visible) contentSkips++;
    for (const k of keys) {
      if (JSON.stringify(w[k]) !== JSON.stringify(g[k])) out.push(`${at}: ${k} ${JSON.stringify(g[k])} em vez de ${JSON.stringify(w[k])}`);
    }
  }
  return { diffs: out, contentSkips, exceptions };
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1'))) {
  const [dist, file = 'tools/site/bestiary-gallery.json'] = process.argv.slice(2);
  if (!dist) throw new Error('uso: node tools/site/bestiary-gallery.mjs <dist> [arquivo]');
  const fonte = fonteDoDist(dist);
  const base = process.env.BASE || detectBase(resolve(dist));
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  const steps = [];
  // cada parte numa aba nova, como na P2
  for (const part of PARTS) {
    const page = await browser.newPage({ newWindow: true });
    await page.send('Page.enable');
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await page.goto(`${server.origin}${base}bestiario/`);
    steps.push(...(await runGallery(page, [part])));
    await page.close();
  }
  await browser.close();
  await server.close();
  writeFileSync(file, JSON.stringify({
    note: 'O roteiro do carrossel das imagens e do andar entre criaturas do bestiário no site atual: o estado da página depois de cada passo. Gerado por tools/site/bestiary-gallery.mjs a partir do dist do site atual.',
    fonte,
    steps,
  }, null, 0) + '\n');
  console.log(`${steps.length} passos`);
}
