//! O gerador do site estático: `centelha-site --content <pasta> --out <pasta>`.
//! `--provas <pasta>` grava também os combates de teste, fora do site, para a prova de tela.
//!
//! O caminho base vem de `SITE_BASE_PATH` (padrão `/centelha/`). Quem chama
//! normalmente é o `cargo xtask site`, que depois grava o WebAssembly em
//! `<out>/pkg/`.

// Etapa 3 dos lints (ADR 0008): o grupo `pedantic` do clippy vale neste crate,
// com as quatro lints que a ADR deixa de fora. O grupo é ligado aqui porque o
// `[lints] workspace = true` do Cargo.toml não aceita acréscimo por crate.
#![deny(clippy::pedantic)]
#![allow(
    clippy::module_name_repetitions,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use
)]

use std::path::PathBuf;
use std::process::ExitCode;

use centelha_web::site::{DEFAULT_BASE, Site, combat_page};

fn main() -> ExitCode {
    let mut content = PathBuf::from("content");
    let mut out = PathBuf::from("dist");
    // `--test-page`: grava também a página de teste das ilhas (fora do build).
    let mut test_page = false;
    let mut proofs: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--test-page" {
            test_page = true;
            continue;
        }
        let value = args.next();
        match (arg.as_str(), value) {
            ("--content", Some(v)) => content = PathBuf::from(v),
            ("--out", Some(v)) => out = PathBuf::from(v),
            ("--provas", Some(v)) => proofs = Some(PathBuf::from(v)),
            _ => {
                eprintln!(
                    "uso: centelha-site [--content <pasta>] [--out <pasta>] [--provas <pasta>]"
                );
                return ExitCode::from(2);
            }
        }
    }
    let base = std::env::var("SITE_BASE_PATH").unwrap_or_else(|_| DEFAULT_BASE.to_string());

    let site = match Site::load(&content, &base) {
        Ok(site) => site,
        Err(e) => {
            eprintln!("erro: {e}");
            return ExitCode::FAILURE;
        }
    };
    match site.write(&out) {
        Ok(pages) => {
            if test_page {
                let page = site.test_page();
                let path = out.join(&page.path);
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(&path, &page.html) {
                    eprintln!("erro: {}: {e}", path.display());
                    return ExitCode::FAILURE;
                }
                println!("página de teste em {}", path.display());
            }
            println!(
                "{} páginas gravadas em {} (caminho base {})",
                pages.len(),
                out.display(),
                site.base()
            );
            if let Some(dir) = &proofs
                && let Err(e) = combat_page::write_fixtures(dir)
            {
                eprintln!("erro: {e}");
                return ExitCode::FAILURE;
            }
            // Aviso, sem falhar: links para páginas que ainda não existem.
            match site.missing_links(&pages) {
                Ok(missing) if !missing.is_empty() => {
                    let total: usize = missing.iter().map(|m| m.count).sum();
                    println!(
                        "aviso: {total} links internos sem página de destino, para {} destinos:",
                        missing.len()
                    );
                    for m in &missing {
                        println!("  {:>4}  {}", m.count, m.target);
                    }
                }
                Ok(_) => {}
                Err(e) => eprintln!("aviso: não conferi os links ({e})"),
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}
