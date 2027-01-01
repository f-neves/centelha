// "Outra coisa…" nas duas telas do combate (CONTRACTS, "O pedido de outra coisa"): o servidor de mentira dos pedidos, e as provas
// de quem joga e do Mestre. O texto dos pedidos e das respostas tem marcação de propósito: ele entra como texto, nunca como HTML.

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { readMenu } from './gestos-do-tabuleiro.mjs';

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
// nas imagens (`FOTOS`), o texto vai limpo
const HTML = process.env.FOTOS ? '' : '<img src=x onerror="window.__injetado=1"><b>já</b>';
const NO_HTML = "!window.__injetado && !document.querySelector('.pedido img, .pedido-texto span *, .pedido-resposta span *, #mesa-registro b, #mesa-registro img')";
const PHONE = { width: 390, height: 664, deviceScaleFactor: 1, mobile: true };
const DESKTOP = { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false };

const installed = new WeakMap();

/** Os pedidos de cada combate. `of(id)`: a lista, os gestos que chegaram, e as respostas de propósito dos próximos. */
export function installFakePetitions(fakeAuth) {
  if (installed.has(fakeAuth)) return installed.get(fakeAuth);
  const combats = new Map();
  const of = (id) => {
    if (!combats.has(id)) combats.set(id, { list: [], calls: [], next: [], reads: 0 });
    return combats.get(id);
  };
  const FIRST = { first: true };
  const missing = { status: 500, json: { code: 'P0002', details: null, hint: null, message: 'pedido_inexistente' } };
  const rpc = (name, f) => fakeAuth.route('POST', (p) => p === `/rest/v1/rpc/${name}`, async ({ entry, session }) => {
    if (!session) return { status: 401, json: { code: 'PGRST301', message: 'JWT expired' } };
    const args = JSON.parse(entry.body);
    return f(of(args.p_combate), args);
  }, FIRST);
  const change = (p, what) => Object.assign(p, what);
  // `hold`: a promessa que segura a resposta; `fail`: o erro que a leitura dá
  rpc('grid_pedidos', async (c) => {
    c.reads += 1;
    if (c.hold) await c.hold;
    if (c.fail) return { status: c.fail, json: { message: 'de propósito' } };
    const open = c.list.filter((p) => ['esperando', 'proposto'].includes(p.estado));
    return { status: 200, json: [...open, ...c.list.filter((p) => !open.includes(p)).reverse()] };
  });
  rpc('grid_cancelar_pedido', (c, { p_id }) => {
    c.calls.push(['desistir', p_id]);
    const p = c.list.find((q) => q.id === p_id);
    return p ? { status: 200, json: change(p, { estado: 'cancelado' }) } : missing;
  });
  rpc('grid_responder_pedido', (c, a) => {
    c.calls.push([a.p_gesto, a.p_proposta, a.p_regua, a.p_resposta]);
    const p = c.list.find((q) => q.id === a.p_id);
    if (!p) return missing;
    // o gesto sobre outra proposta não vale: volta o pedido como ele está
    if (p.proposta === a.p_proposta) {
      if (a.p_gesto === 'recusar') change(p, { estado: 'recusado', resposta: a.p_resposta });
      if (a.p_gesto === 'de_graca') change(p, { estado: 'aceito', resposta: a.p_resposta });
      const same = p.estado === 'proposto' && JSON.stringify([p.regua, p.resposta]) === JSON.stringify([a.p_regua, a.p_resposta ?? null]);
      if (a.p_gesto === 'preco' && !same) change(p, { estado: 'proposto', regua: a.p_regua, resposta: a.p_resposta, proposta: p.proposta + 1 });
      if (a.p_gesto === 'retirar') change(p, { estado: 'esperando', regua: null, resposta: null, proposta: p.proposta + 1 });
    }
    return { status: 200, json: p };
  });
  const act = (acao, f) => fakeAuth.route('POST', (p, q) => p === '/functions/v1/mesa-intencao' && q?.acao === acao, async ({ entry, session }) => {
    if (!session) return { status: 401, json: { erro: 'jwt_invalido' } };
    return f(of(entry.query.combate), entry);
  }, FIRST);
  act('pedir', async (c, { query, body }) => {
    c.calls.push(['pedir', query.id, body]);
    if (c.hold) await c.hold;
    const out = c.next.shift();
    if (out) return { status: 200, json: out };
    let p = c.list.find((q) => q.id === query.id);
    if (!p) {
      const { peca, ponto, texto } = JSON.parse(body);
      p = petition(query.id, { peca, ponto, texto });
      c.list.push(p);
    }
    return { status: 200, json: { ok: true, pedido: p } };
  });
  act('confirmar', (c, { query, body }) => {
    c.calls.push(['confirmar', Number(query.proposta), body || null]);
    const p = c.list.find((q) => q.id === query.id);
    // o Mestre trocou o preço no meio do caminho
    const other = c.next.shift();
    if (other) change(p, other);
    const ok = p.estado === 'proposto' && p.proposta === Number(query.proposta);
    if (ok) change(p, { estado: 'aceito' });
    return { status: 200, json: { ok, pedido: p } };
  });
  const control = { of };
  installed.set(fakeAuth, control);
  return control;
}

