//! O cliente do Supabase no navegador: a base da tela de entrar, sem tela nenhuma.
//!
//! Só existe com a feature `supabase` (o pacote que a ligar). Três peças:
//!
//! - [`BrowserStorage`]: o [`SessionStorage`] sobre o `localStorage`, na mesma
//!   chave e no mesmo texto do `supabase-js` do site atual (R26:
//!   `sb-<primeira parte do endereço>-auth-token`);
//! - [`page_config`]: o [`Config`] que o gerador gravou no `<head>` (os dois
//!   `<meta>` das variáveis `PUBLIC_SUPABASE_URL` e `PUBLIC_SUPABASE_ANON_KEY`);
//!   sem eles, a página não tem cliente e nada faz pedido ao Supabase;
//! - [`now_ms`]: o relógio do navegador, que o [`Auth`] pede.
//!
//! Nenhum pedido sai daqui: quem pede é a ilha que usar o [`client`].

use centelha_supabase::{
    Auth, Client, Config, FetchTransport, SessionStorage, Stored, storage_key,
};
use wasm_bindgen::prelude::wasm_bindgen;

/// O `localStorage` do navegador como armazenamento da sessão. Quando o
/// navegador o nega (modo privado, armazenamento bloqueado), ler dá nada e
/// gravar não faz nada: sem sessão, sem acesso (R22).
#[derive(Debug, Clone, Copy, Default)]
pub struct BrowserStorage;

impl BrowserStorage {
    fn local() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }
}

impl SessionStorage for BrowserStorage {
    fn get(&self, key: &str) -> Option<String> {
        Self::local()?.get_item(key).ok().flatten()
    }

    fn set(&self, key: &str, value: &str) {
        if let Some(s) = Self::local() {
            // cheio ou bloqueado: a sessão só não fica guardada
            let _ = s.set_item(key, value);
        }
    }

    fn remove(&self, key: &str) {
        if let Some(s) = Self::local() {
            let _ = s.remove_item(key);
        }
    }
}

/// O instante de agora em milissegundos (`Date.now()`), o `now_ms` do [`Auth`].
#[expect(
    clippy::cast_possible_truncation,
    reason = "Date.now() é um inteiro em milissegundos, bem dentro do i64"
)]
pub fn now_ms() -> i64 {
    js_sys::Date::now() as i64
}

/// O conteúdo de um `<meta name="...">` do `<head>`.
fn meta(name: &str) -> Option<String> {
    let document = web_sys::window()?.document()?;
    document
        .query_selector(&format!("meta[name=\"{name}\"]"))
        .ok()
        .flatten()
        .and_then(|e| e.get_attribute("content"))
}

/// O [`Config`] da página, ou nada quando o site foi montado sem as variáveis.
pub fn page_config() -> Option<Config> {
    Config::from_optional(
        meta(crate::SUPABASE_META_URL).as_deref(),
        meta(crate::SUPABASE_META_ANON).as_deref(),
    )
}

/// O cliente da página (o `fetch` do navegador), ou nada sem configuração.
pub fn client() -> Option<Client<FetchTransport>> {
    Some(Client::new(page_config()?, FetchTransport))
}

/// Quem lê, renova e apaga a sessão no `localStorage`.
pub fn auth() -> Auth<BrowserStorage> {
    Auth::new(BrowserStorage)
}

/// O `id` do usuário da sessão que está guardada no `localStorage` (ou nada, sem
/// configuração, sem sessão ou com a sessão inválida). Só lê o armazenamento:
/// não renova nem faz pedido nenhum. É a prova de que a chave e o texto são os
/// do `supabase-js` (`tools/site/supabase-session.mjs`).
#[wasm_bindgen]
pub fn supabase_stored_user_id() -> Option<String> {
    let config = page_config()?;
    let key = storage_key(&config);
    match centelha_supabase::parse_stored(BrowserStorage.get(&key).as_deref()) {
        Stored::Valid(s) => s.user_id().map(str::to_owned),
        Stored::Absent | Stored::Invalid => None,
    }
}

/// Guarda no `localStorage` a sessão que o texto traz, na chave da página (só
/// para a prova do navegador). `false` sem configuração.
#[wasm_bindgen]
pub fn supabase_store_session_for_test(text: &str) -> bool {
    let Some(config) = page_config() else {
        return false;
    };
    BrowserStorage.set(&storage_key(&config), text);
    true
}

/// A chave do `localStorage` da página, ou nada sem configuração.
#[wasm_bindgen]
pub fn supabase_storage_key() -> Option<String> {
    page_config().map(|c| storage_key(&c))
}
