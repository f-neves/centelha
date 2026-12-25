//! CB10 (R74, R75): subir custa passo. Cada centímetro subido custa `k` centímetros (2 para o bípede e para
//! `outro`, 1,5 para o quadrúpede), no degrau e na rampa; descer não custa nada; a rampa mais íngreme que 45° na
//! direção andada é paredão, para todos.

use std::collections::BTreeMap;

use proptest::prelude::*;

use centelha_grid::Point;
use centelha_grid::geometry::length_millis;
use centelha_grid::ground::{ClimbRefusal, Ground, GroundLevel, Slope, Support};
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, resolve_tick};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

fn flat(poly: Vec<Point>, z: i32) -> GroundLevel {
    GroundLevel::new(poly, Slope::Flat(z))
}

/// Uma rampa ao longo de x, de `x0` (altura `z0`) a `x1` (altura `z1`), de y 0 a 200.
fn ramp_x(x0: i32, x1: i32, z0: i32, z1: i32) -> GroundLevel {
    GroundLevel::new(
        rect(x0, 0, x1, 200),
        Slope::Ramp {
            from: p(x0, 100),
            z_from: z0,
            to: p(x1, 100),
            z_to: z1,
        },
    )
}

fn body(x: i32, y: i32, support: Support) -> Body {
    Body {
        pos: p(x, y),
        radius: 25,
        side: 0,
        standing: true,
        overhead_lift: 100,
        reach: 100,
        height: 170,
        support,
        swarm: None,
    }
}

fn walk(g: &Ground, support: Support, from: (i32, i32), to: (i32, i32), speed: i32) -> Point {
    walk_tall(g, support, 170, from, to, speed)
}

fn walk_tall(
    g: &Ground,
    support: Support,
    height: i32,
    from: (i32, i32),
    to: (i32, i32),
    speed: i32,
) -> Point {
    let mut b = body(from.0, from.1, support);
    b.height = height;
    let bodies = BTreeMap::from([(1, b)]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(to.0, to.1),
            speed,
            jump: false,
        },
    )]);
    let field = Field {
        walls: &[],
        difficult: &[],
        ground: Some(g),
    };
    resolve_tick(&bodies, &orders, field)[&1]
}

#[test]
fn the_factor_depends_on_the_support() {
    assert_eq!(Support::Biped.climb_halves(), 4);
    assert_eq!(Support::Other.climb_halves(), 4);
    assert_eq!(Support::Quadruped.climb_halves(), 3);
    assert_eq!(Support::default(), Support::Biped);
}

#[test]
fn climbing_a_ramp_costs_k_times_the_rise() {
    // de 0 a 80 cm em 4 m: 160 cm de passo para o bípede, 120 para o quadrúpede, em milésimos
    let g = Ground::new(vec![ramp_x(0, 400, 0, 80)]);
    let up = [p(0, 100), p(400, 100)];
    assert_eq!(g.climb_cost(Support::Biped, &up), 160_000);
    assert_eq!(g.climb_cost(Support::Other, &up), 160_000);
    assert_eq!(g.climb_cost(Support::Quadruped, &up), 120_000);
    // descer não custa nada
    assert_eq!(g.climb_cost(Support::Biped, &[p(400, 100), p(0, 100)]), 0);
    // de través, nada sobe
    assert_eq!(g.climb_cost(Support::Biped, &[p(200, 0), p(200, 200)]), 0);
    // até o meio, metade; e a conta não depende de como o caminho é cortado
    assert_eq!(
        g.climb_cost(Support::Biped, &[p(0, 100), p(200, 100)]),
        80_000
    );
    assert_eq!(
        g.climb_cost(
            Support::Biped,
            &[p(0, 100), p(100, 100), p(200, 100), p(400, 100)]
        ),
        160_000
    );
    // subir e descer de volta: paga só a subida
    assert_eq!(
        g.climb_cost(Support::Biped, &[p(0, 100), p(400, 100), p(0, 100)]),
        160_000
    );
    // a subida da rampa é a da reta exata: 1 cm de 4 m sobe 0,2 cm, que custam 0,4 cm (400 milésimos)
    assert_eq!(g.climb_cost(Support::Biped, &[p(0, 100), p(1, 100)]), 400);
    // além da ponta do eixo, a altura fica constante e nada mais sobe
    let short = Ground::new(vec![GroundLevel::new(
        rect(0, 0, 1000, 200),
        Slope::Ramp {
            from: p(400, 100),
            z_from: 0,
            to: p(600, 100),
            z_to: 50,
        },
    )]);
    assert_eq!(
        short.climb_cost(Support::Biped, &[p(0, 100), p(1000, 100)]),
        100_000
    );
    assert_eq!(Ground::default().climb_cost(Support::Biped, &up), 0);
}

