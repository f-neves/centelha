//! O lote da vista (ADR 0018, fatia b): a diferença, a narração, o lote nulo, a vista inteira, o JSON estrito do
//! lote e as chamadas `filter` e `apply_batch`. A prova central: aplicar o lote à vista anterior dá a vista nova,
//! byte a byte, tanto para duas vistas quaisquer quanto ao longo de uma partida sorteada. E a do vazamento: o que o
//! Mestre faz longe da vista não deixa lote, e não muda um byte do lote seguinte.

use centelha_grid::board::batch::{
    BatchError, Change, ViewBatch, apply_batch, canonical, diff, filter, narrate,
};
use centelha_grid::board::number::{Key, renumber_batch, renumber_view, to_audience};
use centelha_grid::board::view::{
    Audience, KnownDoor, LastSeen, Own, SeenPiece, SeenVitals, View, project,
};
use centelha_grid::board::wire::{
    self, WireError, batch_from_json, batch_to_json, event_to_json, view_hash_text, view_to_json,
};
use centelha_grid::board::{
    Board, Entering, Event, EventKind, Intent, Owner, Piece, Role, TickMore, apply, undo, validate,
};
use centelha_grid::clock::{
    Action, ActionKind, ClockEvent, DeclareKey, Entry, Mode, MoveRefusal, Pace, PieceClock,
};
use centelha_grid::door::{DoorAction, Wear};
use centelha_grid::ground::{JumpDown, Support};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::timing::{Timing, TimingPhase};
use centelha_grid::wounds::Wounds;
use centelha_grid::{Dir, Point};
use proptest::prelude::*;
use serde_json::Value;
use std::collections::BTreeSet;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn dir(x: i32, y: i32) -> Dir {
    Dir::new(x, y).unwrap_or_else(|_| bad("direção"))
}

