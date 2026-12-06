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
    Bucket, Client, Config, Error, FileUpload, Request, Response, Session, StorageError,
    StorageErrorKind, public_url, public_url_unchecked, remove_request, signed_url_request,
    signed_urls_request, upload_request, validate_path,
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

/// O pedido que o `storage-js` montaria, pela função crua (sem conferir nada).
fn raw_request(config: &Config, session: &Session, c: &Value) -> Option<Request> {
    let bucket = c["bucket"].as_str().unwrap();
    let strs = |k: &str| -> Vec<String> {
        c[k].as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap().to_owned())
            .collect()
    };
    match c["op"].as_str().unwrap() {
        "signedUrl" => Some(signed_url_request(
            config,
            session,
            bucket,
            c["path"].as_str().unwrap(),
            3600,
        )),
        "signedUrls" => {
            let owned = strs("paths");
            let paths: Vec<&str> = owned.iter().map(String::as_str).collect();
            Some(signed_urls_request(config, session, bucket, &paths, 3600))
        }
        "remove" => {
            let owned = strs("paths");
            let paths: Vec<&str> = owned.iter().map(String::as_str).collect();
            Some(remove_request(config, session, bucket, &paths))
        }
        "upload" => {
            let f = &c["file"];
            let bytes = unbase64(f["b64"].as_str().unwrap());
            let file = FileUpload {
                file_name: f["name"].as_str().unwrap_or(""),
                content_type: f["type"].as_str().unwrap(),
                bytes: &bytes,
            };
            Some(
                upload_request(
                    config,
                    session,
                    bucket,
                    c["path"].as_str().unwrap(),
                    &file,
                    c["upsert"].as_bool().unwrap_or(false),
                )
                .0,
            )
        }
        _ => None,
    }
}

/// Os caminhos do cenário.
fn paths_of(c: &Value) -> Vec<String> {
    if let Some(p) = c["path"].as_str() {
        return vec![p.to_owned()];
    }
    c["paths"]
        .as_array()
        .map(|a| a.iter().map(|p| p.as_str().unwrap().to_owned()).collect())
        .unwrap_or_default()
}

