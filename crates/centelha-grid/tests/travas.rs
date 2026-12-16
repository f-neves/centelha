//! As travas do motor: o código do crate não usa ponto flutuante nem tabelas de hash sem ordem.
//! Comentários não contam (a documentação pode citar o que é proibido).

use std::fs;
use std::path::Path;

const FORBIDDEN: [&str; 4] = ["f32", "f64", "HashMap", "HashSet"];

fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && let Ok(text) = fs::read_to_string(&path)
        {
            out.push((path.display().to_string(), text));
        }
    }
}

fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn has_word(line: &str, word: &str) -> bool {
    line.match_indices(word).any(|(i, _)| {
        let before = line[..i].chars().next_back();
        let after = line[i + word.len()..].chars().next();
        !before.is_some_and(is_word_char) && !after.is_some_and(is_word_char)
    })
}

#[test]
fn the_engine_has_no_floats_and_no_unordered_tables() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(!files.is_empty(), "nenhum arquivo em src/");
    let mut found = Vec::new();
    for (name, text) in &files {
        for (n, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for word in FORBIDDEN {
                if has_word(code, word) {
                    found.push(format!("{name}:{}: {word}", n + 1));
                }
            }
        }
    }
    assert!(found.is_empty(), "proibido no motor:\n{}", found.join("\n"));
}

#[test]
fn the_scan_finds_what_it_looks_for() {
    // controle: a varredura acha a palavra inteira e ignora pedaços de outra palavra
    assert!(has_word("let x: f64 = 1;", "f64"));
    assert!(has_word("use std::collections::HashMap;", "HashMap"));
    assert!(!has_word("let f640 = 1;", "f64"));
    assert!(!has_word("BTreeHashMapish", "HashMap"));
}
