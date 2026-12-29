//! A página `entrar/` e a barra da conta (tarefa 081), sem WebAssembly e sem rede:
//!
//! - cada `id` que o pacote da conta (`centelha_conta_api::ids`) procura existe no HTML pronto;
//! - o link "Entrar" do menu está em toda página com casca, com o endereço de `entrar/` e a marca da barra;
//! - o script da barra (`assets/account.js`) é o mesmo que o gerador grava, é pequeno e não fala com o servidor;
//! - o pacote da conta não está no pacote comum (o `Cargo.toml` do `centelha-web` não o traz) e as páginas
//!   protegidas (`LOGIN_REQUIRED`) levam a marca e só elas.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_conta_api::ids;
use centelha_web::account_link::{BAR_MARK, LINK_ID, REQUIRE_LOGIN_META};
use centelha_web::site::entrar_page;
use centelha_web::site::{
    LOGIN_REQUIRED, Site, account_script, login_required_meta, login_required_meta_in,
};
use centelha_web::{SUPABASE_META_ANON, SUPABASE_META_URL};

const ACCOUNT_JS: &str = include_str!("../src/site/account.js");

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
    assert_eq!(entrar_page::ids::PASSWORD_FORM, ids::PASSWORD_FORM);
    assert_eq!(entrar_page::ids::PASSWORD_EMAIL, ids::PASSWORD_EMAIL);
    assert_eq!(entrar_page::ids::PASSWORD, ids::PASSWORD);
    assert_eq!(entrar_page::ids::PASSWORD_SEND, ids::PASSWORD_SEND);
    assert_eq!(entrar_page::ids::PASSWORD_TOGGLE, ids::PASSWORD_TOGGLE);
    assert_eq!(entrar_page::ids::FORGOT, ids::FORGOT);
    assert_eq!(entrar_page::ids::SIGN_UP_FORM, ids::SIGN_UP_FORM);
    assert_eq!(entrar_page::ids::SIGN_UP_NAME, ids::SIGN_UP_NAME);
    assert_eq!(
        entrar_page::ids::SIGN_UP_NAME_ERROR,
        ids::SIGN_UP_NAME_ERROR
    );
    assert_eq!(entrar_page::ids::SIGN_UP_EMAIL, ids::SIGN_UP_EMAIL);
    assert_eq!(
        entrar_page::ids::SIGN_UP_EMAIL_ERROR,
        ids::SIGN_UP_EMAIL_ERROR
    );
    assert_eq!(entrar_page::ids::SIGN_UP_PASSWORD, ids::SIGN_UP_PASSWORD);
    assert_eq!(
        entrar_page::ids::SIGN_UP_PASSWORD_TOGGLE,
        ids::SIGN_UP_PASSWORD_TOGGLE
    );
    assert_eq!(
        entrar_page::ids::SIGN_UP_PASSWORD_ERROR,
        ids::SIGN_UP_PASSWORD_ERROR
    );
    assert_eq!(entrar_page::ids::SIGN_UP_CONFIRM, ids::SIGN_UP_CONFIRM);
    assert_eq!(
        entrar_page::ids::SIGN_UP_CONFIRM_TOGGLE,
        ids::SIGN_UP_CONFIRM_TOGGLE
    );
    assert_eq!(
        entrar_page::ids::SIGN_UP_CONFIRM_ERROR,
        ids::SIGN_UP_CONFIRM_ERROR
    );
    assert_eq!(entrar_page::ids::SIGN_UP_SEND, ids::SIGN_UP_SEND);
    assert_eq!(entrar_page::ids::SIGN_UP_NOTICE, ids::SIGN_UP_NOTICE);
    assert_eq!(
        entrar_page::ids::SIGN_UP_REGISTERED,
        ids::SIGN_UP_REGISTERED
    );
    assert_eq!(
        entrar_page::ids::SIGN_UP_TO_SIGN_IN,
        ids::SIGN_UP_TO_SIGN_IN
    );
    assert_eq!(entrar_page::ids::SIGN_UP_TO_FORGOT, ids::SIGN_UP_TO_FORGOT);
    assert_eq!(
        entrar_page::ids::NEW_PASSWORD_TOGGLE,
        ids::NEW_PASSWORD_TOGGLE
    );
    assert_eq!(
        entrar_page::ids::NEW_PASSWORD_CONFIRM_TOGGLE,
        ids::NEW_PASSWORD_CONFIRM_TOGGLE
    );
    assert_eq!(entrar_page::ids::CODE_FORM, ids::CODE_FORM);
    assert_eq!(entrar_page::ids::CODE, ids::CODE);
    assert_eq!(entrar_page::ids::CODE_SEND, ids::CODE_SEND);
    assert_eq!(entrar_page::ids::NOTICE, ids::NOTICE);
    assert_eq!(entrar_page::ids::LOGGED, ids::LOGGED);
    assert_eq!(entrar_page::ids::LOGGED_EMAIL, ids::LOGGED_EMAIL);
    assert_eq!(entrar_page::ids::SIGN_OUT, ids::SIGN_OUT);
    assert_eq!(entrar_page::ids::SET_PASSWORD_FORM, ids::SET_PASSWORD_FORM);
    assert_eq!(
        entrar_page::ids::SET_PASSWORD_USERNAME,
        ids::SET_PASSWORD_USERNAME
    );
    assert_eq!(entrar_page::ids::NEW_PASSWORD, ids::NEW_PASSWORD);
    assert_eq!(
        entrar_page::ids::NEW_PASSWORD_CONFIRM,
        ids::NEW_PASSWORD_CONFIRM
    );
    assert_eq!(entrar_page::ids::SET_PASSWORD_SEND, ids::SET_PASSWORD_SEND);
    assert_eq!(
        entrar_page::ids::SET_PASSWORD_NOTICE,
        ids::SET_PASSWORD_NOTICE
    );
    // os dois `<meta>` da configuração
    assert_eq!(ids::META_URL, SUPABASE_META_URL);
    assert_eq!(ids::META_ANON, SUPABASE_META_ANON);
}

