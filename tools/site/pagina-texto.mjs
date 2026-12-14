// Gera `tools/site/pagina-texto.json`: o texto de cada página do site atual, bloco a bloco, lido do HTML gravado, e
// confere o `dist` do Rust contra ele.
//
// O que a referência guarda, por página: o título e os blocos do `<main>` na ordem do documento. Um bloco é uma
// sequência de texto corrido (um parágrafo, um item de lista, o texto solto de uma caixa, um cabeçalho) ou uma
// linha de tabela (as células separadas por ` | `) ou uma lista de opções de um `<select>`, com as classes do elemento
// e os links que o texto leva (o texto do link e o endereço sem o caminho base e sem a barra do fim). O que não é
// texto de leitura fica de fora: o menu, a trilha de navegação, o "Nesta página", os `<script>`, os `<style>`, os
// `<template>`, o SVG, o que tem `hidden`. O texto passa pela troca do nome de papel das notas de revisão (a mesma do
// `bestiary-top.mjs`, ADR 0005), e os espaços (e o espaço sem quebra) viram um espaço só.
//
// A leitura é do HTML gravado (um `fetch` da página dentro de um `DOMParser`), e não do DOM vivo: as ilhas, o
// auto-link das referências e os scripts da página mexem no DOM depois de carregar, e isso é assunto das provas de
// navegador (a P2), não do texto escrito.
// Ao gerar a referência, a página de Armas & Armaduras também fornece a altura do contêiner da primeira tabela,
// medida no navegador a 1280 px para a P2.
//
//   gerar a referência, do `dist` do site atual:
//     BASE=/centelha-rpg/ node tools/site/pagina-texto.mjs <dist do site atual> [--pages a,b,c] [--out arquivo]
//   conferir o `dist` do Rust contra a referência (a lista de diferenças, uma por linha; sai com 1 se houver):
//     BASE=/centelha/ node tools/site/pagina-texto.mjs <dist do Rust> --compare [tools/site/pagina-texto.json] [--pages a,b,c] [--classes] [--espacos] [--content content]
//
// Por padrão a conferência não conta o espaço entre os blocos de texto (`--espacos` conta) nem as classes (`--classes` conta).
//
// (No Git Bash, o `BASE` com barras vira caminho do Windows: rode no PowerShell, como o `bestiary-top.mjs`.)

import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { detectBase, launch, serve } from './cdp.mjs';
import { neutralize } from './bestiary-top.mjs';
import { fonteDoDist } from './fonte.mjs';

/**
 * As páginas do site atual que a referência cobre (o caminho sem a barra do fim; `` é a inicial): as de texto em código
 * e os capítulos, cujo Markdown vem de content/ e cujo HTML o Rust monta.
 */
export const PAGES = [
  // as cinco que o Rust ainda não tem (tarefa 075)
  'arcano', 'arvore', 'marcadores', 'mestre', 'recompensa',
  // as que o Rust já tem e cujo texto mora em código (ou em dado que o código monta)
  '', 'artes/regras', 'artes/catalogo', 'artes/efeitos', 'caminhos', 'tecnicas', 'equipamentos', 'glossario',
  'rolador', 'bestiario/guia', '404.html',
  // a primeira da fase 3 (tarefa 068): só o HTML fixo, sem sessão
  'mesas',
  // a ficha salva (tarefa 071): só o HTML fixo, sem sessão (o resto está escondido)
  'personagem',
  // os capítulos (tarefa 077): um por arquivo de content/chapters, no endereço que o site atual publica (regras/<nome>)
  'regras/acoes-corpo-e-movimento', 'regras/acoes-e-sistema', 'regras/acoes-oficio-e-mundo', 'regras/acoes-resistir',
  'regras/acoes-sentidos-e-engano', 'regras/antecedentes', 'regras/aparencia-virtudes-vontade', 'regras/armas-e-armaduras',
  'regras/atributos', 'regras/centelha', 'regras/combate', 'regras/condicoes',
  'regras/coracao-do-sistema', 'regras/criacao-de-personagem', 'regras/custo-de-servico-e-itens', 'regras/custo-mercadorias',
  'regras/custo-montarias-e-viagens', 'regras/custo-qualidade-e-equipamento', 'regras/custo-servicos', 'regras/defesas',
  'regras/habilidades', 'regras/habilidades-secundarias', 'regras/poderes-das-criaturas', 'regras/qual-sistema',
  'regras/quase-acerto', 'regras/racas', 'regras/relacoes-sociais', 'regras/vida-ferimentos-cura',
];

