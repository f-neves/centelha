//! O bestiário magro da aba Criaturas (`dados/mesa-bestiario.json`) contra o `monsters-mesa.json` do site atual
//! (`content/data/`, do mesmo commit do conteúdo): cada criatura, na mesma ordem, com os mesmos campos e os mesmos
//! valores, e as formas também.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_web::site::creature_art::{CreatureArt, piece_art_json};
use centelha_web::site::table_bestiary::{
    ATTACK_KEYS, CARD_TABLES_FILE, COMBAT_KEYS, CREATURE_KEYS, RADIUS_KEY, WORN_KEYS,
    card_tables_json, table_bestiary_json,
};
use leptos::serde_json::{self, Value};

fn content() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

fn current_site() -> Vec<Value> {
    let text = std::fs::read_to_string(content().join("data/monsters-mesa.json")).unwrap();
    serde_json::from_str::<Value>(&text)
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

fn generated() -> Vec<Value> {
    serde_json::from_str::<Value>(&table_bestiary_json(&content()).unwrap())
        .unwrap()
        .as_array()
        .unwrap()
        .clone()
}

/// Confere uma criatura gerada contra a do site atual; devolve as diferenças com o caminho.
fn compare(got: &Value, want: &Value, at: &str, out: &mut Vec<String>) {
    let same = |k: &str, g: Option<&Value>, w: Option<&Value>, out: &mut Vec<String>| {
        if g != w {
            out.push(format!("{at}.{k}: {g:?} contra {w:?}"));
        }
    };
    // as imagens são as da galeria nova (o teste próprio, embaixo)
    for k in CREATURE_KEYS.into_iter().filter(|k| *k != "imagens") {
        same(k, got.get(k), want.get(k), out);
    }
    let (gc, wc) = (&got["combate"], &want["combate"]);
    for k in COMBAT_KEYS {
        same(&format!("combate.{k}"), gc.get(k), wc.get(k), out);
    }
    let attacks = |c: &Value| {
        c.get("ataques")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let (ga, wa) = (attacks(gc), attacks(wc));
    if ga.len() != wa.len() {
        out.push(format!("{at}.ataques: {} contra {}", ga.len(), wa.len()));
    }
    for (i, (g, w)) in ga.iter().zip(&wa).enumerate() {
        for k in ATTACK_KEYS {
            same(&format!("ataques[{i}].{k}"), g.get(k), w.get(k), out);
        }
    }
    match (gc.get("vestida"), wc.get("vestida")) {
        (None, None) => {}
        (Some(g), Some(w)) => {
            for k in WORN_KEYS {
                same(&format!("vestida.{k}"), g.get(k), w.get(k), out);
            }
            let pools = g["pools"].as_array().unwrap();
            if pools.len() != wa.len() {
                out.push(format!("{at}.vestida.pools: um por ataque"));
            }
        }
        (g, w) => out.push(format!("{at}.vestida: {g:?} contra {w:?}")),
    }
    let forms = |c: &Value| c.get("formas").and_then(Value::as_array).cloned();
    match (forms(got), forms(want)) {
        (None, None) => {}
        (Some(gf), Some(wf)) if gf.len() == wf.len() => {
            for (g, w) in gf.iter().zip(&wf) {
                same("formas[].id", g.get("id"), w.get("id"), out);
                same("formas[].nome", g.get("nome"), w.get("nome"), out);
                let name = format!("{at}/{}", w["id"].as_str().unwrap_or("?"));
                compare(&g["criatura"], &w["criatura"], &name, out);
            }
        }
        (g, w) => out.push(format!(
            "{at}.formas: {:?} contra {:?}",
            g.map(|l| l.len()),
            w.map(|l| l.len())
        )),
    }
}

#[test]
fn every_creature_keeps_the_fields_of_the_current_site() {
    let (got, want) = (generated(), current_site());
    assert_eq!(got.len(), want.len());
    assert!(got.len() > 300);
    let mut wrong = Vec::new();
    for (g, w) in got.iter().zip(&want) {
        compare(g, w, w["id"].as_str().unwrap_or("?"), &mut wrong);
    }
    assert!(
        wrong.is_empty(),
        "{} diferenças: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(20)]
    );
    // só o que a aba lê: nada de prosa, atributos ou corpo
    for g in &got {
        for k in g.as_object().unwrap().keys() {
            assert!(
                CREATURE_KEYS.contains(&k.as_str())
                    || ["combate", "formas", RADIUS_KEY].contains(&k.as_str()),
                "campo a mais: {k}"
            );
        }
    }
}

/// As imagens da mesa são as da página do bestiário: a galeria inteira, na ordem do índice, e, sem galeria, as da própria
/// criatura. A miniatura de cada uma tem o nome que a tela monta (`<nome>_mini.webp`), e todos os arquivos existem.
#[test]
fn the_images_are_the_ones_of_the_bestiary_page() {
    let index = centelha_data::load_bestiary_images(&content());
    let art = CreatureArt::load(&content());
    let (got, old) = (generated(), current_site());
    let (mut with_gallery, mut kept) = (0, Vec::new());
    for (g, w) in got.iter().zip(&old) {
        let id = w["id"].as_str().unwrap();
        let mut all = vec![g];
        all.extend(
            g["formas"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|f| &f["criatura"]),
        );
        let gallery = index.get(id).unwrap_or_default();
        assert_eq!(art.gallery(id).all, gallery, "{id}: a página e o índice");
        for c in all {
            if gallery.is_empty() {
                assert_eq!(c.get("imagens"), w.get("imagens"), "{id}");
                continue;
            }
            let want: Vec<String> = gallery
                .iter()
                .map(|i| format!("bestiario-galeria/{}", i.file))
                .collect();
            assert_eq!(c["imagens"], Value::from(want), "{id}");
        }
        for i in gallery {
            let stem = i.file.strip_suffix(".webp").unwrap();
            assert_eq!(i.thumbnail, format!("{stem}_mini.webp"), "{id}");
        }
        if gallery.is_empty() {
            kept.extend(w["imagens"].as_array().into_iter().flatten().cloned());
        } else {
            with_gallery += 1;
        }
    }
    assert!(with_gallery > 300, "{with_gallery}");
    assert_eq!(
        kept,
        [
            "bestiario/cao-de-guerra-nessiano_criatura.webp",
            "bestiario/lamia_criatura.webp"
        ]
    );
}

/// A prévia usa o raio daqui, e a peça nasce com o do servidor: têm de ser o mesmo. O arquivo é o das respostas do
/// módulo das fichas, uma de cada dez criaturas.
#[test]
fn the_radius_is_the_one_the_server_gives() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../centelha-fichas-wasm/tests/fixtures/pecas.json");
    let served: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let served = served["criaturas"].as_object().unwrap();
    assert!(served.len() > 30);
    let got = generated();
    for (id, text) in served {
        let numbers: Value = serde_json::from_str(text.as_str().unwrap()).unwrap();
        let c = got.iter().find(|c| c["id"] == id.as_str()).unwrap();
        assert_eq!(c[RADIUS_KEY], numbers["raio"], "{id}");
    }
    for c in &got {
        assert!(c[RADIUS_KEY].as_u64().unwrap() >= 1, "{}", c["id"]);
    }
    let swarm = got.iter().find(|c| c["id"] == "enxame-de-ratos").unwrap();
    assert_eq!(swarm[RADIUS_KEY], 23);
}

#[test]
fn the_worn_pools_take_the_penalty_out() {
    let got = generated();
    let c = got.iter().find(|c| c["id"] == "arconte-trombeta").unwrap();
    assert_eq!(c["combate"]["ataques"][0]["pool"], "5d6+2 +10");
    assert_eq!(c["combate"]["vestida"]["penalidade"], 2);
    assert_eq!(c["combate"]["vestida"]["pools"][0], "5d6+2 +8");
    let none = got
        .iter()
        .filter(|c| c["combate"].get("vestida").is_some())
        .count();
    assert!(none >= 1);
}

#[test]
fn the_file_is_small() {
    let text = table_bestiary_json(&content()).unwrap();
    // 163 KB sem gzip (18,6 KB com); o teto pega um campo de prosa que entre por engano
    assert!(text.len() < 200_000, "{} B", text.len());
}

#[test]
fn the_card_tables_have_every_art_and_the_hp_by_mass_rows() {
    assert_eq!(CARD_TABLES_FILE, "dados/mesa-card.json");
    let v: Value = serde_json::from_str(&card_tables_json(&content()).unwrap()).unwrap();
    let arts: Value =
        serde_json::from_str(&std::fs::read_to_string(content().join("data/artes.json")).unwrap())
            .unwrap();
    let names = v["artes"].as_object().unwrap();
    assert_eq!(names.len(), arts.as_array().unwrap().len());
    for a in arts.as_array().unwrap() {
        assert_eq!(names[a["id"].as_str().unwrap()], a["nome"]);
    }
    // as linhas e a densidade são as das regras, valor por valor
    let rules: Value =
        serde_json::from_str(&std::fs::read_to_string(content().join("data/regras.json")).unwrap())
            .unwrap();
    let rows = v["linhasPV"].as_array().unwrap();
    assert!(rows.len() > 5);
    assert_eq!(v["linhasPV"], rules["derivados"]["pv"]["massa"]["conta"]);
    assert_eq!(
        v["densidadeIncorporeoKgM3"],
        rules["criatura"]["faixaMassa"]["densidadeIncorporeoKgM3"]
    );
    assert!(v["densidadeIncorporeoKgM3"].is_number());
}

/// A lista das imagens das peças: uma linha por criatura, a antiga antes da nova, com o arquivo publicado; e as sem imagem
/// nenhuma, com o endereço vazio.
#[test]
fn the_piece_art_list_has_the_old_image_first() {
    let text = piece_art_json(&content(), "/centelha/").unwrap();
    let rows: Vec<[String; 3]> = serde_json::from_str(&text).unwrap();
    let source = current_site();
    assert_eq!(rows.len(), source.len());
    let mut bare = Vec::new();
    for ([id, name, src], m) in rows.iter().zip(&source) {
        assert_eq!(
            (m["id"].as_str(), m["nome"].as_str()),
            (Some(&**id), Some(&**name))
        );
        if let Some(old) = m["imagens"][0].as_str() {
            assert_eq!(src, &format!("/centelha/{old}"));
        } else if src.is_empty() {
            bare.push(id.as_str());
            continue;
        } else {
            assert_eq!(
                src,
                &format!("/centelha/bestiario-galeria/{id}_01_mini.webp")
            );
        }
        let file = content()
            .join("public")
            .join(src.trim_start_matches("/centelha/"));
        assert!(file.is_file(), "{src}");
    }
    assert_eq!(bare.len(), 7, "{bare:?}");
    assert!(
        bare.iter().all(|id| id.starts_with("elemental-d")),
        "{bare:?}"
    );
}
