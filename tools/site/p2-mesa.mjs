// As entradas das páginas da mesa na Prova 2 (F5, F7, F9 e F10): `mesa/` (o Escudo), `mesa/grupo/`, `mesa/criaturas/`,
// `mesa/diario/` e `mesa/arquivos/` pedem login e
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
//   nas Criaturas o mestre: o pacote próprio, a dica, a busca e o filtro de liberação; os cartões (o apelido escapado, a Defesa com e
//                sem o equipamento, a criatura fora do bestiário), a contagem; a busca sem acento e o adicionar; o
//                filtro de texto, a ordem por Ameaça e o botão de três estados; as anotações que esperam e gravam
//                uma vez; liberar; a variante (abre com o que a linha tem, grava, e "Voltar ao original" desistido
//                deixa a janela aberta); a forma guardada no aparelho; o card da criatura (pela arte e pelo botão, a
//                criatura inteira, o equipamento trocado e guardado, o ✕, o fundo e o Esc, o foco e o Tab preso, nada abre o bestiário); remover (cancelado
//                não apaga). O jogador: a view, sem busca, sem notas, sem controles.
//
//   nos Mapas    `p2-mapas.mjs` (a página do Mestre que ainda não tem aba).
//
//   sem sessão   a página manda para `entrar/?proximo=<caminho com a consulta>` e não lê as tabelas;
//   com sessão   no Escudo, o mestre: a página aberta por `mesa?id=` (sem barra, como `mesas/` escreve), o
//                cabeçalho (nome, papel, descrição, código), as abas com o `?id=`, a trilha e o título; o novo
//                código (o diálogo cancelado não chama nada; o confirmado troca o código na tela) e a edição (o
//                nome sem as bordas vai e volta para o cabeçalho). No Grupo, o jogador: aberto pelo Escudo, vai
//                para o Grupo; sem a aba do mestre, sem o código, com "Sair", que pergunta, apaga o vínculo e
//                volta para `mesas/`.
import { readFileSync } from 'node:fs';
import { addMapRoutes, checkMaps, checkShieldMaps, drawnCombat } from './p2-mapas.mjs';
import { addRoutes as addMesasRoutes } from './p2-mesas.mjs';
import { fakeUser } from './p2-sessao.mjs';

export const MESA_RELS = ['mesa/', 'mesa/grupo/', 'mesa/criaturas/', 'mesa/diario/', 'mesa/arquivos/', 'mesa/mapas/'];
export const MESA_ENTRIES = MESA_RELS.flatMap((rel) => [
  { rel, part: null, viewer: 'sem sessão' },
  { rel, part: null, viewer: 'com sessão' },
]);

/** A entrada é de uma página da mesa? */
export const isMesaEntry = (rel, viewer) => MESA_RELS.includes(rel) && MESA_ENTRIES.some((e) => e.viewer === viewer);

const MASTER_TABLE = 'p2-mesa-1';
/** `mesas.limites_criacao`: `undefined` é o banco sem a coluna. */
const LIMITS = { value: undefined, refuse: false };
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

/** As criaturas de mentira, por servidor falso (a prova do mestre recomeça delas). */
const creatureStores = new WeakMap();
function freshCreatures(fakeAuth) {
  const row = (id, mesa, monstro, extra) => ({ id, mesa_id: mesa, monstro_id: monstro, notas: '', apelido: '', grupo: '', dados: {}, visivel_jogadores: false, ordem: 0, criado_em: '2026-12-01T00:00:00Z', ...extra });
  const rows = [
    row('p2-cr-1', MASTER_TABLE, 'aboleth', { notas: '<n>', grupo: 'Emboscada', visivel_jogadores: true }),
    row('p2-cr-2', MASTER_TABLE, 'arconte-trombeta', { apelido: 'Chefe <x>' }),
    row('p2-cr-3', MASTER_TABLE, 'arconte-cao', {}),
    row('p2-cr-4', MASTER_TABLE, 'sumiu', {}),
    row('p2-cr-5', PLAYER_TABLE, 'aboleth', { notas: 'segredo do mestre', visivel_jogadores: true }),
    row('p2-cr-6', PLAYER_TABLE, 'aasimar', { visivel_jogadores: false }),
  ];
  const d = { rows, next: 1 };
  creatureStores.set(fakeAuth, d);
  return d;
}
const creatureStore = (fakeAuth) => creatureStores.get(fakeAuth) ?? freshCreatures(fakeAuth);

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

// Uma ficha pequena (o pacote da ficha resumida calcula o resumo dela no navegador, com o `dados/ficha-card.json`).
const SHEET = { attrs: { forca: 3, destreza: 4, vigor: 4, percepcao: 3 }, skills: { prontidao: 2, armas: 2 }, centelha: 1 };

/** Os membros de cada mesa: quem abriu e os outros. */
function membersOf(table, user) {
  if (table === MASTER_TABLE) return [{ papel: 'mestre', user_id: user.id }, { papel: 'jogador', user_id: 'p2-colega' }];
  if (table === PLAYER_TABLE) return [{ papel: 'mestre', user_id: 'outra-pessoa' }, { papel: 'jogador', user_id: user.id }];
  return [];
}

/** Os nomes da prova de ordem (o `localeCompare` do navegador): maiúscula, acento e o nulo, que o site ordena
 * como o texto "null". Ligada só na última visita do mestre ao Grupo. */
const ORDER = { on: false };
const ORDER_NAMES = ['ana', 'Ágata', 'Zed', 'Bruno', null, 'Émile', 'bruno'];

/** As fichas de uma mesa (`GET personagens?mesa_id=eq.…`, a do Grupo); a rota é do `p2-mesas.mjs`. */
export function groupCharacters(entry, session) {
  const table = eq(entry.query.mesa_id);
  const user = session.user.id;
  if (entry.query.select?.startsWith('dono_id')) {
    return { json: table === MASTER_TABLE ? [{ dono_id: 'p2-colega', vaga: null }, { dono_id: null, vaga: 'Vaga' }] : [] };
  }
  const row = (id, extra) => ({ id, nome: null, conceito: null, dono_id: null, status: 'rascunho', imagem_path: null, imagem_pos: null, ficha: SHEET, revisao_nota: null, vaga: null, codigo_vaga: null, resumo: null, ...extra });
  if (table === MASTER_TABLE) {
    const rows = [row('p2-g1', { nome: 'Kael', conceito: 'Batedor', dono_id: 'p2-colega', status: 'enviado' }), row('p2-g2', { nome: 'Vaga do arqueiro', vaga: 'Arqueiro', codigo_vaga: 'A1B2C3' })];
    if (ORDER.on) rows.push(...ORDER_NAMES.map((nome, i) => row(`p2-o${i}`, { nome, dono_id: user })));
    return { json: rows };
  }
  if (table === PLAYER_TABLE) return { json: [row('p2-g3', { nome: 'Minha <ficha>', dono_id: user, status: 'aprovado' })] };
  return { json: [] };
}

/** O papel da pessoa numa mesa (`GET mesa_membros?mesa_id=eq.…&user_id=eq.…`), os jogadores (`papel=eq.jogador`, os
 * Arquivos) ou, sem `user_id`, os membros do Grupo; a rota é do `p2-mesas.mjs`. */
