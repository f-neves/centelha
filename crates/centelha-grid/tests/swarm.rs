//! O enxame no tabuleiro: não barra nem é barrado por peça, passa por muro e porta com o raio do indivíduo, entra no
//! espaço de quem ele mira, e vê e é visto com o raio do indivíduo. A prova central é a dos dois mundos: o enxame que o
//! grupo não vê não muda nada, em igualdade exata.

use std::collections::BTreeMap;

use centelha_grid::board::batch::filter;
use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, View, project};
use centelha_grid::board::{
    Board, Bump, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply, validate,
};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::door::DoorAction;
use centelha_grid::ground::Support;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, resolve_tick, resolve_tick_full};
use centelha_grid::{Dir, Point, Shape};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn body(x: i32, y: i32, radius: i32, side: u32) -> Body {
    Body {
        pos: p(x, y),
        radius,
        side,
        standing: true,
        overhead_lift: 10,
        reach: 100,
        height: 170,
        support: Support::Biped,
        swarm: None,
    }
}

/// Uma porção de enxame: 23 cm de raio, e o indivíduo de raio `each`.
fn swarm(x: i32, y: i32, each: i32, side: u32) -> Body {
    Body {
        swarm: Some(each),
        ..body(x, y, 23, side)
    }
}

fn go(x: i32, y: i32, speed: i32) -> Order {
    Order::GoTo {
        dest: p(x, y),
        speed,
        jump: false,
    }
}

fn approach(target: u32, speed: i32) -> Order {
    Order::Approach {
        target,
        speed,
        jump: false,
    }
}

/// Onde as peças `list`, numeradas de 1 em diante, terminam com as ordens `orders`.
fn ends(list: &[Body], orders: &[(u32, Order)], walls: &[Wall]) -> Vec<(i32, i32)> {
    let bodies: BTreeMap<u32, Body> = (1..).zip(list.iter().copied()).collect();
    let field = Field {
        walls,
        ..Field::default()
    };
    let orders = orders.iter().cloned().collect();
    let out = resolve_tick(&bodies, &orders, field);
    out.values().map(|q| (q.x(), q.y())).collect()
}

fn overlap(a: (Point, i32), b: (Point, i32)) -> bool {
    let shape = |(q, r)| Shape::circle(q, r).unwrap_or_else(|_| bad("raio"));
    shape(a).overlaps(shape(b))
}

/// O enxame entra no alvo até a base menor ficar toda dentro da maior, de encontro ou seguindo, seja qual for o alcance; sem
/// passo, para no caminho. A peça comum para no alcance dele, como na de qualquer uma.
#[test]
fn the_swarm_enters_the_space_of_the_target() {
    let follow = |target, speed| Order::Follow { target, speed };
    // o alvo Médio (25 cm): os centros a até 2 cm
    for order in [approach(2, 900), follow(2, 900)] {
        let out = ends(
            &[swarm(0, 0, 1, 0), body(400, 0, 25, 1)],
            &[(1, order)],
            &[],
        );
        assert_eq!(out, [(398, 0), (400, 0)]);
    }
    // o alvo grande (100 cm): a até 77; o miúdo (5 cm): a até 18; outra porção: no mesmo lugar
    for (target, x) in [
        (body(400, 0, 100, 1), 323),
        (body(400, 0, 5, 1), 382),
        (swarm(400, 0, 1, 1), 400),
    ] {
        let out = ends(&[swarm(0, 0, 1, 0), target], &[(1, approach(2, 900))], &[]);
        assert_eq!(out[0], (x, 0));
    }
    // o passo que não chega
    let short = ends(
        &[swarm(0, 0, 1, 0), body(400, 0, 25, 1)],
        &[(1, approach(2, 370))],
        &[],
    );
    assert_eq!(short[0], (370, 0));
    // a peça comum contra o enxame: a 100 cm de borda a borda
    let common = ends(
        &[body(0, 0, 25, 0), swarm(400, 0, 1, 1)],
        &[(1, approach(2, 900))],
        &[],
    );
    assert_eq!(common[0], (252, 0));
}

