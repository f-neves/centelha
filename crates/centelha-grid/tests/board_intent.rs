//! As intenções da mesa (ADR 0017, fatia 2): pôr e tirar, andar fora da luta, reposicionar, virar, os eventos do
//! relógio, a ação fora de hora que anda numa intenção só, e a porta. Cada intenção vale pelo papel e pelo dono,
//! a recusa ao jogador não distingue a peça de outro da que não existe nem a porta secreta escondida do muro, e
//! os eventos validados aplicados dão o estado que a validação previu.

use std::collections::BTreeMap;

use centelha_grid::board::{
    ApplyError, Board, Bump, EVENT_VERSION, Event, EventKind, Intent, Owner, Piece, ROUTE_MAX,
    Refusal, Role, apply, validate,
};
use centelha_grid::clock::{
    Action, ActionKind, ById, Clock, ClockEvent, ClockRefusal, Mode, OffBeat, Pace, step,
};
use centelha_grid::door::{DoorAction, DoorRefusal, Doors};
use centelha_grid::ground::Support;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Field;
use centelha_grid::timing::{Timing, TimingPhase};
use centelha_grid::{Dir, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn map_with(regions: &str, walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}{regions}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

/// Uma parede em x = 500, de espessura 10: muro comum (0) de y 0 a 400, porta comum fechada (1) de 400 a 500,
/// porta secreta fechada (2) de 500 a 600, muro comum (3) de 600 a 1000. As duas portas abrem para todos.
const WALLS: &str = r#"{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
    {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
    "secreta": false, "quem_abre": "todos"},
    {"de": [500, 500], "ate": [500, 600], "espessura": 10, "tipo": "porta", "estado": "fechada",
    "secreta": true, "quem_abre": "todos"},
    {"de": [500, 600], "ate": [500, 1000], "espessura": 10, "tapa": true}"#;

fn room() -> Map {
    map_with("", WALLS)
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

/// Valida e aplica; devolve os eventos. O estado depois é o que a validação previu: cada evento aplica.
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

fn place(b: &mut Board, m: &Map, id: u32, body: Piece) {
    run(b, m, Role::Master, &Intent::Place { piece: id, body })
        .unwrap_or_else(|why| bad(&format!("pôr {id}: {why}")));
}

/// A sala com o jogador 7 (peça 1, em (300, 200)), o jogador 8 (peça 2, em (300, 800)) e um NPC (peça 3, em
/// (700, 200)).
fn table(m: &Map) -> Board {
    let mut b = Board::new(m, Mode::Pgr);
    place(&mut b, m, 1, piece(300, 200, Owner::Player(7)));
    place(&mut b, m, 2, piece(300, 800, Owner::Player(8)));
    place(&mut b, m, 3, piece(700, 200, Owner::Master));
    b
}

fn moving(piece: u32, route: &[Point]) -> Intent {
    Intent::Move {
        piece,
        route: route.to_vec(),
        expect: route.first().copied().unwrap_or_else(|| p(0, 0)),
    }
}

fn strike() -> Action {
    Action {
        timing: Timing::new(1, 1, 3).unwrap_or_else(|_| bad("régua")),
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

fn idle_tick(c: &mut Clock) {
    step(
        c,
        &BTreeMap::new(),
        &BTreeMap::new(),
        Field::default(),
        &ById::new(),
    );
}

/// O estado `b` com a peça `id` no relógio, na Recuperação de um ataque de régua 1/1/3.
fn in_recovery(b: &Board, id: u32) -> Board {
    let mut c = b.clock().clone();
    c.join(id);
    c.apply(ClockEvent::Declare {
        piece: id,
        action: strike(),
    })
    .unwrap_or_else(|why| bad(&format!("{why}")));
    idle_tick(&mut c);
    idle_tick(&mut c);
    assert_eq!(c.phase(id), Some(TimingPhase::Recovery));
    Board::from_parts(b.map(), b.seq(), c, b.doors().clone(), b.pieces().clone())
        .unwrap_or_else(|e| bad(&format!("{e}")))
}

/// Pôr e tirar: só o Mestre; o número livre, a peça nos limites e o lugar livre de muro e de peça de pé (a borda
/// encostada vale); tirar tira também do relógio.
#[test]
fn the_master_places_and_removes() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    let one = piece(300, 200, Owner::Player(7));
    let events = run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Place {
            piece: 1,
            body: one,
        },
    );
    assert_eq!(
        events,
        Ok(vec![Event {
            v: EVENT_VERSION,
            seq: 1,
            kind: EventKind::Placed {
                piece: 1,
                body: one,
                hp: None,
                climbing: None
            },
        }])
    );
    assert_eq!(b.seq(), 1);
    assert_eq!(b.pieces().get(1), Some(&one));
    let try_place = |b: &Board, role: Role, id: u32, body: Piece| {
        validate(b, &m, role, &Intent::Place { piece: id, body })
    };
    let two = piece(300, 800, Owner::Player(8));
    assert_eq!(
        try_place(&b, Role::Player(7), 2, two),
        Err(Refusal::MasterOnly)
    );
    assert_eq!(try_place(&b, Role::Master, 1, two), Err(Refusal::Taken));
    for broken in [
        Piece { radius: 0, ..two },
        Piece { reach: -1, ..two },
        Piece { height: 0, ..two },
        Piece {
            pace: Pace {
                run_cm: -1,
                ..two.pace
            },
            ..two
        },
    ] {
        assert_eq!(
            try_place(&b, Role::Master, 2, broken),
            Err(Refusal::BadPiece)
        );
    }
    // o muro 0 tem espessura 10: o centro a 30 do eixo encosta, a 29 entra
    let at = |x, y| Piece {
        pos: p(x, y),
        ..two
    };
    assert!(try_place(&b, Role::Master, 2, at(470, 100)).is_ok());
    assert_eq!(
        try_place(&b, Role::Master, 2, at(471, 100)),
        Err(Refusal::Occupied)
    );
    // a peça 1 de pé: os centros a 50 encostam, a 49 entram
    assert!(try_place(&b, Role::Master, 2, at(350, 200)).is_ok());
    assert_eq!(
        try_place(&b, Role::Master, 2, at(349, 200)),
        Err(Refusal::Occupied)
    );
    // a caída não ocupa
    place(
        &mut b,
        &m,
        5,
        Piece {
            standing: false,
            ..at(300, 500)
        },
    );
    assert!(try_place(&b, Role::Master, 2, at(300, 500)).is_ok());
    // tirar: só o Mestre, a peça que existe, e o relógio perde a peça junto
    let mut b = in_recovery(&b, 1);
    assert_eq!(
        validate(&b, &m, Role::Player(7), &Intent::Remove { piece: 1 }),
        Err(Refusal::MasterOnly)
    );
    assert_eq!(
        validate(&b, &m, Role::Master, &Intent::Remove { piece: 99 }),
        Err(Refusal::UnknownPiece)
    );
    assert!(run(&mut b, &m, Role::Master, &Intent::Remove { piece: 1 }).is_ok());
    assert_eq!(b.pieces().get(1), None);
    assert_eq!(b.clock().phase(1), None);
    // o estado continua inteiro: o instantâneo lê de volta
    let bytes = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(Board::read(&bytes, &m), Ok(b.clone()));
}

/// Para o jogador, a peça de outro e a que não existe dão a mesma recusa, em toda intenção com peça; as do
/// Mestre recusam antes de olhar a peça.
#[test]
fn the_player_cannot_tell_another_piece_from_none() {
    let m = room();
    let b = in_recovery(&table(&m), 2);
    let me = Role::Player(7);
    let intents = |id: u32| {
        let at = b.pieces().get(id).map_or(p(300, 500), |q| q.pos);
        let route = vec![at, p(at.x(), at.y() - 10)];
        vec![
            Intent::Move {
                piece: id,
                route: route.clone(),
                expect: at,
            },
            Intent::Face {
                piece: id,
                facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
            },
            Intent::Declare {
                piece: id,
                action: strike(),
            },
            Intent::GiveUp { piece: id },
            Intent::OffBeat {
                piece: id,
                ticks: 3,
            },
            Intent::OffBeatMove {
                piece: id,
                route,
                expect: at,
                area: false,
            },
            Intent::Door {
                piece: Some(id),
                wall: 1,
                action: DoorAction::Open,
            },
        ]
    };
    for (theirs, none) in intents(2).iter().zip(intents(99).iter()) {
        assert_eq!(validate(&b, &m, me, theirs), Err(Refusal::NotYours));
        assert_eq!(validate(&b, &m, me, none), Err(Refusal::NotYours));
    }
    for id in [1, 2, 99] {
        for intent in [
            Intent::Remove { piece: id },
            Intent::Reposition {
                piece: id,
                to: p(300, 300),
            },
            Intent::Delay {
                piece: id,
                ticks: 1,
            },
            Intent::Dropped { piece: id },
            Intent::NoTarget { piece: id },
            Intent::Fall { piece: id, rest: 2 },
        ] {
            assert_eq!(validate(&b, &m, me, &intent), Err(Refusal::MasterOnly));
        }
    }
    // a peça dele, sim; e sem peça, a porta pede uma
    assert!(validate(&b, &m, me, &moving(1, &[p(300, 200), p(300, 300)])).is_ok());
    assert_eq!(
        validate(
            &b,
            &m,
            me,
            &Intent::Door {
                piece: None,
                wall: 1,
                action: DoorAction::Open,
            }
        ),
        Err(Refusal::NeedsPiece)
    );
    assert_eq!(
        Refusal::NotYours.to_string(),
        "esta peça não é sua",
        "a frase não diz se a peça existe"
    );
}

/// Andar fora da luta: o caminho medido, a posição que o cliente viu, a rota bem formada, os muros com as portas
/// de agora, as peças de pé (a caída não barra), e a peça no relógio não anda livre.
#[test]
fn moving_out_of_combat() {
    let m = room();
    let mut b = table(&m);
    let me = Role::Player(7);
    let events = run(&mut b, &m, me, &moving(1, &[p(300, 200), p(300, 300)]));
    assert_eq!(
        events,
        Ok(vec![Event {
            v: EVENT_VERSION,
            seq: 4,
            kind: EventKind::Moved {
                piece: 1,
                path: vec![p(300, 200), p(300, 300)],
                cost: 100_000,
                hold: None
            },
        }])
    );
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(p(300, 300)));
    // o cliente viu a peça onde ela estava
    assert_eq!(
        validate(&b, &m, me, &moving(1, &[p(300, 200), p(300, 250)])),
        Err(Refusal::Moved)
    );
    // a rota começa na peça e tem de 2 a ROUTE_MAX pontos
    let at = p(300, 300);
    for route in [
        vec![at],
        vec![p(300, 301), p(300, 350)],
        vec![at; ROUTE_MAX + 1],
    ] {
        assert_eq!(
            validate(
                &b,
                &m,
                me,
                &Intent::Move {
                    piece: 1,
                    route,
                    expect: at,
                }
            ),
            Err(Refusal::BadRoute)
        );
    }
    assert!(validate(&b, &m, me, &moving(1, &vec![at; ROUTE_MAX])).is_ok());
    // o muro comum barra; a porta fechada barra, aberta não
    assert_eq!(
        validate(&b, &m, me, &moving(1, &[at, p(300, 350), p(700, 350)])),
        Err(Refusal::Blocked { segment: 1 })
    );
    let through_door = [at, p(300, 450), p(700, 450)];
    assert_eq!(
        validate(&b, &m, me, &moving(1, &through_door)),
        Err(Refusal::Blocked { segment: 1 })
    );
    run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Door {
            piece: None,
            wall: 1,
            action: DoorAction::Open,
        },
    )
    .unwrap_or_else(|why| bad(&format!("{why}")));
    assert!(validate(&b, &m, me, &moving(1, &through_door)).is_ok());
    // a peça de pé do outro lado barra, a caída não
    let past_two = [at, p(300, 900)];
    let mut foe = Board::new(&m, Mode::Pgr);
    place(&mut foe, &m, 1, piece(300, 300, Owner::Player(7)));
    place(&mut foe, &m, 2, piece(300, 800, Owner::Master));
    assert_eq!(
        validate(&foe, &m, me, &moving(1, &past_two)),
        Err(Refusal::Blocked { segment: 0 })
    );
    let lying = Piece {
        standing: false,
        ..piece(300, 800, Owner::Master)
    };
    let mut fallen = Board::new(&m, Mode::Pgr);
    place(&mut fallen, &m, 1, piece(300, 300, Owner::Player(7)));
    place(&mut fallen, &m, 2, lying);
    assert!(validate(&fallen, &m, me, &moving(1, &past_two)).is_ok());
    // no relógio, a peça anda pela ordem do Tick
    let fighting = in_recovery(&b, 1);
    assert_eq!(
        validate(&fighting, &m, me, &moving(1, &[at, p(300, 350)])),
        Err(Refusal::InCombat)
    );
    assert_eq!(
        Refusal::InCombat.to_string(),
        "na luta, a peça anda pela ordem do Tick"
    );
}