#[test]
fn the_page_has_the_whole_text_without_webassembly() {
    let html = page_html(entrar_page::PATH);
    for needle in [
        "<h1>Entrar</h1>",
        "Área de contas ainda não configurada.",
        "Falta ligar o Supabase (banco + login). Veja ",
        "<code>supabase/README.md</code>",
        "Escreva o e-mail da sua conta",
        "O link vale uma vez só",
        "Enviar o link",
        "Ou digite o código que veio no mesmo e-mail",
        "autocomplete=\"one-time-code\"",
        "inputmode=\"numeric\"",
        "Entrar com o código",
        "Entrar com senha",
        "autocomplete=\"current-password\"",
        "autocomplete=\"new-password\"",
        "Com a senha, você entra em qualquer aparelho sem precisar do link.",
        "Salvar senha",
        "Esqueci a senha",
        "Esqueceu a senha? Escreva o e-mail acima e toque em Esqueci a senha",
        "type=\"email\"",
        "role=\"status\"",
        "data-base=\"/centelha/\"",
    ] {
        assert!(html.contains(needle), "falta {needle}");
    }
    // como no atual: o aviso sai escondido e o formulário à vista; o módulo troca sem a configuração
    // o formulário do código sai escondido (volta com SMTP próprio); o da senha, à vista
    for (id, hidden) in [
        ("auth-setup", true),
        ("auth-forms", false),
        (ids::CODE_FORM, true),
        (ids::PASSWORD_FORM, false),
    ] {
        let (_, tail) = html.split_once(&format!("id=\"{id}\"")).unwrap();
        let (attrs, _) = tail.split_once('>').unwrap();
        assert_eq!(attrs.contains(" hidden"), hidden, "{id}: {attrs}");
    }
    // cada senha tem o botão Mostrar ao lado, oculta no começo, apontando para o campo dela;
    // o Esqueci a senha e os três botões não enviam o formulário
    for (toggle, field) in [
        (ids::PASSWORD_TOGGLE, ids::PASSWORD),
        (ids::NEW_PASSWORD_TOGGLE, ids::NEW_PASSWORD),
        (ids::NEW_PASSWORD_CONFIRM_TOGGLE, ids::NEW_PASSWORD_CONFIRM),
    ] {
        let (head, tail) = html.split_once(&format!("id=\"{toggle}\"")).unwrap();
        let start = head.rfind("<button").unwrap();
        let end = tail.find("</button>").unwrap();
        let button = format!("{}id=\"{toggle}\"{}", &head[start..], &tail[..end]);
        for needle in [
            "type=\"button\"".to_owned(),
            format!("aria-controls=\"{field}\""),
            "aria-pressed=\"false\"".to_owned(),
            format!("aria-label=\"{}\"", ids::SHOW_PASSWORD_ARIA),
            ids::SHOW_PASSWORD_LABEL.to_owned(),
        ] {
            assert!(
                button.contains(&needle),
                "{toggle}: falta {needle} em {button}"
            );
        }
        let (_, after_field) = html.split_once(&format!("id=\"{field}\"")).unwrap();
        assert!(
            after_field.contains(toggle),
            "{toggle} vem depois de {field}"
        );
    }
    let (head, _) = html.split_once(&format!("id=\"{}\"", ids::FORGOT)).unwrap();
    assert!(head[head.rfind("<button").unwrap()..].contains("type=\"button\""));
    for field in [ids::PASSWORD, ids::NEW_PASSWORD, ids::NEW_PASSWORD_CONFIRM] {
        let (head, _) = html.split_once(&format!("id=\"{field}\"")).unwrap();
        assert!(
            head[head.rfind("<input").unwrap()..].contains("type=\"password\""),
            "{field} começa oculta"
        );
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
    // o pacote da conta é carregado por esta página (e só quando o Supabase está configurado na página),
    // no endereço do mesmo domínio; o módulo acerta a visibilidade de acordo com a configuração
    assert!(
        html.contains("import(\"/centelha/pkg/centelha_conta.js\")"),
        "a página carrega o pacote da conta: {:?}",
        html.find("centelha_conta")
            .map(|i| &html[i.saturating_sub(160)..(i + 120).min(html.len())])
    );
    assert!(html.contains("conta_montar_entrada"));
    assert!(html.contains("meta[name=\"centelha-supabase-url\"]"));
    assert!(html.contains("getElementById(\"auth-setup\").hidden = configured"));
    assert!(html.contains("getElementById(\"auth-forms\").hidden = !configured"));
}

/// O trecho do HTML da marca que abre o elemento de `id` até o `>` dela.
fn tag_of<'a>(html: &'a str, id: &str) -> &'a str {
    let (head, tail) = html.split_once(&format!("id=\"{id}\"")).unwrap();
    let start = head.rfind('<').unwrap();
    let end = tail.find('>').unwrap();
    &html[start..head.len() + format!("id=\"{id}\"").len() + end]
}

