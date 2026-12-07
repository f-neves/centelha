// SONDA da tarefa 077 (parte B): o segundo pacote WebAssembly baixado no clique. Descartável: não vai ao main.
//
// Mede, sobre o `dist/` montado por `cargo xtask site`:
//   1. o tamanho (bruto e gzip -9) de cada pacote da prova;
//   2. num Chrome sem janela, com a CPU 4x mais lenta, o tempo do primeiro clique do botão "Adicionar à Mesa" nos três
//      cenários: (A) o pacote da conta separado, baixado no clique; (B) a conta dentro do pacote do bestiário (o custo
//      vai para quem abre a página, e o clique só chama); (C) um pacote vazio baixado no clique (o custo de existir).
//
// O servidor responde com gzip (como o GitHub Pages) e fala como um PostgREST mínimo, para a conta correr o caminho
// real do `centelha-supabase` (a sessão do `localStorage`, as mesas do Mestre, as criaturas que a mesa já tem).

import { createServer } from 'node:http';
import { gzipSync } from 'node:zlib';
import { mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { extname, join, normalize, resolve, sep } from 'node:path';
import { detectBase, launch } from './cdp.mjs';

const dist = resolve(process.argv[2] ?? 'dist');
const base = detectBase(dist);
const REPS = Number(process.env.SONDA_REPS ?? 5);
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.wasm': 'application/wasm', '.css': 'text/css', '.json': 'application/json' };

// ---- 1. os tamanhos
const PACKAGES = ['centelha_web', 'centelha_bestiario', 'centelha_bestiario_conta', 'centelha_conta', 'centelha_conta_vazio'];
const sizes = {};
for (const n of PACKAGES) {
  for (const [kind, file] of [['wasm', `${n}_bg.wasm`], ['cola', `${n}.js`]]) {
    const bytes = readFileSync(join(dist, 'pkg', file));
    sizes[`${n}:${kind}`] = { raw: bytes.length, gzip: gzipSync(bytes, { level: 9 }).length };
  }
}
const fmt = (n) => n.toLocaleString('pt-BR');
console.log('\n## Tamanhos (bytes)\n\n| arquivo | bruto | gzip -9 |\n|---|---:|---:|');
for (const [k, v] of Object.entries(sizes)) console.log(`| ${k} | ${fmt(v.raw)} | ${fmt(v.gzip)} |`);
const g = (n) => sizes[`${n}:wasm`].gzip + sizes[`${n}:cola`].gzip;
console.log(`\nconta sozinha (wasm+cola): ${fmt(g('centelha_conta'))} B gzip; vazio: ${fmt(g('centelha_conta_vazio'))} B; ` +
  `bestiário: ${fmt(g('centelha_bestiario'))} B; bestiário+conta: ${fmt(g('centelha_bestiario_conta'))} B ` +
  `(a conta dentro do bestiário soma ${fmt(g('centelha_bestiario_conta') - g('centelha_bestiario'))} B)`);

// ---- 2. o servidor (o site com gzip e um PostgREST mínimo)
const gz = new Map();
const USER = '00000000-0000-4000-8000-000000000001';
const server = createServer((req, res) => {
  const url = new URL(req.url, 'http://x');
  if (url.pathname.startsWith('/rest/v1/')) {
    const table = url.pathname.slice('/rest/v1/'.length);
    const rows = table === 'mesa_membros'
      ? [{ papel: 'mestre', mesa: { id: 'm1', nome: 'Mesa do Norte' } }, { papel: 'mestre', mesa: { id: 'm2', nome: 'Campanha do Sul' } }]
      : table === 'mesa_criaturas' ? [{ mesa_id: 'm1' }] : [];
    res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'no-store' }).end(JSON.stringify(rows));
    return;
  }
  let path = decodeURIComponent(url.pathname);
  if (!path.startsWith(base)) { res.writeHead(404).end(); return; }
  path = path.slice(base.length);
  if (path === '' || path.endsWith('/')) path += 'index.html';
  const file = normalize(join(dist, path));
  if (!file.startsWith(normalize(dist) + sep)) { res.writeHead(403).end(); return; }
  try {
    if (!statSync(file).isFile()) throw new Error('não é arquivo');
    if (!gz.has(file)) gz.set(file, gzipSync(readFileSync(file), { level: 9 }));
    res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream', 'content-encoding': 'gzip', 'cache-control': 'no-store' }).end(gz.get(file));
  } catch { res.writeHead(404).end(); }
});
await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
const origin = `http://127.0.0.1:${server.address().port}`;

