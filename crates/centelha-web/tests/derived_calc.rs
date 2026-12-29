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

use centelha_engine::sheet::{
    Catalog, CraftChoice, SheetTables, courtship, craft_rows, derived_terms, sheet_fall,
};
use centelha_web::derived_calc::{
    courtship_row, craft_html, derived_rows, fall_html, landing_text,
};
use leptos::serde_json::{self, Value, json};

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

#[test]
fn the_fall_and_the_courtship_say_the_sum() {
    let t = tables();
    let sheet = json!({
        "raca": "meio-orc", "centelha": 3,
        "attrs": { "destreza": 2, "vigor": 5 },
        "skills": { "atletismo": 2 }, "skills2": { "ginastica": 4 },
        "equip": { "armaduras": [{ "base": "gambeson", "vestida": true }] },
    });
    let f = sheet_fall(&t, &sheet);
    assert_eq!(
        landing_text(&f),
        (
            "4d6 + 9".to_owned(),
            "(Vigor 5 + Ginástica 4)÷2 = 4d6 + 2 (soma ímpar) + Atletismo 2 + Centelha 6 − 1 (Armadura)"
                .to_owned()
        )
    );
    let html = fall_html(&f);
    assert!(html.contains("<tr><td>7 m</td><td>10</td><td>3d6</td></tr>"));
    assert!(html.contains("A Centelha tira 6 do dano."));
    let (label, value, calc) = courtship_row(&courtship(&t, &sheet).unwrap());
    assert_eq!(
        (label, value.as_str(), calc.as_str()),
        (
            "Intervalo do cortejo",
            "4 dias",
            "8 dias × 0,5 (longevidade da Raça) = 4"
        )
    );
    // ficha vazia: nada de Centelha nem de cortejo
    let empty = json!({});
    assert!(!fall_html(&sheet_fall(&t, &empty)).contains("Centelha"));
    assert!(courtship(&t, &empty).is_none());
}

#[test]
fn the_crafting_rows_say_the_time_and_why_a_piece_is_out_of_reach() {
    let d = centelha_data::craft::load_craft(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content"),
    )
    .unwrap();
    let smith = json!({ "attrs": { "destreza": 3 }, "skills2": { "ferreiro": 3 } });
    let html =
        |sheet: &Value| craft_html(&craft_rows(&tables(), &d, sheet, &CraftChoice::default()));
    let (done, out) = html(&smith);
    for row in [
        "<tr><td>Ferradura, corrente, grampo</td><td>1</td><td>4</td><td>9</td><td>1 h</td></tr>",
        "<tr><td>Espada, machado de guerra, arma marcial</td><td>3</td><td>7</td><td>9</td><td>11 dias</td></tr>",
        "<tr><td>Cota de malha</td><td>2</td><td>8</td><td>9</td><td>14 semanas</td></tr>",
    ] {
        assert!(done.contains(row), "{row}");
    }
    assert!(out.contains("<li>Placa de munição: pede 4 no ofício ou Ofícios Gerais 9</li>"));
    assert!(out.contains("<li>Lamelar: a média 9 não passa da Dificuldade 9</li>"));
    assert_eq!(html(&json!({})), (String::new(), String::new()));
    // pela via de Ofícios Gerais, o Requisito é o dele, e a Dificuldade sobe 2
    let handyman = json!({ "attrs": { "destreza": 4 }, "skills": { "oficios-gerais": 6 } });
    let row = "<tr><td>Espada, machado de guerra, arma marcial</td><td>6 (Gerais)</td><td>9</td><td>15</td><td>3,5 dias</td></tr>";
    assert!(html(&handyman).0.contains(row), "{}", html(&handyman).0);
}
