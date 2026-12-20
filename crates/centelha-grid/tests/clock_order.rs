//! N4: a ordem de declaração no Tick (combate.md, "Dois sistemas de tempo", o item do P/G/R), com as leituras O1
//! (no empate do bloco de entrada, o menor Raciocínio declara antes, depois o 1d6 da mesa), O2 (o 1d6 da mesa e o
//! número da peça fecham a cadeia), O3 (quem entrou pelo `join` vai pela cadeia normal), O5 (a mesma ordem nos dois
//! sistemas) e O6 (quem desistiu no Tick está livre), e o texto do livro O4 (a peça fica no bloco de entrada até a
//! primeira declaração).

use std::collections::BTreeMap;

use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, DeclareKey, Entry, Mode, entry, step,
};
use centelha_grid::tick::Field;
use centelha_grid::timing::Timing;
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn idle_tick(c: &mut Clock) {
    step(
        c,
        &BTreeMap::new(),
        &BTreeMap::new(),
        Field::default(),
        &ById::new(),
    );
}

fn strike(windup: u32, blow: u32, recovery: u32) -> Action {
    Action {
        timing: Timing::new(windup, blow, recovery).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    }
}

fn declare(c: &mut Clock, piece: u32, action: Action) {
    assert_eq!(c.apply(ClockEvent::Declare { piece, action }), Ok(()));
}

fn key(initiative: i32, wits: i32, alertness: i32, dexterity: i32, roll: u8) -> DeclareKey {
    DeclareKey {
        initiative,
        wits,
        alertness,
        dexterity,
        roll,
    }
}

fn until(c: &mut Clock, tick: u32) {
    while c.tick() < tick {
        idle_tick(c);
    }
}

/// O exemplo misto: no Tick 4 há peças entrando e peças que já estão na luta. Quem entra declara antes, como
/// bloco, pela menor iniciativa, e a peça sem chave fica no fim do bloco; depois vem quem está na luta, pelo menor
/// Raciocínio + Prontidão. Fora da lista ficam quem ainda não entrou e quem está no meio de uma ação. Quem declara
/// sai da lista. Igual nos dois sistemas (O5).
#[test]
fn the_entering_block_declares_first() {
    for mode in [Mode::Pgr, Mode::Simplified] {
        let mut c = Clock::new(mode);
        c.join_at(1, Entry { tick: 1, steps: 0 });
        c.join(2);
        c.join_at(3, Entry { tick: 4, steps: 3 });
        c.join_at(4, Entry { tick: 2, steps: 1 });
        c.join_at(5, Entry { tick: 4, steps: 3 });
        c.join_at(6, Entry { tick: 6, steps: 5 });
        c.join(7);
        let keys: ById<DeclareKey> = [
            (1, key(18, 3, 3, 2, 0)),
            (2, key(0, 1, 2, 2, 0)),
            (3, key(5, 4, 4, 4, 0)),
            (4, key(12, 0, 0, 0, 0)),
            (6, key(1, 0, 0, 0, 0)),
            (7, key(0, 0, 0, 0, 0)),
        ]
        .into_iter()
        .collect();
        assert_eq!(c.declaration_order(&keys), [1, 7, 2], "{mode:?}");
        declare(&mut c, 1, strike(1, 1, 1));
        declare(&mut c, 7, strike(4, 1, 1));
        until(&mut c, 4);
        assert_eq!(c.declaration_order(&keys), [3, 4, 5, 2, 1], "{mode:?}");
        declare(&mut c, 3, strike(1, 1, 1));
        assert_eq!(c.declaration_order(&keys), [4, 5, 2, 1], "{mode:?}");
        // a resolução é a inversa e só decide a narração: o relógio aceita a declaração fora da ordem
        declare(&mut c, 1, strike(1, 1, 1));
        assert_eq!(c.declaration_order(&keys), [4, 5, 2], "{mode:?}");
    }
}

/// O empate na maior iniciativa (combate.md: "age primeiro quem tiver o maior Raciocínio; persistindo, decidam
/// no 1d6"). Agir primeiro é resolver primeiro, e a resolução é a inversa: o maior Raciocínio declara por último
/// (O1). No mesmo Raciocínio, o 1d6 da mesa, e por fim o número da peça (O2). Vale também no empate fora da maior.
#[test]
fn the_tie_at_the_top_initiative() {
    let mut c = Clock::new(Mode::Pgr);
    for (id, e) in entry(1, &[(1, 14), (2, 14), (3, 14), (4, 14), (5, 9), (6, 9)]).iter() {
        c.join_at(*id, *e);
    }
    let keys: ById<DeclareKey> = [
        (1, key(14, 4, 0, 0, 0)),
        (2, key(14, 2, 9, 9, 0)),
        (3, key(14, 4, 0, 0, 6)),
        (4, key(14, 4, 0, 0, 0)),
        (5, key(9, 3, 0, 0, 0)),
        (6, key(9, 1, 0, 0, 0)),
    ]
    .into_iter()
    .collect();
    assert_eq!(c.declaration_order(&keys), [2, 1, 4, 3]);
    let resolution: Vec<u32> = c.declaration_order(&keys).into_iter().rev().collect();
    assert_eq!(
        resolution[..3],
        [3, 4, 1],
        "o maior Raciocínio resolve primeiro"
    );
    idle_tick(&mut c);
    assert_eq!(c.declaration_order(&keys), [6, 5, 2, 1, 4, 3]);
}

