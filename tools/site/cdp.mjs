// Peças comuns das provas de navegador do site: servidor estático de `dist/`,
// navegador sem janela (Chrome ou Edge) e um cliente mínimo do protocolo de
// depuração (CDP). Só Node (22 ou mais novo: usa o WebSocket embutido), sem
// pacote do npm.

import { spawn, spawnSync } from 'node:child_process';
import { createServer } from 'node:http';
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { extname, join, normalize, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.wasm': 'application/wasm',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.ico': 'image/x-icon',
  '.webp': 'image/webp',
};

/** O caminho base gravado nas páginas (o `href` da marca no topo). */
export function detectBase(dist) {
  const html = readFileSync(join(dist, 'index.html'), 'utf8');
  const m = html.match(/<a href="([^"]*)" class="brand"/);
  return m ? m[1] : '/';
}

/** As páginas de `dist/`, como caminhos relativos ao caminho base (mais a `404.html`, menos as que só redirecionam). */
export function listPages(dist) {
  // Toda pasta com `index.html` (menos `pkg/` e `assets/`), em ordem.
  const pages = [];
  const walk = (rel) => {
    // A página que só redireciona (`artes/`, um `meta refresh` sem a casca)
    // fica de fora: não tem conteúdo nem ilhas.
    const index = join(dist, rel, 'index.html');
    if (existsSync(index) && !readFileSync(index, 'utf8').includes('http-equiv="refresh"')) pages.push(rel);
    for (const name of readdirSorted(join(dist, rel))) {
      const child = `${rel}${name}/`;
      if (rel === '' && (name === 'pkg' || name === 'assets')) continue;
      // Sem a barra do fim: no Linux, `stat` de um arquivo com `/` no fim falha.
      if (statSync(join(dist, rel, name)).isDirectory()) walk(child);
    }
  };
  walk('');
  // A página de "não encontrada" mora num arquivo solto na raiz.
  if (existsSync(join(dist, '404.html'))) pages.push('404.html');
  return pages;
}

function readdirSorted(dir) {
  return readdirSync(dir).sort();
}

/**
 * Serve `dist/` sob o caminho base. `opts.blockScripts` responde 404 ao
 * WebAssembly e à cola (a página fica como sem WebAssembly);
 * `opts.transformHtml` muda o HTML na saída; `opts.hold = { path, gate }` segura a resposta do arquivo `path`
 * (relativo ao base) até a promessa `hold.gate` resolver: o gerador troca o `gate` a cada página e solta quando o
 * estado que espera chega, em vez de esperar um tempo.
 * `opts.swap = { dir, only(caminho) }`: os arquivos que `only` escolhe vêm de `dir`, e só de lá: o que falta em `dir` é
 * 404, nunca o de `dist` (a prova que pede o pacote de prova não pode rodar o publicado sem saber).
 */
