// tables-page.mjs · a página "Mesas / Fichas" (src/pages/mesas.astro) na referência de paridade: o que ela
// pede ao Supabase e o que escreve a cada resposta.
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA a parte
// `<script>` do `mesas.astro`, tira os três `import` e o `main();` do fim, e a EXECUTA de verdade
// (`render`, `renderPersonagens`, `contarAba` e os três ouvintes das ações) num documento de mentira, contra o
// `@supabase/postgrest-js` e o `@supabase/storage-js` reais com o `fetch` trocado por um que responde o que o
// cenário manda e anota o pedido. Saem, por cenário:
//
//   requests   o que a página pediu, por rota (as fichas, as filiações, o Storage, o insert do personagem, as
//              duas funções): método, endereço, cabeçalhos e corpo;
//   dom        o HTML de cada lista, as contagens das abas, a linha de mensagem e o endereço para onde a página
//              foi;
//   facts      os cartões e os textos lidos desse HTML (já sem as entidades), que é o que o Rust compara.
//
// O que a página tem de DOM (as abas, o botão do resumo) não entra: a ilha é de quem desenha a tela.

import fs from 'node:fs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const FILE = 'src/pages/mesas.astro';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const UID = '00000000-0000-4000-8000-000000000001';
const OTHER = '00000000-0000-4000-8000-0000000000ff';
const M1 = '00000000-0000-4000-8000-0000000000a1';
const M2 = '00000000-0000-4000-8000-0000000000a2';
const M3 = '00000000-0000-4000-8000-0000000000a3';
const P = (n) => `00000000-0000-4000-8000-0000000000b${n}`;

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

/** O `<script>` da página, pronto para rodar: sem os `import`, sem o `main();` do fim. */
async function pageScript(srcDir, transform) {
  const text = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8');
  const open = text.indexOf('<script>');
  const close = text.indexOf('</script>', open);
  if (open < 0 || close < 0) throw new Error(`${FILE}: não achei o <script>`);
  let code = text.slice(open + '<script>'.length, close);
  const squeezed = code.replace(/\s+/g, ' ');
  // as chamadas continuam como o gerador as conhece
  const guards = [
    ".from('personagens') .select('id, nome, conceito, imagem_path, imagem_pos, mesa_id, mesa:mesas(nome)') .eq('dono_id', userId) .order('atualizado_em', { ascending: false })",
    ".from('mesa_membros') .select('papel, mesa:mesas(id, nome, descricao, codigo_convite, mestre_id)') .eq('user_id', userId) .order('entrou_em', { ascending: true })",
    ".storage.from('personagens') .createSignedUrls(comImg.map((p: any) => p.imagem_path), 3600)",
    ".from('personagens') .insert({ dono_id: user.id, mesa_id: null, nome: 'Novo personagem' }) .select('id') .single()",
    ".from('personagens').select('ficha').eq('id', b.dataset.resumo).maybeSingle()",
    "if (error) { setMsg('Erro ao abrir a ficha: ' + error.message); return; }",
    "await mod.abrirFichaResumo(data?.ficha || {}, {",
    "import('../lib/ficha-card')",
    ".rpc('criar_mesa', { p_nome: (f.nome as any).value, p_descricao: (f.descricao as any).value, })",
    ".rpc('entrar_na_mesa', { p_codigo: (f.codigo as any).value, })",
    'Erro ao carregar personagens: ${esc(error.message)}',
    'Erro ao carregar: ${esc(error.message)}',
    "'Não deu para criar o personagem: ' + error.message",
    "'Não deu para criar: ' + error.message",
    "'Código inválido ou erro: ' + error.message",
    "setMsg('Criando personagem…', false)",
    "setMsg('Criando…', false)",
    "setMsg('Entrando…', false)",
  ];
  for (const g of guards) if (!squeezed.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);
  code = code.replace(/^\s*import .*$/gm, '').replace(/import\.meta\.env\.BASE_URL/g, "'/centelha/'");
  // o módulo do card é dinâmico: o gerador o troca por um que anota o que a página lhe entrega
  code = code.replace("import('../lib/ficha-card')", 'Promise.resolve(__card)');
  if (!/\n\s*main\(\);\s*$/.test(code)) throw new Error(`${FILE}: o <script> não termina em main();`);
  code = code.replace(/\n\s*main\(\);\s*$/, '\n');
  // TypeScript para JavaScript, pelo esbuild da fonte (as anotações de tipo da página)
  code = (await transform(code, { loader: 'ts', target: 'es2022' })).code;
  return code;
}

