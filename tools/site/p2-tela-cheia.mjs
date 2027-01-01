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
const LOOSE = "[...document.querySelectorAll('a[href], button, input, select, textarea, summary, [tabindex]')].filter((e) => !e.closest('.grid-jogo, .grid-jogo[data-gaveta] ~ .grid-gaveta, [inert], dialog') && e.checkVisibility()).length";
const INERT = "document.querySelectorAll('[inert]').length";
const BUTTON = "document.querySelector('.grid-cheia')";
/** O meio do que `selector` acha, o tamanho dele, e se é ele mesmo que está ali, e não algo por cima. */
const middleOf = (selector) => `(() => { const e = document.querySelector(${JSON.stringify(selector)}); const r = e.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; return { x, y, w: r.width, h: r.height, hit: e.contains(document.elementFromPoint(x, y)) }; })()`;

/** `kit`: os gestos da página. `piece`: a peça a escolher. `need`: os controles que têm de estar à mão. `name`: o nome das imagens. */
export async function checkFullScreen({ page, kit, canvas, piece, need, name, problem }) {
  const { ev, frame, steady, until, state, tap, escape } = kit;
  const inert = await ev(page, INERT);
  const size = (s) => page.send('Emulation.setDeviceMetricsOverride', s);
  const isFull = () => ev(page, "document.querySelector('.grid-jogo').hasAttribute('data-cheia')");
  const native = () => ev(page, '!!document.fullscreenElement');
  const middle = (selector) => ev(page, middleOf(selector));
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
    const spot = await ev(page, `(() => { const c = document.getElementById(${JSON.stringify(canvas)}), r = c.getBoundingClientRect(); const ok = (x, y) => y > 4 && y < innerHeight - 4 && document.elementFromPoint(x, y) === c; for (const m of [70, 55, 40]) for (let y = Math.min(r.bottom, innerHeight) - m - 5; y > r.top + m; y -= 10) for (const x of [r.x + r.width / 2, r.x + m + 5, r.right - m - 5]) if ([[0, 0], ...[m * 0.4, m].flatMap((d) => [[-d, 0], [d, 0], [0, -d], [0, d]])].every(([a, b]) => ok(x + a, y + b))) return [x, y, m]; return null; })()`);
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
  // soltar a peça e escolhê-la de novo não tira o tabuleiro do lugar
  const held = await box();
  for (const [what, act] of [['soltar', () => ev(page, "document.querySelector('#mesa-soltar, #jogador-soltar').click()")], ['escolher', () => kit.choose(page, piece)]]) {
    await act();
    await steady(page);
    if ((await box()) !== held) problem(`computador: ${what} a peça na tela cheia levou o tabuleiro de ${held} para ${await box()}`);
  }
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

/**
 * A gaveta dos painéis, só com o CSS: em cada janela, ela abre pelo botão com o foco no fechar, não toca o tabuleiro, deixa a
 * peça escolhida à vista e fecha pelo ✕, pelo Esc e arrastada, com o foco de volta no botão e a câmera onde estava. `label` é
 * o que o botão diz, `reach` os controles que têm de estar à mão nela, `fill` mexe num formulário e devolve como ele ficou.
 */
export async function checkDrawer({ page, kit, canvas, piece, name, problem, label, reach, fill = null }) {
  const { ev, frame, steady, state, tap, escape } = kit;
  const shot = async (what) => { if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `${name}-gaveta-${what}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64')); };
  const at = (selector) => ev(page, `(() => { const e = document.querySelector(${JSON.stringify(selector)}); if (!e) return null; const r = e.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; const over = document.elementFromPoint(x, y); return { x, y, w: r.width, h: r.height, hit: over === e || e.contains(over) }; })()`);
  const rect = (selector) => ev(page, `(() => { const r = document.querySelector(${JSON.stringify(selector)}).getBoundingClientRect(); return { x: r.x, y: r.y, r: r.right, b: r.bottom }; })()`);
  const isOpen = () => ev(page, "document.querySelector('.grid-jogo').hasAttribute('data-gaveta')");
  const isFull = () => ev(page, "document.querySelector('.grid-jogo').hasAttribute('data-cheia')");
  const focus = () => ev(page, "document.activeElement.id || document.activeElement.className");
  const press = async (selector) => { const p = await at(selector); if (!p?.hit) problem(`gaveta: ${selector} não está à mão: ${JSON.stringify(p)}`); if (p) await tap(page, p); await frame(page); };
  // o ponto do chão no meio da vista e a escala dela, do meio do tabuleiro e pela altura dele
  const camera = () => ev(page, `(() => { const c = document.getElementById(${JSON.stringify(canvas)}), h = c.clientHeight, w = c.clientWidth; return [[0, 0], [500, 500]].flatMap(([x, y]) => { const p = JSON.parse(window.${kit.api}.tela(x, y)); return [(p[0] - w / 2) / h, p[1] / h]; }); })()`);
  const same = (a, b) => a.every((v, i) => Math.abs(v - b[i]) < 0.01);
  const seen = async (what) => {
    const p = await kit.point(page, `peca(${piece})`);
    const c = await rect(`#${canvas}`);
    if (!(p && p.x > c.x && p.x < c.r && p.y > c.y && p.y < c.b)) problem(`gaveta: ${what}: a peça escolhida ficou fora do tabuleiro: ${JSON.stringify([p, c])}`);
  };
  const shut = async (what, was) => {
    await steady(page);
    if (await isOpen()) return problem(`gaveta: ${what}: não fechou`);
    if (!(await isFull())) problem(`gaveta: ${what}: saiu da tela cheia junto`);
    if ((await focus()) !== 'grid-gaveta-abrir') problem(`gaveta: ${what}: o foco foi para ${await focus()}`);
    const loose = await ev(page, LOOSE);
    if (loose) problem(`gaveta: ${what}: ${loose} controles cobertos ainda se alcançam`);
    if (!same(await camera(), was)) problem(`gaveta: ${what}: a câmera era ${was} e ficou ${await camera()}`);
    if ((await state(page)).escolhida !== piece) problem(`gaveta: ${what}: a peça se soltou`);
  };

  if (await ev(page, "document.getElementById('grid-gaveta-abrir').checkVisibility() || document.querySelector('.gaveta-topo').checkVisibility()")) problem('gaveta: ela aparece fora da tela cheia');
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  if ((await state(page)).escolhida !== piece) await kit.choose(page, piece);
  await ev(page, `(() => { const c = document.getElementById(${JSON.stringify(canvas)}); window.__perdas = 0; c.addEventListener('webglcontextlost', () => { window.__perdas += 1; }); window.__tela = c; Element.prototype.__cheia = Element.prototype.requestFullscreen; Element.prototype.requestFullscreen = undefined; return true; })()`);
  const filled = fill ? await fill() : null;
  await ev(page, `${BUTTON}.click()`);
  for (const [what, s] of [['computador', DESKTOP], ['em pé', SMALL], ['deitado', LYING]]) {
    await page.send('Emulation.setDeviceMetricsOverride', s);
    await page.send('Emulation.setTouchEmulationEnabled', { enabled: s.mobile, maxTouchPoints: 5 });
    await steady(page);
    const was = await camera();
    const whole = await rect('.grid-palco');
    if ((await ev(page, "document.getElementById('grid-gaveta-abrir').textContent")) !== label) problem(`gaveta: o botão diz ${await ev(page, "document.getElementById('grid-gaveta-abrir').textContent")}`);
    await press('#grid-gaveta-abrir');
    await steady(page);
    if (!(await isOpen())) { problem(`gaveta: ${what}: o botão não abriu`); continue; }
    if ((await focus()) !== 'btn gaveta-fecha') problem(`gaveta: ${what}: o foco foi para ${await focus()}`);
    const [board, drawer] = [await rect('.grid-palco'), await rect('#grid-gaveta')];
    if (board.r > drawer.x + 1 && board.b > drawer.y + 1) problem(`gaveta: ${what}: ela tapa o tabuleiro: ${JSON.stringify([board, drawer])}`);
    if (what === 'em pé' ? drawer.x !== 0 || drawer.b !== s.height : drawer.r !== s.width || drawer.y !== 0) problem(`gaveta: ${what}: ela está em ${JSON.stringify(drawer)}`);
    await seen(what);
    for (const id of ['.gaveta-fecha', ...reach]) {
      const p = await at(id);
      if (!p?.hit || Math.min(p.w, p.h) < 44) problem(`gaveta: ${what}: ${id} não está à mão, ou é pequeno: ${JSON.stringify(p)}`);
    }
    await shot(what);
    // os atalhos: o título fica embaixo da faixa do alto, ou a gaveta já está no fim
    for (const id of await ev(page, "[...document.querySelectorAll('#grid-gaveta [data-ir]')].map((b) => b.dataset.ir)")) {
      await press(`#grid-gaveta [data-ir="${id}"]`);
      // ela rola macio: espera parar
      for (let k = 0, y = null; k < 40; k += 1) { const now = await ev(page, "document.getElementById('grid-gaveta').scrollTop"); if (now === y) break; y = now; await sleep(60); }
      const ok = await ev(page, `(() => { const g = document.getElementById('grid-gaveta'); const d = document.getElementById(${JSON.stringify(id)}).getBoundingClientRect().top - g.querySelector('.gaveta-topo').getBoundingClientRect().bottom; return Math.abs(d) < 2 || (d > 0 && g.scrollTop + g.clientHeight >= g.scrollHeight - 2) ? '' : [d, g.scrollTop, g.clientHeight, g.scrollHeight].join(); })()`);
      if (ok) problem(`gaveta: ${what}: o atalho não levou a ${id}: ${ok}`);
    }
    // ela guarda onde estava rolada: na janela seguinte, do começo
    await ev(page, "document.getElementById('grid-gaveta').scrollTop = 0; true");
    await press('.gaveta-fecha');
    await shut(`${what}, pelo ✕`, was);
    if (JSON.stringify(await rect('.grid-palco')) !== JSON.stringify(whole)) problem(`gaveta: ${what}: o tabuleiro não voltou ao tamanho`);
    await press('#grid-gaveta-abrir');
    if (fill) await ev(page, "document.getElementById('mesa-acao-preparo').focus(); true");
    await escape(page);
    await shut(`${what}, pelo Esc`, was);
    // e o de um diálogo também não é dela
    await press('#grid-gaveta-abrir');
    await ev(page, "(() => { const d = document.createElement('dialog'); d.id = 'p2-dialogo'; d.textContent = 'prova'; document.body.append(d); d.showModal(); return true; })()");
    await escape(page);
    if (!(await isOpen())) problem(`gaveta: ${what}: o Esc do diálogo a fechou`);
    await ev(page, "document.getElementById('p2-dialogo').remove(); document.querySelector('.gaveta-fecha').click(); true");
    await shut(`${what}, depois do diálogo`, was);
    // o Esc do menu do tabuleiro é dele: na página do Mestre, onde a peça escolhida sempre tem menu
    if (fill && !s.mobile) {
      await press('#grid-gaveta-abrir');
      await tap(page, await kit.point(page, `peca(${piece})`), 0, 'right');
      const menu = () => ev(page, "!!document.querySelector('.grid-menu:not([hidden])')");
      if (!(await menu())) problem('gaveta: o menu não abriu com ela aberta');
      await escape(page);
      if ((await menu()) || !(await isOpen())) problem('gaveta: o Esc do menu tinha de fechar só ele');
      await press('.gaveta-fecha');
      await shut('depois do menu', was);
    }
    // arrastada para fora
    await press('#grid-gaveta-abrir');
    const x = await rect('.gaveta-topo');
    const from = { x: x.x + 4, y: x.y + 4 };
    const to = what === 'em pé' ? { x: from.x, y: from.y + 60 } : { x: from.x + 60, y: from.y };
    if (s.mobile) for (const [type, p] of [['touchStart', from], ['touchMove', to], ['touchEnd', null]]) await page.send('Input.dispatchTouchEvent', { type, touchPoints: p ? [p] : [] });
    else for (const [type, p] of [['mousePressed', from], ['mouseMoved', to], ['mouseReleased', to]]) await page.send('Input.dispatchMouseEvent', { type, ...p, button: 'left', buttons: 1, clickCount: 1 });
    await frame(page);
    await shut(`${what}, arrastada`, was);
  }
  // a peça que o tabuleiro menor cortaria: a câmera a traz, e volta ao fechar
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await page.send('Emulation.setDeviceMetricsOverride', { ...DESKTOP, width: 1000 });
  await steady(page);
  const spot = await ev(page, `(() => { const c = document.getElementById(${JSON.stringify(canvas)}), r = c.getBoundingClientRect(); for (let y = r.top + 20; y < r.bottom; y += 10) for (let x = r.x + 20; x < r.right; x += 10) if (document.elementFromPoint(x, y) === c) return { x, y }; return null; })()`);
  // cada vez mais de perto, até a peça ficar na beira: a câmera não passa da beira do mapa
  const left = async () => (await rect(`#${canvas}`)).r - ((await kit.point(page, `peca(${piece})`))?.x ?? NaN);
  let gone = await left();
  for (let k = 0; k < 5 && !(gone < 150); k += 1) {
    await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', ...spot, deltaX: 0, deltaY: -240 });
    await frame(page);
    const by = (await left()) - 40;
    if (Number.isNaN(by)) break;
    for (const [type, x] of [['mousePressed', spot.x], ['mouseMoved', spot.x + by / 2], ['mouseMoved', spot.x + by], ['mouseReleased', spot.x + by]]) { await page.send('Input.dispatchMouseEvent', { type, x, y: spot.y, modifiers: 8, button: 'left', buttons: 1, clickCount: 1 }); await frame(page); }
    gone = await left();
  }
  const aside = await camera();
  if (!(gone < 150)) problem(`gaveta: a prova não levou a peça para o lado: ${gone}`);
  await press('#grid-gaveta-abrir');
  await steady(page);
  await seen('com a peça de lado');
  await press('.gaveta-fecha');
  await shut('com a peça de lado', aside);
  // aberta, ela sai junto com a tela cheia, e os painéis voltam a ser os da página, com o formulário como estava
  await press('#grid-gaveta-abrir');
  await ev(page, `${BUTTON}.click()`);
  await frame(page);
  if ((await isFull()) || (await isOpen())) problem('gaveta: ela ficou depois da tela cheia');
  if (await ev(page, "document.getElementById('grid-gaveta').matches('[inert]') || document.getElementById('grid-gaveta-abrir').getAttribute('aria-expanded') !== 'false'")) problem('gaveta: ela ficou desligada na página');
  if (fill && JSON.stringify(await fill(true)) !== JSON.stringify(filled)) problem(`gaveta: o formulário era ${JSON.stringify(filled)} e ficou ${JSON.stringify(await fill(true))}`);
  if (await ev(page, `window.__perdas || window.__tela !== document.getElementById(${JSON.stringify(canvas)}) || window.__tela.getContext('webgl2').isContextLost()`)) problem('gaveta: o tabuleiro se refez');
  await ev(page, 'Element.prototype.requestFullscreen = Element.prototype.__cheia; true');
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  // com a tela cheia do navegador, os painéis aparecem nela
  await ev(page, "navigator.keyboard && (navigator.keyboard.lock = async () => {}); true");
  await press('.grid-cheia');
  if (!(await kit.until(page, '!!document.fullscreenElement', 5000))) problem('gaveta: o navegador não entrou na tela cheia dele');
  await press('#grid-gaveta-abrir');
  if (!(await at('.gaveta-fecha')).hit) problem('gaveta: na tela cheia do navegador, ela não aparece');
  await press('.grid-cheia');
  await kit.until(page, '!document.fullscreenElement', 5000);
  return 'nas três janelas, pelo ✕, pelo Esc e arrastada';
}

/** A `grid/`, só com o CSS: entrar, o Esc que solta a ferramenta, depois a peça, e só então sai, e o botão que sai. */
export async function checkGridFullScreen(page, say, STATE) {
  const ev = (e) => page.eval(e);
  const frame = () => ev('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
  const isFull = () => ev("document.querySelector('.grid-jogo').hasAttribute('data-cheia')");
  // Refeita com o foco nela, a fita leva a página de volta à célula, numa rolagem suave que o `scrollIntoView` não cancela: o
  // clique medido no meio dela cai onde o botão já não está. Mede com a página parada por seis quadros, e o botão à vista
  const still = () => ev(`new Promise((ok) => {
    const b = ${BUTTON}, end = performance.now() + 5000;
    const top = () => b.getBoundingClientRect().y;
    let was = NaN, same = 0;
    const go = () => {
      const y = top();
      same = Math.abs(y - was) < 0.5 ? same + 1 : 0;
      was = y;
      if (same >= 6 && y >= 0 && y < innerHeight - 40) return ok(true);
      if (performance.now() > end) return ok(false);
      if (same >= 6) { b.scrollIntoView({ block: 'center', behavior: 'instant' }); same = 0; }
      requestAnimationFrame(go);
    };
    requestAnimationFrame(go);
  })`);
  const click = async () => {
    if (!(await still())) say('tela cheia: a página não parou com o botão à vista');
    const at = await ev(middleOf('.grid-cheia'));
    if (!at.hit) say('tela cheia: o botão está tapado');
    for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: at.x, y: at.y, button: 'left', clickCount: 1 });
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
