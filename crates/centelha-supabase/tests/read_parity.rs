//! As leituras do PostgREST contra o `postgrest-js` do site atual
//! (tests/parity/postgrest-read.json, de tools/parity/postgrest-read.mjs): o
//! método, a URL (as colunas, os filtros, a ordem e o limite), os cabeçalhos
//! (`Accept` só no `single`) e o corpo de cada leitura e de cada função. Sem rede.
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
    Attachment, Character, CharacterXp, Client, Clock, Config, Direction, Error, Migration,
    PlaySession, Profile, Relation, Request, Response, Select, Session, Table, TableCreature,
    TableMember, TableNote, Transport,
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

/// Responde sempre uma lista vazia (e `*/0` no `Content-Range`): o que importa é o pedido.
struct Empty {
    requests: RefCell<Vec<Request>>,
}

impl Transport for Empty {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.requests.borrow_mut().push(request);
        Ok(Response {
            status: 200,
            headers: vec![("content-range".into(), "*/0".into())],
            body: "[]".into(),
        })
    }
}

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/postgrest-read.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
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

/// Monta a leitura do cenário para a relação `R` e a manda; o pedido fica no transporte.
fn run<R: Relation>(sc: &Value, client: &Client<Empty>, session: &Session) {
    let mut q = Select::<R>::new();
    if let Some(c) = sc["columns"].as_str() {
        q = q.columns(c);
    }
    let (mut single, mut maybe) = (false, false);
    for step in sc["chain"].as_array().into_iter().flatten() {
        let step = step.as_array().unwrap();
        q = match step[0].as_str().unwrap() {
            "eq" => q.eq(step[1].as_str().unwrap(), text(&step[2])),
            "neq" => q.neq(step[1].as_str().unwrap(), text(&step[2])),
            "in" => q.is_in(
                step[1].as_str().unwrap(),
                step[2].as_array().unwrap().iter().map(text),
            ),
            "order" => {
                let desc = step.get(2).is_some_and(|o| o["ascending"] == false);
                q.order(
                    step[1].as_str().unwrap(),
                    if desc {
                        Direction::Descending
                    } else {
                        Direction::Ascending
                    },
                )
            }
            "limit" => q.limit(step[1].as_u64().unwrap()),
            "single" => {
                single = true;
                q
            }
            "maybeSingle" => {
                maybe = true;
                q
            }
            other => panic!("método {other}"),
        };
    }
    if sc["options"]["head"] == true {
        let _ = block_on(client.count(session, &q));
    } else if single {
        let _ = block_on(client.single(session, &q));
    } else if maybe {
        let _ = block_on(client.maybe_single(session, &q));
    } else {
        let _ = block_on(client.select(session, &q));
    }
}

#[test]
fn the_reads_behave_like_the_postgrest_js_of_the_site() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let session = Session::new(r["token"].as_str().unwrap());
    let mut diffs: Vec<String> = Vec::new();
    let mut rpcs = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let client = Client::new(
            Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap()),
            Empty {
                requests: RefCell::new(Vec::new()),
            },
        );
        if let Some(f) = c["rpc"].as_str() {
            rpcs += 1;
            match f {
                "eh_admin" => {
                    let _ = block_on(client.is_admin(Some(&session)));
                }
                "grupo_visivel" => {
                    let id = c["args"]["p_mesa"].as_str().unwrap();
                    let _ = block_on(client.visible_party(&session, id));
                }
                other => panic!("função {other}"),
            }
        } else {
            match c["table"].as_str().unwrap() {
                "profiles" => run::<Profile>(c, &client, &session),
                "mesas" => run::<Table>(c, &client, &session),
                "mesa_membros" => run::<TableMember>(c, &client, &session),
                "personagens" => run::<Character>(c, &client, &session),
                "migracoes" => run::<Migration>(c, &client, &session),
                "personagem_xp" => run::<CharacterXp>(c, &client, &session),
                "arquivos" => run::<Attachment>(c, &client, &session),
                "mesa_relogios" => run::<Clock>(c, &client, &session),
                "mesa_sessoes" => run::<PlaySession>(c, &client, &session),
                "mesa_notas" => run::<TableNote>(c, &client, &session),
                "mesa_criaturas" => run::<TableCreature>(c, &client, &session),
                other => panic!("tabela {other}"),
            }
        }
        let sent = client.transport().requests.borrow();
        if sent.len() != 1 {
            diffs.push(format!("{name}: {} pedidos", sent.len()));
            continue;
        }
        let got = request_json(&sent[0]);
        if got != c["out"]["request"] {
            diffs.push(format!("{name}: {got} contra {}", c["out"]["request"]));
        }
    }
    assert!(
        diffs.is_empty(),
        "{} diferenças em {} cenários, as primeiras:\n{}",
        diffs.len(),
        cases.len(),
        diffs.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
    assert_eq!(rpcs, 2);
}