class El {
  constructor(id) {
    this.id = id;
    this.innerHTML = '';
    this.textContent = '';
    this.hidden = false;
    this.dataset = {};
    this.handlers = {};
    this.classes = new Set();
    this.classList = {
      toggle: (c, on) => { if (on === undefined ? !this.classes.has(c) : on) this.classes.add(c); else this.classes.delete(c); },
      add: (c) => this.classes.add(c),
      remove: (c) => this.classes.delete(c),
      contains: (c) => this.classes.has(c),
    };
  }

  addEventListener(type, fn) { this.handlers[type] = fn; }
  setAttribute() {}
}

const entities = (s) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
const strip = (s) => entities(s.replace(/<[^>]+>/g, ''));
const attr = (html, name) => { const m = new RegExp(`${name}="([^"]*)"`).exec(html); return m ? entities(m[1]) : null; };

/** Lê os cartões e os textos do HTML que a página escreveu. */
function factsOf(listPers, listTables) {
  const facts = { personagens: null, mesas: null };
  const cardsOf = (html, open) => html.split(open).slice(1);
  if (listPers.includes('class="erro"')) facts.personagens = { erro: strip(listPers) };
  else if (listPers.includes('class="muted"')) facts.personagens = { vazio: strip(listPers) };
  else {
    facts.personagens = {
      cards: cardsOf(listPers, '<article class="pers-card">').map((b) => ({
        href: attr(b.slice(b.indexOf('class="pc-alvo"')), 'href'),
        nome: strip((/<span class="pc-nome cinzel">([\s\S]*?)<\/span>/.exec(b) ?? ['', ''])[1]),
        conceito: /<span class="pc-conceito">([\s\S]*?)<\/span>/.exec(b) ? strip(/<span class="pc-conceito">([\s\S]*?)<\/span>/.exec(b)[1]) : null,
        onde: strip((/<span class="pc-onde">([\s\S]*?)<\/span>/.exec(b) ?? ['', ''])[1]),
        retrato: /<img src="([^"]*)"/.exec(b) ? entities(/<img src="([^"]*)"/.exec(b)[1]) : null,
        estilo: /<img [^>]*style="([^"]*)"/.exec(b) ? entities(/<img [^>]*style="([^"]*)"/.exec(b)[1]) : null,
        vazio: b.includes('pc-vazio'),
        // o que o botão "Ver ficha resumida" leva: o nome da mesa (vazio sem mesa) e o enquadramento cru (`{}` sem ele)
        mesaNome: attr(b.slice(b.indexOf('data-resumo')), 'data-mesa'),
        temMesa: attr(b.slice(b.indexOf('data-resumo')), 'data-mesa') !== '',
        pos: JSON.parse(attr(b.slice(b.indexOf('data-resumo')), 'data-pos')),
      })),
    };
  }
  if (listTables.includes('class="erro"')) facts.mesas = { erro: strip(listTables) };
  else if (listTables.includes('class="muted"')) facts.mesas = { vazio: strip(listTables) };
  else {
    facts.mesas = {
      cards: cardsOf(listTables, '<a class="mesa-card"').map((b) => ({
        href: attr(b.slice(0, b.indexOf('>')), 'href'),
        papel: strip((/<span class="papel [^"]*">([\s\S]*?)<\/span>/.exec(b) ?? ['', ''])[1]),
        classePapel: (/<span class="papel (p-[a-z]+)"/.exec(b) ?? ['', ''])[1],
        nome: strip((/<span class="mesa-nome cinzel">([\s\S]*?)<\/span>/.exec(b) ?? ['', ''])[1]),
        descricao: /<span class="mesa-desc">([\s\S]*?)<\/span>/.exec(b) ? strip(/<span class="mesa-desc">([\s\S]*?)<\/span>/.exec(b)[1]) : null,
        convite: /<span class="mesa-cod">Convite: <code>([\s\S]*?)<\/code>/.exec(b) ? strip(/<span class="mesa-cod">Convite: <code>([\s\S]*?)<\/code>/.exec(b)[1]) : null,
      })),
    };
  }
  return facts;
}

