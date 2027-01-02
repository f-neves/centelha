//! Desfazer e refazer uma peça só: ela volta inteira a como estava, com o tempo que faltava, e o resto da mesa fica. O que o
//! jogador recebe é só a diferença da vista.

use centelha_grid::Dir;
use centelha_grid::board::view::{Audience, seen};
use centelha_grid::board::{
    ApplyError, Board, DoorBlow, Event, EventKind, Going, Intent, MAX_PIECES, Owner,
    PIECE_LOG_BYTES_MAX, Piece, PieceState, Refusal, Role, apply, history, redo_piece, replay,
    restore, undo, undo_piece, validate, wire,
};
use centelha_grid::clock::{Action, ActionKind, Mode};
use centelha_grid::door::{DoorAction, DoorRefusal, DoorUse, Weapon};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::timing::{Timing, TimingPhase};
use proptest::prelude::*;
use serde_json::Value;

mod table;
use table::*;

/// Uma mesa com o histórico inteiro, do combate novo.
#[derive(Clone)]
struct Story {
    map: Map,
    base: Board,
    log: Vec<Event>,
    board: Board,
}

impl Story {
    fn on(mode: Mode, pieces: &[(u32, Piece)]) -> Self {
        let map = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let base = Board::new(&map, mode);
        let board = base.clone();
        let log = Vec::new();
        let mut s = Self {
            map,
            base,
            log,
            board,
        };
        for &(piece, body) in pieces {
            s.go(&Intent::Place { piece, body });
        }
        s
    }

    /// Todas na luta e livres.
    fn new(pieces: &[(u32, Piece)]) -> Self {
        let mut s = Self::on(Mode::Pgr, pieces);
        s.enter(pieces.iter().map(|x| x.0));
        s
    }

    fn enter(&mut self, ids: impl Iterator<Item = u32>) {
        let rolls = ids.map(|id| (id, 12, 1)).collect();
        self.go(&Intent::Initiative { rolls });
    }

    /// O que a intenção dá, com o estado de depois.
    fn ask(&self, it: &Intent) -> Result<(Vec<Event>, Board), Refusal> {
        let (base, map, log, me) = (&self.base, &self.map, &self.log[..], Role::Master);
        match it {
            Intent::Undo { seq, until } => undo(base, map, me, log, *seq, *until),
            Intent::Restore { seq } => restore(base, map, me, log, *seq),
            Intent::UndoPiece { piece } => undo_piece(base, map, me, log, *piece),
            Intent::RedoPiece { piece } => redo_piece(base, map, me, log, *piece),
            _ => {
                let events = validate(&self.board, map, me, it)?;
                let mut board = self.board.clone();
                for e in &events {
                    apply(&mut board, map, e).unwrap_or_else(|why| bad(&format!("{why}: {e:?}")));
                }
                Ok((events, board))
            }
        }
    }

    fn go(&mut self, it: &Intent) -> Vec<Event> {
        let (events, board) = self
            .ask(it)
            .unwrap_or_else(|why| bad(&format!("{it:?}: {why}")));
        self.log.extend(events.iter().cloned());
        self.board = board;
        events
    }

    fn order(&mut self, piece: u32, order: Order) {
        self.go(&Intent::Order { piece, order });
    }

    fn close(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.go(&Intent::CloseTick);
        }
    }

    /// Desfaz só na peça, e devolve o evento.
    fn back(&mut self, piece: u32) -> EventKind {
        self.one(&Intent::UndoPiece { piece })
    }

    fn forth(&mut self, piece: u32) -> EventKind {
        self.one(&Intent::RedoPiece { piece })
    }

    fn one(&mut self, it: &Intent) -> EventKind {
        let mut events = self.go(it);
        assert_eq!(events.len(), 1);
        // o histórico inteiro dá o mesmo estado
        let again = replay(&self.base, &self.map, &self.log);
        let hash = again.map(|b| wire::hash_text(&b));
        assert_eq!(hash, Ok(wire::hash_text(&self.board)));
        events.remove(0).kind
    }

    fn of(&self, id: u32) -> Option<PieceState> {
        PieceState::of(&self.board, id)
    }

    fn sees(&self, id: u32) -> bool {
        seen(&self.board, &self.map, Audience::Players).contains(&id)
    }
}

/// O estado como vai no evento, para ler e mexer nos Ticks dele.
fn json_of(state: Option<&PieceState>) -> Value {
    let kind = EventKind::PieceBack {
        piece: 1,
        seq: 1,
        redo: false,
        state: state.cloned().map(Box::new),
        going: Vec::new(),
    };
    let text = wire::event_to_json(&Event { v: 1, seq: 1, kind });
    let text = text.unwrap_or_else(|e| bad(&format!("{e}")));
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| bad(&format!("{e}")));
    v.get("estado").cloned().unwrap_or(Value::Null)
}

/// O mesmo estado `ticks` Ticks depois, com o que faltava, e sem a ordem cujo alvo não está mais em `board`.
fn later(state: Option<&PieceState>, ticks: u32, board: &Board) -> Value {
    let mut v = json_of(state);
    let on = |n: &mut Value| {
        if let Some(t) = n.as_u64() {
            *n = Value::from(t + u64::from(ticks));
        }
    };
    if let Some(time) = v.get_mut("tempo") {
        on(&mut time["desistiu"]);
        on(&mut time["queda_ate"]);
        if !time["entrada"].is_null() {
            on(&mut time["entrada"]["tick"]);
        }
        if !time["acao"].is_null() {
            on(&mut time["acao"]["declarada"]);
        }
    }
    let target = v["ordem"]["alvo"].as_u64();
    let gone = target.is_some_and(|t| !board.pieces().contains(u32::try_from(t).unwrap_or(0)));
    if let Some(o) = v.as_object_mut().filter(|_| gone) {
        o.shift_remove("ordem");
    }
    v
}

fn seq_of(kind: &EventKind) -> u64 {
    match kind {
        EventKind::PieceBack { seq, .. } => *seq,
        _ => bad("não é a peça que volta"),
    }
}

/// O que estava antes, volta; as outras peças ficam onde estão; e o refazer traz de novo.
#[test]
fn one_piece_goes_back_and_the_others_stay() {
    let mut s = Story::new(&[(1, mine(300, 450)), (2, mine(300, 700)), (3, foe(700, 450))]);
    let start = s.of(1);
    s.order(1, go_to(300, 300));
    s.order(2, go_to(300, 900));
    let ordered = s.of(1);
    s.close(1);
    let (walked, two, three) = (s.of(1), s.of(2), s.of(3));
    let tick = s.log.last().map(|e| e.seq);
    assert_eq!(Some(seq_of(&s.back(1))), tick);
    // a ordem volta por fazer; o Tick não
    let back = s.of(1);
    assert_eq!(json_of(back.as_ref()), later(ordered.as_ref(), 1, &s.board));
    assert_eq!(
        (s.of(2), s.of(3), s.board.clock().tick()),
        (two.clone(), three, 2)
    );
    s.back(1);
    assert_eq!(
        json_of(s.of(1).as_ref()),
        later(start.as_ref(), 1, &s.board)
    );
    s.forth(1);
    assert_eq!(s.of(1), back);
    s.forth(1);
    assert_eq!((s.of(1), s.of(2)), (walked, two));
    assert_eq!(
        s.ask(&Intent::RedoPiece { piece: 1 }),
        Err(Refusal::NothingToRedo)
    );
}