/// A sala: a parede em x = 500 com o muro comum (0) de y 0 a 400, a porta comum fechada (1) de 400 a 500, a
/// secreta fechada (2) de 500 a 600 e o muro comum (3) de 600 a 1.000; e uma parede de lado (4), de (0, 300) a
/// (480, 300), que tapa a vista do canto de cima.
const ROOM: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}],
        "muros": [{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
        {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"},
        {"de": [500, 500], "ate": [500, 600], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "todos"},
        {"de": [500, 600], "ate": [500, 1000], "espessura": 10, "tapa": true},
        {"de": [0, 300], "ate": [480, 300], "espessura": 10, "tapa": true}], "beiras": []}"#;

fn room() -> Map {
    Map::from_json(ROOM).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// A sala com um muro (5) em x = 380 que tapa o vão da secreta a quem está em (200, 550).
fn behind_a_screen() -> Map {
    let screen =
        r#"{"de": [380, 510], "ate": [380, 590], "espessura": 10, "tapa": true}], "beiras""#;
    let text = ROOM.replacen(r#"], "beiras""#, &format!(", {screen}"), 1);
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

fn piece(x: i32, y: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, y),
        radius: 25,
        facing: dir(1, 0),
        standing: true,
        side: u32::from(owner == Owner::Master),
        overhead_lift: 10,
        reach: 100,
        height: 170,
        support: Support::Biped,
        owner,
        pace: Pace {
            movement_cm: 250,
            dash_cm: 600,
            run_cm: 900,
        },
        key: Some(DeclareKey {
            initiative: 0,
            wits: 3,
            alertness: 2,
            dexterity: 4,
            roll: 0,
        }),
        swarm: None,
    }
}

fn strike() -> Action {
    Action {
        timing: Timing::new(2, 1, 2).unwrap_or_else(|_| bad("régua")),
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

/// Valida e aplica: os eventos da intenção.
fn act(b: &mut Board, m: &Map, role: Role, intent: &Intent) -> Vec<Event> {
    let events =
        validate(b, m, role, intent).unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
    events
}

fn master(b: &mut Board, m: &Map, intent: &Intent) -> Vec<Event> {
    act(b, m, Role::Master, intent)
}

fn to(b: &mut Board, m: &Map, id: u32, x: i32, y: i32) -> Vec<Event> {
    master(
        b,
        m,
        &Intent::Reposition {
            piece: id,
            to: p(x, y),
        },
    )
}

fn door(b: &mut Board, m: &Map, wall: usize, action: DoorAction) -> Vec<Event> {
    master(
        b,
        m,
        &Intent::Door {
            piece: None,
            wall,
            action,
        },
    )
}

fn view(b: &Board, m: &Map, before: Option<&View>) -> View {
    project(b, m, Audience::Players, before)
}

fn json(v: &View) -> String {
    view_to_json(v).unwrap_or_else(|e| bad(&format!("{e}")))
}

/// A chave de teste do combate.
const KEY: &str = "000102030405060708090a0b0c0d0e0f";

fn key() -> Key {
    Key::from_hex(KEY).unwrap_or_else(|| bad("chave"))
}

/// A vista nos números da audiência, pela chave de teste.
fn aud(v: &View) -> View {
    let k = key();
    renumber_view(v, &|id| to_audience(&k, Audience::Players, id))
}

/// O lote nos números da audiência, pela chave de teste.
fn aud_batch(b: &ViewBatch) -> ViewBatch {
    let k = key();
    renumber_batch(b, &|id| to_audience(&k, Audience::Players, id))
}

/// Os números de peça do texto JSON: os valores inteiros das chaves `peca` e `alvo`, em qualquer nível.
fn piece_numbers(text: &str) -> BTreeSet<u64> {
    fn walk(v: &Value, out: &mut BTreeSet<u64>) {
        match v {
            Value::Object(o) => {
                for (k, x) in o {
                    if let (true, Some(n)) = (k == "peca" || k == "alvo", x.as_u64()) {
                        out.insert(n);
                    }
                    walk(x, out);
                }
            }
            Value::Array(a) => {
                for x in a {
                    walk(x, out);
                }
            }
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    if !text.is_empty() {
        let v: Value = serde_json::from_str(text).unwrap_or_else(|e| bad(&format!("{e}: {text}")));
        walk(&v, &mut out);
    }
    out
}

fn batch_json(b: &ViewBatch) -> String {
    batch_to_json(b).unwrap_or_else(|e| bad(&format!("{e}")))
}

/// O lote, com a prova central conferida: aplicado à vista anterior, dá a vista nova, byte a byte.
fn step(prev: &View, b: &Board, m: &Map, events: &[Event]) -> (Option<ViewBatch>, View) {
    let (batch, new) = filter(Some(prev), b, m, Audience::Players, events);
    assert_eq!(new, view(b, m, Some(prev)));
    match &batch {
        Some(lot) => {
            let got = apply_batch(prev, lot).unwrap_or_else(|e| bad(&format!("{e}")));
            assert_eq!(json(&got), json(&new));
            assert_eq!(got.hash(), new.hash());
        }
        None => assert_eq!(json(prev), json(&new)),
    }
    (batch, new)
}

fn narration(b: &Option<ViewBatch>) -> Vec<EventKind> {
    match b {
        Some(ViewBatch::Diff { narration, .. }) => narration.clone(),
        _ => Vec::new(),
    }
}

fn changes(b: &Option<ViewBatch>) -> Vec<Change> {
    match b {
        Some(ViewBatch::Diff { changes, .. }) => changes.clone(),
        _ => Vec::new(),
    }
}

/// O que o grupo recebe quando a peça sai do vão.
#[derive(Debug, PartialEq)]
struct Way {
    end: Option<Point>,
    seen: bool,
    lot: String,
    view: String,
}

/// A peça 3, do Mestre, começa em `at`, no vão da secreta aberta que ninguém revelou e que o grupo não vê, e vai a `to`
/// num Tick da luta ou fora dela; sem `at`, não há peça 3. `None` se o Mestre não a pode mandar para lá.
fn out_of_the_gap(at: Option<(i32, i32)>, to: (i32, i32), fight: bool) -> Option<Way> {
    let m = behind_a_screen();
    let mut b = Board::new(&m, Mode::Pgr);
    door(&mut b, &m, 2, DoorAction::Open);
    let pieces = [
        Some((1, (200, 550), Owner::Player(7))),
        at.map(|q| (3, q, Owner::Master)),
    ];
    for (id, (x, y), owner) in pieces.into_iter().flatten() {
        let body = piece(x, y, owner);
        master(&mut b, &m, &Intent::Place { piece: id, body });
    }
    if fight {
        let rolls = ids_of(&b).into_iter().map(|id| (id, 12, 0)).collect();
        master(&mut b, &m, &Intent::Initiative { rolls });
    }
    assert_eq!(b.doors().get(2).map(|d| d.revealed), Some(false));
    let prev = view(&b, &m, None);
    assert_eq!(ids(&prev), [1]);
    let mut events = Vec::new();
    if let (Some((ax, ay)), false) = (at, fight) {
        let route = vec![p(ax, ay), p(to.0, to.1)];
        let intent = Intent::Move {
            piece: 3,
            route,
            expect: p(ax, ay),
        };
        validate(&b, &m, Role::Master, &intent).ok()?;
        events = master(&mut b, &m, &intent);
    }
    if fight {
        if at.is_some() {
            let order = Order::GoTo {
                dest: p(to.0, to.1),
                speed: 250,
                jump: false,
            };
            master(&mut b, &m, &Intent::Order { piece: 3, order });
        }
        events = master(&mut b, &m, &Intent::CloseTick);
    }
    let (lot, new) = step(&prev, &b, &m, &events);
    // só a porta comum
    assert_eq!(new.doors.len(), 1, "{:?}", new.doors);
    Some(Way {
        end: b.pieces().get(3).map(|q| q.pos),
        seen: ids(&new).contains(&3),
        lot: lot.as_ref().map(batch_json).unwrap_or_default(),
        view: json(&new),
    })
}

fn ids_of(b: &Board) -> Vec<u32> {
    b.pieces().iter().map(|(&id, _)| id).collect()
}

// as cenas do sorteio de baixo acontecem: a peça aparece de um lado e não aparece do outro
#[test]
fn the_ways_out_of_the_secret_gap() {
    for fight in [false, true] {
        for (to, seen) in [((410, 460), true), ((600, 550), false), ((440, 550), false)] {
            let way = out_of_the_gap(Some((500, 550)), to, fight).unwrap_or_else(|| bad("rota"));
            assert_eq!((way.end, way.seen), (Some(p(to.0, to.1)), seen), "{fight}");
        }
    }
}

/// A sala com o jogador 7 (peça 1) diante da porta comum, o jogador 8 (peça 2) embaixo, o NPC 3 do outro lado da
/// porta, o NPC 4 longe da vista do outro lado e o NPC 5 atrás da parede de lado.
fn table() -> (Map, Board) {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    for (id, x, y, owner) in [
        (1, 300, 450, Owner::Player(7)),
        (2, 300, 800, Owner::Player(8)),
        (3, 700, 450, Owner::Master),
        (4, 800, 150, Owner::Master),
        (5, 300, 150, Owner::Master),
    ] {
        master(
            &mut b,
            &m,
            &Intent::Place {
                piece: id,
                body: piece(x, y, owner),
            },
        );
    }
    (m, b)
}

fn ids(v: &View) -> Vec<u32> {
    v.pieces.iter().map(|q| q.piece).collect()
}

// ---------------------------------------------------------------------------------------------------------------
// À mão

/// Esconder e mostrar (ADR 0018, fatia d2): a peça escondida à vista some, com a marca só se o Mestre escolheu; a
/// mostrada volta pela regra da visão; a escondida longe da vista mantém a marca que havia; a posta escondida nunca
/// aparece. Nada disso é narrado.
#[test]
fn the_hide_and_the_mark() {
    let (m, mut b) = table();
    door(&mut b, &m, 1, DoorAction::Open);
    let mut prev = view(&b, &m, None);
    assert!(ids(&prev).contains(&3));
    let hide = |piece, mark| Intent::Hide { piece, mark };
    let go = |b: &mut Board, intent: &Intent, prev: &mut View| {
        let events = master(b, &m, intent);
        let (lot, new) = step(prev, b, &m, &events);
        assert!(narration(&lot).is_empty());
        *prev = new;
        lot
    };
    let tick = prev.tick;
    let seen = |id: u32| SeenPiece {
        own: None,
        ..view(&b, &m, None)
            .pieces
            .into_iter()
            .find(|q| q.piece == id)
            .unwrap_or_else(|| bad("peça"))
    };
    let three = seen(3);
    let lot = go(&mut b, &hide(3, true), &mut prev);
    assert_eq!(
        changes(&lot),
        vec![
            Change::Vanished(3),
            Change::Marked(LastSeen {
                piece: 3,
                pos: p(700, 450),
                tick,
                hold: None,
            })
        ]
    );
    let lot = go(&mut b, &Intent::Show { piece: 3 }, &mut prev);
    assert_eq!(
        changes(&lot),
        vec![Change::Appeared(three.clone()), Change::Unmarked(3)]
    );
    let lot = go(&mut b, &hide(3, false), &mut prev);
    assert_eq!(changes(&lot), vec![Change::Vanished(3)]);
    assert!(prev.marks.is_empty());
    let lot = go(&mut b, &Intent::Show { piece: 3 }, &mut prev);
    assert_eq!(changes(&lot), vec![Change::Appeared(three)]);
    // longe da vista: a marca da saída fica, com ou sem a marca da escondida, e mostrar não muda nada
    let lot = go(
        &mut b,
        &Intent::Door {
            piece: None,
            wall: 1,
            action: DoorAction::Close,
        },
        &mut prev,
    );
    assert!(changes(&lot).contains(&Change::Vanished(3)));
    let marks = prev.marks.clone();
    assert_eq!(marks.len(), 1);
    assert_eq!(go(&mut b, &hide(3, false), &mut prev), None);
    assert_eq!(go(&mut b, &Intent::Show { piece: 3 }, &mut prev), None);
    assert_eq!(go(&mut b, &hide(3, true), &mut prev), None);
    assert_eq!(prev.marks, marks);
    // a peça posta escondida à vista do grupo não aparece, e o lote é nulo
    let at = Intent::PlaceHidden {
        piece: 6,
        body: piece(380, 520, Owner::Master),
    };
    assert_eq!(go(&mut b, &at, &mut prev), None);
    assert!(!ids(&prev).contains(&6));
    // e mostrada, aparece
    let lot = go(&mut b, &Intent::Show { piece: 6 }, &mut prev);
    assert!(matches!(changes(&lot).as_slice(), [Change::Appeared(q)] if q.piece == 6));
}
/// O aliado (fatia d3): com as intenções, à vista, a movida dele vai na narração e o corpo vai com os campos do dono;
/// sem as intenções, só o corpo e nada narrado; escondido, nada narrado, mesmo com as intenções. Marcar e desmarcar
/// não se narram: a diferença diz.
#[test]
fn the_ally_narration() {
    let (m, mut b) = table();
    let mut prev = view(&b, &m, None);
    let go = |b: &mut Board, intent: &Intent, prev: &mut View| {
        let events = master(b, &m, intent);
        let (lot, new) = step(prev, b, &m, &events);
        *prev = new;
        (lot, events)
    };
    let walk = |y0: i32, y1: i32| Intent::Move {
        piece: 4,
        route: vec![p(800, y0), p(800, y1)],
        expect: p(800, y0),
    };
    let ally = |shows_intents| Intent::Ally {
        piece: 4,
        shows_intents,
    };
    let (lot, _) = go(&mut b, &ally(true), &mut prev);
    assert!(narration(&lot).is_empty());
    assert!(changes(&lot).iter().any(
        |c| matches!(c, Change::Appeared(q) if q.piece == 4 && q.own.as_ref().is_some_and(|o| o.owner == Owner::Master))
    ));
    let (lot, e) = go(&mut b, &walk(150, 250), &mut prev);
    assert_eq!(narration(&lot), [e[0].kind.clone()]);
    let (lot, _) = go(&mut b, &ally(false), &mut prev);
    assert!(narration(&lot).is_empty());
    assert!(
        matches!(changes(&lot).as_slice(), [Change::Changed(q)] if q.piece == 4 && q.own.is_none())
    );
    let (lot, _) = go(&mut b, &walk(250, 150), &mut prev);
    assert!(narration(&lot).is_empty());
    assert!(matches!(changes(&lot).as_slice(), [Change::Changed(q)] if q.piece == 4));
    go(&mut b, &ally(true), &mut prev);
    let (lot, _) = go(
        &mut b,
        &Intent::Hide {
            piece: 4,
            mark: false,
        },
        &mut prev,
    );
    assert_eq!(changes(&lot), [Change::Vanished(4)]);
    let (lot, _) = go(&mut b, &walk(150, 250), &mut prev);
    assert!(narration(&lot).is_empty(), "{lot:?}");
}
/// Cada operação da diferença, na ordem canônica: o Tick, a peça que some (e a marca dela), a que aparece, a que
/// muda e as portas.
#[test]
fn the_changes() {
    let (m, mut b) = table();
    let v0 = view(&b, &m, None);
    assert_eq!(ids(&v0), [1, 2]);
    // a porta abre à vista: as portas mudam, e o NPC 3 aparece
    let e = door(&mut b, &m, 1, DoorAction::Open);
    let (lot, v1) = step(&v0, &b, &m, &e);
    let c = changes(&lot);
    assert!(
        matches!(c.as_slice(), [Change::Appeared(q), Change::Doors(d)]
        if q.piece == 3 && d.len() == 1 && d[0].state == DoorState::Open)
    );
    assert!(narration(&lot).is_empty(), "a porta não se narra");
    // o NPC 3 vira: muda
    let e = master(
        &mut b,
        &m,
        &Intent::Face {
            piece: 3,
            facing: dir(0, 1),
        },
    );
    let (lot, v2) = step(&v1, &b, &m, &e);
    assert!(matches!(changes(&lot).as_slice(), [Change::Changed(q)] if q.piece == 3));
    assert!(narration(&lot).is_empty());
    // o NPC 3 sai da vista dos dois jogadores: some, e a marca nasce
    let e = to(&mut b, &m, 3, 900, 100);
    let (lot, v3) = step(&v2, &b, &m, &e);
    assert_eq!(
        changes(&lot),
        [
            Change::Vanished(3),
            Change::Marked(LastSeen {
                piece: 3,
                pos: p(700, 450),
                tick: 1,
                hold: None,
            })
        ]
    );
    // volta: aparece, e a marca sai
    let e = to(&mut b, &m, 3, 700, 480);
    let (lot, _) = step(&v3, &b, &m, &e);
    assert!(
        matches!(changes(&lot).as_slice(), [Change::Appeared(q), Change::Unmarked(3)]
        if q.piece == 3)
    );
}

/// A revelação da secreta à vista troca a lista inteira das portas: os números dos muros do mapa dos jogadores
/// mudam.
#[test]
fn the_reveal_swaps_the_doors() {
    let (m, mut b) = table();
    door(&mut b, &m, 1, DoorAction::Open);
    to(&mut b, &m, 1, 300, 550);
    let v0 = view(&b, &m, None);
    assert_eq!(v0.doors.iter().map(|d| d.wall).collect::<Vec<_>>(), [1]);
    let e = door(&mut b, &m, 2, DoorAction::Reveal);
    let (lot, v1) = step(&v0, &b, &m, &e);
    assert_eq!(v1.doors.iter().map(|d| d.wall).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(changes(&lot), [Change::Doors(v1.doors.clone())]);
    assert!(narration(&lot).is_empty());
}

/// A tabela da narração: o que vai, cortado como vai, e o que não vai.
#[test]
fn the_narration() {
    let (m, mut b) = table();
    let v0 = view(&b, &m, None);
    // a movida da peça do grupo vai inteira; a reposicionada não (a diferença diz)
    let e = act(
        &mut b,
        &m,
        Role::Player(7),
        &Intent::Move {
            piece: 1,
            route: vec![p(300, 450), p(350, 450)],
            expect: p(300, 450),
        },
    );
    let (lot, v1) = step(&v0, &b, &m, &e);
    assert_eq!(narration(&lot), [e[0].kind.clone()]);
    let e = to(&mut b, &m, 1, 300, 450);
    let (lot, v2) = step(&v1, &b, &m, &e);
    assert!(narration(&lot).is_empty());
    assert!(matches!(changes(&lot).as_slice(), [Change::Changed(q)] if q.piece == 1));
    // a movida do NPC escondido: nada
    let e = master(
        &mut b,
        &m,
        &Intent::Move {
            piece: 4,
            route: vec![p(800, 150), p(800, 250)],
            expect: p(800, 150),
        },
    );
    let (lot, v2) = step(&v2, &b, &m, &e);
    assert_eq!(lot, None);
    // a entrada: só as peças do grupo
    let e = master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (2, 12, 5), (4, 12, 4), (5, 12, 3)],
        },
    );
    let (lot, v3) = step(&v2, &b, &m, &e);
    let narrated = narration(&lot);
    assert!(
        matches!(narrated.as_slice(), [EventKind::Entered { entries }]
        if entries.iter().map(|x| x.piece).collect::<Vec<_>>() == [1, 2]),
        "{narrated:?}"
    );
    // a ordem da peça do grupo vai; a do NPC escondido, não
    let go = |id| Intent::Order {
        piece: id,
        order: Order::GoTo {
            dest: p(300, 420),
            speed: 100,
            jump: false,
        },
    };
    let e = act(&mut b, &m, Role::Player(7), &go(1));
    let (lot, v4) = step(&v3, &b, &m, &e);
    assert_eq!(narration(&lot), [e[0].kind.clone()]);
    let e = master(
        &mut b,
        &m,
        &Intent::Order {
            piece: 4,
            order: Order::GoTo {
                dest: p(800, 200),
                speed: 100,
                jump: false,
            },
        },
    );
    let (lot, v4) = step(&v4, &b, &m, &e);
    assert_eq!(lot, None);
    // o relógio da peça do grupo vai
    let e = act(
        &mut b,
        &m,
        Role::Player(8),
        &Intent::Declare {
            piece: 2,
            action: strike(),
        },
    );
    let (lot, v5) = step(&v4, &b, &m, &e);
    assert_eq!(narration(&lot), [e[0].kind.clone()]);
    // o NPC escondido declara: nada
    let e = master(
        &mut b,
        &m,
        &Intent::Declare {
            piece: 5,
            action: strike(),
        },
    );
    let (lot, v5) = step(&v5, &b, &m, &e);
    assert_eq!(lot, None);
    // o Tick fecha: o Tick, sem as posições, só as recusas e os saltos do grupo
    let e = master(&mut b, &m, &Intent::CloseTick);
    let (lot, _) = step(&v5, &b, &m, &e);
    let Some(EventKind::TickClosed {
        tick, positions, ..
    }) = narration(&lot).first().cloned()
    else {
        bad::<()>(&format!("{lot:?}"));
        return;
    };
    assert_eq!(tick, 1);
    assert!(positions.is_empty());
    assert!(changes(&lot).contains(&Change::Tick(2)));
}

/// A tabela da narração, evento a evento, com o grupo (1 e 2), o NPC 3 à vista e os NPC 4 e 5 escondidos: o que vai,
/// cortado como vai, na ordem do motor; e o que não vai.
#[test]
fn the_narration_table() {
    let (m, mut b) = table();
    door(&mut b, &m, 1, DoorAction::Open);
    let v = view(&b, &m, None);
    assert_eq!(ids(&v), [1, 2, 3]);
    let ev = |kind: EventKind| Event { v: 1, seq: 7, kind };
    let jump = JumpDown {
        segment: 0,
        edge: p(1, 1),
        land: p(2, 2),
        height: 300,
    };
    let order = |piece, target| EventKind::Ordered {
        piece,
        order: Order::Follow { target, speed: 100 },
    };
    let entry = |piece| Entering {
        piece,
        entry: Entry { tick: 1, steps: 0 },
        initiative: 10,
        roll: 0,
    };
    let moved = |piece| EventKind::Moved {
        piece,
        path: vec![p(1, 1), p(2, 2)],
        cost: 9,
        hold: None,
    };
    let clock = |piece| EventKind::Clock(ClockEvent::GiveUp { piece });
    let events: Vec<Event> = [
        moved(1),
        moved(3),
        moved(4),
        clock(2),
        clock(3),
        clock(5),
        order(1, 2),
        order(1, 3),
        order(1, 4),
        order(3, 1),
        EventKind::Entered {
            entries: vec![entry(4), entry(5)],
        },
        EventKind::Entered {
            entries: vec![entry(1), entry(4), entry(2)],
        },
        EventKind::TickClosed {
            tick: 4,
            positions: vec![(1, p(5, 5)), (4, p(6, 6))],
            refused: vec![
                (1, MoveRefusal::Blow),
                (4, MoveRefusal::Debt),
                (2, MoveRefusal::Debt),
            ],
            drops: vec![(5, jump), (2, jump)],
            more: TickMore::default(),
        },
        EventKind::Placed {
            piece: 9,
            body: piece(1, 1, Owner::Player(7)),
            hp: None,
            climbing: None,
        },
        EventKind::Removed { piece: 1 },
        EventKind::Repositioned {
            piece: 1,
            to: p(3, 3),
            hold: None,
        },
        EventKind::Faced {
            piece: 1,
            facing: dir(0, 1),
        },
        EventKind::Door {
            wall: 1,
            state: DoorState::Open,
            revealed: false,
            told: None,
        },
        EventKind::Reverted { seq: 3 },
    ]
    .into_iter()
    .map(ev)
    .collect();
    assert_eq!(
        narrate(Audience::Players, &b, &v, &events),
        [
            moved(1),
            clock(2),
            order(1, 2),
            order(1, 3),
            EventKind::Entered {
                entries: vec![entry(1), entry(2)],
            },
            EventKind::TickClosed {
                tick: 4,
                positions: Vec::new(),
                refused: vec![(1, MoveRefusal::Blow), (2, MoveRefusal::Debt)],
                drops: vec![(2, jump)],
                more: TickMore::default()
            },
        ]
    );
}

/// A ordem da peça do jogador, dada pelo Mestre, mirando uma peça que o grupo não vê: não vai na narração, e o
/// lote é o mesmo que mirando outra peça escondida e o mesmo que sem a ordem (nenhum), e a vista não a traz. Mirando
/// a peça vista, vai, e a vista a traz. Vale para ir de encontro e para seguir.
#[test]
fn the_order_at_a_hidden_target() {
    let (m, mut b) = table();
    door(&mut b, &m, 1, DoorAction::Open);
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 3), (3, 10, 0), (4, 11, 0), (5, 9, 0)],
        },
    );
    let v0 = view(&b, &m, None);
    assert_eq!(ids(&v0), [1, 2, 3]);
    for follow in [false, true] {
        let order = |target| {
            if follow {
                Order::Follow { target, speed: 100 }
            } else {
                Order::Approach {
                    target,
                    speed: 100,
                    jump: false,
                }
            }
        };
        let at = |target| Intent::Order {
            piece: 1,
            order: order(target),
        };
        let own_order = |v: &View| {
            v.pieces
                .first()
                .and_then(|q| q.own.as_ref())
                .and_then(|o| o.order.clone())
        };
        let mut lots = Vec::new();
        for target in [4, 5] {
            let mut c = b.clone();
            let e = master(&mut c, &m, &at(target));
            let (lot, v) = step(&v0, &c, &m, &e);
            assert_eq!(own_order(&v), None);
            lots.push(lot.as_ref().map(batch_json));
        }
        assert_eq!(lots, [None, None]);
        let mut c = b.clone();
        let e = master(&mut c, &m, &at(3));
        let (lot, v) = step(&v0, &c, &m, &e);
        assert_eq!(narration(&lot), [e[0].kind.clone()]);
        assert_eq!(own_order(&v), Some(order(3)));
    }
}

