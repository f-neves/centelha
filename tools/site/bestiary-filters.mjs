// O roteiro dos filtros do bestiário (fatia 6, tarefa 053): uma sequência fixa
// de filtros, buscas, ordens e fixadas, com o estado da página depois de cada
// passo (os ids à vista, na ordem; o texto do contador; as fixadas gravadas e o
// botão de cada uma; a seta da ordem; o aviso do limite).
//
// Rodado no site atual, grava a referência:
//   BASE=/centelha-rpg/ node tools/site/bestiary-filters.mjs <dist do site atual> [arquivo]
// (o arquivo padrão é `tools/site/bestiary-filters.json`). A P2
// (`checkBestiaryFilters`, em `hydration.mjs`) roda o mesmo roteiro na página
// em Rust e compara passo a passo.
import { writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';

const PIN_KEY = 'centelha:bestiario:fixadas';

/** O estado da página: os ids à vista, na ordem da lista; o contador; o que
 * está gravado nas fixadas; cada card fixado com o estado do botão (aria,
 * `title`, a estrela, a classe `ativo`); quantos botões estão acesos; a seta da
 * ordem; e o aviso aberto (título e texto), se houver. */
export const READ_STATE = `(() => {
  const cards = [...document.querySelectorAll('.besta-list .besta')];
  const dlg = document.querySelector('dialog.ui-dlg[open]');
  return {
    ids: cards.filter((c) => c.style.display !== 'none').map((c) => c.id),
    count: document.querySelector('.bf-count')?.textContent ?? null,
    stored: localStorage.getItem(${JSON.stringify(PIN_KEY)}),
    pinned: cards.filter((c) => c.classList.contains('fixada')).map((c) => { const b = c.querySelector('.besta-pin'); return [c.id, b?.getAttribute('aria-pressed') ?? null, b?.title ?? null, b?.querySelector('.besta-pin-ic')?.textContent ?? null, !!b?.classList.contains('ativo')]; }),
    lit: document.querySelectorAll('.besta-pin.ativo').length,
    arrow: document.querySelector('#ord-dir .ord-arw')?.textContent ?? null,
    notice: dlg ? [dlg.querySelector('.ui-dlg-tit')?.textContent ?? '', dlg.querySelector('.ui-dlg-msg')?.textContent ?? ''] : null,
  };
})()`;

/** A página montada: nenhuma ficha adiada, o contador escrito (o script da
 * página rodou) e dois quadros depois. */
const SETTLED = `new Promise((ok) => { const t0 = performance.now(); const go = () => { if ((!document.querySelector('template.besta-adiada') && document.querySelector('.bf-count')?.textContent) || performance.now() - t0 > 20000) requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(true), 50))); else setTimeout(go, 50); }; go(); })`;

/** Depois de um clique ou de um evento: dois quadros e 50 ms (o clique de
 * fixar do site atual espera um `import()` antes do aviso). */
const AFTER = 'new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(true), 50))))';

const fire = (sel, prop, value, event) => `(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return false; e[${JSON.stringify(prop)}] = ${JSON.stringify(value)}; e.dispatchEvent(new Event(${JSON.stringify(event)}, { bubbles: true })); return true; })()`;

/** Tudo desmarcado, a busca e a Centelha vazias, a ordem por nome (o sentido
 * volta a crescer com a troca do critério). */
const RESET = `(() => {
  for (const c of document.querySelectorAll('[data-bf]')) {
    if (c.type === 'checkbox') { if (c.checked) { c.checked = false; c.dispatchEvent(new Event('change', { bubbles: true })); } }
    else if (c.value !== '') { c.value = ''; c.dispatchEvent(new Event(c.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true })); }
  }
  const k = document.getElementById('ord-key'); k.value = 'nome'; k.dispatchEvent(new Event('change', { bubbles: true }));
  return true;
})()`;

const boxValues = (key) => `[...document.querySelectorAll('[data-bf="${key}"]')].map((e) => e.value)`;

/** O roteiro, na página `page` já aberta no bestiário. `reload` recarrega a
 * página e espera o script dela; `slow(rate)` liga a CPU lenta (0 desliga).
 * Devolve os passos: `{ step, state }`, e `extra` em alguns. */
export async function runScript(page, { reload, slow }) {
  const out = [];
  const read = async (step, extra) => {
    await page.eval(AFTER);
    out.push({ step, state: await page.eval(READ_STATE), ...(extra ? { extra } : {}) });
  };
  // começa sem fixadas gravadas
  await page.eval(`(() => { localStorage.removeItem(${JSON.stringify(PIN_KEY)}); return true; })()`);
  await reload();
  await page.eval(SETTLED);
  await page.eval(RESET);
  await read('início');

  // cada caixa de cada filtro, sozinha
  for (const key of ['tipo', 'porte', 'terreno', 'clima']) {
    for (const value of await page.eval(boxValues(key))) {
      const sel = `[data-bf="${key}"][value="${value.replace(/"/g, '\\"')}"]`;
      await page.eval(fire(sel, 'checked', true, 'change'));
      await read(`${key}: ${value}`);
      await page.eval(fire(sel, 'checked', false, 'change'));
    }
  }
  // cada Centelha
  for (const value of await page.eval(`[...document.querySelectorAll('[data-bf="centelha"] option')].map((o) => o.value).filter(Boolean)`)) {
    await page.eval(fire('[data-bf="centelha"]', 'value', value, 'change'));
    await read(`centelha: ${value}`);
  }
  await page.eval(fire('[data-bf="centelha"]', 'value', '', 'change'));
  // duas caixas de filtros diferentes juntas, e duas do mesmo filtro
  const firstKind = (await page.eval(boxValues('tipo')))[0];
  const terrains = await page.eval(boxValues('terreno'));
  await page.eval(fire(`[data-bf="tipo"][value="${firstKind}"]`, 'checked', true, 'change'));
  await page.eval(fire(`[data-bf="terreno"][value="${terrains[3]}"]`, 'checked', true, 'change'));
  await read(`tipo ${firstKind} e terreno ${terrains[3]}`);
  await page.eval(fire(`[data-bf="terreno"][value="${terrains[5]}"]`, 'checked', true, 'change'));
  await read(`tipo ${firstKind} e terrenos ${terrains[3]} ou ${terrains[5]}`);
  await page.eval(RESET);
  // a busca: com acento, sem acento, em maiúsculas, com espaço em volta, sem nada achado
  for (const q of ['dragão', 'dragao', 'DRAGÃO', '  lobo ', 'veneno', 'xyzzy']) {
    await page.eval(fire('[data-bf="q"]', 'value', q, 'input'));
    await read(`busca: ${JSON.stringify(q)}`);
  }
  // a busca com um filtro
  await page.eval(fire('[data-bf="q"]', 'value', 'veneno', 'input'));
  await page.eval(fire('[data-bf="centelha"]', 'value', '0', 'change'));
  await read('busca "veneno" e centelha 0');
  await page.eval(RESET);
  // cada critério de ordem nos dois sentidos (a troca do critério volta ao
  // sentido de partida dele)
  for (const key of await page.eval(`[...document.querySelectorAll('#ord-key option')].map((o) => o.value)`)) {
    await page.eval(fire('#ord-key', 'value', key, 'change'));
    await read(`ordem: ${key}`);
    await page.eval(`(() => { document.getElementById('ord-dir').click(); return true; })()`);
    await read(`ordem: ${key}, invertida`);
  }
  // uma ordem com filtro: a ordem fica quando o filtro muda
  await page.eval(fire('#ord-key', 'value', 'pv', 'change'));
  await page.eval(fire(`[data-bf="tipo"][value="${firstKind}"]`, 'checked', true, 'change'));
  await read(`ordem pv e tipo ${firstKind}`);
  await page.eval(RESET);

  // as fixadas: três (uma delas das adiadas), mais três, a sétima (o aviso),
  // desfixar uma, uma fixada fora do filtro, e recarregar com elas gravadas
  const ids = (await page.eval(READ_STATE)).ids;
  const pick = [3, 120, 320, 7, 60, 200, 250].map((i) => ids[i]);
  const pin = (id) => page.eval(`(() => { const b = document.getElementById(${JSON.stringify(id)})?.querySelector('.besta-pin'); if (!b) return false; b.click(); return true; })()`);
  for (const id of pick.slice(0, 3)) await pin(id);
  await read(`fixar ${pick.slice(0, 3).join(', ')}`);
  for (const id of pick.slice(3, 6)) await pin(id);
  await read(`fixar ${pick.slice(3, 6).join(', ')}`);
  await pin(pick[6]);
  await page.waitFor("!!document.querySelector('dialog.ui-dlg[open]')", 3000).catch(() => {});
  await read(`fixar a sétima, ${pick[6]}: o aviso`);
  await page.eval(`(() => { document.querySelector('dialog.ui-dlg[open] .ui-dlg-ok')?.click(); return true; })()`);
  await read('o aviso fechado');
  await pin(pick[1]);
  await read(`desfixar ${pick[1]}`);
  await page.eval(fire('[data-bf="q"]', 'value', 'dragão', 'input'));
  await read('fixadas com a busca "dragão" (as de fora aparecem e não contam)');
  await page.eval(fire('#ord-key', 'value', 'ameaca', 'change'));
  await read('fixadas com a busca e a ordem por ameaça');
  await page.eval(RESET);
  await reload();
  await page.eval(SETTLED);
  await read('recarregar com as fixadas gravadas');

  // filtro e ordem durante a montagem, com a CPU lenta: cada fatia entra já
  // filtrada e na ordem
  await slow(4);
  await reload();
  const pending = await page.eval(`new Promise((ok) => { const t0 = performance.now(); const go = () => { if (document.querySelector('.bf-count')?.textContent || performance.now() - t0 > 20000) { const n = document.querySelectorAll('template.besta-adiada').length; const q = document.querySelector('[data-bf="q"]'); q.value = 'lobo'; q.dispatchEvent(new Event('input', { bubbles: true })); const k = document.getElementById('ord-key'); k.value = 'pv'; k.dispatchEvent(new Event('change', { bubbles: true })); ok(n); } else setTimeout(go, 5); }; go(); })`);
  await page.eval(SETTLED);
  await slow(0);
  await read('busca "lobo" e ordem pv durante a montagem', { pending: pending > 0 });
  await page.eval(RESET);
  await page.eval(`(() => { localStorage.removeItem(${JSON.stringify(PIN_KEY)}); return true; })()`);
  return out;
}

/** As diferenças entre a referência (`want`) e o que a página deu (`got`), por
 * passo. `exceptions`: os passos que não se comparam, pelo nome, com o motivo.
 * `pairs`: pares de ids cuja ordem entre si não se compara (cada par conta como
 * um bloco: o lugar dele na lista ainda se compara). */
export function diffScript(want, got, { exceptions = {}, pairs = [] } = {}) {
  const out = [];
  const same = new Map(pairs.flatMap(([a, b]) => [[a, `${a}|${b}`], [b, `${a}|${b}`]]));
  const norm = (ids) => ids.map((id) => same.get(id) ?? id);
  if (want.length !== got.length) out.push(`${got.length} passos em vez de ${want.length}`);
  for (let i = 0; i < Math.min(want.length, got.length); i++) {
    const w = want[i];
    const g = got[i];
    if (w.step !== g.step) { out.push(`passo ${i}: "${g.step}" em vez de "${w.step}"`); break; }
    if (exceptions[w.step]) continue;
    const at = `passo "${w.step}"`;
    if (g.extra && g.extra.pending === false) out.push(`${at}: a montagem acabou antes do filtro (nada a provar)`);
    for (const k of ['count', 'stored', 'arrow', 'lit']) {
      if (JSON.stringify(w.state[k]) !== JSON.stringify(g.state[k])) out.push(`${at}: ${k} ${JSON.stringify(g.state[k])} em vez de ${JSON.stringify(w.state[k])}`);
    }
    if (JSON.stringify(w.state.notice) !== JSON.stringify(g.state.notice)) out.push(`${at}: o aviso ${JSON.stringify(g.state.notice)} em vez de ${JSON.stringify(w.state.notice)}`);
    if (JSON.stringify(w.state.pinned) !== JSON.stringify(g.state.pinned)) out.push(`${at}: as fixadas ${JSON.stringify(g.state.pinned)} em vez de ${JSON.stringify(w.state.pinned)}`);
    const wi = norm(w.state.ids);
    const gi = norm(g.state.ids);
    if (JSON.stringify(wi) !== JSON.stringify(gi)) {
      const p = wi.findIndex((id, j) => gi[j] !== id);
      out.push(`${at}: ${gi.length} à vista em vez de ${wi.length}; na posição ${p < 0 ? wi.length : p}, ${gi[p < 0 ? wi.length : p] ?? '(nada)'} em vez de ${wi[p] ?? '(nada)'}`);
    }
  }
  return out;
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, '$1'))) {
  const [dist, file = 'tools/site/bestiary-filters.json'] = process.argv.slice(2);
  if (!dist) throw new Error('uso: node tools/site/bestiary-filters.mjs <dist do site atual> [arquivo]');
  const base = process.env.BASE || detectBase(resolve(dist));
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  // numa janela própria: numa aba de fundo o requestAnimationFrame para
  const page = await browser.newPage({ newWindow: true });
  await page.send('Page.enable');
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await page.goto(`${server.origin}${base}bestiario/`);
  const steps = await runScript(page, {
    reload: async () => { await page.send('Page.reload', {}); await page.waitFor("document.readyState === 'complete'", 30000); },
    slow: (rate) => page.send('Emulation.setCPUThrottlingRate', { rate: rate || 1 }),
  });
  await browser.close();
  await server.close();
  const dry = steps.find((s) => s.extra?.pending === false);
  if (dry) {
    console.error(`FALHA no passo "${dry.step}" a montagem acabou antes do filtro; o arquivo não foi gravado`);
    process.exit(1);
  }
  writeFileSync(file, JSON.stringify({
    note: 'O roteiro dos filtros do bestiário no site atual: o estado da página depois de cada passo (ids à vista na ordem, contador, fixadas gravadas e o botão de cada uma, a seta da ordem, o aviso). Gerado por tools/site/bestiary-filters.mjs a partir do dist do site atual.',
    steps,
  }, null, 0) + '\n');
  console.log(`${steps.length} passos`);
}
