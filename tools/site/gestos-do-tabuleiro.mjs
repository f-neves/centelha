// Os gestos do tabuleiro do combate, no navegador: os do Mestre (`mesa/combate/`) e os de quem joga (`mesa/jogador/`).
//
// Servem à Prova 2 e a quem conduz a página publicada. O módulo não abre navegador, não sabe de sessão e não faz pedido: usa
// os mesmos cliques, teclas e campos de quem está na mesa, e lê só a página, `window.centelhaMesa` e `window.centelhaJogador`.
//
//   const mestre = masterGestures({ problem });
//   await mestre.move(page, 3, [600, 420], { stops: [[850, 200], [850, 420]] });
//
// `page` precisa de `eval(expressão)`, que espera promessas e devolve o valor, e de `send(método, parâmetros)` do CDP: é a
// página do `cdp.mjs`. Lugares em cm do mapa, `[x, y]`; muros pelo número de `portas[].muro` do estado.
//
// O retorno de um gesto que muda a mesa:
//   Mestre   { before, after, sent, replies, lines }: o estado antes e depois, as intenções e as respostas desta janela, e as
//            linhas novas do registro (que contam também o que veio de outra janela no meio do gesto)
//   jogador  { before, after, said }: o estado antes e depois, e a fala da página. Ela não expõe o que mandou
//   null     o gesto não saiu da página, e o motivo foi para `problem`
// A recusa do servidor não é `null`: está em `replies` e `lines`, ou em `said`. O gesto volta quando a página para de esperar e
// de animar, ou quando `ms` acaba, o que também vai para `problem`.
//
// `problem(texto)` anota; sem ele, o gesto lança um erro. O texto leva o número da peça ou do muro, o lugar e o que estava sob
// o ponteiro: nunca nome de peça, anotação ou registro, que quem joga não pode ler.
//
// `proof`: o modo da Prova 2. Lá a peça tapada ou fora da tela é falha: nada gira nem afasta a câmera para a achar (o `seek` do
// jogador sempre girou, e gira), e o texto do problema traz o que a tela dizia.

/** A dica do caminho, que a tela põe no registro uma vez. */
export const HOW = '“Traçar caminho”, ou Shift e clique, põe pontos de passagem. Esc tira o último ponto.';
/** O estado da tela do Mestre, sem a dica no registro; `null` antes de a tela abrir. */
export const MASTER_STATE = `(window.centelhaMesa ? ((s) => ({ ...s, registro: s.registro.filter((l) => l !== ${JSON.stringify(HOW)}) }))(JSON.parse(window.centelhaMesa.estado())) : null)`;
/** O estado da tela do jogador. */
export const PLAYER_STATE = '(window.centelhaJogador ? JSON.parse(window.centelhaJogador.estado()) : null)';

const SHIFT = 8;
const TURNS = 8;
const TRIES = 3;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const q = JSON.stringify;
const raise = (text) => { throw new Error(text); };
/** `[x, y]` a até `far` cm de `to`: o ponteiro cai num pixel, que vale alguns centímetros. */
const near = (p, to, far = 12) => !!p && Math.hypot(p[0] - to[0], p[1] - to[1]) <= far;
/** As linhas novas: uma antiga pode ter mudado no lugar (a que conta os Ticks seguidos), e vem junto. */
const fresh = (was, now) => { let i = 0; while (i < was.length && was[i] === now[i]) i += 1; return now.slice(i); };

/** O menu do tabuleiro aberto: `{ title, who, rows: [{ text, price, off, master, focus, x, y, hand }] }`; `null` se não há um. */
export const readMenu = (page) => page.eval(`(() => {
  const m = document.querySelector('.grid-menu:not([hidden])');
  if (!m) return null;
  const say = (e, s) => e.querySelector(s)?.textContent ?? null;
  const rows = [...m.querySelectorAll('[data-linha]')].map((e) => {
    const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
    return { text: say(e, '.grid-menu-texto'), price: say(e, '.grid-menu-preco'), off: e.getAttribute('aria-disabled') === 'true', master: e.hasAttribute('data-mestre'), focus: document.activeElement === e, x, y, h: r.height, hand: e.contains(document.elementFromPoint(x, y)) };
  });
  const b = m.getBoundingClientRect();
  return { title: say(m, '.grid-menu-nome'), who: say(m, '.grid-menu-quem'), rows, box: [b.left, b.top, b.right, b.bottom], window: [innerWidth, innerHeight] };
})()`);

