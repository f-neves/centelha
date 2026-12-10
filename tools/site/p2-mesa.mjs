// As entradas das páginas da mesa na Prova 2 (F5, F9 e F10): `mesa/` (o Escudo), `mesa/grupo/`, `mesa/diario/` e
// `mesa/arquivos/` pedem login e
// rodam contra o servidor de contas falso do `p2-sessao.mjs`, com as tabelas respondidas por rotas acrescentadas
// aqui. Nenhuma conta de verdade; nenhum pedido para fora da máquina.
//
// O `hydration.mjs` tira a entrada simples das duas páginas (sem sessão ela só iria para `entrar/`), põe
// `MESA_ENTRIES` na fila e chama `checkMesaPart`. O que cada entrada prova:
//
//   no Diário    o mestre: a dica e os dois botões, o título da sessão escapado, a digitação que espera e grava uma
//                vez só com "Salvo", publicar (a borda deixa de ser tracejada), a nota nova, excluir (o diálogo
//                de perigo cancelado não apaga; o confirmado apaga e a lista volta ao vazio). O jogador: sem dica
//                nem botões, só a sessão publicada (o servidor esconde as outras, como a RLS) e as notas vazias.
//   nos Arquivos o mestre: a dica e os botões, o mapa fora da lista, o nome escapado, os jogadores com o nome;
//                abrir (a URL assinada numa aba nova), "todos", "por jogador" (o título conta), o link (o endereço
//                em branco não fecha o diálogo; o `javascript:` avisa e não grava; "Cancelar" não grava; o bom grava
//                sem as bordas), o envio (o Storage e o registro) e remover (cancelado não apaga; confirmado apaga o
//                arquivo e a linha). O jogador: sem dica, sem botões, sem controles, só o que foi liberado.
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

export const MESA_RELS = ['mesa/', 'mesa/grupo/', 'mesa/diario/', 'mesa/arquivos/'];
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

/** Os jogadores da mesa do mestre (os Arquivos os listam para liberar por jogador). */
const PLAYERS = [{ id: 'p2-jog-1', nome: 'Ana' }, { id: 'p2-jog-2', nome: '<b>Bia</b>' }];

/** Os arquivos de mentira, por servidor falso (a prova do mestre recomeça deles). */
const fileStores = new WeakMap();
function freshFiles(fakeAuth) {
  const rows = [
    { id: 'p2-aq-1', mesa_id: MASTER_TABLE, nome: '<i>Carta</i>', storage_path: `${MASTER_TABLE}/1-carta.pdf`, bucket: 'mesa', tipo: 'application/pdf', url: null, categoria: 'handout-mestre', visivel_jogadores: false, visivel_para: ['p2-jog-2'], criado_em: '2026-12-02T00:00:00Z' },
    { id: 'p2-aq-2', mesa_id: MASTER_TABLE, nome: 'Wiki', storage_path: null, bucket: 'mesa', tipo: 'link', url: 'https://exemplo.invalid/wiki', categoria: 'handout-mestre', visivel_jogadores: true, visivel_para: [], criado_em: '2026-12-01T00:00:00Z' },
    { id: 'p2-aq-3', mesa_id: MASTER_TABLE, nome: 'Mapa', storage_path: `${MASTER_TABLE}/0-mapa.png`, bucket: 'mesa', tipo: 'image/png', url: null, categoria: 'mapa', visivel_jogadores: true, visivel_para: [], criado_em: '2026-11-30T00:00:00Z' },
    { id: 'p2-aq-4', mesa_id: PLAYER_TABLE, nome: 'Liberado', storage_path: `${PLAYER_TABLE}/1-a.png`, bucket: 'mesa', tipo: 'image/png', url: null, categoria: 'handout-mestre', visivel_jogadores: true, visivel_para: [], criado_em: '2026-12-02T00:00:00Z' },
    { id: 'p2-aq-5', mesa_id: PLAYER_TABLE, nome: 'Escondido', storage_path: `${PLAYER_TABLE}/2-b.png`, bucket: 'mesa', tipo: 'image/png', url: null, categoria: 'handout-mestre', visivel_jogadores: false, visivel_para: [], criado_em: '2026-12-01T00:00:00Z' },
  ];
  const d = { rows, next: 1 };
  fileStores.set(fakeAuth, d);
  return d;
}
const fileStore = (fakeAuth) => fileStores.get(fakeAuth) ?? freshFiles(fakeAuth);

