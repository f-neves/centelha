// session.mjs · a sessão do Supabase na referência de paridade: o que o
// `auth-js` do site atual faz com a sessão que o `supabase-js` guarda no
// `localStorage` (chave `sb-<projeto>-auth-token`).
//
// Usado por gen-references.mjs. O `@supabase/auth-js` da fonte roda de verdade
// (a build CommonJS, num `window` e num armazenamento de mentira, com o `fetch`
// trocado por respostas roteirizadas, o relógio parado e sem renovação por
// relógio). Cada cenário é uma sequência de passos sobre um armazenamento que
// começa com um texto (ou vazio); cada passo registra o que saiu:
//
//   getSession      o que o `getSession()` devolve (a sessão ou `null`), com a
//                   renovação que ele faz perto do vencimento
//   signOut         o `signOut()`
//   url             a página abre com a URL dada (o retorno do fluxo implícito:
//                   `#access_token=...`), e o cliente a detecta ao iniciar
//   otp             o pedido do link de entrada (`signInWithOtp`, sem criar conta)
//   signUp          criar a conta (`signUp` com e-mail, senha e `data.nome`, tarefa 134)
//
// e, de cada passo: `session` (o objeto, ou null), `requests` (método, URL,
// cabeçalhos na ordem e corpo de cada pedido), `storage` (cada chave e o texto
// guardado, ao fim do passo) e, no passo `url`, a `hash` que a página ficou.
//
// O `X-Client-Info` não entra: o cliente do site manda `supabase-js/<versão>;
// runtime=web`, e o do Rust não manda nada (não muda a resposta do servidor).
// O que o gerador passa de cabeçalhos é só `Authorization` e `apikey`, como o
// `supabase-js` os monta.

import { createRequire } from 'node:module';
import path from 'node:path';

export const SESSION_NOW_S = 1800000000;
export const SESSION_URL = 'https://abcd.exemplo.invalid';
export const SESSION_ANON = 'anon-de-teste';
export const SESSION_KEY = 'sb-abcd-auth-token';

const user = (extra = {}) => ({
  id: '00000000-0000-4000-8000-000000000001', aud: 'authenticated', role: 'authenticated', email: 'jogador@exemplo.invalid',
  email_confirmed_at: '2026-01-01T00:00:00.000000Z', phone: '', app_metadata: { provider: 'email', providers: ['email'] },
  user_metadata: { nome: 'Jogador' }, identities: [], created_at: '2026-01-01T00:00:00.000000Z', updated_at: '2026-01-02T00:00:00.000000Z', ...extra,
});

const tokenBody = (extra = {}, drop = []) => {
  const b = { access_token: 'acesso-novo', token_type: 'bearer', expires_in: 3600, expires_at: SESSION_NOW_S + 3600, refresh_token: 'renova-novo', user: user(), ...extra };
  for (const k of drop) delete b[k];
  return b;
};

const stored = (over = {}, drop = []) => {
  const s = {
    access_token: 'acesso-velho', token_type: 'bearer', expires_in: 3600, expires_at: SESSION_NOW_S + 3000, refresh_token: 'renova-velho', user: user(), ...over,
  };
  for (const k of drop) delete s[k];
  return JSON.stringify(s);
};

const ok = (body) => ({ status: 200, json: body });
const fail = (status, body) => ({ status, json: body });
const html = (status) => ({ status, text: `<html><body>${status}</body></html>` });
const network = { network: true };

export function loadAuthJs(srcDir) {
  return createRequire(path.join(srcDir, 'package.json'))('@supabase/auth-js');
}

export function loadStorageKeys(srcDir) {
  return createRequire(path.join(srcDir, 'package.json'))('@supabase/supabase-js');
}

