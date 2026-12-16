//! CB5: o movimento no Tick simultâneo, nos quatro casos do autor.

use std::collections::BTreeMap;

use centelha_grid::geometry::length_millis;
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, resolve_tick};
use centelha_grid::{Point, Shape};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn body(x: i32, y: i32, side: u32, lift: u32) -> Body {
    Body {
        pos: p(x, y),
        radius: 25,
        side,
        standing: true,
        overhead_lift: lift,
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
        let out = resolve_tick(&bodies, &orders, Field::default());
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
    let out = resolve_tick(&bodies, &orders, Field::default());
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
    let out = resolve_tick(&bodies, &orders, Field::default());
    assert!((100..=101).contains(&edge(at(&out, 1), p(1000, 0))));
    // sem passo suficiente, anda o passo inteiro
    let short = BTreeMap::from([(
        1,
        Order::Approach {
            target: 2,
            speed: 300,
        },
    )]);
    assert_eq!(
        at(&resolve_tick(&bodies, &short, Field::default()), 1),
        p(300, 0)
    );
    // já dentro do alcance: não anda
    let close = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(120, 0, 1, 100))]);
    assert_eq!(
        at(&resolve_tick(&close, &orders, Field::default()), 1),
        p(0, 0)
    );
}

#[test]
fn same_spot_between_enemies_goes_to_the_stronger() {
    // caso 3: o maior FAH fica com o lugar; o outro vai para o lado, encostado
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(1000, 0, 1, 300))]);
    let dest = p(500, 0);
    let orders = BTreeMap::from([
        (1, Order::GoTo { dest, speed: 1000 }),
        (2, Order::GoTo { dest, speed: 1000 }),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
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
    let out = resolve_tick(&bodies, &orders, Field::default());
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
    let out = resolve_tick(&bodies, &orders, Field::default());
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
    assert_eq!(
        at(&resolve_tick(&bodies, &orders, Field::default()), 1),
        p(500, 0)
    );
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
    let out = resolve_tick(&bodies, &orders, Field::default());
    assert_eq!(at(&out, 1), p(300, 0));
    assert_eq!(at(&out, 2), p(1300, 0));
}

#[test]
fn difficult_ground_halves_the_walk() {
    // 10 m de passo; os 4 m do meio são terreno difícil: 3 m + 4 m (custo 8) não cabem, anda 3 m + 3,5 m
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100))]);
    let mud = vec![vec![p(300, -500), p(700, -500), p(700, 500), p(300, 500)]];
    let field = Field {
        walls: &[],
        difficult: &mud,
    };
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(2000, 0),
            speed: 1000,
        },
    )]);
    assert_eq!(at(&resolve_tick(&bodies, &orders, field), 1), p(650, 0));
    // sem o terreno, anda os 10 m
    assert_eq!(
        at(&resolve_tick(&bodies, &orders, Field::default()), 1),
        p(1000, 0)
    );
}

#[test]
fn walls_and_still_tokens_stop_the_walk() {
    // muro de 10 cm de espessura em x = 500: a peça de raio 25 encosta nele (centro em 470)
    let wall = [Wall::new(p(500, -1000), p(500, 1000), 10).unwrap_or_else(|_| bad("muro"))];
    let field = Field {
        walls: &wall,
        difficult: &[],
    };
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100))]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(1000, 0),
            speed: 1000,
        },
    )]);
    let end = at(&resolve_tick(&bodies, &orders, field), 1);
    assert!((469..=470).contains(&end.x()) && end.y() == 0, "{end:?}");
    // uma peça de pé parada no caminho barra; caída, não
    let mut still = body(500, 0, 1, 100);
    let with = |b: Body| BTreeMap::from([(1, body(0, 0, 0, 100)), (2, b)]);
    let end = at(&resolve_tick(&with(still), &orders, Field::default()), 1);
    assert!((449..=450).contains(&end.x()), "{end:?}");
    still.standing = false;
    assert_eq!(
        at(&resolve_tick(&with(still), &orders, Field::default()), 1),
        p(1000, 0)
    );
}

#[test]
fn three_in_the_same_spot_end_apart() {
    // três inimigos de mesma FAH indo ao mesmo ponto: ninguém termina sobre ninguém
    let mut bodies = BTreeMap::new();
    for (id, x, side) in [(1, -200, 0), (2, 100, 1), (3, -100, 2)] {
        bodies.insert(id, body(x, 0, side, 100));
    }
    let orders: BTreeMap<u32, Order> = (1..=3)
        .map(|id| {
            (
                id,
                Order::GoTo {
                    dest: p(0, 0),
                    speed: 200,
                },
            )
        })
        .collect();
    let out = resolve_tick(&bodies, &orders, Field::default());
    let s = |q| Shape::circle(q, 25).unwrap_or_else(|_| bad("forma"));
    for (a, b) in [(1, 2), (1, 3), (2, 3)] {
        assert!(
            !s(at(&out, a)).overlaps(s(at(&out, b))),
            "{a} e {b}: {out:?}"
        );
    }
}

