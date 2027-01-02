//! A rede da mesa do Mestre contra um servidor de mentira (tarefa 136): a função `mesa-intencao` e o banco, com o
//! `FakeServer` do motor por dentro (as mesmas chamadas do servidor da função), a sessão em memória e as falhas que o
//! teste manda. O que o navegador liga (o `fetch`, o WebSocket, os relógios) não está aqui: está na prova de tela.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::{Pin, pin};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use centelha_grid::Point;
use centelha_grid::board::Owner;
use centelha_grid::clock::Mode;
use centelha_grid_view::mesa::card::read_sheet;
use centelha_grid_view::mesa::carry::Row;
use centelha_grid_view::mesa::place::{
    MEDIUM_CM, Origin, Placing, SMALL_CM, read_placed, read_sheets,
};
use centelha_grid_view::mesa::{
    Aside, Batch, FakeServer, Fed, Notice, Reply, Table, Transport as MesaTransport,
    close_tick_intent, hide_intent, intent_text, read_events, read_notes, read_players, read_reply,
    show_intent,
};
use centelha_grid_view::petition::Verdict;
use centelha_grid_view::unread::Unread;
use centelha_mesa_combate::net::live::{RealTransport, Remote};
use centelha_mesa_combate::net::request::{read_verdict, verdict_request};
use centelha_mesa_combate::net::sync::{BUSY_TRIES, BUSY_WAIT_MS, Catcher, Outcome, Sink, Source};
use centelha_mesa_rede::channel::{Input, Link, Output, State};
use centelha_mesa_rede::endpoint::Endpoint;
use centelha_mesa_rede::session::{Answer, NO_CONNECTION, RETRY_WAIT_MS, SESSION_OVER};
use centelha_supabase::{
    Config, Error, MemoryStorage, Method, RENEW_MS, Request, Response, SessionStorage, Transport,
    storage_key,
};
use serde_json::{Value, json};

const URL: &str = "https://abc.supabase.co";
const ANON: &str = "chave-publica";
const COMBAT: &str = "00000000-0000-4000-8000-000000000136";
const MAP_ID: &str = "00000000-0000-4000-8000-0000000000aa";
/// Os pedidos de pôr uma peça e as respostas, gravados da conta do servidor.
const PLACINGS: &str = include_str!("../../centelha-fichas-wasm/tests/fixtures/por-peca.json");
const TOKEN: &str = "token-do-teste";

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn fixtures() -> String {
    format!(
        "{}/../centelha-grid/tests/fixtures/mesa",
        env!("CARGO_MANIFEST_DIR")
    )
}

fn map_json() -> String {
    std::fs::read_to_string(format!("{}/mapa.json", fixtures())).unwrap()
}

const ANA: &str = "00000000-0000-4000-8000-00000000000a";
const BETO: &str = "00000000-0000-4000-8000-00000000000b";

/// A função grava o nome e a arte juntos, no lugar do que havia.
fn set_look(s: &Rc<RefCell<Inner>>, req: &Request) -> String {
    let piece: u32 = req.url.split("&peca=").nth(1).unwrap().parse().unwrap();
    let v: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
    let mut s = s.borrow_mut();
    s.looks.retain(|l| l["peca"] != piece);
    s.looks
        .push(serde_json::json!({"peca": piece, "nome": v["nome"], "arte": v["arte"]}));
    r#"{"ok":true,"mudou":true}"#.to_owned()
}

/// As quatro primeiras intenções do cenário das fixtures, do Mestre (a porta secreta e as peças 1, 2 e 3): o texto de
/// cada uma.
fn opening() -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(format!("{}/cenario", fixtures()))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    let steps: Vec<String> = names
        .iter()
        .take(5)
        .skip(1)
        .map(|p| {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
            assert_eq!(v["papel"], "mestre");
            v["intencao"].to_string()
        })
        .collect();
    assert_eq!(steps.len(), 4);
    steps
}

/// Esconde a peça 3 (do Mestre), e mostra: o mesmo estado volta, e cada intenção dá um evento.
fn hide() -> String {
    intent_text(&hide_intent(3, true)).unwrap()
}

fn show() -> String {
    intent_text(&show_intent(3)).unwrap()
}

