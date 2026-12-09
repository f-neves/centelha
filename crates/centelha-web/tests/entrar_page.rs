//! A página `entrar/` e a barra da conta (tarefa 081), sem WebAssembly e sem rede:
//!
//! - cada `id` que o pacote da conta (`centelha_conta::ids`) procura existe no HTML pronto;
//! - o link "Entrar" do menu está em toda página, com o endereço de `entrar/`;
//! - o código mínimo da barra (`account_link`, que roda em todo pacote e não leva o cliente) confere com o
//!   do cliente do Supabase: a chave do `localStorage`, o que é uma sessão, o destino do `?proximo=`;
//! - o pacote da conta não está no pacote comum (o `Cargo.toml` do `centelha-web` não o traz).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_conta::{ids, next};
use centelha_supabase::{Config, Stored, parse_stored, parse_url_params, storage_key};
use centelha_web::account_link::{
    LINK_ID, REQUIRE_LOGIN_ATTR, display_name, has_session, login_url, storage_key as bar_key,
};
use centelha_web::site::entrar_page;
use centelha_web::site::{Site, conta_meta};
use centelha_web::{SUPABASE_META_ANON, SUPABASE_META_URL};

fn content_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn page_html(path: &str) -> String {
    let site = Site::load(&content_dir(), "/centelha/").unwrap();
    site.pages()
        .into_iter()
        .find(|p| p.path == format!("{path}/index.html"))
        .unwrap_or_else(|| panic!("a página {path} não saiu"))
        .html
}

#[test]
fn every_id_the_conta_package_looks_for_is_in_the_page() {
    let html = page_html(entrar_page::PATH);
    for id in ids::ALL {
        assert_eq!(
            html.matches(&format!(" id=\"{id}\"")).count(),
            1,
            "o id {id} deve aparecer uma vez"
        );
    }
    // os dois lados escrevem os mesmos nomes
    assert_eq!(entrar_page::ids::ROOT, ids::ROOT);
    assert_eq!(entrar_page::ids::FORM, ids::FORM);
    assert_eq!(entrar_page::ids::EMAIL, ids::EMAIL);
    assert_eq!(entrar_page::ids::SEND, ids::SEND);
    assert_eq!(entrar_page::ids::NOTICE, ids::NOTICE);
    assert_eq!(entrar_page::ids::LOGGED, ids::LOGGED);
    assert_eq!(entrar_page::ids::LOGGED_EMAIL, ids::LOGGED_EMAIL);
    assert_eq!(entrar_page::ids::SIGN_OUT, ids::SIGN_OUT);
    // os dois `<meta>` da configuração
    assert_eq!(ids::META_URL, SUPABASE_META_URL);
    assert_eq!(ids::META_ANON, SUPABASE_META_ANON);
}

#[test]
fn the_page_has_the_whole_text_without_webassembly() {
    let html = page_html(entrar_page::PATH);
    for needle in [
        "<h1>Entrar</h1>",
        "Escreva o e-mail da sua conta",
        "O link vale uma vez só",
        "Enviar o link",
        "type=\"email\"",
        "role=\"status\"",
        "data-base=\"/centelha/\"",
    ] {
        assert!(html.contains(needle), "falta {needle}");
    }
    // quem já entrou fica escondido até haver sessão
    assert!(
        html.contains(&format!("id=\"{}\" hidden", ids::LOGGED))
            || html.contains(&format!("hidden id=\"{}\"", ids::LOGGED)),
        "o quadro de quem já entrou começa escondido"
    );
    // fora da busca e do índice
    assert!(html.contains("<meta name=\"robots\" content=\"noindex\">"));
    assert!(html.contains("data-pagefind-ignore=\"all\""));
    assert!(!html.contains("data-pagefind-body"));
    // o pacote da conta é carregado por esta página, no endereço do mesmo domínio, e só por ela
    assert!(
        html.contains("from \"/centelha/pkg/centelha_conta.js\""),
        "a página carrega o pacote da conta: {:?}",
        html.find("centelha_conta")
            .map(|i| &html[i.saturating_sub(120)..(i + 120).min(html.len())])
    );
    assert!(html.contains("conta_montar_entrada"));
}

#[test]
fn the_sign_in_link_is_in_every_page_with_the_address_of_the_page() {
    let site = Site::load(&content_dir(), "/centelha/").unwrap();
    let pages = site.pages();
    assert!(pages.len() > 90, "{}", pages.len());
    // as páginas de redirecionamento (`artes/`) não têm a casca, e por isso nem o menu
    let with_shell: Vec<_> = pages
        .iter()
        .filter(|p| p.html.contains("class=\"sidebar\""))
        .collect();
    assert!(with_shell.len() > 90, "{}", with_shell.len());
    assert!(
        pages.len() - with_shell.len() < 5,
        "poucas páginas sem a casca"
    );
    let without: Vec<&str> = with_shell
        .iter()
        .filter(|p| p.html.matches(&format!("id=\"{LINK_ID}\"")).count() != 1)
        .map(|p| p.path.as_str())
        .collect();
    assert!(without.is_empty(), "sem o link da conta: {without:?}");
    for p in &with_shell {
        assert!(
            p.html.contains("href=\"/centelha/entrar/\""),
            "{}: o link leva a entrar/",
            p.path
        );
        assert!(p.html.contains(">Entrar</span>"), "{}", p.path);
    }
}

