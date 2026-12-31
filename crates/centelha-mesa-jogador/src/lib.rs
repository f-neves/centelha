//! O pacote de `mesa/jogador/` (tarefa 145): o combate da mesa do lado do jogador. Leva o desenho do Grid
//! (`centelha-grid-view`, feature `jogador`), a rede comum das páginas do combate (`centelha-mesa-rede`) e o que o
//! jogador pede ao servidor. O que é só do Mestre não entra: a feature `mestre` não é ligada aqui.
//!
//! A interface (`mesa_jogador_montar`) é estável entre versões: os arquivos não têm hash no nome.

pub mod follow;
pub mod open;
pub mod petition;
pub mod play;
pub mod sheet;

#[cfg(target_arch = "wasm32")]
pub mod browser;
