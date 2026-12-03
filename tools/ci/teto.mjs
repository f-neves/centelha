// Teto de tamanho dos WebAssembly do site, com gzip.
//
//   node tools/ci/teto.mjs <dist> [--tetos tools/ci/tetos.json]
//   node tools/ci/teto.mjs --autoteste
//
// Mede cada pacote listado em `tools/ci/tetos.json` com `gzip -9 -n` (o
// programa gzip, o método do ADR 0003 e da tabela do `tamanho.mjs`) e falha
// quando algum passa do teto, dizendo o pacote, o tamanho, o teto e quanto
// passou. Sem o programa gzip a medida não vale (o zlib do Node dá uns 1% a
// mais): sai com código 2. Também falha quando um pacote listado não está no
// `dist/`, ou quando o arquivo de tetos não lista nenhum.
//
// Subir um teto é mudar uma linha do `tetos.json`, com o motivo, no mesmo PR
// que faz o pacote crescer: a revisão vê o número e o porquê.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { randomBytes } from 'node:crypto';

const PADRAO = join(dirname(fileURLToPath(import.meta.url)), 'tetos.json');
const temGzip = () => spawnSync('gzip', ['--version'], { stdio: 'ignore' }).status === 0;
function gz(buf) {
  const r = spawnSync('gzip', ['-9', '-n', '-c'], { input: buf, maxBuffer: 1 << 30 });
  if (r.status !== 0) throw new Error(`gzip saiu com ${r.status}: ${r.stderr}`);
  return r.stdout.length;
}
const n = (v) => v.toLocaleString('pt-BR');

/** Confere um dist contra os tetos; devolve { linhas, falhou }. */
export function conferir(dist, arqTetos) {
  const linhas = [];
  let falhou = false;
  let tetos;
  try {
    tetos = JSON.parse(readFileSync(arqTetos, 'utf8'));
  } catch (e) {
    return { linhas: [`FALHA ${arqTetos}: não abre (${e.message})`], falhou: true };
  }
  const pacotes = Array.isArray(tetos.pacotes) ? tetos.pacotes : [];
  if (!pacotes.length) return { linhas: [`FALHA ${arqTetos}: nenhum pacote listado`], falhou: true };
  for (const p of pacotes) {
    const arq = join(dist, ...String(p.arquivo).split('/'));
    if (!Number.isFinite(p.teto) || p.teto <= 0) {
      linhas.push(`FALHA ${p.arquivo}: teto inválido no ${arqTetos} (${p.teto})`);
      falhou = true;
      continue;
    }
    if (!existsSync(arq)) {
      linhas.push(`FALHA ${p.arquivo}: não está no dist (o pacote mudou de nome? acerte o ${arqTetos})`);
      falhou = true;
      continue;
    }
    const tam = gz(readFileSync(arq));
    const folga = p.teto - tam;
    if (tam > p.teto) {
      falhou = true;
      linhas.push(`FALHA ${p.arquivo}: ${n(tam)} B com gzip -9, teto ${n(p.teto)} B: passou ${n(tam - p.teto)} B (${((tam / p.teto - 1) * 100).toFixed(1).replace('.', ',')}%). Se o aumento é de propósito, suba o teto no ${arqTetos} com o motivo.`);
    } else {
      linhas.push(`ok   ${p.arquivo}: ${n(tam)} B com gzip -9, teto ${n(p.teto)} B (sobram ${n(folga)} B)`);
    }
  }
  return { linhas, falhou };
}

function autoteste() {
  const raiz = mkdtempSync(join(tmpdir(), 'teto-'));
  // Bytes ao acaso não comprimem: o tamanho com gzip fica perto do bruto.
  mkdirSync(join(raiz, 'dist', 'pkg'), { recursive: true });
  writeFileSync(join(raiz, 'dist', 'pkg', 'a_bg.wasm'), randomBytes(20000));
  const tam = gz(readFileSync(join(raiz, 'dist', 'pkg', 'a_bg.wasm')));
  const casos = [
    { nome: 'abaixo do teto', tetos: { pacotes: [{ arquivo: 'pkg/a_bg.wasm', teto: tam + 100 }] }, espera: null },
    { nome: 'no teto exato', tetos: { pacotes: [{ arquivo: 'pkg/a_bg.wasm', teto: tam }] }, espera: null },
    { nome: 'acima do teto (teto baixado)', tetos: { pacotes: [{ arquivo: 'pkg/a_bg.wasm', teto: tam - 500 }] }, espera: /pkg\/a_bg\.wasm: .* teto .*: passou 500 B/ },
    { nome: 'pacote listado que não está no dist', tetos: { pacotes: [{ arquivo: 'pkg/b_bg.wasm', teto: 1000 }] }, espera: /pkg\/b_bg\.wasm: não está no dist/ },
    { nome: 'nenhum pacote listado', tetos: { pacotes: [] }, espera: /nenhum pacote listado/ },
    { nome: 'teto inválido', tetos: { pacotes: [{ arquivo: 'pkg/a_bg.wasm', teto: 'muito' }] }, espera: /teto inválido/ },
  ];
  let erradas = 0;
  casos.forEach((c, i) => {
    const arq = join(raiz, `tetos-${i}.json`);
    writeFileSync(arq, JSON.stringify(c.tetos));
    const r = conferir(join(raiz, 'dist'), arq);
    const certo = c.espera ? r.falhou && r.linhas.some((l) => c.espera.test(l)) : !r.falhou;
    if (!certo) erradas++;
    console.log(`${certo ? 'ok   ' : 'ERRO '} ${c.nome}: ${c.espera ? 'falhou' : 'passou'} como devia${certo ? '' : ' NÃO'}`);
    for (const l of r.linhas.filter((x) => x.startsWith('FALHA'))) console.log(`        ${l}`);
  });
  rmSync(raiz, { recursive: true, force: true });
  console.log(erradas ? `autoteste: ${erradas} de ${casos.length} casos errados` : `autoteste: os ${casos.length} casos certos`);
  return erradas === 0;
}

if (!temGzip()) {
  console.error('teto.mjs: o programa gzip não está no caminho. O teto vale na medida do gzip -9 -n; o zlib do Node dá uns 1% a mais.');
  process.exit(2);
}
const args = process.argv.slice(2);
if (args[0] === '--autoteste') {
  process.exit(autoteste() ? 0 : 1);
}
const i = args.indexOf('--tetos');
const arqTetos = resolve(i >= 0 ? args[i + 1] : PADRAO);
const dist = resolve(args.find((a, k) => !a.startsWith('--') && !args[k - 1]?.startsWith('--')) ?? 'dist');
const r = conferir(dist, arqTetos);
console.log(`teto do WebAssembly (${arqTetos.replace(/\\/g, '/').split('/').slice(-3).join('/')}):`);
for (const l of r.linhas) console.log(l);
process.exit(r.falhou ? 1 : 0);
