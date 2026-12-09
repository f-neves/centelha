// A prova no navegador da entrada por link e da barra da conta (tarefa 081), contra um servidor de contas de
// mentira. Nenhuma senha, nenhum e-mail de verdade, nenhum pedido a um projeto de verdade (R34).
//
//   PUBLIC_SUPABASE_URL=http://127.0.0.1:54399 PUBLIC_SUPABASE_ANON_KEY=anon-de-teste cargo xtask site --out <dist>
//   node tools/site/entrar.mjs <dist>
//
// O site precisa ter sido montado com o endereço de brinquedo acima (a porta é a de `ENTRAR_PORT`, 54399): o
// servidor de mentira escuta nela. O que se confere, com sessão falsa gravada no `localStorage` e sem sessão:
//
//   barra: sem sessão o link é "Entrar" e o pacote da conta não é pedido; com sessão vira "Sair · nome" sem
//     nenhum pedido ao servidor; o clique carrega o pacote da conta, avisa o servidor, apaga a sessão e volta ao
//     início;
//   entrar/: e-mail que não parece e-mail não pede nada; o pedido do link leva `create_user: false` e o
//     endereço de retorno; a espera de 60 s; o pedido cedo demais (a espera que o servidor diz); `?proximo=`
//     de fora é recusado e o de dentro fica guardado; o retorno do link entra e vai ao destino (de dentro, ou ao
//     início quando o destino é de fora); o link vencido diz que venceu; quem já entrou vê o aviso e o Sair; a
//     sessão vencida que o servidor recusa cai no formulário;
//   guarda de rota: página com `<meta name="centelha-exige-login">` sem sessão vai para `entrar/?proximo=<a página>`; com sessão fica.

import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { join, resolve } from 'node:path';
import { detectBase, launch, serve } from './cdp.mjs';

const dist = resolve(process.argv[2] ?? 'dist');
const PORT = Number(process.env.ENTRAR_PORT ?? 54399);
const KEY = 'sb-127-auth-token'; // o primeiro rótulo de 127.0.0.1
const base = detectBase(dist);
const NOW = Math.floor(Date.now() / 1000);

let failures = 0;
const check = (name, ok, detail = '') => {
  console.log(`${ok ? 'ok  ' : 'ERRO'} ${name}${ok ? '' : ` ${detail}`}`);
  if (!ok) failures += 1;
};
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));

// ---------------------------------------------------------------- o servidor de contas de mentira
const seen = [];
const script = { otp: null, token: null, user: null };
const fake = createServer((req, res) => {
  const cors = {
    'access-control-allow-origin': '*',
    'access-control-allow-headers': '*',
    'access-control-allow-methods': 'GET,POST,PUT,PATCH,DELETE,OPTIONS',
  };
  if (req.method === 'OPTIONS') {
    res.writeHead(204, cors).end();
    return;
  }
  let body = '';
  req.on('data', (c) => { body += c; });
  req.on('end', () => {
    seen.push({ method: req.method, url: req.url, body });
    const send = (status, json) => res.writeHead(status, { ...cors, 'content-type': 'application/json' }).end(json === undefined ? '' : JSON.stringify(json));
    if (req.url.startsWith('/auth/v1/otp')) return send(...(script.otp ?? [200, {}]));
    if (req.url.startsWith('/auth/v1/token')) return send(...(script.token ?? [400, { code: 400, error_code: 'refresh_token_not_found', msg: 'Invalid Refresh Token: Refresh Token Not Found' }]));
    if (req.url.startsWith('/auth/v1/user')) return send(...(script.user ?? [200, { id: 'u1', email: 'ana@exemplo.invalid', user_metadata: { nome: 'Ana' } }]));
    if (req.url.startsWith('/auth/v1/logout')) return send(204);
    return send(404, { msg: 'não esperado' });
  });
});
await new Promise((ok) => fake.listen(PORT, '127.0.0.1', ok));

const session = (over = {}) => JSON.stringify({
  access_token: 'acesso-de-teste', token_type: 'bearer', expires_in: 3600, expires_at: NOW + 3600,
  refresh_token: 'renova-de-teste', user: { id: 'u1', email: 'ana@exemplo.invalid', user_metadata: { nome: 'Ana' } }, ...over,
});

// ---------------------------------------------------------------- uma página com `data-exigir-login`
const guardDir = join(dist, 'teste-exigir-login');
mkdirSync(guardDir, { recursive: true });
copyFileSync(join(dist, 'index.html'), join(guardDir, 'ref.html'));
writeFileSync(join(guardDir, 'index.html'), readFileSync(join(dist, 'index.html'), 'utf8').replace('</head>', '<meta name="centelha-exige-login" content="1"></head>'));

