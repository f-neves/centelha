//! O que o fechamento do Tick escreve no `seguem`: a ordem que fica, até onde do caminho ela já foi, a que acaba, a
//! marca do alvo que saiu da vista, a ordem de parar em qualquer fase, e os mesmos Ticks em dois mundos. A leitura e o
//! `apply` do campo estão no `tick_going.rs`.

use centelha_grid::board::batch::{ViewBatch, filter};
use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, View, crosses, project};
use centelha_grid::board::wire::{event_from_json, event_to_json, hash_text};
use centelha_grid::board::{
    Board, Event, EventKind, Going, Intent, Owner, Piece, Refusal, Role, apply, replay, undo,
    validate,
};
use centelha_grid::clock::{Action, ActionKind, ClockRefusal, Mode, MoveRefusal, Pace};
use centelha_grid::door::DoorAction;
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::path::{Wall, check_path};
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

/// Uma sala de 20 por 10 m, com uma parede de y 0 a 500 em x = 1000: por baixo dela se passa.
fn room() -> Map {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 2000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [2000, 0], [2000, 1000], [0, 1000]]}],
        "muros": [{"de": [1000, 0], "ate": [1000, 500], "espessura": 10, "tapa": true}], "beiras": []}"#;
    Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()))
}

const ME: Owner = Owner::Player(7);

fn body(x: i32, y: i32, owner: Owner) -> Piece {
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

fn along(points: &[(i32, i32)], speed: i32) -> Order {
    Order::GoAlong {
        path: points.iter().map(|&(x, y)| p(x, y)).collect(),
        speed,
        jump: false,
    }
}

fn go(x: i32, y: i32, speed: i32) -> Order {
    Order::GoTo {
        dest: p(x, y),
        speed,
        jump: false,
    }
}

fn same(piece: u32, passed: u32) -> Going {
    Going::Same { piece, passed }
}

/// A mesa, com o histórico desde o começo.
#[derive(Clone)]
struct Table {
    map: Map,
    base: Board,
    board: Board,
    log: Vec<Event>,
}

impl Table {
    /// As peças na luta, livres desde o Tick 1.
    fn new(pieces: &[(u32, Piece)]) -> Self {
        Self::with(Mode::Pgr, pieces, &[])
    }

    fn with(mode: Mode, pieces: &[(u32, Piece)], hidden: &[(u32, Piece)]) -> Self {
        Self::on(room(), mode, pieces, hidden)
    }

    fn on(map: Map, mode: Mode, pieces: &[(u32, Piece)], hidden: &[(u32, Piece)]) -> Self {
        let base = Board::new(&map, mode);
        let mut t = Self {
            board: base.clone(),
            base,
            map,
            log: Vec::new(),
        };
        for &(piece, body) in pieces {
            t.act(&Intent::Place { piece, body });
        }
        for &(piece, body) in hidden {
            t.act(&Intent::PlaceHidden { piece, body });
        }
        let ids = pieces.iter().chain(hidden).map(|&(id, _)| (id, 12, 0));
        t.act(&Intent::Initiative {
            rolls: ids.collect(),
        });
        t
    }

    fn act(&mut self, intent: &Intent) -> Vec<Event> {
        let events = validate(&self.board, &self.map, Role::Master, intent)
            .unwrap_or_else(|w| bad(&format!("{intent:?}: {w}")));
        for e in &events {
            // o que o motor emite, a leitura aceita, e lê igual
            let text = event_to_json(e).unwrap_or_else(|w| bad(&format!("{w}")));
            assert_eq!(event_from_json(&text).as_ref(), Ok(e), "{text}");
            apply(&mut self.board, &self.map, e).unwrap_or_else(|w| bad(&w.to_string()));
        }
        self.log.extend(events.iter().cloned());
        events
    }

    fn order(&mut self, piece: u32, order: Order) {
        self.act(&Intent::Order { piece, order });
    }

    /// Fecha o Tick, e dá o `seguem`.
    fn tick(&mut self) -> Vec<Going> {
        let events = self.act(&Intent::CloseTick);
        match events.into_iter().next().map(|e| e.kind) {
            Some(EventKind::TickClosed { more, .. }) => more.going,
            _ => bad("tick"),
        }
    }

    fn at(&self, id: u32) -> (i32, i32) {
        let q = self.board.pieces().get(id).map(|b| (b.pos.x(), b.pos.y()));
        q.unwrap_or_else(|| bad("peça"))
    }

    fn left(&self, id: u32) -> Option<Order> {
        self.board.orders().get(id).cloned()
    }

    fn view(&self, before: Option<&View>) -> View {
        project(&self.board, &self.map, Audience::Players, before)
    }
}

/// Um caminho em vários Ticks: a cada um, a ordem fica com o que falta, o passo é o que a pessoa escolheu, e ela acaba
/// quando a peça chega.
#[test]
fn the_path_goes_on_tick_after_tick() {
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    let route = [(200, 100), (400, 100), (400, 100), (400, 700)];
    t.order(1, along(&route, 900));
    // 2,50 m por Tick, a peça livre
    assert_eq!(t.tick(), [same(1, 1)]);
    assert_eq!(t.at(1), (350, 100));
    assert_eq!(t.left(1), Some(along(&route[1..], 900)));
    // 50 cm até a dobra, que está repetida no caminho, e 2 m para baixo
    assert_eq!(t.tick(), [same(1, 2)]);
    assert_eq!(t.at(1), (400, 300));
    assert_eq!(t.left(1), Some(along(&route[3..], 900)));
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (400, 550));
    // o instantâneo leva a ordem, e lido de volta anda igual
    let kept = t.board.encode().and_then(|b| Board::read(&b, &t.map));
    let mut other = t.clone();
    other.board = kept.unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(other.tick(), t.tick());
    assert_eq!(t.at(1), (400, 700));
    assert_eq!(t.left(1), None);
    assert_eq!(hash_text(&other.board), hash_text(&t.board));
}

