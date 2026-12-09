// table-open.mjs · abrir a mesa (src/lib/mesa-core.ts: abrirMesa, ligarCabecalho e nomesDe; src/lib/mesa-abas.ts)
// na referência de paridade: o que a abertura de qualquer página da mesa pede ao Supabase, o que escreve no
// cabeçalho e na barra de abas, e o que cada botão do cabeçalho faz (tarefa G-F5, fatia F5 da fase 3).
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador lê o `mesa-core.ts` e o
// `mesa-abas.ts` inteiros, tira os `import` e os `export`, passa pelo esbuild da fonte e EXECUTA de verdade o
// `abrirMesa(aba)` (que chama o `ligarCabecalho`), os ouvintes que ele liga (novo código, editar, sair) e o
// `nomesDe`, num documento de mentira, contra o `@supabase/postgrest-js` real com o `fetch` trocado por um que
// responde o que o cenário manda e anota o pedido. Os diálogos (`uiConfirmar`, `uiFormulario`) respondem o que
// o cenário manda e anotam o que receberam. Saem, por cenário:
//
//   requests   o que a página pediu, por rota (a mesa, o papel, o novo código, a edição, o sair, os nomes):
//              método, endereço, cabeçalhos e corpo;
//   open       o que a abertura escreveu: o erro, o aviso de configuração, para onde foi, o cabeçalho (nome,
//              descrição, papel e a classe dele, as classes do corpo), cada aba (endereço e se aparece), o
//              "voltar", a trilha, o título, o convite e os botões que aparecem;
//   actions    o que cada botão fez: o que o diálogo recebeu, o código e o cabeçalho depois, o erro mostrado e
//              para onde a página foi;
//   names      o que cada chamada do nomesDe devolveu.
//
// Fora: o copiar (é só a área de transferência) e o arrasto (`pegarNaoESelecionar`, que não pede nada).

import fs from 'node:fs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const CORE = 'src/lib/mesa-core.ts';
const TABS = 'src/lib/mesa-abas.ts';
const CRUMBS = 'src/lib/crumbs.ts';
const SITE = 'src/lib/site.ts';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const UID = '00000000-0000-4000-8000-000000000001';
const OTHER = '00000000-0000-4000-8000-0000000000ff';
const M1 = '00000000-0000-4000-8000-0000000000a1';
const P = (n) => `00000000-0000-4000-8000-0000000000c${n}`;

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

const INJECTED = [
  'getSupabase', 'exigirLogin', 'supabaseConfigurado', 'regras', 'definirCrumbs', 'uiConfirmar', 'uiErro',
  'uiFormulario', 'CONDICOES', 'ABAS_L', 'ABA_JOGADOR', 'document', 'location', 'navigator', 'self',
];

