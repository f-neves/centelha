//! Os arquivos `dados/criatura/<id>.json` contra o que a rota do site atual devolve
//! (`tests/parity/creature-files.json`, de `tools/parity/creature-files.mjs`): o mesmo texto, byte a
//! byte, para cada criatura.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

#[path = "../../../tools/parity/approved-creatures.rs"]
mod approved;

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use centelha_engine::bestiary_source::js_compact;
use centelha_web::site::creature_files::{CREATURE_DIR, creature_files, write_creature_files};
use leptos::serde_json::{self, Value};
use sha1::{Digest, Sha1};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn reference() -> Value {
    let text = std::fs::read_to_string(repo().join("tests/parity/creature-files.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn sha1_hex(text: &str) -> String {
    Sha1::digest(text.as_bytes())
        .iter()
        .fold(String::new(), |s, b| format!("{s}{b:02x}"))
}

fn reference_text<'a>(changes: &Value, id: &str, text: &'a str) -> Cow<'a, str> {
    let Some(change) = changes["creatures"].get(id) else {
        return Cow::Borrowed(text);
    };
    let mut card: Value = serde_json::from_str(text).unwrap();
    assert_eq!(js_compact(&card), text, "{id}: a escrita do JSON mudou");
    approved::restore(id, change, "route", &mut card);
    Cow::Owned(js_compact(&card))
}

#[test]
fn every_creature_file_is_the_text_the_current_site_serves() {
    let r = reference();
    let want = r["files"].as_array().unwrap();
    assert_eq!(want.len() as u64, r["count"].as_u64().unwrap());
    let got = creature_files(&repo().join("content")).unwrap();
    assert_eq!(got.len(), want.len());
    let changes: Value = serde_json::from_str(approved::CHANGES).unwrap();
    let mut wrong = Vec::new();
    for ((id, text), w) in got.iter().zip(want) {
        assert_eq!(id, w["id"].as_str().unwrap(), "a ordem");
        let text = reference_text(&changes, id, text);
        if text.len() as u64 != w["bytes"].as_u64().unwrap() || sha1_hex(&text) != w["sha1"] {
            wrong.push(id.clone());
        }
    }
    assert!(
        wrong.is_empty(),
        "{} fora: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(10)]
    );

    // as três de amostra, o texto inteiro (a diferença, se houver, se vê aqui)
    for (id, text) in r["samples"].as_object().unwrap() {
        let mine = &got.iter().find(|(i, _)| i == id).unwrap().1;
        assert_eq!(
            reference_text(&changes, id, mine),
            text.as_str().unwrap(),
            "{id}"
        );
    }
}

#[test]
fn every_creature_file_has_its_editable_source() {
    for (id, text) in creature_files(&repo().join("content")).unwrap() {
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["id"], id.as_str());
        // o editor lê daqui a `edicao`: a fonte da criatura, com o mesmo id
        assert_eq!(v["edicao"]["id"], id.as_str(), "{id}: sem a fonte editável");
        assert!(v["treino"]["primarias"].is_array(), "{id}");
    }
}

#[test]
fn the_files_are_written_where_the_editor_asks_for_them() {
    let out = std::env::temp_dir().join(format!("centelha-criatura-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let n = write_creature_files(&repo().join("content"), &out).unwrap();
    let dir = out.join(CREATURE_DIR);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), n);
    let first = std::fs::read_to_string(dir.join("aasimar.json")).unwrap();
    assert!(
        first.starts_with("{\"edicao\":{\"id\":\"aasimar\""),
        "{}",
        &first[..60]
    );
    let _ = std::fs::remove_dir_all(&out);
}

/// Diagnóstico: com `CONTENT_DIR` (um `content/` de outra cópia) e `CREATURE_OUT` (uma pasta), grava
/// todos os arquivos, para conferir contra o `dist` do site atual daquela cópia.
#[test]
#[ignore = "diagnóstico: grava os arquivos de outro content/ em CREATURE_OUT"]
fn dump_all() {
    let content = PathBuf::from(std::env::var("CONTENT_DIR").unwrap());
    let out = PathBuf::from(std::env::var("CREATURE_OUT").unwrap());
    write_creature_files(&content, &out).unwrap();
}
