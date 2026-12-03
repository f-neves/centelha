// character-write.mjs · a ficha gravada na `personagens` e lida de volta, pelo
// site atual (src/pages/ficha.astro), na referência de paridade.
//
// Usado por gen-references.mjs. Para cada ficha do lote de fichas:
//
//   ficha      o que a tela guarda (e manda ao banco): a ficha na forma gravada
//              (`fichaParaGravar`), depois do `JSON.stringify` e do `JSON.parse`
//              do `localStorage`
//   nome       o `nome` da linha: `((ficha.nome ?? ficha.id?.nome) || '').trim() || 'Personagem'`
//   conceito   o `conceito` da linha
//   novo       o corpo do `insert` (`salvarFicha`, mesa nenhuma), como o
//              `JSON.stringify` do `supabase-js` o escreve
//   mesa       o corpo do `insert` do "Enviar p/ mesa" (as 12 primeiras fichas)
//   atualizar  o corpo do `update` (as 12 primeiras fichas)
//   leitura    a ficha aberta de volta (`fichaParaLeitura` da ficha que veio do banco)
//
// `nome`, `conceito` e os três corpos moram no script de `ficha.astro`, que não
// roda daqui: o gerador escreve as mesmas linhas e CONFERE que o texto delas
// está no arquivo da fonte (se mudarem, o gerador para).

import fs from 'node:fs';

export const WRITE_USER = '00000000-0000-4000-8000-000000000001';
export const WRITE_TABLE = '00000000-0000-4000-8000-0000000000aa';
export const WRITE_TIME = '2026-12-03T12:00:00.000Z';

const TEXTOS = [
  "const nome = ((ficha.nome ?? ficha.id?.nome) || '').trim() || 'Personagem';",
  "const conceito = ((ficha.conceito ?? ficha.id?.conceito) || '').trim();",
  ".insert({ dono_id: user.id, mesa_id: null, nome, conceito, ficha })",
  ".insert({ dono_id: user.id, mesa_id: mesaId, nome, conceito, ficha })",
  ".update({ nome, conceito, ficha, atualizado_em: new Date().toISOString() })",
];

export function loadWriteGuards(file) {
  const text = fs.readFileSync(file, 'utf8');
  for (const t of TEXTOS) {
    if (!text.includes(t)) throw new Error(`o trecho do ficha.astro mudou: ${t}`);
  }
}

export function buildCharacterWriteCases({ sheets, formato }) {
  const cases = [];
  sheets.forEach((s, i) => {
    const gravada = formato.fichaParaGravar(structuredClone(s.ficha));
    // a tela guarda o JSON e o `lerFichaLocal` o lê de volta
    const ficha = JSON.parse(JSON.stringify(gravada));
    const nome = ((ficha.nome ?? ficha.id?.nome) || '').trim() || 'Personagem';
    const conceito = ((ficha.conceito ?? ficha.id?.conceito) || '').trim();
    const c = {
      id: s.id, ficha, nome, conceito,
      novo: JSON.stringify({ dono_id: WRITE_USER, mesa_id: null, nome, conceito, ficha }),
      leitura: formato.fichaParaLeitura(JSON.parse(JSON.stringify(ficha))),
    };
    if (i < 12) {
      c.mesa = JSON.stringify({ dono_id: WRITE_USER, mesa_id: WRITE_TABLE, nome, conceito, ficha });
      c.atualizar = JSON.stringify({ nome, conceito, ficha, atualizado_em: WRITE_TIME });
    }
    cases.push(c);
  });
  return cases;
}
