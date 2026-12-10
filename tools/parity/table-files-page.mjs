// table-files-page.mjs · os arquivos da mesa (src/pages/mesa/arquivos.astro) na referência de paridade: o que a
// página pede ao Supabase (banco e Storage), o que escreve a cada resposta e o que cada ação faz.
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA o `<script>` do
// `arquivos.astro` e as funções do `mesa-core.ts` que ele usa (`esc`, `nomesDe` com o cache dele), tira os
// `import` e o `main();` do fim, e os EXECUTA de verdade (`main`, `carregar`, `subir`, `abrirLink`, os ouvintes de
// cada item da lista) num documento de mentira, contra o `@supabase/postgrest-js` e o `@supabase/storage-js`
// reais com o `fetch` trocado por um que responde o que o cenário manda e anota o pedido. O envio de arquivo é só
// contra o `fetch` de mentira (nada vai ao Storage real). Saem, por cenário:
//
//   requests   o que a página pediu, por rota (a lista, os jogadores, os nomes, o registro, a edição, a exclusão e
//              os três do Storage), com o corpo do multipart no envio (a fronteira vira BOUNDARY);
//   facts      o que a lista mostra (lido do HTML, já sem as entidades);
//   actions    por ação: os diálogos (`uiConfirmar`, `uiErro`), as URLs abertas, o que o diálogo do link fez e o
//              título do seletor por jogador.

import fs from 'node:fs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const FILE = 'src/pages/mesa/arquivos.astro';
const CORE = 'src/lib/mesa-core.ts';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const MESA = '00000000-0000-4000-8000-0000000000a1';
const UID = '00000000-0000-4000-8000-000000000001';
const J = (n) => `00000000-0000-4000-8000-0000000000e${n}`;
const A = (n) => `00000000-0000-4000-8000-0000000000f${n}`;
const NOW = 1_800_000_000_000;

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

async function pageScript(srcDir, transform) {
  const text = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8');
  const open = text.indexOf('<script>');
  const close = text.indexOf('</script>', open);
  if (open < 0 || close < 0) throw new Error(`${FILE}: não achei o <script>`);
  let code = text.slice(open + '<script>'.length, close);
  const squeezed = code.replace(/\s+/g, ' ');
  const guards = [
    ".storage.from('mesa').upload(path, file, { contentType: file.type })",
    "const path = `${ID}/${Date.now()}-${seguro}`;",
    "file.name.replace(/[^\\w.\\-]+/g, '_')",
    "return uiErro('Erro ao enviar: ' + error.message);",
    "mesa_id: ID, dono_id: EU, nome: file.name, storage_path: path, bucket: 'mesa', tipo: file.type, categoria: 'handout-mestre', visivel_jogadores: false,",
    "return uiErro('Enviado, mas erro ao registrar: ' + e2.message);",
    "mesa_id: ID, dono_id: EU, nome: (el('lk-nome') as HTMLInputElement).value.trim() || url, url, bucket: 'mesa', tipo: 'link', categoria: 'handout-mestre', visivel_jogadores: (el('lk-vis') as HTMLInputElement).checked,",
    "/url/i.test(error.message) ? 'A coluna \"url\" ainda não existe. Rode supabase/migracao-7.sql.' : 'Erro: ' + error.message",
    ".from('arquivos').select('*').eq('mesa_id', ID).eq('bucket', 'mesa') .order('criado_em', { ascending: false })",
    ".from('mesa_membros').select('user_id, papel').eq('mesa_id', ID).eq('papel', 'jogador')",
    "const itens = (data || []).filter((a: any) => a.categoria !== 'mapa');",
    ".storage.from('mesa').createSignedUrl(li.dataset.path!, 3600)",
    "await SB.from('arquivos').update({ visivel_jogadores: cb.checked }).eq('id', cb.closest('li')!.dataset.aq);",
    "await SB.from('arquivos').update({ visivel_para: ids }).eq('id', li.dataset.aq);",
    "'por jogador' + (ids.length ? ` (${ids.length})` : '')",
    "'Remover este item? Ele sai da mesa para todo mundo.', { titulo: 'Remover', ok: 'Remover', perigo: true }",
    "if (li.dataset.path) await SB.storage.from('mesa').remove([li.dataset.path]);",
    "await SB.from('arquivos').delete().eq('id', li.dataset.aq);",
    "const ctx = await abrirMesa('arquivos');",
  ];
  for (const g of guards) if (!squeezed.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);
  code = code.replace(/^\s*import .*$/gm, '');
  if (!/\n\s*main\(\);\s*$/.test(code)) throw new Error(`${FILE}: o <script> não termina em main();`);
  code = code.replace(/\n\s*main\(\);\s*$/, '\n');
  const core = [
    cut(srcDir, CORE, 'export const esc = (s: unknown) =>', 2, '[c]!));'),
    cut(srcDir, CORE, 'const CACHE_NOMES: Record<string, string> = {};', 1, '{};'),
    cut(srcDir, CORE, 'export async function nomesDe(', 9, '}'),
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
    this.onclick = null;
  }

  addEventListener(type, fn) { this.handlers[type] = fn; }
}

