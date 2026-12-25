//! O pacote da aba Grupo da mesa (ADR 0010, F6): a página `mesa/grupo` o carrega no lugar do pacote da conta.
//! Ele monta a casca da mesa (`centelha_telas::mesa`) e depois o corpo do Grupo (`centelha_telas::mesa::montar_grupo`),
//! com a sessão do `centelha-conta-api`. Ao lado, sem esperar as fichas, o bloco dos combates que o Mestre mostrou
//! (`centelha_telas::combates::montar_grupo`). Sem Leptos e sem o motor: o resumo de cada ficha vem do pacote da ficha
//! resumida, que a página carrega pelo mesmo carregador de `mesas/`.
//!
//! A interface (`grupo_montar_mesa`) é estável entre versões, como a da conta: os arquivos não têm hash no nome.

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use std::rc::Rc;

    use centelha_conta_api::browser::{document, mesas_api};
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Monta a página `mesa/grupo`: o módulo da página a chama com o caminho base do site e a aba, depois de
    /// carregar o pacote. Sem o projeto configurado ou sem a página, não faz nada.
    #[wasm_bindgen]
    pub async fn grupo_montar_mesa(base: String, aba: String) {
        let (Some(doc), Some(api)) = (document(), mesas_api()) else {
            return;
        };
        let api = Rc::new(api);
        let Some(header) = centelha_telas::mesa::montar(&doc, &base, &aba, Rc::clone(&api)).await
        else {
            return;
        };
        // os combates não esperam as fichas, nem elas por eles
        {
            let (doc, base) = (doc.clone(), base.clone());
            let (id, api) = (header.table.id.clone(), Rc::clone(&api));
            wasm_bindgen_futures::spawn_local(async move {
                centelha_telas::combates::montar_grupo(&doc, &base, &id, api).await;
            });
        }
        centelha_telas::mesa::montar_grupo(&doc, &base, &header.table, api).await;
    }
}
