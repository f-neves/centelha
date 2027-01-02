// Os campos de batalha de masmorra (tarefa 174, lote 3). O mapa todo é rocha, um piso alto, e cada sala, corredor ou gruta é cavada
// nela: o piso de baixo vem depois na lista. Os muros ficam na borda do que foi cavado e vão até o teto.
import { away, blob, corner, door, floor, hidden, low, rect, roof, rough, round, trunks, wall, woods } from './formas.mjs';

// mais que um degrau. O desenho põe o muro em cima do chão mais alto que ele toca: rocha alta daria muro alto demais
const ROCK = 60;
const rock = (width, height) => floor(rect(0, 0, width, height), { altura: ROCK });
/** Uma sala, pelos cantos opostos dos eixos dos muros, com o teto a `teto`. */
const room = (x0, y0, x1, y1, teto) => floor(rect(x0, y0, x1 - x0, y1 - y0), { altura: 0, teto });
const gate = (em) => ({ ...door(em), largura: 200 });
/** Os muros que não são porta viram grade: barram e deixam ver. */
const bars = (walls) => walls.map((w) => (w.tipo ? w : { ...w, tapa: false }));
/** Um bloco de pedra ou madeira, de eixo deitado: caixote, sarcófago, mesa, catre. */
const block = (x, y, w, h, topo = 90) => {
  // a ponta do muro é redonda na colisão e reta no desenho: um décimo da grossura fica de fora
  const half = Math.round(w / 2 - h / 10);
  return { de: [x - half, y], ate: [x + half, y], espessura: h, tapa: true, topo };
};
const column = (x, y, r = 40, turn = 45) => round(x, y, r, { turn });

// a cripta: a antecâmara e a sala dos sarcófagos, com um corredor ao norte; ao sul, a passagem secreta que liga a antecâmara ao ossuário
function crypt() {
  const tombs = [[1020, 620], [1020, 900], [1020, 1180], [1480, 620], [1480, 900], [1480, 1180]];
  return {
    nome: 'Cripta', largura: 2400, altura: 1800,
    regioes: [
      rock(2400, 1800),
      room(0, 800, 100, 1000, 320), room(100, 300, 2300, 1500, 320), room(100, 100, 2300, 300, 240), room(100, 1500, 2300, 1700, 240),
      // o estrado do túmulo principal, de um degrau
      floor(rect(1850, 420, 330, 340), { altura: 40 }),
      rough([[180, 1240], [360, 1200], [420, 1380], [240, 1440]]),
      // os ossos
      rough([[1780, 1180], [2000, 1100], [2240, 1180], [2200, 1340], [1900, 1360]]),
      rough([[1200, 1320], [1340, 1300], [1380, 1420], [1220, 1440]]),
    ],
    muros: [
      ...wall([0, 800], [100, 800]), ...wall([0, 1000], [100, 1000]),
      ...corner(wall([100, 100], [2300, 100])), ...wall([2300, 100], [2300, 1700]), ...corner(wall([2300, 1700], [100, 1700])), ...wall([100, 1700], [100, 100], [gate(700)]),
      ...corner(wall([100, 300], [2300, 300], [door(300), door(1100), door(1850)])),
      ...corner(wall([100, 1500], [2300, 1500], [hidden(150), hidden(1950)])),
      ...wall([800, 300], [800, 1500], [gate(500)]),
      ...wall([1700, 300], [1700, 1500], [door(250)]),
      ...corner(wall([1700, 900], [2300, 900], [door(250)])),
      // a antecâmara
      ...column(300, 600), ...column(600, 600), ...column(300, 1200), ...column(600, 1200), low([440, 400], [560, 400], 50),
      // os sarcófagos e as colunas entre eles
      ...tombs.map(([x, y]) => block(x, y, 200, 90)),
      ...column(1250, 460), ...column(1250, 1180),
      { ...block(2015, 590, 200, 90), topo: 130 },
      // as prateleiras do ossuário e a sobra da obra na passagem
      block(1850, 1000, 160, 50, 180), block(1845, 1430, 140, 50, 180), block(1250, 1575, 80, 60, 60),
    ],
    beiras: [],
  };
}

