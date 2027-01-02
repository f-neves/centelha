// As entradas da página `mesa/jogador/` na Prova 2 (tarefa 145): o combate da mesa do lado do jogador. A página pede login e
// abre `?id=<uuid>` pela função do banco `grid_abrir_do_jogador`, que aqui é de mentira, em `http://127.0.0.1`, com as
// vistas e os mapas dos jogadores das fixtures da mesa do motor. Nenhum pedido sai da máquina e nenhuma conta é de
// verdade. As entradas `sem sessão`, `com sessão`, `ao vivo`, `joga`, `encerrado`, `canário` e `imagem` rodam o pacote publicado; as outras, o de prova
// (`dist-prova/`), que tem também `centelhaJogador.hashDaVista()`. O que cada entrada prova:
//
//   sem sessão      a página manda para `entrar/?proximo=<caminho com a consulta>` e não baixa o pacote dela;
//   com sessão      o combate do passo 43 para o jogador 7: uma chamada só, com o token da sessão; o hash da vista é o da
//                   fixture; a vista inicial mostra as peças do grupo; a cena tem as peças da vista, com o rótulo de cada uma ("Sua peça 1", "Do grupo"), as marcas
//                   e as portas; a fita só tem as peças do grupo; o clique escolhe a peça; e o WebAssembly baixado é o
//                   comum e o do jogador, e nenhum do Mestre;
//   não abre        o endereço sem combate, o combate que não existe ou de outra mesa (a mesma frase), o combate que não
//                   começou, a sessão recusada, e o hash que não casa (pede de novo uma vez e não desenha);
//   abre na segunda o hash que não casa na primeira resposta e casa na segunda;
//   lugares         quem só assiste (sem número na mesa) e quem ainda não tem peça: a frase de cada um;
//   ao vivo         o que chega pelo canal: a peça do grupo que anda pelo caminho narrado, o lote que chega com ela ainda
//                   andando, a marca do que sumiu, o nome que o Mestre deu e a escolha que fica; e o Tick que fecha: a do
//                   grupo anda pela ordem dela, e a outra aparece no lugar novo, sem trajeto;
//   queda           a rede do canal cortada por 10 s: a tela segue tentando e volta poucos segundos depois, com o que perdeu;
//   quedas do ensaio
//                   o navegador sem rede por 2 s e por 10 s, com o socket derrubado e com ele de pé, como no ensaio em
//                   produção: o canal volta logo depois da rede, sem recarregar;
//   em dia          o que se perde: o lote que falta (pede só dali em diante), o que passou calado (o pulso traz), o mapa
//                   sem o texto, o hash que não casa e a volta ao começo (abre de novo), a rede que cai (o aviso) e volta,
//                   o canal que a plataforma recusa e o que cai;
//   revelar         o Mestre revela a porta secreta à vista do grupo: o mapa novo chega antes do lote e entra com ele; e o mapa
//                   que se perde: a tela fica no desenho de antes, sem aceitar gesto, até o banco trazer o mapa;
//   joga            os gestos com o ponteiro, no pacote publicado: andar, abrir a porta, virar, a ordem do Tick, seguir e ir de
//                   encontro, e parar pelo botão da peça escolhida; a prévia de cada um; a intenção byte a byte, um pedido por gesto, com id próprio; a peça só anda
//                   quando a mudança chega; a rota que o servidor corta em algo que o grupo não vê, com a frase da parada e sem o motivo; e nenhum gesto com a peça dos outros nem para quem só assiste;
//   caminho         na luta, Shift e clique põe os pontos de passagem e o clique comum manda uma ordem só, por todos; Esc tira o
//                   último; a dica cabe numa linha e não move o tabuleiro; e o mesmo pelo teclado, só com a peça própria;
//   gestos          os gestos inteiros do `gestos-do-tabuleiro.mjs`, como os usa quem conduz a página publicada: andar, abrir a
//                   porta, virar, a ordem com pontos de passagem, seguir, ir de encontro, parar e fechar depressa;
//   tela cheia      o `p2-tela-cheia.mjs`: o tabuleiro cobre a janela, com e sem a tela cheia do navegador, e sair devolve a página;
//   outra coisa     o `p2-outra-coisa.mjs`: o pedido ao Mestre, o preço que chega sem mexer em nada, o Confirmar e o Desistir;
//   ficha           o `p2-ficha-da-peca.mjs`: o dono abre a ficha resumida pela própria peça, e todo "não" do banco dá a mesma
//                   caixa;
//   janela          o `p2-passar-pela-janela.mjs`: passar por ela no mesmo nível, com o chão de lá fora da vista, e a alta demais;
//   porta destacada
//                   duas portas abertas, uma folha na frente da outra: a moldura fica na que recebe o clique, e a porta
//                   secreta que quem joga não conhece nunca a leva;
//   encerrado       o Mestre encerra o combate: o aviso, e nenhum gesto vale; reabre, e valem de novo; o último lote chega depois
//                   do aviso, e a tela o busca antes de se fechar; o aviso que se perde: a recusa leva a tela a conferir; e
//                   quem abre depois já o vê encerrado;
//   respostas       o que cada resposta da mesa faz: a recusa, a fila ocupada (de novo, com o mesmo id),
//                   pedidos demais, a rede que cai, a mudança que demora e o gesto durante a espera;
//   apoios          o `p2-apoios.mjs`: uma criatura na parede e uma no teto, pela vista, e as marcas delas quando somem;
//   objetos         o `p2-objetos.mjs`: o menu do objeto diz só o que se vê dele;
//   canário         o servidor manda o que não devia (um nome para uma peça fora da vista, campos a mais com o texto de
//                   uma anotação): nada disso aparece na página, no estado da tela, no console nem no que o navegador
//                   guarda.
//   imagem          a imagem da criatura na peça sai só do nome à mostra: sem nome e com um nome qualquer, a página faz os mesmos
//                   pedidos (a lista, igual para todos) e nenhuma imagem; com o nome da criatura, ela aparece; trocado ou
//                   escondido o nome, some; mostrado de novo, volta sem outro pedido; e a imagem que falha deixa a peça como era.
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fakeUser } from './p2-sessao.mjs';
import { KEEP_SOCKETS, OFFLINE_ERROR, installFakeMesa, rehearseDrops } from './p2-mesa-rede.mjs';
import { HOW, playerGestures, readMenu } from './gestos-do-tabuleiro.mjs';
import { checkFitaStays } from './p2-fita-parada.mjs';
import { checkLitDoors, checkNoLitWall } from './p2-porta-destacada.mjs';
import { checkPhoneBoard } from './p2-tabuleiro-no-celular.mjs';
import { checkDrawer, checkFullScreen } from './p2-tela-cheia.mjs';
import { checkPull, checkTrace } from './p2-tracar-caminho.mjs';
import { LIST, WOLF, XORN, photograph, pictureRequests } from './p2-imagem-na-peca.mjs';
import { checkMenu } from './p2-menu.mjs';
import { PLAYER_CLIMBS, PLAYER_HOLDS, checkHoldMarks, checkHolds, checkPlayerClimb } from './p2-apoios.mjs';
import { checkPlayerBlow, checkPlayerObjects } from './p2-objetos.mjs';
import { checkWindow } from './p2-passar-pela-janela.mjs';
import { checkStrike } from './p2-golpear-porta.mjs';
import { checkOwnSheet, installFakeSheets } from './p2-ficha-da-peca.mjs';
import { checkPlayerAsk, installFakePetitions } from './p2-outra-coisa.mjs';

export const PLAYER_REL = 'mesa/jogador/';
const VIEWERS = ['sem sessão', 'com sessão', 'não abre', 'abre na segunda', 'lugares', 'ao vivo', 'em dia', 'queda', 'quedas do ensaio', 'revelar', 'ação', 'joga', 'caminho', 'traçar', 'gestos', 'tela cheia', 'gaveta', 'menu', 'janela', 'golpear', 'objetos', 'apoios', 'vida', 'outra coisa', 'porta destacada', 'encerrado', 'respostas', 'canário', 'imagem', 'celular', 'ficha'];
/** As entradas do pacote publicado; as outras usam o de prova. */
const PUBLISHED = ['sem sessão', 'com sessão', 'ao vivo', 'joga', 'caminho', 'traçar', 'gestos', 'tela cheia', 'gaveta', 'encerrado', 'canário', 'imagem'];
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

/** O que se diz quando a mesa manda algo que a página não conhece; no aviso, o botão vem junto. */
const OLD_PAGE = 'Esta página é mais antiga que a mesa: recarregue para continuar.';
/** A mesma resposta de um servidor mais novo que a página: a vista traz um campo que ela não tem. */
const newerThan = (reply) => ({ ...reply, vista: JSON.stringify({ ...JSON.parse(reply.vista), novidade: true }) });

const installed = new WeakMap();
// O servidor de contas falso é um só para todas as abas, e a prova da página `personagem/` registra uma rota que responde 204
// a qualquer função do banco. Sem isto, a ordem das abas decidia quem respondia (a falha "erro 204" do CI).
const FIRST = { first: true };

/** O lote do passo `step` da partida das fixtures, com o hash da vista depois dele. */
const batchAt = (step) => { const { lote, hash_visao } = read(`lotes/${String(step).padStart(2, '0')}.json`).resposta; return { lote: JSON.stringify(lote), hash_visao }; };

/**
 * O banco de mentira: cada combate tem a fila das respostas de abrir (a última se repete), o que mudou depois da primeira
 * (os lotes, os nomes e o mapa) e os pedidos que chegaram.
 */
function installFakeSeat(fakeAuth) {
  if (installed.has(fakeAuth)) return installed.get(fakeAuth);
  const mesa = installFakeMesa(fakeAuth);
  const combats = new Map();
  const find = (entry, session) => {
    const c = combats.get(JSON.parse(entry.body).p_combate);
    if (!session) return { bad: { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } } };
    return c ? { c } : { bad: { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'combate_inexistente' } } };
  };
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_abrir_do_jogador', ({ entry, session }) => {
    const { c, bad } = find(entry, session);
    if (bad) return bad;
    c.asked.push(entry.token);
    const out = c.replies.length > 1 ? c.replies.shift() : c.replies[0];
    return out.status ? out : { status: 200, json: out };
  }, FIRST);
  // como o `grid_lotes_do_jogador` do banco: os lotes depois do `p_aseq`, os nomes e o mapa só se são outros
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_lotes_do_jogador', async ({ entry, session }) => {
    const { c, bad } = find(entry, session);
    if (bad) return bad;
    const q = JSON.parse(entry.body);
    c.pages.push(q);
    const fault = c.faults.shift();
    if (fault === 'network') return { truncated: true };
    // `hold`: a resposta fica no ar até a prova a soltar
    if (fault?.hold) await fault.hold;
    else if (fault) return fault;
    const again = c.restart || q.p_aseq > c.aseq;
    c.restart = false;
    return { status: 200, json: { aseq: c.aseq, nseq: c.nseq, ate: c.aseq, mais: false, recomecar: again, lotes: again ? [] : c.batches.filter((b) => b.aseq > q.p_aseq), aparencias: q.p_nseq < c.nseq ? c.names : null, mseq: c.map.m, mapa: q.p_mseq === c.map.m ? null : c.map, ...(c.closed === null ? {} : { encerrado: c.closed }), nota: CANARY } };
  }, FIRST);
  // a jogada: a fila das respostas (`{ok:true}` se vazia), e o que cada pedido trouxe
  fakeAuth.route('POST', (p, q) => p === '/functions/v1/mesa-intencao' && q?.acao === 'jogada', async ({ entry, session }) => {
    const c = combats.get(entry.query.combate);
    if (!session) return { status: 401, json: { erro: 'jwt_invalido' } };
    if (!c) return { status: 404, json: { erro: 'combate_inexistente' } };
    c.plays.push({ id: entry.query.id, body: entry.body, token: entry.token });
    const out = c.answers.shift() ?? { ok: true };
    if (out === 'network') return { truncated: true };
    if (out.hold) await out.hold;
    return out.status ? out : { status: 200, json: out.hold ? { ok: true } : out };
  }, FIRST);
  const control = {
    combat: (id, ...replies) => {
      const first = replies.find((r) => r.vista) ?? {};
      const channel = mesa.channel(id);
      const c = {
        replies, channel, asked: [], pages: [], plays: [], answers: [], faults: [], batches: [], names: [], restart: false, closed: null,
        aseq: first.aseq ?? 0, nseq: first.nseq ?? 0, map: first.mapa ?? { m: 1, a: 0, t: '{}' },
        /** O passo `step` entra no banco e no canal. `quiet`: sem mensagem; `bare`: a mensagem sem o texto; `hash`: outro hash na mensagem. */
        push: (step, { quiet = false, bare = false, hash = null } = {}) => {
          const b = batchAt(step);
          c.aseq += 1;
          c.batches.push({ aseq: c.aseq, ...b });
          if (!quiet) channel.send('lote', { a: c.aseq, h: hash ?? b.hash_visao, n: c.nseq, ...(bare ? {} : { l: b.lote }), id: CANARY });
          return b.hash_visao;
        },
        /** O Mestre encerrou o combate, ou o reabriu: anda a conta dos nomes, sem mudar nenhum. `quiet`: o aviso se perde. */
        close: (closed, { quiet = false } = {}) => { c.closed = closed; c.nseq += 1; if (!quiet) channel.send('combate', { e: closed, a: c.aseq, n: c.nseq, id: CANARY }); },
        /** O Mestre deu nomes: a mensagem só tem o número. */
        rename: (names) => { c.nseq += 1; c.names = names; channel.send('aparencia', { n: c.nseq, id: CANARY }); },
      };
      combats.set(id, c);
      return c;
    },
  };
  installed.set(fakeAuth, control);
  return control;
}