/**
 * Os contadores que o Rust escreve na geração e o site atual deixa vazios até o JavaScript os preencher
 * ("480 Técnicas", "47 armas"). **Exceção nomeada** (decisão de 07/12/2026: é melhor
 * que a linha vazia): a linha não se compara com o site atual, e o número do Rust se confere contra o dado
 * (a contagem do catálogo, `--content`).
 */
export const COUNTERS = {
  tecnicas: { re: /^(\d+) Técnicas$/, expected: (data) => data('tecnicas.json').length },
  equipamentos: { re: /^(\d+) armas$/, expected: (data) => data('armas.json').filter((w) => !w.soCriatura).length },
};

const hasClass = (b, c) => b.c.split('.').includes(c);

/**
 * As diferenças de propósito: blocos que o Rust escreve e o site atual não (`got`), ou que o site atual escreve e o
 * Rust esconde de propósito (`want`). **Exceção nomeada**: cada uma com o motivo, e cada uma tem de achar pelo menos
 * um bloco (a que não acha nada reprova, para a lista não guardar exceção que já não vale).
 */
export const PURPOSE = {
  marcadores: [
    {
      why: 'a frase da lista vazia já vem no HTML: quem nunca marcou nada vê a página igual antes e depois da ilha (tarefa 067)',
      got: (b) => b.k === 'p' && plain(b.t) === 'Nada marcado ainda. Clique no ☆ ao lado de uma Técnica ou Arte.',
    },
  ],
  mesas: [
    {
      why: 'o gerador já sabe se o build tem as contas (as duas variáveis do Supabase); sem elas, o aviso de contas não configuradas sai à vista no HTML, e o site atual só o mostra pelo JavaScript (fase 3). Vale para o build sem as variáveis, que é o do CI: quando elas entrarem, a exceção deixa de achar bloco e reprova',
      got: (b) => hasClass(b, 'aviso') || (b.k === 'p' && plain(b.t).startsWith('Falta ligar o Supabase.')),
    },
    {
      why: 'no build sem as contas, o "Carregando…" sai escondido: não há o que carregar (fase 3)',
      want: (b) => b.k === 'div' && plain(b.t) === 'Carregando…',
    },
  ],
  personagem: [
    {
      why: 'a mesma de mesas: no build sem as contas, o aviso de contas não configuradas sai à vista no HTML (tarefa 071)',
      got: (b) => hasClass(b, 'aviso') || (b.k === 'p' && plain(b.t).startsWith('Falta ligar o Supabase.')),
    },
    {
      why: 'a mesma de mesas: no build sem as contas, o "Carregando…" sai escondido (tarefa 071)',
      want: (b) => b.k === 'div' && plain(b.t) === 'Carregando…',
    },
  ],
  recompensa: [
    {
      why: 'o resultado dos valores iniciais (a bolsa, o recibo, a estimativa e o botão de usá-la) já vem no HTML: a página não salta quando a ilha chega (tarefa 067)',
      got: (b) => ['rc-bolsa', 'rc-item', 'rc-estimativa', 'rc-usar'].some((c) => hasClass(b, c)),
    },
    {
      why: 'a tabela "Quanto quem paga consegue juntar" tem nome para o leitor de tela (caption) (tarefa 067)',
      got: (b) => b.k === 'caption',
    },
    {
      why: 'o campo da Dificuldade, que o Caminho inicial (Confronto) esconde, já sai escondido no HTML (tarefa 067)',
      want: (b) => b.k === 'label' && plain(b.t).trim() === 'Dificuldade',
    },
  ],
};

