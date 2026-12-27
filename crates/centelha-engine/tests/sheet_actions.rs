//! A queda e o cortejo na ficha: o teste do Aterrissar somado, o dano pelo Tamanho e os dias do livro.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::float_cmp,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{Catalog, SheetTables, courtship, sheet_fall};
use common::repo;
use serde_json::{Value, json};

fn tables() -> SheetTables {
    let content = repo().join("content");
    let read = |name: &str| std::fs::read_to_string(content.join("data").join(name)).unwrap();
    SheetTables::new(
        centelha_data::load_rules(&content).unwrap(),
        centelha_data::load_ancestries(&content).unwrap(),
        Catalog::from_json(
            &read("armas.json"),
            &read("armaduras.json"),
            &read("escudos.json"),
        )
        .unwrap(),
    )
}

fn sheet(race: &str) -> Value {
    json!({
        "raca": race, "centelha": 3,
        "attrs": { "destreza": 2, "vigor": 5 },
        "skills": { "atletismo": 2 }, "skills2": { "ginastica": 4 },
    })
}

#[test]
fn the_landing_roll_takes_the_higher_trait_and_adds_the_lower_skill() {
    let f = sheet_fall(&tables(), &sheet("humano"));
    assert!(f.roll.stamina_leads);
    // Vigor 5 + Ginástica 4 = 4d6 + 2; Atletismo 2 entra fixo; a Centelha dá 2 × mín(3, 4)
    assert_eq!((f.roll.pool.dice, f.roll.pool.bonus), (4.0, 2.0));
    assert_eq!((f.roll.lower_skill, f.roll.spark), (2.0, 6.0));
    assert_eq!(f.roll.flat(), 10.0);
    assert_eq!(f.absorbed, 6);
}

#[test]
fn the_rows_are_the_ladder_of_the_book_with_the_size() {
    let t = tables();
    let rows = |race: &str| {
        sheet_fall(&t, &sheet(race))
            .rows
            .iter()
            .map(|r| (r.height_cm, r.difficulty, r.damage.dice, r.damage.flat))
            .collect::<Vec<_>>()
    };
    let human = rows("humano");
    assert_eq!(human.len(), 7);
    assert_eq!(human[0], (300, 5, 0, 2));
    assert_eq!(human[2], (700, 10, 3, 0));
    assert_eq!(human[6], (3_000, 50, 18, 0));
    // o Pequeno toma metade, para baixo
    let small = rows("halfling");
    assert_eq!(small[0], (300, 5, 0, 1));
    assert_eq!(small[2], (700, 10, 1, 0));
}

#[test]
fn the_armor_penalty_weighs_on_the_landing() {
    let t = tables();
    let mut s = sheet("humano");
    s["equip"] = json!({ "armaduras": [{ "base": "gambeson", "vestida": true }] });
    let bare = sheet_fall(&t, &sheet("humano")).roll;
    let worn = sheet_fall(&t, &s).roll;
    assert_eq!(worn.armor_penalty, 1.0);
    assert_eq!(worn.flat(), bare.flat() - worn.armor_penalty);
}

#[test]
fn the_courtship_interval_is_the_one_of_the_book() {
    let t = tables();
    for (race, days) in [
        ("orc", 4.0),
        ("meio-orc", 4.0),
        ("humano", 8.0),
        ("anao", 16.0),
        ("gnomo", 16.0),
        ("halfling", 16.0),
        ("meio-elfo", 16.0),
        ("elfo", 32.0),
    ] {
        assert_eq!(courtship(&t, &sheet(race)).unwrap().days, days, "{race}");
    }
    // sem Raça ou com uma que o livro não tem, nada
    assert_eq!(courtship(&t, &json!({})), None);
    assert_eq!(courtship(&t, &sheet("dragao")), None);
}
