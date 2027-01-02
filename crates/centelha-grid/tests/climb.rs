//! O caminho por trechos (ADR 0024, fatia 3): o Tick em frações, as trocas de apoio, quem barra quem, e as provas por sorteio.

mod table;

use centelha_grid::Point;
use centelha_grid::board::batch::filter;
use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::{
    Board, Climbing, Event, EventKind, Face, Fall, Going, Hold, Intent, On, Owner, Piece, Refusal,
    Role, apply, foot, redo_piece, restore, undo, undo_piece, validate, wire,
};
use centelha_grid::climb::Way;
use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
use centelha_grid::door::DoorUse;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::path::check_path;
use centelha_grid::tick::Order;
use centelha_grid::timing::Timing;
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
    map_of(MAP)
}

fn map_of(text: &str) -> Map {
    Map::from_json(text).unwrap_or_else(|e| bad(&format!("{e}")))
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
        Self::on(the_map())
    }

    fn on(m: Map) -> Self {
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

/// O lugar, e o apoio de [`Mesa::spot`].
type End = ((i32, i32), Option<(usize, i32, i32)>);

/// Anda por `route` até parar, e diz onde a peça ficou.
fn ends(body: Piece, route: Vec<Way>) -> End {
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
    assert!(walk(100, 167, 0).0 < 600);
    // a aliada deixa passar
    assert_eq!(walk(100, 140, 1), (800, 140));
}

/// Quem persegue contorna a aranha da parede só se o corpo dela chega à altura do de quem anda (ADR 0025).
#[test]
fn the_chase_goes_around_the_low_spider_only() {
    let walk = |z: i32, y: i32| {
        let mut t = Mesa::new();
        let body = spider(700, 185);
        t.put(3, body, Some(900));
        t.order(3, vec![wall(0, Face::Right, &[(600, z)])]);
        t.close();
        assert_eq!(t.spot(3), Some((0, 600, z)));
        let mut runner = piece(500, y, Owner::Player(7));
        runner.pace = pace(900, 900, 900);
        t.put(4, runner, None);
        t.put(5, piece(840, y, Owner::Master), None);
        let order = Order::Follow {
            target: 5,
            speed: 900,
        };
        t.act(&Intent::Order { piece: 4, order });
        let events = t.close();
        let path = events.iter().find_map(|e| match &e.kind {
            EventKind::TickClosed { more, .. } => {
                more.paths.iter().find(|w| w.0 == 4).map(|w| w.1.len())
            }
            _ => None,
        });
        (t.at(4).0 > 780, path.unwrap_or(0) > 2)
    };
    // alta, ela passa por baixo, em reta; baixa, dá a volta
    assert_eq!(walk(245, 140), (true, false));
    assert_eq!(walk(100, 140), (true, true));
}

/// Fora do chão só se anda por trechos: a rota, a porta e as outras ordens recusam, e também mirar quem está lá. Quem não escala
/// não recebe a ordem por trechos.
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
    assert_eq!(ask(&t, player, &goes(4, climb(up.clone()))), bad_order);
    for route in [
        vec![],
        vec![floor(&[])],
        vec![floor(&[(1, 1)]), floor(&[(2, 2)])],
        vec![wall(4, Face::Left, &[(1, 1)])],
        vec![wall(99, Face::Left, &[(1, 1)])],
        vec![wall(0, Face::Left, &[(i32::MIN, 1)])],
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

/// A porta secreta se abre no mesmo Tick em que a peça sobe nela, ou nela se mexe: a peça acaba o Tick no chão, e o combate se lê de
/// volta. Nas duas ordens de número.
#[test]
fn the_secret_door_opens_under_the_climber() {
    let text = MAP.replace(r#""secreta": false"#, r#""secreta": true"#);
    for (climber, opener) in [(3, 4), (4, 3)] {
        for already in [false, true] {
            let mut t = Mesa::on(map_of(&text));
            t.put(climber, spider(815, 800), Some(100));
            t.put(opener, piece(940, 740, Owner::Master), None);
            let order = Order::Use {
                wall: 4,
                what: DoorUse::Open,
                path: Vec::new(),
                speed: 0,
            };
            t.act(&Intent::Order {
                piece: opener,
                order,
            });
            // abrir leva um Tick de preparo
            let up = vec![wall(4, Face::Right, &[(100, 290)])];
            if already {
                t.order(climber, up);
                t.close();
                assert_eq!(t.spot(climber), Some((4, 100, 100)));
            } else {
                t.close();
                t.order(climber, up);
            }
            t.close();
            let open = t.board.doors().get(4).map(|d| d.state);
            assert_eq!(open, Some(DoorState::Open));
            assert_eq!((t.at(climber), t.spot(climber)), ((815, 800), None));
        }
    }
}

/// A ordem de passo 0 não leva a lugar nenhum, também quando o Mestre completa: no chão é assim.
#[test]
fn no_pace_no_way() {
    let mut t = Mesa::new();
    t.put(3, spider(700, 335), Some(200));
    let route = vec![floor(&[(700, 185)]), wall(0, Face::Right, &[(600, 300)])];
    let order = Order::Climb { route, speed: 0 };
    t.act(&Intent::Order { piece: 3, order });
    t.act(&Intent::Complete { piece: 3 });
    assert_eq!((t.at(3), t.spot(3)), ((700, 335), None));
}

/// Quem esbarra numa peça no trecho de chão, rente a um muro torto, não para no ponto inteiro que entra nele, nem quando recua de um
/// aliado.
#[test]
fn who_is_stopped_beside_a_slanted_wall_is_out_of_it() {
    let text = MAP.replace(
        r#"{"de": [1300, 100], "ate": [1700, 100]"#,
        r#"{"de": [200, 700], "ate": [737, 883]"#,
    );
    let m = map_of(&text);
    let w = m.walls()[5];
    let at = |s: i32| {
        let q = foot(&w, Face::Left, s, 75).unwrap_or_else(|| bad("pé"));
        (q.x(), q.y())
    };
    // as duas pontas do trecho mais rentes ao muro
    let gap = |s: &i32| {
        let (x, y) = at(*s);
        (i64::from(x - 200) * 183 - i64::from(y - 700) * 537).abs()
    };
    let tight = |from: i32, to: i32| (from..to).min_by_key(gap).unwrap_or(from);
    let (from, to) = (tight(80, 120), tight(360, 400));
    let mut stopped = 0;
    for side in [0, 1] {
        for along in 150..260 {
            let mut t = Mesa::on(m.clone());
            t.put(3, spider(at(from).0, at(from).1), Some(300));
            let (x, y) = at(along + 100);
            let mut other = piece(x, y, Owner::Master);
            other.side = side;
            t.put(4, other, None);
            t.order(3, vec![floor(&[at(to)]), wall(5, Face::Left, &[(to, 50)])]);
            t.close();
            let here = p(t.at(3).0, t.at(3).1);
            stopped += i32::from(t.at(3) != at(from) && t.at(3) != at(to));
            let free = check_path(75, &[here, here], &[w], &[], &[]);
            assert!(free.is_ok(), "{side} {along}: {here:?}");
        }
    }
    assert!(stopped > 100, "{stopped}");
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

/// O corpo de uma peça, em cm: os pontos dele, um a cada poucos cm, e se um ponto está dentro dele com a folga `slack`.
enum Solid {
    /// Um cilindro: o centro, o raio e as duas alturas.
    Round((f64, f64), f64, (f64, f64)),
    /// Um cilindro deitado, que sai da parede: o pé dele na face, a direção do muro, a que sai dele, o raio, a altura do centro e o
    /// comprimento.
    Strip((f64, f64), (f64, f64), (f64, f64), f64, f64, f64),
}

impl Solid {
    fn of(t: &Mesa, id: u32) -> Option<Self> {
        let b = t.board.pieces().get(id)?;
        let at = (f64::from(b.pos.x()), f64::from(b.pos.y()));
        let (r, h) = (f64::from(b.radius), f64::from(b.height));
        Some(match t.hold(id) {
            None => Self::Round(at, r, (0.0, h)),
            Some(Hold::Ceiling { z }) => Self::Round(at, r, (f64::from(z) - h, f64::from(z))),
            Some(Hold::Wall {
                wall,
                face,
                along,
                z,
                ..
            }) => {
                let w = &t.m.walls()[wall];
                let (a, len) = axis(w);
                let side = if face == Face::Right { 1.0 } else { -1.0 };
                let out = (-len.1 * side, len.0 * side);
                let (s, half) = (f64::from(along), f64::from(w.thickness()) / 2.0);
                let foot = (
                    a.0 + len.0 * s + out.0 * half,
                    a.1 + len.1 * s + out.1 * half,
                );
                Self::Strip(foot, len, out, r, f64::from(z), h)
            }
        })
    }

    fn has(&self, (x, y, z): (f64, f64, f64), slack: f64) -> bool {
        match self {
            Self::Round(c, r, (low, high)) => {
                (x - c.0).hypot(y - c.1) < r - slack && z > low + slack && z < high - slack
            }
            Self::Strip(f, u, n, r, mid, h) => {
                let d = (x - f.0, y - f.1);
                let out = d.0 * n.0 + d.1 * n.1;
                (d.0 * u.0 + d.1 * u.1).hypot(z - mid) < r - slack && out > slack && out < h - slack
            }
        }
    }

    fn points(&self) -> Vec<(f64, f64, f64)> {
        let steps = || (0..=12).map(|k| f64::from(k) / 12.0);
        let all = steps().flat_map(|a| steps().flat_map(move |b| steps().map(move |c| (a, b, c))));
        all.map(|(a, b, c)| match self {
            Self::Round(q, r, (low, high)) => {
                let (r, turn) = (r * a, b * std::f64::consts::TAU);
                (
                    q.0 + r * turn.cos(),
                    q.1 + r * turn.sin(),
                    low + (high - low) * c,
                )
            }
            Self::Strip(f, u, n, r, mid, h) => {
                let (r, turn, out) = (r * a, b * std::f64::consts::TAU, h * c);
                let at = |f: f64, u: f64, n: f64| f + u * r * turn.cos() + n * out;
                (at(f.0, u.0, n.0), at(f.1, u.1, n.1), mid + r * turn.sin())
            }
        })
        .collect()
    }

    /// Os dois ocupam um mesmo lugar, além da folga.
    fn meets(&self, other: &Self) -> bool {
        self.points()
            .iter()
            .any(|q| self.has(*q, 2.0) && other.has(*q, 2.0))
            || other
                .points()
                .iter()
                .any(|q| other.has(*q, 2.0) && self.has(*q, 2.0))
    }
}

/// A ponta `de` do muro e a direção dele.
fn axis(w: &centelha_grid::path::Wall) -> ((f64, f64), (f64, f64)) {
    let (a, b) = (w.a(), w.b());
    let d = (f64::from(b.x() - a.x()), f64::from(b.y() - a.y()));
    let len = d.0.hypot(d.1);
    ((f64::from(a.x()), f64::from(a.y())), (d.0 / len, d.1 / len))
}

/// Onde cada peça está vale: o `pos` bate com a parede, ninguém está dentro de muro, chão, teto ou de outra peça.
fn all_is_sound(t: &Mesa) {
    let ids: Vec<u32> = t.board.pieces().iter().map(|p| *p.0).collect();
    for &id in &ids {
        let (Some(b), Some(body)) = (t.board.pieces().get(id), Solid::of(t, id)) else {
            return bad("peça");
        };
        let tops = [300, 300, 150, 150, 300, 200];
        match t.hold(id) {
            None => {}
            Some(Hold::Ceiling { z }) => {
                let (x, y) = (b.pos.x(), b.pos.y());
                let high = if y < 900 || x > 500 {
                    300
                } else if x < 300 {
                    320
                } else {
                    400
                };
                let edge = y == 900 || (y > 900 && (x == 300 || x == 500));
                assert!(z == high || edge, "{id}: teto {z} em {x}, {y}");
                assert!(z >= b.height && x <= 1000, "{id}");
            }
            Some(Hold::Wall {
                wall,
                face,
                along,
                z,
                ..
            }) => {
                assert!((0..=tops[wall]).contains(&z), "{id}: {z} no muro {wall}");
                assert_eq!(foot(&t.m.walls()[wall], face, along, b.radius), Some(b.pos));
            }
        }
        // nenhum ponto do corpo dentro de um muro
        for (k, w) in t.m.walls().iter().enumerate() {
            let (a, u) = axis(w);
            let len = f64::from(w.b().x() - w.a().x()).hypot(f64::from(w.b().y() - w.a().y()));
            let half = f64::from(w.thickness()) / 2.0;
            let inside = |&(x, y, z): &(f64, f64, f64)| {
                let d = (x - a.0, y - a.1);
                let (s, out) = (d.0 * u.0 + d.1 * u.1, d.0 * u.1 - d.1 * u.0);
                s > 2.0
                    && s < len - 2.0
                    && out.abs() < half - 2.0
                    && z < f64::from(tops[k]) - 2.0
                    && z > 2.0
            };
            if t.hold(id).is_some() {
                assert!(!body.points().iter().any(inside), "{id} dentro do muro {k}");
            }
        }
        // quem perde o apoio na porta que se abre também cai onde não há ninguém
        for &other in ids.iter().filter(|o| **o > id) {
            let meets = Solid::of(t, other).is_some_and(|o| body.meets(&o));
            assert!(
                !meets,
                "{id} e {other}: {:?} {:?}",
                t.spot(id),
                t.spot(other)
            );
        }
    }
}

/// Um passeio sorteado: do pé de um muro, por ele, pelo teto, por cima, pela quina ou pelo chão até outro.
fn tour(
    radius: i32,
    start: (usize, bool, i32),
    steps: &[(u8, usize, bool, i32, i32)],
) -> (Point, Vec<Way>) {
    let m = the_map();
    let side = |right: bool| if right { Face::Right } else { Face::Left };
    let lens = [800, 600, 200, 200, 200, 400];
    let at = |w: usize, f: Face, s: i32| {
        foot(&m.walls()[w], f, s, radius).unwrap_or_else(|| bad("fora do muro"))
    };
    let place = |w: usize, s: i32| s * lens[w] / 1000;
    let (mut w, mut f) = (start.0, side(start.1));
    let mut s = place(w, start.2);
    let first = at(w, f, s);
    let mut route = Vec::new();
    for &(kind, to, right, a, z) in steps {
        let there = place(w, a);
        let points = vec![(s, z), (there, z)];
        match route.last_mut() {
            Some(Way::Wall {
                wall,
                face,
                points: p,
            }) if (*wall, *face) == (w, f) => p.extend(points),
            _ => route.push(Way::Wall {
                wall: w,
                face: f,
                points,
            }),
        }
        s = there;
        match kind {
            0 => {
                f = if f == Face::Left {
                    Face::Right
                } else {
                    Face::Left
                };
            }
            1 => {
                let corner = [(1, 0), (0, 800), (3, 0), (2, 200), (4, 0), (5, 0)][w];
                let end = [800, 0, 200, 0, 0, 0][w];
                if let Some(Way::Wall { points, .. }) = route.last_mut() {
                    let back = if end == 0 { radius } else { end - radius };
                    points.push((if f == Face::Right { back } else { end }, z));
                }
                (w, s) = corner;
                if f == Face::Right {
                    s = if s == 0 { radius } else { s - radius };
                }
            }
            _ => {
                let from = at(w, f, s);
                (w, f) = (to, side(right));
                s = place(w, a);
                let line = vec![from, at(w, f, s)];
                route.push(if kind == 2 {
                    Way::Floor(line)
                } else {
                    Way::Ceiling(line)
                });
            }
        }
    }
    (first, route)
}

/// Um muro, também a porta secreta.
fn wall_at() -> impl Strategy<Value = usize> {
    0..6_usize
}

/// Uma sala fechada de 6 m por 4, de paredes ao chão, com a secreta no meio da de cima, e um caixote baixo embaixo dela ou não.
fn crowded(chest: bool) -> Map {
    let chest = if chest {
        r#""objetos": [{"tipo": "caixote", "pontos": [[400, 110], [600, 110], [600, 250], [400, 250]], "altura": 50}], "#
    } else {
        ""
    };
    map_of(&format!(
        r#"{{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 700, "regioes": [
        {{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 700], [0, 700]], "teto": 300}}], {chest}"beiras": [], "muros": [
        {{"de": [300, 100], "ate": [700, 100], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre"}},
        {{"de": [200, 100], "ate": [300, 100], "espessura": 20, "tapa": true}},
        {{"de": [700, 100], "ate": [800, 100], "espessura": 20, "tapa": true}},
        {{"de": [200, 100], "ate": [200, 500], "espessura": 20, "tapa": true}},
        {{"de": [800, 100], "ate": [800, 500], "espessura": 20, "tapa": true}},
        {{"de": [200, 500], "ate": [800, 500], "espessura": 20, "tapa": true}}]}}"#
    ))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 120, ..ProptestConfig::default() })]

    /// Quem cai nunca fica por cima de peça de pé, nem com a sala lotada: sem lugar, fica Caído. E nunca dentro de muro nem de objeto.
    #[test]
    fn who_falls_is_never_on_top_of_who_stands(
        chest in any::<bool>(), s in 100..300_i32, full in any::<bool>(),
        crowd in prop::collection::vec((0..10_u8, 20..51_i32), 24),
    ) {
        let m = crowded(chest);
        let mut t = Mesa::on(m.clone());
        t.put(1, spider(300 + s, 185), Some(200));
        let facing = centelha_grid::Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
        // o lado de baixo da parede
        let face = [Face::Left, Face::Right].into_iter().find(|f| foot(&m.walls()[0], *f, s, 75) == Some(p(300 + s, 185)));
        let face = face.unwrap_or_else(|| bad("face"));
        let hold = Some(Hold::Wall { wall: 0, face, along: s, z: 150, facing });
        t.event(EventKind::Repositioned { piece: 1, to: p(300 + s, 185), hold });
        let in_chest = |at: Point, r: i32| {
            let far = |v: i32, a: i32, b: i32| i64::from((a - v).max(v - b).max(0)).pow(2);
            chest && far(at.x(), 400, 600) + far(at.y(), 110, 250) < i64::from(r).pow(2)
        };
        for (k, &(here, radius)) in crowd.iter().enumerate() {
            let k = i32::try_from(k).unwrap_or(0);
            let at = p(250 + k % 6 * 100, 160 + k / 6 * 95);
            if (full || here > 1) && !in_chest(at, radius) {
                let mut body = piece(at.x(), at.y(), Owner::Master);
                (body.radius, body.height) = (radius, 100);
                let (piece, hp, climbing) = (10 + k.unsigned_abs(), None, None);
                t.event(EventKind::Placed { piece, body, hp, climbing });
            }
        }
        let events = t.act(&Intent::Door { piece: None, wall: 0, action: centelha_grid::door::DoorAction::Reveal });
        prop_assert_eq!(falls(&events).len(), 1);
        t.back_and_forth(events.len());
        let q = *t.board.pieces().get(1).unwrap_or_else(|| bad("peça"));
        prop_assert!(check_path(75, &[q.pos, q.pos], m.walls(), &[], &[]).is_ok() && !in_chest(q.pos, 75), "{:?}", q.pos);
        prop_assert!((200..800).contains(&q.pos.x()) && (100..500).contains(&q.pos.y()), "{:?}", q.pos);
        for (&id, o) in t.board.pieces().iter().filter(|o| *o.0 != 1) {
            let apart = (o.pos.x() - q.pos.x()).pow(2) + (o.pos.y() - q.pos.y()).pow(2);
            prop_assert!(!q.standing || apart >= (75 + o.radius).pow(2), "{id}: {:?} {:?}", o.pos, q.pos);
        }
    }

    /// Com várias peças ao mesmo tempo, na parede, no teto e no chão, todo Tick termina com todas em lugar que vale.
    #[test]
    fn nobody_ends_inside(
        climbers in prop::collection::vec(
            (20..90_i32, 30..180_i32, 0..2_u32, 100..500_i32, (wall_at(), any::<bool>(), 100..900_i32),
             prop::collection::vec((0..4_u8, wall_at(), any::<bool>(), 0..1001_i32, 0..301_i32), 1..4)),
            1..4),
        walkers in prop::collection::vec(((130..870_i32, 130..870_i32), (130..870_i32, 130..870_i32), 0..2_u32), 0..3),
        opens in 0..8_usize,
    ) {
        let mut t = Mesa::on(map_of(&MAP.replace(r#""secreta": false"#, r#""secreta": true"#)));
        let mut orders = Vec::new();
        for (k, (radius, height, side, cm, start, steps)) in climbers.iter().enumerate() {
            let (at, route) = tour(*radius, *start, steps);
            let mut body = spider(at.x(), at.y());
            (body.radius, body.height, body.side) = (*radius, *height, *side);
            let id = k as u32 + 1;
            t.put(id, body, Some(*cm));
            orders.push((id, Order::Climb { route, speed: 300 }));
        }
        for (k, (from, to, side)) in walkers.iter().enumerate() {
            let mut body = piece(from.0, from.1, Owner::Master);
            body.side = *side;
            let id = k as u32 + 10;
            t.put(id, body, None);
            orders.push((id, Order::GoTo { dest: p(to.0, to.1), speed: 250, jump: false }));
        }
        // quem abre a secreta, com o número antes ou depois dos outros
        if opens < 6 {
            let id = if opens % 2 == 0 { 20 } else { 0 };
            t.put(id, piece(940, 740, Owner::Master), None);
        }
        // quem começa um dentro do outro não conta
        let ids: Vec<u32> = t.board.pieces().iter().map(|p| *p.0).collect();
        let apart = ids.iter().all(|a| ids.iter().filter(|b| *b > a).all(|b| {
            match (Solid::of(&t, *a), Solid::of(&t, *b)) {
                (Some(a), Some(b)) => !a.meets(&b),
                _ => false,
            }
        }));
        prop_assume!(apart);
        for (piece, order) in orders {
            let intent = Intent::Order { piece, order };
            prop_assume!(validate(&t.board, &t.m, GM, &intent).is_ok());
            t.act(&intent);
        }
        for k in 0..8 {
            if k == opens && opens < 6 {
                let id = if opens % 2 == 0 { 20 } else { 0 };
                let order = Order::Use { wall: 4, what: DoorUse::Open, path: Vec::new(), speed: 0 };
                t.act(&Intent::Order { piece: id, order });
            }
            t.close();
            all_is_sound(&t);
        }
    }
}

/// O Tick cheio: 1.024 peças num mapa com 1.056 muros e teto, um terço na parede e um terço da parede ao teto, em ziguezague por 250
/// pontos, e um terço no chão, por 12. No chão, o mesmo ziguezague de 250 pontos já custava mais que o resto todo.
#[test]
#[ignore = "medida: rode em release"]
fn the_full_tick() {
    let mut walls = Vec::new();
    for row in 0..32 {
        for k in 0..33 {
            let (x, y) = (k * 240, 50 + row * 100);
            walls.push(format!(
                r#"{{"de": [{x}, {y}], "ate": [{}, {y}], "espessura": 10, "tapa": true}}"#,
                x + 240
            ));
        }
    }
    let text = format!(
        r#"{{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 8000, "altura": 3300, "regioes": [
        {{"tipo": "piso", "pontos": [[0, 0], [8000, 0], [8000, 3300], [0, 3300]], "teto": 300}}], "beiras": [], "muros": [{}]}}"#,
        walls.join(",")
    );
    let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}")));
    let base = Board::new(&m, Mode::Pgr);
    let mut t = Mesa {
        board: base.clone(),
        log: Vec::new(),
        m,
        base,
    };
    let mut rolls = Vec::new();
    for k in 0..1024_i32 {
        let (row, col) = (k / 32, k % 32);
        let at = foot(
            &t.m.walls()[(row * 33 + col) as usize],
            Face::Right,
            100,
            20,
        );
        let at = at.unwrap_or_else(|| bad("pé"));
        let mut body = spider(at.x(), at.y());
        (body.radius, body.height) = (20, 20);
        body.pace = pace(300, 300, 300);
        let id = k as u32 + 1;
        let kind = EventKind::Placed {
            piece: id,
            body,
            hp: None,
            climbing: (k % 3 != 2).then(|| climbing(pace(300, 300, 300))),
        };
        let e = Event {
            v: kind.version(),
            seq: t.board.seq() + 1,
            kind,
        };
        apply(&mut t.board, &t.m, &e).unwrap_or_else(|why| bad(&format!("{why}")));
        rolls.push((id, 12, 0));
    }
    let now = |t: &mut Mesa, i: &Intent| {
        let events = validate(&t.board, &t.m, GM, i).unwrap_or_else(|why| bad(&format!("{why}")));
        for e in &events {
            apply(&mut t.board, &t.m, e).unwrap_or_else(|why| bad(&format!("{why}")));
        }
        events
    };
    now(&mut t, &Intent::Initiative { rolls });
    for k in 0..1024_i32 {
        let (row, col) = (k / 32, k % 32);
        let w = (row * 33 + col) as usize;
        let at = t.board.pieces().get(k as u32 + 1).map(|p| p.pos);
        let at = at.unwrap_or_else(|| bad("peça"));
        let zig = |n: i32| -> Vec<(i32, i32)> {
            let one = |j: i32| (at.x() + 3 * (j % 2), at.y() + j / 8);
            (0..n).map(one).collect()
        };
        let order = match k % 3 {
            0 => Order::Climb {
                route: vec![wall(
                    w,
                    Face::Right,
                    &(0..250)
                        .map(|j| (100 + 3 * (j % 2), 20 + j))
                        .collect::<Vec<_>>(),
                )],
                speed: 900,
            },
            1 => Order::Climb {
                route: vec![wall(w, Face::Right, &[(100, 300)]), ceiling(&zig(240))],
                speed: 900,
            },
            _ => Order::GoAlong {
                path: zig(12).iter().map(|q| p(q.0, q.1)).collect(),
                speed: 900,
                jump: false,
            },
        };
        now(
            &mut t,
            &Intent::Order {
                piece: k as u32 + 1,
                order,
            },
        );
    }
    for _ in 0..3 {
        let clock = std::time::Instant::now();
        let events = validate(&t.board, &t.m, GM, &Intent::CloseTick);
        let asked = clock.elapsed();
        let events = events.unwrap_or_else(|why| bad(&format!("{why}")));
        for e in &events {
            apply(&mut t.board, &t.m, e).unwrap_or_else(|why| bad(&format!("{why}")));
        }
        let size = wire::event_to_json(&events[0]).map_or(0, |s| s.len());
        println!(
            "fechar {} ms, aplicar {} ms, {size} B",
            asked.as_millis(),
            (clock.elapsed() - asked).as_millis()
        );
    }
}

