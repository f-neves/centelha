//! Paridade do que o editor do bestiário calcula (`bestia-editor.ts`) com o
//! TypeScript (tests/parity/bestiary-editor.json, de
//! tools/parity/bestiary-editor.mjs): o rascunho novo, os textos que faltam,
//! os valores da prévia e a rolagem de cada ataque.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use std::path::Path;

use centelha_engine::bestiary_card::CardTables;
use centelha_engine::bestiary_editor::{attack_roll, derived_preview, draft_gaps, new_creature};
use centelha_engine::creature::Tables;
use common::{compare, repo};
use serde_json::{Map, Value, json};

fn raw(content: &Path, name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(content.join("data").join(name)).unwrap())
        .unwrap()
}

fn tables() -> CardTables {
    let c = repo().join("content");
    let creature = Tables::new(
        centelha_data::load_rules(&c).unwrap(),
        centelha_data::load_weapons(&c).unwrap(),
        centelha_data::load_armors(&c).unwrap(),
        centelha_data::load_shields(&c).unwrap(),
    );
    CardTables::new(
        creature,
        raw(&c, "armas.json"),
        raw(&c, "regras.json"),
        &raw(&c, "habilidades.json"),
        &centelha_data::load_techniques(&c).unwrap(),
        &centelha_data::load_arts(&c).unwrap(),
    )
    .unwrap()
}

fn sources() -> Map<String, Value> {
    let dir = repo().join("content/data/bestiario");
    let mut out = Map::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            let v: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
            out.insert(v["id"].as_str().unwrap().to_owned(), v);
        }
    }
    out
}

/// Muda a fonte como o gerador: o caminho com pontos (criando o que falta) e o
/// valor novo, e tira os textos pedidos.
fn edit(mut src: Value, changes: &Value, removed: &[Value]) -> Value {
    for (path, value) in changes.as_object().unwrap() {
        let keys: Vec<&str> = path.split('.').collect();
        let mut o = &mut src;
        for k in &keys[..keys.len() - 1] {
            if o.get(*k).is_none_or(Value::is_null) {
                o[*k] = json!({});
            }
            o = &mut o[*k];
        }
        o[keys[keys.len() - 1]] = value.clone();
    }
    for k in removed {
        src.as_object_mut()
            .unwrap()
            .shift_remove(k.as_str().unwrap());
    }
    src
}

/// As chaves de cada objeto na mesma ordem (a da fonte).
fn order_diffs(got: &Value, want: &Value, path: &str, diffs: &mut Vec<String>) {
    match (got, want) {
        (Value::Object(g), Value::Object(w)) => {
            let (gk, wk): (Vec<&String>, Vec<&String>) = (g.keys().collect(), w.keys().collect());
            if gk != wk {
                diffs.push(format!(
                    "{path}: chaves em outra ordem: {gk:?} contra {wk:?}"
                ));
                return;
            }
            for (k, v) in g {
                order_diffs(v, &w[k], &format!("{path}.{k}"), diffs);
            }
        }
        (Value::Array(g), Value::Array(w)) => {
            for (i, (a, b)) in g.iter().zip(w).enumerate() {
                order_diffs(a, b, &format!("{path}[{i}]"), diffs);
            }
        }
        _ => {}
    }
}

#[test]
fn the_editor_matches_typescript() {
    let t = tables();
    let all = sources();
    let r = common::read_reference("bestiary-editor.json");
    let cases = r["cases"].as_array().unwrap();
    assert_eq!(cases.len() as u64, r["count"].as_u64().unwrap());
    let mut fields = 0;
    for (i, c) in cases.iter().enumerate() {
        let name = c["fn"].as_str().unwrap();
        let a = c["args"].as_array().unwrap();
        let base = |id: &Value| match id.as_str().unwrap() {
            "@nova" => new_creature(),
            id => all[id].clone(),
        };
        let got = match name {
            "novaCriatura" => new_creature(),
            "faltasDoRascunho" => json!(draft_gaps(&a[0])),
            "derivados" => {
                let src = edit(base(&a[0]), &a[1], a[2].as_array().unwrap());
                derived_preview(&t, &src).unwrap_or_else(|e| panic!("{}: {e:?}", a[0]))
            }
            "rolagemAtaque" => {
                let r = attack_roll(&t, &base(&a[0]), a[1].as_str().unwrap())
                    .unwrap_or_else(|e| panic!("{}: {e:?}", a[0]));
                json!({"pool": r.pool, "dano": r.damage})
            }
            other => panic!("função sem par no Rust: {other}"),
        };
        let mut diffs = Vec::new();
        fields += compare(
            &format!(
                "{i}:{name}{}",
                c["args"].to_string().chars().take(100).collect::<String>()
            ),
            &got,
            &c["out"],
            &mut diffs,
        );
        if matches!(name, "novaCriatura" | "derivados") {
            order_diffs(&got, &c["out"], name, &mut diffs);
        }
        assert!(
            diffs.is_empty(),
            "primeiro caso diferente: {i} ({} diferenças):\n{}",
            diffs.len(),
            diffs[..diffs.len().min(30)].join("\n")
        );
    }
    println!(
        "editor do bestiário: {} casos, {fields} campos comparados, 0 diferenças",
        cases.len()
    );
}

#[test]
fn the_comparison_catches_differences() {
    common::check_comparator();
}
