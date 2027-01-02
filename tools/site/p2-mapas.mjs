// A página dos mapas do Mestre na Prova 2 (`mesa/mapas/`, ADR 0023), contra o servidor de contas falso. Quem chama é o
// `p2-mesa.mjs`, que já prova a entrada sem sessão e a página sem o `?id=`. Aqui:
//
//   o Mestre   o pacote próprio e nenhum outro; o nome com HTML escapado; criar em branco e a partir de um mapa pronto; abrir
//              um arquivo, e o que tem um campo desconhecido não entra; baixar; duplicar; renomear; apagar (cancelado não
//              apaga); abrir um combate com o texto sem o nome do mapa; nada passa da tela a 1280 nem a 375 px;
//   o jogador  uma frase, sem formulário, e nenhum pedido dos desenhos;
//   sem a tabela no banco   uma frase, sem formulário e sem erro;
//   o Escudo   o link "Meus mapas" e, na escolha do combate novo, só os mapas que servem; o pacote dos mapas só vem quando há o
//              que conferir; o combate aberto num deles; e o mapa apagado ou estragado no meio, que não abre nada.
//
// Com `FOTOS=<pasta>`, grava a página nas duas larguras.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { checkEditor } from './p2-editor.mjs';
import { addGuideRoutes, checkGuide } from './p2-guia.mjs';

const READY = readFileSync(new URL('../../crates/centelha-web/art/grid/mapas/sala-com-porta.json', import.meta.url), 'utf8');
const DRAWN = '60000000-0000-4000-8000-000000000001';
const COMBAT = '60000000-0000-4000-8000-0000000000c1';
const FIRST = { id: '60000000-0000-4000-8000-0000000000d1', nome: 'Cripta <b>velha</b>', versao: 3, criado_em: '2026-12-30T12:00:00+00:00', mudado_em: '2026-12-31T12:00:00+00:00' };
const BLANK = '{"desenho":1,"largura":2000,"altura":1500,"regioes":[],"muros":[],"beiras":[],"objetos":[]}';

/**
 * Os mapas de cada conta de mentira: o Escudo e a página dos mapas se provam ao mesmo tempo, na mesma mesa. `off`: o banco sem
 * as funções. `next`: como termina o próximo pedido de uma função (`perde` faz e responde 502).
 */
const banks = new WeakMap();
const bankOf = (session) => {
  if (!banks.has(session)) banks.set(session, { off: false, next: {}, rows: [], guides: null, sent: new Map() });
  return banks.get(session);
};

/** O combate aberto num mapa desenhado, ou nada, se o pedido é de outro mapa. */
export const drawnCombat = (query) => (query.mapa === DRAWN ? { status: 201, json: { combate: COMBAT, seq: 0, hash: '0' } } : null);