/// A peça que espera o contrapé cair continua no bloco de entrada até declarar (O4, texto do livro: a regra da
/// entrada vale só na primeira declaração), mesmo com a iniciativa e os atributos maiores. Depois de declarar e
/// acabar a ação, vai para a cadeia de quem está na luta.
#[test]
fn the_piece_waiting_for_the_off_balance_still_enters() {
    let mut c = Clock::new(Mode::Pgr);
    c.join(1);
    c.join_at(2, Entry { tick: 2, steps: 2 });
    let keys: ById<DeclareKey> = [(1, key(0, 0, 0, 0, 0)), (2, key(20, 9, 9, 9, 6))]
        .into_iter()
        .collect();
    assert_eq!(c.declaration_order(&keys), [1]);
    for tick in 2..=4 {
        until(&mut c, tick);
        assert_eq!(c.off_balance(2, tick), Some(2 - (tick - 2)));
        assert_eq!(c.declaration_order(&keys), [2, 1], "Tick {tick}");
    }
    declare(&mut c, 2, strike(1, 1, 1));
    assert_eq!(c.declaration_order(&keys), [1]);
    until(&mut c, 7);
    assert_eq!(c.declaration_order(&keys), [1, 2]);
}

/// A cadeia de quem está na luta, chave a chave: Raciocínio + Prontidão, Raciocínio, Destreza, a iniciativa, o
/// 1d6 da mesa e o número da peça. Quem entrou pelo `join` vai por ela (O3); quem desistiu no Tick está livre e
/// entra na lista (O6).
#[test]
fn the_chain_after_the_entry() {
    let mut c = Clock::new(Mode::Pgr);
    for id in 1..=8 {
        c.join(id);
    }
    let keys: ById<DeclareKey> = [
        (1, key(0, 3, 3, 0, 0)),
        (2, key(0, 2, 4, 0, 0)),
        (3, key(0, 3, 3, 0, 9)),
        (4, key(0, 3, 3, 1, 6)),
        (5, key(5, 3, 3, 1, 3)),
        (6, key(5, 3, 3, 1, 2)),
        (7, key(5, 3, 3, 1, 2)),
        (8, key(0, 1, 9, 9, 9)),
    ]
    .into_iter()
    .collect();
    assert_eq!(c.declaration_order(&keys), [2, 1, 3, 4, 6, 7, 5, 8]);
    declare(&mut c, 8, strike(3, 1, 1));
    assert_eq!(c.declaration_order(&keys), [2, 1, 3, 4, 6, 7, 5]);
    idle_tick(&mut c);
    assert_eq!(c.apply(ClockEvent::GiveUp { piece: 8 }), Ok(()));
    assert_eq!(c.declaration_order(&keys), [2, 1, 3, 4, 6, 7, 5, 8]);
}

/// As pontas: o relógio vazio, nenhuma chave (o número da peça, cada bloco no seu lugar), as chaves extremas sem
/// estouro na soma, e a chave de uma peça que não está no relógio, que não entra na lista.
#[test]
fn the_ends() {
    let c = Clock::new(Mode::Pgr);
    assert!(c.declaration_order(&ById::new()).is_empty());

    let mut c = Clock::new(Mode::Pgr);
    c.join(9);
    c.join(1);
    c.join_at(5, Entry { tick: 1, steps: 0 });
    c.join_at(3, Entry { tick: 1, steps: 0 });
    assert_eq!(c.declaration_order(&ById::new()), [3, 5, 1, 9]);

    let keys: ById<DeclareKey> = [
        (1, key(i32::MAX, i32::MAX, i32::MAX, i32::MAX, u8::MAX)),
        (9, key(i32::MIN, i32::MIN, i32::MIN, i32::MIN, 0)),
        (5, key(i32::MAX, 0, 0, 0, 0)),
        (3, key(i32::MIN, 0, 0, 0, 0)),
        (42, key(0, 0, 0, 0, 0)),
    ]
    .into_iter()
    .collect();
    assert_eq!(c.declaration_order(&keys), [3, 5, 9, 1]);
    // a peça sem chave vai para o fim do seu bloco
    let keys: ById<DeclareKey> = [(9, key(0, 9, 9, 9, 6))].into_iter().collect();
    assert_eq!(c.declaration_order(&keys), [3, 5, 9, 1]);
}

fn small() -> impl Strategy<Value = i32> {
    prop_oneof![8 => -3_i32..=3, 1 => Just(i32::MIN), 1 => Just(i32::MAX)]
}

proptest! {
    /// A ordem é a do sort da biblioteca sobre a chave do livro (o bloco, a falta de chave, as chaves do bloco e o
    /// número da peça), com peças entrando e na luta, com e sem chave, com empates e nos extremos do `i32`.
    #[test]
    fn the_order_matches_the_library_sort(
        pieces in prop::collection::vec(
            (any::<bool>(), prop::option::of((small(), small(), small(), small(), 0_u8..=2))),
            0..40,
        ),
    ) {
        let mut c = Clock::new(Mode::Pgr);
        let mut given = Vec::new();
        let mut want = Vec::new();
        for (k, (entering, chosen)) in pieces.iter().enumerate() {
            let id = u32::try_from(k + 1).unwrap_or_else(|_| bad("id"));
            if *entering {
                c.join_at(id, Entry { tick: 1, steps: 0 });
            } else {
                c.join(id);
            }
            let chain = match *chosen {
                None => (true, [0_i64; 5]),
                Some((i, w, a, d, r)) => {
                    given.push((id, key(i, w, a, d, r)));
                    let (i, w, a, d, r) =
                        (i64::from(i), i64::from(w), i64::from(a), i64::from(d), i64::from(r));
                    (false, if *entering { [i, w, r, 0, 0] } else { [w + a, w, d, i, r] })
                }
            };
            want.push((!*entering, chain, id));
        }
        want.sort();
        let keys: ById<DeclareKey> = given.into_iter().collect();
        let order: Vec<u32> = want.into_iter().map(|(_, _, id)| id).collect();
        prop_assert_eq!(c.declaration_order(&keys), order);
    }
}
