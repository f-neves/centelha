//! A ordem das chaves da peça de armadura depois de renomear: o que a fonte faz em
//! cada caminho (tests/parity/armor-name-order.json, de tools/parity/armor-name-order.mjs,
//! que corta e executa os trechos da fonte) e o que o `rename_armor` faz.
//!
//! O achado (tarefa 055): numa peça **adicionada nesta sessão** (ou vinda de ficha
//! antiga, só com o id) o `nome` sai no fim, depois de `vestida`; numa peça **lida**
//! de uma ficha gravada ele sai logo depois de `base`. O texto da peça antes de
//! renomear é o mesmo nos dois casos, então o motor não tem como saber o caminho.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_engine::sheet::rename_armor;
use common::read_reference;
use serde_json::Value;

fn cases() -> Vec<Value> {
    read_reference("armor-name-order.json")["cases"]
        .as_array()
        .unwrap()
        .clone()
}

/// O que o `rename_armor` faz com a peça em memória e a sequência de nomes do cenário.
fn rust_after(case: &Value) -> String {
    let piece: Value = serde_json::from_str(case["beforeMemory"].as_str().unwrap()).unwrap();
    let uid = case["uid"].as_str().unwrap().to_owned();
    let mut sheet = serde_json::json!({"equip": {"armaduras": [piece]}});
    for name in case["names"].as_array().unwrap() {
        rename_armor(&mut sheet, &uid, name.as_str().unwrap());
    }
    serde_json::to_string(&sheet["equip"]["armaduras"][0]).unwrap()
}

#[test]
fn a_piece_read_from_a_saved_sheet_gets_the_name_right_after_base_like_the_source() {
    let mut checked = 0;
    for c in cases() {
        let name = c["name"].as_str().unwrap();
        // as peças lidas: o `normalize` as refaz com `nome` depois de `base`
        if name.starts_with("b:") || name.starts_with("c:peca-com-") {
            assert_eq!(rust_after(&c), c["afterMemory"].as_str().unwrap(), "{name}");
            checked += 1;
        }
    }
    assert!(checked >= 10, "só {checked} cenários");
}

#[test]
fn the_same_piece_text_gives_two_orders_in_the_source() {
    // a peça adicionada na sessão e a peça gravada e lida de novo têm o MESMO texto antes
    // de renomear, e a fonte dá ordens diferentes depois: o motor não vê a diferença
    let all = cases();
    let by = |name: &str| all.iter().find(|c| c["name"] == name).unwrap();
    for base in ["gambeson", "c"] {
        let added = by(&format!("a:adicionada-e-renomeada:{base}"));
        let read = by(&format!("b:gravada-lida-e-renomeada:{base}"));
        assert_eq!(added["beforeMemory"], read["beforeMemory"]);
        assert_eq!(added["names"], read["names"]);
        assert_ne!(added["afterKeys"], read["afterKeys"]);
        assert_eq!(
            added["afterKeys"].to_string(),
            r#"["uid","base","vestida","nome"]"#
        );
        assert_eq!(
            read["afterKeys"].to_string(),
            r#"["uid","base","nome","vestida"]"#
        );
        // o `rename_armor` dá a ordem da peça lida
        assert_eq!(rust_after(read), read["afterMemory"].as_str().unwrap());
    }
}
