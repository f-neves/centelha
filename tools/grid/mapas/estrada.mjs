// Os campos de batalha de estrada, costa e fortaleza (tarefa 174, lote 4). O chão tem uma altura só em cada ponto: por baixo de um
// mezanino ou de uma galeria não se passa.
import { around, away, band, blob, box, corner, door, floor, low, pane, rect, roofed, rough, round, thing, trunks, wall, woods } from './formas.mjs';

const ALL = (width, height) => floor(rect(0, 0, width, height));
const gate = (em, largura = 200) => ({ ...door(em), largura });
const tall = (topo, walls) => walls.map((w) => ({ ...w, topo }));
/** Um bloco de eixo deitado: caixote, fardo, cocho, mesa. A ponta do muro é redonda na colisão: um décimo da grossura fica de fora. */
const block = (x, y, w, h, topo = 90) => {
  const half = Math.round(w / 2 - h / 10);
  return { de: [x - half, y], ate: [x + half, y], espessura: h, tapa: true, topo };
};
/** Uma cerca de varas: barra o passo e deixa ver. */
const rail = (...points) => points.slice(1).map((ate, i) => ({ de: points[i], ate, espessura: 10, tapa: false, topo: 110 }));
const clear = (x, y, spots, room) => spots.every(([a, b, r]) => Math.hypot(x - a, y - b) >= room + r);

// o acampamento: as barracas atrás da paliçada ao norte, a estrada entre duas valas de mato e, ao sul, duas barracas no arvoredo
function camp() {
  const [width, height] = [3000, 2200];
  const CLOTH = 10;
  // a barraca de lona, aberta num lado só: `way` 1 abre para o sul, -1 para o norte
  const tent = (x, y, w, h, way) => {
    const [back, front] = way > 0 ? [y, y + h] : [y + h, y];
    const side = (w - 140) / 2;
    return [[[x, back], [x + w, back]], [[x, back], [x, front]], [[x + w, back], [x + w, front]], [[x, front], [x + side, front]], [[x + w - side, front], [x + w, front]]]
      .map(([de, ate]) => ({ de, ate, espessura: CLOTH, tapa: true, topo: 220 }));
  };
  const stakes = (de, ate) => ({ de, ate, espessura: 20, tapa: true, topo: 120 });
  const road = [[0, 1180], [700, 1120], [1500, 1160], [2300, 1080], [3000, 1120]];
  const south = [[700, 1620, 300], [2250, 1640, 300]];
  const spots = [...south.map(([x, y]) => [x + 140, y + 100, 300]), [1480, 1700, 190], [1750, 1530, 90], [1180, 1480, 90]];
  const trees = woods({
    width, height, seed: 1744, radii: [20, 44], gap: () => 190,
    free: (x, y, r) => y > 1420 && away(x, y, road) > 300 + r && clear(x, y, spots, r + 50),
  });
  return {
    nome: 'Acampamento na estrada', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      // as valas dos dois lados da estrada, interrompidas onde se entra no acampamento
      ...[[[0, 1010, 70], [350, 980, 90], [780, 960, 80]], [[1080, 965, 80], [1500, 985, 90], [1800, 950, 80]], [[2100, 920, 80], [2500, 930, 90], [3000, 950, 70]],
        [[0, 1350, 80], [500, 1320, 90], [1000, 1310, 80]], [[1300, 1330, 80], [1800, 1310, 90], [2150, 1270, 80]], [[2450, 1250, 80], [2750, 1280, 90], [3000, 1290, 80]]].map((l) => rough(band(l).map(([x, y]) => [Math.max(0, Math.min(width, x)), y]))),
      rough(blob(1480, 1700, 190, 130, 41)), rough(blob(330, 1900, 170, 140, 42)), rough(blob(2750, 1750, 150, 130, 43)),
    ],
    muros: [
      // a paliçada, baixa, com duas falhas para a estrada e uma de cada lado
      stakes([430, 860], [850, 860]), stakes([1010, 860], [1860, 860]), stakes([2020, 860], [2530, 860]),
      stakes([430, 20], [430, 330]), stakes([430, 490], [430, 860]), stakes([2530, 20], [2530, 400]), stakes([2530, 560], [2530, 860]),
      ...tent(560, 120, 280, 300, 1), ...tent(980, 90, 280, 300, 1), ...tent(1620, 80, 340, 320, 1), ...tent(2110, 120, 280, 300, 1),
      ...south.flatMap(([x, y, h]) => tent(x, y, 280, h, -1)),
      // a fogueira e os troncos em volta dela
      ...round(1440, 590, 35, { topo: 30 }), low([1380, 480], [1500, 480], 40), low([1330, 540], [1330, 650], 40), low([1550, 540], [1550, 650], 40),
      // as carroças tombadas na estrada
      { de: [1060, 1080], ate: [1250, 1150], espessura: 110, tapa: true, topo: 150 },
      { de: [1900, 1150], ate: [2070, 1060], espessura: 110, tapa: true, topo: 150 },
      low([340, 1130], [450, 1160], 70), low([2640, 1070], [2760, 1090], 70),
      // no arvoredo: um tronco caído e duas pedras
      low([1380, 1680], [1580, 1730], 60), ...round(1750, 1530, 50, { topo: 120 }), ...round(1180, 1480, 50, { topo: 110, turn: 20 }),
      ...trunks(trees),
    ],
    beiras: [],
    objetos: [
      // o que se guarda no acampamento, e a mesa onde se come
      thing('caixote', 560, 720, [90, 80, 90]), thing('caixote', 735, 735, [60, 60, 60]), thing('caixote', 2260, 640, [100, 90, 90]), thing('caixote', 2405, 655, [70, 70, 90]),
      thing('mesa', 1190, 760), thing('cadeira', 1150, 690), thing('cadeira', 1230, 690), thing('barril', 1900, 620), thing('barril', 900, 620), thing('bau-com-ferragens', 1790, 150),
      // a carga caída das carroças
      thing('caixote', 1390, 1210, [80, 70, 90]), thing('barril', 1400, 1080), thing('caixote', 1745, 1080, [80, 70, 90]), thing('barril', 2200, 1130),
    ],
  };
}

