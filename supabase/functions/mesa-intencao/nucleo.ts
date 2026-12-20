// A lógica da função `mesa-intencao`, sem HTTP: o banco e o motor entram por
// parâmetro (assim os testes passam as fixtures da mesa por ela, e a mesma
// lógica roda no Edge do Supabase).
//
// O que ela faz com uma intenção do Mestre (ADR 0017, "O que o servidor recebe"):
//   1. carrega o combate (o banco responde nulo a quem não é o Mestre dele);
//   2. a repetição da rede (o mesmo identificador) volta com os eventos já
//      gravados, sem passar pelo motor;
//   3. corta os tamanhos antes de tocar no motor;
//   4. chama o motor (`intencao`, ou `desfazer` pelo base mais novo, descendo
//      até o mais antigo enquanto o motor responde `base_antiga`; `refazer`
//      quando o instantâneo gravado não serve);
//   5. projeta para os jogadores (`filtrar`, ADR 0018) sobre o estado novo, com a
//      vista que o banco guardou; falha da projeção recusa tudo, sem gravar;
//   6. grava pelo `grid_anexar_com_vista` (os eventos e a projeção, numa
//      transação); se outro passou na frente (`conflito`), recarrega (inclusive a
//      vista) e tenta de novo até o prazo.

import { deBase64 } from "./motor.ts";
import { ErroProjecao, projetar } from "./projecao.ts";
import type { Banco, Carga, Evento, Motor, Resposta, RespostaMotor } from "./tipos.ts";

export interface Config {
  /** Fora da luta, grava um base quando o `seq` passa tantos do base mais novo. */
  baseACada: number;
  /** O prazo, em ms, para tentar de novo quando outro passou na frente. */
  prazoConflitoMs: number;
  /** Os tetos do LEIA-ME do `centelha-mesa-wasm`, em bytes. */
  tetoIntencao: number;
  tetoInstantaneo: number;
  tetoMapa: number;
  tetoHistorico: number;
  maxEventosHistorico: number;
}

export const PADRAO: Config = {
  baseACada: 10_000,
  prazoConflitoMs: 300,
  tetoIntencao: 256 * 1024,
  tetoInstantaneo: 4 * 1024 * 1024,
  tetoMapa: 4 * 1024 * 1024,
  tetoHistorico: 16 * 1024 * 1024,
  maxEventosHistorico: 100_000,
};

export interface Deps {
  motor: Motor;
  banco: Banco;
  config: Config;
  agora: () => number;
  dormir: (ms: number) => Promise<void>;
  /** Um número em [0, 1). */
  acaso: () => number;
}

const codificar = new TextEncoder();

function erro(status: number, codigo: string, frase?: string): Resposta {
  return { status, corpo: frase ? { erro: codigo, frase } : { erro: codigo } };
}

/** O tamanho em bytes que o base64 `texto` tem depois de decodificado, sem decodificar. */
function bytesDoBase64(texto: string): number {
  const preenchimento = texto.endsWith("==") ? 2 : texto.endsWith("=") ? 1 : 0;
  return Math.floor(texto.length / 4) * 3 - preenchimento;
}

function lerMotor(texto: string): RespostaMotor {
  return JSON.parse(texto);
}

/** Abre o combate no mapa, com o sistema `pgr` ou `simplificado`. */
export async function novoCombate(
  deps: Deps,
  usuario: string,
  p: { mesa: string; mapa: string; sistema: string },
): Promise<Resposta> {
  if (p.sistema !== "pgr" && p.sistema !== "simplificado") {
    return erro(400, "sistema_invalido");
  }
  const texto = await deps.banco.mapaDoMestre(usuario, p.mesa, p.mapa);
  // Quem não é o Mestre da mesa e o mapa que não existe recebem o mesmo.
  if (texto === null) return erro(404, "mapa_inexistente");
  if (codificar.encode(texto).length > deps.config.tetoMapa) return erro(413, "mapa_grande");

  const resposta = lerMotor(deps.motor.novo_combate(texto, p.sistema));
  if ("recusa" in resposta) return { status: 200, corpo: resposta };
  if ("erro" in resposta) return erro(500, "motor");
  const criado = await deps.banco.criarCombate(
    usuario,
    p.mesa,
    p.mapa,
    p.sistema,
    resposta.instantaneo,
    resposta.hash,
  );
  return { status: 201, corpo: { combate: criado.id, seq: criado.seq, hash: criado.hash } };
}

/** A intenção (o texto JSON, byte a byte como chegou) de quem pede no combate. */
export async function intencao(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; texto: string },
  /** Só os testes passam outro papel; a função usa o que o banco devolve (`mestre`). */
  papelForcado?: string,
): Promise<Resposta> {
  const inicio = deps.agora();
  for (;;) {
    const r = await tentar(deps, usuario, p, papelForcado);
    if (r !== "conflito") return r;
    if (deps.agora() - inicio >= deps.config.prazoConflitoMs) return erro(409, "fila_ocupada");
    await deps.dormir(5 + Math.floor(deps.acaso() * 35));
  }
}

