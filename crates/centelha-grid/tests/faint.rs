//! A Vida em 0 (ADR 0021, item 4): a peça desmaia e cai no evento do dano, não age até acordar, e um desfazer devolve tudo.

mod table;

use centelha_grid::Point;
use centelha_grid::board::{
    Board, DoorBlow, Event, EventKind, HpGesture, Intent, Owner, Piece, PieceState, Refusal, Rise,
    Role, Vitals, apply, redo_piece, undo_piece, validate, wire,
};
use centelha_grid::clock::Mode;
use centelha_grid::door::{DoorAction, Weapon};
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::TimingPhase;
use centelha_grid::wounds::{Harm, Wounds};
use table::{MAP, World, bad, p, piece, strike};

const GM: Role = Role::Master;
const PLAYER: Role = Role::Player(7);

fn hp(max: i32, lethal: i32) -> Wounds {
    Wounds::new(max, 0, lethal, 0).unwrap_or_else(|e| bad(&format!("{e:?}")))
}

fn hurt(piece: u32, n: i32) -> Intent {
    let gesture = HpGesture::Hurt(Harm::Lethal, n);
    Intent::Hp { piece, gesture }
}

fn heal(piece: u32, n: i32) -> Intent {
    let gesture = HpGesture::Heal(n);
    Intent::Hp { piece, gesture }
}

fn give(piece: u32, hp: Option<Wounds>) -> Intent {
    Intent::AdjustHp { piece, hp }
}

fn stay(piece: u32, on: bool) -> Intent {
    Intent::StaysUp { piece, on }
}

fn walk(piece: u32, x: i32, y: i32) -> Intent {
    let order = Order::GoTo {
        dest: p(x, y),
        speed: 100,
        jump: false,
    };
    Intent::Order { piece, order }
}

fn go(w: &mut World, m: &Map, it: &Intent) -> Vec<EventKind> {
    let n = w.log.len();
    let asked = validate(&w.board, m, GM, it);
    assert!(asked.is_ok(), "{it:?}: {asked:?}");
    assert!(w.act(m, GM, it, false));
    let bytes = w.board.encode().unwrap_or_default();
    assert_eq!(Board::read(&bytes, m).as_ref(), Ok(&w.board));
    for e in &w.log[n..] {
        let text = wire::event_to_json(e).unwrap_or_default();
        assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
    }
    w.log[n..].iter().map(|e| e.kind.clone()).collect()
}

fn why(w: &World, m: &Map, role: Role, it: &Intent) -> Option<Refusal> {
    validate(&w.board, m, role, it).err()
}

fn state(w: &World, id: u32) -> PieceState {
    PieceState::of(&w.board, id).unwrap_or_else(|| bad("sem a peça"))
}

/// Está no chão, e está desmaiada.
fn lies(w: &World, id: u32) -> (bool, bool) {
    let s = state(w, id);
    (!s.body.standing, s.vitals.is_faint())
}

fn fell(kinds: &[EventKind]) -> bool {
    match kinds {
        [EventKind::HpSet { fell, .. } | EventKind::StaysUpSet { fell, .. }] => *fell,
        _ => bad("o evento é um só"),
    }
}

/// A 1 do jogador e a 3 do Mestre na luta, livres, com 20 de Vida cada uma; a 5 é um enxame, também com 20.
fn fight() -> (Map, World) {
    let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    let swarm = Piece {
        swarm: Some(10),
        ..piece(300, 800, Owner::Master)
    };
    for (piece, body) in [
        (1, piece(300, 450, Owner::Player(7))),
        (3, piece(420, 450, Owner::Master)),
        (5, swarm),
    ] {
        let it = Intent::PlaceWithHp {
            piece,
            body,
            hp: hp(20, 0),
            hidden: false,
        };
        go(&mut w, &m, &it);
    }
    let rolls = vec![(1, 12, 6), (3, 12, 5), (5, 12, 4)];
    go(&mut w, &m, &Intent::Initiative { rolls });
    let free = |w: &World| {
        let idle = |id| w.board.clock().phase(id) == Some(TimingPhase::Idle);
        [1, 3, 5].into_iter().all(idle)
    };
    while !free(&w) {
        go(&mut w, &m, &Intent::CloseTick);
    }
    (m, w)
}

