// As entradas da página `mesa/jogador/` na Prova 2 (tarefa 145): o combate da mesa do lado do jogador. A página pede login e
// abre `?id=<uuid>` pela função do banco `grid_abrir_do_jogador`, que aqui é de mentira, em `http://127.0.0.1`, com as
// vistas e os mapas dos jogadores das fixtures da mesa do motor. Nenhum pedido sai da máquina e nenhuma conta é de
// verdade. O que cada entrada prova:
//
//   sem sessão      a página manda para `entrar/?proximo=<caminho com a consulta>` e não baixa o pacote dela;
//   com sessão      o combate do passo 43 para o jogador 7: uma chamada só, com o token da sessão; o hash da vista é o da
//                   fixture; a cena tem as peças da vista, com o rótulo de cada uma ("Sua peça 1", "Do grupo"), as marcas
//                   e as portas; a fita só tem as peças do grupo; o clique escolhe a peça; e o WebAssembly baixado é o
//                   comum e o do jogador, e nenhum do Mestre;
//   não abre        o endereço sem combate, o combate que não existe ou de outra mesa (a mesma frase), o combate que não
//                   começou, a sessão recusada, e o hash que não casa (pede de novo uma vez e não desenha);
//   abre na segunda o hash que não casa na primeira resposta e casa na segunda;
//   lugares         quem só assiste (sem número na mesa) e quem ainda não tem peça: a frase de cada um;
//   canário         o servidor manda o que não devia (um nome para uma peça fora da vista, campos a mais com o texto de
//                   uma anotação): nada disso aparece na página, no estado da tela, no console nem no que o navegador
//                   guarda.
import { readFileSync } from 'node:fs';
import { fakeUser } from './p2-sessao.mjs';

export const PLAYER_REL = 'mesa/jogador/';
const VIEWERS = ['sem sessão', 'com sessão', 'não abre', 'abre na segunda', 'lugares', 'canário'];
export const PLAYER_ENTRIES = VIEWERS.map((viewer) => ({ rel: PLAYER_REL, part: null, viewer }));

/** A entrada é da página do jogador? */
export const isPlayerEntry = (rel, viewer) => rel === PLAYER_REL && VIEWERS.includes(viewer);

const FIXTURES = new URL('../../crates/centelha-grid/tests/fixtures/mesa/', import.meta.url);
const read = (path) => JSON.parse(readFileSync(new URL(path, FIXTURES), 'utf8'));
const CANARY = 'canario-145-so-do-mestre';

/** O que `grid_abrir_do_jogador` devolve no passo `step` da partida das fixtures, com o que `extra` trocar. */
export function openedAt(step, extra = {}) {
  const { vista, hash_visao } = read(`vistas/${String(step).padStart(2, '0')}.json`).resposta;
  const { mapa } = read('mapa-jogadores/47.json').resposta;
  return { aseq: 12, nseq: 0, vista: JSON.stringify(vista), hash_visao, aparencias: [], mapa: { m: 1, a: 0, t: JSON.stringify(mapa) }, eu: 7, ...extra };
}

const installed = new WeakMap();
// O servidor de contas falso é um só para todas as abas, e a prova da página `personagem/` registra uma rota que responde 204
// a qualquer função do banco. Sem isto, a ordem das abas decidia quem respondia (a falha "erro 204" do CI).
const FIRST = { first: true };

/** O banco de mentira: cada combate tem a fila das respostas (a última se repete) e os pedidos que chegaram. */
function installFakeSeat(fakeAuth) {
  if (installed.has(fakeAuth)) return installed.get(fakeAuth);
  const combats = new Map();
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_abrir_do_jogador', ({ entry, session }) => {
    const c = combats.get(JSON.parse(entry.body).p_combate);
    if (!session) return { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
    if (!c) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } };
    c.asked.push(entry.token);
    const out = c.replies.length > 1 ? c.replies.shift() : c.replies[0];
    return out.status ? out : { status: 200, json: out };
  }, FIRST);
  const control = { combat: (id, ...replies) => { const c = { replies, asked: [] }; combats.set(id, c); return c; } };
  installed.set(fakeAuth, control);
  return control;
}

