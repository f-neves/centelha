//! O Storage contra o `storage-js` do site atual (tests/parity/storage.json, de
//! tools/parity/storage.mjs): o método, a URL (como o `fetch` a manda), os
//! cabeçalhos e o corpo de cada operação (no envio, os bytes do
//! `multipart/form-data`, com a fronteira trocada por `BOUNDARY`), e o que cada
//! resposta vira. Sem rede.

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
    Client, Config, Error, FileUpload, Request, Response, Session, StorageError, public_url,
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

impl centelha_supabase::Transport for Script {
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
        Ok(Response {
            status: r["status"].as_u64().unwrap() as u16,
            headers: Vec::new(),
            body,
        })
    }
}

fn reference() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/storage.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// O texto de 8 bits como o gerador o escreve (`latin1`), para trocar a fronteira sem perder bytes.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn from_latin1(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64(bytes: &[u8]) -> String {
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(char::from(B64[(n >> 18) as usize & 63]));
        out.push(char::from(B64[(n >> 12) as usize & 63]));
        out.push(if chunk.len() > 1 {
            char::from(B64[(n >> 6) as usize & 63])
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            char::from(B64[n as usize & 63])
        } else {
            '='
        });
    }
    out
}

fn unbase64(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in s.bytes().filter(|&c| c != b'=') {
        let v = B64.iter().position(|&x| x == c).unwrap() as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// O pedido como a referência o guarda (menos o `x-client-info`, que é do `storage-js`).
fn request_json(r: &Request) -> Value {
    let mut headers: Vec<(String, String)> = r
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .collect();
    headers.sort();
    let mut v = json!({"method": r.method.as_str(), "wire": r.url});
    if let Some(bytes) = &r.bytes {
        // o envio: o Content-Type leva a fronteira, e o corpo é o multipart
        let ct = headers
            .iter()
            .position(|(k, _)| k == "content-type")
            .map(|i| headers.remove(i).1)
            .unwrap();
        let boundary = ct.strip_prefix("multipart/form-data; boundary=").unwrap();
        let body = latin1(bytes).replace(boundary, "BOUNDARY");
        v["multipart"] = json!(base64(&from_latin1(&body)));
    } else {
        v["body"] = json!(r.body);
    }
    v["headers"] = json!(
        headers
            .iter()
            .map(|(k, v)| json!([k, v]))
            .collect::<Vec<_>>()
    );
    v
}

fn want_request(out: &Value) -> Value {
    let rq = &out["request"];
    let mut v = json!({"method": rq["method"], "wire": rq["wire"], "headers": rq["headers"]});
    if rq.get("multipart").is_some() {
        v["multipart"] = rq["multipart"].clone();
        // o `fetch` do navegador põe o Content-Type do multipart; o gerador não o vê
        let mut hs: Vec<Value> = rq["headers"].as_array().unwrap().clone();
        hs.retain(|h| h[0] != "content-type");
        v["headers"] = Value::Array(hs);
    } else {
        v["body"] = rq["body"].clone();
    }
    v
}

fn error_json(e: &StorageError, opaque: bool) -> Value {
    json!({
        "name": e.kind.name(),
        "message": if opaque { Value::Null } else { Value::String(e.message.clone()) },
        "status": e.status,
        "statusCode": e.status_code,
        "code": e.code,
    })
}

#[test]
fn the_storage_behaves_like_the_storage_js_of_the_site() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let config = Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap());
    let session = Session::new(r["token"].as_str().unwrap());
    let mut diffs: Vec<String> = Vec::new();
    let mut requests_checked = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let opaque = c["opaqueMessage"].as_bool().unwrap_or(false);
        let bucket = c["bucket"].as_str().unwrap();
        let op = c["op"].as_str().unwrap();
        let out = &c["out"];
        // a URL pública não tem rede
        if op == "publicUrl" {
            let got = public_url(&config, bucket, c["path"].as_str().unwrap());
            if json!(got) != out["result"]["data"]["publicUrl"] {
                diffs.push(format!("{name}: {got} contra {}", out["result"]["data"]));
            }
            continue;
        }
        let client = Client::new(
            config.clone(),
            Script {
                responses: RefCell::new(
                    c["responses"].as_array().unwrap().iter().cloned().collect(),
                ),
                requests: RefCell::new(Vec::new()),
            },
        );
        // o resultado, no formato da referência: Ok(data) ou Err(erro)
        let got: Result<Value, StorageError> = match op {
            "signedUrl" => block_on(client.create_signed_url(
                &session,
                bucket,
                c["path"].as_str().unwrap(),
                3600,
            ))
            .map(|u| json!({"signedUrl": u})),
            "signedUrls" => {
                let paths: Vec<&str> = c["paths"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.as_str().unwrap())
                    .collect();
                block_on(client.create_signed_urls(&session, bucket, &paths, 3600)).map(|v| {
                    Value::Array(
                        v.iter()
                            .map(|s| {
                                json!({"path": s.path, "signedUrl": s.signed_url, "error": s.error})
                            })
                            .collect(),
                    )
                })
            }
            "remove" => {
                let paths: Vec<&str> = c["paths"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| p.as_str().unwrap())
                    .collect();
                block_on(client.remove_files(&session, bucket, &paths))
            }
            "upload" => {
                let f = &c["file"];
                let bytes = unbase64(f["b64"].as_str().unwrap());
                let file = FileUpload {
                    file_name: f["name"].as_str().unwrap_or(""),
                    content_type: f["type"].as_str().unwrap(),
                    bytes: &bytes,
                };
                block_on(client.upload_file(
                    &session,
                    bucket,
                    c["path"].as_str().unwrap(),
                    &file,
                    c["upsert"].as_bool().unwrap_or(false),
                ))
                .map(|u| json!({"path": u.path, "id": u.id, "fullPath": u.full_path}))
            }
            other => panic!("{name}: operação {other}"),
        };
        // o pedido
        let sent = client.transport().requests.borrow();
        if sent.len() != 1 {
            diffs.push(format!("{name}: {} pedidos", sent.len()));
            continue;
        }
        requests_checked += 1;
        let got_req = request_json(&sent[0]);
        let want_req = want_request(out);
        if got_req != want_req {
            diffs.push(format!("{name}: pedido {got_req} contra {want_req}"));
        }
        // o resultado
        let want = &out["result"];
        if want["threw"].is_string() {
            if got.is_ok() {
                diffs.push(format!(
                    "{name}: o storage-js lançou e o Rust devolveu {got:?}"
                ));
            }
            continue;
        }
        match (&got, want["error"].is_null()) {
            (Ok(data), true) => {
                // o `storage-js` põe, em cada item do lote, os campos do servidor além dos três
                let want_data = match (op, &want["data"]) {
                    ("signedUrls", Value::Array(items)) => Value::Array(
                        items
                            .iter()
                            .map(|d| {
                                json!({
                                    "path": d.get("path").cloned().unwrap_or(Value::Null),
                                    "signedUrl": d["signedUrl"],
                                    "error": d.get("error").cloned().unwrap_or(Value::Null),
                                })
                            })
                            .collect(),
                    ),
                    ("upload", d) => json!({
                        "path": d["path"],
                        "id": d.get("id").cloned().unwrap_or(Value::Null),
                        "fullPath": d.get("fullPath").cloned().unwrap_or(Value::Null),
                    }),
                    (_, d) => d.clone(),
                };
                if *data != want_data {
                    diffs.push(format!("{name}: dados {data} contra {want_data}"));
                }
            }
            (Err(e), false) => {
                let mut want_e = want["error"].clone();
                // o `statusCode` o Rust guarda em texto (o `storage-js` guarda o que o corpo trouxe)
                if let Some(n) = want_e["statusCode"].as_u64() {
                    want_e["statusCode"] = json!(n.to_string());
                }
                if opaque {
                    want_e["message"] = Value::Null;
                }
                let got_e = error_json(e, opaque);
                if got_e != want_e {
                    diffs.push(format!("{name}: erro {got_e} contra {want_e}"));
                }
            }
            _ => diffs.push(format!("{name}: {got:?} contra {want}")),
        }
    }
    assert!(
        diffs.is_empty(),
        "{} diferenças em {} cenários ({requests_checked} com pedido), as primeiras:\n{}",
        diffs.len(),
        cases.len(),
        diffs.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
}

#[test]
fn the_request_never_shows_the_token_nor_the_file() {
    let config = Config::new("https://abcd.exemplo.invalid", "chave-anon-secreta");
    let session = Session::new("token-secreto");
    let file = FileUpload {
        file_name: "segredo.png",
        content_type: "image/png",
        bytes: b"conteudo-do-arquivo",
    };
    let (req, clean) =
        centelha_supabase::upload_request(&config, &session, "mesa", "/a//b.png", &file, false);
    assert_eq!(clean, "a/b.png");
    let shown = format!("{req:?}");
    for secret in ["token-secreto", "chave-anon-secreta", "conteudo-do-arquivo"] {
        assert!(!shown.contains(secret), "{shown}");
    }
    assert!(shown.contains("bytes"), "{shown}");
    // o envio leva os bytes e nenhum corpo de texto; a fronteira não aparece no arquivo
    assert!(req.body.is_none() && req.bytes.is_some());
    assert!(
        req.header("Content-Type")
            .is_some_and(|c| c.starts_with("multipart/form-data; boundary="))
    );
}
