// O símbolo da Centelha na ficha (tarefa 157): o grande é o do nível, os seis pequenos são a régua, e entre um nível e outro
// passa o Espelho. A prova segura o relógio dos quadros: cada quadro é o do instante que ela pede, na máquina lenta também.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const MS = 3400;
const START = 1000;
const q = JSON.stringify;
// onde estão os losangos de cada nível, em graus a partir do alto e sentido horário; -1, no centro
const PLACES = [[0, 60, 120, 180, 240, 300], [-1], [30, 330], [0, 60, 300], [0, 60, 180, 300], [0, 60, 120, 240, 300], [0, 60, 120, 180, 240, 300]];
const BIG = '.cent-simbolo';
const DOTS = '.dots[data-kind="centelha"]';

// as formas de um desenho: os quatro cantos, a classe e o quanto aparece
const SHAPES = `(sel) => [...document.querySelectorAll(sel + ' path')].map((p) => ({ p: p.getAttribute('d').match(/-?[\\d.]+/g).map(Number), c: p.getAttribute('class') ?? '' }))`;
const middle = (p) => [0, 1].map((i) => (p[i] + p[i + 2] + p[i + 4] + p[i + 6]) / 4);
const place = ({ p }) => { const [x, y] = middle(p); return Math.hypot(x - 512, y - 512) < 1 ? -1 : (Math.round(Math.atan2(x - 512, 512 - y) * 180 / Math.PI) + 360) % 360; };

