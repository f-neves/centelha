//! O motor do editor do bestiário (`bestiary_editor::Editor`) sobre os blocos de dados que o gerador
//! escreve para a página `bestiario/editor/`: o que a tela vai chamar, com os blocos enxutos.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_web::bestiary_editor::{Editor, EditorData};
use centelha_web::site::editor_data::{EDITOR_DATA_IDS, load_data};
use leptos::serde_json::{self, Value};

fn content() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn editor() -> Editor {
    let blocks = load_data(&content()).unwrap();
    let ids: Vec<&str> = blocks.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, EDITOR_DATA_IDS);
    let t = |i: usize| blocks[i].1.as_str();
    Editor::load(&EditorData {
        rules: t(0),
        weapons: t(1),
        armors: t(2),
        shields: t(3),
        skills: t(4),
        techniques: t(5),
        arts: t(6),
        effects: t(7),
        element_vocab: t(8),
    })
    .unwrap()
}

fn source(id: &str) -> String {
    std::fs::read_to_string(content().join(format!("data/bestiario/{id}.json"))).unwrap()
}

#[test]
fn the_blocks_are_ready_for_a_script_tag() {
    let blocks = load_data(&content()).unwrap();
    assert_eq!(blocks.len(), 9);
    for (id, text) in &blocks {
        assert!(!text.contains("</"), "{id}");
        // o JSON de cada bloco lê-se (o `<\/` vale `</`)
        serde_json::from_str::<Value>(text).unwrap_or_else(|e| panic!("{id}: {e}"));
    }
}

#[test]
fn a_new_creature_is_a_valid_draft_and_not_yet_a_complete_source() {
    let e = editor();
    let new = Editor::new_creature();
    assert_eq!(
        Editor::gaps(&new).unwrap(),
        ["fisiologia", "comportamento", "descricao"]
    );
    assert!(Editor::placeholders(&new).unwrap().contains("(falta)"));
    // o rascunho passa; a fonte completa e a exportação pedem os três textos
    e.validate(&new, true).unwrap();
    let problems = e.validate(&new, false).unwrap_err();
    assert!(
        problems.iter().any(|p| p.path == "fisiologia"),
        "{problems:?}"
    );
    assert!(e.export(&new).is_err());
    // a prévia calcula mesmo com os textos faltando
    let preview: Value = serde_json::from_str(&e.preview(&new).unwrap()).unwrap();
    assert!(preview["defesa"].is_object() || preview["defesa"].is_number());
    assert!(e.card(&new).is_ok());
}

#[test]
fn a_real_source_validates_exports_and_rolls_its_attack() {
    let e = editor();
    let text = source("arconte-trombeta");
    let ok: Value = serde_json::from_str(&e.validate(&text, false).unwrap()).unwrap();
    assert_eq!(ok["id"], "arconte-trombeta");
    assert!(e.export(&text).unwrap().contains("\"arconte-trombeta\""));
    let roll = e.attack(&text, "Montante").unwrap();
    assert!(!roll.pool.is_empty() && !roll.damage.is_empty(), "{roll:?}");
    assert!(e.attack(&text, "Não existe").is_err());
    let card: Value = serde_json::from_str(&e.card(&text).unwrap()).unwrap();
    assert_eq!(card["id"], "arconte-trombeta");
}

#[test]
fn a_broken_source_says_where() {
    let e = editor();
    let mut v: Value = serde_json::from_str(&source("aasimar")).unwrap();
    v["ameaca"] = Value::from("alta");
    let problems = e.validate(&v.to_string(), false).unwrap_err();
    assert!(problems.iter().any(|p| p.path == "ameaca"), "{problems:?}");
    // o que não é JSON também volta como problema
    assert!(e.validate("{", false).is_err());
    assert!(Editor::gaps("{").is_err());
}
