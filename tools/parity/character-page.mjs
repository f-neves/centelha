// character-page.mjs · a página da ficha salva (src/pages/personagem.astro) na referência de paridade: o que ela
// pede ao Supabase ao abrir e o que escreve a cada resposta (tarefa 085, F4a: só a leitura).
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA a parte `<script>`
// do `personagem.astro`, tira os `import` e o `main();` do fim, e a EXECUTA de verdade (o `main()` inteiro, com
// o painel da ficha, o retrato e os arquivos trocados por registradores) num documento de mentira, contra o
// `@supabase/postgrest-js` e o `@supabase/storage-js` reais com o `fetch` trocado por um que responde o que o
// cenário manda e anota o pedido. Saem, por cenário:
//
//   requests   o que a página pediu, por rota (o personagem, a mesa, o XP, o insert do personagem novo): método,
//              endereço, cabeçalhos e corpo (as rotas dos arquivos e do retrato ficam de fora: são da B3);
//   facts      o que a página escreveu: o erro, o endereço para onde foi, o nome, a linha da mesa, o "voltar", a
//              trilha, a linha do XP, os quatro textos (e se são só de leitura), o que entregou ao painel da
//              ficha (o carregar, o readOnly, o orçamento), o recado do mestre e se mostrou a área do mestre.
//
// O que a página tem de DOM e de painel (a ficha em si, o retrato, os arquivos) não entra: é de quem desenha a tela.

import fs from 'node:fs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const FILE = 'src/pages/personagem.astro';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const UID = '00000000-0000-4000-8000-000000000001';
const OTHER = '00000000-0000-4000-8000-0000000000ff';
const M1 = '00000000-0000-4000-8000-0000000000a1';
const P = (n) => `00000000-0000-4000-8000-0000000000b${n}`;

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

/** O `<script>` da página, pronto para rodar: sem os `import`, sem o `main();` do fim. */
export async function pageScript(srcDir, transform, extraGuards = []) {
  const text = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8');
  const open = text.indexOf('<script>');
  const close = text.indexOf('</script>', open);
  if (open < 0 || close < 0) throw new Error(`${FILE}: não achei o <script>`);
  let code = text.slice(open + '<script>'.length, close);
  const squeezed = code.replace(/\s+/g, ' ');
  // as chamadas continuam como o gerador as conhece
  const guards = [
    ".from('personagens') .insert({ dono_id: user.id, mesa_id: mesa || null, nome: 'Novo personagem' }) .select('id').single();",
    "'Não deu para criar o personagem: ' + error.message",
    "location.replace(u('personagem') + '?id=' + data.id)",
    "mostraErro('Personagem não informado.')",
    ".from('personagens').select('*').eq('id', id).maybeSingle()",
    "mostraErro('Erro: ' + error.message)",
    "'Personagem não encontrado ou você não tem acesso a ele.'",
    ".from('mesas').select('*').eq('id', pers.mesa_id).maybeSingle()",
    ".from('personagem_xp').select('xp').eq('personagem_id', id).maybeSingle()",
    "'Sem mesa (personagem avulso)'",
    "`XP definido pelo mestre: ${budgetValor}`",
    "`XP inicial da mesa: ${xpInicial}`",
    "'Aguardando o mestre definir seu XP.'",
    "'‹ voltar à mesa'",
    "'‹ mesas / fichas'",
    "const canEdit = (ehDono && status === 'rascunho') || ehMestre;",
    "(pers.ficha && Object.keys(pers.ficha).length ? pers.ficha : null)",
  ];
  for (const g of [...guards, ...extraGuards]) if (!squeezed.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);
  code = code.replace(/^\s*import .*$/gm, '').replace(/import\.meta\.env\.BASE_URL/g, "'/centelha/'");
  if (!/\n\s*main\(\);\s*$/.test(code)) throw new Error(`${FILE}: o <script> não termina em main();`);
  code = code.replace(/\n\s*main\(\);\s*$/, '\n');
  // TypeScript para JavaScript, pelo esbuild da fonte (as anotações de tipo da página)
  code = (await transform(code, { loader: 'ts', target: 'es2022' })).code;
  return code;
}