/// O refazer da peça sobrevive aos Ticks em que só as outras andam, e não ao que mexe nela.
#[test]
fn the_redo_waits_until_something_touches_the_piece() {
    let mut s = Story::new(&[(1, mine(300, 450)), (2, mine(300, 700))]);
    let to = p(200, 500);
    s.go(&Intent::Reposition { piece: 1, to });
    s.back(1);
    s.order(2, go_to(300, 900));
    s.close(2);
    let mut touched = s.clone();
    s.forth(1);
    assert_eq!(s.of(1).map(|q| q.body.pos), Some(to));
    touched.order(1, go_to(300, 300));
    assert_eq!(
        touched.ask(&Intent::RedoPiece { piece: 1 }),
        Err(Refusal::NothingToRedo)
    );
}

/// O tempo volta com o que faltava: os golpes por dar da Rajada, a dívida, a queda e a desistência, com a mesa no mesmo Tick
/// ou três Ticks depois.
#[test]
fn the_time_comes_back_with_what_was_left() {
    let volley = |windup, blows, recovery| Intent::Declare {
        piece: 1,
        action: action(windup, blows, recovery, strike().kind),
    };
    let cases: Vec<(Vec<Intent>, u32)> = vec![
        (vec![volley(1, 3, 2)], 2),
        (
            vec![volley(2, 1, 1), Intent::Delay { piece: 1, ticks: 2 }],
            1,
        ),
        (
            vec![
                volley(1, 1, 3),
                Intent::CloseTick,
                Intent::CloseTick,
                Intent::OffBeat { piece: 1, ticks: 2 },
            ],
            0,
        ),
        (vec![Intent::Fall { piece: 1, rest: 4 }], 1),
        (vec![volley(3, 1, 1), Intent::GiveUp { piece: 1 }], 0),
    ];
    for (gestures, ticks) in cases {
        for passed in [0, 3] {
            let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(700, 450))]);
            for it in &gestures {
                s.go(it);
            }
            s.close(ticks);
            let (then, phase) = (s.of(1), s.board.clock().phase(1));
            let guard = s.board.clock().guard(1);
            // a mudança que se desfaz é a retirada, que não deixa o tempo dela andar
            s.go(&Intent::Remove { piece: 1 });
            s.close(passed);
            s.back(1);
            assert_eq!(
                json_of(s.of(1).as_ref()),
                later(then.as_ref(), passed, &s.board)
            );
            assert_eq!(s.board.clock().phase(1), phase, "{gestures:?}");
            assert_eq!(s.board.clock().guard(1), guard);
            // e daí para a frente, o mesmo que sem a retirada
            let mut plain = Story::new(&[(1, mine(300, 450)), (3, foe(700, 450))]);
            for it in &gestures {
                plain.go(it);
            }
            plain.close(ticks);
            for _ in 0..8 {
                s.close(1);
                plain.close(1);
                assert_eq!(s.board.clock().phase(1), plain.board.clock().phase(1));
                assert_eq!(s.board.clock().debt(1), plain.board.clock().debt(1));
            }
        }
    }
}

/// Fora do relógio, ela volta fora do relógio, também se a luta começou depois.
#[test]
fn out_of_the_clock_it_comes_back_out_of_it() {
    let mut s = Story::on(Mode::Pgr, &[(1, mine(300, 450)), (3, foe(700, 450))]);
    let route = vec![p(300, 450), p(300, 300)];
    let expect = p(300, 450);
    s.go(&Intent::Move {
        piece: 1,
        route,
        expect,
    });
    s.enter([1, 3].into_iter());
    s.close(2);
    assert!(s.of(1).is_some_and(|q| q.time.is_some()));
    s.back(1);
    let q = s.of(1).unwrap_or_else(|| bad("saiu"));
    assert_eq!((q.time, q.body.pos), (None, p(300, 300)));
    s.back(1);
    assert_eq!(s.of(1).map(|q| q.body.pos), Some(expect));
}

/// Completar e reposicionar são uma mudança só cada um, também quando a peça perde de vista o alvo que perseguia.
#[test]
fn completing_and_repositioning_are_one_change_each() {
    let start = || Story::new(&[(1, mine(300, 450)), (3, foe(300, 250)), (4, foe(420, 800))]);
    let mut s = start();
    s.order(1, along(&[(300, 700), (400, 700)]));
    let before = s.of(1);
    let n = s.log.len();
    let events = s.go(&Intent::Complete { piece: 1 });
    // com o esbarrão na 4, que o grupo vê: nenhum. Só o completar
    assert_eq!(seq_of(&s.back(1)), events[0].seq, "{n}");
    assert_eq!(s.of(1), before);
    s.forth(1);
    assert_eq!(
        s.of(1).map(|q| (q.body.pos, q.order)),
        Some((p(400, 700), None))
    );

    // atrás do canto, a 1 não vê a 3
    let mut s = start();
    s.order(1, follow(3));
    let before = s.of(1);
    let events = s.go(&Intent::Reposition {
        piece: 1,
        to: p(100, 50),
    });
    assert!(matches!(
        events.last().map(|e| &e.kind),
        Some(EventKind::Ordered { piece: 1, .. })
    ));
    assert_eq!(seq_of(&s.back(1)), events[0].seq);
    assert_eq!(s.of(1), before);
    // refazer volta os dois
    s.forth(1);
    let order = s.of(1).and_then(|q| q.order);
    assert!(matches!(order, Some(Order::GoTo { dest, .. }) if dest == p(300, 250)));
    // a ordem dada à mão depois é outra mudança
    let mut s = start();
    let to = p(200, 450);
    s.go(&Intent::Reposition { piece: 1, to });
    s.order(1, go_to(250, 450));
    s.back(1);
    assert_eq!(s.of(1).map(|q| (q.body.pos, q.order)), Some((to, None)));
}

/// A ordem que o Mestre dá logo depois de outro gesto, igual à ida à marca, é outra mudança: depois de virar a peça, também
/// se ela seguia quem o grupo não vê, e depois de reposicioná-la com o alvo ainda à vista.
#[test]
fn the_order_equal_to_the_mark_is_its_own_change() {
    let turn = Intent::Face {
        piece: 1,
        facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
    };
    let near = Intent::Reposition {
        piece: 1,
        to: p(320, 450),
    };
    for (first, hidden) in [(&turn, false), (&turn, true), (&near, false)] {
        let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(300, 250))]);
        if hidden {
            s.go(&Intent::Hide {
                piece: 3,
                mark: false,
            });
        }
        s.order(1, follow(3));
        let start = s.of(1);
        assert_eq!(s.go(first).len(), 1);
        let turned = s.of(1);
        s.order(1, go_to(300, 250));
        s.back(1);
        assert_eq!(s.of(1), turned, "{first:?}");
        s.back(1);
        assert_eq!(s.of(1), start, "{first:?}");
    }
}

