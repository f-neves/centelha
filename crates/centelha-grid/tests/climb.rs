//! O caminho por trechos (ADR 0024, fatia 3): o Tick em frações, as trocas de apoio, quem barra quem, e as provas por sorteio.

mod table;

use centelha_grid::board::{
    Board, Climbing, Event, EventKind, Face, Going, Hold, Intent, On, Owner, Piece, Refusal, Role,
    apply, foot, redo_piece, replay, restore, undo, undo_piece, validate, wire,
};
use centelha_grid::climb::Way;
use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::Timing;
use centelha_grid::{Dir, Point};
use proptest::prelude::*;
use table::{bad, p, piece};

const GM: Role = Role::Master;

/// Uma sala de teto 300, que vai até x = 1000, com um pedaço a 320 e outro a 400. Os muros: 0 e 1, a quina para dentro; 2 e 3, de topo
/// 150, a quina para fora; 4, a porta fechada no alto do caminho; 5, sem teto em cima e sem topo.
const MAP: &str = r#"{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 2000, "altura": 1200, "regioes": [
    {"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1200], [0, 1200]], "teto": 300},
    {"tipo": "piso", "pontos": [[0, 900], [300, 900], [300, 1200], [0, 1200]], "teto": 320},
    {"tipo": "piso", "pontos": [[300, 900], [500, 900], [500, 1200], [300, 1200]], "teto": 400}], "beiras": [], "muros": [
    {"de": [100, 100], "ate": [900, 100], "espessura": 20, "tapa": true},
    {"de": [900, 100], "ate": [900, 700], "espessura": 20, "tapa": true},
    {"de": [300, 400], "ate": [500, 400], "espessura": 20, "tapa": true, "topo": 150},
    {"de": [500, 400], "ate": [500, 600], "espessura": 20, "tapa": true, "topo": 150},
    {"de": [900, 700], "ate": [900, 900], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos"},
    {"de": [1300, 100], "ate": [1700, 100], "espessura": 20, "tapa": true}]}"#;

fn the_map() -> Map {
    Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

/// A mesa com os eventos dela.
struct Mesa {
    m: Map,
    base: Board,
    board: Board,
    log: Vec<Event>,
}

/// Uma aranha gigante: 3 m no chão e 2 na parede, com 75 cm de raio e 33 de corpo.
fn spider(x: i32, y: i32) -> Piece {
    let mut b = piece(x, y, Owner::Master);
    (b.radius, b.height) = (75, 33);
    b.pace = pace(300, 600, 900);
    b
}

fn pace(movement_cm: i32, dash_cm: i32, run_cm: i32) -> Pace {
    Pace {
        movement_cm,
        dash_cm,
        run_cm,
    }
}

impl Mesa {
    fn new() -> Self {
        let m = the_map();
        let base = Board::new(&m, Mode::Pgr);
        Self {
            board: base.clone(),
            log: Vec::new(),
            m,
            base,
        }
    }

    /// Põe a peça na luta, com `climbs` cm por Tick na parede e no teto.
    fn put(&mut self, id: u32, body: Piece, climbs: Option<i32>) {
        self.put_as(id, body, climbs.map(|cm| climbing(pace(cm, 0, 0))));
    }

    fn put_as(&mut self, id: u32, body: Piece, climbing: Option<Climbing>) {
        self.event(EventKind::Placed {
            piece: id,
            body,
            hp: None,
            climbing,
        });
        self.act(&Intent::Initiative {
            rolls: vec![(id, 12, 0)],
        });
    }

    fn event(&mut self, kind: EventKind) {
        let e = Event {
            v: kind.version(),
            seq: self.board.seq() + 1,
            kind,
        };
        self.keep(&[e]);
    }

    /// Aplica e confere o que se guarda: o JSON, o instantâneo com os apoios, e o refazer pelos eventos.
    fn keep(&mut self, events: &[Event]) {
        for e in events {
            let text = wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}")));
            assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
            apply(&mut self.board, &self.m, e).unwrap_or_else(|why| bad(&format!("{why} {text}")));
        }
        let bytes = self.board.encode().unwrap_or_default();
        assert_eq!(Board::read(&bytes, &self.m).as_ref(), Ok(&self.board));
        self.log.extend_from_slice(events);
    }

    fn act(&mut self, intent: &Intent) -> Vec<Event> {
        let events = validate(&self.board, &self.m, GM, intent);
        let events = events.unwrap_or_else(|why| bad(&format!("{why} {intent:?}")));
        self.keep(&events);
        events
    }

    fn order(&mut self, id: u32, route: Vec<Way>) {
        let speed = self.board.pieces().get(id).map_or(0, |p| p.pace.run_cm);
        let order = Order::Climb { route, speed };
        let intent = Intent::Order { piece: id, order };
        let text = wire::intent_to_json(&intent).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(wire::intent_from_json(&text).as_ref(), Ok(&intent));
        self.act(&intent);
    }

    fn close(&mut self) -> Vec<Event> {
        self.act(&Intent::CloseTick)
    }

    fn at(&self, id: u32) -> (i32, i32) {
        let p = self.board.pieces().get(id).map(|p| p.pos);
        p.map_or((-1, -1), |p| (p.x(), p.y()))
    }

    fn hold(&self, id: u32) -> Option<Hold> {
        self.board.climbers().get(id).and_then(|c| c.hold)
    }

    /// O muro, o lugar e a altura; ou o teto e a altura.
    fn spot(&self, id: u32) -> Option<(usize, i32, i32)> {
        self.hold(id).map(|h| match h {
            Hold::Wall { wall, along, z, .. } => (wall, along, z),
            Hold::Ceiling { z } => (99, 0, z),
        })
    }
}

