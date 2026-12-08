//! A repetição da leitura contra o `postgrest-js` do site atual (tests/parity/read-retry.json, de
//! tools/parity/read-retry.mjs): quais falhas repetem, quantas vezes, com que espera e com que cabeçalho; e
//! que a escrita e as funções nunca repetem. O relógio é do teste (o `sleep` do transporte só anota), então
//! nada espera de verdade.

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
    Client, Config, Error, Mutation, Request, Response, Select, Session, Table, TableCreature,
    Transport,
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
    replies: RefCell<VecDeque<(Value, Option<String>)>>,
    requests: RefCell<Vec<Request>>,
    sleeps: RefCell<Vec<f64>>,
}

impl Transport for Script {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.requests.borrow_mut().push(request);
        // como o gerador: o pedido que o cenário não esperava volta 599
        let (r, retry_after) = self.replies.borrow_mut().pop_front().unwrap_or_else(|| {
            (json!({ "status": 599, "json": { "message": "pedido que o cenário não esperava" } }), None)
        });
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
            // o `Retry-After` como a resposta o entregou ao `postgrest-js` (o transporte dá o mesmo ao Rust)
            headers: retry_after
                .map(|v| vec![("retry-after".to_owned(), v)])
                .unwrap_or_default(),
            body,
        })
    }

    async fn sleep(&self, ms: f64) {
        self.sleeps.borrow_mut().push(ms);
    }
}

fn reference() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/read-retry.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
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
    })
}

/// O que a chamada deu: `None` se deu certo (ou só não leu o corpo como a relação), o erro do envio ou do servidor.
fn outcome(r: Result<(), Error>) -> Option<Error> {
    match r {
        Ok(()) | Err(Error::Decode(_)) => None,
        Err(e) => Some(e),
    }
}

#[test]
fn the_reads_repeat_like_the_postgrest_js_of_the_site_and_nothing_else_does() {
    let r = reference();
    let session = Session::new(r["token"].as_str().unwrap());
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    assert!(cases.len() >= 150, "só {} cenários", cases.len());
    let mut repeated = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let seen = c["out"]["retryAfter"].as_array().unwrap();
        let replies = c["replies"]
            .as_array()
            .unwrap()
            .iter()
            .cloned()
            .zip(seen.iter().map(|v| v.as_str().map(str::to_owned)))
            .collect::<VecDeque<_>>();
        let client = Client::new(
            Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap()),
            Script {
                replies: RefCell::new(replies),
                requests: RefCell::new(Vec::new()),
                sleeps: RefCell::new(Vec::new()),
            },
        );
        let got = match c["call"]["kind"].as_str().unwrap() {
            "select" => {
                let q = Select::<TableCreature>::new()
                    .columns("mesa_id")
                    .eq("monstro_id", "goblin");
                block_on(client.select(&session, &q)).map(drop)
            }
            "single" => {
                let q = Select::<Table>::new().columns("id, nome").eq("id", "m1");
                block_on(client.single(&session, &q)).map(drop)
            }
            "maybe" => {
                let q = Select::<Table>::new().columns("id, nome").eq("id", "m1");
                block_on(client.maybe_single(&session, &q)).map(drop)
            }
            "count" => {
                let q = Select::<TableCreature>::new()
                    .columns("*")
                    .eq("mesa_id", "m1");
                block_on(client.count(&session, &q)).map(drop)
            }
            kind => {
                let m = match kind {
                    "insert" => Mutation::insert(
                        "mesa_criaturas",
                        json!({ "mesa_id": "m1", "monstro_id": "goblin" }),
                    ),
                    "insert-list" => Mutation::insert(
                        "mesa_criaturas",
                        json!([{ "mesa_id": "m1", "monstro_id": "goblin" }]),
                    ),
                    "update" => Mutation::update("mesas", json!({ "nome": "x" })).eq("id", "m1"),
                    "delete" => Mutation::delete("mesa_criaturas").eq("monstro_id", "goblin"),
                    "rpc" => Mutation::rpc("regenerar_codigo", Some(json!({ "p_mesa": "m1" }))),
                    other => panic!("{name}: tipo {other}"),
                };
                block_on(client.write(&session, &m)).map(drop)
            }
        };
        // os pedidos, com o `x-retry-count` da repetição
        let want_requests = c["out"]["requests"].as_array().unwrap();
        let sent = client.transport().requests.borrow();
        assert_eq!(sent.len(), want_requests.len(), "{name}: quantos pedidos");
        for (i, (s, w)) in sent.iter().zip(want_requests).enumerate() {
            let mut have = request_json(s);
            // o `postgrest-js` não manda corpo na leitura e as escritas aqui só conferem o resto: o corpo e o
            // `content-type` não entram na referência da repetição
            let headers: Vec<Value> = have["headers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|h| h[0] != "content-type" && h[0] != "prefer")
                .cloned()
                .collect();
            let want_headers: Vec<Value> = w["headers"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|h| h[0] != "content-type" && h[0] != "prefer")
                .cloned()
                .collect();
            have["headers"] = Value::Array(headers);
            assert_eq!(have["method"], w["method"], "{name}: pedido {i}");
            assert_eq!(have["url"], w["url"], "{name}: pedido {i}");
            assert_eq!(
                have["headers"],
                Value::Array(want_headers),
                "{name}: pedido {i}"
            );
        }
        // as esperas, em milissegundos
        let want_sleeps: Vec<f64> = c["out"]["delays"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(
            *client.transport().sleeps.borrow(),
            want_sleeps,
            "{name}: esperas"
        );
        if !want_sleeps.is_empty() {
            repeated += 1;
        }
        // o resultado final
        let want = &c["out"]["result"];
        match (outcome(got), &want["error"]) {
            (None, Value::Null) => {}
            (Some(Error::Transport { .. }), e) if e["transport"] == json!(true) => {}
            (
                Some(Error::Http {
                    status,
                    code,
                    message,
                }),
                e,
            ) if e["transport"] == json!(false) => {
                assert_eq!(
                    u64::from(status),
                    want["status"].as_u64().unwrap(),
                    "{name}"
                );
                assert_eq!(message, e["message"].as_str().unwrap(), "{name}");
                assert_eq!(code.as_deref(), e["code"].as_str(), "{name}");
            }
            (got, want) => panic!("{name}: o Rust deu {got:?}, o postgrest-js deu {want}"),
        }
    }
    assert!(repeated >= 60, "só {repeated} cenários repetiram");
}

