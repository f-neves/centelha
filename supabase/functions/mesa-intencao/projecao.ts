// A projeção para os jogadores (ADR 0018): depois de cada intenção do Mestre, a
// chamada `filtrar` do motor dá o lote, a vista nova e o hash dela. O que sai
// daqui vai ao banco junto com os eventos (`grid_anexar_com_vista`), na mesma
// transação.
//
//  * A vista anterior vem do BANCO (`carga.vista`), nunca do pedido: quem a
//    forjasse sondaria os números das peças do Mestre.
//  * O lote e a vista são guardados como o motor os escreveu, byte a byte
//    (`separarFiltro` corta o texto da resposta, não a reescreve): o navegador
//    do jogador passa a cadeia ao `aplicar_lote` sem tocar.
//  * A chave do combate só entra na chamada ao motor. Nenhum erro, log ou
//    resposta a leva, e o log diz só o código do erro do motor.

import { deBase64 } from "./motor.ts";
import type { Carga, Evento, Motor } from "./tipos.ts";

/** O que vai para `grid_anexar_com_vista`: os três nulos quando não há lote. */
export interface Projecao {
  lote: string | null;
  vista: string | null;
  hashVisao: string | null;
}

/** O motor recusou a projeção (um erro que não é a vista anterior ilegível), ou a resposta veio torta. */
export class ErroProjecao extends Error {
  constructor(public codigo: string) {
    super(codigo);
    this.name = "ErroProjecao";
  }
}

/** O índice logo depois do valor JSON que começa em `i` (cadeia, objeto, lista ou literal). */
function fimDoValor(t: string, i: number): number {
  const c = t[i];
  if (c === '"') {
    for (let k = i + 1; k < t.length; k++) {
      if (t[k] === "\\") k++;
      else if (t[k] === '"') return k + 1;
    }
    throw new ErroProjecao("resposta_torta");
  }
  if (c === "{" || c === "[") {
    let fundo = 0;
    for (let k = i; k < t.length; k++) {
      const x = t[k];
      if (x === '"') k = fimDoValor(t, k) - 1;
      else if (x === "{" || x === "[") fundo++;
      else if (x === "}" || x === "]") {
        fundo--;
        if (fundo === 0) return k + 1;
      }
    }
    throw new ErroProjecao("resposta_torta");
  }
  let k = i;
  while (k < t.length && t[k] !== "," && t[k] !== "}" && t[k] !== "]") k++;
  return k;
}

/**
 * Corta a resposta `{"lote":L,"vista":V,"hash_visao":"H"}` do motor nos textos de L, V e H,
 * sem reescrever nada. `lote` é `null` quando o motor não tem o que mandar (e então a vista
 * guardada fica como está: não se lê a vista nova). Outra forma de resposta é `ErroProjecao`.
 */
export function separarFiltro(texto: string): Projecao {
  if (texto.startsWith('{"lote":null,')) return { lote: null, vista: null, hashVisao: null };
  const a = '{"lote":'.length;
  if (!texto.startsWith('{"lote":')) throw new ErroProjecao("resposta_torta");
  const fimLote = fimDoValor(texto, a);
  const meio = ',"vista":';
  if (!texto.startsWith(meio, fimLote)) throw new ErroProjecao("resposta_torta");
  const iniVista = fimLote + meio.length;
  const fimVista = fimDoValor(texto, iniVista);
  const cauda = texto.slice(fimVista);
  const m = /^,"hash_visao":"([0-9a-f]{16})"\}$/.exec(cauda);
  if (m === null) throw new ErroProjecao("resposta_torta");
  return {
    lote: texto.slice(a, fimLote),
    vista: texto.slice(iniVista, fimVista),
    hashVisao: m[1],
  };
}

/**
 * Projeta os eventos de uma intenção para os jogadores, sobre o instantâneo depois deles (em base64).
 * `vista_invalida` (a vista guardada que o motor não lê): refaz sem memória, com `""` (ADR 0018, item 3).
 */
export function projetar(
  motor: Motor,
  carga: Carga,
  mapa: string,
  instantaneoBase64: string,
  eventos: Evento[],
): Projecao {
  if (carga.chave === null || !/^[0-9a-f]{32}$/.test(carga.chave)) throw new ErroProjecao("sem_chave");
  const instantaneo = deBase64(instantaneoBase64);
  const lista = "[" + eventos.map((e) => JSON.stringify(e)).join(",") + "]";
  const chamar = (anterior: string) =>
    motor.filtrar(anterior, instantaneo, mapa, "jogadores", lista, carga.chave as string);
  let texto = chamar(carga.vista ?? "");
  if (texto.startsWith('{"erro":"vista_invalida"')) {
    console.error("mesa-intencao: vista_guardada_refeita");
    texto = chamar("");
  }
  if (texto.startsWith('{"erro":')) {
    let codigo = "erro_do_motor";
    try {
      codigo = String(JSON.parse(texto).erro);
    } catch { /* o texto do erro não era JSON */ }
    throw new ErroProjecao(codigo);
  }
  return separarFiltro(texto);
}