/// A conta dos esbarrões que ficaram de fora do fechamento do Tick é só do Mestre: o lote e a vista do grupo são os
/// mesmos com ela e sem ela, sozinha não dá lote, e o lote que a trouxesse na narração não se lê. No estado, só o número
/// do último evento anda; o desfazer passa por ela, e a de zero não se aplica.
#[test]
fn the_omitted_bumps_are_the_masters() {
    let (m, mut b) = table();
    let v0 = view(&b, &m, None);
    let base = b.clone();
    let mut events = act(
        &mut b,
        &m,
        Role::Player(7),
        &Intent::Move {
            piece: 1,
            route: vec![p(300, 450), p(350, 450)],
            expect: p(300, 450),
        },
    );
    let (without, seen) = step(&v0, &b, &m, &events);
    let omitted = |b: &Board, count: u32| {
        let kind = EventKind::BumpsOmitted { count };
        Event {
            v: kind.version(),
            seq: b.seq() + 1,
            kind,
        }
    };
    let (moved, e) = (b.clone(), omitted(&b, 237));
    assert_eq!(e.v, 2);
    assert!(apply(&mut b, &m, &omitted(&moved, 0)).is_err());
    assert_eq!(b, moved);
    apply(&mut b, &m, &e).unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(b.seq(), moved.seq() + 1);
    assert_eq!(
        (
            b.pieces(),
            b.clock(),
            b.doors(),
            b.orders(),
            b.hidden(),
            b.allies()
        ),
        (
            moved.pieces(),
            moved.clock(),
            moved.doors(),
            moved.orders(),
            moved.hidden(),
            moved.allies()
        )
    );
    let (alone, _) = step(&seen, &b, &m, std::slice::from_ref(&e));
    assert_eq!(alone, None);
    events.push(e.clone());
    let (with, after) = step(&v0, &b, &m, &events);
    assert_eq!((&with, &after), (&without, &seen));
    let lot = with.unwrap_or_else(|| bad("devia ter lote"));
    assert!(!batch_json(&lot).contains("omitidos"));
    // o lote com ela na narração
    let ViewBatch::Diff {
        audience,
        changes,
        mut narration,
    } = lot
    else {
        bad("devia ser a diferença")
    };
    narration.push(e.kind.clone());
    let text = batch_json(&ViewBatch::Diff {
        audience,
        changes,
        narration,
    });
    assert!(text.contains("esbarroes_omitidos"));
    assert_eq!(batch_from_json(&text), Err(WireError::BadValue("tipo")));
    // o último evento é ela: desfaz-se primeiro, e o estado volta ao de antes dela
    let (gone, back) = undo(&base, &m, Role::Master, &events, e.seq, None)
        .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(gone[0].kind, EventKind::Reverted { seq: e.seq });
    assert_eq!(back.pieces(), moved.pieces());
}

