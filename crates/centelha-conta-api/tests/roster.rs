//! As criaturas da mesa (tarefa 098) pelo pacote da conta: a sessão, a ordem dos pedidos, o que a falta de sessão faz
//! e o trait que a tela recebe. Respostas roteirizadas e relógio dado; sem rede. Os pedidos e o que a página diz têm
//! paridade própria com o site atual (`centelha-supabase`, `tests/creatures_page.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_conta_api::tables::SessionApi;
use centelha_supabase::{
    Auth, Client, Config, Error, MemoryStorage, Remote, Request, Response, RosterApi,
    RosterContext, RosterEdit, RosterRead, RosterWrite, SessionStorage, Transport, VariantFields,
    storage_key,
};
use serde_json::{Value, json};

const URL: &str = "https://abcd.exemplo.invalid";
const NOW: i64 = 1_800_000_000_000;
const USER: &str = "00000000-0000-4000-8000-000000000001";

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

fn route(r: &Request) -> &'static str {
    let (m, u) = (r.method.as_str(), r.url.as_str());
    if u.contains("/auth/v1/token") {
        "renova"
    } else if m == "GET" && u.contains("/rest/v1/mesa_criaturas?") {
        "lista"
    } else if m == "POST" && u.contains("/rest/v1/mesa_criaturas") {
        "insere"
    } else if m == "PATCH" && u.contains("/rest/v1/mesa_criaturas?") {
        "atualiza"
    } else if m == "DELETE" && u.contains("/rest/v1/mesa_criaturas?") {
        "apaga"
    } else {
        panic!("pedido desconhecido: {m} {u}")
    }
}

struct Script {
    replies: RefCell<HashMap<&'static str, VecDeque<Value>>>,
    requests: RefCell<Vec<Request>>,
}

impl Script {
    fn new(replies: Vec<(&'static str, Value)>) -> Self {
        let mut map: HashMap<&'static str, VecDeque<Value>> = HashMap::new();
        for (k, v) in replies {
            map.entry(k).or_default().push_back(v);
        }
        Script {
            replies: RefCell::new(map),
            requests: RefCell::new(Vec::new()),
        }
    }

    /// As rotas, na ordem em que os pedidos saíram.
    fn order(&self) -> Vec<&'static str> {
        self.requests.borrow().iter().map(route).collect()
    }
}

impl Transport for &Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(&request);
        self.requests.borrow_mut().push(request);
        let r = {
            let mut replies = self.replies.borrow_mut();
            match replies.get_mut(key) {
                Some(q) if q.len() > 1 => q.pop_front().unwrap(),
                Some(q) if q.len() == 1 => q[0].clone(),
                _ => json!({"status": 599, "json": {"message": "resposta que o cenário não deu"}}),
            }
        };
        if r["network"] == json!(true) {
            return Err(Error::Transport {
                name: "TypeError".into(),
                message: "Failed to fetch".into(),
            });
        }
        let status = r["status"].as_u64().unwrap() as u16;
        Ok(Response {
            status,
            headers: Vec::new(),
            body: r["json"].to_string(),
        })
    }
}

fn config() -> Config {
    Config::new(URL, "anon-de-teste")
}

fn stored(expires_at_seconds: i64) -> String {
    json!({
        "access_token": "acesso-de-teste",
        "token_type": "bearer",
        "expires_in": 3600,
        "expires_at": expires_at_seconds,
        "refresh_token": "renovacao-de-teste",
        "user": {"id": USER, "email": "ana@exemplo.invalid", "user_metadata": {"nome": "Ana"}},
    })
    .to_string()
}

fn auth(text: Option<&str>) -> Auth<Shared> {
    let s = Shared(Rc::new(MemoryStorage::new()));
    if let Some(t) = text {
        s.set(&storage_key(&config()), t);
    }
    Auth::new(s)
}

fn ok(json: Value) -> Value {
    json!({"status": 200, "json": json})
}

fn valid() -> String {
    stored(NOW / 1000 + 3600)
}

fn api<'a>(a: &'a Auth<Shared>, c: &'a Client<&'a Script>) -> SessionApi<'a, &'a Script, Shared> {
    SessionApi::new(a, c, || NOW)
}

fn ctx() -> RosterContext {
    RosterContext {
        table_id: "00000000-0000-4000-8000-0000000000a1".into(),
        is_master: true,
    }
}

#[test]
fn without_a_session_nothing_is_asked_and_every_call_says_so() {
    let script = Script::new(vec![]);
    let (a, c) = (auth(None), Client::new(config(), &script));
    let api = api(&a, &c);
    assert_eq!(block_on(api.roster_read(&ctx())), Remote::NoSession);
    assert_eq!(
        block_on(api.roster_add(&ctx(), "goblin")),
        Remote::NoSession
    );
    assert_eq!(
        block_on(api.roster_toggle_visible("r1", false)),
        Remote::NoSession
    );
    assert_eq!(
        block_on(api.roster_save_variant("r1", &VariantFields::default(), None)),
        Remote::NoSession
    );
    let edit = RosterEdit::Remove { id: "r1".into() };
    assert_eq!(block_on(api.roster_edit(&edit)), Remote::NoSession);
    assert!(script.order().is_empty());
}

#[test]
fn with_a_session_the_calls_reach_the_server_in_the_page_order() {
    let script = Script::new(vec![
        ("lista", ok(json!([{"id": "r1", "monstro_id": "goblin"}]))),
        ("insere", json!({"status": 201, "json": null})),
        ("atualiza", json!({"status": 204, "json": null})),
        ("apaga", json!({"status": 204, "json": null})),
    ]);
    let (a, c) = (auth(Some(&valid())), Client::new(config(), &script));
    let api = api(&a, &c);
    let Remote::Ready(RosterRead::Rows(rows)) = block_on(api.roster_read(&ctx())) else {
        panic!("esperava a lista");
    };
    assert_eq!(rows[0].creature_id.as_deref(), Some("goblin"));
    assert_eq!(
        block_on(api.roster_add(&ctx(), "goblin")),
        Remote::Ready(RosterWrite::Done)
    );
    assert_eq!(
        block_on(api.roster_toggle_visible("r1", false)),
        Remote::Ready(RosterWrite::Done)
    );
    let edit = RosterEdit::Remove { id: "r1".into() };
    assert_eq!(block_on(api.roster_edit(&edit)), Remote::Ready(()));
    assert_eq!(script.order(), ["lista", "insere", "atualiza", "apaga"]);
}

#[test]
fn an_expired_session_is_renewed_before_the_call() {
    let script = Script::new(vec![
        (
            "renova",
            ok(
                json!({"access_token": "novo", "token_type": "bearer", "expires_in": 3600, "refresh_token": "r2", "user": {"id": USER}}),
            ),
        ),
        ("lista", ok(json!([]))),
    ]);
    let (a, c) = (
        auth(Some(&stored(NOW / 1000 - 10))),
        Client::new(config(), &script),
    );
    let api = api(&a, &c);
    assert!(matches!(
        block_on(api.roster_read(&ctx())),
        Remote::Ready(RosterRead::Rows(_))
    ));
    assert_eq!(script.order(), ["renova", "lista"]);
}
