// postgrest-read.mjs · as leituras do PostgREST na referência de paridade: o que
// o `postgrest-js` do site atual (2.112.3, o do `supabase-js`) manda em cada
// `select` e em cada `rpc`.
//
// Usado por gen-references.mjs. O `@supabase/postgrest-js` da fonte roda de
// verdade (a build CommonJS), com o `fetch` trocado por uma resposta de
// mentira. Cada cenário é a chamada (a tabela, as colunas, os filtros, a
// ordem, o limite e a forma da resposta) e registra o pedido: método, URL,
// cabeçalhos (nomes em minúsculas, em ordem alfabética: é como o `Headers` do
// `fetch` os entrega) e corpo.
//
// As chamadas seguem a ordem que o site usa e que o Rust monta:
// `select`, os filtros, a ordem, o limite, e por fim `single` ou `maybeSingle`.
// O `Accept` só existe no `single` (a leitura que o site fazia mandava
// `Accept: application/json`; o `postgrest-js` não manda).

import { createRequire } from 'node:module';
import path from 'node:path';

export const READ_URL = 'https://abcd.exemplo.invalid/rest/v1';
export const READ_ANON = 'anon-de-teste';
export const READ_TOKEN = 'token-de-teste';

export function loadPostgrestRead(srcDir) {
  return createRequire(path.join(srcDir, 'package.json'))('@supabase/postgrest-js');
}

const MID = '00000000-0000-4000-8000-0000000000aa';
const UID = '00000000-0000-4000-8000-000000000001';

async function runOne(PostgrestClient, sc) {
  let request = null;
  const fetcher = async (url, init) => {
    request = {
      method: init.method,
      url,
      headers: Object.entries(init.headers).map(([k, v]) => [k.toLowerCase(), v]).sort((a, b) => (a[0] < b[0] ? -1 : 1)),
      body: init.body ?? null,
    };
    return new Response(init.method === 'HEAD' ? null : '[]', { status: 200, headers: { 'content-type': 'application/json', 'content-range': '*/0' } });
  };
  const client = new PostgrestClient(READ_URL, { headers: { apikey: READ_ANON, Authorization: `Bearer ${READ_TOKEN}` }, fetch: fetcher });
  if (sc.rpc) {
    await client.rpc(sc.rpc, sc.args);
    return { request };
  }
  const o = sc.options ?? {};
  let q = client.from(sc.table).select(sc.columns, o);
  for (const [m, ...args] of sc.chain ?? []) q = q[m](...args);
  await q;
  return { request };
}