/// Parada bem numa dobra, a dobra já passou, mesmo quando está repetida; e a que para onde o caminho cruza a si mesmo
/// segue do cruzamento mais adiante, se o passo do Tick chegava lá.
#[test]
fn at_a_corner_and_at_a_crossing() {
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    t.order(1, along(&[(350, 100), (350, 100), (350, 400)], 250));
    assert_eq!(t.tick(), [same(1, 2)]);
    assert_eq!(t.at(1), (350, 100));
    // uma volta de 2 m que cruza em (200, 200): o passo de 2,50 m passa pelo cruzamento duas vezes
    let ring = [(240, 200), (240, 240), (200, 240), (200, 100), (900, 100)];
    let mut t = Table::new(&[(1, body(150, 200, ME)), (2, body(252, 200, Owner::Master))]);
    t.order(1, along(&ring, 250));
    // a 2 a barra a 2 cm de encostar, em (200, 200)
    assert_eq!(t.tick(), [same(1, 3)]);
    assert_eq!(t.at(1), (200, 200));
}

/// O caminho que passa outra vez por onde ela parou, além do passo deste Tick, não pula para lá, nem quando o passo
/// escolhido é maior que o da fase. E o último ponto repetido acaba com a ordem.
#[test]
fn only_what_the_step_reaches_has_passed() {
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    let route = along(&[(600, 100), (100, 100)], 900);
    t.order(1, route.clone());
    // com 9 m ela voltaria por (350, 100), mas a peça livre anda 2,50 m
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (350, 100));
    assert_eq!(t.left(1), Some(route));
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    t.order(1, along(&[(200, 100), (200, 100)], 250));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (200, 100));
}

/// O salto acaba com a ordem, mesmo com caminho pela frente: ela está no chão de baixo, e a pessoa decide de novo.
#[test]
fn the_jump_ends_the_order() {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 2000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [2000, 0], [2000, 1000], [0, 1000]]},
            {"tipo": "piso", "altura": 300, "pontos": [[0, 0], [400, 0], [400, 1000], [0, 1000]]}],
        "muros": [], "beiras": []}"#;
    let map = Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()));
    let mut t = Table::on(map, Mode::Pgr, &[(1, body(300, 500, ME))], &[]);
    t.order(
        1,
        Order::GoTo {
            dest: p(1500, 500),
            speed: 250,
            jump: true,
        },
    );
    let events = t.act(&Intent::CloseTick);
    let Some(EventKind::TickClosed { drops, more, .. }) = events.first().map(|e| &e.kind) else {
        return bad("tick");
    };
    assert_eq!(drops.iter().map(|d| d.0).collect::<Vec<_>>(), [1]);
    assert_eq!(more.going, []);
    assert!((401..1500).contains(&t.at(1).0), "{:?}", t.at(1));
    assert_eq!(t.left(1), None);
}

/// O caminho que vai e volta no mesmo Tick, até o ponto de partida: ela não saiu do lugar, mas andou, e segue dali. A
/// barrada no mesmo lugar, com um ponto do caminho já debaixo dela, acaba.
#[test]
fn there_and_back_is_not_standing_still() {
    let mut t = Table::new(&[(1, body(300, 300, ME))]);
    t.order(1, along(&[(400, 300), (100, 300)], 200));
    assert_eq!(t.tick(), [same(1, 1)]);
    assert_eq!(t.at(1), (300, 300));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (100, 300));
    let mut t = Table::new(&[(1, body(970, 200, ME))]);
    t.order(1, along(&[(970, 200), (1300, 200)], 200));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (970, 200));
}

/// O lugar do caminho é o mais perto de onde ela terminou, também quando o assentamento a pôs de lado.
#[test]
fn pushed_aside_it_goes_on_from_the_nearest_place() {
    // as duas chegam ao mesmo lugar no fim do Tick, e a de FAH menor cede
    let mut strong = body(600, 500, Owner::Master);
    strong.overhead_lift = 99;
    let mut t = Table::new(&[(1, body(100, 500, ME)), (2, strong)]);
    t.order(1, along(&[(340, 500), (340, 900)], 250));
    t.order(2, go(345, 500, 250));
    let going = t.tick();
    let at = t.at(1);
    assert_ne!(at, (340, 510), "alguém cedeu");
    // seja qual for o lugar, o que sobra termina no fim do caminho
    let Some(Order::GoAlong { path, .. }) = t.left(1) else {
        return bad("a ordem acabou");
    };
    assert_eq!(path.last(), Some(&p(340, 900)), "{going:?} {at:?}");
}

/// A que podia andar e não saiu do lugar para de tentar; a barrada tenta mais um Tick.
#[test]
fn barred_it_tries_once_more() {
    let mut t = Table::new(&[(1, body(800, 200, ME))]);
    t.order(1, go(1500, 200, 250));
    // para na parede: a borda encostada no eixo mais a metade da espessura
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (970, 200));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (970, 200));
    assert_eq!(t.left(1), None);
}

/// Quem mira uma peça continua, também parada junto dela, e volta a andar quando ela se afasta.
#[test]
fn the_chase_goes_on() {
    for order in [
        Order::Follow {
            target: 2,
            speed: 250,
        },
        Order::Approach {
            target: 2,
            speed: 250,
            jump: false,
        },
    ] {
        let mut t = Table::new(&[(1, body(100, 700, ME)), (2, body(400, 700, Owner::Master))]);
        t.order(1, order.clone());
        for _ in 0..3 {
            assert_eq!(t.tick(), [same(1, 0)]);
        }
        let stood = t.at(1);
        assert_eq!(t.tick(), [same(1, 0)]);
        assert_eq!(t.at(1), stood);
        t.order(2, go(800, 700, 250));
        assert_eq!(t.tick(), [same(1, 0), same(2, 0)]);
        t.tick();
        assert!(t.at(1).0 > stood.0, "{:?}", t.at(1));
        assert_eq!(t.left(1), Some(order));
        // e acaba com o alvo
        t.act(&Intent::Remove { piece: 2 });
        assert!(!matches!(
            t.left(1),
            Some(Order::Follow { .. } | Order::Approach { .. })
        ));
    }
}

