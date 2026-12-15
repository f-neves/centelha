//! O texto da entrada por link (R41): cada recusa do servidor que o `auth-js`
//! devolveu no `session.json` (cenários `link:pedir:*`) vira o problema e a
//! mensagem em português que a tela mostra, e o retorno do link com erro vira a
//! mensagem de link vencido. Os textos são novos do Rust (o site atual não tem
//! entrada por link): este teste os fixa. Sem rede.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_supabase::{
    AuthError, AuthErrorKind, Config, LoginCodeProblem, LoginLinkProblem,
    classify_login_code_error, classify_login_link_error, code_is_plausible, login_code_message,
    login_link_message, login_link_sent_message, login_link_url_error, sign_in_with_otp_request,
    verify_otp_request,
};
use serde_json::Value;

fn reference() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/session.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn error_of(want: &Value) -> AuthError {
    let kind = match want["name"].as_str().unwrap() {
        "AuthApiError" => AuthErrorKind::Api,
        "AuthRetryableFetchError" => AuthErrorKind::RetryableFetch,
        "AuthUnknownError" => AuthErrorKind::Unknown,
        other => panic!("{other}"),
    };
    AuthError {
        kind,
        message: want["message"].as_str().unwrap_or("").to_owned(),
        status: want["status"].as_u64().map(|s| s as u16),
        code: want["code"].as_str().map(str::to_owned),
    }
}