const APPROVED_PAGES = JSON.parse(readFileSync(new URL('../parity/approved-changes.json', import.meta.url), 'utf8')).pages;

/** Aplica as decisões sobre a referência e as exceções de apresentação. */
export function applyPurpose(name, want, got) {
  const diffs = [];
  const changes = APPROVED_PAGES[name];
  if (changes?.length) {
    const blocos = [...want.blocos];
    // As posições são as da referência gravada. Começar pelo fim mantém as
    // posições anteriores quando uma decisão acrescenta ou tira um bloco.
    for (const { at, questions, before, after } of changes.toReversed()) {
      if (JSON.stringify(blocos.slice(at, at + before.length)) !== JSON.stringify(before)) {
        diffs.push(`${name}: decisão ${questions.join(', ')} sem o trecho original no bloco ${at}`);
        continue;
      }
      blocos.splice(at, before.length, ...after);
    }
    want = { ...want, blocos };
  }
  for (const e of PURPOSE[name] ?? []) {
    for (const side of ['want', 'got']) {
      if (!e[side]) continue;
      const blocos = (side === 'want' ? want : got).blocos;
      const kept = blocos.filter((b) => !e[side](b));
      if (kept.length === blocos.length) diffs.push(`${name}: a exceção "${e.why}" não achou bloco`);
      if (side === 'want') want = { ...want, blocos: kept };
      else got = { ...got, blocos: kept };
    }
  }
  return { want, got, diffs };
}

