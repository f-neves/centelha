// diary-page.mjs · o Diário da mesa (src/pages/mesa/diario.astro) na referência de paridade: o que ele pede ao
// Supabase, o que escreve a cada edição e o que mostra a cada resposta.
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA a parte `<script>`
// do `diario.astro`, tira os `import` e o `main();` do fim, e a EXECUTA de verdade (`main`, `carregarSessoes`,
// `carregarNotas`, os ouvintes de cada cartão) num documento de mentira, contra o `@supabase/postgrest-js` real
// com o `fetch` trocado por um que responde o que o cenário manda e anota o pedido. As funções do `mesa-core.ts`
// que a página usa (`esc`, `bancoAntigo`, `avisoMigracao`, `autoSalvar` e o `debounce` dela) também são CORTADAS
// do arquivo da fonte e executadas, e o relógio da página é um relógio de mentira (os `setTimeout` do
// `autoSalvar` rodam quando o cenário manda). Saem, por cenário:
//
//   requests   o que a página pediu, por rota: as sessões, o número novo, o insert, o update e o delete de cada
//              tabela (método, endereço, cabeçalhos e corpo);
//   facts      o que cada lista mostra, lido do HTML (já sem as entidades): os cartões do mestre, os do jogador,
//              o vazio, o erro, o aviso de migração;
//   actions    por ação: os diálogos (`uiConfirmar`, `uiErro`), os atrasos dos `setTimeout`, o texto do "Salvo".
//
// O que a página tem de DOM (o estilo, as abas do `MesaCab`) não entra: a ilha é de quem desenha a tela.

import fs from 'node:fs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const FILE = 'src/pages/mesa/diario.astro';
const CORE = 'src/lib/mesa-core.ts';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const MESA = '00000000-0000-4000-8000-0000000000a1';
const S = (n) => `00000000-0000-4000-8000-0000000000c${n}`;
const N = (n) => `00000000-0000-4000-8000-0000000000d${n}`;
const NOW = Date.parse('2026-12-09T23:30:00Z');

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