export async function serve(dist, base, opts = {}) {
  const server = createServer(async (req, res) => {
    const url = new URL(req.url, 'http://x');
    let path = decodeURIComponent(url.pathname);
    if (!path.startsWith(base)) {
      res.writeHead(404).end();
      return;
    }
    path = path.slice(base.length);
    if (path === '' || path.endsWith('/')) path += 'index.html';
    const root = opts.swap?.only(path) ? opts.swap.dir : dist;
    const file = normalize(join(root, path));
    if (!file.startsWith(normalize(root) + sep) && file !== normalize(root)) {
      res.writeHead(403).end();
      return;
    }
    if (opts.blockScripts && path.startsWith('pkg/')) {
      res.writeHead(404).end();
      return;
    }
    if (opts.hold && path === opts.hold.path && opts.hold.gate) await opts.hold.gate;
    try {
      // a pasta pedida sem a barra final vai para ela com a barra, mantendo a consulta, como o GitHub Pages faz
      // (as páginas da mesa respondem em `mesa?id=`)
      if (statSync(file).isDirectory() && statSync(join(file, 'index.html')).isFile()) {
        res.writeHead(301, { location: `${url.pathname}/${url.search}` }).end();
        return;
      }
      if (!statSync(file).isFile()) throw new Error('não é arquivo');
      let body = await readFile(file);
      // `opts.transformHtml(html, cabeçalhos)` muda o HTML servido (a P2 põe
      // os `<meta>` do servidor de contas falso, tarefa 070); o arquivo não muda.
      if (opts.transformHtml && extname(file) === '.html') body = opts.transformHtml(body.toString('utf8'), req.headers);
      res.writeHead(200, { 'content-type': TYPES[extname(file)] || 'application/octet-stream', 'cache-control': 'no-store' });
      res.end(body);
    } catch {
      res.writeHead(404).end();
    }
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const { port } = server.address();
  return { origin: `http://127.0.0.1:${port}`, close: () => new Promise((ok) => server.close(ok)) };
}

/**
 * A largura do documento, se ele passa da largura emulada da tela (rola na
 * horizontal), ou null. Compara com a largura pedida ao
 * `Emulation.setDeviceMetricsOverride`, não com o `innerWidth`: no modo
 * celular, o navegador afasta o zoom para caber um conteúdo largo, e o
 * `innerWidth` cresce junto com o documento (a conta com ele nunca acusa).
 */
export async function horizontalOverflow(page, width) {
  const doc = await page.eval('document.documentElement.scrollWidth');
  return doc > width ? doc : null;
}

/** O executável do navegador: `BROWSER`, ou Chrome, ou Edge. */
export function findBrowser() {
  const candidates = [
    process.env.BROWSER,
    'C:/Program Files/Google/Chrome/Application/chrome.exe',
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    'C:/Program Files/Microsoft/Edge/Application/msedge.exe',
    '/usr/bin/google-chrome',
    '/usr/bin/google-chrome-stable',
    '/usr/bin/chromium',
    '/usr/bin/chromium-browser',
    '/usr/bin/microsoft-edge',
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  ].filter(Boolean);
  const found = candidates.find((c) => existsSync(c));
  if (!found) throw new Error('nenhum Chrome ou Edge encontrado (defina BROWSER)');
  return found;
}

/**
 * Argumentos extras do navegador, separados por espaço, lidos de
 * `BROWSER_ARGS` (no Linux do CI, por exemplo, `--no-sandbox`).
 */
export function browserArgs() {
  return (process.env.BROWSER_ARGS ?? '').split(/\s+/).filter(Boolean);
}

// Os navegadores abertos por este processo, para fechar em qualquer saída.
const open = new Set();

/** O processo existe. */
function alive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e) {
    return e.code === 'EPERM';
  }
}

/**
 * Mata o navegador (e os processos filhos dele) e apaga o perfil, sem esperar.
 * São dois números de processo: o que o `spawn` abriu e o do navegador de
 * fato, que o próprio navegador informa pelo CDP. No Windows o Chrome sem
 * janela abre o navegador num processo novo e o primeiro sai logo; matar só o
 * primeiro deixava o navegador vivo (foi assim que sobraram os navegadores
 * esquecidos).
 */
function killNow(entry) {
  open.delete(entry);
  // O vigia só serve se este processo morrer à força: num fim que passa por
  // aqui, ele sai antes, para não agir sobre um número de processo reusado.
  if (entry.watchdog && entry.watchdog.exitCode === null) {
    try { entry.watchdog.kill(); } catch { /* já saiu */ }
  }
  for (const pid of livePids(entry).flatMap(withChildren)) {
    if (process.platform === 'win32') {
      spawnSync('taskkill', ['/PID', String(pid), '/T', '/F'], { stdio: 'ignore' });
    } else {
      try { process.kill(pid, 'SIGKILL'); } catch { /* já saiu */ }
    }
  }
  // Espera (síncrono: pode estar num `process.on('exit')`) o navegador soltar
  // os arquivos do perfil antes de apagar.
  const deadline = Date.now() + 3000;
  const pause = new Int32Array(new SharedArrayBuffer(4));
  while (livePids(entry).length && Date.now() < deadline) {
    Atomics.wait(pause, 0, 0, 50);
  }
  try { rmSync(entry.profile, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }); } catch { /* arquivo preso */ }
  // Se algum arquivo ainda estava preso (os filhos do navegador soltam com
  // atraso), um vigia novo, sem navegador para matar, apaga o perfil depois
  // que este processo sair.
  if (existsSync(entry.profile)) watchdog('-', entry.profile);
}

