//! A vista dos jogadores (ADR 0018, fatia a): o grupo, a visão pelo mapa dos jogadores, as portas conhecidas, as
//! marcas "visto por último", a vista sem memória, o JSON estrito e o hash. A prova central é a do vazamento: o
//! que o Mestre muda longe da vista do grupo não muda um byte da vista.

use centelha_grid::board::batch::{Change, ViewBatch, filter};
use centelha_grid::board::number::{Key, renumber_view, to_audience};
use centelha_grid::board::preview::{board_of, doors_in_sight, preview};
use centelha_grid::board::view::{Audience, LastSeen, View, project, seen, seen_now};
use centelha_grid::board::wire::{self, WireError, view_from_json, view_hash_text, view_to_json};
use std::time::Instant;

use centelha_grid::board::{
    Board, Bump, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply, undo, validate,
};
use centelha_grid::clock::{Action, ActionKind, ById, Clock, DeclareKey, Mode, MoveRefusal, Pace};
use centelha_grid::door::{DoorAction, DoorRefusal, Doors, sees_gap_middle, sees_opening};
use centelha_grid::geometry::{COORD_MAX, REACH_MAX};
use centelha_grid::ground::Support;
use centelha_grid::hash::Canonical;
use centelha_grid::map::{DoorState, Map, OpeningKind};
use centelha_grid::path::check_path;
use centelha_grid::sight::Viewer;
use centelha_grid::tick::Order;
use centelha_grid::timing::{Timing, TimingPhase};
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn map_with(walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// Uma parede em x = 500, de espessura 10: muro comum (0) de y 0 a 400, porta comum fechada (1) de 400 a 500,
/// porta secreta fechada (2) de 500 a 600, muro comum (3) de 600 a 1000. No mapa dos jogadores, a secreta se junta
/// ao muro 3, e a porta comum fica no muro 1.
const WALLS: &str = r#"{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
    {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
    "secreta": false, "quem_abre": "todos"},
    {"de": [500, 500], "ate": [500, 600], "espessura": 10, "tipo": "porta", "estado": "fechada",
    "secreta": true, "quem_abre": "todos"},
    {"de": [500, 600], "ate": [500, 1000], "espessura": 10, "tapa": true}"#;

fn room() -> Map {
    map_with(WALLS)
}

fn piece(x: i32, y: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, y),
        radius: 25,
        facing: Dir::new(1, 0).unwrap_or_else(|_| bad("direção")),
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
        key: None,
        swarm: None,
    }
}

fn master(b: &mut Board, m: &Map, intent: &Intent) {
    let events = validate(b, m, Role::Master, intent)
        .unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
}

fn place(b: &mut Board, m: &Map, id: u32, body: Piece) {
    master(b, m, &Intent::Place { piece: id, body });
}

fn door(b: &mut Board, m: &Map, wall: usize, action: DoorAction) {
    master(
        b,
        m,
        &Intent::Door {
            piece: None,
            wall,
            action,
        },
    );
}

fn to(b: &mut Board, m: &Map, id: u32, x: i32, y: i32) {
    master(
        b,
        m,
        &Intent::Reposition {
            piece: id,
            to: p(x, y),
        },
    );
}

fn view(b: &Board, m: &Map, before: Option<&View>) -> View {
    project(b, m, Audience::Players, before)
}

fn ids(v: &View) -> Vec<u32> {
    v.pieces.iter().map(|q| q.piece).collect()
}

fn door_state(v: &View, wall: usize) -> Option<DoorState> {
    v.doors.iter().find(|d| d.wall == wall).map(|d| d.state)
}

/// O muro tapa, a porta aberta deixa ver, e a peça do grupo vai sempre, com os campos do dono; a de fora vai só
/// com os do corpo.
#[test]
fn the_wall_and_the_open_door() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 2, piece(300, 900, Owner::Player(8)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    let v = view(&b, &m, None);
    assert_eq!(ids(&v), [1, 2], "a porta fechada tapa");
    assert!(v.pieces.iter().all(|q| q.own.is_some()));
    assert_eq!(
        v.pieces
            .first()
            .and_then(|q| q.own.as_ref())
            .map(|o| o.owner),
        Some(Owner::Player(7))
    );
    assert_eq!(v.tick, 1);
    door(&mut b, &m, 1, DoorAction::Open);
    let v = view(&b, &m, Some(&v));
    assert_eq!(ids(&v), [1, 2, 3], "pela porta aberta");
    let npc = v.pieces.iter().find(|q| q.piece == 3);
    assert_eq!(
        npc.map(|q| (q.pos, q.own.is_none())),
        Some((p(700, 450), true))
    );
    // no mapa dos jogadores a porta comum é o muro 1, e a secreta não é porta
    assert_eq!(
        v.doors
            .iter()
            .map(|d| (d.wall, d.state))
            .collect::<Vec<_>>(),
        [(1, DoorState::Open)]
    );
}

/// A secreta aberta sem ser revelada é muro para o grupo; revelada, deixa ver.
#[test]
fn the_hidden_open_secret_is_a_wall() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    // aberta antes de haver peça de jogador: ninguém viu, e ela segue escondida
    door(&mut b, &m, 2, DoorAction::Open);
    place(&mut b, &m, 1, piece(300, 550, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 550, Owner::Master));
    assert_eq!(b.doors().get(2).map(|d| d.revealed), Some(false));
    let v = view(&b, &m, None);
    assert_eq!(ids(&v), [1]);
    assert_eq!(v.doors.len(), 1, "a secreta não aparece como porta");
    door(&mut b, &m, 2, DoorAction::Reveal);
    let v = view(&b, &m, Some(&v));
    assert_eq!(ids(&v), [1, 3]);
    // revelada, ela é o muro 2 do mapa dos jogadores, aberta e vista
    assert_eq!(door_state(&v, 2), Some(DoorState::Open));
}

/// A peça caída atrás do muro baixo some; de pé, aparece. A peça atrás de outra aparece: a peça não tapa a vista.
#[test]
fn the_lying_piece_and_the_piece_behind() {
    let m = map_with(
        r#"{"de": [500, 0], "ate": [500, 1000], "espessura": 10, "tapa": true, "topo": 100}"#,
    );
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 200, Owner::Player(7)));
    place(&mut b, &m, 3, piece(540, 200, Owner::Master));
    assert_eq!(ids(&view(&b, &m, None)), [1, 3], "de pé, acima do muro");
    let mut lying = piece(540, 200, Owner::Master);
    lying.standing = false;
    let mut c = Board::new(&m, Mode::Pgr);
    place(&mut c, &m, 1, piece(300, 200, Owner::Player(7)));
    place(&mut c, &m, 3, lying);
    assert_eq!(ids(&view(&c, &m, None)), [1], "caída, atrás do muro");
    // a peça do Mestre logo atrás de outra, no meio da sala aberta
    let open = map_with("");
    let mut d = Board::new(&open, Mode::Pgr);
    place(&mut d, &open, 1, piece(100, 500, Owner::Player(7)));
    place(&mut d, &open, 3, piece(300, 500, Owner::Master));
    place(&mut d, &open, 4, piece(400, 500, Owner::Master));
    assert_eq!(ids(&view(&d, &open, None)), [1, 3, 4]);
}

/// A marca nasce quando a peça sai da vista, com a posição e o Tick da vista em que foi vista, fica enquanto ela
/// não volta, e some quando volta.
#[test]
fn the_mark_is_born_stays_and_goes() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    door(&mut b, &m, 1, DoorAction::Open);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    let v1 = view(&b, &m, None);
    assert_eq!(ids(&v1), [1, 3]);
    assert!(v1.marks.is_empty());
    to(&mut b, &m, 3, 700, 150);
    let v2 = view(&b, &m, Some(&v1));
    assert_eq!(ids(&v2), [1]);
    let mark = LastSeen {
        piece: 3,
        pos: p(700, 450),
        tick: 1,
    };
    assert_eq!(v2.marks, [mark]);
    // longe da vista, ela anda de novo: a marca não muda
    to(&mut b, &m, 3, 800, 150);
    let v3 = view(&b, &m, Some(&v2));
    assert_eq!(v3.marks, [mark]);
    assert_eq!(v3, v2);
    // volta à vista: a marca some
    to(&mut b, &m, 3, 700, 470);
    let v4 = view(&b, &m, Some(&v3));
    assert_eq!(ids(&v4), [1, 3]);
    assert!(v4.marks.is_empty());
}

/// A marca leva o Tick da vista anterior, que é quando o grupo viu a peça pela última vez.
#[test]
fn the_mark_takes_the_tick_of_the_view() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    door(&mut b, &m, 1, DoorAction::Open);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    let mut v1 = view(&b, &m, None);
    v1.tick = 5;
    to(&mut b, &m, 3, 700, 150);
    let v2 = view(&b, &m, Some(&v1));
    assert_eq!(v2.marks.iter().map(|k| k.tick).collect::<Vec<_>>(), [5]);
}

/// O aliado (fatia d3): é olho do grupo, escondido ou não. À vista, vai com os campos do dono (o Mestre) se o Mestre
/// escolheu as intenções, e só com os do corpo se não. Escondido, não vai, e a vista é a mesma de uma peça de jogador
/// no lugar dele, tirada a própria peça. Desmarcado, o que só ele via sai com a marca, e ele também.
#[test]
fn the_ally_in_the_view() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    place(&mut b, &m, 4, piece(700, 800, Owner::Master));
    let v = view(&b, &m, None);
    assert_eq!(ids(&v), [1], "a porta fechada tapa");
    let ally = |shows_intents: bool| Intent::Ally {
        piece: 4,
        shows_intents,
    };
    master(&mut b, &m, &ally(false));
    let v = view(&b, &m, Some(&v));
    assert_eq!(ids(&v), [1, 3, 4], "o aliado vê a peça 3");
    assert!(v.pieces.iter().skip(1).all(|q| q.own.is_none()));
    master(&mut b, &m, &ally(true));
    let v = view(&b, &m, Some(&v));
    let own = v
        .pieces
        .iter()
        .find(|q| q.piece == 4)
        .and_then(|q| q.own.as_ref());
    assert_eq!(own.map(|o| (o.owner, o.reach)), Some((Owner::Master, 100)));
    // a mesma escolha de novo é recusada, e o jogador não manda no aliado, como na peça que não existe
    assert_eq!(
        validate(&b, &m, Role::Master, &ally(true)),
        Err(Refusal::AlreadyAlly)
    );
    let face = |piece: u32| Intent::Face {
        piece,
        facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
    };
    for id in [4, 99] {
        assert_eq!(
            validate(&b, &m, Role::Player(7), &face(id)),
            Err(Refusal::NotYours)
        );
    }
    // escondido sem marca: sai da vista sem marca, e a peça 3 segue vista pelos olhos dele
    master(
        &mut b,
        &m,
        &Intent::Hide {
            piece: 4,
            mark: false,
        },
    );
    let hidden = view(&b, &m, Some(&v));
    assert_eq!(ids(&hidden), [1, 3]);
    assert!(hidden.marks.is_empty());
    // a mesma mesa com uma peça de jogador no lugar dele: a vista sem a própria peça é a mesma
    let mut twin = Board::new(&m, Mode::Pgr);
    place(&mut twin, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut twin, &m, 3, piece(700, 450, Owner::Master));
    place(&mut twin, &m, 4, piece(700, 800, Owner::Player(9)));
    let mut seen = view(&twin, &m, None);
    seen.pieces.retain(|q| q.piece != 4);
    assert_eq!(view(&b, &m, None), seen);
    // desmarcado escondido: a peça 3 sai com a marca
    master(&mut b, &m, &Intent::Unally { piece: 4 });
    let v = view(&b, &m, Some(&hidden));
    assert_eq!(ids(&v), [1]);
    assert_eq!(v.marks.iter().map(|k| k.piece).collect::<Vec<_>>(), [3]);
    assert_eq!(
        validate(&b, &m, Role::Master, &Intent::Unally { piece: 4 }),
        Err(Refusal::NotAlly)
    );
    // mostrado e aliado de novo, com as intenções; desmarcado à vista, sai com a marca como qualquer peça do Mestre
    master(&mut b, &m, &Intent::Show { piece: 4 });
    master(&mut b, &m, &ally(true));
    let v = view(&b, &m, Some(&v));
    assert_eq!(ids(&v), [1, 3, 4]);
    master(&mut b, &m, &Intent::Unally { piece: 4 });
    let v = view(&b, &m, Some(&v));
    assert_eq!(ids(&v), [1]);
    assert_eq!(
        v.marks.iter().map(|k| (k.piece, k.pos)).collect::<Vec<_>>(),
        [(3, p(700, 450)), (4, p(700, 800))]
    );
}

/// O aliado escondido revela a secreta que vê abrir (ADR 0018, item 14), e o lote traz só as portas: nada mais diz
/// que há um olho ali.
#[test]
fn the_hidden_ally_reveals_the_secret() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    let mut alone = b.clone();
    for board in [&mut b, &mut alone] {
        place(board, &m, 4, piece(700, 550, Owner::Master));
    }
    master(
        &mut b,
        &m,
        &Intent::Ally {
            piece: 4,
            shows_intents: true,
        },
    );
    master(
        &mut b,
        &m,
        &Intent::Hide {
            piece: 4,
            mark: false,
        },
    );
    let before = view(&b, &m, None);
    assert!(before.pieces.is_empty());
    let open = Intent::Door {
        piece: None,
        wall: 2,
        action: DoorAction::Open,
    };
    let events = validate(&b, &m, Role::Master, &open).unwrap_or_else(|e| bad(&format!("{e}")));
    for e in &events {
        apply(&mut b, &m, e).unwrap_or_else(|e| bad(&format!("{e}")));
    }
    assert_eq!(b.doors().get(2).map(|d| d.revealed), Some(true));
    let (batch, _) = filter(Some(&before), &b, &m, Audience::Players, &events);
    let Some(ViewBatch::Diff {
        changes, narration, ..
    }) = batch
    else {
        return bad("devia ser a diferença");
    };
    assert!(narration.is_empty());
    assert!(
        matches!(changes.as_slice(), [Change::Doors(_)]),
        "{changes:?}"
    );
    // sem o aliado, a peça do Mestre não revela
    master(&mut alone, &m, &open);
    assert_eq!(alone.doors().get(2).map(|d| d.revealed), Some(false));
}
/// O alvo da ordem do jogador (ADR 0018, item 11, fatia c1): só o que o grupo vê. O alvo que não existe, o que está
/// atrás da porta fechada e o escondido à vista dão a mesma recusa; à vista, vale. O Mestre segue mirando qualquer
/// peça que existe.
#[test]
fn the_order_target_must_be_seen() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    place(&mut b, &m, 4, piece(300, 800, Owner::Master));
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (3, 12, 5), (4, 12, 4)],
        },
    );
    let at = |target: u32, follow: bool| Intent::Order {
        piece: 1,
        order: if follow {
            Order::Follow { target, speed: 100 }
        } else {
            Order::Approach {
                target,
                speed: 100,
                jump: false,
            }
        },
    };
    let player = |b: &Board, intent: &Intent| validate(b, &m, Role::Player(7), intent).err();
    for follow in [false, true] {
        assert_eq!(player(&b, &at(4, follow)), None, "à vista");
        for target in [3, 99] {
            assert_eq!(
                player(&b, &at(target, follow)),
                Some(Refusal::BadOrder),
                "{target}"
            );
        }
        assert_eq!(validate(&b, &m, Role::Master, &at(3, follow)).err(), None);
    }
    // a porta aberta põe a peça 3 à vista; escondida, ela recusa como a que não existe
    door(&mut b, &m, 1, DoorAction::Open);
    assert_eq!(player(&b, &at(3, false)), None);
    master(
        &mut b,
        &m,
        &Intent::Hide {
            piece: 3,
            mark: true,
        },
    );
    assert_eq!(player(&b, &at(3, false)), Some(Refusal::BadOrder));
    assert_eq!(player(&b, &at(3, false)), player(&b, &at(99, false)));
    // a conferência do alvo vem antes da do relógio: na Recuperação da queda, o alvo à vista dá a recusa do
    // relógio, e o escondido, a mesma do que não existe
    master(&mut b, &m, &Intent::Fall { piece: 1, rest: 2 });
    assert_eq!(
        player(&b, &at(4, false)),
        Some(Refusal::Move(MoveRefusal::FallRest))
    );
    for follow in [false, true] {
        assert_eq!(player(&b, &at(3, follow)), Some(Refusal::BadOrder));
        assert_eq!(player(&b, &at(99, follow)), Some(Refusal::BadOrder));
    }
}

/// A porta longe da peça do jogador (ADR 0018, item 11, fatia c2): o alcance vem antes do `já está aberta` e do
/// `já está fechada`, para a recusa não dizer como está a porta que o grupo não vê. Atrás de um muro baixo que
/// tapa o vão, a porta fechada e a aberta dão a mesma recusa e a mesma vista; ao alcance, a recusa do estado volta.
#[test]
fn the_far_door_does_not_tell_its_state() {
    let m = map_with(&format!(
        r#"{WALLS}, {{"de": [400, 350], "ate": [400, 550], "espessura": 10, "tapa": true}}"#
    ));
    let mut a = Board::new(&m, Mode::Pgr);
    place(&mut a, &m, 1, piece(300, 450, Owner::Player(7)));
    let mut b = a.clone();
    door(&mut b, &m, 1, DoorAction::Open);
    assert_eq!(view(&a, &m, None), view(&b, &m, None));
    let act = |board: &Board, action| {
        validate(
            board,
            &m,
            Role::Player(7),
            &Intent::Door {
                piece: Some(1),
                wall: 1,
                action,
            },
        )
        .err()
    };
    for action in [DoorAction::Open, DoorAction::Close] {
        assert_eq!(act(&a, action), act(&b, action), "{action:?}");
    }
    assert_eq!(act(&a, DoorAction::Close), Some(Refusal::Reach));
    // ao alcance, do lado de lá do muro baixo: a porta aberta diz que já está aberta
    let mut near = b.clone();
    master(
        &mut near,
        &m,
        &Intent::Reposition {
            piece: 1,
            to: p(450, 450),
        },
    );
    assert_eq!(
        act(&near, DoorAction::Open),
        Some(Refusal::Door(DoorRefusal::AlreadyOpen))
    );
}

/// O corte rente (fatia c2): a rota passa a pouco mais de meio centímetro de um muro inclinado, ou de uma peça vista,
/// e para numa escondida logo adiante. O ponto arredondado do corte sai até meio centímetro da reta; ele recua até
/// não invadir nem o muro nem a peça vista, e o Mestre, recusado por toda peça de pé, anda a mesma rota cortada. O
/// esbarrou confere a peça, a outra e o lugar.
#[test]
fn the_cut_stays_clear_beside_a_wall_and_a_seen_piece() {
    // de (100, 100) a (900, 500): a distância de (x, y) ao eixo é |2y - x - 100| / √5. A rota anda na reta de
    // 2y - x - 100 = v, a pouco mais de 30 cm (raio 25 e meia espessura 5), e o y arredondado sobe meio centímetro
    // nos passos ímpares
    let m = map_with(r#"{"de": [100, 100], "ate": [900, 500], "espessura": 10, "tapa": false}"#);
    let mut cut = [0; 2];
    // abaixo do muro (v de -82 a -68), o meio centímetro vai para o muro; acima (v de 68 a 82), para a peça vista,
    // posta a 50,09 cm da reta, ao lado de onde a peça para
    for (side, starts) in [(0, 109..117), (1, 184..192)] {
        for start in starts {
            for i in 0..24 {
                let mut b = Board::new(&m, Mode::Pgr);
                let a = p(200, start);
                place(&mut b, &m, 1, piece(200, start, Owner::Player(7)));
                place(
                    &mut b,
                    &m,
                    3,
                    piece(560 + 2 * i, start + 180 + i, Owner::Master),
                );
                master(
                    &mut b,
                    &m,
                    &Intent::Hide {
                        piece: 3,
                        mark: false,
                    },
                );
                if side == 1 {
                    place(
                        &mut b,
                        &m,
                        4,
                        piece(494 + 2 * i, start + 203 + i, Owner::Master),
                    );
                    assert!(seen(&b, &m, Audience::Players).contains(&4));
                }
                let walk = |route: Vec<Point>| Intent::Move {
                    piece: 1,
                    route,
                    expect: a,
                };
                let events = validate(&b, &m, Role::Player(7), &walk(vec![a, p(800, start + 300)]))
                    .unwrap_or_else(|why| bad(&format!("{side} {start} {i}: {why}")));
                let kinds: Vec<EventKind> = events.iter().map(|e| e.kind.clone()).collect();
                let [
                    EventKind::Moved { path, .. },
                    EventKind::Bumped {
                        into: Bump::Piece(3),
                        pos,
                        ..
                    },
                ] = kinds.as_slice()
                else {
                    return bad(&format!("{side} {start} {i}: {kinds:?}"));
                };
                assert_eq!(path.last(), Some(pos));
                assert!(
                    validate(&b, &m, Role::Master, &walk(path.clone())).is_ok(),
                    "{side} {start} {i}: {path:?}"
                );
                let mut after = b.clone();
                for e in &events {
                    apply(&mut after, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
                }
                let wrong = |kind: EventKind| Event {
                    v: 2,
                    seq: after.seq() + 1,
                    kind,
                };
                let here = *pos;
                for kind in [
                    EventKind::Bumped {
                        piece: 1,
                        into: Bump::Piece(3),
                        pos: a,
                    },
                    EventKind::Bumped {
                        piece: 1,
                        into: Bump::Piece(1),
                        pos: here,
                    },
                    EventKind::Bumped {
                        piece: 1,
                        into: Bump::Piece(99),
                        pos: here,
                    },
                ] {
                    assert!(apply(&mut after.clone(), &m, &wrong(kind)).is_err());
                }
                cut[side] += 1;
            }
        }
    }
    assert_eq!(cut, [192, 192]);
}

/// O ponto do corte é o da reta arredondado ao centímetro mais perto: numa rota de inclinação 1 para 3, o x do ponto
/// fica a no máximo 1/3 de centímetro da reta.
#[test]
fn the_cut_rounds_to_the_nearest_centimetre() {
    let m = room();
    let mut seen_rest = [false; 3];
    for k in 0..30 {
        let mut b = Board::new(&m, Mode::Pgr);
        let a = p(100, 100);
        place(&mut b, &m, 1, piece(100, 100, Owner::Player(7)));
        place(&mut b, &m, 3, piece(160, 250 + k, Owner::Master));
        master(
            &mut b,
            &m,
            &Intent::Hide {
                piece: 3,
                mark: false,
            },
        );
        let got = validate(
            &b,
            &m,
            Role::Player(7),
            &Intent::Move {
                piece: 1,
                route: vec![a, p(200, 400)],
                expect: a,
            },
        )
        .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
        let Ok([EventKind::Moved { .. }, EventKind::Bumped { pos, .. }]) = got.as_deref() else {
            return bad(&format!("{k}: {got:?}"));
        };
        let j = pos.y() - 100;
        assert!((3 * (pos.x() - 100) - j).abs() <= 1, "{k}: {pos:?}");
        seen_rest[usize::try_from(j.rem_euclid(3)).unwrap_or(0)] = true;
    }
    assert_eq!(seen_rest, [true; 3]);
}

/// Duas escondidas encostam no mesmo passo, uma de cada lado da rota: o esbarrou diz a de menor número.
#[test]
fn the_bump_names_the_lower_number() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(100, 450, Owner::Player(7)));
    for (id, y) in [(4, 420), (3, 480)] {
        place(&mut b, &m, id, piece(300, y, Owner::Master));
        master(
            &mut b,
            &m,
            &Intent::Hide {
                piece: id,
                mark: false,
            },
        );
    }
    let got = validate(
        &b,
        &m,
        Role::Player(7),
        &Intent::Move {
            piece: 1,
            route: vec![p(100, 450), p(400, 450)],
            expect: p(100, 450),
        },
    )
    .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
    // encostam a 40 cm em x (30 em y, 50 entre os centros); a peça para 3 cm antes, a 2 cm ou mais de encostar
    assert_eq!(
        got,
        Ok(vec![
            EventKind::Moved {
                piece: 1,
                path: vec![p(100, 450), p(257, 450)],
                cost: 157_000
            },
            EventKind::Bumped {
                piece: 1,
                into: Bump::Piece(3),
                pos: p(257, 450)
            }
        ])
    );
}
/// A rota do jogador pela vista (ADR 0018, item 11, fatia c2): a peça que o grupo vê recusa a rota, como antes; a
/// que ele não vê, escondida ou só atrás de um muro, corta a rota no contato, com o `esbarrou`. O Mestre vê tudo e
/// é recusado pelas duas.
#[test]
fn the_route_stops_at_the_unseen() {
    // um muro baixo que tapa a vista de (200, 300) a (400, 300), no meio do lado do grupo
    let m = map_with(&format!(
        r#"{WALLS}, {{"de": [200, 300], "ate": [400, 300], "espessura": 10, "tapa": true}}"#
    ));
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    let walk = |route: &[(i32, i32)]| Intent::Move {
        piece: 1,
        route: route.iter().map(|&(x, y)| p(x, y)).collect(),
        expect: p(300, 450),
    };
    let kinds = |b: &Board, role, intent: &Intent| {
        validate(b, &m, role, intent).map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    let down = walk(&[(300, 450), (300, 800)]);
    // a peça vista recusa
    place(&mut b, &m, 3, piece(300, 650, Owner::Master));
    assert_eq!(
        kinds(&b, Role::Player(7), &down),
        Err(Refusal::Blocked { segment: 0 })
    );
    // escondida, corta: a peça para junto dela (centros a 52 cm: a folga do que o jogador não vê), e o esbarrou diz em
    master(
        &mut b,
        &m,
        &Intent::Hide {
            piece: 3,
            mark: false,
        },
    );
    let cut = kinds(&b, Role::Player(7), &down);
    let Ok(cut) = cut else {
        return bad(&format!("{cut:?}"));
    };
    assert!(
        matches!(cut.as_slice(), [
            EventKind::Moved { piece: 1, path, .. },
            EventKind::Bumped { piece: 1, into: Bump::Piece(3), pos },
        ] if *path == vec![p(300, 450), p(300, 598)] && *pos == p(300, 598)),
        "{cut:?}"
    );
    assert_eq!(
        kinds(&b, Role::Master, &walk(&[(300, 450), (300, 800)])),
        Err(Refusal::Blocked { segment: 0 })
    );
    // aplicar: a peça para ali, e o esbarrou confere
    let mut after = b.clone();
    let events =
        validate(&after, &m, Role::Player(7), &down).unwrap_or_else(|e| bad(&format!("{e}")));
    for e in &events {
        apply(&mut after, &m, e).unwrap_or_else(|e| bad(&format!("{e}")));
    }
    assert_eq!(after.pieces().get(1).map(|q| q.pos), Some(p(300, 598)));
    // encostada desde o começo: só o esbarrou, sem movida
    master(
        &mut b,
        &m,
        &Intent::Reposition {
            piece: 3,
            to: p(300, 500),
        },
    );
    assert_eq!(
        kinds(&b, Role::Player(7), &down),
        Ok(vec![EventKind::Bumped {
            piece: 1,
            into: Bump::Piece(3),
            pos: p(300, 450)
        }])
    );
    master(&mut b, &m, &Intent::Remove { piece: 3 });
    // a peça comum atrás do muro baixo: o grupo não a vê, e ela corta a rota no terceiro trecho
    place(&mut b, &m, 4, piece(300, 200, Owner::Master));
    assert!(!seen(&b, &m, Audience::Players).contains(&4));
    let around = Intent::Move {
        piece: 1,
        route: vec![p(300, 450), p(150, 450), p(150, 200), p(450, 200)],
        expect: p(300, 450),
    };
    let got = kinds(&b, Role::Player(7), &around);
    assert!(
        matches!(got.as_ref().map(Vec::as_slice), Ok([
            EventKind::Moved { path, .. },
            EventKind::Bumped { into: Bump::Piece(4), pos, .. },
        ]) if path.len() == 4 && path.last() == Some(&p(248, 200)) && *pos == p(248, 200)),
        "{got:?}"
    );
}
/// O número de uma peça do grupo tirada e posto de novo numa peça do Mestre longe da vista: a peça nova nunca foi
/// vista, e não ganha marca no lugar da antiga.
#[test]
fn the_reused_number_has_no_mark() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 5, piece(300, 800, Owner::Player(8)));
    let v1 = view(&b, &m, None);
    master(&mut b, &m, &Intent::Remove { piece: 5 });
    place(&mut b, &m, 5, piece(800, 150, Owner::Master));
    let v2 = view(&b, &m, Some(&v1));
    assert_eq!(ids(&v2), [1]);
    assert!(v2.marks.is_empty());
}

/// A porta conta como vista pelo meio do vão: a peça que vê a ponta do trecho, mas não o meio, não vê a porta.
#[test]
fn the_door_counts_by_the_middle() {
    // um poste fino em x = 400, de y 440 a 460, entre o jogador e o meio da porta comum
    let m = map_with(&format!(
        r#"{WALLS}, {{"de": [400, 440], "ate": [400, 460], "espessura": 10, "tapa": true}}"#
    ));
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    door(&mut b, &m, 1, DoorAction::Open);
    let eye = view(&b, &m, None);
    let watcher = Viewer {
        pos: p(300, 450),
        radius: 25,
        foot: 0,
        height: 170,
    };
    let (players, _) = b.doors().players_map(&m);
    let states = b.doors().players_states(&m);
    assert!(
        sees_opening(&players, &states, &[watcher], 1),
        "a ponta à vista"
    );
    assert!(!sees_gap_middle(&players, &states, &[watcher], 1));
    assert_eq!(door_state(&eye, 1), Some(DoorState::Closed), "o meio não");
}

/// A peça tirada do tabuleiro à vista não deixa marca; a tirada longe da vista deixa a marca onde o grupo a viu.
#[test]
fn the_piece_removed_in_sight_and_far() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    door(&mut b, &m, 1, DoorAction::Open);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    place(&mut b, &m, 4, piece(700, 470 + 60, Owner::Master));
    let v1 = view(&b, &m, None);
    assert_eq!(ids(&v1), [1, 3, 4]);
    master(&mut b, &m, &Intent::Remove { piece: 3 });
    let v2 = view(&b, &m, Some(&v1));
    assert_eq!(ids(&v2), [1, 4]);
    assert!(v2.marks.is_empty(), "tirada à vista");
    to(&mut b, &m, 4, 800, 150);
    let v3 = view(&b, &m, Some(&v2));
    assert_eq!(v3.marks.iter().map(|k| k.piece).collect::<Vec<_>>(), [4]);
    master(&mut b, &m, &Intent::Remove { piece: 4 });
    let v4 = view(&b, &m, Some(&v3));
    assert_eq!(v4.marks, v3.marks, "tirada longe da vista: a marca fica");
}

/// A sala com uma parede baixa de lado, que tapa a vista do canto de cima para a porta comum.
fn room_with_screen() -> Map {
    map_with(&format!(
        r#"{WALLS}, {{"de": [0, 300], "ate": [480, 300], "espessura": 10, "tapa": true}}"#
    ))
}

/// A porta longe da vista guarda o estado que o grupo conhece; vista de novo, mostra o de agora. Sem a vista
/// anterior (o servidor a perdeu), a vista sai sem memória: sem marcas, e a porta que o grupo não vê no estado
/// do mapa dos jogadores, nunca no de agora.
#[test]
fn the_far_door_and_the_lost_memory() {
    let m = room_with_screen();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    door(&mut b, &m, 1, DoorAction::Open);
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    let v1 = view(&b, &m, None);
    assert_eq!(door_state(&v1, 1), Some(DoorState::Open));
    // o jogador vai para trás da parede baixa; o Mestre fecha a porta longe da vista
    to(&mut b, &m, 1, 200, 100);
    let v2 = view(&b, &m, Some(&v1));
    assert_eq!(ids(&v2), [1]);
    door(&mut b, &m, 1, DoorAction::Close);
    let v3 = view(&b, &m, Some(&v2));
    assert_eq!(door_state(&v3, 1), Some(DoorState::Open), "o grupo lembra");
    assert_eq!(v3.marks.len(), 1);
    // o servidor perdeu a vista anterior: nada lembrado
    let lost = view(&b, &m, None);
    assert!(lost.marks.is_empty());
    assert_eq!(door_state(&lost, 1), Some(DoorState::Closed));
    // com a porta aberta longe da vista e sem memória, ela sai como o mapa diz (fechada), e não aberta
    door(&mut b, &m, 1, DoorAction::Open);
    let lost = view(&b, &m, None);
    assert_eq!(door_state(&lost, 1), Some(DoorState::Closed));
    assert_eq!(ids(&lost), [1]);
    // de volta à vista da porta, o estado de agora
    to(&mut b, &m, 1, 300, 450);
    let v4 = view(&b, &m, Some(&v3));
    assert_eq!(door_state(&v4, 1), Some(DoorState::Open));
}