/// Ninguém barra o enxame, e ele não barra ninguém: a inimiga de pé no caminho, a parada em cima de outra peça, o mesmo
/// lugar no fim, e quem fica parado sobre quem.
#[test]
fn the_swarm_neither_bars_nor_is_barred() {
    let list = [body(0, 0, 25, 0), swarm(200, 0, 3, 1)];
    assert_eq!(ends(&list, &[(1, go(400, 0, 900))], &[])[0], (400, 0));
    assert_eq!(ends(&list, &[(1, go(200, 0, 900))], &[])[0], (200, 0));
    assert_eq!(ends(&list, &[(2, go(-200, 0, 900))], &[])[1], (-200, 0));
    assert_eq!(ends(&list, &[(2, go(0, 0, 900))], &[])[1], (0, 0));
    // o mesmo destino, de lados iguais ou não: os dois chegam
    for side in [0, 1] {
        let list = [body(0, 0, 25, 0), swarm(400, 0, 3, side)];
        let out = ends(&list, &[(1, go(200, 0, 900)), (2, go(200, 0, 900))], &[]);
        assert_eq!(out, [(200, 0), (200, 0)]);
    }
    let two = [swarm(0, 0, 3, 0), swarm(400, 0, 3, 1)];
    let out = ends(&two, &[(1, go(200, 0, 900)), (2, go(200, 0, 900))], &[]);
    assert_eq!(out, [(200, 0), (200, 0)]);
    // quem perde o lugar para uma comum vai para o primeiro lugar em volta, com o enxame em cima dele ou não
    let fight = [body(0, 0, 25, 0), body(400, 0, 25, 0)];
    let orders = [(1, go(200, 0, 900)), (2, go(200, 0, 900))];
    let alone = ends(&fight, &orders, &[]);
    let spot = alone[1];
    let with = [fight[0], fight[1], swarm(spot.0, spot.1, 3, 1)];
    assert_eq!(ends(&with, &orders, &[])[..2], alone[..]);
}

/// Os muros barram o enxame com o raio do indivíduo: a fresta de 6 cm deixa passar o de 1 cm e não o de 4 cm, nem a
/// peça miúda de 23 cm. Ele encosta no muro com o indivíduo, e não com a base.
#[test]
fn the_walls_bar_the_individual() {
    let wall = |a, b| Wall::new(a, b, 0).unwrap_or_else(|_| bad("muro"));
    let gap = [wall(p(200, -300), p(200, -3)), wall(p(200, 3), p(200, 300))];
    let end = |b: Body| ends(&[b], &[(1, go(400, 0, 900))], &gap)[0];
    assert_eq!(end(swarm(0, 0, 1, 0)), (400, 0));
    assert!(end(swarm(0, 0, 4, 0)).0 < 200);
    assert!(end(body(0, 0, 23, 0)).0 < 180);
    let whole = [wall(p(200, -300), p(200, 300))];
    for each in [1, 4] {
        let (x, _) = ends(&[swarm(0, 0, each, 0)], &[(1, go(400, 0, 900))], &whole)[0];
        assert!((199 - each - 1..=200 - each).contains(&x), "{each} {x}");
    }
}

/// A parada no alvo é no ponto inteiro em que a base menor já está dentro da maior, de onde quer que a porção venha; e rente
/// a um muro ela para com o indivíduo, sem recuar pela base.
#[test]
fn the_stop_inside_the_target() {
    for order in [
        approach(2, 900),
        Order::Follow {
            target: 2,
            speed: 900,
        },
    ] {
        for (x, y) in (0..150).flat_map(|x| [(x, 37), (x, 211)]) {
            let list = [swarm(x, y, 1, 0), body(400, 90, 40, 1)];
            let (ex, ey) = ends(&list, &[(1, order.clone())], &[])[0];
            let gap = (ex - 400).pow(2) + (ey - 90).pow(2);
            assert!((14 * 14..=17 * 17).contains(&gap), "{x} {y}: {ex} {ey}");
        }
        let wall = Wall::new(p(-100, 0), p(600, 0), 0).unwrap_or_else(|_| bad("muro"));
        for y in [6, 11, 17] {
            let list = [swarm(0, y, 1, 0), body(400, 6, 5, 1)];
            let (ex, ey) = ends(&list, &[(1, order.clone())], &[wall])[0];
            assert!(
                (381..=384).contains(&ex) && (5..=8).contains(&ey),
                "{y}: {ex} {ey}"
            );
        }
    }
}

const ROOM: i32 = 500;

/// Uma peça sorteada: onde, o tamanho, o lado, a FAH, e a ordem (o tipo, dois pontos, o alvo e o passo).
type Drawn = (
    (i32, i32),
    usize,
    (u32, u32),
    (u8, (i32, i32), (i32, i32), u32, i32),
);

fn drawn(count: std::ops::Range<usize>) -> impl Strategy<Value = Vec<Drawn>> {
    let spot = || (40..ROOM - 40, 40..ROOM - 40);
    let order = (0..8_u8, spot(), spot(), 0..64_u32, 0..900_i32);
    prop::collection::vec((spot(), 0..4_usize, (0..2_u32, 0..2_u32), order), count)
}

type World = (BTreeMap<u32, Body>, BTreeMap<u32, Order>);

