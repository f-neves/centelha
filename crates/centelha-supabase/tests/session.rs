//! A sessão contra o `auth-js` do site atual (tests/parity/session.json, de
//! tools/parity/session.mjs): o que se lê do armazenamento, o que se renova e se
//! guarda (o texto, byte a byte), o que se apaga, o retorno pela URL e o sair,
//! o pedido do link, criar a conta (`cadastro:*`, tarefa 134) e o sair, com respostas roteirizadas e o relógio
//! dado. Sem rede.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Auth, AuthError, Client, Config, Error, MemoryStorage, NoSession, Request, Response,
    SessionStorage, SignOutError, SignUp, Transport, UrlOutcome, storage_key,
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
    during: RefCell<Option<Value>>,
    storage: Shared,
}

impl Transport for Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.requests.borrow_mut().push(request);
        if let Some(d) = self.during.borrow_mut().take() {
            if d["delete"] == json!(true) {
                self.storage.remove(KEY);
            } else {
                self.storage.set(KEY, d["set"].as_str().unwrap());
            }
        }
        let r = self.responses.borrow_mut().pop_front().unwrap_or_else(
            || json!({"status": 599, "json": {"msg": "pedido que o cenário não esperava"}}),
        );
        if r["network"] == json!(true) {
            return Err(Error::transport("Failed to fetch"));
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
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/session.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// O erro como o gerador o grava (`name`, `message`, `status`, `code`); `opaque` apaga a mensagem, que no
/// corpo que não é JSON é o texto do V8.
fn auth_error_json(e: &AuthError, opaque: bool) -> Value {
    json!({
        "name": e.kind.name(),
        "message": if opaque { Value::Null } else { Value::String(e.message.clone()) },
        "status": e.status,
        "code": e.code,
    })
}

fn request_json(r: &Request) -> Value {
    json!({
        "method": r.method.as_str(),
        "url": r.url,
        "headers": r.headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": r.body,
    })
}

#[test]
fn the_session_behaves_like_the_auth_js_of_the_site() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let now0 = r["nowSeconds"].as_i64().unwrap() * 1000;
    let mut diffs: Vec<String> = Vec::new();
    let (mut steps_done, mut retried) = (0, 0);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let storage = Shared(Rc::new(MemoryStorage::new()));
        if let Some(t) = c["stored"].as_str() {
            storage.set(KEY, t);
        }
        for (k, v) in c["extraStorage"].as_object().unwrap() {
            storage.set(k, v.as_str().unwrap());
        }
        let script = Script {
            responses: RefCell::new(VecDeque::new()),
            requests: RefCell::new(Vec::new()),
            during: RefCell::new(None),
            storage: storage.clone(),
        };
        let client = Client::new(Config::new(URL, ANON), script);
        let auth = Auth::new(storage.clone());
        let mut now = now0;
        for (i, step) in c["steps"].as_array().unwrap().iter().enumerate() {
            if let Some(n) = step["now"].as_i64() {
                now = n;
            }
            let t = client.transport();
            *t.responses.borrow_mut() = step["responses"]
                .as_array()
                .unwrap()
                .iter()
                .cloned()
                .collect();
            t.requests.borrow_mut().clear();
            *t.during.borrow_mut() = step.get("during").cloned();
            let want = &step["out"];
            let tag = format!("{name} [{i}]");
            let mut sign_out: Option<Result<(), SignOutError>> = None;
            let mut otp: Option<Result<(), AuthError>> = None;
            let mut sign_up: Option<Result<SignUp, AuthError>> = None;
            let mut hash_cleared = false;
            let session = match step["op"].as_str().unwrap() {
                "getSession" => block_on(auth.session(&client, now)),
                "otp" => {
                    let email = step["email"].as_str().unwrap();
                    otp = Some(block_on(
                        client.send_login_link(email, step["redirectTo"].as_str()),
                    ));
                    Err(NoSession::Absent)
                }
                "signUp" => {
                    let res = block_on(auth.sign_up(
                        &client,
                        step["email"].as_str().unwrap(),
                        step["password"].as_str().unwrap(),
                        step["nome"].as_str().unwrap(),
                        step["redirectTo"].as_str(),
                        now,
                    ));
                    let session = match &res {
                        Ok(SignUp::SignedIn(s)) => Ok(s.clone()),
                        _ => Err(NoSession::Absent),
                    };
                    sign_up = Some(res);
                    session
                }
                "signOut" => {
                    let res = block_on(auth.sign_out(&client, now));
                    sign_out = Some(res);
                    Err(NoSession::Absent)
                }
                "url" => {
                    let o = block_on(auth.accept_url(&client, step["href"].as_str().unwrap(), now));
                    hash_cleared = matches!(
                        o,
                        UrlOutcome::Signed {
                            clear_hash: true,
                            ..
                        }
                    );
                    block_on(auth.session(&client, now))
                }
                other => panic!("passo {other}"),
            };
            steps_done += 1;
            // a sessão devolvida
            let got_session = session.map_or(Value::Null, |s| s.as_value());
            if got_session != want["session"] {
                diffs.push(format!(
                    "{tag}: sessão {got_session} contra {}",
                    want["session"]
                ));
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
            // os pedidos: o auth-js repete a renovação quando a rede cai; o Rust faz uma tentativa só
            let got_req: Vec<Value> = t.requests.borrow().iter().map(request_json).collect();
            let want_req = want["requests"].as_array().unwrap();
            if want_req.len() > got_req.len()
                && !got_req.is_empty()
                && got_req.len() == 1
                && want_req[1..].iter().all(|x| *x == want_req[0])
            {
                retried += 1;
                if got_req[0] != want_req[0] {
                    diffs.push(format!(
                        "{tag}: primeiro pedido {} contra {}",
                        got_req[0], want_req[0]
                    ));
                }
            } else if &got_req != want_req {
                diffs.push(format!("{tag}: pedidos {got_req:?} contra {want_req:?}"));
            }
            if let Some(hash) = want.get("hashAssigned") {
                let want_cleared = !hash.as_array().unwrap().is_empty();
                if hash_cleared != want_cleared {
                    diffs.push(format!(
                        "{tag}: limpar a hash {hash_cleared} contra {want_cleared}"
                    ));
                }
            }
            if let Some(res) = sign_up {
                let opaque = c["opaqueMessage"].as_bool().unwrap_or(false);
                let want_err = &want["signUpError"];
                match (&res, want_err.is_null()) {
                    (Ok(outcome), true) => {
                        let got_user = outcome.user().cloned().unwrap_or(Value::Null);
                        if got_user != want["signUpUser"] {
                            diffs.push(format!(
                                "{tag}: usuário {got_user} contra {}",
                                want["signUpUser"]
                            ));
                        }
                    }
                    (Err(e), false) => {
                        if !want["signUpUser"].is_null() {
                            diffs.push(format!("{tag}: o erro veio com usuário"));
                        }
                        let got = auth_error_json(e, opaque);
                        let mut want_e = want_err.clone();
                        if opaque {
                            want_e["message"] = Value::Null;
                        }
                        if got != want_e {
                            diffs.push(format!("{tag}: erro do cadastro {got} contra {want_e}"));
                        }
                    }
                    _ => diffs.push(format!("{tag}: o cadastro deu {res:?} contra {want_err}")),
                }
            }
            if let Some(res) = otp {
                let opaque = c["opaqueMessage"].as_bool().unwrap_or(false);
                let want_err = &want["otpError"];
                match (&res, want_err.is_null()) {
                    (Ok(()), true) => {}
                    (Err(e), false) => {
                        let got = auth_error_json(e, opaque);
                        let mut want_e = want_err.clone();
                        if opaque {
                            want_e["message"] = Value::Null;
                        }
                        if got != want_e {
                            diffs.push(format!("{tag}: erro do link {got} contra {want_e}"));
                        }
                    }
                    _ => diffs.push(format!("{tag}: o link deu {res:?} contra {want_err}")),
                }
            }
            if let Some(res) = sign_out {
                let want_err = &want["signOutError"];
                match (&res, want_err.is_null()) {
                    (Ok(()), true) => {}
                    (Err(SignOutError::Request(e)), false) => {
                        let status = match e {
                            Error::Http { status, .. } => u64::from(*status),
                            _ => 0,
                        };
                        if status != want_err["status"].as_u64().unwrap() {
                            diffs.push(format!("{tag}: status do erro {status} contra {want_err}"));
                        }
                    }
                    (Err(SignOutError::Session(_)), false) => {}
                    _ => diffs.push(format!("{tag}: sair deu {res:?} contra {want_err}")),
                }
            }
        }
    }
    println!(
        "sessão: {} cenários, {steps_done} passos, {retried} com a repetição do auth-js a menos, {} diferenças",
        cases.len(),
        diffs.len()
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs[..diffs.len().min(30)].join("\n")
    );
}

