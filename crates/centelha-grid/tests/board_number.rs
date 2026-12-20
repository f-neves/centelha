//! O número da peça por audiência (ADR 0018, item 13): a permutação com a chave do combate é bijetora, a volta é
//! exata, chaves diferentes dão números diferentes, e a chave fora da grafia não se lê.

use std::collections::BTreeSet;

use centelha_grid::board::number::{Key, to_audience, to_engine};
use centelha_grid::board::view::Audience;
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn key(hex: &str) -> Key {
    Key::from_hex(hex).unwrap_or_else(|| bad("chave"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// A volta desfaz a ida, e a ida desfaz a volta, em qualquer número e com qualquer chave.
    #[test]
    fn the_way_back_is_exact(raw in any::<[u8; 16]>(), n in any::<u32>()) {
        let k = Key::from_bytes(raw);
        prop_assert_eq!(to_engine(&k, Audience::Players, to_audience(&k, Audience::Players, n)), n);
        prop_assert_eq!(to_audience(&k, Audience::Players, to_engine(&k, Audience::Players, n)), n);
    }

    /// Em 64 peças seguidas, com qualquer chave, os números são todos diferentes e nenhum se repete na outra chave
    /// no mesmo lugar mais que por acaso.
    #[test]
    fn the_numbers_look_drawn(a in any::<[u8; 16]>(), b in any::<[u8; 16]>(), start in any::<u32>()) {
        prop_assume!(a != b);
        let (ka, kb) = (Key::from_bytes(a), Key::from_bytes(b));
        let ids: Vec<u32> = (0..64).map(|i| start.wrapping_add(i)).collect();
        let na: BTreeSet<u32> = ids.iter().map(|&n| to_audience(&ka, Audience::Players, n)).collect();
        prop_assert_eq!(na.len(), 64);
        let same = ids
            .iter()
            .filter(|&&n| to_audience(&ka, Audience::Players, n) == to_audience(&kb, Audience::Players, n))
            .count();
        prop_assert!(same <= 1, "{}", same);
    }
}

/// Os 131.072 primeiros números (as duas primeiras metades de cima) dão números todos diferentes, e quase nenhum
/// fica no lugar.
#[test]
fn the_permutation_is_one_to_one() {
    let k = key("000102030405060708090a0b0c0d0e0f");
    let mut seen = BTreeSet::new();
    let mut fixed = 0;
    for n in 0..131_072_u32 {
        let a = to_audience(&k, Audience::Players, n);
        assert!(seen.insert(a), "{n} repete {a}");
        fixed += usize::from(a == n);
    }
    assert!(fixed <= 2, "{fixed}");
    // os extremos
    for n in [0, 1, u32::MAX - 1, u32::MAX] {
        let a = to_audience(&k, Audience::Players, n);
        assert_eq!(to_engine(&k, Audience::Players, a), n);
    }
}

/// As peças 1 a 5, as primeiras de toda mesa, não saem nem pequenas nem em ordem.
#[test]
fn the_first_pieces_say_nothing() {
    let k = key("6d1f3a9c0b7e45f2a8c3d9e1b4f60a57");
    let out: Vec<u32> = (1..=5)
        .map(|n| to_audience(&k, Audience::Players, n))
        .collect();
    assert!(out.iter().all(|&a| a > 5), "{out:?}");
    assert!(out.windows(2).any(|w| w[0] > w[1]), "{out:?}");
}