/// Andar fora de hora paga e anda: é uma mudança só, também com a ida à marca de quem perde o alvo no caminho. A ação da porta que troca a ordem de parar, também.
#[test]
fn the_two_events_of_one_gesture_go_together() {
    let mut s = Story::new(&[(1, mine(440, 450)), (3, foe(700, 450))]);
    s.go(&Intent::Declare {
        piece: 1,
        action: action(1, 1, 4, strike().kind),
    });
    s.close(3);
    let before = s.of(1);
    let events = s.go(&Intent::OffBeatMove {
        piece: 1,
        route: vec![p(440, 450), p(400, 450)],
        expect: p(440, 450),
        area: false,
    });
    assert_eq!(events.len(), 2);
    assert_eq!(seq_of(&s.back(1)), events[0].seq);
    assert_eq!(s.of(1), before);

    let mut s = Story::new(&[(1, mine(400, 60)), (3, foe(232, 60))]);
    s.go(&Intent::Declare {
        piece: 1,
        action: action(1, 1, 4, strike().kind),
    });
    s.order(1, follow(3));
    let from = s.of(1).map_or_else(|| bad("peça"), |q| q.body.pos);
    s.close(1);
    s.go(&Intent::Reposition { piece: 1, to: from });
    s.close(1);
    s.go(&Intent::Reposition { piece: 1, to: from });
    let before = s.of(1);
    let events = s.go(&Intent::OffBeatMove {
        piece: 1,
        route: vec![from, p(230, 200)],
        expect: from,
        area: false,
    });
    assert_eq!(events.len(), 3, "{events:?}");
    let after = s.of(1);
    assert_eq!(
        after.as_ref().and_then(|q| q.order.clone()),
        Some(go_to(232, 60))
    );
    assert_eq!(seq_of(&s.back(1)), events[0].seq);
    assert_eq!(s.of(1), before);
    s.forth(1);
    assert_eq!(s.of(1), after);

    let mut s = Story::new(&[(1, mine(440, 450)), (3, foe(700, 450))]);
    s.order(1, go_to(300, 450));
    let before = s.of(1);
    let order = using(1, DoorUse::Open, &[]);
    let events = s.go(&Intent::Order { piece: 1, order });
    assert_eq!(events.len(), 2);
    assert_eq!(seq_of(&s.back(1)), events[0].seq);
    assert_eq!(s.of(1), before);
}

/// A porta que a peça abriu fica aberta, e a ação dela volta por fazer.
#[test]
fn the_door_stays() {
    let mut s = Story::new(&[(1, mine(440, 450))]);
    s.order(1, using(1, DoorUse::Open, &[]));
    s.close(2);
    assert_eq!(
        s.board.doors().get(1).map(|d| d.state),
        Some(DoorState::Open)
    );
    s.back(1);
    assert_eq!(
        s.board.doors().get(1).map(|d| d.state),
        Some(DoorState::Open)
    );
    assert!(matches!(
        s.board.clock().phase(1),
        Some(TimingPhase::Blow(_))
    ));
    s.close(1);
    assert_eq!(s.board.clock().phase(1), Some(TimingPhase::Idle));
}

/// O golpe na porta não é mudança da peça: a porta fica ferida, e a contagem do Tick fica com a peça, também fora da luta. O
/// ataque que volta no refazer já golpeou, e o declarado de novo tem os golpes dele.
#[test]
fn the_blow_on_a_door_stays_counted() {
    let spent = Refusal::Door(DoorRefusal::BlowsSpent);
    // na versão simplificada, o golpe se dá no Tick da declaração
    for (mode, wait) in [(Mode::Pgr, 1), (Mode::Simplified, 0)] {
        let mut s = Story::on(
            mode,
            &[(1, mine(420, 450)), (4, piece(580, 450, Owner::Master))],
        );
        let swing = Intent::Declare {
            piece: 1,
            action: Action {
                timing: Timing::new(1, 1, 2).unwrap_or_else(|_| bad("régua")),
                kind: ActionKind::Strike {
                    charge: false,
                    jumping: false,
                    off_hand_guard: false,
                    dual: false,
                    ranged: false,
                    reload: false,
                },
            },
        };
        let blow = Intent::StrikeDoor {
            piece: 1,
            wall: 1,
            blow: DoorBlow {
                damage: 9,
                bonus: 0,
                weapon: Weapon::Axe,
            },
            price: None,
        };
        let left = |s: &Story| {
            let c = s.board.doors().condition(&s.map, 1);
            c.and_then(|c| c.hurt).map(|h| h.left)
        };
        let round = |s: &Story| {
            let bytes = s.board.encode().unwrap_or_else(|e| bad(&format!("{e}")));
            assert_eq!(Board::read(&bytes, &s.map).as_ref(), Ok(&s.board));
        };
        s.enter([1, 4].into_iter());
        s.go(&swing);
        s.close(wait);
        s.go(&blow);
        let struck = s.of(1);
        // até antes de entrar na luta
        s.back(1);
        round(&s);
        assert_eq!(s.board.clock().phase(1), Some(TimingPhase::Idle));
        s.back(1);
        round(&s);
        assert!(s.of(1).is_some_and(|p| p.time.is_none()));
        assert_eq!(left(&s), Some(20));
        // refeito, o ataque é o que já golpeou
        s.forth(1);
        s.forth(1);
        round(&s);
        assert_eq!(s.of(1), struck);
        assert_eq!(s.ask(&blow).err(), Some(spent));
        // só a declaração: o ataque novo golpeia, uma vez
        s.back(1);
        s.go(&swing);
        s.close(wait);
        s.go(&blow);
        assert_eq!(left(&s), Some(15));
        assert_eq!(s.ask(&blow).err(), Some(spent));
        // o Tick leva a contagem de quem saiu da luta
        s.back(1);
        s.back(1);
        s.go(&Intent::CloseTick);
        s.forth(1);
        s.forth(1);
        round(&s);
        // com um Tick no meio, o ataque volta com o golpe por dar, como o tempo dele
        assert_eq!(s.ask(&blow).err(), None);
    }
}

/// Posta, a peça sai; tirada, volta com o mesmo número, a ordem e o tempo. A posta escondida sai num pedido só, e o grupo não
/// recebe nada.
#[test]
fn placing_and_removing_go_back() {
    let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(300, 250))]);
    s.order(1, follow(3));
    s.go(&Intent::Ally {
        piece: 3,
        shows_intents: true,
    });
    s.order(3, go_to(400, 250));
    let three = s.of(3);
    s.go(&Intent::Remove { piece: 3 });
    assert_eq!(s.of(3), None);
    let kind = s.back(3);
    assert!(matches!(kind, EventKind::PieceBack { state: Some(_), .. }));
    assert_eq!(s.of(3), three);
    // refazer tira, e a que a perseguia vai à marca, se ainda a perseguia
    s.order(1, follow(3));
    let kind = s.forth(3);
    let mark = p(300, 250);
    let goes = vec![Going::ToMark { piece: 1, mark }];
    assert!(matches!(&kind, EventKind::PieceBack { state: None, going, .. } if *going == goes));
    assert!(
        matches!(s.of(1).and_then(|q| q.order), Some(Order::GoTo { dest, .. }) if dest == mark)
    );

    let body = foe(200, 600);
    let before = s.board.clone();
    s.go(&Intent::PlaceHidden { piece: 9, body });
    let first = s.log[s.log.len() - 2].seq;
    assert_eq!(seq_of(&s.back(9)), first);
    assert_eq!((s.of(9), s.board.pieces()), (None, before.pieces()));
    s.forth(9);
    assert_eq!(s.of(9).map(|q| q.hidden), Some(Some(false)));
    assert!(!s.sees(9));
    s.back(9);
    assert_eq!(
        s.ask(&Intent::UndoPiece { piece: 9 }),
        Err(Refusal::NothingToUndo)
    );
}

