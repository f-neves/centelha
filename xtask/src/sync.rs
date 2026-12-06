//! `cargo xtask sync-content`: a cópia do conteúdo do site atual.
//!
//! Lê a pasta do site atual em `RPG_SYSTEM_DIR` e copia só o que o site usa
//! para `content/`: capítulos, dados, imagens prontas e os ícones. Copia só
//! arquivos versionados lá (nada solto), monta tudo numa pasta de preparo,
//! limpa o metadado das imagens, varre o resultado e só então troca o
//! `content/`. Se a varredura achar qualquer coisa, `content/` fica como estava.
//! Única mudança no texto copiado: os nomes de papel das notas de revisão do
//! bestiário (ADR 0005, módulo `notes`).

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{images, notes, scan};

/// Uma origem: pasta (ou arquivo) no site atual, destino em `content/` e as
/// extensões aceitas.
struct Source {
    from: &'static str,
    to: &'static str,
    extensions: &'static [&'static str],
}

const SOURCES: &[Source] = &[
    Source {
        from: "src/content/chapters",
        to: "chapters",
        extensions: &["md"],
    },
    // Inclui `diagramas.json`, com os SVG dos diagramas já desenhados.
    Source {
        from: "src/data",
        to: "data",
        extensions: &["json"],
    },
    Source {
        from: "public/bestiario",
        to: "public/bestiario",
        extensions: &["webp"],
    },
    // Só a amostra fixa (GALLERY_SAMPLE), não a galeria inteira.
    Source {
        from: GALLERY_FROM,
        to: "public/bestiario-galeria",
        extensions: &["webp"],
    },
    Source {
        from: "public/icones-bestiario",
        to: "public/icones-bestiario",
        extensions: &["png", "svg"],
    },
    Source {
        from: "public/favicon.ico",
        to: "public/favicon.ico",
        extensions: &["ico"],
    },
    Source {
        from: "public/favicon.svg",
        to: "public/favicon.svg",
        extensions: &["svg"],
    },
    Source {
        from: "public/favicon-16.png",
        to: "public/favicon-16.png",
        extensions: &["png"],
    },
    Source {
        from: "public/favicon-32.png",
        to: "public/favicon-32.png",
        extensions: &["png"],
    },
    Source {
        from: "public/icon-192-v2.png",
        to: "public/icon-192-v2.png",
        extensions: &["png"],
    },
    Source {
        from: "public/icon-512-v2.png",
        to: "public/icon-512-v2.png",
        extensions: &["png"],
    },
    Source {
        from: "public/icon-maskable-512-v2.png",
        to: "public/icon-maskable-512-v2.png",
        extensions: &["png"],
    },
    Source {
        from: "public/manifest.webmanifest",
        to: "public/manifest.webmanifest",
        extensions: &["webmanifest"],
    },
];

/// A galeria do bestiário (o carrossel): mais de mil imagens no site atual.
/// Só entra a amostra abaixo; o índice (`data/bestiario-imagens.json`) vem
/// inteiro, e a tela trata a criatura cuja imagem não veio.
const GALLERY_FROM: &str = "public/bestiario-galeria";
const GALLERY_INDEX: &str = "src/data/bestiario-imagens.json";

/// As criaturas da amostra, cada uma com todas as imagens e miniaturas que o
/// índice lista para ela:
/// - `aasimar`: a primeira na navegação entre criaturas, com várias imagens (4);
/// - `aboleth`: uma imagem só;
/// - `arconte-cao`: duas imagens;
/// - `arqueiro`: três imagens;
/// - `zumbi-humano`: a última na navegação, com duas imagens.
///
/// As outras criaturas do índice (por exemplo `aguia-gigante`, logo depois
/// de `aboleth`) ficam sem imagem: o caso da falta.
const GALLERY_SAMPLE: &[&str] = &[
    "aasimar",
    "aboleth",
    "arconte-cao",
    "arqueiro",
    "zumbi-humano",
];

/// A criatura de um arquivo da galeria: `<criatura>_<n>.webp` ou
/// `<criatura>_<n>_mini.webp`. Outro formato de nome dá `None`.
fn gallery_slug(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".webp")?;
    let stem = stem.strip_suffix("_mini").unwrap_or(stem);
    let (slug, n) = stem.rsplit_once('_')?;
    let ok = !slug.is_empty()
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
        && slug
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    ok.then_some(slug)
}

/// Os arquivos da galeria que o índice cita para as criaturas da amostra
/// (cada texto entre aspas que tem o formato de nome da galeria).
fn sample_names_in_index(index: &str) -> Vec<String> {
    let mut names: Vec<String> = index
        .split('"')
        .filter(|t| gallery_slug(t).is_some_and(|s| GALLERY_SAMPLE.contains(&s)))
        .map(str::to_string)
        .collect();
    names.sort();
    names.dedup();
    names
}

