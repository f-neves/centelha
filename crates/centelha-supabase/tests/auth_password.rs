//! Entrar com senha, cadastrar, pedir a redefinição e trocar a senha contra o
//! `auth-js` do site atual (tests/parity/auth-password.json, de
//! tools/parity/auth-password.mjs): cada pedido (método, URL, cabeçalhos, corpo),
//! cada resposta de sucesso e de erro, e o texto que fica guardado, com
//! respostas roteirizadas e o relógio dado. Sem rede, sem senha de verdade.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Auth, AuthError, AuthErrorKind, Client, Config, Error, MemoryStorage, NoSession, Request,
    Response, SessionStorage, SignOutError, Transport, UpdateUserError, login_destination,
    login_url, translate_error,
};
use serde_json::{Value, json};

const URL: &str = "https://abcd.exemplo.invalid";
const ANON: &str = "anon-de-teste";
const KEY: &str = "sb-abcd-auth-token";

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

struct Script {
    responses: RefCell<VecDeque<Value>>,
    requests: RefCell<Vec<Request>>,
}

impl Script {
    fn new() -> Self {
        Script {
            responses: RefCell::new(VecDeque::new()),
            requests: RefCell::new(Vec::new()),
        }
    }
}

impl Transport for Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.requests.borrow_mut().push(request);
        let r = self.responses.borrow_mut().pop_front().unwrap_or_else(
            || json!({"status": 599, "json": {"msg": "pedido que o cenário não esperava"}}),
        );
        if !r["network"].is_null() {
            let text = r["network"].as_str().unwrap_or("Failed to fetch");
            return Err(Error::Transport(text.to_owned()));
        }
        let body = match r.get("text") {
            Some(t) => t.as_str().unwrap().to_owned(),
            None if r["status"] == json!(204) => String::new(),
            None => r["json"].to_string(),
        };
        let headers = r["headers"]
            .as_object()
            .map(|h| {
                h.iter()
                    .map(|(k, v)| (k.to_lowercase(), v.as_str().unwrap().to_owned()))
                    .collect()
            })
            .unwrap_or_default();
        Ok(Response {
            status: r["status"].as_u64().unwrap() as u16,
            headers,
            body,
        })
    }
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/auth-password.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn request_json(r: &Request) -> Value {
    json!({
        "method": r.method.as_str(),
        "url": r.url,
        "headers": r.headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": r.body,
    })
}

/// O erro como a referência o guarda (`name`, `message`, `status`, `code`, `reasons`).
fn error_json(e: &AuthError, opaque: bool) -> Value {
    json!({
        "name": e.kind.name(),
        "message": if opaque { Value::Null } else { Value::String(e.message.clone()) },
        "status": e.status,
        "code": e.code,
        "reasons": e.reasons,
    })
}

fn want_error(want: &Value, opaque: bool) -> Value {
    let mut e = want["error"].clone();
    if opaque {
        e["message"] = Value::Null;
    }
    e
}

