// Os tipos da função `mesa-intencao`: o que o banco devolve (as funções do
// `supabase/migracoes/grid-mesa.sql`) e o que o motor devolve (as chamadas do
// `centelha-mesa-wasm`, ADR 0017).

/** Um evento do motor, como o banco o guarda (jsonb): objeto com `v`, `seq` e `tipo`. */
export interface Evento {
  v: number;
  seq: number;
  tipo: string;
  [campo: string]: unknown;
}

/** O que `grid_carregar_com_mapa` devolve ao Mestre do combate (nulo a quem não é): o `grid_carregar` mais a projeção. */
export interface Carga {
  mesa: string;
  sistema: string;
  papel: string;
  seq: number;
  hash: string;
  /** Base64 padrão, sem quebra de linha. */
  instantaneo: string;
  mapa: string;
  /** O `seq` do base mais novo. */
  base: number | null;
  /** A intenção, se o identificador já foi gravado. */
  repetida: Repetida | null;
  /**
   * A chave do combate (32 dígitos hexadecimais minúsculos), que só vai ao motor: nunca a uma resposta, a um
   * log ou a uma mensagem de erro. Nula na repetição (a função responde sem o motor).
   */
  chave: string | null;
  /** A vista dos jogadores que o servidor guardou (os bytes do motor), ou nula se ainda não houve lote. */
  vista: string | null;
  /** O `aseq` da vista guardada. Nulo na repetição. */
  aseq: number | null;
  /** O banco já guarda o mapa dos jogadores? Falso só no combate aberto antes de ele existir. */
  tem_mapa: boolean;
}

/**
 * O que `grid_carregar_jogador` devolve (nulo a quem não é `jogador` da mesa do combate): passou do limite de
 * pedidos, ou este jogador já gravou esta intenção, ou a carga de sempre com o `papel` `jogador:N` do banco.
 */
export type CargaJogador = { limite: true } | { feita: true } | Carga;

/** O pedido de "Outra coisa…" como quem pediu o lê (`grid_pedido_lido`): só passa. */
export type PedidoLido = Record<string, unknown>;

/** O que `grid_carregar_pedir` devolve (nulo como em [`CargaJogador`]). A chave só vai ao motor. */
export type CargaPedir = { limite: true } | { pedido: PedidoLido } | { sem_a_peca: true } | { chave: string };

/** O que o banco responde quando nada se declara, ou quando já se declarou. */
export type PedidoSemCarga =
  | { inexistente: true }
  | { sem_a_peca: true }
  | { feito: true; pedido: PedidoLido }
  | { mudou: true; pedido: PedidoLido };

/** O que `grid_carregar_confirmar` devolve: o de cima, ou a carga do Mestre com a peça e a régua da linha. */
export type CargaConfirmar =
  | { limite: true }
  | PedidoSemCarga
  | Carga & { pedido_peca: number; pedido_regua: number[] };

/** O que `grid_carregar_para_por` junta à carga do Mestre. */
export interface CargaParaPor extends Carga {
  /** A ficha pedida; nula se ela não é da mesa do combate ou não existe, sem distinção. O texto é nulo acima de 512 KB. */
  ficha: { vaga: boolean; texto: string | null } | null;
  /** Só na repetição: a peça que aquela intenção pôs, se a linha dela ainda existe. */
  peca: PecaDoMestre | null;
}

/** Os passos na parede, em centímetros, e se ela também anda no teto. */
export interface Escalada {
  batalha: number;
  arranque: number;
  corrida: number;
  teto: boolean;
}

/** Os números que o módulo das fichas dá à peça. O que está fora daqui (os ataques, os avisos) só passa. */
export interface NumerosDaPeca {
  raciocinio: number;
  prontidao: number;
  destreza: number;
  passos: { batalha: number; arranque: number; corrida: number };
  /** Como ela anda na parede; falta em quem não escala. */
  escalada?: Escalada;
  raio: number;
  altura: number;
  apoio: string;
  fah: number;
  /** Em centímetros; nulo na criatura cujo alcance falta na fonte. */
  alcance: number | null;
  /** A máxima e a metade para o limite da morte, que só o Mestre lê; nula em quem não tem Vida. */
  vida?: { maxima: number; metade: number } | null;
  [campo: string]: unknown;
}

/** A linha de `grid_peca`, como o Mestre a lê. */
export interface PecaDoMestre {
  peca: number;
  nome: string;
  origem: string;
  ficha: string | null;
  criatura: string | null;
  numeros: NumerosDaPeca;
}

/** O dano que o personagem traz de fora do combate (`personagem_dano`). */
export interface Marcas {
  nao_letal: number;
  letal: number;
  agravado: number;
}

/** O WebAssembly das fichas (`cargo xtask fichas`): os números, ou `{"erro","detalhe"}`, em texto. */
export interface Fichas {
  numeros_da_ficha(fichaJson: string): string;
  numeros_da_criatura(id: string): string;
}

