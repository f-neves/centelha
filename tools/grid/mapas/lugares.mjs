// Os campos de batalha do lote 6 (tarefa 174): cada um entra num grupo que já existe. A neve, o gelo e a areia não têm regra própria:
// são chão comum ou terreno difícil.
import { around, away, band, blob, dice, door, floor, hidden, low, pane, rect, roofed, rough, round, trunks, wall, woods } from './formas.mjs';
import { block, sill } from './ruinas.mjs';

const ALL = (width, height, altura) => floor(rect(0, 0, width, height), altura ? { altura } : {});
const gate = (em) => ({ ...door(em), largura: 200 });
/** Uma cerca de varas: barra o passo e deixa ver. */
const rail = (...points) => points.slice(1).map((ate, i) => ({ de: points[i], ate, espessura: 10, tapa: false, topo: 110 }));
/** As quatro paredes de uma casa, com as aberturas de cada lado: norte, leste, sul e oeste, medidas do oeste e do norte. */
const house = ([x, y, w, h], [north, east, south, west]) => [
  ...wall([x, y], [x + w, y], north), ...wall([x + w, y], [x + w, y + h], east), ...wall([x, y + h], [x + w, y + h], south), ...wall([x, y], [x, y + h], west),
];

// o salão do trono: o estrado a leste, uma galeria de cada lado, com duas escadas, e a sala do conselho atrás do trono
function throne() {
  const [x0, y0, x1, y1, back, UP] = [300, 200, 2900, 2000, 2500, 250];
  const stairs = [[[400, 210, 450, 290], 400, 850, 355], [[1950, 210, 450, 290], 2400, 1950, 355], [[400, 1700, 450, 290], 400, 850, 1845], [[1950, 1700, 450, 290], 2400, 1950, 1845]];
  return {
    nome: 'Salão do trono', largura: 3200, altura: 2200,
    regioes: [
      ALL(3200, 2200),
      // o salão, com as galerias, e a sala do conselho
      roofed(x0, y0, back, y1, 700), roofed(back, y0, x1, y1, 320),
      floor(rect(850, 200, 1100, 300), { altura: UP }), floor(rect(850, 1700, 1100, 300), { altura: UP }),
      ...stairs.map(([r, from, to, y]) => floor(rect(...r), { rampa: { de: [from, y, 0], ate: [to, y, UP] } })),
      // o estrado do trono, em dois degraus, e o degrau de trás da passagem
      floor(rect(2080, 800, 420, 600), { altura: 50 }), floor(rect(2230, 880, 270, 440), { altura: 100 }), floor(rect(2500, 920, 130, 180), { altura: 50 }),
      // o lustre e o estandarte caídos
      rough(blob(1330, 1100, 170, 150, 601)), rough(blob(760, 1560, 130, 90, 602)), rough(blob(2720, 1750, 110, 130, 603)),
    ],
    muros: [
      ...wall([x0, y0], [x1, y0], [pane(700), pane(1050), pane(1400)]), ...wall([x1, y0], [x1, y1], [door(1200)]),
      ...wall([x0, y1], [x1, y1], [pane(700), pane(1050), pane(1400)]), ...wall([x0, y0], [x0, y1], [gate(800)]),
      ...wall([back, y0], [back, y1], [door(100), hidden(740), door(1600)]),
      // o parapeito das galerias, com uma falha no meio, e a beira das escadas
      ...sill(UP + 90, [850, 510], [1300, 510]), ...sill(UP + 90, [1500, 510], [1950, 510]),
      ...sill(UP + 90, [850, 1690], [1300, 1690]), ...sill(UP + 90, [1500, 1690], [1950, 1690]),
      // as colunas, o trono, os braseiros e as mesas do banquete
      ...[800, 1150, 1500, 1850].flatMap((x) => [...round(x, 740, 45, { turn: 45 }), ...round(x, 1460, 45, { turn: 45 })]),
      block(2400, 1160, 80, 110, 260), ...round(2130, 860, 30, { topo: 150, turn: 45 }), ...round(2130, 1340, 30, { topo: 150, turn: 45 }),
      block(980, 920, 300, 80, 80), block(980, 1290, 300, 80, 80), block(1660, 920, 260, 80, 80), block(1660, 1290, 260, 80, 80),
      block(560, 860, 60, 140), block(560, 1340, 60, 140),
      // nas galerias, os bancos; na sala do conselho, a mesa e os armários
      block(1100, 235, 220, 50, UP + 90), block(1700, 235, 220, 50, UP + 90), block(1100, 1965, 220, 50, UP + 90), block(1700, 1965, 220, 50, UP + 90),
      block(2720, 1180, 110, 260, 80), block(2700, 235, 200, 50, 180), block(2640, 1965, 200, 50, 180),
      // fora: a estátua de cada lado da entrada
      ...round(160, 820, 45, { topo: 260, turn: 45 }), ...round(160, 1380, 45, { topo: 260, turn: 45 }), low([3060, 900], [3060, 1060], 60),
    ],
    beiras: [],
  };
}