/// O golpe que leva a 0 derruba, e acaba com a ação e com a ordem; um desfazer, de todos ou só dela, devolve tudo.
#[test]
fn zero_drops_her_and_one_undo_brings_all_back() {
    let (m, mut w) = fight();
    let action = strike();
    go(&mut w, &m, &Intent::Declare { piece: 3, action });
    go(&mut w, &m, &walk(3, 440, 700));
    assert!(!fell(&go(&mut w, &m, &hurt(3, 19))));
    let before = state(&w, 3);
    assert!(before.order.is_some() && w.board.clock().action(3).is_some());
    assert!(fell(&go(&mut w, &m, &hurt(3, 1))));
    assert_eq!(lies(&w, 3), (true, true));
    let after = state(&w, 3);
    assert_eq!((&after.order, after.body.pos), (&None, before.body.pos));
    assert_eq!(w.board.clock().action(3), None);
    assert_eq!(w.board.clock().phase(3), Some(TimingPhase::Idle));
    let mut all = w.clone();
    all.turn(&m, true);
    assert_eq!(state(&all, 3), before);
    all.turn(&m, false);
    assert_eq!(state(&all, 3), after);
    let one = |w: &mut World, back: bool| {
        let f = if back { undo_piece } else { redo_piece };
        let got = f(&w.base, &m, GM, &w.log, 3);
        let (events, board) = got.unwrap_or_else(|e| bad(&format!("{e}")));
        w.log.extend(events);
        w.board = board;
    };
    one(&mut w, true);
    assert_eq!(state(&w, 3), before);
    one(&mut w, false);
    assert_eq!(state(&w, 3), after);
    // o Tick passa por ela sem a mover
    go(&mut w, &m, &Intent::CloseTick);
    assert_eq!(state(&w, 3).body, after.body);
}

/// O golpe desfeito só na peça, com Ticks no meio: o que mexeu só na Vida ou nas condições deixa o relógio e a ordem como estão, na
/// ida e na volta; o que a fez desmaiar volta inteiro, com o tempo que faltava.
#[test]
fn only_what_changed_goes_back() {
    let one = |w: &mut World, m: &Map, back: bool| {
        let f = if back { undo_piece } else { redo_piece };
        let got = f(&w.base, m, GM, &w.log, 3);
        let (events, board) = got.unwrap_or_else(|e| bad(&format!("{e}")));
        let mut b = w.board.clone();
        for e in &events {
            assert_eq!(apply(&mut b, m, e), Ok(()));
        }
        assert_eq!(b, board);
        w.log.extend(events);
        w.board = board;
    };
    let cond = Intent::Condition {
        piece: 3,
        id: "cego".into(),
        shown: Some(false),
    };
    for it in [hurt(3, 5), cond, stay(3, true), hurt(3, 20)] {
        let faints = it == hurt(3, 20);
        let (m, mut w) = fight();
        // a ordem de ficar onde está não muda com o Tick
        let action = strike();
        go(&mut w, &m, &Intent::Declare { piece: 3, action });
        let before = state(&w, 3);
        go(&mut w, &m, &it);
        let hit = state(&w, 3);
        go(&mut w, &m, &Intent::CloseTick);
        let now = state(&w, 3);
        assert_eq!(now, hit, "o Tick não mexe nela");
        one(&mut w, &m, true);
        let undone = state(&w, 3);
        assert_eq!(undone.vitals, before.vitals);
        if faints {
            assert_eq!((undone.body, &undone.order), (before.body, &before.order));
            assert!(w.board.clock().action(3).is_some());
            assert_ne!(undone.time, before.time);
        } else {
            let vitals = before.vitals.clone();
            assert_eq!(
                undone,
                PieceState {
                    vitals,
                    ..now.clone()
                }
            );
        }
        go(&mut w, &m, &Intent::CloseTick);
        let later = state(&w, 3);
        one(&mut w, &m, false);
        if faints {
            assert_eq!(lies(&w, 3), (true, true));
            assert_eq!(w.board.clock().action(3), None);
        } else {
            let vitals = hit.vitals.clone();
            assert_eq!(state(&w, 3), PieceState { vitals, ..later });
        }
    }
}

