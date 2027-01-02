// A peça na parede e no teto nas duas telas do combate (ADR 0024): o nome diz a altura, e o clique a acha onde ela aparece. Na do Mestre,
// também a régua, o aviso da condição que solta, a queda e a escalada no painel de pôr; na do jogador, a marca de quem sumiu lá em cima.

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { readMenu } from './gestos-do-tabuleiro.mjs';

const q = JSON.stringify;
/** Uma sala de 10 por 8 m, com teto de 3 m. O muro do fundo não tem topo. */
export const HOLDS_MAP = q({
  version: 7, nome: 'Sala com teto', fonte: 'Centelha', licenca: 'x', largura: 1000, altura: 800,
  regioes: [{ tipo: 'piso', pontos: [[0, 0], [1000, 0], [1000, 800], [0, 800]], teto: 300 }],
  beiras: [],
  muros: [
    { de: [100, 100], ate: [900, 100], espessura: 20, tapa: true },
    { de: [600, 100], ate: [600, 400], espessura: 20, tapa: true, topo: 220 },
  ],
});
/** Os eventos de uma pessoa embaixo (1), uma criatura em cada muro (2 e 3) e uma no teto (4). `body` é o corpo de uma peça das fixtures. */
export const holdsEvents = (body) => {
  const events = [];
  const add = (e) => events.push({ v: 1, seq: events.length + 1, ...e });
  const escalada = { batalha: 200, arranque: 0, corrida: 0, teto: true };
  add({ tipo: 'colocada', peca: 1, corpo: { ...body, pos: [400, 430], lado: 0, dono: 7 } });
  [
    [[250, 600], [300, 170], { em: 'parede', muro: 0, lado: 'direita', s: 200, z: 170, direcao: [0, 1] }],
    [[800, 600], [670, 300], { em: 'parede', muro: 1, lado: 'esquerda', s: 200, z: 120, direcao: [1, 1] }],
    [[400, 600], [400, 430], { em: 'teto', z: 300 }],
  ].forEach(([pos, destino, apoio], i) => {
    add({ tipo: 'colocada', peca: i + 2, corpo: { ...body, pos, raio: 60, lado: 1, dono: 'mestre', altura: 40, escalada } });
    add({ tipo: 'reposicionada', peca: i + 2, destino, apoio });
  });
  return q(events);
};

