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
//                      código recusado (a mensagem de erro e o botão de volta), "Ver ficha resumida" (o
//                      "abrindo…", o card no modal com o HTML da ficha como texto, os números do motor, o foco,
//                      Esc, o pacote e os dados só depois do clique e uma vez, a ficha que não abre, e o pacote
//                      que não carrega dizendo que não deu), o duplo clique em "+ Novo
//                      Personagem" que cria uma ficha só e vai para ela, e a mesa criada com o texto como foi
//                      escrito, indo para o Escudo. As páginas de destino (`personagem`, `mesa`) ainda não existem
//                      no Rust: a prova as responde com uma página vazia e confere só o endereço. Os retratos
//                      (tarefa 104): um pedido só de assinatura para a lista inteira, com os dois caminhos, e o
//                      enquadramento salvo (ou o padrão) no estilo da imagem;
//   com sessão, sem assinatura
//                      o Storage recusa o lote: as fichas aparecem com o `◈`, sem aviso, como no site atual.
import { groupCharacters, memberRole } from './p2-mesa.mjs';
import { NO_CONFIG_HEADER, fakeUser } from './p2-sessao.mjs';

export const MESAS_REL = 'mesas/';
export const MESAS_ENTRIES = [
  { rel: MESAS_REL, part: null, viewer: 'sem configuração' },
  { rel: MESAS_REL, part: null, viewer: 'sem sessão' },
  { rel: MESAS_REL, part: null, viewer: 'com sessão' },
  { rel: MESAS_REL, part: null, viewer: 'com sessão, sem assinatura' },
];

/** A recusa que a entrada "com sessão, sem assinatura" provoca de propósito (tarefa 104). */
export function expectedFailure(viewer, url, text, fakeUrl) {
  return viewer === 'com sessão, sem assinatura' && !!url?.startsWith(`${fakeUrl}/storage/v1/object/sign/personagens`) && /status of 500/.test(text);
}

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
      { id: 'p2-ficha-3', nome: 'Bruma', conceito: null, imagem_path: `${user.id}/bruma.png`, imagem_pos: null, mesa_id: null, mesa: null },
    ],
    members: [
      { papel: 'mestre', mesa: { id: 'p2-mesa-1', nome: 'Mesa do Norte', descricao: 'Às sextas', codigo_convite: 'ABC123', mestre_id: user.id } },
      { papel: 'jogador', mesa: { id: 'p2-mesa-2', nome: 'Mesa <do Sul>', descricao: null, codigo_convite: 'ZZZ999', mestre_id: 'outra-pessoa' } },
    ],
  };
}

/** A ficha da primeira ficha da lista, para o card: HTML no conceito e no jogador, que o card escapa. */
const SUMMARY_SHEET = {
  id: { nome: 'Outro nome', conceito: '<img src=x onerror="window.__p2xss=1">', jogador: '<b>Ana</b>' },
  raca: 'humano', attrs: { forca: 3, destreza: 2, vigor: 2 }, skills: { armas: 2 }, centelha: 2, willpower: 3,
};