/// O lugar antigo tem outra peça, ou uma porta que se fechou: recusa, e diz quem está lá.
#[test]
fn the_taken_place_refuses() {
    let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(700, 450))]);
    s.go(&Intent::Reposition {
        piece: 1,
        to: p(300, 300),
    });
    let mut free = s.clone();
    s.go(&Intent::Reposition {
        piece: 3,
        to: p(320, 460),
    });
    let ask = Intent::UndoPiece { piece: 1 };
    let why = Refusal::TakenBy { piece: 3 };
    assert_eq!(s.ask(&ask), Err(why));
    assert_eq!(
        why.to_string(),
        "a peça 3 está no lugar para onde ela voltaria"
    );
    assert_eq!(wire::refusal_code(&why), "lugar_de_outra");
    // encostada não é em cima
    free.go(&Intent::Reposition {
        piece: 3,
        to: p(350, 450),
    });
    free.back(1);

    let door = |action| Intent::Door {
        piece: None,
        wall: 1,
        action,
    };
    let mut s = Story::new(&[(1, mine(300, 450))]);
    s.go(&door(DoorAction::Open));
    let gap = p(500, 450);
    s.go(&Intent::Reposition { piece: 1, to: gap });
    let to = p(300, 450);
    s.go(&Intent::Reposition { piece: 1, to });
    s.go(&door(DoorAction::Close));
    assert_eq!(s.ask(&ask), Err(Refusal::Occupied));
    // o que não a tira do lugar não olha o lugar
    let facing = Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
    s.go(&Intent::Face { piece: 1, facing });
    s.back(1);
    // nem com outra por cima dela, num histórico que o motor de hoje não faria
    s.go(&Intent::Place {
        piece: 3,
        body: foe(700, 450),
    });
    let e = Event {
        v: 1,
        seq: s.board.seq() + 1,
        kind: EventKind::Repositioned {
            piece: 3,
            to,
            hold: None,
        },
    };
    apply(&mut s.board, &s.map, &e).unwrap_or_else(|e| bad(&format!("{e}")));
    s.log.push(e);
    s.go(&Intent::Face { piece: 1, facing });
    s.back(1);
}

/// A recusa que diz quem está no lugar nunca chega a um jogador: em todas as chamadas que ele tem, com o lugar ocupado por uma
/// que o grupo vê, por uma escondida, ou livre, a resposta é a mesma, byte a byte.
#[test]
fn the_taken_place_is_never_told_to_a_player() {
    const KEY: &str = "00112233445566778899aabbccddeeff";
    let replies = |taken: Option<bool>| {
        let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(700, 800))]);
        let to = p(300, 300);
        s.go(&Intent::Reposition { piece: 1, to });
        if let Some(hidden) = taken {
            let to = p(320, 460);
            s.go(&Intent::Reposition { piece: 3, to });
            if hidden {
                s.go(&Intent::Hide {
                    piece: 3,
                    mark: false,
                });
            }
        }
        let master = s.ask(&Intent::UndoPiece { piece: 1 }).map(|_| ());
        let want = taken.map_or(Ok(()), |_| Err(Refusal::TakenBy { piece: 3 }));
        assert_eq!(master, want);
        let encode = |b: &Board| b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
        let (base, now, map) = (encode(&s.base), encode(&s.board), s.map.to_json());
        let log: Vec<String> = s
            .log
            .iter()
            .map(|e| wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}"))))
            .collect();
        let log = format!("[{}]", log.join(","));
        let mut all = Vec::new();
        for name in ["desfazer_peca", "refazer_peca"] {
            let it = format!(r#"{{"v":1,"tipo":"{name}","peca":1}}"#);
            all.push(wire::undo_by_intent(&base, &map, "jogador:7", &log, &it));
            all.push(wire::intent(&now, &map, "jogador:7", &it));
            all.push(wire::player_intent(&now, &map, "jogador:7", &it, KEY));
        }
        all
    };
    let free = replies(None);
    assert_eq!(free, replies(Some(false)));
    assert_eq!(free, replies(Some(true)));
    for r in &free {
        assert!(r.contains(r#""so_mestre""#) && !r.contains("lugar"), "{r}");
    }
}

/// Com o tabuleiro cheio, a tirada não volta.
#[test]
fn the_full_board_refuses() {
    let small = |x, y| Piece {
        radius: 5,
        ..foe(x, y)
    };
    let mut s = Story::on(Mode::Pgr, &[(5000, small(30, 990))]);
    s.go(&Intent::Remove { piece: 5000 });
    let mut spots = (0..45).flat_map(|row| (0..48).map(move |col| (20 + col * 20, 110 + row * 19)));
    let mut id = 1;
    let mut fill = |s: &mut Story, up_to: usize| {
        while s.board.pieces().len() < up_to {
            let (x, y) = spots.next().unwrap_or_else(|| bad("sem lugar"));
            let body = small(x, y);
            if s.ask(&Intent::Place { piece: id, body }).is_ok() {
                s.go(&Intent::Place { piece: id, body });
                id += 1;
            }
        }
    };
    let ask = Intent::UndoPiece { piece: 5000 };
    fill(&mut s, MAX_PIECES - 1);
    assert!(s.ask(&ask).is_ok());
    fill(&mut s, MAX_PIECES);
    assert_eq!(s.ask(&ask).map(|x| x.0), Err(Refusal::TooMany));
}

/// O alvo que não existe mais leva a ordem, e a mudança que já não faria diferença é pulada.
#[test]
fn the_gone_target_and_the_change_that_changes_nothing() {
    let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(300, 250))]);
    let start = s.of(1);
    s.go(&Intent::Reposition {
        piece: 1,
        to: p(300, 500),
    });
    let given = s.log.last().map(|e| e.seq);
    s.order(1, follow(3));
    s.go(&Intent::Remove { piece: 3 });
    // vai aonde o grupo a viu, com o passo de quem seguia
    assert_eq!(s.of(1).and_then(|q| q.order), Some(go_to(300, 250)));
    s.order(1, halt());
    // antes do parar, a ida à marca; antes dela, a ordem de seguir a 3, que não existe mais: pulada, como a de antes de a
    // dar, que é igual
    let mut steps = 0;
    while s.of(1).map(|q| q.body) != start.as_ref().map(|q| q.body) {
        s.back(1);
        steps += 1;
        assert!(steps < 5);
    }
    let last = s.log.last().map(|e| seq_of(&e.kind));
    assert_eq!(last, given);
}

/// Esconder conta: desfazer mostra, e refazer esconde com a mesma marca.
#[test]
fn hiding_and_allying_are_changes() {
    let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(300, 250))]);
    let start = s.of(3);
    s.go(&Intent::Hide {
        piece: 3,
        mark: true,
    });
    assert!(!s.sees(3));
    s.back(3);
    assert!(s.sees(3));
    s.forth(3);
    assert_eq!(s.of(3).map(|q| q.hidden), Some(Some(true)));
    s.back(3);
    s.go(&Intent::Ally {
        piece: 3,
        shows_intents: true,
    });
    s.go(&Intent::Unally { piece: 3 });
    s.back(3);
    assert_eq!(s.of(3).map(|q| q.ally), Some(Some(true)));
    s.back(3);
    assert_eq!(s.of(3), start);
}

