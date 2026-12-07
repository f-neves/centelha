//! Os textos que o `BestaCard.astro` escreve sozinho contra a fonte
//! (tests/parity/card-astro.json, de tools/parity/card-astro.mjs, que corta os trechos do
//! arquivo da fonte e os executa): a Ameaça em losangos, o uso do poder natural por
//! extenso, o "resiste" e o perfil da Couraça, para cada criatura e forma do
//! `monsters.json` e para uma grade de usos. E as Centelhas que o filtro oferece
//! (`FilterOptions::sparks`) contra o dado de `content/`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use std::collections::HashMap;

use centelha_engine::bestiary_page::filter_options;
use centelha_engine::card_text::{
    CARAPACE_PROFILE_LABELS, ClassMark, ELEMENT_LINES, NO_RULE_LABEL, NO_RULE_TITLE,
    RESISTS_LABELS, USE_PERIODS, VIRTUE_LABELS, VIRTUES_TITLE, appearance_text,
    carapace_profile_label, carapace_text, carapace_title, natural_meta_text, power_class,
    resists_label, sense_class, threat_stars, uses_text, virtues_text,
};
use common::{compare, repo};
use serde_json::{Value, json};

fn pairs(t: &[(&str, &str)]) -> Value {
    Value::Object(t.iter().map(|(k, v)| ((*k).to_owned(), json!(v))).collect())
}

/// A classe como a referência a escreve: o texto (vazio quando não há nada) ou o selo, com o
/// `title` e a palavra que o `<span class="sem-regra">` leva.
fn class_json(mark: &ClassMark) -> Value {
    match mark {
        ClassMark::None => json!(""),
        ClassMark::Text(t) => json!(t),
        ClassMark::Seal => json!({"selo": {"title": NO_RULE_TITLE, "texto": NO_RULE_LABEL}}),
    }
}

#[test]
fn the_card_astro_texts_match_the_source() {
    let r = common::read_reference("card-astro.json");
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let rules = centelha_data::load_rules(&repo().join("content")).unwrap();
    let (mut diffs, mut fields) = (Vec::new(), 0);
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut with_text = 0;
    for (i, c) in cases.iter().enumerate() {
        let f = c["fn"].as_str().unwrap();
        let a = &c["args"];
        *counts.entry(f.to_owned()).or_default() += 1;
        let got = match f {
            "tabelas" => json!({
                "PERIODO": pairs(&USE_PERIODS),
                "RESISTE": pairs(&RESISTS_LABELS),
                "PERFIL": pairs(&CARAPACE_PROFILE_LABELS),
            }),
            "stars" => json!(threat_stars(u32::try_from(a[0].as_u64().unwrap()).unwrap())),
            "perfil" => a[0]
                .as_str()
                .and_then(carapace_profile_label)
                .map_or(Value::Null, |l| json!(l)),
            "resiste" => json!(resists_label(a[0].as_str().unwrap())),
            "couraca" => {
                let profile = a[1].as_str();
                json!({
                    "title": carapace_title(profile.is_some_and(|k| !k.is_empty())),
                    "texto": carapace_text(a[0].as_f64().unwrap(), profile),
                })
            }
            "pnMeta" => json!(natural_meta_text(&a[0])),
            "tabelasCard" => json!({
                "ELEMENT_LINES": ELEMENT_LINES.iter().map(|(k, l, t)| json!([k, l, t])).collect::<Vec<_>>(),
                "VIRTUES": VIRTUE_LABELS.iter().map(|(k, s, n)| json!([k, s, n])).collect::<Vec<_>>(),
                "VIRTUES_TITLE": VIRTUES_TITLE,
            }),
            "virtudes" => json!(virtues_text(&a[0])),
            "aparencia" => json!(appearance_text(&rules, a[0].as_f64().unwrap())),
            "sentido" => class_json(&sense_class(Some(&a[0]))),
            "poderClasse" => class_json(&power_class(Some(&a[0]))),
            "usos" => {
                let text = uses_text(&a[0]);
                if !text.is_empty() {
                    with_text += 1;
                }
                json!(text)
            }
            other => panic!("função desconhecida: {other}"),
        };
        let name = c["id"]
            .as_str()
            .map_or(String::new(), |id| format!(" {id}"));
        fields += compare(
            &format!(
                "{f}[{i}]{name} {}",
                a.to_string().chars().take(60).collect::<String>()
            ),
            &got,
            &c["out"],
            &mut diffs,
        );
    }
    println!(
        "card-astro: {} casos, {fields} campos comparados, {} diferenças ({counts:?})",
        cases.len(),
        diffs.len()
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs[..diffs.len().min(30)].join("\n")
    );
    // o que o teste cobre: toda criatura e forma (353) tem Ameaça e perfil, e a grade de usos é grande
    assert!(
        counts["stars"] >= 353 + 7 && counts["perfil"] >= 353,
        "{counts:?}"
    );
    assert!(
        counts["usos"] > 2500 && counts["resiste"] >= 10,
        "{counts:?}"
    );
    // a Couraça de cada criatura e forma que tem nível (194) mais a grade de 81, e a grade do poder natural
    assert!(
        counts["couraca"] >= 194 + 81 && counts["pnMeta"] >= 169,
        "{counts:?}"
    );
    // o 069: as Virtudes e a Aparência de cada criatura e forma (353) mais a grade, os Sentidos e os Poderes
    assert!(
        counts["virtudes"] >= 353 && counts["aparencia"] >= 353 + 20,
        "{counts:?}"
    );
    assert!(
        counts["sentido"] >= 600 && counts["poderClasse"] >= 1400 && counts["tabelasCard"] == 1,
        "{counts:?}"
    );
    assert!(with_text > 2000, "{with_text}");
}