/** O `mesa-core.ts` pronto para rodar dentro de uma função: sem `import` nem `export`. */
async function coreScript(srcDir, transform) {
  let code = fs.readFileSync(`${srcDir}/${CORE}`, 'utf8');
  const squeezed = code.replace(/\s+/g, ' ');
  // as chamadas continuam como o gerador as conhece
  const guards = [
    "sb.from('mesas').select('*').eq('id', id).maybeSingle()",
    "falhar('Erro: ' + error.message)",
    "falhar('Mesa não encontrada ou você não tem acesso a ela.')",
    "falhar('Mesa não informada. Volte para Mesas / Fichas e escolha uma.')",
    "let ehMestre = mesa.mestre_id === user.id;",
    "sb.from('mesa_membros').select('papel').eq('mesa_id', id).eq('user_id', user.id).maybeSingle()",
    "ehMestre = eu?.papel === 'mestre';",
    "if (atual?.soMestre && !ehMestre) { location.replace(u(ABA_JOGADOR) + '?id=' + id); return null; }",
    "if (desc) desc.textContent = mesa.descricao || '';",
    "papel.textContent = ehMestre ? 'Mestre' : 'Jogador';",
    "a.href = u(a.dataset.slug!) + '?id=' + id;",
    "document.title = `${atual && aba !== 'escudo' ? atual.nome + ' · ' : ''}${mesa.nome} · Centelha`;",
    "uiConfirmar('Gerar um novo código? O código atual deixa de funcionar.', { titulo: 'Novo código de convite', ok: 'Gerar novo' })",
    "sb.rpc('regenerar_codigo', { p_mesa: id })",
    "const nome = v.nome.trim() || mesa.nome;",
    "sb.from('mesas').update({ nome, descricao: v.descricao }).eq('id', id)",
    "uiConfirmar('Sair desta mesa? Seus personagens deixam de ficar ligados a ela.', { titulo: 'Sair da mesa', ok: 'Sair', perigo: true })",
    "await sb.from('mesa_membros').delete().eq('mesa_id', id).eq('user_id', user.id); location.href = u('mesas');",
    "sb.from('profiles').select('id, nome').in('id', uniq)",
    "for (const i of uniq) CACHE_NOMES[i] ??= '';",
  ];
  for (const g of guards) if (!squeezed.includes(g)) throw new Error(`${CORE}: a chamada mudou, não achei: ${g}`);
  code = code
    .replace(/^\s*import [\s\S]*?;\s*$/gm, '')
    .replace(/^export \{[^}]*\} from [^;]*;\s*$/gm, '')
    .replace(/^export (?=(const|let|function|async function|interface|type) )/gm, '')
    .replace(/import\.meta\.env\.BASE_URL/g, "'/centelha/'");
  if (/^\s*(import|export) /m.test(code)) throw new Error(`${CORE}: sobrou um import ou export`);
  code = (await transform(code, { loader: 'ts', target: 'es2022' })).code;
  return code + '\nreturn { abrirMesa, nomesDe };';
}

/** As abas do `mesa-abas.ts`, de verdade. */
async function loadTabs(srcDir, transform) {
  let code = fs.readFileSync(`${srcDir}/${TABS}`, 'utf8').replace(/^export /gm, '');
  code = (await transform(code, { loader: 'ts', target: 'es2022' })).code;
  return new Function(code + '\nreturn { ABAS, ABA_JOGADOR };')();
}

/** A trilha de verdade: o `definirCrumbs` do `crumbs.ts` (com o `url` do `site.ts`), que escreve o HTML. */
async function loadCrumbs(srcDir, transform) {
  const strip = (file) => fs.readFileSync(`${srcDir}/${file}`, 'utf8')
    .replace(/^\s*import .*$/gm, '').replace(/^export /gm, '').replace(/import\.meta\.env\.BASE_URL/g, "'/centelha/'");
  const site = (await transform(strip(SITE), { loader: 'ts', target: 'es2022' })).code;
  const crumbs = (await transform(strip(CRUMBS), { loader: 'ts', target: 'es2022' })).code;
  const url = new Function(`${site}\nreturn url;`)();
  return (document) => new Function('url', 'document', `${crumbs}\nreturn definirCrumbs;`)(url, document);
}

const entities = (s) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');

/** Os degraus que o `definirCrumbs` escreveu, sem o "Início": rótulo e endereço (o último não tem). */
function trailOf(html) {
  const items = [...html.matchAll(/<a href="([^"]*)">([\s\S]*?)<\/a>|<span aria-current="page">([\s\S]*?)<\/span>/g)]
    .map((m) => (m[1] !== undefined ? { label: entities(m[2]), href: entities(m[1]) } : { label: entities(m[3]) }));
  return items.slice(1);
}

class El {
  constructor(id, extra = {}) {
    this.id = id;
    this.text = '';
    this.hidden = true;
    this.href = null;
    this.title = '';
    this.dataset = {};
    this.handlers = {};
    this.classes = [];
    this.classList = {
      add: (...c) => { for (const x of c) if (!this.classes.includes(x)) this.classes.push(x); },
      remove: (...c) => { this.classes = this.classes.filter((x) => !c.includes(x)); },
      contains: (c) => this.classes.includes(c),
    };
    Object.assign(this, extra);
  }

  // o `textContent` do DOM: o nulo vira vazio, o resto vira texto
  get textContent() { return this.text; }
  set textContent(v) { this.text = v == null ? '' : String(v); }
  addEventListener(type, fn) { (this.handlers[type] ??= []).push(fn); }
}