/// O custo do caminho é o do Tick: o terreno difícil em dobro e o degrau subido (2 cm de passo por cm, no
/// bípede); o degrau alto demais recusa.
#[test]
fn the_cost_and_the_climb() {
    let regions = r#", {"tipo": "terreno-dificil", "pontos": [[0, 0], [200, 0], [200, 1000], [0, 1000]]},
        {"tipo": "piso", "altura": 10, "pontos": [[0, 600], [400, 600], [400, 700], [0, 700]]},
        {"tipo": "piso", "altura": 150, "pontos": [[0, 800], [400, 800], [400, 1000], [0, 1000]]},
        {"tipo": "piso", "rampa": {"de": [600, 100, 40], "ate": [1000, 100, 0]},
        "pontos": [[600, 0], [1000, 0], [1000, 200], [600, 200]]}"#;
    let m = map_with(regions, WALLS);
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(300, 100, Owner::Master));
    // 100 cm no plano e 100 no difícil
    let cost = |b: &Board, route: &[Point]| match validate(b, &m, Role::Master, &moving(1, route)) {
        Ok(e) => match e.first().map(|e| &e.kind) {
            Some(EventKind::Moved { cost, .. }) => Ok(*cost),
            _ => bad("movida"),
        },
        Err(r) => Err(r),
    };
    assert_eq!(cost(&b, &[p(300, 100), p(200, 100)]), Ok(100_000));
    assert_eq!(
        cost(&b, &[p(300, 100), p(200, 100), p(100, 100)]),
        Ok(300_000)
    );
    // o degrau de 10: 100 cm andados e 20 cm de passo pela subida
    assert_eq!(cost(&b, &[p(300, 550), p(300, 650)]).ok(), None);
    run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Reposition {
            piece: 1,
            to: p(300, 550),
        },
    )
    .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(cost(&b, &[p(300, 550), p(300, 650)]), Ok(120_000));
    // descer não custa
    assert_eq!(
        cost(&b, &[p(300, 550), p(300, 650), p(300, 750)]),
        Ok(220_000)
    );
    // a rampa que desce 20 cm em 2 m devolve 0,25 cm de passo por cm descido; subir por ela custa 2 por cm
    place(&mut b, &m, 2, piece(700, 100, Owner::Master));
    let ramp = |b: &Board, route: &[Point]| match validate(b, &m, Role::Master, &moving(2, route)) {
        Ok(e) => match e.first().map(|e| &e.kind) {
            Some(EventKind::Moved { cost, .. }) => Ok(*cost),
            _ => bad("movida"),
        },
        Err(r) => Err(r),
    };
    assert_eq!(ramp(&b, &[p(700, 100), p(900, 100)]), Ok(195_000));
    assert_eq!(ramp(&b, &[p(700, 100), p(600, 100)]), Ok(120_000));
    // o degrau de 150 é alto demais
    assert!(matches!(
        cost(&b, &[p(300, 550), p(300, 750), p(300, 850)]),
        Err(Refusal::Climb(c)) if c.segment == 1
    ));
}

