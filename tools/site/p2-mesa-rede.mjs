// O servidor de mentira da rede da mesa do Mestre (tarefa 136), para a Prova 2 de `mesa/combate/?id=` sem
// `&fixture=`: a função `mesa-intencao` (as intenções e a anotação do Mestre), as leituras do banco (`grid_visao_atual`,
// `grid_eventos_com_avisos`, `grid_anotacoes_do_mestre`, `grid_pecas_do_mestre` e o mapa em `grid_mapa`) e o canal de tempo real (o WebSocket do Realtime, protocolo Phoenix), tudo em `http://127.0.0.1`, nas
// rotas do servidor de contas falso (`startFakeAuth`). Nada sai da máquina e nenhuma conta é de verdade.
//
// O servidor não tem o motor: responde pelo roteiro das fixtures da mesa do motor (`cenario/NN-*.json`). Cada
// intenção que chega tem de ser o texto da intenção de um passo do roteiro, de um passo à frente do último
// respondido; a resposta é a que a fixture grava (os eventos e o hash, ou a recusa), e os eventos entram no
// histórico que o banco de mentira devolve. O mesmo `id` de pedido devolve a mesma resposta, sem consumir o roteiro
// (como a função). Um evento de outro participante (`external`) entra no histórico e avisa o canal, como o banco faz
// quando a vista dos jogadores muda.
//
// As anotações (tarefa 143) ficam no combate, com o último evento de quando nasceram; os avisos saem delas a cada
// resposta e a cada leitura, como no banco. Com `failNotices`, a próxima resposta da função traz `avisos: null`.
//
// As falhas que a prova manda (`failNext`): `503` (o banco não respondeu), `401` (a sessão não vale), `network` (o
// pedido nem chega) e `lost` (o servidor grava, e a resposta se perde). O canal segue um plano de entradas
// (`planJoins`): `ok`, `partition` (a plataforma sem a partição do dia) ou `unauthorized`; `ok-late` aceita 9 s depois do pedido.
import { installFakePetitions } from './p2-outra-coisa.mjs';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';

const FIXTURES = new URL('../../crates/centelha-grid/tests/fixtures/mesa/', import.meta.url);
const STEPS = readdirSync(new URL('cenario/', FIXTURES)).filter((n) => n.endsWith('.json')).sort().map((n) => JSON.parse(readFileSync(new URL(`cenario/${n}`, FIXTURES), 'utf8')));
const MAP_TEXT = readFileSync(new URL('mapa.json', FIXTURES), 'utf8');
export const MAP_ID = '00000000-0000-4000-8000-0000000000aa';
export const MESA_ID = '00000000-0000-4000-8000-0000000000bb';
const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';

/** Um PNG de 1 × 1. */
const PNG = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');

/** O texto de um valor como o `jsonb` do Postgres o devolve: um espaço depois de `:` e de `,`. */
export function pgJson(v) {
  if (Array.isArray(v)) return `[${v.map(pgJson).join(', ')}]`;
  if (v && typeof v === 'object') return `{${Object.entries(v).map(([k, x]) => `${JSON.stringify(k)}: ${pgJson(x)}`).join(', ')}}`;
  return JSON.stringify(v);
}

/** O hash do estado depois do passo `n`: o da última resposta até ele que tem hash. */
export function hashAt(n) {
  for (let i = n; i >= 0; i--) if (STEPS[i].resposta?.hash) return STEPS[i].resposta.hash;
  return null;
}

/** Os eventos do combate depois do passo `n` de `steps` (os das respostas das chamadas `intencao` e `desfazer`). */
function eventsThrough(n, steps = STEPS) {
  const out = [];
  for (let i = 0; i <= n; i++) if (['intencao', 'desfazer'].includes(steps[i].chamada)) out.push(...(steps[i].resposta.eventos ?? []));
  return out;
}

/** A peça 1 inteira, a 3 com 20 não letal e 15 letal: a partida `cenario-vida` depois de a 3 cair e de a 1 levar 4 agravado. */
const HURT = readdirSync(new URL('cenario-vida/', FIXTURES)).filter((n) => n.endsWith('.json')).sort().slice(0, 16).map((n) => JSON.parse(readFileSync(new URL(`cenario-vida/${n}`, FIXTURES), 'utf8')));
export const HURT_LOG = { events: eventsThrough(15, HURT), hash: HURT[15].resposta.hash };

// ------------------------------------------------------------ o WebSocket (só o que o canal pede)

function wsHandshake(req, socket) {
  const accept = createHash('sha1').update(req.headers['sec-websocket-key'] + GUID).digest('base64');
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
}

function wsSend(socket, text) {
  const payload = Buffer.from(text, 'utf8');
  let head;
  if (payload.length < 126) head = Buffer.from([0x81, payload.length]);
  else if (payload.length < 65536) { head = Buffer.alloc(4); head[0] = 0x81; head[1] = 126; head.writeUInt16BE(payload.length, 2); }
  else { head = Buffer.alloc(10); head[0] = 0x81; head[1] = 127; head.writeBigUInt64BE(BigInt(payload.length), 2); }
  if (!socket.destroyed) socket.write(Buffer.concat([head, payload]));
}

/** Lê os quadros inteiros de `buf`; devolve o que sobrou. */
function wsRead(buf, onText, onClose, onPing) {
  for (;;) {
    if (buf.length < 2) return buf;
    const opcode = buf[0] & 15;
    const masked = (buf[1] & 128) !== 0;
    let len = buf[1] & 127;
    let at = 2;
    if (len === 126) { if (buf.length < 4) return buf; len = buf.readUInt16BE(2); at = 4; }
    else if (len === 127) { if (buf.length < 10) return buf; len = Number(buf.readBigUInt64BE(2)); at = 10; }
    const mask = masked ? buf.subarray(at, at + 4) : null;
    if (masked) at += 4;
    if (buf.length < at + len) return buf;
    const data = Buffer.from(buf.subarray(at, at + len));
    if (mask) for (let i = 0; i < data.length; i++) data[i] ^= mask[i % 4];
    buf = buf.subarray(at + len);
    if (opcode === 1) onText(data.toString('utf8'));
    else if (opcode === 8) onClose();
    else if (opcode === 9) onPing(data);
  }
}

