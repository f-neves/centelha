// As entradas das páginas da mesa na Prova 2 (tarefa G-F5): `mesa/` (o Escudo) e `mesa/grupo/` pedem login e
// rodam contra o servidor de contas falso do `p2-sessao.mjs`, com as tabelas respondidas por rotas acrescentadas
// aqui. Nenhuma conta de verdade; nenhum pedido para fora da máquina.
//
// O `hydration.mjs` tira a entrada simples das duas páginas (sem sessão ela só iria para `entrar/`), põe
// `MESA_ENTRIES` na fila e chama `checkMesaPart`. O que cada entrada prova:
//
//   sem sessão   a página manda para `entrar/?proximo=<caminho com a consulta>` e não lê as tabelas;
//   com sessão   no Escudo, o mestre: a página aberta por `mesa?id=` (sem barra, como `mesas/` escreve), o
//                cabeçalho (nome, papel, descrição, código), as abas com o `?id=`, a trilha e o título; o novo
//                código (o diálogo cancelado não chama nada; o confirmado troca o código na tela) e a edição (o
//                nome sem as bordas vai e volta para o cabeçalho). No Grupo, o jogador: aberto pelo Escudo, vai
//                para o Grupo; sem a aba do mestre, sem o código, com "Sair", que pergunta, apaga o vínculo e
//                volta para `mesas/`.
import { addRoutes as addMesasRoutes } from './p2-mesas.mjs';
import { fakeUser } from './p2-sessao.mjs';

export const MESA_RELS = ['mesa/', 'mesa/grupo/'];
export const MESA_ENTRIES = MESA_RELS.flatMap((rel) => [
  { rel, part: null, viewer: 'sem sessão' },
  { rel, part: null, viewer: 'com sessão' },
]);

/** A entrada é de uma página da mesa? */
export const isMesaEntry = (rel, viewer) => MESA_RELS.includes(rel) && MESA_ENTRIES.some((e) => e.viewer === viewer);

const MASTER_TABLE = 'p2-mesa-1';
const PLAYER_TABLE = 'p2-mesa-2';

/** As mesas da pessoa de mentira: uma em que ela é mestre, uma em que é jogadora. */
function tables(user) {
  return {
    [MASTER_TABLE]: { id: MASTER_TABLE, nome: 'Mesa do Norte', descricao: 'Às sextas', mestre_id: user.id, codigo_convite: 'ABC123' },
    [PLAYER_TABLE]: { id: PLAYER_TABLE, nome: 'Mesa <do Sul>', descricao: null, mestre_id: 'outra-pessoa', codigo_convite: 'ZZZ999' },
  };
}

const eq = (v) => (v ?? '').replace(/^eq\./, '');

// Uma ficha pequena (o motor calcula o resumo dela no navegador, com os catálogos da página).
const SHEET = { attrs: { forca: 3, destreza: 4, vigor: 4, percepcao: 3 }, skills: { prontidao: 2, armas: 2 }, centelha: 1 };

/** Os membros de cada mesa: quem abriu e os outros. */
function membersOf(table, user) {
  if (table === MASTER_TABLE) return [{ papel: 'mestre', user_id: user.id }, { papel: 'jogador', user_id: 'p2-colega' }];
  if (table === PLAYER_TABLE) return [{ papel: 'mestre', user_id: 'outra-pessoa' }, { papel: 'jogador', user_id: user.id }];
  return [];
}

/** As fichas de uma mesa (`GET personagens?mesa_id=eq.…`, a do Grupo); a rota é do `p2-mesas.mjs`. */
export function groupCharacters(entry, session) {
  const table = eq(entry.query.mesa_id);
  const user = session.user.id;
  if (entry.query.select?.startsWith('dono_id')) {
    return { json: table === MASTER_TABLE ? [{ dono_id: 'p2-colega', vaga: null }, { dono_id: null, vaga: 'Vaga' }] : [] };
  }
  const row = (id, extra) => ({ id, nome: null, conceito: null, dono_id: null, status: 'rascunho', imagem_path: null, imagem_pos: null, ficha: SHEET, revisao_nota: null, vaga: null, codigo_vaga: null, resumo: null, ...extra });
  if (table === MASTER_TABLE) {
    return { json: [row('p2-g1', { nome: 'Kael', conceito: 'Batedor', dono_id: 'p2-colega', status: 'enviado' }), row('p2-g2', { nome: 'Vaga do arqueiro', vaga: 'Arqueiro', codigo_vaga: 'A1B2C3' })] };
  }
  if (table === PLAYER_TABLE) return { json: [row('p2-g3', { nome: 'Minha <ficha>', dono_id: user, status: 'aprovado' })] };
  return { json: [] };
}

