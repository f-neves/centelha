// A peça na parede e no teto nas duas telas do combate (ADR 0024): o nome diz a altura, e o clique a acha onde ela aparece.

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';

const q = JSON.stringify;
/** Uma sala de 10 por 8 m, com teto de 3 m. O muro do fundo não tem topo. */
export const HOLDS_MAP = q({
  version: 7, nome: 'Sala com teto', fonte: 'Centelha', licenca: 'x', largura: 1000, altura: 800,
  regioes: [{ tipo: 'piso', pontos: [[0, 0], [1000, 0], [1000, 800], [0, 800]], teto: 300 }],
  beiras: [],
  muros: [
    { de: [100, 100], ate: [900, 100], espessura: 20, tapa: true },
    { de: [600, 100], ate: [600, 400], espessura: 20, tapa: true, topo: 220 },
  ],
});
/** Os eventos de uma pessoa embaixo (1), uma criatura em cada muro (2 e 3) e uma no teto (4). `body` é o corpo de uma peça das fixtures. */
export const holdsEvents = (body) => {
  const events = [];
  const add = (e) => events.push({ v: 1, seq: events.length + 1, ...e });
  const escalada = { batalha: 200, arranque: 0, corrida: 0, teto: true };
  add({ tipo: 'colocada', peca: 1, corpo: { ...body, pos: [400, 430], lado: 0, dono: 7 } });
  [
    [[250, 600], [300, 170], { em: 'parede', muro: 0, lado: 'direita', s: 200, z: 170, direcao: [0, 1] }],
    [[800, 600], [670, 300], { em: 'parede', muro: 1, lado: 'esquerda', s: 200, z: 120, direcao: [1, 1] }],
    [[400, 600], [400, 430], { em: 'teto', z: 300 }],
  ].forEach(([pos, destino, apoio], i) => {
    add({ tipo: 'colocada', peca: i + 2, corpo: { ...body, pos, raio: 60, lado: 1, dono: 'mestre', altura: 40, escalada } });
    add({ tipo: 'reposicionada', peca: i + 2, destino, apoio });
  });
  return q(events);
};

const shot = async (page, name) => {
  if (process.env.FOTOS) writeFileSync(join(process.env.FOTOS, `apoios-${name}.png`), Buffer.from((await page.send('Page.captureScreenshot', { format: 'png' })).data, 'base64'));
};
const NAMES = "[...document.querySelectorAll('.grid-nome')].filter((e) => !e.hidden).map((e) => e.dataset.nome)";

/** Os nomes à vista dizem `heights`, e o clique no corpo de cada uma das peças `ids` a escolhe. */
export async function checkHolds({ page, kit, heights, ids, screen, problem }) {
  await kit.show(page);
  for (let i = 0; i < 3; i += 1) await kit.frame(page);
  const names = await page.eval(NAMES);
  for (const h of heights) if (!names.some((n) => n.endsWith(` · ${h}`))) problem(`nenhum nome diz ${q(h)}: ${q(names)}`);
  await shot(page, screen);
  for (const id of ids) await kit.choose(page, id);
  return `${ids.length} escolhidas onde aparecem`;
}
