//! CB5: o movimento no Tick simultâneo, nos quatro casos do autor.

use std::collections::BTreeMap;

use centelha_grid::geometry::length_millis;
use centelha_grid::tick::{Body, Order, resolve_tick};
use centelha_grid::{Point, Shape};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn body(x: i32, y: i32, side: u32, fah: u32) -> Body {
    Body {
        pos: p(x, y),
        radius: 25,
        side,
        standing: true,
        fah,
        reach: 100,
    }
}

fn at(out: &BTreeMap<u32, Point>, id: u32) -> Point {
    out.get(&id).copied().unwrap_or_else(|| bad("peça sumiu"))
}

fn edge(a: Point, b: Point) -> i32 {
    let s = |q| Shape::circle(q, 25).unwrap_or_else(|_| bad("forma"));
    s(a).edge_distance_ceil(s(b))
}

fn walked(a: Point, b: Point) -> u64 {
    length_millis(b.x() - a.x(), b.y() - a.y())
}

#[test]
fn crossing_paths_pass_when_nobody_interferes() {
    // caso 1: aliados e inimigos cruzando em ângulo reto chegam aos destinos
    for side_b in [0, 1] {
        let bodies = BTreeMap::from([(1, body(0, 500, 0, 100)), (2, body(500, 0, side_b, 100))]);
        let orders = BTreeMap::from([
            (
                1,
                Order::GoTo {
                    dest: p(1000, 500),
                    speed: 1000,
                },
            ),
            (
                2,
                Order::GoTo {
                    dest: p(500, 1000),
                    speed: 1000,
                },
            ),
        ]);
        let out = resolve_tick(&bodies, &orders);
        assert_eq!(at(&out, 1), p(1000, 500));
        assert_eq!(at(&out, 2), p(500, 1000));
    }
}

#[test]
fn approaching_each_other_meets_at_combat_distance_by_speed() {
    // caso 2: frente a frente, a 10 m de centro a centro (9,5 m de borda a borda), alcance de 1 m
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(1000, 0, 1, 100))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 600,
            },
        ),
        (
            2,
            Order::Approach {
                target: 1,
                speed: 300,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders);
    let (a, b) = (at(&out, 1), at(&out, 2));
    assert!(
        (100..=102).contains(&edge(a, b)),
        "param na distância de combate: {}",
        edge(a, b)
    );
    // a mais rápida anda o dobro (850 cm divididos em 2 para 1)
    let (wa, wb) = (walked(p(0, 0), a), walked(p(1000, 0), b));
    assert!(wa.abs_diff(2 * wb) <= 3_000, "{wa} contra {wb}");
}

#[test]
fn approaching_a_standing_target_stops_at_reach() {
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(1000, 0, 1, 100))]);
    let orders = BTreeMap::from([(
        1,
        Order::Approach {
            target: 2,
            speed: 2000,
        },
    )]);
    let out = resolve_tick(&bodies, &orders);
    assert!((100..=101).contains(&edge(at(&out, 1), p(1000, 0))));
    // sem passo suficiente, anda o passo inteiro
    let short = BTreeMap::from([(
        1,
        Order::Approach {
            target: 2,
            speed: 300,
        },
    )]);
    assert_eq!(at(&resolve_tick(&bodies, &short), 1), p(300, 0));
    // já dentro do alcance: não anda
    let close = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(120, 0, 1, 100))]);
    assert_eq!(at(&resolve_tick(&close, &orders), 1), p(0, 0));
}

#[test]
fn same_spot_between_enemies_goes_to_the_stronger() {
    // caso 3 (R66): o maior FAH fica com o lugar; o outro vai para o lado, encostado
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(1000, 0, 1, 300))]);
    let dest = p(500, 0);
    let orders = BTreeMap::from([
        (1, Order::GoTo { dest, speed: 1000 }),
        (2, Order::GoTo { dest, speed: 1000 }),
    ]);
    let out = resolve_tick(&bodies, &orders);
    assert_eq!(at(&out, 2), dest, "o mais forte fica");
    let e = edge(at(&out, 1), dest);
    assert!((0..=2).contains(&e), "o mais fraco fica encostado: {e}");
    assert!(at(&out, 1).x() < 500, "do lado de onde veio");
}

#[test]
fn same_spot_with_equal_strength_nobody_keeps_it() {
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 200)), (2, body(1000, 0, 1, 200))]);
    let dest = p(500, 0);
    let orders = BTreeMap::from([
        (1, Order::GoTo { dest, speed: 1000 }),
        (2, Order::GoTo { dest, speed: 1000 }),
    ]);
    let out = resolve_tick(&bodies, &orders);
    let (a, b) = (at(&out, 1), at(&out, 2));
    assert_ne!(a, dest);
    assert_ne!(b, dest);
    assert!(
        (0..=2).contains(&edge(a, b)),
        "param encostadas: {}",
        edge(a, b)
    );
}

