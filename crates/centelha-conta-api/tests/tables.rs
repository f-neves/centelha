//! As mesas e as fichas da pessoa (tarefa 084) pelo pacote da conta: a sessão, as duas leituras ao mesmo
//! tempo, o que cada uma diz quando falha, as três ações e o JSON que a ilha recebe. Respostas
//! roteirizadas e relógio dado; sem rede. Os pedidos, a ordem e os cartões têm paridade própria com o site atual
//! (`centelha-supabase`, `tests/tables_page.rs`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_conta_api::tables::{self, SessionApi};
use centelha_supabase::{
    ActionResult, Auth, Client, Config, Error, Lists, Loaded, MemoryStorage, MesasApi, Request,
    Response, SessionStorage, TableRole, Transport, storage_key,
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

/// Entrega o controle uma vez antes de seguir: com ele, duas leituras ao mesmo tempo se intercalam.
struct YieldOnce(bool);

impl Future for YieldOnce {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<()> {
        if self.0 {
            Poll::Ready(())
        } else {
            self.0 = true;
            cx.waker().wake_by_ref();
            Poll::Pending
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
        "chars"
    } else if m == "GET" && u.contains("/rest/v1/mesa_membros?") {
        "members"
    } else if m == "POST" && u.contains("/rest/v1/personagens") {
        "insert"
    } else if u.contains("/rest/v1/rpc/criar_mesa") {
        "criar"
    } else if u.contains("/rest/v1/rpc/entrar_na_mesa") {
        "entrar"
    } else if u.contains("/storage/v1/object/sign/personagens") {
        "sign"
    } else {
        panic!("pedido desconhecido: {m} {u}")
    }
}

struct Script {
    replies: RefCell<HashMap<&'static str, VecDeque<Value>>>,
    log: RefCell<Vec<String>>,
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
            log: RefCell::new(Vec::new()),
            requests: RefCell::new(Vec::new()),
        }
    }

    fn count(&self, key: &str) -> usize {
        self.requests
            .borrow()
            .iter()
            .filter(|r| route(r) == key)
            .count()
    }
}

