//! A ordem dos nomes da ficha sai de um lugar só (`centelha_web::sort::sort_names`):
//! nos catálogos de hoje, ela é a ordem que a ficha do site atual mostra,
//! grupo a grupo (`tests/sheet-name-order.json`, gerado da página do site atual
//! por `tools/site/sheet-name-order.mjs`). E o gerador, que gasta os ids do
//! glossário nessa ordem, lista os nomes igual.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_web::site::sheet_page::{island_texts, load_data};
use centelha_web::sort::sort_names;
use leptos::serde_json::{self, Value};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn reference() -> Value {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sheet-name-order.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

/// O catálogo `file` de `content/data`, como (grupo, nome), na ordem do arquivo.
fn catalog(file: &str, keep: impl Fn(&Value) -> bool) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(repo().join("content/data").join(file)).unwrap();
    let list: Value = serde_json::from_str(&text).unwrap();
    list.as_array()
        .unwrap()
        .iter()
        .filter(|x| keep(x))
        .map(|x| {
            let s = |k: &str| x[k].as_str().unwrap_or_default().to_owned();
            (s("grupo"), s("nome"))
        })
        .collect()
}

/// Para cada grupo da referência: os nomes do catálogo naquele grupo, de
/// trás para a frente (para a ordem do arquivo não ajudar), ordenados pela
/// chave compartilhada, são os da página do site atual.
fn check(list: &str, items: &[(String, String)], groups: &[(&str, &str)]) -> usize {
    let reference = reference();
    let want = reference[list].as_array().unwrap();
    let mut checked = 0;
    for w in want {
        let title = w["group"].as_str().unwrap();
        let key = groups
            .iter()
            .find(|(_, t)| *t == title)
            .unwrap_or_else(|| panic!("{list}: grupo {title} sem chave"))
            .0;
        let mut names: Vec<&str> = items
            .iter()
            .filter(|(g, _)| g == key)
            .map(|(_, n)| n.as_str())
            .rev()
            .collect();
        sort_names(&mut names, |n| n);
        let want: Vec<&str> = w["names"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap())
            .collect();
        assert_eq!(names, want, "{list}, {title}");
        checked += want.len();
    }
    checked
}

const SKILL_GROUPS: [(&str, &str); 5] = [
    ("combate", "Combate"),
    ("fisica", "Físicas"),
    ("social", "Sociais"),
    ("saber", "Saber"),
    ("tecnica", "Técnicas"),
];

const SECONDARY_GROUPS: [(&str, &str); 7] = [
    ("corpo", "Corpo"),
    ("sociais", "Sociais"),
    ("conhecimento", "Conhecimento"),
    ("oficio", "Ofício"),
    ("expressao", "Expressão"),
    ("subterfugio", "Subterfúgio"),
    ("interior", "Interior"),
];

fn primary(h: &Value) -> bool {
    h.get("secundaria")
        .is_none_or(|v| v.is_null() || *v == Value::Bool(false))
}

#[test]
fn the_shared_key_orders_the_names_as_the_source_page() {
    let skills = check(
        "skills",
        &catalog("habilidades.json", primary),
        &SKILL_GROUPS,
    );
    let secondary = check(
        "secondary",
        &catalog("habilidades-secundarias.json", |_| true),
        &SECONDARY_GROUPS,
    );
    assert!(skills >= 24, "só {skills} Habilidades");
    assert!(secondary >= 60, "só {secondary} Secundárias");
}

#[test]
fn the_generator_lists_the_names_in_the_page_order() {
    let data = load_data(&repo().join("content")).unwrap();
    let texts = island_texts(&data);
    let reference = reference();
    for (root, list) in [("skills", "skills"), ("secondary", "secondary")] {
        let got: Vec<&str> = texts
            .iter()
            .find(|t| t.root == root)
            .unwrap()
            .pieces
            .iter()
            .map(|p| p.text.as_str())
            .collect();
        let want: Vec<&str> = reference[list]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["names"].as_array().unwrap())
            .map(|n| n.as_str().unwrap())
            .collect();
        assert_eq!(got, want, "{root}");
    }
}