let server;
let browser;
try {
  server = await serve(dist, base);
  browser = await launch();
  const tab = await browser.newPage();
  await tab.send('Page.enable');
  await tab.send('Runtime.enable');
  await tab.send('Network.enable');
  const requested = [];
  tab.on('Network.requestWillBeSent', (p) => { requested.push(p.request.url); });
  const exceptions = [];
  tab.on('Runtime.exceptionThrown', (p) => { exceptions.push(p.exceptionDetails?.exception?.description ?? p.exceptionDetails?.text); });

  const origin = server.origin;
  const reset = () => { seen.length = 0; requested.length = 0; script.otp = null; script.token = null; script.user = null; };
  const wasmRequests = () => requested.filter((u) => u.includes('centelha_conta')).length;
  const ev = (e) => tab.eval(e);
  const open = async (path, { ready = null, store = undefined, clear = true, setup = null } = {}) => {
    // grava (ou apaga) o armazenamento na origem antes de abrir a página de verdade
    await tab.goto(`${origin}${base}favicon.svg`);
    if (clear) await ev('localStorage.clear()');
    if (store) for (const [k, v] of Object.entries(store)) await ev(`localStorage.setItem(${JSON.stringify(k)}, ${JSON.stringify(v)})`);
    reset();
    setup?.();
    await tab.goto(`${origin}${base}${path}`);
    if (ready) await tab.waitFor(ready, 15000);
  };
  const ready = "document.getElementById('entrar')?.hasAttribute('data-pronto')";
  const text = (sel) => ev(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? null`);
  const hidden = (id) => ev(`document.getElementById(${JSON.stringify(id)}).hidden`);
  const submit = async (email) => {
    await ev(`(() => { const i = document.getElementById('entrar-email'); i.value = ${JSON.stringify(email)}; document.getElementById('entrar-enviar').click(); })()`);
  };
  const otps = () => seen.filter((r) => r.url.startsWith('/auth/v1/otp'));

  // ---- a barra, sem sessão
  await open('regras/combate/', { ready: "document.documentElement.dataset.islands === 'hydrated'" });
  check('barra sem sessão: o link diz Entrar', (await text('#auth-link .auth-label')) === 'Entrar', await text('#auth-link .auth-label'));
  check('barra sem sessão: o link leva a entrar/', (await ev("document.getElementById('auth-link').getAttribute('href')")) === `${base}entrar/`);
  check('barra sem sessão: o pacote da conta não é pedido', wasmRequests() === 0, requested.filter((u) => u.includes('conta')).join());
  check('barra sem sessão: nenhum pedido ao servidor de contas', seen.length === 0, JSON.stringify(seen));

  // ---- a barra, com sessão
  await open('regras/combate/', { store: { [KEY]: session() }, ready: "document.documentElement.dataset.islands === 'hydrated'" });
  check('barra com sessão: Sair · nome', (await text('#auth-link .auth-label')) === 'Sair · Ana', await text('#auth-link .auth-label'));
  check('barra com sessão: o pacote da conta só vem no clique', wasmRequests() === 0);
  check('barra com sessão: nenhum pedido ao servidor antes do clique', seen.length === 0, JSON.stringify(seen));
  await ev("document.getElementById('auth-link').click()");
  await tab.waitFor(`location.pathname === ${JSON.stringify(base)}`, 15000).catch(() => {});
  check('barra: o clique em Sair carregou o pacote da conta', wasmRequests() >= 2, String(wasmRequests()));
  check('barra: o clique em Sair avisou o servidor', seen.some((r) => r.method === 'POST' && r.url.startsWith('/auth/v1/logout')), JSON.stringify(seen));
  check('barra: depois de sair, a sessão daqui acabou e a página é o início', (await ev(`localStorage.getItem(${JSON.stringify(KEY)})`)) === null && (await ev('location.pathname')) === base);

  // ---- a barra com o nome só no e-mail
  await open('regras/combate/', { store: { [KEY]: session({ user: { id: 'u', email: 'bia@exemplo.invalid' } }) }, ready: "document.documentElement.dataset.islands === 'hydrated'" });
  check('barra com sessão sem nome: o e-mail antes do @', (await text('#auth-link .auth-label')) === 'Sair · bia', await text('#auth-link .auth-label'));

  // ---- entrar/, sem sessão
  await open('entrar/', { ready });
  check('entrar/: o formulário aparece e o quadro de quem entrou não', (await hidden('entrar-logado')) === true && (await hidden('entrar-form')) === false);
  check('entrar/: o pacote da conta é pedido', wasmRequests() >= 2);
  await submit('não é e-mail');
  await sleep(300);
  check('entrar/: e-mail que não parece e-mail não pede nada', otps().length === 0 && /Escreva o e-mail da sua conta/.test(await text('#entrar-aviso')), `${otps().length} ${await text('#entrar-aviso')}`);
  await submit('  ana@exemplo.invalid ');
  await tab.waitFor("document.getElementById('entrar-aviso').textContent.startsWith('Enviamos')", 10000).catch(() => {});
  const sent = otps();
  check('entrar/: o link saiu em um pedido só', sent.length === 1, String(sent.length));
  const sentBody = JSON.parse(sent[0]?.body ?? '{}');
  check('entrar/: o pedido leva o e-mail aparado, sem criar conta', sentBody.email === 'ana@exemplo.invalid' && sentBody.create_user === false, sent[0]?.body);
  check('entrar/: o link volta para entrar/ deste site, sem consulta', decodeURIComponent(new URL(sent[0]?.url ?? 'http://x/?', 'http://x').searchParams.get('redirect_to') ?? '') === `${origin}${base}entrar/`, sent[0]?.url);
  check('entrar/: o aviso diz para onde o link foi', /Enviamos um link para ana@exemplo.invalid/.test(await text('#entrar-aviso')), await text('#entrar-aviso'));
  check('entrar/: o botão espera 60 s antes de pedir outro', (await ev("document.getElementById('entrar-enviar').disabled")) === true && /Pedir outro link em (60|59) s/.test(await text('#entrar-enviar')), await text('#entrar-enviar'));
  await ev("document.getElementById('entrar-enviar').click()");
  await sleep(300);
  check('entrar/: durante a espera, outro clique não pede', otps().length === 1);

  // ---- pedido cedo demais
  await open('entrar/', { ready });
  script.otp = [429, { code: 429, error_code: 'over_email_send_rate_limit', msg: 'For security purposes, you can only request this after 52 seconds.' }];
  await submit('ana@exemplo.invalid');
  await tab.waitFor("document.getElementById('entrar-enviar').disabled", 10000).catch(() => {});
  check('entrar/: pedido cedo demais diz quanto esperar, em português', /52 segundos/.test(await text('#entrar-aviso')) && !/security purposes/.test(await text('#entrar-aviso')), await text('#entrar-aviso'));
  check('entrar/: pedido cedo demais espera os 52 s', /Pedir outro link em (52|51) s/.test(await text('#entrar-enviar')), await text('#entrar-enviar'));

  // ---- conta que não existe
  await open('entrar/', { ready });
  script.otp = [422, { code: 422, error_code: 'otp_disabled', msg: 'Signups not allowed for otp' }];
  await submit('ninguem@exemplo.invalid');
  await tab.waitFor("document.getElementById('entrar-aviso').textContent.includes('Não existe conta')", 10000).catch(() => {});
  check('entrar/: conta que não existe diz que não cria conta', /Não existe conta/.test(await text('#entrar-aviso')) && (await ev("document.getElementById('entrar-enviar').disabled")) === false, await text('#entrar-aviso'));

  // ---- ?proximo=
  await open('entrar/?proximo=' + encodeURIComponent(`${base}regras/combate/?aba=pers`), { ready });
  await submit('ana@exemplo.invalid');
  await tab.waitFor("document.getElementById('entrar-aviso').textContent.startsWith('Enviamos')", 10000).catch(() => {});
  check('entrar/: o ?proximo= de dentro fica guardado', (await ev("localStorage.getItem('centelha:entrar:proximo')")) === `${base}regras/combate/?aba=pers`, await ev("localStorage.getItem('centelha:entrar:proximo')"));
  for (const evil of ['https://exemplo.invalid/', '//exemplo.invalid/centelha/', '/outro-projeto/', `${base}../outro/`, 'javascript:alert(1)']) {
    await open('entrar/?proximo=' + encodeURIComponent(evil), { ready });
    await submit('ana@exemplo.invalid');
    await tab.waitFor("document.getElementById('entrar-aviso').textContent.startsWith('Enviamos')", 10000).catch(() => {});
    check(`entrar/: o ?proximo= de fora (${evil}) não fica guardado`, (await ev("localStorage.getItem('centelha:entrar:proximo')")) === null);
  }

  // ---- o retorno do link
  const hash = `#access_token=acesso-do-link&expires_in=3600&refresh_token=renova-do-link&token_type=bearer&type=magiclink`;
  await open('entrar/' + hash, { store: { 'centelha:entrar:proximo': `${base}regras/combate/?aba=pers` } });
  await tab.waitFor(`location.pathname === ${JSON.stringify(base + 'regras/combate/')}`, 15000).catch(() => {});
  check('retorno: foi para o destino guardado', (await ev('location.pathname + location.search')) === `${base}regras/combate/?aba=pers`, await ev('location.href'));
  check('retorno: o servidor confirmou o usuário e a sessão ficou na chave do supabase-js', seen.some((r) => r.method === 'GET' && r.url.startsWith('/auth/v1/user')) && /acesso-do-link/.test(await ev(`localStorage.getItem(${JSON.stringify(KEY)}) ?? ''`)));
  check('retorno: o token não ficou no endereço', !(await ev('location.href')).includes('access_token'));
  check('retorno: o destino guardado foi usado e apagado', (await ev("localStorage.getItem('centelha:entrar:proximo')")) === null);
  await open('entrar/' + hash, { store: { 'centelha:entrar:proximo': 'https://exemplo.invalid/centelha/' } });
  await tab.waitFor(`location.pathname === ${JSON.stringify(base)}`, 15000).catch(() => {});
  check('retorno: destino de fora vai para o início do site', (await ev('location.origin + location.pathname')) === `${origin}${base}`, await ev('location.href'));
  await open('entrar/' + hash + '&x=1', { ready: null });
  await tab.waitFor(`location.pathname === ${JSON.stringify(base)}`, 15000).catch(() => {});
  check('retorno: sem destino guardado vai para o início do site', (await ev('location.pathname')) === base, await ev('location.href'));

  // ---- link vencido
  await open('entrar/#error=access_denied&error_code=otp_expired&error_description=Email+link+is+invalid+or+has+expired', { ready });
  check('link vencido: diz que venceu ou já foi usado', /venceu ou já foi usado/.test(await text('#entrar-aviso')), await text('#entrar-aviso'));
  check('link vencido: o formulário continua', (await hidden('entrar-form')) === false);
  check('link vencido: a # sai do endereço', !(await ev('location.hash')));

  // ---- quem já entrou
  await open('entrar/', { store: { [KEY]: session() }, ready });
  check('já entrou: o quadro de quem entrou aparece com o e-mail e o formulário some', (await hidden('entrar-logado')) === false && (await hidden('entrar-form')) === true && (await text('#entrar-logado-email')) === 'ana@exemplo.invalid', await text('#entrar-logado-email'));
  await ev("document.getElementById('entrar-sair').click()");
  await tab.waitFor(`location.pathname === ${JSON.stringify(base)}`, 15000).catch(() => {});
  check('já entrou: o Sair avisa o servidor, apaga a sessão e volta ao início', seen.some((r) => r.url.startsWith('/auth/v1/logout')) && (await ev(`localStorage.getItem(${JSON.stringify(KEY)})`)) === null && (await ev('location.pathname')) === base);

  // ---- sessão vencida
  await open('entrar/', { store: { [KEY]: session({ expires_at: NOW - 100 }) }, ready });
  check('sessão vencida que o servidor recusa: o formulário aparece', (await hidden('entrar-form')) === false && (await hidden('entrar-logado')) === true);
  check('sessão vencida que o servidor recusa: foi pedida a renovação e a sessão saiu do navegador', seen.some((r) => r.url.startsWith('/auth/v1/token')) && (await ev(`localStorage.getItem(${JSON.stringify(KEY)})`)) === null);
  await open('entrar/', {
    store: { [KEY]: session({ expires_at: NOW - 100 }) },
    setup: () => { script.token = [200, JSON.parse(session({ access_token: 'renovado', expires_at: NOW + 3600 }))]; },
    ready,
  });
  check('sessão vencida que o servidor renova: vale como quem já entrou', (await hidden('entrar-logado')) === false, await text('#entrar-aviso'));

  // ---- a guarda de rota
  await open('teste-exigir-login/', { ready: "document.documentElement.dataset.islands === 'hydrated' || location.pathname.includes('entrar')" });
  await tab.waitFor("location.pathname.includes('entrar')", 10000).catch(() => {});
  check('guarda de rota: sem sessão vai para entrar/ com a página', (await ev('location.pathname + location.search')) === `${base}entrar/?proximo=${encodeURIComponent(`${base}teste-exigir-login/`)}`, await ev('location.href'));
  await open('teste-exigir-login/', { store: { [KEY]: session() }, ready: "document.documentElement.dataset.islands === 'hydrated'" });
  await sleep(500);
  check('guarda de rota: com sessão a página fica', (await ev('location.pathname')) === `${base}teste-exigir-login/`);

  check('nenhuma exceção em nenhuma página', exceptions.length === 0, exceptions.join(' | '));
} catch (e) {
  console.error(e);
  failures += 1;
} finally {
  try { await browser?.close(); } catch { /* já fechou */ }
  try { await server?.close(); } catch { /* já fechou */ }
  try { fake.close(); } catch { /* já fechou */ }
  rmSync(guardDir, { recursive: true, force: true });
}
process.exit(failures ? 1 : 0);
