// table-creatures.mjs · o "Adicionar à Mesa" do bestiário (src/pages/bestiario.astro, `abrirMesas`), na
// referência de paridade: o que o `postgrest-js` do site atual manda em cada chamada da janela, a
// regra "duplicado ou único é aceito", os textos e a ordem das mesas.
//
// Usado por gen-references.mjs. Nada daqui é escrito à mão em cima da fonte:
// - os **pedidos** saem do `@supabase/postgrest-js` da fonte, rodando de verdade (como em postgrest-write.mjs),
//   com a cadeia de métodos que o `bestiario.astro` usa (o gerador confere que cada trecho ainda está lá);
// - a regra do **duplicado** e os **textos** são CORTADOS do arquivo da fonte (a partir de uma âncora, com o
//   número de linhas certo, conferido o fim do trecho) e EXECUTADOS com `uiAviso`, `uiConfirmar` e `uiErro`
//   trocados por funções que guardam o que receberam;
// - a **ordem** é a linha do `sort` cortada e executada sobre listas de nomes.

import fs from 'node:fs';
import { WRITE_ANON, WRITE_TOKEN, WRITE_URL } from './postgrest-write.mjs';

const FILE = 'src/pages/bestiario.astro';
const UID = '00000000-0000-4000-8000-000000000001';
const M1 = '00000000-0000-4000-8000-0000000000a1';
const M2 = '00000000-0000-4000-8000-0000000000a2';
const M3 = '00000000-0000-4000-8000-0000000000a3';

const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;

function lines(srcDir) {
  return fs.readFileSync(`${srcDir}/${FILE}`, 'utf8').split('\n');
}

/** O trecho que começa na linha da âncora (única), com `count` linhas, conferido o fim. */
function cut(all, anchor, count, mustEndWith) {
  const hits = all.map((l, i) => (l.includes(anchor) ? i : -1)).filter((i) => i >= 0);
  if (hits.length !== 1) throw new Error(`${FILE}: a âncora "${anchor}" aparece ${hits.length} vezes (esperava 1)`);
  const first = hits[0];
  const code = all.slice(first, first + count).join('\n');
  if (!code.trimEnd().endsWith(mustEndWith)) throw new Error(`${FILE}:${first + 1}: o trecho não termina em ${mustEndWith}, a fonte mudou:\n${code}`);
  return { code, line: first + 1 };
}

