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

/// O código sem comentários (de linha e de bloco, aninhados), sem o conteúdo de textos (`"..."`, `b"..."`,
/// `r#"..."#`) e sem caracteres entre aspas simples (`'"'`, `b'"'`). O que sai vira espaço; as quebras de linha
/// ficam, para a varredura apontar a linha certa. Rótulos de tempo de vida (`'a`) ficam como estão.
fn code_only(src: &str) -> String {
    let c: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let blank = |out: &mut String, ch: char| out.push(if ch == '\n' { '\n' } else { ' ' });
    // o `r` de um texto cru pode vir depois de `b` ou `c` (br#"..."#, cr"..."); fora isso, faz parte de um nome
    let word_at = |k: usize| c.get(k).copied().is_some_and(is_word_char);
    let word_before = |i: usize| {
        i > 0
            && word_at(i - 1)
            && !(matches!(c.get(i - 1), Some('b' | 'c')) && (i < 2 || !word_at(i - 2)))
    };
    let mut i = 0;
    while let Some(&ch) = c.get(i) {
        let next = c.get(i + 1).copied();
        if ch == '/' && next == Some('/') {
            while let Some(&k) = c.get(i) {
                if k == '\n' {
                    break;
                }
                blank(&mut out, k);
                i += 1;
            }
        } else if ch == '/' && next == Some('*') {
            let mut depth = 0;
            while let Some(&k) = c.get(i) {
                let n = c.get(i + 1).copied();
                if k == '/' && n == Some('*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if k == '*' && n == Some('/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    blank(&mut out, k);
                    i += 1;
                }
            }
        } else if ch == 'r' && !word_before(i) && matches!(next, Some('"' | '#')) && {
            let mut j = i + 1;
            while c.get(j) == Some(&'#') {
                j += 1;
            }
            c.get(j) == Some(&'"')
        } {
            // texto cru: r"...", r#"..."#
            let mut hashes = 0;
            i += 1;
            while c.get(i) == Some(&'#') {
                hashes += 1;
                i += 1;
            }
            out.push_str(&" ".repeat(hashes + 2));
            i += 1;
            while let Some(&k) = c.get(i) {
                if k == '"' && (1..=hashes).all(|h| c.get(i + h) == Some(&'#')) {
                    out.push_str(&" ".repeat(hashes + 1));
                    i += hashes + 1;
                    break;
                }
                blank(&mut out, k);
                i += 1;
            }
        } else if ch == '"' {
            out.push(' ');
            i += 1;
            while let Some(&k) = c.get(i) {
                if k == '\\' {
                    out.push(' ');
                    if let Some(&e) = c.get(i + 1) {
                        blank(&mut out, e);
                    }
                    i += 2;
                    continue;
                }
                blank(&mut out, k);
                i += 1;
                if k == '"' {
                    break;
                }
            }
        } else if ch == '\'' && (next == Some('\\') || c.get(i + 2) == Some(&'\'')) {
            // caractere: '"', '\'', '\u{22}'; um rótulo ('a) não fecha logo depois
            out.push(' ');
            i += 1;
            if c.get(i) == Some(&'\\') {
                out.push_str("  ");
                i += 2;
            }
            while let Some(&k) = c.get(i) {
                blank(&mut out, k);
                i += 1;
                if k == '\'' {
                    break;
                }
            }
        } else {
            out.push(ch);
            i += 1;
        }
    }
    out
}

