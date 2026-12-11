// preferences.mjs · a referência das preferências de leitura (tarefa 105), tests/parity/preferences.json.
//
// Roda o código do site atual como está: `src/lib/config-site.ts` e `src/lib/cores-site.ts` pelo esbuild da
// fonte, e as funções do `<script>` de `src/pages/configuracoes.astro` (`efetivo`, `leBotao`, `cpl`, o `fmt` das
// saídas, o `num` da razão de contraste e o "Copiar JSON") cortadas do arquivo e executadas. Os botões e os
// controles deslizantes saem do HTML da página.
//
//   RPG_SYSTEM_DIR=/caminho/da/fonte node tools/parity/preferences.mjs
//
// Grava só tests/parity/preferences.json (as outras referências são do gen-references.mjs):
//   presets     { chave: [data-v...] } e ranges { chave: { min, max, step } }, na ordem da página
//   readCache   o texto guardado → `{ ...lerCache() }` (o que a página parte)
//   writeCache  a config → o que fica no localStorage (`null` = a chave apagada)
//   page        a config → para cada chave, o valor em vigor, a saída e os botões acesos
//   fullJson    a config e o tema → o texto do "Copiar JSON"
//   toHex       o texto → `paraHex`
//   contrast    o par → a razão, o texto `num` e o nível
//   apply       a config → o que `aplicarConfig` deixa no <html> (as variáveis, os data-*, a folha das cores e o
//               `tema` guardado), num documento de mentira; confere o `account.js` (tools/site/preferencias.mjs)

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const SRC = process.env.RPG_SYSTEM_DIR;
if (!SRC || !fs.existsSync(path.join(SRC, 'src', 'lib', 'config-site.ts'))) {
  console.error('RPG_SYSTEM_DIR precisa apontar para a fonte (a pasta que tem src/lib/config-site.ts).');
  process.exit(2);
}
const git = (...args) => execFileSync('git', ['-C', SRC, ...args], { encoding: 'utf8' }).trim();
const source = { commit: git('rev-parse', 'HEAD'), generator: 'tools/parity/preferences.mjs' };

const requireFromSource = createRequire(path.join(SRC, 'package.json'));
const { build, transform } = requireFromSource('esbuild');

async function loadTs(rel) {
  const outfile = path.join(os.tmpdir(), `parity-pref-${path.basename(rel, '.ts')}-${process.pid}.mjs`);
  await build({ entryPoints: [path.join(SRC, rel)], outfile, bundle: true, format: 'esm', platform: 'node', logLevel: 'error' });
  try {
    return await import(pathToFileURL(outfile).href);
  } finally {
    try { fs.unlinkSync(outfile); } catch { /* o sistema limpa */ }
  }
}

// ----- um documento e um localStorage de mentira -----
function fakeDom() {
  const props = new Map();
  const dataset = {};
  const head = [];
  const storage = new Map();
  const documentElement = {
    dataset,
    style: {
      setProperty: (n, v) => props.set(n, String(v)),
      removeProperty: (n) => props.delete(n),
    },
  };
  const document = {
    documentElement,
    head: { appendChild: (el) => head.push(el) },
    createElement: () => {
      const el = { id: '', textContent: '', remove() { head.splice(head.indexOf(el), 1); } };
      return el;
    },
    getElementById: (id) => head.find((el) => el.id === id) || null,
  };
  const localStorage = {
    getItem: (k) => (storage.has(k) ? storage.get(k) : null),
    setItem: (k, v) => storage.set(k, String(v)),
    removeItem: (k) => storage.delete(k),
  };
  const snapshot = () => ({
    props: Object.fromEntries([...props.entries()].sort(([a], [b]) => (a < b ? -1 : 1))),
    dataset: Object.fromEntries(Object.entries(dataset).sort(([a], [b]) => (a < b ? -1 : 1))),
    styles: head.map((el) => ({ id: el.id, text: el.textContent })),
    tema: localStorage.getItem('tema'),
  });
  return { document, localStorage, storage, snapshot };
}

const dom = fakeDom();
globalThis.document = dom.document;
globalThis.localStorage = dom.localStorage;

const cfgLib = await loadTs('src/lib/config-site.ts');
const coresLib = await loadTs('src/lib/cores-site.ts');
const { CONFIG_PADRAO, lerCache, gravarCache, aplicarConfig, CONFIG_KEY } = cfgLib;
const { paraHex, contraste, GRUPOS, PARES } = coresLib;

