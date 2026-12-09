// character-files.mjs · o retrato e os arquivos da ficha salva (src/pages/personagem.astro) na referência de
// paridade: o que a página pede ao Supabase (banco e Storage) e o que escreve a cada resposta (tarefa 086, a parte
// de dados da F4d).
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA o `<script>` do
// `personagem.astro` (o mesmo corte do character-page.mjs) e o EXECUTA de verdade: o `main()` inteiro (que mostra
// o retrato e lista os arquivos ao abrir) e depois, por cenário, as funções do retrato e dos arquivos
// (`subirRetrato`, `excluirRetrato`, `subirArquivo`, `subirLink`) e os ouvintes que a lista liga (abrir e remover
// um item) e o da barra de zoom, contra o `@supabase/postgrest-js` e o `@supabase/storage-js` reais, com o
// `fetch` trocado por um que responde o que o cenário manda e anota o pedido. O envio de arquivo é só contra
// o `fetch` de mentira (nada vai ao Storage real).
//
//   requests   o que a página pediu, por rota, com o corpo do multipart no envio (a fronteira vira BOUNDARY);
//   facts      o que escreveu ao abrir (o retrato, o enquadramento, a lista) e o que cada ação fez (avisos, URLs
//              abertas, o que ficou na lista).

import { El, UID, pageScript, entities, strip } from './character-page.mjs';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const URL_BASE = 'https://abcd.exemplo.invalid';
const OTHER = '00000000-0000-4000-8000-0000000000ff';
const M1 = '00000000-0000-4000-8000-0000000000a1';
const P = (n) => `00000000-0000-4000-8000-0000000000b${n}`;
const NOW = 1_800_000_000_000;
const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

const GUARDS = [
  ".storage.from(BUCKET).createSignedUrl(path, 3600)",
  "const path = `${id}/retrato-${Date.now()}.${ext}`;",
  ".upload(path, file, { upsert: true, contentType: file.type })",
  ".from('personagens').update({ imagem_path: path }).eq('id', id)",
  ".storage.from(BUCKET).remove([path])",
  ".from('personagens').update({ imagem_path: null }).eq('id', id)",
  "'Erro ao enviar imagem: ' + error.message",
  "'Erro ao excluir imagem: ' + error.message",
  "file.name.replace(/[^\\w.\\-]+/g, '_')",
  "const path = `${id}/anexo-${Date.now()}-${nomeSeguro}`;",
  ".upload(path, file, { contentType: file.type })",
  "mesa_id: mesaId, personagem_id: id, dono_id: userId, nome: file.name, storage_path: path, bucket: BUCKET, tipo: file.type, categoria: 'anexo-jogador'",
  "'Erro ao enviar arquivo: ' + error.message",
  "'Enviado, mas erro ao registrar: ' + e2.message",
  "/^https?:\\/\\//i.test((u || '').trim()) ? u.trim() : ''",
  "uiAviso('Cole um link válido começando com http:// ou https://', { titulo: 'Link inválido' })",
  "const nome = (nomeEl.value || '').trim() || url;",
  "mesa_id: mesaId, personagem_id: id, dono_id: userId, nome, url, tipo: 'link', categoria: 'link-jogador'",
  "'Erro ao adicionar link: ' + error.message",
  ".from('arquivos').select('*').eq('personagem_id', id).order('criado_em', { ascending: false })",
  "'<li class=\"muted\">Nenhum arquivo ainda.</li>'",
  "createSignedUrl(li.dataset.path!, 3600)",
  "if (!li.dataset.link) await sb.storage.from(li.dataset.bucket!).remove([li.dataset.path!]);",
  ".from('arquivos').delete().eq('id', li.dataset.arq)",
  "Remover este item?",
  "sb.from('personagens').update({ imagem_pos: pos }).eq('id', id)",
];

