//! As fixtures da mesa para o servidor (ADR 0017, fatia 4), em `tests/fixtures/mesa/`: o mapa, um exemplo de cada
//! evento e de cada intenção, uma partida curta pelas chamadas do servidor, as leituras recusadas, a vista dos
//! jogadores em cada passo da partida (ADR 0018, fatia a), o lote dos jogadores em cada passo (fatia b) e o número
//! da peça por audiência, com o vetor fixo da permutação (fatia d1).
//!
//! O teste gera tudo pelo motor e confere byte a byte com os arquivos. Com `MESA_FIXTURES=regravar`, ele regrava
//! os arquivos em vez de conferir. Os arquivos nunca se editam à mão (veja o `LEIA-ME.md` da pasta).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use centelha_grid::board::objects::{Arranged, Kept};
use centelha_grid::board::wire::{
    self, event_from_json, event_to_json, intent_from_json, intent_to_json,
};
use centelha_grid::board::{
    Board, Bump, Climbing, ConditionMark, DoorBlow, Entering, Event, EventKind, Face, Fall, Going,
    HpGesture, Intent, Owner, Piece, PieceState, Rise, Role, TickMore, Vitals, apply, validate,
};
use centelha_grid::climb::Way;
use centelha_grid::clock::{
    Action, ActionKind, ClockEvent, DeclareKey, Entry, Mode, MoveRefusal, OffBeat, Pace,
};
use centelha_grid::door::{Condition, DoorAction, DoorUse, Hurt, Weapon};
use centelha_grid::ground::{JumpDown, Support};
use centelha_grid::map::{
    DoorMake, DoorState, Map, Material, Object, ObjectKind, OpeningKind, Toughness,
};
use centelha_grid::tick::Order;
use centelha_grid::timing::{MAX_CYCLE_TICKS, STAND_TIMING, Timing, TimingPhase};
use centelha_grid::wounds::{Harm, Wounds};
use centelha_grid::{Dir, Point};
use serde_json::Value;

/// A chave do combate das fixtures (ADR 0018, item 13). É de teste, pública: a de um combate é sorteada pelo
/// servidor e nunca sai dele.
const KEY: &str = "000102030405060708090a0b0c0d0e0f";

/// A segunda chave do vetor fixo.
const KEY2: &str = "6d1f3a9c0b7e45f2a8c3d9e1b4f60a57";

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// A sala: 1.000 por 1.000 cm, a parede em x = 500 com o muro comum (0) de y 0 a 400, a porta comum fechada (1)
/// de 400 a 500, a porta secreta fechada (2) de 500 a 600, o muro comum (3) de 600 a 800, a janela fechada (4)
/// de 800 a 900 e o muro comum (5) de 900 a 1.000; o terreno difícil de (100, 600) a (300, 800).
const MAP: &str = r#"{"version": 4, "nome": "Sala da mesa", "fonte": "Centelha", "licenca": "CC BY 4.0",
    "largura": 1000, "altura": 1000,
    "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]},
        {"tipo": "terreno-dificil", "pontos": [[100, 600], [300, 600], [300, 800], [100, 800]]}],
    "muros": [{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
        {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
            "secreta": false, "quem_abre": "todos"},
        {"de": [500, 500], "ate": [500, 600], "espessura": 10, "tipo": "porta", "estado": "fechada",
            "secreta": true, "quem_abre": "todos"},
        {"de": [500, 600], "ate": [500, 800], "espessura": 10, "tapa": true},
        {"de": [500, 800], "ate": [500, 900], "espessura": 10, "tipo": "janela", "estado": "fechada",
            "secreta": false, "quem_abre": "todos"},
        {"de": [500, 900], "ate": [500, 1000], "espessura": 10, "tapa": true}],
    "beiras": []}"#;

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

fn path() -> Vec<Point> {
    vec![p(700, 200), p(700, 260), p(650, 300)]
}

/// Um exemplo de cada evento, com o nome do arquivo.
/// A porta de carvalho, trancada e com a chave na fechadura.
fn oak() -> DoorMake {
    DoorMake {
        material: Material::Oak,
        own: None,
        locked: true,
        key: true,
    }
}

fn event_examples() -> Vec<(String, EventKind)> {
    let clock = |what: &str, e: ClockEvent| (format!("relogio-{what}"), EventKind::Clock(e));
    vec![
        (
            "colocada".into(),
            EventKind::Placed {
                piece: 1,
                body: piece(300, 200, Owner::Player(7)),
                hp: None,
                climbing: None,
            },
        ),
        ("retirada".into(), EventKind::Removed { piece: 3 }),
        (
            "movida".into(),
            EventKind::Moved {
                piece: 1,
                path: vec![p(300, 200), p(440, 450)],
                cost: 286_532,
                hold: None,
            },
        ),
        (
            "reposicionada".into(),
            EventKind::Repositioned {
                piece: 3,
                to: p(700, 300),
                hold: None,
            },
        ),
        (
            "virada".into(),
            EventKind::Faced {
                piece: 1,
                facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
            },
        ),
        clock(
            "declarar",
            ClockEvent::Declare {
                piece: 1,
                action: strike(),
            },
        ),
        clock("desistir", ClockEvent::GiveUp { piece: 1 }),
        clock(
            "fora_de_hora",
            ClockEvent::OffBeat {
                piece: 1,
                what: OffBeat::Other { ticks: 2 },
            },
        ),
        clock(
            "andar",
            ClockEvent::OffBeat {
                piece: 1,
                what: OffBeat::Move { cm: 150 },
            },
        ),
        clock(
            "sair_da_area",
            ClockEvent::OffBeat {
                piece: 1,
                what: OffBeat::AreaDodge { cm: 80 },
            },
        ),
        clock("espelho", ClockEvent::Delay { piece: 3, ticks: 1 }),
        clock("limiar", ClockEvent::Dropped { piece: 3 }),
        clock("sem_alvo", ClockEvent::NoTarget { piece: 3 }),
        clock("queda", ClockEvent::Fall { piece: 3, rest: 2 }),
        (
            "porta".into(),
            EventKind::Door {
                wall: 1,
                state: DoorState::Open,
                revealed: false,
                told: None,
            },
        ),
        (
            "entrada".into(),
            EventKind::Entered {
                entries: vec![
                    Entering {
                        piece: 1,
                        entry: Entry { tick: 1, steps: 0 },
                        initiative: 12,
                        roll: 3,
                    },
                    Entering {
                        piece: 2,
                        entry: Entry { tick: 1, steps: 1 },
                        initiative: 10,
                        roll: 0,
                    },
                ],
            },
        ),
        (
            "ordem".into(),
            EventKind::Ordered {
                piece: 3,
                order: Order::GoAlong {
                    path: path(),
                    speed: 100,
                    jump: false,
                },
            },
        ),
        (
            "tick".into(),
            EventKind::TickClosed {
                tick: 1,
                positions: vec![(1, p(440, 300)), (3, p(679, 278))],
                refused: vec![(2, MoveRefusal::Blow)],
                drops: vec![(
                    3,
                    JumpDown {
                        segment: 0,
                        edge: p(700, 240),
                        land: p(700, 260),
                        height: 120,
                    },
                )],
                more: TickMore::default(),
            },
        ),
        ("desfeito".into(), EventKind::Reverted { seq: 18 }),
        (
            "escondida".into(),
            EventKind::Hidden {
                piece: 3,
                mark: true,
            },
        ),
        ("mostrada".into(), EventKind::Shown { piece: 3 }),
        (
            "aliado".into(),
            EventKind::Allied {
                piece: 3,
                shows_intents: true,
            },
        ),
        ("sem_aliado".into(), EventKind::Unallied { piece: 3 }),
        (
            "esbarrou-peca".into(),
            EventKind::Bumped {
                piece: 1,
                into: Bump::Piece(4),
                pos: p(250, 380),
            },
        ),
        (
            "esbarrou-muro".into(),
            EventKind::Bumped {
                piece: 1,
                into: Bump::Wall(1),
                pos: p(470, 450),
            },
        ),
        (
            "esbarroes_omitidos".into(),
            EventKind::BumpsOmitted { count: 237 },
        ),
        (
            "colocada-enxame".into(),
            EventKind::Placed {
                piece: 4,
                body: Piece {
                    radius: 23,
                    swarm: Some(3),
                    key: None,
                    ..piece(700, 450, Owner::Master)
                },
                hp: None,
                climbing: None,
            },
        ),
        ("restaurado".into(), EventKind::Restored { seq: 18 }),
        (
            "completada".into(),
            EventKind::Completed {
                piece: 3,
                to: Some(p(440, 450)),
                drops: Vec::new(),
                more: TickMore {
                    going: vec![Going::ToMark {
                        piece: 1,
                        mark: p(400, 300),
                    }],
                    doors: vec![(1, DoorState::Closed, false)],
                    noise: vec![(1, 3)],
                    paths: vec![(3, vec![(p(400, 300), 0), (p(440, 450), 1000)])],
                    ..TickMore::default()
                },
            },
        ),
        (
            "completada-parada".into(),
            EventKind::Completed {
                piece: 3,
                to: None,
                drops: Vec::new(),
                more: TickMore::default(),
            },
        ),
        (
            "peca-devolvida".into(),
            EventKind::PieceBack {
                piece: 3,
                seq: 18,
                redo: false,
                state: Some(Box::new(whole_piece())),
                going: vec![Going::ToMark {
                    piece: 1,
                    mark: p(400, 300),
                }],
            },
        ),
        (
            "peca-devolvida-tirada".into(),
            EventKind::PieceBack {
                piece: 3,
                seq: 18,
                redo: true,
                state: None,
                going: Vec::new(),
            },
        ),
        (
            "porta-ajustada".into(),
            EventKind::DoorAdjusted {
                wall: 1,
                state: DoorState::Closed,
                revealed: false,
                now: Condition {
                    make: oak(),
                    hurt: Some(Hurt { left: 12, max: 45 }),
                    told: false,
                },
            },
        ),
        (
            "porta-ajustada-quebrada".into(),
            EventKind::DoorAdjusted {
                wall: 2,
                state: DoorState::Open,
                revealed: true,
                now: Condition {
                    make: DoorMake::usual(OpeningKind::Door),
                    hurt: Some(Hurt { left: 0, max: 25 }),
                    told: false,
                },
            },
        ),
        (
            "porta-tentada".into(),
            EventKind::Door {
                wall: 1,
                state: DoorState::Closed,
                revealed: false,
                told: Some(true),
            },
        ),
        (
            "porta-golpeada".into(),
            EventKind::DoorStruck {
                piece: 1,
                wall: 1,
                blow: said(14, 3, Weapon::Axe),
                state: DoorState::Closed,
                revealed: false,
                hurt: Some(Hurt { left: 12, max: 25 }),
                told: None,
            },
        ),
        (
            "porta-golpeada-quebrada".into(),
            EventKind::DoorStruck {
                piece: 1,
                wall: 1,
                blow: said(40, 0, Weapon::Impact),
                state: DoorState::Open,
                revealed: false,
                hurt: Some(Hurt { left: 0, max: 25 }),
                told: Some(false),
            },
        ),
        (
            "tick-trancas".into(),
            EventKind::TickClosed {
                tick: 5,
                positions: Vec::new(),
                refused: Vec::new(),
                drops: Vec::new(),
                more: TickMore {
                    locks: vec![(1, false, true), (4, true, true)],
                    forced: vec![(1, 2), (3, 2)],
                    ..TickMore::default()
                },
            },
        ),
        (
            "objeto-posto".into(),
            EventKind::ObjectSet {
                id: 3,
                now: Some(Kept {
                    added: Some(chair()),
                    ..Kept::default()
                }),
            },
        ),
        (
            "objeto-ferido".into(),
            EventKind::ObjectSet {
                id: 1,
                now: Some(Kept {
                    hurt: Some(Hurt { left: 0, max: 25 }),
                    ..Kept::default()
                }),
            },
        ),
        (
            "objeto-tirado".into(),
            EventKind::ObjectSet {
                id: 1,
                now: Some(Kept {
                    gone: true,
                    ..Kept::default()
                }),
            },
        ),
        (
            "objeto-como-no-mapa".into(),
            EventKind::ObjectSet { id: 1, now: None },
        ),
        (
            "objeto-golpeado".into(),
            EventKind::ObjectStruck {
                piece: 1,
                id: 2,
                blow: said(14, 3, Weapon::Axe),
                hurt: Some(Hurt { left: 12, max: 25 }),
            },
        ),
        (
            "objeto-golpeado-sem-estrago".into(),
            EventKind::ObjectStruck {
                piece: 1,
                id: 2,
                blow: said(2, 0, Weapon::Projectile),
                hurt: None,
            },
        ),
        ("caida".into(), EventKind::Downed { piece: 1 }),
        ("de-pe".into(), EventKind::Stood { piece: 1, to: None }),
        (
            "de-pe-ao-lado".into(),
            EventKind::Stood {
                piece: 1,
                to: Some(p(250, 200)),
            },
        ),
        (
            "tick-levantaram".into(),
            EventKind::TickClosed {
                tick: 9,
                positions: vec![(1, p(250, 200))],
                refused: vec![],
                drops: vec![],
                more: TickMore {
                    risen: vec![(1, true), (3, false), (4, true)],
                    paths: vec![(1, vec![(p(300, 200), 0), (p(250, 200), 1000)])],
                    ..TickMore::default()
                },
            },
        ),
        clock(
            "levantar",
            ClockEvent::Declare {
                piece: 1,
                action: Action {
                    timing: STAND_TIMING,
                    kind: ActionKind::Stand,
                },
            },
        ),
        (
            "colocada-com-vida".into(),
            EventKind::Placed {
                piece: 3,
                body: piece(400, 300, Owner::Master),
                hp: Some(hp(30, 0, 0, 0)),
                climbing: None,
            },
        ),
        (
            "vida-letal".into(),
            life(Some(HpGesture::Hurt(Harm::Lethal, 10)), (20, 15, 0)),
        ),
        (
            "vida-derrubar".into(),
            life(Some(HpGesture::KnockOut(40)), (25, 5, 0)),
        ),
        (
            "vida-curar".into(),
            life(Some(HpGesture::Heal(22)), (0, 13, 2)),
        ),
        (
            "vida-curar-agravado".into(),
            life(Some(HpGesture::HealAggravated(1)), (0, 13, 1)),
        ),
        ("vida-ajustar".into(), life(None, (0, 4, 0))),
        (
            "vida-tirada".into(),
            EventKind::HpSet {
                piece: 3,
                gesture: None,
                hp: None,
                fell: false,
            },
        ),
        ("condicao-a-vista".into(), condition(Some(true))),
        ("condicao-oculta".into(), condition(Some(false))),
        ("condicao-tirada".into(), condition(None)),
        (
            "peca-devolvida-com-vida".into(),
            EventKind::PieceBack {
                piece: 3,
                seq: 7,
                redo: false,
                state: Some(Box::new(PieceState {
                    vitals: Vitals {
                        hp: Some(hp(30, 20, 5, 0)),
                        conditions: [("cego", false), ("sangrando", true)]
                            .map(|(id, shown)| ConditionMark {
                                id: id.into(),
                                shown,
                            })
                            .into(),
                        ..Vitals::default()
                    },
                    ..whole_piece()
                })),
                going: Vec::new(),
            },
        ),
        (
            "vida-caiu".into(),
            EventKind::HpSet {
                piece: 3,
                gesture: Some(HpGesture::Hurt(Harm::Lethal, 10)),
                hp: Some(hp(30, 20, 15, 0)),
                fell: true,
            },
        ),
        ("nao-desmaia".into(), stays_up(true, false, None)),
        (
            "nao-desmaia-de-pe".into(),
            stays_up(true, false, Some(p(430, 300))),
        ),
        ("nao-desmaia-caiu".into(), stays_up(false, true, None)),
        (
            "peca-devolvida-nao-desmaia".into(),
            EventKind::PieceBack {
                piece: 3,
                seq: 7,
                redo: true,
                state: Some(Box::new(PieceState {
                    vitals: Vitals {
                        hp: Some(hp(30, 20, 15, 0)),
                        stays_up: true,
                        ..Vitals::default()
                    },
                    ..whole_piece()
                })),
                going: Vec::new(),
            },
        ),
        (
            "vida-dos-inimigos".into(),
            EventKind::FoesShown { on: true },
        ),
        (
            "despencou".into(),
            EventKind::Fell {
                falls: vec![
                    Fall {
                        piece: 1,
                        height: 267,
                        to: None,
                        down: false,
                    },
                    Fall {
                        piece: 3,
                        height: 130,
                        to: Some(p(250, 200)),
                        down: false,
                    },
                    Fall {
                        piece: 4,
                        height: 90,
                        to: None,
                        down: true,
                    },
                ],
            },
        ),
    ]
}

fn said(damage: u32, bonus: u32, weapon: Weapon) -> DoorBlow {
    DoorBlow {
        damage,
        bonus,
        weapon,
    }
}

/// O golpe de exemplo na porta 1.
fn blow(weapon: Weapon, price: Option<u32>) -> Intent {
    let blow = DoorBlow {
        damage: 14,
        bonus: 3,
        weapon,
    };
    Intent::StrikeDoor {
        piece: 1,
        wall: 1,
        blow,
        price,
    }
}

fn hp(max: i32, nonlethal: i32, lethal: i32, aggravated: i32) -> Wounds {
    Wounds::new(max, nonlethal, lethal, aggravated).unwrap_or_else(|e| bad(&format!("{e:?}")))
}

/// O `vida` da peça 3, com a máxima 30 e as marcas dadas.
fn life(gesture: Option<HpGesture>, (n, l, a): (i32, i32, i32)) -> EventKind {
    EventKind::HpSet {
        piece: 3,
        gesture,
        hp: Some(hp(30, n, l, a)),
        fell: false,
    }
}

fn stays_up(on: bool, fell: bool, up: Option<Point>) -> EventKind {
    EventKind::StaysUpSet {
        piece: 3,
        on,
        fell,
        up,
    }
}

fn condition(shown: Option<bool>) -> EventKind {
    EventKind::ConditionSet {
        piece: 3,
        id: "sangrando".into(),
        shown,
    }
}

/// A peça do Mestre com o corpo, o tempo, a ordem e os sinais dela, pelo motor: na luta, com ordem, escondida e aliada.
fn whole_piece() -> PieceState {
    let map = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut board = Board::new(&map, Mode::Pgr);
    for it in [
        Intent::PlaceHidden {
            piece: 3,
            body: piece(400, 300, Owner::Master),
        },
        Intent::Initiative {
            rolls: vec![(3, 12, 4)],
        },
        Intent::Order {
            piece: 3,
            order: Order::GoTo {
                dest: p(440, 450),
                speed: 100,
                jump: false,
            },
        },
        Intent::Ally {
            piece: 3,
            shows_intents: true,
        },
    ] {
        let events = validate(&board, &map, Role::Master, &it);
        for e in &events.unwrap_or_else(|e| bad(&format!("{it:?}: {e}"))) {
            apply(&mut board, &map, e).unwrap_or_else(|e| bad(&format!("{e}")));
        }
    }
    PieceState::of(&board, 3).unwrap_or_else(|| bad("sem a peça"))
}