/// O texto de um valor como o `jsonb` do Postgres o devolve: espaço depois de `:` e de `,`.
fn pg_json(v: &Value) -> String {
    match v {
        Value::Object(m) => format!(
            "{{{}}}",
            m.iter()
                .map(|(k, v)| format!("{}: {}", serde_json::to_string(k).unwrap(), pg_json(v)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Value::Array(a) => format!("[{}]", a.iter().map(pg_json).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

/// O que dá errado no próximo pedido à função.
#[derive(Debug, Clone)]
enum Fault {
    /// O pedido não chega (a rede caiu).
    Network,
    /// O servidor responde com este estado e este corpo.
    Status(u16, &'static str),
    /// O servidor grava o pedido, mas a resposta se perde.
    LostReply,
}

struct Inner {
    server: FakeServer,
    map: String,
    events: Vec<String>,
    requests: Vec<Request>,
    faults: VecDeque<Fault>,
    slept: Vec<f64>,
    /// O teto de eventos por página (o banco dá no máximo 200).
    page_cap: usize,
    /// As leituras do banco que falham (a rede caiu).
    reads_down: bool,
    /// Pula um evento no meio da página (o banco que se perde).
    gap: bool,
    /// O banco responde a página sem os avisos (`null`).
    no_notices: bool,
    /// Os nomes e as artes das peças, como o banco os guarda.
    looks: Vec<Value>,
    /// As fichas da mesa, como a tabela as devolve.
    sheets: Value,
    /// O que o balde responde a quem pede o endereço de um retrato.
    portrait: Portrait,
    /// O que a tabela do dano responde: ao ler, e a cada gravação, em ordem (sem nenhuma, a que vale).
    harms: (u16, String),
    harm_writes: VecDeque<(u16, &'static str)>,
    /// A leitura dos nomes das contas falha.
    no_accounts: bool,
    /// O combate está encerrado (nada: o banco ainda não diz).
    closed: Option<bool>,
    /// O que o servidor de contas faz com o pedido de renovação da sessão.
    auth: Auth,
}

/// O balde dos retratos: assina o endereço, recusa, ou não responde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Portrait {
    Signed,
    Refused,
    Hangs,
}

/// O servidor de contas: renova a sessão, recusa a renovação, ou não responde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Auth {
    Renews,
    Refuses,
    Down,
    Hangs,
}

#[derive(Clone)]
struct FakeDatabase(Rc<RefCell<Inner>>);

/// O campo `encerrado` da resposta, como o banco o escreve; nada, no banco de antes dele.
fn closed_field(closed: Option<bool>) -> String {
    closed.map_or_else(String::new, |c| format!("\"encerrado\": {c}, "))
}

impl FakeDatabase {
    fn new() -> Self {
        let map = map_json();
        Self(Rc::new(RefCell::new(Inner {
            server: FakeServer::new(&map, Mode::Pgr, "[]")
                .and_then(|f| f.with_placings(PLACINGS))
                .unwrap(),
            map,
            events: Vec::new(),
            requests: Vec::new(),
            faults: VecDeque::new(),
            slept: Vec::new(),
            page_cap: 200,
            reads_down: false,
            gap: false,
            no_notices: false,
            looks: Vec::new(),
            portrait: Portrait::Signed,
            sheets: serde_json::json!([
                {"id": "f1", "nome": "Lia", "dono_id": ANA, "status": "ativo", "vaga": null, "raca": "gnomo"},
                {"id": "f2", "nome": "Rui", "dono_id": BETO, "status": "rascunho", "vaga": null, "raca": null},
                {"id": "f3", "nome": "", "dono_id": null, "status": "rascunho", "vaga": "Curandeiro", "raca": "humano"},
            ]),
            harms: (200, "[]".to_owned()),
            harm_writes: VecDeque::new(),
            no_accounts: false,
            closed: None,
            auth: Auth::Renews,
        })))
    }

    /// O servidor recebe a intenção (como se viesse de outra tela do Mestre) e grava os eventos.
    fn external(&self, intent: &str, id: &str) -> String {
        let body = self.0.borrow().server.answer(intent, id);
        self.keep(body)
    }

    /// Grava os eventos da resposta que ainda não estão no banco.
    fn keep(&self, body: String) -> String {
        let mut s = self.0.borrow_mut();
        let v: Value = serde_json::from_str(&body).unwrap();
        if let Some(list) = v["eventos"].as_array() {
            let have = s.events.len() as u64;
            for e in list {
                if e["seq"].as_u64().unwrap() > have {
                    s.events.push(e.to_string());
                }
            }
        }
        body
    }

    fn fail_next(&self, f: Fault) {
        self.0.borrow_mut().faults.push_back(f);
    }

    fn seq(&self) -> usize {
        self.0.borrow().events.len()
    }

    fn hash(&self) -> String {
        self.0.borrow().server.hash_text()
    }

    fn function_calls(&self) -> Vec<Request> {
        self.0
            .borrow()
            .requests
            .iter()
            .filter(|r| r.url.contains("/functions/v1/"))
            .cloned()
            .collect()
    }

    /// O corpo da última leitura de eventos que o banco recebeu.
    fn last_events_body(&self) -> String {
        self.0
            .borrow()
            .requests
            .iter()
            .rev()
            .find(|r| r.url.ends_with("/rpc/grid_eventos_com_avisos"))
            .and_then(|r| r.body.clone())
            .unwrap_or_default()
    }

    fn reads(&self) -> usize {
        self.0
            .borrow()
            .requests
            .iter()
            .filter(|r| r.url.contains("/rest/v1/"))
            .count()
    }

    fn slept(&self) -> Vec<f64> {
        self.0.borrow().slept.clone()
    }

    fn handle(&self, req: Request) -> Result<Response, Error> {
        let auth_ok = req.header("authorization") == Some(&*format!("Bearer {TOKEN}"))
            && req.header("apikey") == Some(ANON);
        self.0.borrow_mut().requests.push(req.clone());
        let ok = |body: String| {
            Ok(Response {
                status: 200,
                headers: Vec::new(),
                body,
            })
        };
        let status = |status: u16, body: &str| {
            Ok(Response {
                status,
                headers: Vec::new(),
                body: body.to_owned(),
            })
        };
        if req.url.contains("/auth/v1/token") {
            let mode = self.0.borrow().auth;
            return match mode {
                Auth::Down | Auth::Hangs => Err(Error::transport("Failed to fetch")),
                Auth::Refuses => status(
                    400,
                    r#"{"code":400,"error_code":"refresh_token_not_found","msg":"Invalid Refresh Token: Refresh Token Not Found"}"#,
                ),
                Auth::Renews => ok(format!(
                    r#"{{"access_token":"{TOKEN}","token_type":"bearer","expires_in":3600,"expires_at":4102444800,"refresh_token":"r2","user":{{"id":"u1"}}}}"#
                )),
            };
        }
        if !auth_ok {
            return status(401, r#"{"erro":"jwt_invalido"}"#);
        }
        if req.url.contains("/functions/v1/mesa-intencao") {
            let fault = self.0.borrow_mut().faults.pop_front();
            match fault {
                Some(Fault::Network) => return Err(Error::transport("Failed to fetch")),
                Some(Fault::Status(s, b)) => return status(s, b),
                _ => {}
            }
            let text = req.body.as_deref().unwrap();
            let body = if let Some(id) = req
                .url
                .split_once(&format!("?acao=por_peca&combate={COMBAT}&id="))
                .map(|(_, id)| id)
            {
                let body = self.0.borrow().server.answer_placing(text, id);
                self.keep(body)
            } else if req.url.contains("?acao=aparencia&") {
                set_look(&self.0, &req)
            } else if let Some(piece) = req.url.split("&peca=").nth(1) {
                assert!(
                    req.url
                        .contains(&format!("?acao=anotacao&combate={COMBAT}&"))
                );
                match self.0.borrow().server.note(piece.parse().unwrap(), text) {
                    Ok(()) => r#"{"ok":true}"#.to_owned(),
                    Err(why) => {
                        return status(
                            400,
                            &format!(r#"{{"erro":"anotacao_invalida","frase":"{why}"}}"#),
                        );
                    }
                }
            } else {
                // como o servidor de antes: o que vem depois do identificador não se lê
                let id = req.url.split("&id=").nth(1).unwrap();
                let id = id.split('&').next().unwrap().to_owned();
                self.external(text, &id)
            };
            if matches!(fault, Some(Fault::LostReply)) {
                return Err(Error::transport("Failed to fetch"));
            }
            return ok(body);
        }
        if req.url.contains("/rest/v1/personagem_dano?") {
            if req.method == Method::Post {
                let next = self.0.borrow_mut().harm_writes.pop_front();
                return match next {
                    Some((0, _)) => Err(Error::transport("Failed to fetch")),
                    Some((s, b)) => status(s, b),
                    None => status(201, ""),
                };
            }
            let s = self.0.borrow();
            return status(s.harms.0, &s.harms.1);
        }
        if self.0.borrow().reads_down {
            return Err(Error::transport("Failed to fetch"));
        }
        let s = self.0.borrow();
        if req.url.ends_with("/rpc/grid_visao_atual") {
            return ok(format!(
                r#"{{"combate": {{"id": "{COMBAT}", "mesa": "{MAP_ID}", "mapa": "{MAP_ID}", "sistema": "pgr", "seq": {}}}, {}"hash": "{}", "instantaneo": "AAAA"}}"#,
                s.events.len(),
                closed_field(s.closed),
                s.server.hash_text()
            ));
        }
        if req.url.ends_with("/rpc/grid_aparencias_do_mestre") {
            return ok(pg_json(&Value::Array(s.looks.clone())));
        }
        if req.url.ends_with("/rpc/grid_jogadores_da_mesa") {
            assert!(req.body.as_deref().unwrap().contains(MAP_ID), "a mesa");
            return ok(pg_json(&serde_json::json!([
                {"n": 1, "usuario": ANA, "na_mesa": true},
                {"n": 2, "usuario": BETO, "na_mesa": false},
                {"n": 3, "usuario": "torto,x", "na_mesa": true},
            ])));
        }
        if let Some((_, path)) = req.url.split_once("/storage/v1/object/sign/") {
            return match s.portrait {
                Portrait::Signed => ok(format!(r#"{{"signedURL":"/object/sign/{path}?token=t"}}"#)),
                Portrait::Refused | Portrait::Hangs => {
                    status(400, r#"{"error":"not_found","message":"Object not found"}"#)
                }
            };
        }
        if let Some((_, query)) = req.url.split_once("/rest/v1/personagens?") {
            if query.starts_with("select=nome,ficha,") {
                return ok(pg_json(&s.sheets));
            }
            assert_eq!(
                query,
                format!(
                    "select=id,nome,dono_id,status,vaga,raca:ficha->>raca&mesa_id=eq.{MAP_ID}&order=nome"
                )
            );
            return ok(pg_json(&s.sheets));
        }
        if req.url.contains("/rest/v1/profiles?") {
            if s.no_accounts {
                return status(500, "{}");
            }
            return ok(format!(
                r#"[{{"id":"{ANA}","nome":"Ana"}},{{"id":"{BETO}","nome":" "}}]"#
            ));
        }
        if req.url.ends_with("/rpc/grid_pecas_do_mestre") {
            let args: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
            assert_eq!(args, serde_json::json!({ "p_combate": COMBAT }));
            let list: Value =
                serde_json::from_str(&block_on(s.server.aside(Aside::Own)).unwrap()).unwrap();
            return ok(pg_json(&list));
        }
        if req.url.ends_with("/rpc/grid_anotacoes_do_mestre") {
            let list: Value =
                serde_json::from_str(&block_on(s.server.aside(Aside::Notes)).unwrap()).unwrap();
            return ok(pg_json(&list));
        }
        if req.url.ends_with("/rpc/grid_eventos_com_avisos") {
            let args: Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
            let since = args["p_seq"].as_u64().unwrap() as usize;
            let limit = (args["p_limite"].as_u64().unwrap() as usize).min(s.page_cap);
            let mut page: Vec<Value> = s
                .events
                .iter()
                .skip(since)
                .take(limit)
                .map(|t| serde_json::from_str(t).unwrap())
                .collect();
            if s.gap && page.len() > 1 {
                page.remove(0);
            }
            let until = since + page.len();
            // os avisos da página, com o texto de agora (o banco junta na leitura)
            let notes: Value =
                serde_json::from_str(&block_on(s.server.aside(Aside::Notes)).unwrap()).unwrap();
            let notices: Vec<Value> = page
                .iter()
                .filter(|e| e["tipo"] == "esbarrou")
                .filter_map(|e| {
                    let n = notes
                        .as_array()?
                        .iter()
                        .find(|n| n["peca"] == e["em"]["peca"])?;
                    Some(serde_json::json!({"seq": e["seq"], "peca": n["peca"], "texto": n["texto"]}))
                })
                .collect();
            let notices = if s.no_notices {
                Value::Null
            } else {
                Value::Array(notices)
            };
            return ok(format!(
                r#"{{{}"seq": {}, "ate": {until}, "mais": {}, "eventos": {}, "avisos": {}}}"#,
                closed_field(s.closed),
                s.events.len(),
                until < s.events.len(),
                pg_json(&Value::Array(page)),
                pg_json(&notices)
            ));
        }
        if req.url.contains("/rest/v1/grid_mapa?") {
            return ok(format!(
                r#"[{{"texto": {}}}]"#,
                serde_json::to_string(&s.map).unwrap()
            ));
        }
        status(404, "{}")
    }
}

impl Transport for FakeDatabase {
    fn send(&self, request: Request) -> impl Future<Output = Result<Response, Error>> {
        let hangs = {
            let s = self.0.borrow();
            request.url.contains("/auth/v1/token") && s.auth == Auth::Hangs
                || request.url.contains("/storage/") && s.portrait == Portrait::Hangs
        };
        let r = self.handle(request);
        async move {
            if hangs {
                std::future::pending::<()>().await;
            }
            r
        }
    }

    // a espera só conta quando corre: a do prazo de um pedido que respondeu nem começa
    async fn sleep(&self, ms: f64) {
        self.0.borrow_mut().slept.push(ms);
    }
}

fn now() -> i64 {
    1_800_000_000_000
}

fn remote(b: &FakeDatabase) -> Remote<FakeDatabase, MemoryStorage> {
    remote_with(b, TOKEN, 4_102_444_800)
}

/// O combate com a sessão guardada: o token de acesso e quando ele vence (em segundos).
fn remote_with(
    b: &FakeDatabase,
    access: &str,
    expires_at: u64,
) -> Remote<FakeDatabase, MemoryStorage> {
    let storage = MemoryStorage::new();
    storage.set(
        &storage_key(&Config::new(URL, ANON)),
        &format!(
            r#"{{"access_token":"{access}","refresh_token":"r","expires_at":{expires_at},"token_type":"bearer","user":{{"id":"u1"}}}}"#
        ),
    );
    Remote::new(URL, ANON, COMBAT, b.clone(), storage, now).unwrap()
}

fn uuid(n: u32) -> String {
    format!("11111111-1111-4111-8111-{n:012}")
}

/// A tela de mentira: o `Table` do Mestre, que pode estar ocupado esperando uma resposta.
struct Screen {
    table: RefCell<Table>,
    notices: RefCell<Vec<Option<Vec<Notice>>>>,
    busy: Cell<u32>,
}

impl Screen {
    fn open(b: &FakeDatabase) -> Self {
        Self {
            table: RefCell::new(
                Table::open(
                    &map_json(),
                    Mode::Pgr,
                    &format!("[{}]", b.0.borrow().events.join(",")),
                )
                .unwrap(),
            ),
            notices: RefCell::new(Vec::new()),
            busy: Cell::new(0),
        }
    }

    fn seq(&self) -> u64 {
        self.table.borrow().seq()
    }

    fn hash(&self) -> String {
        self.table.borrow().hash_text()
    }
}

impl Sink for Screen {
    fn known(&self) -> Option<u64> {
        Some(self.table.borrow().seq())
    }

    fn feed(&self, batch: &Batch) -> Fed {
        if self.busy.get() > 0 {
            self.busy.set(self.busy.get() - 1);
            return Fed::Busy;
        }
        self.notices.borrow_mut().push(batch.notices.clone());
        let events = match read_events(&batch.events) {
            Ok(v) => v,
            Err(Unread::Old) => return Fed::Old,
            Err(Unread::Why(_)) => return Fed::Failed,
        };
        match self.table.borrow_mut().take_fresh(events) {
            Ok(done) => Fed::Applied(done.len()),
            Err(_) => Fed::Failed,
        }
    }
}

/// As quatro primeiras intenções do cenário (a porta secreta e as peças 1, 2 e 3) já no servidor.
fn with_four_events() -> FakeDatabase {
    let b = FakeDatabase::new();
    for (n, intent) in opening().iter().enumerate() {
        b.external(intent, &uuid(n as u32 + 1));
    }
    assert_eq!(b.seq(), 4);
    b
}

#[test]
fn the_screen_opens_by_the_combat_the_map_and_the_events_the_database_gave() {
    let b = with_four_events();
    b.0.borrow_mut().page_cap = 3;
    let r = remote(&b);
    let opened = block_on(r.open()).unwrap();
    assert_eq!(
        (opened.seq, opened.system.as_str(), opened.map.as_str()),
        (4, "pgr", MAP_ID)
    );
    assert_eq!(opened.hash, b.hash());
    let map = block_on(r.map_text(&opened.map)).unwrap();
    assert_eq!(map, map_json());
    // duas páginas (3 e 1), cada uma com o token da sessão
    let calls_before = b.reads();
    let events = block_on(r.events_since(0)).unwrap().events;
    assert_eq!(events.len(), 4);
    assert_eq!(b.reads() - calls_before, 2);
    // o replay do que o banco deu (com o espaçamento do Postgres) chega ao hash que o banco guardou
    let table = Table::open(&map, Mode::Pgr, &format!("[{}]", events.join(","))).unwrap();
    assert_eq!(table.hash_text(), opened.hash);
    assert_eq!(table.seq(), 4);
    // só os que faltam
    assert_eq!(block_on(r.events_since(3)).unwrap().events.len(), 1);
    assert_eq!(block_on(r.events_since(4)).unwrap().events.len(), 0);
}

#[test]
fn the_database_that_does_not_advance_is_not_read_forever() {
    let b = with_four_events();
    {
        // diz que há mais, mas devolve a mesma página: a leitura para
        let mut s = b.0.borrow_mut();
        s.page_cap = 0;
    }
    let err = block_on(remote(&b).events_since(0)).unwrap_err();
    assert_eq!(err, "o banco não avançou na leitura dos eventos");
}

#[test]
fn the_intention_goes_to_the_function_with_the_session_and_the_events_come_back_to_the_screen() {
    let b = with_four_events();
    let r = Rc::new(remote(&b));
    let screen = Screen::open(&b);
    let moves = RealTransport::new(Rc::clone(&r), Rc::new(|| {}));
    let intent = hide(); // o evento 5: a peça 3 escondida
    let id = uuid(50);
    let body = block_on(moves.send(intent.clone(), id.clone(), None)).unwrap();
    let calls = b.function_calls();
    let call = calls.last().unwrap();
    assert_eq!(call.body.as_deref(), Some(intent.as_str()));
    assert_eq!(
        call.header("authorization"),
        Some(&*format!("Bearer {TOKEN}"))
    );
    assert!(
        call.url
            .ends_with(&format!("?acao=intencao&combate={COMBAT}&id={id}")),
        "{}",
        call.url
    );
    let reply = read_reply(&body).unwrap();
    let Reply::Events { events, hash, .. } = reply else {
        panic!("era para vir eventos: {body}")
    };
    assert_eq!(events.len(), 1);
    assert_eq!(hash, b.hash());
    let applied = screen.table.borrow_mut().take_fresh(events).unwrap();
    assert_eq!(applied.len(), 1);
    assert_eq!(screen.hash(), hash);
}

#[test]
fn a_refusal_of_the_engine_comes_through_untouched_and_the_screen_changes_nothing() {
    let b = with_four_events();
    let r = Rc::new(remote(&b));
    let screen = Screen::open(&b);
    let t = RealTransport::new(r, Rc::new(|| {}));
    // mostrar a peça que já está à mostra (o passo 28 do cenário)
    let body = block_on(t.send(show(), uuid(60), None)).unwrap();
    let Reply::Refused { code, phrase } = read_reply(&body).unwrap() else {
        panic!("era para vir a recusa: {body}")
    };
    assert_eq!(code, "nao_escondida");
    assert!(!phrase.is_empty());
    assert_eq!(screen.seq(), 4);
    assert_eq!(b.seq(), 4);
}

#[test]
fn a_dropped_network_repeats_the_request_with_the_same_id_and_the_server_answers_once() {
    let b = with_four_events();
    let r = remote(&b);
    let unsure = Cell::new(0u32);
    let intent = hide();
    // a rede cai antes do pedido chegar
    b.fail_next(Fault::Network);
    let body =
        block_on(r.intend(&intent, &uuid(70), None, &|| unsure.set(unsure.get() + 1))).unwrap();
    assert!(body.contains("eventos"));
    let calls = b.function_calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].url, calls[1].url);
    assert_eq!(b.slept(), vec![RETRY_WAIT_MS]);
    assert_eq!(unsure.get(), 0);
    assert_eq!(b.seq(), 5);
    // a resposta que se perde: o servidor gravou, o mesmo id devolve os mesmos eventos, e não grava de novo
    let intent = show();
    b.fail_next(Fault::LostReply);
    let body =
        block_on(r.intend(&intent, &uuid(71), None, &|| unsure.set(unsure.get() + 1))).unwrap();
    assert!(body.contains("eventos") || body.contains("recusa"));
    assert_eq!(unsure.get(), 0);
    let applied = b.0.borrow().events.len();
    assert_eq!(applied, b.seq());
}

/// O Tick da tela vai na URL, fora da intenção, e o pedido repetido leva o mesmo. O servidor de antes não o lê (o de mentira
/// faz como ele), e o de agora recusa com a frase.
#[test]
fn the_tick_of_the_screen_goes_beside_the_intention_and_the_gone_one_is_a_refusal() {
    let b = with_four_events();
    let r = remote(&b);
    b.fail_next(Fault::Network);
    let body = block_on(r.intend(&hide(), &uuid(72), Some(5), &|| {})).unwrap();
    assert!(body.contains("eventos"));
    let calls = b.function_calls();
    assert_eq!(calls.len(), 2);
    for c in &calls {
        assert!(
            c.url.ends_with(&format!("&id={}&tick=5", uuid(72))),
            "{}",
            c.url
        );
        assert_eq!(c.body.as_deref(), Some(hide().as_str()));
    }
    let gone = r#"{"recusa":"tick_ja_fechado","frase":"Outra tela já fechou este Tick."}"#;
    b.fail_next(Fault::Status(200, gone));
    let body = block_on(r.intend(&show(), &uuid(73), Some(5), &|| {})).unwrap();
    let Ok(Reply::Refused { code, phrase }) = read_reply(&body) else {
        panic!("era para vir a recusa: {body}")
    };
    assert_eq!(code, centelha_grid_view::mesa::TICK_GONE);
    assert_eq!(phrase, "Outra tela já fechou este Tick.");
}

#[test]
fn without_an_answer_after_the_second_try_the_server_may_have_it_and_the_screen_is_told() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let unsure = Cell::new(0u32);
    let intent = hide();
    b.fail_next(Fault::LostReply);
    b.fail_next(Fault::LostReply);
    let err =
        block_on(r.intend(&intent, &uuid(80), None, &|| unsure.set(unsure.get() + 1))).unwrap_err();
    assert_eq!(err, NO_CONNECTION);
    assert_eq!(b.function_calls().len(), 2);
    assert_eq!(unsure.get(), 1);
    // o servidor gravou uma vez só (o mesmo id), e a tela não aplicou nada: a conferência traz o evento
    assert_eq!(b.seq(), 5);
    assert_eq!(screen.seq(), 4);
    assert_eq!(
        block_on(Catcher::new().run(&r, &screen)),
        Outcome::Applied(1)
    );
    assert_eq!(screen.hash(), b.hash());
}

#[test]
fn the_database_that_does_not_answer_is_asked_again_and_then_told() {
    let b = with_four_events();
    let r = remote(&b);
    let unsure = Cell::new(0u32);
    let intent = hide();
    b.fail_next(Fault::Status(503, r#"{"erro":"banco_indisponivel"}"#));
    assert!(block_on(r.intend(&intent, &uuid(90), None, &|| unsure.set(unsure.get() + 1))).is_ok());
    assert_eq!(b.function_calls().len(), 2);
    b.fail_next(Fault::Status(503, r#"{"erro":"banco_indisponivel"}"#));
    b.fail_next(Fault::Status(503, r#"{"erro":"banco_indisponivel"}"#));
    let next = show();
    let err =
        block_on(r.intend(&next, &uuid(91), None, &|| unsure.set(unsure.get() + 1))).unwrap_err();
    assert_eq!(err, "o banco da mesa não respondeu, tente de novo");
    assert_eq!(unsure.get(), 1);
}

/// Quem diz se o combate está encerrado é o banco, ao abrir e a cada leitura; o de antes do campo não diz nada.
#[test]
fn the_database_says_if_the_combat_is_closed() {
    let b = with_four_events();
    let r = remote(&b);
    let read = |closed| {
        b.0.borrow_mut().closed = closed;
        block_on(r.events_since(4)).unwrap();
        r.closed()
    };
    block_on(r.open()).unwrap();
    assert!(!r.closed());
    assert!(read(Some(true)));
    assert!(read(None), "o silêncio não reabre");
    assert!(!read(Some(false)));
    b.0.borrow_mut().closed = Some(true);
    block_on(r.open()).unwrap();
    assert!(r.closed());
}

#[test]
fn the_answers_that_are_final_are_not_repeated_and_say_why() {
    let b = with_four_events();
    let r = remote(&b);
    let unsure = Cell::new(0u32);
    let intent = hide();
    for (status, body, message) in [
        (401, r#"{"erro":"jwt_invalido"}"#, SESSION_OVER),
        (
            404,
            r#"{"erro":"combate_inexistente"}"#,
            "este combate não existe, ou não é seu",
        ),
        (
            409,
            r#"{"erro":"fila_ocupada"}"#,
            "a mesa está ocupada com outro pedido, tente de novo",
        ),
        // o mesmo número da fila, e outra coisa: a tela confere, e não tenta de novo
        (
            409,
            r#"{"erro":"combate_encerrado"}"#,
            "este combate está encerrado, e nada se grava nele",
        ),
    ] {
        let before = b.function_calls().len();
        b.fail_next(Fault::Status(status, body));
        let err = block_on(r.intend(&intent, &uuid(100), None, &|| unsure.set(unsure.get() + 1)))
            .unwrap_err();
        assert_eq!(err, message);
        assert_eq!(
            b.function_calls().len() - before,
            1,
            "{status} não se repete"
        );
    }
    assert_eq!(unsure.get(), 1, "só o encerramento pede a conferência");
    assert_eq!(b.seq(), 4);
}

#[test]
fn the_session_that_is_gone_sends_nothing() {
    let b = with_four_events();
    let r = Remote::new(URL, ANON, COMBAT, b.clone(), MemoryStorage::new(), now).unwrap();
    let intent = hide();
    let err = block_on(r.intend(&intent, &uuid(110), None, &|| {})).unwrap_err();
    assert_eq!(err, SESSION_OVER);
    assert!(b.function_calls().is_empty());
    assert!(block_on(r.open()).is_err());
    assert!(
        Remote::new(
            URL,
            ANON,
            "nao-e-uuid",
            b.clone(),
            MemoryStorage::new(),
            now
        )
        .is_none()
    );
    assert!(
        Remote::new(
            "http://servidor.invalid",
            ANON,
            COMBAT,
            b,
            MemoryStorage::new(),
            now
        )
        .is_none()
    );
}

#[test]
fn the_session_that_expired_is_renewed_and_when_it_cannot_be_the_reason_is_said() {
    let b = with_four_events();
    // vencida há muito: renova, e o pedido vai com o token novo
    let r = remote_with(&b, "token-velho", 1_000);
    assert_eq!(block_on(r.session().token()).unwrap(), TOKEN);
    assert!(block_on(r.open()).is_ok());
    // a renovação recusada: a sessão acabou
    b.0.borrow_mut().auth = Auth::Refuses;
    let r = remote_with(&b, "token-velho", 1_000);
    assert_eq!(block_on(r.session().token()).unwrap_err(), SESSION_OVER);
    // a renovação sem rede: é a rede, e não a sessão
    b.0.borrow_mut().auth = Auth::Down;
    let r = remote_with(&b, "token-velho", 1_000);
    assert_eq!(block_on(r.session().token()).unwrap_err(), NO_CONNECTION);
    let (intent, calls) = (hide(), b.function_calls().len());
    assert_eq!(
        block_on(r.intend(&intent, &uuid(5), None, &|| {})).unwrap_err(),
        NO_CONNECTION
    );
    assert_eq!(b.function_calls().len(), calls, "sem token, nada saiu");
}

/// A renovação que nunca responde solta a conferência no prazo dela, e a seguinte traz o que faltava.
#[test]
fn the_check_that_waits_for_a_hung_renewal_is_let_go() {
    let b = with_four_events();
    let screen = Screen::open(&b);
    b.external(&hide(), &uuid(5));
    b.0.borrow_mut().auth = Auth::Hangs;
    let r = remote_with(&b, "token-velho", 1_000);
    let catcher = Catcher::new();
    assert_eq!(
        block_on(catcher.run(&r, &screen)),
        Outcome::Offline(NO_CONNECTION.to_owned())
    );
    assert_eq!(b.0.borrow().slept, [RENEW_MS]);
    b.0.borrow_mut().auth = Auth::Renews;
    assert_eq!(block_on(catcher.run(&r, &screen)), Outcome::Applied(1));
    assert_eq!(screen.seq(), 5);
}

/// A tela que ainda não abriu: não conhece evento nenhum e não deve receber nenhum.
struct Closed;

impl Sink for Closed {
    fn known(&self) -> Option<u64> {
        None
    }

    fn feed(&self, _: &Batch) -> Fed {
        panic!("a tela fechada recebeu eventos")
    }
}

#[test]
fn the_screen_that_is_not_open_is_not_asked_about() {
    let b = with_four_events();
    let r = remote(&b);
    let reads = b.reads();
    assert_eq!(block_on(Catcher::new().run(&r, &Closed)), Outcome::Quiet);
    assert_eq!(b.reads(), reads);
}

#[test]
fn what_the_other_screen_did_arrives_once_and_the_hash_matches() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let catcher = Catcher::new();
    assert_eq!(block_on(catcher.run(&r, &screen)), Outcome::Quiet);
    b.external(&hide(), &uuid(120));
    b.external(&show(), &uuid(121));
    let gained = b.seq() - 4;
    assert_eq!(block_on(catcher.run(&r, &screen)), Outcome::Applied(gained));
    assert_eq!(screen.seq() as usize, b.seq());
    assert_eq!(screen.hash(), b.hash());
    // pediu só o que faltava: depois do último que a tela tinha
    assert!(
        b.last_events_body().contains(r#""p_seq":4"#),
        "{}",
        b.last_events_body()
    );
    // de novo: nada, e nada entra duas vezes
    assert_eq!(block_on(catcher.run(&r, &screen)), Outcome::Quiet);
    assert_eq!(screen.seq() as usize, b.seq());
}

/// Sem evento novo, a tela não é incomodada: nada se entrega a ela, e a ocupada não é esperada.
#[test]
fn an_empty_page_is_not_handed_to_the_screen() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    screen.busy.set(5);
    assert_eq!(block_on(Catcher::new().run(&r, &screen)), Outcome::Quiet);
    assert_eq!(screen.busy.get(), 5);
    assert!(screen.notices.borrow().is_empty());
    assert!(b.slept().is_empty());
}

/// A fonte de quem só pede com outra conferência no ar: ninguém a lê.
struct Nowhere;

impl Source for Nowhere {
    async fn since(&self, _: u64) -> Result<Batch, String> {
        panic!("duas conferências ao mesmo tempo")
    }

    async fn pause(&self, _: u32) {}
}

/// Uma fonte em que cada leitura dá o resultado da vez, e em que outro pedido chega durante a primeira.
struct Interrupted<'a> {
    catcher: &'a Catcher,
    reads: Cell<usize>,
    first: Result<Batch, String>,
}

impl Source for Interrupted<'_> {
    async fn since(&self, _: u64) -> Result<Batch, String> {
        let n = self.reads.replace(self.reads.get() + 1);
        if n > 0 {
            return Ok(Batch {
                events: Vec::new(),
                notices: None,
            });
        }
        // o canal avisa do encerramento com esta leitura já no ar
        assert_eq!(self.catcher.run(&Nowhere, &Closed).await, Outcome::Quiet);
        self.first.clone()
    }

    async fn pause(&self, _: u32) {}
}

/// A tela que não aceita o que chega, ou que segue ocupada.
struct Refuses(Fed);

impl Sink for Refuses {
    fn known(&self) -> Option<u64> {
        Some(4)
    }

    fn feed(&self, _: &Batch) -> Fed {
        self.0
    }
}

/// O pedido que chega no meio de uma conferência é atendido mesmo que ela não dê certo.
#[test]
fn a_request_in_the_middle_is_answered_even_when_the_first_one_fails() {
    let some = || {
        Ok(Batch {
            events: vec!["{}".to_owned()],
            notices: None,
        })
    };
    for (first, screen, want) in [
        (Err("caiu".to_owned()), Fed::Busy, Outcome::Quiet),
        (some(), Fed::Busy, Outcome::Quiet),
        // o que não casa continua dito: a tela perdeu eventos
        (some(), Fed::Failed, Outcome::Broken),
        // e a página antiga também
        (some(), Fed::Old, Outcome::Old),
    ] {
        let catcher = Catcher::new();
        let source = Interrupted {
            catcher: &catcher,
            reads: Cell::new(0),
            first,
        };
        assert_eq!(block_on(catcher.run(&source, &Refuses(screen))), want);
        assert_eq!(source.reads.get(), 2, "{want:?}");
    }
}

/// Uma conferência em que uma leitura não casou e a outra trouxe o que a página não lê: em qualquer ordem, a página é antiga.
#[test]
fn an_old_page_is_told_over_a_broken_one_in_the_same_check() {
    struct Two(Cell<Option<Fed>>, Cell<Option<Fed>>);
    impl Sink for Two {
        fn known(&self) -> Option<u64> {
            Some(0)
        }
        fn feed(&self, _: &Batch) -> Fed {
            self.0.take().or_else(|| self.1.take()).unwrap()
        }
    }
    struct Always<'a>(&'a Catcher, Cell<u32>);
    impl Source for Always<'_> {
        async fn since(&self, _: u64) -> Result<Batch, String> {
            self.1.set(self.1.get() + 1);
            if self.1.get() == 1 {
                // outro pedido chega no meio
                assert_eq!(self.0.run(&Nowhere, &Closed).await, Outcome::Quiet);
            }
            Ok(Batch {
                events: vec!["{}".to_owned()],
                notices: None,
            })
        }
        async fn pause(&self, _: u32) {}
    }
    for (one, two) in [(Fed::Failed, Fed::Old), (Fed::Old, Fed::Failed)] {
        let catcher = Catcher::new();
        let source = Always(&catcher, Cell::new(0));
        let screen = Two(Cell::new(Some(one)), Cell::new(Some(two)));
        assert_eq!(block_on(catcher.run(&source, &screen)), Outcome::Old);
        assert_eq!(source.1.get(), 2);
    }
}

#[test]
fn the_screen_that_is_busy_is_waited_for_and_then_gives_up() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let catcher = Catcher::new();
    b.external(&hide(), &uuid(130));
    screen.busy.set(3);
    assert!(matches!(
        block_on(catcher.run(&r, &screen)),
        Outcome::Applied(_)
    ));
    assert_eq!(b.slept(), vec![f64::from(BUSY_WAIT_MS); 3]);
    b.external(&show(), &uuid(131));
    screen.busy.set(1_000);
    assert_eq!(block_on(catcher.run(&r, &screen)), Outcome::Busy);
    assert_eq!(screen.busy.get(), 1_000 - BUSY_TRIES);
    // a conferência seguinte, com a tela livre, traz o que ficou
    screen.busy.set(0);
    assert!(matches!(
        block_on(catcher.run(&r, &screen)),
        Outcome::Applied(_)
    ));
    assert_eq!(screen.hash(), b.hash());
}

#[test]
fn a_database_that_is_unreachable_or_skips_an_event_is_told_and_nothing_is_applied() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let catcher = Catcher::new();
    b.external(&hide(), &uuid(140));
    b.external(&show(), &uuid(141));
    b.0.borrow_mut().reads_down = true;
    assert_eq!(
        block_on(catcher.run(&r, &screen)),
        Outcome::Offline(NO_CONNECTION.to_owned())
    );
    assert_eq!(screen.seq(), 4);
    b.0.borrow_mut().reads_down = false;
    b.0.borrow_mut().gap = true;
    assert_eq!(block_on(catcher.run(&r, &screen)), Outcome::Broken);
    assert_eq!(screen.seq(), 4);
    b.0.borrow_mut().gap = false;
    assert!(matches!(
        block_on(catcher.run(&r, &screen)),
        Outcome::Applied(_)
    ));
    assert_eq!(screen.hash(), b.hash());
}

/// Uma origem que deixa a primeira pergunta pendente uma vez (a rede demora), para dois avisos chegarem juntos.
struct Slow<'a> {
    inner: &'a Remote<FakeDatabase, MemoryStorage>,
    asked: Cell<u32>,
    yielded: Cell<bool>,
}

struct Yield(bool);

impl Future for Yield {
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

impl Source for Slow<'_> {
    fn since(&self, seq: u64) -> impl Future<Output = Result<Batch, String>> {
        self.asked.set(self.asked.get() + 1);
        let first = !self.yielded.replace(true);
        async move {
            let got = self.inner.events_since(seq).await;
            Yield(!first).await;
            got
        }
    }

    fn pause(&self, ms: u32) -> impl Future<Output = ()> {
        self.inner.wait(f64::from(ms))
    }
}

#[test]
fn two_notices_together_make_one_check_that_asks_again_at_the_end() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let catcher = Catcher::new();
    let slow = Slow {
        inner: &r,
        asked: Cell::new(0),
        yielded: Cell::new(false),
    };
    b.external(&hide(), &uuid(150));
    let mut first = pin!(catcher.run(&slow, &screen));
    let mut cx = Context::from_waker(Waker::noop());
    assert!(first.as_mut().poll(&mut cx).is_pending());
    // o segundo aviso chega com a primeira conferência no ar: não pergunta, só pede que a outra repita
    assert_eq!(block_on(catcher.run(&slow, &screen)), Outcome::Quiet);
    assert_eq!(slow.asked.get(), 1);
    b.external(&show(), &uuid(151));
    let done = loop {
        if let Poll::Ready(v) = first.as_mut().poll(&mut cx) {
            break v;
        }
    };
    assert_eq!(
        done,
        Outcome::Applied(2),
        "os dois eventos, um de cada pergunta"
    );
    assert_eq!(slow.asked.get(), 2, "perguntou de novo no fim");
    assert_eq!(screen.hash(), b.hash());
}

#[test]
fn the_reply_that_arrives_after_the_check_already_brought_the_events_does_not_enter_twice() {
    let b = with_four_events();
    let r = Rc::new(remote(&b));
    let screen = Screen::open(&b);
    let t = RealTransport::new(Rc::clone(&r), Rc::new(|| {}));
    let intent = hide();
    let body = block_on(t.send(intent.clone(), uuid(160), None)).unwrap();
    // o canal avisou antes da resposta chegar à tela: a conferência traz o evento
    assert!(matches!(
        block_on(Catcher::new().run(&*r, &screen)),
        Outcome::Applied(1)
    ));
    let Reply::Events { events, hash, .. } = read_reply(&body).unwrap() else {
        panic!("{body}")
    };
    let fresh = screen.table.borrow_mut().take_fresh(events).unwrap();
    assert!(fresh.is_empty(), "o evento já estava na tela");
    assert_eq!(screen.hash(), hash);
    assert_eq!(screen.seq() as usize, b.seq());
}

// ------------------------------------------------------------ a anotação e os avisos (tarefa 143)

#[test]
fn the_note_goes_to_the_function_as_text_and_comes_back_from_the_database() {
    let b = with_four_events();
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| {}));
    let text = "ataca \"quem\" encostar\nação";
    block_on(t.aside(Aside::Note(3, text.to_owned()))).unwrap();
    let call = b.function_calls().pop().unwrap();
    assert_eq!(
        call.url,
        format!("{URL}/functions/v1/mesa-intencao?acao=anotacao&combate={COMBAT}&peca=3")
    );
    assert_eq!(call.body.as_deref(), Some(text));
    assert_eq!(
        call.header("content-type"),
        Some("text/plain;charset=UTF-8")
    );
    assert_eq!(b.seq(), 4, "não é evento");
    let list = read_notes(&block_on(t.aside(Aside::Notes)).unwrap()).unwrap();
    assert_eq!(
        list.iter()
            .map(|n| (n.piece, n.text.as_str()))
            .collect::<Vec<_>>(),
        vec![(3, text)]
    );
    // vazia: apaga (o corpo vai, vazio)
    block_on(t.aside(Aside::Note(3, String::new()))).unwrap();
    assert_eq!(b.function_calls().pop().unwrap().body.as_deref(), Some(""));
    assert_eq!(block_on(t.aside(Aside::Notes)).unwrap(), "[]");
}

#[test]
fn the_note_that_fails_says_why_and_repeats_only_what_may_work() {
    let b = with_four_events();
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| {}));
    let save = |text: &str| block_on(t.aside(Aside::Note(3, text.to_owned())));
    assert_eq!(
        save("a\u{1}b").unwrap_err(),
        "a anotação não leva caractere de controle"
    );
    assert_eq!(b.function_calls().len(), 1, "a recusa não repete");
    for (status, body, want) in [
        (
            413,
            r#"{"erro":"anotacao_grande"}"#,
            "a anotação é grande demais",
        ),
        (
            413,
            r#"{"erro":"anotacoes_demais"}"#,
            "o combate já tem anotações demais, apague uma antes",
        ),
        (
            404,
            r#"{"erro":"combate_inexistente"}"#,
            "este combate não existe, ou não é seu",
        ),
        (
            400,
            r#"{"erro":"anotacao_invalida"}"#,
            "a mesa não entendeu o pedido (anotacao_invalida)",
        ),
        (401, r#"{"erro":"jwt_invalido"}"#, SESSION_OVER),
    ] {
        b.fail_next(Fault::Status(status, body));
        assert_eq!(save("x").unwrap_err(), want);
    }
    assert!(b.slept().is_empty());
    // a rede que cai manda de novo: gravar duas vezes dá no mesmo
    b.fail_next(Fault::Network);
    save("y").unwrap();
    assert_eq!(b.slept(), vec![RETRY_WAIT_MS]);
    b.0.borrow_mut().reads_down = true;
    assert_eq!(block_on(t.aside(Aside::Notes)).unwrap_err(), NO_CONNECTION);
}

// ------------------------------------------------------------ o nome da peça e os jogadores (tarefa 145, fatia 5)

/// Gravar o nome não mexe na arte, que a função recebe junto; vazio, o nome fica oculto.
#[test]
fn the_name_is_written_with_the_art_that_was_there() {
    let b = with_four_events();
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| {}));
    let art = serde_json::json!({"modo": "outra", "ref": "x.webp"});
    b.0.borrow_mut().looks = vec![
        serde_json::json!({"peca": 3, "nome": {"modo": "oculto", "texto": null}, "arte": art}),
        serde_json::json!({"peca": 9, "nome": {"modo": "bestiario", "texto": "Lobo"}, "arte": {"modo": "oculta", "ref": null}}),
    ];
    let names = || {
        read_notes(&block_on(t.aside(Aside::Names)).unwrap())
            .unwrap()
            .into_iter()
            .map(|n| (n.piece, n.text))
            .collect::<Vec<_>>()
    };
    let last = || -> Value {
        serde_json::from_str(b.function_calls().pop().unwrap().body.as_deref().unwrap()).unwrap()
    };
    assert_eq!(names(), vec![(9, "Lobo".to_owned())]);
    block_on(t.aside(Aside::Name(3, "Capitão \"Zé\"".to_owned()))).unwrap();
    let url = b.function_calls().pop().unwrap().url;
    assert!(
        url.ends_with(&format!("?acao=aparencia&combate={COMBAT}&peca=3")),
        "{url}"
    );
    assert_eq!(
        last(),
        serde_json::json!({"nome": {"modo": "proprio", "texto": "Capitão \"Zé\""}, "arte": art})
    );
    assert_eq!(names().len(), 2);
    block_on(t.aside(Aside::Name(3, String::new()))).unwrap();
    assert_eq!(
        last(),
        serde_json::json!({"nome": {"modo": "oculto"}, "arte": art})
    );
    assert_eq!(names(), vec![(9, "Lobo".to_owned())]);
    // a peça de que o banco não sabe nada vai com a arte oculta
    block_on(t.aside(Aside::Name(4, "Guarda".to_owned()))).unwrap();
    assert_eq!(last()["arte"], serde_json::json!({"modo": "oculta"}));
    assert_eq!(b.seq(), 4, "não é evento");
    // a recusa da função, com a frase dela
    for (status, body, want) in [
        (
            400,
            r#"{"erro":"aparencia_invalida","frase":"o nome tem de ter de 1 a 80 letras"}"#,
            "o nome tem de ter de 1 a 80 letras",
        ),
        (
            413,
            r#"{"erro":"aparencias_demais"}"#,
            "o combate já tem nomes demais, oculte um antes",
        ),
    ] {
        b.fail_next(Fault::Status(status, body));
        assert_eq!(
            block_on(t.aside(Aside::Name(3, "x".to_owned()))).unwrap_err(),
            want
        );
    }
}

/// A lista dos jogadores junta o número do banco com o nome da conta. Sem o nome, vale o número.
#[test]
fn the_players_come_with_their_names_and_who_left_is_marked() {
    let b = with_four_events();
    let r = Rc::new(remote(&b));
    block_on(r.open()).unwrap();
    let t = RealTransport::new(Rc::clone(&r), Rc::new(|| {}));
    let players = || {
        read_players(&block_on(t.aside(Aside::Players)).unwrap())
            .unwrap()
            .into_iter()
            .map(|p| (p.number, p.name, p.here))
            .collect::<Vec<_>>()
    };
    let named = |a: &str| {
        vec![
            (1, a.to_owned(), true),
            (2, "Jogador 2".to_owned(), false),
            (3, "Jogador 3".to_owned(), true),
        ]
    };
    assert_eq!(players(), named("Ana"));
    // o identificador torto não vai para o endereço
    let asked = b.0.borrow().requests.last().unwrap().url.clone();
    assert!(
        asked.ends_with(&format!(
            "/rest/v1/profiles?select=id,nome&id=in.({ANA},{BETO})"
        )),
        "{asked}"
    );
    b.0.borrow_mut().no_accounts = true;
    assert_eq!(players(), named("Jogador 1"));
}

/// A ficha vem com o número de quem ainda está na mesa. A de quem saiu, e a vaga, ficam sem dono.
#[test]
fn the_sheets_come_with_the_number_of_their_player() {
    let b = with_four_events();
    let r = Rc::new(remote(&b));
    block_on(r.open()).unwrap();
    let t = RealTransport::new(Rc::clone(&r), Rc::new(|| {}));
    let sheets = || block_on(t.aside(Aside::Sheets));
    let got: Vec<_> = read_sheets(&sheets().unwrap())
        .unwrap()
        .into_iter()
        .map(|s| (s.id, s.owner, s.opening, s.radius))
        .collect();
    assert_eq!(
        got,
        [
            ("f1".to_owned(), Some(1), None, SMALL_CM),
            ("f2".to_owned(), None, None, MEDIUM_CM),
            (
                "f3".to_owned(),
                None,
                Some("Curandeiro".to_owned()),
                MEDIUM_CM
            ),
        ]
    );
    // a resposta que não é uma lista não vira mesa sem fichas
    b.0.borrow_mut().sheets = serde_json::json!({ "message": "x" });
    assert!(sheets().is_err());
    // sem saber de quem são as fichas, nada
    b.0.borrow_mut().reads_down = true;
    assert!(sheets().is_err());
}

/// Pôr uma peça vai pela ação dela, e a resposta entra na tela como a de um gesto. O mesmo id repetido não põe outra.
#[test]
fn a_piece_goes_in_through_its_own_action() {
    let b = with_four_events();
    let r = Rc::new(remote(&b));
    let t = RealTransport::new(Rc::clone(&r), Rc::new(|| {}));
    let screen = Screen::open(&b);
    let placing = Placing {
        climb: None,
        name: "Vigia".to_owned(),
        side: 1,
        owner: Owner::Master,
        hidden: true,
        origin: Origin::Improvised {
            wits: 2,
            alertness: 1,
            dexterity: 3,
        },
        reach: None,
        radius: MEDIUM_CM,
    };
    let number = screen.table.borrow().next_number();
    let request = placing.request(number, Point::new(300, 300).unwrap());
    // a resposta se perde e o pedido vai de novo, com o mesmo id
    b.fail_next(Fault::LostReply);
    let body = block_on(t.place(request.clone(), uuid(900))).unwrap();
    assert_eq!(
        b.seq(),
        6,
        "a colocação e a marca de escondida, uma vez só: {body}"
    );
    let calls = b.function_calls();
    assert_eq!(calls.len(), 2);
    for c in &calls {
        assert!(c.url.ends_with(&format!(
            "/functions/v1/mesa-intencao?acao=por_peca&combate={COMBAT}&id={}",
            uuid(900)
        )));
        assert_eq!(c.body.as_deref(), Some(&*request));
    }
    let placed = read_placed(&body).unwrap();
    assert_eq!((placed.piece, placed.name.as_str()), (number, "Vigia"));
    // e a lista das peças do Mestre a traz, com o nome que só ele vê
    let own = centelha_grid_view::mesa::read_own(&block_on(t.aside(Aside::Own)).unwrap()).unwrap();
    assert_eq!(own.len(), 1);
    assert_eq!((own[0].piece, own[0].name.as_str()), (number, "Vigia"));
    // o que o servidor não aceita chega como recusa, com a frase dele
    let refused = |status, body| {
        b.fail_next(Fault::Status(status, body));
        block_on(t.place(request.clone(), uuid(901))).map(|t| match read_reply(&t) {
            Ok(Reply::Refused { code, phrase }) => (code, phrase),
            other => panic!("{other:?}"),
        })
    };
    let pair = |a: &str, b: &str| Ok((a.to_owned(), b.to_owned()));
    assert_eq!(
        refused(
            400,
            r#"{"erro":"por_peca_invalida","frase":"o nome tem de ter de 1 a 80 letras"}"#
        ),
        pair("por_peca_invalida", "o nome tem de ter de 1 a 80 letras")
    );
    assert_eq!(
        refused(400, r#"{"erro":"acao_desconhecida"}"#),
        pair(
            "acao_desconhecida",
            "o servidor ainda não sabe pôr esta peça, tente mais tarde"
        )
    );
    // o resto é falha, como na intenção
    assert!(refused(400, r#"{"erro":"por_peca_invalida"}"#).is_err());
    assert!(refused(409, r#"{"erro":"combate_encerrado"}"#).is_err());
    assert_eq!(b.seq(), 6);
}

/// O servidor com o passo 47 do cenário (o Tick em que a peça 1 encosta na 7, escondida), e a 7 anotada antes dele.
fn with_a_bump() -> FakeDatabase {
    let b = FakeDatabase::new();
    let mut names: Vec<_> = std::fs::read_dir(format!("{}/cenario", fixtures()))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    let mut log = Vec::new();
    for p in names.iter().take(47) {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
        if matches!(v["chamada"].as_str(), Some("intencao" | "desfazer"))
            && let Some(list) = v["resposta"]["eventos"].as_array()
        {
            log.extend(list.iter().map(Value::to_string));
        }
    }
    {
        let mut s = b.0.borrow_mut();
        s.server = FakeServer::new(&s.map, Mode::Pgr, &format!("[{}]", log.join(","))).unwrap();
        s.events = log;
        s.server.note(7, "ataca quem encostar").unwrap();
    }
    b
}

#[test]
fn the_notices_come_with_the_events_page_by_page() {
    let b = with_a_bump();
    let r = remote(&b);
    let screen = Screen::open(&b);
    b.external(&intent_text(&close_tick_intent()).unwrap(), &uuid(170));
    assert_eq!(b.seq(), 31);
    let want = vec![Notice {
        seq: 31,
        piece: 7,
        text: "ataca quem encostar".to_owned(),
    }];
    // uma página por evento: os avisos de todas elas
    b.0.borrow_mut().page_cap = 1;
    assert_eq!(
        block_on(Catcher::new().run(&r, &screen)),
        Outcome::Applied(2)
    );
    assert_eq!(*screen.notices.borrow(), vec![Some(want.clone())]);
    // o banco sem os avisos numa das páginas: os eventos valem, e a tela sabe que não os leu
    b.0.borrow_mut().no_notices = true;
    let got = block_on(r.events_since(29)).unwrap();
    assert_eq!((got.events.len(), got.notices), (2, None));
}

/// A resposta com `avisos: null`: a leitura seguinte parte de antes do esbarrão e traz o aviso, sem repetir evento.
#[test]
fn the_events_asked_again_for_a_notice_do_not_enter_twice() {
    let b = with_a_bump();
    let screen = Screen::open(&b);
    b.external(&intent_text(&close_tick_intent()).unwrap(), &uuid(171));
    let r = remote(&b);
    block_on(Catcher::new().run(&r, &screen));
    assert_eq!(screen.seq(), 31);
    let again = block_on(r.events_since(30)).unwrap();
    assert_eq!(again.events.len(), 1);
    assert_eq!(screen.feed(&again), Fed::Applied(0));
    assert_eq!(screen.hash(), b.hash());
    assert_eq!(again.notices.unwrap().len(), 1);
}

// ------------------------------------------------------------ o canal contra o servidor de mentira

/// O que o navegador faz com as ordens do canal, contra o servidor de mentira: as entradas no canal seguem um roteiro.
struct World<'a> {
    link: Link,
    joins: VecDeque<Result<(), &'static str>>,
    remote: &'a Remote<FakeDatabase, MemoryStorage>,
    screen: &'a Screen,
    catcher: Catcher,
    notes: Vec<Option<&'static str>>,
    logs: Vec<&'static str>,
    pulse: bool,
    connects: u32,
}

impl World<'_> {
    fn feed(&mut self, input: Input) {
        let mut queue = VecDeque::from([input]);
        while let Some(i) = queue.pop_front() {
            for out in self.link.step(i) {
                match out {
                    Output::Connect => {
                        self.connects += 1;
                        queue.push_back(match self.joins.pop_front().unwrap_or(Ok(())) {
                            Ok(()) => Input::Joined,
                            Err(why) => Input::Refused(why.to_owned()),
                        });
                    }
                    Output::RetryIn { n, .. } => queue.push_back(Input::RetryDue(n)),
                    Output::RecheckIn { n, .. } => {
                        queue.push_back(Input::RecheckDue { n, busy: false });
                    }
                    Output::Probe => {}
                    Output::StartPulse(_) => self.pulse = true,
                    Output::CatchUp => {
                        block_on(self.catcher.run(self.remote, self.screen));
                    }
                    Output::Note(n) => self.notes.push(n),
                    Output::Log(l) => self.logs.push(l),
                }
            }
        }
    }
}

#[test]
fn the_missing_partition_then_the_second_try_works_and_the_pulse_stays_silent() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let mut w = World {
        link: Link::new(|| 0.0),
        joins: VecDeque::from([Err(
            "MissingPartition: Realtime was unable to find the expected messages partition",
        )]),
        remote: &r,
        screen: &screen,
        catcher: Catcher::new(),
        notes: Vec::new(),
        logs: Vec::new(),
        pulse: false,
        connects: 0,
    };
    // o servidor ganha um evento enquanto a tela tenta entrar no canal
    b.external(&hide(), &uuid(170));
    w.feed(Input::Start);
    assert_eq!(w.connects, 2);
    assert_eq!(w.link.state(), State::Live);
    // o pulso corre desde o começo, e com o canal de pé não avisa nada na tela
    assert!(w.pulse);
    assert_eq!(w.notes, vec![None]);
    assert_eq!(w.logs.len(), 1);
    // ao entrar, pediu os eventos que faltavam
    assert_eq!(screen.seq() as usize, b.seq());
    // um aviso do canal traz o seguinte
    b.external(&show(), &uuid(171));
    w.feed(Input::Lote);
    assert_eq!(screen.hash(), b.hash());
    // o que o Mestre faz fora da vista dos jogadores não gera aviso no canal: o pulso silencioso o traz
    b.external(&hide(), &uuid(172));
    assert_ne!(screen.seq() as usize, b.seq());
    w.feed(Input::PulseDue);
    assert_eq!(screen.seq() as usize, b.seq());
    assert_eq!(screen.hash(), b.hash());
    assert_eq!(w.notes, vec![None], "o pulso em Live não põe aviso na tela");
}

#[test]
fn two_failures_fall_to_the_pulse_that_brings_the_events_and_the_channel_that_comes_back_adds_nothing()
 {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let mut w = World {
        link: Link::new(|| 0.0),
        joins: VecDeque::from([Err("MissingPartition"), Err("MissingPartition")]),
        remote: &r,
        screen: &screen,
        catcher: Catcher::new(),
        notes: Vec::new(),
        logs: Vec::new(),
        pulse: false,
        connects: 0,
    };
    w.feed(Input::Start);
    assert_eq!(w.link.state(), State::Refused);
    assert!(w.pulse);
    assert_eq!(
        w.notes.last(),
        Some(&Some("Sem tempo real: a mesa confere a cada 30 s."))
    );
    // sem canal, o pulso é o que traz
    b.external(&hide(), &uuid(180));
    assert_eq!(screen.seq(), 4);
    w.feed(Input::PulseDue);
    assert_eq!(screen.seq() as usize, b.seq());
    // um pulso sem novidade não muda nada
    let seq = screen.seq();
    w.feed(Input::PulseDue);
    assert_eq!(screen.seq(), seq);
    // o canal volta (a décima rodada tenta entrar de novo): o aviso sai, o pulso segue em silêncio, e nada entra
    // duas vezes
    for _ in 0..8 {
        w.feed(Input::PulseDue);
    }
    assert_eq!(w.link.state(), State::Live);
    assert!(w.pulse);
    assert_eq!(w.notes.last(), Some(&None));
    assert_eq!(screen.seq() as usize, b.seq());
    assert_eq!(screen.hash(), b.hash());
}

#[test]
fn the_channel_that_drops_comes_back_asking_for_what_it_missed_without_repeating() {
    let b = with_four_events();
    let r = remote(&b);
    let screen = Screen::open(&b);
    let mut w = World {
        link: Link::new(|| 0.0),
        joins: VecDeque::new(),
        remote: &r,
        screen: &screen,
        catcher: Catcher::new(),
        notes: Vec::new(),
        logs: Vec::new(),
        pulse: false,
        connects: 0,
    };
    w.feed(Input::Start);
    assert_eq!(w.link.state(), State::Live);
    // o canal cai, e o servidor ganha dois eventos nesse tempo
    b.external(&hide(), &uuid(190));
    b.external(&show(), &uuid(191));
    w.joins.push_back(Err("socket fechado"));
    w.feed(Input::Lost);
    // a primeira tentativa de reentrar falha, a segunda dá certo; entrou, e a tela já está igual à do servidor
    assert_eq!(w.link.state(), State::Live);
    assert_eq!(screen.seq() as usize, b.seq());
    assert_eq!(screen.hash(), b.hash());
    // o aviso que chega depois do evento que a tela já tem não o repete
    let seq = screen.seq();
    w.feed(Input::Lote);
    assert_eq!(screen.seq(), seq);
}

#[test]
fn the_verdict_carries_the_offer_the_screen_showed() {
    let ep = Endpoint::new(URL, ANON);
    let id = "00000000-0000-4000-8000-0000000001d1";
    for (verdict, name, ruler, text) in [
        (
            Verdict::Refuse,
            "recusar",
            Value::Null,
            Some("não <b>dá</b>"),
        ),
        (Verdict::Free, "de_graca", Value::Null, None),
        (Verdict::Price([2, 1, 0]), "preco", json!([2, 1, 0]), None),
        (Verdict::Withdraw, "retirar", Value::Null, None),
    ] {
        let r = verdict_request(&ep, "tok", COMBAT, (id, 4), verdict, text);
        assert_eq!(r.url, format!("{URL}/rest/v1/rpc/grid_responder_pedido"));
        let sent: Value = serde_json::from_str(r.body.as_deref().unwrap()).unwrap();
        let want = json!({ "p_combate": COMBAT, "p_id": id, "p_gesto": name, "p_proposta": 4,
            "p_regua": ruler, "p_resposta": text });
        assert_eq!(sent, want);
    }
    let read = |status, message: &str| {
        read_verdict(&Response {
            status,
            headers: Vec::new(),
            body: json!({ "code": "x", "message": message }).to_string(),
        })
    };
    let gone = Answer::fail("este pedido não existe mais", false, false);
    assert_eq!(read(500, "pedido_inexistente"), gone);
    assert_eq!(
        read(400, "regua_invalida"),
        Answer::fail("o preço não vale", false, false)
    );
}

// ------------------------------------------------------------ o dano que passa para a ficha (ADR 0021, item 8)

const SHEET: &str = "00000000-0000-4000-8000-000000000101";
const SHEET_2: &str = "00000000-0000-4000-8000-000000000103";

/// Põe pelo painel as peças `n` de cada ficha, e uma do bestiário.
fn with_sheet_pieces(sheets: &[(u32, &str)]) -> FakeDatabase {
    let b = with_four_events();
    let r = Rc::new(remote(&b));
    let t = RealTransport::new(Rc::clone(&r), Rc::new(|| {}));
    let place = |piece: u32, origin: Value| {
        let request = json!({
            "peca": piece, "nome": "x", "pos": [100 * (piece - 4), 900], "direcao": [1, 0], "lado": 0, "dono": "mestre",
            "escondida": false, "origem": origin,
        });
        let body = block_on(t.place(request.to_string(), uuid(700 + piece))).unwrap();
        assert!(body.contains("eventos"), "{body}");
    };
    for &(piece, id) in sheets {
        place(piece, json!({ "tipo": "ficha", "id": id }));
    }
    place(5, json!({ "tipo": "criatura", "id": "lobo" }));
    b
}

fn harm_calls(b: &FakeDatabase) -> Vec<Request> {
    let mut all = b.0.borrow().requests.clone();
    all.retain(|r| r.url.contains("personagem_dano"));
    all
}

/// Uma leitura traz as fichas de todas as peças, cada ficha uma vez; a que não vem está inteira, e a criatura fica de fora.
#[test]
fn the_harm_of_the_sheets_comes_in_one_reading() {
    let b = with_sheet_pieces(&[(6, SHEET), (7, SHEET_2), (8, SHEET)]);
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| {}));
    let row = json!([{ "personagem_id": SHEET, "nao_letal": 1, "letal": 2, "agravado": 3 }]);
    b.0.borrow_mut().harms = (200, pg_json(&row));
    let got: Value = serde_json::from_str(&block_on(t.aside(Aside::Harms)).unwrap()).unwrap();
    assert_eq!(
        got,
        json!([
            { "peca": 6, "ficha": SHEET, "marcas": [1, 2, 3] },
            { "peca": 7, "ficha": SHEET_2, "marcas": [0, 0, 0] },
            { "peca": 8, "ficha": SHEET, "marcas": [1, 2, 3] },
        ])
    );
    let calls = harm_calls(&b);
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].method, Method::Get);
    assert_eq!(
        calls[0].url,
        format!(
            "{URL}/rest/v1/personagem_dano?personagem_id=in.({SHEET},{SHEET_2})&select=personagem_id,nao_letal,letal,agravado"
        )
    );
    // sem peça de ficha, a tabela nem se lê
    let b = with_sheet_pieces(&[]);
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| {}));
    assert_eq!(block_on(t.aside(Aside::Harms)).unwrap(), "[]");
    assert!(harm_calls(&b).is_empty());
}