/** O leitor, dentro da página: devolve `{ titulo, blocos }` do HTML que o `fetch` traz. */
export const READ_PAGE = `(async (rel, base) => {
  const SKIP = new Set(['SCRIPT', 'STYLE', 'TEMPLATE', 'SVG', 'NOSCRIPT', 'CANVAS', 'IFRAME', 'NAV', 'HEAD', 'OPTION', 'INPUT', 'TEXTAREA', 'IMG', 'HR']);
  const INLINE = new Set(['A', 'ABBR', 'B', 'BDI', 'BDO', 'CITE', 'CODE', 'DATA', 'DFN', 'EM', 'I', 'KBD', 'MARK', 'Q', 'S', 'SAMP', 'SMALL', 'SPAN', 'STRONG', 'SUB', 'SUP', 'TIME', 'U', 'VAR', 'WBR', 'BR', 'DEL', 'INS', 'RT', 'RP', 'RUBY', 'OUTPUT']);
  const own = location.origin + base + rel + (rel && !rel.endsWith('.html') ? '/' : '');
  const res = await fetch(own);
  if (!res.ok) return { erro: 'HTTP ' + res.status };
  const doc = new DOMParser().parseFromString(await res.text(), 'text/html');
  const main = doc.querySelector('main#conteudo') || doc.querySelector('main');
  if (!main) return { erro: 'sem <main>' };
  const norm = (s) => s.replace(/[\\s\\u00a0\\u202f]+/g, ' ').trim();
  const path = (href) => {
    try {
      const u = new URL(href, own);
      if (u.origin !== location.origin) return href;
      let p = u.pathname.startsWith(base) ? u.pathname.slice(base.length) : u.pathname;
      p = p.replace(/\\/$/, '');
      return p + u.search + u.hash;
    } catch { return href; }
  };
  const hidden = (e) => e.hasAttribute('hidden') || e.getAttribute('aria-hidden') === 'true';
  const blocos = [];
  const cls = (e) => [...e.classList].sort().join('.');
  const textOf = (nodes) => {
    let t = '';
    const links = [];
    const walk = (n) => {
      if (n.nodeType === 3) { t += n.nodeValue; return; }
      if (n.nodeType !== 1 || SKIP.has(n.tagName.toUpperCase()) || hidden(n)) return;
      if (n.tagName === 'BR') { t += ' '; return; }
      // a marca do glossário (a.ref) o site atual põe no navegador e o Rust escreve no HTML: não é elemento do texto
      if (n.tagName === 'A' && n.matches('a.ref[data-ref]')) { n.childNodes.forEach(walk); return; }
      const start = t.length;
      t += '\u0001';
      n.childNodes.forEach(walk);
      t += '\u0001';
      if (n.tagName === 'A' && n.getAttribute('href') != null) links.push([norm(t.slice(start + 1, t.length - 1)), path(n.getAttribute('href'))]);
    };
    nodes.forEach(walk);
    return { t: norm(t), l: links };
  };
  const push = (e, nodes, kind) => {
    const { t, l } = textOf(nodes);
    if (t.replace(/\u0001/g, '').trim()) blocos.push({ k: kind || e.tagName.toLowerCase(), c: cls(e), t, ...(l.length ? { l } : {}) });
  };
  const visit = (e) => {
    let run = [];
    const flush = () => { if (run.length) push(e, run); run = []; };
    for (const n of e.childNodes) {
      if (n.nodeType === 3) { run.push(n); continue; }
      if (n.nodeType !== 1) continue;
      const tag = n.tagName.toUpperCase();
      if (SKIP.has(tag) && tag !== 'NAV' && tag !== 'OPTION' || hidden(n)) continue;
      if (tag === 'NAV') continue;
      // um link que embrulha blocos (o cartão inteiro é o link) é uma caixa: cada bloco dele entra, e o primeiro leva o endereço
      const wrapsBlocks = tag === 'A' && n.querySelector('div, p, ul, ol, li, h1, h2, h3, h4, h5, h6, table, section, dl');
      if (INLINE.has(tag) && !wrapsBlocks) { run.push(n); continue; }
      flush();
      if (wrapsBlocks) {
        const before = blocos.length;
        visit(n);
        if (blocos.length > before) blocos[before].l = [...(blocos[before].l ?? []), ['(cartão)', path(n.getAttribute('href') || '')]];
        continue;
      }
      if (tag === 'TR') {
        const cells = [...n.children].filter((c) => c.tagName === 'TD' || c.tagName === 'TH').map((c) => textOf([c]));
        const t = cells.map((c) => c.t).join(' | ');
        if (t.replace(/\\|/g, '').trim()) blocos.push({ k: 'tr', c: cls(n), t, ...(cells.some((c) => c.l.length) ? { l: cells.flatMap((c) => c.l) } : {}) });
        continue;
      }
      if (tag === 'SELECT') { blocos.push({ k: 'select', c: cls(n), t: [...n.options].map((o) => norm(o.textContent)).join(' | ') }); continue; }
      if (tag === 'BUTTON' || tag === 'LABEL' || tag === 'SUMMARY') { push(n, [n], tag.toLowerCase()); continue; }
      visit(n);
    }
    flush();
  };
  visit(main);
  return { titulo: norm(doc.title || ''), blocos };
})`;

/** A troca do nome de papel em todo o texto de uma página. */
function neutralizePage(p) {
  return { ...p, titulo: neutralize(p.titulo), blocos: p.blocos.map((b) => ({ ...b, t: neutralize(b.t), ...(b.l ? { l: b.l.map(([t, h]) => [neutralize(t), h]) } : {}) })) };
}

/** Lê as páginas `pages` do `dist` (servido na base `base`). */
export async function readPages(dist, base, pages, measureTable = false) {
  const server = await serve(resolve(dist), base);
  const browser = await launch();
  const out = {};
  try {
    const page = await browser.newPage();
    await page.send('Page.enable');
    await page.goto(`${server.origin}${base}`);
    for (const rel of pages) {
      const r = await page.eval(`${READ_PAGE}(${JSON.stringify(rel)}, ${JSON.stringify(base)})`);
      out[rel || '(inicial)'] = r.erro ? { erro: r.erro } : neutralizePage(r);
    }
    const armorPage = 'regras/armas-e-armaduras';
    if (measureTable && out[armorPage] && !out[armorPage].erro) {
      await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
      await page.goto(`${server.origin}${base}${armorPage}/`);
      await page.waitFor("!!document.querySelector('main table th.ord')", 10000);
      out[armorPage].tableHeight = await page.eval(`document.fonts.ready.then(() => {
        const height = document.querySelector('main table').parentElement.getBoundingClientRect().height;
        return Math.round(height * 10) / 10;
      })`);
    }
  } finally {
    await browser.close();
    await server.close();
  }
  return out;
}

