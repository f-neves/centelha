// group-text.mjs · os textos de erro do Grupo da mesa, como o site atual os escreve.
//
// Usado por gen-references.mjs. As páginas do site não rodam daqui: cada trecho que
// traduz a exceção do banco em texto é CORTADO do arquivo da fonte (a partir de uma
// linha de âncora, com o número de linhas certo), conferido (a âncora tem de ser única
// e o trecho tem de terminar como esperado: se a fonte mudar, o gerador para) e
// EXECUTADO com cada mensagem de erro. O texto de cada cenário é, portanto, o que o
// trecho da fonte produz, e não uma cópia escrita à mão.
//
// Cada ponto (`place`) diz a função de vaga ou a escrita do Grupo a que o texto
// pertence, o arquivo e a linha da fonte. Cada cenário (`case`) é a mensagem
// (`error.message` do `postgrest-js`) e o texto que cada ponto devolve para ela.

import fs from 'node:fs';

const GRUPO = 'src/pages/mesa/grupo.astro';
const REVELACAO = 'src/lib/mesa-revelacao.ts';
const CORE = 'src/lib/mesa-core.ts';

/** A linha (1 a N) da âncora e as `count` linhas do trecho, juntas por `\n`. */
function cut(srcDir, rel, anchor, count, mustEndWith) {
  const lines = fs.readFileSync(`${srcDir}/${rel}`, 'utf8').split('\n');
  const hits = lines.map((l, i) => (l.includes(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${rel}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  const first = hits[0];
  const code = lines.slice(first, first + count).join('\n');
  if (!code.trimEnd().endsWith(mustEndWith)) {
    throw new Error(`${rel}:${first + 1}: o trecho não termina em ${mustEndWith}, a fonte mudou:\n${code}`);
  }
  return { code, line: first + 1 };
}

/** As exceções do banco e as mensagens do PostgREST que as telas veem, e formas de borda. */
const MESSAGES = [
  '', ' ', 'nao permitido', 'nao autenticado', 'essa pessoa nao esta na mesa', 'essa ficha nao e uma vaga',
  'nao consegui gerar um codigo', 'codigo invalido ou ficha ja assumida', 'entre na mesa antes de assumir a ficha',
  'CODIGO INVALIDO', 'JA ASSUMIDA', 'ENTRE NA MESA', 'Codigo Invalido',
  'JWT expired', 'TypeError: Failed to fetch', '<html>erro</html>', 'Erro: algo',
  'invalid input syntax for type uuid: "x"', 'permission denied for function aprovar_ficha',
  'new row violates row-level security policy for table "mesas"',
  'Could not find the function public.reivindicar_ficha(p_codigo) in the schema cache',
  'Could not find the function public.criar_vaga(p_conceito, p_mesa, p_nome, p_vaga) in the schema cache',
  'function public.criar_vaga(uuid, text, text, text) does not exist', 'FUNCTION', 'Function',
  'REIVINDICAR_FICHA', 'criar_vaga', 'Criar_Vaga', 'erro em reivindicar_ficha',
  "Could not find the 'gravar_lances' column of 'mesas' in the schema cache", 'column mesas.gravar_lances does not exist',
  "Could not find the 'xp_inicial' column of 'mesas' in the schema cache", 'column mesas.xp_inicial does not exist',
  "Could not find the 'revelar' column of 'mesas' in the schema cache", 'column mesas.revelar does not exist',
  'relation "public.nada" does not exist', 'schema cache', 'combate_visao', 'GRUPO_FISICO', 'visivel_jogadores',
  'invalid input syntax for type integer: "1.5"', 'value "2147483648" is out of range for type integer',
  // a que o JavaScript corta com `m.replace(/^.*?:\s*/, '')`
  'a: b', 'a:b', ': b', ':', 'a:', 'a:   \t b', 'a:\u00a0b', 'a:\n b', 'a\nb: c', 'a\rb: c', 'a\u2028b: c', 'a\u2029b: c',
  'a: b: c', 'ç: é', 'x\n', '\n', 'Erro: x: y', 'K', '\u212a', 'ſ', 'ÇODIGO INVALIDO', 'função',
];

export function buildGroupTextCases(srcDir) {
  const places = [];
  const run = [];
  const add = (fn, rel, anchor, count, mustEndWith, build) => {
    const { code, line } = cut(srcDir, rel, anchor, count, mustEndWith);
    places.push({ function: fn, file: rel, line, anchor, lines: count });
    run.push({ fn, call: build(code) });
  };

  // `uiErro` devolve o texto, para o trecho poder ser executado.
  const ui = (t) => t;
  // as escritas das colunas das migrações (mesa/grupo.astro:227, 239; mesa-revelacao.ts:164)
  add('record_strikes', GRUPO, 'return uiErro(/gravar_lances/i.test(error.message)', 3, "error.message);",
    (code) => new Function('error', 'uiErro', code).bind(null));
  add('starting_xp', GRUPO, 'if (error) return uiErro(/xp_inicial/i.test(error.message)', 3, "error.message);",
    (code) => new Function('error', 'uiErro', code));
  add('create_slot', GRUPO, 'return uiErro(/criar_vaga|function/i.test(error.message)', 3, "error.message);",
    (code) => new Function('error', 'uiErro', code));
  // reivindicar_ficha (mesa/grupo.astro:632-637): o trecho escreve no elemento do diálogo
  add('claim_sheet', GRUPO, "const m = error.message || '';", 6, "m.replace(/^.*?:\\s*/, '');",
    (code) => new Function('error', 'el', `${code}\nreturn e.textContent;`));
  // a exclusão da ficha que a policy escondeu (mesa/grupo.astro:424): o texto fixo
  add('delete_character_refused', GRUPO, 'if (!data?.length) return uiErro(', 4, ');',
    (code) => new Function('data', 'uiErro', code));
  // revelar (mesa-revelacao.ts:164), com o `semMigracao14` da mesa-core.ts:691
  const mig14 = cut(srcDir, CORE, 'export const semMigracao14 = (e: any) =>', 2, ".test(e.message || '');");
  places.push({ function: 'set_reveal.predicate', file: CORE, line: mig14.line, anchor: 'export const semMigracao14', lines: 2 });
  const semMigracao14 = new Function(`${mig14.code.replace('export const', 'const').replace('(e: any)', '(e)')}\nreturn semMigracao14;`)();
  add('set_reveal', REVELACAO, 'return uiErro(semMigracao14(error)', 3, "error.message);",
    (code) => new Function('error', 'uiErro', 'semMigracao14', code));

  const cases = [];
  for (const message of MESSAGES) {
    const error = { message };
    const texts = {};
    for (const { fn, call } of run) {
      if (fn === 'record_strikes' || fn === 'starting_xp' || fn === 'create_slot') texts[fn] = call(error, ui);
      else if (fn === 'claim_sheet') texts[fn] = call(error, () => ({}));
      else if (fn === 'set_reveal') texts[fn] = call(error, ui, semMigracao14);
      // o texto fixo não depende da mensagem; vai só no primeiro cenário
    }
    cases.push({ message, texts });
  }
  const fixed = run.find((r) => r.fn === 'delete_character_refused').call([], ui);
  return { places, cases, fixed: { delete_character_refused: fixed } };
}
