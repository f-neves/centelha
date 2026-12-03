// Prova de que o índice da busca não guarda texto escondido.
//
//   node tools/ci/busca-escondido.mjs <dist>
//
// Para cada fragmento do Pagefind (`dist/pagefind/fragment/*.pf_fragment`, um
// por página), lê o HTML da página e separa o texto em duas partes:
// - escondido: dentro de um elemento com o atributo `hidden` ou de um
//   `<template>`;
// - à vista: o resto do corpo (fora de `<script>` e `<style>`).
// Falha se um trecho do texto escondido (cada nó de texto com pelo menos
// `MIN` letras, normalizado) aparece no conteúdo indexado daquela página e não
// aparece no texto à vista dela. O texto escondido que repete o que está à
// vista não conta: ele não acrescenta nada à busca. Não depende de lista de
// palavras.
//
// O que o site atual também indexa vai numa lista explícita (`PERMITIDOS`),
// com o motivo; hoje ela está vazia. A regra é a do CONTRACTS (centelha-web,
// "Busca"): o que nasce no navegador leva `data-pagefind-ignore`.
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { gunzipSync } from 'node:zlib';

const dist = resolve(process.argv[2] ?? 'dist');
const MIN = 12;
// Trechos escondidos que o site atual também põe no índice: { pagina, trecho, motivo }.
const PERMITIDOS = [];

const VAZIOS = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);
const entidades = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', '#39': "'" };
const desfazer = (s) => s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+\d*);/gi, (m, e) => {
  if (e[0] === '#') return String.fromCodePoint(e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10));
  return entidades[e.toLowerCase()] ?? m;
});
const normal = (s) => s.replace(/\s+/g, ' ').trim().toLowerCase();
// Para comparar, sem nenhum espaço: um termo marcado (`<a>`) no meio da frase à
// vista, ou um bloco que o Pagefind separa com espaço, não muda o trecho.
const compacto = (s) => s.replace(/\s+/g, '').toLowerCase();

/** O texto à vista e os trechos escondidos de uma página. */
function separar(html) {
  const corpo = html.slice(html.search(/<body[\s>]/i) >= 0 ? html.search(/<body[\s>]/i) : 0);
  const pilha = [];
  const vista = [];
  const escondidos = [];
  const re = /<!--[\s\S]*?-->|<(\/?)([a-zA-Z][\w:-]*)([^>]*?)(\/?)>|([^<]+)/g;
  let m;
  while ((m = re.exec(corpo))) {
    if (m[5] !== undefined) {
      const topo = pilha.at(-1);
      if (topo?.cru) continue;
      const texto = desfazer(m[5]);
      if (!texto.trim()) continue;
      if (topo?.escondido) escondidos.push(texto);
      else vista.push(texto);
      continue;
    }
    if (m[0].startsWith('<!--')) continue;
    const nome = m[2].toLowerCase();
    if (m[1]) {
      // Fecha até o elemento de mesmo nome.
      const i = pilha.map((e) => e.nome).lastIndexOf(nome);
      if (i >= 0) pilha.length = i;
      continue;
    }
    if (VAZIOS.has(nome) || m[4]) continue;
    const pai = pilha.at(-1);
    const attrs = m[3];
    const escondido = Boolean(pai?.escondido) || nome === 'template' || /(^|\s)hidden(\s|=|$)/i.test(attrs);
    const cru = Boolean(pai?.cru) || nome === 'script' || nome === 'style';
    pilha.push({ nome, escondido, cru });
    if (nome === 'script' || nome === 'style') {
      // O conteúdo vai até o fechamento, sem tags dentro.
      const fim = corpo.toLowerCase().indexOf(`</${nome}`, re.lastIndex);
      re.lastIndex = fim < 0 ? corpo.length : fim;
    }
  }
  return { vista: compacto(vista.join('')), escondidos: escondidos.map(normal).filter((t) => t.replace(/[^\p{L}]/gu, '').length >= MIN) };
}

const pastaFragmentos = join(dist, 'pagefind', 'fragment');
if (!existsSync(pastaFragmentos)) {
  console.log(`FALHA: ${pastaFragmentos} não existe (o site foi montado sem o índice da busca?)`);
  process.exit(1);
}
let paginas = 0;
let trechos = 0;
const achados = [];
for (const nomeArq of readdirSync(pastaFragmentos).sort()) {
  const dados = gunzipSync(readFileSync(join(pastaFragmentos, nomeArq)));
  const frag = JSON.parse(dados.subarray(dados.indexOf('{')).toString('utf8'));
  const url = decodeURIComponent(frag.url.split('#')[0]);
  const arq = join(dist, ...url.split('/').filter(Boolean), url.endsWith('.html') ? '' : 'index.html');
  if (!existsSync(arq)) {
    achados.push(`${url}: o fragmento ${nomeArq} aponta para uma página que não está no dist`);
    continue;
  }
  paginas++;
  const { vista, escondidos } = separar(readFileSync(arq, 'utf8'));
  const indexado = compacto(desfazer(frag.content ?? ''));
  const vistos = new Set();
  for (const t of escondidos) {
    trechos++;
    if (vistos.has(t)) continue;
    vistos.add(t);
    const c = compacto(t);
    if (!indexado.includes(c) || vista.includes(c)) continue;
    if (PERMITIDOS.some((p) => p.pagina === url && t.includes(normal(p.trecho)))) continue;
    achados.push(`${url}: texto escondido no índice: "${t.length > 90 ? `${t.slice(0, 87)}...` : t}"`);
  }
}

console.log(`busca e texto escondido: ${paginas} páginas indexadas, ${trechos} trechos escondidos conferidos (com ${MIN} letras ou mais)`);
if (achados.length) {
  const porPagina = new Map();
  for (const a of achados) {
    const p = a.slice(0, a.indexOf(':'));
    porPagina.set(p, (porPagina.get(p) ?? 0) + 1);
  }
  const MAX = 40;
  for (const a of achados.slice(0, MAX)) console.log(`FALHA ${a}`);
  if (achados.length > MAX) console.log(`... e mais ${achados.length - MAX}`);
  console.log(`${achados.length} trechos escondidos indexados, em ${porPagina.size} páginas`);
  process.exit(1);
}
console.log('nenhum texto escondido no índice');
