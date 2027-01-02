// Os primeiros mapas prontos da mesa: salas, um corredor, um campo e uma ponte.
import { THICK, rect, floor, roofed, rough, low, pillar, wall, corner, door, hidden, pane, thing } from './formas.mjs';

export const SIMPLE = {
  // uma sala fechada no meio do pátio: uma porta, duas janelas e uma mesa virada como cobertura
  'sala-com-porta': {
    nome: 'Sala com porta', largura: 1400, altura: 1000,
    regioes: [floor(rect(0, 0, 1400, 1000)), roofed(500, 200, 1200, 800, 280), rough(rect(100, 700, 250, 200))],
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
    regioes: [floor(rect(0, 0, 1500, 1100), { teto: 300 }), rough(rect(1100, 50, 300, 200))],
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
  // um prédio com a rua em volta: o salão, com um palco de meio metro, e o depósito nos fundos. O balcão é mureta, e o que se
  // vira, se empurra ou se quebra é objeto do motor (versão 6)
  taverna: {
    nome: 'Taverna', largura: 1600, altura: 1300,
    regioes: [
      floor(rect(0, 0, 1600, 1300)),
      // o salão e o depósito
      roofed(200, 200, 1050, 1100, 350), roofed(1050, 200, 1400, 1100, 260),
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
    ],
    beiras: [],
    objetos: [
      // a mesa de carvalho e as duas comuns, com as cadeiras
      thing('mesa-de-carvalho', 560, 700), thing('cadeira', 510, 610), thing('cadeira', 610, 610), thing('cadeira', 510, 790), thing('cadeira', 610, 790),
      thing('mesa', 410, 950), thing('cadeira', 370, 870), thing('cadeira', 450, 870), thing('cadeira', 410, 1030),
      thing('mesa', 820, 900, true), thing('cadeira', 740, 870), thing('cadeira', 740, 940), thing('cadeira', 900, 900),
      // a cadeira de quem toca, no palco
      thing('cadeira', 270, 270),
      // atrás do balcão
      thing('barril', 1000, 250), thing('barril', 1000, 320), thing('estante', 1015, 430, true),
      // o depósito
      thing('caixote', 1180, 260), thing('caixote', 1270, 260), thing('caixote', 1225, 325), thing('barril', 1350, 1050), thing('barril', 1230, 990),
      thing('estante', 1085, 500, true), thing('bau-com-ferragens', 1120, 1050),
    ],
  },
  // um fosso de 3 m de ponta a ponta e a casa da guarda do outro lado da ponte; sem beira, para se poder saltar: a altura já não
  // deixa descer andando. O chão tem uma altura só em cada ponto, e a ponte corta o fosso em dois: por baixo dela não se passa, e
  // cada metade tem a sua rampa
  'ponte-sobre-o-fosso': {
    nome: 'Ponte sobre o fosso', largura: 2000, altura: 1400,
    regioes: [
      floor(rect(0, 0, 2000, 1400)),
      roofed(1450, 450, 1850, 950, 260),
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
      // alto, para quem está na galeria
      roofed(200, 200, 1800, 1200, 600),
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