// ----- as funções do <script> da página, cortadas do arquivo -----
const astro = fs.readFileSync(path.join(SRC, 'src', 'pages', 'configuracoes.astro'), 'utf8');
const cut = (re, what) => {
  const m = re.exec(astro);
  if (!m) throw new Error('não achei ' + what + ' no configuracoes.astro');
  return m[0];
};
const pieces = [
  cut(/const efetivo = [^\n]*\n/, 'efetivo'),
  cut(/const leBotao = [\s\S]*?: Number\(raw\);\n/, 'leBotao'),
  cut(/const cpl = [^\n]*\n/, 'cpl'),
  cut(/const fmt: [\s\S]*?\n    \};\n/, 'fmt'),
  cut(/const num = [^\n]*\n/, 'num'),
].join('');
const js = (await transform(pieces, { loader: 'ts' })).code;
const makePage = new Function('CONFIG_PADRAO', 'getCfg',
  `let cfg; const set = (c) => { cfg = c; };\n${js}\nreturn { set, efetivo, leBotao, cpl, fmt, num };`);
const page = makePage(CONFIG_PADRAO);

// ----- o HTML da página: os botões e os controles deslizantes -----
const presets = {};
for (const m of astro.matchAll(/data-presets="(\w+)"[^>]*>([\s\S]*?)<\/div>/g)) {
  presets[m[1]] = [...m[2].matchAll(/data-v="([^"]*)"/g)].map((x) => x[1]);
}
const ranges = {};
for (const m of astro.matchAll(/<input type="range" data-cfg="(\w+)" min="([^"]*)" max="([^"]*)" step="([^"]*)"/g)) {
  ranges[m[1]] = { min: m[2], max: m[3], step: m[4] };
}
const outputs = [...astro.matchAll(/<output data-out="(\w+)">/g)].map((m) => m[1]);
const themeButtons = [...astro.matchAll(/data-tema="(\w+)"/g)].map((m) => m[1]);

// ----- os casos -----
const readRaw = [null, '', '{}', 'null', '"texto"', '[1,2]', '42', 'true', '{quebrado', '{"largTexto":50}',
  '{"largTexto":null,"colunas":2}', '{"tema":"classico","cores":{"escuro":{"ink":"#abcdef"}}}'];
const readCache = readRaw.map((raw) => {
  dom.storage.clear();
  if (raw !== null) dom.storage.set(CONFIG_KEY, raw);
  return { raw, out: { ...lerCache() } };
});

const configs = [
  {},
  { largTexto: 60 },
  { largTexto: 36, fonteCorpo: 17 },
  { largTexto: 75, fonteCorpo: 16, entrelinha: 2 },
  { largTabela: 0 }, { largTabela: 48 }, { largTabela: 60, largFicha: 0 },
  { largFicha: 72 }, { largFicha: 90 },
  { fonteCorpo: 18.9 }, { fonteCorpo: 21.5 }, { fonteCorpo: 22, entrelinha: 1.45 },
  { entrelinha: 1.8 }, { entrelinha: 1.62 }, { entrelinha: 1.3 },
  { margem: 0 }, { margem: 6 }, { margem: 2.5 }, { margem: 10 },
  { justificar: false }, { justificar: true },
  { alinha: 'centro' }, { alinha: 'esquerda' },
  { colunas: 2 }, { colunas: 1 },
  { barra: 'nativa' }, { barra: 'editorial' }, { barra: 'dourada' }, { barra: 'teal' }, { barra: 'fina' },
  { fundo: 'ficha' }, { fundo: 'site' },
  { decoForca: 0 }, { decoForca: 0.35 }, { decoForca: 1.4 }, { decoForca: 0.05 },
  { tema: 'classico' }, { tema: 'legivel', largTexto: 46 },
  { largTexto: 52, colunas: 2, justificar: false, alinha: 'centro', barra: 'teal', fundo: 'ficha', decoForca: 0.6, margem: 4.5 },
  { largTexto: null, fonteCorpo: 19 },
  { cores: { escuro: { ink: '#e9e5d7' } } },
  { cores: { classico: { 'accent-strong': '#123456', bg: '#FFF' }, legivel: { accent: '#00ff00' } } },
  { cores: { escuro: { accent: 'rgb(10, 20, 30)', 'nao-existe': '#111111', ink: 'azul' } } },
  { cores: { escuro: {} } },
  { cores: {} },
];
const keys = Object.keys(CONFIG_PADRAO).filter((k) => k !== 'cores');
const pageCases = configs.map((cfg) => {
  page.set(cfg);
  const out = {};
  for (const k of keys) {
    const entry = { effective: page.efetivo(k) };
    if (page.fmt[k]) entry.output = page.fmt[k](page.efetivo(k));
    if (presets[k]) entry.lit = presets[k].filter((v) => page.leBotao(k, v) === page.efetivo(k));
    out[k] = entry;
  }
  return { cfg, cpl: page.cpl(), out };
});

