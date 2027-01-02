//! A imagem por baixo do mapa do Mestre (ADR 0023, parte 6), com o cliente de verdade e respostas de mentira.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{
    Bucket, Client, Config, Error, GuideError, GuideFault, GuideFile, Method, Request, Response,
    Session, Transport,
};
use serde_json::{Value, json};

const TABLE: &str = "60000000-0000-4000-8000-00000000000A";
const FILE: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";
const PATH: &str = "https://abc.supabase.co/storage/v1/object/mapas-guia/60000000-0000-4000-8000-00000000000a/0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d.webp";

#[derive(Default)]
struct Net {
    replies: RefCell<VecDeque<(u16, String)>>,
    asked: RefCell<Vec<Request>>,
}

impl Transport for &Net {
    async fn send(&self, r: Request) -> Result<Response, Error> {
        self.asked.borrow_mut().push(r);
        let (status, body) = self
            .replies
            .borrow_mut()
            .pop_front()
            .ok_or_else(|| Error::transport("Failed to fetch"))?;
        Ok(Response {
            status,
            headers: Vec::new(),
            body,
        })
    }
}

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

/// Com as respostas dadas; acabadas elas, a rede cai.
fn run<R>(
    replies: &[(u16, Value)],
    ask: impl AsyncFnOnce(&Client<&Net>, &Session) -> R,
) -> (R, Vec<Request>) {
    let net = Net::default();
    let all = replies.iter().map(|(s, v)| (*s, v.to_string()));
    net.replies.borrow_mut().extend(all);
    let client = Client::new(Config::new("https://abc.supabase.co", "anon"), &net);
    let got = block_on(ask(&client, &Session::new("tok")));
    drop(client);
    (got, net.asked.into_inner())
}

fn send(replies: &[(u16, Value)]) -> (Result<(), GuideError>, Vec<Request>) {
    run(replies, async |c, s| {
        c.send_guide(s, TABLE, FILE, b"RIFFwebp").await
    })
}

fn place() -> (u16, Value) {
    (200, json!({ "caminho": "x" }))
}

fn refusal(status: u16, code: &str, message: &str) -> (u16, Value) {
    (status, json!({ "code": code, "message": message }))
}

fn stored(status: u16, code: &str, message: &str) -> (u16, Value) {
    (
        status,
        json!({ "statusCode": code, "error": "x", "message": message }),
    )
}

#[test]
fn the_place_is_asked_before_the_file_goes() {
    let (out, asked) = send(&[place(), (200, json!({ "Key": "k" }))]);
    assert_eq!(out, Ok(()));
    assert_eq!(asked.len(), 2);
    assert!(asked[0].url.ends_with("/rest/v1/rpc/grid_reservar_guia"));
    let body: Value = serde_json::from_str(asked[0].body.as_ref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({ "p_mesa": TABLE, "p_arquivo": FILE, "p_bytes": 8 })
    );
    // o caminho todo em minúsculas, que é o que a política do banco aceita
    assert_eq!(
        (asked[1].method, asked[1].url.as_str()),
        (Method::Post, PATH)
    );
    assert_eq!(asked[1].header("x-upsert"), Some("false"));
    assert_eq!(asked[1].header("authorization"), Some("Bearer tok"));
    let sent = String::from_utf8(asked[1].bytes.clone().unwrap()).unwrap();
    assert!(
        sent.contains("filename=\"guia.webp\"\r\nContent-Type: image/webp\r\n\r\nRIFFwebp\r\n")
    );
    // não está na lista dos baldes que as outras telas conhecem
    assert_eq!(Bucket::from_name("mapas-guia"), None);
}

