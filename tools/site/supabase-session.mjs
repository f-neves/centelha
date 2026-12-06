// A prova no navegador do cliente do Supabase dentro do site (tarefa 047): o
// `localStorage` lido e gravado na chave certa (R26, a do `supabase-js`), a
// configuração que vem do `<head>`, e nenhum pedido ao Supabase.
//
//   node tools/site/supabase-session.mjs
//
// Compila o `centelha-web` com a feature `supabase` para `wasm32` (sem
// otimizar), gera a cola com o `wasm-bindgen`, monta duas páginas de teste numa
// pasta temporária (uma com os `<meta>` das variáveis, outra sem) e as abre num
// Chrome ou Edge sem janela. Nada do site pronto (`dist/`) é preciso. Projeto
// e chave são de brinquedo (`abcd.exemplo.invalid`, `anon-de-teste`).

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { launch, serve } from './cdp.mjs';

const root = resolve(new URL('../..', import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));
const targetDir = process.env.CARGO_TARGET_DIR ? resolve(process.env.CARGO_TARGET_DIR) : join(root, 'target');
const wasmBindgen = process.env.WASM_BINDGEN || 'wasm-bindgen';
const work = mkdtempSync(join(tmpdir(), 'centelha-supabase-'));

const URL_PROJETO = 'https://abcd.exemplo.invalid';
const ANON = 'anon-de-teste';
const KEY = 'sb-abcd-auth-token';
const USER_ID = '00000000-0000-4000-8000-000000000001';
// a sessão como o supabase-js a guarda
const SESSION = JSON.stringify({
  access_token: 'acesso-de-teste', token_type: 'bearer', expires_in: 3600, expires_at: 1900000000,
  refresh_token: 'renova-de-teste', user: { id: USER_ID, email: 'jogador@exemplo.invalid', user_metadata: { nome: 'Ç"\\' } },
});

let failures = 0;
function check(name, ok, detail = '') {
  console.log(`${ok ? 'ok  ' : 'ERRO'} ${name}${ok ? '' : ` ${detail}`}`);
  if (!ok) failures += 1;
}

let server;
let browser;
try {
  const build = spawnSync('cargo', ['build', '--lib', '-p', 'centelha-web', '--target', 'wasm32-unknown-unknown', '--features', 'supabase'],
    { cwd: root, stdio: 'inherit', env: process.env });
  if (build.status !== 0) throw new Error('a compilação para wasm32 falhou');
  const wasm = join(targetDir, 'wasm32-unknown-unknown', 'debug', 'centelha_web.wasm');
  if (!existsSync(wasm)) throw new Error(`não achei ${wasm}`);
  mkdirSync(join(work, 'pkg'));
  const bind = spawnSync(wasmBindgen, ['--target', 'web', '--out-dir', join(work, 'pkg'), '--out-name', 'sonda', wasm], { stdio: 'inherit' });
  if (bind.status !== 0) throw new Error('o wasm-bindgen falhou');

  const page = (metas) => `<!doctype html><html><head><meta charset="utf-8">${metas}</head><body>
<script type="module">
import init, * as w from './pkg/sonda.js';
await init();
window.w = w;
window.pronto = true;
</script></body></html>`;
  writeFileSync(join(work, 'com.html'), page(`<meta name="centelha-supabase-url" content="${URL_PROJETO}"><meta name="centelha-supabase-anon" content="${ANON}">`));
  writeFileSync(join(work, 'sem.html'), page(''));

  server = await serve(work, '/');
  browser = await launch();
  const tab = await browser.newPage();
  await tab.send('Page.enable');
  await tab.send('Runtime.enable');
  await tab.send('Network.enable');
  const requests = [];
  tab.on('Network.requestWillBeSent', (p) => { requests.push(p.request.url); });

  const open = async (name) => {
    await tab.goto(`${server.origin}/${name}`);
    await tab.waitFor('window.pronto === true');
  };
  const run = (expression) => tab.eval(expression);

  // 1) com as variáveis: a chave certa, o que o supabase-js guarda se lê, e o que se guarda é o texto de lá
  await open('com.html');
  await run('localStorage.clear()');
  check('a chave é a do supabase-js', (await run('w.supabase_storage_key()')) === KEY, await run('w.supabase_storage_key()'));
  check('sem sessão guardada, não há usuário', (await run('w.supabase_stored_user_id()')) === undefined);
  await run(`localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(SESSION)})`);
  check('lê a sessão que o supabase-js guardou', (await run('w.supabase_stored_user_id()')) === USER_ID, await run('w.supabase_stored_user_id()'));
  await run('localStorage.clear()');
  check('grava na chave certa', (await run(`w.supabase_store_session_for_test(${JSON.stringify(SESSION)})`)) === true);
  check('o texto guardado é o mesmo, byte a byte', (await run(`localStorage.getItem(${JSON.stringify(KEY)})`)) === SESSION);
  check('o que gravou, lê de volta', (await run('w.supabase_stored_user_id()')) === USER_ID);
  check('nenhuma outra chave nasce', (await run('Object.keys(localStorage).join()')) === KEY, await run('Object.keys(localStorage).join()'));
  for (const [nome, texto] of [['texto que não é JSON', '{quebrado'], ['JSON que não é sessão', '5'], ['sem refresh_token', JSON.stringify({ access_token: 'a', expires_at: 1900000000 })], ['vazio', '']]) {
    await run(`localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(texto)})`);
    check(`sessão inválida (${nome}) não dá usuário`, (await run('w.supabase_stored_user_id()')) === undefined);
  }

  // 2) sem as variáveis: sem cliente, nada lido e nada gravado
  await open('sem.html');
  await run('localStorage.clear()');
  await run(`localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(SESSION)})`);
  check('sem as variáveis, não há chave', (await run('w.supabase_storage_key()')) === undefined);
  check('sem as variáveis, não lê a sessão', (await run('w.supabase_stored_user_id()')) === undefined);
  await run('localStorage.removeItem(' + JSON.stringify(KEY) + ')');
  check('sem as variáveis, não grava', (await run(`w.supabase_store_session_for_test(${JSON.stringify(SESSION)})`)) === false);
  check('sem as variáveis, o armazenamento fica vazio', (await run('localStorage.length')) === 0);

  // 3) nenhum pedido ao Supabase em nenhuma das duas
  check('nenhum pedido ao Supabase', requests.filter((u) => u.includes('exemplo.invalid')).length === 0, requests.join(' '));
} catch (e) {
  console.error(e);
  failures += 1;
} finally {
  try { await browser?.close(); } catch { /* já fechou */ }
  try { await server?.close(); } catch { /* já fechou */ }
  rmSync(work, { recursive: true, force: true });
}
process.exit(failures ? 1 : 0);
