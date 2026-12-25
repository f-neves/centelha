//! A ficha que vai para a `personagens` e a que volta de lá, contra o site atual
//! (tests/parity/character-write.json, de tools/parity/character-write.mjs):
//! o que o Rust grava (`for_saving`) é o que a tela guarda, com as mesmas
//! chaves na mesma ordem, e o que o site gravou abre igual no Rust
//! (`for_reading`). Os corpos dos pedidos são conferidos no `centelha-supabase`
//! (tests/write.rs), que não depende deste crate.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{Catalog, for_reading, for_saving};
use common::{compare, order_diffs, repo};
use serde_json::Value;

fn catalog() -> Catalog {
    let content = repo().join("content");
    let read = |name: &str| std::fs::read_to_string(content.join("data").join(name)).unwrap();
    Catalog::from_json(
        &read("armas.json"),
        &read("armaduras.json"),
        &read("escudos.json"),
    )
    .unwrap()
}

/// O que o `JSON.stringify` e o `JSON.parse` do `localStorage` fazem: o `-0` vira
/// `0` (o JSON não o guarda) e o número inteiro volta inteiro.
fn through_json(v: &Value) -> Value {
    serde_json::from_str(&common::js_stringify(v)).unwrap()
}

#[test]
fn what_rust_saves_is_what_the_site_stores_and_what_the_site_wrote_reads_back() {
    let cat = catalog();
    let sheets = common::read_reference("sheets.json");
    let inputs: std::collections::HashMap<&str, &Value> = sheets["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["id"].as_str().unwrap(), &s["ficha"]))
        .collect();
    let r = common::read_reference("character-write.json");
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let changes = common::approved_changes();
    // só no que o Rust grava: a ficha que o site gravou entra na leitura como está
    let mut approved = r.clone();
    common::apply_approved_sheet_rules(&mut approved, &changes, "character-write");
    let change = &changes["savedWeapon"];
    let (mut diffs, mut fields) = (Vec::new(), 0);
    for (c, a) in cases.iter().zip(approved["cases"].as_array().unwrap()) {
        let id = c["id"].as_str().unwrap();
        // ida: o Rust grava, e o que sai é a ficha que a tela guarda
        let saved = through_json(&for_saving(&cat, inputs[id]));
        let mut expected = a["ficha"].clone();
        common::apply_approved_weapon_text(&mut expected, change, &change["character-write"][id]);
        fields += compare(&format!("{id}:gravada"), &saved, &expected, &mut diffs);
        order_diffs(&saved, &expected, &format!("{id}:gravada"), &mut diffs);
        // volta: a ficha que o site gravou abre igual
        let read = for_reading(&cat, &c["ficha"]);
        fields += compare(&format!("{id}:leitura"), &read, &c["leitura"], &mut diffs);
        order_diffs(&read, &c["leitura"], &format!("{id}:leitura"), &mut diffs);
    }
    println!(
        "ficha gravada e lida de volta: {} fichas, {fields} campos comparados, {} diferenças",
        cases.len(),
        diffs.len()
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs[..diffs.len().min(40)].join("\n")
    );
}

#[test]
fn the_comparison_catches_differences() {
    common::check_comparator();
}