// a fazenda: o celeiro com mezanino a leste, a casa a noroeste, o poço entre os dois, a horta e o curral
function farm() {
  const [x0, y0, x1, y1, loft] = [1900, 300, 3100, 1150, 2580];
  const trees = [[350, 2250, 38], [700, 2400, 32], [1260, 2180, 40], [1350, 2420, 34], [180, 1500, 36], [1250, 180, 34], [1600, 330, 38], [3280, 1350, 32], [130, 560, 34]];
  return {
    nome: 'Fazenda com celeiro', largura: 3400, altura: 2600,
    regioes: [
      ALL(3400, 2600),
      // o celeiro e a casa
      roofed(x0, y0, x1, y1, 550), roofed(300, 300, 1100, 950, 260),
      // o mezanino a 2,5 m, a escada e a pilha de fardos, que sobe em degraus de 50 cm
      floor(rect(loft, y0, x1 - loft, y1 - y0), { altura: 250 }),
      floor(rect(2180, 310, 400, 160), { rampa: { de: [2180, 390, 0], ate: [2580, 390, 250] } }),
      ...[50, 100, 150, 200].map((altura, i) => floor(rect(2180 + 100 * i, 960, 100, 180), { altura })),
      // os canteiros da horta, com passagem entre eles
      ...[1240, 1430, 1620].map((y) => rough(rect(520, y, 620, 110))),
      // a lama do curral, a do poço e a roça do sul
      rough(blob(2500, 1900, 260, 170, 51)), rough(blob(1480, 1120, 130, 100, 52)), rough(blob(820, 2120, 420, 170, 53)),
    ],
    muros: [
      // o celeiro: o portão a oeste, uma porta ao sul, outra ao norte e as janelas do mezanino. O desenho põe cada
      // muro em cima do chão dele: os do norte e do sul se partem onde o mezanino começa
      ...wall([x0, y1], [x0, y0], [gate(325)]), ...corner([...wall([x0, y0], [loft, y0], [door(130)]), ...wall([loft, y0], [x1, y0], [pane(220)])]),
      ...wall([x1, y0], [x1, y1], [pane(375)]), ...corner([...wall([x1, y1], [loft, y1], [pane(200)]), ...wall([loft, y1], [x0, y1], [door(480)])]),
      // o peitoril do mezanino, com uma falha por onde se salta
      { de: [loft, 480], ate: [loft, 650], espessura: 20, tapa: true, topo: 340 }, { de: [loft, 800], ate: [loft, 950], espessura: 20, tapa: true, topo: 340 },
      // fardos em cima e embaixo, e a carroça
      block(2760, 480, 120, 90, 340), block(2950, 960, 130, 100, 340), block(2800, 760, 100, 80, 340),
      block(2200, 640, 130, 90), block(2420, 780, 120, 90), block(2065, 860, 110, 90),
      // a casa, com dois cômodos
      ...wall([300, 950], [300, 300], [pane(250)]), ...corner(wall([300, 300], [1100, 300], [door(560)])), ...wall([1100, 300], [1100, 950], [door(400)]), ...corner(wall([1100, 950], [300, 950], [pane(130), door(520)])),
      ...wall([700, 300], [700, 950], [door(280)]),
      // o poço, de borda de pedra
      ...round(1480, 920, 75, { topo: 80 }),
      // a cerca da horta, aberta a leste e ao sul
      ...rail([420, 1170], [1240, 1170], [1240, 1380]), ...rail([1240, 1540], [1240, 1800], [900, 1800]), ...rail([740, 1800], [420, 1800], [420, 1170]),
      // o curral, com uma porteira aberta a oeste, outra ao norte e outra a leste
      ...rail([1750, 1750], [1750, 1450], [2300, 1450]), ...rail([2460, 1450], [3200, 1450], [3200, 1800]), ...rail([3200, 1960], [3200, 2400], [1750, 2400], [1750, 1910]),
      block(2120, 1560, 220, 60, 70), block(2050, 2200, 130, 100, 110), block(2900, 1650, 130, 100, 110), block(2850, 2200, 130, 100, 110), block(2380, 2120, 130, 100, 110),
      // fora: lenha, carroça e pedras do caminho
      low([1400, 1400], [1560, 1440], 90), low([1480, 1950], [1600, 1910], 70), low([1420, 560], [1600, 560], 70), low([150, 1120], [270, 1080], 70),
      ...trunks(trees.map(([x, y, r], i) => ({ x, y, r, turn: (i * 23) % 60, topo: 210 + ((i * 37) % 4) * 20 }))),
    ],
    beiras: [],
    objetos: [
      // a casa: a mesa de comer, a de trabalho, as cadeiras e o baú
      thing('mesa', 480, 620), thing('cadeira', 440, 540), thing('cadeira', 520, 540), thing('cadeira', 480, 700), thing('bau-com-ferragens', 365, 345),
      thing('mesa', 900, 600, [120, 70, 80]), thing('cadeira', 900, 525), thing('estante', 1065, 400, true),
      // o caixote do celeiro, os barris encostados nas paredes, o caixote do poço e o da horta
      thing('caixote', 2450, 600, [70, 70, 60]), thing('barril', 1855, 450), thing('barril', 1855, 520), thing('barril', 1145, 900),
      thing('caixote', 1620, 960, [70, 60, 50]), thing('caixote', 1700, 1230, [90, 80, 90]),
    ],
  };
}

