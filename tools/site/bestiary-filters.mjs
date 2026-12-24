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
import { fonteDoDist } from './fonte.mjs';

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

/** O prazo das esperas da montagem, em ms (o mesmo de antes da tarefa 071). */
export const SETTLE_LIMIT_MS = 20000;

/** A montagem acabada no site atual (que não marca o fim): nenhuma ficha
 * adiada e o contador escrito. É a condição de quando se grava a referência. */
export const MOUNTED_LEGACY = "!document.querySelector('template.besta-adiada') && !!document.querySelector('.bf-count')?.textContent";

/** A montagem acabada na página em Rust: o `<html data-bestiario-montado>` que
 * a ilha põe no fim da montagem (`bestiary_mount.rs`) e o contador escrito. */
export const MOUNTED_RUST = "document.documentElement?.hasAttribute('data-bestiario-montado') && !!document.querySelector('.bf-count')?.textContent";

/** O que uma espera informa: o tempo, se saiu pelo prazo, as fichas ainda
 * adiadas e o texto do contador. */
const WAIT_INFO = "({ ms: Math.round(performance.now() - t0), timedOut: !done, left: document.querySelectorAll('template.besta-adiada').length, count: document.querySelector('.bf-count')?.textContent ?? null })";

/** Espera a montagem (`cond`) até o prazo e, depois, dois quadros e 50 ms.
 * Devolve `WAIT_INFO`; quem chama decide o que fazer com um estouro. */
const settled = (cond) => `new Promise((ok) => { const t0 = performance.now(); const go = () => { const done = (${cond}); if (done || performance.now() - t0 > ${SETTLE_LIMIT_MS}) { const info = ${WAIT_INFO}; requestAnimationFrame(() => requestAnimationFrame(() => setTimeout(() => ok(info), 50))); } else setTimeout(go, 50); }; go(); })`;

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
 * página e espera o script dela; `slow(rate)` liga a CPU lenta (0 desliga);
 * `mounted`, a condição de montagem acabada (`MOUNTED_LEGACY` no site atual,
 * `MOUNTED_RUST` na página em Rust); `onWait(name, info)` recebe cada espera
 * da montagem (tarefa 071: o tempo e se saiu pelo prazo).
 * Devolve os passos: `{ step, state }`, e `extra` em alguns. */
export async function runScript(page, { reload, slow, mounted = MOUNTED_LEGACY, onWait = () => {} }) {
  const out = [];
  const SETTLED = settled(mounted);
  const read = async (step, extra) => {
    await page.eval(AFTER);
    out.push({ step, state: await page.eval(READ_STATE), ...(extra ? { extra } : {}) });
  };
  // começa sem fixadas gravadas
  await page.eval(`(() => { localStorage.removeItem(${JSON.stringify(PIN_KEY)}); return true; })()`);
  await reload();
  onWait('montagem 1', await page.eval(SETTLED));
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
  onWait('montagem 2', await page.eval(SETTLED));
  await read('recarregar com as fixadas gravadas');

  // filtro e ordem durante a montagem, com a CPU lenta: cada fatia entra já
  // filtrada e na ordem
  await slow(4);
  await reload();
  const start = await page.eval(`new Promise((ok) => { const t0 = performance.now(); const go = () => { const done = !!document.querySelector('.bf-count')?.textContent; if (done || performance.now() - t0 > ${SETTLE_LIMIT_MS}) { const info = ${WAIT_INFO}; const q = document.querySelector('[data-bf="q"]'); q.value = 'lobo'; q.dispatchEvent(new Event('input', { bubbles: true })); const k = document.getElementById('ord-key'); k.value = 'pv'; k.dispatchEvent(new Event('change', { bubbles: true })); ok(info); } else setTimeout(go, 5); }; go(); })`);
  onWait('contador com a CPU lenta', start);
  const pending = start.left;
  onWait('montagem 3, com a CPU lenta', await page.eval(SETTLED));
  await slow(0);
  await read('busca "lobo" e ordem pv durante a montagem', { pending: pending > 0 });
  await page.eval(RESET);
  await page.eval(`(() => { localStorage.removeItem(${JSON.stringify(PIN_KEY)}); return true; })()`);
  return out;
}

/** Ouve, numa aba com o domínio Network ligado, o pedido do pacote `_bg.wasm`
 * (tarefa 073). `stop()` desliga e devolve quando o primeiro pedido saiu, em ms
 * desde `t0` (`Date.now()` de quem chama), ou `null` se não saiu. */
export function watchPackage(page, t0) {
  let at = null;
  const off = page.on('Network.requestWillBeSent', (p) => {
    if (at === null && /_bg\.wasm(\?|$)/.test(p.request?.url ?? '')) at = Date.now();
  });
  return { stop: () => { off(); return at === null ? null : at - t0; } };
}

