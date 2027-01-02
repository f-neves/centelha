//! O pacote dos mapas do Mestre (ADR 0023): a página `mesa/mapas/` o carrega. Ele monta a casca da mesa
//! (`centelha_telas::mesa`) e depois a lista "Meus mapas" (`centelha_telas::mapas`), com a sessão do `centelha-conta-api`.
//! Leva o leitor de mapas do motor, para conferir o que entra e o que vira combate; o resto do motor, não.
//!
//! O nome da entrada (`mapas_montar_mesa`) e a função do Escudo (`mapas_para_combate`) não mudam entre versões, como as da conta: os arquivos não têm hash no nome.

#[cfg(target_arch = "wasm32")]
pub mod browser {
    use std::rc::Rc;

    use centelha_conta_api::browser::{document, mesas_api};
    use wasm_bindgen::prelude::wasm_bindgen;

    /// Monta a página: o módulo dela a chama com o caminho base do site e a aba, depois de carregar o pacote. Sem o projeto
    /// configurado, não faz nada; sem sessão ou sem a mesa, quem responde é a casca.
    #[wasm_bindgen]
    pub async fn mapas_montar_mesa(base: String, aba: String) {
        let (Some(doc), Some(api)) = (document(), mesas_api()) else {
            return;
        };
        let api = Rc::new(api);
        if let Some(header) = centelha_telas::mesa::montar(&doc, &base, &aba, Rc::clone(&api)).await
        {
            centelha_telas::mapas::montar(&doc, &base, &header.table, api).await;
        }
    }

    /// O mapa do combate que sai do desenho guardado: o Escudo a chama para oferecer só os mapas que servem, e para abrir o
    /// combate num deles. O texto sai sem o nome do mapa.
    ///
    /// # Errors
    ///
    /// A frase da recusa.
    #[wasm_bindgen]
    pub fn mapas_para_combate(texto: &str) -> Result<String, String> {
        centelha_telas::mapas::combat_map(texto)
    }
}
