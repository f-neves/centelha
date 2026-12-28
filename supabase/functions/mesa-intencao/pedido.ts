// "Outra coisa…" (`supabase/migracoes/grid-pedido.sql`): as duas partes do pedido que passam pelo motor, sem HTTP.
//
//  * `pedir`: o jogador diz o que a peça dele quer tentar. A peça chega no número que ele vê, e só a chave do
//    combate, que não sai do servidor, a leva ao de verdade.
//  * `confirmar`: ele aceita o preço que o Mestre pôs, e a ação se declara. O pedido só leva o `id` e o número da
//    proposta que ele leu: a peça e a régua saem da linha gravada, e a declaração vai ao motor como do Mestre.
//    Quem confere o dono da peça é o banco, sob a trava do combate.
//
// O resto (ler, responder, cancelar) o navegador pede direto ao banco.
//
// O jogador recebe o pedido, uma recusa com a frase, ou o erro. A recusa do motor foi escrita para o Mestre: só
// passam as que falam da peça do próprio jogador, que ele já vê. As outras viram [`AGORA_NAO`].

import { type Deps, erro, estadoDemais, insistir, pedirAoMotor, prepararGravacao } from "./nucleo.ts";
import type { PedidoLido, PedidoSemCarga, Resposta } from "./tipos.ts";

/** A mesma para a peça que não existe, a de outro, a que o grupo não vê e a que saiu do mapa. */
export const SEM_A_PECA = { recusa: "sem_a_peca", frase: "Você não tem essa peça no mapa agora." };
export const PEDIDO_ABERTO = { recusa: "pedido_aberto", frase: "Esta peça já tem um pedido aberto." };
export const AGORA_NAO = { recusa: "agora_nao", frase: "Agora não dá. Fale com o Mestre." };
/** As recusas do motor que o jogador lê como são: a fase da peça dele está na vista. */
const DO_JOGADOR = ["relogio_ocupada", "relogio_nao_entrou", "relogio_fora_do_relogio"];

function falha(codigo: string): Resposta {
  console.error(`mesa-intencao: pedido ${codigo}`);
  return erro(500, "erro_do_servidor");
}

const ok = (corpo: unknown): Resposta => ({ status: 200, corpo });
const lido = (feito: boolean, pedido: PedidoLido): Resposta => ok({ ok: feito, pedido });

/** Lê `{"peca","ponto":[x,y],"texto"}`, ou a frase do que está errado. */
export function lerPedido(corpo: string): { peca: number; x: number; y: number; texto: string } | string {
  let j: any;
  try {
    j = JSON.parse(corpo);
  } catch {
    return "o corpo não é JSON";
  }
  if (typeof j !== "object" || j === null || Array.isArray(j) || Object.keys(j).sort().join() !== "peca,ponto,texto") {
    return "esperava {peca, ponto:[x,y], texto}";
  }
  const inteiro = (v: unknown, de: number, ate: number) => Number.isInteger(v) && (v as number) >= de && (v as number) <= ate;
  if (!inteiro(j.peca, 0, 4294967295)) return "a peça é o número dela na vista";
  if (!Array.isArray(j.ponto) || j.ponto.length !== 2 || !j.ponto.every((v: unknown) => inteiro(v, -2147483648, 2147483647))) {
    return "o ponto são dois inteiros, em centímetros";
  }
  if (typeof j.texto !== "string") return "falta o texto";
  // As contas são as de `grid_texto_do_pedido`: o texto que passa aqui a tabela não pode recusar.
  const letras = Array.from(j.texto as string).length;
  if (letras < 1 || letras > 300 || !/\S/.test(j.texto)) return "o texto tem de ter de 1 a 300 letras";
  // Quebra de linha e tabulação valem. A metade solta de um par o banco não guarda.
  // deno-lint-ignore no-control-regex
  if (/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/.test(j.texto) || !(j.texto as string).isWellFormed()) {
    return "o texto tem um caractere que não dá para gravar";
  }
  return { peca: j.peca, x: j.ponto[0], y: j.ponto[1], texto: j.texto };
}