async function tentar(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; texto: string },
  papelForcado?: string,
): Promise<Resposta | "conflito"> {
  const { banco, motor, config } = deps;
  const carga = await banco.carregar(p.combate, usuario, p.id);
  if (carga === null) return erro(404, "combate_inexistente");
  if (carga.repetida) {
    return {
      status: 200,
      corpo: { eventos: carga.repetida.eventos, hash: carga.repetida.hash, seq: carga.repetida.seq_ate },
    };
  }
  const papel = papelForcado ?? carga.papel;

  if (bytesDoBase64(carga.instantaneo) > config.tetoInstantaneo) return erro(413, "estado_grande");
  if (codificar.encode(carga.mapa).length > config.tetoMapa) return erro(413, "mapa_grande");

  let resposta: RespostaMotor;
  if (ehDesfazer(p.texto)) {
    const r = await desfazer(deps, p.combate, carga, papel, p.texto);
    if ("status" in r) return r;
    resposta = r.resposta;
  } else {
    resposta = lerMotor(
      motor.intencao(deBase64(carga.instantaneo), carga.mapa, papel, p.texto),
    );
    // O instantâneo gravado não serve (versão que a leitura recusa, ou torto): o
    // estado se refaz pelos eventos desde o base (ADR 0017, item 1).
    if ("recusa" in resposta && resposta.recusa === "instantaneo_invalido") {
      const refeito = await refazer(deps, p.combate, carga);
      if ("status" in refeito) return refeito;
      resposta = lerMotor(
        motor.intencao(deBase64(refeito.instantaneo), carga.mapa, papel, p.texto),
      );
    }
  }

  if ("erro" in resposta) return erro(500, "motor");
  if ("recusa" in resposta) return { status: 200, corpo: resposta };
  const eventos = resposta.eventos ?? [];
  if (eventos.length === 0) return erro(500, "motor_sem_eventos");

  // O que os jogadores veem depois disto. Falha aqui recusa a intenção inteira, sem gravar: a vista
  // guardada é sempre a do `seq` do combate, e a vista anterior da próxima intenção está certa.
  let projecao;
  try {
    projecao = projetar(motor, carga, carga.mapa, resposta.instantaneo, eventos);
  } catch (e) {
    if (!(e instanceof ErroProjecao)) throw e;
    console.error(`mesa-intencao: projecao ${e.codigo}`);
    return erro(500, "projecao");
  }

  const seqNovo = carga.seq + eventos.length;
  const base = eventos.some((e) => e.tipo === "tick") ||
    seqNovo - (carga.base ?? 0) >= config.baseACada;
  const anexo = await banco.anexar({
    combate: p.combate,
    esperado: carga.seq,
    autor: usuario,
    intencao: p.id,
    eventos,
    instantaneo: resposta.instantaneo,
    hash: resposta.hash,
    base,
    lote: projecao.lote,
    vista: projecao.vista,
    hashVisao: projecao.hashVisao,
  });
  if (!anexo.ok) return "conflito";
  if (anexo.repetida) {
    return { status: 200, corpo: { eventos: anexo.eventos ?? [], hash: anexo.hash, seq: anexo.seq_ate } };
  }
  return { status: 200, corpo: { eventos, hash: resposta.hash, seq: anexo.seq } };
}

/** O texto é a intenção `desfazer`? (A leitura de verdade, estrita, é do motor.) */
function ehDesfazer(texto: string): boolean {
  try {
    const j = JSON.parse(texto);
    return typeof j === "object" && j !== null && j.tipo === "desfazer";
  } catch {
    return false;
  }
}

/**
 * O desfazer parte do base mais novo e desce até o mais antigo: o motor
 * responde `base_antiga` quando o último evento que vale está no base ou antes.
 */
async function desfazer(
  deps: Deps,
  combate: string,
  carga: Carga,
  papel: string,
  texto: string,
): Promise<{ resposta: RespostaMotor } | Resposta> {
  const { banco, motor, config } = deps;
  let base: number | null = null; // o mais novo
  let ultima: RespostaMotor | null = null;
  for (;;) {
    const h = await banco.historico(combate, base);
    if (h === null) {
      // Sem base nenhum (não deveria: o base 0 nunca se apaga).
      return ultima && "recusa" in ultima ? { status: 200, corpo: ultima } : erro(500, "sem_base");
    }
    const lista = listaDeEventos(h.eventos);
    if (h.eventos.length > config.maxEventosHistorico || codificar.encode(lista).length > config.tetoHistorico) {
      return {
        status: 200,
        corpo: {
          recusa: "historico_longo",
          frase: "A lista dos eventos desde o último ponto de volta ficou grande demais para desfazer.",
        },
      };
    }
    const resposta = lerMotor(
      motor.desfazer(deBase64(h.base.instantaneo), carga.mapa, papel, lista, texto),
    );
    if (!("recusa" in resposta) || resposta.recusa !== "base_antiga") return { resposta };
    ultima = resposta;
    // O próximo base, mais velho que este.
    const proximo = h.bases.find((s) => s < h.base.seq);
    if (proximo === undefined) return { status: 200, corpo: resposta };
    base = proximo;
  }
}

/** O estado refeito pelos eventos desde o base mais novo. */
async function refazer(
  deps: Deps,
  combate: string,
  carga: Carga,
): Promise<{ instantaneo: string; hash: string } | Resposta> {
  const { banco, motor, config } = deps;
  const h = await banco.historico(combate, null);
  if (h === null) return erro(500, "sem_base");
  const lista = listaDeEventos(h.eventos);
  if (h.eventos.length > config.maxEventosHistorico || codificar.encode(lista).length > config.tetoHistorico) {
    return erro(500, "historico_grande");
  }
  const r = lerMotor(motor.refazer(deBase64(h.base.instantaneo), carga.mapa, lista));
  if (!("instantaneo" in r)) return erro(500, "estado_irrecuperavel");
  return r;
}

/** `[e1,e2,...]` em JSON compacto, para o `refazer` e o `desfazer` do motor. */
function listaDeEventos(eventos: Evento[]): string {
  return "[" + eventos.map((e) => JSON.stringify(e)).join(",") + "]";
}