/// O Mestre põe a peça noutro lugar sem caminho: o destino livre de muro e de peça de pé, e o tempo da peça no
/// relógio fica como estava.
#[test]
fn the_master_repositions() {
    let m = room();
    let b = in_recovery(&table(&m), 1);
    let to = |x, y| Intent::Reposition {
        piece: 1,
        to: p(x, y),
    };
    // atrás do muro, sem caminho
    let mut moved = b.clone();
    let events = run(&mut moved, &m, Role::Master, &to(800, 300));
    assert_eq!(
        events.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>()),
        Ok(vec![EventKind::Repositioned {
            piece: 1,
            to: p(800, 300),
            hold: None
        }])
    );
    assert_eq!(moved.pieces().get(1).map(|q| q.pos), Some(p(800, 300)));
    assert_eq!(moved.clock(), b.clock(), "o relógio não muda");
    assert_eq!(
        moved.pieces().get(1).map(|q| q.facing),
        b.pieces().get(1).map(|q| q.facing),
        "a direção não muda"
    );
    // no próprio lugar, a peça não se barra
    assert!(validate(&b, &m, Role::Master, &to(310, 200)).is_ok());
    // dentro do muro, em cima da peça 3 de pé
    assert_eq!(
        validate(&b, &m, Role::Master, &to(480, 300)),
        Err(Refusal::Occupied)
    );
    assert_eq!(
        validate(&b, &m, Role::Master, &to(660, 200)),
        Err(Refusal::Occupied)
    );
    assert_eq!(
        validate(
            &b,
            &m,
            Role::Master,
            &Intent::Reposition {
                piece: 99,
                to: p(300, 300),
            }
        ),
        Err(Refusal::UnknownPiece)
    );
}

/// Virar: o dono ou o Mestre.
#[test]
fn facing() {
    let m = room();
    let mut b = table(&m);
    let up = Dir::new(0, -3).unwrap_or_else(|_| bad("direção"));
    for (role, id) in [(Role::Player(7), 1), (Role::Master, 2), (Role::Master, 3)] {
        assert!(
            run(
                &mut b,
                &m,
                role,
                &Intent::Face {
                    piece: id,
                    facing: up
                }
            )
            .is_ok()
        );
        assert_eq!(b.pieces().get(id).map(|q| q.facing), Some(up));
    }
}