/** O papel da pessoa numa mesa (`GET mesa_membros?mesa_id=eq.…&user_id=eq.…`) ou, sem `user_id`, os membros do Grupo;
 * a rota é do `p2-mesas.mjs`. */
export function memberRole(entry, session) {
  const table = eq(entry.query.mesa_id);
  if (!entry.query.user_id) return { json: membersOf(table, session.user) };
  if (eq(entry.query.user_id) !== session.user.id) return { json: [] };
  if (table === MASTER_TABLE) return { json: [{ papel: 'mestre' }] };
  if (table === PLAYER_TABLE) return { json: [{ papel: 'jogador' }] };
  return { json: [] };
}

const routed = new WeakSet();
/** As rotas da mesa, uma vez por servidor falso (mais as de `mesas/`, para onde "Sair" volta). */
function addRoutes(fakeAuth) {
  addMesasRoutes(fakeAuth);
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  fakeAuth.route('GET', (p) => p === '/rest/v1/mesas', ({ entry, session }) => {
    if (!session) return denied;
    const t = tables(session.user)[eq(entry.query.id)];
    return { json: t ? [t] : [] };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/regenerar_codigo', ({ session }) => (session ? { json: 'NOVO42' } : denied));
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/mesas', ({ session }) => (session ? { status: 204 } : denied));
  fakeAuth.route('DELETE', (p) => p === '/rest/v1/mesa_membros', ({ session }) => (session ? { status: 204 } : denied));
  // o Grupo: os nomes, os colegas vistos por fora, o resumo gravado
  fakeAuth.route('GET', (p) => p === '/rest/v1/profiles', ({ entry, session }) => {
    if (!session) return denied;
    const ids = (entry.query.id ?? '').replace(/^in\.\(|\)$/g, '').split(',').map((s) => s.replace(/^"|"$/g, ''));
    const known = { 'p2-colega': 'Bia <B>', 'outra-pessoa': 'Mestra', [session.user.id]: 'Ana' };
    return { json: ids.filter((i) => i in known).map((id) => ({ id, nome: known[id] })) };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grupo_visivel', ({ session }) => (session
    ? { json: [{ id: 'p2-g9', nome: 'Colega', conceito: null, dono_id: 'outra-pessoa', imagem_path: null, nivel: 'fisico', dados: { forca: 2, destreza: 3, vigor: 1, aparencia: 2, raca: 'elfo' }, extra: { pv: 14 } }] }
    : denied));
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/personagens', ({ session }) => (session ? { status: 204 } : denied));
  // as ações do Grupo (corte b): aprovar e atribuir dão certo; a vaga nova volta com o código; o código errado é recusado
  for (const fn of ['aprovar_ficha', 'atribuir_ficha']) {
    fakeAuth.route('POST', (p) => p === `/rest/v1/rpc/${fn}`, ({ session }) => (session ? { status: 204 } : denied));
  }
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/criar_vaga', ({ session }) => (session ? { json: { id: 'p2-g4', codigo_vaga: 'Z9Z9Z9' } } : denied));
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/reivindicar_ficha', ({ session }) => (session
    ? { status: 400, json: { code: 'P0001', details: null, hint: null, message: 'codigo invalido ou ja assumida' } }
    : denied));
}

/**
 * Roda a entrada `viewer`. `env`: `{ server, base, fakeAuth, SESSION_KEY, openWithIslands, newTab, contextId }`.
 * Os problemas vão para `ctx.problems`; devolve o resumo da linha da página.
 */
