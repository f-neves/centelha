// Os campos de batalha ao ar livre (tarefa 174, lote 1). Todo nível é um retângulo de lados retos: é assim que a tela do Mestre
// os desenha. A mancha de borda irregular fica para o terreno difícil.
import { around, away, band, blob, box, floor, low, rect, rough, round, trunks, woods } from './formas.mjs';

const ALL = (width, height) => floor(rect(0, 0, width, height));
/** Um degrau de morro: vários retângulos na mesma altura. */
const terrace = (altura, ...rects) => rects.map((r) => floor(rect(...r), { altura }));
/** Uma moita: o mato em volta é difícil, e o miolo protege quem se abaixa atrás. */
const bush = (x, y, seed, size = 110) => ({ area: rough(blob(x, y, size, size * 0.8, seed, { sides: 9 })), core: low([x - Math.round(size * 0.3), y], [x + Math.round(size * 0.3), y], 50) });
const far = (x, y, spots, room) => spots.every(([a, b, r = 0]) => Math.hypot(x - a, y - b) >= room + r);

// a clareira: as árvores começam ralas na borda e se fecham para fora
function clearing() {
  const [width, height] = [3000, 2400];
  const brook = [[0, 1980, 150], [420, 1900, 130], [800, 1960, 160], [1180, 1780, 130], [1560, 1840, 170], [1960, 1700, 140], [2380, 1820, 150], [2700, 1740, 130], [3000, 1800, 150]];
  const path = [[0, 700], [500, 820], [900, 1050], [1500, 1150], [2100, 1000], [2500, 620], [3000, 500]];
  const bushes = [[820, 1180, 11], [2150, 1370, 12], [1230, 640, 13], [1880, 620, 14]].map(([x, y, s]) => bush(x, y, s));
  const spots = [[820, 1180, 110], [2150, 1370, 110], [1230, 640, 110], [1880, 620, 110]];
  const out = (x, y) => Math.hypot((x - 1500) / 820, (y - 1120) / 640);
  const trees = woods({
    width, height, seed: 1741, radii: [18, 42],
    gap: (x, y) => Math.max(110, 300 - (out(x, y) - 1) * 190),
    free: (x, y, r) => out(x, y) > 1 && away(x, y, brook) > 90 + r && away(x, y, path) > 90 + r && far(x, y, spots, r + 70),
  });
  return {
    nome: 'Clareira na floresta', largura: width, altura: height,
    regioes: [ALL(width, height), rough(band(brook).map(([x, y]) => [Math.max(0, Math.min(width, x)), y])), ...bushes.map((b) => b.area)],
    muros: [
      ...trunks(trees), ...bushes.map((b) => b.core),
      // o tronco caído no meio, e o toco dele
      { de: [1260, 1290], ate: [1640, 1180], espessura: 70, tapa: true, topo: 90 }, ...round(1160, 1330, 40, { topo: 50 }),
      // pedras dos dois lados do tronco
      low([1420, 880], [1500, 900], 70), low([1740, 1440], [1820, 1410], 70),
    ],
    beiras: [],
  };
}

// a floresta fechada: fora das duas trilhas, anda-se entre os troncos e quase não se vê
function thicket() {
  const [width, height] = [2600, 2200];
  const east = [[0, 1500, 0], [450, 1380, 0], [900, 1180, 0], [1350, 1080, 0], [1800, 860, 0], [2200, 760, 0], [2600, 820, 0]];
  const south = [[780, 0, 0], [860, 400, 0], [1120, 760, 0], [1350, 1080, 0], [1480, 1500, 0], [1760, 1820, 0], [1820, 2200, 0]];
  const ditch = [320, 560, 560, 180];
  const grown = [[1850, 1330, 21, 190], [560, 1830, 22, 210], [1620, 330, 23, 200], [2320, 1830, 24, 180], [300, 300, 25, 170]];
  // e nenhum tronco de pé em cima dos caídos
  const logs = [[[1010, 1420], [1180, 1620]], [[1640, 1010], [1830, 1120]]];
  // o canto de onde a sonda dos testes parte fica livre
  const spots = [[100, 100], ...grown.map(([x, y, , size]) => [x, y, size * 0.35])];
  const trees = woods({
    width, height, seed: 1742, radii: [18, 62],
    gap: () => 125,
    free: (x, y, r) => away(x, y, east) > 95 + r && away(x, y, south) > 95 + r && far(x, y, spots, r + 70)
      && logs.every((l) => away(x, y, l) > 100 + r)
      && !(x > ditch[0] - 220 - r && x < ditch[0] + ditch[2] + 220 + r && y > ditch[1] - 90 - r && y < ditch[1] + ditch[3] + 90 + r),
  });
  const bushes = grown.map(([x, y, s, size]) => bush(x, y, s, size));
  return {
    nome: 'Floresta fechada', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      // a vala: funda de 1 m, com uma rampa numa ponta e um degrau na outra
      floor(rect(...ditch), { altura: -100 }),
      floor(rect(ditch[0] + ditch[2], ditch[1], 180, ditch[3]), { rampa: { de: [880, 650, -100], ate: [1060, 650, 0] } }),
      floor(rect(ditch[0], ditch[1], 80, ditch[3]), { altura: -50 }),
      ...bushes.map((b) => b.area),
    ],
    muros: [
      ...trunks(trees), ...bushes.map((b) => b.core),
      ...logs.map(([de, ate]) => ({ de, ate, espessura: 60, tapa: true, topo: 80 })),
    ],
    beiras: [],
  };
}