async function run(PostgrestClient, call, responses) {
  let request = null;
  const queue = [...responses];
  const fetcher = async (url, init) => {
    request = {
      method: init.method,
      url,
      headers: Object.entries(init.headers).map(([k, v]) => [k.toLowerCase(), v]).sort((a, b) => (a[0] < b[0] ? -1 : 1)),
      body: init.body ?? null,
    };
    const r = queue.shift() ?? { status: 200, json: [] };
    if (r.network) throw new TypeError('Failed to fetch');
    const body = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : body, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
  };
  const sb = new PostgrestClient(WRITE_URL, { headers: { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` }, fetch: fetcher });
  const { kind, creature, tables, user } = call;
  let q;
  // as quatro chamadas, como estão em bestiario.astro (conferidas por `guards`)
  if (kind === 'add') q = sb.from('mesa_criaturas').insert(tables.map((id) => ({ mesa_id: id, monstro_id: creature })));
  else if (kind === 'remove') q = sb.from('mesa_criaturas').delete().eq('monstro_id', creature).in('mesa_id', tables);
  else if (kind === 'masters') q = sb.from('mesa_membros').select('papel, mesa:mesas(id, nome)').eq('user_id', user).eq('papel', 'mestre');
  else q = sb.from('mesa_criaturas').select('mesa_id').eq('monstro_id', creature).in('mesa_id', tables);
  const res = await q;
  const e = res.error;
  const error = e === null || e === undefined ? null : {
    transport: res.status === 0,
    message: res.status === 0 ? '' : (e && typeof e === 'object' && typeof e.message === 'string' ? e.message : ''),
    code: res.status !== 0 && e && typeof e === 'object' && typeof e.code === 'string' ? e.code : null,
  };
  return { request, result: { data: res.data === undefined ? null : res.data, status: res.status, error } };
}

const ok = (status, json) => ({ status, json });
const empty = (status = 204) => ({ status, text: '' });
const pg = (status, code, message) => ({ status, json: { code, details: null, hint: null, message } });

/** Nomes de mesa para a ordem: maiúscula, acento, número, espaço, pontuação. */
const NAME_LISTS = [
  ['Mesa do Norte', 'campanha do Sul', 'Álamo', 'alamo', 'Zeta', 'mesa 10', 'mesa 2', 'Mesa 2', 'Ação', 'acao', 'Ética', 'Éter', 'ábaco', 'Abaco'],
  ['ç', 'c', 'd', 'Ç', 'C', 'D', 'cá', 'ca', 'Cá', 'Ca'],
  ['1', '10', '2', '20', '3', 'a', 'A', 'b', 'B', '9 mesas', '10 mesas', 'Mesa 1', 'Mesa 11', 'Mesa 9'],
  ['', ' x', 'x y', 'x-y', 'x_y', 'xy', 'X y', 'x  y', 'x.y'],
  ['Olá', 'ola', 'Ola', 'olá', 'OLÁ', 'ÓLEO', 'oleo', 'Oleo', 'óleo'],
  ['Mesa A', 'Mesa a', 'mesa A', 'mesa a', 'MESA A', 'Mesa  A', 'MesaA'],
  ['Zé', 'ze', 'Ze', 'zé', 'ZÉ', 'Zeca', 'zeca', 'Zeta'],
  ['É', 'e', 'E', 'é', 'Ê', 'ê', 'è', 'Ë', 'ë'],
];

function permutations(list) {
  // a lista como está, ao contrário e embaralhada por um passo fixo: o resultado não pode depender da entrada
  const out = [list, [...list].reverse()];
  const n = list.length;
  const step = [...list].map((_, i) => list[(i * 5 + 3) % n]);
  if (new Set(step).size === n) out.push(step);
  return out;
}

export async function buildTableCreatureCases({ srcDir, postgrest }) {
  const { PostgrestClient } = postgrest;
  const all = lines(srcDir);
  const text = all.join('\n');

  // as chamadas continuam como o gerador as monta
  const guards = [
    ".from('mesa_membros')", ".select('papel, mesa:mesas(id, nome)').eq('user_id', user.id).eq('papel', 'mestre')",
    ".from('mesa_criaturas')", ".select('mesa_id').eq('monstro_id', monstroId).in('mesa_id', mesas.map((m: any) => m.id))",
    ".insert(entra.map((id) => ({ mesa_id: id, monstro_id: monstroId })))",
    ".delete().eq('monstro_id', monstroId).in('mesa_id', sai)",
  ];
  for (const g of guards) if (!text.includes(g)) throw new Error(`${FILE}: a chamada mudou, não achei: ${g}`);

  const cases = [];
  const add = async (name, call, responses) => cases.push({ name, call, responses, out: await run(PostgrestClient, call, responses) });

  const ids = (n) => [M1, M2, M3].slice(0, n);
  const rls = pg(403, '42501', 'new row violates row-level security policy for table "mesa_criaturas"');
  const dup = pg(409, '23505', 'duplicate key value violates unique constraint "mesa_criaturas_mesa_id_monstro_id_key"');
  const jwt = pg(401, 'PGRST301', 'JWT expired');
  const down = { status: 500, text: '<html>erro</html>' };
  const writeReplies = { 'ok': empty(201), 'duplicado': dup, 'recusado': rls, 'jwt-vencido': jwt, 'servidor-500': down, 'rede': { network: true } };
  for (const [creature, label] of [['goblin', ''], ['c"x,y (z)', '-aspas']]) {
    for (const n of [1, 2, 3]) {
      for (const [rn, r] of Object.entries(writeReplies)) {
        if (label && rn !== 'ok') continue;
        await add(`adicionar:${n}${label}:${rn}`, { kind: 'add', creature, tables: ids(n) }, [r]);
      }
      for (const [rn, r] of Object.entries({ ...writeReplies, 'ok': empty(204), 'duplicado': pg(409, '23505', 'duplicate key') })) {
        if (label && rn !== 'ok') continue;
        await add(`tirar:${n}${label}:${rn}`, { kind: 'remove', creature, tables: ids(n) }, [r]);
      }
    }
  }
  // ids com vírgula, parêntese, aspas e espaço no `in`
  await add('tirar:ids-com-sinais', { kind: 'remove', creature: 'goblin', tables: ['a,b', 'c(d)', 'e"f', 'g h', 'i\\j', '1', ''] }, [empty(204)]);
  await add('adicionar:ids-com-sinais', { kind: 'add', creature: 'goblin', tables: ['a,b', 'c(d)', 'e"f', 'g h'] }, [empty(201)]);
  // as leituras
  const mestre = { papel: 'mestre', mesa: { id: M1, nome: 'Mesa do Norte' } };
  await add('mesas-do-mestre:ok', { kind: 'masters', user: UID }, [ok(200, [mestre, { papel: 'mestre', mesa: { id: M2, nome: 'Campanha do Sul' } }])]);
  await add('mesas-do-mestre:nenhuma', { kind: 'masters', user: UID }, [ok(200, [])]);
  await add('mesas-do-mestre:jwt-vencido', { kind: 'masters', user: UID }, [jwt]);
  // Sem o caso de rede nas leituras: o `postgrest-js` repete a leitura (GET) que falha na rede ou volta 503 ou 520 (até
  // quatro pedidos, uns 7 s de espera) e o cliente Rust não repete; é uma diferença do cliente, registrada no relatório.
  for (const n of [1, 2, 3]) await add(`ja-tem:${n}`, { kind: 'has', creature: 'goblin', tables: ids(n) }, [ok(200, [{ mesa_id: M1 }])]);
  await add('ja-tem:ids-com-sinais', { kind: 'has', creature: 'c"x,y (z)', tables: ['a,b', 'c(d)', 'e"f'] }, [ok(200, [])]);
  await add('ja-tem:jwt-vencido', { kind: 'has', creature: 'goblin', tables: ids(2) }, [jwt]);

  // a regra do duplicado, cortada da fonte
  const dupCut = cut(all, 'if (e1 && !/duplicate|unique/i.test(e1.message))', 1, '}');
  const re = /\/duplicate\|unique\/i/.exec(dupCut.code);
  if (!re) throw new Error('não achei a expressão do duplicado');
  // o que a regra decide: a mensagem é aceita (não mostra erro) ou não
  const accepted = async (message) => {
    let shown = null;
    const body = dupCut.code.replace(/await uiErro\(/, 'uiErro(').replace(/return;/, 'return false;');
    const f = new AsyncFunction('e1', 'uiErro', `${body}\nreturn true;`);
    const r = await f({ message }, (m) => { shown = m; });
    return { accepted: r, shown };
  };
  const MESSAGES = [
    '', ' ', 'duplicate key value violates unique constraint "mesa_criaturas_mesa_id_monstro_id_key"', 'DUPLICATE KEY', 'Duplicate',
    'duplicado', 'duplicata', 'unique', 'UNIQUE', 'Unique constraint', 'violates unique constraint', 'nao unico', 'único', 'únicos',
    'new row violates row-level security policy for table "mesa_criaturas"', 'JWT expired', 'TypeError: Failed to fetch',
    'Could not find the table \'public.mesa_criaturas\' in the schema cache', 'insert or update on table "mesa_criaturas" violates foreign key constraint',
    'duplicat', 'uniq', 'dup licate', 'uni que', 'ſ', 'ı', 'DUPLİCATE', 'ＤＵＰＬＩＣＡＴＥ', 'unıque', 'a unique b', 'x duplicate y', '\nduplicate', 'duplicate\n',
  ];
  const duplicate = [];
  for (const message of MESSAGES) duplicate.push({ message, out: (await accepted(message)).accepted });

  // os textos, cortados da fonte
  const places = [{ what: 'duplicado', file: FILE, line: dupCut.line, anchor: 'if (e1 && !/duplicate|unique/i.test(e1.message))' }];
  const texts = {};
  const runPlace = async (key, anchor, count, mustEndWith, vars, args, baseUrl = '/centelha/') => {
    const { code, line } = cut(all, anchor, count, mustEndWith);
    places.push({ what: key, file: FILE, line, anchor });
    const calls = [];
    const stub = (fn) => async (...a) => { calls.push({ fn, args: a }); return fn === 'uiConfirmar'; };
    const body = code.replace('import.meta.env.BASE_URL', JSON.stringify(baseUrl));
    const names = ['uiAviso', 'uiConfirmar', 'uiErro', 'location', ...Object.keys(vars)];
    const f = new AsyncFunction(...names, `${body}`);
    const location = { href: '' };
    await f(stub('uiAviso'), stub('uiConfirmar'), stub('uiErro'), location, ...Object.values(vars));
    return { calls, href: location.href, args, line };
  };
  texts.accountsOff = await runPlace('contas-desligadas', 'if (!supabaseConfigurado) {', 4, '}', { supabaseConfigurado: false }, {});
  texts.signIn = [];
  for (const baseUrl of ['/', '/centelha/', '/a/b/', '/x//', '']) {
    const r = await runPlace('precisa-entrar', 'if (!user) {', 6, '}', { user: null }, {}, baseUrl);
    texts.signIn.push({ base: baseUrl, calls: r.calls, href: r.href });
  }
  texts.noTables = await runPlace('nenhuma-mesa', 'if (!mesas.length) {', 4, '}', { mesas: [] }, {});
  const errorMessages = ['', ' ', 'JWT expired', 'TypeError: Failed to fetch', 'permission denied for table mesa_membros', 'ç"\\\n', 'a: b', 'Erro: x', '<html>erro</html>', 'duplicate key'];
  const loadErr = [];
  for (const message of errorMessages) loadErr.push({ message, out: (await runPlace('erro-ao-buscar', "if (error) { await uiErro('Erro ao buscar suas mesas: '", 1, '}', { error: { message } }, { message })).calls });
  const insertErr = [];
  for (const message of errorMessages) insertErr.push({ message, out: (await runPlace('erro-ao-gravar-entrada', "if (e1 && !/duplicate|unique/i.test(e1.message))", 1, '}', { e1: { message } }, { message })).calls });
  const deleteErr = [];
  for (const message of errorMessages) deleteErr.push({ message, out: (await runPlace('erro-ao-gravar-saida', 'if (e2) { await uiErro', 1, '}', { e2: { message } }, { message })).calls });
  // places repete a cada mensagem: fica uma por texto
  const seen = new Set();
  const uniquePlaces = places.filter((p) => !seen.has(p.what) && seen.add(p.what));

  // a ordem das mesas: a linha do sort, cortada e executada
  const sortCut = cut(all, ".sort((a: any, b: any) => String(a.nome).localeCompare(String(b.nome)))", 1, ';');
  uniquePlaces.push({ what: 'ordem-das-mesas', file: FILE, line: sortCut.line, anchor: '.sort((a: any, b: any) => String(a.nome).localeCompare(String(b.nome)))' });
  const sortExpr = /\.sort\(\(a: any, b: any\) => (String\(a\.nome\)\.localeCompare\(String\(b\.nome\)\))\)/.exec(sortCut.code);
  if (!sortExpr) throw new Error('não achei o sort');
  const compare = new Function('a', 'b', `return ${sortExpr[1]};`);
  const compareIn = new Function('a', 'b', `return ${sortExpr[1].replace(/localeCompare\(String\(b\.nome\)\)/, "localeCompare(String(b.nome), 'pt')")};`);
  const order = [];
  for (const list of NAME_LISTS) {
    for (const names of permutations(list)) {
      const mesas = names.map((nome, i) => ({ id: `id${i}`, nome }));
      const sorted = [...mesas].sort((a, b) => compare(a, b)).map((m) => m.nome);
      const sortedPt = [...mesas].sort((a, b) => compareIn(a, b)).map((m) => m.nome);
      // o `localeCompare` da fonte não leva a língua: vale a do navegador. Em português ('pt') e na do gerador
      // a ordem é a mesma nestas listas; se um dia diferir, o gerador para.
      if (JSON.stringify(sorted) !== JSON.stringify(sortedPt)) throw new Error(`o localeCompare da fonte difere do 'pt' em ${JSON.stringify(names)}`);
      order.push({ names, out: sorted });
    }
  }

  return {
    anon: WRITE_ANON, token: WRITE_TOKEN, url: WRITE_URL,
    places: uniquePlaces, cases, duplicate,
    texts: { accountsOff: texts.accountsOff.calls, signIn: texts.signIn, noTables: texts.noTables.calls, loadError: loadErr, insertError: insertErr, deleteError: deleteErr },
    order,
  };
}