/// A porta lembrada segue pelas pontas do trecho quando o Mestre revela uma secreta e os números dos muros do mapa
/// dos jogadores mudam.
#[test]
fn the_remembered_door_follows_the_reveal() {
    // a secreta (0) se junta ao muro 1 no mapa dos jogadores; a porta comum (2) vira o muro 1 dele
    let m = map_with(
        r#"{"de": [500, 0], "ate": [500, 100], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "todos"},
        {"de": [500, 100], "ate": [500, 400], "espessura": 10, "tapa": true},
        {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"},
        {"de": [500, 500], "ate": [500, 1000], "espessura": 10, "tapa": true},
        {"de": [0, 300], "ate": [480, 300], "espessura": 10, "tapa": true}"#,
    );
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    door(&mut b, &m, 2, DoorAction::Open);
    let v1 = view(&b, &m, None);
    assert_eq!(door_state(&v1, 1), Some(DoorState::Open));
    to(&mut b, &m, 1, 200, 100);
    let v2 = view(&b, &m, Some(&v1));
    door(&mut b, &m, 2, DoorAction::Close);
    door(&mut b, &m, 0, DoorAction::Reveal);
    let v3 = view(&b, &m, Some(&v2));
    // a porta comum agora é o muro 2 do mapa dos jogadores, e o grupo lembra dela aberta
    assert_eq!(door_state(&v3, 2), Some(DoorState::Open));
    assert_eq!(door_state(&v3, 0), Some(DoorState::Closed));
    assert_eq!(v3.doors.len(), 2);
}

/// Três secretas no mesmo muro, reveladas uma de cada vez (ADR 0018, item 11: a revelação é porta a porta). A
/// parede em x = 500 tem muro de 0 a 200, a secreta A (1) de 200 a 300, muro de 300 a 400, a secreta B (3) de 400
/// a 500, a secreta C (4) de 500 a 600, colada na B, e muro de 600 a 1000. As três foram abertas antes de haver
/// peça de jogador, e seguem escondidas. A cada revelação, só a revelada vira porta no mapa dos jogadores, aberta na vista, com a peça de
/// trás dela à vista, e o jogador a usa pelo número dela; as outras seguem muro, juntas aos vizinhos, e a porta
/// nelas é recusada como no muro comum.
#[test]
fn three_secrets_in_one_wall_revealed_one_at_a_time() {
    let secret = |a: i32, z: i32| {
        format!(
            r#"{{"de": [500, {a}], "ate": [500, {z}], "espessura": 10, "tipo": "porta", "estado": "fechada",
            "secreta": true, "quem_abre": "todos"}}"#
        )
    };
    let m = map_with(&format!(
        r#"{{"de": [500, 0], "ate": [500, 200], "espessura": 10, "tapa": true}}, {},
        {{"de": [500, 300], "ate": [500, 400], "espessura": 10, "tapa": true}}, {}, {},
        {{"de": [500, 600], "ate": [500, 1000], "espessura": 10, "tapa": true}}"#,
        secret(200, 300),
        secret(400, 500),
        secret(500, 600),
    ));
    // os muros do mapa dos jogadores: (número, de y, até y, se é porta)
    let walls_of = |b: &Board| -> Vec<(usize, i64, i64, bool)> {
        let text = b.doors().players_map(&m).0.to_json();
        let v: serde_json::Value =
            serde_json::from_str(&text).unwrap_or_else(|e| bad(&format!("{e}")));
        v["muros"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(i, w)| {
                let (a, z) = (
                    w["de"][1].as_i64().unwrap_or(-1),
                    w["ate"][1].as_i64().unwrap_or(-1),
                );
                (i, a.min(z), a.max(z), w.get("tipo").is_some())
            })
            .collect()
    };
    // o muro do mapa dos jogadores que passa pelo meio do trecho
    let wall_at = |b: &Board, y: i64| -> (usize, i64, i64, bool) {
        walls_of(b)
            .into_iter()
            .find(|&(_, a, z, _)| a < y && y < z)
            .unwrap_or_else(|| bad(&format!("nenhum muro em {y}")))
    };
    let close = |b: &Board, wall: usize, y: i32| {
        let mut near = b.clone();
        to(&mut near, &m, 1, 440, y);
        validate(
            &near,
            &m,
            Role::Player(7),
            &Intent::Door {
                piece: Some(1),
                wall,
                action: DoorAction::Close,
            },
        )
    };
    // a peça do jogador bem em frente ao trecho, na altura da peça de trás: a vista dela só passa por ele
    let behind_seen = |b: &Board, y: i32, behind: u32| {
        let mut near = b.clone();
        to(&mut near, &m, 1, 460, y);
        ids(&view(&near, &m, None)).contains(&behind)
    };
    let mut b = Board::new(&m, Mode::Pgr);
    // abertas antes de haver peça de jogador: ninguém viu, e elas seguem escondidas (abrir à vista revelaria)
    for wall in [1, 3, 4] {
        door(&mut b, &m, wall, DoorAction::Open);
    }
    place(&mut b, &m, 1, piece(200, 400, Owner::Player(7)));
    place(&mut b, &m, 11, piece(560, 250, Owner::Master));
    place(&mut b, &m, 12, piece(560, 450, Owner::Master));
    place(&mut b, &m, 13, piece(560, 550, Owner::Master));
    assert!(
        [1, 3, 4]
            .iter()
            .all(|&w| b.doors().get(w).is_some_and(|d| !d.revealed))
    );
    let mut before = view(&b, &m, None);
    assert_eq!(ids(&before), [1]);
    assert!(before.doors.is_empty());
    assert!(walls_of(&b).iter().all(|w| !w.3));
    let spans = [
        (1_usize, 200, 300, 11),
        (3, 400, 500, 12),
        (4, 500, 600, 13),
    ];
    assert!(
        spans
            .iter()
            .all(|&(_, a, z, behind)| !behind_seen(&b, (a + z) / 2, behind))
    );
    let mut revealed: Vec<usize> = Vec::new();
    for wall in [3, 1, 4] {
        door(&mut b, &m, wall, DoorAction::Reveal);
        revealed.push(wall);
        let v = view(&b, &m, Some(&before));
        assert_eq!(v.doors.len(), revealed.len(), "depois de revelar {wall}");
        for &(w, a, z, behind) in &spans {
            let mid = (a + z) / 2;
            let (number, from, to_y, is_door) = wall_at(&b, i64::from(mid));
            if revealed.contains(&w) {
                // porta comum no mapa dos jogadores, só o trecho dela, aberta e vista, com a peça de trás à vista
                assert!(is_door, "{w} depois de revelar {wall}");
                assert_eq!((from, to_y), (i64::from(a), i64::from(z)));
                assert_eq!(door_state(&v, number), Some(DoorState::Open), "{w}");
                assert!(behind_seen(&b, mid, behind), "a peça atrás de {w}");
                assert!(close(&b, number, mid).is_ok(), "{w} pelo número {number}");
            } else {
                // muro, junto aos vizinhos, e a peça de trás fora da vista
                assert!(!is_door, "{w} depois de revelar {wall}");
                assert!(to_y - from > i64::from(z - a), "{w} junto aos vizinhos");
                assert!(!behind_seen(&b, mid, behind), "a peça atrás de {w}");
                assert_eq!(
                    close(&b, number, mid),
                    Err(Refusal::Door(DoorRefusal::NotAnOpening)),
                    "{w}"
                );
            }
        }
        before = v;
    }
}

