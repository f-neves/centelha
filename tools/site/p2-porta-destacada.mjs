// A porta destacada do tabuleiro, nas duas páginas do combate: a moldura fica na porta que recebe o clique, também com duas
// folhas abertas uma na frente da outra e com o ponteiro parado, e nunca aponta um muro que a página não diz ser porta.
//
// `kit`: os gestos da página (`masterGestures` ou `playerGestures`). `canvas`: o id do tabuleiro.

/** Quantos pontos da cor da moldura o tabuleiro tem. As camadas por cima do desenho somem na foto. */
async function shot(page, canvas) {
  const hide = `(() => { const s = document.createElement('style'); s.id = 'p2-so-o-desenho'; s.textContent = '#${canvas} ~ * { visibility: hidden !important }'; document.head.append(s); const r = document.getElementById('${canvas}').getBoundingClientRect(); return { x: r.x + scrollX, y: r.y + scrollY, width: r.width, height: r.height, scale: 1 }; })()`;
  const clip = await page.eval(hide);
  const { data } = await page.send('Page.captureScreenshot', { format: 'png', clip });
  return page.eval(`(async () => {
    document.getElementById('p2-so-o-desenho').remove();
    const i = new Image(); i.src = 'data:image/png;base64,${data}'; await i.decode();
    const c = document.createElement('canvas'); c.width = i.width; c.height = i.height;
    const g = c.getContext('2d'); g.drawImage(i, 0, 0);
    const d = g.getImageData(0, 0, c.width, c.height).data;
    let n = 0;
    for (let k = 0; k < d.length; k += 4) if (Math.abs(d[k] - 245) < 4 && Math.abs(d[k + 1] - 245) < 4 && Math.abs(d[k + 2] - 235) < 4) n += 1;
    return n;
  })()`);
}

/**
 * O ponteiro parado em `at`, depois de `change`: a moldura e o muro têm de ser os que ele acha quando volta ao mesmo ponto.
 * Devolve o estado de antes de ele voltar.
 */
async function rests(page, kit, at, why, problem, change) {
  await change();
  await kit.settle(page);
  await kit.frame(page);
  const s = await kit.state(page);
  await kit.away(page);
  await kit.frame(page);
  const now = await kit.hover(page, at);
  if (s.destaque !== now.destaque || s.muro !== now.muro) problem(`${why}, com o ponteiro parado: o destaque está em ${s.destaque} e o muro é ${s.muro}, e o clique acharia ${now.destaque} e ${now.muro}`);
  return s;
}

/** Gira a roda com o ponteiro parado na porta `door`, até ela sair de baixo dele. */
async function wheelAway(page, kit, at, door, problem) {
  const wheel = (deltaY) => page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: at.x, y: at.y, deltaX: 0, deltaY });
  for (const deltaY of [...Array(6).fill(-250), ...Array(14).fill(250)]) {
    const s = await rests(page, kit, at, 'a roda', problem, () => wheel(deltaY));
    if (s.destaque !== door) return;
  }
  problem(`a roda não tirou a porta ${door} de baixo do ponteiro`);
}

/**
 * Passa o ponteiro pelas portas abertas `a` e `b`, vizinhas, em até oito lados da câmera. Precisa achar as duas destacadas, com a
 * moldura de cada uma no desenho, e uma folha tapando parte da outra.
 *
 * As folhas são iguais e paralelas, e a linha do ponteiro passa pelo meio das duas, a dez passos um do outro: a que ocupa mais de
 * dez passos seguidos cobre um pedaço da vizinha, e o meio da linha está nas duas. É ali que a prova clica, com `clicked`, que
 * devolve o muro do pedido que saiu; a porta fecha, e a moldura vai para o que ficou sob o ponteiro.
 */
