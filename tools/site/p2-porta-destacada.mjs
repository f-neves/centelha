// A porta destacada do tabuleiro, nas duas páginas do combate: a moldura fica na porta que recebe o clique, também com duas
// folhas abertas uma na frente da outra, e nunca aponta um muro que a página não diz ser porta.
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
 * Passa o ponteiro pelas portas abertas `a` e `b`, vizinhas, em até oito lados da câmera. Precisa achar as duas destacadas, com a
 * moldura de cada uma no desenho, e uma folha tapando parte da outra.
 *
 * As folhas são iguais e paralelas, e a linha do ponteiro passa pelo meio das duas, a dez passos um do outro: a que ocupa mais de
 * dez passos seguidos cobre um pedaço da vizinha.
 */
export async function checkLitDoors({ page, kit, canvas, a, b, problem }) {
  await kit.show(page);
  const lit = new Map();
  let widest = 0;
  for (let turn = 0; turn < 8 && !(lit.size === 2 && widest > 11); turn += 1) {
    const [p, q] = [await kit.point(page, `muro(${a})`), await kit.point(page, `muro(${b})`)];
    const run = { wall: null, n: 0 };
    for (let k = -10; p && q && k <= 20; k += 1) {
      const s = await kit.hover(page, { x: p.x + ((q.x - p.x) * k) / 10, y: p.y + ((q.y - p.y) * k) / 10 });
      const door = s.portas.some((d) => d.muro === s.muro) && s.previa !== null;
      if (s.destaque !== (door ? s.muro : null)) problem(`o clique vai para o muro ${s.muro} (prévia ${JSON.stringify(s.previa)}), e o destaque está em ${s.destaque}`);
      run.n = run.wall === s.destaque ? run.n + 1 : 1;
      run.wall = s.destaque;
      if (![a, b].includes(run.wall)) continue;
      widest = Math.max(widest, run.n);
      if (lit.has(run.wall)) continue;
      const seen = await shot(page, canvas);
      await kit.away(page);
      await kit.frame(page);
      if ((await kit.state(page)).destaque !== null) problem('sem o ponteiro, a moldura fica');
      const plain = await shot(page, canvas);
      lit.set(run.wall, seen - plain);
      if (seen < plain + 150) problem(`a moldura da porta ${run.wall} não aparece: ${seen} pontos, e ${plain} sem ela`);
    }
    if (!(await kit.turn(page))) break;
  }
  if (lit.size !== 2) problem(`as portas destacadas: ${[...lit.keys()]}, e eram ${a} e ${b}`);
  if (widest <= 11) problem(`em lado nenhum da câmera uma folha tapa a outra: ${widest} passos`);
  await kit.away(page);
  return `molduras ${[...lit].map(([w, n]) => `${w}: ${n} pontos`).join(', ')}, ${widest} passos numa folha só`;
}

/** Passa o ponteiro pelos lugares `spots` (em cm): só o muro que a página diz ser porta se destaca. */
export async function checkNoLitWall({ page, kit, spots, problem }) {
  for (const spot of spots) {
    const at = await kit.point(page, `tela(${spot})`);
    if (!at) { problem(`${spot} está fora da tela`); continue; }
    const s = await kit.hover(page, at);
    if (s.destaque !== null && !s.portas.some((d) => d.muro === s.destaque)) problem(`em ${spot}, o destaque está no muro ${s.destaque}, que não é porta para a página`);
  }
  await kit.away(page);
}
