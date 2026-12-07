//! Os quatro catálogos da ficha e das páginas de catálogo se leem de
//! content/, com as contagens de hoje e as ligações entre eles.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use centelha_data::{load_arts, load_effects, load_paths, load_techniques};

fn content() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../content")
}

#[test]
fn reads_the_four_catalogs() {
    let c = content();
    let techniques = load_techniques(&c).unwrap();
    let paths = load_paths(&c).unwrap();
    let arts = load_arts(&c).unwrap();
    let effects = load_effects(&c).unwrap();
    assert_eq!(
        (techniques.len(), paths.len(), arts.len(), effects.len()),
        (480, 51, 24, 140)
    );

    // cada Técnica aponta para um Caminho que existe, e cada pré-requisito
    // para uma Técnica que existe
    let path_ids: HashSet<&str> = paths.iter().map(|p| p.id.as_str()).collect();
    let technique_ids: HashSet<&str> = techniques.iter().map(|t| t.id.as_str()).collect();
    for t in &techniques {
        assert!(path_ids.contains(t.path.as_str()), "{}: {}", t.id, t.path);
        for p in &t.prereq {
            assert!(technique_ids.contains(p.as_str()), "{}: {p}", t.id);
        }
        assert!((1.0..=6.0).contains(&t.level), "{}: {}", t.id, t.level);
    }
    // cada Efeito aponta para Artes que existem; cada Arte tem os 6 níveis
    let art_ids: HashSet<&str> = arts.iter().map(|a| a.id.as_str()).collect();
    for e in &effects {
        for a in &e.arts {
            assert!(art_ids.contains(a.id.as_str()), "{}: {}", e.id, a.id);
        }
    }
    for a in &arts {
        assert_eq!(a.levels.len(), 6, "{}", a.id);
    }
    // toda Proeza tem Técnica
    let used: HashSet<&str> = techniques.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(used.len(), paths.len());
}

#[test]
fn reads_the_element_vocabulary() {
    let v = centelha_data::load_element_vocabulary(&content()).unwrap_or_else(|e| panic!("{e}"));
    let groups: Vec<(&str, usize)> = v
        .groups
        .iter()
        .map(|g| (g.name.as_str(), g.words.len()))
        .collect();
    assert_eq!(
        groups,
        [
            ("Elementos", 9),
            ("Dano físico", 3),
            ("Natureza e material", 4)
        ]
    );
    let words = v.words();
    assert_eq!(words.len(), 16);
    // a ordem do arquivo, e cada palavra com o seu rótulo
    assert_eq!(&words[..4], ["fogo", "agua", "gelo", "raio"]);
    for w in &words {
        assert!(v.label(w).is_some(), "sem rótulo: {w}");
    }
    assert_eq!(v.label("agua"), Some("Água"));
    assert_eq!(v.label("perfuracao"), Some("Perfuração"));
    assert_eq!(v.labels.len(), words.len());
    // não há palavra repetida entre os grupos
    let mut sorted = words.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), words.len());
}