export function memberRole(entry, session) {
  const table = eq(entry.query.mesa_id);
  if (entry.query.papel === 'eq.jogador') return { json: table === MASTER_TABLE ? PLAYERS.map((p) => ({ user_id: p.id, papel: 'jogador' })) : [] };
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
  // só as mesas desta prova: as de outras provas (`personagem/`) têm rota própria
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/mesas' && [MASTER_TABLE, PLAYER_TABLE].includes(eq(q?.id)), ({ entry, session }) => {
    if (!session) return denied;
    const t = tables(session.user)[eq(entry.query.id)];
    return { json: t ? [{ ...t, ...(LIMITS.value === undefined ? {} : { limites_criacao: LIMITS.value }) }] : [] };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/regenerar_codigo', ({ session }) => (session ? { json: 'NOVO42' } : denied));
  // os limites da criação pedem a linha de volta; com `LIMITS.refuse`, quem pede não é o Mestre: zero linhas, sem erro
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/mesas', ({ entry, session }) => {
    if (!session) return denied;
    if (!('limites_criacao' in JSON.parse(entry.body))) return { status: 204 };
    return { json: LIMITS.refuse ? [] : [{ id: eq(entry.query.id) }] };
  });
  fakeAuth.route('DELETE', (p) => p === '/rest/v1/mesa_membros', ({ session }) => (session ? { status: 204 } : denied));
  // os nomes dos jogadores (o `nomesDe`)
  fakeAuth.route('GET', (p) => p === '/rest/v1/profiles', ({ entry, session }) => {
    if (!session) return denied;
    const ids = (entry.query.id ?? '').replace(/^in\.\(/, '').replace(/\)$/, '').split(',').map((s) => s.replace(/"/g, ''));
    // os jogadores dos Arquivos e os do Grupo
    const known = { ...Object.fromEntries(PLAYERS.map((p) => [p.id, p.nome])), 'p2-colega': 'Bia <B>', 'outra-pessoa': 'Mestra', [session.user.id]: 'Ana' };
    return { json: ids.filter((i) => i in known).map((id) => ({ id, nome: known[id] })) };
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
  // as criaturas: o mestre lê a tabela; o jogador, a view (só as liberadas, sem as notas)
  fakeAuth.route('GET', (p) => p === '/rest/v1/mesa_criaturas', ({ entry, session }) => {
    if (!session) return denied;
    return { json: creatureStore(fakeAuth).rows.filter((r) => r.mesa_id === eq(entry.query.mesa_id)) };
  });
  fakeAuth.route('GET', (p) => p === '/rest/v1/criatura_visao', ({ entry, session }) => {
    if (!session) return denied;
    return { json: creatureStore(fakeAuth).rows.filter((r) => r.mesa_id === eq(entry.query.mesa_id) && r.visivel_jogadores).map(({ notas, ...r }) => r) };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/mesa_criaturas', ({ entry, session }) => {
    if (!session) return denied;
    const d = creatureStore(fakeAuth);
    d.rows.push({ id: `p2-cr-novo-${d.next++}`, notas: '', apelido: '', grupo: '', dados: {}, visivel_jogadores: false, ...JSON.parse(entry.body || '{}') });
    return { status: 201 };
  });
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/mesa_criaturas', ({ entry, session }) => {
    if (!session) return denied;
    const row = creatureStore(fakeAuth).rows.find((r) => r.id === eq(entry.query.id));
    if (row) Object.assign(row, JSON.parse(entry.body || '{}'));
    return { status: 204 };
  });
  fakeAuth.route('DELETE', (p) => p === '/rest/v1/mesa_criaturas', ({ entry, session }) => {
    if (!session) return denied;
    const d = creatureStore(fakeAuth);
    d.rows = d.rows.filter((r) => r.id !== eq(entry.query.id));
    return { status: 204 };
  });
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
  // o Escudo (F8): os ganchos e a contagem do Códice do Mestre (o nome da tabela montado por partes, ADR 0011)
  fakeAuth.route('GET', (p) => p === `/rest/v1/mesa_${'co' + 'dex'}`, ({ entry, session }) => {
    if (!session) return denied;
    if (eq(entry.query.mesa_id) !== MASTER_TABLE) return { json: [] };
    const rows = [
      { id: 'p2-cx-1', nome: 'O farol <apagado>', resumo: 'Alguém viu luz na torre', tipo: 'gancho', visivel_jogadores: true },
      { id: 'p2-cx-2', nome: 'A dívida', resumo: '', tipo: 'gancho', visivel_jogadores: false },
    ];
    return { json: entry.query.tipo === 'eq.gancho' ? rows : rows.map((r) => ({ visivel_jogadores: r.visivel_jogadores })) };
  });
  // os combates da mesa (tarefa 145, F6a), como o `grid_combates_do_mestre` e o `grid_encerrar_combate` do banco
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_combates_do_mestre', async ({ entry, session }) => {
    if (!session) return denied;
    if (JSON.parse(entry.body).p_mesa !== MASTER_TABLE) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'mesa_inexistente' } };
    // a lista demora, como num banco de verdade: a fala do botão sai antes de ela chegar
    await new Promise((ok) => setTimeout(ok, 200));
    if (combatsDown) return { status: 500, json: { code: 'XX000', details: null, hint: null, message: 'caiu' } };
    return { json: COMBATS };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_encerrar_combate', async ({ entry, session }) => {
    if (!session) return denied;
    const { p_combate: id, p_encerrar: end } = JSON.parse(entry.body);
    if (combatsHold) await combatsHold;
    const c = COMBATS.find((x) => x.id === id);
    if (!c?.meu) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } };
    if (!end && combatsFull) return { status: 413, json: { code: 'PT413', details: null, hint: null, message: 'combates_demais' } };
    c.encerrado_em = end ? '2026-12-23T12:00:00+00:00' : null;
    return { json: { encerrado_em: c.encerrado_em } };
  });
  addMapRoutes(fakeAuth, MASTER_TABLE, denied);
  // abrir um combate (F6c): o mapa guardado na mesa e a função `mesa-intencao`
  fakeAuth.route('GET', (p) => p === '/rest/v1/grid_mapa', ({ entry, session }) => (session ? { json: MAPS.filter((m) => ['mesa_id', 'nome'].every((k) => !entry.query[k] || m[k] === eq(entry.query[k]))).map(({ id, texto }) => ({ id, texto })) } : denied));
  fakeAuth.route('POST', (p) => p === '/rest/v1/grid_mapa', ({ entry, session }) => {
    if (!session) return denied;
    MAPS.push({ id: `50000000-0000-4000-8000-00000000000${MAPS.length + 1}`, ...JSON.parse(entry.body) });
    return { status: 201, json: { id: MAPS.at(-1).id } };
  });
  fakeAuth.route('POST', (p) => p === '/functions/v1/mesa-intencao', ({ entry, session }) => {
    if (!session) return denied;
    const drawn = drawnCombat(entry.query);
    if (drawn) return drawn;
    const map = MAPS.find((m) => m.id === entry.query.mapa && m.mesa_id === MASTER_TABLE);
    if (entry.query.acao !== 'novo_combate' || entry.query.mesa !== MASTER_TABLE || entry.query.sistema !== 'pgr' || !map) return { status: 404, json: { erro: 'mapa_inexistente' } };
    if (combatsFull) return { status: 413, json: { erro: 'combates_demais' } };
    const id = COMBAT(9 - opensLeft);
    COMBATS.unshift({ id, mapa: { id: map.id, nome: map.nome }, sistema: 'pgr', criado_em: '2026-12-23T13:00:00+00:00', encerrado_em: null, mostrado: null, meu: true });
    opensLeft -= 1;
    // o segundo abre, e a resposta se perde no caminho
    return opensLeft ? { status: 201, json: { combate: id, seq: 0, hash: '0' } } : { status: 500, json: { erro: 'erro_interno' } };
  });
  // mostrar aos jogadores e a lista do grupo, como o `grid_mostrar_combate` e o `grid_combates_da_mesa`
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_mostrar_combate', ({ entry, session }) => {
    if (!session) return denied;
    const { p_combate: id, p_nome: nome } = JSON.parse(entry.body);
    const c = COMBATS.find((x) => x.id === id);
    if (!c?.meu) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } };
    c.mostrado = nome === null ? null : { nome, desde: '2026-12-23T12:30:00+00:00' };
    return { json: c.mostrado };
  });
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_combates_da_mesa', async ({ entry, session }) => {
    if (!session) return denied;
    const { p_mesa: table } = JSON.parse(entry.body);
    if (table === MASTER_TABLE) return { json: [] };
    if (table !== PLAYER_TABLE) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'mesa_inexistente' } };
    const now = sharedNew;
    await sharedHold;
    if (sharedDown) return { status: 500, json: { code: 'XX000', details: null, hint: null, message: 'caiu' } };
    return { json: [...now, { id: COMBAT(1), nome: LONG_NAME, desde: '2026-12-23T12:30:00+00:00', encerrado: false }, { id: COMBAT(3), nome: `Z${LONG_NAME.slice(1)}`, desde: '2026-12-21T12:30:00+00:00', encerrado: true }] };
  });
  // o Grupo: os colegas vistos por fora, o resumo gravado
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grupo_visivel', ({ session }) => (session
    ? { json: [{ id: 'p2-g9', nome: 'Colega', conceito: null, dono_id: 'outra-pessoa', imagem_path: null, nivel: 'fisico', dados: { forca: 2, destreza: 3, vigor: 1, aparencia: 2, raca: 'elfo' }, extra: { pv: 14 } }] }
    : denied));
  fakeAuth.route('PATCH', (p) => p === '/rest/v1/personagens', ({ session }) => (session ? { status: 204 } : denied));
  // as ações do Grupo : aprovar e atribuir dão certo; a vaga nova volta com o código; o código errado é recusado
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
  // o WebAssembly que cada aba pediu (sobrevive à navegação, ao contrário do `performance`)
  const wasmAsked = [];
  const open = async (path) => {
    const tab = await env.newTab(env.contextId, ctx);
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const { method, url } = p.request;
      if (url.includes('/pkg/') && url.split('?')[0].endsWith('.wasm')) wasmAsked.push(url.split('?')[0].split('/').pop());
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
    // sem o ?id=, o aviso fica na própria página, antes da sessão, como no atual (tarefa 130)
    const { page: bare } = await open(rel);
    const noId = await bare.waitFor("!document.getElementById('mesa-erro').hidden", 15000).then(() => ev(bare, "({ text: document.getElementById('mesa-erro').textContent, at: location.pathname + location.search })"), async () => ({ text: null, at: await where(bare) }));
    if (noId.text !== 'Mesa não informada. Volte para Mesas / Fichas e escolha uma.' || noId.at !== `${base}${rel}`) problem(`sem o ?id=: ${JSON.stringify(noId)}`);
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
  // O cabeçalho ou o erro à vista. A conta aceita a página ainda sem os dois elementos (tarefa G010): logo depois
  // de uma navegação, como a do jogador do Escudo para o Grupo, o `location` já é o da página nova e o documento
  // dela ainda está sendo lido; `getElementById` dá null, e o erro de leitura derrubava a espera na primeira volta,
  // como se o cabeçalho nunca viesse. A condição não mudou: o cabeçalho ou o erro, à vista, em até 15 s.
  const ready = (page) => page.waitFor("(() => { const t = document.getElementById('mesa-topo'), e = document.getElementById('mesa-erro'); return (!!t && !t.hidden) || (!!e && !e.hidden); })()", 15000)
    .catch(async (e) => problem(`o cabeçalho não apareceu (em ${await where(page)}: ${e.message})`));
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

  if (rel === 'mesa/mapas/') {
    return checkMaps({ ctx, wasmAsked, base, open, ev, ready, dialogOpen, press, problem, calls, tables: { master: MASTER_TABLE, player: PLAYER_TABLE }, session: scenario });
  }
  if (rel === 'mesa/criaturas/') {
    return checkCreatures({ wasmAsked, fakeAuth, base, open, ev, ready, dialogOpen, press, problem, calls });
  }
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
    if (got.abas.length !== 5 || escudo?.href !== `${base}mesa?id=${MASTER_TABLE}` || !escudo?.aparece || !escudo?.atual || grupo?.href !== `${base}mesa/grupo?id=${MASTER_TABLE}` || grupo?.atual) say('as abas');
    if (got.voltar !== `${base}mesas` || got.titulo !== 'Mesa do Norte · Centelha') say('o voltar e o título');
    if (JSON.stringify(got.trilha) !== JSON.stringify(['Início', 'Mesas / Fichas', 'Mesa do Norte'])) say('a trilha');
    await checkShield({ page, ev, press, problem, calls, waitUntil, base });
    await checkCombats({ page, ev, press, problem, calls, waitUntil, base, dialogOpen });
    await checkShieldMaps({ ctx, page, ev, press, problem, calls, base, master: MASTER_TABLE, session: scenario });
    // o teto e a leitura que cai, que a prova dos combates manda de propósito
    for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*(\/rpc\/grid_(encerrar_combate|combates_do_mestre)|\?acao=novo_combate|assets\/grid\/mapas\/)/.test(ctx.messages[i])) ctx.messages.splice(i, 1);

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
    const patch = calls.find((c) => c.method === 'PATCH' && c.path === '/rest/v1/mesas' && !c.body?.includes('"revelar"'));
    if (!patch || JSON.stringify(JSON.parse(patch.body ?? 'null')) !== JSON.stringify({ nome: 'Mesa Nova', descricao: 'Aos sábados' }) || patch.query !== `?id=eq.${MASTER_TABLE}`) problem(`a edição mandou: ${JSON.stringify(patch)}`);
    if (await ev(page, "document.getElementById('mesa-desc').textContent") !== 'Aos sábados') problem('a descrição editada não voltou ao cabeçalho');

    // o Grupo do mestre: os cartões com o resumo do motor, o aviso das enviadas, as duas tabelas e os membros
    await ev(page, `location.href = ${JSON.stringify(`${base}mesa/grupo?id=${MASTER_TABLE}`)}`);
    await page.waitFor("location.pathname.endsWith('/mesa/grupo/') && document.querySelectorAll('#pers-grade .pc-card').length > 0 && document.querySelectorAll('#membros li').length > 0", 15000)
      .catch(async () => problem(`o Grupo do mestre não desenhou: ${await ev(page, "document.getElementById('pers-grade')?.innerHTML.slice(0, 300)").catch(() => '?')}`));
    const g = await ev(page, GROUP);
    const sayG = (m) => problem(`Grupo do mestre, ${m}: ${JSON.stringify(g)}`);
    // o pacote próprio do Grupo (ADR 0010) e o da ficha resumida (o resumo das fichas), e não o da conta
    const wasm = await ev(page, "performance.getEntriesByType('resource').map((r) => r.name.split('?')[0]).filter((n) => n.endsWith('.wasm') && n.includes('/pkg/')).map((n) => n.split('/').pop())");
    if (!wasm.includes('centelha_grupo_bg.wasm') || !wasm.includes('centelha_ficha_card_bg.wasm') || wasm.includes('centelha_conta_bg.wasm')) sayG(`o WebAssembly baixado foi ${JSON.stringify(wasm)}`);
    if (JSON.stringify(g.nomes) !== JSON.stringify(['Vaga do arqueiro', 'Kael'])) sayG('os cartões (a vaga sobe)');
    if (g.semResumo) sayG('o pacote da ficha resumida não resumiu as fichas');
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
    // reaberto antes de o "close" do "Cancelar" chegar: o fechamento velho não responde pela abertura nova (tarefa 110)
    await press(page, '#nova-vaga');
    await ev(page, "document.getElementById('vg-cancelar').click(); document.getElementById('nova-vaga').click()");
    await new Promise((ok) => setTimeout(ok, 200));
    await ev(page, "document.getElementById('vaga-dlg').dispatchEvent(new Event('close'))");
    await new Promise((ok) => setTimeout(ok, 100));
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

    // os limites da criação: sem a coluna, nada aparece; com ela, só o que está preenchido vai, em inteiros
    if (!(await ev(page, "document.getElementById('limites-caixa').hidden"))) problem('sem a coluna no banco, os limites apareceram');
    LIMITS.value = { atributo: 5 };
    try {
      await ev(page, 'location.reload()');
      const fields = "['limite-atributo', 'limite-habilidade', 'limite-centelha'].map((id) => document.getElementById(id))";
      await page.waitFor(`document.getElementById('limites-caixa')?.hidden === false && JSON.stringify(${fields}.map((i) => i.value)) === '["5","",""]'`, 15000).catch(() => problem('os limites da mesa não apareceram'));
      const saveLimits = async (values, refuse = false) => {
        LIMITS.refuse = refuse;
        const from = tablePatches().length;
        await ev(page, `(() => { document.getElementById('limites-salvo').textContent = ''; const v = ${JSON.stringify(values)}; ${fields}.forEach((i, k) => { i.value = v[k]; }); document.getElementById('limites-salvar').click(); })()`);
        return () => tablePatches().slice(from);
      };
      for (const [values, want] of [[['4', '', '0'], { atributo: 4, centelha: 0 }], [['', '', ''], null]]) {
        const sent = await saveLimits(values);
        await page.waitFor("document.getElementById('limites-salvo').textContent === 'Salvo'", 8000).catch(() => problem('"Salvar" dos limites não piscou "Salvo"'));
        if (JSON.stringify(sent()) !== JSON.stringify([JSON.stringify({ limites_criacao: want })])) problem(`os limites ${JSON.stringify(values)}: ${JSON.stringify(sent())}`);
      }
      for (const [values, refuse, text, writes] of [[['13', '', ''], false, 'de 0 a 12', 0], [['4', '', ''], true, 'só o Mestre desta mesa', 1]]) {
        const sent = await saveLimits(values, refuse);
        if (!(await dialogOpen(page))) problem(`os limites ${JSON.stringify(values)} não disseram nada`);
        const why = await ev(page, "document.querySelector('dialog.ui-dlg[open] .ui-dlg-msg')?.textContent ?? ''");
        if (!why.includes(text) || sent().length !== writes || (await ev(page, "document.getElementById('limites-salvo').textContent"))) problem(`os limites recusados: ${JSON.stringify([why, sent()])}`);
        await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
      }
    } finally {
      LIMITS.value = undefined;
      LIMITS.refuse = false;
    }

    // a ordem das fichas: a do pacote da conta contra a fórmula do site rodando neste navegador (grupo.astro:286)
    ORDER.on = true;
    try {
      await ev(page, 'location.reload()');
      await page.waitFor(`document.querySelectorAll('#pers-grade .pc-card:not(.de-fora)').length === ${2 + ORDER_NAMES.length}`, 15000)
        .catch(() => problem('o Grupo com os nomes da prova de ordem não desenhou'));
      const rows = [{ nome: 'Kael', vaga: null }, { nome: 'Vaga do arqueiro', vaga: 'Arqueiro' }, ...ORDER_NAMES.map((nome) => ({ nome, vaga: null }))];
      const order = await ev(page, `(() => {
        const rows = ${JSON.stringify(rows)};
        const site = rows.slice().sort((a, b) => (b.vaga ? 1 : 0) - (a.vaga ? 1 : 0) || String(a.nome).localeCompare(String(b.nome)));
        const cards = [...document.querySelectorAll('#pers-grade .pc-card:not(.de-fora) .pc-nome')].map((e) => e.textContent.trim());
        return { site: site.map((r) => r.nome), cards };
      })()`);
      const shown = (n) => n || 'Personagem';
      if (JSON.stringify(order.cards) !== JSON.stringify(order.site.map(shown))) problem(`a ordem das fichas: ${JSON.stringify(order)}`);
    } finally {
      ORDER.on = false;
    }
    return `ilhas em ${hydrateMs} ms`;
  }

  // o jogador no Escudo vai para o Grupo
  const before = calls.length;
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
  // os combates que o Mestre mostrou: o nome dado, o link da página do jogador e nenhum botão
  await page.waitFor("document.querySelectorAll('#combates [data-combate]').length === 2", 10000).catch(() => problem('a lista dos combates do grupo não chegou'));
  const seen = await ev(page, "[...document.querySelectorAll('#combates [data-combate]')].map((li) => [li.querySelector('b').textContent, li.querySelector('a').getAttribute('href'), li.querySelector('.cb-quando').textContent.endsWith(', encerrado'), li.querySelectorAll('button').length])");
  if (JSON.stringify(seen) !== JSON.stringify([[LONG_NAME, `${base}mesa/jogador/?id=${COMBAT(1)}`, false, 0], [`Z${LONG_NAME.slice(1)}`, `${base}mesa/jogador/?id=${COMBAT(3)}`, true, 0]])) problem(`os combates do grupo: ${JSON.stringify(seen)}`);
  await combatsFit(page, ev, problem, 'na aba Grupo');
  // o Mestre mostra outro com o jogador noutra aba: a volta lê a lista de novo, uma vez, e o foco fica no link em que estava
  const listed = () => calls.filter((c) => c.path === '/rest/v1/rpc/grid_combates_da_mesa').length;
  // sair da página e voltar, com os avisos de volta pedidos: os dois juntos, como no navegador, ou um só
  const comeBack = (visible = true, focus = true) => ev(page, `(() => { window.dispatchEvent(new Event('blur')); if (${visible}) document.dispatchEvent(new Event('visibilitychange')); if (${focus}) window.dispatchEvent(new Event('focus')); return true; })()`);
  const names = () => ev(page, "[...document.querySelectorAll('#combates [data-combate] b')].map((b) => b.textContent)");
  await ev(page, `document.querySelector('#combates [data-combate="${COMBAT(1)}"] a').focus()`);
  sharedNew = [{ id: COMBAT(5), nome: 'O <i>poço</i>', desde: '2026-12-24T12:30:00+00:00', encerrado: false }];
  const reads = listed();
  await comeBack();
  await page.waitFor("document.querySelectorAll('#combates [data-combate]').length === 3", 5000).catch(() => problem('a volta à página não trouxe o combate novo'));
  if ((await names())[0] !== 'O <i>poço</i>') problem(`a lista depois da volta: ${JSON.stringify(await names())}`);
  if (listed() !== reads + 1) problem(`a volta à página leu a lista ${listed() - reads} vezes`);
  if ((await ev(page, "document.activeElement?.closest('[data-combate]')?.dataset.combate")) !== COMBAT(1)) problem('a lista nova tirou o foco do link');
  // cada aviso basta sozinho, e o de quem não saiu não lê nada
  const pause = () => ev(page, 'new Promise((ok) => setTimeout(() => ok(true), 300))');
  for (const [why, visible, focus] of [['a página à vista', true, false], ['a janela com o foco', false, true]]) {
    const n = listed();
    await comeBack(visible, focus);
    await pause();
    if (listed() !== n + 1) problem(`só com o aviso d${why}, a volta leu a lista ${listed() - n} vezes`);
  }
  let count = listed();
  await ev(page, "(() => { window.dispatchEvent(new Event('focus')); return true; })()");
  await pause();
  if (listed() !== count) problem('sem sair da página, o foco leu a lista de novo');
  // a volta no meio de uma leitura lenta, que já saiu sem o combate novo: ela lê mais uma vez no fim, e só uma
  let free;
  sharedHold = new Promise((ok) => { free = ok; });
  await comeBack();
  if (!(await waitUntil(() => listed() === count + 1, 5000))) problem('a volta com a leitura lenta não leu a lista');
  sharedNew = [...sharedNew, { id: COMBAT(6), nome: 'A torre', desde: '2026-12-24T12:20:00+00:00', encerrado: false }];
  await comeBack();
  await comeBack();
  await pause();
  if (listed() !== count + 1) problem('a volta não esperou a leitura em andamento');
  sharedHold = null;
  free();
  await page.waitFor("document.querySelectorAll('#combates [data-combate]').length === 4", 5000).catch(() => problem('a volta no meio da leitura se perdeu: o combate novo não apareceu'));
  await pause();
  if (listed() !== count + 2) problem(`duas voltas no meio da leitura deram ${listed() - count - 1} leituras no fim`);
  count = listed();
  // a leitura que cai na volta deixa a lista como está
  sharedDown = true;
  await comeBack();
  if (!(await waitUntil(() => listed() === count + 1, 5000))) problem('a segunda volta não leu a lista');
  await ev(page, 'new Promise((ok) => setTimeout(() => ok(true), 300))');
  if ((await names()).length !== 4) problem(`a leitura que caiu mexeu na lista: ${JSON.stringify(await names())}`);
  sharedDown = false;
  for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_combates_da_mesa/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  // nem de passagem pelo Escudo ele pede os combates do Mestre
  const asked = calls.slice(before).filter((c) => /grid_(combates_do_mestre|encerrar_|mostrar_)/.test(c.path)).map((c) => c.path);
  if (asked.length) problem(`o jogador pediu os combates do Mestre: ${asked}`);
  const g = await ev(page, GROUP);
  const sayG = (m) => problem(`Grupo do jogador, ${m}: ${JSON.stringify(g)}`);
  if (JSON.stringify(g.nomes) !== JSON.stringify(['Minha <ficha>']) || JSON.stringify(g.deFora) !== JSON.stringify(['Colega'])) sayG('os cartões');
  if (JSON.stringify(g.fisico) !== JSON.stringify(['Força2', 'Destreza3', 'Vigor1', 'Aparência2'])) sayG('o físico do colega');
  if (g.semResumo) sayG('o pacote da ficha resumida não resumiu a ficha');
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

