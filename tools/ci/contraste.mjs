#!/usr/bin/env node
// O contraste das cores de texto dos três temas (tarefas 062 e 064).
//
// Lê as cores do próprio `assets/site.css` do dist (sem número fixo aqui) e
// confere cada cor de texto sobre `--bg` e sobre `--panel`, nos três temas,
// contra o AA da WCAG: 4,5:1. O 3:1 vale só para os pares de texto grande
// listados em `LARGE`, cada um com o motivo escrito. Uma variável que aponta
// para outra (`--link: var(--accent-strong)`) é resolvida no mesmo tema.
//
// As cores de texto são as de `TEXT` mais todo token que o CSS põe em
// `color: var(--x)` (a varredura, tarefa 064): uma regra nova com
// `color: var(--accent)` entra na conta sem ninguém lembrar de pôr o token na
// lista, e a falha diz o seletor. Ficam de fora só os tokens de
// `OTHER_BACKGROUND` (texto sobre outro fundo, como o `--on-accent` dos botões)
// e os seletores de `NOT_TEXT` (o que pinta com `color` mas não é texto), cada
// um com o motivo. Um token de escopo (`--b-texto: var(--ink)` dentro de
// `.busca-modal`) é seguido até o token do tema. `color` com outro valor
// (`color-mix`, cor fixa, `inherit`) não entra: a conta só sabe ler token.
//
// Uso: node tools/ci/contraste.mjs <dist>
//      node tools/ci/contraste.mjs --autoteste

import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const THEMES = ['classico', 'escuro', 'legivel'];
const BACKGROUNDS = ['bg', 'panel'];
// as cores que o site usa para texto
const TEXT = ['ink', 'ink-soft', 'accent-texto', 'accent-strong', 'gold', 'link', 'perigo', 'ok'];
// pares de texto grande, que bastam com 3:1: "tema/token/fundo" → motivo
// (nenhum hoje); um motivo vazio é falha
const LARGE = {};
// tokens de texto sobre outro fundo, fora dos pares de `--bg` e `--panel`
const OTHER_BACKGROUND = {
  'on-accent': 'texto sobre --accent (botões, chips e a página atual do índice)',
  'on-accent-strong': 'texto sobre --accent-strong (cabeçalho das tabelas)',
  'on-perigo': 'texto sobre --perigo (botão de apagar com o ponteiro em cima)',
  'b-chip-on-fg': 'texto do chip marcado da busca, sobre --b-chip-on-bg',
  'b-mark-fg': 'texto marcado na busca, sobre --b-mark-bg',
};
// seletores que pintam com `color` o que não é texto
const NOT_TEXT = {
  '.dots[data-kind="centelha"] .dot': 'a faísca apagada da ficha é um SVG em currentColor, no teal das outras bolinhas',
  '.crumbs .crumb-sep': 'o separador da trilha é enfeite (aria-hidden)',
  '.cfundo .bg-seal': 'o selo do fundo é desenho, com opacidade baixa',
};
const AA = 4.5;
const AA_LARGE = 3;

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

/** Cada `color: var(--x)` do CSS (só a propriedade `color`, com o valor
 * inteiro num `var()`): `[{ selector, token, fallback }]`. */
