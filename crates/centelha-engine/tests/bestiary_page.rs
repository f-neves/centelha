//! A lista do bestiário sobre o dado de `content/`: a ordem de partida é a
//! ordem do arquivo (a do `localeCompare('pt')` que o build usa), as opções dos
//! filtros saem do dado e a busca acha o que está nos textos.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_engine::bestiary_page::{
    CardFilters, SortKey, filter_options, matches_filters, search_text, sort_cards,
};
use serde_json::Value;

fn monsters() -> Vec<Value> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content/data/monsters.json");
    serde_json::from_str::<Value>(&std::fs::read_to_string(path).unwrap())
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

fn ids(list: &[&Value]) -> Vec<String> {
    list.iter()
        .map(|c| c["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_default_order_is_the_file_order() {
    // A página parte da ordem do arquivo (a do `localeCompare('pt')` do build) e
    // a colação sem acento nem caixa só desempata o que a ordem já tinha: o
    // arquivo é a entrada, e sai igual.
    let all = monsters();
    let mut list: Vec<&Value> = all.iter().collect();
    sort_cards(&mut list, SortKey::Name, 1, &[]);
    assert_eq!(ids(&list), ids(&all.iter().collect::<Vec<_>>()));
}

#[test]
fn the_numeric_orders_start_from_the_biggest_and_break_ties_by_name() {
    let all = monsters();
    let mut list: Vec<&Value> = all.iter().collect();
    sort_cards(&mut list, SortKey::Hp, SortKey::Hp.default_direction(), &[]);
    let hp = |c: &Value| c["combate"]["pv"].as_f64().unwrap();
    assert!(list.windows(2).all(|w| hp(w[0]) >= hp(w[1])));
    // entre iguais, a ordem de A a Z (que é a do arquivo)
    let pos = |id: &str| all.iter().position(|c| c["id"] == id).unwrap();
    for w in list.windows(2) {
        if hp(w[0]) == hp(w[1]) {
            assert!(pos(w[0]["id"].as_str().unwrap()) < pos(w[1]["id"].as_str().unwrap()));
        }
    }
}

#[test]
fn the_filter_options_come_from_the_data() {
    let all = monsters();
    let o = filter_options(&all);
    assert_eq!(o.kinds.len(), 16);
    assert_eq!(
        o.sizes,
        [
            "Minúsculo",
            "Miúdo",
            "Pequeno",
            "Médio",
            "Grande",
            "Enorme",
            "Imenso",
            "Colossal"
        ]
    );
    assert_eq!(o.climates.len(), 4);
    assert!(
        o.terrains
            .iter()
            .any(|(k, n)| k == "planície" && n == "planície")
    );
    // todo valor do dado aparece numa opção, e cada criatura passa no filtro do seu próprio tipo
    for c in &all {
        let f = CardFilters {
            kinds: vec![c["categoria"].as_str().unwrap().to_owned()],
            ..Default::default()
        };
        assert!(matches_filters(c, &f, true));
        assert!(
            o.kinds
                .iter()
                .any(|k| Some(k.as_str()) == c["categoria"].as_str())
        );
    }
}

#[test]
fn the_search_finds_the_name_and_a_power() {
    let all = monsters();
    let goblin = all.iter().find(|c| c["id"] == "goblin").unwrap();
    assert!(search_text(goblin).contains("goblin"));
    let hits = |q: &str| {
        all.iter()
            .filter(|c| {
                matches_filters(
                    c,
                    &CardFilters {
                        text: q.to_owned(),
                        ..Default::default()
                    },
                    true,
                )
            })
            .count()
    };
    assert!(hits("goblin") >= 1);
    assert_eq!(hits("zzzzqq"), 0);
    assert_eq!(hits(""), all.len());
}
