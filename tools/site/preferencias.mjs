// As preferências de leitura no `account.js` (tarefa 105), sem navegador e sem rede.
//
//   node tools/site/preferencias.mjs
//
// 1. `window.centelhaAplicarConfig` contra o `aplicarConfig` do site atual: os casos `apply` de
//    `tests/parity/preferences.json` (de `tools/parity/preferences.mjs`, o `config-site.ts` rodando de verdade num
//    documento de mentira igual a este). Cada caso parte do documento com tudo aceso, para ver o que se apaga.
// 2. A sincronização com a conta (`sincronizarDaConta`): o pedido, o cache gravado, a aplicação, uma vez por aba, e
//    os casos em que não pede nada (sem sessão, token vencido, sem o Supabase) ou não muda nada (erro, sem linha,
//    `config` nulo ou que não é objeto).
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const here = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(here, '../../crates/centelha-web/src/site/account.js'), 'utf8');
const ref = JSON.parse(readFileSync(join(here, '../../tests/parity/preferences.json'), 'utf8'));

const problems = [];
const check = (cond, what) => { if (!cond) problems.push(what); };
const eq = (a, b) => JSON.stringify(a) === JSON.stringify(b);

function fakeDom() {
  const props = new Map();
  const dataset = {};
  const head = [];
  const storage = new Map();
  const tab = new Map();
  const documentElement = {
    dataset,
    style: { setProperty: (n, v) => props.set(n, String(v)), removeProperty: (n) => props.delete(n) },
  };
  const metas = {};
  const document = {
    documentElement,
    head: { appendChild: (el) => head.push(el) },
    createElement: () => {
      const el = { id: '', textContent: '', remove() { head.splice(head.indexOf(el), 1); } };
      return el;
    },
    getElementById: (id) => head.find((el) => el.id === id) || (id === 'auth-link' ? link : null),
    querySelector: (sel) => {
      const m = /^meta\[name="(.+)"\]$/.exec(sel);
      return m && m[1] in metas ? { getAttribute: () => metas[m[1]] } : null;
    },
  };
  const attrs = { 'data-base': '/centelha/', href: '/centelha/entrar/' };
  const link = {
    getAttribute: (n) => (n in attrs ? attrs[n] : null),
    setAttribute: (n, v) => { attrs[n] = v; },
    querySelector: () => ({ textContent: 'Entrar' }),
    addEventListener: () => {},
  };
  const mkStore = (m) => ({
    getItem: (k) => (m.has(k) ? m.get(k) : null),
    setItem: (k, v) => m.set(k, String(v)),
    removeItem: (k) => m.delete(k),
  });
  const snapshot = () => ({
    props: Object.fromEntries([...props.entries()].sort(([a], [b]) => (a < b ? -1 : 1))),
    dataset: Object.fromEntries(Object.entries(dataset).sort(([a], [b]) => (a < b ? -1 : 1))),
    styles: head.map((el) => ({ id: el.id, text: el.textContent })),
    tema: storage.has('tema') ? storage.get('tema') : null,
  });
  return { document, metas, storage, tab, localStorage: mkStore(storage), sessionStorage: mkStore(tab), snapshot, dataset };
}

function load(dom, { fetchFn = null, nowMs = 1800000000000 } = {}) {
  const window = {};
  const sandbox = {
    window, document: dom.document, localStorage: dom.localStorage, sessionStorage: dom.sessionStorage,
    location: { pathname: '/centelha/', search: '', replace() {}, assign() {} },
    URL, JSON, Number, Promise, Object, Array, Math, String, encodeURIComponent,
    Date: { now: () => nowMs }, fetch: fetchFn,
  };
  vm.runInNewContext(source, sandbox);
  return window;
}

// ---- 1. aplicar ---------------------------------------------------------------------------------------------
{
  const dom = fakeDom();
  const win = load(dom);
  const apply = win.centelhaAplicarConfig;
  check(typeof apply === 'function', 'o account.js não expõe window.centelhaAplicarConfig sem o Supabase');
  const before = { largTexto: 70, largTabela: 60, largFicha: 0, fonteCorpo: 17, entrelinha: 1.8, margem: 6, decoForca: 0.5,
    colunas: 2, justificar: false, alinha: 'centro', barra: 'teal', fundo: 'ficha', cores: { legivel: { bg: '#000000' } } };
  for (const c of ref.apply) {
    dom.storage.clear();
    for (const k of Object.keys(dom.dataset)) delete dom.dataset[k];
    apply({});
    apply(before);
    apply(c.cfg);
    const got = dom.snapshot();
    check(eq(got, c.out), `aplicar ${JSON.stringify(c.cfg)}:\n  veio   ${JSON.stringify(got)}\n  queria ${JSON.stringify(c.out)}`);
  }
}