/** As funções dos desenhos, como as do banco. Só `table` tem um Mestre que é a pessoa de mentira. */
export function addMapRoutes(fakeAuth, table, denied) {
  const line = ({ texto, ...d }) => ({ ...d, tamanho: Buffer.byteLength(texto) });
  const gone = { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'desenho_inexistente' } };
  const rpc = (name, work) => fakeAuth.route('POST', (p) => p === `/rest/v1/rpc/${name}`, ({ entry, session }) => {
    if (!session) return denied;
    const my = bankOf(session);
    if (my.off) return { status: 404, json: { code: 'PGRST202', details: null, hint: null, message: `Could not find the function public.${name}` } };
    const a = JSON.parse(entry.body);
    if ('p_mesa' in a && a.p_mesa !== table) return { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'mesa_inexistente' } };
    const d = 'p_desenho' in a ? my.rows.find((r) => r.id === a.p_desenho) : null;
    if ('p_desenho' in a && !d) return gone;
    const answer = work(a, d, my);
    const lost = my.next[name] === 'perde';
    delete my.next[name];
    return lost ? { status: 502, json: { message: 'Bad Gateway' } } : answer;
  });
  rpc('grid_desenhos_da_mesa', (_, d, my) => ({ json: my.rows.map(line) }));
  rpc('grid_ler_desenho', (_, d) => ({ json: { ...line(d), mesa: table, texto: d.texto } }));
  rpc('grid_criar_desenho', (a, d, my) => {
    const now = '2027-01-01T12:00:00+00:00';
    my.rows.unshift({ id: a.p_id, nome: a.p_nome, versao: 1, criado_em: now, mudado_em: now, texto: a.p_texto });
    return { json: line(my.rows[0]) };
  });
  rpc('grid_salvar_desenho', (a, d) => {
    const now = { versao: d.versao, mudado_em: d.mudado_em };
    if (a.p_texto === d.texto) return { json: { ok: true, ...now } };
    if (a.p_versao !== d.versao) return { json: { ok: false, recusa: 'versao_velha', ...now } };
    Object.assign(d, { texto: a.p_texto, versao: d.versao + 1, mudado_em: '2027-01-01T13:00:00+00:00' });
    return { json: { ok: true, versao: d.versao, mudado_em: d.mudado_em } };
  });
  rpc('grid_renomear_desenho', (a, d) => { d.nome = a.p_nome; return { status: 204 }; });
  rpc('grid_apagar_desenho', (_, d, my) => { my.rows = my.rows.filter((r) => r !== d); return { status: 204 }; });
  rpc('grid_guardar_mapa', () => ({ json: DRAWN }));
  addGuideRoutes(fakeAuth, rpc, bankOf, table, denied);
}

