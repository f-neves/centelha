//! Tarefas do repositório, chamadas por `cargo xtask <comando>`.
//!
//! - `sync-content`: recusa substituir a fonte em `content/`.
//! - `scan`: varre os arquivos versionados, os nomes e as mensagens de commit
//!   atrás de termos proibidos.
//! - `site`: monta o site estático em `dist/` (páginas, WebAssembly e cola).
//! - `mesa`: monta o WebAssembly da mesa para a função do servidor em `target/mesa/`.
//! - `fichas`: monta o WebAssembly das fichas, também da função do servidor, em `target/fichas/`.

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

mod images;
mod mesa;
#[cfg(test)]
mod notes;
mod proof;
mod scan;
mod site;
mod sync;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("sync-content") => sync::run(),
        Some("scan") => scan::run(&args[1..]),
        Some("site") => site::run(&args[1..]),
        Some("mesa") => mesa::run(&args[1..]),
        Some("fichas") => mesa::run_fichas(&args[1..]),
        _ => {
            eprintln!(
                "uso: cargo xtask <sync-content | scan [--no-commits] | site [--dev] [--busca] [--out <pasta>] | mesa [--dev] [--funcao] [--out <pasta>] | fichas [--dev] [--out <pasta>]>"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("erro: {msg}");
            ExitCode::FAILURE
        }
    }
}
