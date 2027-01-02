// Os objetos do mapa nas duas telas do combate: o Mestre os põe, tomba, move e quebra pelo menu, e o jogador lê só o que se vê.

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readMenu } from './gestos-do-tabuleiro.mjs';

const q = JSON.stringify;
/** O mapa da versão 6 das fixtures: a mesa em (400, 290), o barril em (710, 450) e o caixote em (890, 875). */
export const OBJECTS_MAP = readFileSync(new URL('../../crates/centelha-grid/tests/fixtures/mesa/mapa-objetos.json', import.meta.url), 'utf8');
/** Troca o mapa da fixture (ou outro arquivo dela) pelo `text`, antes de a página abrir. */
export const swapMap = (text, file = 'mapa.json') => `{ const get = window.fetch; window.fetch = (...a) => String(a[0]?.url ?? a[0]).split('?')[0].endsWith('/fixtures/${file}') ? Promise.resolve(new Response(${q(text)}, { headers: { 'content-type': 'application/json' } })) : get.apply(window, a); }`;

const shot = async (page, name) => {
  if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `objetos-${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
};

const BOX = "document.querySelector('.grid-pedir[data-numeros]')";
/** "Golpear…" no objeto sob `spot`, com a peça já escolhida: a caixa chama-se `title`, não diz nada do Mestre, e manda 14 de machado. */
async function strike({ page, kit, spot, title, problem }) {
  const { ev, tap, frame, settle } = kit;
  await tap(page, spot, 0, 'right');
  const m = await readMenu(page);
  const line = m?.rows[0];
  if (line?.text !== 'Golpear…' || line.off) { problem(`a linha do golpe no objeto: ${q(m)}`); return; }
  await tap(page, line);
  await frame(page);
  const text = await ev(page, `${BOX}?.textContent ?? ''`);
  if (!text.includes(title) || /absor|vida|\bkg\b/i.test(text)) problem(`a caixa do golpe no objeto: ${q(text)}`);
  const go = await ev(page, `(() => { const b = ${BOX}, f = b.querySelectorAll('input, select'); f[0].value = '14'; f[1].selectedIndex = 1; const r = b.querySelector('[data-faz=mandar]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  await tap(page, go);
  await settle(page);
  if (await ev(page, `!!${BOX} && !${BOX}.hidden`)) problem('a caixa ficou aberta depois do golpe no objeto');
}
/** O golpe que o [`strike`] manda da peça `peca` no contorno `pontos`. */
const blowOf = (peca, pontos) => ({ tipo: 'golpear_objeto', peca, pontos, dano: 14, bonus: 0, arma: 'machado', preco: null });

/** A tela do Mestre, no combate novo do [`OBJECTS_MAP`]: cada linha do menu manda uma intenção só, e o registro diz o que mudou. */
export async function checkMasterObjects({ page, kit, problem }) {
  const { state, point, hover, tap, settle, escape, fromMenu, pickLine } = kit;
  const at = async (x, y) => (await point(page, `tela(${x}, ${y})`)) ?? (problem(`(${x}, ${y}) está fora da tela`), { x: 2, y: 2 });
  let count = (await state(page)).intencoes.length;
  const sent = async (want, line) => {
    await settle(page);
    const s = await state(page);
    const now = s.intencoes.slice(count).map((t) => JSON.parse(t));
    count = s.intencoes.length;
    if (now.length !== 1 || Object.entries(want).some(([k, v]) => q(now[0][k]) !== q(v))) problem(`era para sair ${q(want)}, e saiu ${q(now)}`);
    if (s.registro.at(-1) !== line) problem(`o registro diz ${q(s.registro.at(-1))}, e não ${q(line)}`);
  };
  const rows = async (spot) => {
    await tap(page, spot, 0, 'right');
    const m = await readMenu(page);
    await escape(page);
    return m && [m.title, m.rows.map((r) => r.text)];
  };

  const menu = q(await rows(await at(400, 290)));
  const want = q(['Mesa: 40 kg, Absorção 2, Vida 20', ['Mover para…', 'Girar um oitavo de volta', 'Tombar para…', 'Quebrar', 'Mudar a Vida…', 'Tirar do mapa']]);
  if (menu !== want) problem(`o menu da mesa: ${menu}`);
  await shot(page, 'mestre');

  // tombar pede o lado: a prévia responde, e o Esc desiste sem mandar nada
  await fromMenu(page, await at(400, 290), 'Tombar para…');
  await escape(page);
  await settle(page);
  if ((await state(page)).intencoes.length !== count) problem('desistir de tombar mandou um pedido');
  await fromMenu(page, await at(400, 290), 'Tombar para…');
  const seen = (await hover(page, await at(250, 290))).previa;
  if (!seen?.ok) problem(`a prévia de tombar: ${q(seen)}`);
  await tap(page, await at(250, 290));
  await settle(page);
  // o lado é o do clique, que cai num ponto inteiro da tela: para oeste, com a folga desse arredondamento
  const side = JSON.parse((await state(page)).intencoes.at(-1) ?? '{}').tombado;
  if (!(side?.[0] < 0 && Math.abs(side[1]) * 20 <= -side[0])) problem(`a mesa não tombou para oeste: ${q(side)}`);
  await sent({ tipo: 'ajustar_objeto', objeto: 0, tombado: side, resta: null }, 'Mesa: no chão, de lado, sem estrago.');
  await shot(page, 'tombada');

  await fromMenu(page, await at(890, 875), 'Quebrar');
  await sent({ tipo: 'ajustar_objeto', objeto: 2, resta: 0 }, 'Caixote ou baú: em pedaços.');
  await fromMenu(page, await at(200, 800), 'Pôr um objeto…');
  // a segunda página do menu não lê o segundo toque de um clique duplo
  await new Promise((ok) => setTimeout(ok, 750));
  await pickLine(page, 'Cadeira');
  await sent({ tipo: 'por_objeto' }, 'Cadeira: de pé, sem estrago.');
  await fromMenu(page, await at(200, 800), 'Tirar do mapa');
  await sent({ v: 2, tipo: 'tirar_objeto', objeto: 3 }, 'Objeto fora de jogo.');

  // a peça ao lado do barril o golpeia: o registro diz a conta, e o botão da linha a desfaz
  const { corpo } = JSON.parse(readFileSync(new URL('../../crates/centelha-grid/tests/fixtures/mesa/cenario-objetos/01-por-a-peca-1.json', import.meta.url), 'utf8')).intencao;
  await kit.ev(page, `centelhaMesa.mandar(${q(q({ v: 1, tipo: 'por', peca: 1, corpo: { ...corpo, pos: [640, 450] } }))})`);
  await settle(page);
  count = (await state(page)).intencoes.length;
  if (!(await kit.choose(page, 1))) return '';
  const barrel = JSON.parse(OBJECTS_MAP).objetos[1].pontos;
  await strike({ page, kit, spot: await at(710, 450), title: 'Golpear: barril', problem });
  const said = (await state(page)).registro.at(-1);
  if (!said.endsWith(' golpeou barril com machado, dano 14: Vida 15 de 25.')) problem(`o registro do golpe: ${q(said)}`);
  await sent(blowOf(1, barrel), said);
  await shot(page, 'golpe');
  const undo = `[...document.querySelectorAll('#mesa-registro > .mesa-linha-aviso')].filter((e) => e.textContent.includes('golpeou barril')).at(-1)?.querySelector('.mesa-desfaz-golpe')`;
  const button = await kit.ev(page, `(() => { const b = ${undo}; if (!b || b.hidden) return null; const r = b.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
  if (!button) { problem('a linha do golpe no objeto não tem o botão de desfazer'); return ''; }
  await tap(page, button);
  await settle(page);
  const last = JSON.parse((await state(page)).intencoes.at(-1));
  if (last.tipo !== 'desfazer') problem(`o botão da linha do golpe mandou ${q(last)}`);
  await tap(page, await at(710, 450), 0, 'right');
  const back = await readMenu(page);
  if (back?.title !== 'Barril: 100 kg, Absorção 4, Vida 25') problem(`o barril depois de desfazer: ${q(back?.title)}`);
  await escape(page);
  return 'a mesa tombou, o caixote quebrou, a cadeira entrou e saiu, e o golpe no barril se desfez';
}

/** A tela do jogador: o menu do objeto só diz o que se vê, e nada na página diz o que é do Mestre. `me`: a peça dele. `spots`: `[x, y, título]`. */
export async function checkPlayerObjects({ page, kit, me, spots, sent, problem }) {
  const { point, tap, escape, ev } = kit;
  if (!(await kit.choose(page, me))) return '';
  const start = await sent();
  for (const [x, y, title] of spots) {
    const spot = await point(page, `tela(${x}, ${y})`);
    if (!spot) { problem(`(${x}, ${y}) está fora da tela`); continue; }
    await tap(page, spot, 0, 'right');
    const m = await readMenu(page);
    const got = m?.title ?? null;
    if (got !== title || m?.rows.some((r) => r.master)) problem(`o menu em (${x}, ${y}): ${q([got, m?.rows.map((r) => r.text)])}, e não ${q(title)}`);
    if (await ev(page, "/absor|\\bkg\\b|carvalho|ferragens/i.test(document.querySelector('.grid-menu')?.textContent ?? '')")) problem(`o menu em (${x}, ${y}) diz o que é do Mestre`);
    await escape(page);
  }
  await shot(page, 'jogador');
  if ((await sent()) !== start) problem('olhar um objeto mandou um pedido');
  return `${spots.length} objetos lidos`;
}

/** O jogador golpeia o objeto `object` da vista dele, com a peça `me`: sai um pedido só, pelo contorno que a vista deu. */
export async function checkPlayerBlow({ page, kit, me, object, title, sent, problem }) {
  if (!(await kit.choose(page, me))) return '';
  const start = (await sent()).length;
  const [x, y] = [0, 1].map((k) => Math.round(object.pontos.reduce((n, p) => n + p[k], 0) / object.pontos.length));
  await strike({ page, kit, spot: await kit.point(page, `tela(${x}, ${y})`), title, problem });
  const all = (await sent()).slice(start), want = blowOf(me, object.pontos);
  const got = all[0] && Object.fromEntries(Object.keys(want).map((k) => [k, all[0][k]]));
  if (all.length !== 1 || q(got) !== q(want)) problem(`o golpe do jogador no objeto: ${q(all)}`);
  await shot(page, 'golpe-jogador');
  return 'um golpe na mesa';
}
