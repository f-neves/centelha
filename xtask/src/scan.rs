//! Varredura de rastro: termos proibidos em conteúdo, nomes de arquivo,
//! mensagens de commit e metadado de imagem.
//!
//! Os termos são montados por partes (`concat!`) para que este arquivo não
//! seja ele mesmo um achado.

use std::path::Path;
use std::process::Command;

use crate::images;

/// Termos procurados como trecho, em qualquer posição (sem diferença de caixa).
const SUBSTRINGS: &[&str] = &[
    concat!("cla", "ude"),
    concat!("anthro", "pic"),
    concat!("co", "dex"),
    concat!("open", "ai"),
    concat!("cha", "tgpt"),
    concat!("copi", "lot"),
    concat!("gem", "ini"),
    concat!("co-authored", "-by"),
    concat!("generated ", "with"),
    concat!("c2", "pa"),
    concat!("trained", "algorithmic", "media"),
];

/// Termos curtos procurados como palavra (sem letra colada antes ou depois).
/// Também os nomes internos de papel trocados nas notas (ADR 0005), que
/// começam em `ROLE_WORDS_FROM`.
const WORDS: &[&str] = &[
    concat!("g", "pt"),
    concat!("l", "lm"),
    concat!("arqui", "teto"),
    concat!("arqui", "teta"),
    concat!("arqui", "tetos"),
    concat!("arqui", "tetas"),
    concat!("bestia", "rista"),
    concat!("bestia", "ristas"),
];

/// Quantos termos de `WORDS`, a partir do fim, são nomes de papel (ADR 0005).
const ROLE_WORDS: usize = 6;

/// Commits de antes do ADR 0005 cuja mensagem cita um nome de papel (o nome
/// de um ramo num merge). O histórico não se reescreve; só esses três ficam
/// fora da busca dos nomes de papel. Os termos de rastro valem para todos.
const ROLE_WORDS_HISTORIC: &[&str] = &[
    "f3a085545d6", // merge do ADR 0003
    "ebd5eb648b",  // merge do contrato das criaturas
    "fc32457250",  // merge do clippy do xtask
];

/// O nome da tabela do Códice do Mestre, que o banco do site atual usa, e os dois que andam com ele (R27, ADR 0011):
/// passam só exatamente assim e só nos lugares de [`COMPENDIUM_PLACES`]. O termo solto continua barrado em toda
/// parte, e também colado em outra letra (um nome a mais não passa).
const COMPENDIUM_NAMES: &[&str] = &[
    concat!("mesa_", "co", "dex"),
    concat!("co", "dex", "_id"),
    concat!("co", "dex", "/"),
];

/// Onde os nomes de [`COMPENDIUM_NAMES`] podem aparecer: o cliente do Supabase (o código e os testes) e a
/// referência de paridade do Escudo. Um prefixo termina em `/`; o resto é um arquivo só.
const COMPENDIUM_PLACES: &[&str] = &[
    "crates/centelha-supabase/src/",
    "crates/centelha-supabase/tests/",
    "tests/parity/shield-page.json",
];

/// O lugar aceita os nomes do Códice do Mestre.
fn compendium_place(place: &str) -> bool {
    let place = place.replace('\\', "/");
    COMPENDIUM_PLACES.iter().any(|p| {
        if p.ends_with('/') {
            place.starts_with(p)
        } else {
            place == *p
        }
    })
}

/// Apaga (troca por espaço) cada nome exato de [`COMPENDIUM_NAMES`] no texto já em minúsculas. Exato: sem letra,
/// número ou `_` colado antes, nem depois (o terceiro nome já termina na barra).
fn mask_compendium(lower: &[u8]) -> Vec<u8> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = lower.to_vec();
    for name in COMPENDIUM_NAMES {
        let n = name.as_bytes();
        if n.len() > lower.len() {
            continue;
        }
        for i in 0..=lower.len() - n.len() {
            if &lower[i..i + n.len()] != n {
                continue;
            }
            let before = i.checked_sub(1).map(|j| lower[j]);
            let after = lower.get(i + n.len()).copied();
            let closed = n.last() == Some(&b'/');
            if before.is_some_and(word) || (!closed && after.is_some_and(word)) {
                continue;
            }
            out[i..i + n.len()].fill(b' ');
        }
    }
    out
}

