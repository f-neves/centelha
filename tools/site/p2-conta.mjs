// As entradas da conta na Prova 2 (tarefa 081, F1): a barra do menu e a página `entrar/`, contra o servidor de
// contas falso do `p2-sessao.mjs` (tarefa 070). Nenhuma conta, senha ou e-mail de verdade; nenhum pedido para fora
// da máquina.
//
// O `hydration.mjs` põe `ACCOUNT_ENTRIES` na fila (uma entrada por cenário, cada uma com aba e limite próprios) e
// chama `checkAccountPart` para elas. O que cada entrada prova:
//
//   barra com sessão       o link do menu diz "Sair · nome" (o `user_metadata.nome` da sessão guardada), o "Minha
//                          Conta" aparece (e some depois do Sair, tarefa 106), nenhum
//                          pedido vai ao servidor de contas e o pacote da conta não é baixado nunca (o Sair é em JavaScript, tarefa 090); o
//                          clique avisa o servidor (`logout`), apaga a sessão e volta ao início,
//                          onde a barra diz "Entrar";
//   barra sem nome         sem `nome` no cadastro, "Sair · <e-mail antes do @>";
//   entrar sem sessão      a página liga o formulário; o e-mail que não parece e-mail não pede nada; o pedido do
//                          link (corpo e endereço de retorno), a espera de 60 s e o segundo clique que não pede;
//                          `?proximo=` de dentro fica guardado e o de fora é recusado; o limite de e-mails do
//                          projeto vira o texto em português;
//   entrar senha           o formulário da senha aparece com o do link, e o do código do e-mail fica escondido (volta
//                          com SMTP próprio) e não pede nada; o campo da senha com o estilo do de e-mail; sem senha
//                          não pede nada; a errada diz que está errada, em português, sem guardar sessão; a certa
//                          guarda a sessão e vai para o `?proximo=` de dentro; o Mostrar/Ocultar troca o `type` sem
//                          perder o valor, com o texto e o `aria` do estado, e o envio volta a ocultar; o Esqueci a
//                          senha sem e-mail não pede nada, e com e-mail pede o mesmo link, guarda a volta em
//                          `entrar/?senha=nova` e espera 60 s;
//   entrar criar conta     o formulário de criar conta (tarefa 134), com a confirmação de e-mail ligada: cada campo
//                          fora do formato mostra o erro embaixo dele, marca o campo e põe o foco nele, sem pedir
//                          nada; o Mostrar das duas senhas; a senha fraca do servidor vai para o campo da senha; o
//                          limite por hora vai para o aviso; o e-mail que já tem conta (com a confirmação ligada e
//                          desligada) mostra os caminhos para Entrar com senha e Esqueci a senha, que levam o e-mail;
//                          a conta nova diz para onde foi o link, sem guardar sessão; o pedido leva o nome aparado
//                          em `data` e a volta em `entrar/`; os botões com 44 px;
//   entrar criar conta entra
//                          com a confirmação desligada, a conta nova guarda a sessão (com o nome) e vai para o
//                          `?proximo=` de dentro, como depois de entrar com a senha;
//   entrar com sessão      a volta do Esqueci a senha (`?senha=nova`) abre com o foco na senha nova; o aviso de
//                          quem já entrou, com o e-mail, e o Sair; o Mostrar das duas senhas novas; os formulários de entrar somem; o
//                          formulário da senha nova: curta ou diferente não pede nada, a certa vai ao servidor com o
//                          token da sessão e diz que salvou;
//   entrar retorno         o retorno do link (`#access_token=...`) confere o usuário no servidor, guarda a sessão,
//                          limpa a `#` e vai para o `?proximo=` de dentro; o de fora vai ao início do site; o link
//                          vencido diz que venceu;
//   entrar vencida recusada / renovada
//                          a sessão vencida: o servidor recusa a renovação (a sessão sai do navegador e o
//                          formulário aparece, R22) ou aceita (vale como quem já entrou);
//   entrar vencida em outra aba
//                          outra aba está com a vez de renovar: esta espera, e usa a sessão que ela guardou, sem
//                          pedir nada;
//   entrar sem configuração
//                          sem os `<meta>` da configuração, o aviso aparece, o formulário fica escondido e a página
//                          não baixa o pacote da conta nem pede nada ao servidor.
//   capítulos da barra     o nome acessível dos links de capítulo tem espaço entre o número e o título ("I O
//                          Coração do Sistema"), como no atual; o innerText quebra a linha nos dois (tarefa 111).
//
// As entradas rodam em abas ao mesmo tempo: cada uma conta os pedidos da PRÓPRIA aba (o que o navegador mandou ao
// servidor falso), e não a lista global do servidor, que mistura as outras. A barra das outras páginas (sem
// sessão: "Entrar", sem `data-sessao`) já é conferida em toda página pelo `hydration.mjs`.
import { HYDRATED } from './cdp.mjs';
import { ACCOUNT_LINK_SHOWN, BAR_READ, FAKE_PASSWORD, NO_CONFIG_HEADER, expectedBarLabel, fakeUser } from './p2-sessao.mjs';

/** A página do livro onde a barra é conferida. */
const BOOK = 'regras/combate/';
const NEXT_KEY = 'centelha:entrar:proximo';

export const ACCOUNT_ENTRIES = [
  { rel: BOOK, part: null, viewer: 'capítulos da barra' },
  { rel: BOOK, part: null, viewer: 'barra com sessão' },
  { rel: BOOK, part: null, viewer: 'barra sem nome' },
  { rel: 'entrar/', part: null, viewer: 'entrar sem sessão' },
  { rel: 'entrar/', part: null, viewer: 'entrar senha' },
  { rel: 'entrar/', part: null, viewer: 'entrar criar conta' },
  { rel: 'entrar/', part: null, viewer: 'entrar criar conta entra' },
  { rel: 'entrar/', part: null, viewer: 'entrar com sessão' },
  { rel: 'entrar/', part: null, viewer: 'entrar retorno' },
  { rel: 'entrar/', part: null, viewer: 'entrar vencida recusada' },
  { rel: 'entrar/', part: null, viewer: 'entrar vencida renovada' },
  { rel: 'entrar/', part: null, viewer: 'entrar vencida em outra aba' },
  { rel: 'entrar/', part: null, viewer: 'entrar sem configuração' },
];