export async function checkMesaPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  addRoutes(fakeAuth);
  const problem = (m) => ctx.problems.push(`${rel} ${viewer}: ${m}`);
  const calls = [];
  const open = async (path) => {
    const tab = await env.newTab(env.contextId, ctx);
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const { method, url } = p.request;
      if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') {
        const u = new URL(url);
        calls.push({ method, path: u.pathname, query: u.search, body: p.request.postData ?? null });
      }
    });
    return env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${path}`, tab);
  };
  const ev = (page, e) => page.eval(e);
  const where = (page) => ev(page, 'location.pathname + location.search').catch(() => '?');
  const tablesRead = () => calls.filter((c) => c.path.startsWith('/rest/'));

  if (viewer === 'sem sessão') {
    const { page, hydrateMs } = await open(`${rel}?id=${MASTER_TABLE}`);
    const want = `?proximo=${encodeURIComponent(`${base}${rel}?id=${MASTER_TABLE}`)}`;
    await page.waitFor(`location.pathname === ${JSON.stringify(`${base}entrar/`)} && location.search === ${JSON.stringify(want)}`, 15000)
      .catch(async () => problem(`não foi para entrar/${want}: está em ${await where(page)}`));
    if (tablesRead().length) problem(`sem sessão a página leu as tabelas: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  const user = fakeUser('Ana');
  const scenario = fakeAuth.register({ user });
  ctx.session = { scenario, kind: 'valida' };
  const HEADER = `(() => {
    const e = (id) => document.getElementById(id);
    const shown = (id) => { const x = e(id); return !!x && !x.hidden && getComputedStyle(x).display !== 'none'; };
    return {
      topo: shown('mesa-topo'), carregando: shown('mesa-carregando'), erro: shown('mesa-erro') ? e('mesa-erro').textContent : null,
      nome: e('mesa-nome').textContent, papel: e('mesa-papel').textContent, classesDoPapel: e('mesa-papel').className,
      desc: e('mesa-desc').textContent, convite: shown('mesa-convite'), codigo: e('mesa-codigo').textContent,
      editar: shown('mesa-editar'), sair: shown('mesa-sair'), corpo: document.body.className,
      abas: [...document.querySelectorAll('.mesa-abas a')].map((a) => ({ slug: a.dataset.slug, href: a.getAttribute('href'), aparece: !a.hidden, atual: a.classList.contains('atual') })),
      voltar: e('mesa-voltar').getAttribute('href'), titulo: document.title,
      trilha: [...document.querySelectorAll('main nav.crumbs > *')].filter((x) => !x.classList.contains('crumb-sep')).map((x) => x.textContent),
    };
  })()`;
  const ready = (page) => page.waitFor("!document.getElementById('mesa-topo').hidden || !document.getElementById('mesa-erro').hidden", 15000)
    .catch(() => problem('o cabeçalho não apareceu'));
  const dialogOpen = (page) => page.waitFor("!!document.querySelector('dialog.ui-dlg[open]')", 5000).then(() => true, () => false);
  const press = (page, sel) => ev(page, `document.querySelector(${JSON.stringify(sel)}).click()`);
  // espera uma condição do lado do Node (os pedidos anotados), até `ms`
  const waitUntil = async (cond, ms = 8000) => {
    for (const end = Date.now() + ms; Date.now() < end; await new Promise((r) => setTimeout(r, 50))) if (cond()) return true;
    return cond();
  };

  const GROUP = `(() => {
    const shown = (id) => { const x = document.getElementById(id); return !!x && !x.hidden; };
    return {
      nomes: [...document.querySelectorAll('#pers-grade .pc-card:not(.de-fora) .pc-nome')].map((e) => e.textContent),
      deFora: [...document.querySelectorAll('#pers-grade .pc-card.de-fora .pc-nome')].map((e) => e.textContent),
      fisico: [...document.querySelectorAll('#pers-grade .atr-fora .atr-cel')].map((e) => e.textContent),
      semResumo: !!document.querySelector('#pers-grade .pc-card:not(.de-fora) p.vazio'),
      aviso: document.getElementById('aviso-fichas').textContent,
      passivos: shown('sec-passivos'), visao: shown('sec-visao'), xp: shown('sec-xp'), gravar: shown('sec-gravar'),
      linhasVisao: document.querySelectorAll('#visao tbody tr').length,
      membros: [...document.querySelectorAll('#membros li')].map((e) => e.textContent.replace(/\\s+/g, '')),
      codigo: !!document.querySelector('#pers-grade .vg-cod code'),
      // diferença temporária: sem o card de leitura (tarefa 072), nada de "Ver a ficha por dentro"
      detalhe: !!document.querySelector('#pers-grade .pc-detalhe'),
      // fora da busca e dos buscadores (PR 293)
      foraDaBusca: document.querySelector('main')?.getAttribute('data-pagefind-ignore') === 'all' && !document.querySelector('main')?.hasAttribute('data-pagefind-body')
        && document.querySelector('meta[name=robots]')?.content === 'noindex',
    };
  })()`;

  if (rel === 'mesa/') {
    // aberta como `mesas/` escreve: sem a barra final
    const { page, hydrateMs } = await open(`mesa?id=${MASTER_TABLE}`);
    await ready(page);
    const got = await ev(page, HEADER);
    const say = (m) => problem(`${m}: ${JSON.stringify(got)}`);
    if (!got.topo || got.carregando || got.erro) say('o cabeçalho à vista, sem "Carregando" nem erro');
    if (got.nome !== 'Mesa do Norte' || got.papel !== 'Mestre' || !/\bp-mestre\b/.test(got.classesDoPapel) || got.desc !== 'Às sextas') say('o nome, o papel e a descrição');
    if (!got.convite || got.codigo !== 'ABC123' || !got.editar || got.sair) say('o mestre vê o código e "Editar", não "Sair"');
    if (!/\bsou-mestre\b/.test(got.corpo) || !/\barea-mesa\b/.test(got.corpo)) say('as classes do corpo');
    const [escudo, grupo] = got.abas;
    if (got.abas.length !== 2 || escudo?.href !== `${base}mesa?id=${MASTER_TABLE}` || !escudo?.aparece || !escudo?.atual || grupo?.href !== `${base}mesa/grupo?id=${MASTER_TABLE}` || grupo?.atual) say('as abas');
    if (got.voltar !== `${base}mesas` || got.titulo !== 'Mesa do Norte · Centelha') say('o voltar e o título');
    if (JSON.stringify(got.trilha) !== JSON.stringify(['Início', 'Mesas / Fichas', 'Mesa do Norte'])) say('a trilha');

    // o novo código: cancelado não chama nada; confirmado troca o código
    const codes = () => calls.filter((c) => c.path === '/rest/v1/rpc/regenerar_codigo').length;
    await press(page, '#mesa-regen');
    if (!(await dialogOpen(page))) problem('o novo código não perguntou');
    await press(page, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
    await new Promise((ok) => setTimeout(ok, 300));
    if (codes()) problem('o diálogo cancelado pediu um código novo');
    await press(page, '#mesa-regen');
    await dialogOpen(page);
    await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
    await page.waitFor("document.getElementById('mesa-codigo').textContent === 'NOVO42'", 8000)
      .catch(async () => problem(`o código novo não apareceu: ${await ev(page, "document.getElementById('mesa-codigo').textContent")}`));
    if (codes() !== 1) problem(`pedidos de código novo: ${codes()}`);

    // a edição: o nome sem as bordas vai ao servidor e volta ao cabeçalho
    await press(page, '#mesa-editar');
    if (!(await dialogOpen(page))) problem('"Editar" não abriu o formulário');
    const typed = await ev(page, `(() => {
      const d = document.querySelector('dialog.ui-dlg[open]');
      const n = d.querySelector('[name=nome]'), t = d.querySelector('[name=descricao]');
      const before = { nome: n.value, desc: t.value };
      n.value = '  Mesa Nova  '; t.value = 'Aos sábados';
      d.querySelector('.ui-dlg-ok').click();
      return before;
    })()`);
    if (typed.nome !== 'Mesa do Norte' || typed.desc !== 'Às sextas') problem(`o formulário não abriu com o que a mesa tem: ${JSON.stringify(typed)}`);
    await page.waitFor("document.getElementById('mesa-nome').textContent === 'Mesa Nova'", 8000)
      .catch(() => problem('o nome editado não voltou ao cabeçalho'));
    const patch = calls.find((c) => c.method === 'PATCH' && c.path === '/rest/v1/mesas');
    if (!patch || JSON.stringify(JSON.parse(patch.body ?? 'null')) !== JSON.stringify({ nome: 'Mesa Nova', descricao: 'Aos sábados' }) || patch.query !== `?id=eq.${MASTER_TABLE}`) problem(`a edição mandou: ${JSON.stringify(patch)}`);
    if (await ev(page, "document.getElementById('mesa-desc').textContent") !== 'Aos sábados') problem('a descrição editada não voltou ao cabeçalho');

    // o Grupo do mestre: os cartões com o resumo do motor, o aviso das enviadas, as duas tabelas e os membros
    await ev(page, `location.href = ${JSON.stringify(`${base}mesa/grupo?id=${MASTER_TABLE}`)}`);
    await page.waitFor("location.pathname.endsWith('/mesa/grupo/') && document.querySelectorAll('#pers-grade .pc-card').length > 0 && document.querySelectorAll('#membros li').length > 0", 15000)
      .catch(async () => problem(`o Grupo do mestre não desenhou: ${await ev(page, "document.getElementById('pers-grade')?.innerHTML.slice(0, 300)").catch(() => '?')}`));
    const g = await ev(page, GROUP);
    const sayG = (m) => problem(`Grupo do mestre, ${m}: ${JSON.stringify(g)}`);
    if (JSON.stringify(g.nomes) !== JSON.stringify(['Vaga do arqueiro', 'Kael'])) sayG('os cartões (a vaga sobe)');
    if (g.semResumo) sayG('o motor não resumiu as fichas (os catálogos da página)');
    if (!g.aviso.includes('1 ficha(s) aguardando')) sayG('o aviso das fichas enviadas');
    if (!g.passivos || !g.visao || g.linhasVisao !== 2) sayG('as tabelas do mestre');
    // a contagem é das fichas de cada um (as do mestre aqui são só a vaga, sem dono)
    if (JSON.stringify(g.membros) !== JSON.stringify(['MestreAna(você)0ficha(s)', 'JogadorBia<B>1ficha(s)PromoveramestreRemover'])) sayG('os membros');
    if (!g.codigo) sayG('o código da vaga para o mestre');
    if (!g.xp || !g.gravar) sayG('o XP inicial e a gravação dos vereditos (do mestre)');
    if (g.detalhe) sayG('o "Ver a ficha por dentro" apareceu sem o card de leitura');
    if (!g.foraDaBusca) sayG('a página que exige login ficou na busca ou sem noindex');

    // as ações do mestre: cada uma pede o que o site pede e repinta
    const rpc = (fn) => calls.filter((c) => c.method === 'POST' && c.path === `/rest/v1/rpc/${fn}`);
    const readsNow = () => calls.filter((c) => c.method === 'GET' && c.path === '/rest/v1/personagens' && !c.query.includes('select=dono_id')).length;
    let before = readsNow();
    await press(page, '#pers-grade [data-ap]');
    const approved = await waitUntil(() => rpc('aprovar_ficha').length === 1 && readsNow() > before);
    if (!approved || JSON.parse(rpc('aprovar_ficha')[0].body).p_id !== 'p2-g1') problem(`"Aprovar" não pediu aprovar_ficha com o id: ${JSON.stringify(rpc('aprovar_ficha'))}`);

    // + ficha de vaga: o diálogo, o rótulo vazio vira "Vaga", e o código volta num aviso
    if (await ev(page, "document.getElementById('nova-vaga').hidden")) problem('o "+ ficha de vaga" não apareceu para o mestre');
    await press(page, '#nova-vaga');
    await page.waitFor("document.getElementById('vaga-dlg').open", 5000).catch(() => problem('"+ ficha de vaga" não abriu o diálogo'));
    await ev(page, "document.getElementById('vg-nome').value = '  Lira '; document.getElementById('vg-conceito').value = 'Bardo'; document.getElementById('vg-criar').click()");
    if (!(await dialogOpen(page))) problem('a vaga criada não avisou o código');
    const told = await ev(page, "document.querySelector('dialog.ui-dlg[open] .ui-dlg-msg')?.textContent ?? ''");
    if (!told.includes('Z9Z9Z9')) problem(`o aviso da vaga não traz o código: ${told}`);
    await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
    const made = rpc('criar_vaga').map((c) => JSON.parse(c.body));
    if (JSON.stringify(made) !== JSON.stringify([{ p_mesa: MASTER_TABLE, p_nome: 'Lira', p_conceito: 'Bardo', p_vaga: 'Vaga' }])) problem(`criar_vaga: ${JSON.stringify(made)}`);

    // atribuir: a lista são os membros; escolher habilita o botão; entrega e repinta fichas e membros
    await press(page, '#pers-grade [data-atrib]');
    await page.waitFor("document.getElementById('atrib-dlg').open", 5000).catch(() => problem('"Atribuir" não abriu o diálogo'));
    const dlg = await ev(page, `({ titulo: document.getElementById('at-titulo').textContent, itens: [...document.querySelectorAll('#at-lista .at-item')].map((i) => i.querySelector('.ai-n').textContent), desligado: document.getElementById('at-ok').disabled })`);
    if (dlg.titulo !== 'Entregar “Vaga do arqueiro”' || JSON.stringify(dlg.itens) !== JSON.stringify(['Ana (você)', 'Bia <B>']) || !dlg.desligado) problem(`o diálogo de atribuir: ${JSON.stringify(dlg)}`);
    await ev(page, "document.querySelectorAll('#at-lista .at-item')[1].click()");
    if (await ev(page, "document.getElementById('at-ok').disabled")) problem('escolher o jogador não habilitou "Entregar a ficha"');
    await press(page, '#at-ok');
    if (!(await waitUntil(() => rpc('atribuir_ficha').length === 1))) problem('"Entregar a ficha" não pediu atribuir_ficha');
    else if (JSON.stringify(JSON.parse(rpc('atribuir_ficha')[0].body)) !== JSON.stringify({ p_id: 'p2-g2', p_user: 'p2-colega' })) problem(`atribuir_ficha: ${rpc('atribuir_ficha')[0].body}`);
    if (await ev(page, "document.getElementById('atrib-dlg').open")) problem('o diálogo de atribuir ficou aberto');

    // o XP inicial: o campo vai ao banco como número e pisca "Salvo"
    const tablePatches = () => calls.filter((c) => c.method === 'PATCH' && c.path === '/rest/v1/mesas').map((c) => c.body);
    const before2 = tablePatches().length;
    await ev(page, "document.getElementById('xp-inicial').value = '50'; document.getElementById('xp-salvar').click()");
    await page.waitFor("document.getElementById('xp-salvo').textContent === 'Salvo'", 8000).catch(() => problem('"Salvar" do XP não piscou "Salvo"'));
    if (JSON.stringify(tablePatches().slice(before2)) !== JSON.stringify([JSON.stringify({ xp_inicial: 50 })])) problem(`o XP inicial: ${JSON.stringify(tablePatches())}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  // o jogador no Escudo vai para o Grupo
  const { page, hydrateMs } = await open(`mesa?id=${PLAYER_TABLE}`);
  await page.waitFor(`location.pathname === ${JSON.stringify(`${base}mesa/grupo/`)}`, 15000)
    .catch(async () => problem(`o jogador não foi do Escudo para o Grupo: está em ${await where(page)}`));
  await ready(page);
  const got = await ev(page, HEADER);
  const say = (m) => problem(`${m}: ${JSON.stringify(got)}`);
  if (got.nome !== 'Mesa <do Sul>' || got.papel !== 'Jogador' || got.desc !== '') say('o nome (escapado), o papel e a descrição vazia');
  if (got.convite || got.editar || !got.sair) say('o jogador não vê o código nem "Editar"; vê "Sair"');
  const [escudo, grupo] = got.abas;
  if (escudo?.aparece || !grupo?.aparece || !grupo?.atual) say('a aba do mestre escondida e o Grupo marcado');
  if (got.titulo !== `Grupo · Mesa <do Sul> · Centelha`) say('o título');
  // o Grupo do jogador: a minha ficha, o colega visto por fora, sem as tabelas do mestre
  await page.waitFor("document.querySelectorAll('#pers-grade .pc-card').length > 1 && document.querySelectorAll('#membros li').length > 0", 15000)
    .catch(() => problem('o Grupo do jogador não desenhou'));
  const g = await ev(page, GROUP);
  const sayG = (m) => problem(`Grupo do jogador, ${m}: ${JSON.stringify(g)}`);
  if (JSON.stringify(g.nomes) !== JSON.stringify(['Minha <ficha>']) || JSON.stringify(g.deFora) !== JSON.stringify(['Colega'])) sayG('os cartões');
  if (JSON.stringify(g.fisico) !== JSON.stringify(['Força2', 'Destreza3', 'Vigor1', 'Aparência2'])) sayG('o físico do colega');
  if (g.semResumo) sayG('o motor não resumiu a ficha');
  if (g.passivos || g.visao || g.aviso || g.codigo || g.xp || g.gravar) sayG('o jogador não vê as tabelas, o aviso, o código, o XP nem a gravação');
  if (JSON.stringify(g.membros) !== JSON.stringify(['MestreMestra', 'JogadorAna(você)'])) sayG('os membros');
  if (g.detalhe) sayG('o "Ver a ficha por dentro" apareceu sem o card de leitura');
  if (!g.foraDaBusca) sayG('a página que exige login ficou na busca ou sem noindex');
  // assumir por código: o código vai em maiúsculas e o erro do banco vira frase, com o diálogo aberto
  await press(page, '#assumir-cod');
  await page.waitFor("document.getElementById('cod-dlg').open", 5000).catch(() => problem('"Assumir ficha por código" não abriu o diálogo'));
  await ev(page, "document.getElementById('cd-codigo').value = ' zz9 '; document.getElementById('cd-ok').click()");
  await page.waitFor("!document.getElementById('cd-erro').hidden", 8000).catch(() => problem('o código errado não mostrou o erro'));
  const err = await ev(page, "({ t: document.getElementById('cd-erro').textContent, aberto: document.getElementById('cod-dlg').open })");
  if (err.t !== 'Código não encontrado. Confira os seis caracteres, ou peça outro ao mestre.' || !err.aberto) problem(`o erro do código: ${JSON.stringify(err)}`);
  const claims = calls.filter((c) => c.path === '/rest/v1/rpc/reivindicar_ficha').map((c) => c.body);
  if (JSON.stringify(claims) !== JSON.stringify([JSON.stringify({ p_codigo: 'ZZ9' })])) problem(`reivindicar_ficha: ${JSON.stringify(claims)}`);
  await press(page, '#cd-cancelar');
  if (await ev(page, "document.getElementById('cod-dlg').open")) problem('"Cancelar" não fechou o diálogo do código');
  await press(page, '#mesa-sair');
  if (!(await dialogOpen(page))) problem('"Sair" não perguntou');
  if (!(await ev(page, "document.querySelector('dialog.ui-dlg[open]').classList.contains('perigo')"))) problem('o diálogo de sair não é o de perigo');
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await page.waitFor(`location.pathname === ${JSON.stringify(`${base}mesas/`)}`, 15000)
    .catch(async () => problem(`"Sair" não voltou para mesas/: está em ${await where(page)}`));
  const del = calls.filter((c) => c.method === 'DELETE' && c.path === '/rest/v1/mesa_membros');
  if (del.length !== 1 || del[0].query !== `?mesa_id=eq.${PLAYER_TABLE}&user_id=eq.${user.id}`) problem(`"Sair" apagou: ${JSON.stringify(del)}`);
  return `ilhas em ${hydrateMs} ms`;
}
