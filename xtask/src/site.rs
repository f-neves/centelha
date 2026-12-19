//! `cargo xtask site`: monta o site estático em `dist/` (ADR 0003).
//!
//! 1. Confere as versões do `wasm-bindgen` e do `wasm-opt`.
//! 2. Roda o gerador do `centelha-web` (feature `ssr`), compilado sem
//!    informação de depuração, que grava as páginas.
//! 3. Compila a biblioteca do navegador para `wasm32-unknown-unknown`, três
//!    vezes: a comum (feature `hydrate`, `centelha_web`), a da ficha
//!    (feature `sheet`, `centelha_ficha`, só para `ficha/`; ADR 0006 item 4)
//!    e a do bestiário (feature `bestiary`, `centelha_bestiario`, só para
//!    `bestiario/`; ADR 0006, nota de 06/12).
//! 4. `wasm-bindgen --target web` grava cada WebAssembly e o script de cola
//!    dele em `dist/pkg/`.
//! 5. `wasm-opt -Oz --converge` encolhe cada WebAssembly até ele parar de
//!    encolher, e tira as seções `producers` e `target_features` (com a lista
//!    de recursos explícita: `--all-features` gera um arquivo que o navegador
//!    recusa).
//! 6. O índice da busca: o Pagefind lê o `dist/` pronto e grava
//!    `dist/pagefind/`, sem as interfaces prontas dele (a busca do site tem
//!    interface própria). O texto das páginas não depende dele.
//!
//! Opções: `--dev` compila o WebAssembly sem otimizar e pula o `wasm-opt` (o
//! WebAssembly de depuração escreve os avisos de hidratação no console);
//! `--out <pasta>` grava noutro lugar; `--busca` exige o índice da busca (sem
//! ela, o Pagefind ausente ou de outra versão só gera um aviso e o site sai sem
//! busca). `SITE_SEARCH=1` vale o mesmo que `--busca`. O caminho base vem de
//! `SITE_BASE_PATH` (padrão `/centelha/`). As ferramentas são procuradas no
//! `PATH`, ou onde `WASM_BINDGEN`, `WASM_OPT` e `PAGEFIND` disserem.

use std::path::{Path, PathBuf};
use std::process::Command;

const WASM_BINDGEN_VERSION: &str = "0.2.130";
const BINARYEN_VERSION: &str = "133";
const PAGEFIND_VERSION: &str = "1.6.0";
// Os nomes dos pacotes vêm do mesmo arquivo que o gerador lê.
#[path = "../../crates/centelha-web/src/site/pkg_names.rs"]
#[expect(
    unreachable_pub,
    reason = "o arquivo é o mesmo do centelha-web, onde as constantes saem do crate (site::PKG_NAME)"
)]
mod pkg_names;
use pkg_names::{
    BESTIARY_EDITOR_PKG_NAME, BESTIARY_PKG_NAME, CONTA_PKG_NAME, CRIATURAS_PKG_NAME,
    ESCUDO_PKG_NAME, FICHA_CARD_PKG_NAME, GRID_PKG_NAME, GRUPO_PKG_NAME, PKG_NAME,
    PREFERENCIAS_PKG_NAME, REWARD_PKG_NAME, SHEET_PKG_NAME,
};
/// A informação de depuração do gerador nativo (`CARGO_PROFILE_DEV_DEBUG`):
/// nenhuma. Com ela, o linker passava de 7 GB ao recompilar o `centelha-web`.
const GENERATOR_DEBUG: &str = "0";

/// Um WebAssembly do site: o crate, a feature que o recorta (nenhuma no crate da conta), o nome do
/// arquivo que o `cargo` grava (`<crate>.wasm`, com sublinhado) e o nome em `dist/pkg/`.
struct Package {
    krate: &'static str,
    feature: Option<&'static str>,
    stem: &'static str,
    name: &'static str,
}

/// Sonda de tamanho da mesa (só no ramo da sonda): o pacote da grid/ com a mesa, e a mesa sozinha, parte a parte.
const SONDA_PKG_NAMES: [&str; 6] = [
    "sonda_grid_mesa",
    "sonda_mesa_base",
    "sonda_mesa_leitor",
    "sonda_mesa_escritor",
    "sonda_mesa_estado",
    "sonda_mesa_tudo",
];

