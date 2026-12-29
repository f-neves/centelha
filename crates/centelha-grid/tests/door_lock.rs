//! A tranca na mesa (28/12/2026): trancar, destrancar, tentar abrir a trancada e forçar a fechadura, na luta e fora dela, e o
//! que o grupo sabe disso.

mod table;

use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, KnownDoor, project};
use centelha_grid::board::wire;
use centelha_grid::board::{
    ApplyError, Board, Event, EventKind, Intent, Owner, Refusal, Role, TickMore, apply, undo,
    validate,
};
use centelha_grid::clock::Mode;
use centelha_grid::door::{Condition, DoorAction, DoorRefusal, DoorUse};
use centelha_grid::map::{DoorMake, DoorState, Map, OpeningKind};
use centelha_grid::tick::Order;
use centelha_grid::timing::TimingPhase;
use proptest::prelude::*;
use table::{Fight, MAP, World, arb_pick, bad, intent_of, mine, p, piece, sees_corner, worlds};

const DOOR: usize = 1;
const SECRET: usize = 2;
const CORNER: usize = 6;
const PLAYER: Role = Role::Player(7);

fn make(locked: bool, key: bool) -> DoorMake {
    DoorMake {
        locked,
        key,
        ..DoorMake::usual(OpeningKind::Door)
    }
}

fn adjust(wall: usize, make: DoorMake) -> Intent {
    Intent::AdjustDoor {
        wall,
        make,
        left: None,
        told: None,
    }
}

fn using(piece: u32, wall: usize, what: DoorUse) -> Intent {
    Intent::Order {
        piece,
        order: Order::Use {
            wall,
            what,
            path: Vec::new(),
            speed: 100,
        },
    }
}

fn act(piece: u32, wall: usize, action: DoorAction) -> Intent {
    Intent::Door {
        piece: Some(piece),
        wall,
        action,
    }
}

fn theirs(x: i32, y: i32) -> centelha_grid::board::Piece {
    piece(x, y, Owner::Master)
}

fn condition(b: &Board, map: &Map, wall: usize) -> Condition {
    let c = b.doors().condition(map, wall);
    c.unwrap_or_else(|| bad("porta"))
}

/// Trancada, e o grupo a tem por trancada.
fn lock(f: &Fight, wall: usize) -> (bool, bool) {
    let c = condition(&f.board, &f.map, wall);
    (c.make.locked, c.told)
}

fn more(events: &[Event]) -> TickMore {
    let found = events.iter().find_map(|e| match &e.kind {
        EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => Some(more),
        _ => None,
    });
    found.cloned().unwrap_or_else(|| bad("tick"))
}

fn known(f: &Fight, x: i32) -> KnownDoor {
    let v = f.view();
    let door = v.doors.into_iter().find(|d| d.ends.0.x() == x);
    door.unwrap_or_else(|| bad("porta na vista"))
}

fn round(f: &Fight) {
    let bytes = f.board.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let back = Board::read(&bytes, &f.map).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((&back, back.hash()), (&f.board, f.board.hash()));
}

fn travels(events: &[Event]) {
    for e in events {
        let text = wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
    }
}

fn why(f: &Fight, role: Role, it: &Intent) -> Option<Refusal> {
    validate(&f.board, &f.map, role, it).err()
}

/// A mesa sem ninguém na luta.
fn calm(pieces: &[(u32, centelha_grid::board::Piece)]) -> Fight {
    let map = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    let board = Board::new(&map, Mode::Pgr);
    let mut f = Fight { map, board };
    for &(piece, body) in pieces {
        f.go(&Intent::Place { piece, body });
    }
    f
}

fn both() -> [(u32, centelha_grid::board::Piece); 2] {
    [(1, mine(420, 450)), (4, theirs(580, 450))]
}

#[test]
fn locking_takes_two_ticks_and_needs_the_key() {
    let mut f = Fight::new(&both());
    let no_key = Some(Refusal::Door(DoorRefusal::NoKey));
    for what in [DoorUse::Lock, DoorUse::Unlock] {
        assert_eq!(why(&f, PLAYER, &using(1, DOOR, what)), no_key);
    }
    f.go(&adjust(DOOR, make(false, true)));
    assert!(known(&f, 500).key);
    f.go(&using(1, DOOR, DoorUse::Lock));
    let guard = |f: &Fight| f.board.clock().guard(1);
    let first = guard(&f);
    let events = f.go(&Intent::CloseTick);
    assert!(more(&events).locks.is_empty());
    assert_ne!(guard(&f), first);
    round(&f);
    let events = f.go(&Intent::CloseTick);
    assert_eq!(more(&events).locks, [(DOOR, true, true)]);
    travels(&events);
    assert!(f.free(1));
    assert!(known(&f, 500).locked);
    round(&f);
    // trancar de novo gasta o tempo e não muda nada; destrancar tira a marca
    f.go(&using(1, DOOR, DoorUse::Lock));
    f.go(&Intent::CloseTick);
    assert!(more(&f.go(&Intent::CloseTick)).locks.is_empty());
    f.go(&using(1, DOOR, DoorUse::Unlock));
    f.go(&Intent::CloseTick);
    assert_eq!(
        more(&f.go(&Intent::CloseTick)).locks,
        [(DOOR, false, false)]
    );
    assert!(!known(&f, 500).locked);
}

