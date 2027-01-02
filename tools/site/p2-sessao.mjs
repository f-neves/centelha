// A sessão falsa da Prova 2 (tarefa 070): as peças para provar as páginas que
// pedem login sem segredo, sem conta real e sem pedido para fora da máquina.
//
//   node tools/site/p2-sessao.mjs --autoteste
//
// - `startFakeAuth`: um servidor de contas falso em `http://127.0.0.1:<porta>`
//   (o `Config` do `centelha-supabase` aceita `http://` só para `127.0.0.1` e
//   `localhost`), que responde só o que o cliente do site pede (`/auth/v1/user`,
//   `/auth/v1/token` (renovação e senha), `PUT /auth/v1/user`, `/auth/v1/logout`, `/auth/v1/otp`,
//   `/auth/v1/verify`, `/auth/v1/signup` e o preflight) e anota
//   todo o resto como pedido inesperado;
// - `fakeMetaTransform`: o servidor da prova põe (ou troca) os dois `<meta>` da
//   configuração no HTML que serve, apontando para o servidor falso; o `dist/`
//   não muda e o build do CI fica sem endereço de produção;
// - `sessionScript`: o script que grava a sessão no `localStorage` antes do
//   primeiro script da página, uma vez por contexto, com o vencimento contado
//   pelo relógio da própria página;
// - `guardNetwork`: qualquer pedido da aba para um host que não seja
//   `127.0.0.1` vira problema da página;
// - `markedPages` e `checkMarked`: a página que o gerador marca com
//   `<meta name="centelha-exige-login">` precisa das duas entradas na fila,
//   `[sem sessão]` e `[com sessão]` (a regra da tarefa 069: nada passa calado).
//
// As entradas e as conferências de tela ficam com quem faz cada página (a F1,
// tarefa 081, e as seguintes); este módulo só dá as peças.

import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { runInNewContext } from 'node:vm';
import { fileURLToPath } from 'node:url';

/** Os nomes dos dois `<meta>` que o gerador grava (`SUPABASE_META_*` em centelha-web). */
export const META_URL = 'centelha-supabase-url';
export const META_ANON = 'centelha-supabase-anon';
/** A chave anônima de mentira: o servidor falso confere que ela chegou. */
export const FAKE_ANON = 'p2-chave-falsa';
/** A marca das páginas que pedem login. */
export const LOGIN_MARK = 'centelha-exige-login';
/** As duas entradas que toda página marcada precisa ter. */
export const LOGIN_VIEWERS = ['sem sessão', 'com sessão'];
/**
 * A barra da conta (F1, tarefa 081): o link `[data-conta="barra"]`, com o
 * rótulo em `.auth-label` ("Entrar", ou "Sair · nome" com sessão) e o atributo
 * `data-sessao` só com sessão.
 */
export const BAR_SELECTOR = '[data-conta="barra"]';
/** Lê a barra na página: `{ label, sessao }`, ou `null` sem barra. */
export const BAR_READ = `(() => { const a = document.querySelector('${BAR_SELECTOR}'); if (!a) return null; return { label: (a.querySelector('.auth-label')?.textContent ?? '').trim(), sessao: a.hasAttribute('data-sessao') }; })()`;
/** O "Minha Conta" do menu está à vista? (tarefa 106: só com sessão). `null` quando a página não tem o link. */
export const ACCOUNT_LINK_SHOWN = "(() => { const a = document.getElementById('conta-link'); return a ? !a.hidden : null; })()";
/** O cabeçalho que pede a página sem os `<meta>` (a entrada sem configuração). */
export const NO_CONFIG_HEADER = 'x-p2-sem-config';

/**
 * A chave do `localStorage` da sessão, pela regra do `storage_key` do
 * `centelha-supabase` (`sb-<primeira parte do host>-auth-token`).
 */