/** O processo e os que ele abriu, para o SIGKILL; no Windows, o `taskkill /T` já leva os filhos. */
function withChildren(pid) {
  if (process.platform === 'win32') return [pid];
  const { stdout } = spawnSync('ps', ['-eo', 'pid=,ppid='], { encoding: 'utf8' });
  const table = (stdout ?? '').trim().split('\n').map((l) => l.trim().split(/\s+/).map(Number));
  const tree = [pid];
  for (const parent of tree) tree.push(...table.filter(([, p]) => p === parent).map(([child]) => child));
  return tree;
}

/**
 * Os processos do navegador ainda vivos. O do `spawn` só conta enquanto o
 * Node não o viu sair: depois disso o número pode já ser de outro processo.
 */
function livePids(entry) {
  const pids = [];
  if (entry.browserPid && alive(entry.browserPid)) pids.push(entry.browserPid);
  const { proc } = entry;
  if (proc.pid && proc.exitCode === null && proc.signalCode === null && alive(proc.pid)) pids.push(proc.pid);
  return pids;
}

let handlersInstalled = false;
/**
 * Fecha os navegadores ao sair, com Ctrl+C (`SIGINT`), `SIGTERM` ou exceção
 * não tratada. Um `kill` forçado do Node não passa por aqui: para isso há o
 * vigia de cada navegador (`watchdog`).
 */
function installHandlers() {
  if (handlersInstalled) return;
  handlersInstalled = true;
  const closeAll = () => { for (const entry of [...open]) killNow(entry); };
  process.on('exit', closeAll);
  for (const signal of ['SIGINT', 'SIGTERM']) {
    process.on(signal, () => { closeAll(); process.exit(130); });
  }
  for (const event of ['uncaughtException', 'unhandledRejection']) {
    process.on(event, (err) => { console.error(err); closeAll(); process.exit(1); });
  }
}

/**
 * Um processo Node à parte (`watchdog.cjs`) que vigia este: se ele morrer à
 * força, sem passar por `killNow` (que encerra o vigia antes), o vigia mata o
 * navegador e apaga o perfil. Devolve o processo do vigia.
 */
function watchdog(browserPid, profile) {
  const script = fileURLToPath(new URL('./watchdog.cjs', import.meta.url));
  const child = spawn(process.execPath, [script, String(process.pid), String(browserPid), profile], {
    detached: true,
    stdio: 'ignore',
    windowsHide: true,
  });
  child.unref();
  return child;
}

/**
 * Abre o navegador sem janela num perfil temporário e devolve o cliente CDP do
 * navegador. `close()` fecha só este processo (nunca outro navegador aberto).
 * Os argumentos de `BROWSER_ARGS` entram sempre, depois de `extraArgs`. Se ele não abrir a porta de depuração, tenta
 * mais uma vez, num perfil novo.
 */
export async function launch(executable = findBrowser(), extraArgs = []) {
  return tryTwice(() => openBrowser(executable, extraArgs));
}

/** O erro do navegador que não abriu no prazo: só ele merece a segunda tentativa. */
class NotOpened extends Error {}

/** Chama `open`; se o navegador não abriu, diz isso em `say` e chama uma segunda e última vez. */
async function tryTwice(open, say = console.warn) {
  try {
    return await open();
  } catch (e) {
    if (!(e instanceof NotOpened)) throw e;
    say(`${e.message}; segunda e última tentativa`);
    return open();
  }
}