const entities = (s) => s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');
const strip = (s) => entities(s.replace(/<[^>]+>/g, ''));
const attr = (html, name) => { const m = new RegExp(`${name}="([^"]*)"`).exec(html); return m ? entities(m[1]) : null; };

/** Os elementos que o HTML da lista tem e em que a página liga ouvintes (os mesmos objetos a cada consulta). */
function listParts(html) {
  const items = html.split('<li ').slice(1).map((b) => {
    const li = new El('li');
    const open = b.slice(0, b.indexOf('>'));
    li.dataset = { aq: attr(open, 'data-aq'), path: attr(open, 'data-path'), url: attr(open, 'data-url') };
    const part = (name) => { const e = new El(name); e.closest = () => li; return e; };
    const item = { li, nome: part('aq-nome'), vis: null, alvo: null, rm: null };
    if (b.includes('aq-vis-cb')) { item.vis = part('aq-vis-cb'); item.vis.checked = /class="aq-vis-cb" checked/.test(b); }
    if (b.includes('aq-alvo"')) {
      const det = part('aq-alvo');
      det.summary = new El('summary');
      det.summary.textContent = strip(/<summary>([\s\S]*?)<\/summary>/.exec(b)[1]);
      det.cbs = [...b.matchAll(/<input type="checkbox" class="aq-alvo-cb" data-u="([^"]*)"( checked)?\/>/g)].map((m) => {
        const cb = part('aq-alvo-cb');
        cb.dataset = { u: entities(m[1]) };
        cb.checked = !!m[2];
        return cb;
      });
      det.querySelectorAll = (sel) => { if (sel !== '.aq-alvo-cb') throw new Error(`seletor que o gerador não conhece: ${sel}`); return det.cbs; };
      det.querySelector = (sel) => { if (sel !== 'summary') throw new Error(`seletor que o gerador não conhece: ${sel}`); return det.summary; };
      item.alvo = det;
    }
    if (b.includes('aq-rm')) item.rm = part('aq-rm');
    return item;
  });
  return items;
}

/** O que a lista mostra, lido do HTML. */
function listFacts(html) {
  if (html.includes('class="erro"')) return { erro: strip(html) };
  if (html.includes('class="vazio"')) return { vazio: strip(html) };
  return {
    itens: html.split('<li ').slice(1).map((b) => {
      const open = b.slice(0, b.indexOf('>'));
      const picker = /<details class="aq-alvo">([\s\S]*?)<\/details>/.exec(b);
      return {
        id: attr(open, 'data-aq'),
        caminho: attr(open, 'data-path'),
        url: attr(open, 'data-url'),
        icone: strip(/<span class="aq-icone">([\s\S]*?)<\/span>/.exec(b)[1]),
        nome: strip(/<a href="#" class="aq-nome">([\s\S]*?)<\/a>/.exec(b)[1]),
        tipo: strip(/<span class="aq-tipo">([\s\S]*?)<\/span>/.exec(b)[1]),
        mestre: b.includes('aq-rm'),
        todos: /class="aq-vis-cb" checked/.test(b) ? true : (b.includes('aq-vis-cb') ? false : null),
        seletor: picker
          ? {
              titulo: strip(/<summary>([\s\S]*?)<\/summary>/.exec(picker[1])[1]),
              jogadores: [...picker[1].matchAll(/<label><input type="checkbox" class="aq-alvo-cb" data-u="([^"]*)"( checked)?\/> ([\s\S]*?)<\/label>/g)]
                .map((m) => ({ id: entities(m[1]), nome: strip(m[3]), marcado: !!m[2] })),
            }
          : null,
      };
    }),
  };
}

