// As entradas de `personagem/` na Prova 2 (tarefa 071, F4a): a ficha salva, só para ler, contra o servidor de
// contas falso do `p2-sessao.mjs`, com as tabelas respondidas por rotas acrescentadas aqui. Nenhuma conta de
// verdade; nenhum pedido para fora da máquina.
//
// O `hydration.mjs` põe `PERSONAGEM_ENTRIES` na fila no lugar da entrada simples da página e chama
// `checkPersonagemPart`. O que cada entrada prova:
//
//   sem configuração        o aviso à vista; nenhum pacote da conta, nenhum pedido ao servidor; a ilha da ficha
//                           não desenha nada nem toca no `localStorage` da `ficha/`;
//   sem sessão              a página manda para `entrar/?proximo=<caminho com a consulta>` e não lê as tabelas;
//   com sessão              a ilha hidrata ANTES de a ficha chegar (a leitura do personagem demora): o cabeçalho
//                           (o "voltar", a mesa, o nome, a trilha, o XP), o recado escapado, os quatro textos só
//                           para ler, a ficha salva no painel (um nome com "</script>" volta como texto), os pontos
//                           do readOnly do site atual (o que ele não escreve, o que desliga e o que esconde), e, depois
//                           de clicar e digitar em tudo, nem o DOM da ficha nem o `localStorage` mudam; o
//                           `centelha:ficha` da `ficha/` fica igual antes e depois; `?novo=1&mesa=` cria e vai
//                           para a ficha nova;
//   com sessão, ilha depois a ficha chega ANTES de a ilha hidratar (o WebAssembly da ficha demora): a ilha a lê
//                           do `#ficha-salva` que já existe.
import { NO_CONFIG_HEADER, fakeUser } from './p2-sessao.mjs';

export const PERSONAGEM_REL = 'personagem/';
export const PERSONAGEM_ENTRIES = [
  { rel: PERSONAGEM_REL, part: null, viewer: 'sem configuração' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'sem sessão' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão' },
  { rel: PERSONAGEM_REL, part: null, viewer: 'com sessão, ilha depois' },
];

/** A entrada é de `personagem/`? */
export const isPersonagemEntry = (rel, viewer) => rel === PERSONAGEM_REL && PERSONAGEM_ENTRIES.some((e) => e.viewer === viewer);

const SHEET_KEY = 'centelha:ficha';
/** A ficha da `ficha/` que a pessoa já tinha no navegador: a página da ficha salva não a lê nem a grava. */
const LOCAL_SHEET = JSON.stringify({ id: { nome: 'Ficha local, não é esta' } });
// um nome que, lido como HTML, fecharia o <script> e rodaria código (`__p2pwn`)
const NAME = 'Aria </script><img src=x onerror="window.__p2pwn=1">';
const NOTE = 'Baixe a <Força>';

/** O personagem, a mesa e o XP da pessoa de mentira. */
function data(user) {
  return {
    character: {
      id: 'p2-pers-1', dono_id: user.id, mesa_id: 'p2-mesa-1', nome: 'Aria', status: 'rascunho',
      // uma peça em cada lista, para os pontos do readOnly terem o que desligar
      ficha: {
        id: { nome: NAME, conceito: 'Bardo' }, peso: '70', budget: 900,
        arsenal: [{ uid: 'p2a', ref: 'a:espada-longa' }], equip: { armaduras: [{ uid: 'p2r', base: 'couro', vestida: true }] },
        bolsas: [{ nome: 'Mochila', itens: [{ item: 'Corda', peso: '1', preco: '2' }] }],
        anteNom: { aliados: [{ u: 'p2n', n: 'Bran', v: 1 }] },
      },
      descricao: 'alta', historia: 'veio do sul', background: null, anotacoes: 'nota <b>',
      revisao_nota: NOTE, imagem_path: null, imagem_pos: null,
    },
    table: { id: 'p2-mesa-1', nome: 'Mesa do Norte', mestre_id: 'outra-pessoa', xp_inicial: 1500 },
    xp: { xp: 1800 },
  };
}

// o personagem `-lento` demora a chegar (a ordem "ilha antes"); pelo id, porque as entradas correm juntas
const SLOW_MS = 2500;
const routed = new WeakSet();
function addRoutes(fakeAuth) {
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  const eq = (q, k) => (q?.[k] ?? '').replace(/^eq\./, '');
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/personagens' && !!q?.id, async ({ session, entry }) => {
    if (!session) return denied;
    const id = eq(entry.query, 'id');
    if (id.endsWith('-lento')) await new Promise((ok) => setTimeout(ok, SLOW_MS));
    const c = { ...data(session.user).character, id };
    return { json: id.startsWith('p2-pers-1') ? [c] : [] };
  });
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/mesas' && !!q?.id, ({ session }) => (session ? { json: [data(session.user).table] } : denied));
  fakeAuth.route('GET', (p) => p === '/rest/v1/personagem_xp', ({ session }) => (session ? { json: [data(session.user).xp] } : denied));
  fakeAuth.route('POST', (p) => p === '/rest/v1/personagens', ({ session }) => (session ? { status: 201, json: { id: 'p2-ficha-nova' } } : denied));
}