#[test]
fn the_sign_up_form_is_on_the_page_with_labels_and_errors_tied_to_each_field() {
    let html = page_html(entrar_page::PATH);
    for needle in [
        "<h2>Criar conta</h2>",
        "Para quem ainda não tem conta.",
        ">Nome</label>",
        ">Repita a senha</label>",
        "autocomplete=\"name\"",
    ] {
        assert!(html.contains(needle), "falta {needle}");
    }
    // o formulário vem depois do de entrar com senha, à vista, e não valida pelo navegador
    let form = tag_of(&html, ids::SIGN_UP_FORM);
    assert!(
        form.contains("novalidate") && !form.contains("hidden"),
        "{form}"
    );
    assert!(html.find(ids::PASSWORD_FORM).unwrap() < html.find(ids::SIGN_UP_FORM).unwrap());
    // cada campo tem o rótulo e o erro dele, escondido, ligado por aria-describedby
    for (field, error, kind, autocomplete) in [
        (ids::SIGN_UP_NAME, ids::SIGN_UP_NAME_ERROR, "text", "name"),
        (
            ids::SIGN_UP_EMAIL,
            ids::SIGN_UP_EMAIL_ERROR,
            "email",
            "email",
        ),
        (
            ids::SIGN_UP_PASSWORD,
            ids::SIGN_UP_PASSWORD_ERROR,
            "password",
            "new-password",
        ),
        (
            ids::SIGN_UP_CONFIRM,
            ids::SIGN_UP_CONFIRM_ERROR,
            "password",
            "new-password",
        ),
    ] {
        let input = tag_of(&html, field);
        for needle in [
            format!("type=\"{kind}\""),
            format!("autocomplete=\"{autocomplete}\""),
            format!("aria-describedby=\"{error}\""),
        ] {
            assert!(
                input.contains(&needle),
                "{field}: falta {needle} em {input}"
            );
        }
        assert!(
            html.contains(&format!("for=\"{field}\"")),
            "{field} sem rótulo"
        );
        assert!(
            tag_of(&html, error).contains("hidden"),
            "{error} começa escondido"
        );
    }
    // as duas senhas têm o Mostrar, e os botões que não enviam são type=button
    for (toggle, field) in [
        (ids::SIGN_UP_PASSWORD_TOGGLE, ids::SIGN_UP_PASSWORD),
        (ids::SIGN_UP_CONFIRM_TOGGLE, ids::SIGN_UP_CONFIRM),
    ] {
        let button = tag_of(&html, toggle);
        assert!(
            button.contains(&format!("aria-controls=\"{field}\"")),
            "{button}"
        );
        assert!(button.contains("type=\"button\""), "{button}");
    }
    assert!(tag_of(&html, ids::SIGN_UP_SEND).contains("type=\"submit\""));
    assert!(tag_of(&html, ids::SIGN_UP_NOTICE).contains("role=\"status\""));
    // os caminhos do e-mail que já tem conta saem escondidos
    assert!(tag_of(&html, ids::SIGN_UP_REGISTERED).contains("hidden"));
    for b in [ids::SIGN_UP_TO_SIGN_IN, ids::SIGN_UP_TO_FORGOT] {
        assert!(tag_of(&html, b).contains("type=\"button\""), "{b}");
    }
}