/// Põe as sorteadas a partir do número `first`, todas enxames com `swarms`; a comum não começa sobre outra comum, e
/// ninguém começa num muro. O alvo é uma das 100 em diante.
fn put(w: &mut World, walls: &[Wall], first: u32, targets: u32, list: &[Drawn], swarms: bool) {
    for (id, &((x, y), size, (side, lift), (kind, d1, d2, target, speed))) in (first..).zip(list) {
        let mut b = if swarms || size == 3 {
            swarm(x, y, 1 + (x + y) % 5, side)
        } else {
            body(x, y, [5, 25, 40][size], side)
        };
        b.overhead_lift = lift * 10;
        let on =
            |o: &Body| o.solid() && b.solid() && overlap((o.pos, o.radius), (b.pos, b.radius + 1));
        if w.0.values().any(on)
            || check_path(b.pass_radius(), &[b.pos, b.pos], walls, &[], &[]).is_err()
        {
            continue;
        }
        w.0.insert(id, b);
        let target = 100 + target % targets;
        let order = match kind {
            0 => continue,
            1..=3 => go(d1.0, d1.1, speed),
            4 => Order::GoAlong {
                path: vec![p(d2.0, d2.1), p(d1.0, d1.1)],
                speed,
                jump: false,
            },
            _ if target == id => continue,
            5 | 6 => approach(target, speed),
            _ => Order::Follow { target, speed },
        };
        w.1.insert(id, order);
    }
}

fn drop_lost(w: &mut World) {
    let (bodies, orders) = w;
    orders.retain(|_, o| match o {
        Order::Approach { target, .. } | Order::Follow { target, .. } => {
            bodies.contains_key(target)
        }
        _ => true,
    });
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    /// Dois mundos no Tick: enxames a mais, parados ou andando, em qualquer lugar, antes ou depois das outras na ordem dos
    /// números, não mudam a posição, o salto, quem barrou nem quem tirou o lugar de quem, em igualdade exata.
    #[test]
    fn the_extra_swarm_changes_nothing_in_the_tick(
        group in drawn(1..7),
        extra in drawn(1..5),
        before in any::<bool>(),
        (wx, wy, vx, vy) in (40..460_i32, 40..460_i32, -200..200_i32, -200..200_i32),
    ) {
        let walls = [Wall::new(p(wx, wy), p(wx + vx, wy + vy), 10).unwrap_or_else(|_| bad("muro"))];
        let field = Field { walls: &walls, ..Field::default() };
        let targets = u32::try_from(group.len()).unwrap_or(1);
        let mut w = World::default();
        put(&mut w, &walls, 100, targets, &group, false);
        drop_lost(&mut w);
        let alone = resolve_tick_full(&w.0, &w.1, field);
        let mut all = w.clone();
        put(&mut all, &walls, if before { 1 } else { 200 }, targets, &extra, true);
        drop_lost(&mut all);
        let mut with = resolve_tick_full(&all.0, &all.1, field);
        with.positions.retain(|id, _| w.0.contains_key(id));
        with.walled.retain(|id, _| w.0.contains_key(id));
        with.paths.retain(|id, _| w.0.contains_key(id));
        prop_assert_eq!(with, alone);
    }

    /// Com enxames no meio, nenhuma comum termina sobre outra comum; o enxame nunca anda mais que o passo, não termina no
    /// muro, não é barrado nem desviado, e chega ao espaço do alvo parado se nada o impede.
    #[test]
    fn the_swarms_in_the_crowd(
        list in drawn(2..10),
        walled in any::<bool>(),
        (wx, wy, vx, vy) in (40..460_i32, 40..460_i32, -200..200_i32, -200..200_i32),
    ) {
        let walls: Vec<Wall> = walled
            .then(|| Wall::new(p(wx, wy), p(wx + vx, wy + vy), 10).unwrap_or_else(|_| bad("muro")))
            .into_iter()
            .collect();
        let mut w = World::default();
        put(&mut w, &walls, 100, u32::try_from(list.len()).unwrap_or(1), &list, false);
        drop_lost(&mut w);
        let out = resolve_tick_full(&w.0, &w.1, Field { walls: &walls, ..Field::default() });
        let end = |id: &u32| out.positions.get(id).copied().unwrap_or_else(|| bad("sumiu"));
        for (a, x) in &w.0 {
            for (b, y) in w.0.range(a + 1..) {
                let clash = x.solid() && y.solid() && overlap((end(a), x.radius), (end(b), y.radius));
                prop_assert!(!clash, "{} {}", a, b);
            }
        }
        let far = |a: Point, b: Point| {
            let (dx, dy) = (i64::from(a.x() - b.x()), i64::from(a.y() - b.y()));
            dx * dx + dy * dy
        };
        for (id, b) in w.0.iter().filter(|(_, b)| b.swarm.is_some()) {
            prop_assert!(!out.hits.contains_key(id) && !out.hits.values().any(|q| q == id));
            prop_assert!(!out.pushes.iter().any(|(q, by)| q == id || by.contains(id)));
            prop_assert!(check_path(b.pass_radius(), &[end(id), end(id)], &walls, &[], &[]).is_ok());
            let (target, speed) = match w.1.get(id) {
                Some(Order::GoTo { speed, .. } | Order::GoAlong { speed, .. } | Order::Use { speed, .. } | Order::Climb { speed, .. }) => (None, *speed),
                Some(Order::Approach { target, speed, .. } | Order::Follow { target, speed }) => (Some(target), *speed),
                None => (None, 0),
            };
            let speed = i64::from(speed);
            prop_assert!(far(b.pos, end(id)) <= speed * speed);
            if let Some(t) = target.filter(|t| !w.1.contains_key(t) && walls.is_empty()) {
                let inside = i64::from((w.0[t].radius - b.radius).abs());
                let arrives = far(b.pos, end(t)) <= speed * speed;
                prop_assert!(!arrives || far(end(id), end(t)) <= inside * inside, "{} {}", id, t);
            }
        }
    }
}

