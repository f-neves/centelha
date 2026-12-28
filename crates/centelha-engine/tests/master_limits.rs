//! Os limites que o Mestre põe na criação: o que passa ganha o motivo, e a Raça que dá ponto soma ao limite.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{
    Catalog, EditorCatalogs, EditorTables, MasterLimits, SheetTables, TraitKind,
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
            techniques: Vec::new(),
            arts: Vec::new(),
            effects: Vec::new(),
        },
    )
}

#[test]
fn what_passes_the_limit_says_why() {
    let t = tables();
    let sheet = json!({
        "raca": "humano", "centelha": 3,
        "attrs": { "forca": 5, "vigor": 4 },
        "skills": { "briga": 6 }, "skills2": { "natacao": 5 },
        "virtues": { "coragem": 6 }, "aparencia": 9,
    });
    let limits = MasterLimits::from_json(&json!({ "atributo": 4, "habilidade": 5, "centelha": 0 }));
    let why = |kind, key| limits.warning(&t, &sheet, kind, key);
    assert_eq!(
        why(TraitKind::Attribute, "forca").as_deref(),
        Some("O Mestre pôs Atributo até 4")
    );
    assert_eq!(why(TraitKind::Attribute, "vigor"), None);
    assert_eq!(
        why(TraitKind::Skill, "briga").as_deref(),
        Some("O Mestre pôs Habilidade até 5")
    );
    assert_eq!(why(TraitKind::Secondary, "natacao"), None);
    assert_eq!(
        why(TraitKind::Spark, "centelha").as_deref(),
        Some("O Mestre pôs Centelha até 0")
    );
    // o que o Mestre não limita nunca avisa
    assert_eq!(why(TraitKind::Virtue, "coragem"), None);
    assert_eq!(why(TraitKind::Appearance, "aparencia"), None);

    let only = MasterLimits::from_json(&json!({ "habilidade": 5 }));
    assert_eq!(
        only.warning(&t, &sheet, TraitKind::Attribute, "forca"),
        None
    );
    assert_eq!(only.warning(&t, &sheet, TraitKind::Spark, "centelha"), None);
    assert!(
        only.warning(&t, &sheet, TraitKind::Skill, "briga")
            .is_some()
    );
}

#[test]
fn the_ancestry_point_adds_to_the_limit() {
    let t = tables();
    // o Anão: +1 de Vigor, -1 de Perspicácia
    let sheet = |v: u32| json!({ "raca": "anao", "attrs": { "vigor": v, "perspicacia": v } });
    let limits = MasterLimits::from_json(&json!({ "atributo": 5 }));
    let why = |v, key| limits.warning(&t, &sheet(v), TraitKind::Attribute, key);
    assert_eq!(why(6, "vigor"), None);
    assert_eq!(
        why(7, "vigor").as_deref(),
        Some("O Mestre pôs Atributo até 5, e a Raça soma 1")
    );
    assert_eq!(why(5, "perspicacia"), None);
    assert!(why(6, "perspicacia").is_some());
}

#[test]
fn what_is_not_a_limit_limits_nothing() {
    for v in [
        json!(null),
        json!({}),
        json!([4]),
        json!({ "atributo": null, "habilidade": "4", "centelha": 4.5 }),
        json!({ "atributo": -1 }),
    ] {
        assert!(MasterLimits::from_json(&v).is_empty(), "{v}");
    }
}