#[test]
fn an_open_or_broken_door_is_not_locked() {
    let mut f = Fight::new(&both());
    f.go(&adjust(DOOR, make(false, true)));
    f.go(&act_by_hand(DoorAction::Open));
    let uses = [DoorUse::Lock, DoorUse::Unlock, DoorUse::Force];
    for what in uses {
        let open = Some(Refusal::Door(DoorRefusal::LockNeedsShut));
        assert_eq!(why(&f, PLAYER, &using(1, DOOR, what)), open);
    }
    f.go(&Intent::AdjustDoor {
        wall: DOOR,
        make: make(false, true),
        left: Some(0),
        told: None,
    });
    for what in uses {
        let broken = Some(Refusal::Door(DoorRefusal::Broken));
        assert_eq!(why(&f, PLAYER, &using(1, DOOR, what)), broken);
    }
}

fn act_by_hand(action: DoorAction) -> Intent {
    Intent::Door {
        piece: None,
        wall: DOOR,
        action,
    }
}

/// No mesmo Tick, destrancar vem antes de abrir, e trancar, depois de fechar, seja qual for o número de cada peça.
#[test]
fn two_pieces_on_one_door_in_the_same_tick() {
    let state = |f: &Fight| (f.door(DOOR), lock(f, DOOR).0);
    for (a, b) in [(1, 4), (4, 1)] {
        // a trancada: um destranca e o outro abre
        let mut f = Fight::new(&both());
        f.go(&adjust(DOOR, make(true, true)));
        f.go(&using(a, DOOR, DoorUse::Unlock));
        f.go(&using(b, DOOR, DoorUse::Open));
        f.go(&Intent::CloseTick);
        travels(&f.go(&Intent::CloseTick));
        assert_eq!(state(&f), (Some(DoorState::Open), false));
        // a destrancada: um abre e o outro tranca. Aberta, não se tranca
        let mut f = Fight::new(&both());
        f.go(&adjust(DOOR, make(false, true)));
        f.go(&using(a, DOOR, DoorUse::Lock));
        f.go(&using(b, DOOR, DoorUse::Open));
        f.go(&Intent::CloseTick);
        f.go(&Intent::CloseTick);
        assert_eq!(state(&f), (Some(DoorState::Open), false));
        // um destranca e o outro tranca: fica trancada
        for locked in [true, false] {
            let mut f = Fight::new(&both());
            f.go(&adjust(DOOR, make(locked, true)));
            f.go(&using(a, DOOR, DoorUse::Unlock));
            f.go(&using(b, DOOR, DoorUse::Lock));
            f.go(&Intent::CloseTick);
            f.go(&Intent::CloseTick);
            assert_eq!(lock(&f, DOOR), (true, true));
        }
        // aberta no meio, um a fecha depressa no Tick em que o outro a tranca
        let mut f = Fight::new(&both());
        f.go(&adjust(DOOR, make(false, true)));
        f.go(&using(a, DOOR, DoorUse::Lock));
        f.go(&Intent::CloseTick);
        f.go(&act_by_hand(DoorAction::Open));
        f.go(&using(b, DOOR, DoorUse::Slam));
        let events = f.go(&Intent::CloseTick);
        travels(&events);
        assert_eq!(more(&events).locks, [(DOOR, true, true)]);
        assert_eq!(state(&f), (Some(DoorState::Closed), true));
        round(&f);
    }
}