fn climbing(ceiling: bool) -> Climbing {
    let pace = Pace {
        movement_cm: 200,
        dash_cm: 200,
        run_cm: 200,
    };
    Climbing { pace, ceiling }
}

/// Um exemplo de cada intenção, com o nome do arquivo (a ordem, uma de cada tipo).
fn intent_examples() -> Vec<(String, Intent)> {
    let order =
        |name: &str, order: Order| (format!("ordem-{name}"), Intent::Order { piece: 1, order });
    vec![
        (
            "por".into(),
            Intent::Place {
                piece: 2,
                body: Piece {
                    key: None,
                    ..piece(300, 550, Owner::Player(8))
                },
            },
        ),
        ("tirar".into(), Intent::Remove { piece: 3 }),
        (
            "mover".into(),
            Intent::Move {
                piece: 1,
                route: vec![p(300, 200), p(440, 450)],
                expect: p(300, 200),
            },
        ),
        (
            "reposicionar".into(),
            Intent::Reposition {
                piece: 3,
                to: p(700, 300),
            },
        ),
        (
            "virar".into(),
            Intent::Face {
                piece: 1,
                facing: Dir::new(-1, 1).unwrap_or_else(|_| bad("direção")),
            },
        ),
        (
            "declarar".into(),
            Intent::Declare {
                piece: 1,
                action: strike(),
            },
        ),
        ("desistir".into(), Intent::GiveUp { piece: 1 }),
        (
            "fora_de_hora".into(),
            Intent::OffBeat { piece: 1, ticks: 2 },
        ),
        (
            "andar_fora_de_hora".into(),
            Intent::OffBeatMove {
                piece: 1,
                route: vec![p(440, 300), p(400, 300)],
                expect: p(440, 300),
                area: false,
            },
        ),
        ("espelho".into(), Intent::Delay { piece: 3, ticks: 1 }),
        ("limiar".into(), Intent::Dropped { piece: 3 }),
        ("sem_alvo".into(), Intent::NoTarget { piece: 3 }),
        ("queda".into(), Intent::Fall { piece: 3, rest: 2 }),
        (
            "porta".into(),
            Intent::Door {
                piece: Some(1),
                wall: 1,
                action: DoorAction::Open,
            },
        ),
        (
            "porta-mestre".into(),
            Intent::Door {
                piece: None,
                wall: 2,
                action: DoorAction::Reveal,
            },
        ),
        (
            "iniciativa".into(),
            Intent::Initiative {
                rolls: vec![(1, 12, 3), (2, 10, 0), (3, 12, 5)],
            },
        ),
        order(
            "ir",
            Order::GoTo {
                dest: p(440, 300),
                speed: 150,
                jump: false,
            },
        ),
        order(
            "caminho",
            Order::GoAlong {
                path: vec![p(440, 450), p(440, 300)],
                speed: 150,
                jump: true,
            },
        ),
        order(
            "encontro",
            Order::Approach {
                target: 3,
                speed: 200,
                jump: false,
            },
        ),
        order(
            "seguir",
            Order::Follow {
                target: 2,
                speed: 100,
            },
        ),
        ("fechar_tick".into(), Intent::CloseTick),
        (
            "desfazer".into(),
            Intent::Undo {
                seq: 17,
                until: None,
            },
        ),
        (
            "desfazer-ate".into(),
            Intent::Undo {
                seq: 17,
                until: Some(20),
            },
        ),
        ("restaurar".into(), Intent::Restore { seq: 17 }),
        ("completar".into(), Intent::Complete { piece: 3 }),
        ("desfazer-peca".into(), Intent::UndoPiece { piece: 3 }),
        ("refazer-peca".into(), Intent::RedoPiece { piece: 3 }),
        (
            "esconder".into(),
            Intent::Hide {
                piece: 3,
                mark: false,
            },
        ),
        ("mostrar".into(), Intent::Show { piece: 3 }),
        (
            "por_escondida".into(),
            Intent::PlaceHidden {
                piece: 4,
                body: piece(700, 300, Owner::Master),
            },
        ),
        (
            "aliar".into(),
            Intent::Ally {
                piece: 3,
                shows_intents: false,
            },
        ),
        ("desaliar".into(), Intent::Unally { piece: 3 }),
        (
            "ajustar-porta".into(),
            Intent::AdjustDoor {
                wall: 1,
                make: oak(),
                left: Some(12),
                told: None,
            },
        ),
        (
            "ajustar-porta-propria".into(),
            Intent::AdjustDoor {
                wall: 1,
                make: DoorMake {
                    own: Some(Toughness {
                        absorption: 0,
                        life: 30,
                    }),
                    ..DoorMake::usual(OpeningKind::Door)
                },
                left: None,
                told: None,
            },
        ),
        (
            "ajustar-porta-sabem".into(),
            Intent::AdjustDoor {
                wall: 1,
                make: oak(),
                left: None,
                told: Some(false),
            },
        ),
        (
            "porta-trancar".into(),
            Intent::Door {
                piece: Some(1),
                wall: 1,
                action: DoorAction::Lock,
            },
        ),
        (
            "ordem-forcar-porta".into(),
            Intent::Order {
                piece: 1,
                order: Order::Use {
                    wall: 1,
                    what: DoorUse::Force,
                    path: vec![p(460, 450)],
                    speed: 250,
                },
            },
        ),
        ("golpear-porta".into(), blow(Weapon::Axe, None)),
        (
            "golpear-porta-fora-de-hora".into(),
            blow(Weapon::Projectile, Some(5)),
        ),
        (
            "golpear-objeto".into(),
            Intent::StrikeObject {
                piece: 1,
                outline: vec![p(320, 250), p(480, 250), p(480, 330), p(320, 330)],
                blow: DoorBlow {
                    damage: 14,
                    bonus: 3,
                    weapon: Weapon::Axe,
                },
                price: None,
            },
        ),
        ("por-objeto".into(), Intent::AddObject { object: chair() }),
        (
            "ajustar-objeto".into(),
            arrange(0, p(400, 290), Some(east()), Some(7)),
        ),
        ("tirar-objeto".into(), Intent::RemoveObject { id: 1 }),
        ("cair".into(), Intent::Down { piece: 1 }),
        (
            "por-com-vida".into(),
            Intent::PlaceWithHp {
                piece: 3,
                body: piece(400, 300, Owner::Master),
                hp: hp(30, 0, 0, 0),
                hidden: false,
            },
        ),
        ("ferir".into(), vital(3, HpGesture::Hurt(Harm::Lethal, 10))),
        ("ferir-so-derrubar".into(), vital(3, HpGesture::KnockOut(8))),
        ("curar".into(), vital(3, HpGesture::Heal(4))),
        (
            "curar-agravado".into(),
            vital(3, HpGesture::HealAggravated(1)),
        ),
        (
            "ajustar-vida".into(),
            Intent::AdjustHp {
                piece: 3,
                hp: Some(hp(30, 0, 4, 0)),
            },
        ),
        (
            "ajustar-vida-tirar".into(),
            Intent::AdjustHp { piece: 3, hp: None },
        ),
        ("marcar".into(), mark("sangrando", Some(true))),
        ("marcar-oculta".into(), mark("sangrando", Some(false))),
        ("desmarcar".into(), mark("sangrando", None)),
        ("levantar".into(), stand(Rise::Action)),
        ("levantar-fora-de-hora".into(), stand(Rise::OffBeat)),
        ("levantar-agora".into(), stand(Rise::Now)),
        ("nao-desmaia".into(), Intent::StaysUp { piece: 3, on: true }),
        (
            "nao-desmaia-desligar".into(),
            Intent::StaysUp {
                piece: 3,
                on: false,
            },
        ),
        ("mostrar-vida".into(), Intent::ShowFoes { on: true }),
        (
            "por-que-escala".into(),
            Intent::PlaceClimber {
                piece: 3,
                body: piece(400, 300, Owner::Master),
                climbing: climbing(true),
                hp: None,
                hidden: false,
            },
        ),
        (
            "por-escondida-que-escala".into(),
            Intent::PlaceClimber {
                piece: 3,
                body: piece(400, 300, Owner::Master),
                climbing: climbing(false),
                hp: Some(hp(30, 0, 0, 0)),
                hidden: true,
            },
        ),
        order(
            "trechos",
            Order::Climb {
                route: vec![
                    Way::Floor(vec![p(300, 130)]),
                    Way::Wall {
                        wall: 0,
                        face: Face::Right,
                        points: vec![(200, 150), (300, 200)],
                    },
                ],
                speed: 200,
            },
        ),
    ]
}

fn vital(piece: u32, gesture: HpGesture) -> Intent {
    Intent::Hp { piece, gesture }
}

fn mark(id: &str, shown: Option<bool>) -> Intent {
    Intent::Condition {
        piece: 3,
        id: id.into(),
        shown,
    }
}

fn stand(how: Rise) -> Intent {
    Intent::Stand { piece: 1, how }
}

fn east() -> Dir {
    Dir::new(1, 0).unwrap_or_else(|_| bad("direção"))
}

/// A cadeira que o Mestre põe, no lado do grupo.
fn chair() -> Object {
    Object {
        kind: ObjectKind::Chair,
        outline: vec![p(200, 600), p(245, 600), p(245, 645), p(200, 645)],
        height: 90,
        own_weight: None,
        own: None,
    }
}

fn arrange(id: u32, center: Point, fallen: Option<Dir>, left: Option<u32>) -> Intent {
    Intent::ArrangeObject {
        id,
        to: Arranged {
            center,
            turn: east(),
            fallen,
            left,
        },
    }
}

#[allow(clippy::panic)]
fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn text(v: &Value) -> String {
    serde_json::to_string(v).unwrap_or_else(|e| bad(&format!("{e}")))
}

fn b64_decode(s: &str) -> Vec<u8> {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let mut acc = 0_u32;
    let mut bits = 0;
    for c in s.bytes().filter(|&c| c != b'=') {
        let v = A
            .iter()
            .position(|&a| a == c)
            .unwrap_or_else(|| bad("base64"));
        acc = (acc << 6) | u32::try_from(v).unwrap_or_else(|_| bad("base64"));
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap_or_else(|_| bad("base64")));
        }
    }
    out
}

/// A partida passo a passo: cada passo com o arquivo, o instantâneo depois dele (se a resposta tiver) e os
/// eventos que ele gravou.
struct Scene {
    map_json: String,
    files: BTreeMap<String, String>,
    snapshots: Vec<Vec<u8>>,
    events: Vec<Vec<String>>,
    replies: Vec<Value>,
}

impl Scene {
    fn new(map_json: &str) -> Self {
        Self {
            map_json: map_json.to_string(),
            files: BTreeMap::new(),
            snapshots: Vec::new(),
            events: Vec::new(),
            replies: Vec::new(),
        }
    }

    fn record(&mut self, name: &str, file: String, reply: &str) {
        let n = self.replies.len();
        let r = json(reply);
        let snap = match r.get("instantaneo").and_then(Value::as_str) {
            Some(s) => b64_decode(s),
            None => self.snapshots.last().cloned().unwrap_or_default(),
        };
        let events = match r.get("eventos").and_then(Value::as_array) {
            Some(list) => list.iter().map(text).collect(),
            None => Vec::new(),
        };
        self.snapshots.push(snap);
        self.events.push(events);
        self.replies.push(r);
        self.files
            .insert(format!("cenario/{n:02}-{name}.json"), file);
    }

    fn now(&self) -> Vec<u8> {
        self.snapshots.last().cloned().unwrap_or_default()
    }

    /// Um passo `intencao`; `expect` é o código da recusa, ou `None` se a intenção vale.
    fn intent(&mut self, name: &str, role: &str, intent: &Intent, expect: Option<&str>) -> Value {
        let it = intent_to_json(intent).unwrap_or_else(|e| bad(&format!("{e}")));
        let reply = wire::intent(&self.now(), &self.map_json, role, &it);
        let got = json(&reply);
        assert_eq!(
            got.get("recusa").and_then(Value::as_str),
            expect,
            "{name}: {reply}"
        );
        let file = format!(
            r#"{{"chamada":"intencao","papel":"{role}","intencao":{it},"resposta":{reply}}}"#
        );
        self.record(name, file, &reply);
        got
    }

    /// Os eventos gravados depois do passo `base` (exclusive), em ordem, como a lista do histórico.
    fn log_after(&self, base: usize) -> String {
        let all: Vec<String> = self.events[base + 1..].iter().flatten().cloned().collect();
        format!("[{}]", all.join(","))
    }
}

fn seq_of(v: &Value, k: usize) -> u64 {
    v["eventos"][k]["seq"]
        .as_u64()
        .unwrap_or_else(|| bad("seq"))
}

/// Os pedaços do estado que não dependem do `seq`.
fn parts(bytes: &[u8]) -> (String, String, String) {
    let b = Board::decode(bytes).unwrap_or_else(|e| bad(&format!("{e}")));
    (
        format!("{:?}", b.clock()),
        format!("{:?}", b.pieces()),
        format!("{:?}", b.orders()),
    )
}