// o pátio: a muralha do sul tem o portão, um postigo e a torre do canto; ao norte, a escadaria sobe ao terraço do salão, de onde a
// galeria segue pela borda leste e desce por outra escada
function courtyard() {
  const TOP = 400;
  const sill = (de, ate) => ({ de, ate, espessura: 20, tapa: true, topo: 290 });
  const merlons = (x0, x1, y) => Array.from({ length: Math.floor((x1 - x0) / 220) }, (_, i) => ({ de: [x0 + 30 + i * 220, y], ate: [x0 + 130 + i * 220, y], espessura: 30, tapa: true, topo: TOP + 160 }));
  const column = (x, y) => round(x, y, 35, { turn: 45 });
  return {
    nome: 'Pátio do castelo', largura: 3200, altura: 2600,
    regioes: [
      ALL(3200, 2600),
      // o teto do salão, 3,5 m acima do piso dele
      roofed(900, 0, 2300, 300, 550),
      // o salão, o terraço e a galeria, a 2 m
      floor(rect(900, 0, 1400, 700), { altura: 200 }), floor(rect(2300, 0, 900, 650), { altura: 200 }), floor(rect(2950, 650, 250, 750), { altura: 200 }),
      floor(rect(1300, 700, 600, 400), { rampa: { de: [1600, 1100, 0], ate: [1600, 700, 200] } }),
      floor(rect(2950, 1400, 250, 400), { rampa: { de: [3075, 1800, 0], ate: [3075, 1400, 200] } }),
      // a torre, o adarve até o portão e a escada, que sobe encostada na borda oeste
      floor(rect(0, 1600, 560, 600), { altura: TOP }), floor(rect(560, 2000, 840, 200), { altura: TOP }),
      floor(rect(0, 800, 180, 800), { rampa: { de: [90, 800, 0], ate: [90, 1600, TOP] } }),
      // o canteiro velho e o entulho ao pé da torre
      rough(blob(2450, 950, 200, 140, 61)), rough(blob(850, 1800, 180, 110, 62)), rough(blob(700, 2420, 190, 90, 63)),
    ],
    muros: [
      // o salão
      ...wall([900, 0], [900, 300]), ...corner(wall([900, 300], [2300, 300], [pane(250), gate(600), pane(1050)])), ...wall([2300, 300], [2300, 0]),
      { ...block(1600, 110, 260, 80), topo: 290 },
      // o parapeito do terraço e o da galeria, com colunas
      sill([910, 690], [1290, 690]), sill([1910, 690], [2290, 690]), sill([910, 320], [910, 690]),
      sill([2310, 640], [2500, 640]), sill([2640, 640], [2960, 640]), sill([2960, 640], [2960, 900]), sill([2960, 1040], [2960, 1390]),
      ...column(1200, 480), ...column(2000, 480), ...column(2500, 480), ...column(2800, 480),
      // a muralha: o portão no fim do adarve e o postigo a leste
      ...tall(380, wall([1400, 2100], [3200, 2100], [gate(100), door(1400)])),
      ...merlons(560, 1400, 2185), ...merlons(20, 560, 2185), ...merlons(200, 560, 1615),
      // o pátio: o chafariz, a carroça, o depósito e os bonecos de treino
      ...round(1600, 1420, 80, { topo: 110 }), low([1180, 1560], [1360, 1600], 90), low([1950, 1560], [2120, 1520], 90),
      block(640, 1180, 110, 90), block(785, 1195, 70, 70, 60), block(560, 1420, 150, 80), block(2700, 1500, 110, 90), block(2555, 1515, 70, 70, 60), block(2300, 1850, 160, 80), block(1150, 1860, 130, 80),
      ...round(500, 480, 25, { topo: 180 }), ...round(700, 620, 25, { topo: 180 }), ...round(400, 720, 25, { topo: 180 }), low([560, 250], [720, 250], 50), { ...low([2560, 220], [2760, 220], 60), topo: 290 }, ...round(3000, 200, 35, { topo: 300 }),
      // fora
      low([1180, 2420], [1330, 2460], 70), low([2000, 2440], [2150, 2400], 70), ...round(2600, 2400, 45, { topo: 110 }), ...round(300, 2400, 45, { topo: 110 }),
    ],
    beiras: [],
  };
}

