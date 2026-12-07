// card-text.mjs · os textos e a ordem do card do bestiário na referência de
// paridade (src/lib/besta-card.ts).
//
// Usado por gen-references.mjs. Cada caso é { fn, args, out }; `null` num
// argumento é o `undefined` do TypeScript (onde o texto diz).
//
//   tabelas             as tabelas exportadas (ELEM, ATR, LOCO, SEM_LOCOMOCAO,
//                       HABILIDADES_SO_DE_CRIATURA, BASE_NOTA)
//   elem                `ELEM[k] ?? k`
//   locoDe              a locomoção de cada card do monsters.json (e de cada
//                       forma) e de formas de borda; out = { lista, textos }
//   habilidadesDeTreino as Habilidades de treino de cada card (e forma) com os
//                       nomes do catálogo, e de borda (nomes sem acento, em
//                       empate, vazios, ids de fora); out inclui o treinoTxt
//   fmtPool, fmtDano    o pool e o dano de cada ataque dos cards, e textos de borda
//   justTxt             a Justificativa de cada ataque, e de borda
//   baseTxt             o `base` de cada poder natural, e de borda
//   linhaPVTxt          a nota da linha de PV: a zona de cada card com corpo
//                       (como o card a monta), uma grade de massas em volta de
//                       cada zona e massas de borda do `massaTxt`
//
// Os cards são os do content/data/monsters.json (as 333 criaturas e as 20
// formas): `i` do BestaCard.astro e `f.criatura` do FormaCriatura.astro.

