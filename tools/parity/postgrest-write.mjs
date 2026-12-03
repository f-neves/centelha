// postgrest-write.mjs · as escritas do PostgREST na referência de paridade: o
// que o `postgrest-js` do site atual (2.112.3, o do `supabase-js`) manda e
// entende em cada `insert`, `upsert`, `update` e `delete`.
//
// Usado por gen-references.mjs. O `@supabase/postgrest-js` da fonte roda de
// verdade (a build CommonJS), com o `fetch` trocado por respostas
// roteirizadas. Cada cenário é uma chamada (a tabela, o verbo, os valores, as
// opções e a cadeia de métodos na ordem em que o site os chama) e uma
// resposta. Registra:
//
//   request   o método, a URL, os cabeçalhos (nomes em minúsculas, em ordem
//             alfabética: é como o `Headers` do `fetch` os entrega) e o corpo
//   result    o que a chamada devolve: `data`, `count`, `status` e o `error`
//             (a `message` e o `code`; `transport: true` quando o `fetch`
//             falhou, e então só se confere que houve erro de envio)
//
// O `X-Client-Info` do `supabase-js` não entra: o cliente é o do PostgREST,
// com `apikey` e `Authorization` como o `supabase-js` os põe.

import { createRequire } from 'node:module';
import path from 'node:path';

export const WRITE_URL = 'https://abcd.exemplo.invalid/rest/v1';
export const WRITE_ANON = 'anon-de-teste';
export const WRITE_TOKEN = 'token-de-teste';

export function loadPostgrest(srcDir) {
  return createRequire(path.join(srcDir, 'package.json'))('@supabase/postgrest-js');
}

const UID = '00000000-0000-4000-8000-000000000001';
const PID = '00000000-0000-4000-8000-000000000031';
const MID = '00000000-0000-4000-8000-0000000000aa';

const ok = (status, json, headers) => ({ status, json, ...(headers ? { headers } : {}) });
const empty = (status = 204, headers) => ({ status, text: '', ...(headers ? { headers } : {}) });
const text = (status, t, headers) => ({ status, text: t, ...(headers ? { headers } : {}) });
const pg = (status, code, message, extra = {}) => ({ status, json: { code, details: null, hint: null, message, ...extra } });

