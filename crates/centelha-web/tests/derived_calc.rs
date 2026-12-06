//! A frase do balão de cada Derivado (`centelha_web::derived_calc`) é a que o
//! site atual escreve no `data-calc`, caractere a caractere, junto com o valor
//! da linha, nas 280 fichas da referência (`tests/parity/derived-terms.json`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_engine::sheet::{Catalog, SheetTables, derived_terms};
use centelha_web::derived_calc::derived_rows;
use leptos::serde_json::{self, Value};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn tables() -> SheetTables {
    let content = repo().join("content");
    let read = |name: &str| std::fs::read_to_string(content.join("data").join(name)).unwrap();
    SheetTables::new(
        centelha_data::load_rules(&content).unwrap(),
        centelha_data::load_ancestries(&content).unwrap(),
        Catalog::from_json(
            &read("armas.json"),
            &read("armaduras.json"),
            &read("escudos.json"),
        )
        .unwrap(),
    )
}

#[test]
fn every_row_writes_the_phrase_and_the_value_of_the_source() {
    let t = tables();
    let text = std::fs::read_to_string(repo().join("tests/parity/derived-terms.json")).unwrap();
    let reference: Value = serde_json::from_str(&text).unwrap();
    let cases = reference["cases"].as_array().unwrap();
    assert!(cases.len() > 250, "só {} fichas", cases.len());
    for c in cases {
        let id = c["id"].as_str().unwrap();
        let got = derived_rows(&derived_terms(&t, &c["sheet"]));
        let want = c["rows"].as_array().unwrap();
        assert_eq!(got.len(), want.len(), "{id}: o número de linhas");
        for ((label, value, calc), w) in got.iter().zip(want) {
            assert_eq!(*label, w["label"].as_str().unwrap(), "{id}: o rótulo");
            assert_eq!(
                value,
                w["value"].as_str().unwrap(),
                "{id}: o valor de {label}"
            );
            assert_eq!(
                calc,
                w["calc"].as_str().unwrap(),
                "{id}: a frase de {label}"
            );
        }
    }
}
