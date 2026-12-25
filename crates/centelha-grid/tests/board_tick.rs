//! A mesa na luta (ADR 0017, fatia 3): a iniciativa, as ordens do Tick, o fechamento do Tick e o desfazer.

use centelha_grid::board::{
    ApplyError, Board, EVENT_VERSION, Entering, Event, EventKind, Going, Intent, Owner, Piece,
    ROUTE_MAX, Refusal, Role, TickMore, apply, replay, undo, validate,
};
use centelha_grid::clock::{ClockRefusal, DeclareKey, Mode, MoveRefusal, Pace, entry};
use centelha_grid::door::DoorAction;
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::TimingPhase;
use centelha_grid::{Dir, Point};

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

/// A parede em x = 500: muro comum (0) de y 0 a 400, porta comum fechada (1), porta secreta fechada (2) de 500 a
/// 600, muro comum (3) de 600 a 1000.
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

/// Valida e aplica.
fn run(b: &mut Board, m: &Map, role: Role, intent: &Intent) -> Result<Vec<Event>, Refusal> {
    let before = b.clone();
    let events = validate(b, m, role, intent);
    assert_eq!(*b, before, "validar não muda nada");
    let events = events?;
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
    Ok(events)
}

fn must(b: &mut Board, m: &Map, role: Role, intent: &Intent) -> Vec<Event> {
    run(b, m, role, intent).unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")))
}

/// O jogador 7 (peça 1, em (300, 200)), o jogador 8 (peça 2, em (300, 800), sem chaves) e um NPC (peça 3, em
/// (700, 200)), fora do relógio.
fn table(m: &Map) -> Board {
    let mut b = Board::new(m, Mode::Pgr);
    for (id, body) in [
        (1, piece(300, 200, Owner::Player(7))),
        (
            2,
            Piece {
                key: None,
                ..piece(300, 800, Owner::Player(8))
            },
        ),
        (3, piece(700, 200, Owner::Master)),
    ] {
        must(&mut b, m, Role::Master, &Intent::Place { piece: id, body });
    }
    b
}

/// A mesa com as três peças no relógio, todas no Tick 1.
fn fighting(m: &Map) -> Board {
    let mut b = table(m);
    must(
        &mut b,
        m,
        Role::Master,
        &Intent::Initiative {
            rolls: vec![(1, 12, 0), (2, 12, 0), (3, 12, 0)],
        },
    );
    b
}

/// A ordem inteira da peça segue no Tick seguinte.
fn same(piece: u32) -> Going {
    Going::Same { piece, passed: 0 }
}

fn go_to(x: i32, y: i32, speed: i32) -> Order {
    Order::GoTo {
        dest: p(x, y),
        speed,
        jump: false,
    }
}

fn kinds(events: Result<Vec<Event>, Refusal>) -> Result<Vec<EventKind>, Refusal> {
    events.map(|e| e.into_iter().map(|e| e.kind).collect())
}

