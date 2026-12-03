// auth-password.mjs · entrar com senha, cadastrar, pedir a redefinição e trocar
// a senha na referência de paridade: o que o `auth-js` do site atual faz.
//
// Usado por gen-references.mjs. O `@supabase/auth-js` da fonte roda de verdade
// (a build CommonJS, num `window` e num armazenamento de mentira, com o `fetch`
// trocado por respostas roteirizadas e o relógio parado), como em session.mjs.
// Cada cenário parte de um texto guardado (ou vazio) e roda passos:
//
//   signIn          `signInWithPassword({ email, password })`
//   signUp          `signUp({ email, password, options: { data, emailRedirectTo } })`
//   recover         `resetPasswordForEmail(email, { redirectTo })`
//   updatePassword  `updateUser({ password })`
//   getSession      o que o `getSession()` devolve depois (a sessão que a entrada gravou)
//   signOut         o `signOut()` (escopo global)
//
// De cada passo: o resultado (`user`, `session`, `weakPassword`, ou o `error`
// com `name`, `message`, `status`, `code` e `reasons`), `requests` (método, URL,
// cabeçalhos na ordem e corpo) e `storage` (cada chave e o texto guardado).
//
// Mensagem que vem do `SyntaxError` do V8 (o corpo que não é JSON) não é
// reproduzível em outro motor: o cenário leva `opaqueMessage: true` e a conferência
// do Rust compara tudo menos o texto da mensagem.
//
// O `X-Client-Info` não entra (ver session.mjs). `traduzErro` e o destino do
// `?proximo=` moram em auth.ts e entrar.astro, que não rodam daqui: o gerador
// pega o texto delas na fonte (o `traduzErro` pelo esbuild, o destino pela linha
// do arquivo) e CONFERE que o trecho está lá; se mudarem, ele para.

import fs from 'node:fs';
import {
  SESSION_NOW_S, SESSION_URL, SESSION_ANON, SESSION_KEY,
  user, tokenBody, stored, ok, fail, html, network,
} from './session.mjs';

const NOW = SESSION_NOW_S * 1000;
// a mensagem do `SyntaxError` do V8 ao ler um corpo que não é JSON (ou é vazio)
const JSON_SYNTAX = /Unexpected (token|end)|is not valid JSON|JSON input/;

const USER_ID = '00000000-0000-4000-8000-000000000001';
const err = (e) => (e ? {
  name: e.name, message: e.message, status: e.status ?? null, code: e.code ?? null, reasons: e.reasons ?? null,
} : null);
const clone = (v) => (v === undefined ? null : JSON.parse(JSON.stringify(v)));

