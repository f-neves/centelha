// "Passar pela janela", no menu das duas telas do combate. No mesmo nível, um clique. Com a queda, ou sem ver o chão do outro
// lado, a caixa pergunta antes: o foco nasce em ficar, e nem o segundo toque rápido, nem o Esc, nem ficar mandam nada.

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readMenu } from './gestos-do-tabuleiro.mjs';

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const PASS = 'Passar pela janela';
const STAY = 'Ficar deste lado';
const GO = 'Passar assim mesmo';

/**
 * A peça `me` está livre na luta, ao lado da janela aberta `wall`. `sent()`: os pedidos já mandados, em ordem. `how`: "nível",
 * "queda" (com o aviso `warning`) ou "alta". `name`: o nome das imagens.
 */
export async function checkWindow({ page, kit, me, wall, sent, how, warning, name, problem }) {
  const { tap, clickAt, quick, escape, seek, settle, frame } = kit;
  if (!(await kit.choose(page, me))) return '';
  const at = await seek(page, `muro(${wall})`, (s) => s.muro === wall);
  if (!at) { problem('o ponteiro não achou a janela'); return ''; }
  const shot = async (what) => {
    if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `janela-${name}-${what}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  };
  const open = async () => {
    await tap(page, at, 0, 'right');
    const menu = await readMenu(page);
    const row = menu?.rows.find((l) => l.text === PASS);
    if (menu?.title !== 'Janela aberta' || !row) problem(`o menu da janela: ${JSON.stringify(menu)}`);
    return row;
  };
  const start = (await sent()).length;
  const still = async (why) => { await settle(page); if ((await sent()).length !== start) problem(`${why} mandou um pedido`); };
  const went = async (why) => {
    await settle(page);
    const all = (await sent()).slice(start);
    const o = all[0]?.ordem;
    if (all.length !== 1 || all[0].peca !== me || o?.tipo !== 'usar' || o.muro !== wall || o.acao !== 'passar' || o.pontos.length) problem(`${why}: ${JSON.stringify(all)}`);
  };

  const row = await open();
  if (!row) return '';
  await shot(how);
  if (how === 'alta') {
    if (!row.off || !row.price?.startsWith('É alta demais')) problem(`a janela alta: ${JSON.stringify(row)}`);
    await tap(page, row);
    if (!(await readMenu(page))) problem('a linha apagada fechou o menu');
    await escape(page);
    await still('a linha apagada');
    return 'a alta fica apagada';
  }
  if (row.off || row.price !== '2 Ticks') problem(`a linha da janela: ${JSON.stringify(row)}`);
  if (how === 'nível') {
    await tap(page, row);
    if (await readMenu(page)) problem('sem queda, a caixa perguntou');
    await went('no mesmo nível');
    return 'um clique';
  }

  // a pergunta: o aviso, e o foco em ficar
  const asks = async () => {
    const line = await open();
    if (!line) return null;
    await tap(page, line);
    const m = await readMenu(page);
    if (m?.title !== warning || m.who !== PASS || JSON.stringify(m.rows.map((l) => [l.text, l.price, l.focus])) !== JSON.stringify([[STAY, null, true], [GO, '2 Ticks', false]])) problem(`a pergunta: ${JSON.stringify(m)}`);
    return m;
  };
  await escape(page);
  // o segundo toque rápido, no lugar da linha de antes
  const line = await open();
  if (!line) return '';
  await quick(page, 'o segundo toque rápido', { on: 'click', late: true }, clickAt(page, line), clickAt(page, line, 2));
  if (!(await readMenu(page))) problem('o segundo toque rápido fechou a pergunta');
  await still('o segundo toque rápido');
  await shot('pergunta');
  await escape(page);
  if (await readMenu(page)) problem('o Esc não fechou a pergunta');
  await still('o Esc da pergunta');
  const m = await asks();
  if (!m) return '';
  await sleep(600);
  await tap(page, m.rows[0]);
  if (await readMenu(page)) problem('ficar não fechou a pergunta');
  await still('ficar deste lado');
  const again = await asks();
  if (!again) return '';
  await sleep(600);
  await frame(page);
  await tap(page, again.rows[1]);
  await went('passar assim mesmo');
  return 'a pergunta antes da queda';
}