#[test]
fn the_refused_place_sends_nothing() {
    for (reply, fault, text) in [
        (
            refusal(404, "PGRST202", "Could not find the function"),
            GuideFault::NotYet,
            "ainda não estão ligadas",
        ),
        (
            refusal(500, "P0002", "mesa_inexistente"),
            GuideFault::Refused,
            "Só o Mestre",
        ),
        (
            refusal(413, "PT413", "guia_grande"),
            GuideFault::Refused,
            "3 MB",
        ),
        (
            refusal(413, "PT413", "guias_demais"),
            GuideFault::Refused,
            "20 imagens",
        ),
        (
            refusal(413, "PT413", "mesa_cheia"),
            GuideFault::Refused,
            "40 MB",
        ),
        (
            refusal(413, "PT413", "conta_cheia"),
            GuideFault::Refused,
            "100 MB",
        ),
        (
            refusal(409, "PT409", "id_recusado"),
            GuideFault::Refused,
            "id_recusado",
        ),
        (
            refusal(502, "", "Bad Gateway"),
            GuideFault::Unsure,
            "não respondeu",
        ),
    ] {
        let (out, asked) = send(std::slice::from_ref(&reply));
        let e = out.unwrap_err();
        assert_eq!(e.fault, fault, "{reply:?}");
        assert!(e.text.contains(text), "{}", e.text);
        assert_eq!(asked.len(), 1, "{reply:?}");
    }
    assert_eq!(send(&[]).0.unwrap_err().fault, GuideFault::Unsure);
}

#[test]
fn the_bucket_says_what_became_of_the_file() {
    // já está lá: a resposta de antes se perdeu
    for status in [400, 409] {
        let dup = stored(status, "409", "The resource already exists");
        assert_eq!(send(&[place(), dup]).0, Ok(()));
    }
    for (reply, fault) in [
        (stored(400, "404", "Bucket not found"), GuideFault::NotYet),
        (
            stored(403, "403", "new row violates row-level security policy"),
            GuideFault::Refused,
        ),
        (stored(413, "413", "too large"), GuideFault::Refused),
        (stored(503, "503", "x"), GuideFault::Unsure),
    ] {
        assert_eq!(send(&[place(), reply]).0.unwrap_err().fault, fault);
    }
    assert_eq!(send(&[place()]).0.unwrap_err().fault, GuideFault::Unsure);
}

#[test]
fn the_image_comes_with_the_session_and_no_signed_address() {
    let read =
        |replies: &[(u16, Value)]| run(replies, async |c, s| c.read_guide(s, TABLE, FILE).await);
    let (out, asked) = read(&[(200, json!("bytes"))]);
    assert_eq!(out.unwrap(), b"\"bytes\"");
    assert_eq!(asked.len(), 1);
    assert_eq!(
        (asked[0].method, asked[0].url.as_str()),
        (Method::Get, PATH)
    );
    assert_eq!(asked[0].header("authorization"), Some("Bearer tok"));
    for (reply, fault) in [
        (stored(400, "404", "Object not found"), GuideFault::Gone),
        (stored(400, "404", "Bucket not found"), GuideFault::NotYet),
        (stored(500, "500", "x"), GuideFault::Unsure),
    ] {
        assert_eq!(read(&[reply]).0.unwrap_err().fault, fault);
    }
    assert_eq!(read(&[]).0.unwrap_err().fault, GuideFault::Unsure);
    // o endereço não sai da pasta da mesa
    for table in ["../outra", "a/../b", "", "a#b"] {
        let (out, asked) = run(&[place()], async |c, s| c.read_guide(s, table, FILE).await);
        assert_eq!(out.unwrap_err().fault, GuideFault::Refused);
        let (sent, more) = run(&[place()], async |c, s| {
            c.send_guide(s, table, FILE, b"x").await
        });
        assert_eq!(sent.unwrap_err().fault, GuideFault::Refused);
        assert!(asked.is_empty() && more.is_empty());
    }
}

