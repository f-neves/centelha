#!/usr/bin/env node
// O contraste das cores de texto dos três temas (tarefas 062, 064 e 066).
//
// Lê as cores do próprio `assets/site.css` do dist (sem número fixo aqui) e
// confere cada cor de texto sobre o fundo dela, nos três temas, contra o AA
// da WCAG: 4,5:1. O 3:1 vale só para os pares de texto grande listados em
// `LARGE`, cada um com o motivo escrito. Uma variável que aponta para outra
// (`--link: var(--accent-strong)`) é resolvida no mesmo tema.
//
// As cores de texto são as de `TEXT` mais todo token que o CSS (e os atributos
// `style` das páginas do dist, tarefa 066) põe em `color: var(--x)`: uma
// regra nova entra na conta sem ninguém lembrar de pôr o token na lista, e a
// falha diz o seletor. O fundo de cada uma (tarefa 066):
// - o da própria regra, quando ela tem `background: var(--y)` (os botões e os
//   seus `:hover`). Esse par é automático e não entra em `PAIRS`: dentro da
//   mesma regra, ele não tem como ficar desatualizado;
// - senão, o de `PAIRS` (seletor → fundo e motivo), para o texto cujo fundo
//   vem de outra regra (o link no cabeçalho de tabela, por exemplo);
// - senão, `--bg` e `--panel`. Um `--on-*` aqui é falha ("par novo"): é texto
//   feito para outro fundo, e a conta não sabe sobre qual ele cai.
// Ficam de fora só os seletores de `NOT_TEXT` (o que pinta com `color` mas não
// é texto), cada um com o motivo. Um token de escopo (`--b-texto: var(--ink)`
// dentro de `.busca-modal`, com o do tema por cima) é seguido até o token do
// tema. `color` com outro valor (`color-mix`, cor fixa, `inherit`) não entra:
// a conta só sabe ler token.
//
// Uso: node tools/ci/contraste.mjs <dist>
//      node tools/ci/contraste.mjs --autoteste