export function buildCardTextCases({ card, motor, monsters, skillNames, artNames, regras }) {
  const cases = [];
  const add = (fn, args, out) => cases.push({ fn, args, out: out === undefined ? null : out });
  const und = (a) => (a === null ? undefined : a);

  const views = [];
  for (const m of monsters) {
    views.push(m);
    for (const f of m.formas || []) if (f.criatura) views.push(f.criatura);
  }

  add('tabelas', [], {
    ELEM: card.ELEM, ATR: card.ATR, LOCO: card.LOCO, SEM_LOCOMOCAO: card.SEM_LOCOMOCAO,
    HABILIDADES_SO_DE_CRIATURA: card.HABILIDADES_SO_DE_CRIATURA, BASE_NOTA: card.BASE_NOTA,
  });

  // ---- elem
  const elemKeys = new Set([...Object.keys(card.ELEM), '', 'Fogo', 'xyz', 'fenomeno', 'perfurante', 'Água', 'fogo ']);
  for (const v of views) for (const k of ['fraquezas', 'resistencias', 'imunidades']) for (const x of v.combate?.[k] || []) elemKeys.add(x);
  for (const k of elemKeys) add('elem', [k], card.ELEM[k] ?? k);

  // ---- locoDe e locoTxt
  const loco = (x) => {
    const lista = card.locoDe(x).map((m) => ({ nome: m.nome, k: m.k, v: m.v ?? null }));
    return { lista, textos: card.locoDe(x).map((m) => card.locoTxt(m)) };
  };
  const locos = views.map((v) => v.locomocao ?? null);
  const extraLoco = [
    null, {}, { terra: 0 }, { terra: null }, { voo: null }, { voo: 12, natacao: 4.5 }, { jato: '9' }, { jato: true },
    { terra: 5, escalada: 0, escavacao: 1e21 }, { terra: 0.1 + 0.2 }, { natacao: -1, voo: 1e-7 }, { escalada: null, escavacao: null, jato: null },
    { terra: 3, voo: 4, natacao: 5, escalada: 6, escavacao: 7, jato: 8 }, { jato: 1, escavacao: 2, escalada: 3 },
    { desconhecido: 4 }, 7, 'abc', [], false, 0, '',
  ];
  for (const l of [...locos, ...extraLoco]) add('locoDe', [{ locomocao: l }], loco(l === null ? {} : { locomocao: l }));

  // ---- habilidadesDeTreino e treinoTxt
  const treino = (x, nomes) => {
    const t = card.habilidadesDeTreino(x, nomes);
    return { ...t, txtPrimarias: card.treinoTxt(t.primarias), txtSecundarias: card.treinoTxt(t.secundarias) };
  };
  for (const v of views) {
    const x = { habilidades: v.habilidades ?? null, habilidadesSec: v.habilidadesSec ?? null };
    add('habilidadesDeTreino', [x, null], treino(x, skillNames));
  }
  const nomesBorda = { a: 'Água', b: 'agua', c: 'Ágata', d: 'Zebra', e: 'água', f: '', g: 'Ação', h: 'Acao', i: 'Aço', j: 'Ça', k: 'Ca', l: 'Cb' };
  const extraTreino = [
    [{}, nomesBorda], [{ habilidades: {} }, nomesBorda], [{ habilidades: null, habilidadesSec: null }, nomesBorda],
    [{ habilidades: { a: 1, b: 2, c: 3, d: 4, e: 5, f: 6 } }, nomesBorda],
    [{ habilidades: { e: 5, d: 4, c: 3, b: 2, a: 1 } }, nomesBorda],
    [{ habilidades: { g: 1, h: 2, i: 3, j: 4, k: 5, l: 6 }, habilidadesSec: { l: 0, k: 0 } }, nomesBorda],
    [{ habilidades: { musculatura: 3, corrida: 2, voo: 4, disparo: 1 } }, {}],
    [{ habilidades: { musculatura: 3, corrida: 2, voo: 4, disparo: 1 } }, { voo: 'Aeronáutica', corrida: 'Atletismo' }],
    [{ habilidades: { desconhecida: 2, outra: 0, zzz: -1, abc: 2.5 } }, nomesBorda],
    [{ habilidades: { x: 0 }, habilidadesSec: { y: 1.5, z: 1e21 } }, {}],
    [{ habilidades: 7 }, nomesBorda], [{ habilidadesSec: [] }, nomesBorda],
  ];
  for (const [x, nomes] of extraTreino) add('habilidadesDeTreino', [x, nomes], treino(x, nomes));

  // ---- fmtPool e fmtDano
  const pools = new Set(['', '7d6+2 +8', '7d6+2', '1d6+', '12d6+3d6+1', 'd6+', '1d6 +2', '1d6++2', '2D6+1', '10d6+', '2d6 +3',
    'a1d6+b2d6+', '1d7+2', '3d12+4', '1dx+1', '2d+3', '1d', '2dd6+', '12d7+6d6+1', '+1d6+', '1d6+2d6+3', '0d6+1', '99d6+99', '1d66+', '1d6 +', '1d6\n+', 'x1d6+', '1d6+1d6+1d6+', '3d6+2 +2']);
  const danos = new Set(['', 'impacto', 'corte', 'perfurante', 'impacto/corte', 'corte e impacto', 'impactos', 'cortes', 'subcorte',
    'corte_', 'corte2', '2corte', 'perfurante fogo', 'fenomeno', 'dano fenomeno', 'fenomeno sagrado', 'Fogo', 'fogo', 'FOGO', '3 fogo',
    '3fogo', '3-fogo', 'ácido', 'acido', 'a_cido', 'x fogo.', 'fogo ', ' fogo', 'perfuracao', 'prata', 'sol', 'corte (C)', 'impacto fogo',
    '(impacto)', 'perfurante,corte', 'impacto-corte', 'impacto impacto', 'corte corte fenomeno', 'fenomenos', 'afenomeno', 'fenomenoo',
    '1d6 +3 (C)', '2d6 +2 (acido)', '1d6 corte', '1d6 +2 corte gelo', '1d6 +2 impacto fenomeno', 'Corte', 'IMPACTO', 'corte\nfogo',
    'cortefogo', 'corte fogo\n', 'fogo\n', 'sombra', 'agua', 'raio', 'vento', 'terra', 'luz', 'sagrado', 'profano', 'gelo']);
  for (const v of views) {
    for (const a of v.combate?.ataques || []) {
      if (typeof a.pool === 'string') pools.add(a.pool);
      if (typeof a.dano === 'string') danos.add(a.dano);
    }
  }
  for (const p of pools) add('fmtPool', [p], card.fmtPool(p));
  for (const d of danos) add('fmtDano', [d], card.fmtDano(d));

  // ---- justTxt
  const justs = new Set(['', 'sem crase', 'com `crase` no meio', '`', '``', '`a`b`', 'acento: ação `x`']);
  for (const v of views) for (const t of Object.values(v.justificativaDosAtaques || {})) justs.add(t);
  for (const t of justs) add('justTxt', [t], card.justTxt(t));
  add('justTxt', [null], card.justTxt(undefined));

  // ---- baseTxt
  const bases = [];
  for (const v of views) for (const h of v.habilidadesEspeciais || []) if (h.base) bases.push(h.base);
  const arts = Object.keys(artNames);
  bases.push(
    { arte: arts[0], nivel: 0 }, { arte: arts[1], nivel: 2.5 }, { arte: 'inexistente', nivel: 3 }, { arte: arts[2], nivel: -1 },
    { arte: arts[0], nivel: 1e21 }, { arte: '', nivel: 1 },
  );
  for (const b of bases) add('baseTxt', [b, artNames], card.baseTxt(b, artNames));
  add('baseTxt', [null, artNames], card.baseTxt(undefined, artNames));
  add('baseTxt', [{ arte: 'fogo', nivel: 2 }, {}], card.baseTxt({ arte: 'fogo', nivel: 2 }, {}));

  // ---- linhaPVTxt
  const motivos = [null, '', 'o corpo é pesado', 'critério da ficha: ossos de ave'];
  const linhaPV = (z, pv, motivo) => card.linhaPVTxt(z, pv, und(motivo));
  let n = 0;
  for (const v of views) {
    if (!v.corpo || v.enxame) continue;
    const kg = motor.massaDaConta(v.corpo);
    const z = motor.linhaPVNaZona(kg, v.atributos?.vigor ?? 0, v.corpo.linhaPV) ?? null;
    add('linhaPVTxt', [z, v.combate.pv, v.corpo.linhaPVMotivo ?? null], linhaPV(und(z), v.combate.pv, v.corpo.linhaPVMotivo ?? undefined));
    n++;
  }
  if (n < 30) throw new Error('poucos cards com a zona de transição');
  add('linhaPVTxt', [null, 40, null], linhaPV(undefined, 40, undefined));
  for (const row of regras.derivados.pv.massa.conta) {
    if (!row.zonaKg) continue;
    const [a, b] = row.zonaKg;
    for (const kg of [a, (a + b) / 2, b]) {
      for (const vigor of [0, 3, 7]) {
        for (const linha of ['acima', 'abaixo']) {
          const z = motor.linhaPVNaZona(kg, vigor, linha);
          if (!z) continue;
          for (const pv of [10, 37, 100.5]) {
            for (const motivo of motivos) add('linhaPVTxt', [z, pv, motivo], linhaPV(z, pv, motivo));
          }
        }
      }
    }
  }
  // as massas do `massaTxt`: g, kg e t, os meios exatos do toFixed, o arredondamento para cima
  const massas = [0, 0.0004, 0.0005, 0.5, 0.9996, 0.9999, 1, 1.005, 1.125, 1.5, 12.375, 99.995, 999.99, 999.995, 1000, 1000.125,
    1000.5, 1234.5678, 2125, 2500, 12500, 123456.789, 1e9, -3, 0.0015, 0.0025, 1.0049999, 7.045, 8.125, 64.625];
  for (const a of massas) {
    for (const b of [1, 1500.25, 5000]) {
      const z = { zonaKg: [a, b], linha: 'acima', pvAcima: 30, pvAbaixo: 22 };
      add('linhaPVTxt', [z, 25, null], linhaPV(z, 25, undefined));
      const z2 = { zonaKg: [b, a], linha: 'abaixo', pvAcima: 30.5, pvAbaixo: 22 };
      add('linhaPVTxt', [z2, 25, 'porque'], linhaPV(z2, 25, 'porque'));
    }
  }
  return cases;
}
