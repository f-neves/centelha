// O seletor de cor de `configuracoes/` (tarefa 153), com ponteiro e teclado de verdade.
//
//   checkPicker         sem conta, nos três temas: o seletor abre na cor da linha com o foco na área; arrastar na área e na faixa
//                       muda a página, a linha e o cache enquanto o botão está apertado; as setas, com o valor falado; HEX, RGB
//                       e HSL à vista juntos, dizendo a mesma cor; a cada tecla num campo os outros e a página seguem, sem o
//                       campo ser reescrito; colar a cor inteira em qualquer campo; e o valor inválido, que avisa ao sair dele
//                       e não muda nada; no cinza a faixa não pula; copiar; o conta-gotas (um de mentira) e a falta dele; o Esc e
//                       o Cancelar devolvem a cor de antes, sem deixar rastro no cache; Pronto e o clique fora a guardam; o foco
//                       volta para a linha; e com o texto igual ao fundo a caixa continua legível;
//   checkPickerAccount  a leitura da conta que volta com o seletor aberto: a cor da conta vira a "de antes", e o Esc dado antes
//                       de ela voltar não passa por cima dela.
//
// Com FOTOS=<pasta>, uma imagem por tema, e a do telefone.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

const q = JSON.stringify;
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const KEY = 'centelha:config';
const PICKER = 'dialog.cor-seletor[open]';

const key = async (page, name, code, modifiers = 0) => {
  for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: name, code: name, windowsVirtualKeyCode: code, modifiers, ...(name === 'Enter' && type === 'keyDown' ? { text: '\r' } : {}) });
};
const escape = (page) => key(page, 'Escape', 27);
const until = async (page, cond, ms = 5000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(40)) if (await page.eval(cond).catch(() => false)) return true;
  return false;
};
const isOpen = (page) => page.eval(`!!document.querySelector(${q(PICKER)})`);
const closed = (page) => until(page, `!document.querySelector(${q(PICKER)})`);

const STATE = (name) => `(() => {
  const d = document.querySelector(${q(PICKER)}), row = document.querySelector('.cor-linha[data-cor="${name}"]');
  const css = (e) => e && getComputedStyle(e).backgroundColor;
  const cfg = JSON.parse(localStorage.getItem('${KEY}') ?? '{}');
  return {
    page: getComputedStyle(document.documentElement).getPropertyValue('--${name}').trim(),
    row: row.querySelector('.cor-hex').textContent, touched: row.classList.contains('mexida'),
    saved: cfg.cores?.[document.documentElement.dataset.theme]?.['${name}'] ?? null, cache: localStorage.getItem('${KEY}'),
    fields: d && Object.fromEntries(['HEX', 'RGB', 'HSL'].map((f) => [f, [...d.querySelectorAll('[data-cor-campo="' + f + '"]')].map((i) => i.value).join()])),
    invalid: d && [...d.querySelectorAll('[aria-invalid]')].length, note: d?.querySelector('.cor-sel-aviso').textContent,
    hue: d && Number(d.querySelector('.cor-sel-matiz').value), spoken: d?.querySelector('.cor-sel-area').getAttribute('aria-valuetext'),
    before: css(d?.querySelector('.cor-sel-antes')), now: css(d?.querySelector('.cor-sel-agora')),
    focus: document.activeElement?.className || document.activeElement?.tagName, focusRow: document.activeElement?.dataset?.corAbre ?? null,
  };
})()`;