/// Os eventos do relógio passam pelo relógio: a recusa dele volta, e o aceito vira o evento `relogio`. O
/// jogador declara, desiste e paga a ação fora de hora com as peças dele; o espelho, o limiar, o sem alvo e a
/// queda são do Mestre.
#[test]
fn the_clock_events() {
    let m = room();
    let b = in_recovery(&table(&m), 1);
    let me = Role::Player(7);
    // na Recuperação não se declara
    assert_eq!(
        validate(
            &b,
            &m,
            me,
            &Intent::Declare {
                piece: 1,
                action: strike(),
            }
        ),
        Err(Refusal::Clock(ClockRefusal::Busy(TimingPhase::Recovery)))
    );
    // fora do relógio, o relógio não conhece a peça
    assert_eq!(
        validate(&b, &m, Role::Master, &Intent::GiveUp { piece: 3 }),
        Err(Refusal::Clock(ClockRefusal::UnknownPiece))
    );
    let mut paid = b.clone();
    let events = run(&mut paid, &m, me, &Intent::OffBeat { piece: 1, ticks: 3 });
    assert_eq!(
        events.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>()),
        Ok(vec![EventKind::Clock(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::Other { ticks: 3 },
        })])
    );
    assert_eq!(paid.clock().debt(1), Some(3));
    for (intent, event) in [
        (
            Intent::Delay { piece: 1, ticks: 2 },
            ClockEvent::Delay { piece: 1, ticks: 2 },
        ),
        (
            Intent::Fall { piece: 1, rest: 2 },
            ClockEvent::Fall { piece: 1, rest: 2 },
        ),
        (
            Intent::Dropped { piece: 1 },
            ClockEvent::Dropped { piece: 1 },
        ),
        (
            Intent::NoTarget { piece: 1 },
            ClockEvent::NoTarget { piece: 1 },
        ),
        (Intent::GiveUp { piece: 1 }, ClockEvent::GiveUp { piece: 1 }),
    ] {
        let mut c = b.clock().clone();
        let expected = c.apply(event).map_err(Refusal::Clock);
        let got = validate(&b, &m, Role::Master, &intent)
            .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
        assert_eq!(got, expected.map(|()| vec![EventKind::Clock(event)]));
    }
}

/// A ação fora de hora que anda contra a escondida (ADR 0018, item 11, fatia c2): a `movida` cortada e o
/// `esbarrou`, e o relógio cobra a rota pedida, não a cortada. Sem a escondida (o mundo A), as recusas são as
/// mesmas e o relógio cobra o mesmo.
#[test]
fn the_off_beat_move_stops_at_the_hidden() {
    let m = room();
    let a = in_recovery(&table(&m), 1);
    let mut b = a.clone();
    for intent in [
        Intent::Place {
            piece: 9,
            body: piece(300, 400, Owner::Master),
        },
        Intent::Hide {
            piece: 9,
            mark: false,
        },
    ] {
        run(&mut b, &m, Role::Master, &intent).unwrap_or_else(|why| bad(&format!("{why}")));
    }
    let me = Role::Player(7);
    let walk = |route: &[Point]| Intent::OffBeatMove {
        piece: 1,
        route: route.to_vec(),
        expect: p(300, 200),
        area: false,
    };
    let kinds = |board: &Board, intent: &Intent| {
        validate(board, &m, me, intent).map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    let down = walk(&[p(300, 200), p(300, 480)]);
    let paid = EventKind::Clock(ClockEvent::OffBeat {
        piece: 1,
        what: OffBeat::Move { cm: 280 },
    });
    assert_eq!(
        kinds(&a, &down),
        Ok(vec![
            paid.clone(),
            EventKind::Moved {
                piece: 1,
                path: vec![p(300, 200), p(300, 480)],
                cost: 280_000,
                hold: None
            },
        ])
    );
    assert_eq!(
        kinds(&b, &down),
        Ok(vec![
            paid,
            EventKind::Moved {
                piece: 1,
                path: vec![p(300, 200), p(300, 348)],
                cost: 148_000,
                hold: None
            },
            EventKind::Bumped {
                piece: 1,
                into: Bump::Piece(9),
                pos: p(300, 348),
            },
        ])
    );
    // aplicado: a peça para junto dela (a 1,5 cm ou mais de encostar, a folga do que o jogador não vê), e a dívida
    // é a da rota pedida (280 cm são 3 metros começados)
    let mut after = b.clone();
    run(&mut after, &m, me, &down).unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(after.pieces().get(1).map(|q| q.pos), Some(p(300, 348)));
    let mut whole = a.clone();
    run(&mut whole, &m, me, &down).unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(after.clock().debt(1), whole.clock().debt(1));
    assert_eq!(after.clock().debt(1), Some(3));
    // as recusas: a rota pelo muro e a segunda fora de hora, iguais nos dois mundos
    let into_wall = walk(&[p(300, 200), p(700, 200)]);
    assert_eq!(kinds(&a, &into_wall), kinds(&b, &into_wall));
    assert!(kinds(&b, &into_wall).is_err());
    let again = Intent::OffBeatMove {
        piece: 1,
        route: vec![p(300, 350), p(300, 300)],
        expect: p(300, 350),
        area: false,
    };
    let second = kinds(&after, &again);
    assert!(second.is_err());
    let mut whole_here = whole.clone();
    run(
        &mut whole_here,
        &m,
        Role::Master,
        &Intent::Reposition {
            piece: 1,
            to: p(300, 350),
        },
    )
    .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(second, kinds(&whole_here, &again));
}
/// A ação fora de hora que anda é uma intenção só: o relógio cobra o custo da rota em centímetros começados e a
/// peça anda, ou nada acontece; a recusa do relógio vem antes da do caminho.
#[test]
fn the_off_beat_move_is_one_intent() {
    let m = room();
    let b = in_recovery(&table(&m), 1);
    let me = Role::Player(7);
    let walk = |route: &[Point], area: bool| Intent::OffBeatMove {
        piece: 1,
        route: route.to_vec(),
        expect: p(300, 200),
        area,
    };
    let mut moved = b.clone();
    let events = run(
        &mut moved,
        &m,
        me,
        &walk(&[p(300, 200), p(300, 301)], false),
    );
    assert_eq!(
        events,
        Ok(vec![
            Event {
                v: EVENT_VERSION,
                seq: 4,
                kind: EventKind::Clock(ClockEvent::OffBeat {
                    piece: 1,
                    what: OffBeat::Move { cm: 101 },
                }),
            },
            Event {
                v: EVENT_VERSION,
                seq: 5,
                kind: EventKind::Moved {
                    piece: 1,
                    path: vec![p(300, 200), p(300, 301)],
                    cost: 101_000,
                    hold: None
                },
            },
        ])
    );
    assert_eq!(moved.pieces().get(1).map(|q| q.pos), Some(p(300, 301)));
    assert_eq!(
        moved.clock().debt(1),
        Some(2),
        "101 cm são 2 metros começados"
    );
    // o desvio de área
    let mut dodged = b.clone();
    let events = run(
        &mut dodged,
        &m,
        me,
        &walk(&[p(300, 200), p(300, 250)], true),
    );
    assert_eq!(
        events.map(|e| e.first().map(|e| e.kind.clone())),
        Ok(Some(EventKind::Clock(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 50 },
        })))
    );
    // o custo quebrado sobe para o centímetro começado: 14,142 cm são 15
    assert_eq!(
        validate(&b, &m, me, &walk(&[p(300, 200), p(310, 210)], true))
            .map(|e| e.first().map(|e| e.kind.clone())),
        Ok(Some(EventKind::Clock(ClockEvent::OffBeat {
            piece: 1,
            what: OffBeat::AreaDodge { cm: 15 },
        })))
    );
    // a segunda ação fora de hora da mesma ação: o relógio recusa antes do caminho que bate no muro
    let into_wall = [p(300, 301), p(700, 301)];
    let again = Intent::OffBeatMove {
        piece: 1,
        route: into_wall.to_vec(),
        expect: p(300, 301),
        area: false,
    };
    assert_eq!(
        validate(&moved, &m, me, &again),
        Err(Refusal::Clock(ClockRefusal::OneOffBeatPerAction))
    );
    // com o relógio livre, o caminho recusa, e nada se paga
    let blocked = Intent::OffBeatMove {
        piece: 1,
        route: vec![p(300, 200), p(700, 200)],
        expect: p(300, 200),
        area: false,
    };
    assert_eq!(
        validate(&b, &m, me, &blocked),
        Err(Refusal::Blocked { segment: 0 })
    );
    // a posição vista conta depois do relógio
    assert_eq!(
        validate(
            &b,
            &m,
            me,
            &Intent::OffBeatMove {
                piece: 1,
                route: vec![p(300, 210), p(300, 250)],
                expect: p(300, 210),
                area: false,
            }
        ),
        Err(Refusal::Moved)
    );
    // fora do relógio, a peça não paga
    assert_eq!(
        validate(
            &b,
            &m,
            Role::Master,
            &Intent::OffBeatMove {
                piece: 3,
                route: vec![p(700, 200), p(700, 250)],
                expect: p(700, 200),
                area: false,
            }
        ),
        Err(Refusal::Clock(ClockRefusal::UnknownPiece))
    );
}

