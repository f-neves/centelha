// O texto das páginas do `dist` do Rust contra o do site atual, no CI (tarefa 066): o passo próprio da Prova 2,
// parte 1, em cada build. A leitura e a comparação são as do `pagina-texto.mjs`; aqui ficam as duas listas, quem
// entra na conferência e a saída que serve a quem lê o log.
//
//   node tools/site/pagina-texto-dist.mjs <dist> [--content content]
//   node tools/site/pagina-texto-dist.mjs --autoteste
//
// O caminho base sai do próprio `dist` (`detectBase`, como na prova de hidratação); `BASE=...` na frente troca.
//
// As duas listas (as únicas, num lugar só):
// - `REQUIRED`: as páginas que o Rust já tem. Uma delas faltando no `dist` reprova.
// - `PENDING`: as que o Rust ainda não tem. A ausente sai escrita ("pendente, ainda sem página") e não reprova. A
//   que já existe no `dist` entra na comparação sozinha, e o passo reprova enquanto o nome dela continuar em
//   `PENDING`, com o pedido de passar o nome para `REQUIRED`: o PR que cria a página só fica verde com o nome
//   movido, e dali em diante a página tem de existir (ninguém precisa lembrar: o CI não deixa esquecer).
// Juntas, as duas são exatamente a lista da referência (`PAGES` do `pagina-texto.mjs`): página nova na referência
// sem lista, nome nas listas sem referência, nome nas duas listas ou repetido na mesma lista, também reprova.
//
// Os capítulos da `PAGES` (`regras/<nome>`) são exatamente os `*.md` de `content/chapters/` (tarefa 078): capítulo novo
// que ninguém pôs na lista, ou nome na lista sem arquivo, reprova no passo e no autoteste.
//
// Em falha: a página, o resumo do `comparePage` (contador, título, links, número de blocos) e até 20 blocos
// diferentes lado a lado (o número do bloco, a referência e o Rust). Quando o número de blocos difere e, depois da
// primeira diferença, o resto só deslocou, saem só os blocos a mais ou a menos e uma linha dizendo isso.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { COUNTERS, PAGES, applyPurpose, comparePage, plain, readPages, sameText } from './pagina-texto.mjs';
import { detectBase } from './cdp.mjs';

/** As páginas que o Rust já tem (o caminho sem a barra do fim; `` é a inicial), e os capítulos, que vêm da `PAGES` (tarefa 077). */
export const REQUIRED = ['', 'artes/regras', 'artes/catalogo', 'artes/efeitos', 'caminhos', 'tecnicas', 'equipamentos', 'glossario', 'rolador', 'bestiario/guia', '404.html', 'arvore', 'arcano', 'mestre', 'marcadores', 'recompensa', 'mesas', 'personagem', ...PAGES.filter((p) => p.startsWith('regras/'))];
/** As que ainda faltam no Rust (tarefa 075). Vazia desde a tarefa 067: as cinco páginas públicas da fase 2 existem. */
export const PENDING = [];

const MAX_BLOCKS = 20;
const cut = (s, n = 90) => (s.length > n ? s.slice(0, n - 1) + '…' : s);
const nameOf = (rel) => rel || '(inicial)';
const fileOf = (dist, rel) => (rel.endsWith('.html') ? join(dist, rel) : join(dist, rel, 'index.html'));