async function runScenario(authJs, sc) {
  const realNow = Date.now;
  const hadWindow = 'window' in globalThis;
  const hadDocument = 'document' in globalThis;
  const realBC = globalThis.BroadcastChannel;
  const realSetTimeout = globalThis.setTimeout;
  globalThis.setTimeout = (fn, ms, ...a) => realSetTimeout(fn, 0, ...a);
  const realWarn = console.warn;
  const realError = console.error;
  const swallow = () => {};
  console.warn = swallow;
  console.error = swallow;
  process.on('unhandledRejection', swallow);
  let now = sc.now ?? NOW;
  Date.now = () => now;
  globalThis.BroadcastChannel = undefined;
  const location = { href: 'https://site.exemplo.invalid/entrar/' };
  Object.defineProperty(location, 'hash', { get() { return ''; }, set() {} });
  const win = { location, history: { replaceState() {} }, addEventListener() {}, removeEventListener() {} };
  try {
    globalThis.window = win;
    globalThis.document = { visibilityState: 'visible' };
    const store = new Map();
    if (sc.stored !== undefined && sc.stored !== null) store.set(SESSION_KEY, sc.stored);
    for (const [k, v] of Object.entries(sc.extraStorage ?? {})) store.set(k, v);
    const storage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => { store.set(k, v); }, removeItem: (k) => { store.delete(k); } };
    let queue = [];
    let requests = [];
    const fetcher = async (url, init) => {
      requests.push({ method: init.method, url, headers: Object.entries(init.headers), body: init.body ?? null });
      const r = queue.shift() ?? { status: 599, json: { msg: 'pedido que o cenário não esperava' } };
      if (r.network) throw new TypeError(r.network === true ? 'Failed to fetch' : r.network);
      const text = r.text ?? JSON.stringify(r.json);
      return new Response(r.status === 204 ? null : text, { status: r.status, headers: { ...(r.text ? {} : { 'content-type': 'application/json' }), ...(r.headers ?? {}) } });
    };
    const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
    const client = new authJs.GoTrueClient({
      url: `${SESSION_URL}/auth/v1`, headers: { Authorization: `Bearer ${SESSION_ANON}`, apikey: SESSION_ANON }, storageKey: SESSION_KEY,
      storage, persistSession: true, autoRefreshToken: false, detectSessionInUrl: false, flowType: 'implicit', fetch: fetcher,
    });
    const out = [];
    for (const step of sc.steps) {
      now = step.now ?? now;
      requests = [];
      queue = [...(step.responses ?? [])];
      await client.initializePromise;
      let result;
      try {
        if (step.op === 'signIn') {
          const { data, error } = await client.signInWithPassword({ email: step.email, password: step.password });
          result = { user: clone(data?.user), session: clone(data?.session), weakPassword: clone(data?.weakPassword), error: err(error) };
        } else if (step.op === 'signUp') {
          const options = {};
          if (step.data !== undefined) options.data = step.data;
          if (step.redirectTo !== undefined) options.emailRedirectTo = step.redirectTo;
          const { data, error } = await client.signUp({ email: step.email, password: step.password, ...(step.noOptions ? {} : { options }) });
          result = { user: clone(data?.user), session: clone(data?.session), error: err(error) };
        } else if (step.op === 'recover') {
          const { error } = await client.resetPasswordForEmail(step.email, step.redirectTo === undefined ? undefined : { redirectTo: step.redirectTo });
          result = { ok: error === null, error: err(error) };
        } else if (step.op === 'updatePassword') {
          const { data, error } = await client.updateUser({ password: step.password });
          result = { user: clone(data?.user), error: err(error) };
        } else if (step.op === 'getSession') {
          const { data, error } = await client.getSession();
          result = { session: clone(data?.session), error: err(error) };
        } else if (step.op === 'signOut') {
          const { error } = await client.signOut();
          result = { error: err(error) };
        } else throw new Error(`passo ${step.op}`);
      } catch (e) {
        // o auth-js lança (não devolve) quando o corpo da resposta é `null`
        result = { threw: e?.name ?? 'Error' };
      }
      await settle();
      out.push({ ...result, requests, storage: Object.fromEntries(store) });
    }
    return { out };
  } finally {
    Date.now = realNow;
    console.warn = realWarn;
    console.error = realError;
    process.off('unhandledRejection', swallow);
    globalThis.BroadcastChannel = realBC;
    globalThis.setTimeout = realSetTimeout;
    if (!hadWindow) delete globalThis.window;
    if (!hadDocument) delete globalThis.document;
  }
}

// ---------------------------------------------------------------- as guardas da fonte

const GUARDS_AUTH = [
  'const proximo = encodeURIComponent(location.pathname + location.search);',
  'location.href = `${baseUrl}entrar?proximo=${proximo}`;',
  'function traduzErro(msg: string): string {',
];
const GUARDS_ENTRAR = [
  "const proximo = q.get('proximo');",
  "const destino = proximo && proximo.startsWith('/') ? location.origin + proximo : u('mesas');",
];

/** Confere os trechos e monta `destino` e `loginUrl` com o texto da fonte. */
export function loadAuthGuards(srcDir) {
  const auth = fs.readFileSync(`${srcDir}/src/lib/auth.ts`, 'utf8');
  const entrar = fs.readFileSync(`${srcDir}/src/pages/entrar.astro`, 'utf8');
  for (const t of GUARDS_AUTH) if (!auth.includes(t)) throw new Error(`o trecho do auth.ts mudou: ${t}`);
  for (const t of GUARDS_ENTRAR) if (!entrar.includes(t)) throw new Error(`o trecho do entrar.astro mudou: ${t}`);
  // o destino, com o texto da própria linha (a origem e o `u` entram como valores)
  const destino = new Function('proximo', 'location', 'u', `${GUARDS_ENTRAR[1]}\nreturn destino;`);
  const loginUrl = new Function('baseUrl', 'location', `${GUARDS_AUTH[0]}\nreturn \`\${baseUrl}entrar?proximo=\${proximo}\`;`);
  return {
    destino: (proximo) => destino(proximo, { origin: 'https://site.exemplo.invalid' }, (p) => `/base/${p}`),
    loginUrl: (baseUrl, pathname, search) => loginUrl(baseUrl, { pathname, search }),
  };
}