/// O alvo que sai da vista no Tick: a ordem da peça do jogador vira a ida até onde ele estava no começo do Tick. A do
/// Mestre, que vê tudo, continua. A que já parou na marca acabou.
#[test]
fn the_target_out_of_sight_leaves_the_mark() {
    let chase = Order::Follow {
        target: 2,
        speed: 250,
    };
    let start = |me: (i32, i32)| {
        let foe = body(960, 540, Owner::Master);
        let mut fast = foe;
        fast.pace.movement_cm = 900;
        let mut t = Table::new(&[
            (1, body(me.0, me.1, ME)),
            (2, fast),
            (3, body(500, 100, Owner::Master)),
        ]);
        t.order(1, chase.clone());
        t.order(3, chase.clone());
        // contorna a ponta da parede e some atrás dela
        t.order(2, along(&[(1040, 540), (1040, 200)], 900));
        t
    };
    let mut t = start((600, 200));
    let mark = Going::ToMark {
        piece: 1,
        mark: p(960, 540),
    };
    assert_eq!(t.tick(), [mark, same(3, 0)]);
    assert_eq!(t.left(1), Some(go(960, 540, 250)));
    assert_eq!(t.left(3), Some(chase.clone()));
    assert!(t.view(None).pieces.iter().all(|q| q.piece != 2));
    // a 1 vai até a marca e a ordem acaba ali
    for _ in 0..6 {
        t.act(&Intent::Order {
            piece: 3,
            order: along(&[], 0),
        });
        t.tick();
    }
    assert_eq!(t.at(1), (960, 540));
    assert_eq!(t.left(1), None);
    // a 2,50 m da marca, chega nela no mesmo Tick
    let mut t = start((710, 540));
    assert_eq!(t.tick(), [same(3, 0)]);
    assert_eq!(t.at(1), (960, 540));
    assert_eq!(t.left(1), None);
}

/// O Mestre manda a peça do jogador, um aliado e uma dele atrás de quem o grupo não vê: a do jogador acaba no fechamento,
/// ande a escondida ou não, e as outras seguem.
#[test]
fn the_unseen_target_ends_the_order() {
    for order in [
        Order::Follow {
            target: 9,
            speed: 100,
        },
        Order::Approach {
            target: 9,
            speed: 100,
            jump: false,
        },
    ] {
        for lurker in [None, Some(go(1500, 900, 200))] {
            let mut t = Table::with(
                Mode::Pgr,
                &[
                    (1, body(100, 100, ME)),
                    (3, body(100, 500, Owner::Master)),
                    (4, body(100, 900, Owner::Master)),
                ],
                &[(9, body(1500, 300, Owner::Master))],
            );
            t.act(&Intent::Ally {
                piece: 3,
                shows_intents: true,
            });
            for id in [1, 3, 4] {
                t.order(id, order.clone());
            }
            if let Some(o) = lurker {
                t.order(9, o);
            }
            let going: Vec<u32> = t.tick().into_iter().map(Going::piece).collect();
            assert_eq!(
                going.iter().filter(|&&id| id != 9).collect::<Vec<_>>(),
                [&3, &4]
            );
            assert_eq!(t.left(1), None);
            assert_ne!(t.at(1), (100, 100));
            // e a do aliado continua fora da vista
            let view = t.view(None);
            let ally = view.pieces.iter().find(|q| q.piece == 3);
            let own = ally.and_then(|q| q.own.as_ref());
            assert!(own.is_some_and(|o| o.order.is_none()));
        }
    }
}

/// A ordem por uma secreta que o grupo não conhece não vai a ele, nem na vista nem na narração. A do aliado some, e o
/// mundo com ela é o mesmo que o mundo sem ordem nenhuma; na peça de jogador, ele só sabe que ela tem uma ordem, igual
/// para qualquer caminho assim. Aberta a porta à vista, ou por uma que ele conhece, vai inteira.
#[test]
fn the_order_through_the_secret_is_not_told() {
    let map = |secret: bool| {
        let text = format!(
            r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
            "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
            "muros": [{{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true}},
                {{"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
                "secreta": {secret}, "quem_abre": "todos"}},
                {{"de": [500, 500], "ate": [500, 1000], "espessura": 10, "tapa": true}}], "beiras": []}}"#
        );
        Map::from_json(&text).unwrap_or_else(|e| bad(&e.to_string()))
    };
    let through = [
        along(&[(450, 450), (600, 450)], 100),
        go(600, 200, 100),
        along(&[(450, 450), (600, 450), (300, 450)], 100),
        along(&[(600, 450)], 100),
    ];
    let clear = [along(&[(450, 450), (450, 800)], 100), go(300, 900, 100)];
    let shown = |t: &Table| {
        let view = t.view(None);
        let q = view.pieces.iter().find(|q| q.piece == 3);
        q.and_then(|q| q.own.as_ref()?.order.clone())
    };
    for ally in [false, true] {
        let owner = if ally { Owner::Master } else { ME };
        let table = |secret: bool| {
            let mut t = Table::on(
                map(secret),
                Mode::Pgr,
                &[(1, body(100, 700, ME)), (3, body(300, 450, owner))],
                &[],
            );
            if ally {
                t.act(&Intent::Ally {
                    piece: 3,
                    shows_intents: true,
                });
            }
            t
        };
        let sent = |t: &mut Table, order: &Order| {
            let before = t.view(None);
            let events = t.act(&Intent::Order {
                piece: 3,
                order: order.clone(),
            });
            let (batch, view) = filter(Some(&before), &t.board, &t.map, Audience::Players, &events);
            let told = batch.as_ref().is_some_and(|b| match b {
                ViewBatch::Diff { narration, .. } => !narration.is_empty(),
                ViewBatch::Whole(_) => false,
            });
            let whole = view.pieces.iter().any(|q| {
                q.piece == 3 && q.own.as_ref().and_then(|o| o.order.as_ref()) == Some(order)
            });
            assert_eq!(told, whole, "{order:?}");
            (batch.is_some(), view == before)
        };
        for order in &through {
            let mut t = table(true);
            assert_eq!(sent(&mut t, order), (!ally, ally), "{order:?}");
            let veiled = (!ally).then(|| along(&[(300, 450)], 100));
            assert_eq!(shown(&t), veiled);
        }
        // a porta que ele conhece não esconde a linha, e o muro inteiro ao lado dela esconde
        assert_eq!(sent(&mut table(false), &through[0]), (true, false));
        assert_eq!(sent(&mut table(false), &through[1]), (!ally, ally));
        for order in &clear {
            assert_eq!(sent(&mut table(true), order), (true, false), "{order:?}");
        }
        // parar uma ordem que o grupo não via também não conta que ela existia
        let mut t = table(true);
        sent(&mut t, &through[0]);
        let stop = along(&[], 100);
        let mut plain = table(true);
        assert_eq!(sent(&mut t, &stop), sent(&mut plain, &stop));
        assert_eq!(t.view(None), plain.view(None));
        // aberta à vista do grupo, ela está revelada, e a ordem aparece
        let mut t = table(true);
        sent(&mut t, &through[0]);
        t.act(&Intent::Door {
            piece: None,
            wall: 1,
            action: DoorAction::Open,
        });
        assert_eq!(shown(&t), Some(through[0].clone()));
    }
}

