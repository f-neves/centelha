// As entradas de `configuracoes/` na Prova 2 (tarefa 105): a página das preferências de leitura e a config aplicada
// num capítulo, contra o servidor de contas falso do `p2-sessao.mjs` (o `profiles.config` de cada conta mora nele,
// em `fakeAuth.configs`). Nenhuma conta de verdade; nenhum pedido para fora da máquina.
//
// O `hydration.mjs` põe `PREFS_ENTRIES` na fila no lugar da entrada simples da página (a tela muda o texto ao
// montar: as saídas e a linha da conta) e chama `checkPrefsPart`. O que cada entrada prova:
//
//   sem Supabase       sem os `<meta>` do Supabase: a tela monta igual, só com o pacote comum e o das preferências;
//                      os padrões acesos, as saídas, a paleta (20 cores, o tema em uso) e o contraste (13 pares);
//                      a linha da conta sem conta, com o "Entre" para `entrar/?proximo=`; um botão, um controle
//                      deslizante e uma cor mudam o <html> e o cache na hora, o ↺ desfaz a cor, "Salvo neste
//                      aparelho." depois da espera, o "Restaurar padrão" limpa tudo; nenhum pedido ao servidor;
//   sem conta          com o Supabase e sem sessão: a mesma linha sem conta e nenhum pedido às tabelas;
//   seletor de cor, seletor com a conta
//                      o seletor das 20 cores (tarefa 153): ver o `p2-seletor-de-cor.mjs`;
//   com conta          o `config` da conta chega à tela (o controle, o botão aceso, o <html> e o cache), a linha
//                      diz que está sincronizada, uma leitura só (a da tela, com o `id` da sessão: o `account.js`
//                      não lê nesta página, tarefa 121), e uma mudança vai para a conta (`PATCH`, com o config
//                      inteiro) depois da espera, com "Salvo na sua conta.";
//   leitura lenta      a leitura da conta demora: a fonte mexida antes de ela voltar não sobe sozinha (nenhum `PATCH`
//                      antes da leitura), e o que sobe depois traz a paleta da conta junto; o "Restaurar padrão" feito
//                      antes de a leitura voltar fica restaurado (tarefa 121, itens 10 e 11);
//   leitura falha      a leitura da conta responde 500: a linha diz que as preferências ficam neste aparelho, e o
//                      que o leitor mexe depois fica no cache, com "Salvo neste aparelho." e nenhum `PATCH`; a
//                      conta fica como estava (tarefa 123, item 1);
//   gravação lenta     o primeiro `PATCH` demora: o segundo só sai quando ele volta, os dois não se cruzam, e a
//                      conta fica com a mudança mais nova (tarefa 123, item 3);
//   tema pela barra    com conta: Clássico em `configuracoes/`, Legível pelos botões da barra num capítulo e a volta
//                      a `configuracoes/`: a página fica em Legível (a barra gravou o tema no `centelha:config`), e
//                      a próxima gravação leva o Legível para a conta (tarefa 123, item 4);
//   tema com a página aberta
//                      o tema trocado pela barra com `configuracoes/` aberta: o nome do tema, a paleta e os botões
//                      seguem, e a cor mexida depois vai para o tema novo (tarefa 123, item 5);
//   tema pelas preferências
//                      um tema diferente do de partida escolhido em `configuracoes/`: os botões de tema da barra
//                      seguem (`aria-pressed`) (tarefa 124, item 2);
//   ficha              `ficha/` a 1600 px: com a largura da Ficha em 72rem e em "Tela toda", o artigo fica mais
//                      largo que os 60rem do padrão (tarefa 121, item 1);
//   tabelas            a 1280 px, como no site atual (`global.css:231`): a tabela de um capítulo segue a largura das
//                      tabelas (o padrão é a do texto, 46rem; "Larga", 60rem, para na área de conteúdo, 100vw menos
//                      24rem; "Igual ao texto" volta aos 46rem), e a tabela de exemplo de `configuracoes/`, dentro da
//                      `<section>`, não muda com o "Larga" (tarefa 123, item 8);
//   tabela em duas colunas
//                      a 1280 px, em duas colunas e com a tabela larga: a tabela de `regras/combate/` atravessa as
//                      duas colunas (`column-span: all`, como no atual), e nenhum outro bloco corre ao lado dela
//                      (tarefa 124, item 1);
//   capítulo           `regras/combate/` com a config no cache e sem conta: as variáveis, os `data-*` e a folha das
//                      cores já no <html> no primeiro quadro (o primeiro `requestAnimationFrame`, antes de pintar), e
//                      a coluna com a largura da config. O pulo de layout (CLS) sai só no resumo: a troca de fonte
//                      move o texto com qualquer config, até a padrão;
//   capítulo com conta a mesma página com sessão: o `account.js` baixa o `config` da conta uma vez por aba, grava o
//                      cache e aplica; a recarga na mesma aba não pede de novo.
import { HYDRATED } from './cdp.mjs';
import { NO_CONFIG_HEADER, fakeUser } from './p2-sessao.mjs';
import { checkPicker, checkPickerAccount, pickColor } from './p2-seletor-de-cor.mjs';

export const PREFS_REL = 'configuracoes/';
const CHAPTER = 'regras/combate/';
export const PREFS_ENTRIES = ['sem Supabase', 'sem conta', 'seletor de cor', 'seletor com a conta', 'com conta', 'leitura lenta', 'leitura falha', 'gravação lenta', 'tema pela barra', 'tema com a página aberta', 'tema pelas preferências', 'tabelas', 'tabela em duas colunas', 'ficha', 'capítulo', 'capítulo com conta']
  .map((viewer) => ({ rel: PREFS_REL, part: null, viewer }));