fn map_with(walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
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
            movement_cm: 2_000,
            dash_cm: 2_000,
            run_cm: 2_000,
        },
        key: None,
        swarm: None,
    }
}

fn portion(x: i32, y: i32, each: i32, owner: Owner) -> Piece {
    Piece {
        radius: 23,
        swarm: Some(each),
        ..piece(x, y, owner)
    }
}

fn run(b: &mut Board, m: &Map, role: Role, intent: &Intent) -> Result<Vec<Event>, Refusal> {
    let events = validate(b, m, role, intent)?;
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
    Ok(events)
}

fn must(b: &mut Board, m: &Map, intent: &Intent) -> Vec<Event> {
    run(b, m, Role::Master, intent).unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")))
}

fn place(b: &mut Board, m: &Map, id: u32, body: Piece) {
    must(b, m, &Intent::Place { piece: id, body });
}

fn hide(b: &mut Board, m: &Map, id: u32, body: Piece) {
    must(b, m, &Intent::PlaceHidden { piece: id, body });
}

fn walk(b: &Board, m: &Map, id: u32, route: &[Point]) -> Result<Vec<EventKind>, Refusal> {
    let intent = Intent::Move {
        piece: id,
        route: route.to_vec(),
        expect: route[0],
    };
    let events = validate(b, m, Role::Player(7), &intent)?;
    Ok(events.into_iter().map(|e| e.kind).collect())
}

fn view(b: &Board, m: &Map) -> View {
    project(b, m, Audience::Players, None)
}

/// O Mestre põe o enxame sobre uma peça e uma peça sobre o enxame, e os reposiciona assim; as comuns continuam sem poder. O
/// enxame cabe rente ao muro com o indivíduo. A medida diz quem está no espaço de quem.
#[test]
fn the_master_puts_the_swarm_over_a_piece() {
    let m = map_with(r#"{"de": [500, 0], "ate": [500, 1000], "espessura": 10, "tapa": true}"#);
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(200, 200, Owner::Player(7)));
    place(&mut b, &m, 2, portion(210, 200, 1, Owner::Master));
    place(&mut b, &m, 3, portion(210, 200, 1, Owner::Master));
    place(&mut b, &m, 4, piece(230, 200 + 60, Owner::Master));
    let over = |body| Intent::Place { piece: 9, body };
    let refused = |b: &Board, intent: &Intent| validate(b, &m, Role::Master, intent).err();
    assert_eq!(
        refused(&b, &over(piece(210, 200, Owner::Master))),
        Some(Refusal::Occupied)
    );
    assert_eq!(b.swarms_over(), [(2, vec![1, 3]), (3, vec![1, 2])]);
    let to = |id, x, y| Intent::Reposition {
        piece: id,
        to: p(x, y),
    };
    assert_eq!(refused(&b, &to(4, 210, 200)), Some(Refusal::Occupied));
    must(&mut b, &m, &to(2, 230, 260));
    must(&mut b, &m, &to(1, 800, 200));
    must(&mut b, &m, &to(4, 210, 200));
    assert_eq!(b.swarms_over(), [(2, vec![]), (3, vec![4])]);
    // a 1 cm do muro, que vai até 495
    must(&mut b, &m, &to(2, 494, 260));
    assert_eq!(refused(&b, &to(2, 495, 260)), Some(Refusal::Occupied));
    assert_eq!(refused(&b, &to(4, 494, 400)), Some(Refusal::Occupied));
}