const routed = new WeakSet();
/** As rotas das tabelas e do Storage, uma vez por servidor falso (o `p2-mesa.mjs` também as usa). */
export function addRoutes(fakeAuth) {
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  const mine = (session) => (session ? data(session.user) : null);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  // as fichas de uma mesa (`mesa_id` na consulta) são do Grupo, no `p2-mesa.mjs`; sem ele, as minhas de `mesas/`
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/personagens' && !q?.id, ({ entry, session }) => {
    if (!session) return denied;
    if (entry.query.mesa_id) return groupCharacters(entry, session);
    return { json: mine(session).chars };
  });
  // "Ver ficha resumida": a ficha da primeira (com HTML no conceito e no jogador), e um erro na segunda.
  // A leitura demora um pouco, para a prova ver o "abrindo…".
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/personagens' && q?.select === 'ficha', async ({ entry, session }) => {
    if (!session) return denied;
    await new Promise((ok) => setTimeout(ok, 400));
    if (entry.query.id === 'eq.p2-ficha-1') return { json: [{ ficha: SUMMARY_SHEET }] };
    return { status: 500, json: { code: 'XX000', details: null, hint: null, message: 'falhou de propósito' } };
  });
  // o papel numa mesa (`mesa_id` e `user_id` na consulta) é do `p2-mesa.mjs`; sem eles, a lista de `mesas/`
  fakeAuth.route('GET', (p) => p === '/rest/v1/mesa_membros', ({ entry, session }) => {
    if (!session) return denied;
    if (entry.query.mesa_id) return memberRole(entry, session);
    return { json: mine(session).members };
  });
  fakeAuth.route('POST', (p) => p === '/storage/v1/object/sign/personagens', ({ entry, session }) => {
    if (!session) return denied;
    if (session.user.user_metadata?.nome === 'Bia') return { status: 500, json: { statusCode: '500', error: 'Internal', message: 'falhou de propósito' } };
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
    // o site do CI é montado com a configuração: o `#setup` sai do servidor escondido e é o script que o mostra, quando
    // vê que ela falta. O texto de partida é lido depois disso, senão a comparação pega o aviso chegando (tarefa 128).
    await page.waitFor("!document.getElementById('setup').hidden", 5000).catch(() => problem('o aviso da configuração não apareceu'));
    // e o texto dele já no innerText: com as abas em paralelo, o atributo saía antes de o texto entrar (tarefa 134)
    await page.waitFor("document.body.innerText.includes('Área de contas ainda não configurada.')", 5000).catch(() => problem('o texto do aviso da configuração não apareceu'));
    const before = await ev(page, 'document.body.innerText');
    await sleep(500);
    const got = await ev(page, STATE);
    if (got.setup !== true || got.loading !== false || got.content !== false) problem(`o aviso à vista, o "Carregando…" e as colunas escondidos: ${JSON.stringify(got)}`);
    if (got.tabs.length !== 2 || got.tabs.includes(false)) problem(`as abas apontam para painéis que não existem: ${JSON.stringify(got.tabs)}`);
    if (got.wasm.some((w) => w !== 'centelha_web_bg.wasm')) problem(`WebAssembly além do comum: ${got.wasm}`);
    if (packageRequests.length) problem('sem a configuração a página baixou o pacote da conta');
    if (calls.length) problem(`sem a configuração a página pediu ao servidor: ${JSON.stringify(calls)}`);
    if ((await ev(page, 'document.body.innerText')) !== before) problem(`sem a configuração o texto da página mudou: ${JSON.stringify(before)} → ${JSON.stringify(await ev(page, 'document.body.innerText'))}`);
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

  if (viewer === 'com sessão, sem assinatura') {
    const user = fakeUser('Bia');
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
    const { page, hydrateMs } = await open(rel);
    await page.waitFor("!document.getElementById('mesas-conteudo').hidden && document.querySelectorAll('#lista-pers .pers-card').length > 0", 15000)
      .catch(() => problem('as listas não apareceram'));
    const got = await ev(page, `(() => ({
      cards: [...document.querySelectorAll('#lista-pers .pers-card')].map((c) => [c.querySelector('.pc-vazio')?.textContent ?? null, c.querySelector('img')?.getAttribute('src') ?? null, c.querySelector('.pc-resumo')?.dataset.img ?? null]),
      msg: document.getElementById('msg').textContent, erro: !!document.querySelector('#lista-pers .erro'),
    }))()`);
    if (JSON.stringify(got.cards) !== JSON.stringify([['◈', null, ''], ['◈', null, ''], ['◈', null, '']]) || got.msg || got.erro) problem(`a assinatura recusada deixa o ◈, sem aviso: ${JSON.stringify(got)}`);
    const signs = calls.filter((x) => x.method === 'POST' && x.path === '/storage/v1/object/sign/personagens');
    if (signs.length !== 1) problem(`os pedidos de assinatura: ${JSON.stringify(signs)}`);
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
  if (got.nPers !== '3' || got.nMesas !== '2') say('as contagens das abas');
  const [a, b, c3] = got.pers;
  if (c3?.nome !== 'Bruma' || c3?.img !== `${fakeAuth.url}/storage/v1/object/sign/personagens/${user.id}/bruma.png?token=p2`) say('o segundo cartão com retrato');
  // os retratos da lista: um pedido só de assinatura, com os dois caminhos, e o enquadramento de cada um (R31, R32)
  const signs = calls.filter((x) => x.method === 'POST' && x.path === '/storage/v1/object/sign/personagens');
  const signed = signs.map((x) => JSON.parse(x.body || '{}'));
  if (signs.length !== 1 || JSON.stringify(signed[0]?.paths) !== JSON.stringify([`${user.id}/ayla.png`, `${user.id}/bruma.png`]) || signed[0]?.expiresIn !== 3600) problem(`a assinatura dos retratos em lote: ${JSON.stringify(signed)}`);
  const styles = await ev(page, "[...document.querySelectorAll('#lista-pers .pers-card img')].map((i) => i.getAttribute('style'))");
  if (JSON.stringify(styles) !== JSON.stringify(['object-position:30% 40%;transform-origin:30% 40%;transform:scale(1.2)', 'object-position:50% 50%;transform-origin:50% 50%;transform:scale(1)'])) problem(`o enquadramento dos retratos: ${JSON.stringify(styles)}`);
  if (a?.nome !== 'Ayla' || a?.conceito !== 'Bardo' || a?.onde !== 'Mesa do Norte' || a?.href !== `${base}personagem?id=p2-ficha-1` || a?.img !== `${fakeAuth.url}/storage/v1/object/sign/personagens/${user.id}/ayla.png?token=p2`) say('o cartão da ficha com retrato');
  if (b?.nome !== 'Sem nome' || b?.onde !== 'Ficha avulsa' || !b?.vazio || b?.img !== null) say('o cartão da ficha sem nome nem retrato');
  if (!got.pers.every((p) => p.resumo)) say('cada ficha com o botão "Ver ficha resumida"');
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

  // "Ver ficha resumida" (tarefa 072): o botão mostra que abre, a ficha e o pacote chegam juntos, o card abre
  // no modal com o texto da ficha escapado, Esc fecha; a segunda ficha dá erro na linha de mensagem.
  const BTN = (n) => `document.querySelectorAll('#lista-pers .pc-resumo')[${n}]`;
  await ev(page, `${BTN(0)}.click()`);
  const opening = await ev(page, `({ text: ${BTN(0)}.textContent, off: ${BTN(0)}.disabled })`);
  if (opening.text !== 'abrindo…' || !opening.off) problem(`o botão enquanto abre: ${JSON.stringify(opening)}`);
  await page.waitFor("!document.getElementById('fr-modal').hidden && !!document.querySelector('#fr-body .fr-card')", 20000)
    .catch(() => problem('o card da ficha resumida não abriu'));
  const card = await ev(page, `(() => {
    const b = document.getElementById('fr-body');
    const t = (s) => b.querySelector(s)?.textContent ?? null;
    return { nome: t('.fr-nome'), con: t('.fr-con'), badges: [...b.querySelectorAll('.fr-badge')].map((e) => e.textContent),
      injected: b.querySelectorAll('.fr-corpo img').length, xss: window.__p2xss ?? null,
      vida: [...b.querySelectorAll('.fr-stats div')].find((d) => d.querySelector('dt')?.textContent === 'Vida')?.querySelector('dd')?.textContent ?? null,
      retrato: b.querySelector('.fr-arte img')?.getAttribute('src') ?? null, cent: [b.querySelector('.fr-cent')?.title ?? null, b.querySelectorAll('.fr-cent .cent-desenho path').length],
      foco: document.activeElement?.classList.contains('fr-x') ?? false, overflow: document.body.style.overflow,
      btn: { text: ${BTN(0)}.textContent, off: ${BTN(0)}.disabled } };
  })()`);
  const cardSay = (m) => problem(`${m}: ${JSON.stringify(card)}`);
  if (card.nome !== 'Ayla') cardSay('o nome do card é o da lista');
  if (card.con !== '<img src=x onerror="window.__p2xss=1">' || card.injected !== 0 || card.xss !== null) cardSay('o HTML da ficha tem de sair como texto');
  if (JSON.stringify(card.badges) !== JSON.stringify(['Humano', 'Mesa do Norte', '<b>Ana</b>'])) cardSay('as etiquetas: a raça, a mesa e o jogador escapado');
  if (!/^\d+$/.test(card.vida ?? '')) cardSay('a Vida do motor');
  if (!card.retrato?.startsWith(`${fakeAuth.url}/storage/v1/object/sign/personagens/`) || !/^Centelha [0-6]$/.test(card.cent[0]) || card.cent[1] !== (+card.cent[0].slice(9) || 6)) cardSay('o retrato assinado e o símbolo da Centelha');
  if (!card.foco || card.overflow !== 'hidden') cardSay('o foco no fechar e a página travada atrás do modal');
  if (card.btn.text !== 'Ver ficha resumida' || card.btn.off) cardSay('o botão de volta ao normal');
  // o Tab fica no modal (diferença de propósito, acessibilidade)
  await ev(page, "document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }))");
  await ev(page, "document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: true, bubbles: true, cancelable: true }))");
  const trapped = await ev(page, "document.getElementById('fr-modal').contains(document.activeElement)");
  if (!trapped) problem('o Tab saiu do modal aberto');
  await ev(page, "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
  const closed = await ev(page, `({ hidden: document.getElementById('fr-modal').hidden, overflow: document.body.style.overflow, foco: document.activeElement === ${BTN(0)} })`);
  if (!closed.hidden || closed.overflow !== '' || !closed.foco) problem(`Esc fecha o modal e devolve o foco ao botão que o abriu: ${JSON.stringify(closed)}`);
  // reabre e fecha pelo fundo: o foco volta do mesmo jeito
  await ev(page, `${BTN(0)}.click()`);
  await page.waitFor("!document.getElementById('fr-modal').hidden && !!document.querySelector('#fr-body .fr-card')", 20000).catch(() => problem('o card não reabriu'));
  await page.waitFor(`!${BTN(0)}.disabled`, 5000).catch(() => {});
  await ev(page, "document.querySelector('#fr-modal .fr-back').click()");
  const back = await ev(page, `({ hidden: document.getElementById('fr-modal').hidden, foco: document.activeElement === ${BTN(0)} })`);
  if (!back.hidden || !back.foco) problem(`o fundo fecha o modal e devolve o foco: ${JSON.stringify(back)}`);
  await ev(page, `${BTN(1)}.click()`);
  await page.waitFor("document.getElementById('msg').textContent.startsWith('Erro ao abrir a ficha')", 15000).catch(() => {});
  const failed = await ev(page, `({ msg: document.getElementById('msg').textContent, erro: document.getElementById('msg').classList.contains('erro'), hidden: document.getElementById('fr-modal').hidden, text: ${BTN(1)}.textContent, off: ${BTN(1)}.disabled })`);
  if (failed.msg !== 'Erro ao abrir a ficha: falhou de propósito' || !failed.erro || !failed.hidden || failed.text !== 'Ver ficha resumida' || failed.off) problem(`a ficha que não abre: ${JSON.stringify(failed)}`);
  const cardWasm = (await ev(page, STATE)).wasm.sort();
  if (JSON.stringify(cardWasm) !== JSON.stringify(['centelha_conta_bg.wasm', 'centelha_ficha_card_bg.wasm', 'centelha_web_bg.wasm'])) problem(`os WebAssembly depois do clique: ${cardWasm}`);
  const dataReads = await ev(page, "performance.getEntriesByType('resource').filter((r) => r.name.endsWith('dados/ficha-card.json')).length");
  if (dataReads !== 1) problem(`o arquivo de dados do card foi buscado ${dataReads} vezes, e devia ser 1`);
  const sheetReads = calls.filter((c) => c.method === 'GET' && c.path === '/rest/v1/personagens').length - 1;
  if (sheetReads !== 3) problem(`as leituras da ficha: ${sheetReads}, e deviam ser 3 (duas aberturas e o erro)`);

  // o pacote do card que não carrega (numa aba à parte): a página diz que não deu, e o botão volta
  {
    const broken = await open(rel);
    await broken.page.waitFor("document.querySelectorAll('#lista-pers .pc-resumo').length > 0", 15000).catch(() => problem('a página não reabriu'));
    await broken.page.send('Network.setBlockedURLs', { urls: ['*centelha_ficha_card*'] });
    await ev(broken.page, `${BTN(0)}.click()`);
    await broken.page.waitFor("document.getElementById('msg').classList.contains('erro')", 15000).catch(() => {});
    const dead = await ev(broken.page, `({ msg: document.getElementById('msg').textContent, hidden: document.getElementById('fr-modal').hidden, text: ${BTN(0)}.textContent, off: ${BTN(0)}.disabled })`);
    if (dead.msg !== 'Não deu para abrir a ficha resumida. Confira a conexão e tente de novo.' || !dead.hidden || dead.text !== 'Ver ficha resumida' || dead.off) problem(`o pacote do card que não carrega: ${JSON.stringify(dead)}`);
  }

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
