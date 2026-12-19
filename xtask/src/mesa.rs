//! `cargo xtask mesa`: o WebAssembly da mesa para a função do servidor (ADR 0017, crate `centelha-mesa-wasm`).
//!
//! 1. Confere as versões do `wasm-bindgen` e do `wasm-opt` (as mesmas do site, ADR 0003).
//! 2. Compila o crate para `wasm32-unknown-unknown` em release, com `opt-level = "z"`, como os pacotes do site.
//! 3. `wasm-bindgen --target web` grava em `<saída>/pkg/` o WebAssembly (`centelha_mesa_bg.wasm`), a cola em
//!    módulo ES (`centelha_mesa.js`) e os tipos (`centelha_mesa.d.ts`). A mesma cola roda no Node e no Deno, com
//!    `initSync({ module: bytes })`. Um `package.json` com `"type": "module"` diz ao Node que a cola é módulo ES.
//! 4. `wasm-opt -Oz --converge` encolhe o WebAssembly, com as opções do site.
//!
//! A saída padrão é `target/mesa/`, fora do `dist/`: o pacote não vai para o site e tem teto próprio
//! (`tools/ci/tetos-mesa.json`). Opções: `--dev` compila sem otimizar e pula o `wasm-opt`; `--out <pasta>` grava
//! noutro lugar.
use std::path::Path;
use std::process::Command;

use crate::site::{WASM_FEATURES, WASM_OPT_EXTRA, check_out, check_tools, exec, repo_root};

const KRATE: &str = "centelha-mesa-wasm";
const STEM: &str = "centelha_mesa_wasm";
const NAME: &str = "centelha_mesa";

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let root = repo_root();
    let mut dev = false;
    let mut out = root.join("target").join("mesa");
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dev" => dev = true,
            "--out" => out = root.join(it.next().ok_or("--out pede uma pasta")?),
            other => return Err(format!("opção desconhecida: {other}")),
        }
    }
    check_out(&out, &root)?;
    let (bindgen, opt) = check_tools(dev)?;
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let pkg = out.join("pkg");
    if pkg.exists() {
        std::fs::remove_dir_all(&pkg)
            .map_err(|e| format!("{}: não apaguei ({e})", pkg.display()))?;
    }

    let mut build = Command::new(&cargo);
    build.current_dir(&root).args([
        "build",
        "-p",
        KRATE,
        "--lib",
        "--target",
        "wasm32-unknown-unknown",
    ]);
    if !dev {
        build.arg("--release");
        build.env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z");
    }
    exec(&mut build, "compilação do WebAssembly da mesa")?;

    let profile = if dev { "debug" } else { "release" };
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target"), |dir| root.join(dir));
    let wasm = target_dir
        .join("wasm32-unknown-unknown")
        .join(profile)
        .join(format!("{STEM}.wasm"));
    let mut bind = Command::new(&bindgen);
    bind.args(["--target", "web", "--out-name", NAME, "--out-dir"])
        .arg(&pkg)
        .arg(&wasm);
    if dev {
        bind.arg("--debug").arg("--keep-debug");
    }
    exec(&mut bind, "wasm-bindgen (mesa)")?;
    std::fs::write(pkg.join("package.json"), "{\"type\": \"module\"}\n")
        .map_err(|e| format!("{}: não gravei o package.json ({e})", pkg.display()))?;

    let final_wasm = pkg.join(format!("{NAME}_bg.wasm"));
    if !dev {
        exec(
            Command::new(&opt)
                .arg("-Oz")
                .args(WASM_OPT_EXTRA)
                .args(WASM_FEATURES)
                .arg("-o")
                .arg(&final_wasm)
                .arg(&final_wasm),
            "wasm-opt (mesa)",
        )?;
    }

    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    println!(
        "mesa em {}: WebAssembly {} B ({}), cola {} B",
        pkg.display(),
        size(&final_wasm),
        if dev {
            "depuração"
        } else {
            "release, wasm-opt -Oz --converge"
        },
        size(&pkg.join(format!("{NAME}.js"))),
    );
    Ok(())
}
