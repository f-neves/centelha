// read-retry.mjs · a repetição da leitura do `postgrest-js` do site atual (2.112.3), na referência de paridade.
//
// Usado por gen-references.mjs. O `@supabase/postgrest-js` da fonte roda de verdade, com o `fetch` trocado por
// respostas roteirizadas e o `setTimeout` trocado por um que **só anota a espera** (e dispara logo: o teste não
// espera 7 s). Cada cenário é uma chamada e a lista de respostas (uma por tentativa); registra os pedidos
// (método, endereço e cabeçalhos, com o `x-retry-count` da repetição), as esperas e o resultado.
//
// O site não liga nem desliga a repetição (`src/lib/supabase.ts` não tem `retry`): é o padrão da versão. O gerador
// confere isso lendo o arquivo da fonte e o `retryEnabled = true` do `postgrest-js`.

import fs from 'node:fs';
import path from 'node:path';
import { WRITE_ANON, WRITE_TOKEN, WRITE_URL } from './postgrest-write.mjs';

const net = { network: true };
const reply = (status, extra = {}) => ({ status, json: status >= 400 ? { code: 'X', details: null, hint: null, message: `erro ${status}` } : [{ a: 1 }], ...extra });
const withAfter = (status, value) => reply(status, { headers: { 'retry-after': value } });
const okRows = reply(200);

/** Os valores do `Retry-After` que o `parseInt(valor, 10) || 0` lê de jeitos diferentes. */
export const RETRY_AFTER_VALUES = [
  '0', '1', '2', '5', '10', '30', '120', 'abc', '', ' ', '-3', '-0', '+4', '1.9', '0.5', ' 7 ', '\t8', '7s', '12abc', '0x10', '1e3',
  '99999999999', '3000000000', '٣', ' 9', ' 9', 'Wed, 21 Oct 2026 07:28:00 GMT',
];

function scenarios() {
  const list = [];
  const add = (name, call, replies) => list.push({ name, call, replies });
  const reads = { select: 'select', single: 'single', maybe: 'maybeSingle', count: 'count' };
  for (const [kind] of Object.entries(reads)) {
    add(`${kind}:ok`, { kind }, [okRows]);
    add(`${kind}:rede-e-ok`, { kind }, [net, okRows]);
    add(`${kind}:rede-tres-vezes-e-ok`, { kind }, [net, net, net, okRows]);
    add(`${kind}:rede-sempre`, { kind }, [net, net, net, net]);
    add(`${kind}:503-e-ok`, { kind }, [reply(503), okRows]);
    add(`${kind}:520-e-ok`, { kind }, [reply(520), okRows]);
    add(`${kind}:503-sempre`, { kind }, [reply(503), reply(503), reply(503), reply(503)]);
    add(`${kind}:520-sempre`, { kind }, [reply(520), reply(520), reply(520), reply(520)]);
    add(`${kind}:rede-503-520-e-ok`, { kind }, [net, reply(503), reply(520), okRows]);
    add(`${kind}:503-rede-e-rede`, { kind }, [reply(503), net, net, net]);
    for (const status of [400, 401, 403, 404, 406, 409, 429, 500, 501, 502, 504, 521, 522, 524]) add(`${kind}:${status}-nao-repete`, { kind }, [reply(status), okRows]);
    add(`${kind}:200-vazio`, { kind }, [{ status: 200, json: [] }]);
  }
  for (const v of RETRY_AFTER_VALUES) {
    add(`retry-after:503:${JSON.stringify(v)}`, { kind: 'select' }, [withAfter(503, v), okRows]);
  }
  add('retry-after:520', { kind: 'select' }, [withAfter(520, '3'), okRows]);
  add('retry-after:cada-tentativa', { kind: 'select' }, [withAfter(503, '1'), withAfter(503, '2'), withAfter(503, '3'), okRows]);
  add('retry-after:mistura-com-a-conta', { kind: 'select' }, [withAfter(503, '9'), reply(520), withAfter(503, '0'), reply(503)]);
  add('retry-after:em-500-nao-vale', { kind: 'select' }, [withAfter(500, '9'), okRows]);
  add('retry-after:maiusculo', { kind: 'select' }, [reply(503, { headers: { 'Retry-After': '4' } }), okRows]);
  // escritas e funções: nunca repetem
  const writes = {
    insert: { kind: 'insert' }, 'insert-lista': { kind: 'insert-list' }, update: { kind: 'update' }, delete: { kind: 'delete' }, rpc: { kind: 'rpc' },
  };
  for (const [n, call] of Object.entries(writes)) {
    add(`${n}:rede`, call, [net, okRows]);
    add(`${n}:503`, call, [reply(503), okRows]);
    add(`${n}:520`, call, [reply(520), okRows]);
    add(`${n}:ok`, call, [{ status: 204, text: '' }]);
  }
  return list;
}