fn scenario(map_json: &str) -> Scene {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    // 1: o Mestre abre a secreta antes de pôr as peças: ninguém vê, e ela continua escondida
    let r = s.intent(
        "mestre-abre-a-secreta",
        "mestre",
        &Intent::Door {
            piece: None,
            wall: 2,
            action: DoorAction::Open,
        },
        None,
    );
    assert_eq!(r["eventos"][0]["revelou"], Value::Bool(false));
    let pieces = [
        (1, piece(300, 200, Owner::Player(7))),
        (
            2,
            Piece {
                key: None,
                ..piece(300, 550, Owner::Player(8))
            },
        ),
        (3, piece(700, 200, Owner::Master)),
    ];
    for (id, body) in pieces {
        s.intent(
            &format!("por-a-peca-{id}"),
            "mestre",
            &Intent::Place { piece: id, body },
            None,
        );
    }
    // 5: longe da porta, o jogador não alcança; perto, abre
    let open = Intent::Door {
        piece: Some(1),
        wall: 1,
        action: DoorAction::Open,
    };
    s.intent("porta-longe", "jogador:7", &open, Some("nao_alcanca"));
    s.intent(
        "mover",
        "jogador:7",
        &Intent::Move {
            piece: 1,
            route: vec![p(300, 200), p(440, 450)],
            expect: p(300, 200),
        },
        None,
    );
    s.intent("porta-perto", "jogador:7", &open, None);
    // 8 e 9: a peça de outro e a que não existe, a mesma recusa
    let other = s.intent(
        "peca-de-outro",
        "jogador:8",
        &Intent::Move {
            piece: 1,
            route: vec![p(440, 450), p(400, 450)],
            expect: p(440, 450),
        },
        Some("nao_e_sua"),
    );
    let none = s.intent(
        "peca-que-nao-existe",
        "jogador:8",
        &Intent::Move {
            piece: 99,
            route: vec![p(440, 450), p(400, 450)],
            expect: p(440, 450),
        },
        Some("nao_e_sua"),
    );
    assert_eq!(other, none);
    // 10 e 11: a secreta escondida (aberta) e o muro comum, a mesma recusa na porta. O jogador numera os muros
    // pelo mapa dos jogadores, onde a secreta e o muro 3 do Mestre são um muro só, o 2, e o muro 0 é o 0
    let close = |wall| Intent::Door {
        piece: Some(2),
        wall,
        action: DoorAction::Close,
    };
    let secret = s.intent(
        "porta-na-secreta",
        "jogador:8",
        &close(2),
        Some("porta_nao_e_abertura"),
    );
    let wall = s.intent(
        "porta-no-muro",
        "jogador:8",
        &close(0),
        Some("porta_nao_e_abertura"),
    );
    assert_eq!(secret, wall);
    // 12 e 13: e no caminho
    let through = |to: Point| Intent::Move {
        piece: 2,
        route: vec![p(300, 550), to],
        expect: p(300, 550),
    };
    let secret = s.intent(
        "rota-pela-secreta",
        "jogador:8",
        &through(p(700, 550)),
        Some("bloqueado"),
    );
    let wall = s.intent(
        "rota-pelo-muro",
        "jogador:8",
        &through(p(700, 750)),
        Some("bloqueado"),
    );
    assert_eq!(secret, wall);
    // 14: a luta
    s.intent(
        "iniciativa",
        "mestre",
        &Intent::Initiative {
            rolls: vec![(1, 12, 3), (2, 10, 0), (3, 12, 5)],
        },
        None,
    );
    let fight = s.replies.len() - 1;
    s.intent(
        "ordem-do-jogador",
        "jogador:7",
        &Intent::Order {
            piece: 1,
            order: Order::GoTo {
                dest: p(440, 300),
                speed: 150,
                jump: false,
            },
        },
        None,
    );
    s.intent(
        "ordem-do-mestre",
        "mestre",
        &Intent::Order {
            piece: 3,
            order: Order::GoAlong {
                path: path(),
                speed: 100,
                jump: false,
            },
        },
        None,
    );
    let ordered = s.replies.len() - 1;
    let closed = s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    let tick = seq_of(&closed, 0);
    // 18: desfazer o fechamento, a partir do instantâneo do passo 14
    let log = s.log_after(fight);
    let reply = wire::undo(&s.snapshots[fight], map_json, "mestre", &log, tick);
    assert!(json(&reply).get("recusa").is_none(), "{reply}");
    // a chamada do servidor vai pela intenção, com a mesma resposta
    let it = intent_to_json(&Intent::Undo {
        seq: tick,
        until: None,
    })
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(
        wire::undo_by_intent(&s.snapshots[fight], map_json, "mestre", &log, &it),
        reply
    );
    s.record(
        "desfazer-o-fechamento",
        format!(
            r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{fight},"evento":{tick},"intencao":{it},"resposta":{reply}}}"#
        ),
        &reply,
    );
    let undone = s.snapshots.len() - 1;
    assert_eq!(parts(&s.snapshots[undone]), parts(&s.snapshots[ordered]));
    // 19: fechar de novo dá o mesmo Tick
    let again = s.intent("fechar-de-novo", "mestre", &Intent::CloseTick, None);
    let kind = |v: &Value| {
        event_from_json(&text(&v["eventos"][0]))
            .unwrap_or_else(|e| bad(&format!("{e}")))
            .kind
    };
    assert_eq!(kind(&again), kind(&closed));
    let last = s.replies.len() - 1;
    // 20: refazer do começo do combate dá o mesmo estado
    let reply = wire::replay(&s.snapshots[0], map_json, &s.log_after(0));
    assert_eq!(json(&reply), {
        let mut v = again.clone();
        if let Some(o) = v.as_object_mut() {
            o.shift_remove("eventos");
        }
        v
    });
    s.record(
        "refazer-do-comeco",
        format!(r#"{{"chamada":"refazer","base_passo":0,"resposta":{reply}}}"#),
        &reply,
    );
    // 21: aplicar o último evento ao instantâneo de antes dele dá o mesmo estado
    let event = s.events[last][0].clone();
    let reply = wire::apply(&s.snapshots[undone], map_json, &event);
    assert_eq!(json(&reply)["hash"], again["hash"]);
    s.record(
        "aplicar",
        format!(
            r#"{{"chamada":"aplicar","instantaneo_passo":{undone},"evento":{event},"resposta":{reply}}}"#
        ),
        &reply,
    );
    // 22 a 29: esconder e mostrar a peça 3 (ADR 0018, fatia d2), e as recusas
    let hide = |piece, mark| Intent::Hide { piece, mark };
    s.intent("esconder-com-marca", "mestre", &hide(3, true), None);
    s.intent(
        "esconder-de-novo",
        "mestre",
        &hide(3, false),
        Some("ja_escondida"),
    );
    s.intent("mostrar", "mestre", &Intent::Show { piece: 3 }, None);
    s.intent("esconder-sem-marca", "mestre", &hide(3, false), None);
    s.intent(
        "esconder-de-jogador",
        "jogador:7",
        &hide(3, true),
        Some("so_mestre"),
    );
    s.intent(
        "esconder-peca-de-jogador",
        "mestre",
        &hide(1, true),
        Some("peca_de_jogador"),
    );
    s.intent(
        "mostrar-a-que-esta-a-mostra",
        "mestre",
        &Intent::Show { piece: 1 },
        Some("nao_escondida"),
    );
    s.intent(
        "por-escondida-de-jogador",
        "mestre",
        &Intent::PlaceHidden {
            piece: 4,
            body: piece(300, 380, Owner::Player(7)),
        },
        Some("peca_de_jogador"),
    );
    // 30: pôr a peça 4 já escondida, perto do grupo
    let placed = s.intent(
        "por-escondida",
        "mestre",
        &Intent::PlaceHidden {
            piece: 4,
            body: piece(300, 380, Owner::Master),
        },
        None,
    );
    assert_eq!(placed["eventos"][1]["tipo"], Value::from("escondida"));
    // 31: mostrar a peça 4
    s.intent(
        "mostrar-a-peca-4",
        "mestre",
        &Intent::Show { piece: 4 },
        None,
    );
    // 32 a 39: a peça 4, à vista do grupo, vira aliada (ADR 0018, fatia d3), com e sem as intenções, escondida e
    // desmarcada, e as recusas
    let ally = |piece, shows_intents| Intent::Ally {
        piece,
        shows_intents,
    };
    s.intent("aliar-com-intencoes", "mestre", &ally(4, true), None);
    s.intent("aliar-de-novo", "mestre", &ally(4, true), Some("ja_aliado"));
    s.intent("aliar-sem-intencoes", "mestre", &ally(4, false), None);
    s.intent(
        "aliar-de-jogador",
        "jogador:7",
        &ally(4, true),
        Some("so_mestre"),
    );
    s.intent(
        "aliar-peca-de-jogador",
        "mestre",
        &ally(1, true),
        Some("peca_de_jogador"),
    );
    s.intent(
        "esconder-o-aliado",
        "mestre",
        &Intent::Hide {
            piece: 4,
            mark: false,
        },
        None,
    );
    s.intent("desaliar", "mestre", &Intent::Unally { piece: 4 }, None);
    s.intent(
        "desaliar-de-novo",
        "mestre",
        &Intent::Unally { piece: 4 },
        Some("nao_aliado"),
    );
    // 40 e 41: a ordem do jogador mirando a peça 3, escondida, e a que não existe: a mesma recusa (fatia c1)
    let at = |target| Intent::Order {
        piece: 1,
        order: Order::Approach {
            target,
            speed: 100,
            jump: false,
        },
    };
    let hidden = s.intent(
        "ordem-a-escondida",
        "jogador:7",
        &at(3),
        Some("ordem_invalida"),
    );
    let none = s.intent(
        "ordem-a-peca-que-nao-existe",
        "jogador:7",
        &at(99),
        Some("ordem_invalida"),
    );
    assert_eq!(hidden, none);
    // 42 e 43: uma peça do jogador fora da luta anda contra a peça 4, escondida: a rota para no contato, com o
    // esbarrou (fatia c2)
    s.intent(
        "por-a-peca-6",
        "mestre",
        &Intent::Place {
            piece: 6,
            body: piece(100, 380, Owner::Player(7)),
        },
        None,
    );
    let r = s.intent(
        "rota-que-esbarra",
        "jogador:7",
        &Intent::Move {
            piece: 6,
            route: vec![p(100, 380), p(450, 380)],
            expect: p(100, 380),
        },
        None,
    );
    assert_eq!(r["eventos"][0]["tipo"], Value::from("movida"));
    assert_eq!(r["eventos"][1]["tipo"], Value::from("esbarrou"));
    assert_eq!(r["eventos"][1]["em"]["peca"], Value::from(4));
    // 44 a 47: o alvo que sai da vista e o esbarrou do Tick (fatia c4). A peça 7 do Mestre, à vista, perto da 1; o
    // jogador manda a 1 segui-la; o Mestre a esconde, e na mesma intenção a ordem vira a de ir à marca; no
    // fechamento do Tick, a 1 para encostada na 7 escondida, com o esbarrou depois do `tick`
    s.intent(
        "por-a-peca-7",
        "mestre",
        &Intent::Place {
            piece: 7,
            body: piece(300, 300, Owner::Master),
        },
        None,
    );
    s.intent(
        "seguir-a-7",
        "jogador:7",
        &Intent::Order {
            piece: 1,
            order: Order::Follow {
                target: 7,
                speed: 100,
            },
        },
        None,
    );
    let r = s.intent("esconder-o-alvo", "mestre", &hide(7, true), None);
    assert_eq!(r["eventos"][0]["tipo"], Value::from("escondida"));
    assert_eq!(r["eventos"][1]["tipo"], Value::from("ordem"));
    assert_eq!(r["eventos"][1]["peca"], Value::from(1));
    let r = s.intent("fechar-com-esbarrao", "mestre", &Intent::CloseTick, None);
    assert_eq!(r["eventos"][0]["tipo"], Value::from("tick"));
    assert_eq!(r["eventos"][1]["tipo"], Value::from("esbarrou"));
    assert_eq!(r["eventos"][1]["peca"], Value::from(1));
    assert_eq!(r["eventos"][1]["em"]["peca"], Value::from(7));
    // 48: o Mestre revela a secreta, aberta desde o passo 1, à vista do grupo: ela vira porta comum no mapa dos
    // jogadores, e a vista e o lote deste passo já trazem os números do mapa novo
    let r = s.intent(
        "mestre-revela-a-secreta",
        "mestre",
        &Intent::Door {
            piece: None,
            wall: 2,
            action: DoorAction::Reveal,
        },
        None,
    );
    assert_eq!(r["eventos"][0]["revelou"], Value::Bool(true));
    declared(&mut s);
    s
}

/// Os passos 49 a 59: o Mestre declara por todos. A 3 passa para a frente da porta e volta à vista do grupo. O Mestre
/// declara pela 1 e pela 2, de jogadores, e pela 3, dele, e a 2 desiste. No fechamento seguinte a 1 e a 3 seguem em
/// curso: o grupo vê a ação da 1, e a da 3 só depois que ela vira aliada que mostra as intenções. Com a 1 na
/// Recuperação, a ação fora de hora.
fn declared(s: &mut Scene) {
    let phase = |s: &Scene, id: u32| {
        let b = Board::decode(&s.now()).unwrap_or_else(|e| bad(&format!("{e}")));
        b.clock().phase(id)
    };
    s.intent(
        "reposicionar-a-peca-3",
        "mestre",
        &Intent::Reposition {
            piece: 3,
            to: p(700, 450),
        },
        None,
    );
    s.intent(
        "mostrar-a-peca-3",
        "mestre",
        &Intent::Show { piece: 3 },
        None,
    );
    let action = Action {
        timing: Timing::new(1, 1, 2).unwrap_or_else(|_| bad("régua")),
        ..strike()
    };
    for id in [1, 2, 3] {
        s.intent(
            &format!("declarar-pela-peca-{id}"),
            "mestre",
            &Intent::Declare { piece: id, action },
            None,
        );
    }
    s.intent(
        "desistir-pela-peca-2",
        "mestre",
        &Intent::GiveUp { piece: 2 },
        None,
    );
    s.intent("fechar-com-acoes", "mestre", &Intent::CloseTick, None);
    assert_eq!(phase(s, 1), Some(TimingPhase::Blow(0)));
    assert_eq!(phase(s, 3), Some(TimingPhase::Blow(0)));
    s.intent(
        "aliar-a-que-age",
        "mestre",
        &Intent::Ally {
            piece: 3,
            shows_intents: true,
        },
        None,
    );
    s.intent("fechar-na-recuperacao", "mestre", &Intent::CloseTick, None);
    assert_eq!(phase(s, 1), Some(TimingPhase::Recovery));
    s.intent(
        "fora-de-hora-pela-peca-1",
        "mestre",
        &Intent::OffBeat { piece: 1, ticks: 2 },
        None,
    );
    s.intent("fechar-com-a-divida", "mestre", &Intent::CloseTick, None);
    // 60 a 62: fora da luta, a peça 6 passa por uma aliada de pé, e não termina sobre ela
    let near = Intent::Place {
        piece: 8,
        body: piece(170, 380, Owner::Player(7)),
    };
    s.intent("por-a-peca-8", "mestre", &near, None);
    let back = |x: i32| Intent::Move {
        piece: 6,
        route: vec![p(248, 380), p(x, 380)],
        expect: p(248, 380),
    };
    let on = s.intent(
        "rota-sobre-a-aliada",
        "jogador:7",
        &back(170),
        Some("sobre_aliado"),
    );
    assert_eq!(
        on["frase"],
        Value::from("não dá para parar em cima de um aliado")
    );
    s.intent("rota-pela-aliada", "jogador:7", &back(100), None);
    door_in_the_fight(s);
}

/// Os passos 63 em diante: a porta na luta. A 1, livre outra vez e ao lado da porta comum, aberta, com ordem de andar: com
/// a 3 no vão, a porta recusa; sem ela, a 1 para e começa a fechá-la, na mesma intenção. A porta muda no segundo fechamento.
/// Depois, a 2 vai de longe abri-la.
fn door_in_the_fight(s: &mut Scene) {
    let board = |s: &Scene| Board::decode(&s.now()).unwrap_or_else(|e| bad(&format!("{e}")));
    let state = |s: &Scene| board(s).doors().get(1).map(|d| d.state);
    let put = |piece, x, y| Intent::Reposition { piece, to: p(x, y) };
    s.intent(
        "fechar-ate-a-1-ficar-livre",
        "mestre",
        &Intent::CloseTick,
        None,
    );
    while board(s).clock().phase(1) != Some(TimingPhase::Idle) {
        s.intent(
            "fechar-ate-a-1-ficar-livre",
            "mestre",
            &Intent::CloseTick,
            None,
        );
    }
    assert_eq!(state(s), Some(DoorState::Open));
    s.intent("por-a-1-junto-da-porta", "mestre", &put(1, 440, 450), None);
    s.intent("por-a-3-no-vao", "mestre", &put(3, 500, 450), None);
    let order = Order::GoAlong {
        path: vec![p(300, 450)],
        speed: 100,
        jump: false,
    };
    s.intent(
        "andar-antes-da-porta",
        "jogador:7",
        &Intent::Order { piece: 1, order },
        None,
    );
    let shut = Intent::Door {
        piece: Some(1),
        wall: 1,
        action: DoorAction::Close,
    };
    s.intent(
        "porta-com-a-3-no-vao",
        "jogador:7",
        &shut,
        Some("vao_ocupado"),
    );
    s.intent("tirar-a-3-do-vao", "mestre", &put(3, 700, 450), None);
    let r = s.intent("fechar-a-porta-na-luta", "jogador:7", &shut, None);
    assert_eq!(r["eventos"][0]["tipo"], Value::from("ordem"));
    assert_eq!(r["eventos"][1]["tipo"], Value::from("relogio"));
    let r = s.intent(
        "fechar-no-preparo-da-porta",
        "mestre",
        &Intent::CloseTick,
        None,
    );
    assert_eq!(r["eventos"][0].get("portas"), None);
    let r = s.intent(
        "fechar-na-acao-da-porta",
        "mestre",
        &Intent::CloseTick,
        None,
    );
    assert!(r["eventos"][0].get("portas").is_some());
    assert_eq!(state(s), Some(DoorState::Closed));
    s.intent("por-a-2-longe-da-porta", "mestre", &put(2, 420, 200), None);
    let order = Order::Use {
        wall: 1,
        what: DoorUse::Open,
        path: vec![p(420, 390)],
        speed: 250,
    };
    s.intent(
        "ir-abrir-a-porta",
        "mestre",
        &Intent::Order { piece: 2, order },
        None,
    );
    let r = s.intent(
        "fechar-na-chegada-a-porta",
        "mestre",
        &Intent::CloseTick,
        None,
    );
    assert_eq!(r["eventos"][0]["usam"], Value::from(vec![2]));
    hidden_and_gone(s);
}

/// Os passos 77 e 78: pôr a peça 9 já escondida, à vista do grupo, e desfazer. Ela sai do mapa num pedido só, com dois
/// `desfeito`, e o grupo não recebe nada em nenhum dos dois.
fn hidden_and_gone(s: &mut Scene) {
    let base = s.snapshots.len() - 1;
    let before = Board::decode(&s.now()).unwrap_or_else(|e| bad(&format!("{e}")));
    let placed = s.intent(
        "por-a-peca-9-escondida",
        "mestre",
        &Intent::PlaceHidden {
            piece: 9,
            body: piece(250, 200, Owner::Master),
        },
        None,
    );
    let hidden = seq_of(&placed, 1);
    let log = s.log_after(base);
    let it = intent_to_json(&Intent::Undo {
        seq: hidden,
        until: None,
    })
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let reply = wire::undo_by_intent(&s.snapshots[base], &s.map_json, "mestre", &log, &it);
    let targets: Vec<Value> = [0, 1]
        .iter()
        .map(|&k| json(&reply)["eventos"][k]["evento"].clone())
        .collect();
    assert_eq!(targets, [Value::from(hidden), Value::from(hidden - 1)]);
    s.record(
        "desfazer-a-peca-9",
        format!(
            r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"evento":{hidden},"intencao":{it},"resposta":{reply}}}"#
        ),
        &reply,
    );
    let after = Board::decode(&s.now()).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(after.pieces(), before.pieces());
}

