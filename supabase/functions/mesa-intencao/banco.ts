// O banco pelo PostgREST: uma chamada HTTP por função, com a chave do servidor
// (a de `service_role`, injetada pela plataforma na função; nunca no
// repositório). Cada função do banco é uma transação.

import type {
  Aviso,
  Banco,
  Carga,
  CargaConfirmar,
  CargaJogador,
  CargaParaPor,
  CargaPedir,
  Gravacao,
  Historico,
  Marcas,
  PecaDoMestre,
  PedidoLido,
  PedidoSemCarga,
  ResultadoAnexo,
} from "./tipos.ts";

/** Um erro do banco (ou da rede) com o código do Postgres, quando houver. */
export class ErroBanco extends Error {
  constructor(public status: number, public codigo: string, mensagem: string) {
    super(mensagem);
    this.name = "ErroBanco";
  }
}

export interface OpcoesBanco {
  /** A base das chamadas: `https://<ref>.supabase.co/rest/v1` (ou o PostgREST direto, nos testes). */
  urlRest: string;
  /** A chave do servidor: `sb_secret_...` (só no `apikey`) ou o JWT de `service_role` (nos dois cabeçalhos). */
  chave: string;
  fetch?: typeof fetch;
  /** Prazo de cada chamada, em milissegundos. */
  prazoMs?: number;
}

/** Os cabeçalhos da chave: a chave nova é só `apikey`, e a antiga (JWT) vai também em `Authorization`. */
export function cabecalhosDaChave(chave: string): Record<string, string> {
  if (chave.startsWith("sb_secret_")) return { apikey: chave };
  return { apikey: chave, authorization: `Bearer ${chave}` };
}

/** Os argumentos da gravação que o Mestre e o jogador têm em comum. */
function daGravacao(g: Gravacao): Record<string, unknown> {
  return {
    p_esperado: g.esperado,
    p_eventos: g.eventos,
    p_instantaneo: g.instantaneo,
    p_hash: g.hash,
    p_base: g.base,
    p_lote: g.lote,
    p_vista: g.vista,
    p_hash_visao: g.hashVisao,
    p_mapa: g.mapaJogadores,
  };
}