/// A que volta para trás do muro some, e a que a perseguia vai aonde o grupo a viu.
#[test]
fn who_chased_it_goes_to_the_mark() {
    let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(700, 800))]);
    s.go(&Intent::Reposition {
        piece: 3,
        to: p(300, 250),
    });
    s.order(1, follow(3));
    let kind = s.back(3);
    let mark = p(300, 250);
    let goes = vec![Going::ToMark { piece: 1, mark }];
    assert!(matches!(&kind, EventKind::PieceBack { going, .. } if *going == goes));
    assert!(
        matches!(s.of(1).and_then(|q| q.order), Some(Order::GoTo { dest, .. }) if dest == mark)
    );
    // desfazer o evento devolve as duas
    let seq = s.board.seq();
    s.go(&Intent::Undo { seq, until: None });
    assert!(matches!(
        s.of(1).and_then(|q| q.order),
        Some(Order::Follow { target: 3, .. })
    ));
    assert_eq!(s.of(3).map(|q| q.body.pos), Some(mark));

    // a própria peça volta para onde não vê mais o alvo, que andou: a ordem dela já volta como a ida à marca
    let mut s = Story::new(&[(1, mine(100, 450)), (3, foe(300, 250))]);
    s.order(1, follow(3));
    let to = p(450, 50);
    s.go(&Intent::Reposition { piece: 1, to });
    let mark = p(232, 60);
    s.go(&Intent::Reposition { piece: 3, to: mark });
    assert!(s.sees(3));
    let kind = s.back(1);
    assert!(!s.sees(3));
    assert!(matches!(&kind, EventKind::PieceBack { going, .. } if going.is_empty()));
    let now = s.of(1).map(|q| (q.body.pos, q.order));
    assert!(
        matches!(now, Some((at, Some(Order::GoTo { dest, .. }))) if at == p(100, 450) && dest == mark)
    );
}

/// Só o Mestre; a peça que nunca existiu; e a que não tem mais o que desfazer.
#[test]
fn what_is_refused() {
    let mut s = Story::on(Mode::Pgr, &[(1, mine(300, 450))]);
    let both = |piece| [Intent::UndoPiece { piece }, Intent::RedoPiece { piece }];
    for it in both(1) {
        for role in [Role::Master, Role::Player(7)] {
            let why = validate(&s.board, &s.map, role, &it).err();
            let want = if role == Role::Master {
                Refusal::NeedsHistory
            } else {
                Refusal::MasterOnly
            };
            assert_eq!(why, Some(want));
        }
    }
    let ask = (&s.base, &s.map, Role::Player(7), &s.log[..]);
    let (u, r) = (
        undo_piece(ask.0, ask.1, ask.2, ask.3, 1),
        redo_piece(ask.0, ask.1, ask.2, ask.3, 1),
    );
    assert_eq!(u.map(|x| x.0), Err(Refusal::MasterOnly));
    assert_eq!(r.map(|x| x.0), Err(Refusal::MasterOnly));
    let why = |s: &Story, it: &Intent| s.ask(it).map(|x| x.0).err();
    let [undo9, redo9] = both(9);
    assert_eq!(why(&s, &undo9), Some(Refusal::UnknownPiece));
    assert_eq!(why(&s, &redo9), Some(Refusal::NothingToRedo));
    let [undo1, redo1] = both(1);
    assert_eq!(why(&s, &redo1), Some(Refusal::NothingToRedo));
    s.back(1);
    assert_eq!(why(&s, &undo1), Some(Refusal::NothingToUndo));
    // outro mapa
    let map = MAP.replacen(r#""nome": "m""#, r#""nome": "n""#, 1);
    let map = Map::from_json(&map).unwrap_or_else(|e| bad(&format!("{e}")));
    let got = undo_piece(&s.base, &map, Role::Master, &s.log, 1);
    assert_eq!(got.map(|x| x.0), Err(Refusal::MapMismatch));
}

/// Com a mudança no base, ou antes, a resposta é a `base_antiga`, e com o base mais antigo é a de sempre.
#[test]
fn the_older_base_is_asked_for() {
    let mut s = Story::new(&[(1, mine(300, 450)), (2, mine(300, 700))]);
    s.order(2, go_to(300, 900));
    s.close(1);
    let k = s.log.len();
    let mid = s.board.clone();
    s.close(1);
    let from = |s: &Story, k: usize, base: &Board, piece, redo| {
        let ask = if redo { redo_piece } else { undo_piece };
        ask(base, &s.map, Role::Master, &s.log[k..], piece).map(|x| x.0)
    };
    assert_eq!(from(&s, k, &mid, 1, false), Err(Refusal::OlderBase));
    assert_eq!(from(&s, k, &mid, 9, false), Err(Refusal::OlderBase));
    assert!(from(&s, k, &mid, 2, false).is_ok());
    // desfeita antes do base: o refazer também o pede, até algo novo mexer nela
    let to = p(200, 500);
    s.go(&Intent::Reposition { piece: 1, to });
    s.back(1);
    let (k, mid) = (s.log.len(), s.board.clone());
    s.close(1);
    assert_eq!(from(&s, k, &mid, 1, true), Err(Refusal::OlderBase));
    // o evento de refazer depois do base, com o desfazer antes dele
    let mut again = s.clone();
    again.forth(1);
    let undone = from(&again, k, &mid, 1, false).unwrap_or_else(|e| bad(&format!("{e}")));
    let whole = again.ask(&Intent::UndoPiece { piece: 1 });
    assert_eq!(Ok(undone), whole.map(|x| x.0));
    s.order(1, go_to(300, 300));
    assert_eq!(from(&s, k, &mid, 1, true), Err(Refusal::NothingToRedo));
    // o esconder logo depois do base pode ser o de uma peça que acabou de ser posta
    let body = foe(200, 600);
    s.go(&Intent::PlaceHidden { piece: 9, body });
    let k = s.log.len() - 1;
    let mid = replay(&s.base, &s.map, &s.log[..k]).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(from(&s, k, &mid, 9, false), Err(Refusal::OlderBase));
}

/// O evento que não casa com o estado é recusado, e nada muda.
#[test]
fn the_forged_event_is_refused() {
    let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(300, 250)), (4, foe(700, 800))]);
    s.order(1, follow(3));
    s.order(3, go_to(400, 250));
    let good = s.of(3).unwrap_or_else(|| bad("sem a 3"));
    let try_it = |s: &Story, piece, state: Option<PieceState>, going: Vec<Going>| {
        let mut b = s.board.clone();
        let kind = EventKind::PieceBack {
            piece,
            seq: 1,
            redo: false,
            state: state.map(Box::new),
            going,
        };
        let seq = b.seq() + 1;
        let got = apply(&mut b, &s.map, &Event { v: 1, seq, kind });
        if got.is_err() {
            assert_eq!(b, s.board);
        }
        got
    };
    let no = Err(ApplyError::Mismatch);
    let with = |f: &dyn Fn(&mut PieceState)| {
        let mut q = good.clone();
        f(&mut q);
        Some(q)
    };
    let moved = with(&|q| q.body.pos = p(200, 250));
    assert_eq!(try_it(&s, 3, moved.clone(), vec![]), Ok(()));
    // já está assim, e a que já não existe
    assert_eq!(try_it(&s, 3, Some(good.clone()), vec![]), no);
    assert_eq!(try_it(&s, 9, None, vec![]), no);
    // o corpo, a ordem sem relógio, o alvo que é ela ou não existe, o muro que não é porta
    let bodies: Vec<Option<PieceState>> = vec![
        with(&|q| q.body.radius = 0),
        with(&|q| q.time = None),
        with(&|q| q.order = Some(follow(3))),
        with(&|q| q.order = Some(follow(9))),
        with(&|q| q.order = Some(using(0, DoorUse::Open, &[]))),
        // a de jogador não se esconde nem é aliada
        with(&|q| (q.body, q.hidden) = (mine(200, 250), Some(false))),
        with(&|q| (q.body, q.ally) = (mine(200, 250), Some(false))),
        // a de jogador não usa a secreta que o grupo não conhece
        with(&|q| (q.body, q.order) = (mine(200, 250), Some(using(2, DoorUse::Open, &[])))),
    ];
    for state in bodies {
        assert_eq!(try_it(&s, 3, state.clone(), vec![]), no, "{state:?}");
    }
    // as idas à marca: a comum, a dela mesma, a de quem não mira ninguém, fora de ordem, e a do alvo que o grupo não vê
    let mark = p(300, 250);
    let goes = |piece| Going::ToMark { piece, mark };
    let same = Going::Same {
        piece: 1,
        passed: 0,
    };
    assert_eq!(try_it(&s, 3, moved.clone(), vec![goes(1)]), Ok(()));
    for going in [
        vec![same],
        vec![goes(3)],
        vec![goes(4)],
        vec![goes(9)],
        vec![goes(1), goes(1)],
    ] {
        assert_eq!(try_it(&s, 3, moved.clone(), going.clone()), no, "{going:?}");
    }
    // a ida à marca da própria peça vem no estado, não na lista
    let one = s.of(1).map(|q| PieceState {
        body: mine(200, 450),
        ..q
    });
    assert_eq!(try_it(&s, 1, one.clone(), vec![]), Ok(()));
    assert_eq!(try_it(&s, 1, one, vec![goes(1)]), no);
    s.order(1, follow(4));
    let unseen = Going::ToMark {
        piece: 1,
        mark: p(700, 800),
    };
    assert_eq!(try_it(&s, 3, moved, vec![unseen]), no);
    // a de jogador não está na ação de uma secreta que o grupo não conhece
    let mut s = Story::new(&[(4, foe(540, 550))]);
    s.order(4, using(2, DoorUse::Open, &[]));
    let state = s.of(4).unwrap_or_else(|| bad("sem a 4"));
    assert!(state.time.is_some() && s.board.clock().action(4).is_some());
    let with = |body| {
        Some(PieceState {
            body,
            ..state.clone()
        })
    };
    assert_eq!(try_it(&s, 4, with(foe(540, 560)), vec![]), Ok(()));
    assert_eq!(try_it(&s, 4, with(mine(540, 560)), vec![]), no);
}

