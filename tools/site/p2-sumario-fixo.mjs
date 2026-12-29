// O "Nesta página" fixo ao lado do texto (tarefa 159, parte 2).
//
// `checkFixedToc`, em toda página com o "Nesta página": a 1366 e a 1920 px, a lista fixa não passa por cima de nada do
// texto nem sai da janela, e o botão só aparece quando ela não está. `need` diz onde ela tem de aparecer.
//
// `checkReading`, no Combate (12 tópicos, 31 subtópicos) e numa página curta: todos os tópicos à vista, e só os
// subtópicos do tópico atual; o clique leva ao título, com ele à vista no alto, e põe a âncora; o clique fora, o Esc e a
// escolha não fecham; ao rolar, a marca acompanha e fica à vista na lista; o último título, escolhido, fica marcado;
// numa janela baixa a lista rola sozinha; com a tabela larga ou sem espaço, volta o botão, fechado.
//
// `checkMiniature`, a folha com a página em miniatura (tarefa 160): em cada tópico, a 650, 768 e 900 px de altura, nada passa na
// frente de nada (o fitilho, a borda, os títulos, os riscos, a marca e o botão "Topo"); a marca fica no trecho que está na
// tela; clicar nos riscos e arrastar levam a página, e a folha não se rearruma até o ponteiro sair; com o Tab, os links
// vêm na ordem.
//
// `checkWide`, a página larga com o sumário (tarefa 161): a 1366, 1536 e 1920 px, o texto fica à esquerda, na margem dos
// capítulos, com a mesma largura que tem no centro; o sumário aparece a 1536 e a 1920; nada rola de lado; e quem escolheu
// o centro em Configurações continua com ele.
// Com `FOTOS=<pasta>`, guarda a página a 1366 e a 1920 px, nos três temas e no Escuro com a paleta Teal.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const size = (page, width, height = 900) => page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
const until = async (page, cond, ms = 5000) => {
  const end = Date.now() + ms;
  while (Date.now() < end) {
    if (await page.eval(cond)) return true;
    await sleep(40);
  }
  return false;
};
const FIXED = "document.getElementById('otp').classList.contains('fixo')";
// a conta da ilha roda no ResizeObserver, depois do layout: dois quadros
const settle = (page) => page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(true), 50))))');

export async function checkFixedToc(page, need) {
  const problems = [];
  const before = await page.eval('({ w: innerWidth, h: innerHeight })');
  for (const width of [1366, 1920]) {
    await size(page, width);
    await settle(page);
    const got = await page.eval(`(() => {
      const panel = document.getElementById('otp-panel').getBoundingClientRect();
      const fixed = ${FIXED};
      const button = document.getElementById('otp-fab').getBoundingClientRect().width > 0;
      if (!fixed) return { fixed, button, over: [], out: false };
      const clipped = (e, top) => { for (let p = e.parentElement; p && p !== top; p = p.parentElement) if (getComputedStyle(p).overflowX !== 'visible') return true; return false; };
      const article = document.querySelector('#conteudo > article');
      const over = [article, ...article.querySelectorAll('*')].filter((e) => {
        const r = e.getBoundingClientRect();
        return r.width > 1 && r.height > 1 && r.right > panel.left + 1 && getComputedStyle(e).position !== 'fixed' && !clipped(e, article);
      }).slice(0, 3).map((e) => e.outerHTML.slice(0, 90));
      return { fixed, button, over, out: panel.right > document.documentElement.clientWidth || panel.bottom > innerHeight };
    })()`);
    if (got.fixed === got.button) problems.push(`sumário fixo a ${width} px: a lista e o botão ${got.fixed ? 'apareceram juntos' : 'sumiram os dois'}`);
    if (got.over.length) problems.push(`sumário fixo a ${width} px: cobre ${JSON.stringify(got.over)}`);
    if (got.out) problems.push(`sumário fixo a ${width} px: sai da janela`);
    if (need && !got.fixed) problems.push(`sumário fixo a ${width} px: não apareceu`);
  }
  await size(page, before.w, before.h);
  await settle(page);
  return problems;
}