/// Os WebAssembly: o gerador escolhe qual a página carrega, em `centelha_web::site::pkg_for`, e o da
/// conta (`centelha-conta`, ADR 0009) só se carrega por `import()`: o endereço vai num `<meta>`.
const PACKAGES: &[Package] = &[
    Package {
        krate: "centelha-web",
        feature: Some("hydrate"),
        stem: "centelha_web",
        name: PKG_NAME,
    },
    Package {
        krate: "centelha-web",
        feature: Some("sheet"),
        stem: "centelha_web",
        name: SHEET_PKG_NAME,
    },
    Package {
        krate: "centelha-web",
        feature: Some("bestiary"),
        stem: "centelha_web",
        name: BESTIARY_PKG_NAME,
    },
    Package {
        krate: "centelha-web",
        feature: Some("bestiary-editor"),
        stem: "centelha_web",
        name: BESTIARY_EDITOR_PKG_NAME,
    },
    Package {
        krate: "centelha-web",
        feature: Some("reward"),
        stem: "centelha_web",
        name: REWARD_PKG_NAME,
    },
    // O Grid local (tarefa G003): só a página `grid/` o carrega.
    Package {
        krate: "centelha-web",
        feature: Some("grid"),
        stem: "centelha_web",
        name: GRID_PKG_NAME,
    },
    Package {
        krate: "centelha-conta",
        feature: None,
        stem: "centelha_conta",
        name: CONTA_PKG_NAME,
    },
    Package {
        krate: "centelha-ficha-card",
        feature: None,
        stem: "centelha_ficha_card",
        name: FICHA_CARD_PKG_NAME,
    },
    Package {
        krate: "centelha-criaturas",
        feature: None,
        stem: "centelha_criaturas",
        name: CRIATURAS_PKG_NAME,
    },
    Package {
        krate: "centelha-grupo",
        feature: None,
        stem: "centelha_grupo",
        name: GRUPO_PKG_NAME,
    },
    Package {
        krate: "centelha-escudo",
        feature: None,
        stem: "centelha_escudo",
        name: ESCUDO_PKG_NAME,
    },
    // Sonda de tamanho da mesa (só no ramo da sonda).
    Package {
        krate: "centelha-web",
        feature: Some("grid-mesa"),
        stem: "centelha_web",
        name: SONDA_PKG_NAMES[0],
    },
    Package {
        krate: "centelha-mesa-sonda",
        feature: Some("mapa"),
        stem: "centelha_mesa_sonda",
        name: SONDA_PKG_NAMES[1],
    },
    Package {
        krate: "centelha-mesa-sonda",
        feature: Some("leitor"),
        stem: "centelha_mesa_sonda",
        name: SONDA_PKG_NAMES[2],
    },
    Package {
        krate: "centelha-mesa-sonda",
        feature: Some("escritor"),
        stem: "centelha_mesa_sonda",
        name: SONDA_PKG_NAMES[3],
    },
    Package {
        krate: "centelha-mesa-sonda",
        feature: Some("estado"),
        stem: "centelha_mesa_sonda",
        name: SONDA_PKG_NAMES[4],
    },
    Package {
        krate: "centelha-mesa-sonda",
        feature: Some("tudo"),
        stem: "centelha_mesa_sonda",
        name: SONDA_PKG_NAMES[5],
    },
    Package {
        krate: "centelha-preferencias",
        feature: None,
        stem: "centelha_preferencias",
        name: PREFERENCIAS_PKG_NAME,
    },
];
/// O que o `wasm-opt` faz além do `-Oz` (medida de 18/12/2026, no pacote do Grid: −1.233 B com gzip):
/// `--converge` repete as passadas até o arquivo parar de encolher, e os dois `--strip` tiram as seções
/// `producers` (os nomes e versões das ferramentas) e `target_features` (a lista de recursos, que o navegador
/// não lê). Nada disso muda o que o código faz.
const WASM_OPT_EXTRA: &[&str] = &["--converge", "--strip-producers", "--strip-target-features"];

const WASM_FEATURES: &[&str] = &[
    "--enable-bulk-memory",
    "--enable-nontrapping-float-to-int",
    "--enable-sign-ext",
    "--enable-mutable-globals",
    "--enable-reference-types",
    "--enable-multivalue",
];

struct Options {
    dev: bool,
    search: bool,
    out: PathBuf,
}

fn parse(args: &[String], root: &Path) -> Result<Options, String> {
    let mut options = Options {
        dev: false,
        search: std::env::var("SITE_SEARCH").is_ok_and(|v| v == "1"),
        out: root.join("dist"),
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dev" => options.dev = true,
            "--busca" => options.search = true,
            "--out" => {
                let dir = it.next().ok_or("--out pede uma pasta")?;
                options.out = root.join(dir);
            }
            other => return Err(format!("opção desconhecida: {other}")),
        }
    }
    Ok(options)
}

