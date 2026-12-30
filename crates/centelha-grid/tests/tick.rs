//! CB5: o movimento no Tick simultâneo, nos quatro casos do autor.

use std::collections::BTreeMap;

use centelha_grid::geometry::{REACH_MAX, length_millis};
use centelha_grid::ground::Support;
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, resolve_tick, resolve_tick_full};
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
        height: 170,
        support: Support::Biped,
        swarm: None,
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
                    jump: false,
                },
            ),
            (
                2,
                Order::GoTo {
                    dest: p(500, 1000),
                    speed: 1000,
                    jump: false,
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
                jump: false,
            },
        ),
        (
            2,
            Order::Approach {
                target: 1,
                speed: 300,
                jump: false,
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
            jump: false,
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
            jump: false,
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
        (
            1,
            Order::GoTo {
                dest,
                speed: 1000,
                jump: false,
            },
        ),
        (
            2,
            Order::GoTo {
                dest,
                speed: 1000,
                jump: false,
            },
        ),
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
        (
            1,
            Order::GoTo {
                dest,
                speed: 1000,
                jump: false,
            },
        ),
        (
            2,
            Order::GoTo {
                dest,
                speed: 1000,
                jump: false,
            },
        ),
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
        (
            1,
            Order::GoTo {
                dest,
                speed: 1000,
                jump: false,
            },
        ),
        (
            2,
            Order::GoTo {
                dest,
                speed: 1000,
                jump: false,
            },
        ),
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
            jump: false,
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
                jump: false,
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
        ground: None,
    };
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(2000, 0),
            speed: 1000,
            jump: false,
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
        ground: None,
    };
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100))]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(1000, 0),
            speed: 1000,
            jump: false,
        },
    )]);
    let end = at(&resolve_tick(&bodies, &orders, field), 1);
    assert!((469..=470).contains(&end.x()) && end.y() == 0, "{end:?}");
    // uma peça de pé parada no caminho barra; caída, não
    let mut still = body(500, 0, 1, 100);
    let with = |b: Body| BTreeMap::from([(1, body(0, 0, 0, 100)), (2, b)]);
    let end = at(&resolve_tick(&with(still), &orders, Field::default()), 1);
    // a 2 cm ou mais de encostar na parada (a folga do Tick), e o arredondamento
    assert!((447..=448).contains(&end.x()), "{end:?}");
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
                    jump: false,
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
                jump: false,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(500, 0),
                speed: 1000,
                jump: false,
            },
        ),
    ]);
    let end = at(&resolve_tick(&bodies, &orders, Field::default()), 1);
    // a 2 cm ou mais de encostar na parada (a folga do Tick), e o arredondamento
    assert!((447..=448).contains(&end.x()), "{end:?}");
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
                jump: false,
            },
        ),
        (
            2,
            Order::Approach {
                target: 1,
                speed: 25,
                jump: false,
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
        height: 170,
        support: Support::Biped,
        swarm: None,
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
                jump: false,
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
            (
                3,
                Order::GoTo {
                    dest,
                    speed: 1000,
                    jump: false,
                },
            ),
            (
                7,
                Order::GoTo {
                    dest,
                    speed: 1000,
                    jump: false,
                },
            ),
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
        height: 170,
        support: Support::Biped,
        swarm: None,
    }
}

#[test]
fn approaching_meets_where_the_mud_bends_the_walk() {
    // as duas mudam de ritmo nas divisas da lama dentro do mesmo subpasso (uma entra, a outra sai). Sem cortar o
    // subpasso nas divisas, a corda entre as pontas não chega ao alcance e quem vai de encontro passa do ponto
    // (terminaria em (13, 34)); o encontro de verdade é perto de (2,7; 34,1), e o primeiro ponto inteiro no alcance vem
    // logo depois
    let mud = vec![vec![p(9, 18), p(45, 18), p(45, 47), p(9, 47)]];
    let field = Field {
        walls: &[],
        difficult: &mud,
        ground: None,
    };
    let bodies = BTreeMap::from([(1, token(-22, 36, 5, 0, 6)), (2, token(16, 33, 2, 1, 0))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 40,
                jump: false,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(-40, -55),
                speed: 38,
                jump: false,
            },
        ),
    ]);
    let a = at(&resolve_tick(&bodies, &orders, field), 1);
    assert!(
        (2..=4).contains(&a.x()) && (34..=35).contains(&a.y()),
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
                jump: false,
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
                jump: false,
            },
        ),
    ]);
    let mud = vec![vec![p(7, 82), p(70, 82), p(70, 189), p(7, 189)]];
    let field = Field {
        walls: &[],
        difficult: &mud,
        ground: None,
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
        ground: None,
    };
    let bodies = BTreeMap::from([(1, token(-27, -9, 5, 0, 5)), (2, token(15, 12, 5, 1, 0))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 37,
                jump: false,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(-40, 28),
                speed: 28,
                jump: false,
            },
        ),
    ]);
    let a = at(&resolve_tick(&bodies, &orders, field), 1);
    assert!(
        (-6..=-4).contains(&a.x()) && (2..=3).contains(&a.y()),
        "{a:?}"
    );
}

fn along(path: &[(i32, i32)], speed: i32) -> Order {
    Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed,
        jump: false,
    }
}

fn near(q: Point, x: i32, y: i32, tol: i32) -> bool {
    (q.x() - x).abs() <= tol && (q.y() - y).abs() <= tol
}

#[test]
fn a_path_of_one_point_walks_like_go_to() {
    // compatível: o caminho de um ponto só dá o mesmo que `GoTo`, com muro, lama e as quatro ordens em volta
    let walls = [Wall::new(p(300, -200), p(300, 120), 20).unwrap_or_else(|_| bad("muro"))];
    let mud = vec![vec![p(100, -50), p(250, -50), p(250, 300), p(100, 300)]];
    let field = Field {
        walls: &walls,
        difficult: &mud,
        ground: None,
    };
    let bodies = BTreeMap::from([
        (1, body(0, 0, 0, 100)),
        (2, body(600, 200, 1, 150)),
        (3, body(-200, 300, 1, 100)),
    ]);
    let others = [
        (
            2,
            Order::Approach {
                target: 1,
                speed: 300,
                jump: false,
            },
        ),
        (
            3,
            Order::Follow {
                target: 1,
                speed: 250,
            },
        ),
    ];
    for dest in [p(500, 0), p(500, 300), p(0, 0), p(-400, -100)] {
        let mut a = BTreeMap::from(others.clone());
        let mut b = BTreeMap::from(others.clone());
        a.insert(
            1,
            Order::GoTo {
                dest,
                speed: 450,
                jump: false,
            },
        );
        b.insert(
            1,
            Order::GoAlong {
                path: vec![dest],
                speed: 450,
                jump: false,
            },
        );
        assert_eq!(
            resolve_tick(&bodies, &a, field),
            resolve_tick(&bodies, &b, field),
            "{dest:?}"
        );
        // o começo repetido e pontos repetidos em seguida não mudam nada
        b.insert(
            1,
            Order::GoAlong {
                path: vec![p(0, 0), dest, dest],
                speed: 450,
                jump: false,
            },
        );
        assert_eq!(
            resolve_tick(&bodies, &a, field),
            resolve_tick(&bodies, &b, field),
            "{dest:?}"
        );
    }
}

#[test]
fn an_empty_path_stays_and_blocks() {
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(300, 0, 1, 100))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::GoAlong {
                path: Vec::new(),
                speed: 500,
                jump: false,
            },
        ),
        (
            2,
            Order::GoTo {
                dest: p(-300, 0),
                speed: 500,
                jump: false,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    assert_eq!(at(&out, 1), p(0, 0));
    // parada de 2 a 3 cm de encostar na 1 (a folga do Tick; aqui, 3 cm exatos)
    let b = at(&out, 2);
    let gap = f64::from(b.x()).hypot(f64::from(b.y())) - 50.0;
    assert!((2.0..=3.0).contains(&gap), "{b:?}");
}

#[test]
fn turning_a_corner_loses_no_step() {
    // 3 m até a dobra e mais 2 m depois dela: o passo de 5 m acaba no meio do segundo trecho, sem perder nada
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100))]);
    let orders = BTreeMap::from([(1, along(&[(300, 0), (300, 400)], 500))]);
    assert_eq!(
        at(&resolve_tick(&bodies, &orders, Field::default()), 1),
        p(300, 200)
    );
    // com um passo de 25 m, chega ao fim do caminho e para ali
    let orders = BTreeMap::from([(1, along(&[(300, 0), (300, 400)], 2500))]);
    assert_eq!(
        at(&resolve_tick(&bodies, &orders, Field::default()), 1),
        p(300, 400)
    );
}

