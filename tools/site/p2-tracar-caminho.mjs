// O caminho traçado ponto a ponto pelos botões do tabuleiro, nas duas telas do combate: "Traçar caminho", "Ir" e "Limpar
// caminho", e o ponto que se arrasta ou se tira. Os lugares vêm de quem chama, livres no mapa da fixture.

const HOW_MOVED = 'Caminho com o ponto aqui: ';
const KEPT = 'A peça não chega a esse ponto: ele volta para onde estava.';
const OUTSIDE = 'Fora do tabuleiro: o ponto volta para onde estava.';
const q = JSON.stringify;
const near = (p, [x, y], far = 14) => !!p && Math.hypot(p[0] - x, p[1] - y) <= far;

/**
 * `pre`: o começo dos `id` da página. `piece`: a peça que anda. `stops`: três lugares livres; `other`, um quarto; `wall`, um
 * onde ninguém cabe; `card`, uma peça de outro. `sent()`: as intenções que saíram. `disturb()`: muda a mesa sem mexer na peça
 * escolhida, e volta quando a tela a recebeu. `told()`: a última fala. `kind`: o tipo da jogada (`mover` ou `ordem`).
 */
export async function checkTrace({ page, kit, pre, piece, stops, other, wall, card, sent, disturb, told, kind, problem }) {
  const { ev, state, frame, hover, tap, mouse, escape, away, box, point, steady } = kit;
  const id = (name) => `document.getElementById(${q(`${pre}-${name}`)})`;
  const button = (name) => ev(page, `(() => { const e = ${id(name)}, r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2; return { x, y, hand: document.elementFromPoint(x, y) === e, on: e.getAttribute('aria-pressed'), off: e.getAttribute('aria-disabled') }; })()`);
  const push = async (name) => { const b = await button(name); if (!b.hand) problem(`o botão ${name} não está à mão`); await tap(page, b); return button(name); };
  const barHidden = () => ev(page, `${id('caminho')}.hidden`);
  const focused = () => ev(page, 'document.activeElement?.id');
  const at = async ([x, y]) => (await point(page, `tela(${x}, ${y})`)) ?? (problem(`o ponto (${x}, ${y}) está fora da tela`), { x: 2, y: 2 });
  const passes = async () => (await state(page)).passagens;
  const same = async (want, why) => { const now = await passes(); if (now.length !== want.length || !want.every((p, i) => near(now[i], p))) problem(`${why}: os pontos são ${q(now)}, e eram ${q(want)}`); };
  const pause = () => new Promise((ok) => setTimeout(ok, 450));
  // pega o ponto em `from`, leva até `to` e para, sem soltar
  const pull = async (from, to) => {
    await mouse(page, 'mousePressed', from, { buttons: 1 });
    await mouse(page, 'mouseMoved', { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 }, { buttons: 1 });
    await mouse(page, 'mouseMoved', to, { buttons: 1 });
    await frame(page);
    return state(page);
  };
  const drop = async (to) => { await mouse(page, 'mouseReleased', to); await frame(page); };
  const none = async (n, why) => { const now = await sent(); if (now.length !== n) problem(`${why} mandou ${q(now.slice(n))}`); };

  await kit.release(page);
  if (!(await barHidden())) problem('sem peça escolhida, a barra do caminho aparece');
  if (!(await kit.choose(page, piece))) return '';
  await away(page);
  await steady(page);
  const board = q(await box(page));
  if (await barHidden()) problem('com a peça escolhida, a barra do caminho não aparece');
  const count = (await sent()).length;
  if ((await button('ir')).off !== 'true' || (await button('limpar')).off !== 'true') problem('sem ponto nenhum, Ir e Limpar parecem valer');
  await push('ir');
  await none(count, 'Ir sem ponto nenhum');

  // cada clique põe um ponto, e nada sai
  if ((await push('tracar')).on !== 'true') problem('o Traçar caminho não ligou');
  for (const p of stops) {
    const spot = await at(p);
    const seen = (await hover(page, spot)).previa;
    if (!seen?.ok || !/^Ponto de passagem: /.test(seen.texto)) problem(`a prévia em ${p}: ${q(seen)}`);
    await tap(page, spot);
  }
  await same(stops, 'três cliques');
  await none(count, 'pôr os pontos');
  if ((await button('ir')).off !== 'false' || (await button('limpar')).off !== 'false') problem('com pontos, Ir e Limpar estão apagados');
  if (q(await box(page)) !== board) problem('traçar moveu o tabuleiro');

  // o clique em cima de outra peça tem resposta: o ponto, ou por que não
  const over = await point(page, `peca(${card})`);
  if (over) {
    await tap(page, over);
    const now = await passes();
    if (now.length === 4) { await pause(); await escape(page); } else if (now.length !== 3 || !/^(A peça não chega|O caminho já passa)/.test((await told()) ?? '')) problem(`o clique na peça ${card} ficou mudo: ${q([now, await told()])}`);
    if ((await state(page)).escolhida !== piece) problem(`o clique na peça ${card} trocou a escolhida`);
  } else problem(`a peça ${card} está fora da tela`);
  await same(stops, 'depois do clique na peça');

  // arrastar o do meio: a câmera não se mexe, a régua fala do caminho inteiro, e só ele muda
  const from = await at(stops[1]);
  const to = await at(other);
  let s = await pull(from, to);
  if (!s.arrastando || !s.previa?.ok || !s.previa.texto.startsWith(HOW_MOVED)) problem(`no arrasto: ${q([s.arrastando, s.previa])}`);
  await drop(to);
  const moved = [stops[0], other, stops[2]];
  await same(moved, 'o ponto arrastado');
  if (q(await at(stops[1])) !== q(from)) problem('arrastar o ponto moveu a câmera');

  // onde a peça não chega, fora do tabuleiro, com o ponteiro perdido e com Esc: ele volta
  const held = await at(other);
  const bad = await at(wall);
  s = await pull(held, bad);
  if (s.previa?.ok !== false) problem(`a prévia do ponto no muro: ${q(s.previa)}`);
  await drop(bad);
  await same(moved, 'solto no muro');
  if ((await told()) !== KEPT) problem(`solto no muro, a tela diz ${q(await told())}`);
  const b = await box(page);
  const out = { x: b.x + b.w / 2, y: Math.max(1, b.y - 6) };
  await pull(held, out);
  await drop(out);
  await same(moved, 'solto fora do tabuleiro');
  if ((await told()) !== OUTSIDE) problem(`solto fora, a tela diz ${q(await told())}`);
  const spare = await at(stops[1]);
  // o arrasto acaba no meio, e soltar o botão depois não é clique
  const ends = async (why, stopIt) => {
    if (!(await pull(held, spare)).arrastando) problem(`${why}: o arrasto não começou`);
    await stopIt();
    await frame(page);
    if ((await state(page)).arrastando) problem(`${why}: o arrasto não acabou`);
    await drop(spare);
    await same(moved, why);
    if ((await state(page)).escolhida !== piece) problem(`${why}: a peça foi solta`);
    if (q(await at(other)) !== q(held)) problem(`${why}: a câmera se mexeu`);
  };
  const canvas = id('tela');
  await ev(page, `${canvas}.addEventListener('pointerdown', (e) => { window.__dedo = e.pointerId; }, true)`);
  await ends('o ponteiro perdido', async () => { await ev(page, `${canvas}.releasePointerCapture(window.__dedo)`); await mouse(page, 'mouseMoved', { x: spare.x + 1, y: spare.y }, { buttons: 1 }); });
  await ends('o Esc no arrasto', () => escape(page));
  const before = (await sent()).length;
  let own = 0;
  await ends('a mesa que muda no arrasto', async () => { own = (await disturb()) ?? 0; });
  await none(before + own, 'a mesa que muda no arrasto');

  // o clique num ponto o tira; o segundo clique de um clique duplo no chão, não
  await pause();
  const third = await at(stops[2]);
  if (!(await hover(page, third)).previa?.texto.startsWith('Clique para tirar o ponto 3')) problem(`sobre o ponto 3: ${q((await state(page)).previa)}`);
  await tap(page, await at(moved[0]));
  await same(moved.slice(1), 'tirar o primeiro');
  // o segundo clique 120 ms depois do primeiro, com a página travada por 600 ms entre os dois: o ponto fica. As horas vão no
  // próprio pedido, e a máquina lenta não as muda
  const quick = async (why, type, first, second) => {
    await ev(page, `(() => { const seen = window.__p2duplo = []; const on = (e) => { const now = performance.now(); seen.push([e.timeStamp, now]); if (seen.length === 1) while (performance.now() < now + 600); }; window.addEventListener(${q(type)}, on, { once: true }); window.addEventListener(${q(second === enter ? 'keydown' : 'pointerup')}, (e) => { if (seen.length === 1 && e.timeStamp > seen[0][0]) on(e); }); })()`);
    const start = Date.now() / 1000;
    await Promise.all([...first(start), ...second(start + 0.12)]);
    await frame(page);
    const [one, two] = await ev(page, 'window.__p2duplo');
    if (!two || Math.abs(two[0] - one[0] - 120) > 30 || two[1] - one[1] < 600) problem(`${why}: a prova não vale, as horas foram ${q([one, two])}`);
  };
  const clicks = (spot, clickCount) => (timestamp) => ['mousePressed', 'mouseReleased'].map((type) => page.send('Input.dispatchMouseEvent', { type, ...spot, button: 'left', buttons: type === 'mousePressed' ? 1 : 0, clickCount, timestamp }));
  const enter = (timestamp) => ['keyDown', 'keyUp'].map((type) => page.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13, timestamp }));
  const put = [...moved.slice(1), stops[0]];
  const ground = await at(stops[0]);
  // cada caso começa com os mesmos três pontos, também depois de um que falhou
  const again = async (why) => {
    for (let n = (await passes()).length; n > put.length; n--) await escape(page);
    if ((await passes()).length < put.length) await tap(page, ground);
    await same(put, why);
  };
  await hover(page, ground);
  await quick('o clique duplo no chão', 'pointerup', clicks(ground, 1), clicks(ground, 2));
  await same(put, 'o clique duplo no chão');
  await again('depois do clique duplo');
  // o Enter duas vezes, um passo acima do último ponto
  await ev(page, `${id('tela')}.focus({ preventScroll: true })`);
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'ArrowUp', code: 'ArrowUp', windowsVirtualKeyCode: 38 });
  await frame(page);
  await quick('o Enter duas vezes', 'keydown', enter, enter);
  if ((await passes()).length !== 4) problem(`o Enter duas vezes: os pontos são ${q(await passes())}, e eram 4`);
  await again('Esc depois do Enter');
  // o ponto posto pelo menu, e um clique nele logo em seguida
  await tap(page, spare, 0, 'right');
  const line = await ev(page, `(() => { const r = [...document.querySelectorAll('.grid-menu:not([hidden]) [data-linha]')].find((e) => e.textContent.startsWith('Pôr ponto de passagem'))?.getBoundingClientRect(); return r && { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  if (line) {
    await quick('o ponto do menu', 'click', clicks(line, 1), clicks(spare, 1));
    await same([...put, stops[1]], 'o ponto do menu');
  } else problem('o menu não tem a linha do ponto de passagem');
  await again('Esc depois do ponto do menu');
  // dois cliques separados, com mais de 400 ms entre eles: o segundo tira o ponto
  await tap(page, spare);
  await same([...put, stops[1]], 'o primeiro de dois cliques separados');
  await pause();
  await tap(page, spare);
  await same(put, 'o segundo de dois cliques separados');
  // Esc: o último ponto, o modo, a peça
  await escape(page);
  await same(moved.slice(1), 'Esc com três pontos');
  await push('limpar');
  await same([], 'Limpar');
  if ((await focused()) !== `${pre}-tela`) problem(`depois do Limpar, o foco está em ${await focused()}`);
  if (!(await state(page)).tracando) problem('Limpar desligou o Traçar caminho');
  await escape(page);
  s = await state(page);
  if (s.tracando || s.escolhida !== piece) problem(`Esc sem pontos: ${q([s.tracando, s.escolhida])}`);

  // desligado, os pontos ficam, e ainda se arrastam
  await push('tracar');
  for (const p of stops) await tap(page, await at(p));
  await push('tracar');
  await same(stops, 'desligar o Traçar caminho');
  await pull(await at(stops[1]), await at(other));
  await drop(await at(other));
  await same(moved, 'arrastar com o Traçar caminho desligado');

  // Ir, com um clique duplo: uma jogada só, por todos os pontos, e o foco no tabuleiro
  await push('tracar');
  const n = (await sent()).length;
  const real = await passes();
  const go = await button('ir');
  await hover(page, go);
  for (const clickCount of [1, 2]) for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: go.x, y: go.y, button: 'left', buttons: type === 'mousePressed' ? 1 : 0, clickCount });
  await kit.settle(page);
  const out2 = (await sent()).slice(n);
  const route = (out2[0]?.rota ?? out2[0]?.ordem?.pontos ?? []).map(String);
  const order = real.map((p) => route.indexOf(String(p)));
  if (out2.length !== 1 || out2[0].tipo !== kind || out2[0].peca !== piece || order.some((i, k) => i < 0 || i <= (order[k - 1] ?? -1)) || order.at(-1) !== route.length - 1) problem(`Ir mandou ${q(out2)}, e os pontos eram ${q(real)}`);
  s = await state(page);
  if (s.passagens.length || s.tracando || (await focused()) !== `${pre}-tela`) problem(`depois do Ir: ${q([s.passagens, s.tracando, await focused()])}`);
  if (q(await box(page)) !== board) problem('o Ir moveu o tabuleiro');
  await kit.release(page);
  return `${route.length} pontos na jogada`;
}

/**
 * A mesa que muda no meio do arrasto de um ponto, com o "Traçar caminho" ligado: o arrasto acaba, nada sai e a câmera não se
 * mexe. `shakes`: `{ why, act, keeps }`, com o que muda a mesa e quantas jogadas de outro gesto isso conta em `sent()`. Os pontos
 * ficam (`keeps`), ou somem com a peça escolhida que saiu do lugar. `stops`: dois lugares livres; `other`, para onde se arrasta.
 */
export async function checkPull({ page, kit, pre, piece, stops, other, sent, shakes, problem }) {
  const { ev, state, frame, tap, mouse, point } = kit;
  const at = async ([x, y]) => (await point(page, `tela(${x}, ${y})`)) ?? (problem(`o ponto (${x}, ${y}) está fora da tela`), { x: 2, y: 2 });
  for (const { why, act, keeps } of shakes) {
    await kit.settle(page);
    if (!(await kit.choose(page, piece))) return;
    await kit.press(page, pre === 'mesa' ? 'mesa-tracar' : 'tracar');
    for (const p of stops) await tap(page, await at(p));
    const set = (await state(page)).passagens;
    if (set.length !== 2 || !set.every((p, i) => near(p, stops[i]))) problem(`${why}: os pontos de antes são ${q(set)}`);
    const [from, to] = [await at(stops[1]), await at(other)];
    await mouse(page, 'mousePressed', from, { buttons: 1 });
    await mouse(page, 'mouseMoved', { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 }, { buttons: 1 });
    await mouse(page, 'mouseMoved', to, { buttons: 1 });
    await frame(page);
    if (!(await state(page)).arrastando) problem(`${why}: o arrasto não começou`);
    const n = (await sent()).length;
    const own = (await act()) ?? 0;
    await frame(page);
    if ((await state(page)).arrastando) problem(`${why}: o arrasto não acabou`);
    await mouse(page, 'mouseReleased', to);
    await kit.settle(page);
    await frame(page);
    const s = await state(page);
    if (q(s.passagens) !== q(keeps ? set : [])) problem(`${why}: os pontos ficaram ${q(s.passagens)}, e eram ${q(set)}`);
    if (s.escolhida !== piece) problem(`${why}: a escolhida é ${s.escolhida}`);
    const out = await sent();
    if (out.length !== n + own) problem(`${why}: saiu ${q(out.slice(n))}`);
    if (q(await at(other)) !== q(to)) problem(`${why}: a câmera se mexeu`);
    await kit.release(page);
    if (await ev(page, `document.getElementById(${q(`${pre}-tracar`)}).getAttribute('aria-pressed')`) === 'true') problem(`${why}: soltar a peça não desligou o Traçar caminho`);
  }
}
