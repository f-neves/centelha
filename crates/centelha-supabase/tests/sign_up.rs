//! Criar conta (tarefa 134): cada recusa do servidor que o `auth-js` devolveu no `session.json` (cenários
//! `cadastro:*`) vira o problema e a mensagem em português que a tela mostra; as respostas sem sessão dizem se a
//! conta espera a confirmação ou se o e-mail já tinha conta; e o pedido leva o nome em `data`. Os textos são novos
//! do Rust: este teste os fixa. Sem rede.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_supabase::{
    AuthError, AuthErrorKind, Config, PASSWORD_MIN_LENGTH, SIGN_UP_REGISTERED_TEXT, SignUp,
    SignUpProblem, classify_sign_up_error, sign_up_message, sign_up_request, sign_up_sent_message,
};
use serde_json::{Value, json};

fn reference() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/session.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn case(r: &Value, name: &str) -> Value {
    r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == format!("cadastro:{name}"))
        .unwrap_or_else(|| panic!("falta o cenário {name}"))
        .clone()
}

fn error_of(want: &Value) -> AuthError {
    let kind = match want["name"].as_str().unwrap() {
        "AuthApiError" => AuthErrorKind::Api,
        "AuthRetryableFetchError" => AuthErrorKind::RetryableFetch,
        "AuthUnknownError" => AuthErrorKind::Unknown,
        "AuthWeakPasswordError" => AuthErrorKind::WeakPassword,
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
    use SignUpProblem::*;
    let r = reference();
    let expected: &[(&str, SignUpProblem)] = &[
        ("ja-cadastrado-confirmacao-desligada", AlreadyRegistered),
        ("e-mail-existe", AlreadyRegistered),
        ("ja-cadastrado-sem-codigo", AlreadyRegistered),
        ("senha-fraca", WeakPassword),
        ("senha-fraca-api-velha", WeakPassword),
        ("senha-fraca-sem-codigo", WeakPassword),
        ("senha-fraca-formato-antigo", WeakPassword),
        ("senha-fraca-motivos-vazios", WeakPassword),
        ("senha-fraca-motivo-numero", WeakPassword),
        ("senha-fraca-codigo-sem-motivos", WeakPassword),
        ("limite-por-hora", TooSoon),
        ("limite-de-pedidos", TooSoon),
        ("limite-sem-codigo", TooSoon),
        ("cadastro-desligado", SignupsDisabled),
        ("provedor-desligado", SignupsDisabled),
        ("endereco-invalido", InvalidEmail),
        ("formato-invalido", InvalidEmail),
        ("servidor-500", Other),
        ("servidor-502-html", Other),
        ("rede", Unreachable),
        ("corpo-texto", Unreachable),
        ("recusa-sem-json", Other),
        ("codigo-outro", Other),
    ];
    let errors = r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| {
            c["name"].as_str().unwrap().starts_with("cadastro:")
                && !c["steps"][0]["out"]["signUpError"].is_null()
        })
        .count();
    // cada cenário de recusa está na lista (menos o que só confere a sessão guardada)
    assert_eq!(errors, expected.len() + 1);
    for (name, problem) in expected {
        let e = error_of(&case(&r, name)["steps"][0]["out"]["signUpError"]);
        assert_eq!(classify_sign_up_error(&e), *problem, "{name}");
        let text = sign_up_message(&e);
        // a mensagem da tela nunca repete o texto em inglês do servidor
        for english in [
            "rate limit",
            "Signups",
            "Failed to fetch",
            "Email address",
            "HTTP",
            "Password",
            "registered",
        ] {
            assert!(!text.contains(english), "{name}: {text}");
        }
        assert!(!text.is_empty(), "{name}");
    }
}

