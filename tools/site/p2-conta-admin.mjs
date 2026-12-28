// As entradas de `conta/` e `admin/` na Prova 2 (F2 e F11, tarefa 106): as duas páginas pedem login e falam com o
// servidor de contas falso do `p2-sessao.mjs`, com o `eh_admin` e as funções da conta respondidas por rotas
// acrescentadas aqui. Nenhuma conta de verdade é lida ou excluída; nenhum pedido sai da máquina.
//
// As entradas `[sem sessão]` e `[com sessão]` têm os nomes da regra da marca de login (tarefa 070).
// O `hydration.mjs` põe `CONTA_ADMIN_ENTRIES` na fila no lugar das entradas simples das duas páginas (que, sem
// sessão, só iriam para `entrar/`) e chama `checkContaAdminPart`. Cada pessoa de mentira tem um `id` próprio, e as
// rotas respondem por ele. O que cada entrada prova:
//
//   conta sem configuração
//                      sem os `<meta>`: o aviso de contas à vista, o "Carregando…" e a conta escondidos, nenhum
//                      pacote da conta, nenhum pedido e o texto parado;
//   conta/ [sem sessão]
//                      a página manda para `entrar/?proximo=<caminho>` e não pede nada às tabelas;
//   conta/ [com sessão]
//                      "Você entrou como <e-mail>", sem o link "Administração" (o `eh_admin` disse `false`);
//   conta excluir      o "Excluir minha conta" pergunta duas vezes, e o "Cancelar" de qualquer uma não pede nada; o
//                      banco que recusa vira "Erro: <mensagem>" com o botão de volta; o duplo clique no "Excluir
//                      definitivamente" não pede duas vezes; quando o banco aceita, sai (`logout`), apaga a
//                      sessão e vai ao início, onde o "Minha Conta" do menu some;
//   conta outra aba    a página mostra a conta do Gil, e outra aba entra como Helena: as duas confirmações não
//                      excluem nada (a sessão já não é da conta mostrada), o diálogo de erro diz por quê e a
//                      página abre de novo com a Helena (tarefa 125);
//   conta admin        com o `eh_admin` verdadeiro, o link "Administração" aparece e leva a `admin/`;
//   conta eh_admin falha
//                      o `eh_admin` com erro vale "não admin": a conta abre, sem o link;
//   admin/ [sem sessão]
//                      a página manda para `entrar/?proximo=<caminho>`;
//   admin não admin    "Acesso restrito.", a lista escondida e nenhum `admin_listar_contas`;
//   admin eh_admin falha
//                      o `eh_admin` com erro também é "Acesso restrito.", sem pedir a lista;
//   admin/ [com sessão]
//                      a tabela: o nome e o e-mail com HTML ficam texto, o `data-label` escapado, "(você)" e ★ na
//                      linha de quem está, a data em pt-BR, a data torta vazia (e não "Invalid Date"), o nome vazio
//                      (o `coalesce` da função); o "Excluir" pergunta com o e-mail, o "Cancelar" não pede nada, o duplo clique pede
//                      uma vez só, a lista é lida de novo e a conta some; o banco que recusa abre o diálogo de erro
//                      com "Erro: nao permitido" e devolve o botão;
//   admin com o banco recusando
//                      o `eh_admin` responde verdadeiro, mas o servidor falso devolve a lista vazia e recusa a
//                      exclusão, como a `migracao-3.sql` faz para quem não é admin: a tela não mostra conta nenhuma. Prova
//                      a tela diante do banco que recusa, não o banco (a função SQL não roda aqui);
//   admin exclui a própria conta
//                      o admin exclui a própria linha, a sessão é apagada e a página volta ao início;
//   admin relê sem rede
//                      a sessão vence enquanto a exclusão corre e a renovação cai por rede: a releitura não abre, o
//                      aviso vai pelo diálogo de erro e a linha excluída sai da tabela (tarefa 125);
//   admin troca de conta
//                      com a tabela do admin aberta, outra aba entra como outra conta (o evento `storage` da chave
//                      da sessão): a tabela some e a releitura confere o `eh_admin` da conta nova. Primeiro um admin
//                      com o `eh_admin` lento e logo depois quem não é admin: só a última releitura escreve, e a
//                      página fica em "Acesso restrito.", sem a lista do primeiro (tarefa 128, item 5);
//   admin duas exclusões
//                      com a releitura lenta, todos os "Excluir" ficam desligados até ela terminar: o clique noutra
//                      linha não abre pergunta, e a linha excluída não volta (tarefa 125).
//   admin define admin os botões de cada linha: o da própria apagado, com o motivo; a pergunta traz o nome e o e-mail, com
//                      o foco no "Cancelar"; o "Cancelar" não pede nada; o duplo clique pede uma vez; a lista é relida e
//                      o botão vira "Tirar admin"; a recusa do banco sai em palavras; e a lista de uma conta com a
//                      sessão já trocada noutra aba não pede nada (G024).
//   admin com dona     na linha da conta dona do site, "Tirar admin" e "Excluir" apagados, com o motivo; o clique não
//                      abre pergunta, e eles seguem apagados depois de cancelar a pergunta de outra linha.
//   (A Ana, da entrada `com sessão`, tem o banco sem a `admin_conta_dona`: a tela segue sem a marca.)
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { HYDRATED } from './cdp.mjs';
import { NO_CONFIG_HEADER, fakeUser } from './p2-sessao.mjs';

