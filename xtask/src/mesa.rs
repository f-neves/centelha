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
//! noutro lugar; `--funcao` monta também o módulo das fichas (abaixo) e a pasta da função do servidor
//! (`<saída>/funcao/`): os fontes versionados de `supabase/functions/mesa-intencao/` (menos os testes), as duas colas
//! e os dois WebAssembly embutidos em base64 (`wasm_embutido.ts` e `fichas_embutido.ts`), no formato que `supabase functions deploy --use-api --workdir <saída>/funcao` lê. O
//! WebAssembly vai como texto dentro do pacote da função porque o `static_files` do Supabase não passa pelo
//! `--use-api` e pede o Docker.
//!
//! `cargo xtask fichas` monta do mesmo jeito o módulo das fichas (crate `centelha-fichas-wasm`) em `target/fichas/`,
//! com teto em `tools/ci/tetos-fichas.json`. Ele fica à parte do da mesa: só quem põe uma peça o carrega.
use std::path::Path;
use std::process::Command;

use crate::site::{WASM_FEATURES, WASM_OPT_EXTRA, check_out, check_tools, exec, repo_root};

const NAME: &str = "centelha_mesa";

/// Um WebAssembly da função do servidor.
struct Pacote {
    /// O nome nas mensagens, e a pasta dentro do `target/`.
    rotulo: &'static str,
    krate: &'static str,
    /// O nome da cola e do WebAssembly no `pkg/`.
    nome: &'static str,
    /// O arquivo com o WebAssembly em base64, no pacote da função.
    embutido: &'static str,
}

const MESA: Pacote = Pacote {
    rotulo: "mesa",
    krate: "centelha-mesa-wasm",
    nome: NAME,
    embutido: "wasm_embutido.ts",
};

const FICHAS: Pacote = Pacote {
    rotulo: "fichas",
    krate: "centelha-fichas-wasm",
    nome: "centelha_fichas",
    embutido: "fichas_embutido.ts",
};

pub(crate) fn run(args: &[String]) -> Result<(), String> {
    monta(&MESA, args)
}

pub(crate) fn run_fichas(args: &[String]) -> Result<(), String> {
    monta(&FICHAS, args)
}

fn monta(pacote: &Pacote, args: &[String]) -> Result<(), String> {
    let Pacote {
        rotulo,
        krate,
        nome,
        ..
    } = pacote;
    let root = repo_root();
    let mut dev = false;
    let mut funcao = false;
    let mut out = root.join("target").join(rotulo);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--dev" => dev = true,
            "--funcao" if *rotulo == MESA.rotulo => funcao = true,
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
        krate,
        "--lib",
        "--target",
        "wasm32-unknown-unknown",
    ]);
    if !dev {
        build.arg("--release");
        build.env("CARGO_PROFILE_RELEASE_OPT_LEVEL", "z");
    }
    exec(&mut build, &format!("compilação do WebAssembly ({rotulo})"))?;

    let profile = if dev { "debug" } else { "release" };
    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map_or_else(|| root.join("target"), |dir| root.join(dir));
    let wasm = target_dir
        .join("wasm32-unknown-unknown")
        .join(profile)
        .join(format!("{}.wasm", krate.replace('-', "_")));
    let mut bind = Command::new(&bindgen);
    bind.args(["--target", "web", "--out-name", nome, "--out-dir"])
        .arg(&pkg)
        .arg(&wasm);
    if dev {
        bind.arg("--debug").arg("--keep-debug");
    }
    exec(&mut bind, &format!("wasm-bindgen ({rotulo})"))?;
    std::fs::write(pkg.join("package.json"), "{\"type\": \"module\"}\n")
        .map_err(|e| format!("{}: não gravei o package.json ({e})", pkg.display()))?;

    let final_wasm = pkg.join(format!("{nome}_bg.wasm"));
    if !dev {
        exec(
            Command::new(&opt)
                .arg("-Oz")
                .args(WASM_OPT_EXTRA)
                .args(WASM_FEATURES)
                .arg("-o")
                .arg(&final_wasm)
                .arg(&final_wasm),
            &format!("wasm-opt ({rotulo})"),
        )?;
    }

    if funcao {
        let opcoes: &[String] = if dev { &["--dev".to_string()] } else { &[] };
        monta(&FICHAS, opcoes)?;
        let fichas = root.join("target").join(FICHAS.rotulo).join("pkg");
        monta_funcao(&root, &out, &[(&MESA, &pkg), (&FICHAS, &fichas)])?;
    }

    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    println!(
        "{rotulo} em {}: WebAssembly {} B ({}), cola {} B",
        pkg.display(),
        size(&final_wasm),
        if dev {
            "depuração"
        } else {
            "release, wasm-opt -Oz --converge"
        },
        size(&pkg.join(format!("{nome}.js"))),
    );
    Ok(())
}