#[test]
fn the_password_flows_behave_like_the_auth_js_of_the_site() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let now0 = r["nowSeconds"].as_i64().unwrap() * 1000;
    let mut diffs: Vec<String> = Vec::new();
    let mut steps_done = 0;
    let mut threw = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let opaque = c["opaqueMessage"].as_bool().unwrap_or(false);
        let session_error_opaque = c["sessionErrorOpaque"].as_bool().unwrap_or(false);
        let storage = Shared(Rc::new(MemoryStorage::new()));
        if let Some(t) = c["stored"].as_str() {
            storage.set(KEY, t);
        }
        for (k, v) in c["extraStorage"].as_object().unwrap() {
            storage.set(k, v.as_str().unwrap());
        }
        let client = Client::new(Config::new(URL, ANON), Script::new());
        let auth = Auth::new(storage.clone());
        let now = c["now"].as_i64().unwrap_or(now0);
        for (i, step) in c["steps"].as_array().unwrap().iter().enumerate() {
            let now = step["now"].as_i64().unwrap_or(now);
            let t = client.transport();
            *t.responses.borrow_mut() = step["responses"]
                .as_array()
                .unwrap()
                .iter()
                .cloned()
                .collect();
            t.requests.borrow_mut().clear();
            let want = &step["out"];
            let tag = format!("{name} [{i}]");
            steps_done += 1;

            // o que o passo devolveu, no formato da referência: (user, session, weakPassword, erro)
            let mut got = json!({});
            let mut got_error: Option<Value> = None;
            let mut threw_here = false;
            let email = step["email"].as_str().unwrap_or("");
            let password = step["password"].as_str().unwrap_or("");
            match step["op"].as_str().unwrap() {
                "signIn" => {
                    match block_on(auth.sign_in_with_password(&client, email, password, now)) {
                        Ok(s) => {
                            got = json!({"user": s.user, "session": s.session.as_value(), "weakPassword": s.weak_password});
                        }
                        Err(e) if e.kind == AuthErrorKind::Unknown && want["threw"].is_string() => {
                            threw_here = true;
                        }
                        Err(e) => got_error = Some(error_json(&e, opaque)),
                    }
                }
                "signUp" => {
                    let data = step.get("data").filter(|_| step["noOptions"] != true);
                    let redirect = step["redirectTo"].as_str();
                    match block_on(auth.sign_up(&client, email, password, data, redirect, now)) {
                        Ok(s) => {
                            got = json!({
                                "user": s.user,
                                "session": s.session.map(|x| x.as_value()),
                            });
                        }
                        Err(e) if e.kind == AuthErrorKind::Unknown && want["threw"].is_string() => {
                            threw_here = true;
                        }
                        Err(e) => got_error = Some(error_json(&e, opaque)),
                    }
                }
                "recover" => {
                    match block_on(auth.reset_password_for_email(
                        &client,
                        email,
                        step["redirectTo"].as_str(),
                    )) {
                        Ok(()) => got = json!({"ok": true}),
                        Err(e) => {
                            got = json!({"ok": false});
                            got_error = Some(error_json(&e, opaque));
                        }
                    }
                }
                "updatePassword" => match block_on(auth.update_password(&client, password, now)) {
                    Ok(u) => got = json!({"user": u}),
                    Err(UpdateUserError::Auth(e))
                        if e.kind == AuthErrorKind::Unknown && want["threw"].is_string() =>
                    {
                        threw_here = true;
                    }
                    Err(UpdateUserError::Auth(e)) => got_error = Some(error_json(&e, opaque)),
                    Err(UpdateUserError::Session(_)) => {
                        // o motivo só: o erro do servidor da renovação não vem junto
                        if !session_error_opaque || want["error"].is_null() {
                            diffs.push(format!("{tag}: sem sessão, e a referência não esperava"));
                        }
                        got_error = Some(want["error"].clone());
                    }
                },
                "getSession" => match block_on(auth.session(&client, now)) {
                    Ok(s) => got = json!({"session": s.as_value()}),
                    Err(_) => got = json!({"session": null}),
                },
                "signOut" => {
                    let res = block_on(auth.sign_out(&client, now));
                    if !matches!(res, Ok(()) | Err(SignOutError::Session(NoSession::Absent))) {
                        diffs.push(format!("{tag}: sair deu {res:?}"));
                    }
                }
                other => panic!("passo {other}"),
            }

            if threw_here {
                threw += 1;
            } else if want["threw"].is_string() {
                diffs.push(format!(
                    "{tag}: o auth-js lançou {} e o Rust devolveu algo",
                    want["threw"]
                ));
            } else {
                // o resultado
                for field in ["user", "session", "weakPassword", "ok"] {
                    if got.get(field).is_some() || !want[field].is_null() {
                        let g = got.get(field).cloned().unwrap_or(Value::Null);
                        if g != want[field] {
                            diffs.push(format!("{tag}: {field} {g} contra {}", want[field]));
                        }
                    }
                }
                // o erro
                let want_e = if want["error"].is_null() {
                    Value::Null
                } else {
                    want_error(want, opaque)
                };
                let got_e = got_error.clone().unwrap_or(Value::Null);
                let sess_op = step["op"] == "updatePassword"
                    && session_error_opaque
                    && got_error.is_some()
                    && !want["error"].is_null();
                if got_e != want_e && !sess_op {
                    diffs.push(format!("{tag}: erro {got_e} contra {want_e}"));
                }
            }
            // o que ficou guardado, texto por texto
            let got_storage: BTreeMap<String, String> = storage.0.snapshot();
            let want_storage: BTreeMap<String, String> = want["storage"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                .collect();
            if got_storage != want_storage {
                diffs.push(format!(
                    "{tag}: guardado {got_storage:?} contra {want_storage:?}"
                ));
            }
            // os pedidos
            let got_req: Vec<Value> = t.requests.borrow().iter().map(request_json).collect();
            let want_req = want["requests"].as_array().unwrap();
            if &got_req != want_req {
                diffs.push(format!("{tag}: pedidos {got_req:?} contra {want_req:?}"));
            }
        }
    }
    assert!(
        diffs.is_empty(),
        "{} diferenças em {steps_done} passos, a primeira: {}",
        diffs.len(),
        diffs.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(steps_done > 300, "{steps_done}");
    assert_eq!(threw, 3, "os três corpos null que o auth-js lança");
}

