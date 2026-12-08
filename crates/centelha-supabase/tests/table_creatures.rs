//! O "Adicionar à Mesa" do bestiário contra o site atual (tests/parity/table-creatures.json, de
//! tools/parity/table-creatures.mjs): os pedidos ao PostgREST (o `postgrest-js` rodando de verdade), a
//! regra do duplicado, os textos e a ordem das mesas (os três últimos, trechos cortados da fonte e
//! executados). Sem rede.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Client, Config, Error, Mutation, Request, Response, Session, Table, TableCreature, TableMember,
    Transport, accounts_off_notice, add_creature_mutation, creature_tables_query, flow_error_text,
    game_master_tables, game_master_tables_query, is_duplicate_error, load_tables_error_text,
    no_tables_notice, order_tables, remove_creature_mutation, sign_in_prompt, sign_in_url,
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

struct Script {
    responses: RefCell<VecDeque<Value>>,
    requests: RefCell<Vec<Request>>,
}

impl Transport for Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.requests.borrow_mut().push(request);
        let r = self
            .responses
            .borrow_mut()
            .pop_front()
            .expect("o cenário não esperava este pedido");
        if !r["network"].is_null() {
            return Err(Error::transport("Failed to fetch"));
        }
        let body = match r.get("text") {
            Some(t) => t.as_str().unwrap().to_owned(),
            None if r["status"] == json!(204) => String::new(),
            None => r["json"].to_string(),
        };
        Ok(Response {
            status: r["status"].as_u64().unwrap() as u16,
            headers: Vec::new(),
            body,
        })
    }
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/table-creatures.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn config(r: &Value) -> Config {
    Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap())
}

fn session(r: &Value) -> Session {
    Session::new(r["token"].as_str().unwrap())
}

fn request_json(req: &Request) -> Value {
    let mut headers: Vec<(String, String)> = req
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .collect();
    headers.sort();
    json!({
        "method": req.method.as_str(),
        "url": req.url,
        "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": req.body,
    })
}

fn strings(v: &Value) -> Vec<&str> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect()
}

fn client_for(r: &Value, c: &Value) -> Client<Script> {
    let script = Script {
        responses: RefCell::new(c["responses"].as_array().unwrap().iter().cloned().collect()),
        requests: RefCell::new(Vec::new()),
    };
    Client::new(config(r), script)
}

/// O erro como o `postgrest-js` o dá: o corpo do PostgREST ou o texto.
fn error_of(message: &str) -> Error {
    Error::Http {
        status: 400,
        code: None,
        message: message.into(),
    }
}

