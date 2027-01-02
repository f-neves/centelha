// O motor da mesa (o WebAssembly de `cargo xtask mesa`) como o `Motor` do núcleo.
// A cola (`centelha_mesa.js`, `--target web`) fica fora destes arquivos: quem
// monta a função (`cargo xtask mesa --funcao`) a põe ao lado, e os testes a
// carregam do `target/mesa/pkg/`.

import type { Fichas, Motor } from "./tipos.ts";

/** O que a cola exporta (`wasm-bindgen --target web`). */
export interface Cola {
  initSync(modulo: { module: BufferSource }): unknown;
  novo_combate: Motor["novo_combate"];
  intencao: Motor["intencao"];
  intencao_vista: Motor["intencao_vista"];
  intencao_jogador_vista: Motor["intencao_jogador_vista"];
  desfazer: Motor["desfazer"];
  refazer: Motor["refazer"];
  aplicar: Motor["aplicar"];
  filtrar: Motor["filtrar"];
  aplicar_lote: Motor["aplicar_lote"];
  vista: Motor["vista"];
  numero: Motor["numero"];
  peca_do_numero: Motor["peca_do_numero"];
  mapa_jogadores: Motor["mapa_jogadores"];
  mapa_jogadores_sem_chao: Motor["mapa_jogadores_sem_chao"];
}

/** Instancia o WebAssembly uma vez e devolve as chamadas. */
export function carregarMotor(cola: Cola, bytes: BufferSource): Motor {
  cola.initSync({ module: bytes });
  return {
    novo_combate: cola.novo_combate,
    intencao: cola.intencao,
    intencao_vista: cola.intencao_vista,
    intencao_jogador_vista: cola.intencao_jogador_vista,
    desfazer: cola.desfazer,
    refazer: cola.refazer,
    aplicar: cola.aplicar,
    filtrar: cola.filtrar,
    aplicar_lote: cola.aplicar_lote,
    vista: cola.vista,
    numero: cola.numero,
    peca_do_numero: cola.peca_do_numero,
    mapa_jogadores: cola.mapa_jogadores,
    mapa_jogadores_sem_chao: cola.mapa_jogadores_sem_chao,
  };
}

/** O que a cola das fichas exporta (`centelha_fichas.js`). */
export type ColaFichas = Fichas & { initSync(modulo: { module: BufferSource }): unknown };

/**
 * Abre o módulo das fichas na primeira chamada, uma vez por isolado: quem não põe peça não o paga. A abertura que
 * falha não fica guardada, e a próxima chamada tenta de novo.
 */
export function abrirFichas(buscar: () => Promise<{ cola: ColaFichas; bytes: BufferSource }>): () => Promise<Fichas> {
  let aberto: Promise<Fichas> | null = null;
  return () => {
    aberto ??= buscar().then(({ cola, bytes }) => {
      cola.initSync({ module: bytes });
      return cola;
    }).catch((e) => {
      aberto = null;
      throw e;
    });
    return aberto;
  };
}

/** Os bytes de um texto base64 (o WebAssembly embutido na função). */
export function deBase64(texto: string): Uint8Array {
  const bruto = atob(texto);
  const bytes = new Uint8Array(bruto.length);
  for (let i = 0; i < bruto.length; i++) bytes[i] = bruto.charCodeAt(i);
  return bytes;
}
