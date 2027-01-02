// Os campos de batalha da cidade (tarefa 174, lote 2). A casa em que se entra tem muros e o chão da rua; a que só serve de
// telhado é um piso alto, cheio por baixo.
import { around, box, corner, door, floor, low, pane, rect, roofed, rough, round, thing, trunks, wall } from './formas.mjs';

const ALL = (width, height) => floor(rect(0, 0, width, height));
const gate = (em) => ({ ...door(em), largura: 200 });
const tall = (topo, walls) => walls.map((w) => ({ ...w, topo }));
/** O pano da barraca. */
const THIN = 10;
/** Um caixote de lado `size`, num muro só: com dois, a tela do jogador mostra meio caixote quando ele só viu um. */
const crate = (x, y, size = 80, topo = 90) => ({ de: [x - Math.round(size * 0.4), y], ate: [x + Math.round(size * 0.4), y], espessura: size, tapa: true, topo });

/** Um caixote que se quebra, do tamanho do de cima. */
const box90 = (x, y, size = 80) => thing('caixote', x, y, [size, size, 90]);

// a praça: o chafariz no meio, as barracas em volta, casas ao norte e ao sul e três ruas de saída
function market() {
  const stall = (x, y, back) => [
    { de: [x - 110, y], ate: [x + 110, y], espessura: 50, tapa: true, topo: 100 },
    { de: [x - 120, y + back], ate: [x + 120, y + back], espessura: THIN, tapa: true, topo: 220 },
  ];
  return {
    nome: 'Praça do mercado', largura: 3200, altura: 2600,
    regioes: [
      ALL(3200, 2600),
      // as casas, e o armazém do portão largo ao sul
      ...[[250, 0, 800, 380], [800, 0, 1400, 380], [1800, 0, 2400, 380], [2400, 0, 2950, 380], [250, 2220, 1000, 2600], [2100, 2220, 2950, 2600]].map((r) => roofed(...r, 260)),
      roofed(1000, 2220, 2100, 2600, 350),
      // o tanque do chafariz, de um degrau, com água por cima
      floor(rect(1440, 1090, 320, 320), { altura: 50 }), rough(rect(1440, 1090, 320, 320)),
      // o palanque do pregoeiro, também de um degrau
      floor(rect(2560, 1620, 300, 260), { altura: 50 }),
      rough([[1180, 1690], [1330, 1640], [1480, 1730], [1400, 1850], [1210, 1820]]),
      rough([[2020, 560], [2210, 520], [2260, 640], [2080, 700]]),
    ],
    muros: [
      // as casas do norte, dos dois lados da rua
      ...wall([250, 0], [250, 380]), ...corner(wall([250, 380], [1400, 380], [pane(120), door(300), door(750), pane(950)])), ...wall([1400, 380], [1400, 0]), ...wall([800, 0], [800, 380]),
      ...wall([1800, 0], [1800, 380]), ...corner(wall([1800, 380], [2950, 380], [door(150), pane(350), pane(700), door(900)])), ...wall([2950, 380], [2950, 0]), ...wall([2400, 0], [2400, 380]),
      // as do sul, coladas
      ...wall([250, 2600], [250, 2220]), ...corner(wall([250, 2220], [2950, 2220], [door(200), pane(450), pane(900), gate(1250), pane(1650), pane(2050), door(2350)])), ...wall([2950, 2220], [2950, 2600]),
      ...wall([1000, 2220], [1000, 2600]), ...wall([2100, 2220], [2100, 2600]),
      // a coluna do chafariz
      ...round(1600, 1250, 45, { topo: 230, turn: 30 }),
      ...stall(760, 860, -130), ...stall(1120, 860, -130), ...stall(2080, 900, -130), ...stall(2440, 900, -130),
      ...stall(560, 1660, 130), ...stall(920, 1660, 130), ...stall(2140, 1680, 130),
      // a carroça e as sobras da feira
      low([540, 1230], [720, 1290], 90), low([2540, 1230], [2700, 1180], 90),
    ],
    beiras: [],
    // os caixotes e os barris da feira
    objetos: [
      ...[[1330, 560], [1890, 590], [1000, 2040], [1800, 2040], [2900, 1900]].map(([x, y]) => box90(x, y)), thing('caixote', 1165, 2070, [60, 60, 60]),
      thing('barril', 1975, 600), thing('barril', 925, 2060), thing('barril', 2815, 1960),
    ],
  };
}