/// A rota do jogador passa pelo enxame do Mestre à vista e termina nele, e o enxame do jogador passa pelas peças do Mestre, à
/// vista ou escondidas, e termina nelas, sem `esbarrou`: a rota dele não descobre ninguém.
#[test]
fn the_route_and_the_swarm() {
    let m = map_with("");
    let mut b = Board::new(&m, Mode::Pgr);
    place(&mut b, &m, 1, piece(100, 500, Owner::Player(7)));
    place(&mut b, &m, 2, portion(100, 300, 2, Owner::Player(7)));
    place(&mut b, &m, 3, portion(400, 500, 2, Owner::Master));
    place(&mut b, &m, 4, piece(400, 300, Owner::Master));
    hide(&mut b, &m, 5, piece(600, 300, Owner::Master));
    let plain = |id, from: Point, to: Point| {
        let got = walk(&b, &m, id, &[from, to]);
        let ok =
            matches!(got.as_deref(), Ok([EventKind::Moved { path, .. }]) if *path == [from, to]);
        assert!(ok, "{got:?}");
    };
    plain(1, p(100, 500), p(700, 500));
    plain(1, p(100, 500), p(400, 500));
    plain(1, p(100, 500), p(100, 300));
    for x in [400, 600, 800] {
        plain(2, p(100, 300), p(x, 300));
    }
    // a comum esbarra na mesma escondida
    let got = walk(&b, &m, 1, &[p(100, 500), p(600, 300)]);
    let bumped = |k: &EventKind| {
        matches!(
            k,
            EventKind::Bumped {
                into: Bump::Piece(5),
                ..
            }
        )
    };
    assert!(got.is_ok_and(|v| v.iter().any(bumped)));
}

