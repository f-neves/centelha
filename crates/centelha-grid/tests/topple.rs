//! Tombar um objeto (ADR 0019): quem pode, quanto custa, o que cai, para onde vai quem estava embaixo, e o que o jogador não fica sabendo.

mod table;

use centelha_grid::board::batch::filter;
use centelha_grid::board::objects::{Arranged, ObjectRefusal};
use centelha_grid::board::view::Audience;
use centelha_grid::board::view::{seen_near, seen_now};
use centelha_grid::board::{
    ApplyError, Board, Event, EventKind, Intent, Owner, Piece, Refusal, Rise, Role, TOPPLES_MAX,
    apply, history, restore, undo, undo_piece, validate, wire,
};
use centelha_grid::clock::{Action, ActionKind, ClockEvent, MoveRefusal};
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::{TOPPLE_TIMING, TimingPhase};
use centelha_grid::{Dir, Point, geometry};
use proptest::prelude::*;
use std::fmt::Write as _;
use table::{World, bad, p, piece};

const ME: Owner = Owner::Player(7);
const PLAYER: Role = Role::Player(7);
const FOE: Owner = Owner::Master;

/// Um mapa de 20 m com `muros` e `objetos`.
fn map(walls: &str, objects: &str) -> Map {
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[],"beiras":[],
        "muros":[{walls}],"objetos":[{objects}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

fn wall((x, y): (i32, i32), (w, z): (i32, i32)) -> String {
    format!(r#"{{"de":[{x},{y}],"ate":[{w},{z}],"espessura":10,"tapa":false}}"#)
}

/// Um objeto de `w` por `h`, com o canto em `(x, y)`.
fn thing(kind: &str, (x, y): (i32, i32), (w, h): (i32, i32), tall: i32, more: &str) -> String {
    let (a, b) = (x + w, y + h);
    format!(
        r#"{{"tipo":"{kind}","pontos":[[{x},{y}],[{a},{y}],[{a},{b}],[{x},{b}]],"altura":{tall}{more}}}"#
    )
}

/// A estante de 2 m, com 40 cm no rumo da queda: para leste, cai de x = 1000 a x = 1200, com y de 900 a 1000.
fn shelf(more: &str) -> String {
    thing("estante", (960, 900), (40, 100), 200, more)
}

fn dir(x: i32, y: i32) -> Dir {
    Dir::new(x, y).unwrap_or_else(|_| bad("rumo"))
}

/// A peça `id` tomba para leste o objeto `n` do mapa.
fn push(m: &Map, id: u32, n: usize) -> Intent {
    Intent::Topple {
        piece: id,
        outline: m.objects()[n].outline.clone(),
        to: dir(1, 0),
    }
}

fn pusher(owner: Owner) -> Piece {
    Piece {
        overhead_lift: 60,
        ..piece(930, 950, owner)
    }
}

fn go(w: &mut World, m: &Map, role: Role, i: &Intent) -> Vec<EventKind> {
    let n = w.log.len();
    let asked = validate(&w.board, m, role, i);
    assert!(asked.is_ok(), "{i:?}: {asked:?}");
    assert!(w.act(m, role, i, false));
    // o que se guarda volta igual
    let bytes = w.board.encode().unwrap_or_default();
    assert_eq!(Board::read(&bytes, m).as_ref(), Ok(&w.board));
    for e in &w.log[n..] {
        let text = wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e:?}")));
        assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
    }
    w.log[n..].iter().map(|e| e.kind.clone()).collect()
}

fn close(w: &mut World, m: &Map) -> Vec<EventKind> {
    go(w, m, Role::Master, &Intent::CloseTick)
}

/// As peças `list` na luta, com o Tick em que todas estão livres.
fn world(m: &Map, list: &[(u32, Piece)]) -> World {
    let mut w = World::new(Board::new(m, centelha_grid::clock::Mode::Pgr), m);
    for &(piece, body) in list {
        go(&mut w, m, Role::Master, &Intent::Place { piece, body });
    }
    let rolls = list.iter().map(|q| (q.0, 12, 6)).collect();
    go(&mut w, m, Role::Master, &Intent::Initiative { rolls });
    for _ in 0..30 {
        let free = |q: &(u32, Piece)| w.board.clock().phase(q.0) == Some(TimingPhase::Idle);
        if list.iter().all(free) {
            break;
        }
        close(&mut w, m);
    }
    w
}

fn at(w: &World, id: u32) -> (i32, i32, bool) {
    let q = w.board.pieces().get(id);
    q.map_or((0, 0, false), |q| (q.pos.x(), q.pos.y(), q.standing))
}

fn why(w: &World, m: &Map, role: Role, i: &Intent) -> Option<Refusal> {
    validate(&w.board, m, role, i).err()
}

type Fall = (u32, u32, Vec<(u32, Option<Point>)>, Vec<u32>);

/// As quedas dos eventos: quem, o objeto, os pegos e os sem lugar.
fn falls(kinds: &[EventKind]) -> Vec<Fall> {
    let one = |k: &EventKind| match k {
        EventKind::Toppled {
            piece,
            id,
            caught,
            stuck,
            ..
        } => Some((*piece, *id, caught.clone(), stuck.clone())),
        _ => None,
    };
    kinds.iter().filter_map(one).collect()
}

fn failed(kinds: &[EventKind]) -> Vec<u32> {
    let one = |k: &EventKind| match k {
        EventKind::NotToppled { pieces } => Some(pieces.clone()),
        _ => None,
    };
    kinds.iter().filter_map(one).flatten().collect()
}

/// Pede, fecha os dois Ticks do Preparo e o da Ação: o que o da Ação deu.
fn topple(w: &mut World, m: &Map, role: Role, i: &Intent) -> Vec<EventKind> {
    go(w, m, role, i);
    for _ in 0..2 {
        let kinds = close(w, m);
        assert!(falls(&kinds).is_empty() && failed(&kinds).is_empty());
    }
    close(w, m)
}

/// Dois Ticks de Preparo, o da Ação e um de Recuperação, sem andar nos três primeiros, com a Defesa do ataque comum.
#[test]
fn it_takes_four_ticks_and_falls_in_the_action() {
    let m = map("", &shelf(""));
    let mut w = world(&m, &[(1, pusher(ME)), (2, piece(1100, 950, FOE))]);
    let it = push(&m, 1, 0);
    let got = go(&mut w, &m, PLAYER, &it);
    let action = Action {
        timing: TOPPLE_TIMING,
        kind: ActionKind::Topple(Some((0, dir(1, 0)))),
    };
    assert_eq!(
        got,
        [EventKind::Clock(ClockEvent::Declare { piece: 1, action })]
    );
    let order = Intent::Order {
        piece: 1,
        order: Order::GoTo {
            dest: p(500, 500),
            speed: 100,
            jump: false,
        },
    };
    let mut guard = Vec::new();
    for tick in 0..3 {
        assert_eq!(w.board.encode().unwrap_or_default()[3], 6);
        let refused = Some(Refusal::Move(MoveRefusal::Toppling));
        assert_eq!(why(&w, &m, PLAYER, &order), refused);
        guard.push(w.board.clock().guard(1));
        let kinds = close(&mut w, &m);
        assert_eq!(falls(&kinds).len(), usize::from(tick == 2));
        assert!(matches!(kinds[0], EventKind::TickClosed { .. }));
    }
    guard.push(w.board.clock().guard(1));
    assert_eq!(guard, [Some(-2), Some(-2), Some(-4), Some(-2)]);
    let refused = Some(Refusal::Move(MoveRefusal::Recovery));
    assert_eq!(why(&w, &m, PLAYER, &order), refused);
    close(&mut w, &m);
    assert_eq!(w.board.clock().phase(1), Some(TimingPhase::Idle));
    let s = w.board.objects().standing(&m).next();
    let s = s.unwrap_or_else(|| bad("estante"));
    assert_eq!((s.fallen, s.height), (Some(dir(1, 0)), 40));
    assert_eq!(
        s.outline,
        [p(1000, 900), p(1200, 900), p(1200, 1000), p(1000, 1000)]
    );
    // o lugar livre mais perto: a base encosta no lado, e o empate é do menor y
    assert_eq!(at(&w, 2), (1100, 875, true));
}

#[test]
fn who_may_not_topple() {
    let table = thing("mesa", (300, 300), (100, 60), 80, "");
    let statue = thing("estatua", (500, 300), (60, 60), 200, r#","peso":10"#);
    let m = map("", &[shelf(""), table, statue].join(","));
    let near = |x, y| Piece {
        overhead_lift: 60,
        ..piece(x, y, ME)
    };
    let list = [
        (1, pusher(ME)),
        (2, near(200, 330)),
        (3, near(460, 330)),
        // a borda da base a 1 m e um: longe
        (4, near(834, 950)),
        (
            5,
            Piece {
                pos: p(930, 890),
                ..pusher(FOE)
            },
        ),
    ];
    let mut w = world(&m, &list);
    let not = |w: &World, role, i: &Intent| why(w, &m, role, i);
    assert_eq!(not(&w, PLAYER, &push(&m, 5, 0)), Some(Refusal::NotYours));
    assert_eq!(not(&w, PLAYER, &push(&m, 4, 0)), Some(Refusal::Reach));
    assert_eq!(not(&w, PLAYER, &push(&m, 1, 1)), Some(Refusal::Reach));
    let object = |e| Some(Refusal::Object(e));
    let heavy = object(ObjectRefusal::TooHeavy);
    assert_eq!(not(&w, PLAYER, &push(&m, 3, 2)), heavy);
    let mut other = push(&m, 1, 0);
    if let Intent::Topple { outline, .. } = &mut other {
        outline.pop();
    }
    let unseen = object(ObjectRefusal::NotInSight);
    assert_eq!(not(&w, PLAYER, &other), unseen);
    let action = Action {
        timing: TOPPLE_TIMING,
        kind: ActionKind::Topple(Some((0, dir(1, 0)))),
    };
    let declare = Intent::Declare { piece: 1, action };
    let gesture = Some(Refusal::ToppleByGesture);
    assert_eq!(not(&w, Role::Master, &declare), gesture);
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    // já ocupada
    assert!(matches!(
        not(&w, PLAYER, &push(&m, 1, 0)),
        Some(Refusal::Clock(_))
    ));
    let kinds = topple(&mut w, &m, PLAYER, &push(&m, 2, 1));
    assert_eq!(falls(&kinds)[0].1, 1);
    let mut again = push(&m, 5, 0);
    if let Intent::Topple { outline, .. } = &mut again {
        let s = w.board.objects().standing(&m).next();
        *outline = s.map(|s| s.outline.to_vec()).unwrap_or_default();
    }
    // a 5 está encostada no lugar de antes, e o caído começa a 45 cm dela
    let fallen = object(ObjectRefusal::Fallen);
    assert_eq!(not(&w, Role::Master, &again), fallen);
}

/// Metade do peso contra P, que é o dobro da FAH: 30 kg de FAH tombam 120 kg, e 29 não.
#[test]
fn the_weight_only_shows_at_the_end() {
    let m = map("", &shelf(""));
    for (lift, falls_over) in [(29, false), (30, true), (31, true)] {
        let me = Piece {
            overhead_lift: lift,
            ..pusher(ME)
        };
        let mut w = world(&m, &[(1, me)]);
        let kinds = topple(&mut w, &m, PLAYER, &push(&m, 1, 0));
        assert_eq!(falls(&kinds).len(), usize::from(falls_over), "{lift}");
        assert_eq!(failed(&kinds), if falls_over { vec![] } else { vec![1] });
        close(&mut w, &m);
        assert_eq!(w.board.clock().phase(1), Some(TimingPhase::Idle));
    }
}

/// O muro, a borda e o outro objeto no caminho: não tomba. Só encostar deixa. A secreta aberta e não revelada é muro.
#[test]
fn what_is_in_the_way_holds_it() {
    let door = |secret: bool| {
        format!(
            r#"{{"de":[1100,850],"ate":[1100,1050],"espessura":10,"tipo":"porta","estado":"fechada","secreta":{secret},"quem_abre":"todos"}}"#
        )
    };
    let table = |x| format!(",{}", thing("mesa", (x, 900), (60, 60), 80, ""));
    let tall = |t| thing("estante", (960 + t % 10, 900), (40, 100), t - t % 10, "");
    let cases = [
        (String::new(), String::new(), 200, true),
        (wall((1100, 850), (1100, 1050)), String::new(), 200, false),
        (wall((1200, 850), (1200, 1050)), String::new(), 200, true),
        (wall((1199, 850), (1199, 1050)), String::new(), 200, false),
        (door(false), String::new(), 200, false),
        (String::new(), table(1199), 200, false),
        (String::new(), table(1200), 200, true),
        (String::new(), String::new(), 1000, true),
        (String::new(), String::new(), 1001, false),
    ];
    for (walls, more, height, ok) in cases {
        let m = map(&walls, &(tall(height) + &more));
        let mut w = world(&m, &[(1, pusher(ME))]);
        let kinds = topple(&mut w, &m, PLAYER, &push(&m, 1, 0));
        assert_eq!(!falls(&kinds).is_empty(), ok, "{walls} {more} {height}");
    }
    for secret in [false, true] {
        let m = map(&door(secret), &shelf(""));
        let mut w = World::new(Board::new(&m, centelha_grid::clock::Mode::Pgr), &m);
        let open = Intent::Door {
            piece: None,
            wall: 0,
            action: centelha_grid::door::DoorAction::Open,
        };
        go(&mut w, &m, Role::Master, &open);
        let (piece, body) = (1, pusher(ME));
        go(&mut w, &m, Role::Master, &Intent::Place { piece, body });
        // fora da luta, cai na hora, sem relógio
        let kinds = go(&mut w, &m, PLAYER, &push(&m, 1, 0));
        assert_eq!(kinds.len(), 1);
        assert_eq!(falls(&kinds).is_empty(), secret);
    }
}

/// Dois objetos no mesmo Tick: a peça pega pelos dois muda de lugar uma vez só, para fora de ambos.
#[test]
fn two_falls_move_a_piece_once() {
    let other = thing("estante", (1070, 1105), (100, 40), 200, "");
    let m = map("", &(shelf("") + "," + &other));
    let list = [
        (1, pusher(ME)),
        (
            2,
            Piece {
                overhead_lift: 60,
                ..piece(1120, 1175, ME)
            },
        ),
        (3, piece(1120, 1025, FOE)),
    ];
    // a segunda cai para o norte, de y = 1105 a y = 905, e não cabe com a primeira: só uma cai
    let mut w = world(&m, &list);
    let mut second = push(&m, 2, 1);
    if let Intent::Topple { to, .. } = &mut second {
        *to = dir(0, -1);
    }
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    let kinds = topple(&mut w, &m, PLAYER, &second);
    assert_eq!((falls(&kinds).len(), failed(&kinds)), (1, vec![2]));
    // lado a lado: as duas faixas se encostam em y = 1000, e a peça fica no meio
    let beside = thing("estante", (960, 1000), (40, 100), 200, "");
    let m = map("", &(shelf("") + "," + &beside));
    let list = [
        (1, pusher(ME)),
        (
            2,
            Piece {
                overhead_lift: 60,
                ..piece(930, 1050, ME)
            },
        ),
        (3, piece(1100, 1000, FOE)),
        (4, piece(1100, 920, FOE)),
    ];
    let mut w = world(&m, &list);
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    let kinds = topple(&mut w, &m, PLAYER, &push(&m, 2, 1));
    let got = falls(&kinds);
    assert_eq!(got.len(), 2);
    let (x, y, up) = at(&w, 3);
    assert_eq!(got[0].2.iter().map(|c| c.0).collect::<Vec<_>>(), [3, 4]);
    assert_eq!(got[0].2[0].1, Some(p(x, y)));
    assert_eq!(got[1].2, [(3, None)]);
    assert!(got[1].3.is_empty());
    assert_eq!((x, y, up), (975, 1000, true));
    assert_eq!(at(&w, 4), (1100, 875, true));
}

/// Sem lugar, fica onde está, Caído; o enxame não cai. O lugar é a até 1 m do contorno, e não se atravessa muro para chegar a ele.
#[test]
fn without_room_it_stays_down() {
    // a caixa em volta da faixa, com um lado rente à dobradiça
    let box_of = |d: i32| {
        let (a, b, c, e) = (1000, 900 - d, 1200 + d, 1000 + d);
        let corners = [(a, b), (c, b), (c, e), (a, e), (a, b)];
        let sides: Vec<String> = corners.windows(2).map(|w| wall(w[0], w[1])).collect();
        sides.join(",")
    };
    for (d, room) in [(40, false), (56, true)] {
        let m = map(&box_of(d), &shelf(""));
        let swarm = Piece {
            swarm: Some(24),
            ..piece(1150, 950, FOE)
        };
        let mut w = world(
            &m,
            &[(1, pusher(ME)), (2, piece(1050, 950, ME)), (3, swarm)],
        );
        let kinds = topple(&mut w, &m, PLAYER, &push(&m, 1, 0));
        let got = falls(&kinds);
        assert_eq!(at(&w, 2).2, room, "{d} {:?} {got:?}", at(&w, 2));
        assert!(at(&w, 3).2);
        if !room {
            assert_eq!(at(&w, 2), (1050, 950, false));
            assert!(got[0].3.contains(&2), "{got:?}");
        }
    }
}

/// O Mestre quebra o objeto `id`, com o centro em `center`.
fn wreck(w: &mut World, m: &Map, id: u32, center: Point) {
    let to = Arranged {
        center,
        turn: dir(1, 0),
        fallen: None,
        left: Some(0),
    };
    go(w, m, Role::Master, &Intent::ArrangeObject { id, to });
}

/// O quebrado não se tomba, e os escombros dele não seguram o outro. Quem já não está encostado quando o objeto cairia não o tomba.
#[test]
fn rubble_and_who_has_left() {
    let table = thing("mesa", (1100, 900), (60, 60), 80, "");
    let m = map("", &(shelf("") + "," + &table));
    let mut w = world(&m, &[(1, pusher(ME))]);
    wreck(&mut w, &m, 1, p(1130, 930));
    let kinds = topple(&mut w, &m, PLAYER, &push(&m, 1, 0));
    assert_eq!(falls(&kinds).len(), 1);

    let m = map("", &shelf(""));
    let mut w = world(&m, &[(1, pusher(ME))]);
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    let (piece, to) = (1, p(500, 500));
    go(&mut w, &m, Role::Master, &Intent::Reposition { piece, to });
    close(&mut w, &m);
    close(&mut w, &m);
    assert_eq!(failed(&close(&mut w, &m)), [1]);

    let mut w = world(&m, &[(1, pusher(ME))]);
    wreck(&mut w, &m, 0, p(980, 950));
    let broken = Some(Refusal::Object(ObjectRefusal::Broken));
    assert_eq!(why(&w, &m, PLAYER, &push(&m, 1, 0)), broken);
}

/// Quem ainda vai sair não toma o lugar de quem escolhe primeiro; quem já saiu, toma.
#[test]
fn they_choose_one_after_the_other() {
    let m = map("", &shelf(""));
    let list = [
        (1, pusher(ME)),
        (2, piece(1095, 950, ME)),
        (3, piece(1100, 880, ME)),
    ];
    let mut w = world(&m, &list);
    let kinds = topple(&mut w, &m, PLAYER, &push(&m, 1, 0));
    assert_eq!(falls(&kinds)[0].2.len(), 2);
    assert_eq!(at(&w, 2), (1095, 875, true));
    let (x, y, up) = at(&w, 3);
    assert!(up);
    assert!(geometry::dist2(p(x, y), p(1095, 875)) >= 2500, "{x} {y}");
}

/// Com duas fileiras de gente em volta, há lugar a menos de 1 m do contorno; com três, só mais longe, e a peça fica embaixo.
#[test]
fn the_place_is_within_a_meter() {
    let m = map(&wall((1000, 600), (1000, 1300)), &shelf(""));
    for (rows, room) in [(2, true), (3, false)] {
        let mut list = vec![(1, pusher(ME)), (2, piece(1100, 950, ME))];
        let mut put = |x, y| {
            let id = u32::try_from(list.len()).unwrap_or(0) + 1;
            list.push((id, piece(x, y, FOE)));
        };
        for k in 0..rows {
            for i in 0..4 + rows {
                put(1031 + 50 * i, 874 - 50 * k);
                put(1031 + 50 * i, 1026 + 50 * k);
            }
            put(1231 + 50 * k, 925);
            put(1231 + 50 * k, 975);
        }
        let mut w = world(&m, &list);
        let kinds = topple(&mut w, &m, PLAYER, &push(&m, 1, 0));
        assert_eq!(falls(&kinds)[0].2.len(), 1);
        let (_, y, up) = at(&w, 2);
        assert_eq!((up, y != 950), (room, room), "{rows} {:?}", at(&w, 2));
    }
}

/// O completar derruba já, e a ordem de movimento fica.
#[test]
fn completing_drops_it_now() {
    let m = map("", &shelf(""));
    let mut w = world(&m, &[(1, pusher(ME)), (2, piece(1100, 950, FOE))]);
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    let kinds = go(&mut w, &m, Role::Master, &Intent::Complete { piece: 1 });
    assert!(matches!(kinds[0], EventKind::Completed { .. }));
    assert_eq!(falls(&kinds).len(), 1);
    assert_eq!(w.board.clock().phase(1), Some(TimingPhase::Idle));
    // na Recuperação, já caiu: completar só acaba a ação
    let mut w = world(&m, &[(1, pusher(ME))]);
    topple(&mut w, &m, PLAYER, &push(&m, 1, 0));
    let kinds = go(&mut w, &m, Role::Master, &Intent::Complete { piece: 1 });
    assert_eq!(kinds.len(), 1);
}

/// O desfazer do Tick leva a queda, e o refazer a devolve. O da peça que saiu de baixo é o mesmo gesto do Tick.
#[test]
fn undoing_the_tick_undoes_the_fall() {
    let m = map("", &shelf(""));
    let mut w = world(&m, &[(1, pusher(ME)), (2, piece(1100, 950, ME))]);
    let base = Board::new(&m, centelha_grid::clock::Mode::Pgr);
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    close(&mut w, &m);
    close(&mut w, &m);
    let before = w.board.clone();
    let kinds = close(&mut w, &m);
    let last = w.board.seq();
    let first = last + 1 - kinds.len() as u64;
    let (events, back) = undo(&base, &m, Role::Master, &w.log, first, Some(last))
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(events.len(), kinds.len());
    assert_eq!(back.objects(), before.objects());
    assert_eq!(back.pieces(), before.pieces());
    assert_eq!(back.clock(), before.clock());
    let mut log = w.log.clone();
    log.extend(events);
    let undone = history(0, &log)
        .unwrap_or_else(|e| bad(&format!("{e}")))
        .undone;
    let top = undone.last().copied().unwrap_or(0);
    let (again, redone) =
        restore(&base, &m, Role::Master, &log, top).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(again.len(), kinds.len());
    assert_eq!(redone.objects(), w.board.objects());
    assert_eq!(redone.pieces(), w.board.pieces());
    // só a peça: o objeto está no lugar dela. Com ele de pé de novo, ela volta para onde estava antes do Tick, e ele fica
    let blocked = undo_piece(&base, &m, Role::Master, &w.log, 2);
    assert_eq!(blocked.err(), Some(Refusal::Occupied));
    let to = Arranged {
        center: p(980, 950),
        turn: dir(1, 0),
        fallen: None,
        left: None,
    };
    go(
        &mut w,
        &m,
        Role::Master,
        &Intent::ArrangeObject { id: 0, to },
    );
    let (_, one) =
        undo_piece(&base, &m, Role::Master, &w.log, 2).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(one.pieces().get(2), before.pieces().get(2));
    assert_eq!(one.clock().piece(2), before.clock().piece(2));
    assert_eq!(one.objects(), w.board.objects());
}

/// Quem se levanta no mesmo Tick já está de pé quando o objeto cai, e sai de baixo de pé.
#[test]
fn it_falls_after_who_stands_up() {
    let m = map("", &shelf(""));
    let lying = Piece {
        standing: false,
        ..piece(1100, 950, FOE)
    };
    let mut w = world(&m, &[(1, pusher(ME)), (2, lying)]);
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    close(&mut w, &m);
    let up = Intent::Stand {
        piece: 2,
        how: Rise::Action,
    };
    go(&mut w, &m, Role::Master, &up);
    close(&mut w, &m);
    let kinds = close(&mut w, &m);
    assert_eq!(falls(&kinds)[0].2.len(), 1);
    assert_eq!(at(&w, 2), (1100, 875, true));
}

/// O jogador conta só as peças de jogador: 32 delas tombando, e a seguinte recusa; o Mestre tem as dele à parte.
#[test]
fn there_is_a_limit_on_each_side() {
    let mut list = String::new();
    for i in 0..34 {
        let _ = write!(
            list,
            "{}{}",
            if i > 0 { "," } else { "" },
            thing(
                "cadeira",
                (100 + (i % 17) * 100, 300 + (i / 17) * 600),
                (40, 40),
                90,
                ""
            )
        );
    }
    let m = map("", &list);
    let limit = u32::try_from(TOPPLES_MAX).unwrap_or(0);
    let mut all = Vec::new();
    for i in 0..34_i32 {
        let (x, y) = (120 + (i % 17) * 100, 275 + (i / 17) * 600);
        for (k, owner) in [(1, ME), (101, FOE)] {
            let y = if k == 1 { y } else { y + 90 };
            let body = Piece {
                radius: 20,
                ..piece(x, y, owner)
            };
            all.push((k + u32::try_from(i).unwrap_or(0), body));
        }
    }
    all.sort_by_key(|q| q.0);
    let mut w = world(&m, &all);
    for (k, role) in [(101, Role::Master), (1, PLAYER)] {
        for i in 0..34 {
            let it = push(&m, k + i, usize::try_from(i).unwrap_or(0));
            if i < limit {
                go(&mut w, &m, role, &it);
            } else {
                assert_eq!(why(&w, &m, role, &it), Some(Refusal::ManyTopples));
            }
        }
    }
    close(&mut w, &m);
    close(&mut w, &m);
    let kinds = close(&mut w, &m);
    assert_eq!(falls(&kinds).len() + failed(&kinds).len(), 2 * TOPPLES_MAX);
}

/// O que não casa com o estado não se aplica.
#[test]
fn what_does_not_fit_is_not_applied() {
    let m = map("", &shelf(""));
    let mut w = world(&m, &[(1, pusher(ME)), (2, piece(1100, 950, FOE))]);
    go(&mut w, &m, PLAYER, &push(&m, 1, 0));
    close(&mut w, &m);
    close(&mut w, &m);
    let before = w.board.clone();
    let kinds = close(&mut w, &m);
    let fall = kinds[1].clone();
    let fits = |b: &Board, kind: &EventKind| {
        let (v, seq) = (kind.version(), b.seq() + 1);
        let kind = kind.clone();
        let mut b = b.clone();
        let was = b.clone();
        let got = apply(&mut b, &m, &Event { v, seq, kind });
        if got.is_err() {
            assert_eq!(got, Err(ApplyError::Mismatch));
            assert_eq!(b, was);
        }
        got.is_ok()
    };
    assert!(fits(&before, &fall));
    // já caiu
    assert!(!fits(&w.board, &fall));
    let with = |f: &dyn Fn(&mut EventKind)| {
        let mut k = fall.clone();
        f(&mut k);
        k
    };
    let change = |k: &mut EventKind, what: u8| {
        if let EventKind::Toppled {
            piece,
            id,
            pose,
            caught,
            stuck,
        } = k
        {
            match what {
                0 => *piece = 99,
                1 => *id = 5,
                2 => pose.fallen = None,
                3 => caught.push((99, None)),
                4 => caught.insert(0, caught[0]),
                5 => stuck.push(2),
                6 => stuck.push(1),
                7 => {
                    caught[0].1 = None;
                    *stuck = vec![2, 2];
                }
                _ => pose.outline = vec![p(1990, 0), p(2010, 0), p(2010, 10)],
            }
        }
    };
    for what in 0..9 {
        assert!(!fits(&before, &with(&|k| change(k, what))), "{what}");
    }
    for pieces in [vec![], vec![2, 1], vec![1, 1], vec![99]] {
        assert!(!fits(&before, &EventKind::NotToppled { pieces }));
    }
    assert!(fits(&before, &EventKind::NotToppled { pieces: vec![1, 2] }));
}

/// Tudo o que o grupo recebe: a vista de cada Tick, com as mensagens.
fn told(m: &Map, list: &[(u32, Piece)], hide: &[u32], it: &Intent) -> (Vec<String>, World) {
    let mut w = world(m, list);
    for &piece in hide {
        go(
            &mut w,
            m,
            Role::Master,
            &Intent::Hide { piece, mark: false },
        );
    }
    let mut out = Vec::new();
    let mut last = None;
    let mut see = |w: &World, from: usize| {
        let news = &w.log[from..];
        let (batch, v) = filter(last.as_ref(), &w.board, m, Audience::Players, news);
        if let Some(b) = &batch {
            out.push(format!("{b:?}"));
        }
        out.push(wire::view_to_json(&v).unwrap_or_default());
        last = Some(v);
    };
    let n = w.log.len();
    see(&w, n);
    let n = w.log.len();
    go(&mut w, m, PLAYER, it);
    see(&w, n);
    for _ in 0..5 {
        let n = w.log.len();
        close(&mut w, m);
        see(&w, n);
    }
    (out, w)
}

/// A vista traz a ação sem o objeto, e o que não cai não diz por quê.
#[test]
fn the_player_does_not_hear_why() {
    let light = map("", &shelf(""));
    let heavy = map("", &shelf(r#","peso":2000"#));
    let list = [(1, pusher(ME)), (2, piece(400, 400, FOE))];
    let it = push(&light, 1, 0);
    let (seen, w) = told(&heavy, &list, &[], &it);
    assert!(seen.iter().any(|t| t.contains(r#""tipo":"tombar"}"#)));
    assert!(seen.iter().all(|t| !t.contains("Topple(Some")));
    assert!(seen.iter().all(|t| !t.contains("NotToppled")));
    assert_eq!(at(&w, 1), (930, 950, true));
    // o fraco e o pesado: o mesmo, menos a FAH, que a vista não traz
    let mut weak = list;
    weak[0].1.overhead_lift = 1;
    let (other, _) = told(&light, &weak, &[], &it);
    assert_eq!(seen, other);
    let (fell, _) = told(&light, &list, &[], &it);
    assert_ne!(seen, fell);
    assert!(fell.iter().all(|t| !t.contains("Toppled")));
}

/// A escondida sob a faixa ou fora dela não muda nada do que o grupo recebe, se não toma o lugar escolhido; e sai do lugar escondida.
#[test]
fn a_hidden_piece_changes_nothing() {
    let m = map("", &shelf(""));
    let it = push(&m, 1, 0);
    let list = |hidden: Option<(i32, i32)>| {
        // a 4 vê a vítima do outro lado da estante
        let mut l = vec![
            (1, pusher(ME)),
            (3, piece(1100, 950, FOE)),
            (4, piece(1500, 950, ME)),
        ];
        // de número menor que o da vista, para a ordem do número não a favorecer
        l.extend(hidden.map(|(x, y)| (2, piece(x, y, FOE))));
        l.sort_by_key(|q| q.0);
        l
    };
    let (none, _) = told(&m, &list(None), &[], &it);
    for (at_, moves) in [
        ((1045, 950), true),
        ((1160, 960), true),
        ((1100, 1040), false),
    ] {
        let (seen, w) = told(&m, &list(Some(at_)), &[2], &it);
        assert_eq!(seen, none, "{at_:?}");
        let (x, y, up) = at(&w, 2);
        assert!(up);
        assert_eq!((x, y) != at_, moves, "{at_:?}");
        // a vista está no lugar de sempre, e a escondida achou outro
        assert_eq!(at(&w, 3), (1100, 875, true));
    }
    // no lugar escolhido: só a posição final muda
    let (seen, w) = told(&m, &list(Some((1100, 870))), &[2], &it);
    assert_ne!(seen, none);
    assert_ne!(at(&w, 3), (1100, 875, true));
}

/// Quem sai de baixo não atravessa a secreta aberta que o grupo não conhece: o lugar é o de quando ela está fechada.
#[test]
fn the_way_out_does_not_tell_a_secret_door() {
    let place = |open: bool, secret: bool| {
        let door = format!(
            r#"{{"de":[1000,890],"ate":[1200,890],"espessura":2,"tipo":"porta","estado":"fechada","secreta":{secret},"quem_abre":"todos"}}"#
        );
        let m = map(&door, &shelf(""));
        let mut w = World::new(Board::new(&m, centelha_grid::clock::Mode::Pgr), &m);
        if open {
            let it = Intent::Door {
                piece: None,
                wall: 0,
                action: centelha_grid::door::DoorAction::Open,
            };
            go(&mut w, &m, Role::Master, &it);
        }
        for (piece, body) in [
            (1, pusher(ME)),
            (2, piece(1100, 940, FOE)),
            (3, piece(1500, 950, ME)),
        ] {
            go(&mut w, &m, Role::Master, &Intent::Place { piece, body });
        }
        go(&mut w, &m, PLAYER, &push(&m, 1, 0));
        at(&w, 2)
    };
    assert_eq!(place(true, true), place(false, true));
    assert_eq!(place(false, true), place(false, false));
    assert_eq!(place(true, false), (1100, 875, true));
    assert_ne!(place(true, true), (1100, 875, true));
}

/// Um retângulo de lados `w` por `h` girado, com o canto em `(x, y)`.
fn turned((x, y): (i32, i32), (w, h): (i32, i32), (dx, dy): (i32, i32)) -> String {
    let len = i32::try_from(i64::from(dx * dx + dy * dy).isqrt())
        .unwrap_or(1)
        .max(1);
    let at = |a: i32, b: i32| {
        let q = (x + (a * dx - b * dy) / len, y + (a * dy + b * dx) / len);
        format!("[{},{}]", q.0, q.1)
    };
    [at(0, 0), at(w, 0), at(w, h), at(0, h)].join(",")
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// Perguntar só do que está perto dá, para isso, a resposta de perguntar de tudo: as peças, as portas e os objetos.
    #[test]
    fn asking_near_answers_the_same(
        things in prop::collection::vec(
            ((600_i32..1400, 600_i32..1400), (20_i32..160, 20_i32..160), (-9_i32..10, 1_i32..10), 40_i32..260, 0_usize..5), 1..40),
        pieces in prop::collection::vec((50_i32..1950, 50_i32..1950, any::<bool>()), 2..24),
        doors in prop::collection::vec((100_i32..1800, 100_i32..1900, any::<bool>()), 0..5),
        near in prop::collection::vec((300_i32..1700, 300_i32..1700, 1_i32..200), 1..3),
    ) {
        let kinds = ["estante", "mesa", "caixote", "barril", "cadeira"];
        let list: Vec<String> = things.iter().map(|&(c, s, d, tall, k)| {
            let kind = kinds[k];
            format!(r#"{{"tipo":"{kind}","pontos":[{}],"altura":{tall}}}"#, turned(c, s, d))
        }).collect();
        let walls: Vec<String> = doors.iter().map(|&(x, y, open)| {
            let state = if open { "aberta" } else { "fechada" };
            format!(r#"{{"de":[{x},{y}],"ate":[{},{y}],"espessura":10,"tipo":"porta","estado":"{state}","secreta":false,"quem_abre":"todos"}}"#, x + 100)
        }).collect();
        let m = map(&walls.join(","), &list.join(","));
        let mut b = Board::new(&m, centelha_grid::clock::Mode::Pgr);
        for (id, &(x, y, mine)) in (1..).zip(&pieces) {
            let body = piece(x, y, if mine { ME } else { FOE });
            let place = Intent::Place { piece: id, body };
            for e in validate(&b, &m, Role::Master, &place).unwrap_or_default() {
                prop_assert_eq!(apply(&mut b, &m, &e), Ok(()));
            }
        }
        let near: Vec<(Point, i32)> = near.iter().map(|&(x, y, r)| (p(x, y), r)).collect();
        let whole = seen_now(&b, &m, Audience::Players);
        let some = seen_near(&b, &m, Audience::Players, &near);
        let touches = |q: Point, r: i32| near.iter().any(|&(c, d)| {
            geometry::dist2(c, q) <= i64::from(d + r).pow(2)
        });
        for (id, q) in b.pieces().iter() {
            if touches(q.pos, q.radius) {
                prop_assert_eq!(whole.pieces.contains(id), some.pieces.contains(id), "peça {}", id);
            }
        }
        for s in b.objects().standing(&m) {
            if s.outline.iter().any(|&q| touches(q, 0)) {
                prop_assert_eq!(whole.objects.contains(&s.id), some.objects.contains(&s.id), "objeto {}", s.id);
            }
        }
        for (wall, &(x, y, _)) in doors.iter().enumerate() {
            if touches(p(x, y), 0) || touches(p(x + 100, y), 0) || touches(p(x + 50, y), 0) {
                prop_assert_eq!(whole.doors.contains(&wall), some.doors.contains(&wall), "porta {}", wall);
            }
        }
    }
}
