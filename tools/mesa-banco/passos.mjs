// Os passos da partida das fixtures da mesa que são do Mestre (sem os de
// jogador), na ordem em que a prova real e o teste da função os rodam. Cada um
// é a intenção do `cenario/` das fixtures, e o mesmo arquivo serve aos dois.

import { readFileSync } from "node:fs";

/**
 * Os passos: a intenção do `cenario/` das fixtures (`arquivo`) ou o desfazer do
 * último evento gravado (`desfazer_ultimo`: o `seq` é o da resposta do passo de
 * antes, que sem os passos de jogador não é o 10 das fixtures).
 */
export const PASSOS_DO_MESTRE = [
  { nome: "abre a porta secreta", arquivo: "01-mestre-abre-a-secreta.json" },
  { nome: "põe a peça 1", arquivo: "02-por-a-peca-1.json" },
  { nome: "põe a peça 2", arquivo: "03-por-a-peca-2.json" },
  { nome: "põe a peça 3", arquivo: "04-por-a-peca-3.json" },
  { nome: "iniciativa", arquivo: "14-iniciativa.json" },
  { nome: "ordem do Mestre", arquivo: "16-ordem-do-mestre.json" },
  { nome: "fecha o Tick", arquivo: "17-fechar-o-tick.json" },
  { nome: "desfaz o fechamento", desfazer_ultimo: true },
  { nome: "fecha o Tick de novo", arquivo: "19-fechar-de-novo.json" },
];

/** O texto da intenção `desfazer` do evento `seq`. */
export function textoDesfazer(seq) {
  return JSON.stringify({ v: 1, tipo: "desfazer", evento: seq });
}

export function lerPasso(pastaFixtures, arquivo) {
  const d = JSON.parse(readFileSync(`${pastaFixtures}/cenario/${arquivo}`, "utf8"));
  return { texto: JSON.stringify(d.intencao), papel: d.papel, resposta: d.resposta };
}