export async function checkWide(page) {
  const problems = [];
  const before = await page.eval('({ w: innerWidth, h: innerHeight })');
  // a escolha se faz noutra página, e aqui o texto só muda de lugar: o `resize` manda a ilha medir de novo
  const read = async (centre) => {
    await page.eval(`(() => { const r = document.documentElement; ${centre ? "r.dataset.alinha = 'centro'" : 'delete r.dataset.alinha'}; dispatchEvent(new Event('resize')); return true; })()`);
    await settle(page);
    return page.eval(`(() => {
      const main = document.getElementById('conteudo'), m = main.getBoundingClientRect(), s = getComputedStyle(main), a = main.querySelector(':scope > article').getBoundingClientRect();
      const left = a.left - m.left - parseFloat(s.paddingLeft), right = m.right - parseFloat(s.paddingRight) - a.right;
      return { left, right, width: a.width, fixed: ${FIXED}, side: document.documentElement.scrollWidth > document.documentElement.clientWidth };
    })()`);
  };
  const old = await page.eval('document.documentElement.dataset.alinha ?? null');
  for (const width of [1366, 1536, 1920]) {
    await size(page, width);
    const centre = await read(true), left = await read(false);
    const say = (m) => problems.push(`página larga a ${width} px: ${m}`);
    if (Math.abs(centre.left - centre.right) > 1) say(`com o centro escolhido, sobram ${centre.left} px à esquerda e ${centre.right} à direita`);
    if (Math.abs(left.left) > 1) say(`o texto está a ${left.left} px da margem`);
    if (Math.abs(left.width - centre.width) > 1) say(`o texto tem ${left.width} px, e no centro ${centre.width}`);
    if (left.side || centre.side) say('rola de lado');
    if (width >= 1536 && !left.fixed) say('o sumário não apareceu');
  }
  if (old) await page.eval(`(() => { document.documentElement.dataset.alinha = ${JSON.stringify(old)}; return true; })()`);
  await size(page, before.w, before.h);
  await settle(page);
  return problems;
}

