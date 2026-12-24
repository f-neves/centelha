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
/** A intenção do Mestre sobre uma porta secreta (a 2 é a das fixtures): `abrir` e `fechar` só a revelam à vista de um aliado. */
export function mexerNaSecreta(acao, muro = 2) {
  return JSON.stringify({ v: 1, tipo: "porta", peca: null, muro, acao });
}
/** As pontas dela, como aparecem num mapa ou numa vista: antes de revelar, o jogador não pode recebê-las. */
export const PONTAS_DA_SECRETA = ["[500,500],[500,600]", '"ate":[500,600]'];

/**
 * O mapa das fixtures com um quarto fechado de muros no canto, longe do grupo, e uma segunda secreta dentro dele, que
 * nenhuma peça da partida vê; e, embaixo da peça do jogador, um corredor com uma porta comum fechada atrás da quina
 * (`portaDoCanto`), que o grupo só vê de dentro dele. No mapa das fixtures as portas ficam à vista do grupo. Os muros
 * entram no fim da lista: os números dos outros não mudam.
 */
export function mapaComQuarto(texto) {
  const mapa = JSON.parse(texto);
  const muro = (de, ate) => ({ de, ate, espessura: 10, tapa: true });
  mapa.muros.push(
    muro([700, 700], [950, 700]), muro([950, 700], [950, 950]), muro([950, 950], [700, 950]), muro([700, 950], [700, 700]),
    muro([825, 700], [825, 780]), muro([825, 860], [825, 950]),
  );
  const secretaLonge = mapa.muros.push({ de: [825, 780], ate: [825, 860], espessura: 10, tipo: "porta", estado: "fechada", secreta: true, quem_abre: "todos" }) - 1;
  mapa.muros.push(muro([160, 920], [160, 820]), muro([160, 820], [300, 820]), muro([300, 820], [300, 1000]), muro([160, 900], [200, 900]), muro([280, 900], [300, 900]));
  const portaDoCanto = mapa.muros.push({ de: [200, 900], ate: [280, 900], espessura: 10, tipo: "porta", estado: "fechada", secreta: false, quem_abre: "todos" }) - 1;
  return { texto: JSON.stringify(mapa), secretaLonge, portaDoCanto };
}
/** As pontas da secreta do quarto, que a prova nunca revela. */
export const PONTAS_DA_LONGE = ["[825,780],[825,860]", '"ate":[825,860]'];

/** A peça que a prova dá ao jogador, longe das outras, com o N que o banco deu a ele. */
export function porPecaDoJogador(pastaFixtures, n) {
  const { corpo } = JSON.parse(lerPasso(pastaFixtures, "42-por-a-peca-6.json").texto);
  return JSON.stringify({ v: 1, tipo: "por", peca: 60, corpo: { ...corpo, pos: [100, 900], dono: n } });
}

/** A entrada da peça de `porPecaDoJogador` na luta, sozinha: no Tick de agora. Sem ela a ordem é recusada. */
export const INICIATIVA_DO_JOGADOR = JSON.stringify({ v: 1, tipo: "iniciativa", rolagens: [{ peca: 60, iniciativa: 12, d6: 3 }] });
/** A ordem do jogador que leva a peça de `porPecaDoJogador` pelo corredor até a `portaDoCanto`, num Tick só. */
export function textoOrdemAPorta(peca) {
  return JSON.stringify({ v: 1, tipo: "ordem", peca, ordem: { tipo: "caminho", pontos: [[100, 960], [240, 960], [240, 850]], passo: 250, salto: false } });
}
/** Onde ela para: encostada na porta (a face em y = 905, o raio de 25). */
export const NA_PORTA_DO_CANTO = [240, 930];

/**
 * Uma peça do Mestre à vista do grupo, com um corpo que nenhuma outra da prova tem: a vista do jogador só pode dizer o
 * raio. O resto, com o bestiário público, diria qual é a criatura.
 */
export const CORPO_DO_MESTRE = {
  pos: [250, 250], raio: 31, direcao: [1, 0], de_pe: true, lado: 1, fah: 17, alcance: 143, altura: 237, apoio: "quadrupede", dono: "mestre",
  passos: { batalha: 211, arranque: 613, corrida: 907 }, chaves: { iniciativa: 0, raciocinio: 1, prontidao: 5, destreza: 6, d6: 0 },
};
/** O que, desse corpo, não pode aparecer em nada do que o jogador recebe (sem as barras do texto dentro de texto). */
export const CORPO_ESCONDIDO = ['"altura":237', '"apoio":"quadrupede"', '"alcance":143', '"fah":17', '"batalha":211', '"arranque":613', '"corrida":907'];

/** Três declarações de ação do cenário das fixtures, na peça `peca`: ao jogador, a função recusa todas. */
export function declaracoes(pastaFixtures, peca) {
  return ["51-declarar-pela-peca-1.json", "54-desistir-pela-peca-2.json", "58-fora-de-hora-pela-peca-1.json"]
    .map((arquivo) => JSON.stringify({ ...JSON.parse(lerPasso(pastaFixtures, arquivo).texto), peca }));
}

/** O texto da intenção `virar` (a do jogador leva o número da peça na vista dele). */
export function textoVirar(peca, direcao) {
  return JSON.stringify({ v: 1, tipo: "virar", peca, direcao });
}

/**
 * O passo com as peças de jogador no nome do jogador `n`: as fixtures as dão aos jogadores 7 e 8, que a mesa da prova
 * não tem, e o banco recusa a peça de quem não é da mesa.
 */
export function comDono(texto, n) {
  const i = JSON.parse(texto);
  return i.tipo === "por" && typeof i.corpo.dono === "number" ? JSON.stringify({ ...i, corpo: { ...i.corpo, dono: n } }) : texto;
}

export function lerPasso(pastaFixtures, arquivo) {
  const d = JSON.parse(readFileSync(`${pastaFixtures}/cenario/${arquivo}`, "utf8"));
  return { texto: JSON.stringify(d.intencao), papel: d.papel, resposta: d.resposta };
}
