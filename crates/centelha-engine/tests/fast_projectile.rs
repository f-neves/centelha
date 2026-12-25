//! Se o ataque de uma arma é projétil rápido, a ficha pergunta ao catálogo de hoje: a cópia guardada pode ser do tempo
//! em que a Adaga de Arremesso, a Plumbata, a Shuriken, a Mini-faca e a Kunai levavam a marca.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{
    Catalog, WEAPON_EDIT_FIELDS, WEAPON_MORE_FIELDS, differs_from_origin, is_fast_projectile,
};
use common::repo;
use serde_json::{Value, json};

const FAST: &str = "projétil rápido";
/// As cinco que tinham a marca e se lançam com a mão.
const BY_HAND: [&str; 5] = [
    "adaga-de-arremesso",
    "plumbata",
    "shuriken",
    "mini-faca",
    "kunai",
];

fn catalog() -> (Vec<Value>, Catalog) {
    let read = |name: &str| {
        std::fs::read_to_string(repo().join("content/data").join(name)).expect("o arquivo do livro")
    };
    let weapons = read("armas.json");
    let c = Catalog::from_json(&weapons, &read("armaduras.json"), &read("escudos.json"));
    (serde_json::from_str(&weapons).unwrap(), c.unwrap())
}

/// A peça de uma ficha gravada: a cópia inteira do item, com as marcas dadas no lugar das do catálogo.
fn saved(weapons: &[Value], id: &str, change: impl Fn(&mut Vec<Value>)) -> Value {
    let mut item = weapons.iter().find(|w| w["id"] == id).unwrap().clone();
    let m = item.as_object_mut().unwrap();
    let origin = m.shift_remove("id").unwrap();
    m.insert("origem".into(), origin);
    change(m["tags"].as_array_mut().unwrap());
    json!({"uid": "p1", "ref": format!("a:{id}"), "nome": "", "item": item})
}

fn differs(cat: &Catalog, piece: &Value) -> bool {
    let fields: Vec<_> = WEAPON_EDIT_FIELDS
        .iter()
        .chain(WEAPON_MORE_FIELDS.iter())
        .cloned()
        .collect();
    differs_from_origin(cat, piece, &fields)
}

#[test]
fn an_old_sheet_reads_the_mark_of_the_catalog_of_today() {
    let (weapons, cat) = catalog();
    for id in BY_HAND {
        let old = saved(&weapons, id, |tags| {
            tags.push(json!(FAST));
            tags.push(json!("bloqueável"));
        });
        let item = cat.piece_item(Some(&old)).unwrap();
        assert!(!is_fast_projectile(&item), "{id}: {}", item["tags"]);
        assert_eq!(item["tags"], cat.weapon(id).unwrap()["tags"], "{id}");
        // e a peça que ninguém ajustou não passa por ajustada
        assert!(!differs(&cat, &old), "{id}");
    }
}

#[test]
fn a_copy_without_the_mark_does_not_hide_the_shot() {
    let (weapons, cat) = catalog();
    let shot = |id: &str| {
        let piece = saved(&weapons, id, |tags| tags.retain(|t| t != FAST));
        is_fast_projectile(&cat.piece_item(Some(&piece)).unwrap())
    };
    for id in ["arco-longo", "besta-media", "funda"] {
        assert!(shot(id), "{id}");
    }
}

#[test]
fn a_hand_weapon_is_not_a_fast_projectile_when_thrown() {
    let (weapons, cat) = catalog();
    for id in ["adaga", "lanca", "tridente", "arpao", "azagaia"] {
        let piece = saved(&weapons, id, |tags| tags.push(json!(FAST)));
        assert!(
            !is_fast_projectile(&cat.piece_item(Some(&piece)).unwrap()),
            "{id}"
        );
    }
}

#[test]
fn what_the_player_wrote_stays() {
    let (weapons, cat) = catalog();
    let own = saved(&weapons, "adaga", |tags| tags.push(json!("de família")));
    let item = cat.piece_item(Some(&own)).unwrap();
    assert!(
        item["tags"]
            .as_array()
            .unwrap()
            .contains(&json!("de família"))
    );
    // a arma personalizada não tem livro a quem perguntar
    let mut custom = saved(&weapons, "adaga", |tags| tags.push(json!(FAST)));
    custom["ref"] = json!("c");
    custom["item"]["origem"] = Value::Null;
    assert!(is_fast_projectile(&cat.piece_item(Some(&custom)).unwrap()));
}