// a biblioteca: o salão das estantes, o mezanino ao norte com duas escadas, duas salas a leste e a rua ao sul
function library() {
  const [x0, y0, x1, y1, side, UP] = [200, 150, 2600, 1600, 2100, 250];
  const shelf = (x, y, h = 280) => block(x, y, 40, h, 220);
  return {
    nome: 'Biblioteca', largura: 2800, altura: 2000,
    regioes: [
      ALL(2800, 2000),
      // as duas salas, e o salão por último: na divisa vale o dele, que passa por cima do mezanino
      roofed(side, y0, x1, y1, 280), roofed(x0, y0, side, y1, 600),
      floor(rect(200, 150, 1900, 300), { altura: UP }),
      floor(rect(210, 450, 190, 450), { rampa: { de: [305, 900, 0], ate: [305, 450, UP] } }), floor(rect(1900, 450, 190, 450), { rampa: { de: [1995, 900, 0], ate: [1995, 450, UP] } }),
      // os livros no chão
      rough(blob(960, 1020, 130, 90, 611)), rough(blob(1520, 640, 100, 120, 612)), rough(blob(2440, 380, 120, 110, 613)), rough(blob(2250, 1300, 90, 90, 614)),
    ],
    muros: [
      ...wall([x0, y0], [x1, y0], [pane(390), pane(880), pane(1370), pane(2270)]), ...wall([x1, y0], [x1, y1], [pane(400), door(1250)]),
      ...wall([x0, y1], [x1, y1], [pane(400), gate(900), pane(1500)]), ...wall([x0, y0], [x0, y1], [door(880)]),
      ...wall([side, y0], [side, y1], [door(830), door(1250)]), ...wall([side, 1130], [x1, 1130], [door(200)]),
      // o parapeito do mezanino, com uma falha no meio
      ...sill(UP + 90, [400, 460], [1050, 460]), ...sill(UP + 90, [1250, 460], [1900, 460]),
      // as estantes em fileiras, com o corredor de leitura entre elas
      ...[600, 840, 1080, 1320, 1560].map((x) => shelf(x, 680)), ...[600, 840, 1560, 1780].map((x) => shelf(x, 1360, 240)),
      // as mesas de leitura e o balcão da entrada
      block(1200, 1010, 220, 90, 80), block(1660, 1010, 220, 90, 80), block(600, 1010, 180, 90, 80), block(1200, 1290, 200, 60, 110),
      // no mezanino, as estantes encostadas
      ...[420, 860, 1420, 1860].map((x) => block(x, 180, 260, 40, UP + 200)), block(1150, 300, 120, 60, UP + 90),
      // a sala dos mapas e o arquivo
      block(2350, 680, 260, 130, 80), block(2290, 180, 280, 40, 200), block(2570, 950, 40, 260, 200), block(2360, 1570, 300, 40, 200), block(2460, 1300, 120, 70, 80),
      // a rua: a fonte, os bancos e uma carroça
      ...round(700, 1800, 60, { topo: 90 }), low([1500, 1800], [1640, 1800], 50), { de: [2050, 1780], ate: [2230, 1820], espessura: 90, tapa: true, topo: 140 }, low([330, 1850], [450, 1850], 50),
    ],
    beiras: [],
  };
}

