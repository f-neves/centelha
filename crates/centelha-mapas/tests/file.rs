//! O texto do desenho: nada se perde calado.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_mapas::edit::{self, Refusal};
use centelha_mapas::{Drawing, Editor, Opened, file, make};
use common::{MAPS, any_drawing, p};
use proptest::prelude::*;
use serde_json::{Value, json};

fn ready(name: &str) -> Drawing {
    let (_, text) = MAPS.iter().find(|(n, _)| *n == name).unwrap();
    make::from_map_text(text).unwrap().1
}

proptest! {
    /// O que se escreve se lê igual, e destrancado.
    #[test]
    fn a_drawing_comes_back_the_same(d in any_drawing(), name in prop::option::of(".{1,12}")) {
        let back = file::read(&file::write(&d, name.as_deref())).unwrap();
        // o arquivo com nome é o que se baixa, e vai sem a imagem
        let guide = d.guide.filter(|_| name.is_none());
        let d = Drawing { guide, ..d };
        prop_assert_eq!(back, Opened { name, drawing: d, locked: false });
    }
}

#[test]
fn the_words_are_the_ones_of_the_engine() {
    // cada palavra de abertura e de objeto do desenho aparece igual no `mapa.json` do mesmo mapa
    for (name, text) in MAPS {
        let (_, d) = make::from_map_text(text).unwrap();
        let (map, own): (Value, Value) = (
            serde_json::from_str(text).unwrap(),
            serde_json::from_str(&file::write(&d, None)).unwrap(),
        );
        let gaps: Vec<&Value> = own["muros"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|w| w["aberturas"].as_array().unwrap())
            .collect();
        let doors: Vec<&Value> = map["muros"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|w| w.get("tipo").is_some())
            .collect();
        assert_eq!(gaps.len(), doors.len(), "{name}");
        for (g, o) in gaps.iter().zip(doors) {
            for key in [
                "tipo",
                "estado",
                "secreta",
                "quem_abre",
                "material",
                "absorcao",
                "vida",
            ] {
                if let Some(v) = o.get(key) {
                    assert_eq!(&g[key], v, "{name}: {key}");
                }
            }
        }
        assert_eq!(
            own["objetos"],
            map.get("objetos").cloned().unwrap_or(json!([])),
            "{name}"
        );
        assert_eq!(own["regioes"], map["regioes"], "{name}");
        assert_eq!(own["beiras"], map["beiras"], "{name}");
    }
}

#[test]
fn every_material_and_object_word_is_the_one_of_the_engine() {
    use centelha_grid::map::{Material, Object, ObjectKind, OpeningKind};
    let mut d = Drawing::blank(3000, 2000);
    for (i, material) in (0i32..).zip(Material::ALL) {
        edit::wall(&mut d, &[p(100, 100 + i * 50), p(500, 100 + i * 50)]).unwrap();
        let w = d.walls.len() - 1;
        edit::opening(&mut d, w, OpeningKind::Door, 200).unwrap();
        d.walls[w].gaps[0].part.make.material = material;
    }
    for (i, kind) in (0i32..).zip(ObjectKind::ALL) {
        let x = 1000 + i * 100;
        d.objects.push(Object {
            kind,
            outline: vec![p(x, 100), p(x + 50, 100), p(x + 50, 150)],
            height: 50,
            own_weight: None,
            own: None,
        });
    }
    let own: Value = serde_json::from_str(&file::write(&d, None)).unwrap();
    let map: Value = serde_json::from_str(&make::combat_text(&d).unwrap()).unwrap();
    assert_eq!(own["objetos"], map["objetos"]);
    let doors: Vec<&Value> = map["muros"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|w| w.get("tipo").is_some())
        .collect();
    for (w, door) in own["muros"].as_array().unwrap().iter().zip(doors) {
        // o motor não escreve o material de costume
        let word = door.get("material").cloned().unwrap_or(json!("tabuas"));
        assert_eq!(w["aberturas"][0]["material"], word);
    }
}

