// storage.mjs · o Storage do Supabase na referência de paridade: o que o
// `storage-js` do site atual (2.112.3, o do `supabase-js`) manda e entende em
// cada `createSignedUrl`, `createSignedUrls`, `upload`, `remove` e
// `getPublicUrl`, nos três baldes do site (`personagens`, `mesa`, `itens`).
//
// Usado por gen-references.mjs. O `@supabase/storage-js` da fonte roda de
// verdade (a build CommonJS), com o `fetch` trocado por respostas roteirizadas.
// De cada cenário registra:
//
//   request   o método, a URL que o `storage-js` passou ao `fetch` (`url`), a URL
//             como o `fetch` a manda depois de o analisador de URL escrevê-la
//             (`wire`, sem o fragmento), os cabeçalhos (nomes em minúsculas, em
//             ordem alfabética) e o corpo: o texto (JSON), ou, no envio, os bytes
//             do `multipart/form-data` em base64, com a fronteira trocada por
//             `BOUNDARY` (a fronteira o navegador sorteia)
//   result    `data` e o `error` (`name`, `message`, `status`, `statusCode`, `code`)
//
// O `X-Client-Info` do `supabase-js` não entra.

import { createRequire } from 'node:module';
import path from 'node:path';

export const STORAGE_URL = 'https://abcd.exemplo.invalid';
export const STORAGE_ANON = 'anon-de-teste';
export const STORAGE_TOKEN = 'token-de-teste';

export function loadStorage(srcDir) {
  return createRequire(path.join(srcDir, 'package.json'))('@supabase/storage-js');
}

const UID = '00000000-0000-4000-8000-000000000001';
const PID = '00000000-0000-4000-8000-000000000031';
const MID = '00000000-0000-4000-8000-0000000000aa';

const ok = (status, json, headers) => ({ status, json, ...(headers ? { headers } : {}) });
const text = (status, t, statusText) => ({ status, text: t, ...(statusText ? { statusText } : {}) });
const api = (status, statusCode, error, message) => ({ status, json: { statusCode, error, message } });

// um arquivo de mentira: os bytes vêm em base64 no cenário
const FILE_BYTES = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0xff, 0x0d, 0x0a, 0x2d, 0x2d]).toString('base64');

async function runOne(storage, sc) {
  let request = null;
  const queue = [...(sc.responses ?? [])];
  const fetcher = async (url, init) => {
    let body = init.body ?? null;
    let wireBody = null;
    if (body && typeof body === 'object' && typeof body.entries === 'function') {
      const res = new Response(body);
      const ct = res.headers.get('content-type');
      const boundary = /boundary=(.+)$/.exec(ct)[1];
      const buf = Buffer.from(await res.arrayBuffer());
      wireBody = buf.toString('latin1').split(boundary).join('BOUNDARY');
      body = null;
    }
    const u = new URL(url);
    u.hash = '';
    request = {
      method: init.method,
      url,
      wire: u.href,
      headers: Object.entries(init.headers ?? {}).map(([k, v]) => [k.toLowerCase(), v]).filter(([k]) => k !== 'x-client-info').sort((a, b) => (a[0] < b[0] ? -1 : 1)),
      body,
      ...(wireBody !== null ? { multipart: Buffer.from(wireBody, 'latin1').toString('base64') } : {}),
    };
    const r = queue.shift() ?? { status: 599, json: { message: 'pedido que o cenário não esperava' } };
    if (r.network) throw new TypeError('Failed to fetch');
    const bodyText = r.text ?? JSON.stringify(r.json);
    return new Response(r.status === 204 ? null : bodyText, { status: r.status, statusText: r.statusText ?? '', headers: { ...(r.text !== undefined ? {} : { 'content-type': 'application/json' }), ...(r.headers ?? {}) } });
  };
  const client = new storage.StorageClient(`${STORAGE_URL}/storage/v1`, { apikey: STORAGE_ANON, Authorization: `Bearer ${STORAGE_TOKEN}` }, fetcher);
  const bucket = client.from(sc.bucket);
  let res;
  try {
  if (sc.op === 'signedUrl') res = await bucket.createSignedUrl(sc.path, sc.expiresIn ?? 3600);
  else if (sc.op === 'signedUrls') res = await bucket.createSignedUrls(sc.paths, sc.expiresIn ?? 3600);
  else if (sc.op === 'remove') res = await bucket.remove(sc.paths);
  else if (sc.op === 'publicUrl') res = bucket.getPublicUrl(sc.path);
  else if (sc.op === 'upload') {
    const bytes = Buffer.from(sc.file.b64, 'base64');
    const blob = sc.file.name === undefined ? new Blob([bytes], { type: sc.file.type }) : new File([bytes], sc.file.name, { type: sc.file.type });
    res = await bucket.upload(sc.path, blob, { upsert: sc.upsert ?? false, contentType: sc.file.type });
  } else throw new Error(`op ${sc.op}`);
  } catch (e) {
    // o `storage-js` lança (não devolve) quando o corpo do lote não é uma lista
    return { request, result: { threw: e?.name ?? 'Error' } };
  }
  const e = res.error;
  const error = e ? {
    name: e.name,
    message: e.message,
    status: e.status ?? null,
    statusCode: e.statusCode ?? null,
    code: typeof e.code === 'string' ? e.code : null,
  } : null;
  return { request, result: { data: res.data === undefined ? null : res.data, error } };
}