/**
 * Guarda os sockets que a página abre, para a prova os derrubar do lado de cá, e a hora em que o pulso de 30 s começou.
 * `p2Break`: quantos pedidos seguintes falham como falha a rede, sem sair da página; `p2Broken`: o endereço de cada um.
 */
export const KEEP_SOCKETS = '(() => { const every = window.setInterval; window.setInterval = (f, ms, ...a) => { if (ms === 30000) window.p2Pulse ??= performance.now(); return every.call(window, f, ms, ...a); }; window.p2Break = 0; window.p2Broken = []; const get = window.fetch; window.fetch = (...a) => { if (window.p2Break <= 0) return get.apply(window, a); window.p2Break -= 1; window.p2Broken.push(String(a[0]?.url ?? a[0]).split("?")[0]); return Promise.reject(new TypeError("Failed to fetch")); }; window.p2Sockets = []; const W = window.WebSocket; window.WebSocket = class extends W { constructor(...a) { super(...a); window.p2Sockets.push(this); } }; })();';

/**
 * O que o navegador anota nas quedas: o erro de cada pedido feito sem rede e o aviso do socket que ainda abria quando a rede
 * voltou, que o canal larga de propósito para tentar de novo na hora.
 */
export const OFFLINE_ERROR = /ERR_INTERNET_DISCONNECTED|WebSocket is closed before the connection is established/;

/**
 * As quedas de rede do ensaio em produção, medidas no navegador sem rede: 2 s e 10 s com o socket derrubado, e 10 s com ele
 * de pé. Em cada uma a mesa muda no meio; com a rede de volta, o canal volta logo, sem recarregar, e a tela fica em dia.
 * A última acaba 200 ms depois de um pulso, cujo pedido falha sem rede, e os dois primeiros da volta falham também: o
 * navegador às vezes faz isso sozinho, e aqui é de propósito. São dois porque o aviso que o socket guardou pede mais um na
 * tela do Mestre. A tela tem de tentar de novo sem esperar o pulso seguinte.
 * `channel`: o canal do servidor de mentira. `change(n)`: muda a mesa e devolve a conferência da tela, com o aviso apagado.
 */
export async function rehearseDrops({ page, channel, change, problem }) {
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const wait = async (cond, ms) => { for (const end = Date.now() + ms; Date.now() < end; await sleep(40)) if (await cond()) return true; return false; };
  const offline = (on) => page.send('Network.emulateNetworkConditions', { offline: on, latency: 0, downloadThroughput: -1, uploadThroughput: -1 });
  const opened = () => page.eval('window.p2Sockets.length');
  await page.eval('window.p2Same = true');
  const told = [];
  for (const [n, seconds, down] of [[0, 2, true], [1, 10, true], [2, 10, false]]) {
    const name = `queda de ${seconds} s com o socket ${down ? 'derrubado' : 'de pé'}`;
    let left = seconds * 1000;
    if (!down) {
      const next = await page.eval('window.p2Pulse === undefined ? null : 30000 - ((performance.now() - window.p2Pulse) % 30000)');
      if (next === null) problem(`${name}: o pulso não começou`);
      // a queda pode começar até 2 s atrasada, para não esperar outro pulso
      left = (next ?? 0) + 200;
      if (left < seconds * 1000 - 2000) left += 30000;
      const lead = Math.max(0, left - seconds * 1000);
      await sleep(lead);
      left -= lead;
    }
    const [joins, sockets] = [channel.joins.length, await opened()];
    await offline(true);
    const end = Date.now() + left;
    if (down) {
      await page.eval('window.p2Sockets.forEach((s) => s.close())');
      if (!(await wait(() => channel.liveSockets === 0, 1500))) problem(`${name}: o canal não caiu`);
    }
    await sleep(500);
    const fine = change(n);
    await sleep(Math.max(0, end - Date.now()));
    const tries = (await opened()) - sockets;
    if (!down) await page.eval('window.p2Break = 2');
    await offline(false);
    const back = Date.now();
    if (!(await wait(() => channel.liveSockets === 1, 6000))) problem(`${name}: o canal não voltou em 6 s depois da rede`);
    const took = Date.now() - back;
    if (!(await wait(fine, 5000))) problem(`${name}: a tela não ficou em dia`);
    if (!down && (await page.eval('window.p2Broken.length')) !== 2) problem(`${name}: os dois primeiros pedidos da volta não falharam`);
    if (down ? channel.joins.length !== joins + 1 : channel.joins.length !== joins || tries !== 0) problem(`${name}: ${channel.joins.length - joins} entradas no canal, ${tries} tentativas sem rede`);
    told.push(`${seconds} s ${down ? `sem socket: ${tries} tentativas, de volta em ${took} ms` : 'com socket: seguiu'}`);
    // o canal precisa ficar de pé um pouco para a próxima queda contar do começo
    await sleep(2500);
  }
  if (!(await page.eval('window.p2Same === true'))) problem('a página recarregou');
  return told.join('; ');
}

/** Quantos `WebSocket` a página ainda segura, depois de o navegador recolher o que ninguém usa. */
export async function heldSockets(page) {
  const { result } = await page.send('Runtime.evaluate', { expression: 'WebSocket.prototype' });
  let held = Infinity;
  // a closure que se solta larga o socket, que só sai na passada seguinte
  for (let i = 0; i < 6 && held > 1; i += 1) {
    await page.send('HeapProfiler.collectGarbage');
    await new Promise((ok) => setTimeout(ok, 200));
    const { objects } = await page.send('Runtime.queryObjects', { prototypeObjectId: result.objectId });
    const n = await page.send('Runtime.callFunctionOn', { objectId: objects.objectId, functionDeclaration: 'function () { return this.length; }', returnByValue: true });
    await page.send('Runtime.releaseObject', { objectId: objects.objectId });
    held = n.result.value;
  }
  return held;
}

