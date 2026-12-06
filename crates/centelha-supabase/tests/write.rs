//! A gravação da ficha em `personagens` contra respostas gravadas
//! (`tests/fixtures/gravar-*.json`, feitas à mão com uuids inventados) e contra a
//! referência `tests/parity/character-write.json` (os corpos que o site atual
//! manda, escritos pelo TypeScript). Sem rede.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Character, CharacterUpdate, Client, Config, Error, Method, NewCharacter, Request, Response,
    Session, Transport, js_json,
};
use serde_json::{Value, json};

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

struct Fixture {
    response: Result<Response, Error>,
    seen: RefCell<Vec<Request>>,
}

impl Transport for Fixture {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.seen.borrow_mut().push(request);
        self.response.clone()
    }
}

fn fixture(name: &str) -> Response {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    let d: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let body = match d.get("raw") {
        Some(Value::String(s)) => s.clone(),
        _ => d["body"].to_string(),
    };
    Response {
        status: d["status"].as_u64().unwrap() as u16,
        headers: Vec::new(),
        body,
    }
}

fn client(response: Result<Response, Error>) -> Client<Fixture> {
    Client::new(
        Config::new("https://exemplo.invalid/", "chave-de-teste"),
        Fixture {
            response,
            seen: RefCell::new(Vec::new()),
        },
    )
}

fn session() -> Session {
    Session::new("token-de-teste")
}

fn sent(c: &Client<Fixture>) -> Request {
    let seen = c.transport().seen.borrow();
    assert_eq!(
        seen.len(),
        1,
        "esperava um pedido só (a escrita não se repete)"
    );
    seen[0].clone()
}

const USER: &str = "00000000-0000-4000-8000-000000000001";
const TABLE: &str = "00000000-0000-4000-8000-0000000000aa";

#[test]
fn insert_builds_the_request_supabase_js_builds() {
    let sheet = json!({"nome": " Kael ", "raca": "humano", "centelha": 3, "peso": 1.0});
    let c = client(Ok(fixture("gravar-criado.json")));
    let new = NewCharacter {
        owner_id: USER,
        table_id: None,
        sheet: &sheet,
    };
    let id = block_on(c.insert_character(&session(), &new)).unwrap();
    assert_eq!(id, "00000000-0000-4000-8000-000000000031");
    let r = sent(&c);
    assert_eq!(r.method, Method::Post);
    assert_eq!(
        r.url,
        "https://exemplo.invalid/rest/v1/personagens?select=id"
    );
    assert_eq!(r.header("apikey"), Some("chave-de-teste"));
    assert_eq!(r.header("Authorization"), Some("Bearer token-de-teste"));
    assert_eq!(
        r.header("Accept"),
        Some("application/vnd.pgrst.object+json")
    );
    assert_eq!(r.header("Content-Type"), Some("application/json"));
    assert_eq!(r.header("Prefer"), Some("return=representation"));
    assert_eq!(
        r.body.as_deref(),
        Some(
            r#"{"dono_id":"00000000-0000-4000-8000-000000000001","mesa_id":null,"nome":"Kael","conceito":"","ficha":{"nome":" Kael ","raca":"humano","centelha":3,"peso":1}}"#
        )
    );
}

#[test]
fn insert_sends_the_table_when_there_is_one() {
    let sheet = json!({"id": {"nome": "Sora", "conceito": "Ladina"}});
    let c = client(Ok(fixture("gravar-criado.json")));
    let new = NewCharacter {
        owner_id: USER,
        table_id: Some(TABLE),
        sheet: &sheet,
    };
    block_on(c.insert_character(&session(), &new)).unwrap();
    let body: Value = serde_json::from_str(sent(&c).body.as_deref().unwrap()).unwrap();
    assert_eq!(body["mesa_id"], TABLE);
    assert_eq!(body["nome"], "Sora");
    assert_eq!(body["conceito"], "Ladina");
}

#[test]
fn update_builds_the_patch() {
    let sheet = json!({"nome": "Kael"});
    let c = client(Ok(fixture("gravar-atualizado.json")));
    let up = CharacterUpdate {
        id: "00000000-0000-4000-8000-000000000031",
        sheet: &sheet,
        updated_at: "2026-12-03T12:00:00.000Z",
    };
    block_on(c.update_character(&session(), &up)).unwrap();
    let r = sent(&c);
    assert_eq!(r.method, Method::Patch);
    assert_eq!(
        r.url,
        "https://exemplo.invalid/rest/v1/personagens?id=eq.00000000-0000-4000-8000-000000000031"
    );
    assert_eq!(r.header("Content-Type"), Some("application/json"));
    assert_eq!(
        r.header("Prefer"),
        None,
        "o update do site não pede a linha de volta"
    );
    assert_eq!(
        r.body.as_deref(),
        Some(
            r#"{"nome":"Kael","conceito":"","ficha":{"nome":"Kael"},"atualizado_em":"2026-12-03T12:00:00.000Z"}"#
        )
    );
}

