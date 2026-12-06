//! `item_options_from_catalog` dá o mesmo resultado que `item_options` (que pede as
//! listas tipadas de armas e escudos) sobre o `content/` inteiro, e lê só do
//! catálogo: a ordem dos arquivos, sem as armas só de criatura e sem o `nenhum`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_engine::sheet::{Catalog, item_options, item_options_from_catalog};
use serde_json::{Value, json};

fn content() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(content().join("data").join(name)).unwrap()
}

#[test]
fn the_catalog_alone_gives_the_same_options_as_the_typed_lists_on_the_whole_content() {
    let content = content();
    let weapons = centelha_data::load_weapons(&content).unwrap();
    let shields = centelha_data::load_shields(&content).unwrap();
    // o catálogo pelos dois caminhos (o texto dos arquivos e os tipos)
    let from_json = Catalog::from_json(
        &read("armas.json"),
        &read("armaduras.json"),
        &read("escudos.json"),
    )
    .unwrap();
    let armors = centelha_data::load_armors(&content).unwrap();
    let from_data = Catalog::from_data(&weapons, &armors, &shields).unwrap();
    for catalog in [&from_json, &from_data] {
        let typed = item_options(catalog, &weapons, &shields);
        let only_catalog = item_options_from_catalog(catalog);
        assert_eq!(only_catalog, typed);
        // não é uma igualdade de listas vazias
        assert!(only_catalog.0.len() > 10, "{} armas", only_catalog.0.len());
        assert!(only_catalog.1.len() > 3, "{} escudos", only_catalog.1.len());
    }
}

#[test]
fn creature_only_weapons_and_the_none_shield_stay_out_and_the_rest_keeps_the_file_order() {
    let catalog = Catalog::from_json(
        &read("armas.json"),
        &read("armaduras.json"),
        &read("escudos.json"),
    )
    .unwrap();
    let (weapons, shields) = item_options_from_catalog(&catalog);
    let file: Vec<Value> = serde_json::from_str(&read("armas.json")).unwrap();
    let want: Vec<String> = file
        .iter()
        .filter(|w| w["soCriatura"] != json!(true))
        .map(|w| format!("a:{}", w["id"].as_str().unwrap()))
        .collect();
    assert!(
        want.len() < file.len(),
        "o conteúdo tem arma só de criatura"
    );
    assert_eq!(
        weapons.iter().map(|o| o.value.clone()).collect::<Vec<_>>(),
        want
    );
    let file: Vec<Value> = serde_json::from_str(&read("escudos.json")).unwrap();
    assert!(file.iter().any(|s| s["id"] == json!("nenhum")));
    let want: Vec<String> = file
        .iter()
        .filter(|s| s["id"] != json!("nenhum"))
        .map(|s| format!("e:{}", s["id"].as_str().unwrap()))
        .collect();
    assert_eq!(
        shields.iter().map(|o| o.value.clone()).collect::<Vec<_>>(),
        want
    );
}

#[test]
fn a_repeated_id_keeps_the_first_position_and_the_last_value_like_object_values() {
    let weapons = json!([
        {"id": "a", "nome": "Primeira", "arma": {"modos": []}},
        {"id": "b", "nome": "B", "soCriatura": true, "arma": {}},
        {"id": "a", "nome": "Repetida", "arma": {"modos": []}},
        {"id": "c", "nome": "C", "arma": {}}
    ]);
    let shields = json!([
        {"id": "nenhum", "nome": "Nenhum", "escudo": {}},
        {"id": "x", "nome": "X", "escudo": {}},
        {"id": "y", "nome": "Y", "escudo": {}},
        {"id": "x", "nome": "X2", "escudo": {}}
    ]);
    let catalog = Catalog::new(&weapons, &json!([]), &shields).unwrap();
    let (w, s) = item_options_from_catalog(&catalog);
    assert_eq!(
        w.iter()
            .map(|o| (o.value.as_str(), o.name.as_str()))
            .collect::<Vec<_>>(),
        [("a:a", "Repetida"), ("a:c", "C")]
    );
    assert_eq!(
        s.iter()
            .map(|o| (o.value.as_str(), o.name.as_str()))
            .collect::<Vec<_>>(),
        [("e:x", "X2"), ("e:y", "Y")]
    );
}