export class El {
  constructor(id) {
    this.id = id;
    this.innerHTML = '';
    this.textContent = '';
    this.value = '';
    this.hidden = true;
    this.readOnly = false;
    this.dataset = {};
    this.handlers = {};
    this.children = [];
    this.classes = new Set();
    this.style = { setProperty() {}, removeProperty() {} };
    this.classList = {
      toggle: (c, on) => { if (on === undefined ? !this.classes.has(c) : on) this.classes.add(c); else this.classes.delete(c); },
      add: (c) => this.classes.add(c),
      remove: (c) => this.classes.delete(c),
      contains: (c) => this.classes.has(c),
    };
  }

  get parentElement() { return (this._parent ??= new El(`pai-de-${this.id}`)); }
  addEventListener(type, fn) { this.handlers[type] = fn; }
  appendChild(c) { this.children.push(c); return c; }
  closest() { return null; }
  setAttribute() {}
}

export const entities = (s) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
export const strip = (s) => entities(s.replace(/<[^>]+>/g, ''));

const ROUTES = [
  ['pers', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?')],
  ['mesa', (m, u) => m === 'GET' && u.includes('/rest/v1/mesas?')],
  ['xp', (m, u) => m === 'GET' && u.includes('/rest/v1/personagem_xp?')],
  ['insert', (m, u) => m === 'POST' && u.includes('/rest/v1/personagens')],
  ['arquivos', (m, u) => m === 'GET' && u.includes('/rest/v1/arquivos?')],
  ['sign', (m, u) => m === 'POST' && u.includes('/storage/v1/object/sign/personagens')],
];
const REPORTED = ['pers', 'mesa', 'xp', 'insert'];

async function runScenario({ PostgrestClient, StorageClient, code }, sc) {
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
    const r = (queues[route] ?? []).length > 1 ? queues[route].shift() : (queues[route] ?? [])[0] ?? (route === 'arquivos' ? { status: 200, json: [] } : { status: 599, json: { message: 'resposta que o cenário não deu' } });
    if (r.network) throw new TypeError('Failed to fetch');
    const body = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : body, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const st = new StorageClient(`${URL_BASE}/storage/v1`, headers, fetcher);
  const sb = { from: (t) => pg.from(t), rpc: (n, a) => pg.rpc(n, a), storage: { from: (b) => st.from(b) } };

  const els = new Map();
  const el = (id) => { if (!els.has(id)) els.set(id, new El(id)); return els.get(id); };
  const bySelector = new Map();
  const query = (sel) => { if (!bySelector.has(sel)) bySelector.set(sel, new El(sel)); return bySelector.get(sel); };
  const document = {
    getElementById: el,
    querySelector: query,
    querySelectorAll: () => [],
    createElement: (t) => new El(t),
    addEventListener() {},
    body: { style: {} },
  };
  const location = {
    search: sc.search,
    replaced: null,
    replace(u) { this.replaced = u; },
    reload() {},
  };
  const crumbs = [];
  const sheet = { chamadas: 0, args: null };
  const noop = async () => {};
  const montarFicha = (opts) => {
    sheet.chamadas += 1;
    sheet.args = { carregada: opts.carregar(), readOnly: opts.readOnly, budgetLocked: opts.budgetLocked, budgetValor: opts.budgetValor };
  };
  const names = ['getSupabase', 'montarFicha', 'exigirLogin', 'supabaseConfigurado', 'uiAviso', 'uiConfirmar', 'uiErro', 'uiPerguntar', 'atualizarUltimoCrumb', 'definirCrumbs', 'resumoFicha', 'resumoParaBanco', 'document', 'location'];
  const factory = new AsyncFunction(...names, code + '\nreturn main;');
  const main = await factory(
    () => sb, montarFicha, async () => ({ id: UID }), true,
    noop, noop, noop, noop, () => {}, (items) => crumbs.push(items), () => ({}), (r) => r,
    document, location,
  );
  let threw = null;
  try { await main(); } catch (e) { threw = String(e?.message ?? e); }

  const pagina = !el('pg').hidden;
  const facts = {
    erro: el('erro').hidden ? null : el('erro').textContent,
    pagina,
    replace: location.replaced,
  };
  if (pagina) {
    Object.assign(facts, {
      nome: el('pers-nome').textContent,
      mesaTexto: el('pers-mesa').textContent,
      voltar: { href: el('link-mesa').href, texto: el('link-mesa').textContent },
      trilha: crumbs,
      areaDoMestre: !el('mestre-xp').hidden,
      xpNota: el('xp-nota').textContent,
      textos: Object.fromEntries(['descricao', 'historia', 'background', 'anotacoes'].map((c) => {
        const ta = query(`textarea[data-campo="${c}"]`);
        return [c, { valor: ta.value, somenteLeitura: ta.readOnly }];
      })),
      painel: sheet.args,
      painelChamadas: sheet.chamadas,
      recado: el('revisao-box').hidden ? null : strip(el('revisao-box').innerHTML),
    });
  }
  return { requests: Object.fromEntries(REPORTED.map((k) => [k, requests[k]])), facts, threw };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };

/** Uma linha de `personagens` como o banco a devolve (`select('*')`). */
const row = (n, extra = {}) => ({
  id: P(n), dono_id: UID, mesa_id: null, nome: `Personagem ${n}`, conceito: '', ficha: {}, descricao: '', historia: '', background: '',
  anotacoes: '', imagem_path: null, imagem_pos: null, atualizado_em: '2026-12-09T00:00:00Z', status: 'rascunho', revisao_nota: '',
  aprovado_em: null, aprovado_por: null, vaga: null, codigo_vaga: null, resumo: {}, ...extra,
});
const mesa = (extra = {}) => ({ id: M1, nome: 'Mesa do Norte', descricao: '', mestre_id: OTHER, codigo_convite: 'ABC123', xp_inicial: 0, criado_em: '2026-12-01T00:00:00Z', ...extra });
const q = (id) => ({ id });

export async function buildCharacterPageCases({ srcDir, postgrest, storage, transform }) {
  const code = await pageScript(srcDir, transform);
  const env = { PostgrestClient: postgrest.PostgrestClient, StorageClient: storage.StorageClient, code };
  const cases = [];
  const add = async (name, q, responses) => {
    const search = '?' + new URLSearchParams(q).toString();
    const scenario = { query: q, search, responses };
    cases.push({ name, scenario, out: await runScenario(env, scenario) });
  };
  // o PostgREST responde uma lista (o `maybeSingle` do postgrest-js pega a primeira linha)
  const open = (p, extra = {}) => ({ pers: ok(Array.isArray(p) ? p : [p]), ...extra });
  const id1 = P(1);

  // ---- o personagem avulso
  await add('avulso/vazio', q(id1), open(row(1)));
  await add('avulso/completo', q(id1), open(row(1, { nome: 'Kael', ficha: { id: { nome: 'Kael' }, atributos: { for: 3 } }, descricao: 'Alto.', historia: 'Veio do norte.', background: 'Soldado', anotacoes: 'Dever 3 ao Barão' })));
  await add('avulso/nome-vazio', q(id1), open(row(1, { nome: '' })));
  await add('avulso/nome-nulo', q(id1), open(row(1, { nome: null })));
  await add('avulso/nome-html', q(id1), open(row(1, { nome: '<b>"x" & y</b>' })));
  await add('avulso/textos-nulos', q(id1), open(row(1, { descricao: null, historia: null, background: null, anotacoes: null })));
  await add('avulso/textos-html', q(id1), open(row(1, { descricao: '<i>a</i> & "b"', anotacoes: '  espaços  ' })));
  for (const [n, ficha] of [['nula', null], ['lista-vazia', []], ['lista', [1, 2]], ['texto-vazio', ''], ['texto', 'abc'], ['numero', 5], ['zero', 0], ['verdadeiro', true], ['falso', false], ['objeto-vazio', {}], ['objeto-aninhado', { a: { b: [1, { c: null }] } }]]) {
    await add(`ficha/${n}`, q(id1), open(row(1, { ficha })));
  }
  for (const [n, status] of [['nulo', null], ['vazio', ''], ['rascunho', 'rascunho'], ['enviado', 'enviado'], ['aprovado', 'aprovado']]) {
    await add(`status/avulso-${n}`, q(id1), open(row(1, { status })));
  }

  // ---- quem abre
  await add('quem/jogador-de-outro-personagem', q(id1), open(row(1, { dono_id: OTHER })));
  await add('quem/dono-sem-dono-id', q(id1), open(row(1, { dono_id: null })));
  await add('quem/dono-enviado', q(id1), open(row(1, { status: 'enviado' })));
  await add('quem/dono-aprovado', q(id1), open(row(1, { status: 'aprovado' })));

  // ---- com mesa
  const withTable = (extraRow = {}, extraTable = {}, extra = {}) => open(row(1, { mesa_id: M1, ...extraRow }), { mesa: ok([mesa(extraTable)]), xp: ok([]), ...extra });
  await add('mesa/dono-jogador', q(id1), withTable({}, {}, { xp: ok([]) }));
  await add('mesa/dono-jogador-xp-dado', q(id1), withTable({}, {}, { xp: ok([{ xp: 7 }]) }));
  await add('mesa/dono-jogador-xp-zero-dado', q(id1), withTable({}, {}, { xp: ok([{ xp: 0 }]) }));
  await add('mesa/dono-jogador-xp-nulo-dado', q(id1), withTable({}, { xp_inicial: 4 }, { xp: ok([{ xp: null }]) }));
  await add('mesa/xp-inicial-da-mesa', q(id1), withTable({}, { xp_inicial: 12 }, { xp: ok([]) }));
  await add('mesa/xp-dado-vale-mais-que-o-inicial', q(id1), withTable({}, { xp_inicial: 12 }, { xp: ok([{ xp: 30 }]) }));
  await add('mesa/xp-negativo', q(id1), withTable({}, {}, { xp: ok([{ xp: -5 }]) }));
  await add('mesa/enviado', q(id1), withTable({ status: 'enviado' }, {}, { xp: ok([]) }));
  await add('mesa/aprovado', q(id1), withTable({ status: 'aprovado' }, {}, { xp: ok([]) }));
  await add('mesa/mestre-lendo-ficha-de-jogador', q(id1), withTable({ dono_id: OTHER }, { mestre_id: UID }, { xp: ok([{ xp: 20 }]) }));
  await add('mesa/mestre-aprovado', q(id1), withTable({ dono_id: OTHER, status: 'aprovado' }, { mestre_id: UID }, { xp: ok([]) }));
  await add('mesa/mestre-da-propria-ficha', q(id1), withTable({ status: 'enviado' }, { mestre_id: UID }, { xp: ok([]) }));
  await add('mesa/jogador-colega', q(id1), withTable({ dono_id: OTHER }, {}, { xp: ok([]) }));
  await add('mesa/nome-html', q(id1), withTable({}, { nome: '<u>"m"</u> & co' }, { xp: ok([]) }));
  await add('mesa/nome-vazio', q(id1), withTable({}, { nome: '' }, { xp: ok([]) }));
  await add('mesa/nao-achada', q(id1), withTable({}, {}, { mesa: ok([]), xp: ok([]) }));
  await add('mesa/leitura-500', q(id1), withTable({}, {}, { mesa: down, xp: ok([{ xp: 3 }]) }));
  await add('mesa/leitura-rede', q(id1), withTable({}, {}, { mesa: net, xp: ok([]) }));
  await add('mesa/leitura-rls', q(id1), withTable({}, {}, { mesa: pgErr(403, '42501', 'permission denied for table mesas'), xp: ok([]) }));
  await add('mesa/duas-linhas', q(id1), withTable({}, {}, { mesa: ok([mesa(), mesa({ id: P(8) })]), xp: ok([]) }));
  await add('mesa/xp-leitura-500', q(id1), withTable({}, { xp_inicial: 6 }, { xp: down }));
  await add('mesa/xp-leitura-rede', q(id1), withTable({}, {}, { xp: net }));
  await add('mesa/xp-leitura-rls', q(id1), withTable({}, { xp_inicial: 2 }, { xp: pgErr(403, '42501', 'permission denied for table personagem_xp') }));
  await add('mesa/mesa-id-vazio', q(id1), open(row(1, { mesa_id: '' })));
  await add('mesa/com-ficha', q(id1), withTable({ ficha: { id: { nome: 'Ana' } }, descricao: 'x' }, {}, { xp: ok([{ xp: 9 }]) }));

  // ---- o recado do mestre
  await add('recado/dono-rascunho', q(id1), open(row(1, { revisao_nota: 'Falta a história.' })));
  await add('recado/so-branco', q(id1), open(row(1, { revisao_nota: ' \n\t  ' })));
  await add('recado/nulo', q(id1), open(row(1, { revisao_nota: null })));
  await add('recado/html', q(id1), open(row(1, { revisao_nota: '<b>"troque" & revise</b>' })));
  await add('recado/enviado', q(id1), open(row(1, { status: 'enviado', revisao_nota: 'x' })));
  await add('recado/outro-dono', q(id1), open(row(1, { dono_id: OTHER, revisao_nota: 'x' })));
  await add('recado/dono-e-mestre', q(id1), withTable({ revisao_nota: 'x' }, { mestre_id: UID }, { xp: ok([]) }));
  await add('recado/com-bordas', q(id1), open(row(1, { revisao_nota: '  fala  ' })));
  await add('recado/so-nel', q(id1), open(row(1, { revisao_nota: '\u0085' })));

  // ---- o que não abre
  await add('falha/nao-achado', q(id1), open([]));
  await add('falha/duas-linhas', q(id1), { pers: ok([row(1), row(2)]) });
  await add('falha/500', q(id1), { pers: down });
  await add('falha/rede', q(id1), { pers: net });
  await add('falha/rls', q(id1), { pers: pgErr(403, '42501', 'permission denied for table personagens') });
  await add('falha/jwt', q(id1), { pers: pgErr(401, 'PGRST301', 'JWT expired') });
  await add('falha/id-invalido-no-banco', q('nao-e-uuid'), { pers: pgErr(400, '22P02', 'invalid input syntax for type uuid: "nao-e-uuid"') });
  await add('falha/mensagem-html', q(id1), { pers: pgErr(400, '22P02', '<b>&"x"</b>') });
  await add('falha/sem-parametro', {}, {});
  await add('falha/id-vazio', q(''), {});
  await add('falha/so-mesa', { mesa: M1 }, {});

  // ---- ids esquisitos no endereço
  for (const [n, id] of [['espaco', 'a b'], ['e-comercial', 'a&b=c'], ['unicode', 'ç é ✓'], ['porcento', '100%'], ['mais', 'a+b'], ['aspas', "a'b\"c"], ['barra', 'a/b?c#d'], ['parenteses', 'a(b),c']]) {
    await add(`id/${n}`, q(id), open(row(1)));
  }

  // ---- o personagem novo
  const created = ok({ id: P(9) }, 201);
  await add('novo/sem-mesa', { novo: '1' }, { insert: created });
  await add('novo/com-mesa', { novo: '1', mesa: M1 }, { insert: created });
  await add('novo/mesa-vazia', { novo: '1', mesa: '' }, { insert: created });
  await add('novo/zero-vale', { novo: '0' }, { insert: created });
  await add('novo/id-vazio', { id: '', novo: '1' }, { insert: created });
  await add('novo/id-ganha', { id: id1, novo: '1' }, open(row(1)));
  await add('novo/mesa-esquisita', { novo: '1', mesa: 'a b&c' }, { insert: created });
  await add('novo/recusado', { novo: '1' }, { insert: pgErr(403, '42501', 'new row violates row-level security policy for table "personagens"') });
  await add('novo/mesa-inexistente', { novo: '1', mesa: M1 }, { insert: pgErr(409, '23503', 'insert or update on table "personagens" violates foreign key constraint "personagens_mesa_id_fkey"') });
  await add('novo/rede', { novo: '1' }, { insert: net });
  await add('novo/500', { novo: '1' }, { insert: down });
  await add('novo/corpo-sem-id', { novo: '1' }, { insert: ok({}, 201) });
  await add('novo/id-esquisito', { novo: '1' }, { insert: ok({ id: 'a b&c' }, 201) });

  return { cases, uid: UID, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE };
}
