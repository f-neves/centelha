// reward.mjs · a conta da bolsa de um trabalho pontual e os textos da Calculadora de Recompensa.
//
// Usado por gen-references.mjs. A conta é `src/lib/recompensa.ts`, EXECUTADA como está (o esbuild a empacota).
// Os textos (o recibo, a linha da bolsa, a estimativa do confronto, a recusa do desafio fora da tabela) são do
// script do componente `src/components/CalculadoraRecompensa.astro` e a tabela "Quanto quem paga consegue
// juntar" é da página `src/pages/recompensa.astro`: cada trecho é CORTADO do arquivo da fonte (a âncora tem de
// ser única e o fim do trecho tem de ser o esperado: se a fonte mudar, o gerador para), passa pelo esbuild (só
// tira os tipos) e é EXECUTADO. O formato dos números (`toLocaleString('pt-BR')`) é o do Node. Nenhuma saída é
// escrita à mão.
//
//   arred, valorDoDesafio, valorDaPericia, desafioDoEncontro, calcularRecompensa   a conta, com a mensagem do erro
//   textos      a linha da bolsa e o recibo (o `itens`) de cada entrada da conta que deu certo
//   estimar     a ajuda de estimar um confronto: o texto e o desafio que o botão "usar" leva
//   semValor    a recusa do desafio fora da tabela
//   ptNumber    `toLocaleString('pt-BR', { minimumFractionDigits, maximumFractionDigits })`
//   juntar      a tabela "Quanto quem paga consegue juntar": cada faixa por cada urgência

import fs from 'node:fs';

const COMPONENT = 'src/components/CalculadoraRecompensa.astro';
const PAGE = 'src/pages/recompensa.astro';

const readLines = (srcDir, file) => fs.readFileSync(`${srcDir}/${file}`, 'utf8').split('\n');