const ROUTES = [
  ['mesa', (m, u) => m === 'GET' && u.includes('/rest/v1/mesas?')],
  ['papel', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_membros?')],
  ['codigo', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/regenerar_codigo')],
  ['editar', (m, u) => m === 'PATCH' && u.includes('/rest/v1/mesas?')],
  ['sair', (m, u) => m === 'DELETE' && u.includes('/rest/v1/mesa_membros?')],
  ['nomes', (m, u) => m === 'GET' && u.includes('/rest/v1/profiles?')],
];

async function runScenario({ PostgrestClient, code, tabs, crumbsOf }, sc) {
  const requests = Object.fromEntries(ROUTES.map(([k]) => [k, []]));
  const queues = Object.fromEntries(Object.entries(sc.responses ?? {}).map(([k, v]) => [k, Array.isArray(v) ? [...v] : [v]]));
  const fetcher = async (url, init) => {
    const method = init.method ?? 'GET';
    const route = ROUTES.find(([, test]) => test(method, url))?.[0];
    if (!route) throw new Error(`pedido que o gerador não conhece: ${method} ${url}`);
    requests[route].push({
      method,
      url,
      headers: Object.entries(init.headers ?? {}).map(([k, v]) => [k.toLowerCase(), v]).filter(([k]) => k !== 'x-client-info').sort((a, b) => (a[0] < b[0] ? -1 : 1)),
      body: init.body ?? null,
    });
    const r = (queues[route] ?? []).length > 1 ? queues[route].shift() : (queues[route] ?? [])[0] ?? { status: 599, json: { message: 'resposta que o cenário não deu' } };
    if (r.network) throw new TypeError('Failed to fetch');
    const body = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : body, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const sb = { from: (t) => pg.from(t), rpc: (n, a) => pg.rpc(n, a) };

  const els = new Map();
  const el = (id) => { if (!els.has(id)) els.set(id, new El(id)); return els.get(id); };
  // a barra de abas como o MesaCab a escreve: as de mestre nascem escondidas, com `data-mestre`
  const tabEls = tabs.ABAS.map((a) => {
    const e = new El(`aba-${a.id}`, { hidden: !!a.soMestre });
    e.dataset.slug = a.slug;
    if (a.soMestre) e.dataset.mestre = '1';
    return e;
  });
  const body = new El('body', { hidden: false });
  const nav = { innerHTML: null };
  const definirCrumbs = crumbsOf({ querySelector: () => ({ querySelector: () => nav }) });
  const document = {
    title: '(antes)',
    body,
    getElementById: el,
    querySelectorAll: (sel) => (sel === '.mesa-abas a[data-slug]' ? tabEls : []),
    addEventListener() {},
  };
  const location = {
    search: sc.search,
    replaced: null,
    href: '(antes)',
    replace(u) { this.replaced = u; },
  };
  const crumbs = [];
  const dialogs = [];
  const errors = [];
  const answers = [...(sc.answers ?? [])];
  const uiConfirmar = async (texto, opts) => { dialogs.push({ tipo: 'confirmar', texto, opts }); return answers.shift(); };
  const uiFormulario = async (titulo, campos) => { dialogs.push({ tipo: 'formulario', titulo, campos }); return answers.shift(); };
  const uiErro = async (texto) => { errors.push(texto); };
  const factory = new AsyncFunction(...INJECTED, (await code) );
  const mod = await factory(
    () => sb, async () => (sc.login === false ? null : { id: UID }), sc.configured !== false, { ferimentos: [] },
    (items) => { crumbs.push(items); definirCrumbs(items); }, uiConfirmar, uiErro, uiFormulario, { lista: [] }, tabs.ABAS, tabs.ABA_JOGADOR,
    document, location, { clipboard: { writeText: async () => {} }, platform: '' }, {},
  );

  let threw = null;
  let ctx = null;
  try { ctx = await mod.abrirMesa(sc.tab); } catch (e) { threw = String(e?.message ?? e); }
  const shown = (id) => els.has(id) && !els.get(id).hidden;
  const open = {
    devolveu: ctx !== null,
    erro: shown('mesa-erro') ? el('mesa-erro').textContent : null,
    setup: shown('mesa-setup'),
    replace: location.replaced,
  };
  if (ctx) {
    Object.assign(open, {
      topo: shown('mesa-topo'),
      corpo: shown('mesa-corpo'),
      classesDoCorpo: body.classes,
      nome: el('mesa-nome').textContent,
      descricao: el('mesa-desc').textContent,
      papel: el('mesa-papel').textContent,
      classesDoPapel: el('mesa-papel').classes,
      abas: tabEls.map((a) => ({ slug: a.dataset.slug, href: a.href, aparece: !a.hidden })),
      voltar: el('mesa-voltar').href,
      trilha: trailOf(nav.innerHTML ?? ''),
      chamadasDaTrilha: crumbs.length,
      titulo: document.title,
      convite: shown('mesa-convite'),
      codigo: el('mesa-codigo').textContent,
      editar: shown('mesa-editar'),
      sair: shown('mesa-sair'),
    });
  }

  const actions = [];
  for (const act of sc.actions ?? []) {
    const button = { codigo: 'mesa-regen', editar: 'mesa-editar', sair: 'mesa-sair' }[act];
    const fns = els.has(button) ? els.get(button).handlers.click ?? [] : [];
    const before = { dialogs: dialogs.length, errors: errors.length };
    let actThrew = null;
    try { for (const fn of fns) await fn(); } catch (e) { actThrew = String(e?.message ?? e); }
    actions.push({
      acao: act,
      ligado: fns.length > 0,
      dialogos: dialogs.slice(before.dialogs),
      erros: errors.slice(before.errors),
      codigo: els.has('mesa-codigo') ? el('mesa-codigo').textContent : null,
      nome: els.has('mesa-nome') ? el('mesa-nome').textContent : null,
      descricao: els.has('mesa-desc') ? el('mesa-desc').textContent : null,
      href: location.href,
      lancou: actThrew,
    });
  }

  const names = [];
  for (const ids of sc.names ?? []) names.push({ ids, nomes: await mod.nomesDe(sb, ids) });

  return { requests, open, actions, names, threw };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };
const none = { status: 204 };

/** Uma linha de `mesas` como o banco a devolve (`select('*')`). */
const mesa = (extra = {}) => ({
  id: M1, nome: 'Mesa do Norte', descricao: 'Campanha nas montanhas', mestre_id: OTHER, codigo_convite: 'ABC123',
  criado_em: '2026-12-01T00:00:00Z', xp_inicial: 0, revelar: {}, combate: {}, gravar_lances: false, ...extra,
});

export async function buildTableOpenCases({ srcDir, postgrest, transform }) {
  const code = coreScript(srcDir, transform);
  const tabs = await loadTabs(srcDir, transform);
  const env = { PostgrestClient: postgrest.PostgrestClient, code, tabs, crumbsOf: await loadCrumbs(srcDir, transform) };
  const cases = [];
  const add = async (name, sc) => {
    const query = sc.query ?? { id: M1 };
    const search = '?' + new URLSearchParams(query).toString();
    const scenario = { tab: 'grupo', ...sc, query, search };
    cases.push({ name, scenario, out: await runScenario(env, scenario) });
  };
  const asMaster = (extra = {}) => ({ mesa: ok([mesa({ mestre_id: UID, ...extra })]) });
  const asPlayer = (extra = {}, papel = ok([{ papel: 'jogador' }])) => ({ mesa: ok([mesa(extra)]), papel });

  // ---- quem abre, em cada aba
  for (const t of tabs.ABAS) {
    await add(`aba/${t.id}/mestre-criador`, { tab: t.id, responses: asMaster() });
    await add(`aba/${t.id}/jogador`, { tab: t.id, responses: asPlayer() });
    await add(`aba/${t.id}/mestre-promovido`, { tab: t.id, responses: asPlayer({}, ok([{ papel: 'mestre' }])) });
  }
  await add('aba/desconhecida/mestre', { tab: 'nao-existe', responses: asMaster() });
  await add('aba/desconhecida/jogador', { tab: 'nao-existe', responses: asPlayer() });
  await add('aba/vazia/jogador', { tab: '', responses: asPlayer() });

  // ---- o papel
  await add('papel/sem-linha', { responses: asPlayer({}, ok([])) });
  await add('papel/nulo', { responses: asPlayer({}, ok([{ papel: null }])) });
  await add('papel/caixa', { responses: asPlayer({}, ok([{ papel: 'Mestre' }])) });
  await add('papel/espacos', { responses: asPlayer({}, ok([{ papel: ' mestre' }])) });
  await add('papel/leitura-500', { tab: 'escudo', responses: asPlayer({}, down) });
  await add('papel/leitura-rede', { responses: asPlayer({}, net) });
  await add('papel/leitura-rls', { responses: asPlayer({}, pgErr(403, '42501', 'permission denied for table mesa_membros')) });
  await add('papel/duas-linhas', { responses: asPlayer({}, ok([{ papel: 'mestre' }, { papel: 'jogador' }])) });
  await add('papel/mestre-id-nulo', { responses: asPlayer({ mestre_id: null }) });
  await add('papel/mestre-id-numero', { responses: asPlayer({ mestre_id: 5 }) });
  await add('papel/escudo-mestre-promovido', { tab: 'escudo', responses: asPlayer({}, ok([{ papel: 'mestre' }])) });

  // ---- o que a mesa traz
  for (const [n, extra] of [
    ['nome-vazio', { nome: '' }], ['nome-nulo', { nome: null }], ['nome-numero', { nome: 42 }], ['nome-html', { nome: '<b>"x" & y</b>' }],
    ['nome-lista', { nome: [1, null, 'a'] }], ['nome-objeto', { nome: { a: 1 } }], ['nome-falso', { nome: false }],
    ['descricao-vazia', { descricao: '' }], ['descricao-nula', { descricao: null }], ['descricao-zero', { descricao: 0 }],
    ['descricao-numero', { descricao: 7.5 }], ['descricao-falsa', { descricao: false }], ['descricao-verdadeira', { descricao: true }],
    ['descricao-lista-vazia', { descricao: [] }], ['descricao-html', { descricao: '<i>a</i> & "b"' }],
    ['codigo-nulo', { codigo_convite: null }], ['codigo-numero', { codigo_convite: 123456 }],
  ]) {
    await add(`mesa/${n}/mestre`, { tab: 'escudo', responses: asMaster(extra) });
    await add(`mesa/${n}/jogador`, { tab: 'criaturas', responses: asPlayer(extra) });
  }

  // ---- o que não abre
  await add('falha/nao-achada', { responses: { mesa: ok([]) } });
  await add('falha/duas-linhas', { responses: { mesa: ok([mesa(), mesa({ id: P(1) })]) } });
  await add('falha/500', { responses: { mesa: down } });
  await add('falha/rede', { responses: { mesa: net } });
  await add('falha/rls', { responses: { mesa: pgErr(403, '42501', 'permission denied for table mesas') } });
  await add('falha/jwt', { responses: { mesa: pgErr(401, 'PGRST301', 'JWT expired') } });
  await add('falha/id-invalido-no-banco', { query: { id: 'nao-e-uuid' }, responses: { mesa: pgErr(400, '22P02', 'invalid input syntax for type uuid: "nao-e-uuid"') } });
  await add('falha/mensagem-html', { responses: { mesa: pgErr(400, '22P02', '<b>&"x"</b>') } });
  await add('falha/sem-parametro', { query: {} });
  await add('falha/id-vazio', { query: { id: '' } });
  await add('falha/sem-login', { login: false, responses: asMaster() });
  await add('falha/sem-configuracao', { configured: false, responses: asMaster() });

  // ---- ids esquisitos no endereço
  for (const [n, id] of [['espaco', 'a b'], ['e-comercial', 'a&b=c'], ['unicode', 'ç é ✓'], ['porcento', '100%'], ['mais', 'a+b'], ['aspas', "a'b\"c"], ['barra', 'a/b?c#d'], ['parenteses', 'a(b),c']]) {
    await add(`id/${n}/mestre`, { query: { id }, tab: 'grupo', responses: asMaster() });
    await add(`id/${n}/jogador-no-escudo`, { query: { id }, tab: 'escudo', responses: asPlayer() });
  }

  // ---- novo código (mestre)
  await add('codigo/gerado', { tab: 'escudo', responses: { ...asMaster(), codigo: ok('F00D42') }, answers: [true], actions: ['codigo'] });
  await add('codigo/cancelado', { tab: 'escudo', responses: { ...asMaster(), codigo: ok('F00D42') }, answers: [false], actions: ['codigo'] });
  await add('codigo/dialogo-fechado', { tab: 'escudo', responses: { ...asMaster(), codigo: ok('F00D42') }, answers: [undefined], actions: ['codigo'] });
  await add('codigo/duas-vezes', { tab: 'grupo', responses: { ...asMaster(), codigo: [ok('AAAAAA'), ok('BBBBBB')] }, answers: [true, true], actions: ['codigo', 'codigo'] });
  await add('codigo/recusado', { tab: 'escudo', responses: { ...asMaster(), codigo: pgErr(400, 'P0001', 'nao permitido') }, answers: [true], actions: ['codigo'] });
  await add('codigo/rede', { tab: 'escudo', responses: { ...asMaster(), codigo: net }, answers: [true], actions: ['codigo'] });
  await add('codigo/500', { tab: 'escudo', responses: { ...asMaster(), codigo: down }, answers: [true], actions: ['codigo'] });
  await add('codigo/resposta-nula', { tab: 'escudo', responses: { ...asMaster(), codigo: ok(null) }, answers: [true], actions: ['codigo'] });
  await add('codigo/resposta-numero', { tab: 'escudo', responses: { ...asMaster(), codigo: ok(123) }, answers: [true], actions: ['codigo'] });
  await add('codigo/mestre-promovido', { tab: 'grupo', responses: { ...asPlayer({}, ok([{ papel: 'mestre' }])), codigo: ok('C0FFEE') }, answers: [true], actions: ['codigo'] });
  await add('codigo/jogador-nao-tem', { tab: 'grupo', responses: asPlayer(), answers: [true], actions: ['codigo'] });

  // ---- editar a mesa (mestre)
  const edit = (nome, descricao) => ({ nome, descricao });
  await add('editar/ok', { tab: 'escudo', responses: { ...asMaster(), editar: none }, answers: [edit('Mesa do Sul', 'Nova campanha')], actions: ['editar'] });
  await add('editar/bordas', { tab: 'escudo', responses: { ...asMaster(), editar: none }, answers: [edit('  Mesa  ', '  com bordas  ')], actions: ['editar'] });
  await add('editar/nome-vazio-fica-o-antigo', { tab: 'escudo', responses: { ...asMaster(), editar: none }, answers: [edit('   ', '')], actions: ['editar'] });
  await add('editar/nome-vazio-antigo-nulo', { tab: 'escudo', responses: { ...asMaster({ nome: null }), editar: none }, answers: [edit('', 'x')], actions: ['editar'] });
  await add('editar/nome-vazio-antigo-numero', { tab: 'escudo', responses: { ...asMaster({ nome: 42 }), editar: none }, answers: [edit('', 'x')], actions: ['editar'] });
  await add('editar/so-nel', { tab: 'escudo', responses: { ...asMaster(), editar: none }, answers: [edit('\u0085', 'x')], actions: ['editar'] });
  await add('editar/html', { tab: 'escudo', responses: { ...asMaster(), editar: none }, answers: [edit('<b>"m"</b> & co', '<i>d</i>')], actions: ['editar'] });
  await add('editar/descricao-nula-no-banco', { tab: 'escudo', responses: { ...asMaster({ descricao: null }), editar: none }, answers: [edit('Mesa', '')], actions: ['editar'] });
  await add('editar/cancelado', { tab: 'escudo', responses: { ...asMaster(), editar: none }, answers: [null], actions: ['editar'] });
  await add('editar/recusado', { tab: 'escudo', responses: { ...asMaster(), editar: pgErr(403, '42501', 'new row violates row-level security policy for table "mesas"') }, answers: [edit('Outra', 'd')], actions: ['editar'] });
  await add('editar/rede', { tab: 'escudo', responses: { ...asMaster(), editar: net }, answers: [edit('Outra', 'd')], actions: ['editar'] });
  await add('editar/500', { tab: 'escudo', responses: { ...asMaster(), editar: down }, answers: [edit('Outra', 'd')], actions: ['editar'] });
  await add('editar/duas-vezes', { tab: 'escudo', responses: { ...asMaster(), editar: none }, answers: [edit('Primeira', 'a'), edit('', 'b')], actions: ['editar', 'editar'] });
  await add('editar/jogador-nao-tem', { tab: 'grupo', responses: asPlayer(), answers: [edit('x', 'y')], actions: ['editar'] });

  // ---- sair da mesa (jogador)
  await add('sair/ok', { tab: 'grupo', responses: { ...asPlayer(), sair: none }, answers: [true], actions: ['sair'] });
  await add('sair/cancelado', { tab: 'grupo', responses: { ...asPlayer(), sair: none }, answers: [false], actions: ['sair'] });
  await add('sair/recusado-vai-assim-mesmo', { tab: 'grupo', responses: { ...asPlayer(), sair: pgErr(403, '42501', 'permission denied for table mesa_membros') }, answers: [true], actions: ['sair'] });
  await add('sair/rede-vai-assim-mesmo', { tab: 'grupo', responses: { ...asPlayer(), sair: net }, answers: [true], actions: ['sair'] });
  await add('sair/mestre-nao-tem', { tab: 'grupo', responses: asMaster(), answers: [true], actions: ['sair'] });

  // ---- os nomes (nomesDe), com o que fica guardado entre as chamadas
  const names = (...rows) => ok(rows.map(([n, nome]) => ({ id: P(n), nome })));
  await add('nomes/uma-leitura', { responses: { ...asMaster(), nomes: names([1, 'Ana'], [2, 'Bruno']) }, names: [[P(1), P(2)]] });
  await add('nomes/guardados-nao-se-pedem', { responses: { ...asMaster(), nomes: [names([1, 'Ana']), names([2, 'Bruno'])] }, names: [[P(1)], [P(1), P(2)], [P(2), P(1)]] });
  await add('nomes/repetidos-e-vazios', { responses: { ...asMaster(), nomes: names([1, 'Ana']) }, names: [[P(1), '', null, P(1), undefined]] });
  await add('nomes/nenhum', { responses: asMaster(), names: [[], ['', null]] });
  await add('nomes/quem-nao-voltou-fica-vazio', { responses: { ...asMaster(), nomes: names([1, 'Ana']) }, names: [[P(1), P(2)], [P(2)]] });
  await add('nomes/nome-nulo', { responses: { ...asMaster(), nomes: names([1, null]) }, names: [[P(1)]] });
  await add('nomes/nome-numero', { responses: { ...asMaster(), nomes: names([1, 7]) }, names: [[P(1)]] });
  await add('nomes/falha-guarda-vazio', { responses: { ...asMaster(), nomes: [down, names([1, 'Ana'])] }, names: [[P(1)], [P(1)]] });
  await add('nomes/rede', { responses: { ...asMaster(), nomes: net }, names: [[P(1), P(2)]] });
  await add('nomes/rls', { responses: { ...asMaster(), nomes: pgErr(403, '42501', 'permission denied for table profiles') }, names: [[P(1)]] });
  await add('nomes/linha-a-mais', { responses: { ...asMaster(), nomes: names([1, 'Ana'], [3, 'Caio']) }, names: [[P(1)], [P(3)]] });
  await add('nomes/ids-esquisitos', { responses: { ...asMaster(), nomes: ok([{ id: 'a,b', nome: 'Vírgula' }, { id: 'a"b', nome: 'Aspas' }]) }, names: [['a,b', 'a"b', 'a b', 'ç(x)']] });

  return { cases, tabs: tabs.ABAS, playerTab: tabs.ABA_JOGADOR, uid: UID, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE };
}
