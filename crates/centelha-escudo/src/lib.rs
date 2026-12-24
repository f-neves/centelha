//! O pacote do Escudo do mestre (ADR 0010, F8): a página `mesa` o carrega no lugar do pacote da conta. Ele monta a
//! casca da mesa (`centelha_telas::mesa`) e depois o corpo do Escudo (`centelha_telas::escudo`), com a sessão do
//! `centelha-conta-api`. Sem Leptos e sem o motor: o resumo de cada ficha vem do pacote da ficha resumida, que a
//! página carrega pelo mesmo carregador de `mesas/`.
//!
//! A interface (`escudo_montar_mesa`) é estável entre versões, como a da conta: os arquivos não têm hash no nome.

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use std::rc::Rc;

    use centelha_conta_api::browser::{document, mesas_api};
    use centelha_supabase::ShieldContext;
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Monta a página `mesa`: o módulo da página a chama com o caminho base do site e a aba, depois de carregar o
    /// pacote. Sem o projeto configurado ou sem a página, não faz nada; o corpo só se monta para o mestre.
    #[wasm_bindgen]
    pub async fn escudo_montar_mesa(base: String, aba: String) {
        let (Some(doc), Some(api)) = (document(), mesas_api()) else {
            return;
        };
        let api = Rc::new(api);
        let Some(header) = centelha_telas::mesa::montar(&doc, &base, &aba, Rc::clone(&api)).await
        else {
            return;
        };
        let table = header.table;
        // os combates não esperam o resto do Escudo, nem ele por eles
        {
            let (doc, base) = (doc.clone(), base.clone());
            let (id, api) = (table.id.clone(), Rc::clone(&api));
            wasm_bindgen_futures::spawn_local(async move {
                centelha_telas::combates::montar(&doc, &base, id, api).await;
            });
        }
        let ctx = ShieldContext {
            table_id: table.id,
            base: base.clone(),
        };
        centelha_telas::escudo::montar(&doc, &base, ctx, table.reveal, api).await;
    }
}
