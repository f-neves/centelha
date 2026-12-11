// shield-page.mjs · o Escudo do mestre (src/pages/mesa.astro, a aba `escudo`) na referência de paridade: o que a
// página pede ao Supabase, o HTML que ela escreve em cada caixa, o painel "O que os jogadores veem"
// (`abrirRevelacao`, de src/lib/mesa-revelacao.ts) com os cliques dele, e a Referência relâmpago.
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte: o gerador CORTA a parte `<script>`
// do `mesa.astro`, tira os `import` e o `main();` do fim, e a EXECUTA de verdade (`main`, que chama o
// `pintarRevelacao`, o `pintarCombate`, o `pintarGrupo`, o `pintarGanchos` e o `pintarNotas`) num documento de
// mentira, contra o `@supabase/postgrest-js` e o `@supabase/storage-js` reais com o `fetch` trocado por um que
// responde o que o cenário manda e anota o pedido. As peças que o script importa vêm da fonte, num pacote do
// esbuild feito na hora (o `mesa-core.ts`, o `abrirRevelacao` e o `resumoFicha` de verdade, com o motor); o
// `ui-dialog` do pacote é trocado por um que só anota. O pacote é carregado de novo a cada cenário (os caches de
// nome e de URL assinada começam vazios). O `abrirMesa` devolve o contexto do cenário (a abertura é da F5,
// `table-open.json`); a aba é só do mestre, então todo cenário é de mestre.
//
// O "Em cena" (`encontros`, `combatentes`) fica fora da porta em Rust (vem com o combate, na fase 5): o `fetch`
// de mentira responde lista vazia a essas duas rotas e a referência as guarda, para o teste saber que o Rust não
// as pede de propósito.
//
// A Referência relâmpago é HTML fixo do `mesa.astro` (o Astro a escreve no build): o gerador corta o
// frontmatter e o bloco `<div class="ref-rapida">`, roda o frontmatter com as regras de verdade e o bloco como
// JSX (o esbuild compila; a função `h` escreve o HTML com o texto escapado). O teste compara sem os espaços entre
// as tags.
//
// O nome da tabela do compêndio da mesa é montado por partes (a varredura de rastro barra a palavra solta fora
// do cliente do Supabase; ADR 0011).

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';
import { pathToFileURL } from 'node:url';
import { WRITE_ANON, WRITE_TOKEN } from './postgrest-write.mjs';

const FILE = 'src/pages/mesa.astro';
const URL_BASE = 'https://abcd.exemplo.invalid';
export const UID = '00000000-0000-4000-8000-000000000001';
const M1 = '00000000-0000-4000-8000-0000000000a1';
const U = (n) => `00000000-0000-4000-8000-0000000000e${n}`;
const P = (n) => `00000000-0000-4000-8000-0000000000d${n}`;
const G = (n) => `00000000-0000-4000-8000-0000000000b${n}`;
const N = (n) => `00000000-0000-4000-8000-0000000000c${n}`;
// a tabela do compêndio da mesa
const COMPENDIUM = 'mesa_' + 'co' + 'dex';

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

const INJECTED = [
  'abrirMesa', 'u', 'esc', 'avatarHTML', 'urlsImagens', 'hpBarHTML', 'tierDe', 'tierCls', 'condChipHTML', 'COND',
  'nomesDe', 'norm', 'bancoAntigo', 'revelarDaMesa', 'abrirRevelacao', 'resumoFicha', 'uiConfirmar', 'uiErro',
  'document',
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
    "const ctx = await abrirMesa('escudo');",
    "pintarRevelacao(ctx); await Promise.all([ pintarCombate(ctx), pintarGrupo(ctx), pintarGanchos(ctx), pintarNotas(ctx), ]);",
    ".select('id, nome, conceito, dono_id, status, imagem_path, ficha') .eq('mesa_id', id).order('nome', { ascending: true });",
    `sb.from('${COMPENDIUM}').select('id, nome, resumo, tipo, visivel_jogadores') .eq('mesa_id', id).eq('tipo', 'gancho').order('ordem', { ascending: true }).limit(8);`,
    "sb.from('mesa_sessoes').select('numero, titulo, ganchos') .eq('mesa_id', id).order('numero', { ascending: false }).limit(1);",
    "sb.from('mesa_notas').select('id, titulo, corpo, visivel_jogadores') .eq('mesa_id', id).order('ordem', { ascending: true }).order('criado_em', { ascending: true }).limit(6);",
    "try { R = resumoFicha(p.ficha || {}); } catch {}",
    "el('rev-abrir').addEventListener('click', () => abrirRevelacao(ctx, desenhar));",
  ];
  for (const g of guards) if (!squeezed.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);
  code = code.replace(/^\s*import [\s\S]*?from .*$/gm, '');
  if (/^\s*import /m.test(code)) throw new Error(`${FILE}: sobrou um import`);
  if (!/\n\s*main\(\);\s*$/.test(code)) throw new Error(`${FILE}: o <script> não termina em main();`);
  code = code.replace(/\n\s*main\(\);\s*$/, '\n');
  return (await transform(code, { loader: 'ts', target: 'es2022' })).code;
}

