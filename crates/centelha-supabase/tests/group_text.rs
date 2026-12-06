//! Os textos de erro do Grupo: cada função devolve o que o trecho da fonte
//! (cortado e executado pelo gerador, tests/parity/group-text.json) devolve para
//! a mesma mensagem do banco. Sem rede.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_supabase::{
    Error, claim_sheet_error_text, create_slot_error_text, delete_character_refused_text,
    flow_error_text, record_strikes_error_text, set_reveal_error_text, starting_xp_error_text,
};
use serde_json::Value;

fn reference() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/parity/group-text.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn http(message: &str) -> Error {
    Error::Http {
        status: 400,
        code: Some("P0001".into()),
        message: message.into(),
    }
}

#[test]
fn each_text_is_the_one_the_source_snippet_gives_for_the_same_message() {
    let r = reference();
    let cases = r["cases"].as_array().unwrap();
    assert!(cases.len() >= 60, "só {} mensagens", cases.len());
    type Text = fn(&Error) -> String;
    let functions: [(&str, Text); 5] = [
        ("record_strikes", record_strikes_error_text),
        ("starting_xp", starting_xp_error_text),
        ("create_slot", create_slot_error_text),
        ("claim_sheet", claim_sheet_error_text),
        ("set_reveal", set_reveal_error_text),
    ];
    for c in cases {
        let message = c["message"].as_str().unwrap();
        // a mensagem chega do mesmo jeito num erro do banco, do transporte ou da leitura
        let errors = [
            http(message),
            Error::Transport(message.into()),
            Error::Decode(message.into()),
        ];
        for (name, f) in functions {
            let want = c["texts"][name].as_str().unwrap();
            for e in &errors {
                assert_eq!(f(e), want, "{name} com {message:?}");
            }
        }
    }
}

#[test]
fn the_fixed_text_is_the_source_one() {
    let r = reference();
    assert_eq!(
        delete_character_refused_text(),
        r["fixed"]["delete_character_refused"].as_str().unwrap()
    );
}

#[test]
fn the_reference_points_at_seven_places_of_the_source() {
    let r = reference();
    let places = r["places"].as_array().unwrap();
    assert_eq!(places.len(), 7);
    for p in places {
        assert!(p["line"].as_u64().unwrap() > 0, "{p}");
        assert!(p["file"].as_str().unwrap().starts_with("src/"), "{p}");
    }
}

#[test]
fn the_other_group_calls_show_the_error_prefix_only() {
    // o que não tem troca na fonte segue `'Erro: ' + error.message`
    assert_eq!(
        flow_error_text(&http("nao permitido")),
        "Erro: nao permitido"
    );
}

#[test]
fn the_claim_texts_for_the_exceptions_of_the_function() {
    for (message, want) in [
        (
            "codigo invalido ou ficha ja assumida",
            "Código não encontrado. Confira os seis caracteres, ou peça outro ao mestre.",
        ),
        (
            "entre na mesa antes de assumir a ficha",
            "Entre na mesa primeiro, com o código de convite que o mestre passou.",
        ),
        ("nao autenticado", "nao autenticado"),
    ] {
        assert_eq!(claim_sheet_error_text(&http(message)), want);
    }
}