/// A iniciativa: só o Mestre, as peças existem, fora do relógio e sem repetir, o 1d6 de 0 a 6; a entrada é a do
/// relógio a partir do Tick de agora, e a iniciativa e o 1d6 vão para as chaves (a peça sem chave fica sem).
#[test]
fn the_initiative() {
    let m = room();
    let mut b = table(&m);
    let roll = |rolls: Vec<(u32, i32, u8)>| Intent::Initiative { rolls };
    assert_eq!(
        validate(&b, &m, Role::Player(7), &roll(vec![(1, 10, 0)])),
        Err(Refusal::MasterOnly)
    );
    for (rolls, why) in [
        (vec![], Refusal::BadRoll),
        (vec![(1, 10, 7)], Refusal::BadRoll),
        (vec![(1, 10, 0), (1, 9, 0)], Refusal::Repeated),
        (vec![(1, 10, 0), (99, 9, 0)], Refusal::UnknownPiece),
    ] {
        assert_eq!(validate(&b, &m, Role::Master, &roll(rolls)), Err(why));
    }
    let events = kinds(run(
        &mut b,
        &m,
        Role::Master,
        &roll(vec![(3, 4, 2), (1, 16, 5), (2, 10, 0)]),
    ));
    let at = entry(1, &[(3, 4), (1, 16), (2, 10)]);
    let get = |id: u32| at.get(id).copied().unwrap_or_else(|| bad("entrada"));
    assert_eq!(
        events,
        Ok(vec![EventKind::Entered {
            entries: vec![
                Entering {
                    piece: 1,
                    entry: get(1),
                    initiative: 16,
                    roll: 5,
                },
                Entering {
                    piece: 2,
                    entry: get(2),
                    initiative: 10,
                    roll: 0,
                },
                Entering {
                    piece: 3,
                    entry: get(3),
                    initiative: 4,
                    roll: 2,
                },
            ],
        }])
    );
    for id in [1, 2, 3] {
        assert_eq!(b.clock().entry(id), Some(get(id)));
    }
    assert_eq!(
        b.pieces()
            .get(1)
            .and_then(|q| q.key)
            .map(|k| (k.initiative, k.roll, k.wits)),
        Some((16, 5, 3))
    );
    assert_eq!(b.pieces().get(2).and_then(|q| q.key), None);
    // já no relógio
    assert_eq!(
        validate(&b, &m, Role::Master, &roll(vec![(1, 10, 0)])),
        Err(Refusal::AlreadyIn)
    );
    // o reforço entra a partir do Tick de agora
    must(&mut b, &m, Role::Master, &Intent::CloseTick);
    must(
        &mut b,
        &m,
        Role::Master,
        &Intent::Place {
            piece: 4,
            body: piece(800, 800, Owner::Master),
        },
    );
    must(&mut b, &m, Role::Master, &roll(vec![(4, 1, 0)]));
    assert_eq!(b.clock().entry(4).map(|e| (e.tick, e.steps)), Some((2, 0)));
}

/// As ordens do Tick: do dono ou do Mestre, para peça no relógio, com passo, caminho e alvo nos limites, e a fase
/// de agora deixando andar. A nova troca a anterior; tirar a peça tira a ordem dela e as que miram nela.
#[test]
fn the_orders() {
    let m = room();
    let mut b = fighting(&m);
    let order = |piece: u32, order: Order| Intent::Order { piece, order };
    assert_eq!(
        validate(&b, &m, Role::Player(7), &order(2, go_to(300, 700, 100))),
        Err(Refusal::NotYours)
    );
    for o in [
        go_to(300, 300, -1),
        go_to(300, 300, 100_001),
        Order::Approach {
            target: 1,
            speed: 100,
            jump: false,
        },
        Order::Follow {
            target: 99,
            speed: 100,
        },
        Order::GoAlong {
            path: vec![p(300, 300); ROUTE_MAX + 1],
            speed: 100,
            jump: false,
        },
    ] {
        assert_eq!(
            validate(&b, &m, Role::Player(7), &order(1, o)),
            Err(Refusal::BadOrder)
        );
    }
    assert!(
        validate(
            &b,
            &m,
            Role::Player(7),
            &order(
                1,
                Order::GoAlong {
                    path: vec![p(300, 300); ROUTE_MAX],
                    speed: 100,
                    jump: false,
                }
            )
        )
        .is_ok()
    );
    must(&mut b, &m, Role::Player(7), &order(1, go_to(300, 300, 100)));
    let follow = Order::Follow {
        target: 1,
        speed: 100,
    };
    must(&mut b, &m, Role::Master, &order(3, follow.clone()));
    must(&mut b, &m, Role::Player(7), &order(1, go_to(300, 250, 100)));
    assert_eq!(b.orders().get(1), Some(&go_to(300, 250, 100)));
    assert_eq!(b.orders().get(3), Some(&follow));
    // a peça fora do relógio
    must(
        &mut b,
        &m,
        Role::Master,
        &Intent::Place {
            piece: 5,
            body: piece(800, 800, Owner::Master),
        },
    );
    assert_eq!(
        validate(&b, &m, Role::Master, &order(5, go_to(800, 700, 100))),
        Err(Refusal::Clock(ClockRefusal::UnknownPiece))
    );
    // a fase que não deixa andar: na Recuperação da queda, sem nada pago
    must(
        &mut b,
        &m,
        Role::Master,
        &Intent::Fall { piece: 2, rest: 2 },
    );
    assert_eq!(
        validate(&b, &m, Role::Player(8), &order(2, go_to(300, 700, 100))),
        Err(Refusal::Move(MoveRefusal::FallRest))
    );
    // o instantâneo leva as ordens
    let bytes = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(Board::read(&bytes, &m), Ok(b.clone()));
    // tirar a peça 1 tira a ordem dela e a do NPC que a seguia
    must(&mut b, &m, Role::Master, &Intent::Remove { piece: 1 });
    assert!(b.orders().is_empty());
    let bytes = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(Board::read(&bytes, &m), Ok(b.clone()));
}

