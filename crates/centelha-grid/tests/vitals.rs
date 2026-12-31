//! A Vida e as condições no combate (ADR 0021): os gestos do Mestre, o que se guarda, o desfazer, o JSON, e o jogador que não recebe
//! nada disso.

mod table;

use centelha_grid::board::{
    ApplyError, Board, BoardError, CONDITION_ID_MAX, CONDITIONS_MAX, ConditionMark, Event,
    EventKind, HpGesture, Intent, Owner, Piece, PieceState, Refusal, Rise, Role, VERSION, Vitals,
    apply, redo_piece, undo_piece, validate, wire,
};
use centelha_grid::clock::Mode;
use centelha_grid::map::Map;
use centelha_grid::wounds::{Harm, MARK_MAX, Wounds};
use proptest::prelude::*;
use table::{MAP, World, arb_pick, bad, intent_of, p, piece, worlds};

const GM: Role = Role::Master;
const PLAYER: Role = Role::Player(7);

fn hp(max: i32, nonlethal: i32, lethal: i32, aggravated: i32) -> Wounds {
    Wounds::new(max, nonlethal, lethal, aggravated).unwrap_or_else(|e| bad(&format!("{e:?}")))
}

fn hurt(piece: u32, harm: Harm, n: i32) -> Intent {
    let gesture = HpGesture::Hurt(harm, n);
    Intent::Hp { piece, gesture }
}

fn does(piece: u32, gesture: HpGesture) -> Intent {
    Intent::Hp { piece, gesture }
}

fn give(piece: u32, hp: Option<Wounds>) -> Intent {
    Intent::AdjustHp { piece, hp }
}

fn mark(piece: u32, id: &str, shown: Option<bool>) -> Intent {
    let id = id.to_owned();
    Intent::Condition { piece, id, shown }
}

