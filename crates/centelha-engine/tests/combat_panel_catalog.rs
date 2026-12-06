//! `combat_panel_from_catalog` (e a anatomia e o teto da rajada pelo catálogo
//! achatado) dá o mesmo resultado que as formas que pedem as armas tipadas, para
//! cada arma do `content/`, com o catálogo montado pelo texto dos arquivos e
//! pelos tipos. A classe de tempo é o único uso das armas tipadas no painel.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::{
    Catalog, EditorCatalogs, EditorTables, SheetTables, combat_panel, combat_panel_from_catalog,
    set_hand_piece, sheet_anatomy, sheet_anatomy_from_catalog, sheet_flurry_cap,
    sheet_flurry_cap_from_catalog,
};
use common::{read_reference, repo};
use serde_json::{Value, json};

fn read(name: &str) -> String {
    std::fs::read_to_string(repo().join("content/data").join(name)).unwrap()
}

/// As tabelas do editor, com o catálogo montado pelo texto (`false`) ou pelos tipos (`true`).
fn tables(from_types: bool) -> EditorTables {
    let content = repo().join("content");
    let raw = |name: &str| -> Value { serde_json::from_str(&read(name)).unwrap() };
    let catalog = if from_types {
        Catalog::from_data(
            &centelha_data::load_weapons(&content).unwrap(),
            &centelha_data::load_armors(&content).unwrap(),
            &centelha_data::load_shields(&content).unwrap(),
        )
        .unwrap()
    } else {
        Catalog::from_json(
            &read("armas.json"),
            &read("armaduras.json"),
            &read("escudos.json"),
        )
        .unwrap()
    };
    let techniques = centelha_data::load_techniques(&content).unwrap();
    EditorTables::new(
        SheetTables::new(
            centelha_data::load_rules(&content).unwrap(),
            centelha_data::load_ancestries(&content).unwrap(),
            catalog,
        ),
        EditorCatalogs {
            attributes: &raw("atributos.json"),
            skills: &raw("habilidades.json"),
            secondary: &raw("habilidades-secundarias.json"),
            virtues: &raw("virtudes.json"),
            backgrounds: &raw("antecedentes.json"),
            techniques: techniques.clone(),
            arts: centelha_data::load_arts(&content).unwrap(),
            effects: centelha_data::load_effects(&content).unwrap(),
        },
    )
}

