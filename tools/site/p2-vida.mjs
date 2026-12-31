// Os gestos da Vida e das condições no quadro da peça escolhida, e o botão da Vida dos inimigos (ADR 0021).

import { readMenu } from './gestos-do-tabuleiro.mjs';

const q = JSON.stringify;
const PANEL = '#mesa-peca';
const button = (key, id) => `document.querySelector(${q(`${PANEL} [data-gesto="${key}"]${id ? `[data-condicao="${id}"]` : ''}`)})`;
const said = "document.getElementById('mesa-vida-fala').textContent";

/** Do passo 14, na peça 3, que não tem Vida: cada botão manda uma intenção só, e o quadro mostra o que ficou. */
export async function checkLife({ page, kit, problem }) {
  const { ev, state, choose, settle } = kit;
  const visible = (js) => ev(page, `(() => { const e = ${js}; return !!e && e.getClientRects().length > 0; })()`);
  const line = (name) => ev(page, `[...document.querySelectorAll('${PANEL} dt')].find((e) => e.textContent === ${q(name)})?.nextElementSibling.textContent ?? null`);
  const type = (id, text) => ev(page, `(() => { const e = document.getElementById(${q(id)}); e.value = ${q(text)}; return true; })()`);
  const marks = () => ev(page, "[...document.querySelectorAll('#mesa-condicoes li span')].map((e) => e.textContent)");
  const is = async (what, got, want) => { if (q(await got) !== q(want)) problem(`${what}: ${q(await got)}, e não ${q(want)}`); };
  /** O clique em `js`: sai uma intenção com o que `want` diz, ou nenhuma. O botão não passa a ter o foco. */
  const click = async (what, js, want) => {
    const before = (await state(page)).intencoes.length;
    if (!(await ev(page, `(() => { const b = ${js}; if (!b) return false; b.click(); return true; })()`))) { problem(`${what}: o botão não está na página`); return; }
    await settle(page);
    const sent = (await state(page)).intencoes.slice(before).map((t) => JSON.parse(t));
    if (sent.length !== (want ? 1 : 0) || Object.entries(want ?? {}).some(([k, v]) => q(sent[0][k]) !== q(v))) problem(`${what}: saiu ${q(sent)}, e não ${q(want)}`);
    if (await ev(page, "document.activeElement?.tagName === 'BUTTON'")) problem(`${what}: um botão ficou com o foco`);
  };
  /** A linha `text` do menu da peça 3: sai uma intenção só, com o que `want` diz. */
  const pick = async (text, want) => {
    await kit.show(page);
    const before = (await state(page)).intencoes.length;
    if (!(await kit.fromMenu(page, await kit.seek(page, 'peca(3)', (s) => s.sob === 3), text))) return;
    await settle(page);
    const sent = (await state(page)).intencoes.slice(before).map((t) => JSON.parse(t));
    if (sent.length !== 1 || Object.entries(want).some(([k, v]) => q(sent[0][k]) !== q(v))) problem(`${text}: saiu ${q(sent)}, e não ${q(want)}`);
  };
  /** O painel da ação e a lista dos livres falam da mesma peça: a frase, se ela está na lista e se dá para declarar. */
  const acts = async (what, text, free) => {
    await is(`o painel ${what}`, ev(page, "document.getElementById('mesa-acao-peca').textContent"), text);
    await is(`a lista dos livres ${what}`, ev(page, "!!document.querySelector('#mesa-livres [data-peca=\"3\"]')"), free);
    await is(`o formulário ${what}`, visible("document.getElementById('mesa-acao-declarar')"), free);
  };
  const act = async (key, amount, want) => { await type('mesa-vida-quanto', amount); await click(`${key} ${amount}`, button(key), want); };

  if (!(await choose(page, 3))) return '';
  const name = await ev(page, `document.querySelector('#mesa-livres [data-peca="3"]').textContent`);
  if (await visible("document.getElementById('mesa-vida-linha')")) problem('sem Vida, o quadro oferece dano');
  await is('o ajuste de quem não tem Vida', ev(page, "document.getElementById('mesa-vida-ajustar-titulo').textContent"), 'Dar Vida à peça');
  await ev(page, "document.getElementById('mesa-vida-ajustar').open = true");
  await type('mesa-vida-maxima', '30');
  await click('dar a Vida', button('ajustar'), { tipo: 'ajustar_vida', peca: 3, vida: { maxima: 30, nao_letal: 0, letal: 0, agravado: 0 } });
  await is('a Vida dada', line('Vida'), '30 de 30');

  await act('letal', '', null);
  await is('o dano sem número', ev(page, said), 'Escreva quanto, de 1 a 100.000.');
  await act('derrubar', '99', { tipo: 'ferir', dano: 99, marca: 'nao_letal', so_derrubar: true });
  await is('só derrubar', line('Vida'), '0 de 30');
  await is('o que se disse', ev(page, said), '');
  await is('o número depois do dano', ev(page, "document.getElementById('mesa-vida-quanto').value"), '');
  await act('letal', '29', { tipo: 'ferir', dano: 29, marca: 'letal', so_derrubar: false });
  await is('o estado', line('Estado'), 'Desacordado');
  await acts('com ela desmaiada', `${name} está desmaiada: não age até ter Vida 1 ou mais.`, false);
  await kit.show(page);
  await kit.tap(page, await kit.seek(page, 'peca(3)', (s) => s.sob === 3), 0, 'right');
  const rows = (await readMenu(page))?.rows.filter((l) => l.text.startsWith('Levantar')).map((l) => [l.text, l.price, l.off]);
  await is('o menu da desmaiada', rows, [['Levantar-se agora', 'A peça está desmaiada', true]]);
  await kit.escape(page);
  await is('o limite', line('Limite da morte'), 'Vida em −30 ou menos');
  if (await visible("document.getElementById('mesa-vida-morte')")) problem('em −29 o quadro já fala da morte');
  await act('agravado', '1', { tipo: 'ferir', dano: 1, marca: 'agravado' });
  if (!(await visible("document.getElementById('mesa-vida-morte')"))) problem('em −30 o quadro não fala da morte');

  await click('a marca Morto', button('marcar', 'morto'), { tipo: 'marcar', peca: 3, condicao: 'morto', a_vista: true });
  await is('as condições', marks(), ['Morto']);
  if (await visible("document.getElementById('mesa-vida-morte')")) problem('com a marca Morto o aviso da morte continua');
  await ev(page, "document.getElementById('mesa-condicoes-a-vista').checked = false");
  await click('a condição oculta', button('marcar', 'cego'), { tipo: 'marcar', condicao: 'cego', a_vista: false });
  await is('as condições com a oculta', marks(), ['Cego (o grupo não vê)', 'Morto']);
  await is('o botão da condição posta', ev(page, `${button('marcar', 'cego')}.getAttribute('aria-pressed')`), 'true');
  await click('mostrar a condição', button('trocar', 'cego'), { tipo: 'marcar', condicao: 'cego', a_vista: true });
  // o botão que some tinha o foco: ele vai ao título, e não ao botão que ficou no lugar
  await ev(page, `${button('desmarcar', 'cego')}.focus()`);
  await click('tirar a condição', button('desmarcar', 'cego'), { tipo: 'desmarcar', condicao: 'cego' });
  await is('o foco', ev(page, 'document.activeElement.id'), 'mesa-condicoes-titulo');
  await click('tirar pelo catálogo', button('marcar', 'morto'), { tipo: 'desmarcar', condicao: 'morto' });
  await is('sem condições', marks(), []);

  await act('curar', '100', { tipo: 'curar', cura: 100, agravado: false });
  await is('a cura', line('Vida'), '29 de 30');
  // acordada no chão: levanta-se pela mão do Mestre, cai de novo, e começa a ação de se levantar
  await acts('com ela no chão', `${name} está livre neste Tick, e caída.`, true);
  await pick('Levantar-se agora', { tipo: 'levantar', peca: 3, como: 'agora' });
  await acts('com ela de pé', `${name} está livre neste Tick.`, true);
  await pick('Cair', { tipo: 'cair', peca: 3 });
  await pick('Levantar-se', { tipo: 'levantar', peca: 3, como: 'acao' });
  await is('o painel de quem se levanta', ev(page, "document.getElementById('mesa-acao-peca').textContent.split(':')[0]"), `${name} está se levantando, no Preparo`);
  await act('curar-agravado', '5', { tipo: 'curar', cura: 5, agravado: true });
  await is('a cura do agravado', line('Vida'), '30 de 30');
  await act('curar', '5', { tipo: 'curar' });
  await is('a cura de quem está inteira', ev(page, said), 'Recusado: a Vida da peça já está assim.');
  await click('não desmaia', button('nao-desmaia'), { tipo: 'nao_desmaia', peca: 3, sim: true });
  if ((await line('Não desmaia')) === null) problem('o quadro não diz que ela não desmaia');

  const foes = "document.getElementById('mesa-inimigos')";
  const tells = () => ev(page, "document.getElementById('mesa-inimigos-diz').textContent.split(':')[0]");
  await is('o botão dos inimigos', tells(), 'Desligado');
  await click('mostrar a Vida dos inimigos', foes, { tipo: 'mostrar_vida', inimigos: true });
  await is('o botão ligado', tells(), 'Ligado');
  await is('o botão apertado', ev(page, `${foes}.getAttribute('aria-pressed')`), 'true');
  return 'dano, cura, condições e o botão dos inimigos';
}

