// gen-references.mjs · gera as referências de paridade em tests/parity/.
//
// Roda o próprio motor TypeScript da fonte (a pasta em RPG_SYSTEM_DIR), sem
// copiar código TypeScript para este repositório, e grava as entradas e as
// saídas em JSON. Roda na máquina do autor, não no CI: o CI só confere o Rust
// contra os arquivos gravados.
//
//   RPG_SYSTEM_DIR=/caminho/da/fonte node tools/parity/gen-references.mjs
//
// Antes de gravar, confere que a fonte está no mesmo commit da cópia de
// content/ (content/ORIGEM.txt) e sem mudança local em src/: as criaturas que
// entram são as de content/, e as tabelas que o motor lê são as da fonte. Com
// diferença, para (use --force para gravar assim mesmo, e diga no relatório).
//
// Arquivos gravados:
//   tests/parity/source.json      de onde veio (commit, data, gerador)
//   tests/parity/bestiary-ids.json  a lista dos ids das criaturas, em ordem
//   tests/parity/creatures.json   os derivados de cada criatura e das formas
//   tests/parity/mulberry32.json  sequências do gerador aleatório por semente
//   tests/parity/sheets.json      fichas de jogador e as saídas do motor (sheets.mjs)
//   tests/parity/character.json   as contas pequenas do personagem, função a função (character.mjs)
//   tests/parity/strikes.json     o lance e os dados (strikes.mjs)
//   tests/parity/techniques.json  o modificador, a Técnica oferecida e o fecho dos pré-requisitos (techniques.mjs)
//   tests/parity/sheet-editor.json  a ficha nova, o XP gasto, os tetos e os pré-requisitos da ficha interativa (sheet-editor.mjs)
//   tests/parity/bestiary-card.json  as contas que o card do bestiário faz na hora (bestiary.mjs)
//   tests/parity/collate.json     a colação do localeCompare com 'pt' (collate.mjs)
//   tests/parity/table-open.json  abrir a mesa: o cabeçalho, as abas, os botões e os nomes (table-open.mjs)
//   tests/parity/reach.json      o alcance do corpo a corpo de cada ataque e arma (reach.mjs)
//   tests/parity/ficha-card.json  o HTML da ficha resumida, o cardFichaHTML executado (ficha-card.mjs)
//   tests/parity/group-page.json  o corpo da aba Grupo da mesa, a leitura e os cliques: os pedidos, o HTML e os diálogos (group-page.mjs)
//
// O JSON não guarda -0 (o JSON.stringify escreve 0). Para a referência não
// esconder um -0, todo -0 das saídas é gravado como o texto "-0", e o teste do
// Rust lê esse texto como o número -0. NaN e infinito param o gerador.

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { buildSheetInputs, sheetOutputs } from './sheets.mjs';
import { buildCharacterCases } from './character.mjs';
import { buildStrikes, ROLLED_SEED, ROLLS_SEED } from './strikes.mjs';
import { buildTechniqueCases, loadTreeClosure } from './techniques.mjs';
import { buildSheetEditorCases, loadSheetEditor } from './sheet-editor.mjs';
import { buildBestiaryCases, loadCardAppearance } from './bestiary.mjs';
import { buildCollateCases, COLLATE_SEED } from './collate.mjs';
import { buildBestiaryEditorCases } from './bestiary-editor.mjs';
import { buildCharacterWriteCases, loadWriteGuards, WRITE_USER, WRITE_TABLE, WRITE_TIME } from './character-write.mjs';
import { buildArtsCases, ARTS_SEED } from './arts.mjs';
import { buildImagesCases } from './images.mjs';
import { buildSourceCases, loadSourceSchema, SOURCE_SEED } from './source-contract.mjs';
import { buildSessionCases, loadAuthJs, loadStorageKeys, SESSION_ANON, SESSION_KEY, SESSION_NOW_S, SESSION_URL } from './session.mjs';
import { buildRollerCases, loadRoller, ROLLER_SEED } from './roller.mjs';
import { buildCardTextCases } from './card-text.mjs';
import { buildStorageCases, loadStorage, STORAGE_ANON, STORAGE_TOKEN, STORAGE_URL } from './storage.mjs';
import { buildPostgrestReadCases, loadPostgrestRead, READ_ANON, READ_TOKEN, READ_URL } from './postgrest-read.mjs';
import { buildGroupTextCases } from './group-text.mjs';
import { buildArmorNameOrderCases } from './armor-name-order.mjs';
import { buildReachCases } from './reach.mjs';
import { buildCardAstroCases } from './card-astro.mjs';
import { buildCreatureFiles } from './creature-files.mjs';
import { buildProbabilityCases } from './probabilities.mjs';
import { buildRewardCases } from './reward.mjs';
import { buildMarkerCases } from './markers.mjs';
import { buildTableCreatureCases } from './table-creatures.mjs';
import { buildTablesPageCases } from './tables-page.mjs';
import { buildDiaryPageCases } from './diary-page.mjs';
import { buildCreaturesPageCases } from './creatures-page.mjs';
import { buildTableFilesPageCases } from './table-files-page.mjs';
import { buildCharacterPageCases } from './character-page.mjs';
import { buildTableOpenCases } from './table-open.mjs';
import { buildFichaCardCases } from './ficha-card.mjs';
import { buildGroupPageCases } from './group-page.mjs';
import { buildShieldPageCases } from './shield-page.mjs';
import { buildCharacterFilesCases } from './character-files.mjs';
import { buildCharacterSaveCases } from './character-save.mjs';
import { buildReadRetryCases } from './read-retry.mjs';
import { buildPostgrestWriteCases, buildXpInputCases, loadPostgrest, WRITE_ANON, WRITE_TOKEN, WRITE_URL } from './postgrest-write.mjs';

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const OUT = path.join(REPO, 'tests', 'parity');
const CONTENT = path.join(REPO, 'content');
const FORCE = process.argv.includes('--force');

const SRC = process.env.RPG_SYSTEM_DIR;
if (!SRC || !fs.existsSync(path.join(SRC, 'src', 'lib', 'motor.ts'))) {
  console.error('RPG_SYSTEM_DIR precisa apontar para a fonte (a pasta que tem src/lib/motor.ts).');
  process.exit(2);
}

// ----- de onde veio -----
const git = (...args) => execFileSync('git', ['-C', SRC, ...args], { encoding: 'utf8' }).trim();
const commit = git('rev-parse', 'HEAD');
const commitDate = git('show', '-s', '--format=%cI', 'HEAD');
const dirty = git('status', '--porcelain', '--', 'src').split('\n').filter(Boolean);
const origem = fs.readFileSync(path.join(CONTENT, 'ORIGEM.txt'), 'utf8');
const contentCommit = (origem.match(/^commit: ([0-9a-f]{40})$/m) || [])[1];
const problems = [];
if (contentCommit !== commit) problems.push(`content/ veio do commit ${contentCommit}, a fonte está em ${commit}`);
if (dirty.length) problems.push(`a fonte tem ${dirty.length} mudança(s) local(is) em src/`);
if (problems.length) {
  for (const p of problems) console.error('aviso: ' + p);
  if (!FORCE) {
    console.error('nada gravado (use --force para gravar assim mesmo).');
    process.exit(1);
  }
}

// ----- carregar o TypeScript da fonte pelo esbuild dela -----
const requireFromSource = createRequire(path.join(SRC, 'package.json'));
const { build, transform } = requireFromSource('esbuild');

// O `astro:content` só existe dentro do Astro. Quem o importa só para montar páginas
// (src/lib/data.ts) recebe um módulo vazio; a função que o chamar quebra.
const noAstro = {
  name: 'sem-astro',
  setup(b) {
    b.onResolve({ filter: /^astro:content$/ }, () => ({ path: 'astro:content', namespace: 'sem-astro' }));
    b.onLoad({ filter: /.*/, namespace: 'sem-astro' }, () => ({
      contents: 'export const getCollection = () => { throw new Error("astro:content fora do Astro"); };',
      loader: 'js',
    }));
  },
};