/** As `count` linhas a partir da âncora (que aparece uma vez só), conferindo o fim: a fonte mudou, para. */
function cut(srcDir, rel, anchor, count, mustEndWith) {
  const lines = fs.readFileSync(`${srcDir}/${rel}`, 'utf8').split('\n');
  const hits = lines.map((l, i) => (l.includes(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${rel}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  const code = lines.slice(hits[0], hits[0] + count).join('\n');
  if (!code.trimEnd().endsWith(mustEndWith)) throw new Error(`${rel}:${hits[0] + 1}: o trecho não termina em ${mustEndWith}, a fonte mudou:\n${code}`);
  return code.replace(/^export /, '');
}

/** O `<script>` da página e os trechos do `mesa-core.ts`, em JavaScript, prontos para rodar. */
async function pageScript(srcDir, transform) {
  const text = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8');
  const open = text.indexOf('<script>');
  const close = text.indexOf('</script>', open);
  if (open < 0 || close < 0) throw new Error(`${FILE}: não achei o <script>`);
  let code = text.slice(open + '<script>'.length, close);
  const squeezed = code.replace(/\s+/g, ' ');
  // as chamadas continuam como o gerador as conhece
  const guards = [
    ".from('mesa_sessoes').select('numero').eq('mesa_id', ID) .order('numero', { ascending: false }).limit(1)",
    ".from('mesa_sessoes').insert({ mesa_id: ID, numero, titulo: '', data: hoje })",
    ".from('mesa_sessoes').select('*').eq('mesa_id', ID) .order('numero', { ascending: false })",
    ".from('mesa_notas').select('*').eq('mesa_id', ID) .order('ordem', { ascending: true }).order('criado_em', { ascending: true })",
    ".from('mesa_notas').insert({ mesa_id: ID, titulo: 'Nova nota', corpo: '', visivel_jogadores: false })",
    "const valor = k === 'xp' ? (parseInt(v, 10) || 0) : (k === 'data' ? (v || null) : v);",
    "await SB.from('mesa_sessoes').update({ [k]: valor }).eq('id', sid);",
    "await SB.from('mesa_sessoes').update({ visivel_jogadores: on }).eq('id', sid);",
    "await SB.from('mesa_sessoes').delete().eq('id', sid);",
    "await SB.from('mesa_notas').update({ [campo.dataset.k!]: v }).eq('id', nid);",
    "await SB.from('mesa_notas').update({ visivel_jogadores: on }).eq('id', nid);",
    "await SB.from('mesa_notas').delete().eq('id', nid);",
    "if (error) return uiErro('Erro: ' + error.message);",
    "avisoMigracao(box, 'O diário de sessões')",
    "autoSalvar(campo, async (v) => {",
    "'Excluir esta sessão do diário?', { titulo: 'Excluir sessão', ok: 'Excluir', perigo: true }",
    "'Excluir esta nota?', { titulo: 'Excluir nota', ok: 'Excluir', perigo: true }",
    "const ctx = await abrirMesa('diario');",
  ];
  for (const g of guards) if (!squeezed.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);
  code = code.replace(/^\s*import .*$/gm, '');
  if (!/\n\s*main\(\);\s*$/.test(code)) throw new Error(`${FILE}: o <script> não termina em main();`);
  code = code.replace(/\n\s*main\(\);\s*$/, '\n');
  const core = [
    cut(srcDir, CORE, 'export const esc = (s: unknown) =>', 2, '[c]!));'),
    cut(srcDir, CORE, 'export function debounce<T extends', 4, '}'),
    cut(srcDir, CORE, 'export function autoSalvar(', 14, '}'),
    cut(srcDir, CORE, 'export const bancoAntigo = (e: any) =>', 2, '.test(e.message || \'\');'),
    cut(srcDir, CORE, 'export function avisoMigracao(alvo: HTMLElement, oque: string) {', 4, '}'),
  ].join('\n');
  return (await transform(`${core}\n${code}`, { loader: 'ts', target: 'es2022' })).code;
}

// ---------------------------------------------------------------- o documento de mentira

class El {
  constructor(id) {
    this.id = id;
    this.innerHTML = '';
    this.textContent = '';
    this.hidden = false;
    this.value = '';
    this.checked = false;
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
}

const entities = (s) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
const strip = (s) => entities(s.replace(/<[^>]+>/g, ''));
const attr = (html, name) => { const m = new RegExp(`${name}="([^"]*)"`).exec(html); return m ? entities(m[1]) : null; };

/** O cartão que o HTML escrito pela página tem, com o que a página procura dentro dele. */
function makeCard(html, kind) {
  const card = new El('card');
  const idKey = kind === 'ss' ? 'ss' : 'nt';
  card.dataset[idKey] = attr(html.slice(0, html.indexOf('>')), `data-${idKey}`);
  card.classes = new Set((/class="([^"]*)"/.exec(html)[1]).split(/\s+/).filter(Boolean));
  const parts = {};
  parts[`.${kind}-salvo`] = new El(`${kind}-salvo`);
  parts[`.${kind}-vis`] = new El(`${kind}-vis`);
  parts[`.${kind}-rm`] = new El(`${kind}-rm`);
  const fields = [...html.matchAll(/data-k="([a-z]+)"/g)].map((m) => { const f = new El(m[1]); f.dataset.k = m[1]; return f; });
  card.querySelector = (sel) => { if (!(sel in parts)) throw new Error(`seletor que o gerador não conhece: ${sel}`); return parts[sel]; };
  card.querySelectorAll = (sel) => { if (sel !== '[data-k]') throw new Error(`seletor que o gerador não conhece: ${sel}`); return fields; };
  card.fields = Object.fromEntries(fields.map((f) => [f.dataset.k, f]));
  card.parts = parts;
  return card;
}

function makeBox(id, kind) {
  const box = new El(id);
  box.cards = [];
  box.querySelectorAll = (sel) => {
    if (sel !== `.${kind}-card`) throw new Error(`seletor que o gerador não conhece: ${sel}`);
    const open = kind === 'ss' ? '<article class="ss-card' : '<div class="nt-card';
    // o jogador também tem cartões, sem `data-*`, e a página não os procura
    box.cards = box.innerHTML.split(open).slice(1).map((b) => makeCard(open + b, kind)).filter((c) => c.dataset[kind] !== null);
    return box.cards;
  };
  return box;
}

const textOf = (html, re) => { const m = re.exec(html); return m ? strip(m[1]) : null; };

/** Os cartões e os textos que o HTML da lista mostra. */
function factsOf(html, kind) {
  if (html.includes('class="aviso"')) return { migracao: strip(/<strong>([\s\S]*?) ainda não existe no banco\.<\/strong>/.exec(html)[1]) };
  if (html.includes('class="erro"')) return { erro: strip(html) };
  if (html.includes('class="vazio"')) return { vazio: strip(html) };
  const open = kind === 'ss' ? '<article class="ss-card' : '<div class="nt-card';
  const blocks = html.split(open).slice(1).map((b) => open + b);
  if (kind === 'ss') {
    if (blocks[0].includes('data-ss=')) {
      return {
        mestre: blocks.map((b) => ({
          id: attr(b, 'data-ss'),
          privada: /class="ss-card [^"]*privada/.test(b),
          numero: textOf(b, /<span class="ss-n">([\s\S]*?)<\/span>/),
          titulo: attr(/<input class="ss-tit"[^>]*>/.exec(b)[0], 'value'),
          data: attr(/<input type="date"[^>]*>/.exec(b)[0], 'value'),
          xp: attr(/<input type="number"[^>]*>/.exec(b)[0], 'value'),
          resumo: entities(/<textarea data-k="resumo"[^>]*>([\s\S]*?)<\/textarea>/.exec(b)[1]),
          notas: entities(/<textarea data-k="notas"[^>]*>([\s\S]*?)<\/textarea>/.exec(b)[1]),
          ganchos: entities(/<textarea data-k="ganchos"[^>]*>([\s\S]*?)<\/textarea>/.exec(b)[1]),
          publicada: /class="ss-vis" checked/.test(b),
        })),
      };
    }
    return {
      jogador: blocks.map((b) => {
        const h3 = /<h3>([\s\S]*?)<\/h3>/.exec(b)[1];
        const small = /<small class="muted">([\s\S]*?)<\/small>/.exec(h3);
        const head = h3.replace(/<small class="muted">[\s\S]*?<\/small>/, '');
        if (!head.endsWith(' ')) throw new Error(`o título da sessão não termina em espaço: ${JSON.stringify(head)}`);
        const paragraphs = [...b.matchAll(/<p([^>]*)>([\s\S]*?)<\/p>/g)];
        const xp = paragraphs.find((p) => p[1].includes('margin-top'));
        return {
          titulo: entities(head.slice(0, -1)),
          data: small ? strip(small[1]) : null,
          resumo: strip(paragraphs[0][2]),
          xp: xp ? strip(xp[2]) : null,
        };
      }),
    };
  }
  if (blocks[0].includes('data-nt=')) {
    return {
      mestre: blocks.map((b) => ({
        id: attr(b, 'data-nt'),
        privada: /class="nt-card [^"]*privada/.test(b),
        titulo: attr(/<input class="nt-tit"[^>]*>/.exec(b)[0], 'value'),
        corpo: entities(/<textarea class="nt-txt"[^>]*>([\s\S]*?)<\/textarea>/.exec(b)[1]),
        compartilhada: /class="nt-vis" checked/.test(b),
      })),
    };
  }
  return {
    jogador: blocks.map((b) => ({
      titulo: textOf(b, /<h3[^>]*>([\s\S]*?)<\/h3>/),
      corpo: textOf(b, /<p[^>]*>([\s\S]*?)<\/p>/),
    })),
  };
}

const ROUTES = [
  ['ss-ultimo', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_sessoes?select=numero')],
  ['ss-lista', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_sessoes?')],
  ['ss-insert', (m, u) => m === 'POST' && u.includes('/rest/v1/mesa_sessoes')],
  ['ss-update', (m, u) => m === 'PATCH' && u.includes('/rest/v1/mesa_sessoes')],
  ['ss-delete', (m, u) => m === 'DELETE' && u.includes('/rest/v1/mesa_sessoes')],
  ['nt-lista', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_notas?')],
  ['nt-insert', (m, u) => m === 'POST' && u.includes('/rest/v1/mesa_notas')],
  ['nt-update', (m, u) => m === 'PATCH' && u.includes('/rest/v1/mesa_notas')],
  ['nt-delete', (m, u) => m === 'DELETE' && u.includes('/rest/v1/mesa_notas')],
];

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
    const r = (queues[route] ?? []).length > 1 ? queues[route].shift() : (queues[route] ?? [])[0] ?? { status: 599, json: { message: 'resposta que o cenário não deu' } };
    if (r.network) throw new TypeError('Failed to fetch');
    const body = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : body, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const sb = { from: (t) => pg.from(t) };

  const els = new Map();
  const el = (id) => {
    if (!els.has(id)) els.set(id, id === 'ss-lista' ? makeBox(id, 'ss') : id === 'nt-lista' ? makeBox(id, 'nt') : new El(id));
    return els.get(id);
  };
  const document = { getElementById: el };

  // o relógio de mentira: os `setTimeout` ficam na fila e rodam quando o cenário manda
  let pending = [];
  const delays = [];
  const setTimeoutFake = (fn, ms) => { const t = { fn, ms }; pending.push(t); return t; };
  const clearTimeoutFake = (t) => { pending = pending.filter((p) => p !== t); };
  const FakeDate = class extends Date { constructor(...a) { if (a.length) super(...a); else super(NOW); } };

  const dialogs = [];
  const uiErro = (msg) => { dialogs.push({ erro: msg }); };
  const uiConfirmar = async (text, opts) => { dialogs.push({ confirmar: text, opts }); return sc.confirm ?? true; };
  const opened = [];
  const abrirMesa = async (aba) => { opened.push(aba); return { sb, id: MESA, ehMestre: sc.master === true }; };

  const factory = new AsyncFunction('abrirMesa', 'uiConfirmar', 'uiErro', 'document', 'setTimeout', 'clearTimeout', 'Date', code + '\nreturn { main, novaSessao, novaNota };');
  const page = await factory(abrirMesa, uiConfirmar, uiErro, document, setTimeoutFake, clearTimeoutFake, FakeDate);
  let threw = null;
  try { await page.main(); } catch (e) { threw = String(e?.message ?? e); }

  const settle = async () => { for (let i = 0; i < 20; i++) await new Promise((r) => setImmediate(r)); };
  await settle();
  const runTimers = async (log) => {
    while (pending.length) {
      const t = pending.shift();
      delays.push(t.ms);
      await t.fn();
      await settle();
      log?.push(t.ms);
    }
  };

  const actions = [];
  const box = (kind) => el(kind === 'ss' ? 'ss-lista' : 'nt-lista');
  for (const a of sc.actions ?? []) {
    const before = dialogs.length;
    const log = { delays: [], salvo: [] };
    let thrown = null;
    try {
      if (a.do === 'nova') await el(`${a.kind}-nova`).handlers.click();
      else {
        const card = box(a.kind).cards[a.card];
        if (a.do === 'campo') {
          const f = card.fields[a.key];
          f.value = a.value;
          f.handlers.input();
          const salvo = card.parts[`.${a.kind}-salvo`];
          // o 700 ms do debounce roda e escreve "Salvo"; o seguinte (1100 ms) apaga
          const first = pending.shift();
          log.delays.push(first.ms);
          await first.fn();
          await settle();
          log.salvo.push(salvo.textContent);
          while (pending.length) {
            const t = pending.shift();
            log.delays.push(t.ms);
            await t.fn();
            log.salvo.push(salvo.textContent);
          }
        } else if (a.do === 'publicar') {
          await card.parts[`.${a.kind}-vis`].handlers.change({ target: { checked: a.on } });
          log.privada = card.classes.has('privada');
        } else if (a.do === 'excluir') {
          await card.parts[`.${a.kind}-rm`].handlers.click();
        }
      }
    } catch (e) { thrown = String(e?.message ?? e); }
    await settle();
    await runTimers(null);
    actions.push({ do: a.do, kind: a.kind, dialogs: dialogs.slice(before), log, thrown });
  }
  return {
    requests,
    facts: { sessoes: els.has('ss-lista') ? factsOf(el('ss-lista').innerHTML, 'ss') : null, notas: els.has('nt-lista') ? factsOf(el('nt-lista').innerHTML, 'nt') : null },
    dica: el('ss-dica').hidden,
    botoes: { sessao: el('ss-acoes').innerHTML !== '', nota: el('nt-acoes').innerHTML !== '' },
    opened,
    actions,
    threw,
  };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };
const done = { status: 204, text: '' };

const ses = (n, extra = {}) => ({ id: S(n), mesa_id: MESA, numero: n, titulo: `Título ${n}`, data: '2026-12-0' + n, resumo: `Resumo ${n}`, notas: `Notas ${n}`, ganchos: `Ganchos ${n}`, xp: 10 * n, visivel_jogadores: n % 2 === 1, criado_em: '2026-12-01T00:00:00Z', ...extra });
const nota = (n, extra = {}) => ({ id: N(n), mesa_id: MESA, titulo: `Nota ${n}`, corpo: `Corpo ${n}`, visivel_jogadores: n % 2 === 1, ordem: n, criado_em: '2026-12-01T00:00:00Z', ...extra });

export async function buildDiaryPageCases({ srcDir, postgrest, transform }) {
  const code = await pageScript(srcDir, transform);
  const env = { PostgrestClient: postgrest.PostgrestClient, code };
  const cases = [];
  const add = async (name, sc) => cases.push({ name, scenario: sc, out: await runScenario(env, sc) });
  const both = (sessions, notes, extra = {}) => ({ master: extra.master ?? true, responses: { 'ss-lista': ok(sessions), 'nt-lista': ok(notes), ...extra.responses }, actions: extra.actions, confirm: extra.confirm });

  // ---- as sessões
  await add('sessoes/mestre-vazio', both([], []));
  await add('sessoes/jogador-vazio', both([], [], { master: false }));
  await add('sessoes/mestre-tres', both([ses(3), ses(2), ses(1)], []));
  await add('sessoes/mestre-campos-nulos', both([ses(1, { titulo: null, data: null, resumo: null, notas: null, ganchos: null, xp: null, visivel_jogadores: null })], []));
  await add('sessoes/mestre-campos-ausentes', both([{ id: S(1), numero: 1 }], []));
  await add('sessoes/mestre-html', both([ses(1, { titulo: '<b>"x" & y</b>', resumo: '<i>r</i> & "q"', notas: '</textarea><script>', ganchos: "a'b" })], []));
  await add('sessoes/jogador-completa', both([ses(2), ses(1)], [], { master: false }));
  await add('sessoes/jogador-sem-titulo-nem-data', both([ses(1, { titulo: '', data: null, xp: 0 })], [], { master: false }));
  await add('sessoes/jogador-sem-resumo', both([ses(1, { resumo: '' }), ses(2, { resumo: null }), ses(3, { resumo: ' ' })], [], { master: false }));
  await add('sessoes/jogador-xp', both([ses(1, { xp: 0 }), ses(2, { xp: null }), ses(3, { xp: 5 }), ses(4, { xp: -5 })], [], { master: false }));
  await add('sessoes/jogador-datas', both([ses(1, { data: '2026-12-09' }), ses(2, { data: '2028-02-29' }), ses(3, { data: '2026-02-29' }), ses(4, { data: 'abc' }), ses(5, { data: '2026-13-01' }), ses(6, { data: '' })], [], { master: false }));
  await add('sessoes/jogador-html', both([ses(1, { titulo: '<b>"x"</b>', resumo: 'a & <b>b</b>' })], [], { master: false }));
  await add('sessoes/jogador-numero-nulo', both([ses(1, { numero: null })], [], { master: false }));
  await add('sessoes/erro-500', { master: true, responses: { 'ss-lista': down, 'nt-lista': ok([]) } });
  await add('sessoes/erro-rls', { master: true, responses: { 'ss-lista': pgErr(403, '42501', 'permission denied for table mesa_sessoes'), 'nt-lista': ok([]) } });
  await add('sessoes/erro-rede', { master: true, responses: { 'ss-lista': net, 'nt-lista': ok([]) } });
  await add('sessoes/erro-html', { master: true, responses: { 'ss-lista': pgErr(400, '22P02', '<b>&"x"</b>'), 'nt-lista': ok([]) } });
  await add('sessoes/sem-a-tabela', { master: true, responses: { 'ss-lista': pgErr(404, '42P01', 'relation "public.mesa_sessoes" does not exist'), 'nt-lista': ok([]) } });
  await add('sessoes/sem-a-tabela-cache', { master: true, responses: { 'ss-lista': pgErr(404, 'PGRST205', "Could not find the table 'public.mesa_sessoes' in the schema cache"), 'nt-lista': ok([]) } });
  await add('sessoes/sem-a-coluna', { master: true, responses: { 'ss-lista': pgErr(400, '42703', 'column mesa_sessoes.ganchos does not exist'), 'nt-lista': ok([]) } });
  await add('sessoes/sem-coluna-de-outra-tabela', { master: true, responses: { 'ss-lista': pgErr(400, '42703', 'column x.y does not exist'), 'nt-lista': ok([]) } });
  await add('sessoes/erro-de-outra-tabela', { master: true, responses: { 'ss-lista': pgErr(400, 'X', 'falha em outra tabela ou condicoes'), 'nt-lista': ok([]) } });
  await add('sessoes/erro-quebra-de-linha', { master: true, responses: { 'ss-lista': pgErr(400, 'X', 'relation x\ndoes not exist'), 'nt-lista': ok([]) } });
  await add('sessoes/erro-maiusculas', { master: true, responses: { 'ss-lista': pgErr(400, 'X', 'COLUMN a DOES NOT EXIST'), 'nt-lista': ok([]) } });
  await add('sessoes/erro-mesa_relogios', { master: true, responses: { 'ss-lista': pgErr(400, 'X', 'falha em MESA_RELOGIOS agora'), 'nt-lista': ok([]) } });
  await add('sessoes/erro-condicoes', { master: true, responses: { 'ss-lista': pgErr(400, 'X', 'falha em condicoes agora'), 'nt-lista': ok([]) } });
  await add('sessoes/erro-sem-relacao', { master: true, responses: { 'ss-lista': pgErr(400, 'X', 'permission denied for table mesa_notas'), 'nt-lista': ok([]) } });

  // ---- as notas
  await add('notas/mestre-tres', both([], [nota(1), nota(2), nota(3)]));
  await add('notas/mestre-nulos', both([], [nota(1, { titulo: null, corpo: null, visivel_jogadores: null })]));
  await add('notas/mestre-html', both([], [nota(1, { titulo: '<b>"x"</b>', corpo: '</textarea> & <i>' })]));
  await add('notas/jogador-tres', both([], [nota(1), nota(2), nota(3)], { master: false }));
  await add('notas/jogador-sem-titulo', both([], [nota(1, { titulo: '' }), nota(2, { titulo: null }), nota(3, { titulo: ' ' })], { master: false }));
  await add('notas/jogador-sem-corpo', both([], [nota(1, { corpo: null }), nota(2, { corpo: '' })], { master: false }));
  await add('notas/jogador-html', both([], [nota(1, { titulo: '<u>t</u>', corpo: 'a & "b"' })], { master: false }));
  await add('notas/mestre-vazio', both([], []));
  await add('notas/jogador-vazio', both([], [], { master: false }));
  await add('notas/erro-500', { master: true, responses: { 'ss-lista': ok([]), 'nt-lista': down } });
  await add('notas/erro-rls', { master: true, responses: { 'ss-lista': ok([]), 'nt-lista': pgErr(403, '42501', 'permission denied for table mesa_notas') } });
  await add('notas/erro-rede', { master: true, responses: { 'ss-lista': ok([]), 'nt-lista': net } });
  await add('notas/erro-tabela-inexistente', { master: true, responses: { 'ss-lista': ok([]), 'nt-lista': pgErr(404, '42P01', 'relation "public.mesa_notas" does not exist') } });
  await add('notas/erro-html', { master: true, responses: { 'ss-lista': ok([]), 'nt-lista': pgErr(400, '22P02', '<b>&"x"</b>') } });
  await add('juntas/ambas-erro', { master: true, responses: { 'ss-lista': net, 'nt-lista': down } });

  // ---- sessão nova
  const ss1 = ok([ses(3), ses(2)]);
  await add('acao/sessao-nova', both([ses(3), ses(2)], [], { responses: { 'ss-ultimo': ok([{ numero: 3 }]), 'ss-insert': { status: 201, text: '' }, 'ss-lista': [ss1, ok([ses(4, { titulo: '', data: '2026-12-09' }), ses(3), ses(2)])] }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-primeira', both([], [], { responses: { 'ss-ultimo': ok([]), 'ss-insert': { status: 201, text: '' }, 'ss-lista': [ok([]), ok([ses(1, { titulo: '' })])] }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-numero-nulo', both([], [], { responses: { 'ss-ultimo': ok([{ numero: null }]), 'ss-insert': { status: 201, text: '' } }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-numero-zero', both([], [], { responses: { 'ss-ultimo': ok([{ numero: 0 }]), 'ss-insert': { status: 201, text: '' } }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-consulta-falha', both([], [], { responses: { 'ss-ultimo': down, 'ss-insert': { status: 201, text: '' } }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-consulta-rede', both([], [], { responses: { 'ss-ultimo': net, 'ss-insert': { status: 201, text: '' } }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-recusada', both([], [], { responses: { 'ss-ultimo': ok([{ numero: 2 }]), 'ss-insert': pgErr(403, '42501', 'new row violates row-level security policy for table "mesa_sessoes"') }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-duplicada', both([], [], { responses: { 'ss-ultimo': ok([{ numero: 2 }]), 'ss-insert': pgErr(409, '23505', 'duplicate key value violates unique constraint "mesa_sessoes_mesa_id_numero_key"') }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-rede', both([], [], { responses: { 'ss-ultimo': ok([{ numero: 2 }]), 'ss-insert': net }, actions: [{ do: 'nova', kind: 'ss' }] }));
  await add('acao/sessao-500', both([], [], { responses: { 'ss-ultimo': ok([{ numero: 2 }]), 'ss-insert': down }, actions: [{ do: 'nova', kind: 'ss' }] }));

  // ---- editar a sessão
  const sessionEdits = (edits) => both([ses(1), ses(2)], [], { responses: { 'ss-update': done }, actions: edits.map((e) => ({ do: 'campo', kind: 'ss', card: 0, ...e })) });
  await add('acao/sessao-titulo', sessionEdits([{ key: 'titulo', value: 'Nova entrada' }]));
  await add('acao/sessao-titulo-vazio', sessionEdits([{ key: 'titulo', value: '' }]));
  await add('acao/sessao-data', sessionEdits([{ key: 'data', value: '2026-12-31' }]));
  await add('acao/sessao-data-vazia', sessionEdits([{ key: 'data', value: '' }]));
  await add('acao/sessao-xp', sessionEdits([{ key: 'xp', value: '25' }]));
  await add('acao/sessao-xp-texto', sessionEdits([{ key: 'xp', value: 'abc' }, { key: 'xp', value: ' 15 pontos' }, { key: 'xp', value: '-5' }, { key: 'xp', value: '' }, { key: 'xp', value: '1e3' }, { key: 'xp', value: '+7' }, { key: 'xp', value: '12.9' }, { key: 'xp', value: ' 9' }]));
  await add('acao/sessao-resumo', sessionEdits([{ key: 'resumo', value: 'O grupo "chegou" & <rezou>\nlinha 2' }]));
  await add('acao/sessao-notas', sessionEdits([{ key: 'notas', value: ' com bordas ' }]));
  await add('acao/sessao-ganchos', sessionEdits([{ key: 'ganchos', value: 'ç ã é 日本' }]));
  await add('acao/sessao-segundo-cartao', both([ses(1), ses(2)], [], { responses: { 'ss-update': done }, actions: [{ do: 'campo', kind: 'ss', card: 1, key: 'resumo', value: 'no segundo' }] }));
  await add('acao/sessao-edicao-recusada', both([ses(1)], [], { responses: { 'ss-update': pgErr(403, '42501', 'permission denied for table mesa_sessoes') }, actions: [{ do: 'campo', kind: 'ss', card: 0, key: 'titulo', value: 'x' }] }));
  await add('acao/sessao-edicao-rede', both([ses(1)], [], { responses: { 'ss-update': net }, actions: [{ do: 'campo', kind: 'ss', card: 0, key: 'titulo', value: 'x' }] }));
  await add('acao/sessao-publicar', both([ses(2), ses(1)], [], { responses: { 'ss-update': done }, actions: [{ do: 'publicar', kind: 'ss', card: 0, on: true }, { do: 'publicar', kind: 'ss', card: 1, on: false }] }));
  await add('acao/sessao-publicar-recusado', both([ses(2)], [], { responses: { 'ss-update': pgErr(403, '42501', 'x') }, actions: [{ do: 'publicar', kind: 'ss', card: 0, on: true }] }));

  // ---- excluir a sessão
  await add('acao/sessao-excluir-confirma', both([ses(2), ses(1)], [], { responses: { 'ss-delete': done, 'ss-lista': [ok([ses(2), ses(1)]), ok([ses(2)])] }, actions: [{ do: 'excluir', kind: 'ss', card: 1 }] }));
  await add('acao/sessao-excluir-desiste', both([ses(2), ses(1)], [], { confirm: false, responses: { 'ss-delete': done }, actions: [{ do: 'excluir', kind: 'ss', card: 1 }] }));
  await add('acao/sessao-excluir-recusado', both([ses(1)], [], { responses: { 'ss-delete': pgErr(403, '42501', 'x'), 'ss-lista': [ok([ses(1)]), ok([ses(1)])] }, actions: [{ do: 'excluir', kind: 'ss', card: 0 }] }));
  await add('acao/sessao-excluir-rede', both([ses(1)], [], { responses: { 'ss-delete': net }, actions: [{ do: 'excluir', kind: 'ss', card: 0 }] }));

  // ---- as notas
  await add('acao/nota-nova', both([], [nota(1)], { responses: { 'nt-insert': { status: 201, text: '' }, 'nt-lista': [ok([nota(1)]), ok([nota(1), nota(2, { titulo: 'Nova nota', corpo: '', visivel_jogadores: false })])] }, actions: [{ do: 'nova', kind: 'nt' }] }));
  await add('acao/nota-recusada', both([], [], { responses: { 'nt-insert': pgErr(403, '42501', 'new row violates row-level security policy for table "mesa_notas"') }, actions: [{ do: 'nova', kind: 'nt' }] }));
  await add('acao/nota-rede', both([], [], { responses: { 'nt-insert': net }, actions: [{ do: 'nova', kind: 'nt' }] }));
  await add('acao/nota-500', both([], [], { responses: { 'nt-insert': down }, actions: [{ do: 'nova', kind: 'nt' }] }));
  const noteEdits = (edits) => both([], [nota(1), nota(2)], { responses: { 'nt-update': done }, actions: edits.map((e) => ({ do: 'campo', kind: 'nt', card: 0, ...e })) });
  await add('acao/nota-titulo', noteEdits([{ key: 'titulo', value: 'Taberna do Javali' }]));
  await add('acao/nota-corpo', noteEdits([{ key: 'corpo', value: 'Linha 1\nLinha "2" & <3>' }]));
  await add('acao/nota-vazia', noteEdits([{ key: 'titulo', value: '' }, { key: 'corpo', value: '' }]));
  await add('acao/nota-segundo-cartao', both([], [nota(1), nota(2)], { responses: { 'nt-update': done }, actions: [{ do: 'campo', kind: 'nt', card: 1, key: 'corpo', value: 'y' }] }));
  await add('acao/nota-edicao-recusada', both([], [nota(1)], { responses: { 'nt-update': pgErr(403, '42501', 'x') }, actions: [{ do: 'campo', kind: 'nt', card: 0, key: 'titulo', value: 'x' }] }));
  await add('acao/nota-compartilhar', both([], [nota(2), nota(1)], { responses: { 'nt-update': done }, actions: [{ do: 'publicar', kind: 'nt', card: 0, on: true }, { do: 'publicar', kind: 'nt', card: 1, on: false }] }));
  await add('acao/nota-excluir-confirma', both([], [nota(1), nota(2)], { responses: { 'nt-delete': done, 'nt-lista': [ok([nota(1), nota(2)]), ok([nota(1)])] }, actions: [{ do: 'excluir', kind: 'nt', card: 1 }] }));
  await add('acao/nota-excluir-desiste', both([], [nota(1)], { confirm: false, responses: { 'nt-delete': done }, actions: [{ do: 'excluir', kind: 'nt', card: 0 }] }));
  await add('acao/nota-excluir-rede', both([], [nota(1)], { responses: { 'nt-delete': net }, actions: [{ do: 'excluir', kind: 'nt', card: 0 }] }));

  // ---- as duas juntas
  await add('acao/sequencia', both([ses(1)], [nota(1)], { responses: { 'ss-ultimo': ok([{ numero: 1 }]), 'ss-insert': { status: 201, text: '' }, 'nt-insert': { status: 201, text: '' }, 'ss-update': done, 'nt-update': done, 'ss-lista': [ok([ses(1)]), ok([ses(2), ses(1)])], 'nt-lista': [ok([nota(1)]), ok([nota(2), nota(1)])] }, actions: [{ do: 'nova', kind: 'ss' }, { do: 'campo', kind: 'ss', card: 0, key: 'titulo', value: 'a' }, { do: 'nova', kind: 'nt' }, { do: 'publicar', kind: 'nt', card: 0, on: false }] }));

  return { cases, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, mesa: MESA, now: NOW };
}
