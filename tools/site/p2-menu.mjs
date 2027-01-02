// O menu do tabuleiro, nas duas telas do combate: o botão da direita, o teclado e o toque longo o abrem; o que se faz fora dele o
// fecha, e só a linha escolhida manda alguma coisa.

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readMenu } from './gestos-do-tabuleiro.mjs';

const PHONE = { width: 390, height: 664, deviceScaleFactor: 1, mobile: true };
const DESKTOP = { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

/**
 * `kit`: os gestos da página. `me`: a peça que age, na luta e ao lado da porta aberta `wall`. `other`: a peça de outro. `sent`:
 * quantas intenções a página já mandou. `name`: o nome das imagens.
 */
export async function checkMenu({ page, kit, canvas, me, other, wall, master, sent, name, problem }) {
  const { ev, frame, tap, escape, state, settle, seek } = kit;
  const shot = async (what) => {
    if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `menu-${name}-${what}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  };
  const key = async (k, code = k, modifiers = 0, vk = 0) => {
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: k, code, modifiers, windowsVirtualKeyCode: vk, ...(k === 'Enter' && type === 'keyDown' ? { text: '\r' } : {}) });
    await frame(page);
  };
  const piece = () => seek(page, `peca(${other})`, (s) => s.sob === other);
  const right = async (at) => { if (at) await tap(page, at, 0, 'right'); return readMenu(page); };
  const texts = (m) => m?.rows.filter((l) => !l.master).map((l) => l.text).join(' | ');
  /** O menu está inteiro na janela, com as linhas à mão. Só pelo teclado a primeira abre em foco. */
  const whole = (why, m, tall = 0, focus = -1) => {
    if (!m) { problem(`${why}: o menu não abriu`); return false; }
    const [l, t, r, b] = m.box;
    if (l < 0 || t < 0 || r > m.window[0] || b > m.window[1]) problem(`${why}: o menu sai da janela: ${JSON.stringify([m.box, m.window])}`);
    if (!m.title || !m.who) problem(`${why}: o cabeçalho do menu: ${JSON.stringify([m.title, m.who])}`);
    if (m.rows.some((l2) => !l2.hand || l2.h < tall)) problem(`${why}: uma linha não está à mão: ${JSON.stringify(m.rows)}`);
    if (m.rows.findIndex((l2) => l2.focus) !== focus) problem(`${why}: o foco abriu na linha ${m.rows.findIndex((l2) => l2.focus)}, e não na ${focus}`);
    return true;
  };
  const still = async (why, n, chosen = me) => {
    if ((await sent()) !== n) problem(`${why} mandou uma intenção`);
    if ((await state(page)).escolhida !== chosen) problem(`${why} mudou a peça escolhida`);
  };

  if (!(await kit.choose(page, me))) return '';
  const start = await sent();
  // a peça de outro, pelo botão da direita
  let m = await right(await piece());
  if (!whole('na peça de outro', m)) return '';
  if (!/Seguir(, dando a volta)? \| Ir ao encontro/.test(texts(m))) problem(`as linhas da peça de outro: ${texts(m)}`);
  await shot('peca');
  // as setas andam e dão a volta; Tab não sai para a página
  const at = async () => (await readMenu(page))?.rows.findIndex((l) => l.focus);
  await key('Enter', 'Enter', 0, 13);
  await still('o Enter sem linha em foco', start);
  await key('ArrowDown'); const first = await at();
  await key('ArrowDown'); const down = await at();
  await key('ArrowUp'); await key('ArrowUp'); const up = await at();
  if (first !== 0 || down !== 1 || up !== m.rows.length - 1) problem(`as setas no menu: ${JSON.stringify([first, down, up, m.rows.length])}`);
  await escape(page);
  if (await readMenu(page)) problem('o Esc não fechou o menu');
  if (!(await ev(page, `document.activeElement?.id === ${JSON.stringify(canvas)}`))) problem('fechado o menu, o foco não voltou ao tabuleiro');
  await still('o Esc do menu', start);
  // o clique fora fecha, e não chega ao tabuleiro
  const mine = (await state(page)).pecas.find((p) => p.id === me).pos;
  const ground = async () => { for (const [dx, dy] of [[-90, 0], [0, 90], [0, -90], [90, 0]]) { const p = await kit.point(page, `tela(${mine[0] + dx}, ${mine[1] + dy})`); if (!p) continue; const s = await kit.hover(page, p); if (s.previa?.ok && s.sob === null && s.muro === null) return p; } problem('não há chão livre ao lado da peça'); return null; };
  const floor = await ground();
  if (!floor) return '';
  await right(await piece());
  await tap(page, floor);
  if (await readMenu(page)) problem('o clique fora não fechou o menu');
  await still('o clique que fechou o menu', start);
  // o chão, e o ponto de passagem pelo teclado
  m = await right(floor);
  whole('no chão', m);
  const more = master ? '' : ' | Outra coisa…';
  if (texts(m) !== `Andar até aqui | Pôr ponto de passagem | Virar para cá${more}`) problem(`as linhas do chão: ${texts(m)}`);
  await shot('chao');
  await key('ArrowDown');
  await key('ArrowDown');
  await key('Enter', 'Enter', 0, 13);
  if ((await state(page)).passagens.length !== 1) problem('a linha do ponto de passagem não o pôs');
  await still('o ponto de passagem', start);
  await escape(page);
  if ((await state(page)).passagens.length) problem('o Esc não tirou o ponto que o menu pôs');
  // a tecla de menu, com o foco no tabuleiro
  await ev(page, `document.getElementById(${JSON.stringify(canvas)}).focus({ preventScroll: true })`);
  for (let i = 0; i < 4; i += 1) await key('ArrowUp', 'ArrowUp', 0, 38);
  await key('F10', 'F10', 8, 121);
  m = await readMenu(page);
  if (!['Chão', 'Porta aberta'].includes(m?.title)) problem(`Shift e F10 com o ponto ao lado da peça: ${JSON.stringify(m?.title)}`);
  else if (m.rows.findIndex((l) => l.focus) !== 0) problem('pela tecla, a primeira linha não abriu em foco');
  await escape(page);
  // a porta, com o preço de cada jeito
  m = await right(await seek(page, `muro(${wall})`, (s) => s.muro === wall));
  whole('na porta', m);
  const prices = m?.rows.filter((l) => !l.master).map((l) => [l.text, l.price, l.off]);
  if (JSON.stringify(prices) !== JSON.stringify([['Fechar', '2 Ticks', false], ['Fechar depressa', '1 Tick, faz barulho', false], ['Golpear…', 'A peça não está no Tick do golpe', true], ...(master ? [] : [['Outra coisa…', null, false]])])) problem(`as linhas da porta: ${JSON.stringify(prices)}`);
  await shot('porta');
  await escape(page);
  if (master) {
    // o que não cabe fica apagado, com o motivo, e não faz nada
    const foe = (await state(page)).pecas.find((p) => p.id === other).pos;
    let off = null;
    for (const [dx, dy] of [[45, 0], [-45, 0], [0, 45], [0, -45]]) {
      const p = await kit.point(page, `tela(${foe[0] + dx}, ${foe[1] + dy})`);
      off = p && (await kit.hover(page, p)).sob === null ? (await right(p))?.rows.find((l) => l.off && l.master) : null;
      if (off) break;
      await escape(page);
      await kit.choose(page, me);
    }
    if (!off?.price) problem(`nenhuma linha apagada ao lado da peça ${other}`);
    else {
      await shot('apagada');
      await tap(page, off);
      if (!(await readMenu(page))) problem('a linha apagada fechou o menu');
      await escape(page);
    }
    await still('a linha apagada', start);
  }

  // o celular: o dedo parado abre; nem ele ao subir, nem o segundo toque no mesmo lugar, escolhem linha
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  await page.send('Emulation.setDeviceMetricsOverride', PHONE);
  await ev(page, "scrollTo({ top: 0, behavior: 'instant' })");
  await sleep(600);
  await kit.show(page);
  const finger = async (type, p) => { await page.send('Input.dispatchTouchEvent', { type, touchPoints: p ? [{ x: p.x, y: p.y, id: 1 }] : [] }); await frame(page); };
  const spot = await piece();
  if (spot) {
    await finger('touchStart', spot);
    await sleep(750);
    if (!(await readMenu(page))) problem('o dedo parado não abriu o menu');
    await finger('touchEnd');
    await finger('touchStart', spot);
    await finger('touchEnd');
    m = await readMenu(page);
    whole('no celular', m, 44);
    await still('o dedo que abriu o menu', start);
    await shot('celular');
    // passado o segundo toque, a linha vale
    await sleep(600);
    const row = m?.rows.find((l) => /^Seguir(, dando a volta)?$/.test(l.text));
    if (row) {
      await finger('touchStart', row);
      await finger('touchEnd');
      await settle(page);
      if ((await sent()) !== start + 1) problem(`o toque na linha mandou ${(await sent()) - start} intenções`);
    }
  }
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  return 'mouse, teclado e toque';
}