fn strike() -> Action {
    shot(false)
}

/// O golpe; o de recarga (`reload`) é o da besta, que não anda nem no Preparo.
fn shot(reload: bool) -> Action {
    Action {
        timing: Timing::new(1, 1, 2).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: reload,
            reload,
        },
    }
}

/// A besta recarrega parada, e a ordem de antes fica; parar também vale ali, para o dono e para o Mestre.
#[test]
fn stopping_works_while_reloading() {
    let mut t = Table::new(&[(1, body(100, 700, ME))]);
    t.order(1, go(900, 700, 100));
    t.act(&Intent::Declare {
        piece: 1,
        action: shot(true),
    });
    assert_eq!(t.board.clock().phase(1), Some(TimingPhase::Windup));
    let order = |order| Intent::Order { piece: 1, order };
    let walk = order(go(500, 700, 100));
    let stop = order(along(&[], 100));
    for role in [Role::Player(7), Role::Master] {
        let refused = validate(&t.board, &t.map, role, &walk).err();
        assert_eq!(refused, Some(Refusal::Move(MoveRefusal::Reload)));
        assert!(validate(&t.board, &t.map, role, &stop).is_ok());
    }
    let mut halted = t.clone();
    halted.act(&stop);
    assert_eq!(halted.tick(), []);
    assert_eq!((halted.at(1), halted.left(1)), ((100, 700), None));
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (100, 700));
}

/// O passo do Preparo é menor que o da ordem: os pontos passados saem dele. A peça para na ida, em cima do ponto a que ainda
/// vai voltar, e os dois ficam.
#[test]
fn the_step_of_the_phase_counts_the_points() {
    let mut t = Table::new(&[(1, body(100, 700, ME))]);
    t.order(1, along(&[(600, 700), (350, 700)], 900));
    t.act(&Intent::Declare {
        piece: 1,
        action: strike(),
    });
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (350, 700));
}

/// O enxame gasta passo para subir um muro baixo: ele para na ida, em cima do ponto da volta, e a ordem segue inteira.
#[test]
fn the_climb_of_the_swarm_counts_the_points() {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}],
        "muros": [{"de": [150, 0], "ate": [150, 1000], "espessura": 0, "tapa": false, "base": 0, "topo": 50}], "beiras": []}"#;
    let map = Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()));
    let mut swarm = body(100, 500, Owner::Master);
    swarm.swarm = Some(5);
    let mut t = Table::on(map, Mode::Pgr, &[(1, swarm)], &[]);
    t.order(1, along(&[(300, 500), (250, 500)], 250));
    let going = t.tick();
    let (x, _) = t.at(1);
    assert!(x < 300, "{x}");
    assert_eq!((x, going), (250, vec![same(1, 0)]));
}

/// Quem não pode andar nesta fase guarda a ordem, e volta a andar quando pode.
#[test]
fn the_blow_and_the_recovery_keep_the_order() {
    let mut t = Table::new(&[(1, body(100, 700, ME))]);
    let route = along(&[(300, 700), (900, 700)], 100);
    t.order(1, route.clone());
    t.act(&Intent::Declare {
        piece: 1,
        action: strike(),
    });
    let phase = |t: &Table| t.board.clock().phase(1);
    assert_eq!(phase(&t), Some(TimingPhase::Windup));
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (200, 700));
    for want in [
        TimingPhase::Blow(0),
        TimingPhase::Recovery,
        TimingPhase::Recovery,
    ] {
        assert_eq!(phase(&t), Some(want));
        assert_eq!(t.tick(), [same(1, 0)]);
        assert_eq!(t.at(1), (200, 700));
        assert_eq!(t.left(1), Some(route.clone()));
    }
    assert_eq!(phase(&t), Some(TimingPhase::Idle));
    assert_eq!(t.tick(), [same(1, 1)]);
    assert_eq!(t.at(1), (300, 700));
}

/// Parar vale em qualquer fase, e só parar: a ordem de andar segue recusada no Golpe e na Recuperação. Só o dono para a
/// dele, o Mestre para qualquer uma, a prévia da página concorda, e parar não mexe no relógio nem no lugar.
#[test]
fn stopping_works_in_every_phase() {
    let mut t = Table::new(&[(1, body(100, 700, ME)), (2, body(100, 300, ME))]);
    t.order(1, along(&[(900, 700)], 100));
    t.act(&Intent::Declare {
        piece: 1,
        action: strike(),
    });
    let stop = |piece| Intent::Order {
        piece,
        order: along(&[], 100),
    };
    let phases = [
        (TimingPhase::Windup, None),
        (TimingPhase::Blow(0), Some(MoveRefusal::Blow)),
        (TimingPhase::Recovery, Some(MoveRefusal::Recovery)),
        (TimingPhase::Recovery, Some(MoveRefusal::Recovery)),
        (TimingPhase::Idle, None),
    ];
    for (phase, why) in phases {
        assert_eq!(t.board.clock().phase(1), Some(phase));
        let kinds = |role, intent: &Intent| {
            validate(&t.board, &t.map, role, intent)
                .map(|all| all.into_iter().map(|e| e.kind).collect::<Vec<_>>())
        };
        let players = t.board.doors().players_map(&t.map).0;
        let ahead = |role, intent: &Intent| preview(&t.view(None), &players, role, intent);
        let walk = Intent::Order {
            piece: 1,
            order: along(&[(900, 700)], 100),
        };
        assert_eq!(kinds(Role::Player(7), &walk).err(), why.map(Refusal::Move));
        assert_eq!(ahead(Role::Player(7), &walk), kinds(Role::Player(7), &walk));
        // com ordem ou sem ordem (a 2), a resposta é a mesma
        for piece in [1, 2] {
            let want = Ok(vec![EventKind::Ordered {
                piece,
                order: along(&[], 100),
            }]);
            assert_eq!(kinds(Role::Player(7), &stop(piece)), want);
            assert_eq!(kinds(Role::Master, &stop(piece)), want);
            assert_eq!(ahead(Role::Player(7), &stop(piece)), want);
            assert_eq!(kinds(Role::Player(8), &stop(piece)), Err(Refusal::NotYours));
        }
        // parada: o lugar, a fase e o relógio são os de quem nunca teve ordem, e a fase não tem o que recusar
        let mut halted = t.clone();
        let clock = halted.board.clock().clone();
        halted.act(&stop(1));
        assert_eq!(halted.board.clock(), &clock);
        let was = halted.at(1);
        let events = halted.act(&Intent::CloseTick);
        assert_eq!(halted.at(1), was);
        assert_eq!(halted.left(1), None);
        assert!(
            matches!(&events[..], [Event { kind: EventKind::TickClosed { refused, more, .. }, .. }]
                if refused.is_empty() && more.going.is_empty()),
            "{events:?}"
        );
        t.tick();
        assert_eq!(halted.board.clock(), t.board.clock());
    }
    // fora do relógio, a recusa é a de sempre
    t.act(&Intent::Place {
        piece: 9,
        body: body(1500, 700, ME),
    });
    let out = validate(&t.board, &t.map, Role::Master, &stop(9));
    assert_eq!(
        out.map(|_| ()),
        Err(Refusal::Clock(ClockRefusal::UnknownPiece))
    );
}