// o beco sem saída entre duas casas de telhado a 3 m. Ao primeiro telhado se sobe pela escada de fora, ao segundo se passa pelo
// passadiço que fecha o beco ao norte, e dele se desce pelo puxado dos fundos. O motor só salta para baixo: do telhado ao beco
function alley() {
  const edge = (de, ate) => ({ de, ate, espessura: 20, tapa: true, topo: 370 });
  return {
    nome: 'Beco e telhados', largura: 2400, altura: 2000,
    regioes: [
      ALL(2400, 2000),
      floor(rect(450, 400, 640, 1150), { altura: 300 }),
      floor(rect(1250, 400, 700, 1150), { altura: 300 }),
      // a escada e o patamar
      floor(rect(290, 680, 160, 760), { rampa: { de: [370, 1440, 0], ate: [370, 680, 300] } }), rough(rect(290, 680, 160, 760)),
      floor(rect(290, 520, 160, 160), { altura: 300 }),
      // o passadiço: por baixo dele não se passa
      floor(rect(1090, 400, 160, 160), { altura: 300 }),
      // o puxado dos fundos
      floor(rect(1950, 500, 220, 420), { altura: 150 }),
      rough([[1110, 900], [1230, 880], [1230, 1120], [1120, 1160]]),
      rough([[1900, 1700], [2150, 1640], [2240, 1820], [1980, 1880]]),
    ],
    muros: [
      // as platibandas, com uma falha de cada lado do beco, por onde se salta para dentro dele
      edge([450, 410], [1940, 410]), edge([450, 1540], [1080, 1540]), edge([1080, 560], [1080, 760]), edge([1080, 1160], [1080, 1540]), edge([460, 700], [460, 1540]),
      edge([1260, 1540], [1940, 1540]), edge([1260, 560], [1260, 760]), edge([1260, 1160], [1260, 1540]), edge([1940, 930], [1940, 1540]),
      // as chaminés
      ...round(780, 1200, 45, { topo: 430 }), ...round(1620, 760, 45, { topo: 430 }), ...round(1600, 1300, 45, { topo: 430 }),
      // na rua: caixotes, uma carroça e barris
      crate(1135, 660, 70), crate(1210, 1380, 70), crate(700, 1680), crate(865, 1700, 60, 60), low([1400, 1750], [1580, 1720], 90),
      low([600, 230], [780, 210], 90), crate(1700, 220), ...round(150, 1150, 35, { topo: 100 }), ...round(160, 1240, 35, { topo: 100 }), ...round(2230, 1150, 35, { topo: 100 }), crate(2220, 320),
    ],
    beiras: [],
  };
}