#[test]
fn mud_at_the_bend_is_paid_on_both_sides() {
    // a lama cobre a dobra: 1 m dela antes (custa 2 m) e 1 m depois; o passo de 6 m paga 3 + 2 até a dobra e,
    // com o 1 m que sobra, anda 50 cm na lama depois dela
    let mud = vec![vec![p(300, -100), p(500, -100), p(500, 100), p(300, 100)]];
    let field = Field {
        walls: &[],
        difficult: &mud,
        ground: None,
    };
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100))]);
    let orders = BTreeMap::from([(1, along(&[(400, 0), (400, 400)], 600))]);
    assert_eq!(at(&resolve_tick(&bodies, &orders, field), 1), p(400, 50));
}

#[test]
fn a_path_that_hits_a_wall_walks_until_it_touches() {
    // o segundo trecho bate num muro (de espessura zero, em y = 200): a ordem não é recusada; a peça anda pelo
    // caminho até encostar no muro e para (CB8), como `GoTo` faz numa reta
    let walls = [Wall::new(p(300, 200), p(500, 200), 0).unwrap_or_else(|_| bad("muro"))];
    let field = Field {
        walls: &walls,
        difficult: &[],
        ground: None,
    };
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100))]);
    let orders = BTreeMap::from([(1, along(&[(400, 0), (400, 400)], 2000))]);
    assert_eq!(at(&resolve_tick(&bodies, &orders, field), 1), p(400, 175));
}

#[test]
fn a_still_token_at_the_corner_stops_the_walk_before_the_bend() {
    // a dobra cai no meio de um subpasso: a peça parada perto da quina barra o caminho de verdade (que passa
    // pela quina), mesmo sem tocar a corda entre as pontas do subpasso
    let small = |x, y, radius, side| Body {
        pos: p(x, y),
        radius,
        side,
        standing: true,
        overhead_lift: 100,
        reach: 0,
        height: 170,
        support: Support::Biped,
        swarm: None,
    };
    let bodies = BTreeMap::from([(1, small(0, 0, 5, 0)), (2, small(103, -3, 2, 1))]);
    let orders = BTreeMap::from([(1, along(&[(100, 0), (100, 100)], 190))]);
    let a = at(&resolve_tick(&bodies, &orders, Field::default()), 1);
    // a 2 cm de encostar: o centro a 9 cm do dela
    assert_eq!(a, p(94, 0));
}

#[test]
fn a_still_token_past_a_sharp_bend_is_seen() {
    // a peça volta quase pelo mesmo caminho: no subpasso da dobra, as duas pontas ficam longe da peça parada
    // em (106, 0), mas a dobra em (100, 0) passa a 6 cm dela; a caixa de busca conta a dobra, e a peça para antes
    let small = |x, y, radius, side| Body {
        pos: p(x, y),
        radius,
        side,
        standing: true,
        overhead_lift: 100,
        reach: 0,
        height: 170,
        support: Support::Biped,
        swarm: None,
    };
    let bodies = BTreeMap::from([(1, small(0, 0, 5, 0)), (2, small(106, 0, 2, 1))]);
    let orders = BTreeMap::from([(1, along(&[(100, 0), (0, 10)], 190))]);
    let a = at(&resolve_tick(&bodies, &orders, Field::default()), 1);
    assert!(a.y() == 0 && (96..=97).contains(&a.x()), "{a:?}");
}

#[test]
fn approaching_meets_a_target_that_turns_inside_a_substep() {
    // a dobra de B cai no meio de um subpasso (3 subpassos; B passa por (40, 37) a 61% do Tick): o caminho
    // relativo dobra ali. O movimento contínuo dá o encontro com A perto de (32,2; 39,0); sem o corte na dobra,
    // A passaria por B e iria até (59, 53)
    let small = |x, y, radius, side, reach| Body {
        pos: p(x, y),
        radius,
        side,
        standing: true,
        overhead_lift: 1,
        reach,
        height: 170,
        support: Support::Biped,
        swarm: None,
    };
    let bodies = BTreeMap::from([(1, small(9, 27, 1, 0, 3)), (2, small(59, 53, 5, 1, 0))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 59,
                jump: false,
            },
        ),
        (2, along(&[(40, 37), (41, 28)], 53)),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    assert!(near(at(&out, 1), 32, 39, 1), "{out:?}");
}