/// Sem a vista anterior, o lote é a vista inteira. Com um `desfeito`, também, se a vista mudou; se não mudou, não há
/// lote.
#[test]
fn the_whole_view() {
    let (m, b) = table();
    let (lot, v) = filter(None, &b, &m, Audience::Players, &[]);
    assert_eq!(lot, Some(ViewBatch::Whole(v.clone())));
    let undone = Event {
        v: 1,
        seq: 9,
        kind: EventKind::Reverted { seq: 8 },
    };
    let (lot, w) = filter(
        Some(&v),
        &b,
        &m,
        Audience::Players,
        std::slice::from_ref(&undone),
    );
    assert_eq!(w, v);
    assert_eq!(lot, None);
    let mut other = v.clone();
    other.tick = 5;
    let (lot, w) = filter(Some(&other), &b, &m, Audience::Players, &[undone]);
    assert_eq!(w, v);
    assert_eq!(lot, Some(ViewBatch::Whole(v.clone())));
    let text = batch_json(&ViewBatch::Whole(v.clone()));
    assert_eq!(
        text,
        format!(
            r#"{{"v":1,"tipo":"vista","audiencia":"jogadores","vista":{}}}"#,
            json(&v)
        )
    );
    assert_eq!(apply_batch(&v, &ViewBatch::Whole(v.clone())), Ok(v));
}

/// O desfazer de uma ação longe da vista não deixa lote, como a ação não deixou; e o lote seguinte do jogador é o
/// mesmo, byte a byte, com e sem o par ação e desfazer. O desfazer de uma ação à vista manda a vista inteira.
#[test]
fn the_far_undo_leaves_no_batch() {
    let (m, base) = table();
    let v0 = view(&base, &m, None);
    let mut b = base.clone();
    let e = to(&mut b, &m, 4, 850, 250);
    let (lot, v1) = step(&v0, &b, &m, &e);
    assert_eq!(lot, None);
    let seq = e.last().map_or(0, |x| x.seq);
    let (undone, after) =
        undo(&base, &m, Role::Master, &e, seq, None).unwrap_or_else(|why| bad(&format!("{why}")));
    let (lot, v2) = filter(Some(&v1), &after, &m, Audience::Players, &undone);
    assert_eq!(lot, None);
    assert_eq!(json(&v2), json(&v0));
    assert_ne!(after.seq(), base.seq(), "o seq andou");
    let lot_of = |mut b: Board, v: &View| {
        let events = act(
            &mut b,
            &m,
            Role::Player(7),
            &Intent::Move {
                piece: 1,
                route: vec![p(300, 450), p(330, 460)],
                expect: p(300, 450),
            },
        );
        filter(Some(v), &b, &m, Audience::Players, &events)
            .0
            .as_ref()
            .map(batch_json)
    };
    let with = lot_of(after, &v2);
    assert!(with.is_some());
    assert_eq!(with, lot_of(base.clone(), &v0));
    // o desfazer da ação à vista: a vista inteira
    let mut b = base.clone();
    let e = to(&mut b, &m, 1, 320, 450);
    let (_, v1) = step(&v0, &b, &m, &e);
    let seq = e.last().map_or(0, |x| x.seq);
    let (undone, after) =
        undo(&base, &m, Role::Master, &e, seq, None).unwrap_or_else(|why| bad(&format!("{why}")));
    let (lot, v2) = filter(Some(&v1), &after, &m, Audience::Players, &undone);
    assert_eq!(json(&v2), json(&v0));
    assert_eq!(lot, Some(ViewBatch::Whole(v2)));
}