#[test]
fn every_call_sends_the_request_the_site_sends_and_reads_the_answer_the_same_way() {
    let r = reference();
    let s = session(&r);
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 50, "só {} cenários", cases.len());
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let call = &c["call"];
        let tables = call.get("tables").map(strings).unwrap_or_default();
        let creature = call["creature"].as_str().unwrap_or_default();
        let client = client_for(&r, c);
        let want = &c["out"]["result"];
        let got: Result<Value, Error> = match call["kind"].as_str().unwrap() {
            kind @ ("add" | "remove") => {
                let m: Mutation = if kind == "add" {
                    add_creature_mutation(creature, &tables)
                } else {
                    remove_creature_mutation(creature, &tables)
                };
                assert_eq!(
                    request_json(&m.request(&config(&r), &s)),
                    c["out"]["request"],
                    "{name}"
                );
                block_on(client.write(&s, &m))
                    .map(|w| json!({ "status": w.status, "data": w.data }))
            }
            "masters" => {
                let q = game_master_tables_query(call["user"].as_str().unwrap());
                let rows = block_on(client.select(&s, &q));
                // as mesas lidas: o id e o nome de cada uma, na ordem em que vieram
                rows.map(|v| {
                    let tables: Vec<Value> = game_master_tables(v)
                        .into_iter()
                        .map(|t| json!({ "id": t.id, "nome": t.name }))
                        .collect();
                    json!({ "status": 200, "data": tables })
                })
            }
            "has" => {
                let q = creature_tables_query(creature, &tables);
                let rows = block_on(client.select(&s, &q));
                // as mesas que já têm a criatura: o `mesa_id` de cada linha
                rows.map(|v| {
                    let ids: Vec<Value> = v.iter().map(|c| json!(c.table_id)).collect();
                    json!({ "status": 200, "data": ids })
                })
            }
            other => panic!("{name}: tipo {other}"),
        };
        // um pedido só, sem nova tentativa, igual ao do `postgrest-js`
        let sent = client.transport().requests.borrow();
        assert_eq!(sent.len(), 1, "{name}");
        assert_eq!(request_json(&sent[0]), c["out"]["request"], "{name}");
        match (&got, &want["error"]) {
            (Ok(w), Value::Null) => {
                assert_eq!(w["status"], want["status"], "{name}");
                // as escritas devolvem o que o `postgrest-js` devolve; as leituras, as mesmas mesas (id e nome) e os
                // mesmos `mesa_id`, na mesma ordem
                let rows = want["data"].as_array();
                let expected = match call["kind"].as_str().unwrap() {
                    "add" | "remove" => want["data"].clone(),
                    "masters" => Value::Array(
                        rows.unwrap()
                            .iter()
                            .map(|m| json!({ "id": m["mesa"]["id"], "nome": m["mesa"]["nome"] }))
                            .collect(),
                    ),
                    _ => Value::Array(rows.unwrap().iter().map(|m| m["mesa_id"].clone()).collect()),
                };
                assert_eq!(w["data"], expected, "{name}");
            }
            (Err(Error::Transport { .. }), e) if e["transport"] == json!(true) => {}
            (
                Err(Error::Http {
                    status,
                    code,
                    message,
                }),
                e,
            ) if e["transport"] == json!(false) => {
                assert_eq!(
                    u64::from(*status),
                    want["status"].as_u64().unwrap(),
                    "{name}"
                );
                assert_eq!(message, e["message"].as_str().unwrap(), "{name}");
                assert_eq!(code.as_deref(), e["code"].as_str(), "{name}");
            }
            _ => panic!("{name}: o Rust deu {got:?}, o postgrest-js deu {want}"),
        }
    }
}

#[test]
fn the_duplicate_rule_accepts_what_the_source_accepts() {
    let r = reference();
    let list = r["duplicate"].as_array().unwrap();
    assert_eq!(
        list.len() as u64,
        r["counts"]["duplicate"].as_u64().unwrap()
    );
    for d in list {
        let message = d["message"].as_str().unwrap();
        let want = d["out"].as_bool().unwrap();
        assert_eq!(is_duplicate_error(&error_of(message)), want, "{message:?}");
    }
    // o erro de rede do JavaScript é `nome: mensagem`, e a regra olha esse texto inteiro
    let net = Error::Transport {
        name: "TypeError".into(),
        message: "Failed to fetch".into(),
    };
    assert!(!is_duplicate_error(&net));
    let odd = Error::Transport {
        name: "unique".into(),
        message: "x".into(),
    };
    assert!(is_duplicate_error(&odd));
}