/// A rota do enxame do jogador passa pela fresta de 10 cm com o indivíduo, e a do indivíduo mais largo não; e a porta que o
/// grupo não vê corta a rota onde o indivíduo encosta nela.
#[test]
fn the_route_through_the_gap() {
    let m = map_with(
        r#"{"de": [500, 0], "ate": [500, 495], "espessura": 0, "tapa": true},
        {"de": [500, 505], "ate": [500, 1000], "espessura": 0, "tapa": true},
        {"de": [600, 0], "ate": [600, 1000], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"}"#,
    );
    let at = |each, y| {
        let mut b = Board::new(&m, Mode::Pgr);
        place(&mut b, &m, 1, portion(200, y, each, Owner::Player(7)));
        b
    };
    let (from, to) = (p(200, 500), p(580, 500));
    assert!(walk(&at(5, 500), &m, 1, &[from, to]).is_ok());
    let blocked = Err(Refusal::Blocked { segment: 0 });
    assert_eq!(walk(&at(6, 500), &m, 1, &[from, to]), blocked);
    // de onde a peça está, o meio da porta fica atrás do muro
    let route = [p(200, 800), p(450, 500), p(700, 500)];
    let got = walk(&at(5, 800), &m, 1, &route);
    let stop = p(588, 500);
    let cut = |v: &[EventKind]| {
        matches!(v, [EventKind::Moved { path, .. }, EventKind::Bumped { into: Bump::Wall(2), pos, .. }]
            if path.last() == Some(&stop) && *pos == stop)
    };
    assert!(got.as_deref().is_ok_and(cut), "{got:?}");
}

/// Uma cena da luta com um enxame escondido a mais: a peça do jogador, a do Mestre à vista, a escondida comum, e as rotas.
type Scene = ((i32, i32), (i32, i32), (i32, i32), (i32, i32), i32, bool);

/// Um enxame a mais: onde, o raio do indivíduo, e para onde vai, se anda.
type Extra = (i32, i32, i32, Option<(i32, i32)>);

fn scene() -> impl Strategy<Value = (Scene, Vec<Extra>)> {
    let spot = || (60..440_i32, 60..940_i32);
    let extra = (30..470_i32, 30..970_i32, 1..5_i32, prop::option::of(spot()));
    (
        (spot(), spot(), spot(), spot(), 50..900_i32, any::<bool>()),
        prop::collection::vec(extra, 1..4),
    )
}

/// O muro em x = 500, com uma porta fechada de y 400 a 500 que o grupo vê ou não.
const SPLIT: &str = r#"{"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
    {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
    "secreta": false, "quem_abre": "todos"},
    {"de": [500, 500], "ate": [500, 1000], "espessura": 10, "tapa": true}"#;

/// O mundo da cena, com a peça 1 do jogador (enxame ou não), a 2 do Mestre à vista e a 3 escondida, se cabem.
fn world(m: &Map, &((x, y), foe, lurker, _, _, swarm): &Scene) -> Option<Board> {
    let mut b = Board::new(m, Mode::Pgr);
    let me = if swarm {
        portion(x, y, 2, Owner::Player(7))
    } else {
        piece(x, y, Owner::Player(7))
    };
    let on = |body| Intent::Place { piece: 2, body };
    place(&mut b, m, 1, me);
    run(
        &mut b,
        m,
        Role::Master,
        &on(piece(foe.0, foe.1, Owner::Master)),
    )
    .ok()?;
    let body = piece(lurker.0, lurker.1, Owner::Master);
    run(
        &mut b,
        m,
        Role::Master,
        &Intent::PlaceHidden { piece: 3, body },
    )
    .ok()?;
    Some(b)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, max_global_rejects: 100_000, ..ProptestConfig::default() })]

    /// Dois mundos na mesa: com enxames escondidos a mais, parados ou andando, a rota do jogador dá a mesma resposta, e o
    /// fechamento do Tick os mesmos eventos para as outras peças, o mesmo lote e a mesma vista, byte a byte. O `esbarrou`,
    /// que é só do Mestre, também não muda.
    #[test]
    fn the_hidden_swarm_in_two_worlds((s, extra) in scene()) {
        let m = map_with(SPLIT);
        let Some(mut a) = world(&m, &s) else { return Ok(()) };
        let mut b = a.clone();
        for (id, &(x, y, each, _)) in (5..).zip(&extra) {
            hide(&mut b, &m, id, portion(x, y, each, Owner::Master));
        }
        let ((x, y), _, _, dest, speed, _) = s;
        let route = [p(x, y), p(dest.0, dest.1)];
        prop_assert_eq!(walk(&a, &m, 1, &route), walk(&b, &m, 1, &route));
        let rolls = |ids: &[u32]| Intent::Initiative { rolls: ids.iter().map(|&id| (id, 12, 3)).collect() };
        let ids: Vec<u32> = (5..).zip(&extra).map(|(id, _)| id).collect();
        for w in [&mut a, &mut b] {
            must(w, &m, &rolls(&[1, 2, 3]));
            let order = |piece, order| Intent::Order { piece, order };
            prop_assert!(run(w, &m, Role::Player(7), &order(1, go(dest.0, dest.1, speed))).is_ok());
            must(w, &m, &order(2, approach(1, speed / 2)));
            must(w, &m, &order(3, go(500 - dest.0, dest.1, speed)));
        }
        must(&mut b, &m, &rolls(&ids));
        for (&piece, &(_, _, _, to)) in ids.iter().zip(&extra) {
            if let Some((x, y)) = to {
                must(&mut b, &m, &Intent::Order { piece, order: go(x, y, speed) });
            }
        }
        let [ra, rb] = [&mut a, &mut b].map(|w| {
            let before = view(w, &m);
            let events = must(w, &m, &Intent::CloseTick);
            let (batch, now) = filter(Some(&before), w, &m, Audience::Players, &events);
            let kinds: Vec<EventKind> = events
                .into_iter()
                .map(|mut e| {
                    if let EventKind::TickClosed { positions, more, .. } = &mut e.kind {
                        positions.retain(|(id, _)| *id < 5);
                        more.paths.retain(|(id, _)| *id < 5);
                        more.going.retain(|g| g.piece() < 5);
                    }
                    e.kind
                })
                .collect();
            (batch, now, kinds)
        });
        prop_assert_eq!(ra, rb);
    }

    /// A prévia do navegador dá a mesma resposta do servidor à rota do jogador, com enxames à vista em qualquer lugar, seja a
    /// peça dele um enxame ou não.
    #[test]
    fn the_preview_with_swarms_in_sight((s, extra) in scene()) {
        let m = map_with("");
        let mut b = Board::new(&m, Mode::Pgr);
        let ((x, y), foe, _, dest, _, swarm) = s;
        let me = if swarm { portion(x, y, 2, Owner::Player(7)) } else { piece(x, y, Owner::Player(7)) };
        place(&mut b, &m, 1, me);
        let body = piece(foe.0, foe.1, Owner::Master);
        prop_assume!(run(&mut b, &m, Role::Master, &Intent::Place { piece: 2, body }).is_ok());
        for (id, &(x, y, each, _)) in (5..).zip(&extra) {
            place(&mut b, &m, id, portion(x, y, each, Owner::Master));
        }
        let intent = Intent::Move { piece: 1, route: vec![p(x, y), p(dest.0, dest.1)], expect: p(x, y) };
        let (players, _) = b.doors().players_map(&m);
        let here = preview(&view(&b, &m), &players, Role::Player(7), &intent);
        let there = validate(&b, &m, Role::Player(7), &intent);
        prop_assert_eq!(here, there.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>()));
    }

    /// Nenhuma porção é vista através de um muro sem vão, com espessura de 0 a 40 cm: ela rente ao muro, de um lado, e o olho do
    /// grupo em qualquer lugar do outro, rente ou não, comum ou enxame.
    #[test]
    fn no_portion_is_seen_through_the_wall(
        thickness in 0..=40_i32,
        (off, y) in (0..4_i32, 60..940_i32),
        (ex, ey) in (30..460_i32, 30..970_i32),
        each in 1..=5_i32,
        close in any::<bool>(),
        eye_swarm in any::<bool>(),
        lying in any::<bool>(),
    ) {
        let m = map_with(&format!(
            r#"{{"de": [500, 0], "ate": [500, 1000], "espessura": {thickness}, "tapa": true}}"#
        ));
        let mut b = Board::new(&m, Mode::Pgr);
        let half = (thickness + 1) / 2;
        let own = if eye_swarm { each } else { 25 };
        let x = if close { 500 - half - own - 1 } else { ex };
        let me = if eye_swarm { portion(x, ey, each, Owner::Player(7)) } else { piece(x, ey, Owner::Player(7)) };
        let there = Piece { standing: !lying, ..portion(500 + half + each + 1 + off, y, each, Owner::Master) };
        prop_assume!(run(&mut b, &m, Role::Master, &Intent::Place { piece: 1, body: me }).is_ok());
        place(&mut b, &m, 2, there);
        let seen: Vec<u32> = view(&b, &m).pieces.iter().map(|q| q.piece).collect();
        prop_assert_eq!(seen, [1]);
    }
}

