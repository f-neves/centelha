// A tela cheia do tabuleiro, igual nas duas páginas do combate (`mesa/combate/` e `mesa/jogador/`). Três passagens na mesma página:
//
//   computador  com a tela cheia do navegador: entra e sai pelo botão, e sai quando o navegador sai sozinho;
//   celular     sem ela, como no iPhone, que só a tem para vídeo: o CSS faz tudo. Gira o aparelho. O botão está à vista
//               sem rolar a página. Fora da tela cheia, um dedo rola a página, e dois já são do tabuleiro;
//   recusa      o navegador tem a função e a recusa: vale o CSS, e a página não acusa erro. No fim, os dois dedos, o Esc que
//               solta a peça antes de sair e o Esc de um diálogo, que é dele.
//
// Em todas, os controles de `need` ficam à mão, os cobertos não se alcançam, e sair devolve a rolagem, o foco no botão e o
// tamanho do tabuleiro. A `grid/` tem uma passagem curta, a `checkGridFullScreen`.
// Com `FOTOS=<pasta>`, grava uma imagem de cada passagem.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

const DESKTOP = { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false };
const PHONE = { width: 390, height: 844, deviceScaleFactor: 2, mobile: true };
/** Um celular com as barras do navegador à mostra. */
const SMALL = { width: 390, height: 664, deviceScaleFactor: 2, mobile: true };
/** Deitado, com as barras do navegador à mostra. */
const LYING = { width: 844, height: 330, deviceScaleFactor: 2, mobile: true };
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
/** Quantos controles fora do bloco ainda se alcançam, e quantas partes da página estão desligadas. */
const LOOSE = "[...document.querySelectorAll('a[href], button, input, select, textarea, summary, [tabindex]')].filter((e) => !e.closest('.grid-jogo, [inert], dialog') && e.checkVisibility()).length";
const INERT = "document.querySelectorAll('[inert]').length";
const BUTTON = "document.querySelector('.grid-cheia')";

