// Pôr uma peça pela ficha, pela criatura ou improvisada, sem HTTP. O Mestre diz de onde
// ela vem, onde fica e de quem é; os números saem do módulo das fichas
// (`centelha-fichas-wasm`), que só esta ação abre.
//
//  * A ficha vem do banco, e só se for da mesa do combate. A de outra mesa e a que não
//    existe são a mesma recusa, pelo mesmo caminho.
//  * O jogador escreve a própria ficha: o que ela pode dar à peça é o módulo que limita.
//  * A peça entra pelo `por` (ou `por_escondida`) de sempre, e o banco grava os eventos e a
//    linha de `grid_peca` numa transação.
//  * A origem e os números voltam só aqui, ao Mestre: nada deles vai ao lote. O log leva só
//    o código do erro.

import { ErroBanco } from "./banco.ts";
import { aceitaEscalada, aceitaVida, DONO_INVALIDO, type Deps, erro, estadoDemais, EVENTOS_DEMAIS, insistir, PAREDE_DESLIGADA, passouDoTeto, pedirAoMotor, prepararGravacao, VIDA_DESLIGADA } from "./nucleo.ts";
import type { Banco, CargaParaPor, Escalada, Marcas, NumerosDaPeca, Resposta } from "./tipos.ts";

type Origem =
  | { tipo: "ficha"; id: string }
  | { tipo: "criatura"; id: string }
  | { tipo: "improvisada"; raciocinio: number; prontidao: number; destreza: number; vida?: number };

interface Pedido {
  peca: number;
  nome: string;
  pos: [number, number];
  direcao: [number, number];
  lado: number;
  dono: "mestre" | number;
  escondida: boolean;
  origem: Origem;
  /** Em centímetros, só para a criatura cujo alcance falta na fonte. */
  alcance: number | null;
  /** O que o Mestre mudou: nulo tira a escalada da peça; sem o campo, vale a da criatura. */
  escalada?: Escalada | null;
}

type Recusa = { recusa: string; frase: string };

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const CRIATURA = /^[a-z0-9][a-z0-9-]{0,79}$/;
const CAMPOS = ["peca", "nome", "pos", "direcao", "lado", "dono", "escondida", "origem", "alcance", "escalada"];
/** Os limites da improvisada: os tetos da ficha sem Centelha (6, e a Raça soma 1 na Destreza). */
const LIMITES = [
  ["raciocinio", "o Raciocínio", 0, 6],
  ["prontidao", "a Prontidão", 0, 6],
  ["destreza", "a Destreza", 1, 7],
] as const;

/** O maior passo que o motor guarda, em centímetros. */
const MAIOR_PASSO = 100_000;

/** A maior Vida que o combate guarda. */
const MAIOR_VIDA = 10_000;

const FRASES: Record<string, string> = {
  ficha_desconhecida: "a mesa não tem esta ficha",
  vaga_sem_jogador: "esta ficha é uma vaga, sem jogador: ela entra como peça do Mestre",
  dono_invalido: DONO_INVALIDO.frase,
  ficha_longa_demais: "a ficha é longa demais",
  falta_alcance: "a fonte não diz o alcance desta criatura: diga você, em centímetros",
};
const SEM_DANO: Marcas = { nao_letal: 0, letal: 0, agravado: 0 };
/** O dano da ficha não se leu: a peça não entra, para não entrar inteira sem ninguém saber. */
export const DANO_ILEGIVEL = {
  recusa: "dano_ilegivel",
  frase: "não deu para ler o dano que esta ficha já tem, e a peça não entrou: tente de novo",
};
const recusar = (codigo: string): Recusa => ({ recusa: codigo, frase: FRASES[codigo] });

const inteiro = (v: unknown, min: number, max: number): v is number =>
  typeof v === "number" && Number.isInteger(v) && v >= min && v <= max;
const par = (v: unknown): v is [number, number] =>
  Array.isArray(v) && v.length === 2 && v.every((x) => inteiro(x, -2147483648, 2147483647));

/** Lê `v` como objeto com estes campos e nenhum outro, ou nulo. */
function objeto(v: unknown, campos: readonly string[]): Record<string, unknown> | null {
  if (typeof v !== "object" || v === null || Array.isArray(v)) return null;
  return Object.keys(v).every((k) => campos.includes(k)) ? v as Record<string, unknown> : null;
}

