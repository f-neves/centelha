// As peças com que se descreve um mapa pronto (`tools/grid/mapas-prontos.mjs`). Tudo em centímetros inteiros.

/** A espessura de todo muro, e a de toda abertura: o muro é tão grosso quanto a porta. */
export const THICK = 20;

export const rect = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
export const floor = (points, more = {}) => ({ tipo: 'piso', pontos: points, ...more });
/**
 * O teto `teto`, em altura absoluta, sobre `points` (ADR 0024). É um piso sem altura, que não muda o chão. Onde dois se cobrem vale o
 * último. Lugar aberto não tem teto.
 */
export const roof = (points, teto) => floor(points, { teto });
/** O teto sobre o retângulo de cantos opostos (`x0`, `y0`) e (`x1`, `y1`): numa sala, os eixos dos muros. */
export const roofed = (x0, y0, x1, y1, teto) => roof(rect(x0, y0, x1 - x0, y1 - y0), teto);
export const rough = (points) => ({ tipo: 'terreno-dificil', pontos: points });
/** Uma cobertura baixa: dá para ver por cima de pé, e quem está atrás fica protegido. */
export const low = (de, ate, espessura = 40) => ({ de, ate, espessura, tapa: true, topo: 100 });
/** Um pilar ou tronco, do chão ao teto. */
export const pillar = (x, y, size = 60) => ({ de: [x - size / 2, y], ate: [x + size / 2, y], espessura: size, tapa: true });

/** A largura, o comprimento e a altura de costume de cada objeto: as do editor (`centelha_mapas::objects::usual`). */
const USUAL = {
  cadeira: [40, 40, 90], mesa: [160, 80, 80], 'mesa-de-carvalho': [200, 100, 80], caixote: [80, 60, 60],
  'bau-com-ferragens': [100, 60, 60], barril: [60, 60, 90], estante: [100, 40, 180],
};
/**
 * Um objeto do motor (ADR 0019) com o meio em (`x`, `y`). `size`: a largura, o comprimento e a altura, no lugar das de costume; `true`, as
 * de costume com um quarto de volta. O barril é um octógono.
 */
export function thing(tipo, x, y, size = false) {
  const [a, b, tall] = USUAL[tipo];
  const [w, h, altura] = Array.isArray(size) ? size : size ? [b, a, tall] : [a, b, tall];
  const [x0, y0, x1, y1] = [x - w / 2, y - h / 2, x + w / 2, y + h / 2];
  if (tipo !== 'barril') return { tipo, pontos: rect(x0, y0, w, h), altura };
  const c = Math.floor((w * 29) / 100);
  return { tipo, pontos: [[x0 + c, y0], [x1 - c, y0], [x1, y0 + c], [x1, y1 - c], [x1 - c, y1], [x0 + c, y1], [x0, y1 - c], [x0, y0 + c]], altura };
}

/**
 * Um muro reto de `a` a `b` com as aberturas dadas (`em`: a distância do começo; `largura`; `tipo`; `secreta`). Os pedaços terminam no
 * mesmo ponto, no eixo: não sobra fresta.
 */
export function wall(a, b, openings = []) {
  const size = Math.hypot(b[0] - a[0], b[1] - a[1]);
  const at = (d) => [Math.round(a[0] + ((b[0] - a[0]) * d) / size), Math.round(a[1] + ((b[1] - a[1]) * d) / size)];
  const out = [];
  let from = 0;
  for (const o of [...openings].sort((p, q) => p.em - q.em)) {
    if (o.em > from) out.push({ de: at(from), ate: at(o.em), espessura: THICK, tapa: true });
    out.push({ de: at(o.em), ate: at(o.em + o.largura), espessura: THICK, tipo: o.tipo, estado: 'fechada', secreta: !!o.secreta, quem_abre: 'todos' });
    from = o.em + o.largura;
  }
  if (from < size) out.push({ de: at(from), ate: b, espessura: THICK, tapa: true });
  return out;
}

/** O canto cheio: o muro deitado passa meia espessura de cada ponta, e não sobra o dente entre os dois. */
export const corner = (walls) => walls.map((w, i) => ({ ...w, de: i ? w.de : [w.de[0] + Math.sign(w.de[0] - w.ate[0]) * (THICK / 2), w.de[1]], ate: i < walls.length - 1 ? w.ate : [w.ate[0] + Math.sign(w.ate[0] - w.de[0]) * (THICK / 2), w.ate[1]] }));

export const door = (em) => ({ em, largura: 100, tipo: 'porta' });
/** Uma porta que os jogadores veem como muro até o Mestre a revelar. */
export const hidden = (em) => ({ ...door(em), secreta: true });
export const pane = (em, largura = 100) => ({ em, largura, tipo: 'janela' });

/**
 * Um tronco ou rochedo de raio `r`. Até 60 cm é um muro só, um bloco virado para qualquer lado: cada muro a mais pesa na conta
 * da vista. Maior, um hexágono, feito de três muros cruzados. `topo` é a altura absoluta dele.
 */