// o desfiladeiro: a passagem entre dois paredões de 4 m, com uma ilha de rocha no meio. A cada paredão se sobe por uma rampa cavada
// dentro dele, com a boca atrás de um rochedo
function gorge() {
  const TOP = 400;
  const north = [[0, 0], [4000, 0], [4000, 640], [3650, 600], [3200, 660], [2750, 620], [2300, 480], [1750, 470], [1400, 600], [1000, 640], [500, 600], [0, 660]];
  const south = [[0, 1800], [0, 1150], [450, 1210], [900, 1160], [1350, 1200], [1750, 1330], [2300, 1340], [2700, 1190], [3100, 1160], [3550, 1210], [4000, 1140], [4000, 1800]];
  const isle = [[1830, 860], [2030, 800], [2230, 860], [2250, 960], [2060, 1020], [1840, 960]];
  const stone = (x, y, r, more, turn = 0) => round(x, y, r, { topo: TOP + more, turn });
  return {
    nome: 'Desfiladeiro', largura: 4000, altura: 1800,
    regioes: [
      ALL(4000, 1800),
      floor(north, { altura: TOP }), floor(south, { altura: TOP }), floor(isle, { altura: 250 }),
      // a boca e a rampa do norte, que sobe para leste; as do sul sobem para oeste
      floor(rect(560, 260, 200, 420), { altura: 0 }), floor(rect(760, 260, 800, 160), { rampa: { de: [760, 340, 0], ate: [1560, 340, TOP] } }),
      floor(rect(3240, 1120, 200, 420), { altura: 0 }), floor(rect(2440, 1380, 800, 160), { rampa: { de: [3240, 1460, 0], ate: [2440, 1460, TOP] } }),
      // as pedras soltas do chão
      rough(blob(1350, 780, 170, 90, 71)), rough(blob(2700, 1020, 180, 90, 72)), rough(blob(2050, 640, 120, 80, 73)), rough(blob(180, 800, 120, 80, 74)), rough(blob(3800, 960, 130, 90, 75)),
    ],
    muros: [
      // os rochedos que tapam as bocas
      ...round(660, 790, 80, { topo: 260 }), ...round(3340, 1010, 80, { topo: 260, turn: 20 }),
      // no chão da passagem
      ...round(1050, 1020, 55, { topo: 130 }), ...round(1560, 900, 50, { topo: 120, turn: 25 }), ...round(2520, 830, 55, { topo: 130, turn: 15 }), ...round(2960, 860, 50, { topo: 120 }),
      low([350, 1000], [470, 1020], 70), low([1230, 1060], [1350, 1030], 60), low([2760, 760], [2880, 740], 60), low([3560, 800], [3680, 820], 70), low([1960, 1180], [2100, 1190], 60), low([880, 780], [980, 760], 60),
      // na beira de cada paredão, a proteção de quem espera em cima
      ...stone(1660, 380, 45, 110), ...stone(1950, 370, 50, 120, 20), ...stone(2240, 380, 45, 100, 40), ...stone(2620, 480, 50, 120), ...stone(3050, 540, 45, 110, 30), ...stone(3500, 480, 50, 110), ...stone(250, 500, 50, 120),
      ...stone(2200, 1440, 45, 110, 10), ...stone(1850, 1450, 50, 120, 30), ...stone(1520, 1370, 45, 100), ...stone(1120, 1300, 50, 120, 20), ...stone(650, 1310, 45, 110), ...stone(200, 1310, 50, 110, 40), ...stone(3700, 1330, 50, 120),
    ],
    beiras: [],
  };
}