/// O mapa dos jogadores em dois mundos (a chamada `mapa_jogadores`): a parede em x = 500 com a porta comum de 400
/// a 500 e o resto muro, contra a mesma parede com secretas não reveladas em lugares diferentes (uma, duas
/// coladas, uma aberta pelo Mestre antes de haver jogador, uma no outro trecho), dá o mesmo texto, byte a byte,
/// e com a mesma numeração. Revelada, a secreta muda o mapa dos jogadores, e só ela.
#[test]
fn the_players_map_in_two_worlds() {
    let wall = |a: i32, z: i32| {
        format!(r#"{{"de": [500, {a}], "ate": [500, {z}], "espessura": 10, "tapa": true}}"#)
    };
    let secret = |a: i32, z: i32| {
        format!(
            r#"{{"de": [500, {a}], "ate": [500, {z}], "espessura": 10, "tipo": "porta", "estado": "fechada",
            "secreta": true, "quem_abre": "todos"}}"#
        )
    };
    let common = r#"{"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"}"#;
    let call = |m: &Map, open: &[usize], reveal: &[usize]| {
        let mut b = Board::new(m, Mode::Pgr);
        for &w in open {
            door(&mut b, m, w, DoorAction::Open);
        }
        for &w in reveal {
            door(&mut b, m, w, DoorAction::Reveal);
        }
        place(&mut b, m, 1, piece(200, 450, Owner::Player(7)));
        let snap = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
        wire::players_map(&snap, &m.to_json())
    };
    let plain = map_with(&format!("{}, {common}, {}", wall(0, 400), wall(500, 1000)));
    let want = call(&plain, &[], &[]);
    assert!(want.starts_with(r#"{"mapa":{"#), "{want}");
    let one = map_with(&format!(
        "{}, {common}, {}, {}",
        wall(0, 400),
        secret(500, 600),
        wall(600, 1000)
    ));
    let two = map_with(&format!(
        "{}, {common}, {}, {}, {}",
        wall(0, 400),
        secret(500, 550),
        secret(550, 600),
        wall(600, 1000)
    ));
    let other_side = map_with(&format!(
        "{}, {}, {}, {common}, {}",
        wall(0, 100),
        secret(100, 200),
        wall(200, 400),
        wall(500, 1000)
    ));
    assert_eq!(call(&one, &[], &[]), want, "uma secreta");
    assert_eq!(call(&one, &[2], &[]), want, "uma secreta aberta");
    assert_eq!(call(&two, &[], &[]), want, "duas coladas");
    assert_eq!(call(&two, &[2, 3], &[]), want, "duas coladas abertas");
    assert_eq!(call(&other_side, &[1], &[]), want, "no outro trecho");
    // revelada, a secreta vira porta, e a outra segue muro
    let revealed = call(&two, &[], &[2]);
    assert_ne!(revealed, want);
    let doors = |text: &str| -> Vec<(i64, i64)> {
        let v: serde_json::Value =
            serde_json::from_str(text).unwrap_or_else(|e| bad(&format!("{e}")));
        v["mapa"]["muros"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .iter()
            .filter(|w| w.get("tipo").is_some())
            .map(|w| {
                (
                    w["de"][1].as_i64().unwrap_or(-1),
                    w["ate"][1].as_i64().unwrap_or(-1),
                )
            })
            .collect()
    };
    assert_eq!(doors(&want), [(400, 500)]);
    assert_eq!(doors(&revealed), [(400, 500), (500, 550)]);
    // sem porta comum: o mapa sem abertura nenhuma (na versão 3 e na 4) contra o só com secretas não reveladas,
    // byte a byte; a versão sai 3 nos três, senão ela diria que há secreta
    let bare = |version: u8, walls: &str| {
        let text = format!(
            r#"{{"version": {version}, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000,
            "altura": 1000, "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
            "muros": [{walls}], "beiras": []}}"#
        );
        Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
    };
    let whole = wall(0, 1000);
    let v3 = call(&bare(3, &whole), &[], &[]);
    assert!(v3.starts_with(r#"{"mapa":{"version":3,"#), "{v3}");
    assert_eq!(
        call(&bare(4, &whole), &[], &[]),
        v3,
        "a versão 4 sem abertura"
    );
    let hidden = format!(
        "{}, {}, {}",
        wall(0, 500),
        secret(500, 600),
        wall(600, 1000)
    );
    assert_eq!(
        call(&bare(4, &hidden), &[], &[]),
        v3,
        "só a secreta não revelada"
    );
    assert_eq!(
        call(&bare(4, &hidden), &[1], &[]),
        v3,
        "só a secreta aberta e não revelada"
    );
    // revelada, ela é abertura, e a versão é a 4
    assert!(call(&bare(4, &hidden), &[], &[1]).starts_with(r#"{"mapa":{"version":4,"#));
}

/// O JSON da vista: canônico, lido e escrito de novo dá o mesmo texto, e a leitura é estrita.
#[test]
fn the_view_json() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    door(&mut b, &m, 1, DoorAction::Open);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    let v1 = view(&b, &m, None);
    to(&mut b, &m, 3, 700, 150);
    place(&mut b, &m, 4, piece(700, 470, Owner::Master));
    let v = view(&b, &m, Some(&v1));
    let text = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        text,
        concat!(
            r#"{"v":1,"audiencia":"jogadores","tick":1,"modo":"pgr","pecas":["#,
            r#"{"peca":1,"pos":[300,450],"direcao":[1,0],"raio":25,"altura":170,"lado":0,"de_pe":true,"#,
            r#""apoio":"bipede","aliado":false,"dono":7,"alcance":100,"passos":{"batalha":250,"arranque":600,"corrida":900},"#,
            r#""fase":null,"golpe":null,"tempo":null,"ordem":null},"#,
            r#"{"peca":4,"pos":[700,470],"direcao":[1,0],"raio":25,"altura":170,"lado":1,"de_pe":true,"#,
            r#""apoio":"bipede","aliado":false}],"#,
            r#""portas":[{"muro":1,"pontas":[[500,400],[500,500]],"estado":"aberta"}],"#,
            r#""marcas":[{"peca":3,"pos":[700,450],"tick":1}]}"#
        )
    );
    let back = view_from_json(&text).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(back, v);
    assert_eq!(view_to_json(&back).ok().as_deref(), Some(text.as_str()));
    // as grafias do jsonb: outra ordem e espaços
    let spaced = text
        .replacen(
            r#"{"v":1,"audiencia":"jogadores","#,
            r#"{"audiencia":"jogadores","v":1,"#,
            1,
        )
        .replace(',', ", ");
    assert!(spaced.starts_with(r#"{"audiencia":"jogadores", "v":1, "#));
    assert_eq!(view_from_json(&spaced).ok(), Some(v.clone()));
    // o que a leitura recusa
    let refused = [
        text.replace(r#""v":1"#, r#""v":2"#),
        text.replace(r#""audiencia":"jogadores""#, r#""audiencia":"mestre""#),
        text.replace(r#""golpe":null,"tempo""#, r#""golpe":0,"tempo""#),
        text.replace(r#","tempo":null"#, ""),
        text.replace(r#","ordem":null"#, ""),
        text.replace(r#""ordem":null"#, r#""ordem":1"#),
        text.replace(r#""tempo":null"#, r#""tempo":{}"#),
        text.replace(r#""fase":null"#, r#""fase":"golpe""#),
        text.replace(r#""aliado":false}]"#, r#""aliado":false,"alcance":100}]"#),
        text.replace(r#""aliado":false}]"#, r#""aliado":0}]"#),
        text.replace(r#","aliado":false}]"#, "}]"),
        text.replace(r#""aliado":false,"dono""#, r#""dono""#),
        text.replace(r#","golpe":null"#, ""),
        text.replace(r#""peca":4"#, r#""peca":0"#),
        text.replace(r#""marcas":[{"peca":3"#, r#""marcas":[{"peca":4"#),
        text.replace(
            r#""pontas":[[500,400],[500,500]]"#,
            r#""pontas":[[500,400]]"#,
        ),
        text.replace(
            r#""modo":"pgr","pecas""#,
            r#""modo":"pgr","extra":0,"pecas""#,
        ),
        text.replace(r#","modo":"pgr""#, ""),
        text.replace(r#""modo":"pgr""#, r#""modo":"PGR""#),
        text.replace(r#""modo":"pgr""#, r#""modo":0"#),
        many(&text, 1025),
        doors(&text, [3, 1]),
        doors(&text, [1, 1]),
    ];
    for t in &refused {
        assert_ne!(t, &text);
        assert!(view_from_json(t).is_err(), "devia recusar: {t}");
    }
    // o aliado à vista vai marcado, com ou sem os campos do dono
    let ally = text.replace(
        r#""lado":1,"de_pe":true,"apoio":"bipede","aliado":false}"#,
        r#""lado":1,"de_pe":true,"apoio":"bipede","aliado":true}"#,
    );
    assert_ne!(ally, text);
    assert_eq!(
        view_from_json(&ally).map(|v| v.pieces.iter().map(|q| q.ally).collect::<Vec<_>>()),
        Ok(vec![false, true])
    );
    assert_eq!(
        view_from_json(&ally).map(|v| view_to_json(&v)),
        Ok(Ok(ally.clone()))
    ); // o modo simplificado vai e volta
    let simple = text.replace(r#""modo":"pgr""#, r#""modo":"simplificado""#);
    assert_eq!(
        view_from_json(&simple).map(|v| v.mode),
        Ok(Mode::Simplified)
    );
    assert_eq!(
        view_from_json(&simple).map(|v| view_to_json(&v)),
        Ok(Ok(simple.clone()))
    );
    // o limite e a ordem certa passam: a recusa acima é pela contagem e pela ordem
    assert_eq!(
        view_from_json(&many(&text, 1024)).map(|v| v.pieces.len()),
        Ok(1024)
    );
    assert!(view_from_json(&doors(&text, [1, 3])).is_ok());
}

/// A vista `text` com `n` peças de fora do grupo no lugar das dela, de número 10 em diante (a marca da peça 3
/// segue de fora).
fn many(text: &str, n: u32) -> String {
    let pieces: Vec<String> = (10..10 + n)
        .map(|id| {
            format!(
                r#"{{"peca":{id},"pos":[700,470],"direcao":[1,0],"raio":25,"altura":170,"lado":1,"de_pe":true,"apoio":"bipede","aliado":false}}"#
            )
        })
        .collect();
    let (head, rest) = text
        .split_once(r#""pecas":["#)
        .unwrap_or_else(|| bad("pecas"));
    let (_, tail) = rest
        .split_once(r#"],"portas""#)
        .unwrap_or_else(|| bad("portas"));
    format!(r#"{head}"pecas":[{}],"portas"{tail}"#, pieces.join(","))
}

/// A vista `text` com duas portas, nos muros dados, nessa ordem.
fn doors(text: &str, walls: [u32; 2]) -> String {
    let list: Vec<String> = walls
        .iter()
        .map(|w| {
            format!(
                r#"{{"muro":{w},"pontas":[[500,{0}],[500,{1}]],"estado":"aberta"}}"#,
                w * 100,
                w * 100 + 50
            )
        })
        .collect();
    let (head, rest) = text
        .split_once(r#""portas":["#)
        .unwrap_or_else(|| bad("portas"));
    let (_, tail) = rest
        .split_once(r#"],"marcas""#)
        .unwrap_or_else(|| bad("marcas"));
    format!(r#"{head}"portas":[{}],"marcas"{tail}"#, list.join(","))
}

/// As oito formas da fase de uma peça do grupo: cada uma faz a ida e volta do JSON, e os bytes do hash são
/// distintos entre elas.
#[test]
fn the_phases() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    let base = view(&b, &m, None);
    let phases = [
        None,
        Some(TimingPhase::Idle),
        Some(TimingPhase::OutOfCombat),
        Some(TimingPhase::Windup),
        Some(TimingPhase::Blow(0)),
        Some(TimingPhase::Blow(2)),
        Some(TimingPhase::Recovery),
        Some(TimingPhase::Debt),
        Some(TimingPhase::FallRest),
    ];
    let mut words = Vec::new();
    let mut hashes = Vec::new();
    for phase in phases {
        let mut v = base.clone();
        if let Some(own) = v.pieces.first_mut().and_then(|q| q.own.as_mut()) {
            own.phase = phase;
        }
        let text = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(view_from_json(&text).ok(), Some(v.clone()), "{text}");
        let at = text.find(r#""fase":"#).unwrap_or_else(|| bad("fase"));
        words.push(
            text[at..]
                .split(r#","tempo""#)
                .next()
                .unwrap_or("")
                .to_string(),
        );
        let mut c = Canonical::new();
        v.write(&mut c);
        hashes.push((c.as_bytes().to_vec(), v.hash()));
    }
    assert_eq!(
        words,
        [
            r#""fase":null,"golpe":null"#,
            r#""fase":"livre","golpe":null"#,
            r#""fase":"fora_da_luta","golpe":null"#,
            r#""fase":"preparo","golpe":null"#,
            r#""fase":"golpe","golpe":0"#,
            r#""fase":"golpe","golpe":2"#,
            r#""fase":"recuperacao","golpe":null"#,
            r#""fase":"divida","golpe":null"#,
            r#""fase":"queda","golpe":null"#,
        ]
    );
    for (i, a) in hashes.iter().enumerate() {
        for b in &hashes[i + 1..] {
            assert_ne!(a.0, b.0, "os bytes do hash");
            assert_ne!(a.1, b.1, "o hash");
        }
    }
}

/// A chave de teste do combate.
const KEY: &str = "000102030405060708090a0b0c0d0e0f";

/// A chamada `vista`: a resposta nos números da audiência, a audiência, a chave e a vista anterior que não se lê.
#[test]
fn the_view_call() {
    let m = room();
    let map_json = m.to_json();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    let snapshot = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let key = Key::from_hex(KEY).unwrap_or_else(|| bad("chave"));
    let v = renumber_view(&view(&b, &m, None), &|id| {
        to_audience(&key, Audience::Players, id)
    });
    assert_ne!(v.pieces[0].piece, 1);
    let text = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        wire::view(&snapshot, &map_json, "jogadores", "", KEY),
        format!(
            r#"{{"vista":{text},"hash_visao":"{}"}}"#,
            view_hash_text(&v)
        )
    );
    // com a vista anterior, a mesma (nada mudou)
    assert_eq!(
        wire::view(&snapshot, &map_json, "jogadores", &text, KEY),
        wire::view(&snapshot, &map_json, "jogadores", "", KEY)
    );
    let code = |reply: String| {
        serde_json::from_str::<serde_json::Value>(&reply)
            .ok()
            .and_then(|r| r.get("erro").and_then(|c| c.as_str()).map(str::to_string))
    };
    assert_eq!(
        code(wire::view(&snapshot, &map_json, "mestre", "", KEY)).as_deref(),
        Some("audiencia_invalida")
    );
    assert_eq!(
        code(wire::view(&snapshot, &map_json, "jogador:3", "", KEY)).as_deref(),
        Some("audiencia_reservada")
    );
    assert_eq!(
        code(wire::view(&snapshot, &map_json, "jogadores", "{}", KEY)).as_deref(),
        Some("vista_invalida")
    );
    assert_eq!(
        code(wire::view(b"CGB", &map_json, "jogadores", "", KEY)).as_deref(),
        Some("instantaneo_invalido")
    );
    for bad_key in ["", "0001", &KEY.to_uppercase()] {
        assert_eq!(
            code(wire::view(&snapshot, &map_json, "jogadores", "", bad_key)).as_deref(),
            Some("chave_invalida")
        );
    }
}

/// O hash da vista é o XXH64 dos bytes canônicos e muda com a vista.
#[test]
fn the_view_hash() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    door(&mut b, &m, 1, DoorAction::Open);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    let v1 = view(&b, &m, None);
    assert_eq!(view_hash_text(&v1).len(), 16);
    to(&mut b, &m, 3, 700, 460);
    let v2 = view(&b, &m, Some(&v1));
    assert_ne!(v1.hash(), v2.hash(), "a peça vista andou");
    to(&mut b, &m, 3, 700, 150);
    let v3 = view(&b, &m, Some(&v2));
    assert_ne!(v2.hash(), v3.hash(), "a peça saiu da vista");
}

/// O vazamento numa cena à mão: o que muda longe da vista não muda a vista; a mesma mudança à vista muda. O
/// jogador fica no canto de cima, atrás da parede baixa: não vê as portas nem o outro lado.
#[test]
fn the_hidden_does_not_leak_by_hand() {
    let m = room_with_screen();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(200, 100, Owner::Player(7)));
    place(&mut b, &m, 3, piece(400, 150, Owner::Master));
    place(&mut b, &m, 4, piece(800, 150, Owner::Master));
    let before = view(&b, &m, None);
    assert_eq!(ids(&before), [1, 3]);
    let text = |b: &Board| view_to_json(&view(b, &m, Some(&before))).ok();
    let base = text(&b);
    // a peça 4, longe da vista, anda; a porta comum e a secreta abrem longe da vista
    let mut hidden = b.clone();
    to(&mut hidden, &m, 4, 850, 250);
    door(&mut hidden, &m, 1, DoorAction::Open);
    door(&mut hidden, &m, 2, DoorAction::Open);
    assert_eq!(hidden.doors().get(2).map(|d| d.revealed), Some(false));
    assert_ne!(hidden.hash(), b.hash());
    assert_eq!(text(&hidden), base);
    // as chaves, o alcance, os passos e a FAH da peça vista
    let mut parts = b.pieces().clone();
    let mut q = parts.get(3).copied().unwrap_or_else(|| bad("peça 3"));
    q.key = Some(DeclareKey {
        initiative: 9,
        wits: 2,
        alertness: 2,
        dexterity: 2,
        roll: 6,
    });
    q.reach = 150;
    q.pace.movement_cm = 300;
    q.overhead_lift = 0;
    parts.insert(3, q);
    let keyed = Board::from_parts(
        b.map(),
        b.seq(),
        b.clock().clone(),
        b.doors().clone(),
        parts,
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(text(&keyed), base);
    // a peça vista que anda e vira muda a vista
    let mut moved = b.clone();
    to(&mut moved, &m, 3, 420, 150);
    assert_ne!(text(&moved), base);
    let mut turned = b.clone();
    master(
        &mut turned,
        &m,
        &Intent::Face {
            piece: 3,
            facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
        },
    );
    assert_ne!(text(&turned), base);
}

/// O índice por olho olha os dois sentidos: atrás de um muro curto, a peça grande do grupo não vê a pequena do
/// Mestre (a ida fica tapada), mas a pequena vê as pontas da grande (a volta não), e as duas se veem.
#[test]
fn the_index_looks_both_ways() {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}],
        "muros": [{"de": [500, 420], "ate": [500, 480], "espessura": 2, "tapa": true}], "beiras": []}"#;
    let m = Map::from_json(text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")));
    let s = m.sight();
    assert!(s.eye(p(300, 450)).covers(p(700, 450), 10));
    assert!(!s.eye(p(700, 450)).covers(p(300, 450), 100));
    let mut pieces = ById::new();
    pieces.insert(
        1,
        Piece {
            radius: 100,
            ..piece(300, 450, Owner::Player(1))
        },
    );
    pieces.insert(
        2,
        Piece {
            radius: 10,
            ..piece(700, 450, Owner::Master)
        },
    );
    let b = Board::from_parts(
        Board::map_hash(&m),
        0,
        Clock::new(Mode::Pgr),
        Doors::new(&m),
        pieces,
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(ids(&view(&b, &m, None)), [1, 2]);
}

/// O pior caso das peças: 512 peças do grupo de um lado da parede e 512 do Mestre do outro, com a porta fechada:
/// a visão testa todos os pares, e nenhum vê. E o das portas: 200 aberturas fechadas numa parede que o grupo não
/// vê, cada uma testada contra as 512 peças do grupo. O tempo sai no relatório (`--release -- --ignored
/// --nocapture`); com `VISTA_PIOR` apontando uma pasta, grava o mapa e o instantâneo para a medida no
/// WebAssembly (`tools/mesa/vista-pior.mjs`).
#[test]
#[ignore = "medida: rode em release"]
fn the_view_worst_case() {
    let doors: String = (0..200)
        .map(|i| {
            format!(
                r#", {{"de": [7900, {}], "ate": [7900, {}], "espessura": 10, "tipo": "porta",
                "estado": "fechada", "secreta": false, "quem_abre": "todos"}}"#,
                i * 15,
                i * 15 + 15
            )
        })
        .collect();
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 8000, "altura": 3200,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [8000, 0], [8000, 3200], [0, 3200]]}}],
        "muros": [{{"de": [3000, 0], "ate": [3000, 3200], "espessura": 10, "tapa": true}},
        {{"de": [7000, 0], "ate": [7000, 3200], "espessura": 10, "tapa": true}}{doors}], "beiras": []}}"#
    );
    let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")));
    let mut pieces = ById::new();
    for i in 0..1024_u32 {
        let (col, row) = (
            i32::try_from(i % 512 / 32).unwrap_or(0),
            i32::try_from(i % 32).unwrap_or(0),
        );
        let (x, owner) = if i < 512 {
            (100 + col * 100, Owner::Player(i % 4))
        } else {
            (3100 + col * 100, Owner::Master)
        };
        pieces.insert(i, piece(x, 50 + row * 100, owner));
    }
    let b = Board::from_parts(
        Board::map_hash(&m),
        0,
        Clock::new(Mode::Pgr),
        Doors::new(&m),
        pieces,
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    // as portas à parte: sem as peças do Mestre
    let party: ById<Piece> = b
        .pieces()
        .iter()
        .filter(|(_, q)| q.owner != Owner::Master)
        .map(|(&id, q)| (id, *q))
        .collect();
    let only_party = Board::from_parts(b.map(), 0, Clock::new(Mode::Pgr), Doors::new(&m), party)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    let start = Instant::now();
    let _ = view(&only_party, &m, None);
    println!("só as portas: {} ms", start.elapsed().as_millis());
    let start = Instant::now();
    let v = view(&b, &m, None);
    let took = start.elapsed();
    assert_eq!(v.pieces.len(), 512);
    assert_eq!(v.doors.len(), 200);
    let json = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
    println!(
        "vista do pior caso: {} ms, {} bytes de JSON",
        took.as_millis(),
        json.len()
    );
    if let Ok(dir) = std::env::var("VISTA_PIOR") {
        let dir = std::path::Path::new(&dir);
        let snapshot = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
        std::fs::write(dir.join("mapa.json"), m.to_json()).unwrap_or_else(|e| bad(&format!("{e}")));
        std::fs::write(dir.join("instantaneo.bin"), snapshot)
            .unwrap_or_else(|e| bad(&format!("{e}")));
        std::fs::write(dir.join("vista.json"), &json).unwrap_or_else(|e| bad(&format!("{e}")));
    }
}

/// O custo da R1 no pior caso (fatia c4): as 1.024 peças do [`the_view_worst_case`], com a parede toda como uma
/// porta aberta, e as 512 peças do grupo no relógio, cada uma seguindo uma peça do Mestre, à vista pela porta. A
/// intenção cujo evento pode tirar uma peça da vista confere os alvos: uma cópia do estado e a vista de depois, só
/// dos alvos (a de antes, só dos que não estão à vista). O Mestre pôr uma peça dele noutro lugar confere sem perder
/// nenhum; fechar a porta tira os 512 da vista, com as duas vistas e 512 conversões. Virar não confere. O tempo sai
/// no relatório, com o de pôr a peça noutro lugar sem as ordens e o do fechamento do Tick. Com `VALIDA_PIOR`
/// apontando uma pasta, grava o mapa, o instantâneo e as duas intenções para a medida no WebAssembly
/// (`tools/mesa/conversao-pior.mjs`).
#[test]
#[ignore = "medida: rode em release"]
fn the_lost_target_worst_case() {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 8000, "altura": 3200,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [8000, 0], [8000, 3200], [0, 3200]]}],
        "muros": [{"de": [3000, 0], "ate": [3000, 3200], "espessura": 10, "tipo": "porta", "estado": "aberta",
            "secreta": false, "quem_abre": "todos"}], "beiras": []}"#;
    let m = Map::from_json(text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")));
    let mut pieces = ById::new();
    for i in 0..1024_u32 {
        let (col, row) = (
            i32::try_from(i % 512 / 32).unwrap_or(0),
            i32::try_from(i % 32).unwrap_or(0),
        );
        let (x, owner) = if i < 512 {
            (100 + col * 100, Owner::Player(i % 4))
        } else {
            (3100 + col * 100, Owner::Master)
        };
        let mut body = piece(x, 50 + row * 100, owner);
        body.key = Some(DeclareKey {
            initiative: 10,
            wits: 1,
            alertness: 1,
            dexterity: 1,
            roll: 0,
        });
        pieces.insert(i, body);
    }
    let mut b = Board::from_parts(
        Board::map_hash(&m),
        0,
        Clock::new(Mode::Pgr),
        Doors::new(&m),
        pieces,
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let rolls = (0..512).map(|i| (i, 10, 0)).collect();
    master(&mut b, &m, &Intent::Initiative { rolls });
    let face = Intent::Face {
        piece: 700,
        facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
    };
    let time = |b: &Board, intent: &Intent| {
        let start = Instant::now();
        let events = validate(b, &m, Role::Master, intent);
        let took = start.elapsed().as_millis();
        (events, took)
    };
    // o pior para a conferência: um evento que pode tirar da vista (a peça do Mestre posta noutro lugar, longe)
    let away = Intent::Reposition {
        piece: 700,
        to: p(7500, 1600),
    };
    let (_, bare) = time(&b, &away);
    // as ordens pelo evento, sem validar (cada validação já faria a conferência com as ordens de antes)
    for i in 0..512_u32 {
        let order = Order::Follow {
            target: i + 512,
            speed: 100,
        };
        let e = Event {
            v: 1,
            seq: b.seq() + 1,
            kind: EventKind::Ordered { piece: i, order },
        };
        apply(&mut b, &m, &e).unwrap_or_else(|why| bad(&format!("{why}")));
    }
    let (events, facing) = time(&b, &face);
    assert_eq!(events.map(|e| e.len()), Ok(1));
    let (events, chasing) = time(&b, &away);
    assert_eq!(events.map(|e| e.len()), Ok(1));
    // a porta fecha: todos os alvos saem da vista, e vai também a vista de antes deles
    let hide = Intent::Door {
        piece: None,
        wall: 0,
        action: DoorAction::Close,
    };
    let (events, losing) = time(&b, &hide);
    assert_eq!(events.map(|e| e.len()), Ok(513));
    let (events, closing) = time(&b, &Intent::CloseTick);
    assert!(events.is_ok());
    println!(
        "pôr a peça noutro lugar sem ordens: {bare} ms; com 512 ordens de seguir: {chasing} ms (virar: {facing} ms); fechar a porta: {losing} ms; fechar o Tick: {closing} ms"
    );
    if let Ok(dir) = std::env::var("VALIDA_PIOR") {
        let dir = std::path::Path::new(&dir);
        let snapshot = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
        let intent = wire::intent_to_json(&away).unwrap_or_else(|e| bad(&format!("{e}")));
        std::fs::write(dir.join("mapa.json"), m.to_json()).unwrap_or_else(|e| bad(&format!("{e}")));
        std::fs::write(dir.join("instantaneo.bin"), snapshot)
            .unwrap_or_else(|e| bad(&format!("{e}")));
        std::fs::write(dir.join("intencao.json"), intent).unwrap_or_else(|e| bad(&format!("{e}")));
        let intent = wire::intent_to_json(&hide).unwrap_or_else(|e| bad(&format!("{e}")));
        std::fs::write(dir.join("intencao-perde.json"), intent)
            .unwrap_or_else(|e| bad(&format!("{e}")));
    }
}

/// Uma masmorra de salas de 4 m (20 por 8, com um vão de 1 m no meio de cada parede, 584 muros), com 8 peças do
/// grupo numa sala e 150 do Mestre espalhadas: o caso de uma mesa grande de verdade. O tempo sai no relatório.
#[test]
#[ignore = "medida: rode em release"]
fn the_view_dungeon() {
    let mut walls = Vec::new();
    let wall = |a: (i32, i32), b: (i32, i32)| {
        format!(
            r#"{{"de": [{}, {}], "ate": [{}, {}], "espessura": 10, "tapa": true}}"#,
            a.0, a.1, b.0, b.1
        )
    };
    for i in 1..20 {
        for j in 0..8 {
            let x = i * 400;
            walls.push(wall((x, j * 400), (x, j * 400 + 150)));
            walls.push(wall((x, j * 400 + 250), (x, j * 400 + 400)));
        }
    }
    for j in 1..8 {
        for i in 0..20 {
            let y = j * 400;
            walls.push(wall((i * 400, y), (i * 400 + 150, y)));
            walls.push(wall((i * 400 + 250, y), (i * 400 + 400, y)));
        }
    }
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 8000, "altura": 3200,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [8000, 0], [8000, 3200], [0, 3200]]}}],
        "muros": [{}], "beiras": []}}"#,
        walls.join(",")
    );
    let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")));
    let mut pieces = ById::new();
    for i in 0..8_u32 {
        let k = i32::try_from(i).unwrap_or(0);
        pieces.insert(
            i,
            piece(1660 + (k % 4) * 60, 1660 + (k / 4) * 80, Owner::Player(i)),
        );
    }
    for i in 0..150_u32 {
        let k = i32::try_from(i).unwrap_or(0);
        let (room_x, room_y) = ((k * 7) % 20, (k * 3) % 8);
        pieces.insert(
            100 + i,
            piece(
                room_x * 400 + 100 + (k % 3) * 100,
                room_y * 400 + 100 + (k % 2) * 200,
                Owner::Master,
            ),
        );
    }
    let b = Board::from_parts(
        Board::map_hash(&m),
        0,
        Clock::new(Mode::Pgr),
        Doors::new(&m),
        pieces,
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let start = Instant::now();
    let v = view(&b, &m, None);
    println!(
        "masmorra: {} ms, {} muros, {} peças na vista",
        start.elapsed().as_millis(),
        m.walls().len(),
        v.pieces.len()
    );
}

/// O maior JSON de peças: 1.024 peças do grupo, todas com os campos do dono, longe do teto da leitura.
#[test]
fn the_view_size() {
    let m = map_with("");
    let mut pieces = ById::new();
    for i in 0..1024_u32 {
        let (col, row) = (
            i32::try_from(i / 32).unwrap_or(0),
            i32::try_from(i % 32).unwrap_or(0),
        );
        let mut q = piece(
            -32_000 + col * 100,
            -32_000 + row * 100,
            Owner::Player(u32::MAX),
        );
        q.side = u32::MAX;
        q.reach = 100_000;
        q.radius = 4_096;
        q.height = 100_000;
        q.pace = Pace {
            movement_cm: 100_000,
            dash_cm: 100_000,
            run_cm: 100_000,
        };
        pieces.insert(4_000_000_000 - i, q);
    }
    let b = Board::from_parts(
        Board::map_hash(&m),
        0,
        Clock::new(Mode::Pgr),
        Doors::new(&m),
        pieces,
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let v = view(&b, &m, None);
    assert_eq!(v.pieces.len(), 1024);
    let json = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(
        json.len() < wire::MAX_VIEW_BYTES / 8,
        "{} bytes",
        json.len()
    );
    assert_eq!(view_from_json(&json).ok(), Some(v));
}

// ---------------------------------------------------------------------------------------------------------------
// As propriedades

/// Uma peça sorteada: posição, dono (`None` é do Mestre), de pé e as chaves.
fn arb_piece() -> impl Strategy<Value = (i32, i32, Option<u32>, bool, i32)> {
    (
        30..970_i32,
        30..970_i32,
        prop::option::weighted(0.4, 1..4_u32),
        any::<bool>(),
        0..20_i32,
    )
}

/// O tabuleiro na sala, com as peças que cabem (as que o Mestre não consegue pôr ficam de fora) e a porta comum no
/// estado dado.
fn scene(pieces: &[(i32, i32, Option<u32>, bool, i32)], open: bool) -> (Map, Board) {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    if open {
        door(&mut b, &m, 1, DoorAction::Open);
    }
    for (i, &(x, y, owner, standing, k)) in pieces.iter().enumerate() {
        let mut body = piece(x, y, owner.map_or(Owner::Master, Owner::Player));
        body.standing = standing;
        body.key = Some(DeclareKey {
            initiative: k,
            wits: 1,
            alertness: 1,
            dexterity: 1,
            roll: 3,
        });
        let id = u32::try_from(i).unwrap_or(0) + 1;
        let intent = Intent::Place { piece: id, body };
        if let Ok(events) = validate(&b, &m, Role::Master, &intent) {
            for e in &events {
                apply(&mut b, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
            }
        }
    }
    (m, b)
}

/// As peças a mais do mundo B nos testes de dois mundos: `(x, y, escondida)`. As escondidas ficam do lado do grupo;
/// as comuns, do outro lado da parede, onde nem a porta aberta deixa ver (atrás dos muros 0 e 3, longe do vão), ou
/// do lado do grupo, no canto atrás do muro baixo [`NOOK`], ao alcance das rotas.
/// O muro baixo do canto: tapa a vista do grupo para as peças de y < 75 e x < 200, e a rota o contorna pela ponta
/// em x = 260. O canto fecha em x = 200 com a porta (6, de y 10 a 100), que o grupo nunca vê.
const NOOK: &str = r#"{"de": [0, 100], "ate": [260, 100], "espessura": 10, "tapa": true},
    {"de": [200, 0], "ate": [200, 10], "espessura": 10, "tapa": true},
    {"de": [200, 10], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "fechada",
    "secreta": false, "quem_abre": "todos"}"#;

/// O muro da porta do canto, no número do Mestre.
const NOOK_DOOR: usize = 6;

/// A mesma porta no número do mapa dos jogadores, que junta os pedaços da parede da secreta.
const NOOK_DOOR_PLAYERS: usize = 5;

/// O ponto `q` está a no máximo 1 cm do trecho de `a` a `b`.
fn near_segment(q: Point, a: Point, b: Point) -> bool {
    let f = |p: Point| (f64::from(p.x()), f64::from(p.y()));
    let ((qx, qy), (ax, ay), (bx, by)) = (f(q), f(a), f(b));
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((qx - ax) * dx + (qy - ay) * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
    (qx - ax - t * dx).hypot(qy - ay - t * dy) <= 1.0
}

const EXTRA: [(i32, i32, bool); 12] = [
    (60, 50, false),
    (140, 50, false),
    (100, 300, true),
    (420, 300, true),
    (100, 900, true),
    (450, 650, true),
    (200, 560, true),
    (700, 850, false),
    (850, 920, false),
    (600, 960, false),
    (900, 50, false),
    (930, 780, false),
];

/// Os dois mundos: no A, as peças 1 e 2 do jogador e a 3 do Mestre no relógio, a 20 do jogador fora dele (a que
/// anda), a porta comum aberta ou não, e o aliado 4 (`ally`: 0 nenhum, 1 à vista mostrando as intenções, 2 escondido, 3 à vista sem mostrar); o B é o A com as peças `extra` do Mestre, todas postas de
/// fato. A vista do grupo é a mesma nos dois.
fn two_worlds(extra: &[(i32, i32, bool)], open: bool, ally: u8, shut: bool) -> (Map, Board, Board) {
    let m = map_with(&format!("{WALLS}, {NOOK}"));
    let mut a = Board::new(&m, Mode::Pgr);
    place(&mut a, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut a, &m, 2, piece(300, 800, Owner::Player(8)));
    place(&mut a, &m, 3, piece(300, 150, Owner::Master));
    master(
        &mut a,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (2, 12, 5), (3, 12, 4)],
        },
    );
    place(&mut a, &m, 20, piece(150, 450, Owner::Player(7)));
    if open {
        door(&mut a, &m, 1, DoorAction::Open);
    }
    if !shut {
        door(&mut a, &m, NOOK_DOOR, DoorAction::Open);
    }
    if ally > 0 {
        place(&mut a, &m, 4, piece(150, 650, Owner::Master));
        master(
            &mut a,
            &m,
            &Intent::Ally {
                piece: 4,
                shows_intents: ally == 1,
            },
        );
        if ally == 2 {
            master(
                &mut a,
                &m,
                &Intent::Hide {
                    piece: 4,
                    mark: false,
                },
            );
        }
    }
    let mut b = a.clone();
    for (k, &(x, y, hidden)) in extra.iter().enumerate() {
        let id = 5 + u32::try_from(k).unwrap_or(0);
        // uma sim, uma não, do lado do grupo: a que barra e a que deixa passar
        let body = Piece {
            side: u32::from(k % 2 == 0),
            ..piece(x, y, Owner::Master)
        };
        let intent = if hidden {
            Intent::PlaceHidden { piece: id, body }
        } else {
            Intent::Place { piece: id, body }
        };
        master(&mut b, &m, &intent);
    }
    assert_eq!(b.pieces().len(), a.pieces().len() + extra.len());
    assert_eq!(
        seen(&a, &m, Audience::Players),
        seen(&b, &m, Audience::Players)
    );
    (m, a, b)
}
/// A porta fechada que o grupo não vê corta a rota do jogador no contato, com o `esbarrou` no muro (número do
/// Mestre); a fechada que o grupo vê recusa como muro (ADR 0018, item 11, fatia c3).
#[test]
fn the_unseen_closed_door_cuts_the_route() {
    let (m, a, _) = two_worlds(&[], false, 0, true);
    let me = Role::Player(7);
    let kinds = |route: Vec<Point>| {
        validate(
            &a,
            &m,
            me,
            &Intent::Move {
                piece: 20,
                route,
                expect: p(150, 450),
            },
        )
        .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    // a porta do canto (x = 200, espessura 10): a peça de raio 25 encosta com o centro em x = 230 e para 2 cm antes,
    // a folga do que o jogador não vê
    let stop = p(232, 55);
    assert_eq!(
        kinds(vec![p(150, 450), p(400, 200), p(400, 55), p(100, 55)]),
        Ok(vec![
            EventKind::Moved {
                piece: 20,
                path: vec![p(150, 450), p(400, 200), p(400, 55), stop],
                cost: kinds(vec![p(150, 450), p(400, 200), p(400, 55), stop])
                    .ok()
                    .and_then(|k| match k.first() {
                        Some(EventKind::Moved { cost, .. }) => Some(*cost),
                        _ => None,
                    })
                    .unwrap_or_else(|| bad("custo")),
            },
            EventKind::Bumped {
                piece: 20,
                into: Bump::Wall(NOOK_DOOR),
                pos: stop
            },
        ])
    );
    // a porta do canto aberta e fora da vista: a rota passa inteira, sem esbarrar
    let (_, open_door, _) = two_worlds(&[], false, 0, false);
    let whole = vec![p(150, 450), p(400, 200), p(400, 55), p(100, 55)];
    let passed = validate(
        &open_door,
        &m,
        me,
        &Intent::Move {
            piece: 20,
            route: whole.clone(),
            expect: p(150, 450),
        },
    )
    .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>());
    assert!(
        matches!(passed.as_deref(), Ok([EventKind::Moved { path, .. }]) if *path == whole),
        "{passed:?}"
    );
    // a porta comum (1), fechada e à vista do grupo: a recusa do muro
    assert!(matches!(
        kinds(vec![p(150, 450), p(700, 450)]),
        Err(Refusal::Blocked { .. })
    ));
    // o Mestre vê tudo: a porta do canto fechada recusa a rota dele
    assert!(matches!(
        validate(
            &a,
            &m,
            Role::Master,
            &Intent::Move {
                piece: 20,
                route: vec![p(150, 450), p(400, 200), p(400, 55), p(100, 55)],
                expect: p(150, 450)
            }
        ),
        Err(Refusal::Blocked { .. })
    ));
    // o esbarrou no muro aplicado: a peça para no contato
    let mut b = a.clone();
    let events = validate(
        &b,
        &m,
        me,
        &Intent::Move {
            piece: 20,
            route: vec![p(150, 450), p(400, 200), p(400, 55), p(100, 55)],
            expect: p(150, 450),
        },
    )
    .unwrap_or_else(|why| bad(&format!("{why}")));
    for e in &events {
        apply(&mut b, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
    }
    assert_eq!(b.pieces().get(20).map(|q| q.pos), Some(stop));
    // o esbarrou num muro que não é porta não se aplica
    let mut wrong = events.last().cloned().unwrap_or_else(|| bad("esbarrou"));
    wrong.kind = EventKind::Bumped {
        piece: 20,
        into: Bump::Wall(0),
        pos: stop,
    };
    let mut c = b.clone();
    wrong.seq = c.seq() + 1;
    assert!(apply(&mut c, &m, &wrong).is_err());
    // o `em` no JSON: a peça ou o muro, um só, e a leitura é estrita
    let good = r#"{"v":2,"seq":5,"tipo":"esbarrou","peca":1,"em":{"muro":6},"pos":[230,55]}"#;
    assert_eq!(
        wire::event_from_json(good).map(|e| e.kind),
        Ok(EventKind::Bumped {
            piece: 1,
            into: Bump::Wall(6),
            pos: p(230, 55)
        })
    );
    for em in [
        r#"{"peca":4,"muro":6}"#,
        "{}",
        r#"{"muro":-1}"#,
        r#"{"porta":6}"#,
        "6",
    ] {
        let t = good.replace(r#"{"muro":6}"#, em);
        assert!(wire::event_from_json(&t).is_err(), "devia recusar: {t}");
    }
}
/// A prévia segue o modo da vista (fatia c3): na simplificada, só o primeiro Tick da ação anda de graça, então a
/// ordem da peça na Preparação do segundo Tick é recusada; no PGR, vale. A prévia e o servidor dão o mesmo.
#[test]
fn the_preview_follows_the_mode() {
    let m = room();
    for (mode, refused) in [(Mode::Pgr, false), (Mode::Simplified, true)] {
        let mut b = Board::new(&m, mode);
        place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
        place(&mut b, &m, 3, piece(700, 450, Owner::Master));
        master(
            &mut b,
            &m,
            &Intent::Initiative {
                rolls: vec![(1, 12, 6), (3, 12, 4)],
            },
        );
        let declare = Intent::Declare {
            piece: 1,
            action: Action {
                timing: Timing::new(3, 1, 2).unwrap_or_else(|_| bad("régua")),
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
        let events = validate(&b, &m, Role::Player(7), &declare)
            .unwrap_or_else(|why| bad(&format!("{why}")));
        for e in &events {
            apply(&mut b, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
        }
        master(&mut b, &m, &Intent::CloseTick);
        let order = Intent::Order {
            piece: 1,
            order: Order::GoTo {
                dest: p(300, 350),
                speed: 100,
                jump: false,
            },
        };
        let server = validate(&b, &m, Role::Player(7), &order)
            .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>());
        if refused {
            assert_eq!(server, Err(Refusal::Move(MoveRefusal::NotFirstTick)));
        }
        assert_eq!(server.is_err(), refused, "{mode:?}: {server:?}");
        let view = project(&b, &m, Audience::Players, None);
        assert_eq!(view.mode, mode);
        let players = b.doors().players_map(&m).0;
        assert_eq!(
            preview(&view, &players, Role::Player(7), &order),
            server,
            "{mode:?}"
        );
    }
}

/// O aliado à vista é olho do grupo na prévia: a porta do canto, fechada, só o aliado (dentro do canto) a vê. Com
/// ele, a rota que a cruza é recusada pelo servidor e pela prévia; sem ele, nos dois, corta no contato com o
/// `esbarrou` no muro. Vale com as intenções à vista ou não.
#[test]
fn the_visible_ally_is_an_eye_in_the_preview() {
    let m = map_with(&format!("{WALLS}, {NOOK}"));
    // a rota para no contato com a porta, sem chegar ao aliado (que está em x = 150)
    let across = vec![p(150, 450), p(400, 200), p(400, 55), p(215, 55)];
    let walk = Intent::Move {
        piece: 20,
        route: across,
        expect: p(150, 450),
    };
    for ally in [None, Some(true), Some(false)] {
        let mut b = Board::new(&m, Mode::Pgr);
        place(&mut b, &m, 20, piece(150, 450, Owner::Player(7)));
        if let Some(shows_intents) = ally {
            place(&mut b, &m, 4, piece(150, 50, Owner::Master));
            master(
                &mut b,
                &m,
                &Intent::Ally {
                    piece: 4,
                    shows_intents,
                },
            );
        }
        let server = validate(&b, &m, Role::Player(7), &walk)
            .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>());
        match ally {
            Some(_) => assert!(matches!(server, Err(Refusal::Blocked { .. })), "{server:?}"),
            None => assert!(
                matches!(
                    server.as_ref().map(|k| k.last()),
                    Ok(Some(EventKind::Bumped {
                        into: Bump::Wall(NOOK_DOOR),
                        ..
                    }))
                ),
                "{server:?}"
            ),
        }
        let view = project(&b, &m, Audience::Players, None);
        assert_eq!(
            view.pieces
                .iter()
                .find(|q| q.piece == 4)
                .map(|q| (q.ally, q.own.is_some())),
            ally.map(|shows| (true, shows))
        );
        // o tabuleiro da prévia projeta de volta as mesmas peças (o aliado, com as intenções ou sem elas)
        let players = b.doors().players_map(&m).0;
        assert_eq!(
            project(
                &board_of(&view, &players),
                &players,
                Audience::Players,
                None
            )
            .pieces,
            view.pieces
        );
        let ours = preview(&view, &players, Role::Player(7), &walk);
        match ally {
            // sem aliado, o servidor corta e a prévia anda a rota inteira: a divergência aceita
            None => assert!(ours.is_ok(), "{ours:?}"),
            Some(_) => assert_eq!(ours, server, "{ally:?}"),
        }
    }
}
/// A divergência aceita da ordem que perde o alvo: a prévia toma o alvo do Mestre com 1,70 m. O jogador fecha a porta por onde
/// via o alvo da própria ordem, e só sobra a vista por cima de um muro de 1,60 m. O alvo de 60 cm some no servidor, que
/// manda a peça à marca, e fica à vista na prévia, que só fecha a porta. Com um alvo de 1,70 m, as duas dão o mesmo.
#[test]
fn the_lost_target_in_the_preview_has_the_plain_height() {
    let m = map_with(
        r#"{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true, "topo": 160},
        {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "aberta",
        "secreta": false, "quem_abre": "todos"},
        {"de": [500, 500], "ate": [500, 1000], "espessura": 10, "tapa": true}"#,
    );
    let at = p(700, 230);
    let close = |height| {
        let mut b = Board::new(&m, Mode::Pgr);
        place(&mut b, &m, 1, piece(445, 450, Owner::Player(7)));
        let target = Piece {
            height,
            ..piece(at.x(), at.y(), Owner::Master)
        };
        place(&mut b, &m, 3, target);
        // quem fecha está fora da luta: nela, a porta só muda no fechamento do Tick
        place(&mut b, &m, 2, piece(445, 510, Owner::Player(7)));
        let rolls = vec![(1, 12, 6), (3, 12, 4)];
        master(&mut b, &m, &Intent::Initiative { rolls });
        let order = Order::Approach {
            target: 3,
            speed: 100,
            jump: false,
        };
        let order = Intent::Order { piece: 1, order };
        run(&mut b, &m, Role::Player(7), &order);
        let shut = Intent::Door {
            piece: Some(2),
            wall: 1,
            action: DoorAction::Close,
        };
        let v = view(&b, &m, None);
        assert_eq!(ids(&v), [1, 2, 3]);
        let players = b.doors().players_map(&m).0;
        let here = preview(&v, &players, Role::Player(7), &shut);
        let there = validate(&b, &m, Role::Player(7), &shut).map(|e| kinds_of(&e));
        (
            here.unwrap_or_else(|why| bad(&format!("{why}"))),
            there.unwrap_or_else(|why| bad(&format!("{why}"))),
        )
    };
    let (here, there) = close(170);
    assert_eq!(here, there);
    assert_eq!(here.len(), 1, "{here:?}");
    let (here, there) = close(60);
    let order = Order::GoTo {
        dest: at,
        speed: 100,
        jump: false,
    };
    assert_eq!(there[..1], here[..]);
    assert_eq!(there[1..], [EventKind::Ordered { piece: 1, order }]);
}

/// A peça comum à vista não é olho do grupo na prévia: uma peça do Mestre, sem ser aliada, vê a porta do canto,
/// mas o grupo continua sem vê-la. O servidor e a prévia cortam a rota no contato com a porta, em vez de recusá-la
/// como se a peça fosse olho.
#[test]
fn the_visible_plain_piece_is_not_an_eye_in_the_preview() {
    let m = map_with(&format!("{WALLS}, {NOOK}"));
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 20, piece(150, 450, Owner::Player(7)));
    place(&mut b, &m, 4, piece(400, 55, Owner::Master));
    let walk = Intent::Move {
        piece: 20,
        route: vec![p(150, 450), p(300, 300), p(300, 55), p(215, 55)],
        expect: p(150, 450),
    };
    let server = validate(&b, &m, Role::Player(7), &walk)
        .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>());
    assert!(
        matches!(
            server.as_ref().map(|k| k.last()),
            Ok(Some(EventKind::Bumped {
                into: Bump::Wall(NOOK_DOOR),
                ..
            }))
        ),
        "{server:?}"
    );
    let view = project(&b, &m, Audience::Players, None);
    assert_eq!(
        view.pieces.iter().find(|q| q.piece == 4).map(|q| q.ally),
        Some(false)
    );
    let players = b.doors().players_map(&m).0;
    assert_eq!(
        project(
            &board_of(&view, &players),
            &players,
            Audience::Players,
            None
        )
        .pieces,
        view.pieces
    );
    let ours = preview(&view, &players, Role::Player(7), &walk);
    // a prévia corta no mesmo ponto; o muro vem no número do mapa dos jogadores, não no do Mestre
    assert_eq!(
        ours.as_ref().map(|k| k.first()),
        server.as_ref().map(|k| k.first()),
        "{ours:?}"
    );
    assert!(
        matches!(
            ours.as_ref().map(|k| k.last()),
            Ok(Some(EventKind::Bumped {
                into: Bump::Wall(_),
                ..
            }))
        ),
        "{ours:?}"
    );
}
/// A mesma intenção do jogador em dois mundos `a` e `b`: recusada nos dois com a mesma recusa, ou aceita nos dois.
/// No B, a aceita pode parar antes, com o esbarrou no fim (em algo que `only_b` diz que só o B tem); então o caminho
/// de A começa pelo de B, e o Mestre, que é recusado por toda peça de pé e toda porta fechada, anda a rota cortada.
fn same_or_stops(
    m: &Map,
    (a, b): (&Board, &Board),
    intent: &Intent,
    only_b: &dyn Fn(&Bump) -> bool,
) -> Result<(), TestCaseError> {
    let kinds = |board: &Board| {
        validate(board, m, Role::Player(7), intent)
            .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    match (kinds(a), kinds(b)) {
        (Err(x), Err(y)) => prop_assert_eq!(x, y),
        (Ok(x), Ok(y)) => {
            if x != y {
                let bumped =
                    matches!(y.last(), Some(EventKind::Bumped { into, .. }) if only_b(into));
                prop_assert!(bumped, "{:?} {:?}", x, y);
                // o caminho de A começa pelo de B: os mesmos pontos, e o fim de B no trecho de A
                if let (
                    Some(EventKind::Moved { path: pa, .. }),
                    Some(EventKind::Moved { path: pb, .. }),
                ) = (x.first(), y.first())
                {
                    let k = pb.len() - 1;
                    prop_assert_eq!(&pa[..k], &pb[..k]);
                    prop_assert!(near_segment(pb[k], pa[k - 1], pa[k]), "{:?} {:?}", pa, pb);
                }
            }
            if let (
                Some(EventKind::Moved { piece, path, .. }),
                Some(EventKind::Bumped { pos, .. }),
            ) = (y.first(), y.last())
            {
                prop_assert_eq!(path.last(), Some(pos));
                let again = Intent::Move {
                    piece: *piece,
                    route: path.clone(),
                    expect: path[0],
                };
                prop_assert!(validate(b, m, Role::Master, &again).is_ok(), "{:?}", path);
            }
            // a parada é junto do que o esbarrou aponta: a peça ou a porta a menos de `SLACK` cm da borda da peça
            // que andou. O pedaço exato para a 2 cm ou mais de encostar e a menos de 2 cm mais um passo (até 1,42 cm
            // na diagonal); o arredondamento soma até 0,71 cm: menos de 4,13 cm
            const SLACK: i32 = 5;
            if let Some(EventKind::Bumped { piece, into, pos }) = y.last() {
                let me = b.pieces().get(*piece).map_or(0, |q| q.radius);
                let close = |at: Point| match into {
                    Bump::Piece(q) => b.pieces().get(*q).is_some_and(|q| {
                        let d = f64::from(at.x() - q.pos.x()).hypot(f64::from(at.y() - q.pos.y()));
                        d <= f64::from(me + q.radius + SLACK)
                    }),
                    Bump::Wall(w) => m.walls().get(*w).is_some_and(|w| {
                        check_path(me + SLACK, &[at, at], &[*w], &[], &[]).is_err()
                    }),
                };
                let touching = close(*pos);
                // ou ela voltou pela rota: da parada até junto do que o esbarrou aponta, nenhum ponto inteiro servia. A
                // reta até ele bate num muro ou numa peça à vista do outro lado, ou ele fica a menos de 2 cm de encostar
                // numa aliada
                let side = b.pieces().get(*piece).map(|q| q.side);
                let seen = project(b, m, Audience::Players, None);
                let shapes: Vec<centelha_grid::Shape> = seen
                    .pieces
                    .iter()
                    .filter_map(|q| b.pieces().get(q.piece))
                    .filter(|q| Some(q.side) != side && q.standing)
                    .filter_map(|q| centelha_grid::Shape::circle(q.pos, q.radius).ok())
                    .collect();
                let on_ally = |at: Point| {
                    b.pieces().iter().any(|(id, q)| {
                        let d = f64::from(at.x() - q.pos.x()).hypot(f64::from(at.y() - q.pos.y()));
                        id != piece
                            && Some(q.side) == side
                            && q.standing
                            && d < f64::from(me + q.radius + 2)
                    })
                };
                let refused_ahead = || {
                    let (Some(EventKind::Moved { path, .. }), Intent::Move { route, .. }) =
                        (y.first(), intent)
                    else {
                        return false;
                    };
                    let mut stopped = false;
                    for (k, w) in route.windows(2).enumerate().skip(path.len() - 2) {
                        let (from, to) = (w[0], w[1]);
                        let (dx, dy) = (to.x() - from.x(), to.y() - from.y());
                        let n = dx.abs().max(dy.abs());
                        let at = |j: i32| {
                            let step = |d: i32| {
                                (f64::from(d) * f64::from(j) / f64::from(n)).round() as i32
                            };
                            p(from.x() + step(dx), from.y() + step(dy))
                        };
                        let mut first = 0;
                        if k == path.len() - 2 {
                            let Some(stop) = (0..=n).rev().find(|&j| at(j) == *pos) else {
                                return false;
                            };
                            stopped = true;
                            first = stop + 1;
                        }
                        for q in (first..=n).map(at) {
                            let bars = check_path(me, &[from, q], m.walls(), &shapes, &[]).is_err();
                            if !bars && !on_ally(q) {
                                return false;
                            }
                            if close(q) {
                                return stopped;
                            }
                        }
                    }
                    false
                };
                prop_assert!(touching || refused_ahead(), "{:?} {:?}", intent, y);
            }
        }
        (x, y) => prop_assert!(false, "{:?} {:?}", x, y),
    }
    Ok(())
}

/// Valida e aplica, devolvendo os eventos.
fn run(b: &mut Board, m: &Map, role: Role, intent: &Intent) -> Vec<Event> {
    let events =
        validate(b, m, role, intent).unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
    events
}

fn kinds_of(events: &[Event]) -> Vec<EventKind> {
    events.iter().map(|e| e.kind.clone()).collect()
}

/// O lugar `k` de um anel de 300 em volta de `center`, a `len` cm do centro, arredondado para dentro.
fn ring(center: Point, k: usize, len: i64) -> Point {
    // o lado do losango em passos iguais, levado ao círculo pela conta inteira
    let k = i64::try_from(k % 300).unwrap_or(0);
    let (side, t) = (k / 75, k % 75);
    let (x, y) = match side {
        0 => (75 - t, t),
        1 => (-t, 75 - t),
        2 => (t - 75, -t),
        _ => (t, t - 75),
    };
    let own = (x * x + y * y).isqrt().max(1);
    let to = |v: i64| i32::try_from(v * len / own).unwrap_or(0);
    p(center.x() + to(x), center.y() + to(y))
}

/// O ponto perto do lugar `k` do anel em que uma peça de raio 1 fica encostada na base de raio 200: de 201 a menos de
/// 202 cm do centro.
fn touching(center: Point, k: usize) -> Point {
    let at = ring(center, k, 201);
    let near = (-2..=2).flat_map(|x| (-2..=2).map(move |y| (x, y)));
    near.map(|(x, y)| p(at.x() + x, at.y() + y))
        .filter(|q| {
            let (dx, dy) = (q.x() - center.x(), q.y() - center.y());
            (201 * 201..202 * 202).contains(&(dx * dx + dy * dy))
        })
        .min_by_key(|q| (q.x() - at.x()).abs() + (q.y() - at.y()).abs())
        .unwrap_or_else(|| bad("devia ter ponto encostado"))
}

/// A cena do corte: a peça 1 do jogador 7 e a 3 do Mestre, à vista, de raio 200 e paradas; a 2 do jogador 8 anda no
/// canto. Com `hidden`, tantas escondidas em volta da 3 e da 1, metade em cada, todas mandadas encostar na base.
fn crowd(m: &Map, hidden: usize) -> Board {
    let mut b = Board::new(m, Mode::Pgr);
    let big = |x, y, owner| Piece {
        radius: 200,
        ..piece(x, y, owner)
    };
    place(&mut b, m, 1, big(250, 250, Owner::Player(7)));
    place(&mut b, m, 2, piece(30, 970, Owner::Player(8)));
    place(&mut b, m, 3, big(250, 700, Owner::Master));
    let rolls = vec![(1, 12, 6), (2, 12, 5), (3, 12, 4)];
    run(&mut b, m, Role::Master, &Intent::Initiative { rolls });
    let walk = Order::GoTo {
        dest: p(130, 970),
        speed: 100,
        jump: false,
    };
    run(
        &mut b,
        m,
        Role::Player(8),
        &Intent::Order {
            piece: 2,
            order: walk,
        },
    );
    let ids = || (100_u32..).zip(0..hidden);
    for (id, k) in ids() {
        let center = if k % 2 == 0 { p(250, 250) } else { p(250, 700) };
        let at = ring(center, k, 206);
        let body = Piece {
            radius: 1,
            // do lado da base: a inimiga para com folga e não encosta
            side: u32::from(k % 2 == 1),
            ..piece(at.x(), at.y(), Owner::Master)
        };
        run(
            &mut b,
            m,
            Role::Master,
            &Intent::PlaceHidden { piece: id, body },
        );
    }
    if hidden > 0 {
        let rolls = ids().map(|(id, _)| (id, 12, 3)).collect();
        run(&mut b, m, Role::Master, &Intent::Initiative { rolls });
    }
    for (id, k) in ids() {
        let dest = if k % 2 == 0 { p(250, 250) } else { p(250, 700) };
        let dest = touching(dest, k);
        let order = Order::GoTo {
            dest,
            speed: 100,
            jump: false,
        };
        run(&mut b, m, Role::Master, &Intent::Order { piece: id, order });
    }
    b
}

/// O fechamento do Tick cabe no limite dele (256 eventos): com 255 `esbarrou`, saem todos; com mais, ficam 254 e a
/// conta dos outros, primeiro os da peça de jogador. O grupo não distingue o Tick cortado do mesmo Tick sem nenhuma
/// escondida: a narração, o lote e a vista são os mesmos.
#[test]
fn the_cut_in_two_worlds() {
    let m = map_with(WALLS);
    let mut alone = crowd(&m, 0);
    let before = view(&alone, &m, None);
    let closed = run(&mut alone, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(closed.len(), 1);
    let (lot, after) = filter(Some(&before), &alone, &m, Audience::Players, &closed);
    assert!(lot.is_some());
    for (hidden, omitted) in [(254, None), (255, None), (256, Some(2)), (290, Some(36))] {
        let mut b = crowd(&m, hidden);
        assert_eq!(view(&b, &m, None), before, "{hidden}");
        let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        let bumps = |id: u32| {
            let own = |e: &&Event| matches!(e.kind, EventKind::Bumped { piece, .. } if piece == id);
            events.iter().filter(own).count()
        };
        assert_eq!(events.len(), (hidden + 1).min(256), "{hidden}");
        let last = events.last().map(|e| e.kind.clone());
        match omitted {
            Some(count) => assert_eq!(last, Some(EventKind::BumpsOmitted { count })),
            None => assert!(matches!(last, Some(EventKind::Bumped { .. }))),
        }
        // nenhum da peça de jogador fica de fora
        assert_eq!(bumps(1), hidden.div_ceil(2), "{hidden}");
        assert_eq!(b.pieces().get(1), alone.pieces().get(1));
        assert_eq!(b.pieces().get(3), alone.pieces().get(3));
        let (got, seen) = filter(Some(&before), &b, &m, Audience::Players, &events);
        assert_eq!(got, lot, "{hidden}");
        assert_eq!(seen, after, "{hidden}");
    }
}

/// A cena da R1: a peça 1 do jogador em (300, 450), a 3 do Mestre do outro lado da porta comum aberta, em (700,
/// 450), à vista pelo vão, e a 4 do Mestre do lado do grupo, em (300, 800). As três no relógio.
fn chase_scene() -> (Map, Board) {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    place(&mut b, &m, 4, piece(300, 800, Owner::Master));
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (3, 12, 5), (4, 12, 4)],
        },
    );
    door(&mut b, &m, 1, DoorAction::Open);
    assert!(ids(&view(&b, &m, None)).contains(&3));
    (m, b)
}

fn chase(order: Order) -> Intent {
    Intent::Order { piece: 1, order }
}

/// A R1 (ADR 0018, item 11, fatia c4): o alvo de `seguir` ou de `encontro` que sai da vista do grupo depois da
/// ordem aceita leva a ordem para a marca: o `ordem` de ir até onde o grupo o viu por último, na mesma intenção que
/// o tirou da vista, com o passo da ordem e o salto do `encontro`. Com ou sem a marca, a vista do grupo depois da
/// conversão é a mesma, salvo a própria marca, e o `ordem` vai na narração.
#[test]
fn the_lost_target_goes_to_the_mark() {
    let cases = [
        (
            Order::Follow {
                target: 3,
                speed: 100,
            },
            false,
        ),
        (
            Order::Approach {
                target: 3,
                speed: 120,
                jump: true,
            },
            true,
        ),
    ];
    for (order, jump) in cases {
        let mut views = Vec::new();
        for mark in [true, false] {
            let (m, mut b) = chase_scene();
            run(&mut b, &m, Role::Player(7), &chase(order.clone()));
            let before = view(&b, &m, None);
            let events = run(&mut b, &m, Role::Master, &Intent::Hide { piece: 3, mark });
            let speed = if jump { 120 } else { 100 };
            let to_mark = EventKind::Ordered {
                piece: 1,
                order: Order::GoTo {
                    dest: p(700, 450),
                    speed,
                    jump,
                },
            };
            assert_eq!(
                kinds_of(&events),
                vec![EventKind::Hidden { piece: 3, mark }, to_mark.clone()]
            );
            let after = view(&b, &m, Some(&before));
            assert_eq!(
                centelha_grid::board::batch::narrate(Audience::Players, &b, &after, &events),
                vec![to_mark]
            );
            let marks: Vec<(u32, Point)> = after.marks.iter().map(|k| (k.piece, k.pos)).collect();
            assert_eq!(marks, if mark { vec![(3, p(700, 450))] } else { vec![] });
            views.push(View {
                marks: Vec::new(),
                ..after
            });
        }
        assert_eq!(views[0], views[1], "{order:?}");
    }
}

/// A R1 pelos outros jeitos de sair da vista: a porta que fecha, e o Mestre que põe o alvo noutro lugar fora da
/// vista (a marca é onde ele estava, não o lugar novo). Ficam como estão: o alvo que muda de lugar à vista, a ordem
/// que já mirava um alvo fora da vista (dada pelo Mestre) e a ordem de peça do Mestre.
#[test]
fn the_lost_target_by_door_and_by_move() {
    let follow = Order::Follow {
        target: 3,
        speed: 100,
    };
    let to_mark = EventKind::Ordered {
        piece: 1,
        order: Order::GoTo {
            dest: p(700, 450),
            speed: 100,
            jump: false,
        },
    };
    // a porta fecha
    let (m, mut b) = chase_scene();
    run(&mut b, &m, Role::Player(7), &chase(follow.clone()));
    let shut = Intent::Door {
        piece: None,
        wall: 1,
        action: DoorAction::Close,
    };
    let events = run(&mut b, &m, Role::Master, &shut);
    assert_eq!(events.len(), 2);
    assert_eq!(events[1].kind, to_mark);
    // o Mestre põe o alvo fora da vista: a marca é o lugar de antes
    let (m, mut b) = chase_scene();
    run(&mut b, &m, Role::Player(7), &chase(follow.clone()));
    let away = Intent::Reposition {
        piece: 3,
        to: p(700, 800),
    };
    let events = run(&mut b, &m, Role::Master, &away);
    assert_eq!(
        kinds_of(&events),
        vec![
            EventKind::Repositioned {
                piece: 3,
                to: p(700, 800)
            },
            to_mark.clone()
        ]
    );
    // escondido e movido depois: a ordem já é a da marca, e nada mais muda
    let events = run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Hide {
            piece: 3,
            mark: true,
        },
    );
    assert_eq!(events.len(), 1);
    assert_eq!(b.orders().get(1), Some(&to_mark_order()));
    // o alvo que muda de lugar à vista não converte
    let (m, mut b) = chase_scene();
    run(&mut b, &m, Role::Player(7), &chase(follow.clone()));
    let near = Intent::Reposition {
        piece: 3,
        to: p(700, 470),
    };
    assert_eq!(run(&mut b, &m, Role::Master, &near).len(), 1);
    assert_eq!(b.orders().get(1), Some(&follow));
    // a ordem do Mestre para a peça do jogador, a um alvo já fora da vista: fica
    let (m, mut b) = chase_scene();
    run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Hide {
            piece: 3,
            mark: true,
        },
    );
    run(&mut b, &m, Role::Master, &chase(follow.clone()));
    assert_eq!(run(&mut b, &m, Role::Master, &shut).len(), 1);
    assert_eq!(b.orders().get(1), Some(&follow));
    // a ordem da peça do Mestre: fica
    let (m, mut b) = chase_scene();
    let of_master = Intent::Order {
        piece: 4,
        order: follow.clone(),
    };
    run(&mut b, &m, Role::Master, &of_master);
    assert_eq!(run(&mut b, &m, Role::Master, &shut).len(), 1);
    assert_eq!(b.orders().get(4), Some(&follow));
}

/// A R1 pelos olhos do grupo: a peça 1 anda fora de hora para trás do muro e perde o alvo; com a porta fechada, o
/// grupo vê a 3 pelo aliado 6, do outro lado, e o Mestre desalia ou tira o aliado. Tirar a própria peça que segue
/// não converte nada (a ordem sai com ela).
#[test]
fn the_lost_target_by_the_eyes() {
    let follow = Order::Follow {
        target: 3,
        speed: 100,
    };
    let to_mark = EventKind::Ordered {
        piece: 1,
        order: to_mark_order(),
    };
    // a peça 1 atrás do muro 0, sem ver a 3; a 20 do jogador, fora da luta, a vê pela porta e anda para onde a
    // secreta fechada tapa
    let (m, mut b) = chase_scene();
    to(&mut b, &m, 1, 300, 200);
    place(&mut b, &m, 20, piece(450, 450, Owner::Player(7)));
    run(&mut b, &m, Role::Player(7), &chase(follow.clone()));
    let walk = Intent::Move {
        piece: 20,
        route: vec![p(450, 450), p(200, 750)],
        expect: p(450, 450),
    };
    let events = run(&mut b, &m, Role::Player(7), &walk);
    assert!(
        matches!(events[0].kind, EventKind::Moved { .. }),
        "{events:?}"
    );
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1].kind, to_mark);
    // o aliado 6 é o único olho que vê a 3
    let eye = || {
        let (m, mut b) = chase_scene();
        door(&mut b, &m, 1, DoorAction::Close);
        place(&mut b, &m, 6, piece(900, 450, Owner::Master));
        master(
            &mut b,
            &m,
            &Intent::Ally {
                piece: 6,
                shows_intents: false,
            },
        );
        assert!(ids(&view(&b, &m, None)).contains(&3));
        run(&mut b, &m, Role::Player(7), &chase(follow.clone()));
        (m, b)
    };
    for intent in [Intent::Unally { piece: 6 }, Intent::Remove { piece: 6 }] {
        let (m, mut b) = eye();
        let events = run(&mut b, &m, Role::Master, &intent);
        assert_eq!(events.len(), 2, "{intent:?}");
        assert_eq!(events[1].kind, to_mark, "{intent:?}");
    }
    // tirar a peça que segue: só a `removida`
    let (m, mut b) = chase_scene();
    run(&mut b, &m, Role::Player(7), &chase(follow));
    let events = run(&mut b, &m, Role::Master, &Intent::Remove { piece: 1 });
    assert_eq!(kinds_of(&events), vec![EventKind::Removed { piece: 1 }]);
}

/// O alvo tirado conta como o que sai da vista (decisão da coordenação na fatia c4): a ordem de seguir vira a ida à
/// marca, e a vista do grupo é a mesma de quando o Mestre esconde o alvo sem marca. O alvo que o grupo já não via,
/// tirado, só leva a ordem junto.
#[test]
fn the_removed_target_goes_to_the_mark() {
    let follow = Order::Follow {
        target: 3,
        speed: 100,
    };
    let to_mark = EventKind::Ordered {
        piece: 1,
        order: to_mark_order(),
    };
    let after = |intent: &Intent| {
        let (m, mut b) = chase_scene();
        run(&mut b, &m, Role::Player(7), &chase(follow.clone()));
        let before = view(&b, &m, None);
        let events = run(&mut b, &m, Role::Master, intent);
        (kinds_of(&events), view(&b, &m, Some(&before)), b)
    };
    let (removed, v_removed, b) = after(&Intent::Remove { piece: 3 });
    assert_eq!(
        removed,
        vec![EventKind::Removed { piece: 3 }, to_mark.clone()]
    );
    assert_eq!(b.orders().get(1), Some(&to_mark_order()));
    let (hidden, v_hidden, _) = after(&Intent::Hide {
        piece: 3,
        mark: false,
    });
    assert_eq!(hidden[1], to_mark);
    assert_eq!(v_removed, v_hidden);
    // o alvo fora da vista (a ordem do Mestre), tirado: só a `removida`
    let (m, mut b) = chase_scene();
    master(
        &mut b,
        &m,
        &Intent::Hide {
            piece: 4,
            mark: false,
        },
    );
    master(
        &mut b,
        &m,
        &Intent::Order {
            piece: 1,
            order: Order::Follow {
                target: 4,
                speed: 100,
            },
        },
    );
    let events = run(&mut b, &m, Role::Master, &Intent::Remove { piece: 4 });
    assert_eq!(kinds_of(&events), vec![EventKind::Removed { piece: 4 }]);
    assert_eq!(b.orders().get(1), None);
}

/// A peça do Mestre que o grupo vê e que para numa escondida dá o `esbarrou`: ela também para noutro lugar por algo que o
/// grupo não vê. A que o grupo não vê não dá.
#[test]
fn the_master_piece_in_sight_bumps() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 800, Owner::Player(7)));
    place(&mut b, &m, 3, piece(100, 450, Owner::Master));
    master(
        &mut b,
        &m,
        &Intent::PlaceHidden {
            piece: 4,
            body: Piece {
                side: 2,
                ..piece(200, 450, Owner::Master)
            },
        },
    );
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (3, 12, 5)],
        },
    );
    master(
        &mut b,
        &m,
        &Intent::Order {
            piece: 3,
            order: Order::GoTo {
                dest: p(300, 450),
                speed: 200,
                jump: false,
            },
        },
    );
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let pos = b.pieces().get(3).map_or_else(|| bad("peça"), |q| q.pos);
    assert!(pos.x() < 160, "{pos:?}");
    let bump = EventKind::Bumped {
        piece: 3,
        into: Bump::Piece(4),
        pos,
    };
    assert_eq!(kinds_of(&events)[1..], [bump], "{events:?}");
}

fn to_mark_order() -> Order {
    Order::GoTo {
        dest: p(700, 450),
        speed: 100,
        jump: false,
    }
}

/// O desfazer da R1: o Mestre desfaz um evento por vez, sempre o último. O `ordem` da conversão vem depois do
/// evento que tirou o alvo da vista; desfazer esse evento antes dá `NotLast`. Desfeito o `ordem`, a ordem de
/// seguir volta (o alvo segue fora da vista: é escolha do Mestre); desfeito depois o `escondida`, tudo volta.
#[test]
fn the_undo_of_the_lost_target() {
    let (m, mut b) = chase_scene();
    let base = b.clone();
    let follow = Order::Follow {
        target: 3,
        speed: 100,
    };
    let mut log = run(&mut b, &m, Role::Player(7), &chase(follow.clone()));
    log.extend(run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Hide {
            piece: 3,
            mark: true,
        },
    ));
    let (hidden, converted) = (log[1].seq, log[2].seq);
    assert!(matches!(log[2].kind, EventKind::Ordered { .. }));
    assert_eq!(
        undo(&base, &m, Role::Master, &log, hidden, None).err(),
        Some(Refusal::NotLast)
    );
    let (first, back) = undo(&base, &m, Role::Master, &log, converted, None)
        .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(back.orders().get(1), Some(&follow));
    assert!(back.hidden().contains(3));
    log.extend(first);
    let (_, again) = undo(&base, &m, Role::Master, &log, hidden, None)
        .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(again.orders().get(1), Some(&follow));
    assert!(!again.hidden().contains(3));
}

/// O desfazer do fechamento com `esbarrou`: um evento por vez, o último primeiro. Desfazer o `tick` antes do
/// `esbarrou` dá `NotLast`; desfeito o `esbarrou`, as peças e as ordens não mudam; desfeito depois o `tick`, a peça volta e a ordem também.
#[test]
fn the_undo_of_the_tick_bump() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(100, 450, Owner::Player(7)));
    master(
        &mut b,
        &m,
        &Intent::PlaceHidden {
            piece: 4,
            body: piece(350, 450, Owner::Master),
        },
    );
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6)],
        },
    );
    let base = b.clone();
    let order = Intent::Order {
        piece: 1,
        order: Order::GoTo {
            dest: p(300, 450),
            speed: 200,
            jump: false,
        },
    };
    let mut log = run(&mut b, &m, Role::Player(7), &order);
    let ordered = b.clone();
    log.extend(run(&mut b, &m, Role::Master, &Intent::CloseTick));
    assert!(matches!(log[1].kind, EventKind::TickClosed { .. }));
    assert!(matches!(log[2].kind, EventKind::Bumped { .. }));
    let (tick, bump) = (log[1].seq, log[2].seq);
    assert_eq!(
        undo(&base, &m, Role::Master, &log, tick, None).err(),
        Some(Refusal::NotLast)
    );
    let (first, back) = undo(&base, &m, Role::Master, &log, bump, None)
        .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(back.pieces(), b.pieces());
    assert_eq!(back.orders(), b.orders());
    log.extend(first);
    let (_, again) = undo(&base, &m, Role::Master, &log, tick, None)
        .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(again.pieces(), ordered.pieces());
    assert_eq!(again.orders(), ordered.orders());
}

