// A projeção para os jogadores (ADR 0018): depois de cada intenção do Mestre, a
// chamada `filtrar` do motor dá o lote, a vista nova e o hash dela. O que sai
// daqui vai ao banco junto com os eventos (`grid_anexar_com_mapa`), na mesma
// transação. O mapa dos jogadores (`mapa_jogadores`) e a primeira vista, a da
// abertura do combate, também saem daqui.
//
//  * A vista anterior vem do BANCO (`carga.vista`), nunca do pedido: quem a
//    forjasse sondaria os números das peças do Mestre.
//  * O lote e a vista são guardados como o motor os escreveu, byte a byte
//    (`separarFiltro` corta o texto da resposta, não a reescreve): o navegador
//    do jogador passa a cadeia ao `aplicar_lote` sem tocar.
//  * O chão visto (`chao`): a chave `MESA_CHAO` só decide como o combate NOVO nasce. Daí em
//    diante quem diz é a vista guardada ANTES da intenção (`chaoDaVista`), e a mesma
//    resposta vale para a vista e para o mapa: um combate nunca tem um com chão escondido
//    e o outro com ele inteiro.
//  * A chave do combate só entra na chamada ao motor. Nenhum erro, log ou
//    resposta a leva, e o log diz só o código do erro do motor.

import { deBase64 } from "./motor.ts";
import type { Carga, Evento, Motor } from "./tipos.ts";

/** O que vai para `grid_anexar_com_mapa`: os três nulos quando não há lote. */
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

/** No lugar da vista anterior, pede ao motor uma vista que guarda o chão que o grupo já viu. */
const COM_CHAO = "chao";

/**
 * O combate esconde o chão não visto? `perdida` é a vista guardada que nem se reconhece como vista: não dá para saber,
 * e o combate passa a escondê-lo, na vista e no mapa (`prepararGravacao` grava o mapa sem chão junto).
 */
export function chaoDaVista(vista: string | null): "com" | "sem" | "perdida" {
  if (vista === null) return "sem"; // o combate aberto antes de ele nascer com a vista, que nunca teve lote
  let j;
  try {
    j = JSON.parse(vista);
  } catch {
    return "perdida";
  }
  if (typeof j !== "object" || j === null || Array.isArray(j)) return "perdida";
  if (COM_CHAO in j) return "com";
  return Array.isArray(j.pecas) && Array.isArray(j.portas) && Array.isArray(j.marcas) ? "sem" : "perdida";
}

/**
 * O que vai ao motor no lugar da vista guardada que ele não leu (`vista_invalida`): refaz sem memória (ADR 0018, item 3),
 * com `""` só se ela era de um combate sem o chão visto. Na dúvida, esconde.
 */
export function vistaRefeita(vista: string | null): string {
  console.error("mesa-intencao: vista_guardada_refeita");
  return chaoDaVista(vista) === "sem" ? "" : COM_CHAO;
}

/**
 * Projeta os eventos de uma intenção para os jogadores, sobre o instantâneo depois deles (em base64).
 * A vista guardada que o motor não lê vai de novo pela [`vistaRefeita`].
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
  if (texto.startsWith('{"erro":"vista_invalida"')) texto = chamar(vistaRefeita(carga.vista));
  recusarErro(texto);
  return separarFiltro(texto);
}

/** O `{"erro":...}` do motor vira `ErroProjecao`, com o código. */
function recusarErro(texto: string): void {
  if (!texto.startsWith('{"erro":')) return;
  let codigo = "erro_do_motor";
  try {
    codigo = String(JSON.parse(texto).erro);
  } catch { /* o texto do erro não era JSON */ }
  throw new ErroProjecao(codigo);
}

/**
 * O mapa dos jogadores no estado do instantâneo (em base64), o texto do motor sem reescrever: as secretas não
 * reveladas são muro nele. Com `semChao`, vai sem chão, terreno, beira nem altura de muro: o que o grupo viu disso está
 * na vista. O mapa do combate nunca vai a um jogador.
 */
export function mapaDosJogadores(motor: Motor, mapa: string, instantaneoBase64: string, semChao: boolean): string {
  const instantaneo = deBase64(instantaneoBase64);
  const texto = semChao ? motor.mapa_jogadores_sem_chao(instantaneo, mapa) : motor.mapa_jogadores(instantaneo, mapa);
  recusarErro(texto);
  const a = '{"mapa":'.length;
  if (!texto.startsWith('{"mapa":{') || fimDoValor(texto, a) !== texto.length - 1 || !texto.endsWith("}")) {
    throw new ErroProjecao("resposta_torta");
  }
  return texto.slice(a, -1);
}

/**
 * Os eventos podem ter mudado o mapa dos jogadores? Só a secreta que se revela muda (na `porta`, na `porta_ajustada` e na `porta_golpeada`, com `revelou`, ou
 * nas `portas` do `tick` e do `completada`, com o terceiro campo verdadeiro), o desfazer, que pode escondê-la de novo, e o refazer, que a traz de volta. Quem decide se mudou mesmo é o banco, pelo texto.
 */
export function mexeNoMapa(eventos: Evento[]): boolean {
  return eventos.some((e) =>
    ((e.tipo === "porta" || e.tipo === "porta_ajustada" || e.tipo === "porta_golpeada") && e.revelou === true) || e.tipo === "desfeito" || e.tipo === "restaurado" ||
    ((e.tipo === "tick" || e.tipo === "completada") && Array.isArray(e.portas) && e.portas.some((p) => Array.isArray(p) && p[2] === true))
  );
}

/**
 * A vista do combate que acabou de nascer, antes de o banco sortear a chave: sem peça nenhuma, a chave (que só
 * troca os números delas) não entra na conta. Se um dia o combate nascer com peça, isto falha em vez de mostrar o
 * número verdadeiro dela. Com `chao`, a vista nasce guardando o chão que o grupo vê, e o combate é assim até o fim.
 */
export function primeiraVista(motor: Motor, mapa: string, instantaneoBase64: string, chao: boolean): { vista: string; hashVisao: string } {
  const texto = motor.vista(deBase64(instantaneoBase64), mapa, "jogadores", chao ? COM_CHAO : "", "0".repeat(32));
  recusarErro(texto);
  const a = '{"vista":'.length;
  if (!texto.startsWith('{"vista":')) throw new ErroProjecao("resposta_torta");
  const fim = fimDoValor(texto, a);
  const m = /^,"hash_visao":"([0-9a-f]{16})"\}$/.exec(texto.slice(fim));
  if (m === null) throw new ErroProjecao("resposta_torta");
  const vista = texto.slice(a, fim);
  const { pecas, marcas } = JSON.parse(vista);
  if (pecas?.length !== 0 || marcas?.length !== 0) throw new ErroProjecao("nasceu_com_peca");
  if (chaoDaVista(vista) !== (chao ? "com" : "sem")) throw new ErroProjecao("nasceu_sem_a_forma");
  return { vista, hashVisao: m[1] };
}