export function criarBanco(opcoes: OpcoesBanco): Banco {
  const buscar = opcoes.fetch ?? fetch;
  const prazo = opcoes.prazoMs ?? 15_000;

  async function rpc<T>(nome: string, args: Record<string, unknown>): Promise<T> {
    let resposta: Response;
    try {
      resposta = await buscar(`${opcoes.urlRest}/rpc/${nome}`, {
        method: "POST",
        headers: { ...cabecalhosDaChave(opcoes.chave), "content-type": "application/json" },
        body: JSON.stringify(args),
        signal: AbortSignal.timeout(prazo),
      });
    } catch (e) {
      throw new ErroBanco(503, "rede", `chamada ${nome}: ${(e as Error).message}`);
    }
    const texto = await resposta.text();
    if (!resposta.ok) {
      let codigo = String(resposta.status);
      let mensagem = texto.slice(0, 300);
      try {
        const j = JSON.parse(texto);
        codigo = j.code ?? codigo;
        mensagem = j.message ?? mensagem;
      } catch { /* o corpo não era JSON */ }
      throw new ErroBanco(resposta.status, codigo, `${nome}: ${mensagem}`);
    }
    return (texto === "" ? null : JSON.parse(texto)) as T;
  }

  return {
    carregar: (combate, usuario, intencao) =>
      rpc<Carga | null>("grid_carregar_com_mapa", {
        p_combate: combate,
        p_usuario: usuario,
        p_intencao: intencao,
      }),
    mapaDoMestre: (usuario, mesa, mapa) =>
      rpc<string | null>("grid_mapa_do_mestre", {
        p_usuario: usuario,
        p_mesa: mesa,
        p_mapa: mapa,
      }),
    abrirCombate: (a) =>
      rpc("grid_abrir_combate", {
        p_usuario: a.usuario,
        p_mesa: a.mesa,
        p_mapa: a.mapa,
        p_sistema: a.sistema,
        p_instantaneo: a.instantaneo,
        p_hash: a.hash,
        p_vista: a.vista,
        p_hash_visao: a.hashVisao,
        p_mapa_jogadores: a.mapaJogadores,
      }),
    historico: (combate, base) =>
      rpc<Historico | null>("grid_historico", { p_combate: combate, p_base: base }),
    chaveDoMestre: (combate, usuario) =>
      rpc<string | null>("grid_chave_do_mestre", { p_combate: combate, p_usuario: usuario }),
    definirAparencia: (a) =>
      rpc("grid_definir_aparencia", {
        p_combate: a.combate,
        p_usuario: a.usuario,
        p_peca: a.peca,
        p_numero: a.numero,
        p_nome_modo: a.nomeModo,
        p_nome_texto: a.nomeTexto,
        p_arte_modo: a.arteModo,
        p_arte_ref: a.arteRef,
      }),
    definirAnotacao: (a) =>
      rpc("grid_definir_anotacao", {
        p_combate: a.combate,
        p_usuario: a.usuario,
        p_peca: a.peca,
        p_texto: a.texto,
      }),
    avisos: (combate, usuario, de, ate) =>
      rpc<Aviso[]>("grid_avisos", { p_combate: combate, p_usuario: usuario, p_de: de, p_ate: ate }),
    anexar: (a) =>
      rpc<ResultadoAnexo>("grid_anexar_com_mapa", {
        p_combate: a.combate,
        p_autor: a.autor,
        p_intencao: a.intencao,
        ...daGravacao(a),
      }),
    imagensOrfas: (limite) => rpc<string[]>("grid_imagens_orfas", { p_limite: limite }),
    carregarParaPor: (combate, usuario, intencao, ficha) =>
      rpc<CargaParaPor | null>("grid_carregar_para_por", {
        p_combate: combate,
        p_usuario: usuario,
        p_intencao: intencao,
        p_ficha: ficha,
      }),
    danoDaFicha: (mesa, ficha) => rpc<Marcas | null>("personagem_dano_na_mesa", { p_mesa: mesa, p_personagem: ficha }),
    anexarPeca: (a) =>
      rpc<ResultadoAnexo & { peca?: PecaDoMestre | null }>("grid_anexar_peca", {
        p_combate: a.combate,
        p_autor: a.autor,
        p_intencao: a.intencao,
        ...daGravacao(a),
        p_nome: a.nome,
        p_origem: a.origem,
        p_ficha: a.ficha,
        p_criatura: a.criatura,
        p_numeros: a.numeros,
      }),
    carregarJogador: (combate, usuario, intencao, conta) =>
      rpc<CargaJogador | null>("grid_carregar_jogador", {
        p_combate: combate,
        p_usuario: usuario,
        p_intencao: intencao,
        p_conta: conta,
      }),
    anexarDoJogador: (a) =>
      rpc<{ ok: boolean }>("grid_anexar_do_jogador", {
        p_combate: a.combate,
        p_usuario: a.usuario,
        p_intencao: a.intencao,
        ...daGravacao(a),
      }),
    carregarPedir: (combate, usuario, id, numero) =>
      rpc<CargaPedir | null>("grid_carregar_pedir", {
        p_combate: combate,
        p_usuario: usuario,
        p_id: id,
        p_numero: numero,
      }),
    gravarPedido: (a) =>
      rpc<{ pedido: PedidoLido } | { sem_a_peca: true } | { aberto: true }>("grid_gravar_pedido", {
        p_combate: a.combate,
        p_usuario: a.usuario,
        p_id: a.id,
        p_peca: a.peca,
        p_numero: a.numero,
        p_x: a.x,
        p_y: a.y,
        p_texto: a.texto,
      }),
    carregarConfirmar: (combate, usuario, id, proposta, conta) =>
      rpc<CargaConfirmar | null>("grid_carregar_confirmar", {
        p_combate: combate,
        p_usuario: usuario,
        p_id: id,
        p_proposta: proposta,
        p_conta: conta,
      }),
    anexarDoPedido: (a) =>
      rpc<PedidoSemCarga | { conflito: true }>("grid_anexar_do_pedido", {
        p_combate: a.combate,
        p_usuario: a.usuario,
        p_id: a.id,
        p_proposta: a.proposta,
        ...daGravacao(a),
      }),
  };
}
