// O menu lateral que abre os subcapítulos com o mouse (tarefa 159), num capítulo sem subcapítulos: todas as listas
// começam fechadas. O que a prova confere:
//   o mouse que só atravessa um capítulo não abre a lista; parado nele, abre; do capítulo à lista, ela continua;
//   noutro capítulo mais embaixo, a de cima não fecha e o item sob o mouse não sai do lugar;
//   fora da barra, as listas fecham, com uma espera, e não abrem de novo sozinhas na volta;
//   pelo teclado, o foco abre a lista, o Tab chega aos subcapítulos, e a lista fechada não recebe foco;
//   num capítulo com subcapítulos, a lista dele está aberta e fica (o endereço muda por `fetch`, sem sair da página);
//   sem mouse (toque), as listas dos outros capítulos ficam fora da tela.
// Com `FOTOS=<pasta>`, guarda a barra com uma lista aberta.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const MENU_REL = 'regras/defesas/';
const [A, B] = ['regras/acoes-e-sistema/', 'regras/combate/'];

export async function checkSideMenu(page) {
  const problems = [];
  const say = (m) => problems.push(`menu lateral: ${m}`);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const ev = (e) => page.eval(e);
  const cap = (path) => `[...document.querySelectorAll('.sidebar .cap')].find((c) => c.querySelector('a').getAttribute('href').endsWith('/${path}'))`;
  const height = (path) => ev(`${cap(path)}.querySelector('.subcaps').getBoundingClientRect().height`);
  const open = async (path) => (await height(path)) > 20 && ev(`getComputedStyle(${cap(path)}.querySelector('.subcap')).visibility === 'visible'`);
  const openCount = () => ev("[...document.querySelectorAll('.sidebar .cap:not(.atual) .subcaps')].filter((s) => s.getBoundingClientRect().height > 1).length");
  const until = async (path, want, ms = 5000) => {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      if ((await open(path)) === want) return true;
      await sleep(30);
    }
    return false;
  };
  const middle = (expr) => ev(`(() => { const r = ${expr}.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  const move = (at) => page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at.x, y: at.y });
  const over = async (path) => move(await middle(`${cap(path)}.querySelector('a')`));
  const outside = () => move({ x: 900, y: 400 });
  const tab = async (shift = false) => {
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9, modifiers: shift ? 8 : 0 });
  };
  const focused = () => ev("document.activeElement.getAttribute('href') ?? document.activeElement.tagName");

  await ev(`(() => { ${cap(A)}.scrollIntoView({ block: 'center' }); return true; })()`);
  await outside();
  if (await openCount()) say('uma lista de outro capítulo começou aberta');

  // só atravessar: as duas mexidas saem juntas, e a espera de abrir (200 ms) conta no navegador
  const atB = await middle(`${cap(B)}.querySelector('a')`);
  await Promise.all([move(atB), outside()]);
  await sleep(500);
  if (await openCount()) say('o mouse que só atravessou abriu uma lista');

  await over(A);
  if (await open(A)) say('a lista abriu sem espera');
  if (!(await until(A, true))) say('com o mouse no capítulo, a lista não abriu');
  await move(await middle(`${cap(A)}.querySelector('.subcap:last-child')`));
  await sleep(700);
  if (!(await open(A))) say('ao passar do capítulo à lista, ela fechou');

  // no capítulo de baixo: a lista de cima fica, e o item sob o mouse também
  await over(B);
  const before = await middle(`${cap(B)}.querySelector('a')`);
  if (!(await until(B, true))) say('com o mouse no segundo capítulo, a lista dele não abriu');
  await sleep(700);
  const after = await middle(`${cap(B)}.querySelector('a')`);
  if (Math.abs(after.y - before.y) > 0.5) say(`o item sob o mouse andou ${after.y - before.y} px`);
  if (!(await open(A))) say('a lista de cima fechou com o mouse na barra');
  if (process.env.FOTOS) {
    mkdirSync(process.env.FOTOS, { recursive: true });
    writeFileSync(join(process.env.FOTOS, 'menu-aberto.png'), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  }

  await outside();
  if (!(await until(A, false)) || !(await until(B, false))) say('com o mouse fora da barra, as listas não fecharam');
  await move(await middle("document.querySelector('.sidebar .brand')"));
  await sleep(500);
  if (await openCount()) say('de volta à barra, uma lista abriu sem o mouse no capítulo');
  await outside();

  // teclado: do capítulo A aos subcapítulos dele e ao capítulo seguinte
  const subs = await ev(`[...${cap(A)}.querySelectorAll('.subcap')].map((a) => a.getAttribute('href'))`);
  const next = await ev(`${cap(B)}.querySelector('a').getAttribute('href')`);
  // chega ao capítulo com Shift+Tab, a partir do seguinte: a lista fechada não recebe foco
  await ev(`(() => { ${cap(B)}.querySelector('a').focus({ focusVisible: false }); return true; })()`);
  await tab(true);
  if ((await focused()) !== (await ev(`${cap(A)}.querySelector('a').getAttribute('href')`))) say(`a lista fechada recebeu o foco: ${await focused()}`);
  if (!(await until(A, true))) say('com o foco do teclado no capítulo, a lista não abriu');
  for (const href of subs) {
    await tab();
    if ((await focused()) !== href) say(`o Tab foi a ${await focused()}, e era ${href}`);
  }
  await tab();
  if ((await focused()) !== next) say(`depois do último subcapítulo o Tab foi a ${await focused()}, e era ${next}`);
  if (!(await until(A, false))) say('com o foco noutro capítulo, a lista não fechou');
  await ev('(() => { document.activeElement.blur(); return true; })()');

  // a página de um capítulo com subcapítulos: a barra dela, posta no lugar desta
  const swapped = await ev(`fetch(${cap(B)}.querySelector('a').href).then((r) => r.text()).then((t) => {
    const nav = new DOMParser().parseFromString(t, 'text/html').querySelector('.sidebar nav.toc');
    window.__p2menu = document.querySelector('.sidebar nav.toc');
    window.__p2menu.replaceWith(document.importNode(nav, true));
    return document.querySelectorAll('.sidebar .cap.atual').length;
  })`);
  if (swapped !== 1) say(`${swapped} capítulos abertos na página de um subcapítulo, e era um`);
  if (!(await open(B))) say('a lista do capítulo da página não está aberta');
  await over(A);
  await until(A, true);
  await outside();
  await until(A, false);
  if (!(await open(B))) say('a lista do capítulo da página fechou');

  // toque: sem hover, só a do capítulo da página, como antes
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 1 });
  if (await ev("matchMedia('(hover: hover)').matches")) say('o navegador não emulou a tela de toque');
  const touch = await ev(`({ outra: getComputedStyle(${cap(A)}.querySelector('.subcaps')).display, atual: getComputedStyle(${cap(B)}.querySelector('.subcaps')).display })`);
  if (touch.outra !== 'none' || touch.atual === 'none') say(`sem mouse, as listas ficaram ${JSON.stringify(touch)}`);
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await ev("(() => { document.querySelector('.sidebar nav.toc').replaceWith(window.__p2menu); delete window.__p2menu; return true; })()");
  return problems;
}