async function loadTs(rel) {
  const outfile = path.join(os.tmpdir(), `parity-${path.basename(rel, '.ts')}-${process.pid}.mjs`);
  await build({
    entryPoints: [path.join(SRC, rel)], outfile, bundle: true, format: 'esm', platform: 'node',
    loader: { '.json': 'json' }, logLevel: 'error', define: { 'import.meta.env': 'globalThis.__ENV__' },
    plugins: [noAstro],
  });
  globalThis.__ENV__ = globalThis.__ENV__ || { BASE_URL: '/', MODE: 'test' };
  try {
    return await import(pathToFileURL(outfile).href);
  } finally {
    try { fs.unlinkSync(outfile); } catch { /* o sistema limpa */ }
  }
}

// Vários módulos num pacote só (o estado do acaso é do pacote).
async function loadBundle(name, contents) {
  const outfile = path.join(os.tmpdir(), `parity-${name}-${process.pid}.mjs`);
  await build({
    stdin: { contents, resolveDir: path.join(SRC, 'src', 'lib'), loader: 'ts' }, outfile, bundle: true, format: 'esm',
    platform: 'node', loader: { '.json': 'json' }, logLevel: 'error', define: { 'import.meta.env': 'globalThis.__ENV__' },
  });
  globalThis.__ENV__ = globalThis.__ENV__ || { BASE_URL: '/', MODE: 'test' };
  try {
    return await import(pathToFileURL(outfile).href);
  } finally {
    try { fs.unlinkSync(outfile); } catch { /* o sistema limpa */ }
  }
}

const motor = await loadTs('src/lib/motor.ts');
const acaso = await loadTs('src/lib/acaso.ts');
const formato = await loadTs('src/lib/ficha-formato.ts');
const mesa = await loadTs('src/lib/mesa-ficha.ts');
const quase = await loadTs('src/lib/quase-acerto.ts');
const equip = await loadTs('src/lib/equip.ts');
const migra = await loadTs('src/lib/ficha-migra.ts');
const data = await loadTs('src/lib/data.ts');
const vestida = await loadTs('src/lib/defesa-vestida.ts');
const combat = await loadBundle('combate', "export * from './acaso'; export { rolarExpr } from './rolagem'; "
  + "export { resolverGolpe, fonteFixa, fonteRolada, defesaEfetiva } from './lance';");

const source = {
  commit,
  commitDate,
  contentCommit,
  forced: problems.length > 0,
  generator: 'tools/parity/gen-references.mjs',
};

// -0 vira o texto "-0" (ver o cabeçalho)
const keepNegativeZero = (_, v) => (Object.is(v, -0) ? '-0' : v);

// `lines`: a chave (ou as chaves) de uma lista que sai com um item por linha, sem recuo (as
// fichas: o arquivo fica com a metade do tamanho e o diff continua por ficha).
function write(name, data, lines) {
  fs.mkdirSync(OUT, { recursive: true });
  const file = path.join(OUT, name);
  let text;
  if (lines) {
    const listKeys = [lines].flat();
    const parts = Object.entries(data).map(([k, v]) => (listKeys.includes(k)
      ? `${JSON.stringify(k)}: [\n${v.map((x) => JSON.stringify(x, keepNegativeZero)).join(',\n')}\n]`
      : `${JSON.stringify(k)}: ${JSON.stringify(v, keepNegativeZero)}`));
    text = `{\n${parts.join(',\n')}}`;
  } else {
    text = JSON.stringify(data, keepNegativeZero, 1);
  }
  fs.writeFileSync(file, text + '\n');
  console.log(`${path.relative(REPO, file)}: ${(fs.statSync(file).size / 1024).toFixed(1)} KB`);
}

// O JSON.stringify escreve NaN e infinito como null: a referência esconderia os
// dois. Antes de gravar, procura em cada saída do motor. O -0 só é contado: ele
// é gravado como "-0".
const badNumbers = [];
const negativeZeros = [];
function scanNumbers(value, where) {
  if (typeof value === 'number') {
    if (!Number.isFinite(value)) badNumbers.push(`${where}: ${value}`);
    else if (Object.is(value, -0)) negativeZeros.push(where);
  } else if (Array.isArray(value)) {
    value.forEach((v, i) => scanNumbers(v, `${where}[${i}]`));
  } else if (value && typeof value === 'object') {
    for (const [k, v] of Object.entries(value)) scanNumbers(v, `${where}.${k}`);
  }
}

// ----- criaturas -----
const dir = path.join(CONTENT, 'data', 'bestiario');
const files = fs.readdirSync(dir).filter((f) => f.endsWith('.json')).sort();
const ids = [];
const creatures = {};
let formCount = 0;
let attackCount = 0;
for (const f of files) {
  const c = JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8'));
  if (c.id !== f.slice(0, -5)) throw new Error(`${f}: o id ${c.id} não bate com o nome do arquivo`);
  ids.push(c.id);
  const derived = motor.criatura(c);
  scanNumbers(derived, c.id);
  attackCount += derived.ataques.length;
  const entry = { derived };
  if (c.formas?.length) {
    entry.forms = {};
    for (const forma of c.formas) {
      entry.forms[forma.id] = motor.criatura(motor.comForma(c, forma));
      scanNumbers(entry.forms[forma.id], `${c.id}/${forma.id}`);
      formCount++;
    }
  }
  creatures[c.id] = entry;
}

// a fixture conferida pelo teste do motor da fonte: a entrada dela é a que o
// conversor das fichas escreve. Se o motor der o mesmo para ela e para o JSON
// de content/, as referências acima cobrem os dois caminhos.
const expectedFixture = JSON.parse(fs.readFileSync(path.join(SRC, 'scripts', 'fixtures', 'criaturas-esperado.json'), 'utf8'));
const differs = [];
for (const [id, x] of Object.entries(expectedFixture.criaturas)) {
  if (!creatures[id]) { differs.push(`${id}: não está em content/`); continue; }
  const a = JSON.stringify(motor.criatura(x.entrada));
  const b = JSON.stringify(creatures[id].derived);
  if (a !== b) differs.push(`${id}: o motor dá outro resultado para a entrada da fixture`);
}
for (const id of ids) if (!expectedFixture.criaturas[id]) differs.push(`${id}: não está na fixture`);

// ----- fichas de jogador -----
const readData = (name) => JSON.parse(fs.readFileSync(path.join(CONTENT, 'data', name), 'utf8'));
const kael = JSON.parse(fs.readFileSync(path.join(SRC, 'scripts', 'fixtures', 'kael.json'), 'utf8'));
const sheetInputs = buildSheetInputs({
  kael, formato, acaso,
  weapons: readData('armas.json'), shields: readData('escudos.json'), armors: readData('armaduras.json'),
  races: readData('racas.json'),
});
const sheets = [];
const sheetErrors = [];
const groups = {};
for (const c of sheetInputs) {
  try {
    const out = sheetOutputs({ formato, motor, mesa }, c.ficha);
    scanNumbers(out, `ficha ${c.id}`);
    sheets.push({ ...c, ...out });
    groups[c.grupo] = (groups[c.grupo] || 0) + 1;
  } catch (e) {
    sheetErrors.push(`${c.id}: ${e.message}`);
  }
}
if (sheetErrors.length) {
  for (const e of sheetErrors) console.error(`erro: o motor falhou na ficha ${e}`);
  console.error('nada gravado.');
  process.exit(1);
}
const sheetIds = new Set();
for (const s of sheets) {
  if (sheetIds.has(s.id)) throw new Error(`ficha repetida: ${s.id}`);
  sheetIds.add(s.id);
}

// ----- contas pequenas do personagem -----
const characterCases = buildCharacterCases({
  motor, quase, equip, migra, regras: readData('regras.json'), weapons: readData('armas.json'),
});
const characterCounts = {};
for (const c of characterCases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args)})`);
  characterCounts[c.fn] = (characterCounts[c.fn] || 0) + 1;
}

// ----- o lance e os dados -----
const strikes = buildStrikes({
  combat, fixtureText: fs.readFileSync(path.join(SRC, 'scripts', 'fixtures', 'lances.jsonl'), 'utf8'),
});
strikes.fixed.forEach((c, i) => scanNumbers(c.saida, `lance fixo ${i}`));
strikes.rolled.forEach((c, i) => scanNumbers(c.saida, `lance rolado ${i}`));
strikes.rolls.forEach((c, i) => scanNumbers(c, `rolagem ${i}`));

// ----- as Técnicas -----
const techniqueCases = buildTechniqueCases({
  data, motor, regras: readData('regras.json'), techniques: readData('tecnicas.json'),
  closureFor: await loadTreeClosure({ transform, file: path.join(SRC, 'src', 'components', 'ArvoreTecnicas.astro') }),
});
const techniqueCounts = {};
for (const c of techniqueCases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args)})`);
  techniqueCounts[c.fn] = (techniqueCounts[c.fn] || 0) + 1;
}