const NO_TABLE: &str = r#"{"code":"PGRST205","message":"Could not find the table"}"#;
const DENIED: &str = r#"{"code":"42501","message":"new row violates row-level security policy"}"#;

/// Antes da migração, e quando o banco recusa ou não responde como se espera, a frase diz o que houve.
#[test]
fn the_harm_that_does_not_read_says_why() {
    let b = with_sheet_pieces(&[(6, SHEET)]);
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| {}));
    for (code, body, want) in [
        (
            404,
            NO_TABLE,
            "o servidor ainda não guarda o dano nas fichas",
        ),
        (401, DENIED, SESSION_OVER),
        (500, "{}", "o servidor respondeu com o erro 500"),
        (200, "{}", "a resposta do banco não abre"),
    ] {
        b.0.borrow_mut().harms = (code, body.to_owned());
        assert_eq!(block_on(t.aside(Aside::Harms)).unwrap_err(), want, "{code}");
    }
}

/// Um pedido por personagem, sempre com as três marcas, que troca o que havia. A rede que cai repete; a recusa, não.
#[test]
fn the_harm_is_written_whole_one_sheet_at_a_time() {
    let b = with_four_events();
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| panic!("não é do combate")));
    let row = Row {
        piece: 6,
        sheet: SHEET.to_owned(),
        has: [9, 9, 9],
        now: [20, 15, 0],
    };
    let pass = || block_on(t.aside(Aside::PassHarm(row.clone())));
    pass().unwrap();
    let call = harm_calls(&b).pop().unwrap();
    assert_eq!(call.method, Method::Post);
    assert_eq!(
        call.url,
        format!("{URL}/rest/v1/personagem_dano?on_conflict=personagem_id")
    );
    assert_eq!(
        call.header("prefer"),
        Some("resolution=merge-duplicates,return=minimal")
    );
    let body: Value = serde_json::from_str(call.body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({ "personagem_id": SHEET, "nao_letal": 20, "letal": 15, "agravado": 0 })
    );
    let mut sent = 1;
    for (answers, calls, want) in [
        (
            vec![(403, DENIED)],
            1,
            Err("a ficha foi apagada, ou saiu desta mesa"),
        ),
        (
            vec![(404, NO_TABLE)],
            1,
            Err("o servidor ainda não guarda o dano nas fichas"),
        ),
        (vec![(401, DENIED)], 1, Err(SESSION_OVER)),
        (
            vec![(400, "{}")],
            1,
            Err("o servidor respondeu com o erro 400"),
        ),
        (vec![(0, "")], 2, Ok(())),
        (vec![(503, "{}")], 2, Ok(())),
        (vec![(0, ""), (0, "")], 2, Err(NO_CONNECTION)),
    ] {
        b.0.borrow_mut().harm_writes = answers.into();
        let got = pass().map(|_| ());
        assert_eq!(got, want.map_err(str::to_owned));
        sent += calls;
        assert_eq!(harm_calls(&b).len(), sent, "{want:?}");
    }
}

