// Prova de que o índice da busca não guarda texto escondido.
//
//   node tools/ci/busca-escondido.mjs <dist>
//   node tools/ci/busca-escondido.mjs --autoteste
//
// Para cada fragmento do Pagefind (`dist/pagefind/fragment/*.pf_fragment`, um
// por página: gzip com o prefixo `pagefind_dcd` e um JSON com `url` e
// `content`), lê o HTML da página e separa o texto em duas partes:
// - escondido: dentro de um elemento com o atributo `hidden` ou de um
//   `<template>`;
// - à vista: o resto do corpo (fora de `<script>` e `<style>`).
// Falha quando um texto escondido aparece no conteúdo indexado da página e
// não aparece no texto à vista dela. Confere de dois jeitos:
// - cada bloco escondido inteiro (todo o texto da raiz `hidden` ou `<template>`
//   mais externa), a partir de `MIN_BLOCO` letras: pega um rótulo curto
//   sozinho, como "Planejador" num `<div hidden>`;
// - cada nó de texto escondido, a partir de `MIN_NO` letras: pega um trecho
//   indexado mesmo quando outra parte do bloco não foi (um `data-pagefind-ignore`
//   dentro do bloco).
// Os trechos longos são comparados sem nenhum espaço (um termo marcado no meio
// da frase à vista, ou a separação de blocos do Pagefind, não muda o trecho);
// os curtos, como palavras inteiras. O texto escondido que repete o que está à
// vista não conta: ele não acrescenta nada à busca. Não depende de lista de
// palavras.
//
// A prova também falha quando não pode conferir: nenhum fragmento, fragmento
// sem o prefixo `pagefind_dcd`, sem `url` ou sem `content` em texto, nenhuma
// página indexada ou nenhum trecho escondido conferido (o site tem centenas).
// Um formato novo do Pagefind não a deixa passar em branco.
//
// O que o site atual também indexa vai numa lista explícita (`PERMITIDOS`, por
// trecho, e `PAINEIS_PERMITIDOS`, por painel escondido inteiro: hoje as outras
// formas das criaturas no bestiário),
// com o motivo (hoje: a fonte dos desenhos das formas e o botão de voltar ao
// topo nas páginas das Artes, e os blocos escondidos da ficha). A regra é a do CONTRACTS (centelha-web,
// "Busca"): o que nasce no navegador leva `data-pagefind-ignore`.
//
// `--autoteste` monta `dist/` sintéticos numa pasta temporária e confere que a
// prova falha (ou passa) em cada caso, com a mensagem certa.
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { gunzipSync, gzipSync } from 'node:zlib';

const MIN_NO = 12;
const MIN_BLOCO = 4;
const PREFIXO = 'pagefind_dcd';
// Trechos escondidos que o site atual também põe no índice: { pagina, trecho, motivo }.
const FORMAS = 'quadrado retângulo linha círculo leque cubo bloco esfera cúpula coluna';
const TOPO_MOTIVO = 'o botão escondido de voltar ao topo, dentro do corpo das páginas das Artes: o site atual também o indexa';
const FORMAS_MOTIVO = 'a fonte escondida dos desenhos das formas (o cartão das formas): o site atual também a indexa';
const PERMITIDOS = [
  { pagina: '/artes/regras/', trecho: FORMAS, motivo: FORMAS_MOTIVO },
  { pagina: '/artes/efeitos/', trecho: FORMAS, motivo: FORMAS_MOTIVO },
  { pagina: '/artes/regras/', trecho: '↑ topo', motivo: TOPO_MOTIVO },
  { pagina: '/artes/catalogo/', trecho: '↑ topo', motivo: TOPO_MOTIVO },
  { pagina: '/artes/efeitos/', trecho: '↑ topo', motivo: TOPO_MOTIVO },
  // A ficha: o site atual indexa a página inteira, com os botões e os blocos
  // que só aparecem depois (imprimir, link, conjuntos de armas) e a fonte das formas.
  ...['imprimir', 'link', FORMAS, 'conjuntos de armas', 'só um fica em uso por vez', '+ conjunto de armas']
    .map((trecho) => ({ pagina: '/ficha/', trecho, motivo: 'o site atual indexa a ficha com estes trechos escondidos' })),
];
// Painéis escondidos inteiros que o site atual também indexa: { pagina, atributo, motivo }.
// O texto de um elemento escondido com o atributo (e o de tudo dentro dele) não
// é conferido nessa página. Vale para conteúdo que nasce no gerador, não no
// navegador.
const PAINEIS_PERMITIDOS = [
  {
    pagina: '/bestiario/',
    atributo: 'data-forma-painel',
    motivo: 'as outras formas de cada criatura (o FormaCriatura.astro), escondidas até o seletor de Forma: o site atual também as indexa',
  },
];

