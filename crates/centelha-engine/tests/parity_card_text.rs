//! Os textos e a ordem do card do bestiário contra o TypeScript
//! (tests/parity/card-text.json, de tools/parity/card-text.mjs): as tabelas, o
//! elemento por extenso, a locomoção, as Habilidades de treino, o pool e o dano
//! do ataque, a Justificativa, o `base` do poder natural e a nota da linha de
//! PV, sobre os 333 cards e as 20 formas do `monsters.json` e sobre casos de borda.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use std::collections::HashMap;

use centelha_data::bestiary::HpLine;
use centelha_engine::bestiary_card::HpLineInZone;
use centelha_engine::card_text::{
    ATTRIBUTE_LABELS, CREATURE_ONLY_SKILLS, ELEMENT_LABELS, LOCOMOTION_MODES, NATURAL_BASE_NOTE,
    NO_LOCOMOTION, NaturalBase, TrainedSkill, base_text, element_label, format_damage, format_pool,
    hp_line_text, justification_text, locomotion_of, training_of, training_text,
};
use common::{compare, num, repo};
use serde_json::{Value, json};

fn names(file: &str) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(repo().join("content/data").join(file)).unwrap();
    let list: Value = serde_json::from_str(&text).unwrap();
    list.as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["id"].as_str().unwrap().to_owned(),
                h["nome"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn map_of(v: &Value) -> HashMap<String, String> {
    v.as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
        .collect()
}

fn skills(list: &[TrainedSkill]) -> Value {
    Value::Array(
        list.iter()
            .map(|s| json!({"id": s.id, "nome": s.name, "valor": num(s.value)}))
            .collect(),
    )
}

fn pairs(t: &[(&str, &str)]) -> Value {
    Value::Object(t.iter().map(|(k, v)| ((*k).to_owned(), json!(v))).collect())
}

#[test]
fn the_card_texts_match_typescript() {
    let r = common::read_reference("card-text.json");
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let catalog: HashMap<String, String> = names("habilidades.json")
        .into_iter()
        .chain(names("habilidades-secundarias.json"))
        .collect();
    let (mut diffs, mut fields) = (Vec::new(), 0);
    let mut counts: HashMap<String, usize> = HashMap::new();
    let mut non_empty_hp = 0;
    for (i, c) in cases.iter().enumerate() {
        let f = c["fn"].as_str().unwrap();
        let a = &c["args"];
        *counts.entry(f.to_owned()).or_default() += 1;
        let got = match f {
            "tabelas" => json!({
                "ELEM": pairs(&ELEMENT_LABELS),
                "ATR": ATTRIBUTE_LABELS.iter().map(|(k, a, n)| json!([k, a, n])).collect::<Vec<_>>(),
                "LOCO": LOCOMOTION_MODES.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>(),
                "SEM_LOCOMOCAO": pairs(&NO_LOCOMOTION),
                "HABILIDADES_SO_DE_CRIATURA": pairs(&CREATURE_ONLY_SKILLS),
                "BASE_NOTA": NATURAL_BASE_NOTE,
            }),
            "elem" => json!(element_label(a[0].as_str().unwrap())),
            "locoDe" => {
                let list = locomotion_of(&a[0]);
                json!({
                    "lista": list.iter().map(|m| json!({"nome": m.name, "k": m.key, "v": m.value.clone().unwrap_or(Value::Null)})).collect::<Vec<_>>(),
                    "textos": list.iter().map(|m| json!(m.text())).collect::<Vec<_>>(),
                })
            }
            "habilidadesDeTreino" => {
                let by_id = if a[1].is_null() {
                    catalog.clone()
                } else {
                    map_of(&a[1])
                };
                let t = training_of(&a[0], &by_id);
                json!({
                    "primarias": skills(&t.primary),
                    "secundarias": skills(&t.secondary),
                    "txtPrimarias": training_text(&t.primary),
                    "txtSecundarias": training_text(&t.secondary),
                })
            }
            "fmtPool" => json!(format_pool(a[0].as_str().unwrap())),
            "fmtDano" => json!(format_damage(a[0].as_str().unwrap())),
            "justTxt" => json!(justification_text(a[0].as_str().unwrap_or(""))),
            "baseTxt" => {
                let b = a[0].as_object().map(|b| NaturalBase {
                    art: b["arte"].as_str().unwrap(),
                    level: b["nivel"].as_f64().unwrap(),
                });
                json!(base_text(b, &map_of(&a[1])))
            }
            "linhaPVTxt" => {
                let z = a[0].as_object().map(|z| HpLineInZone {
                    zone_kg: [
                        z["zonaKg"][0].as_f64().unwrap(),
                        z["zonaKg"][1].as_f64().unwrap(),
                    ],
                    line: if z["linha"] == "acima" {
                        HpLine::Above
                    } else {
                        HpLine::Below
                    },
                    hp_above: z["pvAcima"].as_f64().unwrap(),
                    hp_below: z["pvAbaixo"].as_f64().unwrap(),
                });
                let text = hp_line_text(z.as_ref(), a[1].as_f64().unwrap(), a[2].as_str());
                if !text.is_empty() {
                    non_empty_hp += 1;
                }
                json!(text)
            }
            other => panic!("função desconhecida: {other}"),
        };
        fields += compare(
            &format!(
                "{f}[{i}] {}",
                a.to_string().chars().take(60).collect::<String>()
            ),
            &got,
            &c["out"],
            &mut diffs,
        );
    }
    println!(
        "card: {} casos, {fields} campos comparados, {} diferenças ({counts:?})",
        cases.len(),
        diffs.len()
    );
    assert!(non_empty_hp > 1500, "{non_empty_hp}");
    assert!(
        counts["locoDe"] > 300 && counts["fmtDano"] > 150 && counts["habilidadesDeTreino"] > 300
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs[..diffs.len().min(40)].join("\n")
    );
}

#[test]
fn the_comparison_catches_differences() {
    common::check_comparator();
}
