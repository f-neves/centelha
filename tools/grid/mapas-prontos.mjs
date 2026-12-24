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