/// A porta pela mesa: a recusa da porta que não lê o estado, depois o alcance da peça, depois a do estado (já aberta,
/// já fechada, ADR 0018, item 11), depois a ação; o Mestre pelo
/// controle não precisa alcançar; o NPC age como peça do Mestre.
#[test]
fn the_door_through_the_table() {
    let m = room();
    let mut b = table(&m);
    let me = Role::Player(7);
    let open = |piece: Option<u32>, wall: usize| Intent::Door {
        piece,
        wall,
        action: DoorAction::Open,
    };
    // longe da porta 1 (o centro a 445 de x = 500)
    assert_eq!(validate(&b, &m, me, &open(Some(1), 1)), Err(Refusal::Reach));
    // perto: a borda a 68 da borda do vão, o toque de quem tem 1,70 m (a arma alcança 100 e não conta)
    run(&mut b, &m, me, &moving(1, &[p(300, 200), p(402, 450)]))
        .unwrap_or_else(|why| bad(&format!("{why}")));
    let events = run(&mut b, &m, me, &open(Some(1), 1));
    assert_eq!(
        events.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>()),
        Ok(vec![EventKind::Door {
            wall: 1,
            state: DoorState::Open,
            revealed: false,
            told: None,
        }])
    );
    assert_eq!(b.doors().get(1).map(|d| d.state), Some(DoorState::Open));
    // já aberta: de longe, o alcance (a recusa não diz como está a porta); de perto, a da porta
    assert_eq!(
        validate(&b, &m, Role::Player(8), &open(Some(2), 1)),
        Err(Refusal::Reach)
    );
    assert_eq!(
        validate(&b, &m, me, &open(Some(1), 1)),
        Err(Refusal::Door(DoorRefusal::AlreadyOpen))
    );
    // o Mestre fecha pelo controle, de onde for
    assert!(
        run(
            &mut b,
            &m,
            Role::Master,
            &Intent::Door {
                piece: None,
                wall: 1,
                action: DoorAction::Close,
            }
        )
        .is_ok()
    );
    // o NPC precisa alcançar
    assert_eq!(
        validate(&b, &m, Role::Master, &open(Some(3), 1)),
        Err(Refusal::Reach)
    );
    // a revelação é só do Mestre pelo controle
    assert_eq!(
        validate(
            &b,
            &m,
            Role::Master,
            &Intent::Door {
                piece: Some(3),
                wall: 2,
                action: DoorAction::Reveal,
            }
        ),
        Err(Refusal::Door(DoorRefusal::MasterReveals))
    );
}

