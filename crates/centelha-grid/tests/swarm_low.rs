//! O enxame sobe degraus e muros baixos, como terreno difícil: até [`LOW_CM`], só ele, com a mesma conta no Tick, na rota e
//! na prévia, e sem nunca parar em cima do muro.

use std::collections::BTreeMap;

use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, project, seen_now};
use centelha_grid::board::{
    Board, Bump, EventKind, Intent, Owner, Piece, Refusal, Role, apply, validate,
};
use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
use centelha_grid::door::DoorAction;
use centelha_grid::ground::{Ground, GroundLevel, Slope, Steps, Support};
use centelha_grid::low::LOW_CM;
use centelha_grid::map::Map;
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, resolve_tick, resolve_tick_full};
use centelha_grid::timing::Timing;
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// Um muro de espessura 10; `top` é o topo, ou nenhum.
fn wall(a: (i32, i32), b: (i32, i32), top: Option<i32>) -> Wall {
    let w = Wall::new(p(a.0, a.1), p(b.0, b.1), 10).unwrap_or_else(|_| bad("muro"));
    top.map_or(w, |t| {
        w.with_heights(-500, t).unwrap_or_else(|_| bad("altura"))
    })
}

fn swarm(x: i32, y: i32) -> Body {
    Body {
        pos: p(x, y),
        radius: 23,
        side: 0,
        standing: true,
        overhead_lift: 0,
        reach: 0,
        height: 3,
        support: Support::Quadruped,
        swarm: Some(1),
    }
}

/// O chão a 0, com uma plataforma de altura `z` de x = 200 em diante.
fn deck(z: i32) -> Ground {
    let square = vec![p(200, -1000), p(2000, -1000), p(2000, 2000), p(200, 2000)];
    Ground::new(vec![GroundLevel::new(square, Slope::Flat(z))])
}

/// Onde a peça termina, indo em reta até `(x, y)`.
fn end(
    b: Body,
    (x, y): (i32, i32),
    speed: i32,
    walls: &[Wall],
    ground: Option<&Ground>,
) -> (i32, i32) {
    let field = Field {
        walls,
        difficult: &[],
        ground,
    };
    let order = Order::GoTo {
        dest: p(x, y),
        speed,
        jump: false,
    };
    let out = resolve_tick(
        &BTreeMap::from([(1, b)]),
        &BTreeMap::from([(1, order)]),
        field,
    );
    out.get(&1).map_or_else(|| bad("sumiu"), |q| (q.x(), q.y()))
}

/// O muro com topo até o limite não barra o enxame, e um centímetro acima barra; o sem topo barra sempre, e a peça comum, de
/// qualquer tamanho, também. O passo paga 2 por centímetro subido, na entrada, e nada na descida; quem não tem o passo
/// inteiro até o outro lado para antes do muro, e não em cima.
#[test]
fn the_low_wall() {
    let at = |top| [wall((200, -300), (200, 300), top)];
    let go = |top, speed| end(swarm(0, 0), (400, 0), speed, &at(top), None);
    assert_eq!(go(Some(LOW_CM), 2_000), (400, 0));
    assert_eq!(go(Some(LOW_CM + 1), 2_000), (194, 0));
    assert_eq!(go(None, 2_000), (194, 0));
    // o de topo 40 custa 80 a mais; do lado de lá, de 206 em diante
    assert_eq!(go(Some(40), 480), (400, 0));
    assert_eq!(go(Some(40), 479), (399, 0));
    assert_eq!(go(Some(40), 286), (206, 0));
    assert_eq!(go(Some(40), 285), (194, 0));
    // o topo no chão ou abaixo dele não custa nada
    for top in [0, -30] {
        assert_eq!(go(Some(top), 400), (400, 0));
    }
    // o destino em cima do muro
    assert_eq!(
        end(swarm(0, 0), (200, 0), 900, &at(Some(40)), None),
        (194, 0)
    );
    for radius in [1, 23] {
        let common = Body {
            swarm: None,
            radius,
            ..swarm(0, 0)
        };
        assert_eq!(
            end(common, (400, 0), 2_000, &at(Some(1)), None),
            (195 - radius, 0)
        );
    }
}

/// O degrau: até o limite para cima e para baixo, seja qual for a altura do corpo, a 2 por centímetro subido mesmo no
/// quadrúpede. A peça comum da mesma altura não sobe.
#[test]
fn the_low_step() {
    let up = |z, speed| end(swarm(0, 0), (400, 0), speed, &[], Some(&deck(z)));
    assert_eq!(up(LOW_CM, 2_000), (400, 0));
    assert_eq!(up(LOW_CM + 1, 2_000), (199, 0));
    assert_eq!(up(30, 460), (400, 0));
    assert_eq!(up(30, 459), (399, 0));
    let down = |z, speed| end(swarm(400, 0), (0, 0), speed, &[], Some(&deck(z)));
    assert_eq!(down(LOW_CM, 400), (0, 0));
    assert_eq!(down(LOW_CM + 1, 400), (200, 0));
    let common = Body {
        swarm: None,
        ..swarm(0, 0)
    };
    assert_eq!(end(common, (400, 0), 900, &[], Some(&deck(30))), (199, 0));
}