function lerOrigem(v: unknown): Origem | string {
  const tipo = (v as { tipo?: unknown } | null)?.tipo;
  if (tipo === "ficha" || tipo === "criatura") {
    const id = objeto(v, ["tipo", "id"])?.id;
    if (typeof id !== "string" || !(tipo === "ficha" ? UUID : CRIATURA).test(id)) {
      return `a origem ${tipo} leva só o id dela`;
    }
    return { tipo, id };
  }
  if (tipo === "improvisada") {
    const o = objeto(v, ["tipo", "raciocinio", "prontidao", "destreza", "vida"]);
    const inteiros = o !== null && LIMITES.every(([k]) => Number.isSafeInteger(o[k]));
    if (!inteiros || (o.vida !== undefined && !Number.isSafeInteger(o.vida))) {
      return "a origem improvisada leva raciocinio, prontidao e destreza, e a vida, se tiver, números inteiros";
    }
    return o as unknown as Origem;
  }
  return "a origem é ficha, criatura ou improvisada";
}

function lerEscalada(v: unknown): Escalada | null | string {
  if (v === null) return null;
  const o = objeto(v, ["batalha", "arranque", "corrida", "teto"]);
  const passo = (k: string, min: number) => inteiro(o?.[k], min, MAIOR_PASSO);
  if (!passo("batalha", 1) || !passo("arranque", 0) || !passo("corrida", 0) || typeof o?.teto !== "boolean") {
    return `escalada leva batalha, arranque e corrida, em centímetros inteiros até ${MAIOR_PASSO}, a batalha de 1 em diante, e teto, true ou false`;
  }
  return o as unknown as Escalada;
}

/** Lê o pedido do Mestre, ou a frase do que está errado. */
export function lerPedido(corpo: string): Pedido | string {
  let j: unknown;
  try {
    j = JSON.parse(corpo);
  } catch {
    return "o corpo não é JSON";
  }
  const o = objeto(j, CAMPOS);
  if (o === null) return `esperava um objeto com ${CAMPOS.join(", ")}`;
  if (!inteiro(o.peca, 0, 4294967295)) return "peca é um número inteiro, de 0 a 4294967295";
  const nome = o.nome;
  if (typeof nome !== "string") return "falta o nome";
  const letras = Array.from(nome).length;
  if (letras < 1 || letras > 80) return "o nome tem de ter de 1 a 80 letras";
  if (/[\p{Cc}\p{Cs}]/u.test(nome)) return "o nome não leva caractere de controle";
  if (!par(o.pos)) return "pos é [x, y], em centímetros inteiros";
  if (!par(o.direcao)) return "direcao é [x, y], números inteiros";
  if (!inteiro(o.lado, 0, 4294967295)) return "lado é um número inteiro, de 0 a 4294967295";
  if (o.dono !== "mestre" && !inteiro(o.dono, 1, 4294967295)) return "dono é \"mestre\" ou o número do jogador";
  if (typeof o.escondida !== "boolean") return "escondida é true ou false";
  const origem = lerOrigem(o.origem);
  if (typeof origem === "string") return origem;
  if (o.alcance !== undefined) {
    if (origem.tipo !== "criatura") return "alcance só vale para a criatura";
    if (!inteiro(o.alcance, 1, 100000)) return "alcance é em centímetros inteiros, de 1 a 100000";
  }
  const escalada = o.escalada === undefined ? undefined : lerEscalada(o.escalada);
  if (typeof escalada === "string") return escalada;
  return {
    peca: o.peca,
    nome,
    pos: o.pos,
    direcao: o.direcao,
    lado: o.lado,
    dono: o.dono as Pedido["dono"],
    escondida: o.escondida,
    origem,
    alcance: o.alcance === undefined ? null : o.alcance as number,
    escalada,
  };
}