/// As pausas forjadas não passam: o estado não caberia num instantâneo.
#[test]
fn the_forged_time_is_refused() {
    let mut s = Story::new(&[(1, mine(300, 450))]);
    s.go(&Intent::Declare {
        piece: 1,
        action: action(2, 1, 1, strike().kind),
    });
    s.go(&Intent::Delay { piece: 1, ticks: 2 });
    s.close(1);
    let start = json_of(s.of(1).as_ref());
    let pauses = start["tempo"]["acao"]["pausas"].to_string();
    let seq = s.board.seq() + 1;
    let try_it = |pauses: &str| {
        let mut state = start.clone();
        state["tempo"]["acao"]["pausas"] = serde_json::from_str(pauses).unwrap_or(Value::Null);
        state["corpo"]["pos"] = serde_json::json!([200, 450]);
        // a ordem dos campos não importa na leitura
        let text = format!(
            r#"{{"v":1,"seq":{seq},"tipo":"peca_devolvida","peca":1,"evento":1,"estado":{state}}}"#
        );
        let e = wire::event_from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")));
        apply(&mut s.board.clone(), &s.map, &e)
    };
    assert_eq!(try_it(&pauses), Ok(()), "{pauses}");
    assert_eq!(try_it("[[3,1],[4,1]]"), Ok(()));
    for bad in ["[[3,0]]", "[[4,1],[3,1]]", "[[3,2],[4,1]]", "[[3,1000000]]"] {
        assert_eq!(try_it(bad), Err(ApplyError::Mismatch), "{bad}");
    }
}