/// O esbarrou pela distância do começo (ADR 0018, item 11): a escondida 3 fica de 0 a 5 cm de encostar na peça 1,
/// na frente da ordem. A colada (0 cm, a menos de 1 cm de encostar) não avisa; de 1 cm em diante, a escondida barra
/// a peça (que não sai do lugar, ou anda até ficar de 2 a 3 cm dela) e o Mestre recebe o `esbarrou`, sempre.
#[test]
fn the_tick_bump_by_the_gap() {
    let m = room();
    for g in 0..=5 {
        let mut b = Board::new(&m, Mode::Pgr);
        place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
        master(
            &mut b,
            &m,
            &Intent::PlaceHidden {
                piece: 3,
                body: piece(350 + g, 450, Owner::Master),
            },
        );
        master(
            &mut b,
            &m,
            &Intent::Initiative {
                rolls: vec![(1, 12, 6)],
            },
        );
        let order = Order::GoTo {
            dest: p(480, 450),
            speed: 200,
            jump: false,
        };
        run(
            &mut b,
            &m,
            Role::Player(7),
            &Intent::Order { piece: 1, order },
        );
        let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        let end = b.pieces().get(1).map_or_else(|| bad("peça"), |q| q.pos);
        let gap = end.x().abs_diff(350 + g) - 50;
        // a peça nunca chega mais perto do que estava, nem passa de 3 cm quando anda
        assert!(
            gap >= g.unsigned_abs().min(2) && gap <= g.unsigned_abs().max(3),
            "{g} {end:?}"
        );
        let bumps: Vec<&EventKind> = events
            .iter()
            .map(|e| &e.kind)
            .filter(|k| matches!(k, EventKind::Bumped { .. }))
            .collect();
        let want = EventKind::Bumped {
            piece: 1,
            into: Bump::Piece(3),
            pos: end,
        };
        // a colada (a menos de 1 cm de encostar no começo) não avisa; a partir de 1 cm, a que barra avisa sempre
        if g == 0 {
            assert!(bumps.is_empty(), "{g} {events:?}");
        } else {
            assert_eq!(bumps, vec![&want], "{g} {events:?}");
        }
    }
}

/// O `esbarrou` do fechamento do Tick (ADR 0018, item 11, para o aviso da ação pronta): a peça 1 do jogador anda
/// até encostar na 3 escondida e ganha o `esbarrou` depois do `tick`; a 2, que encosta na 5 à vista, não. O
/// `esbarrou` não vai na narração. No Tick seguinte, a 1, barrada de novo pela 3 (a 3 cm dela, não colada), dá
/// outro.
#[test]
fn the_tick_bump_warns_the_master() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 2, piece(300, 700, Owner::Player(7)));
    master(
        &mut b,
        &m,
        &Intent::PlaceHidden {
            piece: 3,
            body: piece(420, 450, Owner::Master),
        },
    );
    place(&mut b, &m, 5, piece(420, 700, Owner::Master));
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (2, 12, 5)],
        },
    );
    let go = |b: &mut Board, id: u32, y: i32| {
        let order = Order::GoTo {
            dest: p(480, y),
            speed: 200,
            jump: false,
        };
        run(b, &m, Role::Player(7), &Intent::Order { piece: id, order });
    };
    go(&mut b, 1, 450);
    go(&mut b, 2, 700);
    let before = view(&b, &m, None);
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let at = b.pieces().get(1).map(|q| q.pos);
    assert_eq!(at, Some(p(368, 450)), "{events:?}");
    assert_eq!(b.pieces().get(2).map(|q| q.pos), Some(p(368, 700)));
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(matches!(events[0].kind, EventKind::TickClosed { .. }));
    assert_eq!(
        events[1].kind,
        EventKind::Bumped {
            piece: 1,
            into: Bump::Piece(3),
            pos: p(368, 450)
        }
    );
    assert_eq!(events[1].v, 2);
    let after = view(&b, &m, Some(&before));
    let told = centelha_grid::board::batch::narrate(Audience::Players, &b, &after, &events);
    assert!(
        told.iter()
            .all(|k| matches!(k, EventKind::TickClosed { .. })),
        "{told:?}"
    );
    // parada a 3 cm dela, não colada: anda 1 cm, barrada de novo, e avisa de novo
    go(&mut b, 1, 450);
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(
        events[1].kind,
        EventKind::Bumped {
            piece: 1,
            into: Bump::Piece(3),
            pos: p(368, 450)
        }
    );
}

/// O caso do CI de 22/12/2026: a rota da 20 passa a 50,04 cm do centro do aliado escondido 4 (a 0,04 cm de
/// encostar) e, só no mundo B, bate depois na 5 escondida. Antes, a busca do contato saía da ordem e a peça parava
/// longe, com o esbarrou na 4 só no B. Agora o que o jogador não vê barra com 1 cm de folga: a 4 barra nos dois
/// mundos, no mesmo ponto, junto dela, e os dois mundos dão os mesmos eventos.
#[test]
fn the_cut_ignores_the_grazed_piece() {
    let (m, a, b) = two_worlds(&[(100, 900, true)], false, 2, false);
    let intent = Intent::Move {
        piece: 20,
        route: vec![p(150, 450), p(85, 213), p(109, 914)],
        expect: p(150, 450),
    };
    let kinds = |board: &Board| {
        validate(board, &m, Role::Player(7), &intent)
            .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    assert_eq!(kinds(&a), kinds(&b));
    let cut = kinds(&b).unwrap_or_else(|why| bad(&format!("{why}")));
    let [
        EventKind::Moved { path, .. },
        EventKind::Bumped {
            piece: 20,
            into: Bump::Piece(4),
            pos,
        },
    ] = &cut[..]
    else {
        bad(&format!("{cut:?}"))
    };
    assert_eq!(path.last(), Some(pos));
    // junto da 4 (em (150, 650), os dois raios de 25), com a folga: o pedaço exato para a 51,5 cm ou mais do centro
    // dela, o passo é de até 1,42 cm e o arredondamento tira até meio
    let d = f64::from(pos.x() - 150).hypot(f64::from(pos.y() - 650));
    assert!((51.0..53.5).contains(&d), "{pos:?} {d}");
}
/// A escondida rente à rota não desloca a parada (ADR 0018, item 11): a rota da peça 1 bate na escondida 5, e uma
/// segunda escondida, a 4, fica rente à rota, de um lado, do outro, ou não existe. Quando a 4 não barra (a rota
/// passa a 1 cm ou mais de encostar nela), os eventos são os do mundo sem ela, iguais; quando barra, o esbarrou é
/// nela. O teste confere que os dois casos acontecem.
#[test]
fn the_grazed_piece_changes_nothing() {
    let m = room();
    let events = |graze: Option<(i32, i32)>, end: i32| {
        let mut b = Board::new(&m, Mode::Pgr);
        place(&mut b, &m, 1, piece(85, 213, Owner::Player(7)));
        let hidden = [(5, Some((100, 900))), (4, graze)];
        for (id, at) in hidden {
            if let Some((x, y)) = at {
                master(
                    &mut b,
                    &m,
                    &Intent::PlaceHidden {
                        piece: id,
                        body: piece(x, y, Owner::Master),
                    },
                );
            }
        }
        let intent = Intent::Move {
            piece: 1,
            route: vec![p(85, 213), p(end, 914)],
            expect: p(85, 213),
        };
        validate(&b, &m, Role::Player(7), &intent)
            .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    let (mut same, mut bars) = (0, 0);
    for end in 95..126 {
        let alone = events(None, end);
        for x in [48, 49, 50, 51, 149, 150, 151, 152] {
            for y in [640, 650, 660] {
                let with = events(Some((x, y)), end);
                let on_graze = matches!(
                    with.as_deref(),
                    Ok([
                        ..,
                        EventKind::Bumped {
                            into: Bump::Piece(4),
                            ..
                        }
                    ])
                );
                if on_graze {
                    bars += 1;
                } else {
                    same += 1;
                    assert_eq!(with, alone, "{end} ({x}, {y})");
                }
            }
        }
    }
    assert!(same > 100 && bars > 100, "{same} {bars}");
}
/// O mundo dos testes de rota rente: o A dos dois mundos, sem extras, com as escondidas `extra` do Mestre (a partir
/// da 5).
fn hidden_world(extra: &[(i32, i32)]) -> Option<(Map, Board)> {
    let (m, _, mut b) = two_worlds(&[], false, 0, false);
    for (k, &(x, y)) in extra.iter().enumerate() {
        let id = 5 + u32::try_from(k).ok()?;
        let intent = Intent::PlaceHidden {
            piece: id,
            body: piece(x, y, Owner::Master),
        };
        for e in &validate(&b, &m, Role::Master, &intent).ok()? {
            apply(&mut b, &m, e).ok()?;
        }
    }
    Some((m, b))
}

/// Os eventos da rota da peça 20 do jogador.
fn walk_20(b: &Board, m: &Map, route: &[Point]) -> Result<Vec<EventKind>, Refusal> {
    let intent = Intent::Move {
        piece: 20,
        route: route.to_vec(),
        expect: p(150, 450),
    };
    validate(b, m, Role::Player(7), &intent).map(|e| e.into_iter().map(|e| e.kind).collect())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, max_global_rejects: 100_000, ..ProptestConfig::default() })]

    /// A escondida rente à rota em pares de mundos (ADR 0018, item 11): a rota da 20 bate numa escondida, a 5, e
    /// uma ou duas escondidas ficam rentes à reta antes dela, de um lado ou dos dois, de 0 a 1,2 cm de encostar. O
    /// mundo sem elas e o mundo com elas dão a mesma recusa, ou os mesmos eventos, byte a byte; a única divergência
    /// aceita é a rota que bate numa delas (passa a menos de 1 cm de encostar), com o esbarrou nela.
    #[test]
    fn the_grazed_hidden_changes_nothing(
        (ex, ey) in (30..480_i32, 130..970_i32),
        u in 0.35_f64..0.95,
        (t, eps) in (0.05_f64..0.8, 0.0_f64..1.2),
        side in any::<bool>(),
        second in prop::option::of((0.05_f64..0.8, 0.0_f64..1.2)),
    ) {
        let s = (150.0_f64, 450.0_f64);
        let d = (f64::from(ex) - s.0, f64::from(ey) - s.1);
        let len = d.0.hypot(d.1);
        prop_assume!(len > 100.0);
        let nrm = (-d.1 / len, d.0 / len);
        let sg = if side { 1.0 } else { -1.0 };
        #[allow(clippy::cast_possible_truncation)]
        let at = |tt: f64, off: f64| {
            ((s.0 + d.0 * tt + nrm.0 * off).round() as i32, (s.1 + d.1 * tt + nrm.1 * off).round() as i32)
        };
        prop_assume!(t < u - 0.12);
        let barrier = at(u, 0.0);
        let mut pts = vec![barrier, at(t, sg * (50.0 + eps))];
        if let Some((t2, e2)) = second {
            prop_assume!(t2 < u - 0.12);
            pts.push(at(t2, -sg * (50.0 + e2)));
        }
        let route = [p(150, 450), p(ex, ey)];
        let (Some((m, x)), Some((_, y))) = (hidden_world(&[barrier]), hidden_world(&pts)) else {
            return Ok(());
        };
        prop_assert_eq!(seen(&x, &m, Audience::Players), seen(&y, &m, Audience::Players));
        let (ox, oy) = (walk_20(&x, &m, &route), walk_20(&y, &m, &route));
        // a rente que barra também (a rota passa a menos de 1 cm de encostar nela) até onde a 5 barra: a
        // divergência aceita, mesmo que o esbarrou diga a 5, de número menor, quando as duas barram no mesmo passo
        let gone = |r: &Result<Vec<EventKind>, Refusal>| match r.as_deref() {
            Ok([EventKind::Moved { path, .. }, ..]) => path.last().map_or(0.0, |q| {
                f64::from(q.x() - 150).hypot(f64::from(q.y() - 450))
            }),
            _ => 0.0,
        };
        // onde cada mundo para a peça sem as aliadas 1 e 2, que a fariam voltar de cima delas
        let stop = |b: &Board| {
            let mut b = b.clone();
            for piece in [1, 2] {
                master(&mut b, &m, &Intent::Remove { piece });
            }
            walk_20(&b, &m, &route)
        };
        let until = gone(&stop(&x));
        let bars = pts[1..].iter().any(|&g| {
            hidden_world(&[g]).is_some_and(|(_, w)| {
                let alone = stop(&w);
                matches!(alone.as_deref(), Ok([.., EventKind::Bumped { .. }]))
                    && gone(&alone) <= until + 2.0
            })
        });
        if !bars {
            prop_assert_eq!(ox, oy, "{:?}", pts);
        }
    }
}

/// O fechamento do Tick com a ordem da peça 1 do jogador, de (300, 450) até `dest`, com a velocidade `speed`: os
/// eventos da ordem e do fechamento.
fn tick_1(b: &Board, m: &Map, dest: Point, speed: i32) -> Result<Vec<EventKind>, Refusal> {
    let mut b = b.clone();
    let order = Order::GoTo {
        dest,
        speed,
        jump: false,
    };
    let mut out = Vec::new();
    for intent in [Intent::Order { piece: 1, order }, Intent::CloseTick] {
        let role = if matches!(intent, Intent::CloseTick) {
            Role::Master
        } else {
            Role::Player(7)
        };
        let events = validate(&b, m, role, &intent)?;
        for e in &events {
            apply(&mut b, m, e).map_err(|_| Refusal::NotYours)?;
        }
        out.extend(events.into_iter().map(|e| e.kind));
    }
    Ok(out)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, max_global_rejects: 100_000, ..ProptestConfig::default() })]

    /// A escondida rente no Tick, em pares de mundos (ADR 0018, item 11): a ordem da peça 1 bate numa escondida,
    /// a 5, e uma ou duas escondidas ficam rentes à reta antes dela, de um lado ou dos dois, de 0 a 1,2 cm de
    /// encostar. O fechamento do Tick sem elas e com elas dá os mesmos eventos, byte a byte, salvo quando uma delas
    /// barra também (a divergência aceita, como na rota). A peça que para na 5 colada numa rente tem também o `esbarrou`
    /// nela, só do Mestre.
    #[test]
    fn the_tick_grazed_hidden_changes_nothing(
        (ex, ey) in (30..480_i32, 130..970_i32),
        u in 0.35_f64..0.95,
        (t, eps) in (0.05_f64..0.8, 0.0_f64..1.2),
        side in any::<bool>(),
        second in prop::option::of((0.05_f64..0.8, 0.0_f64..1.2)),
    ) {
        let s = (300.0_f64, 450.0_f64);
        let d = (f64::from(ex) - s.0, f64::from(ey) - s.1);
        let len = d.0.hypot(d.1);
        prop_assume!(len > 100.0 && u * len < 380.0);
        let nrm = (-d.1 / len, d.0 / len);
        let sg = if side { 1.0 } else { -1.0 };
        #[allow(clippy::cast_possible_truncation)]
        let at = |tt: f64, off: f64| {
            ((s.0 + d.0 * tt + nrm.0 * off).round() as i32, (s.1 + d.1 * tt + nrm.1 * off).round() as i32)
        };
        prop_assume!(t < u - 0.12);
        let barrier = at(u, 0.0);
        let mut pts = vec![barrier, at(t, sg * (50.0 + eps))];
        if let Some((t2, e2)) = second {
            prop_assume!(t2 < u - 0.12);
            pts.push(at(t2, -sg * (50.0 + e2)));
        }
        let dest = p(ex, ey);
        let (Some((m, x)), Some((_, y))) = (hidden_world(&[barrier]), hidden_world(&pts)) else {
            return Ok(());
        };
        prop_assume!(seen(&x, &m, Audience::Players) == seen(&y, &m, Audience::Players));
        let (ox, oy) = (tick_1(&x, &m, dest, 400), tick_1(&y, &m, dest, 400));
        // quanto a peça 1 andou no Tick (a posição dela no fechamento)
        let gone = |r: &Result<Vec<EventKind>, Refusal>| {
            r.as_ref()
                .ok()
                .and_then(|v| {
                    v.iter().find_map(|k| match k {
                        EventKind::TickClosed { positions, .. } => {
                            positions.iter().find(|(id, _)| *id == 1).map(|&(_, q)| q)
                        }
                        _ => None,
                    })
                })
                .map_or(0.0, |q| f64::from(q.x() - 300).hypot(f64::from(q.y() - 450)))
        };
        // onde cada mundo para a peça sem as aliadas 2 e 20, que a fariam recuar de cima delas
        let stop = |b: &Board| {
            let mut b = b.clone();
            for piece in [2, 20] {
                master(&mut b, &m, &Intent::Remove { piece });
            }
            tick_1(&b, &m, dest, 400)
        };
        let until = gone(&stop(&x));
        // a rente barra também quando, sozinha, ela para a peça antes do mundo vazio e até onde a 5 para (a colada
        // barra sem esbarrou: a peça já estava junto dela)
        let free_run = hidden_world(&[]).map_or(0.0, |(_, w)| gone(&stop(&w)));
        let bars = pts[1..].iter().any(|&g| {
            hidden_world(&[g]).is_some_and(|(_, w)| {
                let events = stop(&w);
                let alone = gone(&events);
                // ou barra no fim exato do passo do Tick: a mesma parada do mundo vazio, com o esbarrou nela
                let bumped = events
                    .as_ref()
                    .is_ok_and(|v| v.iter().any(|k| matches!(k, EventKind::Bumped { .. })));
                (alone < free_run || bumped) && alone <= until + 2.0
            })
        });
        let beside = |r: Result<Vec<EventKind>, Refusal>| {
            r.map(|mut v| {
                v.retain(|k| !matches!(k, EventKind::Bumped { into: Bump::Piece(q), .. } if *q > 5));
                v
            })
        };
        if !bars {
            prop_assert_eq!(ox, beside(oy), "{:?}", pts);
        }
    }
}