impl Mesa {
    /// Põe a peça no teto da sala, em cima de `at`, com a mão do Mestre.
    fn hang(&mut self, id: u32, at: (i32, i32)) {
        self.event(EventKind::Repositioned {
            piece: id,
            to: p(at.0, at.1),
            hold: Some(Hold::Ceiling { z: 300 }),
        });
    }

    /// Desfaz e refaz o que os `n` últimos eventos fizeram, da mesa, e diz como estava antes.
    fn back_and_forth(&self, n: usize) -> Board {
        let (from, last) = (self.log.len() - n, self.log[self.log.len() - 1].seq);
        let first = self.log[from].seq;
        let (events, before) = undo(&self.base, &self.m, GM, &self.log, first, Some(last))
            .unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(events.len(), n);
        let log = [&self.log[..], &events[..]].concat();
        let (events, now) =
            restore(&self.base, &self.m, GM, &log, first).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(events.len(), n);
        assert_eq!(now.pieces(), self.board.pieces());
        assert_eq!(now.climbers(), self.board.climbers());
        before
    }
}

fn falls(events: &[Event]) -> Vec<Fall> {
    let list = events.iter().find_map(|e| match &e.kind {
        EventKind::Fell { falls } => Some(falls.clone()),
        _ => None,
    });
    list.unwrap_or_default()
}

