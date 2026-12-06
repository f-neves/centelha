//! Paridade dos derivados das criaturas com o TypeScript
//! (tests/parity/creatures.json).
//!
//! A saída do Rust é escrita na mesma forma do objeto do TypeScript (as mesmas
//! chaves, `null` onde o TypeScript escreve `null`, chave ausente onde ele não
//! escreve) e comparada folha por folha: número por `to_bits()` (o gerador
//! grava -0 como o texto `"-0"`), texto e booleano por igualdade.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::bestiary_editor::derived_to_source_json;
use centelha_engine::creature::{CreatureDerived, Tables, derive, with_form};
use common::{compare, repo};
use serde_json::Value;

/// O objeto que o `criatura()` do TypeScript devolve (o motor o escreve).
fn as_typescript(d: &CreatureDerived) -> Value {
    derived_to_source_json(d)
}

#[test]
fn creatures_match_typescript() {
    let content = repo().join("content");
    let tables = Tables::new(
        centelha_data::load_rules(&content).unwrap(),
        centelha_data::load_weapons(&content).unwrap(),
        centelha_data::load_armors(&content).unwrap(),
        centelha_data::load_shields(&content).unwrap(),
    );
    let creatures = centelha_data::load_bestiary(&content).unwrap();
    let text = std::fs::read_to_string(repo().join("tests/parity/creatures.json")).unwrap();
    let reference: Value = serde_json::from_str(&text).unwrap();
    let expected = reference["creatures"].as_object().unwrap();
    assert_eq!(creatures.len(), expected.len());

    let mut diffs = Vec::new();
    let (mut cases, mut fields, mut forms, mut attacks) = (0, 0, 0, 0);
    for c in &creatures {
        let want = &expected[&c.id];
        let got = derive(&tables, c);
        attacks += got.attacks.len();
        fields += compare(&c.id, &as_typescript(&got), &want["derived"], &mut diffs);
        cases += 1;
        let want_forms = want.get("forms").and_then(Value::as_object);
        let got_forms = c.forms.as_deref().unwrap_or_default();
        assert_eq!(
            got_forms.len(),
            want_forms.map_or(0, |f| f.len()),
            "{}: formas",
            c.id
        );
        for form in got_forms {
            let w = &want_forms.unwrap()[&form.id];
            let got = derive(&tables, &with_form(c, form));
            attacks += got.attacks.len();
            fields += compare(
                &format!("{}/{}", c.id, form.id),
                &as_typescript(&got),
                w,
                &mut diffs,
            );
            cases += 1;
            forms += 1;
        }
    }
    println!(
        "criaturas: {cases} casos de paridade ({} criaturas, {forms} formas, {attacks} ataques), {fields} campos comparados, {} diferenças",
        creatures.len(),
        diffs.len()
    );
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs[..diffs.len().min(60)].join("\n")
    );
}

#[test]
fn the_comparison_catches_differences() {
    common::check_comparator();
}
