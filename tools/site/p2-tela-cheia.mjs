// A tela cheia do tabuleiro, igual nas duas páginas do combate (`mesa/combate/` e `mesa/jogador/`). Três passagens na mesma página:
//
//   computador  com a tela cheia do navegador: entra e sai pelo botão, e sai quando o navegador sai sozinho;
//   celular     sem ela, como no iPhone, que só a tem para vídeo: o CSS faz tudo. Gira o aparelho;
//   recusa      o navegador tem a função e a recusa: vale o CSS, e a página não acusa erro. No fim, aproxima com dois dedos, e o Esc solta a
//               peça antes de sair.
//
// Em todas, os controles de `need` ficam à mão, e sair devolve a rolagem, o foco no botão e o tamanho do tabuleiro.
// Com `FOTOS=<pasta>`, grava uma imagem de cada passagem.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

const DESKTOP = { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false };
const PHONE = { width: 390, height: 844, deviceScaleFactor: 2, mobile: true };
const LYING = { width: 844, height: 390, deviceScaleFactor: 2, mobile: true };
const BUTTON = "document.querySelector('.grid-cheia')";

/** `kit`: os gestos da página. `piece`: a peça a escolher. `need`: os controles que têm de estar à mão. `name`: o nome das imagens. */
export async function checkFullScreen({ page, kit, canvas, piece, need, name, problem }) {
  const { ev, frame, steady, until, state, tap, escape } = kit;
  const size = (s) => page.send('Emulation.setDeviceMetricsOverride', s);
  const isFull = () => ev(page, "document.querySelector('.grid-jogo').hasAttribute('data-cheia')");
  const native = () => ev(page, '!!document.fullscreenElement');
  const middle = (selector) => ev(page, `(() => { const e = document.querySelector(${JSON.stringify(selector)}); const r = e.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; return { x, y, w: r.width, h: r.height, hit: e.contains(document.elementFromPoint(x, y)) }; })()`);
  const box = () => ev(page, `(() => { const r = document.getElementById(${JSON.stringify(canvas)}).getBoundingClientRect(); return JSON.stringify([r.x, r.y, r.width, r.height].map(Math.round)); })()`);
  const scroll = () => ev(page, 'Math.round(scrollY)');
  // o centro da sala na tela, medido do meio do tabuleiro e pela altura dele: só a câmera o muda, e não o tamanho
  const camera = async () => {
    await kit.point(page, 'tela(500, 500)');
    return ev(page, `(() => { const [x, y] = JSON.parse(window.${kit.api}.tela(500, 500)); const r = document.getElementById(${JSON.stringify(canvas)}).getBoundingClientRect(); return [(x - r.width / 2) / r.height, y / r.height]; })()`);
  };
  const same = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.02;
  const shot = async (what) => {
    if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `${name}-${what}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  };
  const click = async () => { const at = await middle('.grid-cheia'); if (!at.hit) problem('o botão da tela cheia está tapado'); await tap(page, at); await frame(page); };
  const before = async (what, s) => {
    await size(s);
    await frame(page);
    await ev(page, `${BUTTON}.scrollIntoView({ block: 'center', behavior: 'instant' })`);
    await steady(page);
    // a peça pode ter o botão por cima dela depois de a janela mudar: escolhe-se uma vez só, na primeira
    if ((await state(page)).escolhida !== piece) await kit.choose(page, piece);
    await steady(page);
    await shot(`${what}-antes`);
    return { box: await box(), scroll: await scroll(), camera: await camera() };
  };
  const inside = async (what, was, s) => {
    await until(page, `innerWidth === ${s.width}`, 5000);
    await steady(page);
    if (!(await isFull())) return problem(`${what}: o botão não entrou na tela cheia`);
    if ((await ev(page, `${BUTTON}.textContent`)) !== 'Sair da tela cheia') problem(`${what}: o botão não diz que sai`);
    const block = await ev(page, "(() => { const r = document.querySelector('.grid-jogo').getBoundingClientRect(); return [r.x, r.y, r.width - innerWidth, r.height - innerHeight].map(Math.round).join(); })()");
    if (block !== '0,0,0,0') problem(`${what}: o tabuleiro não cobre a janela: ${block}`);
    if (await ev(page, "(() => { const t = document.querySelector('.grid-topo'); return t.scrollHeight > t.clientHeight + 1; })()")) problem(`${what}: a barra de cima está cortada`);
    const [, , , h] = JSON.parse(await box());
    if (h < s.height * 0.45) problem(`${what}: o tabuleiro ficou com ${h} de ${s.height}`);
    for (const id of ['.grid-cheia', ...need]) {
      const m = await middle(id);
      if (!m.hit) problem(`${what}: ${id} não está à mão`);
      if (s.mobile && id !== '#jogador-fala' && Math.min(m.w, m.h) < 44) problem(`${what}: ${id} tem ${m.w} × ${m.h}`);
    }
    const st = await state(page);
    if (st.escolhida !== piece) problem(`${what}: a peça escolhida virou ${st.escolhida}`);
    const now = await camera();
    if (!same(now, was.camera)) problem(`${what}: a câmera mudou de ${was.camera} para ${now}`);
    await shot(what);
    // a página não rola por baixo
    const y = await scroll();
    await ev(page, 'window.scrollBy({ top: 300, behavior: "instant" })');
    await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: 20, y: 20, deltaX: 0, deltaY: 300 });
    await frame(page);
    if (s.mobile && (await ev(page, 'getComputedStyle(document.documentElement).overflowY')) !== 'hidden') problem(`${what}: a página rola por baixo`);
    await ev(page, `window.scrollTo({ top: ${y}, behavior: 'instant' })`);
  };
  const outside = async (what, was) => {
    await until(page, `!document.fullscreenElement && !document.querySelector('.grid-jogo').hasAttribute('data-cheia')`, 5000);
    await frame(page);
    await steady(page);
    if (await isFull()) problem(`${what}: não saiu`);
    if (was.box && (await box()) !== was.box) problem(`${what}: o tabuleiro era ${was.box} e ficou ${await box()}`);
    if (Math.abs((await scroll()) - was.scroll) > 1) problem(`${what}: a página estava em ${was.scroll} e ficou em ${await scroll()}`);
    if (!(await ev(page, `document.activeElement === ${BUTTON}`))) problem(`${what}: o foco não voltou ao botão`);
  };

  if (await ev(page, `${BUTTON}.disabled`)) problem('o botão continuou desligado com o tabuleiro aberto');
  // com a tela cheia do navegador
  let was = await before('computador', DESKTOP);
  await click();
  if (!(await until(page, '!!document.fullscreenElement', 5000))) problem('computador: o navegador não entrou na tela cheia dele');
  await size(DESKTOP);
  await inside('computador', was, DESKTOP);
  await click();
  await outside('computador', was);
  await click();
  await until(page, '!!document.fullscreenElement', 5000);
  await ev(page, 'document.exitFullscreen().then(() => true)');
  await outside('computador, pelo navegador', was);

  // sem ela
  await ev(page, 'Element.prototype.__cheia = Element.prototype.requestFullscreen; Element.prototype.requestFullscreen = undefined; true');
  was = await before('celular', PHONE);
  await click();
  if (await native()) problem('celular: era para ser só o CSS');
  await inside('celular em pé', was, PHONE);
  await size(LYING);
  await frame(page);
  await inside('celular deitado', was, LYING);
  await size(PHONE);
  await frame(page);
  await click();
  await outside('celular', was);

  // o navegador tem a função e a recusa
  await ev(page, "Element.prototype.requestFullscreen = () => Promise.reject(new TypeError('recusado')); true");
  was = await before('recusa', PHONE);
  await click();
  await inside('recusa', was, PHONE);
  await click();
  await outside('recusa', was);

  // no celular, os gestos: a peça se solta por último, porque escolhê-la de novo pode girar a câmera
  await ev(page, 'Element.prototype.requestFullscreen = undefined; true');
  await click();
  // dois dedos que se afastam aproximam, e não dão ordem à peça escolhida
  const st = JSON.stringify([(await state(page)).intencoes?.length, (await state(page)).escolhida]);
  // embaixo, longe dos botões que acompanham as peças
  const c = await middle(`#${canvas}`);
  c.y += c.h * 0.3;
  const far = await ev(page, `(() => { const p = (x) => JSON.parse(window.${kit.api}.tela(x, 500)); return Math.hypot(p(600)[0] - p(400)[0], p(600)[1] - p(400)[1]); })()`);
  const touch = (type, d) => page.send('Input.dispatchTouchEvent', { type, touchPoints: d === null ? [] : [{ x: c.x - d, y: c.y, id: 1 }, { x: c.x + d, y: c.y, id: 2 }] });
  await touch('touchStart', 40);
  for (const d of [50, 60, 70, 80]) await touch('touchMove', d);
  await touch('touchEnd', null);
  await frame(page);
  const close = await ev(page, `(() => { const p = (x) => JSON.parse(window.${kit.api}.tela(x, 500)); return Math.hypot(p(600)[0] - p(400)[0], p(600)[1] - p(400)[1]); })()`);
  if (!(close > far * 1.5)) problem(`celular: a pinça levou de ${far} a ${close}`);
  if (JSON.stringify([(await state(page)).intencoes?.length, (await state(page)).escolhida]) !== st) problem('celular: a pinça valeu como clique');
  // o Esc solta a peça, e só depois sai
  await escape(page);
  if ((await state(page)).escolhida !== null || !(await isFull())) problem('celular: o primeiro Esc não soltou só a peça');
  await escape(page);
  // sem a peça, a barra de cima é outra: o tamanho do tabuleiro já se conferiu nas outras saídas
  await outside('celular, pelo Esc', { ...was, box: null });

  await ev(page, 'Element.prototype.requestFullscreen = Element.prototype.__cheia; true');
  await size(DESKTOP);
  return 'computador, celular em pé e deitado, e recusa';
}
