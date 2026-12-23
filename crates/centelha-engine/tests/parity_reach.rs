//! O alcance do corpo a corpo contra o da fonte (tests/parity/reach.json, de tools/parity/reach.mjs): todo ataque do
//! bestiário e das formas, cada arma do catálogo em cada Tamanho, e os três apoios.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use std::collections::BTreeMap;

use centelha_engine::reach::{NoReach, ReachBlow, ReachBody, ReachRules};
use common::{read_reference, repo};
use serde_json::Value;

fn read(name: &str) -> String {
    std::fs::read_to_string(repo().join("content/data").join(name)).unwrap()
}

#[test]
fn the_reach_of_every_attack_is_the_one_of_the_source() {
    let rules = ReachRules::from_json(&read("regras.json")).unwrap();
    let weapons: Vec<Value> = serde_json::from_str(&read("armas.json")).unwrap();
    let weapon = |id: &str| weapons.iter().find(|w| w["id"] == id).map(|w| &w["arma"]);
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let reference = read_reference("reach.json");
    for case in reference["cases"].as_array().unwrap() {
        let id = case["id"].as_str().unwrap();
        let (a, c) = (&case["ataque"], &case["corpo"]);
        let body = ReachBody {
            support: c["apoio"].as_str(),
            height: c["altura"].as_f64(),
            length: c["comprimento"].as_f64(),
        };
        let size = a["tamanho"].as_str();
        let got = if let Some(w) = a["arma"].as_str() {
            match weapon(w) {
                None => Err(NoReach::UnknownWeapon),
                Some(_) if w == "desarmado" => rules.attack(&body, ReachBlow::Unarmed),
                Some(x) => rules.attack(
                    &body,
                    ReachBlow::Weapon {
                        class: x["classe"].as_str().unwrap(),
                        speed: x["ticks"].as_f64().unwrap(),
                        size,
                    },
                ),
            }
        } else {
            rules.attack(
                &body,
                ReachBlow::Natural {
                    part: a["parte"].as_str(),
                    class: a["classe"].as_str().unwrap(),
                    speed: a["pgr"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| x.as_f64().unwrap())
                        .sum(),
                    size,
                },
            )
        };
        let expected = case["out"]["valor"].as_f64().ok_or_else(|| {
            match case["out"]["motivo"].as_str().unwrap() {
                "distancia" => NoReach::Ranged,
                "arma-desconhecida" => NoReach::UnknownWeapon,
                "sem-medida" => NoReach::NoMeasure,
                other => panic!("{id}: motivo {other}"),
            }
        });
        assert_eq!(got, expected, "{id}");
        let kind = id.split('/').next().unwrap();
        let outcome = expected.map_or_else(|e| format!("{e:?}"), |_| "valor".to_owned());
        *seen.entry(format!("{kind} {outcome}")).or_default() += 1;
    }
    for (kind, min) in [
        ("bestiario valor", 480),
        ("bestiario Ranged", 40),
        ("arma valor", 200),
        ("arma UnknownWeapon", 1),
        ("natural valor", 200),
        ("natural UnknownWeapon", 40),
        ("corpo valor", 40),
        ("corpo NoMeasure", 20),
    ] {
        let n = seen.get(kind).copied().unwrap_or(0);
        assert!(n >= min, "{kind}: só {n} casos ({seen:?})");
    }
}

#[test]
fn a_rule_without_a_number_says_which_one() {
    let mut v: Value = serde_json::from_str(&read("regras.json")).unwrap();
    v["combate"]["alcance"]["corpoACorpo"]["arma"]["passaDaMao"]
        .as_object_mut()
        .unwrap()
        .shift_remove("haste");
    let e = ReachRules::from_json(&v.to_string()).unwrap_err();
    assert!(e.ends_with("falta arma/passaDaMao/haste"), "{e}");
}

/// As duas células da tabela do capítulo que ficam meio passo abaixo da conta (1,27 e 3,97 m): a fórmula é a dos dados,
/// e a tabela é a leitura do Mestre em passos de meio metro.
const BELOW_THE_FORMULA: [(&str, &str); 2] = [("Enorme", "media"), ("Enorme", "haste de Guerra")];

/// A conta contra a tabela de `combate.md`, "Alcance do corpo a corpo": o corpo de um bípede e o que cada classe soma,
/// arredondados ao meio metro.
#[test]
fn the_reach_is_the_one_of_the_chapter_in_half_meters() {
    let rules = ReachRules::from_json(&read("regras.json")).unwrap();
    let chapter = std::fs::read_to_string(repo().join("content/chapters/combate.md")).unwrap();
    let table: Vec<Vec<String>> = chapter
        .lines()
        .skip_while(|l| !l.starts_with("| Tamanho (bípede) | Corpo |"))
        .take_while(|l| l.starts_with('|'))
        .skip(2)
        .map(|l| {
            l.trim_matches('|')
                .split('|')
                .map(|c| c.trim().replace(',', "."))
                .collect()
        })
        .collect();
    let half = |m: f64| (m * 2.0).round() / 2.0;
    // As alturas são as medianas dos bípedes do bestiário em cada Tamanho.
    let sizes = [
        ("Pequeno", "pequeno", 1.0, "0.5 m"),
        ("Médio", "medio", 1.8, "0.5 a 1 m"),
        ("Grande", "grande", 3.0, "1 m"),
        ("Enorme", "enorme", 6.0, "2.5 m"),
    ];
    let classes = [
        ("leve", "leve", 5.0),
        ("media", "media", 6.0),
        ("pesada", "pesada", 7.0),
        ("haste média", "haste", 6.0),
        ("haste de Guerra", "haste", 7.0),
    ];
    assert_eq!(table.len(), sizes.len(), "{table:?}");
    for (row, (name, size, height, body_text)) in table.iter().zip(sizes) {
        assert_eq!(row[0], name);
        assert_eq!(row[1], body_text, "{name}: a coluna do corpo mudou");
        let body = ReachBody {
            support: Some("bipede"),
            height: Some(height),
            length: None,
        };
        let bare = rules.attack(&body, ReachBlow::Unarmed).unwrap();
        let low: f64 = body_text.split(' ').next().unwrap().parse().unwrap();
        assert_eq!(half(bare), low, "{name}: o corpo, {bare} m");
        for (cell, (class_name, class, speed)) in row[2..].iter().zip(classes) {
            let blow = ReachBlow::Weapon {
                class,
                speed,
                size: Some(size),
            };
            let adds = rules.attack(&body, blow).unwrap() - bare;
            let book: f64 = cell.trim_start_matches('+').parse().unwrap();
            // Um quarto de metro é o erro do arredondamento ao meio passo.
            let off = adds - book;
            let nearest = off.abs() < 0.251;
            let below = BELOW_THE_FORMULA.contains(&(name, class_name));
            assert_eq!(
                nearest, !below,
                "{name}, {class_name}: {adds} m, no livro {cell}"
            );
            assert!(
                off.abs() < 0.5,
                "{name}, {class_name}: {adds} m, no livro {cell}"
            );
        }
    }
}