// a planície: dois morros em degraus de 40 cm, que se sobem por qualquer lado, e o capim entre eles
function plain() {
  const [width, height] = [4000, 3000];
  const rocks = [[1650, 700, 60, 140, 10], [2450, 1120, 75, 190, 25], [1520, 2050, 70, 170, 40], [2380, 2280, 55, 120, 0], [620, 1900, 65, 150, 15], [3420, 1050, 60, 140, 30]];
  return {
    nome: 'Planície com colinas', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      ...terrace(40, [500, 500, 1000, 800], [620, 400, 760, 1000], [400, 640, 1200, 520]),
      ...terrace(80, [640, 600, 720, 600], [740, 520, 520, 760], [540, 740, 920, 320]),
      ...terrace(120, [780, 720, 440, 360], [860, 660, 280, 480]),
      ...terrace(40, [2500, 1700, 1000, 760], [2640, 1600, 720, 960], [2400, 1840, 1200, 480]),
      ...terrace(80, [2680, 1840, 640, 480], [2780, 1760, 440, 640], [2580, 1940, 840, 280]),
      rough(blob(1980, 1480, 430, 330, 31)), rough(blob(1120, 2380, 480, 260, 32)), rough(blob(2920, 640, 460, 270, 33)),
      rough(blob(330, 1540, 210, 200, 34)), rough(blob(3700, 2660, 220, 220, 35)),
    ],
    muros: [
      ...rocks.flatMap(([x, y, r, topo, turn]) => round(x, y, r, { topo, turn })),
      low([1780, 1050], [1900, 1010], 60), low([2120, 1900], [2230, 1950], 60),
      low([1830, 2420], [1950, 2400], 60), low([2100, 560], [2200, 600], 60),
      low([520, 2380], [640, 2340], 60), low([3380, 760], [3480, 700], 60),
      // pedras no alto de cada morro
      { ...low([930, 800], [1050, 790], 60), topo: 210 },
      { ...low([2920, 2060], [3040, 2080], 60), topo: 170 },
    ],
    beiras: [],
  };
}