/// Derrubada, a aranha cai do teto de 3 m: 2,67 m, da parte mais baixa do corpo. O Mestre que a arrasta ao chão não a derruba.
#[test]
fn it_falls_from_the_lowest_part_of_the_body() {
    let mut t = Mesa::new();
    t.put(3, spider(600, 700), Some(200));
    t.hang(3, (600, 700));
    let events = t.act(&Intent::Down { piece: 3 });
    let fall = Fall {
        piece: 3,
        height: 267,
        to: None,
        down: false,
    };
    assert_eq!(falls(&events), [fall]);
    assert_eq!((events.len(), t.at(3), t.spot(3)), (2, (600, 700), None));
    let before = t.back_and_forth(2);
    let held = |b: &Board| b.climbers().get(3).and_then(|c| c.hold);
    assert_eq!(held(&before), Some(Hold::Ceiling { z: 300 }));
    assert!(before.pieces().get(3).is_some_and(|q| q.standing));
    // só a queda, sem dizer até onde: sai também o que a causou
    let last = t.board.seq();
    let (gone, _) = undo(&t.base, &t.m, GM, &t.log, last, None).unwrap_or_else(|_| bad("desfaz"));
    assert_eq!(gone.len(), 2);

    // na parede, com o centro da base a 2 m: o corpo desce o raio dela
    let mut t = Mesa::new();
    t.put(3, spider(600, 185), Some(200));
    let z = 200;
    let hold = Some(Hold::Wall {
        wall: 0,
        face: Face::Right,
        along: 500,
        z,
        facing: centelha_grid::Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
    });
    let (piece, to) = (3, p(600, 185));
    t.event(EventKind::Repositioned { piece, to, hold });
    let mut dragged = t.board.clone();
    let drag = Intent::Reposition {
        piece: 3,
        to: p(600, 700),
    };
    let events = validate(&dragged, &t.m, GM, &drag).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((events.len(), falls(&events)), (1, vec![]));
    assert_eq!(apply(&mut dragged, &t.m, &events[0]), Ok(()));
    assert_eq!(held(&dragged), None);
    let events = t.act(&Intent::Down { piece: 3 });
    assert_eq!(falls(&events)[0].height, z - 75);
}