#[test]
fn the_public_read_repeats_the_same_way() {
    use centelha_supabase::Migration;
    let script = Script {
        replies: RefCell::new(
            [
                (
                    json!({ "status": 503, "json": { "message": "x" } }),
                    Some("2".to_owned()),
                ),
                (json!({ "network": true }), None),
                (json!({ "status": 200, "json": [] }), None),
            ]
            .into(),
        ),
        requests: RefCell::new(Vec::new()),
        sleeps: RefCell::new(Vec::new()),
    };
    let client = Client::new(Config::new("https://abcd.exemplo.invalid", "anon"), script);
    let rows = block_on(client.select_public(&Select::<Migration>::new())).unwrap();
    assert!(rows.is_empty());
    assert_eq!(*client.transport().sleeps.borrow(), [2000.0, 2000.0]);
    let counts: Vec<Option<String>> = client
        .transport()
        .requests
        .borrow()
        .iter()
        .map(|r| r.header("x-retry-count").map(str::to_owned))
        .collect();
    assert_eq!(counts, [None, Some("1".into()), Some("2".into())]);
}

/// O `ReqwestTransport` de verdade, com a espera anotada em vez de feita.
struct RealNoWait {
    inner: centelha_supabase::ReqwestTransport,
    sleeps: RefCell<Vec<f64>>,
}

impl Transport for RealNoWait {
    async fn send(&self, request: Request) -> Result<Response, Error> {
        self.inner.send(request).await
    }

    async fn sleep(&self, ms: f64) {
        self.sleeps.borrow_mut().push(ms);
    }
}

/// Falha ao ler o corpo da resposta também repete (o `postgrest-js` não repete: lá a falha acontece
/// fora do laço, no `processResponse`; aqui ela é falha de rede do mesmo jeito e a leitura não muda
/// nada no banco). Um servidor de verdade: a primeira conexão promete 100 bytes, manda 1 e fecha, a
/// segunda responde inteira.
#[tokio::test]
async fn a_failure_reading_the_body_repeats_like_a_network_failure() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let mut connections = 0u32;
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            connections += 1;
            let mut buf = [0u8; 4096];
            let mut seen = Vec::new();
            while !seen.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = socket.read(&mut buf).await.unwrap();
                if n == 0 {
                    break;
                }
                seen.extend_from_slice(&buf[..n]);
            }
            if connections == 1 {
                // cabeçalho inteiro, corpo cortado: o `text()` do transporte falha
                let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 100\r\n\r\n[";
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.shutdown().await.unwrap();
            } else {
                let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n[]";
                socket.write_all(head.as_bytes()).await.unwrap();
                socket.shutdown().await.unwrap();
                return connections;
            }
        }
    });

    let transport = RealNoWait {
        inner: centelha_supabase::ReqwestTransport::new(),
        sleeps: RefCell::new(Vec::new()),
    };
    let client = Client::new(
        Config::new(format!("http://127.0.0.1:{port}"), "anon"),
        transport,
    );
    let rows = client
        .select_public(&Select::<centelha_supabase::Migration>::new())
        .await
        .unwrap();
    assert!(rows.is_empty());
    assert_eq!(
        server.await.unwrap(),
        2,
        "duas conexões: a que falhou no corpo e a que deu certo"
    );
    assert_eq!(*client.transport().sleeps.borrow(), [1000.0]);
}
