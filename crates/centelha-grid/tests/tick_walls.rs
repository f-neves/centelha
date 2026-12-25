//! O fim do Tick e os muros: ninguém termina dentro de um muro, nem troca de lado de um muro que divide a sala de
//! ponta a ponta. Cenas sorteadas por semente, com as que já falharam guardadas.

use std::collections::BTreeMap;

use centelha_grid::geometry::REACH_MAX;
use centelha_grid::ground::Support;
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, resolve_tick, resolve_tick_full};
use centelha_grid::{Point, Shape};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn wall(a: (i32, i32), b: (i32, i32), thickness: i32) -> Wall {
    Wall::new(p(a.0, a.1), p(b.0, b.1), thickness).unwrap_or_else(|_| bad("muro"))
}

fn go(x: i32, y: i32, speed: i32) -> Order {
    Order::GoTo {
        dest: p(x, y),
        speed,
        jump: false,
    }
}

fn token(x: i32, y: i32, side: u32) -> Body {
    Body {
        pos: p(x, y),
        radius: 25,
        side,
        standing: true,
        overhead_lift: 0,
        reach: 100,
        height: 170,
        support: Support::Biped,
        swarm: None,
    }
}

fn tick(
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    walls: &[Wall],
) -> BTreeMap<u32, Point> {
    let field = Field {
        walls,
        difficult: &[],
        ground: None,
    };
    resolve_tick(bodies, orders, field)
}

/// Se a peça de raio `radius` parada em `q` não invade muro nenhum.
fn dry(radius: i32, q: Point, walls: &[Wall]) -> bool {
    check_path(radius, &[q, q], walls, &[], &[]).is_ok()
}

/// O sorteio por semente (splitmix64).
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: i32) -> i32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let n = u64::try_from(n.max(1)).unwrap_or(1);
        i32::try_from((z ^ (z >> 31)) % n).unwrap_or(0)
    }

    /// De `lo` até antes de `hi`.
    fn int(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below(hi - lo)
    }

    fn pick(&mut self, xs: &[i32]) -> i32 {
        let i = self.below(i32::try_from(xs.len()).unwrap_or(0));
        xs[usize::try_from(i).unwrap_or(0)]
    }
}

struct Scene {
    side: i32,
    walls: Vec<Wall>,
    bodies: BTreeMap<u32, Body>,
    orders: BTreeMap<u32, Order>,
}

/// Um lugar livre de peças e de muros entre `x0` e `x1`, na altura toda da sala.
fn spot(rng: &mut Rng, sc: &Scene, radius: i32, (x0, x1): (i32, i32)) -> Option<Point> {
    let m = radius + 12;
    if x1 - x0 <= 2 * m || sc.side <= 2 * m {
        return None;
    }
    let circle = |q, r| Shape::circle(q, r).unwrap_or_else(|_| bad("círculo"));
    (0..40).find_map(|_| {
        let q = p(rng.int(x0 + m, x1 - m), rng.int(m, sc.side - m));
        let clear = sc
            .bodies
            .values()
            .all(|o| !circle(o.pos, o.radius).overlaps(circle(q, radius)));
        (clear && dry(radius, q, &sc.walls)).then_some(q)
    })
}

/// Um destino: três em quatro vezes perto de um dos pontos disputados, se há algum.
fn target_point(rng: &mut Rng, side: i32, hot: &[(i32, i32)]) -> Point {
    if !hot.is_empty() && rng.below(100) < 75 {
        let i = rng.below(i32::try_from(hot.len()).unwrap_or(0));
        let (x, y) = hot[usize::try_from(i).unwrap_or(0)];
        let x = (x + rng.int(-60, 61)).clamp(0, side);
        p(x, (y + rng.int(-60, 61)).clamp(0, side))
    } else {
        let x = rng.int(0, side + 1);
        p(x, rng.int(0, side + 1))
    }
}

fn order(
    rng: &mut Rng,
    id: u32,
    side: i32,
    hot: &[(i32, i32)],
    ids: &[u32],
    speed: i32,
) -> Option<Order> {
    let i = rng.below(i32::try_from(ids.len()).unwrap_or(0));
    let target = ids[usize::try_from(i).unwrap_or(0)];
    match rng.below(100) {
        0..=17 => None,
        18..=54 => Some(Order::GoTo {
            dest: target_point(rng, side, hot),
            speed,
            jump: false,
        }),
        55..=74 => {
            let n = rng.int(1, 5);
            Some(Order::GoAlong {
                path: (0..n).map(|_| target_point(rng, side, hot)).collect(),
                speed,
                jump: false,
            })
        }
        75..=86 => (target != id).then_some(Order::Approach {
            target,
            speed,
            jump: false,
        }),
        _ => (target != id).then_some(Order::Follow { target, speed }),
    }
}