/// Quem cai em cima de alguém de pé vai para o lugar livre ao lado, sem machucar quem está embaixo, e a volta dela sobe de novo.
#[test]
fn it_falls_beside_who_stands_below() {
    let mut t = Mesa::new();
    t.put(1, piece(600, 700, Owner::Player(7)), None);
    t.put(3, spider(600, 700), Some(200));
    t.hang(3, (600, 700));
    let high = t.board.climbers().get(3).copied();
    let life = centelha_grid::wounds::Wounds::new(5, 0, 0, 0).ok();
    t.act(&Intent::AdjustHp { piece: 3, hp: life });
    let harm = centelha_grid::wounds::Harm::Lethal;
    let hurt = Intent::Hp {
        piece: 3,
        gesture: centelha_grid::board::HpGesture::Hurt(harm, 9),
    };
    let events = t.act(&hurt);
    let list = falls(&events);
    assert_eq!((events.len(), list.len(), list[0].height), (2, 1, 267));
    let at = t.at(3);
    assert_eq!(list[0].to, Some(p(at.0, at.1)));
    let (dx, dy) = (at.0 - 600, at.1 - 700);
    let gap = dx * dx + dy * dy;
    assert!((100 * 100..=130 * 130).contains(&gap), "{at:?}");
    t.back_and_forth(2);

    // a volta de uma peça só: uma mudança, e quem está embaixo não a barra
    for up in [true, false] {
        let turn = if up { undo_piece } else { redo_piece };
        let done = turn(&t.base, &t.m, GM, &t.log, 3);
        let (events, board) = done.unwrap_or_else(|e| bad(&format!("{e}")));
        t.keep(&events);
        assert_eq!(t.board, board);
        assert_eq!(t.at(3), if up { (600, 700) } else { at });
        assert_eq!(t.board.climbers().get(3).copied() == high, up);
    }
}