const shot = async (page, name) => {
  if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `apoios-${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
};
const NAMES = "[...document.querySelectorAll('.grid-nome')].filter((e) => !e.hidden).map((e) => e.dataset.nome)";

/** Os nomes à vista dizem `heights`, e o clique no corpo de cada uma das peças `ids` a escolhe. */
export async function checkHolds({ page, kit, heights, ids, screen, problem }) {
  await kit.show(page);
  for (let i = 0; i < 3; i += 1) await kit.frame(page);
  const names = await page.eval(NAMES);
  for (const h of heights) if (!names.some((n) => n.endsWith(` · ${h}`))) problem(`nenhum nome diz ${q(h)}: ${q(names)}`);
  await shot(page, screen);
  for (const id of ids) await kit.choose(page, id);
  return `${ids.length} escolhidas onde aparecem`;
}

const SHEET = "(() => { const p = document.getElementById('mesa-peca'); return p.hidden ? {} : Object.fromEntries([...p.querySelectorAll('dt')].map((e) => [e.textContent, e.nextElementSibling.textContent])); })()";

/** A sala do `holdsEvents` na tela do Mestre: a régua, as áreas, o aviso da condição que solta, o Cair e a queda. */
export async function checkMasterHolds({ page, kit, problem }) {
  const { ev, state, settle, seek, press } = kit;
  const ruler = () => ev(page, "(() => { const r = document.getElementById('mesa-regua'); return r.hidden ? null : r.dataset.nome; })()");
  const has = (what, got, parts) => { for (const p of parts) if (!got?.includes(p)) problem(`${what}: ${q(got)} não diz ${q(p)}`); };
  // a régua diz quem está fora do chão
  await kit.choose(page, 1);
  for (const [id, at] of [[2, 'alvo na parede, a 1,7 m do chão'], [4, 'alvo no teto, a 3 m do chão']]) {
    await seek(page, `peca(${id})`, (s) => s.sob === id);
    has(`a régua sobre a peça ${id}`, await ruler(), [at, 'com o alcance da peça']);
  }
  await shot(page, 'regua');
  // a explosão embaixo da peça do teto a pega, e a linha no chão passa por baixo dela
  const caught = async (tool, spot) => {
    await press(page, tool);
    await seek(page, `tela(${spot})`, (s) => s.sob === null);
    const s = await state(page);
    const ids = s.area?.pega.map(([k]) => s.pecas[k].id) ?? [];
    const text = s.area?.texto;
    await shot(page, tool);
    await press(page, tool);
    return { ids, text };
  };
  const burst = await caught('mesa-area-explosao', '400, 520');
  if (!burst.ids.includes(4)) problem(`a explosão embaixo dela: ${q(burst)}`);
  has('a explosão', burst.text, ['teto 3 m']);
  await kit.choose(page, 2);
  const line = await caught('mesa-area-linha', '400, 430');
  if (line.ids.includes(4)) problem(`a linha a 1,7 m pegou quem está no teto: ${q(line)}`);
  // o quadro, o aviso da condição e o gesto que derruba
  await kit.choose(page, 4);
  const sheet = await ev(page, SHEET);
  if (sheet['Fora do chão'] !== 'no teto, a 3 m do chão' || !sheet['Se empurrada']?.includes('Dificuldade 15') || sheet.Despenca) problem(`o quadro de quem está no teto: ${q(sheet)}`);
  const give = async (intent) => { await ev(page, `centelhaMesa.mandar(${q(q(intent))})`); await settle(page); return state(page); };
  let s = await give({ v: 2, tipo: 'marcar', peca: 4, condicao: 'paralisado', a_vista: true });
  has('o aviso da condição', s.registro.at(-1), ['no teto, a 3 m do chão', 'a condição Paralisado a solta', 'dê Cair, no menu da peça']);
  if (!(await ev(page, SHEET)).Despenca?.startsWith('Paralisado solta')) problem(`o quadro com a condição: ${q(await ev(page, SHEET))}`);
  if (!(await ev(page, NAMES)).some((n) => /teto(, a)? 3 m/.test(n))) problem(`a condição derrubou a peça sozinha: ${q(await ev(page, NAMES))}`);
  await shot(page, 'condicao');
  await kit.fromMenu(page, await seek(page, 'peca(4)', (now) => now.sob === 4), 'Cair');
  await settle(page);
  s = await state(page);
  has('a queda', s.registro.at(-1), ['caiu de 2,60 m, da parede ou do teto', 'A peça ficou Caída', 'Despenca, sem teste']);
  const after = await ev(page, SHEET);
  if (after['Fora do chão'] || after.Despenca) problem(`o quadro depois da queda: ${q(after)}`);
  if ((await ev(page, NAMES)).some((n) => /teto(, a)? 3 m/.test(n))) problem('a peça que caiu ainda está no teto');
  await shot(page, 'queda');
  return 'a régua, o aviso e a queda';
}

const WOLF = 'lobo';
const CLIMB = { batalha: 200, arranque: 200, corrida: 200, teto: true };
/** As respostas gravadas de pôr uma peça, com o lobo como se ele escalasse. */
export const climbingPlacings = () => {
  const all = JSON.parse(readFileSync(new URL('../../crates/centelha-fichas-wasm/tests/fixtures/por-peca.json', import.meta.url), 'utf8'));
  for (const r of all.respostas) if (r.pedido.origem.id === WOLF && r.resposta.peca) r.resposta.peca.numeros.escalada = CLIMB;
  return q(all);
};

/** A escalada no painel: só depois que a resposta a trouxe, e do jeito que o Mestre a deixou. */
export async function checkClimbPanel({ page, kit, problem }) {
  const { ev, state, settle } = kit;
  const row = () => ev(page, "(() => { const g = (id) => document.getElementById('mesa-por-escalada' + id); return g('-linha').hidden ? null : [g('').checked, g('-passo').value, g('-teto').checked]; })()");
  const set = (id, v) => ev(page, `(() => { const e = document.getElementById(${q(id)}); if (e.type === 'checkbox') e.checked = ${v === true}; else e.value = ${q(String(v))}; return true; })()`);
  const is = async (what, want) => {
    let got = await row();
    // as peças do Mestre são lidas de novo depois da resposta
    for (const end = Date.now() + 5000; q(got) !== q(want) && Date.now() < end;) { await kit.frame(page); got = await row(); }
    if (q(got) !== q(want)) problem(`a escalada ${what}: ${q(got)}, e não ${q(want)}`);
  };
  const wolf = { from: 'criatura', search: 'lobo', creature: WOLF, hidden: false };
  const sent = async (what, want) => {
    const ask = JSON.parse((await state(page)).intencoes.at(-1));
    if (ask.origem?.id !== WOLF || q(ask.escalada) !== q(want)) problem(`o pedido ${what}: ${q(ask)}`);
  };
  await kit.fillPlace(page, wolf);
  await is('antes de a resposta a trazer', null);
  await kit.place(page, wolf, [300, 380]);
  await sent('da primeira', undefined);
  await kit.fillPlace(page, wolf);
  await is('depois', [true, '200', true]);
  await ev(page, "document.getElementById('mesa-por-escalada-linha').scrollIntoView({ block: 'center', behavior: 'instant' }) ?? true");
  await shot(page, 'painel');
  await kit.fillPlace(page, { from: 'improvisada' });
  await is('na improvisada', null);
  await kit.fillPlace(page, wolf);
  await set('mesa-por-escalada-passo', 150);
  await set('mesa-por-escalada-teto', false);
  const two = await kit.place(page, wolf, [450, 380]);
  await sent('mudado', { batalha: 150, arranque: 150, corrida: 150, teto: false });
  await kit.choose(page, two?.id);
  const told = (await ev(page, SHEET))['Escala por Tick'];
  if (told !== '1,50 m, só na parede') problem(`o quadro da segunda: ${q(told)}`);
  await kit.fillPlace(page, wolf);
  await set('mesa-por-escalada', false);
  const three = await kit.place(page, wolf, [200, 380]);
  await sent('sem ela', null);
  await kit.choose(page, three?.id);
  if ((await ev(page, SHEET))['Escala por Tick']) problem('a peça sem escalada diz que escala');
  await settle(page);
  return 'a escalada vista, mudada e tirada';
}

/** O que a tela do jogador abre: uma criatura na parede e uma no teto, e depois as marcas delas. O teste `the_mark_keeps_the_support` o grava. */
export const PLAYER_HOLDS = JSON.parse(readFileSync(new URL('../../crates/centelha-grid-view/tests/fixtures/no-alto.json', import.meta.url), 'utf8'));

/** As marcas de quem sumiu na parede e no teto: o rótulo diz a altura, e fica lá em cima. */
export async function checkHoldMarks({ page, problem }) {
  const view = PLAYER_HOLDS.passos[1].vista;
  const marks = await page.eval("[...document.querySelectorAll('.jogador-marca')].map((e) => { const r = e.getBoundingClientRect(); return [e.dataset.nome, r.y + r.height, e.hidden]; })");
  const ends = ['na parede, a 2,5 m do chão', 'no teto, a 3 m do chão'];
  if (marks.length !== 2 || marks.some(([t], i) => !t.endsWith(ends[i]))) problem(`as marcas no alto: ${q(marks)}`);
  const top = await page.eval("document.getElementById('jogador-tela').getBoundingClientRect().y");
  for (const [i, m] of view.marcas.entries()) {
    const floor = JSON.parse(await page.eval(`centelhaJogador.tela(${m.pos[0]}, ${m.pos[1]})`));
    if (floor && !marks[i]?.[2] && !(marks[i]?.[1] < top + floor[1] - 20)) problem(`a marca ${i} está no chão: ${q([marks[i], top, floor])}`);
  }
  await shot(page, 'marcas');
  return 'as marcas no alto';
}

/** Um salão de 7 m de teto: um muro sem topo no meio, uma criatura nele e uma pessoa atrás. */
export const TALL_MAP = q({
  version: 7, nome: 'Salão alto', fonte: 'Centelha', licenca: 'x', largura: 1200, altura: 1000,
  regioes: [{ tipo: 'piso', pontos: [[0, 0], [1200, 0], [1200, 1000], [0, 1000]], teto: 700 }],
  beiras: [],
  muros: [{ de: [200, 500], ate: [1000, 500], espessura: 20, tapa: true }],
});
export const tallEvents = (body) => {
  const escalada = { batalha: 200, arranque: 0, corrida: 0, teto: true };
  const apoio = { em: 'parede', muro: 0, lado: 'direita', s: 400, z: 500, direcao: [0, 1] };
  return q([
    { tipo: 'colocada', peca: 1, corpo: { ...body, pos: [600, 380], lado: 0, dono: 7 } },
    { tipo: 'colocada', peca: 2, corpo: { ...body, pos: [600, 700], raio: 60, lado: 1, dono: 'mestre', altura: 40, escalada } },
    { tipo: 'reposicionada', peca: 2, destino: [600, 570], apoio },
  ].map((e, i) => ({ v: 1, seq: i + 1, ...e })));
};

/** O clique de quem escala em `at`: o aviso, a busca e o caminho à espera. Devolve o que se diz dele. */
const findWay = async ({ page, kit, until, at, by, what, problem }) => {
  await kit.tap(page, at);
  const done = `(() => { const s = JSON.parse(window.${kit.api}.estado()).escalar; return s.plano !== null && !s.procurando; })()`;
  await until(page, done, 10000);
  const plan = (await kit.state(page)).escalar.plano;
  if (!plan?.startsWith(by) || !/: \d+(,\d)? m, \d+ Ticks? no passo de Batalha$/.test(plan)) problem(`${what}: ${q(plan)}, e não ${q(by)}`);
  return plan;
};
const shownButtons = (ev, page, side) => ev(page, `['na-parede', 'no-teto', 'tracar'].filter((w) => !document.getElementById('${side}-' + w).hidden)`);

/** A sala do `holdsEvents` com a luta aberta: o clique no teto, na parede e no chão, a ordem e a linha dela; e quem não escala, como sempre. */
export async function checkMasterClimb({ page, kit, problem }) {
  const { ev, until, state, settle, press, tap, seek } = kit;
  const ask = async () => JSON.parse((await state(page)).intencoes.at(-1) ?? 'null');
  const buttons = async (what, want) => {
    const got = await shownButtons(ev, page, 'mesa');
    if (q(got) !== q(want)) problem(`os botões ${what}: ${q(got)}, e não ${q(want)}`);
  };
  await kit.show(page);
  await kit.choose(page, 4);
  await buttons('fora da luta', ['tracar']);
  await ev(page, `centelhaMesa.mandar(${q(q({ v: 1, tipo: 'iniciativa', rolagens: [1, 2, 3, 4].map((peca) => ({ peca, iniciativa: 12, d6: peca })) }))})`);
  await settle(page);
  await kit.choose(page, 1);
  await buttons('de quem não escala', ['tracar']);
  await kit.choose(page, 4);
  await buttons('de quem está no teto', ['na-parede', 'no-teto']);
  // o teto, pelo chão debaixo dele: o segundo clique no mesmo lugar manda
  await press(page, 'mesa-no-teto');
  const over = await seek(page, 'tela(250, 600)', (s) => s.chao !== null);
  await findWay({ page, kit, until, at: over, by: 'Pelo teto: ', what: 'o clique no teto', problem });
  await shot(page, 'teto-caminho');
  await tap(page, over);
  await settle(page);
  let order = await ask();
  if (order?.tipo !== 'ordem' || order.peca !== 4 || !q(order).includes('teto')) problem(`a ordem pelo teto: ${q(order)}`);
  if ((await state(page)).escalar.modo !== null) problem('o botão do teto ficou ligado depois da ordem');
  await shot(page, 'teto-ordem');
  // a parede, acima do desenho de sempre, e o botão que manda
  await kit.choose(page, 2);
  await press(page, 'mesa-na-parede');
  await kit.frame(page);
  await shot(page, 'parede-modo');
  const wall = await seek(page, 'muro(0)', (s) => s.muro === 0);
  await findWay({ page, kit, until, at: wall, by: 'Pela parede: ', what: 'o clique na parede', problem });
  await shot(page, 'parede-caminho');
  await kit.escape(page);
  let now = await state(page);
  if (now.escalar.plano !== null || now.escalar.modo !== 'parede') problem(`o Esc com o caminho: ${q(now.escalar)}`);
  await findWay({ page, kit, until, at: wall, by: 'Pela parede: ', what: 'o clique de novo', problem });
  await press(page, 'mesa-ir');
  await settle(page);
  order = await ask();
  if (order?.tipo !== 'ordem' || order.peca !== 2 || !q(order).includes('parede')) problem(`a ordem pela parede: ${q(order)}`);
  // da parede ao chão, sem botão nenhum
  await kit.choose(page, 3);
  const floor = await seek(page, 'tela(800, 600)', (s) => s.sob === null && s.chao !== null);
  await findWay({ page, kit, until, at: floor, by: 'Pela parede: ', what: 'o clique no chão', problem });
  await shot(page, 'descida-caminho');
  await kit.escape(page);
  now = await state(page);
  if (now.escalar.plano !== null) problem('o Esc não largou o caminho');
  return 'o clique no teto, na parede e no chão';
}

/** O muro alto com alguém nele: o que há atrás ainda se vê, e a pessoa se escolhe através da parte que subiu. */
export async function checkTallWall({ page, kit, problem }) {
  await kit.show(page);
  await kit.choose(page, 2);
  await shot(page, 'muro-alto');
  await kit.choose(page, 1);
  await shot(page, 'muro-alto-atras');
  if ((await kit.state(page)).escolhida !== 1) problem('a pessoa atrás do muro alto não se escolhe');
  return 'o muro de 7 m';
}

/** O que a tela do jogador de quem escala abre: o de antes, com o teto no mapa, e o de agora, em que ele chega com o chão visto. O teste `the_player_climbs_a_secret_as_a_wall` o grava. */
export const PLAYER_CLIMBS = JSON.parse(readFileSync(new URL('../../crates/centelha-grid-view/tests/fixtures/sobe.json', import.meta.url), 'utf8'));

/** A tela do jogador: o caminho pela parede, e o pedido que sai dele. `plays` dá os pedidos que o servidor recebeu. */
export async function checkPlayerClimb({ page, kit, ceiling, plays, problem }) {
  await kit.choose(page, 1);
  const got = await shownButtons((p, text) => p.eval(text), page, 'jogador');
  const want = ['na-parede', 'no-teto', 'tracar'];
  if (q(got) !== q(want)) problem(`os botões do jogador: ${q(got)}, e não ${q(want)}`);
  await kit.press(page, 'na-parede');
  const at = await kit.seek(page, 'muro(0)', (s) => s.muro === 0);
  await findWay({ page, kit, until: kit.until, at, by: 'Pela parede: ', what: 'o clique do jogador na parede', problem });
  await shot(page, `jogador-parede-${ceiling ? 'teto' : 'agora'}`);
  const was = plays().length;
  await kit.press(page, 'ir');
  for (let i = 0; i < 100 && plays().length === was; i += 1) await kit.frame(page);
  const sent = plays().at(-1)?.body;
  if (plays().length !== was + 1 || !sent?.includes('parede')) problem(`o pedido do jogador: ${q(sent)}`);
  return `o jogador na parede, com o teto ${ceiling ? 'no mapa' : 'na vista'}`;
}