export async function checkReading(page, name) {
  const problems = [];
  const say = (m) => problems.push(`sumário fixo (${name}): ${m}`);
  const ev = (e) => page.eval(e);
  const before = await ev('({ w: innerWidth, h: innerHeight })');
  const press = async (x, y) => {
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 });
  };
  const LINKS = "[...document.querySelectorAll('#otp-panel a')]";
  const shown = () => ev(`${LINKS}.filter((a) => a.getClientRects().length).map((a) => a.dataset.id)`);
  const active = () => ev("document.querySelector('#otp-panel a.active')?.dataset.id ?? null");
  const inView = () => ev("(() => { const a = document.querySelector('#otp-panel a.active'); if (!a) return true; const p = document.getElementById('otp-panel').getBoundingClientRect(), r = a.getBoundingClientRect(); return r.top >= p.top - 1 && r.bottom <= p.bottom + 1; })()");
  const all = await ev(`${LINKS}.map((a) => ({ id: a.dataset.id, topic: a.classList.contains('otp-h2') }))`);
  // o que a lista tem de mostrar com o título `id` marcado
  const wanted = (id) => {
    let topic = null;
    const rows = all.map((e) => { if (e.topic) topic = e.id; return { ...e, of: topic }; });
    const current = rows.find((e) => e.id === id)?.of ?? null;
    return rows.filter((e) => e.topic || e.of === null || e.of === current).map((e) => e.id);
  };
  const same = async (when) => {
    const id = await active();
    const [got, want] = [await shown(), wanted(id)];
    if (JSON.stringify(got) !== JSON.stringify(want)) say(`${when}, com "${id}" marcado, a lista mostra ${got.length} títulos, e eram ${want.length}`);
    if (!(await inView())) say(`${when}, o título marcado saiu da vista na lista`);
  };
  const choose = async (id, last = false) => {
    await ev(`(() => { document.querySelector('#otp-panel a[data-id=${JSON.stringify(id)}]').scrollIntoView({ block: 'nearest' }); return true; })()`);
    const at = await ev(`(() => { const r = document.querySelector('#otp-panel a[data-id=${JSON.stringify(id)}]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    await press(at.x, at.y);
    if (!(await until(page, `decodeURIComponent(location.hash) === ${JSON.stringify(`#${id}`)}`))) return say(`o clique em "${id}" não pôs a âncora`);
    // a ilha segura a âncora por 1,5 s, enquanto o layout preguiçoso assenta
    await sleep(1700);
    const top = await ev(`document.getElementById(${JSON.stringify(id)}).getBoundingClientRect().top`);
    const end = await ev('scrollY + innerHeight >= document.body.scrollHeight - 2');
    if (top < -1 || top > (end ? 900 : 120)) say(`escolher "${id}" deixou o título a ${Math.round(top)} px do alto`);
    if ((await active()) !== id) say(`escolher "${id}" marcou "${await active()}"${last ? ' (o último)' : ''}`);
    if (!(await ev(`${FIXED} && document.getElementById('otp').open`))) say(`escolher "${id}" fechou a lista`);
    await same(`depois de escolher "${id}"`);
  };

  await size(page, 1366);
  await ev("(() => { scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  if (!(await until(page, FIXED))) say('a 1366 px a lista não ficou fixa');
  else {
    await same('no alto da página');
    const topics = all.filter((e) => e.topic);
    await choose(topics[Math.floor(topics.length / 2)].id);
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await press(290, 450);
    if (!(await ev("document.getElementById('otp').open"))) say('o Esc ou o clique fora fechou a lista');
    await choose(topics.at(-1).id, true);

    // rolar: a cada passo a marca é a do último título que passou do primeiro quarto da tela
    await ev("(() => { history.replaceState(null, '', location.pathname); scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
    for (let k = 1; k <= 6; k++) {
      await ev(`(() => { scrollTo({ top: (document.body.scrollHeight - innerHeight) * ${k / 7}, behavior: 'instant' }); return true; })()`);
      await settle(page);
      const [id, want] = [await active(), await ev(`${LINKS}.filter((a) => document.getElementById(a.dataset.id).getBoundingClientRect().top <= innerHeight * .25).at(-1)?.dataset.id ?? null`)];
      if (id !== want) say(`ao rolar (${k} de 7) marcou "${id}", e era "${want}"`);
      await same(`ao rolar (${k} de 7)`);
    }

    // o texto muda de altura sem rolar (o layout preguiçoso faz isso depois da rolagem): a marca segue
    await ev("(() => { document.documentElement.style.overflowAnchor = 'none'; const d = document.createElement('div'); d.id = 'p2-calco'; d.style.height = '200000px'; document.querySelector('#conteudo > article').prepend(d); return true; })()");
    if (!(await until(page, "!document.querySelector('#otp-panel a.active')"))) say('com o texto empurrado para baixo sem rolar, a marca ficou no título de antes');
    await ev("(() => { document.getElementById('p2-calco').remove(); document.documentElement.style.overflowAnchor = ''; return true; })()");
    if (!(await until(page, "!!document.querySelector('#otp-panel a.active')"))) say('com o texto de volta ao lugar, a marca não voltou');

    // janela baixa: a lista rola sozinha até o marcado
    await size(page, 1366, 420);
    await settle(page);
    await ev("(() => { scrollTo({ top: (document.body.scrollHeight - innerHeight) * .9, behavior: 'instant' }); return true; })()");
    await settle(page);
    await same('numa janela baixa');

    // a tabela larga das Configurações: onde ela não deixa espaço, volta o botão
    await size(page, 1366);
    await ev("(() => { document.documentElement.style.setProperty('--cfg-larg-texto', '60rem'); return true; })()");
    if (!(await until(page, `!${FIXED} && !document.getElementById('otp').open`))) say('com o texto largo, a lista não deu lugar ao botão');
    await ev("(() => { document.documentElement.style.removeProperty('--cfg-larg-texto'); return true; })()");
    if (!(await until(page, FIXED))) say('com o texto de volta ao padrão, a lista não voltou');
    await size(page, 1100);
    if (!(await until(page, `!${FIXED} && !document.getElementById('otp').open`))) say('a 1100 px a lista não deu lugar ao botão');
  }
  await ev("(() => { history.replaceState(null, '', location.pathname); scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  await size(page, before.w, before.h);
  await settle(page);
  return problems;
}

/** O que está na frente de outra coisa na folha, ou fora do lugar. */
const CROWDED = `(() => {
  const panel = document.getElementById('otp-panel'), bad = [];
  const rect = (e) => { const r = e.getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; };
  const p = rect(panel), list = panel.querySelector('.otp-lista'), view = rect(list);
  const edge = getComputedStyle(panel, '::after');
  // a borda dupla: a linha de fora e, 4 px para dentro, a de dentro
  const frame = { l: p.l + parseFloat(edge.left), t: p.t + parseFloat(edge.top), r: p.r - parseFloat(edge.right), b: p.b - parseFloat(edge.bottom) };
  const inner = { l: frame.l + 5, t: frame.t + 5, r: frame.r - 5, b: frame.b - 5 };
  const ribbon = rect(panel.querySelector('.otp-fita')), mark = rect(panel.querySelector('.otp-marca')), rail = rect(panel.querySelector('.otp-trilho'));
  const say = (m) => bad.push(m);
  if (ribbon.r > frame.l || ribbon.l < p.l) say('o fitilho sai da margem');
  if (ribbon.b > p.b) say('o fitilho passa do fim da folha');
  if (p.b > innerHeight || p.r > document.documentElement.clientWidth) say('a folha sai da janela');
  const things = [...panel.querySelectorAll('.otp-capa > *, .otp-lista > a, .otp-lista > .risco')].filter((e) => e.getClientRects().length).map((e) => ({ e, ...rect(e) }));
  const cut = (x) => x.b <= view.t + 1 || x.t >= view.b - 1;
  const seen = things.filter((x) => x.e.closest('.otp-capa') || !cut(x));
  const name = (x) => (x.e.dataset.id ?? x.e.className) + ' ' + x.e.textContent.slice(0, 20);
  for (const [i, x] of seen.entries()) {
    if (x.l < inner.l || x.r > inner.r) say(name(x) + ': por cima da borda');
    if (x.r > mark.l || x.r > rail.l) say(name(x) + ': embaixo da marca');
    const next = seen[i + 1];
    if (next && next.t < x.b - .5) say(name(x) + ': por cima de ' + name(next));
    if (x.e.scrollWidth > x.e.clientWidth + 1) say(name(x) + ': cortado');
  }
  if (seen.length && (seen[0].t < inner.t || view.b > inner.b)) say('o miolo por cima da borda');
  if (mark.t < view.t - 1 || mark.b > view.b + 1 || mark.r > inner.r + 1) say('a marca fora do trilho');
  const up = document.querySelector('.topo-btn');
  if (up?.getClientRects().length) { const u = rect(up); if (u.t < p.b && u.l < p.r && u.r > p.l) say('o botão Topo por cima da folha'); }
  return [...new Set(bad)];
})()`;

export async function checkMiniature(page, name) {
  const problems = [];
  const say = (m) => problems.push(`folha do sumário (${name}): ${m}`);
  const ev = (e) => page.eval(e);
  const before = await ev('({ w: innerWidth, h: innerHeight })');
  const mouse = (type, x, y) => page.send('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: type === 'mouseMoved' ? 0 : 1 });
  const ids = await ev("[...document.querySelectorAll('#otp-panel a')].map((a) => a.dataset.id)");
  const goTo = async (id, share = 0) => {
    await ev(`(() => { const h = document.getElementById(${JSON.stringify(id)}); scrollTo({ top: h.getBoundingClientRect().top + scrollY - innerHeight * ${share}, behavior: 'instant' }); return true; })()`);
    await settle(page);
  };
  const crowded = async (when) => { for (const m of await ev(CROWDED)) say(`${when}: ${m}`); };
  for (const height of [650, 768, 900]) {
    await size(page, 1366, height);
    if (!(await until(page, FIXED))) { say(`a ${height} px de altura, não apareceu`); continue; }
    await ev("(() => { scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
    await settle(page);
    await crowded(`a ${height} px, no alto`);
    for (const id of ids) {
      await goTo(id);
      await crowded(`a ${height} px, em ${id}`);
      // a marca começa no título que está no alto da tela (menos no fim da página, em que ele não chega lá, e
      // num subtópico curto, em que o tópico seguinte já é o ativo e ele se recolhe)
      const at = await ev(`(() => {
        const a = document.querySelector('#otp-panel a[data-id=${JSON.stringify(id)}]'), m = document.querySelector('.otp-marca').getBoundingClientRect(), v = document.querySelector('.otp-lista').getBoundingClientRect();
        const top = document.getElementById(${JSON.stringify(id)}).getBoundingClientRect().top;
        return { off: m.top - a.getBoundingClientRect().top, end: !a.getClientRects().length || Math.abs(top) > 2 || m.bottom >= v.bottom - 2 };
      })()`);
      if (!at.end && Math.abs(at.off) > 3) say(`a ${height} px, em ${id}: a marca está a ${Math.round(at.off)} px do título`);
    }
  }

  await size(page, 1366, 900);
  await goTo(ids[0]);
  // clicar nos riscos, e arrastar: a página anda, e a folha fica como está
  const spot = await ev("(() => { const r = [...document.querySelectorAll('a.otp-h2:not(.perto) + .risco')].filter((e) => e.getClientRects().length).at(-3).getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()");
  const layout = () => ev("[...document.querySelectorAll('.otp-lista > *')].filter((e) => e.getClientRects().length).map((e) => Math.round(e.getBoundingClientRect().top)).join()");
  const [was, y0] = [await layout(), await ev('scrollY')];
  await mouse('mouseMoved', spot.x, spot.y);
  await mouse('mousePressed', spot.x, spot.y);
  await settle(page);
  const y1 = await ev('scrollY');
  if (y1 <= y0) say('clicar nos riscos não levou a página');
  const middle = await ev("(() => { const m = document.querySelector('.otp-marca').getBoundingClientRect(); return m.top + m.height / 2; })()");
  if (Math.abs(middle - spot.y) > 14) say(`clicar nos riscos pôs a marca a ${Math.round(middle - spot.y)} px do ponteiro`);
  const start = await ev("document.querySelector('.otp-lista').getBoundingClientRect().top");
  await mouse('mouseMoved', spot.x, (spot.y + start) / 2);
  await mouse('mouseMoved', spot.x, start + 4);
  await settle(page);
  if ((await ev('scrollY')) >= y1) say('arrastar para cima não subiu a página');
  if ((await layout()) !== was) say('a folha se rearrumou com o ponteiro nela');
  await mouse('mouseReleased', spot.x, start + 4);
  await mouse('mouseMoved', 500, 400);
  await settle(page);
  await crowded('depois de arrastar');
  if (await ev("location.hash !== ''")) say('arrastar pôs uma âncora no endereço');

  // teclado: do primeiro ao último link à vista, na ordem deles
  await goTo(ids[0]);
  const shown = await ev("[...document.querySelectorAll('#otp-panel a')].filter((a) => a.getClientRects().length).map((a) => a.dataset.id)");
  await ev("(() => { document.querySelector('#otp-panel a').focus({ preventScroll: true }); return true; })()");
  for (const id of shown) {
    const on = await ev('document.activeElement.dataset.id ?? document.activeElement.tagName');
    if (on !== id) { say(`o Tab foi a ${on}, e era ${id}`); break; }
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9 });
  }
  await ev('(() => { document.activeElement.blur(); return true; })()');

  if (process.env.FOTOS) {
    mkdirSync(process.env.FOTOS, { recursive: true });
    const old = await ev('({ t: document.documentElement.dataset.theme, p: document.documentElement.dataset.paleta ?? null })');
    await goTo(ids[Math.floor(ids.length / 2)]);
    for (const [width, height] of [[1366, 768], [1920, 1000]]) for (const [t, p] of [['escuro', ''], ['classico', ''], ['legivel', ''], ['escuro', 'teal']]) {
      await size(page, width, height);
      await ev(`(() => { const d = document.documentElement.dataset; d.theme = '${t}'; if ('${p}') d.paleta = '${p}'; else delete d.paleta; return true; })()`);
      await sleep(600);
      writeFileSync(join(process.env.FOTOS, `folha-${name}-${width}-${t}${p && `-${p}`}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    }
    await ev(`(() => { const d = document.documentElement.dataset, o = ${JSON.stringify(old)}; d.theme = o.t; if (o.p) d.paleta = o.p; else delete d.paleta; return true; })()`);
  }
  await ev("(() => { history.replaceState(null, '', location.pathname); scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  await size(page, before.w, before.h);
  await settle(page);
  return problems;
}
