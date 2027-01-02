// Os campos de batalha de ruínas e lugares raros (tarefa 174, lote 5). O chão tem uma altura só em cada ponto: por baixo de uma
// prancha, de uma passarela ou de um andar não se passa.
import { around, away, blob, box, door, floor, low, pane, rect, rough, round, thing, THICK, trunks, wall, woods } from './formas.mjs';

const ALL = (width, height) => floor(rect(0, 0, width, height));
const gate = (em, largura = 200) => ({ ...door(em), largura });
const tall = (topo, walls) => walls.map((w) => ({ ...w, topo }));
/** Um bloco: caixote, pedra caída, banco. O eixo segue o lado maior, pois a ponta do muro é redonda na colisão: um décimo da grossura fica de fora. */
export const block = (x, y, w, h, topo = 90) => {
  const [long, espessura] = [Math.max(w, h), Math.min(w, h)];
  const half = Math.round(long / 2 - espessura / 10);
  const [dx, dy] = w >= h ? [half, 0] : [0, half];
  return { de: [x - dx, y - dy], ate: [x + dx, y + dy], espessura, tapa: true, topo };
};
/** Uma amurada ou parapeito ao longo dos pontos, até a altura `topo`. */
export const sill = (topo, ...points) => points.slice(1).map((ate, i) => ({ de: points[i], ate, espessura: THICK, tapa: true, topo }));

// o navio: o convés entre os castelos de popa e de proa, duas pranchas para o barco ao lado e, do outro lado, o bote e a escada de
// costado, por onde se sai da água
function ship() {
  const [width, height, SEA, DECK, AFT, FORE] = [3600, 2100, -80, 120, 320, 270];
  const hull = [[300, 520], [2950, 520], [3350, 870], [2950, 1220], [300, 1220]];
  const other = [[900, 1420], [2500, 1420], [2500, 1860], [900, 1860], [620, 1640]];
  const planks = [[1250, 1210, 150, 220], [2050, 1210, 150, 220]];
  const ladder = [[1580, 460, 180, 60], [1580, 400, 180, 60]];
  const skiff = [1480, 270, 420, 130];
  // entre os dois barcos, a balsa e a rede que sobe dela à segunda prancha
  const raft = [1550, 1220, 300, 200];
  const net = [[1850, 1220, 100, 200], [1950, 1220, 100, 200]];
  const holes = [[300, 520, 3050, 700], [620, 1420, 1880, 440], ...planks, ...ladder, skiff, raft, ...net];
  const bow = [[[2950, 520], [3350, 520], [3350, 870]], [[2950, 1220], [3350, 870], [3350, 1220]], [[620, 1420], [900, 1420], [620, 1640]], [[620, 1640], [900, 1860], [620, 1860]]];
  const stairs = [
    [[950, 560, 300, 150], [1250, 635], [950, 635], AFT], [[950, 1030, 300, 150], [1250, 1105], [950, 1105], AFT],
    [[2250, 560, 250, 150], [2250, 635], [2500, 635], FORE], [[2250, 1030, 250, 150], [2250, 1105], [2500, 1105], FORE],
  ];
  return {
    nome: 'Convés de um navio', largura: width, altura: height,
    regioes: [
      floor(rect(0, 0, width, height), { altura: SEA }),
      floor(hull, { altura: DECK }), floor(rect(300, 520, 650, 700), { altura: AFT }),
      floor([[2500, 520], [2950, 520], [3350, 870], [2950, 1220], [2500, 1220]], { altura: FORE }),
      ...stairs.map(([r, a, b, top]) => floor(rect(...r), { rampa: { de: [...a, DECK], ate: [...b, top] } })),
      floor(other, { altura: DECK }), ...planks.map((p) => floor(rect(...p), { altura: DECK })),
      floor(rect(...ladder[0]), { altura: 70 }), floor(rect(...ladder[1]), { altura: 20 }), floor(rect(...skiff), { altura: -30 }),
      floor(rect(...raft), { altura: -30 }), floor(rect(...net[0]), { altura: 20 }), floor(rect(...net[1]), { altura: 70 }),
      ...around([0, 0, width, height], holes.map(box)).map(rough), ...bow.map(rough),
      // as velas e as cordas caídas
      rough(blob(1620, 1060, 150, 90, 91)), rough(blob(1900, 1720, 130, 80, 92)),
    ],
    muros: [
      // a amurada, aberta nas pranchas e na escada de costado
      ...sill(210, [950, 530], [1580, 530]), ...sill(210, [1760, 530], [2500, 530]), ...sill(210, [950, 1210], [1250, 1210]),
      ...sill(210, [1400, 1210], [2050, 1210]), ...sill(210, [2200, 1210], [2500, 1210]),
      ...sill(AFT + 90, [950, 530], [310, 530], [310, 1210], [950, 1210]), ...sill(FORE + 90, [2500, 530], [2945, 530], [3335, 870], [2945, 1210], [2500, 1210]),
      // o parapeito dos castelos, entre as escadas
      ...sill(AFT + 90, [940, 730], [940, 1010]), ...sill(FORE + 90, [2510, 730], [2510, 1010]),
      // os mastros, a escotilha, a roda do leme e o cabrestante
      ...round(1400, 870, 45, { turn: 45 }), ...round(2050, 870, 45, { turn: 45 }), ...round(620, 870, 40, { turn: 45 }),
      block(1725, 870, 260, 180, 170), block(780, 870, 30, 110, 450), ...round(2780, 870, 50, { topo: 380 }),
      // o outro barco, com o mastro e a escotilha dele
      ...sill(210, [1250, 1430], [900, 1430], [640, 1640], [900, 1850], [2490, 1850], [2490, 1430], [2200, 1430]), ...sill(210, [1400, 1430], [2050, 1430]),
      ...round(1700, 1640, 45, { turn: 45 }), block(2050, 1590, 120, 90, 210),
    ],
    beiras: [],
    // a carga dos dois barcos
    objetos: [
      thing('caixote', 1130, 810, [110, 90, 90]), thing('caixote', 1130, 960, [80, 80, 70]), thing('barril', 2250, 800), thing('barril', 2250, 940),
      thing('caixote', 1500, 620, [120, 80, 90]), thing('caixote', 1900, 1120, [120, 80, 90]), thing('caixote', 460, 650, [110, 80, 90]),
      thing('bau-com-ferragens', 460, 1090), thing('caixote', 2680, 620, [110, 80, 90]),
      thing('caixote', 1200, 1650, [120, 90, 90]), thing('caixote', 1450, 1760, [110, 80, 90]), thing('caixote', 2330, 1720, [120, 90, 90]), thing('barril', 950, 1640),
    ],
  };
}