/// Desfazer cada Tick devolve a ordem de antes dele, e refazer o histórico dá o mesmo estado.
#[test]
fn undoing_goes_back_one_tick_at_a_time() {
    let mut t = Table::new(&[(1, body(100, 100, ME)), (2, body(900, 900, Owner::Master))]);
    t.order(1, along(&[(300, 100), (300, 400), (700, 400)], 250));
    t.order(
        2,
        Order::Follow {
            target: 1,
            speed: 200,
        },
    );
    let mut before = Vec::new();
    for _ in 0..4 {
        before.push((t.board.clone(), t.board.seq() + 1));
        t.tick();
        let again = replay(&t.base, &t.map, &t.log).unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(hash_text(&again), hash_text(&t.board));
    }
    let close = |b: &Board| {
        validate(b, &t.map, Role::Master, &Intent::CloseTick)
            .map(|all| all.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    let mut log = t.log.clone();
    while let Some((was, seq)) = before.pop() {
        let (events, back) = undo(&t.base, &t.map, Role::Master, &log, seq, None)
            .unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(back.orders(), was.orders());
        assert_eq!(back.pieces(), was.pieces());
        // fechado outra vez, o Tick é o mesmo
        assert_eq!(close(&back), close(&was));
        log.extend(events);
    }
}

/// O exemplo do plano: o passo da peça acaba junto de uma escondida. Com e sem ela, a peça para no mesmo ponto, e o que
/// o jogador recebe é igual, a ordem que sobra inclusive.
#[test]
fn the_step_that_ends_beside_the_hidden() {
    let send = |hidden: &[(u32, Piece)]| {
        let mut t = Table::with(Mode::Pgr, &[(1, body(100, 700, ME))], hidden);
        t.order(1, go(900, 700, 250));
        let view = t.view(None);
        let events = t.act(&Intent::CloseTick);
        let sent = filter(Some(&view), &t.board, &t.map, Audience::Players, &events);
        (t, sent)
    };
    let (alone, a) = send(&[]);
    let (barred, b) = send(&[(5, body(402, 700, Owner::Master))]);
    assert_eq!(alone.at(1), (350, 700));
    assert_eq!(a, b);
    assert_eq!(alone.left(1), Some(go(900, 700, 250)));
    // sem a ordem na vista, os dois mundos já eram iguais: é ela que se prova aqui
    assert!(
        a.1.pieces[0]
            .own
            .as_ref()
            .is_some_and(|o| o.order.is_some())
    );
    assert_eq!(barred.left(1), alone.left(1));
}

/// A vista sem as ordens: o que o grupo vê fora elas.
fn erase(v: &View) -> View {
    let mut v = v.clone();
    for q in &mut v.pieces {
        if let Some(own) = &mut q.own {
            own.order = None;
        }
    }
    v
}

fn spot() -> impl Strategy<Value = (i32, i32)> {
    // uma grade de 50 cm numa sala de 5 m: o caminho cruza, dobra e volta sobre si muitas vezes
    (1..10_i32, 1..10_i32).prop_map(|(x, y)| (x * 50, y * 50))
}

/// Por que a peça não anda.
#[derive(Debug, Clone, Copy)]
enum Still {
    Blow,
    Recovery,
    Reload,
    Fallen,
}

/// Dois mundos em que a vista esconde uma ordem, e no segundo ela não existe.
#[derive(Debug, Clone, Copy)]
enum Pair {
    /// A aliada que mostra as intenções segue um alvo, que o Mestre esconde sem marca, ou retira.
    Lost,
    /// A ordem dela cruza uma secreta.
    Secret,
    /// A peça de jogador mira quem o grupo não vê.
    Unseen,
}

/// Os dois mundos com a peça parada na fase `still`, com a ordem escondida no primeiro.
fn hidden_orders(pair: Pair, still: Still, (x, y): (i32, i32), speed: i32) -> [Table; 2] {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}],
        "muros": [{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
            {"de": [500, 400], "ate": [500, 600], "espessura": 10, "tipo": "porta", "estado": "fechada", "secreta": true,
             "quem_abre": "todos"},
            {"de": [500, 600], "ate": [500, 1000], "espessura": 10, "tapa": true}], "beiras": []}"#;
    let map = Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()));
    let (owner, order) = match pair {
        Pair::Lost => (Owner::Master, Order::Follow { target: 4, speed }),
        Pair::Secret => (Owner::Master, along(&[(800, 500)], speed)),
        Pair::Unseen => (ME, Order::Follow { target: 9, speed }),
    };
    let pieces = [
        (1, body(x, y, owner)),
        (2, body(60, 60, ME)),
        (4, body(440, 940, Owner::Master)),
    ];
    let mut t = Table::on(
        map,
        Mode::Pgr,
        &pieces,
        &[(9, body(900, 900, Owner::Master))],
    );
    if owner == Owner::Master {
        t.act(&Intent::Ally {
            piece: 1,
            shows_intents: true,
        });
    }
    let stop = |t: &mut Table| {
        match still {
            Still::Fallen => t.act(&Intent::Fall { piece: 1, rest: 3 }),
            Still::Reload | Still::Blow | Still::Recovery => t.act(&Intent::Declare {
                piece: 1,
                action: shot(matches!(still, Still::Reload)),
            }),
        };
        let ticks = match still {
            Still::Blow => 1,
            Still::Recovery => 2,
            Still::Reload | Still::Fallen => 0,
        };
        for _ in 0..ticks {
            t.tick();
        }
    };
    let mut without = t.clone();
    t.order(1, order.clone());
    stop(&mut t);
    if let Pair::Lost = pair {
        without = t.clone();
        t.act(&Intent::Hide {
            piece: 4,
            mark: false,
        });
        without.act(&Intent::Remove { piece: 4 });
    } else {
        // sem a ordem escondida, ela anda até o mesmo lugar por uma que acaba ali
        let end = t.at(1);
        if end != (x, y) {
            without.order(1, go(end.0, end.1, speed));
        }
        stop(&mut without);
    }
    [t, without]
}

