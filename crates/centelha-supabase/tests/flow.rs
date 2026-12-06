//! O fluxo da ficha e o XP: as funções tipadas montam exatamente o pedido que o
//! `postgrest-js` do site atual manda (cenários `fluxo:*` e `xp:definir` do
//! tests/parity/postgrest-write.json), e o texto do erro é o do site. Sem rede.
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
    Client, Config, Error, Request, Response, Session, SheetAction, Transport, flow_error_text,
    set_xp_mutation, sheet_action_mutation,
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

/// Responde sempre o mesmo e guarda o que recebeu (o padrão do `tests/write.rs`).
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

fn answer(status: u16, body: &str) -> Result<Response, Error> {
    Ok(Response {
        status,
        headers: Vec::new(),
        body: body.to_owned(),
    })
}

fn client(response: Result<Response, Error>) -> Client<Fixture> {
    Client::new(
        Config::new("https://abcd.exemplo.invalid", "anon-de-teste"),
        Fixture {
            response,
            seen: RefCell::new(Vec::new()),
        },
    )
}

fn session() -> Session {
    Session::new("token-de-teste")
}

/// O que o banco responde quando a passagem não vale.
fn denied() -> Result<Response, Error> {
    answer(
        400,
        r#"{"code":"P0001","details":null,"hint":null,"message":"nao permitido"}"#,
    )
}

/// O pedido que saiu, como a referência o guarda (e a conferência de que foi um só).
fn only_request(c: &Client<Fixture>) -> Value {
    let seen = c.transport().seen.borrow();
    assert_eq!(seen.len(), 1, "a chamada não se repete");
    let mut headers: Vec<(String, String)> = seen[0]
        .headers
        .iter()
        .map(|(k, v)| (k.to_lowercase(), v.clone()))
        .collect();
    headers.sort();
    json!({
        "method": seen[0].method.as_str(),
        "url": seen[0].url,
        "headers": headers.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
        "body": seen[0].body,
    })
}

const PID: &str = "00000000-0000-4000-8000-000000000031";
const UID: &str = "00000000-0000-4000-8000-000000000001";

fn reference() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/parity/postgrest-write.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn want_request(r: &Value, name: &str) -> Value {
    let c = r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("falta o cenário {name}"));
    c["out"]["request"].clone()
}