/// Fechar o Tick: só o Mestre; a peça livre anda até o Deslocamento de Batalha; o evento traz as posições que
/// mudaram e as recusas pela fase de agora (o espelho e a queda podem mudar a fase depois da ordem); o relógio
/// passa ao Tick seguinte e as ordens se limpam.
#[test]
fn closing_the_tick() {
    let m = room();
    let mut b = fighting(&m);
    assert_eq!(
        validate(&b, &m, Role::Player(7), &Intent::CloseTick),
        Err(Refusal::MasterOnly)
    );
    must(
        &mut b,
        &m,
        Role::Player(7),
        &Intent::Order {
            piece: 1,
            order: go_to(300, 900, 10_000),
        },
    );
    must(
        &mut b,
        &m,
        Role::Player(8),
        &Intent::Order {
            piece: 2,
            order: go_to(300, 700, 100),
        },
    );
    // a queda depois da ordem: no fechamento, a peça 2 não anda
    must(
        &mut b,
        &m,
        Role::Master,
        &Intent::Fall { piece: 2, rest: 2 },
    );
    let events = kinds(run(&mut b, &m, Role::Master, &Intent::CloseTick));
    assert_eq!(
        events,
        Ok(vec![EventKind::TickClosed {
            tick: 1,
            positions: vec![(1, p(300, 450))],
            refused: vec![(2, MoveRefusal::FallRest)],
            drops: vec![],
            more: TickMore {
                // a 1 ainda não chegou, e a 2, na Recuperação da queda, guarda a ordem para quando puder andar
                going: vec![same(1), same(2)],
                paths: vec![(1, vec![(p(300, 200), 0), (p(300, 450), 1000)])],
                ..TickMore::default()
            }
        }])
    );
    assert_eq!(b.clock().tick(), 2);
    assert_eq!(b.orders().get(1), Some(&go_to(300, 900, 10_000)));
    assert_eq!(b.orders().get(2), Some(&go_to(300, 700, 100)));
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(p(300, 450)));
    assert_eq!(b.clock().phase(2), Some(TimingPhase::FallRest));
    // o evento do Tick que não é o de agora não se aplica
    let mut after = b.clone();
    assert_eq!(
        apply(
            &mut after,
            &m,
            &Event {
                v: EVENT_VERSION,
                seq: b.seq() + 1,
                kind: EventKind::TickClosed {
                    tick: 1,
                    positions: vec![],
                    refused: vec![],
                    drops: vec![],
                    more: TickMore::default()
                },
            }
        ),
        Err(ApplyError::Mismatch)
    );
    assert_eq!(after, b);
}

