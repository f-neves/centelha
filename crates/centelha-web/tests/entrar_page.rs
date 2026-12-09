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

use centelha_conta::ids;
use centelha_web::account_link::{CONTA_META, LINK_ID, REQUIRE_LOGIN_ATTR};
use centelha_web::site::entrar_page;
use centelha_web::site::{Site, account_script, conta_meta};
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
    // com o Supabase configurado, o pacote da conta é carregado por esta página, no endereço do mesmo
    // domínio, e só por ela; sem ele, a página fica parada, com o aviso, e nada é carregado
    let configured = std::env::var_os(centelha_web::SUPABASE_ENV_URL).is_some();
    if configured {
        assert!(
            html.contains("from \"/centelha/pkg/centelha_conta.js\""),
            "a página carrega o pacote da conta"
        );
        assert!(html.contains("conta_montar_entrada"));
    } else {
        assert!(
            !html.contains("centelha_conta"),
            "sem o Supabase nada é carregado"
        );
        assert!(html.contains(entrar_page::OFF_NOTICE));
        assert!(html.contains("disabled"));
    }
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

// ------------------------------------------------------------ a barra da conta

const ACCOUNT_JS: &str = include_str!("../src/site/account.js");

#[test]
fn the_script_of_the_bar_uses_the_names_of_the_page() {
    for name in [
        LINK_ID,
        REQUIRE_LOGIN_ATTR,
        CONTA_META,
        SUPABASE_META_URL,
        "entrar/?proximo=",
        "conta_sair",
    ] {
        assert!(ACCOUNT_JS.contains(name), "account.js não cita {name}");
    }
    // o script não traz o cliente: não fala com o servidor por conta própria
    for forbidden in [
        "fetch(",
        "XMLHttpRequest",
        "supabase.co",
        "apikey",
        "Authorization",
    ] {
        assert!(
            !ACCOUNT_JS.contains(forbidden),
            "account.js usa {forbidden}"
        );
    }
    // e é pequeno: a barra é código mínimo
    assert!(ACCOUNT_JS.len() < 5_000, "{} B", ACCOUNT_JS.len());
}

#[test]
fn the_script_goes_with_the_supabase_meta_and_only_then() {
    assert_eq!(account_script(""), "");
    let tag = account_script(
        "<meta name=\"x\" content=\"y\">
",
    );
    assert!(
        tag.starts_with("<script>")
            && tag.ends_with(
                "</script>
"
            )
    );
    assert!(tag.contains(ACCOUNT_JS));
    // o gerador sem as variáveis de build: nenhuma página leva o script
    if std::env::var_os(centelha_web::SUPABASE_ENV_URL).is_none() {
        for p in Site::load(&content_dir(), "/centelha/").unwrap().pages() {
            assert!(
                !p.html.contains("auth-link\").getAttribute")
                    && !p.html.contains("getElementById('auth-link')"),
                "{}",
                p.path
            );
        }
    }
}
