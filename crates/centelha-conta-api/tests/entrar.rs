//! A tela de entrar sem tela (tarefa 081): pedir o link, receber o retorno, entrar com o código ou com
//! a senha, criar conta (tarefa 134), definir a senha, saber quem está e sair, com respostas roteirizadas e o relógio dado. Sem rede.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_conta_api::login::{
    self, CODE_INVALID_TEXT, CodeResult, EMAIL_INVALID_TEXT, NAME_EMPTY_TEXT, PASSWORD_EMPTY_TEXT,
    PASSWORD_MISMATCH_TEXT, PASSWORD_SAVED_TEXT, PASSWORD_SHORT_TEXT, PasswordResult,
    RESEND_WAIT_SECONDS, ReturnResult, SIGN_OUT_UNREACHABLE_TEXT, SendResult, SetPasswordResult,
    SignOut, SignUpField, SignUpForm, SignUpResult, Who,
};
use centelha_supabase::{
    Auth, Client, Config, Error, MemoryStorage, Request, Response, SessionStorage, Transport,
    storage_key,
};
use serde_json::{Value, json};

const URL: &str = "https://abcd.exemplo.invalid";
const ANON: &str = "anon-de-teste";
const BASE: &str = "/centelha/";
const RETURN_TO: &str = "https://exemplo.invalid/centelha/entrar/";
/// O instante do teste, em milissegundos.
const NOW: i64 = 1_800_000_000_000;

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

#[derive(Clone)]
struct Shared(Rc<MemoryStorage>);

impl SessionStorage for Shared {
    fn get(&self, key: &str) -> Option<String> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: &str) {
        self.0.set(key, value);
    }
    fn remove(&self, key: &str) {
        self.0.remove(key);
    }
}

/// Uma resposta do servidor: a situação e o corpo, ou a rede que caiu.
enum Reply {
    Json(u16, Value),
    Network,
}

struct Script {
    replies: RefCell<VecDeque<Reply>>,
    requests: RefCell<Vec<Request>>,
}

impl Script {
    fn new(replies: Vec<Reply>) -> Self {
        Script {
            replies: RefCell::new(replies.into()),
            requests: RefCell::new(Vec::new()),
        }
    }

    fn urls(&self) -> Vec<String> {
        self.requests
            .borrow()
            .iter()
            .map(|r| format!("{} {}", r.method.as_str(), r.url))
            .collect()
    }
}

impl Transport for &Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.requests.borrow_mut().push(request);
        match self.replies.borrow_mut().pop_front() {
            Some(Reply::Json(status, body)) => Ok(Response {
                status,
                headers: Vec::new(),
                body: body.to_string(),
            }),
            Some(Reply::Network) => Err(Error::transport("Failed to fetch")),
            None => panic!("pedido que o cenário não esperava"),
        }
    }
}

fn config() -> Config {
    Config::new(URL, ANON)
}

fn key() -> String {
    storage_key(&config())
}

fn stored(expires_at_seconds: i64) -> String {
    json!({
        "access_token": "acesso-de-teste",
        "token_type": "bearer",
        "expires_in": 3600,
        "expires_at": expires_at_seconds,
        "refresh_token": "renovacao-de-teste",
        "user": {"id": "u1", "email": "ana@exemplo.com", "user_metadata": {"nome": "Ana"}},
    })
    .to_string()
}

fn storage_with(text: Option<&str>) -> Shared {
    let s = Shared(Rc::new(MemoryStorage::new()));
    if let Some(t) = text {
        s.set(&key(), t);
    }
    s
}

fn send(script: &Script, email: &str) -> SendResult {
    let client = Client::new(config(), script);
    block_on(login::send_link(&client, email, RETURN_TO))
}

// ------------------------------------------------------------ pedir o link

#[test]
fn the_link_goes_and_the_page_waits_a_minute() {
    let script = Script::new(vec![Reply::Json(200, json!({}))]);
    let out = send(&script, "  ana@exemplo.com ");
    let SendResult::Sent {
        message,
        wait_seconds,
    } = out
    else {
        panic!("{out:?}")
    };
    assert_eq!(wait_seconds, RESEND_WAIT_SECONDS);
    assert_eq!(wait_seconds, 60);
    assert!(message.contains("ana@exemplo.com"), "{message}");
    // um pedido só, `POST /auth/v1/otp`, com o e-mail aparado, sem criar conta e com o retorno em `redirect_to`
    let requests = script.requests.borrow();
    assert_eq!(requests.len(), 1);
    let r = &requests[0];
    assert_eq!(r.method.as_str(), "POST");
    assert!(
        r.url
            .starts_with(&format!("{URL}/auth/v1/otp?redirect_to=")),
        "{}",
        r.url
    );
    assert!(
        r.url
            .contains("https%3A%2F%2Fexemplo.invalid%2Fcentelha%2Fentrar%2F")
    );
    let body: Value = serde_json::from_str(r.body.as_deref().unwrap()).unwrap();
    assert_eq!(body["email"], "ana@exemplo.com");
    assert_eq!(body["create_user"], false);
}