/// O muro na beira de uma plataforma conta dos dois lados: o topo a até 1 m do chão mais baixo deles. A subida é uma só, do
/// chão ao topo, sem cobrar duas vezes o degrau.
#[test]
fn the_wall_on_the_edge_of_a_deck() {
    let ground = deck(50);
    let at = |top| [wall((200, -300), (200, 300), Some(top))];
    let east = |top, speed| end(swarm(0, 0), (400, 0), speed, &at(top), Some(&ground));
    let west = |top, speed| end(swarm(400, 0), (0, 0), speed, &at(top), Some(&ground));
    assert_eq!(east(100, 600), (400, 0));
    assert_eq!(east(100, 599), (399, 0));
    assert_eq!(west(100, 500), (0, 0));
    assert_eq!(west(100, 499), (1, 0));
    // a 101 do chão de baixo, embora a 51 do de cima
    assert_eq!(east(101, 2_000), (194, 0));
    assert_eq!(west(101, 2_000), (206, 0));
}

/// A parede em pedaços é uma só: passar pela emenda paga uma subida, a do pedaço mais alto; e se um deles barra, a emenda
/// barra. Dois muros afastados pagam cada um a sua.
#[test]
fn the_wall_in_pieces() {
    let split = |top| {
        [
            wall((200, -300), (200, 0), Some(40)),
            wall((200, 0), (200, 300), top),
        ]
    };
    let go = |walls: &[Wall], speed| end(swarm(0, 0), (400, 0), speed, walls, None).0;
    assert_eq!(
        (go(&split(Some(40)), 480), go(&split(Some(40)), 479)),
        (400, 399)
    );
    assert_eq!(
        (go(&split(Some(60)), 520), go(&split(Some(60)), 519)),
        (400, 399)
    );
    assert_eq!(go(&split(Some(101)), 2_000), 194);
    assert_eq!(go(&split(None), 2_000), 194);
    let two = [
        wall((200, -300), (200, 300), Some(40)),
        wall((300, -300), (300, 300), Some(10)),
    ];
    assert_eq!((go(&two, 500), go(&two, 499)), (400, 399));
    // dois encostados, e o destino já fora do primeiro, mas em cima do segundo
    let pair = [200, 208].map(|x| wall((x, -300), (x, 300), Some(40)));
    assert_eq!(end(swarm(0, 0), (211, 0), 900, &pair, None).0, 194);
    // três encostados, o terceiro só no segundo
    let three = [200, 208, 216].map(|x| wall((x, -300), (x, 300), Some(40)));
    assert_eq!((go(&three, 480), go(&three, 479)), (400, 399));
}

/// Quem vai de encontro passa por cima do muro e entra no espaço do alvo; pelas dobras do caminho, também; e o alvo que anda
/// e é alcançado sobre o muro não deixa a porção em cima dele.
#[test]
fn the_approach_over_the_wall() {
    let walls = [wall((200, -300), (200, 300), Some(40))];
    let field = Field {
        walls: &walls,
        ..Field::default()
    };
    let target = |x| Body {
        radius: 25,
        side: 1,
        swarm: None,
        ..swarm(x, 0)
    };
    let approach = Order::Approach {
        target: 2,
        speed: 900,
        jump: false,
    };
    let bodies = BTreeMap::from([(1, swarm(0, 0)), (2, target(260))]);
    let out = resolve_tick(&bodies, &BTreeMap::from([(1, approach.clone())]), field);
    assert_eq!(out.get(&1), Some(&p(258, 0)));
    let along = Order::GoAlong {
        path: vec![p(100, 100), p(300, 100), p(300, 0)],
        speed: 900,
        jump: false,
    };
    let out = resolve_tick(&bodies, &BTreeMap::from([(1, along)]), field);
    assert_eq!(out.get(&1), Some(&p(300, 0)));
    // o muro pago num trecho conta no passo que sobra para o seguinte
    let turn = |speed| {
        let path = vec![p(300, 0), p(300, 200)];
        let order = Order::GoAlong {
            path,
            speed,
            jump: false,
        };
        let one = BTreeMap::from([(1, swarm(0, 0))]);
        resolve_tick(&one, &BTreeMap::from([(1, order)]), field)
    };
    assert_eq!(turn(580).get(&1), Some(&p(300, 200)));
    assert_eq!(turn(579).get(&1), Some(&p(300, 199)));
    // outra porção cruza o muro no sentido contrário: as duas se encontram em cima dele
    let other = swarm(400, 0);
    let back = Order::Approach {
        target: 1,
        speed: 900,
        jump: false,
    };
    let bodies = BTreeMap::from([(1, swarm(0, 0)), (2, other)]);
    let orders = BTreeMap::from([(1, approach), (2, back)]);
    let out = resolve_tick_full(&bodies, &orders, field).positions;
    assert_eq!(
        (out.get(&1), out.get(&2)),
        (Some(&p(194, 0)), Some(&p(206, 0)))
    );
}

fn piece(x: i32, y: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, y),
        radius: 23,
        facing: Dir::new(1, 0).unwrap_or_else(|_| bad("direção")),
        standing: true,
        side: u32::from(owner == Owner::Master),
        overhead_lift: 10,
        reach: 100,
        height: 3,
        support: Support::Quadruped,
        owner,
        pace: Pace {
            movement_cm: 2_000,
            dash_cm: 2_000,
            run_cm: 2_000,
        },
        key: None,
        swarm: Some(1),
    }
}

fn map_with(regions: &str, walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}{regions}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

fn must(b: &mut Board, m: &Map, intent: &Intent) {
    let events = validate(b, m, Role::Master, intent)
        .unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
}

fn table(m: &Map, body: Piece) -> Board {
    let mut b = Board::new(m, Mode::Pgr);
    must(&mut b, m, &Intent::Place { piece: 1, body });
    b
}

type Answer = Result<Vec<EventKind>, Refusal>;