/// A ficha que o Mestre abre pela peça: um pedido só, pelo id dela, e a resposta segue como veio.
#[test]
fn the_sheet_of_a_piece_is_read_by_its_id() {
    let b = with_four_events();
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| panic!("não é do combate")));
    let sheet = |id: &str| block_on(t.aside(Aside::Sheet(id.to_owned())));
    b.0.borrow_mut().sheets = serde_json::json!([{ "nome": "Ana", "ficha": { "x": 1 } }]);
    let got = read_sheet(&sheet(SHEET).unwrap()).unwrap();
    assert_eq!(
        (got.name.as_str(), got.raw.contains("\"x\"")),
        ("Ana", true)
    );
    assert_eq!(got.portrait, None);
    let asked = |b: &FakeDatabase| -> Vec<String> {
        let s = b.0.borrow();
        let of = |r: &&Request| r.url.contains("select=nome,ficha") || r.url.contains("/storage/");
        s.requests
            .iter()
            .filter(of)
            .map(|r| r.url.clone())
            .collect()
    };
    let want =
        format!("{URL}/rest/v1/personagens?select=nome,ficha,imagem_path,imagem_pos&id=eq.{SHEET}");
    assert_eq!(asked(&b), [want]);
    // o que não é um id nem sai daqui
    assert!(sheet("x&select=*").is_err());
    assert_eq!(asked(&b).len(), 1);
    b.0.borrow_mut().reads_down = true;
    assert!(sheet(SHEET).is_err());
}

