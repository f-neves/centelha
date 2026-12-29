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
  // Uma rolagem suave que já vinha de antes (de um `focus()` comum, por exemplo) segue por cima do `scrollTo` instantâneo, e
  // empurra a página até o fim dela: 100 px sem a fita se refazer. Só se mede com a página parada por seis quadros
  const still = async () => {
    const ok = await ev('new Promise((ok) => { const end = performance.now() + 5000; let was = NaN, same = 0; const go = () => { same = scrollY === was ? same + 1 : 0; was = scrollY; if (same >= 6) ok(true); else if (performance.now() > end) ok(false); else requestAnimationFrame(go); }; go(); })');
    if (!ok) problem('fita parada: a página não parou de rolar');
  };
  // o foco numa célula dois Ticks à frente, e ela a 200 px da janela: abaixo (`below`) ou acima. `null` quando a página não tem
  // lugar para isso; acima, a página tem de poder encolher 400 px sem chegar ao fim, que a faria andar por força
  const leave = async (below) => {
    await still();
    return ev(`(() => {
      const fita = document.getElementById(${q(box)}), now = Number(fita.querySelector('td.fita-agora').dataset.t);
      const cell = fita.querySelector('td[data-p="0"][data-t="' + (now + 2) + '"]');
      const at = cell.getBoundingClientRect(), top = ${below} ? scrollY + at.top - innerHeight - 200 : scrollY + at.bottom + 200;
      if (top < 0 || (!${below} && top > document.documentElement.scrollHeight - innerHeight - 400)) return null;
      cell.focus({ preventScroll: true });
      scrollTo({ top, behavior: 'instant' });
      fita.querySelector('table').__p2 = true;
      const r = cell.getBoundingClientRect();
      window.__p2seen = document.elementFromPoint(innerWidth / 2, innerHeight / 2);
      return { at: '0,' + (now + 2), y: window.__p2seen.getBoundingClientRect().top, away: r.bottom < 0 || r.top > innerHeight };
    })()`);
  };
  const sides = [];
  for (const below of [true, false]) {
    const from = await leave(below);
    if (!from) continue;
    sides.push(below);
    const where = `com a fita ${below ? 'abaixo' : 'acima'} da janela`;
    if (!from.away) { problem(`fita parada: a página não rola para longe da célula, ${where} (${q(from)})`); return; }
    await redraw();
    const moved = await ev(`new Promise((ok) => { let n = 0, far = 0; const go = () => { far = Math.max(far, Math.abs(window.__p2seen.getBoundingClientRect().top - ${from.y})); if (++n > 40) ok(Math.round(far)); else requestAnimationFrame(go); }; go(); })`);
    if (await ev(`document.getElementById(${q(box)}).querySelector('table').__p2 === true`)) problem(`fita parada: a fita não se refez, ${where}`);
    if (moved > 1) problem(`fita parada: ${where}, o que estava à vista andou ${moved} px porque ela se refez`);
    const now = await ev(FOCUS(box));
    if (now?.at !== from.at) problem(`fita parada: ${where}, o foco estava na célula ${from.at} e ficou em ${q(now)}`);
    if (back) await back();
  }
  if (!sides.length) { problem('fita parada: a página não tem lugar para deixar a fita fora da janela'); return; }
  if (!arrows) return;
  const start = await leave(sides[0]);
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'ArrowRight', code: 'ArrowRight', windowsVirtualKeyCode: 39 });
  // a rolagem é suave: vale quando a célula chega à vista
  let next = null;
  for (const end = Date.now() + 5000; Date.now() < end && !next?.seen; await new Promise((ok) => setTimeout(ok, 50))) next = await ev(FOCUS(box));
  const want = start.at.replace(/\d+$/, (t) => Number(t) + 1);
  if (next?.at !== want || !next.seen) problem(`fita parada: a seta levou o foco a ${q(next)}, e era a célula ${want}, à vista`);
}
