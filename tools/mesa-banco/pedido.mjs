// A prova do pedido de "Outra coisa…" (`?acao=pedir`, `?acao=confirmar` e `grid-pedido.sql`) contra o servidor de
// verdade. Quem a chama é a `prova-real.mjs`, com a mesa, o combate e a peça do jogador já na luta.
//
// O que o grupo lê se confere pela conta do próprio jogador: a abertura (a vista, os contadores e o mapa) e o canal
// são os mesmos para todos os jogadores da mesa. O que só ele lê, os pedidos, fica de fora da comparação.

/** Está no texto do pedido e na resposta do Mestre: fora da lista de pedidos, não pode aparecer em lugar nenhum. */
export const MARCA = "PEDIDO-DA-PROVA";
/** Quantos Ticks a prova fecha, no máximo, à espera de a peça ficar livre. */
const TICKS = 20;

const recusado = (r) => r.status !== 200 && r.corpo?.code === "P0002";

/**
 * `peca` é o número da peça do jogador no motor, e `numero`, o que ele vê; `alheio`, o de uma peça do Mestre na vista.
 * `canal` devolve as mensagens que chegaram desde a última vez, em texto; `outros` são as contas que não são o Mestre
 * nem o jogador.
 */
export async function provarPedido({ conferir, funcao: chamar, rpc, combate, peca, numero, alheio, eu, outros, canal }) {
  // O limite é o da jogada, 2 por segundo depois dos 10 primeiros: quem passa dele espera e manda o mesmo de novo.
  const funcao = async (...a) => {
    for (let vez = 0;; vez++) {
      const r = await chamar(...a);
      if (r.status !== 429 || vez === 5) return r;
      await new Promise((ok) => setTimeout(ok, 700));
    }
  };
  const pedir = (quem, id, da = numero, texto = `${MARCA}: subir na mesa`) =>
    funcao(quem, { acao: "pedir", combate, id }, JSON.stringify({ peca: da, ponto: [240, 850], texto }));
  const confirmar = (quem, id, proposta) => funcao(quem, { acao: "confirmar", combate, id, proposta: String(proposta) });
  const ler = async (quem) => (await rpc(quem, "grid_pedidos", { p_combate: combate })).corpo;
  const responder = (id, p_gesto, p_proposta, p_regua = null, p_resposta = null) =>
    rpc("mestre", "grid_responder_pedido", { p_combate: combate, p_id: id, p_gesto, p_proposta, p_regua, p_resposta });
  const abrir = async () => JSON.stringify((await rpc("jogador", "grid_abrir_do_jogador", { p_combate: combate })).corpo);
  const resumo = (r) => `${r.status} ${r.corpo?.recusa ?? r.corpo?.erro ?? r.corpo?.code ?? r.corpo?.pedido?.estado ?? r.corpo?.estado ?? ""}`;

  await canal();
  const antes = await abrir();
  const [a, b, c] = [crypto.randomUUID(), crypto.randomUUID(), crypto.randomUUID()];

  // ---- pedir, e quem não pede
  const p = await pedir("jogador", a);
  conferir(p.status === 200 && p.corpo.ok === true && p.corpo.pedido?.estado === "esperando" && p.corpo.pedido.peca === numero && !("seq" in p.corpo.pedido) && !("n" in p.corpo.pedido),
    `o jogador pede outra coisa, e lê o pedido no número dele (${resumo(p)})`);
  const deNovo = await pedir("jogador", a);
  conferir(deNovo.status === 200 && JSON.stringify(deNovo.corpo) === JSON.stringify(p.corpo), `a repetição da rede devolve o mesmo pedido (${resumo(deNovo)})`);
  const segundo = await pedir("jogador", b);
  conferir(segundo.status === 200 && segundo.corpo.recusa === "pedido_aberto", `um pedido aberto por peça (${resumo(segundo)})`);
  const daOutra = await pedir("jogador", b, alheio);
  const daNenhuma = await pedir("jogador", b, 4294967295);
  conferir(daOutra.corpo.recusa === "sem_a_peca" && JSON.stringify(daOutra.corpo) === JSON.stringify(daNenhuma.corpo), `pela peça do Mestre e pela que não existe, a mesma recusa (${resumo(daOutra)})`);
  for (const quem of ["mestre", ...outros]) {
    const x = await pedir(quem, b);
    conferir(x.status === 404 && x.corpo.erro === "combate_inexistente", `${quem}: não pede por aqui (${resumo(x)})`);
  }
  for (const quem of outros) {
    const x = await rpc(quem, "grid_pedidos", { p_combate: combate });
    conferir(recusado(x), `${quem}: não lê os pedidos (${resumo(x)})`);
  }
  const invasor = await rpc("jogador", "grid_responder_pedido", { p_combate: combate, p_id: a, p_gesto: "de_graca", p_proposta: 0 });
  conferir(recusado(invasor), `o jogador não responde ao próprio pedido (${resumo(invasor)})`);

  // ---- a recusa
  const doMestre = await ler("mestre");
  conferir(doMestre?.length === 1 && doMestre[0].id === a && doMestre[0].peca === peca && doMestre[0].n === eu && doMestre[0].texto.includes(MARCA), "o Mestre lê o pedido, com a peça no número do motor");
  const nao = await responder(a, "recusar", 0, null, `${MARCA}: não dá`);
  const lido = (await ler("jogador"))?.[0];
  conferir(nao.status === 200 && lido?.estado === "recusado" && lido.resposta === `${MARCA}: não dá` && lido.regua === null && !("seq" in lido), `recusado, o jogador lê o estado e o que o Mestre escreveu (${resumo(nao)})`);

  // ---- o preço: trocado, retirado e atrasado
  await pedir("jogador", b);
  await responder(b, "preco", 0, [2, 1, 1]);
  const trocado = await responder(b, "preco", 1, [1, 1, 0], `${MARCA}: Destreza`);
  conferir(trocado.corpo?.proposta === 2 && (await ler("jogador"))?.[0]?.regua?.join() === "1,1,0", `o Mestre põe o preço e o troca (${resumo(trocado)})`);
  const velho = await confirmar("jogador", b, 1);
  conferir(velho.status === 200 && velho.corpo.ok === false && velho.corpo.pedido?.proposta === 2, `com o preço de antes, nada se gasta (${resumo(velho)})`);
  const tirou = await responder(b, "retirar", 2);
  const atrasado = await responder(b, "preco", 0, [2, 1, 1]);
  conferir(tirou.corpo?.estado === "esperando" && atrasado.corpo?.estado === "esperando" && atrasado.corpo.regua === null, `retirado o preço, o que a rede entrega de novo não o traz de volta (${resumo(atrasado)})`);
  const pronto = await responder(b, "preco", tirou.corpo?.proposta, [1, 1, 0], `${MARCA}: Destreza`);
  conferir(pronto.corpo?.estado === "proposto", `e o Mestre põe outro (${resumo(pronto)})`);
  const doMestreNao = await confirmar("mestre", b, pronto.corpo?.proposta);
  conferir(doMestreNao.status === 404, `o Mestre não confirma pelo jogador (${resumo(doMestreNao)})`);

  // ---- o sigilo, até aqui
  await new Promise((r) => setTimeout(r, 1500));
  const mensagens = await canal();
  conferir((await abrir()) === antes && mensagens.length === 0, `até aqui, o que o grupo lê não mudou, e o canal não mandou nada (${mensagens.length} mensagens)`);

  // ---- confirmar: com a peça ocupada, espera; livre, declara
  let feito = await confirmar("jogador", b, pronto.corpo?.proposta);
  let ticks = 0;
  while (feito.status === 200 && ["relogio_ocupada", "relogio_nao_entrou"].includes(feito.corpo.recusa) && ticks < TICKS) {
    ticks++;
    const t = await funcao("mestre", { acao: "intencao", combate, id: crypto.randomUUID() }, JSON.stringify({ v: 1, tipo: "fechar_tick" }));
    if (!Array.isArray(t.corpo.eventos)) break;
    feito = await confirmar("jogador", b, pronto.corpo?.proposta);
  }
  conferir(feito.status === 200 && feito.corpo.ok === true && feito.corpo.pedido?.estado === "aceito", `o jogador confirma, depois de ${ticks} Ticks fechados (${resumo(feito)})`);
  const { seq } = (await ler("mestre"))?.find((x) => x.id === b) ?? {};
  const eventos = (await rpc("mestre", "grid_eventos_desde", { p_combate: combate, p_seq: (seq ?? 1) - 1 })).corpo?.eventos ?? [];
  const texto = JSON.stringify(eventos);
  conferir(eventos.length === 1 && texto.includes('"declarar"') && texto.includes('"outra"') && texto.replace(/\s/g, "").includes("[1,1,0]") && !texto.includes(MARCA),
    `a ação é um evento só, com a régua do pedido e sem o texto (seq ${seq}, ${eventos.length} evento)`);
  const outra = await confirmar("jogador", b, pronto.corpo?.proposta);
  const depois = (await rpc("mestre", "grid_eventos_desde", { p_combate: combate, p_seq: (seq ?? 1) - 1 })).corpo?.eventos ?? [];
  conferir(JSON.stringify(outra.corpo) === JSON.stringify(feito.corpo) && depois.length === 1, `confirmar de novo devolve o mesmo, sem declarar outra vez (${resumo(outra)})`);

  // ---- desistir
  await pedir("jogador", c);
  const desistiu = await rpc("jogador", "grid_cancelar_pedido", { p_combate: combate, p_id: c });
  conferir(desistiu.status === 200 && desistiu.corpo?.estado === "cancelado", `o jogador desiste de um pedido (${resumo(desistiu)})`);
  const fim = await abrir();
  conferir(!`${fim}${(await canal()).join("")}`.includes(MARCA), "nem o texto nem a resposta estão no que o grupo lê, nem no canal");
}