const VAZIOS = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'source', 'track', 'wbr']);
const entidades = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ', '#39': "'" };
const desfazer = (s) => s.replace(/&(#x[0-9a-f]+|#\d+|[a-z]+\d*);/gi, (m, e) => {
  if (e[0] === '#') return String.fromCodePoint(e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10));
  return entidades[e.toLowerCase()] ?? m;
});
const normal = (s) => s.replace(/\s+/g, ' ').trim().toLowerCase();
const compacto = (s) => s.replace(/\s+/g, '').toLowerCase();
const letras = (s) => s.replace(/[^\p{L}]/gu, '').length;
const escapar = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
/** O trecho está em `texto` como palavras inteiras (para trechos curtos). */
const temPalavras = (texto, trecho) => new RegExp(`(^|[^\\p{L}\\p{N}])${escapar(trecho)}($|[^\\p{L}\\p{N}])`, 'u').test(texto);

/** O texto à vista, os blocos escondidos e os nós escondidos de uma página. */
function separar(html, atributos = []) {
  const inicio = html.search(/<body[\s>]/i);
  const corpo = html.slice(inicio >= 0 ? inicio : 0);
  const pilha = [];
  const vista = [];
  const nos = [];
  const blocos = [];
  let bloco = null;
  const re = /<!--[\s\S]*?-->|<(\/?)([a-zA-Z][\w:-]*)([^>]*?)(\/?)>|([^<]+)/g;
  let m;
  while ((m = re.exec(corpo))) {
    if (m[5] !== undefined) {
      const topo = pilha.at(-1);
      if (topo?.cru) continue;
      const texto = desfazer(m[5]);
      if (!texto.trim()) continue;
      // O painel permitido conta como à vista: o que ele já põe no índice não
      // é texto novo quando se repete noutro bloco escondido.
      if (topo?.escondido && !topo.livre) {
        nos.push(texto);
        bloco?.push(texto);
      } else {
        vista.push(texto);
      }
      continue;
    }
    if (m[0].startsWith('<!--')) continue;
    const nome = m[2].toLowerCase();
    if (m[1]) {
      // Fecha até o elemento de mesmo nome; se a raiz escondida fechou, o bloco termina.
      const i = pilha.map((e) => e.nome).lastIndexOf(nome);
      if (i >= 0) {
        if (pilha.slice(i).some((e) => e.raiz) && bloco) {
          blocos.push(bloco.join(' '));
          bloco = null;
        }
        pilha.length = i;
      }
      continue;
    }
    if (VAZIOS.has(nome) || m[4]) continue;
    const pai = pilha.at(-1);
    const proprio = nome === 'template' || /(^|\s)hidden(\s|=|$)/i.test(m[3]);
    const escondido = Boolean(pai?.escondido) || proprio;
    const raiz = proprio && !pai?.escondido;
    const livre = Boolean(pai?.livre) || (raiz && atributos.some((a) => new RegExp(`(^|\\s)${escapar(a)}(\\s|=|$)`, 'i').test(m[3])));
    if (raiz && !livre) bloco = [];
    const cru = Boolean(pai?.cru) || nome === 'script' || nome === 'style';
    pilha.push({ nome, escondido, cru, raiz: raiz && !livre, livre });
    if (nome === 'script' || nome === 'style') {
      const fim = corpo.toLowerCase().indexOf(`</${nome}`, re.lastIndex);
      re.lastIndex = fim < 0 ? corpo.length : fim;
    }
  }
  if (bloco) blocos.push(bloco.join(' '));
  return {
    vistaCompacta: compacto(vista.join('')),
    vistaNormal: normal(vista.join(' ')),
    nos: nos.map(normal).filter((t) => letras(t) >= MIN_NO),
    blocos: blocos.map(normal).filter((t) => letras(t) >= MIN_BLOCO),
  };
}

