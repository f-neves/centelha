// O texto das páginas do `dist` do Rust contra o do site atual, no CI (tarefa 066): o passo próprio da Prova 2,
// parte 1, em cada build. A leitura e a comparação são as do `pagina-texto.mjs`; aqui ficam as duas listas, quem
// entra na conferência e a saída que serve a quem lê o log.
//
//   BASE=/centelha/ node tools/site/pagina-texto-dist.mjs <dist> [--content content]
//
// As duas listas (as únicas, num lugar só):
// - `REQUIRED`: as páginas que o Rust já tem. Uma delas faltando no `dist` reprova.
// - `PENDING`: as que o Rust ainda não tem. A ausente sai escrita ("pendente, ainda sem página") e não reprova. A
//   que já existe no `dist` entra na comparação sozinha, e o passo reprova enquanto o nome dela continuar em
//   `PENDING`, com o pedido de passar o nome para `REQUIRED`: o PR que cria a página só fica verde com o nome
//   movido, e dali em diante a página tem de existir (ninguém precisa lembrar: o CI não deixa esquecer).
// Juntas, as duas são exatamente a lista da referência (`PAGES` do `pagina-texto.mjs`): página nova na referência
// sem lista, ou nome nas listas sem referência, também reprova.
//
// Em falha: a página, o resumo do `comparePage` (contador, título, links, número de blocos) e até 20 blocos
// diferentes lado a lado (o número do bloco, a referência e o Rust).
import { existsSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { COUNTERS, PAGES, comparePage, plain, readPages, sameText } from './pagina-texto.mjs';
import { detectBase } from './cdp.mjs';

/** As páginas que o Rust já tem (o caminho sem a barra do fim; `` é a inicial). */
export const REQUIRED = ['', 'artes/regras', 'artes/catalogo', 'artes/efeitos', 'caminhos', 'tecnicas', 'equipamentos', 'glossario', 'rolador', 'bestiario/guia', '404.html'];
/** As que ainda faltam no Rust (tarefa 075). */
export const PENDING = ['arcano', 'arvore', 'marcadores', 'mestre', 'recompensa'];

const MAX_BLOCKS = 20;
const cut = (s, n = 90) => (s.length > n ? s.slice(0, n - 1) + '…' : s);
const nameOf = (rel) => rel || '(inicial)';
const fileOf = (dist, rel) => (rel.endsWith('.html') ? join(dist, rel) : join(dist, rel, 'index.html'));

/** Até `MAX_BLOCKS` blocos diferentes, lado a lado, na mesma régua do `comparePage` (sem o contador). */
export function sideBySide(name, want, got) {
  const counter = COUNTERS[name];
  const keep = (b) => !(counter && b.k === 'p' && counter.re.test(plain(b.t)));
  const a = want.blocos.filter(keep);
  const b = got.blocos.filter(keep);
  const lines = [];
  let shown = 0;
  for (let i = 0; i < Math.max(a.length, b.length) && shown < MAX_BLOCKS; i++) {
    const x = a[i], y = b[i];
    const same = x && y && x.k === y.k && sameText(x.t, y.t) && JSON.stringify((x.l ?? []).map((l) => l[1])) === JSON.stringify((y.l ?? []).map((l) => l[1]));
    if (same) continue;
    shown++;
    const show = (z) => (z ? `${z.k.padEnd(6)} ${JSON.stringify(cut(plain(z.t)))}${z.l?.length ? ' -> ' + z.l.map((l) => l[1]).join(', ') : ''}` : '(não há)');
    lines.push(`    bloco ${String(i).padStart(3)}  referência: ${show(x)}`);
    lines.push(`               Rust:       ${show(y)}`);
  }
  return lines;
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url))) {
  const args = process.argv.slice(2);
  const opt = (name) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : null; };
  const dist = resolve(args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--content') ?? 'dist');
  const base = process.env.BASE || detectBase(dist);
  const contentDir = resolve(opt('--content') || fileURLToPath(new URL('../../content/', import.meta.url)));
  const data = (name) => JSON.parse(readFileSync(join(contentDir, 'data', name), 'utf8'));
  const ref = JSON.parse(readFileSync(new URL('./pagina-texto.json', import.meta.url), 'utf8'));
  const problems = [];

  // as duas listas são exatamente a referência
  const listed = [...REQUIRED, ...PENDING];
  for (const p of PAGES) if (!listed.includes(p)) problems.push(`${nameOf(p)}: está na referência e em nenhuma das duas listas (REQUIRED ou PENDING)`);
  for (const p of listed) if (!PAGES.includes(p)) problems.push(`${nameOf(p)}: está nas listas e não na referência`);
  for (const p of REQUIRED) if (PENDING.includes(p)) problems.push(`${nameOf(p)}: está nas duas listas`);

  const pages = [];
  for (const rel of REQUIRED) {
    if (existsSync(fileOf(dist, rel))) pages.push(rel);
    else problems.push(`${nameOf(rel)}: a página não existe no dist (${fileOf(dist, rel)})`);
  }
  const arrived = [];
  for (const rel of PENDING) {
    if (existsSync(fileOf(dist, rel))) { pages.push(rel); arrived.push(rel); }
    else console.log(`--   ${nameOf(rel)}: pendente, ainda sem página`);
  }

  const started = Date.now();
  const got = await readPages(dist, base, pages);
  for (const rel of pages) {
    const name = nameOf(rel);
    const want = ref.paginas[name] ?? { erro: 'ausente' };
    const ds = comparePage(name, want, got[name], { data });
    if (!ds.length) { console.log(`ok   ${name} (${got[name].blocos.length} blocos)`); continue; }
    problems.push(`${name}: ${ds.length} diferença(s)`);
    console.log(`DIFF ${name}`);
    for (const d of ds) console.log(`  ${d}`);
    if (!want.erro && !got[name].erro) for (const l of sideBySide(name, want, got[name])) console.log(l);
  }
  for (const rel of arrived) problems.push(`${nameOf(rel)}: a página já existe no dist e entrou na comparação; passe o nome de PENDING para REQUIRED em tools/site/pagina-texto-dist.mjs`);

  console.log(`\n${pages.length} páginas lidas em ${((Date.now() - started) / 1000).toFixed(1)} s (${arrived.length} pendente(s) que já têm página)`);
  if (problems.length) {
    for (const p of problems) console.log(`FALHA ${p}`);
    process.exit(1);
  }
}
