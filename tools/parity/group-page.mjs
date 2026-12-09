// group-page.mjs · o corpo da aba Grupo da mesa (src/pages/mesa/grupo.astro) na referência de paridade: o que a
// leitura pede ao Supabase e o HTML que ela escreve (tarefa G-F6, corte (a)), e o que cada clique pede, pergunta e
// repinta (corte (b): `steps`, os botões dos cartões e dos membros e os três diálogos).
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA a parte `<script>`
// do `grupo.astro`, tira os `import` e o `main();` do fim, e a EXECUTA de verdade (`main`, que chama o
// `pintarPersonagens`, o `lerOutros`, o `cardDeFora`, o `pintarPassivos`, o `pintarVisao`, o `atualizarCache` e o
// `pintarMembros`) num documento de mentira, contra o `@supabase/postgrest-js` e o `@supabase/storage-js` reais
// com o `fetch` trocado por um que responde o que o cenário manda e anota o pedido. As peças que o script importa
// vêm da fonte, num pacote do esbuild feito na hora: `esc`, `avatarHTML`, `urlsImagens`, `nomesDe` e `u` do
// `mesa-core.ts`, `resumoFicha` e `resumoParaBanco` do `mesa-ficha.ts` (o motor de verdade) e o
// `avisoDosFisicosCompartilhados`. O pacote é carregado de novo a cada cenário (os caches de nome e de URL
// assinada começam vazios). O `abrirMesa` devolve o contexto do cenário (a abertura é da F5, `table-open.json`).
// As fichas dos cenários são as do lote de `sheets.json`. Saem, por cenário:
//
//   requests   o que a página pediu, por rota (as fichas, a contagem, o grupo visível, os membros, os nomes, as
//              URLs assinadas e a gravação do resumo): método, endereço, cabeçalhos e corpo;
//   dom        o HTML de cada caixa (`pers-grade`, `aviso-fichas`, `passivos`, `visao`, `membros`), o que está
//              escondido (as seções e os botões de vaga), o XP inicial e a caixa de gravar os vereditos;
//   dialogs    os `uiAviso`, `uiConfirmar`, `uiErro` e `uiPerguntar`, com os argumentos, na ordem;
//   modal      os três diálogos fixos (aberto, título, dica, lista, botão, erro do código) e o `location.href`.
//
// Os cliques (`steps`) acham o botão no HTML que a página escreveu: o documento de mentira lê os atributos das
// tags do `innerHTML` (só o que os seletores do `grupo.astro` pedem: `[data-x]`, `[data-act="..."]`, `.at-item`) e
// guarda o ouvinte que a página pôs em cada um; clicar chama esse ouvinte. As respostas das perguntas vêm de
// `answers`, na ordem.

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const FILE = 'src/pages/mesa/grupo.astro';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const UID = '00000000-0000-4000-8000-000000000001';
const OTHER = '00000000-0000-4000-8000-0000000000ff';
const U = (n) => `00000000-0000-4000-8000-0000000000e${n}`;
const M1 = '00000000-0000-4000-8000-0000000000a1';
const P = (n) => `00000000-0000-4000-8000-0000000000d${n}`;

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

const INJECTED = [
  'abrirMesa', 'copiarTexto', 'u', 'esc', 'avatarHTML', 'urlsImagens', 'nomesDe', 'semMigracao14',
  'resumoFicha', 'resumoParaBanco', 'avisoDosFisicosCompartilhados', 'uiAviso', 'uiConfirmar', 'uiErro',
  'uiPerguntar', 'document', 'location', 'setTimeout',
];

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
    ".select('id, nome, conceito, dono_id, status, imagem_path, imagem_pos, ficha, revisao_nota, vaga, codigo_vaga, resumo') .eq('mesa_id', ID).order('nome', { ascending: true })",
    ".select('id, nome, conceito, dono_id, status, imagem_path, ficha, revisao_nota') .eq('mesa_id', ID).order('nome', { ascending: true })",
    "SB.rpc('grupo_visivel', { p_mesa: ID })",
    "SB.from('mesa_membros').select('papel, user_id').eq('mesa_id', ID) .order('entrou_em', { ascending: true })",
    "SB.from('personagens').select('dono_id, vaga').eq('mesa_id', ID)",
    "SB.from('personagens').update({ resumo: novo }).eq('id', p.id)",
    "const abertos = fora.filter((p: any) => p.nivel === 'tudo')",
    "if (MESTRE) { pintarPassivos(data, resumos, nomes); pintarVisao(data, resumos, nomes); }",
    "await Promise.all([pintarPersonagens(), pintarMembros(ctx.mesa.mestre_id)]);",
  ];
  for (const g of guards) if (!squeezed.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);
  code = code.replace(/^\s*import .*$/gm, '');
  if (!/\n\s*main\(\);\s*$/.test(code)) throw new Error(`${FILE}: o <script> não termina em main();`);
  code = code.replace(/\n\s*main\(\);\s*$/, '\n');
  code = (await transform(code, { loader: 'ts', target: 'es2022' })).code;
  return code;
}

