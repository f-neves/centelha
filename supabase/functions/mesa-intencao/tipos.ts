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

/** O que `grid_carregar_vista` devolve ao Mestre do combate (nulo a quem não é): o `grid_carregar` mais a projeção. */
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

/** O WebAssembly da mesa (`cargo xtask mesa`): as chamadas do servidor, em texto. */
export interface Motor {
  novo_combate(mapaJson: string, sistema: string): string;
  intencao(instantaneo: Uint8Array, mapaJson: string, papel: string, intencaoJson: string): string;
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
}

/** O banco, pelas funções que só o servidor executa. */
export interface Banco {
  carregar(combate: string, usuario: string, intencao: string | null): Promise<Carga | null>;
  mapaDoMestre(usuario: string, mesa: string, mapa: string): Promise<string | null>;
  criarCombate(
    usuario: string,
    mesa: string,
    mapa: string,
    sistema: string,
    instantaneo: string,
    hash: string,
  ): Promise<{ id: string; seq: number; hash: string }>;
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
  anexar(args: {
    combate: string;
    esperado: number;
    autor: string;
    intencao: string;
    eventos: Evento[];
    instantaneo: string;
    hash: string;
    base: boolean;
    /** O que o `filtrar` devolveu: o lote, a vista e o hash dela (os três nulos quando não há lote). */
    lote: string | null;
    vista: string | null;
    hashVisao: string | null;
  }): Promise<ResultadoAnexo>;
}

/** O que a função responde: o estado HTTP e o corpo JSON. */
export interface Resposta {
  status: number;
  corpo: unknown;
}
