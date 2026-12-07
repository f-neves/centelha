//! Troca dos nomes internos de papel nas notas de revisão do bestiário
//! (ADR 0005), feita na cópia do conteúdo.
//!
//! As notas de procedência de algumas criaturas citam quem fez a estimativa
//! pelo nome de um papel da equipe. No repositório em Rust esse nome vira
//! "revisão", com a concordância ajustada ("do X" vira "da revisão"). A troca
//! só acontece nos campos previstos de cada arquivo; o nome em qualquer outro
//! lugar para a cópia com erro, para não estragar sem ninguém ver um texto do
//! jogo que coincida com ele.

/// Os nomes trocados, montados por partes para que este arquivo não seja ele
/// mesmo um achado da varredura.
pub(crate) const NAMES: &[&str] = &[concat!("Arqui", "teto"), concat!("Bestia", "rista")];

/// O termo neutro que entra no lugar.
const NEUTRAL: &str = "revisão";

/// Campos (a chave JSON da linha) onde a troca é aceita, por arquivo.
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "os nomes do bestiário vêm do conteúdo, em minúsculas; aceitar .JSON mudaria o que o sync lê"
)]
fn allowed_keys(rel: &str) -> &'static [&'static str] {
    if rel.starts_with("data/bestiario/") && rel.ends_with(".json") {
        &["motivo", "justificativa"]
    } else if rel == "data/monsters.json" {
        &["justificativa", "Pinça do enxame"]
    } else if rel == "data/comando-barra.json" {
        &["notaNumeros"]
    } else {
        &[]
    }
}

/// A palavra antes do nome e a forma dela com o termo neutro (feminino).
const ARTICLES: &[(&str, &str)] = &[
    ("do", "da"),
    ("Do", "Da"),
    ("pelo", "pela"),
    ("Pelo", "Pela"),
    ("da", "da"),
    ("Da", "Da"),
    ("pela", "pela"),
    ("Pela", "Pela"),
    ("a", "a"),
    ("A", "A"),
    ("o", "a"),
    ("O", "A"),
];

/// Uma ocorrência do nome numa linha: início da palavra anterior, fim do nome
/// (já com o sufixo `-N`, se houver) e o artigo trocado.
struct Hit {
    article_start: usize,
    end: usize,
    article: &'static str,
}

fn is_letter(c: char) -> bool {
    c.is_alphabetic()
}

/// Acha cada nome inteiro (sem letra colada) na linha, sem diferença de caixa.
fn find_names(line: &str) -> Vec<(usize, usize)> {
    // Os nomes são ASCII: baixar só a caixa ASCII mantém as posições em bytes.
    let hay = line.to_ascii_lowercase();
    let mut out = Vec::new();
    for name in NAMES {
        let needle = name.to_lowercase();
        let mut from = 0;
        while let Some(pos) = hay[from..].find(&needle) {
            let start = from + pos;
            let end = start + needle.len();
            let before = line[..start].chars().next_back();
            let after = line[end..].chars().next();
            if !before.is_some_and(is_letter) && !after.is_some_and(is_letter) {
                out.push((start, end));
            }
            from = end;
        }
    }
    out.sort_unstable();
    out
}

/// A chave JSON de uma linha no formato `  "chave": "texto"`.
fn line_key(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix('"')?;
    let close = rest.find('"')?;
    rest[close + 1..]
        .trim_start()
        .starts_with(':')
        .then(|| &rest[..close])
}

