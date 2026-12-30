// Os objetos do mapa nas duas telas do combate: o Mestre os põe, tomba, move e quebra pelo menu, e o jogador lê só o que se vê.

import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readMenu } from './gestos-do-tabuleiro.mjs';

const q = JSON.stringify;
/** O mapa da versão 6 das fixtures: a mesa em (400, 290), o barril em (710, 450) e o caixote em (890, 875). */
export const OBJECTS_MAP = readFileSync(new URL('../../crates/centelha-grid/tests/fixtures/mesa/mapa-objetos.json', import.meta.url), 'utf8');
/** Troca o mapa da fixture pelo `text`, antes de a página abrir. */
export const swapMap = (text) => `{ const get = window.fetch; window.fetch = (...a) => String(a[0]?.url ?? a[0]).split('?')[0].endsWith('/fixtures/mapa.json') ? Promise.resolve(new Response(${q(text)}, { headers: { 'content-type': 'application/json' } })) : get.apply(window, a); }`;

const shot = async (page, name) => {
  if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `objetos-${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
};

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
  await sent({ tipo: 'ajustar_objeto', objeto: 0, tombado: [-1, 0], resta: null }, 'Mesa: no chão, de lado, sem estrago.');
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
  return 'a mesa tombou, o caixote quebrou, a cadeira entrou e saiu';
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