fn weapon_ids() -> Vec<String> {
    let list: Vec<Value> = serde_json::from_str(&read("armas.json")).unwrap();
    list.iter()
        .map(|w| w["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_anatomy_and_the_flurry_cap_agree_for_every_weapon_and_every_way_to_name_it() {
    let content = repo().join("content");
    let rules = centelha_data::load_rules(&content).unwrap();
    let weapons = centelha_data::load_weapons(&content).unwrap();
    for from_types in [false, true] {
        let t = tables(from_types);
        let catalog = t.sheet_tables().catalog();
        let mut checked = 0;
        for id in weapon_ids() {
            let flat = catalog.weapon(&id).unwrap().clone();
            let mut variants: Vec<Value> = vec![flat.clone()];
            // sem id: acha pelo nome do catálogo
            // (a classe explícita do item, que o item achatado traz, sairia na frente: tira-se)
            let mut no_id = flat.clone();
            no_id.as_object_mut().unwrap().shift_remove("id");
            variants.push(no_id.clone());
            no_id.as_object_mut().unwrap().shift_remove("classe");
            variants.push(no_id.clone());
            let mut named_with_speed = no_id.clone();
            named_with_speed["ticks"] = json!(5);
            variants.push(named_with_speed);
            // id vazio, com o nome
            let mut empty_id = no_id.clone();
            empty_id["id"] = json!("");
            variants.push(empty_id);
            // id que não existe, nome que existe: o id manda e não acha, o nome não é usado
            let mut wrong_id = flat.clone();
            wrong_id["id"] = json!("nao-existe");
            variants.push(wrong_id);
            // nome que não existe e sem id: pela Velocidade
            for ticks in [json!(null), json!(5), json!(6), json!(8), json!("7")] {
                let mut custom = no_id.clone();
                custom["nome"] = json!("Arma de fora do catálogo");
                custom["ticks"] = ticks;
                variants.push(custom);
            }
            // a classe explícita, valendo ou não
            for class in [
                "leve",
                "media",
                "pesada",
                "haste",
                "distancia",
                "arremesso",
                "arte",
                "haste-media",
                "haste-guerra",
                "nada",
                "",
            ] {
                let mut explicit = flat.clone();
                explicit["classe"] = json!(class);
                variants.push(explicit);
            }
            for w in &variants {
                assert_eq!(
                    sheet_anatomy_from_catalog(&rules, catalog, w),
                    sheet_anatomy(&rules, &weapons, w),
                    "anatomia de {id} com {w}"
                );
                assert_eq!(
                    sheet_flurry_cap_from_catalog(&rules, catalog, w),
                    sheet_flurry_cap(&rules, &weapons, w),
                    "teto de {id} com {w}"
                );
                checked += 1;
            }
        }
        assert!(checked > 900, "só {checked} conferências");
    }
}

#[test]
fn the_panel_is_the_same_with_every_catalog_weapon_in_use() {
    let content = repo().join("content");
    let weapons = centelha_data::load_weapons(&content).unwrap();
    let extras: Value = serde_json::from_str(&read("armas-extras.json")).unwrap();
    let reference = read_reference("sheet-editor.json");
    for from_types in [false, true] {
        let t = tables(from_types);
        for base in ["equip-vazio", "equip-misto"] {
            for id in weapon_ids() {
                let mut sheet = reference["inputs"][base]["ficha"].clone();
                set_hand_piece(&t, &mut sheet, 0, "habil", &format!("a:{id}"), "u1");
                let typed = combat_panel(t.sheet_tables(), &weapons, &extras, &sheet);
                let from_catalog = combat_panel_from_catalog(t.sheet_tables(), &extras, &sheet);
                assert_eq!(from_catalog, typed, "{base} com {id}");
                // a arma está mesmo em uso: o painel não é o dos punhos
                if id != "desarmado" {
                    assert_ne!(typed.weapon_name, "", "{id}");
                }
            }
        }
    }
}

#[test]
fn the_panel_is_the_same_for_a_custom_weapon_with_speed_5_6_8_and_an_explicit_class() {
    let content = repo().join("content");
    let weapons = centelha_data::load_weapons(&content).unwrap();
    let extras: Value = serde_json::from_str(&read("armas-extras.json")).unwrap();
    let reference = read_reference("sheet-editor.json");
    let t = tables(false);
    let mut seen_timing = 0;
    for ticks in [5, 6, 8] {
        for class in [
            None,
            Some("leve"),
            Some("pesada"),
            Some("haste"),
            Some("distancia"),
        ] {
            let mut sheet = reference["inputs"]["equip-vazio"]["ficha"].clone();
            set_hand_piece(&t, &mut sheet, 0, "habil", "a:c", "u1");
            let mut item = json!({
                "nome": "Minha arma", "dado": 1, "danoBonus": 0, "acerto": -2, "defesaArma": 0,
                "maos": 1, "ticks": ticks, "atrib": "forca", "pericia": "briga", "tags": [],
                "tipoDano": "impacto", "forcaMult": 1,
            });
            if let Some(c) = class {
                item["classe"] = json!(c);
            }
            sheet["arsenal"][0]["item"] = item;
            let typed = combat_panel(t.sheet_tables(), &weapons, &extras, &sheet);
            let from_catalog = combat_panel_from_catalog(t.sheet_tables(), &extras, &sheet);
            assert_eq!(from_catalog, typed, "Velocidade {ticks}, classe {class:?}");
            seen_timing += usize::from(typed.timing.is_some());
        }
    }
    assert!(seen_timing > 0, "nenhum painel com a anatomia");
}

#[test]
fn a_weapon_without_class_in_the_catalog_is_light() {
    // uma peça sem o bloco `arma` não diz a classe: a classe de tempo é a leve, como nas armas tipadas
    let content = repo().join("content");
    let rules = centelha_data::load_rules(&content).unwrap();
    let weapons = json!([{"id": "sem-classe", "nome": "Sem classe", "tipo": "arma"}]);
    let catalog = Catalog::new(&weapons, &json!([]), &json!([])).unwrap();
    for ticks in [json!(5), json!(6), json!(8)] {
        let w = json!({"id": "sem-classe", "ticks": ticks});
        let light = json!({"classe": "leve", "ticks": ticks});
        assert_eq!(
            sheet_anatomy_from_catalog(&rules, &catalog, &w),
            sheet_anatomy(&rules, &[], &light),
            "{ticks}"
        );
        assert_eq!(
            sheet_flurry_cap_from_catalog(&rules, &catalog, &w),
            sheet_flurry_cap(&rules, &[], &light),
            "{ticks}"
        );
    }
}
