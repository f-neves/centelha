// roller.mjs · o rolador de dados (src/components/RoladorDados.astro) na
// referência de paridade.
//
// Usado por gen-references.mjs. O `<script>` do componente roda de verdade,
// sem mudança (o gerador só tira os tipos com o esbuild e acrescenta UMA linha
// que mostra o `parseBonus`), num DOM de mentira com os campos do formulário.
// O `Math.random` é o Mulberry32 de uma semente por caso (o Rust usa o mesmo),
// e o `pool` é o do `motor.ts`. Dois grupos:
//
//   rolls   o clique em "Rolar": a entrada (os textos dos cinco campos e a
//           semente), a linha "Pool: ..." que a página escreve a cada tecla e,
//           lido do HTML que a página monta, o que saiu: as faces, quais
//           caíram, o +2 do pool, as faces do Bônus, o fixo, o total e, com
//           Alvo, o sucesso e as Margens. Os casos com `roll: false` só têm a
//           linha do pool (números tão grandes que a página travaria).
//   bonus   o `parseBonus` sozinho: o texto do campo e { dice, flat }.
//   pools   o `pool` do `motor.ts` sozinho: Atributo e Habilidade (também negativos e
//           com fração) e { dados, bonus, soma }.
//
// Se o `<script>` mudar de forma (outro número de blocos, outro `import`, a
// linha do gancho sumir) ou o HTML trouxer algo que o gerador não conhece, ele
// para.

import fs from 'node:fs';

const IMPORT = "import { pool } from '../lib/motor';\n";
const ANCHOR = "    const sep = '<span class=\"sep\">-</span>';\n";

export async function loadRoller({ transform, file, pool, semeadoDe }) {
  const text = fs.readFileSync(file, 'utf8');
  const blocks = [...text.matchAll(/<script>([\s\S]*?)<\/script>/g)];
  if (blocks.length !== 1) throw new Error(`esperava um <script> em ${file}, achei ${blocks.length}`);
  let code = blocks[0][1];
  if (code.split(IMPORT).length !== 2) throw new Error(`o import do pool mudou em ${file}`);
  if (code.split(ANCHOR).length !== 2) throw new Error(`o parseBonus mudou de lugar em ${file}`);
  code = code.replace(IMPORT, '').replace(ANCHOR, `${ANCHOR}    __hooks.parseBonus = parseBonus;\n`);
  const js = (await transform(code, { loader: 'ts' })).code;

  // o DOM de mentira: os campos, e os gestores que a página registra neles
  const fields = {};
  const field = (k) => (fields[k] ||= {
    value: '', textContent: '', hidden: true, innerHTML: '', on: {},
    addEventListener(type, fn) { (this.on[type] ||= []).push(fn); },
  });
  const root = {
    querySelector(sel) {
      const m = /^\[data-rd="(\w+)"\]$/.exec(sel);
      if (!m) throw new Error(`seletor que o gerador não conhece: ${sel}`);
      return field(m[1]);
    },
  };
  const document = { querySelectorAll(sel) { if (sel !== '.rolador') throw new Error(sel); return [root]; } };
  let next = () => { throw new Error('sem semente'); };
  const math = Object.create(Math);
  math.random = () => next();
  const hooks = {};
  // eslint-disable-next-line no-new-func
  new Function('document', 'pool', 'Math', '__hooks', js)(document, pool, math, hooks);
  if (typeof hooks.parseBonus !== 'function') throw new Error('o parseBonus não saiu do script');

  const num = (s) => Number(s);
  function readHtml(html, poolBonus) {
    const m = /^<div class="rd-dice">([\s\S]*?)<\/div><div><span class="rd-total">([^<]*)<\/span> <span class="muted">\(([\s\S]*?)\)<\/span><\/div>([\s\S]*)$/.exec(html);
    if (!m) throw new Error(`HTML do resultado que o gerador não conhece: ${html}`);
    const [, dice, total, , res] = m;
    const tokens = [...dice.matchAll(/<span class="die ?(dropped|bonus)?">([^<]*)<\/span>|<span class="sep">-<\/span>|<span class="sep plus">([^<]*)<\/span>/g)];
    if (tokens.map((t) => t[0]).join('') !== dice) throw new Error(`dados que o gerador não conhece: ${dice}`);
    const rolls = [];
    const dropped = [];
    const bonusRolls = [];
    const plus = [];
    for (const t of tokens) {
      if (t[0].startsWith('<span class="die')) {
        if (t[1] === 'bonus') bonusRolls.push(num(t[2]));
        else {
          if (t[1] === 'dropped') dropped.push(rolls.length);
          rolls.push(num(t[2]));
        }
      } else if (t[3] !== undefined) plus.push(t[3]);
    }
    // depois dos dados: `+2` do pool (se há), `+` antes dos dados do Bônus (se há), o fixo (se não é 0)
    if (poolBonus) {
      if (plus.shift() !== '+2') throw new Error(`faltou o +2 do pool: ${dice}`);
    }
    if (bonusRolls.length && plus.shift() !== '+') throw new Error(`faltou o + dos dados do Bônus: ${dice}`);
    let flat = 0;
    if (plus.length) {
      const f = /^([+\u2212])(.+)$/.exec(plus.shift());
      if (!f || plus.length) throw new Error(`fixo que o gerador não conhece: ${dice}`);
      flat = (f[1] === '+' ? 1 : -1) * num(f[2]);
    }
    let success = null;
    let margins = null;
    let target = null;
    if (res) {
      const r = /^<p class="rd-res (ok|fail)">(?:Sucesso! supera|Falha: não supera) ([^ ·<]*)(?: · (\S+) Margems? \(\+\3d6\))?<\/p>$/.exec(res);
      if (!r) throw new Error(`resultado que o gerador não conhece: ${res}`);
      success = r[1] === 'ok';
      target = num(r[2]);
      margins = r[3] ? num(r[3]) : 0;
    }
    return { rolls, dropped, poolBonus: !!poolBonus, bonusRolls, flat, total: num(total), success, target, margins };
  }

  function readPool(line) {
    const m = /^Pool: (\S+?)d6( \+2)?(?: · \+(\S+?)d6 descartando (\S+))?$/.exec(line);
    if (!m) throw new Error(`linha do pool que o gerador não conhece: ${line}`);
    return { dice: num(m[1]), bonus: m[2] ? 2 : 0 };
  }

  return {
    parseBonus: (s) => hooks.parseBonus(s),
    pool: (a, h) => pool(a, h),
    run({ atr, hab, esp, bonus, alvo, seed, roll }) {
      field('atr').value = atr; field('hab').value = hab; field('esp').value = esp;
      field('bonus').value = bonus; field('alvo').value = alvo;
      for (const k of ['atr', 'hab', 'esp']) for (const fn of fields[k].on.input || []) fn();
      const poolLine = fields.pool.textContent;
      const p = readPool(poolLine);
      const out = { poolLine, pool: p };
      if (roll !== false) {
        next = semeadoDe(seed);
        fields.out.innerHTML = '';
        for (const fn of fields.roll.on.click) fn();
        out.result = readHtml(fields.out.innerHTML, p.bonus);
      }
      return out;
    },
  };
}