/// Recusa uma pasta de saída que o build apagaria por engano: a raiz do
/// repositório, um ancestral dela ou uma pasta com `Cargo.toml`. Roda antes
/// de qualquer remoção.
fn check_out(out: &Path, root: &Path) -> Result<(), String> {
    if !out.exists() {
        return Ok(());
    }
    let refuse = |why: &str| {
        Err(format!(
            "--out {}: não uso esta pasta ({why})",
            out.display()
        ))
    };
    if out.join("Cargo.toml").exists() {
        return refuse("tem Cargo.toml");
    }
    let canonical = |p: &Path| {
        p.canonicalize()
            .map_err(|e| format!("{}: não resolvi o caminho ({e})", p.display()))
    };
    if canonical(root)?.starts_with(canonical(out)?) {
        return refuse("é a raiz do repositório ou uma pasta acima dela");
    }
    Ok(())
}

fn tool(env: &str, name: &str) -> String {
    std::env::var(env).unwrap_or_else(|_| name.to_string())
}

fn exec(cmd: &mut Command, what: &str) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("{what}: não rodou ({e})"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{what}: terminou com {status}"))
    }
}

fn version_of(program: &str) -> Result<String, String> {
    let out = Command::new(program)
        .arg("--version")
        .output()
        .map_err(|e| {
            format!(
                "{program} não encontrado ({e}); ponha no PATH ou aponte WASM_BINDGEN / WASM_OPT"
            )
        })?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Confere as versões das ferramentas de fora do Cargo.
fn check_tools(dev: bool) -> Result<(String, String), String> {
    let bindgen = tool("WASM_BINDGEN", "wasm-bindgen");
    let found = version_of(&bindgen)?;
    if found.split_whitespace().nth(1) != Some(WASM_BINDGEN_VERSION) {
        return Err(format!(
            "wasm-bindgen: achei {found:?}, o ADR 0003 pede {WASM_BINDGEN_VERSION} \
             (cargo install wasm-bindgen-cli --version {WASM_BINDGEN_VERSION} --locked)"
        ));
    }
    let opt = tool("WASM_OPT", "wasm-opt");
    if !dev {
        let found = version_of(&opt)?;
        let wanted = format!("version {BINARYEN_VERSION}");
        let ok = found
            .split_once(&wanted)
            .is_some_and(|(_, rest)| !rest.starts_with(|c: char| c.is_ascii_digit()));
        if !ok {
            return Err(format!(
                "wasm-opt: achei {found:?}, o ADR 0003 pede o binaryen version_{BINARYEN_VERSION} \
                 (aponte WASM_OPT para o wasm-opt certo)"
            ));
        }
    }
    Ok((bindgen, opt))
}

/// O Pagefind da versão fixa, ou o motivo de não haver busca. Com
/// `required`, a falta vira erro; sem, vira aviso e o site sai sem índice.
fn check_pagefind(required: bool) -> Result<Option<String>, String> {
    let program = tool("PAGEFIND", "pagefind");
    let problem = match version_of(&program) {
        Ok(found) if found.split_whitespace().nth(1) == Some(PAGEFIND_VERSION) => {
            return Ok(Some(program));
        }
        Ok(found) => format!("pagefind: achei {found:?}, o ADR 0003 pede {PAGEFIND_VERSION}"),
        Err(e) => e.replace("WASM_BINDGEN / WASM_OPT", "PAGEFIND"),
    };
    if required {
        Err(format!(
            "{problem} (a busca foi pedida com --busca ou SITE_SEARCH=1)"
        ))
    } else {
        eprintln!("aviso: {problem}; o site sai sem o índice da busca");
        Ok(None)
    }
}

/// Prefixos das interfaces prontas que o Pagefind grava e que o site não usa
/// (a busca tem interface própria e fala com o `pagefind.js` direto).
const PAGEFIND_UI: &[&str] = &[
    "pagefind-ui",
    "pagefind-modular-ui",
    "pagefind-component-ui",
    "pagefind-highlight",
];

/// Apaga do índice as interfaces prontas do Pagefind. Fica o que a busca
/// carrega: `pagefind.js`, `pagefind-worker.js`, os `wasm.*.pagefind`,
/// `pagefind-entry.json`, `index/` e `fragment/`.
fn drop_ready_made_ui(dir: &Path) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ui = PAGEFIND_UI.iter().any(|p| {
            name.strip_prefix(p)
                .is_some_and(|rest| rest.starts_with('.'))
        });
        if ui && entry.path().is_file() {
            std::fs::remove_file(entry.path())
                .map_err(|e| format!("{}: não apaguei ({e})", entry.path().display()))?;
        }
    }
    Ok(())
}

/// Raiz deste repositório (onde está o `Cargo.toml` do workspace).
#[expect(
    clippy::expect_used,
    reason = "o xtask mora numa pasta da raiz do repositório: o CARGO_MANIFEST_DIR sempre tem pai"
)]
fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask mora na raiz")
        .to_path_buf()
}