const TRADUZ_MENSAGENS = [
  'Invalid login credentials', 'invalid login credentials', 'INVALID LOGIN', 'Email not confirmed', 'email not confirmed.',
  'User already registered', 'user already exists', 'A user with this email address has already been registered', 'ALREADY EXISTS',
  'Password should be at least 6 characters.', 'Password should be at least 6 characters', 'password at least', 'Password must be at least 8 chars',
  'at least', 'password', 'New password should be different from the old password.',
  'email rate limit exceeded', 'Request rate limit reached', 'Rate Limit', 'For security purposes, you can only request this after 60 seconds.',
  'Failed to fetch', 'HTTP 502', 'Auth session missing!', 'Auth session or user missing', '', ' ', 'Senha incorreta',
  'Signups not allowed for this instance', 'Unable to validate email address: invalid format', 'Anonymous sign-ins are disabled',
  'İNVALID LOGİN', 'invalid login', 'Invalid Login Credentials, already exists', 'password   at least', 'Email Not Confirmed',
  'x'.repeat(2000), 'Invalid login\ncredentials', '{"msg":"Invalid login credentials"}', 'null', 'undefined',
];

export function buildTranslateCases({ traduz }) {
  return TRADUZ_MENSAGENS.map((msg) => ({ msg, out: traduz(msg) }));
}

export function buildNextCases({ guards }) {
  const proximos = [null, '', '/', '/mesas', '/mesa?id=abc', '/personagem?id=1&x=2', 'mesas', 'https://outro.exemplo.invalid/', '//outro.exemplo.invalid/x',
    '\\mesas', ' /mesas', '/ç', '/a b', '/?proximo=/x', '/%2F'];
  const destino = proximos.map((p) => ({ proximo: p, out: guards.destino(p) }));
  const paths = [
    ['/base/', '/base/mesas', ''], ['/base/', '/base/mesa/grupo', '?id=00000000-0000-4000-8000-000000000001'], ['/', '/personagem', '?id=1&novo=1'],
    ['/base/', '/base/ficha', '#x'], ['/base/', '/base/ç ã', '?q=a b&r=ç'], ['/base/', '/', ''], ['', '/x', '?a=1'],
    ['/base/', '/base/a+b', '?x=1+2&y=%20'], ['/base/', "/base/it's", "?n=!*()~'"], ['/base/', '/base/é', '?e=é'],
  ];
  const login = paths.map(([base, pathname, search]) => ({ base, pathname, search, out: guards.loginUrl(base, pathname, search) }));
  return { destino, login };
}

// ---------------------------------------------------------------- os cenários

const signIn = (responses, extra = {}) => ({ op: 'signIn', email: 'jogador@exemplo.invalid', password: 'senha-de-teste', responses, ...extra });
const signUp = (responses, extra = {}) => ({ op: 'signUp', email: 'jogador@exemplo.invalid', password: 'senha-de-teste', data: { nome: 'Jogador' }, responses, ...extra });
const recover = (responses, extra = {}) => ({ op: 'recover', email: 'jogador@exemplo.invalid', responses, ...extra });
const update = (responses, extra = {}) => ({ op: 'updatePassword', password: 'senha-nova-de-teste', responses, ...extra });
const get = (responses = [], extra = {}) => ({ op: 'getSession', responses, ...extra });

const gotrue = (status, code, msg, extra = {}) => fail(status, { code: status, error_code: code, msg, ...extra });
const apiNew = (status, code, message) => ({ status, json: { code, message }, headers: { 'x-supabase-api-version': '2024-01-01' } });