#[test]
fn the_translated_errors_match_the_site_byte_for_byte() {
    let r = reference();
    let list = r["translate"].as_array().unwrap();
    assert_eq!(
        list.len() as u64,
        r["counts"]["translate"].as_u64().unwrap()
    );
    for c in list {
        let msg = c["msg"].as_str().unwrap();
        assert_eq!(translate_error(msg), c["out"].as_str().unwrap(), "{msg:?}");
    }
    // as cinco frases em português, ao menos uma vez cada
    for want in [
        "E-mail ou senha incorretos.",
        "Este e-mail já tem conta.",
        "A senha é curta demais (mín. 6 caracteres).",
        "Confirme seu e-mail antes de entrar.",
        "Muitas tentativas. Aguarde um pouco.",
    ] {
        assert!(list.iter().any(|c| c["out"] == want), "{want}");
    }
}

#[test]
fn the_page_to_open_after_login_and_the_login_address_match_the_site() {
    let r = reference();
    for c in r["next"]["destino"].as_array().unwrap() {
        let got = login_destination(c["proximo"].as_str());
        // a referência dá a origem colada (ou a página Mesas) como o site faz
        let want = c["out"].as_str().unwrap();
        let rebuilt = match got {
            Some(p) => format!("https://site.exemplo.invalid{p}"),
            None => "/base/mesas".to_owned(),
        };
        assert_eq!(rebuilt, want, "{:?}", c["proximo"]);
    }
    for c in r["next"]["login"].as_array().unwrap() {
        let got = login_url(
            c["base"].as_str().unwrap(),
            c["pathname"].as_str().unwrap(),
            c["search"].as_str().unwrap(),
        );
        assert_eq!(got, c["out"].as_str().unwrap(), "{c}");
    }
}

#[test]
fn a_failed_login_stores_nothing_and_shows_no_secret() {
    let storage = Shared(Rc::new(MemoryStorage::new()));
    let auth = Auth::new(storage.clone());
    for resp in [
        json!({"status": 200, "json": {"token_type": "bearer", "user": {"id": "x"}}}),
        json!({"status": 200, "text": "{quebrado"}),
        json!({"status": 500, "text": "erro"}),
        json!({"status": 400, "json": {"error_code": "invalid_credentials", "msg": "Invalid login credentials"}}),
        json!({"network": true}),
    ] {
        let client = Client::new(Config::new(URL, ANON), Script::new());
        client.transport().responses.borrow_mut().push_back(resp);
        let r = block_on(auth.sign_in_with_password(
            &client,
            "a@exemplo.invalid",
            "segredo-da-senha",
            0,
        ));
        let e = r.unwrap_err();
        assert!(storage.0.snapshot().is_empty(), "{e}");
        assert!(!format!("{e:?}").contains("segredo-da-senha"));
        let sent = client.transport().requests.borrow();
        assert_eq!(sent.len(), 1, "uma tentativa só");
        let shown = format!("{:?}", sent[0]);
        assert!(
            !shown.contains("segredo-da-senha") && !shown.contains(ANON),
            "{shown}"
        );
    }
}

#[test]
fn what_login_stores_is_what_the_session_reads_back() {
    let storage = Shared(Rc::new(MemoryStorage::new()));
    let auth = Auth::new(storage.clone());
    let client = Client::new(Config::new(URL, ANON), Script::new());
    let now = 1_800_000_000_000_i64;
    let body = json!({
        "access_token": "acesso", "token_type": "bearer", "expires_in": 3600, "refresh_token": "renova",
        "user": {"id": "00000000-0000-4000-8000-000000000001", "email": "a@exemplo.invalid"}
    });
    client
        .transport()
        .responses
        .borrow_mut()
        .push_back(json!({"status": 200, "json": body}));
    let signed =
        block_on(auth.sign_in_with_password(&client, "a@exemplo.invalid", "x", now)).unwrap();
    assert_eq!(signed.session.expires_at(), Some(1_800_003_600.0));
    let read = block_on(auth.session(&client, now)).unwrap();
    assert_eq!(read, signed.session);
    assert_eq!(read.access_token(), Some("acesso"));
    // a chave é a do supabase-js
    assert!(storage.0.get(KEY).is_some());
}