export async function checkPlayerPart(env, rel, ctx, viewer) {
  try {
    return await runPlayerPart(env, rel, ctx, viewer);
  } finally {
    // o aviso de desempenho do SwiftShader, do navegador da prova (o mesmo que a prova do `mesa/combate/` tira), e as
    // respostas de erro que a entrada `não abre` manda de propósito
    const drop = viewer === 'não abre' ? /GPU stall due to ReadPixels|Failed to load resource: .*\/rpc\/grid_abrir_do_jogador/ : /GPU stall due to ReadPixels/;
    for (let i = ctx.messages.length - 1; i >= 0; i--) if (drop.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  }
}

async function runPlayerPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  const problem = (m) => ctx.problems.push(`${rel} ${viewer}: ${m}`);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const id = (n) => `00000000-0000-4000-8000-0000000145${String(VIEWERS.indexOf(viewer) * 10 + n).padStart(2, '0')}`;
  const wasm = [];
  const open = async (query) => {
    const tab = await env.newTab(env.contextId, ctx);
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const file = p.request.url.split('?')[0];
      if (file.includes('/pkg/') && file.endsWith('.wasm')) wasm.push(file.split('/').pop());
    });
    const { page } = await env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${rel}${query}`, tab);
    return page;
  };
  const until = async (page, cond, ms = 15000) => {
    for (const end = Date.now() + ms; Date.now() < end; await sleep(40)) if (await page.eval(cond).catch(() => false)) return true;
    return false;
  };
  const state = async (page) => JSON.parse(await page.eval('window.centelhaJogador.estado()'));
  const notice = (page) => page.eval("(() => { const e = document.getElementById('jogador-aviso'); return e.hidden ? null : e.textContent; })()");
  const ready = async (page) => {
    if (await until(page, "document.getElementById('jogador-palco')?.hasAttribute('data-pronto') && !!window.centelhaJogador", 30000)) return true;
    problem(`o combate não abriu: ${JSON.stringify(await notice(page))}`);
    return false;
  };

  if (viewer === 'sem sessão') {
    const query = `?id=${id(0)}`;
    const page = await open(query);
    const want = `?proximo=${encodeURIComponent(`${base}${rel}${query}`)}`;
    if (!(await until(page, `location.pathname === ${JSON.stringify(`${base}entrar/`)} && location.search === ${JSON.stringify(want)}`))) problem(`não foi para entrar/${want}`);
    if (wasm.includes('centelha_mesa_jogador_bg.wasm')) problem('sem sessão a página baixou o pacote do jogador');
    return 'foi para entrar/';
  }

  ctx.session = { scenario: fakeAuth.register({ user: fakeUser('Bia') }), kind: 'valida' };
  const bank = installFakeSeat(fakeAuth);

  if (viewer === 'com sessão') {
    const reply = openedAt(43);
    const c = bank.combat(id(0), reply);
    const page = await open(`?id=${id(0)}`);
    if (!(await ready(page))) return '';
    if (c.asked.length !== 1 || c.asked[0] !== ctx.session.scenario.access) problem(`as chamadas de abrir: ${c.asked.length}`);
    if ((await notice(page)) !== null) problem('o aviso da abertura ficou');
    const s = await state(page);
    const view = JSON.parse(reply.vista);
    if (!s.desenho) problem('o desenho não ligou');
    if (s.hash !== reply.hash_visao) problem(`o hash da tela é ${s.hash}, e o da vista ${reply.hash_visao}`);
    if (JSON.stringify(s.pecas.map((p) => [p.id, p.pos])) !== JSON.stringify(view.pecas.map((p) => [p.peca, p.pos]))) problem(`as peças da tela: ${JSON.stringify(s.pecas)}`);
    const names = s.pecas.map((p) => `${p.nome}${p.minha ? '*' : ''}`).sort().join(', ');
    if (names !== 'Do grupo, Sua peça 1*, Sua peça 2*') problem(`os rótulos: ${names}`);
    if (JSON.stringify(s.portas) !== JSON.stringify(view.portas.map((d) => ({ muro: d.muro, aberta: d.estado === 'aberta' })))) problem(`as portas: ${JSON.stringify(s.portas)}`);
    if (s.tick !== view.tick || (await page.eval("document.getElementById('jogador-tick-n').textContent")) !== String(view.tick)) problem(`o Tick da tela é ${s.tick}`);
    const rows = await page.eval("[...document.querySelectorAll('#jogador-fita tbody th')].map((e) => e.textContent)");
    if ([...rows].sort().join(', ') !== 'Do grupo, Sua peça 1, Sua peça 2') problem(`a fita tem ${JSON.stringify(rows)}`);
    // o clique numa peça sua a escolhe
    await page.eval("document.getElementById('jogador-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    const frame = () => page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
    await frame();
    const mine = s.pecas.find((p) => p.minha);
    const box = await page.eval("(() => { const r = document.getElementById('jogador-tela').getBoundingClientRect(); return [r.x, r.y]; })()");
    const at = JSON.parse(await page.eval(`window.centelhaJogador.peca(${mine.id})`));
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: box[0] + at[0], y: box[1] + at[1], button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1, buttons: type === 'mousePressed' ? 1 : 0 });
    await frame();
    const text = await page.eval("document.getElementById('jogador-escolhida').textContent");
    if ((await state(page)).escolhida !== mine.id || text !== `Escolhida: ${mine.nome}.`) problem(`o clique na peça ${mine.nome} deu ${JSON.stringify(text)}`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
    // a peça do Mestre à vista e a marca do que saiu dela
    const withMark = Array.from({ length: 48 }, (_, n) => openedAt(n)).find((r) => JSON.parse(r.vista).marcas.length);
    bank.combat(id(1), withMark);
    const other = await open(`?id=${id(1)}`);
    if (!(await ready(other))) return '';
    const marks = (await state(other)).marcas;
    const label = await other.eval("[...document.querySelectorAll('.jogador-marca')].map((e) => e.dataset.nome)");
    const tick = JSON.parse(withMark.vista).marcas[0].tick;
    if (marks[0] !== `Desconhecido: visto por último no Tick ${tick}` || JSON.stringify(label) !== JSON.stringify(marks)) problem(`as marcas: ${JSON.stringify([marks, label])}`);
    const pkgs = [...new Set(wasm)].sort();
    if (JSON.stringify(pkgs) !== JSON.stringify(['centelha_mesa_jogador_bg.wasm', 'centelha_web_bg.wasm'])) problem(`WebAssembly baixado: ${JSON.stringify(pkgs)}`);
    return `hash ${s.hash}, ${s.pecas.length} peças`;
  }

  if (viewer === 'não abre') {
    const good = openedAt(43);
    const nobody = 'Este combate não existe, ou você não está na mesa dele.';
    const cases = [
      ['sem o ?id=', '', null, 'Combate não informado.', 0],
      ['com o ?id= torto', '?id=../x', null, 'Combate não informado.', 0],
      ['o combate que não existe', `?id=${id(9)}`, null, nobody, 0],
      ['o que não começou', `?id=${id(1)}`, [{ ...good, vista: null }], 'O combate ainda não começou.', 1],
      ['sem o mapa', `?id=${id(2)}`, [{ ...good, mapa: null }], 'O combate ainda não começou.', 1],
      ['a sessão recusada', `?id=${id(3)}`, [{ status: 401, json: {} }], 'O combate não abriu: a sessão acabou ou não vale mais, entre de novo.', 1],
      ['o hash que não casa', `?id=${id(4)}`, [{ ...good, hash_visao: '0000000000000000' }], 'O combate não abriu: o que o servidor mandou não bate com o que ele guardou. Recarregue a página.', 2],
    ];
    for (const [why, query, replies, want, calls] of cases) {
      const c = replies ? bank.combat(query.slice(4), ...replies) : null;
      const page = await open(query);
      if (!(await until(page, `document.getElementById('jogador-aviso')?.textContent === ${JSON.stringify(want)}`))) problem(`${why}: o aviso é ${JSON.stringify(await notice(page))}`);
      if (await page.eval("document.getElementById('jogador-palco').hasAttribute('data-pronto')")) problem(`${why}: a tela abriu assim mesmo`);
      if (c && c.asked.length !== calls) problem(`${why}: ${c.asked.length} chamadas`);
      await page.send('Page.navigate', { url: 'about:blank' });
    }
    return `${cases.length} casos`;
  }

  if (viewer === 'abre na segunda') {
    const c = bank.combat(id(0), openedAt(43, { hash_visao: '0000000000000000' }), openedAt(44));
    const page = await open(`?id=${id(0)}`);
    if (!(await ready(page))) return '';
    if (c.asked.length !== 2 || (await state(page)).hash !== openedAt(44).hash_visao) problem(`${c.asked.length} chamadas, hash ${(await state(page)).hash}`);
    return 'duas chamadas';
  }

  if (viewer === 'lugares') {
    for (const [n, me, want] of [[0, null, 'Você está só assistindo a este combate.'], [1, 9, 'Você ainda não tem peça neste combate.'], [2, 7, '']]) {
      bank.combat(id(n), openedAt(43, { eu: me }));
      const page = await open(`?id=${id(n)}`);
      if (!(await ready(page))) return '';
      const text = await page.eval("document.getElementById('jogador-lugar').textContent");
      if (text !== want) problem(`o lugar de quem é ${me}: ${JSON.stringify(text)}`);
      if ((await state(page)).pecas.some((p) => p.minha) !== (me === 7)) problem(`as peças de quem é ${me}`);
      await page.send('Page.navigate', { url: 'about:blank' });
    }
    return 'três lugares';
  }

  if (viewer === 'canário') {
    const good = openedAt(44);
    const foe = JSON.parse(good.vista).pecas.find((p) => !('dono' in p) && !p.aliado).peca;
    bank.combat(id(0), { ...good, anotacao: CANARY, avisos: [{ seq: 1, peca: 7, texto: CANARY }], aparencias: [{ numero: foe, nome: 'Lobo', arte: null, nota: CANARY }, { numero: 5, nome: CANARY, arte: CANARY }] });
    const page = await open(`?id=${id(0)}`);
    if (!(await ready(page))) return '';
    await page.eval('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => ok(true))))');
    if (!(await state(page)).pecas.some((p) => p.nome === 'Lobo')) problem('o nome que o Mestre deu não aparece');
    const all = await page.eval("document.documentElement.outerHTML + window.centelhaJogador.estado() + JSON.stringify(Object.entries(localStorage)) + JSON.stringify(Object.entries(sessionStorage))");
    if (all.includes(CANARY)) problem(`o que não devia chegar apareceu: ${JSON.stringify(all.slice(Math.max(0, all.indexOf(CANARY) - 80), all.indexOf(CANARY) + 60))}`);
    if (ctx.messages.some((m) => m.includes(CANARY))) problem('o console mostra o que não devia chegar');
    return 'nada passou';
  }
  return '';
}