export async function buildAuthPasswordCases({ authJs }) {
  const scenarios = [];
  const add = (name, sc) => scenarios.push({ name, ...sc });

  // 1) entrar: a resposta do servidor e o que fica guardado
  const bodies = {
    'completa': ok(tokenBody()),
    'sem-expires_at': ok(tokenBody({}, ['expires_at'])),
    'expires_at-zero': ok(tokenBody({ expires_at: 0 })),
    'expires_in-texto': ok(tokenBody({ expires_in: '3600' }, ['expires_at'])),
    'expires_in-texto-com-expires_at': ok(tokenBody({ expires_in: '3600' })),
    'expires_in-verdadeiro': ok(tokenBody({ expires_in: true }, ['expires_at'])),
    'expires_in-lista': ok(tokenBody({ expires_in: [3600] }, ['expires_at'])),
    'expires_in-objeto': ok(tokenBody({ expires_in: { a: 1 } }, ['expires_at'])),
    'expires_in-fracao': ok(tokenBody({ expires_in: 3600.5 }, ['expires_at'])),
    'expires_in-zero': ok(tokenBody({ expires_in: 0 }, ['expires_at'])),
    'ordem-do-servidor': ok({ user: user(), refresh_token: 'renova-novo', expires_in: 3600, token_type: 'bearer', access_token: 'acesso-novo' }),
    'campos-a-mais': ok(tokenBody({ provider_token: 'p', provider_refresh_token: 'pr', extra: { a: [1, 2, { b: null }] } })),
    'fraca-valida': ok(tokenBody({ weak_password: { message: 'Senha fraca', reasons: ['length', 'characters'] } })),
    'fraca-sem-mensagem': ok(tokenBody({ weak_password: { reasons: ['length'] } })),
    'fraca-sem-motivos': ok(tokenBody({ weak_password: { message: 'x', reasons: [] } })),
    'fraca-motivo-nao-texto': ok(tokenBody({ weak_password: { message: 'x', reasons: ['a', 1] } })),
    'fraca-nao-objeto': ok(tokenBody({ weak_password: 'x' })),
    'fraca-nula': ok(tokenBody({ weak_password: null })),
    'sem-user': ok(tokenBody({}, ['user'])),
    'user-nulo': ok(tokenBody({ user: null })),
    'user-falso': ok(tokenBody({ user: false })),
    'user-no-corpo': ok({ ...tokenBody({}, ['user']), id: USER_ID, email: 'a@exemplo.invalid' }),
    'user-no-corpo-id-numero': ok({ ...tokenBody({}, ['user']), id: 7 }),
    'sem-refresh_token': ok(tokenBody({}, ['refresh_token'])),
    'sem-access_token': ok(tokenBody({}, ['access_token'])),
    'sem-expires_in': ok(tokenBody({}, ['expires_in'])),
    'access_token-vazio': ok(tokenBody({ access_token: '' })),
    'vazia': ok({}),
    'lista': ok([]),
    'texto-json': ok('texto'),
    'numero': ok(5),
    'verdadeiro': ok(true),
    'sem-conteudo': { status: 204 },
  };
  // o valor `ok('texto')` seria o JSON "texto"; o corpo `{status:204}` é a resposta vazia
  for (const [n, r] of Object.entries(bodies)) {
    add(`entrar:corpo:${n}`, { steps: [signIn([r]), get()] });
  }
  add('entrar:corpo:texto-que-nao-e-json', { opaqueMessage: true, steps: [signIn([{ status: 200, text: 'isto não é json' }]), get()] });
  add('entrar:corpo:null', { steps: [signIn([{ status: 200, text: 'null' }]), get()] });
  add('entrar:corpo:vazio-de-bytes', { opaqueMessage: true, steps: [signIn([{ status: 200, text: '' }]), get()] });

  // 2) entrar por cima de uma sessão que já existia, e as chaves vizinhas
  add('entrar:por-cima-da-guardada', { stored: stored(), extraStorage: { [`${SESSION_KEY}-user`]: '{"user":{"id":"x"}}', [`${SESSION_KEY}-code-verifier`]: 'v' }, steps: [signIn([ok(tokenBody())]), get()] });
  add('entrar:falha-mantem-a-guardada', { stored: stored(), steps: [signIn([gotrue(400, 'invalid_credentials', 'Invalid login credentials')]), get()] });
  add('entrar:guardada-quebrada', { stored: '{{', steps: [signIn([ok(tokenBody())]), get()] });
  add('entrar:duas-vezes', { steps: [signIn([ok(tokenBody())]), signIn([ok(tokenBody({ access_token: 'acesso-2', refresh_token: 'renova-2' }))]), get()] });
  add('entrar:e-sair', { steps: [signIn([ok(tokenBody())]), { op: 'signOut', responses: [{ status: 204 }] }, get()] });
  add('entrar:renova-depois', { now: NOW, steps: [signIn([ok(tokenBody({ expires_at: SESSION_NOW_S + 3600 }))]), get([ok(tokenBody({ access_token: 'acesso-renovado', refresh_token: 'renova-renovado' }))], { now: NOW + 3550000 })] });
  add('entrar:agora-com-relogio', { now: NOW + 499, steps: [signIn([ok(tokenBody({}, ['expires_at']))])] });
  add('entrar:agora-com-relogio-meio', { now: NOW + 500, steps: [signIn([ok(tokenBody({}, ['expires_at']))])] });
  add('entrar:e-mail-e-senha-com-texto', { steps: [signIn([ok(tokenBody())], { email: ' Jogador+x@Exemplo.invalid ', password: 'ç"\\\n\u2028😀' })] });
  add('entrar:e-mail-vazio', { steps: [signIn([gotrue(400, 'validation_failed', 'Unable to validate email address: invalid format')], { email: '', password: '' })] });

  // 3) entrar: o que o servidor recusa (e como o código do erro é lido)
  const refusals = {
    'senha-errada': gotrue(400, 'invalid_credentials', 'Invalid login credentials'),
    'senha-errada-api-nova': apiNew(400, 'invalid_credentials', 'Invalid login credentials'),
    'email-nao-confirmado': gotrue(400, 'email_not_confirmed', 'Email not confirmed'),
    'senha-fraca': gotrue(422, 'weak_password', 'Password should be at least 6 characters.', { weak_password: { reasons: ['length'] } }),
    'senha-fraca-sem-motivos': gotrue(422, 'weak_password', 'Password should be at least 6 characters.'),
    'senha-fraca-legado': fail(422, { code: 422, msg: 'Password should be at least 6 characters.', weak_password: { reasons: ['length', 'characters'] } }),
    'senha-fraca-legado-motivo-nao-texto': fail(422, { msg: 'x', weak_password: { reasons: ['length', 3] } }),
    'senha-fraca-legado-vazio': fail(422, { msg: 'x', weak_password: { reasons: [] } }),
    'limite-de-pedidos': gotrue(429, 'over_request_rate_limit', 'Request rate limit reached'),
    'limite-de-e-mails': gotrue(429, 'over_email_send_rate_limit', 'email rate limit exceeded'),
    'sem-codigo-de-erro': fail(400, { code: 400, msg: 'Invalid login credentials' }),
    'so-error': fail(400, { error: 'invalid_grant' }),
    'error-e-descricao': fail(400, { error: 'invalid_grant', error_description: 'Invalid login credentials' }),
    'so-message': fail(400, { message: 'texto de message' }),
    'msg-nao-texto': fail(400, { msg: 5, message: 'cai-na-message' }),
    'tudo-nao-texto': fail(400, { msg: 5, message: 6, error_description: 7, error: 8 }),
    'corpo-vazio-objeto': fail(400, {}),
    'corpo-lista': fail(400, [1, 'a']),
    'corpo-texto': fail(400, 'oops'),
    'corpo-numero': fail(400, 7),
    'corpo-null': { status: 400, text: 'null' },
    'code-numero-e-error_code': fail(400, { code: 400, error_code: 'invalid_credentials', msg: 'm' }),
    'code-texto-sem-api-nova': fail(400, { code: 'invalid_credentials', msg: 'm' }),
    'code-texto-api-nova': { status: 400, json: { code: 'invalid_credentials', msg: 'm' }, headers: { 'x-supabase-api-version': '2024-01-01' } },
    'code-texto-api-futura': { status: 400, json: { code: 'invalid_credentials', msg: 'm' }, headers: { 'x-supabase-api-version': '2030-06-15' } },
    'code-texto-api-velha': { status: 400, json: { code: 'invalid_credentials', error_code: 'outro', msg: 'm' }, headers: { 'x-supabase-api-version': '2023-12-31' } },
    'code-texto-api-invalida': { status: 400, json: { code: 'invalid_credentials', error_code: 'outro', msg: 'm' }, headers: { 'x-supabase-api-version': 'abc' } },
    'code-texto-api-mes-13': { status: 400, json: { code: 'c', error_code: 'e', msg: 'm' }, headers: { 'x-supabase-api-version': '2025-13-01' } },
    'code-texto-api-dia-32': { status: 400, json: { code: 'c', error_code: 'e', msg: 'm' }, headers: { 'x-supabase-api-version': '2025-01-32' } },
    'code-texto-api-sem-zero': { status: 400, json: { code: 'c', error_code: 'e', msg: 'm' }, headers: { 'x-supabase-api-version': '2025-1-1' } },
    'code-texto-api-com-hora': { status: 400, json: { code: 'c', error_code: 'e', msg: 'm' }, headers: { 'x-supabase-api-version': '2025-01-01T00' } },
    'code-texto-api-ano-1999': { status: 400, json: { code: 'c', error_code: 'e', msg: 'm' }, headers: { 'x-supabase-api-version': '1999-12-31' } },
    'codigo-vazio': fail(400, { error_code: '', msg: 'm' }),
    'sessao-nao-encontrada': gotrue(401, 'session_not_found', 'Session from session_id claim in JWT does not exist'),
    'usuario-bloqueado': gotrue(400, 'user_banned', 'User is banned'),
    'sem-permissao': gotrue(403, 'bad_jwt', 'invalid JWT'),
    'nao-achado-json': gotrue(404, 'not_found', 'nao achado'),
    'servidor-500': gotrue(500, 'unexpected_failure', 'Database error'),
    'servidor-500-sem-msg': fail(500, {}),
    'servidor-502': fail(502, { msg: 'Bad Gateway' }),
    'servidor-503': fail(503, { message: 'indisponível' }),
    'servidor-504': fail(504, { error: 'timeout' }),
    'servidor-520': fail(520, { msg: 'Cloudflare' }),
    'servidor-530': fail(530, { msg: 'Cloudflare' }),
    'servidor-505': fail(505, { msg: 'HTTP Version Not Supported' }),
    'servidor-599': fail(599, { msg: 'x' }),
    'servidor-500-html': html(500),
    'servidor-502-html': html(502),
    'servidor-530-html': html(530),
    'servidor-505-html': html(505),
    'rede': network,
    'rede-com-texto': { network: 'NetworkError when attempting to fetch resource.' },
    'servidor-redireciona': fail(301, { msg: 'moved' }),
    'servidor-300-nao-ok': fail(302, { msg: 'found' }),
  };
  for (const [n, r] of Object.entries(refusals)) {
    add(`entrar:recusa:${n}`, { steps: [signIn([r]), get()] });
  }
  for (const [n, r] of Object.entries({ 'nao-achado-html': html(404), 'proibido-html': html(403), 'texto-puro': { status: 400, text: 'Bad Request' }, 'vazio': { status: 400, text: '' } })) {
    add(`entrar:recusa:${n}`, { opaqueMessage: true, steps: [signIn([r]), get()] });
  }

  // 4) cadastrar
  const signed = ok(tokenBody());
  const unconfirmed = ok({ id: USER_ID, aud: 'authenticated', role: '', email: 'jogador@exemplo.invalid', phone: '', confirmation_sent_at: '2026-01-01T00:00:00.000000Z', app_metadata: { provider: 'email', providers: ['email'] }, user_metadata: { nome: 'Jogador' }, identities: [], created_at: '2026-01-01T00:00:00.000000Z', updated_at: '2026-01-01T00:00:00.000000Z' });
  const signups = {
    'com-sessao': signed,
    'sem-sessao-confirma-por-e-mail': unconfirmed,
    'sem-sessao-so-usuario-aninhado': ok({ user: user(), session: null }),
    'com-sessao-sem-user': ok(tokenBody({}, ['user'])),
    'com-sessao-user-nulo': ok(tokenBody({ user: null })),
    'sem-id': ok({ confirmation_sent_at: 'x' }),
    'id-numero': ok({ id: 7 }),
    'vazia': ok({}),
    'lista': ok([]),
    'texto-json': ok('x'),
    'sem-expires_at': ok(tokenBody({}, ['expires_at'])),
    'expires_in-texto': ok(tokenBody({ expires_in: '60' }, ['expires_at'])),
    'sem-conteudo': { status: 204 },
    'ja-existe': gotrue(422, 'user_already_exists', 'User already registered'),
    'ja-existe-legado': fail(400, { code: 400, msg: 'User already registered' }),
    'senha-fraca': gotrue(422, 'weak_password', 'Password should be at least 6 characters.', { weak_password: { reasons: ['length'] } }),
    'cadastro-fechado': gotrue(422, 'signup_disabled', 'Signups not allowed for this instance'),
    'e-mail-invalido': gotrue(400, 'validation_failed', 'Unable to validate email address: invalid format'),
    'limite-de-e-mails': gotrue(429, 'over_email_send_rate_limit', 'email rate limit exceeded'),
    'servidor-500': gotrue(500, 'unexpected_failure', 'Database error saving new user'),
    'servidor-500-html': html(500),
    'rede': network,
  };
  for (const [n, r] of Object.entries(signups)) {
    add(`cadastrar:${n}`, { steps: [signUp([r]), get()] });
  }
  add('cadastrar:texto-que-nao-e-json', { opaqueMessage: true, steps: [signUp([{ status: 200, text: 'isto não é json' }]), get()] });
  add('cadastrar:null', { steps: [signUp([{ status: 200, text: 'null' }]), get()] });
  add('cadastrar:sem-dados', { steps: [signUp([signed], { data: undefined }), get()] });
  add('cadastrar:sem-opcoes', { steps: [signUp([signed], { noOptions: true }), get()] });
  add('cadastrar:dados-nulos', { steps: [signUp([signed], { data: null }), get()] });
  add('cadastrar:nome-com-texto', { steps: [signUp([signed], { data: { nome: 'Ç"\\\n\u2028😀 <b>' } })] });
  add('cadastrar:varios-dados', { steps: [signUp([signed], { data: { nome: 'A', n: 1, l: [1, { x: null }], o: { y: true } } })] });
  for (const [n, rt] of Object.entries({
    'com-url': 'https://site.exemplo.invalid/redefinir-senha',
    'com-consulta': 'https://site.exemplo.invalid/p?a=1&b=2#h',
    'com-texto': 'https://site.exemplo.invalid/ç ã/é?x=ü+ß',
    'caracteres-reservados': "https://s.exemplo.invalid/!'()*~-._ /?:@#[]$&+,;=%",
    'vazio': '',
    'emoji': 'https://s.exemplo.invalid/😀',
  })) {
    add(`cadastrar:redirecionamento:${n}`, { steps: [signUp([unconfirmed], { redirectTo: rt })] });
  }
  add('cadastrar:com-sessao-guardada', { stored: stored(), steps: [signUp([signed]), get()] });
  add('cadastrar:sem-sessao-mantem-a-guardada', { stored: stored(), steps: [signUp([unconfirmed]), get()] });

  // 5) pedir a redefinição
  const recovers = {
    'ok': ok({}),
    'ok-com-corpo': ok({ qualquer: 'coisa' }),
    'ok-lista': ok([1]),
    'ok-texto': ok('x'),
    'ok-null': { status: 200, text: 'null' },
    'sem-conteudo': { status: 204 },
    'usuario-nao-existe': gotrue(404, 'user_not_found', 'User not found'),
    'limite-de-e-mails': gotrue(429, 'over_email_send_rate_limit', 'email rate limit exceeded'),
    'limite-de-60-segundos': gotrue(429, 'over_email_send_rate_limit', 'For security purposes, you can only request this after 60 seconds.'),
    'e-mail-invalido': gotrue(400, 'validation_failed', 'Unable to validate email address: invalid format'),
    'servidor-500': gotrue(500, 'unexpected_failure', 'Error sending recovery email'),
    'servidor-500-html': html(500),
    'rede': network,
  };
  for (const [n, r] of Object.entries(recovers)) {
    add(`recuperar:${n}`, { steps: [recover([r], { redirectTo: 'https://site.exemplo.invalid/redefinir-senha' })] });
  }
  add('recuperar:texto-que-nao-e-json', { opaqueMessage: true, steps: [recover([{ status: 200, text: 'isto não é json' }])] });
  add('recuperar:html-404', { opaqueMessage: true, steps: [recover([html(404)])] });
  add('recuperar:sem-redirecionamento', { steps: [recover([ok({})])] });
  add('recuperar:sem-redirecionamento-indefinido', { steps: [recover([ok({})], { redirectTo: undefined })] });
  for (const [n, rt] of Object.entries({
    'vazio': '', 'com-texto': 'https://s.exemplo.invalid/ç ã?x=ü+ß', 'caracteres-reservados': "https://s.exemplo.invalid/!'()*~-._ /?:@#[]$&+,;=%",
    'com-consulta': 'https://s.exemplo.invalid/p?a=1&b=2', 'emoji': 'https://s.exemplo.invalid/😀', 'so-barra': '/',
  })) {
    add(`recuperar:redirecionamento:${n}`, { steps: [recover([ok({})], { redirectTo: rt })] });
  }
  add('recuperar:email-com-texto', { steps: [recover([ok({})], { email: ' Ç"\\+x@Exemplo.invalid\n' })] });
  add('recuperar:nao-mexe-na-sessao', { stored: stored(), steps: [recover([ok({})]), get()] });

  // 6) trocar a senha (com a sessão guardada)
  const userBody = (extra = {}) => ok(user({ updated_at: '2026-02-02T00:00:00.000000Z', ...extra }));
  const updates = {
    'ok': userBody(),
    'ok-usuario-aninhado': ok({ user: user({ email: 'novo@exemplo.invalid' }) }),
    'ok-usuario-aninhado-nulo': ok({ user: null, id: USER_ID }),
    'ok-corpo-texto': ok('x'),
    'ok-corpo-lista': ok([1]),
    'ok-corpo-vazio': ok({}),
    'ok-sem-conteudo': { status: 204 },
    'mesma-senha': gotrue(422, 'same_password', 'New password should be different from the old password.'),
    'senha-fraca': gotrue(422, 'weak_password', 'Password should be at least 6 characters.', { weak_password: { reasons: ['length'] } }),
    'jwt-invalido': gotrue(401, 'bad_jwt', 'invalid JWT: unable to parse or verify signature'),
    'sessao-nao-encontrada': gotrue(403, 'session_not_found', 'Session from session_id claim in JWT does not exist'),
    'usuario-nao-existe': gotrue(404, 'user_not_found', 'User from sub claim in JWT does not exist'),
    'reautenticacao': gotrue(401, 'reauthentication_needed', 'Password update requires reauthentication'),
    'servidor-500': gotrue(500, 'unexpected_failure', 'Database error'),
    'servidor-500-html': html(500),
    'rede': network,
  };
  for (const [n, r] of Object.entries(updates)) {
    add(`trocar-senha:${n}`, { stored: stored(), steps: [update([r]), get()] });
  }
  add('trocar-senha:texto-que-nao-e-json', { opaqueMessage: true, stored: stored(), steps: [update([{ status: 200, text: 'isto não é json' }]), get()] });
  add('trocar-senha:null', { stored: stored(), steps: [update([{ status: 200, text: 'null' }]), get()] });
  add('trocar-senha:sem-sessao', { steps: [update([userBody()])] });
  add('trocar-senha:guardada-quebrada', { stored: '{{', steps: [update([userBody()])] });
  add('trocar-senha:guardada-invalida', { stored: '{"access_token":"a"}', steps: [update([userBody()]), get()] });
  add('trocar-senha:guardada-vazia', { stored: '', steps: [update([userBody()])] });
  add('trocar-senha:ordem-da-guardada', { stored: JSON.stringify({ user: user(), expires_at: SESSION_NOW_S + 3000, refresh_token: 'r', token_type: 'bearer', expires_in: 3600, access_token: 'a' }), steps: [update([userBody()]), get()] });
  // (a sessão guardada sem `user` o auth-js completa com `GET /user`; o Rust não: ver a nota de session.rs)
  add('trocar-senha:com-campos-a-mais', { stored: stored({ provider_token: 'p', weak_password: null, extra: [1] }), steps: [update([userBody()]), get()] });
  add('trocar-senha:senha-com-texto', { stored: stored(), steps: [update([userBody()], { password: 'ç"\\\n\u2028😀' })] });
  add('trocar-senha:chaves-vizinhas', { stored: stored(), extraStorage: { [`${SESSION_KEY}-user`]: '{"user":{"id":"x"}}' }, steps: [update([userBody()]), get()] });
  add('trocar-senha:duas-vezes', { stored: stored(), steps: [update([userBody()]), update([userBody({ email: 'b@exemplo.invalid' })]), get()] });
  add('trocar-senha:renova-antes', {
    stored: stored({ expires_at: SESSION_NOW_S + 10 }),
    steps: [update([ok(tokenBody({ access_token: 'acesso-renovado', refresh_token: 'renova-renovado' })), userBody()]), get()],
  });
  add('trocar-senha:renova-antes-e-recusa', {
    stored: stored({ expires_at: SESSION_NOW_S + 10 }),
    steps: [update([userBody({ id: 'renovado' }), gotrue(422, 'same_password', 'mesma')]), get()],
  });
  add('trocar-senha:vencida-e-recusada', {
    sessionErrorOpaque: true,
    stored: stored({ expires_at: SESSION_NOW_S - 100 }),
    steps: [update([fail(400, { code: 400, error_code: 'refresh_token_not_found', msg: 'Invalid Refresh Token: Refresh Token Not Found' })]), get()],
  });
  add('trocar-senha:vencida-e-recusada-mas-token-vale', {
    stored: stored({ expires_at: SESSION_NOW_S + 60 }),
    steps: [update([fail(400, { code: 400, error_code: 'refresh_token_not_found', msg: 'Invalid Refresh Token: Refresh Token Not Found' }), userBody()]), get()],
  });
  add('trocar-senha:entrou-e-trocou', { steps: [signIn([ok(tokenBody())]), update([userBody({ email: 'trocou@exemplo.invalid' })]), get()] });
  add('trocar-senha:entrou-trocou-e-saiu', { steps: [signIn([ok(tokenBody())]), update([userBody()]), { op: 'signOut', responses: [{ status: 204 }] }, get()] });

  // 7) rodar tudo no auth-js
  const cases = [];
  const threw = [];
  for (const sc of scenarios) {
    const r = await runScenario(authJs, sc);
    if (!r.out) { threw.push(sc.name); continue; }
    cases.push({
      name: sc.name,
      stored: sc.stored === undefined ? null : sc.stored,
      extraStorage: sc.extraStorage ?? {},
      ...(sc.now !== undefined ? { now: sc.now } : {}),
      ...(sc.opaqueMessage || r.out.some((o) => JSON_SYNTAX.test(o.error?.message ?? '')) ? { opaqueMessage: true } : {}),
      ...(sc.sessionErrorOpaque ? { sessionErrorOpaque: true } : {}),
      steps: sc.steps.map((s, i) => {
        const { responses, ...args } = s;
        return { ...args, responses: responses ?? [], out: r.out[i] };
      }),
    });
  }
  return { cases, threw };
}