/// Todos os lugares do texto em que cabe um campo a mais: o caminho de cada objeto.
fn places(v: &Value, here: String, out: &mut Vec<String>) {
    match v {
        Value::Object(o) => {
            out.push(here.clone());
            for (k, v) in o {
                places(v, format!("{here}/{k}"), out);
            }
        }
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                places(v, format!("{here}/{i}"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn a_field_this_editor_does_not_know_locks_the_drawing_wherever_it_is() {
    for (name, text) in MAPS {
        let (_, d) = make::from_map_text(text).unwrap();
        let v: Value = serde_json::from_str(&file::write(&d, None)).unwrap();
        let mut all = Vec::new();
        places(&v, String::new(), &mut all);
        assert!(all.len() > 3, "{name}");
        for at in all {
            let mut more = v.clone();
            more.pointer_mut(&at).unwrap()["novidade"] = json!(1);
            let o = file::read(&more.to_string()).unwrap();
            assert!(o.locked, "{name}: {at}");
            assert!(!o.drawing.walls.is_empty(), "{name}: abre para ver");
        }
    }
}

#[test]
fn a_field_the_engine_does_not_know_is_refused_wherever_it_is_in_the_map() {
    for (name, text) in MAPS {
        let v: Value = serde_json::from_str(text).unwrap();
        let mut all = Vec::new();
        places(&v, String::new(), &mut all);
        for at in all {
            let mut more = v.clone();
            more.pointer_mut(&at).unwrap()["novidade"] = json!(1);
            let refused = make::from_map_text(&more.to_string());
            assert!(
                matches!(refused, Err(make::MapRefused::Engine(_))),
                "{name}: {at}"
            );
        }
        let mut newer = v;
        newer["version"] = json!(8);
        assert!(make::from_map_text(&newer.to_string()).is_err(), "{name}");
    }
}

#[test]
fn a_newer_version_an_unknown_kind_and_a_lost_field_lock_it() {
    let v: Value = serde_json::from_str(&file::write(&ready("objetos"), None)).unwrap();
    assert!(!file::read(&v.to_string()).unwrap().locked);
    for (at, to) in [
        ("/desenho", json!(2)),
        ("/regioes/0/tipo", json!("lava")),
        ("/objetos/0/tipo", json!("piano")),
        ("/muros/0/espessura", json!(20.5)),
        ("/muros/0/de", json!([1, 2, 3])),
        ("/muros", json!({})),
        ("/beiras", json!([{ "de": [0, 0] }])),
        ("/luzes", json!([])),
    ] {
        let mut other = v.clone();
        if let Some(slot) = other.pointer_mut(at) {
            *slot = to;
        } else {
            other[&at[1..]] = to;
        }
        assert!(file::read(&other.to_string()).unwrap().locked, "{at}");
    }
}

#[test]
fn what_is_not_a_drawing_does_not_open() {
    let huge = format!(
        "{{\"desenho\":1,\"largura\":1,\"altura\":1,\"nome\":\"{}\"}}",
        "a".repeat(file::MAX_BYTES)
    );
    for text in [
        "",
        "nada",
        "[]",
        "{}",
        MAPS[0].1,
        "{\"desenho\":1}",
        huge.as_str(),
    ] {
        assert!(
            file::read(text).is_err(),
            "{}",
            text.chars().take(40).collect::<String>()
        );
    }
}

#[test]
fn a_locked_drawing_is_never_written_nor_changed() {
    let mut v: Value = serde_json::from_str(&file::write(&ready("sala"), None)).unwrap();
    v["muros"][0]["novidade"] = json!(true);
    let mut e = Editor::open(file::read(&v.to_string()).unwrap());
    assert!(e.locked());
    let before = e.drawing().clone();
    assert_eq!(e.text(), Err(Refusal::Locked));
    assert_eq!(
        e.edit(|d| edit::wall(d, &[p(0, 0), p(100, 0)])),
        Err(Refusal::Locked)
    );
    assert_eq!(e.drawing(), &before);
    assert!(!e.dirty() && !e.undo() && !e.redo());
}
