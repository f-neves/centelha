// A ficha resumida que o dono abre pela própria peça (ADR 0022; CONTRACTS, "Do dono da peça"): o banco de mentira e a prova.
import { readMenu } from './gestos-do-tabuleiro.mjs';

const q = JSON.stringify;
const ANA = '00000000-0000-4000-9000-000000000001';
const LINE = 'Ver a ficha';
const NONE = 'Esta peça não tem uma ficha que você possa abrir.';
const CARDS = ['centelha_criaturas_bg.wasm', 'centelha_ficha_card_bg.wasm'];
const installed = new WeakMap();

/** `of(id)`: o que o banco responde pela ficha da peça (`of`), a ficha que o site dá (`sheet`) e os pedidos que chegaram. */
export function installFakeSheets(fakeAuth) {
  if (installed.has(fakeAuth)) return installed.get(fakeAuth);
  const combats = new Map();
  const of = (id) => {
    if (!combats.has(id)) combats.set(id, { of: null, sheet: null, calls: [], reads: 0, token: null });
    return combats.get(id);
  };
  const FIRST = { first: true };
  fakeAuth.route('POST', (p) => p === '/rest/v1/rpc/grid_ficha_da_peca', async ({ entry, session }) => {
    if (!session) return { status: 401, json: { code: '42501', message: 'permission denied for function grid_ficha_da_peca' } };
    const args = JSON.parse(entry.body);
    const m = of(args.p_combate);
    m.calls.push(args);
    m.token = entry.token;
    const out = await m.of;
    return out?.status ? out : { status: 200, raw: q(out), type: 'application/json' };
  }, FIRST);
  fakeAuth.route('GET', (p, query) => p === '/rest/v1/personagens' && query?.select === 'nome,ficha,imagem_path,imagem_pos', ({ entry }) => {
    const m = [...combats.values()].find((c) => c.token === entry.token);
    if (!m) return { next: true };
    m.reads += 1;
    return { status: 200, json: m.sheet && entry.query.id === `eq.${ANA}` ? [m.sheet] : [] };
  }, FIRST);
  const control = { of };
  installed.set(fakeAuth, control);
  return control;
}

/** `asked()`: os WebAssembly que a página já pediu. */
export async function checkOwnSheet({ page, kit, me, other, mock, wait, asked, sent, problem }) {
  const { ev, until, state, seek, tap, escape } = kit;
  const is = (what, got, want) => { if (q(got) !== q(want)) problem(`${what}: ${q(got)}, e não ${q(want)}`); };
  const menuAt = async (n) => { const at = await seek(page, `peca(${n})`, (s) => s.sob === n); if (at) await tap(page, at, 0, 'right'); return readMenu(page); };
  const said = () => ev(page, "document.getElementById('mesa-cartao-fala').textContent");
  const open = () => ev(page, "document.getElementById('mesa-cartao-caixa').open");
  const shut = () => ev(page, "document.getElementById('mesa-cartao-fechar').click()");
  const cards = () => [...new Set(asked())].filter((n) => CARDS.includes(n)).sort();
  const see = async () => {
    const row = (await menuAt(me))?.rows.find((r) => r.text === LINE);
    if (!row || row.off) { problem(`a linha da ficha: ${q(row)}`); return false; }
    await tap(page, row);
    return until(page, "document.getElementById('mesa-cartao-caixa').open", 5000);
  };
  const base = new URL(await ev(page, 'location.href')).pathname.replace(/mesa\/jogador\/.*$/, '');
  if (!(await kit.choose(page, me))) return '';
  const start = await sent();
  if ((await menuAt(other))?.rows.some((r) => r.text === LINE)) problem('a peça de outro tem a linha da ficha');
  await escape(page);

  // todo "não" do banco e do site dá a mesma caixa, byte a byte
  const boxes = [];
  const absent = { status: 404, json: { code: 'PGRST202', details: null, hint: null, message: 'Could not find the function public.grid_ficha_da_peca(p_combate, p_peca) in the schema cache' } };
  for (const [how, answer] of [['nada', null], ['sem a função no banco', absent], ['a ficha que o site não deixa ler', ANA]]) {
    mock.of = answer;
    if (!(await see())) return '';
    if (!(await until(page, `document.getElementById('mesa-cartao-fala').textContent === ${q(NONE)}`, 10000))) problem(`${how}: ${q(await said())}`);
    boxes.push([how, await ev(page, "document.getElementById('mesa-cartao-caixa').outerHTML")]);
    await shut();
  }
  for (const [how, box] of boxes) if (box !== boxes[0][1]) problem(`a caixa de "${how}" é outra: ${box}`);
  is('sem ficha, os pacotes', cards(), []);
  // a rede ruim se diz, e não passa por um "não"
  mock.of = { status: 500, json: { message: 'p2' } };
  if (!(await see())) return '';
  if (!(await until(page, "document.getElementById('mesa-cartao-fala').textContent === 'Não deu para abrir a ficha: o servidor respondeu com o erro 500. Feche e tente de novo.'", 10000))) problem(`com o erro 500: ${q(await said())}`);
  await escape(page);

  // fechada antes da resposta, a ficha não entra depois
  let free;
  mock.of = new Promise((ok) => { free = ok; });
  mock.sheet = { nome: 'Ana <b>', ficha: {}, imagem_path: null, imagem_pos: null };
  const reads = mock.reads;
  if (!(await see())) return '';
  is('enquanto espera', await said(), 'Abrindo a ficha…');
  await escape(page);
  free(ANA);
  await wait(() => mock.reads === reads + 1);
  await new Promise((ok) => setTimeout(ok, 300));
  is('fechada, a caixa', [await open(), await ev(page, "document.getElementById('mesa-cartao-corpo').childElementCount"), await ev(page, "document.getElementById('mesa-cartao-nota').textContent")], [false, 0, '']);

  // e a ficha
  mock.of = ANA;
  if (!(await see())) return '';
  if (!(await until(page, "!!document.querySelector('#mesa-cartao-corpo .fr-card') && document.getElementById('mesa-cartao-fala').textContent === ''", 20000))) problem(`a ficha não abriu: ${q(await said())}`);
  is('a caixa', await ev(page, "(() => { const a = document.getElementById('mesa-cartao-pagina'); return [a.textContent, a.getAttribute('href'), a.target, document.getElementById('mesa-cartao-nota').textContent.startsWith('A ficha como está agora.'), document.getElementById('mesa-cartao-corpo').textContent.includes('Ana <b>')]; })()"), ['Abrir a ficha completa', `${base}personagem?id=${ANA}`, '_blank', true, true]);
  is('os pacotes', cards(), [CARDS[1]]);
  if (process.env.FOTOS) (await import('node:fs')).writeFileSync(`${process.env.FOTOS}/ficha-do-dono.png`, Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  await escape(page);
  is('depois do Esc', [await open(), (await state(page)).escolhida], [false, me]);
  // aberta de novo com um "não", nada da ficha de antes fica
  mock.of = null;
  if (!(await see())) return '';
  await until(page, `document.getElementById('mesa-cartao-fala').textContent === ${q(NONE)}`, 10000);
  const last = await ev(page, "document.getElementById('mesa-cartao-caixa').outerHTML");
  if (last !== boxes[0][1]) problem(`depois da ficha, a caixa do "não" é outra: ${last}`);
  await shut();

  if (mock.calls.some((c) => q(Object.keys(c)) !== '["p_combate","p_peca"]' || c.p_peca !== me)) problem(`o que se pediu: ${q(mock.calls)}`);
  is('as jogadas', await sent(), start);
  return `${mock.calls.length} pedidos`;
}