/** Um pedido, como o banco o guarda. */
export const petition = (id, more) => ({ id, peca: 1, ponto: [0, 0], texto: '', estado: 'esperando', resposta: null, regua: null, proposta: 0, peca_fora: false, criado_em: '2026-12-27T10:00:00Z', mudou_em: '2026-12-27T10:00:00Z', ...more });

/** Segura as respostas até se chamar o que ela devolve. */
export function holdAnswers(c) {
  let free;
  c.hold = new Promise((ok) => { free = ok; });
  return () => { c.hold = null; free(); };
}

/** A página lê os pedidos agora, como quando a aba volta a ficar à vista. */
const READ_NOW = "document.dispatchEvent(new Event('visibilitychange'))";

/** A leitura que falha: a frase de cada caso, e a de depois, quando ela volta a dar certo. */
async function failedReadings({ page, ev, must, c, said, calm }) {
  for (const [status, phrase] of [[500, 'tenta de novo sozinha'], [401, 'entre de novo']]) {
    c.fail = status;
    await ev(page, READ_NOW);
    await must(`a leitura com o erro ${status}`, `document.getElementById('${said}').textContent.startsWith('Não deu para ler') && document.getElementById('${said}').textContent.includes('${phrase}')`);
  }
  c.fail = 0;
  await ev(page, READ_NOW);
  await must('a leitura que voltou', `document.getElementById('${said}').textContent === '${calm}'`);
}

