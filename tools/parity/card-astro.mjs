// card-astro.mjs · os textos que o BestaCard.astro escreve sozinho (não moram em
// src/lib/besta-card.ts): a Ameaça em losangos, o uso do poder natural por extenso, o
// "resiste" e o perfil da Couraça.
//
// Usado por gen-references.mjs. Cada trecho é CORTADO do arquivo da fonte (a âncora tem de
// ser única e o fim do trecho tem de ser o esperado: se a fonte mudar, o gerador para) e
// EXECUTADO, como o armor-name-order.mjs faz. Nenhuma saída é escrita à mão.
//
//   tabelas  PERIODO, RESISTE e o perfil da Couraça, como os trechos os definem
//   stars    a Ameaça de cada criatura e forma (e as de borda); out = o texto
//   usos     o `usosTxt` de cada poder natural dos cards (o dado de hoje não traz nenhum) e de
//            uma grade de usos: período × quantidade × recarga, e valores que não são objeto
//   resiste  `RESISTE[k] ?? k` (a expressão do card na linha do poder natural)
//   perfil   o perfil da Couraça de cada card (e de borda); out = o texto, ou null (undefined)
//
// Os cards são os do content/data/monsters.json: `i` do BestaCard.astro e `f.criatura` do
// FormaCriatura.astro.

import fs from 'node:fs';

const FILE = 'src/components/BestaCard.astro';

function cut(srcDir, anchor, count, mustEndWith) {
  const lines = fs.readFileSync(`${srcDir}/${FILE}`, 'utf8').split('\n');
  const hits = lines.map((l, i) => (l.includes(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${FILE}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  const code = lines.slice(hits[0], hits[0] + count).join('\n');
  if (!code.trimEnd().endsWith(mustEndWith)) {
    throw new Error(`${FILE}:${hits[0] + 1}: o trecho não termina em ${mustEndWith}, a fonte mudou:\n${code}`);
  }
  return { code, line: hits[0] + 1 };
}

export function buildCardAstroCases({ srcDir, monsters }) {
  const places = [];
  const take = (anchor, count, end, what) => {
    const { code, line } = cut(srcDir, anchor, count, end);
    places.push({ what, file: FILE, line, anchor, lines: count });
    return code;
  };
  const starsCode = take('const stars = (n: number) =>', 1, "repeat(6 - n);", 'a Ameaça em losangos (stars)');
  const usosCode = take('const PERIODO: Record<string, string> = {', 9, '};', 'o período e o uso do poder natural (PERIODO e usosTxt)');
  const resisteCode = take('const RESISTE: Record<string, string> =', 1, '};', 'contra o que o poder natural resiste (RESISTE)');
  const resisteUse = take('RESISTE[p.resiste] ?? p.resiste', 1, '</span>', 'o uso do RESISTE na linha do poder natural');
  if (!resisteUse.includes('p.resiste && p.resiste !== \'nenhum\'')) throw new Error('a linha do poder natural mudou');
  const couracaLine = take('i.combate.couraca > 0 &&', 1, '</div>}', 'a Couraça e o perfil da cobertura');
  const perfilLiteral = couracaLine.match(/\(\{ ([^}]*) \} as Record<string, string>\)\[i\.combate\.perfilCouraca\]/);
  if (!perfilLiteral) throw new Error('não achei o perfil da Couraça na linha da Couraça');

  const strip = (code) => code.replace(/: Record<string, string>/g, '').replace(/\(n: number\)/g, '(n)').replace(/\(u: any\)/g, '(u)');
  const src = new Function(`${strip(starsCode)}\n${strip(usosCode)}\n${strip(resisteCode)}\nreturn { stars, PERIODO, usosTxt, RESISTE };`)();
  const PERFIL = new Function(`return ({ ${perfilLiteral[1]} });`)();
  const resiste = (k) => src.RESISTE[k] ?? k;

  const cases = [];
  const add = (fn, args, out, id) => cases.push({ fn, ...(id ? { id } : {}), args, out: out === undefined ? null : out });

  const views = [];
  for (const m of monsters) {
    views.push({ id: m.id, v: m });
    for (const f of m.formas || []) if (f.criatura) views.push({ id: `${m.id}/${f.id}`, v: f.criatura });
  }

  add('tabelas', [], { PERIODO: src.PERIODO, RESISTE: src.RESISTE, PERFIL });

  // ---- stars
  for (const { id, v } of views) add('stars', [v.ameaca], src.stars(v.ameaca), id);
  for (const n of [0, 1, 2, 3, 4, 5, 6]) add('stars', [n], src.stars(n));

  // ---- perfil da Couraça
  for (const { id, v } of views) {
    const k = v.combate?.perfilCouraca ?? null;
    add('perfil', [k], k ? PERFIL[k] : null, id);
  }
  for (const k of ['rigida', 'couro', 'mole', '', 'dura', 'Rigida', 'rígida', 'couraça', ' couro']) add('perfil', [k], PERFIL[k]);

  // ---- resiste e usos de cada poder natural dos cards
  let naturals = 0;
  for (const { id, v } of views) {
    for (const p of v.poderes || []) {
      if (p.tipo !== 'natural') continue;
      naturals++;
      add('usos', [p.usos ?? null], src.usosTxt(p.usos), id);
      if (p.resiste) add('resiste', [p.resiste], resiste(p.resiste), id);
    }
  }
  for (const k of [...Object.keys(src.RESISTE), '', 'Esquiva', 'nenhuma', 'outro', 'corpo e mente', ' corpo']) add('resiste', [k], resiste(k));

  // ---- a grade de usos: período × quantidade × recarga (ausente é a chave fora do objeto)
  const ABSENT = Symbol('ausente');
  const periodos = [...Object.keys(src.PERIODO), ABSENT, null, '', 'xyz', 'Avontade', 'AVONTADE', ' dia', 'à vontade', 5, 0, true, 'passivo '];
  const quantidades = [ABSENT, null, 0, 1, 2, 3.5, '', '2', 'x', true, false, 1e21, -1, 0.1 + 0.2, 1e-7];
  const recargas = [ABSENT, '', null, 'cena', '1d6 Ticks', 0, 3, true, 'à vontade'];
  const make = (periodo, quantidade, recarga) => {
    const u = {};
    if (periodo !== ABSENT) u.periodo = periodo;
    if (quantidade !== ABSENT) u.quantidade = quantidade;
    if (recarga !== ABSENT) u.recarga = recarga;
    return u;
  };
  for (const p of periodos) for (const q of quantidades) for (const r of recargas) {
    const u = make(p, q, r);
    add('usos', [u], src.usosTxt(u));
  }
  for (const u of [null, 0, '', false, 'abc', 5, true, [], {}, [1], { quantidade: 2 }, { recarga: 'x' }, { periodo: 'dia', extra: 1 }]) {
    add('usos', [u], src.usosTxt(u));
  }
  add('usos', [null], src.usosTxt(undefined));

  return { places, cases, naturals };
}