/** O jogador pede. Repetir o mesmo `id` devolve o pedido como está agora. */
export async function pedir(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; corpo: string },
): Promise<Resposta> {
  const { banco, motor } = deps;
  const dito = lerPedido(p.corpo);
  if (typeof dito === "string") return erro(400, "pedido_invalido", dito);
  const c = await banco.carregarPedir(p.combate, usuario, p.id, dito.peca);
  if (c === null) return erro(404, "combate_inexistente");
  if ("limite" in c) return erro(429, "muitos_pedidos");
  if ("pedido" in c) return lido(true, c.pedido);
  if ("sem_a_peca" in c) return ok(SEM_A_PECA);
  const r = JSON.parse(motor.peca_do_numero(c.chave, "jogadores", dito.peca));
  if (typeof r.peca !== "number") return falha(String(r.erro));
  const g = await banco.gravarPedido({
    combate: p.combate, usuario, id: p.id, peca: r.peca, numero: dito.peca, x: dito.x, y: dito.y, texto: dito.texto,
  });
  if ("sem_a_peca" in g) return ok(SEM_A_PECA);
  if ("aberto" in g) return ok(PEDIDO_ABERTO);
  return lido(true, g.pedido);
}

/** A intenção do Mestre que declara a ação do pedido. */
export function declaracao(peca: number, regua: number[]): string {
  return JSON.stringify({
    v: 1,
    tipo: "declarar",
    peca,
    acao: {
      regua,
      tipo: "outra",
      investida: false,
      saltando: false,
      guarda_outra_mao: false,
      dupla: false,
      distancia: false,
      recarga: false,
    },
  });
}

/** O jogador confirma o preço da proposta `proposta`. Repetir devolve o mesmo, sem declarar de novo. */
export async function confirmar(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; proposta: number },
): Promise<Resposta> {
  // A volta do conflito é o mesmo pedido: só a primeira vez conta no limite.
  return await insistir(deps, (vez) => tentar(deps, usuario, p, vez === 0));
}

async function tentar(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; proposta: number },
  conta: boolean,
): Promise<Resposta | "conflito"> {
  const { banco } = deps;
  const carga = await banco.carregarConfirmar(p.combate, usuario, p.id, p.proposta, conta);
  if (carga === null) return erro(404, "combate_inexistente");
  if ("limite" in carga) return erro(429, "muitos_pedidos");
  if (!("instantaneo" in carga)) return semDeclarar(carga);
  const demais = estadoDemais(carga, deps.config);
  if (demais !== null) return falha(demais);

  const resposta = await pedirAoMotor(deps, p.combate, carga, carga.papel, declaracao(carga.pedido_peca, carga.pedido_regua));
  if ("status" in resposta) return falha(String((resposta.corpo as { erro?: unknown }).erro));
  if ("erro" in resposta) return falha(resposta.erro);
  if ("recusa" in resposta) {
    // O banco lê o pedido antes do estado. Se outro toque deste mesmo confirmar gravou entre as duas leituras, o
    // motor recusou por causa da própria ação que ele declarou: quem decide é o pedido de agora.
    const agora = await banco.carregarConfirmar(p.combate, usuario, p.id, p.proposta, false);
    if (agora === null) return erro(404, "combate_inexistente");
    if (!("instantaneo" in agora) && !("limite" in agora)) return semDeclarar(agora);
    if (DO_JOGADOR.includes(resposta.recusa)) return ok({ recusa: resposta.recusa, frase: resposta.frase });
    // A frase é do Mestre, e fica fora do log também: basta o código.
    console.error(`mesa-intencao: pedido recusado ${resposta.recusa}`);
    return ok(AGORA_NAO);
  }
  const gravacao = prepararGravacao(deps, carga, resposta);
  if (typeof gravacao === "string") return falha(gravacao);
  const r = await banco.anexarDoPedido({ ...gravacao, combate: p.combate, usuario, id: p.id, proposta: p.proposta });
  return "conflito" in r ? "conflito" : semDeclarar(r);
}

/** O que o banco já decidiu: feito (agora ou antes), ou nada se declara. */
function semDeclarar(r: PedidoSemCarga): Resposta {
  if ("inexistente" in r) return erro(404, "pedido_inexistente");
  if ("sem_a_peca" in r) return ok(SEM_A_PECA);
  return lido("feito" in r, r.pedido);
}
