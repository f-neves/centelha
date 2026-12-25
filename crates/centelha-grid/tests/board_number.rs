//! O número da peça por audiência (ADR 0018, item 13): a permutação com a chave do combate é bijetora, a volta é
//! exata, chaves diferentes dão números diferentes, e a chave fora da grafia não se lê.

use std::collections::BTreeSet;

use centelha_grid::Point;
use centelha_grid::board::Bump;
use centelha_grid::board::number::{Key, renumber_kind, renumber_order, to_audience, to_engine};
use centelha_grid::board::view::Audience;
use centelha_grid::board::{EventKind, TickMore};
use centelha_grid::clock::MoveRefusal;
use centelha_grid::tick::Order;
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn key(hex: &str) -> Key {
    Key::from_hex(hex).unwrap_or_else(|| bad("chave"))
}

/// A escondida e a mostrada (fatia d2), o aliado e o sem aliado (fatia d3) também passam pela renumeração: nada fica de fora no dia em que alguma
/// delas for narrada.
#[test]
fn the_hide_events_are_renumbered() {
    let f = |id: u32| id + 100;
    let at = Point::new(250, 380).unwrap_or_else(|_| bad("ponto"));
    assert_eq!(
        renumber_kind(
            &EventKind::Bumped {
                piece: 3,
                into: Bump::Piece(4),
                pos: at
            },
            &f
        ),
        EventKind::Bumped {
            piece: 103,
            into: Bump::Piece(104),
            pos: at
        }
    );
    assert_eq!(
        renumber_kind(
            &EventKind::Hidden {
                piece: 3,
                mark: true
            },
            &f
        ),
        EventKind::Hidden {
            piece: 103,
            mark: true
        }
    );
    // a conta não é número de peça
    let omitted = EventKind::BumpsOmitted { count: 3 };
    assert_eq!(renumber_kind(&omitted, &f), omitted);
    assert_eq!(
        renumber_kind(&EventKind::Shown { piece: 3 }, &f),
        EventKind::Shown { piece: 103 }
    );
    assert_eq!(
        renumber_kind(
            &EventKind::Allied {
                piece: 3,
                shows_intents: true
            },
            &f
        ),
        EventKind::Allied {
            piece: 103,
            shows_intents: true
        }
    );
    assert_eq!(
        renumber_kind(&EventKind::Unallied { piece: 3 }, &f),
        EventKind::Unallied { piece: 103 }
    );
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

/// O alvo das duas ordens que miram peça é renumerado, e as outras ordens não mudam.
#[test]
fn the_order_target_is_renumbered() {
    let f = |n: u32| n + 100;
    assert_eq!(
        renumber_order(
            &Order::Follow {
                target: 3,
                speed: 2
            },
            &f
        ),
        Order::Follow {
            target: 103,
            speed: 2
        }
    );
    assert_eq!(
        renumber_order(
            &Order::Approach {
                target: 4,
                speed: 1,
                jump: true
            },
            &f
        ),
        Order::Approach {
            target: 104,
            speed: 1,
            jump: true
        }
    );
    let dest = Point::new(10, 20).unwrap_or_else(|_| bad("ponto"));
    let go = Order::GoTo {
        dest,
        speed: 1,
        jump: false,
    };
    assert_eq!(renumber_order(&go, &f), go);
}

proptest! {
    /// As listas de pares do Tick saem renumeradas e de volta à ordem de número, com os mesmos pares, qualquer que
    /// seja a ordem que a renumeração dá.
    #[test]
    fn the_tick_lists_come_back_in_order(n in 1..40_u32, raw in any::<[u8; 16]>()) {
        let k = Key::from_bytes(raw);
        let f = |id: u32| to_audience(&k, Audience::Players, id);
        let reasons = [MoveRefusal::Blow, MoveRefusal::Recovery, MoveRefusal::Debt, MoveRefusal::NoPace];
        let refused: Vec<(u32, MoveRefusal)> = (1..=n).map(|id| (id, reasons[(id % 4) as usize])).collect();
        let kind = EventKind::TickClosed { tick: 3, positions: Vec::new(), refused: refused.clone(), drops: Vec::new(), more: TickMore::default() };
        let EventKind::TickClosed { refused: got, .. } = renumber_kind(&kind, &f) else {
            return Err(TestCaseError::fail("o tipo mudou"));
        };
        prop_assert!(got.windows(2).all(|w| w[0].0 < w[1].0), "{:?}", got);
        let mut want: Vec<(u32, MoveRefusal)> = refused.iter().map(|&(id, r)| (f(id), r)).collect();
        want.sort_by_key(|x| x.0);
        prop_assert_eq!(got, want);
    }
}
