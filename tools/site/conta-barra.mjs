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
//   - o clique em "Sair" sem o pacote da conta apaga a sessão daqui e volta ao início; com o pacote que não
//     carrega, o link volta ao texto de antes e leva o motivo no `title`.
// O carregamento do pacote da conta de verdade e o "Sair" completo ficam para `tools/site/entrar.mjs`
// (precisa de navegador).
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const here = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(here, '../../crates/centelha-web/src/site/account.js'), 'utf8');
const keys = JSON.parse(readFileSync(join(here, '../../tests/parity/session.json'), 'utf8')).keys;

const problems = [];
const check = (cond, what) => { if (!cond) problems.push(what); };

/** Roda o script num documento de mentira. */
function run({ supabaseUrl = 'https://abcd.exemplo.invalid', conta = '/centelha/pkg/centelha_conta.js', stored = {}, link = true, requires = false, path = '/centelha/mesas/', search = '?aba=pers', denied = false } = {}) {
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
  if (conta) metas['centelha-conta-pkg'] = conta;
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
    document,
    location: { pathname: path, search, replace: (u) => calls.replace.push(u), assign: (u) => calls.assign.push(u) },
    URL,
    JSON,
    Object,
    Array,
    encodeURIComponent,
  };
  if (denied) Object.defineProperty(sandbox, 'localStorage', { get() { throw new Error('SecurityError'); } });
  else sandbox.localStorage = localStorage;
  vm.runInNewContext(source, sandbox);
  return { calls, label: labelNode.textContent, href: attrs.href, listeners, link: linkNode, attrs, labelNode };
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

// "Sair" sem o pacote da conta: apaga a sessão daqui e volta ao início
r = run({ conta: null, stored: { [KEY]: session() } });
let prevented = false;
r.listeners.click({ preventDefault: () => { prevented = true; } });
check(prevented, 'o clique em Sair não segue o href');
check(r.calls.removed[0] === KEY && r.calls.assign[0] === '/centelha/', `Sair sem o pacote: ${JSON.stringify(r.calls)}`);

// "Sair" com o pacote que não carrega (aqui o `import()` de mentira falha): o link volta e leva o motivo
r = run({ stored: { [KEY]: session() } });
r.listeners.click({ preventDefault() {} });
await new Promise((resolve) => setTimeout(resolve, 50));
check(r.labelNode.textContent === 'Sair · Ana', `Sair que falha devolve o texto: ${JSON.stringify(r.labelNode.textContent)}`);
check(r.calls.titles.length === 1 && /Não foi possível carregar a conta/.test(r.calls.titles[0]), `Sair que falha diz por quê: ${JSON.stringify(r.calls.titles)}`);
check(r.calls.assign.length === 0, 'Sair que falha não sai da página');

if (problems.length) {
  console.error(`barra da conta: ${problems.length} problema(s)`);
  for (const p of problems) console.error(`  ${p}`);
  process.exit(1);
}
console.log(`barra da conta: ok (${keys.length} chaves, ${Object.keys(texts).length + Object.keys(notSessions).length} textos de sessão, a guarda de rota e o Sair)`);