#[test]
fn the_conta_package_is_not_in_the_common_package() {
    let toml =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    // `centelha-conta` só nos testes, e `centelha-supabase` só atrás da feature `supabase`
    let (before_dev, dev) = toml.split_once("[dev-dependencies]").unwrap();
    assert!(!before_dev.contains("centelha-conta"), "{before_dev}");
    assert!(dev.contains("centelha-conta"));
    assert!(
        before_dev
            .contains("centelha-supabase = { path = \"../centelha-supabase\", optional = true }")
    );
    assert!(before_dev.contains("supabase = [\"hydrate\", \"dep:centelha-supabase\"]"));
    // nenhum pacote do site liga a feature `supabase`
    let xtask = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/src/site.rs"),
    )
    .unwrap();
    assert!(!xtask.contains("feature: Some(\"supabase\")"));
}

#[test]
fn the_address_of_the_conta_package_goes_with_the_supabase_meta_and_only_then() {
    assert_eq!(conta_meta("", "/centelha/"), "");
    let meta = conta_meta("<meta name=\"x\" content=\"y\">\n", "/centelha/");
    assert_eq!(
        meta,
        "<meta name=\"centelha-conta-pkg\" content=\"/centelha/pkg/centelha_conta.js\">\n"
    );
    // o gerador sem as variáveis de build: nenhuma página aponta para o pacote
    for p in Site::load(&content_dir(), "/centelha/").unwrap().pages() {
        if std::env::var_os(centelha_web::SUPABASE_ENV_URL).is_none() {
            assert!(!p.html.contains("centelha-conta-pkg"), "{}", p.path);
        }
    }
}

// ------------------------------------------------------------ a barra confere com o cliente

#[test]
fn the_key_of_the_bar_is_the_key_of_the_client() {
    for url in [
        "https://abcd.supabase.co",
        "https://ABCD.supabase.co/",
        "https://abcd.exemplo.invalid:8443/rest",
        "http://localhost:54321",
        "https://user:senha@abcd.supabase.co",
        "https://abcd.supabase.co?x=1#y",
        "abcd.supabase.co",
        "https://[::1]:3000",
    ] {
        assert_eq!(
            bar_key(url).as_deref(),
            Some(storage_key(&Config::new(url, "anon")).as_str()),
            "{url}"
        );
    }
}

#[test]
fn what_the_bar_calls_a_session_the_client_calls_valid() {
    let with = |extra: &str| {
        format!("{{\"access_token\":\"a\",\"refresh_token\":\"r\",\"expires_at\":1{extra}}}")
    };
    let table = [
        with(""),
        with(",\"user\":{\"email\":\"a@b.co\"}"),
        "{}".to_owned(),
        "null".to_owned(),
        "[]".to_owned(),
        "\"texto\"".to_owned(),
        "não é json".to_owned(),
        String::new(),
        "{\"access_token\":\"a\",\"refresh_token\":\"r\"}".to_owned(),
        "{\"access_token\":\"a\",\"expires_at\":1}".to_owned(),
        "{\"refresh_token\":\"r\",\"expires_at\":1}".to_owned(),
    ];
    for text in table {
        let client = matches!(parse_stored(Some(&text)), Stored::Valid(_));
        assert_eq!(has_session(&text), client, "{text:?}");
    }
}

#[test]
fn the_name_of_the_bar_is_what_the_sign_up_saved() {
    let text = "{\"access_token\":\"a\",\"refresh_token\":\"r\",\"expires_at\":1,\"user\":{\"email\":\"ana@exemplo.com\",\"user_metadata\":{\"nome\":\"Ana\"}}}";
    assert_eq!(display_name(text).as_deref(), Some("Ana"));
    // a sessão que o cliente lê traz o mesmo usuário
    let Stored::Valid(s) = parse_stored(Some(text)) else {
        panic!()
    };
    assert_eq!(s.email(), Some("ana@exemplo.com"));
}

#[test]
fn the_page_that_requires_login_comes_back_through_the_destination_rule() {
    for current in [
        "/centelha/mesas/",
        "/centelha/mesas/?aba=pers",
        "/centelha/ficha/?id=a b&x=ç#topo",
        "/centelha/regras/combate/",
    ] {
        let url = login_url("/centelha/", current);
        // o `?proximo=` que a página `entrar/` lê, decodificado como o navegador decodifica
        let params = parse_url_params(&format!("https://exemplo.invalid{url}"));
        let proximo = params.get("proximo").unwrap().clone();
        assert_eq!(proximo, current, "{url}");
        assert_eq!(
            next::safe_next(Some(&proximo), "/centelha/").as_deref(),
            Some(current),
            "{current}"
        );
    }
    assert_eq!(REQUIRE_LOGIN_ATTR, "data-exigir-login");
}