const ROUTES = [
  ['sheet', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?select=ficha&')],
  ['chars', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?')],
  ['members', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_membros?')],
  ['insert', (m, u) => m === 'POST' && u.includes('/rest/v1/personagens')],
  ['criar', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/criar_mesa')],
  ['entrar', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/entrar_na_mesa')],
  ['sign', (m, u) => m === 'POST' && u.includes('/storage/v1/object/sign/personagens')],
];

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
    const r = (queues[route] ?? []).length > 1 ? queues[route].shift() : (queues[route] ?? [])[0] ?? { status: 599, json: { message: 'resposta que o cenário não deu' } };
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
  const buttons = (sc.resumos ?? []).map((r) => { const b = new El('resumo'); b.dataset = { resumo: r.id, nome: r.nome, mesa: r.mesa, img: r.img, pos: r.pos }; b.textContent = 'ver ficha resumida'; b.disabled = false; return b; });
  const cardCalls = [];
  const card = { abrirFichaResumo: async (ficha, ctx) => { cardCalls.push({ ficha, ctx }); if (sc.cardThrows) throw new Error('card quebrou'); } };
  const document = { getElementById: el, querySelectorAll: (sel) => (sel === '[data-resumo]' ? buttons : []), querySelector: () => null };
  const store = new Map();
  const localStorage = { getItem: (k) => (store.has(k) ? store.get(k) : null), setItem: (k, v) => store.set(k, String(v)) };
  const location = { href: '' };
  const factory = new AsyncFunction('getSupabase', 'exigirLogin', 'supabaseConfigurado', 'document', 'localStorage', 'location', '__card', code + '\nreturn main;');
  const main = await factory(() => sb, async () => ({ id: UID }), true, document, localStorage, location, card);
  let threw = null;
  try { await main(); } catch (e) { threw = String(e?.message ?? e); }
  const actions = [];
  const msg = () => ({ text: el('msg').textContent, erro: el('msg').classes.has('erro') });
  for (const a of sc.actions ?? []) {
    const before = location.href;
    let thrown = null;
    try {
      if (a.do === 'resumo') await buttons[a.n].handlers.click();
      else if (a.do === 'novo') await el('novo-pers').handlers.click();
      else if (a.do === 'criar') await el('form-criar').handlers.submit({ preventDefault() {}, target: { nome: { value: a.nome }, descricao: { value: a.descricao } } });
      else await el('form-entrar').handlers.submit({ preventDefault() {}, target: { codigo: { value: a.codigo } } });
    } catch (e) { thrown = String(e?.message ?? e); }
    actions.push({ do: a.do, msg: msg(), href: location.href === before ? null : location.href, thrown, ...(a.do === 'resumo' ? { card: cardCalls.splice(0), botao: { texto: buttons[a.n].textContent, desligado: buttons[a.n].disabled } } : {}) });
  }
  const dom = {
    listaPers: el('lista-pers').innerHTML,
    lista: el('lista').innerHTML,
    contPers: el('mf-n-pers').textContent,
    contMesas: el('mf-n-mesas').textContent,
    listaTemMesas: el('lista').classes.has('tem-mesas'),
    msg: msg(),
  };
  return { requests, dom, facts: factsOf(dom.listaPers, dom.lista), actions, threw };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };

const char = (n, extra = {}) => ({ id: P(n), nome: `Personagem ${n}`, conceito: '', imagem_path: null, imagem_pos: null, mesa_id: null, mesa: null, ...extra });
const member = (n, papel, mesa) => ({ papel, mesa });
const mesa = (n, extra = {}) => ({ id: [M1, M2, M3][n - 1] ?? P(n), nome: `Mesa ${n}`, descricao: '', codigo_convite: `ABC12${n}`, mestre_id: OTHER, ...extra });
const signed = (items) => ok(items.map((i) => (i === null ? { error: 'Object not found', path: 'x', signedURL: null } : { error: null, path: i, signedURL: `/object/sign/personagens/${i}?token=t-${i.replace(/\W/g, '')}` })));

export async function buildTablesPageCases({ srcDir, postgrest, storage, transform }) {
  const code = await pageScript(srcDir, transform);
  const env = { PostgrestClient: postgrest.PostgrestClient, StorageClient: storage.StorageClient, code };
  const cases = [];
  const add = async (name, sc) => cases.push({ name, scenario: sc, out: await runScenario(env, sc) });
  const both = (chars, members, extra = {}) => ({ responses: { chars: ok(chars), members: ok(members), sign: signed(chars.filter((c) => c.imagem_path).map((c) => c.imagem_path)), ...extra.responses }, actions: extra.actions });

  // ---- as fichas
  await add('fichas/vazia', both([], []));
  await add('fichas/uma-completa', both([char(1, { nome: 'Kael', conceito: 'O Batedor', imagem_path: 'u/p1.png', imagem_pos: { x: 30, y: 70, z: 1.5 }, mesa_id: M1, mesa: { nome: 'Mesa do Norte' } })], []));
  await add('fichas/sem-nome', both([char(1, { nome: '' }), char(2, { nome: '   ' }), char(3, { nome: null }), char(4, { nome: '\u00a0 x \u2003' }), char(5, { nome: '\u0085y\u0085' }), char(6, { nome: '\ufeffz\ufeff' })], []));
  await add('fichas/conceito', both([char(1, { conceito: '' }), char(2, { conceito: null }), char(3, { conceito: ' ' }), char(4, { conceito: 'a & b' })], []));
  await add('fichas/html', both([char(1, { nome: '<b>"x" & y</b>', conceito: '<i>c</i>', mesa: { nome: '<u>m</u>' } })], []));
  await add('fichas/onde', both([char(1, { mesa: null }), char(2, { mesa: { nome: 'Mesa' } }), char(3, { mesa: { nome: '' } }), char(4, { mesa: { nome: null } }), char(5, { mesa: {} })], []));
  const positions = [null, {}, { x: 0, y: 0, z: 0 }, { x: '10', y: null }, [1, 2], 'texto', 5, { x: 12.5, z: 1e21 }, { x: true, y: {}, z: [1, [2, 3], null] }, { x: 1e-7, y: 0, z: 0.1 }, { x: 'a&b', y: '<' }, true, 0];
  await add('fichas/enquadramentos', both(positions.map((pos, i) => char(i + 1, { imagem_path: `u/p${i + 1}.png`, imagem_pos: pos })), []));
  await add('fichas/retratos-ok', both([char(1, { imagem_path: 'u/p1.png' }), char(2), char(3, { imagem_path: 'u/p3 x.png' })], []));
  await add('fichas/retrato-sem-url', { responses: { chars: ok([char(1, { imagem_path: 'u/p1.png' }), char(2, { imagem_path: 'u/p2.png' }), char(3, { imagem_path: 'u/p3.png' })]), members: ok([]), sign: signed(['u/p1.png', null, 'u/p3.png']) } });
  await add('fichas/retratos-500', { responses: { chars: ok([char(1, { imagem_path: 'u/p1.png' })]), members: ok([]), sign: down } });
  await add('fichas/retratos-rede', { responses: { chars: ok([char(1, { imagem_path: 'u/p1.png' })]), members: ok([]), sign: net } });
  await add('fichas/retratos-401', { responses: { chars: ok([char(1, { imagem_path: 'u/p1.png' })]), members: ok([]), sign: ok({ statusCode: '401', error: 'Unauthorized', message: 'jwt expired' }, 401) } });
  await add('fichas/muitas', both(Array.from({ length: 12 }, (_, i) => char(i + 1, { nome: `Ficha ${i + 1}`, mesa: i % 2 ? { nome: `Mesa ${i}` } : null })), []));
  await add('fichas/erro-500', { responses: { chars: down, members: ok([]) } });
  await add('fichas/erro-rls', { responses: { chars: pgErr(403, '42501', 'permission denied for table personagens'), members: ok([]) } });
  await add('fichas/erro-jwt', { responses: { chars: pgErr(401, 'PGRST301', 'JWT expired'), members: ok([]) } });
  await add('fichas/erro-rede', { responses: { chars: net, members: ok([]) } });
  await add('fichas/erro-html-na-mensagem', { responses: { chars: pgErr(400, '22P02', '<b>&"x"</b>'), members: ok([]) } });

  // ---- as mesas
  await add('mesas/vazia', both([], []));
  await add('mesas/mestre-por-papel', both([], [member(1, 'mestre', mesa(1, { descricao: 'Campanha' }))]));
  await add('mesas/mestre-pelo-mestre-id', both([], [member(1, 'jogador', mesa(1, { mestre_id: UID }))]));
  await add('mesas/jogador-nao-ve-o-convite', both([], [member(1, 'jogador', mesa(1))]));
  await add('mesas/papel-desconhecido', both([], [member(1, 'espectador', mesa(1)), member(2, null, mesa(2, { mestre_id: null })), member(3, 'MESTRE', mesa(3))]));
  await add('mesas/linhas-sem-mesa', both([], [member(1, 'mestre', null), member(2, 'jogador', mesa(2)), member(3, 'jogador', null)]));
  await add('mesas/descricao', both([], [member(1, 'jogador', mesa(1, { descricao: '' })), member(2, 'jogador', mesa(2, { descricao: null })), member(3, 'jogador', mesa(3, { descricao: ' ' })), member(4, 'jogador', mesa(4, { descricao: '<b>&"x"' }))]));
  await add('mesas/codigo-nulo', both([], [member(1, 'mestre', mesa(1, { codigo_convite: null })), member(2, 'mestre', mesa(2, { codigo_convite: '' })), member(3, 'mestre', mesa(3, { codigo_convite: '<x>&' }))]));
  await add('mesas/nome-nulo', both([], [member(1, 'jogador', mesa(1, { nome: null })), member(2, 'jogador', mesa(2, { nome: '<i>"m"</i> & co' }))]));
  await add('mesas/ordem-e-papeis', both([], [member(1, 'mestre', mesa(1)), member(2, 'jogador', mesa(2)), member(3, 'jogador', mesa(3, { mestre_id: UID })), member(4, 'jogador', mesa(4))]));
  await add('mesas/erro-500', { responses: { chars: ok([]), members: down } });
  await add('mesas/erro-rls', { responses: { chars: ok([]), members: pgErr(403, '42501', 'permission denied for table mesa_membros') } });
  await add('mesas/erro-rede', { responses: { chars: ok([]), members: net } });
  await add('mesas/erro-html-na-mensagem', { responses: { chars: ok([]), members: pgErr(400, '22P02', '<b>&"x"</b>') } });

  // ---- as duas juntas
  await add('juntas/ambas-com-itens', both([char(1, { nome: 'A', mesa: { nome: 'Mesa 1' } }), char(2, { nome: 'B' })], [member(1, 'mestre', mesa(1)), member(2, 'jogador', mesa(2))]));
  await add('juntas/fichas-erro-mesas-ok', { responses: { chars: down, members: ok([member(1, 'mestre', mesa(1))]) } });
  await add('juntas/fichas-ok-mesas-erro', { responses: { chars: ok([char(1)]), members: net } });
  await add('juntas/ambas-erro', { responses: { chars: net, members: down } });

  // ---- as ações
  const created = ok({ id: P(9) }, 201);
  await add('acao/novo-personagem-ok', { ...both([], []), responses: { chars: ok([]), members: ok([]), insert: created }, actions: [{ do: 'novo' }] });
  await add('acao/novo-personagem-recusado', { responses: { chars: ok([]), members: ok([]), insert: pgErr(403, '42501', 'new row violates row-level security policy for table "personagens"') }, actions: [{ do: 'novo' }] });
  await add('acao/novo-personagem-rede', { responses: { chars: ok([]), members: ok([]), insert: net }, actions: [{ do: 'novo' }] });
  await add('acao/novo-personagem-500', { responses: { chars: ok([]), members: ok([]), insert: down }, actions: [{ do: 'novo' }] });
  const table = { id: M1, nome: 'Mesa nova', descricao: 'd', mestre_id: UID, codigo_convite: 'A1B2C3', criado_em: '2026-12-09T00:00:00Z' };
  await add('acao/criar-mesa-ok', { responses: { chars: ok([]), members: ok([]), criar: ok(table) }, actions: [{ do: 'criar', nome: 'Mesa nova', descricao: 'd' }] });
  await add('acao/criar-mesa-corpo-estranho', { responses: { chars: ok([]), members: ok([]), criar: ok({ ...table, nome: 'x"y', descricao: '' }) }, actions: [{ do: 'criar', nome: 'x"y,z (1) & <b>', descricao: '' }] });
  await add('acao/criar-mesa-erro-sessao', { responses: { chars: ok([]), members: ok([]), criar: pgErr(400, 'P0001', 'nao autenticado') }, actions: [{ do: 'criar', nome: 'M', descricao: '' }] });
  await add('acao/criar-mesa-rede', { responses: { chars: ok([]), members: ok([]), criar: net }, actions: [{ do: 'criar', nome: 'M', descricao: '' }] });
  await add('acao/entrar-ok', { responses: { chars: ok([]), members: ok([]), entrar: ok(table) }, actions: [{ do: 'entrar', codigo: 'a1b2c3' }] });
  await add('acao/entrar-codigo-com-bordas', { responses: { chars: ok([]), members: ok([]), entrar: ok(table) }, actions: [{ do: 'entrar', codigo: '  a1b2c3 ' }] });
  await add('acao/entrar-codigo-invalido', { responses: { chars: ok([]), members: ok([]), entrar: pgErr(400, 'P0001', 'codigo invalido') }, actions: [{ do: 'entrar', codigo: 'zzzzzz' }] });
  await add('acao/entrar-rede', { responses: { chars: ok([]), members: ok([]), entrar: net }, actions: [{ do: 'entrar', codigo: 'a1b2c3' }] });
  await add('acao/tres-em-sequencia', { responses: { chars: ok([]), members: ok([]), insert: created, criar: ok(table), entrar: pgErr(400, 'P0001', 'codigo invalido') }, actions: [{ do: 'novo' }, { do: 'criar', nome: 'A', descricao: '' }, { do: 'entrar', codigo: 'x' }] });


  // ---- "Ver ficha resumida": a leitura da ficha no clique
  const one = (n, extra = {}) => ({ id: P(n), nome: `Personagem ${n}`, mesa: 'Mesa 1', img: '', pos: '{"x":10,"y":20,"z":1}', ...extra });
  const base = (extra) => ({ responses: { chars: ok([char(1), char(2)]), members: ok([]), ...extra.responses }, resumos: extra.resumos ?? [one(1), one(2)], actions: extra.actions, cardThrows: extra.cardThrows });
  const click = (n = 0) => ({ do: 'resumo', n });
  await add('resumo/ficha', base({ responses: { sheet: ok([{ ficha: { nome: 'Kael', nivel: 3, dados: { a: [1, 2] } } }]) }, actions: [click()] }));
  await add('resumo/ficha-nula', base({ responses: { sheet: ok([{ ficha: null }]) }, actions: [click()] }));
  await add('resumo/linha-sem-ficha', base({ responses: { sheet: ok([{}]) }, actions: [click()] }));
  await add('resumo/ficha-vazia', base({ responses: { sheet: ok([{ ficha: {} }]) }, actions: [click()] }));
  await add('resumo/ficha-falsa', base({ responses: { sheet: ok([{ ficha: 0 }]) }, actions: [click()] }));
  await add('resumo/ficha-false', base({ responses: { sheet: ok([{ ficha: false }]) }, actions: [click()] }));
  await add('resumo/ficha-texto-vazio', base({ responses: { sheet: ok([{ ficha: '' }]) }, actions: [click()] }));
  await add('resumo/ficha-texto', base({ responses: { sheet: ok([{ ficha: 'texto' }]) }, actions: [click()] }));
  await add('resumo/ficha-lista', base({ responses: { sheet: ok([{ ficha: [1, 2] }]) }, actions: [click()] }));
  await add('resumo/sem-linha', base({ responses: { sheet: { status: 200, json: [] } }, actions: [click()] }));
  await add('resumo/duas-linhas', base({ responses: { sheet: ok([{ ficha: { a: 1 } }, { ficha: { a: 2 } }]) }, actions: [click()] }));
  await add('resumo/erro-500', base({ responses: { sheet: down }, actions: [click()] }));
  await add('resumo/erro-rls', base({ responses: { sheet: pgErr(403, '42501', 'permission denied for table personagens') }, actions: [click()] }));
  await add('resumo/erro-jwt', base({ responses: { sheet: pgErr(401, 'PGRST301', 'JWT expired') }, actions: [click()] }));
  await add('resumo/erro-rede', base({ responses: { sheet: net }, actions: [click()] }));
  await add('resumo/erro-html', base({ responses: { sheet: pgErr(400, '22P02', '<b>&"x"</b>') }, actions: [click()] }));
  await add('resumo/segundo-botao', base({ responses: { sheet: ok([{ ficha: { nome: 'B' } }]) }, actions: [click(1)] }));
  await add('resumo/contexto', base({ resumos: [one(1, { nome: 'Kael "o" <b>', mesa: '', img: 'https://x/y.png', pos: 'nao json' })], responses: { sheet: ok([{ ficha: { a: 1 } }]) }, actions: [click()] }));
  await add('resumo/duas-vezes', base({ responses: { sheet: [ok([{ ficha: { a: 1 } }]), pgErr(500, 'X', 'caiu')] }, actions: [click(), click()] }));

  return { cases, uid: UID, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE };
}
