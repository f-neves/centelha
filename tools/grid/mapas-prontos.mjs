// Os mapas prontos da mesa (tarefa 145, F6c): cada um nasce da descrição curta abaixo e sai no formato que o motor lê
// (`Map::from_json`, versão 4), em crates/centelha-web/art/grid/mapas/. Para mudar um mapa, mude a descrição e rode
//
//   node tools/grid/mapas-prontos.mjs          grava
//   node tools/grid/mapas-prontos.mjs --confere  diz se os arquivos são os desta descrição
//
// Tudo em centímetros inteiros. O teste `ready_maps` do centelha-grid-view confere cada um no motor: as portas nas pontas dos
// muros, nenhuma fresta entre muros vizinhos e lugar para dez peças.

import { readFileSync, writeFileSync } from 'node:fs';

const DIR = new URL('../../crates/centelha-web/art/grid/mapas/', import.meta.url);
/** A espessura de todo muro, e a de toda abertura: o muro é tão grosso quanto a porta. */
const THICK = 20;

const rect = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const floor = (points, more = {}) => ({ tipo: 'piso', pontos: points, ...more });
const rough = (points) => ({ tipo: 'terreno-dificil', pontos: points });
/** Uma cobertura baixa: dá para ver por cima de pé, e quem está atrás fica protegido. */
const low = (de, ate, espessura = 40) => ({ de, ate, espessura, tapa: true, topo: 100 });
/** Um pilar ou tronco, do chão ao teto. */
const pillar = (x, y, size = 60) => ({ de: [x - size / 2, y], ate: [x + size / 2, y], espessura: size, tapa: true });

/**
 * Um muro reto de `a` a `b` com as aberturas dadas (`em`: a distância do começo; `largura`; `tipo`; `secreta`). Os pedaços terminam no
 * mesmo ponto, no eixo: não sobra fresta.
 */