/** A entrada com sessão do Diário: o mestre na mesa dele, depois o jogador na outra. */
/**
 * O Escudo do mestre (F8): o pacote dele (ADR 0010) e o da ficha resumida, o grupo com as barras, os ganchos, as notas,
 * o resumo do que os jogadores veem, o painel (contagem, trava, gravar) e a página a 1280 e a 375 px sem rolagem de lado.
 */
// os combates da mesa: dois de quem pede, um com HTML no nome do mapa, um de outro Mestre
const COMBAT = (n) => `00000000-0000-4000-8000-0000000f6a${String(n).padStart(2, '0')}`;
const COMBATS = [
  { id: COMBAT(1), mapa: { id: 'm1', nome: 'Ponte <b>velha</b>' }, sistema: 'pgr', criado_em: '2026-12-23T01:30:00+00:00', encerrado_em: null, mostrado: null, meu: true },
  { id: COMBAT(2), mapa: { id: 'm2', nome: 'Sala' }, sistema: 'pgr', criado_em: '2026-12-22T11:00:00+00:00', encerrado_em: null, mostrado: null, meu: false },
  { id: COMBAT(3), mapa: { id: 'm3', nome: 'Torre' }, sistema: 'pgr', criado_em: '2026-12-21T11:00:00+00:00', encerrado_em: '2026-12-21T13:00:00+00:00', mostrado: null, meu: true },
];
/** Um nome no teto do banco (80 letras), com HTML e sem um espaço onde quebrar. */
const LONG_NAME = `A<i>travessia</i>${'M'.repeat(63)}`;
/** No telefone (375 px), nada da lista dos combates passa da tela. A largura é a pedida: a da janela cresce com o que transborda. */
async function combatsFit(page, ev, problem, where) {
  await page.send('Emulation.setDeviceMetricsOverride', { width: 375, height: 812, deviceScaleFactor: 1, mobile: true });
  await new Promise((ok) => setTimeout(ok, 200));
  const wide = await ev(page, "[...document.querySelectorAll('#combates *, #combate-novo, #combate-novo *:not(option)')].filter((e) => { const r = e.getBoundingClientRect(); return r.right > 376 || r.left < -1; }).map((e) => `${e.tagName} ${e.textContent.slice(0, 30)}`)");
  if (wide.length) problem(`no telefone, a lista dos combates ${where} passa da tela: ${JSON.stringify(wide)}`);
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
}
let combatsDown = false;
// a lista do grupo: o que o Mestre mostrou depois, e a leitura que cai
let sharedNew = [];
let sharedDown = false;
let sharedHold = null;
// o mesmo mapa, guardado noutra mesa: o combate não pode abrir nele
const MAPS = [{ id: '50000000-0000-4000-8000-000000000001', mesa_id: 'p2-mesa-9', nome: 'Corredor com duas salas', texto: readFileSync(new URL('../../crates/centelha-web/art/grid/mapas/corredor-com-duas-salas.json', import.meta.url), 'utf8') }];
/** Quantos combates novos a função ainda abre: o último, sem responder que abriu. */
let opensLeft = 2;
let combatsFull = false;
/** Enquanto houver, o encerrar não responde. */
let combatsHold = null;