/** `kit`: os gestos da página. `piece`: a peça a escolher. `need`: os controles que têm de estar à mão. `name`: o nome das imagens. */
export async function checkFullScreen({ page, kit, canvas, piece, need, name, problem }) {
  const { ev, frame, steady, until, state, tap, escape } = kit;
  const inert = await ev(page, INERT);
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
  // os dedos: `from` e `to` são os lugares de cada um, na ordem
  const fingers = (type, at) => page.send('Input.dispatchTouchEvent', { type, touchPoints: at.map(([x, y], id) => ({ x, y, id })) });
  const go = async (from, to) => {
    for (let k = 1; k <= 8; k += 1) { await fingers('touchMove', from.map(([x, y], i) => [x + (to[i][0] - x) * k / 8, y + (to[i][1] - y) * k / 8])); await frame(page); }
  };
  const drag = async (from, to) => { await fingers('touchStart', from); await go(from, to); await fingers('touchEnd', []); await frame(page); };
  /** O tamanho de 2 m do chão na tela, e onde está o meio da sala. */
  const look = () => ev(page, `(() => { const p = (x) => JSON.parse(window.${kit.api}.tela(x, 500)); const [a, b, c] = [p(400), p(600), p(500)]; return { size: Math.hypot(b[0] - a[0], b[1] - a[1]), x: c[0], y: c[1] }; })()`);
  /** Um lugar do tabuleiro à vista, com o maior espaço livre de botões em volta: `[x, y, espaço]`. */
  const free = async () => {
    const spot = await ev(page, `(() => { const c = document.getElementById(${JSON.stringify(canvas)}), r = c.getBoundingClientRect(); const ok = (x, y) => y > 4 && y < innerHeight - 4 && document.elementFromPoint(x, y) === c; for (const m of [70, 55, 40]) for (let y = Math.min(r.bottom, innerHeight) - m - 5; y > r.top + m; y -= 10) for (const x of [r.x + r.width / 2, r.x + m + 5, r.right - m - 5]) if ([[0, 0], [-m, 0], [m, 0], [0, -m], [0, m]].every(([a, b]) => ok(x + a, y + b))) return [x, y, m]; return null; })()`);
    if (!spot) problem('não há lugar livre no tabuleiro para os dois dedos');
    return spot;
  };
  const orders = async () => { const st = await state(page); return JSON.stringify([st.intencoes?.length ?? null, st.escolhida, st.pecas.map((p) => p.pos), st.ordens]); };
  /** Os dois dedos: aproximar deitados e em pé, mover, soltar um só, e o gesto que o navegador cancela. */
  const pinches = async (what) => {
    const spot = await free();
    if (!spot) return;
    const [x, y, m] = spot;
    const [near, far] = [m * 0.4, m * 0.95];
    const was = await orders();
    const at = await scroll();
    for (const [how, a, b] of [['deitados', [[x - near, y], [x + near, y]], [[x - far, y], [x + far, y]]], ['em pé', [[x, y - near], [x, y + near]], [[x, y - far], [x, y + far]]]]) {
      const before = await look();
      await drag(a, b);
      const after = await look();
      if (!(after.size > before.size * 1.5)) problem(`${what}: dois dedos ${how} que se afastam levaram de ${before.size} a ${after.size}`);
      await drag(b, a);
    }
    let before = await look();
    const pair = [[x - near, y], [x + near, y]];
    await drag(pair, pair.map(([a, b]) => [a + near / 2, b + near / 2]));
    let after = await look();
    if (!(after.x > before.x + near / 4 && after.y > before.y + near / 4) || Math.abs(after.size / before.size - 1) > 0.2) problem(`${what}: dois dedos juntos levaram ${JSON.stringify(before)} a ${JSON.stringify(after)}`);
    // os dois para cima, como quem rola a página
    before = await look();
    await drag(pair, pair.map(([a, b]) => [a, b - near]));
    after = await look();
    if (!(after.y < before.y - near / 2)) problem(`${what}: dois dedos para cima levaram ${JSON.stringify(before)} a ${JSON.stringify(after)}`);
    // um dedo sai e o outro segue: o gesto acabou
    await fingers('touchStart', pair);
    await go(pair, [[x - near - 5, y], [x + near + 5, y]]);
    await ev(page, "window.__soltos = 0; addEventListener('pointerup', () => { window.__soltos += 1; }, { once: true }); true");
    // no `touchEnd`, os lugares são os dos dedos que saem
    await page.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [{ x: x + near + 5, y, id: 1 }] });
    await frame(page);
    if (!(await ev(page, 'window.__soltos'))) problem(`${what}: a prova não soltou o segundo dedo`);
    before = await look();
    await go([[x - near - 5, y]], [[x - far, y]]);
    after = await look();
    if (Math.abs(after.x - before.x) > 1 || Math.abs(after.size - before.size) > 1) problem(`${what}: o dedo que ficou ainda move a câmera`);
    await fingers('touchEnd', []);
    // o navegador toma o gesto, e o próximo vale
    await fingers('touchStart', pair);
    await fingers('touchCancel', []);
    await frame(page);
    before = await look();
    await drag(pair, [[x - far, y], [x + far, y]]);
    if (!((await look()).size > before.size * 1.5)) problem(`${what}: depois do gesto cancelado, a pinça não vale`);
    await drag([[x - far, y], [x + far, y]], pair);
    if ((await orders()) !== was) problem(`${what}: os dois dedos valeram como clique: ${was} e ${await orders()}`);
    if ((await scroll()) !== at) problem(`${what}: os dois dedos rolaram a página de ${at} para ${await scroll()}`);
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
    const least = s.width > s.height && s.mobile ? 2 / 3 : 0.45;
    if (h < s.height * least) problem(`${what}: o tabuleiro ficou com ${h} de ${s.height}`);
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
    // o Tab e o leitor de tela não chegam ao que ficou coberto
    const loose = await ev(page, LOOSE);
    if (loose) problem(`${what}: ${loose} controles cobertos ainda se alcançam`);
    // a página não rola por baixo: nem com a roda, nem com o dedo
    const y = await scroll();
    const bar = await middle('.grid-topo');
    if (s.mobile) await drag([[bar.x, bar.y]], [[bar.x, bar.y - 60]]);
    else await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: bar.x, y: bar.y, deltaX: 0, deltaY: 300 });
    await sleep(300);
    if ((await scroll()) !== y) problem(`${what}: a página rolou por baixo, de ${y} para ${await scroll()}`);
  };
  const outside = async (what, was) => {
    await until(page, `!document.fullscreenElement && !document.querySelector('.grid-jogo').hasAttribute('data-cheia')`, 5000);
    await frame(page);
    await steady(page);
    if (await isFull()) problem(`${what}: não saiu`);
    if (was.box && (await box()) !== was.box) problem(`${what}: o tabuleiro era ${was.box} e ficou ${await box()}`);
    if (Math.abs((await scroll()) - was.scroll) > 1) problem(`${what}: a página estava em ${was.scroll} e ficou em ${await scroll()}`);
    if (!(await ev(page, `document.activeElement === ${BUTTON}`))) problem(`${what}: o foco não voltou ao botão`);
    if ((await ev(page, INERT)) !== inert) problem(`${what}: ficou parte da página desligada`);
  };

  if (await ev(page, `${BUTTON}.disabled`)) problem('o botão continuou desligado com o tabuleiro aberto');
  // com a tela cheia do navegador
  await ev(page, "(() => { window.__trava = []; const k = navigator.keyboard; if (!k) return false; k.lock = async () => { window.__trava.push(`lock ${!!document.fullscreenElement}`); }; k.unlock = () => { window.__trava.push('unlock'); }; return true; })()");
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
  // a trava do Esc só se pede com a tela cheia do navegador aceita, e se solta ao sair
  const keys = await ev(page, 'JSON.stringify(window.__trava)');
  if (keys !== '["lock true","unlock","lock true","unlock"]') problem(`computador: a trava do Esc: ${keys}`);
  // dois cliques, o segundo antes da resposta do navegador: ele e a página ficam do mesmo lado
  await ev(page, `${BUTTON}.addEventListener('click', (e) => e.currentTarget.click(), { once: true }); true`);
  await click();
  await sleep(600);
  if ((await native()) !== (await isFull())) problem(`dois cliques: a tela cheia do navegador ${await native()}, e a da página ${await isFull()}`);
  if (await isFull()) { await click(); await until(page, '!document.fullscreenElement', 5000); }

  // sem ela
  await ev(page, 'Element.prototype.__cheia = Element.prototype.requestFullscreen; Element.prototype.requestFullscreen = undefined; true');
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  // da página normal, como ela abre: o botão está à vista sem rolar
  await size(SMALL);
  await ev(page, 'window.scrollTo({ top: 0, behavior: "instant" })');
  await steady(page);
  // ao estreitar a janela, a barra lateral do site ainda passa por cima do tabuleiro enquanto sai
  await until(page, `(() => { const r = ${BUTTON}.getBoundingClientRect(); return document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) === ${BUTTON}; })()`, 3000);
  await shot('celular-página');
  const first = await middle('.grid-cheia');
  if (!first.hit || first.y + first.h / 2 > SMALL.height) problem(`celular pequeno: o botão não está à vista sem rolar: ${JSON.stringify(first)}`);
  was = { box: await box(), scroll: 0, camera: await camera() };
  await click();
  await inside('celular pequeno', was, SMALL);
  await click();
  await outside('celular pequeno', was);
  was = await before('celular', PHONE);
  // fora da tela cheia, um dedo rola a página, e dois são do tabuleiro
  await pinches('fora da tela cheia');
  const [fx, fy] = (await free()) ?? [200, 600];
  await drag([[fx, fy]], [[fx, fy - 65]]);
  await sleep(300);
  if ((await scroll()) === was.scroll) problem('fora da tela cheia: um dedo não rola mais a página');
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
  await pinches('na tela cheia');
  if (kit.freeMode) {
    // no modo livre, o primeiro dedo pega a peça, e o segundo a larga onde estava
    await kit.freeMode(page, true);
    const at = await kit.point(page, `peca(${piece})`);
    const was = await orders();
    const one = [at.x, at.y];
    // o segundo dedo, num ponto que é do tabuleiro, e não de um botão por cima dele
    const two = await ev(page, `(() => { const c = document.getElementById(${JSON.stringify(canvas)}); for (const [dx, dy] of [[0, 60], [-60, 0], [0, -60], [-60, 60], [-60, -60], [0, 120], [0, -120]]) { const x = ${at.x} + dx, y = ${at.y} + dy; if (x > 10 && document.elementFromPoint(x, y) === c) return [x, y]; } return null; })()`);
    if (!two) return problem('modo livre: não há lugar no tabuleiro para o segundo dedo');
    await fingers('touchStart', [one]);
    await fingers('touchStart', [one, two]);
    await go([one, two], [[at.x, at.y - 40], [two[0], two[1] + 40]]);
    if ((await state(page)).levando) problem('modo livre: com o segundo dedo, a peça ainda vai com o primeiro');
    await fingers('touchEnd', []);
    await frame(page);
    await sleep(200);
    if ((await orders()) !== was) problem(`modo livre: a pinça sobre a peça mexeu nela: ${was} e ${await orders()}`);
    await kit.freeMode(page, false);
  }
  // o Esc solta a peça, e só depois sai
  await escape(page);
  if ((await state(page)).escolhida !== null || !(await isFull())) problem('celular: o primeiro Esc não soltou só a peça');
  // o Esc de um diálogo aberto é dele
  await ev(page, "(() => { const d = document.createElement('dialog'); d.id = 'p2-dialogo'; d.textContent = 'prova'; document.body.append(d); d.showModal(); return true; })()");
  await escape(page);
  if (!(await isFull())) problem('celular: o Esc do diálogo saiu da tela cheia');
  if (await ev(page, "(() => { const d = document.getElementById('p2-dialogo'); const open = d.open; d.remove(); return open; })()")) problem('celular: o Esc não fechou o diálogo');
  await escape(page);
  // sem a peça, a barra de cima é outra: o tamanho do tabuleiro já se conferiu nas outras saídas
  await outside('celular, pelo Esc', { ...was, box: null });

  await ev(page, 'Element.prototype.requestFullscreen = Element.prototype.__cheia; true');
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await size(DESKTOP);
  return 'computador, celular em pé e deitado, e recusa';
}

