// A fita do tempo se refaz sem mexer na página (tarefa 152), nas três telas que a usam: a demonstração, a do Mestre e a do
// jogador. Com o foco numa célula e a página rolada para longe dela, a fita refeita deixa a página onde está, e o foco segue na
// mesma célula. Pelas setas é o contrário: a célula nova tem de ficar à vista.
//
// O foco comum começa uma rolagem suave, que só anda nos quadros seguintes: por isso a página é seguida por 40 quadros. O que se
// segue é o que está no meio da janela, e não o número da rolagem: a fita refeita pode ficar mais baixa, e o navegador desconta da
// rolagem a diferença para que o que se lê não saia do lugar.

const q = JSON.stringify;

/** O foco agora: a linha e o Tick da célula, se ela está na fita `box`, e se está inteira na janela. */
const FOCUS = (box) => `(() => { const a = document.activeElement; if (!a?.matches(${q(`#${box} td[data-p]`)})) return null; const r = a.getBoundingClientRect(); return { at: a.dataset.p + ',' + a.dataset.t, seen: r.top >= 0 && r.bottom <= innerHeight && r.left >= 0 && r.right <= innerWidth }; })()`;

/**
 * `box`: o id da caixa da fita. `redraw`: refaz a fita sem tirar o foco dela. `back`: o que a devolve a como estava. `arrows`: a
 * tela anda pela fita com as setas.
 */
export async function checkFitaStays({ page, box, redraw, back, arrows = false, problem }) {
  const ev = (e) => page.eval(e);
  // o foco numa célula dois Ticks à frente, e a página perto da ponta mais longe dela (no fim exato, uma página que encolhe anda por força)
  const leave = () => ev(`(() => {
    const fita = document.getElementById(${q(box)}), now = Number(fita.querySelector('td.fita-agora').dataset.t);
    const cell = fita.querySelector('td[data-p="0"][data-t="' + (now + 2) + '"]');
    cell.scrollIntoView({ block: 'center', behavior: 'instant' });
    cell.focus({ preventScroll: true });
    const end = document.documentElement.scrollHeight - innerHeight - 100;
    scrollTo({ top: scrollY > end / 2 ? 0 : end, behavior: 'instant' });
    fita.querySelector('table').__p2 = true;
    const r = cell.getBoundingClientRect();
    window.__p2seen = document.elementFromPoint(innerWidth / 2, innerHeight / 2);
    return { at: '0,' + (now + 2), y: window.__p2seen.getBoundingClientRect().top, away: r.bottom < 0 || r.top > innerHeight };
  })()`);
  const from = await leave();
  if (!from.away) { problem(`fita parada: a página não rola para longe da célula (${q(from)})`); return; }
  await redraw();
  const moved = await ev(`new Promise((ok) => { let n = 0, far = 0; const go = () => { far = Math.max(far, Math.abs(window.__p2seen.getBoundingClientRect().top - ${from.y})); if (++n > 40) ok(Math.round(far)); else requestAnimationFrame(go); }; go(); })`);
  if (await ev(`document.getElementById(${q(box)}).querySelector('table').__p2 === true`)) problem('fita parada: a fita não se refez');
  if (moved > 1) problem(`fita parada: o que estava à vista andou ${moved} px porque a fita se refez`);
  const now = await ev(FOCUS(box));
  if (now?.at !== from.at) problem(`fita parada: o foco estava na célula ${from.at} e ficou em ${q(now)}`);
  if (back) await back();
  if (!arrows) return;
  const start = await leave();
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'ArrowRight', code: 'ArrowRight', windowsVirtualKeyCode: 39 });
  // a rolagem é suave: vale quando a célula chega à vista
  let next = null;
  for (const end = Date.now() + 5000; Date.now() < end && !next?.seen; await new Promise((ok) => setTimeout(ok, 50))) next = await ev(FOCUS(box));
  const want = start.at.replace(/\d+$/, (t) => Number(t) + 1);
  if (next?.at !== want || !next.seen) problem(`fita parada: a seta levou o foco a ${q(next)}, e era a célula ${want}, à vista`);
}