/** As peças que o script importa, da fonte, num pacote só (gravado em `out`). */
async function bundleHelpers(srcDir, out) {
  const require = createRequire(path.join(srcDir, 'package.json'));
  const esbuild = require('esbuild');
  const entry = [
    "export { esc, avatarHTML, urlsImagens, nomesDe, u, semMigracao14, copiarTexto } from './src/lib/mesa-core';",
    "export { resumoFicha, resumoParaBanco } from './src/lib/mesa-ficha';",
    "export { avisoDosFisicosCompartilhados } from './src/lib/grupo-visivel';",
  ].join('\n');
  const r = await esbuild.build({
    stdin: { contents: entry, resolveDir: srcDir, loader: 'ts' },
    bundle: true, format: 'esm', platform: 'neutral', write: false, logLevel: 'error',
    define: { 'import.meta.env': '{"BASE_URL":"/centelha/"}' }, mainFields: ['module', 'main'],
  });
  fs.writeFileSync(out, r.outputFiles[0].text);
  return out;
}

const unescapeHtml = (t) => t.replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');

/** As tags de um HTML, com os atributos (sem as entidades). */
function tagsOf(html) {
  const out = [];
  for (const m of html.matchAll(/<([a-zA-Z][\w-]*)\b([^>]*)>/g)) {
    const attrs = {};
    for (const a of m[2].matchAll(/([\w-]+)="([^"]*)"/g)) attrs[a[1]] = unescapeHtml(a[2]);
    out.push({ tag: m[1], attrs });
  }
  return out;
}

/** O seletor do `grupo.astro` casa com a tag? (`[data-x]`, `[data-x="v"]`, `.classe`). */
function matches(sel, t) {
  let m = sel.match(/^\[([\w-]+)(?:="([^"]*)")?\]$/);
  if (m) return m[1] in t.attrs && (m[2] === undefined || t.attrs[m[1]] === m[2]);
  m = sel.match(/^\.([\w-]+)$/);
  if (m) return (t.attrs.class ?? '').split(/\s+/).includes(m[1]);
  throw new Error(`seletor que o gerador não conhece: ${sel}`);
}

class El {
  constructor(id, attrs = {}) {
    this.id = id;
    this._html = '';
    this.made = [];
    this.textContent = '';
    this.hidden = false;
    this.value = '';
    this.checked = false;
    this.disabled = false;
    this.open = false;
    this.onclick = null;
    this.onkeydown = null;
    this.attrs = attrs;
    this.dataset = Object.fromEntries(Object.entries(attrs).filter(([k]) => k.startsWith('data-'))
      .map(([k, v]) => [k.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase()), v]));
    this.handlers = {};
    const classes = new Set((attrs.class ?? '').split(/\s+/).filter(Boolean));
    this.classList = { add: (c) => classes.add(c), remove: (c) => classes.delete(c), contains: (c) => classes.has(c) };
  }

  get innerHTML() { return this._html; }
  // a repintura troca os botões: os de antes saem
  set innerHTML(h) { this._html = h; this.made = []; }
  addEventListener(type, fn) { this.handlers[type] = fn; }
  querySelectorAll(sel) {
    const found = tagsOf(this._html).filter((t) => matches(sel, t)).map((t) => new El(null, t.attrs));
    for (const f of found) f.sel = sel;
    this.made.push(...found);
    return found;
  }
  querySelector() { return null; }
  closest() { return null; }
  setAttribute() {}
  showModal() { this.open = true; }
  close() { this.open = false; }
  click() { this.handlers.click?.({}); this.onclick?.({}); }
}