// a arena: a areia no fundo, a arquibancada em três degraus de 50 cm e um túnel de cada lado, com o portão da areia e duas escadas
function arena() {
  const [width, height] = [3400, 2800];
  const eight = (x0, y0, x1, y1, c) => [[x0 + c, y0], [x1 - c, y0], [x1, y0 + c], [x1, y1 - c], [x1 - c, y1], [x0 + c, y1], [x0, y1 - c], [x0, y0 + c]];
  const sand = eight(700, 600, 2700, 2200, 420);
  const up = [[[120, 750, 160, 500], [200, 1250], [200, 750]], [[120, 1550, 160, 500], [200, 1550], [200, 2050]], [[3120, 750, 160, 500], [3200, 1250], [3200, 750]], [[3120, 1550, 160, 500], [3200, 1550], [3200, 2050]]];
  // o parapeito de baixo, com uma falha no meio de cada lado comprido
  const edge = eight(680, 580, 2720, 2220, 425);
  return {
    nome: 'Arena', largura: width, altura: height,
    regioes: [
      floor(rect(0, 0, width, height), { altura: 350 }), floor(eight(380, 280, 3020, 2520, 560), { altura: 300 }),
      floor(eight(530, 430, 2870, 2370, 490), { altura: 250 }),
      floor(sand, { altura: 0 }), floor(rect(0, 1250, 710, 300), { altura: 0 }), floor(rect(2690, 1250, 710, 300), { altura: 0 }),
      ...up.map(([r, a, b]) => floor(rect(...r), { rampa: { de: [...a, 0], ate: [...b, 350] } })),
      // o camarote
      floor(rect(1450, 60, 500, 200), { altura: 400 }),
      // a areia revolvida
      rough(blob(1250, 1750, 210, 130, 101)), rough(blob(2200, 1050, 200, 130, 102)),
    ],
    muros: [
      // os portões da areia, que não chegam à arquibancada
      ...tall(240, wall([700, 1250], [700, 1550], [gate(50)])), ...tall(240, wall([2700, 1250], [2700, 1550], [gate(50)])),
      ...sill(340, edge[7], edge[0], [1600, 580]), ...sill(340, [1800, 580], edge[1], edge[2]), ...sill(340, edge[3], edge[4], [1800, 2220]),
      ...sill(340, [1600, 2220], edge[5], edge[6]),
      ...sill(490, [1460, 250], [1600, 250]), ...sill(490, [1800, 250], [1940, 250]), ...round(1480, 90, 30, { topo: 620 }), ...round(1920, 90, 30, { topo: 620 }),
      // na areia: colunas, muretas e o estrado do meio
      ...round(1250, 1050, 55, { topo: 230 }), ...round(2150, 1050, 55, { topo: 120 }), ...round(1250, 1750, 55, { topo: 120 }), ...round(2150, 1750, 55, { topo: 230 }),
      low([1600, 1400], [1800, 1400], 120), low([980, 1230], [980, 1380], 50), low([2420, 1420], [2420, 1570], 50), low([1560, 860], [1730, 890], 60),
      low([1680, 1940], [1850, 1910], 60),
      // os bancos de pedra
      ...[[1100, 360], [2300, 360], [1100, 2440], [2300, 2440]].map(([x, y]) => block(x, y, 260, 50, 345)),
      ...[[900, 150], [2500, 150], [900, 2660], [2500, 2660], [1700, 2660]].map(([x, y]) => block(x, y, 260, 60, 400)), block(60, 400, 60, 200, 430),
      block(3340, 2400, 60, 200, 430),
    ],
    beiras: [],
  };
}