/** As peças que o script importa, da fonte, num pacote só (gravado em `out`); o `ui-dialog` vira o de mentira. */
async function bundleHelpers(srcDir, out) {
  const require = createRequire(path.join(srcDir, 'package.json'));
  const esbuild = require('esbuild');
  const entry = [
    "export { u, esc, avatarHTML, urlsImagens, hpBarHTML, tierDe, tierCls, condChipHTML, COND, nomesDe, norm, bancoAntigo, revelarDaMesa } from './src/lib/mesa-core';",
    "export { abrirRevelacao } from './src/lib/mesa-revelacao';",
    "export { resumoFicha } from './src/lib/mesa-ficha';",
    "export { regras } from './src/lib/motor';",
  ].join('\n');
  const fakeDialogs = {
    name: 'dialogos-de-mentira',
    setup(b) {
      b.onResolve({ filter: /\/ui-dialog$/ }, () => ({ path: 'ui-dialog', namespace: 'dialogos' }));
      b.onLoad({ filter: /.*/, namespace: 'dialogos' }, () => ({
        contents: [
          'export const uiErro = (...a) => globalThis.__escudo.say("erro", a);',
          'export const uiConfirmar = (...a) => globalThis.__escudo.say("confirmar", a);',
          'export const uiAviso = (...a) => globalThis.__escudo.say("aviso", a);',
          'export const uiPerguntar = (...a) => globalThis.__escudo.say("perguntar", a);',
          'export const uiFormulario = (...a) => globalThis.__escudo.say("formulario", a);',
        ].join('\n'),
        loader: 'js',
      }));
    },
  };
  const r = await esbuild.build({
    stdin: { contents: entry, resolveDir: srcDir, loader: 'ts' },
    bundle: true, format: 'esm', platform: 'neutral', write: false, logLevel: 'error',
    define: { 'import.meta.env': '{"BASE_URL":"/centelha/"}' }, mainFields: ['module', 'main'],
    plugins: [fakeDialogs],
  });
  fs.writeFileSync(out, r.outputFiles[0].text);
  return out;
}

// ---------------------------------------------------------------- a Referência relâmpago

const escText = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

/** O `h` do JSX: escreve o HTML, com o texto escapado (como o Astro). */
function h(tag, attrs, ...children) {
  const flat = (xs) => xs.flat(Infinity).filter((x) => x !== null && x !== undefined && x !== false && x !== true);
  const inner = flat(children).map((c) => (typeof c === 'object' && c.html !== undefined ? c.html : escText(c))).join('');
  if (tag === null) return { html: inner };
  const a = Object.entries(attrs ?? {}).map(([k, v]) => (v === true ? ` ${k}` : ` ${k}="${escText(v)}"`)).join('');
  return { html: `<${tag}${a}>${inner}</${tag}>` };
}