/// O retrato vem com o endereço assinado; sem ele, por qualquer motivo, a ficha abre do mesmo jeito.
#[test]
fn the_sheet_brings_its_portrait_when_it_can() {
    let b = with_four_events();
    let t = RealTransport::new(Rc::new(remote(&b)), Rc::new(|| panic!("não é do combate")));
    let read = || read_sheet(&block_on(t.aside(Aside::Sheet(SHEET.to_owned()))).unwrap()).unwrap();
    let row = |path: Value| serde_json::json!([{ "nome": "Ana", "ficha": { "x": 1 }, "imagem_path": path, "imagem_pos": { "z": 2 } }]);
    let signed = |b: &FakeDatabase| {
        let s = b.0.borrow();
        let of = |r: &&Request| r.url.contains("/storage/");
        s.requests.iter().filter(of).count()
    };
    b.0.borrow_mut().sheets = row(format!("{SHEET}/retrato-1.webp").into());
    let got = read();
    let want = format!("{URL}/storage/v1/object/sign/personagens/{SHEET}/retrato-1.webp?token=t");
    assert_eq!(got.portrait, Some(want));
    assert!(got.framing.is_some_and(|f| f.contains("\"z\"")) && got.raw.contains("\"x\""));
    assert_eq!(signed(&b), 1);
    for fault in [Portrait::Refused, Portrait::Hangs] {
        b.0.borrow_mut().portrait = fault;
        let got = read();
        assert_eq!((got.name.as_str(), got.portrait), ("Ana", None));
    }
    // sem retrato, nada se pede ao balde
    let before = signed(&b);
    for none in [Value::Null, "".into()] {
        b.0.borrow_mut().sheets = row(none);
        assert_eq!(read().portrait, None);
    }
    assert_eq!(signed(&b), before);
}
