//! Os ids antigos de `content/` conversam com o bestiário: cada id novo existe,
//! e nenhum id antigo é o id de uma criatura de hoje (senão o link velho nunca
//! seria desviado, e o id atual valeria por si).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::path::{Path, PathBuf};

use centelha_data::{load_bestiary, load_old_ids};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn old_ids_point_at_creatures_that_exist() {
    let content = repo().join("content");
    let old = load_old_ids(&content).unwrap();
    assert!(!old.is_empty());
    let ids: std::collections::HashSet<String> = load_bestiary(&content)
        .unwrap()
        .into_iter()
        .map(|c| c.id)
        .collect();
    for (o, n) in old.iter() {
        assert!(ids.contains(n), "{o} aponta para {n}, que não existe");
        assert!(
            !ids.contains(o),
            "{o} é um id antigo e também de uma criatura de hoje"
        );
        assert_ne!(o, n);
    }
}
