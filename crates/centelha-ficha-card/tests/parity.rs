//! A ficha resumida contra o site atual (`tests/parity/ficha-card.json`, de `tools/parity/ficha-card.mjs`):
//! o `cardFichaHTML` do `ficha-card.ts` executado, com o dicionário que o `nomes-ficha.json.ts` serve.
//!
//! O dicionário daqui sai de `content/data/` ([`centelha_ficha_card::data_json`], o mesmo arquivo que o site
//! grava em `dados/`) e tem de ser o da referência; o card, montado com ele e com as tabelas lidas do mesmo
//! arquivo, tem de dar o mesmo HTML para cada ficha do lote, para a grade de opções, para as fichas com
//! HTML nos textos e sem o dicionário. O HTML é comparado sem os espaços entre etiquetas, como o gerador o
//! grava.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use centelha_ficha_card::{CardData, Opts, card_html, data_json};
use serde_json::Value;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(name: &str) -> Value {
    let path = repo().join("tests/parity").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// `>\s+<` vira `><`, e as pontas aparadas (o `squeeze` do gerador).
fn squeeze(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let chars: Vec<char> = html.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        out.push(chars[i]);
        if chars[i] == '>' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j > i + 1 && j < chars.len() && chars[j] == '<' {
                i = j;
                continue;
            }
        }
        i += 1;
    }
    out.trim().to_owned()
}

fn opts(v: &Value) -> Opts {
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    Opts {
        retrato: text("retrato"),
        mesa: text("mesa"),
        nome: text("nome"),
        pos: v.get("pos").cloned(),
    }
}

/// Uma diferença aprovada pelo autor (`sheetCards` de
/// `tools/parity/approved-changes.json`): no card `group`/`id`, o trecho
/// `before` da referência vira `after`. A referência gravada não se edita.
struct Approved {
    question: String,
    group: String,
    id: String,
    before: String,
    after: String,
    used: bool,
}

fn approved() -> Vec<Approved> {
    let path = repo().join("tools/parity/approved-changes.json");
    let v: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let text = |c: &Value, k: &str| c[k].as_str().unwrap().to_owned();
    v["sheetCards"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|c| Approved {
                    question: c["question"].to_string(),
                    group: text(c, "group"),
                    id: text(c, "id"),
                    before: text(c, "before"),
                    after: text(c, "after"),
                    used: false,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Diferença de propósito (tarefa 157, pedido do autor de 29/12/2026): no lugar da faísca com o número, um símbolo só, o do
/// nível; com a Centelha 0, que não mostrava nada, o contorno.
fn one_symbol(want: &str) -> String {
    let symbol = |n: &str| {
        format!(
            "<span class=\"fr-cent\" role=\"img\" aria-label=\"Centelha {n}\" title=\"Centelha {n}\">{}</span>",
            centelha_simbolo::svg(n.parse().unwrap())
        )
    };
    let old = "<span class=\"fr-cent\" title=\"Centelha ";
    let Some((before, rest)) = want.split_once(old) else {
        let (before, after) = want.split_once("</figure>").unwrap();
        return format!("{before}{}</figure>{after}", symbol("0"));
    };
    let (n, rest) = rest.split_once('"').unwrap();
    let (_, after) = rest.split_once("</span>").unwrap();
    format!("{before}{}{after}", symbol(n))
}

struct Run {
    data: CardData,
    sheets: HashMap<String, Value>,
    approved: Vec<Approved>,
    diffs: Vec<String>,
    count: usize,
}

impl Run {
    fn check(&mut self, group: &str, id: &str, sheet: &Value, o: &Opts, names: bool, want: &str) {
        let mut want = want.to_owned();
        for a in self
            .approved
            .iter_mut()
            .filter(|a| a.group == group && a.id == id)
        {
            assert_eq!(
                want.matches(a.before.as_str()).count(),
                1,
                "resposta {}: o trecho aprovado não está uma vez em {group} {id}",
                a.question
            );
            want = want.replacen(a.before.as_str(), a.after.as_str(), 1);
            a.used = true;
        }
        let want = one_symbol(&want);
        let got = card_html(
            &self.data.tables,
            if names {
                self.data.names.as_ref()
            } else {
                None
            },
            sheet,
            o,
        );
        self.count += 1;
        if squeeze(&got) != want {
            self.diffs
                .push(format!("{group} {id} {o:?}:\n  Rust {got}\n  site {want}"));
        }
    }
}

#[test]
fn the_names_are_the_ones_the_site_serves() {
    let r = read("ficha-card.json");
    let data: Value = serde_json::from_str(&data_json(&repo().join("content")).unwrap()).unwrap();
    assert_eq!(data["nomes"], r["names"]);
}

#[test]
fn the_card_is_the_site_card_for_every_sheet() {
    let r = read("ficha-card.json");
    let sheets_ref = read("sheets.json");
    let sheets: HashMap<String, Value> = sheets_ref["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["id"].as_str().unwrap().to_owned(), s["ficha"].clone()))
        .collect();
    let hostile: HashMap<String, Value> = r["hostis"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| (h["id"].as_str().unwrap().to_owned(), h["ficha"].clone()))
        .collect();
    let mut run = Run {
        data: CardData::parse(&data_json(&repo().join("content")).unwrap()).unwrap(),
        sheets,
        approved: approved(),
        diffs: Vec::new(),
        count: 0,
    };
    let none = Opts::default();
    for c in r["fichas"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let sheet = run.sheets[id].clone();
        run.check(
            "fichas",
            id,
            &sheet,
            &none,
            true,
            c["html"].as_str().unwrap(),
        );
    }
    for c in r["opcoes"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let sheet = run.sheets[id].clone();
        run.check(
            "opcoes",
            id,
            &sheet,
            &opts(&c["opts"]),
            true,
            c["html"].as_str().unwrap(),
        );
    }
    for c in r["hostis"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        run.check(
            "hostis",
            id,
            &c["ficha"],
            &none,
            true,
            c["html"].as_str().unwrap(),
        );
    }
    for c in r["semNomes"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        let sheet = hostile
            .get(id)
            .or_else(|| run.sheets.get(id))
            .unwrap()
            .clone();
        run.check(
            "semNomes",
            id,
            &sheet,
            &none,
            false,
            c["html"].as_str().unwrap(),
        );
    }
    assert!(run.count >= 360, "só {} cards", run.count);
    if let Some(a) = run.approved.iter().find(|a| !a.used) {
        panic!(
            "resposta {}: o card {} {} aprovado não foi conferido",
            a.question, a.group, a.id
        );
    }
    let shown: Vec<&String> = run.diffs.iter().take(4).collect();
    assert!(
        run.diffs.is_empty(),
        "{} de {} cards diferentes; os primeiros:\n{}",
        run.diffs.len(),
        run.count,
        shown
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}