async function run(PostgrestClient, sc) {
  const requests = [];
  const delays = [];
  // o `Retry-After` como a resposta o entrega ao `postgrest-js` (o `Headers` apara os espaços e recusa o que não é Latin-1): é o que o transporte dá ao Rust
  const seen = [];
  const queue = [...sc.replies];
  const realSetTimeout = globalThis.setTimeout;
  globalThis.setTimeout = (fn, ms, ...rest) => { delays.push(ms); return realSetTimeout(fn, 0, ...rest); };
  const fetcher = async (url, init) => {
    requests.push({
      method: init.method,
      url,
      headers: Object.entries(init.headers).map(([k, v]) => [k.toLowerCase(), v]).sort((a, b) => (a[0] < b[0] ? -1 : 1)),
    });
    const r = queue.shift() ?? { status: 599, json: { message: 'pedido que o cenário não esperava' } };
    if (r.network) { seen.push(null); throw new TypeError('Failed to fetch'); }
    const body = r.text ?? JSON.stringify(r.json);
    let response;
    try {
      response = new Response(r.status === 204 ? null : body, { status: r.status, headers: { ...(r.text !== undefined ? {} : { 'content-type': 'application/json' }), ...(r.headers ?? {}) } });
    } catch {
      // o valor que o `Headers` recusa nem chega ao `postgrest-js`: a resposta vem sem o cabeçalho
      response = new Response(r.status === 204 ? null : body, { status: r.status, headers: r.text !== undefined ? {} : { 'content-type': 'application/json' } });
    }
    seen.push(response.headers.get('retry-after'));
    return response;
  };
  try {
    const sb = new PostgrestClient(WRITE_URL, { headers: { apikey: WRITE_ANON, Authorization: `Bearer ${WRITE_TOKEN}` }, fetch: fetcher });
    const { kind } = sc.call;
    let q;
    if (kind === 'select') q = sb.from('mesa_criaturas').select('mesa_id').eq('monstro_id', 'goblin');
    else if (kind === 'single') q = sb.from('mesas').select('id, nome').eq('id', 'm1').single();
    else if (kind === 'maybe') q = sb.from('mesas').select('id, nome').eq('id', 'm1').maybeSingle();
    else if (kind === 'count') q = sb.from('mesa_criaturas').select('*', { count: 'exact', head: true }).eq('mesa_id', 'm1');
    else if (kind === 'insert') q = sb.from('mesa_criaturas').insert({ mesa_id: 'm1', monstro_id: 'goblin' });
    else if (kind === 'insert-list') q = sb.from('mesa_criaturas').insert([{ mesa_id: 'm1', monstro_id: 'goblin' }]);
    else if (kind === 'update') q = sb.from('mesas').update({ nome: 'x' }).eq('id', 'm1');
    else if (kind === 'delete') q = sb.from('mesa_criaturas').delete().eq('monstro_id', 'goblin');
    else q = sb.rpc('regenerar_codigo', { p_mesa: 'm1' });
    const res = await q;
    const e = res.error;
    const error = e === null || e === undefined ? null : {
      transport: res.status === 0,
      message: res.status === 0 ? '' : (e && typeof e === 'object' && typeof e.message === 'string' ? e.message : ''),
      code: res.status !== 0 && e && typeof e === 'object' && typeof e.code === 'string' ? e.code : null,
    };
    return { requests, delays, retryAfter: seen, result: { status: res.status, error } };
  } finally {
    globalThis.setTimeout = realSetTimeout;
  }
}

export async function buildReadRetryCases({ srcDir, postgrest }) {
  // o site não mexe na repetição
  const supabaseTs = fs.readFileSync(path.join(srcDir, 'src', 'lib', 'supabase.ts'), 'utf8');
  if (/retry/i.test(supabaseTs)) throw new Error('src/lib/supabase.ts passou a mexer na repetição: a referência assume o padrão da versão');
  const dist = fs.readFileSync(path.join(srcDir, 'node_modules', '@supabase', 'postgrest-js', 'dist', 'index.cjs'), 'utf8');
  for (const needle of ['this.retryEnabled = true;', 'const DEFAULT_MAX_RETRIES = 3;', 'const RETRYABLE_STATUS_CODES = [520, 503];', 'const getRetryDelay = (attemptIndex) => Math.min(1e3 * 2 ** attemptIndex, 3e4);']) {
    if (!dist.includes(needle)) throw new Error(`o postgrest-js mudou: não achei ${needle}`);
  }
  const cases = [];
  for (const sc of scenarios()) cases.push({ name: sc.name, call: sc.call, replies: sc.replies, out: await run(postgrest.PostgrestClient, sc) });
  return { anon: WRITE_ANON, token: WRITE_TOKEN, cases };
}
