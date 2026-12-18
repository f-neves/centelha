// O "Adicionar à Mesa" do bestiário na Prova 2 (tarefa 108), contra o servidor de contas falso do `p2-sessao.mjs`,
// com as rotas acrescentadas aqui. Nenhuma conta de verdade; nenhum pedido para fora da máquina.
//
// O `hydration.mjs` põe `BESTIARY_TABLE_ENTRIES` na fila (a página `bestiario/`, uma entrada por cenário) e chama
// `checkBestiaryTablePart`. Em toda entrada: a página não baixa o pacote das Criaturas antes do clique, e baixa
// depois. O que cada uma prova:
//
//   mesa: sem configuração  o site sem a conta: o aviso "Sem mesas" e nenhum pedido ao servidor;
//   mesa: sem sessão        a pergunta "Precisa entrar"; "Cancelar" fica na página, "Entrar" vai para `entrar`; não lê
//                           as tabelas;
//   mesa: sem mesas         o aviso "Nenhuma mesa";
//   mesa: com mesas         a janela: o título com o nome, a linha de baixo, a nota de quem já tem, as mesas em ordem de
//                           nome com o nome escapado, a caixa de quem já tem marcada, "Todas as mesas" (marca e
//                           desmarca todas, e acompanha as outras); o foco dentro dela, o Tab e o Shift+Tab presos, o
//                           nome acessível; "Cancelar" e o Esc não gravam; o "Salvar" grava só o que mudou (entra, e
//                           depois sai) e mostra o aviso de feito; e o segundo clique enquanto a janela carrega não
//                           abre outra;
//   mesa: erro do banco     a leitura das mesas que falha mostra o erro; e, com a leitura boa, a gravação que falha
//                           também;
//   mesa: pacote recusado   o pacote das Criaturas que não carrega mostra o aviso logo depois do botão, e o clique
//                           seguinte baixa de novo (tarefa 108b).
import { NO_CONFIG_HEADER, fakeUser } from './p2-sessao.mjs';

const REL = 'bestiario/';
const VIEWERS = ['mesa: sem configuração', 'mesa: sem sessão', 'mesa: sem mesas', 'mesa: com mesas', 'mesa: erro do banco', 'mesa: pacote recusado'];
export const BESTIARY_TABLE_ENTRIES = VIEWERS.map((viewer) => ({ rel: REL, part: null, viewer }));

/** A entrada é do "Adicionar à Mesa"? */
export const isBestiaryTableEntry = (rel, viewer) => rel === REL && VIEWERS.includes(viewer);

/** As recusas que a entrada do erro provoca de propósito (o navegador as anota como erro de carga). */
export const expectedFailure = (viewer, url, text, authUrl) => (viewer === 'mesa: erro do banco'
  && (url?.startsWith(`${authUrl}/rest/v1/mesa_membros`) || url?.startsWith(`${authUrl}/rest/v1/mesa_criaturas`))
  && /status of (403|500)/.test(text))
  || (viewer === 'mesa: pacote recusado' && url?.includes('/pkg/centelha_criaturas') && /ERR_BLOCKED_BY_CLIENT/.test(text));

const TABLE_A = 'p2-bm-a';
const TABLE_B = 'p2-bm-b';
/** As mesas da pessoa de mentira: fora de ordem, uma sem a mesa embutida, e um nome com HTML. */
const MEMBERS = [
  { papel: 'mestre', mesa: { id: TABLE_B, nome: 'Mesa <Sul>' } },
  { papel: 'mestre', mesa: null },
  { papel: 'mestre', mesa: { id: TABLE_A, nome: 'alfa' } },
];
const fail = (status, message) => ({ status, json: { code: 'XX000', details: null, hint: null, message } });

/** Quais mesas já têm cada criatura, por cenário (cada entrada registra o seu). */
const inside = new WeakMap();
const routed = new WeakSet();

