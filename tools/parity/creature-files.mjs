// creature-files.mjs · o card completo de cada criatura, `dados/criatura/<id>.json`.
//
// Usado por gen-references.mjs. A fonte é a rota do site atual, `src/pages/dados/criatura/[id].json.ts`,
// EXECUTADA como está (o esbuild a empacota com o `monsters.json`, o `tecnicas.json`, as Habilidades e a
// `habilidadesDeTreino` do `besta-card.ts`): cada arquivo é o texto que o `GET` da rota devolve, o mesmo
// que o `astro build` grava em `dist/dados/criatura/`. A referência guarda, de cada criatura, o tamanho
// em bytes e o SHA-1 do texto, e o texto inteiro de três delas (uma com formas, uma com Técnicas, a
// primeira) para ver a diferença quando um SHA-1 não bate.
//
//   files    { id, bytes, sha1 } na ordem da rota (a do monsters.json)
//   samples  { id: texto }
//
// O texto da rota passa antes pela troca do nome de papel (ADR 0005) que o `sync-content` faz no `content/`.

import { createHash } from 'node:crypto';
import { neutralize } from '../site/bestiary-top.mjs';

export async function buildCreatureFiles(route, monsters) {
  const paths = route.getStaticPaths();
  if (!Array.isArray(paths) || paths.length !== monsters.length) {
    throw new Error(`a rota devolve ${paths?.length} caminhos, e o monsters.json tem ${monsters.length} criaturas`);
  }
  const withForms = monsters.find((m) => (m.formas || []).length)?.id;
  const withTechniques = monsters.find((m) => (m.tecnicas || []).length)?.id;
  const sample = new Set([monsters[0].id, withForms, withTechniques].filter(Boolean));
  const files = [];
  const samples = {};
  for (const p of paths) {
    const res = route.GET({ props: p.props });
    // o `content/` tem a troca do nome de papel das notas de revisão (ADR 0005), que a cópia faz; o texto da
    // fonte passa pela mesma troca (a lista de casos `neutralize-cases.txt` confere as duas)
    const text = neutralize(await res.text());
    files.push({ id: p.params.id, bytes: Buffer.byteLength(text, 'utf8'), sha1: createHash('sha1').update(text, 'utf8').digest('hex') });
    if (sample.has(p.params.id)) samples[p.params.id] = text;
  }
  return { files, samples };
}