// as celas: três de cada lado de um corredor, com a frente de grade; a sala da guarda ao fundo, a galeria de vigia ao norte e a porta
// secreta entre a última cela e a guarda
function prison() {
  const cells = [400, 800, 1200];
  return {
    nome: 'Celas da prisão', largura: 2600, altura: 1800,
    regioes: [
      rock(2600, 1800),
      room(0, 800, 100, 1000, 280), room(100, 100, 2500, 300, 240), room(100, 300, 2500, 1500, 280),
      rough([[1240, 1280], [1420, 1260], [1440, 1420], [1260, 1440]]),
      rough([[450, 380], [600, 360], [640, 520], [480, 540]]),
      rough([[2180, 1260], [2400, 1240], [2420, 1420], [2200, 1440]]),
    ],
    muros: [
      ...wall([0, 800], [100, 800]), ...wall([0, 1000], [100, 1000]),
      ...corner(wall([100, 100], [2500, 100])), ...wall([2500, 100], [2500, 1500]), ...corner(wall([2500, 1500], [100, 1500])), ...wall([100, 1500], [100, 100], [gate(500)]),
      // a entrada, a galeria e a guarda
      ...wall([400, 100], [400, 300], [door(50)]),
      ...corner(wall([400, 300], [2500, 300], [door(1700)])),
      ...wall([400, 300], [400, 800]), ...wall([400, 800], [400, 1000], [door(50)]), ...wall([400, 1000], [400, 1500]),
      ...wall([1600, 300], [1600, 800]), ...wall([1600, 800], [1600, 1000], [door(50)]), ...wall([1600, 1000], [1600, 1500], [hidden(200)]),
      // as celas
      ...cells.flatMap((x) => [...bars(wall([x, 800], [x + 400, 800], [door(150)])), ...bars(wall([x, 1000], [x + 400, 1000], [door(150)]))]),
      ...[800, 1200].flatMap((x) => [...wall([x, 300], [x, 800]), ...wall([x, 1000], [x, 1500])]),
      // os catres
      ...cells.flatMap((x) => [block(x + 235, 385, 180, 70, 50), block(x + 165, 1415, 180, 70, 50)]),
      // a entrada: o balcão. A guarda: as mesas, o armário das armas e os barris
      low([250, 400], [250, 560], 60), low([250, 1240], [250, 1400], 60),
      block(2050, 900, 260, 100), block(1850, 480, 160, 60, 180), ...round(2380, 420, 40, { topo: 100 }), ...round(2380, 540, 40, { topo: 100 }), block(1900, 1330, 200, 90), ...column(1850, 1120), ...column(2250, 1120), ...column(2250, 680), ...column(1850, 680),
      // a galeria
      block(1100, 120, 80, 40, 80), block(1800, 280, 80, 40, 80),
    ],
    beiras: [],
  };
}

