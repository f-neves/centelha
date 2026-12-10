// creature-card.mjs · o card da criatura da mesa (F7b) contra o cardCriaturaHTML do site atual.
//
// Roda o `mesa-bestiario.ts` da fonte (RPG_SYSTEM_DIR) pelo esbuild dela, com um localStorage de mentira, sobre as
// criaturas que o site em Rust publica (o bestiário magro e os arquivos dados/criatura/<id>.json do dist), em cada
// forma e, com o equipamento, nas duas escolhas; mais casos de borda feitos à mão. Grava todos os casos em
// <saída>; com --amostra grava só a amostra que o teste do centelha-telas lê (tests/card_casos.json).
//
// Como o gen-references.mjs, confere de onde veio: a fonte tem de estar no commit do content/ (content/ORIGEM.txt)
// e sem mudança local em src/; senão não grava nada, a menos que venha --force. O arquivo leva o `source`
// (commit da fonte, commit do content/, se foi forçado e o gerador).
//
//   RPG_SYSTEM_DIR=/caminho/da/fonte node tools/parity/creature-card.mjs dist <saída.json> [--amostra] [--force]
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath, pathToFileURL } from 'node:url';

const SRC = process.env.RPG_SYSTEM_DIR;
if (!SRC) { console.error('RPG_SYSTEM_DIR precisa apontar para a fonte.'); process.exit(2); }
const [dist, out] = process.argv.slice(2).filter((a) => !a.startsWith('--'));
const FORCE = process.argv.includes('--force');
const CONTENT = path.join(path.dirname(fileURLToPath(import.meta.url)), '..', '..', 'content');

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
  for (const x of problems) console.error('aviso: ' + x);
  if (!FORCE) {
    console.error('nada gravado (use --force para gravar assim mesmo).');
    process.exit(1);
  }
}
const source = { commit, commitDate, contentCommit, forced: problems.length > 0, generator: 'tools/parity/creature-card.mjs' };
const require = createRequire(path.join(SRC, 'package.json'));
const { build } = require('esbuild');
const bundle = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'card-')), 'card.mjs');
await build({
  stdin: { contents: "export { cardCriaturaHTML, modeloNaForma } from './mesa-bestiario';", resolveDir: path.join(SRC, 'src', 'lib'), loader: 'ts' },
  bundle: true, format: 'esm', platform: 'node', outfile: bundle, logLevel: 'error',
  define: { 'import.meta.env': '{"BASE_URL":"/centelha/","PUBLIC_SUPABASE_URL":"","PUBLIC_SUPABASE_ANON_KEY":""}' },
});
const store = {};
globalThis.localStorage = { getItem: (k) => store[k] ?? null, setItem: (k, v) => { store[k] = String(v); }, removeItem: (k) => { delete store[k]; } };
const { cardCriaturaHTML, modeloNaForma } = await import(pathToFileURL(bundle).href);