/** O que as duas telas têm em comum. */
function board({ problem, proof, canvas, api, read }) {
  const byId = (id) => `document.getElementById(${q(id)})`;
  const ev = (page, e) => page.eval(e);
  const state = (page) => ev(page, read);
  const until = async (page, cond, ms = 15000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(40)) if (await page.eval(cond).catch(() => false)) return true;
    return false;
  };
  // dois quadros. A aba escondida não desenha nenhum: o prazo a solta
  const frame = (page) => ev(page, 'new Promise((ok) => { setTimeout(() => ok(false), 5000); requestAnimationFrame(() => requestAnimationFrame(() => ok(true))); })');
  const text = (page, id) => ev(page, `${byId(id)}?.textContent ?? ''`);
  const press = (page, id) => ev(page, `${byId(id)}.click()`);
  const box = (page) => ev(page, `(() => { const r = ${byId(canvas)}.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`);
  // o tabuleiro já desenhado no tamanho que ele tem na página: antes disso, a conta de onde cada coisa está na tela é a de
  // outro tamanho, e o clique cai fora
  const DRAWN = `(() => { const c = ${byId(canvas)}, r = c.getBoundingClientRect(); return r.height > 0 && Math.abs(c.width / c.height - r.width / r.height) < 0.01; })()`;
  /** Onde `expr` (`peca(3)`, `tela(300, 200)`, `muro(1)`) está na página; `null` fora do tabuleiro. */
  const point = async (page, expr) => {
    if (!(await until(page, DRAWN))) problem(`o tabuleiro não chegou ao tamanho dele: ${q(await ev(page, `(() => { const c = ${byId(canvas)}, r = c.getBoundingClientRect(); return [c.width, c.height, r.width, r.height]; })()`))}`);
    const b = await box(page);
    const at = JSON.parse(await ev(page, `window.${api}.${expr}`));
    if (!at || at[0] < 4 || at[1] < 4 || at[0] > b.w - 4 || at[1] > b.h - 4) return null;
    return { x: b.x + at[0], y: b.y + at[1] };
  };
  /** O tabuleiro parado: o que aparece ou some na página muda a altura dele, e o ponto calculado antes cai fora. */
  const steady = async (page) => {
    for (let i = 0, was = null; i < 60; i += 1) {
      const now = q(await box(page));
      if (now === was) return;
      was = now;
      await frame(page);
    }
    problem('o tabuleiro não para de mudar de tamanho');
  };
  /** O tabuleiro no meio da janela e parado. */
  const show = async (page) => {
    await ev(page, `${byId(canvas)}.scrollIntoView({ block: 'center', behavior: 'instant' })`);
    await frame(page);
    await steady(page);
  };
  /**
   * O foco em `where`, como quem o toca: a página vai até ele de uma vez, e o foco vem sem rolar. O `focus()` simples num campo
   * fora da janela começa uma rolagem suave (a do site), que um `scrollIntoView` instantâneo não corta de todo: a página ainda
   * anda depois dele, e o tabuleiro sai de baixo do ponteiro.
   */
  const focusField = (page, where, { select = false } = {}) => ev(page, `(() => {
    const e = ${where}, r = e.getBoundingClientRect();
    if (r.top < 0 || r.bottom > innerHeight) e.scrollIntoView({ block: 'center', behavior: 'instant' });
    e.focus({ preventScroll: true });
    if (${select}) e.select();
    return true;
  })()`);
  const mouse = (page, type, at, { modifiers = 0, button = 'left', buttons = 0 } = {}) => page.send('Input.dispatchMouseEvent', type === 'mouseMoved'
    // o movimento com o botão apertado leva o botão: sem ele, o navegador não dá ao tabuleiro o ponteiro que saiu dele
    ? { type, x: at.x, y: at.y, modifiers, button: buttons ? button : 'none', buttons, clickCount: 0 }
    : { type, x: at.x, y: at.y, modifiers, button, buttons, clickCount: 1 });
  const hover = async (page, at, modifiers = 0) => { await mouse(page, 'mouseMoved', at, { modifiers }); await frame(page); return state(page); };
  const tap = async (page, at, modifiers = 0, button = 'left') => {
    await hover(page, at, modifiers);
    await mouse(page, 'mousePressed', at, { modifiers, button, buttons: button === 'left' ? 1 : 2 });
    await mouse(page, 'mouseReleased', at, { modifiers, button });
    await frame(page);
  };
  /** Os pedidos de um clique com a hora dada, em segundos, para o `quick`. */
  const clickAt = (page, at, clickCount = 1) => (timestamp) => ['mousePressed', 'mouseReleased'].map((type) => page.send('Input.dispatchMouseEvent', { type, x: at.x, y: at.y, button: 'left', buttons: type === 'mousePressed' ? 1 : 0, clickCount, timestamp }));
  /**
   * Dois gestos com 120 ms entre eles, e a página travada por 600 ms no meio. As horas vão nos próprios pedidos, e a máquina
   * lenta não as muda: dois `tap` seguidos esperam a página entre um e outro, e o segundo podia passar do limite do clique
   * duplo. `first` e `second` recebem a hora e devolvem os pedidos. A trava é no evento `on` do primeiro: antes de a página
   * tratá-lo ou, com `late`, depois. `then`: o evento que mostra a hora do segundo.
   */
  const quick = async (page, why, { on, then = 'pointerup', late = false }, first, second) => {
    await ev(page, `(() => { const seen = window.__p2duplo = []; const note = (e) => { const now = performance.now(); seen.push([e.timeStamp, now]); if (seen.length === 1) while (performance.now() < now + 600); }; window.addEventListener(${q(on)}, note, { once: true, capture: ${!late} }); window.addEventListener(${q(then)}, (e) => { if (seen.length === 1 && e.timeStamp > seen[0][0]) note(e); }, true); })()`);
    const start = Date.now() / 1000;
    await Promise.all([...first(start), ...second(start + 0.12)]);
    await frame(page);
    const [one, two] = await ev(page, 'window.__p2duplo');
    if (!two || Math.abs(two[0] - one[0] - 120) > 30 || two[1] - one[1] < 600) problem(`${why}: a prova não vale, as horas foram ${q([one, two])}`);
  };
  const away = (page) => page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
  const escape = async (page) => {
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
    await frame(page);
  };
  /**
   * Um oitavo de volta na câmera, arrastando de um ponto do tabuleiro sem peça nem botão: no modo livre, a peça iria no lugar
   * da câmera. Sem ponto assim, nada se aperta, e o retorno é `false`.
   */
  const turn = async (page) => {
    const b = await box(page);
    const spots = [0, 0.25, 0.5, 0.75, 1].flatMap((h) => [[0, 1], [1, -1], [0.5, 1]].map(([w, dir]) => ({ x: b.x + 40 + w * (b.w - 80), y: b.y + b.h - 40 - h * (b.h - 80), way: dir })));
    let from = null;
    for (const s of spots) {
      if ((proof || (await hover(page, s)).sob === null) && await ev(page, `document.elementFromPoint(${s.x}, ${s.y}) === ${byId(canvas)}`)) { from = s; break; }
    }
    if (!from) { problem('a câmera não girou: nenhum ponto livre no tabuleiro para arrastar'); return false; }
    const { way } = from;
    const to = (dx) => ({ x: from.x + way * dx, y: from.y });
    await mouse(page, 'mousePressed', from, { buttons: 1 });
    for (let dx = 26; dx <= 130; dx += 26) await mouse(page, 'mouseMoved', to(dx), { buttons: 1 });
    await mouse(page, 'mouseReleased', to(130));
    await frame(page);
    return true;
  };
  /** A câmera mais longe. */
  const back = async (page) => {
    const b = await box(page);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: b.x + b.w / 2, y: b.y + b.h / 2, deltaX: 0, deltaY: 250 });
    await frame(page);
  };
  /**
   * O lugar de `expr` na página, com o ponteiro nele: gira a câmera até que nada tampe (uma parede, outra peça), que é quando
   * `ok(estado)`. Fora da tela, afasta a câmera. `null` se não achou.
   */
  const seek = async (page, expr, ok, modifiers = 0) => {
    await steady(page);
    let seen = null;
    for (let i = 0; i < TURNS; i += 1) {
      const at = await point(page, expr);
      if (at) {
        seen = await hover(page, at, modifiers);
        if (await ok(seen)) return at;
        if (!(await turn(page))) return null;
      } else if (proof) {
        problem(`${expr} está fora da tela`);
        return null;
      } else await back(page);
    }
    problem(proof ? `nada de ${expr} à vista em volta nenhuma da câmera: ${q(seen?.previa)}` : `${expr} não ficou à vista em volta nenhuma da câmera (sob o ponteiro: ${seen?.sob ?? 'nenhuma peça'})`);
    return null;
  };
  const setField = (page, id, value) => setWhere(page, byId(id), value);
  const setWhere = (page, where, value) => ev(page, `(() => { const e = ${where}; if (!e) return false; if (e.type === 'checkbox') e.checked = ${q(value)}; else e.value = ${q(value)}; for (const t of ['input', 'change']) e.dispatchEvent(new Event(t, { bubbles: true })); return true; })()`);
  /** O meio de um botão que acompanha a peça no tabuleiro; `null` se ele não está à mão. */
  const handle = (page, selector) => ev(page, `(() => { const b = document.querySelector(${q(selector)}); if (!b) return null; const r = b.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; return document.elementFromPoint(x, y) === b ? { x, y } : null; })()`);
  /** Clica no botão que acompanha a peça, girando a câmera se algo o tampa. */
  const tapHandle = async (page, selector, what) => {
    for (let i = 0; i < TURNS; i += 1) {
      await steady(page);
      const at = await handle(page, selector);
      if (at) { await tap(page, at); return true; }
      if (!(await turn(page))) return false;
    }
    problem(`${what} não está à mão`);
    return false;
  };
  /** Clica na linha `text` do menu aberto. Diz se ela estava lá e à mão. */
  const pickLine = async (page, text) => {
    const menu = await readMenu(page);
    // com algo no meio da reta, a linha diz que dá a volta
    const row = menu?.rows.find((l) => l.text === text || l.text === `${text}, dando a volta`);
    if (row?.hand && !row.off) { await tap(page, { x: row.x, y: row.y }); return true; }
    problem(`a linha ${text} do menu: ${!menu ? 'nenhum menu abriu' : !row ? 'ela não está nele' : row.off ? `apagada (${row.price})` : 'ela não está à mão'}`);
    if (menu) await escape(page);
    return false;
  };
  /** Abre o menu em `at`, com o botão da direita, e clica na linha `text`. */
  const fromMenu = async (page, at, text) => {
    if (!at) return false;
    await tap(page, at, 0, 'right');
    return pickLine(page, text);
  };
  /** Solta tudo: o menu, o clique armado, o caminho começado e a peça. O Esc de quem escreve num campo é do campo. */
  const release = async (page) => {
    await ev(page, "document.activeElement?.matches('input, textarea, select') && document.activeElement.blur()");
    for (let i = 0; i < 100; i += 1) {
      const s = await state(page);
      if (s.escolhida === null && !s.armado && !s.virando) return true;
      await escape(page);
    }
    problem('o Esc não soltou a peça');
    return false;
  };
  /**
   * Um ponto de passagem, com Shift e clique, para a peça já escolhida. O jogador não vê a rota no estado: ali o ponteiro tem de
   * estar no chão, e não numa porta, que com Shift se fecha depressa.
   */
  const wayPoint = async (page, to) => {
    const n = (await state(page)).passagens.length;
    const at = await seek(page, `tela(${to})`, (s) => near(s.rota?.at(-1) ?? null, to) || (!('rota' in s) && !!s.previa && s.sob === null && s.muro === null), SHIFT);
    if (!at) return false;
    await tap(page, at, SHIFT);
    if ((await state(page)).passagens.length === n + 1) return true;
    problem(`o ponto de passagem em ${to} não entrou`);
    return false;
  };
  return { api, ev, state, until, frame, text, press, box, point, steady, show, focusField, mouse, hover, tap, clickAt, quick, away, escape, turn, back, seek, setField, setWhere, handle, tapHandle, pickLine, fromMenu, release, wayPoint, byId };
}

