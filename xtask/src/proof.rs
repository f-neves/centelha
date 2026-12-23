//! A feature `prova` só acrescenta: o pacote de prova tem todo o código do publicado, mais o que é só das provas. A
//! garantia vem daqui: ela só pode aparecer nestes lugares, sozinha ou com `test`, e nunca negada. Um `cfg` que tirasse ou
//! trocasse código com ela faria a Prova 2 rodar outra tela que não a publicada.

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
/// As formas aceitas, sem os espaços.
const FORMS: &[&str] = &[
    "#[cfg(feature=\"prova\")]",
    "#[cfg(any(test,feature=\"prova\"))]",
];
/// Os `Cargo.toml` que declaram a feature.
const MANIFESTS: &[&str] = &[
    "crates/centelha-grid-view/Cargo.toml",
    "crates/centelha-mesa-combate/Cargo.toml",
    "crates/centelha-mesa-jogador/Cargo.toml",
];

/// O que está errado num arquivo (`rel`, com barras), ou nada.
fn problem(rel: &str, text: &str) -> Option<String> {
    let flat: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if Path::new(rel).extension().is_some_and(|e| e == "toml") {
        // `prova = [...]` declara; `crate/prova` e `features = ["prova"]` ligam
        let uses =
            flat.contains("prova=[") || flat.contains("\"prova\"") || flat.contains("/prova\"");
        return (uses && !MANIFESTS.contains(&rel))
            .then(|| format!("{rel}: a feature `prova` não é deste crate"));
    }
    if flat.contains("CARGO_FEATURE_PROVA") {
        return Some(format!("{rel}: a feature `prova` lida pelo ambiente"));
    }
    let uses = flat.matches("feature=\"prova\"").count();
    let good: usize = FORMS.iter().map(|f| flat.matches(f).count()).sum();
    if uses != good {
        return Some(format!(
            "{rel}: a feature `prova` só pode acrescentar um item: use #[cfg(feature = \"prova\")], sem negar nem combinar"
        ));
    }
    let want = PLACES
        .iter()
        .find(|(p, _)| *p == rel)
        .map_or(0, |(_, n)| *n);
    (uses != want).then(|| {
        format!("{rel}: a feature `prova` aparece {uses} vez(es), e a lista de xtask/src/proof.rs diz {want}")
    })
}

/// Confere todos os `.rs` e `Cargo.toml` de `crates/`.
pub(crate) fn check(root: &Path) -> Result<(), String> {
    let mut found = Vec::new();
    let mut seen = Vec::new();
    let mut stack = vec![root.join("crates")];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let path = entry.map_err(|e| format!("{}: {e}", dir.display()))?.path();
            if path.is_dir() {
                if path.file_name().is_none_or(|n| n != "target") {
                    stack.push(path);
                }
                continue;
            }
            let source = path.extension().is_some_and(|e| e == "rs")
                || path.file_name().is_some_and(|n| n == "Cargo.toml");
            if !source {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            found.extend(problem(&rel, &text));
            seen.push(rel);
        }
    }
    for (place, _) in PLACES {
        if !seen.iter().any(|s| s == place) {
            found.push(format!(
                "{place}: não existe, e está na lista de xtask/src/proof.rs"
            ));
        }
    }
    found.sort();
    if found.is_empty() {
        Ok(())
    } else {
        Err(found.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = "crates/centelha-mesa-combate/src/browser.rs";

    #[test]
    fn the_repo_only_adds_with_the_proof_feature() {
        check(&crate::site::repo_root()).unwrap();
    }

    #[test]
    fn a_planted_use_that_removes_or_changes_code_is_refused() {
        let good = "#[cfg(feature = \"prova\")]\nif opened() {}\n";
        assert_eq!(problem(HERE, good), None);
        for bad in [
            "#[cfg(not(feature = \"prova\"))]",
            "#[cfg( not( feature=\"prova\" ) )]",
            "#[cfg(all(not(test), not(feature = \"prova\")))]",
            "#[cfg(any(feature = \"prova\", feature = \"web\"))]",
            "#[cfg_attr(feature = \"prova\", allow(dead_code))]",
            "if cfg!(feature = \"prova\") { 1 } else { 2 }",
            "cfg_select! { feature = \"prova\" => { a() } _ => { b() } }",
        ] {
            // sozinho, e escondido ao lado do uso certo
            assert!(problem(HERE, bad).is_some(), "{bad}");
            assert!(problem(HERE, &format!("{good}{bad}")).is_some(), "{bad}");
        }
        assert!(problem("crates/x/build.rs", "env!(\"CARGO_FEATURE_PROVA\")").is_some());
    }

    #[test]
    fn a_place_out_of_the_list_and_one_use_too_many_are_refused() {
        let one = "#[cfg(feature = \"prova\")]\n";
        assert!(problem("crates/centelha-grid/src/lib.rs", one).is_some());
        assert!(problem(HERE, &one.repeat(2)).is_some());
        assert!(problem(HERE, "").is_some());
        assert_eq!(
            problem("crates/centelha-grid/src/lib.rs", "fn a() {}"),
            None
        );
        assert!(problem("crates/x/Cargo.toml", "x = { features = [\"prova\"] }").is_some());
        assert!(problem("crates/x/Cargo.toml", "y = [\"centelha-grid-view/prova\"]").is_some());
        assert_eq!(problem(MANIFESTS[0], "prova = []"), None);
        assert_eq!(
            problem("crates/x/Cargo.toml", "description = \"a prova 2\""),
            None
        );
    }
}
