//! O `SummaryRules` (o que o card da ficha resumida lê) e o JSON enxuto que o gerador escreve em
//! `dados/ficha-card.json`: só os números que o `resumoFicha` usa, lidos e escritos de volta sem perda, com as
//! mesmas chaves do `regras.json`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::Path;

use centelha_data::{SummaryRules, load_rules, parse_summary_rules, summary_rules_json};
use serde_json::Value;

fn text() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/data/regras.json"),
    )
    .unwrap()
}

fn rules() -> centelha_data::Rules {
    load_rules(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")).unwrap()
}

#[test]
fn the_lean_json_reads_back_equal_and_writes_the_same_text() {
    let full = rules();
    let json = summary_rules_json(&full.sheet).unwrap();
    let back = parse_summary_rules(&json).unwrap();
    // o que o resumo lê é igual; o resto volta no valor padrão
    assert_eq!(back.derived.pv, full.derived.pv);
    assert_eq!(back.derived.defense, full.derived.defense);
    assert_eq!(back.derived.mental_defense, full.derived.mental_defense);
    assert_eq!(back.derived.social_defense, full.derived.social_defense);
    assert_eq!(back.derived.initiative, full.derived.initiative);
    assert_eq!(back.derived.energy, full.derived.energy);
    assert_eq!(back.derived.mana, full.derived.mana);
    assert_eq!(back.derived.strength_damage, full.derived.strength_damage);
    assert_eq!(back.xp, full.xp);
    assert_eq!(back.near_miss, full.near_miss);
    // sem os `null` de campo que falta
    assert!(!json.contains("null"));
    // o JSON enxuto reescreve o mesmo texto (se o tipo ganhar um campo, ele entra sozinho)
    assert_eq!(summary_rules_json(&back).unwrap(), json);
}

#[test]
fn the_lean_json_has_only_the_keys_of_the_type() {
    let v: Value = serde_json::from_str(&summary_rules_json(&rules().sheet).unwrap()).unwrap();
    let mut top: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
    top.sort_unstable();
    assert_eq!(top, ["derivados", "quaseAcerto", "xp"]);
    let mut derived: Vec<&str> = v["derivados"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    derived.sort_unstable();
    assert_eq!(
        derived,
        [
            "danoForca",
            "defesa",
            "defesaMental",
            "defesaSocial",
            "energia",
            "iniciativa",
            "mana",
            "pv"
        ],
        "sem o deslocamento"
    );
    // a tabela de PV por massa e o resto da ficha não vão
    assert!(v["derivados"]["pv"].get("massa").is_none());
    assert!(text().contains("deslocamento") && v["derivados"].get("deslocamento").is_none());
}

#[test]
fn the_whole_regras_json_is_read_by_the_summary_too() {
    let from_file = parse_summary_rules(&text()).unwrap();
    let from_lean = parse_summary_rules(&summary_rules_json(&rules().sheet).unwrap()).unwrap();
    assert_eq!(from_file, from_lean);
}

#[test]
fn a_missing_or_wrong_field_is_an_error_and_the_named_xp_tracks_are_still_required() {
    let mut v: Value = serde_json::from_str(&summary_rules_json(&rules().sheet).unwrap()).unwrap();
    // tipo errado num campo do resumo: erro
    let mut bad = v.clone();
    bad["derivados"]["pv"]["base"] = Value::String("x".into());
    assert!(parse_summary_rules(&bad.to_string()).is_err());
    // falta um derivado: erro
    let mut missing = v.clone();
    missing["derivados"]
        .as_object_mut()
        .unwrap()
        .shift_remove("mana");
    assert!(parse_summary_rules(&missing.to_string()).is_err());
    // falta uma trilha de XP que o motor chama pelo nome: erro, como em `parse_sheet_rules`
    v["xp"].as_object_mut().unwrap().shift_remove("tecnica");
    assert!(parse_summary_rules(&v.to_string()).is_err());
    let _: Option<SummaryRules> = None;
}

#[test]
fn the_near_miss_may_be_missing_from_the_json() {
    let mut v: Value = serde_json::from_str(&summary_rules_json(&rules().sheet).unwrap()).unwrap();
    v.as_object_mut().unwrap().shift_remove("quaseAcerto");
    let read = parse_summary_rules(&v.to_string()).unwrap();
    assert!(read.near_miss.is_none());
}

#[test]
fn the_lean_json_has_no_null_for_a_missing_optional_field() {
    let mut sheet = rules().sheet.clone();
    sheet.near_miss = None;
    sheet.derived.pv.by_size = None;
    let json = summary_rules_json(&sheet).unwrap();
    assert!(!json.contains("null"), "{json}");
    assert!(!json.contains("quaseAcerto"));
    assert!(parse_summary_rules(&json).is_ok());
}
