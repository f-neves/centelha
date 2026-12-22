// O motor da mesa (o WebAssembly de `cargo xtask mesa`) como o `Motor` do núcleo.
// A cola (`centelha_mesa.js`, `--target web`) fica fora destes arquivos: quem
// monta a função (`cargo xtask mesa --funcao`) a põe ao lado, e os testes a
// carregam do `target/mesa/pkg/`.

import type { Motor } from "./tipos.ts";

/** O que a cola exporta (`wasm-bindgen --target web`). */
export interface Cola {
  initSync(modulo: { module: BufferSource }): unknown;
  novo_combate: Motor["novo_combate"];
  intencao: Motor["intencao"];
  intencao_jogador: Motor["intencao_jogador"];
  desfazer: Motor["desfazer"];
  refazer: Motor["refazer"];
  aplicar: Motor["aplicar"];
  filtrar: Motor["filtrar"];
  aplicar_lote: Motor["aplicar_lote"];
  vista: Motor["vista"];
  numero: Motor["numero"];
  mapa_jogadores: Motor["mapa_jogadores"];
}

/** Instancia o WebAssembly uma vez e devolve as chamadas. */
export function carregarMotor(cola: Cola, bytes: BufferSource): Motor {
  cola.initSync({ module: bytes });
  return {
    novo_combate: cola.novo_combate,
    intencao: cola.intencao,
    intencao_jogador: cola.intencao_jogador,
    desfazer: cola.desfazer,
    refazer: cola.refazer,
    aplicar: cola.aplicar,
    filtrar: cola.filtrar,
    aplicar_lote: cola.aplicar_lote,
    vista: cola.vista,
    numero: cola.numero,
    mapa_jogadores: cola.mapa_jogadores,
  };
}

/** Os bytes de um texto base64 (o WebAssembly embutido na função). */
export function deBase64(texto: string): Uint8Array {
  const bruto = atob(texto);
  const bytes = new Uint8Array(bruto.length);
  for (let i = 0; i < bruto.length; i++) bytes[i] = bruto.charCodeAt(i);
  return bytes;
}
