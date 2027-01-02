// Os mapas prontos da mesa (tarefa 145, F6c): cada um nasce da descrição curta do grupo dele, em mapas/, e sai no formato que o motor lê
// (`Map::from_json`, versão 4, 6 no que tem objetos ou 7 no que tem teto), em crates/centelha-web/art/grid/mapas/. Para mudar um mapa, mude a descrição e rode
//
//   node tools/grid/mapas-prontos.mjs          grava
//   node tools/grid/mapas-prontos.mjs --confere  diz se os arquivos são os desta descrição
//
// Tudo em centímetros inteiros. O teste `ready_maps` do centelha-grid-view confere cada um no motor: as portas nas pontas dos
// muros, nenhuma fresta entre muros vizinhos e lugar para dez peças.

import { readFileSync, writeFileSync } from 'node:fs';
import { CITY } from './mapas/cidade.mjs';
import { DUNGEON } from './mapas/masmorra.mjs';
import { PLACES } from './mapas/lugares.mjs';
import { NATURE } from './mapas/natureza.mjs';
import { ROAD } from './mapas/estrada.mjs';
import { RUINS } from './mapas/ruinas.mjs';
import { SIMPLE } from './mapas/simples.mjs';

const DIR = new URL('../../crates/centelha-web/art/grid/mapas/', import.meta.url);
const MAPS = { ...SIMPLE, ...NATURE, ...CITY, ...DUNGEON, ...ROAD, ...RUINS, ...PLACES };

let wrong = 0;
for (const [id, m] of Object.entries(MAPS)) {
  const { nome, ...rest } = m;
  const version = rest.regioes.some((r) => 'teto' in r) ? 7 : rest.objetos ? 6 : 4;
  const text = `${JSON.stringify({ version, nome, fonte: 'Centelha', licenca: 'a definir pelo autor', ...rest })}\n`;
  const file = new URL(`${id}.json`, DIR);
  if (!process.argv.includes('--confere')) { writeFileSync(file, text); console.log(`gravei ${id}.json`); continue; }
  let now = null;
  try { now = readFileSync(file, 'utf8'); } catch { /* falta */ }
  if (now !== text) { wrong += 1; console.error(`${id}.json não é o da descrição: rode node tools/grid/mapas-prontos.mjs`); }
}
process.exitCode = wrong ? 1 : 0;