/// Fecha o Tick: onde a peça 1 termina, e os avisos depois do fechamento.
fn close(b: &mut Board, m: &Map) -> (Point, Vec<EventKind>) {
    let events = validate(b, m, Role::Master, &Intent::CloseTick)
        .unwrap_or_else(|why| bad(&format!("{why}")));
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
    let pos = b.pieces().get(1).map_or_else(|| bad("sumiu"), |q| q.pos);
    (pos, events.into_iter().skip(1).map(|e| e.kind).collect())
}

/// A resposta do servidor e a da prévia à rota da peça 1 do jogador, conferidas iguais.
fn walk(b: &Board, m: &Map, route: &[Point]) -> Answer {
    let intent = Intent::Move {
        piece: 1,
        route: route.to_vec(),
        expect: route[0],
    };
    let there =
        validate(b, m, Role::Player(7), &intent).map(|v| v.into_iter().map(|e| e.kind).collect());
    let (players, _) = b.doors().players_map(m);
    let view = project(b, m, Audience::Players, None);
    let here = preview(&view, &players, Role::Player(7), &intent);
    assert_eq!(here, there, "{route:?}");
    there
}

/// O custo da rota aceita, em milésimos de centímetro.
fn cost(answer: &Answer) -> Option<u64> {
    match answer.as_deref() {
        Ok([EventKind::Moved { cost, .. }]) => Some(*cost),
        _ => None,
    }
}