/// Cada tipo narrado deixa na vista o que tem de duradouro: o desfazer de cada um, numa luta à mão, manda a vista
/// inteira (a entrada, declarar, o espelho, a ordem, o limiar, desistir, a queda, a ação fora de hora, "sem alvo",
/// a movida e o fechamento do Tick).
#[test]
fn the_undo_of_each_narrated_kind() {
    let (m, mut b) = table();
    let base = b.clone();
    let mut log: Vec<Event> = Vec::new();
    let mut prev = view(&b, &m, None);
    let mut kinds = Vec::new();
    let mut run = |b: &mut Board, role: Role, intent: Intent| {
        let events = act(b, &m, role, &intent);
        log.extend(events.iter().cloned());
        let (_, new) = step(&prev, b, &m, &events);
        let last = events.last().cloned().unwrap_or_else(|| bad("evento"));
        assert!(
            !narrate(Audience::Players, b, &new, std::slice::from_ref(&last)).is_empty(),
            "{intent:?}"
        );
        let (undone, restored) = undo(&base, &m, Role::Master, &log, last.seq, None)
            .unwrap_or_else(|why| bad(&format!("{why}")));
        let (lot, back) = filter(Some(&new), &restored, &m, Audience::Players, &undone);
        assert_ne!(json(&back), json(&new), "{intent:?}");
        assert_eq!(lot, Some(ViewBatch::Whole(back)), "{intent:?}");
        kinds.push(match &last.kind {
            EventKind::Clock(c) => format!("{c:?}")
                .split([' ', '{'])
                .next()
                .unwrap_or("")
                .to_string(),
            k => wire::event_name(k).to_string(),
        });
        prev = new;
    };
    let burst = Action {
        timing: Timing::new(1, 3, 2).unwrap_or_else(|_| bad("régua")),
        ..strike()
    };
    let me = Role::Player(7);
    let you = Role::Player(8);
    run(
        &mut b,
        me,
        Intent::Move {
            piece: 1,
            route: vec![p(300, 450), p(320, 450)],
            expect: p(300, 450),
        },
    );
    run(
        &mut b,
        Role::Master,
        Intent::Initiative {
            rolls: vec![(1, 12, 6), (2, 12, 5), (3, 12, 4)],
        },
    );
    run(
        &mut b,
        me,
        Intent::Declare {
            piece: 1,
            action: burst,
        },
    );
    run(&mut b, Role::Master, Intent::Delay { piece: 1, ticks: 1 });
    run(
        &mut b,
        me,
        Intent::Order {
            piece: 1,
            order: Order::GoTo {
                dest: p(300, 420),
                speed: 100,
                jump: false,
            },
        },
    );
    run(
        &mut b,
        you,
        Intent::Declare {
            piece: 2,
            action: strike(),
        },
    );
    run(&mut b, Role::Master, Intent::Dropped { piece: 2 });
    run(
        &mut b,
        you,
        Intent::Declare {
            piece: 2,
            action: strike(),
        },
    );
    run(&mut b, you, Intent::GiveUp { piece: 2 });
    run(&mut b, Role::Master, Intent::Fall { piece: 2, rest: 2 });
    run(&mut b, Role::Master, Intent::OffBeat { piece: 2, ticks: 1 });
    run(&mut b, Role::Master, Intent::CloseTick);
    run(&mut b, Role::Master, Intent::CloseTick);
    assert_eq!(b.clock().phase(1), Some(TimingPhase::Blow(0)));
    run(&mut b, Role::Master, Intent::NoTarget { piece: 1 });
    assert_eq!(
        kinds,
        [
            "movida", "entrada", "Declare", "Delay", "ordem", "Declare", "Dropped", "Declare",
            "GiveUp", "Fall", "OffBeat", "tick", "tick", "NoTarget"
        ]
    );
}