export function round(x, y, r, { topo, turn = 0 } = {}) {
  const small = r <= 60;
  const reach = small ? r * 0.65 : (r * Math.sqrt(3)) / 2;
  return (small ? [turn] : [turn, turn + 60, turn + 120]).map((degrees) => {
    const a = (degrees * Math.PI) / 180;
    const [dx, dy] = [Math.round(Math.cos(a) * reach), Math.round(Math.sin(a) * reach)];
    return { de: [x - dx, y - dy], ate: [x + dx, y + dy], espessura: small ? 2 * Math.round(r * 0.8) : r, tapa: true, ...(topo === undefined ? {} : { topo }) };
  });
}

/** O sorteio que dá sempre o mesmo: de 0 a 1, pela semente. */
export function dice(seed) {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), s | 1);
    t = (t + Math.imul(t ^ (t >>> 7), t | 61)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Uma mancha de borda irregular: uma elipse de raios `rx` e `ry` com a borda até `wild` para dentro. */
export function blob(cx, cy, rx, ry, seed, { wild = 0.25, sides = 14 } = {}) {
  const roll = dice(seed);
  return Array.from({ length: sides }, (_, i) => {
    const a = (i / sides) * 2 * Math.PI;
    const k = 1 - wild * roll();
    return [Math.round(cx + Math.cos(a) * rx * k), Math.round(cy + Math.sin(a) * ry * k)];
  });
}

/** Uma faixa ao longo de `points`, `[x, y, largura]` cada: o regato, a trilha, a vala de mato. */
export function band(points) {
  const sides = points.map(([x, y, w], i) => {
    const [a, b] = [points[Math.max(0, i - 1)], points[Math.min(points.length - 1, i + 1)]];
    const size = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const [nx, ny] = [(-(b[1] - a[1]) / size) * (w / 2), ((b[0] - a[0]) / size) * (w / 2)];
    return [[Math.round(x + nx), Math.round(y + ny)], [Math.round(x - nx), Math.round(y - ny)]];
  });
  return [...sides.map((s) => s[0]), ...sides.map((s) => s[1]).reverse()];
}

/** O que sobra do retângulo `[x0, y0, x1, y1]` sem os de `holes`, em retângulos que não se cobrem. */
export function around([x0, y0, x1, y1], holes) {
  const cuts = [...new Set([y0, y1, ...holes.flatMap((h) => [h[1], h[3]])])].filter((y) => y >= y0 && y <= y1).sort((a, b) => a - b);
  const done = [];
  let open = [];
  for (let i = 0; i + 1 < cuts.length; i += 1) {
    const [top, bottom] = [cuts[i], cuts[i + 1]];
    const taken = holes.filter((h) => h[1] < bottom && h[3] > top).map((h) => [Math.max(x0, h[0]), Math.min(x1, h[2])]).filter(([a, b]) => a < b).sort((a, b) => a[0] - b[0]);
    const free = [];
    let from = x0;
    for (const [a, b] of taken) {
      if (a > from) free.push([from, a]);
      from = Math.max(from, b);
    }
    if (from < x1) free.push([from, x1]);
    // a faixa igual à de cima continua a mesma
    const next = free.map(([a, b]) => open.find((r) => r[0] === a && r[2] === b) ?? [a, top, b, bottom]);
    done.push(...open.filter((r) => !next.includes(r)));
    for (const r of next) r[3] = bottom;
    open = next;
  }
  return [...done, ...open].map(([a, b, c, d]) => rect(a, b, c - a, d - b));
}

/** Os cantos opostos de um retângulo `x, y, largura, altura`. */
export const box = ([x, y, w, h]) => [x, y, x + w, y + h];

/**
 * Árvores espalhadas: troncos de raio `radii[0]` a `radii[1]`, a pelo menos `gap(x, y)` um do outro, só onde `free(x, y, r)` deixa.
 */
export function woods({ width, height, seed, radii, gap, free, tries = 4000, topo = [200, 280] }) {
  const roll = dice(seed);
  const trees = [];
  for (let i = 0; i < tries; i += 1) {
    const [x, y] = [Math.round(roll() * width), Math.round(roll() * height)];
    const r = Math.round(radii[0] + (radii[1] - radii[0]) * roll() ** 2);
    const [turn, tall] = [Math.round(roll() * 60), Math.round(topo[0] + (topo[1] - topo[0]) * roll())];
    const inside = x >= r + 40 && y >= r + 40 && x <= width - r - 40 && y <= height - r - 40;
    if (inside && free(x, y, r) && trees.every((t) => Math.hypot(t.x - x, t.y - y) >= t.r + r + gap(x, y))) trees.push({ x, y, r, turn, topo: tall });
  }
  return trees;
}

/** Os muros das árvores de [`woods`]. */
export const trunks = (trees) => trees.flatMap(({ x, y, r, turn, topo }) => round(x, y, r, { topo, turn }));

/** A distância de um ponto à linha quebrada `points`. */
export function away(x, y, points) {
  let best = Infinity;
  for (let i = 0; i + 1 < points.length; i += 1) {
    const [[ax, ay], [bx, by]] = [points[i], points[i + 1]];
    const t = Math.max(0, Math.min(1, ((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax) ** 2 + (by - ay) ** 2)));
    best = Math.min(best, Math.hypot(x - ax - t * (bx - ax), y - ay - t * (by - ay)));
  }
  return best;
}