#[test]
fn forgot_password_sends_the_same_link_and_comes_back_to_the_password_section() {
    // o mesmo pedido do link (`POST /auth/v1/otp`, sem criar conta), com o texto que leva à seção Senha
    let script = Script::new(vec![Reply::Json(200, json!({}))]);
    let client = Client::new(config(), &script);
    let out = block_on(login::send_forgot_link(
        &client,
        " ana@exemplo.com ",
        RETURN_TO,
    ));
    let SendResult::Sent {
        message,
        wait_seconds,
    } = out
    else {
        panic!("{out:?}")
    };
    assert_eq!(wait_seconds, RESEND_WAIT_SECONDS);
    assert_eq!(message, login::forgot_link_sent_message("ana@exemplo.com"));
    assert!(
        message.starts_with("Enviamos um link para ana@exemplo.com."),
        "{message}"
    );
    assert!(
        message.contains("defina a senha nova na seção Senha"),
        "{message}"
    );
    let requests = script.requests.borrow();
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0]
            .url
            .starts_with(&format!("{URL}/auth/v1/otp?redirect_to="))
    );
    let body: Value = serde_json::from_str(requests[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["email"], "ana@exemplo.com");
    assert_eq!(body["create_user"], false);
    drop(requests);
    // a volta: a própria página entrar/, com ?senha=nova, aceita como destino deste site
    let back = login::forgot_password_next(BASE);
    assert_eq!(back, "/centelha/entrar/?senha=nova");
    assert_eq!(
        centelha_conta_api::next::destination(Some(&back), BASE),
        back
    );
    // e-mail em branco: nada é pedido; o erro do servidor passa como no link
    let script = Script::new(vec![]);
    let client = Client::new(config(), &script);
    let out = block_on(login::send_forgot_link(&client, "  ", RETURN_TO));
    assert_eq!(
        out,
        SendResult::InvalidEmail {
            message: EMAIL_INVALID_TEXT.to_owned()
        }
    );
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn a_text_that_is_not_an_email_asks_for_nothing() {
    let script = Script::new(vec![]);
    for bad in ["", "   ", "ana", "ana@", "@exemplo.com", "ana@exemplo"] {
        assert_eq!(
            send(&script, bad),
            SendResult::InvalidEmail {
                message: EMAIL_INVALID_TEXT.to_owned()
            },
            "{bad:?}"
        );
    }
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn asking_again_too_soon_waits_the_seconds_the_server_says() {
    let script = Script::new(vec![Reply::Json(
        429,
        json!({
            "code": 429,
            "error_code": "over_email_send_rate_limit",
            "msg": "For security purposes, you can only request this after 52 seconds."
        }),
    )]);
    let SendResult::Failed {
        message,
        wait_seconds,
    } = send(&script, "ana@exemplo.com")
    else {
        panic!()
    };
    assert_eq!(wait_seconds, Some(52));
    assert!(message.contains("52"), "{message}");
    assert!(!message.contains("security purposes"), "{message}");
}

#[test]
fn the_other_refusals_have_no_wait_and_no_english() {
    let cases = [
        (
            Reply::Json(
                429,
                json!({"code": 429, "error_code": "over_email_send_rate_limit", "msg": "email rate limit exceeded"}),
            ),
            "limite de e-mails",
        ),
        (
            Reply::Json(
                400,
                json!({"code": 400, "error_code": "email_address_not_authorized", "msg": "Email address \"x@y.com\" cannot be used as it is not authorized"}),
            ),
            "Este endereço não pode receber o link",
        ),
        (
            Reply::Json(
                422,
                json!({"code": 422, "error_code": "otp_disabled", "msg": "Signups not allowed for otp"}),
            ),
            "Não existe conta",
        ),
        (Reply::Network, "Não deu para falar com o servidor"),
        (
            Reply::Json(500, json!({"msg": "boom"})),
            "Não foi possível enviar o link agora",
        ),
    ];
    for (reply, want) in cases {
        let script = Script::new(vec![reply]);
        let SendResult::Failed {
            message,
            wait_seconds,
        } = send(&script, "ana@exemplo.com")
        else {
            panic!("{want}")
        };
        assert_eq!(wait_seconds, None, "{want}");
        assert!(message.contains(want), "{message}");
    }
}

// ------------------------------------------------------------ o retorno do link

fn returned(auth: &Auth<Shared>, script: &Script, href: &str, next: Option<&str>) -> ReturnResult {
    let client = Client::new(config(), script);
    block_on(login::read_return(auth, &client, href, NOW, next, BASE))
}

const GOOD_HASH: &str = "https://exemplo.invalid/centelha/entrar/#access_token=acesso-novo&expires_in=3600&refresh_token=renovacao-nova&token_type=bearer&type=magiclink";

#[test]
fn the_link_that_comes_back_signs_in_and_goes_to_the_next_page() {
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![Reply::Json(
        200,
        json!({"id": "u1", "email": "ana@exemplo.com"}),
    )]);
    let out = returned(&auth, &script, GOOD_HASH, Some("/centelha/ficha/?id=7"));
    assert_eq!(
        out,
        ReturnResult::Entered {
            go_to: "/centelha/ficha/?id=7".to_owned()
        }
    );
    // a sessão ficou guardada na chave do `supabase-js`, e o servidor confirmou o usuário
    let text = storage.get(&key()).expect("sessão guardada");
    assert!(text.contains("acesso-novo"));
    assert_eq!(script.urls(), [format!("GET {URL}/auth/v1/user")]);
}

#[test]
fn a_next_page_from_outside_the_site_is_ignored() {
    for bad in [
        "https://exemplo.invalid/centelha/",
        "//exemplo.invalid/centelha/",
        "/outro/",
        "/centelha/../outro/",
        "javascript:alert(1)",
    ] {
        let storage = storage_with(None);
        let auth = Auth::new(storage);
        let script = Script::new(vec![Reply::Json(200, json!({"id": "u1"}))]);
        assert_eq!(
            returned(&auth, &script, GOOD_HASH, Some(bad)),
            ReturnResult::Entered {
                go_to: "/centelha/".to_owned()
            },
            "{bad}"
        );
    }
    // sem destino nenhum, o mesmo
    let auth = Auth::new(storage_with(None));
    let script = Script::new(vec![Reply::Json(200, json!({"id": "u1"}))]);
    assert_eq!(
        returned(&auth, &script, GOOD_HASH, None),
        ReturnResult::Entered {
            go_to: "/centelha/".to_owned()
        }
    );
}

#[test]
fn a_link_that_expired_or_was_used_says_so() {
    let href = "https://exemplo.invalid/centelha/entrar/#error=access_denied&error_code=otp_expired&error_description=Email+link+is+invalid+or+has+expired";
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![]);
    let ReturnResult::Failed { message } = returned(&auth, &script, href, None) else {
        panic!()
    };
    assert!(message.contains("venceu ou já foi usado"), "{message}");
    assert!(!message.contains("expired"), "{message}");
    assert!(storage.get(&key()).is_none());
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn a_link_the_server_does_not_confirm_does_not_sign_in() {
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![Reply::Json(401, json!({"msg": "invalid JWT"}))]);
    let ReturnResult::Failed { message } = returned(&auth, &script, GOOD_HASH, None) else {
        panic!()
    };
    assert!(message.contains("Peça um novo link"), "{message}");
    assert!(storage.get(&key()).is_none());
}