/** Põe a peça e devolve os eventos, como em toda intenção, e a peça com a origem e os números. */
export async function porPeca(
  deps: Deps,
  usuario: string,
  p: { combate: string; id: string; corpo: string },
): Promise<Resposta> {
  const pedido = lerPedido(p.corpo);
  if (typeof pedido === "string") return erro(400, "por_peca_invalida", pedido);
  // Os números se calculam uma vez: a volta do conflito usa os mesmos.
  let calculados: NumerosDaPeca | undefined;
  return await insistir(deps, async () => {
    const { banco } = deps;
    const ficha = pedido.origem.tipo === "ficha" ? pedido.origem.id : null;
    const carga = await banco.carregarParaPor(p.combate, usuario, p.id, ficha);
    if (carga === null) return erro(404, "combate_inexistente");
    if (carga.repetida) {
      const { eventos, hash, seq_ate } = carga.repetida;
      return { status: 200, corpo: { eventos, hash, seq: seq_ate, peca: carga.peca } };
    }
    const demais = estadoDemais(carga, deps.config);
    if (demais !== null) return erro(413, demais);
    // a cada volta do conflito, pelo combate de agora
    const comVida = aceitaVida(deps.config, carga);
    if (!comVida && pedido.origem.tipo === "improvisada" && pedido.origem.vida !== undefined) {
      return { status: 200, corpo: VIDA_DESLIGADA };
    }
    const comEscalada = aceitaEscalada(deps.config, carga);
    if (!comEscalada && pedido.escalada) return { status: 200, corpo: PAREDE_DESLIGADA };

    if (calculados === undefined) {
      const n = await calcular(deps, pedido, carga);
      if ("resposta" in n) return n.resposta;
      calculados = n.numeros;
    }
    // a da criatura, ou a que o Mestre disse; com a parede desligada, a peça e os números ficam como sempre foram
    const { escalada: propria, ...numeros }: NumerosDaPeca = calculados;
    const escalada = pedido.escalada === undefined ? propria : pedido.escalada;
    if (comEscalada && escalada) numeros.escalada = escalada;
    // também a cada volta: o dano da ficha é o de agora
    let dano: Marcas | null | "ilegivel" = SEM_DANO;
    if (comVida && ficha !== null && numeros.vida) dano = await danoDaFicha(banco, carga.mesa, ficha);
    if (dano === "ilegivel") return { status: 200, corpo: DANO_ILEGIVEL };
    if (dano === null) return { status: 200, corpo: recusar("ficha_desconhecida") };
    const resposta = await pedirAoMotor(deps, p.combate, carga, carga.papel, intencaoDe(pedido, numeros, comVida ? dano : null));
    if ("status" in resposta) return resposta;
    if ("erro" in resposta) return erro(500, "motor");
    if ("recusa" in resposta) return { status: 200, corpo: resposta };
    const gravacao = prepararGravacao(deps, carga, resposta);
    if (typeof gravacao === "string") return erro(500, gravacao);

    let anexo;
    try {
      anexo = await banco.anexarPeca({
        ...gravacao,
        combate: p.combate,
        autor: usuario,
        intencao: p.id,
        nome: pedido.nome,
        origem: pedido.origem.tipo,
        ficha,
        criatura: pedido.origem.tipo === "criatura" ? pedido.origem.id : null,
        numeros,
      });
    } catch (e) {
      if (passouDoTeto(e)) return { status: 200, corpo: EVENTOS_DEMAIS };
      // O que mudou entre ler e gravar, e o dono, que só o banco conhece.
      const codigo = e instanceof ErroBanco && e.codigo === "23503"
        ? ["dono_invalido", "ficha_desconhecida", "vaga_sem_jogador"].find((c) => e.message.endsWith(c))
        : undefined;
      if (codigo === undefined) throw e;
      return { status: 200, corpo: recusar(codigo) };
    }
    if (!anexo.ok) return "conflito";
    const eventos = anexo.repetida ? anexo.eventos ?? [] : gravacao.eventos;
    return { status: 200, corpo: { eventos, hash: anexo.hash, seq: anexo.seq_ate, peca: anexo.peca } };
  });
}

async function danoDaFicha(banco: Banco, mesa: string, ficha: string): Promise<Marcas | null | "ilegivel"> {
  try {
    const d = await banco.danoDaFicha(mesa, ficha);
    if (d === null || [d.nao_letal, d.letal, d.agravado].every(Number.isSafeInteger)) return d;
    console.error("mesa-intencao: dano resposta_torta");
  } catch (e) {
    console.error(`mesa-intencao: dano ${e instanceof ErroBanco ? e.codigo : "resposta_torta"}`);
  }
  return "ilegivel";
}