/// A medida da quina: o mesmo lugar, com o indivíduo de 1 cm e o de 5 cm, rente à ponta de um muro. A vista só difere
/// em a porção aparecer ou não, nunca no que se diz dela. Rodar com
/// `cargo test -p centelha-grid --release --test swarm the_corner -- --ignored --nocapture`.
#[test]
#[ignore = "medida"]
fn the_corner() {
    let m = map_with(r#"{"de": [500, 0], "ate": [500, 500], "espessura": 10, "tapa": true}"#);
    for eye in [(300, 300), (200, 450), (400, 100)] {
        let (mut all, mut apart) = (0, 0);
        for x in (520..900).step_by(5) {
            for y in (30..900).step_by(2) {
                let [a, z] = [1, 5].map(|each| {
                    let mut b = Board::new(&m, Mode::Pgr);
                    place(&mut b, &m, 1, piece(eye.0, eye.1, Owner::Player(7)));
                    place(&mut b, &m, 2, portion(x, y, each, Owner::Master));
                    view(&b, &m)
                });
                all += 1;
                if a != z {
                    apart += 1;
                    assert_ne!(a.pieces.len(), z.pieces.len());
                }
            }
        }
        println!("olho em {eye:?}: {apart} de {all}");
    }
}

/// O raio do indivíduo da porção aliada não muda a resposta à rota até uma porta, nem na prévia, que não o recebe e
/// toma 1 cm: a rota só lê o da peça que anda, e a porta se vê do olho, que é o centro. A peça do jogador vai a uma
/// porta fechada que só a porção pode ver, perto da ponta de um muro: vista, a porta recusa a rota; não vista, corta.
#[test]
fn the_route_to_the_door_ignores_the_radius_of_an_ally() {
    let m = map_with(
        r#"{"de": [500, 0], "ate": [500, 300], "espessura": 10, "tapa": true},
        {"de": [400, 600], "ate": [400, 1000], "espessura": 10, "tapa": true},
        {"de": [700, 450], "ate": [700, 550], "espessura": 10, "tipo": "porta", "estado": "fechada",
         "secreta": false, "quem_abre": "todos"}"#,
    );
    let intent = Intent::Move {
        piece: 1,
        route: vec![p(300, 900), p(300, 500), p(800, 500)],
        expect: p(300, 900),
    };
    let (mut refused, mut cut) = (0, 0);
    for x in (30..470).step_by(9) {
        for y in (30..470).step_by(9) {
            let answers = [1, 5, 23].map(|each| {
                let mut b = Board::new(&m, Mode::Pgr);
                place(&mut b, &m, 1, piece(300, 900, Owner::Player(7)));
                place(&mut b, &m, 2, portion(x, y, each, Owner::Master));
                must(
                    &mut b,
                    &m,
                    &Intent::Ally {
                        piece: 2,
                        shows_intents: false,
                    },
                );
                let there = validate(&b, &m, Role::Player(7), &intent)
                    .map(|v| v.into_iter().map(|e| e.kind).collect::<Vec<_>>());
                let (players, _) = b.doors().players_map(&m);
                let here = preview(&view(&b, &m), &players, Role::Player(7), &intent);
                assert_eq!(here, there, "{x} {y} {each}");
                there
            });
            assert_eq!(answers[0], answers[1], "{x} {y}");
            assert_eq!(answers[0], answers[2], "{x} {y}");
            match answers[0] {
                Ok(_) => cut += 1,
                Err(_) => refused += 1,
            }
        }
    }
    assert!(refused > 100 && cut > 100, "{refused} {cut}");
}

/// A divergência aceita da prévia: na quina de um muro, o raio do indivíduo da porção aliada decide se ela vê a peça do
/// Mestre, e com isso se o jogador pode dar uma ordem contra a peça. A prévia não recebe o raio e toma 1 cm: ao abrir
/// uma porta, ela dá por perdido o alvo que a porção de 5 cm ainda vê.
#[test]
fn the_ally_at_the_corner() {
    let m = map_with(
        r#"{"de": [500, 0], "ate": [500, 500], "espessura": 10, "tapa": true},
        {"de": [0, 800], "ate": [1000, 800], "espessura": 10, "tapa": true},
        {"de": [360, 850], "ate": [360, 950], "espessura": 4, "tipo": "porta", "estado": "fechada",
         "secreta": false, "quem_abre": "todos"}"#,
    );
    let order = Intent::Order {
        piece: 1,
        order: approach(3, 100),
    };
    // quem abre está fora da luta: nela, a porta só muda no fechamento do Tick
    let door = Intent::Door {
        piece: Some(4),
        wall: 2,
        action: DoorAction::Open,
    };
    // a resposta do servidor e a da prévia
    let both = |b: &Board, intent: &Intent| {
        let there = validate(b, &m, Role::Player(7), intent)
            .map(|v| v.into_iter().map(|e| e.kind).collect::<Vec<_>>());
        let (players, _) = b.doors().players_map(&m);
        let here = preview(&view(b, &m), &players, Role::Player(7), intent);
        (there, here)
    };
    let table = |each: i32| {
        let mut b = Board::new(&m, Mode::Pgr);
        place(&mut b, &m, 1, piece(300, 900, Owner::Player(7)));
        place(&mut b, &m, 2, portion(520, 522, each, Owner::Master));
        let ally = Intent::Ally {
            piece: 2,
            shows_intents: false,
        };
        must(&mut b, &m, &ally);
        place(&mut b, &m, 3, piece(300, 300, Owner::Master));
        place(&mut b, &m, 4, piece(300, 960, Owner::Player(7)));
        let rolls = vec![(1, 12, 3), (2, 11, 3), (3, 10, 3)];
        must(&mut b, &m, &Intent::Initiative { rolls });
        b
    };
    let bad_order = Err(Refusal::BadOrder);
    assert_eq!(both(&table(1), &order), (bad_order.clone(), bad_order));
    let mut b = table(5);
    let given = Ok(vec![EventKind::Ordered {
        piece: 1,
        order: approach(3, 100),
    }]);
    assert_eq!(both(&b, &order), (given.clone(), given));
    must(&mut b, &m, &order);
    let opened = EventKind::Door {
        wall: 2,
        state: DoorState::Open,
        revealed: false,
        told: None,
    };
    let mark = EventKind::Ordered {
        piece: 1,
        order: go(300, 300, 100),
    };
    assert_eq!(
        both(&b, &door),
        (Ok(vec![opened.clone()]), Ok(vec![opened, mark]))
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// A peça do jogador que passa por uma porção alheia, para sobre ela ou vai de encontro a ela: nem a resposta à rota, nem
    /// a prévia, nem o Tick dependem do raio do indivíduo da porção.
    #[test]
    fn the_piece_crosses_the_swarm_whatever_its_individual(
        (sx, sy) in (100..900_i32, 100..900_i32),
        (dx, dy) in (100..900_i32, 100..900_i32),
        (part, aside) in (0..=10_i32, -60..=60_i32),
        each in 2..=23_i32,
        meets in any::<bool>(),
        swarm_too in any::<bool>(),
    ) {
        let m = map_with("");
        // a porção no caminho, ou perto dele; no fim, quando `part` é 10
        let at = (sx + (dx - sx) * part / 10 + aside, sy + (dy - sy) * part / 10);
        prop_assume!((25..=975).contains(&at.0) && (25..=975).contains(&at.1));
        let mine = if swarm_too { portion(sx, sy, 3, Owner::Player(7)) } else { piece(sx, sy, Owner::Player(7)) };
        let [a, z] = [1, each].map(|each| {
            let mut b = Board::new(&m, Mode::Pgr);
            place(&mut b, &m, 1, mine);
            place(&mut b, &m, 2, portion(at.0, at.1, each, Owner::Master));
            let route = [p(sx, sy), p(dx, dy)];
            let there = walk(&b, &m, 1, &route);
            let intent = Intent::Move { piece: 1, route: route.to_vec(), expect: route[0] };
            let (players, _) = b.doors().players_map(&m);
            let here = preview(&view(&b, &m), &players, Role::Player(7), &intent);
            must(&mut b, &m, &Intent::Initiative { rolls: vec![(1, 12, 3), (2, 12, 0)] });
            let order = if meets { approach(2, 600) } else { go(dx, dy, 600) };
            must(&mut b, &m, &Intent::Order { piece: 1, order });
            must(&mut b, &m, &Intent::Order { piece: 2, order: go(dx, dy, 300) });
            let close: Vec<EventKind> = must(&mut b, &m, &Intent::CloseTick).into_iter().map(|e| e.kind).collect();
            (there, here, close, view(&b, &m))
        });
        prop_assert_eq!(&a.0, &a.1);
        prop_assert_eq!(a, z);
    }
}