/// O lote que não casa com a vista não se aplica: o navegador pede a vista inteira.
#[test]
fn the_batch_that_does_not_fit() {
    let (m, mut b) = table();
    door(&mut b, &m, 1, DoorAction::Open);
    let mut v = view(&b, &m, None);
    v.marks.push(LastSeen {
        piece: 9,
        pos: p(10, 10),
        tick: 1,
        hold: None,
    });
    let one = v.pieces[0].clone();
    let mut moved = one.clone();
    moved.pos = p(301, 450);
    let mark = v.marks[0];
    let lot = |changes: Vec<Change>| ViewBatch::Diff {
        audience: Audience::Players,
        changes,
        narration: Vec::new(),
    };
    let doors = v.doors.clone();
    for (changes, why) in [
        (vec![Change::Tick(v.tick)], BatchError::Same),
        (vec![Change::Vanished(8)], BatchError::Missing),
        (vec![Change::Appeared(one.clone())], BatchError::Missing),
        (
            vec![Change::Changed(SeenPiece {
                piece: 8,
                ..one.clone()
            })],
            BatchError::Missing,
        ),
        (vec![Change::Changed(one.clone())], BatchError::Same),
        (vec![Change::Unmarked(8)], BatchError::Missing),
        (vec![Change::Marked(mark)], BatchError::Same),
        (vec![Change::Doors(doors)], BatchError::Same),
        (
            vec![Change::Appeared(SeenPiece {
                piece: 9,
                ..one.clone()
            })],
            BatchError::MarkInView,
        ),
        (
            vec![Change::Marked(LastSeen { piece: 1, ..mark })],
            BatchError::MarkInView,
        ),
        (
            vec![Change::Changed(moved.clone()), Change::Tick(5)],
            BatchError::Order,
        ),
        (
            vec![
                Change::Vanished(1),
                Change::Appeared(SeenPiece {
                    piece: 1,
                    ..one.clone()
                }),
            ],
            BatchError::Order,
        ),
        (
            vec![Change::Vanished(1), Change::Changed(moved.clone())],
            BatchError::Order,
        ),
        (
            vec![
                Change::Appeared(SeenPiece {
                    piece: 8,
                    ..one.clone()
                }),
                Change::Changed(SeenPiece {
                    piece: 8,
                    ..moved.clone()
                }),
            ],
            BatchError::Order,
        ),
        (
            vec![Change::Unmarked(9), Change::Marked(mark)],
            BatchError::Order,
        ),
        (vec![Change::Tick(5), Change::Tick(6)], BatchError::Order),
        (Vec::new(), BatchError::Empty),
    ] {
        assert_eq!(
            apply_batch(&v, &lot(changes.clone())),
            Err(why),
            "{changes:?}"
        );
    }
    // a vista que passaria de 1.024 peças
    let mut full = v.clone();
    full.marks.clear();
    full.pieces = (1..=1023)
        .map(|n| SeenPiece {
            piece: n,
            ..one.clone()
        })
        .collect();
    let more = |n| {
        lot(vec![Change::Appeared(SeenPiece {
            piece: n,
            ..one.clone()
        })])
    };
    let at_cap = apply_batch(&full, &more(2000)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(at_cap.pieces.len(), 1024);
    assert_eq!(apply_batch(&at_cap, &more(2001)), Err(BatchError::TooMany));
    // e o que casa
    let got = apply_batch(
        &v,
        &lot(vec![Change::Tick(5), Change::Changed(moved.clone())]),
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((got.tick, got.pieces[0].pos), (5, p(301, 450)));
    // a narração sozinha se aplica e não muda a vista
    let only = ViewBatch::Diff {
        audience: Audience::Players,
        changes: Vec::new(),
        narration: vec![EventKind::Removed { piece: 1 }],
    };
    assert_eq!(apply_batch(&v, &only), Ok(v.clone()));
    assert!(!canonical(&[Change::Doors(Vec::new()), Change::Tick(1)]));
}

/// O JSON do lote: canônico, lido e escrito de novo dá o mesmo texto, e a leitura é estrita.
#[test]
fn the_batch_json() {
    let (m, mut b) = table();
    let v0 = view(&b, &m, None);
    let e = act(
        &mut b,
        &m,
        Role::Player(7),
        &Intent::Move {
            piece: 1,
            route: vec![p(300, 450), p(350, 450)],
            expect: p(300, 450),
        },
    );
    let (lot, _) = step(&v0, &b, &m, &e);
    let lot = lot.unwrap_or_else(|| bad("lote"));
    let text = batch_json(&lot);
    assert!(
        text.starts_with(
            r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[{"op":"mudou","peca":{"peca":1,"pos":[350,450],"#
        ),
        "{text}"
    );
    assert!(
        text.ends_with(
            r#""narracao":[{"tipo":"movida","peca":1,"caminho":[[300,450],[350,450]],"custo":50000}]}"#
        ),
        "{text}"
    );
    assert_eq!(batch_from_json(&text), Ok(lot.clone()));
    // cada op, ida e volta
    let one = v0.pieces[0].clone();
    let all = ViewBatch::Diff {
        audience: Audience::Players,
        changes: vec![
            Change::Tick(3),
            Change::Vanished(2),
            Change::Appeared(SeenPiece {
                piece: 4,
                ..one.clone()
            }),
            Change::Changed(SeenPiece {
                own: None,
                ..one.clone()
            }),
            Change::Unmarked(4),
            Change::Marked(LastSeen {
                piece: 2,
                pos: p(5, 6),
                tick: 2,
                hold: None,
            }),
            Change::Doors(vec![KnownDoor {
                wall: 1,
                ends: (p(500, 400), p(500, 500)),
                state: DoorState::Open,
                wear: Wear::Whole,
                locked: false,
                key: false,
            }]),
        ],
        narration: Vec::new(),
    };
    let t = batch_json(&all);
    assert_eq!(batch_from_json(&t), Ok(all.clone()), "{t}");
    assert_eq!(
        t.split(r#""op":""#)
            .skip(1)
            .map(|s| s.split('"').next().unwrap_or(""))
            .collect::<Vec<_>>(),
        [
            "tick",
            "sumiu",
            "apareceu",
            "mudou",
            "sem_marca",
            "marca",
            "portas"
        ]
    );
    let refused = [
        text.replace(r#""v":1"#, r#""v":2"#),
        text.replace("jogadores", "mestre"),
        text.replace(r#""tipo":"diferenca""#, r#""tipo":"outra""#),
        text.replace(r#""op":"mudou""#, r#""op":"virou""#),
        text.replace(r#""tipo":"movida""#, r#""tipo":"porta""#),
        text.replace(r#"{"tipo":"movida","#, r#"{"seq":3,"tipo":"movida","#),
        text.replace(r#","narracao":["#, r#","extra":1,"narracao":["#),
        // a mesma peça em sumiu e em apareceu
        t.replace(r#"{"op":"sumiu","peca":2}"#, r#"{"op":"sumiu","peca":4}"#),
        // fora de ordem
        t.replace(r#"{"op":"tick","tick":3},"#, "")
            .replace(r#""diferenca":["#, r#""diferenca":[{"op":"marca","peca":9,"pos":[1,1],"tick":1},"#),
        // a mesma marca em sem_marca e em marca
        t.replace(r#"{"op":"sem_marca","peca":4}"#, r#"{"op":"sem_marca","peca":2}"#),
        // o lote vazio
        r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[]}"#.to_string(),
        // a porta bem formada na narração
        r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[{"tipo":"porta","muro":1,"estado":"aberta","revelou":false}]}"#.to_string(),
        // o tick narrado com as posições
        r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[{"tipo":"tick","tick":1,"posicoes":[],"recusas":[],"saltos":[]}]}"#.to_string(),
    ];
    for r in &refused {
        assert!(batch_from_json(r).is_err(), "{}", &r[..r.len().min(300)]);
    }
    // o teto de 8 MiB, com lotes válidos: o que passa um byte é recusado pelo tamanho, e o de até o teto é lido
    let cap = 8 * 1024 * 1024;
    let big = |limit: usize| {
        let mut t =
            String::from(r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":["#);
        let end = r#"],"narracao":[]}"#;
        let mut n = 1_u32;
        loop {
            let op = format!(
                r#"{}{{"op":"sumiu","peca":{n}}}"#,
                if n == 1 { "" } else { "," }
            );
            if t.len() + op.len() + end.len() > limit {
                break;
            }
            t.push_str(&op);
            n += 1;
        }
        t.push_str(end);
        t
    };
    let under = big(cap);
    assert!(under.len() <= cap && under.len() + 30 > cap);
    assert!(batch_from_json(&under).is_ok());
    let over = big(cap + 40);
    assert!(over.len() > cap);
    // a recusa é a do tamanho, e não a da forma
    assert_eq!(batch_from_json(&over), Err(WireError::TooLarge));
    let tick = r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[{"tipo":"tick","tick":1,"recusas":[],"saltos":[]}]}"#;
    assert!(batch_from_json(tick).is_ok());
}

/// As chamadas `filter` e `apply_batch`: as respostas nos números da audiência e os erros.
#[test]
fn the_calls() {
    let (m, mut b) = table();
    let map_json = m.to_json();
    let v0 = view(&b, &m, None);
    let prev = json(&aud(&v0));
    let e = to(&mut b, &m, 1, 320, 450);
    let snapshot = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let events = format!(
        "[{}]",
        e.iter()
            .map(|x| event_to_json(x).unwrap_or_else(|e| bad(&format!("{e}"))))
            .collect::<Vec<_>>()
            .join(",")
    );
    let (lot, v1) = step(&v0, &b, &m, &e);
    let lot = batch_json(&aud_batch(&lot.unwrap_or_else(|| bad("lote"))));
    let v1 = aud(&v1);
    let reply = wire::filter(&prev, &snapshot, &map_json, "jogadores", &events, KEY);
    assert_eq!(
        reply,
        format!(
            r#"{{"lote":{lot},"vista":{},"hash_visao":"{}"}}"#,
            json(&v1),
            view_hash_text(&v1)
        )
    );
    assert_eq!(
        wire::apply_batch(&prev, &lot),
        format!(
            r#"{{"vista":{},"hash_visao":"{}"}}"#,
            json(&v1),
            view_hash_text(&v1)
        )
    );
    // sem a vista anterior, a inteira; sem mudança, o lote nulo
    let whole = wire::filter("", &snapshot, &map_json, "jogadores", &events, KEY);
    assert!(
        whole.starts_with(r#"{"lote":{"v":1,"tipo":"vista","#),
        "{whole}"
    );
    let none = wire::filter(&json(&v1), &snapshot, &map_json, "jogadores", "[]", KEY);
    assert!(none.starts_with(r#"{"lote":null,"vista":"#), "{none}");
    let code = |reply: String| {
        serde_json::from_str::<Value>(&reply)
            .ok()
            .and_then(|r| r.get("erro").and_then(|c| c.as_str()).map(str::to_string))
    };
    let cases = [
        (
            wire::filter(&prev, &snapshot, &map_json, "mestre", &events, KEY),
            "audiencia_invalida",
        ),
        (
            wire::filter("{}", &snapshot, &map_json, "jogadores", &events, KEY),
            "vista_invalida",
        ),
        (
            wire::filter(&prev, &snapshot, &map_json, "jogadores", "{}", KEY),
            "eventos_invalidos",
        ),
        (
            wire::filter(&prev, b"CGB", &map_json, "jogadores", &events, KEY),
            "instantaneo_invalido",
        ),
        (
            wire::filter(&prev, &snapshot, &map_json, "jogadores", &events, ""),
            "chave_invalida",
        ),
        (wire::apply_batch("{}", &lot), "vista_invalida"),
        (wire::apply_batch(&prev, "{}"), "lote_invalido"),
        (wire::apply_batch(&json(&v1), &lot), "lote_nao_casa"),
    ];
    for (reply, want) in cases {
        assert_eq!(code(reply.clone()).as_deref(), Some(want), "{reply}");
    }
}

// ---------------------------------------------------------------------------------------------------------------
// As propriedades

/// Uma vista sorteada, válida pelo leitor: as peças 1 a 8, cada uma fora, na vista ou com marca; as portas nos
/// muros 0 a 3.
fn arb_view() -> impl Strategy<Value = View> {
    (
        1..4_u32,
        prop::collection::vec(
            (0..3_u8, 0..3_i32, any::<bool>(), any::<bool>(), 0..2_u32),
            8,
        ),
        prop::collection::vec(prop::option::of((0..2_i32, any::<bool>())), 4),
    )
        .prop_map(|(tick, slots, doors)| {
            let mut v = View {
                audience: Audience::Players,
                tick,
                mode: Mode::Pgr,
                pieces: Vec::new(),
                doors: Vec::new(),
                marks: Vec::new(),
                floor: None,
                objects: Vec::new(),
            };
            for (i, &(state, k, standing, own, side)) in slots.iter().enumerate() {
                let id = u32::try_from(i).unwrap_or(0) + 1;
                match state {
                    0 => {}
                    1 => v.pieces.push(SeenPiece {
                        piece: id,
                        pos: p(100 * k, 50),
                        facing: if side == 0 { dir(1, 0) } else { dir(0, 1) },
                        radius: 25,
                        height: 170,
                        side,
                        standing,
                        support: Support::Biped,
                        ally: side == 1 && !standing,
                        swarm: side == 2,
                        vitals: SeenVitals {
                            hp: (k > 0).then(|| {
                                let lethal = if standing { k } else { 9 };
                                Wounds::new(9, k, lethal, 0)
                                    .unwrap_or_else(|e| bad(&format!("{e:?}")))
                            }),
                            faint: !standing,
                            conditions: match (own, side) {
                                (true, 0) => vec!["cego".into()],
                                (false, 0) => vec!["cego".into(), "surdo".into()],
                                _ => Vec::new(),
                            },
                        },
                        own: own.then_some(Own {
                            owner: Owner::Player(7),
                            reach: 100 + k,
                            pace: Pace {
                                movement_cm: 250,
                                dash_cm: 600,
                                run_cm: 900,
                            },
                            phase: (k == 2).then_some(TimingPhase::Blow(side)),
                            time: (k == 1).then(PieceClock::default),
                            order: (k == 0).then_some(Order::GoTo {
                                dest: p(1, 1),
                                speed: 100,
                                jump: false,
                            }),
                            passes: (side == 2).then_some(1 + k),
                            climbing: None,
                        }),
                        hold: None,
                    }),
                    _ => v.marks.push(LastSeen {
                        piece: id,
                        pos: p(10 * k, 5),
                        tick: side + 1,
                        hold: None,
                    }),
                }
            }
            for (w, d) in doors.iter().enumerate() {
                if let Some((e, open)) = d {
                    let y = i32::try_from(w).unwrap_or(0) * 100;
                    v.doors.push(KnownDoor {
                        wall: w,
                        ends: (p(500, y + e * 10), p(500, y + 100)),
                        state: if *open {
                            DoorState::Open
                        } else {
                            DoorState::Closed
                        },
                        wear: Wear::Whole,
                        locked: false,
                        key: false,
                    });
                }
            }
            v
        })
}

/// Uma intenção sorteada: o tipo, a peça, um lugar, um muro e um sinal.
type Pick = (u8, u32, i32, i32, usize, bool);

fn arb_pick() -> impl Strategy<Value = Pick> {
    (
        0..16_u8,
        1..7_u32,
        30..970_i32,
        30..970_i32,
        0..5_usize,
        any::<bool>(),
    )
}

/// A intenção e quem a faz.
fn intent_of(b: &Board, &(kind, id, x, y, wall, flag): &Pick) -> (Role, Intent) {
    let owner = b.pieces().get(id).map(|q| q.owner);
    let player = match owner {
        Some(Owner::Player(n)) if flag => Role::Player(n),
        _ => Role::Master,
    };
    let other = id % 6 + 1;
    let intent = match kind {
        0 => Intent::Reposition {
            piece: id,
            to: p(x, y),
        },
        1 => Intent::Face {
            piece: id,
            facing: if flag { dir(0, 1) } else { dir(-1, 0) },
        },
        2 => Intent::Door {
            piece: None,
            wall,
            action: [DoorAction::Open, DoorAction::Close, DoorAction::Reveal]
                [usize::try_from(x).unwrap_or(0) % 3],
        },
        3 => {
            let from = b.pieces().get(id).map_or(p(x, y), |q| q.pos);
            Intent::Move {
                piece: id,
                route: vec![from, p(x, y)],
                expect: from,
            }
        }
        4 => Intent::Initiative {
            rolls: b
                .pieces()
                .iter()
                .map(|(&n, _)| (n, i32::try_from(n).unwrap_or(0) + 5, 0))
                .collect(),
        },
        5 => Intent::Order {
            piece: id,
            order: Order::GoTo {
                dest: p(x, y),
                speed: 100,
                jump: false,
            },
        },
        6 => Intent::Order {
            piece: id,
            order: Order::Approach {
                target: other,
                speed: 100,
                jump: false,
            },
        },
        7 => Intent::CloseTick,
        8 => Intent::Remove { piece: id },
        9 => Intent::Place {
            piece: id,
            body: piece(
                x,
                y,
                if flag {
                    Owner::Player(9)
                } else {
                    Owner::Master
                },
            ),
        },
        11 => Intent::Hide {
            piece: id,
            mark: flag,
        },
        12 => Intent::Show { piece: id },
        13 => Intent::PlaceHidden {
            piece: id,
            body: piece(x, y, Owner::Master),
        },
        14 => Intent::Ally {
            piece: id,
            shows_intents: flag,
        },
        15 => Intent::Unally { piece: id },
        _ => Intent::Declare {
            piece: id,
            action: strike(),
        },
    };
    (player, intent)
}

/// Uma intenção de luta sorteada: o tipo, a peça, um lugar e um número pequeno.
type Fight = (u8, u32, i32, i32, u32);

fn arb_fight() -> impl Strategy<Value = Fight> {
    (0..16_u8, 1..6_u32, 30..970_i32, 30..970_i32, 0..4_u32)
}

/// A intenção de luta e quem a faz: o dono, quando a peça é de jogador e o sorteio pede; senão o Mestre.
fn fight_of(b: &Board, &(kind, id, x, y, n): &Fight) -> (Role, Intent) {
    let role = match b.pieces().get(id).map(|q| q.owner) {
        Some(Owner::Player(m)) if n % 2 == 0 => Role::Player(m),
        _ => Role::Master,
    };
    let from = b.pieces().get(id).map_or(p(x, y), |q| q.pos);
    let intent = match kind {
        0 | 1 => Intent::Declare {
            piece: id,
            action: strike(),
        },
        2 => Intent::GiveUp { piece: id },
        3 => Intent::OffBeat {
            piece: id,
            ticks: n + 1,
        },
        4 => Intent::Delay {
            piece: id,
            ticks: n + 1,
        },
        5 => Intent::Dropped { piece: id },
        6 => Intent::NoTarget { piece: id },
        7 => Intent::Fall { piece: id, rest: n },
        8 => Intent::OffBeatMove {
            piece: id,
            route: vec![from, p(x, y)],
            expect: from,
            area: n == 0,
        },
        9 | 10 => Intent::CloseTick,
        11 => Intent::Order {
            piece: id,
            order: Order::GoTo {
                dest: p(x, y),
                speed: 100,
                jump: false,
            },
        },
        12 => Intent::Order {
            piece: id,
            order: Order::Follow {
                target: n + 2,
                speed: 100,
            },
        },
        13 => Intent::Move {
            piece: id,
            route: vec![from, p(x, y)],
            expect: from,
        },
        14 => Intent::Reposition {
            piece: id,
            to: p(x, y),
        },
        _ => Intent::Face {
            piece: id,
            facing: dir(0, 1),
        },
    };
    (role, intent)
}

/// O que o grupo tem de duradouro no estado: o Tick, e de cada peça do grupo o corpo, o tempo no relógio e a ordem.
fn party_state(b: &Board) -> String {
    let mut out = format!("{};", b.clock().tick());
    for (&id, q) in b.pieces().iter() {
        if matches!(q.owner, Owner::Player(_)) {
            out.push_str(&format!(
                "{id}:{q:?}:{:?}:{:?};",
                b.clock().piece(id),
                b.orders().get(id)
            ));
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Todo efeito duradouro de um evento narrado ao grupo está na vista (ADR 0018, item 7): numa luta sorteada,
    /// desfazer o último evento de cada intenção dá lote quando o evento foi narrado e mudou o grupo (o desfazer
    /// muda a vista, e vai a vista inteira); e o desfazer do evento que não foi narrado dá lote nulo quando a vista
    /// não muda. O evento narrado que não muda nada no grupo (a queda sem Recuperação, o "sem alvo" sem golpe a
    /// perder, a mesma ordem de novo) não deixa efeito, e o desfazer dele também não deixa lote.
    #[test]
    fn the_undo_of_a_narrated_event_changes_the_view(
        picks in prop::collection::vec(arb_fight(), 1..30),
    ) {
        let (m, mut b) = table();
        door(&mut b, &m, 1, DoorAction::Open);
        master(
            &mut b,
            &m,
            &Intent::Initiative {
                rolls: vec![(1, 12, 6), (2, 12, 5), (3, 12, 4), (4, 12, 3), (5, 12, 2)],
            },
        );
        let base = b.clone();
        let mut log: Vec<Event> = Vec::new();
        let mut prev = view(&b, &m, None);
        for pick in &picks {
            let (role, intent) = fight_of(&b, pick);
            let Ok(events) = validate(&b, &m, role, &intent) else {
                continue;
            };
            let Some(last) = events.last().cloned() else {
                continue;
            };
            let mut before = b.clone();
            for e in &events[..events.len() - 1] {
                apply(&mut before, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
            }
            let mut after = before.clone();
            apply(&mut after, &m, &last).unwrap_or_else(|why| bad(&format!("{why}")));
            log.extend(events.iter().cloned());
            let (_, new) = step(&prev, &after, &m, &events);
            let narrated = !narrate(Audience::Players, &after, &new, std::slice::from_ref(&last))
                .is_empty();
            let changed = party_state(&before) != party_state(&after);
            let (undone, restored) = undo(&base, &m, Role::Master, &log, last.seq, None)
                .unwrap_or_else(|why| bad(&format!("{why}")));
            prop_assert_eq!(party_state(&restored), party_state(&before));
            let (lot, back) = filter(Some(&new), &restored, &m, Audience::Players, &undone);
            if narrated && changed {
                prop_assert!(lot.is_some(), "{:?}", last.kind);
                prop_assert_eq!(lot, Some(ViewBatch::Whole(back)));
            } else if json(&back) == json(&new) {
                prop_assert_eq!(lot, None);
            }
            b = after;
            prev = new;
        }
    }

    /// A prova central nas vistas sorteadas: a diferença de `a` para `b`, aplicada a `a`, dá `b`, com o mesmo JSON
    /// e o mesmo hash; e o lote lido do próprio JSON é o mesmo.
    #[test]
    fn the_diff_gives_the_new_view(a in arb_view(), b in arb_view()) {
        let changes = diff(&a, &b);
        prop_assert!(canonical(&changes));
        if changes.is_empty() {
            prop_assert_eq!(json(&a), json(&b));
        } else {
            let lot = ViewBatch::Diff { audience: Audience::Players, changes, narration: Vec::new() };
            let text = batch_json(&lot);
            prop_assert_eq!(batch_from_json(&text), Ok(lot.clone()));
            let got = apply_batch(&a, &lot).unwrap_or_else(|e| bad(&format!("{e}")));
            prop_assert_eq!(json(&got), json(&b));
            prop_assert_eq!(got.hash(), b.hash());
            // nos números da audiência, o lote renumerado é a diferença das vistas renumeradas
            prop_assert_eq!(
                aud_batch(&lot),
                ViewBatch::Diff { audience: Audience::Players, changes: diff(&aud(&a), &aud(&b)), narration: Vec::new() }
            );
            // e pela chamada
            prop_assert_eq!(
                wire::apply_batch(&json(&a), &text),
                format!(r#"{{"vista":{},"hash_visao":"{}"}}"#, json(&b), view_hash_text(&b))
            );
        }
    }

    /// A prova central numa partida sorteada: a cada intenção que vale, o lote aplicado à vista anterior dá a vista
    /// nova, byte a byte; o lote nulo vem só com a vista igual; a narração nunca traz o `seq` nem peça fora do grupo
    /// e da vista nova; e a chamada `filter` responde o mesmo lote.
    #[test]
    fn the_game_batches(picks in prop::collection::vec(arb_pick(), 1..24), raw in any::<[u8; 16]>()) {
        let k = Key::from_bytes(raw);
        let hex: String = raw.iter().map(|x| format!("{x:02x}")).collect();
        let fwd = |id| to_audience(&k, Audience::Players, id);
        let (m, mut b) = table();
        let map_json = m.to_json();
        let mut prev = view(&b, &m, None);
        for pick in &picks {
            let (role, intent) = intent_of(&b, pick);
            let Ok(events) = validate(&b, &m, role, &intent) else {
                continue;
            };
            for e in &events {
                apply(&mut b, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
            }
            let (lot, new) = step(&prev, &b, &m, &events);
            // a escondida nunca está na vista, e a marca dela é a que já havia, ou a da saída da vista com a marca
            for (&id, &mark) in b.hidden().iter() {
                prop_assert!(!ids(&new).contains(&id));
                if let Some(k) = new.marks.iter().find(|k| k.piece == id) {
                    let kept = prev.marks.contains(k);
                    let left = mark && prev.pieces.iter().any(|q| q.piece == id && q.pos == k.pos);
                    prop_assert!(kept || left, "{:?}", k);
                }
            }
            // o aliado à vista, salvo escondido, com os campos do dono só se o Mestre escolheu as intenções
            for (&id, &shows_intents) in b.allies().iter() {
                let q = new.pieces.iter().find(|q| q.piece == id);
                if b.hidden().contains(id) {
                    prop_assert!(q.is_none());
                } else {
                    prop_assert_eq!(q.map(|q| q.own.is_some()), Some(shows_intents));
                }
            }
            // quem age na movida e na ordem narradas vai à vista com os campos do dono
            let acting = |id: u32| new.pieces.iter().any(|q| q.piece == id && q.own.is_some());
            let party_or_seen = |id: u32| {
                b.pieces().get(id).is_some_and(|q| matches!(q.owner, Owner::Player(_)))
                    || new.pieces.iter().any(|q| q.piece == id)
            };
            let text = lot.as_ref().map(batch_json);
            if let Some(t) = &text {
                prop_assert!(!t.contains(r#""seq""#), "{}", t);
                prop_assert_eq!(batch_from_json(t).ok(), lot.clone());
            }
            for k in narration(&lot) {
                let ids: Vec<u32> = match &k {
                    EventKind::Moved { piece, .. } => {
                        prop_assert!(acting(*piece), "{:?}", k);
                        vec![*piece]
                    }
                    EventKind::Ordered { piece, order } => {
                        prop_assert!(acting(*piece), "{:?}", k);
                        let mut v = vec![*piece];
                        if let Order::Approach { target, .. } | Order::Follow { target, .. } = order {
                            v.push(*target);
                        }
                        v
                    }
                    EventKind::Entered { entries } => entries.iter().map(|x| x.piece).collect(),
                    EventKind::TickClosed { positions, refused, drops, .. } => {
                        prop_assert!(positions.is_empty());
                        refused.iter().map(|x| x.0).chain(drops.iter().map(|x| x.0)).collect()
                    }
                    EventKind::Clock(_) => Vec::new(),
                    other => {
                        prop_assert!(false, "{:?}", other);
                        Vec::new()
                    }
                };
                prop_assert!(ids.iter().all(|&id| party_or_seen(id)), "{:?}", k);
            }
            let snapshot = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
            let list = format!(
                "[{}]",
                events
                    .iter()
                    .map(|x| event_to_json(x).unwrap_or_else(|e| bad(&format!("{e}"))))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            // a chamada, nos números da audiência: o lote e a vista renumerados, e a prova central neles (a ordem
            // das mudanças inclusive)
            let a_prev = renumber_view(&prev, &fwd);
            let a_new = renumber_view(&new, &fwd);
            let a_lot = lot.as_ref().map(|l| renumber_batch(l, &fwd));
            let reply = wire::filter(&json(&a_prev), &snapshot, &map_json, "jogadores", &list, &hex);
            prop_assert_eq!(
                &reply,
                &format!(
                    r#"{{"lote":{},"vista":{},"hash_visao":"{}"}}"#,
                    a_lot.as_ref().map(batch_json).unwrap_or_else(|| "null".to_string()),
                    json(&a_new),
                    view_hash_text(&a_new)
                )
            );
            if let Some(l) = &a_lot {
                let got = apply_batch(&a_prev, l).unwrap_or_else(|e| bad(&format!("{e}")));
                prop_assert_eq!(json(&got), json(&a_new));
            }
            // nenhum número do motor sai: cada número de peça da resposta é a permutação de um da conta nativa, e
            // nenhum é número de peça do tabuleiro
            let native: BTreeSet<u64> = piece_numbers(&text.unwrap_or_default())
                .union(&piece_numbers(&json(&new)))
                .copied()
                .collect();
            let out = piece_numbers(&reply);
            let want: BTreeSet<u64> = native
                .iter()
                .filter_map(|&n| u32::try_from(n).ok())
                .map(|n| u64::from(fwd(n)))
                .collect();
            prop_assert_eq!(&out, &want);
            prop_assert!(
                out.iter().all(|&n| u32::try_from(n).map_or(true, |n| !b.pieces().contains(n))),
                "{:?}", out
            );
            // e a chave nunca sai
            prop_assert!(!reply.contains(&hex) && !reply.contains(&hex.to_uppercase()));
            prev = new;
        }
    }

    /// Dois mundos: a peça do Mestre começa no vão da secreta aberta e não revelada, em dois lugares que o grupo não vê, ou
    /// não existe. Se ela sai para o lado do grupo, o lote só depende de onde ela aparece, e não tem esbarrão nem porta; se
    /// sai para o outro lado, ou não chega a ser vista, o lote é o de um mundo sem ela.
    #[test]
    fn the_way_out_of_the_secret_gap_tells_nothing(
        (ax, ay) in (471_i32..530, 530_i32..571),
        (bx, by) in (471_i32..530, 530_i32..571),
        (x, y) in (400_i32..620, 430_i32..670),
        fight in any::<bool>(),
    ) {
        let (Some(a), Some(b), Some(none)) = (
            out_of_the_gap(Some((ax, ay)), (x, y), fight),
            out_of_the_gap(Some((bx, by)), (x, y), fight),
            out_of_the_gap(None, (x, y), fight),
        ) else {
            return Ok(());
        };
        for w in [&a, &b] {
            if !w.seen {
                prop_assert_eq!((&w.lot, &w.view), (&none.lot, &none.view));
            }
            prop_assert!(!w.lot.contains("esbarrou"), "{}", w.lot);
        }
        if a.end == b.end {
            prop_assert_eq!(a, b);
        }
    }

    /// O vazamento: o Mestre anda, vira, esconde, mostra, alia e desalia as peças de fora da vista, em lugares fora dela, e abre a
    /// secreta longe da vista. Cada uma dessas intenções dá lote nulo; e o lote da intenção seguinte do jogador é o mesmo, byte a
    /// byte, com ou sem elas (o `seq` andou, e não aparece).
    #[test]
    fn the_hidden_leaves_no_batch(
        moves in prop::collection::vec((3..6_u32, 520..970_i32, 30..380_i32, 0..6_u8), 1..8),
        secret in any::<bool>(),
        turn in any::<bool>(),
    ) {
        let (m, base) = table();
        let v0 = view(&base, &m, None);
        let mut hidden = base.clone();
        let mut prev = v0.clone();
        for &(id, x, y, what) in &moves {
            let intent = match what {
                0 => Intent::Face { piece: id, facing: dir(0, -1) },
                1 => Intent::Reposition { piece: id, to: p(x, y) },
                2 => Intent::Hide { piece: id, mark: x % 2 == 0 },
                3 => Intent::Show { piece: id },
                4 => Intent::Ally { piece: id, shows_intents: x % 2 == 0 },
                _ => Intent::Unally { piece: id },
            };
            let mut trial = hidden.clone();
            let Ok(events) = validate(&trial, &m, Role::Master, &intent) else {
                continue;
            };
            for e in &events {
                apply(&mut trial, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
            }
            let (lot, new) = filter(Some(&prev), &trial, &m, Audience::Players, &events);
            if ids(&new) == ids(&v0) {
                prop_assert_eq!(lot, None);
                hidden = trial;
                prev = new;
            }
        }
        if secret {
            let mut trial = hidden.clone();
            let events = door(&mut trial, &m, 2, DoorAction::Open);
            // só vale a secreta que segue escondida (o grupo não viu o vão)
            if trial.doors().get(2).is_some_and(|d| !d.revealed) {
                let (lot, new) = filter(Some(&prev), &trial, &m, Audience::Players, &events);
                prop_assert_eq!(lot, None);
                hidden = trial;
                prev = new;
            }
        }
        prop_assert_eq!(json(&prev), json(&v0));
        // a mesma intenção do jogador, nos dois tabuleiros
        let intent = if turn {
            Intent::Face { piece: 1, facing: dir(0, 1) }
        } else {
            Intent::Move { piece: 1, route: vec![p(300, 450), p(330, 460)], expect: p(300, 450) }
        };
        let lot_of = |mut b: Board, v: &View| {
            let events = act(&mut b, &m, Role::Player(7), &intent);
            filter(Some(v), &b, &m, Audience::Players, &events).0.as_ref().map(batch_json)
        };
        prop_assert_eq!(lot_of(hidden, &prev), lot_of(base, &v0));
    }
}
