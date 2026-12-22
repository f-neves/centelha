//! O pacote de `mesa/combate/` (tarefas 135 e 136): a mesa de verdade do lado do Mestre. Leva o desenho do Grid
//! (`centelha-grid-view`, com a feature `mestre`) e, por ele, o `Board` do motor e as chamadas do servidor
//! (`board::wire`), e a rede: a função `mesa-intencao` e o canal do combate (`net`, sobre a rede comum do `centelha-mesa-rede`). Nenhuma outra página o
//! carrega: a `grid/` de demonstração segue com o pacote dela.
//!
//! A interface (`mesa_combate_montar`) é estável entre versões, como a das outras telas da mesa: os arquivos não
//! têm hash no nome.

pub mod net;

#[cfg(target_arch = "wasm32")]
pub mod browser;