fn climbing(pace: Pace) -> Climbing {
    Climbing {
        pace,
        ceiling: true,
    }
}

fn floor(path: &[(i32, i32)]) -> Way {
    Way::Floor(path.iter().map(|q| p(q.0, q.1)).collect())
}

fn ceiling(path: &[(i32, i32)]) -> Way {
    Way::Ceiling(path.iter().map(|q| p(q.0, q.1)).collect())
}

fn wall(wall: usize, face: Face, points: &[(i32, i32)]) -> Way {
    Way::Wall {
        wall,
        face,
        points: points.to_vec(),
    }
}

/// O exemplo do ADR: com a parede a 1,5 m, meio Tick até ela e 1 m para cima; no seguinte, mais 2 m, até o teto. Cada trecho vem no
/// evento com os instantes, e a peça que só anda no chão não entra nele.
#[test]
fn the_tick_is_spent_in_fractions() {
    let mut t = Mesa::new();
    t.put(3, spider(700, 335), Some(200));
    t.order(
        3,
        vec![floor(&[(700, 185)]), wall(0, Face::Right, &[(600, 300)])],
    );
    let events = t.close();
    assert_eq!((t.at(3), t.spot(3)), ((700, 185), Some((0, 600, 100))));
    let EventKind::TickClosed { more, .. } = &events[0].kind else {
        return bad("tick");
    };
    assert_eq!(
        more.going,
        vec![Going::Same {
            piece: 3,
            passed: 1
        }]
    );
    assert_eq!(more.paths, vec![]);
    let (id, rested) = &more.climbs[0];
    assert_eq!((*id, rested.hold), (3, t.hold(3)));
    let legs: Vec<_> = (rested.legs.iter())
        .map(|l| (l.on, l.points.clone()))
        .collect();
    assert_eq!(
        legs,
        vec![
            (On::Floor, vec![(700, 335, 0), (700, 185, 500)]),
            (
                On::Wall(0, Face::Right),
                vec![(600, 0, 500), (600, 100, 1000)]
            ),
        ]
    );
    t.close();
    assert_eq!(t.spot(3), Some((0, 600, 300)));
    assert!(t.board.orders().is_empty());
    // só no chão, o caminho vai nos `caminhos`, e nada nos `apoios`
    let mut t = Mesa::new();
    t.put(3, spider(700, 600), Some(200));
    t.order(
        3,
        vec![floor(&[(700, 185)]), wall(0, Face::Right, &[(600, 300)])],
    );
    let events = t.close();
    let EventKind::TickClosed { more, .. } = &events[0].kind else {
        return bad("tick");
    };
    assert_eq!((t.at(3), more.climbs.len()), ((700, 300), 0));
    assert_eq!(
        more.paths,
        vec![(3, vec![(p(700, 600), 0), (p(700, 300), 1000)])]
    );
}

