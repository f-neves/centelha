//! Os pacotes WebAssembly do `centelha-web` não se combinam: `sheet` (a ficha), `bestiary` (o bestiário),
//! `bestiary-editor` (o editor do bestiário), `reward` (a calculadora de recompensa) e `grid` (o Grid local) são
//! cinco cortes das ilhas, cada um com o seu pacote. O
//! `lib.rs` recusa na compilação qualquer par deles (`compile_error!`); este teste compila cada par e
//! confere que a compilação para com a mensagem, e que cada um sozinho compila.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::process::Command;

fn check(features: &str) -> (bool, String) {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let out = Command::new(cargo)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "check",
            "-p",
            "centelha-web",
            "--lib",
            "--message-format",
            "short",
            "--features",
            features,
        ])
        .output()
        .expect("o cargo roda");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn each_pair_of_the_cuts_is_refused_at_compile_time() {
    for (a, b) in [
        ("sheet", "bestiary"),
        ("sheet", "bestiary-editor"),
        ("bestiary", "bestiary-editor"),
        ("reward", "sheet"),
        ("reward", "bestiary"),
        ("reward", "bestiary-editor"),
        ("grid", "sheet"),
        ("grid", "bestiary"),
        ("grid", "bestiary-editor"),
        ("grid", "reward"),
    ] {
        let (ok, err) = check(&format!("{a},{b}"));
        assert!(!ok, "{a} e {b} compilaram juntas");
        assert!(
            err.contains(&format!(
                "as features `{}` e `{}` não se combinam",
                b.min(a),
                b.max(a)
            )) || err.contains(&format!("as features `{a}` e `{b}` não se combinam"))
                || err.contains(&format!("as features `{b}` e `{a}` não se combinam")),
            "{a} + {b}: a mensagem não é a da guarda:\n{err}"
        );
    }
}

#[test]
fn each_cut_alone_compiles() {
    for f in ["sheet", "bestiary", "bestiary-editor", "reward", "grid"] {
        let (ok, err) = check(f);
        assert!(ok, "{f} sozinha não compila:\n{err}");
    }
}