/// A medida das coladas no Tick (ADR 0018, item 11): a escondida T a menos de 1 cm de encostar na peça 1 no começo
/// do Tick barra sem folga, e a peça pode se afastar dela. Em pares de mundos (com a T e sem ela), a ordem da peça
/// 1 vai em 72 direções, com e sem a escondida 5 adiante; quando a T não barra (a peça anda até onde andaria sem
/// ela), a medida é a diferença dos eventos e das paradas. Rodar com
/// `cargo test -p centelha-grid --release --test board_view the_tick_glued_residual -- --ignored --nocapture`.
#[test]
#[ignore = "medida"]
fn the_tick_glued_residual() {
    let at_tick = |r: &Result<Vec<EventKind>, Refusal>| {
        r.as_ref().ok().and_then(|v| {
            v.iter().find_map(|k| match k {
                EventKind::TickClosed { positions, .. } => Some(
                    positions
                        .iter()
                        .find(|(id, _)| *id == 1)
                        .map_or(p(300, 450), |&(_, q)| q),
                ),
                _ => None,
            })
        })
    };
    let (mut pairs, mut barring, mut differ, mut worst) = (0_u32, 0_u32, 0_u32, 0.0_f64);
    let mut sample = Vec::new();
    for deg in (0..360).step_by(5) {
        let th = f64::from(deg).to_radians();
        #[allow(clippy::cast_possible_truncation)]
        let pt = |r: f64, a: f64| {
            (
                (300.0 + r * a.cos()).round() as i32,
                (450.0 + r * a.sin()).round() as i32,
            )
        };
        let end = pt(150.0, th);
        let dest = p(end.0, end.1);
        for ahead in [None, Some(pt(110.0, th))] {
            let base: Vec<(i32, i32)> = ahead.into_iter().collect();
            let Some((m, x)) = hidden_world(&base) else {
                continue;
            };
            let ox = tick_1(&x, &m, dest, 400);
            for side in (0..360).step_by(15) {
                let a = th + f64::from(side).to_radians();
                for gap in [0.0, 0.3, 0.6, 0.9] {
                    let g = pt(50.0 + gap, a);
                    let mut pts = base.clone();
                    pts.push(g);
                    let Some((_, y)) = hidden_world(&pts) else {
                        continue;
                    };
                    pairs += 1;
                    let oy = tick_1(&y, &m, dest, 400);
                    let (Some(sx), Some(sy)) = (at_tick(&ox), at_tick(&oy)) else {
                        continue;
                    };
                    let run = |q: Point| f64::from(q.x() - 300).hypot(f64::from(q.y() - 450));
                    if run(sy) + 0.5 < run(sx) {
                        barring += 1;
                        continue;
                    }
                    if ox != oy {
                        differ += 1;
                        let d = f64::from(sx.x() - sy.x()).hypot(f64::from(sx.y() - sy.y()));
                        if d >= worst {
                            worst = d;
                            sample =
                                vec![format!("{deg} {side} {gap} {ahead:?} {g:?}: {ox:?} {oy:?}")];
                        }
                    }
                }
            }
        }
    }
    println!(
        "COLADAS TICK pares={pairs} barram={barring} diferentes={differ} pior={worst:.2} cm {sample:?}"
    );
}

/// A colada em Ticks seguidos (ADR 0018, item 11): a escondida T fica colada na peça 1 (de 0 a 0,9 cm de encostar,
/// de vários lados) e a peça vai e volta rente a ela, oito Ticks, com ordens que passam de raspão, se afastam e se
/// aproximam. A peça nunca termina sobre a T, em nenhum Tick; depois, a `mover_fora_de_hora` do jogador (para longe
/// da T) e o `validate` do Mestre aceitam o estado.
#[test]
fn the_glued_hidden_never_overlaps() {
    let mut checked = 0;
    for side in (0..360).step_by(20) {
        for gap in [0.0, 0.3, 0.6, 0.9] {
            let a = f64::from(side).to_radians();
            #[allow(clippy::cast_possible_truncation)]
            let g = (
                (300.0 + (50.0 + gap) * a.cos()).round() as i32,
                (450.0 + (50.0 + gap) * a.sin()).round() as i32,
            );
            let Some((m, mut b)) = hidden_world(&[g]) else {
                continue;
            };
            let dests = [
                p(420, 450),
                p(180, 450),
                p(300, 560),
                p(300, 340),
                p(g.0, g.1),
                p(400, 380),
                p(200, 520),
                p(300, 450),
            ];
            for dest in dests {
                let order = Order::GoTo {
                    dest,
                    speed: 150,
                    jump: false,
                };
                if validate(
                    &b,
                    &m,
                    Role::Player(7),
                    &Intent::Order {
                        piece: 1,
                        order: order.clone(),
                    },
                )
                .is_err()
                {
                    continue;
                }
                run(
                    &mut b,
                    &m,
                    Role::Player(7),
                    &Intent::Order { piece: 1, order },
                );
                run(&mut b, &m, Role::Master, &Intent::CloseTick);
                let q = b.pieces().get(1).map_or(p(0, 0), |q| q.pos);
                let d2 = (q.x() - g.0).pow(2) + (q.y() - g.1).pow(2);
                assert!(d2 >= 50 * 50, "{side} {gap} {dest:?} {q:?}");
                checked += 1;
            }
            // o estado depois: o jogador anda para longe e o Mestre vira a peça
            let q = b.pieces().get(1).map_or(p(0, 0), |q| q.pos);
            let away = p(2 * q.x() - g.0, 2 * q.y() - g.1);
            if (30..=470).contains(&away.x()) && (30..=970).contains(&away.y()) {
                let mv = Intent::OffBeatMove {
                    piece: 1,
                    route: vec![q, away],
                    expect: q,
                    area: false,
                };
                assert!(
                    // fora de hora no relógio: a recusa é a do relógio, a mesma sem a T
                    matches!(
                        validate(&b, &m, Role::Player(7), &mv),
                        Ok(_) | Err(Refusal::Clock(_))
                    ),
                    "{side} {gap} {q:?} {away:?} {:?}",
                    validate(&b, &m, Role::Player(7), &mv)
                );
            }
            let face = Intent::Face {
                piece: 1,
                facing: Dir::new(0, 1).unwrap_or_else(|_| bad("dir")),
            };
            assert!(validate(&b, &m, Role::Master, &face).is_ok());
        }
    }
    assert!(checked > 300, "{checked}");
}

/// A medida da porta rente no Tick (ADR 0018, item 11): o mundo A tem a porta do canto aberta, o B fechada, e a
/// peça 1 vem do leste e para rente a ela, do lado de fora (a porta vai de y 10 a 100 em x 200, com 10 cm de
/// espessura). Conta os pares em que a parada difere sem que o caminho exato do A invada a porta fechada, e se o
/// grupo via a porta no começo do Tick. Rodar com
/// `cargo test -p centelha-grid --release --test board_view the_tick_door_graze -- --ignored --nocapture`.
#[test]
#[ignore = "medida"]
fn the_tick_door_graze() {
    let door = map_with(&format!("{WALLS}, {NOOK}"))
        .walls()
        .get(NOOK_DOOR)
        .copied()
        .unwrap_or_else(|| bad("porta"));
    let (mut pairs, mut differ, mut unseen, mut worst) = (0_u32, 0_u32, 0_u32, 0_i32);
    for sx in (300..=460).step_by(40) {
        for sy in (30..=75).step_by(15) {
            for dx in (224..=242).step_by(1) {
                for dy in (20..=90).step_by(7) {
                    let (m, _, mut a) = two_worlds(&[], false, 0, false);
                    let (_, _, mut b) = two_worlds(&[], false, 0, true);
                    for w in [&mut a, &mut b] {
                        to(w, &m, 3, 420, 250);
                        to(w, &m, 1, sx, sy);
                    }
                    let hidden = !seen_now(&b, &m, Audience::Players)
                        .doors
                        .contains(&NOOK_DOOR);
                    let order = Order::GoTo {
                        dest: p(dx, dy),
                        speed: 400,
                        jump: false,
                    };
                    let intent = Intent::Order { piece: 1, order };
                    if validate(&a, &m, Role::Player(7), &intent).is_err()
                        || validate(&b, &m, Role::Player(7), &intent).is_err()
                    {
                        continue;
                    }
                    run(&mut a, &m, Role::Player(7), &intent);
                    run(&mut b, &m, Role::Player(7), &intent);
                    run(&mut a, &m, Role::Master, &Intent::CloseTick);
                    run(&mut b, &m, Role::Master, &Intent::CloseTick);
                    pairs += 1;
                    let (qa, qb) = (
                        a.pieces().get(1).map(|q| q.pos),
                        b.pieces().get(1).map(|q| q.pos),
                    );
                    let (Some(qa), Some(qb)) = (qa, qb) else {
                        continue;
                    };
                    let crossed = check_path(25, &[p(sx, sy), qa], &[door], &[], &[]).is_err();
                    if qa != qb && !crossed {
                        differ += 1;
                        unseen += u32::from(hidden);
                        worst = worst.max((qa.x() - qb.x()).abs() + (qa.y() - qb.y()).abs());
                    }
                }
            }
        }
    }
    println!("PORTA pares={pairs} diferentes={differ} sem_ver={unseen} pior={worst} cm");
}

/// O esbarrou é a escondida do primeiro passo que bate, mesmo de número maior (ADR 0018, item 11): a rota da 20
/// sobe de (150, 450); a 6, à frente em (150, 300), bate no passo de y 350, e a 5, de lado em (199, 335), bate no
/// passo seguinte, de y 349. A peça para a 2 cm ou mais de encostar na 6.
#[test]
fn the_bump_is_the_first_step() {
    let Some((m, b)) = hidden_world(&[(199, 335), (150, 300)]) else {
        panic!("a cena");
    };
    let got = walk_20(&b, &m, &[p(150, 450), p(150, 200)]);
    assert!(
        matches!(
            got.as_deref(),
            Ok([EventKind::Moved { path, .. }, EventKind::Bumped { into: Bump::Piece(6), pos, .. }])
                if path.last() == Some(pos) && (351..=353).contains(&pos.y()) && pos.x() == 150
        ),
        "{got:?}"
    );
    // sem a 6, a 5 bate um passo depois
    let Some((m, b)) = hidden_world(&[(199, 335)]) else {
        panic!("a cena");
    };
    let got = walk_20(&b, &m, &[p(150, 450), p(150, 200)]);
    assert!(
        matches!(
            got.as_deref(),
            Ok([
                _,
                EventKind::Bumped {
                    into: Bump::Piece(5),
                    ..
                }
            ])
        ),
        "{got:?}"
    );
}

/// A medida do resíduo das rentes (ADR 0018, item 11): 30.000 sorteios fixos da rota da 20 que bate numa escondida
/// adiante, com uma ou duas rentes antes dela, do mesmo lado ou dos dois, de 0 a 1,3 cm de encostar. Fora das que
/// barram também (a rota passa a menos de 1 cm de encostar nela antes de a outra barrar), os eventos com as rentes
/// são os mesmos, byte a byte: nenhum deslocamento. Rodar com
/// `cargo test -p centelha-grid --test board_view the_grazed_residual -- --ignored --nocapture`.
#[test]
#[ignore = "medida longa"]
fn the_grazed_residual() {
    let mut s = 0x9E37_79B9_7F4A_7C15_u64;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        #[allow(clippy::cast_precision_loss)]
        let r = (s >> 11) as f64 / (1_u64 << 53) as f64;
        r
    };
    let gone = |r: &Result<Vec<EventKind>, Refusal>| match r.as_deref() {
        Ok([EventKind::Moved { path, .. }, ..]) => path.last().map_or(0.0, |q| {
            f64::from(q.x() - 150).hypot(f64::from(q.y() - 450))
        }),
        _ => 0.0,
    };
    let (mut cases, mut barring, mut shifts) = (0_u32, 0_u32, Vec::new());
    for _ in 0..30_000 {
        #[allow(clippy::cast_possible_truncation)]
        let (ex, ey) = (30 + (rnd() * 450.0) as i32, 130 + (rnd() * 840.0) as i32);
        let (u, t, eps, eps2, t2) = (
            0.3 + rnd() * 0.65,
            0.03 + rnd() * 0.97,
            rnd() * 1.3,
            rnd() * 1.3,
            0.03 + rnd() * 0.97,
        );
        let d = (f64::from(ex) - 150.0, f64::from(ey) - 450.0);
        let len = d.0.hypot(d.1);
        if len < 100.0 {
            continue;
        }
        let nrm = (-d.1 / len, d.0 / len);
        #[allow(clippy::cast_possible_truncation)]
        let at = |tt: f64, off: f64| {
            (
                (150.0 + d.0 * tt + nrm.0 * off).round() as i32,
                (450.0 + d.1 * tt + nrm.1 * off).round() as i32,
            )
        };
        let barrier = at(u, 0.0);
        let route = [p(150, 450), p(ex, ey)];
        let Some((m, x)) = hidden_world(&[barrier]) else {
            continue;
        };
        let ox = walk_20(&x, &m, &route);
        let (tp, tm, tp2, tm2) = (
            at(t, 50.0 + eps),
            at(t, -50.0 - eps),
            at(t2, 50.0 + eps2),
            at(t2, -50.0 - eps2),
        );
        for (name, pts) in [
            ("T+", vec![tp]),
            ("T-", vec![tm]),
            ("T+T+", vec![tp, tp2]),
            ("T+T-", vec![tp, tm2]),
        ] {
            let mut all = vec![barrier];
            all.extend(&pts);
            let Some((_, y)) = hidden_world(&all) else {
                continue;
            };
            cases += 1;
            let bars = pts.iter().any(|&g| {
                hidden_world(&[g]).is_some_and(|(_, w)| {
                    let alone = walk_20(&w, &m, &route);
                    matches!(alone.as_deref(), Ok([.., EventKind::Bumped { .. }]))
                        && gone(&alone) <= gone(&ox) + 2.0
                })
            });
            if bars {
                barring += 1;
                continue;
            }
            let oy = walk_20(&y, &m, &route);
            if oy != ox {
                shifts.push(format!("{name} {route:?} {all:?}: {ox:?} {oy:?}"));
            }
        }
    }
    println!(
        "RESIDUO casos={cases} barram={barring} deslocamentos={}",
        shifts.len()
    );
    assert!(
        shifts.is_empty() && cases > 20_000,
        "{cases} {:?}",
        shifts.iter().take(4).collect::<Vec<_>>()
    );
}

/// A colada deixa sair, na rota (ADR 0018, item 11): com a escondida 5 encostada (0 cm) à direita da peça 20, a rota
/// para a esquerda, para baixo ou para cima sai inteira, sem `esbarrou`; para a direita, a peça fica, com o
/// `esbarrou` na 5.
#[test]
fn the_glued_hidden_frees_the_route() {
    let (m, b) = hidden_world(&[(200, 450)]).unwrap_or_else(|| bad("cena"));
    let start = p(150, 450);
    for end in [p(60, 450), p(150, 560), p(150, 340)] {
        let events = walk_20(&b, &m, &[start, end]).unwrap();
        assert!(
            matches!(&events[..], [EventKind::Moved { piece: 20, path, .. }] if path[..] == [start, end]),
            "{end:?} {events:?}"
        );
    }
    let events = walk_20(&b, &m, &[start, p(230, 450)]).unwrap();
    assert_eq!(
        events,
        [EventKind::Bumped {
            piece: 20,
            into: Bump::Piece(5),
            pos: start,
        }]
    );
}

/// Onde a peça 1 termina o Tick com a ordem de ir a `dest`, e o que ela esbarrou.
fn tick_end(b: &Board, m: &Map, dest: Point, speed: i32) -> (Point, Vec<Bump>) {
    let mut b = b.clone();
    let order = Order::GoTo {
        dest,
        speed,
        jump: false,
    };
    run(
        &mut b,
        m,
        Role::Player(7),
        &Intent::Order { piece: 1, order },
    );
    let events = kinds_of(&run(&mut b, m, Role::Master, &Intent::CloseTick));
    let bumps = events.into_iter().filter_map(|e| match e {
        EventKind::Bumped { piece: 1, into, .. } => Some(into),
        _ => None,
    });
    let end = b.pieces().get(1).map_or_else(|| bad("peça"), |q| q.pos);
    (end, bumps.collect())
}

/// A colada deixa sair, no Tick (ADR 0018, item 11): com a escondida encostada (0 cm) à direita da peça 1, a ordem
/// para baixo chega; a para a esquerda só para na peça 20, que o grupo vê; e a para a direita não sai do lugar, sem
/// `esbarrou`, porque a colada não avisa de novo.
#[test]
fn the_glued_hidden_frees_the_tick() {
    let (m, b) = hidden_world(&[(350, 450)]).unwrap_or_else(|| bad("cena"));
    assert_eq!(tick_end(&b, &m, p(300, 560), 200), (p(300, 560), vec![]));
    // a 20, em (150, 450), é aliada: a peça para encostada nela, onde a ordem manda
    let (end, bumps) = tick_end(&b, &m, p(200, 450), 200);
    assert_eq!(end, p(200, 450));
    assert!(!bumps.contains(&Bump::Piece(5)), "{bumps:?}");
    assert_eq!(tick_end(&b, &m, p(400, 450), 200), (p(300, 450), vec![]));
}

/// As duas escondidas que barram no mesmo instante do Tick, uma de cada lado do caminho: um `esbarrou` só, na de
/// número menor, qualquer que seja a posta primeiro.
#[test]
fn the_tick_bump_names_the_lower_number() {
    for sides in [[(370, 415), (370, 485)], [(370, 485), (370, 415)]] {
        let (m, b) = hidden_world(&sides).unwrap_or_else(|| bad("cena"));
        assert_eq!(
            tick_end(&b, &m, p(450, 450), 400),
            (p(331, 450), vec![Bump::Piece(5)]),
            "{sides:?}"
        );
    }
}

/// As coladas (ADR 0018, item 11): a escondida a menos de 1 cm de encostar na peça 20 no começo da rota barra o
/// ponto inteiro: a peça pode se afastar dela e nunca termina sobre ela. Com a colada de qualquer lado, a 0, 0,3,
/// 0,6 ou 0,9 cm de encostar, e a rota para qualquer direção, com ou sem outra escondida adiante, os eventos são os
/// do mundo sem a colada, ou a rota para antes, com o esbarrou na colada e o fim fora dela.
#[test]
fn the_glued_hidden_lets_the_route_leave() {
    #[allow(clippy::cast_possible_truncation)]
    let pt = |r: f64, a: f64| {
        (
            (150.0 + r * a.cos()).round() as i32,
            (450.0 + r * a.sin()).round() as i32,
        )
    };
    let end_of = |r: &Result<Vec<EventKind>, Refusal>| match r.as_deref() {
        Ok([EventKind::Moved { path, .. }, ..]) => path.last().copied(),
        _ => Some(p(150, 450)),
    };
    let (mut same, mut barred) = (0, 0);
    for deg in (0..360).step_by(15) {
        let th = f64::from(deg).to_radians();
        let end = pt(300.0, th);
        if !(30..=480).contains(&end.0) || !(30..=970).contains(&end.1) {
            continue;
        }
        let route = [p(150, 450), p(end.0, end.1)];
        for ahead in [None, Some(pt(130.0, th))] {
            for side in (0..360).step_by(30) {
                let a = th + f64::from(side).to_radians();
                for gap in [0.0, 0.3, 0.6, 0.9] {
                    let g = pt(50.0 + gap, a);
                    let base: Vec<(i32, i32)> = ahead.into_iter().collect();
                    let mut pts = vec![g];
                    pts.extend(&base);
                    let (Some((m, x)), Some((_, y))) = (hidden_world(&base), hidden_world(&pts))
                    else {
                        continue;
                    };
                    let (ox, oy) = (walk_20(&x, &m, &route), walk_20(&y, &m, &route));
                    // a colada é a 5, e a da frente passa a 6 no mundo com a colada
                    let renamed = ox.clone().map(|v| {
                        v.into_iter()
                            .map(|k| match k {
                                EventKind::Bumped {
                                    piece,
                                    into: Bump::Piece(5),
                                    pos,
                                } => EventKind::Bumped {
                                    piece,
                                    into: Bump::Piece(6),
                                    pos,
                                },
                                k => k,
                            })
                            .collect::<Vec<_>>()
                    });
                    let q = end_of(&oy).unwrap_or(p(150, 450));
                    let off = (q.x() - g.0).pow(2) + (q.y() - g.1).pow(2) >= 50 * 50;
                    assert!(off, "{deg} {side} {gap} {oy:?}");
                    if oy == renamed {
                        same += 1;
                    } else {
                        barred += 1;
                        assert!(
                            matches!(
                                oy.as_deref(),
                                Ok([
                                    ..,
                                    EventKind::Bumped {
                                        into: Bump::Piece(5),
                                        ..
                                    }
                                ])
                            ),
                            "{deg} {side} {gap} {ox:?} {oy:?}"
                        );
                    }
                }
            }
        }
    }
    assert!(same > 100 && barred > 50, "{same} {barred}");
}
/// A cena da porta no Tick: o mapa dos testes de dois mundos (a sala com o canto atrás do muro baixo, fechado pela
/// porta 6, que o grupo não vê), a peça 1 do jogador em (320, 160), ao sul do muro baixo, e a porta do canto
/// fechada ou aberta. A ordem leva a 1 pela ponta do muro e para dentro do canto, pela porta.
fn nook_scene(shut: bool) -> (Map, Board) {
    nook_scene_in(NOOK, shut)
}

/// A [`nook_scene`] com o canto dado (a porta do canto trocada por uma secreta ou por uma janela).
fn nook_scene_in(nook: &str, shut: bool) -> (Map, Board) {
    let m = map_with(&format!("{WALLS}, {nook}"));
    let mut b = Board::new(&m, Mode::Pgr);
    if !shut {
        door(&mut b, &m, NOOK_DOOR, DoorAction::Open);
    }
    place(&mut b, &m, 1, piece(320, 160, Owner::Player(7)));
    place(&mut b, &m, 3, piece(700, 450, Owner::Master));
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (3, 12, 4)],
        },
    );
    (m, b)
}

/// A porta fechada no Tick (ADR 0018, item 11, fatia c6): a peça 1 do jogador anda pela ponta do muro baixo até a
/// porta do canto, que o grupo não via no começo do Tick, para encostada nela e ganha o `esbarrou` no muro, no
/// número do Mestre, depois do `tick`; não narrado. No Tick seguinte, já encostada, não há outro. Com a porta
/// aberta, a 1 passa e não há esbarrou. E com uma peça do grupo dentro do canto, que vê a porta, a 1 para nela sem
/// esbarrou, como na porta vista.
#[test]
fn the_tick_door_bump_warns_the_master() {
    let order = Intent::Order {
        piece: 1,
        order: Order::GoAlong {
            path: vec![p(290, 55), p(100, 55)],
            speed: 200,
            jump: false,
        },
    };
    let (m, mut b) = nook_scene(true);
    assert!(
        !seen_now(&b, &m, Audience::Players)
            .doors
            .contains(&NOOK_DOOR)
    );
    run(&mut b, &m, Role::Player(7), &order);
    let before = view(&b, &m, None);
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let at = b.pieces().get(1).map(|q| q.pos);
    assert_eq!(at, Some(p(230, 55)), "{events:?}");
    assert_eq!(events.len(), 2, "{events:?}");
    assert!(matches!(events[0].kind, EventKind::TickClosed { .. }));
    assert_eq!(
        events[1].kind,
        EventKind::Bumped {
            piece: 1,
            into: Bump::Wall(NOOK_DOOR),
            pos: p(230, 55)
        }
    );
    assert_eq!(events[1].v, 2);
    let after = view(&b, &m, Some(&before));
    let told = centelha_grid::board::batch::narrate(Audience::Players, &b, &after, &events);
    assert!(
        told.iter()
            .all(|k| matches!(k, EventKind::TickClosed { .. })),
        "{told:?}"
    );
    // encostada desde o começo: sem outro
    run(&mut b, &m, Role::Player(7), &order);
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(events.len(), 1, "{events:?}");
    // aberta: passa, sem esbarrou
    let (m, mut b) = nook_scene(false);
    run(&mut b, &m, Role::Player(7), &order);
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(events.len(), 1, "{events:?}");
    assert!(
        b.pieces().get(1).is_some_and(|q| q.pos.x() < 230),
        "{events:?}"
    );
    // vista por uma peça do grupo dentro do canto: para nela, sem esbarrou
    let (m, mut b) = nook_scene(true);
    place(&mut b, &m, 2, piece(60, 40, Owner::Player(8)));
    assert!(
        seen_now(&b, &m, Audience::Players)
            .doors
            .contains(&NOOK_DOOR)
    );
    run(&mut b, &m, Role::Player(7), &order);
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(p(230, 55)));
    assert_eq!(events.len(), 1, "{events:?}");
}

/// O enxame encosta na porta com o indivíduo, e não com a base de 23 cm: a porção que para a 10 cm dela não esbarrou, e a
/// que começa a 5 cm dela, do outro lado do muro baixo, dá a volta e esbarra.
#[test]
fn the_swarm_bumps_the_door_with_the_individual() {
    let tick = |start: (i32, i32), x: i32, both: bool| {
        let (m, mut b) = nook_scene(true);
        let portion = Piece {
            radius: 23,
            swarm: Some(2),
            ..piece(start.0, start.1, Owner::Player(7))
        };
        place(&mut b, &m, 2, portion);
        let rolls = vec![(2, 12, 6)];
        master(&mut b, &m, &Intent::Initiative { rolls });
        let order = Order::GoAlong {
            path: vec![p(290, start.1), p(290, 55), p(x, 55)],
            speed: 400,
            jump: false,
        };
        let order = Intent::Order { piece: 2, order };
        run(&mut b, &m, Role::Player(7), &order);
        if both {
            run(&mut b, &m, Role::Player(7), &into_nook(100));
        }
        let events = kinds_of(&run(&mut b, &m, Role::Master, &Intent::CloseTick));
        (b.pieces().get(2).map(|q| q.pos), events[1..].to_vec())
    };
    assert_eq!(tick((320, 160), 217, false), (Some(p(217, 55)), vec![]));
    // com a comum encostada na porta no mesmo Tick, só ela esbarra
    let (_, events) = tick((320, 160), 217, true);
    assert!(
        matches!(events[..], [EventKind::Bumped { piece: 1, .. }]),
        "{events:?}"
    );
    let pos = p(207, 55);
    let bump = EventKind::Bumped {
        piece: 2,
        into: Bump::Wall(NOOK_DOOR),
        pos,
    };
    for start in [(320, 160), (200, 112)] {
        assert_eq!(tick(start, 100, false), (Some(pos), vec![bump.clone()]));
    }
}

/// A ordem que leva a peça 1 da [`nook_scene`] pela ponta do muro baixo até `(x, 55)`, rumo à porta do canto.
fn into_nook(x: i32) -> Intent {
    Intent::Order {
        piece: 1,
        order: Order::GoAlong {
            path: vec![p(290, 55), p(x, 55)],
            speed: 200,
            jump: false,
        },
    }
}

/// A porta do canto no Tick, trocada por uma secreta ou por uma janela (fatia c6): a secreta não revelada é muro
/// para o grupo e a janela barra sempre, então a peça 1 do jogador para encostada nela sem `esbarrou`. A secreta
/// revelada (aberta à vista de uma peça do grupo, fechada e já fora da vista) dá o `esbarrou` como a porta comum.
#[test]
fn the_tick_door_bump_skips_the_secret_and_the_window() {
    let secret = NOOK.replace(r#""secreta": false"#, r#""secreta": true"#);
    let window = NOOK.replace(r#""tipo": "porta""#, r#""tipo": "janela""#);
    for nook in [&secret, &window] {
        let (m, mut b) = nook_scene_in(nook, true);
        run(&mut b, &m, Role::Player(7), &into_nook(100));
        let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(p(230, 55)));
        assert_eq!(events.len(), 1, "{nook} {events:?}");
    }
    // revelada: aberta pelo Mestre à vista da peça 2 dentro do canto, fechada, e a 2 tirada
    let (m, mut b) = nook_scene_in(&secret, true);
    place(&mut b, &m, 2, piece(60, 40, Owner::Player(8)));
    for action in [DoorAction::Open, DoorAction::Close] {
        door(&mut b, &m, NOOK_DOOR, action);
    }
    master(&mut b, &m, &Intent::Remove { piece: 2 });
    assert!(
        !seen_now(&b, &m, Audience::Players)
            .doors
            .contains(&NOOK_DOOR)
    );
    run(&mut b, &m, Role::Player(7), &into_nook(100));
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let kinds: Vec<EventKind> = events[1..].iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![EventKind::Bumped {
            piece: 1,
            into: Bump::Wall(NOOK_DOOR),
            pos: p(230, 55)
        }]
    );
}

/// A folga do encosto na porta no Tick (fatia c6): a peça 1 do jogador que termina a 5 cm da porta do canto
/// fechada não ganha `esbarrou`; a que termina a 1 cm, sim (a menos de 2 cm, a folga do arredondamento).
#[test]
fn the_tick_door_bump_slack() {
    let (m, mut b) = nook_scene(true);
    run(&mut b, &m, Role::Player(7), &into_nook(235));
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(p(235, 55)));
    assert_eq!(events.len(), 1, "{events:?}");
    let (m, mut b) = nook_scene(true);
    run(&mut b, &m, Role::Player(7), &into_nook(231));
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let kinds: Vec<EventKind> = events[1..].iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![EventKind::Bumped {
            piece: 1,
            into: Bump::Wall(NOOK_DOOR),
            pos: p(231, 55)
        }]
    );
}

/// A ordem dos `esbarrou` do Tick (fatia c6): a porta comum (muro 1) fica atrás do muro alto em x = 435, que tapa
/// a vista do grupo. A peça 1 do jogador sobe rente à porta e para na 3 escondida, encostada nas duas: ganha o
/// `esbarrou` na 3 e o na porta. A 2 do jogador, longe, para na 4 escondida. A sequência é a da peça do jogador,
/// e, na mesma peça, a peça antes da porta.
#[test]
fn the_tick_bumps_in_order() {
    let m = map_with(&format!(
        r#"{WALLS}, {{"de": [435, 380], "ate": [435, 580], "espessura": 10, "tapa": true}}"#
    ));
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(400, 620, Owner::Player(7)));
    place(&mut b, &m, 2, piece(100, 800, Owner::Player(8)));
    for (id, x, y) in [(3, 470, 420), (4, 300, 800)] {
        master(
            &mut b,
            &m,
            &Intent::PlaceHidden {
                piece: id,
                body: piece(x, y, Owner::Master),
            },
        );
    }
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (2, 12, 5)],
        },
    );
    assert!(!seen_now(&b, &m, Audience::Players).doors.contains(&1));
    let go = |id: u32, path: Vec<Point>| Intent::Order {
        piece: id,
        order: Order::GoAlong {
            path,
            speed: 250,
            jump: false,
        },
    };
    run(
        &mut b,
        &m,
        Role::Player(7),
        &go(1, vec![p(470, 620), p(470, 380)]),
    );
    run(&mut b, &m, Role::Player(8), &go(2, vec![p(260, 800)]));
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let at = |id: u32| b.pieces().get(id).map_or_else(|| bad("peça"), |q| q.pos);
    let (at1, at2) = (at(1), at(2));
    // as peças param de 2 a 3 cm de encostar nas escondidas (a folga do Tick)
    let gap = |a: Point, b: Point| f64::from(a.x() - b.x()).hypot(f64::from(a.y() - b.y())) - 50.0;
    assert!((2.0..=3.0).contains(&gap(at1, p(470, 420))), "{at1:?}");
    assert!((2.0..=3.0).contains(&gap(at2, p(300, 800))), "{at2:?}");
    let kinds: Vec<EventKind> = events[1..].iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            EventKind::Bumped {
                piece: 1,
                into: Bump::Piece(3),
                pos: at1
            },
            EventKind::Bumped {
                piece: 1,
                into: Bump::Wall(1),
                pos: at1
            },
            EventKind::Bumped {
                piece: 2,
                into: Bump::Piece(4),
                pos: at2
            },
        ]
    );
}