#[test]
fn the_list_has_only_the_images_of_the_table() {
    let list = |reply: (u16, Value)| run(&[reply], async |c, s| c.guides(s, TABLE).await);
    let (out, asked) = list((
        200,
        json!([
            { "name": format!("{FILE}.webp"), "id": "x", "created_at": "2027-01-01T10:00:00.000Z", "metadata": { "size": 2048 } },
            { "name": ".emptyFolderPlaceholder", "id": "y" },
            { "name": "abc.webp", "id": "z" },
            { "name": "pasta", "id": null, "created_at": null, "metadata": null },
            { "name": format!("{}.webp", FILE.to_uppercase()) },
            { "name": "\"><img>-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.webp" },
        ]),
    ));
    let one = GuideFile {
        file: FILE.to_owned(),
        created: "2027-01-01T10:00:00.000Z".to_owned(),
        size: 2048,
    };
    assert_eq!(out.unwrap(), [one]);
    assert_eq!(
        (asked[0].method, asked[0].url.as_str()),
        (
            Method::Post,
            "https://abc.supabase.co/storage/v1/object/list/mapas-guia"
        )
    );
    assert_eq!(asked[0].header("authorization"), Some("Bearer tok"));
    assert_eq!(asked[0].header("content-type"), Some("application/json"));
    let body: Value = serde_json::from_str(asked[0].body.as_ref().unwrap()).unwrap();
    assert_eq!(body["prefix"], "60000000-0000-4000-8000-00000000000a/");
    assert_eq!(body["limit"], 100);
    for (reply, fault) in [
        ((200, json!({})), GuideFault::Unsure),
        (stored(400, "404", "Bucket not found"), GuideFault::NotYet),
        (stored(500, "500", "x"), GuideFault::Unsure),
    ] {
        assert_eq!(list(reply).0.unwrap_err().fault, fault);
    }
}

/// O site novo entra no ar antes da migração: o balde que não existe também lista vazio, e isso não é "nenhuma imagem".
#[test]
fn the_empty_list_asks_if_the_images_are_on() {
    let list = |replies: &[(u16, Value)]| run(replies, async |c, s| c.guides(s, TABLE).await);
    let empty = || (200, json!([]));
    let (out, asked) = list(&[empty(), refusal(400, "22023", "guia_invalida")]);
    assert_eq!((out, asked.len()), (Ok(Vec::new()), 2));
    assert!(asked[1].url.ends_with("/rest/v1/rpc/grid_reservar_guia"));
    // sem arquivo, o banco não guarda lugar nenhum
    let body: Value = serde_json::from_str(asked[1].body.as_ref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({ "p_mesa": TABLE, "p_arquivo": null, "p_bytes": null })
    );
    for code in ["PGRST202", "PGRST205"] {
        let no = list(&[
            empty(),
            refusal(404, code, "Could not find it in the schema cache"),
        ])
        .0
        .unwrap_err();
        assert_eq!(no.fault, GuideFault::NotYet);
        assert_eq!(
            no.text,
            "As imagens de fundo ainda não estão ligadas no site."
        );
    }
    for (reply, fault) in [
        (
            refusal(500, "P0002", "mesa_inexistente"),
            GuideFault::Refused,
        ),
        (refusal(503, "x", "x"), GuideFault::Unsure),
    ] {
        assert_eq!(list(&[empty(), reply]).0.unwrap_err().fault, fault);
    }
    assert_eq!(list(&[empty()]).0.unwrap_err().fault, GuideFault::Unsure);
    // com uma imagem, não há o que perguntar
    let one = (200, json!([{ "name": format!("{FILE}.webp") }]));
    assert_eq!(list(&[one]).1.len(), 1);
}

#[test]
fn only_the_named_image_is_deleted() {
    let (out, asked) = run(&[(200, json!([]))], async |c, s| {
        c.delete_guide(s, TABLE, FILE).await
    });
    assert_eq!((out, asked.len()), (Ok(()), 1));
    assert_eq!(asked[0].method, Method::Delete);
    assert!(asked[0].url.ends_with("/storage/v1/object/mapas-guia"));
    let body: Value = serde_json::from_str(asked[0].body.as_ref().unwrap()).unwrap();
    let path = format!("60000000-0000-4000-8000-00000000000a/{FILE}.webp");
    assert_eq!(body, json!({ "prefixes": [path] }));
    let (out, asked) = run(&[(200, json!([]))], async |c, s| {
        c.delete_guide(s, TABLE, "../x").await
    });
    assert!(out.is_err() && asked.is_empty());
}
