//! O pacote da aba Criaturas da mesa (ADR 0010): a página `mesa/criaturas` o carrega no lugar do pacote da conta.
//! Ele monta a casca da mesa (`centelha_telas::mesa`) e depois a tela das Criaturas (`centelha_telas::criaturas`),
//! com a sessão do `centelha-conta-api`. Sem Leptos e sem o motor; o "Sair" da barra é JavaScript (tarefa 090) e
//! não carrega pacote nenhum.
//!
//! A interface (`criaturas_montar_mesa`) é estável entre versões, como a da conta: os arquivos não têm hash no
//! nome.

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use std::rc::Rc;

    use centelha_conta_api::browser::{document, mesas_api};
    use centelha_supabase::RosterContext;
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Monta a página `mesa/criaturas`: o módulo da página a chama com o caminho base do site e a aba, depois de
    /// carregar o pacote. Sem o projeto configurado ou sem a página, não faz nada.
    #[wasm_bindgen]
    pub async fn criaturas_montar_mesa(base: String, aba: String) {
        let (Some(doc), Some(api)) = (document(), mesas_api()) else {
            return;
        };
        let api = Rc::new(api);
        let Some(header) = centelha_telas::mesa::montar(&doc, &base, &aba, Rc::clone(&api)).await
        else {
            return;
        };
        let ctx = RosterContext {
            table_id: header.table.id,
            is_master: header.table.is_master,
        };
        centelha_telas::criaturas::montar(&doc, &base, ctx, api).await;
    }
}