/// Termos procurados no metadado de imagem e em arquivo binário.
const BINARY_MARKERS: &[&str] = &[
    concat!("cla", "ude"),
    concat!("anthro", "pic"),
    concat!("open", "ai"),
    concat!("cha", "tgpt"),
    concat!("g", "pt-image"),
    concat!("c2", "pa"),
    concat!("trained", "algorithmic", "media"),
];

/// Um achado: onde e qual termo.
#[derive(Debug)]
pub(crate) struct Finding {
    pub place: String,
    pub term: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: termo proibido \"{}\"", self.place, self.term)
    }
}

/// Procura os termos de texto numa sequência de bytes já em minúsculas.
fn text_terms(lower: &[u8]) -> Vec<&'static str> {
    text_terms_with(lower, true)
}

fn text_terms_with(lower: &[u8], role_words: bool) -> Vec<&'static str> {
    let mut found = Vec::new();
    for term in SUBSTRINGS {
        if find(lower, term.as_bytes(), false) {
            found.push(*term);
        }
    }
    let words = if role_words {
        WORDS
    } else {
        &WORDS[..WORDS.len() - ROLE_WORDS]
    };
    for term in words {
        if find(lower, term.as_bytes(), true) {
            found.push(*term);
        }
    }
    found
}

fn find(hay: &[u8], needle: &[u8], whole_word: bool) -> bool {
    if needle.len() > hay.len() {
        return false;
    }
    (0..=hay.len() - needle.len()).any(|i| {
        if &hay[i..i + needle.len()] != needle {
            return false;
        }
        if !whole_word {
            return true;
        }
        let before = i.checked_sub(1).map(|j| hay[j]);
        let after = hay.get(i + needle.len()).copied();
        !before.is_some_and(|b| b.is_ascii_alphabetic())
            && !after.is_some_and(|b| b.is_ascii_alphabetic())
    })
}

/// Varre um texto (mensagem de commit, nome de arquivo).
pub(crate) fn scan_text(place: &str, text: &str) -> Vec<Finding> {
    text_terms(text.to_ascii_lowercase().as_bytes())
        .into_iter()
        .map(|term| Finding {
            place: place.to_string(),
            term: term.to_string(),
        })
        .collect()
}

/// Varre um arquivo pelo conteúdo: imagem pelo metadado, texto pelos termos,
/// binário pelos marcadores.
pub(crate) fn scan_file(place: &str, path: &Path, bytes: &[u8]) -> Vec<Finding> {
    let mut out = scan_text(&format!("{place} (nome)"), place);
    if let Some(kind) = images::kind_of(path) {
        match images::non_pixel_bytes(kind, bytes) {
            Ok(meta) => out.extend(binary_findings(place, &meta)),
            Err(e) => out.push(Finding {
                place: place.to_string(),
                term: e,
            }),
        }
    } else if std::str::from_utf8(bytes).is_ok() {
        let lower = bytes.to_ascii_lowercase();
        let lower = if compendium_place(place) {
            mask_compendium(&lower)
        } else {
            lower
        };
        out.extend(text_terms(&lower).into_iter().map(|term| Finding {
            place: place.to_string(),
            term: term.to_string(),
        }));
    } else {
        out.extend(binary_findings(place, bytes));
    }
    out
}

fn binary_findings(place: &str, bytes: &[u8]) -> Vec<Finding> {
    let lower = bytes.to_ascii_lowercase();
    BINARY_MARKERS
        .iter()
        .filter(|m| find(&lower, m.as_bytes(), false))
        .map(|m| Finding {
            place: place.to_string(),
            term: (*m).to_string(),
        })
        .collect()
}

fn git(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("git")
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
    Ok(out.stdout)
}