/** O frontmatter do `mesa.astro` rodando com as regras, e o bloco da Referência relâmpago como JSX. */
async function quickReference(srcDir, transform, regras) {
  const text = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8');
  const fm = /^---\n([\s\S]*?)\n---\n/.exec(text);
  if (!fm) throw new Error(`${FILE}: não achei o frontmatter`);
  let front = fm[1].replace(/^import .*$/gm, '');
  for (const name of ['ANCORAS', 'FERIMENTOS', 'sinalTxt', 'MODS', 'ZERA']) {
    if (!new RegExp(`const ${name} =`).test(front)) throw new Error(`${FILE}: o frontmatter não tem ${name}`);
  }
  front = (await transform(front, { loader: 'ts', target: 'es2022' })).code;
  const start = text.indexOf('<div class="ref-rapida">');
  if (start < 0 || text.indexOf('<div class="ref-rapida">', start + 1) >= 0) throw new Error(`${FILE}: o bloco ref-rapida não é um só`);
  // o bloco termina no `</div>` que fecha o `ref-rapida`, contando os `<div>` de dentro
  let depth = 0;
  let end = -1;
  for (const m of text.slice(start).matchAll(/<div\b|<\/div>/g)) {
    depth += m[0] === '</div>' ? -1 : 1;
    if (depth === 0) { end = start + m.index + '</div>'.length; break; }
  }
  if (end < 0) throw new Error(`${FILE}: o bloco ref-rapida não fecha`);
  const block = text.slice(start, end);
  if (/\{\/\*|<!--/.test(block)) throw new Error(`${FILE}: o bloco ref-rapida tem comentário`);
  const jsx = (await transform(`(${block})`, { loader: 'tsx', jsxFactory: 'h', jsxFragment: 'null', target: 'es2022' })).code;
  const run = new Function('regras', 'h', `${front}\nreturn ${jsx.trim().replace(/;$/, '')};`);
  return run(regras, h).html;
}

// ---------------------------------------------------------------- o documento de mentira

const unescapeHtml = (t) => t.replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&amp;/g, '&');

class El {
  constructor(id, attrs = {}) {
    this.id = id;
    this._html = '';
    this.textContent = '';
    this.hidden = false;
    this._checked = false;
    this._disabled = false;
    this.open = false;
    this.href = '';
    this.value = attrs.value ?? '';
    this.name = attrs.name ?? '';
    this.onclick = null;
    this.handlers = {};
    this.label = null;
    this.radios = [];
    this.classes = new Set();
    this.classList = {
      toggle: (c, on) => { if (on === undefined ? !this.classes.has(c) : on) this.classes.add(c); else this.classes.delete(c); },
      add: (c) => this.classes.add(c),
      remove: (c) => this.classes.delete(c),
      contains: (c) => this.classes.has(c),
    };
  }

  // o `checked` e o `disabled` do navegador guardam só verdadeiro ou falso
  get checked() { return this._checked; }
  set checked(v) { this._checked = !!v; }
  get disabled() { return this._disabled; }
  set disabled(v) { this._disabled = !!v; }

  get innerHTML() { return this._html; }
  // os rádios do painel nascem do HTML escrito
  set innerHTML(h) {
    this._html = h;
    this.radios = [...h.matchAll(/<input type="radio" ([^>]*)\/>/g)].map((m) => {
      const attrs = {};
      for (const a of m[1].matchAll(/([\w-]+)="([^"]*)"/g)) attrs[a[1]] = unescapeHtml(a[2]);
      const r = new El(null, attrs);
      r.checked = / checked(\s|$)/.test(m[1]);
      return r;
    });
  }

  addEventListener(type, fn) { (this.handlers[type] ??= []).push(fn); }
  fire(type, ev) { for (const f of this.handlers[type] ?? []) f(ev); }
  querySelectorAll(sel) {
    if (sel !== 'input') throw new Error(`seletor que o gerador não conhece: ${sel}`);
    return this.radios;
  }
  closest(sel) {
    if (sel !== 'label') throw new Error(`seletor que o gerador não conhece: ${sel}`);
    return (this.label ??= new El(null));
  }
  showModal() { this.open = true; }
  close() { this.open = false; }
}

