//! A lista da página `marcadores/` contra o site atual, executado (`tests/parity/markers.json`, de
//! `tools/parity/markers.mjs`): para cada lista de marcadores, o que a página escreve, e o bloco de dados
//! que o gerador escreve (`centelha_data::markers`) com tudo o que ela mostra de cada Técnica e de cada
//! Arte. O desenho de cada item é da página; aqui um formatador de teste escreve o HTML do site atual
//! sobre o que o motor devolve.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::js;
use centelha_engine::markers::{MarkerList, NOTHING_AVAILABLE, NOTHING_MARKED, marker_list};
use common::{compare, read_reference, repo};
use serde_json::{Value, json};

const BASE: &str = "/centelha-rpg";

/// O que o `render` do site atual escreve em `#mk-out`.
fn html(list: &MarkerList<'_>) -> String {
    match list {
        MarkerList::NothingMarked => format!("<p class=\"muted\">{NOTHING_MARKED}</p>"),
        MarkerList::NothingAvailable => format!("<p class=\"muted\">{NOTHING_AVAILABLE}</p>"),
        MarkerList::Items { techniques, arts } => {
            let mut h = String::new();
            if !techniques.is_empty() {
                h += "<h2>Técnicas</h2><ul class=\"mk-list\">";
                for t in techniques {
                    h += &format!(
                        "<li><a href=\"{BASE}/caminhos/{}#{}\">{}</a> <span class=\"muted\">N{}</span>\n       <button class=\"rm\" data-bm=\"tecnica:{}\" aria-label=\"Remover\">★</button></li>",
                        t.path(),
                        t.id(),
                        t.name(),
                        js::number_to_string(t.level()),
                        t.id()
                    );
                }
                h += "</ul>";
            }
            if !arts.is_empty() {
                h += "<h2>Artes</h2><ul class=\"mk-list\">";
                for a in arts {
                    h += &format!(
                        "<li><a href=\"{BASE}/artes/catalogo#{}\">{}</a> <span class=\"muted\">{}</span>\n       <button class=\"rm\" data-bm=\"arte:{}\" aria-label=\"Remover\">★</button></li>",
                        a.id(),
                        a.name(),
                        a.category(),
                        a.id()
                    );
                }
                h += "</ul>";
            }
            h
        }
    }
}

fn blocks() -> centelha_data::MarkerBlocks {
    centelha_data::load_marker_blocks(&repo().join("content")).unwrap()
}

#[test]
fn the_list_is_what_the_current_page_writes() {
    let r = read_reference("markers.json");
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let b = blocks();
    let techniques = centelha_data::parse_marker_techniques(&b.techniques).unwrap();
    let arts = centelha_data::parse_marker_arts(&b.arts).unwrap();
    let mut wrong = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let ids: Vec<String> = c["args"][0]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        let got = html(&marker_list(&ids, &techniques, &arts));
        if got != c["out"].as_str().unwrap() {
            wrong.push(i);
        }
    }
    assert!(
        wrong.is_empty(),
        "{} listas fora: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(10)]
    );
}

#[test]
fn the_block_carries_everything_the_list_shows() {
    let r = read_reference("markers.json");
    let b = blocks();
    let got = json!({
        "tecnicas": serde_json::from_str::<Value>(&b.techniques).unwrap(),
        "artes": serde_json::from_str::<Value>(&b.arts).unwrap(),
    });
    let mut diffs = Vec::new();
    let fields = compare("data", &got, &r["data"], &mut diffs);
    assert!(
        diffs.is_empty(),
        "{} diferenças, a primeira: {}",
        diffs.len(),
        diffs[0]
    );
    // cada Técnica traz 4 campos e cada Arte, 3 (ver `centelha_data::markers`)
    let (t, a) = (
        r["data"]["tecnicas"].as_array().unwrap().len(),
        r["data"]["artes"].as_array().unwrap().len(),
    );
    assert_eq!(fields, t * 4 + a * 3);
}