/// O `esbarrou` do contato no fim, sem barrar no caminho: a peça 1 do jogador e a 3 escondida do Mestre vão ao
/// mesmo lugar e se encostam no assentamento do fim. A peça caída escondida no caminho da 2 não barra e não dá
/// esbarrou, mesmo com a 2 terminando sobre ela.
#[test]
fn the_bump_of_the_settling_and_the_fallen() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    place(&mut b, &m, 2, piece(300, 750, Owner::Player(7)));
    master(
        &mut b,
        &m,
        &Intent::PlaceHidden {
            piece: 3,
            body: piece(300, 250, Owner::Master),
        },
    );
    let mut lying = piece(400, 750, Owner::Master);
    lying.standing = false;
    master(
        &mut b,
        &m,
        &Intent::PlaceHidden {
            piece: 4,
            body: lying,
        },
    );
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6), (2, 12, 5), (3, 12, 4)],
        },
    );
    let go = |id: u32, x: i32, y: i32| Intent::Order {
        piece: id,
        order: Order::GoTo {
            dest: p(x, y),
            speed: 200,
            jump: false,
        },
    };
    run(&mut b, &m, Role::Player(7), &go(1, 300, 350));
    run(&mut b, &m, Role::Master, &go(3, 300, 350));
    run(&mut b, &m, Role::Player(7), &go(2, 400, 750));
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let at = b.pieces().get(1).map(|q| q.pos);
    let bumps: Vec<EventKind> = events[1..].iter().map(|e| e.kind.clone()).collect();
    assert_eq!(
        bumps,
        at.map(|pos| EventKind::Bumped {
            piece: 1,
            into: Bump::Piece(3),
            pos
        })
        .into_iter()
        .collect::<Vec<_>>(),
        "{events:?}"
    );
    assert_eq!(b.pieces().get(2).map(|q| q.pos), Some(p(400, 750)));
}

/// Uma peça de uma cena do encontro: o número, onde está, se é do Mestre, se é escondida, a FAH, e aonde vai, com o passo.
type Met = (u32, (i32, i32), bool, bool, u32, Option<((i32, i32), i32)>);

/// Onde cada peça terminou.
type Ends = Vec<(u32, Point)>;

/// Fecha o Tick de uma cena do encontro: onde cada peça terminou, e quem esbarrou em quem.
fn encounter(list: &[Met]) -> (Ends, Vec<(u32, u32)>) {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    for &(id, (x, y), master_owned, hidden, overhead_lift, _) in list {
        let owner = if master_owned {
            Owner::Master
        } else {
            Owner::Player(7)
        };
        let body = Piece {
            overhead_lift,
            ..piece(x, y, owner)
        };
        let intent = if hidden {
            Intent::PlaceHidden { piece: id, body }
        } else {
            Intent::Place { piece: id, body }
        };
        master(&mut b, &m, &intent);
    }
    let rolls = list.iter().map(|&(id, ..)| (id, 12, 5)).collect();
    master(&mut b, &m, &Intent::Initiative { rolls });
    for &(piece, _, _, _, _, to) in list {
        if let Some(((x, y), speed)) = to {
            let order = Order::GoTo {
                dest: p(x, y),
                speed,
                jump: false,
            };
            master(&mut b, &m, &Intent::Order { piece, order });
        }
    }
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    let ends: Ends = b.pieces().iter().map(|(&id, q)| (id, q.pos)).collect();
    let bumps = events[1..].iter().map(|e| match e.kind {
        EventKind::Bumped {
            piece,
            into: Bump::Piece(q),
            pos,
        } => {
            assert!(ends.contains(&(piece, pos)), "{events:?}");
            (piece, q)
        }
        _ => bad(&format!("{events:?}")),
    });
    let bumps = bumps.collect();
    (ends, bumps)
}

/// A peça 1 e a escondida 5, inimigas, chegam juntas ao mesmo lugar, longe de encostar no fim. A que perde o lugar é a de
/// menor FAH, e com FAH igual as duas recuam. O `esbarrou` sai quando a 1 perde ou recua, seja ela do jogador ou do
/// Mestre à vista; se quem perde é a 5, a 1 fica onde queria, e não sai.
#[test]
fn the_bump_of_who_loses_the_place() {
    for own in [false, true] {
        for (lift, bumps) in [(5, vec![(1, 5)]), (10, vec![(1, 5)]), (15, vec![])] {
            // a 9, do jogador, é quem vê a 1 quando ela é do Mestre
            let (ends, got) = encounter(&[
                (1, (300, 450), own, false, lift, Some(((300, 600), 150))),
                (5, (100, 600), true, true, 10, Some(((300, 600), 200))),
                (9, (300, 900), false, false, 10, None),
            ]);
            // aliadas não têm FAH: a de menor número fica com o lugar
            let bumps = if own { vec![] } else { bumps };
            assert_eq!(got, bumps, "{own} {lift} {ends:?}");
            assert_eq!(ends[0].1 == p(300, 600), bumps.is_empty(), "{ends:?}");
        }
    }
    // do Mestre à vista, e de número maior que o da escondida: perde o lugar para ela
    let (ends, got) = encounter(&[
        (1, (100, 600), true, true, 10, Some(((300, 600), 200))),
        (5, (300, 450), true, false, 10, Some(((300, 600), 150))),
        (9, (300, 900), false, false, 10, None),
    ]);
    assert_eq!(got, vec![(5, 1)], "{ends:?}");
    // do Mestre, do outro lado da parede, sem ser escondida: o grupo não vê nenhuma das duas
    let (ends, got) = encounter(&[
        (1, (100, 600), false, false, 10, None),
        (3, (700, 200), true, false, 10, Some(((860, 200), 200))),
        (5, (850, 200), true, false, 10, None),
    ]);
    assert_eq!(ends[1], (3, p(798, 200)));
    assert_eq!(got, vec![]);
}

/// A escondida que só ocupa o lugar: a 2 chega junto com a aliada 1, perde o lugar e iria para (300, 400), encostada
/// nela. A 5, parada ali perto e fora do caminho, a manda para outro lado. Sem a 5 não há `esbarrou`, e com a 5 à vista
/// também não.
#[test]
fn the_bump_of_the_taken_place() {
    let scene = |fifth: Option<bool>| {
        let mut list = vec![
            (1, (351, 200), false, false, 10, Some(((351, 400), 250))),
            (2, (151, 362), false, false, 10, Some(((351, 400), 250))),
        ];
        if let Some(hidden) = fifth {
            list.push((5, (300, 448), true, hidden, 10, None));
        }
        let (ends, bumps) = encounter(&list);
        (ends[1].1, bumps)
    };
    assert_eq!(scene(None), (p(300, 400), vec![]));
    let (end, bumps) = scene(Some(true));
    assert_ne!(end, p(300, 400));
    assert_eq!(bumps, vec![(2, 5)]);
    assert_eq!(scene(Some(false)), (end, vec![]));
    // duas no mesmo lugar: se o grupo vê uma delas, a outra não mudou nada
    for (seen, bumps) in [(false, vec![(2, 5), (2, 6)]), (true, vec![])] {
        let (ends, got) = encounter(&[
            (1, (351, 200), false, false, 10, Some(((351, 400), 250))),
            (2, (151, 362), false, false, 10, Some(((351, 400), 250))),
            (5, (318, 446), true, true, 10, None),
            (6, (267, 436), true, !seen, 10, None),
        ]);
        assert_ne!(ends[1].1, p(300, 400));
        assert_eq!(got, bumps, "{ends:?}");
    }
}

/// As que terminam coladas, a menos de 1 cm de encostar, sem uma barrar a outra: a peça 1 e a escondida 5 chegam juntas a
/// 0,6 cm uma da outra; e a 5, que perde o lugar para a 3, vai parar encostada na 1, que não tem ordem. No Tick seguinte a
/// 5 segura a 1 como colada, sem outro aviso: por isso ele sai agora.
#[test]
fn the_bump_of_who_ends_glued() {
    let (ends, bumps) = encounter(&[
        (1, (300, 450), false, false, 10, Some(((300, 550), 100))),
        (5, (200, 450), true, true, 10, Some(((250, 542), 105))),
    ]);
    assert_eq!(ends, vec![(1, p(300, 550)), (5, p(250, 542))]);
    assert_eq!(bumps, vec![(1, 5)]);
    let (ends, bumps) = encounter(&[
        (1, (300, 450), false, false, 10, None),
        (3, (351, 200), true, false, 10, Some(((351, 400), 250))),
        (5, (151, 362), true, true, 10, Some(((351, 400), 250))),
    ]);
    assert_eq!(ends[0], (1, p(300, 450)));
    assert_eq!(ends[2], (5, p(300, 400)));
    assert_eq!(bumps, vec![(1, 5)]);
}

/// A peça do Mestre à vista do grupo, com ordem, que para na porta fechada que o grupo não vê dá o `esbarrou` nela.
#[test]
fn the_master_piece_in_sight_bumps_the_unseen_door() {
    let (m, mut b) = nook_scene(true);
    place(&mut b, &m, 4, piece(400, 55, Owner::Master));
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(4, 12, 3)],
        },
    );
    let order = Order::GoTo {
        dest: p(100, 55),
        speed: 300,
        jump: false,
    };
    let seen = seen_now(&b, &m, Audience::Players);
    assert!(seen.pieces.contains(&4) && !seen.doors.contains(&NOOK_DOOR));
    for hidden in [false, true] {
        let mut b = b.clone();
        if hidden {
            master(
                &mut b,
                &m,
                &Intent::Hide {
                    piece: 4,
                    mark: false,
                },
            );
        }
        let order = order.clone();
        master(&mut b, &m, &Intent::Order { piece: 4, order });
        let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        let bump = EventKind::Bumped {
            piece: 4,
            into: Bump::Wall(NOOK_DOOR),
            pos: p(230, 55),
        };
        let want = if hidden { vec![] } else { vec![bump] };
        assert_eq!(kinds_of(&events)[1..], want, "{events:?}");
        // encostada na porta desde o começo, à vista, e a porta não: sem outro
        let seen = seen_now(&b, &m, Audience::Players);
        assert!(seen.pieces.contains(&4) != hidden && !seen.doors.contains(&NOOK_DOOR));
        let order = Order::GoTo {
            dest: p(100, 55),
            speed: 300,
            jump: false,
        };
        master(&mut b, &m, &Intent::Order { piece: 4, order });
        let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        assert_eq!(events.len(), 1, "{events:?}");
    }
}