/// A recusa do passo de uma ordem que a vista esconde não vai na narração: o mundo com a ordem e o sem ela dão o mesmo.
/// Devolve quantas recusas houve, nos dois.
fn the_refusal_is_not_told(pair: Pair, still: Still, start: (i32, i32), speed: i32) -> usize {
    let mut worlds = hidden_orders(pair, still, start, speed);
    let mut views = worlds.each_ref().map(|t| t.view(None));
    assert_eq!(views[0], views[1], "{pair:?} {still:?}");
    let mut refusals = 0;
    for _ in 0..3 {
        let [a, b] = [0, 1].map(|k| {
            let t = &mut worlds[k];
            let events = t.act(&Intent::CloseTick);
            if let Some(EventKind::TickClosed { refused, .. }) = events.first().map(|e| &e.kind) {
                refusals += refused.len();
            }
            filter(
                Some(&views[k]),
                &t.board,
                &t.map,
                Audience::Players,
                &events,
            )
        });
        // livre, a que tem a ordem anda, e o grupo vê
        if erase(&a.1) != erase(&b.1) {
            break;
        }
        assert_eq!(a, b, "{pair:?} {still:?}");
        views = [a.1, b.1];
    }
    refusals
}

const PAIRS: [Pair; 3] = [Pair::Lost, Pair::Secret, Pair::Unseen];
const STILL: [Still; 4] = [Still::Blow, Still::Recovery, Still::Reload, Still::Fallen];

#[test]
fn the_refusal_of_a_hidden_order_is_not_told() {
    for pair in PAIRS {
        for still in STILL {
            let refusals = the_refusal_is_not_told(pair, still, (200, 500), 100);
            // a peça de jogador que mira quem o grupo não vê perde a ordem no fechamento: no Golpe já não a tem
            let ended = matches!((pair, still), (Pair::Unseen, Still::Blow | Still::Recovery));
            assert_eq!(refusals == 0, ended, "{pair:?} {still:?}");
        }
    }
    // a de uma ordem que o grupo vê vai
    let mut t = Table::new(&[(1, body(100, 700, ME))]);
    t.order(1, go(900, 700, 100));
    t.act(&Intent::Fall { piece: 1, rest: 2 });
    let view = t.view(None);
    let events = t.act(&Intent::CloseTick);
    let batch = filter(Some(&view), &t.board, &t.map, Audience::Players, &events).0;
    let Some(ViewBatch::Diff { narration, .. }) = batch else {
        return bad("lote");
    };
    assert!(
        matches!(&narration[..], [EventKind::TickClosed { refused, .. }] if refused[..] == [(1, MoveRefusal::FallRest)]),
        "{narration:?}"
    );
}

/// Quanto a peça pode estar fora da reta do trecho em que anda, em centímetros.
///
/// Cada Tick para num centímetro inteiro, arredondado para o lado do começo em cada eixo: o erro tem menos de 1 cm em cada
/// um, e os dois puxam para lados opostos da reta, então ela sai menos de 1 cm para o lado. O Tick seguinte vai dali
/// direto à dobra, e o desvio que já havia encolhe na proporção do que falta até ela. Por isso o limite de cada Tick é
/// `o de antes · falta agora / faltava antes + 1`: ele não cresce sem fim, e some na dobra, de onde o trecho seguinte
/// parte sem desvio. Em `n` Ticks iguais de um trecho de `N`, dá no máximo perto de `N / e`.
#[derive(Debug, Default, Clone, Copy)]
struct Slack {
    leg: usize,
    left: f64,
    off: f64,
}

impl Slack {
    /// O limite depois do Tick que deixou a peça no trecho `leg`, a `left` da dobra seguinte.
    fn after(self, leg: usize, left: f64) -> Self {
        let kept = if leg == self.leg && self.left > 0.0 {
            self.off * left / self.left
        } else {
            0.0
        };
        Self {
            leg,
            left,
            off: kept + 1.0,
        }
    }
}

fn float((x, y): (i32, i32)) -> (f64, f64) {
    (f64::from(x), f64::from(y))
}

/// Quanto `at` andou na reta de `a` a `b`, e quanto está para o lado dela.
fn on_and_off(a: (i32, i32), b: (i32, i32), at: (i32, i32)) -> (f64, f64) {
    let ((ax, ay), (bx, by), (x, y)) = (float(a), float(b), float(at));
    let (dx, dy) = (bx - ax, by - ay);
    let long = dx.hypot(dy).max(1.0);
    (
        ((x - ax) * dx + (y - ay) * dy) / long,
        ((x - ax) * dy - (y - ay) * dx) / long,
    )
}

/// A distância de `a` a `b`.
fn apart(a: (i32, i32), b: (i32, i32)) -> f64 {
    let ((ax, ay), (bx, by)) = (float(a), float(b));
    (bx - ax).hypot(by - ay)
}