/// Dois desfazeres seguidos, e a volta: o primeiro devolve o lugar com o tempo que faltava, e o segundo, que é só da marca, compara com
/// a mudança dela, e não com o tempo de agora, que já é outro.
#[test]
fn a_second_undo_keeps_the_clock_too() {
    let (m, mut w) = fight();
    let hidden = Intent::Condition {
        piece: 1,
        id: "cego".into(),
        shown: Some(false),
    };
    let vitals = state(&w, 1).vitals;
    go(&mut w, &m, &hidden);
    let marked = state(&w, 1).vitals;
    go(&mut w, &m, &Intent::CloseTick);
    let to = p(300, 600);
    go(&mut w, &m, &Intent::Reposition { piece: 1, to });
    let moved = state(&w, 1);
    go(&mut w, &m, &Intent::CloseTick);
    let turn = |w: &mut World, back: bool| {
        let f = if back { undo_piece } else { redo_piece };
        let got = f(&w.base, &m, GM, &w.log, 1);
        let (events, board) = got.unwrap_or_else(|e| bad(&format!("{e}")));
        w.log.extend(events);
        w.board = board;
        state(w, 1)
    };
    let back = turn(&mut w, true);
    assert_ne!(back.time, moved.time);
    assert_eq!((back.body.pos, &back.vitals), (p(300, 450), &marked));
    let bare = PieceState {
        vitals,
        ..back.clone()
    };
    assert_eq!(turn(&mut w, true), bare);
    go(&mut w, &m, &Intent::CloseTick);
    assert_eq!(turn(&mut w, false), back);
    // e o lugar volta inteiro
    assert_eq!(turn(&mut w, false).body, moved.body);
}

/// O ajuste derruba como o golpe; no chão, o dano não derruba de novo; a cura acorda, e ela segue caída.
#[test]
fn healing_wakes_her_on_the_floor() {
    let (m, mut w) = fight();
    assert!(fell(&go(&mut w, &m, &give(1, Some(hp(20, 20))))));
    assert!(!fell(&go(&mut w, &m, &hurt(1, 5))));
    // ainda em 0: o que fecha não basta
    go(&mut w, &m, &heal(1, 5));
    assert_eq!(lies(&w, 1), (true, true));
    assert!(!fell(&go(&mut w, &m, &heal(1, 1))));
    assert_eq!(lies(&w, 1), (true, false));
    // no chão, ela desmaia de novo sem cair, e o que fazia acaba
    go(&mut w, &m, &walk(1, 300, 600));
    assert!(!fell(&go(&mut w, &m, &hurt(1, 1))));
    assert_eq!(lies(&w, 1), (true, true));
    assert_eq!(state(&w, 1).order, None);
    // sem Vida anotada, não há do que desmaiar
    go(&mut w, &m, &give(1, None));
    assert_eq!(lies(&w, 1), (true, false));
    let how = Rise::Action;
    assert_eq!(why(&w, &m, PLAYER, &Intent::Stand { piece: 1, how }), None);
}