// o que o auth-js repete (ele tenta de novo, até 30 segundos, quando a rede cai ou o servidor está fora)
const RETRYABLE_STATUS = [500, 501, 502, 503, 504, 520, 521, 522, 523, 524, 525, 526, 527, 528, 529, 530];
const retryable = (r) => r.network || RETRYABLE_STATUS.includes(r.status) || (r.status === 200 && r.text !== undefined && !/^\s*[\[{]/.test(r.text));
const expand = (list) => list.flatMap((r) => (retryable(r) ? [r, r, r, r] : [r]));

// roda um cenário no auth-js de verdade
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
  let now = sc.now ?? SESSION_NOW_S * 1000;
  Date.now = () => now;
  globalThis.BroadcastChannel = undefined;
  const hashSets = [];
  const location = { href: sc.href ?? 'https://site.exemplo.invalid/ficha/' };
  Object.defineProperty(location, 'hash', { get() { return ''; }, set(v) { hashSets.push(v); } });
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
    let during = null;
    const fetcher = async (url, init) => {
      requests.push({ method: init.method, url, headers: Object.entries(init.headers), body: init.body ?? null });
      if (during) { const d = during; during = null; if (d.delete) store.delete(SESSION_KEY); else store.set(SESSION_KEY, d.set); }
      const r = queue.shift() ?? { status: 599, json: { msg: 'pedido que o cenário não esperava' } };
      // uma tentativa que falha por rede ou servidor demora: o relógio anda 10 segundos
      if (retryable(r)) now += 10000;
      if (r.network) throw new TypeError('Failed to fetch');
      const text = r.text ?? JSON.stringify(r.json);
      return new Response(r.status === 204 ? null : text, { status: r.status, headers: { ...(r.text ? {} : { 'content-type': 'application/json' }), ...(r.headers ?? {}) } });
    };
    const settle = () => new Promise((resolve) => setTimeout(resolve, 5));
    // a URL de entrada vale na criação do cliente
    if (sc.steps[0]?.op === 'url') location.href = sc.steps[0].href;
    queue = expand(sc.steps[0]?.responses ?? []);
    const client = new authJs.GoTrueClient({
      url: `${SESSION_URL}/auth/v1`, headers: { Authorization: `Bearer ${SESSION_ANON}`, apikey: SESSION_ANON }, storageKey: SESSION_KEY,
      storage, persistSession: true, autoRefreshToken: false, detectSessionInUrl: true, flowType: 'implicit', fetch: fetcher,
    });
    const out = [];
    for (const step of sc.steps) {
      now = step.now ?? now;
      if (!(step.op === 'url' && out.length === 0)) requests = [];
      during = step.during ?? null;
      if (step.op !== 'url' || out.length) queue = expand(step.responses ?? []);
      let result;
      try {
        if (step.op === 'url') {
          await client.initializePromise;
          await settle();
          const { data } = await client.getSession();
          result = { session: data.session };
        } else if (step.op === 'getSession') {
          await client.initializePromise;
          const { data } = await client.getSession();
          result = { session: data.session };
        } else if (step.op === 'otp') {
          // o link de entrada por e-mail, como o Rust o pede: sem criar conta, com o endereço da página de retorno
          await client.initializePromise;
          const { error } = await client.signInWithOtp({ email: step.email, options: { shouldCreateUser: false, ...(step.redirectTo !== undefined ? { emailRedirectTo: step.redirectTo } : {}) } });
          result = { session: null, otpError: error ? { name: error.name, message: error.message, status: error.status ?? null, code: error.code ?? null } : null };
        } else if (step.op === 'signUp') {
          // criar a conta, como o Rust a cria: e-mail, senha, o nome em `data` e o endereço da página de retorno
          await client.initializePromise;
          const { data, error } = await client.signUp({ email: step.email, password: step.password, options: { data: { nome: step.nome }, ...(step.redirectTo !== undefined ? { emailRedirectTo: step.redirectTo } : {}) } });
          result = { session: data.session, signUpUser: data.user ?? null, signUpError: error ? { name: error.name, message: error.message, status: error.status ?? null, code: error.code ?? null } : null };
        } else if (step.op === 'signOut') {
          await client.initializePromise;
          const { error } = await client.signOut();
          result = { session: null, signOutError: error ? { name: error.name, status: error.status ?? null } : null };
        } else throw new Error(`passo ${step.op}`);
      } catch (e) {
        return { threw: String(e?.message ?? e) };
      }
      await settle();
      const entry = { session: result.session ? JSON.parse(JSON.stringify(result.session)) : null, requests, storage: Object.fromEntries(store) };
      if (step.op === 'signOut') entry.signOutError = result.signOutError;
      if (step.op === 'otp') entry.otpError = result.otpError;
      if (step.op === 'signUp') { entry.signUpUser = result.signUpUser ? JSON.parse(JSON.stringify(result.signUpUser)) : null; entry.signUpError = result.signUpError; }
      if (step.op === 'url') entry.hashAssigned = hashSets.splice(0);
      out.push(entry);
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

const getStep = (responses, now) => ({ op: 'getSession', ...(now !== undefined ? { now } : {}), responses });

export async function buildSessionCases({ authJs, supabaseJs, semeadoDe }) {
  const scenarios = [];
  const add = (name, sc) => scenarios.push({ name, ...sc });
  const NOW = SESSION_NOW_S * 1000;

  // 1) a sessão por perto do vencimento: a margem de 90 segundos
  for (const d of [100000, 3600, 120, 91, 90, 89, 60, 30, 10, 1, 0, -1, -90, -3600]) {
    add(`margem:${d}`, { stored: stored({ expires_at: SESSION_NOW_S + d }), steps: [getStep([ok(tokenBody())])] });
  }
  // 2) a resposta da renovação: o que fica guardado, na ordem do servidor
  const refreshed = {
    'completa': ok(tokenBody()),
    'sem-expires_at': ok(tokenBody({}, ['expires_at'])),
    'expires_at-zero': ok(tokenBody({ expires_at: 0 })),
    'ordem-do-servidor': ok({ user: user(), refresh_token: 'renova-novo', expires_in: 3600, token_type: 'bearer', access_token: 'acesso-novo' }),
    'campos-a-mais': ok(tokenBody({ provider_token: 'p', provider_refresh_token: 'pr', weak_password: null })),
    'sem-user': ok(tokenBody({}, ['user'])),
    'expires_in-curto': ok(tokenBody({ expires_in: 60, expires_at: SESSION_NOW_S + 60 })),
    'sem-refresh_token': ok(tokenBody({}, ['refresh_token'])),
    'sem-access_token': ok(tokenBody({}, ['access_token'])),
    'sem-expires_in': ok(tokenBody({}, ['expires_in'])),
    'sem-expires_in-nem-at': ok(tokenBody({}, ['expires_in', 'expires_at'])),
    'vazia': ok({}),
    'texto': { status: 200, text: 'isto não é json' },
    'lista': ok([]),
    'user-no-corpo': ok({ ...tokenBody({}, ['user']), id: '00000000-0000-4000-8000-000000000001', email: 'a@exemplo.invalid' }),
  };
  for (const [n, r] of Object.entries(refreshed)) {
    // com o servidor fora o auth-js tenta por 30 segundos, e o `perto` de 10 segundos venceria no meio
    const at = retryable(r) ? 85 : 10;
    add(`renova:${n}`, { stored: stored({ expires_at: SESSION_NOW_S + at }), steps: [getStep([r])] });
  }
  // o `expires_at` que falta sai do relógio, arredondado como o Math.round (meio segundo sobe)
  for (const ms of [0, 1, 499, 500, 501, 999]) {
    add(`renova:sem-expires_at-em-${ms}ms`, { stored: stored({ expires_at: SESSION_NOW_S + 10 }), steps: [{ ...getStep([ok(tokenBody({}, ['expires_at']))]), now: NOW + ms }] });
  }
  // 3) a renovação recusada: vencida (some), perto do vencimento (fica) e a rede (fica)
  const refusals = {
    'nao-achado': fail(400, { code: 400, error_code: 'refresh_token_not_found', msg: 'Invalid Refresh Token: Refresh Token Not Found' }),
    'ja-usado': fail(400, { error: 'invalid_grant', error_description: 'Invalid Refresh Token: Already Used' }),
    '401': fail(401, { code: 401, msg: 'não autorizado' }),
    '403': fail(403, { code: 403, error_code: 'session_not_found', msg: 'sessão não achada' }),
    '404-texto': { status: 404, text: 'nao achado' },
    '422': fail(422, { code: 422, msg: 'x' }),
    '429': fail(429, { code: 429, error_code: 'over_request_rate_limit', msg: 'limite' }),
    '500': fail(500, { code: 500, msg: 'erro do servidor' }),
    '502-html': html(502),
    '503': fail(503, { msg: 'indisponível' }),
    '504-vazio': { status: 504, text: '' },
    '522': html(522),
    '530': fail(530, { msg: 'x' }),
    '599': fail(599, { msg: 'x' }),
    '200-texto': { status: 200, text: 'isto nao e json' },
    'rede': network,
  };
  for (const [n, r] of Object.entries(refusals)) {
    add(`recusa:vencida:${n}`, { stored: stored({ expires_at: SESSION_NOW_S - 100 }), steps: [getStep([r])] });
    // quando o servidor está fora, o auth-js tenta por 30 segundos (o relógio do cenário anda); o `perto` de 30 segundos só vale nas recusas
    if (!retryable(r)) add(`recusa:perto:${n}`, { stored: stored({ expires_at: SESSION_NOW_S + 30 }), steps: [getStep([r])] });
    add(`recusa:perto85:${n}`, { stored: stored({ expires_at: SESSION_NOW_S + 85 }), steps: [getStep([r])] });
  }
  // o instante exato do vencimento (o token vale até o último milissegundo)
  for (const [n, ms] of [['no-instante', 0], ['um-ms-antes', -1], ['um-ms-depois', 1]]) {
    add(`recusa:vence:${n}`, { stored: stored({ expires_at: SESSION_NOW_S }), steps: [{ ...getStep([fail(400, { code: 400, msg: 'x' })]), now: NOW + ms }] });
  }
  // 4) a tentativa não se repete: o mesmo token falhado dentro de 60 segundos não vai ao servidor de novo
  add('laco:falha-e-de-novo', {
    stored: stored({ expires_at: SESSION_NOW_S - 100 }), extraStorage: {},
    steps: [getStep([fail(500, { msg: 'x' })]), getStep([ok(tokenBody())], NOW + 31000), getStep([ok(tokenBody())], NOW + 45000), getStep([ok(tokenBody())], NOW + 95000)],
  });
  add('laco:recusa-perto-do-vencimento', {
    stored: stored({ expires_at: SESSION_NOW_S + 30 }),
    steps: [getStep([fail(400, { code: 400, msg: 'x' })]), getStep([ok(tokenBody())], NOW + 5000), getStep([ok(tokenBody())], NOW + 65000)],
  });
  add('laco:rede-e-de-novo', {
    stored: stored({ expires_at: SESSION_NOW_S - 100 }),
    steps: [getStep([network]), getStep([ok(tokenBody())], NOW + 31000), getStep([ok(tokenBody())], NOW + 95000)],
  });
  add('laco:outro-token-passa', {
    stored: stored({ expires_at: SESSION_NOW_S - 100 }),
    steps: [getStep([fail(400, { code: 400, msg: 'x' })]), getStep([ok(tokenBody())], NOW + 1000)],
  });
  add('laco:falha-sem-repetir-e-vencida', {
    stored: stored({ expires_at: SESSION_NOW_S + 85 }),
    steps: [getStep([fail(500, { msg: 'x' })]), getStep([], NOW + 1000), getStep([ok(tokenBody())], NOW + 95000)],
  });
  add('laco:no-fim-do-cooldown', {
    stored: stored({ expires_at: SESSION_NOW_S + 85 }),
    steps: [getStep([fail(400, { code: 400, msg: 'x' })]), getStep([ok(tokenBody())], NOW + 59999), getStep([ok(tokenBody())], NOW + 60000)],
  });
  add('laco:renovada-e-usada', {
    stored: stored({ expires_at: SESSION_NOW_S + 10 }),
    steps: [getStep([ok(tokenBody())]), getStep([], NOW + 1000), getStep([ok(tokenBody({ access_token: 'terceiro', refresh_token: 'renova-3', expires_at: SESSION_NOW_S + 7200 }))], NOW + 3600 * 1000)],
  });
  // 5) o que é lido do armazenamento
  const forms = {
    'valida': stored(),
    'sem-expires_in': stored({}, ['expires_in']),
    'sem-expires_at': stored({}, ['expires_at']),
    'expires_at-zero': stored({ expires_at: 0 }),
    'expires_at-texto': stored({ expires_at: String(SESSION_NOW_S + 3000) }),
    'expires_at-texto-curto': stored({ expires_at: String(SESSION_NOW_S + 10) }),
    'expires_at-lixo': stored({ expires_at: 'logo' }),
    'expires_at-nulo': stored({ expires_at: null }),
    'expires_at-fracao': stored({ expires_at: SESSION_NOW_S + 10.5 }),
    'sem-refresh_token': stored({}, ['refresh_token']),
    'sem-access_token': stored({}, ['access_token']),
    'campos-a-mais': stored({ provider_token: 'p', provider_refresh_token: 'pr', extra: { a: 1 } }),
    'objeto-vazio': '{}',
    'lista': '[]',
    'numero': '5',
    'texto-json': '"sessao"',
    'verdadeiro': 'true',
    'nulo-json': 'null',
    'nao-json': 'isto não é json',
    'json-quebrado': '{"access_token":"a",',
    'vazio': '',
    'espaco': ' ',
  };
  for (const [n, text] of Object.entries(forms)) {
    add(`lida:${n}`, { stored: text, steps: [getStep([ok(tokenBody())])] });
  }
  add('lida:ausente', { stored: null, steps: [getStep([ok(tokenBody())])] });
  add('lida:outras-chaves-ficam', { stored: stored(), extraStorage: { 'sb-abcd-auth-token-user': '{"user":null}', 'sb-abcd-auth-token-code-verifier': 'v', 'outra': 'x' }, steps: [getStep([])] });
  add('lida:invalida-apaga-as-outras', { stored: '5', extraStorage: { 'sb-abcd-auth-token-user': '{"user":null}', 'sb-abcd-auth-token-code-verifier': 'v', 'outra': 'x' }, steps: [getStep([])] });
  add('lida:recusa-apaga-as-outras', { stored: stored({ expires_at: SESSION_NOW_S - 100 }), extraStorage: { 'sb-abcd-auth-token-user': '{"user":null}', 'outra': 'x' }, steps: [getStep([fail(400, { code: 400, msg: 'x' })])] });
  // 6) o armazenamento mudou durante a renovação (outra aba)
  add('guarda:outra-aba-renovou', {
    stored: stored({ expires_at: SESSION_NOW_S + 10 }),
    steps: [{ ...getStep([ok(tokenBody())]), during: { set: stored({ refresh_token: 'renova-da-outra-aba', access_token: 'acesso-da-outra-aba' }) } }],
  });
  add('guarda:outra-aba-saiu', {
    stored: stored({ expires_at: SESSION_NOW_S + 10 }),
    steps: [{ ...getStep([ok(tokenBody())]), during: { delete: true } }],
  });
  add('guarda:mesmo-token-reescrito', {
    stored: stored({ expires_at: SESSION_NOW_S + 10 }),
    steps: [{ ...getStep([ok(tokenBody())]), during: { set: stored({ expires_at: SESSION_NOW_S + 5, access_token: 'outro-acesso' }) } }],
  });
  add('guarda:recusa-e-outra-aba-renovou', {
    stored: stored({ expires_at: SESSION_NOW_S - 100 }),
    steps: [{ ...getStep([fail(400, { code: 400, msg: 'x' })]), during: { set: stored({ refresh_token: 'renova-da-outra-aba', access_token: 'acesso-da-outra-aba', expires_at: SESSION_NOW_S + 3000 }) } }],
  });
  add('guarda:recusa-e-outra-aba-gravou-vencida', {
    stored: stored({ expires_at: SESSION_NOW_S - 100 }),
    steps: [{ ...getStep([fail(400, { code: 400, msg: 'x' })]), during: { set: stored({ refresh_token: 'renova-da-outra-aba', access_token: 'acesso-da-outra-aba', expires_at: SESSION_NOW_S - 50 }) } }],
  });
  add('guarda:recusa-e-outra-aba-saiu', {
    stored: stored({ expires_at: SESSION_NOW_S + 30 }),
    steps: [{ ...getStep([fail(400, { code: 400, msg: 'x' })]), during: { delete: true } }],
  });
  // 7) o retorno do fluxo implícito pela URL
  const base = 'https://site.exemplo.invalid/ficha/';
  const userOk = ok(user());
  const hash = (o) => '#' + Object.entries(o).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join('&');
  const cb = { access_token: 'acesso-da-url', expires_in: '3600', refresh_token: 'renova-da-url', token_type: 'bearer' };
  const urls = {
    'completa': { href: base + hash(cb), responses: [userOk] },
    'com-expires_at': { href: base + hash({ ...cb, expires_at: String(SESSION_NOW_S + 3000) }), responses: [userOk] },
    'com-provider': { href: base + hash({ ...cb, provider_token: 'pt', provider_refresh_token: 'prt' }), responses: [userOk] },
    'recuperacao': { href: base + hash({ ...cb, type: 'recovery' }), responses: [userOk] },
    'na-consulta': { href: base + '?' + hash(cb).slice(1), responses: [userOk] },
    'consulta-vence-hash': { href: base + '?access_token=da-consulta&expires_in=100&refresh_token=rc&token_type=bearer' + hash({ ...cb, access_token: 'do-hash' }), responses: [userOk] },
    'user-com-chave-user': { href: base + hash(cb), responses: [ok({ user: user() })] },
    'user-recusado': { href: base + hash(cb), responses: [fail(401, { code: 401, msg: 'jwt invalido' })] },
    'user-rede': { href: base + hash(cb), responses: [network] },
    'user-502': { href: base + hash(cb), responses: [html(502)] },
    'sem-access_token': { href: base + hash({ expires_in: '3600', refresh_token: 'r', token_type: 'bearer', type: 'x', error_x: 'y' }) + '&access_token=', responses: [userOk] },
    'sem-refresh_token': { href: base + hash({ access_token: 'a', expires_in: '3600', token_type: 'bearer' }), responses: [userOk] },
    'sem-expires_in': { href: base + hash({ access_token: 'a', refresh_token: 'r', token_type: 'bearer' }), responses: [userOk] },
    'sem-token_type': { href: base + hash({ access_token: 'a', refresh_token: 'r', expires_in: '3600' }), responses: [userOk] },
    'erro-na-url': { href: base + hash({ error: 'access_denied', error_code: 'otp_expired', error_description: 'Email link is invalid or has expired' }), responses: [userOk] },
    'erro-sem-descricao': { href: base + hash({ error: 'x' }), responses: [userOk] },
    'erro-e-token': { href: base + hash({ ...cb, error: 'x' }), responses: [userOk] },
    'expires_in-lixo': { href: base + hash({ ...cb, expires_in: 'logo' }), responses: [userOk] },
    'expires_in-fracao': { href: base + hash({ ...cb, expires_in: '3600.7' }), responses: [userOk] },
    'expires_at-lixo': { href: base + hash({ ...cb, expires_at: 'logo' }), responses: [userOk] },
    'codigo-pkce': { href: base + '?code=abc', responses: [userOk] },
    'sem-nada': { href: base, responses: [userOk] },
    'hash-vazio': { href: base + '#', responses: [userOk] },
    'hash-com-rota': { href: base + '#/rota/dentro', responses: [userOk] },
    'texto-na-hash': { href: base + '#access_token', responses: [userOk] },
    'token-vazio': { href: base + '#access_token=&expires_in=3600&refresh_token=r&token_type=bearer', responses: [userOk] },
  };
  for (const [n, u] of Object.entries(urls)) {
    add(`url:${n}`, { steps: [{ op: 'url', href: u.href, responses: u.responses }] });
    add(`url:${n}:com-sessao-guardada`, { stored: stored(), steps: [{ op: 'url', href: u.href, responses: u.responses }] });
  }
  const esc = (extra) => base + '#' + extra;
  add('url:escapes', { steps: [{ op: 'url', href: esc('access_token=a%2Bb+c%20d%C3%A7&expires_in=3600&refresh_token=r%3D1&token_type=bearer&provider_token=p%2Fq+r'), responses: [userOk] }] });
  add('url:escape-quebrado', { steps: [{ op: 'url', href: esc('access_token=a%zz%4&expires_in=3600&refresh_token=r%&token_type=bearer'), responses: [userOk] }] });
  add('url:chave-repetida', { steps: [{ op: 'url', href: esc('access_token=um&access_token=dois&expires_in=3600&refresh_token=r&token_type=bearer'), responses: [userOk] }] });
  add('url:expires_in-com-lixo-depois', { steps: [{ op: 'url', href: esc('access_token=a&expires_in=3600abc&refresh_token=r&token_type=bearer'), responses: [userOk] }] });
  add('url:expires_in-negativo', { steps: [{ op: 'url', href: esc('access_token=a&expires_in=-5&refresh_token=r&token_type=bearer'), responses: [userOk] }] });
  add('url:expires_in-espaco', { steps: [{ op: 'url', href: esc('access_token=a&expires_in=%203600&refresh_token=r&token_type=bearer'), responses: [userOk] }] });
  const ok4 = 'access_token=a&expires_in=3600&refresh_token=r&token_type=bearer';
  add('url:expires_at-vazio', { steps: [{ op: 'url', href: esc(`${ok4}&expires_at=`), responses: [userOk] }] });
  add('url:expires_at-vazio:com-sessao-guardada', { stored: stored(), steps: [{ op: 'url', href: esc(`${ok4}&expires_at=`), responses: [userOk] }] });
  add('url:expires_at-zero', { steps: [{ op: 'url', href: esc(`${ok4}&expires_at=0`), responses: [userOk] }] });
  add('url:expires_at-espaco', { steps: [{ op: 'url', href: esc(`${ok4}&expires_at=%20`), responses: [userOk] }] });
  add('url:depois-de-renovar', { stored: stored({ expires_at: SESSION_NOW_S + 10 }), steps: [{ op: 'url', href: base + hash(cb), responses: [userOk, ok(tokenBody())] }] });
  // 8) sair
  const out = {
    '200': { status: 200, text: '' },
    '204': { status: 204 },
    '401': fail(401, { code: 401, msg: 'x' }),
    '403': fail(403, { code: 403, error_code: 'session_not_found', msg: 'x' }),
    '404': fail(404, { msg: 'x' }),
    '422': fail(422, { msg: 'x' }),
    '429': fail(429, { msg: 'x' }),
    '500': fail(500, { msg: 'x' }),
    '502': html(502),
    'rede': network,
  };
  for (const [n, r] of Object.entries(out)) {
    add(`sair:${n}`, { stored: stored(), extraStorage: { 'sb-abcd-auth-token-user': '{"user":null}', 'outra': 'x' }, steps: [{ op: 'signOut', responses: [r] }] });
  }
  const newApi = { 'x-supabase-api-version': '2024-01-01' };
  add('sair:400-sessao-nao-achada-error_code', { stored: stored(), steps: [{ op: 'signOut', responses: [fail(400, { code: 400, error_code: 'session_not_found', msg: 'x' })] }] });
  add('sair:400-sessao-nao-achada-code-sem-cabecalho', { stored: stored(), steps: [{ op: 'signOut', responses: [fail(400, { code: 'session_not_found', msg: 'x' })] }] });
  add('sair:400-sessao-nao-achada-code-com-cabecalho', { stored: stored(), steps: [{ op: 'signOut', responses: [{ ...fail(400, { code: 'session_not_found', msg: 'x' }), headers: newApi }] }] });
  add('sair:400-sessao-nao-achada-code-numero-com-cabecalho', { stored: stored(), steps: [{ op: 'signOut', responses: [{ ...fail(400, { code: 400, error_code: 'session_not_found', msg: 'x' }), headers: newApi }] }] });
  add('sair:400-outro-codigo', { stored: stored(), steps: [{ op: 'signOut', responses: [{ ...fail(400, { code: 'bad_jwt', error_code: 'session_not_found_x', msg: 'x' }), headers: newApi }] }] });
  // a versão da API do cabeçalho só vale como data AAAA-MM-DD inteira (parseResponseAPIVersion); o resto não conta
  for (const v of ['2024-01-01', '2030-06-15', '2023-12-31', '1999-12-31', 'abc', '2025-13-01', '2025-00-10', '2025-01-32', '2025-01-00', '2025-1-1', '2025-01-01T00', '2025-01-01 ', '3025-01-01', '2024-01-0a', '']) {
    add(`sair:versao-da-api:${v || 'vazia'}`, { stored: stored(), steps: [{ op: 'signOut', responses: [{ ...fail(400, { code: 'session_not_found', error_code: 'outro', msg: 'x' }), headers: { 'x-supabase-api-version': v } }] }] });
  }
  // entrar por link no e-mail (R41): o pedido do link, as respostas, e o retorno do link na página
  const otp = (responses, extra = {}) => ({ op: 'otp', email: 'jogador@exemplo.invalid', redirectTo: 'https://site.exemplo.invalid/entrar', responses, ...extra });
  const lk = (status, code, msg) => fail(status, { code: status, error_code: code, msg });
  const linkReplies = {
    'enviado': ok({}),
    'enviado-com-corpo': ok({ message_id: 'abc' }),
    'enviado-lista': ok([]),
    'enviado-sem-conteudo': { status: 204 },
    'limite-por-endereco': lk(429, 'over_email_send_rate_limit', 'For security purposes, you can only request this after 52 seconds.'),
    'limite-por-endereco-60': lk(429, 'over_email_send_rate_limit', 'For security purposes, you can only request this after 60 seconds.'),
    'limite-do-projeto': lk(429, 'over_email_send_rate_limit', 'email rate limit exceeded'),
    'limite-sem-codigo': fail(429, { msg: 'email rate limit exceeded' }),
    'endereco-invalido': lk(400, 'email_address_invalid', 'Email address "x" is invalid'),
    'endereco-nao-autorizado': lk(400, 'email_address_not_authorized', 'Email address "x@exemplo.invalid" cannot be used as it is not authorized'),
    'formato-invalido': lk(400, 'validation_failed', 'Unable to validate email address: invalid format'),
    'conta-nao-existe': lk(422, 'otp_disabled', 'Signups not allowed for otp'),
    'usuario-nao-achado': lk(404, 'user_not_found', 'User not found'),
    'servidor-500': lk(500, 'unexpected_failure', 'Error sending magic link email'),
    'servidor-502-html': html(502),
    'msg-e-message': fail(400, { msg: 'da msg', message: 'da message' }),
    'sem-codigo-conta-nao-existe': fail(404, { msg: 'User not found' }),
    'api-nova-code-texto': { status: 429, json: { code: 'over_email_send_rate_limit', error_code: 'outro', msg: 'email rate limit exceeded' }, headers: { 'x-supabase-api-version': '2024-01-01' } },
    'api-velha-code-texto': { status: 429, json: { code: 'over_email_send_rate_limit', error_code: 'outro', msg: 'email rate limit exceeded' }, headers: { 'x-supabase-api-version': '2023-12-31' } },
    'so-message': fail(400, { message: 'texto de message' }),
    'so-error-description': fail(400, { error: 'e', error_description: 'descrição' }),
    'so-error': fail(400, { error: 'só error' }),
    'corpo-lista': fail(400, [1]),
    'corpo-texto-json': fail(400, 'x'),
    'servidor-503': lk(503, 'unexpected_failure', 'indisponível'),
    'rede': network,
    'corpo-texto': { status: 200, text: 'isto não é json' },
    'recusa-sem-json': { status: 400, text: 'Bad Request' },
  };
  for (const [n, r] of Object.entries(linkReplies)) {
    add(`link:pedir:${n}`, { stored: stored(), steps: [otp([r])] });
  }
  add('link:pedir:sem-retorno', { steps: [otp([ok({})], { redirectTo: undefined })] });
  add('link:pedir:retorno-vazio', { steps: [otp([ok({})], { redirectTo: '' })] });
  add('link:pedir:retorno-com-texto', { steps: [otp([ok({})], { redirectTo: 'https://s.exemplo.invalid/ç ã?x=ü+ß#h' })] });
  add('link:pedir:e-mail-com-texto', { steps: [otp([ok({})], { email: ' Ç"\\+x@Exemplo.invalid ' })] });
  add('link:pedir:nao-mexe-na-sessao', { stored: stored(), steps: [otp([ok({})]), getStep([])] });
  const linkHash = (extra = '', over = {}) => esc(`access_token=acesso-do-link&expires_in=3600&refresh_token=renova-do-link&token_type=bearer&type=magiclink${extra}`);
  add('link:volta:magiclink', { steps: [{ op: 'url', href: linkHash(), responses: [userOk] }] });
  add('link:volta:magiclink-com-expires_at', { steps: [{ op: 'url', href: linkHash(`&expires_at=${SESSION_NOW_S + 3600}`), responses: [userOk] }] });
  add('link:volta:por-cima-da-guardada', { stored: stored(), steps: [{ op: 'url', href: linkHash(), responses: [userOk] }] });
  add('link:volta:usuario-recusado', { steps: [{ op: 'url', href: linkHash(), responses: [fail(401, { code: 401, error_code: 'bad_jwt', msg: 'invalid JWT' })] }] });
  add('link:volta:usuario-recusado-guardada', { stored: stored(), steps: [{ op: 'url', href: linkHash(), responses: [fail(401, { code: 401, error_code: 'bad_jwt', msg: 'invalid JWT' })] }] });
  add('link:volta:rede-caida', { steps: [{ op: 'url', href: linkHash(), responses: [network] }] });
  add('link:volta:sem-access_token', { steps: [{ op: 'url', href: esc('expires_in=3600&refresh_token=r&token_type=bearer&type=magiclink'), responses: [] }] });
  add('link:volta:sem-refresh_token', { steps: [{ op: 'url', href: esc('access_token=a&expires_in=3600&token_type=bearer&type=magiclink'), responses: [] }] });
  add('link:volta:expires_in-estranho', { steps: [{ op: 'url', href: esc('access_token=a&expires_in=abc&refresh_token=r&token_type=bearer&type=magiclink'), responses: [userOk] }] });
  add('link:volta:expires_in-negativo', { steps: [{ op: 'url', href: esc('access_token=a&expires_in=-5&refresh_token=r&token_type=bearer&type=magiclink'), responses: [userOk] }] });
  add('link:volta:erro-link-vencido', { steps: [{ op: 'url', href: esc('error=access_denied&error_code=otp_expired&error_description=Email+link+is+invalid+or+has+expired'), responses: [] }] });
  add('link:volta:erro-link-vencido-guardada', { stored: stored(), steps: [{ op: 'url', href: esc('error=access_denied&error_code=otp_expired&error_description=Email+link+is+invalid+or+has+expired'), responses: [] }] });
  add('link:volta:erro-sem-descricao', { steps: [{ op: 'url', href: esc('error=server_error&error_code=unexpected_failure'), responses: [] }] });
  add('link:volta:erro-com-hash-e-consulta', { steps: [{ op: 'url', href: `https://site.exemplo.invalid/entrar?error=access_denied&error_description=x#access_token=a&expires_in=3600&refresh_token=r&token_type=bearer`, responses: [userOk] }] });
  add('link:volta:json-do-usuario-quebrado', { steps: [{ op: 'url', href: linkHash(), responses: [{ status: 200, text: 'x' }] }] });
  // criar a conta (tarefa 134): o pedido, a sessão que vem com a confirmação desligada, o usuário que vem com ela
  // ligada (e o de mentira, sem identidades, do e-mail já cadastrado) e as recusas
  const signUp = (responses, extra = {}) => ({ op: 'signUp', email: 'nova@exemplo.invalid', password: 'senha-de-teste-1', nome: 'Nova Pessoa', redirectTo: 'https://site.exemplo.invalid/entrar/', responses, ...extra });
  const identity = { identity_id: '00000000-0000-4000-8000-0000000000a1', id: '00000000-0000-4000-8000-000000000002', user_id: '00000000-0000-4000-8000-000000000002', provider: 'email', email: 'nova@exemplo.invalid' };
  const newUser = (extra = {}) => user({ id: '00000000-0000-4000-8000-000000000002', email: 'nova@exemplo.invalid', user_metadata: { nome: 'Nova Pessoa', email: 'nova@exemplo.invalid', email_verified: false }, identities: [identity], ...extra });
  const pending = newUser({ email_confirmed_at: null, confirmation_sent_at: '2026-12-20T00:00:00.000000Z' });
  const fake = newUser({ email_confirmed_at: null, identities: [], user_metadata: {} });
  const signUpReplies = {
    'com-sessao': ok(tokenBody({ user: newUser() })),
    'com-sessao-sem-expires_at': ok(tokenBody({ user: newUser() }, ['expires_at'])),
    'com-sessao-e-campos-a-mais': ok(tokenBody({ user: newUser(), weak_password: null, provider_token: null })),
    'sem-sessao': ok(pending),
    'sem-sessao-com-user': ok({ user: pending, session: null }),
    'sem-sessao-sem-refresh_token': ok(tokenBody({ user: pending }, ['refresh_token'])),
    'sem-sessao-access_token-vazio': ok(tokenBody({ user: pending, access_token: '' })),
    'ja-cadastrado-confirmacao-ligada': ok(fake),
    'ja-cadastrado-confirmacao-desligada': lk(422, 'user_already_exists', 'User already registered'),
    'e-mail-existe': lk(422, 'email_exists', 'Email address already registered by another user'),
    'ja-cadastrado-sem-codigo': fail(422, { msg: 'User already registered' }),
    'senha-fraca': { ...fail(422, { code: 'weak_password', message: 'Password should be at least 6 characters.', weak_password: { reasons: ['length'] } }), headers: newApi },
    'senha-fraca-api-velha': fail(422, { code: 422, error_code: 'weak_password', msg: 'Password should be at least 6 characters.', weak_password: { reasons: ['length'] } }),
    'senha-fraca-sem-codigo': fail(422, { msg: 'Password should be at least 6 characters' }),
    'senha-fraca-formato-antigo': fail(422, { msg: 'Password should be at least 6 characters', weak_password: { reasons: ['length'] } }),
    'senha-fraca-motivos-vazios': fail(422, { msg: 'Password should be at least 6 characters', weak_password: { reasons: [] } }),
    'senha-fraca-motivo-numero': fail(422, { msg: 'Password should be at least 6 characters', weak_password: { reasons: ['length', 3] } }),
    'senha-fraca-codigo-sem-motivos': lk(422, 'weak_password', 'Password is known to be weak and easy to guess, please choose a different one.'),
    'codigo-outro': lk(400, 'outro', 'x'),
    'limite-por-hora': lk(429, 'over_email_send_rate_limit', 'email rate limit exceeded'),
    'limite-de-pedidos': lk(429, 'over_request_rate_limit', 'Request rate limit reached'),
    'limite-sem-codigo': fail(429, { msg: 'email rate limit exceeded' }),
    'cadastro-desligado': lk(422, 'signup_disabled', 'Signups not allowed for this instance'),
    'provedor-desligado': lk(422, 'email_provider_disabled', 'Email signups are disabled'),
    'endereco-invalido': lk(400, 'email_address_invalid', 'Email address "x" is invalid'),
    'formato-invalido': lk(400, 'validation_failed', 'Unable to validate email address: invalid format'),
    'servidor-500': lk(500, 'unexpected_failure', 'Error sending confirmation email'),
    'servidor-502-html': html(502),
    'rede': network,
    'corpo-texto': { status: 200, text: 'isto não é json' },
    'recusa-sem-json': { status: 400, text: 'Bad Request' },
    'corpo-objeto-vazio': ok({}),
    'corpo-lista': ok([]),
    'corpo-numero': ok(5),
    'usuario-id-numero': ok({ id: 7, email: 'nova@exemplo.invalid' }),
    'usuario-nulo-com-id': ok({ user: null, id: 'abc' }),
  };
  for (const [n, r] of Object.entries(signUpReplies)) {
    add(`cadastro:${n}`, { steps: [signUp([r])] });
  }
  add('cadastro:com-sessao-por-cima-da-guardada', { stored: stored(), steps: [signUp([ok(tokenBody({ user: newUser() }))]), getStep([])] });
  add('cadastro:sem-sessao-nao-mexe-na-guardada', { stored: stored(), steps: [signUp([ok(pending)]), getStep([])] });
  add('cadastro:recusa-nao-mexe-na-guardada', { stored: stored(), steps: [signUp([lk(422, 'weak_password', 'Password should be at least 6 characters.')]), getStep([])] });
  add('cadastro:com-sessao-e-depois-a-sessao', { steps: [signUp([ok(tokenBody({ user: newUser() }))]), getStep([])] });
  add('cadastro:sem-retorno', { steps: [signUp([ok(pending)], { redirectTo: undefined })] });
  add('cadastro:retorno-vazio', { steps: [signUp([ok(pending)], { redirectTo: '' })] });
  add('cadastro:retorno-com-texto', { steps: [signUp([ok(pending)], { redirectTo: 'https://s.exemplo.invalid/ç ã?x=ü+ß#h' })] });
  add('cadastro:texto-nos-campos', { steps: [signUp([ok(pending)], { email: ' Ç"\\+x@Exemplo.invalid ', password: 'sê\\"nha\u2028 ', nome: '  Zé "Ninguém" \\ <b> ' })] });
  add('cadastro:nome-vazio', { steps: [signUp([ok(pending)], { nome: '' })] });
  add('sair:sem-sessao', { stored: null, steps: [{ op: 'signOut', responses: [] }] });
  add('sair:sessao-invalida', { stored: '5', steps: [{ op: 'signOut', responses: [] }] });
  add('sair:perto-do-vencimento', { stored: stored({ expires_at: SESSION_NOW_S + 10 }), steps: [{ op: 'signOut', responses: [ok(tokenBody()), { status: 204 }] }] });
  add('sair:vencida-e-recusada', { stored: stored({ expires_at: SESSION_NOW_S - 100 }), steps: [{ op: 'signOut', responses: [fail(400, { code: 400, msg: 'x' }), { status: 204 }] }] });
  add('sair:duas-vezes', { stored: stored(), steps: [{ op: 'signOut', responses: [{ status: 204 }] }, { op: 'signOut', responses: [] }, { op: 'getSession', responses: [] }] });

  // 9) rodar tudo no auth-js
  const cases = [];
  const threw = [];
  for (const sc of scenarios) {
    const r = await runScenario(authJs, sc);
    if (r.threw) { threw.push(`${sc.name}: ${r.threw}`); continue; }
    cases.push({
      name: sc.name,
      stored: sc.stored === undefined ? null : sc.stored,
      extraStorage: sc.extraStorage ?? {},
      ...(r.out.some((o) => /Unexpected (token|end)|is not valid JSON|JSON input/.test(o.otpError?.message ?? o.signUpError?.message ?? '')) ? { opaqueMessage: true } : {}),
      steps: sc.steps.map((s, i) => ({
        op: s.op, ...(s.now !== undefined ? { now: s.now } : {}), ...(s.href ? { href: s.href } : {}),
        ...(s.email !== undefined ? { email: s.email } : {}), ...(s.redirectTo !== undefined ? { redirectTo: s.redirectTo } : {}),
        ...(s.password !== undefined ? { password: s.password } : {}), ...(s.nome !== undefined ? { nome: s.nome } : {}),
        responses: s.responses ?? [], ...(s.during ? { during: s.during } : {}),
        out: r.out[i],
      })),
    });
  }

  // 10) a chave do armazenamento, pelo supabase-js
  const keys = [];
  for (const url of ['https://abcd.exemplo.invalid', 'https://abcd.exemplo.invalid/', 'https://xyzxyzxyz.exemplo.invalid', 'http://localhost:54321', 'https://a.b.c.d.exemplo.invalid',
    'https://meu-projeto.exemplo.invalid:8443/base', 'http://127.0.0.1:54321', 'https://UPPER.exemplo.invalid', 'https://abcd.exemplo.invalid/rest/v1']) {
    try {
      const c = supabaseJs.createClient(url, 'sb_publishable_exemplo-de-teste', { auth: { persistSession: false, autoRefreshToken: false, detectSessionInUrl: false } });
      keys.push({ url, key: c.storageKey });
    } catch (e) { threw.push(`chave ${url}: ${e.message}`); }
  }
  return { cases, keys, threw };
}
