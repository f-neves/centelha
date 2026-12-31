//! O pacote da aba Criaturas da mesa (ADR 0010): a página `mesa/criaturas` o carrega no lugar do pacote da conta.
//! Ele monta a casca da mesa (`centelha_telas::mesa`) e depois a tela das Criaturas (`centelha_telas::criaturas`),
//! com a sessão do `centelha-conta-api`. Sem Leptos e sem o motor; o "Sair" da barra é JavaScript (tarefa 090) e
//! não carrega pacote nenhum.
//!
//! O mesmo pacote atende o "Adicionar à Mesa" do bestiário (tarefa 108, `criaturas_adicionar_mesa`): a página do
//! bestiário o baixa só no clique, e ele já tem o que fala com `mesa_criaturas`.
//!
//! E o combate da mesa pede a ele o card de uma criatura (ADR 0022, `criatura_card_html`), também só no clique.
//!
//! As interfaces (`criaturas_montar_mesa`, `criaturas_adicionar_mesa` e `criatura_card_html`) são estáveis entre versões, como a da conta: os arquivos não têm hash no
//! nome.

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use std::rc::Rc;

    use centelha_conta_api::browser::{document, mesas_api};
    use centelha_supabase::RosterContext;
    use wasm_bindgen::prelude::{JsValue, wasm_bindgen};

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

    /// O clique em "Adicionar à Mesa" do bestiário: a janela das mesas da pessoa para a criatura `id` (o
    /// `nome` vai no título e no aviso). Sem o projeto configurado, o aviso de que as contas não estão ligadas.
    #[wasm_bindgen]
    pub async fn criaturas_adicionar_mesa(base: String, id: String, nome: String) {
        let Some(doc) = document() else {
            return;
        };
        let api = mesas_api();
        centelha_telas::bestiario_mesa::abrir(&doc, &base, api.as_ref(), &id, &nome).await;
    }

    /// O card de leitura da criatura `id`, em HTML com todo texto escapado: o combate da mesa o mostra na caixa dele.
    /// `imagem` é o endereço da imagem da peça, com a base; vazio, a primeira da criatura.
    ///
    /// # Errors
    /// Uma frase, sem ponto final, quando a criatura não chega.
    #[wasm_bindgen]
    pub async fn criatura_card_html(
        base: String,
        id: String,
        imagem: String,
    ) -> Result<String, JsValue> {
        centelha_telas::criaturas::card_alone(&base, &id, &imagem)
            .await
            .ok_or_else(|| JsValue::from_str("o bestiário não respondeu"))
    }
}
