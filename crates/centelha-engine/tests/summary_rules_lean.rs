//! O resumo da ficha (`sheet_summary_read`) dá o mesmo resultado com as tabelas montadas pelo `Rules` completo e
//! pelo `SummaryRules` (o JSON enxuto do card): se o resumo passar a precisar de um campo que o `SummaryRules` não
//! tem, o resultado muda e o teste reprova. Sobre as fichas da referência de paridade.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{Catalog, SheetTables, sheet_summary_read};
use common::{read_reference, repo};

fn read(name: &str) -> String {
    std::fs::read_to_string(repo().join("content/data").join(name)).unwrap()
}

fn tables(lean: bool) -> SheetTables {
    let content = repo().join("content");
    let rules = centelha_data::load_rules(&content).unwrap();
    let sheet = if lean {
        let json = centelha_data::summary_rules_json(&rules.sheet).unwrap();
        centelha_data::parse_summary_rules(&json).unwrap()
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
fn the_summary_is_the_same_with_the_summary_rules() {
    let full = tables(false);
    let lean = tables(true);
    let reference = read_reference("sheet-editor.json");
    let inputs = reference["inputs"].as_object().unwrap();
    assert!(inputs.len() > 200, "só {} fichas", inputs.len());
    for (name, input) in inputs {
        let sheet = &input["ficha"];
        assert_eq!(
            sheet_summary_read(&lean, sheet),
            sheet_summary_read(&full, sheet),
            "resumo de {name}"
        );
    }
}