export function colorUses(css) {
  const plain = css.replace(/\/\*[\s\S]*?\*\//g, '');
  const out = [];
  for (const m of plain.matchAll(/([^{}]*)\{([^{}]*)\}/g)) {
    const selector = m[1].trim().replace(/\s+/g, ' ');
    for (const d of m[2].matchAll(/(?:^|[;{\s])color\s*:\s*var\(--([\w-]+)\s*(?:,\s*([^)]+))?\)\s*(?:!important\s*)?(?=;|$)/g)) {
      for (const one of selector.split(',').map((x) => x.trim())) out.push({ selector: one, token: d[1], fallback: d[2]?.trim() ?? null });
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

/** Confere o CSS; devolve { problems, rows }. */
export function check(css, large = LARGE, lists = {}) {
  const text = lists.text ?? TEXT;
  const other = lists.other ?? OTHER_BACKGROUND;
  const notText = lists.notText ?? NOT_TEXT;
  const all = themes(css);
  const problems = [];
  const rows = [];
  for (const [key, why] of Object.entries(large)) {
    if (typeof why !== 'string' || !why.trim()) problems.push(`LARGE "${key}" sem motivo escrito`);
  }
  // os tokens de texto: a lista mais a varredura; cada um com os seletores
  // que o usam (para a mensagem) e, se não for do tema, a cor de reserva
  const where = new Map(text.map((t) => [t, []]));
  const fallbacks = new Map();
  const scope = scoped(css);
  const declared = (name) => THEMES.some((t) => all[t] && name in all[t]);
  const pending = colorUses(css).filter((u) => !(u.token in other) && !(u.selector in notText));
  while (pending.length) {
    const u = pending.shift();
    if (declared(u.token)) {
      if (!where.has(u.token)) where.set(u.token, []);
      where.get(u.token).push(u.selector);
    } else if (scope[u.token]) {
      // token de escopo: cada valor dele é conferido como se estivesse no `color`
      for (const v of scope[u.token]) {
        const ref = v.value.match(/^var\(--([\w-]+)\)$/);
        if (ref && !(ref[1] in other)) pending.push({ selector: `${u.selector} (--${u.token})`, token: ref[1], fallback: null });
        else if (!ref) problems.push(`--${u.token} (${v.value}) em ${u.selector}: cor fixa num token de escopo, que a conferência não sabe pôr sobre o fundo`);
      }
    } else if (u.fallback && rgb(u.fallback)) {
      fallbacks.set(u.token, u.fallback);
      if (!where.has(u.token)) where.set(u.token, []);
      where.get(u.token).push(u.selector);
    } else {
      problems.push(`--${u.token} em ${u.selector}: não é declarado em lugar nenhum${u.fallback ? `, e a reserva "${u.fallback}" não é #rrggbb` : ', e a cor vira a herdada'}`);
    }
  }
  for (const t of THEMES) {
    const vars = all[t];
    if (!vars) {
      problems.push(`o tema ${t} não está no site.css`);
      continue;
    }
    for (const token of where.keys()) {
      const fg = resolve(vars, token) ?? fallbacks.get(token) ?? null;
      const fgRgb = fg && rgb(fg);
      const used = where.get(token).length ? ` (em ${where.get(token).slice(0, 3).join(', ')}${where.get(token).length > 3 ? `, e mais ${where.get(token).length - 3}` : ''})` : '';
      if (!fgRgb) {
        problems.push(`--${token} no tema ${t}: ${fg === null ? 'não declarado' : `"${fg}" não é uma cor #rrggbb`}`);
        continue;
      }
      for (const bgName of BACKGROUNDS) {
        const bg = resolve(vars, bgName);
        const bgRgb = bg && rgb(bg);
        if (!bgRgb) {
          problems.push(`--${bgName} no tema ${t}: ${bg === null ? 'não declarado' : `"${bg}" não é uma cor #rrggbb`}`);
          continue;
        }
        const r = ratio(fgRgb, bgRgb);
        const key = `${t}/${token}/${bgName}`;
        const need = key in large ? AA_LARGE : AA;
        rows.push({ theme: t, token, background: bgName, fg, bg, ratio: r, need });
        if (r < need) {
          problems.push(`--${token} (${fg}) no tema ${t}, sobre --${bgName} (${bg}): ${fmt(r)}:1, abaixo de ${fmt(need)}:1${used}`);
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
  // 14. o token de outro fundo e o seletor que não é texto ficam de fora
  const p14 = check(withAccent('.botao { background: var(--accent); color: var(--on-accent); }\n.dots[data-kind="centelha"] .dot { color: var(--accent); }')).problems;
  ok(p14.length === 0, 'outro fundo ou não texto entrou: ' + p14.join('; '));
  // 15. o token de escopo é seguido até o do tema
  const p15 = check(withAccent('.modal { --m-texto: var(--accent); }\n.modal p { color: var(--m-texto); }')).problems;
  ok(p15.length === 2 && p15.every((p) => p.includes('--accent (#00bab4)') && p.includes('.modal p (--m-texto)')), 'o escopo não foi seguido: ' + p15.join('; '));
  // 16. um token que não existe: sem reserva é falha; com reserva, a reserva é conferida
  ok(check(good + '\n.x { color: var(--sumiu); }').problems.some((p) => p.includes('--sumiu em .x: não é declarado')), 'o token sumido passou');
  const p16 = check(good + '\n.x { color: var(--sumiu, #d98a6a); }').problems;
  ok(p16.length === 6 && p16.every((p) => p.includes('--sumiu (#d98a6a)')), 'a reserva não foi conferida: ' + p16.join('; '));
  console.log('contraste: autoteste ok (16 casos)');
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
  const { problems, rows } = check(css);
  for (const r of rows) console.log(`${r.theme.padEnd(9)} --${r.token.padEnd(13)} sobre --${r.background.padEnd(6)} ${fmt(r.ratio).padStart(6)}:1 (mínimo ${fmt(r.need)})`);
  if (problems.length) {
    for (const p of problems) console.log(`FALHA ${p}`);
    console.log(`${problems.length} pares abaixo do AA`);
    process.exit(1);
  }
  console.log(`contraste: os ${rows.length} pares de texto dos três temas passam em AA`);
}
