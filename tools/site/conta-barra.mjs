// A barra da conta (tarefa 081): o `account.js` que o gerador põe no fim de toda página, rodado num
// documento de mentira, sem navegador e sem rede.
//
//   node tools/site/conta-barra.mjs
//
// Confere o que o script lê do `localStorage` e o que ele faz com o link "Entrar" do menu:
//   - a chave da sessão é a do `supabase-js` (as chaves de `tests/parity/session.json`, que saem da
//     biblioteca de verdade);
//   - o que é e o que não é uma sessão (os três campos do `parse_stored` do cliente, objeto de verdade);
//   - o nome: `user_metadata.nome`, senão a parte do e-mail antes do `@`;
//   - sem o Supabase configurado, ou sem o link, o script não toca em nada;
//   - a guarda de rota: página com `<meta name="centelha-exige-login">` e sem sessão vai para `entrar/?proximo=<a página>`;
//   - o clique em "Sair" (tarefa 090) faz o que o `signOut` do `supabase-js` faz: os mesmos pedidos (renovar se
//     falta menos de 90 s, e `POST /auth/v1/logout?scope=global`, com os mesmos cabeçalhos), a mesma leitura das
//     respostas (401, 403, 404 e a sessão que o servidor já não tem valem como saída) e a mesma limpeza do
//     armazenamento. Os 35 casos `sair:*` de `tests/parity/session.json` saem da biblioteca de verdade, e aqui
//     o script os refaz com um `fetch` de mentira e confere os pedidos e o que sobra guardado.
// O "Sair" completo no navegador fica para a Prova 2 (`p2-conta.mjs`).
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const here = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(here, '../../crates/centelha-web/src/site/account.js'), 'utf8');
const sessionRef = JSON.parse(readFileSync(join(here, '../../tests/parity/session.json'), 'utf8'));
const keys = sessionRef.keys;

const problems = [];
const check = (cond, what) => { if (!cond) problems.push(what); };

/** Roda o script num documento de mentira. */
function run({ supabaseUrl = 'https://abcd.exemplo.invalid', anon = 'anon-de-teste', fetchFn = null, nowMs = 1800000000000, stored = {}, link = true, requires = false, path = '/centelha/mesas/', search = '?aba=pers', denied = false } = {}) {
  const calls = { replace: [], assign: [], removed: [], titles: [] };
  const labelNode = { textContent: 'Entrar' };
  const attrs = { 'data-base': '/centelha/', href: '/centelha/entrar/' };
  const listeners = {};
  const linkNode = {
    getAttribute: (n) => (n in attrs ? attrs[n] : null),
    setAttribute: (n, v) => { attrs[n] = v; if (n === 'title') calls.titles.push(v); },
    querySelector: (sel) => (sel === '.auth-label' ? labelNode : null),
    addEventListener: (type, fn) => { listeners[type] = fn; },
  };
  const metas = {};
  if (supabaseUrl) metas['centelha-supabase-url'] = supabaseUrl;
  if (anon) metas['centelha-supabase-anon'] = anon;
  if (requires) metas['centelha-exige-login'] = '1';
  const document = {
    querySelector: (sel) => {
      const m = /^meta\[name="(.+)"\]$/.exec(sel);
      if (m) return m[1] in metas ? { getAttribute: () => metas[m[1]] } : null;
      return null;
    },
    getElementById: (id) => (id === 'auth-link' && link ? linkNode : null),
  };
  const localStorage = denied ? null : {
    getItem: (k) => (k in stored ? stored[k] : null),
    removeItem: (k) => { calls.removed.push(k); delete stored[k]; },
  };
  const sandbox = {
    window: {},
    sessionStorage: null,
    document,
    location: { pathname: path, search, replace: (u) => calls.replace.push(u), assign: (u) => calls.assign.push(u) },
    URL,
    JSON,
    Number,
    Promise,
    Date: { now: () => nowMs },
    fetch: fetchFn,
    Object,
    Array,
    encodeURIComponent,
  };
  if (denied) Object.defineProperty(sandbox, 'localStorage', { get() { throw new Error('SecurityError'); } });
  else sandbox.localStorage = localStorage;
  vm.runInNewContext(source, sandbox);
  return { calls, label: labelNode.textContent, href: attrs.href, listeners, link: linkNode, attrs, labelNode, stored, setFetch: (f) => { sandbox.fetch = f; } };
}