#[test]
fn the_storage_key_is_the_one_supabase_js_picks() {
    let r = reference();
    let keys = r["keys"].as_array().unwrap();
    assert_eq!(keys.len() as u64, r["counts"]["keys"].as_u64().unwrap());
    for k in keys {
        let got = storage_key(&Config::new(k["url"].as_str().unwrap(), "anon"));
        assert_eq!(got, k["key"].as_str().unwrap(), "{}", k["url"]);
    }
}

#[test]
fn the_reference_covers_every_branch() {
    let r = reference();
    let names: Vec<&str> = r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["name"].as_str().unwrap())
        .collect();
    for prefix in [
        "margem:",
        "renova:",
        "recusa:vencida:",
        "recusa:perto:",
        "recusa:perto85:",
        "laco:",
        "lida:",
        "guarda:",
        "url:",
        "sair:",
        "link:pedir:",
        "cadastro:",
    ] {
        assert!(
            names.iter().filter(|n| n.starts_with(prefix)).count() >= 3,
            "{prefix}"
        );
    }
}

/// A renovação de uma sessão vencida: o que ela deu e quantos pedidos fez até agora.
fn renew(auth: &Auth<Shared>, client: &Client<Script>, now_ms: i64) -> (Option<NoSession>, usize) {
    let out = block_on(auth.session(client, now_ms));
    (out.err(), client.transport().requests.borrow().len())
}