// o templo: a nave de colunas com o poço no meio, o altar 1 m acima com três escadas, e uma sala de cada lado do vestíbulo
function temple() {
  const [pit, step] = [[1100, 1000, 400, 400], 30];
  const [x0, y0, x1, y1] = [pit[0] - step, pit[1] - step, pit[0] + pit[2] + step, pit[1] + pit[3] + step];
  const edge = (de, ate) => ({ de, ate, espessura: 30, tapa: true, topo: 50 });
  const stairs = [
    [rect(1900, 1000, 200, 400), { de: [1900, 1200, 0], ate: [2100, 1200, 100] }],
    [rect(2400, 400, 200, 200), { de: [2500, 400, 0], ate: [2500, 600, 100] }],
    [rect(2400, 1800, 200, 200), { de: [2500, 2000, 0], ate: [2500, 1800, 100] }],
  ];
  return {
    nome: 'Templo subterrâneo', largura: 3000, altura: 2400,
    regioes: [
      rock(3000, 2400),
      room(0, 1100, 100, 1300, 320), room(100, 200, 500, 2200, 320), room(500, 200, 2900, 2200, 700),
      floor(rect(2100, 600, 800, 1200), { altura: 100 }),
      ...stairs.flatMap(([p, rampa]) => [floor(p, { rampa }), rough(p)]),
      floor(rect(...pit), { altura: -400 }),
      rough([[700, 1900], [900, 1860], [960, 2040], [760, 2100]]),
      rough([[1560, 320], [1760, 300], [1800, 460], [1600, 500]]),
    ],
    muros: [
      ...wall([0, 1100], [100, 1100]), ...wall([0, 1300], [100, 1300]),
      ...corner(wall([100, 200], [2900, 200])), ...wall([2900, 200], [2900, 2200]), ...corner(wall([2900, 2200], [100, 2200])), ...wall([100, 2200], [100, 200], [gate(900)]),
      // o vestíbulo e as duas salas
      ...wall([500, 200], [500, 2200], [door(250), gate(900), door(1650)]),
      ...wall([100, 800], [500, 800], [door(150)]), ...wall([100, 1600], [500, 1600], [door(150)]),
      // as colunas
      ...[800, 1150, 1500, 1850].flatMap((x) => [...column(x, 650, 50), ...column(x, 1750, 50)]),
      // a beira do poço, com uma falha de cada lado
      edge([x0, y0], [x1, y0]), edge([x0, y1], [x1, y1]), edge([x0, y0], [x0, 1130]), edge([x0, 1270], [x0, y1]), edge([x1, y0], [x1, 1130]), edge([x1, 1270], [x1, y1]),
      // o altar e as duas estátuas
      { ...block(2550, 1200, 120, 100), de: [2550, 1120], ate: [2550, 1280], topo: 200 }, ...round(2250, 800, 45, { topo: 320 }), ...round(2250, 1600, 45, { topo: 320 }),
      // os bancos da nave e as salas do lado
      block(760, 1000, 60, 50, 50), ...[820, 1560].map((y) => block(1300, y, 260, 50, 50)), ...[820, 1560].map((y) => block(1700, y, 200, 50, 50)),
      block(235, 300, 120, 60, 180), block(300, 500, 160, 80), block(235, 2100, 120, 60, 180), block(300, 1900, 160, 80),
    ],
    beiras: [],
  };
}