fn git_in(dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| format!("git não rodou: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} falhou: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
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
    reason = "os passos da cópia do conteúdo em ordem; quebrar só pela lint espalharia a sequência"
)]
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let allow_dirty = args.iter().any(|a| a == "--allow-dirty");
    let origin = std::env::var("RPG_SYSTEM_DIR")
        .map(PathBuf::from)
        .map_err(|_| "defina RPG_SYSTEM_DIR com a pasta do site atual".to_string())?;
    if !origin.join("src/content/chapters").is_dir() {
        return Err(format!(
            "{} não parece a pasta do site atual",
            origin.display()
        ));
    }

    let commit = git_in(&origin, &["rev-parse", "HEAD"])?.trim().to_string();
    let commit_date = git_in(&origin, &["log", "-1", "--format=%cI"])?
        .trim()
        .to_string();
    let paths: Vec<&str> = SOURCES.iter().map(|s| s.from).collect();
    let mut status_args = vec!["status", "--porcelain", "--"];
    status_args.extend(&paths);
    let dirty = git_in(&origin, &status_args)?;
    if !dirty.trim().is_empty() && !allow_dirty {
        return Err(format!(
            "há mudança não commitada nas pastas copiadas:\n{dirty}(use --allow-dirty para copiar mesmo assim)"
        ));
    }

    let root = repo_root();
    let staging = root.join("target/sync-content");
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("limpar {}: {e}", staging.display()))?;
    }

    let mut ls_args = vec!["ls-files", "-z", "--"];
    ls_args.extend(&paths);
    let tracked = git_in(&origin, &ls_args)?;

    // A amostra inteira tem de existir na origem: cada criatura no índice, e
    // cada imagem e miniatura que o índice lista para ela, versionada.
    let index = fs::read_to_string(origin.join(GALLERY_INDEX))
        .map_err(|e| format!("ler {GALLERY_INDEX}: {e}"))?;
    let expected = sample_names_in_index(&index);
    let mut problems = Vec::new();
    for slug in GALLERY_SAMPLE {
        if !expected.iter().any(|n| gallery_slug(n) == Some(slug)) {
            problems.push(format!("{slug}: sem imagem no índice"));
        }
    }
    for name in &expected {
        let rel = format!("{GALLERY_FROM}/{name}");
        if !tracked.split('\0').any(|r| r == rel) {
            problems.push(format!("{rel}: está no índice, mas não na origem"));
        }
    }
    if !problems.is_empty() {
        return Err(format!(
            "amostra da galeria incompleta:\n{}",
            problems.join("\n")
        ));
    }

    let mut gallery_left_out = 0usize;
    let mut files = 0usize;
    let mut bytes_total = 0u64;
    let mut stripped = 0usize;
    let mut renamed = 0usize;
    let mut skipped = Vec::new();
    let mut per_source = Vec::new();
    for source in SOURCES {
        let mut n = 0usize;
        let mut b = 0u64;
        for rel in tracked.split('\0').filter(|r| !r.is_empty()) {
            let inside = rel == source.from || rel.starts_with(&format!("{}/", source.from));
            if !inside {
                continue;
            }
            let ext = Path::new(rel)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !source.extensions.contains(&ext.as_str()) {
                skipped.push(rel.to_string());
                continue;
            }
            if source.from == GALLERY_FROM {
                let name = rel.rsplit('/').next().unwrap_or(rel);
                if !gallery_slug(name).is_some_and(|s| GALLERY_SAMPLE.contains(&s)) {
                    gallery_left_out += 1;
                    continue;
                }
            }
            // Origem que é arquivo sozinho: o destino é o próprio `to`.
            let inner = rel
                .strip_prefix(source.from)
                .unwrap_or("")
                .trim_start_matches('/');
            let dest = if inner.is_empty() {
                staging.join(source.to)
            } else {
                staging.join(source.to).join(inner)
            };
            let raw = fs::read(origin.join(rel)).map_err(|e| format!("ler {rel}: {e}"))?;
            let data = match images::kind_of(Path::new(rel)) {
                Some(kind) => {
                    let clean = images::strip(kind, &raw).map_err(|e| format!("{rel}: {e}"))?;
                    if clean != raw {
                        stripped += 1;
                    }
                    clean
                }
                // Texto: os nomes de papel das notas de revisão viram
                // "revisão" (ADR 0005); fora dos campos previstos, para.
                None => match String::from_utf8(raw) {
                    Ok(text) => {
                        let (text, n) =
                            notes::neutralize(&format!("{}/{inner}", source.to), &text)?;
                        renamed += n;
                        text.into_bytes()
                    }
                    Err(e) => e.into_bytes(),
                },
            };
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("criar {}: {e}", parent.display()))?;
            }
            fs::write(&dest, &data).map_err(|e| format!("gravar {}: {e}", dest.display()))?;
            n += 1;
            b += data.len() as u64;
        }
        per_source.push(format!(
            "{} -> content/{}: {n} arquivos, {}",
            source.from,
            source.to,
            human(b)
        ));
        files += n;
        bytes_total += b;
    }

    // A varredura roda sobre o que vai ser gravado, não sobre a origem.
    let mut findings = Vec::new();
    for path in walk(&staging)? {
        let rel = path
            .strip_prefix(&staging)
            .map_err(|e| format!("{} fora de {}: {e}", path.display(), staging.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let data = fs::read(&path).map_err(|e| format!("ler {}: {e}", path.display()))?;
        findings.extend(scan::scan_file(&format!("content/{rel}"), &path, &data));
    }
    if !findings.is_empty() {
        for f in &findings {
            eprintln!("{f}");
        }
        return Err(format!(
            "{} achado(s): nada foi copiado para content/",
            findings.len()
        ));
    }

    let mut origem = String::new();
    origem.push_str("Origem do conteúdo desta pasta (gerado por `cargo xtask sync-content`; não editar à mão).\n\n");
    let _ = writeln!(origem, "commit: {commit}");
    let _ = writeln!(origem, "data do commit: {commit_date}");
    if !dirty.trim().is_empty() {
        origem.push_str("atenção: copiado com mudanças não commitadas na origem\n");
    }
    let _ = writeln!(origem, "arquivos: {files} ({})", human(bytes_total));
    let _ = writeln!(origem, "imagens com metadado removido: {stripped}");
    let _ = writeln!(
        origem,
        "nomes de papel trocados por \"revisão\" nas notas (ADR 0005): {renamed}"
    );
    let _ = write!(
        origem,
        "galeria do bestiário: amostra de {} criaturas ({}), {} arquivos; {gallery_left_out} arquivos da galeria ficaram fora\n\n",
        GALLERY_SAMPLE.len(),
        GALLERY_SAMPLE.join(", "),
        expected.len()
    );
    for line in &per_source {
        let _ = writeln!(origem, "- {line}");
    }
    fs::write(staging.join("ORIGEM.txt"), origem).map_err(|e| format!("gravar ORIGEM.txt: {e}"))?;

    let content = root.join("content");
    if content.exists() {
        fs::remove_dir_all(&content).map_err(|e| format!("limpar content/: {e}"))?;
    }
    fs::rename(&staging, &content).map_err(|e| format!("mover para content/: {e}"))?;

    for line in &per_source {
        println!("{line}");
    }
    if !skipped.is_empty() {
        println!("ignorados (extensão fora da lista): {}", skipped.join(", "));
    }
    println!(
        "total: {files} arquivos, {}; {stripped} imagens limpas; {renamed} nomes trocados; commit {commit}",
        human(bytes_total)
    );
    Ok(())
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).map_err(|e| format!("ler {}: {e}", d.display()))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "só formata o tamanho para leitura, com uma casa"
)]
fn human(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / (1u64 << 20) as f64)
    } else {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gallery_names() {
        assert_eq!(gallery_slug("aasimar_01.webp"), Some("aasimar"));
        assert_eq!(gallery_slug("aasimar_01_mini.webp"), Some("aasimar"));
        assert_eq!(gallery_slug("arconte-cao_12.webp"), Some("arconte-cao"));
        assert_eq!(gallery_slug("aasimar_criatura_mulher_v2.png"), None);
        assert_eq!(gallery_slug("aasimar_criatura.webp"), None);
        assert_eq!(gallery_slug("aasimar.webp"), None);
        assert_eq!(gallery_slug("_01.webp"), None);
        assert_eq!(gallery_slug("Aasimar_01.webp"), None);
    }

    #[test]
    fn sample_from_index_text() {
        let index = r#"{"aasimar":[{"n":1,"arquivo":"aasimar_01.webp","mini":"aasimar_01_mini.webp","original":"aasimar_x.png"}],
            "aguia-gigante":[{"arquivo":"aguia-gigante_01.webp"}],"arqueiro":[{"arquivo":"arqueiro_02.webp"}]}"#;
        assert_eq!(
            sample_names_in_index(index),
            [
                "aasimar_01.webp",
                "aasimar_01_mini.webp",
                "arqueiro_02.webp"
            ]
        );
    }

    /// No `content/` copiado: a galeria tem só a amostra, e a amostra inteira
    /// (cada imagem e miniatura que o índice lista para ela).
    #[test]
    fn content_has_exactly_the_sample() {
        let content = repo_root().join("content");
        let index = fs::read_to_string(content.join("data/bestiario-imagens.json")).unwrap();
        let expected = sample_names_in_index(&index);
        for slug in GALLERY_SAMPLE {
            assert!(
                expected.iter().any(|n| gallery_slug(n) == Some(slug)),
                "{slug} sem imagem no índice"
            );
        }
        let dir = content.join("public/bestiario-galeria");
        let mut present: Vec<String> = fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        present.sort();
        assert_eq!(
            present, expected,
            "content/public/bestiario-galeria difere da amostra"
        );
    }
}