// o portão: a muralha de 3 m de grossura, com o adarve a 4 m e uma torre de cada lado. O chão tem uma altura só em cada ponto: a
// passagem corta o adarve em dois, e cada lado tem a escada dele. A portinhola fica na ponta leste
function cityGate() {
  const merlons = (y, from, to) => {
    const out = [];
    for (let x = from; x + 110 <= to; x += 220) out.push({ de: [x + 10, y], ate: [x + 110, y], espessura: 30, tapa: true, topo: 560 });
    return out;
  };
  const stand = (x, y0, y1) => ({ de: [x, y0], ate: [x, y1], espessura: 30, tapa: true, topo: 560 });
  return {
    nome: 'Portão da muralha', largura: 3000, altura: 2200,
    regioes: [
      ALL(3000, 2200),
      floor(rect(0, 950, 1380, 300), { altura: 400 }), floor(rect(1620, 950, 1260, 300), { altura: 400 }),
      // as torres
      floor(rect(1040, 830, 340, 540), { altura: 400 }), floor(rect(1620, 830, 340, 540), { altura: 400 }),
      // as escadas do lado de dentro
      floor(rect(180, 1250, 700, 150), { rampa: { de: [180, 1325, 0], ate: [880, 1325, 400] } }), rough(rect(180, 1250, 700, 150)),
      floor(rect(880, 1250, 160, 150), { altura: 400 }),
      floor(rect(2120, 1250, 480, 150), { altura: 400 }),
      floor(rect(2120, 1400, 150, 660), { rampa: { de: [2195, 2060, 0], ate: [2195, 1400, 400] } }), rough(rect(2120, 1400, 150, 660)),
      rough([[520, 380], [760, 320], [860, 520], [620, 600]]),
      rough([[2250, 300], [2520, 260], [2560, 460], [2330, 520]]),
    ],
    muros: [
      ...tall(380, wall([1380, 1100], [1620, 1100], [gate(20)])),
      ...tall(380, wall([2880, 1100], [3000, 1100], [door(10)])),
      ...merlons(965, 20, 900), ...merlons(965, 2060, 2880), ...merlons(845, 1050, 1380), ...merlons(845, 1630, 1960),
      stand(1055, 850, 930), stand(1945, 850, 930), stand(1365, 860, 1000), stand(1635, 860, 1000), stand(1365, 1200, 1350), stand(1635, 1200, 1350),
      // fora: o que sobrou de um cerco
      low([1050, 420], [1230, 470], 80), low([1750, 430], [1930, 380], 80), low([1420, 180], [1580, 180], 60), ...round(350, 640, 45, { topo: 110 }), ...round(2780, 620, 45, { topo: 110 }),
      // dentro: o pátio
      crate(1220, 1560), crate(1385, 1590, 60, 60), crate(1760, 1620), low([1380, 1860], [1620, 1860], 90), low([820, 1800], [1000, 1750], 90), crate(2560, 1700), crate(2725, 1730, 60, 60), low([420, 1750], [420, 1930], 60),
    ],
    beiras: [],
  };
}

// o cais: a água fica 1,5 m abaixo, com uma escada larga; cada píer tem um barco encostado. Os barcos ficam 50 cm abaixo do cais
function docks() {
  const [pier1, pier2] = [[700, 1100, 260, 850], [2200, 1100, 260, 850]];
  const boats = [[960, 1420, 240, 420], [1960, 1300, 240, 460]];
  const stairs = [1330, 1100, 500, 160];
  const water = around([0, 1100, 3200, 2200], [pier1, pier2, ...boats, stairs].map(box));
  const rail = (de, ate) => ({ de, ate, espessura: 20, tapa: true, topo: 20 });
  return {
    nome: 'Cais do porto', largura: 3200, altura: 2200,
    regioes: [
      ALL(3200, 2200),
      // o armazém
      roofed(1900, 150, 2950, 780, 400),
      floor(rect(0, 1100, 3200, 1100), { altura: -150 }),
      floor(rect(...pier1), { altura: 0 }), floor(rect(...pier2), { altura: 0 }),
      ...boats.map((b) => floor(rect(...b), { altura: -50 })),
      floor(rect(...stairs), { rampa: { de: [1330, 1180, 0], ate: [1830, 1180, -150] } }),
      ...water.map(rough),
    ],
    muros: [
      // o armazém
      ...corner(wall([1900, 150], [2950, 150], [pane(250), pane(700)])), ...wall([2950, 150], [2950, 780], [door(260)]), ...corner(wall([2950, 780], [1900, 780], [pane(150), gate(430), pane(800)])), ...wall([1900, 780], [1900, 150], [door(380)]),
      crate(2080, 370, 110, 220), crate(2720, 300, 110, 220), low([2350, 430], [2530, 430], 80),
      // a beira do cais: as pilhas de dois caixotes, amarradas, e os fardos
      crate(500, 760, 120, 230), crate(1180, 560, 120, 230), low([820, 520], [1000, 480], 90), low([1560, 860], [1740, 860], 90), low([320, 320], [500, 300], 90),
      // um fardo em cada píer e um na ponta leste, que ficam quando a carga se quebra
      crate(3080, 940, 110, 120), crate(860, 1680, 90), crate(2330, 1760, 90),
      // a amurada dos barcos, do lado da água
      rail([1190, 1430], [1190, 1830]), rail([970, 1430], [1190, 1430]), rail([970, 1830], [1190, 1830]),
      rail([1970, 1310], [1970, 1750]), rail([1970, 1310], [2190, 1310]), rail([1970, 1750], [2190, 1750]),
    ],
    beiras: [],
    // os caixotes soltos do armazém, os da beira do cais e a carga dos píeres
    objetos: [
      ...[[2080, 260], [2190, 260], [2876, 300], [2760, 620]].map(([x, y]) => thing('caixote', x, y, [110, 110, 110])),
      ...[[330, 760], [440, 880], [1350, 560], [1240, 680], [1600, 300]].map(([x, y]) => thing('caixote', x, y, [120, 120, 120])),
      box90(770, 1380, 90), thing('barril', 760, 1465), box90(2390, 1350, 90), thing('barril', 2400, 1435),
    ],
  };
}

