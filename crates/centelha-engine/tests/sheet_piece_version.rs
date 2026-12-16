//! A versão da imagem do Armorium escolhida numa peça (`versao`, ADR 0014)
//! passa pela normalização e pela limpeza do arsenal sem se perder.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{
    Catalog, EditorCatalogs, EditorTables, SheetTables, clean_arsenal, normalize_sheet,
};
use common::repo;
use serde_json::{Value, json};

fn tables() -> EditorTables {
    let content = repo().join("content");
    let read = |name: &str| std::fs::read_to_string(content.join("data").join(name)).unwrap();
    let raw = |name: &str| -> Value { serde_json::from_str(&read(name)).unwrap() };
    let sheet = SheetTables::new(
        centelha_data::load_rules(&content).unwrap(),
        centelha_data::load_ancestries(&content).unwrap(),
        Catalog::from_json(
            &read("armas.json"),
            &read("armaduras.json"),
            &read("escudos.json"),
        )
        .unwrap(),
    );
    EditorTables::new(
        sheet,
        EditorCatalogs {
            attributes: &raw("atributos.json"),
            skills: &raw("habilidades.json"),
            secondary: &raw("habilidades-secundarias.json"),
            virtues: &raw("virtudes.json"),
            backgrounds: &raw("antecedentes.json"),
            techniques: centelha_data::load_techniques(&content).unwrap(),
            arts: centelha_data::load_arts(&content).unwrap(),
            effects: centelha_data::load_effects(&content).unwrap(),
        },
    )
}

#[test]
fn the_armor_version_survives_normalization() {
    let t = tables();
    let input = json!({"equip": {"armaduras": [
        {"uid": "a1", "base": "couro", "vestida": true, "versao": "nordico-reliquia"},
        {"uid": "a2", "base": "malha", "vestida": false}
    ]}});
    let mut n = 0;
    let out = normalize_sheet(&t, &input, &mut || {
        n += 1;
        format!("novo{n}")
    });
    let pieces = out.sheet["equip"]["armaduras"].as_array().unwrap();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    assert_eq!(pieces[0]["versao"], json!("nordico-reliquia"));
    assert!(pieces[1].get("versao").is_none());
}

#[test]
fn an_arsenal_piece_with_only_a_version_is_kept() {
    let t = tables();
    let mut sheet = json!({"arsenal": [
        {"uid": "p1", "ref": "a:espada-longa", "versao": "gotico"},
        {"uid": "p2", "ref": "a:adaga"}
    ]});
    clean_arsenal(&t, &mut sheet);
    assert_eq!(
        sheet["arsenal"],
        json!([{"uid": "p1", "ref": "a:espada-longa", "versao": "gotico"}])
    );
}