// ---------------------------------------------------------------- os casos

export const ROLLER_SEED = 20261203;

// os textos do campo Bônus: as formas que a regex aceita, as que recusa e as de borda
const BONUS_TEXTS = [
  '', ' ', '+2', '-1', '4', '+4', '2d6', '+2d6', '-2d6', '2D6', '1d6+2', '1d6 +2', '1d6 + 2', '1D6 - 2', '2d6+1d6', '+1d6+1d6-3',
  'd6', 'd', '2d', 'D', '-d', '+d', '-d6', '+d6', '-1d6', '-1d', '+2d', '0d6', '0d', '00d6', '007d6', '3d6-1d6', '3d6 -1d6',
  'd6d6', 'dd', 'd+d', '2d12', '2d66', '1d66', '1d6d', 'd7', '2d7', '1e3', '2e1d6', 'x', 'abc', 'dado', 'dados', '5 dados',
  '1,5', '1.5', '+1.5d6', '1.5d6', '2d6.5', '--2', '+-2', '-+2', '2-', '2+', '+', '-', '++', '1d6+', '+1d6-', '5-d6', '5+d6', '5d6',
  '\u22121', '\u22122d6', '\u2212', '1\u20132', '\t2d6\t', '\u00a02d6', '2\u00a0d\u00a06', '2\n d6', '+ 2 d 6 + 3', '\ufeff2d6', '\u30002d6',
  '\uff11d6', '\u0661d6', 'dd6', '6d6d6', '1d6 1d6', '1d6,2d6', '(2d6)', '2d6 (I)', '[2d6]', '1d6+2d6+3d6+4', '10d6', '20d6', '12', '-12', '+12',
  '99999999999999999999', '-99999999999999999999', '1000000000000000000000d6', '123456789012345678901234567890',
  '9007199254740993', '0.5', '1d6\u00a0\u00a0+\u00a0\u00a02', 'D6', 'd6 d6', 'Dd', 'dD6', '3D', '3d 6', '3 d6',
];