// a aldeia: cinco casas em volta do poço, as hortas cercadas, o outeiro com a árvore velha e a trilha que passa no meio
function village() {
  const [width, height] = [4000, 3000];
  const homes = [[350, 350, 700, 500], [1650, 250, 600, 500], [2850, 350, 800, 600], [450, 2050, 600, 550], [2700, 2000, 850, 600]];
  const trees = [[1350, 300, 40], [120, 1100, 34], [180, 2780, 42], [1400, 2800, 36], [2450, 2850, 34], [3850, 250, 38], [3850, 2900, 40], [2550, 320, 32], [3880, 1900, 34], [1250, 1150, 30], [150, 180, 36]];
  return {
    nome: 'Aldeia', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      // as casas; a do sudeste, de portão largo, é mais alta
      ...homes.map(([x, y, w, h], i) => roofed(x, y, x + w, y + h, i === 4 ? 320 : 260)),
      // o outeiro, em dois degraus
      floor(rect(3150, 1250, 600, 480), { altura: 50 }), floor(rect(3280, 1340, 340, 290), { altura: 100 }),
      // as hortas, a lama do cocho e o mato
      ...[1950, 2130, 2310].map((y) => rough(rect(1560, y, 480, 110))), ...[1080, 1260].map((y) => rough(rect(420, y, 480, 110))),
      rough(blob(2450, 1180, 150, 100, 621)), rough(blob(2250, 2750, 190, 130, 622)), rough(blob(1300, 750, 120, 150, 623)), rough(blob(3750, 1050, 130, 110, 624)),
    ],
    muros: [
      ...house(homes[0], [[], [door(200)], [pane(150), door(450)], [pane(200)]]), ...house(homes[1], [[pane(250)], [pane(200)], [door(120)], [door(300)]]),
      ...house(homes[2], [[pane(150)], [door(420)], [door(150), pane(550)], [pane(200)]]), ...wall([3330, 350], [3330, 950], [door(150)]),
      ...house(homes[3], [[door(350)], [door(330)], [pane(250)], [pane(200)]]),
      ...house(homes[4], [[pane(100), gate(330), pane(650)], [door(350)], [pane(350)], [door(250)]]),
      // o que há nas casas
      block(560, 560, 160, 80, 80), block(912, 395, 200, 70, 50), block(1950, 420, 150, 80, 80), block(1720, 295, 120, 70, 50), block(3060, 620, 160, 90, 80),
      block(3560, 415, 150, 110, 50), block(3390, 820, 100, 60), block(700, 2300, 150, 80, 80), block(560, 2555, 200, 70, 50),
      block(3000, 2330, 320, 80, 80), block(3000, 2470, 320, 80, 80), block(3400, 2120, 100, 80), block(2770, 2100, 110, 70),
      // o poço, o cocho, a lenha, o feno e as carroças
      ...round(2000, 1400, 75, { topo: 80 }), block(2450, 1290, 220, 60, 70), low([1130, 730], [1130, 850], 70), block(2380, 560, 110, 160, 130),
      { de: [1420, 1500], ate: [1590, 1560], espessura: 100, tapa: true, topo: 140 }, { de: [2620, 1620], ate: [2770, 1560], espessura: 100, tapa: true, topo: 140 }, block(1180, 2450, 120, 150, 130), low([780, 1880], [960, 1900], 70),
      low([2420, 2250], [2420, 2400], 70), ...round(700, 1620, 50, { topo: 110 }), ...round(2850, 1180, 50, { topo: 120, turn: 20 }),
      // a árvore velha no outeiro, e uma pedra
      ...round(3450, 1480, 50, { topo: 330, turn: 10 }), ...round(3200, 1680, 40, { topo: 150, turn: 30 }),
      // as cercas, com uma falha ou duas em cada uma
      ...rail([1500, 2080], [1500, 1890], [1740, 1890]), ...rail([1880, 1890], [2100, 1890], [2100, 2480], [1500, 2480], [1500, 2220]),
      ...rail([360, 1200], [360, 1020], [960, 1020], [960, 1150]), ...rail([960, 1290], [960, 1430], [360, 1430], [360, 1340]),
      ...trunks(trees.map(([x, y, r], i) => ({ x, y, r, turn: (i * 23) % 60, topo: 210 + ((i * 37) % 4) * 20 }))),
    ],
    beiras: [],
  };
}