function wall(a, b, openings = []) {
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
const corner = (walls) => walls.map((w, i) => ({ ...w, de: i ? w.de : [w.de[0] + Math.sign(w.de[0] - w.ate[0]) * (THICK / 2), w.de[1]], ate: i < walls.length - 1 ? w.ate : [w.ate[0] + Math.sign(w.ate[0] - w.de[0]) * (THICK / 2), w.ate[1]] }));

const door = (em) => ({ em, largura: 100, tipo: 'porta' });
/** Uma porta que os jogadores veem como muro até o Mestre a revelar. */
const hidden = (em) => ({ ...door(em), secreta: true });
const pane = (em, largura = 100) => ({ em, largura, tipo: 'janela' });

const MAPS = {
  // uma sala fechada no meio do pátio: uma porta, duas janelas e uma mesa virada como cobertura
  'sala-com-porta': {
    nome: 'Sala com porta', largura: 1400, altura: 1000,
    regioes: [floor(rect(0, 0, 1400, 1000)), rough(rect(100, 700, 250, 200))],
    muros: [
      ...corner(wall([500, 200], [1200, 200], [pane(300)])),
      ...wall([1200, 200], [1200, 800]),
      ...corner(wall([1200, 800], [500, 800], [pane(300)])),
      ...wall([500, 800], [500, 200], [door(250)]),
      low([850, 420], [850, 580]),
    ],
    beiras: [],
  },
  // um corredor de ponta a ponta, com uma sala de cada lado; a de cima tem uma saída secreta na outra ponta do corredor, por
  // onde se chega pelas costas de quem cuida da porta
  'corredor-com-duas-salas': {
    nome: 'Corredor com duas salas', largura: 1500, altura: 1100,
    regioes: [floor(rect(0, 0, 1500, 1100)), rough(rect(1100, 50, 300, 200))],
    muros: [
      ...wall([0, 450], [1500, 450], [door(400), hidden(1200)]),
      ...wall([0, 650], [1500, 650], [door(1000)]),
      pillar(750, 220),
      low([400, 860], [600, 860]),
    ],
    beiras: [],
  },
  // o campo: uma elevação de 1 m com rampa, muretas, troncos e um trecho de mato
  'terreno-aberto': {
    nome: 'Terreno aberto com cobertura', largura: 2000, altura: 1500,
    regioes: [
      floor(rect(0, 0, 2000, 1500)),
      floor(rect(1100, 400, 200, 200), { rampa: { de: [1100, 500, 0], ate: [1300, 500, 100] } }),
      floor(rect(1300, 200, 600, 600), { altura: 100 }),
      rough([[250, 950], [650, 900], [700, 1250], [300, 1300]]),
    ],
    muros: [
      low([500, 400], [700, 400]),
      low([900, 850], [900, 1050]),
      low([1300, 1150], [1500, 1150]),
      pillar(350, 650), pillar(1050, 1250), pillar(1700, 1000), pillar(1650, 450),
    ],
    // a borda da elevação, menos na rampa
    beiras: [
      { de: [1300, 200], ate: [1300, 400] }, { de: [1300, 600], ate: [1300, 800] },
      { de: [1300, 200], ate: [1900, 200] }, { de: [1900, 200], ate: [1900, 800] }, { de: [1300, 800], ate: [1900, 800] },
    ],
  },
  // um prédio com a rua em volta: o salão, com um palco de meio metro, e o depósito nos fundos; o balcão e as mesas são muretas
  taverna: {
    nome: 'Taverna', largura: 1600, altura: 1300,
    regioes: [
      floor(rect(0, 0, 1600, 1300)),
      floor(rect(200, 200, 300, 300), { altura: 50 }),
      rough(rect(1130, 230, 220, 120)),
    ],
    muros: [
      ...corner(wall([200, 200], [1400, 200])),
      ...wall([1400, 200], [1400, 1100], [door(600)]),
      ...corner(wall([1400, 1100], [200, 1100], [pane(500), { ...door(700), largura: 200 }, pane(1000)])),
      ...wall([200, 1100], [200, 200], [pane(150), pane(350)]),
      ...wall([1050, 200], [1050, 1100], [door(600)]),
      low([850, 300], [850, 600]),
      low([500, 700], [620, 700], 80),
      low([350, 950], [470, 950], 80),
      low([820, 850], [820, 950], 80),
    ],
    beiras: [],
  },
  // um fosso de 3 m de ponta a ponta e a casa da guarda do outro lado da ponte; sem beira, para se poder saltar: a altura já não
  // deixa descer andando. O chão tem uma altura só em cada ponto, e a ponte corta o fosso em dois: por baixo dela não se passa, e
  // cada metade tem a sua rampa
  'ponte-sobre-o-fosso': {
    nome: 'Ponte sobre o fosso', largura: 2000, altura: 1400,
    regioes: [
      floor(rect(0, 0, 2000, 1400)),
      floor(rect(800, 0, 400, 1400), { altura: -300 }),
      floor(rect(200, 1100, 600, 200), { rampa: { de: [200, 1200, 0], ate: [800, 1200, -300] } }),
      floor(rect(1200, 100, 600, 200), { rampa: { de: [1200, 200, -300], ate: [1800, 200, 0] } }),
      // a ponte vem depois do fosso: onde os dois se cobrem, vale ela
      floor(rect(800, 600, 400, 200), { altura: 0 }),
      rough(rect(800, 850, 400, 200)),
    ],
    muros: [
      ...corner(wall([1450, 450], [1850, 450], [pane(150)])),
      ...wall([1850, 450], [1850, 950]),
      ...corner(wall([1850, 950], [1450, 950], [pane(150)])),
      ...wall([1450, 950], [1450, 450], [door(200)]),
      low([600, 450], [600, 600]),
      low([600, 800], [600, 950]),
      low([1300, 480], [1300, 580]),
      low([1300, 820], [1300, 920]),
      pillar(300, 300), pillar(150, 850), pillar(1600, 1200),
    ],
    beiras: [],
  },
  // um salão com uma galeria a 2,5 m e uma escada em cada ponta (a rampa com terreno difícil por cima); o peitoril tem uma falha
  // no meio, por onde se salta
  'salao-com-galeria': {
    nome: 'Salão com galeria', largura: 2000, altura: 1400,
    regioes: [
      floor(rect(0, 0, 2000, 1400)),
      floor(rect(200, 500, 150, 500), { rampa: { de: [275, 1000, 0], ate: [275, 500, 250] } }),
      floor(rect(1650, 500, 150, 500), { rampa: { de: [1725, 1000, 0], ate: [1725, 500, 250] } }),
      floor(rect(200, 200, 1600, 300), { altura: 250 }),
      rough(rect(200, 500, 150, 500)),
      rough(rect(1650, 500, 150, 500)),
    ],
    muros: [
      ...corner(wall([200, 200], [1800, 200])),
      ...wall([1800, 200], [1800, 1200]),
      ...corner(wall([1800, 1200], [200, 1200], [pane(300), { ...door(700), largura: 200 }, pane(1200)])),
      ...wall([200, 1200], [200, 200]),
      // o peitoril, 1 m acima da galeria
      { de: [350, 500], ate: [900, 500], espessura: THICK, tapa: true, topo: 350 },
      { de: [1100, 500], ate: [1650, 500], espessura: THICK, tapa: true, topo: 350 },
      pillar(700, 700), pillar(1300, 700),
      low([850, 950], [1150, 950], 80),
    ],
    beiras: [],
  },
};

let wrong = 0;
for (const [id, m] of Object.entries(MAPS)) {
  const { nome, ...rest } = m;
  const text = `${JSON.stringify({ version: 4, nome, fonte: 'Centelha', licenca: 'a definir pelo autor', ...rest })}\n`;
  const file = new URL(`${id}.json`, DIR);
  if (!process.argv.includes('--confere')) { writeFileSync(file, text); console.log(`gravei ${id}.json`); continue; }
  let now = null;
  try { now = readFileSync(file, 'utf8'); } catch { /* falta */ }
  if (now !== text) { wrong += 1; console.error(`${id}.json não é o da descrição: rode node tools/grid/mapas-prontos.mjs`); }
}
process.exitCode = wrong ? 1 : 0;
