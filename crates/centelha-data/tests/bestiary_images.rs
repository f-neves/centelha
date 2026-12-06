//! O índice das imagens do bestiário contra o TypeScript
//! (tests/parity/bestiary-images.json, de tools/parity/images.mjs) e contra
//! o conteúdo: cada criatura do índice existe no bestiário.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_data::bestiary_images::{DEFAULT_STYLE, MAX_CAROUSEL};
use centelha_data::{
    BestiaryImages, CreatureImage, CreatureImages, load_bestiary, load_bestiary_images,
};
use serde_json::{Value, json};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn image_json(i: &CreatureImage) -> Value {
    json!({
        "n": i.number, "arquivo": i.file, "mini": i.thumbnail,
        "sexo": i.sex.map(|s| s.id()), "legenda": i.caption, "estilo": i.style,
        "original": i.original,
    })
}

fn index_json(ix: &BestiaryImages) -> Value {
    let mut by_id = serde_json::Map::new();
    for id in ix.ids() {
        by_id.insert(
            id.to_owned(),
            Value::Array(ix.get(id).unwrap().iter().map(image_json).collect()),
        );
    }
    json!({"ids": ix.ids().collect::<Vec<_>>(), "indice": by_id})
}

fn summary(r: &CreatureImages) -> Value {
    json!({
        "itens": r.items.iter().map(image_json).collect::<Vec<_>>(),
        "todas": r.all.iter().map(image_json).collect::<Vec<_>>(),
        "total": r.total(),
    })
}

/// O `existe` do gerador: recusa o arquivo cujo primeiro `_<algarismos>` é par.
fn even_file(name: &str) -> bool {
    let Some(at) = name.find('_') else {
        return false;
    };
    let digits: String = name[at + 1..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse::<u64>().is_ok_and(|n| n % 2 == 0)
}

/// Um número como o gerador o grava: -0 vira o texto, o resto fica.
fn same(got: &Value, want: &Value) -> bool {
    match (got, want) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|((ka, va), (kb, vb))| ka == kb && same(va, vb))
        }
        (a, b) => a == b,
    }
}

#[test]
fn the_image_index_matches_typescript() {
    let text = std::fs::read_to_string(repo().join("tests/parity/bestiary-images.json")).unwrap();
    let r: Value = serde_json::from_str(&text).unwrap();
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let real = load_bestiary_images(&repo().join("content"));
    let mut checked = 0;
    for (i, c) in cases.iter().enumerate() {
        let name = c["fn"].as_str().unwrap();
        let a = c["args"].as_array().unwrap();
        let got = match name {
            "MAX_CARROSSEL" => json!(MAX_CAROUSEL),
            "ESTILO_PADRAO" => json!(DEFAULT_STYLE),
            "lerIndice" => index_json(&BestiaryImages::from_value(&a[0])),
            "imagensDe" => {
                let style = a[1].as_str().unwrap_or(DEFAULT_STYLE);
                let max = a[2].as_u64().map_or(MAX_CAROUSEL, |m| m as usize);
                let by_mode = |f: &str| match a[3].as_str() {
                    Some("par") => !even_file(f),
                    Some("mini") => !f.contains("_mini"),
                    _ => f.contains("_mini"),
                };
                let exists: &dyn Fn(&str) -> bool = &by_mode;
                let filter = a[3].is_string().then_some(exists);
                summary(&real.images_of(a[0].as_str().unwrap(), style, max, filter))
            }
            "imagensDeMalformado" => {
                let ix = BestiaryImages::from_value(&a[0]);
                summary(&ix.images_of(a[1].as_str().unwrap(), DEFAULT_STYLE, MAX_CAROUSEL, None))
            }
            other => panic!("função sem par no Rust: {other}"),
        };
        assert!(
            same(&got, &c["out"]),
            "caso {i} ({name} {}): Rust {got}, TypeScript {}",
            c["args"].to_string().chars().take(120).collect::<String>(),
            c["out"]
        );
        checked += 1;
    }
    println!("índice das imagens: {checked} casos, 0 diferenças");
}

/// O índice conversa com o bestiário: cada criatura dele existe, e os arquivos
/// seguem o nome `<id>_NN.webp` e `<id>_NN_mini.webp`. Os webp em si (150 MB,
/// `public/bestiario-galeria/` no site atual) ainda não vêm para `content/`.
#[test]
fn the_index_matches_the_bestiary() {
    let content = repo().join("content");
    let index = load_bestiary_images(&content);
    assert!(!index.is_empty());
    let ids: std::collections::HashSet<String> = load_bestiary(&content)
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    for id in index.ids() {
        assert!(ids.contains(id), "{id}: no índice e fora do bestiário");
        for img in index.get(id).unwrap() {
            let n = format!("{:02}", img.number);
            assert_eq!(img.file, format!("{id}_{n}.webp"));
            assert_eq!(img.thumbnail, format!("{id}_{n}_mini.webp"));
        }
    }
}