const box = (page, selector) => page.eval(`(() => { const r = document.querySelector(${q(selector)}).getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height }; })()`);
const mouse = (page, type, x, y) => page.send('Input.dispatchMouseEvent', { type, x, y, button: 'left', buttons: type === 'mouseReleased' ? 0 : 1, clickCount: type === 'mouseMoved' ? 0 : 1 });
/** O clique no meio de um elemento, quando ele está à vista e sem nada por cima (o menu lateral sai da frente aos poucos). */
async function tap(page, selector) {
  let at = null;
  for (const end = Date.now() + 2000; Date.now() < end && !at?.hit; await sleep(at?.hit ? 0 : 40)) {
    at = await page.eval(`(() => {
      const e = document.querySelector(${q(selector)}); if (!e) return null;
      if (!e.closest('dialog')) e.scrollIntoView({ block: 'center', behavior: 'instant' });
      const r = e.getBoundingClientRect(), x = r.x + r.width / 2, y = r.y + r.height / 2;
      return { x, y, hit: e.contains(document.elementFromPoint(x, y)) };
    })()`);
  }
  if (!at?.hit) return false;
  await mouse(page, 'mousePressed', at.x, at.y);
  await mouse(page, 'mouseReleased', at.x, at.y);
  return true;
}
const openPicker = async (page, name) => (await tap(page, `button[data-cor-abre="${name}"]`)) && isOpen(page);
const act = (page, what) => tap(page, `${PICKER} button[data-cor-faz="${what}"]`);
/** O campo `at` da linha do formato. */
const FIELD = (format, at) => `document.querySelectorAll('${PICKER} [data-cor-campo="${format}"]')[${at}]`;
/** Escreve num campo do seletor, no lugar do que está nele, sem sair dele. */
async function write(page, format, at, text) {
  await page.eval(`(() => { const i = ${FIELD(format, at)}; i.focus(); i.select(); })()`);
  await page.send('Input.insertText', { text });
}
/** Escreve e aperta Enter. */
async function type(page, format, at, text) {
  await write(page, format, at, text);
  await key(page, 'Enter', 13);
}

/** Troca uma cor pelo seletor, do clique na linha ao Pronto. */
export async function pickColor(page, name, hex) {
  if (!(await openPicker(page, name))) return false;
  await type(page, 'HEX', 0, hex);
  return (await act(page, 'pronto')) && closed(page);
}

