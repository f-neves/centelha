// A imagem da criatura na peça (tarefa 150), nas duas páginas do combate. As imagens são as do próprio site: a antiga da
// criatura (o Xorn) ou, na que só tem a nova, a miniatura da galeria (o Lobo). Com `FOTOS=<pasta>`, grava o tabuleiro de
// longe e de perto, no tema claro e no escuro.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const LIST = 'dados/mesa-ilustracoes.json';
export const WOLF = 'bestiario-galeria/lobo_01_mini.webp';
export const XORN = 'bestiario/xorn_criatura.webp';

/** O que a página pediu à rede das ilustrações: a lista e as imagens do bestiário, na ordem. */
export const pictureRequests = (page) => page.eval(`performance.getEntriesByType('resource').map((r) => new URL(r.name).pathname).filter((p) => p.endsWith('${LIST}') || p.includes('/bestiario')).map((p) => p.replace(/^.*?\\/(dados|bestiario)/, '$1'))`);

/** As fotos do tabuleiro: `canvas` é o id dele. Devolve o zoom e o tema como estavam. */
export async function photograph(page, canvas, name) {
  if (!process.env.FOTOS) return;
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const box = JSON.parse(await page.eval(`(() => { const e = document.getElementById('${canvas}'); e.scrollIntoView({ block: 'center', behavior: 'instant' }); const r = e.getBoundingClientRect(); return JSON.stringify([r.x + r.width / 2, r.y + r.height / 2]); })()`));
  const wheel = async (deltaY) => { await page.send('Input.dispatchMouseEvent', { type: 'mouseWheel', x: box[0], y: box[1], deltaX: 0, deltaY }); await wait(400); };
  const was = await page.eval("document.documentElement.getAttribute('data-theme')");
  for (const [where, turn] of [['longe', 0], ['perto', -900]]) {
    if (turn) await wheel(turn);
    for (const theme of ['classico', 'escuro']) {
      await page.eval(`document.documentElement.setAttribute('data-theme', '${theme}')`);
      await wait(400);
      writeFileSync(join(process.env.FOTOS, `peca-${name}-${where}-${theme}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    }
    if (turn) await wheel(-turn);
  }
  await page.eval(was === null ? "document.documentElement.removeAttribute('data-theme')" : `document.documentElement.setAttribute('data-theme', ${JSON.stringify(was)})`);
}