export async function checkPlayerPart(env, rel, ctx, viewer) {
  try {
    const told = await runPlayerPart(env, rel, ctx, viewer);
    // a lista dos combates, encerrar e reabrir são do Mestre: esta página nunca os pede
    const asked = ctx.session ? env.fakeAuth.requestsFor(ctx.session.scenario.access).filter((r) => /grid_(combates_|encerrar_|mostrar_)/.test(r.path)).map((r) => r.path) : [];
    if (asked.length) ctx.problems.push(`${rel} ${viewer}: o jogador pediu os combates do Mestre: ${asked}`);
    return told;
  } finally {
    // o aviso de desempenho do SwiftShader, do navegador da prova (o mesmo que a prova do `mesa/combate/` tira), e as
    // respostas de erro que a entrada `não abre` manda de propósito
    const drop = viewer === 'não abre' || viewer === 'em dia' || viewer === 'respostas' || viewer === 'encerrado' ? /GPU stall due to ReadPixels|Failed to load resource: .*(\/rpc\/grid_(abrir|lotes)_do_jogador|\/functions\/v1\/mesa-intencao)/ : /GPU stall due to ReadPixels/;
    // a imagem que a prova recusa de propósito
    if (viewer === 'imagem') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/ERR_BLOCKED_BY_CLIENT/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    if (viewer === 'outra coisa') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_pedidos/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    if (viewer === 'ficha') for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_ficha_da_peca/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
    for (let i = ctx.messages.length - 1; i >= 0; i--) if (drop.test(ctx.messages[i]) || (viewer === 'quedas do ensaio' && OFFLINE_ERROR.test(ctx.messages[i]))) ctx.messages.splice(i, 1);
  }
}