#[test]
fn the_network_back_forgets_only_the_failure_of_the_network() {
    const NOW: i64 = 1_800_000_000_000;
    let good = json!({"status": 200, "json": {"access_token": "novo", "refresh_token": "r2", "expires_in": 3600, "token_type": "bearer", "user": {"id": "u1"}}});
    // a falha, o motivo, e se a volta da rede a esquece
    for (fault, why, forgets) in [
        (json!({"network": true}), NoSession::Unreachable, true),
        (
            json!({"status": 503, "json": {}}),
            NoSession::Unreachable,
            false,
        ),
        (
            json!({"status": 429, "json": {"msg": "devagar"}}),
            NoSession::Refused,
            false,
        ),
        (
            json!({"status": 400, "json": {"msg": "não"}}),
            NoSession::Refused,
            false,
        ),
        (
            json!({"status": 401, "json": {"msg": "não"}}),
            NoSession::Refused,
            false,
        ),
    ] {
        let storage = Shared(Rc::new(MemoryStorage::new()));
        let old = r#"{"access_token":"velho","refresh_token":"r1","expires_at":1799999000,"token_type":"bearer","user":{"id":"u1"}}"#;
        storage.set(KEY, old);
        let client = Client::new(
            Config::new(URL, ANON),
            Script {
                responses: RefCell::new(VecDeque::from([fault.clone(), good.clone()])),
                requests: RefCell::default(),
                during: RefCell::default(),
                storage: storage.clone(),
            },
        );
        let auth = Auth::new(storage.clone());
        assert_eq!(renew(&auth, &client, NOW), (Some(why), 1), "{fault}");
        // a recusa apaga a sessão vencida: posta de volta, mostra que o bloqueio ainda está lá
        storage.set(KEY, old);
        assert_eq!(renew(&auth, &client, NOW + 1_000).1, 1, "{fault}");
        auth.network_back();
        let (left, asked) = renew(&auth, &client, NOW + 2_000);
        assert_eq!(
            (left.is_none(), asked),
            (forgets, 1 + usize::from(forgets)),
            "{fault}"
        );
        if !forgets {
            assert_eq!(renew(&auth, &client, NOW + 60_000), (None, 2), "{fault}");
        }
    }
}

#[test]
fn no_secret_is_printed() {
    let storage = Shared(Rc::new(MemoryStorage::new()));
    storage.set(
        KEY,
        r#"{"access_token":"segredo-a","refresh_token":"segredo-r","expires_at":1}"#,
    );
    let c = centelha_supabase::parse_stored(storage.get(KEY).as_deref());
    let shown = format!("{c:?}");
    assert!(!shown.contains("segredo"), "{shown}");
    let req = centelha_supabase::refresh_request(&Config::new(URL, ANON), "segredo-r");
    let shown = format!("{req:?}");
    assert!(
        !shown.contains("segredo") && !shown.contains(ANON),
        "{shown}"
    );
    // o armazenamento com a sessão dentro também não mostra o token
    let shown = format!("{:?}", storage.0);
    assert!(
        !shown.contains("segredo") && !shown.contains("access_token"),
        "{shown}"
    );
    assert!(shown.contains("keys"), "{shown}");
}