/** A `grid/`, só com o CSS: entrar, o Esc que solta a ferramenta, depois a peça, e só então sai, e o botão que sai. */
export async function checkGridFullScreen(page, say, STATE) {
  const ev = (e) => page.eval(e);
  const frame = () => ev('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  const isFull = () => ev("document.querySelector('.grid-jogo').hasAttribute('data-cheia')");
  const click = async () => {
    const at = await ev(`(() => { const b = ${BUTTON}; b.scrollIntoView({ block: 'center', behavior: 'instant' }); const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 });
    await frame();
  };
  const esc = async () => {
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await frame();
  };
  const held = async () => ({ tool: (await ev("document.getElementById('grid-area-explosao').getAttribute('aria-pressed')")) === 'true', piece: (await ev(STATE)).selecionada });
  if (await ev(`${BUTTON}.disabled`)) return say('tela cheia: o botão continuou desligado');
  await ev('Element.prototype.__cheia = Element.prototype.requestFullscreen; Element.prototype.requestFullscreen = undefined; true');
  await click();
  if (!(await isFull())) say('tela cheia: o botão não entrou');
  if (await ev(LOOSE)) say('tela cheia: o que ficou coberto ainda se alcança');
  // no celular, o tabuleiro fica com a altura: o aviso sai, e o registro vazio não guarda lugar
  for (const s of [SMALL, LYING]) {
    await page.send('Emulation.setDeviceMetricsOverride', s);
    await frame();
    const tall = await ev("document.querySelector('.grid-palco').getBoundingClientRect().height");
    if (tall < (s.height * 2) / 3) say(`tela cheia: em ${s.width} × ${s.height}, o tabuleiro ficou com ${Math.round(tall)}`);
  }
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await frame();
  // a peça: o clique no cartão de uma que esteja à vista
  for (let k = 0, n = (await ev(STATE)).pecas; k < n && (await held()).piece === null; k += 1) {
    const at = await ev(`(() => { const p = JSON.parse(centelhaGrid.peca(${k})); const c = document.getElementById('grid-tela'), r = c.getBoundingClientRect(); return p && document.elementFromPoint(r.x + p[0], r.y + p[1]) === c ? { x: r.x + p[0], y: r.y + p[1] } : null; })()`);
    if (!at) continue;
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', ...at });
    await frame();
    if ((await ev(STATE)).sob_o_ponteiro !== k) continue;
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1 });
    await frame();
  }
  if (!(await held()).tool) await ev("document.getElementById('grid-area-explosao').click()");
  let h = await held();
  if (!h.tool || h.piece === null) say(`tela cheia: era para ter ferramenta e peça: ${JSON.stringify(h)}`);
  await esc();
  h = await held();
  if (h.tool || h.piece === null || !(await isFull())) say(`tela cheia: o primeiro Esc tinha de soltar só a ferramenta: ${JSON.stringify(h)}`);
  await esc();
  h = await held();
  if (h.piece !== null || !(await isFull())) say(`tela cheia: o segundo Esc tinha de soltar só a peça: ${JSON.stringify(h)}`);
  await esc();
  if (await isFull()) say('tela cheia: o Esc sem nada para soltar não saiu');
  await click();
  await click();
  if (await isFull()) say('tela cheia: o botão não saiu');
  if (await ev(INERT)) say('tela cheia: ficou parte da página desligada');
  await ev('Element.prototype.requestFullscreen = Element.prototype.__cheia; true');
}