// o oásis: a água no meio, as palmeiras em volta, duas dunas em degraus de 50 cm, o acampamento da caravana e uma ruína
function oasis() {
  const [width, height] = [3600, 2600];
  const pool = [1800, 1300];
  // a mesma borda, encolhida: um degrau nunca passa do outro
  const rings = (x, y, rx, ry, seed, ks) => ks.map((k) => blob(x, y, rx, ry, seed, { wild: 0.16 }).map(([a, b]) => [Math.round(x + (a - x) * k), Math.round(y + (b - y) * k)]));
  const water = rings(...pool, 620, 400, 631, [1, 0.68]);
  const dunes = [rings(750, 620, 560, 400, 632, [1, 0.7, 0.4]), rings(2850, 2020, 600, 420, 633, [1, 0.72, 0.42])];
  const roll = dice(634);
  const palms = Array.from({ length: 13 }, (_, i) => {
    const a = ((i + 0.3 * roll()) / 13) * 2 * Math.PI;
    return { x: Math.round(pool[0] + Math.cos(a) * (700 + 110 * roll())), y: Math.round(pool[1] + Math.sin(a) * (480 + 100 * roll())), r: 22 + Math.round(8 * roll()), turn: Math.round(60 * roll()), topo: 240 + Math.round(60 * roll()) };
  });
  // a tenda, aberta no lado de baixo
  const tent = (x, y, w, h) => {
    const side = (w - 140) / 2;
    return [[[x, y], [x + w, y]], [[x, y], [x, y + h]], [[x + w, y], [x + w, y + h]], [[x, y + h], [x + side, y + h]], [[x + w - side, y + h], [x + w, y + h]]].map(([de, ate]) => ({ de, ate, espessura: 10, tapa: true, topo: 220 }));
  };
  const ruin = (topo, de, ate) => ({ de, ate, espessura: 40, tapa: true, topo });
  return {
    nome: 'Oásis no deserto', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      floor(water[0], { altura: -40 }), floor(water[1], { altura: -80 }), ...dunes.flatMap((d) => d.map((p, i) => floor(p, { altura: 50 * (i + 1) }))),
      rough(water[0]),
      // a areia fofa
      rough(blob(1500, 260, 260, 120, 635)), rough(blob(300, 1450, 180, 200, 636)), rough(blob(3330, 1250, 170, 230, 637)), rough(blob(1900, 2350, 280, 130, 638)),
    ],
    muros: [
      ...trunks(palms),
      // as pedras da margem e do deserto
      ...round(1800, 1290, 55, { topo: 20 }), ...round(1380, 860, 50, { topo: 110 }), ...round(2600, 1540, 50, { topo: 120, turn: 20 }), ...round(1080, 1640, 55, { topo: 130, turn: 40 }),
      ...round(3100, 1600, 50, { topo: 160, turn: 15 }), ...round(400, 1120, 50, { topo: 130 }), low([1980, 430], [2120, 470], 60), low([1500, 2130], [1640, 2100], 60),
      // no alto das dunas
      { ...low([640, 580], [700, 500], 40), topo: 240 }, { ...low([820, 700], [940, 680], 60), topo: 190 }, { ...low([2900, 2100], [2990, 2050], 40), topo: 240 }, { ...low([2720, 1960], [2840, 1930], 60), topo: 190 },
      // a caravana
      ...tent(2560, 180, 300, 300), ...tent(3060, 260, 300, 300), block(2960, 650, 130, 50), block(2740, 760, 150, 60), ...round(2950, 480, 35, { topo: 30 }),
      { de: [2420, 560], ate: [2440, 740], espessura: 80, tapa: true, topo: 140 }, block(3250, 760, 110, 45), low([3000, 900], [3160, 920], 60),
      // a ruína
      ruin(230, [420, 1950], [420, 2330]), ruin(90, [420, 2330], [620, 2330]), ruin(230, [820, 2330], [1100, 2330]), ruin(150, [420, 1950], [640, 1950]), ruin(70, [860, 1950], [1000, 1950]),
      ...round(760, 2140, 40, { topo: 160, turn: 45 }), ...round(960, 2140, 40, { topo: 80, turn: 45 }),
    ],
    beiras: [],
  };
}