/** O Diário de mentira, por servidor falso: as sessões e as notas de cada mesa (a prova do mestre recomeça dele). */
const diaries = new WeakMap();
function freshDiary(fakeAuth) {
  const d = {
    sessions: [
      { id: 'p2-ss-1', mesa_id: MASTER_TABLE, numero: 1, titulo: '<b>Primeira</b>', data: '2026-12-01', resumo: 'R', notas: 'N', ganchos: '', xp: 10, visivel_jogadores: false },
      { id: 'p2-ss-2', mesa_id: PLAYER_TABLE, numero: 2, titulo: 'Vista <x>', data: '2026-12-02', resumo: 'O grupo leu', notas: 'segredo', ganchos: '', xp: 0, visivel_jogadores: true },
      { id: 'p2-ss-3', mesa_id: PLAYER_TABLE, numero: 3, titulo: 'Escondida', data: null, resumo: '', notas: '', ganchos: '', xp: 0, visivel_jogadores: false },
    ],
    notes: [],
    next: 1,
  };
  diaries.set(fakeAuth, d);
  return d;
}
const diary = (fakeAuth) => diaries.get(fakeAuth) ?? freshDiary(fakeAuth);

/** O papel da pessoa numa mesa (`GET mesa_membros?mesa_id=eq.…&user_id=eq.…`); a rota é do `p2-mesas.mjs`. */
export function memberRole(entry, session) {
  const table = eq(entry.query.mesa_id);
  if (eq(entry.query.user_id) !== session.user.id && entry.query.papel !== 'eq.jogador') return { json: [] };
  if (entry.query.papel === 'eq.jogador') return { json: table === MASTER_TABLE ? PLAYERS.map((p) => ({ user_id: p.id, papel: 'jogador' })) : [] };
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
  // só as mesas desta prova: as de outras provas (`personagem/`) têm rota própria
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/mesas' && [MASTER_TABLE, PLAYER_TABLE].includes(eq(q?.id)), ({ entry, session }) => {
    if (!session) return denied;
    const t = tables(session.user)[eq(entry.query.id)];
    return { json: t ? [t] : [] };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/regenerar_codigo', ({ session }) => (session ? { json: 'NOVO42' } : denied));
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/mesas', ({ session }) => (session ? { status: 204 } : denied));
  fakeAuth.route('DELETE', (p) => p === '/rest/v1/mesa_membros', ({ session }) => (session ? { status: 204 } : denied));
  // os nomes dos jogadores (o `nomesDe`)
  fakeAuth.route('GET', (p) => p === '/rest/v1/profiles', ({ entry, session }) => {
    if (!session) return denied;
    const ids = (entry.query.id ?? '').replace(/^in\.\(/, '').replace(/\)$/, '').split(',').map((s) => s.replace(/"/g, ''));
    return { json: PLAYERS.filter((p) => ids.includes(p.id)).map((p) => ({ id: p.id, nome: p.nome })) };
  });
  // os arquivos: o jogador só recebe o que foi liberado (o que a RLS faz no banco de verdade)
  fakeAuth.route('GET', (p) => p === '/rest/v1/arquivos', ({ entry, session }) => {
    if (!session) return denied;
    const mesa = eq(entry.query.mesa_id);
    const rows = fileStore(fakeAuth).rows
      .filter((r) => r.mesa_id === mesa && (mesa === MASTER_TABLE || r.visivel_jogadores))
      .sort((a, b) => b.criado_em.localeCompare(a.criado_em));
    return { json: rows };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/arquivos', ({ entry, session }) => {
    if (!session) return denied;
    const d = fileStore(fakeAuth);
    d.rows.push({ id: `p2-aq-novo-${d.next}`, criado_em: `2026-12-1${d.next++}T00:00:00Z`, storage_path: null, url: null, visivel_para: [], ...JSON.parse(entry.body || '{}') });
    return { status: 201 };
  });
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/arquivos', ({ entry, session }) => {
    if (!session) return denied;
    const row = fileStore(fakeAuth).rows.find((r) => r.id === eq(entry.query.id));
    if (row) Object.assign(row, JSON.parse(entry.body || '{}'));
    return { status: 204 };
  });
  fakeAuth.route('DELETE', (p) => p === '/rest/v1/arquivos', ({ entry, session }) => {
    if (!session) return denied;
    const d = fileStore(fakeAuth);
    d.rows = d.rows.filter((r) => r.id !== eq(entry.query.id));
    return { status: 204 };
  });
  fakeAuth.route('POST', (p) => p.startsWith('/storage/v1/object/sign/mesa/'), ({ entry, session }) => {
    if (!session) return denied;
    return { json: { signedURL: `${entry.path.replace('/storage/v1', '')}?token=p2` } };
  });
  fakeAuth.route('POST', (p) => p.startsWith('/storage/v1/object/mesa/'), ({ entry, session }) => {
    if (!session) return denied;
    return { json: { Key: entry.path.replace('/storage/v1/object/', '') } };
  });
  fakeAuth.route('DELETE', (p) => p === '/storage/v1/object/mesa', ({ session }) => (session ? { json: [] } : denied));
  // o Diário: o jogador só recebe o que está publicado ou compartilhado (o que a RLS faz no banco de verdade)
  for (const [table, list] of [['mesa_sessoes', 'sessions'], ['mesa_notas', 'notes']]) {
    const path = `/rest/v1/${table}`;
    fakeAuth.route('GET', (p) => p === path, ({ entry, session }) => {
      if (!session) return denied;
      const mesa = eq(entry.query.mesa_id);
      let rows = diary(fakeAuth)[list].filter((r) => r.mesa_id === mesa && (mesa === MASTER_TABLE || r.visivel_jogadores));
      if (list === 'sessions') rows = rows.sort((a, b) => b.numero - a.numero);
      if (entry.query.select === 'numero') rows = rows.slice(0, 1).map((r) => ({ numero: r.numero }));
      return { json: rows };
    });
    fakeAuth.route('POST', (p) => p === path, ({ entry, session }) => {
      if (!session) return denied;
      const d = diary(fakeAuth);
      d[list].push({ id: `p2-${list}-novo-${d.next++}`, ...JSON.parse(entry.body || '{}') });
      return { status: 201 };
    });
    fakeAuth.route('PATCH', (p) => p === path, ({ entry, session }) => {
      if (!session) return denied;
      const row = diary(fakeAuth)[list].find((r) => r.id === eq(entry.query.id));
      if (row) Object.assign(row, JSON.parse(entry.body || '{}'));
      return { status: 204 };
    });
    fakeAuth.route('DELETE', (p) => p === path, ({ entry, session }) => {
      if (!session) return denied;
      const d = diary(fakeAuth);
      d[list] = d[list].filter((r) => r.id !== eq(entry.query.id));
      return { status: 204 };
    });
  }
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

  if (rel === 'mesa/arquivos/') {
    return checkFiles({ fakeAuth, base, open, ev, ready, dialogOpen, press, problem, calls });
  }
  if (rel === 'mesa/diario/') {
    return checkDiary({ env, fakeAuth, base, open, ev, ready, dialogOpen, press, problem, calls, HEADER, user });
  }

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
    if (got.abas.length !== 4 || escudo?.href !== `${base}mesa?id=${MASTER_TABLE}` || !escudo?.aparece || !escudo?.atual || grupo?.href !== `${base}mesa/grupo?id=${MASTER_TABLE}` || grupo?.atual) say('as abas');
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

    // a edição, como o uiFormulario: "Salvar", o foco no nome, o nome só de espaços não fecha (obrigatorio), e o nome
    // e a descrição sem as bordas vão ao servidor e voltam ao cabeçalho
    await press(page, '#mesa-editar');
    if (!(await dialogOpen(page))) problem('"Editar" não abriu o formulário');
    const form = await ev(page, `(() => {
      const d = document.querySelector('dialog.ui-dlg[open]');
      const n = d.querySelector('[name=nome]');
      const r = { ok: d.querySelector('.ui-dlg-ok').textContent, foco: document.activeElement === n };
      n.value = '   '; d.querySelector('.ui-dlg-ok').click();
      return r;
    })()`);
    await new Promise((ok) => setTimeout(ok, 300));
    const blank = await ev(page, "((d) => !!d && d.querySelector('[name=nome]').classList.contains('invalido') && document.activeElement === d.querySelector('[name=nome]'))(document.querySelector('dialog.ui-dlg[open]'))");
    if (form.ok !== 'Salvar' || !form.foco || !blank) problem(`o formulário de editar: ${JSON.stringify({ ...form, nomeVazioFica: blank })}`);
    const typed = await ev(page, `(() => {
      const d = document.querySelector('dialog.ui-dlg[open]');
      const n = d.querySelector('[name=nome]'), t = d.querySelector('[name=descricao]');
      const before = { nome: n.defaultValue, desc: t.defaultValue };
      n.value = '  Mesa Nova  '; t.value = '  Aos sábados\\n';
      d.querySelector('.ui-dlg-ok').click();
      return before;
    })()`);
    if (typed.nome !== 'Mesa do Norte' || typed.desc !== 'Às sextas') problem(`o formulário não abriu com o que a mesa tem: ${JSON.stringify(typed)}`);
    await page.waitFor("document.getElementById('mesa-nome').textContent === 'Mesa Nova'", 8000)
      .catch(() => problem('o nome editado não voltou ao cabeçalho'));
    const patch = calls.find((c) => c.method === 'PATCH' && c.path === '/rest/v1/mesas');
    if (!patch || JSON.stringify(JSON.parse(patch.body ?? 'null')) !== JSON.stringify({ nome: 'Mesa Nova', descricao: 'Aos sábados' }) || patch.query !== `?id=eq.${MASTER_TABLE}`) problem(`a edição mandou: ${JSON.stringify(patch)}`);
    if (await ev(page, "document.getElementById('mesa-desc').textContent") !== 'Aos sábados') problem('a descrição editada não voltou ao cabeçalho');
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

/** A entrada com sessão do Diário: o mestre na mesa dele, depois o jogador na outra. */
async function checkDiary({ fakeAuth, base, open, ev, ready, dialogOpen, press, problem, calls }) {
  freshDiary(fakeAuth);
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const LISTS = `(() => {
    const e = (id) => document.getElementById(id);
    const shown = (id) => { const x = e(id); return !!x && !x.hidden && getComputedStyle(x).display !== 'none'; };
    const cards = (sel) => [...document.querySelectorAll(sel)];
    return {
      dica: shown('ss-dica'), novaSessao: !!e('ss-nova'), novaNota: !!e('nt-nova'),
      sessoes: cards('#ss-lista .ss-card').map((c) => ({
        id: c.dataset.ss ?? null, privada: c.classList.contains('privada'), borda: getComputedStyle(c).borderTopStyle,
        titulo: c.querySelector('.ss-tit')?.value ?? null, ro: c.querySelector('.ss-ro h3')?.textContent ?? null,
      })),
      sessoesVazio: e('ss-lista').querySelector('.vazio')?.textContent ?? null,
      notas: cards('#nt-lista .nt-card').map((c) => ({ id: c.dataset.nt ?? null, titulo: c.querySelector('.nt-tit')?.value ?? null })),
      notasVazio: e('nt-lista').querySelector('.vazio')?.textContent ?? null,
      atual: document.querySelector('.mesa-abas a.atual')?.dataset.slug ?? null,
    };
  })()`;
  const listsReady = (page) => page.waitFor("!document.querySelector('#ss-lista .vazio') || document.querySelector('#ss-lista .vazio').textContent !== 'Carregando…'", 15000)
    .catch(() => problem('as listas do Diário não chegaram'));

  // o mestre
  const { page, hydrateMs } = await open(`mesa/diario?id=${MASTER_TABLE}`);
  await ready(page);
  await listsReady(page);
  await page.waitFor("!!document.getElementById('nt-lista').firstElementChild", 8000).catch(() => {});
  let got = await ev(page, LISTS);
  const say = (m) => problem(`Diário do mestre, ${m}: ${JSON.stringify(got)}`);
  if (got.atual !== 'mesa/diario') say('a aba do Diário marcada');
  if (!got.dica || !got.novaSessao || !got.novaNota) say('a dica e os dois botões');
  const [s1] = got.sessoes;
  if (got.sessoes.length !== 1 || s1.titulo !== '<b>Primeira</b>' || !s1.privada || s1.borda !== 'dashed') say('a sessão privada com o título escapado');
  if (got.notasVazio !== 'Sem notas. Aqui vale tudo que não é sessão: nomes de taberna, ideias soltas, o que perguntar ao jogador.') say('as notas vazias');

  // a digitação: duas teclas seguidas, uma gravação só, e "Salvo"
  const patches = (table) => calls.filter((c) => c.method === 'PATCH' && c.path === `/rest/v1/${table}`);
  await ev(page, `(() => {
    const i = document.querySelector('#ss-lista .ss-tit');
    i.value = 'Nov'; i.dispatchEvent(new Event('input', { bubbles: true }));
    i.value = 'Nova'; i.dispatchEvent(new Event('input', { bubbles: true }));
  })()`);
  await page.waitFor("document.querySelector('#ss-lista .ss-salvo').textContent === 'Salvo'", 5000)
    .catch(() => problem('a digitação não mostrou "Salvo"'));
  const typed = patches('mesa_sessoes');
  if (typed.length !== 1 || typed[0].body !== '{"titulo":"Nova"}' || typed[0].query !== '?id=eq.p2-ss-1') problem(`a digitação gravou: ${JSON.stringify(typed)}`);
  await page.waitFor("document.querySelector('#ss-lista .ss-salvo').textContent === ''", 5000)
    .catch(() => problem('o "Salvo" não sumiu'));

  // publicar
  await press(page, '#ss-lista .ss-vis');
  await page.waitFor("!document.querySelector('#ss-lista .ss-card').classList.contains('privada')", 5000)
    .catch(() => problem('publicar não tirou o "privada"'));
  const pub = patches('mesa_sessoes').at(-1);
  if (pub?.body !== '{"visivel_jogadores":true}') problem(`publicar gravou: ${JSON.stringify(pub)}`);
  if (await ev(page, "getComputedStyle(document.querySelector('#ss-lista .ss-card')).borderTopStyle") !== 'solid') problem('a sessão publicada ficou tracejada');

  // a nota nova
  await press(page, '#nt-nova');
  await page.waitFor("!!document.querySelector('#nt-lista .nt-card')", 8000).catch(() => problem('a nota nova não apareceu'));
  got = await ev(page, LISTS);
  const post = calls.find((c) => c.method === 'POST' && c.path === '/rest/v1/mesa_notas');
  if (got.notas.length !== 1 || got.notas[0].titulo !== 'Nova nota' || JSON.parse(post?.body ?? 'null')?.titulo !== 'Nova nota') say('a nota nova');

  // excluir: o diálogo de perigo cancelado não apaga; o confirmado apaga
  const deletes = () => calls.filter((c) => c.method === 'DELETE' && c.path === '/rest/v1/mesa_notas').length;
  await press(page, '#nt-lista .nt-rm');
  if (!(await dialogOpen(page))) problem('excluir a nota não perguntou');
  if (!(await ev(page, "document.querySelector('dialog.ui-dlg[open]').classList.contains('perigo')"))) problem('o diálogo de excluir não é o de perigo');
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
  await wait(300);
  if (deletes()) problem('o diálogo cancelado apagou a nota');
  await press(page, '#nt-lista .nt-rm');
  await dialogOpen(page);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await page.waitFor("!!document.querySelector('#nt-lista .vazio')", 8000).catch(() => problem('a nota excluída não saiu da lista'));
  if (deletes() !== 1) problem(`pedidos de excluir: ${deletes()}`);

  // o jogador
  const other = await open(`mesa/diario?id=${PLAYER_TABLE}`);
  await ready(other.page);
  await listsReady(other.page);
  await other.page.waitFor("!!document.getElementById('nt-lista').firstElementChild", 8000).catch(() => {});
  got = await ev(other.page, LISTS);
  const sayP = (m) => problem(`Diário do jogador, ${m}: ${JSON.stringify(got)}`);
  if (got.dica || got.novaSessao || got.novaNota) sayP('sem dica nem botões');
  if (got.sessoes.length !== 1 || got.sessoes[0].ro !== 'Sessão 2 · Vista <x> 02/12/2026' || got.sessoes[0].id !== null) sayP('só a sessão publicada, para ler');
  if (got.notasVazio !== 'O mestre ainda não compartilhou notas.') sayP('as notas vazias');
  return `ilhas em ${hydrateMs} ms`;
}

/** A entrada com sessão dos Arquivos: o mestre na mesa dele, depois o jogador na outra. */
async function checkFiles({ fakeAuth, open, ev, ready, dialogOpen, press, problem, calls }) {
  freshFiles(fakeAuth);
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const LIST = `(() => {
    const e = (id) => document.getElementById(id);
    const shown = (id) => { const x = e(id); return !!x && !x.hidden && getComputedStyle(x).display !== 'none'; };
    return {
      dica: shown('aq-dica'), enviar: e('aq-enviar')?.tagName ?? null, link: !!e('aq-link'),
      itens: [...document.querySelectorAll('#aq-lista li[data-aq]')].map((li) => ({
        id: li.dataset.aq, nome: li.querySelector('.aq-nome').textContent, tipo: li.querySelector('.aq-tipo').textContent,
        todos: li.querySelector('.aq-vis-cb')?.checked ?? null, seletor: li.querySelector('.aq-alvo summary')?.textContent ?? null,
        jogadores: [...li.querySelectorAll('.aq-alvo label')].map((l) => l.textContent.trim()), remover: !!li.querySelector('.aq-rm'),
      })),
      vazio: document.querySelector('#aq-lista li.vazio')?.textContent ?? null,
    };
  })()`;
  const listReady = (page) => page.waitFor("!document.querySelector('#aq-lista li.vazio') || document.querySelector('#aq-lista li.vazio').textContent !== 'Carregando…'", 15000)
    .catch(() => problem('a lista dos arquivos não chegou'));
  const writes = (method, path) => calls.filter((c) => c.method === method && c.path === path);

  // o mestre
  const { page, hydrateMs } = await open(`mesa/arquivos?id=${MASTER_TABLE}`);
  await ready(page);
  await listReady(page);
  let got = await ev(page, LIST);
  const say = (m) => problem(`Arquivos do mestre, ${m}: ${JSON.stringify(got)}`);
  if (!got.dica || got.enviar !== 'BUTTON' || !got.link) say('a dica e os botões');
  const [carta, wiki] = got.itens;
  if (got.itens.length !== 2 || carta?.nome !== '<i>Carta</i>' || carta?.tipo !== 'pdf' || wiki?.tipo !== 'link') say('a lista sem o mapa, com o nome escapado');
  if (carta?.todos !== false || wiki?.todos !== true || carta?.seletor !== 'por jogador (1)' || JSON.stringify(carta?.jogadores) !== JSON.stringify(['Ana', '<b>Bia</b>'])) say('"todos" e "por jogador"');

  // abrir: a URL assinada numa aba nova (o `window.open` é trocado para não abrir de verdade)
  await ev(page, "window.__abertas = []; window.open = (...a) => { window.__abertas.push(a); return null; }");
  await press(page, '#aq-lista li[data-aq="p2-aq-1"] .aq-nome');
  await page.waitFor('window.__abertas.length > 0', 5000).catch(() => {});
  const opened = await ev(page, 'window.__abertas');
  if (opened.length !== 1 || !String(opened[0][0]).startsWith(`${fakeAuth.url}/storage/v1/object/sign/mesa/${MASTER_TABLE}/1-carta.pdf?token=p2`) || opened[0][1] !== '_blank' || opened[0][2] !== 'noopener') problem(`abrir abriu: ${JSON.stringify(opened)}`);

  // "todos" e "por jogador"
  await press(page, '#aq-lista li[data-aq="p2-aq-1"] .aq-vis-cb');
  await press(page, '#aq-lista li[data-aq="p2-aq-1"] .aq-alvo-cb[data-u="p2-jog-1"]');
  await page.waitFor("document.querySelector('#aq-lista li[data-aq=\"p2-aq-1\"] .aq-alvo summary').textContent === 'por jogador (2)'", 5000)
    .catch(() => problem('o título do seletor não contou os dois'));
  const patches = writes('PATCH', '/rest/v1/arquivos').map((c) => c.body);
  if (JSON.stringify(patches) !== JSON.stringify(['{"visivel_jogadores":true}', '{"visivel_para":["p2-jog-1","p2-jog-2"]}'])) problem(`as liberações gravaram: ${JSON.stringify(patches)}`);

  // o link: em branco não fecha; `javascript:` avisa e não grava; "Cancelar" não grava; o bom grava
  const linkOpen = () => ev(page, "!!document.getElementById('link-dlg').open");
  const fill = (nome, url, vis) => ev(page, `(() => { document.getElementById('lk-nome').value = ${JSON.stringify(nome)}; document.getElementById('lk-url').value = ${JSON.stringify(url)}; document.getElementById('lk-vis').checked = ${vis}; })()`);
  await press(page, '#aq-link');
  if (!(await linkOpen())) problem('"+ link" não abriu o diálogo');
  await fill('x', '   ', false);
  await press(page, '#lk-salvar');
  await wait(200);
  if (!(await linkOpen())) problem('o endereço em branco fechou o diálogo');
  await fill('x', 'javascript:alert(1)', false);
  await press(page, '#lk-salvar');
  if (!(await dialogOpen(page))) problem('o link javascript: não avisou');
  const notice = await ev(page, "document.querySelector('dialog.ui-dlg[open]')?.textContent ?? ''");
  if (!notice.includes('Cole um link válido começando com http:// ou https://')) problem(`o aviso do link: ${notice}`);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await press(page, '#aq-link');
  await fill('y', 'https://exemplo.invalid/y', false);
  await press(page, '#lk-cancelar');
  await wait(200);
  if (await linkOpen()) problem('"Cancelar" não fechou o diálogo');
  if (writes('POST', '/rest/v1/arquivos').length) problem(`o link recusado ou cancelado gravou: ${JSON.stringify(writes('POST', '/rest/v1/arquivos'))}`);
  await press(page, '#aq-link');
  await fill('  Trilha  ', '  https://exemplo.invalid/trilha  ', true);
  await press(page, '#lk-salvar');
  await page.waitFor("[...document.querySelectorAll('#aq-lista .aq-nome')].some((a) => a.textContent === 'Trilha')", 8000)
    .catch(() => problem('o link novo não apareceu na lista'));
  const linkPost = JSON.parse(writes('POST', '/rest/v1/arquivos')[0]?.body ?? 'null');
  if (linkPost?.nome !== 'Trilha' || linkPost?.url !== 'https://exemplo.invalid/trilha' || linkPost?.visivel_jogadores !== true || linkPost?.dono_id === undefined) problem(`o link gravou: ${JSON.stringify(linkPost)}`);

  // o envio: o arquivo escolhido vai ao Storage e é registrado
  await ev(page, `(() => {
    const i = document.getElementById('aq-file');
    const dt = new DataTransfer();
    dt.items.add(new File(['%PDF-1'], 'Nova carta.pdf', { type: 'application/pdf' }));
    i.files = dt.files;
    i.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  await page.waitFor("[...document.querySelectorAll('#aq-lista .aq-nome')].some((a) => a.textContent === 'Nova carta.pdf')", 8000)
    .catch(() => problem('o arquivo enviado não apareceu na lista'));
  const sent = calls.filter((c) => c.method === 'POST' && c.path.startsWith(`/storage/v1/object/mesa/${MASTER_TABLE}/`));
  const reg = JSON.parse(writes('POST', '/rest/v1/arquivos')[1]?.body ?? 'null');
  if (sent.length !== 1 || !/-Nova_carta\.pdf$/.test(sent[0].path) || reg?.nome !== 'Nova carta.pdf' || reg?.tipo !== 'application/pdf' || reg?.visivel_jogadores !== false) problem(`o envio: ${JSON.stringify({ sent, reg })}`);

  // remover: cancelado não apaga; confirmado apaga o arquivo e a linha
  await press(page, '#aq-lista li[data-aq="p2-aq-1"] .aq-rm');
  if (!(await dialogOpen(page))) problem('remover não perguntou');
  if (!(await ev(page, "document.querySelector('dialog.ui-dlg[open]').classList.contains('perigo')"))) problem('o diálogo de remover não é o de perigo');
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
  await wait(300);
  if (writes('DELETE', '/rest/v1/arquivos').length) problem('o diálogo cancelado apagou');
  await press(page, '#aq-lista li[data-aq="p2-aq-1"] .aq-rm');
  await dialogOpen(page);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await page.waitFor("!document.querySelector('#aq-lista li[data-aq=\"p2-aq-1\"]')", 8000).catch(() => problem('o item removido ficou na lista'));
  const storageDel = writes('DELETE', '/storage/v1/object/mesa');
  if (writes('DELETE', '/rest/v1/arquivos').length !== 1 || storageDel.length !== 1 || !String(storageDel[0].body).includes(`${MASTER_TABLE}/1-carta.pdf`)) problem(`remover apagou: ${JSON.stringify({ storageDel, linhas: writes('DELETE', '/rest/v1/arquivos') })}`);

  // o jogador
  const other = await open(`mesa/arquivos?id=${PLAYER_TABLE}`);
  await ready(other.page);
  await listReady(other.page);
  got = await ev(other.page, LIST);
  const sayP = (m) => problem(`Arquivos do jogador, ${m}: ${JSON.stringify(got)}`);
  if (got.dica || got.enviar || got.link) sayP('sem dica nem botões');
  if (got.itens.length !== 1 || got.itens[0].nome !== 'Liberado' || got.itens[0].todos !== null || got.itens[0].seletor !== null || got.itens[0].remover) sayP('só o liberado, sem controles');
  return `ilhas em ${hydrateMs} ms`;
}