#[test]
fn who_tries_a_locked_door_learns_it() {
    let mut f = Fight::new(&both());
    f.go(&adjust(DOOR, make(true, false)));
    // o NPC tenta, e o grupo, que o vê ali, não tem como saber
    f.go(&using(4, DOOR, DoorUse::Open));
    f.go(&Intent::CloseTick);
    f.go(&Intent::CloseTick);
    assert_eq!(lock(&f, DOOR), (true, false));
    for _ in 0..2 {
        // sabendo ou não, a tentativa gasta os 2 Ticks
        assert_eq!(why(&f, PLAYER, &using(1, DOOR, DoorUse::Open)), None);
        f.go(&using(1, DOOR, DoorUse::Open));
        f.go(&Intent::CloseTick);
        f.go(&Intent::CloseTick);
        assert_eq!(lock(&f, DOOR), (true, true));
        assert!(known(&f, 500).locked);
    }
}

#[test]
fn completing_does_the_same_as_the_ticks() {
    let mut f = Fight::new(&both());
    f.go(&adjust(DOOR, make(true, true)));
    f.go(&using(1, DOOR, DoorUse::Open));
    f.go(&Intent::Complete { piece: 1 });
    assert_eq!(lock(&f, DOOR), (true, true));
    f.go(&using(1, DOOR, DoorUse::Unlock));
    f.go(&Intent::Complete { piece: 1 });
    assert_eq!(lock(&f, DOOR), (false, false));
    f.go(&using(1, DOOR, DoorUse::Force));
    let events = f.go(&Intent::Complete { piece: 1 });
    assert_eq!(more(&events).forced, [(1, DOOR)]);
    travels(&events);
    assert!(f.free(1));
}

/// Fora da luta: a primeira tentativa vira evento, e a seguinte só recusa.
#[test]
fn out_of_the_fight_the_first_try_is_kept() {
    let mut f = calm(&both());
    f.go(&adjust(DOOR, make(true, false)));
    let locked = Some(Refusal::Door(DoorRefusal::Locked));
    // o NPC só ouve a recusa, e o grupo não fica sabendo
    let npc = act(4, DOOR, DoorAction::Open);
    assert_eq!(why(&f, Role::Master, &npc), locked);
    let open = act(1, DOOR, DoorAction::Open);
    let events = f.go(&open);
    travels(&events);
    assert!(matches!(
        events[..],
        [Event {
            kind: EventKind::Door {
                state: DoorState::Closed,
                told: Some(true),
                ..
            },
            ..
        }]
    ));
    assert_eq!(lock(&f, DOOR), (true, true));
    assert_eq!(f.door(DOOR), Some(DoorState::Closed));
    assert_eq!(why(&f, PLAYER, &open), locked);
    // com a chave, na hora
    f.go(&adjust(DOOR, make(true, true)));
    f.go(&act(1, DOOR, DoorAction::Unlock));
    assert_eq!(lock(&f, DOOR), (false, false));
    let again = Some(Refusal::Door(DoorRefusal::Unchanged));
    assert_eq!(why(&f, PLAYER, &act(1, DOOR, DoorAction::Unlock)), again);
    f.go(&act(1, DOOR, DoorAction::Lock));
    assert_eq!(lock(&f, DOOR), (true, true));
    let hand = act_by_hand(DoorAction::Lock);
    assert_eq!(why(&f, Role::Master, &hand), Some(Refusal::NeedsPiece));
}

/// O que se faz longe do grupo não muda o que ele sabe, e quem volta e tenta descobre.
#[test]
fn what_happens_far_away_keeps_the_old_news() {
    let mut f = calm(&[(1, mine(240, 55))]);
    f.go(&adjust(CORNER, make(true, true)));
    f.go(&act(1, CORNER, DoorAction::Open));
    assert_eq!(lock(&f, CORNER), (true, true));
    f.go(&Intent::Reposition {
        piece: 1,
        to: p(420, 450),
    });
    let before = f.view();
    f.go(&Intent::Place {
        piece: 4,
        body: theirs(150, 55),
    });
    f.go(&act(4, CORNER, DoorAction::Unlock));
    assert_eq!(lock(&f, CORNER), (false, true));
    let now = project(&f.board, &f.map, Audience::Players, Some(&before));
    assert_eq!(now, before);
    round(&f);
    f.go(&Intent::Remove { piece: 4 });
    f.go(&Intent::Reposition {
        piece: 1,
        to: p(240, 55),
    });
    assert!(known(&f, 200).locked);
    // a prévia não promete a recusa, porque a notícia pode ser velha
    let open = act(1, CORNER, DoorAction::Open);
    let v = f.view();
    let mut asked = open.clone();
    if let Intent::Door { wall, .. } = &mut asked {
        *wall = known(&f, 200).wall;
    }
    let (players, _) = f.board.doors().players_map(&f.map);
    assert!(preview(&v, &players, PLAYER, &asked).is_ok());
    f.go(&open);
    assert_eq!(f.door(CORNER), Some(DoorState::Open));
    assert_eq!(lock(&f, CORNER), (false, false));
}