// o lago gelado: o gelo liso e aberto no meio, a neve funda em volta com as trilhas pisadas, uma ilha, o trapiche, a cabana e um barco
// preso
function lake() {
  const [width, height, SHORE] = [3600, 2600, 50];
  const ice = blob(1800, 1300, 1260, 860, 641, { wild: 0.14, sides: 18 });
  const shrink = (points, [x, y], k) => points.map(([a, b]) => [Math.round(x + (a - x) * k), Math.round(y + (b - y) * k)]);
  const holes = [[1150, 1620, 190, 130, 642], [2480, 980, 200, 140, 643]].map(([x, y, rx, ry, seed]) => [blob(x, y, rx, ry, seed), [x, y]]);
  const trails = [[[0, 1250, 180], [420, 1230, 180], [700, 1270, 180]], [[2900, 1330, 180], [3250, 1300, 180], [3600, 1340, 180]], [[1700, 0, 180], [1740, 280, 180], [1720, 560, 180]], [[1900, 2060, 180], [1880, 2320, 180], [1930, 2600, 180]]];
  const spots = [[2950, 480, 470], [600, 480, 90], [550, 2200, 90], [3080, 2150, 90]];
  const lines = trails.map((t) => t.map(([x, y]) => [x, y]));
  const pines = woods({
    width, height, seed: 644, radii: [22, 46], gap: () => 190, topo: [240, 340],
    free: (x, y, r) => ((x - 1800) / (1330 + r)) ** 2 + ((y - 1300) / (930 + r)) ** 2 > 1 && lines.every((l) => away(x, y, l) > 130 + r) && spots.every(([a, b, s]) => Math.hypot(x - a, y - b) > s + r + 40),
  });
  const drift = (x, y, rx, ry, seed) => rough(blob(x, y, rx, ry, seed));
  return {
    nome: 'Lago gelado', largura: width, altura: height,
    regioes: [
      ALL(width, height, SHORE),
      // a cabana, no chão da margem
      { ...roofed(2700, 250, 3200, 650, SHORE + 260), altura: SHORE },
      floor(ice, { altura: 0 }),
      // a ilha, a laje dela e o trapiche
      floor(blob(1820, 1230, 270, 200, 645), { altura: SHORE }), floor(rect(2940, 1560, 260, 150), { altura: SHORE }), floor(rect(2560, 1570, 400, 130), { altura: SHORE }),
      // o gelo quebrado: a borda afunda e, no meio, é a água
      ...holes.flatMap(([p, c]) => [floor(p, { altura: -40 }), floor(shrink(p, c, 0.6), { altura: -80 }), rough(p)]),
      // a neve funda da margem e a que o vento juntou no gelo
      drift(520, 700, 330, 260, 646), drift(1150, 260, 380, 170, 647), drift(2250, 230, 330, 150, 648), drift(3300, 950, 220, 200, 649), drift(450, 1800, 330, 260, 650),
      drift(1200, 2370, 380, 160, 651), drift(2500, 2380, 400, 150, 652), drift(3250, 1950, 250, 260, 653), drift(1350, 950, 170, 90, 654), drift(2150, 1750, 190, 100, 655),
    ],
    muros: [
      ...trunks(pines),
      // a cabana do pescador
      ...house([2700, 250, 500, 400], [[pane(200)], [door(150)], [door(100), pane(300)], [pane(150)]]), block(3068, 290, 190, 60, SHORE + 50), block(2795, 340, 130, 50, SHORE + 80),
      low([2560, 380], [2560, 520], 70), low([3330, 560], [3330, 700], 60),
      // o barco preso no gelo
      ...sill(90, [1100, 1160], [1000, 1060], [1100, 980], [1380, 980]), ...sill(90, [1100, 1160], [1380, 1160], [1380, 1120]),
      // os blocos de gelo e as pedras
      ...round(2250, 1350, 50, { topo: 130 }), ...round(1500, 1500, 50, { topo: 110, turn: 20 }), ...round(1700, 1880, 55, { topo: 120, turn: 40 }), ...round(2080, 760, 50, { topo: 110, turn: 10 }),
      low([820, 1330], [940, 1370], 60), low([2100, 1020], [2210, 990], 60), low([2000, 1540], [2120, 1560], 60), low([1450, 700], [1570, 720], 60),
      // na ilha
      ...round(1760, 1200, 40, { topo: 320, turn: 20 }), ...round(1920, 1270, 50, { topo: 170 }),
      // as pedras da margem
      ...round(600, 480, 50, { topo: SHORE + 130 }), ...round(550, 2200, 55, { topo: SHORE + 120, turn: 25 }), ...round(3080, 2150, 55, { topo: SHORE + 130, turn: 15 }),
      block(2980, 1740, 90, 60, SHORE + 90), block(2640, 1585, 70, 60, SHORE + 80),
    ],
    beiras: [],
  };
}