const ROUTES = [
  ['pers', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?')],
  ['mesa', (m, u) => m === 'GET' && u.includes('/rest/v1/mesas?')],
  ['xp', (m, u) => m === 'GET' && u.includes('/rest/v1/personagem_xp?')],
  ['atualiza', (m, u) => m === 'PATCH' && u.includes('/rest/v1/personagens?')],
  ['lista', (m, u) => m === 'GET' && u.includes('/rest/v1/arquivos?')],
  ['registra', (m, u) => m === 'POST' && u.includes('/rest/v1/arquivos')],
  ['apaga', (m, u) => m === 'DELETE' && u.includes('/rest/v1/arquivos?')],
  ['assina', (m, u) => m === 'POST' && u.includes('/storage/v1/object/sign/')],
  ['remove', (m, u) => m === 'DELETE' && u.includes('/storage/v1/object/')],
  ['envia', (m, u) => m === 'POST' && u.includes('/storage/v1/object/')],
];
const STORAGE = new Set(['assina', 'remove', 'envia']);

/** A lista de itens, lida do HTML que a página escreveu. */
function listFacts(html) {
  if (html.includes('class="erro"')) return { erro: strip(html) };
  if (html.includes('class="muted">Nenhum')) return { vazio: strip(html) };
  const attr = (s, name) => { const m = new RegExp(`${name}="([^"]*)"`).exec(s); return m ? entities(m[1]) : null; };
  return {
    itens: html.split('<li ').slice(1).map((b) => {
      const open = b.slice(0, b.indexOf('>'));
      const isLink = open.includes('data-link');
      const anchor = /<a ([^>]*)>([\s\S]*?)<\/a>/.exec(b);
      return {
        id: attr(open, 'data-arq'),
        link: isLink,
        href: isLink ? attr(anchor[1], 'href') : null,
        nome: strip(anchor[2]),
        tipo: strip((/<span class="muted arq-tipo">([\s\S]*?)<\/span>/.exec(b) ?? ['', ''])[1]),
        caminho: isLink ? null : attr(open, 'data-path'),
        balde: isLink ? null : attr(open, 'data-bucket'),
        remover: b.includes('arq-rm'),
      };
    }),
  };
}

/** O que a lista tem de clicável: cada item de `.arq-abrir` e de `.arq-rm`, com o `li` e o `dataset` dele. */
function listElements(html, selector) {
  const cls = selector === '.arq-abrir' ? 'arq-abrir' : 'arq-rm';
  const out = [];
  for (const b of html.split('<li ').slice(1)) {
    if (!b.includes(cls)) continue;
    const open = b.slice(0, b.indexOf('>'));
    const get = (name) => { const m = new RegExp(`${name}="([^"]*)"`).exec(open); return m ? entities(m[1]) : undefined; };
    const li = new El('li');
    li.dataset = { arq: get('data-arq'), path: get('data-path'), bucket: get('data-bucket'), ...(open.includes('data-link') ? { link: '1' } : {}) };
    const target = new El(cls);
    target.closest = () => li;
    out.push(target);
  }
  return out;
}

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
    const r = q.length > 1 ? q.shift() : q[0] ?? (route === 'lista' ? { status: 200, json: [] } : { status: 599, json: { message: 'resposta que o cenário não deu' } });
    if (r.network) throw new TypeError('Failed to fetch');
    const bodyText = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : bodyText, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const st = new StorageClient(`${URL_BASE}/storage/v1`, headers, fetcher);
  const sb = { from: (t) => pg.from(t), rpc: (n, a) => pg.rpc(n, a), storage: { from: (b) => st.from(b) } };

  const els = new Map();
  const shown = new Set(['retrato-acoes']);
  const el = (id) => {
    if (!els.has(id)) {
      const e = new El(id);
      e.hidden = !shown.has(id);
      if (id === 'arqs') {
        // a mesma lista devolve os mesmos elementos (é neles que a página liga os ouvintes)
        const cache = new Map();
        e.querySelectorAll = (sel) => {
          const key = `${sel} ${e.innerHTML}`;
          if (!cache.has(key)) cache.set(key, listElements(e.innerHTML, sel));
          return cache.get(key);
        };
      }
      els.set(id, e);
    }
    return els.get(id);
  };
  const bySelector = new Map();
  const query = (sel) => { if (!bySelector.has(sel)) bySelector.set(sel, new El(sel)); return bySelector.get(sel); };
  const document = { getElementById: el, querySelector: query, querySelectorAll: () => [], createElement: (t) => new El(t), addEventListener() {}, body: { style: {} } };
  const location = { search: '?' + new URLSearchParams(sc.query).toString(), replaced: null, replace(u) { this.replaced = u; }, reload() {} };
  const notices = [];
  const opened = [];
  const crumbs = [];
  const confirmAnswers = [...(sc.confirm ?? [])];
  const FakeDate = class extends Date { static now() { return sc.now ?? NOW; } };
  const names = ['getSupabase', 'montarFicha', 'exigirLogin', 'supabaseConfigurado', 'uiAviso', 'uiConfirmar', 'uiErro', 'uiPerguntar', 'atualizarUltimoCrumb', 'definirCrumbs', 'resumoFicha', 'resumoParaBanco', 'document', 'location', 'Date', 'window'];
  const factory = new AsyncFunction(...names, code + '\nreturn { main, subirRetrato, excluirRetrato, subirArquivo, subirLink, listarArquivos };');
  const fns = await factory(
    () => sb, () => {}, async () => ({ id: UID }), true,
    async (msg, o) => { notices.push(['aviso', msg, o?.titulo ?? null]); },
    async (msg, o) => { notices.push(['confirma', msg, o?.titulo ?? null]); return confirmAnswers.length ? confirmAnswers.shift() : true; },
    async (msg) => { notices.push(['erro', msg]); },
    async () => null,
    () => {}, (items) => crumbs.push(items), () => ({}), (r) => r,
    document, location, FakeDate, { open: (u, t) => opened.push([u, t]) },
  );
  let threw = null;
  try { await fns.main(); } catch (e) { threw = String(e?.message ?? e); }

  const snapshot = () => ({
    retrato: { src: el('retrato-img').src ?? '', ampliada: el('retrato-lb-img').src ?? '' },
    flags: {
      quadroOculto: el('retrato-frame').hidden,
      enviarOculto: el('retrato-lbl').hidden,
      acoesOculto: el('retrato-acoes').hidden,
      barraOculta: el('retrato-barra').hidden,
      foraOculto: el('retrato-fora').hidden,
    },
    estilo: { objectPosition: el('retrato-img').style.objectPosition ?? null, transformOrigin: el('retrato-img').style.transformOrigin ?? null, transform: el('retrato-img').style.transform ?? null, zoom: el('retrato-range').value },
    lista: listFacts(el('arqs').innerHTML),
    ferramentas: !el('arq-tools').hidden,
  });
  const open = { pagina: !el('pg').hidden, erro: el('erro').hidden ? null : el('erro').textContent, ...(el('pg').hidden ? {} : snapshot()) };

  const fileOf = (f) => new File([Uint8Array.from(f.bytes)], f.name, { type: f.type });
  const actions = [];
  for (const a of sc.actions ?? []) {
    const mark = notices.length;
    const markOpened = opened.length;
    let result = null;
    let thrown = null;
    try {
      if (a.do === 'subirRetrato') result = await fns.subirRetrato(sb, sc.query.id, fileOf(a.file));
      else if (a.do === 'excluirRetrato') { await fns.excluirRetrato(sb, sc.query.id, a.path, true); }
      else if (a.do === 'subirArquivo') await fns.subirArquivo(sb, sc.query.id, a.mesaId ?? null, UID, fileOf(a.file));
      else if (a.do === 'subirLink') {
        el('arq-link-url').value = a.url; el('arq-link-nome').value = a.nome;
        await fns.subirLink(sb, sc.query.id, a.mesaId ?? null, UID);
      } else if (a.do === 'abrir') await el('arqs').querySelectorAll('.arq-abrir')[a.index].handlers.click({ preventDefault() {} });
      else if (a.do === 'remover') await el('arqs').querySelectorAll('.arq-rm')[a.index].handlers.click({});
      else if (a.do === 'posicao') {
        const range = el('retrato-range');
        range.value = a.z;
        range.handlers.input();
        await new Promise((r) => setTimeout(r, 700));
      } else throw new Error(`ação ${a.do}`);
    } catch (e) { thrown = String(e?.message ?? e); }
    actions.push({ do: a.do, result, avisos: notices.slice(mark), abertas: opened.slice(markOpened), campos: { url: el('arq-link-url').value, nome: el('arq-link-nome').value }, ...snapshot(), thrown });
  }
  return { requests, open, actions, threw };
}