/// Trancar à vista do grupo liga a marca; longe dele, não.
#[test]
fn the_group_knows_the_lock_it_saw() {
    for (at, sees) in [(p(420, 450), true), (p(100, 50), false)] {
        let mut f = calm(&[(1, mine(at.x(), at.y())), (4, theirs(580, 450))]);
        f.go(&adjust(DOOR, make(false, true)));
        f.go(&act(4, DOOR, DoorAction::Lock));
        assert_eq!(lock(&f, DOOR), (true, sees));
        let mut f = Fight::new(&[(1, mine(at.x(), at.y())), (4, theirs(580, 450))]);
        f.go(&adjust(DOOR, make(false, true)));
        f.go(&using(4, DOOR, DoorUse::Lock));
        f.go(&Intent::CloseTick);
        f.go(&Intent::CloseTick);
        assert_eq!(lock(&f, DOOR), (true, sees));
    }
}

/// A secreta que o grupo não conhece nunca fica marcada, e um evento que a marcasse não se aplica.
#[test]
fn a_secret_never_tells() {
    let mut f = Fight::new(&[(1, mine(420, 550)), (4, theirs(580, 550))]);
    f.go(&adjust(SECRET, make(false, true)));
    f.go(&using(4, SECRET, DoorUse::Lock));
    f.go(&Intent::CloseTick);
    f.go(&Intent::CloseTick);
    assert_eq!(lock(&f, SECRET), (true, false));
    f.go(&using(4, SECRET, DoorUse::Open));
    f.go(&Intent::CloseTick);
    f.go(&Intent::CloseTick);
    assert_eq!(lock(&f, SECRET), (true, false));
    let marked = Intent::AdjustDoor {
        wall: SECRET,
        make: make(true, true),
        left: None,
        told: Some(true),
    };
    assert!(why(&f, Role::Master, &marked).is_some());
    let kind = EventKind::Door {
        wall: SECRET,
        state: DoorState::Closed,
        revealed: false,
        told: Some(true),
    };
    let e = Event {
        v: kind.version(),
        seq: f.board.seq() + 1,
        kind,
    };
    let mut b = f.board.clone();
    assert_eq!(apply(&mut b, &f.map, &e), Err(ApplyError::Mismatch));
    assert_eq!(b, f.board);
    // nem um arquivo
    let mut c = Fight::new(&[(1, mine(420, 550))]);
    c.go(&adjust(SECRET, make(true, false)));
    let mut bytes = c.board.encode().unwrap_or_default();
    let at = bytes.len() - 2;
    assert_eq!(bytes[at], 1);
    bytes[at] = 17;
    assert!(Board::read(&bytes, &c.map).is_err());
}

/// O Mestre diz o que o grupo sabe.
#[test]
fn the_master_says_what_the_group_knows() {
    let mut f = calm(&both());
    let say = |locked, told| Intent::AdjustDoor {
        wall: DOOR,
        make: make(locked, false),
        left: None,
        told: Some(told),
    };
    travels(&f.go(&say(true, true)));
    assert!(known(&f, 500).locked);
    travels(&f.go(&say(true, false)));
    assert_eq!(lock(&f, DOOR), (true, false));
    assert!(!known(&f, 500).locked);
}

#[test]
fn forcing_takes_ten_ticks_of_windup() {
    for mode in [Mode::Pgr, Mode::Simplified] {
        let mut f = Fight::on(MAP, mode, &both());
        f.go(&adjust(DOOR, make(true, false)));
        f.go(&using(1, DOOR, DoorUse::Force));
        for tick in 1..=10 {
            assert_eq!(f.board.clock().phase(1), Some(TimingPhase::Windup));
            assert_eq!(f.board.clock().guard(1), Some(-4), "{tick}");
            round(&f);
            let events = f.go(&Intent::CloseTick);
            travels(&events);
            let ended: &[(u32, usize)] = if tick == 10 { &[(1, DOOR)] } else { &[] };
            assert_eq!(more(&events).forced, ended, "{tick}");
            assert!(more(&events).locks.is_empty());
        }
        assert!(f.free(1));
        // quem diz se cedeu é o Mestre
        assert_eq!(lock(&f, DOOR), (true, false));
    }
}