/// Tudo o que é agir dá a mesma recusa, ao jogador na peça dele e ao Mestre; o que não é dela, ele não fica sabendo.
#[test]
fn the_fainted_does_not_act() {
    let (m, mut w) = fight();
    let (from, to) = (p(300, 450), p(300, 500));
    let blow = DoorBlow {
        damage: 5,
        bonus: 0,
        weapon: Weapon::Axe,
    };
    let halt = Order::GoAlong {
        path: Vec::new(),
        speed: 0,
        jump: false,
    };
    let facing = centelha_grid::Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
    let face = Intent::Face { piece: 1, facing };
    let mut acts = vec![
        Intent::Move {
            piece: 1,
            route: vec![from, to],
            expect: from,
        },
        walk(1, 300, 600),
        Intent::Order {
            piece: 1,
            order: halt,
        },
        Intent::Declare {
            piece: 1,
            action: strike(),
        },
        Intent::GiveUp { piece: 1 },
        Intent::OffBeat { piece: 1, ticks: 2 },
        Intent::OffBeatMove {
            piece: 1,
            route: vec![from, to],
            expect: from,
            area: false,
        },
        Intent::Door {
            piece: Some(1),
            wall: 1,
            action: DoorAction::Open,
        },
        Intent::StrikeDoor {
            piece: 1,
            wall: 1,
            blow,
            price: None,
        },
        Intent::StrikeObject {
            piece: 1,
            outline: vec![from, to, p(350, 500)],
            blow,
            price: None,
        },
    ];
    for how in [Rise::Action, Rise::OffBeat, Rise::Now] {
        acts.push(Intent::Stand { piece: 1, how });
    }
    for it in acts.iter().chain([&face]) {
        assert_ne!(why(&w, &m, GM, it), Some(Refusal::Fainted), "{it:?}");
    }
    go(&mut w, &m, &hurt(1, 20));
    for it in &acts {
        for role in [GM, PLAYER] {
            assert_eq!(why(&w, &m, role, it), Some(Refusal::Fainted), "{it:?}");
        }
        let other = why(&w, &m, Role::Player(8), it);
        assert_ne!(other, Some(Refusal::Fainted), "{it:?}");
    }
    assert_eq!(why(&w, &m, PLAYER, &face), Some(Refusal::Fainted));
    // o Mestre ainda a vira, a arrasta, e mexe na porta pelo controle dele
    let door = Intent::Door {
        piece: None,
        wall: 1,
        action: DoorAction::Open,
    };
    for it in [face, Intent::Reposition { piece: 1, to }, door] {
        go(&mut w, &m, &it);
    }
    // a peça do Mestre desmaiada: o jogador recebe o de sempre
    go(&mut w, &m, &hurt(3, 20));
    let theirs = walk(3, 440, 700);
    assert_eq!(why(&w, &m, PLAYER, &theirs), Some(Refusal::NotYours));
}

/// O enxame para e não age, e segue de pé.
#[test]
fn the_swarm_stays_up_and_stops() {
    let (m, mut w) = fight();
    go(&mut w, &m, &walk(5, 300, 900));
    assert!(!fell(&go(&mut w, &m, &hurt(5, 20))));
    assert_eq!(lies(&w, 5), (false, true));
    assert_eq!(state(&w, 5).order, None);
    let again = walk(5, 300, 900);
    assert_eq!(why(&w, &m, GM, &again), Some(Refusal::Fainted));
    let EventKind::StaysUpSet { up, fell, .. } = go(&mut w, &m, &stay(5, true)).remove(0) else {
        return bad("o evento");
    };
    assert_eq!((up, fell), (None, false));
    assert_eq!(why(&w, &m, GM, &again), None);
    assert!(!fell_off(&mut w, &m, 5));
    assert_eq!(lies(&w, 5), (false, true));
    // o que já vem em 0 entra de pé, e desmaiado
    let it = Intent::PlaceWithHp {
        piece: 6,
        body: Piece {
            swarm: Some(10),
            ..piece(700, 800, Owner::Master)
        },
        hp: hp(9, 9),
        hidden: false,
    };
    go(&mut w, &m, &it);
    assert_eq!(lies(&w, 6), (false, true));
}

fn fell_off(w: &mut World, m: &Map, id: u32) -> bool {
    fell(&go(w, m, &stay(id, false)))
}

fn up(kinds: &[EventKind]) -> Option<Point> {
    match kinds {
        [EventKind::StaysUpSet { up, .. }] => *up,
        _ => bad("o evento é um só"),
    }
}