/** Lê um fragmento; devolve { url, content } ou { erro }. */
function lerFragmento(caminho) {
  let dados;
  try {
    dados = gunzipSync(readFileSync(caminho));
  } catch (e) {
    return { erro: `não é gzip (${e.message})` };
  }
  if (dados.subarray(0, PREFIXO.length).toString('utf8') !== PREFIXO) {
    return { erro: `não começa com "${PREFIXO}" (o formato do Pagefind mudou?)` };
  }
  let frag;
  try {
    frag = JSON.parse(dados.subarray(PREFIXO.length).toString('utf8'));
  } catch (e) {
    return { erro: `o JSON não abre (${e.message})` };
  }
  if (typeof frag.url !== 'string' || !frag.url) return { erro: 'sem "url" em texto' };
  if (typeof frag.content !== 'string' || !frag.content.trim()) return { erro: `sem "content" em texto (${frag.url})` };
  return frag;
}

/** Confere um dist; devolve { paginas, trechos, achados, erros }. */
export function conferir(dist) {
  const achados = [];
  const erros = [];
  let paginas = 0;
  let trechos = 0;
  const pasta = join(dist, 'pagefind', 'fragment');
  if (!existsSync(pasta)) {
    erros.push(`${pasta} não existe (o site foi montado sem o índice da busca?)`);
    return { paginas, trechos, achados, erros };
  }
  const arquivos = readdirSync(pasta).filter((n) => n.endsWith('.pf_fragment')).sort();
  if (!arquivos.length) erros.push(`nenhum fragmento em ${pasta}`);
  for (const nomeArq of arquivos) {
    const frag = lerFragmento(join(pasta, nomeArq));
    if (frag.erro) {
      erros.push(`fragmento ${nomeArq}: ${frag.erro}`);
      continue;
    }
    const url = decodeURIComponent(frag.url.split('#')[0]);
    const arq = join(dist, ...url.split('/').filter(Boolean), url.endsWith('.html') ? '' : 'index.html');
    if (!existsSync(arq)) {
      erros.push(`fragmento ${nomeArq}: aponta para ${url}, que não está no dist`);
      continue;
    }
    paginas++;
    const p = separar(readFileSync(arq, 'utf8'), PAINEIS_PERMITIDOS.filter((x) => x.pagina === url).map((x) => x.atributo));
    const indexado = desfazer(frag.content);
    const indexadoCompacto = compacto(indexado);
    const indexadoNormal = normal(indexado);
    const achado = (t) => {
      // Igual ao trecho permitido, não "contém": um bloco com texto novo junto
      // de um trecho permitido continua falhando.
      if (PERMITIDOS.some((x) => x.pagina === url && t === normal(x.trecho))) return;
      achados.push({ url, trecho: t });
    };
    const vistos = new Set();
    for (const b of p.blocos) {
      trechos++;
      if (vistos.has(b)) continue;
      vistos.add(b);
      const curto = letras(b) < MIN_NO;
      const noIndice = curto ? temPalavras(indexadoNormal, b) : indexadoCompacto.includes(compacto(b));
      const aVista = curto ? temPalavras(p.vistaNormal, b) : p.vistaCompacta.includes(compacto(b));
      if (noIndice && !aVista) achado(b);
    }
    for (const t of p.nos) {
      trechos++;
      if (vistos.has(t)) continue;
      vistos.add(t);
      const c = compacto(t);
      if (indexadoCompacto.includes(c) && !p.vistaCompacta.includes(c) && !achados.some((a) => a.url === url && a.trecho.includes(t))) achado(t);
    }
  }
  if (!erros.length && !paginas) erros.push('nenhuma página indexada');
  if (!erros.length && !trechos) erros.push('nenhum trecho escondido conferido (o site tem centenas: a leitura do HTML mudou?)');
  return { paginas, trechos, achados, erros };
}

