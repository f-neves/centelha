// reach.mjs · o alcance do corpo a corpo de um ataque, em metros, na referência de paridade.
//
// Usado por gen-references.mjs. Roda o `alcanceDoAtaque` e o `corpoDaForma` da fonte
// (scripts/lib-alcance-ataque.mjs) sobre os dados de content/data. Cada caso: id, ataque e corpo (só
// os campos que a conta lê) e out, `{ valor }` ou `{ valor: null, motivo }`. Os grupos:
//
//   bestiario   todo ataque de toda criatura, e das formas dela
//   arma        cada arma do catálogo na mão de um bípede de 1,70 m, e em cada Tamanho da arma
//   natural     cada classe, com as partes que são arma, nas Velocidades 5 a 7 e em cada Tamanho
//   corpo       os três apoios, com e sem altura e comprimento

const ATAQUE = ['arma', 'classe', 'parte', 'pgr', 'tamanho'];
const CORPO = ['apoio', 'altura', 'comprimento'];
const so = (o, ks) => Object.fromEntries(ks.filter((k) => o?.[k] !== undefined && o[k] !== null).map((k) => [k, o[k]]));

export function buildReachCases({ lib, creatures, weapons, regras }) {
  const armas = new Map(weapons.map((a) => [a.id, a]));
  const cases = [];
  const add = (id, ataque, corpo, escrito) => {
    const a = so(ataque, ATAQUE);
    const c = so(corpo, CORPO);
    cases.push({
      id, ataque: a, corpo: c, ...(escrito === undefined ? {} : { escrito }),
      out: lib.alcanceDoAtaque({ ataque: a, corpo: c, armas, regras }),
    });
  };
  for (const d of creatures) {
    for (const { ataque, caminho, corpo } of lib.ataquesDaCriatura(d)) {
      add(`bestiario/${d.id}/${caminho.join('.')}`, ataque, corpo, ataque.alcance ?? null);
    }
  }
  const pessoa = { apoio: 'bipede', altura: 1.7 };
  const tamanhos = [...regras.porteAcerto.ordem, 'inexistente'];
  for (const w of weapons) {
    add(`arma/${w.id}`, { arma: w.id }, pessoa);
    for (const tamanho of tamanhos) add(`arma/${w.id}/${tamanho}`, { arma: w.id, tamanho }, pessoa);
  }
  add('arma/fora-do-catalogo', { arma: 'inexistente' }, pessoa);
  for (const classe of ['leve', 'media', 'pesada', 'haste', 'distancia', 'arremesso', 'inexistente']) {
    for (const parte of ['garra', ...lib.PARTES_QUE_SAO_ARMA]) {
      for (const pgr of [[1, 1, 3], [2, 1, 3], [3, 1, 3]]) add(`natural/${classe}/${parte}/${pgr.join('')}`, { classe, parte, pgr }, pessoa);
      for (const tamanho of tamanhos) add(`natural/${classe}/${parte}/${tamanho}`, { classe, parte, pgr: [3, 1, 3], tamanho }, pessoa);
    }
  }
  for (const apoio of ['bipede', 'quadrupede', 'outro', undefined]) {
    for (const altura of [undefined, 0, 0.3, 1.75, 12.35]) {
      for (const comprimento of [undefined, 0, 0.45, 2.1, 30]) {
        add(`corpo/${apoio}/${altura}/${comprimento}`, { classe: 'leve', parte: 'garra', pgr: [1, 1, 3] }, { apoio, altura, comprimento });
      }
    }
  }
  return cases;
}