const session = (extra = {}, user = { email: 'ana@exemplo.com', user_metadata: { nome: 'Ana' } }) =>
  JSON.stringify({ access_token: 'a', refresh_token: 'r', expires_at: 1, user, ...extra });
const KEY = 'sb-abcd-auth-token';

// a chave: a do `supabase-js`
for (const { url, key } of keys) {
  const r = run({ supabaseUrl: url, stored: { [key]: session() } });
  check(r.label === 'Sair · Ana', `chave de ${url}: esperava ${key}, o rótulo ficou ${JSON.stringify(r.label)}`);
}

// sem sessão: nada muda
let r = run({});
check(r.label === 'Entrar' && r.href === '/centelha/entrar/', 'sem sessão o link fica como está');
check(!('data-sessao' in r.attrs), 'sem sessão o link não leva a marca data-sessao');
check(Object.keys(r.listeners).length === 0, 'sem sessão nenhum clique é ligado');
check(r.calls.replace.length === 0, 'sem sessão e sem exigência não vai a lugar nenhum');

// o que é uma sessão
const texts = {
  'sessão inteira': [session(), 'Sair · Ana'],
  'sem o nome, o e-mail antes do @': [session({}, { email: 'bia@exemplo.com' }), 'Sair · bia'],
  'nome em branco, o e-mail': [session({}, { email: 'caio@exemplo.com', user_metadata: { nome: '   ' } }), 'Sair · caio'],
  'nome com bordas': [session({}, { email: 'x@y.com', user_metadata: { nome: '  Ana Lú  ' } }), 'Sair · Ana Lú'],
  'sem usuário': [session({ user: null }), 'Sair'],
  'usuário sem nada': [session({}, {}), 'Sair'],
  'nome que não é texto': [session({}, { user_metadata: { nome: 7 } }), 'Sair'],
  'campos extras': [session({ provider_token: 'p', expires_in: 3600 }), 'Sair · Ana'],
  'campos nulos contam como presentes': [JSON.stringify({ access_token: null, refresh_token: null, expires_at: null }), 'Sair'],
};
for (const [name, [text, want]] of Object.entries(texts)) {
  const r2 = run({ stored: { [KEY]: text } });
  check(r2.label === want, `${name}: esperava ${JSON.stringify(want)}, saiu ${JSON.stringify(r2.label)}`);
  check(r2.href === '#', `${name}: com sessão o link não leva a lugar nenhum (href #)`);
  check('data-sessao' in r2.attrs, `${name}: com sessão o link leva a marca data-sessao`);
}
const notSessions = {
  'vazio': '',
  'não é JSON': 'isto não é uma sessão',
  'objeto vazio': '{}',
  'null': 'null',
  'lista': '[]',
  'texto': '"texto"',
  'número': '7',
  'sem expires_at': JSON.stringify({ access_token: 'a', refresh_token: 'r' }),
  'sem refresh_token': JSON.stringify({ access_token: 'a', expires_at: 1 }),
  'sem access_token': JSON.stringify({ refresh_token: 'r', expires_at: 1 }),
  'só a herança do objeto': JSON.stringify({ constructor: 1 }),
};
for (const [name, text] of Object.entries(notSessions)) {
  const r2 = run({ stored: { [KEY]: text } });
  check(r2.label === 'Entrar' && r2.href === '/centelha/entrar/', `${name}: não é sessão e o link ficou ${JSON.stringify(r2.label)} ${r2.href}`);
}
// a sessão de outro projeto não vale
r = run({ stored: { 'sb-outro-auth-token': session() } });
check(r.label === 'Entrar', 'a sessão de outro projeto não vale');
// armazenamento negado
r = run({ denied: true });
check(r.label === 'Entrar', 'sem armazenamento, o link fica como está');