/** O bloco dos combates no Escudo: quem vê cada botão, a confirmação, encerrar, reabrir, o teto, a falha e a largura do telefone. */
async function checkCombats({ page, ev, press: tap, problem, calls, waitUntil, base, dialogOpen }) {
  const list = () => ev(page, `[...document.querySelectorAll('#combates [data-combate]')].map((li) => ({ id: li.dataset.combate, nome: li.querySelector('b').textContent, fim: !!li.closest('details'), abrir: li.querySelector('a')?.getAttribute('href') ?? null, atos: [...li.querySelectorAll('[data-ato]')].map((b) => b.dataset.ato).join() }))`);
  const said = () => ev(page, "document.getElementById('combates-fala').textContent");
  const says = async (want) => { if (!(await page.waitFor(`document.getElementById('combates-fala').textContent === ${JSON.stringify(want)}`, 5000).then(() => true, () => false))) problem(`Combates: a fala é ${JSON.stringify(await said())}, e era ${JSON.stringify(want)}`); };
  const button = (n, act) => `[data-combate="${COMBAT(n)}"] [data-ato="${act}"]`;
  const ends = () => calls.filter((c) => c.path === '/rest/v1/rpc/grid_encerrar_combate');
  // a lista atende um botão por vez e diz quando está ocupada; copiar e a janela da pergunta não esperam
  const free = () => page.waitFor("!document.querySelector('#combates[aria-busy]')", 5000).catch(() => problem('a lista dos combates ficou ocupada'));
  const press = async (at, sel) => { if (sel.includes('data-ato') && !sel.includes('"link"')) await free(); return tap(at, sel); };
  const focused = () => ev(page, "(() => { const b = document.activeElement; return [b?.closest('[data-combate]')?.dataset.combate, b?.dataset.ato].join(); })()");
  await page.waitFor("document.querySelectorAll('#combates [data-combate]').length === 3", 15000).catch(() => problem('a lista dos combates não chegou'));
  const got = await list();
  const want = [
    { id: COMBAT(1), nome: 'Ponte <b>velha</b>', fim: false, abrir: `${base}mesa/combate/?id=${COMBAT(1)}`, atos: 'link,mostrar,encerrar' },
    { id: COMBAT(2), nome: 'Sala', fim: false, abrir: null, atos: 'link' },
    { id: COMBAT(3), nome: 'Torre', fim: true, abrir: `${base}mesa/combate/?id=${COMBAT(3)}`, atos: 'link,reabrir' },
  ];
  if (JSON.stringify(got) !== JSON.stringify(want)) problem(`a lista dos combates: ${JSON.stringify(got)}`);
  if (await ev(page, "document.querySelector('#combates details').open")) problem('os encerrados começam abertos');
  if (!/^aberto em \d\d\/\d\d\/2026 às \d\d:\d\d$/.test(await ev(page, "document.querySelector('#combates .cb-quando').textContent"))) problem(`a data do combate: ${await ev(page, "document.querySelector('#combates .cb-quando').textContent")}`);
  // a hora é a de quem lê: num fuso fixo, com o dia que muda dele para o do banco
  await page.send('Emulation.setTimezoneOverride', { timezoneId: 'America/Sao_Paulo' });
  // desistir da confirmação não faz nada
  await press(page, button(1, 'encerrar'));
  if (!(await dialogOpen(page))) problem('Encerrar não perguntou');
  if (!(await ev(page, "document.querySelector('dialog.ui-dlg[open] .ui-dlg-msg').textContent")).includes('Ponte <b>velha</b>')) problem('a pergunta não diz de que combate é');
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
  // a janela fecha na hora, e o fluxo dela só acaba no evento `close`, que numa aba sem quadro demora: aí ela sai da página
  await page.waitFor("!document.querySelector('dialog.ui-dlg')", 5000).catch(() => problem('a pergunta não fechou'));
  await new Promise((ok) => setTimeout(ok, 150));
  if (ends().length || (await said())) problem('desistir de encerrar mandou algo');
  // encerrar: o combate desce, a parte recolhida abre, e o foco vai ao Reabrir
  await press(page, button(1, 'encerrar'));
  await dialogOpen(page);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await says('Combate encerrado: Ponte <b>velha</b>.');
  if (ends().length !== 1 || ends()[0].body !== JSON.stringify({ p_combate: COMBAT(1), p_encerrar: true })) problem(`o pedido de encerrar: ${JSON.stringify(ends())}`);
  if (!(await page.waitFor(`document.querySelector('#combates details').open && !!document.querySelector('#combates details ${button(1, 'reabrir')}')`, 5000).then(() => true, () => false))) problem('o combate encerrado não desceu');
  if ((await focused()) !== `${COMBAT(1)},reabrir`) problem(`depois de encerrar, o foco está em ${await focused()}`);
  const when = await ev(page, `document.querySelector('[data-combate="${COMBAT(1)}"] .cb-quando').textContent`);
  if (when !== 'aberto em 22/12/2026 às 22:30, encerrado em 23/12/2026 às 09:00') problem(`a hora do combate: ${when}`);
  // o teto: a recusa em frase, e a lista como estava
  combatsFull = true;
  await press(page, button(1, 'reabrir'));
  await says('Esta mesa já tem 100 combates abertos. Encerre um antes de reabrir este.');
  combatsFull = false;
  // reabrir não pergunta, e o segundo clique, com o pedido no ar, não manda outro
  await free();
  if (!(await ev(page, `(() => { const b = document.querySelector(${JSON.stringify(button(1, 'reabrir'))}); b.click(); b.click(); return !!document.querySelector('#combates[aria-busy="true"]'); })()`))) problem('a lista ocupada não se diz ocupada');
  await says('Combate reaberto: Ponte <b>velha</b>.');
  if (await ev(page, "!!document.querySelector('dialog.ui-dlg[open]')")) problem('Reabrir perguntou');
  await waitUntil(() => ends().length >= 3);
  if (ends().length !== 3) problem(`encerrar e reabrir mandaram ${ends().length} pedidos, e eram 3`);
  await free();
  if ((await list())[0].atos !== 'link,mostrar,encerrar') problem('o combate reaberto não voltou aos abertos');
  // os encerrados que estavam abertos seguem abertos
  if (!(await ev(page, "document.querySelector('#combates details').open"))) problem('os encerrados se recolheram sozinhos');
  // com o banco calado, copiar o link não espera a vez
  let answer;
  combatsHold = new Promise((ok) => { answer = ok; });
  const sent = ends().length;
  await press(page, button(1, 'encerrar'));
  await dialogOpen(page);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await says('Encerrando…');
  await press(page, button(2, 'link'));
  if (!(await page.waitFor("/^(Link dos jogadores copiado: Sala|O navegador não deixou copiar)/.test(document.getElementById('combates-fala').textContent)", 5000).then(() => true, () => false))) problem(`com o banco calado, copiar o link ficou preso: ${await said()}`);
  // e a recusa de quem não o conduz mais relê a lista: os botões dele saem
  COMBATS[0].meu = false;
  combatsHold = null;
  answer();
  await says('Este combate não existe mais, ou não é você quem o conduz.');
  if (!(await page.waitFor(`!document.querySelector('${button(1, 'encerrar')}')`, 5000).then(() => true, () => false))) problem('depois da recusa, a lista não se releu');
  if ((await list())[0].atos !== 'link' || (await focused()) !== `${COMBAT(1)},link`) problem(`a lista relida: ${JSON.stringify((await list())[0])}, foco em ${await focused()}`);
  if (ends().length !== sent + 1) problem('a recusa mandou o pedido de novo');
  COMBATS[0].meu = true;
  // a leitura que cai depois do botão: as duas notícias, e a lista de antes
  combatsDown = true;
  await press(page, button(3, 'reabrir'));
  if (!(await page.waitFor("document.getElementById('combates-fala').textContent.startsWith('Combate reaberto: Torre. A lista não se atualizou. ')", 5000).then(() => true, () => false))) problem(`a leitura que caiu: ${await said()}`);
  if ((await list()).length !== 3) problem('a leitura que caiu apagou a lista');
  combatsDown = false;
  // o banco voltou: o mesmo botão traz a lista de agora
  await press(page, button(3, 'reabrir'));
  await says('Combate reaberto: Torre.');
  // mostrar aos jogadores: a pergunta avisa antes, o nome vai sem as bordas, e a linha conta
  const shows = () => calls.filter((c) => c.path === '/rest/v1/rpc/grid_mostrar_combate').map((c) => JSON.parse(c.body).p_nome);
  await press(page, button(1, 'mostrar'));
  await dialogOpen(page);
  if (!(await ev(page, "document.querySelector('dialog.ui-dlg[open] .ui-dlg-msg').textContent")).startsWith('O grupo inteiro passa a ver este combate')) problem('mostrar não avisa antes de revelar');
  await ev(page, "(() => { document.querySelector('dialog.ui-dlg[open] [name=v]').value = '  A <i>travessia</i> '; })()");
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await says('Os jogadores veem o combate como A <i>travessia</i>.');
  if (!(await page.waitFor(`document.querySelector('[data-combate="${COMBAT(1)}"] .cb-visto b')?.textContent === 'A <i>travessia</i>'`, 5000).then(() => true, () => false))) problem('a linha não diz como os jogadores veem o combate');
  if ((await focused()) !== `${COMBAT(1)},mostrar`) problem(`depois de mostrar, o foco está em ${await focused()}`);
  // a linha mais larga: o nome no teto do banco e todos os botões de quem conduz
  await press(page, button(1, 'mostrar'));
  await dialogOpen(page);
  await ev(page, `(() => { document.querySelector('dialog.ui-dlg[open] [name=v]').value = ${JSON.stringify(LONG_NAME)}; })()`);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await says(`Os jogadores veem o combate como ${LONG_NAME}.`);
  if (!(await page.waitFor(`document.querySelector('[data-combate="${COMBAT(1)}"] .cb-visto b')?.textContent === ${JSON.stringify(LONG_NAME)}`, 5000).then(() => true, () => false))) problem('a linha não trocou o nome');
  const acts = (await list()).find((c) => c.id === COMBAT(1)).atos;
  if (acts !== 'link,mostrar,tirar,encerrar') problem(`os botões do combate mostrado: ${acts}`);
  await combatsFit(page, ev, problem, 'no Escudo');
  await press(page, button(1, 'tirar'));
  if (!(await page.waitFor(`!document.querySelector('[data-combate="${COMBAT(1)}"] [data-ato="tirar"]')`, 5000).then(() => true, () => false))) problem('tirar da lista não mudou a linha');
  if (JSON.stringify(shows()) !== JSON.stringify(['A <i>travessia</i>', LONG_NAME, null])) problem(`os pedidos de mostrar: ${JSON.stringify(shows())}`);
  // abrir um combate novo: o texto do arquivo, byte a byte, e o foco no link dele
  // a planta acompanha o mapa escolhido
  const planned = (id) => page.waitFor(`(() => { const i = document.querySelector('img[data-planta="combate-mapa"]'); return !i.hidden && i.getAttribute('src').endsWith('/${id}.svg') && i.naturalWidth > 0 && i.alt.startsWith('Planta de '); })()`, 5000).then(() => true, () => false);
  if (!(await planned(await ev(page, "document.getElementById('combate-mapa').value")))) problem('a planta do primeiro mapa não apareceu');
  await ev(page, "(() => { const s = document.getElementById('combate-mapa'); s.value = 'taverna'; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
  if (!(await planned('taverna'))) problem('a planta não trocou com o mapa');
  const opens = () => calls.filter((c) => c.path === '/functions/v1/mesa-intencao');
  const stores = () => calls.filter((c) => c.method === 'POST' && c.path === '/rest/v1/grid_mapa').map((c) => JSON.parse(c.body));
  await free();
  await ev(page, "document.getElementById('combate-mapa').value = 'corredor-com-duas-salas'");
  await ev(page, "(() => { const b = document.getElementById('combate-abrir'); b.click(); b.click(); })()");
  await says('Combate aberto: Corredor com duas salas. Os jogadores ainda não o veem na lista deles.');
  if (!(await page.waitFor("document.querySelectorAll('#combates [data-combate]').length === 4", 5000).then(() => true, () => false))) problem('o combate novo não entrou na lista');
  if ((await ev(page, 'document.activeElement?.getAttribute("href")')) !== `${base}mesa/combate/?id=${COMBAT(7)}`) problem('o foco não foi ao link do combate novo');
  const file = await ev(page, `fetch(${JSON.stringify(`${base}assets/grid/mapas/corredor-com-duas-salas.json`)}).then((r) => r.text())`);
  if (opens().length !== 1 || stores().length !== 1 || stores()[0].texto !== file || stores()[0].nome !== 'Corredor com duas salas') problem(`abrir o combate mandou ${opens().length} pedidos e ${stores().length} mapas`);
  // outro no mesmo mapa não guarda o mapa de novo; sem a confirmação, a fala manda ver na lista, e ele está lá
  await free();
  await ev(page, "document.getElementById('combate-abrir').click()");
  await says('O servidor não confirmou o combate. Veja na lista se ele abriu antes de tentar de novo.');
  if (!(await page.waitFor("document.querySelectorAll('#combates [data-combate]').length === 5", 5000).then(() => true, () => false))) problem('sem a confirmação, a lista não se leu de novo');
  if (opens().length !== 2 || stores().length !== 1) problem(`o segundo combate: ${opens().length} pedidos e ${stores().length} mapas`);
  // no telefone, com os combates novos e o formulário de abrir
  await combatsFit(page, ev, problem, 'no Escudo, depois de abrir dois');
  // o arquivo do mapa que falha, e o que não chega no prazo (os 10 s da página viram 300 ms aqui): nada se pede ao banco
  let hang = false;
  page.on('Fetch.requestPaused', (p) => { if (!hang) page.send('Fetch.failRequest', { requestId: p.requestId, errorReason: 'ConnectionReset' }).catch(() => {}); });
  await page.send('Fetch.enable', { patterns: [{ urlPattern: '*assets/grid/mapas/*' }] });
  await ev(page, "(() => { const f = AbortSignal.timeout.bind(AbortSignal); AbortSignal.timeout = (ms) => f(ms === 10000 ? 300 : ms); return true; })()");
  const before = calls.length;
  for (hang of [false, true]) {
    await free();
    await ev(page, "document.getElementById('combates-fala').textContent = ''");
    await ev(page, "document.getElementById('combate-abrir').click()");
    await says('O mapa não chegou, e nada foi aberto. Confira a rede e tente de novo.');
  }
  await free();
  if (calls.slice(before).some((c) => /grid_mapa|mesa-intencao/.test(c.path))) problem(`sem o mapa, a página pediu ${JSON.stringify(calls.slice(before).map((c) => c.path))}`);
  await page.send('Fetch.disable');
  // a mesa cheia: a frase serve ao teto dos abertos e ao do total
  combatsFull = true;
  await ev(page, "document.getElementById('combate-abrir').click()");
  await says('O servidor não abriu: a mesa chegou a 100 combates abertos, ou a 1.000 contando os encerrados. Encerrar um só resolve o primeiro caso.');
  await free();
  combatsFull = false;
  if ((await list()).length !== 5) problem('a mesa cheia abriu um combate');
}

async function checkShield({ page, ev, press, problem, calls, waitUntil, base }) {
  // as notas rápidas chegam por último (`escudo::open` lê o grupo, os ganchos e as notas nessa ordem, e o resumo
  // já sai antes de tudo): sem esperar por elas, a prova lia o quadro ainda vazio (tarefa 114)
  await page.waitFor("document.querySelectorAll('#grupo-faixa .pj').length > 0 && document.querySelectorAll('#ganchos .gancho').length > 0 && !!document.querySelector('#rev-resumo li') && document.getElementById('notas-rapidas').textContent.trim() !== ''", 15000)
    .catch(async () => problem(`o Escudo não desenhou: ${await ev(page, "document.getElementById('mesa-corpo')?.innerHTML.slice(0, 400)").catch(() => '?')}`));
  const S = `(() => {
    const q = (s) => [...document.querySelectorAll(s)];
    return {
      wasm: performance.getEntriesByType('resource').map((r) => r.name.split('?')[0]).filter((n) => n.endsWith('.wasm') && n.includes('/pkg/')).map((n) => n.split('/').pop()),
      pjs: q('#grupo-faixa .pj .pj-nome').map((e) => e.textContent),
      barras: q('#grupo-faixa .pj .hpbar').length,
      ganchos: q('#ganchos .gancho .g-t').map((e) => e.textContent),
      notas: document.getElementById('notas-rapidas').textContent.trim(),
      resumo: q('#rev-resumo li').length,
      rolador: !!document.querySelector('.rolador.compact [data-rd="roll"]'),
      referencia: q('.ref-rapida details').length,
      atalhos: ['ir-grupo', 'ir-diario'].map((id) => document.getElementById(id)?.getAttribute('href')),
      coluna: getComputedStyle(document.querySelector('.escudo-baixo')).gridTemplateColumns.split(' ').length,
      deLado: document.documentElement.scrollWidth > innerWidth + 1,
      fundoPj: getComputedStyle(document.querySelector('#grupo-faixa .pj')).borderLeftWidth,
    };
  })()`;
  const s = await ev(page, S);
  const say = (m) => problem(`Escudo, ${m}: ${JSON.stringify(s)}`);
  if (!s.wasm.includes('centelha_escudo_bg.wasm') || !s.wasm.includes('centelha_ficha_card_bg.wasm') || s.wasm.includes('centelha_conta_bg.wasm')) say('o WebAssembly baixado');
  if (JSON.stringify(s.pjs) !== JSON.stringify(['Kael', 'Vaga do arqueiro'])) say('o grupo');
  if (s.barras < 2) say('as barras de Vida');
  if (s.ganchos.length !== 2 || s.ganchos[0] !== 'O farol <apagado>' || !s.ganchos[1].startsWith('A dívida')) say('os ganchos (com o HTML escapado)');
  if (!s.notas) say('as notas rápidas');
  if (!s.rolador || s.referencia < 3) say('o rolador e a Referência relâmpago');
  if (s.atalhos[0] !== `${base}mesa/grupo?id=${MASTER_TABLE}` || s.atalhos[1] !== `${base}mesa/diario?id=${MASTER_TABLE}`) say('os atalhos');
  if (s.fundoPj !== '3px') say('o CSS do grupo');
  if (s.coluna !== 2 || s.deLado) say('a 1280 px, as duas colunas sem rolagem de lado');
  // a 375 px: uma coluna, sem rolagem de lado
  await page.send('Emulation.setDeviceMetricsOverride', { width: 375, height: 812, deviceScaleFactor: 1, mobile: true });
  await new Promise((ok) => setTimeout(ok, 300));
  const phone = await ev(page, S);
  if (phone.coluna !== 1 || phone.deLado) problem(`Escudo a 375 px: ${JSON.stringify({ coluna: phone.coluna, deLado: phone.deLado, largura: await ev(page, 'document.documentElement.scrollWidth') })}`);
  // o painel a 375 px: abre, conta, "A ficha inteira" trava e marca as três caixas, sair dela devolve o que a pessoa
  // tinha marcado, e grava o revelar
  await press(page, '#rev-abrir');
  await page.waitFor("document.getElementById('rev-dlg').open && !document.getElementById('rev-liberado').textContent.includes('contando')", 8000)
    .catch(() => problem('o painel não abriu ou não contou'));
  const counted = await ev(page, "[...document.querySelectorAll('#rev-liberado .rev-conta')].map((a) => a.textContent.replace(/\\s+/g, ' ').trim())");
  if (!counted.some((t) => t.startsWith('1 /2') || t.startsWith('1/2') || /^1\s*\/\s*2/.test(t))) problem(`a contagem do Códice: ${JSON.stringify(counted)}`);
  const panelWide = await ev(page, "document.getElementById('rev-dlg').getBoundingClientRect().width <= innerWidth && document.documentElement.scrollWidth <= innerWidth + 1");
  if (!panelWide) problem('o painel a 375 px passou da tela');
  const boxes = "(['rv-status', 'rv-vida', 'rv-energia'].map((id) => { const e = document.getElementById(id); return [e.checked, e.disabled]; }).concat([[!document.getElementById('rv-aviso').hidden]]))";
  const pick = (v) => ev(page, `document.querySelector('input[name=rv-ficha][value=${v}]').click()`);
  await pick('fisico');
  await ev(page, "(() => { const e = document.getElementById('rv-vida'); if (e.checked) e.click(); })()");
  await pick('tudo');
  const all = await ev(page, boxes);
  await pick('fisico');
  const back = await ev(page, boxes);
  if (JSON.stringify(all) !== JSON.stringify([[true, true], [true, true], [true, true], [true]])) problem(`"A ficha inteira" não travou as caixas: ${JSON.stringify(all)}`);
  if (back[1][0] || back[1][1] || back[3][0]) problem(`sair de "A ficha inteira" não devolveu a Vida apagada: ${JSON.stringify(back)}`);
  const before = calls.filter((c) => c.method === 'PATCH' && c.path === '/rest/v1/mesas').length;
  await press(page, '#rv-salvar');
  const saved = await waitUntil(() => calls.filter((c) => c.method === 'PATCH' && c.path === '/rest/v1/mesas').length > before);
  const body = saved ? JSON.parse(calls.filter((c) => c.method === 'PATCH' && c.path === '/rest/v1/mesas').at(-1).body) : null;
  if (!body?.revelar || Object.keys(body.revelar).join() !== 'vidaInimigo,statsInimigo,condInimigo,fichaColegas,statusColegas,vidaColegas,energiaColegas' || body.revelar.vidaColegas !== false || body.revelar.fichaColegas !== 'fisico') problem(`o revelar gravado: ${JSON.stringify(body)}`);
  await page.waitFor("!document.getElementById('rev-dlg').open", 5000).catch(() => problem('o painel não fechou depois de gravar'));
  await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
}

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
  // reaberto antes de o "close" do "Cancelar" chegar (o evento vem numa tarefa depois): o fechamento velho não pode
  // responder pela abertura nova (tarefa 110; antes, ele a dava por cancelada e largava os ouvintes, e o "Salvar"
  // caía num fecho largado: "closure invoked recursively or after being dropped")
  await press(page, '#aq-link');
  await ev(page, "document.getElementById('lk-cancelar').click(); document.getElementById('aq-link').click()");
  await wait(200);
  // o mesmo, sem depender de quando o navegador entrega o evento: um `close` atrasado com o diálogo aberto
  await ev(page, "document.getElementById('link-dlg').dispatchEvent(new Event('close'))");
  await wait(100);
  if (!(await linkOpen())) problem('reaberto logo depois do "Cancelar", o diálogo do link não ficou aberto');
  await fill('  Trilha  ', '  https://exemplo.invalid/trilha  ', true);
  await press(page, '#lk-salvar');
  await page.waitFor("[...document.querySelectorAll('#aq-lista .aq-nome')].some((a) => a.textContent === 'Trilha')", 8000)
    .catch(() => problem('o link novo não apareceu na lista'));
  const linkPost = JSON.parse(writes('POST', '/rest/v1/arquivos')[0]?.body ?? 'null');
  if (linkPost?.nome !== 'Trilha' || linkPost?.url !== 'https://exemplo.invalid/trilha' || linkPost?.visivel_jogadores !== true || linkPost?.dono_id === undefined) problem(`o link gravou: ${JSON.stringify(linkPost)}`);

  // o envio: o arquivo escolhido vai ao Storage e é registrado
  const chooseFile = () => ev(page, `(() => {
    const i = document.getElementById('aq-file');
    const dt = new DataTransfer();
    dt.items.add(new File(['%PDF-1'], 'Nova carta.pdf', { type: 'application/pdf' }));
    i.files = dt.files;
    i.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  // A primeira leitura falha; escolher o mesmo arquivo outra vez deve funcionar.
  await ev(page, `(() => {
    const original = Blob.prototype.arrayBuffer;
    Blob.prototype.arrayBuffer = function () {
      Blob.prototype.arrayBuffer = original;
      return Promise.reject(new DOMException('o disco sumiu', 'NotReadableError'));
    };
  })()`);
  await chooseFile();
  if (await dialogOpen(page)) {
    const message = await ev(page, "document.querySelector('dialog.ui-dlg[open] .ui-dlg-msg')?.textContent");
    if (message !== 'Erro ao enviar: o disco sumiu') problem(`aviso de leitura incorreto: ${message}`);
    await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  } else {
    problem('faltou o aviso de leitura do arquivo');
  }
  // o campo fica vazio depois do aviso, para o mesmo arquivo poder ser escolhido de novo
  if (await ev(page, "document.getElementById('aq-file').files.length") !== 0) problem('o campo do arquivo não ficou vazio depois da leitura que falhou');
  if (calls.some((c) => c.method === 'POST' && c.path.startsWith('/storage/v1/object/mesa/')) ||
      writes('POST', '/rest/v1/arquivos').length !== 1) problem('a leitura que falhou enviou ou registrou o arquivo');
  await chooseFile();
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

/** A entrada com sessão das Criaturas: o mestre na mesa dele, depois o jogador na outra. */
async function checkCreatures({ wasmAsked, fakeAuth, base, open, ev, ready, dialogOpen, press, problem, calls }) {
  freshCreatures(fakeAuth);
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const STATE = `(() => {
    const e = (id) => document.getElementById(id);
    const shown = (id) => { const x = e(id); return !!x && !x.hidden && getComputedStyle(x).display !== 'none'; };
    return {
      dica: shown('cri-dica'), busca: shown('busca-wrap'), vis: shown('filtro-vis') ? e('filtro-vis').textContent : null,
      filtros: shown('cri-filtros'), conta: e('cri-conta').textContent,
      cartoes: [...document.querySelectorAll('#cri-grade .cri-card')].map((c) => ({
        id: c.dataset.cr ?? c.querySelector('.cri-rm')?.dataset.cr ?? null,
        nome: c.querySelector('.cri-nome')?.textContent ?? c.textContent.trim().split('\\n')[0],
        privada: c.classList.contains('privada'), notas: c.querySelector('.cri-notas')?.value ?? null,
        badges: [...c.querySelectorAll('.cri-b')].map((b) => b.textContent),
        img: c.querySelector('.cri-arte img')?.getAttribute('src') ?? null,
        img_ok: c.querySelector('.cri-arte img') ? c.querySelector('.cri-arte img').complete && c.querySelector('.cri-arte img').naturalWidth > 0 : null,
        vis: c.querySelector('.cri-vis')?.textContent ?? null, edit: !!c.querySelector('.cri-edit'), rm: !!c.querySelector('.cri-rm'),
        forma: !!c.querySelector('select[data-forma-peca]'),
      })),
      vazio: document.querySelector('#cri-grade .vazio')?.textContent ?? null,
    };
  })()`;
  const gridReady = (page) => page.waitFor("!document.querySelector('#cri-grade p.vazio') || document.querySelector('#cri-grade p.vazio').textContent !== 'Carregando…'", 15000)
    .catch(() => problem('a grade das criaturas não chegou'));
  const writes = (method) => calls.filter((c) => c.method === method && c.path === '/rest/v1/mesa_criaturas');
  const setValue = (page, sel, v, evName = 'input') => ev(page, `(() => { const x = document.querySelector(${JSON.stringify(sel)}); x.value = ${JSON.stringify(v)}; x.dispatchEvent(new Event(${JSON.stringify(evName)}, { bubbles: true })); })()`);
  const cards = async (page) => (await ev(page, STATE)).cartoes;

  // o mestre
  const { page, hydrateMs } = await open(`mesa/criaturas?id=${MASTER_TABLE}`);
  await ready(page);
  await gridReady(page);
  await page.waitFor("document.querySelectorAll('#cri-grade .cri-card').length >= 4", 8000).catch(() => {});
  // a arte do aboleth carregada (o caminho com a base aponta para a imagem que o site publica)
  await page.waitFor("(() => { const i = document.querySelector('.cri-card[data-cr=\"p2-cr-1\"] .cri-arte img'); return !!i && i.complete && i.naturalWidth > 0; })()", 10000).catch(() => {});
  let got = await ev(page, STATE);
  const say = (m) => problem(`Criaturas do mestre, ${m}: ${JSON.stringify(got)}`);
  // o pacote próprio das Criaturas (ADR 0010), e não o da conta
  const wasm = await ev(page, "performance.getEntriesByType('resource').map((r) => r.name.split('?')[0]).filter((n) => n.endsWith('.wasm') && n.includes('/pkg/')).map((n) => n.split('/').pop())");
  if (!wasm.includes('centelha_criaturas_bg.wasm') || wasm.includes('centelha_conta_bg.wasm')) problem(`Criaturas: o WebAssembly baixado foi ${JSON.stringify(wasm)}`);
  if (!got.dica || !got.busca || got.vis !== 'Todas as criaturas' || !got.filtros) say('a dica, a busca e os filtros');
  if (got.conta !== '4 de 4 · 1 liberada(s)') say('a contagem');
  const by = (id) => got.cartoes.find((c) => c.id === id);
  const [ab, chefe, cao, sumiu] = ['p2-cr-1', 'p2-cr-2', 'p2-cr-3', 'p2-cr-4'].map(by);
  if (!ab || ab.notas !== '<n>' || ab.privada || ab.vis !== '👁 liberada' || ab.img !== `${base}bestiario-galeria/aboleth_01.webp` || !ab.img_ok) say('o aboleth (a imagem, as notas, liberado)');
  if (!chefe || chefe.nome !== 'Chefe <x> (Arconte Trombeta)' || !chefe.privada || !chefe.badges.includes('Def 20 (18)')) say('o apelido escapado e a Defesa com e sem o equipamento');
  if (!cao?.forma) say('o seletor de forma');
  if (!sumiu?.rm || sumiu.edit) say('a criatura fora do bestiário');
  // as quatro na ordem do nome (o apelido conta)
  if (JSON.stringify(got.cartoes.map((c) => c.id)) !== JSON.stringify(['p2-cr-1', 'p2-cr-3', 'p2-cr-2', 'p2-cr-4'])) say('a ordem por nome');

  // o filtro de texto, a ordem por Ameaça e o botão de três estados
  await setValue(page, '#filtro-txt', 'CHEFE');
  if (JSON.stringify((await cards(page)).map((c) => c.id)) !== '["p2-cr-2"]') problem('o filtro de texto');
  await setValue(page, '#filtro-txt', '');
  await setValue(page, '#filtro-ordem', 'ameaca');
  if ((await cards(page))[0]?.id !== 'p2-cr-2') problem('a ordem por Ameaça');
  await setValue(page, '#filtro-ordem', 'nome');
  await press(page, '#filtro-vis');
  await wait(100);
  got = await ev(page, STATE);
  if (got.vis !== '👁 Só as liberadas' || got.cartoes.length !== 1) say('o filtro de liberação');
  await press(page, '#filtro-vis');
  await press(page, '#filtro-vis');
  await wait(100);
  if ((await cards(page)).length !== 4) problem('o filtro de liberação não voltou a todas');

  // a busca sem acento e o adicionar
  await setValue(page, '#cri-busca', 'aasimar');
  await page.waitFor("!document.getElementById('cri-result').hidden", 5000).catch(() => problem('a busca não mostrou os achados'));
  await press(page, '#cri-result li[data-mon="aasimar"]');
  await page.waitFor("document.querySelectorAll('#cri-grade .cri-card').length === 5", 8000).catch(() => problem('a criatura adicionada não apareceu'));
  const add = writes('POST')[0];
  if (!add || JSON.stringify(JSON.parse(add.body)) !== JSON.stringify({ mesa_id: MASTER_TABLE, monstro_id: 'aasimar' })) problem(`o adicionar mandou: ${JSON.stringify(add)}`);
  if (await ev(page, "document.getElementById('cri-busca').value") !== '') problem('a busca não se limpou');

  // as anotações esperam e gravam uma vez
  await ev(page, `(() => { const t = document.querySelector('.cri-notas[data-cr="p2-cr-1"]'); for (const v of ['a', 'ab', 'abc']) { t.value = v; t.dispatchEvent(new Event('input', { bubbles: true })); } })()`);
  await wait(300);
  if (writes('PATCH').length) problem('as anotações gravaram antes da espera');
  await wait(900);
  const notes = writes('PATCH');
  if (notes.length !== 1 || notes[0].body !== '{"notas":"abc"}' || notes[0].query !== '?id=eq.p2-cr-1') problem(`as anotações gravaram: ${JSON.stringify(notes)}`);

  // liberar
  await press(page, '.cri-vis[data-cr="p2-cr-2"]');
  await page.waitFor("document.querySelector('.cri-vis[data-cr=\\\"p2-cr-2\\\"]')?.textContent === '👁 liberada'", 8000).catch(() => problem('liberar não trocou o botão'));
  if (writes('PATCH')[1]?.body !== '{"visivel_jogadores":true}') problem(`liberar mandou: ${JSON.stringify(writes('PATCH')[1])}`);

  // a variante: abre com o que a linha tem e grava
  await press(page, '.cri-edit[data-cr="p2-cr-2"]');
  await page.waitFor("document.getElementById('cri-dlg').open", 5000).catch(() => problem('a variante não abriu'));
  const shownDlg = await ev(page, "({ t: document.getElementById('cri-dlg-t').textContent, a: document.getElementById('cv-apelido').value, ph: document.getElementById('cv-pv').placeholder, atq: document.getElementById('cv-atq').placeholder })");
  if (shownDlg.t !== 'Variante de Arconte Trombeta' || shownDlg.a !== 'Chefe <x>' || shownDlg.ph !== '49' || !shownDlg.atq) problem(`a variante abriu com: ${JSON.stringify(shownDlg)}`);
  // um `close` atrasado (de uma abertura anterior) com a janela aberta não a dá por cancelada (tarefa 110)
  await ev(page, "document.getElementById('cri-dlg').dispatchEvent(new Event('close'))");
  await wait(100);
  // "Voltar ao original" desistido: a janela fica aberta
  await press(page, '#cv-limpar');
  if (!(await dialogOpen(page))) problem('"Voltar ao original" não perguntou');
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
  await wait(200);
  if (!(await ev(page, "document.getElementById('cri-dlg').open"))) problem('desistir de voltar ao original fechou a variante');
  // o "Salvar" que chega antes de a janela voltar a esperar (o mesmo evento do "Cancelar" do aviso): não se perde
  // (tarefa 110)
  await press(page, '#cv-limpar');
  if (!(await dialogOpen(page))) problem('"Voltar ao original" não perguntou de novo');
  await ev(page, "document.getElementById('cv-pv').value = '99'");
  await ev(page, "document.querySelector('dialog.ui-dlg[open] .ui-dlg-cancelar').click(); document.getElementById('cv-salvar').click()");
  await page.waitFor("!document.getElementById('cri-dlg').open", 5000).catch(() => problem('salvar não fechou a variante'));
  await page.waitFor("[...document.querySelectorAll('.cri-card[data-cr=\\\"p2-cr-2\\\"] .cri-b')].some((b) => b.textContent === 'PV 99')", 8000).catch(() => problem('a Vida da variante não apareceu'));
  const saved = JSON.parse(writes('PATCH')[2]?.body ?? 'null');
  if (saved?.apelido !== 'Chefe <x>' || saved?.dados?.pv !== 99) problem(`a variante gravou: ${JSON.stringify(saved)}`);

  // a forma guardada no aparelho
  await setValue(page, 'select[data-forma-peca="p2-cr-3"]', 'canina', 'change');
  await wait(200);
  const forms = await ev(page, "localStorage.getItem('centelha:mesa:forma-criatura')");
  if (forms !== '{"p2-cr-3":"canina"}') problem(`a forma guardada: ${forms}`);

  // o card da criatura (F7b): a arte e o botão abrem por cima da página, primeiro com a criatura magra e depois
  // com a inteira (dados/criatura/<id>.json); o ✕, o fundo e o Esc fecham; nada abre o bestiário
  await ev(page, "window.__abertas = []; window.open = (...a) => { window.__abertas.push(a); return null; }");
  const CARD = `(() => { const m = document.getElementById('card-modal'); const b = document.getElementById('card-modal-body');
    const box = m.querySelector('.card-modal-box').getBoundingClientRect();
    return { aberto: !m.hidden && getComputedStyle(m).display === 'flex', fixo: getComputedStyle(m).position === 'fixed',
      rola: document.body.style.overflow, nome: b.querySelector('.besta-nome')?.textContent ?? null,
      descricao: !!b.querySelector('.besta-con'), atributos: b.querySelectorAll('.ib-atrib, .atrib-linha, dl.besta-stats dt').length,
      texto: b.textContent, vestida: b.querySelector('[data-vestida]')?.textContent ?? null,
      arte: getComputedStyle(b.querySelector('.arte') ?? b).aspectRatio, largura: Math.round(box.width),
      rotulo: m.getAttribute('aria-label'), foco: document.activeElement?.className ?? null }; })()`;
  // o Tab preso no card (diferença de propósito, acessibilidade): do último volta ao primeiro, e o Shift+Tab ao contrário
  const tab = (shift) => ev(page, `document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', shiftKey: ${shift}, bubbles: true, cancelable: true }))`);
  const focusIn = "(() => { const a = document.activeElement; return { dentro: document.getElementById('card-modal').contains(a), x: a?.classList.contains('card-modal-x') ?? false }; })()";
  const closed = async (how) => {
    await page.waitFor("document.getElementById('card-modal').hidden", 3000).catch(() => problem(`o ${how} não fechou o card`));
    if ((await ev(page, 'document.body.style.overflow')) !== '') problem(`o ${how} deixou a página sem rolar`);
  };
  await press(page, '.cri-card[data-cr="p2-cr-1"] .cri-arte');
  await page.waitFor("!document.getElementById('card-modal').hidden", 5000).catch(() => problem('a arte não abriu o card'));
  await page.waitFor("document.getElementById('card-modal-body').textContent.includes('Força')", 8000).catch(() => problem('o card não trouxe a criatura inteira'));
  let card = await ev(page, CARD);
  // a criatura inteira traz a imagem antiga; o card fica com a da galeria
  const art = await ev(page, "document.querySelector('#card-modal .arte img')?.getAttribute('src')");
  if (art !== `${base}bestiario-galeria/aboleth_01.webp`) problem(`o card do aboleth com a imagem ${art}`);
  if (!card.aberto || !card.fixo || card.rola !== 'hidden' || card.nome?.startsWith('Aboleth') !== true || !card.descricao || card.arte !== '3 / 2' || card.largura > 520) problem(`o card do aboleth: ${JSON.stringify({ ...card, texto: card.texto.slice(0, 200) })}`);
  if (card.rotulo !== 'Card da criatura' || card.foco !== 'card-modal-x') problem(`o card abriu sem o rótulo ou sem o foco no ✕: ${card.rotulo}, ${card.foco}`);
  await press(page, '#card-modal .card-modal-x');
  await closed('✕');
  if (!(await ev(page, "document.activeElement === document.querySelector('.cri-card[data-cr=\"p2-cr-1\"] .cri-arte')"))) problem('fechar pelo ✕ não devolveu o foco à arte');
  // o botão "Card ›" do arconte: o equipamento troca no card e o aparelho guarda (sem escolha vale a maior Defesa, sem ele)
  await press(page, '.ver-card[data-mon="arconte-trombeta"]');
  await page.waitFor("document.getElementById('card-modal-body').textContent.includes('Força')", 8000).catch(() => problem('o botão não abriu o card inteiro'));
  card = await ev(page, CARD);
  if (card.vestida !== 'A mesa usa: sem o equipamento · trocar') problem(`o equipamento do arconte: ${card.vestida}`);
  // o arconte tem mais de um alvo (o ✕ e o trocar): o Shift+Tab no ✕ vai ao último, e o Tab no último volta ao ✕
  await tab(true);
  let f = await ev(page, focusIn);
  if (!f.dentro || f.x) problem(`o Shift+Tab no ✕ saiu do card ou não andou: ${JSON.stringify(f)}`);
  await tab(false);
  f = await ev(page, focusIn);
  if (!f.x) problem(`o Tab no último não voltou ao ✕: ${JSON.stringify(f)}`);
  await press(page, '#card-modal [data-vestida]');
  await wait(150);
  card = await ev(page, CARD);
  const worn = await ev(page, "localStorage.getItem('centelha:mesa:vestida')");
  if (card.vestida !== 'A mesa usa: com o equipamento · trocar' || worn !== '{"arconte-trombeta":"com"}') problem(`trocar o equipamento: ${card.vestida} ${worn}`);
  await press(page, '#card-modal [data-vestida]');
  await wait(150);
  if ((await ev(page, "localStorage.getItem('centelha:mesa:vestida')")) !== '{}') problem('o equipamento não voltou ao padrão');
  await press(page, '#card-modal .card-modal-back');
  await closed('fundo');
  await press(page, '.ver-card[data-mon="arconte-trombeta"]');
  await page.waitFor("!document.getElementById('card-modal').hidden", 5000).catch(() => {});
  await ev(page, "document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
  await closed('Esc');
  if (!(await ev(page, "document.activeElement?.matches('.ver-card[data-mon=\"arconte-trombeta\"]') ?? false"))) problem('fechar pelo Esc não devolveu o foco ao botão');
  const opened = await ev(page, 'window.__abertas');
  const links = await ev(page, "document.querySelectorAll('#cri-grade a[href*=\"bestiario\"], #card-modal a[href*=\"bestiario\"]').length");
  if (opened.length || links) problem(`o card abriu outra página: ${JSON.stringify(opened)}, ${links} link(s) para o bestiário`);
  const fetched = await ev(page, "performance.getEntriesByType('resource').map((r) => r.name.split('?')[0]).filter((n) => n.includes('/dados/')).map((n) => n.split('/dados/')[1])");
  for (const f of ['mesa-card.json', 'criatura/aboleth.json', 'criatura/arconte-trombeta.json']) {
    if (fetched.filter((x) => x === f).length !== 1) problem(`o card buscou ${f} ${fetched.filter((x) => x === f).length} vez(es): ${JSON.stringify(fetched)}`);
  }

  // remover: cancelado não apaga; confirmado apaga
  await press(page, '.cri-rm[data-cr="p2-cr-4"]');
  if (!(await dialogOpen(page))) problem('remover não perguntou');
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
  await wait(300);
  if (writes('DELETE').length) problem('o diálogo cancelado apagou');
  await press(page, '.cri-rm[data-cr="p2-cr-4"]');
  await dialogOpen(page);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await page.waitFor("!document.querySelector('.cri-rm[data-cr=\\\"p2-cr-4\\\"]')", 8000).catch(() => problem('a criatura removida ficou'));
  if (writes('DELETE').length !== 1 || writes('DELETE')[0].query !== '?id=eq.p2-cr-4') problem(`remover apagou: ${JSON.stringify(writes('DELETE'))}`);

  // o jogador
  const other = await open(`mesa/criaturas?id=${PLAYER_TABLE}`);
  await ready(other.page);
  await gridReady(other.page);
  got = await ev(other.page, STATE);
  const sayP = (m) => problem(`Criaturas do jogador, ${m}: ${JSON.stringify(got)}`);
  if (got.dica || got.busca || got.vis !== null) sayP('sem dica, sem busca, sem o filtro de liberação');
  if (got.cartoes.length !== 1 || got.cartoes[0].notas !== null || got.cartoes[0].vis !== null || got.cartoes[0].rm || got.cartoes[0].edit || got.conta !== '1 de 1') sayP('só a liberada, sem notas nem controles');
  if (!calls.some((c) => c.path === '/rest/v1/criatura_visao')) sayP('o jogador não leu a view');

  // o "Sair" do menu dentro de mesa/criaturas/ (o último passo: encerra a sessão): é JavaScript (tarefa 090),
  // avisa o servidor uma vez, apaga a sessão e não baixa o pacote da conta (ADR 0010)
  await ev(other.page, "document.querySelector('[data-conta=\"barra\"]').click()");
  await other.page.waitFor(`location.pathname === ${JSON.stringify(base)}`, 15000).catch(() => problem('Criaturas: o Sair do menu não voltou ao início'));
  await wait(300);
  const logouts = calls.filter((c) => c.path === '/auth/v1/logout').length;
  if (logouts !== 1) problem(`Criaturas: o Sair do menu avisou o servidor ${logouts} vez(es), e devia ser 1`);
  if (wasmAsked.includes('centelha_conta_bg.wasm')) problem(`Criaturas: o Sair do menu baixou o pacote da conta: ${JSON.stringify(wasmAsked)}`);
  return `ilhas em ${hydrateMs} ms`;
}