export async function checkMaps({ ctx, wasmAsked, base, open, ev, ready, dialogOpen, press, problem, calls, tables: { master, player }, session }) {
  const my = bankOf(session);
  const maps = () => calls.filter((c) => /\/rpc\/grid_|mesa-intencao|grid_mapa|mapas-guia/.test(c.path));
  const bodies = (name) => calls.filter((c) => c.path === `/rest/v1/rpc/${name}`).map((c) => JSON.parse(c.body));
  const LIST = "[...document.querySelectorAll('#mapas-lista [data-mapa] b')].map((b) => b.textContent)";
  const form = "!document.getElementById('mapas-novo').hidden";
  my.off = false;
  my.rows = [{ ...FIRST, texto: BLANK }];

  const { page, hydrateMs } = await open(`mesa/mapas?id=${master}`);
  await ready(page);
  await page.waitFor("document.querySelectorAll('#mapas-lista [data-mapa]').length === 1", 15000).catch(() => problem('a lista dos mapas não chegou'));
  const names = () => ev(page, LIST);
  const said = () => ev(page, "document.getElementById('mapas-fala').textContent");
  const says = async (want) => { if (!(await page.waitFor(`document.getElementById('mapas-fala').textContent === ${JSON.stringify(want)}`, 8000).then(() => true, () => false))) problem(`a fala é ${JSON.stringify(await said())}, e não ${JSON.stringify(want)}`); };
  // um pedido por vez: o clique seguinte espera a lista ficar livre
  const free = () => page.waitFor("!document.querySelector('#mapas-lista[aria-busy]')", 8000).catch(() => problem('a lista dos mapas ficou ocupada'));
  const tap = async (i, act) => { await free(); return press(page, `#mapas-lista li:nth-child(${i}) [data-ato="${act}"]`); };
  const listed = async (want) => { await free(); const got = await names(); if (JSON.stringify(got) !== JSON.stringify(want)) problem(`a lista é ${JSON.stringify(got)}, e não ${JSON.stringify(want)}`); };
  const fits = async (width) => {
    await page.send('Emulation.setDeviceMetricsOverride', { width, height: 812, deviceScaleFactor: 1, mobile: width < 800 });
    await new Promise((ok) => setTimeout(ok, 200));
    const wide = await ev(page, `[...document.querySelectorAll('#mesa-corpo *:not(option)')].filter((e) => { const r = e.getBoundingClientRect(); return r.right > ${width + 1} || r.left < -1; }).map((e) => e.id || e.className || e.tagName)`);
    if (wide.length) problem(`a ${width} px, passa da tela: ${JSON.stringify(wide)}`);
    if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `mapas-${width}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  };

  const wasm = [...new Set(wasmAsked)].filter((w) => !/^centelha_web_/.test(w));
  if (wasm.join() !== 'centelha_meus_mapas_bg.wasm') problem(`o WebAssembly baixado: ${wasm}`);
  await listed([FIRST.nome]);
  if (!(await ev(page, form))) problem('o formulário do mapa novo não apareceu para o Mestre');
  if (!(await ev(page, 'document.title')).startsWith('Mapas · Mesa do Norte')) problem(`o título: ${await ev(page, 'document.title')}`);
  if (await ev(page, "!!document.querySelector('.mesa-abas a[data-slug=\"mesa/mapas\"]')")) problem('já há uma aba que leva aos mapas');

  // criar: em branco, e a partir de um pronto
  const make = async (name, from) => {
    await free();
    await ev(page, `(() => { document.getElementById('mapas-nome').value = ${JSON.stringify(name)}; document.getElementById('mapas-origem').value = ${JSON.stringify(from)}; document.querySelector('#mapas-novo [type=submit]').click(); })()`);
    await says(`Mapa criado: ${name}.`);
  };
  await make('Campo', '');
  await make('Sala do trono', 'sala-com-porta');
  await listed(['Sala do trono', 'Campo', FIRST.nome]);
  if (my.rows[1].texto !== BLANK) problem(`o mapa em branco: ${my.rows[1].texto}`);
  if (await ev(page, "document.getElementById('mapas-nome').value")) problem('o nome do mapa criado ficou no campo');
  if ((await ev(page, "document.activeElement?.getAttribute('href') + ',' + (document.activeElement?.closest('li')?.dataset.mapa)")) !== `${base}mesa/mapas?id=${master}&desenho=${my.rows[0].id},${my.rows[0].id}`) problem('depois de criar, o foco não foi ao mapa novo');
  if (!/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(my.rows[0].id)) problem(`o id do mapa novo: ${my.rows[0].id}`);

  // o arquivo: o mapa.json entra com o nome dele; o que tem um campo que ninguém conhece não entra
  const give = (name, text) => ev(page, `(() => { const d = new DataTransfer(); d.items.add(new File([${JSON.stringify(text)}], ${JSON.stringify(name)})); const i = document.getElementById('mapas-arquivo'); i.files = d.files; i.dispatchEvent(new Event('change')); })()`);
  await free();
  await give('x.json', READY);
  await says('Mapa guardado: Sala com porta.');
  await free();
  const before = bodies('grid_criar_desenho').length;
  await give('y.json', BLANK.replace('{', '{"luzes":[1],'));
  await says('Este arquivo tem algo que esta versão do editor não conhece. Ele não entrou, para nada se perder.');
  if (bodies('grid_criar_desenho').length !== before) problem('o arquivo com um campo desconhecido entrou');
  await listed(['Sala com porta', 'Sala do trono', 'Campo', FIRST.nome]);

  // baixar: o mapa.json com o nome de verdade
  await ev(page, `(() => { window.__down = []; URL.createObjectURL = (b) => { b.text().then((t) => window.__down.push(t)); return 'blob:x'; }; const click = HTMLAnchorElement.prototype.click; HTMLAnchorElement.prototype.click = function () { if (this.download) window.__file = this.download; else click.call(this); }; return true; })()`);
  await tap(2, 'baixar');
  await says('Mapa baixado: Sala do trono.');
  await page.waitFor('window.__down.length === 1', 3000).catch(() => problem('nada se baixou'));
  const file = await ev(page, '({ name: window.__file, map: JSON.parse(window.__down[0]) })');
  const want = JSON.parse(READY);
  if (file.name !== 'Sala do trono.json' || file.map.nome !== 'Sala do trono' || file.map.fonte !== want.fonte) problem(`o arquivo baixado: ${JSON.stringify(file).slice(0, 200)}`);

  // abrir um combate: o nome vai à parte, e o texto, que o jogador recebe, não o traz
  await tap(2, 'combate');
  await says('Combate aberto: Sala do trono. Os jogadores ainda não o veem na lista deles.');
  const kept = bodies('grid_guardar_mapa');
  if (kept.length !== 1 || kept[0].p_nome !== 'Sala do trono' || JSON.parse(kept[0].p_texto).nome !== 'Mapa da mesa' || kept[0].p_texto.includes('trono')) problem(`o mapa do combate: ${JSON.stringify(kept).slice(0, 300)}`);
  const link = await ev(page, "(() => { const a = document.getElementById('mapas-link'); return a.hidden ? null : a.getAttribute('href'); })()");
  if (link !== `${base}mesa/combate/?id=${COMBAT}`) problem(`o link do combate: ${link}`);

  // duplicar, renomear e apagar
  await tap(4, 'duplicar');
  await says(`Mapa duplicado: ${FIRST.nome} (cópia).`);
  if (await ev(page, "!document.getElementById('mapas-link').hidden")) problem('o link do combate ficou depois de outro botão');
  await tap(1, 'renomear');
  await dialogOpen(page);
  await ev(page, "(() => { document.querySelector('dialog.ui-dlg[open] [name=v]').value = ' Poço '; })()");
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await says('Mapa renomeado: Poço.');
  await listed(['Poço', 'Sala com porta', 'Sala do trono', 'Campo', FIRST.nome]);
  await tap(5, 'apagar');
  await dialogOpen(page);
  if (!(await ev(page, "document.querySelector('dialog.ui-dlg[open] .ui-dlg-msg').textContent")).includes(FIRST.nome)) problem('a pergunta não diz que mapa se apaga');
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-cancelar');
  await free();
  if (bodies('grid_apagar_desenho').length) problem('desistir de apagar apagou');
  await tap(5, 'apagar');
  await dialogOpen(page);
  await press(page, 'dialog.ui-dlg[open] .ui-dlg-ok');
  await says(`Mapa apagado: ${FIRST.nome}.`);
  await listed(['Poço', 'Sala com porta', 'Sala do trono', 'Campo']);
  for (const width of [375, 1280]) await fits(width);

  const bank = { rows: () => my.rows, fail: (name, how) => { my.next[name] = how; }, bodies };
  const edited = await checkEditor({ ctx, open, ev, ready, dialogOpen, press, problem, bank, master });

  const guided = await checkGuide({ ctx, open, ev, ready, dialogOpen, press, problem, bank, my, calls, base, master });

  // o jogador: a frase, e nenhum pedido dos desenhos
  const shown = (p) => ev(p, `({ text: document.getElementById('mapas-lista').textContent, form: ${form}, erro: !document.getElementById('mesa-erro').hidden })`);
  let asked = maps().length;
  const { page: other } = await open(`mesa/mapas?id=${player}`);
  await ready(other);
  await other.waitFor("document.getElementById('mapas-lista').textContent !== 'Carregando os mapas…'", 8000).catch(() => problem('a página do jogador ficou carregando'));
  const seen = await shown(other);
  if (seen.text !== 'Só o Mestre da mesa vê os mapas dela.' || seen.form || seen.erro) problem(`o jogador vê ${JSON.stringify(seen)}`);
  if (maps().length !== asked) problem(`a página do jogador pediu ${JSON.stringify(maps().slice(asked).map((c) => c.path))}`);

  // o banco sem as funções: a frase, sem formulário
  my.off = true;
  asked = maps().length;
  const { page: early } = await open(`mesa/mapas?id=${master}`);
  await ready(early);
  await early.waitFor("document.getElementById('mapas-lista').textContent !== 'Carregando os mapas…'", 8000).catch(() => problem('sem as funções no banco, a página ficou carregando'));
  const none = await shown(early);
  if (maps().length !== asked + 1) problem(`sem as funções no banco, a página fez ${maps().length - asked} pedidos`);
  // e o Escudo, sem elas: nem o link, nem frase, e os mapas prontos como sempre
  const { page: shield } = await open(`mesa?id=${master}`);
  await ready(shield);
  await shield.waitFor("!document.getElementById('combate-abrir').disabled && document.querySelectorAll('#combates [data-combate]').length > 0", 15000).catch(() => problem('o Escudo não montou os combates sem as funções dos mapas'));
  await new Promise((ok) => setTimeout(ok, 300));
  const plain = await ev(shield, "({ link: document.getElementById('ir-mapas').hidden, nota: document.getElementById('combate-nota').textContent, meus: !!document.querySelector('#combate-mapa [data-meus]') })");
  if (!plain.link || plain.nota || plain.meus) problem(`o Escudo sem as funções dos mapas: ${JSON.stringify(plain)}`);
  my.off = false;
  if (none.text !== 'Os mapas da mesa ainda não estão ligados no site.' || none.form || none.erro) problem(`sem as funções no banco: ${JSON.stringify(none)}`);
  for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_desenhos_da_mesa/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  return `ilhas em ${hydrateMs} ms; ${edited}; ${guided}`;
}

/** "Meus mapas" no Escudo, na página que a prova dos combates já usou (`checkCombats`), com a mesa sem nenhum mapa. */
export async function checkShieldMaps({ ctx, page, ev, press, problem, calls, base, master, session }) {
  const my = bankOf(session);
  const count = (path) => calls.filter((c) => c.path.endsWith(path)).length;
  const reads = () => count('/rpc/grid_ler_desenho');
  const loaded = () => ev(page, "performance.getEntriesByType('resource').some((r) => r.name.includes('centelha_meus_mapas_bg.wasm'))");
  const mine = () => ev(page, "[...document.querySelectorAll('#combate-mapa [data-meus] option')].map((o) => o.textContent)");
  const note = () => ev(page, "document.getElementById('combate-nota').textContent");
  const until = async (js, what) => { if (!(await page.waitFor(js, 8000).then(() => true, () => false))) problem(`${what}: ${JSON.stringify({ mapas: await mine(), nota: await note(), fala: await ev(page, "document.getElementById('combates-fala').textContent") })}`); };
  const offered = (names, what) => until(`[...document.querySelectorAll('#combate-mapa [data-meus] option')].map((o) => o.textContent).join('|') === ${JSON.stringify(names.join('|'))}`, what);
  const says = (text) => until(`document.getElementById('combates-fala').textContent === ${JSON.stringify(text)}`, `era para dizer ${JSON.stringify(text)}`);
  const free = () => page.waitFor("!document.querySelector('#combates[aria-busy]')", 5000).catch(() => problem('a lista dos combates ficou ocupada'));
  // a volta à página: o Mestre desenhou noutra aba
  const back = () => ev(page, `(() => {
    Object.defineProperty(document, 'hidden', { configurable: true, value: true });
    document.dispatchEvent(new Event('visibilitychange'));
    delete document.hidden;
    Object.defineProperty(document, 'hidden', { configurable: true, value: false });
    document.dispatchEvent(new Event('visibilitychange'));
    delete document.hidden;
    return true;
  })()`);
  const choose = (id) => ev(page, `(() => { const s = document.getElementById('combate-mapa'); s.value = 'meu:${id}'; s.dispatchEvent(new Event('change')); return s.value; })()`);
  const plan = () => ev(page, "!document.querySelector('img[data-planta=\"combate-mapa\"]').hidden");
  const wall = { de: [100, 100], ate: [300, 100], espessura: 20, tapa: true, aberturas: [{ em: 150, largura: 100, tipo: 'porta', estado: 'fechada', secreta: false, quem_abre: 'todos', material: 'tabuas', trancada: false, chave: false }] };
  const broken = JSON.stringify({ ...JSON.parse(BLANK), muros: [wall] });
  const map = (n, nome, texto) => ({ ...FIRST, id: `60000000-0000-4000-8000-0000000000e${n}`, nome, versao: 1, texto });

  // sem mapas: o link, e mais nada
  await until("!document.getElementById('ir-mapas').hidden", 'o link Meus mapas não apareceu');
  if ((await ev(page, "document.getElementById('ir-mapas').getAttribute('href')")) !== `${base}mesa/mapas?id=${master}`) problem('o link Meus mapas leva a outro lugar');
  if ((await mine()).length || (await note()) || (await loaded()) || reads()) problem('sem mapas, o Escudo mostrou, leu ou baixou algo deles');

  // só os que servem, e a escolha de antes fica
  const chosen = await ev(page, "document.getElementById('combate-mapa').value");
  my.rows = [map(1, 'Cripta <b>velha</b>', BLANK), map(2, 'Quebrado', broken), map(3, 'Torre', BLANK)];
  await back();
  await offered(['Cripta <b>velha</b>', 'Torre'], 'os mapas que servem');
  if (!(await note()).startsWith('Um mapa seu ainda não serve para um combate')) problem(`a frase do mapa com erro: ${await note()}`);
  if (!(await loaded()) || reads() !== 3) problem(`a conferência leu ${reads()} mapas`);
  if ((await ev(page, "document.getElementById('combate-mapa').value")) !== chosen) problem('os mapas novos trocaram a escolha');
  if (process.env.FOTOS) {
    await ev(page, "document.getElementById('combate-novo').closest('section').scrollIntoView()");
    writeFileSync(join(process.env.FOTOS, 'escudo-mapas.png'), Buffer.from((await page.send('Page.captureScreenshot')).data, 'base64'));
  }
  // o que passou não se lê de novo
  const lists = count('/rpc/grid_desenhos_da_mesa');
  await back();
  for (let i = 0; i < 50 && (count('/rpc/grid_desenhos_da_mesa') === lists || reads() < 4); i++) await new Promise((ok) => setTimeout(ok, 50));
  await new Promise((ok) => setTimeout(ok, 150));
  if (reads() !== 4) problem(`a volta à página leu ${reads() - 3} mapas, e era só o que tem erro`);

  // o combate no mapa do Mestre: o nome vai à parte, e o texto não o traz
  await free();
  await choose(my.rows[0].id);
  if (await plan()) problem('a planta de um mapa pronto ficou ao lado do mapa do Mestre');
  await press(page, '#combate-abrir');
  await says(`Combate aberto: ${my.rows[0].nome}. Os jogadores ainda não o veem na lista deles.`);
  const kept = calls.filter((c) => c.path.endsWith('/rpc/grid_guardar_mapa')).map((c) => JSON.parse(c.body));
  if (kept.length !== 1 || kept[0].p_nome !== my.rows[0].nome || /Cripta|velha/.test(kept[0].p_texto)) problem(`o mapa do combate: ${JSON.stringify(kept).slice(0, 300)}`);

  // apagado noutra aba, com ele escolhido: a frase, nada se abre, e a escolha fica vazia em vez de ir a outro mapa
  await free();
  const torre = my.rows[2].id;
  await choose(torre);
  my.rows = my.rows.filter((r) => r.id !== torre);
  const opens = count('/functions/v1/mesa-intencao');
  await press(page, '#combate-abrir');
  await says('Este mapa foi apagado, e nada foi aberto. Escolha outro.');
  await offered(['Cripta <b>velha</b>'], 'o mapa apagado seguiu na escolha');
  if (await ev(page, "document.getElementById('combate-mapa').value")) problem('o mapa apagado deu lugar a outro na escolha');
  if (await plan()) problem('sem mapa escolhido, a planta ficou');
  await free();
  await press(page, '#combate-abrir');
  await says('Escolha um mapa.');

  // estragado noutra aba
  await choose(my.rows[0].id);
  Object.assign(my.rows[0], { texto: broken, versao: 2 });
  await press(page, '#combate-abrir');
  await until("document.getElementById('combates-fala').textContent.startsWith('Este mapa ainda não serve para um combate.')", 'o mapa estragado no meio');
  await offered([], 'o mapa estragado seguiu na escolha');
  if (!(await note()).startsWith('2 mapas seus')) problem(`a frase dos mapas com erro: ${await note()}`);
  if (count('/functions/v1/mesa-intencao') !== opens) problem('o mapa apagado ou estragado abriu um combate');
  for (let i = ctx.messages.length - 1; i >= 0; i--) if (/Failed to load resource: .*\/rpc\/grid_ler_desenho/.test(ctx.messages[i])) ctx.messages.splice(i, 1);
  await free();
}