/// Chão, parede, teto, a outra parede e o chão, com o desfazer e o refazer, da mesa e da peça, em cada troca.
#[test]
fn around_the_room_and_back() {
    let mut t = Mesa::new();
    t.put(3, spider(700, 185), Some(200));
    t.order(
        3,
        vec![
            wall(0, Face::Right, &[(600, 200)]),
            ceiling(&[(700, 185), (815, 300)]),
            wall(1, Face::Right, &[(200, 100)]),
            floor(&[(815, 300), (600, 300)]),
        ],
    );
    let mut spots = Vec::new();
    for _ in 0..8 {
        let before = t.board.clone();
        t.close();
        let now = (t.at(3), t.spot(3));
        // da mesa
        let (back, undone) = undo(&t.base, &t.m, GM, &t.log, t.board.seq(), None)
            .unwrap_or_else(|why| bad(&format!("{why}")));
        assert_eq!(undone.climbers(), before.climbers());
        assert_eq!(undone.pieces(), before.pieces());
        assert_eq!(undone.orders(), before.orders());
        let mut log = t.log.clone();
        log.extend(back);
        let (_, redone) = restore(&t.base, &t.m, GM, &log, t.board.seq())
            .unwrap_or_else(|why| bad(&format!("{why}")));
        assert_eq!(redone.climbers(), t.board.climbers());
        assert_eq!(redone.pieces(), t.board.pieces());
        // de uma peça
        let was = t.board.climbers().get(3).copied();
        if before.climbers().get(3) != t.board.climbers().get(3)
            || before.pieces() != t.board.pieces()
        {
            let back = undo_piece(&t.base, &t.m, GM, &t.log, 3);
            t.keep(&back.unwrap_or_else(|why| bad(&format!("{why}"))).0);
            assert_eq!(t.board.climbers(), before.climbers());
            assert_eq!(t.board.pieces(), before.pieces());
            let on = redo_piece(&t.base, &t.m, GM, &t.log, 3);
            t.keep(&on.unwrap_or_else(|why| bad(&format!("{why}"))).0);
            assert_eq!(t.board.climbers().get(3).copied(), was);
        }
        spots.push(now);
        if t.board.orders().is_empty() {
            break;
        }
    }
    assert_eq!(
        spots,
        vec![
            ((700, 185), Some((0, 600, 200))),
            // sobe o metro que falta sem que o caminho o diga, e anda 1 no teto
            ((770, 255), Some((99, 0, 300))),
            ((815, 300), Some((1, 200, 164))),
            ((761, 300), None),
            ((600, 300), None),
        ]
    );
}

