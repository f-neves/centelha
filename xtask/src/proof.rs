//! A feature `prova` só acrescenta: o pacote de prova tem todo o código do publicado, mais o que é só das provas. A
//! garantia vem daqui. Ela só pode aparecer nos lugares da lista, da forma da lista; todo o resto é recusado, também o que
//! esta conferência não entende. Um `cfg` que tirasse ou trocasse código com ela, ou uma feature a mais ligada por ela,
//! faria a Prova 2 rodar outra tela que não a publicada.
//!
//! Fica de fora, e é a revisão de cada PR que confere: o que está dentro dos arquivos que só as provas compilam, o
//! conteúdo sob o `cfg` nos lugares da lista, e a evasão deliberada (o nome escrito com escape, `"prov\u{61}"`).

use std::path::Path;

/// Onde a feature pode aparecer no código, e quantas vezes.
const PLACES: &[(&str, usize)] = &[
    // o módulo do servidor de mentira e o `pub use` dele
    ("crates/centelha-grid-view/src/mesa.rs", 2),
    // o módulo que abre o combate de teste
    ("crates/centelha-grid-view/src/web/mesa.rs", 1),
    // a chamada dele, antes de abrir o combate de verdade
    ("crates/centelha-mesa-combate/src/browser.rs", 1),
    // o hash da vista do jogador: a função e a chamada dela
    ("crates/centelha-grid-view/src/web/player.rs", 2),
];
/// As formas aceitas no código, sem os espaços.
const FORMS: &[&str] = &[
    "#[cfg(feature=\"prova\")]",
    "#[cfg(any(test,feature=\"prova\"))]",
];
/// As linhas dos `Cargo.toml` que falam da feature: o arquivo, a seção e a linha inteira, sem os espaços. Cada uma
/// aparece uma vez, e nenhuma outra linha de manifesto nenhum fala dela.
const LINES: &[(&str, &str, &str)] = &[
    (
        "crates/centelha-grid-view/Cargo.toml",
        "[features]",
        "prova=[]",
    ),
    (
        "crates/centelha-mesa-combate/Cargo.toml",
        "[features]",
        "prova=[\"centelha-grid-view/prova\"]",
    ),
    (
        "crates/centelha-mesa-jogador/Cargo.toml",
        "[features]",
        "prova=[\"centelha-grid-view/prova\"]",
    ),
    // os testes da rede usam o servidor de mentira
    (
        "crates/centelha-mesa-combate/Cargo.toml",
        "[dev-dependencies]",
        "centelha-grid-view={path=\"../centelha-grid-view\",features=[\"prova\"]}",
    ),
];

fn flat(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

/// O que está errado num `Cargo.toml` (`rel`, com barras).
fn manifest_problems(rel: &str, text: &str) -> Vec<String> {
    let mut section = String::new();
    let mut found = Vec::new();
    let mut seen: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        // a aspa simples também abre texto no TOML
        let line = flat(line).replace('\'', "\"");
        if line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') {
            section.clone_from(&line);
        }
        let speaks = line.contains("\"prova\"")
            || line.contains("/prova\"")
            || line.contains("prova=")
            || line.contains("prova.");
        if speaks {
            seen.push((section.clone(), line));
        }
    }
    let want: Vec<(&str, &str)> = LINES
        .iter()
        .filter(|(f, _, _)| *f == rel)
        .map(|&(_, s, l)| (s, l))
        .collect();
    for (section, line) in &seen {
        if !want.contains(&(section, line)) {
            found.push(format!(
                "{rel}: {line} em {section} não está na lista de xtask/src/proof.rs"
            ));
        }
    }
    for (section, line) in want {
        let n = seen
            .iter()
            .filter(|(s, l)| s == section && l == line)
            .count();
        if n != 1 {
            found.push(format!(
                "{rel}: esperava {line} uma vez em {section}, e aparece {n}"
            ));
        }
    }
    found
}

/// O que está errado num arquivo de código.
fn source_problems(rel: &str, text: &str) -> Vec<String> {
    let flat = flat(text);
    let mut found = Vec::new();
    if flat.contains("CARGO_FEATURE_PROVA") {
        found.push(format!("{rel}: a feature `prova` lida pelo ambiente"));
    }
    // o nome entre aspas, em qualquer escrita (`r"prova"`, `r#"prova"#`, com comentário no meio, dentro de uma macro)
    let uses = flat.matches("\"prova\"").count();
    let good: usize = FORMS.iter().map(|f| flat.matches(f).count()).sum();
    if uses != good {
        found.push(format!(
            "{rel}: a feature `prova` só pode acrescentar um item: use #[cfg(feature = \"prova\")], sem negar nem combinar"
        ));
    }
    let want = PLACES
        .iter()
        .find(|(p, _)| *p == rel)
        .map_or(0, |(_, n)| *n);
    if uses != want {
        found.push(format!(
            "{rel}: a feature `prova` aparece {uses} vez(es), e a lista de xtask/src/proof.rs diz {want}"
        ));
    }
    found
}