#[test]
fn every_creature_and_form_has_a_threat_in_the_six_positions_and_a_known_profile() {
    let text = std::fs::read_to_string(repo().join("content/data/monsters.json")).unwrap();
    let cards: Vec<Value> = serde_json::from_str(&text).unwrap();
    let mut views = 0;
    for m in &cards {
        let forms = m["formas"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|f| &f["criatura"]);
        for v in std::iter::once(m).chain(forms) {
            views += 1;
            let n = v["ameaca"].as_u64().unwrap();
            assert!((0..=6).contains(&n), "{}", m["id"]);
            assert_eq!(threat_stars(u32::try_from(n).unwrap()).chars().count(), 6);
            if let Some(k) = v["combate"]["perfilCouraca"].as_str() {
                assert!(
                    carapace_profile_label(k).is_some(),
                    "{} perfil {k}",
                    m["id"]
                );
            }
        }
    }
    assert_eq!(views, 353);
    // acima de 6 a fonte lança erro; aqui vale 6
    assert_eq!(threat_stars(9), threat_stars(6));
}

#[test]
fn the_filter_offers_the_sparks_that_exist_in_the_data_in_numeric_order() {
    let text = std::fs::read_to_string(repo().join("content/data/monsters.json")).unwrap();
    let cards: Vec<Value> = serde_json::from_str(&text).unwrap();
    let sparks = filter_options(&cards).sparks;
    // a conta de fora: os valores que existem, sem repetir, do menor ao maior
    let mut want: Vec<f64> = cards
        .iter()
        .filter_map(|c| c["centelha"].as_f64())
        .collect();
    want.sort_by(f64::total_cmp);
    want.dedup();
    assert_eq!(sparks, want);
    assert!(sparks.len() >= 9, "{sparks:?}");
    // o Tarrasque tem 10, e a lista fixa de 0 a 9 que a página tinha antes não o achava
    assert_eq!(sparks.last(), Some(&10.0));
    assert_eq!(sparks.first(), Some(&0.0));
    assert!(sparks.windows(2).all(|w| w[0] < w[1]));
}