/// Na quina para dentro a base encosta nas duas paredes no mesmo ponto, e na quina para fora a peça dá a volta na ponta: as duas sem
/// custo. Por cima do muro, paga a espessura.
#[test]
fn from_wall_to_wall() {
    // (725, 100) ao longo do muro 0 é (825, 185), e a 85 do muro 1
    let mut t = Mesa::new();
    t.put(3, spider(815, 185), Some(200));
    t.order(
        3,
        vec![
            wall(0, Face::Right, &[(715, 100)]),
            wall(1, Face::Right, &[(85, 100), (185, 100)]),
        ],
    );
    t.close();
    assert_eq!((t.at(3), t.spot(3)), ((815, 285), Some((1, 185, 100))));
    // para fora: do norte do 2 ao leste do 3
    let mut t = Mesa::new();
    t.put(3, spider(450, 315), Some(200));
    t.order(
        3,
        vec![
            wall(2, Face::Left, &[(150, 100), (200, 100)]),
            wall(3, Face::Left, &[(0, 100), (50, 100)]),
        ],
    );
    t.close();
    assert_eq!((t.at(3), t.spot(3)), ((585, 450), Some((3, 50, 100))));
    // por cima: 150 até o topo, 20 de espessura, e 30 do outro lado
    let mut t = Mesa::new();
    t.put(3, spider(400, 315), Some(200));
    t.order(
        3,
        vec![
            wall(2, Face::Left, &[(100, 50)]),
            wall(2, Face::Right, &[(100, 0)]),
            floor(&[(400, 485), (400, 600)]),
        ],
    );
    t.close();
    assert_eq!((t.at(3), t.spot(3)), ((400, 485), Some((2, 100, 120))));
    t.close();
    assert_eq!((t.at(3), t.spot(3)), ((400, 600), None));
}

/// Anda por `route` até parar, e diz onde a peça ficou.
fn ends(body: Piece, route: Vec<Way>) -> ((i32, i32), Option<(usize, i32, i32)>) {
    let mut t = Mesa::new();
    t.put(3, body, Some(200));
    t.order(3, route);
    for _ in 0..30 {
        if t.board.orders().is_empty() {
            return (t.at(3), t.spot(3));
        }
        t.close();
    }
    bad("não acaba")
}

/// O que barra: o topo, o muro que o mapa não diz até onde vai, a ponta do muro, a porta, a borda do teto e o degrau dele, e o teto
/// baixo demais para o corpo.
#[test]
fn what_bars_the_climber() {
    let low = (100, 300);
    assert_eq!(
        ends(spider(400, 315), vec![wall(2, Face::Left, &[low])]),
        ((400, 315), Some((2, 100, 150)))
    );
    // sem teto e sem topo, sobe-se até 2 m, e não se passa por cima
    let bare = vec![
        wall(5, Face::Right, &[low]),
        wall(5, Face::Left, &[(100, 0)]),
    ];
    assert_eq!(
        ends(spider(1400, 185), bare),
        ((1400, 185), Some((5, 100, 200)))
    );
    // além da ponta não há muro
    let past = vec![wall(0, Face::Right, &[(10, 100), (10, 150)])];
    assert_eq!(
        ends(spider(110, 185), past),
        ((110, 185), Some((0, 10, 150)))
    );
    // o muro 1 entra no corpo antes da quina
    let into = vec![wall(0, Face::Right, &[(600, 100), (800, 100)])];
    assert_eq!(
        ends(spider(700, 185), into),
        ((815, 185), Some((0, 715, 100)))
    );
    // no teto: o muro que chega a ele barra, e o de 150 não
    let over = vec![
        wall(0, Face::Right, &[(300, 300)]),
        ceiling(&[(400, 185), (400, 700)]),
    ];
    assert_eq!(
        ends(spider(400, 185), over),
        ((400, 700), Some((99, 0, 300)))
    );
    let shut = vec![
        wall(0, Face::Right, &[(600, 300)]),
        ceiling(&[(700, 185), (700, 800), (950, 800)]),
    ];
    assert_eq!(
        ends(spider(700, 185), shut),
        ((815, 800), Some((99, 0, 300)))
    );
    let edge = vec![
        wall(0, Face::Right, &[(600, 300)]),
        ceiling(&[(700, 185), (700, 1100), (1100, 1100)]),
    ];
    assert_eq!(
        ends(spider(700, 185), edge),
        ((1000, 1100), Some((99, 0, 300)))
    );
    // de um teto a outro, só o degrau de quem anda: 20 cm são muito para a aranha, e pouco para quem tem 1,70 m; 80 são para os dois
    let steps = |y: i32| {
        vec![
            wall(0, Face::Right, &[(100, 300)]),
            ceiling(&[(200, y), (200, 1000), (400, 1000)]),
        ]
    };
    assert_eq!(
        ends(spider(200, 185), steps(185)),
        ((200, 899), Some((99, 0, 300)))
    );
    let tall = piece(200, 135, Owner::Master);
    assert_eq!(ends(tall, steps(135)), ((299, 1000), Some((99, 0, 320))));
    // quem não cabe entre o chão e o teto não vai a ele
    let mut huge = tall;
    huge.height = 301;
    assert_eq!(ends(huge, steps(135)), ((200, 135), Some((0, 100, 300))));
}