/// As leituras recusadas, contra o instantâneo do passo 4 do cenário (as três peças postas).
fn refusals(s: &Scene) -> BTreeMap<String, String> {
    let base = &s.snapshots[4];
    let deep = format!(
        r#"{{"v":1,"tipo":"mover","peca":1,"rota":{}1{},"visto":[0,0]}}"#,
        "[".repeat(16),
        "]".repeat(16)
    );
    let cases: Vec<(&str, &str, String, usize, &str)> = vec![
        (
            "campo-a-mais",
            "mestre",
            r#"{"v":1,"tipo":"tirar","peca":1,"x":0}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "campo-faltando",
            "mestre",
            r#"{"v":1,"tipo":"tirar"}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "campo-repetido",
            "mestre",
            r#"{"v":1,"tipo":"tirar","peca":1,"peca":2}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "tipo-desconhecido",
            "mestre",
            r#"{"v":1,"tipo":"voar","peca":1}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "versao-2",
            "mestre",
            r#"{"v":2,"tipo":"tirar","peca":1}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "versao-1-em-tipo-novo",
            "mestre",
            r#"{"v":1,"tipo":"esconder","peca":3,"marca":true}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "versao-1-em-aliar",
            "mestre",
            r#"{"v":1,"tipo":"aliar","peca":3,"mostra_intencoes":true}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "fracao",
            "mestre",
            r#"{"v":1,"tipo":"tirar","peca":1.5}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "fora-do-i64",
            "mestre",
            r#"{"v":1,"tipo":"tirar","peca":9223372036854775808}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "acima-do-inteiro-seguro",
            "mestre",
            r#"{"v":1,"tipo":"desfazer","evento":9007199254740992}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "fora-da-faixa",
            "mestre",
            r#"{"v":1,"tipo":"tirar","peca":-1}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "direcao-nao-reduzida",
            "mestre",
            r#"{"v":1,"tipo":"virar","peca":1,"direcao":[2,0]}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "malformado",
            "mestre",
            r#"{"v":1,"tipo":"tirar","peca":1"#.into(),
            0,
            "json_invalido",
        ),
        ("aninhamento", "mestre", deep, 0, "json_invalido"),
        (
            "acima-do-teto",
            "mestre",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            wire::MAX_JSON_BYTES,
            "json_invalido",
        ),
        (
            "papel-com-espaco",
            " mestre",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-maiusculo",
            "Mestre",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-sem-numero",
            "jogador:",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-zero-a-esquerda",
            "jogador:07",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-com-sinal",
            "jogador:+7",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-negativo",
            "jogador:-7",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-espaco-no-numero",
            "jogador: 7",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-fora-do-u32",
            "jogador:4294967296",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "papel_invalido",
        ),
        (
            "papel-jogador-0-vale",
            "jogador:0",
            r#"{"v":1,"tipo":"fechar_tick"}"#.into(),
            0,
            "so_mestre",
        ),
        (
            "desfazer-pela-intencao",
            "mestre",
            r#"{"v":1,"tipo":"desfazer","evento":4}"#.into(),
            0,
            "pede_historico",
        ),
        (
            "restaurar-pela-intencao",
            "mestre",
            r#"{"v":1,"tipo":"restaurar","evento":4}"#.into(),
            0,
            "pede_historico",
        ),
        (
            "desfazer-peca-pela-intencao",
            "mestre",
            r#"{"v":1,"tipo":"desfazer_peca","peca":1}"#.into(),
            0,
            "pede_historico",
        ),
        (
            "completar-quem-nao-faz-nada",
            "mestre",
            r#"{"v":1,"tipo":"completar","peca":1}"#.into(),
            0,
            "nada_a_completar",
        ),
        (
            "completar-de-jogador",
            "jogador:7",
            r#"{"v":1,"tipo":"completar","peca":1}"#.into(),
            0,
            "so_mestre",
        ),
        // as grafias que a versão 1 recusa (ADR 0017, item 5)
        (
            "menos-zero",
            "mestre",
            r#"{"v":1,"tipo":"tirar","peca":-0}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "bom",
            "mestre",
            "\u{feff}{\"v\":1,\"tipo\":\"tirar\",\"peca\":1}".into(),
            0,
            "json_invalido",
        ),
        (
            "escape-desnecessario",
            "mestre",
            r#"{"v":1,"tipo":"\u0074irar","peca":1}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "barra-escapada",
            "mestre",
            r#"{"v":1,"tipo":"tirar\/","peca":1}"#.into(),
            0,
            "json_invalido",
        ),
        // o escape curto e o \u00XX de controle são lidos: a recusa é a da palavra, não a do JSON
        (
            "escape-curto-lido",
            "mestre",
            r#"{"v":1,"tipo":"tira\nr","peca":1}"#.into(),
            0,
            "json_invalido",
        ),
        (
            "escape-de-controle-lido",
            "mestre",
            r#"{"v":1,"tipo":"tira\u000ar","peca":1}"#.into(),
            0,
            "json_invalido",
        ),
    ];
    let mut files = BTreeMap::new();
    for (name, role, it, pad, code) in cases {
        let full = format!("{it}{}", " ".repeat(pad));
        let reply = wire::intent(base, &s.map_json, role, &full);
        assert_eq!(
            json(&reply).get("recusa").and_then(Value::as_str),
            Some(code),
            "{name}: {reply}"
        );
        let role_text = text(&Value::String(role.to_string()));
        let it_text = text(&Value::String(it));
        files.insert(
            format!("recusas/{name}.json"),
            format!(
                r#"{{"chamada":"intencao","papel":{role_text},"intencao_texto":{it_text},"espacos_no_fim":{pad},"resposta":{reply}}}"#
            ),
        );
    }
    // a chamada desfazer, com o base e o histórico do passo 18: a leitura estrita, o tipo e o papel, nessa ordem
    let (from, to) = (14, 17);
    let log = {
        let all: Vec<String> = s.events[from + 1..=to].iter().flatten().cloned().collect();
        format!("[{}]", all.join(","))
    };
    let tick = seq_of(&s.replies[to], 0);
    let undo_tick = format!(r#"{{"v":1,"tipo":"desfazer","evento":{tick}}}"#);
    let undo_until =
        |last: u64| format!(r#"{{"v":1,"tipo":"desfazer","evento":{tick},"ate":{last}}}"#);
    // com o `ate` no próprio evento, a resposta é a de sem ele
    let ask = |it: &str| wire::undo_by_intent(&s.snapshots[from], &s.map_json, "mestre", &log, it);
    assert_eq!(ask(&undo_until(tick)), ask(&undo_tick));
    let undo_cases: [(&str, &str, &str, &str); 14] = [
        (
            "desfazer-outra-intencao",
            "mestre",
            r#"{"v":1,"tipo":"fechar_tick"}"#,
            "nao_e_desfazer",
        ),
        (
            "desfazer-outra-intencao-de-jogador",
            "jogador:7",
            r#"{"v":1,"tipo":"fechar_tick"}"#,
            "nao_e_desfazer",
        ),
        ("desfazer-de-jogador", "jogador:7", &undo_tick, "so_mestre"),
        (
            "desfazer-menos-zero",
            "mestre",
            r#"{"v":1,"tipo":"desfazer","evento":-0}"#,
            "json_invalido",
        ),
        (
            "desfazer-ate-de-jogador",
            "jogador:7",
            &undo_until(tick),
            "so_mestre",
        ),
        (
            "desfazer-ate-que-nao-e-o-ultimo",
            "mestre",
            &undo_until(tick + 1),
            "nao_e_o_ultimo",
        ),
        (
            "desfazer-ate-nulo",
            "mestre",
            r#"{"v":1,"tipo":"desfazer","evento":1,"ate":null}"#,
            "json_invalido",
        ),
        // o `restaurar` entra pela mesma chamada
        (
            "restaurar-sem-nada-desfeito",
            "mestre",
            r#"{"v":1,"tipo":"restaurar","evento":1}"#,
            "nada_a_refazer",
        ),
        (
            "restaurar-de-jogador",
            "jogador:7",
            r#"{"v":1,"tipo":"restaurar","evento":1}"#,
            "so_mestre",
        ),
        (
            "restaurar-com-ate",
            "mestre",
            r#"{"v":1,"tipo":"restaurar","evento":1,"ate":1}"#,
            "json_invalido",
        ),
        // o de uma peça só, também
        (
            "desfazer-peca-de-jogador",
            "jogador:7",
            r#"{"v":1,"tipo":"desfazer_peca","peca":1}"#,
            "so_mestre",
        ),
        (
            "refazer-peca-de-jogador",
            "jogador:7",
            r#"{"v":1,"tipo":"refazer_peca","peca":1}"#,
            "so_mestre",
        ),
        // sem mudança dela depois do base: a página desce a um mais antigo
        (
            "desfazer-peca-base-antiga",
            "mestre",
            r#"{"v":1,"tipo":"desfazer_peca","peca":99}"#,
            "base_antiga",
        ),
        (
            "desfazer-peca-com-evento",
            "mestre",
            r#"{"v":1,"tipo":"desfazer_peca","peca":1,"evento":1}"#,
            "json_invalido",
        ),
    ];
    for (name, role, it, code) in undo_cases {
        let reply = wire::undo_by_intent(&s.snapshots[from], &s.map_json, role, &log, it);
        assert_eq!(
            json(&reply).get("recusa").and_then(Value::as_str),
            Some(code),
            "{name}: {reply}"
        );
        let it_text = text(&Value::String(it.to_string()));
        files.insert(
            format!("recusas/{name}.json"),
            format!(
                r#"{{"chamada":"desfazer","papel":"{role}","base_passo":{from},"ate_passo":{to},"intencao_texto":{it_text},"resposta":{reply}}}"#
            ),
        );
    }
    files
}

/// O texto como o `jsonb` do Postgres o devolve: as chaves em ordem de tamanho e depois de bytes, com `", "` e
/// `": "` entre os tokens.
fn jsonb(v: &Value) -> String {
    match v {
        Value::Object(o) => {
            let mut keys: Vec<&String> = o.keys().collect();
            keys.sort_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)));
            let items: Vec<String> = keys
                .iter()
                .map(|k| {
                    format!(
                        "{}: {}",
                        text(&Value::String((*k).clone())),
                        jsonb(&o[k.as_str()])
                    )
                })
                .collect();
            format!("{{{}}}", items.join(", "))
        }
        Value::Array(a) => format!("[{}]", a.iter().map(jsonb).collect::<Vec<_>>().join(", ")),
        other => text(other),
    }
}

/// As grafias que a versão 1 aceita: o texto como o `jsonb` devolve (outra ordem, com espaço) e um escrito à mão,
/// com quebras de linha e tabulação entre os tokens. Cada um sai canônico.
fn accepted(s: &Scene) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut put = |name: &str,
                   what: &str,
                   given: String,
                   canonical: String,
                   step: usize,
                   rest: String| {
        let body = format!(
            r#"{{"leitura":"{what}","texto":{},"canonico":{},"instantaneo_passo":{step}{rest}}}"#,
            text(&Value::String(given)),
            text(&Value::String(canonical))
        );
        files.insert(format!("aceitas/{name}.json"), body);
    };
    // os eventos da partida, do jeito que o banco devolve
    for (name, step) in [
        ("evento-tick-do-jsonb", 17),
        ("evento-colocada-do-jsonb", 2),
    ] {
        let canonical = s.events[step][0].clone();
        let given = jsonb(&json(&canonical));
        assert_ne!(given, canonical);
        let e = event_from_json(&given).unwrap_or_else(|why| bad(&format!("{why}")));
        assert_eq!(event_to_json(&e).as_deref(), Ok(canonical.as_str()));
        // aplicado ao instantâneo de antes do passo, dá o mesmo que o canônico
        let before = &s.snapshots[step - 1];
        let reply = wire::apply(before, &s.map_json, &given);
        assert_eq!(reply, wire::apply(before, &s.map_json, &canonical));
        assert!(json(&reply).get("erro").is_none(), "{reply}");
        put(
            name,
            "evento",
            given,
            canonical,
            step - 1,
            format!(r#","resposta":{reply}"#),
        );
    }
    // a intenção escrita à mão, com o mesmo resultado da canônica, contra o instantâneo do passo 4
    let given = "{\n\t\"visto\" : [300, 200],\r\n\t\"rota\": [ [300,200] , [440,450] ],\n  \"peca\":1, \"tipo\" : \"mover\", \"v\":1\n}\n".to_string();
    let i = intent_from_json(&given).unwrap_or_else(|why| bad(&format!("{why}")));
    let canonical = intent_to_json(&i).unwrap_or_else(|why| bad(&format!("{why}")));
    let base = &s.snapshots[4];
    let reply = wire::intent(base, &s.map_json, "jogador:7", &given);
    assert_eq!(
        reply,
        wire::intent(base, &s.map_json, "jogador:7", &canonical)
    );
    assert!(json(&reply).get("eventos").is_some(), "{reply}");
    put(
        "intencao-com-espacos",
        "intencao",
        given,
        canonical,
        4,
        format!(r#","papel":"jogador:7","resposta":{reply}"#),
    );
    files
}

/// A vista dos jogadores depois de cada passo do cenário, cada uma com a memória da anterior (a do passo 0 sem
/// memória); a marca, com o estado do passo 4 (a porta fechada) e a memória do passo 7 (a peça 3 vista pela porta
/// aberta); e as três recusas da chamada `vista`.
fn views(s: &Scene) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut before = String::new();
    let mut seen = Vec::new();
    for (n, snap) in s.snapshots.iter().enumerate() {
        let reply = wire::view(snap, &s.map_json, "jogadores", &before, KEY);
        let got = json(&reply);
        let view = got
            .get("vista")
            .map(text)
            .unwrap_or_else(|| bad(&format!("vista {n}: {reply}")));
        let previous = if before.is_empty() {
            "null".to_string()
        } else {
            before.clone()
        };
        files.insert(
            format!("vistas/{n:02}.json"),
            format!(
                r#"{{"chamada":"vista","instantaneo_passo":{n},"audiencia":"jogadores","chave":"{KEY}","vista_anterior":{previous},"resposta":{reply}}}"#
            ),
        );
        before = view;
        seen.push(before.clone());
    }
    let base = &s.snapshots[4];
    let reply = wire::view(base, &s.map_json, "jogadores", &seen[7], KEY);
    assert!(
        json(&reply)["vista"]["marcas"]
            .as_array()
            .is_some_and(|m| m.len() == 1),
        "{reply}"
    );
    files.insert(
        "vistas/marca.json".to_string(),
        format!(
            r#"{{"chamada":"vista","instantaneo_passo":4,"audiencia":"jogadores","chave":"{KEY}","vista_anterior":{},"resposta":{reply}}}"#,
            seen[7]
        ),
    );
    let upper = KEY.to_uppercase();
    for (name, audience, previous, key) in [
        ("vista-do-mestre", "mestre", "", KEY),
        ("vista-de-um-jogador", "jogador:7", "", KEY),
        ("vista-anterior-invalida", "jogadores", "{}", KEY),
        ("vista-chave-invalida", "jogadores", "", upper.as_str()),
        ("vista-sem-chave", "jogadores", "", ""),
    ] {
        let reply = wire::view(base, &s.map_json, audience, previous, key);
        assert!(json(&reply).get("erro").is_some(), "{name}: {reply}");
        assert!(!reply.contains(&upper), "{name}: a chave na resposta");
        let previous = serde_json::to_string(previous).unwrap_or_else(|e| bad(&format!("{e}")));
        files.insert(
            format!("recusas/{name}.json"),
            format!(
                r#"{{"chamada":"vista","instantaneo_passo":4,"audiencia":"{audience}","chave":"{key}","vista_anterior_texto":{previous},"resposta":{reply}}}"#
            ),
        );
    }
    files
}

/// O lote dos jogadores em cada passo do cenário, encadeado pela vista que o servidor guarda (ADR 0018, fatia b),
/// e as leituras recusadas do lote e dos eventos.
fn batches(s: &Scene) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut before = String::new();
    for (n, snap) in s.snapshots.iter().enumerate() {
        let events = format!("[{}]", s.events[n].join(","));
        let reply = wire::filter(&before, snap, &s.map_json, "jogadores", &events, KEY);
        let got = json(&reply);
        let view = got
            .get("vista")
            .map(text)
            .unwrap_or_else(|| bad(&format!("lote {n}: {reply}")));
        // a prova central, pela chamada do navegador
        if let Some(lot) = got.get("lote").filter(|l| !l.is_null()) {
            let applied = wire::apply_batch(&before, &text(lot));
            if !before.is_empty() {
                assert_eq!(
                    applied,
                    format!(r#"{{"vista":{view},"hash_visao":{}}}"#, got["hash_visao"]),
                    "lote {n}"
                );
            }
        } else {
            assert_eq!(view, before, "lote nulo {n}");
        }
        let previous = if before.is_empty() {
            "null".to_string()
        } else {
            before.clone()
        };
        files.insert(
            format!("lotes/{n:02}.json"),
            format!(
                r#"{{"chamada":"filtrar","vista_anterior":{previous},"instantaneo_passo":{n},"audiencia":"jogadores","chave":"{KEY}","eventos_passo":{n},"resposta":{reply}}}"#
            ),
        );
        // a 3 do Mestre, à vista, age: o grupo só o sabe quando ela vira aliada que mostra as intenções
        if (50..=59).contains(&n) {
            let three = json(&wire::audience_number(KEY, "jogadores", 3))["numero"].clone();
            let shown = json(&view)["pecas"]
                .as_array()
                .and_then(|l| l.iter().find(|q| q["peca"] == three).cloned())
                .unwrap_or_else(|| bad(&format!("a 3 fora da vista no passo {n}")));
            assert_eq!(!shown["fase"].is_null(), n >= 56, "passo {n}");
            assert_eq!(got["lote"].is_null(), n == 53, "passo {n}");
        }
        before = view;
    }
    let base = &s.snapshots[4];
    let reply = wire::filter("", base, &s.map_json, "jogadores", "[{}]", KEY);
    assert_eq!(json(&reply)["erro"], "eventos_invalidos", "{reply}");
    files.insert(
        "recusas/filtrar-eventos-invalidos.json".to_string(),
        format!(
            r#"{{"chamada":"filtrar","vista_anterior_texto":"","instantaneo_passo":4,"audiencia":"jogadores","chave":"{KEY}","eventos_texto":"[{{}}]","resposta":{reply}}}"#
        ),
    );
    // a mesma peça em sumiu e em apareceu
    let view = wire::view(base, &s.map_json, "jogadores", "", KEY);
    let view = text(&json(&view)["vista"]);
    let lot = r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[{"op":"sumiu","peca":1},{"op":"sumiu","peca":1}],"narracao":[]}"#;
    for (name, lot, code) in [
        ("lote-repetido", lot, "lote_invalido"),
        (
            "lote-que-nao-casa",
            r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[{"op":"sumiu","peca":9}],"narracao":[]}"#,
            "lote_nao_casa",
        ),
    ] {
        let reply = wire::apply_batch(&view, lot);
        assert_eq!(json(&reply)["erro"], code, "{reply}");
        let lot = serde_json::to_string(lot).unwrap_or_else(|e| bad(&format!("{e}")));
        files.insert(
            format!("recusas/{name}.json"),
            format!(
                r#"{{"chamada":"aplicar_lote","vista":{view},"lote_texto":{lot},"resposta":{reply}}}"#
            ),
        );
    }
    files
}