/** Os gestos do Mestre, em `mesa/combate/`. */
export function masterGestures({ problem = raise, proof = false } = {}) {
  const b = board({ problem, proof, canvas: 'mesa-tela', api: 'centelhaMesa', read: MASTER_STATE });
  const { ev, state, until, frame, text, press, point, show, mouse, hover, tap, away, escape, turn, seek, setField, setWhere, tapHandle, fromMenu, release, wayPoint, byId } = b;
  const settle = (page, ms = 10000) => until(page, `(() => { const s = ${MASTER_STATE}; return !!s && !s.esperando && !s.animando; })()`, ms);

  // o que o tabuleiro recebeu do ponteiro e onde ele estava, quadro a quadro. Só sai se o clique falhar
  const watchPointer = (page) => ev(page, `(() => {
    if (window.__ponteiro) { window.__ponteiro.length = 0; return true; }
    const seen = window.__ponteiro = [];
    const add = (...x) => { seen.push([Math.round(performance.now()), ...x]); if (seen.length > 60) seen.shift(); };
    const c = document.getElementById('mesa-tela');
    for (const t of ['pointerdown', 'pointerup', 'pointercancel', 'pointerleave', 'pointermove', 'lostpointercapture']) {
      c.addEventListener(t, (e) => add(t, e.pointerId, e.button, e.clientX, e.clientY, e.offsetX, e.offsetY), true);
    }
    let was = '';
    const look = () => {
      const b = c.getBoundingClientRect();
      const now = JSON.stringify([b.x, b.y, b.width, b.height, c.width, c.height]);
      if (now !== was) { was = now; add('tabuleiro', now); }
      requestAnimationFrame(look);
    };
    look();
    return true;
  })()`);
  /** O ponteiro sobre a peça `id`: `{ at, spot, under }`, com `at` nulo se outra coisa a tampa; `null` fora da tela. */
  const overPiece = async (page, id) => {
    const spot = await point(page, `peca(${id})`);
    if (!spot) return null;
    // o meio do cartão pode estar atrás de outra peça: vale qualquer parte dele que apareça
    let under = null;
    for (const [dx, dy] of [[0, 0], [14, 0], [-14, 0], [0, 10], [0, -10], [14, 10], [-14, 10], [14, -10], [-14, -10]]) {
      const at = { x: spot.x + dx, y: spot.y + dy };
      under = await hover(page, at);
      if (under.sob === id) return { at, spot, under };
    }
    return { at: null, spot, under };
  };
  /** O ponteiro sobre a peça `id`, girando a câmera até ela aparecer. */
  const reachPiece = async (page, id) => {
    let last = null;
    for (let i = 0; i < TURNS; i += 1) {
      last = await overPiece(page, id);
      if (last?.at) return last.at;
      if (proof) break;
      if (last) { if (!(await turn(page))) return null; } else await b.back(page);
    }
    if (!last) problem(`a peça ${id} está fora da tela`);
    else if (!proof) problem(`a peça ${id} não ficou à vista em volta nenhuma da câmera (sob o ponteiro: ${last.under.sob ?? 'nenhuma peça'})`);
    else problem(`o ponteiro sobre a peça ${id} aponta ${last.under.sob}: ${q(await ev(page, `(() => { const { x, y } = ${q(last.spot)}, r = document.getElementById('mesa-tela').getBoundingClientRect(); return { ponto: [x, y], tabuleiro: [r.x, r.y, r.width, r.height], tela: [innerWidth, innerHeight], rolagem: scrollY, ali: document.elementFromPoint(x, y)?.outerHTML.slice(0, 160), lugar: centelhaMesa.peca(${id}) }; })()`))}, armado ${last.under.armado}`);
    return null;
  };
  /** Escolhe a peça `id` pelo clique no cartão dela. */
  const choose = async (page, id) => {
    if (proof) await watchPointer(page);
    let s = await state(page);
    if (s.escolhida === id && (proof || (!s.armado && !s.passagens.length))) return true;
    if (proof) { if (s.escolhida !== null) await escape(page); } else { await show(page); if (!(await release(page))) return false; }
    const at = await reachPiece(page, id);
    if (!at) return false;
    await tap(page, at);
    s = await state(page);
    if (s.escolhida !== id) {
      const over = await ev(page, `(() => { const e = document.elementFromPoint(${at.x}, ${at.y}); return e && (e.id || e.className || e.tagName); })()`);
      problem(`o clique na peça ${id} escolheu ${s.escolhida} (sob o ponteiro: ${s.sob}; armado: ${s.armado}; no ponto ${at.x}, ${at.y}: ${over}${proof ? `; o que o tabuleiro recebeu: ${q(await ev(page, 'window.__ponteiro'))}` : ''})`);
      return false;
    }
    if (!(await text(page, 'mesa-escolhida')).startsWith(`Escolhida: Peça ${id}`)) problem(`a peça ${id} escolhida não aparece no texto`);
    return true;
  };

  /**
   * Faz `gesture` e espera a mesa. A tela aceita um gesto por vez e nenhum com as peças andando: o que outra janela fez nessa
   * hora barra o clique, e ele se repete. Só o que não saiu se repete. `gesture` devolve `false` se já disse o problema.
   */
  const act = async (page, what, gesture, ms) => {
    const before = await state(page);
    for (let i = 0; i < TRIES; i += 1) {
      await settle(page, ms);
      if ((await gesture()) === false) return null;
      const quiet = await settle(page, ms);
      const after = await state(page);
      const sent = after.intencoes.slice(before.intencoes.length).map((t) => JSON.parse(t));
      if (!sent.length) continue;
      if (!quiet) problem(`${what}: a mesa não respondeu, ou a tela não parou`);
      return { before, after, sent, replies: after.respostas.slice(before.respostas.length).map((t) => JSON.parse(t)), lines: fresh(before.registro, after.registro) };
    }
    problem(`${what}: nada saiu da tela`);
    return null;
  };
  const button = (page, id, what, ms) => act(page, what, () => press(page, id), ms);

  /** Anda até `to`, ou dá a ordem de ir, passando por `stops`. */
  const move = async (page, id, to, { stops = [], ms } = {}) => {
    if (!(await choose(page, id))) return null;
    for (const stop of stops) if (!(await wayPoint(page, stop))) { await release(page); return null; }
    return act(page, `mover a peça ${id} até ${to}`, async () => {
      const at = await seek(page, `tela(${to})`, (s) => near(s.rota?.at(-1), to));
      if (!at) return false;
      await tap(page, at);
      return true;
    }, ms);
  };
  // o ponteiro no muro, e não no chão atrás dele: a prévia é a da porta, sem caminho, e do muro pedido
  const overDoor = (wall) => (s) => {
    const mine = s.portas.find((d) => d.muro === wall);
    if (!mine || s.muro !== wall || s.previa === null || s.sob !== null || s.rota !== null) return false;
    const does = s.armado === 'revelar' ? /revelar/ : mine.aberta ? /fechar/ : /abrir/;
    return s.previa.ok ? does.test(s.previa.texto) : s.armado !== 'revelar';
  };
  const tapDoor = (page, what, wall, arm, modifiers, ms) => act(page, what, async () => {
    if (arm && (await state(page)).armado !== arm[1]) await press(page, arm[0]);
    const at = await seek(page, `muro(${wall})`, overDoor(wall), modifiers);
    if (!at) return false;
    await tap(page, at, modifiers);
    return true;
  }, ms).then((r) => {
    const got = r?.sent.at(-1);
    if (r && (got.muro ?? got.ordem?.muro) !== wall) problem(`${what}: o clique saiu para outro lugar`);
    return r;
  });
  /**
   * Clica na porta: com `piece`, a peça a abre ou fecha (`shift`: depressa); sem ela, o Mestre. `master`: o Mestre, pela
   * ferramenta "Porta pelo Mestre".
   */
  const door = async (page, wall, { piece = null, shift = false, master = false, ms } = {}) => {
    if (!(await (piece === null ? (await show(page), release(page)) : choose(page, piece)))) return null;
    return tapDoor(page, `a porta ${wall}`, wall, master ? ['mesa-porta-mestre', 'porta'] : null, shift ? SHIFT : 0, ms);
  };
  /** Mostra a porta secreta aos jogadores. */
  const reveal = async (page, wall, { ms } = {}) => {
    await show(page);
    if (!(await release(page))) return null;
    return tapDoor(page, `revelar a porta ${wall}`, wall, ['mesa-revelar', 'revelar'], 0, ms);
  };
  /** "Fechar depressa", no menu da porta aberta, com a peça `piece`. */
  const shutFast = async (page, wall, { piece, ms } = {}) => ((await choose(page, piece)) ? act(page, `fechar depressa a porta ${wall}`, async () => fromMenu(page, await seek(page, `muro(${wall})`, overDoor(wall)), 'Fechar depressa'), ms) : null);
  /** O botão que para a peça com ordem. Ele só aparece com a peça escolhida. */
  const stop = async (page, id, { ms } = {}) => ((await choose(page, id)) ? act(page, `parar a peça ${id}`, () => tapHandle(page, `[data-parar="${id}"]`, `o botão de parar a peça ${id}`), ms) : null);

  /** Liga ou desliga o modo livre. Diz se ficou como se pediu. */
  const freeMode = async (page, on) => {
    if ((await state(page)).livre !== on) await press(page, 'mesa-livre');
    await frame(page);
    if ((await state(page)).livre === on) return true;
    problem(`o modo livre não ${on ? 'ligou' : 'desligou'}`);
    return false;
  };
  /** Com o modo livre ligado, pega a peça em `from` e a leva até `to` (pontos da página), sem soltar. */
  const lift = async (page, from, to) => {
    await mouse(page, 'mousePressed', from, { buttons: 1 });
    await mouse(page, 'mouseMoved', { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 }, { buttons: 1 });
    await mouse(page, 'mouseMoved', to, { buttons: 1 });
    await frame(page);
    return state(page);
  };
  const drop = async (page, at) => { await mouse(page, 'mouseReleased', at); await frame(page); };
  /** Com o modo livre ligado, arrasta a peça até `to` e a solta. */
  const carry = async (page, id, to, { ms } = {}) => {
    if (!(await state(page)).livre) { problem(`arrastar a peça ${id}: o modo livre está desligado`); return null; }
    await show(page);
    if (!(await release(page))) return null;
    return act(page, `arrastar a peça ${id} até ${to}`, async () => {
      for (let i = 0; i < TURNS; i += 1) {
        const goal = await point(page, `tela(${to})`);
        if (!goal) { await b.back(page); continue; }
        const from = await reachPiece(page, id);
        if (!from) return false;
        // a câmera pode ter girado para achar a peça
        const at = await point(page, `tela(${to})`);
        if (!at) continue;
        const held = await lift(page, from, at);
        if (held.levando !== id) { await escape(page); await drop(page, at); problem(`arrastar a peça ${id}: o ponteiro levou ${held.levando ?? 'nenhuma'}`); return false; }
        await drop(page, at);
        return true;
      }
      problem(`o lugar ${to} está fora da tela`);
      return false;
    }, ms);
  };

  /** A opção de uma lista pelo valor ou pelo texto; o texto vale também sem o que vem entre parênteses no fim. */
  const pickOption = async (page, id, want) => {
    const value = await ev(page, `(() => { const w = ${q(String(want))}, all = [...${byId(id)}.querySelectorAll('option')]; return (all.find((o) => o.value === w) ?? all.find((o) => o.textContent === w) ?? all.find((o) => o.textContent.replace(/ \\([^()]*\\)$/, '') === w))?.value ?? null; })()`);
    if (value === null) return false;
    return setField(page, id, value);
  };
  /**
   * Preenche o painel de pôr uma peça. `from`: `criatura` (com `search`, e `creature` se a primeira achada não serve), `ficha`
   * (com `sheet`) ou `improvisada` (com `wits`, `alertness` e `dexterity`). `owner`: o número ou o nome na lista; `null`, o
   * Mestre. O que não se passa fica como a tela o deixou.
   */
  const fillPlace = async (page, { from, search, creature, sheet, name, side, owner, hidden, wits, alertness, dexterity, reach }) => {
    if (await ev(page, `${byId('mesa-por-painel')}.hidden`)) await press(page, 'mesa-por');
    await press(page, `mesa-por-de-${from}`);
    const lacks = (what) => { problem(`pôr uma peça: ${what}`); return false; };
    if (from === 'criatura') {
      // a busca primeiro: a de antes pode ter deixado a lista vazia. O bestiário que ainda não veio enche a lista já com ela
      await setField(page, 'mesa-por-procurar', search ?? '');
      const none = `${byId('mesa-por-recado')}.textContent === 'Nenhuma criatura com esse nome.'`;
      if (!(await until(page, `${byId('mesa-por-achadas')}.length > 0 || ${none}`))) return lacks('o bestiário não veio');
      if (await ev(page, none)) return lacks('nenhuma criatura achada');
      if (creature !== undefined && !(await pickOption(page, 'mesa-por-achadas', creature))) return lacks('a criatura pedida não está entre as achadas');
    }
    if (from === 'ficha') {
      if (!(await until(page, `${byId('mesa-por-fichas')}.length > 1`))) return lacks('as fichas da mesa não vieram');
      if (!(await pickOption(page, 'mesa-por-fichas', sheet))) return lacks('a ficha pedida não está na lista');
    }
    for (const [id, v] of [['raciocinio', wits], ['prontidao', alertness], ['destreza', dexterity], ['nome', name], ['lado', side]]) if (v !== undefined) await setField(page, `mesa-por-${id}`, String(v));
    if (owner !== undefined && !(await pickOption(page, 'mesa-por-dono', owner ?? ''))) return lacks('o dono pedido não está na lista');
    if (hidden !== undefined) await setField(page, 'mesa-por-escondida', hidden);
    if (reach !== undefined) await setField(page, 'mesa-por-alcance', String(reach));
    return true;
  };
  /** Arma o clique que põe a peça do painel. */
  const armPlace = async (page) => {
    await press(page, 'mesa-por-armar');
    const armed = (await state(page)).armado === 'por';
    if (!armed) problem(`o clique não se armou: ${await text(page, 'mesa-por-recado')}`);
    await frame(page);
    return armed;
  };
  /** Põe uma peça em `to` pelo painel (os campos são os de `fillPlace`). O retorno leva também o `id` dela. */
  const place = async (page, fields, to, { ms } = {}) => {
    await show(page);
    if (!(await release(page))) return null;
    await ev(page, `${byId('mesa-por-varias')}.checked = false`);
    if (!(await fillPlace(page, fields)) || !(await armPlace(page))) return null;
    const r = await act(page, `pôr uma peça em ${to}`, async () => {
      const at = await seek(page, `tela(${to})`, (s) => s.previa !== null);
      if (!at) return false;
      await tap(page, at);
      return true;
    }, ms);
    if (!r) { await release(page); return null; }
    return { ...r, id: r.replies.at(-1)?.eventos?.find((e) => e.tipo === 'colocada')?.peca ?? null };
  };

  /**
   * Declara uma ação da peça. `attack`: o texto da lista, com ou sem a régua ("Mordida", "Adaga (no arremesso)"), ou o valor
   * (`p0`, `corrida`, `outra`). Com `outra`, a régua vem em `windup`, `blows`, `recovery` e `ranged`.
   */
  const declare = async (page, id, { attack, flurry, windup, blows, recovery, ranged, aim, charge, ms }) => {
    if (!(await choose(page, id))) return null;
    await frame(page);
    if (await ev(page, `${byId('mesa-acao-declarar')}.hidden`)) { problem(`declarar com a peça ${id}: ela não está livre neste Tick`); return null; }
    // os ataques da peça chegam pela rede, depois da escolha
    let picked = false;
    for (const end = Date.now() + 5000; !(picked = await pickOption(page, 'mesa-acao-qual', attack)) && Date.now() < end;) await sleep(40);
    if (!picked) { problem(`declarar com a peça ${id}: a ação pedida não está na lista`); return null; }
    for (const [field, v] of [['preparo', windup], ['golpes', blows], ['recuperacao', recovery], ['distancia', ranged], ['rajada', flurry], ['mirar', aim], ['investida', charge]]) if (v !== undefined) await setField(page, `mesa-acao-${field}`, typeof v === 'boolean' ? v : String(v));
    if (!(await until(page, `${byId('mesa-acao-previa')}.textContent.startsWith('Se declarar: ') && !${byId('mesa-acao-mandar')}.disabled`, 3000))) { problem(`declarar com a peça ${id}: a ação não tem prévia`); return null; }
    return button(page, 'mesa-acao-mandar', `declarar com a peça ${id}`, ms);
  };

  const iniField = (id, k) => `document.querySelector('#mesa-iniciativa-lista [data-peca="${id}"] [data-k="${k}"]')`;
  /** As linhas da lista da Iniciativa, como estão na tela. */
  const initiative = (page) => ev(page, "[...document.querySelectorAll('#mesa-iniciativa-lista [data-peca]')].map((r) => { const v = (k) => r.querySelector(`[data-k=\"${k}\"]`); return { peca: Number(r.dataset.peca), nome: v('nome').textContent, iniciativa: v('iniciativa').value, d6: v('d6').value, soma: v('soma').textContent }; })");
  /** Digita a Iniciativa da peça e o desempate, se houver. */
  const typeInitiative = async (page, id, total, tie) => {
    if (!(await setWhere(page, iniField(id, 'iniciativa'), String(total)))) { problem(`a peça ${id} não está na lista da Iniciativa`); return false; }
    if (tie !== undefined) await setWhere(page, iniField(id, 'd6'), String(tie));
    return true;
  };
  /** "Rolar quem falta": só preenche a tela. Devolve as linhas da lista. */
  const rollInitiative = async (page) => {
    if (await ev(page, `${byId('mesa-iniciativa-rolar')}.hidden`)) { problem('ninguém na lista tem números para rolar'); return null; }
    await press(page, 'mesa-iniciativa-rolar');
    return initiative(page);
  };
  const enterFight = (page, { ms } = {}) => button(page, 'mesa-iniciativa', 'entrar na luta', ms);
  const closeTick = (page, { ms } = {}) => button(page, 'mesa-tick', 'fechar o Tick', ms);
  /** Desfaz o último evento. O retorno leva também a prévia lida antes do clique. */
  const undo = async (page, { ms } = {}) => {
    await settle(page, ms);
    const preview = await text(page, 'mesa-desfazer-previa');
    const r = await button(page, 'mesa-desfazer', 'desfazer', ms);
    return r && { ...r, preview };
  };

  /** Refaz o último gesto desfeito. O retorno leva também a prévia lida antes do clique. */
  const redo = async (page, { ms } = {}) => {
    await settle(page, ms);
    const preview = await text(page, 'mesa-refazer-previa');
    const r = await button(page, 'mesa-refazer', 'refazer', ms);
    return r && { ...r, preview };
  };

  /** A peça termina já a ação e a ordem dela, sem o Tick andar. O retorno leva a prévia lida antes do clique. */
  const complete = async (page, id, { ms } = {}) => {
    if (!(await choose(page, id))) return null;
    if (!(await until(page, `!${byId('mesa-acao-completar')}.hidden`, 3000))) { problem(`completar a peça ${id}: ela não tem o que completar`); return null; }
    const preview = await text(page, 'mesa-acao-completar-previa');
    const r = await button(page, 'mesa-acao-completar', `completar a peça ${id}`, ms);
    return r && { ...r, preview };
  };

  /** Desfaz ou refaz só a última mudança da peça `id`. O retorno leva a prévia lida antes do clique. */
  const onePiece = async (page, what, id, ms) => {
    if (!(await choose(page, id))) return null;
    if (!(await until(page, `!${byId(`mesa-peca-${what}`)}.hidden`, 3000))) { problem(`${what} só a peça ${id}: não há o que ${what}`); return null; }
    const preview = await text(page, `mesa-peca-${what}-previa`);
    const r = await button(page, `mesa-peca-${what}`, `${what} só a peça ${id}`, ms);
    return r && { ...r, preview };
  };
  const undoPiece = (page, id, { ms } = {}) => onePiece(page, 'desfazer', id, ms);
  const redoPiece = (page, id, { ms } = {}) => onePiece(page, 'refazer', id, ms);

  /** Clica na peça `id` sem soltar a de antes. Diz se ela ficou a escolhida. */
  const pick = async (page, id) => {
    const at = await reachPiece(page, id);
    if (at) await tap(page, at);
    return Boolean(at) && (await state(page)).escolhida === id;
  };

  /** A peça `id` segue a `target`, ou vai ao encontro dela, pelo menu da outra. Só na luta. */
  const chase = async (page, line, id, target, ms) => ((await choose(page, id)) ? act(page, `${line} a peça ${target} com a ${id}`, async () => fromMenu(page, await reachPiece(page, target), line), ms) : null);
  const follow = (page, id, target, { ms } = {}) => chase(page, 'Seguir', id, target, ms);
  const approach = (page, id, target, { ms } = {}) => chase(page, 'Ir ao encontro', id, target, ms);

  /** Grava a anotação da peça; o texto vazio a apaga. Devolve `{ saved, status }`, com a frase do painel; `null` se não chegou a gravar. */
  const note = async (page, id, words, { ms = 10000 } = {}) => {
    if (!(await choose(page, id))) return null;
    const open = `!${byId('mesa-anotacao')}.hidden`;
    if (!(await until(page, `${open} || !${byId('mesa-anotar')}.disabled`, ms))) { problem(`anotar a peça ${id}: o botão está apagado`); return null; }
    if (!(await ev(page, open))) await press(page, 'mesa-anotar');
    if (!(await until(page, `${byId('mesa-anotacao-titulo')}.textContent.startsWith('Anotação d')`, ms))) { problem(`anotar a peça ${id}: o painel não abriu`); return null; }
    await setField(page, 'mesa-anotacao-texto', words);
    if (!(await until(page, `!${byId('mesa-anotacao-gravar')}.disabled`, 3000))) { problem(`anotar a peça ${id}: não há o que gravar, ou o texto não cabe`); return null; }
    const was = await text(page, 'mesa-anotacao-estado');
    await press(page, 'mesa-anotacao-gravar');
    const status = byId('mesa-anotacao-estado');
    const done = await until(page, `${byId('mesa-anotacao-gravar')}.disabled ? /anotação (gravada|apagada)\\.$/.test(${status}.textContent) : ${status}.textContent !== ${q(was)} && ${status}.textContent.includes('não gravou')`, ms);
    if (!done) problem(`anotar a peça ${id}: a mesa não respondeu`);
    const said = await text(page, 'mesa-anotacao-estado');
    await press(page, 'mesa-anotar');
    return { saved: done && /anotação (gravada|apagada)\.$/.test(said), status: said };
  };

  const closing = async (page, on, ms = 10000) => {
    const what = on ? 'encerrar' : 'reabrir';
    const closed = `!${byId('mesa-encerrado')}.hidden`;
    const before = await state(page);
    if ((await ev(page, closed)) === on) { problem(`${what}: o combate já estava assim`); return null; }
    await press(page, 'mesa-encerrar');
    if (on) {
      if (!(await ev(page, `${byId('mesa-encerrar-pergunta')}.open`))) { problem('encerrar: a tela não perguntou'); return null; }
      await press(page, 'mesa-encerrar-sim');
    }
    if (!(await until(page, `${closed} === ${on}`, ms))) problem(`${what}: a tela não mudou`);
    const after = await state(page);
    return { before, after, lines: fresh(before.registro, after.registro) };
  };
  /** Encerra o combate, respondendo à pergunta. O retorno não tem `sent`: o pedido não é uma intenção. */
  const end = (page, { ms } = {}) => closing(page, true, ms);
  const reopen = (page, { ms } = {}) => closing(page, false, ms);

  return { ...b, settle, watchPointer, choose, move, door, reveal, shutFast, stop, freeMode, lift, drop, carry, fillPlace, armPlace, place, declare, initiative, typeInitiative, rollInitiative, enterFight, closeTick, undo, redo, complete, undoPiece, redoPiece, pick, follow, approach, note, end, reopen };
}