#[test]
fn the_write_errors_come_back_and_nothing_is_retried() {
    let sheet = json!({"nome": "Kael"});
    for (file, status, code) in [
        ("sem-permissao.json", 401, "PGRST301"),
        ("gravar-negado-rls.json", 403, "42501"),
        ("gravar-conflito.json", 409, "23503"),
    ] {
        let c = client(Ok(fixture(file)));
        let new = NewCharacter {
            owner_id: USER,
            table_id: Some(TABLE),
            sheet: &sheet,
        };
        match block_on(c.insert_character(&session(), &new)) {
            Err(Error::Http {
                status: s,
                code: Some(k),
                ..
            }) => assert_eq!((s, k.as_str()), (status, code)),
            other => panic!("{file}: {other:?}"),
        }
        sent(&c);
        let c = client(Ok(fixture(file)));
        let up = CharacterUpdate {
            id: "x",
            sheet: &sheet,
            updated_at: "t",
        };
        assert!(matches!(
            block_on(c.update_character(&session(), &up)),
            Err(Error::Http { status: s, .. }) if s == status
        ));
        sent(&c);
    }
}

#[test]
fn a_transport_failure_and_a_reply_without_id_are_errors() {
    let sheet = json!({});
    let c = client(Err(Error::Transport("sem rede".into())));
    let new = NewCharacter {
        owner_id: USER,
        table_id: None,
        sheet: &sheet,
    };
    assert_eq!(
        block_on(c.insert_character(&session(), &new)),
        Err(Error::Transport("sem rede".into()))
    );
    let c = client(Ok(fixture("gravar-sem-id.json")));
    assert!(matches!(
        block_on(c.insert_character(&session(), &new)),
        Err(Error::Decode(_))
    ));
}

#[test]
fn the_request_debug_hides_the_secrets() {
    let sheet = json!({});
    let c = client(Ok(fixture("gravar-criado.json")));
    let new = NewCharacter {
        owner_id: USER,
        table_id: None,
        sheet: &sheet,
    };
    block_on(c.insert_character(&session(), &new)).unwrap();
    let shown = format!("{:?}", sent(&c));
    assert!(
        !shown.contains("chave-de-teste") && !shown.contains("token-de-teste"),
        "{shown}"
    );
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/character-write.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// O corpo do pedido que o cliente monta para a ficha, pelo transporte de teste.
fn body_of(send: impl FnOnce(&Client<Fixture>)) -> String {
    let c = client(Ok(fixture("gravar-criado.json")));
    send(&c);
    sent(&c).body.unwrap()
}

#[test]
fn the_bodies_are_byte_for_byte_what_the_site_sends() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let mut mesa = 0;
    for case in cases {
        let id = case["id"].as_str().unwrap();
        let sheet = &case["ficha"];
        let new = body_of(|c| {
            let n = NewCharacter {
                owner_id: USER,
                table_id: None,
                sheet,
            };
            block_on(c.insert_character(&session(), &n)).unwrap();
        });
        assert_eq!(
            new,
            case["novo"].as_str().unwrap(),
            "{id}: o corpo do insert"
        );
        // o nome e o conceito da linha são os do TypeScript
        let sent_body: Value = serde_json::from_str(&new).unwrap();
        assert_eq!(sent_body["nome"], case["nome"], "{id}: nome");
        assert_eq!(sent_body["conceito"], case["conceito"], "{id}: conceito");
        if let Some(want) = case.get("mesa") {
            let b = body_of(|c| {
                let n = NewCharacter {
                    owner_id: USER,
                    table_id: Some(TABLE),
                    sheet,
                };
                block_on(c.insert_character(&session(), &n)).unwrap();
            });
            assert_eq!(b, want.as_str().unwrap(), "{id}: o corpo do insert na mesa");
            mesa += 1;
        }
        if let Some(want) = case.get("atualizar") {
            let c = client(Ok(fixture("gravar-atualizado.json")));
            let up = CharacterUpdate {
                id: "x",
                sheet,
                updated_at: "2026-12-03T12:00:00.000Z",
            };
            block_on(c.update_character(&session(), &up)).unwrap();
            assert_eq!(
                sent(&c).body.unwrap(),
                want.as_str().unwrap(),
                "{id}: o corpo do update"
            );
        }
    }
    assert_eq!(mesa, 12);
}

#[test]
fn a_sheet_the_site_wrote_reads_back_unchanged() {
    // a linha que o banco devolve, com a ficha do TypeScript no meio: a ficha
    // lida tem as mesmas chaves, na mesma ordem, e os mesmos números
    let r = reference();
    for case in r["cases"].as_array().unwrap() {
        let row = json!({"id": "x", "dono_id": USER, "nome": case["nome"], "ficha": case["ficha"]});
        let ch: Character = serde_json::from_value(row).unwrap();
        assert_eq!(
            js_json(&ch.sheet),
            js_json(&case["ficha"]),
            "{}",
            case["id"]
        );
    }
}