async function runPlayerPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  const problem = (m) => ctx.problems.push(`${rel} ${viewer}: ${m}`);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const id = (n) => `00000000-0000-4000-8000-00000145${String(VIEWERS.indexOf(viewer) * 10 + n).padStart(4, '0')}`;
  const wasm = [];
  const published = PUBLISHED.includes(viewer);
  if (!published && !existsSync(join(env.proofDir, 'pkg/centelha_mesa_jogador_bg.wasm'))) {
    problem(`falta o pacote de prova em ${env.proofDir}: monte o site com \`cargo xtask site\``);
    return '';
  }
  const { origin } = published ? env.server : env.proofServer;
  // `fast`: o pulso de 30 s vira 200 ms, e as esperas do canal, 50 ms
  const FAST = '(() => { const si = window.setInterval.bind(window); const st = window.setTimeout.bind(window); window.setInterval = (f, ms, ...a) => si(f, ms === 30000 ? 200 : ms, ...a); window.setTimeout = (f, ms, ...a) => st(f, ms === 2000 || ms === 1000 ? 50 : ms, ...a); })();';
  const open = async (query, { fast = false, soon = false, sockets = false } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    if (sockets) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: KEEP_SOCKETS });
    await tab.send('Network.enable');
    if (fast) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: FAST });
    // `soon`: a prova escolhe, com a página já aberta, o prazo (`__cedo`) que passa a acabar em 400 ms
    if (soon) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: `(() => { const st = window.setTimeout.bind(window); window.setTimeout = (f, ms, ...a) => st(f, ms === window.__cedo ? 400 : ms, ...a); })();` });
    tab.on('Network.requestWillBeSent', (p) => {
      const file = p.request.url.split('?')[0];
      if (file.includes('/pkg/') && file.endsWith('.wasm')) wasm.push(file.split('/').pop());
    });
    const { page } = await env.openWithIslands(env.contextId, ctx, `${origin}${base}${rel}${query}`, tab);
    return page;
  };
  // os gestos do tabuleiro, os mesmos de quem conduz a página publicada
  const gestures = playerGestures({ problem, proof: true });
  const { until, state, frame, box, hover, tap, steady, press, said } = gestures;
  const notice = (page) => page.eval("(() => { const e = document.getElementById('jogador-aviso'); return e.hidden ? null : e.textContent; })()");
  const ready = async (page) => {
    if (await until(page, "document.getElementById('jogador-palco')?.hasAttribute('data-pronto') && !!window.centelhaJogador", 30000)) return true;
    problem(`o combate não abriu: ${JSON.stringify(await notice(page))}`);
    return false;
  };

  const wait = async (cond, ms = 10000) => { for (const end = Date.now() + ms; Date.now() < end; await sleep(20)) if (await cond()) return true; return false; };
  const place = (s) => JSON.stringify(s.pecas.map((p) => [p.id, p.pos]).sort());
  const viewOf = (step) => JSON.stringify(read(`vistas/${step}.json`).resposta.vista.pecas.map((p) => [p.peca, p.pos]).sort());
  // o canal entrou, e a conferência da entrada chegou ao banco
  const live = async (page, c) => { const ok = await wait(() => c.channel.liveSockets === 1 && c.pages.length >= 1); if (!ok) problem(`o canal não entrou: ${c.channel.joins.length} entradas, ${c.pages.length} conferências`); await frame(page); return ok; };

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

  const spot = async (page, expr) => { const at = await gestures.point(page, expr); if (!at) problem(`${expr} está fora da tela`); return at; };
  // o que não ficou à vista já é problema: a prova segue com o ponteiro fora do tabuleiro
  const OUT = { x: 2, y: 2 };
  const seek = async (page, expr, ok) => (await gestures.seek(page, expr, ok)) ?? OUT;
  const seekPiece = async (page, n) => (await gestures.seekPiece(page, n)) ?? OUT;
  const seekGoal = async (page, expr) => (await gestures.seekGoal(page, expr)) ?? OUT;
  const shown = (page, what) => page.eval(`!document.getElementById('jogador-${what}').hidden`);
  const table = async (n, step, extra = {}, options = {}) => {
    const c = bank.combat(id(n), openedAt(step, extra));
    const page = await open(`?id=${id(n)}`, options);
    if (!(await ready(page)) || !(await live(page, c))) return {};
    await page.eval("document.getElementById('jogador-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await frame(page);
    return { c, page, view: JSON.parse(c.replies[0].vista) };
  };
  const wants = (n) => read(`previa/${n}.json`).intencao;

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
    if (!(await page.eval("(() => { const d = document.querySelector('.mesa-ajuda'); return !!d && !d.open && d.querySelectorAll('li').length >= 8; })()"))) problem('a ajuda recolhida não está na página');
    // o publicado não mostra o hash nem os números de controle
    const inner = await page.eval("JSON.stringify([...Object.keys(JSON.parse(window.centelhaJogador.estado())), ...Object.keys(window.centelhaJogador)])");
    if (/hash|aseq|nseq|mseq/.test(inner)) problem(`o pacote publicado mostra ${inner}`);
    if (JSON.stringify(s.pecas.map((p) => [p.id, p.pos])) !== JSON.stringify(view.pecas.map((p) => [p.peca, p.pos]))) problem(`as peças da tela: ${JSON.stringify(s.pecas)}`);
    const names = s.pecas.map((p) => `${p.nome}${p.minha ? '*' : ''}`).sort().join(', ');
    if (names !== 'Do grupo, Sua peça 1*, Sua peça 2*') problem(`os rótulos: ${names}`);
    if (JSON.stringify(s.portas) !== JSON.stringify(view.portas.map((d) => ({ muro: d.muro, aberta: d.estado === 'aberta' })))) problem(`as portas: ${JSON.stringify(s.portas)}`);
    if (s.tick !== view.tick || (await page.eval("document.getElementById('jogador-tick-n').textContent")) !== String(view.tick)) problem(`o Tick da tela é ${s.tick}`);
    const rows = await page.eval("[...document.querySelectorAll('#jogador-fita tbody th')].map((e) => e.textContent)");
    if ([...rows].sort().join(', ') !== 'Do grupo, Sua peça 1, Sua peça 2') problem(`a fita tem ${JSON.stringify(rows)}`);
    // os nomes curtos ficam à vista em cima das peças, sem o sinal da escondida, que é só do Mestre
    const NAMES = "[...document.querySelectorAll('.grid-nome')].filter((e) => !e.hidden).map((e) => `${e.dataset.nome}${e.hasAttribute('data-oculta') ? ' (escondida)' : ''}`).sort().join(', ')";
    let above = '';
    for (let i = 0; i < 60 && above !== 'Do grupo, Sua peça 1, Sua peça 2'; i += 1) { await frame(page); above = await page.eval(NAMES); }
    if (above !== 'Do grupo, Sua peça 1, Sua peça 2') problem(`os nomes em cima das peças: ${above}`);
    // a vista inicial mostra as peças do grupo: o ponteiro no meio de cada uma a acha, sem girar a câmera
    await page.eval("document.getElementById('jogador-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await frame(page);
    // (no passo 7, a parede do meio tampava a peça do jogador na câmera de antes)
    bank.combat(id(2), openedAt(7));
    const wall = await open(`?id=${id(2)}`);
    if (!(await ready(wall))) return '';
    await wall.eval("document.getElementById('jogador-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await frame(wall);
    for (const [tab, seen] of [[page, view], [wall, read('vistas/07.json').resposta.vista]]) {
      for (const p of seen.pecas.filter((q) => 'dono' in q)) {
        const at = await spot(tab, `peca(${p.peca})`);
        if (at && (await hover(tab, at)).sob !== p.peca) problem(`na vista inicial do Tick ${seen.tick}, a peça ${p.peca} do grupo está tampada`);
      }
    }
    await wall.send('Page.navigate', { url: 'about:blank' });
    // o clique numa peça sua a escolhe
    await page.eval("document.getElementById('jogador-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await frame(page);
    const mine = s.pecas.find((p) => p.minha);
    const corner = await page.eval("(() => { const r = document.getElementById('jogador-tela').getBoundingClientRect(); return [r.x, r.y]; })()");
    const at = JSON.parse(await page.eval(`window.centelhaJogador.peca(${mine.id})`));
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: corner[0] + at[0], y: corner[1] + at[1], button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1, buttons: type === 'mousePressed' ? 1 : 0 });
    await frame(page);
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
    // a cola e o WebAssembly pedidos com a versão do conteúdo: o navegador não usa o pacote de antes da publicação
    const versions = await page.eval("performance.getEntriesByType('resource').map((r) => r.name.match(/centelha_mesa_jogador(?:\\.js|_bg\\.wasm)(.*)$/)?.[1]).filter((v) => v !== undefined)");
    if (versions.length !== 2 || versions[0] !== versions[1] || !/^\?v=[0-9a-f]{16}$/.test(versions[0])) problem(`a versão no endereço do pacote: ${JSON.stringify(versions)}`);
    if (JSON.stringify(pkgs) !== JSON.stringify(['centelha_mesa_jogador_bg.wasm', 'centelha_web_bg.wasm'])) problem(`WebAssembly baixado: ${JSON.stringify(pkgs)}`);
    return `${s.pecas.length} peças`;
  }

  if (viewer === 'celular') {
    const { page } = await table(0, 43);
    if (!page) return '';
    await checkPhoneBoard({ page, stage: 'jogador-palco', near: ['jogador-fala', 'jogador-escolhida'], far: 'jogador-fita-titulo', notices: ['jogador-aviso', 'jogador-rede'], problem });
    return 'o tabuleiro inteiro na janela do celular';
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
      ['a vista com o que a página não conhece', `?id=${id(5)}`, [newerThan(good)], `${OLD_PAGE}Recarregar`, 1],
      ['a vista cortada', `?id=${id(6)}`, [{ ...good, vista: good.vista.slice(0, 40) }], 'O combate não abriu: a vista não abre: JSON malformado no byte 40.', 1],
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
    const hash = await page.eval('window.centelhaJogador.hashDaVista()');
    if (c.asked.length !== 2 || hash !== openedAt(44).hash_visao) problem(`${c.asked.length} chamadas, hash ${hash}`);
    return 'duas chamadas';
  }

  if (viewer === 'lugares') {
    for (const [n, me, want] of [[0, null, 'Você está só assistindo a este combate.'], [1, 9, 'Você ainda não tem peça neste combate. O Mestre a põe no mapa.'], [2, 7, '']]) {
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

  if (viewer === 'ao vivo') {
    const c = bank.combat(id(0), openedAt(42));
    const page = await open(`?id=${id(0)}`);
    if (!(await ready(page)) || !(await live(page, c))) return '';
    const join = c.channel.joins[0];
    if (!join.private || join.token !== ctx.session.scenario.access) problem(`a entrada no canal: ${JSON.stringify(join)}`);
    if (JSON.stringify(c.pages[0]) !== JSON.stringify({ p_combate: id(0), p_aseq: 12, p_nseq: 0, p_mseq: 1, p_limite: 200 })) problem(`a conferência da entrada: ${JSON.stringify(c.pages[0])}`);
    // o clique escolhe a peça que vai andar, e a escolha fica
    await page.eval("document.getElementById('jogador-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await frame(page);
    const walker = read('lotes/43.json').resposta.lote.narracao.find((e) => e.tipo === 'movida');
    const corner = await page.eval("(() => { const r = document.getElementById('jogador-tela').getBoundingClientRect(); return [r.x, r.y]; })()");
    const tapAt = JSON.parse(await page.eval(`window.centelhaJogador.peca(${walker.peca})`));
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, x: corner[0] + tapAt[0], y: corner[1] + tapAt[1], button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1, buttons: type === 'mousePressed' ? 1 : 0 });
    await frame(page);
    // cada quadro com alguma peça andando: onde cada uma das que interessam está na tela. A animação anda pela hora que o
    // quadro traz: aqui ela avança no máximo 40 ms de um quadro ao outro. Sem isso, a máquina que para no meio do andar
    // leva a peça do começo ao fim num quadro só, e não há caminho para ver
    const watch = (tab, ids) => tab.eval(`(() => { const raf = window.requestAnimationFrame.bind(window); let at = performance.now(), last = at; window.requestAnimationFrame = (f) => raf((ts) => { if (ts > last) { at += Math.min(ts - last, 40); last = ts; } f(at); }); window.__p2 = { andou: 0, em: ${JSON.stringify(ids)}.map(() => []) }; const go = () => { if (JSON.parse(window.centelhaJogador.estado()).andando) { window.__p2.andou += 1; ${JSON.stringify(ids)}.forEach((n, i) => { const t = window.centelhaJogador.peca(n); if (!window.__p2.em[i].includes(t)) window.__p2.em[i].push(t); }); } requestAnimationFrame(go); }; go(); })()`);
    await watch(page, [walker.peca]);
    c.push(43);
    // o lote seguinte chega com a peça ainda andando: espera ela parar, e entra
    if (!(await wait(async () => (await state(page)).andando))) problem('a peça do grupo não andou na tela');
    c.push(44);
    if (!(await wait(async () => place(await state(page)) === viewOf(44) && !(await state(page)).andando))) problem(`os lotes 43 e 44 não entraram: ${place(await state(page))}`);
    const walk = await page.eval('window.__p2');
    if (walk.andou < 2 || walk.em[0].length < 2) problem(`a peça do grupo não andou pelo caminho: ${JSON.stringify(walk)}`);
    if ((await state(page)).escolhida !== walker.peca) problem('a novidade soltou a peça escolhida');
    // o nome que o Mestre deu chega pelo aviso, que só tem o número dele
    const foe = read('vistas/44.json').resposta.vista.pecas.find((p) => !('dono' in p) && !p.aliado).peca;
    c.rename([{ numero: foe, nome: 'Lobo', arte: null }]);
    if (!(await wait(async () => (await state(page)).pecas.some((p) => p.id === foe && p.nome === 'Lobo')))) problem('o nome novo não chegou');
    // o nome dado à peça de um jogador: a dele diz que é dele, e a do colega traz só o nome; a sem nome fica como era
    const [mine] = (await state(page)).pecas.filter((p) => p.minha).map((p) => p.id);
    const mate = read('vistas/44.json').resposta.vista.pecas.find((p) => 'dono' in p && p.dono !== 7).peca;
    c.rename([{ numero: foe, nome: 'Lobo', arte: null }, { numero: mine, nome: 'Corvo', arte: null }, { numero: mate, nome: null, arte: 'x.webp' }]);
    const label = async (n) => (await state(page)).pecas.find((p) => p.id === n)?.nome;
    if (!(await wait(async () => (await label(mine)) === 'Corvo (você)'))) problem(`a peça de quem olha, com nome: ${JSON.stringify(await label(mine))}`);
    if ((await label(mate)) !== 'Do grupo') problem(`a peça do colega, só com a arte: ${JSON.stringify(await label(mate))}`);
    c.rename([{ numero: foe, nome: 'Lobo', arte: null }, { numero: mate, nome: 'Raposa', arte: null }]);
    if (!(await wait(async () => (await label(mate)) === 'Raposa')) || !(await label(mine)).startsWith('Sua peça')) problem(`o nome do colega e a peça que perdeu o nome: ${JSON.stringify([await label(mate), await label(mine)])}`);
    c.push(45);
    c.push(46);
    if (!(await wait(async () => place(await state(page)) === viewOf(46)))) problem(`os lotes 45 e 46 não entraram: ${place(await state(page))}`);
    const s = await state(page);
    if (!s.marcas.some((t) => t.startsWith('Lobo: visto por último no Tick '))) problem(`a marca do que sumiu: ${JSON.stringify(s.marcas)}`);
    if (c.asked.length !== 1 || c.pages.length !== 4) problem(`o canal trouxe tudo, e a tela perguntou ${c.pages.length} vezes e abriu ${c.asked.length}`);
    if (!(await page.eval("document.getElementById('jogador-rede').hidden"))) problem('com o canal de pé há aviso de rede');
    await page.send('Page.navigate', { url: 'about:blank' });
    // o Tick que fecha: a peça do grupo anda pela ordem dela; a outra muda de lugar, e a tela não inventa por onde
    const two = bank.combat(id(1), openedAt(16));
    const other = await open(`?id=${id(1)}`);
    if (!(await ready(other)) || !(await live(other, two))) return '';
    const was = read('vistas/16.json').resposta.vista.pecas;
    const moved = read('vistas/17.json').resposta.vista.pecas.filter((p) => { const q = was.find((o) => o.peca === p.peca); return q && JSON.stringify(q.pos) !== JSON.stringify(p.pos); });
    const [ours, theirs] = [moved.find((p) => 'dono' in p), moved.find((p) => !('dono' in p))];
    await watch(other, [ours.peca, theirs.peca]);
    two.push(17);
    if (!(await wait(async () => place(await state(other)) === viewOf(17) && !(await state(other)).andando && (await other.eval('window.__p2.andou')) > 1))) problem(`o Tick fechado não entrou: ${place(await state(other))}`);
    const tick = await other.eval('window.__p2');
    if (tick.em[0].length < 3 || tick.em[1].length !== 1) problem(`no Tick, a peça do grupo passou por ${tick.em[0].length} lugares, e a outra por ${tick.em[1].length}`);
    return `${walk.andou} e ${tick.andou} quadros andando`;
  }

  if (viewer === 'queda') {
    const { c, page } = await table(0, 44);
    if (!page) return '';
    const note = () => page.eval("(() => { const e = document.getElementById('jogador-rede'); return e.hidden ? null : e.textContent; })()");
    // a rede do canal cai por 10 s, e a tela volta poucos segundos depois dela, com o que perdeu e sem o aviso
    c.channel.cut(true);
    if (!(await wait(async () => (await note()) === 'Sem tempo real: a mesa confere a cada 30 s.', 6000))) problem(`sem canal, a tela diz ${JSON.stringify(await note())}`);
    await sleep(5000);
    const want = c.push(45);
    await wait(() => c.channel.tries >= 4, 6000);
    if (c.channel.tries < 4) problem(`com a rede fora, a tela tentou ${c.channel.tries} vezes`);
    c.channel.cut(false);
    const back = Date.now();
    if (!(await wait(() => c.channel.liveSockets === 1, 10000))) problem('o canal não voltou depois da rede');
    const took = Date.now() - back;
    if (!(await wait(async () => (await note()) === null && (await page.eval('window.centelhaJogador.hashDaVista()')) === want, 5000))) problem(`depois da volta, a tela diz ${JSON.stringify(await note())}`);
    // o navegador diz que a rede voltou: na hora
    c.channel.cut(true);
    await sleep(600);
    c.channel.cut(false);
    await page.eval("window.dispatchEvent(new Event('online'))");
    if (!(await wait(() => c.channel.liveSockets === 1, 2500))) problem('com o aviso do navegador, o canal não voltou na hora');
    return `${c.channel.tries} tentativas sem rede, de volta em ${took} ms`;
  }

  if (viewer === 'quedas do ensaio') {
    const { c, page } = await table(0, 44, {}, { sockets: true });
    if (!page) return '';
    return rehearseDrops({ page, channel: c.channel, problem, change: (n) => { const want = c.push(45 + n); return () => page.eval(`document.getElementById('jogador-rede').hidden && window.centelhaJogador.hashDaVista() === ${JSON.stringify(want)}`); } });
  }

  if (viewer === 'em dia') {
    const hash = (page) => page.eval('window.centelhaJogador.hashDaVista()');
    const note = (page) => page.eval("(() => { const e = document.getElementById('jogador-rede'); return e.hidden ? null : e.textContent; })()");
    const fresh = async (n, step, options) => { const c = bank.combat(id(n), openedAt(step)); if (options?.plan) c.channel.planJoins(...options.plan); const page = await open(`?id=${id(n)}`, options); return { c, page, ok: await ready(page) }; };
    const reach = async (page, want, why) => { if (!(await wait(async () => (await hash(page)) === want))) problem(`${why}: a tela está em ${await hash(page)}, e devia estar em ${want}`); };
    // o lote que falta: o canal traz o 46 sem o 45
    let { c, page, ok } = await fresh(0, 44);
    if (!ok || !(await live(page, c))) return '';
    c.push(45, { quiet: true });
    await reach(page, c.push(46), 'o lote que faltava');
    if (c.pages.at(-1).p_aseq !== 12 || c.asked.length !== 1) problem(`pediu desde ${c.pages.at(-1).p_aseq}, e abriu ${c.asked.length} vezes`);
    // a mensagem sem o texto, e o mapa sem o texto: busca, e o pedido seguinte diz o mapa que tem
    await reach(page, c.push(47, { bare: true }), 'o lote sem o texto');
    c.map = { m: 2, a: c.aseq, t: c.map.t };
    c.channel.send('mapa', { m: 2, a: c.aseq });
    if (!(await wait(() => c.pages.length >= 4))) problem('o mapa sem o texto não foi buscado');
    c.channel.send('aparencia', { n: 9 });
    if (!(await wait(() => c.pages.at(-1).p_mseq === 2))) problem(`o pedido diz o mapa ${c.pages.at(-1).p_mseq}, e a tela já tem o 2`);
    await page.send('Page.navigate', { url: 'about:blank' });

    // o hash que não casa: abre de novo e segue
    ({ c, page, ok } = await fresh(1, 44));
    if (!ok || !(await live(page, c))) return '';
    c.push(45, { hash: '0000000000000000' });
    if (!(await wait(async () => (await hash(page)) === batchAt(45).hash_visao))) problem('o lote de hash errado: a tela não se refez pelo banco');
    // o banco não guarda mais os lotes: a vista inteira de novo
    c.push(46, { quiet: true });
    c.replies.splice(0, c.replies.length, openedAt(46, { aseq: 14 }));
    c.restart = true;
    c.channel.send('aparencia', { n: 9 });
    await reach(page, batchAt(46).hash_visao, 'a volta ao começo');
    if (c.asked.length !== 2) problem(`a volta ao começo abriu ${c.asked.length} vezes`);
    await page.send('Page.navigate', { url: 'about:blank' });

    // o que o canal não disse, o pulso traz; a rede que cai vira aviso, e o aviso sai quando ela volta
    ({ c, page, ok } = await fresh(2, 44, { fast: true }));
    if (!ok || !(await live(page, c))) return '';
    await reach(page, c.push(45, { quiet: true }), 'o pulso');
    c.faults.push(...Array(200).fill('network'));
    if (!(await wait(async () => (await note(page)) === 'O combate não está em dia: sem conexão com a mesa.'))) problem(`sem rede, o aviso é ${JSON.stringify(await note(page))}`);
    if ((await hash(page)) !== batchAt(45).hash_visao) problem('sem rede, a tela mudou');
    c.faults.length = 0;
    if (!(await wait(async () => (await note(page)) === null))) problem(`a rede voltou, e o aviso ficou: ${JSON.stringify(await note(page))}`);
    // o canal cai: a tela reentra e traz o que perdeu
    c.channel.dropSockets();
    if (!(await wait(() => c.channel.joins.length === 2))) problem('o canal que caiu não voltou');
    await reach(page, c.push(46, { quiet: true }), 'depois da queda');
    await page.send('Page.navigate', { url: 'about:blank' });

    // a plataforma recusa o canal: o aviso discreto, e o pulso sozinho mantém a tela em dia
    ({ c, page, ok } = await fresh(3, 44, { fast: true, plan: ['unauthorized', 'unauthorized', 'unauthorized', 'unauthorized'] }));
    if (!ok) return '';
    if (!(await wait(async () => (await note(page)) === 'Sem tempo real: a mesa confere a cada 30 s.'))) problem(`sem canal, o aviso é ${JSON.stringify(await note(page))}`);
    await reach(page, c.push(45), 'sem canal');
    await page.send('Page.navigate', { url: 'about:blank' });

    // a mesa ficou mais nova que a página: o aviso diz isso, a rede que cai depois não o tira, e a tela em dia tira
    ({ c, page, ok } = await fresh(4, 44, { fast: true }));
    if (!ok || !(await live(page, c))) return '';
    const old = () => page.eval("document.getElementById('jogador-aviso').hasAttribute('data-antiga')");
    c.replies.splice(0, c.replies.length, newerThan(openedAt(44)));
    // o banco não tem os lotes que faltam: toda pergunta manda abrir de novo, até a página ler
    const held = c.aseq;
    c.aseq -= 1;
    if (!(await wait(async () => (await notice(page)) === `${OLD_PAGE}Recarregar`))) problem(`a página antiga: o aviso é ${JSON.stringify(await notice(page))}`);
    // no telefone, com a página rolada até a fita, abaixo do tabuleiro, o aviso cabe na janela
    await page.send('Emulation.setDeviceMetricsOverride', { width: 375, height: 812, deviceScaleFactor: 1, mobile: true });
    await page.eval("document.getElementById('jogador-fita').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await sleep(200);
    const box = await page.eval("(() => { const r = document.getElementById('jogador-aviso').getBoundingClientRect(); return { x: r.left, y: r.top, ate: [r.right, r.bottom], janela: [innerWidth, innerHeight], rolada: scrollY }; })()");
    if (!box.rolada || box.x < 0 || Math.abs(box.y - 64) > 1 || box.ate[0] > box.janela[0] || box.ate[1] > box.janela[1]) problem(`no telefone, o aviso não fica no alto da janela: ${JSON.stringify(box)}`);
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await page.eval("document.getElementById('jogador-tela').scrollIntoView({ block: 'center', behavior: 'instant' })");
    await frame(page);
    if ((await note(page)) !== null) problem(`a página antiga: dois avisos, ${JSON.stringify(await note(page))}`);
    // nenhum gesto sai depois do aviso, e a tela repete a frase
    const mine = (await state(page)).pecas.find((p) => p.minha);
    await tap(page, await seekPiece(page, mine.id));
    await press(page, 'virar');
    await tap(page, await seekGoal(page, `tela(${mine.pos[0] - 100}, ${mine.pos[1]})`));
    if (!(await wait(async () => (await said(page)) === OLD_PAGE)) || c.plays.length) problem(`o gesto na página antiga: ${c.plays.length} pedidos, e a tela diz ${JSON.stringify(await said(page))}`);
    c.faults.push(...Array(200).fill('network'));
    if (!(await wait(async () => (await note(page)) === 'O combate não está em dia: sem conexão com a mesa.'))) problem(`sem rede, o aviso é ${JSON.stringify(await note(page))}`);
    if (!(await old())) problem('a rede que caiu tirou o aviso da página antiga');
    c.replies.splice(0, c.replies.length, openedAt(44));
    c.aseq = held;
    c.faults.length = 0;
    if (!(await wait(async () => !(await old()) && (await notice(page)) === null))) problem('a tela em dia ainda diz que é antiga');
    return 'cinco combates';
  }

  if (viewer === 'revelar') {
    const hash = (page) => page.eval('window.centelhaJogador.hashDaVista()');
    const doors = async (page) => JSON.stringify((await state(page)).portas);
    const doorsAt = (step) => JSON.stringify(read(`vistas/${step}.json`).resposta.vista.portas.map((d) => ({ muro: d.muro, aberta: d.estado === 'aberta' })));
    const before = doorsAt(47);
    const after = doorsAt(48);
    if (before === after || batchAt(48).hash_visao !== read('vistas/48.json').resposta.hash_visao) problem('o passo 48 das fixtures não revela porta nenhuma');
    const text = JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa);
    // o mapa e depois o lote, como o banco os manda
    let { c, page } = await table(0, 47);
    if (!page) return '';
    c.map = { m: 2, a: c.aseq + 1, t: text };
    c.channel.send('mapa', { ...c.map, id: CANARY });
    // o nome que chega depois do mapa faz a tela perguntar: a pergunta diz que o mapa já foi lido
    c.rename([]);
    if (!(await wait(() => c.pages.length === 2)) || c.pages[1].p_mseq !== 2) problem(`depois do mapa novo a tela diz ter o ${c.pages[1]?.p_mseq}`);
    await frame(page);
    if ((await doors(page)) !== before) problem('o mapa novo mudou as portas antes do lote dele');
    const want = c.push(48);
    if (!(await wait(async () => (await hash(page)) === want))) problem(`a revelação não entrou: ${await hash(page)}`);
    if ((await doors(page)) !== after) problem(`as portas depois da revelação: ${await doors(page)}`);
    if (c.pages.length !== 2 || c.asked.length !== 1) problem(`com o mapa e o lote pelo canal, a tela perguntou ${c.pages.length} vezes`);
    await page.send('Page.navigate', { url: 'about:blank' });

    // o mapa se perde e o lote chega: a resposta do banco fica no ar, e a tela espera sem misturar os dois
    ({ c, page } = await table(1, 47));
    if (!page) return '';
    const mine = (await state(page)).pecas.find((p) => p.minha);
    await tap(page, await seekPiece(page, mine.id));
    let release;
    c.faults.push({ hold: new Promise((ok) => { release = ok; }) });
    c.map = { m: 2, a: c.aseq + 1, t: text };
    c.push(48);
    if (!(await wait(() => c.pages.length === 2)) || c.pages[1].p_mseq !== 1 || c.pages[1].p_aseq !== c.aseq) problem(`o pedido do mapa perdido: ${JSON.stringify(c.pages[1])}`);
    if ((await doors(page)) !== before || (await hash(page)) !== read('vistas/47.json').resposta.hash_visao) problem('sem o mapa, a tela misturou a vista nova com o desenho velho');
    await press(page, 'virar');
    await tap(page, await seekGoal(page, `tela(${mine.pos[0] - 100}, ${mine.pos[1]})`));
    if (c.plays.length || (await said(page)) !== 'O mapa da mesa mudou: espere um instante e faça de novo.') problem(`o gesto sem o mapa: ${c.plays.length} pedidos, e a tela diz ${JSON.stringify(await said(page))}`);
    release();
    if (!(await wait(async () => (await hash(page)) === want))) problem('o mapa perdido não voltou');
    if ((await doors(page)) !== after || c.asked.length !== 1) problem(`depois do mapa: ${await doors(page)}, ${c.asked.length} aberturas`);
    // e o gesto volta a valer
    await press(page, 'virar');
    await tap(page, await seekGoal(page, `tela(${mine.pos[0] - 100}, ${mine.pos[1]})`));
    if (!(await wait(() => c.plays.length === 1))) problem('com o mapa de volta, o gesto não saiu');
    return 'duas revelações';
  }

  if (viewer === 'joga') {
    // fora da luta: andar. O clique manda a rota, e a peça só anda quando o lote chega
    let { c, page, view } = await table(0, 5);
    if (!page) return '';
    const walk = wants('06-mover');
    const me = view.pecas.find((p) => p.dono === 7);
    const other = view.pecas.find((p) => p.dono !== 7);
    // com a peça do grupo escolhida, o clique no chão e na porta não faz nada
    await tap(page, await seekPiece(page, other.peca));
    if ((await shown(page, 'virar')) || !(await shown(page, 'soltar'))) problem('com a peça do grupo escolhida, os botões são os da peça própria');
    await tap(page, await seek(page, 'tela(200, 400)', (q) => q.chao));
    await tap(page, await seek(page, 'muro(1)', (q) => q.muro === 1));
    if (c.plays.length || (await state(page)).previa) problem(`a peça do grupo mandou ${c.plays.length} gestos`);
    await tap(page, await seekPiece(page, me.peca));
    if (!(await shown(page, 'virar'))) problem('os botões da peça própria, fora da luta');
    const to = await seekGoal(page, `tela(${walk.rota[1][0]}, ${walk.rota[1][1]})`);
    let s = await hover(page, to);
    if (!/^O caminho custa \d,\d\d m de movimento, pelo que você vê$/.test(s.previa?.texto ?? '') || !s.previa.ok) problem(`a prévia de andar: ${JSON.stringify(s.previa)}`);
    await tap(page, to);
    if (!(await wait(() => c.plays.length === 1))) { problem('o clique no chão não mandou nada'); return ''; }
    const sent = JSON.parse(c.plays[0].body);
    if (sent.tipo !== 'mover' || sent.peca !== me.peca || JSON.stringify(sent.visto) !== JSON.stringify(me.pos) || Math.hypot(sent.rota.at(-1)[0] - walk.rota[1][0], sent.rota.at(-1)[1] - walk.rota[1][1]) > 12) problem(`o gesto de andar: ${c.plays[0].body}`);
    if (!/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(c.plays[0].id) || c.plays[0].token !== ctx.session.scenario.access) problem(`o pedido: ${JSON.stringify(c.plays[0])}`);
    s = await state(page);
    if (place(s) !== viewOf('05') || !s.esperando || s.andando) problem('a peça andou antes de a mesa responder com a mudança');
    if ((await said(page)) !== 'Esperando a mesa…' || !(await page.eval("document.getElementById('jogador-palco').hasAttribute('data-esperando')"))) problem(`a espera: ${JSON.stringify(await said(page))}`);
    c.push(6);
    if (!(await wait(async () => { const q = await state(page); return place(q) === viewOf('06') && !q.esperando && !q.andando; }))) problem('a mudança chegou, e a tela não a mostrou ou seguiu esperando');
    if (await said(page)) problem(`depois da mudança a tela diz ${JSON.stringify(await said(page))}`);
    // a porta, agora ao alcance
    const door = await seekGoal(page, 'muro(1)');
    s = await hover(page, door);
    if (s.previa?.texto !== 'Clique para abrir a porta') problem(`a prévia da porta: ${JSON.stringify(s.previa)}`);
    await tap(page, door);
    if (!(await wait(() => c.plays.length === 2)) || c.plays[1].body !== JSON.stringify({ v: 1, tipo: 'porta', peca: me.peca, muro: 1, acao: 'abrir' })) problem(`o gesto da porta: ${c.plays[1]?.body}`);
    c.push(7);
    if (!(await wait(async () => (await state(page)).portas.find((d) => d.muro === 1)?.aberta && !(await state(page)).esperando))) problem('a porta não abriu na tela');
    if (c.plays[0].id === c.plays[1].id) problem('dois gestos com o mesmo id');
    // a mudança que chegou solta a tela na hora: ninguém precisou perguntar ao banco
    if (c.pages.length !== 1) problem(`com o canal trazendo as mudanças, a tela perguntou ${c.pages.length} vezes`);
    // com a peça ainda andando na tela, o clique não sai: a rota da régua seria a de antes, e o destino, o errado
    const back = await table(4, 5);
    if (!back.page) return '';
    await tap(back.page, await seekPiece(back.page, me.peca));
    const first = await seekGoal(back.page, `tela(${walk.rota[1][0]}, ${walk.rota[1][1]})`);
    const second = await spot(back.page, 'tela(200, 300)');
    await tap(back.page, first);
    if (!(await wait(() => back.c.plays.length === 1))) problem('o primeiro gesto não saiu');
    // o ponteiro já espera no lugar, e a peça só anda por uns instantes: o clique sai assim que ela parte, sem esperar quadro
    await hover(back.page, second);
    back.c.push(6);
    if (!(await wait(async () => (await state(back.page)).andando, 5000))) problem('a peça não andou');
    await Promise.all(['mousePressed', 'mouseReleased'].map((type) => back.page.send('Input.dispatchMouseEvent', { type, x: second.x, y: second.y, button: 'left', clickCount: 1, buttons: type === 'mousePressed' ? 1 : 0 })));
    // o estado e a fala na mesma leitura: a peça pode parar entre duas
    const during = await back.page.eval("({ ...JSON.parse(window.centelhaJogador.estado()), fala: document.getElementById('jogador-fala').textContent })");
    if (during.andando && back.c.plays.length !== 1) problem(`com a peça andando saiu ${back.c.plays[1]?.body}`);
    if (during.andando && during.fala !== 'Espere a peça parar e faça de novo.') problem(`com a peça andando a tela diz ${JSON.stringify(during.fala)}`);
    if (!during.andando) problem('a peça parou antes do clique da prova: ela não provou nada');
    if (!(await wait(async () => !(await state(back.page)).andando))) problem('a peça não parou');
    await frame(back.page);
    if (await said(back.page)) problem(`com a peça parada a tela ainda diz ${JSON.stringify(await said(back.page))}`);
    // parada, o mesmo clique sai, e para onde se clicou
    await tap(back.page, second);
    const again = (await wait(() => back.c.plays.length === 2)) ? JSON.parse(back.c.plays[1].body).rota.at(-1) : null;
    if (!again || Math.hypot(again[0] - 200, again[1] - 300) > 12) problem(`o clique depois de parar foi para ${JSON.stringify(again)}`);
    await back.page.send('Page.navigate', { url: 'about:blank' });
    // virar: arma, o clique no chão diz para onde, e desarma
    await press(page, 'virar');
    const eye = await seekGoal(page, 'tela(200, 450)');
    s = await hover(page, eye);
    if (!s.virando || s.previa?.texto !== 'Clique para virar para cá') problem(`armado para virar: ${JSON.stringify([s.virando, s.previa])}`);
    await tap(page, eye);
    if (!(await wait(() => c.plays.length === 3)) || !/^\{"v":1,"tipo":"virar",/.test(c.plays[2].body) || (await state(page)).virando) problem(`o gesto de virar: ${c.plays[2]?.body}`);
    await page.send('Page.navigate', { url: 'about:blank' });

    // na luta: a ordem do Tick e os gestos com alvo
    ({ c, page, view } = await table(1, 44));
    if (!page) return '';
    const fighter = view.pecas.find((p) => p.dono === 7 && p.tempo);
    const foe = view.pecas.find((p) => !('dono' in p));
    await tap(page, await seekPiece(page, fighter.peca));
    // ao lado da peça do Mestre não cabe outra: a régua avisa, e o clique não manda nada
    const beside = await hover(page, await seekGoal(page, `tela(${foe.pos[0] + 40}, ${foe.pos[1]})`));
    if (beside.previa?.texto !== 'A peça não cabe aí: escolha outro lugar.') problem(`a prévia do lugar tomado: ${JSON.stringify(beside.previa)}`);
    const near = await seekGoal(page, `tela(${fighter.pos[0]}, ${fighter.pos[1] - 120})`);
    s = await hover(page, near);
    if (!/^O caminho custa \d,\d\d m de movimento: pode chegar neste Tick, se nada barrar$/.test(s.previa?.texto ?? '')) problem(`a prévia da ordem: ${JSON.stringify(s.previa)}`);
    await tap(page, near);
    if (!(await wait(() => c.plays.length === 1)) || JSON.parse(c.plays[0].body).ordem?.tipo !== 'caminho') problem(`a ordem do Tick: ${c.plays[0]?.body}`);
    c.rename([]);
    c.push(45);
    const view45 = JSON.parse(openedAt(45).vista);
    if (!(await wait(async () => !(await state(page)).esperando))) problem('a ordem ficou esperando');
    // a ordem que chegou aparece na peça, e o botão de parar dela manda o caminho vazio
    const ordered = view45.pecas.filter((p) => p.ordem).map((p) => p.peca);
    // o botão ganha o lugar no quadro seguinte
    await frame(page);
    s = await state(page);
    if (!ordered.length || JSON.stringify(s.ordens) !== JSON.stringify(ordered)) problem(`as ordens na tela: ${JSON.stringify([s.ordens, ordered])}`);
    const stopAt = await page.eval(`(() => { const b = document.querySelector('[data-parar="${ordered[0]}"]'); if (!b) return null; const r = b.getBoundingClientRect(); const x = r.x + r.width / 2, y = r.y + r.height / 2; return document.elementFromPoint(x, y) === b ? { x, y } : null; })()`);
    if (!stopAt) problem('o botão de parar não está à mão');
    else {
      const n = c.plays.length;
      await tap(page, stopAt);
      const stop = (await wait(() => c.plays.length === n + 1)) ? JSON.parse(c.plays[n].body) : null;
      if (stop?.peca !== ordered[0] || stop.ordem?.tipo !== 'caminho' || stop.ordem.pontos.length !== 0) problem(`parar a peça: ${JSON.stringify(stop)}`);
      if (!(await wait(async () => !(await state(page)).esperando, 8000))) problem('parar: a tela ficou presa esperando');
    }
    // o clique comum na peça de outro abre o menu, e a peça de quem olha continua a escolhida
    for (const [line, kind] of [['Seguir', 'seguir'], ['Ir ao encontro', 'encontro']]) {
      const n = c.plays.length;
      await tap(page, await seekPiece(page, foe.peca));
      if ((await state(page)).escolhida !== fighter.peca) problem('o clique na peça de outro soltou a escolhida');
      await gestures.pickLine(page, line);
      const order = (await wait(() => c.plays.length === n + 1)) ? JSON.parse(c.plays[n].body).ordem : null;
      if (order?.tipo !== kind || order.alvo !== foe.peca) problem(`${line}: ${JSON.stringify(order)}`);
      // nenhuma mudança vem: a tela pergunta uma vez e segue
      if (!(await wait(async () => !(await state(page)).esperando, 8000))) problem(`${line}: a tela ficou presa esperando`);
    }
    // soltar: o menu primeiro, depois a peça; pelo Esc e pelo botão
    const esc = async () => { for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 }); await frame(page); };
    await tap(page, await seekPiece(page, foe.peca));
    if (!(await readMenu(page))) problem('o clique na peça de outro não abriu o menu');
    await esc();
    if ((await readMenu(page)) || (await state(page)).escolhida !== fighter.peca) problem('o Esc com o menu aberto');
    // o Esc de quem escreve num campo é do campo
    const typed = await page.eval("(() => { const e = document.createElement('input'); e.id = 'p2-campo'; document.body.append(e); e.focus({ preventScroll: true }); return document.activeElement === e; })()");
    await esc();
    if (!typed || (await state(page)).escolhida !== fighter.peca) problem('o Esc num campo de texto soltou a peça');
    await page.eval("document.getElementById('p2-campo').remove()");
    const release = [['o Esc', esc], ['o botão Soltar', () => press(page, 'soltar')]];
    for (const [why, act] of release) {
      if ((await state(page)).escolhida !== fighter.peca) await tap(page, await seekPiece(page, fighter.peca));
      await act();
      if ((await state(page)).escolhida !== null) problem(`${why} não soltou a peça`);
    }
    await page.send('Page.navigate', { url: 'about:blank' });

    // na luta, ao lado da porta aberta: o menu dela manda fechar depressa
    ({ c, page, view } = await table(5, 70, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } }));
    if (!page) return '';
    const closer = view.pecas.find((p) => p.dono === 7 && p.tempo);
    await tap(page, await seekPiece(page, closer.peca));
    await frame(page);
    const leaf = await seek(page, 'muro(1)', (q) => q.muro === 1);
    const shift = (at) => tap(page, at, 8);
    // com o caminho começado, Shift é ponto, também sobre a porta
    for (const [dx, dy] of [[-60, 0], [0, 60], [0, -60], [60, 0]]) {
      const at = await spot(page, `tela(${closer.pos[0] + dx}, ${closer.pos[1] + dy})`);
      // o botão Parar pode estar por cima do lugar
      if (at && !(await state(page)).passagens.length && (await page.eval(`document.elementFromPoint(${at.x}, ${at.y})?.id`)) === 'jogador-tela') await shift(at);
    }
    if (!(await state(page)).passagens.length) problem('nenhum ponto de passagem entrou ao lado da peça');
    await shift(leaf);
    let now = await state(page);
    if (c.plays.length || !now.passagens.length || /porta/.test(now.previa?.texto ?? '')) problem(`com o caminho começado, Shift na porta: ${JSON.stringify([c.plays.length, now.passagens, now.previa])}`);
    if ((await hover(page, leaf)).previa?.texto !== 'Clique para fechar a porta em 2 Ticks') problem(`com o caminho começado, a prévia da porta: ${JSON.stringify((await state(page)).previa)}`);
    if (await gestures.fromMenu(page, leaf, 'Fechar depressa')) {
      const slam = (await wait(() => c.plays.length === 1)) ? JSON.parse(c.plays[0].body) : null;
      if (slam?.peca !== closer.peca || slam.ordem?.tipo !== 'usar' || slam.ordem.muro !== 1 || slam.ordem.acao !== 'fechar_depressa' || slam.ordem.pontos.length !== 0) problem(`fechar depressa: ${JSON.stringify(slam)}`);
      if ((await state(page)).passagens.length) problem('a linha da porta deixou os pontos do caminho');
    }
    await page.send('Page.navigate', { url: 'about:blank' });
    // sem ponto posto, Shift e clique na folha da porta fecha depressa
    ({ c, page, view } = await table(5, 70, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } }));
    if (!page) return '';
    await tap(page, await seekPiece(page, closer.peca));
    await shift(await seek(page, 'muro(1)', (q) => q.muro === 1));
    now = await state(page);
    const byShift = (await wait(() => c.plays.length === 1)) ? JSON.parse(c.plays[0].body) : null;
    if (byShift?.ordem?.acao !== 'fechar_depressa' || byShift.ordem.muro !== 1 || now.passagens.length) problem(`Shift na porta: ${JSON.stringify([byShift, now.passagens])}`);
    await page.send('Page.navigate', { url: 'about:blank' });

    // a rota que o servidor corta em algo que o grupo não vê: a prévia passa, a peça para antes, e a tela só diz que ela parou, nunca por quê
    ({ c, page, view } = await table(3, 42));
    if (!page) return '';
    const cut = wants('43-rota-que-esbarra');
    const goal = cut.rota.at(-1);
    await tap(page, await seekPiece(page, cut.peca));
    const end = await seekGoal(page, `tela(${goal[0]}, ${goal[1]})`);
    s = await hover(page, end);
    if (!s.previa?.ok || !s.previa.texto.endsWith(', pelo que você vê')) problem(`a prévia da rota que será cortada: ${JSON.stringify(s.previa)}`);
    await page.eval("window.__falas = []; new MutationObserver(() => window.__falas.push(document.getElementById('jogador-fala').textContent)).observe(document.getElementById('jogador-fala'), { childList: true, characterData: true, subtree: true })");
    await tap(page, end);
    if (!(await wait(() => c.plays.length === 1))) problem('a rota não saiu');
    c.push(43);
    if (!(await wait(async () => { const q = await state(page); return place(q) === viewOf('43') && !q.esperando && !q.andando; }))) problem('a peça que o servidor parou não está onde a vista diz');
    const stopped = (await state(page)).pecas.find((p) => p.id === cut.peca).pos;
    if (JSON.stringify(stopped) === JSON.stringify(goal)) problem('a fixture não corta mais a rota: a prova não prova nada');
    s = await hover(page, end);
    const CUT = 'Sua peça parou antes do fim do caminho.';
    const spoken = await page.eval('window.__falas');
    if (JSON.stringify(spoken) !== JSON.stringify(['Esperando a mesa…', CUT])) problem(`a fala da parada: ${JSON.stringify(spoken)}`);
    if (!s.previa?.ok || !s.previa.texto.endsWith(', pelo que você vê')) problem(`depois da parada, a prévia dali ao mesmo destino: ${JSON.stringify(s.previa)}`);
    if (/parou|esbarr|barrad|bloque|escondid/i.test((await page.eval("document.querySelector('.mesa-jogador').textContent")).replace(CUT, ''))) problem('a página conta o motivo da parada');
    await page.send('Page.navigate', { url: 'about:blank' });

    // quem só assiste: as mesmas peças, e nenhum gesto
    ({ c, page } = await table(2, 5, { eu: null }));
    if (!page) return '';
    await tap(page, await seekPiece(page, me.peca));
    await tap(page, await seek(page, 'tela(200, 400)', (q) => q.chao));
    await tap(page, await seek(page, 'muro(1)', (q) => q.muro === 1));
    if (c.plays.length || (await shown(page, 'virar'))) problem(`quem só assiste mandou ${c.plays.length} gestos`);
    return 'seis gestos';
  }

  if (viewer === 'caminho') {
    const { c, page, view } = await table(0, 44);
    if (!page) return '';
    const mine = view.pecas.filter((p) => p.dono === 7).map((p) => p.peca);
    const me = view.pecas.find((p) => p.dono === 7 && p.tempo);
    const shift = (at) => tap(page, at, 8);
    const key = async (k, code, modifiers = 0) => { for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: k, code: k.length === 1 ? 'KeyN' : k, windowsVirtualKeyCode: code, modifiers }); await frame(page); };
    const marks = () => page.eval("[...document.querySelectorAll('.grid-passagem')].filter((e) => !e.hidden).map((e) => e.dataset.nome).join()");
    const chosen = () => page.eval("document.getElementById('jogador-escolhida').textContent");
    const at = await seekPiece(page, me.peca);
    const before = JSON.stringify(await box(page));
    await tap(page, at);
    if ((await said(page)) !== HOW) problem(`a dica do caminho: ${JSON.stringify(await said(page))}`);
    await steady(page);
    if (JSON.stringify(await box(page)) !== before) problem(`a dica moveu o tabuleiro: ${before} virou ${JSON.stringify(await box(page))}`);
    for (const p of ['tela(150, 380)', 'tela(150, 200)', 'tela(250, 150)']) await shift(await seekGoal(page, p));
    let s = await state(page);
    if (s.passagens.length !== 3 || (await marks()) !== '1,2,3' || !(await chosen()).endsWith('Caminho com 3 pontos de passagem.')) problem(`os pontos: ${JSON.stringify(s.passagens)}, na tela ${await marks()}, no painel ${JSON.stringify(await chosen())}`);
    await key('Escape', 27);
    s = await state(page);
    if (s.passagens.length !== 2 || s.escolhida !== me.peca || c.plays.length) problem(`Esc com três pontos: ${JSON.stringify([s.passagens, s.escolhida, c.plays.length])}`);
    // por cima de uma aliada dá para passar, e a prévia com Shift diz o mesmo que o clique
    // (a outra peça própria está a menos de 1 m da do Mestre, e ali ninguém cabe)
    const ally = view.pecas.find((p) => p.dono === 8 && p.lado === me.lado);
    const over = await spot(page, `tela(${ally.pos})`);
    const pass = (await hover(page, over, 8)).previa;
    if (!pass?.ok || !pass.texto.startsWith('Ponto de passagem: até aqui, ')) problem(`a prévia do ponto sobre a aliada: ${JSON.stringify(pass)}`);
    // apertar o Shift com o ponteiro parado no cartão dela é o mesmo que chegar ali com ele apertado; soltar volta à peça
    const card = await seekPiece(page, ally.peca);
    const moved = (await hover(page, card, 8)).previa;
    const press16 = async (type, modifiers) => { await page.send('Input.dispatchKeyEvent', { type, key: 'Shift', code: 'ShiftLeft', windowsVirtualKeyCode: 16, modifiers }); await frame(page); return state(page); };
    // sem Shift, no cartão, a prévia é a do caminho até o último ponto posto
    const bare = await hover(page, card);
    if (bare.sob !== ally.peca) problem('sem Shift, o cartão da aliada não está sob o ponteiro');
    const down = await press16('keyDown', 8);
    if (down.sob !== null || !moved || JSON.stringify(down.previa) !== JSON.stringify(moved)) problem(`Shift com o ponteiro parado: ${JSON.stringify([down.sob, down.previa, moved])}`);
    const up = await press16('keyUp', 0);
    if (up.sob !== ally.peca || JSON.stringify(up.previa) !== JSON.stringify(bare.previa)) problem(`Shift solto com o ponteiro parado: ${JSON.stringify([up.sob, up.previa, bare.previa])}`);
    await shift(await spot(page, `tela(${ally.pos})`));
    if ((await state(page)).passagens.length !== 3) problem(`o ponto sobre a aliada não entrou: ${JSON.stringify([(await state(page)).passagens, await said(page)])}`);
    await key('Escape', 27);
    s = await state(page);
    const [a, b] = s.passagens;
    const goal = await seekGoal(page, 'tela(250, 150)');
    if (!/^O caminho custa \d,\d\d m de movimento/.test((await hover(page, goal)).previa?.texto ?? '')) problem(`a prévia do caminho: ${JSON.stringify((await state(page)).previa)}`);
    await tap(page, goal);
    const sent = (await wait(() => c.plays.length === 1)) ? JSON.parse(c.plays[0].body) : null;
    const route = (sent?.ordem?.pontos ?? []).map((p) => p.join());
    if (sent?.tipo !== 'ordem' || sent.ordem.tipo !== 'caminho' || route.indexOf(a.join()) < 0 || route.indexOf(b.join()) <= route.indexOf(a.join()) || route.length < 3) problem(`o caminho mandou ${c.plays[0]?.body}`);
    // a ordem termina onde se clicou (o pixel vale alguns centímetros)
    const last = sent?.ordem?.pontos?.at(-1) ?? [0, 0];
    if (Math.hypot(last[0] - 250, last[1] - 150) > 12) problem(`o caminho termina em ${last}, e o clique foi em 250,150`);
    if ((await state(page)).passagens.length || (await marks()) !== '') problem('depois da ordem, os pontos ficaram');
    c.rename([]);
    c.push(45);
    if (!(await wait(async () => !(await state(page)).esperando))) problem('a ordem ficou esperando');
    if (await said(page)) problem(`a dica voltou, ou a fala ficou: ${JSON.stringify(await said(page))}`);
    // pelo teclado: N só passa pelas peças de quem olha, e o painel não conta na outra os pontos desta
    await shift(await seekGoal(page, 'tela(250, 150)'));
    if (!(await chosen()).endsWith('Caminho com 1 ponto de passagem.')) problem(`antes do N, o painel diz ${JSON.stringify(await chosen())}`);
    await page.send('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 });
    await page.eval("document.getElementById('jogador-tela').focus({ preventScroll: true })");
    const seen = [];
    for (let i = 0; i < 4; i += 1) {
      await key('n', 78);
      seen.push((await state(page)).escolhida);
      if ((await chosen()).includes('Caminho com')) problem(`depois do N, o painel diz ${JSON.stringify(await chosen())}`);
    }
    if (seen.some((id) => !mine.includes(id)) || new Set(seen).size !== mine.length) problem(`N passou por ${seen}, e as peças próprias são ${mine}`);
    for (let i = 0; i < 4 && (await state(page)).escolhida !== me.peca; i += 1) await key('n', 78);
    // a câmera girou lá em cima: vale a primeira seta que leva para um lugar livre, longe do muro
    const arrows = [['ArrowLeft', 37], ['ArrowUp', 38], ['ArrowRight', 39], ['ArrowDown', 40]];
    let way = null;
    for (let i = 0; i < 4 && !way; i += 1) {
      await key(...arrows[i]);
      await key(...arrows[i]);
      if (/^O caminho custa /.test((await state(page)).previa?.texto ?? '')) way = arrows[i];
      else for (let k = 0; k < 2; k += 1) await key(...arrows[(i + 2) % 4]);
    }
    if (!way) { problem(`nenhuma seta leva a peça a um lugar livre: ${JSON.stringify((await state(page)).previa)}`); return ''; }
    await key('Enter', 13, 8);
    await key(...way);
    s = await state(page);
    if (s.passagens.length !== 1) problem(`o ponto pelo teclado: ${JSON.stringify([s.passagens, s.previa, await said(page)])}`);
    await key('Enter', 13);
    const typed = (await wait(() => c.plays.length === 2)) ? JSON.parse(c.plays[1].body) : null;
    if (typed?.ordem?.tipo !== 'caminho' || typed.ordem.pontos[0].join() !== s.passagens[0]?.join() || typed.ordem.pontos.length < 2) problem(`fechar pelo teclado mandou ${c.plays[1]?.body}`);
    return `${route.length} pontos na ordem`;
  }

  if (viewer === 'traçar') {
    const { c, page, view } = await table(0, 44);
    if (!page) return '';
    const me = view.pecas.find((p) => p.dono === 7 && p.tempo);
    // a peça do Mestre, que o passo 45 deixa onde está
    const card = view.pecas.find((p) => p.dono === undefined || p.dono === null).peca;
    const disturb = async () => { c.push(45); await wait(async () => !(await state(page)).arrastando); };
    const done = await checkTrace({ page, kit: playerGestures({ problem, proof: true }), pre: 'jogador', piece: me.peca, card, stops: [[150, 380], [150, 200], [250, 150]], other: [80, 280], wall: [500, 200], sent: async () => c.plays.map((p) => JSON.parse(p.body)), disturb, told: () => said(page), kind: 'ordem', problem });
    // no meio do arrasto, a escolhida anda (passo 47) e, noutra mesa, a porta 1 se fecha (passo 73)
    c.push(46);
    const pull = (c, page, piece, stops, other, why, step, keeps) => checkPull({
      page, kit: playerGestures({ problem, proof: true }), pre: 'jogador', piece, stops, other, problem,
      sent: async () => c.plays, shakes: [{ why, keeps, act: async () => { c.push(step); await wait(async () => !(await state(page)).arrastando); } }],
    });
    await pull(c, page, me.peca, [[150, 200], [250, 150]], [80, 280], 'a escolhida que sai do lugar', 47, false);
    await page.send('Page.navigate', { url: 'about:blank' });
    const shut = await table(1, 72, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } });
    if (!shut.page) return '';
    await pull(shut.c, shut.page, me.peca, [[400, 200], [250, 200]], [150, 150], 'a porta que se fecha', 73, true);
    if ((await state(shut.page)).portas.find((d) => d.muro === 1)?.aberta !== false) problem('a porta não se fechou, e a prova não vale');
    return done;
  }

  if (viewer === 'porta destacada') {
    // a porta secreta ainda fechada é muro para quem joga: nada a destaca
    let { c, page, view } = await table(0, 44);
    if (!page) return '';
    // com a peça escolhida, que é quando uma porta se destaca
    await gestures.choose(page, view.pecas.find((p) => p.dono === 7).peca);
    const covers = JSON.parse(c.replies[0].mapa.t).muros.findIndex((m) => m.de[0] === 500 && m.ate[0] === 500 && m.de[1] < 550 && m.ate[1] > 550);
    await checkNoLitWall({ page, kit: gestures, spots: [510, 530, 550, 570, 590].flatMap((y) => [[492, y], [500, y], [508, y]]), wall: covers, problem });
    await page.send('Page.navigate', { url: 'about:blank' });
    // descoberta e aberta, com uma folha na frente da outra
    ({ page, view } = await table(1, 48, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } }));
    if (!page) return '';
    await gestures.choose(page, view.pecas.find((p) => p.dono === 7).peca);
    return checkLitDoors({ page, kit: gestures, canvas: 'jogador-tela', a: 1, b: 2, problem });
  }

  if (viewer === 'menu') {
    const { c, page, view } = await table(1, 70, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } });
    if (!page) return '';
    const me = view.pecas.find((p) => p.dono === 7 && p.tempo).peca;
    return checkMenu({ page, kit: playerGestures({ problem }), canvas: 'jogador-tela', me, other: view.pecas.find((p) => p.dono !== 7).peca, wall: 1, master: false, sent: async () => c.plays.length, name: 'jogador', problem });
  }

  if (viewer === 'janela') {
    // a peça livre ao lado da janela aberta, a 3 do mapa dela; o chão do outro lado e o peitoril só mudam no mapa
    const { vista, hash_visao } = read('cenario-janela/14-vista-do-grupo.json').resposta;
    const low = (m) => { m.regioes.push({ tipo: 'piso', altura: -250, pontos: [[0, 0], [494, 0], [494, 1000], [0, 1000]] }); };
    const said = [];
    for (const [n, how, change] of [[1, 'nível', () => {}], [2, 'queda', low], [3, 'alta', (m) => { m.muros[3].base = 120; }]]) {
      const map = read('mapa-jogadores.json');
      change(map);
      const { c, page } = await table(n, 47, { vista: JSON.stringify(vista), hash_visao, mapa: { m: 1, a: 0, t: JSON.stringify(map) } });
      if (!page) return '';
      said.push(await checkWindow({ page, kit: playerGestures({ problem }), me: vista.pecas[0].peca, wall: 3, sent: async () => c.plays.map((p) => JSON.parse(p.body)), how, warning: 'Não dá para ver o chão do outro lado.', name: 'jogador', problem }));
      await page.send('Page.navigate', { url: 'about:blank' });
    }
    return said.join(', ');
  }

  if (viewer === 'golpear') {
    const { vista, hash_visao } = read('cenario-porta-golpeada/27-vista-danificada.json').resposta;
    const { c, page } = await table(1, 47, { vista: JSON.stringify(vista), hash_visao, mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores.json')) } });
    if (!page) return '';
    return checkStrike({ page, kit: playerGestures({ problem }), canvas: 'jogador-tela', me: vista.pecas[0].peca, wall: 1, sent: async () => c.plays.map((p) => JSON.parse(p.body)), title: 'Porta fechada · trancada · danificada', master: false, name: 'jogador', problem });
  }

  // a Vida e as condições (ADR 0021): sem elas a seção não aparece, e do inimigo só se lê o que a vista traz
  if (viewer === 'vida') {
    const steps = [['03-vista-inteira', null], ['13-vista-da-caida', ['Vida 20 de 20 · Saudável', 'Sem sentidos']], ['22-vista-de-depois', ['Vida 17 de 20 (3 agravado) · Saudável', 'Sangrando']]];
    for (const [n, [step, want]] of steps.entries()) {
      const { vista, hash_visao } = read(`cenario-vida/${step}.json`).resposta;
      bank.combat(id(n + 1), openedAt(47, { vista: JSON.stringify(vista), hash_visao, mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores.json')) } }));
      const page = await open(`?id=${id(n + 1)}`);
      if (!(await ready(page))) return '';
      const got = await page.eval("(() => { const e = document.getElementById('jogador-vida'); return e.hidden ? null : [...e.querySelectorAll('dd')].map((d) => d.textContent); })()");
      if (JSON.stringify(got) !== JSON.stringify(want)) problem(`${step}: a Vida diz ${JSON.stringify(got)}, e não ${JSON.stringify(want)}`);
    }
    // no chão (ADR 0020), a própria peça se levanta pelo menu; desmaiada, a linha diz por que não, e Virar some
    const kit = playerGestures({ problem });
    const { vista: fallen, hash_visao: fallenHash } = read('cenario-caido/09-vista-caida.json').resposta;
    const mine = fallen.pecas.find((p) => p.dono).peca;
    const faint = { ...fallen, pecas: fallen.pecas.map((p) => (p.peca === mine ? { ...p, desmaiada: true, vida: { maxima: 20, nao_letal: 0, letal: 21, agravado: 0 } } : p)) };
    // o hash da segunda é o que o motor dá a ela (`view_hash_text`): nenhuma fixture traz a peça do jogador desmaiada
    for (const [n, vista, hash_visao, how, want] of [[8, fallen, fallenHash, 'caída', [['Levantar-se', '3 Ticks', false], ['Ver a ficha', null, false], ['Outra coisa…', null, false]]], [9, faint, '2a76b594e3c39073', 'desmaiada', [['Levantar-se', 'A peça está desmaiada', true], ['Ver a ficha', null, false], ['Outra coisa…', 'A peça está desmaiada', true]]]]) {
      const { c, page } = await table(n, 47, { vista: JSON.stringify(vista), hash_visao, mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores.json')) } });
      if (!page || !(await kit.choose(page, mine))) return '';
      const told = await page.eval("document.getElementById('jogador-escolhida').textContent");
      if (!told.includes(`, ${how}.`)) problem(`a escolhida ${how}: ${told}`);
      if ((await page.eval("document.getElementById('jogador-virar').hidden")) !== (how === 'desmaiada')) problem(`o botão Virar da ${how}`);
      const letters = await page.eval("[...document.querySelectorAll('#jogador-fita tbody tr')].map((r) => r.querySelector('td').textContent)");
      if (letters.includes('×') !== (how === 'desmaiada')) problem(`a fita da ${how}: ${JSON.stringify(letters)}`);
      await kit.tap(page, await kit.seekPiece(page, mine), 0, 'right');
      const rows = (await readMenu(page))?.rows.map((l) => [l.text, l.price, l.off]);
      if (JSON.stringify(rows) !== JSON.stringify(want)) { problem(`o menu da ${how}: ${JSON.stringify(rows)}`); continue; }
      if (how === 'desmaiada') continue;
      await kit.pickLine(page, 'Levantar-se');
      if (!(await wait(() => c.plays.length === 1)) || c.plays[0].body !== JSON.stringify({ v: 2, tipo: 'levantar', peca: mine, como: 'acao' })) problem(`o gesto de se levantar: ${c.plays[0]?.body}`);
    }
    return `${steps.length} vistas lidas, e a peça no chão`;
  }

  if (viewer === 'apoios') {
    const mapa = { m: 1, a: 0, t: JSON.stringify(PLAYER_HOLDS.mapa) };
    const at = (n) => ({ vista: JSON.stringify(PLAYER_HOLDS.passos[n].vista), hash_visao: PLAYER_HOLDS.passos[n].hash_visao, mapa });
    const { page } = await table(1, 43, at(0));
    if (!page) return '';
    const kit = playerGestures({ problem });
    const seen = await checkHolds({ page, kit, heights: ['parede 2,5 m', 'teto 3 m'], ids: [1], screen: 'jogador', problem });
    for (const id of [2, 3]) await kit.seekPiece(page, id);
    const gone = await table(2, 43, at(1));
    const marks = gone.page ? await checkHoldMarks({ page: gone.page, problem }) : '';
    const climbs = [];
    for (const [i, { mapa: map, vista, hash_visao }] of PLAYER_CLIMBS.entries()) {
      const { c, page: up } = await table(3 + i, 43, { vista: JSON.stringify(vista), hash_visao, mapa: { m: 1, a: 0, t: JSON.stringify(map) } });
      if (up) climbs.push(await checkPlayerClimb({ page: up, kit: playerGestures({ problem }), ceiling: i === 0, plays: () => c.plays, problem }));
    }
    return [seen, marks, ...climbs].join(', ');
  }

  if (viewer === 'objetos') {
    const { vista, hash_visao } = read('cenario-objetos/16-vista-o-barril.json').resposta;
    const { c, page } = await table(1, 47, { vista: JSON.stringify(vista), hash_visao, mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores.json')) } });
    if (!page) return '';
    const middle = (o) => [0, 1].map((k) => Math.round(o.pontos.reduce((n, p) => n + p[k], 0) / o.pontos.length));
    const spot = (kind, title) => [...middle(vista.objetos.find((o) => o.tipo === kind)), title];
    const read1 = await checkPlayerObjects({ page, kit: playerGestures({ problem }), me: vista.pecas[0].peca, spots: [spot('mesa', 'Mesa · no chão'), spot('barril', 'Barril')], sent: async () => c.plays.length, problem });
    // no Tick do Golpe, ao lado da mesa
    const blow = read('cenario-objetos-golpe/11-vista-danificada.json').resposta;
    const two = await table(2, 47, { vista: JSON.stringify(blow.vista), hash_visao: blow.hash_visao, mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores.json')) } });
    if (!two.page) return '';
    const hit = await checkPlayerBlow({ page: two.page, kit: playerGestures({ problem }), me: blow.vista.pecas[0].peca, object: blow.vista.objetos[0], title: 'Golpear: mesa', sent: async () => two.c.plays.map((p) => JSON.parse(p.body)), problem });
    return `${read1}, ${hit}`;
  }

  if (viewer === 'outra coisa') {
    const { c, page, view } = await table(1, 70, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } });
    if (!page) return '';
    const me = view.pecas.find((p) => p.dono === 7 && p.tempo).peca;
    return checkPlayerAsk({ page, kit: playerGestures({ problem }), me, other: view.pecas.find((p) => p.dono !== 7).peca, c: installFakePetitions(fakeAuth).of(id(1)), sent: async () => c.plays.length, problem });
  }

  if (viewer === 'ficha') {
    const { c, page, view } = await table(1, 70, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } });
    if (!page) return '';
    const me = view.pecas.find((p) => p.dono === 7 && p.tempo).peca;
    return checkOwnSheet({ page, kit: playerGestures({ problem }), me, other: view.pecas.find((p) => p.dono !== 7).peca, mock: installFakeSheets(fakeAuth).of(id(1)), wait, asked: () => wasm, sent: async () => c.plays.length, problem });
  }

  if (viewer === 'tela cheia') {
    const { page } = await table(0, 43);
    if (!page) return '';
    const piece = (await state(page)).pecas.find((p) => p.minha).id;
    return checkFullScreen({ page, kit: playerGestures({ problem }), canvas: 'jogador-tela', piece, need: ['#jogador-fala', '#jogador-soltar'], name: 'jogador', problem });
  }

  if (viewer === 'gaveta') {
    const { page } = await table(0, 43);
    if (!page) return '';
    const piece = (await state(page)).pecas.find((p) => p.minha).id;
    return checkDrawer({ page, kit: playerGestures({ problem }), canvas: 'jogador-tela', piece, name: 'jogador', problem, label: 'Fita', reach: [] });
  }

  if (viewer === 'gestos') {
    const joga = playerGestures({ problem });
    // cada gesto manda um pedido só, e a mudança do passo `step`, se há, chega depois dele
    const sends = async (c, why, act, want, step) => {
      const n = c.plays.length;
      const done = act();
      if (!(await wait(() => c.plays.length > n, 20000))) problem(`${why}: nada saiu`);
      if (step) c.push(step);
      const r = await done;
      const sent = c.plays.slice(n).map((p) => JSON.parse(p.body));
      if (!r || sent.length !== 1 || !want(sent[0])) problem(`${why}: ${JSON.stringify([!!r, sent])}`);
      return r;
    };
    let { c, page, view } = await table(0, 5);
    if (!page) return '';
    const me = view.pecas.find((p) => p.dono === 7).peca;
    const [x, y] = wants('06-mover').rota[1];
    const walk = await sends(c, 'andar', () => joga.move(page, me, [x, y]), (p) => p.tipo === 'mover' && p.peca === me && Math.hypot(p.rota.at(-1)[0] - x, p.rota.at(-1)[1] - y) <= 12, 6);
    if (walk && (walk.said !== '' || place(walk.after) !== viewOf('06'))) problem(`depois de andar: ${JSON.stringify([walk.said, place(walk.after)])}`);
    const open1 = await sends(c, 'abrir a porta', () => joga.door(page, 1, { piece: me }), (p) => p.tipo === 'porta' && p.muro === 1 && p.acao === 'abrir', 7);
    if (!open1?.after.portas.find((d) => d.muro === 1)?.aberta) problem('a porta não abriu');
    // a recusa volta na fala, e não como gesto que não saiu
    c.answers.push({ recusa: 'sem_caminho', frase: 'o caminho bate num muro ou numa peça' });
    const no = await sends(c, 'a recusa', () => joga.move(page, me, [200, 300]), (p) => p.tipo === 'mover');
    if (!no?.said) problem('a recusa não apareceu na fala');
    await page.send('Page.navigate', { url: 'about:blank' });

    // a mesa responde antes de o gesto olhar a tela, e nem virar nem o passo 14 mudam lugar, porta ou ordem: sai uma vez só
    ({ c, page, view } = await table(4, 13));
    if (!page) return '';
    const late = Object.create(page, { send: { value: async (method, params) => { const r = await page.send(method, params); if (params?.type === 'mouseReleased') await sleep(500); return r; } } });
    const turner = view.pecas.find((p) => p.dono === 7).peca;
    await sends(c, 'virar', () => joga.face(late, turner, [200, 450]), (p) => p.tipo === 'virar', 14);
    await page.send('Page.navigate', { url: 'about:blank' });

    ({ c, page, view } = await table(1, 44));
    if (!page) return '';
    const fighter = view.pecas.find((p) => p.dono === 7 && p.tempo).peca;
    const foe = view.pecas.find((p) => !('dono' in p)).peca;
    const stops = [[150, 380], [150, 200]];
    await sends(c, 'a ordem com pontos', () => joga.move(page, fighter, [250, 150], { stops }), (p) => {
      const at = stops.map((q) => (p.ordem?.pontos ?? []).findIndex((k) => Math.hypot(k[0] - q[0], k[1] - q[1]) <= 12));
      return p.ordem?.tipo === 'caminho' && at[0] >= 0 && at[1] > at[0];
    }, 45);
    const ordered = (await state(page)).ordens[0];
    if (ordered === undefined) problem('nenhuma peça com ordem para parar');
    else await sends(c, 'parar', () => joga.stop(page, ordered), (p) => p.peca === ordered && p.ordem?.pontos?.length === 0);
    // o clique que se perde se repete, e o gesto sai uma vez
    await page.eval("document.querySelector('.grid-menu').addEventListener('click', (e) => { window.__barrado = true; e.stopImmediatePropagation(); }, { capture: true, once: true })");
    await sends(c, 'seguir', () => joga.follow(page, fighter, foe), (p) => p.ordem?.tipo === 'seguir' && p.ordem.alvo === foe);
    await sends(c, 'ir de encontro', () => joga.approach(page, fighter, foe), (p) => p.ordem?.tipo === 'encontro' && p.ordem.alvo === foe);
    if (!(await page.eval('window.__barrado'))) problem('o clique em seguir não se perdeu, e a prova não vale');
    await page.send('Page.navigate', { url: 'about:blank' });

    for (const [n, why, act] of [[2, 'fechar depressa pelo menu', (id) => joga.shutFast(page, 1, { piece: id })], [3, 'Shift na porta', (id) => joga.door(page, 1, { piece: id, shift: true })]]) {
      ({ c, page, view } = await table(n, 70, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } }));
      if (!page) return '';
      const closer = view.pecas.find((p) => p.dono === 7 && p.tempo).peca;
      // o ponto de passagem atrás da folha aberta: com Shift, o clique nela a fecharia
      if (n === 3) {
        const plays = c.plays.length;
        if (!(await joga.choose(page, closer)) || !(await joga.wayPoint(page, [560, 450])) || c.plays.length !== plays) problem(`o ponto atrás da porta: ${JSON.stringify([(await state(page)).passagens, c.plays.slice(plays).map((p) => p.body)])}`);
      }
      await sends(c, why, () => act(closer), (p) => p.ordem?.acao === 'fechar_depressa' && p.ordem.muro === 1);
      await page.send('Page.navigate', { url: 'about:blank' });
    }
    return 'dez gestos';
  }

  if (viewer === 'encerrado') {
    const [ENDED, REOPENED] = ['O Mestre encerrou este combate: nenhum gesto vale.', 'O Mestre reabriu este combate.'];
    const { c, page, view } = await table(0, 44);
    if (!page) return '';
    const notice = (tab) => shown(tab, 'encerrado');
    const fighter = view.pecas.find((p) => p.dono === 7 && p.tempo);
    await tap(page, await seekPiece(page, fighter.peca));
    const near = await seekGoal(page, `tela(${fighter.pos[0]}, ${fighter.pos[1] - 120})`);
    if (await notice(page)) problem('o combate aberto aparece encerrado');
    // o aviso e a fala aparecem e somem sem tirar o tabuleiro do lugar: quem clica nessa hora acerta onde mirou
    const board = JSON.stringify(await box(page));
    const still = async (when) => { await frame(page); const now = JSON.stringify(await box(page)); if (now !== board) problem(`${when} tirou o tabuleiro do lugar: ${board} virou ${now}`); };
    c.close(true);
    if (!(await wait(() => notice(page)))) problem('o encerramento não apareceu');
    await tap(page, near);
    if (c.plays.length || (await state(page)).previa || (await shown(page, 'virar'))) problem('com o combate encerrado, os gestos ainda valem');
    if ((await state(page)).escolhida !== fighter.peca) problem('encerrar soltou a peça escolhida');
    // o aviso da página só aparece e some: a fala, que está sempre lá, é o que o leitor de tela conta
    await still('encerrar');
    if ((await said(page)) !== ENDED) problem(`ao encerrar a tela diz ${JSON.stringify(await said(page))}`);
    c.close(false);
    if (!(await wait(async () => !(await notice(page))))) problem('o combate reaberto segue encerrado');
    await still('reabrir');
    if ((await said(page)) !== REOPENED) problem(`ao reabrir a tela diz ${JSON.stringify(await said(page))}`);
    // com o menu aberto, ou com o Virar armado, encerrar fecha e solta: ao reabrir nada volta sozinho
    const other = view.pecas.find((p) => p.peca !== fighter.peca && p.dono !== 7);
    await tap(page, await seekPiece(page, other.peca));
    if (!(await readMenu(page))) problem('o menu da peça de outro não abriu');
    c.close(true);
    if (!(await wait(() => notice(page)))) problem('o encerramento com o menu aberto não apareceu');
    if (await readMenu(page)) problem('com o combate encerrado, o menu ficou');
    c.close(false);
    if (!(await wait(async () => !(await notice(page))))) problem('o reabrir depois do menu não chegou');
    if (await readMenu(page)) problem('ao reabrir, o menu voltou sozinho');
    await press(page, 'virar');
    if (!(await state(page)).virando) problem('o Virar não armou');
    c.close(true);
    if (!(await wait(() => notice(page)))) problem('o encerramento com o Virar armado não apareceu');
    c.close(false);
    if (!(await wait(async () => !(await notice(page))))) problem('o reabrir depois do Virar não chegou');
    if ((await state(page)).virando || (await page.eval("document.getElementById('jogador-virar').getAttribute('aria-pressed')")) !== 'false') problem('ao reabrir, o Virar voltou armado');
    if (c.pages.length !== 1) problem(`encerrar e reabrir fizeram a tela perguntar ${c.pages.length - 1} vezes`);
    // o lote que veio logo antes de encerrar se perde: a tela o busca, e só então se fecha
    c.push(45, { quiet: true });
    c.close(true);
    if (!(await wait(() => notice(page))) || place(await state(page)) !== viewOf(45)) problem('a tela se fechou sem o último lote');
    c.close(false);
    if (!(await wait(async () => !(await notice(page))))) problem('o segundo reabrir não chegou');
    // o aviso se perde: o gesto volta recusado, uma vez só, e a conferência conta
    c.close(true, { quiet: true });
    c.answers.push({ status: 409, json: { erro: 'combate_encerrado' } });
    await tap(page, await seekGoal(page, `tela(${fighter.pos[0]}, ${fighter.pos[1] - 120})`));
    if (!(await wait(() => notice(page))) || c.plays.length !== 1) problem(`a recusa não levou a tela a conferir: ${c.plays.length} pedidos`);
    if (!(await wait(async () => (await said(page)) === ENDED)) || (await state(page)).esperando) problem(`depois da recusa a tela diz ${JSON.stringify(await said(page))}`);
    c.close(false);
    if (!(await wait(async () => (await said(page)) === REOPENED))) problem(`reaberto, a fala do gesto recusado ficou: ${JSON.stringify(await said(page))}`);
    // encerrar e reabrir refazem a fita
    const end = (on) => async () => { c.close(on); await wait(async () => (await notice(page)) === on); };
    await checkFitaStays({ page, box: 'jogador-fita', redraw: end(true), back: end(false), problem });
    await page.send('Page.navigate', { url: 'about:blank' });
    // quem abre já o vê encerrado, antes de qualquer conferência: a resposta dela fica no ar
    const later = bank.combat(id(1), openedAt(44, { encerrado: true }));
    let release;
    later.faults.push({ hold: new Promise((ok) => { release = ok; }) });
    const late = await open(`?id=${id(1)}`);
    if (!(await ready(late))) return '';
    if (!(await notice(late)) || (await said(late)) !== ENDED) problem('quem abre um combate encerrado não é avisado');
    release();
    return 'cinco encerramentos';
  }

  // o Mestre declara pelas peças (os passos 51 a 59): o grupo vê a ação das peças dele, e a do inimigo só depois de ele virar
  // aliado com as intenções à mostra
  if (viewer === 'ação') {
    // depois do passo 48, o mapa dos jogadores é o da secreta revelada
    const { c, page } = await table(0, 50, { mapa: { m: 1, a: 0, t: JSON.stringify(read('mapa-jogadores/48.json').resposta.mapa) } });
    if (!page) return '';
    const rows = () => page.eval("[...document.querySelectorAll('#jogador-fita tbody tr')].map((r) => r.querySelector('td').textContent)");
    const { peca: foe } = read('vistas/56.json').resposta.vista.pecas.find((p) => p.aliado);
    const phase = { preparo: 'P', golpe: 'G', recuperacao: 'R', divida: 'D' };
    let quiet = 0;
    for (let n = 51; n <= 59; n += 1) {
      const { lote, hash_visao: hash } = read(`lotes/${n}.json`).resposta;
      // o passo que não muda nada para o grupo não gera lote: a declaração do inimigo é um deles
      if (lote) c.push(n); else quiet += 1;
      if (!(await wait(async () => (await page.eval('window.centelhaJogador.hashDaVista()')) === hash && !(await state(page)).andando))) problem(`o lote ${n} não entrou`);
      // uma linha por peça de que o grupo sabe o tempo, com a fase de agora
      const known = read(`vistas/${n}.json`).resposta.vista.pecas.filter((p) => 'dono' in p);
      const now = (await rows()).map((r) => r[0] ?? '');
      const want = known.map((p) => phase[p.fase] ?? '');
      if (now.sort().join() !== want.sort().join()) problem(`passo ${n}: a fita mostra ${JSON.stringify(now)}, e a vista tem ${JSON.stringify(want)}`);
      if (known.some((p) => p.peca === foe) !== n >= 56) problem(`passo ${n}: o tempo do inimigo ${n < 56 ? 'chegou ao grupo' : 'não chegou, e ele é aliado'}`);
    }
    if (quiet !== 1) problem(`${quiet} passos sem lote, e era só o da declaração do inimigo`);
    return `${9 - quiet} lotes`;
  }

  if (viewer === 'respostas') {
    const { c, page, view } = await table(0, 7);
    if (!page) return '';
    const me = view.pecas.find((p) => p.dono === 7);
    await tap(page, await seekPiece(page, me.peca));
    const here = await seekGoal(page, 'muro(1)');
    const door = () => here;
    const act = async (...answers) => { const n = c.plays.length; c.answers.push(...answers); await tap(page, await door()); await wait(() => c.plays.length > n && c.answers.length === 0); return () => c.plays.slice(n); };
    const says = async (why, want, sent, count) => {
      if (!(await wait(async () => (await said(page)) === want && !(await state(page)).esperando))) problem(`${why}: a tela diz ${JSON.stringify(await said(page))}`);
      const got = sent();
      if (got.length !== count || new Set(got.map((p) => p.id)).size !== 1) problem(`${why}: ${got.length} pedidos, ids ${JSON.stringify(got.map((p) => p.id))}`);
    };
    await says('a recusa', 'Recusado: a peça não alcança a porta.', await act({ recusa: 'nao_alcanca', frase: 'a peça não alcança a porta' }), 1);
    const queue = { status: 409, json: { erro: 'fila_ocupada' } };
    await says('a fila ocupada', 'O gesto não valeu: a mesa está ocupada, tente de novo.', await act(queue, queue, queue), 3);
    await says('pedidos demais', 'Devagar: espere um instante e tente de novo.', await act({ status: 429, json: { erro: 'muitos_pedidos' } }), 1);
    await says('a mesa fechada aos jogadores', 'O gesto não valeu: a mesa ainda não está aberta aos jogadores.', await act({ status: 400, json: { erro: 'acao_desconhecida' } }), 1);
    const pages = c.pages.length;
    // sem rede a frase diz que não houve resposta; quando a conferência passa, ela dá lugar à de que a mesa voltou
    const BACK = 'A mesa voltou a responder, e a tela está em dia. Se o gesto não valeu, faça de novo.';
    c.faults.push(...Array(200).fill('network'));
    await says('a rede que cai', 'Sem resposta da mesa: sem conexão com a mesa. A tela vai conferir.', await act('network', 'network'), 2);
    if (!(await wait(() => c.faults.length < 200))) problem('sem saber se valeu, a tela não conferiu');
    c.faults.length = 0;
    if (!(await wait(async () => (await said(page)) === BACK, 40000))) problem(`a rede voltou, e a tela diz ${JSON.stringify(await said(page))}`);
    if (c.pages.length <= pages) problem('a rede voltou, e a tela não conferiu');
    // o prazo de um gesto não solta a espera do seguinte: o primeiro muda a mesa logo, e o segundo não muda nada
    const settled = async () => { const t = Date.now(); await wait(async () => !(await state(page)).esperando, 8000); return Date.now() - t; };
    await act({ ok: true });
    c.push(14);
    if (!(await wait(async () => !(await state(page)).esperando, 2000))) problem('a mudança do primeiro gesto não soltou a tela');
    await sleep(1200);
    await act({ ok: true });
    const took = await settled();
    if (took < 2500) problem(`o segundo gesto esperou só ${took} ms: o prazo do primeiro o soltou`);
    // o gesto durante a espera não sai; a fila que passa na segunda vale, e a mudança que o canal não trouxe é buscada
    let release;
    const hold = new Promise((ok) => { release = ok; });
    const sent = await act({ hold });
    await tap(page, await door());
    if ((await said(page)) !== 'A mesa ainda está respondendo: espere um instante e faça de novo.' || sent().length !== 1) problem(`o gesto durante a espera: ${sent().length} pedidos, e a tela diz ${JSON.stringify(await said(page))}`);
    c.push(15, { quiet: true });
    release();
    if (!(await wait(async () => (await page.eval('window.centelhaJogador.hashDaVista()')) === batchAt(15).hash_visao, 8000))) problem('a mudança que o canal não trouxe não foi buscada');
    if ((await state(page)).esperando) problem('a mudança chegou, e a tela ainda espera');
    await page.send('Page.navigate', { url: 'about:blank' });
    // a resposta que nunca chega: o prazo do pedido, e o da tela (que cobre também a renovação da sessão), a soltam
    for (const [n, soon, want] of [[1, 10000, 'Sem resposta da mesa: a mesa demorou a responder. A tela vai conferir.'], [2, 15000, 'Sem resposta da mesa: ela demorou a responder. A tela vai conferir.']]) {
      const stuck = await table(n, 7, {}, { soon: true });
      if (!stuck.page) return '';
      await stuck.page.eval(`window.__cedo = ${soon}`);
      await tap(stuck.page, await seekPiece(stuck.page, me.peca));
      const there = await seekGoal(stuck.page, 'muro(1)');
      let late;
      stuck.c.answers.push({ hold: new Promise((ok) => { late = ok; }) });
      await tap(stuck.page, there);
      // a conferência passa logo, e a frase dela toma o lugar
      if (!(await wait(async () => [want, BACK].includes(await said(stuck.page)) && !(await state(stuck.page)).esperando, 8000))) problem(`${want}: a resposta presa: a tela diz ${JSON.stringify(await said(stuck.page))}`);
      if (!(await wait(() => stuck.c.pages.length >= 2))) problem('a tela desistiu de esperar e não conferiu');
      if (stuck.c.plays.length !== 1) problem(`a resposta presa: ${stuck.c.plays.length} pedidos`);
      // a jogada tinha valido: a mudança chega como as outras, e a resposta atrasada não muda o que a tela diz
      const hash = stuck.c.push(14);
      late();
      if (!(await wait(async () => (await stuck.page.eval('window.centelhaJogador.hashDaVista()')) === hash))) problem('a mudança da jogada atrasada não entrou');
      await frame(stuck.page);
      if (![BACK, ''].includes(await said(stuck.page)) || (await state(stuck.page)).esperando) problem(`a resposta atrasada mudou a tela: ${JSON.stringify(await said(stuck.page))}`);
      await stuck.page.send('Page.navigate', { url: 'about:blank' });
    }
    return `${c.plays.length} pedidos`;
  }

  if (viewer === 'imagem') {
    const { c, page } = await table(0, 44);
    if (!page) return '';
    const foe = read('vistas/44.json').resposta.vista.pecas.find((p) => !('dono' in p) && !p.aliado).peca;
    const image = async () => (await state(page)).pecas.find((p) => p.id === foe).imagem;
    const label = async () => (await state(page)).pecas.find((p) => p.id === foe).nome;
    const named = async (nome, shows) => {
      c.rename([{ numero: foe, nome, arte: null }]);
      if (!(await wait(async () => (await label()) === shows))) problem(`o nome ${JSON.stringify(nome)} não chegou`);
      await sleep(500);
      await frame(page);
    };
    const asks = async (why, want) => { const now = await pictureRequests(page); if (JSON.stringify(now) !== JSON.stringify(want)) problem(`${why}: a página pediu ${JSON.stringify(now)}, e não ${JSON.stringify(want)}`); };
    const drawn = async (why, want) => { const ok = await wait(async () => (await image()) === want); if (!ok) problem(`${why}: a peça mostra ${JSON.stringify(await image())}, e não ${JSON.stringify(want)}`); };
    if (!(await wait(async () => (await pictureRequests(page)).length > 0))) problem('a página não pediu a lista das imagens');
    await sleep(500);
    await drawn('sem nome', null);
    await asks('sem nome', [LIST]);
    // um nome qualquer, um parecido e o que duas criaturas têm
    for (const name of ['Fera', 'Lobo velho', 'Urso-pardo']) {
      await named(name, name);
      await drawn(`com o nome ${name}`, null);
      await asks(`com o nome ${name}`, [LIST]);
    }
    await photograph(page, 'jogador-tela', 'jogador-sem');
    await named('XÓRN 2', 'XÓRN 2');
    await drawn('com o nome da criatura', `${base}${XORN}`);
    await asks('com o nome da criatura', [LIST, XORN]);
    await photograph(page, 'jogador-tela', 'jogador-xorn');
    await named('Lobo', 'Lobo');
    await drawn('com o nome de outra', `${base}${WOLF}`);
    await photograph(page, 'jogador-tela', 'jogador-lobo');
    await named(null, 'Desconhecido');
    await drawn('com o nome escondido', null);
    const all = await page.eval('document.documentElement.outerHTML + window.centelhaJogador.estado() + JSON.stringify(Object.entries(localStorage)) + JSON.stringify(Object.entries(sessionStorage))');
    if (/xorn|lobo/i.test(all.replace(/<script[\s\S]*?<\/script>/g, ''))) problem('com o nome escondido, a página ainda diz que criatura é');
    await named('Xorn', 'Xorn');
    await drawn('com o nome de volta', `${base}${XORN}`);
    await asks('no fim', [LIST, XORN, WOLF]);
    // a página que abre com o nome já escondido não sabe de nada: só a lista
    bank.combat(id(1), openedAt(44));
    const other = await open(`?id=${id(1)}`);
    if (!(await ready(other))) return '';
    if (!(await wait(async () => (await pictureRequests(other)).length > 0))) problem('a segunda aba não pediu a lista');
    await sleep(500);
    if (JSON.stringify(await pictureRequests(other)) !== JSON.stringify([LIST])) problem(`a segunda aba pediu ${JSON.stringify(await pictureRequests(other))}`);
    // a imagem que falha e, depois, a lista que falha: a peça fica como era, e a tela segue
    for (const [n, blocked] of [[2, XORN], [3, LIST]]) {
      bank.combat(id(n), openedAt(44, { aparencias: [{ numero: foe, nome: 'Xorn', arte: null }] }));
      const tab = await env.newTab(env.contextId, ctx);
      await tab.send('Network.enable');
      await tab.send('Network.setBlockedURLs', { urls: [`*${blocked}*`] });
      const { page: bad } = await env.openWithIslands(env.contextId, ctx, `${origin}${base}${rel}?id=${id(n)}`, tab);
      if (!(await ready(bad))) return '';
      await sleep(1500);
      const s = await state(bad);
      if (!s.desenho || s.pecas.some((p) => p.imagem !== null) || !s.pecas.some((p) => p.nome === 'Xorn') || (await notice(bad)) !== null) problem(`sem ${blocked}: ${JSON.stringify(s.pecas)}, aviso ${JSON.stringify(await notice(bad))}`);
    }
    return 'só pelo nome à mostra';
  }

  if (viewer === 'canário') {
    const good = openedAt(44);
    const foe = JSON.parse(good.vista).pecas.find((p) => !('dono' in p) && !p.aliado).peca;
    const c = bank.combat(id(0), { ...good, anotacao: CANARY, avisos: [{ seq: 1, peca: 7, texto: CANARY }], aparencias: [{ numero: foe, nome: 'Lobo', arte: null, nota: CANARY }, { numero: 5, nome: CANARY, arte: CANARY }] });
    const page = await open(`?id=${id(0)}`);
    if (!(await ready(page)) || !(await live(page, c))) return '';
    // o canal também manda o que não devia: um campo a mais, um nome de quem não está à vista, um evento desconhecido
    c.channel.send('nota', { texto: CANARY });
    c.push(45);
    c.rename([{ numero: foe, nome: 'Raposa', arte: CANARY, nota: CANARY }, { numero: 5, nome: CANARY, arte: null }, { numero: foe, nome: null, nome_texto: CANARY }]);
    if (!(await wait(async () => c.pages.length >= 2 && place(await state(page)) === viewOf(45)))) problem('o lote do canal não entrou');
    // a resposta com os nomes, e o que veio a mais nela, já entrou quando o nome novo aparece
    if (!(await wait(async () => (await state(page)).pecas.some((p) => p.nome === 'Raposa')))) problem('o nome que o Mestre deu não aparece');
    await frame(page);
    const all = await page.eval("document.documentElement.outerHTML + window.centelhaJogador.estado() + JSON.stringify(Object.entries(localStorage)) + JSON.stringify(Object.entries(sessionStorage))");
    if (all.includes(CANARY)) problem(`o que não devia chegar apareceu: ${JSON.stringify(all.slice(Math.max(0, all.indexOf(CANARY) - 80), all.indexOf(CANARY) + 60))}`);
    if (ctx.messages.some((m) => m.includes(CANARY))) problem('o console mostra o que não devia chegar');
    return 'nada passou';
  }
  return '';
}