async function openBrowser(executable, extraArgs) {
  const profile = mkdtempSync(join(tmpdir(), 'centelha-cdp-'));
  const proc = spawn(executable, [
    '--headless=new',
    // um computador com mouse (2 é o `hover` do Blink): a máquina do CI não tem nenhum, e nela `(hover: hover)` não vale
    '--blink-settings=primaryHoverType=2,availableHoverTypes=2',
    '--remote-debugging-port=0',
    `--user-data-dir=${profile}`,
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-extensions',
    '--disable-background-networking',
    '--disable-sync',
    '--mute-audio',
    ...extraArgs,
    ...browserArgs(),
    'about:blank',
  ], { stdio: ['ignore', 'ignore', 'pipe'] });
  const entry = { proc, profile, browserPid: null };
  open.add(entry);
  installHandlers();
  // O navegador grava a porta em `DevToolsActivePort` no perfil (no Windows a
  // linha "DevTools listening" não chega pelo stderr redirecionado).
  let exitCode = null;
  proc.on('exit', (code) => { exitCode = code; });
  proc.stderr.resume();
  const portFile = join(profile, 'DevToolsActivePort');
  const deadline = Date.now() + 30000;
  let wsUrl = null;
  while (!wsUrl) {
    if (existsSync(portFile)) {
      const [port, path] = readFileSync(portFile, 'utf8').split(/\s+/);
      if (port && path) wsUrl = `ws://127.0.0.1:${port}${path}`;
    }
    if (!wsUrl) {
      if (Date.now() > deadline) {
        killNow(entry);
        throw new NotOpened(`o navegador não abriu a porta de depuração (saída ${exitCode})`);
      }
      await new Promise((ok) => setTimeout(ok, 100));
    }
  }
  const browser = await connect(wsUrl);
  // O número do processo do navegador de fato (veja `killNow`).
  try {
    const info = await browser.send('SystemInfo.getProcessInfo');
    entry.browserPid = info.processInfo.find((p) => p.type === 'browser')?.id ?? null;
  } catch { /* sem a informação, fica o do spawn */ }
  entry.watchdog = watchdog(entry.browserPid ?? proc.pid, profile);
  browser.disposeContext = async (browserContextId) => {
    if (await inTime(ask('Target.disposeBrowserContext', { browserContextId }), CLOSING)) return;
    console.warn(`AVISO: o navegador não fechou uma aba em ${CLOSING / 1000} s; a prova segue sem esperar`);
  };
  browser.close = async () => {
    const pid = entry.browserPid ?? proc.pid;
    const deadline = Date.now() + CLOSING;
    await inTime(ask('Browser.close'), CLOSING);
    while (alive(pid) && Date.now() < deadline) await new Promise((ok) => setTimeout(ok, 100));
    if (alive(pid)) console.warn(`AVISO: o navegador não fechou em ${CLOSING / 1000} s, e foi encerrado à força; o resultado das páginas vale`);
    killNow(entry);
  };
  // Só para a prova do prazo (`prazo-do-navegador.mjs`): os pedidos de fechar nunca têm resposta.
  const ask = process.env.NAVEGADOR_PRESO ? () => new Promise(() => {}) : browser.send;
  browser.executable = executable;
  return browser;
}

/** O prazo do navegador para fechar, em ms: sem ele, um que não responde prendeu o CI (tarefa 162). */
const CLOSING = 10000;

/** Espera `asked` por `ms`; devolve se houve resposta (um erro também é uma: a aba ou o navegador já fechou). */
function inTime(asked, ms) {
  let timer;
  const late = new Promise((ok) => { timer = setTimeout(() => ok(false), ms); });
  return Promise.race([asked.then(() => true, () => true), late]).finally(() => clearTimeout(timer));
}

/**
 * Os erros de uma consulta feita no meio de uma navegação (tarefa 074): o
 * documento antigo some e o `Runtime.evaluate` falha. Numa espera, é "ainda
 * não", não "nunca". Os mesmos três textos do `waitStable` do `p2-conta.mjs`
 * (tarefa 088). O primeiro também sai quando a aba fecha: aí a sessão já foi
 * desligada (`Target.detachedFromTarget`) ou a consulta seguinte dá
 * `CLOSED_TAB`, e a espera para na hora.
 */
export const NAVIGATING = /Inspected target navigated or closed|Execution context was destroyed|Cannot find context with specified id/;

/** Os erros de uma sessão de aba que não existe mais (a aba fechou). */
export const CLOSED_TAB = /Session with given id not found|No target with given id/;

/**
 * As ilhas da página hidrataram, para as esperas. No começo de uma navegação o documento novo ainda não tem a raiz
 * (`documentElement` nulo): é "ainda não", e não erro. A página que nunca hidrata continua a cair no prazo.
 */
export const HYDRATED = "document.documentElement?.dataset.islands === 'hydrated'";

