// O tabuleiro no celular, nas três páginas do Grid (`grid/`, `mesa/combate/` e `mesa/jogador/`): com toque, ele aparece inteiro
// na janela, sem rolar. O que vale é o que está pintado sob o ponto (`elementFromPoint`), e não o tamanho da caixa: um bloco que
// corta o que sobra deixa a caixa inteira e a tela vazia.

/** As janelas: dois celulares em pé, um deitado, o deitado com a barra do navegador, e um tablet. */
const WINDOWS = [[390, 664], [360, 640], [844, 390], [844, 330], [1024, 768]];
const DESKTOP = { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false };

/**
 * `stage`: o id do palco. `near`: os controles que ficam entre o tabuleiro e o resto. `far`: um controle do resto. `notices`: os
 * avisos que têm de ser vistos sem rolar. A página volta à janela do computador.
 */
export async function checkPhoneBoard({ page, stage, near, far, notices, problem }) {
  const frames = 'new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))';
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
  for (const [width, height] of WINDOWS) {
    await page.send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: true });
    await page.eval("scrollTo({ top: 0, behavior: 'instant' })");
    await page.eval(frames);
    const r = await page.eval(`(async () => {
      const get = (id) => document.getElementById(id);
      const stage = get(${JSON.stringify(stage)});
      const box = () => { const b = stage.getBoundingClientRect(); return [b.left, b.top, b.right, b.bottom].map(Math.round); };
      const seen = (e, x, y) => { const at = document.elementFromPoint(x, y); return !!at && e.contains(at); };
      // o menu lateral escorrega para fora quando a janela encolhe: espera até um segundo e meio pelo tabuleiro à vista
      const spots = () => { const b = stage.getBoundingClientRect(); return [[b.left + 6, b.top + 6], [b.right - 6, b.top + 6], [b.left + 6, b.bottom - 6], [b.right - 6, b.bottom - 6], [(b.left + b.right) / 2, (b.top + b.bottom) / 2]]; };
      const lost = () => spots().filter(([x, y]) => !seen(stage, x, y));
      for (const end = performance.now() + 1500; lost().length && performance.now() < end;) await new Promise((ok) => setTimeout(ok, 50));
      const b = stage.getBoundingClientRect();
      const out = { touch: matchMedia('(pointer: coarse)').matches, scrolled: scrollY, box: box(), hidden: lost().map((p) => p.map(Math.round)), wide: document.documentElement.scrollWidth - innerWidth, order: [], notices: [] };
      const top = (id) => get(id).getBoundingClientRect().top;
      for (const id of ${JSON.stringify(near)}) if (!(top(id) >= b.bottom - 1 && top(id) < top(${JSON.stringify(far)}))) out.order.push(id);
      for (const id of ${JSON.stringify(notices)}) {
        const e = get(id);
        const [was, text] = [e.hidden, e.textContent];
        e.hidden = false; e.textContent = 'Sem conexão. A mesa tenta de novo sozinha.';
        await ${frames};
        const n = e.getBoundingClientRect();
        if (!(n.top >= 0 && n.bottom <= innerHeight + 1 && seen(e, n.left + 12, (n.top + n.bottom) / 2))) out.notices.push([id, Math.round(n.top), Math.round(n.bottom)]);
        e.textContent = text; e.hidden = was;
      }
      return out;
    })()`);
    const say = (m) => problem(`celular, ${width} por ${height}: ${m}`);
    if (!r.touch) say('a janela da prova não é de toque');
    if (r.scrolled !== 0) say(`a página abriu rolada em ${r.scrolled}`);
    if (r.hidden.length) say(`o tabuleiro não aparece inteiro sem rolar: a caixa é ${JSON.stringify(r.box)}, e outra coisa está em ${JSON.stringify(r.hidden)}`);
    // a beirada dos dois lados, para rolar a página com o dedo também quando o tabuleiro o segura
    if (r.box[0] < 12 || width - r.box[2] < 12) say(`sem beirada ao lado do tabuleiro: ${JSON.stringify(r.box)}`);
    if (r.box[3] - r.box[1] < 150) say(`o tabuleiro ficou com ${r.box[3] - r.box[1]} px de altura`);
    if (r.wide > 0) say(`a página rola ${r.wide} px para o lado`);
    if (r.order.length) say(`fora do lugar, logo abaixo do tabuleiro: ${JSON.stringify(r.order)}`);
    if (r.notices.length) say(`avisos fora da vista: ${JSON.stringify(r.notices)}`);
  }
  await page.send('Emulation.setTouchEmulationEnabled', { enabled: false });
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await page.eval(frames);
}