// ---- a página de teste: a do bestiário em miniatura (carrega o pacote da página e tem o botão)
const page = (first, second) => `<!doctype html><meta charset="utf-8"><title>sonda</title>
<meta name="centelha-supabase-url" content="${origin}"><meta name="centelha-supabase-anon" content="anon-de-teste">
<button id="go">Adicionar à Mesa</button>
<script type="module">
const base = '${base}pkg/';
localStorage.setItem('sb-127-auth-token', JSON.stringify({ access_token: 'a', token_type: 'bearer', expires_in: 3600, expires_at: 1900000000, refresh_token: 'r', user: { id: '${USER}' } }));
let t = performance.now();
const first = await import(base + '${first}.js');
const w1 = await first.default({ module_or_path: base + '${first}_bg.wasm' });
window.__abertura = performance.now() - t;
window.__memoria1 = w1.memory.buffer.byteLength;
let segundo;
${second ? `async function carregar() {
  if (!segundo) {
    const m = await import(base + '${second}.js');
    const w = await m.default({ module_or_path: base + '${second}_bg.wasm' });
    segundo = { m, w };
  }
  return segundo;
}` : 'segundo = { m: first, w: w1 };\nasync function carregar() { return segundo; }'}
document.getElementById('go').addEventListener('click', async () => {
  const t0 = performance.now();
  const { m, w } = await carregar();
  const t1 = performance.now();
  const ping = m.conta_ping ? m.conta_ping() : null;
  const t2 = performance.now();
  let mesas = null;
  if (m.conta_mesas) mesas = await m.conta_mesas('aasimar');
  const t3 = performance.now();
  window.__clique = { carregar: t1 - t0, ping: t2 - t1, chamada: t3 - t2, total: t3 - t0, memoria2: w.memory.buffer.byteLength, mesas };
});
window.__pronto = true;
</script>`;
mkdirSync(join(dist, 'sonda'), { recursive: true });
const SCENARIOS = [
  { id: 'A', nome: 'conta separada, baixada no clique', first: 'centelha_bestiario', second: 'centelha_conta' },
  { id: 'B', nome: 'conta dentro do pacote do bestiário', first: 'centelha_bestiario_conta', second: null },
  { id: 'C', nome: 'pacote vazio baixado no clique (o custo de existir)', first: 'centelha_bestiario', second: 'centelha_conta_vazio' },
  { id: 'X', nome: 'só o pacote do bestiário (sem clique)', first: 'centelha_bestiario', second: null },
];
for (const s of SCENARIOS) writeFileSync(join(dist, 'sonda', `${s.id}.html`), page(s.first, s.second));

// ---- 3. o navegador
const median = (a) => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)];
const browser = await launch();
const out = [];
for (const [rede, cond] of [['rede do CI (sem limite)', null], ['4G lenta (1,6 Mb/s, 150 ms)', { offline: false, latency: 150, downloadThroughput: 200000, uploadThroughput: 93750 }]]) {
  for (const cpu of [1, 4]) {
    for (const s of SCENARIOS) {
      const runs = [];
      for (let i = 0; i < REPS; i++) {
        const { browserContextId } = await browser.send('Target.createBrowserContext');
        const p = await browser.newPage({ browserContextId });
        await p.send('Network.enable');
        await p.send('Network.setCacheDisabled', { cacheDisabled: true });
        if (cond) await p.send('Network.emulateNetworkConditions', cond);
        await p.send('Emulation.setCPUThrottlingRate', { rate: cpu });
        await p.goto(`${origin}${base}sonda/${s.id}.html`);
        await p.waitFor('window.__pronto === true', 120000);
        const abertura = await p.eval('window.__abertura');
        const mem1 = await p.eval('window.__memoria1');
        let clique = null, baixados = null;
        if (s.id !== 'X') {
          await p.eval(`(() => { performance.clearResourceTimings(); document.getElementById('go').click(); })()`);
          await p.waitFor('window.__clique !== undefined', 120000);
          clique = await p.eval('window.__clique');
          baixados = await p.eval(`performance.getEntriesByType('resource').filter((e) => e.name.includes('/pkg/')).reduce((n, e) => n + e.encodedBodySize, 0)`);
        }
        runs.push({ abertura, mem1, clique, baixados });
        await p.close();
        await browser.send('Target.disposeBrowserContext', { browserContextId });
      }
      out.push({ rede, cpu, id: s.id, nome: s.nome, runs });
    }
  }
}
await browser.close();
server.close();

console.log('\n## Tempos (mediana de ' + REPS + ' rodadas, ms; CPU = fator de lentidão do CDP)\n');
console.log('| rede | CPU | cenário | abertura da página | clique: baixar e iniciar | clique: chamar a conta | clique: total | bytes baixados no clique (gzip) | memória 1 | memória 2 |\n|---|---:|---|---:|---:|---:|---:|---:|---:|---:|');
const r0 = (n) => (n == null ? '-' : Math.round(n).toLocaleString('pt-BR'));
for (const o of out) {
  const m = (f) => median(o.runs.map(f));
  const has = o.id !== 'X';
  console.log(`| ${o.rede} | ${o.cpu}x | ${o.id}: ${o.nome} | ${r0(m((r) => r.abertura))} | ${has ? r0(m((r) => r.clique.carregar)) : '-'} | ${has ? r0(m((r) => r.clique.chamada)) : '-'} | ${has ? r0(m((r) => r.clique.total)) : '-'} | ${has ? fmt(m((r) => r.baixados)) : '-'} | ${fmt(m((r) => r.mem1))} | ${has && o.runs[0].clique.memoria2 ? fmt(o.runs[0].clique.memoria2) : '-'} |`);
}
const ex = out.find((o) => o.id === 'A')?.runs[0]?.clique?.mesas;
console.log('\nresposta da conta (cenário A, 1ª rodada): ' + ex);
writeFileSync(join(process.cwd(), 'sonda-clique.json'), JSON.stringify({ sizes, out }, null, 1));