function relatar(r) {
  const linhas = [`busca e texto escondido: ${r.paginas} páginas indexadas, ${r.trechos} trechos escondidos conferidos (blocos com ${MIN_BLOCO} letras ou mais, nós com ${MIN_NO})`];
  for (const e of r.erros) linhas.push(`FALHA ${e}`);
  const MAX = 40;
  for (const a of r.achados.slice(0, MAX)) {
    linhas.push(`FALHA ${a.url}: texto escondido no índice: "${a.trecho.length > 90 ? `${a.trecho.slice(0, 87)}...` : a.trecho}"`);
  }
  if (r.achados.length > MAX) linhas.push(`... e mais ${r.achados.length - MAX}`);
  if (r.achados.length) linhas.push(`${r.achados.length} trechos escondidos indexados, em ${new Set(r.achados.map((a) => a.url)).size} páginas`);
  if (!r.erros.length && !r.achados.length) linhas.push('nenhum texto escondido no índice');
  return linhas;
}

// ---- autoteste ----

function montar(pasta, paginas) {
  // paginas: [{ url, html, content, prefixo?, semContent? }]
  mkdirSync(join(pasta, 'pagefind', 'fragment'), { recursive: true });
  paginas.forEach((p, i) => {
    const dir = join(pasta, ...p.url.split('/').filter(Boolean));
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, 'index.html'), `<!doctype html><html><head><title>t</title></head><body>${p.html}</body></html>`);
    const json = { url: p.url, word_count: 1, filters: {}, meta: {}, anchors: [] };
    if (!p.semContent) json.content = p.content;
    writeFileSync(join(pasta, 'pagefind', 'fragment', `pt-br_${i}.pf_fragment`), gzipSync(Buffer.from((p.prefixo ?? PREFIXO) + JSON.stringify(json))));
  });
}