// o cemitério: o muro de 2 m em volta, com o portão, a falha por onde se entra pelos fundos e o mausoléu no meio
function graveyard() {
  const graves = [];
  for (const [y, xs] of [[620, [520, 760, 1000, 1800, 2040, 2280]], [900, [520, 760, 1000, 1800, 2040, 2280]], [1240, [520, 760, 1000, 1240, 1800, 2040]], [1520, [520, 760, 1000, 1800, 2040, 2280]]]) for (const x of xs) graves.push([x, y]);
  const open = [1180, 1440, 90, 200];
  const trees = [[160, 420, 30], [140, 1300, 38], [2660, 500, 34], [2650, 1700, 30], [480, 2070, 28], [1950, 2080, 32], [430, 400, 40], [2380, 1760, 42], [1150, 110, 26], [2080, 120, 30]];
  return {
    nome: 'Cemitério', largura: 2800, altura: 2200,
    regioes: [
      ALL(2800, 2200),
      // o mausoléu
      roofed(1180, 420, 1620, 860, 300),
      // a cova aberta, de meio metro, e a terra dela
      floor(rect(...open), { altura: -50 }), rough([[1290, 1430], [1390, 1450], [1400, 1600], [1300, 1640]]),
      // o entulho da falha do muro
      rough([[2430, 1000], [2580, 980], [2620, 1180], [2440, 1220]]),
      rough([[1560, 1660], [1900, 1620], [1960, 1780], [1620, 1820]]),
    ],
    muros: [
      ...tall(200, [
        ...corner(wall([300, 250], [2500, 250])), ...wall([2500, 250], [2500, 1020]), ...wall([2500, 1190], [2500, 1950]),
        ...corner(wall([2500, 1950], [300, 1950], [gate(1000)])), ...wall([300, 1950], [300, 250], [door(800)]),
      ]),
      // o mausoléu
      ...corner(wall([1180, 420], [1620, 420])), ...wall([1620, 420], [1620, 860]), ...corner(wall([1620, 860], [1180, 860], [door(170)])), ...wall([1180, 860], [1180, 420]),
      low([1400, 530], [1400, 640], 90),
      // as lápides: a pedra em pé e a laje
      ...graves.flatMap(([x, y], i) => [{ de: [x - 35, y], ate: [x + 35, y], espessura: 20, tapa: true, topo: 90 + ((i * 29) % 4) * 15 }, { de: [x, y + 28], ate: [x, y + 110], espessura: 70, tapa: true, topo: 30 }]),
      ...trunks(trees.map(([x, y, r], i) => ({ x, y, r, turn: (i * 23) % 60, topo: 210 + ((i * 37) % 4) * 20 }))),
    ],
    beiras: [],
  };
}

export const CITY = {
  'praca-do-mercado': market(),
  'beco-e-telhados': alley(),
  'portao-da-muralha': cityGate(),
  'cais-do-porto': docks(),
  cemiterio: graveyard(),
};