/// Um literal de ponto flutuante sem o nome do tipo (`1.5`, `2.`, `1e5`), que o compilador infere como `f64`,
/// numa linha já sem comentários nem textos. Não contam: intervalo (`0..10`), método (`1.max(2)`), campo de
/// tupla (`x.0.1`), hexadecimal, octal e binário (`0x10e5`) e dígitos dentro de um nome (`y12e3`).
fn has_float_literal(line: &str) -> bool {
    let c: Vec<char> = line.chars().collect();
    let mut i = 0;
    while let Some(&ch) = c.get(i) {
        if is_word_char(ch) && !ch.is_ascii_digit() {
            // um nome inteiro, com os dígitos dele
            while c.get(i).copied().is_some_and(is_word_char) {
                i += 1;
            }
            continue;
        }
        if !ch.is_ascii_digit() {
            i += 1;
            continue;
        }
        // campo de tupla (x.0); depois de `..` (intervalo) é número de verdade
        let after_dot =
            i > 0 && c.get(i - 1) == Some(&'.') && (i < 2 || c.get(i - 2) != Some(&'.'));
        let start = i;
        if ch == '0' && matches!(c.get(i + 1), Some('x' | 'o' | 'b')) {
            i += 2;
            while c.get(i).copied().is_some_and(is_word_char) {
                i += 1;
            }
            continue;
        }
        while c.get(i).is_some_and(|k| k.is_ascii_digit() || *k == '_') {
            i += 1;
        }
        let mut float = false;
        if c.get(i) == Some(&'.') && !after_dot {
            let n = c.get(i + 1).copied();
            if !n.is_some_and(|k| k == '.' || k == '_' || k.is_alphabetic()) {
                float = true;
            }
        }
        if !after_dot && matches!(c.get(i), Some('e' | 'E')) {
            let mut j = i + 1;
            if matches!(c.get(j), Some('+' | '-')) {
                j += 1;
            }
            while c.get(j) == Some(&'_') {
                j += 1;
            }
            float |= c.get(j).is_some_and(char::is_ascii_digit);
        }
        if float {
            return true;
        }
        // o resto do literal (sufixo de tipo) ou o campo de tupla seguinte
        while c.get(i).copied().is_some_and(is_word_char) {
            i += 1;
        }
        debug_assert!(i > start);
    }
    false
}

/// A varredura de um arquivo inteiro: as linhas com palavra proibida ou com literal de ponto flutuante.
fn scan(name: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for (n, code) in code_only(text).lines().enumerate() {
        for word in FORBIDDEN {
            if has_word(code, word) {
                found.push(format!("{name}:{}: {word}", n + 1));
            }
        }
        if has_float_literal(code) {
            found.push(format!("{name}:{}: literal de ponto flutuante", n + 1));
        }
    }
    found
}

#[test]
fn the_engine_has_no_floats_and_no_unordered_tables() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    assert!(!files.is_empty(), "nenhum arquivo em src/");
    let found: Vec<String> = files
        .iter()
        .flat_map(|(name, text)| scan(name, text))
        .collect();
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
    assert!(has_float_literal("let x = 1_000.5;"));
    assert!(!has_float_literal("for i in 0..10 {"));
    assert!(!has_float_literal("let m = 1.max(2);"));
    assert!(!has_float_literal("let x1 = 3;"));
    assert!(!has_float_literal("let n = 10usize;"), "sufixo com e");
    assert!(
        !has_float_literal("let v = x.0.1;"),
        "campo de tupla aninhado"
    );
    assert!(!has_float_literal("let h = 0x10e5;"), "hexadecimal");
    assert!(
        has_float_literal("let v = [0..2.5];"),
        "depois de um intervalo"
    );
    assert!(has_float_literal("let v = ..1.5;"));
    assert!(!has_float_literal("let y12e3 = 1;"), "nome com dígitos");
    // a varredura do arquivo inteiro: comentários e textos não contam, mas o código depois deles conta
    let one = |src: &str| scan("x.rs", src);
    assert!(one("let s = \"1.5 m\";").is_empty(), "texto");
    assert!(
        one("let a = 1; /* 1.5 */ let b = 2;").is_empty(),
        "comentário de bloco"
    );
    assert!(
        one("/* 1.5\n f64 */ let b = 2;").is_empty(),
        "comentário de bloco em duas linhas"
    );
    assert!(one("let r = r#\"2.5 \"f64\" \"#;").is_empty(), "texto cru");
    assert!(one("fn f<'a>(x: &'a str) {}").is_empty(), "tempo de vida");
    assert!(
        one("let r = br#\"a \"1.5\" b\"#;").is_empty(),
        "texto cru de bytes"
    );
    assert!(one("let r = cr\"1.5\";").is_empty());
    assert!(one("let r = c\"1.5\";").is_empty());
    assert_eq!(
        one("let bar = 1; let z = 1.5;").len(),
        1,
        "nome terminado em r não abre texto cru"
    );
    assert_eq!(
        one("let q = b'\"'; let z = 1.5;").len(),
        1,
        "aspas entre aspas simples"
    );
    assert_eq!(one("let q = '\"'; let z = 1.5;").len(), 1);
    assert_eq!(
        one("let s = \"a\\\"b\"; let z = 1.5;").len(),
        1,
        "aspas escapadas"
    );
    assert_eq!(one("let a = 1; /* x */ let z: f64 = 0;").len(), 1);
    assert_eq!(
        one("/* a */\nlet z = 1.5;"),
        vec!["x.rs:2: literal de ponto flutuante".to_string()]
    );
}