export function storageKeyFor(url) {
  const rest = url.includes('://') ? url.slice(url.indexOf('://') + 3) : url;
  const authority = rest.split(/[/?#]/)[0];
  const at = authority.lastIndexOf('@');
  let host = at >= 0 ? authority.slice(at + 1) : authority;
  if (!host.startsWith('[')) host = host.split(':')[0];
  return `sb-${host.toLowerCase().split('.')[0]}-auth-token`;
}

/** O código do e-mail que o servidor falso aceita. */
export const FAKE_CODE = '123456';

/** A senha que o servidor falso aceita para qualquer e-mail (de mentira, só da prova). */
export const FAKE_PASSWORD = 'senha-da-prova';

/**
 * Um usuário de mentira: `id` fixo, e-mail num domínio reservado (nunca
 * entrega). A barra mostra `user_metadata.nome` e, sem ele, o e-mail antes do
 * `@` (F1): `fakeUser(null)` faz o usuário sem nome.
 */
export function fakeUser(name = 'Ana', email = 'p2@exemplo.invalid') {
  return {
    id: '00000000-0000-4000-8000-000000000070',
    aud: 'authenticated',
    role: 'authenticated',
    email,
    user_metadata: name === null ? {} : { nome: name },
    app_metadata: { provider: 'email', providers: ['email'] },
  };
}

/** O rótulo que a barra deve mostrar para o usuário (F1). */
export function expectedBarLabel(user) {
  return `Sair · ${user.user_metadata?.nome || user.email.split('@')[0]}`;
}

/**
 * O servidor de contas falso. Os tokens se registram antes (`register`), cada
 * um com o seu cenário, e as abas em paralelo não se misturam. Devolve o
 * endereço, o registro, a lista dos pedidos e o fechamento.
 *
 * Cenários de um token: `refresh` ('aceita' | 'recusa' | 'rede'), `user`.
 * O `otp` responde 429 ao e-mail com `+429` (o limite do e-mail embutido) e
 * 200 aos outros. O `verify` (o código do e-mail) aceita só `FAKE_CODE`, com
 * `type: "email"`, e devolve uma sessão nova do e-mail; outro código é `otp_expired`.
 * A senha (`grant_type=password`) aceita só `FAKE_PASSWORD`, e a errada é `invalid_credentials`;
 * o `PUT /auth/v1/user` com token conhecido aceita senha de 6 ou mais (a curta é `weak_password`).
 * O `signup` (criar conta, tarefa 134) escolhe pela marca do e-mail: sem marca, a confirmação de e-mail está
 * desligada e vem a sessão, com o `data.nome` no `user_metadata`; `+confirma` é a confirmação ligada (só o
 * usuário); `+existe` é o e-mail já cadastrado com ela ligada (o usuário sem identidades); `+existe-422` é o
 * mesmo com ela desligada (`user_already_exists`); `+429` é o limite por hora. A senha com `fraca` é
 * `weak_password`.
 */
export async function startFakeAuth() {
  const tokens = new Map();
  const refreshTokens = new Map();
  const requests = [];
  const unexpected = [];
  // As rotas que cada página acrescenta (`route`): a tabela, a função e o arquivo que a página pede.
  const routes = [];
  // O `profiles.config` de cada conta (tarefa 105): o `account.js` o lê em toda página com sessão, e a página
  // `configuracoes/` o lê e grava. Sem nada guardado, a linha vem com `config: null`.
  const configs = new Map();
  // A espera da leitura do `config` de cada conta, em ms (a leitura lenta da tarefa 121).
  const configDelay = new Map();
  // As contas cuja leitura do `config` responde 500 (tarefa 123).
  const configFail = new Set();
  // A espera de cada `PATCH` do `config` de uma conta, em ms, na ordem em que chegam; o valor é gravado depois dela
  // (tarefa 123: o primeiro lento chega depois do segundo).
  const patchDelays = new Map();
  // O que a conta guardou, e quando cada `PATCH` começou e terminou, para a prova ver se dois se cruzaram.
  const patchLog = [];
  let seq = 0;
  const register = (scenario = {}) => {
    const n = ++seq;
    const access = `p2-acesso-${n}`;
    const refresh = `p2-renova-${n}`;
    const s = { refresh: 'aceita', user: fakeUser(), ...scenario, access, refreshToken: refresh };
    tokens.set(access, s);
    refreshTokens.set(refresh, s);
    return s;
  };
  const json = (res, status, body, origin) => {
    res.writeHead(status, { 'content-type': 'application/json', ...cors(origin) });
    res.end(body === undefined ? '' : JSON.stringify(body));
  };
  const server = createServer(async (req, res) => {
    const url = new URL(req.url, 'http://127.0.0.1');
    const origin = req.headers.origin ?? '*';
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const bytes = Buffer.concat(chunks);
    const body = bytes.toString('utf8');
    const bearer = (req.headers.authorization ?? '').replace(/^Bearer\s+/i, '');
    const entry = { method: req.method, path: url.pathname, query: Object.fromEntries(url.searchParams), token: bearer || null, body, apikey: req.headers.apikey === FAKE_ANON };
    // os bytes do envio de um arquivo, que o texto estragaria. Fora do que se imprime
    Object.defineProperty(entry, 'bytes', { value: bytes });
    if (req.method === 'OPTIONS') {
      res.writeHead(204, cors(origin)).end();
      return;
    }
    const matching = routes.filter((r) => r.method === req.method && r.test(url.pathname, entry.query)).sort((a, b) => Number(a.last) - Number(b.last));
    const custom = matching[0];
    requests.push(entry);
    // a rota aberta (uma imagem pedida pelo `<img>`) não leva a chave anônima
    if (custom?.open) {
      await answer(res, custom, entry, origin);
      return;
    }
    if (req.headers.apikey !== FAKE_ANON) unexpected.push(`${req.method} ${url.pathname} sem a chave anônima de mentira`);
    const route = `${req.method} ${url.pathname}`;
    if (route === 'GET /auth/v1/user') {
      const s = tokens.get(bearer);
      if (s) json(res, 200, s.user, origin);
      else json(res, 401, { code: 401, error_code: 'bad_jwt', msg: 'invalid JWT: unable to parse or verify signature, token is unverifiable' }, origin);
      return;
    }
    if (route === 'POST /auth/v1/token' && url.searchParams.get('grant_type') === 'refresh_token') {
      let rt = null;
      try { rt = JSON.parse(body).refresh_token; } catch {}
      const s = refreshTokens.get(rt);
      if (s?.refresh === 'rede') {
        req.socket.destroy();
        return;
      }
      if (!s || s.refresh === 'recusa') {
        json(res, 400, { code: 400, error_code: 'refresh_token_not_found', msg: 'Invalid Refresh Token: Refresh Token Not Found' }, origin);
        return;
      }
      const next = register({ refresh: s.refresh, user: s.user });
      const now = Math.floor(Date.now() / 1000);
      json(res, 200, { access_token: next.access, token_type: 'bearer', expires_in: 3600, expires_at: now + 3600, refresh_token: next.refreshToken, user: s.user }, origin);
      return;
    }
    if (route === 'POST /auth/v1/token' && url.searchParams.get('grant_type') === 'password') {
      let v = {};
      try { v = JSON.parse(body); } catch {}
      if (!v.email || v.password !== FAKE_PASSWORD) {
        json(res, 400, { code: 400, error_code: 'invalid_credentials', msg: 'Invalid login credentials' }, origin);
        return;
      }
      const s = register({ user: fakeUser('Ana', v.email) });
      const now = Math.floor(Date.now() / 1000);
      json(res, 200, { access_token: s.access, token_type: 'bearer', expires_in: 3600, expires_at: now + 3600, refresh_token: s.refreshToken, user: s.user }, origin);
      return;
    }
    if (route === 'PUT /auth/v1/user') {
      const s = tokens.get(bearer);
      let v = {};
      try { v = JSON.parse(body); } catch {}
      if (!s) json(res, 401, { code: 401, error_code: 'bad_jwt', msg: 'invalid JWT: unable to parse or verify signature, token is unverifiable' }, origin);
      else if (typeof v.password !== 'string' || v.password.length < 6) json(res, 422, { code: 422, error_code: 'weak_password', msg: 'Password should be at least 6 characters.' }, origin);
      else json(res, 200, { ...s.user, updated_at: new Date().toISOString() }, origin);
      return;
    }
    if (route === 'POST /auth/v1/logout') {
      res.writeHead(204, cors(origin)).end();
      return;
    }
    if (route === 'POST /auth/v1/verify') {
      let v = {};
      try { v = JSON.parse(body); } catch {}
      if (v.type !== 'email' || v.token !== FAKE_CODE || !v.email) {
        json(res, 403, { code: 403, error_code: 'otp_expired', msg: 'Token has expired or is invalid' }, origin);
        return;
      }
      const s = register({ user: fakeUser('Ana', v.email) });
      const now = Math.floor(Date.now() / 1000);
      json(res, 200, { access_token: s.access, token_type: 'bearer', expires_in: 3600, expires_at: now + 3600, refresh_token: s.refreshToken, user: s.user }, origin);
      return;
    }
    if (route === 'POST /auth/v1/signup') {
      let v = {};
      try { v = JSON.parse(body); } catch {}
      const email = v.email ?? '';
      const nome = v.data?.nome;
      const user = { ...fakeUser(nome ?? null, email), id: '00000000-0000-4000-8000-000000000134', identities: [{ provider: 'email' }] };
      if (email.includes('+429')) json(res, 429, { code: 429, error_code: 'over_email_send_rate_limit', msg: 'email rate limit exceeded' }, origin);
      else if (String(v.password ?? '').includes('fraca')) json(res, 422, { code: 422, error_code: 'weak_password', msg: 'Password should contain at least one character of each: abcdefghijklmnopqrstuvwxyz, 0123456789.', weak_password: { reasons: ['characters'] } }, origin);
      else if (email.includes('+existe-422')) json(res, 422, { code: 422, error_code: 'user_already_exists', msg: 'User already registered' }, origin);
      else if (email.includes('+existe')) json(res, 200, { ...user, user_metadata: {}, identities: [] }, origin);
      else if (email.includes('+confirma')) json(res, 200, { ...user, email_confirmed_at: null, confirmation_sent_at: new Date().toISOString() }, origin);
      else {
        const s = register({ user });
        const now = Math.floor(Date.now() / 1000);
        json(res, 200, { access_token: s.access, token_type: 'bearer', expires_in: 3600, expires_at: now + 3600, refresh_token: s.refreshToken, user }, origin);
      }
      return;
    }
    if (route === 'POST /auth/v1/otp') {
      let email = '';
      try { email = JSON.parse(body).email ?? ''; } catch {}
      if (email.includes('+429')) json(res, 429, { code: 429, error_code: 'over_email_send_rate_limit', msg: 'email rate limit exceeded' }, origin);
      else json(res, 200, {}, origin);
      return;
    }
    // antes das rotas das páginas: as de `profiles` (os nomes da mesa) não são do `config`
    if (url.pathname === '/rest/v1/profiles' && (entry.query.select === 'config' || req.method === 'PATCH')) {
      const s = tokens.get(bearer);
      const id = (entry.query.id ?? '').replace(/^eq\./, '');
      if (!s || s.user.id !== id) {
        json(res, s ? 200 : 401, s ? [] : { code: 'PGRST301', message: 'JWT inválido' }, origin);
        return;
      }
      if (req.method === 'GET' && configFail.has(id)) {
        json(res, 500, { code: 'XX000', details: null, hint: null, message: 'falhou de propósito' }, origin);
        return;
      }
      if (req.method === 'GET') {
        // a leitura lenta (tarefa 121): a resposta sai depois de `configDelay` ms, com o valor de quando chegou o pedido
        const value = configs.has(id) ? configs.get(id) : null;
        const delay = configDelay.get(id) ?? 0;
        if (delay) await new Promise((ok) => setTimeout(ok, delay));
        json(res, 200, [{ config: value }], origin);
        return;
      }
      if (req.method === 'PATCH') {
        const log = { id, start: Date.now(), end: null, body };
        patchLog.push(log);
        const delay = patchDelays.get(id)?.shift() ?? 0;
        if (delay) await new Promise((ok) => setTimeout(ok, delay));
        try { configs.set(id, JSON.parse(body).config); } catch { /* corpo quebrado: nada muda */ }
        log.end = Date.now();
        res.writeHead(204, cors(origin)).end();
        return;
      }
    }
    if (custom) {
      await answer(res, matching, entry, origin);
      return;
    }
    unexpected.push(`pedido inesperado ao servidor de contas: ${req.method} ${url.pathname}${url.search}`);
    json(res, 404, { code: 404, msg: 'p2: rota que o servidor falso não conhece' }, origin);
  });
  // A resposta de uma rota acrescentada: `handle({ entry, session })` devolve `{ status, json }`,
  // `{ status, raw, type }` (bytes, com o tipo), `{ network: true }` (a conexão cai) ou `{ next: true }` (o pedido
  // não é desta rota: responde a seguinte que casa, como a rota que entra antes das outras com `first`).
  const answer = async (res, r, entry, origin) => {
    const list = Array.isArray(r) ? r : [r];
    let out = { next: true };
    for (const route of list) {
      out = await route.handle({ entry, session: tokens.get(entry.token) ?? null });
      if (!out.next) break;
    }
    if (out.next) {
      unexpected.push(`pedido que nenhuma rota quis: ${entry.method} ${entry.path}`);
      out = { status: 404, json: { code: 404, msg: "p2: rota que o servidor falso não conhece" } };
    }
    if (out.network) {
      res.socket.destroy();
      return;
    }
    // a resposta que começa e se corta (o navegador não repete sozinho o pedido que já tem resposta começada,
    // como repete o que a conexão derrubou antes de qualquer byte)
    if (out.truncated) {
      res.writeHead(200, { 'content-type': 'application/json', 'content-length': 1000, ...cors(origin) });
      res.write('{');
      setTimeout(() => res.socket.destroy(), 20);
      return;
    }
    if (out.raw !== undefined) {
      res.writeHead(out.status ?? 200, { 'content-type': out.type ?? 'application/octet-stream', ...cors(origin) });
      res.end(out.raw);
      return;
    }
    json(res, out.status ?? 200, out.json, origin);
  };
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const { port } = server.address();
  const origin = `http://127.0.0.1:${port}`;
  return {
    url: origin,
    register,
    /** O `profiles.config` guardado de cada conta, pelo `id` (tarefa 105). */
    configs,
    /** A espera da leitura do `config` de cada conta, pelo `id`, em ms (tarefa 121). */
    configDelay,
    /** As contas cuja leitura do `config` responde 500 (tarefa 123). */
    configFail,
    /** A espera de cada `PATCH` do `config`, pelo `id`, na ordem em que chegam (tarefa 123). */
    patchDelays,
    /** Cada `PATCH` do `config`: `{ id, start, end, body }` (tarefa 123). */
    patchLog,
    /**
     * Acrescenta uma rota: `method`, `test(caminho)` e `handle({ entry, session })` (a sessão do token, ou
     * `null`). `open`: aceita o pedido sem a chave anônima (o `<img>` não manda cabeçalho). `first`: a rota entra
     * antes das que já existem (e devolve `{ next: true }` para o pedido que não for dela). `last`: a rota geral, que só
     * responde o que nenhuma outra quis, em qualquer ordem que as provas as registrem.
     */
    route: (method, test, handle, { open = false, first = false, last = false } = {}) => routes[first ? "unshift" : "push"]({ method, test, handle, open, last }),
    /** A sessão de um token de acesso registrado, ou `null` (o canal de tempo real confere o token da entrada). */
    sessionOf: (token) => tokens.get(token) ?? null,
    /** Liga um tratador ao `upgrade` do servidor (o WebSocket do canal de tempo real, tarefa 136). */
    onUpgrade: (handler) => server.on('upgrade', handler),
    requests,
    unexpected,
    /** Os pedidos de um token (os do `otp` e do retorno não têm token: filtre por `path`). */
    requestsFor: (token) => requests.filter((r) => r.token === token),
    close: () => new Promise((ok) => { server.close(ok); server.closeAllConnections(); }),
  };
}

function cors(origin) {
  return {
    'access-control-allow-origin': origin,
    'access-control-allow-methods': 'GET, POST, PUT, PATCH, DELETE, OPTIONS',
    'access-control-allow-headers': 'authorization, apikey, content-type, x-client-info, x-supabase-api-version, prefer, accept-profile, content-profile, x-upsert',
    'access-control-max-age': '600',
    vary: 'Origin',
  };
}

/**
 * O transformador do HTML para o `serve` do `cdp.mjs`: põe os dois `<meta>`
 * apontando para `authUrl` (troca os que houver, como no `dist` da prévia,
 * montado com a configuração real). Com o cabeçalho `NO_CONFIG_HEADER`, tira
 * os dois: a página sem cliente.
 */
export function fakeMetaTransform(authUrl, anon = FAKE_ANON) {
  return (html, headers = {}) => {
    const clean = html.replace(new RegExp(`<meta name="(?:${META_URL}|${META_ANON})" content="[^"]*">\\s*`, 'g'), '');
    if (headers[NO_CONFIG_HEADER]) return clean;
    const metas = `<meta name="${META_URL}" content="${authUrl}"><meta name="${META_ANON}" content="${anon}">`;
    return clean.includes('</head>') ? clean.replace('</head>', `${metas}</head>`) : clean;
  };
}

/**
 * O script que grava a sessão antes do primeiro script da página
 * (`Page.addScriptToEvaluateOnNewDocument`). Grava **uma vez por contexto**
 * (uma marca no `localStorage`, que é do contexto e da origem): um "Sair"
 * seguido de recarga ou de outra aba não ressuscita a sessão. O vencimento sai
 * do relógio da página.
 *
 * `kind`: 'valida' (vence em 1 hora), 'margem' (em 60 s, dentro dos 90 s em que
 * o cliente já renova), 'vencida' (há 10 s), 'invalida' (objeto sem os campos:
 * o cliente apaga) e 'quebrada' (JSON quebrado: o cliente não mexe).
 */
export function sessionScript({ key, scenario, kind = 'valida' }) {
  const offset = { valida: 3600, margem: 60, vencida: -10 }[kind];
  const value = kind === 'invalida'
    ? JSON.stringify(JSON.stringify({ p2: 'sem os campos' }))
    : kind === 'quebrada'
      ? JSON.stringify('{"access_token":')
      : `JSON.stringify({ access_token: ${JSON.stringify(scenario.access)}, token_type: 'bearer', expires_in: 3600, expires_at: Math.floor(Date.now() / 1000) + ${offset}, refresh_token: ${JSON.stringify(scenario.refreshToken)}, user: ${JSON.stringify(scenario.user)} })`;
  if (offset === undefined && kind !== 'invalida' && kind !== 'quebrada') throw new Error(`sessionScript: tipo desconhecido ${kind}`);
  return `(() => { try { if (localStorage.getItem('p2:sessao-gravada') !== null) return; localStorage.setItem('p2:sessao-gravada', '1'); localStorage.setItem(${JSON.stringify(key)}, ${value}); } catch {} })();`;
}

/** O pedido sai da máquina: um host que não seja `127.0.0.1` (dados, blob e about ficam). */
export function isOutside(url) {
  let u;
  try { u = new URL(url); } catch { return false; }
  if (['data:', 'blob:', 'about:'].includes(u.protocol)) return false;
  return u.hostname !== '127.0.0.1';
}

/**
 * Liga a guarda de rede numa aba: todo pedido para fora, e todo WebSocket para
 * fora, vira `problem(...)`. Só acusa: quem impede é o navegador, aberto com
 * `HOST_RESOLVER_RULES` (nenhum nome de fora resolve). Devolve a função que
 * desliga.
 */
export async function guardNetwork(page, problem) {
  const offs = [
    page.on('Network.requestWillBeSent', (p) => {
      if (isOutside(p.request.url)) problem(`pedido para fora da máquina: ${p.request.method} ${p.request.url}`);
    }),
    page.on('Network.webSocketCreated', (p) => {
      if (isOutside(p.url)) problem(`WebSocket para fora da máquina: ${p.url}`);
    }),
  ];
  await page.send('Network.enable');
  return () => offs.forEach((off) => off());
}

/**
 * O argumento do navegador que faz nenhum nome resolver, menos 127.0.0.1: um
 * pedido para fora falha por construção, antes de sair da máquina (a guarda
 * acusa, este impede).
 */
export const HOST_RESOLVER_RULES = '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1';

/** As páginas de `pages` (caminhos de `dist`) que o gerador marcou como de login. */
export function markedPages(dist, pages) {
  const re = new RegExp(`<meta name="${LOGIN_MARK}"`);
  return pages.filter((rel) => {
    const file = rel.endsWith('.html') ? join(dist, rel) : join(dist, rel, 'index.html');
    try { return re.test(readFileSync(file, 'utf8')); } catch { return false; }
  });
}

/**
 * A regra da marca: cada página marcada tem as entradas `[sem sessão]` e
 * `[com sessão]`, e nenhuma entrada dessas fica numa página sem a marca. Com
 * `PAGES` (`filtered`), a falta de entrada vale (o Repetir roda o que pediu).
 */
export function checkMarked(marked, entries, filtered = false) {
  const errors = [];
  if (!filtered) {
    for (const rel of marked) {
      const missing = LOGIN_VIEWERS.filter((v) => !entries.some((e) => e.rel === rel && e.viewer === v));
      if (missing.length) errors.push(`a página ${rel} pede login e não tem a entrada ${missing.map((v) => `[${v}]`).join(' nem ')} na prova`);
    }
  }
  for (const e of entries) {
    if (LOGIN_VIEWERS.includes(e.viewer) && !marked.includes(e.rel)) errors.push(`a entrada ${e.rel} [${e.viewer}] é de uma página sem a marca ${LOGIN_MARK}`);
  }
  return errors;
}

/** O autoteste do módulo: as linhas "ok" e "FALHA" de cada caso. */
export async function selfTest() {
  const lines = [];
  const check = (name, ok, detail = '') => lines.push(`${ok ? 'ok   ' : 'FALHA'} ${name}${ok || !detail ? '' : `: ${detail}`}`);
  const fake = await startFakeAuth();
  try {
    const h = { apikey: FAKE_ANON, 'content-type': 'application/json' };
    const s = fake.register();
    const bad = fake.register({ refresh: 'recusa' });
    const get = (path, token, headers = h) => fetch(fake.url + path, { headers: { ...headers, ...(token ? { authorization: `Bearer ${token}` } : {}) } });
    const post = (path, body, token, headers = h) => fetch(fake.url + path, { method: 'POST', headers: { ...headers, ...(token ? { authorization: `Bearer ${token}` } : {}) }, body: JSON.stringify(body) });

    let r = await get('/auth/v1/user', s.access);
    check('user: token conhecido dá 200 com o usuário', r.status === 200 && (await r.json()).id === s.user.id, `${r.status}`);
    r = await get('/auth/v1/user', 'p2-acesso-que-nao-existe');
    check('user: token desconhecido dá 401', r.status === 401, `${r.status}`);
    r = await post('/auth/v1/token?grant_type=refresh_token', { refresh_token: s.refreshToken });
    const renewed = r.status === 200 ? await r.json() : null;
    check('renovação aceita: 200 com sessão nova e token novo conhecido', !!renewed && renewed.access_token !== s.access && renewed.expires_at > Date.now() / 1000 && (await get('/auth/v1/user', renewed.access_token)).status === 200, `${r.status}`);
    r = await post('/auth/v1/token?grant_type=refresh_token', { refresh_token: bad.refreshToken });
    check('renovação recusada: 400 refresh_token_not_found', r.status === 400 && (await r.json()).error_code === 'refresh_token_not_found', `${r.status}`);
    r = await post('/auth/v1/logout?scope=global', {}, s.access);
    check('sair: 204', r.status === 204, `${r.status}`);
    r = await post('/auth/v1/otp?redirect_to=' + encodeURIComponent('http://127.0.0.1:1/centelha/entrar/'), { email: 'p2@exemplo.invalid', create_user: false });
    const otp = fake.requests.filter((q) => q.path === '/auth/v1/otp').at(-1);
    check('link: 200 e o pedido anotado com o redirect_to e o corpo', r.status === 200 && otp?.query.redirect_to === 'http://127.0.0.1:1/centelha/entrar/' && JSON.parse(otp.body).create_user === false, `${r.status}`);
    r = await post('/auth/v1/otp', { email: 'p2+429@exemplo.invalid' });
    check('link: o e-mail com +429 dá 429', r.status === 429, `${r.status}`);
    r = await post('/auth/v1/verify', { email: 'p2@exemplo.invalid', token: FAKE_CODE, type: 'email' });
    const verified = r.status === 200 ? await r.json() : null;
    check('código: o certo dá 200 com sessão conhecida do e-mail', !!verified && verified.user.email === 'p2@exemplo.invalid' && (await get('/auth/v1/user', verified.access_token)).status === 200, `${r.status}`);
    r = await post('/auth/v1/verify', { email: 'p2@exemplo.invalid', token: '000000', type: 'email' });
    check('código: o errado dá 403 otp_expired', r.status === 403 && (await r.json()).error_code === 'otp_expired', `${r.status}`);
    r = await post('/auth/v1/token?grant_type=password', { email: 'p2@exemplo.invalid', password: FAKE_PASSWORD });
    const signed = r.status === 200 ? await r.json() : null;
    check('senha: a certa dá 200 com sessão conhecida do e-mail', !!signed && signed.user.email === 'p2@exemplo.invalid' && (await get('/auth/v1/user', signed.access_token)).status === 200, `${r.status}`);
    r = await post('/auth/v1/token?grant_type=password', { email: 'p2@exemplo.invalid', password: 'errada' });
    check('senha: a errada dá 400 invalid_credentials', r.status === 400 && (await r.json()).error_code === 'invalid_credentials', `${r.status}`);
    const up = (email, password = 'segredo1') => post('/auth/v1/signup?redirect_to=' + encodeURIComponent('http://127.0.0.1:1/centelha/entrar/'), { email, password, data: { nome: 'Nova' } });
    r = await up('nova@exemplo.invalid');
    const created = r.status === 200 ? await r.json() : null;
    check('criar conta: sem marca dá 200 com sessão conhecida e o nome', !!created && created.user.user_metadata.nome === 'Nova' && (await get('/auth/v1/user', created.access_token)).status === 200, `${r.status}`);
    r = await up('nova+confirma@exemplo.invalid');
    const pending = r.status === 200 ? await r.json() : null;
    check('criar conta: +confirma dá 200 só com o usuário', !!pending && !pending.access_token && pending.identities.length === 1, `${r.status}`);
    r = await up('nova+existe@exemplo.invalid');
    check('criar conta: +existe dá 200 com o usuário sem identidades', r.status === 200 && (await r.json()).identities.length === 0, `${r.status}`);
    r = await up('nova+existe-422@exemplo.invalid');
    check('criar conta: +existe-422 dá 422 user_already_exists', r.status === 422 && (await r.json()).error_code === 'user_already_exists', `${r.status}`);
    r = await up('nova+429@exemplo.invalid');
    check('criar conta: +429 dá 429', r.status === 429, `${r.status}`);
    r = await up('nova@exemplo.invalid', 'senha-fraca');
    check('criar conta: a senha com fraca dá 422 weak_password', r.status === 422 && (await r.json()).error_code === 'weak_password', `${r.status}`);
    const put = (password, token) => fetch(fake.url + '/auth/v1/user', { method: 'PUT', headers: { ...h, authorization: `Bearer ${token}` }, body: JSON.stringify({ password }) });
    r = await put('segredo1', s.access);
    check('senha nova: com token conhecido dá 200 com o usuário', r.status === 200 && (await r.json()).id === s.user.id, `${r.status}`);
    r = await put('12345', s.access);
    check('senha nova: a curta dá 422 weak_password', r.status === 422 && (await r.json()).error_code === 'weak_password', `${r.status}`);
    r = await put('segredo1', 'p2-acesso-que-nao-existe');
    check('senha nova: sem token conhecido dá 401', r.status === 401, `${r.status}`);
    r = await fetch(fake.url + '/auth/v1/user', { method: 'OPTIONS', headers: { origin: 'http://127.0.0.1:9', 'access-control-request-headers': 'authorization, apikey' } });
    check('preflight: 204 com a origem e os cabeçalhos', r.status === 204 && r.headers.get('access-control-allow-origin') === 'http://127.0.0.1:9' && r.headers.get('access-control-allow-headers').includes('apikey'), `${r.status}`);
    const before = fake.unexpected.length;
    r = await get('/rest/v1/mesas');
    check('rota desconhecida: 404 e anotada como inesperada', r.status === 404 && fake.unexpected.length === before + 1 && fake.unexpected.at(-1).includes('/rest/v1/mesas'), `${r.status}, ${fake.unexpected.length - before} anotadas`);
    fake.route('GET', (p) => p === '/rest/v1/p2-teste', ({ session }) => ({ status: 200, json: { dono: session?.user.id ?? null } }));
    fake.route('GET', (p) => p.startsWith('/storage/v1/p2-img/'), () => ({ raw: Buffer.from([1, 2]), type: 'image/png' }), { open: true });
    const before3 = fake.unexpected.length;
    r = await get('/rest/v1/p2-teste', s.access);
    check('rota acrescentada: responde com a sessão do token', r.status === 200 && (await r.json()).dono === s.user.id, `${r.status}`);
    r = await fetch(fake.url + '/storage/v1/p2-img/a.png');
    check('rota aberta: sem a chave anônima, sem anotar', r.status === 200 && r.headers.get('content-type') === 'image/png' && fake.unexpected.length === before3, `${r.status}, ${fake.unexpected.length - before3} anotadas`);
    const before2 = fake.unexpected.length;
    await get('/auth/v1/user', s.access, { 'content-type': 'application/json' });
    check('pedido sem a chave anônima de mentira: anotado', fake.unexpected.length === before2 + 1, `${fake.unexpected.length - before2} anotadas`);
    check('pedidos por token', fake.requestsFor(s.access).length >= 2);

    // os <meta>
    const t = fakeMetaTransform(fake.url);
    const plain = '<html><head><title>x</title></head><body></body></html>';
    const real = `<html><head><meta name="${META_URL}" content="https://abcd.supabase.co"><meta name="${META_ANON}" content="chave-real"></head></html>`;
    const once = (html, name) => (html.match(new RegExp(`<meta name="${name}"`, 'g')) ?? []).length;
    check('meta: põe os dois quando faltam', t(plain).includes(`content="${fake.url}"`) && t(plain).includes(`content="${FAKE_ANON}"`));
    check('meta: troca os da configuração real, sem duplicar', once(t(real), META_URL) === 1 && once(t(real), META_ANON) === 1 && !t(real).includes('supabase.co') && !t(real).includes('chave-real'));
    check('meta: com o cabeçalho, a página fica sem os dois', once(t(real, { [NO_CONFIG_HEADER]: '1' }), META_URL) === 0 && once(t(real, { [NO_CONFIG_HEADER]: '1' }), META_ANON) === 0);

    // a chave da sessão
    check('chave: 127.0.0.1 com porta dá sb-127-auth-token', storageKeyFor('http://127.0.0.1:5432') === 'sb-127-auth-token');
    check('chave: projeto do Supabase dá sb-<projeto>-auth-token', storageKeyFor('https://AbCd.supabase.co/') === 'sb-abcd-auth-token');
    check('chave: localhost e usuário no endereço', storageKeyFor('http://u:p@localhost:54321') === 'sb-localhost-auth-token');

    // a sessão gravada, num navegador de mentira
    const run = (scripts) => {
      const store = new Map();
      const localStorage = { getItem: (k) => (store.has(k) ? store.get(k) : null), setItem: (k, v) => store.set(k, String(v)), removeItem: (k) => store.delete(k) };
      return { store, exec: (src) => runInNewContext(src, { localStorage, Date, JSON, Math }), scripts };
    };
    const key = storageKeyFor(fake.url);
    const nav = run();
    nav.exec(sessionScript({ key, scenario: s }));
    const stored = JSON.parse(nav.store.get(key));
    const now = Math.floor(Date.now() / 1000);
    check('sessão válida: os campos do supabase-js e vence em 1 hora', stored.access_token === s.access && stored.refresh_token === s.refreshToken && stored.token_type === 'bearer' && Math.abs(stored.expires_at - (now + 3600)) <= 2 && stored.user.id === s.user.id);
    nav.store.delete(key);
    nav.exec(sessionScript({ key, scenario: s }));
    check('sessão: grava uma vez por contexto (sair e recarregar não ressuscita)', !nav.store.has(key));
    const exp = (kind) => { const n = run(); n.exec(sessionScript({ key, scenario: s, kind })); return n.store.get(key); };
    check('sessão vencida: venceu há 10 s', Math.abs(JSON.parse(exp('vencida')).expires_at - (now - 10)) <= 2);
    check('sessão na margem: vence em 60 s', Math.abs(JSON.parse(exp('margem')).expires_at - (now + 60)) <= 2);
    check('sessão inválida: objeto sem os campos', !('access_token' in JSON.parse(exp('invalida'))));
    check('sessão quebrada: JSON que não se lê', (() => { try { JSON.parse(exp('quebrada')); return false; } catch { return true; } })());

    // o rótulo da barra
    check('barra: com nome, "Sair · nome"', expectedBarLabel(fakeUser('Ana')) === 'Sair · Ana');
    check('barra: sem nome, o e-mail antes do @', expectedBarLabel(fakeUser(null, 'bia@exemplo.invalid')) === 'Sair · bia');

    // a guarda de rede
    check('guarda: 127.0.0.1 fica', !isOutside('http://127.0.0.1:8123/centelha/pkg/x.wasm'));
    check('guarda: dados e blob ficam', !isOutside('data:image/png;base64,AAAA') && !isOutside('blob:http://127.0.0.1:1/abc'));
    check('guarda: o Supabase de verdade e localhost saem', isOutside('https://abcd.supabase.co/auth/v1/user') && isOutside('http://localhost:54321/auth/v1/user'));
    check('guarda: WebSocket para fora sai', isOutside('wss://abcd.supabase.co/realtime/v1/websocket') && !isOutside('ws://127.0.0.1:9/x'));
    // a guarda numa aba de mentira: os dois eventos acusam, e desligar para
    {
      const handlers = new Map();
      const fakePage = { on: (m, fn) => { handlers.set(m, fn); return () => handlers.delete(m); }, send: async () => ({}) };
      const got = [];
      const off = await guardNetwork(fakePage, (m) => got.push(m));
      handlers.get('Network.requestWillBeSent')?.({ request: { method: 'GET', url: 'https://p2-guarda.invalid/' } });
      handlers.get('Network.webSocketCreated')?.({ url: 'wss://p2-guarda.invalid/ws' });
      handlers.get('Network.requestWillBeSent')?.({ request: { method: 'GET', url: 'http://127.0.0.1:1/x' } });
      off();
      check('guarda: acusa o pedido e o WebSocket para fora, não o de 127.0.0.1', got.length === 2 && got[0].includes('pedido') && got[1].includes('WebSocket'), JSON.stringify(got));
      check('guarda: desligar tira os dois ouvintes', handlers.size === 0);
    }
    check('navegador: nenhum nome resolve, menos 127.0.0.1', HOST_RESOLVER_RULES === '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1');

    // a regra da marca
    const both = [{ rel: 'mesas/', viewer: 'sem sessão' }, { rel: 'mesas/', viewer: 'com sessão' }];
    check('marca: página marcada com as duas entradas passa', checkMarked(['mesas/'], both).length === 0);
    const miss = checkMarked(['mesas/'], [both[0]]);
    check('marca: página marcada sem [com sessão] falha', miss.length === 1 && miss[0].includes('[com sessão]'), miss.join('; ') || 'passou calado');
    check('marca: com PAGES, a falta de entrada vale', checkMarked(['mesas/'], [], true).length === 0);
    const stale = checkMarked([], both);
    check('marca: entrada de sessão numa página sem a marca falha', stale.length === 2, stale.join('; ') || 'passou calado');
  } finally {
    await fake.close();
    // as conexões do fetch fecham de verdade antes de quem chama sair (no Windows,
    // um process.exit com elas fechando derruba o Node)
    await new Promise((ok) => setTimeout(ok, 50));
  }
  return lines;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1] && process.argv[2] === '--autoteste') {
  const lines = await selfTest();
  for (const l of lines) console.log(l);
  const bad = lines.filter((l) => l.startsWith('FALHA')).length;
  console.log(bad ? `${bad} casos da sessão falsa falharam` : `os ${lines.length} casos da sessão falsa passaram`);
  process.exitCode = bad ? 1 : 0;
}