/// Uma sala dividida ao meio por um muro de ponta a ponta, com até três muros a mais, de 2 a 119 peças, raios de 1 a
/// 25 cm, muros de espessura 0 a 10 e passo até o maior que o mapa aceita.
fn scene(seed: u64) -> Scene {
    let rng = &mut Rng(seed);
    let side = rng.pick(&[300, 600, 1000, 3000]);
    let thickness = rng.pick(&[0, 1, 2, 3, 10]);
    let mid = side / 2;
    let mut sc = Scene {
        side,
        walls: vec![
            wall((0, 0), (side, 0), 20),
            wall((side, 0), (side, side), 20),
            wall((side, side), (0, side), 20),
            wall((0, side), (0, 0), 20),
            wall((mid, 0), (mid, side), thickness),
        ],
        bodies: BTreeMap::new(),
        orders: BTreeMap::new(),
    };
    for _ in 0..rng.int(0, 4) {
        let (x, y) = (rng.int(20, side - 20), rng.int(20, side - 20));
        let far = (
            (x + rng.int(-200, 201)).clamp(0, side),
            (y + rng.int(-200, 201)).clamp(0, side),
        );
        let thickness = rng.pick(&[0, 1, 2, 10]);
        // o muro de um ponto só não vale no mapa
        if far != (x, y) {
            sc.walls.push(wall((x, y), far, thickness));
        }
    }
    let count = if rng.below(100) < 8 {
        rng.int(30, 120)
    } else {
        rng.int(2, 30)
    };
    let mut hot = Vec::new();
    if rng.below(100) < 60 {
        for _ in 0..rng.int(1, 3) {
            let x = if rng.below(100) < 60 {
                mid + rng.int(-40, 41)
            } else {
                rng.int(40, side - 40)
            };
            hot.push((x, rng.int(40, side - 40)));
        }
    }
    let span = if rng.below(100) < 40 {
        ((mid - 80).max(0), (mid + 80).min(side))
    } else {
        (0, side)
    };
    let mut ids = Vec::new();
    for id in 1..=u32::try_from(count).unwrap_or(0) {
        let radius = rng.pick(&[1, 1, 2, 5, 10, 25]);
        let Some(pos) = spot(rng, &sc, radius, span) else {
            continue;
        };
        let body = Body {
            pos,
            radius,
            side: u32::try_from(rng.below(3)).unwrap_or(0),
            standing: rng.below(100) >= 6,
            overhead_lift: u32::try_from(rng.below(4) * 10).unwrap_or(0),
            reach: rng.pick(&[0, 50, 100, 100, 200]),
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        sc.bodies.insert(id, body);
        ids.push(id);
    }
    for &id in &ids {
        let speed = match rng.below(100) {
            0..=39 => REACH_MAX,
            40..=59 => rng.int(3000, REACH_MAX),
            _ => rng.int(0, 900),
        };
        if let Some(o) = order(rng, id, side, &hot, &ids, speed) {
            sc.orders.insert(id, o);
        }
    }
    sc
}

/// Uma sala fechada, com cantos, no meio de um lugar aberto, e tudo amontoado em volta dos muros e dos cantos dela:
/// muros de `thicknesses`, raios de `radii` e passo até `reach`. Metade das ordens é de caminho com dobras, que dá a
/// volta na sala.
fn closed_room(
    seed: u64,
    thicknesses: &[i32],
    radii: &[i32],
    reach: i32,
) -> (Scene, (Point, Point)) {
    let rng = &mut Rng(seed);
    let (w, h) = (rng.int(120, 500), rng.int(120, 500));
    let thickness = rng.pick(thicknesses);
    let corners = [
        (400, 400),
        (400 + w, 400),
        (400 + w, 400 + h),
        (400, 400 + h),
    ];
    let mut sc = Scene {
        side: 1300,
        walls: (0..4)
            .map(|i| wall(corners[i], corners[(i + 1) % 4], thickness))
            .collect(),
        bodies: BTreeMap::new(),
        orders: BTreeMap::new(),
    };
    // os pontos disputados: junto de um canto ou do meio de um muro
    let hot: Vec<(i32, i32)> = (0..rng.int(1, 4))
        .map(|_| {
            let (x, y) = (rng.pick(&[0, w / 2, w]), rng.pick(&[0, h / 2, h]));
            (400 + x + rng.int(-50, 51), 400 + y + rng.int(-50, 51))
        })
        .collect();
    let mut ids = Vec::new();
    for id in 1..=u32::try_from(rng.int(3, 16)).unwrap_or(0) {
        let radius = rng.pick(radii);
        let Some(pos) = spot(rng, &sc, radius, (0, 1300)) else {
            continue;
        };
        let body = Body {
            radius,
            side: u32::try_from(rng.below(3)).unwrap_or(0),
            overhead_lift: u32::try_from(rng.below(2) * 10).unwrap_or(0),
            ..token(pos.x(), pos.y(), 0)
        };
        sc.bodies.insert(id, body);
        ids.push(id);
    }
    for &id in &ids {
        let speed = rng.int(1, reach + 1);
        let order = if rng.below(100) < 50 {
            let turns = rng.int(1, 3);
            let mut path: Vec<Point> = (0..turns)
                .map(|_| p(rng.pick(&[340, 460 + w]), rng.pick(&[340, 460 + h])))
                .collect();
            path.push(target_point(rng, 1300, &hot));
            Some(Order::GoAlong {
                path,
                speed,
                jump: false,
            })
        } else {
            order(rng, id, 1300, &hot, &ids, speed)
        };
        if let Some(o) = order {
            sc.orders.insert(id, o);
        }
    }
    (sc, (p(400, 400), p(400 + w, 400 + h)))
}

/// A sala fechada de cantos (-200, 0) e (0, 200) em que a peça 2 dá a volta por fora, perde o lugar para a aliada 1 e é
/// posta rente ao muro; a 3 e a 4, inimigas de FAH igual, voltam ao começo, e a 3 fica sobre a 2, que recua. A reta do
/// último ponto do caminho dela até o lugar em que foi posta corta a sala. Com `thick`, os muros têm 20 cm; sem, 0. Cada
/// ponto muda até `by` cm para cada lado.
fn pushed_by_the_room(rng: &mut Rng, thick: bool, by: i32) -> Scene {
    let mut near = |x: i32, y: i32| (x + rng.int(-by, by + 1), y + rng.int(-by, by + 1));
    // de cada peça: o começo, o raio, o lado, o caminho e o passo
    let list = if thick {
        [
            (near(70, -294), 60, 0, vec![near(70, 6)], 300),
            (
                near(-484, 236),
                1,
                0,
                vec![near(-314, -106), near(70, 6)],
                782,
            ),
            (near(13, 31), 2, 1, vec![near(13, 34)], 3),
            (near(13, 35), 2, 2, vec![near(13, 36)], 1),
        ]
    } else {
        [
            (near(13, -222), 25, 0, vec![near(13, -22)], 200),
            (
                near(-178, 440),
                1,
                0,
                vec![near(-320, 440), near(-320, -22), near(13, -22)],
                937,
            ),
            (near(3, 5), 3, 1, vec![near(3, 8)], 3),
            (near(3, 11), 3, 2, vec![near(3, 12)], 1),
        ]
    };
    let corners = [(-200, 0), (0, 0), (0, 200), (-200, 200)];
    let mut sc = Scene {
        side: 0,
        walls: (0..4)
            .map(|i| wall(corners[i], corners[(i + 1) % 4], if thick { 20 } else { 0 }))
            .collect(),
        bodies: BTreeMap::new(),
        orders: BTreeMap::new(),
    };
    let circle = |q, r| Shape::circle(q, r).unwrap_or_else(|_| bad("círculo"));
    for (id, ((x, y), radius, side, path, speed)) in (1..).zip(list) {
        let at = p(x, y);
        let clear = sc
            .bodies
            .values()
            .all(|o| !circle(o.pos, o.radius).overlaps(circle(at, radius)));
        if clear && dry(radius, at, &sc.walls) {
            sc.bodies.insert(
                id,
                Body {
                    radius,
                    ..token(x, y, side)
                },
            );
            let order = Order::GoAlong {
                path: path.into_iter().map(|(x, y)| p(x, y)).collect(),
                speed,
                jump: false,
            };
            sc.orders.insert(id, order);
        }
    }
    sc
}

/// Quem termina dentro de um muro e quem entrou na sala fechada de cantos `a` e `c`, ou saiu dela.
fn wrong_room(sc: &Scene, (a, c): (Point, Point)) -> (Vec<u32>, Vec<u32>) {
    let out = tick(&sc.bodies, &sc.orders, &sc.walls);
    let inside = |q: Point| a.x() < q.x() && q.x() < c.x() && a.y() < q.y() && q.y() < c.y();
    let (mut stuck, mut crossed) = (Vec::new(), Vec::new());
    for (&id, b) in &sc.bodies {
        let end = out.get(&id).copied().unwrap_or_else(|| bad("peça sumiu"));
        if !dry(b.radius, end, &sc.walls) {
            stuck.push(id);
        }
        if inside(b.pos) != inside(end) {
            crossed.push(id);
        }
    }
    (stuck, crossed)
}

/// Quem termina dentro de um muro e quem trocou de lado da sala.
fn wrong(sc: &Scene) -> (Vec<u32>, Vec<u32>) {
    let out = tick(&sc.bodies, &sc.orders, &sc.walls);
    let mid = sc.side / 2;
    let end = |id: &u32| out.get(id).copied().unwrap_or_else(|| bad("peça sumiu"));
    let inside = sc
        .bodies
        .iter()
        .filter(|(id, b)| !dry(b.radius, end(id), &sc.walls));
    let crossed = sc
        .bodies
        .iter()
        .filter(|(id, b)| (b.pos.x() < mid) != (end(id).x() < mid));
    (
        inside.map(|(&id, _)| id).collect(),
        crossed.map(|(&id, _)| id).collect(),
    )
}

/// As sementes que já falharam antes do conserto: as cinco primeiras só com o corte fixo de 40 subpassos, as outras oito
/// com os subpassos de até 25 cm.
const FAILED: [u64; 13] = [
    7_002_793, 7_000_420, 7_001_307, 7_001_399, 7_001_526, 14_001_395, 14_014_831, 21_001_680,
    21_002_246, 14_002_940, 14_004_973, 21_007_953, 21_010_614,
];

#[test]
fn nobody_ends_in_a_wall_or_on_its_other_side() {
    for seed in FAILED.into_iter().chain(1..=200) {
        let sc = scene(seed);
        assert_eq!(wrong(&sc), (vec![], vec![]), "semente {seed}");
    }
}

#[test]
fn the_stop_midway_is_out_of_the_wall() {
    // a peça parada em (190, -40) barra a peça 1 rente ao muro: o ponto exato da parada está livre, e o arredondado
    // (239, -23) entraria nele
    let walls = [wall((0, 0), (220, 0), 10)];
    let bodies = BTreeMap::from([
        (1, token(300, 20, 0)),
        (
            2,
            Body {
                side: 1,
                ..token(190, -40, 0)
            },
        ),
    ]);
    let orders = BTreeMap::from([(1, go(20, -180, 300))]);
    assert!(!dry(25, p(239, -23), &walls));
    let out = tick(&bodies, &orders, &walls);
    let end = out.get(&1).copied().unwrap_or_else(|| bad("peça sumiu"));
    assert!(dry(25, end, &walls), "{end:?}");
    // recua ao ponto inteiro anterior, e não ao começo
    assert!((239..=242).contains(&end.x()), "{end:?}");
}

#[test]
fn the_step_back_stays_on_the_leg_of_the_stop() {
    // o caminho passa por (-48, -8), dá uma volta e torna ao mesmo lugar, onde o muro barra. O recuo ao ponto anterior é
    // no trecho da volta, em (-49, -8), e não antes da primeira passagem, que chega por outro lado, em (-50, -7)
    let walls = [wall((0, 0), (-180, 100), 10)];
    let bodies = BTreeMap::from([(1, token(-207, -3, 0))]);
    let order = Order::GoAlong {
        path: vec![p(-48, -8), p(-111, 41), p(15, -57)],
        speed: 5000,
        jump: false,
    };
    let out = tick(&bodies, &BTreeMap::from([(1, order)]), &walls);
    assert_eq!(out.get(&1), Some(&p(-49, -8)));
}

#[test]
fn the_pair_that_backs_off_stays_out_of_the_wall() {
    // inimigas de FAH igual no mesmo lugar, perto de um muro. No primeiro caso não há lugar para as duas ali: recuam
    // juntas até a fração em que as duas estão livres, e não ao começo. No segundo, cada uma cede metade
    let cases = [
        (
            ((-130, 110), (-135, 75)),
            [(-180, 80), (-140, 30)],
            (-30, 60),
            [(-136, 75), (-98, 40)],
        ),
        (
            ((-20, 140), (29, -7)),
            [(120, -100), (0, -120)],
            (50, 70),
            [(76, 75), (24, 65)],
        ),
    ];
    for ((far, inside), [a, b], to, ends) in cases {
        let walls = [wall((0, 0), far, 10)];
        assert!(!dry(25, p(inside.0, inside.1), &walls));
        let bodies = BTreeMap::from([(1, token(a.0, a.1, 0)), (2, token(b.0, b.1, 1))]);
        let orders = BTreeMap::from([(1, go(to.0, to.1, 2000)), (2, go(to.0, to.1, 2000))]);
        let out = tick(&bodies, &orders, &walls);
        let ends = ends.map(|(x, y)| p(x, y));
        assert_eq!(out.into_values().collect::<Vec<_>>(), ends);
    }
}

#[test]
fn the_displaced_piece_stays_on_its_side_of_the_wall() {
    // um muro de espessura 0, como a beira de plataforma: a peça 2 perde o lugar para a aliada 1, e dois lugares livres, em
    // (-46, 9) e (-18, -19), ficam do outro lado do muro
    let walls = [wall((0, 0), (-100, 60), 0)];
    let bodies = BTreeMap::from([(1, token(130, 40, 0)), (2, token(-70, -110, 0))]);
    let detour = Order::GoAlong {
        path: vec![p(120, 90), p(-90, 20)],
        speed: 2000,
        jump: false,
    };
    let orders = BTreeMap::from([(1, go(-90, 20, 2000)), (2, detour)]);
    let out = tick(&bodies, &orders, &walls);
    let ends: Vec<Point> = out.into_values().collect();
    assert_eq!(ends, [p(2, 29), p(-35, 66)]);
    let crosses = |to: Point| check_path(1, &[ends[0], to], &walls, &[], &[]).is_err();
    assert!(crosses(p(-46, 9)) && crosses(p(-18, -19)) && !crosses(ends[1]));
}

#[test]
fn nobody_goes_through_the_wall_of_a_closed_room() {
    for seed in 1..=600 {
        let (sc, room) = closed_room(seed, &[0, 1, 10, 20], &[1, 2, 5, 25, 60], 1500);
        assert_eq!(wrong_room(&sc, room), (vec![], vec![]), "semente {seed}");
    }
}

#[test]
fn the_step_back_of_a_displaced_piece_goes_around_the_room() {
    let room = (p(-200, 0), p(0, 200));
    for thick in [false, true] {
        for seed in 0..=2000 {
            // a primeira é a cena sem mexer
            let by = i32::try_from(seed.min(2)).unwrap_or(0);
            let sc = pushed_by_the_room(&mut Rng(seed), thick, by);
            assert!(by > 0 || sc.bodies.len() == 4);
            assert_eq!(
                wrong_room(&sc, room),
                (vec![], vec![]),
                "{thick}, semente {seed}"
            );
        }
    }
}

/// Um corredor inclinado, com menos de 3 cm de folga de cada lado, no meio de duas das 16 direções em que o assentamento
/// procura: ao lado de uma peça parada nele não cabe ninguém.
fn corridor() -> [Wall; 2] {
    [
        wall((-307, -23), (293, 97), 20),
        wall((-293, -97), (307, 23), 20),
    ]
}

#[test]
fn without_a_free_place_the_displaced_piece_goes_back_along_its_path() {
    // as aliadas chegam juntas, uma de cada ponta: a 2 recua até encostar na 1, e não até o começo do Tick. A dobra perto
    // do fim não a segura, nem a caída 3 no caminho
    let fallen = Body {
        standing: false,
        ..token(-60, -12, 0)
    };
    let bodies = BTreeMap::from([
        (1, token(200, 40, 0)),
        (2, token(-200, -40, 0)),
        (3, fallen),
    ]);
    let turn = Order::GoAlong {
        path: vec![p(-20, -4), p(0, 0)],
        speed: 600,
        jump: false,
    };
    for way in [go(0, 0, 600), turn] {
        let orders = BTreeMap::from([(1, go(0, 0, 600)), (2, way)]);
        let out = tick(&bodies, &orders, &corridor());
        assert_eq!((out[&1], out[&2]), (p(0, 0), p(-49, -10)));
    }
}

#[test]
fn who_stands_on_the_way_back_is_told() {
    // o mesmo recuo, com a aliada 3 parada onde a 2 pararia: a 2 recua até antes da 3, e o resultado diz por causa de quem
    let bodies = BTreeMap::from([
        (1, token(200, 40, 0)),
        (2, token(-200, -40, 0)),
        (3, token(-60, -12, 0)),
    ]);
    let orders = BTreeMap::from([(1, go(0, 0, 600)), (2, go(0, 0, 600))]);
    let walls = corridor();
    let field = Field {
        walls: &walls,
        ..Field::default()
    };
    let out = resolve_tick_full(&bodies, &orders, field);
    assert_eq!(out.positions[&2], p(-109, -22));
    assert!(out.pushes.contains(&(2, vec![3])), "{:?}", out.pushes);
}

#[test]
fn an_even_dispute_tells_who_stands_there() {
    // no corredor, as inimigas de FAH igual só cabem uma atrás da outra: cada uma fica do seu lado. Com a 3 parada onde uma
    // delas ficaria, não há lugar para as duas: recuam juntas, e o resultado diz por causa de quem
    let walls = corridor();
    let field = Field {
        walls: &walls,
        ..Field::default()
    };
    let orders = BTreeMap::from([(1, go(0, 0, 600)), (2, go(0, 0, 600))]);
    let mut bodies = BTreeMap::from([(1, token(200, 40, 0)), (2, token(-200, -40, 1))]);
    let out = resolve_tick_full(&bodies, &orders, field);
    assert_eq!(
        out.positions,
        BTreeMap::from([(1, p(26, 6)), (2, p(-26, -6))])
    );
    // a 3 é aliada da que ficaria ali, que a deixa passar
    for third in [token(60, 12, 0), token(-60, -12, 1)] {
        bodies.insert(3, third);
        let out = resolve_tick_full(&bodies, &orders, field);
        let told = |id| out.pushes.contains(&(id, vec![3]));
        assert!(told(1) && told(2), "{:?}", out.pushes);
        assert!(dry(25, out.positions[&1], &walls) && dry(25, out.positions[&2], &walls));
    }
}

#[test]
fn the_displaced_piece_does_not_go_past_a_slit() {
    // dois muros de espessura 0 na mesma reta, com 2 cm entre as pontas. A 2 dá a volta por cima e perde o lugar para a 1,
    // que está encostada na fresta: o lugar do outro lado não cruza muro, mas o corpo dela não passa ali
    let walls = [wall((0, -100), (0, -1), 0), wall((0, 1), (0, 100), 0)];
    let bodies = BTreeMap::from([(1, token(300, 0, 0)), (2, token(-300, 0, 0))]);
    let around = |x| Order::GoAlong {
        path: vec![p(-50, 160), p(50, 160), p(x, 0)],
        speed: 700,
        jump: false,
    };
    for x in 25..=60 {
        let orders = BTreeMap::from([(1, go(25, 0, 275)), (2, around(x))]);
        let out = tick(&bodies, &orders, &walls);
        assert!(out[&2].x() >= 25, "{x}: {out:?}");
    }
}

#[test]
fn the_way_to_the_winner_may_graze_the_tip_of_a_wall() {
    // a peça 2, de 1 cm de raio, termina sobre a 1 a 1,41 cm dela, com a ponta de um muro a 1 cm de cada uma: a reta entre
    // as duas passa a 0,71 cm da ponta, sem a cruzar
    let walls = [wall((1, 0), (1, -50), 0), wall((-10, 2), (-10, 10), 0)];
    let small = |x, y| Body {
        radius: 1,
        ..token(x, y, 0)
    };
    let bodies = BTreeMap::from([(1, small(30, 1)), (2, small(-40, 300))]);
    let around = Order::GoAlong {
        path: vec![p(-40, -2), p(0, 0)],
        speed: 343,
        jump: false,
    };
    let orders = BTreeMap::from([(1, go(1, 1, 29)), (2, around)]);
    for end in tick(&bodies, &orders, &walls).into_values() {
        assert!(dry(1, end, &walls), "{end:?}");
    }
}
