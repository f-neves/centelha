//! A ficha da própria peça contra o servidor de mentira: o que sai, e o que a tela recebe em cada resposta.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod server;

use centelha_mesa_jogador::sheet::sheet;
use centelha_mesa_rede::session::{NO_CONNECTION, SESSION_OVER};
use serde_json::{Value, json};
use server::{COMBAT, Reply, Server, URL, block_on, ok, session};

const SHEET: &str = "00000000-0000-4000-9000-000000000001";

fn ask(replies: &[Reply]) -> (Result<String, String>, Server) {
    let s = Server::default();
    s.replies.borrow_mut().extend(replies.iter().cloned());
    let out = block_on(sheet(&session(&s, true), 4_000_000_123));
    (out, s)
}

#[test]
fn the_bank_says_which_sheet_and_the_site_gives_it() {
    let row = json!([{ "nome": "Ana", "ficha": { "z": 1, "a": 2 }, "imagem_path": null, "imagem_pos": null }]);
    let (out, s) = ask(&[ok(&json!(SHEET)), ok(&row)]);
    let got: Value = serde_json::from_str(&out.unwrap()).unwrap();
    assert_eq!(got[0]["id"], SHEET);
    assert_eq!(got[0]["ficha"].to_string(), r#"{"z":1,"a":2}"#);
    let asked = s.asked.borrow();
    assert_eq!(asked.len(), 2);
    assert_eq!(
        asked[0].url,
        format!("{URL}/rest/v1/rpc/grid_ficha_da_peca")
    );
    let body: Value = serde_json::from_str(asked[0].body.as_deref().unwrap()).unwrap();
    assert_eq!(
        body,
        json!({ "p_combate": COMBAT, "p_peca": 4_000_000_123_u32 })
    );
    let url =
        format!("{URL}/rest/v1/personagens?select=nome,ficha,imagem_path,imagem_pos&id=eq.{SHEET}");
    assert_eq!(asked[1].url, url);
}

/// O banco que nega, o que ainda não tem a função, e a ficha que o site não deixa ler: a tela recebe os mesmos bytes.
#[test]
fn every_no_is_the_same() {
    let absent = json!({ "code": "PGRST202", "message": "Could not find the function" });
    let absent = Some((404, absent.to_string()));
    for replies in [
        vec![ok(&Value::Null)],
        vec![absent],
        vec![ok(&json!(SHEET)), ok(&json!([]))],
    ] {
        assert_eq!(ask(&replies).0.as_deref(), Ok("[]"), "{replies:?}");
    }
}

/// O que é do caminho, e não da peça, se diz.
#[test]
fn what_failed_on_the_way_is_said() {
    let bad = |status: u16| Some((status, "{}".to_owned()));
    for (replies, why) in [
        (vec![bad(401)], SESSION_OVER),
        (vec![None, None], NO_CONNECTION),
        (vec![bad(503), bad(503)], "o servidor não respondeu"),
        (vec![bad(500)], "o servidor respondeu com o erro 500"),
        (
            vec![ok(&json!(SHEET)), bad(500)],
            "o servidor respondeu com o erro 500",
        ),
        (
            vec![ok(&json!("x&select=*"))],
            "a ficha não tem um id válido",
        ),
    ] {
        let (out, s) = ask(&replies);
        assert_eq!(out.unwrap_err(), why, "{replies:?}");
        assert_eq!(s.asked.borrow().len(), replies.len());
    }
}