#[test]
fn a_step_costs_k_times_its_height() {
    let g = Ground::new(vec![flat(rect(400, 0, 900, 200), 40)]);
    let up = [p(0, 100), p(800, 100)];
    assert_eq!(g.climb_cost(Support::Biped, &up), 80_000);
    assert_eq!(g.climb_cost(Support::Quadruped, &up), 60_000);
    assert_eq!(g.climb_cost(Support::Biped, &[p(800, 100), p(0, 100)]), 0);
    // parar na beira já é subir (P2)
    assert_eq!(
        g.climb_cost(Support::Biped, &[p(0, 100), p(400, 100)]),
        80_000
    );
    // subir de um degrau para o seguinte: 40 e depois 30
    let stairs = Ground::new(vec![
        flat(rect(400, 0, 900, 200), 40),
        flat(rect(600, 0, 900, 200), 70),
    ]);
    assert_eq!(stairs.climb_cost(Support::Biped, &up), 140_000);
}

#[test]
fn steeper_than_forty_five_degrees_is_a_wall() {
    // 150 cm em 1 m: paredão subindo, para todos; descendo, passa (até 60°, com teste, R78)
    let g = Ground::new(vec![ramp_x(100, 200, 0, 150)]);
    assert_eq!(
        g.check_climb(170, &[p(0, 100), p(300, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 150,
            steep: true
        })
    );
    assert_eq!(g.check_climb(1000, &[p(300, 100), p(0, 100)]), Ok(()));
    // 180 cm em 1 m (mais que √3): paredão descendo também
    let wall = Ground::new(vec![ramp_x(100, 200, 0, 180)]);
    assert_eq!(
        wall.check_climb(1000, &[p(300, 100), p(0, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: -180,
            steep: true
        })
    );
    // de través passa, e na diagonal também, se a inclinação andada não passa de 1 em 1: na direção (1, 2) ela é
    // 1,5 / √5, cerca de 0,67
    assert!(g.check_climb(170, &[p(150, 0), p(150, 200)]).is_ok());
    assert!(g.check_climb(170, &[p(100, 0), p(200, 200)]).is_ok());
    // exatamente 45° ainda é rampa
    let edge = Ground::new(vec![ramp_x(100, 200, 0, 100)]);
    assert!(edge.check_climb(170, &[p(0, 100), p(300, 100)]).is_ok());
    let over = Ground::new(vec![ramp_x(100, 200, 0, 101)]);
    assert_eq!(
        over.check_climb(170, &[p(0, 100), p(300, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 101,
            steep: true
        })
    );
    // tocar só a ponta de cima do paredão não é andar nele
    assert!(g.check_climb(170, &[p(200, 100), p(300, 100)]).is_ok());
}

#[test]
fn the_tick_pays_for_the_climb() {
    let ramp = Ground::new(vec![
        ramp_x(0, 400, 0, 80),
        flat(rect(400, 0, 900, 200), 80),
    ]);
    // 900 cm de passo: o bípede paga 160 pela subida e anda 740; o quadrúpede paga 120 e anda 780
    assert_eq!(
        walk(&ramp, Support::Biped, (0, 100), (800, 100), 900),
        p(740, 100)
    );
    assert_eq!(
        walk(&ramp, Support::Quadruped, (0, 100), (800, 100), 900),
        p(780, 100)
    );
    // na volta, descendo, não paga nada
    assert_eq!(
        walk(&ramp, Support::Biped, (800, 100), (0, 100), 800),
        p(0, 100)
    );
    // no meio da rampa, com 300 cm de passo: andar x sobe x/5 e custa x + 2·x/5 = 1,4·x, então x = 214
    assert_eq!(
        walk(&ramp, Support::Biped, (0, 100), (800, 100), 300),
        p(214, 100)
    );
}

#[test]
fn the_tick_stops_before_a_step_it_cannot_pay() {
    let g = Ground::new(vec![flat(rect(400, 0, 900, 200), 40)]);
    // 880 cm de passo bastam: 800 andados e 80 do degrau
    assert_eq!(
        walk(&g, Support::Biped, (0, 100), (800, 100), 880),
        p(800, 100)
    );
    assert_eq!(
        walk(&g, Support::Biped, (0, 100), (800, 100), 879),
        p(799, 100)
    );
    // com 440, chega à beira sem passo para o degrau: fica antes dela, fora do palco
    let end = walk(&g, Support::Biped, (0, 100), (800, 100), 440);
    assert_eq!(end, p(399, 100));
    assert_eq!(g.floor_at(end), 0);
    // o destino na própria beira: parar nela já é subir, e o degrau se paga ao chegar
    assert_eq!(
        walk(&g, Support::Biped, (0, 100), (400, 100), 400),
        p(399, 100)
    );
    assert_eq!(
        walk(&g, Support::Biped, (0, 100), (400, 100), 480),
        p(400, 100)
    );
    // o quadrúpede paga 60 e chega com 860
    assert_eq!(
        walk(&g, Support::Quadruped, (0, 100), (800, 100), 860),
        p(800, 100)
    );
}

#[test]
fn the_tick_stops_at_the_foot_of_a_wall_ramp() {
    let g = Ground::new(vec![ramp_x(400, 500, 0, 150)]);
    // o pé da rampa (x 400) ainda é chão a 0: a peça para exatamente nele
    assert_eq!(
        walk(&g, Support::Quadruped, (0, 100), (800, 100), 900),
        p(400, 100)
    );
}

/// Quanto `q` andou de `a` na direção de `b` (o produto escalar, sem dividir pelo comprimento).
fn along(a: (i32, i32), b: (i32, i32), q: Point) -> i64 {
    i64::from(q.x() - a.0) * i64::from(b.0 - a.0) + i64::from(q.y() - a.1) * i64::from(b.1 - a.1)
}

#[test]
fn the_wall_is_read_along_the_order_not_the_rounded_position() {
    // a ordem cruza a rampa a 0,96 de inclinação; a reta até a posição arredondada passaria de 1 em 1, e com 16
    // de passo a peça ficaria no começo, atrás de onde fica com 15
    let g = Ground::new(vec![GroundLevel::new(
        vec![p(-23, 33), p(58, 32), p(6, -24)],
        Slope::Ramp {
            from: p(8, 35),
            z_from: 18,
            to: p(-30, 35),
            z_to: -21,
        },
    )]);
    let (a, b) = ((-8, 26), (57, 50));
    assert_eq!(g.check_climb(133, &[p(a.0, a.1), p(b.0, b.1)]), Ok(()));
    let ends: Vec<Point> = (10..=20)
        .map(|s| walk_tall(&g, Support::Biped, 133, a, b, s))
        .collect();
    assert_eq!(ends[6], p(-4, 27), "com 16 de passo");
    for w in ends.windows(2) {
        assert!(along(a, b, w[1]) >= along(a, b, w[0]), "{ends:?}");
    }
}

#[test]
fn the_step_at_the_end_is_not_reached_without_paying_it() {
    // 66,031 cm de chão e 8 cm do degrau (4 cm subidos pelo bípede) na quina do destino: 74,031 cm
    let g = Ground::new(vec![GroundLevel::new(
        rect(-6, 28, 33, 61),
        Slope::Ramp {
            from: p(57, 26),
            z_from: 55,
            to: p(35, 46),
            z_to: 4,
        },
    )]);
    let (a, b) = ((48, -10), (-6, 28));
    let path = [p(a.0, a.1), p(b.0, b.1)];
    assert_eq!(length_millis(b.0 - a.0, b.1 - a.1), 66_031);
    assert_eq!(g.climb_cost(Support::Biped, &path), 8_000);
    for s in 67..=74 {
        assert_ne!(
            walk_tall(&g, Support::Biped, 146, a, b, s),
            p(b.0, b.1),
            "com {s} de passo"
        );
    }
    assert_eq!(walk_tall(&g, Support::Biped, 146, a, b, 75), p(b.0, b.1));
}

/// Um nível pequeno: retângulo ou triângulo, plano, rampa qualquer, ou rampa perto de 1 em 1 ao longo de um eixo.
fn small_level() -> impl Strategy<Value = GroundLevel> {
    let c = -30_i32..=60;
    let poly = prop_oneof![
        (c.clone(), c.clone(), c.clone(), c.clone()).prop_map(|(x0, x1, y0, y1)| {
            rect(x0.min(x1), y0.min(y1), x0.max(x1) + 1, y0.max(y1) + 1)
        }),
        prop::collection::vec((c.clone(), c.clone()), 3)
            .prop_map(|v| v.into_iter().map(|(x, y)| p(x, y)).collect()),
    ];
    let slope = prop_oneof![
        (-60_i32..=60).prop_map(Slope::Flat),
        (
            (c.clone(), c.clone(), -60_i32..=60),
            (c.clone(), c, -60_i32..=60)
        )
            .prop_map(|((fx, fy, zf), (tx, ty, zt))| {
                if (fx, fy) == (tx, ty) {
                    Slope::Flat(zf)
                } else {
                    Slope::Ramp {
                        from: p(fx, fy),
                        z_from: zf,
                        to: p(tx, ty),
                        z_to: zt,
                    }
                }
            }),
        (
            (-10_i32..=40, -10_i32..=40, -20_i32..=20),
            5_i32..=50,
            -1_i32..=1,
            0_usize..4,
            any::<bool>()
        )
            .prop_map(|((fx, fy, zf), len, d, axis, up)| {
                let to = [
                    (fx + len, fy),
                    (fx - len, fy),
                    (fx, fy + len),
                    (fx, fy - len),
                ][axis];
                let dz = if up { len + d } else { -(len + d) };
                Slope::Ramp {
                    from: p(fx, fy),
                    z_from: zf,
                    to: p(to.0, to.1),
                    z_to: zf + dz,
                }
            }),
    ];
    (poly, slope).prop_map(|(poly, slope)| GroundLevel::new(poly, slope))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    // com mais passo, a peça nunca anda menos ao longo da ordem; e chega ao destino exatamente quando o passo
    // cobre o chão e a subida, se nada barra o caminho
    #[test]
    fn more_speed_never_walks_less(
        levels in prop::collection::vec(small_level(), 1..5),
        a in (-30_i32..=60, -30_i32..=60),
        b in (-30_i32..=60, -30_i32..=60),
        height in 100_i32..=250,
        support in prop_oneof![Just(Support::Biped), Just(Support::Quadruped), Just(Support::Other)],
    ) {
        if a == b {
            return Ok(());
        }
        let g = Ground::new(levels);
        let path = [p(a.0, a.1), p(b.0, b.1)];
        let need = length_millis(b.0 - a.0, b.1 - a.1) + g.climb_cost(support, &path)
            - g.descent_gain(&path);
        let free = g.check_climb(height, &path).is_ok();
        let top = i32::try_from(need / 1000 + 2).unwrap_or(i32::MAX);
        let mut before = p(a.0, a.1);
        for s in 0..=top {
            let end = walk_tall(&g, support, height, a, b, s);
            prop_assert!(along(a, b, end) >= along(a, b, before), "{s}: {before:?} -> {end:?}");
            let paid = u64::try_from(s).unwrap_or(0) * 1000 >= need;
            if end == path[1] {
                prop_assert!(paid, "{s}: chegou sem pagar {need}");
            } else if free {
                prop_assert!(!paid, "{s}: pagou {need} e não chegou ({end:?})");
            }
            // a reta do começo até onde ela para é aceita pelo chão
            prop_assert_eq!(g.check_climb(height, &[path[0], end]), Ok(()));
            before = end;
        }
    }

    // com muros no caminho (e o chão ou não), mais passo nunca anda menos: o muro é lido no ponto exato da
    // ordem, como o chão; e a reta do começo até onde a peça para não invade muro nem é recusada pelo chão
    #[test]
    fn a_wall_never_makes_more_speed_walk_less(
        levels in prop::collection::vec(small_level(), 0..3),
        walls in prop::collection::vec((-40_i32..=80, -40_i32..=80, -40_i32..=80, -40_i32..=80, 0_i32..=12), 1..4),
        a in (-30_i32..=60, -30_i32..=60),
        b in (-30_i32..=60, -30_i32..=60),
        radius in 0_i32..=8,
        with_ground in any::<bool>(),
    ) {
        if a == b {
            return Ok(());
        }
        let g = Ground::new(levels);
        let ground = with_ground.then_some(&g);
        let ws: Vec<Wall> = walls.iter().filter_map(|&(ax, ay, bx, by, t)| Wall::new(p(ax, ay), p(bx, by), t).ok()).collect();
        let start = p(a.0, a.1);
        let blocked_at_start = check_path(radius, &[start, start], &ws, &[], &[]).is_err();
        let top = i32::try_from(length_millis(b.0 - a.0, b.1 - a.1) / 1000 * 3 + 4).unwrap_or(i32::MAX);
        let mut before = start;
        for s in 0..=top {
            let mut body = body(a.0, a.1, Support::Biped);
            body.radius = radius;
            let bodies = BTreeMap::from([(1, body)]);
            let orders = BTreeMap::from([(1, Order::GoTo { dest: p(b.0, b.1), speed: s, jump: false })]);
            let field = Field { walls: &ws, difficult: &[], ground };
            let end = resolve_tick(&bodies, &orders, field)[&1];
            prop_assert!(along(a, b, end) >= along(a, b, before), "{s}: {before:?} -> {end:?}");
            if blocked_at_start {
                prop_assert_eq!(end, start);
            } else {
                prop_assert!(check_path(radius, &[start, end], &ws, &[], &[]).is_ok(), "{s}: {end:?} invade");
            }
            if let Some(g) = ground {
                prop_assert_eq!(g.check_climb(170, &[start, end]), Ok(()));
            }
            before = end;
        }
    }
}