/// No Tick, a secreta aberta e escondida barra todos como muro: a ordem de um jogador que bate nela dá o mesmo
/// resultado (as posições e as recusas) que a ordem que bate num muro comum no mesmo lugar, e o NPC também para.
#[test]
fn the_hidden_secret_is_a_wall_in_the_tick() {
    let m = room();
    // a mesma sala com a secreta trocada por um muro comum
    let walled = map_with(&WALLS.replace(
        r#""tipo": "porta", "estado": "fechada",
    "secreta": true, "quem_abre": "todos""#,
        r#""tapa": true"#,
    ));
    assert_eq!(walled.openings().len(), 1);
    let tick = |m: &Map, open_secret: bool| {
        let mut b = Board::new(m, Mode::Pgr);
        if open_secret {
            must(
                &mut b,
                m,
                Role::Master,
                &Intent::Door {
                    piece: None,
                    wall: 2,
                    action: DoorAction::Open,
                },
            );
        }
        for (id, body) in [
            (1, piece(300, 550, Owner::Player(7))),
            (3, piece(700, 560, Owner::Master)),
        ] {
            must(&mut b, m, Role::Master, &Intent::Place { piece: id, body });
        }
        must(
            &mut b,
            m,
            Role::Master,
            &Intent::Initiative {
                rolls: vec![(1, 10, 0), (3, 10, 0)],
            },
        );
        must(
            &mut b,
            m,
            Role::Player(7),
            &Intent::Order {
                piece: 1,
                order: go_to(700, 550, 250),
            },
        );
        must(
            &mut b,
            m,
            Role::Master,
            &Intent::Order {
                piece: 3,
                order: go_to(300, 560, 250),
            },
        );
        kinds(run(&mut b, m, Role::Master, &Intent::CloseTick))
    };
    let hidden = tick(&m, true);
    assert_eq!(hidden, tick(&walled, false));
    // os dois param no muro: a borda encostada no eixo mais a metade da espessura
    assert_eq!(
        hidden,
        Ok(vec![EventKind::TickClosed {
            tick: 1,
            positions: vec![(1, p(470, 550)), (3, p(530, 560))],
            refused: vec![],
            drops: vec![],
            more: TickMore {
                going: vec![same(1), same(3)],
                paths: vec![
                    (1, vec![(p(300, 550), 0), (p(470, 550), 680)]),
                    (3, vec![(p(700, 560), 0), (p(530, 560), 680)]),
                ],
                ..TickMore::default()
            }
        }])
    );
    // revelada, a porta aberta deixa passar
    let mut b = Board::new(&m, Mode::Pgr);
    for intent in [
        Intent::Door {
            piece: None,
            wall: 2,
            action: DoorAction::Open,
        },
        Intent::Door {
            piece: None,
            wall: 2,
            action: DoorAction::Reveal,
        },
        Intent::Place {
            piece: 1,
            body: piece(300, 550, Owner::Player(7)),
        },
        Intent::Initiative {
            rolls: vec![(1, 10, 0)],
        },
    ] {
        must(&mut b, &m, Role::Master, &intent);
    }
    must(
        &mut b,
        &m,
        Role::Player(7),
        &Intent::Order {
            piece: 1,
            order: go_to(700, 550, 250),
        },
    );
    must(&mut b, &m, Role::Master, &Intent::CloseTick);
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(p(550, 550)));
}