#[test]
fn whoever_stops_forcing_is_free_at_once_and_ends_nothing() {
    let start = |ticks| {
        let mut f = Fight::new(&both());
        f.go(&adjust(DOOR, make(true, false)));
        f.go(&using(1, DOOR, DoorUse::Force));
        for _ in 1..ticks {
            f.go(&Intent::CloseTick);
        }
        f
    };
    for ticks in [1, 5, 10] {
        // por vontade própria
        let mut f = start(ticks);
        f.go(&Intent::GiveUp { piece: 1 });
        assert!(f.free(1));
        assert!(more(&f.go(&Intent::CloseTick)).forced.is_empty());
        // pelo golpe, pela queda, pela porta aberta e por sair de perto
        let cuts = [
            Intent::Dropped { piece: 1 },
            Intent::Fall { piece: 1, rest: 2 },
            act_by_hand(DoorAction::Open),
            Intent::Reposition {
                piece: 1,
                to: p(300, 450),
            },
        ];
        for cut in cuts {
            let mut f = start(ticks);
            f.go(&cut);
            assert!(more(&f.go(&Intent::CloseTick)).forced.is_empty(), "{cut:?}");
        }
    }
    // o Tick que diz que ela acabou antes da hora não se aplica
    let f = start(4);
    let mut events = f.ask(&Intent::CloseTick).unwrap_or_default();
    if let EventKind::TickClosed { more, .. } = &mut events[0].kind {
        more.forced = vec![(1, DOOR)];
    }
    let mut b = f.board.clone();
    let got = apply(&mut b, &f.map, &events[0]);
    assert_eq!(got, Err(ApplyError::Mismatch));
    // nem o que tranca sem ninguém trancar
    let mut events = f.ask(&Intent::CloseTick).unwrap_or_default();
    if let EventKind::TickClosed { more, .. } = &mut events[0].kind {
        more.locks = vec![(DOOR, false, false)];
    }
    assert!(apply(&mut b, &f.map, &events[0]).is_err());
}

/// De fora do alcance, nada diz se há chave: a mesma vista, as mesmas respostas e a mesma prévia.
#[test]
fn the_key_shows_only_at_hand() {
    for at in [p(420, 450), p(380, 450), p(300, 450)] {
        let near = at.x() == 420;
        for fights in [true, false] {
            let world = |key| {
                let pieces = [(1, mine(at.x(), at.y())), (4, theirs(580, 450))];
                let mut f = if fights {
                    Fight::new(&pieces)
                } else {
                    calm(&pieces)
                };
                if key {
                    f.go(&adjust(DOOR, make(false, true)));
                }
                f
            };
            let (with, without) = (world(true), world(false));
            assert_eq!(with.view() == without.view(), !near, "{at:?}");
            for what in [DoorUse::Lock, DoorUse::Unlock, DoorUse::Force] {
                let ask = using(1, DOOR, what);
                let kinds = |f: &Fight| {
                    validate(&f.board, &f.map, PLAYER, &ask)
                        .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>())
                };
                let same = !near || !fights || what == DoorUse::Force;
                assert_eq!(kinds(&with) == kinds(&without), same, "{at:?} {what:?}");
                // a prévia diz o que o servidor diz
                for f in [&with, &without] {
                    let (players, _) = f.board.doors().players_map(&f.map);
                    assert_eq!(preview(&f.view(), &players, PLAYER, &ask), kinds(f));
                }
            }
            for action in [DoorAction::Lock, DoorAction::Unlock] {
                let ask = act(1, DOOR, action);
                let said = (why(&with, PLAYER, &ask), why(&without, PLAYER, &ask));
                if near {
                    assert_eq!(said.1, Some(Refusal::Door(DoorRefusal::NoKey)));
                } else {
                    assert_eq!(said, (Some(Refusal::Reach), Some(Refusal::Reach)));
                }
            }
        }
    }
}

/// A chave que o NPC alcança do outro lado não aparece ao grupo.
#[test]
fn the_key_at_the_hand_of_a_stranger_stays_out() {
    let mut f = Fight::new(&[(1, mine(300, 450)), (4, theirs(580, 450))]);
    f.go(&adjust(DOOR, make(false, true)));
    assert!(!known(&f, 500).key);
    f.go(&Intent::Ally {
        piece: 4,
        shows_intents: true,
    });
    assert!(known(&f, 500).key);
}

