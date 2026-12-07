//! As contas da ficha dão o mesmo resultado com as tabelas montadas pelo `Rules`
//! completo e pelo JSON enxuto que o gerador escreve na página (o que a ilha lê):
//! se a ilha precisar de um campo que o `SheetRules` não tem, a conta muda e o
//! teste reprova. Sobre as 294 fichas da referência de paridade e os valores de
//! Força das tabelas de erguer e de arremesso.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{
    Catalog, SheetTables, combat_panel_from_catalog, combat_summary, load_bands, overhead_lift,
    sheet_numbers_read, sheet_summary_read, throw_cap, throw_table_weights,
};
use common::{read_reference, repo};
use serde_json::Value;

fn read(name: &str) -> String {
    std::fs::read_to_string(repo().join("content/data").join(name)).unwrap()
}

/// As tabelas com as regras completas (`full`) ou lidas do JSON enxuto da página.
fn tables(lean: bool) -> SheetTables {
    let content = repo().join("content");
    let rules = centelha_data::load_rules(&content).unwrap();
    let sheet = if lean {
        let json = centelha_data::sheet_rules_json(&rules.sheet).unwrap();
        centelha_data::parse_sheet_rules(&json).unwrap()
    } else {
        rules.sheet.clone()
    };
    SheetTables::new(
        sheet,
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
fn the_sheet_numbers_and_summaries_are_the_same_with_the_lean_rules() {
    let full = tables(false);
    let lean = tables(true);
    let reference = read_reference("sheet-editor.json");
    let extras: Value = serde_json::from_str(&read("armas-extras.json")).unwrap();
    let inputs = reference["inputs"].as_object().unwrap();
    assert!(inputs.len() > 200, "só {} fichas", inputs.len());
    for (name, input) in inputs {
        let sheet = &input["ficha"];
        assert_eq!(
            sheet_numbers_read(&lean, sheet),
            sheet_numbers_read(&full, sheet),
            "números de {name}"
        );
        assert_eq!(
            sheet_summary_read(&lean, sheet),
            sheet_summary_read(&full, sheet),
            "resumo de {name}"
        );
        assert_eq!(
            combat_summary(&lean, sheet),
            combat_summary(&full, sheet),
            "combate de {name}"
        );
        assert_eq!(
            combat_panel_from_catalog(&lean, &extras, sheet),
            combat_panel_from_catalog(&full, &extras, sheet),
            "painel de {name}"
        );
    }
}

#[test]
fn the_strength_tables_are_the_same_with_the_lean_rules() {
    let full = tables(false);
    let lean = tables(true);
    for max_kg in [
        5.0, 20.0, 60.0, 75.0, 100.0, 200.0, 400.0, 1_000.0, 5_000.0, 40_000.0,
    ] {
        assert_eq!(
            throw_table_weights(lean.rules(), max_kg),
            throw_table_weights(full.rules(), max_kg),
            "tabela de arremesso com {max_kg}"
        );
        assert_eq!(
            throw_cap(lean.rules(), max_kg),
            throw_cap(full.rules(), max_kg)
        );
        assert_eq!(
            overhead_lift(lean.rules(), max_kg),
            overhead_lift(full.rules(), max_kg)
        );
        assert_eq!(
            load_bands(lean.rules(), max_kg),
            load_bands(full.rules(), max_kg)
        );
    }
}