impl Transport for &Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        let key = route(&request);
        self.log.borrow_mut().push(format!("início {key}"));
        self.requests.borrow_mut().push(request);
        YieldOnce(false).await;
        self.log.borrow_mut().push(format!("fim {key}"));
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
        let body = match r.get("text") {
            Some(t) => t.as_str().unwrap().to_owned(),
            None => r["json"].to_string(),
        };
        Ok(Response {
            status,
            headers: Vec::new(),
            body,
        })
    }

    /// Um relógio mais lento que as respostas: o prazo da renovação não acaba antes delas.
    async fn sleep(&self, _: f64) {
        for _ in 0..10 {
            YieldOnce(false).await;
        }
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

fn auth(text: Option<&str>) -> (Auth<Shared>, Shared) {
    let s = Shared(Rc::new(MemoryStorage::new()));
    if let Some(t) = text {
        s.set(&storage_key(&config()), t);
    }
    (Auth::new(s.clone()), s)
}

fn ok(json: Value) -> Value {
    json!({"status": 200, "json": json})
}

fn chars_rows() -> Value {
    json!([
        {"id": "p1", "nome": "Kael", "conceito": "O Batedor", "imagem_path": "u/p1.png", "imagem_pos": {"x": 30, "y": 70, "z": 1.5}, "mesa_id": "m1", "mesa": {"nome": "Mesa do Norte"}},
        {"id": "p2", "nome": " ", "conceito": null, "imagem_path": null, "imagem_pos": null, "mesa_id": null, "mesa": null},
    ])
}

fn members_rows() -> Value {
    json!([
        {"papel": "mestre", "mesa": {"id": "m1", "nome": "Mesa do Norte", "descricao": "Campanha", "codigo_convite": "A1B2C3", "mestre_id": USER}},
        {"papel": "jogador", "mesa": {"id": "m2", "nome": "Outra", "descricao": "", "codigo_convite": "ZZZ999", "mestre_id": "outro"}},
        {"papel": "jogador", "mesa": null},
    ])
}

fn loaded(script: &Script, text: Option<&str>) -> Loaded {
    let (a, _) = auth(text);
    let client = Client::new(config(), script);
    block_on(tables::load(&a, &client, NOW))
}

fn lists_of(l: Loaded) -> Lists {
    match l {
        Loaded::Ready(lists) => lists,
        other => panic!("esperava as listas, veio {other:?}"),
    }
}

#[test]
fn both_lists_load_with_the_sessions_token_and_the_cards_are_the_ones_of_the_page() {
    let script = Script::new(vec![
        ("chars", ok(chars_rows())),
        ("members", ok(members_rows())),
        (
            "sign",
            ok(
                json!([{"error": null, "path": "u/p1.png", "signedURL": "/object/sign/personagens/u/p1.png?token=t"}]),
            ),
        ),
    ]);
    let lists = lists_of(loaded(&script, Some(&stored(NOW / 1000 + 3600))));
    // as fichas
    let chars = lists.characters.unwrap();
    assert_eq!(chars.len(), 2);
    assert_eq!(chars[0].name, "Kael");
    assert_eq!(chars[0].concept.as_deref(), Some("O Batedor"));
    assert_eq!(chars[0].place, "Mesa do Norte");
    assert_eq!(
        chars[0].portrait.as_deref(),
        Some("https://abcd.exemplo.invalid/storage/v1/object/sign/personagens/u/p1.png?token=t")
    );
    assert_eq!(
        chars[0].portrait_style,
        "object-position:30% 70%;transform-origin:30% 70%;transform:scale(1.5)"
    );
    assert_eq!(chars[1].name, "Sem nome");
    assert_eq!(chars[1].place, "Ficha avulsa");
    assert_eq!(chars[1].portrait, None);
    // as mesas: a linha sem mesa sai, o convite só aparece para o mestre
    let tables = lists.tables.unwrap();
    assert_eq!(tables.len(), 2);
    assert_eq!(tables[0].role, TableRole::GameMaster);
    assert_eq!(tables[0].invite_code.as_deref(), Some("A1B2C3"));
    assert_eq!(tables[0].destination(), "mesa");
    assert_eq!(tables[0].description.as_deref(), Some("Campanha"));
    assert_eq!(tables[1].role, TableRole::Player);
    assert_eq!(tables[1].invite_code, None);
    assert_eq!(tables[1].destination(), "mesa/grupo");
    assert_eq!(tables[1].description, None);
    // o pedido leva o token e filtra pela pessoa
    let requests = script.requests.borrow();
    let by = |k: &str| requests.iter().find(|r| route(r) == k).unwrap().clone();
    for key in ["chars", "members", "sign"] {
        assert_eq!(
            by(key).header("authorization"),
            Some("Bearer acesso-de-teste"),
            "{key}"
        );
    }
    assert!(by("chars").url.contains(&format!("dono_id=eq.{USER}")));
    assert!(by("members").url.contains(&format!("user_id=eq.{USER}")));
}

#[test]
fn the_two_reads_start_before_either_answers() {
    let script = Script::new(vec![("chars", ok(json!([]))), ("members", ok(json!([])))]);
    loaded(&script, Some(&stored(NOW / 1000 + 3600)));
    let log = script.log.borrow();
    let first_end = log.iter().position(|l| l.starts_with("fim")).unwrap();
    let starts = log[..first_end]
        .iter()
        .filter(|l| l.starts_with("início"))
        .count();
    assert_eq!(starts, 2, "as duas leituras saem juntas: {log:?}");
}

#[test]
fn one_list_failing_does_not_take_the_other_down() {
    let script = Script::new(vec![
        ("chars", json!({"status": 500, "text": "<html>erro</html>"})),
        ("members", ok(members_rows())),
    ]);
    let lists = lists_of(loaded(&script, Some(&stored(NOW / 1000 + 3600))));
    assert_eq!(
        lists.characters,
        Err("Erro ao carregar personagens: <html>erro</html>".into())
    );
    assert_eq!(lists.tables.unwrap().len(), 2);
    // e ao contrário, com a rede
    let script = Script::new(vec![
        ("chars", ok(chars_rows())),
        ("members", json!({"network": true})),
    ]);
    let lists = lists_of(loaded(&script, Some(&stored(NOW / 1000 + 3600))));
    assert_eq!(
        lists.tables,
        Err("Erro ao carregar mesas: TypeError: Failed to fetch".into())
    );
    assert_eq!(lists.characters.unwrap().len(), 2);
}

#[test]
fn a_portrait_that_cannot_be_signed_leaves_the_card_without_one_and_without_a_warning() {
    let script = Script::new(vec![
        ("chars", ok(chars_rows())),
        ("members", ok(json!([]))),
        ("sign", json!({"status": 500, "text": "erro"})),
    ]);
    let lists = lists_of(loaded(&script, Some(&stored(NOW / 1000 + 3600))));
    let chars = lists.characters.unwrap();
    assert_eq!(chars[0].portrait, None);
    assert_eq!(chars[0].name, "Kael");
}

#[test]
fn without_a_session_nothing_is_asked_and_the_page_is_told_to_sign_in() {
    let script = Script::new(vec![]);
    for text in [None, Some("{}"), Some("isto não é uma sessão")] {
        let l = loaded(&script, text);
        assert_eq!(l, Loaded::NoSession, "{text:?}");
    }
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn an_expired_session_is_renewed_before_the_lists_are_read() {
    let renewed = json!({
        "access_token": "acesso-renovado", "token_type": "bearer", "expires_in": 3600,
        "expires_at": NOW / 1000 + 3600, "refresh_token": "renovacao-nova",
        "user": {"id": USER, "email": "ana@exemplo.invalid"},
    });
    let script = Script::new(vec![
        ("token", ok(renewed)),
        ("chars", ok(json!([]))),
        ("members", ok(json!([]))),
    ]);
    let lists = lists_of(loaded(&script, Some(&stored(NOW / 1000 - 10))));
    assert_eq!(lists.characters, Ok(vec![]));
    assert_eq!(lists.tables, Ok(vec![]));
    assert_eq!(script.count("token"), 1);
    let requests = script.requests.borrow();
    let chars = requests.iter().find(|r| route(r) == "chars").unwrap();
    assert_eq!(
        chars.header("authorization"),
        Some("Bearer acesso-renovado")
    );
}

#[test]
fn an_expired_session_the_server_refuses_asks_for_the_sign_in_and_one_the_network_cannot_renew_says_so()
 {
    let refused = Script::new(vec![(
        "token",
        json!({"status": 400, "json": {"code": 400, "error_code": "refresh_token_not_found", "msg": "Invalid Refresh Token"}}),
    )]);
    assert_eq!(
        loaded(&refused, Some(&stored(NOW / 1000 - 10))),
        Loaded::NoSession
    );
    let down = Script::new(vec![("token", json!({"network": true}))]);
    let l = loaded(&down, Some(&stored(NOW / 1000 - 10)));
    assert_eq!(l, Loaded::Unreachable);
}

// ------------------------------------------------------------ as ações

fn act(
    script: &Script,
    text: Option<&str>,
    f: impl for<'a> FnOnce(
        &'a Auth<Shared>,
        &'a Client<&'a Script>,
    ) -> Pin<Box<dyn Future<Output = ActionResult> + 'a>>,
) -> ActionResult {
    let (a, _) = auth(text);
    let client = Client::new(config(), script);
    block_on(f(&a, &client))
}

const VALID: fn() -> String = || stored(NOW / 1000 + 3600);

#[test]
fn the_new_character_is_created_without_a_table_and_the_page_opens_it() {
    let script = Script::new(vec![(
        "insert",
        json!({"status": 201, "json": {"id": "p9"}}),
    )]);
    let r = act(&script, Some(&VALID()), |a, c| {
        Box::pin(tables::create_character(a, c, NOW))
    });
    assert_eq!(
        r,
        ActionResult::Done {
            page: "personagem",
            id: "p9".into()
        }
    );
    let body: Value =
        serde_json::from_str(script.requests.borrow()[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({"dono_id": USER, "mesa_id": null, "nome": "Novo personagem"})
    );
    // recusado
    let script = Script::new(vec![(
        "insert",
        json!({"status": 403, "json": {"code": "42501", "details": null, "hint": null, "message": "new row violates row-level security policy"}}),
    )]);
    let r = act(&script, Some(&VALID()), |a, c| {
        Box::pin(tables::create_character(a, c, NOW))
    });
    assert_eq!(
        r,
        ActionResult::Failed(
            "Não deu para criar o personagem: new row violates row-level security policy".into()
        )
    );
}

#[test]
fn creating_a_table_and_joining_one_open_the_table_page() {
    let table = json!({"id": "m1", "nome": "Mesa nova", "descricao": "d", "mestre_id": USER, "codigo_convite": "A1B2C3"});
    let script = Script::new(vec![("criar", ok(table.clone()))]);
    let r = act(&script, Some(&VALID()), |a, c| {
        Box::pin(tables::create_table(a, c, NOW, "Mesa nova", "d"))
    });
    assert_eq!(
        r,
        ActionResult::Done {
            page: "mesa",
            id: "m1".into()
        }
    );
    let body: Value =
        serde_json::from_str(script.requests.borrow()[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body, json!({"p_nome": "Mesa nova", "p_descricao": "d"}));
    let script = Script::new(vec![("entrar", ok(table))]);
    let r = act(&script, Some(&VALID()), |a, c| {
        Box::pin(tables::join_table(a, c, NOW, "a1b2c3"))
    });
    assert_eq!(
        r,
        ActionResult::Done {
            page: "mesa",
            id: "m1".into()
        }
    );
    let body: Value =
        serde_json::from_str(script.requests.borrow()[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(body, json!({"p_codigo": "a1b2c3"}));
}

#[test]
fn the_failures_of_the_actions_have_the_text_of_the_page() {
    let invalid = json!({"status": 400, "json": {"code": "P0001", "details": null, "hint": null, "message": "codigo invalido"}});
    let script = Script::new(vec![("entrar", invalid)]);
    let r = act(&script, Some(&VALID()), |a, c| {
        Box::pin(tables::join_table(a, c, NOW, "zzz"))
    });
    assert_eq!(
        r,
        ActionResult::Failed("Código inválido ou erro: codigo invalido".into())
    );
    let script = Script::new(vec![("criar", json!({"network": true}))]);
    let r = act(&script, Some(&VALID()), |a, c| {
        Box::pin(tables::create_table(a, c, NOW, "M", ""))
    });
    assert_eq!(
        r,
        ActionResult::Failed("Não deu para criar: TypeError: Failed to fetch".into())
    );
}

#[test]
fn the_actions_without_a_session_ask_for_the_sign_in_and_send_nothing() {
    let script = Script::new(vec![]);
    let r = act(&script, None, |a, c| {
        Box::pin(tables::create_character(a, c, NOW))
    });
    assert_eq!(r, ActionResult::NoSession);
    let r = act(&script, None, |a, c| {
        Box::pin(tables::create_table(a, c, NOW, "M", ""))
    });
    assert_eq!(r, ActionResult::NoSession);
    let r = act(&script, None, |a, c| {
        Box::pin(tables::join_table(a, c, NOW, "x"))
    });
    assert_eq!(r, ActionResult::NoSession);
    assert!(script.requests.borrow().is_empty());
}

#[test]
fn the_session_api_is_what_the_screen_gets() {
    let script = Script::new(vec![
        ("chars", ok(json!([]))),
        ("members", ok(json!([]))),
        ("insert", json!({"status": 201, "json": {"id": "p9"}})),
    ]);
    let (a, _) = auth(Some(&stored(NOW / 1000 + 3600)));
    let client = Client::new(config(), &script);
    let api = SessionApi::new(&a, &client, || NOW);
    let lists = lists_of(block_on(api.load()));
    assert_eq!(lists.characters, Ok(vec![]));
    assert_eq!(
        block_on(api.create_character()),
        ActionResult::Done {
            page: "personagem",
            id: "p9".into()
        }
    );
}