/**
 * Espera `expression` dar verdadeiro, consultando com `evalOnce` a cada 25 ms
 * até `timeout`. Erro de navegação (`NAVIGATING`) conta como "ainda não", a
 * menos que `isClosed()` diga que a aba fechou; aba fechada (`isClosed()` ou
 * `CLOSED_TAB`) e qualquer outro erro param na hora.
 */
export async function waitUntil(evalOnce, expression, timeout = 30000, isClosed = () => false) {
  const end = Date.now() + timeout;
  while (Date.now() < end) {
    if (isClosed()) throw new Error(`a aba fechou enquanto eu esperava por: ${expression}`);
    try {
      if (await evalOnce(expression)) return true;
    } catch (e) {
      const msg = String(e?.message ?? e);
      if (isClosed() || CLOSED_TAB.test(msg)) throw new Error(`a aba fechou enquanto eu esperava por: ${expression} (${msg})`);
      if (!NAVIGATING.test(msg)) throw e;
    }
    await new Promise((ok) => setTimeout(ok, 25));
  }
  throw new Error(`esperei ${timeout} ms por: ${expression}`);
}

/**
 * O autoteste da espera (tarefa 074), sem navegador: um `evalOnce` de mentira
 * que devolve, em ordem, valores ou erros. Uma linha por caso, `ok` ou
 * `FALHA` (o formato dos autotestes da P2).
 */