/// A porta que o grupo não vê termina no eixo de outra, fechada e à vista. A peça 1 para do lado de cá da que vê, a menos
/// de 2 cm da ponta da outra: a que está à vista a separa dela como um muro, e não sai `esbarrou`.
#[test]
fn the_door_in_sight_hides_the_end_of_the_other() {
    let m = map_with(&format!(
        r#"{WALLS}, {{"de": [0, 100], "ate": [150, 100], "espessura": 10, "tapa": true}},
        {{"de": [150, 100], "ate": [300, 100], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"}},
        {{"de": [200, 0], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"}}"#
    ));
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(200, 300, Owner::Player(7)));
    master(
        &mut b,
        &m,
        &Intent::Initiative {
            rolls: vec![(1, 12, 6)],
        },
    );
    let doors = seen_now(&b, &m, Audience::Players).doors;
    assert!(doors.contains(&5) && !doors.contains(&6), "{doors:?}");
    let order = Order::GoTo {
        dest: p(200, 131),
        speed: 200,
        jump: false,
    };
    master(&mut b, &m, &Intent::Order { piece: 1, order });
    let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(p(200, 131)));
    assert_eq!(events.len(), 1, "{events:?}");
}

/// Quem é o esbarrado, em três cenas, cada uma com a peça 1 do jogador andando e peças escondidas do Mestre:
/// - a peça que para no alvo (`encontro` da 3, à vista) antes de chegar à escondida 4 que barraria o resto do
///   passo não esbarra nela;
/// - a escondida 5, perto do caminho mas fora dele, não é quem barra: é a 6, no caminho, mesmo com número maior;
/// - a peça cujo passo acaba a menos de 1 cm de encostar na escondida 4 esbarra nela e para a 2 cm ou mais.
#[test]
fn the_bump_names_the_right_piece() {
    let scene = |hidden: &[(u32, i32, i32)], target: Option<(i32, i32)>, order: Order| {
        let m = room();
        let mut b = Board::new(&m, Mode::Pgr);
        place(&mut b, &m, 1, piece(100, 450, Owner::Player(7)));
        if let Some((x, y)) = target {
            place(&mut b, &m, 3, piece(x, y, Owner::Master));
        }
        for &(id, x, y) in hidden {
            master(
                &mut b,
                &m,
                &Intent::PlaceHidden {
                    piece: id,
                    body: piece(x, y, Owner::Master),
                },
            );
        }
        master(
            &mut b,
            &m,
            &Intent::Initiative {
                rolls: vec![(1, 12, 6)],
            },
        );
        run(
            &mut b,
            &m,
            Role::Player(7),
            &Intent::Order { piece: 1, order },
        );
        let events = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        let into: Vec<Bump> = events
            .iter()
            .filter_map(|e| match &e.kind {
                EventKind::Bumped { into, .. } => Some(*into),
                _ => None,
            })
            .collect();
        (into, b.pieces().get(1).map(|q| q.pos))
    };
    let approach = Order::Approach {
        target: 3,
        speed: 200,
        jump: false,
    };
    let (into, at) = scene(&[(4, 215, 495)], Some((330, 450)), approach);
    assert!(into.is_empty(), "{into:?} {at:?}");
    assert!(at.is_some_and(|q| q.x() < 200), "{at:?}");
    let diagonal = Order::GoTo {
        dest: p(400, 750),
        speed: 200,
        jump: false,
    };
    let (into, at) = scene(&[(5, 213, 458), (6, 200, 550)], None, diagonal);
    assert_eq!(into, vec![Bump::Piece(6)], "{at:?}");
    let short = Order::GoTo {
        dest: p(300, 450),
        speed: 200,
        jump: false,
    };
    let (into, at) = scene(&[(4, 350, 450)], None, short);
    assert!(
        at.is_some_and(|q| (297..=298).contains(&q.x()) && q.y() == 450),
        "{at:?}"
    );
    assert_eq!(into, vec![Bump::Piece(4)]);
}

/// O `esbarrou` da peça barrada que o assentamento do fim tira do lugar: no mundo B, a peça 2 para na escondida 5
/// em (200, 560), em cima de onde a peça 1 termina, e o assentamento a recua pelo próprio caminho, para longe da
/// escondida. O esbarrou vem do `hits` do Tick, não do contato no fim.
#[test]
fn the_bump_survives_the_settling() {
    let (m, mut a, mut b) = two_worlds(&[(200, 560, true)], false, 0, false);
    for board in [&mut a, &mut b] {
        for (id, role, dest, speed) in [
            (1, Role::Player(7), p(201, 695), 214),
            (2, Role::Player(8), p(30, 30), 226),
        ] {
            let order = Order::GoTo {
                dest,
                speed,
                jump: false,
            };
            run(board, &m, role, &Intent::Order { piece: id, order });
        }
    }
    let ea = run(&mut a, &m, Role::Master, &Intent::CloseTick);
    let eb = run(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(ea.len(), 1, "{ea:?}");
    let at = b.pieces().get(2).map(|q| q.pos);
    assert_ne!(at, a.pieces().get(2).map(|q| q.pos));
    assert_eq!(
        eb.last().map(|e| e.kind.clone()),
        at.map(|pos| EventKind::Bumped {
            piece: 2,
            into: Bump::Piece(5),
            pos
        })
    );
    // longe da escondida no fim
    let far = at.is_some_and(|q| (q.x() - 200).pow(2) + (q.y() - 560).pow(2) > 51 * 51);
    assert!(far, "{at:?}");
}

// A rota em dois mundos roda mais casos que as outras provas: o corte da rota depende de raspões raros.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(384))]

    /// A rota do jogador em dois mundos (fatia c2): os mundos do alvo da ordem. Cada rota sorteada é recusada nos dois
    /// com a mesma recusa, ou aceita nos dois; no B, a aceita pode parar antes, com o esbarrou, numa peça que só o B
    /// tem.
    #[test]
    fn the_route_in_two_worlds(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        routes in prop::collection::vec(prop::collection::vec((30..480_i32, 30..970_i32), 1..4), 1..8),
        nook in 30..200_i32,
        shut in any::<bool>(),
    ) {
        let (m, a, b) = two_worlds(&extra, open, ally, shut);
        prop_assert_eq!(seen(&a, &m, Audience::Players), seen(&b, &m, Audience::Players));
        // além das sorteadas, uma que contorna o muro baixo e entra no canto, onde ficam as comuns do lado do grupo
        let around = vec![(400, 200), (400, 55), (nook, 55)];
        for points in routes.iter().chain([&around]) {
            let mut route = vec![p(150, 450)];
            route.extend(points.iter().map(|&(x, y)| p(x, y)));
            let intent = Intent::Move { piece: 20, route, expect: p(150, 450) };
            same_or_stops(&m, (&a, &b), &intent, &|q| matches!(q, Bump::Piece(q) if *q >= 5))?;
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A porta fechada fora da vista em dois mundos (fatia c3): o mundo A tem a porta do canto aberta, o B fechada,
    /// e a vista do grupo é a mesma nos dois (o grupo nunca viu a porta). Cada rota sorteada é recusada nos dois com
    /// a mesma recusa, ou aceita nos dois; no B, a aceita pode parar antes, com o esbarrou no muro da porta.
    #[test]
    fn the_door_out_of_sight_in_two_worlds(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        routes in prop::collection::vec(prop::collection::vec((30..480_i32, 30..970_i32), 1..4), 1..8),
        nook in 30..200_i32,
    ) {
        let (m, _, a) = two_worlds(&extra, open, ally, false);
        let (_, _, b) = two_worlds(&extra, open, ally, true);
        prop_assert_eq!(
            project(&a, &m, Audience::Players, None),
            project(&b, &m, Audience::Players, None)
        );
        let around = vec![(400, 200), (400, 55), (nook, 55)];
        for points in routes.iter().chain([&around]) {
            let mut route = vec![p(150, 450)];
            route.extend(points.iter().map(|&(x, y)| p(x, y)));
            let intent = Intent::Move { piece: 20, route, expect: p(150, 450) };
            same_or_stops(&m, (&a, &b), &intent, &|q| *q == Bump::Wall(NOOK_DOOR))?;
        }
    }
    /// A prévia do jogador contra o servidor (fatia c3): no mundo B dos testes de dois mundos, cada intenção sorteada
    /// do jogador (rota, ordem a um alvo, porta pelo número dos jogadores, com a peça 1 junto da porta comum) dá na
    /// prévia, pela vista do grupo e pelo mapa dos jogadores, a recusa do servidor; a que vale no servidor vale na
    /// prévia, com os mesmos eventos, salvo a rota cortada. As divergências aceitas: a rota que o servidor corta numa
    /// peça passa inteira na prévia (a cortada na porta do canto sai igual, no número dos jogadores); a porta que o grupo nunca viu a prévia toma como fechada, como o mapa a traz, então a rota
    /// que o servidor aceita com ela aberta a prévia corta onde o servidor cortaria com ela fechada; e o aliado
    /// escondido não é olho do grupo na prévia, então a porta que só ele vê não recusa a rota lá. O aliado à vista,
    /// mostrando as intenções ou não, vem marcado na vista e é olho.
    #[test]
    fn the_preview_matches_the_server(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        shut in any::<bool>(),
        routes in prop::collection::vec(prop::collection::vec((30..480_i32, 30..970_i32), 1..4), 1..6),
        orders in prop::collection::vec((1..18_u32, any::<bool>()), 1..6),
        doors in prop::collection::vec((0..7_usize, any::<bool>(), any::<bool>()), 1..6),
    ) {
        let (m, _, mut b) = two_worlds(&extra, open, ally, shut);
        // o mesmo mundo com a porta do canto fechada, como o mapa a traz: é o que a prévia supõe
        let (_, _, mut closed) = two_worlds(&extra, open, ally, true);
        // a peça 1 vai para perto da porta comum, ao alcance dela e fora da rota de baixo
        for board in [&mut b, &mut closed] {
            to(board, &m, 1, 440, 380);
        }
        let view = project(&b, &m, Audience::Players, None);
        // o aliado à vista vai marcado; o escondido não está na vista
        let marked = view.pieces.iter().find(|q| q.piece == 4).map(|q| (q.ally, q.own.is_some()));
        let expected = match ally {
            1 => Some((true, true)),
            3 => Some((true, false)),
            _ => None,
        };
        prop_assert_eq!(marked, expected);
        let players = b.doors().players_map(&m).0;
        // além das sorteadas, uma que contorna o muro baixo e cruza a porta do canto
        let around = vec![(400, 200), (400, 55), (100, 55)];
        let mut intents: Vec<Intent> = routes
            .iter()
            .chain([&around])
            .map(|points| {
                let mut route = vec![p(150, 450)];
                route.extend(points.iter().map(|&(x, y)| p(x, y)));
                Intent::Move { piece: 20, route, expect: p(150, 450) }
            })
            .collect();
        intents.extend(orders.iter().map(|&(target, follow)| Intent::Order {
            piece: 1,
            order: if follow {
                Order::Follow { target, speed: 100 }
            } else {
                Order::Approach { target, speed: 100, jump: false }
            },
        }));
        intents.extend(doors.iter().map(|&(wall, close, near)| Intent::Door {
            piece: Some(if near { 1 } else { 20 }),
            wall,
            action: if close { DoorAction::Close } else { DoorAction::Open },
        }));
        // a porta 1 fechada e à vista (a peça 1 está junto dela): a rota que a cruza é recusada nos dois, e aberta passa
        let through = [Intent::Move {
            piece: 20,
            route: vec![p(150, 450), p(150, 470), p(600, 470)],
            expect: p(150, 450),
        }];
        for intent in &through {
            let server = validate(&b, &m, Role::Player(7), intent);
            let ours = preview(&view, &players, Role::Player(7), intent);
            if open {
                prop_assert!(server.is_ok() && ours.is_ok(), "{:?} {:?}", server, ours);
            } else {
                prop_assert!(matches!(server, Err(Refusal::Blocked { .. })), "{:?}", server);
                prop_assert!(matches!(ours, Err(Refusal::Blocked { .. })), "{:?}", ours);
            }
        }
        for intent in &intents {
            let server = validate(&b, &m, Role::Player(7), intent)
                .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>());
            let ours = preview(&view, &players, Role::Player(7), intent);
            match (&server, &ours) {
                (Err(x), Err(y)) => prop_assert_eq!(x, y),
                (Ok(x), Ok(y)) => {
                    if matches!(x.last(), Some(EventKind::Bumped { into: Bump::Wall(NOOK_DOOR), .. })) {
                        // a porta do canto fechada também no servidor: o mesmo corte, cada um no seu número
                        prop_assert_eq!(&players_numbers(x), y, "{:?}", intent);
                    } else if x != y {
                        let cut = matches!(x.last(), Some(EventKind::Bumped { .. }));
                        let supposed = !shut && same_as_closed(&closed, &m, (Role::Player(7), intent), y);
                        prop_assert!(cut || supposed, "{:?} {:?} {:?}", intent, x, y);
                    }
                }
                _ => prop_assert!(false, "{:?} {:?} {:?}", intent, server, ours),
            }
        }
    }
}

// A prévia no relógio roda mais casos: o passo já pago fora de hora só aparece em sequências raras.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// A prévia do jogador contra o servidor no relógio (fatia c7): no mundo B dos testes de dois mundos, uma
    /// sequência sorteada de passos. As peças do grupo (a 1 e a 20, do jogador 7, e a 2, do 8) mandam as intenções do
    /// relógio (declarar um ataque, uma
    /// investida, uma recarga, a Corrida, o Salto ou a outra ação, com a régua sorteada; desistir; a ação fora de hora; andar fora
    /// de hora, ou sair da área) e a ordem; o Mestre fecha o Tick, atrasa pelo espelho, derruba pelo limiar e dá a
    /// queda, para a peça passar por todas as fases. A 20 entra na luta com atraso, de até 4 Ticks, e tenta agir
    /// antes; e os jogadores também pedem por peça que não é deles, a do outro e a 3, do Mestre. A prévia, pela vista
    /// do grupo e pelo mapa dos jogadores, dá a recusa do servidor ou os mesmos eventos, salvo a rota que o servidor corta e a
    /// que só a prévia corta, na porta que o grupo nunca viu ([`same_as_closed`]); e o que o servidor aceita entra no
    /// tabuleiro.
    #[test]
    fn the_preview_matches_the_server_on_the_clock(
        late in 0..=24_i32,
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        shut in any::<bool>(),
        steps in prop::collection::vec(
            (
                prop_oneof![3 => Just(0_u8), 2 => Just(1), 2 => Just(2), 2 => Just(3), 1 => Just(4), 5 => Just(5), 1 => Just(6), 1 => Just(7), 1 => Just(8)],
                (1..4_u32, 1..3_u32, 0..4_u32),
                0..6_u8,
                prop_oneof![
                    4 => Just((7, 1)), 4 => Just((8, 2)), 4 => Just((7, 20)),
                    1 => Just((7, 2)), 1 => Just((8, 1)), 1 => Just((8, 20)), 1 => Just((7, 3)), 1 => Just((8, 3))
                ],
                (30..480_i32, 30..970_i32),
            ),
            1..32,
        ),
    ) {
        let (m, _, mut b) = two_worlds(&extra, open, ally, shut);
        // a 20 entra 1 Tick depois a cada 6 pontos atrás da 30, do Mestre, longe do grupo
        place(&mut b, &m, 30, piece(950, 60, Owner::Master));
        master(&mut b, &m, &Intent::Initiative { rolls: vec![(20, 24 - late, 1), (30, 24, 1)] });
        let strike = |charge: bool, reload: bool| ActionKind::Strike {
            charge,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: reload,
            reload,
        };
        for &(kind, (w, g, r), ak, (player, id), (x, y)) in &steps {
            let role = Role::Player(player);
            let at = b.pieces().get(id).map_or_else(|| bad("peça"), |q| q.pos);
            let intent = match kind {
                0 => Intent::Declare {
                    piece: id,
                    action: Action {
                        timing: Timing::new(w, g, r).unwrap_or_else(|_| bad("régua")),
                        kind: match ak {
                            0 => strike(false, false),
                            1 => strike(true, false),
                            2 => strike(false, true),
                            3 => ActionKind::Run,
                            4 => ActionKind::Jump,
                            _ => ActionKind::Other,
                        },
                    },
                },
                1 => Intent::GiveUp { piece: id },
                2 => Intent::OffBeat { piece: id, ticks: w },
                3 => Intent::OffBeatMove { piece: id, route: vec![at, p(x, y)], expect: at, area: ak == 0 },
                4 => Intent::Order { piece: id, order: Order::GoTo { dest: p(x, y), speed: 100, jump: false } },
                // os passos do Mestre: valem ou não, e o que vale entra no tabuleiro
                kind => {
                    let intent = match kind {
                        5 => Intent::CloseTick,
                        6 => Intent::Delay { piece: id, ticks: w },
                        7 => Intent::Dropped { piece: id },
                        _ => Intent::Fall { piece: id, rest: r },
                    };
                    if let Ok(events) = validate(&b, &m, Role::Master, &intent) {
                        for e in &events {
                            prop_assert!(apply(&mut b, &m, e).is_ok());
                        }
                    }
                    continue;
                }
            };
            let view = project(&b, &m, Audience::Players, None);
            let players = b.doors().players_map(&m).0;
            let server = validate(&b, &m, role, &intent);
            let ours = preview(&view, &players, role, &intent);
            match (&server, &ours) {
                (Err(s), Err(o)) => prop_assert_eq!(s, o, "{:?}", intent),
                (Ok(s), Ok(o)) => {
                    let s: Vec<EventKind> = s.iter().map(|e| e.kind.clone()).collect();
                    if &s != o {
                        let cut = matches!(s.last(), Some(EventKind::Bumped { .. }));
                        // o mesmo mundo com a porta do canto fechada pelo Mestre: é o que a prévia supõe
                        let supposed = !cut && !shut && {
                            let mut closed = b.clone();
                            let close = Intent::Door { piece: None, wall: NOOK_DOOR, action: DoorAction::Close };
                            master(&mut closed, &m, &close);
                            same_as_closed(&closed, &m, (role, &intent), o)
                        };
                        prop_assert!(cut || supposed, "{:?} {:?} {:?}", intent, s, o);
                    }
                }
                _ => prop_assert!(false, "{:?} {:?} {:?}", intent, server, ours),
            }
            if let Ok(events) = server {
                for e in &events {
                    prop_assert!(apply(&mut b, &m, e).is_ok());
                }
            }
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// As portas a destacar, pela vista, são as que o servidor diz que o grupo vê, salvo as que só o aliado escondido
    /// vê. E são as mesmas nos dois mundos.
    #[test]
    fn the_doors_in_sight_are_the_ones_of_the_server(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        shut in any::<bool>(),
        at in prop::option::of((30..480_i32, 30..970_i32)),
    ) {
        let (m, mut a, mut b) = two_worlds(&extra, open, ally, shut);
        if let Some((x, y)) = at {
            let to = Intent::Reposition { piece: 1, to: p(x, y) };
            let (ea, eb) = (validate(&a, &m, Role::Master, &to), validate(&b, &m, Role::Master, &to));
            prop_assume!(ea.is_ok() && eb.is_ok());
            run(&mut a, &m, Role::Master, &to);
            run(&mut b, &m, Role::Master, &to);
        }
        let ours = |board: &Board| {
            let (players, origin) = board.doors().players_map(&m);
            doors_in_sight(&project(board, &m, Audience::Players, None), &players)
                .iter()
                .filter_map(|&w| origin.get(w).and_then(|o| o.first()).copied())
                .collect::<std::collections::BTreeSet<usize>>()
        };
        let doors: std::collections::BTreeSet<usize> = m
            .openings()
            .iter()
            .filter(|o| o.kind() == OpeningKind::Door)
            .map(|o| o.wall())
            .collect();
        let server = seen_now(&a, &m, Audience::Players).doors;
        let server: std::collections::BTreeSet<usize> = server.intersection(&doors).copied().collect();
        prop_assert_eq!(ours(&a), ours(&b));
        if ally == 2 {
            prop_assert!(ours(&a).is_subset(&server));
        } else {
            prop_assert_eq!(ours(&a), server);
        }
    }

    /// O alvo da ordem em dois mundos (fatia c1): o mundo B é o A com peças do Mestre a mais, escondidas do lado do
    /// grupo ou comuns do outro lado da parede, e a mesma vista do grupo; nos dois, a porta pode estar aberta e pode
    /// haver um aliado, escondido ou não. Cada ordem do jogador a um alvo sorteado dá o mesmo resultado nos dois: a
    /// mesma recusa, ou o mesmo evento.
    #[test]
    fn the_order_target_in_two_worlds(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        orders in prop::collection::vec((1..18_u32, any::<bool>(), any::<bool>()), 1..12),
        shut in any::<bool>(),
    ) {
        let (m, a, b) = two_worlds(&extra, open, ally, shut);
        prop_assert_eq!(seen(&a, &m, Audience::Players), seen(&b, &m, Audience::Players));
        for &(target, follow, second) in &orders {
            let (role, id) = if second { (Role::Player(8), 2) } else { (Role::Player(7), 1) };
            let order = if follow {
                Order::Follow { target, speed: 100 }
            } else {
                Order::Approach { target, speed: 100, jump: false }
            };
            let intent = Intent::Order { piece: id, order };
            let kinds = |board: &Board| {
                validate(board, &m, role, &intent)
                    .map(|events| events.into_iter().map(|e| e.kind).collect::<Vec<_>>())
            };
            prop_assert_eq!(kinds(&a), kinds(&b), "{:?}", intent);
        }
    }

    /// O fechamento do Tick em dois mundos (fatia c4): as peças 1 e 2 do jogador recebem ordens sorteadas (ir a um
    /// ponto, ir por um caminho, seguir ou ir de encontro a um alvo sorteado), a mesma nos dois mundos, e o Mestre
    /// fecha o Tick. A narração do grupo é a mesma (as recusas das peças do grupo inclusive), e o `esbarrou` não vai
    /// nela. A vista do grupo depois, sem as peças que só o B tem (que o grupo pode passar a ver), é a mesma, salvo a
    /// colisão aceita: aí o B tem o `esbarrou` numa peça que só ele tem.
    #[test]
    fn the_tick_in_two_worlds(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        shut in any::<bool>(),
        orders in prop::collection::vec((0..4_u8, 30..480_i32, 30..970_i32, prop_oneof![Just(3_u32), Just(4_u32), 1..18_u32], 50..400_i32), 1..3),
        step in 0..10_u8,
        (sx, sy) in (30..970_i32, 30..970_i32),
        others in prop::collection::vec((0..3_u8, 0..1_000_i32, 30..970_i32, prop_oneof![50..400_i32, 400..=REACH_MAX]), 12),
        apart in any::<bool>(),
        third in prop::option::of((30..480_i32, 30..970_i32, 50..400_i32)),
    ) {
        let (m, mut a, mut b) = two_worlds(&extra, open, ally, shut);
        // as peças que só o B tem também estão na luta, para o Mestre poder mandá-las andar
        if !extra.is_empty() {
            let rolls = (5..).zip(&extra).map(|(id, _)| (id, 12, 3)).collect();
            run(&mut b, &m, Role::Master, &Intent::Initiative { rolls });
        }
        for (k, &(kind, x, y, target, speed)) in orders.iter().enumerate() {
            let (role, id) = if k == 0 { (Role::Player(7), 1) } else { (Role::Player(8), 2) };
            let order = match kind {
                0 => Order::GoTo { dest: p(x, y), speed, jump: false },
                1 => Order::GoAlong { path: vec![p(x, y), p(400, 55)], speed, jump: false },
                2 => Order::Follow { target, speed },
                _ => Order::Approach { target, speed, jump: false },
            };
            let intent = Intent::Order { piece: id, order };
            let (ea, eb) = (validate(&a, &m, role, &intent), validate(&b, &m, role, &intent));
            prop_assert_eq!(ea.clone().map(|e| kinds_of(&e)), eb.clone().map(|e| kinds_of(&e)));
            if let (Ok(ea), Ok(eb)) = (ea, eb) {
                for e in &ea {
                    prop_assert!(apply(&mut a, &m, e).is_ok());
                }
                for e in &eb {
                    prop_assert!(apply(&mut b, &m, e).is_ok());
                }
            }
        }
        // a 3, do Mestre e à vista do grupo, também anda, igual nos dois
        if let Some((x, y, speed)) = third {
            let order = Order::GoTo { dest: p(x, y), speed, jump: false };
            let intent = Intent::Order { piece: 3, order };
            run(&mut a, &m, Role::Master, &intent);
            run(&mut b, &m, Role::Master, &intent);
        }
        // as peças a mais do B são as de número 5 em diante, até antes da 20 do jogador
        let only_b = |id: u32| (5..20).contains(&id);
        let strip = |v: &View| View {
            pieces: v.pieces.iter().filter(|q| !only_b(q.piece)).cloned().collect(),
            marks: v.marks.iter().filter(|k| !only_b(k.piece)).copied().collect(),
            ..v.clone()
        };
        let told = |board: &Board, v: &View, events: &[Event]| {
            centelha_grid::board::batch::narrate(Audience::Players, board, v, events)
        };
        let (p0a, p0b) = (view(&a, &m, None), view(&b, &m, None));
        prop_assert_eq!(&p0a, &p0b);
        // as peças que só o B tem também recebem ordens do Mestre: as escondidas do lado do grupo, que podem barrá-lo, e
        // as do outro lado da parede com a porta fechada, que não têm como. Metade das vezes só as de lá andam (`apart`), e
        // aí o grupo termina no mesmo lugar. O grupo não sabe de nenhuma
        for (k, &(x0, _, hidden)) in extra.iter().enumerate() {
            let id = 5 + u32::try_from(k).unwrap_or(0);
            let (kind, x, y, speed) = others[k];
            if kind == 0 || (hidden && apart) || !(hidden || (x0 > 500 && !open)) {
                continue;
            }
            let x = if hidden { 30 + x % 440 } else { 530 + x % 440 };
            let order = Order::GoTo { dest: p(x, y), speed, jump: false };
            run(&mut b, &m, Role::Master, &Intent::Order { piece: id, order });
        }
        prop_assert_eq!(&view(&b, &m, None), &p0b);
        // o passo do Mestre entre as ordens e o fechamento, que pode tirar um alvo da vista (a R1)
        let step = match step {
            1 => Some(Intent::Hide { piece: 3, mark: false }),
            2 => Some(Intent::Hide { piece: 3, mark: true }),
            3 => Some(Intent::Door { piece: None, wall: 1, action: DoorAction::Close }),
            4 => Some(Intent::Reposition { piece: 3, to: p(sx, sy) }),
            5 => Some(Intent::Unally { piece: 4 }),
            6 => Some(Intent::Remove { piece: 3 }),
            7 => Some(Intent::Remove { piece: 4 }),
            8 => Some(Intent::Hide { piece: 4, mark: true }),
            _ => None,
        };
        let (pa, pb) = match step {
            Some(intent) => {
                let (sa, sb) = (validate(&a, &m, Role::Master, &intent), validate(&b, &m, Role::Master, &intent));
                match (sa, sb) {
                    (Ok(sa), Ok(sb)) => {
                        prop_assert_eq!(kinds_of(&sa), kinds_of(&sb), "{:?}", intent);
                        for e in &sa {
                            prop_assert!(apply(&mut a, &m, e).is_ok());
                        }
                        for e in &sb {
                            prop_assert!(apply(&mut b, &m, e).is_ok());
                        }
                        let (pa, pb) = (view(&a, &m, Some(&p0a)), view(&b, &m, Some(&p0b)));
                        prop_assert_eq!(told(&a, &pa, &sa), told(&b, &pb, &sb), "{:?}", intent);
                        prop_assert_eq!(&strip(&pb), &pa, "{:?}", intent);
                        (pa, pb)
                    }
                    // o lugar novo que só no B bate numa peça a mais: o Mestre vê a diferença, o grupo não
                    (Ok(_), Err(_)) if matches!(intent, Intent::Reposition { .. }) => (p0a, p0b),
                    (sa, sb) => {
                        prop_assert_eq!(sa.map(|e| kinds_of(&e)), sb.map(|e| kinds_of(&e)), "{:?}", intent);
                        (p0a, p0b)
                    }
                }
            }
            None => (p0a, p0b),
        };
        let movers: std::collections::BTreeSet<u32> = b.orders().iter().map(|(&id, _)| id).collect();
        let before = b.pieces().clone();
        let ea = run(&mut a, &m, Role::Master, &Intent::CloseTick);
        let eb = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        let (va, vb) = (view(&a, &m, Some(&pa)), view(&b, &m, Some(&pb)));
        prop_assert_eq!(told(&a, &va, &ea), told(&b, &vb, &eb));
        prop_assert!(
            ea.iter().all(|e| !matches!(e.kind, EventKind::Bumped { into: Bump::Piece(q), .. } if only_b(q))),
            "{:?}", ea
        );
        let bumped: std::collections::BTreeSet<u32> = eb
            .iter()
            .filter_map(|e| match &e.kind {
                EventKind::Bumped { piece, into: Bump::Piece(q), .. } if only_b(*q) => Some(*piece),
                _ => None,
            })
            .collect();
        // o B sem as peças a mais: a vista dele é a do B sem elas, e do A ele só difere no lugar das peças
        let mut lean = b.clone();
        let extra_ids: Vec<u32> = b.pieces().iter().map(|(&id, _)| id).filter(|&id| only_b(id)).collect();
        for id in extra_ids {
            run(&mut lean, &m, Role::Master, &Intent::Remove { piece: id });
        }
        let vlean = view(&lean, &m, Some(&pb));
        prop_assert_eq!(&strip(&vb), &vlean);
        let mut moved = std::collections::BTreeSet::new();
        for (&id, qa) in a.pieces().iter() {
            let ql = lean.pieces().get(id).copied();
            prop_assert!(ql.is_some(), "{}", id);
            if let Some(ql) = ql {
                prop_assert_eq!(Piece { pos: qa.pos, ..ql }, *qa, "{}", id);
                if ql.pos != qa.pos {
                    moved.insert(id);
                }
            }
        }
        prop_assert_eq!(a.pieces().len(), lean.pieces().len());
        prop_assert_eq!(a.doors(), lean.doors());
        prop_assert_eq!(a.hidden(), lean.hidden());
        prop_assert_eq!(a.allies(), lean.allies());
        // a ordem que fica sai do lugar das peças: iguais eles, iguais elas
        if moved.is_empty() {
            prop_assert_eq!(a.orders(), lean.orders());
        }
        // o lugar só muda nas peças que andavam, e nos dois mundos cada uma termina a até o próprio passo de onde estava,
        // e mais o que o assentamento a afasta
        prop_assert!(moved.is_subset(&movers), "{:?} {:?}", moved, movers);
        let place = |board: &Board, id: u32| board.pieces().get(id).map(|q| q.pos);
        let apart_by = |p: Point, q: Point| {
            let (dx, dy) = (i64::from(p.x() - q.x()), i64::from(p.y() - q.y()));
            dx * dx + dy * dy
        };
        for &id in &moved {
            let speed = match (id, third) {
                (3, Some((_, _, speed))) => speed,
                _ => orders[usize::from(id == 2)].4,
            };
            let most = i64::from(speed) + 104;
            for end in [place(&a, id), place(&b, id)].into_iter().flatten() {
                let start = before.get(id).map_or(end, |q| q.pos);
                prop_assert!(apart_by(start, end) <= most * most, "{}: {:?} a {:?}", id, start, end);
            }
        }
        // e só com um esbarrou numa peça a mais, no mesmo Tick. A 3 que saiu da vista e anda é, ela também, uma que o
        // grupo não vê: se uma a mais a segura longe do grupo, não há encontro a avisar
        let same = moved.is_empty();
        // nem na que já começou colada: o Mestre pôs a 3 junto da escondida. Nem em quem ia de encontro à 3 ou a seguia,
        // se a 3 terminou noutro lugar: o alvo parado para a peça noutro ponto
        let radii = |x: &Piece, y: &Piece| i64::from(x.radius + y.radius + 1);
        let stuck = |id: u32| {
            let glued = |q: &Piece| before.iter().any(|(&o, e)| only_b(o) && apart_by(e.pos, q.pos) < radii(e, q).pow(2));
            before.get(id).is_some_and(glued)
        };
        let after_3 = |id: u32| {
            let order = orders.get(usize::from(id == 2)).filter(|_| id != 3);
            order.is_some_and(|o| o.0 >= 2 && o.3 == 3)
        };
        let held = moved.contains(&3);
        moved.retain(|&id| !stuck(id) && !(stuck(3) && held && after_3(id)));
        let roams = b.pieces().contains(3) && movers.contains(&3) && !pb.pieces.iter().any(|q| q.piece == 3);
        prop_assert!(moved.is_empty() || !bumped.is_empty() || roams, "{:?} {:?} {:?}", moved, ea, eb);
        if same {
            prop_assert_eq!(&vlean, &va);
        }
        // as ordens seguem nos Ticks seguintes: enquanto o resto da vista for igual, elas e a narração também são
        let erase = |v: &View| {
            let mut v = strip(v);
            for own in v.pieces.iter_mut().filter_map(|q| q.own.as_mut()) {
                own.order = None;
            }
            v
        };
        let (mut va, mut vb) = (va, vb);
        for _ in 0..4 {
            if erase(&va) != erase(&vb) {
                break;
            }
            prop_assert_eq!(&strip(&va), &strip(&vb));
            let ea = run(&mut a, &m, Role::Master, &Intent::CloseTick);
            let eb = run(&mut b, &m, Role::Master, &Intent::CloseTick);
            let (na, nb) = (view(&a, &m, Some(&va)), view(&b, &m, Some(&vb)));
            if erase(&na) == erase(&nb) {
                prop_assert_eq!(told(&a, &na, &ea), told(&b, &nb, &eb));
            }
            (va, vb) = (na, nb);
        }
    }

    /// A porta fechada no Tick em dois mundos (fatia c6): o mundo A tem a porta do canto aberta, o B fechada, e o
    /// grupo nunca a viu. As peças 1 e 2 do jogador recebem ordens sorteadas (ir a um ponto, ou pelo caminho que
    /// contorna o muro baixo e entra no canto pela porta), as mesmas nos dois, e o Mestre fecha o Tick. A narração
    /// do grupo é a mesma, o A nunca tem `esbarrou` na porta do canto, e o B só difere do A no lugar das peças com
    /// um `esbarrou` nela. Sem esse esbarrou, os eventos dos dois são os mesmos.
    #[test]
    fn the_tick_door_in_two_worlds(
        open in any::<bool>(),
        ally in 0..4_u8,
        orders in prop::collection::vec((0..4_u8, 30..480_i32, 30..970_i32, 150..400_i32), 1..3),
        nook in 30..200_i32,
        start in prop_oneof![1 => Just(None), 3 => Just(Some((250, 170))), 1 => Just(Some((330, 230)))],
    ) {
        let (m, _, mut a) = two_worlds(&[], open, ally, false);
        let (_, _, mut b) = two_worlds(&[], open, ally, true);
        // a 3 do Mestre sai da frente do canto (em (300, 150) ela fecha a passagem pela ponta do muro baixo), e a
        // peça 1 pode começar perto do canto, ao sul do muro baixo
        to(&mut a, &m, 3, 420, 250);
        to(&mut b, &m, 3, 420, 250);
        if let Some((x, y)) = start {
            to(&mut a, &m, 1, x, y);
            to(&mut b, &m, 1, x, y);
        }
        let (p0a, p0b) = (view(&a, &m, None), view(&b, &m, None));
        prop_assume!(!seen_now(&b, &m, Audience::Players).doors.contains(&NOOK_DOOR));
        prop_assert_eq!(&p0a, &p0b);
        for (k, &(kind, x, y, speed)) in orders.iter().enumerate() {
            let (role, id) = if k == 0 { (Role::Player(7), 1) } else { (Role::Player(8), 2) };
            let order = match kind {
                0 => Order::GoTo { dest: p(x, y), speed, jump: false },
                1 => Order::GoAlong { path: vec![p(x, y), p(400, 55), p(nook, 55)], speed, jump: false },
                _ => Order::GoAlong { path: vec![p(310, 120), p(290, 55), p(nook, 55)], speed, jump: false },
            };
            let intent = Intent::Order { piece: id, order };
            let (ea, eb) = (validate(&a, &m, role, &intent), validate(&b, &m, role, &intent));
            prop_assert_eq!(ea.clone().map(|e| kinds_of(&e)), eb.clone().map(|e| kinds_of(&e)));
            if let (Ok(ea), Ok(eb)) = (ea, eb) {
                for e in &ea {
                    prop_assert!(apply(&mut a, &m, e).is_ok());
                }
                for e in &eb {
                    prop_assert!(apply(&mut b, &m, e).is_ok());
                }
            }
        }
        let movers: std::collections::BTreeSet<u32> = b.orders().iter().map(|(&id, _)| id).collect();
        let ea = run(&mut a, &m, Role::Master, &Intent::CloseTick);
        let eb = run(&mut b, &m, Role::Master, &Intent::CloseTick);
        let told = |board: &Board, v: &View, events: &[Event]| {
            centelha_grid::board::batch::narrate(Audience::Players, board, v, events)
        };
        let (va, vb) = (view(&a, &m, Some(&p0a)), view(&b, &m, Some(&p0b)));
        let nook_bump = |e: &Event| matches!(e.kind, EventKind::Bumped { into: Bump::Wall(NOOK_DOOR), .. });
        prop_assert!(!ea.iter().any(nook_bump), "{:?}", ea);
        let bumped: std::collections::BTreeSet<u32> = eb
            .iter()
            .filter(|e| nook_bump(e))
            .filter_map(|e| match e.kind {
                EventKind::Bumped { piece, .. } => Some(piece),
                _ => None,
            })
            .collect();
        prop_assert!(bumped.is_subset(&movers), "{:?} {:?}", bumped, movers);
        let mut moved = std::collections::BTreeSet::new();
        for (&id, qa) in a.pieces().iter() {
            let qb = b.pieces().get(id).copied();
            prop_assert!(qb.is_some(), "{}", id);
            if qb.is_some_and(|qb| qb.pos != qa.pos) {
                moved.insert(id);
            }
        }
        if moved.is_empty() {
            let rest: Vec<Event> = eb.iter().filter(|e| !nook_bump(e)).cloned().collect();
            prop_assert_eq!(kinds_of(&ea), kinds_of(&rest));
            prop_assert_eq!(told(&a, &va, &ea), told(&b, &vb, &eb));
        } else {
            // o lugar só muda com o esbarrou na porta, e só nas peças que andavam
            prop_assert!(!bumped.is_empty(), "{:?} {:?} {:?}", moved, ea, eb);
            prop_assert!(moved.is_subset(&movers), "{:?} {:?}", moved, movers);
        }
    }

    /// A chamada inteira da intenção do jogador em dois mundos (fatia c5): cada intenção sorteada, nos números da
    /// audiência (a rota da 20, a ordem da 1 a um alvo sorteado ou a um número qualquer, a porta, virar uma peça
    /// sorteada, a intenção do Mestre, andar a peça de outro), passa pelo `wire::player_intent` nos dois mundos.
    /// O que vai ao jogador (o `jogador` da resposta) é o mesmo byte a byte, e a frase da recusa não traz o número
    /// de peça nenhuma, nem o do motor nem o da audiência. Os eventos para o servidor são os do `validate` com a
    /// intenção levada aos números do motor; a vista e a narração do grupo depois são as mesmas, salvo a rota
    /// cortada numa peça que só o B tem (com o `esbarrou` nela).
    #[test]
    fn the_player_intent_in_two_worlds(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        shut in any::<bool>(),
        intents in prop::collection::vec((0..7_u8, 30..480_i32, 30..970_i32, 1..20_u32, any::<u32>()), 1..6),
        near in any::<bool>(),
    ) {
        let (m, mut a, mut b) = two_worlds(&extra, open, ally, shut);
        // a peça 1 junto da porta comum, ao alcance dela, nos dois mundos
        if near {
            to(&mut a, &m, 1, 440, 380);
            to(&mut b, &m, 1, 440, 380);
        }
        // junto da porta, a 1 pode ver uma peça que só o B tem: aí os mundos já não são os mesmos para o grupo
        prop_assume!(seen(&a, &m, Audience::Players) == seen(&b, &m, Audience::Players));
        let map_json = m.to_json();
        let key = Key::from_hex(KEY).unwrap_or_else(|| bad("chave"));
        let au = |id: u32| to_audience(&key, Audience::Players, id);
        let only_b = |id: u32| (5..20).contains(&id);
        let strip = |v: &View| View {
            pieces: v.pieces.iter().filter(|q| !only_b(q.piece)).cloned().collect(),
            marks: v.marks.iter().filter(|k| !only_b(k.piece)).copied().collect(),
            ..v.clone()
        };
        let told = |board: &Board, v: &View, events: &[Event]| {
            centelha_grid::board::batch::narrate(Audience::Players, board, v, events)
        };
        // os únicos números que uma frase de recusa traz (as pernas, o salto e o teto da rota): qualquer outro
        // falha, o de uma peça inclusive
        const ALLOWED: [&str; 4] = ["1", "2", "6", "256"];
        let (mut pa, mut pb) = (view(&a, &m, None), view(&b, &m, None));
        for &(kind, x, y, t, raw) in &intents {
            // a intenção nos números dados: os da audiência para a chamada, e os do motor (com o `to_engine` do número
            // sorteado) para a conta de referência, sem passar pelo `renumber_intent`, que é o que se prova
            let build = |num: &dyn Fn(u32) -> u32, target: u32| match kind {
                0 => Intent::Move { piece: num(20), route: vec![p(150, 450), p(x, y)], expect: p(150, 450) },
                1 => Intent::Order { piece: num(1), order: Order::Follow { target: num(t), speed: 100 } },
                2 => Intent::Order { piece: num(1), order: Order::Approach { target, speed: 100, jump: false } },
                3 => Intent::Door {
                    piece: Some(num(if t % 2 == 0 { 1 } else { 20 })),
                    wall: if t % 3 == 0 { usize::try_from(t % 7).unwrap_or(0) } else { 1 },
                    action: if x % 2 == 0 { DoorAction::Close } else { DoorAction::Open },
                },
                4 => Intent::Face {
                    piece: num(t),
                    facing: Dir::new(x - 250, y - 500).or_else(|_| Dir::new(1, 0)).unwrap_or_else(|_| bad("direção")),
                },
                5 => Intent::Hide { piece: num(3), mark: false },
                _ => Intent::Move { piece: num(t), route: vec![p(300, 150), p(x, y)], expect: p(300, 150) },
            };
            let intent = build(&au, raw);
            let in_engine = build(&|id| id, centelha_grid::board::number::to_engine(&key, Audience::Players, raw));
            let text = wire::intent_to_json(&intent).unwrap_or_else(|e| bad(&format!("{e}")));
            let call = |board: &Board| {
                let bytes = board.encode().unwrap_or_else(|e| bad(&format!("{e}")));
                let reply = wire::player_intent(&bytes, &map_json, "jogador:7", &text, KEY);
                serde_json::from_str::<serde_json::Value>(&reply).unwrap_or_else(|e| bad(&format!("{e}")))
            };
            let (ra, rb) = (call(&a), call(&b));
            prop_assert_eq!(&ra["jogador"], &rb["jogador"], "{:?}", intent);
            let to_player = ra["jogador"].as_object().cloned().unwrap_or_default();
            let keys: Vec<&str> = to_player.keys().map(String::as_str).collect();
            prop_assert!(keys == ["ok"] || keys == ["recusa", "frase"], "{:?}", keys);
            let phrase = to_player.get("frase").and_then(|f| f.as_str()).unwrap_or("");
            for run in phrase.split(|c: char| !c.is_ascii_digit()).filter(|r| !r.is_empty()) {
                prop_assert!(ALLOWED.contains(&run), "{} {:?}", phrase, intent);
            }
            // os eventos do servidor são os do `validate` com a intenção nos números do motor
            let engine = |board: &Board| {
                validate(board, &m, Role::Player(7), &in_engine)
            };
            let (ea, eb) = (engine(&a), engine(&b));
            for (r, e) in [(&ra, &ea), (&rb, &eb)] {
                match e {
                    Ok(events) => {
                        let got: Vec<String> = r["eventos"].as_array().cloned().unwrap_or_default()
                            .iter().map(serde_json::Value::to_string).collect();
                        let want: Vec<String> = events.iter()
                            .map(|ev| wire::event_to_json(ev).unwrap_or_else(|e| bad(&format!("{e}"))))
                            .collect();
                        prop_assert_eq!(got, want);
                    }
                    Err(why) => {
                        let code = wire::refusal_code(why);
                        prop_assert_eq!(r["recusa"].as_str(), Some(code.as_str()));
                    }
                }
            }
            if let (Ok(ea), Ok(eb)) = (ea, eb) {
                for e in &ea {
                    prop_assert!(apply(&mut a, &m, e).is_ok());
                }
                for e in &eb {
                    prop_assert!(apply(&mut b, &m, e).is_ok());
                }
                let (va, vb) = (view(&a, &m, Some(&pa)), view(&b, &m, Some(&pb)));
                let cut = eb.iter().any(|e| matches!(e.kind, EventKind::Bumped { into: Bump::Piece(q), .. } if only_b(q)));
                if !cut {
                    prop_assert_eq!(told(&a, &va, &ea), told(&b, &vb, &eb));
                    prop_assert_eq!(&strip(&vb), &va);
                }
                // a rota cortada (o B seguiu outro caminho) ou a peça do grupo que passou a ver uma peça que só o B
                // tem: dali em diante os mundos já não são os mesmos para o grupo, e a prova para
                if cut || vb.pieces.iter().any(|q| only_b(q.piece)) {
                    return Ok(());
                }
                pa = va;
                pb = vb;
            }
        }
    }

    /// O pedido "Outra coisa…" em dois mundos: a resposta inteira é a mesma, também a do servidor, com peça escondida no
    /// ponto ou não. E a ação que o Mestre aceita (`ActionKind::Other`) deixa a vista do grupo igual nos dois.
    #[test]
    fn the_request_in_two_worlds(
        extra in prop::sample::subsequence(EXTRA.to_vec(), 0..=EXTRA.len()),
        open in any::<bool>(),
        ally in 0..4_u8,
        shut in any::<bool>(),
        (id, raw) in (1..21_u32, prop::option::of(any::<u32>())),
        (x, y) in (-50..1_100_i32, -50..1_100_i32),
        ruler in (1..4_u32, 0..4_u32),
        ticks in 0..6_u8,
    ) {
        let (m, mut a, mut b) = two_worlds(&extra, open, ally, shut);
        let key = Key::from_hex(KEY).unwrap_or_else(|| bad("chave"));
        let number = raw.unwrap_or_else(|| to_audience(&key, Audience::Players, id));
        // também o ponto exato de cada peça que só o B tem
        let on = usize::try_from(id).ok().and_then(|k| extra.get(k)).map_or((x, y), |e| (e.0, e.1));
        for (x, y) in [(x, y), on] {
            let text = format!(r#"{{"v":1,"tipo":"pedido","peca":{number},"ponto":[{x},{y}]}}"#);
            let call = |board: &Board| {
                let bytes = board.encode().unwrap_or_else(|e| bad(&format!("{e}")));
                wire::player_request(&bytes, &m.to_json(), "jogador:7", &text, KEY)
            };
            let reply = call(&a);
            prop_assert_eq!(&reply, &call(&b));
            let engine = centelha_grid::board::number::to_engine(&key, Audience::Players, number);
            let inside = (0..=m.width()).contains(&x) && (0..=m.height()).contains(&y);
            let want = match (engine, inside) {
                (1 | 20, true) => format!(r#"{{"peca":{engine},"ponto":[{x},{y}],"jogador":{{"ok":true}}}}"#),
                (1 | 20, false) => r#"{"recusa":"fora_do_mapa","frase":"o ponto está fora do mapa","jogador":{"recusa":"fora_do_mapa","frase":"o ponto está fora do mapa"}}"#.to_owned(),
                _ => r#"{"recusa":"nao_e_sua","frase":"esta peça não é sua","jogador":{"recusa":"nao_e_sua","frase":"esta peça não é sua"}}"#.to_owned(),
            };
            prop_assert_eq!(reply, want);
        }
        let timing = Timing::new(ruler.0, 1, ruler.1).unwrap_or_else(|_| bad("régua"));
        let action = Action { timing, kind: ActionKind::Other };
        for board in [&mut a, &mut b] {
            master(board, &m, &Intent::Declare { piece: 1, action });
            let bytes = board.encode().unwrap_or_else(|e| bad(&format!("{e}")));
            prop_assert_eq!(Board::decode(&bytes).as_ref(), Ok(&*board));
            for _ in 0..ticks {
                master(board, &m, &Intent::CloseTick);
            }
        }
        let (va, vb) = (seen(&a, &m, Audience::Players), seen(&b, &m, Audience::Players));
        prop_assert_eq!(va, vb);
    }

    /// O vazamento: o Mestre anda cada peça fora da vista para outro lugar fora da vista, troca as chaves, o
    /// alcance e os passos das peças vistas, e abre a secreta longe da vista. A vista dos jogadores não muda um
    /// byte, nem o hash.
    #[test]
    fn the_hidden_does_not_leak(
        pieces in prop::collection::vec(arb_piece(), 1..10),
        moves in prop::collection::vec((30..970_i32, 30..970_i32), 10),
        open in any::<bool>(),
    ) {
        let (m, b) = scene(&pieces, open);
        let before = view(&b, &m, None);
        let v = view(&b, &m, Some(&before));
        let seen = ids(&v);
        let mut hidden = b.clone();
        for ((&id, _), &(x, y)) in b.pieces().iter().zip(&moves) {
            if seen.contains(&id) {
                continue;
            }
            let intent = Intent::Reposition { piece: id, to: p(x, y) };
            let mut trial = hidden.clone();
            if let Ok(events) = validate(&trial, &m, Role::Master, &intent) {
                for e in &events {
                    apply(&mut trial, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
                }
                // só vale o lugar novo que também fica fora da vista
                if !ids(&view(&trial, &m, Some(&before))).contains(&id) {
                    hidden = trial;
                }
            }
        }
        // a secreta aberta longe da vista: segue escondida, e o mapa dos jogadores não muda
        let secret = Intent::Door { piece: None, wall: 2, action: DoorAction::Open };
        if let Ok(events) = validate(&hidden, &m, Role::Master, &secret) {
            let mut trial = hidden.clone();
            for e in &events {
                apply(&mut trial, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
            }
            if trial.doors().get(2).is_some_and(|d| !d.revealed) {
                hidden = trial;
            }
        }
        // o que não vai na vista, nas peças vistas de fora do grupo: as chaves, o alcance, os passos e a FAH
        let mut parts = hidden.pieces().clone();
        for &id in &seen {
            if let Some(q) = parts.get(id).copied().filter(|q| q.owner == Owner::Master) {
                let mut q = q;
                q.key = None;
                q.reach += 7;
                q.pace.run_cm += 11;
                q.overhead_lift += 3;
                parts.insert(id, q);
            }
        }
        let hidden = Board::from_parts(
            hidden.map(),
            hidden.seq(),
            hidden.clock().clone(),
            hidden.doors().clone(),
            parts,
        )
        .unwrap_or_else(|e| bad(&format!("{e}")));
        let after = view(&hidden, &m, Some(&before));
        prop_assert_eq!(view_to_json(&after).ok(), view_to_json(&v).ok());
        prop_assert_eq!(after.hash(), v.hash());
    }

    /// A vista não leva da peça de fora do grupo nada além do corpo, o JSON lido e escrito dá o mesmo texto, e a
    /// marca nunca é de peça que está na vista.
    #[test]
    fn the_view_shape(
        pieces in prop::collection::vec(arb_piece(), 1..10),
        moves in prop::collection::vec((30..970_i32, 30..970_i32), 10),
        open in any::<bool>(),
    ) {
        let (m, mut b) = scene(&pieces, open);
        let first = view(&b, &m, None);
        let ids_now: Vec<u32> = b.pieces().iter().map(|(&id, _)| id).collect();
        for (&id, &(x, y)) in ids_now.iter().zip(&moves) {
            let intent = Intent::Reposition { piece: id, to: p(x, y) };
            if let Ok(events) = validate(&b, &m, Role::Master, &intent) {
                for e in &events {
                    apply(&mut b, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
                }
            }
        }
        let v = view(&b, &m, Some(&first));
        for q in &v.pieces {
            let owner = b.pieces().get(q.piece).map(|x| x.owner);
            prop_assert_eq!(q.own.is_some(), matches!(owner, Some(Owner::Player(_))));
        }
        prop_assert!(v.marks.iter().all(|k| !ids(&v).contains(&k.piece)));
        let text = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
        let back = view_from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")));
        prop_assert_eq!(view_to_json(&back).ok(), Some(text));
        prop_assert_eq!(back, v);
    }
}

/// Nenhuma recusa carrega número de peça (fatia c5): cada variante da `Refusal` e das recusas de dentro dela, com o
/// que carrega. Uma variante nova não compila aqui até alguém dizer o que ela carrega; a que carregar número de
/// peça não pode ir à frase. A frase de cada uma é a do `Display`, sem o número do trecho da rota.
#[test]
fn no_refusal_carries_a_piece_number() {
    use centelha_grid::clock::ClockRefusal;
    fn clock(r: ClockRefusal) -> &'static str {
        match r {
            ClockRefusal::Busy(_)
            | ClockRefusal::NoOffBeatNow(_)
            | ClockRefusal::NotDelayable(_)
            | ClockRefusal::PastTheWindup(_)
            | ClockRefusal::NotInBlow(_) => "a fase",
            ClockRefusal::UnknownPiece
            | ClockRefusal::AttackAfterGiveUp
            | ClockRefusal::WindupDoesNotReact
            | ClockRefusal::BeforeFirstAction
            | ClockRefusal::OneOffBeatPerAction
            | ClockRefusal::NoAction
            | ClockRefusal::NotEntered
            | ClockRefusal::BetweenBlows
            | ClockRefusal::JumpCannotStop
            | ClockRefusal::OnlyInPgr
            | ClockRefusal::NoTicks
            | ClockRefusal::TooLong
            | ClockRefusal::ChargeNeedsMelee
            | ClockRefusal::DoorByOrder
            | ClockRefusal::OneActionTick => "nada",
        }
    }
    fn door(r: DoorRefusal) -> &'static str {
        match r {
            DoorRefusal::NotAnOpening
            | DoorRefusal::MasterOpens
            | DoorRefusal::AlreadyOpen
            | DoorRefusal::AlreadyClosed
            | DoorRefusal::MasterReveals
            | DoorRefusal::NotSecret
            | DoorRefusal::AlreadyRevealed => "nada",
        }
    }
    fn moving(r: MoveRefusal) -> &'static str {
        match r {
            MoveRefusal::Blow
            | MoveRefusal::Recovery
            | MoveRefusal::Debt
            | MoveRefusal::FallRest
            | MoveRefusal::NotFirstTick
            | MoveRefusal::NoPace
            | MoveRefusal::Reload
            | MoveRefusal::NotEntered
            | MoveRefusal::Door => "nada",
        }
    }
    fn carries(r: &Refusal) -> &'static str {
        match r {
            Refusal::Blocked { .. } => "o trecho da rota, que não vai à frase",
            Refusal::Climb(_) => "a subida, que não vai à frase",
            Refusal::Clock(c) => clock(*c),
            Refusal::Door(d) => door(*d),
            Refusal::Move(m) => moving(*m),
            // só o desfazer e o refazer de uma peça a dão, e são do Mestre
            Refusal::TakenBy { .. } => "a peça que está no lugar, que só o Mestre lê",
            Refusal::MapMismatch
            | Refusal::MasterOnly
            | Refusal::NotYours
            | Refusal::UnknownPiece
            | Refusal::Taken
            | Refusal::TooMany
            | Refusal::BadPiece
            | Refusal::Occupied
            | Refusal::OnAlly
            | Refusal::Moved
            | Refusal::BadRoute
            | Refusal::InCombat
            | Refusal::TooLong
            | Refusal::Reach
            | Refusal::NeedsPiece
            | Refusal::Overflow
            | Refusal::AlreadyIn
            | Refusal::Repeated
            | Refusal::BadRoll
            | Refusal::BadOrder
            | Refusal::NeedsHistory
            | Refusal::BadHistory
            | Refusal::OlderBase
            | Refusal::NothingToUndo
            | Refusal::NotLast
            | Refusal::UndoUndo
            | Refusal::NothingToRedo
            | Refusal::NothingToComplete
            | Refusal::LongHistory
            | Refusal::NotLastUndone
            | Refusal::TooManyToUndo
            | Refusal::AlreadyHidden
            | Refusal::NotHidden
            | Refusal::PlayerPiece
            | Refusal::AlreadyAlly
            | Refusal::NotAlly
            | Refusal::InGap => "nada",
        }
    }
    // o trecho não vai à frase: a de dois trechos diferentes é a mesma
    let blocked = |segment: u32| Refusal::Blocked { segment }.to_string();
    assert_eq!(blocked(0), blocked(4_000_000));
    assert!(!blocked(4_000_000).contains('4'));
    assert_eq!(
        carries(&Refusal::Blocked { segment: 1 }),
        "o trecho da rota, que não vai à frase"
    );
    assert_eq!(carries(&Refusal::NotYours), "nada");
}

/// O teto da intenção do jogador (fatia c5): a maior intenção que vale, a rota de 256 pontos nos extremos do mapa
/// no texto canônico, cabe; um byte acima do teto dá `intencao_grande` antes de ler o mapa e o instantâneo, e vai
/// igual ao jogador. As falhas do servidor (o papel do Mestre, a chave, o instantâneo) dão `erro_do_servidor` ao
/// jogador.
#[test]
fn the_player_intent_ceiling() {
    let big = Intent::Move {
        piece: u32::MAX,
        route: (0..256)
            .map(|k| p(if k % 2 == 0 { -COORD_MAX } else { COORD_MAX }, -COORD_MAX))
            .collect(),
        expect: p(-COORD_MAX, -COORD_MAX),
    };
    let text = wire::intent_to_json(&big).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(text.len() < 4_500, "{}", text.len());
    assert!(text.len() < wire::MAX_PLAYER_INTENT_BYTES);
    let reply = |snapshot: &[u8], role: &str, intent: &str, key: &str| {
        let r = wire::player_intent(snapshot, "{}", role, intent, key);
        serde_json::from_str::<serde_json::Value>(&r).unwrap_or_else(|e| bad(&format!("{e}")))
    };
    // com o mapa e o instantâneo inválidos: o teto vem antes deles
    let over = format!(
        "{text}{}",
        " ".repeat(wire::MAX_PLAYER_INTENT_BYTES + 1 - text.len())
    );
    let r = reply(b"", "jogador:7", &over, KEY);
    assert_eq!(r["recusa"], "intencao_grande");
    assert_eq!(r["jogador"]["recusa"], "intencao_grande");
    assert_eq!(r["jogador"]["frase"], r["frase"]);
    // exatamente no teto ainda passa: segue para o mapa, que aqui é inválido
    let at = format!(
        "{text}{}",
        " ".repeat(wire::MAX_PLAYER_INTENT_BYTES - text.len())
    );
    assert_eq!(at.len(), wire::MAX_PLAYER_INTENT_BYTES);
    let r = reply(b"", "jogador:7", &at, KEY);
    assert_eq!(r["recusa"], "mapa_invalido");
    let r = reply(b"", "jogador:7", &text, KEY);
    assert_eq!(r["recusa"], "mapa_invalido");
    assert_eq!(r["jogador"]["recusa"], "erro_do_servidor");
    let r = reply(b"", "jogador:7", "{", KEY);
    assert_eq!(r["recusa"], r["jogador"]["recusa"]);
    for (role, key, code) in [
        ("mestre", KEY, "nao_e_jogador"),
        ("jogador:x", KEY, "papel_invalido"),
        ("jogador:7", "00", "chave_invalida"),
    ] {
        let r = reply(b"", role, &text, key);
        assert_eq!(r["recusa"], code);
        assert_eq!(r["jogador"]["recusa"], "erro_do_servidor");
        assert_eq!(r["jogador"].as_object().map(|o| o.len()), Some(2));
    }
    // o instantâneo de outro mapa é falha do servidor, e o jogador não sabe qual
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(100, 100, Owner::Player(7)));
    let snap = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let r = reply(&snap, "jogador:7", &text, KEY);
    assert_eq!(r["recusa"], "mapa_invalido", "{r}");
    let r = wire::player_intent(
        &snap,
        &room_with_screen().to_json(),
        "jogador:7",
        &text,
        KEY,
    );
    let r: serde_json::Value = serde_json::from_str(&r).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(r["recusa"], "mapa_errado", "{r}");
    assert_eq!(r["jogador"]["recusa"], "erro_do_servidor");
}

/// Os eventos do servidor com a porta do canto no número do mapa dos jogadores, o da prévia.
fn players_numbers(events: &[EventKind]) -> Vec<EventKind> {
    events
        .iter()
        .map(|e| match e {
            EventKind::Bumped {
                piece,
                into: Bump::Wall(NOOK_DOOR),
                pos,
            } => EventKind::Bumped {
                piece: *piece,
                into: Bump::Wall(NOOK_DOOR_PLAYERS),
                pos: *pos,
            },
            other => other.clone(),
        })
        .collect()
}

/// A prévia `ours` cortou a rota na porta do canto, e o servidor, no mundo `closed` (o mesmo, com essa porta fechada),
/// dá os mesmos eventos: a mesma parada, o mesmo custo e o esbarrou na mesma porta, cada um no seu número.
fn same_as_closed(
    closed: &Board,
    m: &Map,
    (role, intent): (Role, &Intent),
    ours: &[EventKind],
) -> bool {
    let Ok(server) = validate(closed, m, role, intent) else {
        return false;
    };
    let server: Vec<EventKind> = server.into_iter().map(|e| e.kind).collect();
    let door = matches!(
        ours.last(),
        Some(EventKind::Bumped {
            into: Bump::Wall(NOOK_DOOR_PLAYERS),
            ..
        })
    );
    door && players_numbers(&server) == ours
}

/// A porta que o grupo nunca viu, na prévia: a do canto, fechada no mapa. A rota que a cruza para na prévia no mesmo
/// lugar, esteja a porta aberta ou fechada no servidor; o servidor corta ali com ela fechada e aceita a rota inteira
/// com ela aberta. A que só passa rente à ponta dela, a 30 cm, por fora do muro baixo, passa inteira nos dois.
#[test]
fn the_preview_takes_the_unseen_door_as_the_map_brings_it() {
    let scene = |shut| {
        let (m, _, mut b) = two_worlds(&[], false, 0, shut);
        to(&mut b, &m, 1, 440, 380);
        (m, b)
    };
    let (m, open) = scene(false);
    let (_, closed) = scene(true);
    let crossing: &[(i32, i32)] = &[(400, 200), (400, 55), (100, 55)];
    let grazing: &[(i32, i32)] = &[(193, 130), (30, 130)];
    for (points, stop) in [(crossing, Some(p(232, 55))), (grazing, None)] {
        let mut route = vec![p(150, 450)];
        route.extend(points.iter().map(|&(x, y)| p(x, y)));
        let intent = Intent::Move {
            piece: 20,
            route: route.clone(),
            expect: p(150, 450),
        };
        let ours = |b: &Board| {
            let view = project(b, &m, Audience::Players, None);
            let players = b.doors().players_map(&m).0;
            preview(&view, &players, Role::Player(7), &intent).unwrap()
        };
        let shown = ours(&open);
        assert_eq!(shown, ours(&closed));
        let server = |b: &Board| -> Vec<EventKind> {
            let events = validate(b, &m, Role::Player(7), &intent).unwrap();
            events.into_iter().map(|e| e.kind).collect()
        };
        let whole = server(&open);
        assert!(
            matches!(&whole[..], [EventKind::Moved { path, .. }] if *path == route),
            "{whole:?}"
        );
        if let Some(stop) = stop {
            assert!(
                matches!(shown.last(), Some(EventKind::Bumped { pos, .. }) if *pos == stop),
                "{shown:?}"
            );
            assert!(
                same_as_closed(&closed, &m, (Role::Player(7), &intent), &shown),
                "{shown:?}"
            );
        } else {
            assert_eq!(shown, whole);
            assert_eq!(server(&closed), whole);
        }
    }
}

/// Os eventos do jogador 7 à intenção, sem o número deles.
fn answer(b: &Board, m: &Map, intent: &Intent) -> Result<Vec<EventKind>, Refusal> {
    validate(b, m, Role::Player(7), intent)
        .map(|events| events.into_iter().map(|e| e.kind).collect())
}

/// O Tick com a peça 1, posta em `from`, andando em reta até `dest`: os eventos do fechamento, ou a recusa da ordem.
fn tick_from(b: &Board, m: &Map, from: (i32, i32), dest: Point) -> Result<Vec<EventKind>, Refusal> {
    let mut b = b.clone();
    to(&mut b, m, 1, from.0, from.1);
    let order = Order::GoTo {
        dest,
        speed: 200,
        jump: false,
    };
    let intent = Intent::Order { piece: 1, order };
    validate(&b, m, Role::Player(7), &intent)?;
    run(&mut b, m, Role::Player(7), &intent);
    let events = run(&mut b, m, Role::Master, &Intent::CloseTick);
    Ok(events.into_iter().map(|e| e.kind).collect())
}

/// A porta atrás do muro que o jogador vê (ADR 0018, item 11): a do canto termina no eixo do muro baixo, do outro
/// lado dele. Rente ao muro, por fora, a rota (subindo e deslizando) e o fechamento do Tick dão os mesmos eventos com a
/// porta fechada, com ela aberta e num mapa sem ela. E a peça que está ali quando a porta fecha sai para onde sairia
/// com ela aberta.
#[test]
fn the_door_behind_a_wall_changes_nothing() {
    let (m, _, open) = two_worlds(&[], false, 0, false);
    let (_, _, shut) = two_worlds(&[], false, 0, true);
    // o mesmo mundo sem a porta: os dois muros do canto, com o pedaço de cima até o canto do mapa
    let walls: Vec<&str> = NOOK.split("},").collect();
    let bare = map_with(&format!("{WALLS}, {}}}, {}}}", walls[0], walls[1]));
    let mut none = Board::new(&bare, Mode::Pgr);
    for (id, x, y, owner) in [
        (1, 300, 450, Owner::Player(7)),
        (2, 300, 800, Owner::Player(8)),
        (3, 300, 150, Owner::Master),
    ] {
        place(&mut none, &bare, id, piece(x, y, owner));
    }
    let rolls = vec![(1, 12, 6), (2, 12, 5), (3, 12, 4)];
    master(&mut none, &bare, &Intent::Initiative { rolls });
    place(&mut none, &bare, 20, piece(150, 450, Owner::Player(7)));

    let start = p(150, 450);
    let mut pairs = 0;
    for x in 150..=250 {
        for y in 130..=133 {
            let ways = [
                vec![p(x, y)],
                vec![p(x, 300), p(x, y)],
                vec![p(60, y), p(x, y)],
                vec![p(350, y), p(x, y)],
            ];
            for way in ways {
                let mut route = vec![start];
                route.extend(way);
                let intent = Intent::Move {
                    piece: 20,
                    route,
                    expect: start,
                };
                let free = answer(&open, &m, &intent);
                assert_eq!(answer(&shut, &m, &intent), free, "{intent:?}");
                assert_eq!(answer(&none, &bare, &intent), free, "{intent:?}");
                pairs += u32::from(free.is_ok());
            }
        }
    }
    assert!(pairs > 1_000, "{pairs}");

    let mut ticks = 0;
    for from in [(170, 200), (200, 200), (230, 200), (200, 260)] {
        for x in (180..=220).step_by(2) {
            for y in 130..=133 {
                let free = tick_from(&open, &m, from, p(x, y));
                assert_eq!(
                    tick_from(&shut, &m, from, p(x, y)),
                    free,
                    "{from:?} {x} {y}"
                );
                let bare = tick_from(&none, &bare, from, p(x, y));
                assert_eq!(bare, free, "{from:?} {x} {y}");
                ticks += u32::from(free.is_ok());
            }
        }
    }
    assert!(ticks > 300, "{ticks}");

    // a peça junto do muro, na ponta da porta, quando ela fecha
    let here = p(200, 130);
    let (mut open, mut shut) = (open, shut);
    for b in [&mut open, &mut shut] {
        to(b, &m, 20, 200, 130);
    }
    let mut ways = 0;
    for q in [
        (140, 130),
        (240, 130),
        (150, 180),
        (200, 190),
        (250, 180),
        (170, 132),
    ] {
        let intent = Intent::Move {
            piece: 20,
            route: vec![here, p(q.0, q.1)],
            expect: here,
        };
        let free = answer(&open, &m, &intent);
        assert_eq!(answer(&shut, &m, &intent), free, "{q:?}");
        ways += u32::from(matches!(free.as_deref(), Ok([EventKind::Moved { .. }])));
    }
    assert_eq!(ways, 6);
}

/// A peça escondida atrás do muro que o jogador vê (ADR 0018, item 11): encostada na face de dentro do muro baixo, de
/// 10 cm, ela fica a 10 cm da que passa rente por fora, longe da folga. A rota e o Tick dão os mesmos eventos com ela
/// e sem ela.
#[test]
fn the_hidden_behind_a_wall_changes_nothing() {
    let (m, bare, _) = two_worlds(&[], false, 0, false);
    let start = p(150, 450);
    let mut pairs = 0;
    for hx in (80..=160).step_by(20) {
        let (_, _, b) = two_worlds(&[(hx, 70, true)], false, 0, false);
        for x in (hx - 30..=hx + 30).step_by(3) {
            for y in 130..=132 {
                let intent = Intent::Move {
                    piece: 20,
                    route: vec![start, p(x, y)],
                    expect: start,
                };
                let free = answer(&bare, &m, &intent);
                assert_eq!(answer(&b, &m, &intent), free, "{hx} {x} {y}");
                pairs += u32::from(free.is_ok());
                let free = tick_from(&bare, &m, (x, 200), p(x, y));
                assert_eq!(tick_from(&b, &m, (x, 200), p(x, y)), free, "{hx} {x} {y}");
            }
        }
    }
    assert!(pairs > 250, "{pairs}");
}

// O que a ficha muda na peça do Mestre, em dois mundos.
proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Dois tabuleiros que só diferem no que a ficha muda numa peça do Mestre, menos o raio (a altura, o apoio, o alcance,
    /// os passos, a FAH, as chaves e, no enxame, o raio do indivíduo), dão ao grupo a mesma vista, o mesmo hash, o mesmo texto e o mesmo lote: com a
    /// peça à vista, de pé ou caída, aliada sem as intenções ou não, ao pôr, ao andar no Tick e ao sair da vista. A
    /// peça inteira é desmontada campo a campo: um campo novo no `Piece` não compila aqui sem entrar na conta.
    #[test]
    fn the_sheet_of_the_master_piece_does_not_show(
        (height, reach, lift) in (1..3_000_i32, 0..3_000_i32, 0..5_000_u32),
        support in prop::sample::select(vec![Support::Biped, Support::Quadruped, Support::Other]),
        (movement_cm, dash_cm, run_cm) in (300..2_000_i32, 0..3_000_i32, 0..5_000_i32),
        key in prop::option::of((0..10_i32, 0..10_i32, 0..10_i32)),
        standing in any::<bool>(),
        ally in any::<bool>(),
        (dx, dy) in (-60..60_i32, -60..60_i32),
        swarm in prop::option::of(2..=25_i32),
    ) {
        let m = room();
        let plain = Piece { standing, swarm: swarm.map(|_| 1), ..piece(300, 700, Owner::Master) };
        let Piece {
            pos, radius, facing, standing, side, owner, swarm: _,
            overhead_lift: _, reach: _, height: _, support: _, pace: _, key: _,
        } = plain;
        let other = Piece {
            pos, radius, facing, standing, side, owner, swarm,
            overhead_lift: lift,
            reach,
            height,
            support,
            pace: Pace { movement_cm, dash_cm, run_cm },
            key: key.map(|(wits, alertness, dexterity)| DeclareKey { initiative: 0, wits, alertness, dexterity, roll: 0 }),
        };
        let mut worlds = [plain, other].map(|body| {
            let mut b = Board::new(&m, Mode::Pgr);
            place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
            (b, body, None::<View>)
        });
        let mut steps = vec![None];
        if ally {
            steps.push(Some(Intent::Ally { piece: 3, shows_intents: false }));
        }
        let rolls = vec![(1, 9, 0), (3, 9, 0)];
        steps.push(Some(Intent::Initiative { rolls }));
        if standing {
            let order = Order::GoTo { dest: p(300 + dx, 700 + dy), speed: 200, jump: false };
            steps.push(Some(Intent::Order { piece: 3, order }));
        }
        steps.push(Some(Intent::CloseTick));
        steps.push(Some(Intent::Hide { piece: 3, mark: true }));
        for step in steps {
            let [a, b] = worlds.each_mut().map(|(board, body, before)| {
                let intent = step.clone().unwrap_or(Intent::Place { piece: 3, body: *body });
                let events = validate(board, &m, Role::Master, &intent)
                    .unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
                for e in &events {
                    apply(board, &m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
                }
                let (batch, now) = filter(before.as_ref(), board, &m, Audience::Players, &events);
                *before = Some(now.clone());
                (batch, view_to_json(&now), now.hash(), now)
            });
            prop_assert_eq!(a, b, "{:?}", step);
        }
    }
}

/// O enxame na vista: o grupo sabe que é um (`enxame`), e o raio do indivíduo (`passa`) só vai com os campos do dono. A
/// prévia põe no tabuleiro dela o raio que veio, ou 1 cm sem ele. O sinal falso, o raio sem o sinal e o enxame do grupo
/// sem o raio não se leem.
#[test]
fn the_swarm_in_the_view() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    let swarm = |x, y, owner, r| Piece {
        radius: 23,
        swarm: Some(r),
        ..piece(x, y, owner)
    };
    place(&mut b, &m, 1, swarm(300, 450, Owner::Player(7), 2));
    for (id, y, r) in [(3, 700, 3), (4, 800, 4), (5, 900, 5)] {
        place(&mut b, &m, id, swarm(300, y, Owner::Master, r));
    }
    for (id, shows_intents) in [(4, false), (5, true)] {
        master(
            &mut b,
            &m,
            &Intent::Ally {
                piece: id,
                shows_intents,
            },
        );
    }
    place(&mut b, &m, 6, piece(200, 700, Owner::Master));
    let v = view(&b, &m, None);
    let said: Vec<_> = v
        .pieces
        .iter()
        .map(|q| (q.piece, q.swarm, q.own.as_ref().and_then(|o| o.passes)))
        .collect();
    assert_eq!(
        said,
        [
            (1, true, Some(2)),
            (3, true, None),
            (4, true, None),
            (5, true, Some(5)),
            (6, false, None)
        ]
    );
    let text = view_to_json(&v).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(text.matches(r#""enxame":true"#).count(), 4, "{text}");
    assert_eq!(text.matches(r#""passa":"#).count(), 2, "{text}");
    assert_eq!(view_from_json(&text).ok(), Some(v.clone()));
    let read = |from: &str, to: &str| {
        assert!(text.contains(from), "{from} {text}");
        view_from_json(&text.replacen(from, to, 1)).map(|_| ())
    };
    assert_eq!(
        read(r#""enxame":true"#, r#""enxame":false"#),
        Err(WireError::BadValue("enxame"))
    );
    assert_eq!(
        read(r#""enxame":true,"#, ""),
        Err(WireError::BadValue("passa"))
    );
    assert_eq!(
        read(r#","passa":2"#, ""),
        Err(WireError::MissingField("passa"))
    );
    // de 1 ao raio da base, como no corpo da peça: a 1 tem base de 23 cm
    for (passes, good) in [(0, false), (-1, false), (1, true), (23, true), (24, false)] {
        let want = if good {
            Ok(())
        } else {
            Err(WireError::OutOfRange("passa"))
        };
        assert_eq!(
            read(r#","passa":2"#, &format!(r#","passa":{passes}"#)),
            want
        );
    }
    // o raio do indivíduo na peça sem os campos do dono: a 3
    let i = text.find(r#""peca":3"#).unwrap_or_else(|| bad("a 3"));
    let (head, tail) = text.split_at(i);
    let leak = format!(
        "{head}{}",
        tail.replacen(r#""enxame":true"#, r#""enxame":true,"passa":3"#, 1)
    );
    assert_eq!(
        view_from_json(&leak).map(|_| ()),
        Err(WireError::UnknownField("peca_vista"))
    );
    let (players, _) = b.doors().players_map(&m);
    let guess = board_of(&v, &players);
    let got: Vec<_> = guess
        .pieces()
        .iter()
        .map(|(&id, q)| (id, q.swarm))
        .collect();
    assert_eq!(
        got,
        [
            (1, Some(2)),
            (3, Some(1)),
            (4, Some(1)),
            (5, Some(5)),
            (6, None)
        ]
    );
    // cada campo pesa no hash da vista
    let mut other = v.clone();
    other.pieces[1].swarm = false;
    assert_ne!(other.hash(), v.hash());
    let mut other = v.clone();
    other.pieces[0]
        .own
        .as_mut()
        .unwrap_or_else(|| bad("dono"))
        .passes = Some(3);
    assert_ne!(other.hash(), v.hash());
}

/// O aliado que mostra as intenções segue com a altura e o apoio certos.
#[test]
fn the_ally_with_intents_keeps_its_height() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 450, Owner::Player(7)));
    let tall = Piece {
        height: 230,
        support: Support::Quadruped,
        ..piece(300, 700, Owner::Master)
    };
    place(&mut b, &m, 3, tall);
    let said = |b: &Board| {
        let v = view(b, &m, None);
        let q = v.pieces.iter().find(|q| q.piece == 3);
        q.map(|q| (q.height, q.support))
    };
    assert_eq!(said(&b), Some((170, Support::Biped)));
    for (shows_intents, expected) in [
        (false, (170, Support::Biped)),
        (true, (230, Support::Quadruped)),
    ] {
        master(
            &mut b,
            &m,
            &Intent::Ally {
                piece: 3,
                shows_intents,
            },
        );
        assert_eq!(said(&b), Some(expected));
    }
}

/// O mundo da aliada: a peça 1 em (100, 450) e a aliada 2 em (300, 450), as duas do jogador 7, e as escondidas dadas, com o
/// lado de cada uma.
fn ally_world(hidden: &[(i32, i32, u32)]) -> (Map, Board) {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(100, 450, Owner::Player(7)));
    place(&mut b, &m, 2, piece(300, 450, Owner::Player(7)));
    for (id, &(x, y, side)) in (5..).zip(hidden) {
        let body = Piece {
            side,
            ..piece(x, y, Owner::Master)
        };
        master(&mut b, &m, &Intent::PlaceHidden { piece: id, body });
    }
    (m, b)
}

/// A resposta à rota da peça 1 pelos pontos dados: onde ela termina, e em quem esbarrou.
fn route_end(
    m: &Map,
    b: &Board,
    role: Role,
    points: &[Point],
) -> Result<(Point, Option<Bump>), Refusal> {
    let from = p(100, 450);
    let route = [&[from], points].concat();
    let intent = Intent::Move {
        piece: 1,
        route,
        expect: from,
    };
    let kinds = validate(b, m, role, &intent)?.into_iter().map(|e| e.kind);
    Ok(kinds.fold((from, None), |(end, into), k| match k {
        EventKind::Moved { path, .. } => (path.last().copied().unwrap_or(end), into),
        EventKind::Bumped { into, pos, .. } => (pos, Some(into)),
        _ => (end, into),
    }))
}

/// O livro (combate, Atravessar o espaço de outra criatura): a rota atravessa a aliada de pé, e não termina sobre ela. A
/// aliada é a do mesmo lado: a peça do Mestre marcada aliada, mas de outro lado, barra.
#[test]
fn the_route_crosses_the_ally_and_does_not_stop_on_it() {
    let (m, b) = ally_world(&[]);
    for role in [Role::Player(7), Role::Master] {
        let end = |to: &[Point]| route_end(&m, &b, role, to);
        assert_eq!(end(&[p(400, 450)]), Ok((p(400, 450), None)));
        // encostada vale; um centímetro para dentro, não, de um lado e do outro
        for x in [250, 350] {
            assert_eq!(end(&[p(x, 450)]), Ok((p(x, 450), None)));
        }
        for x in [251, 300, 349] {
            assert_eq!(end(&[p(x, 450)]), Err(Refusal::OnAlly), "{x}");
        }
        // o ponto do meio da rota não é parada
        assert!(end(&[p(300, 450), p(300, 600)]).is_ok());
        // o muro vem antes
        let wall = [p(700, 200), p(700, 450), p(300, 450)];
        assert_eq!(end(&wall), Err(Refusal::Blocked { segment: 0 }));
    }
    assert_eq!(wire::refusal_code(&Refusal::OnAlly), "sobre_aliado");
    // a prévia dá o mesmo
    let (players, view) = (b.doors().players_map(&m).0, view(&b, &m, None));
    let ours = |to: Point| {
        let intent = Intent::Move {
            piece: 1,
            route: vec![p(100, 450), to],
            expect: p(100, 450),
        };
        preview(&view, &players, Role::Player(7), &intent).map(|k| k.len())
    };
    assert_eq!(ours(p(400, 450)), Ok(1));
    assert_eq!(ours(p(300, 450)), Err(Refusal::OnAlly));
    // marcada aliada, do outro lado
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(100, 450, Owner::Player(7)));
    place(&mut b, &m, 2, piece(300, 450, Owner::Master));
    let ally = Intent::Ally {
        piece: 2,
        shows_intents: true,
    };
    master(&mut b, &m, &ally);
    assert_eq!(
        route_end(&m, &b, Role::Player(7), &[p(400, 450)]),
        Err(Refusal::Blocked { segment: 0 })
    );
}

/// A aliada que o grupo não vê: atravessá-la é igual a ela não existir, e terminar sobre ela faz a peça parar antes, com
/// o `esbarrou`.
#[test]
fn the_unseen_ally_only_matters_where_the_route_ends() {
    let me = Role::Player(7);
    let (m, a) = ally_world(&[]);
    let (_, b) = ally_world(&[(200, 600, 0)]);
    for to in [
        vec![p(200, 750)],
        vec![p(200, 600), p(350, 750)],
        vec![p(200, 550)],
    ] {
        let from = [p(200, 450)];
        let route = [&from[..], &to].concat();
        assert_eq!(route_end(&m, &a, me, &route), route_end(&m, &b, me, &route));
    }
    let on = [p(200, 450), p(200, 600)];
    assert_eq!(route_end(&m, &a, me, &on), Ok((p(200, 600), None)));
    let stop = Ok((p(200, 548), Some(Bump::Piece(5))));
    assert_eq!(route_end(&m, &b, me, &on), stop);
}

/// A inimiga que o grupo não vê corta a rota em cima de uma aliada: a peça volta pela rota, também pela dobra, até o
/// último ponto livre. Onde ela para não diz onde a escondida está.
#[test]
fn the_cut_on_an_ally_goes_back_along_the_route() {
    let me = Role::Player(7);
    for x in [360, 370, 390, 400] {
        let (m, b) = ally_world(&[(x, 450, 1)]);
        let stop = Ok((p(248, 450), Some(Bump::Piece(5))));
        assert_eq!(route_end(&m, &b, me, &[p(450, 450)]), stop, "{x}");
    }
    // cortada já fora da aliada, ela para onde pararia
    let (m, b) = ally_world(&[(420, 450, 1)]);
    let stop = Ok((p(368, 450), Some(Bump::Piece(5))));
    assert_eq!(route_end(&m, &b, me, &[p(450, 450)]), stop);
    // a dobra fica em cima da aliada: volta por ela, para o trecho de antes
    let (m, b) = ally_world(&[(300, 510, 1)]);
    let bend = [p(280, 450), p(280, 700)];
    let stop = Ok((p(248, 450), Some(Bump::Piece(5))));
    assert_eq!(route_end(&m, &b, me, &bend), stop);
    // duas aliadas em fila, a primeira escondida: volta para antes das duas, e o esbarrou é nela, que a fez parar ali
    let (m, b) = ally_world(&[(240, 450, 0), (370, 450, 1)]);
    let stop = Ok((p(188, 450), Some(Bump::Piece(5))));
    assert_eq!(route_end(&m, &b, me, &[p(450, 450)]), stop);
    // com a escondida sempre junto da que o grupo vê, ela não muda a volta, e o esbarrou segue na que cortou a rota
    let (m, b) = ally_world(&[(320, 496, 0), (370, 450, 1)]);
    let stop = Ok((p(248, 450), Some(Bump::Piece(6))));
    assert_eq!(route_end(&m, &b, me, &[p(450, 450)]), stop);
}

/// A inimiga escondida a 1 cm exato de encostar no caminho não barra, e também não muda onde a peça para ao recuar de cima
/// da aliada, no Tick e na rota.
#[test]
fn the_grazed_foe_does_not_change_the_step_back() {
    let ends = |hidden: &[(i32, i32, u32)]| {
        let (m, b) = ally_world(hidden);
        let cut = route_end(&m, &b, Role::Player(7), &[p(450, 450)]);
        let mut t = b.clone();
        let rolls = vec![(1, 12, 6)];
        master(&mut t, &m, &Intent::Initiative { rolls });
        (tick_end(&t, &m, p(300, 450), 600), cut)
    };
    let foe = (370, 450, 1);
    let cut = Ok((p(248, 450), Some(Bump::Piece(5))));
    assert_eq!(ends(&[]).0, (p(248, 450), vec![]));
    assert_eq!(ends(&[foe]).1, cut);
    for x in [230, 248, 260] {
        assert_eq!(ends(&[(x, 501, 1)]).0, (p(248, 450), vec![]), "{x}");
        assert_eq!(ends(&[foe, (x, 501, 1)]).1, cut, "{x}");
    }
}

/// No Tick, a escondida que faz a peça recuar para fora de uma aliada é dita ao Mestre: a inimiga que barra em cima da
/// aliada, e a aliada escondida sobre a qual ela terminaria. A aliada escondida que ela só atravessa não diz nada.
#[test]
fn the_step_back_by_the_unseen_is_told() {
    let end = |hidden: &[(i32, i32, u32)], x: i32| {
        let (m, mut b) = ally_world(hidden);
        let rolls = vec![(1, 12, 6)];
        master(&mut b, &m, &Intent::Initiative { rolls });
        tick_end(&b, &m, p(x, 450), 600)
    };
    assert_eq!(end(&[], 350), (p(350, 450), vec![]));
    let bump = vec![Bump::Piece(5)];
    assert_eq!(end(&[(370, 450, 1)], 350), (p(248, 450), bump.clone()));
    assert_eq!(end(&[(200, 450, 0)], 350), (p(350, 450), vec![]));
    assert_eq!(end(&[(380, 450, 0)], 350), (p(248, 450), bump));
    // sobre a aliada que o grupo vê, sem escondida: ninguém a avisar
    assert_eq!(end(&[], 300), (p(248, 450), vec![]));
}
