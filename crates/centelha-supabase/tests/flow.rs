//! O fluxo da ficha e o XP: as funções tipadas montam exatamente o pedido que o
//! `postgrest-js` do site atual manda (cenários `fluxo:*` e `xp:definir` do
//! tests/parity/postgrest-write.json), e o texto do erro é o do site. Sem rede.

use centelha_supabase::{
    Config, Error, Session, SheetAction, flow_error_text, set_xp_mutation, sheet_action_mutation,
};
use serde_json::{Value, json};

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
