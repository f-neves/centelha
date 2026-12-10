// creatures-page.mjs · as criaturas da mesa (src/pages/mesa/criaturas.astro) na referência de paridade: o que a
// aba pede ao Supabase e o que escreve a cada ação (a camada de dados, tarefa 098, F7).
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA o `<script>` do
// `criaturas.astro` e as funções do `mesa-core.ts` que ele usa (`esc`, `norm`, `debounce`, `bancoAntigo`,
// `semMigracao14`), e o EXECUTA de verdade (`main`, `carregar`, `pintar`, a busca, os ouvintes de cada cartão, a
// janela da variante) num documento de mentira, contra o `@supabase/postgrest-js` real com o `fetch` trocado por um
// que responde o que o cenário manda e anota o pedido. O que vem do bestiário (`mesa-bestiario.ts`: o modelo da
// criatura, o card, as imagens) é trocado por funções de mentira que só devolvem o modelo que o cenário dá: o card,
// as imagens e a lista filtrada e ordenada ficam fora da referência (são do bestiário). Saem, por cenário:
//
//   requests   o que a página pediu, por rota (a lista do mestre, a da view, a da tabela, o insert, o update, o
//              delete; a leitura do encontro ativo é do "Mandar para o combate" e não entra na comparação);
//   lista      as linhas que a página guardou (`LISTA`) e o texto de erro ou de vazio;
//   actions    por ação: os diálogos (`uiConfirmar`, `uiErro`), o que a janela da variante tinha ao salvar e os
//              atrasos do `setTimeout` das anotações.

import fs from 'node:fs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const FILE = 'src/pages/mesa/criaturas.astro';
const CORE = 'src/lib/mesa-core.ts';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const MESA = '00000000-0000-4000-8000-0000000000a1';
const C = (n) => `00000000-0000-4000-8000-0000000000c${n}`;

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

