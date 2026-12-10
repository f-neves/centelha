//! A página da ficha salva (tarefa 085) pelo pacote da conta: a sessão, a ordem das leituras (em fila, como a
//! página), o que a falta de sessão faz e o trait que a tela recebe. Respostas roteirizadas e relógio dado; sem
//! rede. Os pedidos, a ordem e o que a página diz têm paridade própria com o site atual (`centelha-supabase`,
//! `tests/character_page.rs`).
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

use centelha_conta_api::tables::{self, SessionApi};
use centelha_supabase::{
    Auth, Client, Config, Error, FichaApi, MemoryStorage, Opened, Request, Response,
    SessionStorage, Target, Transport, storage_key,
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
        "token"
    } else if m == "GET" && u.contains("/rest/v1/personagens?") {
        "pers"
    } else if m == "GET" && u.contains("/rest/v1/mesas?") {
        "mesa"
    } else if m == "GET" && u.contains("/rest/v1/personagem_xp?") {
        "xp"
    } else if m == "POST" && u.contains("/rest/v1/personagens") {
        "insert"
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

fn character_row() -> Value {
    json!([{
        "id": "p1", "dono_id": USER, "mesa_id": "m1", "nome": "Kael", "status": "rascunho",
        "ficha": {"id": {"nome": "Kael"}}, "descricao": "Alto.", "historia": "", "background": "",
        "anotacoes": "", "revisao_nota": "",
    }])
}

fn table_row() -> Value {
    json!([{"id": "m1", "nome": "Mesa do Norte", "mestre_id": "outro", "xp_inicial": 5}])
}

fn open(script: &Script, text: Option<&str>, target: &Target) -> Opened {
    let a = auth(text);
    let client = Client::new(config(), script);
    block_on(tables::open_character(&a, &client, NOW, target))
}

#[test]
fn the_page_opens_with_the_sessions_token_reading_in_line_like_the_site() {
    let script = Script::new(vec![
        ("pers", ok(character_row())),
        ("mesa", ok(table_row())),
        ("xp", ok(json!([{"xp": 9}]))),
    ]);
    let r = open(&script, Some(&valid()), &Target::Existing("p1".into()));
    let Opened::Ready(view) = r else {
        panic!("esperava a ficha, veio {r:?}")
    };
    assert_eq!(view.name, "Kael");
    assert_eq!(view.table_text, "Mesa: Mesa do Norte");
    assert_eq!(view.xp_note, "XP definido pelo mestre: 9");
    assert!(view.can_edit && view.is_owner && !view.is_game_master);
    // a mesa e o XP saem depois do personagem, um de cada vez, na ordem da página
    assert_eq!(script.order(), ["pers", "mesa", "xp"]);
    for r in script.requests.borrow().iter() {
        assert_eq!(r.header("authorization"), Some("Bearer acesso-de-teste"));
    }
    assert!(script.requests.borrow()[0].url.contains("id=eq.p1"));
    assert!(
        script.requests.borrow()[2]
            .url
            .contains("personagem_id=eq.p1")
    );
}

#[test]
fn without_a_session_nothing_is_asked_and_the_page_is_told_to_sign_in() {
    let script = Script::new(vec![]);
    for text in [None, Some("{}"), Some("isto não é uma sessão")] {
        let r = open(&script, text, &Target::Existing("p1".into()));
        assert_eq!(r, Opened::NoSession, "{text:?}");
    }
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn an_expired_session_is_renewed_first_and_one_the_network_cannot_renew_says_so() {
    let renewed = json!({
        "access_token": "acesso-renovado", "token_type": "bearer", "expires_in": 3600,
        "expires_at": NOW / 1000 + 3600, "refresh_token": "renovacao-nova",
        "user": {"id": USER, "email": "ana@exemplo.invalid"},
    });
    let script = Script::new(vec![
        ("token", ok(renewed)),
        (
            "pers",
            ok(json!([{"id": "p1", "dono_id": USER, "mesa_id": null}])),
        ),
    ]);
    let r = open(
        &script,
        Some(&stored(NOW / 1000 - 10)),
        &Target::Existing("p1".into()),
    );
    assert!(matches!(r, Opened::Ready(_)), "{r:?}");
    assert_eq!(script.order(), ["token", "pers"]);
    assert_eq!(
        script.requests.borrow()[1].header("authorization"),
        Some("Bearer acesso-renovado")
    );
    let down = Script::new(vec![("token", json!({"network": true}))]);
    let r = open(
        &down,
        Some(&stored(NOW / 1000 - 10)),
        &Target::Existing("p1".into()),
    );
    assert_eq!(r, Opened::Unreachable);
}

#[test]
fn a_missing_target_asks_nothing_and_a_new_character_goes_to_its_page() {
    let script = Script::new(vec![]);
    let r = open(&script, Some(&valid()), &Target::Missing);
    assert_eq!(r, Opened::Failed("Personagem não informado.".into()));
    assert!(script.requests.borrow().is_empty());

    let script = Script::new(vec![(
        "insert",
        json!({"status": 201, "json": {"id": "p9"}}),
    )]);
    let r = open(
        &script,
        Some(&valid()),
        &Target::New {
            table_id: Some("m1".into()),
        },
    );
    assert_eq!(r, Opened::Created { id: "p9".into() });
    let body: Value =
        serde_json::from_str(script.requests.borrow()[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({"dono_id": USER, "mesa_id": "m1", "nome": "Novo personagem"})
    );
}

#[test]
fn the_api_the_screen_receives_is_the_same_call() {
    let script = Script::new(vec![("pers", ok(json!([])))]);
    let a = auth(Some(&valid()));
    let client = Client::new(config(), &script);
    let api = SessionApi::new(&a, &client, || NOW);
    let r = block_on(api.open(&Target::Existing("p1".into())));
    assert_eq!(
        r,
        Opened::Failed("Personagem não encontrado ou você não tem acesso a ele.".into())
    );
}