/// A peça 1 anda por `route`, com as de `others` paradas. Enquanto a ordem fica, ela está no trecho que leva ao próximo
/// ponto, sai dele no máximo o que o arredondamento dá ([`Slack`]), e nele só vai para a frente. Devolve o maior desvio e
/// onde ela estava quando a ordem acabou.
fn goes_forward(
    start: (i32, i32),
    route: &[(i32, i32)],
    speed: i32,
    others: &[(i32, i32)],
) -> (f64, (i32, i32)) {
    let mut pieces = vec![(1, body(start.0, start.1, ME))];
    pieces.extend(
        (2..)
            .zip(others)
            .map(|(id, &(x, y))| (id, body(x, y, Owner::Master))),
    );
    let mut t = Table::new(&pieces);
    t.order(1, along(route, speed));
    let mut points = vec![start];
    points.extend(route);
    let (mut last, mut slack, mut most) = ((0, 0.0), Slack::default(), 0.0_f64);
    while t.left(1).is_some() {
        t.tick();
        let Some(Order::GoAlong { path, .. }) = t.left(1) else {
            break;
        };
        // o próximo ponto é o `k`: a ordem é sempre o fim da rota dada
        let k = points.len() - path.len();
        let rest: Vec<(i32, i32)> = path.iter().map(|q| (q.x(), q.y())).collect();
        assert_eq!(&rest[..], &points[k..]);
        let (a, b, at) = (points[k - 1], points[k], t.at(1));
        let (on, off) = on_and_off(a, b, at);
        slack = slack.after(k, apart(at, b));
        assert!(off.abs() <= slack.off + 1e-6, "{k} {on} {off} {slack:?}");
        assert!(on >= -5.0 && on <= apart(a, b).max(1.0) + 5.0, "{k} {on}");
        assert!(
            k > last.0 || on >= last.1 - 2.0,
            "voltou: {last:?} e {k} {on}"
        );
        last = (k, on);
        most = most.max(off.abs());
    }
    assert_eq!(t.left(1), None);
    (most, t.at(1))
}

