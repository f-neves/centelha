// O servidor de mentira da rede da mesa do Mestre (tarefa 136), para a Prova 2 de `mesa/combate/?id=` sem
// `&fixture=`: a função `mesa-intencao`, as leituras do banco (`grid_visao_atual`, `grid_eventos_desde` e o mapa em
// `grid_mapa`) e o canal de tempo real (o WebSocket do Realtime, protocolo Phoenix), tudo em `http://127.0.0.1`, nas
// rotas do servidor de contas falso (`startFakeAuth`). Nada sai da máquina e nenhuma conta é de verdade.
//
// O servidor não tem o motor: responde pelo roteiro das fixtures da mesa do motor (`cenario/NN-*.json`). Cada
// intenção que chega tem de ser o texto da intenção de um passo do roteiro, de um passo à frente do último
// respondido; a resposta é a que a fixture grava (os eventos e o hash, ou a recusa), e os eventos entram no
// histórico que o banco de mentira devolve. O mesmo `id` de pedido devolve a mesma resposta, sem consumir o roteiro
// (como a função). Um evento de outro participante (`external`) entra no histórico e avisa o canal, como o banco faz
// quando a vista dos jogadores muda.
//
// As falhas que a prova manda (`failNext`): `503` (o banco não respondeu), `401` (a sessão não vale), `network` (o
// pedido nem chega) e `lost` (o servidor grava, e a resposta se perde). O canal segue um plano de entradas
// (`planJoins`): `ok`, `partition` (a plataforma sem a partição do dia) ou `unauthorized`.
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';

const FIXTURES = new URL('../../crates/centelha-grid/tests/fixtures/mesa/', import.meta.url);
const STEPS = readdirSync(new URL('cenario/', FIXTURES)).filter((n) => n.endsWith('.json')).sort().map((n) => JSON.parse(readFileSync(new URL(`cenario/${n}`, FIXTURES), 'utf8')));
const MAP_TEXT = readFileSync(new URL('mapa.json', FIXTURES), 'utf8');
export const MAP_ID = '00000000-0000-4000-8000-0000000000aa';
export const MESA_ID = '00000000-0000-4000-8000-0000000000bb';
const GUID = '258EAFA5-E914-47DA-95CA-C5AB0DC85B11';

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

/** Os eventos do combate depois do passo `n` (os das respostas das chamadas `intencao` e `desfazer`). */
function eventsThrough(n) {
  const out = [];
  for (let i = 0; i <= n; i++) if (['intencao', 'desfazer'].includes(STEPS[i].chamada)) out.push(...(STEPS[i].resposta.eventos ?? []));
  return out;
}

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

const mocks = new WeakMap();

