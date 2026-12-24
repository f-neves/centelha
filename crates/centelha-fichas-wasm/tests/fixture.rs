//! As peças que `tools/mesa/fichas.mjs` pede ao WebAssembly, no Node e no Deno: a resposta de lá tem de ser, byte a byte,
//! a do nativo. Uma de cada dez criaturas e fichas. Com `FICHAS_FIXTURE=regravar`, o teste grava o arquivo em vez de
//! conferir.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::Path;

use centelha_fichas_wasm::creature::{from_creature_id, ids};
use centelha_fichas_wasm::piece::from_sheet_json;
use serde_json::{Map, Value, json};

#[test]
fn the_fixture_for_the_webassembly_is_the_native_answer() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let reference = std::fs::read_to_string(here.join("../../tests/parity/sheets.json")).unwrap();
    let reference: Value = serde_json::from_str(&reference).unwrap();
    let creatures: Map<String, Value> = ids()
        .unwrap()
        .step_by(10)
        .map(|id| (id.to_owned(), json!(from_creature_id(id))))
        .collect();
    let sheets: Map<String, Value> = reference["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .step_by(10)
        .map(|s| {
            let id = s["id"].as_str().unwrap().to_owned();
            (id, json!(from_sheet_json(&s["ficha"].to_string())))
        })
        .collect();
    let now = json!({"criaturas": creatures, "fichas": sheets});
    let now = format!("{}\n", serde_json::to_string_pretty(&now).unwrap());
    let file = here.join("tests/fixtures/pecas.json");
    if std::env::var("FICHAS_FIXTURE").as_deref() == Ok("regravar") {
        std::fs::write(&file, &now).unwrap();
    }
    let saved = std::fs::read_to_string(&file)
        .unwrap()
        .replace("\r\n", "\n");
    assert_eq!(
        saved, now,
        "rode com FICHAS_FIXTURE=regravar e confira o diff"
    );
}
