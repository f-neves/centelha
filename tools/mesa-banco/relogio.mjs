// O relógio da prova real: a hora de envio de cada pedido e as paradas deste programa. Um pedido lento com o programa
// parado no meio é atraso daqui; sem parada, é da rede ou do servidor (a hora de envio se compara com os registros do
// projeto, em UTC).

/** De quanto em quanto o programa confere se andou, e a partir de quanto atraso conta como parada (ms). */
export const PASSO_MS = 50;
export const PARADA_MS = 500;
/** O pedido a partir do qual a prova diz se houve parada (ms). */
export const LENTO_MS = 1000;

/** `agora` é um relógio que só anda para a frente (ms); `hora` é a hora do dia (ms desde 1970). */
export function criarRelogio({ agora = () => performance.now(), hora = () => Date.now() } = {}) {
  const pedidos = [];
  const paradas = [];
  let ultimo = agora();
  let ultimaHora = hora();
  let intervalo = null;

  function conferir() {
    const t = agora();
    const h = hora();
    if (t - ultimo - PASSO_MS >= PARADA_MS) paradas.push({ de: ultimo, ate: t, hora: ultimaHora });
    ultimo = t;
    ultimaHora = h;
  }

  return {
    pedidos,
    paradas,
    conferir,
    ligar() {
      ultimo = agora();
      ultimaHora = hora();
      intervalo = setInterval(conferir, PASSO_MS);
      intervalo.unref?.();
    },
    desligar() {
      clearInterval(intervalo);
      conferir();
    },
    /** Faz o pedido e guarda a hora de envio e a duração, também quando ele falha. */
    async medir(nome, pedir) {
      const p = { nome, hora: hora(), de: agora(), ms: null };
      pedidos.push(p);
      try {
        return await pedir();
      } finally {
        p.ms = agora() - p.de;
      }
    },
  };
}

/** Quanto do pedido o programa passou parado, em ms. */
export function paradoNo(pedido, paradas) {
  const ate = pedido.de + pedido.ms;
  return paradas.reduce((soma, p) => soma + Math.max(0, Math.min(ate, p.ate) - Math.max(pedido.de, p.de)), 0);
}

const relogioUtc = (ms) => new Date(ms).toISOString().slice(11, 23);

/** As linhas do fim da prova: todos os envios, as paradas e o que se pode dizer de cada pedido lento. */
export function relatorio({ pedidos, paradas }) {
  const feitos = pedidos.filter((p) => p.ms !== null);
  const linhas = [`envios (hora UTC, pedido, ms): ${feitos.map((p) => `${relogioUtc(p.hora)} ${p.nome} ${p.ms.toFixed(0)}`).join(", ")}`];
  linhas.push(paradas.length
    ? `este programa parou ${paradas.length} vez(es): ${paradas.map((p) => `${relogioUtc(p.hora)} por ${(p.ate - p.de).toFixed(0)} ms`).join(", ")}`
    : `este programa não parou (nenhuma parada de ${PARADA_MS} ms ou mais)`);
  for (const p of feitos.filter((x) => x.ms >= LENTO_MS)) {
    const parado = paradoNo(p, paradas);
    linhas.push(`lento: ${relogioUtc(p.hora)} ${p.nome} ${p.ms.toFixed(0)} ms, ${parado > 0
      ? `com o programa parado ${parado.toFixed(0)} ms deles`
      : "sem parada do programa: a demora foi da rede ou do servidor"}`);
  }
  return linhas;
}
