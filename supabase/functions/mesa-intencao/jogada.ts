// A intenção de um jogador (ADR 0018, item 11), sem HTTP.
//
//  * O papel (`jogador:N`) e a chave do combate vêm do BANCO, pela conta do JWT. Nada
//    do pedido diz quem ele é.
//  * A intenção chega nos números de peça da audiência dele, e só o motor os leva aos
//    de verdade (`intencao_jogador_vista`).
//  * A vista que vai com ela é a do BANCO. É por ela que o motor sabe se o combate esconde o chão, e o que o grupo viu.
//  * O jogador recebe só o `jogador` da resposta do motor: `{"ok":true}`, ou a recusa e
//    a frase. Os eventos, o hash, o `seq` e o instantâneo ficam aqui; o que mudou para
//    ele chega pelo lote, no canal.
//  * Falha do servidor é sempre `erro_do_servidor`, sem dizer qual. O log leva o código.

import { deBase64 } from "./motor.ts";
import { CAIDO_DESLIGADO, caidoDesligado, type Deps, erro, estadoDemais, EVENTOS_DEMAIS, insistir, passouDoTeto, prepararGravacao, refazer } from "./nucleo.ts";
import { vistaRefeita } from "./projecao.ts";
import type { Carga, Resposta, RespostaMotorJogador } from "./tipos.ts";

const FEITO: Resposta = { status: 200, corpo: { ok: true } };
/** A mesma recusa do Mestre, com outra frase: esta não fala de peças, que o jogador pode não ver. */
export const JOGADA_GRANDE = { recusa: EVENTOS_DEMAIS.recusa, frase: "Esta jogada não coube numa gravação só. Fale com o Mestre." };

function falha(codigo: string): Resposta {
  console.error(`mesa-intencao: jogada ${codigo}`);
  return erro(500, "erro_do_servidor");
}

/** A intenção (o texto JSON, byte a byte como chegou) de um jogador da mesa do combate. */
export async function jogada(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; texto: string },
): Promise<Resposta> {
  // A volta do conflito é o mesmo pedido: só a primeira vez conta no limite.
  return await insistir(deps, (vez) => tentar(deps, usuario, p, vez === 0));
}

async function tentar(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; texto: string },
  conta: boolean,
): Promise<Resposta | "conflito"> {
  const { banco } = deps;
  const carga = await banco.carregarJogador(p.combate, usuario, p.id, conta);
  if (carga === null) return erro(404, "combate_inexistente");
  if ("limite" in carga) return erro(429, "muitos_pedidos");
  if ("feita" in carga) return FEITO;
  const demais = estadoDemais(carga, deps.config);
  if (demais !== null) return falha(demais);
  if (await caidoDesligado(deps, p.combate, p.texto, (peca) => caidaNaVista(carga, peca), carga)) {
    return { status: 200, corpo: CAIDO_DESLIGADO };
  }

  let resposta = chamar(deps, carga, carga.instantaneo, p.texto);
  // O instantâneo gravado não serve: o estado se refaz pelos eventos, como no caminho do Mestre.
  if ("recusa" in resposta && resposta.recusa === "instantaneo_invalido") {
    const refeito = await refazer(deps, p.combate, carga);
    if ("status" in refeito) return falha(String((refeito.corpo as { erro?: unknown }).erro));
    resposta = chamar(deps, carga, refeito.instantaneo, p.texto);
  }

  if ("erro" in resposta) return falha(resposta.erro);
  if ("recusa" in resposta) {
    const { jogador } = resposta;
    // A falha que é do servidor o motor já marca no `jogador`; o motivo de verdade está fora dele.
    if (jogador === undefined || !("recusa" in jogador) || jogador.recusa === "erro_do_servidor") {
      return falha(resposta.recusa);
    }
    // O banco lê se a jogada já foi feita antes de ler o estado. Se a repetição dela gravou entre as duas leituras,
    // o motor recusou por causa da própria jogada, que foi aceita.
    const agora = await banco.carregarJogador(p.combate, usuario, p.id, false);
    if (agora !== null && "feita" in agora) return FEITO;
    return { status: 200, corpo: { recusa: jogador.recusa, frase: jogador.frase } };
  }

  const gravacao = prepararGravacao(deps, carga, resposta);
  if (typeof gravacao === "string") return falha(gravacao);
  try {
    const anexo = await banco.anexarDoJogador({ ...gravacao, combate: p.combate, usuario, intencao: p.id });
    return anexo.ok ? FEITO : "conflito";
  } catch (e) {
    if (passouDoTeto(e)) return { status: 200, corpo: JOGADA_GRANDE };
    throw e;
  }
}

/**
 * A peça é dele e está caída, pelo que ele mesmo vê. A de outro nunca conta, nem a que o grupo não vê: a demora contaria que ela
 * está caída. Sem a vista guardada, fica na dúvida, igual para qualquer número.
 */
function caidaNaVista(carga: Carga, peca: unknown): boolean {
  let pecas: { peca: number; dono?: number; de_pe: boolean }[] | undefined;
  try {
    pecas = JSON.parse(carga.vista ?? "").pecas;
  } catch { /* a vista se perdeu */ }
  if (!Array.isArray(pecas)) return true;
  return pecas.some((p) => p.peca === peca && `jogador:${p.dono}` === carga.papel && !p.de_pe);
}

function chamar(deps: Deps, carga: Carga, instantaneo: string, texto: string): RespostaMotorJogador {
  const estado = deBase64(instantaneo);
  const pedir = (vista: string): RespostaMotorJogador =>
    JSON.parse(deps.motor.intencao_jogador_vista(estado, carga.mapa, carga.papel, texto, carga.chave ?? "", vista));
  const resposta = pedir(carga.vista ?? "");
  return "recusa" in resposta && resposta.recusa === "vista_invalida" ? pedir(vistaRefeita(carga.vista)) : resposta;
}