// o esgoto: o canal principal de ponta a ponta e o que desce do norte, 1 m abaixo das passarelas, com uma ponte sobre cada um. Por
// baixo da ponte não se passa: cada trecho de canal tem a rampa dele. Ao sul, dois depósitos ligados por um túnel
function sewer() {
  const ramps = [
    [rect(400, 800, 200, 100), { de: [400, 850, 0], ate: [600, 850, -100] }],
    [rect(850, 1100, 200, 100), { de: [850, 1150, 0], ate: [1050, 1150, -100] }],
    [rect(1950, 1100, 200, 100), { de: [1950, 1150, 0], ate: [2150, 1150, -100] }],
    [rect(2500, 800, 200, 100), { de: [2500, 850, 0], ate: [2700, 850, -100] }],
    [rect(1300, 250, 100, 200), { de: [1350, 250, 0], ate: [1350, 450, -100] }],
  ];
  const water = [rect(0, 800, 400, 400), rect(400, 900, 450, 300), rect(600, 800, 800, 100), rect(850, 900, 550, 200), rect(1050, 1100, 350, 100), rect(1600, 800, 900, 300), rect(1600, 1100, 350, 100), rect(2150, 1100, 850, 100), rect(2500, 900, 500, 200), rect(2700, 800, 300, 100), rect(1400, 0, 300, 600), rect(1300, 0, 100, 250), rect(1300, 450, 100, 150)];
  const grate = (de, ate) => ({ de, ate, espessura: 20, tapa: false });
  return {
    nome: 'Esgoto', largura: 3000, altura: 2000,
    regioes: [
      rock(3000, 2000),
      room(0, 600, 3000, 1400, 300), room(1100, 0, 1900, 600, 300),
      // os depósitos, o túnel e a sala das comportas
      room(300, 1400, 1000, 1900, 260), room(1000, 1550, 1700, 1750, 220), room(1700, 1400, 2700, 1900, 260), room(2100, 100, 2800, 600, 260), room(200, 100, 900, 600, 260),
      floor(rect(0, 800, 3000, 400), { altura: -100 }), floor(rect(1300, 0, 400, 600), { altura: -100 }),
      floor(rect(1400, 800, 200, 400), { altura: 0 }),
      ...ramps.map(([p, rampa]) => floor(p, { rampa })),
      ...water.map(rough),
      rough([[1800, 1620], [2040, 1580], [2080, 1780], [1840, 1820]]),
    ],
    muros: [
      // as grades na ponta dos canais
      grate([10, 800], [10, 1200]), grate([2990, 800], [2990, 1200]), grate([1300, 10], [1700, 10]),
      // o túnel principal, ao norte e ao sul
      ...wall([0, 600], [200, 600]), ...bars(wall([200, 600], [900, 600], [door(300)])), ...corner(wall([900, 600], [1100, 600])), ...corner(wall([1900, 600], [2100, 600])), ...bars(wall([2100, 600], [2800, 600], [door(300)])), ...wall([2800, 600], [3000, 600]),
      ...wall([0, 1400], [3000, 1400], [door(600), door(2100)]),
      // o canal do norte
      ...wall([1100, 600], [1100, 0]), ...wall([1900, 0], [1900, 600]),
      // as salas
      ...wall([200, 600], [200, 100]), ...corner(wall([200, 100], [900, 100])), ...wall([900, 100], [900, 600]),
      ...wall([2100, 600], [2100, 100]), ...corner(wall([2100, 100], [2800, 100])), ...wall([2800, 100], [2800, 600]),
      ...wall([300, 1400], [300, 1900]), ...corner(wall([300, 1900], [1000, 1900])), ...wall([1000, 1900], [1000, 1750]), ...wall([1000, 1550], [1000, 1400]),
      ...corner(wall([1000, 1550], [1700, 1550])), ...corner(wall([1000, 1750], [1700, 1750])),
      ...wall([1700, 1400], [1700, 1550]), ...wall([1700, 1750], [1700, 1900]), ...corner(wall([1700, 1900], [2700, 1900])), ...wall([2700, 1900], [2700, 1400]),
      // caixotes, barris e canos
      block(160, 635, 90, 60), block(1000, 740, 90, 60), block(2000, 740, 90, 60), block(2880, 635, 90, 60), block(850, 1365, 90, 60), block(1300, 1260, 90, 60), block(1800, 1365, 90, 60), block(2600, 1260, 90, 60),
      block(450, 1500, 120, 100), block(450, 1780, 120, 100, 180), block(850, 1450, 100, 90), block(2450, 1520, 140, 100), block(2200, 1780, 140, 100, 180), block(2610, 1780, 100, 90),
      block(400, 220, 180, 90), ...round(780, 220, 40, { topo: 110 }), block(2300, 250, 160, 80, 150), block(2640, 320, 90, 80), ...round(1150, 150, 35, { topo: 180 }), ...round(1850, 200, 35, { topo: 180 }),
    ],
    beiras: [],
  };
}