/** Os números da origem, ou a resposta que encerra o pedido: a recusa ao Mestre ou o erro. */
async function calcular(
  deps: Deps,
  pedido: Pedido,
  carga: CargaParaPor,
): Promise<{ numeros: NumerosDaPeca } | { resposta: Resposta }> {
  const recusado = (r: Recusa) => ({ resposta: { status: 200, corpo: r } });
  const { origem } = pedido;
  let texto: string;
  let digitada: NumerosDaPeca["vida"];
  if (origem.tipo === "ficha") {
    if (carga.ficha === null) return recusado(recusar("ficha_desconhecida"));
    if (carga.ficha.vaga && pedido.dono !== "mestre") return recusado(recusar("vaga_sem_jogador"));
    if (carga.ficha.texto === null) return recusado(recusar("ficha_longa_demais"));
    texto = (await deps.fichas()).numeros_da_ficha(carga.ficha.texto);
  } else if (origem.tipo === "criatura") {
    texto = (await deps.fichas()).numeros_da_criatura(origem.id);
  } else {
    for (const [campo, nome, min, max] of LIMITES) {
      if (origem[campo] < min || origem[campo] > max) {
        const frase = `${nome} da peça improvisada vai de ${min} a ${max}`;
        return recusado({ recusa: "improvisada_fora_do_limite", frase });
      }
    }
    if (origem.vida !== undefined) {
      if (!inteiro(origem.vida, 1, MAIOR_VIDA)) {
        return recusado({ recusa: "improvisada_fora_do_limite", frase: "a Vida da peça improvisada vai de 1 a 10.000" });
      }
      // sem ficha que diga a Centelha, a metade sobe
      digitada = { maxima: origem.vida, metade: Math.ceil(origem.vida / 2) };
    }
    // A Centelha 4 é só para o teto do Atributo chegar a 7: nenhum número da peça a lê. A Força
    // vai escrita porque a ficha sem ela conta como por preencher.
    texto = (await deps.fichas()).numeros_da_ficha(JSON.stringify({
      centelha: 4,
      atributos: { raciocinio: origem.raciocinio, destreza: origem.destreza, forca: 0 },
      habilidades: { prontidao: origem.prontidao },
      equipamento: {},
    }));
  }
  const lido = JSON.parse(texto) as { erro?: string; detalhe?: string };
  if (lido.erro !== undefined) {
    if (lido.erro !== "tabelas_invalidas") return recusado({ recusa: lido.erro, frase: lido.detalhe ?? "" });
    console.error(`mesa-intencao: fichas ${lido.erro}`);
    return { resposta: erro(500, "motor") };
  }
  const numeros = { ...lido as NumerosDaPeca, ...(digitada ? { vida: digitada } : {}) };
  if (numeros.alcance === null) {
    if (pedido.alcance === null) return recusado(recusar("falta_alcance"));
    return { numeros: { ...numeros, alcance: pedido.alcance } };
  }
  if (pedido.alcance !== null) {
    return { resposta: erro(400, "por_peca_invalida", "a fonte já diz o alcance desta criatura") };
  }
  return { numeros };
}

/** A intenção do motor: a peça em pé, com a iniciativa por rolar e a Vida dela, com as marcas de `dano`; nulo, sem Vida. */
function intencaoDe(pedido: Pedido, n: NumerosDaPeca, dano: Marcas | null): string {
  return JSON.stringify({
    v: pedido.escondida ? 2 : 1,
    tipo: pedido.escondida ? "por_escondida" : "por",
    peca: pedido.peca,
    corpo: {
      pos: pedido.pos,
      raio: n.raio,
      direcao: pedido.direcao,
      de_pe: true,
      lado: pedido.lado,
      fah: n.fah,
      alcance: n.alcance,
      altura: n.altura,
      apoio: n.apoio,
      dono: pedido.dono,
      passos: n.passos,
      ...(n.escalada ? { escalada: n.escalada } : {}),
      chaves: { iniciativa: 0, raciocinio: n.raciocinio, prontidao: n.prontidao, destreza: n.destreza, d6: 0 },
      ...(dano && n.vida ? { vida: { maxima: n.vida.maxima, nao_letal: dano.nao_letal, letal: dano.letal, agravado: dano.agravado } } : {}),
    },
  });
}