fn request_json(m: &centelha_supabase::Mutation, r: &Value) -> Value {
    let req = m.request(
        &Config::new("https://abcd.exemplo.invalid", r["anon"].as_str().unwrap()),
        &Session::new(r["token"].as_str().unwrap()),
    );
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

#[test]
fn each_action_calls_the_function_the_site_calls() {
    let r = reference();
    let note = "O que precisa mudar: a Vida.";
    for (action, name) in [
        (SheetAction::Submit, "fluxo:enviar:ok-sem-corpo"),
        (
            SheetAction::CancelSubmission,
            "fluxo:cancelar-envio:ok-sem-corpo",
        ),
        (SheetAction::Approve, "fluxo:aprovar:ok-sem-corpo"),
        (
            SheetAction::ReturnToDraft { note },
            "fluxo:devolver:ok-sem-corpo",
        ),
        (
            SheetAction::ReturnToDraft { note: "" },
            "fluxo:devolver-sem-recado:ok-sem-corpo",
        ),
        (SheetAction::Reopen, "fluxo:reabrir:ok-sem-corpo"),
    ] {
        let got = request_json(&sheet_action_mutation(PID, action), &r);
        assert_eq!(got, want_request(&r, name), "{name}");
    }
    assert_eq!(SheetAction::Submit.function(), "enviar_ficha");
    assert_eq!(SheetAction::CancelSubmission.function(), "cancelar_envio");
    assert_eq!(SheetAction::Approve.function(), "aprovar_ficha");
    assert_eq!(
        SheetAction::ReturnToDraft { note: "" }.function(),
        "devolver_ficha"
    );
    assert_eq!(SheetAction::Reopen.function(), "reabrir_ficha");
}

#[test]
fn the_note_with_special_text_travels_as_javascript_writes_it() {
    let r = reference();
    let got = request_json(
        &sheet_action_mutation(
            PID,
            SheetAction::ReturnToDraft {
                note: "ç\"\\\n\u{2028}😀 <b>",
            },
        ),
        &r,
    );
    assert_eq!(
        got,
        want_request(&r, "fluxo:devolver-recado-com-texto:ok-sem-corpo")
    );
}

#[test]
fn the_xp_goes_in_an_upsert_on_the_character() {
    let r = reference();
    let at = "2026-12-03T12:00:00.000Z";
    for (xp, name) in [
        (120.0, "chamada:xp:definir"),
        (1.5, "xp:definir-fracao"),
        (0.0, "xp:definir-zero"),
        (2_147_483_648.0, "xp:definir-grande"),
    ] {
        let got = request_json(&set_xp_mutation(PID, xp, UID, at), &r);
        assert_eq!(got, want_request(&r, name), "{name}");
    }
}

#[test]
fn the_error_text_is_the_one_the_site_shows() {
    let denied = Error::Http {
        status: 400,
        code: Some("P0001".into()),
        message: "nao permitido".into(),
    };
    assert_eq!(flow_error_text(&denied), "Erro: nao permitido");
    assert_eq!(
        flow_error_text(&Error::Transport("Failed to fetch".into())),
        "Erro: Failed to fetch"
    );
}

#[test]
fn the_client_changes_the_status_and_the_request_is_the_scenario_one() {
    let r = reference();
    let note = "O que precisa mudar: a Vida.";
    // sucesso: 204 vazio dá Ok(()), com o pedido do cenário e uma só tentativa
    let c = client(answer(204, ""));
    let got = block_on(c.change_sheet_status(&session(), PID, SheetAction::ReturnToDraft { note }));
    assert_eq!(got, Ok(()));
    assert_eq!(
        only_request(&c),
        want_request(&r, "fluxo:devolver:ok-sem-corpo")
    );
    // as outras quatro também mandam o pedido do cenário
    for (action, name) in [
        (SheetAction::Submit, "fluxo:enviar:ok-sem-corpo"),
        (
            SheetAction::CancelSubmission,
            "fluxo:cancelar-envio:ok-sem-corpo",
        ),
        (SheetAction::Approve, "fluxo:aprovar:ok-sem-corpo"),
        (SheetAction::Reopen, "fluxo:reabrir:ok-sem-corpo"),
    ] {
        let c = client(answer(204, ""));
        assert_eq!(
            block_on(c.change_sheet_status(&session(), PID, action)),
            Ok(())
        );
        assert_eq!(only_request(&c), want_request(&r, name), "{name}");
    }
    // o banco recusa: 400, P0001, "nao permitido", e o texto do site
    let c = client(denied());
    let e = block_on(c.change_sheet_status(&session(), PID, SheetAction::Approve)).unwrap_err();
    assert_eq!(
        e,
        Error::Http {
            status: 400,
            code: Some("P0001".into()),
            message: "nao permitido".into()
        }
    );
    assert_eq!(flow_error_text(&e), "Erro: nao permitido");
    assert_eq!(
        c.transport().seen.borrow().len(),
        1,
        "a recusa não se repete"
    );
    // a rede caiu
    let c = client(Err(Error::Transport("Failed to fetch".into())));
    let e = block_on(c.change_sheet_status(&session(), PID, SheetAction::Submit)).unwrap_err();
    assert_eq!(e, Error::Transport("Failed to fetch".into()));
    assert_eq!(flow_error_text(&e), "Erro: Failed to fetch");
    assert_eq!(c.transport().seen.borrow().len(), 1);
}

#[test]
fn the_client_writes_the_xp_and_the_request_is_the_scenario_one() {
    let r = reference();
    let at = "2026-12-03T12:00:00.000Z";
    let c = client(answer(204, ""));
    assert_eq!(
        block_on(c.set_character_xp(&session(), PID, 120.0, UID, at)),
        Ok(())
    );
    assert_eq!(only_request(&c), want_request(&r, "chamada:xp:definir"));
    // o banco recusa quem não é mestre (RLS, 403) e o inteiro que não é inteiro (400)
    let c = client(answer(
        403,
        r#"{"code":"42501","details":null,"hint":null,"message":"new row violates row-level security policy for table \"personagem_xp\""}"#,
    ));
    let e = block_on(c.set_character_xp(&session(), PID, 5.0, UID, at)).unwrap_err();
    assert!(matches!(&e, Error::Http { status: 403, code: Some(c), .. } if c == "42501"));
    assert!(flow_error_text(&e).starts_with("Erro: new row violates"));
    let c = client(answer(
        400,
        r#"{"code":"22P02","details":null,"hint":null,"message":"invalid input syntax for type integer: \"1.5\""}"#,
    ));
    let e = block_on(c.set_character_xp(&session(), PID, 1.5, UID, at)).unwrap_err();
    assert!(matches!(&e, Error::Http { status: 400, .. }));
    assert_eq!(only_request(&c), want_request(&r, "xp:definir-fracao"));
    // a rede caiu
    let c = client(Err(Error::Transport("Failed to fetch".into())));
    let e = block_on(c.set_character_xp(&session(), PID, 5.0, UID, at)).unwrap_err();
    assert_eq!(e, Error::Transport("Failed to fetch".into()));
    assert_eq!(c.transport().seen.borrow().len(), 1);
}
