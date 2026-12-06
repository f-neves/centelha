//! O `<head>` leva o endereço do projeto Supabase e a chave `anon` só quando as
//! duas variáveis de build chegam: sem elas, a página sai como sempre e nada
//! faz pedido ao Supabase. Nenhum valor real: só os de brinquedo.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_web::site::supabase_meta;
use centelha_web::{SUPABASE_ENV_ANON, SUPABASE_ENV_URL, SUPABASE_META_ANON, SUPABASE_META_URL};

#[test]
fn without_both_variables_the_page_has_no_client() {
    for (url, anon) in [
        (None, None),
        (Some("https://exemplo.invalid"), None),
        (None, Some("chave-de-teste")),
        (Some(""), Some("chave-de-teste")),
        (Some("https://exemplo.invalid"), Some("   ")),
        (Some("exemplo.invalid"), Some("chave-de-teste")),
        (Some("javascript:alert(1)"), Some("chave-de-teste")),
    ] {
        assert_eq!(supabase_meta(url, anon), "", "{url:?} {anon:?}");
    }
}

#[test]
fn with_both_the_head_gets_two_meta_tags_and_nothing_else() {
    let html = supabase_meta(
        Some(" https://abcd.exemplo.invalid "),
        Some(" chave-de-teste "),
    );
    assert_eq!(
        html,
        format!(
            "<meta name=\"{SUPABASE_META_URL}\" content=\"https://abcd.exemplo.invalid\">\n\
             <meta name=\"{SUPABASE_META_ANON}\" content=\"chave-de-teste\">\n"
        )
    );
}

#[test]
fn the_values_are_escaped_for_html() {
    let html = supabase_meta(
        Some("https://a.exemplo.invalid/?x=\"<b>&y"),
        Some("k\"><script>"),
    );
    assert!(
        !html.contains("<script>") && !html.contains("<b>"),
        "{html}"
    );
    assert!(
        html.contains("&quot;") && html.contains("&lt;") && html.contains("&amp;"),
        "{html}"
    );
}

#[test]
fn the_names_are_the_ones_of_the_current_site() {
    assert_eq!(SUPABASE_ENV_URL, "PUBLIC_SUPABASE_URL");
    assert_eq!(SUPABASE_ENV_ANON, "PUBLIC_SUPABASE_ANON_KEY");
}