/** Até `MAX_BLOCKS` blocos diferentes, lado a lado, na mesma régua do `comparePage` (sem o contador e sem as exceções nomeadas). */
export function sideBySide(name, want, got) {
  ({ want, got } = applyPurpose(name, want, got));
  const counter = COUNTERS[name];
  const keep = (b) => !(counter && b.k === 'p' && counter.re.test(plain(b.t)));
  const a = want.blocos.filter(keep);
  const b = got.blocos.filter(keep);
  const same = (x, y) => x && y && x.k === y.k && sameText(x.t, y.t) && JSON.stringify((x.l ?? []).map((l) => l[1])) === JSON.stringify((y.l ?? []).map((l) => l[1]));
  const show = (z) => (z ? `${z.k.padEnd(6)} ${JSON.stringify(cut(plain(z.t)))}${z.l?.length ? ' -> ' + z.l.map((l) => l[1]).join(', ') : ''}` : '(não há)');
  const lines = [];
  // blocos a mais ou a menos com o resto só deslocado: só os que entraram ou saíram
  const d = b.length - a.length;
  const first = [...Array(Math.min(a.length, b.length)).keys()].find((i) => !same(a[i], b[i])) ?? Math.min(a.length, b.length);
  const [long, short] = d < 0 ? [a, b] : [b, a];
  if (d !== 0 && Math.abs(d) <= MAX_BLOCKS && short.slice(first).every((z, j) => same(d < 0 ? long[first + j + -d] : z, d < 0 ? z : long[first + j + d]))) {
    for (let i = first; i < first + Math.abs(d); i++) {
      lines.push(`    bloco ${String(i).padStart(3)}  referência: ${show(d < 0 ? a[i] : null)}`);
      lines.push(`               Rust:       ${show(d < 0 ? null : b[i])}`);
    }
    lines.push(`    o resto (${short.length - first} blocos) é igual, só deslocado de ${Math.abs(d)}`);
    return lines;
  }
  let shown = 0;
  for (let i = 0; i < Math.max(a.length, b.length) && shown < MAX_BLOCKS; i++) {
    const x = a[i], y = b[i];
    if (same(x, y)) continue;
    shown++;
    lines.push(`    bloco ${String(i).padStart(3)}  referência: ${show(x)}`);
    lines.push(`               Rust:       ${show(y)}`);
  }
  return lines;
}

/** O que está errado nas duas listas contra a referência (vazio: as listas estão certas). */
export function checkLists(required, pending, pages) {
  const problems = [];
  const listed = [...required, ...pending];
  for (const p of pages) if (!listed.includes(p)) problems.push(`${nameOf(p)}: está na referência e em nenhuma das duas listas (REQUIRED ou PENDING)`);
  for (const p of listed) if (!pages.includes(p)) problems.push(`${nameOf(p)}: está nas listas e não na referência`);
  for (const p of required) if (pending.includes(p)) problems.push(`${nameOf(p)}: está nas duas listas`);
  for (const [list, names] of [['REQUIRED', required], ['PENDING', pending]]) {
    if (new Set(names).size !== names.length) problems.push(`${list}: nome repetido (${[...new Set(names.filter((p, i) => names.indexOf(p) !== i))].map(nameOf).join(', ')})`);
  }
  return problems;
}

/** Os capítulos de `content/chapters/`, como endereço da `PAGES` (`regras/<nome>`), em ordem. */
export function chapterPages(contentDir) {
  return readdirSync(join(contentDir, 'chapters')).filter((f) => f.endsWith('.md')).map((f) => `regras/${f.slice(0, -3)}`).sort();
}

/** O que está errado entre os capítulos da lista (`pages`) e os de `content/chapters/` (`chapters`); vazio: batem. */
export function checkChapters(pages, chapters) {
  const listed = pages.filter((p) => p.startsWith('regras/'));
  const problems = [];
  for (const c of chapters) if (!listed.includes(c)) problems.push(`${c}: o capítulo existe em content/chapters/ e não está na PAGES de tools/site/pagina-texto.mjs`);
  for (const p of listed) if (!chapters.includes(p)) problems.push(`${p}: está na PAGES e não há ${p.slice(7)}.md em content/chapters/`);
  if (new Set(listed).size !== listed.length) problems.push(`PAGES: capítulo repetido (${[...new Set(listed.filter((p, i) => listed.indexOf(p) !== i))].join(', ')})`);
  return problems;
}