/// Ligado antes, ela passa de 0 sem parar; ligado depois, acorda e fica de pé; desligado em 0, cai.
#[test]
fn the_one_who_does_not_faint() {
    let (m, mut w) = fight();
    let same = Some(Refusal::SameStaysUp);
    assert_eq!(why(&w, &m, GM, &stay(3, false)), same);
    assert_eq!(why(&w, &m, GM, &stay(9, true)), Some(Refusal::UnknownPiece));
    assert_eq!(
        why(&w, &m, PLAYER, &stay(1, true)),
        Some(Refusal::MasterOnly)
    );
    assert_eq!(up(&go(&mut w, &m, &stay(3, true))), None);
    assert_eq!(why(&w, &m, GM, &stay(3, true)), same);
    go(&mut w, &m, &walk(3, 440, 700));
    assert!(!fell(&go(&mut w, &m, &hurt(3, 25))));
    assert_eq!(lies(&w, 3), (false, false));
    assert!(state(&w, 3).order.is_some());
    assert!(fell_off(&mut w, &m, 3));
    assert_eq!(lies(&w, 3), (true, true));
    assert_eq!(state(&w, 3).order, None);
    let here = state(&w, 3).body.pos;
    assert_eq!(up(&go(&mut w, &m, &stay(3, true))), Some(here));
    assert_eq!(lies(&w, 3), (false, false));
    // caída com a Vida acima de 0, o ligar não a levanta
    go(&mut w, &m, &heal(3, 10));
    assert!(!fell_off(&mut w, &m, 3));
    go(&mut w, &m, &Intent::Down { piece: 3 });
    assert_eq!(up(&go(&mut w, &m, &stay(3, true))), None);
    assert_eq!(lies(&w, 3), (true, false));
    // com alguém por cima, o lugar é o do levantar-se: o mesmo que o Mestre teria pelo gesto dele
    assert!(!fell_off(&mut w, &m, 3));
    go(&mut w, &m, &hurt(3, 30));
    go(&mut w, &m, &Intent::Reposition { piece: 1, to: here });
    let mut other = w.clone();
    let at = up(&go(&mut w, &m, &stay(3, true)));
    assert!(at.is_some_and(|at| at != here));
    assert_eq!(Some(state(&w, 3).body.pos), at);
    go(&mut other, &m, &heal(3, 60));
    let how = Rise::Now;
    go(&mut other, &m, &Intent::Stand { piece: 3, how });
    assert_eq!(state(&other, 3).body, state(&w, 3).body);
}

/// O "não desmaia" se guarda também em quem não tem Vida nem condição, e vale para a Vida que ela ganhar.
#[test]
fn the_mark_stays_without_hp() {
    let (m, mut w) = fight();
    go(&mut w, &m, &give(3, None));
    go(&mut w, &m, &stay(3, true));
    assert!(state(&w, 3).vitals.stays_up);
    assert!(!fell(&go(&mut w, &m, &give(3, Some(hp(9, 9))))));
    assert_eq!(lies(&w, 3), (false, false));
    go(&mut w, &m, &give(3, None));
    assert!(!fell_off(&mut w, &m, 3));
    assert!(!w.board.vitals().contains(3));
}

/// Sem lugar para ficar de pé, ela acorda e segue no chão.
#[test]
fn without_room_she_wakes_on_the_floor() {
    let side = |a: (i32, i32), b: (i32, i32)| {
        let ((x, y), (z, k)) = (a, b);
        format!(r#"{{"de":[{x},{y}],"ate":[{z},{k}],"espessura":10,"tapa":false}}"#)
    };
    let (a, b, c, d) = ((460, 460), (540, 460), (540, 540), (460, 540));
    let walls = [side(a, b), side(b, c), side(c, d), side(d, a)].join(",");
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],
        "muros":[{walls}],"objetos":[]}}"#
    );
    let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    let body = piece(500, 500, Owner::Master);
    let hp = hp(10, 12);
    let hidden = false;
    // a que já vem em 0 entra no chão, e a outra cabe por cima
    let it = Intent::PlaceWithHp {
        piece: 3,
        body,
        hp,
        hidden,
    };
    go(&mut w, &m, &it);
    assert_eq!(lies(&w, 3), (true, true));
    go(&mut w, &m, &Intent::Place { piece: 4, body });
    assert_eq!(up(&go(&mut w, &m, &stay(3, true))), None);
    assert_eq!(lies(&w, 3), (true, false));
}

/// Desfazer só a peça leva e traz o pôr e o tirar com a Vida dela.
#[test]
fn placing_and_removing_with_hp_for_one_piece() {
    let (m, mut w) = fight();
    let body = piece(600, 700, Owner::Master);
    let it = Intent::PlaceWithHp {
        piece: 8,
        body,
        hp: hp(9, 9),
        hidden: true,
    };
    go(&mut w, &m, &it);
    let placed = state(&w, 8);
    assert!(placed.vitals.is_faint() && !placed.body.standing);
    let turn = |w: &mut World, back: bool| {
        let f = if back { undo_piece } else { redo_piece };
        let got = f(&w.base, &m, GM, &w.log, 8);
        let (events, board) = got.unwrap_or_else(|e| bad(&format!("{e}")));
        let mut b = w.board.clone();
        for e in &events {
            assert_eq!(apply(&mut b, &m, e), Ok(()));
        }
        assert_eq!(b, board);
        w.log.extend(events);
        w.board = board;
        PieceState::of(&w.board, 8)
    };
    assert_eq!(turn(&mut w, true), None);
    assert!(!w.board.vitals().contains(8));
    assert_eq!(turn(&mut w, false).as_ref(), Some(&placed));
    go(&mut w, &m, &stay(8, true));
    let mended = state(&w, 8);
    go(&mut w, &m, &Intent::Remove { piece: 8 });
    assert_eq!(turn(&mut w, true).as_ref(), Some(&mended));
    assert_eq!(turn(&mut w, false), None);
    assert!(!w.board.vitals().contains(8));
}