const ok = (json, status = 200) => ({ status, json });
const storageErr = (status, error, message) => ({ status, json: { statusCode: String(status), error, message } });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const down = { status: 500, text: '<html>erro</html>' };
const net = { network: true };

const row = (n, extra = {}) => ({
  id: P(n), dono_id: UID, mesa_id: null, nome: `Personagem ${n}`, conceito: '', ficha: {}, descricao: '', historia: '', background: '', anotacoes: '',
  imagem_path: null, imagem_pos: null, atualizado_em: '2026-12-09T00:00:00Z', status: 'rascunho', revisao_nota: '', resumo: {}, ...extra,
});
const arq = (n, extra = {}) => ({ id: `00000000-0000-4000-8000-0000000000c${n}`, mesa_id: null, personagem_id: P(1), dono_id: UID, nome: `arquivo${n}.png`, storage_path: `${P(1)}/anexo-1-arquivo${n}.png`, bucket: 'personagens', tipo: 'image/png', url: null, categoria: 'anexo-jogador', criado_em: '2026-12-09T00:00:00Z', ...extra });
const link = (n, url, extra = {}) => arq(n, { nome: `link${n}`, storage_path: null, bucket: null, tipo: 'link', url, categoria: 'link-jogador', ...extra });
const signed = (path) => ok({ signedURL: `/object/sign/personagens/${path}?token=t` });
const uploaded = (path) => ok({ Id: '11111111-1111-4111-8111-111111111111', Key: `personagens/${path}` });
const removed = ok([{ name: 'x' }]);
const png = { name: 'foto.PNG', type: 'image/png', bytes: [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff, 0x0d, 0x0a, 0x2d, 0x2d] };
const file = (name, type = 'application/pdf') => ({ name, type, bytes: [0x25, 0x50, 0x44, 0x46, 0x2d, 0x31, 0x0a, 0x80, 0xfe] });