#[test]
fn an_order_to_stay_still_still_blocks() {
    // a peça com ordem de ir ao próprio lugar continua parada e barra quem passa
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(500, 0, 1, 100))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::GoTo {
                dest: p(1000, 0),
                speed: 1000,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(500, 0),
                speed: 1000,
            },
        ),
    ]);
    let end = at(&resolve_tick(&bodies, &orders, Field::default()), 1);
    assert!((449..=450).contains(&end.x()), "{end:?}");
}

#[test]
fn the_shorter_reach_keeps_walking_after_the_longer_stops() {
    // frente a frente, alcances de 100 e 90: a de 100 para antes, e a de 90 ainda chega ao alcance dela
    let mut a = body(0, 0, 0, 100);
    let mut b = body(160, 0, 1, 100);
    a.reach = 100;
    b.reach = 90;
    let bodies = BTreeMap::from([(1, a), (2, b)]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 25,
            },
        ),
        (
            2,
            Order::Approach {
                target: 1,
                speed: 25,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    let e = edge(at(&out, 1), at(&out, 2));
    assert!((89..=90).contains(&e), "{e} {out:?}");
}

#[test]
fn following_stops_at_contact_inside_a_substep() {
    // raios de 1 cm: as duas se encontram no meio do subpasso; quem segue para ali e não atravessa
    let small = |x: i32, side: u32| Body {
        pos: p(x, 0),
        radius: 1,
        side,
        standing: true,
        overhead_lift: 1,
        reach: 0,
    };
    let bodies = BTreeMap::from([(1, small(0, 0)), (2, small(12, 1))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Follow {
                target: 2,
                speed: 25,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(-13, 0),
                speed: 25,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    let f = at(&out, 1);
    assert!((4..=5).contains(&f.x()), "{out:?}");
}

#[test]
fn between_allies_in_the_same_spot_the_lower_number_stays() {
    // dois aliados vindo ao mesmo ponto, um de cada lado: fica a de menor número, qualquer que seja o lado
    for (low_x, high_x) in [(0, 1000), (1000, 0)] {
        let bodies = BTreeMap::from([(3, body(low_x, 0, 0, 100)), (7, body(high_x, 0, 0, 100))]);
        let dest = p(500, 0);
        let orders = BTreeMap::from([
            (3, Order::GoTo { dest, speed: 1000 }),
            (7, Order::GoTo { dest, speed: 1000 }),
        ]);
        let out = resolve_tick(&bodies, &orders, Field::default());
        assert_eq!(at(&out, 3), dest, "a de menor número fica");
        assert_ne!(at(&out, 7), dest);
    }
}

fn token(x: i32, y: i32, radius: i32, side: u32, reach: i32) -> Body {
    Body {
        pos: p(x, y),
        radius,
        side,
        standing: true,
        overhead_lift: 1,
        reach,
    }
}

#[test]
fn approaching_meets_where_the_mud_bends_the_walk() {
    // as duas mudam de ritmo nas divisas da lama dentro do mesmo subpasso (uma entra, a outra sai). Sem cortar o
    // subpasso nas divisas, a corda entre as pontas não chega ao alcance e quem vai de encontro passa do ponto
    // (terminaria em (13, 34)); o encontro de verdade é perto de (2,7; 34,1)
    let mud = vec![vec![p(9, 18), p(45, 18), p(45, 47), p(9, 47)]];
    let field = Field {
        walls: &[],
        difficult: &mud,
    };
    let bodies = BTreeMap::from([(1, token(-22, 36, 5, 0, 6)), (2, token(16, 33, 2, 1, 0))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 40,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(-40, -55),
                speed: 38,
            },
        ),
    ]);
    let a = at(&resolve_tick(&bodies, &orders, field), 1);
    assert!(
        (1..=3).contains(&a.x()) && (34..=35).contains(&a.y()),
        "{a:?}"
    );
}

#[test]
fn following_meets_before_reaching_its_goal_inside_a_substep() {
    // quem segue chega ao destino no meio do subpasso, depois do encontro: o caminho relativo dobra ali, e sem
    // o corte ela iria até o destino (-29, -1); o encontro de verdade é perto de (-22,2; 4,0). Este teste guarda
    // o corte do subpasso (`kinks`); ele passa também com a busca em centímetros inteiros, e não guarda a de
    // 1/16 de centímetro (quem guarda é o do raspão e o da lama)
    let bodies = BTreeMap::from([(1, token(-6, 16, 5, 0, 0)), (2, token(-29, -1, 5, 1, 0))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Follow {
                target: 2,
                speed: 54,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(-54, 55),
                speed: 20,
            },
        ),
    ]);
    let a = at(&resolve_tick(&bodies, &orders, Field::default()), 1);
    assert!(
        (-23..=-21).contains(&a.x()) && (4..=5).contains(&a.y()),
        "{a:?}"
    );
}

#[test]
fn a_graze_of_one_centimetre_is_not_missed() {
    // os caminhos raspam: a menor distância entre os centros é 14,0 cm, um pouco abaixo dos 15 cm da soma dos raios.
    // Medindo o encontro em centímetros inteiros, o raspão escapava e quem segue ia até o fim (75, 159)
    let bodies = BTreeMap::from([(1, token(143, -99, 10, 0, 0)), (2, token(75, 159, 5, 1, 0))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Follow {
                target: 2,
                speed: 295,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(121, -179),
                speed: 222,
            },
        ),
    ]);
    let mud = vec![vec![p(7, 82), p(70, 82), p(70, 189), p(7, 189)]];
    let field = Field {
        walls: &[],
        difficult: &mud,
    };
    let a = at(&resolve_tick(&bodies, &orders, field), 1);
    assert!((a.x() - 105).abs() <= 2 && (a.y() - 45).abs() <= 2, "{a:?}");
}