/** A leitura da conta que a entrada "leitura falha" recusa de propósito (tarefa 123). */
export function expectedFailure(viewer, url, text, fakeUrl) {
  return viewer === 'leitura falha' && !!url?.startsWith(`${fakeUrl}/rest/v1/profiles?select=config`) && /status of 500/.test(text);
}

/** A entrada é de `configuracoes/`? */
export const isPrefsEntry = (rel, viewer) => rel === PREFS_REL && PREFS_ENTRIES.some((e) => e.viewer === viewer);

const KEY = 'centelha:config';
// O <html> no primeiro quadro (o primeiro requestAnimationFrame vem antes da primeira pintura) e o pulo de layout da
// página inteira, só para o relatório: a troca da fonte do sistema pela EB Garamond quebra as linhas de outro jeito e
// pode mover o texto com qualquer config (com a de 52rem e entrelinha 1,8, um parágrafo perde uma linha), então a
// prova de que a config não faz a página pular é ela já estar no <html> antes de pintar.
const FIRST_FRAME = "window.__p2cls = 0; requestAnimationFrame(() => { const h = document.documentElement, st = h.style; window.__p2first = { larg: st.getPropertyValue('--cfg-larg-texto'), fonte: st.getPropertyValue('--fs-corpo'), colunas: h.dataset.colunas ?? null, cores: !!document.getElementById('cfg-cores') }; }); try { new PerformanceObserver((l) => { for (const e of l.getEntries()) if (!e.hadRecentInput) window.__p2cls += e.value; }).observe({ type: 'layout-shift', buffered: true }); } catch {}";
const NO_ACCOUNT = 'Sem conta, as preferências ficam só neste aparelho. Entre para levá-las aos outros.';
const SYNCED = 'Estas preferências estão sincronizadas com a sua conta.';