// o pântano: a lama cobre tudo entre as duas margens; secas, só as ilhas e a passarela, 30 cm acima
function swamp() {
  const [width, height] = [3000, 2400];
  const isles = [
    [620, 420, 360, 240], [700, 360, 200, 360],
    [1260, 980, 480, 380], [1340, 900, 320, 540],
    [2060, 1560, 380, 260], [2140, 1500, 220, 380],
    [700, 1640, 320, 280], [780, 1580, 180, 400],
    [2020, 420, 340, 260], [2080, 360, 220, 380],
  ];
  const planks = [[280, 1110, 980, 120], [1740, 1110, 480, 120], [2100, 1230, 120, 270], [2100, 740, 120, 370], [2360, 500, 360, 120]];
  const dry = [...isles, ...planks];
  const mud = around([300, 0, 2700, height], dry.map(box));
  const logs = [[1080, 640], [1560, 620], [1960, 1360], [1130, 1560], [1560, 1760], [2520, 1080], [1800, 2080], [480, 820], [2560, 2000], [460, 2080], [2480, 300], [1180, 180], [1180, 2180], [1900, 860]];
  return {
    nome: 'Pântano', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      ...dry.map((r) => floor(rect(...r), { altura: 30 })),
      ...mud.map(rough),
      // a lama avança na margem
      ...[[300, 300, 41], [300, 800, 42], [300, 1500, 43], [300, 2050, 44]].map(([x, y, s]) => rough(blob(x, y, 130, 230, s).map(([a, b]) => [Math.min(a, 300), b]))),
      ...[[2700, 250, 45], [2700, 900, 46], [2700, 1500, 47], [2700, 2100, 48]].map(([x, y, s]) => rough(blob(x, y, 130, 230, s).map(([a, b]) => [Math.max(a, 2700), b]))),
    ],
    muros: [
      ...logs.flatMap(([x, y], i) => round(x, y, 20 + ((i * 7) % 4) * 5, { topo: 160 + ((i * 53) % 5) * 25, turn: (i * 23) % 60 })),
      { de: [1420, 1020], ate: [1580, 1060], espessura: 60, tapa: true, topo: 110 },
      { de: [1400, 1290], ate: [1560, 1310], espessura: 60, tapa: true, topo: 110 },
      { de: [760, 500], ate: [860, 560], espessura: 50, tapa: true, topo: 110 },
      { de: [2220, 1660], ate: [2320, 1700], espessura: 50, tapa: true, topo: 110 },
      { de: [820, 1760], ate: [900, 1810], espessura: 50, tapa: true, topo: 110 },
      { de: [2150, 540], ate: [2250, 520], espessura: 50, tapa: true, topo: 110 },
      low([130, 1000], [130, 1120]), low([130, 1260], [130, 1380]),
      low([2860, 1000], [2860, 1120]), low([2860, 1260], [2860, 1380]),
    ],
    beiras: [],
  };
}

// o vau: o leito 1 m abaixo das margens. No vau há uma rampa de cada lado; o resto da margem é de dois degraus. A ponte corta o
// rio em dois: por baixo dela não se passa
function ford() {
  const [width, height] = [3400, 2200];
  const bed = [[1300, 0, 760, 700], [1220, 700, 900, 780], [1340, 1480, 820, 720]];
  const bridge = [1180, 320, 1000, 140];
  const steps = bed.flatMap(([x, y, w, h]) => [[x, y, 70, h], [x + w - 70, y, 70, h]]);
  const water = bed.map(([x, y, w, h]) => [x + 70, y, w - 140, h]);
  const stones = [[1560, 860, 55, -30], [1790, 980, 70, 20], [1540, 1160, 60, -10], [1800, 1290, 50, -40], [1670, 1660, 75, 30], [1880, 1900, 55, -30], [1640, 620, 50, -40]];
  return {
    nome: 'Vau do rio', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      ...bed.map((r) => floor(rect(...r), { altura: -100 })),
      ...steps.map((r) => floor(rect(...r), { altura: -50 })),
      // as rampas do vau, mais largas que uma carroça
      floor(rect(1020, 920, 340, 320), { rampa: { de: [1020, 1080, 0], ate: [1360, 1080, -100] } }),
      floor(rect(1980, 920, 340, 320), { rampa: { de: [1980, 1080, -100], ate: [2320, 1080, 0] } }),
      floor(rect(...bridge), { altura: 0 }),
      ...water.flatMap(([x, y, w, h]) => around([x, y, x + w, y + h], [box(bridge), [1020, 920, 1360, 1240], [1980, 920, 2320, 1240]])).map(rough),
      rough(blob(620, 1780, 260, 190, 51)), rough(blob(2820, 420, 270, 180, 52)),
    ],
    muros: [
      ...stones.flatMap(([x, y, r, topo], i) => round(x, y, r, { topo, turn: (i * 17) % 60 })),
      low([760, 900], [760, 1040], 50), low([760, 1160], [760, 1300], 50), low([980, 560], [1060, 640], 60),
      low([2640, 880], [2640, 1020], 50), low([2640, 1140], [2640, 1280], 50), low([2380, 620], [2460, 540], 60),
      ...[[300, 400, 30], [480, 1260, 24], [880, 1900, 34], [700, 220, 22], [250, 1960, 28], [1060, 1560, 24], [3100, 1740, 32], [2520, 1560, 24], [3060, 960, 28], [2560, 200, 24], [2760, 1980, 30], [3220, 320, 22]].flatMap(([x, y, r], i) => round(x, y, r, { topo: 200 + ((i * 37) % 4) * 25, turn: (i * 19) % 60 })),
    ],
    beiras: [],
  };
}

export const NATURE = {
  'clareira-na-floresta': clearing(),
  'floresta-fechada': thicket(),
  'planicie-com-colinas': plain(),
  pantano: swamp(),
  'vau-do-rio': ford(),
};
