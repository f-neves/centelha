//! O pacote de `mesa/combate/` (tarefa 135): a mesa de verdade do lado do Mestre. Leva o desenho do Grid
//! (`centelha-grid-view`, com a feature `mesa`) e, por ele, o `Board` do motor e as chamadas do servidor
//! (`board::wire`). Nenhuma outra página o carrega: a `grid/` de demonstração segue com o pacote dela.
//!
//! A interface (`mesa_combate_montar`) é estável entre versões, como a das outras telas da mesa: os arquivos não
//! têm hash no nome.

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Monta `mesa/combate/`: o módulo da página a chama com o caminho base do site, depois de carregar o pacote.
    /// Sem o id do combate ou sem o combate de teste, a página diz o que falta e não desenha.
    #[wasm_bindgen]
    pub async fn mesa_combate_montar(base: String) {
        centelha_grid_view::web::mesa::start(&base).await;
    }
}