#[expect(
    clippy::too_many_lines,
    reason = "os passos da montagem do site em ordem; quebrar só pela lint espalharia a sequência"
)]
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let root = repo_root();
    let options = parse(args, &root)?;
    check_out(&options.out, &root)?;
    let (bindgen, opt) = check_tools(options.dev)?;
    let pagefind = check_pagefind(options.search)?;
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());

    if options.out.exists() {
        std::fs::remove_dir_all(&options.out)
            .map_err(|e| format!("{}: não apaguei ({e})", options.out.display()))?;
    }

    // 2. As páginas. O gerador compila sem informação de depuração: com ela, o
    // linker (a `centelha_web.dll` nativa e o `centelha-site.exe`) passava de
    // 7 GB de memória ao recompilar o `centelha-web`. As páginas saem iguais.
    exec(
        Command::new(&cargo)
            .current_dir(&root)
            .env("CARGO_PROFILE_DEV_DEBUG", GENERATOR_DEBUG)
            .args([
                "run",
                "--quiet",
                "-p",
                "centelha-web",
                "--features",
                "ssr",
                "--bin",
                "centelha-site",
                "--",
                "--content",
            ])
            .arg(root.join("content"))
            .arg("--out")
            .arg(&options.out),
        "gerador do site",
    )?;

    // 3 a 5. Os WebAssembly das ilhas: o comum, o da ficha e o do bestiário.
    let profile = if options.dev { "debug" } else { "release" };
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target"), |dir| root.join(dir));
    let pkg = options.out.join("pkg");
    for package in PACKAGES {
        let (name, wasm) = (
            package.name,
            target_dir
                .join("wasm32-unknown-unknown")
                .join(profile)
                .join(format!("{}.wasm", package.stem)),
        );
        let mut build = Command::new(&cargo);
        build.current_dir(&root).args([
            "build",
            "-p",
            package.krate,
            "--lib",
            "--target",
            "wasm32-unknown-unknown",
        ]);
        if let Some(feature) = package.feature {
            build.args(["--features", feature]);
        }
        if !options.dev {
            build.arg("--release");
            // Todo pacote WebAssembly compila com `opt-level = "z"`: o `wasm-opt -Oz` sozinho
            // deixa o código que o `rustc` já inlinou e desenrolou (nível 3). O ganho medido é
            // de uns 20% com gzip no pacote da ficha e de uns 7% no comum (as bases estão em
            // `tools/ci/tetos.json`). O perfil do workspace, o gerador e o `--dev` não mudam.
            build.env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z");
        }
        exec(&mut build, &format!("compilação do WebAssembly ({name})"))?;

        // A cola.
        let mut bind = Command::new(&bindgen);
        bind.args([
            "--target",
            "web",
            "--no-typescript",
            "--out-name",
            name,
            "--out-dir",
        ])
        .arg(&pkg)
        .arg(&wasm);
        if options.dev {
            bind.arg("--debug").arg("--keep-debug");
        }
        exec(&mut bind, &format!("wasm-bindgen ({name})"))?;

        // O encolhimento.
        if !options.dev {
            let final_wasm = pkg.join(format!("{name}_bg.wasm"));
            exec(
                Command::new(&opt)
                    .arg("-Oz")
                    .args(WASM_OPT_EXTRA)
                    .args(WASM_FEATURES)
                    .arg("-o")
                    .arg(&final_wasm)
                    .arg(&final_wasm),
                &format!("wasm-opt ({name})"),
            )?;
        }
    }

    // 6. O índice da busca, sobre o site pronto.
    if let Some(pagefind) = &pagefind {
        exec(
            Command::new(pagefind)
                .arg("--site")
                .arg(&options.out)
                .arg("--quiet"),
            "pagefind",
        )?;
        drop_ready_made_ui(&options.out.join("pagefind"))?;
        println!(
            "índice da busca em {}",
            options.out.join("pagefind").display()
        );
    }

    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    for Package { name, .. } in PACKAGES {
        println!(
            "site em {}: WebAssembly {name} {} B ({}), cola {} B",
            options.out.display(),
            size(&pkg.join(format!("{name}_bg.wasm"))),
            if options.dev {
                "depuração"
            } else {
                "release, wasm-opt -Oz --converge"
            },
            size(&pkg.join(format!("{name}.js"))),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_the_repo_and_its_ancestors() {
        let root = repo_root();
        assert!(check_out(&root, &root).is_err());
        assert!(check_out(&root.join("."), &root).is_err());
        assert!(check_out(root.parent().unwrap(), &root).is_err());
        assert!(check_out(&root.join("xtask"), &root).is_err());
    }

    #[test]
    fn accepts_a_new_or_plain_folder() {
        let root = repo_root();
        assert!(check_out(&root.join("dist-que-nao-existe"), &root).is_ok());
        assert!(check_out(&root.join("docs"), &root).is_ok());
    }
}