export async function buildPostgrestReadCases({ postgrest }) {
  const scenarios = [];
  const add = (name, sc) => scenarios.push({ name, ...sc });
  const { PostgrestClient } = postgrest;

  // as leituras que o site faz (mesas.astro, personagem.astro, mesa-core.ts, mesa/grupo.astro)
  add('site:mesas-do-usuario', { table: 'mesa_membros', columns: 'papel, mesa:mesas(id, nome, descricao, codigo_convite, mestre_id)', chain: [['eq', 'user_id', UID]] });
  add('site:personagens-do-usuario', { table: 'personagens', columns: 'id, nome, conceito, imagem_path, imagem_pos, mesa_id, mesa:mesas(nome)', chain: [['eq', 'dono_id', UID]] });
  add('site:personagem', { table: 'personagens', columns: '*', chain: [['eq', 'id', MID], ['maybeSingle']] });
  add('site:mesa', { table: 'mesas', columns: '*', chain: [['eq', 'id', MID], ['maybeSingle']] });
  add('site:meu-papel', { table: 'mesa_membros', columns: 'papel', chain: [['eq', 'mesa_id', MID], ['eq', 'user_id', UID], ['maybeSingle']] });
  add('site:nomes', { table: 'profiles', columns: 'id, nome', chain: [['in', 'id', [UID, MID, UID]]] });
  add('site:membros', { table: 'mesa_membros', columns: 'papel, user_id', chain: [['eq', 'mesa_id', MID]] });
  add('site:fichas-da-mesa', { table: 'personagens', columns: 'dono_id, vaga', chain: [['eq', 'mesa_id', MID]] });
  add('site:migracoes', { table: 'migracoes', columns: '*', chain: [['order', 'numero', { ascending: false }], ['limit', 5]] });
  // as tabelas da mesa (B2): as colunas vêm do que o site pede, na ordem select, filtros, ordem, limite
  add('tabelas:xp-do-personagem', { table: 'personagem_xp', columns: 'xp', chain: [['eq', 'personagem_id', MID], ['maybeSingle']] });
  add('tabelas:arquivos-da-mesa', { table: 'arquivos', columns: '*', chain: [['eq', 'mesa_id', MID], ['eq', 'bucket', 'mesa'], ['order', 'criado_em', { ascending: false }]] });
  add('tabelas:arquivos-que-nao-sao-mapas', { table: 'arquivos', columns: 'visivel_jogadores', chain: [['eq', 'mesa_id', MID], ['eq', 'bucket', 'mesa'], ['neq', 'categoria', 'mapa']] });
  add('tabelas:arquivos-do-personagem', { table: 'arquivos', columns: '*', chain: [['eq', 'personagem_id', MID], ['order', 'criado_em', { ascending: false }]] });
  add('tabelas:relogios', { table: 'mesa_relogios', columns: '*', chain: [['eq', 'mesa_id', MID], ['order', 'ordem']] });
  add('tabelas:sessoes', { table: 'mesa_sessoes', columns: '*', chain: [['eq', 'mesa_id', MID], ['order', 'numero', { ascending: false }]] });
  add('tabelas:ultima-sessao', { table: 'mesa_sessoes', columns: 'numero', chain: [['eq', 'mesa_id', MID], ['order', 'numero', { ascending: false }], ['limit', 1]] });
  add('tabelas:notas', { table: 'mesa_notas', columns: 'id, titulo, corpo, visivel_jogadores', chain: [['eq', 'mesa_id', MID], ['order', 'ordem']] });
  add('tabelas:criaturas', { table: 'mesa_criaturas', columns: '*', chain: [['eq', 'mesa_id', MID], ['order', 'ordem']] });
  add('tabelas:criaturas-ja-na-mesa', { table: 'mesa_criaturas', columns: 'monstro_id', chain: [['eq', 'mesa_id', MID], ['in', 'monstro_id', ['goblin', 'orc, o grande']]] });
  add('tabelas:contagem-de-criaturas', { table: 'mesa_criaturas', columns: '*', options: { count: 'exact', head: true }, chain: [['eq', 'mesa_id', MID]] });
  add('tabelas:neq-e-eq', { table: 'arquivos', columns: 'id', chain: [['neq', 'categoria', 'mapa'], ['eq', 'mesa_id', MID]] });
  add('tabelas:neq-com-texto', { table: 'arquivos', columns: 'id', chain: [['neq', 'nome', 'a b&c=d#e']] });
  // formas a mais
  add('forma:sem-colunas', { table: 'mesas', columns: undefined, chain: [] });
  add('forma:colunas-com-espaco', { table: 'mesas', columns: ' id , nome , "a b" ', chain: [] });
  add('forma:colunas-vazias', { table: 'mesas', columns: '', chain: [] });
  add('forma:em-lista-so-repetidos', { table: 'profiles', columns: 'id', chain: [['in', 'id', ['x', 'x', 'x']]] });
  add('forma:um-filtro', { table: 'mesas', columns: '*', chain: [['eq', 'id', MID]] });
  add('forma:filtros-na-ordem', { table: 'mesas', columns: 'id', chain: [['eq', 'b', 2], ['eq', 'a', 1]] });
  add('forma:em-lista-com-reservados', { table: 'profiles', columns: 'id', chain: [['in', 'id', ['a', 'b', 'a', 'c,d', 'e(f)', 'g"h', ' i ']]] });
  add('forma:em-lista-vazia', { table: 'profiles', columns: 'id', chain: [['in', 'id', []]] });
  add('forma:ordem-dupla', { table: 'mesa_membros', columns: '*', chain: [['order', 'entrou_em', { ascending: false }], ['order', 'mesa_id', { ascending: true }]] });
  add('forma:ordem-e-limite', { table: 'mesa_membros', columns: '*', chain: [['order', 'entrou_em'], ['limit', 5]] });
  add('forma:so-limite', { table: 'mesas', columns: '*', chain: [['limit', 1]] });
  add('forma:filtro-com-texto', { table: 'mesas', columns: '*', chain: [['eq', 'nome', 'a b&c=d?e#f%g+h/ç😀']] });
  add('forma:uma-so', { table: 'personagens', columns: '*', chain: [['eq', 'id', MID], ['single']] });
  add('forma:uma-so-com-limite', { table: 'personagens', columns: 'id', chain: [['limit', 1], ['single']] });
  add('forma:talvez-uma-com-ordem', { table: 'personagens', columns: 'id', chain: [['order', 'nome'], ['maybeSingle']] });
  add('forma:contagem-so', { table: 'mesas', columns: '*', options: { count: 'exact', head: true }, chain: [] });
  add('forma:contagem-com-filtro', { table: 'mesas', columns: '*', options: { count: 'exact', head: true }, chain: [['eq', 'id', MID]] });
  // as funções (eh_admin e grupo_visivel; o `rpc` do `postgrest-js` é POST com o corpo dos argumentos)
  add('rpc:eh_admin', { rpc: 'eh_admin', args: undefined });
  add('rpc:grupo_visivel', { rpc: 'grupo_visivel', args: { p_mesa: MID } });

  const cases = [];
  for (const sc of scenarios) {
    const out = await runOne(PostgrestClient, sc);
    cases.push({ ...sc, out });
  }
  return { cases };
}
