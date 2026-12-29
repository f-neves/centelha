// "Golpear…", no menu das duas telas do combate, e o "Ajustar…" do Mestre: a caixa de números abre no lugar do menu, diz o que
// falta, volta sem mandar nada, e manda um pedido só.

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readMenu } from './gestos-do-tabuleiro.mjs';

const q = JSON.stringify;
const BOX = "document.querySelector('.grid-pedir[data-numeros]')";

/**
 * A peça `me` está no Tick do Golpe, ao lado da porta fechada `wall`. `sent()`: os pedidos já mandados, em ordem. `title`: o do
 * menu. `master`: a tela é a do Mestre, e a prova segue pelo ajuste. `name`: o nome das imagens.
 */
export async function checkStrike({ page, kit, canvas, me, wall, sent, title, master, name, problem }) {
  const { ev, tap, escape, seek, settle, frame } = kit;
  if (!(await kit.choose(page, me))) return '';
  const at = await seek(page, `muro(${wall})`, (s) => s.muro === wall);
  if (!at) { problem('o ponteiro não achou a porta'); return ''; }
  const shot = async (what) => {
    if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `golpear-${name}-${what}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
  };
  const box = () => ev(page, `(() => {
    const b = ${BOX}; if (!b || b.hidden) return null;
    const r = b.getBoundingClientRect(), f = [...b.querySelectorAll('input, select')];
    return { text: b.textContent, fields: f.map((e) => e.value), on: f.indexOf(document.activeElement), inside: r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight, said: b.querySelector('[role=status]').textContent };
  })()`);
  const press = async (does) => {
    const b = await ev(page, `(() => { const r = ${BOX}.querySelector('[data-faz=${does}]').getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 }; })()`);
    await tap(page, b);
  };
  const write = (i, value) => ev(page, `(() => { const e = ${BOX}.querySelectorAll('input, select')[${i}]; if (e.tagName === 'SELECT') e.selectedIndex = ${value}; else e.value = ${q(String(value))}; })()`);
  const enter = async () => { for (const type of ['rawKeyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Enter', code: 'Enter', windowsVirtualKeyCode: 13 }); };
  const row = async (text) => {
    const m = await readMenu(page);
    const r = m?.rows.find((l) => l.text === text);
    if (!r || r.off || !r.hand) problem(`a linha ${text}: ${q(m)}`);
    return r;
  };
  const start = (await sent()).length;
  const still = async (why) => { await settle(page); if ((await sent()).length !== start) problem(`${why} mandou um pedido`); };
  const strike = async () => {
    await tap(page, at, 0, 'right');
    const r = await row('Golpear…');
    if (r) await tap(page, r);
    await frame(page);
    return r && box();
  };

  await tap(page, at, 0, 'right');
  const menu = await readMenu(page);
  if (menu?.title !== title) problem(`o título do menu: ${q(menu?.title)}`);
  await shot('menu');
  await escape(page);

  let b = await strike();
  if (!b) { problem('a caixa do golpe não abriu'); return ''; }
  await shot('caixa');
  if (q(b.fields) !== q(['', 'Escolha…', '0']) || b.on !== 0 || !b.inside) problem(`a caixa do golpe: ${q(b)}`);
  if (/absor|vida/i.test(b.text)) problem('a caixa do golpe fala da Absorção ou da Vida');
  // sem o dano, ela diz o que falta e fica
  await press('mandar');
  b = await box();
  if (!b?.said.startsWith('Dano rolado')) problem(`sem o dano: ${q(b)}`);
  await write(0, 14);
  await press('mandar');
  b = await box();
  if (b?.said !== 'Com o quê: escolha uma opção.') problem(`sem a arma: ${q(b)}`);
  await still('a caixa incompleta');
  // voltar, e o Esc, não mandam nada e devolvem o foco ao tabuleiro
  for (const [how, back] of [['Voltar', () => press('voltar')], ['o Esc', () => escape(page)]]) {
    if (!(await box())) await strike();
    await back();
    if (await box()) problem(`${how} não fechou a caixa`);
    if (!(await ev(page, `document.activeElement?.id === ${q(canvas)}`))) problem(`${how} não devolveu o foco ao tabuleiro`);
  }
  await still('voltar');
  await strike();
  await write(0, 14); await write(1, 2); await write(2, 2);
  await press('mandar');
  await settle(page);
  const all = (await sent()).slice(start);
  const want = { tipo: 'golpear_porta', peca: me, muro: wall, dano: 14, bonus: 2, arma: 'impacto', preco: null };
  const got = all[0] && Object.fromEntries(Object.keys(want).map((k) => [k, all[0][k]]));
  if (all.length !== 1 || q(got) !== q(want)) problem(`o golpe: ${q(all)}`);
  if (await box()) problem('a caixa ficou aberta depois do golpe');
  if (!master) return 'um golpe';

  // a linha do golpe: o que foi dito e a Vida que restou, com o botão que o desfaz enquanto ele é o último
  const blow = () => ev(page, `(() => {
    const r = [...document.querySelectorAll('#mesa-registro > .mesa-linha-aviso')].filter((e) => e.textContent.includes('golpeou')).at(-1);
    const b = r?.querySelector('.mesa-desfaz-golpe'); if (!b) return null;
    const c = b.getBoundingClientRect();
    return { text: r.firstChild.textContent, shown: !b.hidden && c.width > 0, x: c.x + c.width / 2, y: c.y + c.height / 2, inside: c.top >= 0 && c.bottom <= innerHeight };
  })()`);
  const says = /^.+ golpeou a porta com arma de impacto, dano 14 mais 2 de bônus: Vida 13 de 25\.$/;
  const told = await blow();
  if (!told?.shown || !told.inside || !says.test(told.text)) problem(`a linha do golpe: ${q(told)}`);
  await shot('linha');
  await tap(page, told);
  await settle(page);
  if (!(await ev(page, `document.activeElement?.id === ${q(canvas)}`))) problem('o botão do golpe sumiu com o foco nele, e o foco não foi ao tabuleiro');
  const undo = (await sent()).at(-1);
  if (undo.tipo !== 'desfazer') problem(`o botão da linha do golpe mandou ${q(undo)}`);
  if ((await blow())?.shown) problem('o golpe desfeito ainda oferece o Desfazer');
  await ev(page, "document.getElementById('mesa-refazer').click()");
  await settle(page);
  if (!(await blow())?.shown) problem('o golpe refeito não oferece o Desfazer');

  // o segundo menu, e os números da porta
  await tap(page, at, 0, 'right');
  await tap(page, await row('Ajustar…'));
  const adjust = await readMenu(page);
  if (adjust?.title !== 'Porta: tábuas, Absorção 4, Vida 13 de 25') problem(`o menu do ajuste: ${q(adjust)}`);
  await shot('ajustar');
  // um Enter de hábito não faz nada: o foco está na caixa, e não numa linha que age
  const before = (await sent()).length;
  await enter();
  await settle(page);
  if ((await sent()).length !== before || (await readMenu(page))?.title !== adjust?.title) problem('o Enter no segundo menu agiu');
  const lock = await row('Trancar');
  // o segundo toque rápido da linha de antes não vale: espera ele passar
  await new Promise((ok) => setTimeout(ok, 600));
  await tap(page, lock);
  await settle(page);
  const last = (await sent()).at(-1);
  if (last.tipo !== 'ajustar_porta' || last.feitio?.trancada !== true || last.resta !== 13) problem(`trancar pelo ajuste: ${q(last)}`);
  if ((await blow())?.shown) problem('com o ajuste depois dele, o golpe ainda oferece o Desfazer');
  await tap(page, at, 0, 'right');
  const now = await readMenu(page);
  if (now?.title !== 'Porta fechada · trancada · danificada') problem(`a porta trancada: ${q(now?.title)}`);
  await tap(page, await row('Ajustar…'));
  await new Promise((ok) => setTimeout(ok, 600));
  await tap(page, await row('Mudar a Absorção e a Vida…'));
  await frame(page);
  b = await box();
  if (q(b?.fields) !== q(['4', '25', '13']) || (await ev(page, `!!${BOX}.querySelector('.grid-menu-quem')`))) problem(`a caixa dos números: ${q(b)}`);
  // a porta muda com a caixa aberta: enquanto a mesa responde, nada sai nem se perde; depois, ela avisa antes de mandar
  await write(0, 5);
  const other = JSON.stringify({ ...last, feitio: { ...last.feitio, trancada: false } });
  await ev(page, `centelhaMesa.mandar(${q(other)}); ${BOX}.querySelector('[data-faz=mandar]').click()`);
  const held = await box();
  if (held?.fields[0] !== '5' || !held.said) problem(`a caixa com a mesa respondendo: ${q(held)}`);
  await settle(page);
  const count = (await sent()).length;
  await press('mandar');
  await settle(page);
  b = await box();
  if (!b?.said.startsWith('A porta mudou com a caixa aberta. Agora: tábuas, Absorção 4, Vida 13 de 25.') || b.fields[0] !== '5' || (await sent()).length !== count) problem(`a porta mudou com a caixa aberta: ${q(b)}`);
  await press('mandar');
  await settle(page);
  const set = (await sent()).at(-1);
  if (await box() || set.tipo !== 'ajustar_porta' || set.feitio?.trancada || set.resta !== 13 || (await sent()).length !== count + 1) problem(`os números da porta: ${q(set)}`);
  return 'um golpe e o ajuste';
}