const FUNCAO: &str = "mesa-intencao";

/// Os arquivos de `supabase/functions/mesa-intencao/` que vão para o pacote: os fontes `.ts` e o `deno.json`,
/// sem os testes (`*.test.ts` e `teste_*`).
fn vai_para_a_funcao(nome: &str) -> bool {
    let fonte = Path::new(nome)
        .extension()
        .is_some_and(|e| e == "ts" || e == "json");
    fonte && !nome.ends_with(".test.ts") && !nome.starts_with("teste_")
}

/// Monta `<saída>/funcao/supabase/` com a função, as colas e os WebAssembly embutidos.
fn monta_funcao(root: &Path, out: &Path, pacotes: &[(&Pacote, &Path)]) -> Result<(), String> {
    let fonte = root.join("supabase").join("functions").join(FUNCAO);
    let base = out.join("funcao");
    if base.exists() {
        std::fs::remove_dir_all(&base)
            .map_err(|e| format!("{}: não apaguei ({e})", base.display()))?;
    }
    let destino = base.join("supabase").join("functions").join(FUNCAO);
    std::fs::create_dir_all(&destino)
        .map_err(|e| format!("{}: não criei ({e})", destino.display()))?;

    let mut copiados = 0;
    let entradas =
        std::fs::read_dir(&fonte).map_err(|e| format!("{}: não li ({e})", fonte.display()))?;
    for entrada in entradas {
        let entrada = entrada.map_err(|e| format!("{}: {e}", fonte.display()))?;
        let nome = entrada.file_name().to_string_lossy().into_owned();
        if entrada.path().is_file() && vai_para_a_funcao(&nome) {
            std::fs::copy(entrada.path(), destino.join(&nome))
                .map_err(|e| format!("{nome}: não copiei ({e})"))?;
            copiados += 1;
        }
    }
    let mut total = 0;
    for (pacote, pkg) in pacotes {
        let Pacote {
            rotulo,
            nome,
            embutido,
            ..
        } = pacote;
        // A cola e os tipos dela (a cola os referencia, e o `deno check` os pede).
        for arquivo in [format!("{nome}.js"), format!("{nome}.d.ts")] {
            std::fs::copy(pkg.join(&arquivo), destino.join(&arquivo))
                .map_err(|e| format!("{arquivo}: não copiei ({e})"))?;
        }
        let wasm = pkg.join(format!("{nome}_bg.wasm"));
        let bytes =
            std::fs::read(&wasm).map_err(|e| format!("{}: não li ({e})", wasm.display()))?;
        total += bytes.len();
        let texto = format!(
            "// Gerado por `cargo xtask mesa --funcao`: o WebAssembly ({rotulo}) em base64. Não edite.\n\
             export const WASM_BASE64 =\n  \"{}\";\n",
            base64(&bytes)
        );
        std::fs::write(destino.join(embutido), texto)
            .map_err(|e| format!("{embutido}: não gravei ({e})"))?;
    }
    std::fs::write(
        base.join("supabase").join("config.toml"),
        format!(
            "# Gerado por `cargo xtask mesa --funcao`.\nproject_id = \"centelha-mesa\"\n\n\
             [functions.{FUNCAO}]\nverify_jwt = true\n"
        ),
    )
    .map_err(|e| format!("config.toml: não gravei ({e})"))?;
    println!(
        "função em {}: {copiados} fontes, as colas e os WebAssembly embutidos ({total} B)",
        base.display()
    );
    Ok(())
}

/// Base64 padrão, com preenchimento (o `xtask` não tem dependências externas).
fn base64(bytes: &[u8]) -> String {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut texto = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for grupo in bytes.chunks(3) {
        let b = [
            grupo[0],
            grupo.get(1).copied().unwrap_or(0),
            grupo.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        let letra = |deslocamento: u32| ALFABETO[((n >> deslocamento) & 63) as usize] as char;
        texto.push(letra(18));
        texto.push(letra(12));
        texto.push(if grupo.len() > 1 { letra(6) } else { '=' });
        texto.push(if grupo.len() > 2 { letra(0) } else { '=' });
    }
    texto
}

#[cfg(test)]
mod tests {
    use super::{base64, vai_para_a_funcao};

    #[test]
    fn base64_matches_the_standard_vectors() {
        // Os vetores do RFC 4648, seção 10.
        for (entrada, saida) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(entrada.as_bytes()), saida, "{entrada:?}");
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }

    #[test]
    fn the_function_package_has_the_sources_and_not_the_tests() {
        for nome in ["index.ts", "nucleo.ts", "deno.json"] {
            assert!(vai_para_a_funcao(nome), "{nome}");
        }
        for nome in ["nucleo.test.ts", "teste_apoio.ts", "LEIA-ME.md", "x.js"] {
            assert!(!vai_para_a_funcao(nome), "{nome}");
        }
    }
}