async function runOne(PostgrestClient, sc) {
  let request = null;
  const queue = [...sc.responses];
  const fetcher = async (url, init) => {
    request = {
      method: init.method,
      url,
      headers: Object.entries(init.headers).map(([k, v]) => [k.toLowerCase(), v]).sort((a, b) => (a[0] < b[0] ? -1 : 1)),
      body: init.body ?? null,
    };
    const r = queue.shift() ?? { status: 599, json: { message: 'pedido que o cenário não esperava' } };
    if (r.network) throw new TypeError('Failed to fetch');
    const body = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : body, { status: r.status, headers: { ...(r.text !== undefined ? {} : { 'content-type': 'application/json' }), ...(r.headers ?? {}) } });
  };
  const client = new PostgrestClient(WRITE_URL, { headers: { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` }, fetch: fetcher });
  const o = sc.options ?? {};
  let q = client.from(sc.table);
  if (sc.verb === 'insert') q = q.insert(sc.values, o);
  else if (sc.verb === 'upsert') q = q.upsert(sc.values, o);
  else if (sc.verb === 'update') q = q.update(sc.values, o);
  else q = q.delete(o);
  for (const [m, ...args] of sc.chain ?? []) q = q[m](...args);
  const res = await q;
  const e = res.error;
  const error = e === null || e === undefined ? null : {
    transport: res.status === 0,
    message: res.status === 0 ? '' : (e && typeof e === 'object' && typeof e.message === 'string' ? e.message : ''),
    code: res.status !== 0 && e && typeof e === 'object' && typeof e.code === 'string' ? e.code : null,
  };
  return {
    request,
    result: {
      data: res.data === undefined ? null : res.data,
      count: res.count === null || res.count === undefined || Number.isNaN(res.count) ? null : res.count,
      status: res.status,
      error,
    },
  };
}

export async function buildPostgrestWriteCases({ postgrest }) {
  const scenarios = [];
  const add = (name, sc) => scenarios.push({ name, responses: [], ...sc });
  const { PostgrestClient } = postgrest;

  const fichaRow = {
    dono_id: UID, mesa_id: null, nome: 'Kael', conceito: 'Ladino',
    ficha: { nome: 'Kael', centelha: 3, peso: 1.5, lista: [1, 2, { a: null }], sub: { x: 'ç"\\\n' } },
  };

  // 1) as chamadas do site (o mapa da fase 3), cada uma com a resposta natural
  const calls = {
    // personagens (ficha.astro, personagem.astro, mesas.astro, mesa/grupo.astro)
    'personagens:criar-ficha': { table: 'personagens', verb: 'insert', values: fichaRow, chain: [['select', 'id'], ['single']], responses: [ok(201, { id: PID })] },
    'personagens:criar-ficha-com-mesa': { table: 'personagens', verb: 'insert', values: { ...fichaRow, mesa_id: MID }, chain: [['select', 'id'], ['single']], responses: [ok(201, { id: PID })] },
    'personagens:criar-vazio': { table: 'personagens', verb: 'insert', values: { dono_id: UID, mesa_id: null, nome: 'Novo personagem' }, chain: [['select', 'id'], ['single']], responses: [ok(201, { id: PID })] },
    'personagens:atualizar-ficha': { table: 'personagens', verb: 'update', values: { nome: 'Kael', conceito: '', ficha: fichaRow.ficha, atualizado_em: '2026-12-03T12:00:00.000Z' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:atualizar-ficha-e-resumo': { table: 'personagens', verb: 'update', values: { ficha: fichaRow.ficha, resumo: { pv: 12, energia: 3, defesa: { esquiva: 4, bloqueio: 2 } }, nome: 'Kael', conceito: 'x' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:texto-descricao': { table: 'personagens', verb: 'update', values: { descricao: 'Era uma vez\nem Ç' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:texto-anotacoes': { table: 'personagens', verb: 'update', values: { anotacoes: '' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:enquadramento': { table: 'personagens', verb: 'update', values: { imagem_pos: { x: 12.5, y: 50, z: 1.25 } }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:retrato-novo': { table: 'personagens', verb: 'update', values: { imagem_path: `${UID}/${PID}.webp` }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:retrato-fora': { table: 'personagens', verb: 'update', values: { imagem_path: null }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:resumo-do-grupo': { table: 'personagens', verb: 'update', values: { resumo: { pv: 9 } }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'personagens:excluir': { table: 'personagens', verb: 'delete', chain: [['eq', 'id', PID], ['select', 'id']], responses: [ok(200, [{ id: PID }])] },
    'personagens:excluir-que-a-policy-esconde': { table: 'personagens', verb: 'delete', chain: [['eq', 'id', PID], ['select', 'id']], responses: [ok(200, [])] },
    // personagem_xp (personagem.astro:381)
    'xp:definir': { table: 'personagem_xp', verb: 'upsert', values: { personagem_id: PID, xp: 120, definido_por: UID, atualizado_em: '2026-12-03T12:00:00.000Z' }, options: { onConflict: 'personagem_id' }, responses: [empty()] },
    'xp:definir-e-ler': { table: 'personagem_xp', verb: 'upsert', values: { personagem_id: PID, xp: 0 }, options: { onConflict: 'personagem_id' }, chain: [['select'], ['single']], responses: [ok(201, { personagem_id: PID, xp: 0 })] },
    'xp:sem-conflito': { table: 'personagem_xp', verb: 'upsert', values: { personagem_id: PID, xp: 1 }, responses: [empty()] },
    'xp:ignorar-repetida': { table: 'personagem_xp', verb: 'upsert', values: { personagem_id: PID, xp: 1 }, options: { onConflict: 'personagem_id', ignoreDuplicates: true }, responses: [empty()] },
    'xp:duas-colunas-de-conflito': { table: 'personagem_xp', verb: 'upsert', values: { a: 1, b: 2 }, options: { onConflict: 'a,b' }, responses: [empty()] },
    // mesas (mesa/grupo.astro, mesa-core.ts, mesa-revelacao.ts, mesa-tempo-ui.ts)
    'mesas:gravar-lances': { table: 'mesas', verb: 'update', values: { gravar_lances: true }, chain: [['eq', 'id', MID]], responses: [empty()] },
    'mesas:xp-inicial': { table: 'mesas', verb: 'update', values: { xp_inicial: 10 }, chain: [['eq', 'id', MID]], responses: [empty()] },
    'mesas:editar': { table: 'mesas', verb: 'update', values: { nome: 'A mesa', descricao: 'Cenário, tom,\nhorário' }, chain: [['eq', 'id', MID]], responses: [empty()] },
    'mesas:revelar': { table: 'mesas', verb: 'update', values: { revelar: { vida: 'estado', ficha: 'fisico', extra: [true, false, null] } }, chain: [['eq', 'id', MID]], responses: [empty()] },
    'mesas:combate': { table: 'mesas', verb: 'update', values: { combate: { sistema: 'normal', fita: true } }, chain: [['eq', 'id', MID]], responses: [empty()] },
    // mesa_membros (mesa/grupo.astro:714, 720; mesa-core.ts:670)
    'membros:promover': { table: 'mesa_membros', verb: 'update', values: { papel: 'mestre' }, chain: [['eq', 'mesa_id', MID], ['eq', 'user_id', UID]], responses: [empty()] },
    'membros:tirar': { table: 'mesa_membros', verb: 'delete', chain: [['eq', 'mesa_id', MID], ['eq', 'user_id', UID]], responses: [empty()] },
    // mesa_criaturas (mesa/criaturas.astro)
    'criaturas:adicionar': { table: 'mesa_criaturas', verb: 'insert', values: { mesa_id: MID, monstro_id: 'goblin' }, responses: [empty(201)] },
    'criaturas:notas': { table: 'mesa_criaturas', verb: 'update', values: { notas: 'ele tem medo de fogo' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'criaturas:variante': { table: 'mesa_criaturas', verb: 'update', values: { apelido: 'Zé', dados: { pv: 9, ataque: '2d6+1' }, grupo: 'A' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'criaturas:limpar': { table: 'mesa_criaturas', verb: 'update', values: { apelido: '', dados: {}, grupo: '' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'criaturas:tirar': { table: 'mesa_criaturas', verb: 'delete', chain: [['eq', 'id', PID]], responses: [empty()] },
    // mesa_notas, mesa_sessoes, mesa_relogios (mesa/diario.astro, mesa.astro)
    'notas:criar': { table: 'mesa_notas', verb: 'insert', values: { mesa_id: MID, titulo: 'Nova nota', corpo: '', visivel_jogadores: false }, responses: [empty(201)] },
    'notas:editar': { table: 'mesa_notas', verb: 'update', values: { corpo: 'texto' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'notas:mostrar': { table: 'mesa_notas', verb: 'update', values: { visivel_jogadores: true }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'notas:apagar': { table: 'mesa_notas', verb: 'delete', chain: [['eq', 'id', PID]], responses: [empty()] },
    'sessoes:criar': { table: 'mesa_sessoes', verb: 'insert', values: { mesa_id: MID, numero: 3, titulo: '', data: '2026-12-03' }, responses: [empty(201)] },
    'sessoes:editar': { table: 'mesa_sessoes', verb: 'update', values: { ganchos: 'o ferreiro' }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'relogios:avancar': { table: 'mesa_relogios', verb: 'update', values: { preenchidos: 3 }, chain: [['eq', 'id', PID]], responses: [empty()] },
    'relogios:criar': { table: 'mesa_relogios', verb: 'insert', values: { mesa_id: MID, nome: 'A cheia', segmentos: 6, preenchidos: 0 }, responses: [empty(201)] },
    // arquivos (mesa/arquivos.astro, personagem.astro)
    'arquivos:visivel-para': { table: 'arquivos', verb: 'update', values: { visivel_para: [UID, PID] }, chain: [['eq', 'id', MID]], responses: [empty()] },
    'arquivos:criar-link': { table: 'arquivos', verb: 'insert', values: { mesa_id: MID, nome: 'mapa', link: 'https://exemplo.invalid/a?b=c&d=e', categoria: 'mapa', meta: { a: 1 } }, responses: [empty(201)] },
    'arquivos:apagar': { table: 'arquivos', verb: 'delete', chain: [['eq', 'id', MID]], responses: [empty()] },
  };
  for (const [n, c] of Object.entries(calls)) add(`chamada:${n}`, c);

  // 2) formas que o site não usa hoje mas as fatias podem pedir
  add('forma:inserir-lista', { table: 't', verb: 'insert', values: [{ a: 1, b: 'x' }, { b: 'y', c: null }], chain: [['select']], responses: [ok(201, [{ a: 1 }, { a: 2 }])] });
  add('forma:inserir-lista-sem-retorno', { table: 't', verb: 'insert', values: [{ a: 1 }, { a: 2 }], responses: [empty(201)] });
  add('forma:inserir-lista-vazia', { table: 't', verb: 'insert', values: [], responses: [empty(201)] });
  add('forma:inserir-lista-de-objetos-vazios', { table: 't', verb: 'insert', values: [{}, {}], responses: [empty(201)] });
  add('forma:inserir-coluna-com-aspas', { table: 't', verb: 'insert', values: [{ 'a"b': 1, 'c d': 2 }], responses: [empty(201)] });
  add('forma:padrao-do-banco', { table: 't', verb: 'insert', values: { a: 1 }, options: { defaultToNull: false }, responses: [empty(201)] });
  add('forma:padrao-do-banco-e-retorno', { table: 't', verb: 'insert', values: { a: 1 }, options: { defaultToNull: false, count: 'exact' }, chain: [['select', 'id']], responses: [ok(201, [{ id: 1 }], { 'content-range': '*/1' })] });
  add('forma:contar-na-insercao', { table: 't', verb: 'insert', values: { a: 1 }, options: { count: 'planned' }, responses: [empty(201)] });
  add('forma:upsert-lista', { table: 't', verb: 'upsert', values: [{ id: 1, a: 1 }, { id: 2, b: 2 }], options: { onConflict: 'id', count: 'estimated', defaultToNull: false }, chain: [['select', 'id, a']], responses: [ok(201, [{ id: 1, a: 1 }])] });
  add('forma:atualizar-e-devolver', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select']], responses: [ok(200, [{ id: 1, a: 1 }])] });
  add('forma:atualizar-e-devolver-uma', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', 'id'], ['single']], responses: [ok(200, { id: 1 })] });
  add('forma:atualizar-e-talvez-uma', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', 'id'], ['maybeSingle']], responses: [ok(200, [{ id: 1 }])] });
  add('forma:atualizar-e-talvez-uma-nenhuma', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', 'id'], ['maybeSingle']], responses: [ok(200, [])] });
  add('forma:atualizar-e-talvez-uma-varias', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', 'id'], ['maybeSingle']], responses: [ok(200, [{ id: 1 }, { id: 2 }])] });
  add('forma:atualizar-e-talvez-uma-objeto', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', 'id'], ['maybeSingle']], responses: [ok(200, { id: 1 })] });
  add('forma:atualizar-contando', { table: 't', verb: 'update', values: { a: 1 }, options: { count: 'exact' }, chain: [['in', 'id', ['a', 'b']]], responses: [empty(204, { 'content-range': '*/2' })] });
  add('forma:contagem-sem-intervalo', { table: 't', verb: 'update', values: { a: 1 }, options: { count: 'exact' }, chain: [['eq', 'id', 1]], responses: [empty(204, { 'content-range': '*/*' })] });
  add('forma:contagem-sem-cabecalho', { table: 't', verb: 'update', values: { a: 1 }, options: { count: 'exact' }, chain: [['eq', 'id', 1]], responses: [empty(204)] });
  add('forma:contagem-sem-pedir', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1]], responses: [empty(204, { 'content-range': '*/2' })] });
  add('forma:apagar-contando', { table: 't', verb: 'delete', options: { count: 'exact' }, chain: [['eq', 'id', 1]], responses: [empty(204, { 'content-range': '*/1' })] });
  add('forma:filtros-na-ordem', { table: 't', verb: 'update', values: { a: 1 }, chain: [['select', 'id'], ['eq', 'b', 2], ['neq', 'c', 3], ['eq', 'a', 1]], responses: [ok(200, [{ id: 1 }])] });
  add('forma:filtro-em-lista', { table: 't', verb: 'delete', chain: [['in', 'id', ['a', 'b', 'a', 'c,d', 'e(f)', 'g"h', ' i ']]], responses: [empty()] });
  add('forma:filtro-em-lista-numeros', { table: 't', verb: 'delete', chain: [['in', 'id', [1, 2, 2, 3.5]]], responses: [empty()] });
  add('forma:filtro-em-lista-vazia', { table: 't', verb: 'delete', chain: [['in', 'id', []]], responses: [empty()] });
  add('forma:filtro-com-texto', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'nome', 'a b&c=d?e#f%g+h/ç😀'], ['neq', 'x y', 'ü']], responses: [empty()] });
  add('forma:sem-filtro', { table: 't', verb: 'delete', responses: [empty()] });
  add('forma:tabela-com-texto', { table: 'minha_tabela_2', verb: 'delete', chain: [['eq', 'id', 1]], responses: [empty()] });
  add('forma:colunas-com-espaco', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', 'id, nome , mesa:mesas( id, "a b" )']], responses: [ok(200, [])] });
  add('forma:colunas-vazias', { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', '']], responses: [ok(200, [])] });
  add('forma:uma-vez-so', { table: 't', verb: 'delete', chain: [['eq', 'id', 1], ['single']], responses: [empty()] });
  // os valores como o JSON.stringify os escreve
  add('valores:numeros', { table: 't', verb: 'update', values: { a: 1.0, b: 0.1, c: 1e21, d: 1e-7, e: 123456789012345680000, f: 9007199254740993, g: 1.5e300, h: 0.30000000000000004, i: -2.5 }, chain: [['eq', 'id', 1]], responses: [empty()] });
  add('valores:texto', { table: 't', verb: 'update', values: { a: 'ç"\\\n\t\r \u0007😀</script>', b: '', c: ' ' }, chain: [['eq', 'id', 1]], responses: [empty()] });
  add('valores:aninhados', { table: 't', verb: 'update', values: { z: 1, a: { y: [1, [2, [3]], {}], x: null }, m: [] }, chain: [['eq', 'id', 1]], responses: [empty()] });
  add('valores:objeto-vazio', { table: 't', verb: 'update', values: {}, chain: [['eq', 'id', 1]], responses: [empty()] });
  add('valores:booleano-e-nulo', { table: 't', verb: 'update', values: { a: true, b: false, c: null }, chain: [['eq', 'id', 1]], responses: [empty()] });

  // 3) as respostas do servidor, sobre algumas chamadas representativas
  const baseCalls = {
    'criar': { table: 'personagens', verb: 'insert', values: fichaRow, chain: [['select', 'id'], ['single']] },
    'atualizar': { table: 'personagens', verb: 'update', values: { nome: 'x' }, chain: [['eq', 'id', PID]] },
    'apagar': { table: 'personagens', verb: 'delete', chain: [['eq', 'id', PID], ['select', 'id']] },
    'upsert': { table: 'personagem_xp', verb: 'upsert', values: { personagem_id: PID, xp: 1 }, options: { onConflict: 'personagem_id' } },
    'talvez-uma': { table: 't', verb: 'update', values: { a: 1 }, chain: [['eq', 'id', 1], ['select', 'id'], ['maybeSingle']] },
    'contando': { table: 't', verb: 'update', values: { a: 1 }, options: { count: 'exact' }, chain: [['eq', 'id', 1]] },
  };
  const replies = {
    'ok-objeto': ok(201, { id: PID }),
    'ok-lista': ok(200, [{ id: PID }]),
    'ok-lista-vazia': ok(200, []),
    'ok-sem-corpo-200': empty(200),
    'ok-sem-corpo-204': empty(204),
    'ok-null': text(200, 'null'),
    'ok-texto-json': ok(200, 'x'),
    'ok-contagem': ok(200, [{ id: 1 }], { 'content-range': '0-0/7' }),
    'ok-contagem-estrela': ok(200, [], { 'content-range': '*/0' }),
    'ok-nao-json': text(200, 'isto não é json'),
    'ok-nao-json-201': text(201, '<html>'),
    'erro-rls': pg(403, '42501', 'new row violates row-level security policy for table "personagens"'),
    'erro-conflito': pg(409, '23505', 'duplicate key value violates unique constraint "personagens_pkey"', { details: 'Key (id)=(1) already exists.' }),
    'erro-valor-invalido': pg(400, '22P02', 'invalid input syntax for type uuid: "x"'),
    'erro-nao-existe': pg(404, '42P01', 'relation "public.nada" does not exist'),
    'erro-jwt': { status: 401, json: { code: 'PGRST301', details: null, hint: null, message: 'JWT expired' } },
    'erro-uma-linha': pg(406, 'PGRST116', 'JSON object requested, multiple (or no) rows returned', { details: 'The result contains 0 rows' }),
    'erro-sem-codigo': { status: 400, json: { message: 'só mensagem' } },
    'erro-sem-mensagem': { status: 400, json: { code: 'X' } },
    'erro-codigo-numero': { status: 400, json: { code: 42, message: 'm' } },
    'erro-mensagem-numero': { status: 400, json: { code: 'X', message: 7 } },
    'erro-objeto-vazio': { status: 400, json: {} },
    'erro-lista-404': { status: 404, json: [] },
    'erro-lista-400': { status: 400, json: [{ message: 'x' }] },
    'erro-null': text(400, 'null'),
    'erro-texto-json': { status: 400, json: 'só texto' },
    'erro-numero-json': { status: 400, json: 5 },
    'erro-nao-json': text(400, 'Bad Request'),
    'erro-vazio-400': text(400, ''),
    'erro-vazio-404': text(404, ''),
    'erro-nao-json-404': text(404, 'not found'),
    'erro-html-500': text(500, '<html>erro</html>'),
    'erro-503': pg(503, 'PGRST000', 'Could not connect with the database'),
    'erro-520': text(520, ''),
    'erro-301': text(301, ''),
    'rede': { network: true },
  };
  for (const [bn, b] of Object.entries(baseCalls)) {
    for (const [rn, r] of Object.entries(replies)) {
      add(`resposta:${bn}:${rn}`, { ...b, responses: [r] });
    }
  }

  const cases = [];
  for (const sc of scenarios) {
    const out = await runOne(PostgrestClient, sc);
    const { responses, ...spec } = sc;
    cases.push({ ...spec, responses, out });
  }
  return { cases };
}
