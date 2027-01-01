//! A Referência relâmpago do Escudo (`mesa.astro` do site atual, F8): as tabelas que o mestre consulta no meio da
//! cena, tiradas de `regras.json` no build: a régua de Dificuldade, os limiares de ferimento, os modificadores de
//! combate (com o teto dos bônus e o porte no acerto) e a Defesa zerada.
//!
//! O teste compara o HTML com o do site anterior (`tests/parity/shield-page.json`, campo `reference`)
//! e aplica as mudanças aprovadas à referência em memória.

use leptos::serde_json::Value;

use super::escape_html;

/// O número como o JSX o escreve (`String(n)`; os da referência são inteiros).
fn num(v: &Value) -> String {
    match v {
        Value::Number(n) => n.as_i64().map_or_else(
            || n.as_f64().map_or_else(String::new, |f| f.to_string()),
            |i| i.to_string(),
        ),
        Value::String(s) => escape_html(s),
        _ => String::new(),
    }
}

fn text(v: &Value) -> String {
    escape_html(v.as_str().unwrap_or_default())
}

/// `sinalTxt(n)`: `+n` ou `−n` (o zero também leva o menos tipográfico, como no site atual).
fn sign(n: i64) -> String {
    if n > 0 {
        format!("+{n}")
    } else {
        format!("\u{2212}{}", n.unsigned_abs())
    }
}

/// O número de uma penalidade da tabela de ferimentos: `null` é o travessão; o zero é "0".
fn penalty(v: &Value) -> String {
    match v.as_i64() {
        None if v.is_null() => "\u{2014}".to_owned(),
        Some(0) | None => "0".to_owned(),
        Some(n) => n.to_string(),
    }
}

/// `dif`, `desafio`, `aaltura` de cada degrau.
fn difficulty_rows(rules: &Value) -> String {
    rules["dificuldade"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            format!(
                "<tr><td class=\"num\">{}</td><td>{}</td><td class=\"muted\">{}</td></tr>",
                num(&a["dif"]),
                text(&a["desafio"]),
                text(&a["aaltura"])
            )
        })
        .collect::<Vec<_>>()
        .concat()
}

/// O estado da faixa. Na de 0%, o nome sai das marcas do dano, que a tabela não sabe: diz os dois, como o livro.
fn wound_state(rules: &Value, band: &Value) -> String {
    let fallen = &rules["morte"];
    match fallen["estadoQuedaNaoLetal"].as_str() {
        Some(nonlethal) if band["estado"] == fallen["estadoQueda"] => {
            format!("{} ou {}", escape_html(nonlethal), text(&band["estado"]))
        }
        _ => text(&band["estado"]),
    }
}

fn wound_rows(rules: &Value) -> String {
    rules["ferimentos"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| {
            let range = if f["minPct"] == f["maxPct"] {
                num(&f["minPct"])
            } else {
                format!("{}–{}", num(&f["minPct"]), num(&f["maxPct"]))
            };
            let dice = match f["penAcaoDados"].as_i64() {
                None if f["penAcaoDados"].is_null() => "\u{2014}".to_owned(),
                Some(0) | None => "0".to_owned(),
                Some(n) => format!("{}d6", sign(n)),
            };
            format!(
                "<tr><td class=\"num\">{range}%</td><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{dice}</td><td class=\"num\">{}</td></tr>",
                wound_state(rules, f),
                penalty(&f["penAcao"]),
                penalty(&f["penDefesa"])
            )
        })
        .collect::<Vec<_>>()
        .concat()
}

fn modifier_rows(rules: &Value) -> String {
    rules["combateTatico"]["modificadores"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let v = m["valor"].as_i64().unwrap_or(0);
            let value = if v > 0 {
                format!("+{v}")
            } else {
                v.to_string()
            };
            format!(
                "<tr><td>{}</td><td class=\"num\">{value}</td><td class=\"muted\">{}</td></tr>",
                text(&m["nome"]),
                text(&m["nota"])
            )
        })
        .collect::<Vec<_>>()
        .concat()
}

