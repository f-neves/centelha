// As entradas de `mesas/` na Prova 2 (tarefa 068): a página que pede login, contra o servidor de contas falso do
// `p2-sessao.mjs`, com as tabelas e o Storage respondidos por rotas acrescentadas aqui. Nenhuma conta de verdade;
// nenhum pedido para fora da máquina.
//
// O `hydration.mjs` põe `MESAS_ENTRIES` na fila no lugar da entrada simples da página (que, sem sessão, só iria
// para `entrar/`) e chama `checkMesasPart`. O que cada entrada prova:
//
//   sem configuração   sem os `<meta>` da configuração: o aviso de contas à vista, o "Carregando…" e as colunas
//                      escondidos, nenhum pacote da conta, nenhum pedido ao servidor e o texto parado; as abas
//                      apontam para painéis que existem; nenhum WebAssembly além do comum;
//   sem sessão         a página manda para `entrar/?proximo=<caminho com a consulta>` e não lê as tabelas;
//   com sessão         as duas listas com os cartões (retrato assinado e carregado, "Sem nome", o código só para
//                      o mestre, os destinos), as contagens, as abas (clique, setas e a escolha guardada), o
//                      código recusado (a mensagem de erro e o botão de volta), o duplo clique em "+ Novo
//                      Personagem" que cria uma ficha só e vai para ela, e a mesa criada com o texto como foi
//                      escrito, indo para o Escudo. As páginas de destino (`personagem`, `mesa`) ainda não existem
//                      no Rust: a prova as responde com uma página vazia e confere só o endereço.
import { groupCharacters, memberRole } from './p2-mesa.mjs';
import { NO_CONFIG_HEADER, fakeUser } from './p2-sessao.mjs';

export const MESAS_REL = 'mesas/';
export const MESAS_ENTRIES = [
  { rel: MESAS_REL, part: null, viewer: 'sem configuração' },
  { rel: MESAS_REL, part: null, viewer: 'sem sessão' },
  { rel: MESAS_REL, part: null, viewer: 'com sessão' },
];

/** A entrada é de `mesas/`? */
export const isMesasEntry = (rel, viewer) => rel === MESAS_REL && MESAS_ENTRIES.some((e) => e.viewer === viewer);

const TAB_KEY = 'centelha:mesas:aba';
// um PNG de 1 × 1
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');

/** As fichas e as mesas da pessoa de mentira (com um nome que precisa de escape). */
function data(user) {
  return {
    chars: [
      { id: 'p2-ficha-1', nome: 'Ayla', conceito: 'Bardo', imagem_path: `${user.id}/ayla.png`, imagem_pos: { x: 30, y: 40, z: 1.2 }, mesa_id: 'p2-mesa-1', mesa: { nome: 'Mesa do Norte' } },
      { id: 'p2-ficha-2', nome: '  ', conceito: null, imagem_path: null, imagem_pos: null, mesa_id: null, mesa: null },
    ],
    members: [
      { papel: 'mestre', mesa: { id: 'p2-mesa-1', nome: 'Mesa do Norte', descricao: 'Às sextas', codigo_convite: 'ABC123', mestre_id: user.id } },
      { papel: 'jogador', mesa: { id: 'p2-mesa-2', nome: 'Mesa <do Sul>', descricao: null, codigo_convite: 'ZZZ999', mestre_id: 'outra-pessoa' } },
    ],
  };
}

const routed = new WeakSet();
/** As rotas das tabelas e do Storage, uma vez por servidor falso (o `p2-mesa.mjs` também as usa). */
export function addRoutes(fakeAuth) {
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  const mine = (session) => (session ? data(session.user) : null);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  // as fichas de uma mesa (`mesa_id` na consulta) são do Grupo, no `p2-mesa.mjs`; sem ele, as minhas de `mesas/`
  fakeAuth.route('GET', (p) => p === '/rest/v1/personagens', ({ entry, session }) => {
    if (!session) return denied;
    if (entry.query.mesa_id) return groupCharacters(entry, session);
    return { json: mine(session).chars };
  });
  // os de uma mesa (`mesa_id` na consulta: o papel de quem abriu, ou os membros do Grupo) são do `p2-mesa.mjs`;
  // sem ele, a lista de `mesas/`
  fakeAuth.route('GET', (p) => p === '/rest/v1/mesa_membros', ({ entry, session }) => {
    if (!session) return denied;
    if (entry.query.mesa_id) return memberRole(entry, session);
    return { json: mine(session).members };
  });
  fakeAuth.route('POST', (p) => p === '/storage/v1/object/sign/personagens', ({ entry, session }) => {
    if (!session) return denied;
    const paths = JSON.parse(entry.body || '{}').paths ?? [];
    return { json: paths.map((path) => ({ error: null, path, signedURL: `/object/sign/personagens/${path}?token=p2` })) };
  });
  fakeAuth.route('GET', (p) => p.startsWith('/storage/v1/object/sign/personagens/'), () => ({ raw: PNG, type: 'image/png' }), { open: true });
  // a ficha nova demora um pouco: o segundo clique chega enquanto o primeiro espera
  fakeAuth.route('POST', (p) => p === '/rest/v1/personagens', async ({ session }) => {
    if (!session) return denied;
    await new Promise((ok) => setTimeout(ok, 400));
    return { status: 201, json: { id: 'p2-ficha-nova' } };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/criar_mesa', ({ session }) => (session ? { json: { id: 'p2-mesa-nova', nome: 'x' } } : denied));
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/entrar_na_mesa', ({ entry, session }) => {
    if (!session) return denied;
    const code = JSON.parse(entry.body || '{}').p_codigo;
    return code === 'ZZZ999' ? { json: { id: 'p2-mesa-2' } } : { status: 400, json: { code: 'P0001', details: null, hint: null, message: 'codigo invalido' } };
  });
}