/// A peça parada no chão em (700, 400), e a aranha que passa pelo teto em cima dela, ou a outra que anda no chão embaixo.
fn crossing(under: i32, climber_height: i32, side: u32) -> Mesa {
    let mut t = Mesa::new();
    let mut body = spider(700, 185);
    body.height = climber_height;
    t.put(3, body, Some(900));
    let mut other = piece(700, 400, Owner::Master);
    (other.height, other.side) = (under, side);
    t.put(4, other, None);
    t.order(
        3,
        vec![
            wall(0, Face::Right, &[(600, 300)]),
            ceiling(&[(700, 185), (700, 600)]),
        ],
    );
    t
}

/// No teto de 3 m, a aranha de 33 cm passa por cima de quem tem 1,70 m, e o bicho de 1,90 m de corpo, não, se é inimigo. O aliado deixa
/// passar, mas ninguém para sobre ele.
#[test]
fn they_bar_each_other_by_height() {
    let end = |under, height, side| {
        let mut t = crossing(under, height, side);
        t.close();
        t.close();
        t.at(3)
    };
    assert_eq!(end(170, 33, 0), (700, 600));
    // de 267 a 300: quem tem 2,67 m só encosta
    assert_eq!(end(267, 33, 0), (700, 600));
    assert_eq!(end(268, 33, 0), (700, 300));
    assert_eq!(end(170, 190, 0), (700, 300));
    assert_eq!(end(170, 190, 1), (700, 600));
    // o passo que acabaria sobre o aliado recua
    let mut t = crossing(170, 190, 1);
    t.order(
        3,
        vec![
            wall(0, Face::Right, &[(600, 300)]),
            ceiling(&[(700, 185), (700, 420)]),
        ],
    );
    t.close();
    assert_eq!(t.at(3), (700, 300));
}

/// Quem anda no chão para em quem está na parede se o corpo dele chega à altura do seu: a faixa que sai da parede pelo comprimento do
/// corpo, e não o círculo da base.
#[test]
fn who_is_on_the_wall_bars_the_floor() {
    let walk = |z: i32, y: i32, side: u32| {
        let mut t = Mesa::new();
        t.put(3, spider(600, 185), Some(300));
        t.order(3, vec![wall(0, Face::Right, &[(500, z)])]);
        t.close();
        assert_eq!(t.spot(3), Some((0, 500, z)));
        let mut other = piece(400, y, Owner::Master);
        (other.side, other.pace) = (side, pace(900, 900, 900));
        t.put(4, other, None);
        let order = Order::GoTo {
            dest: p(800, y),
            speed: 900,
            jump: false,
        };
        t.act(&Intent::Order { piece: 4, order });
        t.close();
        t.at(4)
    };
    // a aranha ocupa de z - 75 a z + 75, e de 110 a 143 cm de y
    assert_eq!(walk(245, 140, 0), (800, 140));
    assert_eq!(walk(244, 140, 0), (500, 140));
    assert_eq!(walk(100, 168, 0), (800, 168));
    assert_eq!(walk(100, 167, 0).0 < 600, true);
    // a aliada deixa passar
    assert_eq!(walk(100, 140, 1), (800, 140));
}