// ---- 2. a conta -----------------------------------------------------------------------------------------------
const URL_ = 'https://abcd.exemplo.invalid';
const KEY = 'sb-abcd-auth-token';
const session = (extra = {}) => JSON.stringify({
  access_token: 'tok', refresh_token: 'r', expires_at: 1800000000 + 3600,
  user: { id: 'u-1', email: 'ana@exemplo.com', user_metadata: { nome: 'Ana' } }, ...extra,
});
async function sync({ stored = session(), body = '[{"config":{"largTexto":60,"tema":"classico","x":null}}]', status = 200, metas = true, tabMark = null, reject = false, prefsPage = false, cache = '{"largTexto":40}', barTheme = false } = {}) {
  const dom = fakeDom();
  if (prefsPage) dom.document.head.appendChild({ id: 'cfg-conta' });
  if (metas) { dom.metas['centelha-supabase-url'] = URL_; dom.metas['centelha-supabase-anon'] = 'anon'; }
  if (stored) dom.storage.set(KEY, stored);
  if (tabMark) dom.tab.set('rs:config-conta', tabMark);
  dom.storage.set('centelha:config', cache);
  if (barTheme) dom.storage.set('rs:config-tema', '1');
  const calls = [];
  const fetchFn = (url, init) => {
    calls.push({ url, init });
    if (reject) return Promise.reject(new Error('rede'));
    return Promise.resolve({ ok: status >= 200 && status < 300, status, json: () => Promise.resolve(JSON.parse(body)) });
  };
  load(dom, { fetchFn });
  for (let i = 0; i < 10; i++) await Promise.resolve();
  return { dom, calls, cache: dom.storage.get('centelha:config'), snap: dom.snapshot() };
}

{
  const r = await sync();
  check(r.calls.length === 1, `com sessão: ${r.calls.length} pedidos`);
  const c = r.calls[0] || { init: { headers: {} } };
  check(c.url === URL_ + '/rest/v1/profiles?select=config&id=eq.u-1', 'o endereço do pedido: ' + c.url);
  check(eq(c.init.headers, { apikey: 'anon', Authorization: 'Bearer tok', Accept: 'application/json' }), 'os cabeçalhos: ' + JSON.stringify(c.init.headers));
  check(r.cache === '{"largTexto":60,"tema":"classico"}', 'o cache gravado: ' + r.cache);
  check(r.snap.props['--cfg-larg-texto'] === '60rem' && r.dom.dataset.theme === 'classico' && r.snap.tema === 'classico', 'a config aplicada: ' + JSON.stringify(r.snap));
  check(r.dom.tab.get('rs:config-conta') === 'u-1', 'a marca da aba');
}
{
  const r = await sync({ tabMark: 'u-1' });
  check(r.calls.length === 0, 'já sincronizada nesta aba: pediu de novo');
  const o = await sync({ tabMark: 'outra-conta' });
  check(o.calls.length === 1, 'outra conta na mesma aba: não pediu');
}
for (const [what, opts] of [
  ['sem sessão', { stored: null }],
  ['sem o Supabase', { metas: false }],
  ['token vencido', { stored: session({ expires_at: 1800000000 - 1 }) }],
  ['token a 5 s de vencer', { stored: session({ expires_at: 1800000005 }) }],
  ['sessão sem id', { stored: session({ user: { email: 'a@b' } }) }],
  // configuracoes/ lê a conta pela própria tela (tarefa 121)
  ['em configuracoes/', { prefsPage: true }],
]) {
  const r = await sync(opts);
  check(r.calls.length === 0, `${what}: fez ${r.calls.length} pedido(s)`);
  check(r.cache === '{"largTexto":40}', `${what}: mexeu no cache`);
}
for (const [what, opts] of [
  ['erro 500', { status: 500 }],
  ['sem a linha', { body: '[]' }],
  ['config nulo', { body: '[{"config":null}]' }],
  ['config texto', { body: '[{"config":"texto"}]' }],
  ['config lista', { body: '[{"config":[1,2]}]' }],
  ['rede', { reject: true }],
]) {
  const r = await sync(opts);
  check(r.calls.length === 1, `${what}: ${r.calls.length} pedidos`);
  check(r.cache === '{"largTexto":40}', `${what}: o cache mudou para ${r.cache}`);
  check(!('--cfg-larg-texto' in r.snap.props), `${what}: aplicou alguma coisa`);
}
{
  // o tema trocado pelos botões da barra e ainda não subido fica o deste aparelho (tarefa 123)
  const r = await sync({ cache: '{"largTexto":40,"tema":"legivel"}', barTheme: true });
  check(r.cache === '{"largTexto":60,"tema":"legivel"}', 'com o tema da barra: o cache gravado ' + r.cache);
  check(r.dom.dataset.theme === 'legivel' && r.snap.tema === 'legivel', 'com o tema da barra: o tema aplicado ' + JSON.stringify(r.snap));
  const n = await sync({ cache: '{"largTexto":40,"tema":"legivel"}' });
  check(n.cache === '{"largTexto":60,"tema":"classico"}', 'sem a marca da barra, vale o tema da conta: ' + n.cache);
}
{
  const r = await sync({ body: '[{"config":{"x":null}}]' });
  check(r.cache === undefined, 'config só com nulos: a chave fica (devia sair)');
}

if (problems.length) {
  console.error(problems.map((p) => 'FALHA ' + p).join('\n'));
  process.exit(1);
}
console.log(`preferências no account.js: ${ref.apply.length} aplicações iguais às do site atual, sincronização ok`);