function autoteste() {
  const raiz = mkdtempSync(join(tmpdir(), 'busca-escondido-'));
  const visivel = '<main><h1>Fúria</h1><p>Em fúria, ignora um degrau de penalidade de ferimento.</p></main>';
  const painelIgnorado = '<div hidden data-pagefind-ignore><p>Fúria</p><p>Planejador: a cadeia completa custa 20 XP.</p></div>';
  const casos = [
    { nome: 'nenhum fragmento', paginas: [], espera: /nenhum fragmento/ },
    { nome: 'fragmento sem content', paginas: [{ url: '/a/', html: visivel + painelIgnorado, semContent: true }], espera: /sem "content" em texto/ },
    { nome: 'fragmento sem o prefixo pagefind_dcd', paginas: [{ url: '/a/', html: visivel + painelIgnorado, content: 'Fúria.', prefixo: 'outro_formato' }], espera: /não começa com "pagefind_dcd"/ },
    { nome: 'página sem nenhum texto escondido', paginas: [{ url: '/a/', html: visivel, content: 'Fúria. Em fúria, ignora um degrau.' }], espera: /nenhum trecho escondido conferido/ },
    {
      nome: 'rótulo curto escondido ("Planejador" sozinho num <div hidden>)',
      paginas: [{ url: '/a/', html: `${visivel}<div hidden>Planejador</div>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento. Planejador' }],
      espera: /\/a\/: texto escondido no índice: "planejador"/,
    },
    {
      nome: 'painel da árvore sem o data-pagefind-ignore (o caso do PR 74)',
      paginas: [{ url: '/caminhos/x/', html: `${visivel}<div hidden class="arv-detalhe"><p>Fúria</p><p>Planejador: a cadeia completa custa 20 XP.</p></div>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento. Fúria Planejador: a cadeia completa custa 20 XP.' }],
      espera: /\/caminhos\/x\/: texto escondido no índice: "fúria planejador: a cadeia completa custa 20 xp\."/,
    },
    {
      nome: 'trecho permitido com texto escondido novo junto ("Link" na /ficha/ mais outra coisa)',
      paginas: [{ url: '/ficha/', html: `${visivel}<div hidden><button>Link</button><span>Senha do mestre guardada</span></div>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento. Link Senha do mestre guardada' }],
      espera: /\/ficha\/: texto escondido no índice: "link senha do mestre guardada"/,
    },
    {
      nome: 'deve passar: trecho permitido sozinho ("Link" escondido na /ficha/, que o site atual também indexa)',
      paginas: [{ url: '/ficha/', html: `${visivel}<button hidden>Link</button>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento. Link' }],
      espera: null,
    },
    {
      nome: 'painel de forma escondido fora do /bestiario/ (o atributo só vale lá)',
      paginas: [{ url: '/a/', html: `${visivel}<section data-forma-painel="lobo" hidden><p>Mordida maldita do lobo.</p></section>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento. Mordida maldita do lobo.' }],
      espera: /\/a\/: texto escondido no índice: "mordida maldita do lobo\."/,
    },
    {
      nome: 'cartão escondido no /bestiario/ fora de um painel de forma',
      paginas: [{ url: '/bestiario/', html: `${visivel}<section data-forma-painel="lobo" hidden><p>Mordida maldita do lobo.</p></section><div hidden><p>Senha do mestre guardada</p></div>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento. Mordida maldita do lobo. Senha do mestre guardada' }],
      espera: /\/bestiario\/: texto escondido no índice: "senha do mestre guardada"/,
    },
    {
      nome: 'deve passar: painel de forma escondido no /bestiario/, que o site atual também indexa',
      paginas: [{ url: '/bestiario/', html: `${visivel}<section data-forma-painel="lobo" hidden><p>Mordida maldita do lobo.</p></section><template><p>Em fúria, ignora um degrau de penalidade de ferimento.</p></template>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento. Mordida maldita do lobo.' }],
      espera: null,
    },
    {
      nome: 'deve passar: painel com data-pagefind-ignore fora do índice, e uma cópia escondida do texto à vista',
      paginas: [{ url: '/a/', html: `${visivel}${painelIgnorado}<template><p>Em fúria, ignora um degrau de penalidade de ferimento.</p></template>`, content: 'Fúria. Em fúria, ignora um degrau de penalidade de ferimento.' }],
      espera: null,
    },
  ];
  let falhas = 0;
  casos.forEach((c, i) => {
    const pasta = join(raiz, String(i));
    montar(pasta, c.paginas);
    const linhas = relatar(conferir(pasta));
    const falhou = linhas.some((l) => l.startsWith('FALHA'));
    const certo = c.espera ? falhou && linhas.some((l) => c.espera.test(l)) : !falhou;
    if (!certo) falhas++;
    console.log(`${certo ? 'ok   ' : 'ERRO '} ${c.nome}: ${c.espera ? 'falhou' : 'passou'} como devia${certo ? '' : ' NÃO'}`);
    for (const l of linhas.filter((x) => x.startsWith('FALHA'))) console.log(`        ${l}`);
  });
  rmSync(raiz, { recursive: true, force: true });
  console.log(falhas ? `autoteste: ${falhas} de ${casos.length} casos errados` : `autoteste: os ${casos.length} casos certos`);
  process.exit(falhas ? 1 : 0);
}

if (process.argv[2] === '--autoteste') {
  autoteste();
} else {
  const r = conferir(resolve(process.argv[2] ?? 'dist'));
  for (const l of relatar(r)) console.log(l);
  process.exit(r.erros.length || r.achados.length ? 1 : 0);
}