#[test]
fn following_sees_no_contact_that_the_bend_avoids() {
    // B dobra no meio de um subpasso e se afasta; pela corda do subpasso haveria um encontro que não existe. A
    // segue até onde B começou, (12, -29), sem encostar
    let small = |x, y, radius, side| Body {
        pos: p(x, y),
        radius,
        side,
        standing: true,
        overhead_lift: 1,
        reach: 0,
        height: 170,
        support: Support::Biped,
        swarm: None,
    };
    let bodies = BTreeMap::from([(1, small(30, 10, 2, 0)), (2, small(12, -29, 1, 1))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Follow {
                target: 2,
                speed: 46,
            },
        ),
        (2, along(&[(23, -14), (-1, -39)], 28)),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    assert_eq!(at(&out, 1), p(12, -29), "{out:?}");
}

/// O conserto de quem vai de encontro, que anda até o ponto inteiro dentro do alcance, não vale para quem segue: a parada
/// dela é a de antes, ao encostar no alvo que anda. Com o conserto, as três cenas mudariam em 1 cm.
#[test]
fn following_stops_where_it_did() {
    let away = Order::GoTo {
        dest: p(-40, 100),
        speed: 150,
        jump: false,
    };
    let follow = Order::Follow {
        target: 2,
        speed: 700,
    };
    for (start, ends) in [
        (p(100, 82), [p(41, 34), p(-40, 100)]),
        (p(100, 123), [p(36, 45), p(-8, 21)]),
        (p(100, 287), [p(25, 72), p(-19, 48)]),
    ] {
        let one = Body {
            pos: start,
            ..body(0, 0, 0, 0)
        };
        let bodies = BTreeMap::from([(1, one), (2, body(0, 0, 1, 0))]);
        let orders = BTreeMap::from([(1, follow.clone()), (2, away.clone())]);
        let out = resolve_tick(&bodies, &orders, Field::default());
        assert_eq!([at(&out, 1), at(&out, 2)], ends);
    }
}

#[test]
fn backing_off_from_a_tie_goes_back_along_the_own_path() {
    // inimigas de FAH igual chegam juntas, no fim do Tick, ao mesmo lugar, (100, 0): A por 10 m em volta do muro,
    // B por 2 m em reta. Os dois muros finos, à esquerda e embaixo, não deixam lugar para as duas ali: elas recuam pelo próprio caminho, na mesma fração dele: A sobe pela última perna (a reta de volta ao começo de
    // A atravessaria o muro), e B volta para a direita
    let wall = |a, b, thick| Wall::new(a, b, thick).unwrap_or_else(|_| bad("muro"));
    let walls = [
        wall(p(0, -100), p(0, 300), 20),
        wall(p(70, -30), p(70, 60), 0),
        wall(p(70, -30), p(200, -30), 0),
    ];
    let field = Field {
        walls: &walls,
        difficult: &[],
        ground: None,
    };
    let bodies = BTreeMap::from([(1, body(-100, 0, 0, 100)), (2, body(300, 0, 1, 100))]);
    let orders = BTreeMap::from([
        (1, along(&[(-100, 400), (100, 400), (100, 0)], 1000)),
        (
            2,
            Order::GoTo {
                dest: p(100, 0),
                speed: 200,
                jump: false,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders, field);
    let (a, b) = (at(&out, 1), at(&out, 2));
    assert!(a.x() == 100 && (40..=60).contains(&a.y()), "{out:?}");
    assert!(b.y() == 0 && (101..=115).contains(&b.x()), "{out:?}");
    assert!(edge(a, b) >= 0, "{out:?}");
}

#[test]
fn a_path_that_passes_its_own_end_keeps_walking() {
    // ida e volta: a peça termina onde começou, mas andou; quem cruza o começo dela enquanto ela está longe passa
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(0, 300, 1, 100))]);
    let orders = BTreeMap::from([
        (1, along(&[(300, 0), (0, 0)], 600)),
        (
            2,
            Order::GoTo {
                dest: p(0, -300),
                speed: 600,
                jump: false,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    assert_eq!((at(&out, 1), at(&out, 2)), (p(0, 0), p(0, -300)), "{out:?}");
    // um laço que passa pelo próprio fim no fim de um subpasso (1 m de 5 m, no subpasso 4 de 20): ela não para
    // ali, e quem cruza esse ponto depois passa
    let bodies = BTreeMap::from([(1, body(0, 0, 0, 100)), (2, body(100, -300, 1, 100))]);
    let orders = BTreeMap::from([
        (1, along(&[(200, 0), (200, 100), (100, 0)], 500)),
        (
            2,
            Order::GoTo {
                dest: p(100, 300),
                speed: 500,
                jump: false,
            },
        ),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    assert_eq!(
        (at(&out, 1), at(&out, 2)),
        (p(100, 0), p(100, 200)),
        "{out:?}"
    );
}

#[test]
fn approaching_meets_a_target_walking_a_corner() {
    // B vira a quina em (400, 0) e sobe; A vai de encontro a ela (alcance de 1 m) e a encontra depois da dobra.
    // O movimento contínuo dá o encontro com A perto de (480,0; 205,7); pela corda (B em reta até o fim), não
    // haveria encontro neste Tick
    let bodies = BTreeMap::from([(1, body(700, 300, 0, 100)), (2, body(0, 0, 1, 100))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Approach {
                target: 2,
                speed: 400,
                jump: false,
            },
        ),
        (2, along(&[(400, 0), (400, 400)], 800)),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    let a = at(&out, 1);
    assert!(near(a, 480, 206, 2), "{out:?}");
    assert!(edge(a, at(&out, 2)) >= 0, "{out:?}");
}

#[test]
fn following_meets_a_target_walking_a_corner() {
    // o mesmo, seguindo uma aliada: A para ao encostar, perto de (441,8; 189,3). B segue subindo e, no mesmo
    // subpasso, ainda passa por cima de A; entre aliadas, fica quem tem o menor número (A), e B vai para o lado
    let bodies = BTreeMap::from([(1, body(700, 300, 0, 100)), (2, body(0, 0, 0, 100))]);
    let orders = BTreeMap::from([
        (
            1,
            Order::Follow {
                target: 2,
                speed: 400,
            },
        ),
        (2, along(&[(400, 0), (400, 400)], 800)),
    ]);
    let out = resolve_tick(&bodies, &orders, Field::default());
    let a = at(&out, 1);
    assert!(near(a, 442, 189, 2), "{out:?}");
    assert!(edge(a, at(&out, 2)) >= 0, "{out:?}");
}

/// Quem corre longe não muda o grupo. Com o Tick cortado pelo passo da mais rápida, uma escondida a 60 m, correndo a
/// 1.528 cm, fazia a terceira peça parar em (46, 340) em vez de chegar a (574, 198): 547 cm. E com a escala do tempo pelo
/// mesmo passo, a que segue parava 1 cm antes.
#[test]
fn a_far_runner_does_not_change_the_group() {
    let go = |x: i32, y: i32, speed: i32| Order::GoTo {
        dest: p(x, y),
        speed,
        jump: false,
    };
    let crossing = (
        vec![
            body(51, 247, 1, 10),
            body(27, 293, 1, 0),
            body(28, 344, 1, 0),
        ],
        vec![
            (2, along(&[(693, 187), (239, 713)], 58)),
            (3, go(617, 186, 566)),
        ],
    );
    let chase = (
        vec![body(118, 160, 0, 10), body(181, 38, 0, 10)],
        vec![
            (
                1,
                Order::Follow {
                    target: 2,
                    speed: 472,
                },
            ),
            (
                2,
                Order::Follow {
                    target: 1,
                    speed: 149,
                },
            ),
        ],
    );
    for (group, walk) in [crossing, chase] {
        let mut bodies: BTreeMap<u32, Body> = (1..).zip(group).collect();
        let mut orders: BTreeMap<u32, Order> = walk.into_iter().collect();
        let alone = resolve_tick(&bodies, &orders, Field::default());
        bodies.insert(99, body(6_000, 0, 1, 0));
        for speed in [0, 25, 700, 1_528, 1_950, 9_000, REACH_MAX] {
            orders.insert(99, go(6_400, 0, speed));
            let mut out = resolve_tick(&bodies, &orders, Field::default());
            out.remove(&99);
            assert_eq!(out, alone, "a de longe a {speed} cm");
        }
    }
}

/// A colada para quem anda no último ponto inteiro que não a invade, no próprio caminho, e não no primeiro que invade,
/// de onde o assentamento a tiraria para o lado: sai de (32, 146) para (173, 101), rente à parada em (24, 96).
#[test]
fn a_glued_piece_stops_the_walk_before_the_overlap() {
    let bodies = BTreeMap::from([(1, body(32, 146, 0, 20)), (2, body(24, 96, 1, 0))]);
    let go = Order::GoTo {
        dest: p(173, 101),
        speed: 144,
        jump: false,
    };
    let out = resolve_tick(&bodies, &BTreeMap::from([(1, go)]), Field::default());
    assert_eq!(at(&out, 1), p(41, 144));
}

/// A fronteira da colada: a 1 cm exato de encostar, a peça ainda não está colada, e a parada a barra onde ela está, em
/// todo Tick. A menos de 1 cm (aqui, 0,99), está colada, e anda até o último ponto inteiro que não a invade.
#[test]
fn a_piece_one_centimetre_away_is_not_glued() {
    let stop = |from: Point| {
        let bodies = BTreeMap::from([
            (
                1,
                Body {
                    pos: from,
                    ..body(0, 0, 0, 0)
                },
            ),
            (2, body(0, 0, 1, 0)),
        ]);
        let go = Order::GoTo {
            dest: p(-300, 0),
            speed: 600,
            jump: false,
        };
        let out = resolve_tick_full(&bodies, &BTreeMap::from([(1, go)]), Field::default());
        (at(&out.positions, 1), out.hits.get(&1).copied())
    };
    assert_eq!(stop(p(51, 0)), (p(51, 0), Some(2)));
    // (50, 10) está a 50,99 cm: a menos de 1 cm de encostar
    assert_eq!(stop(p(50, 10)), (p(49, 10), Some(2)));
    // de 2 cm ou mais, a parada fica a mais de 1 cm
    for x in 52..=60 {
        let (end, by) = stop(p(x, 0));
        assert!(end.x() > 51 && by == Some(2), "{x}: {end:?}");
    }
}

/// Quem anda pode estar raspando outra que anda quando ela para: a que parou já conta como colada. Se o ponto inteiro
/// seguinte não a invade, quem anda segue; se invade, para ali. Quem segue não a atravessa: do ponto em que estava ao
/// destino, o caminho não entra 2 cm nela.
#[test]
fn a_piece_grazing_the_one_that_stops_goes_on_only_outwards() {
    let (mut grazing, mut held) = (0, 0);
    for k in 0..40_000_i32 {
        // sorteio fixo, por multiplicação
        let draw = |salt: i32, n: i32| {
            let h = (i64::from(k) * 7_919 + i64::from(salt) * 104_729) * 48_271 % 2_147_483_647;
            i32::try_from(h % i64::from(n)).unwrap_or(0)
        };
        // a 2 para em (0, 0) no subpasso `n`; a 1 está perto dela nesse instante, e vai a `dest`
        let n = 5 + draw(1, 30);
        let near = (draw(2, 105) - 52, draw(3, 105) - 52);
        let step = (draw(4, 25) - 12, draw(5, 25) - 12);
        let from = p(near.0 - n * step.0, near.1 - n * step.1);
        let dest = p(near.0 + (40 - n) * step.0, near.1 + (40 - n) * step.1);
        let speed = i32::try_from(walked(from, dest).div_ceil(1000)).unwrap_or(0);
        let start = p(-4 * n, 3 * n);
        if step == (0, 0) || edge(from, start) < 2 || edge(dest, p(0, 0)) < 2 {
            continue;
        }
        let bodies = BTreeMap::from([
            (
                1,
                Body {
                    pos: from,
                    ..body(0, 0, 0, 0)
                },
            ),
            (
                2,
                Body {
                    pos: start,
                    ..body(0, 0, 1, 0)
                },
            ),
        ]);
        let go = |dest, speed| Order::GoTo {
            dest,
            speed,
            jump: false,
        };
        let orders = BTreeMap::from([(1, go(dest, speed)), (2, go(p(0, 0), 200))]);
        let out = resolve_tick(&bodies, &orders, Field::default());
        let circle = |r| Shape::circle(p(0, 0), r).unwrap_or_else(|_| bad("forma"));
        let over = check_path(25, &[p(near.0, near.1); 2], &[], &[circle(25)], &[]).is_err();
        if at(&out, 1) != dest {
            held += u32::from(over);
            continue;
        }
        grazing += u32::from(over);
        let rest = [p(near.0, near.1), dest];
        assert!(
            check_path(23, &rest, &[], &[circle(25)], &[]).is_ok(),
            "{k}: {rest:?}"
        );
    }
    assert!(grazing > 100 && held > 1_000, "{grazing} {held}");
}

/// O assentamento do fim não depende de quantas peças a mesa tem. Estas sete vão para quase o mesmo lugar e levam 42
/// voltas para se assentar; com o teto de voltas pelo número de peças, uma escondida a mais, longe e parada, mudava onde
/// elas terminam.
#[test]
fn a_far_still_piece_does_not_change_the_settling() {
    let group = [
        ((243, 491), 50, 0, 0, (884, 816), 1592),
        ((589, 686), 10, 0, 20, (846, 821), 606),
        ((554, 149), 50, 2, 20, (884, 809), 1861),
        ((246, 650), 50, 0, 0, (845, 827), 1179),
        ((469, 311), 10, 0, 20, (844, 809), 1872),
        ((762, 688), 25, 1, 20, (874, 813), 482),
        ((31, 426), 10, 1, 10, (852, 800), 803),
    ];
    let mut bodies = BTreeMap::new();
    let mut orders = BTreeMap::new();
    for (id, ((x, y), radius, side, lift, to, speed)) in (1..).zip(group) {
        bodies.insert(
            id,
            Body {
                radius,
                ..body(x, y, side, lift)
            },
        );
        let dest = p(to.0, to.1);
        orders.insert(
            id,
            Order::GoTo {
                dest,
                speed,
                jump: false,
            },
        );
    }
    let alone = resolve_tick(&bodies, &orders, Field::default());
    for far in 1..=8 {
        bodies.insert(
            100 + far,
            body(6_000 + 200 * i32::try_from(far).unwrap_or(0), 0, 1, 0),
        );
        let mut out = resolve_tick(&bodies, &orders, Field::default());
        out.retain(|&id, _| id < 100);
        assert_eq!(out, alone, "com {far} a mais");
    }
}

/// Uma peça sorteada: onde, o raio (de três), o lado, a FAH, e a ordem (o tipo, dois pontos, o alvo e o passo).
type Drawn = (
    (i32, i32),
    usize,
    u32,
    u32,
    (u8, (i32, i32), (i32, i32), u32, i32),
);

/// Peças sorteadas numa sala de `side` cm, com o passo de cada faixa.
fn drawn(
    side: i32,
    speed: impl Strategy<Value = i32> + Clone + 'static,
    count: std::ops::Range<usize>,
) -> impl Strategy<Value = Vec<Drawn>> {
    let spot = move || (60..side - 60, 60..side - 60);
    let order = (0..8_u8, spot(), spot(), 0..64_u32, speed);
    prop::collection::vec((spot(), 0..3_usize, 0..2_u32, 0..3_u32, order), count)
}

/// Põe as peças sorteadas a partir do número `first`, deslocadas de `dx`, sem começar uma sobre a outra nem num muro, e
/// devolve quantas entraram. Os alvos são da mesma leva.
fn put(
    (bodies, orders): (&mut BTreeMap<u32, Body>, &mut BTreeMap<u32, Order>),
    walls: &[Wall],
    first: u32,
    dx: i32,
    list: &[Drawn],
    walk: bool,
) {
    let n = u32::try_from(list.len()).unwrap_or(1);
    let shape = |b: &Body| Shape::circle(b.pos, b.radius).unwrap_or_else(|_| bad("forma"));
    for (id, &((x, y), r, side, lift, (kind, d1, d2, target, speed))) in (first..).zip(list) {
        let b = Body {
            radius: [10, 25, 50][r],
            ..body(x + dx, y, side, lift * 10)
        };
        if bodies.values().any(|o| shape(o).overlaps(shape(&b)))
            || check_path(b.radius, &[b.pos, b.pos], walls, &[], &[]).is_err()
        {
            continue;
        }
        bodies.insert(id, b);
        let (d1, d2) = (p(d1.0 + dx, d1.1), p(d2.0 + dx, d2.1));
        let target = first + target % n;
        let order = match kind {
            0 => continue,
            1..=3 => Order::GoTo {
                dest: d1,
                speed,
                jump: false,
            },
            4 | 5 => Order::GoAlong {
                path: vec![d1, d2],
                speed,
                jump: false,
            },
            _ if target == id => continue,
            6 => Order::Approach {
                target,
                speed,
                jump: false,
            },
            _ => Order::Follow { target, speed },
        };
        if walk {
            orders.insert(id, order);
        }
    }
}

/// As quatro paredes de uma sala de `side` cm, de `x0` em diante.
fn closed_room(x0: i32, side: i32) -> Vec<Wall> {
    let (a, b, c, d) = (p(x0, 0), p(x0 + side, 0), p(x0 + side, side), p(x0, side));
    [(a, b), (b, c), (c, d), (d, a)]
        .into_iter()
        .map(|(a, b)| Wall::new(a, b, 20).unwrap_or_else(|_| bad("muro")))
        .collect()
}

/// A cadeia com muro: a 2 perde o lugar e, com o muro no meio, o caminho dela passa pelo centro de quem ficou, a mais de 1 m
/// do que ela andou. Quando ela recua por esse trecho, não pode parar nele.
#[test]
fn backing_off_in_a_chain_with_a_wall_keeps_to_the_limit() {
    let wall = Wall::new(p(1095, 904), p(3210, 746), 0).unwrap_or_else(|_| bad("muro"));
    let piece = |x, y, radius, side, lift| Body {
        radius,
        ..body(x, y, side, lift)
    };
    let go = |x, y, speed| Order::GoAlong {
        path: vec![p(x, y)],
        speed,
        jump: false,
    };
    let bodies = [
        (1, piece(1296, 1091, 188, 2, 3)),
        (2, piece(1115, 851, 24, 2, 1)),
        (3, piece(994, 979, 87, 1, 1)),
    ];
    let orders = [
        (1, go(-133, 1131, 1518)),
        (2, go(978, 902, 1165)),
        (3, go(1004, 910, 74)),
    ];
    let field = Field {
        walls: &[wall],
        ..Field::default()
    };
    let out = resolve_tick_full(&bodies.into(), &orders.into(), field);
    let far = walked(p(1115, 851), out.positions[&2]);
    // ela andou no máximo a ordem inteira, 147 cm
    let most = walked(p(1115, 851), p(978, 902)) + 100_000;
    assert!(far <= most, "{far} de {most}: {out:?}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// As escondidas numa sala fechada, sem poder encostar em ninguém do grupo, com passo de 0 ao maior que o motor
    /// aceita (1 km): o grupo termina no mesmo lugar, e barrado pelas mesmas peças, com elas andando, com elas paradas
    /// ou sem elas. Os números delas vêm antes ou depois dos do grupo.
    #[test]
    fn a_closed_room_of_hidden_changes_nothing(
        group in drawn(1200, 50..1500_i32, 2..9),
        hidden in drawn(900, prop_oneof![0..1500_i32, 0..=REACH_MAX], 1..12),
        before in any::<bool>(),
        (wx, wy, vx, vy) in (100..1100_i32, 100..1100_i32, -300..300_i32, -300..300_i32),
    ) {
        let mut walls = closed_room(5_000, 900);
        walls.push(Wall::new(p(wx, wy), p(wx + vx, wy + vy), 20).unwrap_or_else(|_| bad("muro")));
        let world = |hidden: &[Drawn], walk: bool| {
            let (mut bodies, mut orders) = (BTreeMap::new(), BTreeMap::new());
            put((&mut bodies, &mut orders), &walls, 100, 0, &group, true);
            let first = if before { 1 } else { 200 };
            put((&mut bodies, &mut orders), &walls, first, 5_000, hidden, walk);
            let field = Field { walls: &walls, difficult: &[], ground: None };
            let mut out = resolve_tick_full(&bodies, &orders, field);
            out.positions.retain(|id, _| (100..200).contains(id));
            out.hits.retain(|id, _| (100..200).contains(id));
            out.pushes.retain(|(id, _)| (100..200).contains(id));
            out.paths.retain(|id, _| (100..200).contains(id));
            out
        };
        let alone = world(&[], false);
        prop_assert_eq!(&world(&hidden, false), &alone, "paradas");
        prop_assert_eq!(&world(&hidden, true), &alone, "andando");
    }

    /// O fim do Tick, com qualquer mistura de ordens e passos até 1 km: ninguém de pé termina sobre outra, nem num muro,
    /// nem fora da sala; e quem terminou na própria reta (sem o assentamento a tirar dela) não atravessou muro nem peça
    /// do outro lado que ficou parada o Tick inteiro.
    #[test]
    fn the_end_of_the_tick_is_sound(
        list in drawn(1000, prop_oneof![50..1500_i32, 0..=REACH_MAX], 2..14),
        inner in prop::collection::vec((60..940_i32, 60..940_i32, -400..400_i32, -400..400_i32), 0..3),
    ) {
        let mut walls = closed_room(0, 1000);
        for (x, y, vx, vy) in inner {
            walls.push(Wall::new(p(x, y), p(x + vx, y + vy), 20).unwrap_or_else(|_| bad("muro")));
        }
        let (mut bodies, mut orders) = (BTreeMap::new(), BTreeMap::new());
        put((&mut bodies, &mut orders), &walls, 1, 0, &list, true);
        let field = Field { walls: &walls, difficult: &[], ground: None };
        let full = resolve_tick_full(&bodies, &orders, field);
        let out = full.positions;
        let shape = |q: Point, r: i32| Shape::circle(q, r).unwrap_or_else(|_| bad("forma"));
        for (id, b) in &bodies {
            let q = at(&out, *id);
            prop_assert!(check_path(b.radius, &[q, q], &walls, &[], &[]).is_ok(), "{} no muro: {:?}", id, q);
            prop_assert!((0..=1000).contains(&q.x()) && (0..=1000).contains(&q.y()), "{} fora: {:?}", id, q);
            for (other, o) in bodies.range(id + 1..) {
                prop_assert!(
                    !shape(q, b.radius).overlaps(shape(at(&out, *other), o.radius)),
                    "{} sobre {}: {:?}", id, other, out
                );
            }
            let Some(Order::GoTo { .. }) = orders.get(id) else {
                continue;
            };
            // só quem terminou onde o próprio passo a levou: o assentamento pode pôr a peça do outro lado de uma parada,
            // também sobre a própria reta
            if full.pushes.iter().any(|(pushed, _)| pushed == id) {
                continue;
            }
            // 2 cm a menos no raio: o que a peça parada na reta pode raspar pelo arredondamento
            let still: Vec<Shape> = bodies
                .iter()
                .filter(|(o, q)| *o != id && q.side != b.side && !orders.contains_key(o) && at(&out, **o) == bodies[*o].pos)
                .map(|(_, o)| shape(o.pos, o.radius))
                .collect();
            prop_assert!(
                check_path(b.radius - 2, &[b.pos, q], &walls, &still, &[]).is_ok(),
                "{} atravessou: {:?} a {:?}", id, b.pos, q
            );
        }
    }
}

/// Quem pararia sobre a aliada que não andou não vai para o lado dela: recua pelo próprio caminho até o último ponto a
/// 2 cm ou mais de encostar, mesmo que um lugar em volta fique mais perto. A aliada com ordem de ir aonde já está também
/// não andou. Se ela chegou ali neste Tick, aí sim a outra vai para o lado.
#[test]
fn who_would_stop_on_a_still_ally_steps_back() {
    // (raio da 1, raio da 2, começo da 2, destino da 2, onde recua, onde fica ao lado)
    let cases = [
        (1, 2, p(0, -52), p(2, 0), p(1, -5), p(4, 0)),
        (47, 5, p(22, -443), p(38, 11), p(36, -41), p(49, 21)),
    ];
    for (r1, r2, start, end, back, beside) in cases {
        let run = |from: Point, ordered: bool| {
            let one = Body {
                pos: from,
                radius: r1,
                ..body(0, 0, 0, 0)
            };
            let two = Body {
                pos: start,
                radius: r2,
                ..body(0, 0, 0, 0)
            };
            let go = |dest| Order::GoTo {
                dest,
                speed: 1000,
                jump: false,
            };
            let mut orders = BTreeMap::from([(2, go(end))]);
            if ordered {
                orders.insert(1, go(p(0, 0)));
            }
            let out = resolve_tick(
                &BTreeMap::from([(1, one), (2, two)]),
                &orders,
                Field::default(),
            );
            assert_eq!(at(&out, 1), p(0, 0));
            at(&out, 2)
        };
        assert_eq!((run(p(0, 0), false), run(p(0, 0), true)), (back, back));
        assert_eq!(run(p(-300, 0), true), beside);
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4_000, max_global_rejects: 40_000, ..ProptestConfig::default() })]

    /// Quem perde o lugar fica no livre mais perto de onde chegou, dos 16 em volta de quem ficou com ele. Todas do mesmo
    /// lado, para só o fim do Tick decidir: a 1 e a 2 chegam no último subpasso, e as outras não andam. O arredondamento
    /// para longe da vencedora vale até 2 cm em cada lugar.
    #[test]
    fn the_displaced_piece_takes_the_nearest_free_place(
        (x1, y1, x2, y2) in (-800..800i32, -800..800i32, -800..800i32, -800..800i32),
        (r1, r2) in (1..120i32, 1..120i32),
        (turn, part) in (0..360i32, 0..95i32),
        still in prop::collection::vec((-400..400i32, -400..400i32, 1..80i32), 0..8),
    ) {
        let with = |x, y, radius| Body { radius, ..body(x, y, 0, 0) };
        let far = |a: Point, b: Point| f64::from(a.x() - b.x()).hypot(f64::from(a.y() - b.y()));
        let gap = f64::from(r1 + r2);
        let (sin, cos) = f64::from(turn).to_radians().sin_cos();
        let off = gap * f64::from(part) / 100.0;
        // a 2 chega sobre a 1
        let end = p((off * cos) as i32, (off * sin) as i32);
        let mut bodies = BTreeMap::from([(1, with(x1, y1, r1)), (2, with(x2, y2, r2))]);
        // a 1 que já começa no destino não andou, e a regra é outra: `who_would_stop_on_a_still_ally_steps_back`
        prop_assume!((x1, y1) != (0, 0));
        prop_assume!(far(p(x1, y1), p(x2, y2)) >= gap);
        // com o começo da 2 sobre o lugar da 1, a 2 pode voltar a ele, e aí é a 1 que sai
        prop_assume!(far(p(0, 0), p(x2, y2)) >= gap);
        let clear = |bodies: &BTreeMap<u32, Body>, q: Point, r: i32, more: f64| {
            bodies.iter().all(|(&id, b)| id <= 2 || far(b.pos, q) >= f64::from(b.radius + r) + more)
        };
        for (id, &(x, y, r)) in (3..).zip(&still) {
            if clear(&bodies, p(x, y), r, 0.0) {
                bodies.insert(id, with(x, y, r));
            }
        }
        prop_assume!(clear(&bodies, p(0, 0), r1, 3.0) && clear(&bodies, end, r2, 3.0));
        let step = |from: Point, to: Point| {
            i32::try_from(walked(from, to).div_ceil(1000)).unwrap_or_else(|_| bad("passo"))
        };
        let go = |from, dest| Order::GoTo { dest, speed: step(from, dest), jump: false };
        let orders = BTreeMap::from([(1, go(p(x1, y1), p(0, 0))), (2, go(p(x2, y2), end))]);
        let out = resolve_tick(&bodies, &orders, Field::default());
        prop_assert_eq!(at(&out, 1), p(0, 0));
        let got = far(at(&out, 2), end);
        for k in 0..16 {
            let (sin, cos) = (f64::from(k) * std::f64::consts::PI / 8.0).sin_cos();
            let (x, y) = (((gap + 1.0) * cos).round() as i32, ((gap + 1.0) * sin).round() as i32);
            // com 2 cm de folga, o lugar que o motor confere, arredondado, cabe com certeza: longe das outras e a até
            // 1 m além do que ela andou
            let start = p(x2, y2);
            let near = far(p(x, y), start) <= far(end, start) + 98.0;
            if near && clear(&bodies, p(x, y), r2, 2.0) {
                prop_assert!(got <= far(p(x, y), end) + 3.0, "{k}: {out:?}");
            }
        }
    }

    /// O desvio põe a peça, em linha reta do começo do Tick, no máximo 1 m além do que ela andou, com bases de qualquer
    /// tamanho, muros e gente em volta. Quem não tem ordem não andou nada.
    #[test]
    fn the_place_is_at_most_a_meter_past_the_walk(
        list in prop::collection::vec(
            ((-900..900i32, -900..900i32), prop_oneof![1..60i32, 60..480i32], 0..2u32, 0..3u32,
             prop::option::weighted(0.8, (-150..150i32, -150..150i32, 0..900i32))),
            2..10,
        ),
        inner in prop::collection::vec((-500..500i32, -500..500i32, -400..400i32, -400..400i32), 0..4),
    ) {
        let walls: Vec<Wall> = inner
            .into_iter()
            .map(|(x, y, vx, vy)| Wall::new(p(x, y), p(x + vx, y + vy), 10).unwrap_or_else(|_| bad("muro")))
            .collect();
        let shape = |q: Point, r: i32| Shape::circle(q, r).unwrap_or_else(|_| bad("forma"));
        let (mut bodies, mut orders): (BTreeMap<u32, Body>, _) = (BTreeMap::new(), BTreeMap::new());
        for (id, ((x, y), radius, side, fah, order)) in (1..).zip(list) {
            let at = p(x, y);
            if check_path(radius, &[at, at], &walls, &[], &[]).is_err()
                || bodies.values().any(|b| shape(b.pos, b.radius).overlaps(shape(at, radius)))
            {
                continue;
            }
            bodies.insert(id, Body { radius, ..body(x, y, side, fah) });
            if let Some((x, y, speed)) = order {
                orders.insert(id, Order::GoTo { dest: p(x, y), speed, jump: false });
            }
        }
        let field = Field { walls: &walls, difficult: &[], ground: None };
        let out = resolve_tick(&bodies, &orders, field);
        for (id, b) in &bodies {
            let most = match orders.get(id) {
                Some(Order::GoTo { dest, speed, .. }) => {
                    walked(b.pos, *dest).min(u64::from(speed.unsigned_abs()) * 1000)
                }
                _ => 0,
            };
            let got = walked(b.pos, at(&out, *id));
            prop_assert!(got <= most + 100_000, "{} andou até {} e ficou a {}: {:?}", id, most, got, out);
        }
    }

    /// FAH igual: as duas ficam encostadas onde disputaram, na reta entre onde chegaram, cada uma a metade do que faltava.
    /// Trocar os números das duas não muda nada.
    #[test]
    fn an_even_dispute_gives_half_each(
        (x1, y1, x2, y2) in (-800..800i32, -800..800i32, -800..800i32, -800..800i32),
        (r1, r2) in (1..240i32, 1..240i32),
        (turn, part) in (0..360i32, 0..95i32),
    ) {
        let with = |x, y, radius, side| Body { radius, ..body(x, y, side, 100) };
        let far = |a: Point, b: Point| f64::from(a.x() - b.x()).hypot(f64::from(a.y() - b.y()));
        let gap = f64::from(r1 + r2);
        let (one, two) = (with(x1, y1, r1, 0), with(x2, y2, r2, 1));
        prop_assume!(far(one.pos, two.pos) >= gap);
        let (sin, cos) = f64::from(turn).to_radians().sin_cos();
        let off = gap * f64::from(part) / 100.0;
        let ends = [p(0, 0), p((off * cos) as i32, (off * sin) as i32)];
        let go = |b: Body, dest| Order::GoTo {
            dest,
            speed: i32::try_from(walked(b.pos, dest).div_ceil(1000)).unwrap_or_else(|_| bad("passo")),
            jump: false,
        };
        let run = |(i, j): (u32, u32)| {
            let bodies = BTreeMap::from([(i, one), (j, two)]);
            let orders = BTreeMap::from([(i, go(one, ends[0])), (j, go(two, ends[1]))]);
            let out = resolve_tick_full(&bodies, &orders, Field::default());
            ([at(&out.positions, i), at(&out.positions, j)], out.hits.is_empty())
        };
        let (got, arrived) = run((1, 2));
        prop_assert_eq!((got, arrived), run((2, 1)));
        // a que não andou não cede, e a que foi barrada no caminho por quem já tinha parado não disputou o lugar
        // com a metade de até 1 m, o lugar nunca fica longe demais do que cada uma andou
        let half = (gap - far(ends[0], ends[1])) / 2.0;
        if arrived && one.pos != ends[0] && two.pos != ends[1] && half <= 98.0 {
            for (q, end) in got.into_iter().zip(ends) {
                prop_assert!((far(q, end) - half).abs() <= 2.5, "{got:?} {ends:?} {half}");
            }
            let left = far(got[0], got[1]) - gap;
            prop_assert!((0.0..4.0).contains(&left), "{got:?} {left}");
        }
    }

    #[test]
    fn nobody_walks_more_than_the_step(
        x1 in -3000..3000i32, y1 in -3000..3000i32, x2 in -3000..3000i32, y2 in -3000..3000i32,
        s1 in 0..1500i32, s2 in 0..1500i32, approach in any::<bool>(),
    ) {
        let bodies = BTreeMap::from([(1, body(x1, y1, 0, 100)), (2, body(x2, y2, 1, 100))]);
        let o1 = if approach { Order::Approach { target: 2, speed: s1, jump: false  } } else { Order::GoTo { dest: p(x2, y1), speed: s1, jump: false  } };
        let orders = BTreeMap::from([(1, o1), (2, Order::GoTo { dest: p(x1, y2), speed: s2, jump: false  })]);
        let full = resolve_tick_full(&bodies, &orders, Field::default());
        let out = full.positions;
        // sem disputa de lugar, ninguém anda mais que o passo (com 1 cm de folga por componente)
        let a = at(&out, 1);
        let b = at(&out, 2);
        let s = |q| Shape::circle(q, 25).unwrap_or_else(|_| bad("forma"));
        if full.pushes.is_empty() {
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
            0 => Order::GoTo { dest, speed, jump: false  },
            1 => Order::Approach { target, speed, jump: false  },
            _ => Order::Follow { target, speed },
        };
        let run = |a: u32, b: u32| {
            let bodies = BTreeMap::from([(a, body(x1, y1, 0, f1)), (b, body(x2, y2, 1, f2))]);
            let orders = BTreeMap::from([
                (a, order(b, p(x2, y2), s1)),
                (b, Order::GoTo { dest: p(x1, y1), speed: s2, jump: false  }),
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
        let field = Field { walls: &walls, difficult: &[], ground: None };
        let clear = |q: Point| check_path(25, &[q, q], &walls, &[], &[]).is_ok();
        prop_assume!(clear(p(x1, y1)) && clear(p(x2, y2)));
        let bodies = BTreeMap::from([(1, body(x1, y1, 0, f1)), (2, body(x2, y2, 1, f2))]);
        let orders = BTreeMap::from([
            (1, Order::GoTo { dest: p(x2, y2), speed: s1, jump: false  }),
            (2, Order::GoTo { dest: p(x1, y1), speed: s2, jump: false  }),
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
                0 => Order::GoTo { dest: p(0, 0), speed: *speed, jump: false  },
                1 => Order::Approach { target, speed: *speed, jump: false  },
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

    #[test]
    fn the_order_of_the_ids_does_not_matter_on_a_path(
        x1 in -1500..1500i32, y1 in -1500..1500i32, x2 in -1500..1500i32, y2 in -1500..1500i32,
        vx in -1500..1500i32, vy in -1500..1500i32,
        s1 in 0..1500i32, s2 in 0..1500i32, f1 in 0..3u32, f2 in 0..3u32, kind in 0..3u8,
    ) {
        // com caminhos de duas pernas, trocar os números das peças troca só os números no resultado
        let run = |a: u32, b: u32| {
            let bodies = BTreeMap::from([(a, body(x1, y1, 0, f1)), (b, body(x2, y2, 1, f2))]);
            let first = match kind {
                0 => along(&[(vx, vy), (x2, y2)], s1),
                1 => Order::Approach { target: b, speed: s1, jump: false  },
                _ => Order::Follow { target: b, speed: s1 },
            };
            let orders = BTreeMap::from([(a, first), (b, along(&[(vy, vx), (x1, y1)], s2))]);
            let out = resolve_tick(&bodies, &orders, Field::default());
            (at(&out, a), at(&out, b))
        };
        prop_assert_eq!(run(1, 2), run(2, 1));
    }

    #[test]
    fn a_path_of_one_point_is_go_to(
        x1 in -1500..1500i32, y1 in -1500..1500i32, x2 in -1500..1500i32, y2 in -1500..1500i32,
        dx in -1500..1500i32, dy in -1500..1500i32, wx in -800..800i32, wy in -800..800i32,
        s1 in 0..1500i32, s2 in 0..1500i32, kind in 0..3u8,
    ) {
        let walls = [Wall::new(p(wx, wy), p(wx + 300, wy + 100), 20).unwrap_or_else(|_| bad("muro"))];
        let mud = vec![vec![p(wy, wx), p(wy + 400, wx), p(wy + 400, wx + 300), p(wy, wx + 300)]];
        let field = Field { walls: &walls, difficult: &mud, ground: None };
        let bodies = BTreeMap::from([(1, body(x1, y1, 0, 100)), (2, body(x2, y2, 1, 100))]);
        let second = match kind {
            0 => Order::GoTo { dest: p(x1, y1), speed: s2, jump: false  },
            1 => Order::Approach { target: 1, speed: s2, jump: false  },
            _ => Order::Follow { target: 1, speed: s2 },
        };
        let a = BTreeMap::from([(1, Order::GoTo { dest: p(dx, dy), speed: s1, jump: false  }), (2, second.clone())]);
        let b = BTreeMap::from([(1, Order::GoAlong { path: vec![p(dx, dy)], speed: s1, jump: false  }), (2, second)]);
        prop_assert_eq!(resolve_tick(&bodies, &a, field), resolve_tick(&bodies, &b, field));
    }

    #[test]
    fn nobody_ends_inside_a_wall_on_a_path(
        x1 in -1500..1500i32, y1 in -1500..1500i32, x2 in -1500..1500i32, y2 in -1500..1500i32,
        vx in -1500..1500i32, vy in -1500..1500i32,
        wx in -800..800i32, wy in -800..800i32, wl in 0..1500i32, vertical in any::<bool>(),
        s1 in 0..2500i32, s2 in 0..2500i32, f1 in 0..3u32, f2 in 0..3u32,
    ) {
        let (a, b) = if vertical { (p(wx, wy), p(wx, wy + wl)) } else { (p(wx, wy), p(wx + wl, wy)) };
        let walls = [Wall::new(a, b, 20).unwrap_or_else(|_| bad("muro"))];
        let field = Field { walls: &walls, difficult: &[], ground: None };
        let clear = |q: Point| check_path(25, &[q, q], &walls, &[], &[]).is_ok();
        prop_assume!(clear(p(x1, y1)) && clear(p(x2, y2)));
        let bodies = BTreeMap::from([(1, body(x1, y1, 0, f1)), (2, body(x2, y2, 1, f2))]);
        let orders = BTreeMap::from([
            (1, along(&[(vx, vy), (x2, y2)], s1)),
            (2, along(&[(vy, vx), (x1, y1)], s2)),
        ]);
        let out = resolve_tick(&bodies, &orders, field);
        prop_assert!(clear(at(&out, 1)), "{:?}", at(&out, 1));
        prop_assert!(clear(at(&out, 2)), "{:?}", at(&out, 2));
        let s = |q| Shape::circle(q, 25).unwrap_or_else(|_| bad("forma"));
        if !s(p(x1, y1)).overlaps(s(p(x2, y2))) {
            prop_assert!(!s(at(&out, 1)).overlaps(s(at(&out, 2))), "{:?}", out);
        }
    }
}

/// Quem vai de encontro, com `reach` de alcance.
fn seeker(pos: Point, radius: i32, reach: i32) -> Body {
    Body {
        radius,
        reach,
        ..body(pos.x(), pos.y(), 0, 0)
    }
}

fn approach(target: u32, speed: i32) -> Order {
    Order::Approach {
        target,
        speed,
        jump: false,
    }
}

/// O alvo está no alcance, pela conta exata da régua.
fn reached(a: &Body, at: Point, b: &Body, to: Point) -> bool {
    let shape = |q, r| Shape::circle(q, r).unwrap_or_else(|_| bad("forma"));
    let (x, y) = (shape(at, a.radius), shape(to, b.radius));
    assert!(!x.overlaps(y), "{at:?} sobre {to:?}");
    x.within(y, a.reach).unwrap_or(false)
}

/// Rente a um muro, a peça para antes do alcance e dali a reta até o alvo já bate no muro: a ordem não se completa
/// (CONTRACTS, `tick`). É o caso medido, a 4,19 cm.
#[test]
fn the_approach_along_a_wall_may_not_arrive() {
    let walls = [Wall::new(p(1940, 2480), p(2060, 1520), 10).unwrap_or_else(|_| bad("muro"))];
    let field = Field {
        walls: &walls,
        ..Field::default()
    };
    let target = p(1960, 2401);
    let mut at = p(1894, 2983);
    for _ in 0..6 {
        let bodies = BTreeMap::from([(1, seeker(at, 5, 10)), (2, seeker(target, 5, 10))]);
        at = resolve_tick(&bodies, &BTreeMap::from([(1, approach(2, 250))]), field)[&1];
    }
    let gap = f64::from(at.x() - target.x()).hypot(f64::from(at.y() - target.y())) - 20.0;
    assert!((4.18..4.20).contains(&gap), "{at:?} {gap}");
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// Ir de encontro com passo de sobra e nada no caminho termina dentro do alcance, sem invadir o alvo, a menos de 3 cm
    /// da borda do alcance e sem passar do passo. Vale para um alvo parado, para as duas que se procuram, e para quem já
    /// começa fora por até 2 cm. Com passo curto, a peça anda o passo.
    #[test]
    fn the_approach_ends_within_reach(
        (x, y) in (-900..900_i32, -900..900_i32),
        near in any::<bool>(),
        (ra, rb) in (1..100_i32, 1..100_i32),
        reach in 4..200_i32,
        both in prop::option::of(1..1500_i32),
        short in 0..900_i32,
    ) {
        let full = f64::from(ra + rb + reach);
        let len = f64::from(x).hypot(f64::from(y)).max(1.0);
        let scale = if near { (full + 2.0) / len } else { 1.0 };
        #[allow(clippy::cast_possible_truncation)]
        let start = p((f64::from(x) * scale) as i32, (f64::from(y) * scale) as i32);
        let far = |q: Point, t: Point| f64::from(q.x() - t.x()).hypot(f64::from(q.y() - t.y()));
        prop_assume!(far(start, p(0, 0)) > full);
        let (a, b) = (seeker(start, ra, reach), seeker(p(0, 0), rb, reach));
        let bodies = BTreeMap::from([(1, a), (2, b)]);
        let mut orders = BTreeMap::from([(1, approach(2, 1500))]);
        orders.extend(both.map(|speed| (2, approach(1, speed))));
        let out = resolve_tick(&bodies, &orders, Field::default());
        let (q, t) = (at(&out, 1), at(&out, 2));
        prop_assert!(reached(&a, q, &b, t), "{:?} {:?}", q, t);
        prop_assert!(far(q, t) > full - 3.0, "{:?} {:?}", q, t);
        let out = resolve_tick(&bodies, &BTreeMap::from([(1, approach(2, short))]), Field::default());
        let q = at(&out, 1);
        prop_assert!(walked(start, q) <= u64::from(short.unsigned_abs()) * 1000);
        let missing = far(start, p(0, 0)) - full;
        prop_assert!(reached(&a, q, &b, p(0, 0)) || f64::from(short) < missing + 2.0, "{:?} {}", q, missing);
    }

    /// Duas que se procuram com alcance de 1 a 3 cm: o ponto inteiro pode pular do lado de fora para cima da outra. Param
    /// antes, e o assentamento não precisa tirar ninguém do lugar.
    #[test]
    fn the_short_approach_does_not_run_over(
        (x, y) in (-900..900_i32, -900..900_i32),
        reach in 1..4_i32,
        (sa, sb) in (1..1500_i32, 1..1500_i32),
    ) {
        prop_assume!(x * x + y * y > 60 * 60);
        let bodies = BTreeMap::from([(1, seeker(p(x, y), 25, reach)), (2, seeker(p(0, 0), 25, reach))]);
        let orders = BTreeMap::from([(1, approach(2, sa)), (2, approach(1, sb))]);
        let out = resolve_tick_full(&bodies, &orders, Field::default());
        prop_assert!(out.pushes.is_empty(), "{:?}", out);
    }
}

/// A aliada de pé deixa passar, também a que barra o caminho até o alvo; a que a ordem mira faz parar, como sempre.
#[test]
fn the_standing_ally_lets_pass() {
    let run = |order: Order, others: &[Body]| {
        let me = body(0, 0, 0, 0);
        let bodies = (1..).zip([&[me], others].concat()).collect();
        let out = resolve_tick_full(&bodies, &BTreeMap::from([(1, order)]), Field::default());
        (at(&out.positions, 1), out.hits)
    };
    let to = |x: i32| Order::GoTo {
        dest: p(x, 0),
        speed: 600,
        jump: false,
    };
    let friend = body(200, 0, 0, 0);
    let foe = body(500, 0, 1, 0);
    assert_eq!(run(to(400), &[friend]), (p(400, 0), BTreeMap::new()));
    // sobre ela, recua até 2 cm de encostar; encostada, fica
    assert_eq!(run(to(200), &[friend]), (p(148, 0), BTreeMap::new()));
    assert_eq!(run(to(249), &[friend]), (p(148, 0), BTreeMap::new()));
    assert_eq!(run(to(250), &[friend]), (p(250, 0), BTreeMap::new()));
    assert_eq!(run(approach(3, 600), &[friend, foe]).0, p(350, 0));
    // o alvo aliado
    assert_eq!(run(approach(2, 600), &[friend]).0, p(50, 0));
    let (end, hits) = run(
        Order::Follow {
            target: 2,
            speed: 600,
        },
        &[friend],
    );
    assert_eq!((end, hits), (p(148, 0), BTreeMap::from([(1, 2)])));
    // a inimiga barra em cima da aliada: o recuo é até antes da aliada
    let close = body(260, 0, 1, 0);
    assert_eq!(run(to(600), &[friend, close]).0, p(148, 0));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// Uma peça entre aliadas e inimigas paradas, também coladas nela no começo, com um muro: termina no próprio caminho, sem passar do passo, livre de
    /// todas, sem atravessar inimiga nem muro; e, se não chegou aonde o passo dava, algo a impede de estar ali. As outras
    /// não saem do lugar.
    #[test]
    fn crossing_allies_ends_on_the_own_path(
        others in prop::collection::vec((30..600_i32, -60..60_i32, 1..60_i32, 0..3_u32), 1..9),
        (dx, dy) in (50..600_i32, -60..60_i32),
        speed in 0..900_i32,
        (wx, wy, vx, vy) in (30..600_i32, -300..300_i32, -100..100_i32, -100..100_i32),
    ) {
        let shape = |q: Point, r: i32| Shape::circle(q, r).unwrap_or_else(|_| bad("forma"));
        let walls = [Wall::new(p(wx, wy), p(wx + vx, wy + vy), 10).unwrap_or_else(|_| bad("muro"))];
        let start = p(0, 0);
        prop_assume!(check_path(25, &[start, start], &walls, &[], &[]).is_ok());
        let mut bodies = BTreeMap::from([(1, body(0, 0, 0, 0))]);
        for (id, &(x, y, radius, side)) in (2..).zip(&others) {
            let b = Body { radius, ..body(x, y, u32::from(side == 0), 0) };
            if !bodies.values().any(|o| shape(o.pos, o.radius).overlaps(shape(b.pos, b.radius))) {
                bodies.insert(id, b);
            }
        }
        let field = Field { walls: &walls, ..Field::default() };
        let dest = p(dx, dy);
        let go = Order::GoTo { dest, speed, jump: false };
        let out = resolve_tick(&bodies, &BTreeMap::from([(1, go.clone())]), field);
        let q = at(&out, 1);
        let near = |q: Point, r: i32| bodies.iter().any(|(&id, b)| id != 1 && shape(b.pos, b.radius).overlaps(shape(q, r)));
        prop_assert!(!near(q, 25), "{:?}", q);
        prop_assert!(bodies.iter().all(|(id, b)| *id == 1 || at(&out, *id) == b.pos));
        prop_assert!(walked(start, q) <= u64::from(speed.unsigned_abs()) * 1000);
        let cross = i64::from(dx) * i64::from(q.y()) - i64::from(dy) * i64::from(q.x());
        prop_assert!(cross.pow(2) <= 2 * (i64::from(dx).pow(2) + i64::from(dy).pow(2)), "{:?}", q);
        let foes: Vec<Shape> = bodies.values().filter(|b| b.side == 1).map(|b| shape(b.pos, b.radius)).collect();
        prop_assert!(check_path(23, &[start, q], &walls, &foes, &[]).is_ok(), "{:?}", q);
        // sem as aliadas ela iria até ali; se o lugar está livre de todas, é onde ela para
        let alone: BTreeMap<u32, Body> = bodies.iter().filter(|(id, b)| **id == 1 || b.side == 1).map(|(&i, &b)| (i, b)).collect();
        let far = at(&resolve_tick(&alone, &BTreeMap::from([(1, go)]), field), 1);
        prop_assert_eq!(q == far, !near(far, 25), "{:?} {:?}", q, far);
    }
}