// sem configuração, ou sem o link: o script não toca em nada
r = run({ supabaseUrl: null, stored: { [KEY]: session() }, requires: true });
check(r.label === 'Entrar' && r.calls.replace.length === 0, 'sem o Supabase configurado nada acontece (nem a guarda)');
r = run({ link: false, stored: { [KEY]: session() }, requires: true });
check(r.calls.replace.length === 0, 'sem o link na página nada acontece');
r = run({ supabaseUrl: 'isto não é endereço', stored: { [KEY]: session() } });
check(r.label === 'Entrar', 'endereço que não se lê: o link fica como está');

// a guarda de rota
r = run({ requires: true });
check(
  JSON.stringify(r.calls.replace) === JSON.stringify(['/centelha/entrar/?proximo=%2Fcentelha%2Fmesas%2F%3Faba%3Dpers']),
  `a guarda manda para entrar/ com a página: ${JSON.stringify(r.calls.replace)}`,
);
r = run({ requires: true, path: '/centelha/ficha/', search: '?id=a b&x=ç' });
check(
  r.calls.replace[0] === '/centelha/entrar/?proximo=%2Fcentelha%2Fficha%2F%3Fid%3Da%20b%26x%3D%C3%A7',
  `a guarda codifica como o encodeURIComponent: ${r.calls.replace[0]}`,
);
r = run({ requires: true, stored: { [KEY]: session() } });
check(r.calls.replace.length === 0, 'com sessão a guarda deixa ficar');

// ---- "Sair" ----------------------------------------------------------------------------------------------------
/** Um `fetch` de mentira: as respostas na ordem, e os pedidos guardados como a referência os guarda. */
function fakeFetch(responses) {
  const queue = [...responses];
  const requests = [];
  const fn = (url, init = {}) => {
    requests.push({ method: init.method ?? 'GET', url, headers: Object.entries(init.headers ?? {}), body: init.body ?? null });
    const r = queue.shift() ?? { status: 599, text: '' };
    if (r.network) return Promise.reject(new TypeError('Failed to fetch'));
    const text = r.json !== undefined ? JSON.stringify(r.json) : (r.text ?? '');
    const headers = Object.fromEntries(Object.entries(r.headers ?? {}).map(([k, v]) => [k.toLowerCase(), v]));
    return Promise.resolve({
      ok: r.status >= 200 && r.status < 300,
      status: r.status,
      headers: { get: (k) => headers[k.toLowerCase()] ?? null },
      text: () => Promise.resolve(text),
    });
  };
  return { fn, requests };
}
const settle = () => new Promise((resolve) => setTimeout(resolve, 20));

// a referência da biblioteca de verdade (tests/parity/session.json): os mesmos pedidos e o que sobra guardado
const signOuts = sessionRef.cases.filter((c) => c.name.startsWith('sair:'));
check(signOuts.length >= 30, `só ${signOuts.length} casos de sair na referência`);
for (const c of signOuts) {
  const stored = { ...(c.extraStorage ?? {}) };
  if (c.stored) stored[KEY] = c.stored;
  const r3 = run({ stored, nowMs: sessionRef.nowSeconds * 1000, fetchFn: null });
  for (const [i, step] of c.steps.entries()) {
    if (step.op !== 'signOut') continue;
    const net = fakeFetch(step.responses);
    // o `fetch` entra no mundo do script por uma nova rodada: o clique usa o do sandbox
    r3.setFetch(net.fn);
    if (!r3.listeners.click) {
      // sem sessão (ou inválida): a barra não liga o clique; o Sair do `auth-js` só limpa
      check(step.out.requests.length === 0, `${c.name} passo ${i}: sem sessão não há pedido, e a referência tem ${step.out.requests.length}`);
      continue;
    }
    r3.listeners.click({ preventDefault() {} });
    await settle();
    const want = JSON.stringify(step.out.requests.map((q) => ({ method: q.method, url: q.url, headers: q.headers, body: q.body })));
    const got = JSON.stringify(net.requests.map((q) => ({ method: q.method, url: q.url, headers: q.headers, body: q.body })));
    check(got === want, `${c.name} passo ${i}: pedidos\n  script ${got}\n  sup.js ${want}`);
    const left = JSON.stringify(Object.fromEntries(Object.entries(r3.stored).sort()));
    const wantLeft = JSON.stringify(Object.fromEntries(Object.entries(step.out.storage).sort()));
    check(left === wantLeft, `${c.name} passo ${i}: o que sobra guardado\n  script ${left}\n  sup.js ${wantLeft}`);
  }
}