/// Desfazer: só o Mestre, só o último evento que ainda vale, desfazer não se desfaz, e o evento do instantâneo
/// pede um instantâneo mais antigo. O desfeito não se aplica sozinho; o estado se refaz pelo histórico.
#[test]
fn undoing() {
    let m = room();
    let start = Board::new(&m, Mode::Pgr);
    let mut b = start.clone();
    let mut log: Vec<Event> = Vec::new();
    let step = |b: &mut Board, log: &mut Vec<Event>, role: Role, intent: Intent| {
        log.extend(must(b, &m, role, &intent));
    };
    assert_eq!(
        undo(&start, &m, Role::Master, &log, 1, None),
        Err(Refusal::NothingToUndo)
    );
    step(
        &mut b,
        &mut log,
        Role::Master,
        Intent::Place {
            piece: 1,
            body: piece(300, 200, Owner::Player(7)),
        },
    );
    let placed = b.clone();
    step(
        &mut b,
        &mut log,
        Role::Player(7),
        Intent::Face {
            piece: 1,
            facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
        },
    );
    assert_eq!(
        validate(
            &b,
            &m,
            Role::Master,
            &Intent::Undo {
                seq: 2,
                until: None
            }
        ),
        Err(Refusal::NeedsHistory)
    );
    assert_eq!(
        validate(
            &b,
            &m,
            Role::Player(7),
            &Intent::Undo {
                seq: 2,
                until: None
            }
        ),
        Err(Refusal::MasterOnly)
    );
    assert_eq!(
        undo(&start, &m, Role::Player(7), &log, 2, None),
        Err(Refusal::MasterOnly)
    );
    assert_eq!(
        undo(&start, &m, Role::Master, &log, 1, None),
        Err(Refusal::NotLast)
    );
    let (ev, back) =
        undo(&start, &m, Role::Master, &log, 2, None).unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(
        ev,
        [Event {
            v: EVENT_VERSION,
            seq: 3,
            kind: EventKind::Reverted { seq: 2 },
        }]
    );
    assert_eq!(back.seq(), 3);
    assert_eq!(back.pieces(), placed.pieces());
    // o desfeito não se aplica sozinho
    let mut alone = b.clone();
    assert_eq!(apply(&mut alone, &m, &ev[0]), Err(ApplyError::NeedsHistory));
    assert_eq!(alone, b);
    log.extend(ev);
    assert_eq!(replay(&start, &m, &log), Ok(back.clone()));
    // desfazer não se desfaz; o último que vale agora é o 1
    assert_eq!(
        undo(&start, &m, Role::Master, &log, 3, None),
        Err(Refusal::UndoUndo)
    );
    assert_eq!(
        undo(&start, &m, Role::Master, &log, 2, None),
        Err(Refusal::NotLast)
    );
    let (ev, empty) =
        undo(&start, &m, Role::Master, &log, 1, None).unwrap_or_else(|why| bad(&format!("{why}")));
    assert!(empty.pieces().is_empty());
    assert_eq!(empty.seq(), 4);
    // o instantâneo depois do evento 1: desfazê-lo pede um mais antigo
    assert_eq!(
        undo(&placed, &m, Role::Master, &log[1..3], 1, None),
        Err(Refusal::OlderBase)
    );
    log.extend(ev);
    assert_eq!(replay(&placed, &m, &log[1..]), Err(ApplyError::OlderBase));
    assert_eq!(
        undo(&start, &m, Role::Master, &log, 1, None),
        Err(Refusal::NothingToUndo)
    );
}