/** Da linha que começa na âncora (única, depois de tirar o recuo) até a primeira que `end` aceita. */
function cutBlock(srcDir, file, anchor, end, what, places) {
  const all = readLines(srcDir, file);
  const hits = all.map((l, i) => (l.trimStart().startsWith(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${file}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  let j = hits[0];
  while (j < all.length && !end(all[j].trim(), j - hits[0])) j++;
  if (j >= all.length) throw new Error(`${file}: não achei o fim de ${what}`);
  places.push({ what, file, line: hits[0] + 1, anchor, lines: j - hits[0] + 1 });
  return all.slice(hits[0], j + 1).join('\n');
}

export async function buildRewardCases({ srcDir, rec, transform, REC, RENDA }) {
  const places = [];
  const cut = (file, anchor, end, what) => cutBlock(srcDir, file, anchor, end, what, places);
  const strip = async (code) => (await transform(code, { loader: 'ts' })).code;
  // um trecho vira o corpo de uma função (o esbuild não aceita `return` solto)
  const fn = async (name, args, body) => (await strip(`function ${name}(${args}) {\n${body}\n}`));

  // ---- os trechos do componente
  const helpers = cut(COMPONENT, 'const ptNum = ', (l) => l.startsWith('const faixa = '), 'os formatadores (ptNum, pc, m, des, faixa)');
  const receipt = cut(COMPONENT, 'const sobra = r.sobra', (l) => l === '];', 'a linha da bolsa e o recibo');
  const estimate = cut(COMPONENT, 'const fora = lidas.find', (l) => l.startsWith('if (temValor(enc.desafio)) { estimado'), 'a estimativa do confronto');
  const refusal = cut(COMPONENT, 'if (desafio != null && !temValor(desafio)) return semBolsa(', (l) => l.startsWith('if (desafio != null'), 'a recusa do desafio fora da tabela');
  const pagePc = cut(PAGE, 'const pc = ', (l) => l.startsWith('const pc = '), 'o formato do preço da página');
  const pageYear = cut(PAGE, 'const anoDe = ', (l) => l.startsWith('const anoDe = '), 'o Livre por ano da faixa');

  const util = new Function(`${await strip(helpers.replace(/^\s*/gm, ''))}\n return { ptNum, pc, m, des, faixa };`)();
  const receiptFn = new Function(`${await fn('receipt', 'r, e, REC, bolsaEl, ptNum, pc, m, des, faixa', `${receipt}\nreturn itens;`)}\n return receipt;`)();
  const estimateFn = new Function(`${await fn('estimate', 'lidas, REC, maxDesafio, temValor, des, ptNum, desafioDoEncontro, estimativaEl, usar', `let estimado = null; const run = () => {\n${estimate}\n}; run(); return { texto: estimativaEl.textContent ?? null, estimado };`)}\n return estimate;`)();
  const refusalFn = new Function(`${await fn('refusal', 'desafio, temValor, maxDesafio, des, semBolsa', refusal)}\n return refusal;`)();
  const pageFn = new Function('RENDA', 'REC', `${await strip(pagePc)}\n${await strip(pageYear)}\n return { pc, anoDe };`);

  const maxDesafio = REC.desafios.at(-1).desafio;
  const temValor = (d) => { try { rec.valorDoDesafio(d, REC); return true; } catch { return false; } };
  const safe = (f) => { try { return { ok: f() }; } catch (e) { return { err: e.message }; } };
  const cases = [];
  const add = (fn_, args, out) => cases.push({ fn: fn_, args, out });

  // ---- a conta
  const arredIn = [0, 0.4, 0.5, 0.6, 1, 1.5, 19.49, 19.5, 19.99, 20, 20.4, 22.5, 22.4, 99, 99.9, 100, 102.4, 102.5, 497, 500, 1234.567, 9999, 50000, 123456.7, 1e9];
  for (const b of REC.arredondamento) if (b.abaixo_de != null) arredIn.push(b.abaixo_de - 0.01, b.abaixo_de, b.abaixo_de + 0.01, b.abaixo_de - b.passo / 2, b.abaixo_de + b.passo / 2);
  for (const x of arredIn) add('arred', [x], safe(() => rec.arred(x, REC.arredondamento)));
  const desafios = [-1, 0, 0.25, 0.5, 1, 1.5, 2, 2.5, 3, 3.5, 4, 4.5, 5, 5.5, 6, 6.5, 7, 7.5, 8, 8.5, 9, 9.5, 10, 12, 1e9];
  for (const d of desafios) add('valorDoDesafio', [d], safe(() => rec.valorDoDesafio(d, REC)));
  const difs = [-1, -0.5, 0];
  for (let d = 0.5; d <= 70; d += 0.5) difs.push(d);
  difs.push(100, 1000);
  for (const d of difs) add('valorDaPericia', [d], safe(() => rec.valorDaPericia(d, REC)));
  // o confronto: combinações de até três linhas
  const qs = [0, 1, 2, 3, 4, 5, 7, 8, 9, 16, 100];
  const ds = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
  const lines = [];
  for (const d of ds) for (const q of qs) lines.push([{ desafio: d, quantidade: q }]);
  for (const a of ds) for (const b of ds) for (const [qa, qb] of [[1, 1], [1, 4], [2, 16], [3, 100], [0, 5]]) lines.push([{ desafio: a, quantidade: qa }, { desafio: b, quantidade: qb }]);
  lines.push([{ desafio: 9, quantidade: 1 }, { desafio: 5, quantidade: 3 }, { desafio: 0, quantidade: 50 }], []);
  for (const l of lines) add('desafioDoEncontro', [l], safe(() => rec.desafioDoEncontro(l, REC)));

  // a bolsa: um fator de cada vez a partir de uma entrada base, e combinações em sequência fixa
  const job0 = REC.trabalhos[0];
  const base = { desafio: 1, dificuldade: null, trabalho: job0.id, tarefa: job0.tarefas[0].id, semanas: 1, viagemDias: 0, risco: REC.riscos[0].id, tom: 'padrao', outro: 1, pessoas: REC.pessoas_padrao, grupo: REC.pessoas_padrao };
  const entries = [base];
  for (const d of [0, 0.5, 2, 3, 3.5, 4, 5, 6.5, 8, 9, 9.5, 10, -1]) entries.push({ ...base, desafio: d });
  for (const d of [0, 4, 5, 7, 10, 12, 15, 17, 20, 25, 27, 33, 40, 45, 60, 100, -2]) entries.push({ ...base, desafio: null, dificuldade: d });
  for (const [c, d] of [[1, 15], [3, 10], [5, 30], [2, 40], [0, 5], [9, 60], [4, 22]]) entries.push({ ...base, desafio: c, dificuldade: d });
  entries.push({ ...base, desafio: null, dificuldade: null });
  for (const t of REC.trabalhos) for (const v of t.tarefas) entries.push({ ...base, desafio: 3, trabalho: t.id, tarefa: v.id });
  for (const r of REC.riscos) entries.push({ ...base, risco: r.id });
  for (const t of REC.tons) entries.push({ ...base, tom: t.id });
  for (const s of [0, 0.5, 1, 1.5, 3.5, 8, 52]) entries.push({ ...base, semanas: s });
  for (const v of [0, 1, 5, 16, 40]) entries.push({ ...base, viagemDias: v });
  for (const o of [0, 0.25, 1, 1.5, 3]) entries.push({ ...base, outro: o });
  for (const p of [1, 2, 4, 7, 12]) entries.push({ ...base, pessoas: p });
  for (const g of [1, 2, 3, 4, 5, 7, 9]) entries.push({ ...base, grupo: g, desafio: 2 });
  entries.push({ ...base, trabalho: 'nao-existe' }, { ...base, tarefa: 'nao-existe' }, { ...base, risco: 'x' }, { ...base, tom: 'y' });
  // sequência fixa de combinações (um congruencial pequeno, sempre a mesma)
  let seed = 20261207;
  const next = (n_) => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return seed % n_; };
  const pick = (list) => list[next(list.length)];
  for (let i = 0; i < 700; i++) {
    const t = pick(REC.trabalhos);
    const kind = next(3);
    entries.push({
      desafio: kind === 1 ? null : pick([0, 0.5, 1, 1.5, 2, 2.5, 3, 3.5, 4, 4.5, 5, 5.5, 6, 7, 8, 9]),
      dificuldade: kind === 0 ? null : pick([0, 3, 5, 6, 8, 10, 12, 14, 15, 17, 20, 22, 25, 28, 30, 35, 41, 45, 50, 60]),
      trabalho: t.id, tarefa: pick(t.tarefas).id, semanas: pick([0, 0.5, 1, 2, 3.5, 6, 1.1, 2.3, 0.7, 4.9]), viagemDias: pick([0, 3, 8, 16, 23, 40]),
      risco: pick(REC.riscos).id, tom: pick(REC.tons).id, outro: pick([0, 0.25, 0.5, 1, 1, 1, 1.2, 2, 0.1, 0.3, 1.1, 1.15, 2.7, 0.07, 3.3]), pessoas: pick([1, 2, 3, 4, 4, 5, 8]), grupo: pick([1, 2, 3, 4, 5, 6, 9]),
    });
  }
  const normalized = (r) => ({
    desafio: r.desafio, dificuldade: r.dificuldade, pericia: r.pericia, valorConfronto: r.valorConfronto, valorPericia: r.valorPericia,
    caminho: r.caminho, valor: r.valor, desafioUsado: r.desafioUsado, provisorio: r.provisorio, semanas: r.semanas,
    trabalho: { id: r.trabalho.id, nome: r.trabalho.nome }, tarefa: r.tarefa, risco: { id: r.risco.id, nome: r.risco.nome, mult: r.risco.mult },
    tom: { id: r.tom.id, nome: r.tom.nome, mult: r.tom.mult }, outro: r.outro, pessoas: r.pessoas, exata: r.exata, bolsa: r.bolsa,
    porPessoa: r.porPessoa, sobra: r.sobra,
  });
  let calculated = 0;
  for (const e of entries) {
    const res = safe(() => normalized(rec.calcularRecompensa(e, REC)));
    add('calcularRecompensa', [e], res);
    if (res.ok) {
      calculated++;
      const r = rec.calcularRecompensa(e, REC);
      const bolsaEl = {};
      const itens = receiptFn(r, e, REC, bolsaEl, util.ptNum, util.pc, util.m, util.des, util.faixa);
      add('textos', [e], { bolsa: bolsaEl.textContent, itens });
    }
  }

  // a ajuda de estimar: as linhas digitadas (null é NaN: o campo vazio)
  const typed = [];
  for (const d of [0, 1, 3, 5, 9]) for (const q of [0, 1, 4, 16]) typed.push([{ desafio: d, quantidade: q }]);
  for (const a of [0, 2, 5, 9]) for (const b of [0, 3, 9]) typed.push([{ desafio: a, quantidade: 1 }, { desafio: b, quantidade: 4 }]);
  typed.push([{ desafio: 2.5, quantidade: 1 }], [{ desafio: -1, quantidade: 1 }], [{ desafio: 10, quantidade: 1 }], [{ desafio: null, quantidade: 1 }],
    [{ desafio: 3, quantidade: null }], [{ desafio: 3, quantidade: 1.6 }], [{ desafio: 3, quantidade: -2 }], [{ desafio: 9, quantidade: 1000 }], [{ desafio: 0, quantidade: 0 }, { desafio: 1, quantidade: 0 }]);
  for (const l of typed) {
    const lidas = l.map((x) => ({ desafio: x.desafio ?? NaN, quantidade: x.quantidade ?? NaN }));
    const est = { textContent: undefined }; const usar = { hidden: true };
    const out = estimateFn(lidas, REC, maxDesafio, temValor, util.des, util.ptNum, rec.desafioDoEncontro, est, usar);
    add('estimar', [l], out);
  }
  for (const d of [10, 9.25, -1, null, 0.3, 123.456, 9.5, 0]) {
    add('semValor', [d], refusalFn(d ?? NaN, temValor, maxDesafio, util.des, (t) => t) ?? null);
  }

  // o formato dos números
  const nums = [0, 0.5, 1, 1.005, 2.5, 3.5, 0.125, 1234.5, 1234.5678, 999999.5, 1e6, 123456789.125, 0.0005, 0.00049, 12, -1234.5, -0.4, 8.8, 4.35, 1.45, 0.1 + 0.2];
  for (const x of nums) for (const [lo, hi] of [[0, 0], [0, 2], [1, 1], [2, 2], [0, 3], [0, 4], [1, 3]]) add('ptNumber', [x, lo, hi], x.toLocaleString('pt-BR', { minimumFractionDigits: lo, maximumFractionDigits: hi }));
  add('ptNumber', [-0, 0, 0], (-0).toLocaleString('pt-BR', { minimumFractionDigits: 0, maximumFractionDigits: 0 }));

  // a tabela "Quanto quem paga consegue juntar"
  const page = pageFn(RENDA, REC);
  const juntar = RENDA.faixas.map((f) => ({ faixa: f.faixa, livreAno: page.pc(page.anoDe(f)), urgencias: REC.urgencias.map((u) => page.pc(page.anoDe(f) * u.mult)) }));
  return { places, cases, juntar, counts: { entradas: entries.length, calculadas: calculated } };
}