#[test]
fn approaching_meets_before_the_wall_stops_it() {
    // o muro corta o passo de quem vai de encontro (o teto do trajeto) no mesmo subpasso em que o alvo chega ao
    // alcance: o caminho relativo dobra no teto. O encontro de verdade é perto de (-4,2; 2,4), antes do muro;
    // sem o corte no teto, ela iria até o muro, perto de (-2, 3)
    let wall = [Wall::new(p(-2, 9), p(36, -3), 1).unwrap_or_else(|_| bad("muro"))];
    let mud = vec![vec![p(24, 38), p(53, 38), p(53, 77), p(24, 77)]];
    let field = Field {
        walls: &wall,
        difficult: &mud,
    };
    let bodies = BTreeMap::from([(1, token(-27, -9, 5, 0, 5)), (2, token(15, 12, 5, 1, 0))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 37,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(-40, 28),
                speed: 28,
            },
        ),
    ]);
    let a = at(&resolve_tick(&bodies, &orders, field), 1);
    assert!(
        (-6..=-4).contains(&a.x()) && (2..=3).contains(&a.y()),
        "{a:?}"
    );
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
        let out = resolve_tick(&bodies, &orders, Field::default());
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
            let out = resolve_tick(&bodies, &orders, Field::default());
            (at(&out, a), at(&out, b))
        };
        prop_assert_eq!(run(1, 2), run(2, 1));
    }

    #[test]
    fn nobody_ends_inside_a_wall(
        x1 in -1500..1500i32, y1 in -1500..1500i32, x2 in -1500..1500i32, y2 in -1500..1500i32,
        wx in -800..800i32, wy in -800..800i32, wl in 0..1500i32, vertical in any::<bool>(),
        s1 in 0..1500i32, s2 in 0..1500i32, f1 in 0..3u32, f2 in 0..3u32,
    ) {
        let (a, b) = if vertical { (p(wx, wy), p(wx, wy + wl)) } else { (p(wx, wy), p(wx + wl, wy)) };
        let walls = [Wall::new(a, b, 20).unwrap_or_else(|_| bad("muro"))];
        let field = Field { walls: &walls, difficult: &[] };
        let clear = |q: Point| check_path(25, &[q, q], &walls, &[], &[]).is_ok();
        prop_assume!(clear(p(x1, y1)) && clear(p(x2, y2)));
        let bodies = BTreeMap::from([(1, body(x1, y1, 0, f1)), (2, body(x2, y2, 1, f2))]);
        let orders = BTreeMap::from([
            (1, Order::GoTo { dest: p(x2, y2), speed: s1 }),
            (2, Order::GoTo { dest: p(x1, y1), speed: s2 }),
        ]);
        let out = resolve_tick(&bodies, &orders, field);
        prop_assert!(clear(at(&out, 1)), "{:?}", at(&out, 1));
        prop_assert!(clear(at(&out, 2)), "{:?}", at(&out, 2));
    }

    #[test]
    fn three_or_more_never_end_on_each_other(
        xs in proptest::collection::vec((-600..600i32, -600..600i32, 0..1200i32, 0..3u32, 0..3u8, 0..3u32), 3..6),
    ) {
        let s = |q| Shape::circle(q, 25).unwrap_or_else(|_| bad("forma"));
        let starts: Vec<Point> = xs.iter().map(|(x, y, ..)| p(*x, *y)).collect();
        for (i, a) in starts.iter().enumerate() {
            for b in &starts[i + 1..] {
                prop_assume!(!s(*a).overlaps(s(*b)));
            }
        }
        let n = u32::try_from(xs.len()).unwrap_or(0);
        let mut bodies = BTreeMap::new();
        let mut orders = BTreeMap::new();
        for (id, (x, y, speed, lift, kind, side)) in (0..n).zip(&xs) {
            bodies.insert(id, body(*x, *y, *side, *lift));
            let target = (id + 1) % n;
            let o = match kind {
                0 => Order::GoTo { dest: p(0, 0), speed: *speed },
                1 => Order::Approach { target, speed: *speed },
                _ => Order::Follow { target, speed: *speed },
            };
            orders.insert(id, o);
        }
        let out = resolve_tick(&bodies, &orders, Field::default());
        for a in 0..n {
            for b in a + 1..n {
                prop_assert!(!s(at(&out, a)).overlaps(s(at(&out, b))), "{} e {}: {:?}", a, b, out);
            }
        }
    }
}