/** Os muros em volta do que foi cavado: a borda da união dos retângulos `[x0, y0, x1, y1]`, menos a beira do mapa. */
function outline(rooms, width, height) {
  const cuts = (k) => [...new Set(rooms.flatMap((r) => [r[k], r[k + 2]]))].sort((a, b) => a - b);
  const [xs, ys] = [cuts(0), cuts(1)];
  const dug = (x, y) => rooms.some((r) => x > r[0] && x < r[2] && y > r[1] && y < r[3]);
  const run = (lines, steps, last, side, at) => lines.filter((v) => v > 0 && v < last).flatMap((v) => {
    const out = [];
    for (let i = 0; i + 1 < steps.length; i += 1) {
      const mid = (steps[i] + steps[i + 1]) / 2;
      if (side(v - 1, mid) === side(v + 1, mid)) continue;
      if (out.length && out.at(-1)[1] === steps[i]) out.at(-1)[1] = steps[i + 1]; else out.push([steps[i], steps[i + 1]]);
    }
    return out.map(([a, b]) => ({ de: at(v, a), ate: at(v, b), espessura: THICK, tapa: true }));
  });
  return [...run(xs, ys, width, dug, (x, y) => [x, y]), ...run(ys, xs, height, (y, x) => dug(x, y), (y, x) => [x, y])];
}