export const CONTA_REL = 'conta/';
export const ADMIN_REL = 'admin/';
export const CONTA_ADMIN_RELS = [CONTA_REL, ADMIN_REL];
export const CONTA_ADMIN_ENTRIES = [
  { rel: CONTA_REL, part: null, viewer: 'conta sem configuração' },
  { rel: CONTA_REL, part: null, viewer: 'sem sessão' },
  { rel: CONTA_REL, part: null, viewer: 'com sessão' },
  { rel: CONTA_REL, part: null, viewer: 'conta excluir' },
  { rel: CONTA_REL, part: null, viewer: 'conta outra aba' },
  { rel: CONTA_REL, part: null, viewer: 'conta admin' },
  { rel: CONTA_REL, part: null, viewer: 'conta eh_admin falha' },
  { rel: ADMIN_REL, part: null, viewer: 'sem sessão' },
  { rel: ADMIN_REL, part: null, viewer: 'admin não admin' },
  { rel: ADMIN_REL, part: null, viewer: 'admin eh_admin falha' },
  { rel: ADMIN_REL, part: null, viewer: 'com sessão' },
  { rel: ADMIN_REL, part: null, viewer: 'admin com o banco recusando' },
  { rel: ADMIN_REL, part: null, viewer: 'admin exclui a própria conta' },
  { rel: ADMIN_REL, part: null, viewer: 'admin relê sem rede' },
  { rel: ADMIN_REL, part: null, viewer: 'admin troca de conta' },
  { rel: ADMIN_REL, part: null, viewer: 'admin duas exclusões' },
  { rel: ADMIN_REL, part: null, viewer: 'admin define admin' },
  { rel: ADMIN_REL, part: null, viewer: 'admin com dona' },
];

/** A entrada é de `conta/` ou de `admin/`? */
export const isContaAdminEntry = (rel, viewer) => CONTA_ADMIN_ENTRIES.some((e) => e.rel === rel && e.viewer === viewer);

const person = (name, n) => ({ ...fakeUser(name, `${name.toLowerCase()}@exemplo.invalid`), id: `00000000-0000-4000-8000-000000106${n}` });
const ANA = person('Ana', '001'); // admin
const BIA = person('Bia', '002'); // não admin
const CAIO = person('Caio', '003'); // o `eh_admin` falha
const DUDA = person('Duda', '004'); // o `eh_admin` diz que sim, o banco diz que não
const EVA = person('Eva', '005'); // exclui a própria conta (o banco recusa a primeira vez)
const GIL = person('Gil', '007'); // a conta mostrada quando outra aba entra como Helena
const HELENA = person('Helena', '008');
const IVO = person('Ivo', '009'); // admin que exclui a própria linha
const JU = person('Ju', '010'); // admin cuja sessão vence sem rede durante a exclusão
const LEO = person('Leo', '011'); // admin com a releitura lenta
const MAX = person('Max', '012'); // admin com a tabela aberta quando outra aba troca de conta
const NINA = person('Nina', '013'); // admin com o `eh_admin` lento (a releitura que fica velha)
const RUI = person('Rui', '014'); // admin que torna e tira outros
const LIA = person('Lia', '015'); // admin que vê a conta dona
const UNREACHABLE = 'Não deu para falar com o servidor. Confira a conexão e tente de novo.';
const OTHER_ACCOUNT = 'A sessão agora é de outra conta (entrou noutra aba). Nada foi excluído: a página vai abrir de novo.';

const BAD = (message) => ({ status: 400, json: { code: 'P0001', details: null, hint: null, message } });

/** As recusas que as entradas provocam de propósito (o console registra cada resposta de erro). */
export function expectedFailure(viewer, url, text, fakeUrl) {
  if (!url?.startsWith(fakeUrl)) return false;
  if (/eh_admin falha$/.test(viewer)) return url.startsWith(`${fakeUrl}/rest/v1/rpc/eh_admin`) && /status of 500/.test(text);
  if (viewer === 'conta excluir') return url.startsWith(`${fakeUrl}/rest/v1/rpc/excluir_minha_conta`) && /status of 400/.test(text);
  if (viewer === 'admin define admin') return url.startsWith(`${fakeUrl}/rest/v1/rpc/admin_definir_admin`) && /status of 404/.test(text);
  if (viewer === 'admin relê sem rede' && url.startsWith(`${fakeUrl}/auth/v1/token`)) return true;
  if (viewer === 'com sessão' && url.startsWith(`${fakeUrl}/rest/v1/rpc/admin_conta_dona`)) return /status of 404/.test(text);
  if (viewer === 'com sessão' || viewer === 'admin com o banco recusando') return url.startsWith(`${fakeUrl}/rest/v1/rpc/admin_excluir_conta`) && /status of 400/.test(text);
  return false;
}