/// O JSON: a forma canônica, o que falta quando é vazio, e o que a leitura recusa.
#[test]
fn the_wire_is_strict() {
    let mut s = Story::new(&[(1, mine(300, 450)), (3, foe(300, 250))]);
    s.go(&Intent::Ally {
        piece: 3,
        shows_intents: false,
    });
    s.order(3, go_to(400, 250));
    s.order(1, follow(3));
    s.go(&Intent::Remove { piece: 3 });
    s.back(3);
    s.forth(3);
    for e in s.log.iter().rev().take(2) {
        let text = wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
    }
    let bare = r#"{"v":1,"seq":5,"tipo":"peca_devolvida","peca":3,"evento":4}"#;
    let e = wire::event_from_json(bare).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(wire::event_to_json(&e).as_deref(), Ok(bare));
    for tail in [
        r#""refaz":false"#,
        r#""refaz":1"#,
        r#""estado":null"#,
        r#""estado":{}"#,
        r#""seguem":[]"#,
        r#""saltos":[]"#,
        r#""portas":[]"#,
    ] {
        let text = bare.replacen('}', &format!(",{tail}}}"), 1);
        assert!(wire::event_from_json(&text).is_err(), "{text}");
    }
    for name in ["desfazer_peca", "refazer_peca"] {
        let text = format!(r#"{{"v":1,"tipo":"{name}","peca":4}}"#);
        let it = wire::intent_from_json(&text).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(wire::intent_to_json(&it).as_deref(), Ok(text.as_str()));
        let odd = text.replacen("}", r#","evento":1}"#, 1);
        assert!(wire::intent_from_json(&odd).is_err());
    }
}

/// A chamada do servidor: o mesmo que o motor, só do Mestre, e o histórico longo demais recusa com a frase. O teto fica abaixo dos
/// da função, 16 MiB e 100.000 eventos: o menor evento tem mais de 40 bytes.
#[test]
fn the_call_has_a_ceiling() {
    let mut s = Story::new(&[(1, mine(300, 450))]);
    let to = p(200, 450);
    s.go(&Intent::Reposition { piece: 1, to });
    let list = |log: &[Event]| {
        let all: Vec<String> = log
            .iter()
            .map(|e| wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}"))))
            .collect();
        format!("[{}]", all.join(","))
    };
    let base = s.base.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let map = s.map.to_json();
    let call = |role: &str, log: &str, name: &str| -> Value {
        let it = format!(r#"{{"v":1,"tipo":"{name}","peca":1}}"#);
        let reply = wire::undo_by_intent(&base, &map, role, log, &it);
        serde_json::from_str(&reply).unwrap_or_else(|e| bad(&format!("{e}")))
    };
    let log = list(&s.log);
    let done = call("mestre", &log, "desfazer_peca");
    let want = s.ask(&Intent::UndoPiece { piece: 1 });
    let want = want.unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(done["hash"], Value::from(wire::hash_text(&want.1)));
    assert_eq!(done["eventos"][0]["tipo"], "peca_devolvida");
    assert_eq!(
        call("jogador:7", &log, "desfazer_peca")["recusa"],
        "so_mestre"
    );
    assert_eq!(
        call("mestre", &log, "refazer_peca")["recusa"],
        "nada_a_refazer"
    );
    // o espaço conta: é o texto que se mede
    let pad = |n: usize| format!("{}{}", " ".repeat(n - log.len()), log);
    assert!(call("mestre", &pad(PIECE_LOG_BYTES_MAX), "desfazer_peca")["hash"].is_string());
    for name in ["desfazer_peca", "refazer_peca"] {
        let long = call("mestre", &pad(PIECE_LOG_BYTES_MAX + 1), name);
        assert_eq!(long["recusa"], "historia_longa");
    }
    let least = r#"{"v":1,"seq":1,"tipo":"desfeito","evento":1}"#;
    assert!(PIECE_LOG_BYTES_MAX / least.len() < 50_000);
    assert!(wire::event_from_json(least).is_ok());
}

// ---------------------------------------------------------------- o sorteio

/// Um gesto que vale, com a mesa antes e depois.
#[derive(Clone)]
struct Gesture {
    it: Intent,
    before: Board,
    after: Board,
}

type Was = (Option<PieceState>, u32);

/// O que os gestos `list` deixam desfazer e refazer na peça `id`, contado pela mesa de antes e a de depois de cada um, sem olhar
/// os eventos.
fn stacks(list: &[Gesture], id: u32) -> (Vec<Was>, Vec<Was>) {
    let (mut done, mut undone): (Vec<Was>, Vec<Was>) = (Vec::new(), Vec::new());
    for g in list {
        let (a, b) = (PieceState::of(&g.before, id), PieceState::of(&g.after, id));
        let here = (a.clone(), g.before.clock().tick());
        match g.it {
            Intent::UndoPiece { piece } if piece == id => {
                next(&mut done, &g.before, id);
                undone.push(here);
            }
            Intent::RedoPiece { piece } if piece == id => {
                next(&mut undone, &g.before, id);
                done.push(here);
            }
            _ if a != b => {
                done.push(here);
                undone.clear();
            }
            _ => {}
        }
    }
    (done, undone)
}

/// Como a peça ficaria com a próxima mudança da pilha que faz diferença na mesa `now`.
fn next(stack: &mut Vec<Was>, now: &Board, id: u32) -> Option<Value> {
    let current = json_of(PieceState::of(now, id).as_ref());
    while let Some((state, tick)) = stack.pop() {
        let then = later(state.as_ref(), now.clock().tick() - tick, now);
        if then != current {
            return Some(then);
        }
    }
    None
}

fn step_of(b: &Board, pick: &Pick) -> Intent {
    let ids = [1, 2, 3, 4, 5];
    let piece = ids[pick.1 % ids.len()];
    match pick.0 {
        29..=33 => Intent::UndoPiece { piece },
        34..=36 => Intent::RedoPiece { piece },
        _ => intent_of(b, &ids, pick),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// Contra a conta feita gesto a gesto: a peça volta a como estava, com o tempo andado; as outras, as portas e o Tick não
    /// mudam; o histórico refaz o mesmo estado; e com um base em cada gesto a resposta é a mesma, ou `base_antiga`.
    #[test]
    fn it_matches_the_count_by_gestures(
        steps in prop::collection::vec((arb_pick(), 0..10_u8), 1..30),
    ) {
        let pieces = [(1, mine(300, 450)), (2, mine(300, 800)), (3, foe(300, 250)), (4, foe(650, 450))];
        let mut s = Story::new(&pieces);
        let from = s.log.len();
        // o começo se desfaz também
        let mut done: Vec<Gesture> = Vec::new();
        {
            let mut b = Story::on(Mode::Pgr, &[]);
            for e in &s.log {
                let before = b.board.clone();
                apply(&mut b.board, &s.map, e).unwrap_or_else(|e| bad(&format!("{e}")));
                done.push(Gesture { it: Intent::CloseTick, before, after: b.board.clone() });
            }
        }
        let mut undone: Vec<Gesture> = Vec::new();
        let mut cuts = vec![from];
        for (pick, all) in &steps {
            let h = history(0, &s.log).unwrap_or_default();
            // de vez em quando, o desfazer e o refazer de todos
            let it = match *all {
                0 => match h.valid.last() {
                    Some(&seq) if done.len() > from => Intent::Undo { seq, until: None },
                    _ => continue,
                },
                1 => match h.undone.last() {
                    Some(&seq) => Intent::Restore { seq },
                    None => continue,
                },
                _ => step_of(&s.board, pick),
            };
            let before = s.board.clone();
            let got = s.ask(&it);
            if let Intent::UndoPiece { piece } | Intent::RedoPiece { piece } = it {
                let (mut back, mut forth) = stacks(&done, piece);
                let stack = if matches!(it, Intent::UndoPiece { .. }) { &mut back } else { &mut forth };
                let want = next(stack, &before, piece);
                for &k in &cuts {
                    let base = replay(&s.base, &s.map, &s.log[..k]).unwrap_or_else(|e| bad(&format!("{e}")));
                    let ask = if matches!(it, Intent::UndoPiece { .. }) { undo_piece } else { redo_piece };
                    let part = ask(&base, &s.map, Role::Master, &s.log[k..], piece);
                    if part.as_ref().err() != Some(&Refusal::OlderBase) {
                        prop_assert_eq!(&part, &got, "base em {}", k);
                    }
                }
                let Ok((events, after)) = &got else {
                    let why = got.err();
                    let nothing = matches!(why, Some(Refusal::NothingToUndo | Refusal::NothingToRedo | Refusal::UnknownPiece));
                    prop_assert_eq!(want.is_none(), nothing, "{:?}", why);
                    prop_assert!(nothing || matches!(why, Some(Refusal::Occupied | Refusal::TakenBy { .. })), "{:?}", why);
                    continue;
                };
                let mut have = json_of(PieceState::of(after, piece).as_ref());
                let mut want = want.unwrap_or(Value::Null);
                // a ordem dela pode já voltar como a ida à marca
                if have["ordem"] != want["ordem"] && !want.is_null() {
                    prop_assert!(want["ordem"]["alvo"].is_u64());
                    prop_assert_eq!(&have["ordem"]["tipo"], "ir");
                    have["ordem"] = Value::Null;
                    want["ordem"] = Value::Null;
                }
                prop_assert_eq!(have, want);
                prop_assert_eq!(events.len(), 1);
                let EventKind::PieceBack { going, .. } = &events[0].kind else {
                    return Err(TestCaseError::fail("outro evento"));
                };
                prop_assert_eq!(after.clock().tick(), before.clock().tick());
                prop_assert_eq!(after.doors(), before.doors());
                for &id in &[1, 2, 3, 4, 5, 6] {
                    let (a, b) = (PieceState::of(&before, id), PieceState::of(after, id));
                    if id == piece || a == b {
                        continue;
                    }
                    // só a ordem, de quem a mirava ou perdeu o alvo
                    let lost = going.iter().any(|g| g.piece() == id);
                    let aimed = matches!(a.as_ref().and_then(|q| q.order.as_ref()),
                        Some(Order::Follow { target, .. } | Order::Approach { target, .. }) if *target == piece);
                    prop_assert!(lost || (aimed && PieceState::of(after, piece).is_none()));
                    let bare = |q: Option<PieceState>| q.map(|q| PieceState { order: None, ..q });
                    prop_assert_eq!(bare(a), bare(b));
                }
            }
            let Ok((events, after)) = got else {
                continue;
            };
            s.log.extend(events.iter().cloned());
            s.board = after;
            let again = replay(&s.base, &s.map, &s.log).unwrap_or_else(|e| bad(&format!("{e}")));
            prop_assert_eq!(wire::hash_text(&again), wire::hash_text(&s.board));
            match it {
                Intent::Undo { .. } => {
                    // um gesto de vários eventos sai um a um: a conta por gestos só segue os que saem inteiros
                    let Some(g) = done.pop() else { return Ok(()) };
                    if g.before.pieces() != s.board.pieces() || g.before.orders() != s.board.orders()
                        || g.before.clock() != s.board.clock() || g.before.hidden() != s.board.hidden()
                        || g.before.allies() != s.board.allies() || g.before.doors() != s.board.doors() {
                        return Ok(());
                    }
                    undone.push(g);
                }
                Intent::Restore { .. } => {
                    let Some(g) = undone.pop() else { return Ok(()) };
                    if g.after.pieces() != s.board.pieces() || g.after.orders() != s.board.orders()
                        || g.after.clock() != s.board.clock() || g.after.hidden() != s.board.hidden() {
                        return Ok(());
                    }
                    done.push(g);
                }
                _ => {
                    undone.clear();
                    // esconder logo depois de pôr é um gesto só
                    let hides = matches!(it, Intent::Hide { mark: false, .. });
                    match done.last_mut() {
                        Some(g) if hides && matches!((&g.it, &it), (Intent::Place { piece, .. }, Intent::Hide { piece: q, .. }) if piece == q)
                            && s.log[..s.log.len() - 1].last().is_some_and(|e| matches!(e.kind, EventKind::Placed { .. })) =>
                        {
                            g.after = s.board.clone();
                        }
                        _ => done.push(Gesture { it, before, after: s.board.clone() }),
                    }
                    cuts.push(s.log.len());
                }
            }
        }
    }
}

/// O pedido de uma peça só num dos mundos, como o servidor o faz.
fn give_back(w: &mut World, m: &Map, it: &Intent) -> Result<(), Refusal> {
    let (events, board) = match it {
        Intent::UndoPiece { piece } => undo_piece(&w.base, m, Role::Master, &w.log, *piece)?,
        Intent::RedoPiece { piece } => redo_piece(&w.base, m, Role::Master, &w.log, *piece)?,
        _ => bad("não é de uma peça"),
    };
    w.board = board;
    w.send(m, &events);
    w.done.push(Done {
        seqs: events.iter().map(|e| e.seq).collect(),
        extra: false,
    });
    w.log.extend(events);
    w.undone.clear();
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Dois mundos: o segundo tem peças a mais, que o grupo não vê, e gestos do Mestre só com elas. Desfazer e refazer uma
    /// peça, no meio dos gestos e do desfazer de todos, manda os mesmos bytes, salvo nos casos que o contrato lista
    /// (`UndoPiece`, no CONTRACTS.md). A que o grupo não via e não passa a ver não manda nada.
    #[test]
    fn one_piece_in_two_worlds(
        steps in prop::collection::vec((arb_pick(), arb_pick(), 0..12_u8, 1..4_usize), 1..20),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (mut a, mut b) = worlds(&m);
        for (shared, only, what, turns) in &steps {
            if what % 2 == 0 {
                let mut only = *only;
                // as peças 5 e 6 são dos dois mundos
                if (26..=28).contains(&only.0) {
                    only.0 = 11;
                }
                let it = intent_of(&b.board, &[11, 12, 13, 14], &only);
                let own = matches!(it, Intent::Door { wall: 6, .. })
                    || !matches!(it, Intent::Door { .. } | Intent::CloseTick);
                let mut trial = b.clone();
                if own && trial.act(&m, Role::Master, &it, true) && trial.lots == b.lots {
                    prop_assert_eq!(&trial.view, &b.view);
                    b = trial;
                    a.undone.clear();
                }
            }
            if *what >= 10 {
                for _ in 0..*turns {
                    prop_assert_eq!(a.turn_shared(&m, *what != 11), b.turn_shared(&m, *what != 11));
                    prop_assert_eq!(&a.lots, &b.lots);
                    prop_assert_eq!(&a.view, &b.view);
                }
                continue;
            }
            let ids = [1, 2, 3, 4];
            let piece = ids[shared.1 % ids.len()];
            let it = match shared.0 {
                24..=31 => Intent::UndoPiece { piece },
                32..=35 => Intent::RedoPiece { piece },
                _ => intent_of(&a.board, &ids, shared),
            };
            let (mut x, mut y) = (a.clone(), b.clone());
            if let Intent::UndoPiece { .. } | Intent::RedoPiece { .. } = it {
                let ok = (give_back(&mut x, &m, &it), give_back(&mut y, &m, &it));
                // a de número maior que 10 no lugar dela só o Mestre sabe
                let taken = matches!(ok.1, Err(Refusal::TakenBy { piece }) if piece > 10);
                for (w, old) in [(&x, &a), (&y, &b)] {
                    let was = old.view.pieces.iter().any(|q| q.piece == piece);
                    let is = w.view.pieces.iter().any(|q| q.piece == piece);
                    let ally = |w: &World| w.board.allies().get(piece).is_some();
                    let others = |v: &World| v.view.pieces.iter().filter(|q| q.piece != piece).cloned().collect::<Vec<_>>();
                    if !was && !is && !ally(w) && !ally(old) && others(w) == others(old) {
                        prop_assert_eq!(&w.lots, &old.lots);
                    }
                }
                let found = y.view.pieces.iter().any(|q| q.piece > 10)
                    || y.board.allies().iter().any(|q| *q.0 > 10);
                if !taken && !found {
                    prop_assert_eq!(&ok.0, &ok.1);
                    prop_assert_eq!(&x.lots, &y.lots);
                    prop_assert_eq!(&x.view, &y.view);
                }
                if ok.0.is_err() || ok.1.is_err() {
                    continue;
                }
            } else {
                let last = |w: &World| w.log.last().map(|e| e.kind.clone());
                // esconder logo depois de pôr é um gesto só, e no segundo mundo pode haver outro no meio
                if let (Some(EventKind::Placed { piece, .. }), Intent::Hide { piece: q, .. }) = (last(&a), &it)
                    && piece == *q
                {
                    continue;
                }
                let ok = (x.act(&m, Role::Master, &it, false), y.act(&m, Role::Master, &it, false));
                if ok != (true, true) {
                    continue;
                }
            }
            // o que o escondido muda na ida tem prova própria
            if x.lots != y.lots || x.view != y.view {
                continue;
            }
            (a, b) = (x, y);
        }
        for lot in a.lots.iter().chain(&b.lots) {
            for word in ["peca_devolvida", "corpo", "escondida"] {
                prop_assert!(!lot.contains(word), "{}: {}", word, lot);
            }
        }
    }
}