const writeCache = [...configs, { a: null }, { largTexto: null, colunas: null }].map((cfg) => {
  dom.storage.clear();
  gravarCache(cfg);
  return { cfg, stored: dom.localStorage.getItem(CONFIG_KEY) };
});

const fullJson = [
  [{}, 'escuro'], [{}, 'classico'], [{ largTexto: 60, cores: { escuro: { ink: '#e9e5d7' } } }, 'legivel'],
  [{ tema: 'classico' }, 'escuro'], [{ fonteCorpo: 18.9, entrelinha: 1.45, justificar: false }, undefined],
].map(([cfg, tema]) => ({
  cfg, tema: tema ?? null,
  text: JSON.stringify({ ...CONFIG_PADRAO, tema, ...cfg }, null, 2),
}));

const hexInputs = ['', '   ', '#abc', '#ABC', '#a1b2c3', '#A1B2C3', ' #a1b2c3 ', '#abcd', '#abcdefa', 'abc', 'red',
  'rgb(0, 0, 0)', 'rgb(255,255,255)', 'rgba(12, 34, 56, 0.5)', 'rgb(12.4 34.5 56.6)', 'RGB(1, 2, 3)',
  'rgb( 7 , 8 , 9 )', 'rgb(300, 0, 0)', 'rgb(a, b, c)', 'rgb(1,2)', 'rgb(0.5, 1.5, 2.5)', 'rgb(254.5, 15.5, 0)',
  'transparent', 'rgb(10,20,30', 'rgb(10 20 30)'];
const toHex = hexInputs.map((input) => ({ input, out: paraHex(input) }));

const colorSamples = ['#000000', '#ffffff', '#0b3b47', '#e9e5d7', '#c9a227', '#7a1f1f', '#2e7d32', '#777777', '#123', 'rgb(200, 100, 50)', 'lixo'];
const contrast = [];
for (const a of colorSamples) for (const b of colorSamples) {
  const r = contraste(a, b);
  contrast.push({ a, b, ratio: r, text: page.num(r), level: r >= 4.5 ? 'ok' : r >= 3 ? 'meio' : 'ruim' });
}

const apply = [...configs, { cores: { escuro: { ink: '#e9e5d7' } }, tema: 'escuro' }].map((cfg) => {
  // cada caso parte de um documento que já tem tudo aceso, para ver o que `aplicarConfig` apaga
  const before = { largTexto: 70, largTabela: 60, largFicha: 0, fonteCorpo: 17, entrelinha: 1.8, margem: 6, decoForca: 0.5,
    colunas: 2, justificar: false, alinha: 'centro', barra: 'teal', fundo: 'ficha', cores: { legivel: { bg: '#000000' } } };
  dom.storage.clear();
  for (const k of Object.keys(dom.document.documentElement.dataset)) delete dom.document.documentElement.dataset[k];
  aplicarConfig({});
  aplicarConfig(before);
  aplicarConfig(cfg);
  return { cfg, out: dom.snapshot() };
});

const out = {
  source,
  note: 'As preferências de leitura do site atual (configuracoes.astro, config-site.ts, cores-site.ts), executadas: ver o cabeçalho de tools/parity/preferences.mjs.',
  defaults: CONFIG_PADRAO,
  presets, ranges, outputs, themeButtons,
  groups: GRUPOS, pairs: PARES,
  readCache, writeCache, page: pageCases, fullJson, toHex, contrast, apply,
};
const file = path.join(REPO, 'tests', 'parity', 'preferences.json');
fs.writeFileSync(file, JSON.stringify(out, null, 1) + '\n');
console.log(`gravado ${path.relative(REPO, file)}: ${pageCases.length} configs, ${toHex.length} cores, ${contrast.length} pares, ${apply.length} aplicações`);
