//! O rolador de dados contra o site atual (tests/parity/roller.json, de
//! tools/parity/roller.mjs): o `<script>` de `RoladorDados.astro` roda de
//! verdade na referência, com o Mulberry32 de uma semente por caso, e o Rust
//! rola com a mesma semente. Confere o pool, a linha "Pool:", os números dos
//! campos, a Especialidade (e o empate), o campo Bônus, o Alvo e as Margens.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::dice::{
    MAX_DICE, RollError, field_number, parse_roll_bonus, pool, roll_check, target_field,
};
use centelha_engine::rng::Mulberry32;
use common::{compare, num, opt};
use serde_json::{Value, json};

fn field<'a>(case: &'a Value, k: &str) -> &'a str {
    case["in"][k].as_str().unwrap()
}

#[test]
fn the_roller_matches_typescript() {
    let r = common::read_reference("roller.json");
    let rolls = r["rolls"].as_array().unwrap();
    assert_eq!(rolls.len() as u64, r["counts"]["rolls"].as_u64().unwrap());
    let (mut diffs, mut fields, mut rolled) = (Vec::new(), 0, 0);
    for (i, c) in rolls.iter().enumerate() {
        let id = format!("rolls[{i}]");
        // a linha do pool que a página escreve a cada tecla
        let p = pool(field_number(field(c, "atr")), field_number(field(c, "hab")));
        let got_pool = json!({"dice": num(p.dice), "bonus": num(p.bonus)});
        fields += compare(&format!("{id}.pool"), &got_pool, &c["pool"], &mut diffs);
        let Some(want) = c.get("result") else {
            continue;
        };
        let mut rng = Mulberry32::new(c["in"]["seed"].as_u64().unwrap() as u32);
        let target = target_field(field(c, "alvo"));
        let roll = roll_check(
            field_number(field(c, "atr")),
            field_number(field(c, "hab")),
            field_number(field(c, "esp")),
            field(c, "bonus"),
            target,
            &mut rng,
        )
        .unwrap();
        let got = json!({
            "rolls": roll.rolls.iter().copied().map(num).collect::<Vec<_>>(),
            "dropped": roll.dropped,
            "poolBonus": roll.pool.bonus != 0.0,
            "bonusRolls": roll.bonus_rolls.iter().copied().map(num).collect::<Vec<_>>(),
            "flat": num(roll.bonus.flat),
            "total": num(roll.total),
            "success": roll.outcome.map(|o| o.success),
            "target": opt(roll.outcome.map(|o| o.target)),
            "margins": opt(roll.outcome.map(|o| o.margins)),
        });
        fields += compare(&format!("{id}.result"), &got, want, &mut diffs);
        // sai exatamente o que a página sorteou: nem um dado a mais ou a menos
        let expected_draws = (roll.rolls.len() + roll.bonus_rolls.len()) as u64;
        if rng.draws() != expected_draws {
            diffs.push(format!(
                "{id}: {} sorteios, esperava {expected_draws}",
                rng.draws()
            ));
        }
        rolled += 1;
    }
    let bonus = r["bonus"].as_array().unwrap();
    assert_eq!(bonus.len() as u64, r["counts"]["bonus"].as_u64().unwrap());
    for (i, b) in bonus.iter().enumerate() {
        let got = parse_roll_bonus(b["text"].as_str().unwrap());
        let got = json!({"dice": num(got.dice), "flat": num(got.flat)});
        fields += compare(
            &format!("bonus[{i}] {}", b["text"]),
            &got,
            &b["out"],
            &mut diffs,
        );
    }
    let pools = r["pools"].as_array().unwrap();
    assert_eq!(pools.len() as u64, r["counts"]["pools"].as_u64().unwrap());
    for (i, c) in pools.iter().enumerate() {
        let (a, h) = (
            c["args"][0].as_f64().unwrap(),
            c["args"][1].as_f64().unwrap(),
        );
        let p = pool(a, h);
        let got = json!({"dados": num(p.dice), "bonus": num(p.bonus), "soma": num(p.sum)});
        fields += compare(
            &format!("pools[{i}] ({a}, {h})"),
            &got,
            &c["out"],
            &mut diffs,
        );
    }
    println!(
        "rolador: {} rolagens ({rolled} rolam), {} leituras do Bônus, {} pools, {fields} campos comparados, {} diferenças",
        rolls.len(),
        bonus.len(),
        pools.len(),
        diffs.len()
    );
    assert!(rolled > 3000);
    assert!(
        diffs.is_empty(),
        "{} diferenças:\n{}",
        diffs.len(),
        diffs[..diffs.len().min(40)].join("\n")
    );
}

#[test]
fn the_reference_covers_the_hard_parts() {
    let r = common::read_reference("roller.json");
    let rolls = r["rolls"].as_array().unwrap();
    let with = |f: &dyn Fn(&Value) -> bool| {
        rolls
            .iter()
            .filter(|c| c.get("result").is_some_and(f))
            .count()
    };
    // empate entre faces com Especialidade, Alvo batido e não batido, Margens, fixo negativo
    assert!(
        with(&|x| x["dropped"].as_array().unwrap().len() >= 2 && {
            let f = x["rolls"].as_array().unwrap();
            f.iter().any(|a| f.iter().filter(|b| *b == a).count() > 1)
        }) > 100
    );
    assert!(with(&|x| x["success"] == json!(true) && x["margins"].as_f64().unwrap() > 0.0) > 100);
    assert!(with(&|x| x["success"] == json!(false)) > 100);
    assert!(with(&|x| x["flat"].as_f64().unwrap() < 0.0) > 20);
    assert!(with(&|x| x["bonusRolls"].as_array().unwrap().len() > 1) > 20);
    assert!(with(&|x| x["poolBonus"] == json!(true)) > 100);
}

#[test]
fn the_fields_read_like_the_pages_num() {
    assert_eq!(field_number(""), 0.0);
    assert_eq!(field_number("3.7"), 3.0);
    assert_eq!(field_number("-2"), 0.0);
    assert!(field_number("-0").is_sign_positive());
    assert_eq!(field_number("  5x"), 5.0);
    assert_eq!(field_number("1e1"), 1.0);
    assert_eq!(field_number("0x10"), 16.0);
    assert_eq!(field_number("abc"), 0.0);
    assert_eq!(target_field(""), None);
    assert_eq!(target_field("0"), Some(0.0));
    assert_eq!(target_field("abc"), Some(0.0));
}

#[test]
fn too_many_dice_is_an_error_not_a_hang() {
    let mut rng = Mulberry32::new(1);
    assert_eq!(
        roll_check(1e12, 3.0, 0.0, "", None, &mut rng),
        Err(RollError::TooManyDice(500_000_000_001.0))
    );
    assert_eq!(rng.draws(), 0);
    let mut rng = Mulberry32::new(1);
    assert_eq!(
        roll_check(4.0, 3.0, 0.0, "1000000d6", None, &mut rng),
        Err(RollError::TooManyDice(1e6))
    );
    // no limite rola
    let mut rng = Mulberry32::new(1);
    let big = roll_check(
        4.0,
        3.0,
        0.0,
        &format!("{}d6", MAX_DICE as u64),
        None,
        &mut rng,
    )
    .unwrap();
    assert_eq!(big.bonus_rolls.len() as f64, MAX_DICE);
}

#[test]
fn the_comparison_catches_differences() {
    common::check_comparator();
}