// ----- a ficha interativa -----
const editor = await loadSheetEditor({ build, SRC });
const sheetEditor = buildSheetEditorCases({
  editor, sheets, races: readData('racas.json'), attributes: readData('atributos.json'),
  techniques: readData('tecnicas.json'), arts: readData('artes.json'), effects: readData('efeitos.json'),
  pgr: await loadTs('src/lib/ficha-pgr.ts'), tempo: await loadTs('src/lib/combate-tempo.ts'),
  forca: await loadTs('src/lib/forca-empurrao.ts'), weapons: Object.values(equip.ARMA), regras: readData('regras.json'),
  equip, motor,
});
await editor.restore();
const sheetEditorCounts = {};
for (const c of sheetEditor.cases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args)})`);
  sheetEditorCounts[c.fn] = (sheetEditorCounts[c.fn] || 0) + 1;
}

// ----- as contas da hora do card do bestiário -----
const bestiaryCases = buildBestiaryCases({
  motor, vestida, regras: readData('regras.json'), monsters: readData('monsters.json'),
  apMod: loadCardAppearance(path.join(SRC, 'src', 'components', 'BestaCard.astro'), motor),
});
const bestiaryCounts = {};
for (const c of bestiaryCases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args)})`);
  bestiaryCounts[c.fn] = (bestiaryCounts[c.fn] || 0) + 1;
}

// ----- os textos e a ordem do card do bestiário -----
const cardTextCases = buildCardTextCases({
  card: await loadTs('src/lib/besta-card.ts'), motor, monsters: readData('monsters.json'), regras: readData('regras.json'),
  skillNames: Object.fromEntries([...readData('habilidades.json'), ...readData('habilidades-secundarias.json')].map((h) => [h.id, h.nome])),
  artNames: Object.fromEntries(readData('artes.json').map((a) => [a.id, a.nome])),
});
const cardTextCounts = {};
for (const c of cardTextCases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args).slice(0, 80)})`);
  cardTextCounts[c.fn] = (cardTextCounts[c.fn] || 0) + 1;
}
// ----- o contrato da fonte da criatura -----
const sourceFiles = fs.readdirSync(path.join(CONTENT, 'data', 'bestiario')).filter((f) => f.endsWith('.json')).sort();
const sourceCreatures = Object.fromEntries(sourceFiles.map((f) => [f.slice(0, -5),
  JSON.parse(fs.readFileSync(path.join(CONTENT, 'data', 'bestiario', f), 'utf8'))]));
const sourceCases = buildSourceCases({
  schemas: await loadSourceSchema(SRC), sources: sourceCreatures, semeadoDe: acaso.semeadoDe,
  editor: await loadTs('src/lib/bestia-editor.ts'),
});
for (const c of sourceCases.cases) if (c.out.data) scanNumbers(c.out.data, `fonte(${c.name})`);
const skippedByHand = sourceCases.skipped.names.filter((n) => !/^(sorteio|poderes):/.test(n));
if (skippedByHand.length) throw new Error(`casos escritos à mão que não rodaram: ${skippedByHand.join(', ')}`);

// ----- a sessão do Supabase (o auth-js do site atual) -----
const sessionCases = await buildSessionCases({ authJs: loadAuthJs(SRC), supabaseJs: loadStorageKeys(SRC) });
if (sessionCases.threw.length) throw new Error(`cenários da sessão que o auth-js recusou: ${sessionCases.threw.join('; ')}`);

// ----- as leituras do PostgREST (o postgrest-js do site atual) -----
const postgrestRead = await buildPostgrestReadCases({ postgrest: loadPostgrestRead(SRC) });
// ----- as escritas do PostgREST (o postgrest-js do site atual) -----
const postgrestWrite = await buildPostgrestWriteCases({ postgrest: loadPostgrest(SRC) });
const xpInputCases = buildXpInputCases(SRC);

// ----- o Storage do Supabase (o storage-js do site atual) -----
const storageCases = await buildStorageCases({ storage: loadStorage(SRC) });

// ----- a formatação dos Efeitos e o custo da conjuração -----
const artsCases = buildArtsCases({
  fmt: await loadTs('src/lib/artes-fmt.ts'), grid: await loadTs('src/lib/artes-grid.ts'),
  arts: readData('artes.json'), effects: readData('efeitos.json'), regras: readData('regras.json'),
});
const artsCounts = {};
for (const c of artsCases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args)})`);
  artsCounts[c.fn] = (artsCounts[c.fn] || 0) + 1;
}