export async function buildStorageCases({ storage }) {
  const scenarios = [];
  const add = (name, sc) => scenarios.push({ name, ...sc });

  const png = { name: 'retrato.png', type: 'image/png', b64: FILE_BYTES };
  const signedOk = (bucket, p) => ok(200, { signedURL: `/object/sign/${bucket}/${p}?token=eyJhbGciOiJIUzI1NiJ9.abc` });

  // 1) as chamadas do site (o mapa da fase 3, seção 3: mesas.astro:182, personagem.astro:458 a 538, mesa-core.ts:364 a 407, imagens-item.ts:46 a 68)
  add('site:retrato-assinado', { op: 'signedUrl', bucket: 'personagens', path: `${PID}/retrato-1.webp`, responses: [signedOk('personagens', `${PID}/retrato-1.webp`)] });
  add('site:retratos-em-lote', { op: 'signedUrls', bucket: 'personagens', paths: [`${PID}/retrato-1.webp`, `${MID}/retrato-2.jpg`], responses: [ok(200, [{ error: null, path: `${PID}/retrato-1.webp`, signedURL: `/object/sign/personagens/${PID}/retrato-1.webp?token=a` }, { error: null, path: `${MID}/retrato-2.jpg`, signedURL: `/object/sign/personagens/${MID}/retrato-2.jpg?token=b` }])] });
  add('site:arquivo-da-mesa-assinado', { op: 'signedUrl', bucket: 'mesa', path: `${MID}/mapa.png`, responses: [signedOk('mesa', `${MID}/mapa.png`)] });
  add('site:enviar-retrato', { op: 'upload', bucket: 'personagens', path: `${PID}/retrato-3.png`, file: png, upsert: true, responses: [ok(200, { Id: 'b0e1', Key: `personagens/${PID}/retrato-3.png` })] });
  add('site:enviar-anexo', { op: 'upload', bucket: 'personagens', path: `${PID}/anexo-1.pdf`, file: { name: 'ficha final.pdf', type: 'application/pdf', b64: FILE_BYTES }, upsert: false, responses: [ok(200, { Id: 'c1', Key: `personagens/${PID}/anexo-1.pdf` })] });
  add('site:enviar-handout', { op: 'upload', bucket: 'mesa', path: `${MID}/handout.png`, file: png, responses: [ok(200, { Id: 'd2', Key: `mesa/${MID}/handout.png` })] });
  add('site:enviar-imagem-de-item', { op: 'upload', bucket: 'itens', path: `${UID}/abc123.webp`, file: { type: 'image/webp', b64: FILE_BYTES }, upsert: true, responses: [ok(200, { Id: 'e3', Key: `itens/${UID}/abc123.webp` })] });
  add('site:remover-retrato', { op: 'remove', bucket: 'personagens', paths: [`${PID}/retrato-1.webp`], responses: [ok(200, [{ name: `${PID}/retrato-1.webp`, id: 'x', bucket_id: 'personagens' }])] });
  add('site:remover-imagem-de-item', { op: 'remove', bucket: 'itens', paths: [`${UID}/abc123.webp`], responses: [ok(200, [])] });
  add('site:url-publica-do-item', { op: 'publicUrl', bucket: 'itens', path: `${UID}/abc123.webp` });

  // 2) caminhos com caracteres especiais (o analisador de URL, o `encodeURI` e o `_removeEmptyFolders`)
  const paths = {
    'simples': 'a/b.png',
    'espaco': 'a b/c d.png',
    'acento': 'pasta/ação.png',
    'emoji': 'pasta/😀.png',
    'cardinal': 'a/b#c.png',
    'interrogacao': 'a/b?c=d.png',
    'porcento': 'a/100%.png',
    'porcento-hex': 'a/b%20c.png',
    'apostrofo': "a/it's.png",
    'consulta-com-apostrofo-e-chaves': "a/b?it's {x} `y` ^z",
    'aspas': 'a/"x".png',
    'menor-maior': 'a/<x>.png',
    'chaves': 'a/{x}.png',
    'acento-grave': 'a/`x`.png',
    'circunflexo': 'a/^x.png',
    'barra-invertida': 'a\\b.png',
    'ponto': 'a/./b.png',
    'ponto-ponto': 'a/../b.png',
    'ponto-ponto-demais': '../../../b.png',
    'ponto-codificado': 'a/%2e%2e/b.png',
    'barra-no-comeco': '/a/b.png',
    'barras-no-comeco': '///a/b.png',
    'barra-no-fim': 'a/b/',
    'barras-repetidas': 'a//b///c.png',
    'so-barra': '/',
    'vazio': '',
    'tabulacao-e-quebra': 'a/b\tc\nd\re.png',
    'colchetes-e-barra-vertical': 'a/[x]|y.png',
    'sinais': 'a/b+c&d=e;f,g@h$i.png',
    'til-e-asterisco': 'a/~b*c(d)!e.png',
    'longo': `${'x'.repeat(300)}/y.png`,
    'controle': 'a/\u0001b\u007f.png',
    'normalizacao-unicode': 'a/é.png',
  };
  for (const [n, p] of Object.entries(paths)) {
    add(`caminho:assinar:${n}`, { op: 'signedUrl', bucket: 'mesa', path: p, responses: [signedOk('mesa', 'x')] });
    add(`caminho:enviar:${n}`, { op: 'upload', bucket: 'personagens', path: p, file: png, upsert: true, responses: [ok(200, { Id: 'i', Key: 'k' })] });
    add(`caminho:publica:${n}`, { op: 'publicUrl', bucket: 'itens', path: p });
  }
  add('caminho:remover:especiais', { op: 'remove', bucket: 'mesa', paths: ['a b/ç.png', 'a#b?c', '/x/', 'a/../b'], responses: [ok(200, [])] });
  add('caminho:assinar-varios:especiais', { op: 'signedUrls', bucket: 'mesa', paths: ['a b/ç.png', 'a#b?c', '/x/'], responses: [ok(200, [])] });
  add('caminho:balde-com-especiais', { op: 'signedUrl', bucket: 'meu balde', path: 'a.png', responses: [signedOk('x', 'a')] });

  // 3) a resposta de uma URL assinada
  const signedReplies = {
    'sem-signedURL': ok(200, {}),
    'signedURL-nulo': ok(200, { signedURL: null }),
    'signedURL-vazio': ok(200, { signedURL: '' }),
    'signedURL-numero': ok(200, { signedURL: 5 }),
    'signedURL-com-espaco-e-acento': ok(200, { signedURL: '/object/sign/mesa/a b/ç.png?token=t' }),
    'signedURL-ja-codificada': ok(200, { signedURL: '/object/sign/mesa/a%20b.png?token=t' }),
    'signedURL-com-fragmento': ok(200, { signedURL: '/object/sign/mesa/a.png?token=t#x' }),
    'signedURL-com-emoji': ok(200, { signedURL: '/object/sign/mesa/😀.png?token=t' }),
    'corpo-lista': ok(200, [1]),
    'corpo-texto-json': ok(200, 'x'),
    'corpo-null': text(200, 'null'),
    'corpo-nao-json': text(200, 'isto não é json'),
    'corpo-vazio': { status: 200, text: '' },
    'sem-conteudo': { status: 204 },
  };
  for (const [n, r] of Object.entries(signedReplies)) {
    add(`assinar:resposta:${n}`, { op: 'signedUrl', bucket: 'mesa', path: 'a/b.png', responses: [r] });
  }

  // 4) as respostas do lote
  const batchReplies = {
    'vazio': ok(200, []),
    'com-erro': ok(200, [{ error: null, path: 'a', signedURL: '/object/sign/mesa/a?token=1' }, { error: 'Object not found', path: 'b', signedURL: null }]),
    'sem-signedURL': ok(200, [{ error: null, path: 'a' }]),
    'signedURL-vazio': ok(200, [{ error: null, path: 'a', signedURL: '' }]),
    'com-espaco': ok(200, [{ error: null, path: 'a b', signedURL: '/object/sign/mesa/a b?token=1' }]),
    'signedURL-numero': ok(200, [{ error: null, path: 'a', signedURL: 5 }]),
    'signedURL-verdadeiro': ok(200, [{ error: null, path: 'a', signedURL: true }]),
    'signedURL-objeto': ok(200, [{ error: null, path: 'a', signedURL: { x: 1 } }]),
    'itens-extras': ok(200, [{ error: null, path: 'a', signedURL: '/object/sign/mesa/a?token=1', extra: 1 }]),
    'item-nulo': ok(200, [null]),
    'corpo-objeto': ok(200, { signedURL: 'x' }),
    'corpo-nao-json': text(200, 'isto não é json'),
  };
  for (const [n, r] of Object.entries(batchReplies)) {
    add(`lote:resposta:${n}`, { op: 'signedUrls', bucket: 'mesa', paths: ['a', 'b'], responses: [r] });
  }

  // 5) as recusas do servidor, para cada operação
  const refusals = {
    'sem-permissao': api(403, '403', 'Unauthorized', 'new row violates row-level security policy'),
    'nao-achado': api(404, '404', 'not_found', 'Object not found'),
    'balde-nao-existe': api(404, '404', 'Bucket not found', 'Bucket not found'),
    'ja-existe': api(409, '409', 'Duplicate', 'The resource already exists'),
    'grande-demais': api(413, '413', 'Payload too large', 'The object exceeded the maximum allowed size'),
    'tipo-recusado': api(415, '415', 'invalid_mime_type', 'mime type text/html is not supported'),
    'jwt-vencido': { status: 400, json: { statusCode: '400', error: 'InvalidJWT', message: '"exp" claim timestamp check failed' } },
    'so-message': { status: 400, json: { message: 'só message' } },
    'so-msg': { status: 400, json: { msg: 'só msg' } },
    'so-error-texto': { status: 400, json: { error: 'só error' } },
    'error-aninhado': { status: 400, json: { error: { message: 'aninhada' } } },
    'error-description': { status: 400, json: { error_description: 'descrição' } },
    'com-code': { status: 400, json: { code: 'PGRST301', message: 'JWT expired' } },
    'statusCode-numero': { status: 400, json: { statusCode: 404, message: 'x' } },
    'statusCode-e-code': { status: 400, json: { statusCode: '403', code: 'PGRST301', message: 'os dois' } },
    'statusCode-zero': { status: 400, json: { statusCode: 0, message: 'x' } },
    'corpo-vazio-objeto': { status: 400, json: {} },
    'corpo-lista': { status: 400, json: [1, 'a'] },
    'corpo-texto-json': { status: 400, json: 'só texto' },
    'corpo-numero': { status: 400, json: 7 },
    'corpo-null': text(400, 'null'),
    'corpo-nao-json': text(400, 'Bad Request'),
    'corpo-nao-json-com-texto-de-status': text(400, 'Bad Request', 'Bad Request'),
    'corpo-vazio': text(400, ''),
    'servidor-500': text(500, '<html>erro</html>', 'Internal Server Error'),
    'servidor-500-json': api(500, '500', 'Internal', 'erro do servidor'),
    'servidor-503': api(503, '503', 'Unavailable', 'indisponível'),
    'redireciona': text(301, ''),
    'rede': { network: true },
  };
  const base = {
    assinar: { op: 'signedUrl', bucket: 'mesa', path: 'a/b.png' },
    lote: { op: 'signedUrls', bucket: 'mesa', paths: ['a', 'b'] },
    enviar: { op: 'upload', bucket: 'personagens', path: `${PID}/x.png`, file: png, upsert: true },
    remover: { op: 'remove', bucket: 'mesa', paths: ['a'] },
  };
  for (const [bn, b] of Object.entries(base)) {
    for (const [rn, r] of Object.entries(refusals)) add(`recusa:${bn}:${rn}`, { ...b, responses: [r] });
  }

  // 6) o envio: o que muda no corpo e nos cabeçalhos
  add('envio:sem-upsert', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: png, upsert: false, responses: [ok(200, { Id: 'i', Key: 'k' })] });
  add('envio:sem-tipo', { op: 'upload', bucket: 'personagens', path: 'a/b.bin', file: { name: 'x', type: '', b64: FILE_BYTES }, responses: [ok(200, { Id: 'i', Key: 'k' })] });
  add('envio:nome-com-aspas-e-quebra', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: { name: 'a"b\r\nc.png', type: 'image/png', b64: FILE_BYTES }, responses: [ok(200, { Id: 'i', Key: 'k' })] });
  add('envio:nome-com-acento-e-emoji', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: { name: 'ação 😀.png', type: 'image/png', b64: FILE_BYTES }, responses: [ok(200, { Id: 'i', Key: 'k' })] });
  add('envio:arquivo-vazio', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: { name: 'v.png', type: 'image/png', b64: '' }, responses: [ok(200, { Id: 'i', Key: 'k' })] });
  add('envio:tipo-com-parametro', { op: 'upload', bucket: 'personagens', path: 'a/b.txt', file: { name: 'a.txt', type: 'text/plain;charset=utf-8', b64: FILE_BYTES }, responses: [ok(200, { Id: 'i', Key: 'k' })] });
  add('envio:resposta-sem-Id', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: png, responses: [ok(200, {})] });
  add('envio:resposta-so-Key', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: png, responses: [ok(200, { Key: 'personagens/a/b.png' })] });
  add('envio:resposta-lista', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: png, responses: [ok(200, [1])] });
  add('envio:resposta-nao-json', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: png, responses: [text(200, 'ok')] });
  add('envio:resposta-vazia', { op: 'upload', bucket: 'personagens', path: 'a/b.png', file: png, responses: [{ status: 200, text: '' }] });

  // 7) a remoção
  add('remocao:varios', { op: 'remove', bucket: 'mesa', paths: ['a/b.png', 'c/d.png'], responses: [ok(200, [{ name: 'a/b.png' }, { name: 'c/d.png' }])] });
  add('remocao:nenhum', { op: 'remove', bucket: 'mesa', paths: [], responses: [ok(200, [])] });
  add('remocao:resposta-objeto', { op: 'remove', bucket: 'mesa', paths: ['a'], responses: [ok(200, { message: 'ok' })] });
  add('remocao:resposta-nao-json', { op: 'remove', bucket: 'mesa', paths: ['a'], responses: [text(200, 'isto não é json')] });

  const cases = [];
  for (const sc of scenarios) {
    const out = await runOne(storage, sc);
    // a mensagem do SyntaxError do V8 não se repete em outro motor
    const opaque = /Unexpected (token|end)|is not valid JSON|JSON input/.test(out.result.error?.message ?? '');
    // sem o texto de status (o HTTP/2 não tem) o Rust escreve `HTTP <n> error`
    const statusText = (sc.responses ?? []).some((r) => r.statusText);
    cases.push({ ...sc, ...(opaque || statusText ? { opaqueMessage: true } : {}), out });
  }
  return { cases };
}