export async function waitSelfTest() {
  const lines = [];
  const check = (name, ok, detail = '') => lines.push(`${ok ? 'ok   ' : 'FALHA'} ${name}${ok || !detail ? '' : `: ${detail}`}`);
  const script = (steps) => { let i = 0; return async () => { const s = steps[Math.min(i++, steps.length - 1)]; if (s instanceof Error) throw s; return s; }; };
  const err = (m) => new Error(m);
  const run = async (evalOnce, timeout = 500, isClosed) => { const t0 = Date.now(); try { return { got: String(await waitUntil(evalOnce, 'x', timeout, isClosed)), ms: Date.now() - t0 }; } catch (e) { return { got: `erro: ${e.message}`, ms: Date.now() - t0 }; } };
  let r = await run(script([false, true]));
  check('espera: falso e depois verdadeiro', r.got === 'true', r.got);
  for (const m of ['Inspected target navigated or closed (-32000)', 'Execution context was destroyed. (-32000)', 'Cannot find context with specified id (-32000)']) {
    r = await run(script([err(m), err(m), true]));
    check(`navegação no meio ("${m.split(' ').slice(0, 3).join(' ')}"): segue esperando`, r.got === 'true', r.got);
  }
  r = await run(script([err('Inspected target navigated or closed (-32000)'), err('Session with given id not found. (-32001)')]));
  check('aba fechada: a consulta seguinte falha na sessão e a espera para', r.got.startsWith('erro: a aba fechou') && r.ms < 200, `${r.got} em ${r.ms} ms`);
  let closed = false;
  r = await run(async () => { closed = true; throw err('Inspected target navigated or closed (-32000)'); }, 500, () => closed);
  check('aba fechada: com a sessão desligada, o erro de navegação não segura a espera', r.got.startsWith('erro: a aba fechou') && r.ms < 200, `${r.got} em ${r.ms} ms`);
  r = await run(script([err('eval: ReferenceError: nada is not defined')]));
  check('outro erro: para na hora, com a mensagem', r.got === 'erro: eval: ReferenceError: nada is not defined' && r.ms < 200, r.got);
  r = await run(script([err('Inspected target navigated or closed (-32000)')]), 150);
  check('navegação sem fim: sai pelo prazo de sempre', r.got === 'erro: esperei 150 ms por: x', r.got);
  r = await run(script([false]), 150);
  check('falso até o fim: sai pelo prazo', r.got === 'erro: esperei 150 ms por: x', r.got);
  // a mesma expressão das provas, lida como a página a leria em cada documento
  const page = (...roots) => { const next = script(roots); return async (e) => new Function('document', `return ${e}`)({ documentElement: await next() }); };
  const hydrated = async (evalOnce, timeout) => { try { return String(await waitUntil(evalOnce, HYDRATED, timeout)); } catch (e) { return e.message; } };
  const late = `esperei 150 ms por: ${HYDRATED}`;
  let got = await hydrated(page(null, { dataset: {} }, { dataset: { islands: 'hydrated' } }), 500);
  check('hidratação: o documento sem a raiz é "ainda não"', got === 'true', got);
  got = await hydrated(page(null, { dataset: {} }), 150);
  check('hidratação: a página que nunca hidrata cai no prazo', got === late, got);
  got = await hydrated(page(null), 150);
  check('hidratação: a raiz que nunca chega cai no prazo', got === late, got);

  // O passo em que a prova parou: a espera não se perde nas leituras dela, e o que falha ou não responde fica dito.
  const reads = [];
  const fake = {
    eval: async (e) => { reads.push(e); if (e === 'null.click') throw err('eval: null.click'); return e === 'pronto' && reads.length > 2; },
    waitFor: (e) => waitUntil((x) => fake.eval(x), e, 500, () => false),
    goto: () => new Promise(() => {}),
    send: async () => ({}),
  };
  check('passo: sem nenhum, nada', lastStep(fake) === '', lastStep(fake));
  trackSteps(fake);
  await fake.waitFor('pronto');
  got = lastStep(fake, fake.step.at + 1500);
  check('passo: a espera', reads.length === 3 && got.startsWith('esperar por pronto (') && got.endsWith('há 1.5 s, respondido'), got);
  await fake.eval('null.click').catch(() => {});
  got = lastStep(fake);
  check('passo: a leitura que falha', got.startsWith('ler null.click (') && got.endsWith('falhou'), got);
  const first = fake.step.at -= 3000;
  await fake.eval('outra leitura');
  check('passo: o que muda conta de novo', fake.step.at > first, lastStep(fake));
  for (let i = 0; i < 2; i += 1) { await fake.eval('ainda não'); if (i === 0) fake.step.at -= 3000; }
  got = lastStep(fake);
  check('passo: o repetido conta do primeiro', /há 3\.\d s, respondido$/.test(got), got);
  fake.goto('/x/');
  got = lastStep(fake);
  check('passo: a página que não abre', got.startsWith('abrir /x/ (') && got.endsWith('sem resposta'), got);
  // a segunda tentativa de abrir o navegador, com um `open` de mentira
  const opening = async (...steps) => {
    const said = [];
    let calls = 0;
    const next = script(steps);
    const end = await tryTwice(() => { calls += 1; return next(); }, (t) => said.push(t)).catch((e) => e.message);
    return `${end} em ${calls}, ${said.length} no log`;
  };
  for (const [name, steps, want] of [
    ['abriu de primeira', ['aberto'], 'aberto em 1, 0 no log'],
    ['abriu na segunda, e o log diz', [new NotOpened('não abriu'), 'aberto'], 'aberto em 2, 1 no log'],
    ['não abriu nas duas: para', [new NotOpened('não abriu')], 'não abriu em 2, 1 no log'],
    ['outro erro não se repete', [err('sem navegador'), 'aberto'], 'sem navegador em 1, 0 no log'],
  ]) {
    got = await opening(...steps);
    check(`navegador: ${name}`, got === want, got);
  }
  return lines;
}

/**
 * Anota em `page.step` o último passo da aba: o que se pediu, de que linha da
 * prova, desde quando, e se já respondeu. A prova que para no meio diz onde estava
 * (`lastStep`). As leituras repetidas de uma espera contam como a espera.
 */
export function trackSteps(page) {
  let waiting = 0;
  const wrap = (name, tell) => {
    const run = page[name];
    page[name] = async (...args) => {
      if (waiting) return run(...args);
      const from = (new Error().stack ?? '').split('\n').slice(1)
        .map((l) => /([\w-]+\.mjs:\d+):\d+\)?$/.exec(l)?.[1])
        .filter((f) => f && !f.startsWith('cdp.mjs:'));
      const step = { what: tell(...args), from: from.slice(0, 3), at: Date.now(), end: 'sem resposta' };
      // o mesmo passo repetido (uma espera feita à mão) conta do primeiro
      const was = page.step;
      if (was?.what === step.what && was.from.join() === step.from.join()) step.at = was.at;
      page.step = step;
      if (name === 'waitFor') waiting += 1;
      try {
        const got = await run(...args);
        step.end = 'respondido';
        return got;
      } catch (e) {
        step.end = 'falhou';
        throw e;
      } finally {
        if (name === 'waitFor') waiting -= 1;
      }
    };
  };
  wrap('eval', (e) => `ler ${e}`);
  wrap('waitFor', (e) => `esperar por ${e}`);
  wrap('goto', (url) => `abrir ${url}`);
  wrap('send', (method, params) => `${method} ${JSON.stringify(params ?? {})}`);
  return page;
}