#[test]
fn allies_never_end_on_each_other() {
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(1000, 0, 0, 100))]);
    let dest = p(500, 0);
    let orders = BTreeMap::from([
        (1, Order::GoTo { dest, speed: 1000 }),
        (2, Order::GoTo { dest, speed: 1000 }),
    ]);
    let out = resolve_tick(&bodies, &orders);
    assert!(edge(at(&out, 1), at(&out, 2)) <= 2);
    assert!(edge(at(&out, 1), at(&out, 2)) == 0 || at(&out, 1) != at(&out, 2));
    let s = |q| Shape::circle(q, 25).unwrap_or_else(|_| bad("forma"));
    assert!(!s(at(&out, 1)).overlaps(s(at(&out, 2))));
}

#[test]
fn ending_over_a_fallen_token_is_allowed() {
    let mut fallen = body(500, 0, 1, 100);
    fallen.standing = false;
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, fallen)]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(500, 0),
            speed: 1000,
        },
    )]);
    assert_eq!(at(&resolve_tick(&bodies, &orders), 1), p(500, 0));
}

#[test]
fn following_aims_where_the_target_started() {
    // caso 4: B foge para longe; A vai até onde B estava no começo do Tick
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(300, 0, 1, 100))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Follow {
                target: 2,
                speed: 1000,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(2000, 0),
                speed: 1000,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders);
    assert_eq!(at(&out, 1), p(300, 0));
    assert_eq!(at(&out, 2), p(1300, 0));
}

proptest! {
    #[test]
    fn nobody_walks_more_than_the_step(
        x1 in -3000..3000i32, y1 in -3000..3000i32, x2 in -3000..3000i32, y2 in -3000..3000i32,
        s1 in 0..1500i32, s2 in 0..1500i32, approach in any::<bool>(),
    ) {
        let bodies = BTreeMap::from([(1, body(x1, y1, 0, 100)), (2, body(x2, y2, 1, 100))]);
        let o1 = if approach { Order::Approach { target: 2, speed: s1 } } else { Order::GoTo { dest: p(x2, y1), speed: s1 } };
        let orders = BTreeMap::from([(1, o1), (2, Order::GoTo { dest: p(x1, y2), speed: s2 })]);
        let out = resolve_tick(&bodies, &orders);
        // sem disputa de lugar, ninguém anda mais que o passo (com 1 cm de folga por componente)
        let a = at(&out, 1);
        let b = at(&out, 2);
        let s = |q| Shape::circle(q, 25).unwrap_or_else(|_| bad("forma"));
        if !s(a).touches(s(b)) {
            prop_assert!(walked(p(x1, y1), a) <= u64::try_from(s1).unwrap_or(0) * 1000 + 1500);
            prop_assert!(walked(p(x2, y2), b) <= u64::try_from(s2).unwrap_or(0) * 1000 + 1500);
        }
        // e duas peças de pé nunca terminam uma sobre a outra, se começaram separadas
        if !s(p(x1, y1)).overlaps(s(p(x2, y2))) {
            prop_assert!(!s(a).overlaps(s(b)));
        }
    }

    #[test]
    fn the_order_of_the_ids_does_not_matter(
        x1 in -2000..2000i32, y1 in -2000..2000i32, x2 in -2000..2000i32, y2 in -2000..2000i32,
        s1 in 0..1500i32, s2 in 0..1500i32, f1 in 0..3u32, f2 in 0..3u32, kind in 0..3u8,
    ) {
        // entre inimigos, trocar os números das peças troca só os números no resultado
        let order = |target: u32, dest: Point, speed: i32| match kind {
            0 => Order::GoTo { dest, speed },
            1 => Order::Approach { target, speed },
            _ => Order::Follow { target, speed },
        };
        let run = |a: u32, b: u32| {
            let bodies = BTreeMap::from([(a, body(x1, y1, 0, f1)), (b, body(x2, y2, 1, f2))]);
            let orders = BTreeMap::from([
                (a, order(b, p(x2, y2), s1)),
                (b, Order::GoTo { dest: p(x1, y1), speed: s2 }),
            ]);
            let out = resolve_tick(&bodies, &orders);
            (at(&out, a), at(&out, b))
        };
        prop_assert_eq!(run(1, 2), run(2, 1));
    }
}