#[test]
fn the_storage_behaves_like_the_storage_js_of_the_site() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["counts"]["cases"].as_u64().unwrap());
    let config = Config::new(r["url"].as_str().unwrap(), r["anon"].as_str().unwrap());
    let session = Session::new(r["token"].as_str().unwrap());
    let mut diffs: Vec<String> = Vec::new();
    let (mut parity_requests, mut refused) = (0, 0);
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let opaque = c["opaqueMessage"].as_bool().unwrap_or(false);
        let bucket = c["bucket"].as_str().unwrap();
        let op = c["op"].as_str().unwrap();
        let out = &c["out"];
        let paths = paths_of(c);
        let paths_ok = paths.iter().all(|p| validate_path(p).is_ok());
        let bucket_enum = Bucket::from_name(bucket);
        // a URL pública não tem rede: a crua é a do `storage-js`; a conferida, a mesma quando passa
        if op == "publicUrl" {
            let path = c["path"].as_str().unwrap();
            let got = public_url_unchecked(&config, bucket, path);
            if json!(got) != out["result"]["data"]["publicUrl"] {
                diffs.push(format!("{name}: {got} contra {}", out["result"]["data"]));
            }
            match (bucket_enum, paths_ok) {
                (Some(b), true) => {
                    if public_url(&config, b, path).as_deref() != Ok(got.as_str()) {
                        diffs.push(format!("{name}: a URL pública conferida difere"));
                    }
                }
                (Some(b), false) => match public_url(&config, b, path) {
                    Err(e) if e.kind == StorageErrorKind::InvalidInput => refused += 1,
                    other => diffs.push(format!("{name}: devia recusar o caminho: {other:?}")),
                },
                (None, _) => {}
            }
            continue;
        }
        // o pedido que o `storage-js` monta: pela função crua, sempre
        let raw = raw_request(&config, &session, c).unwrap();
        parity_requests += 1;
        let got_req = request_json(&raw);
        let want_req = want_request(out);
        if got_req != want_req {
            diffs.push(format!("{name}: pedido {got_req} contra {want_req}"));
        }
        // o método do Client: com balde e caminhos bons faz o pedido e entende a resposta;
        // senão, recusa sem enviar nada
        let client = Client::new(
            config.clone(),
            Script {
                responses: RefCell::new(
                    c["responses"].as_array().unwrap().iter().cloned().collect(),
                ),
                requests: RefCell::new(Vec::new()),
            },
        );
        let Some(bucket_enum) = bucket_enum.filter(|_| paths_ok) else {
            // o balde que não existe nem entra no tipo; o caminho ruim o método recusa
            if let Some(b) = Bucket::from_name(bucket) {
                let res = run(&client, &session, op, b, c);
                match res {
                    Err(e) if e.kind == StorageErrorKind::InvalidInput => refused += 1,
                    other => diffs.push(format!("{name}: devia recusar o caminho: {other:?}")),
                }
                if !client.transport().requests.borrow().is_empty() {
                    diffs.push(format!("{name}: a recusa mandou um pedido"));
                }
            }
            continue;
        };
        let got = run(&client, &session, op, bucket_enum, c);
        let sent = client.transport().requests.borrow();
        if sent.len() != 1 {
            diffs.push(format!("{name}: {} pedidos", sent.len()));
            continue;
        }
        if request_json(&sent[0]) != want_req {
            diffs.push(format!("{name}: pedido do Client difere do da função crua"));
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
        // sem `signedURL` o `storage-js` escreve uma URL que não assina nada; o Rust recusa
        if op == "signedUrl" && want["error"].is_null() && !signed_url_is_a_string(c) {
            match &got {
                Err(e) if e.kind == StorageErrorKind::Unknown => {}
                other => diffs.push(format!("{name}: devia ser erro, deu {other:?}")),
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
                                // só texto vale como URL assinada (o `storage-js` escreve `<url>5` com um número)
                                let text = d.get("signedURL").is_none_or(Value::is_string);
                                json!({
                                    "path": d.get("path").cloned().unwrap_or(Value::Null),
                                    "signedUrl": if text { d["signedUrl"].clone() } else { Value::Null },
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
        "{} diferenças em {} cenários ({parity_requests} pedidos, {refused} recusas), as primeiras:\n{}",
        diffs.len(),
        cases.len(),
        diffs.iter().take(8).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(refused > 40, "{refused}");
}

/// A resposta do cenário traz uma `signedURL` que é texto não vazio?
fn signed_url_is_a_string(c: &Value) -> bool {
    c["responses"][0]["json"]["signedURL"]
        .as_str()
        .is_some_and(|s| !s.is_empty())
}

/// Roda a operação do cenário pelo método do `Client`, no formato da referência: `Ok(data)` ou o erro.
fn run(
    client: &Client<Script>,
    session: &Session,
    op: &str,
    bucket: Bucket,
    c: &Value,
) -> Result<Value, StorageError> {
    let paths_owned = paths_of(c);
    let paths: Vec<&str> = paths_owned.iter().map(String::as_str).collect();
    match op {
        "signedUrl" => block_on(client.create_signed_url(session, bucket, paths[0], 3600))
            .map(|u| json!({"signedUrl": u})),
        "signedUrls" => {
            block_on(client.create_signed_urls(session, bucket, &paths, 3600)).map(|v| {
                Value::Array(
                v.iter()
                    .map(|s| json!({"path": s.path, "signedUrl": s.signed_url, "error": s.error}))
                    .collect(),
            )
            })
        }
        "remove" => block_on(client.remove_files(session, bucket, &paths)),
        "upload" => {
            let f = &c["file"];
            let bytes = unbase64(f["b64"].as_str().unwrap());
            let file = FileUpload {
                file_name: f["name"].as_str().unwrap_or(""),
                content_type: f["type"].as_str().unwrap(),
                bytes: &bytes,
            };
            block_on(client.upload_file(
                session,
                bucket,
                paths[0],
                &file,
                c["upsert"].as_bool().unwrap_or(false),
            ))
            .map(|u| json!({"path": u.path, "id": u.id, "fullPath": u.full_path}))
        }
        other => panic!("operação {other}"),
    }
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
    let (req, clean) = upload_request(&config, &session, "mesa", "/a//b.png", &file, false);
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

fn fresh_client() -> (Client<Script>, Session) {
    (
        Client::new(
            Config::new("https://abcd.exemplo.invalid", "anon-de-teste"),
            Script {
                responses: RefCell::new(VecDeque::new()),
                requests: RefCell::new(Vec::new()),
            },
        ),
        Session::new("token-de-teste"),
    )
}

#[test]
fn every_method_refuses_a_path_that_escapes_the_bucket_without_sending_anything() {
    let bad = [
        "",
        "/a/b.png",
        "a//b.png",
        "a/b/",
        "../b.png",
        "a/../b.png",
        "a/./b.png",
        "a/..",
        "a/%2e%2e/b.png",
        "a/%2E/b.png",
        "a/.%2e/b.png",
        "a/%2e./b.png",
        "a\\b.png",
        "a/b\nc.png",
        "a/b\rc.png",
        "a/b\u{1}c.png",
        "a/b\u{7f}c.png",
        "a/b#c.png",
        "a/b?c.png",
        "a%2fb.png",
        "a%5Cb.png",
    ];
    let file = FileUpload {
        file_name: "a.png",
        content_type: "image/png",
        bytes: b"x",
    };
    for bucket in [Bucket::Characters, Bucket::Table, Bucket::Items] {
        for path in bad {
            let (c, s) = fresh_client();
            let results = [
                block_on(c.create_signed_url(&s, bucket, path, 3600)).map(|_| ()),
                block_on(c.create_signed_urls(&s, bucket, &["ok/a.png", path], 3600)).map(|_| ()),
                block_on(c.upload_file(&s, bucket, path, &file, true)).map(|_| ()),
                block_on(c.remove_files(&s, bucket, &[path])).map(|_| ()),
                public_url(c.config(), bucket, path).map(|_| ()),
            ];
            for (i, res) in results.iter().enumerate() {
                let e = res.as_ref().unwrap_err();
                assert_eq!(
                    e.kind,
                    StorageErrorKind::InvalidInput,
                    "{bucket:?} {path:?} método {i}"
                );
                assert!(e.status.is_none());
            }
            assert!(
                c.transport().requests.borrow().is_empty(),
                "{bucket:?} {path:?}: a recusa mandou um pedido"
            );
        }
    }
}

#[test]
fn a_good_path_passes_and_the_file_type_cannot_open_another_header() {
    for ok in [
        "a/b.png",
        "00000000-0000-4000-8000-000000000031/retrato-1.webp",
        "a b/ç ã 😀.png",
        "a/b%20c.png",
        "a/..b/c...png",
        "x",
    ] {
        assert!(validate_path(ok).is_ok(), "{ok:?}");
    }
    let (c, s) = fresh_client();
    for kind in [
        "image/png\r\nX-Evil: 1",
        "image/png\n",
        "image/png\u{0}",
        "a\tb",
    ] {
        let file = FileUpload {
            file_name: "a.png",
            content_type: kind,
            bytes: b"x",
        };
        let e = block_on(c.upload_file(&s, Bucket::Table, "a/b.png", &file, false)).unwrap_err();
        assert_eq!(e.kind, StorageErrorKind::InvalidInput, "{kind:?}");
    }
    assert!(c.transport().requests.borrow().is_empty());
    assert_eq!(Bucket::from_name("personagens"), Some(Bucket::Characters));
    assert_eq!(Bucket::from_name("mesa"), Some(Bucket::Table));
    assert_eq!(Bucket::from_name("itens"), Some(Bucket::Items));
    assert_eq!(Bucket::from_name("meu balde"), None);
    assert_eq!(Bucket::from_name("../mesa"), None);
}

#[test]
fn the_signed_urls_never_show_in_debug() {
    let s = centelha_supabase::SignedUrl {
        path: Some("a".into()),
        signed_url: Some("https://abcd.exemplo.invalid/x?token=segredo-do-token".into()),
        error: None,
    };
    let shown = format!("{s:?}");
    assert!(
        !shown.contains("segredo-do-token") && !shown.contains("https://"),
        "{shown}"
    );
    assert!(shown.contains("<oculta>"), "{shown}");
}