import { readFileSync, readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';

const THEMES = ['classico', 'escuro', 'legivel'];
const BACKGROUNDS = ['bg', 'panel'];
// as cores que o site usa para texto
const TEXT = ['ink', 'ink-soft', 'accent-texto', 'accent-strong', 'gold', 'link', 'perigo', 'ok'];
// pares de texto grande, que bastam com 3:1: "tema/token/fundo" → motivo
// (nenhum hoje); um motivo vazio é falha
const LARGE = {};
// Pares de texto sobre um fundo que não vem da própria regra (tarefa 066):
// seletor → fundo e motivo. Quando a regra tem `background: var(--y)`, o par
// sai dela sozinho, sem entrar aqui. Um `--on-*` sem fundo na regra e fora
// desta lista é falha: é texto feito para outro fundo, e a conta não sabe
// sobre qual ele cai.
const PAIRS = {
  "nav.toc a[aria-current='page'] .num": { bg: 'accent', why: 'o número da página atual do índice, sobre o fundo do link atual' },
  "nav.toc a.subcap[aria-current='page']": { bg: 'accent', why: 'a subseção atual do índice herda o fundo de nav.toc a[aria-current]' },
  'thead th a': { bg: 'accent', why: 'link no cabeçalho das tabelas (thead th)' },
  'thead th a:hover': { bg: 'accent', why: 'link no cabeçalho das tabelas, com o ponteiro em cima' },
  'thead th .ref': { bg: 'accent', why: 'marca do glossário no cabeçalho das tabelas' },
  'thead th .anchor': { bg: 'accent', why: 'âncora no cabeçalho das tabelas' },
  'thead th .ref:hover': { bg: 'accent', why: 'marca do glossário no cabeçalho, com o ponteiro em cima' },
  '.fa-tbl thead th': { bg: 'accent', why: 'o cabeçalho da tabela de façanhas herda o fundo de thead th' },
  '.bolsa-tbl th': { bg: 'accent', why: 'os th da bolsa ficam no thead, com o fundo de thead th' },
  '#consulta .cs-clear': { bg: 'accent', why: 'botão no cabeçalho da consulta (#consulta .cs-head)' },
  '#consulta .cs-comparar': { bg: 'accent', why: 'botão no cabeçalho da consulta (#consulta .cs-head)' },
  '.barh a': { bg: 'accent', why: 'link na barra de seção (h2.barh)' },
  '.barh .ref': { bg: 'accent', why: 'marca do glossário na barra de seção' },
  '.barh .anchor': { bg: 'accent', why: 'âncora na barra de seção' },
  '.barh .ref:hover': { bg: 'accent', why: 'marca do glossário na barra de seção, com o ponteiro em cima' },
  '.xpbar a': { bg: 'accent', why: 'link na barra de XP da ficha' },
  '.xpbar .ref': { bg: 'accent', why: 'marca do glossário na barra de XP' },
  '.xpbar .anchor': { bg: 'accent', why: 'âncora na barra de XP' },
  '.xpbar .ref:hover': { bg: 'accent', why: 'marca do glossário na barra de XP, com o ponteiro em cima' },
  '.otp.fixo #otp-panel a.otp-h3': { bg: 'panel', why: 'os subtítulos da folha ao lado do texto, sempre sobre o fundo dela (.otp.fixo #otp-panel)' },
  '.tpill.on small': { bg: 'accent', why: 'o número da pílula marcada (.tpill.on)' },
  ".ftab-bar button[aria-selected='true']": { bg: 'accent', why: 'a aba escolhida da ficha, sobre a fita (.ftab-fita) que fica atrás dela' },
  '.tab-wrap .heat thead th.lbl.d': { bg: 'accent', why: 'o rótulo do dado no cabeçalho do mapa de calor (.tab-wrap .heat thead th.lbl)' },
};
// seletores que pintam com `color` o que não é texto
const NOT_TEXT = {
  '.dots[data-kind="centelha"] .dot': 'a faísca apagada da ficha é um SVG em currentColor, no teal das outras bolinhas',
  '.crumbs .crumb-sep': 'o separador da trilha é enfeite (aria-hidden)',
  '.cfundo .bg-seal': 'o selo do fundo é desenho, com opacidade baixa',
  '.mesa-carregando .girando': 'o ◈ que gira enquanto a mesa carrega é enfeite (aria-hidden)',
};
const AA = 4.5;
const AA_LARGE = 3;

// o começo do seletor de uma paleta que não é a padrão (`:where([data-paleta='teal'])[data-theme='escuro']`)
const PALETTE = /:where\(\[data-paleta='(\w+)'\]\)/g;

/** O CSS de cada paleta: a padrão sem os blocos das outras, e cada outra com os blocos dela valendo como os do tema (vêm
 * depois, e a última declaração vence). */
export function palettes(css) {
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const only = (name) => plain.replace(/:where\(\[data-paleta='(\w+)'\]\)([^{}]*)\{[^{}]*\}/g, (all, p) => (p === name ? all.replace(PALETTE, '') : ''));
  return ['padrão', ...new Set([...plain.matchAll(PALETTE)].map((m) => m[1]))].map((name) => ({ name, css: only(name) }));
}

/** As declarações `--nome: valor` de cada tema, pelo seletor que o nomeia. */
export function themes(css) {
  const out = {};
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of plain.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
    // só o bloco do próprio tema (`:root, [data-theme='x']`), e não uma
    // regra de dentro dele, como `[data-theme='x'] .card`
    const parts = m[1].split(',').map((x) => x.trim());
    if (!parts.every((x) => /^(:root|\[data-theme=(['"])\w+\2\])$/.test(x))) continue;
    for (const t of THEMES) {
      if (!parts.includes(`[data-theme='${t}']`) && !parts.includes(`[data-theme="${t}"]`)) continue;
      const vars = (out[t] ??= {});
      for (const d of m[2].matchAll(/--([\w-]+)\s*:\s*([^;]+);/g)) vars[d[1]] = d[2].trim();
    }
  }
  return out;
}

/** As declarações de uma regra (ou de um `style`): o token de `color:
 * var(--x)` (só a propriedade `color`, com o valor inteiro num `var()`), a
 * reserva dele, e o token do fundo da mesma regra (`background` ou
 * `background-color` com o valor inteiro num `var()`; outro valor, nenhum). */
function declarations(body) {
  const out = [];
  const bg = body.match(/(?:^|[;{\s])background(?:-color)?\s*:\s*var\(--([\w-]+)\)\s*(?:!important\s*)?(?=;|$)/)?.[1] ?? null;
  for (const d of body.matchAll(/(?:^|[;{\s])color\s*:\s*var\(--([\w-]+)\s*(?:,\s*([^)]+))?\)\s*(?:!important\s*)?(?=;|$)/g)) {
    out.push({ token: d[1], fallback: d[2]?.trim() ?? null, bg });
  }
  return out;
}

/** Cada `color: var(--x)` do CSS: `[{ selector, token, fallback, bg }]`. */
export function colorUses(css) {
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const out = [];
  for (const m of plain.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
    const selector = m[1].trim().replace(/\s+/g, ' ');
    for (const d of declarations(m[2])) {
      for (const one of selector.split(',').map((x) => x.trim())) out.push({ selector: one, ...d });
    }
  }
  return out;
}

/** Cada `color: var(--x)` num atributo `style` do HTML (tarefa 066; a 064
 * só lia o CSS): o seletor é `style em <página>`, uma vez por página e valor. */
export function styleUses(html, page) {
  const out = [];
  const seen = new Set();
  for (const m of html.matchAll(/\sstyle="([^"]*)"/g)) {
    const body = m[1].replace(/&quot;/g, '"').replace(/&#39;/g, "'");
    for (const d of declarations(body)) {
      const key = `${d.token}|${d.bg}|${d.fallback}`;
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ selector: `style em ${page}`, ...d });
    }
  }
  return out;
}

/** Os tokens declarados fora dos blocos de tema (`.busca-modal { --b-texto:
 * var(--ink) }`): nome → valores, e o tema quando a regra começa por um. */
function scoped(css) {
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const out = {};
  for (const m of plain.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
    const parts = m[1].split(',').map((x) => x.trim());
    if (parts.every((x) => /^(:root|\[data-theme=(['"])\w+\2\])$/.test(x))) continue;
    const theme = parts[0].match(/^\[data-theme=(['"])(\w+)\1\]\s/)?.[2] ?? null;
    for (const d of m[2].matchAll(/--([\w-]+)\s*:\s*([^;]+);?/g)) (out[d[1]] ??= []).push({ theme, value: d[2].trim() });
  }
  return out;
}

/** O valor final de um token: segue `var(--x)` no mesmo tema. */
function resolve(vars, name, seen = new Set()) {
  if (seen.has(name)) return null;
  seen.add(name);
  const v = vars[name];
  if (v === undefined) return null;
  const ref = v.match(/^var\(--([\w-]+)\)$/);
  return ref ? resolve(vars, ref[1], seen) : v;
}

function rgb(hex) {
  const m = hex.match(/^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/);
  if (!m) return null;
  const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join('') : m[1];
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
}

function luminance([r, g, b]) {
  const lin = (c) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
}

export function ratio(a, b) {
  const [x, y] = [luminance(a), luminance(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

const fmt = (n) => n.toFixed(2).replace('.', ',');

/** Confere o CSS (e os `style` do HTML, em `lists.extra`); devolve
 * { problems, rows }. */
export function check(css, large = LARGE, lists = {}) {
  const text = lists.text ?? TEXT;
  const pairs = lists.pairs ?? PAIRS;
  const notText = lists.notText ?? NOT_TEXT;
  const all = themes(css);
  const scope = scoped(css);
  const problems = [];
  const rows = [];
  for (const [key, why] of Object.entries(large)) {
    if (typeof why !== 'string' || !why.trim()) problems.push(`LARGE "${key}" sem motivo escrito`);
  }
  for (const [sel, p] of Object.entries(pairs)) {
    if (typeof p?.why !== 'string' || !p.why.trim()) problems.push(`PAIRS "${sel}" sem motivo escrito`);
  }
  // O valor de um token num tema: o do bloco do tema (seguindo `var()`), ou o
  // de escopo (`.busca-modal { --b-texto: var(--ink) }`, o do tema por cima
  // do sem tema), ou null.
  const value = (t, name, seen = new Set()) => {
    if (seen.has(name)) return null;
    seen.add(name);
    const vars = all[t] ?? {};
    if (name in vars) return resolve(vars, name);
    const s = scope[name];
    if (!s) return null;
    const pick = [...s].reverse().find((v) => v.theme === t) ?? [...s].reverse().find((v) => v.theme === null);
    if (!pick) return null;
    const ref = pick.value.match(/^var\(--([\w-]+)\)$/);
    return ref ? value(t, ref[1], seen) : pick.value;
  };
  const known = (name) => THEMES.some((t) => value(t, name) !== null);
  // texto feito para outro fundo: sem fundo na regra nem par declarado, é par novo
  const onToken = (name) => /^on-|-on-fg$|^b-mark-fg$/.test(name);
  // Cada par a conferir: texto, fundos e os seletores (para a mensagem).
  const groups = new Map();
  const add = (token, fallback, bgs, selector) => {
    const key = `${token}@${bgs.join('+')}`;
    if (!groups.has(key)) groups.set(key, { token, fallback, bgs, selectors: [] });
    if (selector) groups.get(key).selectors.push(selector);
  };
  for (const token of text) add(token, null, BACKGROUNDS, null);
  for (const u of [...colorUses(css), ...(lists.extra ?? [])]) {
    if (u.selector in notText) continue;
    const pair = pairs[u.selector];
    if (u.bg && pair && pair.bg !== u.bg) problems.push(`PAIRS "${u.selector}" diz o fundo --${pair.bg}, e a regra pinta --${u.bg}`);
    const bg = u.bg ?? pair?.bg ?? null;
    if (!bg && onToken(u.token)) {
      problems.push(`--${u.token} em ${u.selector}: texto feito para outro fundo, sem fundo na regra nem par em PAIRS (ponha o par com o fundo e o motivo)`);
      continue;
    }
    if (!known(u.token) && !(u.fallback && rgb(u.fallback))) {
      problems.push(`--${u.token} em ${u.selector}: não é declarado em lugar nenhum${u.fallback ? `, e a reserva "${u.fallback}" não é #rrggbb` : ', e a cor vira a herdada'}`);
      continue;
    }
    add(u.token, u.fallback, bg ? [bg] : BACKGROUNDS, u.selector);
  }
  for (const t of THEMES) {
    if (!all[t]) {
      problems.push(`o tema ${t} não está no site.css`);
      continue;
    }
    for (const g of groups.values()) {
      const fg = value(t, g.token) ?? g.fallback ?? null;
      const fgRgb = fg && rgb(fg);
      const used = g.selectors.length ? ` (em ${g.selectors.slice(0, 3).join(', ')}${g.selectors.length > 3 ? `, e mais ${g.selectors.length - 3}` : ''})` : '';
      if (!fgRgb) {
        problems.push(`--${g.token} no tema ${t}: ${fg === null ? 'não declarado' : `"${fg}" não é uma cor #rrggbb`}${used}`);
        continue;
      }
      for (const bgName of g.bgs) {
        const bg = value(t, bgName);
        const bgRgb = bg && rgb(bg);
        if (!bgRgb) {
          problems.push(`--${bgName} no tema ${t}: ${bg === null ? 'não declarado' : `"${bg}" não é uma cor #rrggbb`}${used}`);
          continue;
        }
        const r = ratio(fgRgb, bgRgb);
        const key = `${t}/${g.token}/${bgName}`;
        const need = key in large ? AA_LARGE : AA;
        rows.push({ theme: t, token: g.token, background: bgName, fg, bg, ratio: r, need });
        if (r < need) {
          problems.push(`--${g.token} (${fg}) no tema ${t}, sobre --${bgName} (${bg}): ${fmt(r)}:1, abaixo de ${fmt(need)}:1${used}`);
        }
      }
    }
  }
  return { problems, rows };
}

function selfTest() {
  const ok = (cond, msg) => {
    if (!cond) throw new Error(`autoteste: ${msg}`);
  };
  const theme = (name, extra = '') =>
    `[data-theme='${name}'] { --bg: #ffffff; --panel: #ffffff; --ink: #000000; --ink-soft: #333333; --accent-texto: #0e5a55; --gold: #7a5e16; --link: var(--ink); --perigo: #8c1b13; --ok: #14601f; ${extra}}`;
  // o --accent-strong dos três temas num bloco à parte (a última declaração vale)
  const shared = "[data-theme='classico'], [data-theme='escuro'], [data-theme='legivel'] { --accent-strong: #0b3b47; }";
  const good = [':root, ' + theme('classico'), theme('escuro'), theme('legivel'), shared].join('\n');
  // 1. tudo em AA passa
  ok(check(good).problems.length === 0, 'o caso bom falhou: ' + check(good).problems.join('; '));
  // 2. as razões conhecidas: preto sobre branco é 21:1
  ok(Math.abs(ratio([0, 0, 0], [255, 255, 255]) - 21) < 1e-9, 'preto sobre branco não deu 21');
  // 3. uma cor fraca falha, dizendo token, tema, fundo e razão
  const weak = good.replace("[data-theme='escuro'] { --bg: #ffffff; --panel: #ffffff; --ink: #000000; --ink-soft: #333333; --accent-texto: #0e5a55; --gold: #7a5e16", "[data-theme='escuro'] { --bg: #ffffff; --panel: #ffffff; --ink: #000000; --ink-soft: #333333; --accent-texto: #0e5a55; --gold: #b08d3a");
  const p3 = check(weak).problems;
  ok(p3.length === 2 && p3.every((p) => p.includes('--gold') && p.includes('tema escuro')) && p3.some((p) => p.includes('--bg')) && p3.some((p) => p.includes('--panel')) && p3.every((p) => /\d,\d\d:1/.test(p)), 'a cor fraca: ' + p3.join('; '));
  // 4. o `var()` é seguido no mesmo tema
  const viaVar = good.replace("--link: var(--ink); --perigo: #8c1b13; --ok: #14601f; }\n[data-theme='escuro']", "--link: var(--fraco); --fraco: #cccccc; --perigo: #8c1b13; --ok: #14601f; }\n[data-theme='escuro']");
  ok(check(viaVar).problems.some((p) => p.includes('--link (#cccccc) no tema classico')), 'o var() não foi seguido: ' + check(viaVar).problems.join('; '));
  // 5. a última declaração vence (como no navegador)
  const later = good + `\n[data-theme='legivel'] { --ink: #eeeeee; }`;
  ok(check(later).problems.some((p) => p.includes('--ink (#eeeeee) no tema legivel')), 'a declaração posterior não valeu');
  // 6. um tema que falta é falha
  ok(check([':root, ' + theme('classico'), theme('escuro')].join('\n')).problems.some((p) => p.includes('o tema legivel não está')), 'o tema ausente passou');
  // 7. um token que falta é falha
  ok(check(good.replace('--ok: #14601f; }\n[data-theme=\'escuro\']', '}\n[data-theme=\'escuro\']')).problems.some((p) => p.includes('--ok no tema classico: não declarado')), 'o token ausente passou');
  // 8. uma cor que não é #rrggbb é falha, e não passa calada
  ok(check(good.replace('--gold: #7a5e16; --link: var(--ink); --perigo: #8c1b13; --ok: #14601f; }\n[data-theme=\'escuro\']', '--gold: rgb(1,2,3); --link: var(--ink); --perigo: #8c1b13; --ok: #14601f; }\n[data-theme=\'escuro\']')).problems.some((p) => p.includes('não é uma cor')), 'a cor em rgb() passou');
  // 9. o texto grande nomeado aceita 3:1, e só ele
  const mid = good.replace("--gold: #7a5e16; --link: var(--ink); --perigo: #8c1b13; --ok: #14601f; }\n[data-theme='escuro']", "--gold: #8a8a8a; --link: var(--ink); --perigo: #8c1b13; --ok: #14601f; }\n[data-theme='escuro']");
  ok(check(mid).problems.length === 2, 'o cinza 3,4:1 devia falhar nos dois fundos');
  ok(check(mid, { 'classico/gold/bg': 't', 'classico/gold/panel': 't' }).problems.length === 0, 'o texto grande nomeado falhou');
  // 10. uma regra de dentro do tema não muda o token do tema
  ok(check(good + `
[data-theme='classico'] .card { --ink: #eeeeee; }`).problems.length === 0, 'a regra de dentro do tema mudou o token');
  // 11. o seletor com aspas duplas também conta
  ok(check(good.replaceAll("'", '"')).problems.length === 0, 'aspas duplas no seletor');
  // 12. texto grande sem motivo escrito é falha
  ok(check(good, { 'classico/gold/bg': '  ' }).problems.some((p) => p.includes('sem motivo escrito')), 'o motivo vazio passou');
  // 13. a varredura: um `color: var(--x)` fora da lista entra na conta, com o seletor
  const withAccent = (rules) => [':root, ' + theme('classico', '--accent: #00bab4; '), theme('escuro', '--accent: #0e5a55; '), theme('legivel', '--accent: #0e5a55; '), shared, rules].join('\n');
  const p13 = check(withAccent('.gal-todas { border: 1px solid var(--accent); color: var(--accent); }')).problems;
  ok(p13.length === 2 && p13.every((p) => p.includes('--accent (#00bab4) no tema classico') && p.includes('em .gal-todas')), 'a varredura: ' + p13.join('; '));
  // 14. o seletor que não é texto fica de fora; o `--on-*` com fundo na própria regra é conferido sobre ele
  const onAccent = (cls, esc, leg) => [':root, ' + theme('classico', `--accent: #00bab4; --on-accent: ${cls}; `), theme('escuro', `--accent: #0e5a55; --on-accent: ${esc}; `), theme('legivel', `--accent: #0e5a55; --on-accent: ${leg}; `), shared].join('\n');
  const p14 = check(onAccent('#0b3b47', '#ffffff', '#ffffff') + '\n.botao { background: var(--accent); color: var(--on-accent); }\n.dots[data-kind="centelha"] .dot { color: var(--accent); }').problems;
  ok(p14.length === 0, 'o par da regra ou o não texto: ' + p14.join('; '));
  const p14b = check(onAccent('#ffffff', '#ffffff', '#ffffff') + '\n.botao { background: var(--accent); color: var(--on-accent); }').problems;
  ok(p14b.length === 1 && p14b[0].includes('--on-accent (#ffffff) no tema classico, sobre --accent (#00bab4)') && p14b[0].includes('em .botao'), 'o par da regra não foi conferido: ' + p14b.join('; '));
  // 15. o token de escopo é seguido até o do tema, e o valor de escopo do tema vale por cima
  const p15 = check(withAccent('.modal { --m-texto: var(--accent); }\n.modal p { color: var(--m-texto); }')).problems;
  ok(p15.length === 2 && p15.every((p) => p.includes('--m-texto (#00bab4)') && p.includes('em .modal p')), 'o escopo não foi seguido: ' + p15.join('; '));
  ok(check(withAccent(".modal { --m-texto: var(--accent); }\n[data-theme='classico'] .modal { --m-texto: var(--ink); }\n.modal p { color: var(--m-texto); }")).problems.length === 0, 'o escopo do tema não valeu');
  // 16. um token que não existe: sem reserva é falha; com reserva, a reserva é conferida
  ok(check(good + '\n.x { color: var(--sumiu); }').problems.some((p) => p.includes('--sumiu em .x: não é declarado')), 'o token sumido passou');
  const p16 = check(good + '\n.x { color: var(--sumiu, #d98a6a); }').problems;
  ok(p16.length === 6 && p16.every((p) => p.includes('--sumiu (#d98a6a)')), 'a reserva não foi conferida: ' + p16.join('; '));
  // 17. `--on-*` sem fundo na regra e fora de PAIRS é par novo
  const loose = onAccent('#0b3b47', '#ffffff', '#ffffff') + '\n.barra a { color: var(--on-accent); }';
  ok(check(loose).problems.some((p) => p.includes('--on-accent em .barra a: texto feito para outro fundo')), 'o par novo passou');
  // 18. o par de PAIRS é conferido sobre o fundo dele, e o motivo vazio é falha
  ok(check(loose, LARGE, { pairs: { '.barra a': { bg: 'accent', why: 'link na barra' } } }).problems.length === 0, 'o par declarado falhou');
  ok(check(loose.replace('--on-accent: #0b3b47', '--on-accent: #ffffff'), LARGE, { pairs: { '.barra a': { bg: 'accent', why: 'link na barra' } } }).problems.some((p) => p.includes('sobre --accent (#00bab4)') && p.includes('em .barra a')), 'o par declarado não foi conferido');
  ok(check(loose, LARGE, { pairs: { '.barra a': { bg: 'accent', why: ' ' } } }).problems.some((p) => p.includes('PAIRS ".barra a" sem motivo escrito')), 'o motivo vazio do par passou');
  // 19. o par declarado que não bate com o fundo da regra é falha
  ok(check(onAccent('#0b3b47', '#ffffff', '#ffffff') + '\n.botao { background: var(--gold); color: var(--on-accent); }', LARGE, { pairs: { '.botao': { bg: 'accent', why: 'botão' } } }).problems.some((p) => p.includes('PAIRS ".botao" diz o fundo --accent, e a regra pinta --gold')), 'o par desatualizado passou');
  // 20. o `style` do HTML entra na conta, com a página
  const uses = styleUses('<p style="color: var(--accent);font-size: 1rem">a</p><p style="color: var(--accent)">b</p>', 'arvore/index.html');
  ok(uses.length === 1 && uses[0].selector === 'style em arvore/index.html', 'o style não foi lido: ' + JSON.stringify(uses));
  const p20 = check(withAccent(''), LARGE, { extra: uses }).problems;
  ok(p20.length === 2 && p20.every((p) => p.includes('em style em arvore/index.html')), 'o style não foi conferido: ' + p20.join('; '));
  // 21. cada paleta é conferida à parte: a cor fraca de uma não passa pela outra, nem a derruba
  const two = palettes(good + "\n:where([data-paleta='fraca'])[data-theme='escuro'] { --gold: #cccccc; }");
  ok(two.length === 2 && check(two[0].css).problems.length === 0 && check(two[1].css).problems.some((p) => p.includes('--gold (#cccccc) no tema escuro')), 'as paletas: ' + JSON.stringify(two.map((p) => check(p.css).problems)));
  console.log('contraste: autoteste ok (21 casos)');
}

if (process.argv[2] === '--autoteste') {
  selfTest();
} else {
  const dist = process.argv[2];
  if (!dist) {
    console.error('uso: node tools/ci/contraste.mjs <dist> | --autoteste');
    process.exit(2);
  }
  const css = readFileSync(join(dist, 'assets', 'site.css'), 'utf8');
  // os `style` de todas as páginas do dist (tarefa 066)
  const extra = [];
  const walk = (dir) => {
    for (const e of readdirSync(dir, { withFileTypes: true })) {
      const full = join(dir, e.name);
      if (e.isDirectory()) walk(full);
      else if (e.name.endsWith('.html')) extra.push(...styleUses(readFileSync(full, 'utf8'), relative(dist, full).split(sep).join('/')));
    }
  };
  walk(dist);
  const problems = [];
  const rows = [];
  for (const p of palettes(css)) {
    const got = check(p.css, LARGE, { extra });
    problems.push(...got.problems.map((x) => `paleta ${p.name}: ${x}`));
    rows.push(...got.rows.map((r) => ({ ...r, palette: p.name })));
  }
  for (const r of rows) console.log(`${r.palette.padEnd(7)} ${r.theme.padEnd(9)} --${r.token.padEnd(13)} sobre --${r.background.padEnd(6)} ${fmt(r.ratio).padStart(6)}:1 (mínimo ${fmt(r.need)})`);
  if (problems.length) {
    for (const p of problems) console.log(`FALHA ${p}`);
    console.log(`${problems.length} pares abaixo do AA`);
    process.exit(1);
  }
  console.log(`contraste: os ${rows.length} pares de texto dos três temas, em cada paleta, passam em AA`);
}