// ----- o índice das imagens do bestiário -----
const imagesCases = buildImagesCases({
  lib: await loadTs('src/lib/bestiario-imagens.ts'), index: readData('bestiario-imagens.json'),
});
const imagesCounts = {};
for (const c of imagesCases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args).slice(0, 80)})`);
  imagesCounts[c.fn] = (imagesCounts[c.fn] || 0) + 1;
}

// ----- o editor do bestiário -----
const editorSources = fs.readdirSync(path.join(CONTENT, 'data', 'bestiario')).filter((f) => f.endsWith('.json')).sort()
  .map((f) => JSON.parse(fs.readFileSync(path.join(CONTENT, 'data', 'bestiario', f), 'utf8')));
const bestiaryEditorCases = buildBestiaryEditorCases({
  editor: await loadTs('src/lib/bestia-editor.ts'), sources: editorSources,
});
const bestiaryEditorCounts = {};
for (const c of bestiaryEditorCases) {
  scanNumbers(c.out, `${c.fn}(${JSON.stringify(c.args).slice(0, 80)})`);
  bestiaryEditorCounts[c.fn] = (bestiaryEditorCounts[c.fn] || 0) + 1;
}
// ----- a ficha gravada na personagens e lida de volta -----
loadWriteGuards(path.join(SRC, 'src', 'pages', 'ficha.astro'));
const writeCases = buildCharacterWriteCases({ sheets, formato });
for (const c of writeCases) scanNumbers(c.leitura, `leitura(${c.id})`);
// ----- o rolador de dados -----
const roller = await loadRoller({
  transform, file: path.join(SRC, 'src', 'components', 'RoladorDados.astro'), pool: motor.pool, semeadoDe: acaso.semeadoDe,
});
const rollerCases = buildRollerCases({ roller, semeadoDe: acaso.semeadoDe });
for (const c of rollerCases.rolls) scanNumbers(c, `rolador(${c.in.atr},${c.in.hab},${c.in.esp},${c.in.bonus})`);
for (const c of rollerCases.bonus) scanNumbers(c.out, `parseBonus(${c.text})`);
for (const c of rollerCases.pools) scanNumbers(c.out, `pool(${c.args})`);

// ----- a colação -----
const collate = buildCollateCases({
  acaso,
  lists: [
    readData('efeitos.json').map((x) => x.nome), readData('tecnicas.json').map((x) => x.nome),
    readData('artes.json').map((x) => x.nome), readData('caminhos.json').map((x) => x.nome),
    readData('habilidades-secundarias.json').map((x) => x.nome), readData('monsters.json').map((x) => x.nome),
    readData('glossario.json').map((x) => x.termo),
  ],
});

if (negativeZeros.length) console.log(`${negativeZeros.length} -0 nas saídas, gravados como "-0"`);
if (badNumbers.length) {
  for (const b of badNumbers) console.error(`erro: número não finito em ${b}`);
  console.error('nada gravado: o motor deu NaN ou infinito.');
  process.exit(1);
}

write('source.json', source);
write('bestiary-ids.json', { source, count: ids.length, ids });
write('creatures.json', {
  source,
  note: 'criatura() do motor para cada content/data/bestiario/<id>.json; forms: criatura(comForma(principal, forma))',
  count: ids.length,
  creatures,
});

// ----- Mulberry32 -----
// As sementes como o TypeScript as recebe: um número de JavaScript qualquer,
// reduzido a 32 bits sem sinal por `>>> 0`. `seedU32` é o resultado dessa
// redução; `u32` é cada saída vezes 2^32 (inteiro exato, as STEPS saídas) e
// `f64` são as primeiras F64_STEPS saídas como o JavaScript as devolve (a
// divisão por 2^32 é exata, então o resto se confere pelo `u32`).
const SEEDS = [0, 1, 2, 10, 42, 12345, 2 ** 31 - 1, 2 ** 31, 2 ** 32 - 1, 2 ** 32, 2 ** 32 + 5,
  -1, -2, -12345, -(2 ** 31), -(2 ** 32) + 1, 3.7, -3.7, 0x6d2b79f5,
  // as sementes que os testes e a bancada da fonte usam
  1234, 771107, 20260902, 20260903];
const STEPS = 1000;
const F64_STEPS = 50;
const sequences = SEEDS.map((seed) => {
  const next = acaso.semeadoDe(seed);
  const f64 = [];
  const u32 = [];
  for (let i = 0; i < STEPS; i++) {
    const x = next();
    if (i < F64_STEPS) f64.push(x);
    u32.push(x * 4294967296);
  }
  return { seed, seedU32: seed >>> 0, u32, f64 };
});
write('mulberry32.json', { source, steps: STEPS, f64Steps: F64_STEPS, sequences });
write('sheets.json', {
  source,
  note: 'ficha: a entrada; leitura: fichaParaLeitura; gravar: fichaParaGravar; numeros: numerosPersonagem; '
    + 'combate: combatePersonagem; resumo: resumoFicha (mesa-ficha.ts); banco: resumoParaBanco(resumo). '
    + 'O lote é montado por tools/parity/sheets.mjs. -0 gravado como "-0".',
  count: sheets.length,
  groups,
  sheets,
}, 'sheets');
write('character.json', {
  source,
  note: 'Cada caso: fn (a função do TypeScript), args e out. null num parâmetro opcional quer dizer não passado. '
    + 'O lote é montado por tools/parity/character.mjs. -0 gravado como "-0".',
  count: characterCases.length,
  counts: characterCounts,
  cases: characterCases,
}, 'cases');
write('strikes.json', {
  source,
  note: 'fixed: resolverGolpe(entrada, fonteFixa(sorteio)) de cada lance de scripts/fixtures/lances.jsonl; '
    + `rolled: os mesmos lances pela fonteRolada com um Mulberry32 só (semente ${ROLLED_SEED}), draws = números já entregues; `
    + `rolls: rolarExpr com um Mulberry32 só (semente ${ROLLS_SEED}). Montado por tools/parity/strikes.mjs. -0 gravado como "-0".`,
  rolledSeed: ROLLED_SEED,
  rollsSeed: ROLLS_SEED,
  counts: { fixed: strikes.fixed.length, rolled: strikes.rolled.length, rolls: strikes.rolls.length },
  fixed: strikes.fixed,
  rolled: strikes.rolled,
  rolls: strikes.rolls,
}, ['fixed', 'rolled', 'rolls']);
write('techniques.json', {
  source,
  note: 'Cada caso: fn, args e out. modProeza (src/lib/data.ts) e closure '
    + '(o fecho dos pré-requisitos de src/components/ArvoreTecnicas.astro, recortado do arquivo; out = cadeia e XP). '
    + 'Montado por tools/parity/techniques.mjs.',
  count: techniqueCases.length,
  counts: techniqueCounts,
  cases: techniqueCases,
}, 'cases');
console.log(`${techniqueCases.length} casos das Técnicas`);
write('collate.json', {
  source,
  note: "Cada par: [a, b, pt, base, numerico], o sinal de a.localeCompare(b, 'pt'), com { sensitivity: 'base' } e com "
    + "{ numeric: true, sensitivity: 'base' }, no Node que gerou. Bordas, vizinhos dos nomes do livro ordenados e pares "
    + `sorteados (semente ${COLLATE_SEED}). Montado por tools/parity/collate.mjs.`,
  node: process.version,
  icu: process.versions.icu,
  names: collate.names,
  count: collate.pairs.length,
  pairs: collate.pairs,
}, 'pairs');
console.log(`${collate.pairs.length} pares da colação (${collate.names} nomes)`);
write('arts.json', {
  source,
  note: 'Cada caso: fn, args e out. idDe, formaDe, rank, ordemPar, valorPar e PAR_FORMA (src/lib/artes-fmt.ts); '
    + 'custoDe (src/lib/artes-grid.ts, sem a Velocidade); manaPaga: o custoDe com a Centelha somada do desconto da '
    + 'fonte do elemento (regras.json, arcano.fonteElemental), porque a fonte só tem o texto no TypeScript. '
    + `Listas sorteadas com a semente ${ARTS_SEED}. Montado por tools/parity/arts.mjs. -0 gravado como "-0".`,
  count: artsCases.length,
  counts: artsCounts,
  cases: artsCases,
}, 'cases');
console.log(`${artsCases.length} casos das Artes (formatação e custo)`);

write('bestiary-images.json', {
  source,
  note: 'Cada caso: fn, args e out. lerIndice e imagensDe (src/lib/bestiario-imagens.ts) sobre o content/data/bestiario-imagens.json '
    + 'e sobre valores malformados de propósito; imagensDeMalformado: o imagensDe do índice lido de cada valor malformado (args: o valor e a criatura). Montado por tools/parity/images.mjs. -0 gravado como "-0".',
  count: imagesCases.length,
  counts: imagesCounts,
  cases: imagesCases,
}, 'cases');
console.log(`${imagesCases.length} casos do índice das imagens do bestiário`);
write('bestiary-editor.json', {
  source,
  note: 'Cada caso: fn, args e out. novaCriatura, faltasDoRascunho, derivados e rolagemAtaque (src/lib/bestia-editor.ts) sobre as '
    + 'fontes de content/data/bestiario, rascunhos sem os textos do autor e fontes com um valor mudado (derivados: args = o id da '
    + 'fonte ou @nova, as mudanças por caminho e os textos tirados). Montado por tools/parity/bestiary-editor.mjs. -0 gravado como "-0".',
  count: bestiaryEditorCases.length,
  counts: bestiaryEditorCounts,
  cases: bestiaryEditorCases,
}, 'cases');
console.log(`${bestiaryEditorCases.length} casos do editor do bestiário`);
write('character-write.json', {
  source,
  note: 'Para cada ficha do lote de sheets.json (por id): ficha = o que a tela guarda e manda ao banco (fichaParaGravar, depois do '
    + 'JSON.stringify e do JSON.parse do localStorage); nome e conceito = as colunas, pelo script de src/pages/ficha.astro; novo, mesa e '
    + 'atualizar = o corpo do insert, do insert na mesa e do update, como o JSON.stringify do supabase-js os escreve; leitura = a ficha '
    + `aberta de volta (fichaParaLeitura). Usuário ${WRITE_USER}, mesa ${WRITE_TABLE}, hora ${WRITE_TIME} (inventados). Montado por tools/parity/character-write.mjs.`,
  count: writeCases.length,
  cases: writeCases,
}, 'cases');
console.log(`${writeCases.length} fichas gravadas e lidas de volta`);
write('roller.json', {
  source,
  note: 'rolls: o clique em Rolar do RoladorDados.astro (o script da fonte, sem mudança, num DOM de mentira); in = os textos dos campos '
    + `e a semente do Mulberry32 (a de cada caso é ${ROLLER_SEED} mais o índice); poolLine = a linha Pool: da página; pool = dados e bônus lidos dela; `
    + 'result = lido do HTML que a página monta (faces, índices descartados, +2 do pool, faces do Bônus, fixo, total, sucesso, Alvo e Margens). '
    + 'roll false: só a linha do pool. bonus: o parseBonus sozinho. pools: o pool do motor.ts sozinho (args, out = dados, bonus, soma). Montado por tools/parity/roller.mjs. -0 gravado como "-0".',
  seed: ROLLER_SEED,
  counts: { rolls: rollerCases.rolls.length, bonus: rollerCases.bonus.length, pools: rollerCases.pools.length },
  rolls: rollerCases.rolls,
  bonus: rollerCases.bonus,
  pools: rollerCases.pools,
}, ['rolls', 'bonus', 'pools']);
console.log(`${rollerCases.rolls.length} rolagens e ${rollerCases.bonus.length} leituras do Bônus do rolador`);
write('card-text.json', {
  source,
  note: 'Cada caso: fn, args e out (src/lib/besta-card.ts). Os cards são os do content/data/monsters.json e as formas dele; null num argumento '
    + 'opcional quer dizer não passado. habilidadesDeTreino com nomes null usa o catálogo (habilidades e secundárias); baseTxt traz os nomes das Artes. '
    + 'Montado por tools/parity/card-text.mjs. -0 gravado como "-0".',
  count: cardTextCases.length,
  counts: cardTextCounts,
  cases: cardTextCases,
}, 'cases');
console.log(`${cardTextCases.length} casos dos textos do card`);
write('source-contract.json', {
  source,
  note: 'cases: o contrato da fonte da criatura (scripts/criatura-schema.mjs, criaturaParaLeituraSchema.safeParse) sobre a fonte de base com as mudanças ops '
    + '(set, del, rename, reverse, push, refeitas igual no Rust); out = aceita (same: a saída é a própria fonte; ou data) ou recusada (issues: code, path, message, unionErrors). '
    + 'draft: o validarRascunho de src/lib/bestia-editor.ts; json: o paraJson (len em bytes, fnv = FNV-1a de 32 bits do texto, text em alguns). '
    + 'Montado por tools/parity/source-contract.mjs.',
  seed: SOURCE_SEED,
  counts: { cases: sourceCases.cases.length, draft: sourceCases.draft.length, json: sourceCases.json.length, semCaso: sourceCases.skipped.threw,
    aceitos: sourceCases.cases.filter((c) => c.out.ok).length },
  cases: sourceCases.cases,
  draft: sourceCases.draft,
  json: sourceCases.json,
}, ['cases', 'draft', 'json']);
console.log(`${sourceCases.cases.length} casos do contrato da fonte (${sourceCases.cases.filter((c) => c.out.ok).length} aceitos), ${sourceCases.draft.length} rascunhos, ${sourceCases.json.length} JSON; ${sourceCases.skipped.threw} sem caso`);
write('session.json', {
  source,
  note: 'cases: o auth-js do site atual (@supabase/auth-js, build CommonJS) com um window e um armazenamento de mentira, o fetch roteirizado, o relógio parado '
    + `(agora = ${SESSION_NOW_S} s) e sem renovação por relógio; cada cenário parte do texto guardado em ${SESSION_KEY} (stored) e roda os passos (getSession, signOut, url, otp, signUp); `
    + 'cada passo registra session (o objeto ou null), requests (método, URL, cabeçalhos na ordem e corpo), storage (as chaves e os textos ao fim), em url, hashAssigned, em otp, otpError, e em signUp, signUpUser e signUpError. '
    + `O projeto é ${SESSION_URL} e a chave anon ${SESSION_ANON} (inventados). keys: a chave do armazenamento que o supabase-js escolhe para cada URL. Montado por tools/parity/session.mjs.`,
  nowSeconds: SESSION_NOW_S,
  counts: { cases: sessionCases.cases.length, keys: sessionCases.keys.length },
  cases: sessionCases.cases,
  keys: sessionCases.keys,
}, ['cases']);
console.log(`${sessionCases.cases.length} cenários da sessão, ${sessionCases.keys.length} chaves do armazenamento`);
write('postgrest-read.json', {
  source,
  note: 'cases: o postgrest-js do site atual (@supabase/postgrest-js, build CommonJS) com o fetch de mentira; cada cenário é a chamada (table, columns, options e a cadeia chain na ordem do site, ou rpc e args) e out.request: o método, a URL, os cabeçalhos (nomes em minúsculas, em ordem alfabética) e o corpo. '
    + `O projeto é ${READ_URL} e a chave anon ${READ_ANON}, o token ${READ_TOKEN} (inventados). Montado por tools/parity/postgrest-read.mjs.`,
  url: READ_URL,
  anon: READ_ANON,
  token: READ_TOKEN,
  counts: { cases: postgrestRead.cases.length },
  cases: postgrestRead.cases,
}, ['cases']);
console.log(`${postgrestRead.cases.length} cenários das leituras do PostgREST`);
write('postgrest-write.json', {
  source,
  note: 'cases: o postgrest-js do site atual (@supabase/postgrest-js, build CommonJS) com o fetch roteirizado; cada cenário é a chamada (table, verb, values, options e a cadeia chain de métodos, na ordem em que o site os chama) e a resposta (responses); '
    + 'out.request: o método, a URL, os cabeçalhos (nomes em minúsculas, em ordem alfabética) e o corpo; out.result: data, count, status e o error (message e code; transport: o fetch falhou). '
    + `O projeto é ${WRITE_URL} e a chave anon ${WRITE_ANON}, o token ${WRITE_TOKEN} (inventados). Montado por tools/parity/postgrest-write.mjs.`,
  url: WRITE_URL,
  anon: WRITE_ANON,
  token: WRITE_TOKEN,
  counts: { cases: postgrestWrite.cases.length, xpInput: xpInputCases.length },
  cases: postgrestWrite.cases,
  xpInput: xpInputCases,
}, ['cases']);
console.log(`${postgrestWrite.cases.length} cenários das escritas do PostgREST`);
const groupText = buildGroupTextCases(SRC);
write('group-text.json', {
  source,
  note: 'places: cada texto de erro do Grupo da mesa, com o arquivo e a linha da fonte onde o trecho começa (o gerador corta o trecho, confere que ele ainda é o esperado e o executa); cases: a mensagem do banco (error.message do postgrest-js) e o texto que cada função devolve para ela (texts); fixed: o texto que não depende da mensagem. Montado por tools/parity/group-text.mjs.',
  counts: { cases: groupText.cases.length, places: groupText.places.length },
  places: groupText.places,
  fixed: groupText.fixed,
  cases: groupText.cases,
}, ['cases']);
console.log(`${groupText.cases.length} mensagens nos ${groupText.places.length} textos de erro do Grupo`);
const cardAstro = buildCardAstroCases({
  srcDir: SRC, monsters: readData('monsters.json'),
  apMod: loadCardAppearance(path.join(SRC, 'src', 'components', 'BestaCard.astro'), motor),
});
const cardAstroCounts = {};
for (const c of cardAstro.cases) {
  scanNumbers(c.out, `card-astro:${c.fn}(${JSON.stringify(c.args).slice(0, 80)})`);
  cardAstroCounts[c.fn] = (cardAstroCounts[c.fn] || 0) + 1;
}
write('card-astro.json', {
  source,
  note: 'Cada caso: fn, args e out (e id quando é de uma criatura ou forma). Os textos que o BestaCard.astro escreve sozinho (a Ameaça em losangos, '
    + 'o uso do poder natural, o "resiste" e o perfil da Couraça): places são os trechos da fonte que o gerador corta, confere e executa; os cards '
    + 'são os do content/data/monsters.json e as formas dele (nenhum tem poder natural hoje, então os usos vêm de uma grade). null num argumento '
    + 'que o texto chama de undefined. Montado por tools/parity/card-astro.mjs. -0 gravado como "-0".',
  count: cardAstro.cases.length,
  counts: cardAstroCounts,
  naturals: cardAstro.naturals,
  places: cardAstro.places,
  cases: cardAstro.cases,
}, 'cases');
console.log(`${cardAstro.cases.length} casos dos textos do BestaCard.astro`);
const reachCases = buildReachCases({
  lib: await import(pathToFileURL(path.join(SRC, 'scripts/lib-alcance-ataque.mjs')).href),
  creatures: Object.values(sourceCreatures), weapons: readData('armas.json'), regras: readData('regras.json'),
});
write('reach.json', {
  source,
  note: 'Cada caso: ataque e corpo (os campos que a conta lê) e out, a saída de alcanceDoAtaque '
    + '(scripts/lib-alcance-ataque.mjs) com os dados de content/data. Nos do bestiário, escrito é o alcance gravado '
    + 'no ataque. Montado por tools/parity/reach.mjs.',
  count: reachCases.length,
  cases: reachCases,
}, 'cases');
console.log(`${reachCases.length} casos do alcance`);
const armorNameOrder = buildArmorNameOrderCases(SRC);
write('armor-name-order.json', {
  source,
  note: 'places: os trechos da fonte (arquivo, linha, âncora) que o gerador corta, confere e executa; cases: a peça de armadura (beforeMemory e afterMemory: o texto da peça em memória, antes e depois de renomear, na forma de leitura que o motor vê; before e after: o texto como a tela grava (forma gravada); names: os nomes escritos no campo, em ordem; afterKeys: as chaves em ordem). path: a (adicionada nesta sessão), b (gravada, lida de novo), c (ficha antiga ou peça lida com item e ajuste). Montado por tools/parity/armor-name-order.mjs.',
  counts: { cases: armorNameOrder.cases.length, places: armorNameOrder.places.length },
  places: armorNameOrder.places,
  cases: armorNameOrder.cases,
}, ['cases']);
console.log(`${armorNameOrder.cases.length} caminhos da ordem do nome da armadura`);
write('storage.json', {
  source,
  note: 'cases: o storage-js do site atual (@supabase/storage-js, build CommonJS) com o fetch roteirizado; cada cenário é a operação (op: signedUrl, signedUrls, upload, remove, publicUrl), o balde, o caminho, o arquivo (file, em base64) e a resposta (responses); '
    + 'out.request: o método, a URL passada ao fetch (url), a URL como o fetch a manda (wire, sem o fragmento), os cabeçalhos (minúsculos, em ordem alfabética), o corpo texto (body) ou os bytes do multipart em base64 com a fronteira trocada por BOUNDARY (multipart); out.result: data e error (name, message, status, statusCode, code), ou threw. '
    + `O projeto é ${STORAGE_URL}, a chave anon ${STORAGE_ANON} e o token ${STORAGE_TOKEN} (inventados). Montado por tools/parity/storage.mjs.`,
  url: STORAGE_URL,
  anon: STORAGE_ANON,
  token: STORAGE_TOKEN,
  counts: { cases: storageCases.cases.length },
  cases: storageCases.cases,
}, ['cases']);
console.log(`${storageCases.cases.length} cenários do Storage`);
write('sheet-editor.json', {
  source,
  note: 'As contas de src/lib/ficha-engine.ts, rodadas pelas funções internas do montarFicha num DOM falso '
    + '(tools/parity/sheet-editor.mjs). inputs: as fichas depois do normalize da fonte, por id, com o massaEscolhida; '
    + 'cada caso cita o id. fresh, xpGasto (as parcelas do recompute), capFor, pisoAttr, trocaDeRaca (o ouvinte de '
    + '#raca-sel), clampSpecs, tecnicas (as pílulas que o renderCaminhos marca), efeitosAoAlcance e deslocamento (o '
    + 'renderDerived: a penalidade física, o deslocamento e as medidas com a penalidade); anatomiaDaFicha e linhasComExtra '
    + '(src/lib/ficha-pgr.ts), tetoDaRajada da classe do item, e alcanceArremesso (src/lib/forca-empurrao.ts); '
    + 'forca (o renderForca: FAA, alturas, faixas, tabela de arremesso, velocidade com carga, a corrida com a '
    + 'penalidade), carga, cargaEscrita, numPeso e r1n; pecaNova (o pecaPara), baseCampo, escreveCampo e restaurarItem '
    + '(src/lib/equip.ts), ehDuasMaos, marcarUso (o conjunto antes e o depois) e ataqueDuplo (o duplaConj).',
  count: sheetEditor.cases.length,
  counts: sheetEditorCounts,
  inputs: sheetEditor.inputs,
  cases: sheetEditor.cases,
}, 'cases');
console.log(`${sheetEditor.cases.length} casos da ficha interativa`);
write('derived-terms.json', {
  source,
  note: 'As frases dos balões dos Derivados (o `data-calc` do renderDerived de src/lib/ficha-engine.ts), por ficha: sheet (a ficha inteira depois do prepare) e rows (label, value e calc de cada Derivado, na ordem em que a tela os escreve). Montado por tools/parity/sheet-editor.mjs.',
  count: sheetEditor.derivedPhrases.length,
  cases: sheetEditor.derivedPhrases,
}, 'cases');
write('bestiary-card.json', {
  source,
  note: 'Cada caso: fn, args e out. linhaPVNaZona e massaDaConta (src/lib/motor.ts), poolComPenalidade '
    + '(src/lib/defesa-vestida.ts) e apMod (o aparenciaMod do motor, que o src/components/BestaCard.astro chama). '
    + 'null num argumento é o undefined. Montado por tools/parity/bestiary.mjs.',
  count: bestiaryCases.length,
  counts: bestiaryCounts,
  cases: bestiaryCases,
}, 'cases');
console.log(`${bestiaryCases.length} casos das contas do card`);
console.log(`${strikes.fixed.length} lances (fixos e rolados), ${strikes.rolls.length} rolagens`);
console.log(`${characterCases.length} casos das contas pequenas em ${Object.keys(characterCounts).length} funções`);
console.log(`${sheets.length} fichas: ${Object.entries(groups).map(([g, n]) => `${g} ${n}`).join(', ')}`);

console.log(`${ids.length} criaturas, ${formCount} formas, ${attackCount} ataques; ${SEEDS.length} sementes × ${STEPS}`);
if (differs.length) {
  console.log(`a fixture criaturas-esperado.json difere em ${differs.length} caso(s):`);
  for (const d of differs.slice(0, 20)) console.log('  ' + d);
} else {
  console.log('a fixture criaturas-esperado.json dá o mesmo resultado que content/ nas criaturas que ela cobre');
}

// Os arquivos `dados/criatura/<id>.json` (o card completo que o editor do bestiário busca), pela rota do site atual.
const creatureRoute = await loadTs('src/pages/dados/criatura/[id].json.ts');
const creatureFiles = await buildCreatureFiles(creatureRoute, readData('monsters.json'));
write('creature-files.json', {
  source,
  note: 'O texto que o GET da rota src/pages/dados/criatura/[id].json.ts devolve para cada criatura (o mesmo que o astro build grava em dist/dados/criatura/): files tem o id, o tamanho em bytes e o SHA-1 do texto, na ordem do monsters.json; samples tem o texto inteiro de três criaturas. Montado por tools/parity/creature-files.mjs.',
  count: creatureFiles.files.length,
  files: creatureFiles.files,
  samples: creatureFiles.samples,
}, 'files');
console.log(`${creatureFiles.files.length} arquivos de criatura (dados/criatura)`);

// As probabilidades da Área do Mestre (src/pages/mestre.astro), cortadas da página e executadas.
const probabilities = await buildProbabilityCases({
  srcDir: SRC, transform, regras: JSON.parse(fs.readFileSync(path.join(SRC, 'src', 'data', 'regras.json'), 'utf8')),
});
const probabilityCounts = {};
for (const c of probabilities.cases) probabilityCounts[c.fn] = (probabilityCounts[c.fn] || 0) + 1;
write('probabilities.json', {
  source,
  note: 'As probabilidades da Área do Mestre (src/pages/mestre.astro): places são os trechos da fonte que o gerador corta, confere e executa; cases são as funções (distN, totais, pGE, pSucesso, dadosStr, alvo), cada uma com args e out; tables são as tabelas da página (as chances por Soma, a régua Fácil/Média/Difícil, o mapa de sucesso com as cores, a legenda, os degraus de regras.dificuldade e as duas listas de exemplos). Montado por tools/parity/probabilities.mjs.',
  count: probabilities.cases.length,
  counts: probabilityCounts,
  places: probabilities.places,
  tables: probabilities.tables,
  cases: probabilities.cases,
}, 'cases');
console.log(`${probabilities.cases.length} casos das probabilidades da Área do Mestre`);
// A conta da bolsa da Calculadora de Recompensa (src/lib/recompensa.ts) e os textos do componente, executados.
const rewardModule = await loadTs('src/lib/recompensa.ts');
const rewardData = (name) => JSON.parse(fs.readFileSync(path.join(SRC, 'src', 'data', name), 'utf8'));
const reward = await buildRewardCases({ srcDir: SRC, rec: rewardModule, transform, REC: rewardData('recompensas.json'), RENDA: rewardData('renda.json') });
const rewardCounts = {};
for (const c of reward.cases) rewardCounts[c.fn] = (rewardCounts[c.fn] || 0) + 1;
write('reward.json', {
  source,
  note: 'A conta da bolsa (src/lib/recompensa.ts, executada) e os textos da Calculadora de Recompensa (o script de src/components/CalculadoraRecompensa.astro, cortado e executado): places são os trechos que o gerador corta e confere; cases são arred, valorDoDesafio, valorDaPericia, desafioDoEncontro e calcularRecompensa (com a mensagem do erro quando a conta recusa), textos (a linha da bolsa e o recibo), estimar, semValor e ptNumber (toLocaleString pt-BR do Node); juntar é a tabela "Quanto quem paga consegue juntar" de src/pages/recompensa.astro. Montado por tools/parity/reward.mjs.',
  count: reward.cases.length,
  counts: { ...rewardCounts, ...reward.counts },
  places: reward.places,
  juntar: reward.juntar,
  cases: reward.cases,
}, 'cases');
console.log(`${reward.cases.length} casos da conta e dos textos da recompensa`);
// A lista da página `marcadores/` (src/pages/marcadores.astro), cortada do script da página e executada.
const markers = await buildMarkerCases({
  srcDir: SRC, transform,
  tecnicas: JSON.parse(fs.readFileSync(path.join(SRC, 'src', 'data', 'tecnicas.json'), 'utf8')),
  artes: JSON.parse(fs.readFileSync(path.join(SRC, 'src', 'data', 'artes.json'), 'utf8')),
});
write('markers.json', {
  source,
  note: 'A lista da página marcadores/ (src/pages/marcadores.astro): places é o trecho do script da página que o gerador corta, confere e executa; cases são o HTML que a função render escreve em #mk-out para cada lista de marcadores (args), com a base /centelha-rpg; data é o que a lista lê de cada Técnica (id, nome, caminho, nível) e de cada Arte (id, nome, categoria), na ordem dos arquivos. Montado por tools/parity/markers.mjs.',
  count: markers.cases.length,
  places: markers.places,
  data: markers.data,
  cases: markers.cases,
}, 'cases');
console.log(`${markers.cases.length} listas da página dos marcadores`);
// O "Adicionar à Mesa" do bestiário (src/pages/bestiario.astro): as chamadas ao PostgREST, o duplicado, os textos e a ordem.
const tableCreatures = await buildTableCreatureCases({ srcDir: SRC, postgrest: { PostgrestClient: loadPostgrest(SRC).PostgrestClient } });
write('table-creatures.json', {
  source,
  note: 'O "Adicionar à Mesa" do bestiario.astro (abrirMesas): cases são as chamadas que o postgrest-js do site atual faz (pedido e resposta) com a cadeia de métodos da fonte; duplicate é a regra "duplicado ou único é aceito", e texts os avisos, cortados da fonte e executados (places diz o arquivo e a linha); order é a ordem das mesas pelo localeCompare da fonte.',
  counts: { cases: tableCreatures.cases.length, duplicate: tableCreatures.duplicate.length, order: tableCreatures.order.length },
  anon: tableCreatures.anon,
  token: tableCreatures.token,
  places: tableCreatures.places,
  texts: tableCreatures.texts,
  duplicate: tableCreatures.duplicate,
  order: tableCreatures.order,
  cases: tableCreatures.cases,
}, ['cases', 'duplicate', 'order']);
console.log(`${tableCreatures.cases.length} chamadas, ${tableCreatures.duplicate.length} mensagens de duplicado e ${tableCreatures.order.length} ordens do Adicionar à Mesa`);
// A página "Mesas / Fichas" (src/pages/mesas.astro): o `<script>` dela rodando de verdade contra o postgrest-js e o storage-js.
const tablesPage = await buildTablesPageCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), storage: loadStorage(SRC), transform });
write('tables-page.json', {
  source,
  note: 'A página Mesas / Fichas do site atual (mesas.astro): cases são os cenários, com as respostas que o fetch de mentira deu (scenario), os pedidos que a página fez por rota (out.requests), o HTML que escreveu (out.dom), os cartões e textos lidos dele (out.facts) e o que cada ação fez (out.actions). Os pedidos saem do postgrest-js e do storage-js reais; a página é o <script> do mesas.astro cortado e executado.',
  counts: { cases: tablesPage.cases.length },
  uid: tablesPage.uid,
  anon: tablesPage.anon,
  token: tablesPage.token,
  url: tablesPage.url,
  cases: tablesPage.cases,
}, 'cases');
console.log(`${tablesPage.cases.length} cenários da página Mesas / Fichas`);
// O Diário da mesa (src/pages/mesa/diario.astro): o `<script>` dele rodando de verdade contra o postgrest-js.
const diaryPage = await buildDiaryPageCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), transform });
write('diary-page.json', {
  source,
  note: 'O Diário da mesa do site atual (mesa/diario.astro): cases são os cenários, com as respostas que o fetch de mentira deu (scenario), os pedidos que a página fez por rota (out.requests), o que cada lista mostra (out.facts) e, por ação, os diálogos e os atrasos (out.actions). As funções do mesa-core.ts que a página usa são cortadas da fonte e executadas.',
  counts: { cases: diaryPage.cases.length },
  anon: diaryPage.anon,
  token: diaryPage.token,
  url: diaryPage.url,
  mesa: diaryPage.mesa,
  now: diaryPage.now,
  cases: diaryPage.cases,
}, 'cases');
console.log(`${diaryPage.cases.length} cenários do Diário da mesa`);
// Os arquivos da mesa (src/pages/mesa/arquivos.astro): o `<script>` dele rodando de verdade contra o postgrest-js e o storage-js.
const tableFilesPage = await buildTableFilesPageCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), storage: loadStorage(SRC), transform });
write('table-files-page.json', {
  source,
  note: 'Os arquivos da mesa do site atual (mesa/arquivos.astro): cases são os cenários, com as respostas que o fetch de mentira deu (scenario), os pedidos que a página fez por rota (out.requests, com o multipart do envio), o que a lista mostra (out.open e out.actions[].lista) e, por ação, os diálogos, as URLs abertas e o diálogo do link. O esc e o nomesDe do mesa-core.ts são cortados da fonte e executados.',
  counts: { cases: tableFilesPage.cases.length },
  anon: tableFilesPage.anon,
  token: tableFilesPage.token,
  url: tableFilesPage.url,
  mesa: tableFilesPage.mesa,
  uid: tableFilesPage.uid,
  now: tableFilesPage.now,
  cases: tableFilesPage.cases,
}, 'cases');
console.log(`${tableFilesPage.cases.length} cenários dos arquivos da mesa`);

// As criaturas da mesa (src/pages/mesa/criaturas.astro): o `<script>` dele rodando de verdade contra o postgrest-js.
const creaturesPage = await buildCreaturesPageCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), transform });
write('creatures-page.json', {
  source,
  note: 'As criaturas da mesa do site atual (mesa/criaturas.astro): cases são os cenários, com as respostas que o fetch de mentira deu (scenario), os pedidos que a página fez por rota (out.requests), as linhas que ela guardou e o texto de erro ou de vazio (out.open e out.actions[].linhas) e, por ação, os diálogos, o que a janela da variante tinha ao salvar e os atrasos. O modelo da criatura, o card e as imagens (mesa-bestiario.ts) são de mentira; esc, norm, debounce, bancoAntigo e semMigracao14 do mesa-core.ts são cortados da fonte e executados.',
  counts: { cases: creaturesPage.cases.length },
  anon: creaturesPage.anon,
  token: creaturesPage.token,
  url: creaturesPage.url,
  mesa: creaturesPage.mesa,
  cases: creaturesPage.cases,
}, 'cases');
console.log(`${creaturesPage.cases.length} cenários das criaturas da mesa`);

// A página da ficha salva (src/pages/personagem.astro), só a leitura: o `main()` dela rodando de verdade.
const characterPage = await buildCharacterPageCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), storage: loadStorage(SRC), transform });
write('character-page.json', {
  source,
  note: 'A página da ficha salva do site atual (personagem.astro), só a abertura: cases são os cenários, com o endereço (scenario.query), as respostas que o fetch de mentira deu (scenario.responses), os pedidos que a página fez por rota (out.requests) e o que escreveu (out.facts). Os pedidos saem do postgrest-js real; a página é o <script> do personagem.astro cortado e executado, com o painel da ficha trocado por um registrador.',
  counts: { cases: characterPage.cases.length },
  uid: characterPage.uid,
  anon: characterPage.anon,
  token: characterPage.token,
  url: characterPage.url,
  cases: characterPage.cases,
}, 'cases');
console.log(`${characterPage.cases.length} cenários da página da ficha`);
// A ficha resumida (src/lib/ficha-card.ts): o cardFichaHTML executado, com o dicionário do nomes-ficha.json.ts.
const fichaCard = await buildFichaCardCases({ loadTs, loadBundle, sheets });
write('ficha-card.json', {
  source,
  note: 'A ficha resumida do site atual (ficha-card.ts): names é o dicionário que o nomes-ficha.json.ts serve; fichas são as do sheets.json (pelo id) com o HTML do cardFichaHTML sem opções; opcoes, uma grade de opções (retrato, mesa, nome, pos) sobre a primeira ficha (pelo id); hostis, fichas com HTML nos textos livres (com a ficha); semNomes, o card sem o dicionário (as do sheets.json pelo id, as hostis pelo id de hostis). O HTML vai sem os espaços entre etiquetas (veja tools/parity/ficha-card.mjs).',
  counts: { fichas: fichaCard.fichas.length, opcoes: fichaCard.opcoes.length, hostis: fichaCard.hostis.length, semNomes: fichaCard.semNomes.length },
  names: fichaCard.names,
  fichas: fichaCard.fichas,
  opcoes: fichaCard.opcoes,
  hostis: fichaCard.hostis,
  semNomes: fichaCard.semNomes,
}, ['fichas', 'opcoes', 'hostis', 'semNomes']);
console.log(`${fichaCard.fichas.length + fichaCard.opcoes.length + fichaCard.hostis.length + fichaCard.semNomes.length} cards da ficha resumida`);
// O retrato e os arquivos da ficha salva (a mesma página): o código dela rodando de verdade contra o postgrest-js e o storage-js.
const characterFiles = await buildCharacterFilesCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), storage: loadStorage(SRC), transform });
write('character-files.json', {
  source,
  note: 'O retrato e os arquivos da ficha salva do site atual (personagem.astro): cases são os cenários, com o endereço (scenario.query), as respostas que o fetch de mentira deu (scenario.responses), os pedidos por rota (out.requests, o envio com o multipart e a fronteira trocada por BOUNDARY), o que a página escreveu ao abrir (out.open) e o que cada ação fez (out.actions). Os pedidos saem do postgrest-js e do storage-js reais; a página é o <script> do personagem.astro cortado e executado, e nenhum envio vai ao Storage de verdade.',
  counts: { cases: characterFiles.cases.length },
  uid: characterFiles.uid,
  anon: characterFiles.anon,
  token: characterFiles.token,
  url: characterFiles.url,
  now: characterFiles.now,
  cases: characterFiles.cases,
}, 'cases');
console.log(`${characterFiles.cases.length} cenários do retrato e dos arquivos da ficha`);
// Abrir a mesa (src/lib/mesa-core.ts: abrirMesa, ligarCabecalho e nomesDe; as abas de src/lib/mesa-abas.ts): o código rodando de verdade.
const tableOpen = await buildTableOpenCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), transform });
write('table-open.json', {
  source,
  note: 'Abrir a mesa no site atual (mesa-core.ts, o cabeçalho de toda página da mesa): cases são os cenários, com a aba (scenario.tab), o endereço (scenario.query), as respostas que o fetch de mentira deu (scenario.responses), o que os diálogos responderam (scenario.answers), os botões apertados (scenario.actions) e as chamadas do nomesDe (scenario.names); out traz os pedidos por rota (out.requests), o que a abertura escreveu (out.open, com a trilha lida do HTML do definirCrumbs real), o que cada botão fez (out.actions) e o que cada nomesDe devolveu (out.names). tabs são as abas do mesa-abas.ts. Os pedidos saem do postgrest-js real; o mesa-core.ts é lido inteiro, sem os import e export, e executado.',
  counts: { cases: tableOpen.cases.length },
  uid: tableOpen.uid,
  anon: tableOpen.anon,
  token: tableOpen.token,
  url: tableOpen.url,
  tabs: tableOpen.tabs,
  playerTab: tableOpen.playerTab,
  cases: tableOpen.cases,
}, 'cases');
console.log(`${tableOpen.cases.length} cenários de abrir a mesa`);
// Salvar e agir na ficha salva (a mesma página): os textos, a ficha, o XP do mestre e os botões do fluxo.
const characterSave = await buildCharacterSaveCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), storage: loadStorage(SRC), transform });
write('character-save.json', {
  source,
  note: 'Salvar e agir na ficha salva do site atual (personagem.astro): cases são os cenários, com o endereço (scenario.query), as respostas que o fetch de mentira deu (scenario.responses), os pedidos por rota (out.requests), os botões e a abertura (out.open) e o que cada ação fez (out.actions). Os pedidos saem do postgrest-js real; a página é o <script> do personagem.astro cortado e executado; o resumo da ficha é uma função de mentira (res: S.marca, banco: ...) que o teste do Rust repete.',
  counts: { cases: characterSave.cases.length },
  uid: characterSave.uid,
  anon: characterSave.anon,
  token: characterSave.token,
  url: characterSave.url,
  now: characterSave.now,
  cases: characterSave.cases,
}, 'cases');
console.log(`${characterSave.cases.length} cenários de salvar e agir na ficha`);
// O corpo da aba Grupo (src/pages/mesa/grupo.astro), a leitura e os cliques: o `<script>` dela rodando de verdade, com o motor.
const groupPage = await buildGroupPageCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), storage: loadStorage(SRC), transform, sheets: sheetInputs, scratch: os.tmpdir() });
write('group-page.json', {
  source,
  note: 'O corpo da aba Grupo da mesa no site atual (grupo.astro), a leitura e os cliques: cases são os cenários, com o contexto da abertura (scenario.ctx: mestre ou não e a linha da mesa), as respostas que o fetch de mentira deu por rota (scenario.responses), os cliques (scenario.steps) e as respostas das perguntas (scenario.answers), os pedidos que a página fez por rota (out.requests), o que ela escreveu (out.dom: o HTML de cada caixa, o que ficou escondido, o XP inicial e a caixa de gravar), os diálogos que abriu (out.dialogs) e o estado dos diálogos fixos e do endereço no fim (out.modal). As fichas são as do lote de sheets.json; o resumo é o resumoFicha de verdade.',
  counts: { cases: groupPage.cases.length },
  uid: groupPage.uid,
  anon: groupPage.anon,
  token: groupPage.token,
  url: groupPage.url,
  cases: groupPage.cases,
}, 'cases');
console.log(`${groupPage.cases.length} cenários do Grupo da mesa`);
// O corpo da aba Escudo (src/pages/mesa.astro, sem o "Em cena" e sem os relógios) e o painel do que os jogadores veem
// (src/lib/mesa-revelacao.ts): o `<script>` rodando de verdade, com o motor.
const shieldPage = await buildShieldPageCases({ srcDir: SRC, postgrest: loadPostgrest(SRC), storage: loadStorage(SRC), transform, sheets: sheetInputs, scratch: os.tmpdir() });
write('shield-page.json', {
  source,
  note: 'O corpo da aba Escudo da mesa no site atual (mesa.astro, sem o Em cena e sem os relógios) e o painel do que os jogadores veem (mesa-revelacao.ts): cases são os cenários, com a linha da mesa (scenario.mesa), as respostas que o fetch de mentira deu por rota (scenario.responses) e os passos no painel (scenario.steps); out traz os pedidos por rota (out.requests), o HTML de cada caixa (out.dom), o estado do painel e do resumo depois de cada passo (out.steps), a mesa no fim (out.mesa) e os avisos (out.dialogs). reference é o HTML da Referência relâmpago, tirado do frontmatter com o regras.json. As fichas são as do lote de sheets.json; o resumo é o resumoFicha de verdade.',
  counts: { cases: shieldPage.cases.length },
  uid: shieldPage.uid,
  mesa: shieldPage.mesa,
  anon: shieldPage.anon,
  token: shieldPage.token,
  url: shieldPage.url,
  reference: shieldPage.reference,
  cases: shieldPage.cases,
}, 'cases');
console.log(`${shieldPage.cases.length} cenários do Escudo da mesa`);
// A repetição da leitura do postgrest-js do site atual: pedidos, esperas e resultado de cada cenário.
const readRetry = await buildReadRetryCases({ srcDir: SRC, postgrest: loadPostgrest(SRC) });
write('read-retry.json', {
  source,
  note: 'cases: o postgrest-js do site atual (2.112.3, a repetição é o padrão dele e o site não a mexe) rodando de verdade, com o setTimeout trocado por um que só anota a espera; out traz os pedidos (método, endereço e cabeçalhos, com o x-retry-count), as esperas em ms e o resultado de cada cenário.',
  counts: { cases: readRetry.cases.length },
  anon: readRetry.anon,
  token: readRetry.token,
  cases: readRetry.cases,
}, 'cases');
console.log(`${readRetry.cases.length} cenários da repetição da leitura`);