/** Os gestos de quem joga, em `mesa/jogador/`. */
export function playerGestures({ problem = raise, proof = false } = {}) {
  const b = board({ problem, proof, canvas: 'jogador-tela', api: 'centelhaJogador', read: PLAYER_STATE });
  const { state, until, text, show, tap, seek, escape, tapHandle, release, wayPoint } = b;
  const settle = (page, ms = 10000) => until(page, `(() => { const s = ${PLAYER_STATE}; return !!s && !s.esperando && !s.andando; })()`, ms);
  const press = async (page, what) => { await b.press(page, `jogador-${what}`); await b.frame(page); };
  const said = (page) => text(page, 'jogador-fala');
  const seekPiece = (page, id) => seek(page, `peca(${id})`, (s) => s.sob === id);
  const seekGoal = (page, expr) => seek(page, expr, (s) => s.previa !== null && s.sob === null);
  const seekFloor = (page, to) => seek(page, `tela(${to})`, (s) => s.previa !== null && s.sob === null && s.muro === null);

  /** Escolhe a peça `id` pelo clique nela. */
  const choose = async (page, id) => {
    const was = await state(page);
    if (was.escolhida === id && !was.virando && !was.passagens.length) return true;
    await show(page);
    if (!(await release(page))) return false;
    const at = await seekPiece(page, id);
    if (!at) return false;
    await tap(page, at);
    const now = (await state(page)).escolhida;
    if (now !== id) problem(`o clique na peça ${id} escolheu ${now}`);
    return now === id;
  };
  // a página não conta o que mandou, e o estado não basta: virar não o muda. Mas ela diz "Esperando a mesa…" sempre que manda, e
  // só então. As falas de cada gesto ficam guardadas, também a que já trocou
  const SENT = 'Esperando a mesa…';
  const BUSY = ['Espere a peça parar e faça de novo.', 'A mesa ainda está respondendo: espere um instante e faça de novo.'];
  const listen = (page) => b.ev(page, `(() => {
    if (window.__falas) { window.__falas.length = 0; return true; }
    const heard = window.__falas = [];
    new MutationObserver((all) => { for (const m of all) for (const n of m.addedNodes) heard.push(n.textContent); }).observe(${b.byId('jogador-fala')}, { childList: true });
    return true;
  })()`);
  /** Faz `gesture` e espera a mesa. Só o que a página não mandou se repete. `gesture` devolve `false` se já disse o problema. */
  const act = async (page, what, gesture, ms) => {
    const before = await state(page);
    for (let i = 0; i < TRIES; i += 1) {
      await settle(page, ms);
      await listen(page);
      if ((await gesture()) === false) return null;
      const heard = await b.ev(page, 'window.__falas');
      if (!heard.includes(SENT)) {
        const why = heard.findLast((t) => t !== HOW && !BUSY.includes(t));
        if (why === undefined) continue;
        problem(`${what}: a página não mandou: ${why}`);
        return null;
      }
      if (!(await settle(page, ms))) problem(`${what}: a mesa não respondeu, ou a tela não parou`);
      return { before, after: await state(page), said: await said(page) };
    }
    problem(`${what}: nada saiu da tela`);
    return null;
  };
  const tapFloor = (page, to) => async () => {
    const at = await seekFloor(page, to);
    if (!at) return false;
    await tap(page, at);
    return true;
  };

  /** Anda até `to`, ou dá a ordem de ir, passando por `stops`. */
  const move = async (page, id, to, { stops = [], ms } = {}) => {
    if (!(await choose(page, id))) return null;
    for (const stop of stops) if (!(await wayPoint(page, stop))) { await release(page); return null; }
    return act(page, `mover a peça ${id} até ${to}`, tapFloor(page, to), ms);
  };
  /** Clica na porta com a peça escolhida (`shift`: fechar depressa). */
  const door = async (page, wall, { piece, shift = false, ms } = {}) => {
    if (!(await choose(page, piece))) return null;
    return act(page, `a porta ${wall}`, async () => {
      const at = await seek(page, `muro(${wall})`, (s) => s.muro === wall, shift ? SHIFT : 0);
      if (!at) return false;
      await tap(page, at, shift ? SHIFT : 0);
      return true;
    }, ms);
  };
  /** "Fechar depressa", no menu da porta aberta. */
  const shutFast = async (page, wall, { piece, ms } = {}) => ((await choose(page, piece)) ? act(page, `fechar depressa a porta ${wall}`, async () => b.fromMenu(page, await seek(page, `muro(${wall})`, (s) => s.muro === wall), 'Fechar depressa'), ms) : null);
  /** O botão que para a peça com ordem. Ele só aparece com a peça escolhida. */
  const stop = async (page, id, { ms } = {}) => ((await choose(page, id)) ? act(page, `parar a peça ${id}`, () => tapHandle(page, `[data-parar="${id}"]`, `o botão de parar a peça ${id}`), ms) : null);
  /** Vira a peça para `to`. */
  const face_ = async (page, id, to, { ms } = {}) => {
    if (!(await choose(page, id))) return null;
    return act(page, `virar a peça ${id}`, async () => {
      if (!(await state(page)).virando) await press(page, 'virar');
      return tapFloor(page, to)();
    }, ms);
  };
  // na luta, o clique comum na peça de outro abre o menu
  const chase = async (page, line, id, target, ms) => ((await choose(page, id)) ? act(page, `${line} a peça ${target} com a ${id}`, async () => {
    // na repetição o menu de antes ainda está aberto, e o clique fora dele só o fecharia
    if (await readMenu(page)) await escape(page);
    const at = await seekPiece(page, target);
    if (!at) return false;
    await tap(page, at);
    return b.pickLine(page, line);
  }, ms) : null);
  /** A ordem de seguir a peça `target`, e a de ir ao encontro dela. Só na luta. */
  const follow = (page, id, target, { ms } = {}) => chase(page, 'Seguir', id, target, ms);
  const approach = (page, id, target, { ms } = {}) => chase(page, 'Ir ao encontro', id, target, ms);

  return { ...b, settle, press, said, seekPiece, seekGoal, choose, move, door, shutFast, stop, face: face_, follow, approach };
}