// a mina: as galerias em volta de um salão, com uma boca a oeste e outra a leste. No fundo do poço, de 4 m, uma galeria baixa volta
// por uma rampa à frente de lavra
function mine() {
  const [width, height, LOW] = [3200, 2400, -400];
  // as galerias têm teto baixo, e os três salões, alto
  const [GALLERY, HALL] = [220, 380];
  const halls = [
    [0, 1050, 500, 1250, GALLERY], [500, 800, 1300, 1500, HALL], [820, 300, 1000, 800, GALLERY], [1000, 300, 1750, 480, GALLERY], [1750, 300, 2300, 1100, HALL],
    [1780, 1100, 1960, 1250, GALLERY], [1600, 1250, 2100, 1950, HALL], [1300, 1300, 1600, 1480, GALLERY], [640, 1500, 820, 2150, GALLERY], [820, 1970, 1600, 2150, GALLERY],
    [1600, 1950, 1900, 2150, GALLERY], [2100, 1700, 3200, 1880, GALLERY],
  ];
  const deep = [[2300, 700, 2900, 880], [2720, 880, 2900, 1500], [2100, 1320, 2720, 1500]];
  const pit = [2000, 640, 300, 300];
  const track = [[0, 1110, 500, 80], [500, 1110, 560, 80], [980, 1190, 80, 160], [980, 1350, 760, 80], [1740, 1350, 80, 400], [1740, 1750, 1460, 80]];
  return {
    nome: 'Mina abandonada', largura: width, altura: height,
    regioes: [
      // a rocha é como a das masmorras: um piso mais alto que um degrau, com o muro na borda do que foi cavado
      floor(rect(0, 0, width, height), { altura: 60 }),
      ...halls.map(([a, b, c, d, teto]) => floor(rect(a, b, c - a, d - b), { altura: 0, teto })),
      floor(rect(...pit), { altura: LOW }), ...deep.slice(0, 2).map(([a, b, c, d]) => floor(rect(a, b, c - a, d - b), { altura: LOW, teto: LOW + GALLERY })),
      floor(rect(2100, 1320, 620, 180), { rampa: { de: [2100, 1410, 0], ate: [2720, 1410, LOW] }, teto: GALLERY }),
      // os trilhos
      ...track.map((r) => rough(rect(...r))),
      // o desabamento da galeria do norte e o do sul
      rough([[1250, 310], [1420, 310], [1480, 470], [1290, 470]]), rough([[1050, 1980], [1240, 1980], [1200, 2140], [1020, 2140]]),
    ],
    muros: [
      ...outline([...halls, ...deep], width, height),
      // a beira do poço, com uma falha por onde se salta
      ...sill(50, [1985, 625], [2290, 625]), ...sill(50, [1985, 625], [1985, 730]), ...sill(50, [1985, 850], [1985, 955], [2290, 955]),
      // os esteios
      ...[[760, 960], [720, 1350], [1160, 950], [1720, 1870], [1940, 1580], [1880, 450]].flatMap(([x, y]) => round(x, y, 25, { turn: 45 })),
      // as vagonetes, os caixotes e os montes de minério
      block(830, 1150, 130, 80, 110), block(1870, 1790, 130, 80, 110), block(630, 885, 110, 80), block(1210, 1457, 90, 70), block(1180, 1060, 90, 80),
      block(2200, 1050, 110, 90), block(2192, 400, 130, 90, 110), block(1685, 1560, 90, 80), block(2045, 1295, 90, 70), block(700, 2075, 60, 60),
      block(1420, 2120, 90, 50), block(2600, 1850, 110, 50), block(2450, 725, 90, 40, LOW + 90), block(2870, 1150, 40, 110, LOW + 90),
    ],
    beiras: [],
  };
}

// as ruínas na mata: o que sobrou de um templo, com o altar em dois degraus, e a mata em volta
function shrine() {
  const [width, height] = [3200, 2600];
  const [x0, y0, x1, y1] = [950, 750, 2250, 1850];
  const path = [[0, 1400], [500, 1340], [950, 1300], [1500, 1400], [2250, 1260], [2700, 1180], [3200, 1250]];
  const cross = [[1500, 0], [1560, 400], [1620, 750], [1500, 1400], [1420, 1850], [1500, 2250], [1440, 2600]];
  const spots = [[100, 100, 20], [500, 800, 90], [2700, 700, 90], [620, 2050, 90], [2680, 1900, 90]];
  const trees = woods({
    width, height, seed: 1745, radii: [26, 62], gap: () => 175, topo: [200, 300],
    free: (x, y, r) => !(x > x0 - 110 - r && x < x1 + 110 + r && y > y0 - 110 - r && y < y1 + 110 + r) && away(x, y, path) > 90 + r && away(x, y, cross) > 90 + r && spots.every(([a, b, s]) => Math.hypot(x - a, y - b) > s + r + 50),
  });
  const ruin = (topo, de, ate) => ({ de, ate, espessura: 40, tapa: true, topo });
  return {
    nome: 'Ruínas na mata', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      // o altar
      floor(rect(1900, 1050, 300, 500), { altura: 50 }), floor(rect(2000, 1130, 150, 340), { altura: 100 }),
      // o entulho das falhas e o mato que entrou
      rough(blob(960, 1000, 130, 110, 111)), rough(blob(1900, 1840, 170, 100, 112)), rough(blob(1250, 1640, 190, 120, 113)),
      rough(blob(1750, 880, 150, 90, 114)), rough(blob(2270, 1700, 110, 120, 115)),
      ...spots.slice(1).map(([x, y], i) => rough(blob(x, y, 150, 120, 116 + i))),
    ],
    muros: [
      // as paredes quebradas: altas, baixas e as falhas
      ruin(260, [x0, y0], [1300, y0]), ruin(90, [1300, y0], [1500, y0]), ruin(260, [1740, y0], [x1, y0]),
      ruin(260, [x1, y0], [x1, 1130]), ruin(120, [x1, 1390], [x1, 1560]), ruin(170, [x1, 1800], [x1, y1]),
      ruin(260, [x1, y1], [2060, y1]), ruin(90, [1740, y1], [1560, y1]), ruin(260, [1280, y1], [x0, y1]),
      ruin(260, [x0, y1], [x0, 1420]), ruin(170, [x0, 1180], [x0, 1120]), ruin(110, [x0, 880], [x0, y0]),
      // as colunas da nave, quebradas em alturas diferentes, e uma no chão
      ...[[1250, 1020, 170], [1250, 1540, 90], [1580, 1020, 60], [1580, 1600, 170], [1820, 1020, 120], [1780, 1600, 60]].flatMap(([x, y, topo]) => round(x, y, 45, { topo, turn: 45 })),
      low([1330, 1180], [1560, 1230], 70), ruin(200, [2120, 1220], [2120, 1380]),
      ...trunks(trees),
      // as pedras do templo, caídas na mata
      ...spots.slice(1).flatMap(([x, y], i) => round(x, y, 50, { topo: 90 + 15 * i, turn: 20 * i })), low([540, 1540], [660, 1570], 60),
      low([2480, 1420], [2620, 1390], 60),
    ],
    beiras: [],
  };
}

