// O "Nesta página" fixo ao lado do texto (tarefa 159, parte 2).
//
// `checkFixedToc`, em toda página com o "Nesta página": a 1366 e a 1920 px, a lista fixa não passa por cima de nada do
// texto nem sai da janela, e o botão só aparece quando ela não está. `need` diz onde ela tem de aparecer.
//
// `checkReading`, no Combate (12 tópicos, 31 subtópicos) e numa página curta: todos os tópicos à vista, e só os
// subtópicos do tópico atual; o clique leva ao título, com ele à vista no alto, e põe a âncora; o clique fora, o Esc e a
// escolha não fecham; ao rolar, a marca acompanha e fica à vista na lista; o último título, escolhido, fica marcado;
// numa janela baixa a lista rola sozinha; com a tabela larga ou sem espaço, volta o botão, fechado.
// Com `FOTOS=<pasta>`, guarda a página a 1366 e a 1920 px, no Escuro e no Clássico.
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
    if (process.env.FOTOS) {
      mkdirSync(process.env.FOTOS, { recursive: true });
      const theme = await ev('document.documentElement.dataset.theme');
      await ev(`(() => { document.getElementById(${JSON.stringify(topics[Math.floor(topics.length / 2)].id)}).scrollIntoView({ behavior: 'instant' }); return true; })()`);
      for (const width of [1366, 1920]) for (const t of ['escuro', 'classico']) {
        await size(page, width);
        await ev(`(() => { document.documentElement.dataset.theme = '${t}'; return true; })()`);
        await sleep(600);
        writeFileSync(join(process.env.FOTOS, `sumario-${name}-${width}-${t}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
      }
      await ev(`(() => { document.documentElement.dataset.theme = ${JSON.stringify(theme)}; return true; })()`);
    }
  }
  await ev("(() => { history.replaceState(null, '', location.pathname); scrollTo({ top: 0, behavior: 'instant' }); return true; })()");
  await size(page, before.w, before.h);
  await settle(page);
  return problems;
}