export async function checkPicker({ page, problem }) {
  const ink = () => page.eval(STATE('ink'));
  const want = (s, hex, why) => { if (s.page !== hex || s.row !== hex || s.saved !== hex) problem(`${why}: devia ser ${hex}, e está ${q(s)}`); };
  const paste = (f, at, text) => page.eval(`(() => {
    const i = ${FIELD(f, at)}, d = new DataTransfer();
    d.setData('text/plain', ${q(text)}); i.focus();
    return i.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }));
  })()`);

  // o conta-gotas de mentira: a caixa é feita na primeira vez que se abre
  await page.eval("window.EyeDropper = class { open() { return window.__p2drop ? Promise.resolve({ sRGBHex: window.__p2drop }) : Promise.reject(new DOMException('', 'AbortError')); } }; window.__p2copied = null; navigator.clipboard.writeText = (t) => { window.__p2copied = t; return Promise.resolve(); }");
  const start = await ink();
  if (!(await openPicker(page, 'ink'))) { problem('o seletor não abriu'); return; }
  let s = await ink();
  if (s.fields.HEX !== start.page || !/^\d+,\d+,\d+$/.test(s.fields.RGB) || !/^\d+,\d+,\d+$/.test(s.fields.HSL) || s.focus !== 'cor-sel-area' || s.before !== s.now) problem(`ao abrir: ${q(s)}`);
  if (s.saved !== null || s.cache !== start.cache) problem(`só abrir já guardou uma cor: ${s.cache}`);

  // arrastar na área: a página muda antes de soltar
  const area = await box(page, '.cor-sel-area');
  await mouse(page, 'mousePressed', area.x + 10, area.y + 10);
  await mouse(page, 'mouseMoved', area.x + area.w / 2, area.y + area.h / 2);
  s = await ink();
  const held = s.saved;
  want(s, held, 'arrastando na área');
  if (!held || !/^saturação (49|50|51)%, brilho (49|50|51)%, #/.test(s.spoken)) problem(`o meio da área: ${q(s)}`);
  // para fora da área, vale a borda
  await mouse(page, 'mouseMoved', area.x + area.w + 300, area.y - 200);
  s = await ink();
  if (!s.spoken.startsWith('saturação 100%, brilho 100%')) problem(`fora da área, o arrastar não parou na borda: ${s.spoken}`);
  await mouse(page, 'mouseReleased', area.x + area.w + 300, area.y - 200);
  if (!(await isOpen(page))) problem('soltar fora da caixa a fechou');

  // a faixa de matiz: o fim esquerdo é o vermelho
  const hue = await box(page, '.cor-sel-matiz');
  await mouse(page, 'mousePressed', hue.x + hue.w / 2, hue.y + hue.h / 2);
  await mouse(page, 'mouseMoved', hue.x - 40, hue.y + hue.h / 2);
  await mouse(page, 'mouseReleased', hue.x - 40, hue.y + hue.h / 2);
  want(await ink(), '#ff0000', 'a faixa de matiz no começo');

  // as setas
  await page.eval("document.querySelector('.cor-sel-area').focus()");
  await key(page, 'ArrowLeft', 37);
  await key(page, 'ArrowDown', 40, 8);
  s = await ink();
  if (!s.spoken.startsWith('saturação 99%, brilho 90%') || s.saved === '#ff0000') problem(`as setas na área: ${q(s)}`);
  await page.eval("document.querySelector('.cor-sel-matiz').focus()");
  await key(page, 'ArrowRight', 39);
  if ((await ink()).hue !== 1) problem(`a seta na faixa: ${(await ink()).hue}`);

  // as três linhas dizem a mesma cor, e cada botão de copiar leva o texto da sua
  const rows = (s, hex, rgb, hsl, why) => { want(s, hex, why); if (q(s.fields) !== q({ HEX: hex, RGB: rgb, HSL: hsl })) problem(`${why}: os campos são ${q(s.fields)}`); };
  await type(page, 'HEX', 0, '#369');
  rows(await ink(), '#336699', '51,102,153', '210,50,40', 'digitado em HEX');
  for (const [f, text] of [['HEX', '#336699'], ['RGB', 'rgb(51, 102, 153)'], ['HSL', 'hsl(210, 50%, 40%)']]) {
    await tap(page, `${PICKER} button[data-cor-formato="${f}"]`);
    if (!(await until(page, `window.__p2copied === ${q(text)} && document.querySelector('.cor-sel-aviso').textContent === 'Copiado.'`))) problem(`copiar em ${f} levou ${q(await page.eval('window.__p2copied'))}`);
  }
  want(await ink(), '#336699', 'copiar');

  // a cada tecla os outros campos e a página seguem, e o campo fica como a pessoa o deixou até ela sair dele
  await write(page, 'HSL', 2, '20');
  rows(await ink(), '#1a334d', '26,51,77', '210,50,20', 'a luminosidade digitada');
  await write(page, 'RGB', 0, '255');
  rows(await ink(), '#ff334d', '255,51,77', '352,100,60', 'o vermelho digitado');
  await write(page, 'HEX', 0, '#abc');
  s = await ink();
  want(s, '#aabbcc', '#abc digitado');
  if (q(s.fields) !== q({ HEX: '#abc', RGB: '170,187,204', HSL: '210,25,73' })) problem(`com #abc ainda no campo: ${q(s.fields)}`);
  await page.send('Input.insertText', { text: 'd' });
  s = await ink();
  want(s, '#aabbcc', '#abcd, no meio da digitação');
  if (s.fields.HEX !== '#abcd' || s.note || s.invalid) problem(`o meio da digitação avisou ou foi reescrito: ${q(s)}`);
  await page.send('Input.insertText', { text: 'ef' });
  rows(await ink(), '#abcdef', '171,205,239', '210,68,80', '#abcdef digitado');
  await type(page, 'HEX', 0, '#ABC');
  rows(await ink(), '#aabbcc', '170,187,204', '210,25,73', 'o Enter acerta o campo');

  // a cor inteira colada em qualquer campo
  for (const [f, at, text, hex] of [['RGB', 1, 'hsl(120, 100%, 25%)', '#008000'], ['HSL', 2, '#abc', '#aabbcc'], ['HEX', 0, 'rgb(1, 2, 3)', '#010203'], ['HSL', 0, ' #AABBCC ', '#aabbcc']]) {
    if (await paste(f, at, text)) problem(`${text} colado em ${f} entrou como texto`);
    s = await ink();
    want(s, hex, `${text} colado em ${f}`);
    if (s.fields.HEX !== hex) problem(`${text} colado em ${f} deixou ${q(s.fields)}`);
  }

  // o inválido avisa ao sair do campo, não muda nada e segura o Pronto
  for (const [f, at, text] of [['HEX', 0, '#12'], ['RGB', 1, '300'], ['HSL', 1, 'muito']]) {
    await type(page, f, at, text);
    s = await ink();
    want(s, '#aabbcc', `${text} em ${f}`);
    if (!s.note || s.invalid !== 1 || s.fields[f].split(',')[at] !== text) problem(`${text} em ${f} não avisou: ${q(s)}`);
    await act(page, 'pronto');
    if (!(await isOpen(page))) { problem(`com ${text} em ${f}, o Pronto fechou a caixa`); return; }
    // a mesma cor de volta limpa o aviso
    await type(page, f, at, { HEX: '#aabbcc', RGB: '187', HSL: '25' }[f]);
    s = await ink();
    if (s.note || s.invalid) problem(`o aviso de ${f} ficou depois de acertar o campo: ${q(s)}`);
    want(s, '#aabbcc', `acertar o campo de ${f}`);
  }

  // no cinza e no preto a faixa fica onde estava
  await type(page, 'HEX', 0, '#1a8f8a');
  const teal = (await ink()).hue;
  for (const gray of ['#808080', '#000000', '#ffffff']) {
    await type(page, 'HEX', 0, gray);
    s = await ink();
    want(s, gray, 'o cinza');
    if (s.hue !== teal) problem(`em ${gray}, a faixa pulou de ${teal} para ${s.hue}`);
  }

  // o conta-gotas: a cor apontada entra; desistir não muda nada
  await page.eval("window.__p2drop = '#0a141e'");
  await act(page, 'gotas');
  if (!(await until(page, "document.querySelector('.cor-sel-campos input').value === '#0a141e'"))) problem('o conta-gotas não trouxe a cor');
  await page.eval('window.__p2drop = null');
  await act(page, 'gotas');
  await sleep(150);
  want(await ink(), '#0a141e', 'desistir do conta-gotas');

  // o Esc devolve o padrão, sem rastro no cache; o Cancelar também
  for (const [how, leave] of [['o Esc', () => escape(page)], ['o Cancelar', () => act(page, 'cancelar')]]) {
    if (!(await isOpen(page))) { await openPicker(page, 'ink'); await type(page, 'HEX', 0, '#123456'); }
    await leave();
    await closed(page);
    await until(page, `localStorage.getItem('${KEY}') === ${q(start.cache)}`, 1500);
    s = await ink();
    if (s.page !== start.page || s.touched || s.cache !== start.cache) problem(`${how} não devolveu a cor de antes: ${q(s)}`);
    if (s.focusRow !== 'ink') problem(`depois de ${how}, o foco ficou em ${s.focus}`);
  }

  // o Pronto guarda; com uma cor já guardada, o Esc volta a ela, e o clique fora guarda a nova
  if (!(await pickColor(page, 'ink', '#123456'))) problem('o Pronto não fechou a caixa');
  s = await ink();
  want(s, '#123456', 'depois do Pronto');
  if (s.focusRow !== 'ink') problem(`depois do Pronto, o foco ficou em ${s.focus}`);
  await openPicker(page, 'ink');
  await type(page, 'HEX', 0, '#654321');
  s = await ink();
  if (s.before !== 'rgb(18, 52, 86)' || s.now !== 'rgb(101, 67, 33)') problem(`antes e agora: ${s.before} e ${s.now}`);
  await escape(page);
  await closed(page);
  await until(page, `localStorage.getItem('${KEY}').includes('#123456')`, 1500);
  want(await ink(), '#123456', 'o Esc com uma cor já guardada');
  await openPicker(page, 'ink');
  await type(page, 'HEX', 0, '#654321');
  await mouse(page, 'mousePressed', 4, 4);
  await mouse(page, 'mouseReleased', 4, 4);
  if (!(await closed(page))) problem('o clique fora não fechou a caixa');
  want(await ink(), '#654321', 'o clique fora');

  // o texto igual ao fundo: a caixa continua com o contraste dela
  const bg = await page.eval("getComputedStyle(document.documentElement).getPropertyValue('--bg').trim()");
  await pickColor(page, 'ink', bg);
  await openPicker(page, 'ink');
  const weak = await page.eval(`(() => {
    const nums = (c) => c.match(/[\\d.]+/g).map(Number);
    const lum = (c) => { const [r, g, b] = nums(c).map((x) => { x /= 255; return x <= .03928 ? x / 12.92 : ((x + .055) / 1.055) ** 2.4; }); return .2126 * r + .7152 * g + .0722 * b; };
    const back = (e) => { for (; e; e = e.parentElement) { const c = getComputedStyle(e).backgroundColor; if (nums(c)[3] !== 0) return c; } return 'rgb(255, 255, 255)'; };
    return [...document.querySelectorAll('.cor-seletor :is(p, span, label, button, input[type=text])')].filter((e) => e.textContent || e.value).map((e) => {
      const [a, b] = [lum(getComputedStyle(e).color), lum(back(e))].sort((x, y) => y - x);
      return [e.className || e.tagName, Math.round((a + .05) / (b + .05) * 10) / 10];
    }).filter(([, r]) => r < 4.5);
  })()`);
  if (weak.length) problem(`com o texto igual ao fundo, a caixa perdeu o contraste: ${q(weak)}`);
  await escape(page);
  await closed(page);
  await page.eval("document.querySelector('button[data-cor-zerar=\"ink\"]').click()");
  if ((await ink()).cache !== start.cache) problem(`o ↺ depois de tudo: ${(await ink()).cache}`);

  // a caixa inteira na janela, da primeira à última linha, também no telefone
  const inside = `(() => { const r = document.querySelector(${q(PICKER)}).getBoundingClientRect(); return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight; })()`;
  const names = await page.eval("[...document.querySelectorAll('[data-cor-abre]')].map((b) => b.dataset.corAbre)");
  for (const size of [null, { width: 360, height: 640, deviceScaleFactor: 1, mobile: true }]) {
    if (size) await page.send('Emulation.setDeviceMetricsOverride', size);
    for (const name of size ? [names[0], names.at(-1)] : names) {
      if (!(await openPicker(page, name))) { problem(`o seletor de ${name} não abriu${size ? ' no telefone' : ''}`); continue; }
      if (!(await page.eval(inside))) problem(`o seletor de ${name} sai da janela${size ? ' no telefone' : ''}`);
      await escape(page);
      await closed(page);
    }
  }
  await page.send('Emulation.clearDeviceMetricsOverride');
  if ((await ink()).cache !== start.cache) problem(`abrir e fechar as 20 cores mexeu no cache: ${(await ink()).cache}`);

  if (process.env.FOTOS) {
    const photo = async (name) => {
      await openPicker(page, 'accent');
      await type(page, 'HEX', 0, '#2f7d6b');
      await sleep(200);
      writeFileSync(join(process.env.FOTOS, `${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
      await escape(page);
      await closed(page);
    };
    await page.send('Emulation.setDeviceMetricsOverride', { width: 360, height: 640, deviceScaleFactor: 2, mobile: true });
    await photo('seletor-telefone');
    await page.send('Emulation.setDeviceMetricsOverride', { width: 1280, height: 860, deviceScaleFactor: 1, mobile: false });
    for (const theme of ['classico', 'escuro', 'legivel']) {
      await page.eval(`document.querySelector('#cfg-tema [data-tema="${theme}"]').click()`);
      await photo(`seletor-${theme}`);
    }
  }
}

/** `read`: espera a leitura da conta. `reload`: abre a página de novo, com a leitura outra vez no caminho. `patches`: o que subiu. */
export async function checkPickerAccount({ page, account, read, reload, patches, problem }) {
  const ink = () => page.eval(STATE('ink'));
  const theme = await page.eval('document.documentElement.dataset.theme');
  // aberto antes da leitura e fechado depois: "antes" passa a ser a cor da conta, e é a ela que o Esc volta
  if (!(await openPicker(page, 'ink'))) { problem('o seletor não abriu'); return; }
  await type(page, 'HEX', 0, '#123456');
  if (!(await read())) problem('a leitura não voltou');
  let s = await ink();
  const rgb = `rgb(${account.match(/[0-9a-f]{2}/g).map((x) => parseInt(x, 16)).join(', ')})`;
  if (s.page !== '#123456' || s.before !== rgb) problem(`a conta chegou com o seletor aberto: ${q(s)}`);
  await escape(page);
  await closed(page);
  await until(page, `localStorage.getItem('${KEY}').includes(${q(account)})`, 1500);
  s = await ink();
  if (s.saved !== account || s.page !== account) problem(`o Esc não voltou à cor da conta: ${q(s)}`);
  await until(page, "document.getElementById('cfg-status').textContent === 'Salvo na sua conta.'");
  await sleep(1200);
  if (patches().at(-1)?.cores?.[theme]?.ink !== account) problem(`o que ficou na conta: ${q(patches())}`);
  // mexer e desistir antes de ela voltar: nada sobe, e a cor da conta chega
  const before = patches().length;
  await reload();
  await openPicker(page, 'ink');
  await type(page, 'HEX', 0, '#123456');
  await escape(page);
  await closed(page);
  if (!(await read())) problem('a segunda leitura não voltou');
  await sleep(1500);
  s = await ink();
  if (s.saved !== account || s.page !== account) problem(`desistir antes da leitura passou por cima da conta: ${q(s)}`);
  if (patches().length !== before) problem(`desistir antes da leitura gravou na conta: ${q(patches().slice(before))}`);
}