/// A porta trancada e a destrancada são o mesmo mundo para o jogador até o Tick da Ação: a vista, a resposta, a prévia, os
/// lotes e o número de cada evento.
#[test]
fn locked_or_not_is_the_same_until_the_action() {
    let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    let (mut a, _) = worlds(&m);
    let close = Intent::CloseTick;
    let shift = Intent::Reposition {
        piece: 1,
        to: p(420, 450),
    };
    assert!(a.act(&m, Role::Master, &shift, false));
    // os dois mundos com o mesmo número de eventos: um ajuste cada
    let key = make(false, true);
    let mut b = a.clone();
    assert!(a.act(&m, Role::Master, &adjust(DOOR, key), false));
    assert!(b.act(&m, Role::Master, &adjust(DOOR, make(true, true)), false));
    let same = |a: &World, b: &World| {
        assert_eq!(a.view, b.view);
        assert_eq!(a.lots, b.lots);
        assert_eq!(a.board.seq(), b.board.seq());
    };
    same(&a, &b);
    for _ in 0..6 {
        a.act(&m, Role::Master, &close, false);
        b.act(&m, Role::Master, &close, false);
    }
    same(&a, &b);
    for what in [
        DoorUse::Open,
        DoorUse::Lock,
        DoorUse::Unlock,
        DoorUse::Force,
    ] {
        let (mut a, mut b) = (a.clone(), b.clone());
        let ask = using(1, DOOR, what);
        let said = |w: &World| validate(&w.board, &m, PLAYER, &ask);
        assert_eq!(said(&a), said(&b));
        assert!(said(&a).is_ok(), "{what:?}");
        let quiet = if what == DoorUse::Force { 10 } else { 1 };
        assert!(a.act(&m, PLAYER, &ask, false) && b.act(&m, PLAYER, &ask, false));
        same(&a, &b);
        for _ in 0..quiet {
            assert!(a.act(&m, Role::Master, &close, false));
            assert!(b.act(&m, Role::Master, &close, false));
            same(&a, &b);
        }
        a.act(&m, Role::Master, &close, false);
        b.act(&m, Role::Master, &close, false);
        assert_eq!(a.board.seq(), b.board.seq());
        // só quem tentou abrir descobriu
        assert_eq!(a.view != b.view, what == DoorUse::Open, "{what:?}");
    }
}

#[test]
fn undoing_gives_back_the_lock_and_what_was_known() {
    let mut f = calm(&both());
    f.go(&adjust(DOOR, make(true, false)));
    let base = f.board.clone();
    let log = f.go(&act(1, DOOR, DoorAction::Open));
    let last = f.board.seq();
    let (_, back) = undo(&base, &f.map, Role::Master, &log, last, None)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(back.doors(), base.doors());
}

proptest! {
    /// Trancar, destrancar, tentar e forçar onde o grupo não vê, por peças que ele não vê, não lhe diz nada.
    #[test]
    fn locks_out_of_sight_never_show(
        picks in proptest::collection::vec((arb_pick(), 0..6_u8), 1..14),
        locked in any::<bool>(),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (mut a, _) = worlds(&m);
        let mut b = a.clone();
        let there = Intent::PlaceHidden { piece: 14, body: theirs(150, 55) };
        prop_assert!(b.act(&m, Role::Master, &there, true));
        let rolls = vec![(14, 12, 2)];
        let enter = Intent::Initiative { rolls };
        prop_assert!(b.act(&m, Role::Master, &enter, true));
        prop_assert!(b.act(&m, Role::Master, &adjust(CORNER, make(locked, true)), true));
        prop_assert!(b.lots.is_empty(), "{:?}", b.lots);
        for (pick, extra) in &picks {
            // a 14 mexe na tranca do canto enquanto nenhuma peça do grupo chega lá
            let far = !sees_corner(&b.board, &m, &[1, 2, 3, 4]);
            if far {
                let to = Intent::Reposition { piece: 14, to: p(150, 55) };
                b.act(&m, Role::Master, &to, true);
                let what = [DoorUse::Lock, DoorUse::Unlock, DoorUse::Force];
                if let Some(&what) = what.get(usize::from(*extra)) {
                    b.act(&m, Role::Master, &using(14, CORNER, what), true);
                }
                prop_assert_eq!(&a.lots, &b.lots);
            }
            let it = intent_of(&a.board, &[1, 2, 3, 4], pick);
            // a porta do canto só é a mesma nos dois mundos se ninguém mais a usa
            let corner = matches!(
                it,
                Intent::Door { wall: CORNER, .. } | Intent::Order { order: Order::Use { wall: CORNER, .. }, .. }
            );
            let enters = |w: &World| sees_corner(&w.board, &m, &[1, 2, 3, 4]);
            if corner {
                continue;
            }
            let (mut a2, mut b2) = (a.clone(), b.clone());
            let did = (a2.act(&m, Role::Master, &it, false), b2.act(&m, Role::Master, &it, false));
            if enters(&a2) || enters(&b2) {
                continue;
            }
            // o lugar da 14 só o Mestre ouve que está tomado
            if did.0 != did.1 {
                continue;
            }
            prop_assert_eq!(&a2.view, &b2.view);
            prop_assert_eq!(&a2.lots, &b2.lots);
            (a, b) = (a2, b2);
        }
    }
}