/** O último passo da aba, numa linha; vazio se ela não deu nenhum. */
export function lastStep(page, now = Date.now()) {
  const s = page.step;
  if (!s) return '';
  const what = s.what.replace(/\s+/g, ' ');
  return `${what.length > 200 ? `${what.slice(0, 200)}…` : what} (${s.from.join(', de ') || 'linha desconhecida'}), há ${((now - s.at) / 1000).toFixed(1)} s, ${s.end}`;
}

/** Cliente CDP sobre um WebSocket: `send`, `on`, `once`, sessões por alvo. */
export async function connect(wsUrl) {
  const ws = new WebSocket(wsUrl);
  await new Promise((ok, fail) => {
    ws.addEventListener('open', ok, { once: true });
    ws.addEventListener('error', () => fail(new Error('CDP: não conectou')), { once: true });
  });
  let nextId = 1;
  const pending = new Map();
  const listeners = new Set();
  ws.addEventListener('message', (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { ok, fail } = pending.get(msg.id);
      pending.delete(msg.id);
      if (msg.error) fail(new Error(`${msg.error.message} (${msg.error.code})`));
      else ok(msg.result);
    } else if (msg.method) {
      for (const l of listeners) l(msg);
    }
  });
  const send = (method, params = {}, sessionId) => new Promise((ok, fail) => {
    const id = nextId++;
    pending.set(id, { ok, fail });
    ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
  return {
    send,
    listen: (fn) => { listeners.add(fn); return () => listeners.delete(fn); },
    /**
     * Abre uma aba e devolve uma sessão dela. `opts.browserContextId` põe a
     * aba num contexto à parte (outro armazenamento); `opts.newWindow`, numa
     * janela própria.
     */
    async newPage(opts = {}) {
      const { targetId } = await send('Target.createTarget', { url: 'about:blank', ...opts });
      const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
      // A aba fechada (tarefa 074): o navegador desliga a sessão.
      let closed = false;
      const offDetached = (() => { const l = (msg) => { if (msg.method === 'Target.detachedFromTarget' && msg.params?.sessionId === sessionId) { closed = true; listeners.delete(l); } }; listeners.add(l); return () => listeners.delete(l); })();
      const page = {
        targetId,
        sessionId,
        send: (method, params) => send(method, params, sessionId),
        on: (method, fn) => {
          const l = (msg) => { if (msg.sessionId === sessionId && msg.method === method) fn(msg.params); };
          listeners.add(l);
          return () => listeners.delete(l);
        },
        async eval(expression) {
          const r = await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true }, sessionId);
          if (r.exceptionDetails) throw new Error(`eval: ${r.exceptionDetails.text} ${r.exceptionDetails.exception?.description ?? ''}`);
          return r.result.value;
        },
        /** Navega e espera o evento `load`. */
        async goto(url, timeout = 30000) {
          const loaded = new Promise((ok, fail) => {
            const t = setTimeout(() => { off(); fail(new Error(`sem load em ${url}`)); }, timeout);
            const off = page.on('Page.loadEventFired', () => { clearTimeout(t); off(); ok(); });
          });
          const r = await send('Page.navigate', { url }, sessionId);
          if (r.errorText) throw new Error(`${url}: ${r.errorText}`);
          await loaded;
        },
        /**
         * Espera até a expressão dar verdadeiro. Uma navegação no meio não
         * derruba a espera; a aba fechada, sim (`waitUntil`).
         */
        waitFor: (expression, timeout = 30000) => waitUntil((e) => page.eval(e), expression, timeout, () => closed),
        get closed() { return closed; },
        close: () => { offDetached(); closed = true; return send('Target.closeTarget', { targetId }); },
      };
      return page;
    },
  };
}