#[test]
fn every_refusal_of_the_server_has_a_message_in_portuguese() {
    use LoginLinkProblem::*;
    let r = reference();
    let expected: &[(&str, LoginLinkProblem)] = &[
        ("limite-por-endereco", TooSoon { seconds: Some(52) }),
        ("limite-por-endereco-60", TooSoon { seconds: Some(60) }),
        ("limite-do-projeto", ProjectLimit),
        ("limite-sem-codigo", ProjectLimit),
        ("endereco-invalido", AddressRefused),
        ("endereco-nao-autorizado", AddressRefused),
        ("formato-invalido", AddressRefused),
        ("conta-nao-existe", UnknownAccount),
        ("usuario-nao-achado", UnknownAccount),
        ("sem-codigo-conta-nao-existe", UnknownAccount),
        ("servidor-500", Other),
        ("servidor-502-html", Other),
        ("rede", Unreachable),
        ("corpo-texto", Unreachable),
        ("recusa-sem-json", Other),
    ];
    let mut seen = 0;
    for (name, problem) in expected {
        let case = r["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == format!("link:pedir:{name}"))
            .unwrap_or_else(|| panic!("falta o cenário {name}"));
        let e = error_of(&case["steps"][0]["out"]["otpError"]);
        assert_eq!(classify_login_link_error(&e), *problem, "{name}");
        let text = login_link_message(&e);
        // a mensagem da tela nunca repete o texto em inglês do servidor
        for english in [
            "rate limit",
            "Signups",
            "Failed to fetch",
            "Email address",
            "HTTP",
            "otp",
        ] {
            assert!(!text.contains(english), "{name}: {text}");
        }
        assert!(!text.is_empty(), "{name}");
        seen += 1;
    }
    assert_eq!(seen, expected.len());
}

#[test]
fn the_messages_are_the_ones_the_screen_shows() {
    let e = |status: u16, code: &str, msg: &str| AuthError {
        kind: AuthErrorKind::Api,
        message: msg.into(),
        status: Some(status),
        code: Some(code.into()),
    };
    assert_eq!(
        login_link_message(&e(
            429,
            "over_email_send_rate_limit",
            "For security purposes, you can only request this after 52 seconds."
        )),
        "Um link foi pedido há pouco. Espere 52 segundos e peça de novo."
    );
    assert_eq!(
        login_link_message(&e(
            429,
            "over_email_send_rate_limit",
            "For security purposes, you can only request this."
        )),
        "Um link foi pedido há pouco. Espere 60 segundos e peça de novo."
    );
    assert_eq!(
        login_link_message(&e(
            429,
            "over_email_send_rate_limit",
            "email rate limit exceeded"
        )),
        "O site chegou ao limite de e-mails por hora (o envio embutido manda poucos). Tente de novo mais tarde."
    );
    assert_eq!(
        login_link_message(&e(400, "email_address_not_authorized", "x")),
        "Este endereço não pode receber o link. Confira se está escrito certo."
    );
    assert_eq!(
        login_link_message(&e(422, "otp_disabled", "Signups not allowed for otp")),
        "Não existe conta com este e-mail. A entrada por link não cria conta."
    );
    assert_eq!(
        login_link_message(&AuthError {
            kind: AuthErrorKind::RetryableFetch,
            message: "Failed to fetch".into(),
            status: Some(0),
            code: None,
        }),
        "Não deu para falar com o servidor. Confira a conexão e tente de novo."
    );
    assert_eq!(
        login_link_message(&e(500, "unexpected_failure", "x")),
        "Não foi possível enviar o link agora. Tente de novo em alguns minutos."
    );
    assert_eq!(
        login_link_sent_message("a@exemplo.invalid"),
        "Enviamos um link para a@exemplo.invalid. Abra o e-mail neste aparelho e clique nele para entrar, ou digite no campo do código o código que veio no mesmo e-mail. O link e o código valem uma vez só."
    );
}

#[test]
fn the_link_that_came_back_with_an_error_says_it_expired() {
    let expired = "https://site.exemplo.invalid/entrar#error=access_denied&error_code=otp_expired&error_description=Email+link+is+invalid+or+has+expired";
    assert_eq!(
        login_link_url_error(expired).as_deref(),
        Some("Este link venceu ou já foi usado. Peça um novo link de entrada.")
    );
    let other =
        "https://site.exemplo.invalid/entrar#error=server_error&error_code=unexpected_failure";
    assert_eq!(
        login_link_url_error(other).as_deref(),
        Some("Não foi possível entrar por este link. Peça um novo link de entrada.")
    );
    // só o código, ou só o texto: o link vencido se reconhece pelos dois
    for href in [
        "https://site.exemplo.invalid/entrar#error=x&error_code=otp_expired",
        "https://site.exemplo.invalid/entrar#error=access_denied&error_description=Email+link+is+invalid+or+has+expired",
        "https://site.exemplo.invalid/entrar#error=access_denied&error_description=Token+has+expired",
    ] {
        assert_eq!(
            login_link_url_error(href).as_deref(),
            Some("Este link venceu ou já foi usado. Peça um novo link de entrada."),
            "{href}"
        );
    }
    // a URL do retorno bom, e uma URL qualquer, não são erro
    assert_eq!(
        login_link_url_error(
            "https://site.exemplo.invalid/entrar#access_token=a&expires_in=3600&refresh_token=r&token_type=bearer&type=magiclink"
        ),
        None
    );
    assert_eq!(
        login_link_url_error("https://site.exemplo.invalid/entrar"),
        None
    );
}

#[test]
fn the_request_has_no_password_and_no_account_creation() {
    let req = sign_in_with_otp_request(
        &Config::new("https://abcd.exemplo.invalid", "chave-anon-secreta"),
        "a@exemplo.invalid",
        Some("https://site.exemplo.invalid/entrar"),
    );
    let body: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
    assert_eq!(body["create_user"], false);
    assert!(body.get("password").is_none());
    assert!(body["code_challenge"].is_null() && body["code_challenge_method"].is_null());
    let shown = format!("{req:?}");
    assert!(!shown.contains("chave-anon-secreta"), "{shown}");
}

// ------------------------------------------------------------ o código do mesmo e-mail

#[test]
fn the_code_request_sends_the_digits_with_type_email() {
    let req = verify_otp_request(
        &Config::new("https://abcd.exemplo.invalid", "chave-anon-secreta"),
        "a@exemplo.invalid",
        " 123 456 ",
    );
    assert_eq!(req.method.as_str(), "POST");
    assert_eq!(req.url, "https://abcd.exemplo.invalid/auth/v1/verify");
    let body: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
    assert_eq!(body["email"], "a@exemplo.invalid");
    assert_eq!(body["token"], "123456");
    assert_eq!(body["type"], "email");
    assert!(body.get("password").is_none());
    let shown = format!("{req:?}");
    assert!(!shown.contains("chave-anon-secreta"), "{shown}");
}

#[test]
fn what_looks_like_the_code() {
    for ok in [
        "123456",
        " 123456 ",
        "123 456",
        "123-456",
        "12345678",
        "1234567890",
    ] {
        assert!(code_is_plausible(ok), "{ok:?}");
    }
    for bad in [
        "",
        "12345",
        "12345678901",
        "12345a",
        "abcdef",
        "123.456",
        "１２３４５６",
    ] {
        assert!(!code_is_plausible(bad), "{bad:?}");
    }
}

#[test]
fn every_refusal_of_the_code_has_a_message_in_portuguese() {
    let e = |status: u16, code: Option<&str>, msg: &str| AuthError {
        kind: AuthErrorKind::Api,
        message: msg.into(),
        status: Some(status),
        code: code.map(str::to_owned),
    };
    let wrong = "Este código está errado, venceu ou já foi usado. Confira o e-mail mais recente ou peça um novo link.";
    let cases = [
        (
            e(403, Some("otp_expired"), "Token has expired or is invalid"),
            LoginCodeProblem::WrongOrExpired,
            wrong,
        ),
        (
            e(403, None, "Token has expired or is invalid"),
            LoginCodeProblem::WrongOrExpired,
            wrong,
        ),
        (
            e(
                400,
                Some("validation_failed"),
                "Verify requires a token or a token hash",
            ),
            LoginCodeProblem::Other,
            "Não foi possível entrar com o código agora. Tente de novo em alguns minutos.",
        ),
        (
            e(
                429,
                Some("over_request_rate_limit"),
                "Request rate limit reached",
            ),
            LoginCodeProblem::TooSoon,
            "Muitas tentativas em pouco tempo. Espere um minuto e tente de novo.",
        ),
        (
            AuthError {
                kind: AuthErrorKind::RetryableFetch,
                message: "Failed to fetch".into(),
                status: Some(0),
                code: None,
            },
            LoginCodeProblem::Unreachable,
            "Não deu para falar com o servidor. Confira a conexão e tente de novo.",
        ),
        (
            e(500, Some("unexpected_failure"), "x"),
            LoginCodeProblem::Other,
            "Não foi possível entrar com o código agora. Tente de novo em alguns minutos.",
        ),
    ];
    for (err, problem, text) in cases {
        assert_eq!(classify_login_code_error(&err), problem, "{err:?}");
        assert_eq!(login_code_message(&err), text, "{err:?}");
    }
}