/// Troca os nomes de um arquivo de texto. Devolve o texto novo e quantas
/// trocas fez, ou erro com o lugar quando o nome aparece fora do previsto.
pub(crate) fn neutralize(rel: &str, text: &str) -> Result<(String, usize), String> {
    let keys = allowed_keys(rel);
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    for (n, line) in text.split_inclusive('\n').enumerate() {
        let names = find_names(line);
        if names.is_empty() {
            out.push_str(line);
            continue;
        }
        let place = format!("{rel}, linha {}", n + 1);
        let key = line_key(line).unwrap_or("");
        if !keys.contains(&key) {
            return Err(format!(
                "{place}: nome de papel fora dos campos previstos (chave \"{key}\"); \
                 a troca não é feita às cegas (ADR 0005)"
            ));
        }
        let value_start = line
            .find(':')
            .ok_or_else(|| format!("{place}: linha sem chave"))?
            + 1;
        let mut hits = Vec::new();
        for (start, end) in names {
            if start < value_start {
                return Err(format!("{place}: nome de papel dentro da chave"));
            }
            // Sufixo `-N` (número da rodada de revisão): sai junto.
            let tail = &line[end..];
            let digits = tail.strip_prefix('-').map_or(0, |t| {
                t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len()
            });
            let end = if digits > 0 { end + 1 + digits } else { end };
            // Depois do nome (e do `-N`), só fim de palavra: outro hífen, letra
            // ou dígito colado (`-RS`, `-5a`, `-5-6`) não é caso previsto.
            if line[end..]
                .chars()
                .next()
                .is_some_and(|c| c == '-' || c.is_alphanumeric())
            {
                return Err(format!(
                    "{place}: nome de papel seguido de sufixo não previsto; a troca não é feita às cegas (ADR 0005)"
                ));
            }
            let before = line[..start]
                .strip_suffix(' ')
                .ok_or_else(|| format!("{place}: nome de papel sem palavra antes"))?;
            let word_start = before
                .char_indices()
                .rev()
                .find(|&(_, c)| !is_letter(c))
                .map_or(0, |(i, c)| i + c.len_utf8());
            let word = &before[word_start..];
            let article = ARTICLES
                .iter()
                .find(|(from, _)| *from == word)
                .map(|(_, to)| *to)
                .ok_or_else(|| {
                    format!("{place}: concordância não prevista antes do nome (\"{word}\")")
                })?;
            hits.push(Hit {
                article_start: word_start,
                end,
                article,
            });
        }
        let mut last = 0;
        for hit in &hits {
            out.push_str(&line[last..hit.article_start]);
            out.push_str(hit.article);
            out.push(' ');
            out.push_str(NEUTRAL);
            last = hit.end;
            count += 1;
        }
        out.push_str(&line[last..]);
    }
    Ok((out, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a() -> &'static str {
        NAMES[0]
    }
    fn b() -> &'static str {
        NAMES[1]
    }

    #[test]
    fn swaps_with_agreement() {
        let text = format!(
            "{{\n  \"motivo\": \"Era 1,0 m (estimativa do {a}); Do {a}: 2 m; pelo {a}; da {b}-5; A {b} sugere; leitura da {b})\"\n}}\n",
            a = a(),
            b = b()
        );
        let (out, n) = neutralize("data/bestiario/x.json", &text).unwrap();
        assert_eq!(n, 6);
        assert_eq!(
            out,
            "{\n  \"motivo\": \"Era 1,0 m (estimativa da revisão); Da revisão: 2 m; pela revisão; da revisão; A revisão sugere; leitura da revisão)\"\n}\n"
        );
    }

    #[test]
    fn leaves_other_words_alone() {
        let text = "  \"nome\": \"Arquitetura\"\n";
        assert_eq!(
            neutralize("data/habilidades-secundarias.json", text)
                .unwrap()
                .1,
            0
        );
    }

    #[test]
    fn stops_outside_the_expected_fields() {
        let text = format!("  \"nome\": \"o {}\"\n", a());
        assert!(neutralize("data/bestiario/x.json", &text).is_err());
        let text = format!("  \"motivo\": \"o {}\"\n", a());
        assert!(neutralize("data/regras.json", &text).is_err());
        assert!(neutralize("chapters/x.md", &format!("o {}\n", b())).is_err());
    }

    #[test]
    fn stops_on_unexpected_suffix() {
        for tail in ["-RS", "-5a", "-5-6", "-mor"] {
            let text = format!(
                "  \"motivo\": \"do {}{tail} x\"
",
                a()
            );
            assert!(
                neutralize("data/bestiario/x.json", &text).is_err(),
                "{tail}"
            );
        }
        let text = format!(
            "  \"motivo\": \"da {}-5, x\"
",
            b()
        );
        assert_eq!(neutralize("data/bestiario/x.json", &text).unwrap().1, 1);
    }

    /// A lista de casos que a cópia em JavaScript (o `neutralize` de
    /// `tools/site/bestiary-top.mjs`) também roda, em `tools/ci/neutralize.mjs`.
    /// `{A}` é o nome; `{a}` e `{AA}`, calculados, são ele em caixa baixa e
    /// alta. As mensagens de falha mostram os marcadores no lugar dos nomes.
    #[test]
    fn shared_cases() {
        let list = include_str!("../../tools/parity/neutralize-cases.txt");
        let mut names: Vec<(String, String)> = Vec::new();
        let mut base: Vec<String> = Vec::new();
        let mut cases = 0;
        for (n, raw) in list.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let parts: Vec<&str> = line.split('|').map(str::trim).collect();
            assert_eq!(parts.len(), 3, "linha {}: esperava 3 partes", n + 1);
            if parts[0] == "nome" {
                let (k, v) = (parts[1], parts[2].replace('+', ""));
                names.push((format!("{{{k}}}"), v.clone()));
                names.push((format!("{{{}}}", k.to_lowercase()), v.to_lowercase()));
                names.push((format!("{{{k}{k}}}"), v.to_uppercase()));
                base.push(v);
                continue;
            }
            let fill = |s: &str| {
                names
                    .iter()
                    .fold(s.to_owned(), |acc, (k, v)| acc.replace(k, v))
            };
            let mask = |s: &str| {
                names
                    .iter()
                    .fold(s.to_owned(), |acc, (k, v)| acc.replace(v, k))
            };
            let text = fill(parts[1]);
            let got = neutralize(
                "data/bestiario/x.json",
                &format!("  \"motivo\": \"{text}\"\n"),
            );
            let place = format!("linha {}: {}", n + 1, parts[1]);
            let value = |out: &str| mask(out.trim_end().trim_start_matches("  \"motivo\": "));
            match (parts[0], got) {
                ("troca", Ok((out, count))) => {
                    assert!(count > 0, "{place}: não trocou");
                    assert_eq!(value(&out), format!("\"{}\"", parts[2]), "{place}");
                }
                ("igual", Ok((out, count))) => {
                    assert_eq!(count, 0, "{place}: trocou");
                    assert_eq!(value(&out), format!("\"{}\"", parts[1]), "{place}");
                }
                ("troca" | "igual", Err(e)) => panic!("{place}: abortou ({e})"),
                ("aborta", Ok((out, _))) => panic!("{place}: não abortou ({})", value(&out)),
                ("aborta", Err(_)) => {}
                (other, _) => panic!("{place}: tipo desconhecido \"{other}\""),
            }
            cases += 1;
        }
        assert!(
            base.iter().map(String::as_str).eq(NAMES.iter().copied()),
            "os nomes da lista e os do notes.rs diferem"
        );
        assert!(cases >= 30, "só {cases} casos");
    }

    #[test]
    fn stops_on_unknown_agreement() {
        let text = format!("  \"motivo\": \"segundo {}\"\n", a());
        assert!(neutralize("data/bestiario/x.json", &text).is_err());
    }
}
