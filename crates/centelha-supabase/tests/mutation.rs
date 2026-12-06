//! As escritas do PostgREST contra o `postgrest-js` do site atual
//! (tests/parity/postgrest-write.json, de tools/parity/postgrest-write.mjs):
//! o método, a URL (a consulta na ordem das chamadas), os cabeçalhos e o corpo de
//! cada `insert`, `upsert`, `update` e `delete`, e o que cada resposta vira
//! (`data`, `count`, `status`, `error`). Sem rede.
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
    Client, Config, Count, Error, Mutation, Request, Response, Session, Transport, UpsertOptions,
    js_json,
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
        let r = self.responses.borrow_mut().pop_front().unwrap_or_else(
            || json!({"status": 599, "json": {"message": "pedido que o cenário não esperava"}}),
        );
        if !r["network"].is_null() {
            return Err(Error::Transport("Failed to fetch".into()));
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
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/postgrest-write.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// O valor de um filtro como o JavaScript o escreve em `${valor}`.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => js_json(other),
    }
}

/// A escrita que o cenário descreve, com as chamadas na ordem dele.
fn build(sc: &Value) -> Mutation {
    let options = &sc["options"];
    if let Some(name) = sc["rpc"].as_str() {
        let mut m = Mutation::rpc(name, sc.get("args").cloned());
        for step in sc["chain"].as_array().into_iter().flatten() {
            let step = step.as_array().unwrap();
            m = match step[0].as_str().unwrap() {
                "select" => m.select(step.get(1).and_then(Value::as_str).unwrap_or("*")),
                other => panic!("método {other}"),
            };
        }
        return m;
    }
    let table = sc["table"].as_str().unwrap();
    let mut m = match sc["verb"].as_str().unwrap() {
        "insert" => Mutation::insert(table, sc["values"].clone()),
        "upsert" => Mutation::upsert(
            table,
            sc["values"].clone(),
            UpsertOptions {
                on_conflict: options["onConflict"].as_str(),
                ignore_duplicates: options["ignoreDuplicates"] == true,
            },
        ),
        "update" => Mutation::update(table, sc["values"].clone()),
        "delete" => Mutation::delete(table),
        other => panic!("verbo {other}"),
    };
    if let Some(c) = options["count"].as_str() {
        m = m.count(match c {
            "exact" => Count::Exact,
            "planned" => Count::Planned,
            "estimated" => Count::Estimated,
            other => panic!("count {other}"),
        });
    }
    if options["defaultToNull"] == false {
        m = m.missing_default();
    }
    for step in sc["chain"].as_array().into_iter().flatten() {
        let step = step.as_array().unwrap();
        m = match step[0].as_str().unwrap() {
            "eq" => m.eq(step[1].as_str().unwrap(), text(&step[2])),
            "neq" => m.neq(step[1].as_str().unwrap(), text(&step[2])),
            "in" => m.is_in(
                step[1].as_str().unwrap(),
                step[2].as_array().unwrap().iter().map(text),
            ),
            "select" => m.select(step.get(1).and_then(Value::as_str).unwrap_or("*")),
            "single" => m.single(),
            "maybeSingle" => m.maybe_single(),
            other => panic!("método {other}"),
        };
    }
    m
}

fn request_json(r: &Request) -> Value {
    let mut headers: Vec<(String, String)> = r
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .collect();
    headers.sort();
    json!({
        "method": r.method.as_str(),
        "url": r.url,
        "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": r.body,
    })
}

#[test]
fn the_writes_behave_like_the_postgrest_js_of_the_site() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let session = Session::new(r["token"].as_str().unwrap());
    let mut diffs: Vec<String> = Vec::new();
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let script = Script {
            responses: RefCell::new(c["responses"].as_array().unwrap().iter().cloned().collect()),
            requests: RefCell::new(Vec::new()),
        };
        let client = Client::new(
            Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap()),
            script,
        );
        let m = build(c);
        let got = block_on(client.write(&session, &m));
        let got_result = match got {
            Ok(w) => json!({
                "data": w.data, "count": w.count, "status": w.status, "error": null,
            }),
            Err(Error::Http {
                status,
                code,
                message,
            }) => json!({
                "data": null, "count": null, "status": status,
                "error": {"transport": false, "message": message, "code": code},
            }),
            Err(Error::Transport(_)) => json!({
                "data": null, "count": null, "status": 0,
                "error": {"transport": true, "message": "", "code": null},
            }),
            Err(other) => panic!("{name}: {other}"),
        };
        let sent = client.transport().requests.borrow();
        let want = &c["out"];
        if sent.len() != 1 {
            diffs.push(format!("{name}: {} pedidos", sent.len()));
            continue;
        }
        let got_req = request_json(&sent[0]);
        if got_req != want["request"] {
            diffs.push(format!(
                "{name}: pedido {got_req} contra {}",
                want["request"]
            ));
        }
        if got_result != want["result"] {
            diffs.push(format!(
                "{name}: resultado {got_result} contra {}",
                want["result"]
            ));
        }
    }
    assert!(
        diffs.is_empty(),
        "{} diferenças em {} cenários, as primeiras:\n{}",
        diffs.len(),
        cases.len(),
        diffs.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn the_request_never_shows_the_token_or_the_body() {
    let m = Mutation::update("personagens", json!({"nome": "segredo-do-corpo"})).eq("id", "1");
    let req = m.request(
        &Config::new("https://abcd.exemplo.invalid", "chave-anon-secreta"),
        &Session::new("token-secreto"),
    );
    let shown = format!("{req:?}");
    assert!(
        !shown.contains("token-secreto")
            && !shown.contains("chave-anon-secreta")
            && !shown.contains("segredo-do-corpo"),
        "{shown}"
    );
}

#[test]
fn the_default_of_the_database_only_matters_for_inserts_and_upserts() {
    let cfg = Config::new("https://abcd.exemplo.invalid", "anon");
    let s = Session::new("token");
    let upd = Mutation::update("t", json!({"a": 1}))
        .missing_default()
        .eq("id", "1")
        .request(&cfg, &s);
    assert_eq!(upd.header("Prefer"), None);
    let del = Mutation::delete("t").missing_default().request(&cfg, &s);
    assert_eq!(del.header("Prefer"), None);
    let ins = Mutation::insert("t", json!({"a": 1}))
        .missing_default()
        .request(&cfg, &s);
    assert_eq!(ins.header("Prefer"), Some("missing=default"));
}

#[test]
fn the_xp_box_reads_like_the_site() {
    let r = reference();
    let list = r["xpInput"].as_array().unwrap();
    assert_eq!(list.len() as u64, r["counts"]["xpInput"].as_u64().unwrap());
    for c in list {
        let text = c["text"].as_str().unwrap();
        let got = centelha_supabase::xp_from_input(text);
        match &c["out"] {
            Value::String(s) => assert_eq!(s, "Infinity", "{text:?}"),
            v => assert_eq!(got.to_bits(), v.as_f64().unwrap().to_bits(), "{text:?}"),
        }
        if c["out"].is_string() {
            assert_eq!(got, f64::INFINITY, "{text:?}");
        }
    }
}