export interface Repetida {
  seq_de: number;
  seq_ate: number;
  hash: string;
  eventos: Evento[];
}

export interface Historico {
  base: { seq: number; hash: string; instantaneo: string };
  /** Os eventos depois do base, em ordem. */
  eventos: Evento[];
  /** Os `seq` dos bases que existem, do mais novo ao mais velho. */
  bases: number[];
}

/** Um `esbarrou` numa peça que o Mestre anotou: o `seq` do evento, a peça anotada (número do motor) e o texto. */
export interface Aviso {
  seq: number;
  peca: number;
  texto: string;
}

export type ResultadoAnexo =
  | {
    ok: true;
    repetida: boolean;
    seq: number;
    seq_de: number;
    seq_ate: number;
    hash: string;
    base: boolean;
    eventos?: Evento[];
    /** O `aseq` e o `nseq` dados ao lote (só quando houve lote). */
    aseq?: number;
    nseq?: number;
  }
  | { ok: false; conflito: true; seq: number };

/**
 * A resposta do motor: o estado novo (`novo_combate`, `intencao`, `desfazer`
 * trazem `eventos`; `refazer` e `aplicar` não), a recusa da mesa (`recusa`) ou
 * o erro da leitura (`erro`).
 */
export type RespostaMotor =
  | { eventos?: Evento[]; hash: string; instantaneo: string }
  | { recusa: string; frase: string }
  | { erro: string; frase: string };

/** A resposta da `intencao_jogador_vista`: a do Mestre, que fica no servidor, mais o `jogador`, a única parte que sai. */
export type RespostaMotorJogador = RespostaMotor & {
  jogador?: { ok: true } | { recusa: string; frase: string };
};

/** O que uma intenção aceita grava, seja do Mestre ou de um jogador. */
export interface Gravacao {
  /** O `seq` do combate quando o estado foi lido. */
  esperado: number;
  eventos: Evento[];
  instantaneo: string;
  hash: string;
  base: boolean;
  /** O que o `filtrar` devolveu: o lote, a vista e o hash dela (os três nulos quando não há lote). */
  lote: string | null;
  vista: string | null;
  hashVisao: string | null;
  /** O mapa dos jogadores depois disto, quando a intenção pode tê-lo mudado; nulo quando não. */
  mapaJogadores: string | null;
}

/** O WebAssembly da mesa (`cargo xtask mesa`): as chamadas do servidor, em texto. */
export interface Motor {
  novo_combate(mapaJson: string, sistema: string): string;
  intencao(instantaneo: Uint8Array, mapaJson: string, papel: string, intencaoJson: string): string;
  /**
   * A mesma, com a chave do combate e a vista dos jogadores que o servidor guardou, `""` ou `chao`: ao fechar o Tick e ao completar a
   * ação, a peça deles persegue só pelo chão que o grupo já viu (ADR 0025).
   */
  intencao_vista(
    instantaneo: Uint8Array,
    mapaJson: string,
    papel: string,
    intencaoJson: string,
    chave: string,
    vista: string,
  ): string;
  /**
   * A intenção de um jogador, nos números de peça da audiência dele (ADR 0018, item 11). `vista` é a que o servidor
   * guardou, `""` ou `chao`: com o chão visto nela, o que o grupo não viu do chão corta a rota, e não recusa.
   */
  intencao_jogador_vista(
    instantaneo: Uint8Array,
    mapaJson: string,
    papel: string,
    intencaoJson: string,
    chave: string,
    vista: string,
  ): string;
  /** As intenções `desfazer`, `restaurar`, `desfazer_peca` e `refazer_peca`: respondem-se pela lista dos eventos depois do base. */
  desfazer(
    base: Uint8Array,
    mapaJson: string,
    papel: string,
    eventosJson: string,
    intencaoJson: string,
  ): string;
  refazer(base: Uint8Array, mapaJson: string, eventosJson: string): string;
  aplicar(instantaneo: Uint8Array, mapaJson: string, eventoJson: string): string;
  /** O lote e a vista da audiência depois dos eventos de uma intenção (ADR 0018). */
  filtrar(
    vistaAnterior: string,
    instantaneo: Uint8Array,
    mapaJson: string,
    audiencia: string,
    eventosJson: string,
    chave: string,
  ): string;
  /** O lote aplicado à vista, como o navegador do jogador faz: só os testes e a prova real a chamam. */
  aplicar_lote(vistaJson: string, loteJson: string): string;
  vista(
    instantaneo: Uint8Array,
    mapaJson: string,
    audiencia: string,
    vistaAnterior: string,
    chave: string,
  ): string;
  numero(chave: string, audiencia: string, peca: number): string;
  /** A volta: a peça que a audiência vê com o número, sem olhar se ela existe. */
  peca_do_numero(chave: string, audiencia: string, numero: number): string;
  /** O mapa que vai ao navegador do jogador: o do combate com as secretas não reveladas como muro (ADR 0018, item 12). */
  mapa_jogadores(instantaneo: Uint8Array, mapaJson: string): string;
  /** O mesmo, sem chão, terreno, beira nem altura de muro: o do combate em que o chão visto vai na vista. */
  mapa_jogadores_sem_chao(instantaneo: Uint8Array, mapaJson: string): string;
}