/** O que as duas provas dividem. */
function hands({ page, kit, name, problem }) {
  const { ev, frame } = kit;
  const until = async (expr, ms = 8000) => { for (const end = Date.now() + ms; Date.now() < end; await sleep(40)) if (await ev(page, expr)) return true; return false; };
  return {
    until,
    must: async (why, expr, ms) => { if (await until(expr, ms)) return true; problem(`${why}: ${JSON.stringify(await ev(page, "[...document.querySelectorAll('.pedido, .pedidos-fala, .grid-pedir-fala')].map((e) => e.innerText)"))}`); return false; },
    shot: async (what) => { if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `outra-coisa-${name}-${what}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64')); },
    type: async (text) => { await page.send('Input.insertText', { text }); await frame(page); },
    esc: async () => { for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: 'Escape', code: 'Escape', windowsVirtualKeyCode: 27 }); await frame(page); },
    /** O clique de verdade, no meio do elemento. */
    click: async (expr) => {
      await ev(page, `${expr}?.scrollIntoView({ block: 'nearest', behavior: 'instant' })`);
      await frame(page);
      const at = await ev(page, `(() => { const e = ${expr}; if (!e) return null; const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2; return e.contains(document.elementFromPoint(x, y)) ? { x, y } : null; })()`);
      if (!at) { problem(`${expr} não está à mão`); return; }
      for (const type of ['mousePressed', 'mouseReleased']) await page.send('Input.dispatchMouseEvent', { type, ...at, button: 'left', clickCount: 1, buttons: type === 'mousePressed' ? 1 : 0 });
      await frame(page);
    },
    noHtml: async () => { if (!(await ev(page, NO_HTML))) problem('o texto de uma pessoa virou HTML'); },
  };
}

/** Na linha `i`, o botão que faz `does`. */
const button = (i, does) => `document.querySelectorAll('.pedido')[${i}]?.querySelector('[data-faz="${does}"]')`;
const state = (i) => `document.querySelectorAll('.pedido')[${i}]?.querySelector('.pedido-estado').textContent`;
const seen = (b) => `(${b} && getComputedStyle(${b}).visibility === 'visible' && !${b}.hidden)`;

/** `me`: a peça de quem joga; `other`: a de outro; `c`: os pedidos no servidor de mentira. */
export async function checkPlayerAsk({ page, kit, me, other, c, sent, problem }) {
  const { ev, frame, tap, seek } = kit;
  const { must, shot, type, esc, click, noHtml } = hands({ page, kit, name: 'jogador', problem });
  const section = "document.getElementById('jogador-pedidos')";
  if (!(await ev(page, `${section}.hidden`))) problem('sem pedido, a seção dele está à vista');
  // o menu da peça de outro, do chão e da própria peça têm a linha, no fim
  const menuAt = async (n) => { const at = await seek(page, `peca(${n})`, (s) => s.sob === n); if (at) await tap(page, at, 0, 'right'); return readMenu(page); };
  // sem nenhuma escolhida, a da própria peça já tem a linha
  if ((await kit.state(page)).escolhida !== null) problem('há peça escolhida antes da hora');
  const alone = await menuAt(me);
  if (alone?.rows.at(-1)?.text !== 'Outra coisa…') problem(`o menu da própria peça, sem a escolher: ${JSON.stringify(alone?.rows.map((r) => r.text))}`);
  await esc();
  if (!(await kit.choose(page, me))) return '';
  const start = await sent();
  const own = await menuAt(me);
  if (own?.rows.at(-1)?.text !== 'Outra coisa…') problem(`o menu da própria peça: ${JSON.stringify(own?.rows.map((r) => r.text))}`);
  await esc();
  let row = (await menuAt(other))?.rows.at(-1);
  if (row?.text !== 'Outra coisa…' || row.off) { problem(`a última linha do menu: ${JSON.stringify(row)}`); return ''; }
  await tap(page, row);
  const BOX = "document.querySelector('.grid-pedir:not([data-numeros])')";
  if (!(await must('a caixa não abriu com o foco no texto', `!${BOX}.hidden && document.activeElement === ${BOX}.querySelector('textarea')`))) return '';
  const send = `${BOX}.querySelector('[data-faz=pedir]')`;
  if (!(await ev(page, `${send}.disabled`))) problem('sem texto, dá para pedir');
  const text = `Subo na mesa e pulo nas costas dele ${HTML}`;
  await type(text);
  if (await ev(page, `${send}.disabled`)) problem('com texto, não dá para pedir');
  if (!(await ev(page, `${BOX}.textContent.includes('${text.length} de 300 letras')`))) problem('a conta das letras');
  await shot('caixa');
  // o Esc fecha só a caixa, e o texto fica para quando ela abrir de novo
  await esc();
  if (!(await ev(page, `${BOX}.hidden`)) || (await kit.state(page)).escolhida !== me) problem('o Esc da caixa não a fechou, ou soltou a peça');
  row = (await menuAt(other))?.rows.at(-1);
  await tap(page, row);
  if ((await ev(page, `${BOX}.querySelector('textarea').value`)) !== text) problem('o texto escrito se perdeu');
  // a recusa deixa a caixa como está; o mesmo pedido vai de novo com o mesmo id
  c.next.push({ recusa: 'sem_a_peca', frase: 'Esta peça não é sua agora.' });
  await click(send);
  await must('a recusa do pedido', `!${BOX}.hidden && ${BOX}.querySelector('.grid-pedir-fala').textContent.includes('Esta peça não é sua agora')`);
  await click(send);
  if (!(await must('o pedido não apareceu', `${BOX}.hidden && !${section}.hidden && ${state(0)} === 'Esperando a resposta do Mestre.'`))) return '';
  const asks = c.calls.filter((k) => k[0] === 'pedir');
  const body = JSON.parse(asks[0][2]);
  if (asks.length !== 2 || asks[0][1] !== asks[1][1] || asks[0][2] !== asks[1][2]) problem(`os pedidos que saíram: ${JSON.stringify(asks)}`);
  if (Object.keys(body).join() !== 'peca,ponto,texto' || body.peca !== me || body.texto !== text || !body.ponto.every(Number.isInteger)) problem(`o corpo do pedido: ${JSON.stringify(body)}`);
  await noHtml();
  if (await ev(page, seen(button(0, 'confirmar')))) problem('dá para confirmar sem preço');
  // com um aberto, a linha se apaga
  row = (await menuAt(other))?.rows.at(-1);
  if (!row?.off || !row.price) problem(`com um pedido aberto, a linha: ${JSON.stringify(row)}`);
  await esc();
  // o preço chega sozinho: nada muda de lugar, o foco fica onde estava, e o clique que já vinha não confirma
  await ev(page, `${button(0, 'desistir')}.focus()`);
  const where = `(() => { const r = ${button(0, 'desistir')}.getBoundingClientRect(); return [r.x, r.y + scrollY].map(Math.round).join(); })()`;
  const was = await ev(page, where);
  await ev(page, `new MutationObserver((_, o) => { o.disconnect(); const b = ${button(0, 'confirmar')}; b.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })); setTimeout(() => b.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))); }).observe(document.querySelector('.pedido-estado'), { childList: true, characterData: true, subtree: true })`);
  Object.assign(c.list[0], { estado: 'proposto', regua: [2, 1, 1], proposta: 1, resposta: `Teste de Acrobacia ${HTML}` });
  if (!(await must('o preço não chegou', `${state(0)} === 'O Mestre pôs um preço: 4 Ticks (2 de Preparo, 1 de Ação e 1 de Recuperação).'`))) return '';
  if ((await ev(page, where)) !== was) problem(`o preço que chegou levou o botão de ${was} a ${await ev(page, where)}`);
  if (!(await ev(page, `document.activeElement === ${button(0, 'desistir')}`))) problem('o preço que chegou mexeu no foco');
  await must('o clique que já vinha', "document.getElementById('jogador-pedidos-fala').textContent.includes('acabou de mudar')");
  if (c.calls.some((k) => k[0] === 'confirmar')) problem('o clique que já vinha confirmou um preço que ninguém leu');
  await noHtml();
  await sleep(700);
  await shot('preco');
  await phone(page, async () => { await ev(page, `${section}.scrollIntoView({ block: 'center', behavior: 'instant' })`); await sleep(300); await shot('preco-celular'); });
  // o preço trocado tira o foco do Confirmar: um Enter não aceita o que ninguém leu
  await ev(page, `${button(0, 'confirmar')}.focus()`);
  Object.assign(c.list[0], { regua: [4, 1, 1], proposta: 2 });
  await ev(page, READ_NOW);
  if (await must('o preço trocado', `${state(0)}.includes('6 Ticks')`) && !(await ev(page, `document.activeElement === document.querySelector('.pedido-estado')`))) problem('com o preço trocado, o foco ficou no Confirmar');
  await failedReadings({ page, ev, must, c, said: 'jogador-pedidos-fala', calm: '' });
  await sleep(700);
  // o Mestre troca o preço enquanto o Confirmar vai: nada se declara
  c.next.push({ regua: [3, 1, 1], proposta: 3 });
  await click(button(0, 'confirmar'));
  await must('o preço que mudou', `${state(0)}.includes('5 Ticks') && document.getElementById('jogador-pedidos-fala').textContent.includes('nada foi declarado')`);
  await sleep(700);
  await click(button(0, 'confirmar'));
  await must('o preço confirmado', `${state(0)}.startsWith('Aceito: a ação foi declarada, por 5 Ticks')`);
  if (!(await ev(page, `document.activeElement === document.querySelector('.pedido-estado')`))) problem('o botão que sumiu largou o foco');
  const confirms = c.calls.filter((k) => k[0] === 'confirmar');
  if (JSON.stringify(confirms) !== JSON.stringify([['confirmar', 2, null], ['confirmar', 3, null]])) problem(`os Confirmar: ${JSON.stringify(confirms)}`);
  // outro pedido, do celular, e a desistência
  await phone(page, async () => {
    await kit.show(page);
    row = (await menuAt(me))?.rows.at(-1);
    if (row) await tap(page, row);
    const box = await ev(page, `(() => { const r = ${BOX}.getBoundingClientRect(); return !${BOX}.hidden && r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight && [...${BOX}.querySelectorAll('.btn')].every((b) => b.offsetHeight >= 44); })()`);
    if (!box) problem('no celular, a caixa não está inteira na janela, com os botões à mão');
    await type('Empurro a estante');
    await shot('caixa-celular');
    await click(send);
    await must('o segundo pedido', `document.querySelectorAll('.pedido').length === 2 && ${state(1)}.startsWith('Esperando')`);
  });
  await sleep(700);
  await click(button(1, 'desistir'));
  await must('a desistência', `${state(1)} === 'Cancelado.'`);
  // o que se escreve enquanto o pedido vai fica: a resposta é a do texto que saiu
  await kit.show(page);
  row = (await menuAt(me))?.rows.at(-1);
  if (row) await tap(page, row);
  await type('Derrubo a mesa');
  const free = holdAnswers(c);
  await click(send);
  await ev(page, `${BOX}.querySelector('textarea').focus()`);
  await type(' e corro');
  free();
  await must('o terceiro pedido', `document.querySelectorAll('.pedido').length === 3 && ${state(2)}.startsWith('Esperando')`);
  if (!(await ev(page, `!${BOX}.hidden && ${BOX}.querySelector('textarea').value === 'Derrubo a mesa e corro' && ${BOX}.querySelector('.grid-pedir-fala').textContent.includes('Este texto, não')`))) problem('a resposta do pedido apagou o que se escrevia');
  await esc();
  await sleep(700);
  await click(button(2, 'desistir'));
  await must('a outra desistência', `${state(2)} === 'Cancelado.'`);
  // na tela cheia, com a gaveta aberta, o primeiro Esc fecha a caixa, e o segundo, a gaveta
  const block = "document.querySelector('.grid-jogo')", enter = "document.querySelector('.grid-cheia')";
  await ev(page, `(() => { Element.prototype.__cheia = Element.prototype.requestFullscreen; Element.prototype.requestFullscreen = undefined; ${enter}.click(); })()`);
  await must('a tela cheia', `${block}.hasAttribute('data-cheia')`);
  await click("document.getElementById('grid-gaveta-abrir')");
  await kit.steady(page);
  row = (await menuAt(me))?.rows.at(-1);
  if (row) await tap(page, row);
  if (await must('a caixa ao lado da gaveta', `!${BOX}.hidden && ${block}.hasAttribute('data-gaveta') && document.activeElement === ${BOX}.querySelector('textarea')`)) {
    await shot('caixa-e-gaveta');
    await esc();
    if (!(await ev(page, `${BOX}.hidden && ${block}.hasAttribute('data-gaveta')`))) problem('o primeiro Esc não fechou só a caixa');
    await esc();
    if (!(await ev(page, `!${block}.hasAttribute('data-gaveta') && ${block}.hasAttribute('data-cheia')`))) problem('o segundo Esc não fechou só a gaveta');
  }
  await ev(page, `(() => { ${enter}.click(); Element.prototype.requestFullscreen = Element.prototype.__cheia; })()`);
  if ((await sent()) !== start) problem('um pedido virou jogada');
  await frame(page);
  return 'o pedido, o preço, a confirmação e a desistência';
}

async function phone(page, f) {
  await page.send('Emulation.setDeviceMetricsOverride', PHONE);
  await sleep(400);
  await f();
  await page.send('Emulation.setDeviceMetricsOverride', DESKTOP);
  await sleep(400);
}

export const MASTER_PETITIONS = [
  petition('00000000-0000-4000-8000-0000000000d1', { n: 1, seq: 3, peca: 1, texto: `Subo na mesa e pulo nas costas dele ${HTML}` }),
  petition('00000000-0000-4000-8000-0000000000d2', { n: 2, seq: 3, peca: 2, texto: 'Procuro uma alavanca atrás do altar' }),
];

/** A tela do Mestre, aberta com `MASTER_PETITIONS` no servidor e a leitura presa até `free`. `points`: onde cada um aponta. */
export async function checkMasterAsks({ page, kit, c, points, free, sent, problem }) {
  const { ev, frame } = kit;
  const { must, shot, type, click, noHtml } = hands({ page, kit, name: 'mestre', problem });
  const rows = "document.querySelectorAll('.pedido').length";
  const log = "document.getElementById('mesa-registro').textContent";
  // antes da primeira leitura, a lista não diz que está vazia; e uma leitura presa segura as outras
  await must('a espera da primeira leitura', "document.getElementById('mesa-pedidos-fala').textContent === 'Lendo os pedidos…'");
  const reads = c.reads;
  for (let i = 0; i < 3; i += 1) await ev(page, READ_NOW);
  await sleep(300);
  if (!reads || c.reads !== reads) problem(`com uma leitura no ar, saíram outras: ${reads} e ${c.reads}`);
  c.fail = 500;
  free();
  await must('a primeira leitura falhou', "document.getElementById('mesa-pedidos-fala').textContent.includes('tenta de novo sozinha')");
  await failedReadings({ page, ev, must, c, said: 'mesa-pedidos-fala', calm: '' });
  if (!(await must('os pedidos abertos', `${rows} === 2 && document.getElementById('mesa-pedidos-n').textContent === '2'`))) return '';
  const start = await sent();
  if (!(await ev(page, `${log}.includes('Procuro uma alavanca')`))) problem('o pedido não foi ao registro');
  await noHtml();
  // a marca de cada um, com o bico no ponto
  await frame(page);
  for (const [i, [x, y]] of points.entries()) {
    const at = await kit.point(page, `tela(${x}, ${y})`);
    const mark = await ev(page, `(() => { const e = document.querySelectorAll('.grid-pedido')[${i}]; if (!e || e.hidden) return null; const r = e.getBoundingClientRect(); const up = parseFloat(e.style.getPropertyValue('--sobe')) || 0; return [r.x + r.width / 2, r.bottom + up, e.dataset.nome, e.hasAttribute('data-curto')]; })()`);
    if (!at || !mark || Math.abs(mark[0] - at.x) > 3 || Math.abs(mark[1] + 9 - at.y) > 4 || !mark[2].startsWith('Pedido de ') || mark[3]) problem(`a marca do pedido ${i + 1}: ${JSON.stringify([mark, at])}`);
  }
  const covered = await ev(page, `(() => {
    const of = (q) => [...document.querySelectorAll(q)].filter((e) => !e.hidden).map((e) => [e.dataset.nome, e.getBoundingClientRect()]);
    const marks = of('.grid-pedido'), all = [...marks, ...of('.grid-rotulo:not(.grid-pedido)')];
    return marks.flatMap(([m, a], i) => all.slice(i + 1).filter(([, b]) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1).map(([n]) => m + ' / ' + n));
  })()`);
  if (covered.length) problem(`a marca do pedido cobre outro texto: ${covered.join(', ')}`);
  await shot('tabuleiro');
  // a página rola macio, e no meio do caminho o botão da tela cheia foge do clique. Aqui ela rola de uma vez: esperar a
  // rolagem parar engana quando a máquina para antes dela
  await ev(page, "document.documentElement.style.scrollBehavior = 'auto'");
  await click("document.getElementById('mesa-pedidos-ir')");
  if (!(await ev(page, "document.activeElement?.id === 'mesa-pedidos-titulo'"))) problem('o botão dos pedidos não levou à lista');
  await must('o título dos pedidos à vista', "(() => { const r = document.getElementById('mesa-pedidos-titulo').getBoundingClientRect(); return r.top >= 0 && r.bottom < innerHeight / 2; })()");
  await shot('lista');
  // na tela cheia, o mesmo botão abre a gaveta na lista
  const enter = "document.querySelector('.grid-cheia')", full = "document.querySelector('.grid-jogo').hasAttribute('data-cheia')";
  await click(enter);
  if (await must('a tela cheia', full)) {
    await click("document.getElementById('mesa-pedidos-ir')");
    await must('a gaveta na lista dos pedidos', "(() => { const r = (q) => document.querySelector(q).getBoundingClientRect(); const d = r('#mesa-pedidos-titulo').top - r('.gaveta-topo').bottom; return document.querySelector('.grid-jogo').hasAttribute('data-gaveta') && d > -2 && d < innerHeight / 2 && document.activeElement?.id === 'mesa-pedidos-titulo'; })()");
    await shot('gaveta');
    await click("document.querySelector('.gaveta-fecha')");
    await click(enter);
    await must('a saída da tela cheia', `!(${full})`);
  }
  // o que se digita fica, mesmo com um pedido novo chegando
  const answer = "document.querySelectorAll('.pedido')[0].querySelector('.pedido-campo input')";
  await ev(page, `${answer}.focus()`);
  await type('Role Acrobacia');
  c.list.push(petition('00000000-0000-4000-8000-0000000000d3', { n: 1, seq: 4, peca: 1, ponto: points[0], texto: 'E grito' }));
  if (!(await must('o pedido novo', `${rows} === 3`, 14000))) return '';
  if (!(await ev(page, `${answer}.value === 'Role Acrobacia' && document.activeElement === ${answer}`))) problem('a leitura mexeu no que o Mestre digitava');
  await sleep(700);
  // o preço sugerido é 2, 1, 1; um fora da regra nem sai
  const windup = "document.querySelectorAll('.pedido')[0].querySelector('.pedido-ticks input')";
  await ev(page, `${windup}.value = '0'`);
  await click(button(0, 'preco'));
  await must('o preço que não vale', "document.getElementById('mesa-pedidos-fala').textContent.includes('Preparo')");
  await ev(page, `${windup}.value = '2'`);
  await click(button(0, 'preco'));
  await must('o preço posto', `${state(0)}?.startsWith('Preço posto: 4 Ticks')`);
  if (await ev(page, seen(button(0, 'recusar')))) problem('com preço posto, dá para recusar sem retirar');
  await sleep(700);
  // o mesmo preço outra vez: nada muda, e a tela não diz que o gesto falhou
  await click(button(0, 'preco'));
  await must('o mesmo preço outra vez', "document.getElementById('mesa-pedidos-fala').textContent === ''");
  if (c.calls.filter((k) => k[0] === 'preco').length !== 2 || c.list[0].proposta !== 1) problem(`o mesmo preço outra vez: ${JSON.stringify(c.calls)}`);
  await shot('preco');
  await phone(page, async () => { await ev(page, "document.querySelector('.pedido').scrollIntoView({ block: 'center', behavior: 'instant' })"); await sleep(300); await shot('celular'); });
  await click(button(0, 'retirar'));
  await must('o preço retirado', `${state(0)} === 'Espera a sua resposta.'`);
  await sleep(700);
  await click(button(0, 'recusar'));
  await must('a recusa', `${rows} === 2 && ${log}.includes('Recusado.')`);
  // outra tela do Mestre mexeu antes: o gesto não vale, e a tela mostra como o pedido está
  Object.assign(c.list[1], { estado: 'proposto', regua: [1, 1, 0], proposta: 1 });
  await sleep(700);
  if (!(await ev(page, `${state(0)} === 'Espera a sua resposta.'`))) problem('a prova do gesto atrasado perdeu a vez');
  await click(button(0, 'de-graca'));
  await must('o gesto atrasado', `${state(0)}?.includes('2 Ticks') && document.getElementById('mesa-pedidos-fala').textContent.includes('já tinha mudado')`);
  await sleep(700);
  await click(button(1, 'de-graca'));
  await must('o de graça', `${rows} === 1 && ${log}.includes('Aceito, de graça.')`);
  const want = [['preco', 0, [2, 1, 1], 'Role Acrobacia'], ['preco', 1, [2, 1, 1], 'Role Acrobacia'], ['retirar', 1, null, null], ['recusar', 2, null, 'Role Acrobacia'], ['de_graca', 0, null, null], ['de_graca', 0, null, null]];
  if (JSON.stringify(c.calls) !== JSON.stringify(want)) problem(`os gestos do Mestre: ${JSON.stringify(c.calls)}`);
  if ((await ev(page, "document.querySelectorAll('.grid-pedido').length")) !== 1) problem('ficou no tabuleiro a marca de um pedido fechado');
  if ((await sent()) !== start) problem('uma resposta virou intenção');
  await noHtml();
  return 'os pedidos, as marcas, o preço, a recusa e o de graça';
}