const installed = new WeakMap();
// As rotas daqui respondem antes das gerais de outras provas (a da página `personagem/` responde 204 a qualquer função do
// banco): o servidor de contas falso é um só para todas as abas.
const FIRST = { first: true };

/**
 * Liga o servidor de mentira da mesa no servidor de contas falso (uma vez por servidor). Cada combate de prova tem
 * o seu estado (as entradas da P2 rodam em abas ao mesmo tempo): `fakeMesa.combat(id)` devolve o controle do
 * combate `id`, que `reset` põe no passo `upto` do roteiro.
 */
/** O pedido de pôr uma peça que dá a intenção `por` ou `por_escondida` das fixtures. Nada, nas outras. O evento que volta tem o corpo das fixtures, e não o que o servidor dá a estes números: aqui se prova o pedido, e o corpo, no pacote de prova. */
const placingOf = (intent, nome) => (['por', 'por_escondida'].includes(intent.tipo)
  ? { peca: intent.peca, nome, pos: intent.corpo.pos, direcao: intent.corpo.direcao, lado: intent.corpo.lado, dono: intent.corpo.dono, escondida: intent.tipo === 'por_escondida', origem: { tipo: 'improvisada', raciocinio: 3, prontidao: 2, destreza: 4 } }
  : null);

/** Um evento de um tipo que o motor da página não conhece. */
const NEWER = (seq) => ({ v: 2, seq, tipo: 'tipo_que_ainda_nao_existe', quantos: 3 });

