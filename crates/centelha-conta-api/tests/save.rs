//! Salvar e agir na ficha salva (tarefa 087) pelo pacote da conta: a sessão, a ordem das leituras (em fila, como a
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
    Auth, Client, Config, Error, FlowOutcome, MemoryStorage, Remote, Request, Response, SaveApi,
    SessionStorage, SheetAction, TextField, Transport, XpSave, storage_key,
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
    } else if m == "PATCH" && u.contains("/rest/v1/personagens?") {
        "atualiza"
    } else if u.contains("/rest/v1/personagem_dano?") {
        if m == "GET" { "dano" } else { "danoup" }
    } else if u.contains("/rest/v1/personagem_desgaste?") {
        if m == "GET" { "desgaste" } else { "desgasteup" }
    } else if m == "POST" && u.contains("/rest/v1/personagem_xp") {
        "xpup"
    } else if m == "POST" && u.contains("/rest/v1/rpc/") {
        "rpc"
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

fn valid() -> String {
    stored(NOW / 1000 + 3600)
}

fn api<'a>(a: &'a Auth<Shared>, c: &'a Client<&'a Script>) -> SessionApi<'a, &'a Script, Shared> {
    SessionApi::new(a, c, || NOW)
}

#[test]
fn without_a_session_nothing_is_asked_by_any_call() {
    let script = Script::new(vec![]);
    for text in [None, Some("{}")] {
        let a = auth(text);
        let c = Client::new(config(), &script);
        let api = api(&a, &c);
        assert_eq!(
            block_on(api.save_text("id", TextField::Notes, "x")),
            Remote::NoSession
        );
        assert_eq!(
            block_on(api.save_sheet("id", &json!({}), None, None)),
            Remote::NoSession
        );
        assert_eq!(block_on(api.save_xp("id", "5")), Remote::NoSession);
        assert_eq!(
            block_on(api.run_flow("id", SheetAction::Submit)),
            Remote::NoSession
        );
    }
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn a_session_the_network_cannot_renew_says_so() {
    let script = Script::new(vec![("token", json!({"network": true}))]);
    let a = auth(Some(&stored(NOW / 1000 - 10)));
    let c = Client::new(config(), &script);
    assert_eq!(
        block_on(api(&a, &c).save_xp("id", "5")),
        Remote::Unreachable
    );
    assert_eq!(script.order(), ["token"]);
}

#[test]
fn the_xp_is_saved_for_the_user_of_the_session_at_the_time_of_the_clock() {
    let script = Script::new(vec![("xpup", json!({"status": 204, "json": null}))]);
    let a = auth(Some(&valid()));
    let c = Client::new(config(), &script);
    assert_eq!(
        block_on(api(&a, &c).save_xp("p1", " 7 ")),
        Remote::Ready(XpSave::Saved)
    );
    let requests = script.requests.borrow();
    let body: Value = serde_json::from_str(requests[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({"personagem_id": "p1", "xp": 7, "definido_por": USER, "atualizado_em": "2027-01-15T08:00:00.000Z"})
    );
    assert_eq!(
        requests[0].header("authorization"),
        Some("Bearer acesso-de-teste")
    );
}

#[test]
fn the_sheet_is_saved_with_the_name_the_page_writes_and_the_flow_runs_with_the_token() {
    let script = Script::new(vec![
        ("atualiza", json!({"status": 204, "json": null})),
        ("rpc", json!({"status": 204, "json": null})),
    ]);
    let a = auth(Some(&valid()));
    let c = Client::new(config(), &script);
    let name = block_on(api(&a, &c).save_sheet(
        "p1",
        &json!({"id": {"nome": "Ana"}}),
        None,
        Some("Antes"),
    ));
    assert_eq!(name, Remote::Ready("Ana".to_owned()));
    {
        let requests = script.requests.borrow();
        assert!(requests[0].url.contains("id=eq.p1"));
        let body: Value = serde_json::from_str(requests[0].body.as_deref().unwrap()).unwrap();
        assert_eq!(body["atualizado_em"], "2027-01-15T08:00:00.000Z");
        assert_eq!(body["nome"], "Ana");
    }
    let flow = block_on(api(&a, &c).run_flow("p1", SheetAction::ReturnToDraft { note: "ajuste" }));
    assert_eq!(flow, Remote::Ready(FlowOutcome::Reload));
    assert_eq!(script.order(), ["atualiza", "rpc"]);
    let requests = script.requests.borrow();
    let rpc: Value = serde_json::from_str(requests[1].body.as_deref().unwrap()).unwrap();
    assert_eq!(rpc, json!({"p_id": "p1", "p_nota": "ajuste"}));
}

#[test]
fn a_text_is_saved_for_the_character_asked() {
    let script = Script::new(vec![("atualiza", json!({"status": 204, "json": null}))]);
    let a = auth(Some(&valid()));
    let c = Client::new(config(), &script);
    assert_eq!(
        block_on(api(&a, &c).save_text("p1", TextField::Description, "Alto.")),
        Remote::Ready(())
    );
    let requests = script.requests.borrow();
    assert!(requests[0].url.contains("id=eq.p1"));
    assert_eq!(
        requests[0].body.as_deref(),
        Some(r#"{"descricao":"Alto."}"#)
    );
}

#[test]
fn the_strain_is_read_and_saved_apart_from_the_sheet() {
    use centelha_supabase::{STRAIN_REFUSED_TEXT, StrainApi};
    let refused = json!({"status": 403, "json": {"code": "42501", "message": "new row violates row-level security policy"}});
    let missing =
        json!({"status": 404, "json": {"code": "PGRST205", "message": "Could not find the table"}});
    let a = auth(Some(&valid()));
    let read = |reply: Value| {
        let script = Script::new(vec![("desgaste", reply)]);
        let c = Client::new(config(), &script);
        block_on(api(&a, &c).read_strain("p1"))
    };
    assert_eq!(
        read(json!({"status": 200, "json": [{"degrau": 2}]})),
        Some(2)
    );
    // sem linha vale 0; sem a tabela, nada
    assert_eq!(read(json!({"status": 200, "json": []})), Some(0));
    assert_eq!(read(missing), None);

    let script = Script::new(vec![
        (
            "desgasteup",
            json!({"status": 201, "json": [{"degrau": 3}]}),
        ),
        ("desgasteup", refused),
    ]);
    let c = Client::new(config(), &script);
    let api = api(&a, &c);
    assert_eq!(block_on(api.save_strain("p1", 3)), Remote::Ready(Ok(3)));
    assert_eq!(
        block_on(api.save_strain("p1", 1)),
        Remote::Ready(Err(STRAIN_REFUSED_TEXT.to_owned()))
    );
    let requests = script.requests.borrow();
    assert!(requests[0].url.contains("on_conflict=personagem_id"));
    assert!(requests[0].url.contains("select=degrau"));
    let body: Value = serde_json::from_str(requests[0].body.as_deref().unwrap()).unwrap();
    let row = body.as_array().map_or(&body, |rows| &rows[0]);
    assert_eq!(*row, json!({"personagem_id": "p1", "degrau": 3}));
}

#[test]
fn the_harm_is_read_and_saved_apart_from_the_sheet() {
    use centelha_supabase::{HARM_REFUSED_TEXT, HarmApi, HarmRow};
    let marks = |nonlethal, lethal, aggravated| HarmRow {
        nonlethal,
        lethal,
        aggravated,
    };
    let a = auth(Some(&valid()));
    let read = |reply: Value| {
        let script = Script::new(vec![("dano", reply)]);
        let c = Client::new(config(), &script);
        block_on(api(&a, &c).read_harm("p1"))
    };
    let row = json!({"nao_letal": 20, "letal": 5, "agravado": 1});
    assert_eq!(
        read(json!({"status": 200, "json": [row]})),
        Remote::Ready(Ok(marks(20, 5, 1)))
    );
    // sem linha, inteiro; sem a tabela, o texto da falha
    assert_eq!(
        read(json!({"status": 200, "json": []})),
        Remote::Ready(Ok(marks(0, 0, 0)))
    );
    let missing =
        json!({"status": 404, "json": {"code": "PGRST205", "message": "Could not find the table"}});
    assert!(matches!(read(missing), Remote::Ready(Err(_))));

    let refused = json!({"status": 403, "json": {"code": "42501", "message": "new row violates row-level security policy"}});
    let script = Script::new(vec![
        ("danoup", json!({"status": 201, "json": [row]})),
        ("danoup", refused),
    ]);
    let c = Client::new(config(), &script);
    let api = api(&a, &c);
    assert_eq!(
        block_on(api.save_harm("p1", marks(20, 5, 1))),
        Remote::Ready(Ok(marks(20, 5, 1)))
    );
    assert_eq!(
        block_on(api.save_harm("p1", marks(0, 0, 0))),
        Remote::Ready(Err(HARM_REFUSED_TEXT.to_owned()))
    );
    let requests = script.requests.borrow();
    assert!(requests[0].url.contains("on_conflict=personagem_id"));
    // as três marcas sempre, também as de zero
    for (request, want) in requests.iter().zip([
        json!({"personagem_id": "p1", "nao_letal": 20, "letal": 5, "agravado": 1}),
        json!({"personagem_id": "p1", "nao_letal": 0, "letal": 0, "agravado": 0}),
    ]) {
        let body: Value = serde_json::from_str(request.body.as_deref().unwrap()).unwrap();
        assert_eq!(body, want);
    }
}