function cut(srcDir, rel, anchor, count, mustEndWith) {
  const lines = fs.readFileSync(`${srcDir}/${rel}`, 'utf8').split('\n');
  const hits = lines.map((l, i) => (l.includes(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${rel}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  const code = lines.slice(hits[0], hits[0] + count).join('\n');
  if (!code.trimEnd().endsWith(mustEndWith)) throw new Error(`${rel}:${hits[0] + 1}: o trecho não termina em ${mustEndWith}, a fonte mudou:\n${code}`);
  return code.replace(/^export /, '');
}

async function pageScript(srcDir, transform) {
  const text = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8');
  const open = text.indexOf('<script>');
  const close = text.indexOf('</script>', open);
  if (open < 0 || close < 0) throw new Error(`${FILE}: não achei o <script>`);
  let code = text.slice(open + '<script>'.length, close);
  const squeezed = code.replace(/\s+/g, ' ');
  const guards = [
    "const fonte = MESTRE ? 'mesa_criaturas' : 'criatura_visao';",
    "let { data, error } = await SB.from(fonte).select('*').eq('mesa_id', ID) .order('ordem', { ascending: true }).order('criado_em', { ascending: true });",
    "if (error && !MESTRE && semMigracao14(error)) { ({ data, error } = await SB.from('mesa_criaturas').select('*').eq('mesa_id', ID) .order('criado_em', { ascending: true })); }",
    "if (error) { el('cri-grade').innerHTML = `<p class=\"erro\">${esc(error.message)}</p>`; return; }",
    "const { error } = await SB.from('mesa_criaturas').insert({ mesa_id: ID, monstro_id: li.dataset.mon });",
    "if (error && !/duplicate|unique/i.test(error.message)) return uiErro('Erro: ' + error.message);",
    "const salvar = debounce(async () => { await SB.from('mesa_criaturas').update({ notas: ta.value }).eq('id', ta.dataset.cr); }, 700);",
    ".update({ visivel_jogadores: !c.visivel_jogadores }).eq('id', c.id);",
    "'Liberar criatura chega com a migração 14. Rode supabase/migracao-14.sql no SQL Editor do Supabase.'",
    "'Remover esta criatura da campanha?', { titulo: 'Remover criatura', ok: 'Remover', perigo: true }",
    "await SB.from('mesa_criaturas').delete().eq('id', b.dataset.cr);",
    "'Descartar a variante e voltar ao bloco original do bestiário?', { titulo: 'Voltar ao original', ok: 'Voltar' }",
    "await SB.from('mesa_criaturas').update({ apelido: '', dados: {}, grupo: '' }).eq('id', crId);",
    "const nOuNulo = (i: string) => { const v = g(i).value.trim(); const n = parseInt(v, 10); return v === '' || isNaN(n) ? undefined : n; };",
    "const sOuNada = (i: string) => { const v = g(i).value.trim(); return v || undefined; };",
    "...(Object.keys(soak).length ? { soak: { ...(cb.absorcao || {}), ...soak } } : {}),",
    "for (const k of Object.keys(dados)) if (dados[k] === undefined) delete dados[k];",
    "apelido: g('cv-apelido').value.trim(), grupo: g('cv-grupo').value.trim(), dados, notas: (el('cv-notas') as HTMLTextAreaElement).value,",
    "bancoAntigo(error) ? 'As colunas de variante (apelido/dados/grupo) ainda não existem. Rode supabase/migracao-11.sql.' : 'Erro: ' + error.message",
    "const ctx = await abrirMesa('criaturas');",
  ];
  for (const g of guards) if (!squeezed.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);
  code = code.replace(/^\s*import .*$/gm, '');
  // depois do `main();` a página ainda liga dois ouvintes (a troca de imagem e os eventos da Defesa e da forma): a
  // chamada fica onde está e o gerador devolve `main` e a lista guardada
  if (!/\n\s*main\(\);\n/.test(code)) throw new Error(`${FILE}: não achei o main();`);
  code = code.replace(/\n\s*main\(\);\n/, ' ');
  const core = [
    cut(srcDir, CORE, 'export const esc = (s: unknown) =>', 2, '[c]!));'),
    cut(srcDir, CORE, 'export const norm = (s: unknown) =>', 2, "/g, '');"),
    cut(srcDir, CORE, 'export function debounce<T extends', 4, '}'),
    cut(srcDir, CORE, 'export const bancoAntigo = (e: any) =>', 2, ".test(e.message || '');"),
    cut(srcDir, CORE, 'export const semMigracao14 = (e: any) =>', 2, ".test(e.message || '');"),
  ].join('\n');
  return (await transform(`${core}\n${code}\nreturn { main, lista: () => LISTA };`, { loader: 'ts', target: 'es2022' })).code;
}

// ---------------------------------------------------------------- o documento de mentira

class El {
  constructor(id) {
    this.id = id;
    this.innerHTML = '';
    this.textContent = '';
    this.hidden = false;
    this.value = '';
    this.placeholder = '';
    this.checked = false;
    this.href = '';
    this.title = '';
    this.dataset = {};
    this.handlers = {};
    this.onclick = null;
    this.classList = { toggle() {}, add() {}, remove() {}, contains: () => false };
  }

  addEventListener(type, fn) { this.handlers[type] = fn; }
  closest() { return null; }
}

const entities = (s) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
const attrOf = (html, name) => { const m = new RegExp(`${name}="([^"]*)"`).exec(html); return m ? entities(m[1]) : null; };

/** Os elementos que a página procura na grade (os mesmos objetos a cada consulta do mesmo HTML). */
function gridParts(html) {
  const kinds = { notas: /<textarea class="cri-notas" data-cr="([^"]*)"/g, vis: /<button class="btn-fant cri-vis" data-cr="([^"]*)"/g, rm: /<button class="[^"]*cri-rm" data-cr="([^"]*)"/g, edit: /<button class="btn mini cri-edit" data-cr="([^"]*)"/g };
  const out = {};
  for (const [k, re] of Object.entries(kinds)) {
    out[k] = [...html.matchAll(re)].map((m) => { const e = new El(k); e.dataset = { cr: entities(m[1]) }; return e; });
  }
  return out;
}

const ROUTES = [
  ['visao', (m, u) => m === 'GET' && u.includes('/rest/v1/criatura_visao?')],
  ['lista', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_criaturas?')],
  ['enc', (m, u) => m === 'GET' && u.includes('/rest/v1/encontros?')],
  ['insere', (m, u) => m === 'POST' && u.includes('/rest/v1/mesa_criaturas')],
  ['atualiza', (m, u) => m === 'PATCH' && u.includes('/rest/v1/mesa_criaturas?')],
  ['apaga', (m, u) => m === 'DELETE' && u.includes('/rest/v1/mesa_criaturas?')],
];

const pick = (r) => ({
  id: r.id ?? null,
  monstro_id: r.monstro_id ?? null,
  apelido: r.apelido ?? null,
  notas: r.notas ?? null,
  grupo: r.grupo ?? null,
  dados: r.dados ?? null,
  visivel_jogadores: r.visivel_jogadores ?? null,
});

async function runScenario({ PostgrestClient, code }, sc) {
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
    const q = queues[route] ?? [];
    const r = q.length > 1 ? q.shift() : q[0] ?? (route === 'enc' ? { status: 200, json: [] } : { status: 599, json: { message: 'resposta que o cenário não deu' } });
    if (r.network) throw new TypeError('Failed to fetch');
    const bodyText = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : bodyText, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const sb = { from: (t) => pg.from(t) };

  const models = sc.models ?? {};
  const els = new Map();
  let parts = { html: null, items: {} };
  let resultParts = { html: null, items: [] };
  const el = (id) => {
    if (!els.has(id)) {
      const e = new El(id);
      if (id === 'cri-dlg') { e.showModal = () => {}; e.close = () => {}; }
      if (id === 'cri-grade') {
        e.querySelectorAll = (sel) => {
          if (parts.html !== e.innerHTML) parts = { html: e.innerHTML, items: gridParts(e.innerHTML) };
          const key = { '.cri-notas': 'notas', '.cri-vis': 'vis', '.cri-rm': 'rm', '.cri-edit': 'edit', '.cri-combate': 'none' }[sel];
          if (sel === '.ver-card, .cri-arte' || key === 'none') return [];
          if (!key) throw new Error(`seletor que o gerador não conhece: ${sel}`);
          return parts.items[key];
        };
      }
      if (id === 'cri-result') {
        e.querySelectorAll = (sel) => {
          if (sel !== 'li[data-mon]') throw new Error(`seletor que o gerador não conhece: ${sel}`);
          if (resultParts.html !== e.innerHTML) {
            resultParts = { html: e.innerHTML, items: [...e.innerHTML.matchAll(/<li data-mon="([^"]*)"/g)].map((m) => { const li = new El('li'); li.dataset = { mon: entities(m[1]) }; return li; }) };
          }
          return resultParts.items;
        };
      }
      els.set(id, e);
    }
    return els.get(id);
  };
  const document = { getElementById: el, addEventListener() {}, body: { style: {} }, querySelectorAll: () => [] };
  const window = { addEventListener() {} };

  let pending = [];
  const delays = [];
  const setTimeoutFake = (fn, ms) => { const t = { fn, ms }; pending.push(t); return t; };
  const clearTimeoutFake = (t) => { pending = pending.filter((p) => p !== t); };

  const dialogs = [];
  const confirmAnswers = [...(sc.confirm ?? [])];
  const uiConfirmar = async (msg, o) => { dialogs.push({ confirmar: msg, opts: o ?? null }); return confirmAnswers.length ? confirmAnswers.shift() : true; };
  const uiErro = (msg) => { dialogs.push({ erro: msg }); };
  const uiAviso = async (msg, o) => { dialogs.push({ aviso: msg, opts: o ?? null }); };

  const names = ['abrirMesa', 'u', 'avatarHTML', 'elementosCombate', 'modeloNaForma', 'modeloDaPeca', 'seletorFormaDaPecaHTML', 'MON', 'MON_LIST', 'cardCriaturaHTML', 'criaturaCompleta', 'estrelas', 'resumoDe', 'iniDeMonstro', 'imagemDe', 'alternarImagem', 'defesaOutraDe', 'defesaNaMesaDe', 'uiConfirmar', 'uiErro', 'uiAviso', 'document', 'window', 'setTimeout', 'clearTimeout'];
  const monList = Object.values(models).map((m) => ({ ...m, busca: `${m.nome} ${m.nomeIngles ?? ''}`.toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '') }));
  const factory = new AsyncFunction(...names, code);
  const page = await factory(
    async () => ({ sb, id: MESA, ehMestre: sc.master === true }),
    (p) => `/centelha/${p}`,
    () => '',
    () => ({ fraquezas: [], resistencias: [], imunidades: [] }),
    (m) => m,
    (c) => models[c?.monstro_id],
    () => '',
    models,
    monList,
    () => '',
    async () => null,
    () => '',
    () => ({ defesa: 10, ataque: '', arma: '', dano: '', velocidade: null, soak: { impacto: 0, corte: 0, perfuracao: 0 }, resistPerf: 0 }),
    () => 0,
    () => null,
    () => 1,
    () => null,
    () => null,
    uiConfirmar, uiErro, uiAviso, document, window, setTimeoutFake, clearTimeoutFake,
  );
  let threw = null;
  try { await page.main(); } catch (e) { threw = String(e?.message ?? e); }
  const settle = async () => { for (let i = 0; i < 20; i++) await new Promise((r) => setImmediate(r)); };
  await settle();

  const grid = () => { el('cri-grade').querySelectorAll('.cri-vis'); return parts.items; };
  const read = () => {
    const html = el('cri-grade').innerHTML;
    return {
      erro: html.includes('class="erro"') ? entities(/<p class="erro">([\s\S]*?)<\/p>/.exec(html)[1]) : null,
      vazio: page.lista().length === 0 && html.includes('class="vazio"') ? entities(/<p class="vazio">([\s\S]*?)<\/p>/.exec(html)[1]) : null,
      linhas: page.lista().map(pick),
    };
  };

  const open = read();
  const actions = [];
  const VARIANT = { apelido: 'cv-apelido', grupo: 'cv-grupo', pv: 'cv-pv', defesa: 'cv-def', velocidade: 'cv-vel', ataque: 'cv-atq', dano: 'cv-dano', absI: 'cv-abs-i', absC: 'cv-abs-c', absP: 'cv-abs-p', notas: 'cv-notas' };
  const variantNow = () => Object.fromEntries(Object.entries(VARIANT).map(([k, id]) => [k, el(id).value]));
  for (const a of sc.actions ?? []) {
    const mark = dialogs.length;
    const log = { delays: [], variante: null };
    let thrown = null;
    try {
      if (a.do === 'buscar') {
        el('cri-busca').value = a.q;
        el('cri-busca').handlers.input();
        const items = el('cri-result').querySelectorAll('li[data-mon]');
        log.resultados = items.map((i) => i.dataset.mon);
        if (a.i !== undefined) await items[a.i].handlers.click();
      } else if (a.do === 'nota') {
        const ta = grid().notas[a.i];
        ta.value = a.value;
        log.id = ta.dataset.cr;
        ta.handlers.input();
        while (pending.length) { const t = pending.shift(); log.delays.push(t.ms); await t.fn(); await settle(); }
      } else if (a.do === 'liberar') { log.id = grid().vis[a.i].dataset.cr; await grid().vis[a.i].handlers.click(); }
      else if (a.do === 'remover') { log.id = grid().rm[a.i].dataset.cr; await grid().rm[a.i].handlers.click(); }
      else if (a.do === 'variante') {
        log.id = grid().edit[a.i].dataset.cr;
        await grid().edit[a.i].handlers.click();
        for (const [k, v] of Object.entries(a.campos ?? {})) el(VARIANT[k]).value = v;
        log.aberta = variantNow();
        await el('cv-salvar').onclick();
        log.variante = log.aberta;
      } else if (a.do === 'variante-limpar') {
        log.id = grid().edit[a.i].dataset.cr;
        await grid().edit[a.i].handlers.click();
        await el('cv-limpar').onclick();
      } else throw new Error(`ação ${a.do}`);
    } catch (e) { thrown = String(e?.message ?? e); }
    await settle();
    actions.push({ do: a.do, dialogos: dialogs.slice(mark), log, ...read(), thrown });
  }
  return { requests, open, actions, threw };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };
const created = { status: 201, text: '' };
const done = { status: 204, text: '' };

const row = (n, extra = {}) => ({ id: C(n), mesa_id: MESA, monstro_id: `goblin-${n}`, notas: '', apelido: '', dados: {}, grupo: '', visivel_jogadores: false, ordem: n, criado_em: '2026-12-01T00:00:00Z', ...extra });
const model = (n, extra = {}) => ({ id: `goblin-${n}`, nome: `Goblin ${n}`, nomeIngles: `Goblin ${n}`, categoria: 'humanoide', ameaca: 2, imagens: [], formaPrincipal: { id: 'base' }, combate: { pv: 10, defesa: 12, ataques: [{ speed: 3, pool: '3d6', dano: '1d6+1' }], absorcao: { impacto: 1, corte: 1, perfuracao: 0 } }, ...extra });
const MODELS = Object.fromEntries([1, 2, 3].map((n) => [`goblin-${n}`, model(n)]));

export async function buildCreaturesPageCases({ srcDir, postgrest, transform }) {
  const code = await pageScript(srcDir, transform);
  const env = { PostgrestClient: postgrest.PostgrestClient, code };
  const cases = [];
  const add = async (name, sc) => cases.push({ name, scenario: sc, out: await runScenario(env, sc) });
  const m = (rows, extra = {}) => ({ master: true, models: MODELS, responses: { lista: ok(rows), ...extra.responses }, actions: extra.actions, confirm: extra.confirm });
  const p = (rows, extra = {}) => ({ master: false, models: MODELS, responses: { visao: ok(rows), ...extra.responses }, actions: extra.actions });

  // ---- a leitura
  await add('lista/mestre-vazia', m([]));
  await add('lista/jogador-vazia', p([]));
  await add('lista/mestre-tres', m([row(1), row(2, { visivel_jogadores: true, apelido: 'Chefe', grupo: 'Emboscada', notas: 'n' }), row(3, { dados: { pv: 20, soak: { corte: 3 } } })]));
  await add('lista/mestre-campos-nulos', m([{ id: C(1), monstro_id: 'goblin-1', notas: null, apelido: null, dados: null, grupo: null, visivel_jogadores: null }]));
  await add('lista/mestre-campos-ausentes', m([{ id: C(1) }]));
  await add('lista/mestre-fora-do-bestiario', m([row(1, { monstro_id: 'inexistente' })]));
  await add('lista/jogador-liberadas', p([row(1, { visivel_jogadores: true }), row(2, { visivel_jogadores: true, apelido: 'Chefe' })]));
  await add('lista/jogador-sem-notas', p([{ id: C(1), mesa_id: MESA, monstro_id: 'goblin-1', apelido: '', dados: {}, grupo: '', visivel_jogadores: true }]));
  await add('lista/mestre-erro-500', { master: true, models: MODELS, responses: { lista: down } });
  await add('lista/mestre-erro-rls', { master: true, models: MODELS, responses: { lista: pgErr(403, '42501', 'permission denied for table mesa_criaturas') } });
  await add('lista/mestre-erro-rede', { master: true, models: MODELS, responses: { lista: net } });
  await add('lista/mestre-erro-html', { master: true, models: MODELS, responses: { lista: pgErr(400, '22P02', '<b>&"x"</b>') } });
  await add('lista/jogador-erro-500', { master: false, models: MODELS, responses: { visao: down } });
  await add('lista/jogador-erro-rede', { master: false, models: MODELS, responses: { visao: net } });
  await add('lista/jogador-erro-rls', { master: false, models: MODELS, responses: { visao: pgErr(403, '42501', 'permission denied for view criatura_visao') } });
  await add('lista/jogador-sem-a-view', { master: false, models: MODELS, responses: { visao: pgErr(404, '42P01', 'relation "public.criatura_visao" does not exist'), lista: ok([row(1, { visivel_jogadores: true })]) } });
  await add('lista/jogador-sem-a-view-cache', { master: false, models: MODELS, responses: { visao: pgErr(404, 'PGRST205', "Could not find the table 'public.criatura_visao' in the schema cache"), lista: ok([row(1)]) } });
  await add('lista/jogador-sem-a-view-e-a-tabela-falha', { master: false, models: MODELS, responses: { visao: pgErr(404, '42P01', 'relation "public.criatura_visao" does not exist'), lista: down } });
  await add('lista/jogador-erro-sem-relacao', { master: false, models: MODELS, responses: { visao: pgErr(400, 'X', 'JWT expired'), lista: ok([row(1)]) } });
  await add('lista/jogador-erro-visivel-jogadores', { master: false, models: MODELS, responses: { visao: pgErr(400, '42703', 'column visivel_jogadores does not exist'), lista: ok([row(1)]) } });
  await add('lista/jogador-erro-combate_visao', { master: false, models: MODELS, responses: { visao: pgErr(400, 'X', 'falha em combate_visao agora'), lista: ok([row(1)]) } });
  await add('lista/jogador-erro-mapa_visao', { master: false, models: MODELS, responses: { visao: pgErr(400, 'X', 'falha em mapa_visao agora'), lista: ok([row(1)]) } });
  await add('lista/jogador-erro-grupo_fisico', { master: false, models: MODELS, responses: { visao: pgErr(400, 'X', 'falha em grupo_fisico agora'), lista: ok([row(1)]) } });
  await add('lista/jogador-erro-revelar', { master: false, models: MODELS, responses: { visao: pgErr(400, 'X', 'falha em revelar agora'), lista: ok([row(1)]) } });
  await add('lista/jogador-erro-visivel_jogadores', { master: false, models: MODELS, responses: { visao: pgErr(400, 'X', 'falha em visivel_jogadores agora'), lista: ok([row(1)]) } });
  await add('lista/jogador-erro-maiusculas', { master: false, models: MODELS, responses: { visao: pgErr(400, 'X', 'CRIATURA_VISAO falhou'), lista: ok([row(1)]) } });

  // ---- adicionar
  const found = (extra = {}) => m([], { responses: { insere: created, lista: [ok([]), ok([row(1)])], ...extra } });
  await add('adicionar/ok', { ...found(), actions: [{ do: 'buscar', q: 'goblin 1', i: 0 }] });
  await add('adicionar/sem-acento', { ...found(), models: { ...MODELS, 'dragao-1': model(9, { id: 'dragao-1', nome: 'Dragão', nomeIngles: 'Dragon' }) }, actions: [{ do: 'buscar', q: 'dragao', i: 0 }] });
  await add('adicionar/busca-curta', { ...found(), actions: [{ do: 'buscar', q: 'g' }] });
  await add('adicionar/nada-encontrado', { ...found(), actions: [{ do: 'buscar', q: 'zzzz' }] });
  await add('adicionar/duplicado', { ...found({ insere: pgErr(409, '23505', 'duplicate key value violates unique constraint "mesa_criaturas_pkey"') }), actions: [{ do: 'buscar', q: 'goblin 1', i: 0 }] });
  await add('adicionar/unico-maiusculo', { ...found({ insere: pgErr(409, '23505', 'UNIQUE VIOLATION') }), actions: [{ do: 'buscar', q: 'goblin 1', i: 0 }] });
  await add('adicionar/recusado', { ...found({ insere: pgErr(403, '42501', 'new row violates row-level security policy for table "mesa_criaturas"') }), actions: [{ do: 'buscar', q: 'goblin 1', i: 0 }] });
  await add('adicionar/rede', { ...found({ insere: net }), actions: [{ do: 'buscar', q: 'goblin 1', i: 0 }] });
  await add('adicionar/500', { ...found({ insere: down }), actions: [{ do: 'buscar', q: 'goblin 1', i: 0 }] });

  // ---- anotar
  const withRows = (extra = {}) => m([row(1), row(2)], { responses: { atualiza: done, ...extra } });
  await add('notas/ok', { ...withRows(), actions: [{ do: 'nota', i: 0, value: 'Ele foge pela janela.' }] });
  await add('notas/vazia', { ...withRows(), actions: [{ do: 'nota', i: 1, value: '' }] });
  await add('notas/texto-estranho', { ...withRows(), actions: [{ do: 'nota', i: 0, value: ' "a" & <b>\nç ã 日本 ' }] });
  await add('notas/recusada', { ...withRows({ atualiza: pgErr(403, '42501', 'x') }), actions: [{ do: 'nota', i: 0, value: 'x' }] });
  await add('notas/rede', { ...withRows({ atualiza: net }), actions: [{ do: 'nota', i: 0, value: 'x' }] });

  // ---- liberar
  await add('liberar/libera', { ...withRows({ lista: [ok([row(1), row(2)]), ok([row(1, { visivel_jogadores: true }), row(2)])] }), actions: [{ do: 'liberar', i: 0 }] });
  await add('liberar/esconde', { ...m([row(1, { visivel_jogadores: true })], { responses: { atualiza: done, lista: [ok([row(1, { visivel_jogadores: true })]), ok([row(1)])] } }), actions: [{ do: 'liberar', i: 0 }] });
  await add('liberar/nulo-vira-liberado', { ...m([row(1, { visivel_jogadores: null })], { responses: { atualiza: done } }), actions: [{ do: 'liberar', i: 0 }] });
  await add('liberar/sem-a-migracao', { ...withRows({ atualiza: pgErr(400, '42703', 'column "visivel_jogadores" of relation "mesa_criaturas" does not exist') }), actions: [{ do: 'liberar', i: 0 }] });
  await add('liberar/schema-cache', { ...withRows({ atualiza: pgErr(400, 'PGRST204', "Could not find the 'visivel_jogadores' column of 'mesa_criaturas' in the schema cache") }), actions: [{ do: 'liberar', i: 0 }] });
  await add('liberar/recusado', { ...withRows({ atualiza: pgErr(403, '42501', 'permission denied for table mesa_criaturas') }), actions: [{ do: 'liberar', i: 0 }] });
  await add('liberar/rede', { ...withRows({ atualiza: net }), actions: [{ do: 'liberar', i: 0 }] });
  await add('liberar/500', { ...withRows({ atualiza: down }), actions: [{ do: 'liberar', i: 0 }] });

  // ---- remover
  await add('remover/confirma', { ...m([row(1), row(2)], { responses: { apaga: done, lista: [ok([row(1), row(2)]), ok([row(2)])] } }), actions: [{ do: 'remover', i: 0 }] });
  await add('remover/desiste', { ...m([row(1)], { confirm: [false], responses: { apaga: done } }), actions: [{ do: 'remover', i: 0 }] });
  await add('remover/fora-do-bestiario', { ...m([row(1, { monstro_id: 'inexistente' })], { responses: { apaga: done, lista: [ok([row(1, { monstro_id: 'inexistente' })]), ok([])] } }), actions: [{ do: 'remover', i: 0 }] });
  await add('remover/recusado', { ...m([row(1)], { responses: { apaga: pgErr(403, '42501', 'x') } }), actions: [{ do: 'remover', i: 0 }] });
  await add('remover/rede', { ...m([row(1)], { responses: { apaga: net } }), actions: [{ do: 'remover', i: 0 }] });

  // ---- a variante
  const v = (campos, extra = {}) => ({ ...m([row(1), row(2, { apelido: 'Chefe', grupo: 'G', dados: { pv: 30, ataque: '4d6', soak: { corte: 5 } }, notas: 'nota' })], { responses: { atualiza: done, ...extra.responses } }), actions: [{ do: 'variante', i: extra.i ?? 0, campos }] });
  await add('variante/so-apelido', v({ apelido: '  Chefe dos goblins  ' }));
  await add('variante/grupo', v({ grupo: ' Emboscada ' }));
  await add('variante/numeros', v({ pv: '25', defesa: '14', velocidade: '4' }));
  await add('variante/numeros-em-texto', v({ pv: ' 15 pontos ', defesa: 'abc', velocidade: '-2', absI: '1e3' }));
  await add('variante/ataque-e-dano', v({ ataque: '  5d6 ', dano: ' 2d6+3 ' }));
  await add('variante/absorcao-uma', v({ absC: '4' }));
  await add('variante/absorcao-tres', v({ absI: '2', absC: '3', absP: '1' }));
  await add('variante/absorcao-zero', v({ absP: '0' }));
  await add('variante/absorcao-invalida', v({ absC: 'x' }));
  await add('variante/notas', v({ notas: ' anotação \nem duas linhas ' }));
  await add('variante/nada', v({}));
  await add('variante/ja-tinha-dados', v({ pv: '31' }, { i: 1 }));
  await add('variante/limpar-campos', v({ apelido: '', grupo: '', pv: '', ataque: '', notas: '' }, { i: 1 }));
  await add('variante/sem-a-migracao', v({ apelido: 'x' }, { responses: { atualiza: pgErr(400, '42703', 'column mesa_criaturas.apelido does not exist') } }));
  await add('variante/relacao-inexistente', v({ apelido: 'x' }, { responses: { atualiza: pgErr(404, '42P01', 'relation "mesa_criaturas" does not exist') } }));
  await add('variante/recusada', v({ apelido: 'x' }, { responses: { atualiza: pgErr(403, '42501', 'permission denied for table mesa_criaturas') } }));
  await add('variante/rede', v({ apelido: 'x' }, { responses: { atualiza: net } }));
  await add('variante/500', v({ apelido: 'x' }, { responses: { atualiza: down } }));
  await add('variante/limpar', { ...m([row(1, { apelido: 'Chefe', dados: { pv: 5 }, grupo: 'G' })], { responses: { atualiza: done, lista: [ok([row(1, { apelido: 'Chefe', dados: { pv: 5 }, grupo: 'G' })]), ok([row(1)])] } }), actions: [{ do: 'variante-limpar', i: 0 }] });
  await add('variante/limpar-desiste', { ...m([row(1, { apelido: 'Chefe' })], { confirm: [false], responses: { atualiza: done } }), actions: [{ do: 'variante-limpar', i: 0 }] });
  await add('variante/limpar-recusado', { ...m([row(1, { apelido: 'Chefe' })], { responses: { atualiza: pgErr(403, '42501', 'x') } }), actions: [{ do: 'variante-limpar', i: 0 }] });

  return { cases, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, mesa: MESA };
}