const routed = new WeakSet();
// A exclusão da Ju (entrada `admin relê sem rede`) fica presa no servidor falso até a prova vencer a sessão
// (tarefa G010). Antes ela esperava 400 ms fixos: se a prova demorasse mais do que isso para vencer a sessão (a aba
// lenta no runner), a releitura saía com a sessão ainda boa e o caminho sem rede não era provado. Um portão por
// servidor falso; o limite de 15 s só evita prender a prova se ela cair antes de abrir.
const juGates = new WeakMap();
const juGate = (fakeAuth) => {
  if (!juGates.has(fakeAuth)) {
    let release;
    const promise = new Promise((ok) => { release = ok; setTimeout(ok, 15000); });
    juGates.set(fakeAuth, { promise, release });
  }
  return juGates.get(fakeAuth);
};
/** As rotas do `eh_admin` e das funções da conta, uma vez por servidor falso. */
function addRoutes(fakeAuth) {
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  // as contas que cada admin vê (cada entrada tem o seu, porque as entradas correm juntas); as excluídas saem da
  // lista seguinte daquele admin. O `nome` vem com `coalesce(p.nome, '')` (`migracao-3.sql:43`).
  const row = (p, admin = false) => ({ id: p.id, nome: p.email.split('@')[0], email: p.email, is_admin: admin, criado_em: '2026-01-02T12:00:00Z' });
  const other = (id) => ({ id, nome: id, email: `${id}@exemplo.invalid`, is_admin: false, criado_em: '2026-02-03T12:00:00Z' });
  const lists = {
    [ANA.id]: [
      { id: ANA.id, nome: 'Ana', email: ANA.email, is_admin: true, criado_em: '2026-01-02T12:00:00Z' },
      { id: 'p2-conta-xss', nome: '<b>Zé</b>', email: 'ze"<i>@exemplo.invalid', is_admin: false, criado_em: 'torta' },
      { id: 'p2-conta-sem-nome', nome: '', email: 'sem@exemplo.invalid', is_admin: false, criado_em: '2026-03-04T12:00:00Z' },
      { id: 'p2-conta-recusa', nome: 'Recusa', email: 'recusa@exemplo.invalid', is_admin: false, criado_em: '2026-05-06T12:00:00Z' },
    ],
    [IVO.id]: [row(IVO, true), other('p2-ivo-a')],
    [JU.id]: [row(JU, true), other('p2-ju-a')],
    [LEO.id]: [row(LEO, true), other('p2-leo-a'), other('p2-leo-b')],
    [MAX.id]: [row(MAX, true), other('p2-max-a')],
    [NINA.id]: [row(NINA, true), other('p2-nina-a')],
    [RUI.id]: [row(RUI, true), { ...other('p2-rui-a'), nome: 'Zé <b>' }, other('p2-rui-some')],
    [LIA.id]: [row(LIA, true), { ...other('p2-lia-dona'), is_admin: true }, other('p2-lia-a')],
  };
  const gone = new Map();
  const goneOf = (id) => { if (!gone.has(id)) gone.set(id, new Set()); return gone.get(id); };
  let leoLists = 0;
  let evaTries = 0;
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/eh_admin', async ({ session }) => {
    if (!session) return denied;
    const id = session.user.id;
    if (id === CAIO.id) return { status: 500, json: { code: 'XX000', details: null, hint: null, message: 'falhou de propósito' } };
    // o da Nina demora: a releitura dela começa antes e termina depois da seguinte
    if (id === NINA.id) await new Promise((ok) => setTimeout(ok, 1500));
    // o admin que excluiu a própria conta deixa de ser admin
    return { json: (id in lists || id === DUDA.id) && !goneOf(id).has(id) };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/admin_listar_contas', async ({ session }) => {
    if (!session) return denied;
    // `migracao-3.sql:39`: para quem não é admin, a lista vem vazia
    const id = session.user.id;
    // a releitura do Leo demora: a exclusão seguinte teria tempo de começar
    if (id === LEO.id && ++leoLists > 1) await new Promise((ok) => setTimeout(ok, 1500));
    return { json: id in lists ? lists[id].filter((c) => !goneOf(id).has(c.id)) : [] };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/admin_conta_dona', async ({ session }) => {
    if (!session) return denied;
    if (session.user.id === ANA.id) return { status: 404, json: { code: 'PGRST202', details: null, hint: null, message: 'Could not find the function public.admin_conta_dona without parameters in the schema cache' } };
    return { json: session.user.id === LIA.id ? 'p2-lia-dona' : null };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/admin_excluir_conta', async ({ entry, session }) => {
    if (!session) return denied;
    if (session.user.id === JU.id) await juGate(fakeAuth).promise;
    else await new Promise((ok) => setTimeout(ok, 400));
    const uid = JSON.parse(entry.body || '{}').p_uid;
    if (!(session.user.id in lists) || uid === 'p2-conta-recusa') return BAD('nao permitido');
    goneOf(session.user.id).add(uid);
    return { status: 204, raw: Buffer.alloc(0), type: 'application/json' };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/admin_definir_admin', async ({ entry, session }) => {
    if (!session) return denied;
    await new Promise((ok) => setTimeout(ok, 400));
    const { p_uid, p_admin } = JSON.parse(entry.body || '{}');
    const c = (lists[session.user.id] ?? []).find((x) => x.id === p_uid);
    if (!c || p_uid === 'p2-rui-some') return { status: 404, json: { code: 'PT404', details: null, hint: null, message: 'conta_inexistente' } };
    const changed = c.is_admin !== p_admin;
    c.is_admin = p_admin;
    return { json: changed };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/excluir_minha_conta', async ({ session }) => {
    if (!session) return denied;
    await new Promise((ok) => setTimeout(ok, 400));
    if (session.user.id !== EVA.id) return BAD('nao permitido');
    evaTries += 1;
    if (evaTries === 1) return BAD('falhou de propósito');
    return { status: 204, raw: Buffer.alloc(0), type: 'application/json' };
  });
}

/**
 * Roda a entrada `viewer`. `env`: `{ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }`.
 * Os problemas vão para `ctx.problems`; devolve o resumo da linha da página.
 */