/// Para o jogador, a porta secreta escondida é o muro comum: na porta (a mesma recusa, de perto e de longe) e no
/// caminho (aberta pelo Mestre longe da vista, ela barra como muro); para o Mestre, ela é porta. Revelada, o
/// jogador a vê.
#[test]
fn the_hidden_secret_is_a_wall_for_the_player() {
    let m = room();
    // o Mestre abre a secreta antes das peças de jogador: ninguém vê, e ela segue escondida
    let mut b = Board::new(&m, Mode::Pgr);
    run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Door {
            piece: None,
            wall: 2,
            action: DoorAction::Open,
        },
    )
    .unwrap_or_else(|why| bad(&format!("{why}")));
    assert_eq!(
        b.doors().get(2).map(|d| (d.state, d.revealed)),
        Some((DoorState::Open, false))
    );
    place(&mut b, &m, 1, piece(440, 550, Owner::Player(7)));
    place(&mut b, &m, 2, piece(440, 700, Owner::Player(8)));
    place(&mut b, &m, 3, piece(560, 550, Owner::Master));
    let me = Role::Player(7);
    // na porta: a secreta escondida e o muro comum dão a mesma recusa
    let act = |piece: u32, wall: usize, action: DoorAction| Intent::Door {
        piece: Some(piece),
        wall,
        action,
    };
    for action in [DoorAction::Open, DoorAction::Close, DoorAction::Reveal] {
        assert_eq!(
            validate(&b, &m, me, &act(1, 2, action)),
            validate(&b, &m, me, &act(1, 3, action))
        );
        assert_eq!(
            validate(&b, &m, me, &act(1, 2, action)),
            Err(Refusal::Door(DoorRefusal::NotAnOpening))
        );
    }
    // no caminho: atravessar a secreta aberta e escondida recusa como atravessar o muro comum
    let through_secret = moving(1, &[p(440, 550), p(509, 550)]);
    let through_wall = moving(2, &[p(440, 700), p(509, 700)]);
    assert_eq!(
        validate(&b, &m, me, &through_secret),
        Err(Refusal::Blocked { segment: 0 })
    );
    assert_eq!(
        validate(&b, &m, Role::Player(8), &through_wall),
        Err(Refusal::Blocked { segment: 0 })
    );
    // a mesma variante e a mesma frase
    let secret = validate(&b, &m, me, &through_secret);
    let wall = validate(&b, &m, Role::Player(8), &through_wall);
    assert_eq!(secret, wall);
    assert_eq!(
        secret.map_err(|r| r.to_string()),
        wall.map_err(|r| r.to_string())
    );
    // o Mestre anda o NPC pela secreta aberta
    assert!(
        validate(
            &b,
            &m,
            Role::Master,
            &moving(3, &[p(560, 550), p(491, 550)])
        )
        .is_ok()
    );
    // o Mestre andando a peça do jogador também passa: ele vê a porta
    assert!(validate(&b, &m, Role::Master, &through_secret).is_ok());
    // revelada, o jogador passa e age nela
    run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Door {
            piece: None,
            wall: 2,
            action: DoorAction::Reveal,
        },
    )
    .unwrap_or_else(|why| bad(&format!("{why}")));
    assert!(validate(&b, &m, me, &through_secret).is_ok());
    assert!(validate(&b, &m, me, &act(1, 2, DoorAction::Close)).is_ok());
}

/// A secreta aberta à vista de uma peça de jogador fica revelada, e o evento diz que revelou.
#[test]
fn opening_in_sight_reveals() {
    let m = room();
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 3, piece(560, 550, Owner::Master));
    place(&mut b, &m, 1, piece(700, 800, Owner::Player(7)));
    let events = run(
        &mut b,
        &m,
        Role::Master,
        &Intent::Door {
            piece: Some(3),
            wall: 2,
            action: DoorAction::Open,
        },
    );
    assert_eq!(
        events.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>()),
        Ok(vec![EventKind::Door {
            wall: 2,
            state: DoorState::Open,
            revealed: true,
            told: None,
        }])
    );
    assert_eq!(b.doors().get(2).map(|d| d.revealed), Some(true));
    // a peça do Mestre à vista não revela: os vigias são as peças de jogador
    let mut alone = Board::new(&m, Mode::Pgr);
    place(&mut alone, &m, 3, piece(560, 550, Owner::Master));
    let events = run(
        &mut alone,
        &m,
        Role::Master,
        &Intent::Door {
            piece: Some(3),
            wall: 2,
            action: DoorAction::Open,
        },
    );
    assert_eq!(
        events.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>()),
        Ok(vec![EventKind::Door {
            wall: 2,
            state: DoorState::Open,
            revealed: false,
            told: None,
        }])
    );
}

/// A peça caída alcança a porta do chão: a altura dela é a menor medida entre o diâmetro e a altura (leitura).
/// Com o vão de 150 a 300, de pé a folga vertical é 0, e caída é 100.
#[test]
fn the_lying_piece_reaches_from_the_floor() {
    let m = map_with(
        "",
        &WALLS.replace(
            r#""secreta": false, "quem_abre": "todos"}"#,
            r#""secreta": false, "quem_abre": "todos", "base": 150, "topo": 300}"#,
        ),
    );
    let open = Intent::Door {
        piece: Some(1),
        wall: 1,
        action: DoorAction::Open,
    };
    // a borda a 25 da borda do vão, alcance 100
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(445, 450, Owner::Player(7)));
    assert!(validate(&b, &m, Role::Player(7), &open).is_ok());
    let mut lying = Board::new(&m, Mode::Pgr);
    place(
        &mut lying,
        &m,
        1,
        Piece {
            standing: false,
            ..piece(445, 450, Owner::Player(7))
        },
    );
    assert_eq!(
        validate(&lying, &m, Role::Player(7), &open),
        Err(Refusal::Reach)
    );
}

/// O alcance da porta é só o do corpo (resposta do autor, 23/12/2026): 2/5 da altura de pé no bípede, também caído, seja qual
/// for a arma; nos
/// outros apoios, o alcance da peça. O evento gravado antes dessa regra se aplica igual, porque só a intenção confere.
#[test]
fn the_door_is_reached_by_the_body() {
    let m = room();
    let open = Intent::Door {
        piece: Some(1),
        wall: 1,
        action: DoorAction::Open,
    };
    let at = |gap: i32, body: Piece| {
        let mut b = Board::new(&m, Mode::Pgr);
        let pos = p(500 - 5 - body.radius - gap, 450);
        place(&mut b, &m, 1, Piece { pos, ..body });
        let answer = validate(&b, &m, Role::Player(7), &open);
        (b, answer)
    };
    let me = piece(300, 450, Owner::Player(7));
    let reaches = |gap, body| match at(gap, body).1 {
        Ok(_) => true,
        Err(Refusal::Reach) => false,
        Err(why) => bad(&format!("{why}")),
    };
    for reach in [0, 100, 300] {
        let armed = Piece { reach, ..me };
        assert!(reaches(68, armed) && !reaches(69, armed), "{reach}");
    }
    // caída, o mesmo: a altura que conta é a de pé, e não a do corpo no chão
    let lying = Piece {
        standing: false,
        ..me
    };
    assert!(reaches(68, lying) && !reaches(69, lying));
    for support in [Support::Quadruped, Support::Other] {
        let beast = Piece {
            support,
            reach: 47,
            ..me
        };
        assert!(reaches(47, beast) && !reaches(48, beast), "{support:?}");
    }
    // o gravado com o alcance de antes
    let (mut b, answer) = at(100, me);
    assert_eq!(answer, Err(Refusal::Reach));
    let old = Event {
        v: 1,
        seq: b.seq() + 1,
        kind: EventKind::Door {
            wall: 1,
            state: DoorState::Open,
            revealed: false,
            told: None,
        },
    };
    assert!(apply(&mut b, &m, &old).is_ok());
    assert_eq!(b.doors().get(1).map(|d| d.state), Some(DoorState::Open));
}

