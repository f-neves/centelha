//! O retrato e os arquivos da ficha salva (tarefa 086) pelo pacote da conta: a sessão, a ordem das leituras (em fila, como a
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

use centelha_conta_api::tables::SessionApi;
use centelha_supabase::{
    AttachmentUpload, Auth, Client, Config, Error, FileList, FileUpload, FilesApi, LinkAdd,
    MemoryStorage, PortraitUpload, Remote, Request, Response, SessionStorage, Transport,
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
        "token"
    } else if m == "GET" && u.contains("/rest/v1/arquivos?") {
        "lista"
    } else if m == "POST" && u.contains("/rest/v1/arquivos") {
        "registra"
    } else if m == "PATCH" && u.contains("/rest/v1/personagens?") {
        "atualiza"
    } else if m == "POST" && u.contains("/storage/v1/object/sign/") {
        "assina"
    } else if m == "POST" && u.contains("/storage/v1/object/") {
        "envia"
    } else if m == "DELETE" && u.contains("/storage/v1/object/") {
        "remove"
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

const FILE: FileUpload<'static> = FileUpload {
    file_name: "foto.PNG",
    content_type: "image/png",
    bytes: &[1, 2, 3],
};

#[test]
fn without_a_session_nothing_is_asked_by_any_call() {
    let script = Script::new(vec![]);
    for text in [None, Some("{}")] {
        let a = auth(text);
        let c = Client::new(config(), &script);
        let api = api(&a, &c);
        assert_eq!(block_on(api.portrait_url("p")), Remote::NoSession);
        assert_eq!(
            block_on(api.upload_portrait("id", &FILE)),
            Remote::NoSession
        );
        assert_eq!(block_on(api.remove_portrait("id", "p")), Remote::NoSession);
        assert_eq!(
            block_on(api.save_position("id", (1.0, 2.0, 3.0))),
            Remote::NoSession
        );
        assert_eq!(block_on(api.list_files("id")), Remote::NoSession);
        assert_eq!(
            block_on(api.upload_attachment("id", None, &FILE)),
            Remote::NoSession
        );
        assert_eq!(
            block_on(api.add_link("id", None, "https://a.b", "x")),
            Remote::NoSession
        );
        assert_eq!(
            block_on(api.open_file("personagens", "p")),
            Remote::NoSession
        );
    }
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn a_session_the_network_cannot_renew_says_so_and_asks_nothing_more() {
    let script = Script::new(vec![("token", json!({"network": true}))]);
    let a = auth(Some(&stored(NOW / 1000 - 10)));
    let c = Client::new(config(), &script);
    assert_eq!(block_on(api(&a, &c).list_files("id")), Remote::Unreachable);
    assert_eq!(script.order(), ["token"]);
}

#[test]
fn the_portrait_goes_up_with_the_token_the_clock_and_the_users_session() {
    let script = Script::new(vec![
        ("envia", ok(json!({"Id": "i", "Key": "personagens/x"}))),
        ("atualiza", json!({"status": 204, "json": null})),
        (
            "assina",
            ok(json!({"signedURL": "/object/sign/personagens/x?token=t"})),
        ),
    ]);
    let a = auth(Some(&valid()));
    let c = Client::new(config(), &script);
    let r = block_on(api(&a, &c).upload_portrait("p1", &FILE));
    assert_eq!(
        r,
        Remote::Ready(PortraitUpload::Done {
            path: format!("p1/retrato-{NOW}.png"),
            url: Some(
                "https://abcd.exemplo.invalid/storage/v1/object/sign/personagens/x?token=t".into()
            ),
        })
    );
    assert_eq!(script.order(), ["envia", "atualiza", "assina"]);
    for r in script.requests.borrow().iter() {
        assert_eq!(r.header("authorization"), Some("Bearer acesso-de-teste"));
    }
}

#[test]
fn the_attachment_and_the_link_are_registered_for_the_user_of_the_session() {
    let script = Script::new(vec![
        ("envia", ok(json!({"Id": "i", "Key": "k"}))),
        ("registra", json!({"status": 201, "json": null})),
    ]);
    let a = auth(Some(&valid()));
    let c = Client::new(config(), &script);
    let r = block_on(api(&a, &c).upload_attachment("p1", Some("m1"), &FILE));
    assert_eq!(r, Remote::Ready(AttachmentUpload::Done));
    let r = block_on(api(&a, &c).add_link("p1", Some("m1"), " https://a.b/c ", ""));
    assert_eq!(r, Remote::Ready(LinkAdd::Done));
    let r = block_on(api(&a, &c).add_link("p1", None, "ftp://a", "x"));
    assert_eq!(r, Remote::Ready(LinkAdd::Invalid));
    let requests = script.requests.borrow();
    let bodies: Vec<Value> = requests
        .iter()
        .filter(|r| route(r) == "registra")
        .map(|r| serde_json::from_str(r.body.as_deref().unwrap()).unwrap())
        .collect();
    assert_eq!(bodies.len(), 2);
    assert_eq!(bodies[0]["dono_id"], USER);
    assert_eq!(bodies[0]["mesa_id"], "m1");
    assert_eq!(bodies[1]["dono_id"], USER);
    assert_eq!(bodies[1]["nome"], "https://a.b/c");
    assert_eq!(bodies[1]["url"], "https://a.b/c");
}

#[test]
fn the_list_reads_with_the_session() {
    let script = Script::new(vec![("lista", ok(json!([])))]);
    let a = auth(Some(&valid()));
    let c = Client::new(config(), &script);
    assert_eq!(
        block_on(api(&a, &c).list_files("p1")),
        Remote::Ready(FileList::Empty)
    );
    assert!(
        script.requests.borrow()[0]
            .url
            .contains("personagem_id=eq.p1")
    );
}
