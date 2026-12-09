// group-page.mjs · o corpo da aba Grupo da mesa (src/pages/mesa/grupo.astro) na referência de paridade: o que a
// leitura pede ao Supabase e o HTML que ela escreve (tarefa G-F6, corte (a): só a leitura, sem os botões).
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
//              escondido (as seções e os botões de vaga), o XP inicial e a caixa de gravar os vereditos.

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

class El {
  constructor(id) {
    this.id = id;
    this.innerHTML = '';
    this.textContent = '';
    this.hidden = false;
    this.value = '';
    this.checked = false;
    this.disabled = false;
    this.dataset = {};
    this.handlers = {};
  }

  addEventListener(type, fn) { this.handlers[type] = fn; }
  querySelectorAll() { return []; }
  querySelector() { return null; }
  setAttribute() {}
}

const ROUTES = [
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
];
// o que nasce escondido no HTML da página
const BORN_HIDDEN = ['nova-vaga', 'sec-passivos', 'sec-visao', 'sec-xp', 'sec-gravar'];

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
  const dialogs = [];
  const say = (kind) => async (...a) => { dialogs.push({ kind, args: a }); return null; };
  const factory = new AsyncFunction(...INJECTED, code + '\nreturn main;');
  const main = await factory(
    async () => ctx, async () => true, H.u, H.esc, H.avatarHTML, H.urlsImagens, H.nomesDe, H.semMigracao14,
    H.resumoFicha, H.resumoParaBanco, H.avisoDosFisicosCompartilhados, say('aviso'), say('confirmar'), say('erro'),
    say('perguntar'), document, location, () => 0,
  );
  let threw = null;
  try { await main(); } catch (e) { threw = String(e?.message ?? e); }
  // o `atualizarCache` corre sem `await` no fim do `pintarPersonagens`: deixa ele terminar
  for (let i = 0; i < 20; i++) await new Promise((ok) => setImmediate(ok));
  const dom = {
    grade: el('pers-grade').innerHTML,
    aviso: el('aviso-fichas').innerHTML,
    passivos: el('passivos').innerHTML,
    visao: el('visao').innerHTML,
    membros: el('membros').innerHTML,
    hidden: Object.fromEntries(['nova-vaga', 'assumir-cod', 'sec-passivos', 'sec-visao', 'sec-xp', 'sec-gravar'].map((id) => [id, el(id).hidden])),
    xp: el('xp-inicial').value,
    gravar: el('gravar-lances').checked,
  };
  return { requests, dom, dialogs, threw };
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
    cases.push({ name: s.name, scenario: { ctx: s.ctx, responses: s.responses }, out });
  }
  return { uid: UID, anon: WRITE_ANON, token: WRITE_TOKEN, url: URL_BASE, cases };
}