/// A porta `wall` como o Mestre a deixa: a tranca, e se o grupo a tem por trancada. A chave está nela.
fn says(wall: usize, locked: bool, told: bool) -> Intent {
    Intent::AdjustDoor {
        wall,
        make: make(locked, true),
        left: None,
        told: Some(told),
    }
}

/// Fora da luta, o que um NPC faz longe do grupo não apaga nem liga a marca, e à vista dele só conta o que muda.
#[test]
fn out_of_the_fight_only_what_was_seen_counts() {
    for (at, sees) in [(p(420, 450), true), (p(100, 50), false)] {
        let start = |locked, told| {
            let mut f = calm(&[(1, mine(at.x(), at.y())), (4, theirs(580, 450))]);
            f.go(&says(DOOR, locked, told));
            f
        };
        // a notícia velha, e um NPC que a abre
        let mut f = start(false, true);
        f.go(&act(4, DOOR, DoorAction::Open));
        assert_eq!(lock(&f, DOOR), (false, !sees));
        // a aberta não se tranca
        let open = Some(Refusal::Door(DoorRefusal::LockNeedsShut));
        for action in [DoorAction::Lock, DoorAction::Unlock] {
            assert_eq!(why(&f, Role::Master, &act(4, DOOR, action)), open);
        }
        // trancar a que já está trancada não conta nada a ninguém
        let f = start(true, false);
        let same = Some(Refusal::Door(DoorRefusal::Unchanged));
        assert_eq!(why(&f, Role::Master, &act(4, DOOR, DoorAction::Lock)), same);
        // o Mestre a quebra
        let mut f = start(true, true);
        f.go(&Intent::AdjustDoor {
            wall: DOOR,
            make: make(false, true),
            left: Some(0),
            told: None,
        });
        assert_eq!(lock(&f, DOOR), (false, !sees));
    }
    // a secreta trancada à vista dele segue sem marca
    let mut f = calm(&[(1, mine(420, 550)), (4, theirs(580, 550))]);
    f.go(&adjust(SECRET, make(false, true)));
    f.go(&act(4, SECRET, DoorAction::Lock));
    assert_eq!(lock(&f, SECRET), (true, false));
}

/// O mesmo no Tick: trancar a trancada não conta, e a que se fecha à vista deixa de ser trancada para ele.
#[test]
fn in_the_tick_only_what_was_seen_counts() {
    for (at, sees) in [(p(420, 450), true), (p(100, 50), false)] {
        let mut f = Fight::new(&[(1, mine(at.x(), at.y())), (4, theirs(580, 450))]);
        f.go(&says(DOOR, true, false));
        f.go(&using(4, DOOR, DoorUse::Lock));
        f.go(&Intent::CloseTick);
        assert!(more(&f.go(&Intent::CloseTick)).locks.is_empty());
        f.go(&act_by_hand(DoorAction::Open));
        f.go(&says(DOOR, false, true));
        f.go(&using(4, DOOR, DoorUse::Slam));
        f.go(&Intent::CloseTick);
        assert_eq!(f.door(DOOR), Some(DoorState::Closed));
        assert_eq!(lock(&f, DOOR), (false, !sees));
    }
}

/// A aberta que ele vê nunca aparece trancada, mesmo com a notícia velha.
#[test]
fn an_open_door_never_shows_as_locked() {
    let mut f = calm(&both());
    f.go(&act_by_hand(DoorAction::Open));
    f.go(&says(DOOR, false, true));
    assert!(!known(&f, 500).locked);
}

/// O aliado escondido que tenta não conta ao grupo, e o que está à vista, sim.
#[test]
fn the_hidden_ally_tells_nothing() {
    for hides in [true, false] {
        let mut f = Fight::new(&both());
        f.go(&says(DOOR, true, false));
        f.go(&Intent::Ally {
            piece: 4,
            shows_intents: true,
        });
        if hides {
            f.go(&Intent::Hide {
                piece: 4,
                mark: false,
            });
        }
        f.go(&using(4, DOOR, DoorUse::Open));
        f.go(&Intent::CloseTick);
        f.go(&Intent::CloseTick);
        assert_eq!(lock(&f, DOOR), (true, !hides));
    }
}

