//! As probabilidades da Área do Mestre contra a página do site atual, executada
//! (`tests/parity/probabilities.json`, de `tools/parity/probabilities.mjs`): a distribuição da soma dos
//! dados, as chances de `>= X` e de `> D`, a Regra A, e as tabelas inteiras da página, com as cores, os
//! degraus de `regras.dificuldade` e as listas de exemplos.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::probabilities::{
    DIFFICULTIES, PHYSICAL_EXAMPLES, SOCIAL_EXAMPLES, STEP_DESCRIPTIONS, SUMS, Target, at_least,
    dice_text, difficulty_rows, distribution, heat_rows, legend, probability_rows, ruler_rows,
    success, target, totals,
};
use common::{compare, num, read_reference, repo};
use serde_json::{Map, Value, json};

fn target_json(t: Target) -> Value {
    json!({"X": t.x, "p": t.percent, "diff": num(t.diff)})
}

#[test]
fn the_functions_match_the_page() {
    let r = read_reference("probabilities.json");
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let (mut diffs, mut fields) = (Vec::new(), 0);
    for (i, c) in cases.iter().enumerate() {
        let f = c["fn"].as_str().unwrap();
        let a = c["args"].as_array().unwrap();
        let u = |k: usize| a[k].as_u64().unwrap() as u32;
        let got = match f {
            "distN" => json!(distribution(u(0)).into_iter().map(num).collect::<Vec<_>>()),
            "totais" => json!(
                totals(u(0))
                    .into_iter()
                    .map(|(v, p)| json!([v, num(p)]))
                    .collect::<Vec<_>>()
            ),
            "dadosStr" => json!(dice_text(u(0))),
            "pGE" => num(at_least(u(0), a[1].as_i64().unwrap())),
            "pSucesso" => num(success(u(0), a[1].as_i64().unwrap())),
            "alvo" => target_json(target(u(0), a[1].as_f64().unwrap())),
            other => panic!("função desconhecida: {other}"),
        };
        fields += compare(
            &format!("{f}[{i}] {}", Value::Array(a.clone())),
            &got,
            &c["out"],
            &mut diffs,
        );
    }
    println!(
        "probabilities: {} casos, {fields} campos, {} diferenças",
        cases.len(),
        diffs.len()
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças, a primeira: {}",
        diffs.len(),
        diffs[0]
    );
    // o que o teste cobre: cada função tem casos
    for f in ["distN", "totais", "dadosStr", "pGE", "pSucesso", "alvo"] {
        assert!(r["counts"][f].as_u64().unwrap() > 8, "{f}");
    }
}

#[test]
fn the_tables_match_the_page() {
    let r = read_reference("probabilities.json");
    let mut t = r["tables"].clone();
    let changes = common::approved_changes();
    for change in changes["difficulty"].as_array().unwrap() {
        let difficulty = change["difficulty"].as_u64().unwrap();
        let key = difficulty.to_string();
        let row = t["degraus"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|row| row["dif"] == key.as_str())
            .unwrap();
        assert_eq!(
            row["desc"], change["before"],
            "decisão {}",
            change["question"]
        );
        row["desc"] = change["after"].clone();
        assert_eq!(t["DESC_DIF"][&key], change["before"]);
        t["DESC_DIF"][&key] = change["after"].clone();
    }
    let steps = centelha_data::load_difficulty(&repo().join("content")).unwrap();

    let prob = probability_rows();
    let ruler = ruler_rows();
    let heat = heat_rows();
    let mut got = Map::new();
    got.insert("somas".into(), json!(SUMS.collect::<Vec<_>>()));
    got.insert("difs".into(), json!(DIFFICULTIES.collect::<Vec<_>>()));
    got.insert(
        "probRows".into(),
        Value::Array(
            prob.iter()
                .map(|x| {
                    json!({"soma": x.sum, "dados": x.dice, "a80": target_json(x.p80),
                           "a50": target_json(x.p50), "a25": target_json(x.p25)})
                })
                .collect(),
        ),
    );
    got.insert(
        "reguaRows".into(),
        Value::Array(
            ruler
                .iter()
                .map(|x| {
                    let c = |c: centelha_engine::probabilities::RulerCell| {
                        json!({"D": c.difficulty, "p": c.percent})
                    };
                    json!({"soma": x.sum, "dados": x.dice, "f": c(x.easy), "m": c(x.medium), "d": c(x.hard)})
                })
                .collect(),
        ),
    );
    got.insert(
        "heatRows".into(),
        Value::Array(
            heat.iter()
                .map(|x| {
                    json!({"soma": x.sum, "dados": x.dice,
                           "cells": x.cells.iter().map(|c| json!({"p": c.percent, "cor": c.color})).collect::<Vec<_>>()})
                })
                .collect(),
        ),
    );
    got.insert("legenda".into(), json!(legend()));
    got.insert(
        "DESC_DIF".into(),
        Value::Object(
            STEP_DESCRIPTIONS
                .iter()
                .map(|(d, text)| (d.to_string(), json!(text)))
                .collect(),
        ),
    );
    got.insert(
        "degraus".into(),
        Value::Array(
            difficulty_rows(&steps)
                .iter()
                .map(|x| json!({"dif": x.difficulty, "nome": x.name, "soma": x.sum, "desc": x.description}))
                .collect(),
        ),
    );
    got.insert(
        "exFisicas".into(),
        Value::Array(
            PHYSICAL_EXAMPLES
                .iter()
                .map(|e| json!([e.0, e.1, e.2, e.3, e.4]))
                .collect(),
        ),
    );
    got.insert(
        "exSociais".into(),
        Value::Array(
            SOCIAL_EXAMPLES
                .iter()
                .map(|e| json!([e.0, e.1, e.2, e.3]))
                .collect(),
        ),
    );

    let mut diffs = Vec::new();
    let fields = compare("tables", &Value::Object(got), &t, &mut diffs);
    println!(
        "probabilities: {fields} campos das tabelas, {} diferenças",
        diffs.len()
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças, a primeira: {}",
        diffs.len(),
        diffs[0]
    );
    // a página tem 15 Somas, 29 Dificuldades (435 células), 21 cores e 9 degraus
    assert_eq!(
        (prob.len(), heat.len(), heat[0].cells.len(), legend().len()),
        (15, 15, 29, 21)
    );
    assert_eq!(steps.len(), 9);
}