/** A função com a Vida desligada recusa: a frase fica ao lado do botão e no registro, e a mesa segue. */
export async function checkLifeOff({ page, kit, mock, problem }) {
  const { ev, state, choose, settle } = kit;
  const want = 'Recusado: A Vida e as condições das peças ainda não estão ligadas nesta mesa.';
  if (!(await choose(page, 3))) return '';
  const before = await state(page);
  for (const [js, at] of [[button('marcar', 'cego'), 'mesa-condicoes-fala'], ["document.getElementById('mesa-inimigos')", 'mesa-inimigos-fala']]) {
    mock.failNext('vida');
    await ev(page, `${js}.click()`);
    await settle(page);
    const s = await state(page);
    const got = await ev(page, `document.getElementById(${q(at)}).textContent`);
    if (got !== want || s.registro.at(-1) !== want) problem(`a Vida desligada: ${q([got, s.registro.at(-1)])}`);
    if (s.esperando || s.hash !== before.hash || s.seq !== before.seq) problem('a Vida desligada travou a mesa, ou a mudou');
  }
  // a chave de cair é outra, e a linha do menu recebe a frase no registro
  mock.failNext('caido');
  await kit.show(page);
  if (!(await kit.fromMenu(page, await kit.seek(page, 'peca(3)', (s) => s.sob === 3), 'Cair'))) return '';
  await settle(page);
  const s = await state(page);
  if (s.registro.at(-1) !== 'Recusado: Cair e se levantar ainda não estão ligados nesta mesa.') problem(`o cair desligado: ${q(s.registro.at(-1))}`);
  if (s.esperando || s.hash !== before.hash) problem('o cair desligado travou a mesa, ou a mudou');
  return 'a Vida e o cair desligados só avisam';
}
