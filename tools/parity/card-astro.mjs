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
//   couraca  o `title` e o conteúdo do `<dd>` da Couraça (a linha inteira do JSX, executada): de cada
//            criatura e forma (nível e perfil) e de uma grade de níveis × perfis (com os de fora da tabela)
//   tabelasCard  as três linhas de elemento (chave, rótulo e title), as Virtudes (chave, sigla e nome) e o title das Virtudes
//   virtudes     a linha "Comp 3 · Conv 2 · Temp 4 · Brav 5" (o JSX da linha das Virtudes, executado): de cada criatura
//                e forma e de uma grade (ausentes, nulas, chave de fora)
//   aparencia    "N (+M)" da Aparência (o JSX da linha, executado, com o `aparenciaMod` do motor): de cada criatura e
//                forma e de uma grade (negativa, zero, positiva, fora da curva)
//   sentido      o que a linha dos Sentidos escreve depois da descrição (a expressão da classe, executada)
//   poderClasse  o mesmo na linha dos Poderes (`habilidadesEspeciais`)
//   pnMeta   o `pn-meta` da linha do poder natural (a linha inteira do JSX, executada): o uso mais
//            " · resiste X", numa grade de usos × resiste (ausente, nulo, `nenhum`, de fora da tabela)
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

export function buildCardAstroCases({ srcDir, monsters, apMod }) {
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

  // O JSX da fonte, executado: cada `{expr}` filho vira o valor da expressão com a regra do JSX
  // (falso, nulo, indefinido e `true` não escrevem nada; o resto vira texto, e `0` escreve `0`).
  const children = (inner) => {
    const parts = [];
    let i = 0;
    while (i < inner.length) {
      if (inner[i] !== '{') throw new Error(`o JSX tem texto solto fora de { }: ${inner.slice(i, i + 30)}`);
      let depth = 0;
      let j = i;
      for (; j < inner.length; j++) {
        if (inner[j] === '{') depth++;
        else if (inner[j] === '}' && --depth === 0) break;
      }
      if (depth !== 0) throw new Error(`o JSX tem chave sem par: ${inner.slice(i, i + 30)}`);
      parts.push(inner.slice(i + 1, j));
      i = j + 1;
    }
    return parts;
  };
  const jsxText = (v) => (v === false || v === null || v === undefined || v === true ? '' : String(v));
  const noTs = (code) => code.replace(/ as Record<string, string>/g, '');

  const titleMatch = couracaLine.match(/title=\{(.*?)\}><dt>/);
  const ddMatch = couracaLine.match(/<dd>(.*)<\/dd>/);
  if (!titleMatch || !ddMatch) throw new Error('não achei o title e o dd da Couraça na linha da Couraça');
  const couracaTitle = new Function('i', `return (${noTs(titleMatch[1])});`);
  const couracaDd = children(ddMatch[1]).map((e) => new Function('i', `return (${noTs(e)});`));
  const couracaOut = (couraca, perfil) => {
    const i = { combate: { couraca, ...(perfil === undefined ? {} : { perfilCouraca: perfil }) } };
    return { title: couracaTitle(i), texto: couracaDd.map((f) => jsxText(f(i))).join('') };
  };

  const metaMatch = resisteUse.match(/<span class="pn-meta">(.*)<\/span>/);
  if (!metaMatch) throw new Error('não achei o pn-meta na linha do poder natural');
  const metaParts = children(metaMatch[1]).map((e) => new Function('p', 'usosTxt', 'RESISTE', `return (${e});`));
  const pnMeta = (p) => metaParts.map((f) => jsxText(f(p, src.usosTxt, src.RESISTE))).join('');

  // Os trechos do 069: as linhas de elemento, as Virtudes com a Aparência, os Sentidos e os Poderes.
  const elemBlock = take('i.combate.fraquezas?.length || i.combate.resistencias?.length', 22, ')}', 'as três linhas de elemento (Fraqueza, Resiste, Imune)');
  const virtBlock = take('{i.virtudes && (', 12, ')}', 'a Vontade, a Aparência e as Virtudes');
  const sensesLine = take('(i.sentidos || []).length > 0', 1, '</>}', 'os Sentidos');
  const powersLine = take("h.classe === 'sem regra ainda'", 1, '</ul>', 'os Poderes (habilidadesEspeciais) do cartão');

  // O texto misto do JSX: pedaços de texto e `{expr}`, em ordem (chave com par, sem olhar o texto das expressões).
  const mixed = (inner) => {
    const parts = [];
    let i = 0;
    while (i < inner.length) {
      if (inner[i] !== '{') {
        let j = i;
        while (j < inner.length && inner[j] !== '{') j++;
        parts.push({ text: inner.slice(i, j) });
        i = j;
        continue;
      }
      let depth = 0;
      let j = i;
      for (; j < inner.length; j++) {
        if (inner[j] === '{') depth++;
        else if (inner[j] === '}' && --depth === 0) break;
      }
      if (depth !== 0) throw new Error(`o JSX tem chave sem par: ${inner.slice(i, i + 30)}`);
      parts.push({ expr: inner.slice(i + 1, j) });
      i = j + 1;
    }
    return parts;
  };
  const render = (parts, scope) => parts.map((p) => ('text' in p ? p.text : jsxText(new Function(...Object.keys(scope), `return (${p.expr});`)(...Object.values(scope))))).join('');

  const lineRe = /i\.combate\.([a-z]+)\?\.length && \(\s*<span class="el-linha" title="([^"]*)">\s*<span class="el-lbl">([^<]*)<\/span>/g;
  const elementLines = [...elemBlock.matchAll(lineRe)].map((m) => [m[1], m[3], m[2]]);
  if (elementLines.length !== 3) throw new Error(`esperava 3 linhas de elemento, achei ${elementLines.length}`);
  const virtTitle = virtBlock.match(/<div class="tr-virt" title="([^"]*)">/)?.[1];
  const virtInner = virtBlock.match(/<span class="tr-vv">(.*?)<\/span>/)?.[1];
  const virtSpans = virtBlock.match(/<span class="tr-nm">Aparência<\/span><span class="tr-v">(.*?)<small class="tr-mod">(.*?)<\/small><\/span>/);
  if (!virtTitle || !virtInner || !virtSpans) throw new Error('não achei o title, a linha das Virtudes ou a Aparência no bloco das Virtudes');
  const virtParts = mixed(virtInner);
  const virtKeys = virtParts.filter((p) => p.expr).map((p) => p.expr.match(/^i\.virtudes\.(\w+)$/)?.[1]);
  const virtSiglas = virtParts.filter((p) => p.text).map((p) => p.text.replace(/ · /g, '').trim()).filter(Boolean);
  const virtNames = virtTitle.replace(/^Virtudes: /, '').split(' · ');
  if (virtKeys.length !== 4 || virtKeys.includes(undefined) || virtSiglas.length !== 4 || virtNames.length !== 4) throw new Error('as Virtudes não têm quatro chaves, siglas e nomes');
  const virtudesLines = virtKeys.map((k, n) => [k, virtSiglas[n], virtNames[n]]);
  const aparenciaParts = [...mixed(virtSpans[1]), ...mixed(virtSpans[2])];
  const senseExpr = sensesLine.match(/\{x\.descricao\}\{(x\.classe === 'sem regra ainda' \? [^}]*)\}<\/li>/)?.[1];
  const powerExpr = powersLine.match(/\{(h\.classe === 'sem regra ainda' && [^}]*)\}<\/li>/)?.[1];
  if (!senseExpr || !powerExpr) throw new Error('não achei a expressão da classe nos Sentidos ou nos Poderes');
  // O selo: `<> <span class="sem-regra" title="...">sem regra ainda</span></>`. O JSX do trecho vira um objeto
  // `{ selo: { title, texto } }` (o espaço antes do `<span>` é texto do fragmento, e fica de fora do objeto: quem desenha o selo escreve o espaço antes dele); o resto da
  // expressão é JavaScript e roda como está.
  const SEAL = /<> <span class="sem-regra" title="([^"]*)">([^<]*)<\/span><\/>/g;
  const sealed = (expr, what) => {
    const found = [...expr.matchAll(SEAL)];
    if (found.length !== 1) throw new Error(`esperava um selo sem-regra ${what}, achei ${found.length}`);
    const [whole, title, texto] = found[0];
    return expr.replace(whole, `({ selo: { title: ${JSON.stringify(title)}, texto: ${JSON.stringify(texto)} } })`);
  };
  const classOut = (v) => (v !== null && typeof v === 'object' ? v : jsxText(v));
  // O FormaCriatura.astro (as outras formas) escreve a mesma expressão nas duas linhas: se uma delas mudar, o gerador para.
  const formaLines = fs.readFileSync(`${srcDir}/src/components/FormaCriatura.astro`, 'utf8').split('\n');
  for (const [expr, what] of [[senseExpr, 'dos Sentidos'], [powerExpr.replace(/\bh\.classe/g, 'x.classe'), 'dos Poderes']]) {
    const at = formaLines.findIndex((l) => l.includes(`{${expr}}</li>`));
    if (at < 0) throw new Error(`o FormaCriatura.astro não tem a expressão da classe ${what} igual à do BestaCard.astro`);
    places.push({ what: `a classe ${what}, igual no FormaCriatura.astro`, file: 'src/components/FormaCriatura.astro', line: at + 1, anchor: expr, lines: 1 });
  }
  const senseClass = new Function('x', `return (${sealed(senseExpr, 'nos Sentidos')});`);
  const powerClass = new Function('h', `return (${sealed(powerExpr, 'nos Poderes')});`);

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

  // ---- a Couraça: o title e o texto, de cada criatura e forma e de uma grade (casos novos, no fim)
  for (const { id, v } of views) {
    // sem nível o card não tem a linha da Couraça (`couraca > 0`)
    if (typeof v.combate?.couraca !== 'number') continue;
    const perfil = v.combate.perfilCouraca;
    add('couraca', [v.combate.couraca, perfil ?? null], couracaOut(v.combate.couraca, perfil), id);
  }
  for (const nivel of [0, 1, 2, 3, 6, 11, 12, 2.5, 1e21]) {
    for (const perfil of [undefined, null, '', 'rigida', 'couro', 'mole', 'dura', 'Rigida', 'constructor ']) {
      add('couraca', [nivel, perfil === undefined ? null : perfil], couracaOut(nivel, perfil));
    }
  }

  // ---- o pn-meta do poder natural: usos × resiste (casos novos, no fim)
  const usosGrade = [undefined, null, {}, { periodo: 'dia' }, { periodo: 'dia', quantidade: 2 }, { periodo: 'avontade' },
    { periodo: 'passivo' }, { periodo: 'golpe', quantidade: 3 }, { periodo: 'ticks', quantidade: 3, recarga: 'cena' },
    { periodo: 'cena', recarga: '1d6 Ticks' }, { quantidade: 1 }, 0, 'abc'];
  const resisteGrade = [undefined, null, '', 'nenhum', 'esquiva', 'corpo', 'mente', 'outro', 'Esquiva', ' corpo', 0, 5, true];
  for (const usos of usosGrade) for (const resiste of resisteGrade) {
    const p = { tipo: 'natural', nome: 'x' };
    if (usos !== undefined) p.usos = usos;
    if (resiste !== undefined) p.resiste = resiste;
    add('pnMeta', [p], pnMeta(p));
  }
  for (const { id, v } of views) {
    for (const p of v.poderes || []) if (p.tipo === 'natural') add('pnMeta', [p], pnMeta(p), id);
  }

  // ---- o 069: as tabelas e os textos do card fechado (casos novos, no fim)
  add('tabelasCard', [], { ELEMENT_LINES: elementLines, VIRTUES: virtudesLines, VIRTUES_TITLE: virtTitle });
  // as Virtudes: de cada criatura e forma, e uma grade (ausentes, nulas, com a chave de fora, texto e número)
  const virtudes = (v) => render(virtParts, { i: { virtudes: v } });
  for (const { id, v } of views) if (v.virtudes) add('virtudes', [v.virtudes], virtudes(v.virtudes), id);
  const virtudesGrade = [{}, { compaixao: 3 }, { compaixao: null, conviccao: 2, temperanca: 4, valor: 5 }, { bravura: 6 },
    { bravura: 6, valor: 2 }, { compaixao: 1, conviccao: 2, temperanca: 3, valor: 4, extra: 9 }, { compaixao: 0, conviccao: -1, temperanca: 2.5, valor: 1e21 },
    { compaixao: '3', valor: true }, { conviccao: false, temperanca: 'x' }, { valor: 0 }];
  for (const v of virtudesGrade) add('virtudes', [v], virtudes(v));
  // a Aparência: "N (+M)" de cada criatura e forma, e uma grade de níveis dentro e fora da curva
  const aparencia = (n) => render(aparenciaParts, { i: { aparencia: n }, apMod });
  for (const { id, v } of views) if (typeof v.aparencia === 'number') add('aparencia', [v.aparencia], aparencia(v.aparencia), id);
  for (const n of [-5, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 20, 2.5, 0.5, -0.5, 1e21]) add('aparencia', [n], aparencia(n));
  // a classe do Sentido e do Poder: o que a linha escreve depois da descrição
  const senses = (c) => classOut(senseClass(c === null ? {} : { classe: c }));
  const powers = (c) => classOut(powerClass(c === null ? {} : { classe: c }));
  for (const { id, v } of views) for (const x of v.sentidos || []) add('sentido', [x.classe ?? null], classOut(senseClass(x)), id);
  for (const { id, v } of views) for (const x of v.habilidadesEspeciais || []) add('poderClasse', [x.classe ?? null], classOut(powerClass(x)), id);
  for (const c of [null, '', 'sem regra ainda', 'Sem regra ainda', 'sem regra ainda ', 'passiva', ' ', 'a', 0, 5, 2.5, true, false, 'sem regra', 'a (b)']) {
    add('sentido', [c], senses(c));
    add('poderClasse', [c], powers(c));
  }

  return { places, cases, naturals };
}