export async function checkLitDoors({ page, kit, canvas, a, b, clicked = null, problem }) {
  await kit.show(page);
  const lit = new Map();
  let widest = 0;
  // o ponto em que uma folha tapa a outra, com a câmera de agora
  let over = null;
  for (let turn = 0; turn < 16 && !(lit.size === 2 && over); turn += 1) {
    if (turn && !(await kit.turn(page))) break;
    over = null;
    const [p, q] = [await kit.point(page, `muro(${a})`), await kit.point(page, `muro(${b})`)];
    const run = { wall: null, n: 0 };
    let middle = null;
    for (let k = -10; p && q && k <= 20; k += 1) {
      const s = await kit.hover(page, { x: p.x + ((q.x - p.x) * k) / 10, y: p.y + ((q.y - p.y) * k) / 10 });
      const door = s.portas.some((d) => d.muro === s.muro) && s.previa !== null;
      if (s.destaque !== (door ? s.muro : null)) problem(`o clique vai para o muro ${s.muro} (prévia ${JSON.stringify(s.previa)}), e o destaque está em ${s.destaque}`);
      run.n = run.wall === s.destaque ? run.n + 1 : 1;
      run.wall = s.destaque;
      if (k === 5) middle = { x: p.x + (q.x - p.x) / 2, y: p.y + (q.y - p.y) / 2, wall: s.destaque };
      if (![a, b].includes(run.wall)) continue;
      widest = Math.max(widest, run.n);
      if (run.n > 11 && middle?.wall === run.wall) over = middle;
      if (lit.has(run.wall)) continue;
      const seen = await shot(page, canvas);
      await kit.away(page);
      await kit.frame(page);
      if ((await kit.state(page)).destaque !== null) problem('sem o ponteiro, a moldura fica');
      const plain = await shot(page, canvas);
      lit.set(run.wall, seen - plain);
      if (seen < plain + 150) problem(`a moldura da porta ${run.wall} não aparece: ${seen} pontos, e ${plain} sem ela`);
    }
  }
  if (lit.size !== 2) problem(`as portas destacadas: ${[...lit.keys()]}, e eram ${a} e ${b}`);
  if (widest <= 11) problem(`em lado nenhum da câmera uma folha tapa a outra: ${widest} passos`);
  if (over) {
    let rest = (await kit.hover(page, over)).destaque;
    if (rest !== over.wall) problem(`de volta ao ponto em que uma folha tapa a outra, o destaque está em ${rest}, e era ${over.wall}`);
    if (clicked) {
      const s = await rests(page, kit, over, 'a porta que fechou', problem, async () => {
        for (const type of ['mousePressed', 'mouseReleased']) await kit.mouse(page, type, over, { button: 'left', buttons: type === 'mousePressed' ? 1 : 0 });
        await kit.settle(page);
        const wall = await clicked();
        if (wall !== over.wall) problem(`o destaque estava na porta ${over.wall}, e o clique pediu a ${wall}`);
      });
      if (s.destaque === over.wall) problem(`a porta ${over.wall} fechou, e a moldura continua nela`);
      rest = s.destaque;
    }
    if (rest === null) problem('sob a folha que fechou não ficou a outra');
    else await wheelAway(page, kit, over, rest, problem);
  }
  await kit.away(page);
  return `molduras ${[...lit].map(([w, n]) => `${w}: ${n} pontos`).join(', ')}, ${widest} passos numa folha só`;
}

/**
 * Passa o ponteiro pelos lugares `spots` (em cm): só o muro que a página diz ser porta se destaca. Ao menos um deles tem de cair
 * no muro `wall`.
 */
export async function checkNoLitWall({ page, kit, spots, wall, problem }) {
  const under = [];
  for (const spot of spots) {
    const at = await kit.point(page, `tela(${spot})`);
    if (!at) { problem(`${spot} está fora da tela`); continue; }
    const s = await kit.hover(page, at);
    under.push(s.muro);
    if (s.destaque !== null && !s.portas.some((d) => d.muro === s.destaque)) problem(`em ${spot}, o destaque está no muro ${s.destaque}, que não é porta para a página`);
  }
  if (!under.includes(wall)) problem(`nenhum ponto caiu no muro ${wall}: ${under}`);
  await kit.away(page);
}