/// O evento que diz outra coisa do que acontece é recusado, e nada muda.
#[test]
fn the_forged_fall_is_refused() {
    let (m, mut w) = fight();
    let fits = |w: &World, kind: EventKind| {
        let mut b = w.board.clone();
        let (v, seq) = (kind.version(), b.seq() + 1);
        let ok = apply(&mut b, &m, &Event { v, seq, kind }).is_ok();
        assert_eq!(ok, b != w.board);
        ok
    };
    let set = |hp, fell| EventKind::HpSet {
        piece: 3,
        gesture: None,
        hp: Some(hp),
        fell,
    };
    let stays = |on, fell, up| EventKind::StaysUpSet {
        piece: 3,
        on,
        fell,
        up,
    };
    let (out, hit) = (hp(20, 20), hp(20, 5));
    assert!(fits(&w, set(out, true)) && !fits(&w, set(out, false)));
    assert!(fits(&w, set(hit, false)) && !fits(&w, set(hit, true)));
    let here = Some(p(420, 450));
    assert!(fits(&w, stays(true, false, None)));
    assert!(!fits(&w, stays(true, true, None)) && !fits(&w, stays(true, false, here)));
    assert!(!fits(&w, stays(false, false, None)));
    // caída e acordada, o ligar não a levanta
    let mut low = w.clone();
    go(&mut low, &m, &Intent::Down { piece: 3 });
    assert!(fits(&low, stays(true, false, None)) && !fits(&low, stays(true, false, here)));
    // o enxame desmaiado segue de pé: não há do que se levantar
    let mut many = w.clone();
    go(&mut many, &m, &hurt(5, 20));
    let up = Some(p(300, 800));
    let five = |up| EventKind::StaysUpSet {
        piece: 5,
        on: true,
        fell: false,
        up,
    };
    assert!(fits(&many, five(None)) && !fits(&many, five(up)));
    let place = |standing, hp| EventKind::Placed {
        piece: 9,
        body: Piece {
            standing,
            ..piece(700, 700, Owner::Master)
        },
        hp: Some(hp),
        climbing: None,
    };
    assert!(fits(&w, place(false, out)) && !fits(&w, place(true, out)));
    assert!(fits(&w, place(true, hit)));
    let standing = state(&w, 3);
    go(&mut w, &m, &hurt(3, 20));
    assert!(fits(&w, stays(true, false, here)) && fits(&w, stays(true, false, None)));
    assert!(!fits(&w, stays(true, true, here)));
    // a desmaiada não ganha ordem, nem ação, nem fica de pé por outro evento
    let order = Order::GoTo {
        dest: p(440, 700),
        speed: 100,
        jump: false,
    };
    let declare = centelha_grid::clock::ClockEvent::Declare {
        piece: 3,
        action: strike(),
    };
    for kind in [
        EventKind::Ordered { piece: 3, order },
        EventKind::Clock(declare),
        EventKind::Stood { piece: 3, to: None },
    ] {
        assert!(!fits(&w, kind.clone()), "{kind:?}");
    }
    // nem pelo estado inteiro
    let back = |f: &dyn Fn(&mut PieceState)| {
        let mut s = state(&w, 3);
        f(&mut s);
        EventKind::PieceBack {
            piece: 3,
            seq: 1,
            redo: false,
            state: Some(Box::new(s)),
            going: Vec::new(),
        }
    };
    assert!(fits(&w, back(&|s| s.vitals = Vitals::default())));
    assert!(!fits(&w, back(&|s| s.body = standing.body)));
    let walks = |s: &mut PieceState| {
        s.order = Some(Order::GoTo {
            dest: p(440, 700),
            speed: 100,
            jump: false,
        });
    };
    assert!(!fits(&w, back(&walks)));
    let mut busy = w.clone();
    go(&mut busy, &m, &stay(3, true));
    let action = strike();
    go(&mut busy, &m, &Intent::Declare { piece: 3, action });
    let time = state(&busy, 3).time;
    assert!(!fits(&w, back(&|s| s.time.clone_from(&time))));
}