/** O `viewer` é de uma entrada da conta? */
export const isAccountViewer = (viewer) => ACCOUNT_ENTRIES.some((e) => e.viewer === viewer);

/**
 * Roda a entrada `viewer`. `env`: `{ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }`
 * (as peças do `hydration.mjs`). Os problemas vão para `ctx.problems`; devolve o resumo da linha da página.
 */
export async function checkAccountPart(env, rel, ctx, viewer) {
  const { fakeAuth } = env;
  const key = env.SESSION_KEY;
  const url = (path) => `${env.server.origin}${env.base}${path}`;
  const problem = (m) => ctx.problems.push(`${viewer}: ${m}`);
  const ev = (page, e) => page.eval(e);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  // o que ESTA entrada pediu: ao servidor de contas (sem o preflight) e ao pacote da conta
  const calls = [];
  const packageRequests = [];
  const watch = async (tab) => {
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const { method, url: u } = p.request;
      if (u.startsWith(fakeAuth.url) && method !== 'OPTIONS') calls.push({ method, path: new URL(u).pathname, search: new URL(u).search });
      if (u.includes('centelha_conta')) packageRequests.push(u);
    });
  };
  const callsTo = (path) => calls.filter((c) => c.path === path);

  // abre a página (com a sessão da entrada, se houver) numa aba que anota o que ela pede
  const open = async (path, { header = false, ready = null, script = null } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    if (script) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: script });
    await watch(tab);
    if (header) await tab.send('Network.setExtraHTTPHeaders', { headers: { [NO_CONFIG_HEADER]: '1' } });
    const { page, hydrateMs } = await env.openWithIslands(env.contextId, ctx, url(path), tab);
    if (ready) await page.waitFor(ready, 15000).catch((e) => problem(`a página não ficou pronta (${ready}): ${e.message}`));
    return { page, hydrateMs };
  };
  const READY = "document.getElementById('entrar')?.hasAttribute('data-pronto')";
  const text = (page, sel) => ev(page, `document.querySelector(${JSON.stringify(sel)})?.textContent ?? null`);
  const stored = (page) => ev(page, `localStorage.getItem(${JSON.stringify(key)})`);
  const waitPath = (page, path) => page.waitFor(`location.pathname === ${JSON.stringify(path)}`, 15000).catch((e) => problem(`não chegou a ${path}: ${e.message}`));
  const submit = (page, email) => ev(page, `(() => { document.getElementById('entrar-email').value = ${JSON.stringify(email)}; document.getElementById('entrar-enviar').click(); })()`);
  const otpsOf = (email) => fakeAuth.requests.filter((r) => r.path === '/auth/v1/otp' && JSON.parse(r.body || '{}').email === email);
  let summary = '';

  if (viewer === 'capítulos da barra') {
    const { page } = await open(rel);
    const { root } = await page.send('DOM.getDocument');
    const names = [];
    // O nome acessível leva espaço entre o número e o título, como no atual; o innerText quebra a linha nos dois
    // sites, porque os itens do link são flex (tarefa 111).
    for (const [slug, numeral, title] of [
      ['coracao-do-sistema', 'I', 'O Coração do Sistema'],
      ['atributos', 'II', 'Atributos & Habilidades'],
    ]) {
      const selector = `.toc a[href$="/regras/${slug}/"]`;
      const { nodeId } = await page.send('DOM.querySelector', { nodeId: root.nodeId, selector });
      if (!nodeId) {
        problem(`faltou o link de ${slug}`);
        continue;
      }
      const visible = await ev(page, `document.querySelector(${JSON.stringify(selector)}).innerText`);
      const { nodes } = await page.send('Accessibility.getPartialAXTree', { nodeId, fetchRelatives: false });
      const name = nodes.find((n) => n.role?.value === 'link')?.name?.value;
      if (visible !== `${numeral}\n${title}` || name !== `${numeral} ${title}`) problem(`${slug}: innerText ${JSON.stringify(visible)}, nome acessível ${JSON.stringify(name)}`);
      names.push(`${visible} / ${name}`);
    }
    return names.join(', ');
  }

  if (viewer === 'barra com sessão' || viewer === 'barra sem nome') {
    const user = viewer === 'barra com sessão' ? fakeUser('Ana') : fakeUser(null, 'bia@exemplo.invalid');
    const scenario = fakeAuth.register({ user });
    ctx.session = { scenario, kind: 'valida' };
    const { page, hydrateMs } = await open(rel);
    summary = `ilhas em ${hydrateMs} ms`;
    const bar = await ev(page, BAR_READ);
    if (bar?.label !== expectedBarLabel(user) || bar?.sessao !== true) problem(`a barra com sessão: ${JSON.stringify(bar)} (esperava "${expectedBarLabel(user)}" com data-sessao)`);
    if ((await ev(page, ACCOUNT_LINK_SHOWN)) !== true) problem('com sessão, o "Minha Conta" do menu não apareceu');
    // a barra só lê o armazenamento: nenhum pedido ao servidor de contas e nenhum pacote da conta antes do clique. O
    // único pedido é o das preferências de leitura da conta (tarefa 105: o `account.js` lê o `profiles.config` uma vez
    // por aba, sem renovar a sessão), que `tools/site/preferencias.mjs` e a entrada de `configuracoes/` conferem.
    await sleep(300);
    // só a leitura do `config` de quem entrou (tarefa 121): outra leitura de `profiles` continua sendo problema
    const config = calls.filter((c) => c.method === 'GET' && c.path === '/rest/v1/profiles' && c.search === `?select=config&id=eq.${encodeURIComponent(user.id)}`);
    if (config.length > 1) problem(`a leitura das preferências da conta saiu ${config.length} vezes`);
    if (calls.length - config.length) problem(`a barra pediu ao servidor de contas antes do clique: ${JSON.stringify(calls.filter((c) => !config.includes(c)))}`);
    if (packageRequests.length) problem('o pacote da conta foi baixado antes do clique em Sair');
    await ev(page, "document.querySelector('[data-conta=\"barra\"]').click()");
    await waitPath(page, env.base);
    await page.waitFor(HYDRATED, 15000).catch(() => {});
    if (packageRequests.length) problem('o clique em Sair baixou o pacote da conta: o Sair é em JavaScript (tarefa 090) e não o pede');
    if (callsTo('/auth/v1/logout').length !== 1) problem(`o Sair avisou o servidor ${callsTo('/auth/v1/logout').length} vez(es), e devia ser 1`);
    if (fakeAuth.requestsFor(scenario.access).filter((r) => r.path === '/auth/v1/logout').length !== 1) problem('o Sair não levou o token da sessão');
    if ((await stored(page)) !== null) problem('o Sair não apagou a sessão do navegador');
    const after = await ev(page, BAR_READ);
    if (after?.label !== 'Entrar' || after?.sessao !== false) problem(`depois de sair a barra é ${JSON.stringify(after)}, e devia ser "Entrar" sem data-sessao`);
    if ((await ev(page, ACCOUNT_LINK_SHOWN)) !== false) problem('depois de sair, o "Minha Conta" do menu continua à vista');
    return summary;
  }

  if (viewer === 'entrar sem configuração') {
    const { page, hydrateMs } = await open(rel, { header: true });
    summary = `ilhas em ${hydrateMs} ms`;
    // O HTML sai com o aviso escondido, como no atual; o módulo o mostra quando faltam os metadados.
    await page.waitFor("document.querySelector('#auth-setup')?.getClientRects().length > 0", 5000)
      .catch(() => problem('o aviso da configuração não apareceu'));
    const setup = await ev(page, "document.querySelector('#auth-setup.aviso')?.innerText");
    const expected = 'Área de contas ainda não configurada. Falta ligar o Supabase (banco + login). Veja supabase/README.md no projeto.';
    if (setup?.replace(/\s+/g, ' ').trim() !== expected) problem(`texto do aviso de configuração: ${JSON.stringify(setup)}`);
    if ((await ev(page, "document.getElementById('entrar-form')?.getClientRects().length")) !== 0) problem('o formulário devia ficar escondido');
    await sleep(400);
    if (packageRequests.length) problem('sem a configuração a página baixou o pacote da conta');
    if (calls.length) problem(`sem a configuração a página pediu ao servidor de contas: ${JSON.stringify(calls)}`);
    return summary;
  }

  if (viewer === 'entrar sem sessão') {
    const destination = `${env.base}${BOOK}?aba=pers`;
    const { page, hydrateMs } = await open(`${rel}?proximo=${encodeURIComponent(destination)}`, { ready: READY });
    summary = `ilhas em ${hydrateMs} ms`;
    // o campo de e-mail com o estilo dos campos do site, e não o do navegador (tarefa 130): no tema escuro, o
    // fundo é o da página (o `--bg` do tema), com borda de 1 px e canto de 6 px, a 1280 e a 375
    const themeBefore = await ev(page, 'document.documentElement.dataset.theme');
    await ev(page, "document.documentElement.dataset.theme = 'escuro'");
    for (const width of [1280, 375]) {
      await page.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: width < 900 });
      const field = await ev(page, "(() => { const c = getComputedStyle(document.getElementById('entrar-email')), d = document.body.appendChild(document.createElement('i')); d.style.background = 'var(--bg)'; const pagina = getComputedStyle(d).backgroundColor; d.remove(); return { pagina, fundo: c.backgroundColor, borda: c.borderTopWidth + ' ' + c.borderTopStyle, canto: c.borderTopLeftRadius }; })()");
      if (field.fundo !== field.pagina || field.borda !== '1px solid' || field.canto !== '6px') problem(`o campo de e-mail no tema escuro a ${width} px: ${JSON.stringify(field)}`);
    }
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await ev(page, `document.documentElement.dataset.theme = ${JSON.stringify(themeBefore)}`);
    const hidden = (id) => ev(page, `document.getElementById(${JSON.stringify(id)}).hidden`);
    if ((await hidden('entrar-logado')) !== true || !(await ev(page, "document.getElementById('entrar-form').getClientRects().length"))) problem('sem sessão o formulário devia aparecer e o quadro de quem entrou ficar escondido');
    if ((await hidden('auth-setup')) !== true) problem('com configuração o aviso devia ficar escondido');
    if (!packageRequests.length) problem('a página não baixou o pacote da conta');
    await submit(page, 'não é e-mail');
    await sleep(300);
    if (callsTo('/auth/v1/otp').length) problem('e-mail que não parece e-mail pediu o link');
    if (!/Escreva o e-mail da sua conta/.test((await text(page, '#entrar-aviso')) ?? '')) problem(`aviso do e-mail inválido: ${await text(page, '#entrar-aviso')}`);
    const email = 'ana.sem.sessao@exemplo.invalid';
    await submit(page, `  ${email} `);
    await page.waitFor("document.getElementById('entrar-aviso').textContent.startsWith('Enviamos')", 10000).catch((e) => problem(`o link não saiu: ${e.message}`));
    const sent = otpsOf(email);
    if (sent.length !== 1) problem(`o pedido do link saiu ${sent.length} vez(es), e devia ser 1`);
    const body = JSON.parse(sent[0]?.body || '{}');
    if (body.create_user !== false) problem(`o corpo do pedido: ${sent[0]?.body}`);
    if (sent[0]?.query.redirect_to !== `${env.server.origin}${env.base}entrar/`) problem(`o endereço de retorno: ${sent[0]?.query.redirect_to}`);
    const label = await text(page, '#entrar-enviar');
    if (!(await ev(page, "document.getElementById('entrar-enviar').disabled")) || !/Pedir outro link em (60|59|58) s/.test(label ?? '')) problem(`depois de enviar o botão espera 60 s: ${label}`);
    await ev(page, "document.getElementById('entrar-enviar').click()");
    await sleep(300);
    if (callsTo('/auth/v1/otp').length !== 1) problem('durante a espera, outro clique pediu outro link');
    if ((await ev(page, `localStorage.getItem(${JSON.stringify(NEXT_KEY)})`)) !== destination) problem(`o destino de dentro não ficou guardado: ${await ev(page, `localStorage.getItem(${JSON.stringify(NEXT_KEY)})`)}`);
    // o limite de e-mails do projeto (o servidor de mentira o dá para o e-mail com `+429`)
    await page.goto(url(rel));
    await page.waitFor(READY, 15000).catch(() => {});
    await submit(page, 'ana+429@exemplo.invalid');
    await page.waitFor("document.getElementById('entrar-aviso').textContent.includes('limite')", 10000).catch(() => {});
    const limit = (await text(page, '#entrar-aviso')) ?? '';
    if (!/limite de e-mails/.test(limit) || /rate limit|exceeded/.test(limit)) problem(`o limite de e-mails: ${limit}`);
    // o ?proximo= de fora não fica guardado
    for (const evil of ['https://exemplo.invalid/', '//exemplo.invalid/centelha/', '/\\exemplo.invalid', 'javascript:alert(1)', `${env.base}../outro/`, '/outro-projeto/']) {
      await page.goto(url(`${rel}?proximo=${encodeURIComponent(evil)}`));
      await page.waitFor(READY, 15000).catch(() => {});
      await submit(page, 'ana.fora@exemplo.invalid');
      await page.waitFor("document.getElementById('entrar-aviso').textContent.length > 0", 10000).catch(() => {});
      if ((await ev(page, `localStorage.getItem(${JSON.stringify(NEXT_KEY)})`)) !== null) problem(`o ?proximo= de fora ficou guardado: ${evil}`);
    }
    return summary;
  }

  if (viewer === 'entrar senha') {
    const destination = `${env.base}${BOOK}?aba=pers`;
    const { page, hydrateMs } = await open(`${rel}?proximo=${encodeURIComponent(destination)}`, { ready: READY });
    summary = `ilhas em ${hydrateMs} ms`;
    if ((await ev(page, "document.getElementById('entrar-codigo-form').getClientRects().length")) !== 0) problem('o formulário do código devia ficar escondido (o e-mail ainda não traz o código)');
    if (!(await ev(page, "document.getElementById('entrar-senha-form').getClientRects().length"))) problem('sem sessão o formulário da senha devia aparecer');
    const field = await ev(page, "(() => { const e = document.getElementById('entrar-senha-email'), p = document.getElementById('entrar-senha'); return e.autocomplete + ' ' + p.type + ' ' + p.autocomplete; })()");
    if (field !== 'username password current-password') problem(`os campos da senha: ${field}`);
    // o campo da senha com o estilo do campo de e-mail (tarefa 130), no tema escuro, a 1280 e a 375
    const themeBefore = await ev(page, 'document.documentElement.dataset.theme');
    await ev(page, "document.documentElement.dataset.theme = 'escuro'");
    for (const width of [1280, 375]) {
      await page.send('Emulation.setDeviceMetricsOverride', { width, height: 900, deviceScaleFactor: 1, mobile: width < 900 });
      const look = await ev(page, "(() => { const c = getComputedStyle(document.getElementById('entrar-senha')), d = document.body.appendChild(document.createElement('i')); d.style.background = 'var(--bg)'; const pagina = getComputedStyle(d).backgroundColor; d.remove(); return { pagina, fundo: c.backgroundColor, borda: c.borderTopWidth + ' ' + c.borderTopStyle, canto: c.borderTopLeftRadius, altura: c.minHeight }; })()");
      if (look.fundo !== look.pagina || look.borda !== '1px solid' || look.canto !== '6px' || look.altura !== '44px') problem(`o campo da senha no tema escuro a ${width} px: ${JSON.stringify(look)}`);
    }
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await ev(page, `document.documentElement.dataset.theme = ${JSON.stringify(themeBefore)}`);
    // o Mostrar/Ocultar: troca o type sem perder o valor, com o texto e o aria do estado; o envio volta a ocultar
    const toggleState = (field, toggle) => ev(page, `(() => { const f = document.getElementById(${JSON.stringify(field)}), t = document.getElementById(${JSON.stringify(toggle)}); return [f.type, f.value, t.textContent.trim(), t.getAttribute('aria-pressed'), t.getAttribute('aria-label'), t.getAttribute('aria-controls'), t.type].join('|'); })()`);
    await ev(page, "document.getElementById('entrar-senha').value = 'abc123'");
    if ((await toggleState('entrar-senha', 'entrar-senha-mostrar')) !== 'password|abc123|Mostrar|false|Mostrar a senha|entrar-senha|button') problem(`o botão Mostrar no começo: ${await toggleState('entrar-senha', 'entrar-senha-mostrar')}`);
    await ev(page, "document.getElementById('entrar-senha-mostrar').click()");
    if ((await toggleState('entrar-senha', 'entrar-senha-mostrar')) !== 'text|abc123|Ocultar|true|Ocultar a senha|entrar-senha|button') problem(`a senha à vista: ${await toggleState('entrar-senha', 'entrar-senha-mostrar')}`);
    await ev(page, "document.getElementById('entrar-senha-mostrar').click()");
    if ((await toggleState('entrar-senha', 'entrar-senha-mostrar')) !== 'password|abc123|Mostrar|false|Mostrar a senha|entrar-senha|button') problem(`a senha oculta de novo: ${await toggleState('entrar-senha', 'entrar-senha-mostrar')}`);
    await ev(page, "document.getElementById('entrar-senha-mostrar').click()");
    // o Esqueci a senha: sem e-mail não pede nada; com e-mail, o mesmo link, a volta guardada em entrar/?senha=nova
    const forgotEmail = 'ana.esqueci@exemplo.invalid';
    await ev(page, "(() => { document.getElementById('entrar-senha-email').value = ''; document.getElementById('entrar-esqueci').click(); })()");
    await sleep(300);
    if (callsTo('/auth/v1/otp').length) problem('o Esqueci a senha sem e-mail pediu o link');
    if (!/Escreva o e-mail da sua conta/.test((await text(page, '#entrar-aviso')) ?? '')) problem(`o Esqueci a senha sem e-mail: ${await text(page, '#entrar-aviso')}`);
    if ((await ev(page, "document.getElementById('entrar-senha').type")) !== 'text') problem('o Esqueci a senha não envia o formulário e não mexe na senha à vista');
    await ev(page, `(() => { document.getElementById('entrar-senha-email').value = ${JSON.stringify(' ' + forgotEmail + ' ')}; document.getElementById('entrar-esqueci').click(); })()`);
    await page.waitFor("document.getElementById('entrar-aviso').textContent.startsWith('Enviamos')", 10000).catch((e) => problem(`o Esqueci a senha não enviou: ${e.message}`));
    const forgotText = (await text(page, '#entrar-aviso')) ?? '';
    if (!forgotText.startsWith(`Enviamos um link para ${forgotEmail}.`) || !forgotText.includes('defina a senha nova na seção Senha')) problem(`o aviso do Esqueci a senha: ${forgotText}`);
    const forgotSent = otpsOf(forgotEmail);
    if (forgotSent.length !== 1 || JSON.parse(forgotSent[0]?.body || '{}').create_user !== false || forgotSent[0]?.query.redirect_to !== `${env.server.origin}${env.base}entrar/`) problem(`o pedido do Esqueci a senha: ${JSON.stringify(forgotSent)}`);
    if ((await ev(page, `localStorage.getItem(${JSON.stringify(NEXT_KEY)})`)) !== `${env.base}entrar/?senha=nova`) problem(`a volta do Esqueci a senha: ${await ev(page, `localStorage.getItem(${JSON.stringify(NEXT_KEY)})`)}`);
    const forgotLabel = await text(page, '#entrar-esqueci');
    if (!(await ev(page, "document.getElementById('entrar-esqueci').disabled")) || !/Pedir outro link em (60|59|58) s/.test(forgotLabel ?? '')) problem(`depois do Esqueci a senha o botão espera 60 s: ${forgotLabel}`);
    const typePassword = (email, password) => ev(page, `(() => { document.getElementById('entrar-senha-email').value = ${JSON.stringify(email)}; document.getElementById('entrar-senha').value = ${JSON.stringify(password)}; document.getElementById('entrar-senha-enviar').click(); })()`);
    const email = 'ana.senha@exemplo.invalid';
    // os pedidos da senha deste e-mail, com o corpo (a lista da aba não guarda o corpo)
    const tries = () => fakeAuth.requests.filter((r) => r.path === '/auth/v1/token' && r.query.grant_type === 'password' && JSON.parse(r.body || '{}').email === email);
    await typePassword(email, '');
    await sleep(300);
    if (tries().length) problem('a senha em branco pediu ao servidor');
    if ((await ev(page, "document.getElementById('entrar-senha').type")) !== 'password') problem('o envio do formulário devia ocultar a senha');
    if (!/Escreva a sua senha/.test((await text(page, '#entrar-aviso')) ?? '')) problem(`aviso da senha em branco: ${await text(page, '#entrar-aviso')}`);
    await typePassword(email, 'senha-errada');
    await page.waitFor("document.getElementById('entrar-aviso').textContent.includes('errados')", 10000).catch(() => {});
    const wrong = (await text(page, '#entrar-aviso')) ?? '';
    if (!/E-mail ou senha errados/.test(wrong) || /invalid/i.test(wrong)) problem(`a senha errada: ${wrong}`);
    if ((await stored(page)) !== null) problem('a senha errada guardou uma sessão');
    await typePassword(` ${email} `, FAKE_PASSWORD);
    let why = '';
    const arrived = await page.waitFor(`location.pathname + location.search === ${JSON.stringify(destination)}`, 15000).then(() => true, (e) => { why = String(e?.message ?? e); return false; });
    if (!arrived) problem(`a senha certa foi para ${await ev(page, 'location.href').catch(() => '?')}, e devia ir a ${destination} (${why})`);
    const sent = tries().map((c) => JSON.parse(c.body || '{}'));
    if (sent.length !== 2 || sent[1]?.password !== FAKE_PASSWORD) problem(`os pedidos da senha: ${sent.length}`);
    if (fakeAuth.requests.some((r) => r.path === '/auth/v1/verify' && JSON.parse(r.body || '{}').email === email)) problem('a página pediu o código');
    const saved = (await stored(page)) ?? '';
    if (arrived && !saved.includes('"access_token"')) problem('a senha certa não guardou a sessão na chave do supabase-js');
    return summary;
  }

  if (viewer === 'entrar criar conta' || viewer === 'entrar criar conta entra') {
    const destination = `${env.base}${BOOK}?aba=pers`;
    const { page, hydrateMs } = await open(`${rel}?proximo=${encodeURIComponent(destination)}`, { ready: READY });
    summary = `ilhas em ${hydrateMs} ms`;
    const signUps = (email) => fakeAuth.requests.filter((r) => r.path === '/auth/v1/signup' && JSON.parse(r.body || '{}').email === email);
    const fill = (v) => ev(page, `(() => { const v = ${JSON.stringify(v)}; for (const [id, x] of Object.entries({ 'entrar-cadastro-nome': v.nome, 'entrar-cadastro-email': v.email, 'entrar-cadastro-senha': v.senha, 'entrar-cadastro-confirma': v.confirma ?? v.senha })) document.getElementById(id).value = x; document.getElementById('entrar-cadastro-enviar').click(); })()`);
    const settle = () => page.waitFor("!document.getElementById('entrar-cadastro-enviar').disabled", 10000).catch((e) => problem(`o botão Criar conta não voltou: ${e.message}`));
    // o estado de cada campo: o erro (texto, à vista) e a marca de inválido, e quem tem o foco
    const state = () => ev(page, `(() => { const out = {}; for (const f of ['nome', 'email', 'senha', 'confirma']) { const i = document.getElementById('entrar-cadastro-' + f), e = document.getElementById(i.getAttribute('aria-describedby')); out[f] = e && !e.hidden && e.getClientRects().length ? e.textContent : null; out[f + 'Invalido'] = i.getAttribute('aria-invalid') === 'true'; } out.foco = document.activeElement?.id ?? null; out.aviso = document.getElementById('entrar-cadastro-aviso').textContent; out.jaTem = !!document.getElementById('entrar-cadastro-ja-tem').getClientRects().length; return out; })()`);
    if (viewer === 'entrar criar conta entra') {
      const email = 'nova.entra@exemplo.invalid';
      await fill({ nome: '  Nova Pessoa ', email: ` ${email} `, senha: 'segredo-novo-1' });
      let why = '';
      const arrived = await page.waitFor(`location.pathname + location.search === ${JSON.stringify(destination)}`, 15000).then(() => true, (e) => { why = String(e?.message ?? e); return false; });
      if (!arrived) problem(`a conta nova foi para ${await ev(page, 'location.href').catch(() => '?')}, e devia ir a ${destination} (${why})`);
      const sent = signUps(email);
      const body = JSON.parse(sent[0]?.body || '{}');
      if (sent.length !== 1 || body.password !== 'segredo-novo-1' || JSON.stringify(body.data) !== '{"nome":"Nova Pessoa"}' || body.code_challenge !== null || sent[0]?.query.redirect_to !== `${env.server.origin}${env.base}entrar/`) problem(`o pedido de criar conta: ${JSON.stringify(sent)}`);
      const saved = JSON.parse((await stored(page)) ?? 'null');
      if (arrived && (!saved?.access_token || saved?.user?.user_metadata?.nome !== 'Nova Pessoa')) problem(`a sessão da conta nova: ${JSON.stringify(saved)?.slice(0, 200)}`);
      return summary;
    }
    if (!(await ev(page, "document.getElementById('entrar-cadastro-form').getClientRects().length"))) problem('sem sessão o formulário de criar conta devia aparecer');
    const ac = await ev(page, "['nome', 'email', 'senha', 'confirma'].map((f) => { const i = document.getElementById('entrar-cadastro-' + f); return i.type + ' ' + i.autocomplete + ' ' + (document.querySelector('label[for=\"' + i.id + '\"]')?.textContent ?? '-'); }).join(' | ')");
    if (ac !== 'text name Nome | email email E-mail | password new-password Senha (pelo menos 6 caracteres) | password new-password Repita a senha') problem(`os campos de criar conta: ${ac}`);
    // cada campo fora do formato: o erro embaixo dele, o campo marcado e com o foco, e nada pedido
    const local = [
      [{ nome: '   ', email: 'x@exemplo.invalid', senha: 'segredo1' }, 'nome', /Escreva o seu nome/],
      [{ nome: 'Ana', email: 'ana@', senha: 'segredo1' }, 'email', /Escreva o e-mail da sua conta/],
      [{ nome: 'Ana', email: 'ana.curta@exemplo.invalid', senha: '12345' }, 'senha', /pelo menos 6 caracteres/],
      [{ nome: 'Ana', email: 'ana.curta@exemplo.invalid', senha: 'segredo1', confirma: 'segredo2' }, 'confirma', /não são iguais/],
    ];
    for (const [v, field, want] of local) {
      await fill(v);
      await settle();
      const st = await state();
      const others = ['nome', 'email', 'senha', 'confirma'].filter((f) => f !== field && (st[f] !== null || st[f + 'Invalido']));
      if (!want.test(st[field] ?? '') || !st[field + 'Invalido'] || st.foco !== `entrar-cadastro-${field}` || others.length) problem(`o erro de ${field}: ${JSON.stringify(st)}`);
    }
    if (fakeAuth.requests.some((r) => r.path === '/auth/v1/signup' && /ana(\.curta)?@|x@exemplo/.test(JSON.parse(r.body || '{}').email ?? ''))) problem('um campo fora do formato pediu ao servidor');
    // o Mostrar das duas senhas, e o envio volta a ocultar
    for (const f of ['senha', 'confirma']) {
      await ev(page, `document.getElementById('entrar-cadastro-${f}-mostrar').click()`);
      const t = await ev(page, `document.getElementById('entrar-cadastro-${f}').type + ' ' + document.getElementById('entrar-cadastro-${f}-mostrar').getAttribute('aria-pressed')`);
      if (t !== 'text true') problem(`o Mostrar de ${f}: ${t}`);
    }
    // os alvos de 44 px
    const sizes = await ev(page, "['entrar-cadastro-enviar', 'entrar-cadastro-senha-mostrar', 'entrar-cadastro-confirma-mostrar', 'entrar-cadastro-nome', 'entrar-cadastro-email'].map((id) => Math.round(document.getElementById(id).getBoundingClientRect().height))");
    if (sizes.some((h) => h < 44)) problem(`alvos menores que 44 px: ${JSON.stringify(sizes)}`);
    // a senha fraca do servidor vai para o campo da senha
    const weak = 'ana.fraca@exemplo.invalid';
    await fill({ nome: 'Ana', email: weak, senha: 'senha-fraca' });
    await settle();
    let st = await state();
    if (signUps(weak).length !== 1 || !/fraca/.test(st.senha ?? '') || st.foco !== 'entrar-cadastro-senha' || /Password/.test(st.senha ?? '')) problem(`a senha fraca: ${JSON.stringify(st)}`);
    if ((await ev(page, "document.getElementById('entrar-cadastro-senha').type + document.getElementById('entrar-cadastro-confirma').type")) !== 'passwordpassword') problem('o envio devia ocultar as duas senhas');
    // o limite por hora vai para o aviso, sem erro de campo
    const limit = 'ana+429@exemplo.invalid';
    await fill({ nome: 'Ana', email: limit, senha: 'segredo1' });
    await settle();
    st = await state();
    if (!/Espere alguns minutos/.test(st.aviso) || st.senha !== null || st.email !== null || /rate limit/.test(st.aviso)) problem(`o limite por hora: ${JSON.stringify(st)}`);
    // o e-mail que já tem conta, com a confirmação ligada (usuário sem identidades) e desligada (422)
    for (const email of ['ana+existe@exemplo.invalid', 'ana+existe-422@exemplo.invalid']) {
      await fill({ nome: 'Ana', email: ` ${email} `, senha: 'segredo1' });
      await settle();
      st = await state();
      if (!/Este e-mail já tem conta/.test(st.aviso) || !st.jaTem || st.foco !== 'entrar-cadastro-ir-entrar') problem(`o e-mail que já tem conta (${email}): ${JSON.stringify(st)}`);
      if ((await ev(page, "document.getElementById('entrar-senha-email').value")) !== email) problem(`o e-mail não passou ao formulário da senha (${email})`);
      if ((await stored(page)) !== null) problem('o e-mail que já tem conta guardou sessão');
    }
    const regSizes = await ev(page, "['entrar-cadastro-ir-entrar', 'entrar-cadastro-ir-esqueci'].map((id) => Math.round(document.getElementById(id).getBoundingClientRect().height))");
    if (regSizes.some((h) => h < 44)) problem(`os caminhos com menos de 44 px: ${JSON.stringify(regSizes)}`);
    await ev(page, "document.getElementById('entrar-cadastro-ir-entrar').click()");
    if ((await ev(page, 'document.activeElement?.id')) !== 'entrar-senha') problem(`Entrar com senha devia pôr o foco na senha: ${await ev(page, 'document.activeElement?.id')}`);
    const existing = 'ana+existe-422@exemplo.invalid';
    await ev(page, "document.getElementById('entrar-cadastro-ir-esqueci').click()");
    await page.waitFor("document.getElementById('entrar-cadastro-aviso').textContent.startsWith('Enviamos')", 10000).catch((e) => problem(`o Esqueci a senha do e-mail que já tem conta: ${e.message}`));
    const forgot = otpsOf(existing);
    if (forgot.length !== 1 || JSON.parse(forgot[0]?.body || '{}').create_user !== false) problem(`o Esqueci a senha pediu ${JSON.stringify(forgot)}`);
    // a conta nova, com a confirmação ligada: diz para onde foi o link e não guarda sessão
    const email = 'nova+confirma@exemplo.invalid';
    await fill({ nome: '  Nova Pessoa ', email: ` ${email} `, senha: 'segredo-novo-1' });
    await settle();
    st = await state();
    if (st.aviso !== `Enviamos um link para ${email}. Abra para confirmar a conta.` || st.jaTem) problem(`a conta que espera a confirmação: ${JSON.stringify(st)}`);
    const sent = signUps(email);
    const body = JSON.parse(sent[0]?.body || '{}');
    if (sent.length !== 1 || JSON.stringify(body.data) !== '{"nome":"Nova Pessoa"}' || sent[0]?.query.redirect_to !== `${env.server.origin}${env.base}entrar/`) problem(`o pedido de criar conta: ${JSON.stringify(sent)}`);
    if ((await stored(page)) !== null) problem('a conta que espera a confirmação guardou sessão');
    if ((await ev(page, "document.getElementById('entrar-cadastro-senha').value + document.getElementById('entrar-cadastro-confirma').value")) !== '') problem('as senhas deviam sair dos campos depois de criar a conta');
    if ((await ev(page, `localStorage.getItem(${JSON.stringify(NEXT_KEY)})`)) !== destination) problem(`o destino guardado para a volta do link: ${await ev(page, `localStorage.getItem(${JSON.stringify(NEXT_KEY)})`)}`);
    return summary;
  }

  if (viewer === 'entrar com sessão') {
    const user = fakeUser('Ana', 'ana@exemplo.invalid');
    const scenario = fakeAuth.register({ user });
    ctx.session = { scenario, kind: 'valida' };
    // a volta do Esqueci a senha (?senha=nova) abre direto no campo da senha nova
    const { page, hydrateMs } = await open(`${rel}?senha=nova`, { ready: READY });
    summary = `ilhas em ${hydrateMs} ms`;
    if ((await ev(page, 'document.activeElement?.id')) !== 'entrar-nova-senha') problem(`a volta do Esqueci a senha devia pôr o foco na senha nova: ${await ev(page, 'document.activeElement?.id')}`);
    const hidden = (id) => ev(page, `document.getElementById(${JSON.stringify(id)}).hidden`);
    if ((await hidden('entrar-logado')) !== false || (await ev(page, "document.getElementById('entrar-form').getClientRects().length")) !== 0) problem('com sessão o quadro de quem entrou devia aparecer e o formulário sumir');
    if ((await ev(page, "document.getElementById('entrar-codigo-form').getClientRects().length")) !== 0) problem('com sessão o formulário do código devia sumir');
    if ((await ev(page, "document.getElementById('entrar-senha-form').getClientRects().length")) !== 0) problem('com sessão o formulário da senha devia sumir');
    // a senha nova: curta e diferente não pedem nada; a certa vai com o token da sessão e diz que salvou
    if (!(await ev(page, "document.getElementById('entrar-nova-senha-form').getClientRects().length"))) problem('com sessão o formulário da senha nova devia aparecer');
    const username = await ev(page, "(() => { const u = document.getElementById('entrar-nova-senha-email'); return u.autocomplete + ' ' + u.value; })()");
    if (username !== `username ${user.email}`) problem(`o e-mail escondido do formulário da senha nova: ${username}`);
    const newPassword = (a, b) => ev(page, `(() => { document.getElementById('entrar-nova-senha').value = ${JSON.stringify(a)}; document.getElementById('entrar-nova-senha-confirma').value = ${JSON.stringify(b)}; document.getElementById('entrar-nova-senha-salvar').click(); })()`);
    const puts = () => fakeAuth.requestsFor(scenario.access).filter((r) => r.method === 'PUT' && r.path === '/auth/v1/user');
    // o Mostrar das duas senhas novas; o envio volta a ocultar
    for (const [field, toggle] of [['entrar-nova-senha', 'entrar-nova-senha-mostrar'], ['entrar-nova-senha-confirma', 'entrar-nova-senha-confirma-mostrar']]) {
      await ev(page, `document.getElementById(${JSON.stringify(toggle)}).click()`);
      const shown = await ev(page, `(() => { const f = document.getElementById(${JSON.stringify(field)}), t = document.getElementById(${JSON.stringify(toggle)}); return f.type + '|' + t.getAttribute('aria-pressed') + '|' + t.getAttribute('aria-controls'); })()`);
      if (shown !== `text|true|${field}`) problem(`o Mostrar de ${field}: ${shown}`);
    }
    await newPassword('12345', '12345');
    if ((await ev(page, "document.getElementById('entrar-nova-senha').type + document.getElementById('entrar-nova-senha-confirma').type")) !== 'passwordpassword') problem('o envio da senha nova devia ocultar as duas');
    await sleep(300);
    if (!/pelo menos 6/.test((await text(page, '#entrar-nova-senha-aviso')) ?? '')) problem(`a senha nova curta: ${await text(page, '#entrar-nova-senha-aviso')}`);
    await newPassword('segredo1', 'segredo2');
    await sleep(300);
    if (!/não são iguais/.test((await text(page, '#entrar-nova-senha-aviso')) ?? '')) problem(`as senhas novas diferentes: ${await text(page, '#entrar-nova-senha-aviso')}`);
    if (puts().length) problem('a senha nova curta ou diferente foi ao servidor');
    await newPassword('segredo1', 'segredo1');
    await page.waitFor("document.getElementById('entrar-nova-senha-aviso').textContent.startsWith('Senha salva')", 10000).catch(async () => problem(`a senha nova não foi salva: ${await text(page, '#entrar-nova-senha-aviso')}`));
    if (puts().length !== 1 || JSON.parse(puts()[0]?.body || '{}').password !== 'segredo1') problem(`o pedido da senha nova: ${puts().length}`);
    if ((await ev(page, "document.getElementById('entrar-nova-senha').value")) !== '') problem('depois de salvar, o campo da senha nova devia ficar vazio');
    if ((await text(page, '#entrar-logado-email')) !== user.email) problem(`o e-mail do aviso: ${await text(page, '#entrar-logado-email')}`);
    if (callsTo('/auth/v1/otp').length) problem('quem já entrou pediu um link');
    await ev(page, "document.getElementById('entrar-sair').click()");
    await waitPath(page, env.base);
    if (callsTo('/auth/v1/logout').length !== 1) problem(`o Sair avisou o servidor ${callsTo('/auth/v1/logout').length} vez(es), e devia ser 1`);
    if ((await stored(page)) !== null) problem('o Sair não apagou a sessão do navegador');
    return summary;
  }

  if (viewer === 'entrar retorno') {
    const destination = `${env.base}${BOOK}?aba=pers`;
    const hashFor = (s) => `#access_token=${s.access}&expires_in=3600&refresh_token=${s.refreshToken}&token_type=bearer&type=magiclink`;
    const one = async (proximo, expectPath, label) => {
      const scenario = fakeAuth.register({ user: fakeUser('Ana', 'ana@exemplo.invalid') });
      const query = proximo === null ? '' : `?proximo=${encodeURIComponent(proximo)}`;
      const tab = await env.newTab(env.contextId, ctx);
      await tab.send('Page.enable');
      await tab.goto(url(`${rel}${query}${hashFor(scenario)}`));
      let why = '';
      const arrived = await tab.waitFor(`location.pathname + location.search === ${JSON.stringify(expectPath)}`, 15000).then(() => true, (e) => { why = String(e?.message ?? e); return false; });
      if (!arrived) problem(`${label}: foi para ${await tab.eval('location.href').catch(() => '?')}, e devia ir a ${expectPath} (${why})`);
      if (fakeAuth.requestsFor(scenario.access).filter((r) => r.path === '/auth/v1/user').length !== 1) problem(`${label}: o servidor não confirmou o usuário uma vez`);
      const saved = (await ev(tab, `localStorage.getItem(${JSON.stringify(key)}) ?? ''`)) || '';
      if (arrived && !saved.includes(scenario.access)) problem(`${label}: a sessão não ficou na chave do supabase-js`);
      if (arrived && (await ev(tab, 'location.href')).includes('access_token')) problem(`${label}: o token ficou no endereço`);
      await ev(tab, `localStorage.removeItem(${JSON.stringify(key)})`).catch(() => {});
      await tab.close().catch(() => {});
    };
    await one(destination, destination, 'retorno com destino de dentro');
    for (const evil of ['https://exemplo.invalid/', '//exemplo.invalid/centelha/', '/\\exemplo.invalid', 'javascript:alert(1)', `${env.base}../outro/`]) {
      await one(evil, env.base, `retorno com destino de fora (${evil})`);
    }
    await one(null, env.base, 'retorno sem destino');
    // o link vencido
    const { page, hydrateMs } = await open(`${rel}#error=access_denied&error_code=otp_expired&error_description=Email+link+is+invalid+or+has+expired`, { ready: READY });
    summary = `ilhas em ${hydrateMs} ms`;
    if (!/venceu ou já foi usado/.test((await text(page, '#entrar-aviso')) ?? '')) problem(`o link vencido: ${await text(page, '#entrar-aviso')}`);
    if ((await ev(page, 'location.hash')) !== '') problem('a # do erro ficou no endereço');
    if (!(await ev(page, "document.getElementById('entrar-form').getClientRects().length"))) problem('com o link vencido o formulário devia continuar');
    return summary;
  }

  if (viewer === 'entrar vencida recusada' || viewer === 'entrar vencida renovada') {
    const renews = viewer.endsWith('renovada');
    const scenario = fakeAuth.register({ refresh: renews ? 'aceita' : 'recusa', user: fakeUser('Ana', 'ana@exemplo.invalid') });
    ctx.session = { scenario, kind: 'vencida' };
    const { page, hydrateMs } = await open(rel, { ready: READY });
    summary = `ilhas em ${hydrateMs} ms`;
    const loggedHidden = await ev(page, "document.getElementById('entrar-logado').hidden");
    const formHidden = (await ev(page, "document.getElementById('entrar-form').getClientRects().length")) === 0;
    if (callsTo('/auth/v1/token').length !== 1) problem(`a renovação foi pedida ${callsTo('/auth/v1/token').length} vez(es), e devia ser 1`);
    if (renews) {
      if (loggedHidden !== false || formHidden !== true) problem('a sessão renovada devia valer como quem já entrou');
      if (!(await stored(page))) problem('a sessão renovada devia ficar guardada');
    } else {
      if (loggedHidden !== true || formHidden !== false) problem('a sessão que o servidor recusou devia levar ao formulário (R22)');
      if ((await stored(page)) !== null) problem('a sessão que o servidor recusou devia sair do navegador');
    }
    return summary;
  }

  if (viewer === 'entrar vencida em outra aba') {
    const user = fakeUser('Ana', 'ana@exemplo.invalid');
    ctx.session = { scenario: fakeAuth.register({ refresh: 'aceita', user }), kind: 'vencida' };
    const other = fakeAuth.register({ user });
    // a vez é tomada antes do pacote; solta quando a página já espera por ela, com a sessão da outra aba guardada
    const script = `navigator.locks.request(${JSON.stringify(`lock:${key}`)}, async () => {
      while (!(await navigator.locks.query()).pending.some((l) => l.name === ${JSON.stringify(`lock:${key}`)})) await new Promise((r) => setTimeout(r, 20));
      window.p2Waited = true;
      localStorage.setItem(${JSON.stringify(key)}, JSON.stringify({ access_token: ${JSON.stringify(other.access)}, token_type: 'bearer', expires_in: 3600, expires_at: Math.floor(Date.now() / 1000) + 3600, refresh_token: ${JSON.stringify(other.refreshToken)}, user: ${JSON.stringify(user)} }));
    });`;
    const { page, hydrateMs } = await open(rel, { ready: READY, script });
    summary = `ilhas em ${hydrateMs} ms`;
    if (!(await ev(page, 'window.p2Waited === true'))) problem('a página não esperou a vez de renovar');
    if (callsTo('/auth/v1/token').length !== 0) problem(`com a sessão renovada pela outra aba, saíram ${callsTo('/auth/v1/token').length} renovação(ões)`);
    if (await ev(page, "document.getElementById('entrar-logado').hidden")) problem('a sessão que a outra aba guardou devia valer como quem já entrou');
    if (JSON.parse(await stored(page))?.access_token !== other.access) problem('a sessão da outra aba devia continuar guardada');
    return summary;
  }

  problem('entrada da conta desconhecida');
  return '';
}