/// Quem acaba de forçar no Tick em que outro abre a porta não tem o que forçar.
#[test]
fn a_door_opened_in_the_last_tick_was_not_forced() {
    let mut f = Fight::new(&both());
    f.go(&using(1, DOOR, DoorUse::Force));
    for _ in 1..9 {
        f.go(&Intent::CloseTick);
    }
    f.go(&using(4, DOOR, DoorUse::Open));
    f.go(&Intent::CloseTick);
    let events = f.go(&Intent::CloseTick);
    assert_eq!(f.door(DOOR), Some(DoorState::Open));
    assert!(more(&events).forced.is_empty());
}

/// Quem cai no último Tick de forçar não chega ao fim: a tentativa dela se perde inteira, e a de outra na mesma porta segue de
/// onde estava.
#[test]
fn whoever_falls_in_the_last_tick_loses_only_its_own_try() {
    let mut f = Fight::new(&[
        (1, mine(420, 450)),
        (2, mine(420, 510)),
        (4, theirs(580, 450)),
    ]);
    let time = |f: &Fight, id| f.board.clock().piece(id).cloned();
    f.go(&using(1, DOOR, DoorUse::Force));
    f.go(&Intent::CloseTick);
    f.go(&using(2, DOOR, DoorUse::Force));
    for _ in 2..10 {
        f.go(&Intent::CloseTick);
    }
    // sem a queda, este Tick é o do fim dela
    let whole = f.ask(&Intent::CloseTick).unwrap_or_default();
    assert_eq!(more(&whole).forced, vec![(1, DOOR)]);
    let other = time(&f, 2);
    f.go(&Intent::Fall { piece: 1, rest: 2 });
    assert_eq!(time(&f, 2), other);
    assert!(more(&f.go(&Intent::CloseTick)).forced.is_empty());
    assert_eq!(more(&f.go(&Intent::CloseTick)).forced, vec![(2, DOOR)]);
    // de pé outra vez, ela começa do primeiro Tick
    assert!(f.free(1));
    f.go(&using(1, DOOR, DoorUse::Force));
    for tick in 1..=10 {
        let ended: &[(u32, usize)] = if tick == 10 { &[(1, DOOR)] } else { &[] };
        assert_eq!(more(&f.go(&Intent::CloseTick)).forced, ended, "{tick}");
    }
}

/// O `tick` com uma tranca ou uma tentativa que o estado não explica não se aplica.
#[test]
fn the_lock_in_the_event_has_to_fit() {
    let refused = |f: &Fight, change: &dyn Fn(&mut TickMore)| {
        let mut events = f.ask(&Intent::CloseTick).unwrap_or_default();
        assert!(apply(&mut f.board.clone(), &f.map, &events[0]).is_ok());
        if let EventKind::TickClosed { more, .. } = &mut events[0].kind {
            change(more);
        }
        let got = apply(&mut f.board.clone(), &f.map, &events[0]);
        assert_eq!(got, Err(ApplyError::Mismatch));
    };
    // ninguém à porta
    let mut f = Fight::new(&both());
    f.go(&says(DOOR, true, false));
    refused(&f, &|m| m.locks = vec![(DOOR, true, true)]);
    // quem está à porta a abre, e não a tranca
    f.go(&says(DOOR, false, false));
    f.go(&using(1, DOOR, DoorUse::Open));
    f.go(&Intent::CloseTick);
    refused(&f, &|m| {
        m.doors.clear();
        m.locks = vec![(DOOR, true, true)];
    });
    // quem a trancava ficou sem a chave
    let mut f = Fight::new(&both());
    f.go(&says(DOOR, false, false));
    f.go(&using(1, DOOR, DoorUse::Lock));
    f.go(&Intent::CloseTick);
    f.go(&adjust(DOOR, make(false, false)));
    refused(&f, &|m| m.locks = vec![(DOOR, true, true)]);
    // a aberta não se força
    let mut f = Fight::new(&both());
    f.go(&using(1, DOOR, DoorUse::Force));
    for _ in 1..10 {
        f.go(&Intent::CloseTick);
    }
    f.go(&act_by_hand(DoorAction::Open));
    refused(&f, &|m| m.forced = vec![(1, DOOR)]);
    // nem um evento marca a secreta
    let mut f = Fight::new(&both());
    let mut events = f.go(&adjust(SECRET, make(true, true)));
    if let EventKind::DoorAdjusted { now, .. } = &mut events[0].kind {
        now.told = true;
    }
    let mut b = Fight::new(&both()).board;
    assert_eq!(apply(&mut b, &f.map, &events[0]), Err(ApplyError::Mismatch));
}
