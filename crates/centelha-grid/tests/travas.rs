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
    // `f32` e `f64` também valem como sufixo de literal (`1.0f64`, `2.5_f64`): aí o que vem antes é dígito ou `_`
    let suffix = word.starts_with('f');
    line.match_indices(word).any(|(i, _)| {
        let before = line[..i].chars().next_back();
        let after = line[i + word.len()..].chars().next();
        let starts = match before {
            None => true,
            Some(c) => !is_word_char(c) || (suffix && (c.is_ascii_digit() || c == '_')),
        };
        starts && !after.is_some_and(is_word_char)
    })
}

/// Um literal de ponto flutuante sem o nome do tipo (`1.5`, `2.`, `1e5`), que o compilador infere como `f64`.
/// Fora de texto entre aspas; `0..10` (intervalo) e `1.max(2)` (método) não contam.
fn has_float_literal(line: &str) -> bool {
    let mut in_str = false;
    let chars: Vec<char> = line.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c == '"' {
            in_str = !in_str;
            continue;
        }
        if in_str || !c.is_ascii_digit() {
            continue;
        }
        let prev = i.checked_sub(1).and_then(|k| chars.get(k)).copied();
        if prev.is_some_and(|p| is_word_char(p) && !p.is_ascii_digit()) {
            continue; // dígito dentro de um nome (x1, f64)
        }
        let next = chars.get(i + 1).copied();
        let after = chars.get(i + 2).copied();
        let dot = next == Some('.')
            && !after.is_some_and(|a| a == '.' || a.is_ascii_alphabetic() || a == '_');
        let exp = matches!(next, Some('e' | 'E'))
            && after.is_some_and(|a| a.is_ascii_digit() || a == '-' || a == '+');
        if dot || exp {
            return true;
        }
    }
    false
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
            if has_float_literal(code) {
                found.push(format!("{name}:{}: literal de ponto flutuante", n + 1));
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
    assert!(
        has_word("let x = 1.0f64;", "f64"),
        "sufixo grudado no literal"
    );
    assert!(has_word("let x = 2.5_f64;", "f64"), "sufixo com sublinhado");
    assert!(has_word("let x = 3f32;", "f32"));
    assert!(!has_word("let f64x = 1;", "f64"));
    assert!(has_float_literal("let custo = 1.5;"), "literal inferido");
    assert!(has_float_literal("let x = 2.;"));
    assert!(has_float_literal("let x = 1e5;"));
    assert!(!has_float_literal("for i in 0..10 {"));
    assert!(!has_float_literal("let m = 1.max(2);"));
    assert!(!has_float_literal("let x1 = 3;"));
    assert!(!has_float_literal("let s = \"1.5 m\";"));
}