// o passo: a trilha estreita entre a encosta e uma queda de 4 m, com uma passarela de tábuas onde ela desabou. A outra trilha sobe à
// laje de cima, a 2,5 m. Do fundo se volta pela rampa do leste
function pass() {
  const [width, height, SHELF, PEAK, CHASM] = [3600, 2000, 250, 600, -400];
  const peak = [[0, 0], [3600, 0], [3600, 380], [3300, 430], [2900, 300], [2500, 380], [2100, 320], [1700, 400], [1200, 310], [800, 400], [350, 430], [0, 360]];
  const shelf = [[850, 300], [2750, 300], [2750, 870], [2600, 960], [2300, 1000], [1950, 1000], [1700, 880], [1350, 820], [1050, 900], [850, 860]];
  const brink = [[420, 1400], [700, 1180], [1000, 1120], [1300, 1020], [1500, 1160], [1850, 1210], [1950, 1140], [2450, 1140], [2550, 1210], [2900, 1150], [3100, 1300], [3100, 1800], [2950, 2000], [420, 2000]];
  return {
    nome: 'Passo da montanha', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      floor(peak, { altura: PEAK }), floor(shelf, { altura: SHELF }),
      floor([[280, 690], [850, 690], [850, 860], [600, 880], [280, 800]], { altura: PEAK }),
      floor([[2750, 690], [3320, 690], [3320, 800], [3000, 890], [2750, 870]], { altura: PEAK }),
      floor(rect(280, 500, 570, 190), { rampa: { de: [280, 595, 0], ate: [850, 595, SHELF] } }),
      floor(rect(2750, 500, 570, 190), { rampa: { de: [3320, 595, 0], ate: [2750, 595, SHELF] } }),
      // a queda, a rampa do fundo e o regato
      floor(brink, { altura: CHASM }), floor(rect(2200, 1560, 900, 200), { rampa: { de: [3100, 1660, 0], ate: [2200, 1660, CHASM] } }),
      rough([[420, 1700], [900, 1620], [1500, 1740], [2000, 1820], [2600, 1830], [2980, 1900], [2950, 2000], [420, 2000]]),
      // a neve e as pedras soltas
      rough(blob(200, 1150, 150, 110, 121)), rough(blob(1620, 1040, 110, 70, 122)), rough(blob(3350, 1250, 150, 110, 123)),
      rough(blob(1500, 600, 200, 110, 124)), rough(blob(2400, 640, 180, 110, 125)),
    ],
    muros: [
      // a corda da passarela, que barra a queda e deixa ver
      { de: [1960, 1130], ate: [2440, 1130], espessura: 10, tapa: false, topo: 100 },
      // as pedras da trilha
      low([560, 980], [660, 1000], 60), low([1740, 1090], [1840, 1080], 60), low([2680, 1010], [2780, 1030], 60),
      ...round(330, 1020, 55, { topo: 130 }), ...round(3200, 1030, 55, { topo: 130, turn: 20 }), low([3380, 1560], [3480, 1600], 70),
      low([150, 1500], [270, 1540], 70), ...round(140, 820, 50, { topo: 120 }), ...round(3470, 840, 50, { topo: 120 }),
      // as da laje, perto da beira
      ...round(1020, 760, 50, { topo: SHELF + 110 }), ...round(1380, 700, 45, { topo: SHELF + 120, turn: 30 }),
      ...round(1780, 790, 50, { topo: SHELF + 110, turn: 15 }), ...round(2150, 880, 50, { topo: SHELF + 120 }),
      ...round(2580, 830, 45, { topo: SHELF + 110, turn: 40 }), { ...low([1850, 520], [1980, 540], 60), topo: SHELF + 90 },
      { ...low([1080, 500], [1180, 480], 60), topo: SHELF + 90 },
      // as do fundo
      ...round(800, 1450, 60, { topo: CHASM + 130 }), ...round(1400, 1450, 55, { topo: CHASM + 120, turn: 25 }),
      ...round(1950, 1500, 60, { topo: CHASM + 140 }), { ...low([1100, 1560], [1220, 1540], 60), topo: CHASM + 90 },
      { ...low([2450, 1400], [2580, 1420], 60), topo: CHASM + 90 },
    ],
    beiras: [],
  };
}

