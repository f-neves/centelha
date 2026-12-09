//! A conta na casca do site (tarefa 081, ADR 0009): o link "Entrar" do menu, que
//! vira "Sair · nome" quando há sessão, e a guarda de rota das páginas que exigem
//! login.
//!
//! **Código mínimo, sem o cliente do Supabase.** Este módulo está em todos os
//! pacotes WebAssembly do site, então só lê o que a sessão deixou no
//! `localStorage` (a chave e o texto do `supabase-js` do site atual, R26) e nada
//! mais: não renova, não pergunta ao servidor, não valida a assinatura (quem
//! decide o que a pessoa pode é o servidor, R22). O cliente vive no pacote da
//! conta (`centelha-conta`), que só é baixado no clique em "Sair" ou na página
//! `entrar/` (o estudo 077b: segundo pacote sob demanda).
//!
//! Diferença do site atual, de propósito: o nome vem da sessão guardada
//! (`user_metadata.nome`, o que o cadastro gravou; sem ele, a parte do e-mail
//! antes do `@`), e não de uma leitura da tabela `profiles` a cada página. Se
//! a tela de conta passar a deixar a pessoa mudar o nome, a barra precisa ler
//! o perfil (pergunta no relatório da 081).
//!
//! A guarda de rota: qualquer elemento com `data-exigir-login` na página manda
//! quem não tem sessão para `entrar/?proximo=<a página>`.

use leptos::prelude::*;
use leptos::serde_json::{Map, Value};

/// O `id` do link da conta no menu.
pub const LINK_ID: &str = "auth-link";
/// O atributo que uma página usa para exigir login (`exigirLogin` do site atual).
pub const REQUIRE_LOGIN_ATTR: &str = "data-exigir-login";
/// O `<meta name>` com o endereço do pacote da conta (o gerador o escreve junto com as do Supabase).
pub const CONTA_META: &str = "centelha-conta-pkg";
/// O texto do link sem sessão.
pub const SIGN_IN_LABEL: &str = "Entrar";

/// A chave do `localStorage` onde o `supabase-js` guarda a sessão (R26):
/// `sb-<primeira parte do nome do servidor>-auth-token`. O mesmo cálculo do
/// `centelha_supabase::storage_key` (um teste confere os dois).
#[must_use]
pub fn storage_key(url: &str) -> Option<String> {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if host.starts_with('[') {
        host
    } else {
        host.split_once(':').map_or(host, |(h, _)| h)
    };
    let first = host.to_lowercase();
    let first = first.split('.').next().unwrap_or("");
    (!url.trim().is_empty()).then(|| format!("sb-{first}-auth-token"))
}

/// O texto guardado é uma sessão? Os mesmos três campos que o `parse_stored` do
/// cliente exige (`access_token`, `refresh_token`, `expires_at`).
fn session_of(stored: &str) -> Option<Map<String, Value>> {
    match leptos::serde_json::from_str::<Value>(stored) {
        Ok(Value::Object(m))
            if ["access_token", "refresh_token", "expires_at"]
                .iter()
                .all(|k| m.contains_key(*k)) =>
        {
            Some(m)
        }
        _ => None,
    }
}

/// Há sessão guardada?
#[must_use]
pub fn has_session(stored: &str) -> bool {
    session_of(stored).is_some()
}