/** O texto de um bloco sem os marcadores de fronteira de elemento. */
export const plain = (t) => t.replace(/\u0001/g, '');

/**
 * O texto traz um marcador (U+0001) onde um elemento começa ou acaba. Dois textos são o mesmo quando têm as mesmas
 * letras e os mesmos espaços (a sequência de espaços e as pontas valem um espaço só). Por padrão o espaço que encosta
 * num marcador de um dos lados é opcional (o Astro escreve um espaço entre os elementos e o gerador do Rust nem sempre):
 * a palavra colada dentro do mesmo texto ("Vidae" no lugar de "Vida e") reprova. Com `spaces` (--espacos) o espaço entre
 * os elementos também conta, como está escrito.
 */
export function sameText(x, y, spaces = false) {
  const tidy = (t) => plain(t).replace(/\s+/g, ' ').trim();
  if (tidy(x) === tidy(y)) return true;
  if (spaces) return false;
  const loose = (t) => {
    const pieces = t.replace(/\s+/g, ' ').split('\u0001');
    const last = pieces.length - 1;
    const body = pieces
      .map((q, j) => (j > 0 ? q.trimStart() : q))
      .map((q, j) => (j < last ? q.trimEnd() : q))
      .map((q) => q.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'))
      .join('\\s*');
    return new RegExp('^' + body.trim() + '$');
  };
  return loose(x).test(tidy(y)) || loose(y).test(tidy(x));
}

/** Compara a leitura de uma página com a referência: uma frase por diferença. */
export function comparePage(name, want, got, { classes = false, spaces = false, data = null } = {}) {
  const diffs = [];
  if (got.erro) return [`${name}: ${got.erro}`];
  if (want.erro) return [`${name}: a referência não tem a página (${want.erro})`];
  const purpose = applyPurpose(name, want, got);
  want = purpose.want;
  got = purpose.got;
  diffs.push(...purpose.diffs);
  // o contador do Rust fica fora da comparação com o site atual e se confere contra o dado
  const counter = COUNTERS[name];
  if (counter) {
    const isCounter = (b) => b.k === 'p' && counter.re.test(plain(b.t));
    const mine = got.blocos.filter(isCounter);
    want = { ...want, blocos: want.blocos.filter((b) => !isCounter(b)) };
    got = { ...got, blocos: got.blocos.filter((b) => !isCounter(b)) };
    // o contador do Rust sem o dado para conferir é falha: quem chama sem `data` não pula a conferência do número
    if (mine.length && !data) diffs.push(`${name}: o contador do Rust não se confere sem o dado do content/ (passe data)`);
    if (data) {
      const n = counter.expected(data);
      if (mine.length !== 1) diffs.push(`${name}: esperava um contador, achei ${mine.length}`);
      else if (Number(counter.re.exec(plain(mine[0].t))[1]) !== n) diffs.push(`${name}: o contador diz ${JSON.stringify(plain(mine[0].t))} e o dado tem ${n}`);
    }
  }
  const same = (x, y) => sameText(x, y, spaces);
  const sameLinks = (x, y) => (x ?? []).length === (y ?? []).length && (x ?? []).every(([t, h], j) => y[j][1] === h && same(t, y[j][0]));
  const sameBlock = (x, y) => x.k === y.k && (!classes || x.c === y.c) && same(x.t, y.t);
  const a = want.blocos, b = got.blocos;
  const n = Math.min(a.length, b.length);
  let shown = 0;
  for (let i = 0; i < n && shown < 5; i++) {
    if (!sameBlock(a[i], b[i])) {
      diffs.push(`${name}: bloco ${i}: no site atual ${JSON.stringify(plain(a[i].t).slice(0, 110))} (${a[i].k}), aqui ${JSON.stringify(plain(b[i].t).slice(0, 110))} (${b[i].k})`);
      shown++;
    } else if (!sameLinks(a[i].l, b[i].l)) {
      diffs.push(`${name}: bloco ${i}: os links diferem: no site atual ${JSON.stringify(a[i].l ?? []).slice(0, 140)}, aqui ${JSON.stringify(b[i].l ?? []).slice(0, 140)}`);
      shown++;
    }
  }
  if (a.length !== b.length) diffs.push(`${name}: ${a.length} blocos no site atual e ${b.length} aqui`);
  if (want.titulo !== got.titulo) diffs.push(`${name}: o título era ${JSON.stringify(want.titulo)} e é ${JSON.stringify(got.titulo)}`);
  return diffs;
}

if (process.argv[1] && resolve(process.argv[1]) === resolve(fileURLToPath(import.meta.url))) {
  const args = process.argv.slice(2);
  const opt = (name) => { const i = args.indexOf(name); return i >= 0 ? args[i + 1] : null; };
  const flag = (name) => args.includes(name);
  const dist = args.find((a, i) => !a.startsWith('--') && !(i > 0 && ['--pages', '--out'].includes(args[i - 1])) && !(i > 0 && args[i - 1] === '--compare'));
  if (!dist) throw new Error('uso: node tools/site/pagina-texto.mjs <dist> [--pages a,b] [--out arquivo] | --compare [referência] [--classes]');
  const base = process.env.BASE || detectBase(resolve(dist));
  const pages = (opt('--pages') ? opt('--pages').split(',') : PAGES).map((p) => (p === '(inicial)' ? '' : p));
  const got = await readPages(dist, base, pages, !flag('--compare'));
  const refPath = fileURLToPath(new URL('./pagina-texto.json', import.meta.url));
  if (flag('--compare')) {
    const given = opt('--compare');
    const file = given && !given.startsWith('--') ? given : refPath;
    const ref = JSON.parse(readFileSync(file, 'utf8'));
    const contentDir = opt('--content') || fileURLToPath(new URL('../../content/', import.meta.url));
    const data = (name) => JSON.parse(readFileSync(resolve(contentDir, 'data', name), 'utf8'));
    let total = 0;
    for (const rel of pages) {
      const name = rel || '(inicial)';
      const ds = comparePage(name, ref.paginas[name] ?? { erro: 'ausente' }, got[name], { classes: flag('--classes'), spaces: flag('--espacos'), data });
      if (!ds.length) console.log(`ok   ${name} (${got[name].blocos?.length ?? 0} blocos)`);
      for (const d of ds) console.log(`DIFF ${d}`);
      total += ds.length;
    }
    process.exit(total ? 1 : 0);
  }
  const out = opt('--out') || refPath;
  const failed = Object.entries(got).filter(([, p]) => p.erro);
  if (failed.length) throw new Error(`páginas que não leram: ${failed.map(([n, p]) => `${n} (${p.erro})`).join(', ')}`);
  writeFileSync(out, JSON.stringify({
    note: 'O texto de cada página do site atual, bloco a bloco (cabeçalho, parágrafo, item, linha de tabela, lista de opções), com as classes e os links de cada um, lido do HTML gravado, com a troca do nome de papel (ADR 0005). Gerado por tools/site/pagina-texto.mjs contra o dist do site atual na fonte do content/ (content/ORIGEM.txt); o dist do Rust se confere com --compare.',
    fonte: fonteDoDist(dist),
    base,
    paginas: got,
  }, null, 0) + '\n');
  console.log(`${Object.keys(got).length} páginas, ${Object.values(got).reduce((n, p) => n + p.blocos.length, 0)} blocos: ${out}`);
}