/** Liga o servidor de mentira da mesa no servidor de contas falso (uma vez por servidor); devolve o controle. */
export function installFakeMesa(fakeAuth) {
  if (mocks.has(fakeAuth)) return mocks.get(fakeAuth);
  const m = {
    combat: null,
    log: [],
    hash: null,
    cursor: 0,
    aseq: 0,
    answered: new Map(),
    faults: [],
    plan: [],
    sockets: new Set(),
    calls: [],
    reads: [],
    joins: [],
    beats: 0,
    problems: [],
  };
  const topic = () => `realtime:combate:${m.combat}:jogadores`;
  const lastSeq = () => m.log.length;

  /** Põe o roteiro de volta no passo `upto` (o combate de agora tem os eventos até ele), sem sockets e sem falhas. */
  const reset = ({ combat, upto }) => {
    for (const s of m.sockets) s.destroy();
    Object.assign(m, { combat, log: eventsThrough(upto).map((e) => JSON.stringify(e)), hash: hashAt(upto), cursor: upto + 1, aseq: 0, answered: new Map(), faults: [], plan: [], sockets: new Set(), calls: [], reads: [], joins: [], beats: 0, problems: [] });
  };

  const emit = () => {
    m.aseq += 1;
    const frame = JSON.stringify({ topic: topic(), event: 'broadcast', payload: { type: 'broadcast', event: 'lote', payload: { a: m.aseq, h: '0000000000000000', n: 0 } }, ref: null });
    for (const s of m.sockets) if (s.joined) wsSend(s, frame);
  };

  /** Os eventos de um passo do roteiro entram no histórico (e o hash vira o da fixture). */
  const apply = (step) => {
    const events = step.resposta.eventos ?? [];
    for (const e of events) if (e.seq > m.log.length) m.log.push(JSON.stringify(e));
    if (events.length) m.hash = step.resposta.hash;
    return events.length > 0;
  };

  const reply = (step) => (step.resposta.eventos
    ? { eventos: step.resposta.eventos, hash: step.resposta.hash, seq: step.resposta.eventos.at(-1).seq }
    : { recusa: step.resposta.recusa, frase: step.resposta.frase });

  const guard = (session, query) => {
    if (!session) return { status: 401, json: { erro: 'jwt_invalido' } };
    if (query?.combate && query.combate !== m.combat) return { status: 404, json: { erro: 'combate_inexistente' } };
    return null;
  };

  fakeAuth.route('POST', (p, q) => p === '/functions/v1/mesa-intencao' && q?.acao === 'intencao', ({ entry, session }) => {
    const bad = guard(session, entry.query);
    if (bad) return bad;
    const { id } = entry.query;
    const fault = m.faults.shift() ?? null;
    m.calls.push({ id, combat: entry.query.combate, body: entry.body, token: entry.token, fault });
    if (fault === '503') return { status: 503, json: { erro: 'banco_indisponivel' } };
    if (fault === '401') return { status: 401, json: { erro: 'jwt_invalido' } };
    if (fault === 'network') return { network: true };
    let out = m.answered.get(id);
    if (!out) {
      const at = STEPS.findIndex((s, i) => i >= m.cursor && ['intencao', 'desfazer'].includes(s.chamada) && JSON.stringify(s.intencao) === entry.body);
      if (at < 0) {
        m.problems.push(`intenção fora do roteiro: ${entry.body}`);
        return { status: 200, json: { erro: 'pedido_invalido', frase: 'p2: intenção fora do roteiro' } };
      }
      m.cursor = at + 1;
      out = reply(STEPS[at]);
      m.answered.set(id, out);
      if (apply(STEPS[at])) emit();
    }
    if (fault === 'lost') return { network: true };
    return { status: 200, json: out };
  });

  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_visao_atual', ({ entry, session }) => {
    const bad = guard(session);
    if (bad) return bad;
    const args = JSON.parse(entry.body);
    if (args.p_combate !== m.combat) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } };
    m.reads.push('visao');
    return { status: 200, raw: pgJson({ combate: { id: m.combat, mesa: MESA_ID, mapa: MAP_ID, sistema: 'pgr', seq: lastSeq() }, hash: m.hash, instantaneo: 'AAAA' }), type: 'application/json' };
  });

  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_eventos_desde', ({ entry, session }) => {
    const bad = guard(session);
    if (bad) return bad;
    const args = JSON.parse(entry.body);
    if (args.p_combate !== m.combat) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } };
    m.reads.push(`eventos:${args.p_seq}`);
    const page = m.log.slice(args.p_seq, args.p_seq + Math.min(args.p_limite, 200)).map((t) => JSON.parse(t));
    const until = args.p_seq + page.length;
    return { status: 200, raw: pgJson({ seq: lastSeq(), ate: until, mais: until < lastSeq(), eventos: page }), type: 'application/json' };
  });

  fakeAuth.route('GET', (p, q) => p === '/rest/v1/grid_mapa' && q?.select === 'texto', ({ entry, session }) => {
    const bad = guard(session);
    if (bad) return bad;
    if (entry.query.id !== `eq.${MAP_ID}`) return { status: 200, json: [] };
    m.reads.push('mapa');
    return { status: 200, json: [{ texto: MAP_TEXT }] };
  });

  fakeAuth.onUpgrade((req, socket) => {
    if (!req.url.startsWith('/realtime/v1/websocket')) { socket.destroy(); return; }
    wsHandshake(req, socket);
    socket.joined = false;
    m.sockets.add(socket);
    let buf = Buffer.alloc(0);
    const text = (t) => {
      let f;
      try { f = JSON.parse(t); } catch { return; }
      if (f.event === 'heartbeat') { m.beats += 1; wsSend(socket, JSON.stringify({ topic: 'phoenix', event: 'phx_reply', payload: { status: 'ok', response: {} }, ref: f.ref })); return; }
      if (f.event === 'access_token') { wsSend(socket, JSON.stringify({ topic: f.topic, event: 'phx_reply', payload: { status: 'ok', response: {} }, ref: f.ref })); return; }
      if (f.event !== 'phx_join') return;
      const plan = m.plan.shift() ?? 'ok';
      const token = f.payload?.access_token;
      m.joins.push({ topic: f.topic, token, plan, private: f.payload?.config?.private === true });
      const answer = (status, response) => wsSend(socket, JSON.stringify({ topic: f.topic, event: 'phx_reply', payload: { status, response }, ref: f.ref, join_ref: f.join_ref }));
      if (plan === 'partition') return answer('error', { reason: 'MissingPartition: Realtime was unable to find the expected messages partition' });
      if (plan === 'unauthorized' || !fakeAuth.sessionOf(token) || f.topic !== topic()) return answer('error', { reason: `Unauthorized: You do not have permissions to read from this Channel topic: ${f.topic}` });
      socket.joined = true;
      answer('ok', { postgres_changes: [] });
    };
    socket.on('data', (d) => { buf = wsRead(Buffer.concat([buf, d]), text, () => socket.end(), (p) => socket.write(Buffer.concat([Buffer.from([0x8a, p.length]), p]))); });
    socket.on('close', () => m.sockets.delete(socket));
    socket.on('error', () => m.sockets.delete(socket));
  });

  const control = {
    reset,
    /** Os eventos até agora (o último número), o hash e o que o servidor recebeu. */
    get seq() { return lastSeq(); },
    get hash() { return m.hash; },
    get calls() { return m.calls; },
    get reads() { return m.reads; },
    get joins() { return m.joins; },
    get beats() { return m.beats; },
    get problems() { return m.problems; },
    get liveSockets() { return [...m.sockets].filter((s) => s.joined).length; },
    /** A próxima chamada à função falha: `503`, `401`, `network` ou `lost`. */
    failNext: (kind) => m.faults.push(kind),
    /** O plano das próximas entradas no canal: `ok`, `partition` ou `unauthorized`. */
    planJoins: (...kinds) => m.plan.push(...kinds),
    /** Outro participante fez o passo `n` do roteiro: os eventos entram no histórico e o canal avisa. */
    external: (n) => { if (apply(STEPS[n])) emit(); },
    /** O servidor derruba todos os sockets do canal. */
    dropSockets: () => { for (const s of m.sockets) s.destroy(); m.sockets.clear(); },
    /** O roteiro segue do passo `n`. */
    skipTo: (n) => { m.cursor = n; },
  };
  mocks.set(fakeAuth, control);
  return control;
}