/// O nome que a barra mostra: `user_metadata.nome`, ou a parte do e-mail antes do `@`.
#[must_use]
pub fn display_name(stored: &str) -> Option<String> {
    let session = session_of(stored)?;
    let user = session.get("user")?;
    let text = |v: Option<&Value>| {
        v.and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    text(user.get("user_metadata").and_then(|m| m.get("nome")))
        .or_else(|| text(user.get("email")).map(|e| e.split('@').next().unwrap_or("").to_owned()))
}

/// O texto do link com sessão: `Sair · nome` (ou só `Sair`).
#[must_use]
pub fn sign_out_label(name: Option<&str>) -> String {
    match name.filter(|n| !n.is_empty()) {
        Some(n) => format!("Sair · {n}"),
        None => "Sair".to_owned(),
    }
}

/// O valor de um parâmetro da consulta como o `encodeURIComponent`: só ficam as letras, os
/// dígitos e `-_.!~*'()`.
fn encode_component(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// Para onde a guarda de rota manda quem não tem sessão: `entrar/?proximo=<a página>`.
/// `base` é o caminho base com as duas barras (`/centelha/`) e `current` o caminho com a consulta
/// da página (`/centelha/mesas/?aba=pers`).
#[must_use]
pub fn login_url(base: &str, current: &str) -> String {
    format!("{base}entrar/?proximo={}", encode_component(current))
}

/// O link "Entrar" do menu, como o gerador o escreve: HTML puro, com o endereço de `entrar/` em `href`
/// e o caminho base em `data-base`. Sem sessão fica assim; com sessão a ilha [`AuthLinkInit`] o
/// troca por "Sair · nome".
#[component]
pub fn AuthLink(base: String, href: String) -> impl IntoView {
    view! {
        <a id=LINK_ID href=href data-base=base>
            <span class="num">"◆"</span>
            <span class="auth-label">{SIGN_IN_LABEL}</span>
        </a>
        <AuthLinkInit/>
    }
}

/// Lê a sessão guardada ao hidratar: com ela, o link vira "Sair · nome" e o clique carrega o pacote da
/// conta, sai e volta ao início do site; numa página que exige login (`data-exigir-login`), sem ela,
/// vai para `entrar/?proximo=<a página>`. A ilha não escreve HTML (nenhuma props): mexe no link que o
/// gerador escreveu, e o texto de quem não tem sessão não muda.
#[island]
pub fn AuthLinkInit() -> impl IntoView {
    Effect::new(move |_| browser::init());
}

/// Fora do navegador a ilha não faz nada.
#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn init() {}
}

/// O que o link e a guarda fazem no navegador.
#[cfg(feature = "hydrate")]
mod browser {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::prelude::Closure;
    use wasm_bindgen_futures::{JsFuture, spawn_local};

    use super::{
        CONTA_META, LINK_ID, REQUIRE_LOGIN_ATTR, display_name, has_session, login_url,
        sign_out_label, storage_key,
    };

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    /// O conteúdo de um `<meta name="...">` do `<head>`.
    fn meta(name: &str) -> Option<String> {
        document()?
            .query_selector(&format!("meta[name=\"{name}\"]"))
            .ok()
            .flatten()
            .and_then(|e| e.get_attribute("content"))
    }

    fn storage() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok().flatten()
    }

    /// A chave e o texto da sessão guardada, se houver (e o site tiver o Supabase configurado).
    fn stored() -> Option<(String, String)> {
        let key = storage_key(&meta(crate::SUPABASE_META_URL)?)?;
        let text = storage()?.get_item(&key).ok().flatten()?;
        Some((key, text))
    }

    fn label_of(link: &web_sys::Element) -> Option<web_sys::Element> {
        link.query_selector(".auth-label").ok().flatten()
    }

    /// Lê a sessão: ajusta o link e, numa página que exige login, manda para `entrar/` quem não tem.
    pub(super) fn init() {
        let Some(link) = document().and_then(|d| d.get_element_by_id(LINK_ID)) else {
            return;
        };
        let base = link
            .get_attribute("data-base")
            .unwrap_or_else(|| "/".to_owned());
        if let Some((_, text)) = stored().filter(|(_, text)| has_session(text)) {
            if let Some(label) = label_of(&link) {
                label.set_text_content(Some(&sign_out_label(display_name(&text).as_deref())));
            }
            let _ = link.set_attribute("href", "#");
            let target = link.clone();
            let on_click = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                e.prevent_default();
                sign_out(base.clone(), target.clone());
            });
            let _ =
                link.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
            on_click.forget();
            return;
        }
        let requires = document()
            .and_then(|d| {
                d.query_selector(&format!("[{REQUIRE_LOGIN_ATTR}]"))
                    .ok()
                    .flatten()
            })
            .is_some();
        if requires
            && meta(crate::SUPABASE_META_URL).is_some()
            && let Some(location) = web_sys::window().map(|w| w.location())
        {
            let here = format!(
                "{}{}",
                location.pathname().unwrap_or_default(),
                location.search().unwrap_or_default()
            );
            let _ = location.replace(&login_url(&base, &here));
        }
    }

    /// Carrega o pacote da conta (`import()` no clique), sai e volta ao início do site. Sem o pacote
    /// (o `<meta>` falta), apaga a sessão daqui e volta do mesmo jeito.
    fn sign_out(base: String, link: web_sys::Element) {
        let before = label_of(&link).and_then(|l| l.text_content());
        if let Some(label) = label_of(&link) {
            label.set_text_content(Some("Saindo…"));
        }
        spawn_local(async move {
            let message = if let Some(url) = meta(CONTA_META) {
                run_sign_out(&url).await
            } else {
                if let (Some((key, _)), Some(storage)) = (stored(), storage()) {
                    let _ = storage.remove_item(&key);
                }
                String::new()
            };
            if message.is_empty() {
                if let Some(w) = web_sys::window() {
                    let _ = w.location().assign(&base);
                }
            } else {
                if let Some(label) = label_of(&link) {
                    label.set_text_content(before.as_deref());
                }
                let _ = link.set_attribute("title", &message);
            }
        });
    }

    const LOAD_FAILED: &str = "Não foi possível carregar a conta. Tente de novo.";

    /// `import(url)`, `init()` e `conta_sair()`; devolve o texto de um problema, ou nada quando saiu.
    async fn run_sign_out(url: &str) -> String {
        let import = js_sys::Function::new_with_args(
            "u",
            "return import(u).then(async (m) => { await m.default(); return m.conta_sair(); })",
        );
        let promise = import
            .call1(&wasm_bindgen::JsValue::NULL, &url.into())
            .ok()
            .and_then(|p| p.dyn_into::<js_sys::Promise>().ok());
        let Some(promise) = promise else {
            return LOAD_FAILED.to_owned();
        };
        match JsFuture::from(promise).await {
            Ok(v) => v.as_string().unwrap_or_default(),
            Err(_) => LOAD_FAILED.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_the_one_of_the_site() {
        assert_eq!(
            storage_key("https://abcd.supabase.co").as_deref(),
            Some("sb-abcd-auth-token")
        );
        assert_eq!(storage_key(""), None);
        assert_eq!(storage_key("   "), None);
    }

    #[test]
    fn the_label_is_the_name_after_the_dot() {
        assert_eq!(sign_out_label(Some("Ana")), "Sair · Ana");
        assert_eq!(sign_out_label(Some("")), "Sair");
        assert_eq!(sign_out_label(None), "Sair");
    }

    #[test]
    fn the_login_url_carries_the_page_encoded() {
        assert_eq!(
            login_url("/centelha/", "/centelha/mesas/?aba=pers"),
            "/centelha/entrar/?proximo=%2Fcentelha%2Fmesas%2F%3Faba%3Dpers"
        );
        assert_eq!(
            login_url("/", "/ficha/?id=a b&x=ç"),
            "/entrar/?proximo=%2Fficha%2F%3Fid%3Da%20b%26x%3D%C3%A7"
        );
    }

    #[test]
    fn the_name_comes_from_the_session() {
        let with = |user: &str| {
            format!(
                "{{\"access_token\":\"a\",\"refresh_token\":\"r\",\"expires_at\":1,\"user\":{user}}}"
            )
        };
        assert_eq!(
            display_name(&with(
                r#"{"email":"ana@x.com","user_metadata":{"nome":" Ana Lú "}}"#
            ))
            .as_deref(),
            Some("Ana Lú")
        );
        assert_eq!(
            display_name(&with(
                r#"{"email":"ana@x.com","user_metadata":{"nome":""}}"#
            ))
            .as_deref(),
            Some("ana")
        );
        assert_eq!(
            display_name(&with(r#"{"email":"ana@x.com"}"#)).as_deref(),
            Some("ana")
        );
        assert_eq!(display_name(&with(r#"{"id":"u1"}"#)), None);
        assert_eq!(display_name(&with("null")), None);
        assert_eq!(display_name("{}"), None);
        assert_eq!(display_name("não é json"), None);
    }
}