/** O banco, pelas funções que só o servidor executa. */
export interface Banco {
  carregar(combate: string, usuario: string, intencao: string | null): Promise<Carga | null>;
  mapaDoMestre(usuario: string, mesa: string, mapa: string): Promise<string | null>;
  /** Abre o combate já com a primeira vista e o mapa dos jogadores, numa transação. */
  abrirCombate(a: {
    usuario: string;
    mesa: string;
    mapa: string;
    sistema: string;
    instantaneo: string;
    hash: string;
    vista: string;
    hashVisao: string;
    mapaJogadores: string;
  }): Promise<{ id: string; seq: number; hash: string }>;
  historico(combate: string, base: number | null): Promise<Historico | null>;
  /** A chave do combate, só ao Mestre dele (nulo a quem não é). Só vai ao motor. */
  chaveDoMestre(combate: string, usuario: string): Promise<string | null>;
  /** A escolha do Mestre de nome e arte de uma peça, e se isso mudou o que os jogadores veem. */
  definirAparencia(a: {
    combate: string;
    usuario: string;
    peca: number;
    numero: number;
    nomeModo: string;
    nomeTexto: string | null;
    arteModo: string;
    arteRef: string | null;
  }): Promise<{ ok: boolean; mudou: boolean; nseq: number }>;
  /** A anotação do Mestre numa peça; nula, apaga. Nunca chega a um jogador. */
  definirAnotacao(a: { combate: string; usuario: string; peca: number; texto: string | null }): Promise<{ ok: boolean }>;
  /** Os avisos dos eventos de `de` a `ate` (vazio a quem não é o Mestre do combate). */
  avisos(combate: string, usuario: string, de: number, ate: number): Promise<Aviso[]>;
  anexar(args: Gravacao & { combate: string; autor: string; intencao: string }): Promise<ResultadoAnexo>;
  /** Os nomes das imagens de peça que ninguém mais alcança, das mais antigas às mais novas. */
  imagensOrfas(limite: number): Promise<string[]>;
  /** A carga do Mestre mais a ficha pedida. */
  carregarParaPor(combate: string, usuario: string, intencao: string, ficha: string | null): Promise<CargaParaPor | null>;
  /** As marcas do personagem da mesa, zeradas se ele não tem nenhuma; nulo se ele não é dela. */
  danoDaFicha(mesa: string, ficha: string): Promise<Marcas | null>;
  /** A gravação de sempre mais a linha de `grid_peca`, na mesma transação. */
  anexarPeca(
    args: Gravacao & {
      combate: string;
      autor: string;
      intencao: string;
      nome: string;
      origem: string;
      ficha: string | null;
      criatura: string | null;
      numeros: NumerosDaPeca;
    },
  ): Promise<ResultadoAnexo & { peca?: PecaDoMestre | null }>;
  /** O estado para a intenção de um jogador. `conta` diz se este pedido entra no limite dele. */
  carregarJogador(combate: string, usuario: string, intencao: string, conta: boolean): Promise<CargaJogador | null>;
  /** A gravação de sempre, com o registro de que jogador a fez. */
  anexarDoJogador(args: Gravacao & { combate: string; usuario: string; intencao: string }): Promise<{ ok: boolean }>;
  /** Antes de gravar um pedido: `numero` é o da peça na vista dos jogadores. */
  carregarPedir(combate: string, usuario: string, id: string, numero: number): Promise<CargaPedir | null>;
  gravarPedido(a: {
    combate: string;
    usuario: string;
    id: string;
    peca: number;
    numero: number;
    x: number;
    y: number;
    texto: string;
  }): Promise<{ pedido: PedidoLido } | { sem_a_peca: true } | { aberto: true }>;
  /** O estado para declarar a ação de um pedido. `conta` como em `carregarJogador`. */
  carregarConfirmar(combate: string, usuario: string, id: string, proposta: number, conta: boolean): Promise<CargaConfirmar | null>;
  /** A declaração e o pedido aceito, numa transação. */
  anexarDoPedido(
    args: Gravacao & { combate: string; usuario: string; id: string; proposta: number },
  ): Promise<PedidoSemCarga | { conflito: true }>;
}

/** O que a função responde: o estado HTTP e o corpo JSON. */
export interface Resposta {
  status: number;
  corpo: unknown;
}
