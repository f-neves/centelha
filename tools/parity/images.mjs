// images.mjs · o índice das imagens do bestiário (src/lib/bestiario-imagens.ts)
// na referência de paridade.
//
// Usado por gen-references.mjs. Cada caso: fn, args, out.
//
//   lerIndice   o índice de content/data/bestiario-imagens.json e de valores
//               malformados de propósito (entradas que não são lista, arquivo com
//               pasta, sem extensão, n que falta, sexo e estilo fora do padrão...)
//   imagensDe   as imagens de cada criatura do índice (carrossel e galeria), com
//               máximos de 0 a 9, outro estilo, e um `existe` que recusa os arquivos
//               de número par (o arquivo e a miniatura contam), outro que recusa só
//               as miniaturas e outro que recusa só os arquivos grandes

const MALFORMED = [
  null, 7, 'texto', [], [1, 2], {}, { a: 3 }, { a: null }, { a: {} }, { a: [] }, { a: [null, 3, 'x', [], {}] },
  { a: [{ arquivo: 'x.webp' }] },
  { a: [{ mini: 'x.webp' }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: 'x.png', mini: 'm.webp' }] },
  { a: [{ arquivo: '../x.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: 'p/x.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: '.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: '-x.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: '_x.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: 'a b.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: 'a.b-c_d.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: 'ç.webp', mini: 'm.webp' }] },
  { a: [{ arquivo: 'x.WEBP', mini: 'm.webp' }] },
  { a: [{ arquivo: 'x.webp\n', mini: 'm.webp' }] },
  { a: [{ arquivo: 7, mini: 'm.webp' }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', n: 5 }, { arquivo: 'y.webp', mini: 'n.webp' }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', n: '5' }, { arquivo: 'y.webp', mini: 'n.webp', n: null }, { arquivo: 'z.webp', mini: 'o.webp', n: 2.5 }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', n: -1 }, { arquivo: 'y.webp', mini: 'n.webp', n: 0 }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', sexo: 'homem' }, { arquivo: 'y.webp', mini: 'n.webp', sexo: 'mulher' },
    { arquivo: 'z.webp', mini: 'o.webp', sexo: 'Homem' }, { arquivo: 'w.webp', mini: 'p.webp', sexo: 3 }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', legenda: '  espaço  ' }, { arquivo: 'y.webp', mini: 'n.webp', legenda: '\u00a0nbsp\u2003' },
    { arquivo: 'z.webp', mini: 'o.webp', legenda: 3 }, { arquivo: 'w.webp', mini: 'p.webp', legenda: '   ' }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', estilo: 'elfico' }, { arquivo: 'y.webp', mini: 'n.webp', estilo: '' },
    { arquivo: 'z.webp', mini: 'o.webp', estilo: 4 }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', original: 'o.png' }, { arquivo: 'y.webp', mini: 'n.webp', original: 9 }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp' }], b: 4, c: [{ arquivo: 'y.webp', mini: 'n.webp' }] },
  { a: [{ arquivo: 'x.webp', mini: 'm.webp', n: 2 }, { arquivo: 'y.webp', mini: 'n.webp', n: 1 }, { arquivo: 'z.webp', mini: 'o.webp', n: 2 }] },
];

export function buildImagesCases({ lib, index }) {
  const cases = [];
  const add = (fn, args, out) => cases.push({ fn, args, out: out === undefined ? null : out });
  add('MAX_CARROSSEL', [], lib.MAX_CARROSSEL);
  add('ESTILO_PADRAO', [], lib.ESTILO_PADRAO);
  const real = lib.lerIndice(index);
  // o índice real: as chaves na ordem e cada lista
  add('lerIndice', [index], { ids: Object.keys(real), indice: real });
  for (const m of MALFORMED) add('lerIndice', [m], { ids: Object.keys(lib.lerIndice(m)), indice: lib.lerIndice(m) });
  const par = (arquivo) => Number((/_(\d+)/.exec(arquivo) ?? [])[1]) % 2 === 0;
  const resumo = (r) => ({ itens: r.itens, todas: r.todas, total: r.total });
  for (const id of Object.keys(real)) {
    add('imagensDe', [id, null, null, null], resumo(lib.imagensDe(real, id)));
  }
  // com máximo, outro estilo e o `existe`, em algumas criaturas (as de mais imagens e as de uma só)
  const ids = Object.keys(real).sort((a, b) => real[b].length - real[a].length || a.localeCompare(b));
  for (const id of [...ids.slice(0, 12), ...ids.slice(-3), 'nao-existe', 'constructor', 'toString']) {
    for (const max of [0, 1, 3, 9]) add('imagensDe', [id, null, max, null], resumo(lib.imagensDe(real, id, { max })));
    add('imagensDe', [id, 'elfico', null, null], resumo(lib.imagensDe(real, id, { estilo: 'elfico' })));
    add('imagensDe', [id, null, null, 'par'], resumo(lib.imagensDe(real, id, { existe: (x) => !par(x) })));
    // o arquivo existe e a miniatura não (e o contrário)
    add('imagensDe', [id, null, null, 'mini'], resumo(lib.imagensDe(real, id, { existe: (x) => !x.includes('_mini') })));
    add('imagensDe', [id, null, null, 'grande'], resumo(lib.imagensDe(real, id, { existe: (x) => x.includes('_mini') })));
  }
  // as listas malformadas de propósito, com `n` repetido, pelo imagensDe
  MALFORMED.forEach((m) => {
    const idx = lib.lerIndice(m);
    for (const id of Object.keys(idx)) add('imagensDeMalformado', [m, id], resumo(lib.imagensDe(idx, id)));
  });
  return cases;
}
