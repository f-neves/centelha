//! O `SheetRules` (o que a ilha da ficha lê) e o JSON enxuto que o gerador escreve
//! na página da ficha: o mesmo que o `regras.json` dá nos campos da ficha, lido e
//! escrito de volta sem perda, e sem os campos que só a criatura, o gerador do
//! site e a mesa leem.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::Path;

use centelha_data::{load_rules, load_strain, parse_rules, parse_sheet_rules, sheet_rules_json};
use serde_json::{Value, json};

fn text() -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/data/regras.json"),
    )
    .unwrap()
}

#[test]
fn the_sheet_part_read_alone_is_the_sheet_part_of_the_full_rules() {
    let full = parse_rules(&text()).unwrap();
    let alone = parse_sheet_rules(&text()).unwrap();
    assert_eq!(alone, full.sheet);
    // e o `Rules` entrega o mesmo por `Deref`
    assert_eq!(
        full.derived.movement, alone.derived.movement,
        "o campo da ficha segue onde sempre esteve"
    );
    assert_eq!(
        load_rules(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"))
            .unwrap()
            .sheet,
        alone
    );
}

#[test]
fn the_lean_json_reads_back_equal_and_writes_the_same_text() {
    let sheet = parse_sheet_rules(&text()).unwrap();
    let lean = sheet_rules_json(&sheet).unwrap();
    let back = parse_sheet_rules(&lean).unwrap();
    assert_eq!(back, sheet);
    assert_eq!(sheet_rules_json(&back).unwrap(), lean);
    // e é bem menor que o arquivo inteiro
    assert!(
        lean.len() * 2 < text().len(),
        "enxuto {} B contra {} B",
        lean.len(),
        text().len()
    );
}

#[test]
fn the_lean_json_has_only_what_the_sheet_type_reads() {
    let lean: Value =
        serde_json::from_str(&sheet_rules_json(&parse_sheet_rules(&text()).unwrap()).unwrap())
            .unwrap();
    let keys = |v: &Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
    let mut top = keys(&lean);
    top.sort();
    assert_eq!(
        top,
        [
            "acoes",
            "aparencia",
            "arcano",
            "combate",
            "criatura",
            "dano",
            "derivados",
            "escalasProeza",
            "forca",
            "morte",
            "porteAcerto",
            "quaseAcerto",
            "xp"
        ]
    );
    // da criatura só o peso erguido; do PV, nada da massa; do combate, nada da escala
    assert_eq!(keys(&lean["criatura"]), ["pesoErguido"]);
    assert!(lean["derivados"]["pv"].get("massa").is_none());
    assert!(lean["combate"].get("escalaPorTamanho").is_none());
    // do arcano, o teto e os números do custo; a árvore de texto fica no arquivo
    let mut arcane = keys(&lean["arcano"]);
    arcane.sort();
    assert_eq!(arcane, ["fonteElemental", "improviso", "tetoNivelArte"]);
    assert_eq!(keys(&lean["arcano"]["improviso"]), ["custoPorNivel"]);
    // das ações, o cortejo sem a nota nem os exemplos
    assert_eq!(keys(&lean["acoes"]), ["longevidadeFirula"]);
    // nenhum `null` de campo que falta
    fn no_null(v: &Value) {
        match v {
            Value::Null => panic!("há um null no JSON enxuto"),
            Value::Object(m) => m.values().for_each(no_null),
            Value::Array(a) => a.iter().for_each(no_null),
            _ => {}
        }
    }
    no_null(&lean);
}

#[test]
fn the_slim_arcane_numbers_are_the_ones_the_full_arcane_types() {
    let full = parse_rules(&text()).unwrap();
    let slim = full.sheet.arcane.as_ref().unwrap();
    let all = full.arcane_full.as_ref().unwrap();
    assert_eq!(slim.art_level_cap, all.art_level_cap);
    assert_eq!(slim.improvisation_cost, all.improvisation_cost);
    assert_eq!(
        slim.elemental_source_discount,
        all.elemental_source_discount
    );
    assert_eq!(slim.elemental_special_extra, all.elemental_special_extra);
    assert_eq!(slim.elemental_special_cap, all.elemental_special_cap);
    // o teste não é de listas vazias: o conteúdo tem os números
    assert!(slim.improvisation_cost.is_some());
    assert!(slim.elemental_source_discount.is_some());
    assert!(slim.art_level_cap.is_some());
}

#[test]
fn a_wrong_type_in_a_field_the_sheet_reads_is_still_an_error_with_the_path() {
    let mut v: Value = serde_json::from_str(&text()).unwrap();
    v["forca"]["cargaCorte"] = json!("muito");
    let e = parse_sheet_rules(&v.to_string()).unwrap_err();
    assert!(e.reason().contains("invalid type"), "{}", e.reason());
    assert!(e.path().starts_with("forca"), "{}", e.path());
    let mut v: Value = serde_json::from_str(&text()).unwrap();
    v["arcano"]["improviso"]["custoPorNivel"]["padrao"] = json!("1");
    assert!(parse_sheet_rules(&v.to_string()).is_err());
    // a validação das trilhas de XP segue: tirar uma que o motor chama pelo nome reprova
    let mut v: Value = serde_json::from_str(&text()).unwrap();
    v["xp"].as_object_mut().unwrap().shift_remove("arte");
    assert!(parse_sheet_rules(&v.to_string()).is_err());
    assert!(parse_rules(&v.to_string()).is_err());
}

#[test]
fn the_strain_numbers_are_the_ones_of_the_chapter() {
    let rules = load_strain(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")).unwrap();
    let chapter = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/chapters/acoes-resistir.md"),
    )
    .unwrap();
    assert!(chapter.contains(&format!(
        "<b>Desgaste</b>: cada degrau é <b>−{}d6</b> em todas as jogadas",
        rules.dice_per_step
    )));
    // a tabela: a última coluna é o teto
    let row = |start: &str| -> Vec<String> {
        let line = chapter.lines().find(|l| l.starts_with(start)).unwrap();
        line.trim_matches('|')
            .split('|')
            .map(|c| c.trim().to_owned())
            .collect()
    };
    assert_eq!(row("| Desgaste | 1").last(), Some(&rules.cap.to_string()));
    assert_eq!(
        row("| **Penalidade** | −").last(),
        Some(&format!(
            "−{}d6, e é o teto",
            rules.cap * rules.dice_per_step
        ))
    );
}