#[test]
fn each_problem_has_its_own_text() {
    use SignUpProblem::*;
    let e = |status: u16, code: Option<&str>, msg: &str| AuthError {
        kind: AuthErrorKind::Api,
        message: msg.into(),
        status: Some(status),
        code: code.map(str::to_owned),
    };
    let cases = [
        (e(422, Some("weak_password"), "x"), WeakPassword),
        (e(422, Some("user_already_exists"), "x"), AlreadyRegistered),
        (e(422, Some("email_exists"), "x"), AlreadyRegistered),
        (e(400, Some("email_address_invalid"), "x"), InvalidEmail),
        (e(429, None, "x"), TooSoon),
        (e(400, Some("over_request_rate_limit"), "x"), TooSoon),
        (e(422, Some("signup_disabled"), "x"), SignupsDisabled),
        (
            e(422, Some("email_provider_disabled"), "x"),
            SignupsDisabled,
        ),
        (
            e(400, None, "A user with this email already exists"),
            AlreadyRegistered,
        ),
        (e(400, None, "weak"), WeakPassword),
        (e(400, None, "Signup is disabled"), SignupsDisabled),
        (e(400, None, "Email rate limit exceeded"), TooSoon),
        (e(400, None, "nada disso"), Other),
        (
            AuthError {
                kind: AuthErrorKind::RetryableFetch,
                message: "Failed to fetch".into(),
                status: Some(0),
                code: None,
            },
            Unreachable,
        ),
        (
            AuthError {
                kind: AuthErrorKind::RetryableFetch,
                message: "x".into(),
                status: Some(503),
                code: None,
            },
            Other,
        ),
    ];
    let mut texts = std::collections::BTreeMap::new();
    for (err, want) in &cases {
        assert_eq!(classify_sign_up_error(err), *want, "{err:?}");
        let t = sign_up_message(err);
        if let Some(before) = texts.insert(format!("{want:?}"), t.clone()) {
            assert_eq!(before, t, "{want:?}");
        }
    }
    // sete problemas, sete textos diferentes
    let distinct: std::collections::BTreeSet<_> = texts.values().collect();
    assert_eq!(distinct.len(), 7);
    assert_eq!(texts["AlreadyRegistered"], SIGN_UP_REGISTERED_TEXT);
    assert!(texts["WeakPassword"].contains(&PASSWORD_MIN_LENGTH.to_string()));
    assert!(SIGN_UP_REGISTERED_TEXT.contains("Entre com a senha"));
    assert!(SIGN_UP_REGISTERED_TEXT.contains("Esqueci a senha"));
}

#[test]
fn the_answer_without_session_tells_waiting_from_registered() {
    let r = reference();
    let outcome = |name: &str| {
        let out = &case(&r, name)["steps"][0]["out"];
        assert!(out["session"].is_null(), "{name}");
        let user = out["signUpUser"].clone();
        SignUp::AwaitingConfirmation {
            user: (!user.is_null()).then_some(user),
        }
    };
    for waiting in [
        "sem-sessao",
        "sem-sessao-com-user",
        "sem-sessao-sem-refresh_token",
        "sem-sessao-access_token-vazio",
        "corpo-objeto-vazio",
        "corpo-lista",
        "usuario-id-numero",
        "usuario-nulo-com-id",
    ] {
        assert!(!outcome(waiting).looks_registered(), "{waiting}");
    }
    assert!(outcome("ja-cadastrado-confirmacao-ligada").looks_registered());
    // a sessão, mesmo com um usuário sem identidades, é conta que entrou
    let signed = SignUp::AwaitingConfirmation {
        user: Some(json!({ "identities": [1] })),
    };
    assert!(!signed.looks_registered());
    let no_list = SignUp::AwaitingConfirmation {
        user: Some(json!({ "identities": null })),
    };
    assert!(!no_list.looks_registered());
}

#[test]
fn the_request_carries_the_name_and_no_code_challenge() {
    let req = sign_up_request(
        &Config::new("https://abcd.exemplo.invalid", "anon"),
        "a@b.co",
        "segredo-1",
        "Ana",
        Some("https://s.exemplo.invalid/entrar/"),
    );
    assert_eq!(
        req.url,
        "https://abcd.exemplo.invalid/auth/v1/signup?redirect_to=https%3A%2F%2Fs.exemplo.invalid%2Fentrar%2F"
    );
    let body: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({
            "email": "a@b.co",
            "password": "segredo-1",
            "data": { "nome": "Ana" },
            "gotrue_meta_security": {},
            "code_challenge": null,
            "code_challenge_method": null,
        })
    );
    // a senha não aparece no Debug do pedido
    assert!(!format!("{req:?}").contains("segredo-1"));
    assert_eq!(
        sign_up_sent_message("a@b.co"),
        "Enviamos um link para a@b.co. Abra para confirmar a conta."
    );
}