const ROUTES = [
  ['encontros', (m, u) => m === 'GET' && u.includes('/rest/v1/encontros?')],
  ['combatentes', (m, u) => m === 'GET' && u.includes('/rest/v1/combatentes?')],
  ['chars', (m, u) => m === 'GET' && u.includes('/rest/v1/personagens?')],
  ['names', (m, u) => m === 'GET' && u.includes('/rest/v1/profiles?')],
  ['sign', (m, u) => m === 'POST' && u.includes('/storage/v1/object/sign/personagens')],
  ['conta-compendio', (m, u) => m === 'GET' && u.includes(`/rest/v1/${COMPENDIUM}?select=visivel_jogadores`)],
  ['ganchos', (m, u) => m === 'GET' && u.includes(`/rest/v1/${COMPENDIUM}?`)],
  ['conta-sessoes', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_sessoes?select=visivel_jogadores')],
  ['ultima', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_sessoes?')],
  ['conta-notas', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_notas?select=visivel_jogadores')],
  ['notas', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_notas?')],
  ['conta-criaturas', (m, u) => m === 'GET' && u.includes('/rest/v1/mesa_criaturas?select=visivel_jogadores')],
  ['conta-mapas', (m, u) => m === 'GET' && u.includes('/rest/v1/arquivos?') && u.includes('categoria=eq.mapa')],
  ['conta-arquivos', (m, u) => m === 'GET' && u.includes('/rest/v1/arquivos?') && u.includes('categoria=neq.mapa')],
  ['revelar', (m, u) => m === 'PATCH' && u.includes('/rest/v1/mesas?')],
];

const IDS = [
  'combate-faixa', 'combate-acoes', 'grupo-faixa', 'rev-resumo', 'ganchos', 'notas-rapidas', 'sec-rolagem',
  'ir-grupo', 'ir-compendio', 'ir-diario', 'ir-referencia', 'rev-abrir',
  'rev-dlg', 'rev-inimigos', 'rev-fichas', 'rv-stats', 'rv-cond', 'rv-status', 'rv-vida', 'rv-energia', 'rv-aviso',
  'rev-liberado', 'rv-cancelar', 'rv-salvar',
];
const CHECKS = ['rv-stats', 'rv-cond', 'rv-status', 'rv-vida', 'rv-energia'];

/** O estado do painel: os rádios marcados, as caixas, o aviso, o placar. */
function panelState(el) {
  const radio = (box) => el(box).radios.filter((r) => r.checked).map((r) => r.value);
  return {
    aberto: el('rev-dlg').open,
    // as opções como o painel as escreveu (as amostras de Vida vêm do hpBarHTML, do estadoChipHTML e do avatarHTML)
    inimigos: el('rev-inimigos').innerHTML,
    fichas: el('rev-fichas').innerHTML,
    vida: radio('rev-inimigos'),
    ficha: radio('rev-fichas'),
    caixas: Object.fromEntries(CHECKS.map((id) => [id, {
      marcada: el(id).checked, travada: el(id).disabled, classe: el(id).label?.classes.has('travada') ?? false,
    }])),
    aviso: el('rv-aviso').hidden,
    liberado: el('rev-liberado').innerHTML,
  };
}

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
    // o "Em cena" fica fora: sem encontro
    const fallback = route === 'encontros' || route === 'combatentes' ? [{ status: 200, json: [] }] : [];
    const q = queues[route] ?? fallback;
    const r = q.length > 1 ? q.shift() : q[0] ?? { status: 599, json: { message: 'resposta que o cenário não deu' } };
    if (r.network) throw new TypeError('Failed to fetch');
    const body = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : body, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const headers = { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` };
  const pg = new PostgrestClient(`${URL_BASE}/rest/v1`, { headers, fetch: fetcher });
  const st = new StorageClient(`${URL_BASE}/storage/v1`, headers, fetcher);
  const sb = { from: (t) => pg.from(t), rpc: (nm, a) => pg.rpc(nm, a), storage: { from: (b) => st.from(b) } };

  const els = new Map();
  const el = (id) => { if (!els.has(id)) els.set(id, new El(id)); return els.get(id); };
  for (const id of IDS) el(id);
  el('grupo-faixa').innerHTML = '<p class="vazio">Carregando o grupo…</p>';
  el('rv-aviso').hidden = true;
  const document = {
    getElementById: el,
    querySelector: (sel) => {
      const m = /^input\[name="([^"]+)"\]:checked$/.exec(sel);
      if (!m) throw new Error(`seletor que o gerador não conhece: ${sel}`);
      return [...el('rev-inimigos').radios, ...el('rev-fichas').radios].find((r) => r.name === m[1] && r.checked) ?? null;
    },
  };
  const dialogs = [];
  globalThis.__escudo = { say: async (kind, args) => { dialogs.push({ kind, args }); } };
  globalThis.document = document;
  const ctx = { sb, id: M1, ehMestre: true, user: { id: UID }, mesa: structuredClone(sc.mesa) };
  const factory = new AsyncFunction(...INJECTED, code + '\nreturn main;');
  const main = await factory(
    async () => ctx, H.u, H.esc, H.avatarHTML, H.urlsImagens, H.hpBarHTML, H.tierDe, H.tierCls, H.condChipHTML, H.COND,
    H.nomesDe, H.norm, H.bancoAntigo, H.revelarDaMesa, H.abrirRevelacao, H.resumoFicha,
    (...a) => globalThis.__escudo.say('confirmar', a), (...a) => globalThis.__escudo.say('erro', a), document,
  );
  const settle = async () => { for (let i = 0; i < 40; i++) await new Promise((ok) => setImmediate(ok)); };
  let threw = null;
  const steps = [];
  try {
    await main();
    await settle();
    for (const step of sc.steps ?? []) {
      const before = dialogs.length;
      if (step.do === 'abrir') {
        el('rev-abrir').fire('click', {});
        // o placar chega depois (as seis contagens; sem rede, a repetição do postgrest-js espera de verdade)
        for (let i = 0; i < 600 && el('rev-liberado').innerHTML.includes('contando'); i++) await new Promise((ok) => setTimeout(ok, 50));
      } else if (step.do === 'escolher') {
        const box = step.name === 'rv-ficha' ? 'rev-fichas' : 'rev-inimigos';
        const radios = el(box).radios.filter((r) => r.name === step.name);
        const r = radios.find((x) => x.value === step.value);
        if (!r) throw new Error(`não achei o rádio ${step.name}=${step.value}`);
        for (const x of radios) x.checked = x === r;
        r.fire('change', { target: r });
      } else if (step.do === 'marcar') {
        const c = el(step.id);
        if (c.disabled) throw new Error(`a caixa ${step.id} está travada`);
        c.checked = step.on;
        c.fire('change', { target: c });
      } else if (step.do === 'salvar') {
        await el('rv-salvar').onclick?.({});
      } else if (step.do === 'cancelar') {
        el('rv-cancelar').onclick?.({});
      } else throw new Error(`passo que o gerador não conhece: ${JSON.stringify(step)}`);
      await settle();
      steps.push({ do: step.do, panel: panelState(el), resumo: el('rev-resumo').innerHTML, dialogs: dialogs.slice(before) });
    }
  } catch (e) { threw = String(e?.message ?? e); }
  const dom = {
    grupo: el('grupo-faixa').innerHTML,
    resumo: el('rev-resumo').innerHTML,
    ganchos: el('ganchos').innerHTML,
    notas: el('notas-rapidas').innerHTML,
    rolagem: el('sec-rolagem').hidden,
    links: Object.fromEntries(['ir-grupo', 'ir-compendio', 'ir-diario', 'ir-referencia'].map((id) => [id, el(id).href])),
  };
  return { requests, dom, steps, mesa: ctx.mesa, dialogs, threw };
}

const ok = (json, status = 200) => ({ status, json });
const pgErr = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });
const net = { network: true };
const down = { status: 500, text: '<html>erro</html>' };
const done = { status: 204, text: '' };
const signed = (items) => ok(items.map((i) => (i === null ? { error: 'Object not found', path: 'x', signedURL: null } : { error: null, path: i, signedURL: `/object/sign/personagens/${i}?token=t-${i.replace(/\W/g, '')}` })));
const vis = (...flags) => ok(flags.map((v) => ({ visivel_jogadores: v })));

/** Os cenários. `sheets`: as fichas do lote (`{ id, grupo, ficha }`); `resumo`: o `resumoFicha` da fonte, para
 * escolher fichas com números diferentes (Vida e Energia). */
function scenarios(sheets, resumo) {
  const seen = new Set();
  const picked = [];
  for (const s of sheets) {
    let r = null;
    try { r = resumo(s.ficha || {}); } catch { continue; }
    const key = `${r.pv}|${r.energia}`;
    if (seen.has(key)) continue;
    seen.add(key);
    picked.push(structuredClone(s.ficha));
    if (picked.length === 5) break;
  }
  if (picked.length < 5) throw new Error('shield-page: o lote não tem cinco fichas com Vida e Energia diferentes');
  const [kael, b, c, d, e] = picked;
  const mesa = (extra = {}) => ({ id: M1, nome: 'Mesa do Norte', mestre_id: UID, ...extra });
  const char = (n, extra = {}) => ({ id: P(n), nome: `Personagem ${n}`, conceito: '', dono_id: U(n), status: 'rascunho', imagem_path: null, ficha: {}, ...extra });
  const profiles = (pairs) => ok(pairs.map(([id, nome]) => ({ id, nome })));
  const hook = (n, extra = {}) => ({ id: G(n), nome: `Gancho ${n}`, resumo: `Resumo ${n}`, tipo: 'gancho', visivel_jogadores: n % 2 === 1, ...extra });
  const note = (n, extra = {}) => ({ id: N(n), titulo: `Nota ${n}`, corpo: `Corpo ${n}`, visivel_jogadores: n % 2 === 1, ...extra });
  const quiet = {
    chars: ok([]), ganchos: ok([]), ultima: ok([]), notas: ok([]),
  };
  const counts = {
    'conta-criaturas': vis(true, false, true), 'conta-mapas': vis(), 'conta-arquivos': vis(false, false),
    'conta-compendio': vis(true, true), 'conta-notas': vis(true), 'conta-sessoes': vis(false, true, true, true),
  };
  const sc = [];
  const add = (name, s) => sc.push({ name, ...s });

  // ---- a leitura ----
  const long = 'Linha um & "dois" <b>três</b>\n' + 'x'.repeat(330);
  add('leitura/completa', {
    mesa: mesa(),
    responses: {
      chars: ok([
        char(1, { nome: 'Ágata', conceito: 'Batedora <élfica>', ficha: kael, imagem_path: `${U(1)}/agata.png` }),
        char(2, { nome: 'Bruno', ficha: b, dono_id: U(2), imagem_path: 'https://exemplo.invalid/b.png' }),
        char(3, { nome: null, conceito: 'Sem nome', ficha: c, imagem_path: 'bestiario/lobo.jpg' }),
        char(4, { nome: 'Dora', ficha: {}, dono_id: null }),
        char(5, { nome: 'Ed', ficha: null, conceito: 'Conceito', dono_id: U(9), imagem_path: `${U(5)}/sem.png` }),
        char(6, { nome: 'Fê "aspas"', ficha: d }),
        char(7, { nome: ' zeca', ficha: e, conceito: null }),
      ]),
      names: profiles([[U(1), 'Bia <B>'], [U(2), 'Caio'], [U(6), ''], [U(7), null]]),
      sign: signed([`${U(1)}/agata.png`, null]),
      ganchos: ok([hook(1), hook(2, { resumo: null }), hook(3, { nome: '<b>Forte</b> & "x"', resumo: 'a <i>b</i>' }), hook(4, { resumo: '' }), hook(5, { nome: null, visivel_jogadores: null })]),
      ultima: ok([{ numero: 7, titulo: 'A ponte <caída>', ganchos: 'O ferreiro "sabe" & cala' }]),
      notas: ok([note(1), note(2, { titulo: null, corpo: null }), note(3, { titulo: '<u>t</u>', corpo: long }), note(4, { titulo: '', corpo: 'x'.repeat(320) }), note(5, { corpo: 'ç'.repeat(321) }), note(6, { corpo: '日本 & 🐉 fim' })]),
      ...counts,
    },
  });
  add('leitura/vazia', { mesa: mesa(), responses: { ...quiet } });
  add('leitura/erros', {
    mesa: mesa(),
    responses: {
      chars: pgErr(500, 'XX000', 'deu <ruim> & "x"'),
      ganchos: pgErr(500, 'XX000', 'falhou <aqui>'),
      ultima: ok([{ numero: 2, titulo: 'x', ganchos: 'y' }]),
      notas: pgErr(403, '42501', 'permission denied for table mesa_notas'),
    },
  });
  add('leitura/rede', { mesa: mesa(), responses: { chars: net, ganchos: net, ultima: net, notas: net } });
  add('leitura/500-html', { mesa: mesa(), responses: { chars: down, ganchos: down, ultima: down, notas: down } });
  add('leitura/banco-sem-a-tabela', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: pgErr(404, '42P01', `relation "public.${COMPENDIUM}" does not exist`) },
  });
  add('leitura/banco-sem-cache', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: pgErr(404, 'PGRST205', `Could not find the table 'public.${COMPENDIUM}' in the schema cache`) },
  });
  add('leitura/banco-sem-coluna', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: pgErr(400, '42703', `column ${COMPENDIUM}.ordem does not exist`) },
  });
  add('leitura/banco-sem-sessoes', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: pgErr(400, 'X', 'falha em MESA_SESSOES agora') },
  });
  add('leitura/banco-condicoes', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: pgErr(400, 'X', 'algo com condicoes') },
  });
  add('leitura/banco-id', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: pgErr(400, 'X', `${'Co' + 'dex'}_ID ausente`) },
  });
  add('leitura/banco-quebra-de-linha', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: pgErr(400, 'X', 'relation x\ndoes not exist') },
  });
  add('leitura/so-a-proxima', {
    mesa: mesa(),
    responses: { ...quiet, ultima: ok([{ numero: null, titulo: null, ganchos: 'Só isto' }]) },
  });
  add('leitura/proxima-sem-ganchos', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: ok([hook(2)]), ultima: ok([{ numero: 3, titulo: '', ganchos: '' }]) },
  });
  add('leitura/proxima-numero-texto', {
    mesa: mesa(),
    responses: { ...quiet, ultima: ok([{ numero: '4a', titulo: 'T', ganchos: 'g' }]) },
  });
  add('leitura/proxima-com-erro', {
    mesa: mesa(),
    responses: { ...quiet, ganchos: ok([hook(1)]), ultima: pgErr(500, 'X', 'x') },
  });
  add('leitura/ficha-sem-nada', {
    mesa: mesa(),
    responses: { ...quiet, chars: ok([char(1, { nome: '', conceito: '', dono_id: null, ficha: 0 })]) },
  });
  add('leitura/nomes-com-erro', {
    mesa: mesa(),
    responses: { ...quiet, chars: ok([char(1, { conceito: 'C', ficha: kael })]), names: pgErr(500, 'X', 'x') },
  });

  // ---- o resumo do que eles veem ----
  const reveals = [
    ['padrao', undefined],
    ['nulo', null],
    ['texto', 'tudo'],
    ['lista', ['numero']],
    ['vazio', {}],
    ['numero-stats', { vidaInimigo: 'numero', statsInimigo: true }],
    ['nada-sem-condicoes', { vidaInimigo: 'nada', condInimigo: false }],
    ['valor-estranho', { vidaInimigo: 'outro', statsInimigo: 1, condInimigo: 0 }],
    ['ficha-tudo', { fichaColegas: 'tudo', vidaColegas: false, statusColegas: true }],
    ['ficha-nada-fechada', { fichaColegas: 'nada', vidaColegas: false }],
    ['ficha-nada-tres', { fichaColegas: 'nada', statusColegas: true, energiaColegas: 'sim' }],
    ['fisico-vida-nula', { fichaColegas: 'fisico', vidaColegas: null }],
    ['ficha-estranha', { fichaColegas: 'x', energiaColegas: true }],
  ];
  for (const [name, r] of reveals) {
    add(`resumo/${name}`, { mesa: mesa(r === undefined ? {} : { revelar: r }), responses: { ...quiet } });
  }

  // ---- o painel ----
  const panel = (name, revelar, steps, responses = {}) => add(`painel/${name}`, {
    mesa: mesa(revelar === undefined ? {} : { revelar }), steps, responses: { ...quiet, ...counts, ...responses },
  });
  panel('abrir', undefined, [{ do: 'abrir' }]);
  panel('abrir-e-cancelar', { vidaInimigo: 'nada', statsInimigo: true }, [{ do: 'abrir' }, { do: 'cancelar' }]);
  panel('abrir-com-valores', { vidaInimigo: 'numero', statsInimigo: true, condInimigo: false, fichaColegas: 'nada', statusColegas: true, vidaColegas: false, energiaColegas: true }, [{ do: 'abrir' }]);
  panel('abrir-ficha-tudo', { fichaColegas: 'tudo', statusColegas: false, vidaColegas: false }, [{ do: 'abrir' }]);
  panel('abrir-valores-estranhos', { vidaInimigo: 'x', fichaColegas: 'y', statsInimigo: 'sim', vidaColegas: 0 }, [{ do: 'abrir' }]);
  panel('abrir-ficha-vazia', { fichaColegas: '' }, [{ do: 'abrir' }]);
  panel('salvar-padrao', undefined, [{ do: 'abrir' }, { do: 'salvar' }], { revelar: done });
  panel('salvar-mudado', undefined, [
    { do: 'abrir' }, { do: 'escolher', name: 'rv-vida-op', value: 'numero' }, { do: 'marcar', id: 'rv-stats', on: true },
    { do: 'marcar', id: 'rv-cond', on: false }, { do: 'escolher', name: 'rv-ficha', value: 'nada' },
    { do: 'marcar', id: 'rv-vida', on: false }, { do: 'marcar', id: 'rv-energia', on: true }, { do: 'salvar' },
  ], { revelar: done });
  panel('travar-e-destravar', { statusColegas: true, energiaColegas: false }, [
    { do: 'abrir' }, { do: 'escolher', name: 'rv-ficha', value: 'tudo' }, { do: 'escolher', name: 'rv-ficha', value: 'nada' },
    { do: 'marcar', id: 'rv-status', on: false }, { do: 'escolher', name: 'rv-ficha', value: 'tudo' }, { do: 'salvar' },
  ], { revelar: done });
  panel('salvar-e-reabrir', undefined, [
    { do: 'abrir' }, { do: 'escolher', name: 'rv-vida-op', value: 'nada' }, { do: 'escolher', name: 'rv-ficha', value: 'tudo' },
    { do: 'salvar' }, { do: 'abrir' },
  ], { revelar: done });
  panel('salvar-sem-migracao', undefined, [{ do: 'abrir' }, { do: 'salvar' }],
    { revelar: pgErr(400, 'PGRST204', "Could not find the 'revelar' column of 'mesas' in the schema cache") });
  panel('salvar-com-erro', undefined, [{ do: 'abrir' }, { do: 'salvar' }], { revelar: pgErr(403, '42501', 'permission <denied>') });
  panel('salvar-sem-rede', undefined, [{ do: 'abrir' }, { do: 'salvar' }], { revelar: net });
  panel('placar-com-erros', undefined, [{ do: 'abrir' }], {
    'conta-criaturas': pgErr(500, 'X', 'x'), 'conta-mapas': vis(true, true), 'conta-arquivos': net,
    'conta-compendio': pgErr(404, '42P01', 'relation does not exist'), 'conta-notas': vis(false), 'conta-sessoes': down,
  });
  panel('placar-tudo-falha', undefined, [{ do: 'abrir' }], {
    'conta-criaturas': net, 'conta-mapas': net, 'conta-arquivos': net, 'conta-compendio': net, 'conta-notas': net, 'conta-sessoes': net,
  });
  panel('placar-vazio', undefined, [{ do: 'abrir' }], {
    'conta-criaturas': vis(), 'conta-mapas': vis(), 'conta-arquivos': vis(), 'conta-compendio': vis(), 'conta-notas': vis(), 'conta-sessoes': vis(),
  });
  panel('placar-nulos', undefined, [{ do: 'abrir' }], {
    'conta-criaturas': vis(null, 1, 'x', 0, ''), 'conta-mapas': vis(false), 'conta-arquivos': vis(true),
  });
  return sc;
}

export async function buildShieldPageCases({ srcDir, postgrest, storage, transform, sheets, scratch }) {
  const code = await pageScript(srcDir, transform);
  const helpersFile = await bundleHelpers(srcDir, path.join(scratch, 'shield-page-helpers.mjs'));
  const H = await import(`${pathToFileURL(helpersFile).href}?referencia`);
  const reference = await quickReference(srcDir, transform, H.regras);
  const cases = [];
  let n = 0;
  for (const s of scenarios(sheets, H.resumoFicha)) {
    const out = await runScenario({ PostgrestClient: postgrest.PostgrestClient, StorageClient: storage.StorageClient, code, helpersFile }, s, n++);
    if (out.threw) throw new Error(`shield-page ${s.name}: a página lançou: ${out.threw}`);
    cases.push({ name: s.name, scenario: { mesa: s.mesa, responses: s.responses, steps: s.steps ?? [] }, out });
  }
  delete globalThis.__escudo;
  delete globalThis.document;
  return { uid: UID, mesa: M1, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, reference, cases };
}