/** As esperas da montagem (tarefa 071): `waits` é a lista de `[name, info]`
 * na ordem; `info` é `WAIT_INFO` (`ms`, `timedOut`, `left`, `count`), e o da
 * recarga pode trazer `limitS` e, na recarga com a CPU lenta, `pkgMs`: quando
 * o pacote `_bg.wasm` foi pedido, em ms desde o começo da recarga (`null`:
 * não foi pedido). Devolve a linha de tempos e os problemas: uma espera que
 * saiu pelo prazo é falha, com as fichas adiadas e o contador; na recarga sem
 * o pedido do pacote, com o motivo de a página não ter ficado ociosa (o
 * carregador das ilhas pede o pacote num `requestIdleCallback`; o defeito do
 * site que a tarefa 069 corrige). */
export function waitReport(waits) {
  const pkg = (i) => (i.pkgMs === undefined ? '' : i.pkgMs === null ? ', pacote não pedido' : `, pacote pedido aos ${(i.pkgMs / 1000).toFixed(1)} s`);
  const line = waits.length ? `esperas: ${waits.map(([name, i]) => `${name} ${(i.ms / 1000).toFixed(1)} s${i.timedOut ? ' (prazo)' : ''}${pkg(i)}`).join(', ')}` : '';
  const why = (i) => (i.pkgMs === undefined ? '' : i.pkgMs === null ? ', o pacote não foi pedido: a página não ficou ociosa' : `, o pacote foi pedido aos ${(i.pkgMs / 1000).toFixed(1)} s`);
  const problems = waits.filter(([, i]) => i.timedOut).map(([name, i]) => `bestiário, os filtros: a espera "${name}" saiu pelo prazo de ${i.limitS ?? SETTLE_LIMIT_MS / 1000} s${why(i)}, com ${i.left ?? '?'} fichas adiadas e o contador ${JSON.stringify(i.count ?? null)}`);
  return { line, problems };
}

/** O autoteste das esperas: a linha e os problemas do `waitReport`, e as
 * duas condições de montagem. Devolve uma linha por caso, `ok` ou `FALHA`
 * (o formato dos outros autotestes da P2). */