function selfTest() {
  const fails = [];
  const pages = ['', 'a', 'b', 'c'];
  const expect = (what, problems, want) => { if (problems.length !== want) fails.push(`${what}: ${problems.length} problema(s), esperava ${want} (${problems.join('; ')})`); };
  expect('as listas de verdade', checkLists(REQUIRED, PENDING, PAGES), 0);
  expect('certas', checkLists(['', 'a'], ['b', 'c'], pages), 0);
  expect('repetido em REQUIRED', checkLists(['', 'a', 'a'], ['b', 'c'], pages), 1);
  expect('repetido em PENDING', checkLists(['', 'a'], ['b', 'c', 'b'], pages), 1);
  expect('nas duas listas', checkLists(['', 'a', 'b'], ['b', 'c'], pages), 1);
  expect('faltando nas listas', checkLists(['', 'a'], ['b'], pages), 1);
  expect('sem referência', checkLists(['', 'a', 'x'], ['b', 'c'], pages), 1);
  // os capítulos da lista contra content/chapters/ (tarefa 078): os de verdade batem, e cada desvio reprova
  const contentDir = fileURLToPath(new URL('../../content/', import.meta.url));
  const real = chapterPages(contentDir);
  if (real.length === 0) fails.push('content/chapters/ sem nenhum capítulo');
  expect('os capítulos de verdade', checkChapters(PAGES, real), 0);
  expect('capítulo novo esquecido', checkChapters(PAGES, [...real, 'regras/capitulo-novo']), 1);
  expect('capítulo na lista sem arquivo', checkChapters(PAGES, real.slice(1)), 1);
  expect('capítulo repetido na lista', checkChapters([...PAGES, real[0]], real), 1);
  expect('página que não é capítulo fica de fora', checkChapters(['', 'mestre', ...real], real), 0);
  // lado a lado: um bloco a menos no meio, o resto só deslocado
  const bl = (...ts) => ({ blocos: ts.map((t) => ({ k: 'p', t })) });
  const s = sideBySide('x', bl('um', 'dois', 'três', 'quatro'), bl('um', 'três', 'quatro'));
  if (s.length !== 3 || !s[2].includes('só deslocado de 1') || !s[0].includes('"dois"')) fails.push(`lado a lado com um a menos: ${JSON.stringify(s)}`);
  const s2 = sideBySide('x', bl('um', 'três'), bl('um', 'dois', 'três'));
  if (s2.length !== 3 || !s2[1].includes('"dois"')) fails.push(`lado a lado com um a mais: ${JSON.stringify(s2)}`);
  const s3 = sideBySide('x', bl('um', 'dois', 'três'), bl('um', 'DOIS'));
  if (s3.length !== 4) fails.push(`lado a lado sem deslocamento: ${JSON.stringify(s3)}`);
  // as exceções nomeadas: tiram o bloco certo, e a que não acha bloco reprova
  const rc = (blocos) => ({ blocos });
  const p1 = applyPurpose('recompensa', rc([{ k: 'label', c: '', t: 'Dificuldade' }, { k: 'h2', c: '', t: 'x' }]), rc([{ k: 'caption', c: '', t: 'c' }, { k: 'p', c: 'rc-bolsa', t: 'Bolsa' }, { k: 'h2', c: '', t: 'x' }]));
  if (p1.diffs.length || p1.want.blocos.length !== 1 || p1.got.blocos.length !== 1) fails.push(`exceções da recompensa: ${JSON.stringify(p1)}`);
  const p2 = applyPurpose('recompensa', rc([{ k: 'h2', c: '', t: 'x' }]), rc([{ k: 'h2', c: '', t: 'x' }]));
  if (p2.diffs.length !== 3) fails.push(`exceção sem bloco não reprovou: ${JSON.stringify(p2.diffs)}`);
  if (applyPurpose('mestre', rc([]), rc([])).diffs.length) fails.push('página sem exceção acusou diferença');
  for (const f of fails) console.log(`FALHA ${f}`);
  if (fails.length) process.exit(1);
  console.log('ok: pagina-texto-dist, autoteste');
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url)) && process.argv.includes('--autoteste')) selfTest();
else if (process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url))) {
  const args = process.argv.slice(2);
  const opt = (name) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : null; };
  const dist = resolve(args.find((a, i) => !a.startsWith('--') && args[i - 1] !== '--content') ?? 'dist');
  const base = process.env.BASE || detectBase(dist);
  const contentDir = resolve(opt('--content') || fileURLToPath(new URL('../../content/', import.meta.url)));
  const data = (name) => JSON.parse(readFileSync(join(contentDir, 'data', name), 'utf8'));
  const ref = JSON.parse(readFileSync(new URL('./pagina-texto.json', import.meta.url), 'utf8'));
  const problems = [];

  // as duas listas são exatamente a referência, sem nome repetido
  problems.push(...checkLists(REQUIRED, PENDING, PAGES));
  // os capítulos da lista são exatamente os de content/chapters/
  problems.push(...checkChapters(PAGES, chapterPages(contentDir)));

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
