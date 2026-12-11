//! O alcance do ataque na fonte da criatura (D-554): número real, não
//! negativo, opcional, no ataque natural e no ataque com a arma do livro.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::bestiary_source::{SourceCatalogs, SourceContract};
use common::repo;
use serde_json::{Value, json};

fn read(rel: &str) -> String {
    std::fs::read_to_string(repo().join(rel)).unwrap()
}

fn contract() -> SourceContract {
    let c = SourceCatalogs::from_json(
        &read("content/data/artes.json"),
        &read("content/data/efeitos.json"),
        &read("content/data/elementos-vocab.json"),
    )
    .unwrap();
    SourceContract::new(&c)
}

/// A criatura inteira, com o primeiro ataque trocado por `attack`.
fn with_attack(id: &str, attack: &Value) -> Value {
    let mut v: Value =
        serde_json::from_str(&read(&format!("content/data/bestiario/{id}.json"))).unwrap();
    v["ataques"] = json!([attack]);
    v
}

#[test]
fn the_reach_of_an_attack_is_a_non_negative_number() {
    let k = contract();
    let weapon = json!({"nome": "Golpe", "arma": "espada-longa"});
    let mut natural = None;
    for id in ["aasimar", "aranha-gigante"] {
        let v: Value =
            serde_json::from_str(&read(&format!("content/data/bestiario/{id}.json"))).unwrap();
        if let Some(a) = v["ataques"]
            .as_array()
            .and_then(|a| a.iter().find(|a| a.get("arma").is_none()))
        {
            natural = Some((id, a.clone()));
            break;
        }
    }
    let (id, natural) = natural.expect("um ataque natural entre as amostras");
    for (id, base) in [("aasimar", weapon), (id, natural)] {
        let mut a = base.clone();
        assert!(
            k.validate_source(&with_attack(id, &a)).is_ok(),
            "{id}: sem alcance"
        );
        for ok in [json!(0), json!(0.72), json!(2.5)] {
            a["alcance"] = ok.clone();
            assert!(
                k.validate_source(&with_attack(id, &a)).is_ok(),
                "{id}: {ok}"
            );
        }
        for bad in [json!(-0.5), json!("1 m"), Value::Null] {
            a["alcance"] = bad.clone();
            assert!(
                k.validate_source(&with_attack(id, &a)).is_err(),
                "{id}: {bad}"
            );
        }
    }
}