fn the_map() -> Map {
    Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

/// A 1 do jogador e a 3 do Mestre, fora da luta e sem Vida.
fn scene() -> (Map, World) {
    let m = the_map();
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    for (id, x, owner) in [(1, 300, Owner::Player(7)), (3, 420, Owner::Master)] {
        let body = piece(x, 450, owner);
        let it = Intent::Place { piece: id, body };
        assert!(w.act(&m, GM, &it, false), "{id}");
    }
    (m, w)
}

/// O que se guarda volta igual, e a versão 7 só existe com Vida ou condição.
fn kept(b: &Board, m: &Map) -> u8 {
    let bytes = b.encode().unwrap_or_default();
    assert_eq!(Board::read(&bytes, m).as_ref(), Ok(b));
    assert_eq!(bytes[3] == VERSION, !b.vitals().is_empty());
    bytes[3]
}

fn go(w: &mut World, m: &Map, it: &Intent) -> Vec<EventKind> {
    let n = w.log.len();
    let asked = validate(&w.board, m, GM, it);
    assert!(asked.is_ok(), "{it:?}: {asked:?}");
    assert!(w.act(m, GM, it, false));
    kept(&w.board, m);
    w.log[n..].iter().map(|e| e.kind.clone()).collect()
}

fn why(w: &World, m: &Map, role: Role, it: &Intent) -> Option<Refusal> {
    validate(&w.board, m, role, it).err()
}

fn of(w: &World, id: u32) -> Vitals {
    w.board.vitals().get(id).cloned().unwrap_or_default()
}

/// Cada gesto muda a marca dele, dois seguidos somam, e o evento traz a Vida que ficou.
#[test]
fn each_gesture_does_its_own() {
    let (m, mut w) = scene();
    let whole = hp(30, 0, 0, 0);
    assert_eq!(
        go(&mut w, &m, &give(3, Some(whole))),
        [EventKind::HpSet {
            piece: 3,
            gesture: None,
            hp: Some(whole),
            fell: false,
        }]
    );
    let steps = [
        (HpGesture::Hurt(Harm::Nonlethal, 20), (20, 0, 0)),
        (HpGesture::Hurt(Harm::Lethal, 4), (20, 4, 0)),
        (HpGesture::Hurt(Harm::Lethal, 4), (20, 8, 0)),
        // aqui ela chega a 0 de pé, e cai
        (HpGesture::Hurt(Harm::Lethal, 2), (20, 10, 0)),
        (HpGesture::Hurt(Harm::Aggravated, 4), (20, 10, 4)),
        (HpGesture::Heal(22), (0, 8, 4)),
        (HpGesture::HealAggravated(1), (0, 8, 3)),
        (HpGesture::KnockOut(50), (19, 8, 3)),
    ];
    for (gesture, (n, l, a)) in steps {
        let to = Some(hp(30, n, l, a));
        assert_eq!(
            go(&mut w, &m, &does(3, gesture)),
            [EventKind::HpSet {
                piece: 3,
                gesture: Some(gesture),
                hp: to,
                fell: (n, l, a) == (20, 10, 0),
            }]
        );
        assert_eq!(of(&w, 3).hp, to);
    }
    // só a peça ferida muda, e a que chegou a 0 está no chão
    assert_eq!(of(&w, 1), Vitals::default());
    assert_eq!(w.board.pieces().get(3).map(|q| q.standing), Some(false));
    go(&mut w, &m, &give(3, None));
    assert_eq!(kept(&w.board, &m), 3);
}

#[test]
fn the_refusals() {
    let (m, mut w) = scene();
    let no = |w: &World, it: &Intent| why(w, &m, GM, it);
    // só o Mestre, também na peça do próprio jogador, e antes de dizer se ela tem Vida
    for it in [
        hurt(1, Harm::Lethal, 1),
        does(1, HpGesture::Heal(1)),
        give(1, Some(hp(9, 0, 0, 0))),
        mark(1, "cego", Some(true)),
        mark(1, "cego", None),
        Intent::PlaceWithHp {
            piece: 9,
            body: piece(700, 700, Owner::Player(7)),
            hp: hp(9, 0, 0, 0),
            hidden: false,
        },
    ] {
        assert_eq!(why(&w, &m, PLAYER, &it), Some(Refusal::MasterOnly));
    }
    for it in [
        hurt(9, Harm::Lethal, 1),
        give(9, None),
        mark(9, "cego", None),
    ] {
        assert_eq!(no(&w, &it), Some(Refusal::UnknownPiece));
    }
    let blow = hurt(3, Harm::Lethal, 1);
    assert_eq!(no(&w, &blow), Some(Refusal::NoHp));
    assert_eq!(no(&w, &give(3, None)), Some(Refusal::SameHp));
    let some = Some(hp(10, 0, 4, 0));
    go(&mut w, &m, &give(3, some));
    assert_eq!(no(&w, &give(3, some)), Some(Refusal::SameHp));
    for n in [i32::MIN, -1, 0, MARK_MAX + 1, i32::MAX] {
        for g in [
            HpGesture::Hurt(Harm::Lethal, n),
            HpGesture::KnockOut(n),
            HpGesture::Heal(n),
            HpGesture::HealAggravated(n),
        ] {
            assert_eq!(no(&w, &does(3, g)), Some(Refusal::BadHp), "{g:?}");
        }
    }
    // a soma que passaria do limite da marca
    let over = hurt(3, Harm::Lethal, MARK_MAX - 3);
    assert_eq!(no(&w, &over), Some(Refusal::BadHp));
    assert_eq!(no(&w, &hurt(3, Harm::Lethal, MARK_MAX - 4)), None);
    let grave = does(3, HpGesture::HealAggravated(1));
    assert_eq!(no(&w, &grave), Some(Refusal::SameHp));
    go(&mut w, &m, &hurt(3, Harm::Lethal, 6));
    let down = does(3, HpGesture::KnockOut(5));
    assert_eq!(no(&w, &down), Some(Refusal::SameHp));
}

/// As condições ficam em ordem de `id`, cada uma uma vez, até 16.
#[test]
fn the_conditions_are_marks() {
    let (m, mut w) = scene();
    let no = |w: &World, it: &Intent| why(w, &m, GM, it);
    for (id, shown) in [("sangrando", true), ("cego", false), ("desgaste-2", true)] {
        go(&mut w, &m, &mark(3, id, Some(shown)));
    }
    let list = |w: &World| -> Vec<(String, bool)> {
        let all = of(w, 3).conditions.into_iter();
        all.map(|c| (c.id, c.shown)).collect()
    };
    let is = |id: &str, shown| (id.to_owned(), shown);
    assert_eq!(
        list(&w),
        [
            is("cego", false),
            is("desgaste-2", true),
            is("sangrando", true)
        ]
    );
    let again = mark(3, "cego", Some(false));
    assert_eq!(no(&w, &again), Some(Refusal::SameCondition));
    let absent = mark(3, "surdo", None);
    assert_eq!(no(&w, &absent), Some(Refusal::NoCondition));
    // mostrar a oculta troca no lugar
    go(&mut w, &m, &mark(3, "cego", Some(true)));
    go(&mut w, &m, &mark(3, "desgaste-2", None));
    assert_eq!(list(&w), [is("cego", true), is("sangrando", true)]);
    let long = "a".repeat(CONDITION_ID_MAX + 1);
    for id in ["", "Cego", "em chamas", "erratíco", "a_b", &long] {
        let it = mark(3, id, Some(true));
        assert_eq!(no(&w, &it), Some(Refusal::BadCondition), "{id}");
    }
    assert_eq!(no(&w, &mark(3, &long[1..], Some(true))), None);
    for n in 0..CONDITIONS_MAX - 2 {
        go(&mut w, &m, &mark(3, &format!("x{n:02}"), Some(true)));
    }
    let more = mark(3, "z", Some(true));
    assert_eq!(no(&w, &more), Some(Refusal::TooManyConditions));
    // cheia, ela ainda troca e tira
    assert_eq!(no(&w, &mark(3, "cego", Some(false))), None);
    assert_eq!(no(&w, &mark(3, "cego", None)), None);
}

/// A peça posta já com a Vida; a que sai leva a dela, e a que entra no mesmo número começa sem.
#[test]
fn it_comes_and_goes_with_the_piece() {
    let (m, mut w) = scene();
    let body = piece(600, 700, Owner::Master);
    let mine = hp(12, 0, 3, 0);
    let put = |piece, hidden| Intent::PlaceWithHp {
        piece,
        body,
        hp: mine,
        hidden,
    };
    let placed = EventKind::Placed {
        piece: 5,
        body,
        hp: Some(mine),
    };
    assert_eq!(go(&mut w, &m, &put(5, false)), [placed]);
    assert_eq!(of(&w, 5).hp, Some(mine));
    go(&mut w, &m, &mark(5, "cego", Some(true)));
    let before = PieceState::of(&w.board, 5);
    go(&mut w, &m, &Intent::Remove { piece: 5 });
    assert!(w.board.vitals().is_empty());
    let mut back = w.clone();
    go(&mut w, &m, &Intent::Place { piece: 5, body });
    assert_eq!(of(&w, 5), Vitals::default());
    // desfazer a retirada devolve tudo
    back.turn(&m, true);
    assert_eq!(PieceState::of(&back.board, 5), before);
    // escondida, é o pôr e o esconder
    let (m, mut w) = scene();
    let events = go(&mut w, &m, &put(5, true));
    assert!(matches!(
        events[..],
        [
            EventKind::Placed { hp: Some(_), .. },
            EventKind::Hidden {
                piece: 5,
                mark: false
            }
        ]
    ));
    let player = Intent::PlaceWithHp {
        piece: 6,
        body: piece(800, 700, Owner::Player(7)),
        hp: mine,
        hidden: true,
    };
    assert_eq!(why(&w, &m, GM, &player), Some(Refusal::PlayerPiece));
}

/// Um desfazer leva o último gesto inteiro, e o refazer o traz.
#[test]
fn undo_takes_the_last_gesture() {
    let (m, mut w) = scene();
    let mut seen = vec![w.board.clone()];
    for it in [
        give(3, Some(hp(30, 0, 0, 0))),
        hurt(3, Harm::Lethal, 8),
        mark(3, "cego", Some(false)),
        does(3, HpGesture::Heal(3)),
        mark(3, "cego", Some(true)),
        mark(3, "cego", None),
        give(3, None),
    ] {
        go(&mut w, &m, &it);
        seen.push(w.board.clone());
    }
    let same = |w: &World, b: &Board| {
        assert_eq!(w.board.vitals(), b.vitals());
        kept(&w.board, &m);
    };
    for b in seen.iter().rev().skip(1) {
        w.turn(&m, true);
        same(&w, b);
    }
    for b in &seen[1..] {
        w.turn(&m, false);
        same(&w, b);
    }
}

/// Desfazer só numa peça leva a Vida e a condição dela, e as das outras ficam.
#[test]
fn undoing_one_piece_takes_only_hers() {
    let (m, mut w) = scene();
    for id in [1, 3] {
        go(&mut w, &m, &give(id, Some(hp(20, 0, 0, 0))));
    }
    go(&mut w, &m, &hurt(1, Harm::Lethal, 5));
    let after_blow = PieceState::of(&w.board, 1);
    go(&mut w, &m, &mark(1, "cego", Some(false)));
    let marked = PieceState::of(&w.board, 1);
    go(&mut w, &m, &hurt(3, Harm::Aggravated, 7));
    let other = of(&w, 3);
    let turn = |w: &mut World, back: bool| {
        let f = if back { undo_piece } else { redo_piece };
        let got = f(&w.base, &m, GM, &w.log, 1);
        let (events, board) = got.unwrap_or_else(|e| bad(&format!("{e}")));
        // o evento sozinho dá o mesmo estado, também depois do JSON
        let mut b = w.board.clone();
        for e in &events {
            let text = wire::event_to_json(e).unwrap_or_default();
            assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
            assert_eq!(apply(&mut b, &m, e), Ok(()));
        }
        assert_eq!(b, board);
        kept(&b, &m);
        w.log.extend(events);
        w.board = board;
    };
    turn(&mut w, true);
    assert_eq!(PieceState::of(&w.board, 1), after_blow);
    turn(&mut w, true);
    assert_eq!(of(&w, 1).hp, Some(hp(20, 0, 0, 0)));
    assert_eq!(of(&w, 3), other);
    turn(&mut w, true);
    assert_eq!(of(&w, 1), Vitals::default());
    turn(&mut w, false);
    turn(&mut w, false);
    turn(&mut w, false);
    assert_eq!(PieceState::of(&w.board, 1), marked);
    assert_eq!(of(&w, 3), other);
}

/// O evento que não casa com o estado é recusado, e nada muda.
#[test]
fn the_forged_event_is_refused() {
    let (m, mut w) = scene();
    let try_it = |w: &World, kind: EventKind| {
        let mut b = w.board.clone();
        let (v, seq) = (kind.version(), b.seq() + 1);
        let got = apply(&mut b, &m, &Event { v, seq, kind });
        assert_eq!(got.is_err(), b == w.board);
        got
    };
    let no = Err(ApplyError::Mismatch);
    let set = |piece, gesture, hp| EventKind::HpSet {
        piece,
        gesture,
        hp,
        fell: false,
    };
    let cond = |piece, id: &str, shown| EventKind::ConditionSet {
        piece,
        id: id.to_owned(),
        shown,
    };
    let (blow, some) = (Some(HpGesture::Hurt(Harm::Lethal, 2)), Some(hp(9, 0, 2, 0)));
    // o golpe em quem não tem Vida, a peça que não existe, o que já está assim
    assert_eq!(try_it(&w, set(3, blow, some)), no);
    assert_eq!(try_it(&w, set(9, None, some)), no);
    assert_eq!(try_it(&w, set(3, None, None)), no);
    assert_eq!(try_it(&w, cond(9, "cego", Some(true))), no);
    assert_eq!(try_it(&w, cond(3, "cego", None)), no);
    assert_eq!(try_it(&w, cond(3, "Cego", Some(true))), no);
    go(&mut w, &m, &give(3, Some(hp(9, 0, 0, 0))));
    assert_eq!(try_it(&w, set(3, blow, some)), Ok(()));
    assert_eq!(try_it(&w, set(3, blow, None)), no);
    let zero = Some(HpGesture::Hurt(Harm::Lethal, 0));
    assert_eq!(try_it(&w, set(3, zero, some)), no);
    for n in 0..CONDITIONS_MAX {
        go(&mut w, &m, &mark(3, &format!("x{n:02}"), Some(true)));
    }
    assert_eq!(try_it(&w, cond(3, "z", Some(true))), no);
    // o estado inteiro da peça passa pelas mesmas contas
    let good = PieceState::of(&w.board, 3).unwrap_or_else(|| bad("sem a 3"));
    let c = |id: &str| ConditionMark {
        id: id.to_owned(),
        shown: true,
    };
    for (list, fits) in [
        (vec![c("a"), c("b")], true),
        (vec![c("b"), c("a")], false),
        (vec![c("a"), c("a")], false),
        (vec![c("A")], false),
        ((0..17).map(|n| c(&format!("x{n:02}"))).collect(), false),
    ] {
        let mut state = good.clone();
        state.vitals.conditions = list;
        let kind = EventKind::PieceBack {
            piece: 3,
            seq: 1,
            redo: false,
            state: Some(Box::new(state)),
            going: Vec::new(),
        };
        assert_eq!(try_it(&w, kind).is_ok(), fits);
    }
}

/// O instantâneo torto é recusado: cada estado tem uma escrita só.
#[test]
fn the_snapshot_is_strict() {
    let (m, mut w) = scene();
    let plain = w.board.clone();
    go(&mut w, &m, &give(1, Some(hp(9, 1, 2, 3))));
    go(&mut w, &m, &mark(1, "ab", Some(true)));
    go(&mut w, &m, &mark(1, "cd", Some(false)));
    go(&mut w, &m, &mark(3, "ab", Some(true)));
    let bytes = w.board.encode().unwrap_or_default();
    // duas peças: a 1 com a Vida e duas condições, a 3 só com uma
    let tail = [
        2, 1, 1, 18, 2, 4, 6, 2, 2, b'a', b'b', 1, 2, b'c', b'd', 0, 3, 0, 1, 2, b'a', b'b', 1,
    ];
    assert!(bytes.ends_with(&tail));
    let at = bytes.len() - tail.len();
    let with = |i: usize, b: u8| {
        let mut out = bytes.clone();
        out[at + i] = b;
        Board::decode(&out).err()
    };
    let bad_value = Some(BoardError::Invalid);
    assert_eq!(with(3, 20), None);
    // a máxima 0, a marca negativa, o sinal que não existe
    assert_eq!(with(3, 0), bad_value);
    assert_eq!(with(4, 1), bad_value);
    assert_eq!(with(2, 4), bad_value);
    assert_eq!(with(17, 4), bad_value);
    assert_eq!(with(15, 2), bad_value);
    // o 2 é o "não desmaia", com a Vida ou sem
    assert_eq!(with(2, 3), None);
    assert_eq!(with(17, 2), None);
    // a condição fora de ordem, repetida e fora da forma
    assert_eq!(with(13, b'a'), None);
    assert_eq!(with(9, b'x'), bad_value);
    assert_eq!(with(9, b'A'), bad_value);
    assert_eq!(with(9, 0xff), bad_value);
    // a peça fora de ordem, a que não existe
    assert_eq!(with(16, 1), Some(BoardError::Order));
    assert_eq!(with(16, 4), bad_value);
    // a peça sem Vida nem condição, e a 7 sem ninguém
    let mut empty = bytes[..at].to_vec();
    empty.extend([1, 1, 0, 0]);
    assert_eq!(Board::decode(&empty).err(), bad_value);
    empty.truncate(at);
    empty.push(0);
    assert_eq!(Board::decode(&empty).err(), bad_value);
    // a 6 sem ninguém se levantando segue recusada, e a 7 pode ter alguém
    let mut six = bytes[..at].to_vec();
    six[3] = 6;
    assert_eq!(Board::decode(&six).err(), bad_value);
    assert_ne!(plain.hash(), w.board.hash());
    let rolls = vec![(1, 12, 6), (3, 12, 5)];
    go(&mut w, &m, &Intent::Initiative { rolls });
    go(&mut w, &m, &Intent::Down { piece: 1 });
    for _ in 0..30 {
        let how = Rise::Action;
        if w.act(&m, PLAYER, &Intent::Stand { piece: 1, how }, false) {
            break;
        }
        go(&mut w, &m, &Intent::CloseTick);
    }
    assert!(w.board.clock().action(1).is_some());
    assert_eq!(kept(&w.board, &m), VERSION);
    for it in [
        give(1, None),
        mark(1, "ab", None),
        mark(1, "cd", None),
        mark(3, "ab", None),
    ] {
        go(&mut w, &m, &it);
    }
    assert_eq!(kept(&w.board, &m), 6);
}

/// O hash muda com cada número e cada condição.
#[test]
fn the_hash_sees_each_field() {
    let (m, w) = scene();
    let mut seen = std::collections::BTreeSet::new();
    let cases: [&[Intent]; 8] = [
        &[give(1, Some(hp(9, 0, 0, 0)))],
        &[give(3, Some(hp(9, 0, 0, 0)))],
        &[give(1, Some(hp(9, 1, 0, 0)))],
        &[give(1, Some(hp(9, 0, 1, 0)))],
        &[give(1, Some(hp(9, 0, 0, 1)))],
        &[mark(1, "cego", Some(true))],
        &[mark(1, "cego", Some(false))],
        &[mark(1, "surdo", Some(true))],
    ];
    for list in cases {
        let mut w = w.clone();
        for it in list {
            go(&mut w, &m, it);
        }
        assert!(seen.insert(w.board.hash()), "{list:?}");
    }
}

/// O JSON das intenções e dos eventos, letra por letra, e o que a leitura recusa.
#[test]
fn the_wire_keeps_them() {
    let full = Some(hp(30, 20, 5, 1));
    for (it, text) in [
        (
            hurt(3, Harm::Lethal, 10),
            r#"{"v":2,"tipo":"ferir","peca":3,"dano":10,"marca":"letal","so_derrubar":false}"#,
        ),
        (
            does(3, HpGesture::KnockOut(4)),
            r#"{"v":2,"tipo":"ferir","peca":3,"dano":4,"marca":"nao_letal","so_derrubar":true}"#,
        ),
        (
            does(3, HpGesture::Heal(4)),
            r#"{"v":2,"tipo":"curar","peca":3,"cura":4,"agravado":false}"#,
        ),
        (
            does(3, HpGesture::HealAggravated(4)),
            r#"{"v":2,"tipo":"curar","peca":3,"cura":4,"agravado":true}"#,
        ),
        (
            give(3, full),
            r#"{"v":2,"tipo":"ajustar_vida","peca":3,"vida":{"maxima":30,"nao_letal":20,"letal":5,"agravado":1}}"#,
        ),
        (
            give(3, None),
            r#"{"v":2,"tipo":"ajustar_vida","peca":3,"vida":null}"#,
        ),
        (
            mark(3, "em-chamas", Some(false)),
            r#"{"v":2,"tipo":"marcar","peca":3,"condicao":"em-chamas","a_vista":false}"#,
        ),
        (
            mark(3, "em-chamas", None),
            r#"{"v":2,"tipo":"desmarcar","peca":3,"condicao":"em-chamas"}"#,
        ),
    ] {
        assert_eq!(wire::intent_to_json(&it).as_deref(), Ok(text));
        assert_eq!(wire::intent_from_json(text), Ok(it));
    }
    for text in [
        r#"{"v":1,"tipo":"ferir","peca":3,"dano":10,"marca":"letal","so_derrubar":false}"#,
        r#"{"v":2,"tipo":"ferir","peca":3,"dano":10,"marca":"letal","so_derrubar":true}"#,
        r#"{"v":2,"tipo":"ferir","peca":3,"dano":10,"marca":"fogo","so_derrubar":false}"#,
        r#"{"v":2,"tipo":"ferir","peca":3,"dano":10,"marca":"letal"}"#,
        r#"{"v":2,"tipo":"ajustar_vida","peca":3}"#,
        r#"{"v":2,"tipo":"ajustar_vida","peca":3,"vida":{"maxima":0,"nao_letal":0,"letal":0,"agravado":0}}"#,
        r#"{"v":2,"tipo":"ajustar_vida","peca":3,"vida":{"maxima":9,"nao_letal":-1,"letal":0,"agravado":0}}"#,
        r#"{"v":2,"tipo":"marcar","peca":3,"condicao":"Em chamas","a_vista":true}"#,
        r#"{"v":2,"tipo":"desmarcar","peca":3,"condicao":"cego","a_vista":true}"#,
    ] {
        assert!(wire::intent_from_json(text).is_err(), "{text}");
    }
    let event = |kind: EventKind| Event {
        v: kind.version(),
        seq: 4,
        kind,
    };
    let set = |gesture, hp| {
        event(EventKind::HpSet {
            piece: 3,
            gesture,
            hp,
            fell: false,
        })
    };
    let life = r#"{"maxima":30,"nao_letal":20,"letal":5,"agravado":1}"#;
    for (gesture, word) in [
        (HpGesture::Hurt(Harm::Nonlethal, 7), "nao_letal"),
        (HpGesture::Hurt(Harm::Lethal, 7), "letal"),
        (HpGesture::Hurt(Harm::Aggravated, 7), "agravado"),
        (HpGesture::KnockOut(7), "derrubar"),
        (HpGesture::Heal(7), "curar"),
        (HpGesture::HealAggravated(7), "curar_agravado"),
    ] {
        let e = set(Some(gesture), full);
        let text = format!(
            r#"{{"v":2,"seq":4,"tipo":"vida","peca":3,"gesto":"{word}","valor":7,"vida":{life}}}"#
        );
        assert_eq!(wire::event_to_json(&e).as_ref(), Ok(&text));
        assert_eq!(wire::event_from_json(&text), Ok(e));
    }
    let cond = |shown| {
        event(EventKind::ConditionSet {
            piece: 3,
            id: "cego".into(),
            shown,
        })
    };
    for (e, text) in [
        (
            set(None, None),
            r#"{"v":2,"seq":4,"tipo":"vida","peca":3,"gesto":"ajustar","vida":null}"#,
        ),
        (
            cond(Some(true)),
            r#"{"v":2,"seq":4,"tipo":"condicao","peca":3,"condicao":"cego","a_vista":true}"#,
        ),
        (
            cond(None),
            r#"{"v":2,"seq":4,"tipo":"condicao","peca":3,"condicao":"cego","a_vista":null}"#,
        ),
    ] {
        assert_eq!(wire::event_to_json(&e).as_deref(), Ok(text));
        assert_eq!(wire::event_from_json(text), Ok(e));
    }
    for text in [
        r#"{"v":2,"seq":4,"tipo":"vida","peca":3,"gesto":"ajustar","valor":7,"vida":null}"#,
        r#"{"v":2,"seq":4,"tipo":"vida","peca":3,"gesto":"letal","vida":null}"#,
        r#"{"v":2,"seq":4,"tipo":"condicao","peca":3,"condicao":"cego"}"#,
    ] {
        assert!(wire::event_from_json(text).is_err(), "{text}");
    }
    // o pôr com a Vida é o mesmo `por`, com um campo a mais no corpo; sem ela, o texto é o de sempre
    let body = piece(300, 450, Owner::Master);
    for hidden in [false, true] {
        let bare = if hidden {
            Intent::PlaceHidden { piece: 5, body }
        } else {
            Intent::Place { piece: 5, body }
        };
        let bare = wire::intent_to_json(&bare).unwrap_or_default();
        let it = Intent::PlaceWithHp {
            piece: 5,
            body,
            hp: hp(30, 20, 5, 1),
            hidden,
        };
        let text = wire::intent_to_json(&it).unwrap_or_default();
        // sem as duas chaves do fim, a do corpo e a da intenção
        let open = &bare[..bare.len() - 2];
        let put = |life: &str| format!(r#"{open},"vida":{life}}}}}"#);
        assert_eq!(text, put(life));
        assert_eq!(wire::intent_from_json(&text), Ok(it));
        assert!(wire::intent_from_json(&put("null")).is_err());
    }
}

/// Um gesto na Vida ou nas condições de uma das peças `ids`, pelos números sorteados.
fn vital(b: &Board, ids: &[u32], &(kind, k, n, m): &(u8, usize, i32, i32)) -> Intent {
    let id = ids[k % ids.len()];
    let has = b.vitals().get(id).is_some_and(|v| v.hp.is_some());
    let name = ["cego", "sangrando", "em-chamas", "morto"][(n % 4) as usize];
    match kind {
        0 | 1 if has => hurt(id, Harm::Nonlethal, n),
        2 | 3 if has => hurt(id, Harm::Lethal, n),
        4 if has => hurt(id, Harm::Aggravated, n),
        5 if has => does(id, HpGesture::KnockOut(n)),
        6 if has => does(id, HpGesture::Heal(n)),
        7 if has => does(id, HpGesture::HealAggravated(n)),
        8 if has => give(id, None),
        9 | 10 => mark(id, name, Some(m % 2 == 0)),
        11 => mark(id, name, None),
        14 | 15 => Intent::StaysUp {
            piece: id,
            on: kind == 14,
        },
        _ => give(id, Some(hp(m, n / 3, n / 4, n / 5))),
    }
}

fn is_faint(w: &World, id: u32) -> bool {
    of(w, id).is_faint()
}

/// O gesto faria a peça desmaiar ou acordar: isso os dois mundos fazem juntos.
fn turns_faint(w: &World, m: &Map, it: &Intent) -> bool {
    let mut after = w.board.clone();
    for e in validate(&w.board, m, GM, it).unwrap_or_default() {
        assert_eq!(apply(&mut after, m, &e), Ok(()));
    }
    let faint = |b: &Board, id: u32| b.vitals().get(id).is_some_and(Vitals::is_faint);
    (1..5).any(|id| faint(&after, id) != faint(&w.board, id))
}

/// A peça desmaia nos dois mundos, ou acorda, cada um com a Vida dele.
fn faint_or_wake(m: &Map, (a, b): (&mut World, &mut World), id: u32, (n, k): (i32, i32)) {
    assert_eq!(is_faint(a, id), is_faint(b, id));
    if !a.board.pieces().contains(id) {
        return;
    }
    let (one, two) = if is_faint(a, id) {
        (None, hp(60, n / 3, 0, 1))
    } else {
        if of(b, id).stays_up {
            // só do segundo mundo, e a peça segue acordada
            b.act(m, GM, &give(id, Some(hp(60, 0, 0, 0))), true);
            let off = Intent::StaysUp {
                piece: id,
                on: false,
            };
            assert!(b.act(m, GM, &off, true));
        }
        (Some(hp(10, 0, 10, 0)), hp(k, k, n, 0))
    };
    assert!(a.act(m, GM, &give(id, one), false));
    assert!(b.act(m, GM, &give(id, Some(two)), false));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Dois mundos: o segundo tem Vida e condições em qualquer peça, do grupo ou não, no meio dos mesmos gestos, e a peça que desmaia
    /// ou acorda o faz nos dois, com Vidas diferentes. A vista do grupo ainda não traz nada disso: as vistas, os lotes e as
    /// respostas ao jogador são os mesmos, também no desfazer e no refazer.
    #[test]
    fn the_players_get_nothing_in_two_worlds(
        steps in prop::collection::vec(
            (arb_pick(), (0..16_u8, 0..4_usize, 1..40_i32, 1..60_i32), 0..16_u8, arb_pick()),
            1..16,
        ),
    ) {
        let m = the_map();
        let (mut a, _) = worlds(&m);
        let mut b = a.clone();
        let ids = [1, 2, 3, 4];
        for (shared, only, what, asked) in &steps {
            let it = vital(&b.board, &ids, only);
            let sent = b.lots.len();
            if !turns_faint(&b, &m, &it) && b.act(&m, GM, &it, true) {
                prop_assert_eq!(b.lots.len(), sent, "{:?}", it);
                // o gesto novo acaba com o que se podia refazer: os dois mundos seguem com a mesma pilha
                a.undone.clear();
            }
            if *what < 9 {
                let it = intent_of(&a.board, &ids, shared);
                prop_assert_eq!(a.act(&m, GM, &it, false), b.act(&m, GM, &it, false));
            } else if *what >= 12 {
                faint_or_wake(&m, (&mut a, &mut b), ids[only.1], (only.2, only.3));
            } else {
                // só na ida ou só na volta, e os dois passam pelo mesmo gesto comum
                let back = *what < 11;
                prop_assert_eq!(a.turn_shared(&m, back), b.turn_shared(&m, back));
            }
            prop_assert_eq!(&a.view, &b.view);
            prop_assert_eq!(&a.lots, &b.lots);
            kept(&b.board, &m);
            let it = intent_of(&a.board, &ids, asked);
            let says = |w: &World| {
                let got = validate(&w.board, &m, PLAYER, &it);
                got.map(|l| l.into_iter().map(|e| e.kind).collect::<Vec<_>>())
            };
            prop_assert_eq!(says(&a), says(&b), "{:?}", it);
        }
    }
}

/// A Vida não mexe no corpo que o Tick lê, e segue com a peça que muda de lugar.
#[test]
fn the_body_stays_the_same() {
    let (m, mut w) = scene();
    let body = |w: &World| -> Option<Piece> { w.board.pieces().get(3).copied() };
    let before = body(&w);
    go(&mut w, &m, &give(3, Some(hp(5, 0, 4, 0))));
    go(&mut w, &m, &mark(3, "morto", Some(true)));
    assert_eq!(body(&w), before);
    let to = p(600, 700);
    go(&mut w, &m, &Intent::Reposition { piece: 3, to });
    assert_eq!(of(&w, 3).hp, Some(hp(5, 0, 4, 0)));
}