// a ordem dos três momentos: a ficha chegou ao DOM, as ilhas hidrataram, o painel desenhou
const ORDER_PROBE = `window.__p2ordem = {};
(() => {
  const mark = (k) => { if (!(k in window.__p2ordem)) window.__p2ordem[k] = performance.now(); };
  new MutationObserver(() => {
    if (document.getElementById('ficha-salva')) mark('dados');
    if (document.documentElement && document.documentElement.dataset.islands === 'hydrated') mark('ilhas');
    if (document.querySelector('#raca-sel option')) mark('painel');
  }).observe(document, { subtree: true, childList: true, attributes: true });
})();`;

/**
 * Roda a entrada `viewer`. `env`: `{ server, base, fakeAuth, openWithIslands, newTab, contextId }`.
 * Os problemas vão para `ctx.problems`; devolve o resumo da linha da página.
 */
export async function checkPersonagemPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  addRoutes(fakeAuth);
  const problem = (m) => ctx.problems.push(`personagem ${viewer}: ${m}`);
  const calls = [];
  const packageRequests = [];
  const open = async (path, { header = false, slowSheet = 0 } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const { method, url } = p.request;
      if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') calls.push({ method, path: new URL(url).pathname, query: new URL(url).search, body: p.request.postData ?? null });
      if (url.includes('centelha_conta')) packageRequests.push(url);
    });
    await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: `if (!localStorage.getItem(${JSON.stringify(SHEET_KEY)})) localStorage.setItem(${JSON.stringify(SHEET_KEY)}, ${JSON.stringify(LOCAL_SHEET)});` });
    await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: ORDER_PROBE });
    if (slowSheet) {
      await tab.send('Fetch.enable', { patterns: [{ urlPattern: '*pkg/centelha_ficha_bg.wasm*' }] });
      tab.on('Fetch.requestPaused', (p) => {
        setTimeout(() => tab.send('Fetch.continueRequest', { requestId: p.requestId }).catch(() => {}), slowSheet);
      });
    }
    if (header) await tab.send('Network.setExtraHTTPHeaders', { headers: { [NO_CONFIG_HEADER]: '1' } });
    return env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${path}`, tab);
  };
  const ev = (page, e) => page.eval(e);
  const local = (page) => ev(page, `JSON.stringify(Object.keys(localStorage).filter((k) => k.startsWith('centelha:ficha')).map((k) => [k, localStorage.getItem(k)]))`);
  const LOCAL_WANT = JSON.stringify([[SHEET_KEY, LOCAL_SHEET]]);

  if (viewer === 'sem configuração') {
    const { page, hydrateMs } = await open(`${rel}?id=p2-pers-1`, { header: true });
    await new Promise((ok) => setTimeout(ok, 500));
    const got = await ev(page, `({ setup: !document.getElementById('setup').hidden, loading: !document.getElementById('carregando').hidden, pg: !document.getElementById('pg').hidden,
      dados: !!document.getElementById('ficha-salva'), painel: document.querySelectorAll('#raca-sel option').length })`);
    if (!got.setup || got.loading || got.pg || got.dados || got.painel) problem(`o aviso à vista e nada da ficha: ${JSON.stringify(got)}`);
    if (packageRequests.length) problem('sem a configuração a página baixou o pacote da conta');
    if (calls.length) problem(`sem a configuração a página pediu ao servidor: ${JSON.stringify(calls)}`);
    if ((await local(page)) !== LOCAL_WANT) problem(`o localStorage da ficha/ mudou: ${await local(page)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'sem sessão') {
    const { page, hydrateMs } = await open(`${rel}?id=p2-pers-1`);
    const want = `?proximo=${encodeURIComponent(`${base}${rel}?id=p2-pers-1`)}`;
    await page.waitFor(`location.pathname === ${JSON.stringify(`${base}entrar/`)} && location.search === ${JSON.stringify(want)}`, 15000)
      .catch(async () => problem(`não foi para entrar/${want}: está em ${await ev(page, 'location.pathname + location.search').catch(() => '?')}`));
    if (calls.some((c) => c.path.startsWith('/rest/'))) problem(`sem sessão a página leu as tabelas: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  const user = fakeUser('Ana');
  const scenario = fakeAuth.register({ user });
  ctx.session = { scenario, kind: 'valida' };
  const after = viewer === 'com sessão, ilha depois';
  const { page, hydrateMs } = await open(`${rel}?id=${after ? 'p2-pers-1' : 'p2-pers-1-lento'}`, { slowSheet: after ? 3000 : 0 });
  await page.waitFor("document.querySelector('#raca-sel option') && document.querySelector('.idrow .txt[data-id=nome]').value !== ''", 20000)
    .catch(() => problem('a ficha salva não apareceu no painel'));
  const order = await ev(page, 'window.__p2ordem');
  const { dados, ilhas, painel } = order;
  if (after ? !(dados < ilhas && ilhas <= painel) : !(ilhas < dados && dados <= painel)) problem(`a ordem (${after ? 'ficha, ilhas, painel' : 'ilhas, ficha, painel'}): ${JSON.stringify(order)}`);
  if ((await local(page)) !== LOCAL_WANT) problem(`o localStorage da ficha/ mudou na abertura: ${await local(page)}`);
  if (after) {
    // a ficha que já estava lá também traz o XP da mesa
    const orc = await ev(page, "((b) => [b.value, b.disabled])(document.getElementById('xpBudget'))");
    if (JSON.stringify(orc) !== JSON.stringify(['1800', true])) problem(`o XP da mesa com a ilha depois: ${JSON.stringify(orc)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  const got = await ev(page, `(() => {
    const t = (id) => document.getElementById(id)?.textContent ?? null;
    const crumbs = [...document.querySelectorAll('main.content nav.crumbs > *')].filter((e) => !e.classList.contains('crumb-sep')).map((e) => [e.textContent, e.getAttribute('href')]);
    const ta = [...document.querySelectorAll('textarea[data-campo]')].map((e) => [e.dataset.campo, e.value, e.readOnly]);
    return { back: [t('link-mesa'), document.getElementById('link-mesa').getAttribute('href')], mesa: t('pers-mesa'), nome: t('pers-nome'), xp: t('xp-nota'),
      recado: document.getElementById('revisao-box').innerHTML, recadoVisto: !document.getElementById('revisao-box').hidden, crumbs, ta,
      fichaNome: document.querySelector('.idrow .txt[data-id=nome]').value, scripts: document.querySelectorAll('#ficha-salva').length, pwn: window.__p2pwn ?? null, imgs: document.querySelectorAll('#ficha-wrap img[onerror]').length,
      loading: !document.getElementById('carregando').hidden, erro: !document.getElementById('erro').hidden,
      historia: !!document.querySelector('.ftab-bar [data-ftab=historia]'),
      orc: ((b) => [b.value, b.disabled, b.title, document.getElementById('xpRem').textContent, document.getElementById('ficha-salva').getAttribute('data-orcamento')])(document.getElementById('xpBudget')) };
  })()`);
  const say = (m) => problem(`${m}: ${JSON.stringify(got)}`);
  if (got.loading || got.erro) say('o "Carregando…" e o erro deviam estar escondidos');
  if (got.back[0] !== '‹ voltar à mesa' || got.back[1] !== `${base}mesa/grupo?id=p2-mesa-1`) say('o "voltar" do jogador');
  if (got.mesa !== 'Mesa: Mesa do Norte' || got.nome !== 'Aria' || got.xp !== 'XP definido pelo mestre: 1800') say('o cabeçalho');
  if (got.recado !== '<strong>O mestre pediu ajustes:</strong> Baixe a &lt;Força&gt;' || !got.recadoVisto) say('o recado escapado');
  const wantCrumbs = [['Início', base], ['Mesas / Fichas', `${base}mesas`], ['Mesa do Norte', `${base}mesa/grupo?id=p2-mesa-1`], ['Aria', null]];
  if (JSON.stringify(got.crumbs) !== JSON.stringify(wantCrumbs)) say('a trilha');
  if (JSON.stringify(got.ta) !== JSON.stringify([['descricao', 'alta', true], ['historia', 'veio do sul', true], ['background', '', true], ['anotacoes', 'nota <b>', true]])) say('os quatro textos só para ler');
  if (got.fichaNome !== NAME || got.scripts !== 1 || got.pwn !== null || got.imgs !== 0) say('a ficha salva no painel, com o nome como texto');
  if (!got.historia) say('a aba História');
  // o XP do mestre no lugar do da ficha, com o campo travado (budgetValor e budgetLocked)
  if (JSON.stringify(got.orc.slice(0, 3)) !== JSON.stringify(['1800', true, 'O XP é definido pelo mestre da mesa.']) || got.orc[4] !== '1800' || !/^\d+$/.test(got.orc[3]) || +got.orc[3] > 1800) say('o XP da mesa');

  // o que o readOnly do site atual não escreve e o que ele desliga
  const ro = await ev(page, `(() => {
    const q = (s) => document.querySelectorAll('#pg ' + s).length;
    const off = (s) => [...document.querySelectorAll('#pg ' + s)].every((e) => e.disabled);
    const rd = (s) => [...document.querySelectorAll('#pg ' + s)].every((e) => e.readOnly);
    return {
      ausentes: ['[data-ars-add]', '[data-arm-add]', '[data-ars-rm]', '[data-arm-rm]', '[data-eqm-tog]', '[data-eqm-reset]', '[data-bolsa-add]', '[data-bolsa-rm]', '[data-ante-add]', '[data-ante-rm]', '.eq-enq-dica', '.eq-peca[tabindex]'].filter((s) => q(s) > 0),
      presentes: ['.eq-peca[data-ars]', '.eq-peca[data-arm-peca]', '[data-arm-vestir]', '.bolsa', '[data-bolsa]', '[data-fa-carga]', '[data-ante-nome]', '#raca-sel', '#xpBudget', '.idrow .txt', '#corpo-massa'].filter((s) => q(s) === 0),
      ligados: ['[data-arm-vestir]', '[data-bolsa]', '[data-bolsa-nome]', '[data-bolsa-peso]', '[data-fa-carga]', '[data-ante-nome]', '#raca-sel', '#xpBudget', '.ef-card input[type=checkbox]'].filter((s) => !off(s)),
      escreviveis: ['.idrow .txt', '#corpo-massa'].filter((s) => !rd(s)),
      visiveis: ['#f-import', '#f-reset', '.rollv'].filter((s) => [...document.querySelectorAll(s)].some((e) => getComputedStyle(e).display !== 'none')),
    };
  })()`);
  for (const [k, v] of Object.entries(ro)) if (v.length) problem(`o readOnly, ${k}: ${v.join(', ')}`);

  // clicar e digitar em tudo: nada da ficha muda
  const SNAP = `(() => {
    const pg = document.getElementById('pg');
    const vals = [...pg.querySelectorAll('input, select, textarea')].map((e) => (e.type === 'checkbox' ? e.checked : e.value));
    return JSON.stringify([document.getElementById('ficha-wrap').innerHTML, document.querySelector('.pers-cab').innerHTML, vals]);
  })()`;
  const before = await ev(page, SNAP);
  const clicked = await ev(page, `(() => {
    // o que o readOnly do site atual deixa: abrir e fechar, ver e ampliar (o resto é edição); o .rollv ele esconde
    const keep = '.ftab-bar, .barh-tog, #deriv-toggle, #cam-all, #fx-mais, a[href], .rolador, [data-camtog], [data-eftog], [data-ef-all], [data-ef-so], .arte-nm, [data-efpop], [data-eqm-tog], [data-eq-zoom], [data-eq-zoom-arte], .eq-lb-fechar, .trow .nm, .rollv';
    const all = [...document.querySelectorAll('#pg button, #pg .dot, #pg [data-tech], #pg input[type=checkbox], #pg .pill, #pg [data-efeito]')].filter((e) => !e.closest(keep));
    all.forEach((e) => e.click());
    return all.length;
  })()`);
  if (clicked < 20) problem(`poucos alvos para clicar (${clicked}): a ficha desenhou?`);
  for (const sel of ['.idrow .txt[data-id=nome]', '#xpBudget', 'textarea[data-campo=historia]', '#corpo-massa']) {
    await ev(page, `document.querySelector(${JSON.stringify(sel)})?.focus()`);
    await page.send('Input.insertText', { text: 'zz' });
  }
  await new Promise((ok) => setTimeout(ok, 400));
  const afterSnap = await ev(page, SNAP);
  if (afterSnap !== before) problem(`o DOM da ficha mudou depois dos cliques e da digitação (${before.length} para ${afterSnap.length} caracteres)`);
  if ((await local(page)) !== LOCAL_WANT) problem(`o localStorage da ficha/ mudou depois dos cliques: ${await local(page)}`);
  if (calls.some((c) => c.method !== 'GET')) problem(`a ficha só para ler escreveu no servidor: ${JSON.stringify(calls.filter((c) => c.method !== 'GET'))}`);

  // `?novo=1&mesa=`: cria na mesa e vai para a ficha nova
  // a ficha nova sai antes de as ilhas hidratarem, para `personagem?id=` (sem a barra, como o site atual): o
  // servidor da prova não redireciona, e a prova responde o destino com uma página vazia e confere o endereço
  const tab = await env.newTab(env.contextId, ctx);
  await tab.send('Network.enable');
  tab.on('Network.requestWillBeSent', (p) => { const { method, url } = p.request; if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') calls.push({ method, path: new URL(url).pathname, query: new URL(url).search, body: p.request.postData ?? null }); });
  await tab.send('Fetch.enable', { patterns: [{ urlPattern: `*${base}personagem\\?*` }] });
  tab.on('Fetch.requestPaused', (p) => {
    tab.send('Fetch.fulfillRequest', { requestId: p.requestId, responseCode: 200, responseHeaders: [{ name: 'content-type', value: 'text/html; charset=utf-8' }], body: Buffer.from('<!doctype html><link rel="icon" href="data:,"><title>p2</title>').toString('base64') }).catch(() => {});
  });
  await tab.send('Page.enable');
  await tab.goto(`${env.server.origin}${base}${rel}?novo=1&mesa=p2-mesa-1`);
  const novo = { page: tab };
  await novo.page.waitFor(`[${JSON.stringify(`${base}personagem`)}, ${JSON.stringify(`${base}personagem/`)}].includes(location.pathname) && location.search === '?id=p2-ficha-nova'`, 15000)
    .catch(async () => problem(`a ficha nova não abriu: ${await ev(novo.page, 'location.href').catch(() => '?')}`));
  const insert = calls.find((c) => c.method === 'POST' && c.path === '/rest/v1/personagens');
  if (!insert || !insert.body.includes('"mesa_id":"p2-mesa-1"') || !insert.body.includes(`"dono_id":"${user.id}"`)) problem(`o pedido de criar: ${JSON.stringify(insert)}`);
  const strays = fakeAuth.unexpected.filter((u) => !u.includes('/auth/v1/'));
  if (strays.length) problem(`pedidos que o servidor falso não esperava: ${strays.join('; ')}`);
  return `ilhas em ${hydrateMs} ms`;
}