/// O histórico quebrado não se refaz: o número que pula, a versão, o desfeito que não mira o último que vale e o
/// mapa trocado.
#[test]
fn the_broken_history() {
    let m = room();
    let start = Board::new(&m, Mode::Pgr);
    let mut b = start.clone();
    let mut log = must(
        &mut b,
        &m,
        Role::Master,
        &Intent::Place {
            piece: 1,
            body: piece(300, 200, Owner::Player(7)),
        },
    );
    log.extend(must(
        &mut b,
        &m,
        Role::Master,
        &Intent::Place {
            piece: 2,
            body: piece(300, 800, Owner::Player(8)),
        },
    ));
    assert_eq!(replay(&start, &m, &log), Ok(b.clone()));
    let with = |e: Event| [log.clone(), vec![e]].concat();
    let ev = |seq: u64, kind: EventKind| Event {
        v: EVENT_VERSION,
        seq,
        kind,
    };
    assert_eq!(
        replay(&start, &m, &with(ev(4, EventKind::Removed { piece: 1 }))),
        Err(ApplyError::Seq)
    );
    assert_eq!(
        replay(
            &start,
            &m,
            &with(Event {
                v: 2,
                ..ev(3, EventKind::Removed { piece: 1 })
            })
        ),
        Err(ApplyError::Version)
    );
    assert_eq!(
        replay(&start, &m, &with(ev(3, EventKind::Reverted { seq: 1 }))),
        Err(ApplyError::Mismatch)
    );
    assert_eq!(
        replay(&start, &m, &with(ev(3, EventKind::Removed { piece: 9 }))),
        Err(ApplyError::Mismatch)
    );
    let other = map_with(r#"{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true}"#);
    assert_eq!(replay(&start, &other, &log), Err(ApplyError::MapMismatch));
    assert_eq!(
        undo(
            &start,
            &m,
            Role::Master,
            &with(ev(3, EventKind::Reverted { seq: 1 })),
            2,
            None
        ),
        Err(Refusal::BadHistory)
    );
}

/// Desfazer o fechamento do Tick volta ao estado do começo daquele Tick com as ordens pendentes: o instantâneo
/// do começo do Tick mais os eventos dele, sem o fechamento.
#[test]
fn undoing_the_close_restores_the_orders() {
    let m = room();
    let mut b = fighting(&m);
    // o instantâneo do começo do Tick 2, guardado no fechamento do Tick 1
    must(&mut b, &m, Role::Master, &Intent::CloseTick);
    let tick_start = Board::read(&b.encode().unwrap_or_else(|e| bad(&format!("{e}"))), &m)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    let mut log = must(
        &mut b,
        &m,
        Role::Player(7),
        &Intent::Order {
            piece: 1,
            order: go_to(300, 400, 100),
        },
    );
    log.extend(must(
        &mut b,
        &m,
        Role::Master,
        &Intent::Order {
            piece: 3,
            order: Order::Follow {
                target: 1,
                speed: 100,
            },
        },
    ));
    let before_close = b.clone();
    log.extend(must(&mut b, &m, Role::Master, &Intent::CloseTick));
    // a 1 andou 1 m e não chegou, e a 3 continua seguindo a 1
    assert_ne!(b.pieces(), before_close.pieces());
    assert_eq!(b.orders().len(), 2);
    let closed = log.last().map(|e| e.seq).unwrap_or_else(|| bad("evento"));
    let (ev, back) = undo(&tick_start, &m, Role::Master, &log, closed, None)
        .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(ev.len(), 1);
    assert_eq!(ev[0].kind, EventKind::Reverted { seq: closed });
    assert_eq!(back.orders(), before_close.orders());
    assert_eq!(back.orders().len(), 2);
    assert_eq!(back.clock(), before_close.clock());
    assert_eq!(back.pieces(), before_close.pieces());
    assert_eq!(back.doors(), before_close.doors());
    assert_eq!(back.seq(), ev[0].seq);
    // e o Tick fecha de novo do mesmo jeito
    let mut again = back.clone();
    let closed_again = kinds(run(&mut again, &m, Role::Master, &Intent::CloseTick));
    assert_eq!(
        closed_again,
        Ok(log
            .last()
            .map(|e| vec![e.kind.clone()])
            .unwrap_or_else(|| bad("evento")))
    );
    assert_eq!(again.orders(), b.orders());
    assert_eq!(again.pieces(), b.pieces());
    assert_eq!(again.clock(), b.clock());
    assert_eq!(again.doors(), b.doors());
}

/// Os eventos da luta que não casam com o estado não se aplicam, e nada muda: a entrada de peça já no relógio, a
/// repetida e o 1d6 acima de 6, e a ordem de peça fora do relógio ou fora dos limites. E as ordens pendentes
/// entram no hash: outra ordem, outro hash.
#[test]
fn the_fight_events_that_do_not_fit() {
    let m = room();
    let b = fighting(&m);
    let mut out = table(&m);
    must(
        &mut out,
        &m,
        Role::Master,
        &Intent::Place {
            piece: 4,
            body: piece(800, 800, Owner::Master),
        },
    );
    let entering = |piece: u32, roll: u8| Entering {
        piece,
        entry: entry(1, &[(piece, 10)])
            .get(piece)
            .copied()
            .unwrap_or_else(|| bad("entrada")),
        initiative: 10,
        roll,
    };
    let cases = [
        (
            &b,
            EventKind::Entered {
                entries: vec![entering(1, 0)],
            },
        ),
        (&out, EventKind::Entered { entries: vec![] }),
        (
            &out,
            EventKind::Entered {
                entries: vec![entering(4, 0), entering(4, 0)],
            },
        ),
        (
            &out,
            EventKind::Entered {
                entries: vec![entering(4, 7)],
            },
        ),
        (
            &out,
            EventKind::Entered {
                entries: vec![entering(9, 0)],
            },
        ),
        (
            &out,
            EventKind::Ordered {
                piece: 1,
                order: go_to(300, 300, 100),
            },
        ),
        (
            &b,
            EventKind::Ordered {
                piece: 1,
                order: go_to(300, 300, -1),
            },
        ),
    ];
    for (board, kind) in cases {
        let mut after = board.clone();
        let event = Event {
            v: EVENT_VERSION,
            seq: board.seq() + 1,
            kind,
        };
        assert_eq!(
            apply(&mut after, &m, &event),
            Err(ApplyError::Mismatch),
            "{event:?}"
        );
        assert_eq!(after, *board);
    }
    // o hash: sem ordem, com uma, e com outra que muda só o passo
    let with = |speed: i32| {
        let mut x = b.clone();
        must(
            &mut x,
            &m,
            Role::Player(7),
            &Intent::Order {
                piece: 1,
                order: go_to(300, 300, speed),
            },
        );
        x
    };
    let (one, other) = (with(100), with(101));
    assert_eq!(one.seq(), other.seq());
    assert_ne!(one.hash(), other.hash());
    let bare = Board::from_parts(
        one.map(),
        one.seq(),
        one.clock().clone(),
        one.doors().clone(),
        one.pieces().clone(),
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_ne!(one.hash(), bare.hash());
}

/// A mesa com a peça 3 posta em `at`, no vão de uma porta: a comum (muro 1), fechada depois pelo Mestre, ou a secreta
/// (muro 2), aberta sem ninguém a ver e não revelada.
fn in_the_gap(m: &Map, wall: usize, at: Point) -> Board {
    let mut b = Board::new(m, Mode::Pgr);
    let door = |action| Intent::Door {
        piece: None,
        wall,
        action,
    };
    must(&mut b, m, Role::Master, &door(DoorAction::Open));
    let body = piece(at.x(), at.y(), Owner::Player(7));
    must(&mut b, m, Role::Master, &Intent::Place { piece: 3, body });
    if wall == 1 {
        must(&mut b, m, Role::Master, &door(DoorAction::Close));
    }
    assert_eq!(b.doors().get(2).map(|d| d.revealed), Some(false));
    b
}

fn route(b: &Board, to: &[(i32, i32)]) -> Intent {
    let at = b.pieces().get(3).map_or_else(|| bad("peça"), |q| q.pos);
    let to = to.iter().map(|&(x, y)| p(x, y));
    Intent::Move {
        piece: 3,
        route: std::iter::once(at).chain(to).collect(),
        expect: at,
    }
}

// a peça sobre a linha da porta que barra sai para os dois lados, na luta e fora dela, a pedido do Mestre ou do jogador,
// e não volta a cruzar no mesmo caminho; a encostada continua barrada
#[test]
fn the_piece_in_the_gap_of_a_shut_door_gets_out() {
    let m = room();
    for (wall, y) in [(1, 450), (2, 550)] {
        for side in [1, -1] {
            for off in [0, 5, -5, 29] {
                let b = in_the_gap(&m, wall, p(500 + off, y));
                let out = (500 + 90 * side, y);
                for role in [Role::Master, Role::Player(7)] {
                    // a secreta aberta não barra o Mestre fora da luta
                    let again = [out, (500 - 90 * side, y)];
                    let open = wall == 2 && role == Role::Master;
                    let got = run(&mut b.clone(), &m, role, &route(&b, &again));
                    if open {
                        assert!(got.is_ok(), "{got:?}");
                    } else {
                        assert_eq!(got.err(), Some(Refusal::Blocked { segment: 1 }));
                    }
                    let mut b = b.clone();
                    let go = route(&b, &[out]);
                    let events = must(&mut b, &m, role, &go);
                    assert_eq!(events.len(), 1, "{events:?}");
                    assert_eq!(b.pieces().get(3).map(|q| q.pos), Some(p(out.0, out.1)));
                }
                let mut b = b;
                let rolls = vec![(3, 12, 0)];
                must(&mut b, &m, Role::Master, &Intent::Initiative { rolls });
                let order = go_to(out.0, out.1, 250);
                let order = Intent::Order { piece: 3, order };
                must(&mut b, &m, Role::Player(7), &order);
                let events = must(&mut b, &m, Role::Master, &Intent::CloseTick);
                assert_eq!(events.len(), 1, "{events:?}");
                assert_eq!(b.pieces().get(3).map(|q| q.pos), Some(p(out.0, out.1)));
                assert_eq!(b.doors().get(2).map(|d| d.revealed), Some(false));
            }
            // a encostada: 25 do raio e 5 da porta
            let b = in_the_gap(&m, wall, p(500 - 30 * side, y));
            let got = run(
                &mut b.clone(),
                &m,
                Role::Player(7),
                &route(&b, &[(500 + 90 * side, y)]),
            );
            assert_eq!(got.err(), Some(Refusal::Blocked { segment: 0 }));
        }
    }
}

// pôr e reposicionar seguem como eram: ninguém é posto sobre a linha da porta fechada
#[test]
fn nobody_is_put_on_the_line_of_a_shut_door() {
    let m = room();
    let b = in_the_gap(&m, 1, p(500, 450));
    let to = |x| Intent::Reposition {
        piece: 3,
        to: p(x, 450),
    };
    assert!(run(&mut b.clone(), &m, Role::Master, &to(529)).is_err());
    assert!(run(&mut b.clone(), &m, Role::Master, &to(530)).is_ok());
    let body = piece(471, 450, Owner::Master);
    let mut bare = table(&m);
    let put = Intent::Place { piece: 4, body };
    assert!(run(&mut bare, &m, Role::Master, &put).is_err());
}

// a peça do jogador sai do vão e esbarra na escondida: para junto dela, e não onde começou
#[test]
fn who_leaves_the_gap_stops_at_the_hidden_one() {
    let m = room();
    let mut b = in_the_gap(&m, 1, p(500, 450));
    let body = piece(650, 457, Owner::Master);
    must(&mut b, &m, Role::Master, &Intent::Place { piece: 4, body });
    let hide = Intent::Hide {
        piece: 4,
        mark: false,
    };
    must(&mut b, &m, Role::Master, &hide);
    let go = route(&b, &[(700, 463)]);
    let events = must(&mut b, &m, Role::Player(7), &go);
    assert_eq!(events.len(), 2, "{events:?}");
    let end = b.pieces().get(3).map(|q| q.pos.x());
    assert!(end.is_some_and(|x| (590..=600).contains(&x)), "{end:?}");
}

// o grupo não vê o meio do vão da porta em que a peça está, por causa de um muro que a atravessa: a porta continua um
// muro de que ela sai, e não uma porta que ela descobre ao esbarrar
#[test]
fn the_gap_nobody_sees_is_not_a_bump() {
    let across = r#"{"de": [440, 360], "ate": [560, 360], "espessura": 0, "tapa": true}"#;
    // a porta comum de y 300 a 500
    let walls = WALLS.replace("[500, 400]", "[500, 300]");
    let m = map_with(&format!("{walls}, {across}"));
    let mut b = in_the_gap(&m, 1, p(500, 332));
    let go = route(&b, &[(400, 332)]);
    let events = must(&mut b, &m, Role::Player(7), &go);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(b.pieces().get(3).map(|q| q.pos), Some(p(400, 332)));
}