fn zeroed_rows(rules: &Value) -> String {
    rules["combateTatico"]["defesaZerada"]["linhas"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|z| {
            let cell = |k: &str| {
                if z["tipo"] == "zera" {
                    "0".to_owned()
                } else {
                    sign(z[k].as_i64().unwrap_or(0))
                }
            };
            format!(
                "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                text(&z["nome"]),
                cell("esquiva"),
                cell("bloqueio")
            )
        })
        .collect::<Vec<_>>()
        .concat()
}

/// O miolo da `<div class="ref-rapida">`: os três `<details>`.
#[must_use]
pub fn inner_html(rules: &Value) -> String {
    format!(
        concat!(
            "<details open><summary>Dificuldades</summary><div class=\"tab-wrap\"><table class=\"tab-mesa\"><thead><tr><th class=\"num\">Dif</th><th>Desafio</th><th>À altura de</th></tr></thead><tbody>{}</tbody></table></div>",
            "<p class=\"muted nota-mini\">Sucesso quando o <strong>total supera</strong> a Dificuldade. Cada 6 pontos acima é uma <strong>Margem</strong>.</p></details>",
            "<details><summary>Limiares de Ferimento</summary><div class=\"tab-wrap\"><table class=\"tab-mesa\"><thead><tr><th>Vida</th><th>Estado</th><th class=\"num\">Ação</th><th class=\"num\">Ação (dado)</th><th class=\"num\">Defesa</th></tr></thead><tbody>{}</tbody></table></div></details>",
            "<details><summary>Modificadores de combate</summary><div class=\"tab-wrap\"><table class=\"tab-mesa\"><thead><tr><th>Situação</th><th class=\"num\">Defesa</th><th>Quando</th></tr></thead><tbody>{}</tbody></table></div>",
            "<p class=\"muted nota-mini\">Os <strong>bônus</strong> de Defesa vão até <strong>+{}</strong>; as <strong>penalidades não têm teto</strong>; a Defesa <strong>nunca fica abaixo de 0</strong>. O tamanho entra no <em>acerto</em>, sem teto: <strong>+{} por categoria</strong>, e no corpo a corpo só o menor ganha.</p>",
            "<div class=\"tab-wrap\"><table class=\"tab-mesa\"><thead><tr><th>Defesa zerada ou cego</th><th class=\"num\">Esquiva</th><th class=\"num\">Bloqueio</th></tr></thead><tbody>{}</tbody></table></div></details>",
        ),
        difficulty_rows(rules),
        wound_rows(rules),
        modifier_rows(rules),
        num(&rules["combateTatico"]["bonusCap"]),
        num(&rules["porteAcerto"]["reforma"]["porCategoria"]),
        zeroed_rows(rules),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    #[test]
    fn the_reference_is_the_one_of_the_site() {
        let rules: Value = leptos::serde_json::from_str(
            &std::fs::read_to_string(repo().join("content/data/regras.json")).unwrap(),
        )
        .unwrap();
        let parity: Value = leptos::serde_json::from_str(
            &std::fs::read_to_string(repo().join("tests/parity/shield-page.json")).unwrap(),
        )
        .unwrap();
        let got = format!("<div class=\"ref-rapida\">{}</div>", inner_html(&rules));
        let changes: Value = leptos::serde_json::from_str(include_str!(
            "../../../../tools/parity/approved-changes.json"
        ))
        .unwrap();
        let change = &changes["shield"];
        let mut want = parity["reference"].as_str().unwrap().to_owned();
        for sum in change["sums"].as_array().unwrap() {
            let sum = sum.as_str().unwrap();
            let cell = |key: &str| {
                let label = change[key].as_str().unwrap();
                format!("<td class=\"muted\">{sum} · {label}</td>")
            };
            let old = cell("before");
            assert_eq!(
                want.matches(&old).count(),
                1,
                "decisão {}",
                change["question"]
            );
            want = want.replacen(&old, &cell("after"), 1);
        }
        let wound = &change["wound"];
        let cell = |key: &str| format!("<td>{}</td>", wound[key].as_str().unwrap());
        assert_eq!(want.matches(&cell("before")).count(), 1);
        want = want.replacen(&cell("before"), &cell("after"), 1);
        assert_eq!(got, want);
    }
}