/// À vista, o grupo recebe a queda, e nada do dano; longe dele, nada.
#[test]
fn what_the_party_gets() {
    let (m, mut w) = fight();
    let far = p(800, 300);
    go(&mut w, &m, &Intent::Reposition { piece: 3, to: far });
    let sent = w.lots.len();
    go(&mut w, &m, &walk(3, 800, 600));
    go(&mut w, &m, &hurt(3, 5));
    go(&mut w, &m, &hurt(3, 50));
    go(&mut w, &m, &stay(3, true));
    go(&mut w, &m, &stay(3, false));
    assert_eq!(w.lots.len(), sent);
    // à vista, o dano não aparece, e a queda sim
    let near = p(420, 450);
    go(&mut w, &m, &Intent::Reposition { piece: 3, to: near });
    go(&mut w, &m, &stay(3, true));
    go(&mut w, &m, &heal(3, 60));
    go(&mut w, &m, &stay(3, false));
    let sent = w.lots.len();
    go(&mut w, &m, &hurt(3, 19));
    assert_eq!(w.lots.len(), sent);
    go(&mut w, &m, &hurt(3, 1));
    assert_eq!(w.lots.len(), sent + 1);
    let lot = w.lots.last().cloned().unwrap_or_default();
    for word in [r#""de_pe":false"#, r#""desmaiada":true"#] {
        assert!(lot.contains(word), "{word}: {lot}");
    }
    for word in ["vida", "caiu", "nao_desmaia", "letal"] {
        assert!(!lot.contains(word), "{word}: {lot}");
    }
    // já no chão, o dano de novo não manda nada
    go(&mut w, &m, &hurt(3, 7));
    assert_eq!(w.lots.len(), sent + 1);
}

/// O JSON novo, letra por letra, e o que a leitura recusa.
#[test]
fn the_wire_keeps_it() {
    let text = r#"{"v":2,"tipo":"nao_desmaia","peca":3,"sim":true}"#;
    assert_eq!(wire::intent_to_json(&stay(3, true)).as_deref(), Ok(text));
    assert_eq!(wire::intent_from_json(text), Ok(stay(3, true)));
    let event = |kind: EventKind| Event {
        v: kind.version(),
        seq: 4,
        kind,
    };
    let stays = |on, fell, up| {
        event(EventKind::StaysUpSet {
            piece: 3,
            on,
            fell,
            up,
        })
    };
    let head = r#"{"v":2,"seq":4,"tipo":"nao_desmaia","peca":3,"sim":"#;
    for (e, tail) in [
        (stays(true, false, None), "true}"),
        (stays(true, false, Some(p(4, 5))), r#"true,"de_pe":[4,5]}"#),
        (stays(false, true, None), r#"false,"caiu":true}"#),
    ] {
        let text = format!("{head}{tail}");
        assert_eq!(wire::event_to_json(&e).as_ref(), Ok(&text));
        assert_eq!(wire::event_from_json(&text), Ok(e));
    }
    let fall = event(EventKind::HpSet {
        piece: 3,
        gesture: None,
        hp: Some(hp(9, 9)),
        fell: true,
    });
    let text = r#"{"v":2,"seq":4,"tipo":"vida","peca":3,"gesto":"ajustar","vida":{"maxima":9,"nao_letal":0,"letal":9,"agravado":0},"caiu":true}"#;
    assert_eq!(wire::event_to_json(&fall).as_deref(), Ok(text));
    assert_eq!(wire::event_from_json(text), Ok(fall));
    for text in [
        text.replace(r#""caiu":true"#, r#""caiu":false"#),
        format!(r#"{head}true,"caiu":false}}"#),
        format!(r#"{head}true,"de_pe":null}}"#),
    ] {
        assert!(wire::event_from_json(&text).is_err(), "{text}");
    }
}