export async function buildCharacterFilesCases({ srcDir, postgrest, storage, transform }) {
  const code = await pageScript(srcDir, transform, GUARDS);
  const env = { PostgrestClient: postgrest.PostgrestClient, StorageClient: storage.StorageClient, code };
  const cases = [];
  const add = async (name, id, responses, actions = [], extra = {}) => {
    const scenario = { query: { id }, responses, actions, now: NOW, ...extra };
    cases.push({ name, scenario, out: await runScenario(env, scenario) });
  };
  const id1 = P(1);
  const base = (rowExtra = {}, extra = {}) => ({ pers: ok([row(1, rowExtra)]), lista: ok([]), ...extra });
  const withImage = (rowExtra = {}, extra = {}) => base({ imagem_path: `${id1}/r.png`, ...rowExtra }, { assina: signed(`${id1}/r.png`), ...extra });

  // ---- o retrato ao abrir
  await add('retrato/sem-retrato', id1, base());
  await add('retrato/dono-rascunho', id1, withImage());
  await add('retrato/enviado-nao-edita', id1, withImage({ status: 'enviado' }));
  await add('retrato/aprovado', id1, withImage({ status: 'aprovado' }));
  await add('retrato/de-outro-dono', id1, withImage({ dono_id: OTHER }));
  await add('retrato/url-recusada', id1, withImage({}, { assina: storageErr(400, 'Not Found', 'Object not found') }));
  await add('retrato/url-500', id1, withImage({}, { assina: down }));
  await add('retrato/url-rede', id1, withImage({}, { assina: net }));
  await add('retrato/caminho-vazio', id1, base({ imagem_path: '' }));
  const positions = [['x-y-z', { x: 30, y: 70, z: 1.5 }], ['so-x', { x: 10 }], ['vazio', {}], ['nulos', { x: null, y: null, z: null }], ['zeros', { x: 0, y: 0, z: 0 }], ['textos', { x: '10', y: '20%', z: '2' }], ['lista', [1, 2]], ['texto', 'abc'], ['numero', 5], ['verdadeiro', true], ['decimais', { x: 12.5, y: 0.1, z: 1e21 }], ['pequeno', { x: 1e-7, y: -3, z: 0.05 }], ['objeto-dentro', { x: {}, y: [1], z: true }]];
  for (const [n, pos] of positions) await add(`enquadramento/${n}`, id1, withImage({ imagem_pos: pos }));
  await add('enquadramento/nulo', id1, withImage({ imagem_pos: null }));

  // ---- a lista de arquivos ao abrir
  await add('lista/vazia', id1, base());
  await add('lista/completa', id1, base({}, { lista: ok([arq(1), link(2, 'https://exemplo.invalid/a?b=1&c=2'), arq(3, { tipo: 'application/pdf', nome: 'Ficha <b>"x"</b> & y.pdf' }), arq(4, { tipo: null }), arq(5, { tipo: 'texto' }), arq(6, { bucket: null }), arq(7, { bucket: 'mesa' }), arq(8, { tipo: 'a/b/c' })]) }));
  await add('lista/links', id1, base({}, { lista: ok([link(1, '  https://a.b/c  '), link(2, 'HTTP://A.B'), link(3, 'ftp://a.b'), link(4, 'javascript:alert(1)'), link(5, 'https://a.b/"x"&<y>'), link(6, ' ')]) }));
  await add('lista/de-outro-dono', id1, base({ dono_id: OTHER }, { lista: ok([arq(1), link(2, 'https://a.b')]) }));
  await add('lista/nomes-nulos', id1, base({}, { lista: ok([arq(1, { nome: null }), link(2, 'https://a.b', { nome: null }), arq(3, { storage_path: null })]) }));
  await add('lista/erro-500', id1, base({}, { lista: down }));
  await add('lista/erro-rls', id1, base({}, { lista: pgErr(403, '42501', 'permission denied for table arquivos') }));
  await add('lista/erro-rede', id1, base({}, { lista: net }));
  await add('lista/erro-html', id1, base({}, { lista: pgErr(400, '22P02', '<b>&"x"</b>') }));
  await add('lista/ids-esquisitos', 'a b&c', { pers: ok([row(1, { id: 'a b&c' })]), lista: ok([]) });

  // ---- enviar o retrato
  const up = (path) => ({ envia: uploaded(path) });
  const NEW = `${id1}/retrato-${NOW}`;
  await add('enviar-retrato/ok', id1, base({}, { ...up(`${NEW}.png`), atualiza: ok([], 204), assina: signed(`${NEW}.png`) }), [{ do: 'subirRetrato', file: png }]);
  await add('enviar-retrato/ok-update-204', id1, base({}, { ...up(`${NEW}.png`), atualiza: { status: 204, text: '' }, assina: signed(`${NEW}.png`) }), [{ do: 'subirRetrato', file: png }]);
  for (const [n, name] of [['sem-extensao', 'foto'], ['ponto-no-fim', 'foto.'], ['maiusculas', 'FOTO.JPG'], ['varios-pontos', 'a.b.WebP'], ['espaco', 'minha foto.png'], ['so-ponto', '.gif']]) {
    const ext = (name.split('.').pop() || 'jpg').toLowerCase();
    await add(`enviar-retrato/nome-${n}`, id1, base({}, { ...up(`${NOW}`), atualiza: { status: 204, text: '' }, assina: signed(`${id1}/retrato-${NOW}.${ext}`) }), [{ do: 'subirRetrato', file: { ...png, name } }]);
  }
  await add('enviar-retrato/tipo-vazio', id1, base({}, { ...up('x'), atualiza: { status: 204, text: '' }, assina: signed('x') }), [{ do: 'subirRetrato', file: { ...png, type: '' } }]);
  await add('enviar-retrato/recusado-403', id1, base({}, { envia: storageErr(403, 'Unauthorized', 'new row violates row-level security policy') }), [{ do: 'subirRetrato', file: png }]);
  await add('enviar-retrato/grande-413', id1, base({}, { envia: storageErr(413, 'Payload too large', 'The object exceeded the maximum allowed size') }), [{ do: 'subirRetrato', file: png }]);
  await add('enviar-retrato/500', id1, base({}, { envia: down }), [{ do: 'subirRetrato', file: png }]);
  await add('enviar-retrato/rede', id1, base({}, { envia: net }), [{ do: 'subirRetrato', file: png }]);
  await add('enviar-retrato/update-recusado-nao-aparece', id1, base({}, { ...up('x'), atualiza: pgErr(403, '42501', 'rls'), assina: signed('x') }), [{ do: 'subirRetrato', file: png }]);
  await add('enviar-retrato/sem-url-assinada', id1, base({}, { ...up('x'), atualiza: { status: 204, text: '' }, assina: storageErr(400, 'Not Found', 'Object not found') }), [{ do: 'subirRetrato', file: png }]);

  // ---- excluir o retrato
  const pathR = `${id1}/r.png`;
  await add('excluir-retrato/ok', id1, withImage({}, { remove: removed, atualiza: { status: 204, text: '' } }), [{ do: 'excluirRetrato', path: pathR }]);
  await add('excluir-retrato/recusado', id1, withImage({}, { remove: storageErr(403, 'Unauthorized', 'permission denied') }), [{ do: 'excluirRetrato', path: pathR }]);
  await add('excluir-retrato/rede', id1, withImage({}, { remove: net }), [{ do: 'excluirRetrato', path: pathR }]);
  await add('excluir-retrato/500', id1, withImage({}, { remove: down }), [{ do: 'excluirRetrato', path: pathR }]);
  await add('excluir-retrato/update-recusado-nao-aparece', id1, withImage({}, { remove: removed, atualiza: pgErr(403, '42501', 'rls') }), [{ do: 'excluirRetrato', path: pathR }]);

  // ---- o enquadramento salvo (a barra de zoom)
  await add('posicao/zoom-2', id1, withImage({}, { atualiza: { status: 204, text: '' } }), [{ do: 'posicao', z: '2' }]);
  await add('posicao/zoom-decimal', id1, withImage({ imagem_pos: { x: 30, y: 70, z: 1.5 } }, { atualiza: { status: 204, text: '' } }), [{ do: 'posicao', z: '1.25' }]);
  await add('posicao/zoom-texto', id1, withImage({}, { atualiza: { status: 204, text: '' } }), [{ do: 'posicao', z: 'abc' }]);
  await add('posicao/zoom-zero', id1, withImage({}, { atualiza: { status: 204, text: '' } }), [{ do: 'posicao', z: '0' }]);
  await add('posicao/zoom-vazio', id1, withImage({}, { atualiza: { status: 204, text: '' } }), [{ do: 'posicao', z: '' }]);
  await add('posicao/recusada-nao-aparece', id1, withImage({}, { atualiza: pgErr(403, '42501', 'rls') }), [{ do: 'posicao', z: '2' }]);
  await add('posicao/rede-nao-aparece', id1, withImage({}, { atualiza: net }), [{ do: 'posicao', z: '2' }]);

  // ---- enviar um anexo
  const A = (name) => `${id1}/anexo-${NOW}-${name}`;
  const after = [ok([]), ok([arq(1)])];
  await add('anexo/ok', id1, base({}, { envia: uploaded(A('ficha.pdf')), registra: ok({}, 201), lista: after }), [{ do: 'subirArquivo', file: file('ficha.pdf') }]);
  await add('anexo/com-mesa', id1, base({ mesa_id: M1 }, { mesa: ok([{ id: M1, nome: 'M', mestre_id: OTHER, xp_inicial: 0 }]), xp: ok([]), envia: uploaded('x'), registra: ok({}, 201), lista: after }), [{ do: 'subirArquivo', file: file('ficha.pdf'), mesaId: M1 }]);
  await add('anexo/nome-com-espacos-e-acentos', id1, base({}, { envia: uploaded('x'), registra: ok({}, 201), lista: after }), [{ do: 'subirArquivo', file: file('Ficha do Kael (v2) ção.pdf') }]);
  await add('anexo/nome-so-simbolos', id1, base({}, { envia: uploaded('x'), registra: ok({}, 201), lista: after }), [{ do: 'subirArquivo', file: file('***') }]);
  await add('anexo/tipo-vazio', id1, base({}, { envia: uploaded('x'), registra: ok({}, 201), lista: after }), [{ do: 'subirArquivo', file: file('a.bin', '') }]);
  await add('anexo/envio-recusado', id1, base({}, { envia: storageErr(403, 'Unauthorized', 'new row violates row-level security policy') }), [{ do: 'subirArquivo', file: file('a.pdf') }]);
  await add('anexo/envio-rede', id1, base({}, { envia: net }), [{ do: 'subirArquivo', file: file('a.pdf') }]);
  await add('anexo/registro-recusado', id1, base({}, { envia: uploaded('x'), registra: pgErr(403, '42501', 'new row violates row-level security policy for table "arquivos"') }), [{ do: 'subirArquivo', file: file('a.pdf') }]);
  await add('anexo/registro-rede', id1, base({}, { envia: uploaded('x'), registra: net }), [{ do: 'subirArquivo', file: file('a.pdf') }]);
  await add('anexo/duas-vezes-o-mesmo-nome', id1, base({}, { envia: [storageErr(409, 'Duplicate', 'The resource already exists'), uploaded('x')], registra: ok({}, 201), lista: after }), [{ do: 'subirArquivo', file: file('a.pdf') }, { do: 'subirArquivo', file: file('a.pdf') }]);

  // ---- adicionar um link
  const added = { registra: ok({}, 201), lista: [ok([]), ok([link(1, 'https://a.b/c')])] };
  await add('link/ok', id1, base({}, added), [{ do: 'subirLink', url: 'https://a.b/c', nome: 'Meu link' }]);
  await add('link/sem-nome', id1, base({}, added), [{ do: 'subirLink', url: 'https://a.b/c', nome: '' }]);
  await add('link/nome-so-branco', id1, base({}, added), [{ do: 'subirLink', url: 'https://a.b/c', nome: '  \t ' }]);
  await add('link/nome-com-bordas', id1, base({}, added), [{ do: 'subirLink', url: 'https://a.b/c', nome: '  Mapa  ' }]);
  await add('link/url-com-bordas', id1, base({}, added), [{ do: 'subirLink', url: '  https://a.b/c  ', nome: 'x' }]);
  await add('link/maiusculas', id1, base({}, added), [{ do: 'subirLink', url: 'HTTPS://A.B/C', nome: 'x' }]);
  await add('link/com-mesa', id1, base({ mesa_id: M1 }, { ...added, mesa: ok([{ id: M1, nome: 'M', mestre_id: OTHER, xp_inicial: 0 }]), xp: ok([]) }), [{ do: 'subirLink', url: 'https://a.b/c', nome: 'x', mesaId: M1 }]);
  for (const [n, url] of [['ftp', 'ftp://a.b'], ['javascript', 'javascript:alert(1)'], ['sem-esquema', 'a.b/c'], ['vazio', ''], ['so-branco', '   '], ['https-colado', 'https:/a.b'], ['espaco-no-meio', 'https ://a.b']]) {
    await add(`link/invalido-${n}`, id1, base({}, added), [{ do: 'subirLink', url, nome: 'x' }]);
  }
  await add('link/recusado', id1, base({}, { registra: pgErr(403, '42501', 'new row violates row-level security policy for table "arquivos"') }), [{ do: 'subirLink', url: 'https://a.b/c', nome: 'x' }]);
  await add('link/rede', id1, base({}, { registra: net }), [{ do: 'subirLink', url: 'https://a.b/c', nome: 'x' }]);

  // ---- abrir e remover
  const listed = [arq(1), link(2, 'https://a.b/c'), arq(3, { bucket: 'mesa', storage_path: 'm/z.pdf', tipo: 'application/pdf' })];
  await add('abrir/anexo', id1, base({}, { lista: ok(listed), assina: signed('x') }), [{ do: 'abrir', index: 0 }]);
  await add('abrir/de-outro-balde', id1, base({}, { lista: ok(listed), assina: signed('m/z.pdf') }), [{ do: 'abrir', index: 1 }]);
  await add('abrir/recusado', id1, base({}, { lista: ok(listed), assina: storageErr(400, 'Not Found', 'Object not found') }), [{ do: 'abrir', index: 0 }]);
  await add('abrir/rede', id1, base({}, { lista: ok(listed), assina: net }), [{ do: 'abrir', index: 0 }]);
  const gone = [ok(listed), ok(listed.slice(1))];
  await add('remover/anexo-confirmado', id1, base({}, { lista: gone, remove: removed, apaga: { status: 204, text: '' } }), [{ do: 'remover', index: 0 }], { confirm: [true] });
  await add('remover/link-confirmado', id1, base({}, { lista: gone, apaga: { status: 204, text: '' } }), [{ do: 'remover', index: 1 }], { confirm: [true] });
  await add('remover/de-outro-balde', id1, base({}, { lista: gone, remove: removed, apaga: { status: 204, text: '' } }), [{ do: 'remover', index: 2 }], { confirm: [true] });
  await add('remover/nao-confirmado', id1, base({}, { lista: ok(listed) }), [{ do: 'remover', index: 0 }], { confirm: [false] });
  await add('remover/arquivo-nao-sai-mas-a-linha-sim', id1, base({}, { lista: gone, remove: storageErr(403, 'Unauthorized', 'denied'), apaga: { status: 204, text: '' } }), [{ do: 'remover', index: 0 }], { confirm: [true] });
  await add('remover/linha-recusada-nao-aparece', id1, base({}, { lista: ok(listed), remove: removed, apaga: pgErr(403, '42501', 'rls') }), [{ do: 'remover', index: 0 }], { confirm: [true] });
  await add('remover/rede', id1, base({}, { lista: ok(listed), remove: net, apaga: net }), [{ do: 'remover', index: 0 }], { confirm: [true] });

  return { cases, uid: UID, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, now: NOW };
}
