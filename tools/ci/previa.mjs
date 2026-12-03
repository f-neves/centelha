// Conferência da prévia publicada: pede ao endereço publicado cada arquivo do
// artefato que foi publicado e confere a situação 200 e o mesmo SHA-256, o
// tipo do WebAssembly, e que um endereço inexistente dá 404 com a página de
// "não encontrada" do site.
//
//   node tools/ci/previa.mjs <pasta do artefato> <endereço base> [--espera <segundos>]
//
// O Pages pode levar alguns segundos para servir o que acabou de ser
// publicado: cada arquivo que ainda não confere é pedido de novo, com espera
// crescente, até `--espera` segundos no total (padrão 300). Passado o limite,
// sai com código 1 e a lista do que não conferiu. Arquivos que começam com
// ponto (`.nojekyll`) o Pages não serve, e ficam de fora.
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, resolve, sep } from 'node:path';

const args = process.argv.slice(2);
const opcao = (n, padrao) => (args.includes(n) ? args[args.indexOf(n) + 1] : padrao);
const posicionais = args.filter((a, i) => !a.startsWith('--') && !args[i - 1]?.startsWith('--'));
const dist = resolve(posicionais[0] ?? 'dist');
let base = posicionais[1];
if (!base) {
  console.error('uso: previa.mjs <pasta do artefato> <endereço base> [--espera <segundos>]');
  process.exit(2);
}
if (!base.endsWith('/')) base += '/';
const esperaS = Number(opcao('--espera', '300'));
if (!Number.isFinite(esperaS) || esperaS <= 0) {
  console.error(`--espera inválido: ${opcao('--espera') ?? '(sem valor)'} (use segundos, um número maior que 0)`);
  console.error('uso: previa.mjs <pasta do artefato> <endereço base> [--espera <segundos>]');
  process.exit(2);
}
const limite = Date.now() + esperaS * 1000;
// Cada pedido tem o próprio limite: um servidor que não responde não segura o
// passo além da espera total.
const POR_PEDIDO_MS = 20000;
const sha = (b) => createHash('sha256').update(b).digest('hex');
const dormir = (ms) => new Promise((ok) => setTimeout(ok, ms));

const arquivos = [];
const andar = (d) => {
  for (const n of readdirSync(d).sort()) {
    if (n.startsWith('.')) continue;
    const p = join(d, n);
    if (statSync(p).isDirectory()) andar(p);
    else arquivos.push(p);
  }
};
andar(dist);
if (!arquivos.length) {
  console.log(`FALHA: nenhum arquivo em ${dist}`);
  process.exit(1);
}

const alvos = arquivos.map((p) => {
  const rel = relative(dist, p).split(sep).join('/');
  const url = base + (rel === 'index.html' ? '' : rel.endsWith('/index.html') ? rel.slice(0, -'index.html'.length) : rel);
  return { rel, url, hash: sha(readFileSync(p)), situacao: 'não pedido' };
});

/** Pede um alvo; devolve true se confere. */
async function conferir(a) {
  try {
    const r = await fetch(a.url, { redirect: 'manual', headers: { 'cache-control': 'no-cache' }, signal: AbortSignal.timeout(POR_PEDIDO_MS) });
    const corpo = Buffer.from(await r.arrayBuffer());
    if (r.status !== 200) {
      a.situacao = `situação ${r.status}`;
      return false;
    }
    if (sha(corpo) !== a.hash) {
      a.situacao = 'conteúdo diferente do artefato';
      return false;
    }
    a.tipo = r.headers.get('content-type');
    a.situacao = 'ok';
    return true;
  } catch (e) {
    a.situacao = `erro de rede (${e.message})`;
    return false;
  }
}

let pendentes = alvos;
let rodada = 0;
let espera = 5000;
while (pendentes.length) {
  rodada++;
  const fila = [...pendentes];
  const falhos = [];
  await Promise.all(Array.from({ length: 8 }, async () => {
    while (fila.length) {
      const a = fila.shift();
      // Passada a espera total, o que falta nem é pedido: conta como pendente.
      if (Date.now() >= limite) {
        a.situacao = `não pedido: a espera de ${esperaS} s acabou`;
        falhos.push(a);
        continue;
      }
      if (!(await conferir(a))) falhos.push(a);
    }
  }));
  pendentes = falhos;
  if (!pendentes.length || Date.now() + espera > limite) break;
  console.log(`rodada ${rodada}: ${pendentes.length} arquivos ainda não conferem; de novo em ${espera / 1000} s`);
  await dormir(espera);
  espera = Math.min(espera * 2, 60000);
}

const problemas = pendentes.map((a) => `${a.url}: ${a.situacao}`);
const wasm = alvos.filter((a) => a.rel.endsWith('.wasm') && a.tipo && !a.tipo.startsWith('application/wasm'));
for (const a of wasm) problemas.push(`${a.url}: tipo ${a.tipo}, esperado application/wasm`);
const r404 = await fetch(`${base}nao-existe-${Date.now()}/`, { signal: AbortSignal.timeout(POR_PEDIDO_MS) }).catch((e) => ({ status: `erro (${e.message})`, text: async () => '' }));
const t404 = await r404.text();
if (r404.status !== 404) problemas.push(`endereço inexistente deu ${r404.status}, esperado 404`);
else if (!t404.includes('class="brand"')) problemas.push('endereço inexistente deu 404, mas sem a página "não encontrada" do site');

console.log(`prévia em ${base}: ${alvos.length - pendentes.length} de ${alvos.length} arquivos do artefato com 200 e o mesmo SHA-256 (${rodada} rodada${rodada > 1 ? 's' : ''})`);
const tipos = {};
for (const a of alvos) if (a.tipo) tipos[a.rel.slice(a.rel.lastIndexOf('.'))] ??= a.tipo;
for (const e of ['.html', '.wasm', '.js', '.css']) if (tipos[e]) console.log(`  tipo ${e}: ${tipos[e]}`);
console.log(`  endereço inexistente: ${r404.status}`);
const MAX = 30;
for (const p of problemas.slice(0, MAX)) console.log(`FALHA ${p}`);
if (problemas.length > MAX) console.log(`... e mais ${problemas.length - MAX}`);
process.exit(problemas.length ? 1 : 0);