// a renovação cai por causa da rede e o token de acesso já venceu: a sessão fica, e o link diz o motivo
{
  const net = fakeFetch([{ network: true }]);
  const r4 = run({ stored: { [KEY]: session() }, fetchFn: net.fn });
  r4.listeners.click({ preventDefault() {} });
  await settle();
  check(r4.labelNode.textContent === 'Sair · Ana', `Sair sem rede para renovar devolve o texto: ${JSON.stringify(r4.labelNode.textContent)}`);
  check(r4.calls.titles.length === 1 && /sessão continua neste aparelho/.test(r4.calls.titles[0]), `Sair sem rede diz por quê: ${JSON.stringify(r4.calls.titles)}`);
  check(r4.calls.assign.length === 0 && r4.calls.removed.length === 0, 'Sair sem rede para renovar não sai da página nem apaga a sessão');
}
// a renovação falha com o servidor fora (500) e o token já venceu: a sessão fica (o erro é de quem tenta de novo)
{
  const net = fakeFetch([{ status: 500, text: 'erro' }]);
  const r6 = run({ stored: { [KEY]: session() }, fetchFn: net.fn });
  r6.listeners.click({ preventDefault() {} });
  await settle();
  check(r6.calls.titles.length === 1 && r6.calls.assign.length === 0 && r6.calls.removed.length === 0, `renovação com 500 e token vencido deixa a sessão: ${JSON.stringify(r6.calls)}`);
}
// a renovação falha mas o token de acesso ainda vale (falta pouco, não venceu): sai com o token que tem
{
  const near = JSON.stringify({ access_token: 'a-velho', refresh_token: 'r', expires_at: 1800000030, user: { email: 'ana@exemplo.com' } });
  const net = fakeFetch([{ status: 500, text: 'erro' }, { status: 204 }]);
  const r7 = run({ stored: { [KEY]: near }, fetchFn: net.fn, nowMs: 1800000000000 });
  r7.listeners.click({ preventDefault() {} });
  await settle();
  const auth = net.requests[1]?.headers.find(([k]) => k === 'Authorization')?.[1];
  check(net.requests.length === 2 && auth === 'Bearer a-velho' && r7.calls.assign[0] === '/centelha/', `renovação que falha com token ainda válido sai com o token velho: ${JSON.stringify(net.requests.map((q) => q.url))} ${auth}`);
}
// sair com sucesso volta ao início
{
  const net = fakeFetch([{ status: 204 }]);
  const far = JSON.stringify({ access_token: 'a', refresh_token: 'r', expires_at: 1800003000, user: { email: 'ana@exemplo.com' } });
  const r5 = run({ stored: { [KEY]: far }, fetchFn: net.fn });
  let prevented = false;
  r5.listeners.click({ preventDefault: () => { prevented = true; } });
  check(prevented, 'o clique em Sair não segue o href');
  check(r5.labelNode.textContent === 'Saindo…', 'enquanto sai, o link diz Saindo…');
  await settle();
  check(r5.calls.assign[0] === '/centelha/' && r5.calls.removed.includes(KEY), `Sair volta ao início e apaga a sessão: ${JSON.stringify(r5.calls)}`);
}

if (problems.length) {
  console.error(`barra da conta: ${problems.length} problema(s)`);
  for (const p of problems) console.error(`  ${p}`);
  process.exit(1);
}
console.log(`barra da conta: ok (${keys.length} chaves, ${Object.keys(texts).length + Object.keys(notSessions).length} textos de sessão, a guarda de rota e o Sair, com ${signOuts.length} casos da biblioteca)`);
