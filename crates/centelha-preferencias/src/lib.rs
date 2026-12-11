//! O pacote de `configuracoes/` (ADR 0010, F12, tarefa 105): a página das preferências de leitura o carrega no
//! lugar do pacote da conta. A página é de todo leitor (R25), e quem a abre sem conta é o caso comum: este pacote
//! leva só a tela (`centelha_telas::preferencias`) e a sessão para ler e gravar `profiles.config`, sem as telas
//! da conta e da mesa.
//!
//! A interface (`preferencias_montar`) é estável entre versões, como a da conta: os arquivos não têm hash no nome.

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use centelha_conta_api::browser::{document, mesas_api};
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Monta `configuracoes/`: o módulo da página a chama com o caminho base do site, depois de carregar o pacote.
    /// Sem o Supabase configurado, a tela funciona do mesmo jeito e as preferências ficam neste aparelho.
    #[wasm_bindgen]
    pub async fn preferencias_montar(base: String) {
        let Some(doc) = document() else {
            return;
        };
        centelha_telas::preferencias::montar(&doc, &base, mesas_api()).await;
    }
}