export async function checkPrefsPart(env, rel, ctx, viewer) {
  const { fakeAuth, base } = env;
  const problem = (m) => ctx.problems.push(`configurações ${viewer}: ${m}`);
  const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const calls = [];
  const open = async (path, { header = false, seed = null } = {}) => {
    const tab = await env.newTab(env.contextId, ctx);
    await tab.send('Network.enable');
    tab.on('Network.requestWillBeSent', (p) => {
      const { method, url } = p.request;
      if (url.startsWith(fakeAuth.url) && method !== 'OPTIONS') {
        const u = new URL(url);
        calls.push({ method, path: u.pathname, search: u.search, body: p.request.postData ?? null });
      }
    });
    if (header) await tab.send('Network.setExtraHTTPHeaders', { headers: { [NO_CONFIG_HEADER]: '1' } });
    if (seed) await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: `try { if (!sessionStorage.getItem('p2-semeado')) { sessionStorage.setItem('p2-semeado', '1'); localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(JSON.stringify(seed))}); } } catch {}` });
    return env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${path}`, tab);
  };
  const ev = (page, e) => page.eval(e);
  const until = async (page, cond, ms = 15000) => {
    const end = Date.now() + ms;
    while (Date.now() < end) {
      if (await page.eval(cond).catch(() => false)) return true;
      await sleep(50);
    }
    return false;
  };
  const HTML = `(() => {
    const h = document.documentElement, st = h.style;
    const props = {};
    for (let i = 0; i < st.length; i++) props[st[i]] = st.getPropertyValue(st[i]);
    return { props, data: { ...h.dataset }, cores: document.getElementById('cfg-cores')?.textContent ?? null, cache: localStorage.getItem(${JSON.stringify(KEY)}) };
  })()`;
  const STATE = `(() => {
    const t = (s) => document.querySelector(s)?.textContent ?? null;
    const lit = (k) => [...document.querySelectorAll('[data-presets="' + k + '"] button[aria-pressed="true"]')].map((b) => b.dataset.v);
    return {
      conta: t('#cfg-conta'), contaHref: document.querySelector('#cfg-conta a')?.getAttribute('href') ?? null,
      status: t('#cfg-status'),
      outTexto: t('output[data-out="largTexto"]'), outFonte: t('output[data-out="fonteCorpo"]'), outDeco: t('output[data-out="decoForca"]'),
      litTexto: lit('largTexto'), litBarra: lit('barra'), litJust: lit('justificar'),
      slider: document.querySelector('input[data-cfg="largTexto"]').value,
      tema: [...document.querySelectorAll('#cfg-tema .btn[aria-pressed="true"]')].map((b) => b.dataset.tema),
      temaAtual: t('#cor-tema-atual'), cores: document.querySelectorAll('#cfg-paleta .cor-linha').length,
      mexidas: document.querySelectorAll('#cfg-paleta .cor-linha.mexida').length,
      pares: document.querySelectorAll('#cfg-contraste .cor-par').length,
      wasm: performance.getEntriesByType('resource').map((r) => r.name).filter((u) => u.endsWith('.wasm')).map((u) => u.split('/').pop()).sort(),
    };
  })()`;
  const mounted = (page) => until(page, "!!document.getElementById('cfg-conta')?.textContent && document.querySelectorAll('#cfg-contraste .cor-par').length > 0");
  const click = (page, sel) => ev(page, `(() => { const b = document.querySelector(${JSON.stringify(sel)}); if (!b) return false; b.click(); return true; })()`);
  const input = (page, sel, value) => ev(page, `(() => { const i = document.querySelector(${JSON.stringify(sel)}); if (!i) return false; i.value = ${JSON.stringify(value)}; i.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);

  if (viewer === 'capítulo' || viewer === 'capítulo com conta') {
    const seed = { largTexto: 60, fonteCorpo: 18, colunas: 2, justificar: false, barra: 'teal', cores: { escuro: { ink: '#e9e5d7' }, classico: { ink: '#202020' }, legivel: { ink: '#000000' } } };
    let user = null;
    if (viewer === 'capítulo com conta') {
      user = { ...fakeUser('Ana'), id: '00000000-0000-4000-8000-000000000105' };
      ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
      fakeAuth.configs.set(user.id, { largTexto: 52, entrelinha: 1.8 });
    }
    const { page, hydrateMs } = await open(CHAPTER, { seed });
    await page.send('Page.addScriptToEvaluateOnNewDocument', { source: FIRST_FRAME });
    if (!user) {
      // a primeira carga já semeou o cache antes do script do <head>; a medida vale nesta segunda, sem semear
      await page.eval('location.reload()').catch(() => {});
      await until(page, "document.readyState === 'complete'");
      await sleep(800);
      const h = await ev(page, HTML);
      const want = { '--cfg-larg-texto': '60rem', '--fs-corpo': '1.125rem' };
      for (const [k, v] of Object.entries(want)) if (h.props[k] !== v) problem(`no <html>, ${k} = ${h.props[k]}, e não ${v}: ${JSON.stringify(h)}`);
      if (h.data.colunas !== '2' || h.data.justif !== '0' || h.data.barra !== 'teal' || h.data.fundo !== 'site') problem(`os data-* do <html>: ${JSON.stringify(h.data)}`);
      if (!h.cores?.includes("html[data-theme='escuro']{--ink:#e9e5d7}")) problem(`a folha das cores: ${JSON.stringify(h.cores)}`);
      const first = await ev(page, 'window.__p2first');
      if (first?.larg !== '60rem' || first?.fonte !== '1.125rem' || first?.colunas !== '2' || !first?.cores) problem(`a config não estava no <html> no primeiro quadro: ${JSON.stringify(first)}`);
      const cls = await ev(page, 'window.__p2cls');
      const prose = await ev(page, "getComputedStyle(document.querySelector('.prose')).maxWidth");
      // duas colunas de 60rem e o vão de 2,6rem: `calc(var(--cfg-larg-texto) * 2 + 2.6rem)`
      if (prose !== '1961.6px') problem(`a coluna não ficou com as duas colunas de 60rem da config: ${prose}`);
      if (calls.length) problem(`sem conta, pediu ao servidor: ${JSON.stringify(calls)}`);
      return `ilhas em ${hydrateMs} ms, CLS ${cls}`;
    }
    // com conta: o account.js baixa o config uma vez por aba, grava o cache e aplica
    const ok = await until(page, `document.documentElement.style.getPropertyValue('--cfg-larg-texto') === '52rem'`);
    const h = await ev(page, HTML);
    if (!ok || h.props['--cfg-entrelinha'] !== '1.8' || h.props['--fs-corpo'] !== undefined || h.data.colunas !== undefined) problem(`o config da conta não foi aplicado inteiro: ${JSON.stringify(h)}`);
    if (h.cache !== '{"largTexto":52,"entrelinha":1.8}') problem(`o cache depois da conta: ${h.cache}`);
    if (h.cores !== null) problem(`a folha das cores ficou: ${h.cores}`);
    const reads = () => calls.filter((c) => c.method === 'GET' && c.path === '/rest/v1/profiles');
    if (reads().length !== 1 || reads()[0].search !== `?select=config&id=eq.${user.id}`) problem(`a leitura da conta: ${JSON.stringify(reads())}`);
    await page.eval('location.reload()').catch(() => {});
    await until(page, "document.readyState === 'complete'");
    await sleep(1000);
    if (reads().length !== 1) problem(`a recarga na mesma aba pediu de novo: ${reads().length} leituras`);
    const h2 = await ev(page, HTML);
    if (h2.props['--cfg-larg-texto'] !== '52rem') problem(`depois da recarga, o cache não pintou: ${JSON.stringify(h2.props)}`);
    const first = await ev(page, 'window.__p2first');
    if (first?.larg !== '52rem' || first?.cores) problem(`na recarga, o cache da conta não estava no <html> no primeiro quadro: ${JSON.stringify(first)}`);
    const cls = await ev(page, 'window.__p2cls');
    if (calls.some((c) => c.method !== 'GET')) problem(`a sincronização gravou alguma coisa: ${JSON.stringify(calls)}`);
    return `ilhas em ${hydrateMs} ms, CLS ${cls}`;
  }

  if (viewer === 'leitura lenta') {
    const user = { ...fakeUser('Ana'), id: '00000000-0000-4000-8000-000000000121' };
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
    const palette = { classico: { ink: '#202020' }, escuro: { ink: '#e9e5d7' } };
    fakeAuth.configs.set(user.id, { largTexto: 60, cores: palette });
    fakeAuth.configDelay.set(user.id, 3000);
    const { page, hydrateMs } = await open(rel);
    // a fonte, mexida antes de a leitura voltar (o aparelho não tem cache)
    const early = await until(page, "!!document.querySelector('[data-presets=\"fonteCorpo\"] button[data-v=\"17\"]') && !!window.centelhaAplicarConfig && document.querySelectorAll('#cfg-contraste .cor-par').length > 0", 2500);
    await click(page, '[data-presets="fonteCorpo"] button[data-v="17"]');
    const readAt = () => calls.findIndex((c) => c.method === 'GET' && c.path === '/rest/v1/profiles');
    await sleep(1500);
    const patchesBefore = calls.filter((c) => c.method === 'PATCH').length;
    if (!early) problem('a tela não montou antes de a leitura voltar');
    if (patchesBefore) problem(`gravou na conta antes de a leitura voltar: ${JSON.stringify(calls)}`);
    const saved = await until(page, "document.getElementById('cfg-status').textContent === 'Salvo na sua conta.'", 8000);
    const patches = calls.filter((c) => c.method === 'PATCH');
    const body = patches[0]?.body ? JSON.parse(patches[0].body).config : null;
    if (!saved || patches.length !== 1 || calls.indexOf(patches[0]) < readAt()) problem(`a gravação depois da leitura: ${JSON.stringify({ saved, calls })}`);
    if (JSON.stringify(body) !== JSON.stringify({ largTexto: 60, cores: palette, fonteCorpo: 17 })) problem(`o que subiu apagou a conta: ${JSON.stringify(body)}`);
    // "Restaurar padrão" antes de a leitura voltar
    calls.length = 0;
    // a conta de novo com a paleta: o "Restaurar" vale por si, sem depender da primeira parte
    fakeAuth.configs.set(user.id, { largTexto: 60, cores: palette });
    await page.eval('window.__p2velha = true; location.reload()').catch(() => {});
    // a página nova montada (a paleta e o contraste pintados), com a leitura ainda no caminho
    const remounted = await until(page, "!window.__p2velha && !!window.centelhaAplicarConfig && document.querySelectorAll('#cfg-contraste .cor-par').length > 0", 2500);
    const pending = await ev(page, `document.getElementById('cfg-conta').textContent !== ${JSON.stringify(SYNCED)}`);
    if (!remounted || !pending) problem(`a recarga não deu o "Restaurar" antes de a leitura voltar: ${JSON.stringify({ remounted, pending })}`);
    await click(page, '#cfg-reset');
    // a leitura volta (no código de antes, trazia a conta de volta por cima do "Restaurar")
    await until(page, `document.getElementById('cfg-conta').textContent === ${JSON.stringify(SYNCED)}`, 8000);
    const reset = await until(page, "document.getElementById('cfg-status').textContent === 'Salvo na sua conta.'", 8000);
    await sleep(300);
    const h = await ev(page, HTML);
    const after = calls.filter((c) => c.method === 'PATCH');
    if (!reset || after.length !== 1 || after[0].body !== '{"config":{}}') problem(`o "Restaurar padrão" durante a leitura: ${JSON.stringify(after)}`);
    if (h.cache !== null || h.props['--cfg-larg-texto'] !== undefined || h.cores !== null) problem(`a leitura que voltou depois desfez o "Restaurar padrão": ${JSON.stringify(h)}`);
    if (JSON.stringify(fakeAuth.configs.get(user.id)) !== '{}') problem(`o que a conta guardou: ${JSON.stringify(fakeAuth.configs.get(user.id))}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'seletor de cor') {
    const { page, hydrateMs } = await open(rel, { header: true });
    if (!(await mounted(page))) problem('a tela não montou');
    await checkPicker({ page, problem });
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'seletor com a conta') {
    const user = { ...fakeUser('Ana'), id: '00000000-0000-4000-8000-000000000153' };
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
    const account = '#e9e5d7';
    fakeAuth.configs.set(user.id, { cores: Object.fromEntries(['classico', 'escuro', 'legivel'].map((t) => [t, { ink: account }])) });
    fakeAuth.configDelay.set(user.id, 3000);
    const { page, hydrateMs } = await open(rel);
    const painted = "!window.__p2velha && !!window.centelhaAplicarConfig && document.querySelectorAll('#cfg-contraste .cor-par').length > 0";
    await until(page, painted, 2500);
    await checkPickerAccount({
      page, account, problem,
      read: () => until(page, `document.getElementById('cfg-conta').textContent === ${JSON.stringify(SYNCED)}`, 8000),
      // sem o cache, para a cor da conta só chegar pela leitura
      reload: async () => { await page.eval(`window.__p2velha = true; localStorage.removeItem(${JSON.stringify(KEY)}); location.reload()`).catch(() => {}); await until(page, painted, 2500); },
      patches: () => calls.filter((c) => c.method === 'PATCH').map((c) => JSON.parse(c.body).config),
    });
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'leitura falha') {
    const user = { ...fakeUser('Ana'), id: '00000000-0000-4000-8000-000000000123' };
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
    const palette = { escuro: { ink: '#e9e5d7' } };
    fakeAuth.configs.set(user.id, { cores: palette });
    fakeAuth.configFail.add(user.id);
    const { page, hydrateMs } = await open(rel);
    const failed = await until(page, "document.getElementById('cfg-conta').textContent.startsWith('Não deu para ler a sua conta agora')");
    if (!failed) problem(`a linha da conta: ${await ev(page, "document.getElementById('cfg-conta').textContent")}`);
    await click(page, '[data-presets="fonteCorpo"] button[data-v="17"]');
    const here = await until(page, "document.getElementById('cfg-status').textContent === 'Salvo neste aparelho.'", 5000);
    await sleep(500);
    const patches = calls.filter((c) => c.method === 'PATCH');
    const h = await ev(page, HTML);
    if (!here || patches.length) problem(`depois da leitura que falhou, a mudança foi para a conta: ${JSON.stringify({ here, patches })}`);
    if (h.cache !== '{"fonteCorpo":17}') problem(`o cache: ${h.cache}`);
    if (JSON.stringify(fakeAuth.configs.get(user.id)) !== JSON.stringify({ cores: palette })) problem(`a conta mudou: ${JSON.stringify(fakeAuth.configs.get(user.id))}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'gravação lenta') {
    const user = { ...fakeUser('Ana'), id: '00000000-0000-4000-8000-000000000124' };
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
    fakeAuth.configs.set(user.id, { largTexto: 60 });
    fakeAuth.patchDelays.set(user.id, [3000]);
    const { page, hydrateMs } = await open(rel);
    if (!(await until(page, `document.getElementById('cfg-conta').textContent === ${JSON.stringify(SYNCED)}`))) problem('a leitura da conta não voltou');
    await click(page, '[data-presets="fonteCorpo"] button[data-v="17"]');
    // o primeiro PATCH sai depois da espera de 800 ms e fica 3 s no servidor; a segunda mudança vem com ele em voo
    const first = await (async () => { for (let i = 0; i < 60 && !fakeAuth.patchLog.some((l) => l.id === user.id); i++) await sleep(50); return fakeAuth.patchLog.some((l) => l.id === user.id); })();
    await click(page, '[data-presets="fonteCorpo"] button[data-v="21"]');
    for (let i = 0; i < 160 && !(fakeAuth.patchLog.filter((l) => l.id === user.id).length >= 2 && fakeAuth.patchLog.filter((l) => l.id === user.id).every((l) => l.end)); i++) await sleep(50);
    await sleep(1200);
    const log = fakeAuth.patchLog.filter((l) => l.id === user.id);
    const crossed = log.some((a, i) => log.some((b, j) => i < j && b.start < (a.end ?? Infinity)));
    const last = JSON.parse(log.at(-1)?.body ?? 'null')?.config;
    if (!first || log.length !== 2 || crossed) problem(`os PATCH se cruzaram: ${JSON.stringify(log.map((l) => ({ start: l.start - log[0].start, end: l.end && l.end - log[0].start, body: l.body })))}`);
    if (JSON.stringify(fakeAuth.configs.get(user.id)) !== JSON.stringify({ largTexto: 60, fonteCorpo: 21 }) || last?.fonteCorpo !== 21) problem(`a conta ficou com a mudança velha: ${JSON.stringify(fakeAuth.configs.get(user.id))}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'tema pela barra') {
    const user = { ...fakeUser('Ana'), id: '00000000-0000-4000-8000-000000000125' };
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
    fakeAuth.configs.set(user.id, {});
    const { page, hydrateMs } = await open(rel);
    await until(page, `document.getElementById('cfg-conta').textContent !== ''`);
    await click(page, '#cfg-tema .btn[data-tema="classico"]');
    await until(page, "document.getElementById('cfg-status').textContent === 'Salvo na sua conta.'", 5000);
    // um capítulo: a leitura da conta da aba (Clássico) e o Legível pelos botões da barra
    const go = async (path, ready) => {
      await ev(page, `window.__p2velha = true; location.href = ${JSON.stringify(`${base}${path}`)}`).catch(() => {});
      return until(page, `!window.__p2velha && ${HYDRATED} && (${ready})`);
    };
    await go(CHAPTER, '1');
    for (let i = 0; i < 60 && !calls.some((c) => c.method === 'GET' && c.path === '/rest/v1/profiles' && c.search.includes(user.id)); i++) await sleep(50);
    await sleep(500);
    await click(page, 'button[data-theme-key="legivel"]');
    await sleep(200);
    const onChapter = await ev(page, HTML);
    // de volta a configuracoes/
    calls.length = 0;
    await go(rel, "document.querySelectorAll('#cfg-contraste .cor-par').length > 0");
    await until(page, `document.getElementById('cfg-conta').textContent === ${JSON.stringify(SYNCED)}`);
    await sleep(300);
    const back = await ev(page, HTML);
    const st = await ev(page, STATE);
    if (onChapter.data.theme !== 'legivel' || back.data.theme !== 'legivel' || JSON.stringify(st.tema) !== '["legivel"]' || st.temaAtual !== 'Legível') problem(`a volta a configuracoes/ desfez o tema da barra: ${JSON.stringify({ capitulo: onChapter.data.theme, volta: back.data.theme, botoes: st.tema, nome: st.temaAtual })}`);
    await click(page, '[data-presets="fonteCorpo"] button[data-v="17"]');
    await until(page, "document.getElementById('cfg-status').textContent === 'Salvo na sua conta.'", 5000);
    const conta = fakeAuth.configs.get(user.id);
    if (conta?.tema !== 'legivel' || conta?.fonteCorpo !== 17) problem(`a conta não recebeu o tema da barra: ${JSON.stringify(conta)}`);
    if ((await ev(page, "localStorage.getItem('rs:config-tema')")) !== null) problem('a marca do tema da barra ficou depois de subir');
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'tema com a página aberta') {
    const { page, hydrateMs } = await open(rel, { header: true });
    await mounted(page);
    await click(page, 'button[data-theme-key="legivel"]');
    await sleep(300);
    const st = await ev(page, STATE);
    const pal = await ev(page, "document.getElementById('cfg-paleta').dataset.tema");
    if (st.temaAtual !== 'Legível' || pal !== 'legivel' || JSON.stringify(st.tema) !== '["legivel"]') problem(`a tela não seguiu o tema da barra: ${JSON.stringify({ nome: st.temaAtual, paleta: pal, botoes: st.tema })}`);
    await pickColor(page, 'ink', '#123456');
    await sleep(200);
    const cache = JSON.parse((await ev(page, HTML)).cache ?? 'null');
    if (JSON.stringify(cache?.cores) !== JSON.stringify({ legivel: { ink: '#123456' } })) problem(`a cor foi para outro tema: ${JSON.stringify(cache)}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'tema pelas preferências') {
    // a config começa no tema de partida da página (o `hydration.mjs` confere que a página abre nele), e a escolha
    // é outro tema: o de partida muda quando a lista de páginas muda
    const want = ctx.theme === 'legivel' ? 'escuro' : 'legivel';
    const { page, hydrateMs } = await open(rel, { header: true, seed: { tema: ctx.theme } });
    await mounted(page);
    await click(page, `#cfg-tema button[data-tema="${want}"]`);
    const state = await ev(page, `({
      theme: document.documentElement.dataset.theme,
      buttons: Object.fromEntries([...document.querySelectorAll('.theme-switcher [data-theme-key]')]
        .map((b) => [b.dataset.themeKey, b.getAttribute('aria-pressed')]))
    })`);
    // os três botões: o escolhido com aria-pressed="true" e os outros dois com "false" (tarefa 128)
    const expected = JSON.stringify(Object.fromEntries(['classico', 'escuro', 'legivel'].map((k) => [k, k === want ? 'true' : 'false'])));
    if (state.theme !== want || JSON.stringify(Object.fromEntries(Object.entries(state.buttons).sort())) !== expected) {
      problem(`ao escolher ${want} nas preferências: ${JSON.stringify(state)}`);
    }
    return `ilhas em ${hydrateMs} ms`;
  }

  if (viewer === 'tabela em duas colunas') {
    const { page } = await open(CHAPTER, { seed: { colunas: 2, largTabela: 60 } });
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    const layout = await ev(page, `(() => {
      const article = document.querySelector('article.prose');
      const wrap = article.querySelector(':scope > .chapter-body > .table-wrap');
      const bounds = article.getBoundingClientRect();
      const middle = bounds.left + bounds.width / 2;
      const table = wrap.getBoundingClientRect();
      // nenhum outro bloco do capítulo ocupa a faixa vertical da tabela: sem o column-span, a tabela fica numa
      // coluna e o texto da outra coluna corre ao lado dela
      const beside = [...article.querySelectorAll(':scope > .chapter-body > *')].filter((e) => {
        if (e === wrap) return false;
        const r = e.getBoundingClientRect();
        return r.height > 0 && r.top < table.bottom - 1 && r.bottom > table.top + 1;
      }).length;
      return {
        columns: getComputedStyle(article).columnCount,
        span: getComputedStyle(wrap).columnSpan,
        crosses: table.left < middle && table.right > middle,
        width: Math.round(table.width),
        beside,
      };
    })()`);
    // a largura também (tarefa 128): a 1280 px tanto 736 (sem o Larga) quanto 896 cruzam o meio, e só ela mostra que
    // o Larga vale nas duas colunas
    if (layout.columns !== '2' || layout.span !== 'all' || !layout.crosses || layout.beside !== 0 || layout.width !== 896) {
      problem(`a tabela de Combate a 1280 px: ${JSON.stringify(layout)}`);
    }
    return 'tabela de Combate a 1280 px';
  }

  if (viewer === 'tabelas') {
    const widths = [];
    for (const seed of [{}, { largTabela: 60 }, { largTabela: 0 }]) {
      const tab = await env.newTab(env.contextId, ctx);
      await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: `try { localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(JSON.stringify(seed))}); } catch {}` });
      const { page } = await env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}${CHAPTER}`, tab);
      await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
      await sleep(200);
      widths.push(await ev(page, "(() => { const w = document.querySelector('article.prose .table-wrap'); return w ? Math.round(w.getBoundingClientRect().width) : null; })()"));
    }
    const [plain, wide, text] = widths;
    if (plain !== 736 || wide !== 896 || text !== 736) problem(`a tabela do capítulo a 1280 px: padrão ${plain}, Larga ${wide}, igual ao texto ${text} (queria 736, 896 e 736)`);
    // a tabela de exemplo da página, dentro da <section>: o "Larga" não a muda, como no site atual
    const { page } = await open(rel, { header: true });
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await mounted(page);
    const SAMPLE = "Math.round(document.querySelector('[data-presets=\"largTabela\"]').closest('section').querySelector('.table-wrap').getBoundingClientRect().width)";
    const before = await ev(page, SAMPLE);
    await click(page, '[data-presets="largTabela"] button[data-v="60"]');
    await sleep(100);
    const after = await ev(page, SAMPLE);
    if (before !== after) problem(`a tabela de exemplo mudou com o "Larga": ${before} → ${after}`);
    return `a tabela do capítulo com ${plain}, ${wide} e ${text} px; a de exemplo com ${before}`;
  }

  if (viewer === 'ficha') {
    const widths = [];
    for (const seed of [{}, { largFicha: 72 }, { largFicha: 0 }]) {
      const tab = await env.newTab(env.contextId, ctx);
      await tab.send('Page.addScriptToEvaluateOnNewDocument', { source: `try { localStorage.setItem(${JSON.stringify(KEY)}, ${JSON.stringify(JSON.stringify(seed))}); } catch {}` });
      const { page } = await env.openWithIslands(env.contextId, ctx, `${env.server.origin}${base}ficha/`, tab);
      // a janela de 1600 px depois de abrir (a abertura põe a sua)
      await page.send('Emulation.setDeviceMetricsOverride', { width: 1600, height: 900, deviceScaleFactor: 1, mobile: false });
      await sleep(200);
      widths.push(await ev(page, "(() => { const a = document.querySelector('article.wide'); return a && a.querySelector('.ftab-bar') ? Math.round(a.getBoundingClientRect().width) : null; })()"));
    }
    const [plain, wide, full] = widths;
    if (plain !== 960 || !(wide > 960) || wide !== 1152 || !(full > wide)) problem(`a largura da Ficha a 1600 px: padrão ${plain}, 72rem ${wide}, tela toda ${full} (queria 960, 1152 e mais que 1152)`);
    return `a Ficha com ${plain}, ${wide} e ${full} px`;
  }

  if (viewer === 'com conta') {
    const user = { ...fakeUser('Ana'), id: '00000000-0000-4000-8000-000000000106' };
    ctx.session = { scenario: fakeAuth.register({ user }), kind: 'valida' };
    fakeAuth.configs.set(user.id, { largTexto: 60, colunas: 2 });
    const { page, hydrateMs } = await open(rel);
    if (!(await mounted(page))) problem('a tela não montou');
    await until(page, `document.getElementById('cfg-conta').textContent === ${JSON.stringify(SYNCED)}`);
    const s = await ev(page, STATE);
    const h = await ev(page, HTML);
    if (s.conta !== SYNCED) problem(`a linha da conta: ${JSON.stringify(s.conta)}`);
    if (s.slider !== '60' || JSON.stringify(s.litTexto) !== '["60"]' || !s.outTexto?.startsWith('60rem')) problem(`o config da conta na tela: ${JSON.stringify(s)}`);
    if (h.props['--cfg-larg-texto'] !== '60rem' || h.data.colunas !== '2' || h.cache !== '{"largTexto":60,"colunas":2}') problem(`o config da conta no <html> e no cache: ${JSON.stringify(h)}`);
    if (!JSON.stringify(s.wasm).includes('centelha_preferencias_bg.wasm') || s.wasm.includes('centelha_conta_bg.wasm')) problem(`o WebAssembly baixado: ${JSON.stringify(s.wasm)}`);
    const reads = calls.filter((c) => c.method === 'GET' && c.path === '/rest/v1/profiles');
    if (reads.length !== 1 || reads[0].search !== `?select=config&id=eq.${user.id}`) problem(`a leitura da conta (só a da tela): ${JSON.stringify(reads)}`);
    await click(page, '[data-presets="fonteCorpo"] button[data-v="17"]');
    const saved = await until(page, `document.getElementById('cfg-status').textContent === 'Salvo na sua conta.'`, 5000);
    const writes = calls.filter((c) => c.method === 'PATCH' && c.path === '/rest/v1/profiles');
    const body = writes[0]?.body ? JSON.parse(writes[0].body) : null;
    if (!saved || writes.length !== 1 || writes[0].search !== `?id=eq.${user.id}` || JSON.stringify(body) !== '{"config":{"largTexto":60,"colunas":2,"fonteCorpo":17}}') problem(`a gravação na conta: ${JSON.stringify({ saved, writes })}`);
    if (JSON.stringify(fakeAuth.configs.get(user.id)) !== '{"largTexto":60,"colunas":2,"fonteCorpo":17}') problem(`o que a conta guardou: ${JSON.stringify(fakeAuth.configs.get(user.id))}`);
    return `ilhas em ${hydrateMs} ms`;
  }

  // sem Supabase / sem conta: tudo neste aparelho
  const { page, hydrateMs } = await open(rel, { header: viewer === 'sem Supabase' });
  if (!(await mounted(page))) problem('a tela não montou');
  const s = await ev(page, STATE);
  const theme = await ev(page, 'document.documentElement.dataset.theme');
  const names = { classico: 'Clássico', escuro: 'Escuro', legivel: 'Legível' };
  if (s.conta !== NO_ACCOUNT || s.contaHref !== `${base}entrar/?proximo=${encodeURIComponent(`${base}configuracoes/`)}`) problem(`a linha sem conta: ${JSON.stringify(s)}`);
  if (s.outTexto !== '46rem · ~78 caracteres por linha' || s.outFonte !== '21px' || s.outDeco !== '100%' || JSON.stringify(s.litTexto) !== '["46"]' || JSON.stringify(s.litBarra) !== '["fina"]' || JSON.stringify(s.litJust) !== '["true"]' || s.slider !== '46') problem(`os padrões na tela: ${JSON.stringify(s)}`);
  if (JSON.stringify(s.tema) !== JSON.stringify([theme]) || s.temaAtual !== names[theme]) problem(`o tema aceso: ${JSON.stringify(s)} (o <html> está em ${theme})`);
  if (s.cores !== 20 || s.mexidas !== 0 || s.pares !== 13) problem(`a paleta e o contraste: ${JSON.stringify(s)}`);
  if (JSON.stringify(s.wasm) !== JSON.stringify(['centelha_preferencias_bg.wasm', 'centelha_web_bg.wasm'])) problem(`o WebAssembly baixado: ${JSON.stringify(s.wasm)}`);
  // um botão: a largura calculada da coluna muda de 46rem para 60rem
  const WIDTH = "getComputedStyle(document.querySelector('article.prose')).maxWidth";
  const before = await ev(page, WIDTH);
  await click(page, '[data-presets="largTexto"] button[data-v="60"]');
  const after = await ev(page, WIDTH);
  if (before !== '736px' || after !== '960px') problem(`a largura da coluna: ${before} antes, ${after} depois (queria 736px e 960px)`);
  let h = await ev(page, HTML);
  let st = await ev(page, STATE);
  if (h.props['--cfg-larg-texto'] !== '60rem' || h.cache !== '{"largTexto":60}' || JSON.stringify(st.litTexto) !== '["60"]' || st.slider !== '60' || !st.outTexto.startsWith('60rem · ~')) problem(`o botão "Larga": ${JSON.stringify({ h, st })}`);
  // um controle deslizante
  await input(page, 'input[data-cfg="fonteCorpo"]', '18');
  h = await ev(page, HTML);
  st = await ev(page, STATE);
  if (h.props['--fs-corpo'] !== '1.125rem' || h.cache !== '{"largTexto":60,"fonteCorpo":18}' || st.outFonte !== '18px') problem(`o ajuste fino da fonte: ${JSON.stringify({ h, st })}`);
  // uma cor, e o ↺
  await pickColor(page, 'ink', '#123456');
  h = await ev(page, HTML);
  st = await ev(page, STATE);
  const hex = await ev(page, "document.querySelector('.cor-linha[data-cor=\"ink\"] .cor-hex').textContent");
  if (h.cores !== `html[data-theme='${theme}']{--ink:#123456}` || st.mexidas < 1 || hex !== '#123456' || !h.cache.includes(`"cores":{"${theme}":{"ink":"#123456"}}`)) problem(`a cor do texto: ${JSON.stringify({ h, st, hex })}`);
  await click(page, 'button[data-cor-zerar="ink"]');
  h = await ev(page, HTML);
  st = await ev(page, STATE);
  if (h.cores !== null || st.mexidas !== 0 || h.cache !== '{"largTexto":60,"fonteCorpo":18}') problem(`o ↺ da cor: ${JSON.stringify({ h, st })}`);
  const saved = await until(page, "document.getElementById('cfg-status').textContent === 'Salvo neste aparelho.'", 5000);
  if (!saved) problem(`sem conta, a gravação não disse "Salvo neste aparelho.": ${JSON.stringify(await ev(page, STATE))}`);
  // a paleta: o <html>, o cache e os padrões das cores seguem; o tema Clássico, o Escuro e a volta
  const LOOK = "(() => { const s = getComputedStyle(document.documentElement); return { paleta: document.documentElement.dataset.paleta ?? null, bg: s.getPropertyValue('--bg').trim(), hex: document.querySelector('.cor-linha[data-cor=\"bg\"] .cor-hex').textContent, mexidas: document.querySelectorAll('.cor-linha.mexida').length, acesa: [...document.querySelectorAll('[data-presets=\"paleta\"] [aria-pressed=\"true\"]')].map((b) => b.dataset.v).join() }; })()";
  const gold = await ev(page, LOOK);
  await click(page, '[data-presets="paleta"] button[data-v="teal"]');
  const teal = await ev(page, LOOK);
  h = await ev(page, HTML);
  if (gold.paleta !== null || gold.acesa !== 'ouro' || teal.paleta !== 'teal' || teal.acesa !== 'teal' || (theme === 'legivel' ? teal.bg !== gold.bg : teal.bg === gold.bg) || teal.hex !== teal.bg || teal.mexidas !== 0 || !h.cache.includes('"paleta":"teal"')) problem(`a paleta: ${JSON.stringify({ gold, teal, cache: h.cache })}`);
  await click(page, '[data-presets="paleta"] button[data-v="ouro"]');
  const again = await ev(page, LOOK);
  if (JSON.stringify(again) !== JSON.stringify(gold)) problem(`a volta à paleta do site: ${JSON.stringify({ gold, again })}`);
  // restaurar
  await click(page, '#cfg-reset');
  h = await ev(page, HTML);
  if (h.cache !== null || h.props['--cfg-larg-texto'] !== undefined || h.props['--fs-corpo'] !== undefined || (await ev(page, 'document.documentElement.dataset.theme')) !== 'escuro' || (await ev(page, "localStorage.getItem('tema')")) !== null) problem(`o "Restaurar padrão": ${JSON.stringify(h)}`);
  if (calls.some((c) => c.path.startsWith('/rest/'))) problem(`sem conta, a página pediu às tabelas: ${JSON.stringify(calls)}`);
  if (viewer === 'sem Supabase' && calls.length) problem(`sem o Supabase, a página pediu ao servidor: ${JSON.stringify(calls)}`);
  // as marcas do glossário no texto e na tabela de exemplo, as mesmas 8 do atual (tarefa 130)
  const marks = await ev(page, "[...document.querySelectorAll('#conteudo .ref')].map((r) => r.textContent.trim())");
  if (JSON.stringify(marks) !== JSON.stringify(['Velocidade', 'Defesa', 'dados', 'Defesa', 'Centelha', 'Defesa', 'Esquiva', 'Armas'])) problem(`as marcas do glossário: ${JSON.stringify(marks)}`);
  return `ilhas em ${hydrateMs} ms`;
}