/// `cargo xtask scan`: arquivos versionados (conteúdo e nome) e mensagens de
/// todos os commits do ramo atual. `--no-commits` pula as mensagens.
pub(crate) fn run(args: &[String]) -> Result<(), String> {
    let with_commits = !args.iter().any(|a| a == "--no-commits");
    let mut findings = Vec::new();
    let files = git(&["ls-files", "-z"])?;
    let mut count = 0usize;
    for name in files.split(|&b| b == 0).filter(|n| !n.is_empty()) {
        let name = String::from_utf8_lossy(name).into_owned();
        let path = Path::new(&name);
        // Arquivo apagado na árvore e ainda no índice: nada a ler.
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        findings.extend(scan_file(&name, path, &bytes));
        count += 1;
    }
    let mut commits = 0usize;
    if with_commits && git(&["rev-parse", "--verify", "HEAD"]).is_ok() {
        let log = git(&["log", "--format=%H%n%an <%ae>%n%cn <%ce>%n%B%x00"])?;
        for entry in log.split(|&b| b == 0) {
            let text = String::from_utf8_lossy(entry);
            let text = text.trim_start();
            if text.is_empty() {
                continue;
            }
            let hash = &text[..text.len().min(10)];
            let historic = ROLE_WORDS_HISTORIC.iter().any(|h| text.starts_with(h));
            findings.extend(
                text_terms_with(text.to_ascii_lowercase().as_bytes(), !historic)
                    .into_iter()
                    .map(|term| Finding {
                        place: format!("commit {hash}"),
                        term: term.to_string(),
                    }),
            );
            commits += 1;
        }
    }
    for f in &findings {
        eprintln!("{f}");
    }
    if findings.is_empty() {
        println!("varredura limpa: {count} arquivos, {commits} commits");
        Ok(())
    } else {
        Err(format!("{} achado(s) na varredura", findings.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_terms_ignoring_case() {
        let msg = format!("Ajuste\n\n{}: Fulano", concat!("Co-Authored", "-By"));
        assert_eq!(scan_text("m", &msg).len(), 1);
        assert_eq!(scan_text("m", concat!("feito com Cha", "tGPT")).len(), 1);
    }

    #[test]
    fn short_words_need_boundaries() {
        assert_eq!(scan_text("m", concat!("modelo G", "PT-4")).len(), 1);
        assert!(scan_text("m", concat!("abg", "ptcd")).is_empty());
        assert!(scan_text("m", "Defesa, Absorção e Desgaste").is_empty());
        assert_eq!(
            scan_text("m", concat!("estimativa do Arqui", "teto-RS")).len(),
            1
        );
        assert!(scan_text("m", "Arquitetura e Engenharia").is_empty());
    }

    #[test]
    fn the_compendium_names_pass_only_exact_and_only_in_their_places() {
        let table = concat!("mesa_", "co", "dex");
        let column = concat!("co", "dex", "_id");
        let path = concat!("co", "dex", "/");
        let file =
            |place: &str, text: &str| scan_file(place, Path::new(place), text.as_bytes()).len();
        let supabase = "crates/centelha-supabase/src/shield_page.rs";
        // os três nomes exatos, nos três lugares
        for place in [
            supabase,
            "crates/centelha-supabase/tests/shield_page.rs",
            "tests/parity/shield-page.json",
        ] {
            let text =
                format!("const T: &str = \"{table}\"; \"{column}\" /rest/v1/{table}?id=1 {path}x");
            assert_eq!(file(place, &text), 0, "{place}");
        }
        // o termo solto continua barrado, mesmo nos lugares da exceção
        assert_eq!(file(supabase, concat!("o ", "co", "dex da mesa")), 1);
        // um nome a mais também
        assert_eq!(file(supabase, &format!("{table}x")), 1);
        assert_eq!(file(supabase, &format!("x{column}")), 1);
        assert_eq!(file(supabase, &format!("{column}2")), 1);
        // e os nomes exatos fora dos lugares
        for place in [
            "crates/centelha-telas/src/escudo.rs",
            "tests/parity/group-page.json",
            "crates/centelha-supabase-x/src/a.rs",
            "docs/adr/0011.md",
        ] {
            assert_eq!(file(place, table), 1, "{place}");
            assert_eq!(file(place, column), 1, "{place}");
        }
        // o nome do arquivo não ganha exceção
        assert_eq!(scan_text("n", table).len(), 1);
    }

    #[test]
    fn historic_commits_skip_only_role_words() {
        let role = concat!("merge do ramo arqui", "teto/x");
        assert_eq!(text_terms_with(role.as_bytes(), true).len(), 1);
        assert_eq!(text_terms_with(role.as_bytes(), false), Vec::<&str>::new());
        let trace = concat!("feito com cha", "tgpt");
        assert_eq!(text_terms_with(trace.as_bytes(), false).len(), 1);
        assert_eq!(WORDS.len() - ROLE_WORDS, 2);
    }
}