export function waitSelfTest() {
  const lines = [];
  const check = (name, ok, detail = '') => lines.push(`${ok ? 'ok   ' : 'FALHA'} ${name}${ok || !detail ? '' : `: ${detail}`}`);
  const ok1 = { ms: 412, timedOut: false, left: 0, count: '333 criaturas' };
  const late = { ms: 20013, timedOut: true, left: 120, count: '333 criaturas' };
  const reload = { ms: 30000, timedOut: true, left: 309, count: null, limitS: 30 };
  let r = waitReport([]);
  check('sem esperas, sem linha e sem problema', r.line === '' && r.problems.length === 0, JSON.stringify(r));
  r = waitReport([['montagem 1', ok1]]);
  check('espera dentro do prazo: a linha com o tempo, sem problema', r.line === 'esperas: montagem 1 0.4 s' && r.problems.length === 0, JSON.stringify(r));
  r = waitReport([['montagem 1', ok1], ['montagem 2', late]]);
  check('espera que saiu pelo prazo: marcada na linha', r.line === 'esperas: montagem 1 0.4 s, montagem 2 20.0 s (prazo)', r.line);
  check('espera que saiu pelo prazo: vira falha com o motivo', r.problems.length === 1 && r.problems[0] === 'bestiário, os filtros: a espera "montagem 2" saiu pelo prazo de 20 s, com 120 fichas adiadas e o contador "333 criaturas"', JSON.stringify(r.problems));
  r = waitReport([['recarga 3', reload]]);
  check('recarga que não hidratou: o prazo dela e o contador vazio', r.problems.length === 1 && r.problems[0].includes('prazo de 30 s, com 309 fichas adiadas e o contador null'), JSON.stringify(r.problems));
  r = waitReport([['montagem 1', late], ['montagem 3, com a CPU lenta', late]]);
  check('dois estouros, duas falhas', r.problems.length === 2, JSON.stringify(r.problems));
  check('na página em Rust, a montagem espera o data-bestiario-montado', MOUNTED_RUST.includes("hasAttribute('data-bestiario-montado')"));
  check('no site atual, a montagem espera as fichas adiadas acabarem', MOUNTED_LEGACY.includes('template.besta-adiada') && !MOUNTED_LEGACY.includes('data-bestiario-montado'));
  check('o prazo não cresceu', SETTLE_LIMIT_MS === 20000);
  // o pedido do pacote na recarga lenta (a volta do defeito da tarefa 069 do site)
  r = waitReport([['recarga 3, com a CPU lenta', { ms: 2310, timedOut: false, pkgMs: 1442 }]]);
  check('recarga lenta: a linha diz quando o pacote foi pedido', r.line === 'esperas: recarga 3, com a CPU lenta 2.3 s, pacote pedido aos 1.4 s' && r.problems.length === 0, JSON.stringify(r));
  r = waitReport([['recarga 3, com a CPU lenta', { ms: 30400, timedOut: true, limitS: 30, pkgMs: null, left: 293, count: '' }]]);
  check('recarga lenta sem o pedido do pacote: a falha diz que a página não ficou ociosa', r.line.endsWith('30.4 s (prazo), pacote não pedido') && r.problems.length === 1 && r.problems[0] === 'bestiário, os filtros: a espera "recarga 3, com a CPU lenta" saiu pelo prazo de 30 s, o pacote não foi pedido: a página não ficou ociosa, com 293 fichas adiadas e o contador ""', JSON.stringify(r));
  r = waitReport([['recarga 3, com a CPU lenta', { ms: 30400, timedOut: true, limitS: 30, pkgMs: 29251, left: 293, count: '' }]]);
  check('recarga lenta com o pacote pedido tarde: a falha diz quando, sem culpar o ocioso', r.problems.length === 1 && r.problems[0].includes('o pacote foi pedido aos 29.3 s') && !r.problems[0].includes('ociosa'), JSON.stringify(r.problems));
  // o pedido do pacote ouvido na rede, numa aba de mentira (tarefa 073)
  {
    const handlers = new Map();
    const fakePage = { on: (m, fn) => { handlers.set(m, fn); return () => handlers.delete(m); } };
    const w = watchPackage(fakePage, Date.now());
    handlers.get('Network.requestWillBeSent')?.({ request: { url: 'http://127.0.0.1:1/centelha/img/a_01.webp' } });
    handlers.get('Network.requestWillBeSent')?.({ request: { url: 'http://127.0.0.1:1/centelha/pkg/centelha_bestiario_bg.wasm' } });
    const ms = w.stop();
    check('pacote pela rede: uma imagem não conta, o _bg.wasm conta', typeof ms === 'number' && ms >= 0, String(ms));
    check('pacote pela rede: parar desliga o ouvinte', handlers.size === 0);
    const w2 = watchPackage(fakePage, Date.now());
    handlers.get('Network.requestWillBeSent')?.({ request: { url: 'http://127.0.0.1:1/centelha/pkg/centelha_bestiario.js' } });
    check('pacote pela rede: sem o pedido do _bg.wasm, null', w2.stop() === null);
    const w3 = watchPackage(fakePage, Date.now());
    handlers.get('Network.requestWillBeSent')?.({ request: { url: 'http://127.0.0.1:1/centelha/img/a_01.webp' } });
    check('pacote pela rede: só uma imagem, null', w3.stop() === null);
  }
  return lines;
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
  const fonte = fonteDoDist(dist);
  const base = process.env.BASE || detectBase(resolve(dist));
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  // numa janela própria: numa aba de fundo o requestAnimationFrame para
  const page = await browser.newPage({ newWindow: true });
  await page.send('Page.enable');
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await page.goto(`${server.origin}${base}bestiario/`);
  const waits = [];
  const steps = await runScript(page, {
    // A marca no documento antigo (tarefa 074): sem ela, a espera podia ver o
    // `complete` da página de antes da recarga.
    reload: async () => { await page.eval('window.__old = true'); await page.send('Page.reload', {}); await page.waitFor("!window.__old && document.readyState === 'complete'", 30000); },
    slow: (rate) => page.send('Emulation.setCPUThrottlingRate', { rate: rate || 1 }),
    onWait: (name, info) => waits.push([name, info]),
  });
  await browser.close();
  await server.close();
  const { line, problems } = waitReport(waits);
  console.log(line);
  if (problems.length) {
    for (const m of problems) console.error(`FALHA ${m}; o arquivo não foi gravado`);
    process.exit(1);
  }
  const dry = steps.find((s) => s.extra?.pending === false);
  if (dry) {
    console.error(`FALHA no passo "${dry.step}" a montagem acabou antes do filtro; o arquivo não foi gravado`);
    process.exit(1);
  }
  writeFileSync(file, JSON.stringify({
    note: 'O roteiro dos filtros do bestiário no site atual: o estado da página depois de cada passo (ids à vista na ordem, contador, fixadas gravadas e o botão de cada uma, a seta da ordem, o aviso). Gerado por tools/site/bestiary-filters.mjs a partir do dist do site atual.',
    fonte,
    steps,
  }, null, 0) + '\n');
  console.log(`${steps.length} passos`);
}