export async function checkContaAdminPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  addRoutes(fakeAuth);
  const problem = (m) => ctx.problems.push(`${rel} ${viewer}: ${m}`);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const calls = [];
  const packageRequests = [];
  const watch = async (tab) => {
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const { method, url } = p.request;
      if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') calls.push({ method, path: new URL(url).pathname, body: p.request.postData ?? null });
      if (url.includes('centelha_conta')) packageRequests.push(url);
    });
  };
  const open = async (path, { header = false } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    await watch(tab);
    if (header) await tab.send('Network.setExtraHTTPHeaders', { headers: { [NO_CONFIG_HEADER]: '1' } });
    return env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${path}`, tab);
  };
  const login = (user) => {
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
  };
  const ev = (page, e) => page.eval(e);
  const rpc = (name) => calls.filter((c) => c.method === 'POST' && c.path === `/rest/v1/rpc/${name}`);
  const waitUntil = async (cond, ms = 8000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(50)) if (cond()) return true;
    return cond();
  };
  const dialog = (page) => page.waitFor("!!document.querySelector('dialog.ui-dlg[open]')", 5000).then(
    () => ev(page, "(() => { const d = document.querySelector('dialog.ui-dlg[open]'); return { text: d.innerText, ok: d.querySelector('.ui-dlg-ok')?.textContent ?? null, cancel: d.querySelector('.ui-dlg-cancelar')?.textContent ?? null }; })()"),
    () => null,
  );
  // Responde o diálogo aberto e espera ESSE diálogo fechar (tarefa 127, o mesmo da 126): marca o diálogo, clica no
  // botão dentro dele e espera o marcado sumir. Esperar "nenhum diálogo aberto" não servia: depois de "Quero excluir"
  // o aviso seguinte abre logo, a espera não via o vão e perdia os 5 s, e o resultado era ignorado. Agora o aviso que
  // não fecha vira problema.
  const answer = async (page, button) => {
    const text = await ev(page, `(() => { const d = document.querySelector('dialog.ui-dlg[open]'); const b = d?.querySelector(${JSON.stringify(button)}); if (!b) return null; d.setAttribute('data-p2-respondido', ''); b.click(); return d.innerText.replace(/\\s+/g, ' ').slice(0, 80); })()`);
    if (text === null) return void problem(`sem diálogo aberto com o botão ${button} para responder`);
    const gone = await page.waitFor("!document.querySelector('dialog.ui-dlg[data-p2-respondido][open]')", 5000).then(() => true, () => false);
    if (!gone) problem(`o ${button} não fechou o diálogo "${text}"`);
  };
  // o botão volta a ligar depois de o diálogo fechar: o clique espera por isso, como a pessoa espera o botão
  const pressOn = async (page, sel) => { await page.waitFor(`!document.querySelector(${JSON.stringify(sel)}).disabled`, 3000).catch(() => {}); return press(page, sel); };
  const press = (page, sel) => ev(page, `document.querySelector(${JSON.stringify(sel)}).click()`);
  const STATE = `(() => {
    const shown = (id) => { const e = document.getElementById(id); return e ? !e.hidden && getComputedStyle(e).display !== 'none' : null; };
    const res = performance.getEntriesByType('resource').map((r) => r.name);
    return {
      setup: shown('setup'), loading: shown('carregando'), content: shown('pg'), denied: shown('negado'), admin: shown('conta-admin'),
      email: document.getElementById('conta-email')?.textContent ?? null,
      adminHref: document.querySelector('#conta-admin a')?.getAttribute('href') ?? null,
      wasm: res.filter((u) => u.endsWith('.wasm')).map((u) => u.split('/').pop()),
    };
  })()`;
  const ready = (page) => page.waitFor("document.getElementById('carregando').hidden", 15000).then(() => true, () => false);

  if (viewer === 'conta sem configuração') {
    const { page, hydrateMs } = await open(rel, { header: true });
    // o site do CI é montado com a configuração: o `#setup` sai do servidor escondido e é o script que o mostra, quando
    // vê que ela falta. O texto de partida é lido depois disso, senão a comparação pega o aviso chegando (tarefa 128).
    await page.waitFor("!document.getElementById('setup').hidden", 5000).catch(() => problem('o aviso da configuração não apareceu'));
    const before = await ev(page, 'document.body.innerText');
    await sleep(500);
    const got = await ev(page, STATE);
    if (got.setup !== true || got.loading !== false || got.content !== false) problem(`o aviso à vista, o "Carregando…" e a conta escondidos: ${JSON.stringify(got)}`);
    if (got.wasm.some((w) => w !== 'centelha_web_bg.wasm')) problem(`WebAssembly além do comum: ${got.wasm}`);
    if (packageRequests.length) problem('sem a configuração a página baixou o pacote da conta');
    if (calls.length) problem(`sem a configuração a página pediu ao servidor: ${JSON.stringify(calls)}`);
    if ((await ev(page, 'document.body.innerText')) !== before) problem('sem a configuração o texto da página mudou');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'sem sessão') {
    const { page, hydrateMs } = await open(rel);
    const want = `?proximo=${encodeURIComponent(`${base}${rel}`)}`;
    await page.waitFor(`location.pathname === ${JSON.stringify(`${base}entrar/`)} && location.search === ${JSON.stringify(want)}`, 15000)
      .catch(async () => problem(`não foi para entrar/${want}: está em ${await ev(page, 'location.pathname + location.search').catch(() => '?')}`));
    if (calls.some((c) => c.path.startsWith('/rest/'))) problem(`sem sessão a página pediu às tabelas: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'conta admin' || viewer === 'conta eh_admin falha') {
    const user = viewer === 'conta admin' ? ANA : CAIO;
    login(user);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a conta não abriu');
    const got = await ev(page, STATE);
    const admin = viewer === 'conta admin';
    if (got.content !== true || got.email !== user.email) problem(`a conta: ${JSON.stringify(got)}`);
    if (got.admin !== admin) problem(`o link "Administração" ${admin ? 'não apareceu' : 'apareceu'} (eh_admin ${admin ? 'verdadeiro' : 'com erro'})`);
    if (admin && got.adminHref !== `${base}admin/`) problem(`o link "Administração" leva a ${got.adminHref}`);
    if (rpc('eh_admin').length !== 1) problem(`o eh_admin saiu ${rpc('eh_admin').length} vez(es)`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (rel === CONTA_REL && viewer === 'com sessão') {
    login(BIA);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a conta não abriu');
    const bia = await ev(page, STATE);
    if (bia.content !== true || bia.admin !== false || bia.email !== BIA.email) problem(`a conta de quem não é admin: ${JSON.stringify(bia)}`);
    const text = await ev(page, "document.querySelector('#pg p.muted').textContent");
    if (text !== `Você entrou como ${BIA.email}.`) problem(`o texto de quem entrou: ${JSON.stringify(text)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'conta excluir') {
    login(EVA);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a conta da Eva não abriu');
    // o "Cancelar" da primeira e o da segunda não pedem nada
    await pressOn(page, '#btn-excluir');
    const one = await dialog(page);
    if (!one || !one.text.includes('Tem certeza que quer excluir sua conta?') || one.ok !== 'Quero excluir' || one.cancel !== 'Cancelar') problem(`a primeira confirmação: ${JSON.stringify(one)}`);
    await answer(page, '.ui-dlg-cancelar');
    await pressOn(page, '#btn-excluir');
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    const two = await dialog(page);
    if (!two || !two.text.includes('Confirme mais uma vez') || two.ok !== 'Excluir definitivamente') problem(`a segunda confirmação: ${JSON.stringify(two)}`);
    await answer(page, '.ui-dlg-cancelar');
    await sleep(300);
    if (rpc('excluir_minha_conta').length) problem('o "Cancelar" pediu a exclusão');
    // as duas confirmações; o banco recusa a primeira vez
    const confirmBoth = async () => {
      await pressOn(page, '#btn-excluir');
      await dialog(page);
      await answer(page, '.ui-dlg-ok');
      await dialog(page);
      await answer(page, '.ui-dlg-ok');
    };
    await confirmBoth();
    const busy = await page.waitFor("document.getElementById('btn-excluir').disabled", 300).then(() => true, () => false);
    // o clique no botão desligado não abre outra pergunta nem pede de novo
    await press(page, '#btn-excluir');
    await page.waitFor("document.getElementById('msg-excluir').textContent !== ''", 8000).catch(() => {});
    const refused = await ev(page, "(() => { const m = document.getElementById('msg-excluir'); return { text: m.textContent, erro: m.classList.contains('erro'), disabled: document.getElementById('btn-excluir').disabled, dialog: !!document.querySelector('dialog.ui-dlg[open]') }; })()");
    if (!busy) problem('o botão não desligou enquanto o pedido corria');
    if (refused.text !== 'Erro: falhou de propósito' || !refused.erro || refused.disabled || refused.dialog) problem(`a recusa do banco: ${JSON.stringify(refused)}`);
    if (rpc('excluir_minha_conta').length !== 1) problem(`a exclusão recusada saiu ${rpc('excluir_minha_conta').length} vez(es)`);
    // agora o banco aceita: sai, apaga a sessão e vai ao início
    await confirmBoth();
    await page.waitFor(`location.pathname === ${JSON.stringify(base)}`, 15000).catch(() => problem('não voltou ao início depois de excluir'));
    await page.waitFor(HYDRATED, 15000).catch(() => {});
    if (rpc('excluir_minha_conta').length !== 2) problem(`a exclusão saiu ${rpc('excluir_minha_conta').length} vez(es), e devia ser 2`);
    if (!calls.some((c) => c.path === '/auth/v1/logout')) problem('depois de excluir, não saiu (logout)');
    if ((await ev(page, `localStorage.getItem(${JSON.stringify(env.SESSION_KEY)})`)) !== null) problem('depois de excluir, a sessão ficou no navegador');
    if ((await ev(page, "document.getElementById('conta-link')?.hidden")) !== true) problem('depois de excluir, o "Minha Conta" do menu continua à vista');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'conta outra aba') {
    login(GIL);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a conta do Gil não abriu');
    // outra aba entra como Helena: a sessão guardada passa a ser dela
    const h = fakeAuth.register({ user: HELENA });
    const stored = JSON.stringify({ access_token: h.access, token_type: 'bearer', expires_in: 3600, expires_at: Math.floor(Date.now() / 1000) + 3600, refresh_token: h.refreshToken, user: h.user });
    await ev(page, `localStorage.setItem(${JSON.stringify(env.SESSION_KEY)}, ${JSON.stringify(stored)})`);
    await pressOn(page, '#btn-excluir');
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    const error = await dialog(page);
    if (!error || !error.text.includes(OTHER_ACCOUNT) || error.ok !== 'Fechar') problem(`o aviso da outra conta: ${JSON.stringify(error)}`);
    if (error) await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
    await page.waitFor(`document.getElementById('conta-email')?.textContent === ${JSON.stringify(HELENA.email)}`, 15000)
      .catch(() => problem('a página não abriu de novo com a conta de agora'));
    if (rpc('excluir_minha_conta').length) problem(`a exclusão saiu com a sessão de outra conta: ${rpc('excluir_minha_conta').length}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin exclui a própria conta') {
    login(IVO);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a lista não abriu');
    await pressOn(page, `#contas-tab tr[data-uid="${IVO.id}"] [data-act=excluir]`);
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    await page.waitFor(`location.pathname === ${JSON.stringify(base)}`, 15000).catch(() => problem('não voltou ao início depois de excluir'));
    if ((await ev(page, `localStorage.getItem(${JSON.stringify(env.SESSION_KEY)})`)) !== null) problem('depois de excluir, a sessão ficou no navegador');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin relê sem rede') {
    login(JU);
    const scenario = ctx.session.scenario;
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a lista não abriu');
    const del = `#contas-tab tr[data-uid="p2-ju-a"] [data-act=excluir]`;
    await pressOn(page, del);
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    // a exclusão já saiu (o servidor a segura até a sessão vencer): a sessão vence e a renovação cai por rede
    if (!(await waitUntil(() => rpc('admin_excluir_conta').length === 1, 3000))) problem('a exclusão não saiu');
    scenario.refresh = 'rede';
    await ev(page, `(() => { const k = ${JSON.stringify(env.SESSION_KEY)}; const s = JSON.parse(localStorage.getItem(k)); s.expires_at = Math.floor(Date.now() / 1000) - 10; localStorage.setItem(k, JSON.stringify(s)); })()`);
    juGate(fakeAuth).release();
    const error = await dialog(page);
    if (!error || !error.text.includes(UNREACHABLE) || error.ok !== 'Fechar') problem(`o aviso sem rede pelo diálogo: ${JSON.stringify(error)}`);
    if (error) await answer(page, '.ui-dlg-ok');
    if (await ev(page, `!!document.querySelector('#contas-tab tr[data-uid="p2-ju-a"]')`)) problem('a linha excluída ficou na tabela depois da releitura sem rede');
    if (rpc('admin_listar_contas').length !== 1) problem(`a lista saiu ${rpc('admin_listar_contas').length} vez(es) sem rede`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin troca de conta') {
    login(MAX);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a lista não abriu');
    const before = await ev(page, STATE);
    if (before.content !== true || !(await ev(page, "!!document.querySelector('#contas-tab tr[data-uid=\"p2-max-a\"]')"))) problem(`a tabela do Max não abriu: ${JSON.stringify(before)}`);
    // a outra aba, do mesmo navegador, grava a sessão: o `storage` só chega às outras abas
    const { page: other } = await env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}marcadores/`, await env.newTab(env.contextId, ctx));
    const stored = (p) => { const r = fakeAuth.register({ user: p }); return JSON.stringify({ access_token: r.access, token_type: 'bearer', expires_in: 3600, expires_at: Math.floor(Date.now() / 1000) + 3600, refresh_token: r.refreshToken, user: r.user }); };
    const setSession = (p) => other.eval(`localStorage.setItem(${JSON.stringify(env.SESSION_KEY)}, ${JSON.stringify(stored(p))})`);
    // a Nina (admin, `eh_admin` lento) e logo depois a Bia (não admin): a tabela some na hora
    await setSession(NINA);
    await page.waitFor("document.getElementById('pg').hidden", 5000).catch(() => problem('a tabela não sumiu com a troca de conta'));
    await setSession(BIA);
    await page.waitFor("!document.getElementById('negado').hidden", 8000).catch(() => problem('a troca para quem não é admin não deu "Acesso restrito."'));
    // a releitura da Nina responde depois (1,5 s): ela é velha e não escreve
    if (!(await waitUntil(() => rpc('eh_admin').length >= 3, 5000))) problem(`o eh_admin não foi relido nas duas trocas: ${rpc('eh_admin').length}`);
    await sleep(2000);
    const after = await ev(page, STATE);
    const rows = await ev(page, "[...document.querySelectorAll('#contas-tab tr[data-uid]')].filter((r) => r.offsetParent).map((r) => r.dataset.uid)");
    if (after.denied !== true || after.content !== false || rows.length) problem(`depois da releitura velha: ${JSON.stringify({ ...after, rows })}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin duas exclusões') {
    login(LEO);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a lista não abriu');
    const del = (uid) => `#contas-tab tr[data-uid="${uid}"] [data-act=excluir]`;
    await pressOn(page, del('p2-leo-a'));
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    // a releitura começou e demora: todos os "Excluir" desligados, e o clique na outra linha não pergunta
    if (!(await waitUntil(() => rpc('admin_listar_contas').length === 2, 5000))) problem('a releitura não começou');
    const all = await ev(page, "[...document.querySelectorAll('#contas-tab [data-act=excluir]')].map((b) => b.disabled)");
    if (!all.length || all.some((d) => !d)) problem(`os "Excluir" durante a releitura: ${JSON.stringify(all)}`);
    await press(page, del('p2-leo-b'));
    const second = await page.waitFor("!!document.querySelector('dialog.ui-dlg[open]')", 300).then(() => true, () => false);
    if (second) {
      problem('o "Excluir" de outra linha perguntou durante a releitura');
      await answer(page, '.ui-dlg-ok');
    }
    await page.waitFor(`!document.querySelector(${JSON.stringify(del('p2-leo-a'))})`, 8000).catch(() => problem('a conta excluída não saiu da lista'));
    await sleep(2000);
    const rows = await ev(page, "[...document.querySelectorAll('#contas-tab tbody tr')].map((r) => r.dataset.uid)");
    if (JSON.stringify(rows) !== JSON.stringify([LEO.id, 'p2-leo-b'])) problem(`a lista depois das releituras: ${JSON.stringify(rows)}`);
    const enabled = await ev(page, "[...document.querySelectorAll('#contas-tab [data-act=excluir]')].every((b) => !b.disabled)");
    if (!enabled) problem('os "Excluir" não voltaram depois da releitura');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin define admin') {
    login(RUI);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a lista não abriu');
    const btn = (uid) => `#contas-tab tr[data-uid="${uid}"] [data-act=admin]`;
    const look = (uid) => ev(page, `((b) => b && [b.textContent, b.disabled, document.getElementById(b.getAttribute('aria-describedby') ?? '')?.textContent ?? ''])(document.querySelector(${JSON.stringify(btn(uid))}))`);
    const is = async (uid, want, why) => { const got = await look(uid); if (JSON.stringify(got) !== JSON.stringify(want)) problem(`${why}: ${JSON.stringify(got)}`); };
    const sent = () => rpc('admin_definir_admin').map((c) => c.body);
    await is(RUI.id, ['Tirar admin', true, 'Esta é a única conta de admin: promova outra antes.'], 'a única conta de admin');
    await is('p2-rui-a', ['Tornar admin', false, ''], 'quem não é admin');
    // a pergunta: quem é, e o foco no "Cancelar"
    await pressOn(page, btn('p2-rui-a'));
    const ask = await dialog(page);
    if (!ask?.text.includes('Zé <b> (p2-rui-a@exemplo.invalid)') || ask.ok !== 'Tornar admin') problem(`a pergunta: ${JSON.stringify(ask)}`);
    if (!(await ev(page, "document.activeElement?.classList.contains('ui-dlg-cancelar')"))) problem('o foco da pergunta não está no "Cancelar"');
    await answer(page, '.ui-dlg-cancelar');
    await sleep(200);
    if (sent().length) problem('o "Cancelar" mudou o admin');
    // confirmar, com um segundo clique enquanto o pedido corre
    const lists = rpc('admin_listar_contas').length;
    await pressOn(page, btn('p2-rui-a'));
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    await page.waitFor(`document.querySelector(${JSON.stringify(btn('p2-rui-a'))}).disabled`, 300).catch(() => problem('o botão não se apagou enquanto o pedido corre'));
    await press(page, btn('p2-rui-a'));
    await page.waitFor(`document.querySelector(${JSON.stringify(btn('p2-rui-a'))})?.textContent === 'Tirar admin'`, 8000).catch(() => problem('a lista relida não mostra o admin novo'));
    if (JSON.stringify(sent()) !== JSON.stringify([JSON.stringify({ p_uid: 'p2-rui-a', p_admin: true })])) problem(`o pedido: ${JSON.stringify(sent())}`);
    if (rpc('admin_listar_contas').length !== lists + 1) problem('a lista não foi relida uma vez');
    await is(RUI.id, ['Tirar admin', true, 'Você não pode tirar o próprio admin: peça a outro admin.'], 'com outro admin, a própria linha');
    // tirar
    await pressOn(page, btn('p2-rui-a'));
    if (!(await dialog(page))?.text.includes('Tirar o admin de Zé <b> (p2-rui-a@exemplo.invalid)?')) problem('a pergunta de tirar');
    await answer(page, '.ui-dlg-ok');
    await page.waitFor(`document.querySelector(${JSON.stringify(btn('p2-rui-a'))})?.textContent === 'Tornar admin'`, 8000).catch(() => problem('o admin tirado continua na lista'));
    // a recusa do banco, em palavras, e a lista de novo
    await pressOn(page, btn('p2-rui-some'));
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    const no = await dialog(page);
    if (!no?.text.includes('Essa conta não existe mais.')) problem(`a recusa: ${JSON.stringify(no)}`);
    const before = rpc('admin_listar_contas').length;
    await answer(page, '.ui-dlg-ok');
    if (!(await waitUntil(() => rpc('admin_listar_contas').length === before + 1, 8000))) problem('a recusa não releu a lista');
    if (sent().length !== 3) problem(`os pedidos: ${JSON.stringify(sent())}`);
    if (await ev(page, "!!document.querySelector('#contas-tab b')")) problem('o HTML do nome virou elemento');
    if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, 'admin.png'), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin com dona') {
    login(LIA);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a lista não abriu');
    const off = (why) => ev(page, `[...document.querySelectorAll('#contas-tab tr[data-uid="p2-lia-dona"] [data-act]')].map((b) => [b.textContent, b.disabled, document.getElementById(b.getAttribute('aria-describedby') ?? '')?.textContent ?? ''])`).then((got) => {
      const text = 'Esta é a conta dona do site: ninguém tira o admin dela nem a exclui.';
      if (JSON.stringify(got) !== JSON.stringify([['Tirar admin', true, text], ['Excluir', true, text]])) problem(`a linha da dona, ${why}: ${JSON.stringify(got)}`);
    });
    await off('ao abrir');
    for (const act of ['admin', 'excluir']) await press(page, `#contas-tab tr[data-uid="p2-lia-dona"] [data-act=${act}]`);
    await sleep(200);
    if (await ev(page, "!!document.querySelector('.ui-dlg-cancelar')")) problem('o botão apagado abriu a pergunta');
    await pressOn(page, '#contas-tab tr[data-uid="p2-lia-a"] [data-act=excluir]');
    await dialog(page);
    await answer(page, '.ui-dlg-cancelar');
    await page.waitFor(`!document.querySelector('#contas-tab tr[data-uid="p2-lia-a"] [data-act=excluir]').disabled`, 3000).catch(() => problem('o "Cancelar" não religou as outras linhas'));
    await off('depois de cancelar outra');
    if (rpc('admin_definir_admin').length || rpc('admin_excluir_conta').length) problem('algum pedido saiu');
    if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, 'admin-dona.png'), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin não admin' || viewer === 'admin eh_admin falha') {
    login(viewer === 'admin não admin' ? BIA : CAIO);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a página não saiu do "Carregando…"');
    const got = await ev(page, STATE);
    if (got.denied !== true || got.content !== false) problem(`"Acesso restrito." e a lista escondida: ${JSON.stringify(got)}`);
    if (rpc('admin_listar_contas').length) problem('quem não é admin pediu a lista das contas');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'admin com o banco recusando') {
    login(DUDA);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a página não saiu do "Carregando…"');
    const got = await ev(page, STATE);
    const rows = await ev(page, "document.querySelectorAll('#contas-tab tbody tr').length");
    if (got.content !== true || rows !== 0) problem(`com o banco devolvendo a lista vazia, nenhuma conta aparece: ${JSON.stringify({ got, rows })}`);
    // a exclusão pedida à mão: o servidor falso recusa, como a `admin_excluir_conta` (`migracao-3.sql:57`)
    const answer = await ev(page, `fetch(${JSON.stringify(`${fakeAuth.url}/rest/v1/rpc/admin_excluir_conta`)}, { method: 'POST', headers: { 'content-type': 'application/json', apikey: document.querySelector('meta[name="centelha-supabase-anon"]')?.content ?? '', authorization: 'Bearer ' + JSON.parse(localStorage.getItem(${JSON.stringify(env.SESSION_KEY)})).access_token }, body: JSON.stringify({ p_uid: ${JSON.stringify(ANA.id)} }) }).then((r) => r.status)`);
    if (answer !== 400) problem(`o servidor falso não recusou a exclusão: ${answer}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (rel === ADMIN_REL && viewer === 'com sessão') {
    login(ANA);
    const { page, hydrateMs } = await open(rel);
    if (!(await ready(page))) problem('a lista não abriu');
    const ROWS = `[...document.querySelectorAll('#contas-tab tbody tr')].map((r) => ({ uid: r.dataset.uid, label: r.dataset.label, cells: [...r.cells].map((c) => c.textContent), html: r.cells[0].innerHTML }))`;
    const rows = await ev(page, ROWS);
    const want = [
      { uid: ANA.id, label: ANA.email, cells: ['Ana', `${ANA.email} (você)`, '02/01/2026', '★', 'Tirar admin Esta é a única conta de admin: promova outra antes. Excluir'], html: 'Ana' },
      { uid: 'p2-conta-xss', label: 'ze"<i>@exemplo.invalid', cells: ['<b>Zé</b>', 'ze"<i>@exemplo.invalid', '', '', 'Tornar admin Excluir'], html: '&lt;b&gt;Zé&lt;/b&gt;' },
      { uid: 'p2-conta-sem-nome', label: 'sem@exemplo.invalid', cells: ['', 'sem@exemplo.invalid', '04/03/2026', '', 'Tornar admin Excluir'], html: '' },
      { uid: 'p2-conta-recusa', label: 'recusa@exemplo.invalid', cells: ['Recusa', 'recusa@exemplo.invalid', '06/05/2026', '', 'Tornar admin Excluir'], html: 'Recusa' },
    ];
    if (JSON.stringify(rows) !== JSON.stringify(want)) problem(`a tabela: ${JSON.stringify(rows)}`);
    if (await ev(page, "!!document.querySelector('#contas-tab b, #contas-tab i')")) problem('o HTML do nome ou do e-mail virou elemento');
    const del = (uid) => `#contas-tab tr[data-uid="${uid}"] [data-act=excluir]`;
    // "Cancelar" não pede nada
    await pressOn(page, del('p2-conta-sem-nome'));
    const ask = await dialog(page);
    if (!ask || !ask.text.includes('Excluir a conta sem@exemplo.invalid e todos os dados dela?') || ask.ok !== 'Excluir') problem(`a pergunta do "Excluir": ${JSON.stringify(ask)}`);
    await answer(page, '.ui-dlg-cancelar');
    await sleep(200);
    if (rpc('admin_excluir_conta').length) problem('o "Cancelar" pediu a exclusão');
    // "Excluir", e o segundo clique enquanto o pedido corre
    const lists = rpc('admin_listar_contas').length;
    await pressOn(page, del('p2-conta-sem-nome'));
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    const busy = await page.waitFor(`document.querySelector(${JSON.stringify(del('p2-conta-sem-nome'))}).disabled`, 300).then(() => true, () => false);
    await press(page, del('p2-conta-sem-nome'));
    const second = await page.waitFor("!!document.querySelector('dialog.ui-dlg[open]')", 300).then(() => true, () => false);
    await page.waitFor(`!document.querySelector(${JSON.stringify(del('p2-conta-sem-nome'))})`, 8000).catch(() => problem('a conta excluída não saiu da lista'));
    if (!busy || second) problem(`o botão desligado enquanto o pedido corre: ${JSON.stringify({ busy, second })}`);
    const sent = rpc('admin_excluir_conta');
    if (sent.length !== 1 || sent[0].body !== JSON.stringify({ p_uid: 'p2-conta-sem-nome' })) problem(`o pedido da exclusão: ${JSON.stringify(sent)}`);
    // A linha sai antes da releitura (tarefa 128): espera a lista ser pedida de novo, em vez de olhar na hora.
    if (!(await waitUntil(() => rpc('admin_listar_contas').length === lists + 1, 8000))) problem('a lista não foi lida de novo depois de excluir');
    // o banco recusa: o diálogo de erro, e o botão volta
    await pressOn(page, del('p2-conta-recusa'));
    await dialog(page);
    await answer(page, '.ui-dlg-ok');
    const error = await dialog(page);
    if (!error || !error.text.includes('Erro: nao permitido') || error.ok !== 'Fechar' || error.cancel !== null) problem(`o erro do banco: ${JSON.stringify(error)}`);
    await answer(page, '.ui-dlg-ok');
    const back = await ev(page, `document.querySelector(${JSON.stringify(del('p2-conta-recusa'))})?.disabled`);
    if (back !== false) problem(`o "Excluir" recusado não voltou: ${back}`);
    // o diálogo de erro só abre com a resposta do banco: a contagem já está completa (tarefa 128)
    const sentAll = rpc('admin_excluir_conta').length;
    if (sentAll !== 2) problem(`os pedidos de exclusão: ${sentAll} (eram 2, a que passou e a recusada)`);
    return `ilhas em ${hydrateMs} ms`;
  }

  problem('entrada desconhecida');
  return '';
}