/// O tabuleiro tem teto de peças: a validação recusa a peça a mais, e o evento dela não se aplica.
#[test]
fn the_board_is_full() {
    let m = room();
    let pieces: ById<Piece> = (0..1024_u32)
        .map(|i| {
            (
                i,
                piece(
                    10 + (i % 32) as i32 * 30,
                    10 + (i / 32) as i32 * 30,
                    Owner::Master,
                ),
            )
        })
        .collect();
    let b = Board::from_parts(
        Board::map_hash(&m),
        0,
        Clock::new(Mode::Pgr),
        Doors::new(&m),
        pieces,
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let more = Piece {
        standing: false,
        ..piece(990, 990, Owner::Master)
    };
    assert_eq!(
        validate(
            &b,
            &m,
            Role::Master,
            &Intent::Place {
                piece: 5000,
                body: more,
            }
        ),
        Err(Refusal::TooMany)
    );
    let mut after = b.clone();
    assert_eq!(
        apply(
            &mut after,
            &m,
            &Event {
                v: EVENT_VERSION,
                seq: 1,
                kind: EventKind::Placed {
                    piece: 5000,
                    body: more,
                    hp: None,
                    climbing: None
                },
            }
        ),
        Err(ApplyError::Mismatch)
    );
}

/// O evento que não casa com o estado não se aplica, e nada muda: a versão, o número, o mapa, a peça, o caminho
/// que não começa nela, o relógio que recusa e a revelação de porta que não é secreta.
#[test]
fn the_event_that_does_not_fit() {
    let m = room();
    let b = table(&m);
    let ev = |seq: u64, kind: EventKind| Event {
        v: EVENT_VERSION,
        seq,
        kind,
    };
    let next = b.seq() + 1;
    let face = EventKind::Faced {
        piece: 1,
        facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
    };
    let other = map_with(
        "",
        r#"{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true}"#,
    );
    let cases = [
        (
            &m,
            Event {
                v: EVENT_VERSION + 1,
                ..ev(next, face.clone())
            },
            ApplyError::Version,
        ),
        (&m, ev(next + 1, face.clone()), ApplyError::Seq),
        (&m, ev(b.seq(), face.clone()), ApplyError::Seq),
        (&other, ev(next, face), ApplyError::MapMismatch),
        (
            &m,
            ev(
                next,
                EventKind::Faced {
                    piece: 99,
                    facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
                },
            ),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(
                next,
                EventKind::Placed {
                    piece: 1,
                    body: piece(300, 500, Owner::Master),
                    hp: None,
                    climbing: None,
                },
            ),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(
                next,
                EventKind::Placed {
                    piece: 9,
                    body: Piece {
                        radius: 0,
                        ..piece(300, 500, Owner::Master)
                    },
                    hp: None,
                    climbing: None,
                },
            ),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(next, EventKind::Removed { piece: 99 }),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(
                next,
                EventKind::Moved {
                    piece: 1,
                    path: vec![p(301, 200), p(300, 300)],
                    cost: 0,
                    hold: None,
                },
            ),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(
                next,
                EventKind::Moved {
                    piece: 1,
                    path: vec![p(300, 200)],
                    cost: 0,
                    hold: None,
                },
            ),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(
                next,
                EventKind::Repositioned {
                    piece: 99,
                    to: p(300, 300),
                    hold: None,
                },
            ),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(next, EventKind::Clock(ClockEvent::GiveUp { piece: 1 })),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(
                next,
                EventKind::Door {
                    wall: 1,
                    state: DoorState::Open,
                    revealed: true,
                    told: None,
                },
            ),
            ApplyError::Mismatch,
        ),
        (
            &m,
            ev(
                next,
                EventKind::Door {
                    wall: 0,
                    state: DoorState::Open,
                    revealed: false,
                    told: None,
                },
            ),
            ApplyError::Mismatch,
        ),
    ];
    for (map, event, why) in cases {
        let mut after = b.clone();
        assert_eq!(apply(&mut after, map, &event), Err(why), "{event:?}");
        assert_eq!(after, b, "nada muda: {event:?}");
    }
    // o mapa trocado também na validação
    assert_eq!(
        validate(&b, &other, Role::Master, &Intent::Remove { piece: 1 }),
        Err(Refusal::MapMismatch)
    );
}

/// Esconder e mostrar (ADR 0018, fatia d2): só o Mestre, só peça do Mestre, sem evento sem efeito; os eventos são
/// da versão 2, entram no hash e no instantâneo, e a peça retirada sai das escondidas.
#[test]
fn the_hide_and_the_show() {
    let m = room();
    let mut b = table(&m);
    let hide = |piece, mark| Intent::Hide { piece, mark };
    let refused = |b: &mut Board, role, intent: &Intent| run(b, &m, role, intent).err();
    assert_eq!(
        refused(&mut b, Role::Player(7), &hide(3, true)),
        Some(Refusal::MasterOnly)
    );
    assert_eq!(
        refused(&mut b, Role::Master, &hide(1, true)),
        Some(Refusal::PlayerPiece)
    );
    assert_eq!(
        refused(&mut b, Role::Master, &hide(9, true)),
        Some(Refusal::UnknownPiece)
    );
    assert_eq!(
        refused(&mut b, Role::Master, &Intent::Show { piece: 3 }),
        Some(Refusal::NotHidden)
    );
    let shown = b.hash();
    let events =
        run(&mut b, &m, Role::Master, &hide(3, true)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        events,
        vec![Event {
            v: 2,
            seq: 4,
            kind: EventKind::Hidden {
                piece: 3,
                mark: true
            }
        }]
    );
    assert_eq!(b.hidden().get(3), Some(&true));
    assert_ne!(b.hash(), shown);
    let bytes = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(Board::decode(&bytes), Ok(b.clone()));
    assert_eq!(
        refused(&mut b, Role::Master, &hide(3, false)),
        Some(Refusal::AlreadyHidden)
    );
    // o evento com a versão errada, e o que esconde peça de jogador, não se aplicam
    let mut other = b.clone();
    let wrong = |v, piece| Event {
        v,
        seq: 5,
        kind: EventKind::Hidden { piece, mark: false },
    };
    assert_eq!(
        apply(&mut other, &m, &wrong(EVENT_VERSION, 2)),
        Err(ApplyError::Version)
    );
    assert_eq!(
        apply(&mut other, &m, &wrong(2, 1)),
        Err(ApplyError::Mismatch)
    );
    assert_eq!(
        apply(&mut other, &m, &wrong(2, 3)),
        Err(ApplyError::Mismatch)
    );
    assert_eq!(other, b);
    // mostrar e esconder de novo; a retirada tira das escondidas
    let events = run(&mut b, &m, Role::Master, &Intent::Show { piece: 3 })
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(events[0].v, 2);
    assert!(b.hidden().is_empty());
    // a mostrada da peça que não está escondida não se aplica: o histórico adulterado não passa no replay
    let mut other = b.clone();
    let shown = Event {
        v: 2,
        seq: b.seq() + 1,
        kind: EventKind::Shown { piece: 3 },
    };
    assert_eq!(apply(&mut other, &m, &shown), Err(ApplyError::Mismatch));
    assert_eq!(other, b);
    run(&mut b, &m, Role::Master, &hide(3, false)).unwrap_or_else(|e| bad(&format!("{e}")));
    run(&mut b, &m, Role::Master, &Intent::Remove { piece: 3 })
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(b.hidden().is_empty());
    // pôr escondida: a colocada (versão 1) e a escondida sem marca (versão 2), numa intenção só
    let body = piece(700, 600, Owner::Master);
    let events = run(
        &mut b,
        &m,
        Role::Master,
        &Intent::PlaceHidden { piece: 4, body },
    )
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let kinds: Vec<(u8, EventKind)> = events.into_iter().map(|e| (e.v, e.kind)).collect();
    assert_eq!(
        kinds,
        vec![
            (
                1,
                EventKind::Placed {
                    piece: 4,
                    body,
                    hp: None,
                    climbing: None
                }
            ),
            (
                2,
                EventKind::Hidden {
                    piece: 4,
                    mark: false
                }
            )
        ]
    );
    let player = Intent::PlaceHidden {
        piece: 5,
        body: piece(700, 800, Owner::Player(7)),
    };
    assert_eq!(
        refused(&mut b, Role::Master, &player),
        Some(Refusal::PlayerPiece)
    );
}

/// Aliar e desaliar (ADR 0018, fatia d3): só o Mestre, só peça do Mestre, sem evento sem efeito; trocar a escolha
/// das intenções é um evento novo; os eventos são da versão 2, entram no hash e no instantâneo, e a peça retirada
/// sai dos aliados.
#[test]
fn the_ally_and_the_unally() {
    let m = room();
    let mut b = table(&m);
    let ally = |piece, shows_intents| Intent::Ally {
        piece,
        shows_intents,
    };
    let unally = |piece| Intent::Unally { piece };
    let refused = |b: &mut Board, role, intent: &Intent| run(b, &m, role, intent).err();
    assert_eq!(
        refused(&mut b, Role::Player(7), &ally(3, true)),
        Some(Refusal::MasterOnly)
    );
    assert_eq!(
        refused(&mut b, Role::Player(7), &unally(3)),
        Some(Refusal::MasterOnly)
    );
    assert_eq!(
        refused(&mut b, Role::Master, &ally(1, true)),
        Some(Refusal::PlayerPiece)
    );
    assert_eq!(
        refused(&mut b, Role::Master, &ally(9, true)),
        Some(Refusal::UnknownPiece)
    );
    assert_eq!(
        refused(&mut b, Role::Master, &unally(3)),
        Some(Refusal::NotAlly)
    );
    let alone = b.hash();
    let events =
        run(&mut b, &m, Role::Master, &ally(3, false)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        events,
        vec![Event {
            v: 2,
            seq: 4,
            kind: EventKind::Allied {
                piece: 3,
                shows_intents: false
            }
        }]
    );
    assert_eq!(b.allies().get(3), Some(&false));
    let without = b.hash();
    assert_ne!(without, alone);
    assert_eq!(
        refused(&mut b, Role::Master, &ally(3, false)),
        Some(Refusal::AlreadyAlly)
    );
    // trocar a escolha é um evento novo, e muda o hash
    run(&mut b, &m, Role::Master, &ally(3, true)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(b.allies().get(3), Some(&true));
    assert_ne!(b.hash(), without);
    let bytes = b.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(Board::decode(&bytes), Ok(b.clone()));
    // o evento com a versão errada, o de peça de jogador, o que não muda nada e o de quem não é aliado não se aplicam
    let mut other = b.clone();
    let next = b.seq() + 1;
    let wrong = |v, kind| Event { v, seq: next, kind };
    let allied = |piece, shows_intents| EventKind::Allied {
        piece,
        shows_intents,
    };
    assert_eq!(
        apply(&mut other, &m, &wrong(EVENT_VERSION, allied(2, true))),
        Err(ApplyError::Version)
    );
    for kind in [
        allied(1, true),
        allied(3, true),
        allied(9, true),
        EventKind::Unallied { piece: 2 },
    ] {
        assert_eq!(
            apply(&mut other, &m, &wrong(2, kind)),
            Err(ApplyError::Mismatch)
        );
    }
    assert_eq!(other, b);
    // desaliar; a retirada tira dos aliados
    let events = run(&mut b, &m, Role::Master, &unally(3)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        events
            .iter()
            .map(|e| (e.v, e.kind.clone()))
            .collect::<Vec<_>>(),
        vec![(2, EventKind::Unallied { piece: 3 })]
    );
    assert!(b.allies().is_empty());
    run(&mut b, &m, Role::Master, &ally(3, true)).unwrap_or_else(|e| bad(&format!("{e}")));
    run(&mut b, &m, Role::Master, &Intent::Remove { piece: 3 })
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(b.allies().is_empty());
}