// o labirinto: corredores de 2,8 m, sem beco sem saída, uma entrada de cada lado e a câmara no meio, com um portão a oeste, outro a
// leste e a porta escondida ao sul
function maze() {
  const [cols, rows, size, edge] = [10, 8, 300, 100];
  const [width, height] = [cols * size + 2 * edge, rows * size + 2 * edge];
  const roll = dice(664);
  // `open[`x,y,d`]`: o lado leste (`e`) ou sul (`s`) da casa foi aberto
  const open = new Set();
  const room = (x, y) => x >= 4 && x <= 5 && y >= 3 && y <= 4;
  const side = (x, y, dx, dy) => (dx ? `${Math.min(x, x + dx)},${y},e` : `${x},${Math.min(y, y + dy)},s`);
  const next = (x, y) => [[1, 0], [-1, 0], [0, 1], [0, -1]].filter(([dx, dy]) => x + dx >= 0 && y + dy >= 0 && x + dx < cols && y + dy < rows && !room(x + dx, y + dy));
  const seen = new Set(['0,0']);
  const path = [[0, 0]];
  while (path.length) {
    const [x, y] = path.at(-1);
    const ways = next(x, y).filter(([dx, dy]) => !seen.has(`${x + dx},${y + dy}`));
    if (!ways.length) { path.pop(); continue; }
    const [dx, dy] = ways[Math.floor(roll() * ways.length)];
    open.add(side(x, y, dx, dy));
    seen.add(`${x + dx},${y + dy}`);
    path.push([x + dx, y + dy]);
  }
  // as entradas, uma de cada lado, e a casa que sobrou com uma saída só ganha outra
  const mouths = [[0, 2, -1, 0], [9, 5, 1, 0], [6, 0, 0, -1], [3, 7, 0, 1]];
  const exits = (x, y) => next(x, y).filter(([dx, dy]) => open.has(side(x, y, dx, dy))).length + mouths.filter(([a, b]) => a === x && b === y).length;
  for (let y = 0; y < rows; y += 1) for (let x = 0; x < cols; x += 1) {
    if (room(x, y) || exits(x, y) > 1) continue;
    const shut = next(x, y).filter(([dx, dy]) => !open.has(side(x, y, dx, dy)));
    const [dx, dy] = shut[Math.floor(roll() * shut.length)];
    open.add(side(x, y, dx, dy));
  }
  for (const [x, y, dx, dy] of mouths) open.add(side(x, y, dx, dy));
  open.add('4,3,e'); open.add('4,4,e'); open.add('4,3,s'); open.add('5,3,s');
  // as portas da câmara: [linha ou coluna do muro] => onde e qual
  const doors = { 'v4,3': { ...door(100), largura: 100 }, 'v6,4': { ...door(100), largura: 100 }, 'h4,5': hidden(100) };
  const walls = [];
  const run = (length, shut, at, name) => {
    let from = null;
    for (let i = 0; i <= length; i += 1) {
      if (i < length && shut(i)) { from ??= i; continue; }
      if (from !== null) {
        const gaps = [];
        for (let k = from; k < i; k += 1) { const d = doors[name(k)]; if (d) gaps.push({ ...d, em: (k - from) * size + d.em }); }
        walls.push(...wall(at(from), at(i), gaps));
      }
      from = null;
    }
  };
  const p = (x, y) => [edge + x * size, edge + y * size];
  for (let x = 0; x <= cols; x += 1) run(rows, (y) => !open.has(`${x - 1},${y},e`), (y) => p(x, y), (y) => `v${x},${y}`);
  for (let y = 0; y <= rows; y += 1) run(cols, (x) => !open.has(`${x},${y - 1},s`), (x) => p(x, y), (x) => `h${x},${y}`);
  const mid = (x, y) => [edge + x * size + size / 2, edge + y * size + size / 2];
  const heap = (x, y, seed) => rough(blob(...mid(x, y), 110, 100, seed));
  return {
    nome: 'Labirinto', largura: width, altura: height,
    regioes: [
      // fechado por cima, com o teto baixo nos corredores e mais alto na câmara
      floor(rect(0, 0, width, height), { teto: 260 }), roofed(1300, 1000, 1900, 1600, 400),
      // o estrado da câmara
      floor(rect(1420, 1120, 360, 360), { altura: 50 }),
      // as trepadeiras e o entulho
      ...[[1, 1], [8, 1], [2, 6], [7, 6], [5, 1], [1, 4], [8, 4], [5, 6]].map(([x, y], i) => heap(x, y, 661 + i)),
    ],
    muros: [
      ...walls,
      // a câmara: o altar e as quatro colunas
      block(1600, 1300, 160, 80, 140), ...[[1400, 1100], [1800, 1100], [1400, 1500], [1800, 1500]].flatMap(([x, y]) => round(x, y, 30, { topo: 250, turn: 45 })),
      // as pedras caídas nos corredores, encostadas num canto
      ...[[0, 0], [9, 0], [0, 7], [7, 2], [3, 2], [6, 6], [3, 5], [6, 2], [2, 3]].map(([x, y], i) => { const [a, b] = p(x, y); return block(a + 50, b + (i % 2 ? 45 : 255), 80, 70, 100); }),
    ],
    beiras: [],
  };
}

export const PLACES = {
  'salao-do-trono': throne(),
  biblioteca: library(),
  aldeia: village(),
  'oasis-no-deserto': oasis(),
  'lago-gelado': lake(),
  labirinto: maze(),
};