#[test]
fn a_page_that_is_not_a_return_does_nothing() {
    let auth = Auth::new(storage_with(None));
    let script = Script::new(vec![]);
    for href in [
        "https://exemplo.invalid/centelha/entrar/",
        "https://exemplo.invalid/centelha/entrar/?proximo=%2Fcentelha%2Fmesas%2F",
        "https://exemplo.invalid/centelha/entrar/#topo",
    ] {
        assert_eq!(
            returned(&auth, &script, href, None),
            ReturnResult::NotAReturn
        );
    }
    assert!(script.requests.borrow().is_empty());
}

// ------------------------------------------------------------ quem está

fn who(storage: &Shared, script: &Script) -> Who {
    let auth = Auth::new(storage.clone());
    let client = Client::new(config(), script);
    block_on(login::who(&auth, &client, NOW))
}

#[test]
fn nobody_is_there_without_a_stored_session() {
    let script = Script::new(vec![]);
    assert_eq!(who(&storage_with(None), &script), Who::Nobody);
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn a_valid_session_is_there_and_nothing_goes_to_the_server() {
    let script = Script::new(vec![]);
    let storage = storage_with(Some(&stored(NOW / 1000 + 3600)));
    assert_eq!(
        who(&storage, &script),
        Who::LoggedIn {
            email: Some("ana@exemplo.com".to_owned())
        }
    );
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn an_expired_session_is_renewed_with_the_refresh_token() {
    let storage = storage_with(Some(&stored(NOW / 1000 - 10)));
    let renewed = json!({
        "access_token": "acesso-renovado",
        "token_type": "bearer",
        "expires_in": 3600,
        "expires_at": NOW / 1000 + 3600,
        "refresh_token": "renovacao-nova",
        "user": {"id": "u1", "email": "ana@exemplo.com"},
    });
    let script = Script::new(vec![Reply::Json(200, renewed)]);
    assert_eq!(
        who(&storage, &script),
        Who::LoggedIn {
            email: Some("ana@exemplo.com".to_owned())
        }
    );
    assert_eq!(
        script.urls(),
        [format!("POST {URL}/auth/v1/token?grant_type=refresh_token")]
    );
    assert!(storage.get(&key()).unwrap().contains("acesso-renovado"));
}

#[test]
fn an_expired_session_the_server_refuses_is_gone_and_the_form_shows() {
    let storage = storage_with(Some(&stored(NOW / 1000 - 10)));
    let script = Script::new(vec![Reply::Json(
        400,
        json!({"code": 400, "error_code": "refresh_token_already_used", "msg": "Invalid Refresh Token: Already Used"}),
    )]);
    assert_eq!(who(&storage, &script), Who::Nobody);
    assert!(
        storage.get(&key()).is_none(),
        "a sessão vencida foi apagada"
    );
}

#[test]
fn an_expired_session_with_the_network_down_stays_stored_for_later() {
    let storage = storage_with(Some(&stored(NOW / 1000 - 10)));
    let script = Script::new(vec![Reply::Network]);
    assert_eq!(who(&storage, &script), Who::Unreachable);
    assert!(storage.get(&key()).is_some());
}

#[test]
fn what_is_stored_but_is_not_a_session_is_dropped() {
    // um JSON que não é uma sessão sai do armazenamento
    let storage = storage_with(Some("{\"foo\": 1}"));
    assert_eq!(who(&storage, &Script::new(vec![])), Who::Nobody);
    assert!(storage.get(&key()).is_none());
    // o que nem é JSON também não vale como sessão
    let storage = storage_with(Some("isto não é uma sessão"));
    assert_eq!(who(&storage, &Script::new(vec![])), Who::Nobody);
}

// ------------------------------------------------------------ sair

fn out(storage: &Shared, script: &Script) -> SignOut {
    let auth = Auth::new(storage.clone());
    let client = Client::new(config(), script);
    block_on(login::sign_out(&auth, &client, NOW))
}

#[test]
fn signing_out_tells_the_server_and_clears_the_session() {
    let storage = storage_with(Some(&stored(NOW / 1000 + 3600)));
    let script = Script::new(vec![Reply::Json(204, json!(null))]);
    assert_eq!(out(&storage, &script), SignOut::Done);
    assert_eq!(
        script.urls(),
        [format!("POST {URL}/auth/v1/logout?scope=global")]
    );
    assert!(storage.get(&key()).is_none());
    // e quem olha de novo não vê ninguém
    assert_eq!(who(&storage, &Script::new(vec![])), Who::Nobody);
}

#[test]
fn signing_out_clears_the_session_even_if_the_server_does_not_confirm() {
    let storage = storage_with(Some(&stored(NOW / 1000 + 3600)));
    let script = Script::new(vec![Reply::Network]);
    assert_eq!(out(&storage, &script), SignOut::DoneUnconfirmed);
    assert!(storage.get(&key()).is_none());
}

#[test]
fn signing_out_without_a_session_just_clears() {
    let storage = storage_with(None);
    let script = Script::new(vec![]);
    assert_eq!(out(&storage, &script), SignOut::Done);
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn signing_out_with_the_network_down_before_renewing_keeps_the_session_and_says_so() {
    let storage = storage_with(Some(&stored(NOW / 1000 - 10)));
    let script = Script::new(vec![Reply::Network]);
    assert_eq!(
        out(&storage, &script),
        SignOut::Kept {
            message: SIGN_OUT_UNREACHABLE_TEXT.to_owned()
        }
    );
    assert!(storage.get(&key()).is_some());
}

// ------------------------------------------------------------ o código do mesmo e-mail

fn with_code(
    auth: &Auth<Shared>,
    script: &Script,
    email: &str,
    code: &str,
    next: Option<&str>,
) -> CodeResult {
    let client = Client::new(config(), script);
    block_on(login::verify_code(
        auth, &client, email, code, NOW, next, BASE,
    ))
}

#[test]
fn the_right_code_signs_in_and_goes_to_the_next_page() {
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![Reply::Json(
        200,
        json!({
            "access_token": "acesso-do-codigo",
            "token_type": "bearer",
            "expires_in": 3600,
            "refresh_token": "renovacao-do-codigo",
            "user": {"id": "u1", "email": "ana@exemplo.com"},
        }),
    )]);
    let out = with_code(
        &auth,
        &script,
        " ana@exemplo.com ",
        "123 456",
        Some("/centelha/ficha/?id=7"),
    );
    assert_eq!(
        out,
        CodeResult::Entered {
            go_to: "/centelha/ficha/?id=7".to_owned()
        }
    );
    // um pedido só, `POST /auth/v1/verify`, com o e-mail aparado, o código sem o espaço e `type: email`
    assert_eq!(script.urls(), [format!("POST {URL}/auth/v1/verify")]);
    let body: Value =
        serde_json::from_str(script.requests.borrow()[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["email"], "ana@exemplo.com");
    assert_eq!(body["token"], "123456");
    assert_eq!(body["type"], "email");
    // a sessão ficou na chave do `supabase-js`, com o vencimento contado do relógio
    let text = storage.get(&key()).expect("sessão guardada");
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["access_token"], "acesso-do-codigo");
    assert_eq!(saved["expires_at"], NOW / 1000 + 3600);
    assert_eq!(saved["user"]["email"], "ana@exemplo.com");
    // e vale como a do link
    let who = block_on(login::who(
        &auth,
        &Client::new(config(), &Script::new(vec![])),
        NOW,
    ));
    assert_eq!(
        who,
        Who::LoggedIn {
            email: Some("ana@exemplo.com".to_owned())
        }
    );
}

#[test]
fn a_code_or_email_out_of_format_asks_for_nothing() {
    let auth = Auth::new(storage_with(None));
    let script = Script::new(vec![]);
    for code in ["", "12345", "abcdef", "12345678901"] {
        assert_eq!(
            with_code(&auth, &script, "ana@exemplo.com", code, None),
            CodeResult::Invalid {
                message: CODE_INVALID_TEXT.to_owned()
            },
            "{code:?}"
        );
    }
    assert_eq!(
        with_code(&auth, &script, "ana", "123456", None),
        CodeResult::Invalid {
            message: EMAIL_INVALID_TEXT.to_owned()
        }
    );
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn a_wrong_code_says_so_and_keeps_no_session() {
    let cases = [
        (
            Reply::Json(
                403,
                json!({"code": 403, "error_code": "otp_expired", "msg": "Token has expired or is invalid"}),
            ),
            "está errado, venceu ou já foi usado",
        ),
        (
            Reply::Json(
                429,
                json!({"code": 429, "error_code": "over_request_rate_limit", "msg": "Request rate limit reached"}),
            ),
            "Muitas tentativas",
        ),
        (Reply::Network, "Não deu para falar com o servidor"),
        // 200 sem a sessão inteira não entra
        (
            Reply::Json(200, json!({"user": {"id": "u1"}})),
            "Não foi possível entrar com o código",
        ),
    ];
    for (reply, want) in cases {
        let storage = storage_with(None);
        let auth = Auth::new(storage.clone());
        let script = Script::new(vec![reply]);
        let CodeResult::Failed { message } =
            with_code(&auth, &script, "ana@exemplo.com", "654321", None)
        else {
            panic!("{want}")
        };
        assert!(message.contains(want), "{message}");
        assert!(
            !message.contains("expired") && !message.contains("rate limit"),
            "{message}"
        );
        assert!(storage.get(&key()).is_none(), "{want}");
    }
}

// ------------------------------------------------------------ a senha

fn with_password(
    auth: &Auth<Shared>,
    script: &Script,
    email: &str,
    password: &str,
    next: Option<&str>,
) -> PasswordResult {
    let client = Client::new(config(), script);
    block_on(login::sign_in_with_password(
        auth, &client, email, password, NOW, next, BASE,
    ))
}

#[test]
fn the_right_password_signs_in_and_goes_to_the_next_page() {
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![Reply::Json(
        200,
        json!({
            "access_token": "acesso-da-senha",
            "token_type": "bearer",
            "expires_in": 3600,
            "refresh_token": "renovacao-da-senha",
            "user": {"id": "u1", "email": "ana@exemplo.com"},
        }),
    )]);
    let out = with_password(
        &auth,
        &script,
        " ana@exemplo.com ",
        "segredo 1",
        Some("/centelha/mesas/"),
    );
    assert_eq!(
        out,
        PasswordResult::Entered {
            go_to: "/centelha/mesas/".to_owned()
        }
    );
    // um pedido só, com o e-mail aparado e a senha como foi escrita
    assert_eq!(
        script.urls(),
        [format!("POST {URL}/auth/v1/token?grant_type=password")]
    );
    let body: Value =
        serde_json::from_str(script.requests.borrow()[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["email"], "ana@exemplo.com");
    assert_eq!(body["password"], "segredo 1");
    let text = storage.get(&key()).expect("sessão guardada");
    let saved: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(saved["access_token"], "acesso-da-senha");
    assert_eq!(saved["expires_at"], NOW / 1000 + 3600);
}

#[test]
fn a_wrong_password_says_so_in_portuguese_and_keeps_no_session() {
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![Reply::Json(
        400,
        json!({"code": 400, "error_code": "invalid_credentials", "msg": "Invalid login credentials"}),
    )]);
    let PasswordResult::Failed { message } =
        with_password(&auth, &script, "ana@exemplo.com", "errada", None)
    else {
        panic!("devia falhar");
    };
    assert!(message.starts_with("E-mail ou senha errados."), "{message}");
    assert!(!message.contains("Invalid"), "{message}");
    assert_eq!(storage.get(&key()), None);
}

#[test]
fn a_password_form_without_email_or_password_asks_for_nothing() {
    let auth = Auth::new(storage_with(None));
    let script = Script::new(Vec::new());
    assert_eq!(
        with_password(&auth, &script, "ana", "x", None),
        PasswordResult::Invalid {
            message: EMAIL_INVALID_TEXT.to_owned()
        }
    );
    assert_eq!(
        with_password(&auth, &script, "ana@exemplo.com", "", None),
        PasswordResult::Invalid {
            message: PASSWORD_EMPTY_TEXT.to_owned()
        }
    );
    assert!(script.urls().is_empty());
}

fn set(storage: &Shared, script: &Script, password: &str, confirm: &str) -> SetPasswordResult {
    let client = Client::new(config(), script);
    block_on(login::set_password(
        &Auth::new(storage.clone()),
        &client,
        password,
        confirm,
        NOW,
    ))
}

#[test]
fn setting_the_password_uses_the_session_and_keeps_the_new_user() {
    let storage = storage_with(Some(&stored(NOW / 1000 + 3600)));
    let script = Script::new(vec![Reply::Json(
        200,
        json!({"id": "u1", "email": "ana@exemplo.com", "updated_at": "2026-12-15T12:00:00Z"}),
    )]);
    assert_eq!(
        set(&storage, &script, "segredo1", "segredo1"),
        SetPasswordResult::Saved {
            message: PASSWORD_SAVED_TEXT.to_owned()
        }
    );
    assert_eq!(script.urls(), [format!("PUT {URL}/auth/v1/user")]);
    let request = &script.requests.borrow()[0];
    let auth_header = request
        .headers
        .iter()
        .find(|(k, _)| k == "Authorization")
        .map(|(_, v)| v.clone());
    assert_eq!(auth_header.as_deref(), Some("Bearer acesso-de-teste"));
    let body: Value = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
    assert_eq!(body, json!({"password": "segredo1"}));
    let saved: Value = serde_json::from_str(&storage.get(&key()).unwrap()).unwrap();
    assert_eq!(saved["user"]["updated_at"], "2026-12-15T12:00:00Z");
    assert_eq!(saved["access_token"], "acesso-de-teste");
}

#[test]
fn a_short_or_different_new_password_asks_for_nothing() {
    let storage = storage_with(Some(&stored(NOW / 1000 + 3600)));
    let script = Script::new(Vec::new());
    assert_eq!(
        set(&storage, &script, "12345", "12345"),
        SetPasswordResult::Invalid {
            message: PASSWORD_SHORT_TEXT.to_owned()
        }
    );
    assert_eq!(
        set(&storage, &script, "segredo1", "segredo2"),
        SetPasswordResult::Invalid {
            message: PASSWORD_MISMATCH_TEXT.to_owned()
        }
    );
    assert!(script.urls().is_empty());
}

#[test]
fn the_server_refusals_of_a_new_password_have_their_own_text() {
    for (status, code, msg, want) in [
        (
            422,
            "weak_password",
            "Password should be at least 6 characters.",
            "fraca",
        ),
        (
            422,
            "same_password",
            "New password should be different from the old password.",
            "já é a sua senha",
        ),
        (
            400,
            "reauthentication_needed",
            "Password update requires reauthentication.",
            "logo depois de entrar",
        ),
        (
            429,
            "over_request_rate_limit",
            "Request rate limit reached",
            "Muitas tentativas",
        ),
    ] {
        let storage = storage_with(Some(&stored(NOW / 1000 + 3600)));
        let script = Script::new(vec![Reply::Json(
            status,
            json!({"code": status, "error_code": code, "msg": msg}),
        )]);
        let SetPasswordResult::Failed { message } = set(&storage, &script, "segredo1", "segredo1")
        else {
            panic!("{code}: devia falhar");
        };
        assert!(message.contains(want), "{code}: {message}");
    }
}

#[test]
fn without_a_session_the_new_password_goes_nowhere() {
    let storage = storage_with(None);
    let script = Script::new(Vec::new());
    let SetPasswordResult::Failed { message } = set(&storage, &script, "segredo1", "segredo1")
    else {
        panic!("devia falhar");
    };
    assert!(message.contains("Entre de novo pelo link"), "{message}");
    assert!(script.urls().is_empty());
}

#[test]
fn a_new_password_with_the_network_down_on_renewal_keeps_the_session() {
    // a sessão já venceu e a rede cai ao renovar: a tela fala da rede, e a sessão fica guardada
    let text = stored(NOW / 1000 - 10);
    let storage = storage_with(Some(&text));
    let script = Script::new(vec![Reply::Network]);
    let SetPasswordResult::Failed { message } = set(&storage, &script, "segredo1", "segredo1")
    else {
        panic!("devia falhar");
    };
    assert!(
        message.starts_with("Não deu para falar com o servidor"),
        "{message}"
    );
    assert_eq!(
        script.urls(),
        [format!("POST {URL}/auth/v1/token?grant_type=refresh_token")]
    );
    assert_eq!(storage.get(&key()).as_deref(), Some(text.as_str()));
}

#[test]
fn signing_in_with_a_password_says_when_the_email_is_not_confirmed_or_the_network_is_down() {
    for (reply, want) in [
        (
            Reply::Json(
                400,
                json!({"code": 400, "error_code": "email_not_confirmed", "msg": "Email not confirmed"}),
            ),
            "ainda não foi confirmado",
        ),
        (Reply::Network, "Não deu para falar com o servidor"),
    ] {
        let storage = storage_with(None);
        let auth = Auth::new(storage.clone());
        let script = Script::new(vec![reply]);
        let PasswordResult::Failed { message } =
            with_password(&auth, &script, "ana@exemplo.com", "segredo1", None)
        else {
            panic!("devia falhar: {want}");
        };
        assert!(message.contains(want), "{message}");
        assert_eq!(storage.get(&key()), None);
    }
}

// ------------------------------------------------------------ criar conta

const FORM: SignUpForm<'static> = SignUpForm {
    name: "  Ana Lia ",
    email: " ana@exemplo.com ",
    password: "segredo 1",
    confirm: "segredo 1",
};

fn signing_up(
    auth: &Auth<Shared>,
    script: &Script,
    form: &SignUpForm<'_>,
    next: Option<&str>,
) -> SignUpResult {
    let client = Client::new(config(), script);
    block_on(login::sign_up(
        auth, &client, form, RETURN_TO, NOW, next, BASE,
    ))
}

fn new_user(identities: Value) -> Value {
    json!({"id": "u2", "email": "ana@exemplo.com", "user_metadata": {"nome": "Ana Lia"}, "identities": identities})
}

#[test]
fn with_confirmation_off_the_new_account_signs_in_and_goes_to_the_next_page() {
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![Reply::Json(
        200,
        json!({
            "access_token": "acesso-do-cadastro",
            "token_type": "bearer",
            "expires_in": 3600,
            "refresh_token": "renovacao-do-cadastro",
            "user": new_user(json!([{"provider": "email"}])),
        }),
    )]);
    let out = signing_up(&auth, &script, &FORM, Some("/centelha/mesas/"));
    assert_eq!(
        out,
        SignUpResult::Entered {
            go_to: "/centelha/mesas/".to_owned()
        }
    );
    // um pedido só: o e-mail e o nome aparados, a senha como foi escrita e a volta para entrar/
    assert_eq!(
        script.urls(),
        [format!(
            "POST {URL}/auth/v1/signup?redirect_to=https%3A%2F%2Fexemplo.invalid%2Fcentelha%2Fentrar%2F"
        )]
    );
    let body: Value =
        serde_json::from_str(script.requests.borrow()[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body["email"], "ana@exemplo.com");
    assert_eq!(body["password"], "segredo 1");
    assert_eq!(body["data"], json!({"nome": "Ana Lia"}));
    let saved: Value =
        serde_json::from_str(&storage.get(&key()).expect("sessão guardada")).unwrap();
    assert_eq!(saved["access_token"], "acesso-do-cadastro");
    assert_eq!(saved["expires_at"], NOW / 1000 + 3600);
}

#[test]
fn with_confirmation_on_the_page_says_where_the_link_went_and_keeps_no_session() {
    let storage = storage_with(None);
    let auth = Auth::new(storage.clone());
    let script = Script::new(vec![Reply::Json(
        200,
        new_user(json!([{"provider": "email"}])),
    )]);
    let out = signing_up(&auth, &script, &FORM, None);
    assert_eq!(
        out,
        SignUpResult::AwaitingConfirmation {
            message: "Enviamos um link para ana@exemplo.com. Abra para confirmar a conta."
                .to_owned()
        }
    );
    assert_eq!(storage.get(&key()), None);
}

#[test]
fn an_email_that_already_has_an_account_leads_to_sign_in_and_forgot_in_both_modes() {
    // com a confirmação ligada, o servidor devolve um usuário sem identidades; desligada, recusa com 422
    for reply in [
        Reply::Json(200, new_user(json!([]))),
        Reply::Json(
            422,
            json!({"code": 422, "error_code": "user_already_exists", "msg": "User already registered"}),
        ),
    ] {
        let storage = storage_with(None);
        let auth = Auth::new(storage.clone());
        let script = Script::new(vec![reply]);
        let SignUpResult::AlreadyRegistered { message } = signing_up(&auth, &script, &FORM, None)
        else {
            panic!("não reconheceu o e-mail que já tem conta");
        };
        assert!(message.contains("Entre com a senha"), "{message}");
        assert!(message.contains("Esqueci a senha"), "{message}");
        assert_eq!(storage.get(&key()), None);
    }
}

#[test]
fn a_field_out_of_format_asks_for_nothing_and_names_the_field() {
    let cases = [
        (
            SignUpForm { name: "  ", ..FORM },
            SignUpField::Name,
            NAME_EMPTY_TEXT,
        ),
        (
            SignUpForm {
                email: "ana@",
                ..FORM
            },
            SignUpField::Email,
            EMAIL_INVALID_TEXT,
        ),
        (
            SignUpForm {
                password: "12345",
                confirm: "12345",
                ..FORM
            },
            SignUpField::Password,
            PASSWORD_SHORT_TEXT,
        ),
        (
            SignUpForm {
                confirm: "segredo 2",
                ..FORM
            },
            SignUpField::Confirm,
            PASSWORD_MISMATCH_TEXT,
        ),
    ];
    for (form, field, text) in cases {
        let storage = storage_with(None);
        let auth = Auth::new(storage.clone());
        let script = Script::new(vec![]);
        assert_eq!(
            signing_up(&auth, &script, &form, None),
            SignUpResult::Invalid {
                message: text.to_owned(),
                field
            }
        );
        assert!(script.requests.borrow().is_empty());
    }
    // cinco letras acentuadas são dez bytes, e ainda são curtas: a conta é por letra
    let script = Script::new(vec![]);
    let five = SignUpForm {
        password: "çãõéí",
        confirm: "çãõéí",
        ..FORM
    };
    assert_eq!(
        signing_up(&Auth::new(storage_with(None)), &script, &five, None),
        SignUpResult::Invalid {
            message: PASSWORD_SHORT_TEXT.to_owned(),
            field: SignUpField::Password
        }
    );
    // seis caracteres bastam, contados como letras (não bytes)
    let script = Script::new(vec![Reply::Json(200, new_user(json!([{}])))]);
    let six = SignUpForm {
        password: "çãõéíú",
        confirm: "çãõéíú",
        ..FORM
    };
    let out = signing_up(&Auth::new(storage_with(None)), &script, &six, None);
    assert!(
        matches!(out, SignUpResult::AwaitingConfirmation { .. }),
        "{out:?}"
    );
}

#[test]
fn the_refusals_name_the_field_when_there_is_one_and_have_no_english() {
    let cases = [
        (
            Reply::Json(
                422,
                json!({"code": 422, "error_code": "weak_password", "msg": "Password should be at least 6 characters.", "weak_password": {"reasons": ["length"]}}),
            ),
            Some(SignUpField::Password),
            "fraca",
        ),
        (
            Reply::Json(
                400,
                json!({"code": 400, "error_code": "email_address_invalid", "msg": "Email address \"x\" is invalid"}),
            ),
            Some(SignUpField::Email),
            "Confira se está escrito certo",
        ),
        (
            Reply::Json(
                429,
                json!({"code": 429, "error_code": "over_email_send_rate_limit", "msg": "email rate limit exceeded"}),
            ),
            None,
            "Espere alguns minutos",
        ),
        (
            Reply::Json(
                422,
                json!({"code": 422, "error_code": "signup_disabled", "msg": "Signups not allowed for this instance"}),
            ),
            None,
            "não está aceitando contas novas",
        ),
        (Reply::Network, None, "Confira a conexão"),
    ];
    for (reply, want_field, want) in cases {
        let storage = storage_with(None);
        let auth = Auth::new(storage.clone());
        let script = Script::new(vec![reply]);
        let SignUpResult::Failed { message, field } = signing_up(&auth, &script, &FORM, None)
        else {
            panic!("{want}");
        };
        assert_eq!(field, want_field, "{want}");
        assert!(message.contains(want), "{message}");
        for english in [
            "rate limit",
            "Password",
            "Signups",
            "Failed to fetch",
            "Email address",
        ] {
            assert!(!message.contains(english), "{message}");
        }
        assert_eq!(storage.get(&key()), None);
    }
}