// a praia: o mar raso ao sul, em dois degraus de 40 cm, rochedos que se sobem, pilares que não, e a gruta de duas bocas na falésia, a segunda apertada
function beach() {
  const [width, height] = [3600, 2400];
  const shore = [[0, 1750], [420, 1680], [900, 1780], [1400, 1700], [1900, 1820], [2400, 1740], [2900, 1660], [3300, 1740], [3600, 1700]];
  const deep = [[0, 2080], [600, 2020], [1300, 2100], [2000, 2120], [2700, 2030], [3600, 2070]];
  // a gruta: a boca larga, a câmara e a boca estreita
  const cave = [[2210, 600], [2230, 420], [2120, 300], [2300, 160], [2700, 120], [3050, 180], [3120, 330], [3070, 440], [3070, 600], [2980, 600], [2970, 430], [2650, 400], [2450, 440], [2430, 600]];
  const edges = [[[0, 520], [600, 440], [1100, 560], [1600, 480], [2100, 600], [2210, 600]], [[2430, 600], [2700, 570], [2980, 600]], [[3070, 600], [3250, 600], [3600, 520]]];
  const cliff = [[0, 0], ...edges.flat(), [3600, 0]];
  const chain = (points) => points.slice(1).map((p, i) => ({ de: points[i], ate: p, espessura: 30, tapa: true }));
  const sea = (line) => [...line, [width, height], [0, height]];
  // as lajes secas no meio da água
  const slabs = [[1400, 1920, 300, 240], [2760, 1880, 320, 200]];
  const surf = 1860;
  return {
    nome: 'Praia com rochedos', largura: width, altura: height,
    regioes: [
      ALL(width, height),
      // a falésia é como a rocha das masmorras: um piso mais alto que um degrau, com o muro na borda
      floor(cliff, { altura: 60 }), floor(cave, { altura: 0, teto: 280 }),
      floor(sea(shore), { altura: -40 }), floor(sea(deep), { altura: -80 }), ...slabs.map((s) => floor(rect(...s), { altura: 0 })),
      rough([...shore, [width, surf], [0, surf]]), ...around([0, surf, width, height], slabs.map(box)).map(rough),
      // a laje de 50 cm, com outra de 1 m em cima
      floor([[620, 1000], [900, 920], [1180, 1000], [1200, 1240], [900, 1320], [640, 1240]], { altura: 50 }), floor([[760, 1040], [960, 1000], [1080, 1080], [1040, 1200], [820, 1220]], { altura: 100 }),
      // o rochedo de 2 m, com a rampa do lado da terra
      floor([[1820, 1080], [2180, 1020], [2360, 1160], [2300, 1400], [1980, 1440], [1800, 1300]], { altura: 200 }), floor(rect(2000, 760, 160, 320), { rampa: { de: [2080, 760, 0], ate: [2080, 1080, 200] } }),
      // as algas da maré
      rough(blob(1500, 1480, 200, 90, 81)), rough(blob(2900, 1400, 190, 100, 82)), rough(blob(300, 1420, 170, 90, 83)),
    ],
    muros: [
      ...[...edges, cave.slice(0, 9), cave.slice(9)].flatMap(chain),
      // a pedra que esconde a boca estreita, e as de dentro
      ...round(3020, 810, 65, { topo: 200 }), ...round(2700, 260, 40, { topo: 130 }), low([2400, 300], [2500, 270], 50),
      // os pilares de rocha, de alturas diferentes
      ...round(420, 760, 75, { topo: 260 }), ...round(1450, 850, 70, { topo: 180, turn: 20 }), ...round(1560, 1230, 55, { topo: 140, turn: 30 }), ...round(2650, 1120, 80, { topo: 300, turn: 10 }), ...round(3250, 1150, 60, { topo: 150 }), ...round(520, 1900, 65, { topo: 120 }), ...round(2250, 1950, 70, { topo: 170, turn: 25 }), ...round(3350, 2000, 55, { topo: 90 }),
      // no alto do rochedo e da laje
      { ...low([2200, 1200], [2260, 1300], 50), topo: 300 }, { ...low([1900, 1330], [2010, 1360], 50), topo: 300 },
      // o barco virado, os troncos que o mar trouxe e as pedras miúdas
      low([1240, 1560], [1440, 1600], 100), low([2460, 1540], [2640, 1500], 50), low([160, 1150], [320, 1120], 50), low([1180, 760], [1300, 790], 60), low([2440, 820], [2560, 790], 60), low([3350, 820], [3470, 850], 60), low([760, 1500], [860, 1530], 60), low([3180, 1520], [3300, 1540], 60),
    ],
    beiras: [],
  };
}

export const ROAD = {
  'acampamento-na-estrada': camp(),
  'fazenda-com-celeiro': farm(),
  'patio-do-castelo': courtyard(),
  desfiladeiro: gorge(),
  'praia-com-rochedos': beach(),
};
