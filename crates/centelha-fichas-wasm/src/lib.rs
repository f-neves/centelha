//! Os números de uma peça do Grid tirados da ficha do personagem ou da criatura do bestiário, para a função do servidor pôr a peça sem o Mestre
//! digitar nada. As contas são as do `centelha-engine`, as mesmas que a ficha mostra; aqui só se escolhe o que a peça
//! pede e se passa de metros para centímetros inteiros.
//!
//! É um WebAssembly à parte do da mesa (`centelha-mesa-wasm`): o motor da ficha e os catálogos pesam, e só quem põe uma
//! peça os paga.

pub mod creature;
pub mod piece;

/// A chamada para o JavaScript.
#[cfg(target_arch = "wasm32")]
pub mod server {
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Os números da peça de uma ficha (o JSON de `personagens.ficha`): o [`crate::piece::from_sheet_json`].
    #[wasm_bindgen(js_name = numeros_da_ficha)]
    pub fn sheet_numbers(sheet_json: &str) -> String {
        crate::piece::from_sheet_json(sheet_json)
    }
    /// Os números da peça de uma criatura, pelo id dela no bestiário: o [`crate::creature::from_creature_id`].
    #[wasm_bindgen(js_name = numeros_da_criatura)]
    pub fn creature_numbers(id: &str) -> String {
        crate::creature::from_creature_id(id)
    }
}