/// Troca os números de peça (`peca`, `alvo`) do JSON da intenção pelos da audiência dos jogadores.
fn to_players(v: &mut Value) {
    match v {
        Value::Object(o) => {
            for (k, x) in o.iter_mut() {
                match (k.as_str(), x.as_u64()) {
                    ("peca" | "alvo", Some(n)) => {
                        let n = u32::try_from(n).unwrap_or_else(|_| bad("peca"));
                        *x = json(&wire::audience_number(KEY, "jogadores", n))["numero"].clone();
                    }
                    _ => to_players(x),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(to_players),
        _ => {}
    }
}

/// A prévia do jogador (ADR 0018, item 11, fatia c3): cada intenção de jogador da partida, pela vista que o grupo
/// tinha antes dela (a de `vistas/`, encadeada) e pelo mapa dos jogadores, nos números da audiência. A recusa é a
/// do servidor, código e frase; e a intenção que vale vale na prévia, com os mesmos eventos, fora a divergência
/// aceita que a partida tem: a rota que o servidor corta na escondida (o `esbarrou`) passa inteira na prévia.
fn previews(s: &Scene) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let map = Map::from_json(&s.map_json).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut chain = Vec::new();
    let mut before = String::new();
    for snap in &s.snapshots {
        let got = json(&wire::view(snap, &s.map_json, "jogadores", &before, KEY));
        before = text(&got["vista"]);
        chain.push(before.clone());
    }
    let mut players = None;
    for (name, file) in &s.files {
        let Some(rest) = name.strip_prefix("cenario/") else {
            continue;
        };
        let f = json(file);
        let role = f["papel"].as_str().unwrap_or("");
        if f["chamada"] != "intencao" || !role.starts_with("jogador:") {
            continue;
        }
        let n: usize = rest[..2].parse().unwrap_or_else(|_| bad(name));
        let board = Board::decode(&s.snapshots[n - 1]).unwrap_or_else(|e| bad(&format!("{e}")));
        let map_json = board.doors().players_map(&map).0.players_text();
        // o mapa dos jogadores vai uma vez, em `mapa-jogadores.json`, e muda quando a secreta é revelada, no passo 48: as
        // intenções de depois não têm prévia gravada (o `sobre_aliado` da prévia é do `board_view`)
        if n > 48 {
            continue;
        }
        assert!(players.as_ref().is_none_or(|p| p == &map_json), "{name}");
        players = Some(map_json.clone());
        let mut intent = f["intencao"].clone();
        to_players(&mut intent);
        let intent = text(&intent);
        let reply = wire::preview(&chain[n - 1], &map_json, role, &intent);
        let got = json(&reply);
        let server = &f["resposta"];
        assert_eq!(got.get("recusa"), server.get("recusa"), "{name}: {reply}");
        assert_eq!(got.get("frase"), server.get("frase"), "{name}: {reply}");
        if server.get("recusa").is_none() {
            let kinds = |v: &Value| -> Vec<Value> {
                v["eventos"]
                    .as_array()
                    .map(|l| {
                        l.iter()
                            .map(|e| {
                                let mut e = e.clone();
                                if let Some(o) = e.as_object_mut() {
                                    o.retain(|k, _| k != "v" && k != "seq");
                                }
                                e
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            // os eventos do servidor nos números da audiência
            let mut theirs = Value::Array(kinds(server));
            to_players(&mut theirs);
            let bumped = theirs
                .as_array()
                .and_then(|l| l.last())
                .is_some_and(|e| e["tipo"] == "esbarrou");
            if bumped {
                // a prévia anda a rota pedida, que começa onde a do servidor começa
                let ours = kinds(&got);
                assert_eq!(ours.len(), 1, "{name}: {reply}");
                assert_eq!(ours[0]["tipo"], "movida", "{name}: {reply}");
                assert_eq!(ours[0]["caminho"][0], theirs[0]["caminho"][0], "{name}");
                assert_eq!(
                    f["intencao"]["rota"].as_array().map(Vec::len),
                    ours[0]["caminho"].as_array().map(Vec::len),
                    "{name}"
                );
            } else {
                assert_eq!(Value::Array(kinds(&got)), theirs, "{name}: {reply}");
            }
        }
        files.insert(
            format!("previa/{rest}"),
            format!(
                r#"{{"chamada":"previa","vista_passo":{},"papel":"{role}","intencao":{intent},"resposta":{reply}}}"#,
                n - 1
            ),
        );
    }
    if let Some(p) = players {
        files.insert("mapa-jogadores.json".to_string(), p);
    }
    files
}
/// A intenção do jogador pela chamada dele (ADR 0018, item 11, fatia c5): cada intenção de jogador da partida, no
/// estado de antes dela e nos números da audiência, dá ao servidor a mesma resposta do passo do cenário (os eventos
/// e o estado, ou a recusa e a frase), mais o `jogador`: `{"ok":true}`, ou a recusa e a frase do servidor. E os
/// casos de fora da partida: o que só o Mestre declara (com a peça dele e com peça nenhuma), o número de peça nenhuma,
/// a intenção acima do teto, o JSON torto, o papel do Mestre e a chave inválida.
fn players(s: &Scene) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for (name, file) in &s.files {
        let Some(rest) = name.strip_prefix("cenario/") else {
            continue;
        };
        let f = json(file);
        let role = f["papel"].as_str().unwrap_or("");
        if f["chamada"] != "intencao" || !role.starts_with("jogador:") {
            continue;
        }
        let n: usize = rest[..2].parse().unwrap_or_else(|_| bad(name));
        let mut intent = f["intencao"].clone();
        to_players(&mut intent);
        let intent = text(&intent);
        let reply = wire::player_intent(&s.snapshots[n - 1], &s.map_json, role, &intent, KEY);
        let mut got = json(&reply);
        let to_player = got
            .as_object_mut()
            .and_then(|o| o.shift_remove("jogador"))
            .unwrap_or_else(|| bad(&format!("{name}: sem jogador")));
        let server = &f["resposta"];
        assert_eq!(&got, server, "{name}: {reply}");
        let want = match server.get("recusa") {
            Some(code) => serde_json::json!({"recusa": code, "frase": server["frase"]}),
            None => serde_json::json!({"ok": true}),
        };
        assert_eq!(to_player, want, "{name}");
        files.insert(
            format!("jogador/{rest}"),
            format!(
                r#"{{"chamada":"intencao_jogador","instantaneo_passo":{},"papel":"{role}","chave":"{KEY}","intencao":{intent},"resposta":{reply}}}"#,
                n - 1
            ),
        );
    }
    // fora da partida, no estado do passo 4
    let base = &s.snapshots[4];
    let board = Board::decode(base).unwrap_or_else(|e| bad(&format!("{e}")));
    let nobody = (0..1_000)
        .map(|n| u32::MAX - n)
        .find(|&n| {
            let p = json(&wire::piece_of_number(KEY, "jogadores", n))["peca"]
                .as_u64()
                .and_then(|p| u32::try_from(p).ok())
                .unwrap_or_else(|| bad("volta"));
            !board.pieces().contains(p)
        })
        .unwrap_or_else(|| bad("todo número é peça"));
    let face = format!(r#"{{"v":1,"tipo":"virar","peca":{nobody},"direcao":[1,0]}}"#);
    // a maior que vale: a rota de 256 pontos nos extremos do mapa
    let biggest = intent_to_json(&Intent::Move {
        piece: nobody,
        route: (0..256)
            .map(|k| p(if k % 2 == 0 { -32_767 } else { 32_767 }, -32_767))
            .collect(),
        expect: p(-32_767, -32_767),
    })
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(
        biggest.len() < wire::MAX_PLAYER_INTENT_BYTES,
        "{}",
        biggest.len()
    );
    let over = format!(
        "{biggest}{}",
        " ".repeat(wire::MAX_PLAYER_INTENT_BYTES + 1 - biggest.len())
    );
    // exatamente no teto ainda vale
    let at = format!(
        "{biggest}{}",
        " ".repeat(wire::MAX_PLAYER_INTENT_BYTES - biggest.len())
    );
    let upper = KEY.to_uppercase();
    // o que só o Mestre declara (item 11): a peça 1, do jogador 7, e o número de peça nenhuma dão a mesma resposta
    let mine = json(&wire::audience_number(KEY, "jogadores", 1))["numero"].to_string();
    let run = r#""acao":{"regua":[2,1,2],"tipo":"corrida","investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false}"#;
    let declare = format!(r#"{{"v":1,"tipo":"declarar","peca":{mine},{run}}}"#);
    let declare_nobody = format!(r#"{{"v":1,"tipo":"declarar","peca":{nobody},{run}}}"#);
    let give_up = format!(r#"{{"v":1,"tipo":"desistir","peca":{mine}}}"#);
    let off_beat = format!(r#"{{"v":1,"tipo":"fora_de_hora","peca":{mine},"ticks":1}}"#);
    let off_beat_move = format!(
        r#"{{"v":1,"tipo":"andar_fora_de_hora","peca":{mine},"rota":[[300,200],[300,150]],"visto":[300,200],"area":false}}"#
    );
    let declares = [
        ("declarar", &declare),
        ("declarar-por-peca-nenhuma", &declare_nobody),
        ("desistir", &give_up),
        ("fora-de-hora", &off_beat),
        ("andar-fora-de-hora", &off_beat_move),
    ]
    .map(|(case, intent)| {
        let code = "mestre_declara";
        (case, "jogador:7", intent.as_str(), KEY, code, code)
    });
    for (case, role, intent, key, code, to_player) in declares.into_iter().chain([
        (
            "numero-de-peca-nenhuma",
            "jogador:7",
            face.as_str(),
            KEY,
            "nao_e_sua",
            "nao_e_sua",
        ),
        (
            "a-maior-intencao",
            "jogador:7",
            biggest.as_str(),
            KEY,
            "nao_e_sua",
            "nao_e_sua",
        ),
        (
            "no-teto",
            "jogador:7",
            at.as_str(),
            KEY,
            "nao_e_sua",
            "nao_e_sua",
        ),
        (
            "acima-do-teto",
            "jogador:7",
            over.as_str(),
            KEY,
            "intencao_grande",
            "intencao_grande",
        ),
        (
            "json-torto",
            "jogador:7",
            "{",
            KEY,
            "json_invalido",
            "json_invalido",
        ),
        (
            "papel-do-mestre",
            "mestre",
            face.as_str(),
            KEY,
            "nao_e_jogador",
            "erro_do_servidor",
        ),
        (
            "chave-invalida",
            "jogador:7",
            face.as_str(),
            upper.as_str(),
            "chave_invalida",
            "erro_do_servidor",
        ),
    ]) {
        let reply = wire::player_intent(base, &s.map_json, role, intent, key);
        let got = json(&reply);
        assert_eq!(got["recusa"], code, "{case}: {reply}");
        assert_eq!(got["jogador"]["recusa"], to_player, "{case}: {reply}");
        assert!(!reply.contains(&upper), "{case}: a chave na resposta");
        let intent = serde_json::to_string(intent).unwrap_or_else(|e| bad(&format!("{e}")));
        files.insert(
            format!("jogador/{case}.json"),
            format!(
                r#"{{"chamada":"intencao_jogador","instantaneo_passo":4,"papel":"{role}","chave":"{key}","intencao_texto":{intent},"resposta":{reply}}}"#
            ),
        );
    }
    files
}

/// O Mestre declara a outra ação da peça 1, pela chamada `intencao`: a que vale, e as recusas da régua (com dois Ticks de Ação,
/// sem Preparo, comprida demais) e do momento (a peça fora da luta e a que não existe).
fn others(s: &Scene) -> BTreeMap<String, String> {
    let flags = r#""investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false"#;
    let ask = |piece: u32, ruler: &str| {
        format!(
            r#"{{"v":1,"tipo":"declarar","peca":{piece},"acao":{{"regua":{ruler},"tipo":"outra",{flags}}}}}"#
        )
    };
    let bad_ruler = Some("json_invalido");
    let longest = format!("[1,1,{}]", MAX_CYCLE_TICKS - 2);
    let longer = format!("[1,1,{}]", MAX_CYCLE_TICKS - 1);
    let mut files = BTreeMap::new();
    for (case, step, piece, ruler, code) in [
        ("vale", 14, 1, "[2,1,1]", None),
        ("a-mais-curta", 14, 1, "[1,1,0]", None),
        ("a-mais-longa", 14, 1, longest.as_str(), None),
        ("longa-demais", 14, 1, longer.as_str(), bad_ruler),
        ("sem-preparo", 14, 1, "[0,1,1]", bad_ruler),
        ("dois-ticks-de-acao", 14, 1, "[2,2,1]", bad_ruler),
        (
            "fora-da-luta",
            4,
            1,
            "[2,1,1]",
            Some("relogio_fora_do_relogio"),
        ),
        (
            "peca-que-nao-existe",
            14,
            999,
            "[2,1,1]",
            Some("peca_desconhecida"),
        ),
    ] {
        let intent = ask(piece, ruler);
        let reply = wire::intent(&s.snapshots[step], &s.map_json, "mestre", &intent);
        assert_eq!(json(&reply)["recusa"].as_str(), code, "{case}: {reply}");
        files.insert(
            format!("outra/{case}.json"),
            format!(
                r#"{{"chamada":"intencao","instantaneo_passo":{step},"papel":"mestre","intencao":{intent},"resposta":{reply}}}"#
            ),
        );
    }
    files
}

/// O mapa dos jogadores pela chamada do servidor (ADR 0018, item 12). Até o passo 47 não há secreta revelada, e ele é
/// byte a byte o `mapa-jogadores.json` que a prévia usa. No 48, o Mestre revelou a secreta, e ela já é porta comum. O
/// `revelada.json` é o mesmo a partir do passo 4, com a revelação em `antes`. E as duas falhas: o instantâneo de outro
/// mapa e o que não se lê.
fn players_maps(s: &Scene) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let map = Map::from_json(&s.map_json).unwrap_or_else(|e| bad(&format!("{e}")));
    for n in [0, 4, 47, 48] {
        let reply = wire::players_map(&s.snapshots[n], &s.map_json);
        let board = Board::decode(&s.snapshots[n]).unwrap_or_else(|e| bad(&format!("{e}")));
        let players = board.doors().players_map(&map).0.players_text();
        assert_eq!(reply, format!(r#"{{"mapa":{players}}}"#), "passo {n}");
        files.insert(
            format!("mapa-jogadores/{n:02}.json"),
            format!(r#"{{"chamada":"mapa_jogadores","instantaneo_passo":{n},"resposta":{reply}}}"#),
        );
    }
    let reveal = intent_to_json(&Intent::Door {
        piece: None,
        wall: 2,
        action: DoorAction::Reveal,
    })
    .unwrap_or_else(|e| bad(&format!("{e}")));
    let revealed = json(&wire::intent(
        &s.snapshots[4],
        &s.map_json,
        "mestre",
        &reveal,
    ));
    let snap = b64_decode(
        revealed["instantaneo"]
            .as_str()
            .unwrap_or_else(|| bad(&format!("revelar: {revealed}"))),
    );
    let reply = wire::players_map(&snap, &s.map_json);
    let before = json(&wire::players_map(&s.snapshots[4], &s.map_json));
    let after = json(&reply);
    let doors = |v: &Value| {
        v["mapa"]["muros"]
            .as_array()
            .map_or(0, |l| l.iter().filter(|w| w.get("tipo").is_some()).count())
    };
    assert_eq!(doors(&after), doors(&before) + 1, "{reply}");
    files.insert(
        "mapa-jogadores/revelada.json".to_string(),
        format!(
            r#"{{"chamada":"mapa_jogadores","instantaneo_passo":4,"antes":{{"papel":"mestre","intencao":{reveal}}},"resposta":{reply}}}"#
        ),
    );
    // o instantâneo de outro mapa: o mesmo mapa com outro nome
    let other = s
        .map_json
        .replacen(r#""nome":"Sala da mesa""#, r#""nome":"Outra sala""#, 1);
    assert_ne!(other, s.map_json);
    for (name, snap, map_json, code) in [
        (
            "outro-mapa",
            s.snapshots[4].as_slice(),
            other.as_str(),
            "mapa_errado",
        ),
        (
            "instantaneo-invalido",
            &[1_u8, 2, 3][..],
            s.map_json.as_str(),
            "instantaneo_invalido",
        ),
    ] {
        let reply = wire::players_map(snap, map_json);
        assert_eq!(json(&reply)["erro"], code, "{name}: {reply}");
        let map_text = if map_json == s.map_json {
            "null".to_string()
        } else {
            map_json.to_string()
        };
        files.insert(
            format!("recusas/mapa-jogadores-{name}.json"),
            format!(
                r#"{{"chamada":"mapa_jogadores","instantaneo_base64":"{}","mapa_outro":{map_text},"resposta":{reply}}}"#,
                wire::base64(snap)
            ),
        );
    }
    files
}

/// O número por audiência (ADR 0018, item 13): o vetor fixo da permutação, para o servidor e o Node conferirem a
/// mesma conta, com os extremos e as duas chaves; a volta de um número da vista à peça; e as recusas da volta.
fn numbers(s: &Scene) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    let mut pairs = Vec::new();
    for key in [KEY, KEY2] {
        for piece in [
            0,
            1,
            2,
            3,
            4,
            5,
            255,
            256,
            65_535,
            65_536,
            1_000_000,
            u32::MAX - 1,
            u32::MAX,
        ] {
            let reply = wire::audience_number(key, "jogadores", piece);
            let number = json(&reply)["numero"]
                .as_u64()
                .unwrap_or_else(|| bad(&reply));
            pairs.push(format!(
                r#"{{"chave":"{key}","audiencia":"jogadores","peca":{piece},"numero":{number}}}"#
            ));
        }
    }
    files.insert(
        "numero/vetor.json".to_string(),
        format!("[{}]", pairs.join(",")),
    );
    // a volta: o número de uma peça da vista do passo 4, e um número de peça nenhuma
    let base = &s.snapshots[4];
    let view = json(&wire::view(base, &s.map_json, "jogadores", "", KEY));
    let first = view["vista"]["pecas"][0]["peca"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or_else(|| bad("a vista sem peça"));
    let numero = |n: u32| json(&wire::audience_number(KEY, "jogadores", n))["numero"].clone();
    let board = Board::decode(base).unwrap_or_else(|e| bad(&format!("{e}")));
    let back = |n: u32| {
        let reply = wire::piece_of_number(KEY, "jogadores", n);
        json(&reply)["peca"]
            .as_u64()
            .and_then(|p| u32::try_from(p).ok())
            .unwrap_or_else(|| bad(&reply))
    };
    let nobody = (0..1_000)
        .map(|n| u32::MAX - n)
        .find(|&n| !board.pieces().contains(back(n)))
        .unwrap_or_else(|| bad("todo número é peça"));
    for (name, key, audience, number) in [
        ("peca-do-numero", KEY, "jogadores", first),
        ("peca-de-numero-nenhum", KEY, "jogadores", nobody),
        ("peca-do-numero-chave-invalida", "", "jogadores", first),
        ("peca-do-numero-do-mestre", KEY, "mestre", first),
    ] {
        let reply = wire::piece_of_number(key, audience, number);
        match name {
            "peca-do-numero" => assert_eq!(numero(back(first)), Value::from(first), "{reply}"),
            "peca-de-numero-nenhum" => assert_eq!(numero(back(nobody)), Value::from(nobody)),
            _ => assert!(json(&reply).get("erro").is_some(), "{name}: {reply}"),
        }
        files.insert(
            format!("numero/{name}.json"),
            format!(
                r#"{{"chamada":"peca_do_numero","chave":"{key}","audiencia":"{audience}","numero":{number},"resposta":{reply}}}"#
            ),
        );
    }
    // para o jogador 7, a resposta final (a volta e a intenção) é a mesma, byte a byte, para o número de peça
    // nenhuma, o da peça de outro jogador (a 2) e o da peça do Mestre (a 3)
    let finally_at = |snap: &[u8], n: u32| {
        let p = back(n);
        wire::intent(
            snap,
            &s.map_json,
            "jogador:7",
            &format!(r#"{{"v":1,"tipo":"virar","peca":{p},"direcao":[1,0]}}"#),
        )
    };
    let finally = |n: u32| finally_at(base, n);
    let refused = finally(nobody);
    assert!(refused.contains("nao_e_sua"), "{refused}");
    for piece in [2, 3] {
        let n = u32::try_from(numero(piece).as_u64().unwrap_or(0)).unwrap_or(0);
        assert_eq!(finally(n), refused, "peça {piece}");
    }
    // e a peça 4, posta escondida no passo 30 (fatia d2) e aliada escondida no 37 (fatia d3), dá a mesma resposta
    let four = u32::try_from(numero(4).as_u64().unwrap_or(0)).unwrap_or(0);
    for step in [30, 37] {
        let at = &s.snapshots[step];
        assert_eq!(finally_at(at, four), finally_at(at, nobody), "passo {step}");
        assert!(finally_at(at, four).contains("nao_e_sua"));
    }
    let ally = Board::decode(&s.snapshots[37]).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(ally.allies().contains(4) && ally.hidden().contains(4));
    files
}

/// O mapa das fixtures do chão visto: a parede com a porta 1, o fosso do outro lado, com a beira, a rampa e o charco do lado
/// do grupo, e uma mureta.
const FLOOR_MAP: &str = r#"{"version":4,"nome":"chao","fonte":"Centelha","licenca":"x","largura":600,"altura":400,
"regioes":[{"tipo":"piso","pontos":[[400,0],[600,0],[600,400],[400,400]],"altura":-250},
{"tipo":"piso","pontos":[[50,50],[200,50],[200,150],[50,150]],"rampa":{"de":[50,100,0],"ate":[200,100,60]}},
{"tipo":"terreno-dificil","pontos":[[50,250],[150,250],[150,350],[50,350]]}],
"muros":[{"de":[300,0],"ate":[300,150],"espessura":10,"tapa":true},
{"de":[300,150],"ate":[300,250],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"},
{"de":[300,250],"ate":[300,400],"espessura":10,"tapa":true},
{"de":[200,300],"ate":[250,300],"espessura":10,"tapa":true,"base":-10,"topo":90}],
"beiras":[{"de":[400,0],"ate":[400,400]}]}"#;

/// O pedido do jogador com a vista que o servidor guardou, `chao-ordem/`: a peça à porta aberta, com o fosso de que ela só vê a
/// beira. A rota para lá é cortada e não recusa; o muro recusa; a encostada na beira não sai do lugar; e a vista sem o chão
/// (`""`) dá a resposta de sempre, que é a da `intencao_jogador`.
fn floor_orders(map_json: &str, snapshot: &[u8], view: &str) -> BTreeMap<String, String> {
    let number = json(&wire::audience_number(KEY, "jogadores", 1))["numero"].to_string();
    let to_edge = r#"{"recusa":"sem_passagem","frase":"a peça não passa dali"}"#;
    let go = |from: &str, to: &str| {
        format!(r#"{{"v":1,"tipo":"mover","peca":{number},"rota":[{from},{to}],"visto":{from}}}"#)
    };
    let edge = json(&wire::player_intent_seen(
        snapshot,
        map_json,
        "jogador:7",
        &go("[360,200]", "[550,200]"),
        KEY,
        view,
    ));
    let at_edge = b64_decode(edge["instantaneo"].as_str().unwrap_or_default());
    let stop = &edge["eventos"][0]["caminho"][1];
    let stop = text(stop);
    let mut files = BTreeMap::new();
    for (case, snapshot, intent, view, jogador) in [
        (
            "a-beira-corta",
            snapshot,
            go("[360,200]", "[550,200]"),
            view,
            r#"{"ok":true}"#,
        ),
        (
            "encostada-na-beira",
            at_edge.as_slice(),
            go(&stop, "[550,200]"),
            view,
            to_edge,
        ),
        (
            "o-muro-recusa",
            snapshot,
            go("[360,200]", "[250,350]"),
            view,
            "",
        ),
        (
            "sem-o-chao-na-vista",
            snapshot,
            go("[360,200]", "[550,200]"),
            "",
            "",
        ),
        (
            "vista-invalida",
            snapshot,
            go("[360,200]", "[550,200]"),
            "{}",
            "",
        ),
    ] {
        let reply = wire::player_intent_seen(snapshot, map_json, "jogador:7", &intent, KEY, view);
        let told = text(&json(&reply)["jogador"]);
        if !jogador.is_empty() {
            assert_eq!(told, jogador, "{case}: {reply}");
        }
        assert_eq!(
            told.contains("erro_do_servidor"),
            case == "vista-invalida",
            "{case}: {reply}"
        );
        if view.is_empty() {
            let plain = wire::player_intent(snapshot, map_json, "jogador:7", &intent, KEY);
            assert_eq!(reply, plain, "{case}");
            assert!(told.contains("recusa"), "{case}: {reply}");
        }
        let view = serde_json::to_string(view).unwrap_or_else(|e| bad(&format!("{e}")));
        files.insert(
            format!("chao-ordem/{case}.json"),
            format!(
                r#"{{"chamada":"intencao_jogador_vista","instantaneo_base64":"{}","papel":"jogador:7","chave":"{KEY}","intencao":{intent},"vista_texto":{view},"resposta":{reply}}}"#,
                wire::base64(snapshot)
            ),
        );
    }
    files
}

/// O chão visto, `chao/`: a vista que nasce com ele, os lotes encadeados até o desfazer, e o mapa dos jogadores sem o chão.
fn seen_floor() -> BTreeMap<String, String> {
    let map_json = Map::from_json(FLOOR_MAP)
        .unwrap_or_else(|e| bad(&format!("{e}")))
        .to_json();
    let mut files = BTreeMap::from([("mapa-chao.json".to_string(), map_json.clone())]);
    let first = json(&wire::new_combat(&map_json, "pgr"));
    let base = b64_decode(first["instantaneo"].as_str().unwrap_or_default());
    let place = |id: u32, x: i32, y: i32, owner: Owner| Intent::Place {
        piece: id,
        body: piece(x, y, owner),
    };
    let to = |piece: u32, x: i32, y: i32| Intent::Reposition { piece, to: p(x, y) };
    let door = |action: DoorAction| Intent::Door {
        piece: None,
        wall: 1,
        action,
    };
    let steps = [
        Some(place(1, 250, 200, Owner::Player(7))),
        // longe do grupo: nem lote, nem chão
        Some(place(2, 550, 350, Owner::Master)),
        Some(door(DoorAction::Open)),
        Some(to(1, 360, 200)),
        Some(door(DoorAction::Close)),
        // o desfazer da porta: a vista inteira, com tudo o que já se viu
        None,
    ];
    let (mut now, mut log, mut before) = (base.clone(), Vec::<String>::new(), "chao".to_string());
    for n in 0..=steps.len() {
        let events = match n.checked_sub(1).and_then(|k| steps.get(k)) {
            None => Vec::new(),
            Some(step) => {
                let all = format!("[{}]", log.join(","));
                let seq = u64::try_from(log.len()).unwrap_or(0);
                let reply = match step {
                    Some(i) => {
                        let i = intent_to_json(i).unwrap_or_else(|e| bad(&format!("{e}")));
                        wire::intent(&now, &map_json, "mestre", &i)
                    }
                    None => wire::undo(&base, &map_json, "mestre", &all, seq),
                };
                let got = json(&reply);
                now = b64_decode(got["instantaneo"].as_str().unwrap_or_else(|| bad(&reply)));
                let list = got["eventos"].as_array().cloned().unwrap_or_default();
                list.iter().map(text).collect()
            }
        };
        let told = format!("[{}]", events.join(","));
        log.extend(events);
        let reply = wire::filter(&before, &now, &map_json, "jogadores", &told, KEY);
        let got = json(&reply);
        let view = got.get("vista").map_or_else(|| bad(&reply), text);
        assert_eq!(got["lote"].is_null(), n == 2, "passo {n}: {reply}");
        if n > 0 && n != 2 {
            let applied = json(&wire::apply_batch(&before, &text(&got["lote"])));
            assert_eq!(text(&applied["vista"]), view, "passo {n}");
        }
        let snapshot = wire::base64(&now);
        files.insert(
            format!("chao/{n:02}.json"),
            format!(
                r#"{{"chamada":"filtrar","instantaneo_base64":"{snapshot}","audiencia":"jogadores","chave":"{KEY}","eventos":{told},"resposta":{reply}}}"#
            ),
        );
        before = view;
        if n == 4 {
            files.extend(floor_orders(&map_json, &now, &before));
        }
    }
    let reply = wire::players_map_without_floor(&now, &map_json);
    for height in ["-250", "-10", "90", "altura\":60", "rampa", "terreno"] {
        assert!(!reply.contains(height), "{height}: {reply}");
    }
    files.insert(
        "chao/mapa.json".to_string(),
        format!(
            r#"{{"chamada":"mapa_jogadores_sem_chao","instantaneo_base64":"{}","resposta":{reply}}}"#,
            wire::base64(&now)
        ),
    );
    files
}

fn all_files() -> BTreeMap<String, String> {
    let map = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    let map_json = map.to_json();
    let mut files = BTreeMap::new();
    files.insert("mapa.json".to_string(), map_json.clone());
    for (k, (name, kind)) in event_examples().into_iter().enumerate() {
        let e = Event {
            v: kind.version(),
            seq: u64::try_from(k + 1).unwrap_or(0),
            kind,
        };
        let t = event_to_json(&e).unwrap_or_else(|why| bad(&format!("{why}")));
        // ida e volta
        assert_eq!(event_from_json(&t), Ok(e.clone()), "{name}");
        files.insert(format!("eventos/{name}.json"), t);
    }
    for (name, i) in intent_examples() {
        let t = intent_to_json(&i).unwrap_or_else(|why| bad(&format!("{why}")));
        assert_eq!(intent_from_json(&t), Ok(i.clone()), "{name}");
        files.insert(format!("intencoes/{name}.json"), t);
    }
    let s = scenario(&map_json);
    files.extend(refusals(&s));
    files.extend(accepted(&s));
    files.extend(views(&s));
    files.extend(batches(&s));
    files.extend(numbers(&s));
    files.extend(previews(&s));
    files.extend(players(&s));
    files.extend(others(&s));
    files.extend(players_maps(&s));
    files.extend(seen_floor());
    files.extend(the_chase());
    files.extend(chase_over_the_floor());
    files.extend(s.files);
    files.extend(completing_reveals(&map_json));
    files.extend(one_piece_back(&map_json));
    files.extend(door_already_open());
    files.extend(through_the_window(&map_json));
    files.extend(door_adjusted(&map_json));
    files.extend(door_struck(&map_json));
    files.extend(fallen(&map_json));
    files.extend(wounded(&map_json));
    let objects = objects_in_play(&map);
    let map_json = &objects["mapa-objetos.json"];
    files.extend(object_struck(map_json));
    files.extend(objects);
    files
}

/// Uma partida curta à parte, `cenario-completar/`: a peça do Mestre completa a ordem de abrir a porta secreta, que se
/// revela aos jogadores, e o Mestre desfaz e refaz. No `cenario/` a secreta já foi revelada no passo 48.
fn completing_reveals(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    for (id, body) in [
        (1, piece(300, 550, Owner::Player(7))),
        (3, piece(700, 550, Owner::Master)),
    ] {
        let put = Intent::Place { piece: id, body };
        s.intent(&format!("por-a-peca-{id}"), "mestre", &put, None);
    }
    let rolls = vec![(1, 12, 6), (3, 12, 4)];
    s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
    s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    let order = Order::Use {
        wall: 2,
        what: DoorUse::Open,
        path: vec![p(560, 550)],
        speed: 250,
    };
    let order = Intent::Order { piece: 3, order };
    s.intent("ir-abrir-a-secreta", "mestre", &order, None);
    let players = |s: &Scene| json(&wire::players_map(&s.now(), &s.map_json))["mapa"].clone();
    let before = players(&s);
    let base = s.snapshots.len() - 1;
    let done = s.intent(
        "completar-revela-a-secreta",
        "mestre",
        &Intent::Complete { piece: 3 },
        None,
    );
    assert_eq!(
        text(&done["eventos"][0]["portas"]),
        r#"[[2,"aberta",true]]"#
    );
    let after = players(&s);
    assert_ne!(after, before);
    let seq = seq_of(&done, 0);
    for (name, intent, map) in [
        ("desfazer", Intent::Undo { seq, until: None }, &before),
        ("refazer", Intent::Restore { seq }, &after),
    ] {
        let log = s.log_after(base);
        let it = intent_to_json(&intent).unwrap_or_else(|e| bad(&format!("{e}")));
        let reply = wire::undo_by_intent(&s.snapshots[base], map_json, "mestre", &log, &it);
        s.record(
            name,
            format!(
                r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
            ),
            &reply,
        );
        assert_eq!(&players(&s), map, "{name}: {reply}");
    }
    set_apart(s, "cenario-completar/")
}

/// Os arquivos de uma partida à parte, na pasta `to`.
fn set_apart(s: Scene, to: &str) -> BTreeMap<String, String> {
    let files = s.files.into_iter();
    files
        .map(|(name, f)| (name.replacen("cenario/", to, 1), f))
        .collect()
}

/// Outra partida curta, `cenario-uma-peca/`: o Mestre desfaz e refaz só a peça 1, com a 3 onde está; o lugar antigo dela,
/// com a 3 em cima, recusa; e o desfazer de todos desfaz a volta. A recusa também é um passo, sem evento e sem estado novo.
fn one_piece_back(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    for (id, body) in [
        (1, piece(300, 550, Owner::Player(7))),
        (3, piece(300, 300, Owner::Master)),
    ] {
        let put = Intent::Place { piece: id, body };
        s.intent(&format!("por-a-peca-{id}"), "mestre", &put, None);
    }
    let rolls = vec![(1, 12, 6), (3, 12, 6)];
    s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
    let base = s.snapshots.len() - 1;
    let order = Order::GoTo {
        dest: p(300, 700),
        speed: 100,
        jump: false,
    };
    let order = Intent::Order { piece: 1, order };
    s.intent("a-peca-1-vai", "mestre", &order, None);
    s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    let hide = Intent::Hide {
        piece: 3,
        mark: false,
    };
    s.intent("esconder-a-3", "mestre", &hide, None);
    let turn = |s: &mut Scene, name: &str, intent: &Intent, code: Option<&str>| {
        let log = s.log_after(base);
        let it = intent_to_json(intent).unwrap_or_else(|e| bad(&format!("{e}")));
        let reply = wire::undo_by_intent(&s.snapshots[base], map_json, "mestre", &log, &it);
        let got = json(&reply);
        assert_eq!(got["recusa"].as_str(), code, "{name}: {reply}");
        s.record(
            name,
            format!(
                r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"intencao":{it},"resposta":{reply}}}"#
            ),
            &reply,
        );
        got
    };
    let (undo, redo) = (
        Intent::UndoPiece { piece: 1 },
        Intent::RedoPiece { piece: 1 },
    );
    // a ordem volta por fazer, e a 3 segue escondida
    let back = turn(&mut s, "desfazer-so-a-1", &undo, None);
    assert!(back["eventos"][0]["estado"]["ordem"].is_object());
    turn(&mut s, "refazer-so-a-1", &redo, None);
    let free = |piece, x, y| Intent::Reposition { piece, to: p(x, y) };
    s.intent("a-1-sai-do-lugar", "mestre", &free(1, 100, 300), None);
    s.intent("a-3-fica-no-lugar-dela", "mestre", &free(3, 300, 600), None);
    let taken = Some("lugar_de_outra");
    turn(&mut s, "o-lugar-da-1-tem-a-3", &undo, taken);
    turn(
        &mut s,
        "desfazer-so-a-3",
        &Intent::UndoPiece { piece: 3 },
        None,
    );
    let back = turn(&mut s, "agora-a-1-volta", &undo, None);
    let seq = seq_of(&back, 0);
    let all = Intent::Undo { seq, until: None };
    turn(&mut s, "desfazer-a-volta", &all, None);
    set_apart(s, "cenario-uma-peca/")
}

/// Outra partida curta, `cenario-perseguicao/`, no mapa dela: quatro peças do Mestre saem de dentro de um beco atrás da 1, e a de
/// jogador, atrás da 1 também, dá a volta pelo outro lado do muro (ADR 0025). O Mestre completa a ordem de uma, e três Ticks fecham.
fn the_chase() -> BTreeMap<String, String> {
    let map_json = Map::from_json(CHASE_MAP)
        .unwrap_or_else(|e| bad(&format!("{e}")))
        .to_json();
    let mut s = Scene::new(&map_json);
    let reply = wire::new_combat(&map_json, "pgr");
    s.record(
        "novo-combate",
        format!(
            r#"{{"chamada":"novo_combate","mapa":"mapa-perseguicao.json","sistema":"pgr","resposta":{reply}}}"#
        ),
        &reply,
    );
    let all = [
        (1, piece(800, 500, Owner::Player(7))),
        (2, piece(480, 420, Owner::Master)),
        (3, piece(480, 500, Owner::Master)),
        (4, piece(480, 580, Owner::Master)),
        (5, piece(400, 500, Owner::Master)),
        (6, piece(200, 200, Owner::Player(8))),
    ];
    for (id, body) in all {
        let put = Intent::Place { piece: id, body };
        s.intent(&format!("por-a-peca-{id}"), "mestre", &put, None);
    }
    let rolls = (1..7).map(|id| (id, 12, 6)).collect();
    s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
    for id in 2..7 {
        let order = if id == 6 {
            Order::Follow {
                target: 1,
                speed: 250,
            }
        } else {
            Order::Approach {
                target: 1,
                speed: 250,
                jump: false,
            }
        };
        let give = Intent::Order { piece: id, order };
        s.intent(&format!("a-peca-{id}-persegue"), "mestre", &give, None);
    }
    for _ in 0..3 {
        s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    }
    let done = s.intent("completar", "mestre", &Intent::Complete { piece: 2 }, None);
    assert_eq!(done["eventos"][0]["tipo"], "completada");
    let mut files = set_apart(s, "cenario-perseguicao/");
    files.insert("mapa-perseguicao.json".to_string(), map_json);
    files
}

/// O mapa da perseguição: um beco aberto para a esquerda e um muro solto.
const CHASE_MAP: &str = r#"{"version":4,"nome":"perseguicao","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,
"regioes":[{"tipo":"piso","pontos":[[0,0],[1000,0],[1000,1000],[0,1000]]}],
"muros":[{"de":[300,300],"ate":[600,300],"espessura":10,"tapa":true},
{"de":[600,300],"ate":[600,700],"espessura":10,"tapa":true},
{"de":[300,700],"ate":[600,700],"espessura":10,"tapa":true},
{"de":[700,0],"ate":[700,300],"espessura":10,"tapa":false}],"beiras":[]}"#;

/// O mapa do chão que o grupo não viu: um biombo, e do outro lado um fosso no caminho mais curto.
const UNSEEN_MAP: &str = r#"{"version":4,"nome":"fosso","fonte":"Centelha","licenca":"x","largura":1000,"altura":600,
"regioes":[{"tipo":"piso","pontos":[[0,0],[1000,0],[1000,600],[0,600]]},
{"tipo":"piso","pontos":[[520,0],[640,0],[640,190],[520,190]],"altura":-400}],
"muros":[{"de":[500,200],"ate":[500,600],"espessura":10,"tapa":true},
{"de":[400,190],"ate":[500,190],"espessura":10,"tapa":true}],"beiras":[]}"#;

/// O fechamento do Tick com a vista guardada, `chao-perseguicao/`: a peça de jogador persegue uma que outro do grupo vê, e no caminho
/// há um fosso que ninguém viu. Com o chão na vista ela vai por ele, como se não houvesse; sem o chão (`""`), a resposta é a da
/// `intencao`; a vista que não se lê recusa, e o Tick sem perseguição não a lê.
fn chase_over_the_floor() -> BTreeMap<String, String> {
    let close = intent_to_json(&Intent::CloseTick).unwrap_or_else(|e| bad(&format!("{e}")));
    let start = |map_json: &str, chase: bool| {
        let first = json(&wire::new_combat(map_json, "pgr"));
        let mut now = b64_decode(first["instantaneo"].as_str().unwrap_or_default());
        let place = |id, x, y, owner| Intent::Place {
            piece: id,
            body: piece(x, y, owner),
        };
        let mut steps = vec![
            place(1, 300, 300, Owner::Player(7)),
            place(2, 800, 300, Owner::Player(8)),
            place(3, 700, 400, Owner::Master),
            Intent::Initiative {
                rolls: vec![(1, 12, 6), (2, 12, 6), (3, 12, 6)],
            },
        ];
        if chase {
            let order = Order::Follow {
                target: 3,
                speed: 100,
            };
            steps.push(Intent::Order { piece: 1, order });
        }
        for i in steps {
            let i = intent_to_json(&i).unwrap_or_else(|e| bad(&format!("{e}")));
            let reply = wire::intent(&now, map_json, "mestre", &i);
            now = b64_decode(
                json(&reply)["instantaneo"]
                    .as_str()
                    .unwrap_or_else(|| bad(&reply)),
            );
        }
        now
    };
    let map_json = Map::from_json(UNSEEN_MAP)
        .unwrap_or_else(|e| bad(&format!("{e}")))
        .to_json();
    let mut files = BTreeMap::from([("mapa-fosso.json".to_string(), map_json.clone())]);
    let (chasing, still) = (start(&map_json, true), start(&map_json, false));
    let mut told = Vec::new();
    for (case, snapshot, view) in [
        ("com-o-chao", &chasing, "chao"),
        ("sem-o-chao-na-vista", &chasing, ""),
        ("vista-invalida", &chasing, "{}"),
        ("ninguem-persegue", &still, "{}"),
    ] {
        let reply = wire::intent_seen(snapshot, &map_json, "mestre", &close, KEY, view);
        let plain = wire::intent(snapshot, &map_json, "mestre", &close);
        assert_eq!(
            reply == plain,
            matches!(case, "sem-o-chao-na-vista" | "ninguem-persegue"),
            "{case}: {reply}"
        );
        told.push(reply.contains("vista_invalida"));
        let view = serde_json::to_string(view).unwrap_or_else(|e| bad(&format!("{e}")));
        files.insert(
            format!("chao-perseguicao/{case}.json"),
            format!(
                r#"{{"chamada":"intencao_vista","instantaneo_base64":"{}","papel":"mestre","chave":"{KEY}","intencao":{close},"vista_texto":{view},"resposta":{reply}}}"#,
                wire::base64(snapshot)
            ),
        );
    }
    assert_eq!(told, [false, false, true, false]);
    files
}

/// Outra partida curta, `cenario-janela/`: o jogador passa a peça 1 pela janela que o Mestre abriu, em 2 Ticks; o Mestre
/// desfaz; com uma escondida no destino ela não passa, e o Mestre recebe o `esbarrou`; e ele completa a passagem com o lugar
/// livre.
fn through_the_window(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    let put = Intent::Place {
        piece: 1,
        body: piece(450, 850, Owner::Player(7)),
    };
    s.intent("por-a-peca-1", "mestre", &put, None);
    let rolls = vec![(1, 12, 6)];
    s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
    let window = |piece, action| Intent::Door {
        piece,
        wall: 4,
        action,
    };
    let open = window(None, DoorAction::Open);
    s.intent("o-mestre-abre-a-janela", "mestre", &open, None);
    let base = s.snapshots.len() - 1;
    // o jogador diz a janela no número do mapa dele
    let pass = Intent::Door {
        piece: Some(1),
        wall: 3,
        action: DoorAction::Pass,
    };
    let windows = |got: &Value| text(&got["eventos"][0]["janelas"]);
    s.intent("a-peca-1-passa", "jogador:7", &pass, None);
    s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    let done = s.intent("passou", "mestre", &Intent::CloseTick, None);
    assert_eq!(windows(&done), r#"[[1,4,"passou"]]"#);
    let seq = seq_of(&done, 0);
    let undo = Intent::Undo { seq, until: None };
    let log = s.log_after(base);
    let it = intent_to_json(&undo).unwrap_or_else(|e| bad(&format!("{e}")));
    let reply = wire::undo_by_intent(&s.snapshots[base], map_json, "mestre", &log, &it);
    s.record(
        "desfazer",
        format!(
            r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
        ),
        &reply,
    );
    let hidden = Intent::PlaceHidden {
        piece: 3,
        body: piece(531, 850, Owner::Master),
    };
    s.intent("a-3-escondida-no-destino", "mestre", &hidden, None);
    let done = s.intent("nao-havia-lugar", "mestre", &Intent::CloseTick, None);
    assert_eq!(windows(&done), r#"[[1,4,"ocupada"]]"#);
    assert_eq!(done["eventos"][1]["tipo"], "esbarrou");
    s.intent("tirar-a-3", "mestre", &Intent::Remove { piece: 3 }, None);
    s.intent("a-peca-1-tenta-de-novo", "jogador:7", &pass, None);
    let complete = Intent::Complete { piece: 1 };
    let done = s.intent("completar", "mestre", &complete, None);
    assert_eq!(windows(&done), r#"[[1,4,"passou"]]"#);
    // o que o grupo vê, com a peça livre ao lado da janela aberta: a prova da página do jogador abre daqui
    s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    let reply = wire::view(&s.now(), map_json, "jogadores", "", KEY);
    assert_eq!(json(&reply)["vista"]["pecas"][0]["fase"], "livre");
    s.record(
        "vista-do-grupo",
        format!(
            r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":null,"resposta":{reply}}}"#
        ),
        &reply,
    );
    // e na luta ela a fecha depressa, em 1 Tick e com barulho, e a abre em 2, pelo gesto simples
    let mut windows = |name: &str, order: &Intent, ticks: usize| {
        s.intent(name, "jogador:7", order, None);
        let close = |_| s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
        (0..ticks).map(close).last().unwrap_or_default()
    };
    let slam = Intent::Order {
        piece: 1,
        order: Order::Use {
            wall: 3,
            what: DoorUse::Slam,
            path: Vec::new(),
            speed: 250,
        },
    };
    let done = windows("fecha-a-janela-depressa", &slam, 1);
    assert_eq!(
        text(&done["eventos"][0]["portas"]),
        r#"[[4,"fechada",false]]"#
    );
    assert_eq!(text(&done["eventos"][0]["barulho"]), "[[4,1]]");
    let open = Intent::Door {
        piece: Some(1),
        wall: 3,
        action: DoorAction::Open,
    };
    let done = windows("abre-a-janela", &open, 2);
    assert_eq!(
        text(&done["eventos"][0]["portas"]),
        r#"[[4,"aberta",false]]"#
    );
    set_apart(s, "cenario-janela/")
}

/// Outra partida curta, `cenario-porta-ajustada/`: o Mestre tranca a porta 1, e o jogador gasta os 2 Ticks sem a abrir; o
/// Mestre a fere, e o grupo a vê danificada; quebra a secreta 2 à vista do grupo, que se revela; desfaz e refaz; e conserta
/// as duas, e o instantâneo volta à versão 3.
fn door_adjusted(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    let put = Intent::Place {
        piece: 1,
        body: piece(440, 500, Owner::Player(7)),
    };
    s.intent("por-a-peca-1", "mestre", &put, None);
    let rolls = vec![(1, 12, 6)];
    s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
    s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    let usual = DoorMake::usual(OpeningKind::Door);
    let adjust = |wall, make, left| Intent::AdjustDoor {
        wall,
        make,
        left,
        told: None,
    };
    let version = |s: &Scene| s.now().get(3).copied();
    let view = |s: &mut Scene, name: &str| {
        let reply = wire::view(&s.now(), map_json, "jogadores", "", KEY);
        s.record(
            name,
            format!(
                r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":null,"resposta":{reply}}}"#
            ),
            &reply,
        );
        text(&json(&reply)["vista"]["portas"])
    };
    let base = s.snapshots.len() - 1;
    assert_eq!(version(&s), Some(3));
    let locked = DoorMake {
        locked: true,
        ..usual
    };
    let lock = adjust(1, locked, None);
    s.intent("trancar", "mestre", &lock, None);
    assert_eq!(version(&s), Some(4));
    s.intent(
        "trancar-de-novo",
        "mestre",
        &lock,
        Some("porta_sem_mudanca"),
    );
    let open = Intent::Door {
        piece: Some(1),
        wall: 1,
        action: DoorAction::Open,
    };
    s.intent("a-peca-1-tenta-abrir", "jogador:7", &open, None);
    s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    let done = s.intent("nao-abriu", "mestre", &Intent::CloseTick, None);
    assert!(done["eventos"][0].get("portas").is_none(), "{done}");
    s.intent("ferir", "mestre", &adjust(1, locked, Some(3)), None);
    assert!(view(&mut s, "vista-danificada").contains("danificada"));
    let done = s.intent(
        "quebrar-a-secreta",
        "mestre",
        &adjust(2, usual, Some(0)),
        None,
    );
    assert_eq!(done["eventos"][0]["revelou"], true);
    assert!(view(&mut s, "vista-quebrada").contains("quebrada"));
    let seq = seq_of(&done, 0);
    for (name, intent) in [
        ("desfazer", Intent::Undo { seq, until: None }),
        ("refazer", Intent::Restore { seq }),
    ] {
        let log = s.log_after(base);
        let it = intent_to_json(&intent).unwrap_or_else(|e| bad(&format!("{e}")));
        let reply = wire::undo_by_intent(&s.snapshots[base], map_json, "mestre", &log, &it);
        s.record(
            name,
            format!(
                r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
            ),
            &reply,
        );
    }
    let close = Intent::Door {
        piece: None,
        wall: 2,
        action: DoorAction::Close,
    };
    s.intent(
        "a-quebrada-nao-fecha",
        "mestre",
        &close,
        Some("porta_quebrada"),
    );
    s.intent(
        "consertar-a-secreta",
        "mestre",
        &adjust(2, usual, None),
        None,
    );
    let mend = Intent::AdjustDoor {
        wall: 1,
        make: usual,
        left: None,
        told: Some(false),
    };
    s.intent("consertar-a-porta", "mestre", &mend, None);
    assert_eq!(version(&s), Some(3));
    set_apart(s, "cenario-porta-ajustada/")
}

/// Outra partida curta, `cenario-porta-golpeada/`: a peça 1 tranca a porta 1 com a chave, e o grupo a tem por trancada; o
/// Mestre tira a chave, e ela força a fechadura por 10 Ticks; golpeia a porta uma vez em cada Tick de Golpe, e outra fora de
/// hora, com o preço junto, até ela se quebrar; e o Mestre desfaz o último golpe, que devolve também o preço.
fn door_struck(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    let put = Intent::Place {
        piece: 1,
        body: piece(440, 450, Owner::Player(7)),
    };
    s.intent("por-a-peca-1", "mestre", &put, None);
    let rolls = vec![(1, 12, 6)];
    s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
    let tick = |s: &mut Scene| s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    tick(&mut s);
    let base = s.snapshots.len() - 1;
    let usual = DoorMake::usual(OpeningKind::Door);
    let make = |locked, key| Intent::AdjustDoor {
        wall: 1,
        make: DoorMake {
            locked,
            key,
            ..usual
        },
        left: None,
        told: None,
    };
    let door = |action| Intent::Door {
        piece: Some(1),
        wall: 1,
        action,
    };
    let view = |s: &mut Scene, name: &str| {
        let reply = wire::view(&s.now(), map_json, "jogadores", "", KEY);
        s.record(
            name,
            format!(
                r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":null,"resposta":{reply}}}"#
            ),
            &reply,
        );
        text(&json(&reply)["vista"]["portas"])
    };
    let lock = door(DoorAction::Lock);
    s.intent("sem-chave", "jogador:7", &lock, Some("porta_sem_chave"));
    s.intent("por-a-chave", "mestre", &make(false, true), None);
    s.intent("trancar", "jogador:7", &lock, None);
    tick(&mut s);
    let done = s.intent("trancou", "mestre", &Intent::CloseTick, None);
    assert_eq!(text(&done["eventos"][0]["trancas"]), "[[1,true,true]]");
    let known = view(&mut s, "vista-trancada");
    assert!(known.contains(r#""chave":true"#) && known.contains(r#""trancada":true"#));
    s.intent("tirar-a-chave", "mestre", &make(true, false), None);
    let force = Intent::Order {
        piece: 1,
        order: Order::Use {
            wall: 1,
            what: DoorUse::Force,
            path: Vec::new(),
            speed: 250,
        },
    };
    s.intent("forcar", "jogador:7", &force, None);
    for _ in 0..9 {
        let done = tick(&mut s);
        assert!(done["eventos"][0].get("forcadas").is_none(), "{done}");
    }
    let done = s.intent("acabou-de-forcar", "mestre", &Intent::CloseTick, None);
    assert_eq!(text(&done["eventos"][0]["forcadas"]), "[[1,1]]");
    let hit = |damage, price| Intent::StrikeDoor {
        piece: 1,
        wall: 1,
        blow: DoorBlow {
            damage,
            bonus: 0,
            weapon: Weapon::Axe,
        },
        price,
    };
    let early = Some("porta_fora_do_golpe");
    s.intent("golpe-antes-da-hora", "jogador:7", &hit(14, None), early);
    let attack = Intent::Declare {
        piece: 1,
        action: Action {
            timing: Timing::new(1, 1, 3).unwrap_or_else(|_| bad("régua")),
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
    s.intent("declarar-o-ataque", "mestre", &attack, None);
    tick(&mut s);
    s.intent("golpear", "jogador:7", &hit(14, None), None);
    let spent = Some("porta_golpes_dados");
    s.intent("golpear-de-novo", "jogador:7", &hit(14, None), spent);
    assert!(view(&mut s, "vista-danificada").contains("danificada"));
    tick(&mut s);
    let paid = hit(30, Some(5));
    let done = s.intent("golpear-fora-de-hora", "mestre", &paid, None);
    assert_eq!(done["eventos"][1]["estado"], "aberta");
    assert!(view(&mut s, "vista-quebrada").contains("quebrada"));
    let seq = seq_of(&done, 0);
    let log = s.log_after(base);
    let until = Some(seq_of(&done, 1));
    let it = Intent::Undo { seq, until };
    let it = intent_to_json(&it).unwrap_or_else(|e| bad(&format!("{e}")));
    let reply = wire::undo_by_intent(&s.snapshots[base], map_json, "mestre", &log, &it);
    s.record(
        "desfazer",
        format!(
            r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
        ),
        &reply,
    );
    assert!(view(&mut s, "vista-de-antes").contains("danificada"));
    set_apart(s, "cenario-porta-golpeada/")
}

/// Outra partida curta, `cenario-caido/`: o Mestre derruba a peça 1 e põe a 3 em cima dela; ela se levanta ao lado, no Tick da
/// Ação; o Mestre desfaz esse Tick e a levanta na hora; e, na Recuperação de um ataque, ela se levanta fora de hora.
fn fallen(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    let gm = "mestre";
    let me = "jogador:7";
    for (id, x, owner) in [(1, 300, Owner::Player(7)), (3, 420, Owner::Master)] {
        let body = piece(x, 200, owner);
        let put = Intent::Place { piece: id, body };
        s.intent(&format!("por-a-peca-{id}"), gm, &put, None);
    }
    let rolls = vec![(1, 12, 6), (3, 12, 5)];
    s.intent("iniciativa", gm, &Intent::Initiative { rolls }, None);
    let tick = |s: &mut Scene| s.intent("fechar-o-tick", gm, &Intent::CloseTick, None);
    let view = |s: &mut Scene, name: &str| {
        let reply = wire::view(&s.now(), map_json, "jogadores", "", KEY);
        s.record(
            name,
            format!(
                r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":null,"resposta":{reply}}}"#
            ),
            &reply,
        );
    };
    let base = s.snapshots.len() - 1;
    tick(&mut s);
    let fall = Intent::Down { piece: 1 };
    s.intent(
        "levantar-ja-de-pe",
        me,
        &stand(Rise::Action),
        Some("ja_de_pe"),
    );
    s.intent("cair-jogador", me, &fall, Some("so_mestre"));
    s.intent("cair", gm, &fall, None);
    s.intent("cair-de-novo", gm, &fall, Some("ja_caida"));
    view(&mut s, "vista-caida");
    let over = Intent::Reposition {
        piece: 3,
        to: p(300, 200),
    };
    s.intent("por-a-3-em-cima", gm, &over, None);
    s.intent(
        "levantar-agora-jogador",
        me,
        &stand(Rise::Now),
        Some("so_mestre"),
    );
    s.intent("levantar", me, &stand(Rise::Action), None);
    assert_eq!(s.now()[3], 6);
    view(&mut s, "vista-se-levantando");
    tick(&mut s);
    let done = tick(&mut s);
    assert_eq!(text(&done["eventos"][0]["levantaram"]), "[1]");
    view(&mut s, "vista-de-pe");
    let seq = seq_of(&done, 0);
    let log = s.log_after(base);
    let it = intent_to_json(&Intent::Undo { seq, until: None });
    let it = it.unwrap_or_else(|e| bad(&format!("{e}")));
    let reply = wire::undo_by_intent(&s.snapshots[base], map_json, gm, &log, &it);
    s.record(
        "desfazer-o-tick",
        format!(
            r#"{{"chamada":"desfazer","papel":"{gm}","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
        ),
        &reply,
    );
    assert_eq!(s.now()[3], 6);
    s.intent("levantar-agora", gm, &stand(Rise::Now), None);
    assert_eq!(s.now()[3], 3);
    let attack = Intent::Declare {
        piece: 1,
        action: strike(),
    };
    s.intent("declarar-o-ataque", gm, &attack, None);
    s.intent("cair-no-ataque", gm, &fall, None);
    while Board::decode(&s.now()).map(|b| b.clock().phase(1)) != Ok(Some(TimingPhase::Recovery)) {
        tick(&mut s);
    }
    let done = s.intent("levantar-fora-de-hora", gm, &stand(Rise::OffBeat), None);
    assert_eq!(done["eventos"].as_array().map(Vec::len), Some(2));
    view(&mut s, "vista-fora-de-hora");
    set_apart(s, "cenario-caido/")
}

/// Outra partida curta, `cenario-vida/`: a peça 1 entra sem Vida e a 3, inteira; o Mestre as fere, cura e marca, e desfaz o último
/// gesto. A vista do grupo traz a Vida da 1, que é do jogador; a da 3 só depois do `mostrar_vida`, no fim, e antes disso só se ela está
/// desmaiada, e as condições à vista.
fn wounded(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(r#"{{"chamada":"novo_combate","sistema":"pgr","resposta":{reply}}}"#),
        &reply,
    );
    let gm = "mestre";
    let base = s.snapshots.len() - 1;
    let put = Intent::Place {
        piece: 1,
        body: piece(300, 200, Owner::Player(7)),
    };
    s.intent("por-a-peca-1", gm, &put, None);
    assert_eq!(s.now()[3], 3);
    let put = Intent::PlaceWithHp {
        piece: 3,
        body: piece(420, 200, Owner::Master),
        hp: hp(30, 0, 0, 0),
        hidden: false,
    };
    s.intent("por-a-peca-3", gm, &put, None);
    assert_eq!(s.now()[3], 7);
    let view = |s: &mut Scene, name: &str| {
        let reply = wire::view(&s.now(), map_json, "jogadores", "", KEY);
        s.record(
            name,
            format!(
                r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":null,"resposta":{reply}}}"#
            ),
            &reply,
        );
        reply
    };
    let before = view(&mut s, "vista-inteira");
    let blow = |piece, harm, n| vital(piece, HpGesture::Hurt(harm, n));
    let ten = blow(3, Harm::Lethal, 10);
    s.intent("ferir-jogador", "jogador:7", &ten, Some("so_mestre"));
    let none = blow(1, Harm::Lethal, 10);
    s.intent("ferir-sem-vida", gm, &none, Some("sem_vida"));
    let full = Intent::AdjustHp {
        piece: 1,
        hp: Some(hp(20, 0, 0, 0)),
    };
    s.intent("dar-a-vida", gm, &full, None);
    s.intent("dar-de-novo", gm, &full, Some("vida_igual"));
    let given = view(&mut s, "vista-com-a-vida");
    assert_ne!(given, before);
    s.intent("ferir-nao-letal", gm, &blow(3, Harm::Nonlethal, 20), None);
    s.intent("ferir-letal", gm, &blow(3, Harm::Lethal, 5), None);
    assert_eq!(view(&mut s, "vista-da-ferida"), given);
    let done = s.intent("ferir-letal-de-novo", gm, &ten, None);
    assert_eq!(done["eventos"][0]["caiu"], Value::from(true));
    let left = r#"{"maxima":30,"nao_letal":20,"letal":15,"agravado":0}"#;
    assert_eq!(done["eventos"][0]["vida"], json(left));
    let down = view(&mut s, "vista-da-caida");
    // os números são os do jogador: a peça do Mestre é a que não traz o dono
    let seen = |view: &str, master: bool| {
        let pieces = json(view)["vista"]["pecas"].clone();
        let mut pieces = pieces.as_array().cloned().unwrap_or_default();
        pieces.retain(|q| q.get("dono").is_none() == master);
        pieces.pop().unwrap_or_default()
    };
    let q = seen(&down, true);
    let (faint, life) = (&q["desmaiada"], q.get("vida"));
    assert_eq!((faint, life), (&Value::from(true), None));
    let up = Intent::Stand {
        piece: 3,
        how: Rise::Now,
    };
    s.intent("levantar-a-desmaiada", gm, &up, Some("desmaiada"));
    let grave = blow(1, Harm::Aggravated, 4);
    s.intent("ferir-agravado", gm, &grave, None);
    s.intent("curar", gm, &vital(3, HpGesture::Heal(22)), None);
    let deep = vital(1, HpGesture::HealAggravated(1));
    s.intent("curar-agravado", gm, &deep, None);
    s.intent("marcar", gm, &mark("sangrando", Some(true)), None);
    s.intent("marcar-oculta", gm, &mark("cego", Some(false)), None);
    let done = s.intent("desmarcar", gm, &mark("sangrando", None), None);
    let seq = seq_of(&done, 0);
    let log = s.log_after(base);
    let it = intent_to_json(&Intent::Undo { seq, until: None });
    let it = it.unwrap_or_else(|e| bad(&format!("{e}")));
    let reply = wire::undo_by_intent(&s.snapshots[base], map_json, gm, &log, &it);
    s.record(
        "desfazer-o-desmarcar",
        format!(
            r#"{{"chamada":"desfazer","papel":"{gm}","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
        ),
        &reply,
    );
    let after = view(&mut s, "vista-de-depois");
    assert_eq!(seen(&after, false)["vida"]["agravado"], Value::from(3));
    let q = seen(&after, true);
    assert_eq!(q["condicoes"], json(r#"["sangrando"]"#));
    assert_eq!(q.get("desmaiada"), None);
    s.intent("desmaiar-de-novo", gm, &blow(3, Harm::Lethal, 30), None);
    let on = Intent::StaysUp { piece: 3, on: true };
    let done = s.intent("nao-desmaia", gm, &on, None);
    assert_eq!(done["eventos"][0]["de_pe"], json("[420,200]"));
    s.intent("nao-desmaia-de-novo", gm, &on, Some("nao_desmaia_igual"));
    let q = seen(&view(&mut s, "vista-de-pe"), true);
    assert_eq!((&q["de_pe"], q.get("vida")), (&Value::from(true), None));
    let show = |on| Intent::ShowFoes { on };
    let player = "jogador:7";
    s.intent("mostrar-jogador", player, &show(true), Some("so_mestre"));
    s.intent("mostrar", gm, &show(true), None);
    let same = Some("vida_dos_inimigos_igual");
    s.intent("mostrar-de-novo", gm, &show(true), same);
    let q = seen(&view(&mut s, "vista-dos-inimigos"), true);
    assert!(q["vida"].is_object());
    set_apart(s, "cenario-vida/")
}

/// Outra partida curta, `cenario-objetos-golpe/`, no `mapa-objetos.json`: a peça 1 golpeia a mesa no Tick de Golpe, e o barril
/// que ela não vê recusa como se não existisse; o Mestre dá um golpe fora de hora, que a quebra, e o desfaz.
fn object_struck(map_json: &str) -> BTreeMap<String, String> {
    let mut s = Scene::new(map_json);
    let reply = wire::new_combat(map_json, "pgr");
    s.record(
        "novo-combate",
        format!(
            r#"{{"chamada":"novo_combate","mapa":"mapa-objetos.json","sistema":"pgr","resposta":{reply}}}"#
        ),
        &reply,
    );
    let put = Intent::Place {
        piece: 1,
        body: piece(440, 450, Owner::Player(7)),
    };
    s.intent("por-a-peca-1", "mestre", &put, None);
    let rolls = vec![(1, 12, 6)];
    s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
    let tick = |s: &mut Scene| s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
    tick(&mut s);
    let base = s.snapshots.len() - 1;
    let square = |(x, y): (i32, i32), (w, h): (i32, i32)| {
        vec![p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)]
    };
    let table = square((320, 250), (160, 80));
    let barrel = square((680, 420), (60, 60));
    let hit = |outline: &[Point], damage, price| Intent::StrikeObject {
        piece: 1,
        outline: outline.to_vec(),
        blow: DoorBlow {
            damage,
            bonus: 0,
            weapon: Weapon::Axe,
        },
        price,
    };
    let view = |s: &mut Scene, name: &str| {
        let reply = wire::view(&s.now(), map_json, "jogadores", "", KEY);
        s.record(
            name,
            format!(
                r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":null,"resposta":{reply}}}"#
            ),
            &reply,
        );
        text(&json(&reply)["vista"]["objetos"])
    };
    let attack = Intent::Declare {
        piece: 1,
        action: Action {
            timing: Timing::new(1, 1, 3).unwrap_or_else(|_| bad("régua")),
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
    let early = Some("porta_fora_do_golpe");
    s.intent(
        "golpe-antes-da-hora",
        "jogador:7",
        &hit(&table, 14, None),
        early,
    );
    s.intent("declarar-o-ataque", "mestre", &attack, None);
    tick(&mut s);
    let unseen = Some("objeto_fora_da_vista");
    s.intent(
        "golpear-o-que-nao-ve",
        "jogador:7",
        &hit(&barrel, 14, None),
        unseen,
    );
    let ghost = square((600, 600), (60, 60));
    s.intent(
        "golpear-o-que-nao-ha",
        "jogador:7",
        &hit(&ghost, 14, None),
        unseen,
    );
    let done = s.intent("golpear", "jogador:7", &hit(&table, 14, None), None);
    assert_eq!(
        text(&done["eventos"][0]["ferida"]),
        r#"{"resta":8,"inteira":20}"#
    );
    let spent = Some("porta_golpes_dados");
    s.intent(
        "golpear-de-novo",
        "jogador:7",
        &hit(&table, 14, None),
        spent,
    );
    assert!(view(&mut s, "vista-danificada").contains("danificada"));
    tick(&mut s);
    let done = s.intent(
        "golpear-fora-de-hora",
        "mestre",
        &hit(&table, 30, Some(5)),
        None,
    );
    assert_eq!(
        text(&done["eventos"][1]["ferida"]),
        r#"{"resta":0,"inteira":20}"#
    );
    assert!(view(&mut s, "vista-quebrada").contains("quebrada"));
    let seq = seq_of(&done, 0);
    let log = s.log_after(base);
    let until = Some(seq_of(&done, 1));
    let it = intent_to_json(&Intent::Undo { seq, until });
    let it = it.unwrap_or_else(|e| bad(&format!("{e}")));
    let reply = wire::undo_by_intent(&s.snapshots[base], map_json, "mestre", &log, &it);
    s.record(
        "desfazer",
        format!(
            r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
        ),
        &reply,
    );
    assert!(view(&mut s, "vista-de-antes").contains("danificada"));
    set_apart(s, "cenario-objetos-golpe/")
}

/// A sala com dois cantos atrás de um muro que tapa, e neles as portas 2 e 5, que o grupo não vê de fora.
const CORNER: &str = r#"{"version": 4, "nome": "Sala com canto", "fonte": "Centelha", "licenca": "CC BY 4.0",
    "largura": 1000, "altura": 1000,
    "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}],
    "muros": [{"de": [0, 100], "ate": [260, 100], "espessura": 10, "tapa": true},
        {"de": [200, 0], "ate": [200, 10], "espessura": 10, "tapa": true},
        {"de": [200, 10], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "fechada",
            "secreta": false, "quem_abre": "todos"},
        {"de": [0, 900], "ate": [260, 900], "espessura": 10, "tapa": true},
        {"de": [200, 990], "ate": [200, 1000], "espessura": 10, "tapa": true},
        {"de": [200, 900], "ate": [200, 990], "espessura": 10, "tipo": "porta", "estado": "fechada",
            "secreta": false, "quem_abre": "todos"}],
    "beiras": []}"#;

/// Duas partidas curtas que só diferem nas portas fora da vista do grupo, `cenario-porta-fechada/` e
/// `cenario-porta-aberta/`: as peças 1 e 2 completam a ordem de ir abri-las. A já aberta não gasta a ação: na vista, a
/// peça 1 não agiu, e a peça 2, que correu antes, guarda a Defesa da corrida. É como nos Ticks.
fn door_already_open() -> BTreeMap<String, String> {
    let map = Map::from_json(CORNER).unwrap_or_else(|e| bad(&format!("{e}")));
    let map_json = map.to_json();
    let play = |opened: bool| {
        let mut s = Scene::new(&map_json);
        let reply = wire::new_combat(&map_json, "pgr");
        s.record(
            "novo-combate",
            format!(
                r#"{{"chamada":"novo_combate","mapa":"mapa-canto.json","sistema":"pgr","resposta":{reply}}}"#
            ),
            &reply,
        );
        for (id, y, name) in [(1, 450, "por-a-peca-1"), (2, 550, "por-a-peca-2")] {
            let put = Intent::Place {
                piece: id,
                body: piece(300, y, Owner::Player(7)),
            };
            s.intent(name, "mestre", &put, None);
        }
        let rolls = vec![(1, 12, 6), (2, 12, 5)];
        s.intent("iniciativa", "mestre", &Intent::Initiative { rolls }, None);
        let free = |s: &Scene| {
            let b = Board::decode(&s.now()).unwrap_or_else(|e| bad(&format!("{e}")));
            [1, 2].map(|id| b.clock().phase(id)) == [Some(TimingPhase::Idle); 2]
        };
        while !free(&s) {
            s.intent("fechar-o-tick", "mestre", &Intent::CloseTick, None);
        }
        let run = Intent::Declare {
            piece: 2,
            action: Action {
                timing: Timing::new(1, 1, 1).unwrap_or_else(|_| bad("régua")),
                kind: ActionKind::Run,
            },
        };
        s.intent("a-peca-2-corre", "mestre", &run, None);
        let complete = |piece| Intent::Complete { piece };
        s.intent("completar-a-corrida", "mestre", &complete(2), None);
        for (wall, name) in [
            (2, "o-mestre-abre-a-porta-2"),
            (5, "o-mestre-abre-a-porta-5"),
        ] {
            let door = Intent::Door {
                piece: None,
                wall,
                action: DoorAction::Open,
            };
            if opened {
                s.intent(name, "mestre", &door, None);
            }
        }
        for (id, wall, path, name) in [
            (1, 2, [p(300, 150), p(270, 140)], "a-peca-1-vai-abrir"),
            (2, 5, [p(300, 850), p(270, 860)], "a-peca-2-vai-abrir"),
        ] {
            let order = Order::Use {
                wall,
                what: DoorUse::Open,
                path: path.to_vec(),
                speed: 100,
            };
            s.intent(name, "mestre", &Intent::Order { piece: id, order }, None);
        }
        let view = |s: &mut Scene, name: &str| {
            let reply = wire::view(&s.now(), &map_json, "jogadores", "", KEY);
            s.record(
                name,
                format!(
                    r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":null,"resposta":{reply}}}"#
                ),
                &reply,
            );
            json(&reply)["vista"].clone()
        };
        let before = view(&mut s, "vista-antes");
        for (id, name) in [(1, "completar-a-peca-1"), (2, "completar-a-peca-2")] {
            let done = s.intent(name, "mestre", &complete(id), None);
            assert_eq!(done["eventos"][0].get("portas").is_none(), opened);
        }
        let after = view(&mut s, "vista-depois");
        (s, before, after)
    };
    let (closed, open) = (play(false), play(true));
    assert_eq!(text(&closed.1), text(&open.1));
    let time = |v: &Value| {
        let of = |k: usize| {
            let v = text(&v["pecas"][k]);
            let ran = v.contains(r#""defesa_ate_agir":-4"#);
            (v.contains(r#""agiu":true"#), ran)
        };
        // na vista, a ordem das peças não é a dos números do Mestre
        let mut both = [of(0), of(1)];
        both.sort_unstable();
        both
    };
    assert_eq!(time(&closed.2), [(true, false); 2]);
    assert_eq!(time(&open.2), [(false, false), (true, true)]);
    let same = |v: &Value| {
        text(v)
            .replace(r#""agiu":true"#, r#""agiu":false"#)
            .replace(r#""defesa_ate_agir":-4"#, r#""defesa_ate_agir":0"#)
    };
    assert_eq!(same(&closed.2), same(&open.2));
    let mut files = BTreeMap::from([("mapa-canto.json".to_string(), map_json.clone())]);
    for (s, to) in [
        (closed.0, "cenario-porta-fechada/"),
        (open.0, "cenario-porta-aberta/"),
    ] {
        files.extend(set_apart(s, to));
    }
    files
}

/// Outra partida curta, `cenario-objetos/`, no mapa da versão 6 (`mapa-objetos.json`): do lado do grupo, a mesa; do outro lado
/// da porta, o barril, e longe de tudo o caixote. O Mestre tomba a mesa, quebra o caixote que ninguém vê, põe e tira uma cadeira,
/// desfaz e refaz, e o jogador abre a porta e vê o barril. O estado guarda só o que não está como no mapa, na versão 5.
fn objects_in_play(plain: &Map) -> BTreeMap<String, String> {
    let square =
        |x: i32, y: i32, w: i32, h: i32| vec![p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)];
    let object = |kind: &str, outline: Vec<Point>, height: i32| {
        let points: Vec<_> = outline.iter().map(|q| [q.x(), q.y()]).collect();
        serde_json::json!({"tipo": kind, "pontos": points, "altura": height})
    };
    let mut v = json(&plain.to_json());
    v["version"] = 6.into();
    v["objetos"] = Value::Array(vec![
        object("mesa", square(320, 250, 160, 80), 80),
        object("barril", square(680, 420, 60, 60), 90),
        object("caixote", square(850, 850, 80, 50), 50),
    ]);
    let map = Map::from_json(&v.to_string()).unwrap_or_else(|e| bad(&format!("{e}")));
    let map_json = map.to_json();
    let mut s = Scene::new(&map_json);
    let reply = wire::new_combat(&map_json, "pgr");
    s.record(
        "novo-combate",
        format!(
            r#"{{"chamada":"novo_combate","mapa":"mapa-objetos.json","sistema":"pgr","resposta":{reply}}}"#
        ),
        &reply,
    );
    let version = |s: &Scene| s.now().get(3).copied();
    let mut before = String::new();
    let mut view = |s: &mut Scene, name: &str| {
        let reply = wire::view(&s.now(), &map_json, "jogadores", &before, KEY);
        let old = if before.is_empty() { "null" } else { &before };
        s.record(
            name,
            format!(
                r#"{{"chamada":"vista","audiencia":"jogadores","chave":"{KEY}","vista_anterior":{old},"resposta":{reply}}}"#
            ),
            &reply,
        );
        let v = json(&reply)["vista"].clone();
        before = text(&v);
        text(&v["objetos"])
    };
    let put = Intent::Place {
        piece: 1,
        body: piece(440, 450, Owner::Player(7)),
    };
    s.intent("por-a-peca-1", "mestre", &put, None);
    let first = view(&mut s, "vista-a-mesa");
    assert!(
        first.contains("mesa") && !first.contains("barril"),
        "{first}"
    );
    assert_eq!(version(&s), Some(3));
    let base = s.snapshots.len() - 1;
    let west = Dir::new(-1, 0).unwrap_or_else(|_| bad("direção"));
    let tip = arrange(0, p(400, 290), Some(west), None);
    s.intent("tombar-a-mesa", "mestre", &tip, None);
    assert_eq!(version(&s), Some(5));
    let tipped = view(&mut s, "vista-a-mesa-tombada");
    assert!(tipped.contains("tombado"), "{tipped}");
    let on_top = arrange(0, p(440, 450), None, None);
    s.intent(
        "a-mesa-em-cima-da-peca",
        "mestre",
        &on_top,
        Some("lugar_ocupado"),
    );
    let ask = arrange(0, p(400, 290), None, None);
    s.intent("o-jogador-nao-ajusta", "jogador:7", &ask, Some("so_mestre"));
    let smash = arrange(2, p(890, 875), None, Some(0));
    s.intent("quebrar-o-caixote-que-ninguem-ve", "mestre", &smash, None);
    assert_eq!(view(&mut s, "vista-nada-mudou"), tipped);
    let add = Intent::AddObject { object: chair() };
    s.intent("por-a-cadeira", "mestre", &add, None);
    let with_chair = view(&mut s, "vista-a-cadeira");
    assert!(with_chair.contains("cadeira"), "{with_chair}");
    let gone = Intent::RemoveObject { id: 3 };
    let done = s.intent("tirar-a-cadeira", "mestre", &gone, None);
    let seq = seq_of(&done, 0);
    for (name, intent) in [
        ("desfazer", Intent::Undo { seq, until: None }),
        ("refazer", Intent::Restore { seq }),
    ] {
        let log = s.log_after(base);
        let it = intent_to_json(&intent).unwrap_or_else(|e| bad(&format!("{e}")));
        let reply = wire::undo_by_intent(&s.snapshots[base], &map_json, "mestre", &log, &it);
        s.record(
            name,
            format!(
                r#"{{"chamada":"desfazer","papel":"mestre","base_passo":{base},"evento":{seq},"intencao":{it},"resposta":{reply}}}"#
            ),
            &reply,
        );
    }
    assert_eq!(view(&mut s, "vista-sem-a-cadeira"), tipped);
    let open = Intent::Door {
        piece: None,
        wall: 1,
        action: DoorAction::Open,
    };
    s.intent("abrir-a-porta", "mestre", &open, None);
    let seen = view(&mut s, "vista-o-barril");
    assert!(
        seen.contains("barril") && !seen.contains("caixote"),
        "{seen}"
    );
    for hidden in ["peso", "absorcao", "vida", "resta"] {
        assert!(!seen.contains(hidden), "{hidden}: {seen}");
    }
    // o mapa dos jogadores é o de um mapa sem objeto nenhum
    let players = wire::players_map(&s.now(), &map_json);
    assert!(!players.contains("objeto"), "{players}");
    let base_objects = [
        ("levantar-a-mesa", arrange(0, p(400, 290), None, None)),
        ("consertar-o-caixote", arrange(2, p(890, 875), None, None)),
    ];
    for (name, i) in base_objects {
        s.intent(name, "mestre", &i, None);
    }
    let mut files = BTreeMap::from([("mapa-objetos.json".to_string(), map_json.clone())]);
    files.extend(set_apart(s, "cenario-objetos/"));
    files
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mesa")
}

/// Os arquivos gerados que estão na pasta (o `LEIA-ME.md` fica de fora).
fn on_disk() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let root = dir();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        let Ok(list) = fs::read_dir(&d) else {
            continue;
        };
        for entry in list.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x == "json") {
                let rel = path
                    .strip_prefix(&root)
                    .unwrap_or_else(|_| bad("caminho"))
                    .to_string_lossy()
                    .replace('\\', "/");
                let body = fs::read_to_string(&path).unwrap_or_else(|e| bad(&format!("{e}")));
                out.insert(rel, body);
            }
        }
    }
    out
}

#[test]
fn the_fixtures() {
    let files = all_files();
    if std::env::var("MESA_FIXTURES").is_ok_and(|v| v == "regravar") {
        for name in on_disk().keys() {
            if !files.contains_key(name) {
                fs::remove_file(dir().join(name)).unwrap_or_else(|e| bad(&format!("{e}")));
            }
        }
        for (name, body) in &files {
            let path = dir().join(name);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).unwrap_or_else(|e| bad(&format!("{e}")));
            }
            fs::write(&path, body).unwrap_or_else(|e| bad(&format!("{e}")));
        }
        return;
    }
    let disk = on_disk();
    assert_eq!(
        disk.keys().collect::<Vec<_>>(),
        files.keys().collect::<Vec<_>>(),
        "a lista de arquivos mudou: rode com MESA_FIXTURES=regravar e confira o diff"
    );
    for (name, body) in &files {
        assert!(
            disk.get(name) == Some(body),
            "{name} mudou: rode com MESA_FIXTURES=regravar e confira o diff"
        );
    }
}