export function buildRollerCases({ roller, semeadoDe }) {
  const rolls = [];
  const bonus = [];
  const seedOf = (i) => ROLLER_SEED + i;
  const add = (c) => {
    // os dados de verdade só quando a página consegue rolar (poucos dados)
    const r = roller.run({ ...c, seed: seedOf(rolls.length) });
    rolls.push({ in: { ...c, seed: seedOf(rolls.length) }, ...r });
  };

  // 1) o pool, a Especialidade e o empate: Atributo e Habilidade de 0 a 10
  for (let a = 0; a <= 10; a++) {
    for (let h = 0; h <= 10; h++) {
      const dados = Math.floor((a + h) / 2);
      const esps = [...new Set([0, 1, 2, dados, dados + 1, dados + 3, 6, 11])];
      for (const e of esps) add({ atr: String(a), hab: String(h), esp: String(e), bonus: '', alvo: '' });
    }
  }
  // 2) o campo Bônus e o Alvo, em pools de cada forma
  const pools = [[0, 0], [1, 0], [3, 3], [4, 3], [5, 5], [10, 9], [2, 7]];
  const alvos = ['', '0', '5', '12', '20'];
  let i = 0;
  for (const [a, h] of pools) {
    for (const b of BONUS_TEXTS) {
      if (roller.parseBonus(b).dice > 50) continue; // dados demais para a página rolar: só no `bonus`
      const alvo = alvos[i++ % alvos.length];
      const esp = String([0, 1, 2, 4][i % 4]);
      add({ atr: String(a), hab: String(h), esp, bonus: b, alvo });
    }
  }
  // 3) os campos escritos de formas estranhas (o `parseInt` e o `|| 0` do `num`)
  const odd = ['', ' ', '0', '3', '03', '3.7', '3.2', '-2', '-0', '+4', ' 5', '5 ', '5x', 'x5', 'abc', '1e1', '2e0', '0x10', '0X3', '0x', '1,5',
    '.5', '5.', '\u00a07', '\t8', '1_0', '\u0663', '\uff13', '10', '7', '9'];
  for (const v of odd) {
    add({ atr: v, hab: '3', esp: '0', bonus: '', alvo: '' });
    add({ atr: '4', hab: v, esp: '0', bonus: '', alvo: '' });
    add({ atr: '4', hab: '3', esp: v, bonus: '', alvo: '' });
    add({ atr: '4', hab: '3', esp: '1', bonus: '', alvo: v });
  }
  // 4) números enormes: só a linha do pool (a página travaria ao rolar)
  for (const v of ['100000000000000000000000', '99999999999999999999', '1000000000000000000000', '9007199254740993', '123456789012345678']) {
    add({ atr: v, hab: '3', esp: '0', bonus: '', alvo: '', roll: false });
    add({ atr: '4', hab: v, esp: '2', bonus: '', alvo: '', roll: false });
    add({ atr: '4', hab: '3', esp: v, bonus: '', alvo: '', roll: false });
  }
  // 5) sorteio: campos e Bônus ao acaso (semente fixa)
  const rnd = semeadoDe(ROLLER_SEED);
  const pick = (xs) => xs[Math.floor(rnd() * xs.length)];
  const PIECES = ['+', '-', '1', '2', '3', '10', 'd', 'd6', 'D6', ' ', '2d6', 'd6+', '+2', '-1', '0', '6', 'x', '\u2212'];
  for (let n = 0; n < 1500; n++) {
    let b = '';
    for (let k = Math.floor(rnd() * 6); k >= 0; k--) b += pick(PIECES);
    if (roller.parseBonus(b).dice > 50) continue;
    add({
      atr: String(Math.floor(rnd() * 13)), hab: String(Math.floor(rnd() * 13)), esp: String(Math.floor(rnd() * 8)),
      bonus: b, alvo: pick(['', '', '0', '3', '9', '15', '25', String(Math.floor(rnd() * 30))]),
    });
  }

  // o parseBonus sozinho: os textos acima, mais os do sorteio e os que só ele aguenta
  const texts = [...new Set([...BONUS_TEXTS, ...rolls.map((c) => c.in.bonus)])];
  for (let n = 0; n < 1500; n++) {
    let b = '';
    for (let k = Math.floor(rnd() * 8); k >= 0; k--) b += pick(PIECES);
    texts.push(b);
  }
  for (const t of texts) bonus.push({ text: t, out: roller.parseBonus(t) });
  // o pool sozinho, também onde a página não chega (negativo, fração)
  const poolCases = [];
  const xs = [-3, -2, -1, -0.5, 0, 0.5, 1, 1.5, 2, 2.5, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 50, 101];
  for (const a of xs) for (const h of xs) poolCases.push({ args: [a, h], out: roller.pool(a, h) });
  return { rolls, bonus, pools: poolCases };
}