/// Fora do chão só se anda por trechos: a rota, a porta e as outras ordens recusam, e também mirar quem está lá. O jogador ainda não pede a
/// ordem por trechos, e quem não escala não a recebe.
#[test]
fn off_the_floor_only_by_the_way() {
    let mut t = Mesa::new();
    t.put(3, spider(700, 185), Some(200));
    t.put(4, piece(700, 500, Owner::Player(7)), None);
    let up = vec![wall(0, Face::Right, &[(600, 200)])];
    t.order(3, up.clone());
    t.close();
    let goes = |piece: u32, order: Order| Intent::Order { piece, order };
    let to = Order::GoTo {
        dest: p(700, 400),
        speed: 100,
        jump: false,
    };
    let follow = Order::Follow {
        target: 3,
        speed: 100,
    };
    let ask = |t: &Mesa, role: Role, i: &Intent| validate(&t.board, &t.m, role, i).err();
    let off = Some(Refusal::OffTheFloor);
    assert_eq!(ask(&t, GM, &goes(3, to.clone())), off);
    assert_eq!(ask(&t, GM, &goes(4, follow)), off);
    assert_eq!(ask(&t, GM, &goes(4, to)), None);
    let halt = Order::GoAlong {
        path: vec![],
        speed: 0,
        jump: false,
    };
    assert_eq!(ask(&t, GM, &goes(3, halt)), None);
    let climb = |route: Vec<Way>| Order::Climb { route, speed: 100 };
    let bad_order = Some(Refusal::BadOrder);
    assert_eq!(ask(&t, GM, &goes(4, climb(up.clone()))), bad_order);
    let player = Role::Player(7);
    assert!(ask(&t, player, &goes(4, climb(up.clone()))).is_some());
    for route in [
        vec![],
        vec![floor(&[])],
        vec![floor(&[(1, 1)]), floor(&[(2, 2)])],
        vec![wall(4, Face::Left, &[(1, 1)])],
        vec![wall(99, Face::Left, &[(1, 1)])],
        vec![wall(0, Face::Left, &[(-1, 1)])],
        vec![wall(0, Face::Left, &[(1, 40_000)])],
        vec![floor(&[(1, 1); 257])],
    ] {
        assert_eq!(ask(&t, GM, &goes(3, climb(route))), bad_order);
    }
}

/// A corrida vale na parede na proporção de cada passo; sem arranque nem corrida ali, vale o de batalha; e quem esteve na parede recomeça
/// os Ticks de Arranque.
#[test]
fn the_run_starts_again() {
    let run = |climbs: Pace| {
        let mut t = Mesa::new();
        t.put_as(3, spider(700, 335), Some(climbing(climbs)));
        let timing = Timing::new(1, 1, 0).unwrap_or_else(|_| bad("régua"));
        let kind = ActionKind::Run;
        t.act(&Intent::Declare {
            piece: 3,
            action: Action { timing, kind },
        });
        t
    };
    // 600 no chão: 150 são um quarto do Tick; sobram 3/4 dos passos da parede
    for (climbs, z) in [(pace(200, 0, 0), 150), (pace(200, 300, 0), 225)] {
        let mut t = run(climbs);
        t.order(
            3,
            vec![floor(&[(700, 185)]), wall(0, Face::Right, &[(600, 290)])],
        );
        t.close();
        assert_eq!(t.spot(3), Some((0, 600, z)));
        let streak = t.board.clock().piece(3).map(|p| format!("{p:?}"));
        assert!(streak.is_some_and(|s| s.contains("run_streak: 0")));
    }
}

/// A ordem inteira de uma vez, pelo Mestre.
#[test]
fn the_whole_way_at_once() {
    let mut t = Mesa::new();
    t.put(3, spider(700, 335), Some(200));
    t.order(
        3,
        vec![
            floor(&[(700, 185)]),
            wall(0, Face::Right, &[(600, 300)]),
            ceiling(&[(700, 185), (200, 700)]),
        ],
    );
    t.act(&Intent::Complete { piece: 3 });
    assert_eq!((t.at(3), t.spot(3)), ((200, 700), Some((99, 0, 300))));
    assert!(t.board.orders().is_empty());
}