/// O muro em x = 500, com `more` nos campos dele.
fn line(more: &str) -> String {
    format!(r#"{{"de": [500, 0], "ate": [500, 1000], "espessura": 10, {more}}}"#)
}

/// A rota do jogador paga o muro baixo como o Tick, e recusa a que termina em cima dele. A janela e a porta fechada barram,
/// mesmo baixas, e a porta aberta não custa nada.
#[test]
fn the_route_over_the_wall() {
    let (from, to) = (p(300, 500), p(700, 500));
    let ask = |walls: &str, route: &[Point]| {
        let m = map_with("", walls);
        walk(&table(&m, piece(300, 500, Owner::Player(7))), &m, route)
    };
    let low = line(r#""tapa": false, "topo": 40"#);
    assert_eq!(cost(&ask(&low, &[from, to])), Some(480_000));
    let blocked = Err(Refusal::Blocked { segment: 0 });
    assert_eq!(ask(&low, &[from, p(500, 500)]), blocked);
    assert_eq!(ask(&low, &[from, p(505, 500), to]), blocked);
    assert_eq!(
        ask(&line(r#""tapa": false, "topo": 101"#), &[from, to]),
        blocked
    );
    assert_eq!(ask(&line(r#""tapa": true"#), &[from, to]), blocked);
    let window = line(
        r#""tipo": "janela", "estado": "fechada", "secreta": false, "quem_abre": "todos", "topo": 40"#,
    );
    assert_eq!(ask(&window, &[from, to]), blocked);
    let door = |state: &str| {
        line(&format!(
            r#""tipo": "porta", "estado": "{state}", "secreta": false, "quem_abre": "todos", "topo": 40"#
        ))
    };
    assert_eq!(ask(&door("fechada"), &[from, to]), blocked);
    assert_eq!(cost(&ask(&door("aberta"), &[from, to])), Some(400_000));
}

/// A porta que o grupo não vê, logo atrás do muro baixo, corta a rota com a porção ainda em cima dele: ela volta para antes
/// do muro, com o `esbarrou` na porta. O Tick a deixa no mesmo lugar.
#[test]
fn the_unseen_door_behind_the_wall() {
    let door = r#"{"de": [508, 0], "ate": [508, 1000], "espessura": 4, "tipo": "porta",
        "estado": "fechada", "secreta": false, "quem_abre": "todos"}"#;
    // e um muro antes, por cima do qual a porção já passou: a volta não chega a ele
    let first =
        r#"{"de": [400, 0], "ate": [400, 1000], "espessura": 10, "tapa": false, "topo": 10}"#;
    let low = line(r#""tapa": true, "topo": 40"#);
    let m = map_with("", &format!("{low}, {door}, {first}"));
    let mut b = table(&m, piece(300, 500, Owner::Player(7)));
    let route = [p(300, 500), p(700, 500)];
    let stop = p(494, 500);
    let moved = EventKind::Moved {
        piece: 1,
        path: vec![route[0], stop],
        cost: 214_000,
        hold: None,
    };
    let bump = EventKind::Bumped {
        piece: 1,
        into: Bump::Wall(1),
        pos: stop,
    };
    assert_eq!(walk(&b, &m, &route), Ok(vec![moved, bump.clone()]));
    let rolls = vec![(1, 12, 3)];
    must(&mut b, &m, &Intent::Initiative { rolls });
    let order = Order::GoTo {
        dest: route[1],
        speed: 900,
        jump: false,
    };
    let order = Intent::Order { piece: 1, order };
    must(&mut b, &m, &order);
    assert_eq!(close(&mut b, &m), (stop, vec![bump.clone()]));
    // a mesma ordem outra vez, já parada ali: avisa a cada Tick
    must(&mut b, &m, &order);
    assert_eq!(close(&mut b, &m), (stop, vec![bump.clone()]));
    // a que o Mestre pôs ali, sem ter andado nunca: o primeiro contato avisa
    let mut b = table(&m, piece(stop.x(), stop.y(), Owner::Player(7)));
    let rolls = vec![(1, 12, 3)];
    must(&mut b, &m, &Intent::Initiative { rolls });
    must(&mut b, &m, &order);
    assert_eq!(close(&mut b, &m), (stop, vec![bump]));
    // o passo que não dá para o outro lado do muro: com a porta aberta, a porção pararia no mesmo lugar
    let slow = |speed| {
        let mut b = table(&m, piece(300, 500, Owner::Player(7)));
        let rolls = vec![(1, 12, 3)];
        must(&mut b, &m, &Intent::Initiative { rolls });
        let order = Order::GoTo {
            dest: route[1],
            speed,
            jump: false,
        };
        must(&mut b, &m, &Intent::Order { piece: 1, order });
        close(&mut b, &m)
    };
    // o do meio custa 20, o de 40 custa 80, e o lado de lá começa em 506
    assert_eq!(slow(305), (stop, vec![]));
    assert_eq!(slow(306).1.len(), 1);
}

/// A porção com a base já sobre a linha de uma porta fechada que o grupo não vê, e o indivíduo ainda longe dela: quem
/// encosta é o indivíduo. A rota é cortada nele, sem recusa, e o Tick avisa do contato.
#[test]
fn the_base_over_the_line_of_the_unseen_door() {
    let door =
        line(r#""tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos""#);
    // tapa o meio da porta, por onde ela se vê
    let screen = r#"{"de": [300, 150], "ate": [490, 150], "espessura": 4, "tapa": true}"#;
    let m = map_with("", &format!("{door}, {screen}"));
    // a rota para a 2 cm da porta, e o Tick, no destino, encostado nela
    let (from, cut, stop) = (p(475, 100), p(492, 100), p(494, 100));
    let mut b = table(&m, piece(from.x(), from.y(), Owner::Player(7)));
    let bump = |pos| EventKind::Bumped {
        piece: 1,
        into: Bump::Wall(0),
        pos,
    };
    let moved = EventKind::Moved {
        piece: 1,
        path: vec![from, cut],
        cost: 17_000,
        hold: None,
    };
    assert_eq!(
        walk(&b, &m, &[from, p(700, 100)]),
        Ok(vec![moved, bump(cut)])
    );
    let rolls = vec![(1, 12, 3)];
    must(&mut b, &m, &Intent::Initiative { rolls });
    let order = Order::GoTo {
        dest: stop,
        speed: 900,
        jump: false,
    };
    must(&mut b, &m, &Intent::Order { piece: 1, order });
    assert_eq!(close(&mut b, &m), (stop, vec![bump(stop)]));
}

/// A esquiva por uma porta que o grupo não vê custa o que custaria com ela aberta: o preço não conta que ela barra.
#[test]
fn the_unseen_door_keeps_the_price() {
    let door = r#"{"de": [508, 0], "ate": [508, 1000], "espessura": 4, "tipo": "porta",
        "estado": "fechada", "secreta": false, "quem_abre": "todos"}"#;
    let after =
        r#"{"de": [600, 0], "ate": [600, 1000], "espessura": 10, "tapa": false, "topo": 30}"#;
    let low = line(r#""tapa": true, "topo": 40"#);
    let m = map_with("", &format!("{low}, {door}, {after}"));
    let paid = |open: bool| {
        let mut b = table(&m, piece(300, 500, Owner::Player(7)));
        if open {
            let action = DoorAction::Open;
            must(
                &mut b,
                &m,
                &Intent::Door {
                    piece: None,
                    wall: 1,
                    action,
                },
            );
        }
        let rolls = vec![(1, 12, 3)];
        must(&mut b, &m, &Intent::Initiative { rolls });
        // um golpe já na Recuperação: é nela que se age fora de hora
        let action = Action {
            timing: Timing::new(1, 1, 3).unwrap_or_else(|_| bad("régua")),
            kind: ActionKind::Strike {
                charge: false,
                jumping: false,
                off_hand_guard: false,
                dual: false,
                ranged: false,
                reload: false,
            },
        };
        must(&mut b, &m, &Intent::Declare { piece: 1, action });
        close(&mut b, &m);
        close(&mut b, &m);
        let intent = Intent::OffBeatMove {
            piece: 1,
            area: false,
            route: vec![p(300, 500), p(700, 500)],
            expect: p(300, 500),
        };
        let events =
            validate(&b, &m, Role::Player(7), &intent).unwrap_or_else(|why| bad(&format!("{why}")));
        let bumped = events
            .iter()
            .any(|e| matches!(e.kind, EventKind::Bumped { .. }));
        assert_eq!(bumped, !open);
        events[0].kind.clone()
    };
    assert_eq!(paid(false), paid(true));
}

/// A porção no vão de uma porta que se fechou sai para qualquer dos lados, na rota e no Tick, sem pagar o topo dela; e na
/// secreta aberta e não revelada, de topo baixo, também.
#[test]
fn the_swarm_leaves_the_door_it_stands_on() {
    for secret in [false, true] {
        let m = map_with(
            "",
            &line(&format!(
                r#""tipo": "porta", "estado": "fechada", "secreta": {secret}, "quem_abre": "todos", "topo": 40"#
            )),
        );
        for x in [400, 600] {
            let door = |action| Intent::Door {
                piece: None,
                wall: 0,
                action,
            };
            let mut b = Board::new(&m, Mode::Pgr);
            must(&mut b, &m, &door(DoorAction::Open));
            let body = piece(502, 500, Owner::Player(7));
            must(&mut b, &m, &Intent::Place { piece: 1, body });
            if !secret {
                must(&mut b, &m, &door(DoorAction::Close));
            }
            let (from, to) = (p(502, 500), p(x, 500));
            let intent = Intent::Move {
                piece: 1,
                route: vec![from, to],
                expect: from,
            };
            let events = validate(&b, &m, Role::Player(7), &intent)
                .unwrap_or_else(|why| bad(&format!("{secret} {x}: {why}")));
            let walked = (x - 502).unsigned_abs();
            let moved = EventKind::Moved {
                piece: 1,
                path: vec![from, to],
                cost: u64::from(walked) * 1000,
                hold: None,
            };
            assert_eq!(
                events.into_iter().map(|e| e.kind).collect::<Vec<_>>(),
                [moved]
            );
            // fora da linha, a porta barra a volta; a secreta vale como o muro baixo que o jogador vê, com o topo pago
            let back = Intent::Move {
                piece: 1,
                route: vec![from, to, p(1002 - x, 500)],
                expect: from,
            };
            let answer = validate(&b, &m, Role::Player(7), &back)
                .map(|v| v.into_iter().map(|e| e.kind).collect());
            if secret {
                assert_eq!(
                    cost(&answer),
                    Some(u64::from(walked + (1002 - 2 * x).unsigned_abs() + 80) * 1000)
                );
            } else {
                assert_eq!(answer, Err(Refusal::Blocked { segment: 1 }));
            }
            let rolls = vec![(1, 12, 3)];
            must(&mut b, &m, &Intent::Initiative { rolls });
            let order = Order::GoTo {
                dest: to,
                speed: i32::try_from(walked).unwrap_or(0),
                jump: false,
            };
            must(&mut b, &m, &Intent::Order { piece: 1, order });
            assert_eq!(close(&mut b, &m), (to, vec![]));
        }
    }
}

/// A porta secreta num muro baixo, escondida, é o muro que o jogador vê: a rota e o Tick dão o mesmo com ela, fechada ou
/// aberta, e com um muro no lugar dela. Revelada, a fechada barra.
#[test]
fn the_low_secret_is_the_wall() {
    let part = |y: (i32, i32), more: &str| {
        format!(
            r#"{{"de": [500, {}], "ate": [500, {}], "espessura": 10, "topo": 40, {more}}}"#,
            y.0, y.1
        )
    };
    let solid = r#""tapa": true"#;
    let secret = r#""tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "todos""#;
    let world = |middle: &str| {
        let walls = [
            part((0, 450), solid),
            part((450, 550), middle),
            part((550, 1000), solid),
        ];
        map_with("", &walls.join(","))
    };
    let door = |action| Intent::Door {
        piece: None,
        wall: 1,
        action,
    };
    let me = piece(300, 500, Owner::Player(7));
    let answers = |m: &Map, open: bool| {
        let mut b = Board::new(m, Mode::Pgr);
        if open {
            must(&mut b, m, &door(DoorAction::Open));
            assert!(b.doors().all().iter().all(|d| !d.revealed));
        }
        must(&mut b, m, &Intent::Place { piece: 1, body: me });
        let mut out = Vec::new();
        // pelo meio, pelas emendas, rente a elas e para cima do muro
        for y in [500, 450, 451, 449, 550, 556, 544] {
            out.push(walk(&b, m, &[p(300, 500), p(700, 2 * y - 500)]));
        }
        out.push(walk(&b, m, &[p(300, 500), p(500, 500)]));
        let rolls = vec![(1, 12, 3)];
        must(&mut b, m, &Intent::Initiative { rolls });
        let order = Order::GoTo {
            dest: p(700, 500),
            speed: 470,
            jump: false,
        };
        must(&mut b, m, &Intent::Order { piece: 1, order });
        must(&mut b, m, &Intent::CloseTick);
        (out, b.pieces().get(1).map(|q| q.pos))
    };
    let plain = answers(&world(solid), false);
    assert_eq!(plain.1, Some(p(690, 500)));
    assert!(plain.0[..7].iter().all(|a| cost(a).is_some()));
    let m = world(secret);
    for open in [false, true] {
        assert_eq!(answers(&m, open), plain, "{open}");
    }
    // o Mestre: a fechada tem a altura do mapa, como no Tick; a aberta está aberta, e a rota não paga a subida
    let route = [p(300, 500), p(700, 500)];
    let by_master = |b: &Board| {
        let intent = Intent::Move {
            piece: 1,
            route: route.to_vec(),
            expect: route[0],
        };
        let events =
            validate(b, &m, Role::Master, &intent).unwrap_or_else(|why| bad(&format!("{why}")));
        cost(&Ok(events.into_iter().map(|e| e.kind).collect()))
    };
    assert_eq!(by_master(&table(&m, me)), Some(480_000));
    let mut b = Board::new(&m, Mode::Pgr);
    must(&mut b, &m, &door(DoorAction::Open));
    must(&mut b, &m, &Intent::Place { piece: 1, body: me });
    assert!(b.doors().all().iter().all(|d| !d.revealed));
    assert_eq!(by_master(&b), Some(400_000));
    let mut b = table(&m, me);
    must(&mut b, &m, &door(DoorAction::Reveal));
    assert_eq!(walk(&b, &m, &route), Err(Refusal::Blocked { segment: 0 }));
}

/// Um muro sorteado: as pontas, a espessura e o topo (nenhum, ou de -20 a 160).
type DrawnWall = ((i32, i32), (i32, i32), i32, Option<i32>);

fn drawn_wall() -> impl Strategy<Value = DrawnWall> {
    let spot = || (100..900_i32, 100..900_i32);
    (
        spot(),
        spot(),
        0..30_i32,
        prop::option::weighted(0.8, -20..160_i32),
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, max_global_rejects: 100_000, ..ProptestConfig::default() })]

    /// A rota do jogador, a prévia e o Tick têm a mesma conta: a rota aceita chega com o custo dela em passo e não com 2 cm a
    /// menos; a recusada não chega com passo nenhum. O Tick nunca deixa a porção dentro de um muro, e mais passo nunca a
    /// deixa mais atrás.
    #[test]
    fn the_route_and_the_tick_agree(
        walls in prop::collection::vec(drawn_wall(), 1..5),
        (z, edge) in (-150..150_i32, 200..800_i32),
        (sx, sy) in (20..980_i32, 20..980_i32),
        (dx, dy) in (20..980_i32, 20..980_i32),
        speeds in prop::collection::vec(0..2_500_i32, 3),
    ) {
        prop_assume!((sx, sy) != (dx, dy) && walls.iter().all(|w| w.0 != w.1));
        let text: Vec<String> = walls.iter().map(|&(a, b, thickness, top)| {
            let top = top.map_or(String::new(), |t| format!(r#", "base": -500, "topo": {t}"#));
            format!(
                r#"{{"de": [{}, {}], "ate": [{}, {}], "espessura": {thickness}, "tapa": false{top}}}"#,
                a.0, a.1, b.0, b.1
            )
        }).collect();
        let deck = format!(
            r#", {{"tipo": "piso", "altura": {z}, "pontos": [[{edge}, 0], [1000, 0], [1000, 1000], [{edge}, 1000]]}}"#
        );
        let m = map_with(&deck, &text.join(","));
        let body = piece(sx, sy, Owner::Player(7));
        let mut b = Board::new(&m, Mode::Pgr);
        let Ok(events) = validate(&b, &m, Role::Master, &Intent::Place { piece: 1, body }) else {
            return Ok(());
        };
        for e in &events {
            prop_assert!(apply(&mut b, &m, e).is_ok());
        }
        let answer = walk(&b, &m, &[p(sx, sy), p(dx, dy)]);
        let (ground, solid) = (m.ground(), m.path_walls());
        let tick = |speed| end(body.body(), (dx, dy), speed, &solid, Some(&ground));
        let far = |(x, y): (i32, i32)| i64::from(x - sx).pow(2) + i64::from(y - sy).pow(2);
        match cost(&answer) {
            Some(c) => {
                let need = i32::try_from(c.div_ceil(1000)).unwrap_or(i32::MAX);
                prop_assert_eq!(tick(need), (dx, dy));
                if need > 2 {
                    prop_assert_ne!(tick(need - 2), (dx, dy));
                }
            }
            None => prop_assert_ne!(tick(30_000), (dx, dy), "{:?}", answer),
        }
        let mut speeds = speeds;
        speeds.sort_unstable();
        let mut last = 0;
        for speed in speeds {
            let q = tick(speed);
            prop_assert!(check_path(1, &[p(q.0, q.1), p(q.0, q.1)], &solid, &[], &[]).is_ok(), "{:?}", q);
            prop_assert!(far(q) >= last, "{} {:?}", speed, q);
            last = far(q);
        }
    }
}

/// A porta atrás do muro baixo que não tapa a vista: o grupo a vê, a rota é recusada e o Tick não avisa.
#[test]
fn the_seen_door_behind_the_wall() {
    let door = r#"{"de": [508, 0], "ate": [508, 1000], "espessura": 4, "tipo": "porta",
        "estado": "fechada", "secreta": false, "quem_abre": "todos"}"#;
    let low = line(r#""tapa": false, "topo": 40"#);
    let m = map_with("", &format!("{low}, {door}"));
    let mut b = table(&m, piece(300, 500, Owner::Player(7)));
    let dest = p(700, 500);
    let answer = walk(&b, &m, &[p(300, 500), dest]);
    assert!(matches!(answer, Err(Refusal::Blocked { .. })), "{answer:?}");
    let rolls = vec![(1, 12, 3)];
    must(&mut b, &m, &Intent::Initiative { rolls });
    let order = Order::GoTo {
        dest,
        speed: 900,
        jump: false,
    };
    must(&mut b, &m, &Intent::Order { piece: 1, order });
    assert_eq!(close(&mut b, &m), (p(494, 500), vec![]));
}

/// O aviso é só das portas que param a porção ali, e só da porção que o grupo via. Com a porta mais adiante também
/// fechada, longe do muro, só a encostada nele avisa. A porção do Mestre que o grupo não vê não avisa.
#[test]
fn the_door_that_holds_is_the_one_told() {
    let m = doors_behind(40, [0, 50]);
    let run = |owner: Owner, hide: bool| {
        let mut b = table(&m, piece(300, 500, owner));
        let eye = piece(300, 700, Owner::Player(7));
        must(
            &mut b,
            &m,
            &Intent::Place {
                piece: 2,
                body: eye,
            },
        );
        if hide {
            let hidden = Intent::Hide {
                piece: 1,
                mark: false,
            };
            must(&mut b, &m, &hidden);
        }
        let rolls = vec![(1, 12, 3)];
        must(&mut b, &m, &Intent::Initiative { rolls });
        let order = Order::GoTo {
            dest: p(700, 500),
            speed: 900,
            jump: false,
        };
        must(&mut b, &m, &Intent::Order { piece: 1, order });
        close(&mut b, &m)
    };
    let pos = p(494, 500);
    let bump = EventKind::Bumped {
        piece: 1,
        into: Bump::Wall(1),
        pos,
    };
    assert_eq!(run(Owner::Player(7), false), (pos, vec![bump.clone()]));
    assert_eq!(run(Owner::Master, false), (pos, vec![bump]));
    assert_eq!(run(Owner::Master, true), (pos, vec![]));
}

/// A porta por que a reta da ordem passa rente, sem bater, também se confere: a reta até o ponto inteiro em que a
/// porção pararia, antes do muro baixo em que a ordem termina, bate de raspão nela, e a porção para antes.
#[test]
fn the_door_grazed_by_the_rounding() {
    let low = r#"{"de": [643, 0], "ate": [584, 1000], "espessura": 3, "tapa": true, "topo": 17}"#;
    let screen =
        r#"{"de": [303, 0], "ate": [315, 1000], "espessura": 9, "tapa": true, "topo": 60}"#;
    let door = r#"{"de": [452, 455], "ate": [452, 806], "espessura": 7, "tipo": "porta",
        "estado": "fechada", "secreta": false, "quem_abre": "todos"}"#;
    let m = map_with("", &format!("{low}, {screen}, {door}"));
    let (from, dest) = (p(157, 710), p(627, 287));
    let run = |open: bool| {
        let me = Piece {
            swarm: Some(4),
            ..piece(from.x(), from.y(), Owner::Player(7))
        };
        let mut b = table(&m, me);
        if open {
            let action = DoorAction::Open;
            let door = Intent::Door {
                piece: None,
                wall: 2,
                action,
            };
            must(&mut b, &m, &door);
        }
        let rolls = vec![(1, 12, 3)];
        must(&mut b, &m, &Intent::Initiative { rolls });
        let order = Order::GoTo {
            dest,
            speed: 1_780,
            jump: false,
        };
        must(&mut b, &m, &Intent::Order { piece: 1, order });
        close(&mut b, &m)
    };
    let door = Wall::new(p(452, 455), p(452, 806), 7).unwrap_or_else(|_| bad("muro"));
    assert!(check_path(4, &[from, dest], &[door], &[], &[]).is_ok());
    let pos = p(619, 294);
    let bump = EventKind::Bumped {
        piece: 1,
        into: Bump::Wall(2),
        pos,
    };
    assert_eq!(run(false), (pos, vec![bump]));
    let (free, told) = run(true);
    assert!(free != pos && told.is_empty(), "{free:?} {told:?}");
}

/// O mapa da cena sorteada: o muro 0 é o baixo, e 1 e 2 são as portas atrás dele.
fn doors_behind(low: i32, gaps: [i32; 2]) -> Map {
    let door = |x: i32| {
        format!(
            r#"{{"de": [{x}, 0], "ate": [{x}, 1000], "espessura": 4, "tipo": "porta",
            "estado": "fechada", "secreta": false, "quem_abre": "todos"}}"#
        )
    };
    let wall = line(&format!(r#""tapa": true, "topo": {low}"#));
    let doors = gaps.map(|g| door(507 + g));
    map_with("", &format!("{wall}, {}, {}", doors[0], doors[1]))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// O Tick com duas portas fechadas atrás do muro baixo, e com elas abertas: se a porção termina noutro lugar, o Mestre
    /// recebe o `esbarrou` numa delas. Se termina no mesmo, só avisa quem ficou encostado numa porta.
    #[test]
    fn the_tick_tells_of_the_unseen_door(
        low in 5..=LOW_CM,
        gaps in [0..60_i32, 0..60_i32],
        (sx, sy) in (100..490_i32, 100..900_i32),
        (dx, dy) in (510..900_i32, 100..900_i32),
        turn in prop::option::of((100..490_i32, 100..900_i32)),
        speed in 50..1_500_i32,
    ) {
        let m = doors_behind(low, gaps);
        let closed = table(&m, piece(sx, sy, Owner::Player(7)));
        let mut opened = closed.clone();
        for wall in [1, 2] {
            must(&mut opened, &m, &Intent::Door { piece: None, wall, action: DoorAction::Open });
        }
        let mut path = vec![p(dx, dy)];
        if let Some((x, y)) = turn {
            path.insert(0, p(x, y));
        }
        let run = |mut b: Board| {
            must(&mut b, &m, &Intent::Initiative { rolls: vec![(1, 12, 3)] });
            let order = Order::GoAlong { path: path.clone(), speed, jump: false };
            must(&mut b, &m, &Intent::Order { piece: 1, order });
            close(&mut b, &m)
        };
        let ((at, told), (free, none)) = (run(closed), run(opened));
        prop_assert_eq!(none, vec![]);
        let near = gaps.iter().any(|g| (at.x() - 507 - g).abs() <= 6);
        if at != free {
            prop_assert!(!told.is_empty(), "{:?} {:?}", at, free);
        }
        prop_assert!(at != free || told.is_empty() || near, "{:?} {:?}", at, told);
        for e in &told {
            let ok = matches!(e, EventKind::Bumped { piece: 1, into: Bump::Wall(1 | 2), pos } if *pos == at);
            prop_assert!(ok, "{:?}", e);
        }
    }
}

/// Sem paredes: um degrau de forma e altura sorteadas.
fn step_of(z: i32, at: [(i32, i32); 3]) -> Map {
    let points = at.map(|(x, y)| format!("[{x}, {y}]")).join(", ");
    map_with(
        &format!(r#", {{"tipo": "piso", "altura": {z}, "pontos": [{points}]}}"#),
        "",
    )
}

fn inside() -> impl Strategy<Value = (i32, i32)> {
    (100..=900_i32, 100..=900_i32)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 6_000, max_global_rejects: 100_000, ..ProptestConfig::default() })]

    /// A porção nunca termina o Tick do outro lado de um degrau de mais de 1 m, de borda em qualquer direção: nem
    /// quando o ponto inteiro em que ela para, arredondado, cai para lá da borda que o ponto exato não passou.
    #[test]
    fn the_tick_stops_at_the_slanted_step(
        (high, down) in (LOW_CM + 1..=160, any::<bool>()),
        (a, b, c) in (inside(), inside(), inside()),
        (sx, sy) in (30..=970_i32, 30..=970_i32),
        (dx, dy) in (5..=995_i32, 5..=995_i32),
        speed in 0..=1_500_i32,
    ) {
        let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
        prop_assume!(area.abs() > 1_000);
        let m = step_of(if down { -high } else { high }, [a, b, c]);
        let mut t = table(&m, piece(sx, sy, Owner::Player(7)));
        must(&mut t, &m, &Intent::Initiative { rolls: vec![(1, 12, 3)] });
        let order = Order::GoTo { dest: p(dx, dy), speed, jump: false };
        must(&mut t, &m, &Intent::Order { piece: 1, order });
        let (end, _) = close(&mut t, &m);
        let steps = Steps { up: LOW_CM, down: LOW_CM };
        prop_assert!(m.ground().check_climb(steps, &[p(sx, sy), end]).is_ok(), "{:?}", end);
    }

    /// O aviso das portas é o da definição, contada porta por porta: avisa cada uma que, fechada sozinha, para a porção
    /// onde ela parou, se com todas abertas ela terminaria noutro lugar. Fora essas, só a porta em que ela encosta. São
    /// de uma a quatro portas, que podem se cruzar, ficar juntas ou deixar vãos, atrás de muros baixos encostados nelas
    /// ou não.
    #[test]
    fn the_doors_told_are_the_ones_that_stop_it(
        low in prop::collection::vec((460..=520_i32, 0..=60_i32), 1..3),
        doors in prop::collection::vec(((495..=560_i32, 0..=900_i32), (-30..=30_i32, 60..=700_i32)), 1..5),
        ((sx, sy), each) in ((100..=440_i32, 100..=900_i32), 1..=4_i32),
        path in prop::collection::vec((100..=900_i32, 100..=900_i32), 1..4),
        speed in 100..=2_000_i32,
    ) {
        let mut walls: Vec<String> = low.iter().map(|&(x, top)| {
            format!(r#"{{"de": [{x}, 0], "ate": [{x}, 1000], "espessura": 10, "tapa": true, "topo": {top}}}"#)
        }).collect();
        let first = walls.len();
        for &((x, y), (dx, long)) in &doors {
            walls.push(format!(
                r#"{{"de": [{x}, {y}], "ate": [{}, {}], "espessura": 4, "tipo": "porta", "estado": "fechada",
                "secreta": false, "quem_abre": "todos"}}"#,
                x + dx, (y + long).min(1000)
            ));
        }
        let m = map_with("", &walls.join(","));
        let me = Piece { swarm: Some(each), ..piece(sx, sy, Owner::Player(7)) };
        let ids: Vec<usize> = (first..walls.len()).collect();
        let path: Vec<Point> = path.into_iter().map(|(x, y)| p(x, y)).collect();
        let run = |shut: &[usize]| {
            let mut b = table(&m, me);
            for &wall in ids.iter().filter(|w| !shut.contains(w)) {
                must(&mut b, &m, &Intent::Door { piece: None, wall, action: DoorAction::Open });
            }
            let seen = seen_now(&b, &m, Audience::Players).doors;
            must(&mut b, &m, &Intent::Initiative { rolls: vec![(1, 12, 3)] });
            let order = Order::GoAlong { path: path.clone(), speed, jump: false };
            must(&mut b, &m, &Intent::Order { piece: 1, order });
            let (end, told) = close(&mut b, &m);
            (end, told, seen)
        };
        let (end, told, seen) = run(&ids);
        prop_assume!(ids.iter().all(|d| !seen.contains(d)));
        let free = run(&[]).0;
        let wall = |d: usize| m.walls()[d];
        let on = |at: Point, d: usize, gap: i32| {
            check_path(each + gap, &[at, at], &[wall(d)], &[], &[]).is_err()
        };
        let mut stops = Vec::new();
        for &d in &ids {
            if end != free && run(&[d]).0 == end {
                stops.push(d);
            }
        }
        let mut doors = Vec::new();
        for e in &told {
            let EventKind::Bumped { piece: 1, into: Bump::Wall(d), pos } = *e else {
                return Err(TestCaseError::fail(format!("{e:?}")));
            };
            prop_assert_eq!(pos, end);
            // a encostada, a menos de 2 cm, com o arredondamento da porta sem as pontas
            prop_assert!(stops.contains(&d) || on(end, d, 3), "{} {:?} {:?}", d, end, free);
            doors.push(d);
        }
        prop_assert!(doors.is_sorted_by(|a, b| a < b), "{:?}", doors);
        // a porta em que a rota exata não bate, mas a do ponto arredondado bate de raspão, só recua a parada, e não
        // avisa
        let route: Vec<Point> = std::iter::once(p(sx, sy)).chain(path.iter().copied()).collect();
        let hit = |d: usize| check_path(each, &route, &[wall(d)], &[], &[]).is_err();
        let all = stops.iter().all(|&d| doors.contains(&d) || !hit(d));
        prop_assert!(all, "{:?} {:?} {:?}", stops, doors, end);
    }
}
