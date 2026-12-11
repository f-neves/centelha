//! As preferências da conta (tarefa 105, item 6 da 121) com transporte de mentira: o pedido de `config_query` (a
//! leitura) e o de `config_mutation` (a gravação), como o `postgrest-js` do site atual os monta, e a gravação que
//! não sai quando a sessão passou a ser de outra conta (item 2 da 123). Sem rede.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_conta_api::preferences::{read_config, save_config};
use centelha_supabase::{
    AccountConfig, Auth, Client, Config, ConfigRead, ConfigSaved, Error, MemoryStorage, Request,
    Response, SessionStorage, Transport, storage_key,
};
use serde_json::{Value, json};

const URL: &str = "https://abcd.exemplo.invalid";
const NOW: i64 = 1_800_000_000_000;
const USER: &str = "00000000-0000-4000-8000-000000000106";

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

fn route(r: &Request) -> String {
    if r.url.starts_with(&format!("{URL}/rest/v1/profiles")) {
        return "profiles".to_owned();
    }
    panic!("pedido desconhecido: {} {}", r.method.as_str(), r.url)
}

/// As respostas de cada rota (`{"status", "json"}` ou `{"network": true}`) e os pedidos feitos.
struct Script {
    replies: HashMap<&'static str, Value>,
    requests: RefCell<Vec<Request>>,
}

impl Script {
    fn new(replies: &[(&'static str, Value)]) -> Self {
        Script {
            replies: replies.iter().cloned().collect(),
            requests: RefCell::new(Vec::new()),
        }
    }
}

impl Transport for &Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(&request);
        self.requests.borrow_mut().push(request);
        let r = self
            .replies
            .get(key.as_str())
            .cloned()
            .unwrap_or_else(|| json!({"status": 599, "json": {"message": "fora do cenário"}}));
        if r["network"] == json!(true) {
            return Err(Error::Transport {
                name: "TypeError".into(),
                message: "Failed to fetch".into(),
            });
        }
        Ok(Response {
            status: u16::try_from(r["status"].as_u64().unwrap()).unwrap(),
            headers: Vec::new(),
            body: r["json"].to_string(),
        })
    }
}

fn config() -> Config {
    Config::new(URL, "anon-de-teste")
}

fn stored() -> String {
    json!({
        "access_token": "acesso-de-teste",
        "token_type": "bearer",
        "expires_in": 3600,
        "expires_at": NOW / 1000 + 3600,
        "refresh_token": "renovacao-de-teste",
        "user": {"id": USER, "email": "ana@exemplo.invalid"},
    })
    .to_string()
}

fn storage(logged: bool) -> Shared {
    let s = Shared(Rc::new(MemoryStorage::new()));
    if logged {
        s.set(&storage_key(&config()), &stored());
    }
    s
}

fn ok(v: Value) -> Value {
    json!({"status": 200, "json": v})
}

#[test]
fn reading_asks_for_the_config_column_of_my_profile() {
    let script = Script::new(&[("profiles", ok(json!([{"config": {"largTexto": 60}}])))]);
    let auth = Auth::new(storage(true));
    let client = Client::new(config(), &script);
    let read = block_on(read_config(&auth, &client, NOW));
    let mut want = serde_json::Map::new();
    want.insert("largTexto".into(), json!(60));
    assert_eq!(
        read,
        ConfigRead {
            config: AccountConfig::Found(want),
            owner: Some(USER.to_owned()),
        }
    );
    let reqs = script.requests.borrow();
    assert_eq!(reqs.len(), 1);
    let r = &reqs[0];
    assert_eq!(r.method.as_str(), "GET");
    assert_eq!(
        r.url,
        format!("{URL}/rest/v1/profiles?select=config&id=eq.{USER}")
    );
    assert_eq!(r.body, None);
}

#[test]
fn saving_patches_only_my_profile_with_the_whole_config() {
    let script = Script::new(&[("profiles", json!({"status": 204, "json": null}))]);
    let auth = Auth::new(storage(true));
    let client = Client::new(config(), &script);
    let cfg = json!({"fonteCorpo": 20, "cores": {"escuro": {"ink": "#e9e5d7"}}});
    let saved = block_on(save_config(
        &auth,
        &client,
        NOW,
        USER,
        cfg.as_object().unwrap(),
    ));
    assert_eq!(saved, ConfigSaved::Done);
    let reqs = script.requests.borrow();
    assert_eq!(reqs.len(), 1);
    let r = &reqs[0];
    assert_eq!(r.method.as_str(), "PATCH");
    assert_eq!(r.url, format!("{URL}/rest/v1/profiles?id=eq.{USER}"));
    let body: Value = serde_json::from_str(r.body.as_deref().unwrap()).unwrap();
    assert_eq!(body, json!({"config": cfg}));
}

#[test]
fn without_a_session_nothing_is_asked() {
    let script = Script::new(&[]);
    let auth = Auth::new(storage(false));
    let client = Client::new(config(), &script);
    assert_eq!(
        block_on(read_config(&auth, &client, NOW)),
        ConfigRead {
            config: AccountConfig::NoAccount,
            owner: None,
        }
    );
    assert_eq!(
        block_on(save_config(
            &auth,
            &client,
            NOW,
            USER,
            &serde_json::Map::new()
        )),
        ConfigSaved::Failed
    );
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn a_failed_read_has_no_owner() {
    let script = Script::new(&[(
        "profiles",
        json!({"status": 500, "json": {"code": "XX000", "message": "falhou"}}),
    )]);
    let auth = Auth::new(storage(true));
    let client = Client::new(config(), &script);
    assert_eq!(
        block_on(read_config(&auth, &client, NOW)),
        ConfigRead {
            config: AccountConfig::Failed,
            owner: None,
        }
    );
}

#[test]
fn the_session_of_another_account_gets_nothing() {
    // a tela leu a conta de Ana; noutra aba, a sessão passou a ser de Bruno (`USER`)
    let script = Script::new(&[]);
    let auth = Auth::new(storage(true));
    let client = Client::new(config(), &script);
    let cfg = json!({"cores": {"escuro": {"ink": "#e9e5d7"}}});
    let saved = block_on(save_config(
        &auth,
        &client,
        NOW,
        "00000000-0000-4000-8000-00000000a7a0",
        cfg.as_object().unwrap(),
    ));
    assert_eq!(saved, ConfigSaved::OtherAccount);
    assert!(script.requests.borrow().is_empty());
}