/// O comprovante de que a conferência passou: só [`check`] o faz, e a montagem dos pacotes o exige (`site.rs`). Tirar a
/// chamada de lá não compila.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Checked(());

/// Confere o `Cargo.toml` da raiz e todos os `.rs` e `Cargo.toml` de `crates/`.
pub(crate) fn check(root: &Path) -> Result<Checked, String> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    let mut files = vec![root.join("Cargo.toml")];
    let mut stack = vec![root.join("crates")];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
            if path.is_dir() {
                if path.file_name().is_none_or(|n| n != "target") {
                    stack.push(path);
                }
            } else if path.extension().is_some_and(|e| e == "rs")
                || path.file_name().is_some_and(|n| n == "Cargo.toml")
            {
                files.push(path);
            }
        }
    }
    for path in files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        found.extend(if path.extension().is_some_and(|e| e == "toml") {
            manifest_problems(&rel, &text)
        } else {
            source_problems(&rel, &text)
        });
        seen.push(rel);
    }
    let listed = PLACES
        .iter()
        .map(|(p, _)| *p)
        .chain(LINES.iter().map(|(p, _, _)| *p));
    for place in listed {
        if !seen.iter().any(|s| s == place) {
            found.push(format!(
                "{place}: não existe, e está na lista de xtask/src/proof.rs"
            ));
        }
    }
    found.sort();
    found.dedup();
    if found.is_empty() {
        Ok(Checked(()))
    } else {
        Err(found.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = "crates/centelha-mesa-combate/src/browser.rs";
    const GOOD: &str = "#[cfg(feature = \"prova\")]\nif opened() {}\n";
    const VIEW: &str = "crates/centelha-grid-view/Cargo.toml";
    const COMBAT: &str = "crates/centelha-mesa-combate/Cargo.toml";
    const PLAYER: &str = "crates/centelha-mesa-jogador/Cargo.toml";

    /// O arquivo de código, ou o manifesto, passa sem nada a dizer.
    fn code_ok(rel: &str, text: &str) -> bool {
        source_problems(rel, text).is_empty()
    }

    fn manifest_ok(rel: &str, text: &str) -> bool {
        manifest_problems(rel, text).is_empty()
    }

    #[test]
    fn the_repo_only_adds_with_the_proof_feature() {
        check(&crate::site::repo_root()).unwrap();
    }

    #[test]
    fn a_planted_use_that_removes_or_changes_code_is_refused() {
        assert_eq!(source_problems(HERE, GOOD), Vec::<String>::new());
        for bad in [
            "#[cfg(not(feature = \"prova\"))]",
            "#[cfg( not( feature=\"prova\" ) )]",
            "#[cfg(all(not(test), not(feature = \"prova\")))]",
            "#[cfg(any(feature = \"prova\", feature = \"web\"))]",
            "#![cfg(feature = \"prova\")]",
            "#[cfg_attr(feature = \"prova\", allow(dead_code))]",
            "if cfg!(feature = \"prova\") { 1 } else { 2 }",
            "cfg_select! { feature = \"prova\" => { a() } _ => { b() } }",
            // o nome em outras escritas
            "#[cfg(not(feature = r\"prova\"))]",
            "#[cfg(not(feature = r#\"prova\"#))]",
            "#[cfg(not(feature = /* */ \"prova\"))]",
            "#[cfg(not(feature = // aqui\n \"prova\"))]",
            "macro_rules! m { ($f:literal) => { #[cfg(not(feature = $f))] fn a() {} } } m!(\"prova\");",
        ] {
            // sozinho, no lugar do uso certo, e escondido ao lado dele
            assert!(!code_ok("crates/x/src/lib.rs", bad), "{bad}");
            assert!(!code_ok(HERE, bad), "{bad}");
            assert!(!code_ok(HERE, &format!("{GOOD}{bad}")), "{bad}");
        }
        assert!(!code_ok(
            "crates/x/build.rs",
            "env!(\"CARGO_FEATURE_PROVA\")"
        ));
    }

    #[test]
    fn a_place_out_of_the_list_and_one_use_too_many_are_refused() {
        let lib = "crates/centelha-grid/src/lib.rs";
        assert!(!code_ok(lib, GOOD));
        assert!(!code_ok(HERE, &GOOD.repeat(2)));
        assert!(!code_ok(HERE, ""));
        assert!(code_ok(lib, "fn a() {} // a prova de que"));
    }

    /// O manifesto com as linhas da lista e, no lugar da primeira que é `from`, `to`.
    fn manifest(rel: &str, from: &str, to: &str) -> String {
        let mut out = String::from("[package]\ndescription = \"a prova 2\"\n");
        for (_, section, line) in LINES.iter().filter(|(f, _, _)| *f == rel) {
            let line = if *line == from { to } else { line };
            for part in [section, "\n# comentário da prova = \"prova\"\n", line, "\n"] {
                out.push_str(part);
            }
        }
        out
    }

    #[test]
    fn a_manifest_that_turns_on_anything_else_is_refused() {
        for rel in [VIEW, COMBAT, PLAYER] {
            assert_eq!(
                manifest_problems(rel, &manifest(rel, "", "")),
                Vec::<String>::new()
            );
            assert!(!manifest_ok(rel, ""), "sem as linhas");
            let twice = manifest(rel, "", "").repeat(2);
            assert!(!manifest_ok(rel, &twice));
        }
        let (view, combat) = (LINES[0].2, LINES[1].2);
        for (rel, line, bad) in [
            (VIEW, view, "prova = [\"glam\"]"),
            (VIEW, view, "prova = [\"dep:glam\"]"),
            (VIEW, view, "prova = [\"so_prova\"]\nso_prova = []"),
            (VIEW, view, "prova = [\n  \"mestre\",\n  \"glam\",\n]"),
            (VIEW, view, "prova = [\"mestre\"]"),
            (VIEW, view, "prova = []\ndefault = [\"prova\"]"),
            (VIEW, view, "prova = []\ndefault = ['prova']"),
            (
                COMBAT,
                combat,
                "prova = [\"centelha-grid-view/prova\", \"centelha-grid-view/glam\"]",
            ),
            (COMBAT, combat, "\"prova\" = [\"centelha-grid-view/prova\"]"),
            (
                COMBAT,
                combat,
                "prova = [\"centelha-grid-view/prova\"]\nx = [\"centelha-grid-view?/prova\"]",
            ),
            // a dependência dos testes passando para a de verdade
            (
                COMBAT,
                LINES[3].2,
                "[dependencies]\ncentelha-grid-view = { path = \"../centelha-grid-view\", features = [\"prova\"] }",
            ),
        ] {
            let text = manifest(rel, line, bad);
            assert!(!manifest_ok(rel, &text), "{bad}");
        }
        for bad in [
            "prova = []",
            "x = { features = [\"prova\"] }",
            "prova.workspace = true",
            "y = [\"centelha-grid-view/prova\"]",
        ] {
            assert!(!manifest_ok("crates/x/Cargo.toml", bad), "{bad}");
        }
        assert!(manifest_ok(
            "crates/x/Cargo.toml",
            "description = \"a prova 2\""
        ));
    }

    /// Uma árvore de mentira com tudo no lugar, e o que cada mudança nela dá.
    #[test]
    fn the_sweep_reads_every_file_and_misses_the_ones_that_are_gone() {
        let root = std::env::temp_dir().join(format!("centelha-prova-{}", std::process::id()));
        let write = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let build = || {
            let _ = std::fs::remove_dir_all(&root);
            write("Cargo.toml", "[workspace]\n");
            for (rel, n) in PLACES {
                write(rel, &GOOD.repeat(*n));
            }
            for rel in [VIEW, COMBAT, PLAYER] {
                write(rel, &manifest(rel, "", ""));
            }
        };
        build();
        assert_eq!(check(&root), Ok(Checked(())));
        // o que não devia estar em arquivo nenhum
        for (rel, text) in [
            ("crates/outro/src/lib.rs", GOOD),
            ("crates/outro/Cargo.toml", "[features]\nprova = []\n"),
            (
                "Cargo.toml",
                "[workspace.dependencies]\nx = { features = [\"prova\"] }\n",
            ),
        ] {
            build();
            write(rel, text);
            assert!(check(&root).unwrap_err().contains(rel), "{rel}");
        }
        // o que sumiu do lugar
        for rel in [HERE, VIEW] {
            build();
            std::fs::remove_file(root.join(rel)).unwrap();
            assert!(
                check(&root)
                    .unwrap_err()
                    .contains(&format!("{rel}: não existe")),
                "{rel}"
            );
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