/// Um caminho em que o desvio passa de 5 cm, sem ninguém por perto: um trecho longo a passo curto. Rente a uma peça parada, que
/// a segura a 1 ou 2 cm por Tick, a ordem acaba antes de o desvio crescer (ADR 0025).
#[test]
fn the_rounding_adds_up_to_a_limit() {
    let route = [(150, 150), (50, 350), (300, 50)];
    let (beside, end) = goes_forward((300, 250), &route, 61, &[(150, 300)]);
    let (alone, _) = goes_forward((500, 187), &[(416, 895)], 30, &[]);
    assert!(beside < 2.0, "{beside}");
    // ela andou e ficou pelo caminho
    assert!(apart((300, 250), end) > 50.0, "{end:?}");
    assert!(!route.contains(&end), "{end:?}");
    assert!((5.0..6.0).contains(&alone), "{alone}");
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, max_global_rejects: 200_000, ..ProptestConfig::default() })]

    /// Dois mundos por até seis Ticks, o B com escondidas a mais, paradas ou andando: enquanto o resto da vista for
    /// igual, a ordem que sobra e o lote são iguais, byte a byte. O lugar só muda por um encontro, e aí a prova para.
    #[test]
    fn the_orders_left_in_two_worlds(
        starts in prop::collection::vec(spot(), 2),
        routes in prop::collection::vec((prop::collection::vec(spot(), 1..7), 50..300_i32), 2),
        lurkers in prop::collection::vec((spot(), prop::option::of(spot())), 1..4),
        chase in any::<bool>(),
    ) {
        let bodies: Vec<(u32, Piece)> = (1..).zip(&starts).map(|(id, &(x, y))| (id, body(x, y, ME))).collect();
        let hidden: Vec<(u32, Piece)> =
            (5..).zip(&lurkers).map(|(id, &((x, y), _))| (id, body(x + 7, y + 3, Owner::Master))).collect();
        let near = |p: &Piece, q: &Piece| {
            let (dx, dy) = (p.pos.x() - q.pos.x(), p.pos.y() - q.pos.y());
            dx * dx + dy * dy <= 52 * 52
        };
        let all: Vec<Piece> = bodies.iter().chain(&hidden).map(|&(_, b)| b).collect();
        for (k, x) in all.iter().enumerate() {
            prop_assume!(all[..k].iter().all(|y| !near(x, y)));
        }
        let mut a = Table::with(Mode::Pgr, &bodies, &[]);
        let mut b = Table::with(Mode::Pgr, &bodies, &hidden);
        for t in [&mut a, &mut b] {
            t.order(1, along(&routes[0].0, routes[0].1));
            let second = if chase { Order::Follow { target: 1, speed: 120 } } else { along(&routes[1].0, routes[1].1) };
            t.order(2, second);
        }
        for (&(id, _), (_, to)) in hidden.iter().zip(&lurkers) {
            if let Some((x, y)) = *to {
                b.order(id, go(x, y, 200));
            }
        }
        let (mut va, mut vb) = (a.view(None), b.view(None));
        prop_assert_eq!(&va, &vb);
        for _ in 0..6 {
            let [ra, rb] = [(&mut a, &va), (&mut b, &vb)].map(|(t, v)| {
                let events = t.act(&Intent::CloseTick);
                filter(Some(v), &t.board, &t.map, Audience::Players, &events)
            });
            if erase(&ra.1) != erase(&rb.1) {
                break;
            }
            prop_assert_eq!(&ra, &rb);
            (va, vb) = (ra.1, rb.1);
        }
    }

    /// O atalho dos retângulos não muda a resposta: cruza se, e só se, a conta exata com todos os muros recusa um trecho.
    #[test]
    fn crossing_is_the_exact_count(
        walls in prop::collection::vec(((0..60_i32, 0..60_i32), (0..60_i32, 0..60_i32), 1..12_i32), 0..5),
        line in prop::collection::vec((0..60_i32, 0..60_i32), 1..6),
    ) {
        let walls: Vec<Wall> = walls
            .iter()
            .filter_map(|&(a, b, wide)| Wall::new(p(a.0, a.1), p(b.0, b.1), wide).ok())
            .collect();
        let line: Vec<Point> = line.iter().map(|&(x, y)| p(x, y)).collect();
        let exact = line.windows(2).any(|leg| check_path(1, leg, &walls, &[], &[]).is_err());
        prop_assert_eq!(crosses(&walls, &line), exact);
    }

    /// A secreta fechada e o muro comum no lugar dela: com as mesmas ordens do Mestre, na peça de jogador, no aliado que
    /// mostra as intenções e no que não mostra, o grupo recebe o mesmo, Tick após Tick.
    #[test]
    fn the_secret_and_the_wall_in_two_worlds(
        starts in prop::array::uniform3((any::<bool>(), 60..430_i32, 60..240_i32)),
        ticks in prop::collection::vec(
            prop::collection::vec(
                (0..3_usize, prop::collection::vec((40..960_i32, 40..960_i32), 0..4), 50..=250_i32, any::<bool>()),
                0..4,
            ),
            1..6,
        ),
    ) {
        let world = |door: &str| {
            let text = format!(
                r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
                "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
                "muros": [{{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true}},
                    {{"de": [500, 400], "ate": [500, 500], "espessura": 10, {door}}},
                    {{"de": [500, 500], "ate": [500, 1000], "espessura": 10, "tapa": true}}], "beiras": []}}"#
            );
            let map = Map::from_json(&text).unwrap_or_else(|e| bad(&e.to_string()));
            let pieces: Vec<(u32, Piece)> = [(1, ME, 0), (3, Owner::Master, 1), (4, Owner::Master, 2)]
                .iter()
                .zip(&starts)
                .map(|(&(id, owner, row), &(right, x, y))| {
                    (id, body(if right { x + 510 } else { x }, y + row * 330, owner))
                })
                .collect();
            let mut t = Table::on(map, Mode::Pgr, &pieces, &[]);
            for (piece, shows_intents) in [(3, true), (4, false)] {
                t.act(&Intent::Ally { piece, shows_intents });
            }
            t
        };
        let mut worlds = [
            world(r#""tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "todos""#),
            world(r#""tapa": true"#),
        ]
        .map(|t| {
            let view = t.view(None);
            (t, view)
        });
        prop_assert_eq!(&worlds[0].1, &worlds[1].1);
        for orders in &ticks {
            let given = orders.iter().map(|(who, path, speed, straight)| {
                let order = match path.first() {
                    Some(&(x, y)) if *straight => go(x, y, *speed),
                    _ => along(path, *speed),
                };
                Intent::Order { piece: [1, 3, 4][*who], order }
            });
            for intent in given.chain([Intent::CloseTick]) {
                let [a, b] = worlds.each_mut().map(|(t, view)| {
                    let events = t.act(&intent);
                    let (batch, new) = filter(Some(view), &t.board, &t.map, Audience::Players, &events);
                    view.clone_from(&new);
                    (batch, new)
                });
                prop_assert_eq!(a, b);
            }
        }
    }

    /// O mesmo que `the_refusal_of_a_hidden_order_is_not_told`, de qualquer lugar e com qualquer passo.
    #[test]
    fn the_hidden_order_in_two_worlds(
        pair in prop::sample::select(PAIRS.to_vec()),
        still in prop::sample::select(STILL.to_vec()),
        start in (100..400_i32, 200..800_i32),
        speed in 1..=250_i32,
    ) {
        the_refusal_is_not_told(pair, still, start, speed);
    }

    /// O Mestre manda a peça do jogador atrás de uma escondida, no mesmo lugar nos dois mundos, que no A fica parada e no B
    /// anda: o que o grupo recebe é igual, Tick após Tick. Se a ordem seguisse, a peça iria aonde a escondida foi.
    #[test]
    fn the_unseen_target_in_two_worlds(
        start in spot(),
        lair in (1100..1900_i32, 100..900_i32),
        away in prop::collection::vec((1100..1900_i32, 100..900_i32), 1..4),
        speed in 50..=250_i32,
        approach in any::<bool>(),
    ) {
        let make = |moves: bool| {
            let mut t = Table::with(
                Mode::Pgr,
                &[(1, body(start.0, start.1, ME))],
                &[(9, body(lair.0, lair.1, Owner::Master))],
            );
            let order = if approach {
                Order::Approach { target: 9, speed, jump: false }
            } else {
                Order::Follow { target: 9, speed }
            };
            t.order(1, order);
            if moves {
                t.order(9, along(&away, 250));
            }
            t
        };
        let (mut a, mut b) = (make(false), make(true));
        let (mut va, mut vb) = (a.view(None), b.view(None));
        prop_assert_eq!(&va, &vb);
        for _ in 0..4 {
            let [ra, rb] = [(&mut a, &va), (&mut b, &vb)].map(|(t, v)| {
                let events = t.act(&Intent::CloseTick);
                filter(Some(v), &t.board, &t.map, Audience::Players, &events)
            });
            prop_assert_eq!(&ra, &rb);
            (va, vb) = (ra.1, rb.1);
        }
    }

    /// Com peças paradas no caminho: enquanto a ordem fica, a peça está no trecho que leva ao próximo ponto, e nele só vai
    /// para a frente. Ela não volta a um ponto que já passou.
    #[test]
    fn it_never_goes_back(
        start in spot(),
        route in prop::collection::vec(spot(), 1..8),
        speed in 30..=250_i32,
        others in prop::collection::vec(spot(), 0..4),
    ) {
        let far = |a: (i32, i32), b: (i32, i32)| (a.0 - b.0).pow(2) + (a.1 - b.1).pow(2) > 52 * 52;
        for (k, &q) in others.iter().enumerate() {
            prop_assume!(far(start, q) && others[..k].iter().all(|&o| far(o, q)));
        }
        goes_forward(start, &route, speed, &others);
    }

    /// Sem ninguém no caminho, a ordem de vários Ticks leva a peça ao fim, por cima do caminho, no tempo que o passo
    /// dá.
    #[test]
    fn the_whole_path_is_walked(
        start in spot(),
        route in prop::collection::vec(spot(), 1..8),
        speed in 30..=250_i32,
    ) {
        let mut t = Table::new(&[(1, body(start.0, start.1, ME))]);
        t.order(1, along(&route, speed));
        let mut points = vec![start];
        points.extend(&route);
        let long: f64 = points.windows(2).map(|w| f64::from(w[1].0 - w[0].0).hypot(f64::from(w[1].1 - w[0].1))).sum();
        let (mut ticks, mut slack) = (0, Slack::default());
        while t.left(1).is_some() {
            t.tick();
            ticks += 1;
            prop_assert!(ticks <= 120);
            let Some(Order::GoAlong { path, .. }) = t.left(1) else { break };
            let k = points.len() - path.len();
            slack = slack.after(k, apart(t.at(1), points[k]));
            let (_, off) = on_and_off(points[k - 1], points[k], t.at(1));
            prop_assert!(off.abs() <= slack.off + 1e-6, "{k} {off} {slack:?}");
        }
        prop_assert_eq!(t.at(1), route[route.len() - 1]);
        // o arredondamento custa menos de 1 cm por Tick
        let most = (long / f64::from(speed - 1)).ceil() + 1.0;
        prop_assert!(f64::from(ticks) <= most, "{ticks} Ticks, e cabia em {most}");
    }
}
