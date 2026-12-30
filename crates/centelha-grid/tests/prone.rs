//! Cair e levantar-se (ADR 0020): quem pode, quanto custa, em que lugar a peça fica de pé, e o que o jogador não fica sabendo.

mod table;

use centelha_grid::board::objects::Arranged;
use centelha_grid::board::view::Audience;
use centelha_grid::board::{
    ApplyError, Board, Bump, Event, EventKind, Intent, Owner, Piece, Refusal, Rise, Role, TickMore,
    apply, history, redo_piece, restore, undo, undo_piece, validate, wire,
};
use centelha_grid::clock::{Action, ActionKind, ClockEvent, MoveRefusal, OffBeat};
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::{STAND_TIMING, TimingPhase};
use centelha_grid::{Dir, Point};
use proptest::prelude::*;
use std::collections::BTreeSet;
use table::{World, bad, p, piece, strike};

const ME: Owner = Owner::Player(7);
const PLAYER: Role = Role::Player(7);
const FOE: Owner = Owner::Master;

/// Um mapa de 10 m com `muros` e `objetos`.
fn map(walls: &str, objects: &str) -> Map {
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"beiras":[],
        "muros":[{walls}],"objetos":[{objects}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

fn wall((x, y): (i32, i32), (w, z): (i32, i32)) -> String {
    format!(r#"{{"de":[{x},{y}],"ate":[{w},{z}],"espessura":10,"tapa":false}}"#)
}

fn stand(id: u32, how: Rise) -> Intent {
    Intent::Stand { piece: id, how }
}

/// As peças `list`, as caídas com `false`, na luta desde o Tick 0.
fn world(m: &Map, list: &[(u32, Piece)]) -> World {
    let mut w = World::new(Board::new(m, centelha_grid::clock::Mode::Pgr), m);
    for &(id, body) in list {
        let it = Intent::Place { piece: id, body };
        assert!(w.act(m, Role::Master, &it, false), "{id}");
    }
    let rolls = list.iter().map(|q| (q.0, 12, 6)).collect();
    assert!(w.act(m, Role::Master, &Intent::Initiative { rolls }, false));
    w
}

fn down(x: i32, y: i32, owner: Owner) -> Piece {
    Piece {
        standing: false,
        ..piece(x, y, owner)
    }
}

fn wide(x: i32, y: i32, radius: i32) -> Piece {
    Piece {
        radius,
        ..piece(x, y, FOE)
    }
}

fn go(w: &mut World, m: &Map, role: Role, i: &Intent) -> Vec<EventKind> {
    let n = w.log.len();
    let asked = validate(&w.board, m, role, i);
    assert!(asked.is_ok(), "{i:?}: {asked:?}");
    assert!(w.act(m, role, i, false));
    // o que se guarda volta igual, e a versão 6 só existe enquanto alguém se levanta
    let bytes = w.board.encode().unwrap_or_default();
    assert_eq!(Board::read(&bytes, m).as_ref(), Ok(&w.board));
    let rising = w
        .board
        .pieces()
        .iter()
        .any(|(&id, _)| w.board.clock().action(id).map(|a| a.kind) == Some(ActionKind::Stand));
    assert_eq!(bytes[3] == 6, rising);
    w.log[n..].iter().map(|e| e.kind.clone()).collect()
}

fn close(w: &mut World, m: &Map) -> Vec<EventKind> {
    go(w, m, Role::Master, &Intent::CloseTick)
}

fn at(w: &World, id: u32) -> (i32, i32, bool) {
    let q = w.board.pieces().get(id);
    q.map_or((0, 0, false), |q| (q.pos.x(), q.pos.y(), q.standing))
}

fn why(w: &World, m: &Map, role: Role, i: &Intent) -> Option<Refusal> {
    validate(&w.board, m, role, i).err()
}

fn risen(kinds: &[EventKind]) -> Vec<(u32, bool)> {
    let it = kinds.iter().find_map(|k| match k {
        EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => {
            Some(more.risen.clone())
        }
        _ => None,
    });
    it.unwrap_or_default()
}

/// Até o relógio chegar ao Tick em que as peças estão livres.
fn enter(w: &mut World, m: &Map, id: u32) {
    for _ in 0..30 {
        if w.board.clock().phase(id) == Some(TimingPhase::Idle) {
            return;
        }
        close(w, m);
    }
    bad("não ficou livre")
}

#[test]
fn only_the_master_drops_and_only_who_stands() {
    let m = map("", "");
    let swarm = Piece {
        swarm: Some(10),
        ..piece(700, 700, FOE)
    };
    let list = [
        (1, piece(300, 300, ME)),
        (2, piece(500, 300, FOE)),
        (3, swarm),
    ];
    let mut w = world(&m, &list);
    enter(&mut w, &m, 1);
    let fall = |piece| Intent::Down { piece };
    assert_eq!(why(&w, &m, PLAYER, &fall(1)), Some(Refusal::MasterOnly));
    let gm = Role::Master;
    assert_eq!(why(&w, &m, gm, &fall(3)), Some(Refusal::SwarmStays));
    assert_eq!(why(&w, &m, gm, &fall(9)), Some(Refusal::UnknownPiece));
    for how in [Rise::Action, Rise::OffBeat, Rise::Now] {
        assert_eq!(why(&w, &m, gm, &stand(1, how)), Some(Refusal::AlreadyUp));
    }
    // o que a peça fazia segue
    let action = strike();
    go(&mut w, &m, PLAYER, &Intent::Declare { piece: 1, action });
    let version = w.board.encode().unwrap_or_default()[3];
    assert_eq!(
        go(&mut w, &m, gm, &fall(1)),
        [EventKind::Downed { piece: 1 }]
    );
    assert_eq!(at(&w, 1), (300, 300, false));
    assert_eq!(w.board.clock().action(1), Some(action));
    // o "Caída" cabe no formato de antes
    assert_eq!(w.board.encode().unwrap_or_default()[3], version);
    assert_eq!(why(&w, &m, gm, &fall(1)), Some(Refusal::AlreadyDown));
}

/// 1/1/1, sem andar: de pé no fechamento do Tick da Ação, e o instantâneo volta ao de quem nunca caiu.
#[test]
fn it_stands_on_the_tick_of_the_action() {
    let m = map("", "");
    let list = [(1, down(300, 300, ME)), (2, piece(600, 300, FOE))];
    let mut w = world(&m, &list);
    enter(&mut w, &m, 1);
    let declare = Intent::Declare {
        piece: 1,
        action: Action {
            timing: STAND_TIMING,
            kind: ActionKind::Stand,
        },
    };
    let gesture = Some(Refusal::StandByGesture);
    assert_eq!(why(&w, &m, PLAYER, &declare), gesture);
    let other = Role::Player(8);
    let mine = stand(1, Rise::Action);
    assert_eq!(why(&w, &m, other, &mine), Some(Refusal::NotYours));
    assert_eq!(
        why(&w, &m, PLAYER, &stand(1, Rise::Now)),
        Some(Refusal::MasterOnly)
    );
    let guard = w.board.clock().guard(1);
    let order = Order::GoTo {
        dest: p(300, 600),
        speed: 250,
        jump: false,
    };
    let walk = Intent::Order { piece: 1, order };
    go(&mut w, &m, PLAYER, &walk);
    go(&mut w, &m, PLAYER, &mine);
    assert_eq!(w.board.clock().guard(1), guard);
    let refused = Some(Refusal::Move(MoveRefusal::Rising));
    assert_eq!(why(&w, &m, PLAYER, &walk), refused);
    let first = close(&mut w, &m);
    assert!(matches!(&first[0], EventKind::TickClosed { refused, .. }
        if refused.contains(&(1, MoveRefusal::Rising))));
    assert_eq!((at(&w, 1), risen(&first)), ((300, 300, false), vec![]));
    let second = close(&mut w, &m);
    assert_eq!(risen(&second), [(1, true)]);
    assert_eq!(at(&w, 1), (300, 300, true));
    assert_eq!(w.board.clock().phase(1), Some(TimingPhase::Recovery));
    close(&mut w, &m);
    assert_eq!(w.board.clock().phase(1), Some(TimingPhase::Idle));
}

/// Com um e com dois por cima, vai ao lugar livre mais perto: quem já está sobre ela não barra a saída, e muro, objeto e as
/// outras peças barram.
#[test]
fn it_takes_the_nearest_free_place() {
    let place = |m: &Map, others: &[Piece]| {
        let mut list = vec![(1, down(500, 500, ME))];
        list.extend(others.iter().zip(2..).map(|(&q, id)| (id, q)));
        let mut w = world(m, &list);
        go(&mut w, m, Role::Master, &stand(1, Rise::Now));
        at(&w, 1)
    };
    let open = map("", "");
    // no empate, o menor x
    let over = piece(500, 500, FOE);
    assert_eq!(place(&open, &[over]), (450, 500, true));
    assert_eq!(place(&open, &[piece(480, 500, FOE)]), (530, 500, true));
    // dois por cima
    let two = [piece(480, 500, FOE), piece(530, 500, FOE)];
    let (x, y, up) = place(&open, &two);
    assert!(up && x > 480 && x < 530 && y < 500, "{x} {y}");
    // o muro à esquerda, e a peça à direita
    let west = map(&wall((465, 300), (465, 700)), "");
    let (x, _, _) = place(&west, &[over]);
    assert!(x >= 495, "{x}");
    let (_, y, _) = place(&open, &[over, piece(440, 500, FOE), piece(560, 500, FOE)]);
    assert_eq!(y, 450);
    // o objeto não se atravessa, nem se fica dentro dele
    let table = r#"{"tipo":"mesa","pontos":[[300,300],[470,300],[470,700],[300,700]],"altura":80}"#;
    let (x, _, _) = place(&map("", table), &[over]);
    assert!(x >= 495, "{x}");
    // cercada, a peça sai de baixo de quem é grande, até 1 m além
    assert_eq!(place(&open, &[wide(500, 500, 100)]), (375, 500, true));
    assert_eq!(place(&open, &[wide(500, 500, 150)]), (325, 500, true));
    assert_eq!(place(&open, &[wide(505, 500, 175)]), (305, 500, true));
    // quatro por cima, em cruz: só na diagonal, mais longe que o bastante para sair de baixo de um
    let cross = [(460, 500), (540, 500), (500, 460), (500, 540)].map(|(x, y)| piece(x, y, FOE));
    assert_eq!(place(&open, &cross), (450, 450, true));
    // o degrau alto não se sobe
    let step = r#"{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[
        {"tipo":"piso","pontos":[[0,0],[1000,0],[1000,1000],[0,1000]]},
        {"tipo":"piso","altura":150,"pontos":[[0,0],[470,0],[470,1000],[0,1000]]}],"beiras":[],"muros":[],"objetos":[]}"#;
    let high = Map::from_json(step).unwrap_or_else(|e| bad(&format!("{e}")));
    let (x, _, _) = place(&high, &[over]);
    assert!(x >= 470, "{x}");
}

/// Sem lugar: na hora a recusa não gasta nada, e a ação se gasta e a peça segue no chão.
#[test]
fn without_room_it_stays_down() {
    let cell = [
        wall((400, 400), (600, 400)),
        wall((600, 400), (600, 600)),
        wall((600, 600), (400, 600)),
        wall((400, 600), (400, 400)),
    ];
    let m = map(&cell.join(","), "");
    let list = [(1, down(500, 500, ME)), (2, wide(500, 500, 90))];
    let mut w = world(&m, &list);
    enter(&mut w, &m, 1);
    for (role, how) in [(Role::Master, Rise::Now), (PLAYER, Rise::OffBeat)] {
        let got = why(&w, &m, role, &stand(1, how));
        assert!(got.is_some(), "{how:?}");
    }
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    close(&mut w, &m);
    assert_eq!(risen(&close(&mut w, &m)), [(1, false)]);
    assert_eq!(at(&w, 1), (500, 500, false));
    close(&mut w, &m);
    // pode tentar de novo
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
}

/// A peça 1 no chão e na Recuperação de um ataque.
fn recovering(m: &Map) -> World {
    let list = [(1, piece(300, 300, ME)), (2, piece(600, 300, FOE))];
    let mut w = world(m, &list);
    enter(&mut w, m, 1);
    let action = strike();
    go(&mut w, m, PLAYER, &Intent::Declare { piece: 1, action });
    go(&mut w, m, Role::Master, &Intent::Down { piece: 1 });
    close(&mut w, m);
    close(&mut w, m);
    assert_eq!(w.board.clock().phase(1), Some(TimingPhase::Recovery));
    w
}

const PAID: EventKind = EventKind::Clock(ClockEvent::OffBeat {
    piece: 1,
    what: OffBeat::Other { ticks: 3 },
});

/// Na Recuperação, 3 Ticks fora de hora, e de pé já.
#[test]
fn off_beat_it_pays_and_stands_at_once() {
    let m = map("", "");
    let mut w = recovering(&m);
    let refused = why(&w, &m, PLAYER, &stand(1, Rise::Action));
    assert!(matches!(refused, Some(Refusal::Clock(_))), "{refused:?}");
    let before = w.board.clone();
    let up = EventKind::Stood { piece: 1, to: None };
    assert_eq!(go(&mut w, &m, PLAYER, &stand(1, Rise::OffBeat)), [PAID, up]);
    assert_eq!(at(&w, 1), (300, 300, true));
    // o desfazer leva os dois juntos, o da mesa e o da peça
    let (_, one) =
        undo_piece(&w.base, &m, Role::Master, &w.log, 1).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(w.turn(&m, true), Some(false));
    for b in [&w.board, &one] {
        assert_eq!((b.pieces(), b.clock()), (before.pieces(), before.clock()));
    }
}

/// O escondido que ocupa o único lugar não é contado ao jogador: ele paga, e segue no chão. O Mestre, que o vê, ouve a recusa.
#[test]
fn a_hidden_one_in_the_only_place_is_not_told() {
    let cell = [
        wall((260, 260), (340, 260)),
        wall((340, 260), (340, 340)),
        wall((340, 340), (260, 340)),
        wall((260, 340), (260, 260)),
    ];
    let m = map(&cell.join(","), "");
    let mut w = recovering(&m);
    let body = piece(300, 300, FOE);
    go(
        &mut w,
        &m,
        Role::Master,
        &Intent::PlaceHidden { piece: 3, body },
    );
    let ask = stand(1, Rise::OffBeat);
    let refused = Some(Refusal::Occupied);
    assert_eq!(why(&w, &m, Role::Master, &ask), refused);
    let stay = EventKind::Bumped {
        piece: 1,
        into: Bump::Piece(3),
        pos: p(300, 300),
    };
    assert_eq!(go(&mut w, &m, PLAYER, &ask), [PAID, stay]);
    // o que ele recebe não cita ninguém
    let last = w.lots.last().cloned().unwrap_or_default();
    assert!(!last.contains("esbarrou"), "{last}");
    // à vista, a recusa é também para ele
    let mut w = recovering(&m);
    go(&mut w, &m, Role::Master, &Intent::Place { piece: 3, body });
    assert_eq!(why(&w, &m, PLAYER, &ask), refused);
}

/// Fora da luta, a peça se levanta na hora, sem Ticks.
#[test]
fn out_of_the_fight_it_stands_at_once() {
    let m = map("", "");
    let mut w = World::new(Board::new(&m, centelha_grid::clock::Mode::Pgr), &m);
    let body = down(300, 300, ME);
    go(&mut w, &m, Role::Master, &Intent::Place { piece: 1, body });
    let got = go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    assert_eq!(got, [EventKind::Stood { piece: 1, to: None }]);
}

/// "Completar já" a põe de pé, e a ordem de andar fica para depois.
#[test]
fn completing_stands_it_and_keeps_the_order() {
    let m = map("", "");
    let list = [(1, down(300, 300, ME)), (2, piece(300, 300, FOE))];
    let mut w = world(&m, &list);
    enter(&mut w, &m, 1);
    let order = Order::GoTo {
        dest: p(300, 600),
        speed: 250,
        jump: false,
    };
    let ask = Intent::Order {
        piece: 1,
        order: order.clone(),
    };
    go(&mut w, &m, PLAYER, &ask);
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    let got = go(&mut w, &m, Role::Master, &Intent::Complete { piece: 1 });
    assert_eq!(risen(&got), [(1, true)]);
    assert_eq!(at(&w, 1), (250, 300, true));
    assert_eq!(w.board.clock().phase(1), Some(TimingPhase::Idle));
    assert_eq!(w.board.orders().get(1), Some(&order));
}

/// O desfazer e o refazer, da mesa e da peça, em cada ponto do gesto.
#[test]
fn undoing_and_redoing_bring_it_all_back() {
    let m = map("", "");
    let list = [(1, piece(300, 300, ME)), (2, piece(600, 320, FOE))];
    let mut w = world(&m, &list);
    enter(&mut w, &m, 1);
    let start = w.log.len();
    let mut states = vec![w.board.clone()];
    let steps = [
        Intent::Down { piece: 1 },
        Intent::Reposition {
            piece: 2,
            to: p(300, 320),
        },
        stand(1, Rise::Action),
        Intent::CloseTick,
        Intent::CloseTick,
        Intent::Down { piece: 1 },
        stand(1, Rise::Now),
    ];
    for it in &steps {
        go(&mut w, &m, Role::Master, it);
        states.push(w.board.clone());
    }
    assert_eq!(w.log.len(), start + steps.len());
    let same = |a: &Board, b: &Board| {
        assert_eq!(a.pieces(), b.pieces());
        assert_eq!(a.clock(), b.clock());
    };
    let gm = Role::Master;
    for want in states.iter().rev().skip(1) {
        let h = history(w.base.seq(), &w.log).unwrap_or_default();
        let seq = *h.valid.last().unwrap_or(&0);
        let (events, board) = undo(&w.base, &m, gm, &w.log, seq, None)
            .unwrap_or_else(|e| bad(&format!("{seq}: {e}")));
        same(&board, want);
        w.log.extend(events);
    }
    for want in states.iter().skip(1) {
        let h = history(w.base.seq(), &w.log).unwrap_or_default();
        let seq = *h.undone.last().unwrap_or(&0);
        let (events, board) =
            restore(&w.base, &m, gm, &w.log, seq).unwrap_or_else(|e| bad(&format!("{seq}: {e}")));
        same(&board, want);
        w.board = board;
        w.log.extend(events);
    }
    // só a peça: de volta ao chão, e de pé outra vez no lugar novo
    let up = at(&w, 1);
    let one = |w: &mut World, back: bool| {
        let f = if back { undo_piece } else { redo_piece };
        let (events, board) =
            f(&w.base, &m, gm, &w.log, 1).unwrap_or_else(|e| bad(&format!("{e}")));
        let bytes = board.encode().unwrap_or_default();
        assert_eq!(Board::read(&bytes, &m).as_ref(), Ok(&board));
        w.board = board;
        w.log.extend(events);
    };
    one(&mut w, true);
    assert!(!at(&w, 1).2);
    one(&mut w, false);
    assert_eq!(at(&w, 1), up);
}

/// O evento que não casa com o estado não se aplica.
#[test]
fn a_made_up_event_does_not_apply() {
    let m = map("", "");
    let list = [(1, down(300, 300, ME)), (2, piece(600, 300, FOE))];
    let mut w = world(&m, &list);
    enter(&mut w, &m, 1);
    let refuses = |w: &World, kind: EventKind| {
        let seq = w.board.seq() + 1;
        let got = apply(
            &mut w.board.clone(),
            &m,
            &Event {
                v: kind.version(),
                seq,
                kind,
            },
        );
        assert!(matches!(got, Err(ApplyError::Mismatch)), "{got:?}");
    };
    let to = Some(p(300, 300));
    refuses(&w, EventKind::Downed { piece: 1 });
    refuses(&w, EventKind::Stood { piece: 2, to: None });
    refuses(&w, EventKind::Stood { piece: 1, to });
    let action = Action {
        timing: STAND_TIMING,
        kind: ActionKind::Stand,
    };
    let declare = |piece| EventKind::Clock(ClockEvent::Declare { piece, action });
    refuses(&w, declare(2));
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    let closed = |w: &World, risen: Vec<(u32, bool)>| EventKind::TickClosed {
        tick: w.board.clock().tick(),
        positions: Vec::new(),
        refused: Vec::new(),
        drops: Vec::new(),
        more: TickMore {
            risen,
            ..TickMore::default()
        },
    };
    refuses(&w, closed(&w, vec![(1, true)]));
    close(&mut w, &m);
    refuses(&w, closed(&w, vec![]));
    refuses(&w, closed(&w, vec![(1, true), (2, true)]));
    refuses(&w, closed(&w, vec![(2, true)]));
}

/// Uma pequena e uma grande no mesmo Tick: cada uma procura até onde a sua medida deixa.
#[test]
fn each_searches_its_own_reach() {
    let m = map("", "");
    let big = Piece {
        standing: false,
        ..wide(700, 500, 100)
    };
    let list = [
        (1, down(200, 500, ME)),
        (2, big),
        (3, piece(200, 500, FOE)),
        (4, wide(700, 500, 120)),
    ];
    let mut w = world(&m, &list);
    enter(&mut w, &m, 1);
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    go(&mut w, &m, Role::Master, &stand(2, Rise::Action));
    close(&mut w, &m);
    assert_eq!(risen(&close(&mut w, &m)), [(1, true), (2, true)]);
    assert_eq!((at(&w, 1), at(&w, 2)), ((150, 500, true), (480, 500, true)));
}

/// O JSON dos gestos e dos eventos vai e volta igual.
#[test]
fn the_wire_keeps_them() {
    // a peça é de uma lista ou da outra, e cada lista vem em ordem
    let tick = |rest: &str| {
        let text = format!(
            r#"{{"v":1,"seq":4,"tipo":"tick","tick":2,"posicoes":[],"recusas":[],"saltos":[],{rest}}}"#
        );
        wire::event_from_json(&text).is_ok()
    };
    assert!(tick(r#""levantaram":[1,4],"sem_lugar":[3]"#));
    assert!(!tick(r#""levantaram":[1,4],"sem_lugar":[4]"#));
    assert!(!tick(r#""levantaram":[4,1]"#));
    assert!(!tick(r#""sem_lugar":[]"#));
    for how in [Rise::Action, Rise::OffBeat, Rise::Now] {
        let it = stand(4, how);
        let text = wire::intent_to_json(&it).unwrap_or_default();
        assert_eq!(wire::intent_from_json(&text).as_ref(), Ok(&it), "{text}");
        assert_eq!(it.version(), 2);
    }
    let it = wire::intent_to_json(&Intent::Down { piece: 4 });
    assert_eq!(it.unwrap_or_default(), r#"{"v":2,"tipo":"cair","peca":4}"#);
}

/// O que a peça `id` ocupa não invade ninguém de pé.
fn is_clear(b: &Board, id: u32) -> bool {
    let Some(me) = b.pieces().get(id) else {
        return false;
    };
    b.pieces().iter().all(|(&o, q)| {
        let (dx, dy) = (
            i64::from(q.pos.x() - me.pos.x()),
            i64::from(q.pos.y() - me.pos.y()),
        );
        let far = i64::from(q.radius + me.radius);
        o == id || !q.standing || dx * dx + dy * dy >= far * far
    })
}

type Spot = (i32, i32, bool);

fn arb_spots(n: std::ops::Range<usize>) -> impl Strategy<Value = Vec<Spot>> {
    proptest::collection::vec((40..380_i32, 340..620_i32, any::<bool>()), n)
}

fn table_map() -> Map {
    Map::from_json(table::MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

/// Os três Ticks de se levantar, com as caídas de `w` que `ids` diz.
fn rise_all(w: &mut World, m: &Map, ids: &[u32], extra: &[u32]) {
    for (list, only) in [(ids, false), (extra, true)] {
        for &id in list {
            w.act(m, Role::Master, &stand(id, Rise::Action), only);
        }
    }
    for _ in 0..3 {
        assert!(w.act(m, Role::Master, &Intent::CloseTick, false));
    }
}

fn crowd(m: &Map, spots: &[Spot], ids: impl Fn(u32) -> u32) -> (World, Vec<u32>) {
    let mut list = Vec::new();
    for (&(x, y, up), n) in spots.iter().zip(1..) {
        let owner = if n == 1 { ME } else { FOE };
        let body = Piece {
            standing: up && n > 2,
            ..piece(x, y, owner)
        };
        list.push((ids(n), body));
    }
    // as caídas antes: não se põe ninguém por baixo de quem está de pé, nem duas de pé no mesmo lugar
    list.sort_by_key(|q| q.1.standing);
    let mut up: Vec<Point> = Vec::new();
    list.retain(|(_, q)| {
        let apart = |o: &Point| !near(q.pos, &(o.x(), o.y(), true));
        let fits = !q.standing || up.iter().all(apart);
        if q.standing && fits {
            up.push(q.pos);
        }
        fits
    });
    let fallen = list.iter().filter(|q| !q.1.standing).map(|q| q.0).collect();
    let mut w = world(m, &list);
    enter(&mut w, m, ids(1));
    (w, fallen)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    /// Quem se levanta não fica por cima de ninguém de pé, e os números das peças não mudam os lugares.
    #[test]
    fn nobody_rises_onto_somebody(spots in arb_spots(2..9)) {
        let m = table_map();
        let n = u32::try_from(spots.len()).unwrap_or(0);
        let points: BTreeSet<_> = spots.iter().map(|s| (s.0, s.1)).collect();
        prop_assume!(points.len() == spots.len());
        let (mut a, fallen) = crowd(&m, &spots, |id| id);
        let (mut b, turned) = crowd(&m, &spots, |id| n + 1 - id);
        rise_all(&mut a, &m, &fallen, &[]);
        rise_all(&mut b, &m, &turned, &[]);
        for id in 1..=n {
            prop_assert_eq!(at(&a, id), at(&b, n + 1 - id));
        }
        for id in fallen.into_iter().filter(|&id| at(&a, id).2) {
            prop_assert!(is_clear(&a.board, id), "{}", id);
        }
    }

    /// Dois mundos, que só diferem nas peças que o grupo não vê: se nenhuma ocupa um lugar escolhido, o que ele recebe é igual,
    /// lote a lote. Entre elas, as que também se levantam no mesmo Tick.
    #[test]
    fn the_hidden_change_nothing(
        spots in arb_spots(2..7),
        hidden in arb_spots(1..5),
        far in proptest::collection::vec((560..960_i32, 40..960_i32, any::<bool>()), 0..3),
    ) {
        let m = table_map();
        let (mut a, fallen) = crowd(&m, &spots, |id| id);
        let mut b = a.clone();
        let mut extra = Vec::new();
        let unseen = hidden.iter().map(|h| (h, true)).chain(far.iter().map(|f| (f, false)));
        let mut rolls = Vec::new();
        for ((&(x, y, standing), hide), piece) in unseen.zip(20..) {
            let body = Piece { standing, ..table::piece(x, y, FOE) };
            let it = if hide {
                Intent::PlaceHidden { piece, body }
            } else {
                Intent::Place { piece, body }
            };
            // de pé por cima de outra de pé, ou caída por baixo de uma, não se põe
            if !b.act(&m, Role::Master, &it, true) {
                continue;
            }
            rolls.push((piece, 12, 6));
            if !standing {
                extra.push(piece);
            }
        }
        b.act(&m, Role::Master, &Intent::Initiative { rolls }, true);
        for _ in 0..8 {
            for w in [&mut a, &mut b] {
                prop_assert!(w.act(&m, Role::Master, &Intent::CloseTick, false));
            }
        }
        prop_assert_eq!(&a.lots, &b.lots);
        rise_all(&mut a, &m, &fallen, &[]);
        rise_all(&mut b, &m, &fallen, &extra);
        // só quando o escondido ocupa o lugar escolhido o lugar muda
        let taken = fallen.iter().filter(|&&id| at(&a, id).2).any(|&id| {
            let me = a.board.pieces().get(id).map(|q| q.pos);
            hidden.iter().chain(&far).any(|h| h.2 && me.is_some_and(|q| near(q, h)))
        });
        // e nem então o jogador recebe um lote a mais ou a menos
        prop_assert_eq!(a.lots.len(), b.lots.len());
        if !taken {
            prop_assert_eq!(&a.lots, &b.lots);
            prop_assert_eq!(&a.view, &b.view);
        }
    }
}

fn near(q: Point, h: &Spot) -> bool {
    let (dx, dy) = (i64::from(q.x() - h.0), i64::from(q.y() - h.1));
    dx * dx + dy * dy < 50 * 50
}

/// O objeto que o grupo não vê, entre a peça e o lugar mais perto, não muda o lugar: ele só conta se está nele.
#[test]
fn an_unseen_object_on_the_way_does_not_count() {
    let thing = |x: i32| {
        format!(
            r#"{{"tipo":"cadeira","pontos":[[{x},495],[{},495],[{},505],[{x},505]],"altura":40}}"#,
            x + 4,
            x + 4
        )
    };
    // o grupo é a peça 9, longe e atrás de um muro que tapa; a caída é do Mestre, à vista só para quem mestra
    let shut = r#"{"de":[0,200],"ate":[1000,200],"espessura":10,"tapa":true}"#;
    let list = [
        (1, down(500, 500, FOE)),
        (2, piece(500, 500, FOE)),
        (9, piece(500, 100, ME)),
    ];
    let place = |x: i32| {
        let m = map(shut, &thing(x));
        let mut w = world(&m, &list);
        let seen = centelha_grid::board::view::seen_now(&w.board, &m, Audience::Players);
        assert!(seen.objects.is_empty());
        go(&mut w, &m, Role::Master, &stand(1, Rise::Now));
        at(&w, 1)
    };
    // de quem o grupo não vê, tudo conta
    assert_ne!(place(446), (450, 500, true));
    assert_eq!(place(300), (450, 500, true));
}

/// O objeto mexido no meio e a peça que se levanta: a versão 6 guarda os dois, e volta à 5 quando ela acaba.
#[test]
fn the_snapshot_goes_back_to_what_it_was() {
    let table = r#"{"tipo":"mesa","pontos":[[700,700],[780,700],[780,750],[700,750]],"altura":80}"#;
    let m = map("", table);
    let mut w = world(&m, &[(1, down(300, 300, ME))]);
    enter(&mut w, &m, 1);
    let to = Arranged {
        center: p(600, 600),
        turn: Dir::new(1, 0).unwrap_or_else(|_| bad("rumo")),
        fallen: None,
        left: None,
    };
    let version = |w: &World| w.board.encode().unwrap_or_default()[3];
    let before = version(&w);
    let gm = Role::Master;
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    assert_eq!(version(&w), 6);
    go(&mut w, &m, gm, &Intent::ArrangeObject { id: 0, to });
    assert_eq!(version(&w), 6);
    for _ in 0..3 {
        close(&mut w, &m);
    }
    assert_eq!((before < 5, version(&w)), (true, 5));
    // a 6 sem ninguém se levantando não se lê
    let mut bytes = w.board.encode().unwrap_or_default();
    bytes[3] = 6;
    assert!(Board::read(&bytes, &m).is_err());
}

/// Quem cobre a peça 1 de um lado, e o lugar à esquerda, com um ponto que só o caminho toca.
fn beside_a_dot(me: Owner, hide: bool, dot: bool) -> (i32, i32, bool) {
    let shut = wall((0, 200), (1000, 200)).replace("false", "true");
    let m = map(&shut, "");
    let far = piece(500, 100, ME);
    let mut w = world(
        &m,
        &[(1, down(500, 500, me)), (2, wide(540, 500, 80)), (9, far)],
    );
    if dot {
        let body = wide(455, 522, 1);
        let it = if hide {
            Intent::PlaceHidden { piece: 3, body }
        } else {
            Intent::Place { piece: 3, body }
        };
        go(&mut w, &m, Role::Master, &it);
    }
    go(&mut w, &m, Role::Master, &stand(1, Rise::Now));
    at(&w, 1)
}

/// O escondido que só está no caminho não conta para quem o grupo vê, e conta para quem ele não vê. O que está à vista conta.
#[test]
fn only_the_known_bar_the_way_of_the_known() {
    let place = (435, 500, true);
    assert_eq!(beside_a_dot(ME, true, false), place);
    assert_eq!(beside_a_dot(ME, true, true), place);
    assert_ne!(beside_a_dot(ME, false, true), place);
    assert_ne!(beside_a_dot(FOE, true, true), place);
}

/// Um escondido grande também por cima não aumenta até onde se procura: o grupo saberia dele pelo lugar longe.
#[test]
fn a_hidden_one_on_top_does_not_widen_the_search() {
    // no fundo de uma vala estreita, que só segue para a direita
    let ditch = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[
        {"tipo":"piso","altura":150,"pontos":[[0,0],[1000,0],[1000,495],[0,495]]},
        {"tipo":"piso","altura":150,"pontos":[[0,505],[1000,505],[1000,1000],[0,1000]]},
        {"tipo":"piso","altura":150,"pontos":[[0,495],[497,495],[497,505],[0,505]]}],"beiras":[],"muros":[]}"#;
    let m = Map::from_json(ditch).unwrap_or_else(|e| bad(&format!("{e}")));
    for hidden in [false, true] {
        let mut w = world(&m, &[(1, down(500, 500, ME)), (2, wide(640, 500, 120))]);
        if hidden {
            let body = wide(345, 500, 170);
            let it = Intent::PlaceHidden { piece: 3, body };
            go(&mut w, &m, Role::Master, &it);
        }
        enter(&mut w, &m, 1);
        go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
        close(&mut w, &m);
        assert_eq!(risen(&close(&mut w, &m)), [(1, false)], "{hidden}");
    }
}

/// O objeto que o grupo não vê, no lugar que a peça à vista tomaria: ela não fica nele, nem dentro nem na beira.
#[test]
fn an_unseen_object_in_the_place_still_counts() {
    let shade = wall((0, 300), (490, 300)).replace("false", "true");
    let place = |points: &str| {
        let thing = format!(r#"{{"tipo":"estante","pontos":{points},"altura":200}}"#);
        let m = map(&shade, if points.is_empty() { "" } else { &thing });
        let list = [
            (1, down(500, 500, FOE)),
            (2, wide(540, 500, 77)),
            (9, piece(500, 100, ME)),
        ];
        let mut w = world(&m, &list);
        let seen = centelha_grid::board::view::seen_now(&w.board, &m, Audience::Players);
        assert!(
            seen.pieces.contains(&1) && seen.objects.is_empty(),
            "{seen:?}"
        );
        go(&mut w, &m, Role::Master, &stand(1, Rise::Now));
        at(&w, 1)
    };
    let free = (435, 500, true);
    assert_eq!(place(""), free);
    assert_ne!(place("[[300,460],[461,460],[461,540],[300,540]]"), free);
    assert_ne!(place("[[400,495],[415,495],[415,505],[400,505]]"), free);
}

/// O lugar em que a peça 1, com a 2 por cima, se levanta ao lado da porta `door`, no mapa com `rest`, e tudo o que o jogador recebe.
/// `seen` diz se o grupo vê a porta.
fn beside_door(
    me: Owner,
    (open, secret, rest): (bool, bool, &str),
    seen: bool,
) -> ((i32, i32, bool), String) {
    let door = format!(
        r#"{{"de":[465,450],"ate":[465,550],"espessura":10,"tipo":"porta","estado":"fechada","secreta":{secret},"quem_abre":"todos"}}"#
    );
    let m = map(&format!("{door}{rest}"), "");
    let mut w = World::new(Board::new(&m, centelha_grid::clock::Mode::Pgr), &m);
    if open {
        // antes de haver quem a veja: a secreta se abre sem se revelar
        let it = Intent::Door {
            piece: None,
            wall: 0,
            action: centelha_grid::door::DoorAction::Open,
        };
        go(&mut w, &m, Role::Master, &it);
        let door = w.board.doors().get(0).map(|d| (d.state, d.revealed));
        assert_eq!(door, Some((centelha_grid::map::DoorState::Open, false)));
    }
    let list = [
        (1, down(500, 500, me)),
        (2, piece(500, 500, FOE)),
        (9, piece(500, 100, ME)),
    ];
    for (piece, body) in list {
        go(&mut w, &m, Role::Master, &Intent::Place { piece, body });
    }
    let rolls = list.iter().map(|q| (q.0, 12, 6)).collect();
    go(&mut w, &m, Role::Master, &Intent::Initiative { rolls });
    let now = centelha_grid::board::view::seen_now(&w.board, &m, Audience::Players);
    assert!(now.pieces.is_superset(&BTreeSet::from([1, 2])), "{now:?}");
    assert_eq!(now.doors.contains(&0), seen);
    enter(&mut w, &m, 1);
    let role = if me == ME { PLAYER } else { Role::Master };
    go(&mut w, &m, role, &stand(1, Rise::Action));
    close(&mut w, &m);
    assert_eq!(risen(&close(&mut w, &m)), [(1, true)]);
    let view = centelha_grid::board::view::project(&w.board, &m, Audience::Players, None);
    let pieces: Vec<_> = view.pieces.iter().map(|q| (q.piece, q.pos)).collect();
    (at(&w, 1), format!("{pieces:?}"))
}

/// A secreta aberta que o grupo não conhece é o muro que ele vê: a peça não se levanta do outro lado, e o lugar é o da fechada.
#[test]
fn an_unknown_secret_door_is_a_wall() {
    let free = (450, 500, true);
    for me in [ME, FOE] {
        let shut = beside_door(me, (false, true, ""), false);
        assert_ne!(shut.0, free);
        assert_eq!(beside_door(me, (true, true, ""), false), shut);
    }
    // a comum aberta e à vista deixa passar
    assert_eq!(beside_door(ME, (true, false, ""), true).0, free);
}

/// A porta que o grupo não vê, aberta ou fechada, dá o mesmo lugar.
#[test]
fn a_door_out_of_sight_does_not_tell_its_state() {
    let shade = format!(",{}", wall((300, 300), (486, 300)).replace("false", "true"));
    let place = |open| beside_door(FOE, (open, false, &shade), false);
    assert_eq!(place(true), place(false));
    assert_ne!(place(true).0, (450, 500, true));
}

/// A porta que se fecha no mesmo Tick já barra o lugar do outro lado.
#[test]
fn the_door_shut_in_the_same_tick_counts() {
    let door = |state: &str| {
        format!(
            r#"{{"de":[465,450],"ate":[465,550],"espessura":10,"tipo":"porta","estado":"{state}","secreta":false,"quem_abre":"todos"}}"#
        )
    };
    let m = map(&door("aberta"), "");
    let list = [
        (1, down(500, 500, ME)),
        (2, piece(500, 500, FOE)),
        (3, piece(420, 580, FOE)),
    ];
    let place = |shut: bool| {
        let mut w = world(&m, &list);
        enter(&mut w, &m, 1);
        enter(&mut w, &m, 3);
        let order = Order::Use {
            wall: 0,
            what: centelha_grid::door::DoorUse::Close,
            path: Vec::new(),
            speed: 100,
        };
        if shut {
            go(&mut w, &m, Role::Master, &Intent::Order { piece: 3, order });
        }
        go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
        close(&mut w, &m);
        let kinds = close(&mut w, &m);
        assert_eq!(risen(&kinds), [(1, true)]);
        let EventKind::TickClosed { more, .. } = &kinds[0] else {
            return bad("tick");
        };
        assert_eq!(more.doors.is_empty(), !shut);
        // o caminho até o lugar novo vai no evento
        assert_eq!(
            more.paths[0].1.last().map(|q| q.0),
            w.board.pieces().get(1).map(|q| q.pos)
        );
        at(&w, 1)
    };
    assert_eq!(place(false), (450, 500, true));
    assert_ne!(place(true), (450, 500, true));
}

/// O Mestre a põe de pé no meio da ação, que acaba ali.
#[test]
fn standing_now_ends_the_action() {
    let m = map("", "");
    let mut w = world(&m, &[(1, down(300, 300, ME))]);
    enter(&mut w, &m, 1);
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    go(&mut w, &m, Role::Master, &stand(1, Rise::Now));
    assert_eq!(w.board.clock().action(1), None);
}

/// O `completada` que não diz quem se levantou não se aplica, nem o que derruba um enxame; e de nenhum instantâneo sai uma peça
/// de pé que se levanta.
#[test]
fn what_does_not_fit_is_not_read() {
    let m = map("", "");
    let swarm = Piece {
        swarm: Some(10),
        ..piece(700, 700, FOE)
    };
    let mut w = world(&m, &[(1, down(300, 300, ME)), (2, swarm)]);
    enter(&mut w, &m, 1);
    go(&mut w, &m, PLAYER, &stand(1, Rise::Action));
    let refuses = |kind: EventKind| {
        let seq = w.board.seq() + 1;
        let v = kind.version();
        let got = apply(&mut w.board.clone(), &m, &Event { v, seq, kind });
        assert!(matches!(got, Err(ApplyError::Mismatch)), "{got:?}");
    };
    refuses(EventKind::Downed { piece: 2 });
    refuses(EventKind::Completed {
        piece: 1,
        to: None,
        drops: Vec::new(),
        more: TickMore::default(),
    });
    let bytes = w.board.encode().unwrap_or_default();
    for i in 0..bytes.len() {
        let mut other = bytes.clone();
        other[i] ^= 1;
        let Ok(b) = Board::decode(&other) else {
            continue;
        };
        let up = b.pieces().get(1).is_some_and(|q| q.standing);
        let rising = b.clock().action(1).map(|a| a.kind) == Some(ActionKind::Stand);
        assert!(!(up && rising), "{i}");
    }
}