// a torre: oito lados, com a porta ao sul e um rombo ao norte. Do andar de cima, a 3 m, sobrou a metade leste: a ele se sobe pela
// escada de dentro ou pelo monte de entulho, que entra pelo rombo do leste
function tower() {
  const UP = 300;
  const o = [[950, 300], [1450, 300], [1800, 650], [1800, 1150], [1450, 1500], [950, 1500], [600, 1150], [600, 650]];
  const trees = [[300, 500, 40], [180, 1050, 34], [420, 1750, 44], [2250, 400, 42], [2380, 1250, 36], [2000, 1800, 44], [1250, 130, 30], [2100, 130, 34], [90, 1700, 32], [300, 180, 30]];
  return {
    nome: 'Torre em ruínas', largura: 2600, altura: 2000,
    regioes: [
      ALL(2600, 2000),
      floor([[1300, 300], [1450, 300], [1800, 650], [1800, 1150], [1450, 1500], [1300, 1500]], { altura: UP }),
      floor(rect(880, 420, 420, 170), { rampa: { de: [880, 505, 0], ate: [1300, 505, UP] } }),
      floor(rect(1800, 800, 520, 220), { rampa: { de: [2320, 910, 0], ate: [1800, 910, UP] } }), rough(rect(1800, 800, 520, 220)),
      // o que caiu do andar e da parede
      rough(blob(1120, 1080, 130, 150, 131)), rough(blob(700, 520, 130, 110, 132)), rough(blob(1700, 1700, 190, 120, 133)),
    ],
    muros: [
      ...wall(o[0], [1300, 300]), ...wall([1300, 300], o[1]), ...wall(o[1], o[2], [pane(197)]),
      ...wall(o[2], [1800, 790]), ...wall([1800, 1030], o[3]), ...wall(o[3], o[4], [pane(197)]),
      ...wall([1300, 1500], o[4]), ...wall([1300, 1500], o[5], [gate(75, 120)]), ...wall(o[5], o[6], [pane(197)]), ...wall(o[6], o[7], [door(200)]),
      // o lado do noroeste caiu: sobraram dois tocos
      ...tall(140, [...wall(o[7], [690, 560]), ...wall([860, 390], o[0])]),
      // a beira do andar, com uma falha por onde se salta
      ...sill(UP + 90, [1310, 600], [1310, 850]), ...sill(UP + 90, [1310, 1020], [1310, 1490]),
      // dentro: o pilar, as pedras e os móveis
      ...round(1000, 800, 45, { topo: 170, turn: 45 }), block(780, 1000, 100, 80), block(960, 1330, 120, 70), block(1550, 620, 110, 80, UP + 90),
      block(1480, 1200, 120, 80, UP + 90), block(1650, 980, 80, 70, UP + 90),
      // fora: as pedras da torre, o muro do pátio e a mata
      low([1350, 1680], [1520, 1740], 80), low([1840, 1560], [1940, 1480], 80), low([420, 420], [520, 340], 80), low([650, 1750], [820, 1700], 80),
      low([300, 1380], [420, 1420], 70), low([2150, 1150], [2270, 1180], 70), low([2050, 620], [2180, 590], 70), low([1000, 1850], [1180, 1860], 50),
      ...trunks(trees.map(([x, y, r], i) => ({ x, y, r, turn: (i * 23) % 60, topo: 210 + ((i * 37) % 4) * 20 }))),
    ],
    beiras: [],
  };
}

export const RUINS = {
  'conves-de-um-navio': ship(),
  arena: arena(),
  'mina-abandonada': mine(),
  'ruinas-na-mata': shrine(),
  'passo-da-montanha': pass(),
  'torre-em-ruinas': tower(),
};