const slim = JSON.parse(fs.readFileSync(path.join(dist, 'dados', 'mesa-bestiario.json'), 'utf8'));
const dir = path.join(dist, 'dados', 'criatura');
const full = fs.readdirSync(dir).map((f) => JSON.parse(fs.readFileSync(path.join(dir, f), 'utf8')));
const cases = [];
const run = (label, m, worn, images) => {
  store['centelha:mesa:vestida'] = JSON.stringify(worn);
  store['centelha:bestiario:imagem'] = JSON.stringify(images);
  cases.push({ label, m, worn: store['centelha:mesa:vestida'], images: store['centelha:bestiario:imagem'], html: cardCriaturaHTML(m) });
};
for (const [kind, list] of [['magro', slim], ['inteira', full]]) {
  for (const base of list) {
    const forms = [null, ...(base.formas || []).map((f) => f.id)];
    for (const f of forms) {
      const m = modeloNaForma(base, f);
      run(`${kind} ${base.id} ${f ?? '-'}`, m, {}, {});
      if (m.combate?.vestida) {
        run(`${kind} ${base.id} ${f ?? '-'} com`, m, { [m.id]: 'com' }, {});
        run(`${kind} ${base.id} ${f ?? '-'} sem`, m, { [m.id]: 'sem' }, {});
      }
    }
  }
}
// casos de borda feitos à mão: duas imagens, a segunda escolhida, Centelha, enxame, incorpóreo, pool com penalidade
const g = structuredClone(full.find((m) => m.combate?.vestida) || full[0]);
g.imagens = ['bestiario/a.webp', 'bestiario/b.webp'];
g.centelha = 2;
run('borda duas imagens', g, {}, { [g.id]: 2 });
const e = structuredClone(full[0]); e.enxame = true; run('borda enxame', e, {}, {});
const inc = structuredClone(full.find((m) => m.corpo?.linhaPV) || full[0]);
inc.corpo = { ...inc.corpo, semMassa: true, volume: 0.2, linhaPV: 'abaixo', linhaPVMotivo: '' };
delete inc.corpo.massa;
run('borda incorporeo', inc, {}, {});
const p = structuredClone(full.find((m) => m.combate?.vestida));
p.combate.vestida.penalidade = 3;
p.combate.ataques = [{ nome: 'A', pool: '3d6+2 +5', dano: '1d6 corte', speed: 2 }, { nome: 'B', pool: '4d6 +1', dano: 'x', speed: 1, notas: 'n<' },
  { nome: 'C', pool: '3d6+25', dano: '', speed: 1 }, { nome: 'D', pool: '2d6', dano: 'perfurante', speed: 1 }, { nome: 'E', pool: 'livre', dano: 'impacto', speed: 0 },
  { nome: 'F', pool: '5d6 − 2', dano: '', speed: 1 }, { nome: 'G', pool: ' 3d6 ', dano: '', speed: 1 }];
run('borda penalidade', p, { [p.id]: 'com' }, {});
const mass = structuredClone(full.find((m) => m.corpo?.linhaPV) || full[0]);
// 1 kg e 1000 kg são as viradas de g para kg e de kg para t; 1620 e 1980 são as duas pontas de uma zona
for (const kg of [0.1, 0.9, 1, 4, 1000, 1620, 1700.5, 1980, 14000, 104500.125, 110000]) {
  mass.corpo = { ...mass.corpo, massa: kg, linhaPV: 'acima', linhaPVMotivo: 'tem <casco>' };
  run(`borda massa ${kg}`, structuredClone(mass), {}, {});
}
const ap = structuredClone(full.find((m) => m.virtudes) || full[0]);
for (const a of [null, 0, 1, 3, 4.5, 7, 10, 12, '8']) { ap.aparencia = a; run(`borda aparencia ${a}`, structuredClone(ap), {}, {}); }
const size = (x) => JSON.stringify(x).length;
const pick = (f) => cases.filter(f).sort((a, b) => size(a) - size(b))[0];
const sample = [
  pick((x) => x.label.startsWith('magro') && x.label.endsWith(' sem')),
  pick((x) => x.label.startsWith('inteira') && x.label.endsWith(' com')),
  pick((x) => x.label.startsWith('inteira') && !x.label.endsWith(' -') && x.label.split(' ').length === 3),
  pick((x) => x.label.startsWith('inteira') && x.html.includes('zona de transição')),
  pick((x) => x.label.startsWith('inteira') && x.html.includes('Técnicas:')),
  pick((x) => x.label.startsWith('inteira') && x.html.includes('Artes:') && x.html.includes('base:')),
  ...cases.filter((x) => ['borda duas imagens', 'borda penalidade', 'borda incorporeo', 'borda massa 104500.125', 'borda massa 1', 'borda massa 1000', 'borda massa 1620', 'borda massa 1980', 'borda aparencia null'].includes(x.label)),
].filter(Boolean);
const chosen = process.argv.includes('--amostra') ? sample : cases;
fs.writeFileSync(out, JSON.stringify({
  note: 'O card da criatura da mesa (cardCriaturaHTML do mesa-bestiario.ts): m é a criatura já na forma, worn e images são o que o localStorage guardava (centelha:mesa:vestida e centelha:bestiario:imagem), html é o que o site atual escreve. Gerado por tools/parity/creature-card.mjs.',
  source,
  cases: chosen,
}, null, 1) + '\n');
console.log(`${chosen.length} de ${cases.length} casos`);
