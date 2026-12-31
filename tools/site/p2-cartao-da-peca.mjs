// O cartão que o Mestre abre pela peça: a ficha resumida, ou o do bestiário (ADR 0022).

const q = JSON.stringify;
const ANA = '00000000-0000-4000-9000-000000000001';
const row = (peca, nome, origem, ficha, criatura) => ({ peca, nome, origem, ficha, criatura, numeros: {} });
/** As peças da partida `cenario-vida`: uma de ficha e uma de enxame. */
export const CARD_OWN = [row(1, 'Ana', 'ficha', ANA, null), row(3, 'Ratos', 'criatura', null, 'enxame-de-ratos')];
const PACKAGES = ['centelha_criaturas_bg.wasm', 'centelha_ficha_card_bg.wasm'];

/** `asked()`: os WebAssembly que a página já pediu. */
export async function checkCard({ page, kit, mock, wait, asked, problem }) {
  const { ev, until, press, state, choose, escape } = kit;
  const is = (what, got, want) => { if (q(got) !== q(want)) problem(`${what}: ${q(got)}, e não ${q(want)}`); };
  const box = () => ev(page, "JSON.stringify((() => { const d = document.getElementById('mesa-cartao-caixa'), a = document.getElementById('mesa-cartao-pagina'); return { aberta: d.open, titulo: document.getElementById('mesa-cartao-titulo').textContent, fala: document.getElementById('mesa-cartao-fala').textContent, link: [a.textContent, a.getAttribute('href'), a.target], cartao: document.getElementById('mesa-cartao-corpo').firstElementChild?.className ?? null }; })())").then(JSON.parse);
  const button = () => ev(page, "(() => { const b = document.getElementById('mesa-ver-cartao'); return b.getClientRects().length ? b.textContent : null; })()");
  const says = (text) => until(page, `document.getElementById('mesa-cartao-fala').textContent === ${q(text)}`, 10000);
  const drawn = (css) => until(page, `!!document.querySelector('#mesa-cartao-corpo ${css}') && document.getElementById('mesa-cartao-fala').textContent === ''`, 20000);
  const cards = () => [...new Set(asked())].filter((n) => PACKAGES.includes(n)).sort();
  const base = new URL(await ev(page, 'location.href')).pathname.replace(/mesa\/combate\/.*$/, '');

  const start = await state(page);
  if (!(await choose(page, 1))) return '';
  await until(page, "!document.getElementById('mesa-ver-cartao').hidden", 5000);
  is('o botão da peça de ficha', await button(), 'Ver a ficha');
  is('os pacotes antes do clique', cards(), []);

  // a ficha que o Mestre não lê, e o servidor fora do ar
  mock.cards.set(ANA, null);
  await press(page, 'mesa-ver-cartao');
  if (!(await says('Não deu para abrir a ficha: a ficha foi apagada, ou saiu desta mesa. Feche e tente de novo.'))) problem(`sem a ficha: ${q(await box())}`);
  await press(page, 'mesa-cartao-fechar');
  mock.cards.set(ANA, 'fora');
  await press(page, 'mesa-ver-cartao');
  if (!(await until(page, "document.getElementById('mesa-cartao-fala').textContent.startsWith('Não deu para abrir a ficha: ')", 10000))) problem(`o servidor fora do ar: ${q(await box())}`);
  await press(page, 'mesa-cartao-fechar');

  // fechada antes de a resposta chegar, ela não escreve nada; aberta de novo, abre
  let free;
  mock.cards.set(ANA, new Promise((ok) => { free = ok; }));
  const reads = mock.cardReads;
  await press(page, 'mesa-ver-cartao');
  if (!(await wait(() => mock.cardReads === reads + 1))) problem('a ficha não se leu');
  is('enquanto espera', [(await box()).aberta, (await box()).fala], [true, 'Abrindo a ficha…']);
  await escape(page);
  mock.cards.set(ANA, { nome: 'Ana <b>', ficha: {}, imagem_path: `${ANA}/retrato-1.png`, imagem_pos: { x: 20, y: 40, z: 1.5 } });
  free({ nome: 'Tarde', ficha: {} });
  await new Promise((ok) => setTimeout(ok, 300));
  is('fechada, a caixa', (({ aberta, cartao }) => [aberta, cartao])(await box()), [false, null]);
  await press(page, 'mesa-ver-cartao');
  if (!(await drawn('.fr-card'))) problem(`a ficha não abriu: ${q(await box())}`);
  is('a ficha', await box(), { aberta: true, titulo: 'Ana', fala: '', link: ['Abrir a ficha completa', `${base}personagem?id=${ANA}`, '_blank'], cartao: 'fr-card' });
  if (!(await ev(page, "document.getElementById('mesa-cartao-corpo').textContent.includes('Ana <b>')"))) problem('o nome da ficha não está no cartão como texto');
  // o retrato, com o endereço assinado e o enquadramento de `personagem/`
  if (!(await until(page, "document.querySelector('#mesa-cartao-corpo .fr-arte img')?.naturalWidth > 0", 10000))) problem('o retrato não apareceu');
  is('o retrato', await ev(page, "(() => { const i = document.querySelector('#mesa-cartao-corpo .fr-arte img'); return i && [new URL(i.src).pathname, i.style.objectPosition, i.style.transform]; })()"), [`/storage/v1/object/sign/personagens/${ANA}/retrato-1.png`, '20% 40%', 'scale(1.5)']);
  is('os pacotes com a ficha', cards(), [PACKAGES[1]]);
  await escape(page);
  is('depois do Esc', [(await box()).aberta, (await state(page)).escolhida], [false, 1]);

  // pelo menu, a peça que não é a escolhida: a do bestiário, com o que ela tem e nada a trocar
  const at = await kit.seek(page, 'peca(3)', (s) => s.sob === 3);
  if (!(await kit.fromMenu(page, at, 'Ver o cartão do bestiário'))) return '';
  if (!(await drawn('.besta'))) problem(`o cartão não abriu: ${q(await box())}`);
  is('o cartão', await box(), { aberta: true, titulo: 'Ratos', fala: '', link: ['Abrir no bestiário', `${base}bestiario/#enxame-de-ratos`, '_blank'], cartao: 'besta cc-besta' });
  if (await ev(page, "!!document.querySelector('#mesa-cartao-corpo button, #mesa-cartao-corpo [data-troca]')")) problem('o cartão tem o que apertar');
  is('os pacotes com os dois', cards(), PACKAGES);
  // o cartão rola na caixa, e a caixa cabe na janela
  is('o tamanho', await ev(page, "(() => { const d = document.getElementById('mesa-cartao-caixa').getBoundingClientRect(), b = document.getElementById('mesa-cartao-corpo'); return [d.top >= 0 && d.bottom <= innerHeight, b.scrollHeight > b.clientHeight, b.scrollWidth <= b.clientWidth]; })()"), [true, true, true]);
  await press(page, 'mesa-cartao-fechar');

  const end = await state(page);
  is('a mesa', [end.hash, end.seq], [start.hash, start.seq]);
  if (mock.calls.length || mock.problems.length) problem(`fora do contrato: ${q([mock.calls, mock.problems])}`);
  return `${mock.cardReads} leituras`;
}