const ROUTES = [
  // as mudanças do corte (b)
  ['approve', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/aprovar_ficha')],
  ['return', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/devolver_ficha')],
  ['reopen', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/reabrir_ficha')],
  ['newcode', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/regerar_codigo_vaga')],
  ['release', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/liberar_ficha')],
  ['assign', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/atribuir_ficha')],
  ['createslot', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/criar_vaga')],
  ['claim', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/reivindicar_ficha')],
  ['delete', (m, u) => m === 'DELETE' && u.includes('/rest/v1/personagens?')],
  ['role', (m, u) => m === 'PATCH' && u.includes('/rest/v1/mesa_membros?')],
  ['remove', (m, u) => m === 'DELETE' && u.includes('/rest/v1/mesa_membros?')],
  // corte (c): o XP inicial e a gravação dos vereditos
  ['table', (m, u) => m === 'PATCH' && u.includes('/rest/v1/mesas?')],
  ['counts', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?select=dono_id')],
  ['chars', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?')],
  ['cache', (m, u) => m === 'PATCH' && u.includes('/rest/v1/personagens?')],
  ['group', (m, u) => m === 'POST' && u.includes('/rest/v1/rpc/grupo_visivel')],
  ['members', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_membros?')],
  ['names', (m, u) => m === 'GET' && u.includes('/rest/v1/profiles?')],
  ['sign', (m, u) => m === 'POST' && u.includes('/storage/v1/object/sign/personagens')],
];

const IDS = [
  'pers-grade', 'aviso-fichas', 'passivos', 'visao', 'membros', 'nova-vaga', 'assumir-cod', 'novo-pers',
  'sec-passivos', 'sec-visao', 'sec-xp', 'sec-gravar', 'xp-inicial', 'gravar-lances',
  'xp-salvar', 'xp-salvo', 'gravar-salvo',
  'vaga-dlg', 'vg-rotulo', 'vg-nome', 'vg-conceito', 'vg-cancelar', 'vg-criar',
  'atrib-dlg', 'at-titulo', 'at-dica', 'at-lista', 'at-cancelar', 'at-ok',
  'cod-dlg', 'cd-codigo', 'cd-erro', 'cd-cancelar', 'cd-ok',
];
// o que nasce escondido no HTML da página
const BORN_HIDDEN = ['nova-vaga', 'sec-passivos', 'sec-visao', 'sec-xp', 'sec-gravar', 'cd-erro'];

async function runScenario({ PostgrestClient, StorageClient, code, helpersFile }, sc, n) {
  const H = await import(`${pathToFileURL(helpersFile).href}?caso=${n}`);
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
  const sb = { from: (t) => pg.from(t), rpc: (nm, a) => pg.rpc(nm, a), storage: { from: (b) => st.from(b) } };

  const els = new Map();
  const el = (id) => { if (!els.has(id)) { const e = new El(id); e.hidden = BORN_HIDDEN.includes(id); els.set(id, e); } return els.get(id); };
  for (const id of IDS) el(id);
  el('pers-grade').innerHTML = '<p class="vazio">Carregando…</p>';
  const document = { getElementById: el, querySelectorAll: () => [], querySelector: () => null };
  const location = { href: '', origin: 'https://exemplo.invalid' };
  const ctx = { sb, id: sc.ctx.id ?? M1, ehMestre: sc.ctx.mestre, user: { id: UID }, mesa: sc.ctx.mesa };
  el('at-ok').disabled = true;
  const dialogs = [];
  const answers = [...(sc.answers ?? [])];
  const say = (kind) => async (...a) => {
    dialogs.push({ kind, args: a });
    if (kind === 'confirmar') return answers.length ? answers.shift() : false;
    if (kind === 'perguntar') return answers.length ? answers.shift() : null;
    return undefined;
  };
  const factory = new AsyncFunction(...INJECTED, code + '\nreturn main;');
  const main = await factory(
    async () => ctx, async () => true, H.u, H.esc, H.avatarHTML, H.urlsImagens, H.nomesDe, H.semMigracao14,
    H.resumoFicha, H.resumoParaBanco, H.avisoDosFisicosCompartilhados, say('aviso'), say('confirmar'), say('erro'),
    say('perguntar'), document, location, () => 0,
  );
  let threw = null;
  // o `atualizarCache` corre sem `await` no fim do `pintarPersonagens` (e os cliques, sem ninguém esperar): deixa
  // tudo terminar
  const settle = async () => { for (let i = 0; i < 40; i++) await new Promise((ok) => setImmediate(ok)); };
  try {
    await main();
    await settle();
    for (const step of sc.steps ?? []) {
      if (step.click) {
        const live = el(step.in ?? 'pers-grade').made.filter((b) => b.sel === step.click && b.handlers.click);
        const b = live[step.nth ?? 0];
        if (!b) throw new Error(`não achei o botão ${step.click} (${step.nth ?? 0}) em ${step.in ?? 'pers-grade'}`);
        b.click();
      } else if (step.press) {
        el(step.press).click();
      } else if (step.fill) {
        for (const [id, v] of Object.entries(step.fill)) el(id).value = v;
      } else if (step.pick !== undefined) {
        const items = el('at-lista').made.filter((b) => b.handlers.click);
        if (!items[step.pick]) throw new Error(`não achei o item ${step.pick} do atribuir`);
        items[step.pick].click();
      } else if (step.check !== undefined) {
        el('gravar-lances').checked = step.check;
        el('gravar-lances').handlers.change?.({});
      } else if (step.enter) {
        el(step.enter).onkeydown?.({ key: 'Enter', preventDefault() {} });
      } else throw new Error(`passo que o gerador não conhece: ${JSON.stringify(step)}`);
      await settle();
    }
  } catch (e) { threw = String(e?.message ?? e); }
  const dom = {
    grade: el('pers-grade').innerHTML,
    aviso: el('aviso-fichas').innerHTML,
    passivos: el('passivos').innerHTML,
    visao: el('visao').innerHTML,
    membros: el('membros').innerHTML,
    hidden: Object.fromEntries(['nova-vaga', 'assumir-cod', 'sec-passivos', 'sec-visao', 'sec-xp', 'sec-gravar'].map((id) => [id, el(id).hidden])),
    xp: el('xp-inicial').value,
    gravar: el('gravar-lances').checked,
    // o "Salvo" e o "Gravando"/"Desligado" (o `setTimeout` que os apaga não corre aqui)
    xpSalvo: el('xp-salvo').textContent,
    gravarSalvo: el('gravar-salvo').textContent,
  };
  const modal = {
    vaga: el('vaga-dlg').open, atrib: el('atrib-dlg').open, cod: el('cod-dlg').open,
    atTitulo: el('at-titulo').textContent, atDica: el('at-dica').textContent, atLista: el('at-lista').innerHTML,
    atOk: el('at-ok').disabled, cdErro: el('cd-erro').hidden ? null : el('cd-erro').textContent,
    href: location.href,
  };
  return { requests, dom, dialogs, modal, threw };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const signed = (items) => ok(items.map((i) => (i === null ? { error: 'Object not found', path: 'x', signedURL: null } : { error: null, path: i, signedURL: `/object/sign/personagens/${i}?token=t-${i.replace(/\W/g, '')}` })));

/** Os cenários. `sheets`: as fichas do lote (`{ id, ficha }`). */
function scenarios(sheets) {
  const pick = (id) => {
    const s = sheets.find((x) => x.id === id) ?? sheets.find((x) => x.id.startsWith(id));
    if (!s) throw new Error(`group-page: não achei a ficha ${id} no lote`);
    return structuredClone(s.ficha);
  };
  const groups = [...new Set(sheets.map((s) => s.grupo))];
  const firstOf = (g) => structuredClone(sheets.find((s) => s.grupo === g).ficha);
  const kael = firstOf(groups[0]);
  const others = groups.slice(1, 4).map(firstOf);
  const [b, c, d] = [others[0] ?? kael, others[1] ?? kael, others[2] ?? kael];
  const mesa = (extra = {}) => ({ id: M1, nome: 'Mesa do Norte', mestre_id: UID, xp_inicial: 120, gravar_lances: false, ...extra });
  const char = (n, extra = {}) => ({
    id: P(n), nome: `Personagem ${n}`, conceito: '', dono_id: U(n), status: 'rascunho', imagem_path: null, imagem_pos: null,
    ficha: {}, revisao_nota: null, vaga: null, codigo_vaga: null, resumo: null, ...extra,
  });
  const member = (user, papel) => ({ papel, user_id: user });
  const profiles = (pairs) => ok(pairs.map(([id, nome]) => ({ id, nome })));
  const sc = [];
  const add = (name, s) => sc.push({ name, ...s });

  // ---- o mestre ----
  const fullChars = [
    char(1, { nome: 'Bruno', conceito: 'Batedor', status: 'enviado', ficha: kael, imagem_path: `${U(1)}/bruno.png` }),
    char(2, { nome: 'Ágata', status: 'aprovado', ficha: b, revisao_nota: 'Faltou a Arte <b>',
      resumo: { pv: 1 } }),
    char(3, { nome: 'ana', status: 'enviado', ficha: c, dono_id: UID, imagem_path: `${U(3)}/sem-arquivo.png` }),
    char(4, { nome: 'Vaga do arqueiro', dono_id: null, vaga: 'Arqueiro & cia', codigo_vaga: 'A1B2C3', ficha: d }),
    char(5, { nome: null, conceito: 'Sem ficha', ficha: {}, status: 'outro' }),
    char(6, { nome: 'Zed', ficha: null, vaga: '', codigo_vaga: null, imagem_path: 'bestiario/lobo.jpg' }),
  ];
  const fullMembers = ok([member(UID, 'mestre'), member(U(1), 'jogador'), member(U(2), 'mestre'), member(U(9), 'jogador')]);
  const fullNames = profiles([[U(1), 'Bia <B>'], [U(2), 'Caio'], [UID, 'Eu'], [U(9), null]]);
  add('mestre/completo', {
    ctx: { mestre: true, mesa: mesa() },
    responses: {
      chars: ok(fullChars), counts: ok(fullChars.map((p) => ({ dono_id: p.dono_id, vaga: p.vaga }))),
      members: fullMembers, names: fullNames, sign: signed([`${U(1)}/bruno.png`, null]), cache: { status: 204, text: '' },
    },
  });
  add('mestre/promovido', {
    ctx: { mestre: true, mesa: mesa({ mestre_id: OTHER, xp_inicial: null, gravar_lances: true }) },
    responses: {
      chars: ok([char(1, { ficha: kael, dono_id: OTHER })]), counts: ok([{ dono_id: OTHER, vaga: null }]),
      members: ok([member(OTHER, 'mestre'), member(UID, 'mestre')]), names: profiles([[OTHER, 'Dona'], [UID, 'Eu']]),
      cache: { status: 204, text: '' },
    },
  });
  add('mestre/sem-colunas-de-gravar', {
    ctx: { mestre: true, mesa: { id: M1, nome: 'Velha', mestre_id: UID } },
    responses: { chars: ok([]), counts: ok([]), members: ok([member(UID, 'mestre')]), names: profiles([[UID, 'Eu']]) },
  });
  add('mestre/vazio', {
    ctx: { mestre: true, mesa: mesa({ gravar_lances: 'true', xp_inicial: '45' }) },
    responses: { chars: ok([]), counts: ok([]), members: ok([member(UID, 'mestre')]), names: profiles([[UID, 'Eu']]) },
  });
  add('mestre/erro-nas-fichas', {
    ctx: { mestre: true, mesa: mesa() },
    responses: { chars: pgErr(500, 'XX000', 'deu <ruim>'), counts: ok([]), members: ok([member(UID, 'mestre')]), names: profiles([[UID, 'Eu']]) },
  });
  add('mestre/antes-da-migracao-12', {
    ctx: { mestre: true, mesa: mesa() },
    responses: {
      chars: [pgErr(400, '42703', 'column personagens.vaga does not exist'), ok([char(1, { ficha: kael, status: 'aprovado' }), char(2, { status: 'enviado' })])],
      counts: ok([{ dono_id: U(1) }, { dono_id: U(2) }]), members: ok([member(UID, 'mestre'), member(U(1), 'jogador')]),
      names: profiles([[U(1), 'Bia'], [U(2), 'Caio'], [UID, 'Eu']]), cache: { status: 204, text: '' },
    },
  });
  add('mestre/so-fichas-em-branco', {
    ctx: { mestre: true, mesa: mesa() },
    responses: {
      chars: ok([char(1), char(2, { status: 'enviado', ficha: null })]), counts: ok([{ dono_id: U(1), vaga: null }]),
      members: ok([member(UID, 'mestre')]), names: profiles([[U(1), 'Bia'], [UID, 'Eu']]),
    },
  });
  add('mestre/erro-nos-membros', {
    ctx: { mestre: true, mesa: mesa() },
    responses: { chars: ok([]), counts: ok([]), members: pgErr(401, 'PGRST301', 'JWT <expired>'), names: profiles([]) },
  });
  add('mestre/membros-sem-perfil', {
    ctx: { mestre: true, mesa: mesa() },
    responses: { chars: ok([]), counts: pgErr(500, 'XX000', 'x'), members: ok([member(U(1), 'jogador'), member(UID, 'mestre')]), names: pgErr(500, 'XX000', 'x') },
  });

  // ---- o jogador ----
  const mine = char(1, { nome: 'Meu', dono_id: UID, ficha: kael, status: 'aprovado' });
  const slot = char(2, { nome: 'Vaga', dono_id: null, vaga: 'Vaga do mago', codigo_vaga: 'Z9Y8X7', ficha: b });
  const seen = (n, nivel, extra = {}) => ({ id: P(n), nome: `Colega ${n}`, conceito: 'Conceito', dono_id: U(n), imagem_path: null, nivel, dados: {}, extra: null, ...extra });
  add('jogador/completo', {
    ctx: { mestre: false, mesa: mesa({ mestre_id: OTHER }) },
    responses: {
      chars: ok([mine, slot]),
      group: ok([
        { ...mine, nivel: 'nada' },
        seen(3, 'nada', { conceito: null, extra: { pv: 12 } }),
        seen(4, 'fisico', { dados: { forca: 3, destreza: '4', vigor: 2, aparencia: null, raca: 'elfo' }, extra: { energia: 7, ataque: '3d6+2', dano: '1d8', arma: 'Espada <longa>', defesa: 9, defBloqueio: 8, defesaSocial: 7, defesaMental: 6, soak: { impacto: 2, corte: 3, perfuracao: 1 }, resistPerf: 2, iniciativa: '2d6+1' } }),
        seen(5, 'fisico', { dados: { forca: 0, destreza: 0, vigor: 0 }, extra: { mana: 3, defesa: 0 } }),
        seen(6, 'fisico', { dados: { forca: 2 }, extra: { energia: 0, mana: null } }),
        seen(7, 'tudo', { dados: c, imagem_path: `${U(7)}/c.png` }),
      ]),
      members: ok([member(OTHER, 'mestre'), member(UID, 'jogador'), member(U(3), 'jogador')]),
      names: profiles([[OTHER, 'Mestra'], [U(3), 'Dani'], [U(4), 'Edu'], [U(5), 'Fê'], [U(6), 'Gil'], [U(7), 'Hugo']]),
      sign: signed([`${U(7)}/c.png`]), cache: { status: 204, text: '' },
    },
  });
  add('jogador/vazio', {
    ctx: { mestre: false, mesa: mesa({ mestre_id: OTHER }) },
    responses: { chars: ok([]), group: pgErr(404, 'PGRST202', 'function grupo_visivel does not exist'), members: ok([member(OTHER, 'mestre'), member(UID, 'jogador')]), names: profiles([[OTHER, 'Mestra'], [UID, 'Eu']]) },
  });
  add('jogador/so-os-de-fora', {
    ctx: { mestre: false, mesa: mesa({ mestre_id: OTHER }) },
    responses: { chars: ok([]), group: ok([seen(3, 'nada'), seen(4, 'tudo', { dados: kael })]), members: ok([member(UID, 'jogador')]), names: profiles([[U(3), 'Dani'], [U(4), 'Edu']]) },
  });
  add('jogador/vaga-sem-codigo', {
    ctx: { mestre: false, mesa: mesa({ mestre_id: OTHER }) },
    responses: { chars: ok([char(2, { dono_id: null, vaga: 'Vaga', codigo_vaga: null })]), group: ok([]), members: ok([]), names: profiles([]) },
  });

  // ---- os cliques (corte b) ----
  // A mesa do mestre: Bruno enviado (dono U1), Ágata aprovada (U2), a vaga com código, e os membros.
  const actChars = [
    char(1, { nome: 'Bruno', status: 'enviado', ficha: kael }),
    char(2, { nome: 'Ágata', status: 'aprovado', ficha: b, dono_id: U(2) }),
    char(4, { nome: 'Vaga do arqueiro', dono_id: null, vaga: 'Arqueiro', codigo_vaga: 'A1B2C3', ficha: d }),
  ];
  const actBase = () => ({
    chars: ok(actChars), counts: ok(actChars.map((p) => ({ dono_id: p.dono_id, vaga: p.vaga }))),
    members: ok([member(UID, 'mestre'), member(U(1), 'jogador'), member(U(2), 'mestre')]),
    names: profiles([[U(1), 'Bia <B>'], [U(2), 'Caio'], [UID, 'Eu']]), cache: { status: 204, text: '' },
  });
  const done = { status: 204, text: '' };
  const act = (name, steps, { answers = [], responses = {} } = {}) => add(`acao/${name}`, {
    ctx: { mestre: true, mesa: mesa() }, steps, answers, responses: { ...actBase(), ...responses },
  });
  act('aprovar', [{ click: '[data-ap]' }], { responses: { approve: done } });
  act('aprovar-com-erro', [{ click: '[data-ap]' }], { responses: { approve: pgErr(403, '42501', 'permission <denied>') } });
  act('devolver-sem-nota', [{ click: '[data-dev]' }], { answers: [''], responses: { return: done } });
  act('devolver-com-nota', [{ click: '[data-dev]' }], { answers: ['  Falta a Arte <b> '], responses: { return: done } });
  act('devolver-cancelado', [{ click: '[data-dev]' }], { answers: [null] });
  act('reabrir', [{ click: '[data-reab]' }], { answers: [true], responses: { reopen: done } });
  act('reabrir-cancelado', [{ click: '[data-reab]' }], { answers: [false] });
  act('excluir', [{ click: '[data-rm]' }], { answers: [true], responses: { delete: ok([{ id: P(1) }]) } });
  act('excluir-recusado', [{ click: '[data-rm]' }], { answers: [true], responses: { delete: ok([]) } });
  act('excluir-com-erro', [{ click: '[data-rm]', nth: 1 }], { answers: [true], responses: { delete: pgErr(500, 'XX000', 'deu ruim') } });
  act('novo-codigo', [{ click: '[data-novocod]' }], { answers: [true], responses: { newcode: done } });
  act('virar-vaga', [{ click: '[data-liberar]' }], { answers: [true], responses: { release: done } });
  act('atribuir', [{ click: '[data-atrib]' }, { pick: 1 }, { press: 'at-ok' }], { responses: { assign: done } });
  act('atribuir-sem-escolher', [{ click: '[data-atrib]' }, { press: 'at-ok' }, { press: 'at-cancelar' }]);
  act('atribuir-com-erro', [{ click: '[data-atrib]' }, { pick: 0 }, { press: 'at-ok' }], { responses: { assign: pgErr(400, 'P0001', 'ficha nao e vaga') } });
  act('promover', [{ click: '[data-act="papel"]', in: 'membros' }], { responses: { role: done } });
  act('rebaixar', [{ click: '[data-act="papel"]', in: 'membros', nth: 1 }], { responses: { role: done } });
  act('remover-membro', [{ click: '[data-act="remover"]', in: 'membros' }], { answers: [true], responses: { remove: done } });
  act('remover-membro-com-erro', [{ click: '[data-act="remover"]', in: 'membros' }], { answers: [true], responses: { remove: pgErr(403, '42501', 'nao pode') } });
  const fillSlot = { fill: { 'vg-rotulo': '  ', 'vg-nome': ' Lira ', 'vg-conceito': 'Bardo\t' } };
  act('criar-vaga-com-codigo', [{ press: 'nova-vaga' }, fillSlot, { press: 'vg-criar' }], { responses: { createslot: ok({ id: P(7), codigo_vaga: 'Q1W2E3' }) } });
  act('criar-vaga-sem-codigo', [{ press: 'nova-vaga' }, { fill: { 'vg-rotulo': 'Vaga do bardo' } }, { press: 'vg-criar' }], { responses: { createslot: ok({ id: P(7), codigo_vaga: '' }) } });
  act('criar-vaga-sem-migracao', [{ press: 'nova-vaga' }, { press: 'vg-criar' }], { responses: { createslot: pgErr(404, 'PGRST202', 'Could not find the function public.criar_vaga') } });
  act('criar-vaga-com-erro', [{ press: 'nova-vaga' }, { press: 'vg-criar' }], { responses: { createslot: pgErr(400, '23505', 'duplicada') } });
  act('criar-vaga-cancelada', [{ press: 'nova-vaga' }, { press: 'vg-cancelar' }]);

  // o XP inicial e a gravação dos vereditos (corte c)
  act('xp-salvo', [{ fill: { 'xp-inicial': ' 35 ' } }, { press: 'xp-salvar' }], { responses: { table: done } });
  act('xp-negativo-e-vazio', [{ fill: { 'xp-inicial': '-20' } }, { press: 'xp-salvar' }, { fill: { 'xp-inicial': '' } }, { press: 'xp-salvar' }, { fill: { 'xp-inicial': '12.5' } }, { press: 'xp-salvar' }, { fill: { 'xp-inicial': '1e2' } }, { press: 'xp-salvar' }], { responses: { table: done } });
  act('xp-sem-coluna', [{ fill: { 'xp-inicial': '40' } }, { press: 'xp-salvar' }], { responses: { table: pgErr(400, 'PGRST204', "Could not find the 'xp_inicial' column of 'mesas' in the schema cache") } });
  act('xp-com-erro', [{ press: 'xp-salvar' }], { responses: { table: pgErr(403, '42501', 'nao pode') } });
  act('gravar-liga', [{ check: true }], { responses: { table: done } });
  act('gravar-liga-e-desliga', [{ check: true }, { check: false }], { responses: { table: done } });
  act('gravar-sem-coluna', [{ check: true }], { responses: { table: pgErr(400, 'PGRST204', "Could not find the 'gravar_lances' column of 'mesas' in the schema cache") } });
  act('gravar-com-erro', [{ check: true }], { responses: { table: pgErr(500, 'XX000', 'deu ruim') } });

  // o jogador assume: pelo cartão da vaga e pelo código
  const pact = (name, steps, { answers = [], responses = {} } = {}) => add(`acao/${name}`, {
    ctx: { mestre: false, mesa: mesa({ mestre_id: OTHER }) }, steps, answers,
    responses: {
      chars: ok([slot]), group: ok([]), members: ok([member(OTHER, 'mestre'), member(UID, 'jogador')]),
      names: profiles([[OTHER, 'Mestra'], [UID, 'Eu']]), cache: { status: 204, text: '' }, ...responses,
    },
  });
  pact('assumir-no-cartao', [{ click: '[data-assumir]' }], { answers: [true], responses: { claim: ok(P(9)) } });
  pact('assumir-no-cartao-com-erro', [{ click: '[data-assumir]' }], { answers: [true], responses: { claim: pgErr(400, 'P0001', 'codigo invalido ou ja assumida') } });
  pact('assumir-no-cartao-cancelado', [{ click: '[data-assumir]' }], { answers: [false] });
  pact('assumir-por-codigo', [
    { press: 'assumir-cod' }, { press: 'cd-ok' }, { fill: { 'cd-codigo': ' zz9 ' } }, { press: 'cd-ok' },
    { fill: { 'cd-codigo': 'q1w2e3' } }, { enter: 'cd-codigo' },
  ], { responses: { claim: [pgErr(400, 'P0001', 'codigo invalido ou ja assumida'), ok(P(9))] } });
  pact('assumir-por-codigo-erros', [
    { press: 'assumir-cod' }, { fill: { 'cd-codigo': 'a' } }, { press: 'cd-ok' }, { press: 'cd-ok' }, { press: 'cd-ok' },
    { press: 'cd-ok' }, { press: 'cd-cancelar' },
  ], { responses: { claim: [
    pgErr(404, 'PGRST202', 'Could not find the function public.reivindicar_ficha'),
    pgErr(400, 'P0001', 'Entre na mesa antes de assumir'),
    pgErr(400, 'P0001', 'ERRO: algo: deu errado'),
    pgErr(400, 'P0001', 'codıgo invalido'),
  ] } });
  return sc;
}

export async function buildGroupPageCases({ srcDir, postgrest, storage, transform, sheets, scratch }) {
  const code = await pageScript(srcDir, transform);
  const helpersFile = await bundleHelpers(srcDir, path.join(scratch, 'group-page-helpers.mjs'));
  const cases = [];
  let n = 0;
  for (const s of scenarios(sheets)) {
    const out = await runScenario({ PostgrestClient: postgrest.PostgrestClient, StorageClient: storage.StorageClient, code, helpersFile }, s, n++);
    if (out.threw) throw new Error(`group-page ${s.name}: a página lançou: ${out.threw}`);
    cases.push({ name: s.name, scenario: { ctx: s.ctx, responses: s.responses, steps: s.steps ?? [], answers: s.answers ?? [] }, out });
  }
  return { uid: UID, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, cases };
}
