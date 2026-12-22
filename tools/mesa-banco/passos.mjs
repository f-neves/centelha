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

/** A intenção do Mestre que revela a porta secreta do mapa das fixtures. */
export const REVELAR = mexerNaSecreta("revelar");
/** A intenção do Mestre sobre a porta secreta: `abrir` e `fechar` não a revelam. */
export function mexerNaSecreta(acao) {
  return JSON.stringify({ v: 1, tipo: "porta", peca: null, muro: 2, acao });
}
/** As pontas dela, como aparecem num mapa ou numa vista: antes de revelar, o jogador não pode recebê-las. */
export const PONTAS_DA_SECRETA = ["[500,500],[500,600]", '"ate":[500,600]'];

/** A peça que a prova dá ao jogador, longe das outras, com o N que o banco deu a ele. */
export function porPecaDoJogador(pastaFixtures, n) {
  const { corpo } = JSON.parse(lerPasso(pastaFixtures, "42-por-a-peca-6.json").texto);
  return JSON.stringify({ v: 1, tipo: "por", peca: 60, corpo: { ...corpo, pos: [100, 900], dono: n } });
}

/** O texto da intenção `virar` (a do jogador leva o número da peça na vista dele). */
export function textoVirar(peca, direcao) {
  return JSON.stringify({ v: 1, tipo: "virar", peca, direcao });
}

export function lerPasso(pastaFixtures, arquivo) {
  const d = JSON.parse(readFileSync(`${pastaFixtures}/cenario/${arquivo}`, "utf8"));
  return { texto: JSON.stringify(d.intencao), papel: d.papel, resposta: d.resposta };
}