#[test]
fn the_sign_in_link_is_in_every_page_with_the_address_of_the_page() {
    let site = Site::load(&content_dir(), "/centelha/").unwrap();
    let pages = site.pages();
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
        // a marca que a prova de hidratação procura
        assert!(
            p.html.contains(&format!("data-conta=\"{BAR_MARK}\"")),
            "{}: a barra leva a marca",
            p.path
        );
        // o script da conta, em toda página com casca
        assert!(p.html.contains(&account_script("/centelha/")), "{}", p.path);
    }
}

#[test]
fn the_script_of_the_bar_is_small_and_talks_to_the_server_only_to_sign_out_and_read_preferences() {
    for name in [
        LINK_ID,
        REQUIRE_LOGIN_META,
        SUPABASE_META_URL,
        "entrar/?proximo=",
        "data-sessao",
        "/auth/v1/logout?scope=global",
        "/auth/v1/token?grant_type=refresh_token",
    ] {
        assert!(ACCOUNT_JS.contains(name), "account.js não cita {name}");
    }
    // o Sair é em JavaScript (tarefa 090): o script não baixa o pacote da conta nem usa o cliente do Supabase
    for forbidden in ["import(", "conta_sair", "XMLHttpRequest", "supabase.co"] {
        assert!(
            !ACCOUNT_JS.contains(forbidden),
            "account.js usa {forbidden}"
        );
    }
    // três `fetch`: os dois do Sair (renovar e avisar) e, ao abrir a página com sessão, a leitura das preferências
    // da conta (tarefa 105), que só lê o `config` e nunca renova a sessão
    assert_eq!(ACCOUNT_JS.matches("fetch(").count(), 3);
    assert!(ACCOUNT_JS.contains("/rest/v1/profiles?select=config&id=eq."));
    // e é pequeno: a barra é código mínimo (a tarefa 105 somou a função de aplicar as preferências e a leitura; e as paletas, uma linha; o arquivo tem uns 16.000 caracteres)
    assert!(ACCOUNT_JS.len() < 16_500, "{} B", ACCOUNT_JS.len());
    assert_eq!(
        account_script("/centelha/"),
        "<script src=\"/centelha/assets/account.js\" defer></script>\n"
    );
}

#[test]
fn the_script_file_is_written_with_the_site() {
    let out = std::env::temp_dir().join(format!("centelha-entrar-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    Site::load(&content_dir(), "/centelha/")
        .unwrap()
        .write(&out)
        .unwrap();
    let written = std::fs::read_to_string(out.join("assets/account.js")).unwrap();
    assert_eq!(written, ACCOUNT_JS);
    let _ = std::fs::remove_dir_all(&out);
}

#[test]
fn only_the_pages_that_require_login_carry_the_mark() {
    let site = Site::load(&content_dir(), "/centelha/").unwrap();
    for p in site.pages() {
        let dir = p
            .path
            .trim_end_matches("index.html")
            .trim_end_matches('/')
            .to_owned();
        let marked = p.html.contains(&format!("name=\"{REQUIRE_LOGIN_META}\""));
        assert_eq!(marked, LOGIN_REQUIRED.contains(&dir.as_str()), "{}", p.path);
    }
    assert_eq!(login_required_meta("regras/combate"), "");
    // a lista de verdade está vazia hoje: a regra se prova sobre uma lista dada
    let list = ["mesas", "ficha-salva"];
    for page in list {
        assert_eq!(
            login_required_meta_in(&list, page),
            format!(
                "<meta name=\"{REQUIRE_LOGIN_META}\" content=\"1\">
"
            )
        );
    }
    assert_eq!(login_required_meta_in(&list, "regras/combate"), "");
    assert_eq!(login_required_meta_in(&[], "mesas"), "");
    for page in LOGIN_REQUIRED {
        assert_eq!(
            login_required_meta(page),
            format!("<meta name=\"{REQUIRE_LOGIN_META}\" content=\"1\">\n")
        );
    }
}

#[test]
fn the_conta_package_is_not_in_the_common_package() {
    let toml =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).unwrap();
    // `centelha-conta` só nos testes, e nenhuma dependência do `centelha-supabase` nem feature `supabase`
    let (before_dev, dev) = toml.split_once("[dev-dependencies]").unwrap();
    assert!(!before_dev.contains("centelha-conta"), "{before_dev}");
    assert!(dev.contains("centelha-conta"));
    assert!(!before_dev.contains("centelha-supabase"), "{before_dev}");
    assert!(!before_dev.contains("supabase = ["), "{before_dev}");
    // nenhum pacote do site liga a feature `supabase`
    let xtask = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../xtask/src/site.rs"),
    )
    .unwrap();
    assert!(!xtask.contains("feature: Some(\"supabase\")"));
}