const ROUTES = [
  ['assina', (m, u) => m === 'POST' && u.includes('/storage/v1/object/sign/')],
  ['remove', (m, u) => m === 'DELETE' && u.includes('/storage/v1/object/')],
  ['envia', (m, u) => m === 'POST' && u.includes('/storage/v1/object/')],
  ['lista', (m, u) => m === 'GET' && u.includes('/rest/v1/arquivos?')],
  ['membros', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_membros?')],
  ['nomes', (m, u) => m === 'GET' && u.includes('/rest/v1/profiles?')],
  ['registra', (m, u) => m === 'POST' && u.includes('/rest/v1/arquivos')],
  ['atualiza', (m, u) => m === 'PATCH' && u.includes('/rest/v1/arquivos?')],
  ['apaga', (m, u) => m === 'DELETE' && u.includes('/rest/v1/arquivos?')],
];
const STORAGE = new Set(['assina', 'remove', 'envia']);

async function runScenario({ PostgrestClient, StorageClient, code }, sc) {
  const requests = Object.fromEntries(ROUTES.map(([k]) => [k, []]));
  const queues = Object.fromEntries(Object.entries(sc.responses ?? {}).map(([k, v]) => [k, Array.isArray(v) ? [...v] : [v]]));
  const fetcher = async (url, init) => {
    const method = init.method ?? 'GET';
    const route = ROUTES.find(([, test]) => test(method, url))?.[0];
    if (!route) throw new Error(`pedido que o gerador não conhece: ${method} ${url}`);
    let body = init.body ?? null;
    let multipart = null;
    if (body && typeof body === 'object' && typeof body.entries === 'function') {
      const res = new Response(body);
      const boundary = /boundary=(.+)$/.exec(res.headers.get('content-type'))[1];
      multipart = Buffer.from(await res.arrayBuffer()).toString('latin1').split(boundary).join('BOUNDARY');
      body = null;
    }
    let seen = url;
    if (STORAGE.has(route)) { const u = new URL(url); u.hash = ''; seen = u.href; }
    requests[route].push({
      method,
      url: seen,
      headers: Object.entries(init.headers ?? {}).map(([k, v]) => [k.toLowerCase(), v]).filter(([k]) => k !== 'x-client-info').sort((a, b) => (a[0] < b[0] ? -1 : 1)),
      body,
      ...(multipart !== null ? { multipart } : {}),
    });
    const q = queues[route] ?? [];
    const r = q.length > 1 ? q.shift() : q[0] ?? (route === 'lista' || route === 'membros' || route === 'nomes' ? { status: 200, json: [] } : { status: 599, json: { message: 'resposta que o cenário não deu' } });
    if (r.network) throw new TypeError('Failed to fetch');
    const bodyText = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : bodyText, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const st = new StorageClient(`${URL_BASE}/storage/v1`, headers, fetcher);
  const sb = { from: (t) => pg.from(t), storage: { from: (b) => st.from(b) } };

  const els = new Map();
  const dialog = { shown: 0, closed: 0 };
  let parts = { html: null, items: [] };
  const el = (id) => {
    if (!els.has(id)) {
      const e = new El(id);
      if (id === 'link-dlg') { e.showModal = () => { dialog.shown++; }; e.close = () => { dialog.closed++; }; }
      if (id === 'aq-lista') {
        e.querySelectorAll = (sel) => {
          if (parts.html !== e.innerHTML) parts = { html: e.innerHTML, items: listParts(e.innerHTML) };
          const key = { '.aq-nome': 'nome', '.aq-vis-cb': 'vis', '.aq-alvo': 'alvo', '.aq-rm': 'rm' }[sel];
          if (!key) throw new Error(`seletor que o gerador não conhece: ${sel}`);
          return parts.items.map((i) => i[key]).filter(Boolean);
        };
      }
      els.set(id, e);
    }
    return els.get(id);
  };
  const document = { getElementById: el };
  const FakeDate = class extends Date { static now() { return sc.now ?? NOW; } };
  const dialogs = [];
  const opened = [];
  const confirmAnswers = [...(sc.confirm ?? [])];
  const abrirMesaCalls = [];
  const factory = new AsyncFunction('abrirMesa', 'uiConfirmar', 'uiErro', 'document', 'window', 'Date', code + '\nreturn { main };');
  const page = await factory(
    async (aba) => { abrirMesaCalls.push(aba); return { sb, id: MESA, ehMestre: sc.master === true, user: { id: UID } }; },
    async (msg, o) => { dialogs.push({ confirmar: msg, opts: o ?? null }); return confirmAnswers.length ? confirmAnswers.shift() : true; },
    async (msg) => { dialogs.push({ erro: msg }); },
    document,
    { open: (u, t, f) => opened.push([u, t, f]) },
    FakeDate,
  );
  let threw = null;
  try { await page.main(); } catch (e) { threw = String(e?.message ?? e); }

  const fileOf = (f) => new File([Uint8Array.from(f.bytes)], f.name, { type: f.type });
  const snapshot = () => ({ lista: listFacts(el('aq-lista').innerHTML), seletores: (() => { try { return el('aq-lista').querySelectorAll('.aq-alvo').map((d) => d.summary.textContent); } catch { return []; } })() });
  const open = { aba: abrirMesaCalls, dica: el('aq-dica').hidden, acoes: el('aq-acoes').innerHTML !== '', ...snapshot() };
  const items = () => { el('aq-lista').querySelectorAll('.aq-nome'); return parts.items; };

  const actions = [];
  for (const a of sc.actions ?? []) {
    const markDialogs = dialogs.length;
    const markOpened = opened.length;
    const markShown = dialog.shown;
    const markClosed = dialog.closed;
    let thrown = null;
    try {
      if (a.do === 'subir') await el('aq-file').handlers.change({ target: { files: a.file ? [fileOf(a.file)] : [] } });
      else if (a.do === 'link') {
        await el('aq-link').handlers.click();
        el('lk-url').value = a.url; el('lk-nome').value = a.nome; el('lk-vis').checked = a.vis === true;
        await el('lk-salvar').onclick();
      } else if (a.do === 'link-cancelar') {
        await el('aq-link').handlers.click();
        el('lk-cancelar').onclick();
      } else if (a.do === 'abrir') await items()[a.i].nome.handlers.click({ preventDefault() {} });
      else if (a.do === 'liberar') { const v = items()[a.i].vis; v.checked = a.on; await v.handlers.change(); }
      else if (a.do === 'alvo') {
        const det = items()[a.i].alvo;
        det.cbs.forEach((cb, k) => { cb.checked = a.marcados.includes(k); });
        await det.cbs[a.k].handlers.change();
      } else if (a.do === 'remover') await items()[a.i].rm.handlers.click({});
      else throw new Error(`ação ${a.do}`);
    } catch (e) { thrown = String(e?.message ?? e); }
    actions.push({
      do: a.do,
      dialogos: dialogs.slice(markDialogs),
      abertas: opened.slice(markOpened),
      modal: { abriu: dialog.shown - markShown, fechou: dialog.closed - markClosed },
      campos: { nome: el('lk-nome').value, url: el('lk-url').value },
      ...snapshot(),
      thrown,
    });
  }
  return { requests, open, actions, threw };
}

const ok = (json, status = 200) => ({ status, json });
const storageErr = (status, error, message) => ({ status, json: { statusCode: String(status), error, message } });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };
const created = { status: 201, text: '' };
const done = { status: 204, text: '' };

const arq = (n, extra = {}) => ({ id: A(n), mesa_id: MESA, personagem_id: null, dono_id: UID, nome: `arquivo${n}.png`, storage_path: `${MESA}/1-arquivo${n}.png`, bucket: 'mesa', tipo: 'image/png', url: null, categoria: 'handout-mestre', visivel_jogadores: false, visivel_para: [], criado_em: '2026-12-09T00:00:00Z', ...extra });
const link = (n, url, extra = {}) => arq(n, { nome: `link${n}`, storage_path: null, tipo: 'link', url, ...extra });
const jog = (n) => ({ user_id: J(n), papel: 'jogador' });
const nomes = (...list) => ok(list.map(([n, nome]) => ({ id: J(n), nome })));
const signed = (path) => ok({ signedURL: `/object/sign/mesa/${path}?token=t` });
const uploaded = (path) => ok({ Id: '11111111-1111-4111-8111-111111111111', Key: `mesa/${path}` });
const removed = ok([{ name: 'x' }]);
const pdf = (name = 'Carta do rei.pdf', type = 'application/pdf') => ({ name, type, bytes: [0x25, 0x50, 0x44, 0x46, 0x2d, 0x31, 0x0a, 0x80, 0xfe] });

export async function buildTableFilesPageCases({ srcDir, postgrest, storage, transform }) {
  const code = await pageScript(srcDir, transform);
  const env = { PostgrestClient: postgrest.PostgrestClient, StorageClient: storage.StorageClient, code };
  const cases = [];
  const add = async (name, sc) => cases.push({ name, scenario: sc, out: await runScenario(env, sc) });
  const m = (files, extra = {}) => ({ master: true, responses: { lista: ok(files), membros: ok([]), ...extra.responses }, actions: extra.actions, confirm: extra.confirm, now: extra.now });
  const p = (files, extra = {}) => ({ master: false, responses: { lista: ok(files), ...extra.responses }, actions: extra.actions });

  // ---- a lista
  await add('lista/mestre-vazia', m([]));
  await add('lista/jogador-vazia', p([]));
  await add('lista/so-mapas', m([arq(1, { categoria: 'mapa' }), arq(2, { categoria: 'mapa' })]));
  await add('lista/mapa-e-outro', m([arq(1, { categoria: 'mapa' }), arq(2), arq(3, { categoria: null })]));
  await add('lista/icones', m([arq(1, { tipo: 'image/jpeg' }), arq(2, { tipo: 'application/pdf' }), arq(3, { tipo: 'audio/mpeg' }), arq(4, { tipo: 'video/mp4' }), arq(5, { tipo: 'text/plain' }), arq(6, { tipo: '' }), arq(7, { tipo: null }), arq(8, { tipo: 'application/x-pdf-x' }), link(9, 'https://x.invalid/a', { tipo: 'image/png' })]));
  await add('lista/rotulos-do-tipo', m([arq(1, { tipo: 'image/png' }), arq(2, { tipo: 'application/vnd.ms-excel' }), arq(3, { tipo: 'sem-barra' }), arq(4, { tipo: 'a/b/c' }), arq(5, { tipo: '' }), arq(6, { tipo: null }), link(7, 'https://x.invalid/', { tipo: 'link' })]));
  await add('lista/campos-nulos', m([{ id: A(1), nome: null, storage_path: null, url: null, tipo: null, categoria: null, visivel_jogadores: null, visivel_para: null }]));
  await add('lista/campos-ausentes', m([{ id: A(1) }]));
  await add('lista/html', m([arq(1, { nome: '<b>"x" & y</b>', storage_path: 'a"b&c/<d>.png' }), link(2, 'https://x.invalid/?a=1&b="2"')]));
  await add('lista/jogador-ve-so-o-basico', p([arq(1, { visivel_jogadores: true }), link(2, 'https://x.invalid/', { visivel_jogadores: true })]));
  await add('lista/mestre-liberados', m([arq(1, { visivel_jogadores: true }), arq(2, { visivel_jogadores: false }), arq(3, { visivel_jogadores: null })]));
  await add('lista/erro-500', { master: true, responses: { lista: down, membros: ok([]) } });
  await add('lista/erro-rls', { master: true, responses: { lista: pgErr(403, '42501', 'permission denied for table arquivos'), membros: ok([]) } });
  await add('lista/erro-rede', { master: false, responses: { lista: net } });
  await add('lista/erro-html', { master: false, responses: { lista: pgErr(400, '22P02', '<b>&"x"</b>') } });

  // ---- os jogadores por item
  const withPlayers = (files, members, names, extra = {}) => m(files, { ...extra, responses: { membros: ok(members), nomes: names, ...extra.responses } });
  await add('jogadores/tres-nomes', withPlayers([arq(1)], [jog(1), jog(2), jog(3)], nomes([1, 'Ana'], [2, 'Bia'], [3, 'Caio'])));
  await add('jogadores/marcados', withPlayers([arq(1, { visivel_para: [J(2)] }), arq(2, { visivel_para: [J(1), J(3)] }), arq(3, { visivel_para: [] })], [jog(1), jog(2), jog(3)], nomes([1, 'Ana'], [2, 'Bia'], [3, 'Caio'])));
  await add('jogadores/marcado-que-saiu', withPlayers([arq(1, { visivel_para: [J(9), J(1)] })], [jog(1)], nomes([1, 'Ana'])));
  await add('jogadores/nome-nulo-ou-vazio', withPlayers([arq(1)], [jog(1), jog(2), jog(3)], nomes([1, null], [2, ''], [3, 'Caio'])));
  await add('jogadores/nome-html', withPlayers([arq(1)], [jog(1)], nomes([1, '<i>"A" & B</i>'])));
  await add('jogadores/sem-nomes', withPlayers([arq(1)], [jog(1), jog(2)], ok([])));
  await add('jogadores/nomes-falham', withPlayers([arq(1)], [jog(1), jog(2)], down));
  await add('jogadores/nomes-rede', withPlayers([arq(1)], [jog(1)], net));
  await add('jogadores/repetido', withPlayers([arq(1)], [jog(1), jog(1), jog(2)], nomes([1, 'Ana'], [2, 'Bia'])));
  await add('jogadores/sem-jogadores', withPlayers([arq(1)], [], ok([])));
  await add('jogadores/membros-falham', withPlayers([arq(1)], [], ok([]), { responses: { membros: down } }));
  await add('jogadores/membros-rede', withPlayers([arq(1)], [], ok([]), { responses: { membros: net } }));
  await add('jogadores/jogador-nao-lista', p([arq(1, { visivel_para: [J(1)] })]));
  await add('jogadores/muitos', withPlayers([arq(1, { visivel_para: [J(1), J(2), J(3), J(4), J(5), J(6)] })], [1, 2, 3, 4, 5, 6].map(jog), nomes(...[1, 2, 3, 4, 5, 6].map((n) => [n, `Jogador ${n}`]))));

  // ---- enviar arquivo
  const path = (name) => `${MESA}/${NOW}-${name}`;
  const up = (file, responses = {}, extra = {}) => m([], { responses: { envia: uploaded(path('x')), registra: created, lista: [ok([]), ok([arq(1)])], ...responses }, actions: [{ do: 'subir', file }], ...extra });
  await add('subir/ok', up(pdf()));
  await add('subir/nome-com-caracteres', up(pdf('Mapa do Norte (v2) ç ã.PNG', 'image/png')));
  await add('subir/sem-tipo', up(pdf('dados.bin', '')));
  await add('subir/sem-extensao', up(pdf('LEIAME', 'text/plain')));
  await add('subir/so-simbolos', up(pdf('***', 'text/plain')));
  await add('subir/nenhum-arquivo', up(null));
  await add('subir/storage-recusa', up(pdf(), { envia: storageErr(403, 'Unauthorized', 'new row violates row-level security policy') }));
  await add('subir/storage-ja-existe', up(pdf(), { envia: storageErr(409, 'Duplicate', 'The resource already exists') }));
  await add('subir/storage-500', up(pdf(), { envia: down }));
  await add('subir/storage-rede', up(pdf(), { envia: net }));
  await add('subir/storage-tamanho', up(pdf(), { envia: storageErr(413, 'Payload too large', 'The object exceeded the maximum allowed size') }));
  await add('subir/registro-recusado', up(pdf(), { registra: pgErr(403, '42501', 'new row violates row-level security policy for table "arquivos"') }));
  await add('subir/registro-rede', up(pdf(), { registra: net }));
  await add('subir/registro-500', up(pdf(), { registra: down }));

  // ---- adicionar link
  const lk = (act, responses = {}) => m([], { responses: { registra: created, lista: [ok([]), ok([link(1, 'https://x.invalid/')])], ...responses }, actions: [{ do: 'link', ...act }] });
  await add('link/ok', lk({ nome: 'Wiki', url: 'https://x.invalid/wiki', vis: false }));
  await add('link/liberado', lk({ nome: 'Wiki', url: 'https://x.invalid/wiki', vis: true }));
  await add('link/sem-nome', lk({ nome: '', url: 'https://x.invalid/wiki', vis: false }));
  await add('link/nome-em-branco', lk({ nome: '   ', url: 'https://x.invalid/wiki', vis: false }));
  await add('link/bordas', lk({ nome: '  Wiki  ', url: '  https://x.invalid/wiki  ', vis: false }));
  await add('link/sem-endereco', lk({ nome: 'Wiki', url: '', vis: false }));
  await add('link/endereco-em-branco', lk({ nome: 'Wiki', url: '   ', vis: false }));
  await add('link/esquema-estranho', lk({ nome: 'x', url: 'javascript:alert(1)', vis: false }));
  await add('link/esquema-data', lk({ nome: 'x', url: 'data:text/html,<b>x</b>', vis: false }));
  await add('link/maiusculas-passa', lk({ nome: 'x', url: 'HTTPS://x.invalid/', vis: false }));
  await add('link/sem-esquema', lk({ nome: 'x', url: 'exemplo.invalid', vis: false }));
  await add('link/caracteres', lk({ nome: 'Ç "a" <b> & ã', url: 'https://x.invalid/?a=1&b=ç', vis: true }));
  await add('link/coluna-url-falta', lk({ nome: 'x', url: 'https://x.invalid/', vis: false }, { registra: pgErr(400, 'PGRST204', "Could not find the 'url' column of 'arquivos' in the schema cache") }));
  await add('link/coluna-url-maiuscula', lk({ nome: 'x', url: 'https://x.invalid/', vis: false }, { registra: pgErr(400, 'X', 'COLUMN URL DOES NOT EXIST') }));
  await add('link/erro-qualquer', lk({ nome: 'x', url: 'https://x.invalid/', vis: false }, { registra: pgErr(403, '42501', 'new row violates row-level security policy for table "arquivos"') }));
  await add('link/erro-rede', lk({ nome: 'x', url: 'https://x.invalid/', vis: false }, { registra: net }));
  await add('link/erro-500', lk({ nome: 'x', url: 'https://x.invalid/', vis: false }, { registra: down }));
  await add('link/cancelar', m([], { actions: [{ do: 'link-cancelar' }] }));

  // ---- abrir
  const two = [arq(1), link(2, 'https://x.invalid/pagina?a=1&b=2'), arq(3, { storage_path: 'pasta/com espaço/ç.png' })];
  await add('abrir/arquivo', m(two, { responses: { assina: signed(`${MESA}/1-arquivo1.png`) }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/link', m(two, { actions: [{ do: 'abrir', i: 1 }] }));
  await add('abrir/caminho-com-espaco', m(two, { responses: { assina: signed('pasta/com%20espaço/ç.png') }, actions: [{ do: 'abrir', i: 2 }] }));
  await add('abrir/assinatura-recusada', m(two, { responses: { assina: storageErr(400, 'Not found', 'Object not found') }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/assinatura-401', m(two, { responses: { assina: storageErr(401, 'Unauthorized', 'jwt expired') }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/assinatura-500', m(two, { responses: { assina: down }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/assinatura-rede', m(two, { responses: { assina: net }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/assinatura-sem-url', m(two, { responses: { assina: ok({}) }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/assinatura-nula', m(two, { responses: { assina: ok(null) }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/link-antigo-javascript', m([link(1, 'javascript:alert(1)')], { actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/link-antigo-data', p([link(1, 'data:text/html,x', { visivel_jogadores: true })], { actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/link-antigo-http-maiusculo', m([link(1, 'HTTP://x.invalid/a')], { actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/jogador-arquivo', p([arq(1, { visivel_jogadores: true })], { responses: { assina: signed(`${MESA}/1-arquivo1.png`) }, actions: [{ do: 'abrir', i: 0 }] }));
  await add('abrir/jogador-link', p([link(1, 'https://x.invalid/', { visivel_jogadores: true })], { actions: [{ do: 'abrir', i: 0 }] }));

  // ---- liberar
  const withMembers = (files, extra) => withPlayers(files, [jog(1), jog(2), jog(3)], nomes([1, 'Ana'], [2, 'Bia'], [3, 'Caio']), extra);
  await add('liberar/todos', m([arq(1), arq(2)], { responses: { atualiza: done }, actions: [{ do: 'liberar', i: 0, on: true }, { do: 'liberar', i: 1, on: false }] }));
  await add('liberar/todos-recusado', m([arq(1)], { responses: { atualiza: pgErr(403, '42501', 'x') }, actions: [{ do: 'liberar', i: 0, on: true }] }));
  await add('liberar/todos-rede', m([arq(1)], { responses: { atualiza: net }, actions: [{ do: 'liberar', i: 0, on: true }] }));
  await add('liberar/por-jogador', withMembers([arq(1)], { responses: { atualiza: done }, actions: [{ do: 'alvo', i: 0, marcados: [0, 2], k: 2 }] }));
  await add('liberar/por-jogador-um', withMembers([arq(1)], { responses: { atualiza: done }, actions: [{ do: 'alvo', i: 0, marcados: [1], k: 1 }] }));
  await add('liberar/por-jogador-nenhum', withMembers([arq(1, { visivel_para: [J(2)] })], { responses: { atualiza: done }, actions: [{ do: 'alvo', i: 0, marcados: [], k: 1 }] }));
  await add('liberar/por-jogador-todos', withMembers([arq(1)], { responses: { atualiza: done }, actions: [{ do: 'alvo', i: 0, marcados: [0, 1, 2], k: 0 }] }));
  await add('liberar/por-jogador-recusado', withMembers([arq(1)], { responses: { atualiza: pgErr(403, '42501', 'x') }, actions: [{ do: 'alvo', i: 0, marcados: [0], k: 0 }] }));
  await add('liberar/por-jogador-segundo-item', withMembers([arq(1), arq(2)], { responses: { atualiza: done }, actions: [{ do: 'alvo', i: 1, marcados: [2], k: 2 }] }));

  // ---- remover
  const afterRemove = [ok([arq(1), link(2, 'https://x.invalid/')]), ok([link(2, 'https://x.invalid/')])];
  await add('remover/arquivo', m([arq(1), link(2, 'https://x.invalid/')], { responses: { remove: removed, apaga: done, lista: afterRemove }, actions: [{ do: 'remover', i: 0 }] }));
  await add('remover/link', m([arq(1), link(2, 'https://x.invalid/')], { responses: { apaga: done, lista: [afterRemove[0], ok([arq(1)])] }, actions: [{ do: 'remover', i: 1 }] }));
  await add('remover/desiste', m([arq(1)], { confirm: [false], responses: { remove: removed, apaga: done }, actions: [{ do: 'remover', i: 0 }] }));
  await add('remover/storage-recusa-e-apaga-a-linha', m([arq(1)], { responses: { remove: storageErr(403, 'Unauthorized', 'x'), apaga: done, lista: [ok([arq(1)]), ok([])] }, actions: [{ do: 'remover', i: 0 }] }));
  await add('remover/storage-rede', m([arq(1)], { responses: { remove: net, apaga: done, lista: [ok([arq(1)]), ok([])] }, actions: [{ do: 'remover', i: 0 }] }));
  await add('remover/linha-recusada', m([arq(1)], { responses: { remove: removed, apaga: pgErr(403, '42501', 'x'), lista: [ok([arq(1)]), ok([arq(1)])] }, actions: [{ do: 'remover', i: 0 }] }));
  await add('remover/linha-rede', m([arq(1)], { responses: { remove: removed, apaga: net }, actions: [{ do: 'remover', i: 0 }] }));
  await add('remover/caminho-com-barras', m([arq(1, { storage_path: `${MESA}/1-Mapa (2).PNG` })], { responses: { remove: removed, apaga: done }, actions: [{ do: 'remover', i: 0 }] }));

  // ---- em sequência
  await add('sequencia/enviar-liberar-remover', withMembers([], { responses: { envia: uploaded(path('x')), registra: created, atualiza: done, remove: removed, apaga: done, lista: [ok([]), ok([arq(1)]), ok([arq(1)]), ok([])] }, actions: [{ do: 'subir', file: pdf() }, { do: 'liberar', i: 0, on: true }, { do: 'remover', i: 0 }] }));

  return { cases, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, mesa: MESA, uid: UID, now: NOW };
}