export async function checkSymbol(page, click) {
  const problems = [];
  const say = (m) => problems.push(`ficha, o símbolo da Centelha: ${m}`);
  const ev = (code) => page.eval(code);
  const frames = () => ev('new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => ok(true)))))');
  const shapes = (sel) => ev(`(${SHAPES})(${q(sel)})`);
  const inside = (sel) => ev(`document.querySelector(${q(sel)}).innerHTML`);
  const level = () => ev(`[+document.querySelector(${q(BIG)}).dataset.nivel, +document.querySelector(${q(DOTS)}).getAttribute('aria-valuenow'), JSON.parse(localStorage.getItem('centelha:ficha') ?? '{}').centelha ?? 0]`);
  const clock = async (ms) => { await ev(`(() => { window.__p2quadro = ${ms}; return true; })()`); await frames(); };
  const dot = (d) => `${DOTS} .dot[data-d="${d}"]`;
  const photo = async (name) => {
    if (!process.env.FOTOS) return;
    mkdirSync(process.env.FOTOS, { recursive: true });
    const r = await ev(`(() => { const r = document.querySelector(${q(BIG)}).closest('.trow').getBoundingClientRect(); return { x: r.x + scrollX, y: r.y + scrollY, width: r.width, height: r.height }; })()`);
    writeFileSync(join(process.env.FOTOS, `${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: true, clip: { ...r, scale: 2 } })).data, 'base64'));
  };
  const hold = () => ev(`(() => { if (!window.__p2raf) { window.__p2raf = window.requestAnimationFrame.bind(window); window.requestAnimationFrame = (f) => window.__p2raf((t) => f(window.__p2quadro ?? t)); } return true; })()`);
  // parado no nível: a tabela, os pequenos e o que a ficha guardou
  const stands = async (n, why) => {
    const at = await level();
    if (at.some((v) => v !== n)) say(`${why}: o símbolo, a régua e a ficha guardada dizem ${q(at)}, e era ${n}`);
    const got = await shapes(BIG);
    const kind = n === 0 ? 'contorno' : '';
    if (q(got.map(place).sort((a, b) => a - b)) !== q(PLACES[n]) || got.some((s) => s.c !== kind)) say(`${why}: no nível ${n} os losangos estão em ${q(got.map((s) => [place(s), s.c]))}, e eram ${q(PLACES[n])}`);
    const small = await ev(`[...document.querySelectorAll(${q(`${DOTS} .dot`)})].map((d) => [d.classList.contains('on'), d.classList.contains('atual')].map(Number).join(''))`);
    if (q(small) !== q([1, 2, 3, 4, 5, 6].map((d) => `${+(d <= n)}${+(d === n)}`))) say(`${why}: a régua no nível ${n} está em ${q(small)}`);
    if (n > 0 && (await inside(`${BIG} svg`)) !== (await inside(`${dot(n)} svg`))) say(`${why}: o símbolo do nível ${n} não é o desenho parado dele`);
  };
  const reference = JSON.parse(readFileSync(new URL('../../crates/centelha-simbolo/tests/espelho.json', import.meta.url), 'utf8'));
  // um quadro contra o do rascunho escolhido pelo autor: os mesmos cantos, na mesma ordem
  const matches = async (from, to, t) => {
    await clock(START + MS * t);
    const want = reference.find((f) => f.de === from && f.para === to && f.t === t).formas;
    const got = await shapes(BIG);
    if (got.length !== want.length || !want.every((w, i) => (w.z !== undefined) === (got[i].c === 'luz') && w.p.every((v, j) => Math.abs(v - got[i].p[j]) < 0.08))) say(`de ${from} para ${to}, em ${t}: ${q(got)}, e era ${q(want)}`);
    if (from === 3 && to === 4) await photo(`passagem-3-4-em-${t * 100}`);
  };
  // muda o nível por `act` e confere os quadros do meio, se houver, e o fim
  const passes = async (from, to, act, why) => {
    await clock(START);
    await act();
    await frames();
    const at = await level();
    if (at.some((v) => v !== to)) say(`${why}: a ficha esperou a animação: ${q(at)}, e era ${to}`);
    const mids = reference.filter((f) => f.de === from && f.para === to).map((f) => f.t);
    for (const t of mids) await matches(from, to, t);
    if (!mids.length) {
      await clock(START + MS / 2);
      const half = await inside(`${BIG} svg`);
      await clock(START + MS * 0.6);
      if ((await inside(`${BIG} svg`)) === half) say(`${why}: o símbolo não se mexeu no meio da passagem`);
    }
    await clock(START + MS);
    await stands(to, why);
  };
  const by = (d) => async () => { if (!(await click(page, dot(d)))) say(`o desenho do nível ${d} não está à mão`); };
  const key = (name, code) => async () => {
    await ev(`document.querySelector(${q(DOTS)}).focus({ preventScroll: true })`);
    for (const type of ['keyDown', 'keyUp']) await page.send('Input.dispatchKeyEvent', { type, key: name, code: name, windowsVirtualKeyCode: code });
  };

  // a ficha limpa
  await ev("(() => { localStorage.removeItem('centelha:ficha'); window.__old = true; location.hash = ''; location.reload(); return true; })()");
  const opened = `!window.__old && document.readyState === 'complete' && !!document.querySelector(${q(BIG)})`;
  await page.waitFor(opened, 30000).catch(() => say('a ficha não abriu'));
  await hold();
  await stands(0, 'ao abrir');
  await photo('nivel-0');
  for (let n = 1; n <= 6; n++) {
    await passes(n - 1, n, by(n), `subir de ${n - 1} para ${n}`);
    await photo(`nivel-${n}`);
  }
  await passes(6, 5, by(5), 'descer de 6 para 5');
  await passes(5, 6, key('ArrowRight', 39), 'a seta de 5 para 6');
  await passes(6, 1, by(1), 'pular de 6 para 1');
  await passes(1, 0, by(1), 'clicar no nível de agora, de 1 para 0');
  await passes(0, 1, key('ArrowUp', 38), 'a seta de 0 para 1');
  await passes(1, 6, by(6), 'pular de 1 para 6');
  await passes(6, 5, key('ArrowLeft', 37), 'a seta de 6 para 5');

  // o clique no meio: a passagem nova parte do nível que se tinha pedido, e a de antes para
  await clock(START);
  await by(1)();
  await clock(START + MS * 0.45);
  await by(3)();
  await frames();
  if ((await inside(`${BIG} svg`)) !== (await inside(`${dot(1)} svg`))) say('o clique no meio da passagem: a nova não partiu do nível 1, o que se tinha pedido');
  await clock(START + MS * 0.45 + MS);
  await stands(3, 'o clique no meio da passagem');

  // ao abrir de novo, já pronto; e uma passagem no relógio de verdade
  // a ficha volta ao lugar de antes de uma vez: deslizando, um toque nesse meio caía fora do alvo (tarefa 163)
  const before = await ev('Math.round(scrollY)');
  if (before < 100) say(`a página está em ${before} ao recarregar: a volta ao lugar não se vê`);
  const { identifier } = await page.send('Page.addScriptToEvaluateOnNewDocument', { source: "window.__p2volta = []; addEventListener('scroll', () => window.__p2volta.push(Math.round(scrollY)));" });
  await ev('(() => { window.__old = true; location.reload(); return true; })()');
  await page.waitFor(opened, 30000).catch(() => say('a ficha não abriu de novo'));
  await page.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  // espera o evento, e não o `scrollY`: a posição muda antes, e o evento só sai no quadro seguinte (tarefa 165)
  await page.waitFor(`window.__p2volta.at(-1) === ${before}`, 15000).catch(() => {});
  const back = await ev('window.__p2volta');
  if (back.length !== 1 || back[0] !== before) say(`ao recarregar, a página deslizou até o lugar de antes em vez de voltar de uma vez: ${q(back.slice(0, 12))}, e era só ${before}`);
  await stands(3, 'ao abrir a ficha guardada');
  await ev(`(() => { const el = document.querySelector('${BIG} svg'), seen = window.__p2passo = { n: 0, vistos: [] }; new MutationObserver(() => { const t = performance.now(); seen.de ??= t; seen.ate = t; seen.n += 1; seen.vistos.push(el.innerHTML); }).observe(el, { childList: true }); return true; })()`);
  await by(2)();
  await page.waitFor(`document.querySelector('${BIG} svg').innerHTML === document.querySelector('${dot(2).replaceAll("'", '"')} svg').innerHTML`, 15000).catch(() => {});
  await stands(2, 'no relógio de verdade');
  const real = await ev('window.__p2passo');
  if (!(real.ate - real.de > MS - 150)) say(`a passagem durou ${Math.round(real.ate - real.de)} ms em ${real.n} quadros, e eram ${MS}`);

  // quem pede menos movimento: troca direta
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-reduced-motion', value: 'reduce' }] });
  try {
    await ev('(() => { window.__p2passo.vistos = []; return true; })()');
    await by(5)();
    await stands(5, 'com menos movimento');
    await frames();
    // o último quadro da passagem de antes ainda pode chegar, e é igual ao nível 2 parado
    const seen = await ev('window.__p2passo.vistos');
    const ends = [await inside(`${dot(2)} svg`), await inside(`${dot(5)} svg`)];
    const mids = seen.filter((d) => !ends.includes(d));
    if (mids.length || !seen.includes(ends[1])) say(`com menos movimento, passaram ${mids.length} quadros do meio`);
  } finally {
    await page.send('Emulation.setEmulatedMedia', { features: [] });
  }

  // as cores são as do tema, nos três
  const was = await ev('document.documentElement.dataset.theme');
  for (const theme of ['classico', 'escuro', 'legivel']) {
    const got = await ev(`(() => {
      document.documentElement.dataset.theme = ${q(theme)};
      const probe = document.createElement('i'); document.body.append(probe);
      const token = (t) => { probe.style.color = 'var(' + t + ')'; return getComputedStyle(probe).color; };
      const of = (sel, what) => getComputedStyle(document.querySelector(sel))[what];
      const out = [[of('${BIG} path', 'fill'), token('--gold')], [of('${DOTS} .dot.atual path', 'fill'), token('--gold')], [of('${DOTS} .dot:not(.on) path', 'stroke'), token('--accent')], [of('${DOTS} .dot:not(.on) path', 'fill'), 'none']];
      probe.remove(); return out;
    })()`);
    if (got.some(([a, b]) => a !== b)) say(`as cores no tema ${theme}: ${q(got)}`);
    await photo(`tema-${theme}`);
  }
  await ev(`(() => { document.documentElement.dataset.theme = ${q(was)}; localStorage.removeItem('centelha:ficha'); window.__old = true; location.reload(); return true; })()`);
  await page.waitFor(opened, 30000).catch(() => say('a ficha não voltou'));
  return problems;
}