// a caverna: um salão irregular com um bloco de rocha no meio, um patamar a 2 m ao nordeste, com rampa, e ao sul uma gruta a que só se
// chega por uma passagem apertada
function cave() {
  const north = [[0, 1050], [300, 1000], [450, 700], [800, 420], [1250, 330], [1600, 480], [1850, 380], [2300, 250], [2750, 350], [2980, 700], [2900, 1150], [3200, 1250]];
  const south = [[3200, 1600], [2850, 1650], [2500, 1820], [2100, 1680], [1750, 1780], [1400, 1600], [1250, 1670]];
  const west = [[1150, 1710], [1000, 1780], [600, 1700], [350, 1450], [0, 1400]];
  const block1 = [[1480, 900], [1780, 800], [2000, 1020], [1880, 1290], [1560, 1260]];
  const shelf = [[2060, 320], [2300, 250], [2750, 350], [2980, 700], [2700, 780], [2300, 700], [2100, 560]];
  const grotto = [[1160, 1980], [1060, 1930], [700, 2000], [560, 2250], [850, 2440], [1400, 2500], [1950, 2400], [2040, 2160], [1650, 2040], [1270, 1990]];
  const chain = (points) => points.slice(1).map((p, i) => ({ de: points[i], ate: p, espessura: 30, tapa: true }));
  const pass = [[1250, 1670], [1290, 1830], [1270, 1990], [1160, 1980], [1180, 1840], [1150, 1710]];
  const walls = [north, south, west, [...block1, block1[0]], grotto, pass.slice(0, 3), pass.slice(3)];
  const inside = (x, y, poly) => poly.reduce((hit, [ax, ay], i) => { const [bx, by] = poly[(i + 1) % poly.length]; return (ay > y) !== (by > y) && x < ((bx - ax) * (y - ay)) / (by - ay) + ax ? !hit : hit; }, false);
  const hall = [...north, ...south, ...west];
  const ramp = [[2300, 700], [2500, 740], [2420, 1160], [2220, 1120]];
  const trail = [[0, 1230], [700, 1150], [1200, 1450], [1700, 1480], [2200, 1420], [3200, 1430]];
  const upper = [[700, 1150], [1100, 700], [1700, 620], [2080, 800], [2200, 1420]];
  // no patamar, a altura é a partir dele
  const stones = [low([2180, 480], [2240, 600], 50), low([2640, 700], [2780, 680], 50)].map((w) => ({ ...w, topo: 300 }));
  const spikes = woods({ width: 3200, height: 2600, seed: 15, radii: [22, 50], gap: () => 190, topo: [90, 260], free: (x, y, r) => (inside(x, y, hall) || inside(x, y, grotto)) && !inside(x, y, block1) && walls.every((w) => away(x, y, w) > r + 90) && stones.every((w) => away(x, y, [w.de, w.ate]) > r + 110) && away(x, y, [...ramp, ramp[0]]) > r + 70 && !inside(x, y, ramp) && away(x, y, trail) > r + 70 && away(x, y, upper) > r + 70 && !(inside(x, y, shelf) && away(x, y, [[2400, 560], [2700, 560]]) < r + 90) && away(x, y, [...shelf, shelf[0]]) > r + 30 }).map((t) => (inside(t.x, t.y, shelf) ? { ...t, topo: t.topo + 200 } : t));
  return {
    nome: 'Caverna', largura: 3200, altura: 2600,
    regioes: [
      rock(3200, 2600),
      floor(hall, { altura: 0, teto: 560 }), floor(block1, { altura: ROCK }), floor(pass, { altura: 0, teto: 220 }), floor(grotto, { altura: 0, teto: 320 }),
      // a rocha do teto desce em dois lugares e sobe num terceiro, longe das paredes: dá para contornar
      roof(blob(900, 1200, 220, 170, 21), 400), roof(blob(2450, 1480, 200, 90, 22), 440), roof(blob(1300, 620, 230, 120, 23), 680),
      floor(shelf, { altura: 200 }), floor(ramp, { rampa: { de: [2320, 1140, 0], ate: [2400, 720, 200] } }),
      rough(blob(900, 1500, 190, 120, 3)), rough(blob(1300, 560, 170, 110, 5)), rough(blob(2650, 1450, 180, 110, 9)), rough(blob(1450, 2280, 210, 110, 12)),
    ],
    muros: [...walls.flatMap(chain), ...trunks(spikes), ...stones],
    beiras: [],
  };
}

export const DUNGEON = {
  cripta: crypt(),
  'celas-da-prisao': prison(),
  'templo-subterraneo': temple(),
  esgoto: sewer(),
  caverna: cave(),
};