export function installFakeMesa(fakeAuth) {
  if (installed.has(fakeAuth)) return installed.get(fakeAuth);
  // as duas telas leem os pedidos ao abrir
  installFakePetitions(fakeAuth);
  const states = new Map();
  const topicOf = (id) => `realtime:combate:${id}:jogadores`;
  const masterTopicOf = (id) => `realtime:combate:${id}:mestre`;

  const fresh = (id, upto) => ({
    id,
    log: eventsThrough(upto).map((e) => JSON.stringify(e)),
    hash: hashAt(upto),
    cursor: upto + 1,
    aseq: 0,
    answered: new Map(),
    faults: [],
    plan: [],
    sockets: new Set(),
    calls: [],
    /** Os pedidos de pôr uma peça. */
    placeCalls: [],
    reads: [],
    joins: [],
    /** O canal do Mestre: se o banco já o tem, e as entradas que chegaram nele. */
    masterChannel: false,
    masterJoins: [],
    // a rede cortada: o canal cai, e nenhuma entrada chega. `tries`: quantas não chegaram
    cut: false,
    tries: 0,
    beats: 0,
    mute: false,
    quiet: false,
    system: 'pgr',
    master: null,
    notes: new Map(),
    looks: new Map(),
    /** Quantas gravações do nome chegaram. */
    nameCalls: 0,
    /** Quantas leituras das fichas chegaram, e se elas falham. */
    sheetReads: 0,
    sheetsDown: false,
    /** Os nomes das contas esperam esta promessa. */
    names: null,
    /** Os pedidos de encerrar (`true`) e reabrir, e as falhas dos próximos. */
    endCalls: [],
    endFaults: [],
    /** O dano de cada ficha, as gravações que chegaram, e o que as próximas leituras e gravações respondem no lugar. */
    harms: new Map(),
    /** As fichas inteiras, por id (`null`: não se lê; `fora`: 503; uma promessa segura a resposta), e as leituras. */
    cards: new Map(),
    cardReads: 0,
    harmReads: 0,
    harmCalls: [],
    harmReadFaults: [],
    harmFaults: new Map(),
    people: [],
    noteCalls: [],
    noteReads: 0,
    /** As linhas das peças postas pelo painel, com o evento que pôs cada uma, quantas vezes se leram, e as próximas falhas. */
    own: [],
    ownReads: 0,
    ownFaults: 0,
    looksDown: false,
    noteFaults: [],
    noticesDown: false,
    frames: [],
    problems: [],
    closed: null,
  });

  const emit = (m) => {
    m.aseq += 1;
    const frame = JSON.stringify({ topic: topicOf(m.id), event: 'broadcast', payload: { type: 'broadcast', event: 'lote', payload: { a: m.aseq, h: '0000000000000000', n: 0 } }, ref: null });
    m.frames.push(frame);
    for (const sock of m.sockets) if (sock.joined) wsSend(sock, frame);
  };

  /** O número do último evento, no canal do Mestre: sai a cada gravação, também com `quiet`. */
  const tellMaster = (m) => {
    const frame = JSON.stringify({ topic: masterTopicOf(m.id), event: 'broadcast', payload: { type: 'broadcast', event: 'seq', payload: { s: m.log.length } }, ref: null });
    for (const sock of m.sockets) if (sock.master) wsSend(sock, frame);
  };

  /** Os eventos de um passo do roteiro entram no histórico (e o hash vira o da fixture). */
  const apply = (m, step) => {
    const events = step.resposta.eventos ?? [];
    for (const e of events) if (e.seq > m.log.length) m.log.push(JSON.stringify(e));
    if (events.length) { m.hash = step.resposta.hash; tellMaster(m); }
    return events.length > 0;
  };

  const reply = (step) => (step.resposta.eventos
    ? { eventos: step.resposta.eventos, hash: step.resposta.hash, seq: step.resposta.eventos.at(-1).seq }
    : { recusa: step.resposta.recusa, frase: step.resposta.frase });

  const gone = { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } };
  // o combate e a sessão de um pedido, ou a resposta de erro
  const find = (session, id) => {
    if (!session) return { out: { status: 401, json: { erro: 'jwt_invalido' } } };
    const m = states.get(id);
    // o combate de outro e o que não existe dão o mesmo erro
    return m && (!m.master || fakeAuth.sessionOf(m.master) === session) ? { m } : { out: gone };
  };
  const notFound = (out) => (out.status === 500 ? { status: 404, json: { erro: 'combate_inexistente' } } : out);
  // os avisos dos eventos dados: o esbarrão numa peça que já tinha anotação, com o texto de agora
  const noticesOf = (m, events) => events.filter((e) => e.tipo === 'esbarrou' && m.notes.get(e.em.peca)?.since < e.seq).map((e) => ({ seq: e.seq, peca: e.em.peca, texto: m.notes.get(e.em.peca).text }));

  fakeAuth.route('POST', (p, q) => p === '/functions/v1/mesa-intencao' && q?.acao === 'intencao', async ({ entry, session }) => {
    const { m, out: bad } = find(session, entry.query.combate);
    if (bad) return notFound(bad);
    const { id } = entry.query;
    const fault = m.faults.shift() ?? null;
    m.calls.push({ id, combat: entry.query.combate, body: entry.body, token: entry.token, tick: entry.query.tick ?? null, fault });
    if (fault === '503') return { status: 503, json: { erro: 'banco_indisponivel' } };
    if (fault === 'slow-401') { await new Promise((ok) => { m.release = ok; }); return { status: 401, json: { erro: 'jwt_invalido' } }; }
    if (fault === '401') return { status: 401, json: { erro: 'jwt_invalido' } };
    if (fault === 'network') return { truncated: true };
    if (m.closed) return { status: 409, json: { erro: 'combate_encerrado' } };
    // o motor do servidor é mais novo que o da página: a resposta traz um evento que ela não tem
    if (fault === 'novo') return { status: 200, json: { eventos: [NEWER(m.log.length + 1)], hash: m.hash, seq: m.log.length + 1 } };
    // a função confere o dono da peça nova antes do motor
    if (fault === 'dono') return { status: 200, json: { recusa: 'dono_invalido', frase: 'O dono da peça não é um jogador desta mesa.' } };
    // a função de antes de a ordem de parar valer em qualquer fase
    if (fault === 'golpe') return { status: 200, json: { recusa: 'golpe', frase: 'no Tick do Golpe não se anda' } };
    // outra tela fechou este Tick no mesmo instante: os eventos dela já estão no histórico
    if (fault?.fechou) { apply(m, STEPS[fault.fechou]); return { status: 200, json: { recusa: 'tick_ja_fechado', frase: 'Outra tela já fechou este Tick.' } }; }
    // a função com a chave da Vida desligada
    if (fault === 'vida') return { status: 200, json: { recusa: 'vida_desligada', frase: 'A Vida e as condições das peças ainda não estão ligadas nesta mesa.' } };
    // e a do cair e do levantar-se
    if (fault === 'caido') return { status: 200, json: { recusa: 'caido_desligado', frase: 'Cair e se levantar ainda não estão ligados nesta mesa.' } };
    let out = m.answered.get(id);
    if (!out) {
      const at = STEPS.findIndex((st, i) => i >= m.cursor && ['intencao', 'desfazer'].includes(st.chamada) && JSON.stringify(st.intencao) === entry.body);
      if (at < 0) {
        m.problems.push(`intenção fora do roteiro: ${entry.body}`);
        return { status: 200, json: { erro: 'pedido_invalido', frase: 'p2: intenção fora do roteiro' } };
      }
      m.cursor = at + 1;
      out = reply(STEPS[at]);
      m.answered.set(id, out);
      if (apply(m, STEPS[at]) && !m.quiet) emit(m);
    }
    if (fault === 'lost') return { truncated: true };
    // o hash que não é o do estado: a tela diz que saiu do passo
    if (fault === 'hash') return { status: 200, json: { ...out, hash: '0000000000000001' } };
    // os avisos não ficam na resposta guardada: a repetição os lê de novo
    const notices = noticesOf(m, out.eventos ?? []);
    if (!notices.length) return { status: 200, json: out };
    const down = m.noticesDown;
    m.noticesDown = false;
    return { status: 200, json: { ...out, avisos: down ? null : notices } };
  }, FIRST);

  // pôr uma peça: a improvisada de 3, 2 e 4, no lugar de um passo do roteiro
  fakeAuth.route('POST', (p, q) => p === '/functions/v1/mesa-intencao' && q?.acao === 'por_peca', ({ entry, session }) => {
    const { m, out: bad } = find(session, entry.query.combate);
    if (bad) return notFound(bad);
    const { id } = entry.query;
    const fault = m.faults.shift() ?? null;
    m.placeCalls.push({ id, body: entry.body, token: entry.token, fault });
    // o servidor de antes desta ação
    if (fault === 'antiga') return { status: 400, json: { erro: 'acao_desconhecida' } };
    if (fault === 'dono') return { status: 200, json: { recusa: 'dono_invalido', frase: 'O dono da peça não é um jogador desta mesa.' } };
    if (m.closed) return { status: 409, json: { erro: 'combate_encerrado' } };
    let out = m.answered.get(id);
    if (!out) {
      const ask = JSON.parse(entry.body);
      const at = STEPS.findIndex((st, i) => i >= m.cursor && st.intencao && JSON.stringify(placingOf(st.intencao, ask.nome)) === entry.body);
      if (at < 0) {
        m.problems.push(`peça fora do roteiro: ${entry.body}`);
        return { status: 400, json: { erro: 'por_peca_invalida', frase: 'p2: peça fora do roteiro' } };
      }
      m.cursor = at + 1;
      out = { ...reply(STEPS[at]), peca: { peca: ask.peca, nome: ask.nome, origem: 'improvisada', ficha: null, criatura: null, numeros: { altura: 170, avisos: [{ codigo: 'altura_padrao' }] } } };
      m.answered.set(id, out);
      if (out.eventos) m.own.push({ row: out.peca, seq: out.eventos[0].seq });
      if (apply(m, STEPS[at]) && !m.quiet) emit(m);
    }
    if (fault === 'lost') return { truncated: true };
    return { status: 200, json: out };
  }, FIRST);

  // as fichas da mesa, com a Raça tirada da ficha: a de cada jogador, e uma vaga
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/personagens' && q?.select === 'id,nome,dono_id,status,vaga,raca:ficha->>raca', ({ entry, session }) => {
    const m = session && ownedBy(session);
    if (!m || entry.query.mesa_id !== `eq.${MESA_ID}`) return { status: 200, json: [] };
    m.sheetReads += 1;
    // o que não é uma lista não abre, e o navegador não escreve um erro de rede no console
    if (m.sheetsDown) return { status: 200, json: { message: 'p2: sem as fichas' } };
    const sheet = (i, nome, dono, vaga) => ({ id: `00000000-0000-4000-9000-${String(i).padStart(12, '0')}`, nome, dono_id: dono, status: 'aprovado', vaga, raca: 'humano' });
    return { status: 200, json: [...m.people.map(([nome], i) => sheet(i, `Ficha de ${nome}`, account(m, i), null)), sheet(99, '', '00000000-0000-4000-8000-0000000000ff', 'Arqueiro')] };
  }, FIRST);

  // a ficha que o Mestre abre pela peça: `cards` diz o que cada id responde
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/personagens' && q?.select === 'nome,ficha,imagem_path,imagem_pos', async ({ entry, session }) => {
    const m = session && ownedBy(session);
    if (!m) return { next: true };
    m.cardReads += 1;
    const got = await m.cards.get(entry.query.id?.replace(/^eq\./, ''));
    if (got === 'fora') return { status: 503, json: { message: 'p2: fora do ar' } };
    return { status: 200, json: got ? [got] : [] };
  }, FIRST);

  // o retrato da ficha: o endereço assinado, e a imagem de 1 × 1 nele
  const portrait = (p) => p.startsWith('/storage/v1/object/sign/personagens/');
  fakeAuth.route('POST', portrait, ({ entry, session }) => (session && ownedBy(session) ? { json: { signedURL: `${entry.path.replace('/storage/v1', '')}?token=p2` } } : { status: 400, json: { error: 'not_found', message: 'Object not found' } }), FIRST);
  fakeAuth.route('GET', portrait, () => ({ raw: PNG, type: 'image/png' }), { ...FIRST, open: true });

  // a anotação do Mestre: não é intenção, não entra no histórico nem no canal
  fakeAuth.route('POST', (p, q) => p === '/functions/v1/mesa-intencao' && q?.acao === 'anotacao', ({ entry, session }) => {
    const { m, out: bad } = find(session, entry.query.combate);
    if (bad) return notFound(bad);
    const piece = Number(entry.query.peca);
    const text = entry.body ?? '';
    const fault = m.noteFaults.shift() ?? null;
    m.noteCalls.push({ piece, body: text, token: entry.token, fault });
    if (fault === 'network') return { truncated: true };
    if (m.closed) return { status: 409, json: { erro: 'combate_encerrado' } };
    if (fault === 'demais') return { status: 413, json: { erro: 'anotacoes_demais' } };
    if (Array.from(text).length > 2000) return { status: 400, json: { erro: 'anotacao_invalida', frase: 'a anotação tem de ter até 2.000 letras' } };
    if (/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/.test(text)) return { status: 400, json: { erro: 'anotacao_invalida', frase: 'a anotação não leva caractere de controle' } };
    if (text.trim() === '') m.notes.delete(piece);
    else m.notes.set(piece, { text, since: m.notes.get(piece)?.since ?? m.log.length });
    return { status: 200, json: { ok: true } };
  }, FIRST);

  // o nome e a arte que os jogadores veem (gravados juntos), e os jogadores da mesa, com o nome de cada conta
  fakeAuth.route('POST', (p, q) => p === '/functions/v1/mesa-intencao' && q?.acao === 'aparencia', ({ entry, session }) => {
    const { m, out: bad } = find(session, entry.query.combate);
    if (bad) return notFound(bad);
    const v = JSON.parse(entry.body);
    m.nameCalls += 1;
    if (m.closed) return { status: 409, json: { erro: 'combate_encerrado' } };
    if (Object.keys(v).sort().join() !== 'arte,nome') return { status: 400, json: { erro: 'aparencia_invalida', frase: 'esperava {nome:{modo,texto}, arte:{modo,ref}}' } };
    if (/[\u0000-\u001f\u007f-\u009f]/.test(v.nome.texto ?? '')) return { status: 400, json: { erro: 'aparencia_invalida', frase: 'o nome não leva caractere de controle' } };
    m.looks.set(Number(entry.query.peca), v);
    return { status: 200, json: { ok: true, mudou: true } };
  }, FIRST);
  /** O aviso `combate` no canal, como o banco manda ao encerrar e ao reabrir. */
  const sayClosed = (m) => { m.closings = (m.closings ?? 0) + 1; const frame = JSON.stringify({ topic: topicOf(m.id), event: 'broadcast', payload: { type: 'broadcast', event: 'combate', payload: { e: m.closed, a: m.aseq, n: m.closings } }, ref: null }); for (const sock of m.sockets) if (sock.joined) wsSend(sock, frame); };
  // encerrar e reabrir pela própria tela: o canal avisa também quem pediu
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_encerrar_combate', ({ entry, session }) => {
    const { p_combate: id, p_encerrar: end } = JSON.parse(entry.body);
    // o combate da lista do Escudo é da prova dele (p2-mesa.mjs)
    if (!states.has(id)) return { next: true };
    const { m, out: bad } = find(session, id);
    if (bad) return bad;
    m.endCalls.push(end);
    const fault = m.endFaults.shift() ?? null;
    if (fault === 'cheia') return { status: 413, json: { code: 'PT413', details: null, hint: null, message: 'combates_demais' } };
    if (fault === 'network') return { truncated: true };
    // `calado`: o aviso do canal se perde, e só a resposta conta
    if (!!m.closed !== end) { m.closed = end; if (fault === 'calado') m.closings = (m.closings ?? 0) + 1; else sayClosed(m); }
    return { status: 200, json: { encerrado_em: end ? '2026-12-23T12:00:00+00:00' : null } };
  }, FIRST);
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_aparencias_do_mestre', ({ entry, session }) => {
    const { m, out: bad } = find(session, JSON.parse(entry.body).p_combate);
    if (bad) return bad;
    if (m.looksDown) return { status: 200, json: { message: 'p2: sem os nomes' } };
    return { status: 200, raw: pgJson([...m.looks].map(([peca, v]) => ({ peca, ...v }))), type: 'application/json' };
  }, FIRST);
  const ownedBy = (session) => [...states.values()].filter((m) => m.master && fakeAuth.sessionOf(m.master) === session).at(-1);
  const account = (m, i) => `00000000-0000-4000-8${m.id.slice(-3)}-${String(i + 1).padStart(12, '0')}`;
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_jogadores_da_mesa', ({ entry, session }) => {
    const m = session && ownedBy(session);
    if (!m || JSON.parse(entry.body).p_mesa !== MESA_ID) return { status: 500, json: { code: 'P0002', message: 'mesa_inexistente' } };
    return { status: 200, json: m.people.map(([, here], i) => ({ n: i + 1, usuario: account(m, i), na_mesa: here })) };
  }, FIRST);
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/profiles' && q?.select === 'id,nome', async ({ entry, session }) => {
    const m = session && ownedBy(session);
    if (!m) return { next: true };
    if (m.names) await m.names;
    return { status: 200, json: m.people.map(([nome], i) => ({ id: account(m, i), nome })).filter((r) => entry.query.id.includes(r.id)) };
  }, FIRST);

  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_anotacoes_do_mestre', ({ entry, session }) => {
    const { m, out: bad } = find(session, JSON.parse(entry.body).p_combate);
    if (bad) return bad;
    m.noteReads += 1;
    return { status: 200, raw: pgJson([...m.notes].map(([peca, n]) => ({ peca, texto: n.text }))), type: 'application/json' };
  }, FIRST);

  // o dano das fichas (`personagem_dano`), como o PostgREST o lê e o grava; de quem não é o Mestre de um combate, é a página da ficha
  // (`p2-personagem.mjs`) quem responde
  const HARM_FAULTS = {
    tabela: { status: 404, json: { code: 'PGRST205', message: "Could not find the table 'public.personagem_dano' in the schema cache" } },
    recusa: { status: 403, json: { code: '42501', message: 'new row violates row-level security policy for table "personagem_dano"' } },
    network: { truncated: true },
  };
  const HARM_KEYS = ['nao_letal', 'letal', 'agravado'];
  fakeAuth.route('GET', (p) => p === '/rest/v1/personagem_dano', ({ entry, session }) => {
    const m = session && ownedBy(session);
    if (!m) return { next: true };
    m.harmReads += 1;
    const fault = m.harmReadFaults.shift();
    if (fault) return HARM_FAULTS[fault];
    if (entry.query.select !== 'personagem_id,nao_letal,letal,agravado') m.problems.push(`a leitura do dano: ${JSON.stringify(entry.query)}`);
    const ids = /^in\.\((.*)\)$/.exec(entry.query.personagem_id)?.[1].split(',') ?? [];
    return { status: 200, json: ids.filter((id) => m.harms.has(id)).map((id) => ({ personagem_id: id, ...m.harms.get(id) })) };
  }, FIRST);
  fakeAuth.route('POST', (p) => p === '/rest/v1/personagem_dano', ({ entry, session }) => {
    const m = session && ownedBy(session);
    if (!m) return { next: true };
    const { personagem_id: id, ...marks } = JSON.parse(entry.body);
    m.harmCalls.push({ id, marks });
    if (entry.query.on_conflict !== 'personagem_id' || Object.keys(marks).join() !== HARM_KEYS.join() || Object.values(marks).some((n) => !Number.isInteger(n))) m.problems.push(`a gravação do dano: ${entry.body}`);
    const fault = m.harmFaults.get(id);
    if (fault) return HARM_FAULTS[fault];
    m.harms.set(id, marks);
    return { status: 201, raw: '', type: 'application/json' };
  }, FIRST);

  // as peças do painel; o desfazer do pôr apaga a linha
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_pecas_do_mestre', ({ entry, session }) => {
    const { m, out: bad } = find(session, JSON.parse(entry.body).p_combate);
    if (bad) return bad;
    m.ownReads += 1;
    // não é uma lista: a tela a recusa como a falha, sem o navegador escrever um erro de carregamento no console
    if (m.ownFaults > 0) { m.ownFaults -= 1; return { status: 200, json: { message: 'p2' } }; }
    const undone = new Set(m.log.map((t) => JSON.parse(t)).filter((e) => e.tipo === 'desfeito').map((e) => e.evento));
    return { status: 200, raw: pgJson(m.own.filter((o) => !undone.has(o.seq)).map((o) => o.row)), type: 'application/json' };
  }, FIRST);

  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_visao_atual', ({ entry, session }) => {
    const { m, out: bad } = find(session, JSON.parse(entry.body).p_combate);
    if (bad) return bad;
    m.reads.push('visao');
    return { status: 200, raw: pgJson({ combate: { id: m.id, mesa: MESA_ID, mapa: MAP_ID, sistema: m.system, seq: m.log.length }, ...(m.closed === null ? {} : { encerrado: m.closed }), hash: m.hash, instantaneo: 'AAAA' }), type: 'application/json' };
  }, FIRST);

  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_eventos_com_avisos', ({ entry, session }) => {
    const args = JSON.parse(entry.body);
    const { m, out: bad } = find(session, args.p_combate);
    if (bad) return bad;
    m.reads.push(`eventos:${args.p_seq}`);
    const page = m.log.slice(args.p_seq, args.p_seq + Math.min(args.p_limite, 200)).map((t) => JSON.parse(t));
    const until = args.p_seq + page.length;
    return { status: 200, raw: pgJson({ seq: m.log.length, ate: until, mais: until < m.log.length, eventos: page, ...(m.closed === null ? {} : { encerrado: m.closed }), avisos: noticesOf(m, page) }), type: 'application/json' };
  }, FIRST);

  fakeAuth.route('GET', (p, q) => p === '/rest/v1/grid_mapa' && q?.select === 'texto', ({ entry, session }) => {
    if (!session) return { status: 401, json: { erro: 'jwt_invalido' } };
    if (entry.query.id !== `eq.${MAP_ID}`) return { status: 200, json: [] };
    return { status: 200, json: [{ texto: MAP_TEXT }] };
  }, FIRST);

  fakeAuth.onUpgrade((req, socket) => {
    if (!req.url.startsWith('/realtime/v1/websocket')) { socket.destroy(); return; }
    wsHandshake(req, socket);
    socket.joined = false;
    let mine = null;
    let buf = Buffer.alloc(0);
    const text = (t) => {
      let f;
      try { f = JSON.parse(t); } catch { return; }
      const m = [...states.values()].find((x) => topicOf(x.id) === f.topic) ?? mine;
      if (f.event === 'heartbeat') { if (mine) mine.beats += 1; if (mine?.mute) return; wsSend(socket, JSON.stringify({ topic: 'phoenix', event: 'phx_reply', payload: { status: 'ok', response: {} }, ref: f.ref })); return; }
      if (f.event === 'access_token') { wsSend(socket, JSON.stringify({ topic: f.topic, event: 'phx_reply', payload: { status: 'ok', response: {} }, ref: f.ref })); return; }
      if (f.event !== 'phx_join') return;
      const answer = (status, response) => wsSend(socket, JSON.stringify({ topic: f.topic, event: 'phx_reply', payload: { status, response }, ref: f.ref, join_ref: f.join_ref }));
      const combat = [...states.values()].find((x) => masterTopicOf(x.id) === f.topic);
      if (combat) {
        combat.masterJoins.push({ topic: f.topic, private: f.payload?.config?.private === true });
        if (!combat.masterChannel) return answer('error', { reason: `Unauthorized: You do not have permissions to read from this Channel topic: ${f.topic}` });
        socket.master = true;
        return answer('ok', { postgres_changes: [] });
      }
      if (!m) return answer('error', { reason: `Unauthorized: You do not have permissions to read from this Channel topic: ${f.topic}` });
      if (m.cut) { m.tries += 1; socket.destroy(); return; }
      const plan = m.plan.shift() ?? 'ok';
      const token = f.payload?.access_token;
      m.joins.push({ topic: f.topic, token, plan, private: f.payload?.config?.private === true });
      if (plan.startsWith('ok-then-')) {
        // a plataforma diz `ok` e recusa logo depois, como evento de sistema (a janela da tela espera por isso)
        mine = m;
        m.sockets.add(socket);
        socket.joined = true;
        answer('ok', { postgres_changes: [] });
        const message = plan === 'ok-then-error' ? 'MissingPartition: Realtime was unable to find the expected messages partition' : `Unauthorized: You do not have permissions to read from this Channel topic: ${f.topic}`;
        setTimeout(() => wsSend(socket, JSON.stringify({ topic: f.topic, event: 'system', payload: { status: 'error', message, extension: 'broadcast' }, ref: null })), 300);
        return;
      }
      if (plan === 'partition') return answer('error', { reason: 'MissingPartition: Realtime was unable to find the expected messages partition' });
      if (plan === 'unauthorized' || !fakeAuth.sessionOf(token)) return answer('error', { reason: `Unauthorized: You do not have permissions to read from this Channel topic: ${f.topic}` });
      mine = m;
      m.sockets.add(socket);
      const accept = () => { if (socket.destroyed) return; socket.joined = true; answer('ok', { postgres_changes: [] }); };
      if (plan === 'ok-late') setTimeout(accept, 9000);
      else accept();
    };
    socket.on('data', (d) => { buf = wsRead(Buffer.concat([buf, d]), text, () => socket.end(), (p) => socket.write(Buffer.concat([Buffer.from([0x8a, p.length]), p]))); });
    const gone2 = () => { if (mine) mine.sockets.delete(socket); };
    socket.on('close', gone2);
    socket.on('error', gone2);
  });

  const cut = (m, on) => {
    m.cut = on;
    if (on) { for (const sock of m.sockets) sock.destroy(); m.sockets.clear(); }
  };

  const control = {
    /** Só o canal do combate `id`, para a página do jogador (as respostas do banco são de quem chama). */
    channel: (id) => {
      const m = fresh(id, 0);
      states.set(id, m);
      return {
        get joins() { return m.joins; },
        get liveSockets() { return [...m.sockets].filter((x) => x.joined).length; },
        planJoins: (...kinds) => m.plan.push(...kinds),
        cut: (on) => cut(m, on),
        get tries() { return m.tries; },
        dropSockets: () => { for (const sock of m.sockets) sock.destroy(); m.sockets.clear(); },
        send: (event, payload) => { const frame = JSON.stringify({ topic: topicOf(id), event: 'broadcast', payload: { type: 'broadcast', event, payload }, ref: null }); for (const sock of m.sockets) if (sock.joined) wsSend(sock, frame); },
      };
    },
    /** O combate `id`, no passo `upto` do roteiro (os eventos até ele), sem sockets, sem falhas e sem plano. */
    combat: (id, upto, { hash = null, system = 'pgr', master = null, people = [], looks = {}, own = [], log = null, masterChannel = false } = {}) => {
      const old = states.get(id);
      if (old) for (const sock of old.sockets) sock.destroy();
      const m = fresh(id, upto);
      if (log) { m.log = log.events.map((e) => JSON.stringify(e)); m.hash = log.hash; }
      if (hash) m.hash = hash;
      m.system = system;
      m.master = master;
      m.masterChannel = masterChannel;
      m.people = [...people];
      for (const [k, v] of Object.entries(looks)) m.looks.set(Number(k), v);
      m.own.push(...own.map((row) => ({ row })));
      states.set(id, m);
      return {
        get seq() { return m.log.length; },
        get hash() { return m.hash; },
        get calls() { return m.calls; },
        get placeCalls() { return m.placeCalls; },
        get ownReads() { return m.ownReads; },
        /** As próximas `n` leituras das peças falham. */
        failOwn: (n) => { m.ownFaults = n; },
        /** A leitura dos nomes que o grupo vê falha, até desligar. */
        looksDown: (on) => { m.looksDown = on; },
        get sheetReads() { return m.sheetReads; },
        /** A leitura das fichas falha, até desligar. */
        sheetsDown: (on) => { m.sheetsDown = on; },
        /** Segura os nomes das contas, e com eles a lista de jogadores da tela; as fichas vêm. */
        holdNames: () => { m.names = new Promise((ok) => { m.giveNames = ok; }); },
        releaseNames: () => { m.giveNames?.(); m.names = null; },
        get reads() { return m.reads; },
        get joins() { return m.joins; },
        get masterJoins() { return m.masterJoins; },
        get beats() { return m.beats; },
        get problems() { return m.problems; },
        get liveSockets() { return [...m.sockets].filter((x) => x.joined).length; },
        /** Os nomes e as artes das peças, e os jogadores da mesa (o nome da conta e se ainda está nela). */
        get looks() { return m.looks; },
        get nameCalls() { return m.nameCalls; },
        get endCalls() { return m.endCalls; },
        /** O dano das fichas: `harms`, por id; `failHarmRead` e `failHarm(id)`: `tabela`, `recusa` ou `network`. */
        get harms() { return m.harms; },
        get cards() { return m.cards; },
        get cardReads() { return m.cardReads; },
        get harmReads() { return m.harmReads; },
        get harmCalls() { return m.harmCalls; },
        failHarmRead: (kind) => { m.harmReadFaults.push(kind); },
        failHarm: (id, kind) => { m.harmFaults.set(id, kind); },
        failEnd: (...faults) => { m.endFaults.push(...faults); },
        get people() { return m.people; },
        get noteCalls() { return m.noteCalls; },
        get frames() { return m.frames; },
        /** Outra tela do Mestre anotou a peça (nada avisa ninguém). */
        noteElsewhere: (piece, text) => m.notes.set(piece, { text, since: m.notes.get(piece)?.since ?? m.log.length }),
        /** A próxima gravação de anotação falha: `network` ou `demais`. */
        failNote: (kind) => m.noteFaults.push(kind),
        /** A próxima resposta da função com avisos os traz `null` (a leitura deles falhou). */
        failNotices: () => { m.noticesDown = true; },
        /** A próxima chamada à função falha: `503`, `401`, `network` ou `lost`; `{ fechou: n }`: outra tela acabou de fazer o passo `n`. */
        failNext: (kind) => m.faults.push(kind),
        /** Solta a resposta que `slow-401` segura. */
        release: () => m.release?.(),
        /** O plano das próximas entradas no canal: `ok`, `partition` ou `unauthorized`. */
        planJoins: (...kinds) => m.plan.push(...kinds),
        /** Outro participante fez o passo `n` do roteiro: os eventos entram no histórico e o canal avisa (sem `quiet`). */
        external: (n) => { if (apply(m, STEPS[n]) && !m.quiet) emit(m); },
        /** Entra no histórico um evento de um motor mais novo que o da página, e o canal avisa. */
        newer: () => { m.log.push(JSON.stringify(NEWER(m.log.length + 1))); emit(m); },
        /** O servidor deixa de responder ao sinal de vida do socket. */
        muteBeats: (on) => { m.mute = on; },
        /** Um aviso do canal que não é lote (o nome e a arte): não pede nada à tela. */
        emitOther: (event) => { const frame = JSON.stringify({ topic: topicOf(m.id), event: 'broadcast', payload: { type: 'broadcast', event, payload: { n: 1 } }, ref: null }); for (const sock of m.sockets) if (sock.joined) wsSend(sock, frame); },
        /** Outra tela do Mestre encerrou o combate, ou o reabriu; `quiet`: o aviso se perde. */
        close: (closed, { quiet = false } = {}) => { m.closed = closed; if (quiet) m.closings = (m.closings ?? 0) + 1; else sayClosed(m); },
        /** Com `on`, o que entra no histórico não avisa o canal (o que o Mestre faz longe da vista dos jogadores). */
        quiet: (on) => { m.quiet = on; },
        /** Corta a rede do canal, ou a devolve. */
        cut: (on) => cut(m, on),
        get tries() { return m.tries; },
        /** O servidor derruba os sockets do canal. */
        dropSockets: () => { for (const sock of m.sockets) sock.destroy(); m.sockets.clear(); },
        /** O roteiro segue do passo `n`. */
        skipTo: (n) => { m.cursor = n; },
      };
    },
  };
  installed.set(fakeAuth, control);
  return control;
}
