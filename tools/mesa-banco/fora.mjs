// O veredito de um evento feito "em outra tela" do Mestre, para a prova real da tela (`prova-tela.mjs`).
// Parte pura, sem rede: recebe o que a prova mediu e diz se está certo. O servidor só manda `lote` pelo canal quando a
// vista dos jogadores muda, e essa mudança é o `aseq` andar. Então:
//   * o `aseq` andou: o `lote` tem de chegar pelo canal em até 3 s do pedido (senão é perda no Realtime), e a tela tem
//     de mudar em até 3 s do `lote`;
//   * o `aseq` não andou: não há `lote` por desenho, e o pulso de 30 s basta (registrado como "sem lote, pelo desenho").

export const LOTE_EM_MS = 3000;
export const TELA_APOS_LOTE_MS = 3000;
/** Quanto a prova espera a tela quando o `aseq` não andou: o pulso de 30 s e uma folga. */
export const ESPERA_PULSO_MS = 35000;
/** Quanto a prova espera a tela quando o `aseq` andou: o canal tem de bastar. */
export const ESPERA_CANAL_MS = 8000;

/**
 * @param {object} m o que a prova mediu
 * @param {number|null} m.aseqAntes o `aseq` dos jogadores antes do pedido (null: a leitura falhou)
 * @param {number|null} m.aseqDepois o `aseq` dos jogadores depois da resposta da função
 * @param {{a?: number, w: number}[]} m.lotes os quadros `lote` do canal vistos depois do pedido (`w`: relógio em ms)
 * @param {number} m.t0 o relógio em ms no início do pedido
 * @param {boolean} m.chegou a tela chegou ao evento (`seq >= n`) dentro da espera
 * @param {number|null} m.marca o relógio em ms em que a tela chegou
 * @param {number} m.seq o número do evento
 * @returns {{andou: boolean|null, via: "lote"|"pulso"|null, loteMs: number|null, telaMs: number|null, falhas: string[], nota: string}}
 */
export function julgar({ aseqAntes, aseqDepois, lotes, t0, chegou, marca, seq }) {
  const falhas = [];
  const lido = Number.isInteger(aseqAntes) && Number.isInteger(aseqDepois);
  if (!lido) falhas.push("não consegui ler o aseq dos jogadores (grid_visao_jogador)");
  const andou = lido ? aseqDepois > aseqAntes : null;
  // o lote deste evento: o `a` dele cai entre o aseq de antes (exclusive) e o de depois (inclusive). O servidor sempre manda
  // o `a`; lote sem ele não casa com evento nenhum.
  const doEvento = lotes.find((l) => Number.isInteger(l.a) && l.a > aseqAntes && l.a <= aseqDepois);
  const loteMs = doEvento ? doEvento.w - t0 : null;
  let nota = "";
  if (andou === true) {
    if (!doEvento || loteMs > LOTE_EM_MS) {
      falhas.push(`o aseq andou de ${aseqAntes} para ${aseqDepois} e o lote não veio pelo canal em ${LOTE_EM_MS / 1000} s (perda no Realtime)`);
    }
  } else if (andou === false) {
    nota = lotes.length ? `sem lote deste evento, pelo desenho (aseq parado em ${aseqAntes}); chegou ${lotes.length} lote(s) de outro` : `sem lote, pelo desenho (aseq parado em ${aseqAntes})`;
  }
  const telaMs = chegou && marca ? marca - t0 : null;
  if (!chegou) falhas.push(`a tela não chegou ao evento ${seq}`);
  else if (!marca) falhas.push(`a tela chegou ao evento ${seq}, mas a marca de tempo não foi registrada`);
  if (chegou && doEvento && andou && marca - doEvento.w > TELA_APOS_LOTE_MS) {
    falhas.push(`o lote chegou e a tela só mudou ${marca - doEvento.w} ms depois dele`);
  }
  const via = chegou ? (doEvento && andou ? "lote" : "pulso") : null;
  return { andou, via, loteMs, telaMs, falhas, nota };
}