/**
 * Roda a entrada `viewer`. `env`: `{ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }`.
 * Os problemas vão para `ctx.problems`; devolve o resumo da linha da página.
 */
export async function checkMesasPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  addRoutes(fakeAuth);
  const problem = (m) => ctx.problems.push(`mesas ${viewer}: ${m}`);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  // o que ESTA entrada pediu ao servidor falso e ao pacote da conta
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
  // as páginas que ainda não existem no Rust: uma página vazia no lugar do 404
  const stubDestinations = async (tab) => {
    // no padrão do Fetch, `?` é um caractere qualquer: escapado, é a interrogação mesmo (sem o escape, `mesa?` pega `mesas/`)
    await tab.send('Fetch.enable', { patterns: [{ urlPattern: `*${base}personagem\\?*` }, { urlPattern: `*${base}mesa\\?*` }, { urlPattern: `*${base}mesa/grupo\\?*` }] });
    tab.on('Fetch.requestPaused', (p) => {
      tab.send('Fetch.fulfillRequest', { requestId: p.requestId, responseCode: 200, responseHeaders: [{ name: 'content-type', value: 'text/html; charset=utf-8' }], body: Buffer.from('<!doctype html><link rel="icon" href="data:,"><title>p2</title>').toString('base64') }).catch(() => {});
    });
  };
  const open = async (path, { header = false } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    await watch(tab);
    await stubDestinations(tab);
    if (header) await tab.send('Network.setExtraHTTPHeaders', { headers: { [NO_CONFIG_HEADER]: '1' } });
    return env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${path}`, tab);
  };
  const ev = (page, e) => page.eval(e);
  const STATE = `(() => {
    const shown = (id) => { const e = document.getElementById(id); return e ? !e.hidden && getComputedStyle(e).display !== 'none' : null; };
    const res = performance.getEntriesByType('resource').map((r) => r.name);
    return {
      setup: shown('setup'), loading: shown('carregando'), content: shown('mesas-conteudo'),
      wasm: res.filter((u) => u.endsWith('.wasm')).map((u) => u.split('/').pop()),
      tabs: [...document.querySelectorAll('.mf-abas [role=tab]')].map((b) => !!document.getElementById(b.getAttribute('aria-controls'))),
    };
  })()`;

  if (viewer === 'sem configuração') {
    const { page, hydrateMs } = await open(rel, { header: true });
    const before = await ev(page, 'document.body.innerText');
    await sleep(500);
    const got = await ev(page, STATE);
    if (got.setup !== true || got.loading !== false || got.content !== false) problem(`o aviso à vista, o "Carregando…" e as colunas escondidos: ${JSON.stringify(got)}`);
    if (got.tabs.length !== 2 || got.tabs.includes(false)) problem(`as abas apontam para painéis que não existem: ${JSON.stringify(got.tabs)}`);
    if (got.wasm.some((w) => w !== 'centelha_web_bg.wasm')) problem(`WebAssembly além do comum: ${got.wasm}`);
    if (packageRequests.length) problem('sem a configuração a página baixou o pacote da conta');
    if (calls.length) problem(`sem a configuração a página pediu ao servidor: ${JSON.stringify(calls)}`);
    if ((await ev(page, 'document.body.innerText')) !== before) problem('sem a configuração o texto da página mudou');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'sem sessão') {
    const { page, hydrateMs } = await open(`${rel}?aba=1`);
    const want = `?proximo=${encodeURIComponent(`${base}${rel}?aba=1`)}`;
    await page.waitFor(`location.pathname === ${JSON.stringify(`${base}entrar/`)} && location.search === ${JSON.stringify(want)}`, 15000)
      .catch(async () => problem(`não foi para entrar/${want}: está em ${await ev(page, 'location.pathname + location.search').catch(() => '?')}`));
    if (calls.some((c) => c.path.startsWith('/rest/') || c.path.startsWith('/storage/'))) problem(`sem sessão a página leu as tabelas: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  // com sessão
  const user = fakeUser('Ana');
  const scenario = fakeAuth.register({ user });
  ctx.session = { scenario, kind: 'valida' };
  const { page, hydrateMs } = await open(rel);
  await page.waitFor("!document.getElementById('mesas-conteudo').hidden && document.querySelectorAll('#lista-pers .pers-card').length > 0", 15000)
    .catch(() => problem('as listas não apareceram'));
  // o retrato tem de chegar
  await page.waitFor("(() => { const i = document.querySelector('#lista-pers img'); return !!i && i.complete && i.naturalWidth > 0; })()", 10000)
    .catch(() => problem('o retrato assinado não carregou'));
  const got = await ev(page, `(() => {
    const t = (e, s) => e.querySelector(s)?.textContent ?? null;
    const pers = [...document.querySelectorAll('#lista-pers .pers-card')].map((c) => ({ nome: t(c, '.pc-nome'), conceito: t(c, '.pc-conceito'), onde: t(c, '.pc-onde'), href: c.querySelector('.pc-alvo').getAttribute('href'), img: c.querySelector('img')?.getAttribute('src') ?? null, vazio: !!c.querySelector('.pc-vazio'), resumo: !!c.querySelector('.pc-resumo') }));
    const mesas = [...document.querySelectorAll('#lista .mesa-card')].map((c) => ({ papel: t(c, '.papel'), nome: t(c, '.mesa-nome'), desc: t(c, '.mesa-desc'), cod: t(c, '.mesa-cod code'), href: c.getAttribute('href') }));
    return { pers, mesas, nPers: document.getElementById('mf-n-pers').textContent, nMesas: document.getElementById('mf-n-mesas').textContent,
      temMesas: document.getElementById('lista').classList.contains('tem-mesas'), loading: !document.getElementById('carregando').hidden, setup: !document.getElementById('setup').hidden,
      aba: document.getElementById('mesas-conteudo').className };
  })()`);
  const say = (m) => problem(`${m}: ${JSON.stringify(got)}`);
  if (got.loading || got.setup) say('o "Carregando…" e o aviso deviam sair');
  if (got.nPers !== '2' || got.nMesas !== '2') say('as contagens das abas');
  const [a, b] = got.pers;
  if (a?.nome !== 'Ayla' || a?.conceito !== 'Bardo' || a?.onde !== 'Mesa do Norte' || a?.href !== `${base}personagem?id=p2-ficha-1` || !a?.img?.startsWith(`${fakeAuth.url}/storage/v1/object/sign/personagens/`)) say('o cartão da ficha com retrato');
  if (b?.nome !== 'Sem nome' || b?.onde !== 'Ficha avulsa' || !b?.vazio || b?.img !== null) say('o cartão da ficha sem nome nem retrato');
  if (got.pers.some((p) => p.resumo)) say('"Ver ficha resumida" só volta depois da F4a');
  const [m, j] = got.mesas;
  if (m?.papel !== 'Mestre' || m?.cod !== 'ABC123' || m?.desc !== 'Às sextas' || m?.href !== `${base}mesa?id=p2-mesa-1`) say('o cartão do mestre');
  if (j?.papel !== 'Jogador' || j?.cod !== null || j?.nome !== 'Mesa <do Sul>' || j?.href !== `${base}mesa/grupo?id=p2-mesa-2`) say('o cartão do jogador (sem código, nome escapado, vai ao Grupo)');
  if (!got.temMesas) say('a lista de mesas sem a classe tem-mesas');
  if (!/\baba-pers\b/.test(got.aba)) say('a aba padrão é a das fichas');
  const reads = (path) => calls.filter((c) => c.method === 'GET' && c.path === path).length;
  if (reads('/rest/v1/personagens') !== 1 || reads('/rest/v1/mesa_membros') !== 1) problem(`as leituras das listas: ${JSON.stringify(calls)}`);
  if (!fakeAuth.requestsFor(scenario.access).some((r) => r.path === '/rest/v1/personagens' && r.query.dono_id === `eq.${user.id}`)) problem('a leitura das fichas não levou o token e o dono');
  const wasm = (await ev(page, STATE)).wasm.sort();
  if (JSON.stringify(wasm) !== JSON.stringify(['centelha_conta_bg.wasm', 'centelha_web_bg.wasm'])) problem(`os WebAssembly da página: ${wasm}`);

  // as abas: o clique guarda a escolha; as setas trocam e levam o foco. As abas só aparecem no telefone.
  await page.send('Emulation.setDeviceMetricsOverride', { width: 375, height: 800, deviceScaleFactor: 1, mobile: true });
  await ev(page, "document.getElementById('mf-t-mesas').click()");
  const tabs = await ev(page, `({ aba: document.getElementById('mesas-conteudo').className, guardada: localStorage.getItem(${JSON.stringify(TAB_KEY)}), sel: document.getElementById('mf-t-mesas').getAttribute('aria-selected') })`);
  if (!/\baba-mesas\b/.test(tabs.aba) || tabs.guardada !== 'mesas' || tabs.sel !== 'true') problem(`o clique na aba Mesas: ${JSON.stringify(tabs)}`);
  await ev(page, "document.getElementById('mf-t-mesas').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', bubbles: true, cancelable: true }))");
  const keys = await ev(page, `({ aba: document.getElementById('mesas-conteudo').className, foco: document.activeElement?.id, tab: document.getElementById('mf-t-pers').tabIndex, outra: document.getElementById('mf-t-mesas').tabIndex })`);
  if (!/\baba-pers\b/.test(keys.aba) || keys.foco !== 'mf-t-pers' || keys.tab !== 0 || keys.outra !== -1) problem(`a seta na lista das abas: ${JSON.stringify(keys)}`);

  // o código recusado: a mensagem de erro e o botão de volta
  await ev(page, "(() => { const f = document.getElementById('form-entrar'); f.querySelector('input[name=codigo]').value = 'zzzzzz'; f.querySelector('button[type=submit]').click(); })()");
  await page.waitFor("document.getElementById('msg').classList.contains('erro')", 10000).catch(() => {});
  const refused = await ev(page, "({ msg: document.getElementById('msg').textContent, erro: document.getElementById('msg').classList.contains('erro'), off: document.querySelector('#form-entrar button[type=submit]').disabled })");
  if (!refused.erro || !refused.msg.includes('codigo invalido') || refused.off) problem(`o código recusado: ${JSON.stringify(refused)}`);
  if (!calls.some((c) => c.path === '/rest/v1/rpc/entrar_na_mesa' && c.body === '{"p_codigo":"zzzzzz"}')) problem(`o pedido de entrar: ${JSON.stringify(calls.filter((c) => c.path.includes('rpc')))}`);

  // o duplo clique em "+ Novo Personagem": uma ficha só, e a página dela
  await ev(page, "(() => { const b = document.getElementById('novo-pers'); b.click(); b.click(); })()");
  await page.waitFor(`location.pathname === ${JSON.stringify(`${base}personagem`)}`, 15000).catch(() => problem('a ficha nova não abriu'));
  if ((await ev(page, 'location.search').catch(() => null)) !== '?id=p2-ficha-nova') problem('a ficha nova abriu sem o id');
  const inserts = calls.filter((c) => c.method === 'POST' && c.path === '/rest/v1/personagens').length;
  if (inserts !== 1) problem(`o duplo clique pediu ${inserts} fichas, e devia ser 1`);

  // a mesa criada: o texto como foi escrito, e o Escudo dela
  const second = await open(rel);
  await second.page.waitFor("!document.getElementById('mesas-conteudo').hidden", 15000).catch(() => problem('a página não reabriu'));
  if (!/\baba-pers\b/.test(await ev(second.page, "document.getElementById('mesas-conteudo').className"))) problem('a aba guardada (fichas, a última escolhida) não voltou');
  await ev(second.page, "(() => { const f = document.getElementById('form-criar'); f.querySelector('input[name=nome]').value = ' Mesa nova '; f.querySelector('input[name=descricao]').value = ''; f.querySelector('button[type=submit]').click(); })()");
  await second.page.waitFor(`location.pathname === ${JSON.stringify(`${base}mesa`)} && location.search === '?id=p2-mesa-nova'`, 15000).catch(() => problem('a mesa criada não abriu o Escudo'));
  if (!calls.some((c) => c.path === '/rest/v1/rpc/criar_mesa' && c.body === '{"p_nome":" Mesa nova ","p_descricao":""}')) problem(`o pedido de criar: ${JSON.stringify(calls.filter((c) => c.path.includes('criar')))}`);
  const strays = fakeAuth.unexpected.filter((u) => !u.includes('/auth/v1/'));
  if (strays.length) problem(`pedidos que o servidor falso não esperava: ${strays.join('; ')}`);
  return `ilhas em ${hydrateMs} ms`;
}