/// Embaixo do teto há um muro de 1,5 m, ou um caixote: ela cai ao lado.
#[test]
fn it_does_not_land_inside_things() {
    let mut t = Mesa::new();
    t.put(3, spider(400, 400), Some(200));
    t.hang(3, (400, 400));
    let to = falls(&t.act(&Intent::Down { piece: 3 }))[0].to;
    let to = to.unwrap_or_else(|| bad("dentro do muro"));
    assert!((to.y() - 400).abs() >= 85 || to.x() < 225, "{to:?}");

    let text = MAP.replace(
        r#""beiras""#,
        r#""objetos": [{"tipo": "caixote", "pontos": [[600, 600], [850, 600], [850, 850], [600, 850]], "altura": 100}], "beiras""#,
    );
    let mut t = Mesa::on(map_of(&text));
    t.put(3, spider(725, 725), Some(200));
    t.hang(3, (725, 725));
    let fall = falls(&t.act(&Intent::Down { piece: 3 }))[0];
    let to = fall.to.unwrap_or_else(|| bad("dentro do caixote"));
    let out = |v: i32| v <= 525 || v >= 925;
    assert!(out(to.x()) || out(to.y()), "{to:?}");
}

/// O caixote em que ela cai está encostado num muro de topo 300, numa janela ou numa porta fechada: ela para do lado em que estava, mesmo
/// com o outro mais perto. O muro baixo ela passa.
#[test]
fn it_does_not_land_behind_the_wall() {
    let shut = r#""estado": "fechada", "secreta": false, "quem_abre": "todos""#;
    let secret = r#""estado": "fechada", "secreta": true, "quem_abre": "mestre""#;
    let mut wrong = Vec::new();
    for (what, passes) in [
        (r#""tapa": true, "topo": 300"#.to_owned(), false),
        (r#""tapa": true, "base": 0, "topo": 268"#.to_owned(), false),
        (r#""tapa": true"#.to_owned(), false),
        (format!(r#""tipo": "janela", {shut}"#), false),
        (format!(r#""tipo": "porta", {shut}"#), false),
        (format!(r#""tipo": "porta", {secret}"#), false),
        (r#""tapa": false, "topo": 150"#.to_owned(), true),
    ] {
        let text = format!(
            r#"{{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1600, "altura": 1200, "regioes": [
            {{"tipo": "piso", "pontos": [[0, 0], [1600, 0], [1600, 1200], [0, 1200]], "teto": 300}}],
            "objetos": [{{"tipo": "caixote", "pontos": [[600, 300], [850, 300], [850, 900], [600, 900]], "altura": 100}}], "beiras": [], "muros": [
            {{"de": [590, 0], "ate": [590, 1200], "espessura": 20, {what}}}]}}"#
        );
        let mut t = Mesa::on(map_of(&text));
        t.put(3, spider(680, 600), Some(200));
        t.hang(3, (680, 600));
        let fall = falls(&t.act(&Intent::Down { piece: 3 }))[0];
        let to = fall.to.unwrap_or_else(|| bad("dentro do caixote"));
        if (to.x() < 590) != passes {
            wrong.push(format!("{what}: {to:?}"));
        }
        assert!(to.x() <= 505 || to.x() >= 925, "{what}: {to:?}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Quem está no teto, acima da cabeça, não barra quem se levanta nem quem o Mestre põe embaixo; quem desce até lá, sim.
#[test]
fn who_is_above_the_head_does_not_bar() {
    for (long, bars) in [(33, false), (190, true)] {
        let mut t = Mesa::new();
        let mut above = spider(600, 700);
        above.height = long;
        t.put(3, above, Some(200));
        t.hang(3, (600, 700));
        t.put(1, piece(700, 1000, Owner::Player(7)), None);
        let drag = Intent::Reposition {
            piece: 1,
            to: p(600, 700),
        };
        let got = validate(&t.board, &t.m, GM, &drag);
        assert_eq!(got.is_err(), bars, "{got:?}");
    }
}

/// O jogador vê onde ela parou, e nem a altura nem a queda vão no lote.
#[test]
fn the_players_only_see_where_it_landed() {
    let mut t = Mesa::new();
    t.put(1, piece(600, 900, Owner::Player(7)), None);
    t.put(3, spider(600, 700), Some(200));
    t.hang(3, (600, 700));
    let view = project(&t.board, &t.m, Audience::Players, None);
    assert!(view.pieces.iter().any(|q| q.piece == 3));
    let events = t.act(&Intent::Down { piece: 3 });
    let (lot, _) = filter(Some(&view), &t.board, &t.m, Audience::Players, &events);
    let text = lot.map(|b| wire::batch_to_json(&b).unwrap_or_default());
    let text = text.unwrap_or_else(|| bad("sem lote"));
    for word in ["despencou", "quedas", "267"] {
        assert!(!text.contains(word), "{text}");
    }
}

/// Golpear a porta de cima: o alcance conta também na altura.
#[test]
fn it_strikes_from_the_ceiling() {
    let blow = |t: &Mesa, reach: i32| {
        let mut b = t.board.clone();
        let mut body = *b.pieces().get(3).unwrap_or_else(|| bad("peça"));
        body.reach = reach;
        let take = |b: &mut Board, kind: EventKind| {
            let (v, seq) = (kind.version(), b.seq() + 1);
            apply(b, &t.m, &Event { v, seq, kind })
        };
        assert_eq!(take(&mut b, EventKind::Removed { piece: 3 }), Ok(()));
        let climbing = Some(climbing(pace(200, 0, 0)));
        let put = EventKind::Placed {
            piece: 3,
            body,
            hp: None,
            climbing,
        };
        assert_eq!(take(&mut b, put), Ok(()));
        let hold = Some(Hold::Ceiling { z: 300 });
        let (piece, to) = (3, body.pos);
        let up = EventKind::Repositioned { piece, to, hold };
        assert_eq!(take(&mut b, up), Ok(()));
        let strike = Intent::StrikeDoor {
            piece: 3,
            wall: 4,
            blow: centelha_grid::board::DoorBlow {
                weapon: centelha_grid::door::Weapon::Other,
                damage: 5,
                bonus: 0,
            },
            price: None,
        };
        validate(&b, &t.m, GM, &strike).is_ok()
    };
    let mut t = Mesa::new();
    t.put_as(3, spider(700, 800), None);
    // 115 cm da borda da base à face da porta, e 67 do vão, de 2 m, à barriga dela
    assert!(blow(&t, 134));
    assert!(!blow(&t, 133));
}

/// O `despencou` é estrito no JSON, e só se aplica a quem escala e já está no chão.
#[test]
fn the_fall_is_strict() {
    let read = |falls: &str| {
        let text = format!(r#"{{"v":2,"seq":4,"tipo":"despencou","quedas":{falls}}}"#);
        wire::event_from_json(&text)
    };
    assert!(
        read(r#"[{"peca":3,"altura":0},{"peca":4,"altura":9,"lugar":[1,2],"caida":true}]"#).is_ok()
    );
    for wrong in [
        "[]",
        "{}",
        r#"[{"peca":3}]"#,
        r#"[{"peca":3,"altura":-1}]"#,
        r#"[{"peca":3,"altura":70000}]"#,
        r#"[{"peca":3,"altura":9,"lugar":null}]"#,
        r#"[{"peca":3,"altura":9,"caida":false}]"#,
        r#"[{"peca":3,"altura":9,"muro":1}]"#,
        r#"[{"peca":3,"altura":9},{"peca":3,"altura":9}]"#,
        r#"[{"peca":4,"altura":9},{"peca":3,"altura":9}]"#,
    ] {
        assert!(read(wrong).is_err(), "{wrong}");
    }
    let mut t = Mesa::new();
    t.put(1, piece(300, 700, Owner::Master), None);
    t.put(3, spider(600, 700), Some(200));
    let fits = |t: &Mesa, piece: u32, to: Option<Point>, down: bool| {
        let falls = vec![Fall {
            piece,
            height: 9,
            to,
            down,
        }];
        let (kind, seq) = (EventKind::Fell { falls }, t.board.seq() + 1);
        let e = Event { v: 2, seq, kind };
        apply(&mut t.board.clone(), &t.m, &e).is_ok()
    };
    let takes = |t: &Mesa, piece, to| fits(t, piece, to, false);
    assert!(fits(&t, 3, None, true) && fits(&t, 3, Some(p(650, 700)), true));
    assert!(takes(&t, 3, None) && takes(&t, 3, Some(p(650, 700))));
    assert!(!takes(&t, 3, Some(p(600, 700))));
    assert!(!takes(&t, 1, None) && !takes(&t, 9, None));
    t.hang(3, (600, 700));
    assert!(!takes(&t, 3, None));
    // só a que está de pé fica Caída
    t.act(&Intent::Down { piece: 3 });
    assert!(takes(&t, 3, None) && !fits(&t, 3, None, true));
}

/// Muitos perdem o apoio juntos: a secreta de 78 m em que estão `n` peças, dos dois lados e uma por cima da outra, se revela. Embaixo, `crowd` peças
/// no chão, e um caixote de `chest` cm de largura ao longo da parede, de cada lado. Com `shut`, o corredor não tem mais nada, e quem
/// cai fica onde estava. Dá quantas ficam
/// Caídas e o tempo, em ms.
fn many_falls((chest, shut): (i32, bool), (n, crowd): (i32, i32)) -> (usize, u128) {
    let mut walls = vec![
        r#"{"de": [100, 600], "ate": [7900, 600], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre"}"#.to_owned(),
    ];
    if shut {
        for (a, b) in [
            ((90, 400), (7910, 400)),
            ((90, 800), (7910, 800)),
            ((90, 400), (90, 800)),
            ((7910, 400), (7910, 800)),
        ] {
            walls.push(format!(
                r#"{{"de": [{}, {}], "ate": [{}, {}], "espessura": 20, "tapa": true}}"#,
                a.0, a.1, b.0, b.1
            ));
        }
    }
    let mut boxes = Vec::new();
    for k in 0..if chest > 0 { 39 } else { 0 } {
        for (y, z) in [(610, 610 + chest - 10), (590 - chest + 10, 590)] {
            let (a, b) = (100 + k * 200, 300 + k * 200);
            boxes.push(format!(
                r#"{{"tipo": "caixote", "pontos": [[{a}, {y}], [{b}, {y}], [{b}, {z}], [{a}, {z}]], "altura": 5}}"#
            ));
        }
    }
    let text = format!(
        r#"{{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 8000, "altura": 1200, "regioes": [
        {{"tipo": "piso", "pontos": [[0, 0], [8000, 0], [8000, 1200], [0, 1200]], "teto": 300}}], "objetos": [{}], "beiras": [], "muros": [{}]}}"#,
        boxes.join(","),
        walls.join(",")
    );
    let m = map_of(&text);
    let mut b = Board::new(&m, Mode::Pgr);
    let put = |b: &mut Board, kind: EventKind| {
        let e = Event {
            v: kind.version(),
            seq: b.seq() + 1,
            kind,
        };
        apply(b, &m, &e).unwrap_or_else(|why| bad(&format!("{why} {e:?}")));
    };
    for k in 0..n {
        let (face, s, z) = (
            [Face::Left, Face::Right][k as usize % 2],
            50 + k / 2 % 192 * 40,
            40 + k / 384 * 45,
        );
        let at = foot(&m.walls()[0], face, s, 20).unwrap_or_else(|| bad("pé"));
        let mut body = spider(at.x(), at.y());
        (body.radius, body.height) = (20, 20);
        let piece = k as u32 + 1;
        put(
            &mut b,
            EventKind::Placed {
                piece,
                body,
                hp: None,
                climbing: Some(climbing(pace(200, 0, 0))),
            },
        );
        let facing = centelha_grid::Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
        let hold = Some(Hold::Wall {
            wall: 0,
            face,
            along: s,
            z,
            facing,
        });
        put(
            &mut b,
            EventKind::Repositioned {
                piece,
                to: at,
                hold,
            },
        );
    }
    for k in 0..crowd {
        let (x, y) = (
            60 + k % 190 * 41,
            [655, 545, 700, 500, 741][k as usize / 190],
        );
        let mut body = piece(x, y, Owner::Master);
        (body.radius, body.height) = (20, 170);
        put(
            &mut b,
            EventKind::Placed {
                piece: 2000 + k as u32,
                body,
                hp: None,
                climbing: None,
            },
        );
    }
    let it = Intent::Door {
        piece: None,
        wall: 0,
        action: centelha_grid::door::DoorAction::Reveal,
    };
    let now = std::time::Instant::now();
    let events = validate(&b, &m, GM, &it).unwrap_or_else(|e| bad(&format!("{e}")));
    let took = now.elapsed().as_millis();
    let falls = falls(&events);
    let down = falls.iter().filter(|f| f.down).count();
    assert_eq!(falls.len(), n as usize);
    for e in &events {
        apply(&mut b, &m, e).unwrap_or_else(|why| bad(&format!("{why} {e:?}")));
    }
    // ninguém para dentro de muro nem de objeto, e quem ficou de pé está sozinho no lugar
    let all: Vec<(Point, bool)> = b
        .pieces()
        .iter()
        .map(|(_, p)| (p.pos, p.standing))
        .collect();
    for f in &falls {
        let q = *b.pieces().get(f.piece).unwrap_or_else(|| bad("peça"));
        assert!(
            check_path(20, &[q.pos, q.pos], m.walls(), &[], &[]).is_ok(),
            "{:?}",
            q.pos
        );
        // a distância ao caixote do lado dela
        let (x, y) = (q.pos.x(), (q.pos.y() - 600).abs());
        let off = (100 - x).max(x - 7900).max(0).pow(2) + (10 - y).max(y - chest).max(0).pow(2);
        assert!(chest == 0 || shut || off >= 400, "{:?}", q.pos);
        let near = |o: &&(Point, bool)| {
            o.1 && i64::from(o.0.x() - q.pos.x()).pow(2) + i64::from(o.0.y() - q.pos.y()).pow(2)
                < 1600
        };
        assert!(
            !q.standing || all.iter().filter(near).count() == 1,
            "{:?}",
            q.pos
        );
    }
    (down, took)
}

#[test]
#[ignore = "medida: rode em release"]
fn the_many_falls() {
    for (what, chest, shut) in [
        ("livre", 0, false),
        ("caixote", 120, false),
        ("sem lugar", 190, true),
    ] {
        for (n, crowd) in [(200, 0), (200, 824), (1024, 0)] {
            let (down, took) = many_falls((chest, shut), (n, crowd));
            println!("{what}, {n} caem, {crowd} no chão: {took} ms, {down} ficam Caídas");
        }
    }
}

/// Com tanta gente que a procura passa a olhar só os lugares mais perto, quem cai segue sem parar dentro de nada.
#[test]
fn who_falls_late_is_never_inside() {
    many_falls((120, false), (200, 824));
}
