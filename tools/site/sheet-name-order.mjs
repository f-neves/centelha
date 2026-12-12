// Gera `crates/centelha-web/tests/sheet-name-order.json`: a ordem em que a
// ficha do site atual mostra os nomes das listas que ela ordena com
// `localeCompare('pt', { sensitivity: 'base' })` (as Habilidades e as
// Secundárias, `renderSkills` e `renderSecondary` de `ficha-engine.ts`),
// grupo a grupo, lida da página aberta no navegador. O teste
// `tests/sheet_name_order.rs` confere a ordem da chave compartilhada
// (`centelha_web::sort::sort_names`) com ela.
//   node tools/site/sheet-name-order.mjs <dist do site atual>   (BASE no ambiente)
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';
import { fonteDoDist } from './fonte.mjs';

const [dist] = process.argv.slice(2);
if (!dist) throw new Error('uso: node tools/site/sheet-name-order.mjs <dist do site atual>');
const fonte = fonteDoDist(dist);
const base = process.env.BASE || detectBase(resolve(dist));
const server = await serve(resolve(dist), base);
const browser = await launch();
const page = await browser.newPage();
await page.send('Page.enable');
await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
await page.goto(`${server.origin}${base}ficha/`);
await page.eval("(() => { localStorage.removeItem('centelha:ficha'); return true; })()");
await page.goto(`${server.origin}${base}ficha/`);
await page.waitFor("document.querySelectorAll('#skills .hgrupo').length > 0 && document.querySelectorAll('#secondary .hgrupo').length > 0", 30000);
// Só as linhas com nome em texto: as Secundárias livres têm o nome num campo.
const lists = await page.eval(`(() => {
  const read = (root) => [...document.querySelectorAll('#' + root + ' .hgrupo')].map((g) => ({
    group: g.querySelector('h3').textContent.trim(),
    names: [...g.querySelectorAll('.trow > .nm')].filter((n) => !n.querySelector('input')).map((n) => n.textContent.trim()),
  })).filter((g) => g.names.length);
  return { skills: read('skills'), secondary: read('secondary') };
})()`);
await browser.close();
await server.close();
const out = 'crates/centelha-web/tests/sheet-name-order.json';
writeFileSync(out, JSON.stringify({
  note: 'A ordem dos nomes na ficha do site atual (renderSkills e renderSecondary de src/lib/ficha-engine.ts, localeCompare pt com sensitivity base), grupo a grupo, lida da página no navegador por tools/site/sheet-name-order.mjs.',
  fonte,
  ...lists,
}, null, 1) + '\n');
console.log(out, lists.skills.map((g) => `${g.group} ${g.names.length}`).join(', '), '|', lists.secondary.map((g) => `${g.group} ${g.names.length}`).join(', '));