#[test]
fn the_texts_are_the_ones_the_window_shows() {
    let r = reference();
    let t = &r["texts"];
    let notice = |calls: &Value, title: &str, message: &str| {
        let c = &calls[0];
        assert_eq!(c["args"][0], message);
        assert_eq!(c["args"][1], json!({ "titulo": title }));
    };
    let off = accounts_off_notice();
    notice(&t["accountsOff"], off.title, off.message);
    let none = no_tables_notice();
    notice(&t["noTables"], none.title, none.message);
    let prompt = sign_in_prompt();
    for s in t["signIn"].as_array().unwrap() {
        let c = &s["calls"][0];
        assert_eq!(c["fn"], "uiConfirmar");
        assert_eq!(c["args"][0], prompt.message);
        assert_eq!(
            c["args"][1],
            json!({ "titulo": prompt.title, "ok": prompt.confirm })
        );
        let base = s["base"].as_str().unwrap();
        assert_eq!(
            sign_in_url(base),
            s["href"].as_str().unwrap(),
            "base {base:?}"
        );
    }
    for d in t["loadError"].as_array().unwrap() {
        let m = d["message"].as_str().unwrap();
        assert_eq!(
            d["out"][0]["args"][0],
            load_tables_error_text(&error_of(m)),
            "{m:?}"
        );
    }
    for d in t["insertError"].as_array().unwrap() {
        let m = d["message"].as_str().unwrap();
        let e = error_of(m);
        // a gravação que o banco recusa por duplicado não mostra erro; as outras dizem `Erro: ...`
        if is_duplicate_error(&e) {
            assert!(d["out"].as_array().unwrap().is_empty(), "{m:?}");
        } else {
            assert_eq!(d["out"][0]["args"][0], flow_error_text(&e), "{m:?}");
        }
    }
    for d in t["deleteError"].as_array().unwrap() {
        let m = d["message"].as_str().unwrap();
        assert_eq!(
            d["out"][0]["args"][0],
            flow_error_text(&error_of(m)),
            "{m:?}"
        );
    }
}

fn table(id: &str, name: &str) -> Table {
    serde_json::from_value(json!({ "id": id, "nome": name })).unwrap()
}

#[test]
fn the_tables_come_in_the_order_the_site_sorts_them() {
    let r = reference();
    let list = r["order"].as_array().unwrap();
    assert_eq!(list.len() as u64, r["counts"]["order"].as_u64().unwrap());
    for o in list {
        let names = strings(&o["names"]);
        let mut tables: Vec<Table> = names
            .iter()
            .enumerate()
            .map(|(i, n)| table(&format!("id{i}"), n))
            .collect();
        order_tables(&mut tables, centelha_engine::collate::compare);
        let got: Vec<&str> = tables.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(got, strings(&o["out"]), "{names:?}");
    }
}

#[test]
fn the_order_has_capital_accent_and_number_and_is_stable() {
    // maiúscula depois da minúscula, acento depois da letra pura, número antes de letra, e "10" antes de "2"
    // (o `localeCompare` da fonte não é numérico)
    let mut t = vec![
        table("1", "Zeta"),
        table("2", "mesa 2"),
        table("3", "Álamo"),
        table("4", "alamo"),
        table("5", "mesa 10"),
        table("6", "Mesa 2"),
        table("7", "1"),
    ];
    order_tables(&mut t, centelha_engine::collate::compare);
    let names: Vec<&str> = t.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(
        names,
        ["1", "alamo", "Álamo", "mesa 10", "mesa 2", "Mesa 2", "Zeta"]
    );
    // nomes iguais mantêm a ordem em que vieram
    let mut same = vec![table("b", "Mesa"), table("a", "Mesa")];
    order_tables(&mut same, centelha_engine::collate::compare);
    assert_eq!(same[0].id, "b");
}

#[test]
fn the_tables_without_the_embedded_table_are_dropped() {
    let members: Vec<TableMember> = serde_json::from_value(json!([
        { "papel": "mestre", "mesa": { "id": "a", "nome": "A" } },
        { "papel": "mestre", "mesa": null },
        { "papel": "mestre" },
        { "papel": "mestre", "mesa": { "id": "b", "nome": "B" } },
    ]))
    .unwrap();
    let ids: Vec<String> = game_master_tables(members)
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(ids, ["a", "b"]);
    // a linha que a leitura de "já tem" devolve
    let rows: Vec<TableCreature> = serde_json::from_value(json!([{ "mesa_id": "a" }])).unwrap();
    assert_eq!(rows[0].table_id, "a");
}