function addRoutes(fakeAuth) {
  if (routed.has(fakeAuth)) return;
  routed.add(fakeAuth);
  const denied = { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
  const mine = (session) => session?.bm;
  // as mesas em que a pessoa é Mestre: a consulta da janela, que nenhuma outra página faz
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/mesa_membros' && q?.papel === 'eq.mestre' && q?.select === 'papel,mesa:mesas(id,nome)', ({ session }) => {
    if (!session) return denied;
    if (mine(session) === 'sem mesas') return { json: [] };
    if (mine(session) === 'erro do banco' && !session.readOk) return fail(500, 'falhou de propósito');
    return { json: MEMBERS };
  }, { first: true });
  // quais já têm a criatura
  fakeAuth.route('GET', (p, q) => p === '/rest/v1/mesa_criaturas' && q?.select === 'mesa_id' && !!q?.monstro_id, ({ entry, session }) => {
    if (!mine(session)) return { next: true };
    const id = entry.query.monstro_id.replace(/^eq\./, '');
    return { json: [...(inside.get(session)?.get(id) ?? [])].map((mesa_id) => ({ mesa_id })) };
  }, { first: true });
  fakeAuth.route('POST', (p) => p === '/rest/v1/mesa_criaturas', ({ entry, session }) => {
    if (!mine(session)) return { next: true };
    if (mine(session) === 'erro do banco') return fail(403, 'sem permissão');
    for (const r of JSON.parse(entry.body || '[]')) {
      const map = inside.get(session);
      if (!map.has(r.monstro_id)) map.set(r.monstro_id, new Set());
      map.get(r.monstro_id).add(r.mesa_id);
    }
    return { status: 201 };
  }, { first: true });
  fakeAuth.route('DELETE', (p, q) => p === '/rest/v1/mesa_criaturas' && !!q?.monstro_id, ({ entry, session }) => {
    if (!mine(session)) return { next: true };
    const id = entry.query.monstro_id.replace(/^eq\./, '');
    const out = (entry.query.mesa_id ?? '').replace(/^in\.\(/, '').replace(/\)$/, '').split(',').map((s) => s.replace(/"/g, ''));
    for (const t of out) inside.get(session)?.get(id)?.delete(t);
    return { status: 204 };
  }, { first: true });
}

/**
 * Roda a entrada `viewer`. `env`: `{ server, base, fakeAuth, openWithIslands, newTab, contextId }`. Os problemas vão
 * para `ctx.problems`; devolve o resumo da linha da página.
 */
export async function checkBestiaryTablePart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  addRoutes(fakeAuth);
  const problem = (m) => ctx.problems.push(`${rel} ${viewer}: ${m}`);
  const calls = [];
  const wasmAsked = [];
  const scenario = viewer.replace(/^mesa: /, '');
  let session = null;
  if (!['sem configuração', 'sem sessão', 'pacote recusado'].includes(scenario)) {
    session = fakeAuth.register({ user: fakeUser('Ana'), bm: scenario });
    inside.set(session, new Map());
    ctx.session = { scenario: session, kind: 'valida' };
  }
  const tab = await env.newTab(env.contextId, ctx);
  if (scenario === 'sem configuração') await tab.send('Network.setExtraHTTPHeaders', { headers: { [NO_CONFIG_HEADER]: '1' } });
  await tab.send('Network.enable');
  tab.on('Network.requestWillBeSent', (p) => {
    const { method, url } = p.request;
    if (url.includes('/pkg/') && url.split('?')[0].endsWith('.wasm')) wasmAsked.push(url.split('?')[0].split('/').pop());
    if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') {
      const u = new URL(url);
      calls.push({ method, path: u.pathname, query: decodeURIComponent(u.search), body: p.request.postData ?? null });
    }
  });
  const { page, hydrateMs } = await env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${rel}`, tab);
  const ev = (e) => page.eval(e);
  const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const rest = () => calls.filter((c) => c.path.startsWith('/rest/'));
  const card = JSON.parse(await ev(`JSON.stringify((() => { const c = document.querySelector('.besta-list .besta'); return { id: c.id, nome: c.querySelector('.besta-nome')?.childNodes[0]?.textContent?.trim() }; })())`));
  if (wasmAsked.includes('centelha_criaturas_bg.wasm')) problem('a página baixou o pacote das Criaturas antes do clique');
  const click = () => ev(`document.getElementById(${JSON.stringify(card.id)}).querySelector('.besta-mesa').click()`);
  // O clique que vem logo depois de outro fluxo: repete até abrir um aviso ou a janela, por até 5 s (tarefa 128). A
  // trava do "Adicionar à Mesa" (`Busy`, bestiario_mesa/busy.rs) só solta quando o fluxo anterior acaba, no
  // `close` do aviso; com a máquina carregada isso passava dos 300 ms do `pressUi`, o clique caía com a trava presa
  // e nada abria. Repetir é seguro: com a trava presa, o clique extra não começa outro fluxo (até a I001, ele a soltava).
  const clickOpen = async () => {
    const end = Date.now() + 5000;
    do {
      await click();
      if (await page.waitFor("!!document.querySelector('dialog.ui-dlg[open]') || document.getElementById('mesa-dlg')?.open === true", 250).then(() => true, () => false)) return;
    } while (Date.now() < end);
  };
  const uiDialog = () => ev(`JSON.stringify((() => { const d = document.querySelector('dialog.ui-dlg[open]'); if (!d) return null; return { titulo: d.querySelector('.ui-dlg-tit')?.textContent, msg: d.querySelector('.ui-dlg-msg')?.textContent, ok: d.querySelector('.ui-dlg-ok')?.textContent, cancelar: d.querySelector('.ui-dlg-cancelar')?.textContent ?? null, perigo: d.classList.contains('perigo') }; })())`).then(JSON.parse);
  const waitUi = () => page.waitFor("!!document.querySelector('dialog.ui-dlg[open]')", 15000).then(() => uiDialog(), () => null);
  const pressUi = async (sel) => {
    // Espera fechar o aviso respondido (tarefa 126) e depois confere que nenhum outro abriu (tarefa 128): aqui nenhuma
    // resposta abre outro aviso de propósito (o "Entrar", que sai da página, não passa por aqui). O aviso que fecha
    // sai do documento (`ui_dialog`).
    await ev(`(() => { const d = document.querySelector('dialog.ui-dlg[open]'); d.dataset.p2Respondido = ''; d.querySelector(${JSON.stringify(sel)}).click(); })()`);
    await page.waitFor("!document.querySelector('dialog.ui-dlg[data-p2-respondido][open]')", 5000).catch(() => problem(`o aviso não fechou com ${sel}`));
    // o fluxo acaba no evento `close` do aviso, que vem depois do `open` desligar
    await wait(300);
    const other = await uiDialog();
    if (other) problem(`depois de responder com ${sel}, abriu outro aviso: ${JSON.stringify(other)}`);
  };
  const expectUi = async (want, what) => {
    const got = await waitUi();
    if (JSON.stringify(got) !== JSON.stringify(want)) problem(`${what}: ${JSON.stringify(got)}`);
    return got;
  };
  const afterClick = async () => {
    await wait(200);
    if (!wasmAsked.includes('centelha_criaturas_bg.wasm')) problem(`o clique não baixou o pacote das Criaturas: ${JSON.stringify(wasmAsked)}`);
  };
  const name = card.nome;

  if (scenario === 'sem configuração') {
    await click();
    await expectUi({ titulo: 'Sem mesas', msg: 'A área de contas ainda não está ligada neste site.', ok: 'Entendi', cancelar: null, perigo: false }, 'o aviso sem a conta');
    await afterClick();
    await pressUi('.ui-dlg-ok');
    if (calls.length) problem(`sem a conta, a página falou com o servidor: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (scenario === 'sem sessão') {
    const want = { titulo: 'Precisa entrar', msg: 'Entre na sua conta para separar criaturas para as suas campanhas.', ok: 'Entrar', cancelar: 'Cancelar', perigo: false };
    await click();
    await expectUi(want, 'a pergunta sem sessão');
    await afterClick();
    await pressUi('.ui-dlg-cancelar');
    if ((await ev('location.pathname')) !== `${base}${rel}`) problem('"Cancelar" saiu da página');
    await clickOpen();
    await expectUi(want, 'a pergunta sem sessão, de novo');
    await ev("document.querySelector('dialog.ui-dlg[open] .ui-dlg-ok').click()");
    await page.waitFor(`location.pathname.startsWith(${JSON.stringify(`${base}entrar`)})`, 10000)
      .catch(async () => problem(`"Entrar" não foi para ${base}entrar: está em ${await ev('location.pathname').catch(() => '?')}`));
    if (rest().length) problem(`sem sessão a página leu as tabelas: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (scenario === 'pacote recusado') {
    await tab.send('Network.setBlockedURLs', { urls: ['*/pkg/centelha_criaturas*'] });
    await click();
    const shown = () => ev(`JSON.stringify((() => { const p = document.querySelector('.besta-mesa-falha'); return p && { texto: p.textContent, visivel: !p.hidden, papel: p.getAttribute('role'), noCartao: p.closest('.besta')?.id ?? null, depoisDoBotao: p.previousElementSibling?.classList.contains('besta-mesa') ?? false }; })())`).then(JSON.parse);
    await page.waitFor("!!document.querySelector('.besta-mesa-falha:not([hidden])')", 10000).catch(() => {});
    const got = await shown();
    const want = { texto: 'Não deu para abrir a página. Recarregue para tentar de novo.', visivel: true, papel: 'alert', noCartao: card.id, depoisDoBotao: true };
    if (JSON.stringify(got) !== JSON.stringify(want)) problem(`o aviso do pacote recusado: ${JSON.stringify(got)}`);
    if (await uiDialog()) problem('com o pacote recusado, abriu um aviso do pacote');
    await tab.send('Network.setBlockedURLs', { urls: [] });
    await clickOpen();
    await expectUi({ titulo: 'Precisa entrar', msg: 'Entre na sua conta para separar criaturas para as suas campanhas.', ok: 'Entrar', cancelar: 'Cancelar', perigo: false }, 'o segundo clique, com o pacote de volta');
    await afterClick();
    if ((await shown())?.visivel) problem('o aviso do pacote recusado ficou depois do segundo clique');
    await pressUi('.ui-dlg-cancelar');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (scenario === 'sem mesas') {
    await click();
    await expectUi({ titulo: 'Nenhuma mesa', msg: 'Crie uma mesa primeiro para adicionar a criatura à ela.', ok: 'Entendi', cancelar: null, perigo: false }, 'o aviso sem mesas');
    await afterClick();
    await pressUi('.ui-dlg-ok');
    if (rest().some((c) => c.path === '/rest/v1/mesa_criaturas')) problem(`sem mesas a página perguntou pelas criaturas: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (scenario === 'erro do banco') {
    await click();
    await expectUi({ titulo: 'Erro', msg: 'Erro ao buscar suas mesas: falhou de propósito', ok: 'Fechar', cancelar: null, perigo: true }, 'o erro da leitura');
    await afterClick();
    await pressUi('.ui-dlg-ok');
    session.readOk = true;
    await clickOpen();
    await page.waitFor("document.getElementById('mesa-dlg').open", 15000).catch(() => problem('com a leitura boa, a janela não abriu'));
    await ev(`document.querySelector('#md-lista [data-mesa="${TABLE_A}"]').click()`);
    await ev("document.getElementById('md-salvar').click()");
    await expectUi({ titulo: 'Erro', msg: 'Erro: sem permissão', ok: 'Fechar', cancelar: null, perigo: true }, 'o erro da gravação');
    await pressUi('.ui-dlg-ok');
    if (calls.some((c) => c.method === 'DELETE')) problem(`depois do erro ao pôr, a página ainda tirou: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  // com mesas: a criatura já está na mesa do Sul
  inside.get(session).set(card.id, new Set([TABLE_B]));
  const W = `JSON.stringify((() => {
    const d = document.getElementById('mesa-dlg'), e = (id) => document.getElementById(id);
    const a = document.activeElement;
    return {
      aberta: d.open, titulo: e('md-t').textContent, sub: e('md-sub').textContent, nota: !e('md-nota').hidden,
      rotulo: d.getAttribute('aria-labelledby'),
      todas: e('md-todas') ? e('md-todas').checked : null,
      mesas: [...document.querySelectorAll('#md-lista [data-mesa]')].map((c) => [c.dataset.mesa, c.closest('label').querySelector('.mi-n').textContent, c.checked, c.closest('label').querySelector('.mi-e').textContent]),
      foco: !a || a === document.body ? 'navegador' : d.contains(a) ? (a.id || a.dataset.mesa || a.tagName) : 'fora: ' + a.tagName + (a.className ? '.' + a.className : ''),
    };
  })())`;
  const state = async () => JSON.parse(await ev(W));
  const writes = () => calls.filter((c) => ['POST', 'DELETE'].includes(c.method) && c.path === '/rest/v1/mesa_criaturas');
  const opened = async (what) => {
    await page.waitFor("document.getElementById('mesa-dlg').open", 15000).catch(() => problem(`${what}: a janela não abriu`));
    return state();
  };
  // dois cliques seguidos: uma janela só
  await click();
  await click();
  let got = await opened('o primeiro clique');
  await afterClick();
  const memberReads = () => calls.filter((c) => c.method === 'GET' && c.path === '/rest/v1/mesa_membros').length;
  if (memberReads() !== 1) problem(`os dois cliques seguidos leram as mesas ${memberReads()} vezes`);
  const say = (m) => problem(`a janela, ${m}: ${JSON.stringify(got)}`);
  if (got.titulo !== `${name} nas suas mesas`) say('o título');
  if (got.sub !== 'Marque as campanhas que recebem esta criatura.' || !got.nota) say('a linha de baixo e a nota');
  if (got.rotulo !== 'md-t') say('o nome acessível');
  if (JSON.stringify(got.mesas) !== JSON.stringify([[TABLE_A, 'alfa', false, ''], [TABLE_B, 'Mesa <Sul>', true, 'já está lá']]) || got.todas !== false) say('as mesas, em ordem, com a marcada');
  if (got.foco === 'navegador' || got.foco.startsWith('fora')) say('o foco ao abrir');
  // o Tab e o Shift+Tab ficam na janela: a página de trás é inerte (`showModal`), e depois do último controle o foco
  // passa pelo próprio navegador (`navegador`) e volta ao primeiro, como nos outros `<dialog>` do site
  const key = async (shift) => {
    await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9, modifiers: shift ? 8 : 0 });
    await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Tab', code: 'Tab', windowsVirtualKeyCode: 9, modifiers: shift ? 8 : 0 });
  };
  const seen = [];
  for (const shift of [false, false, false, false, false, false, true, true, true, true, true, true]) {
    await key(shift);
    seen.push((await state()).foco);
  }
  if (seen.some((f) => f.startsWith('fora')) || !seen.includes('md-salvar') || seen.filter((f) => f !== 'navegador').length < 8) problem(`o Tab saiu da janela: ${JSON.stringify(seen)}`);
  // "Todas as mesas"
  await ev("document.getElementById('md-todas').click()");
  got = await state();
  if (!got.mesas.every((m) => m[2])) say('"Todas as mesas" não marcou todas');
  await ev(`document.querySelector('#md-lista [data-mesa="${TABLE_A}"]').click()`);
  got = await state();
  if (got.todas !== false) say('"Todas as mesas" não acompanhou a caixa desmarcada');
  await ev(`document.querySelector('#md-lista [data-mesa="${TABLE_A}"]').click()`);
  got = await state();
  if (got.todas !== true) say('"Todas as mesas" não acompanhou a caixa marcada');
  // "Cancelar" e o Esc não gravam
  await ev("document.getElementById('md-cancelar').click()");
  await page.waitFor("!document.getElementById('mesa-dlg').open", 5000).catch(() => problem('"Cancelar" não fechou a janela'));
  await clickOpen();
  got = await opened('o clique depois do "Cancelar"');
  if (JSON.stringify(got.mesas.map((m) => m[2])) !== '[false,true]') say('a janela reaberta não voltou ao que está no banco');
  await ev(`document.querySelector('#md-lista [data-mesa="${TABLE_A}"]').click()`);
  await page.send('Input.dispatchKeyEvent', { type: 'keyDown', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await page.send('Input.dispatchKeyEvent', { type: 'keyUp', key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 });
  await page.waitFor("!document.getElementById('mesa-dlg').open", 5000).catch(() => problem('o Esc não fechou a janela'));
  await wait(300);
  if (writes().length) problem(`"Cancelar" ou o Esc gravaram: ${JSON.stringify(writes())}`);
  // entra na mesa alfa
  await clickOpen();
  await opened('o clique para pôr');
  await ev(`document.querySelector('#md-lista [data-mesa="${TABLE_A}"]').click()`);
  await ev("document.getElementById('md-salvar').click()");
  await expectUi({ titulo: 'Pronto', msg: `${name} entrou em alfa. Ela fica na aba Criaturas da mesa, e só chega aos jogadores quando você liberar.`, ok: 'Entendi', cancelar: null, perigo: false }, 'o aviso de feito ao pôr');
  await pressUi('.ui-dlg-ok');
  const put = writes();
  if (put.length !== 1 || put[0].method !== 'POST' || JSON.stringify(JSON.parse(put[0].body)) !== JSON.stringify([{ mesa_id: TABLE_A, monstro_id: card.id }])) problem(`a gravação ao pôr: ${JSON.stringify(put)}`);
  // sai da mesa do Sul
  await clickOpen();
  got = await opened('o clique para tirar');
  if (JSON.stringify(got.mesas.map((m) => m[2])) !== '[true,true]' || got.todas !== true) say('depois de pôr, as duas marcadas');
  await ev(`document.querySelector('#md-lista [data-mesa="${TABLE_B}"]').click()`);
  await ev("document.getElementById('md-salvar').click()");
  await expectUi({ titulo: 'Pronto', msg: `${name} saiu de Mesa <Sul>.`, ok: 'Entendi', cancelar: null, perigo: false }, 'o aviso de feito ao tirar');
  await pressUi('.ui-dlg-ok');
  const all = writes();
  if (all.length !== 2 || all[1].method !== 'DELETE' || !all[1].query.includes(`monstro_id=eq.${card.id}`) || !all[1].query.includes(`mesa_id=in.(${TABLE_B})`)) problem(`a gravação ao tirar: ${JSON.stringify(all)}`);
  // o "Salvar" sem mudança não grava nem avisa
  await clickOpen();
  await opened('o clique sem mudança');
  await ev("document.getElementById('md-salvar').click()");
  await wait(500);
  if (writes().length !== 2 || (await uiDialog())) problem('o "Salvar" sem mudança gravou ou avisou');
  return `ilhas em ${hydrateMs} ms`;
}
