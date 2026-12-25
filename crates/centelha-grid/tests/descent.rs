//! R78 (GitLab 193): descer rampa pela inclinação. Até 45°, cada centímetro descido devolve 0,25 cm de passo, com
//! o ganho de cada pedaço em no máximo 0,25 × o comprimento; de 45° a 52°, teste de Equilíbrio com Dificuldade 5;
//! de 52° a 60°, Dificuldade 10 (o ganho fica no de 45°); acima de 60°, paredão.

use std::collections::BTreeMap;

use proptest::prelude::*;

use centelha_grid::Point;
use centelha_grid::geometry::length_millis;
use centelha_grid::ground::{
    ClimbRefusal, DESCENT_DIFFICULTY_HIGH, DESCENT_DIFFICULTY_LOW, DESCENT_TEST_CM_PER_M,
    DescentCheck, Ground, GroundLevel, Slope, Support,
};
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

/// Um patamar à altura `drop` de x -200 a 100 e uma rampa de 4 m no plano que desce dele até o chão, de x 100 a
/// 500: a inclinação é `drop` / 4 cm por metro.
fn slope(drop: i32) -> Ground {
    Ground::new(vec![
        GroundLevel::new(rect(-200, 0, 100, 200), Slope::Flat(drop)),
        ramp_x(100, 500, drop, 0),
    ])
}

const DOWN: [(i32, i32); 2] = [(0, 100), (600, 100)];

fn path(pts: &[(i32, i32)]) -> Vec<Point> {
    pts.iter().map(|&(x, y)| p(x, y)).collect()
}

fn walk(g: &Ground, support: Support, from: (i32, i32), to: (i32, i32), speed: i32) -> Point {
    let b = Body {
        pos: p(from.0, from.1),
        radius: 25,
        side: 0,
        standing: true,
        overhead_lift: 100,
        reach: 100,
        height: 170,
        support,
        swarm: None,
    };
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

fn check(difficulty: u8) -> Vec<DescentCheck> {
    vec![DescentCheck {
        segment: 0,
        entry: p(100, 100),
        difficulty,
    }]
}

#[test]
fn the_constants_are_the_ones_of_the_book() {
    assert_eq!(DESCENT_TEST_CM_PER_M, 128);
    assert_eq!(DESCENT_DIFFICULTY_LOW, 5);
    assert_eq!(DESCENT_DIFFICULTY_HIGH, 10);
}

#[test]
fn going_down_gives_back_a_quarter_of_the_height() {
    // 4 m no plano descendo 2 m (27°): o ganho é 50 cm, e o caminho de 6 m custa 5,5 m
    let g = slope(200);
    let down = path(&DOWN);
    assert_eq!(g.descent_gain(&down), 50_000);
    assert_eq!(g.climb_cost(Support::Biped, &down), 0);
    assert!(g.descent_checks(&down).is_empty());
    assert_eq!(walk(&g, Support::Biped, DOWN[0], DOWN[1], 550), p(600, 100));
    assert_ne!(walk(&g, Support::Biped, DOWN[0], DOWN[1], 549), p(600, 100));
    // o quadrúpede ganha o mesmo
    assert_eq!(
        walk(&g, Support::Quadruped, DOWN[0], DOWN[1], 550),
        p(600, 100)
    );
    // a subida não muda: 6 m mais 2 × 2 m
    let up = path(&[DOWN[1], DOWN[0]]);
    assert_eq!(g.descent_gain(&up), 0);
    assert_eq!(g.climb_cost(Support::Biped, &up), 400_000);
    assert_eq!(walk(&g, Support::Biped, DOWN[1], DOWN[0], 1000), p(0, 100));
    assert_ne!(walk(&g, Support::Biped, DOWN[1], DOWN[0], 999), p(0, 100));
}

#[test]
fn forty_five_degrees_is_the_edge_without_a_test() {
    // 4 m descendo 4 m: o ganho é 1 m, sem teste
    let g = slope(400);
    let down = path(&DOWN);
    assert_eq!(g.descent_gain(&down), 100_000);
    assert!(g.descent_checks(&down).is_empty());
    assert_eq!(walk(&g, Support::Biped, DOWN[0], DOWN[1], 500), p(600, 100));
    assert_ne!(walk(&g, Support::Biped, DOWN[0], DOWN[1], 499), p(600, 100));
    // 101 cm por metro: o teste de Dificuldade 5, e o ganho fica no de 45°
    let g = slope(404);
    assert_eq!(g.descent_gain(&down), 100_000);
    assert_eq!(g.descent_checks(&down), check(5));
    assert_eq!(walk(&g, Support::Biped, DOWN[0], DOWN[1], 500), p(600, 100));
}

#[test]
fn fifty_two_and_sixty_degrees_are_the_other_edges() {
    let down = path(&DOWN);
    // 128 cm por metro (52,0°) ainda é Dificuldade 5; 129, Dificuldade 10
    assert_eq!(slope(512).descent_checks(&down), check(5));
    assert_eq!(slope(516).descent_checks(&down), check(10));
    // 173 cm por metro (abaixo de √3) ainda é rampa, com Dificuldade 10 e o ganho de 45°
    let g = slope(692);
    assert_eq!(g.check_climb(170, &down), Ok(()));
    assert_eq!(g.descent_checks(&down), check(10));
    assert_eq!(g.descent_gain(&down), 100_000);
    assert_eq!(walk(&g, Support::Biped, DOWN[0], DOWN[1], 500), p(600, 100));
    // 174 cm por metro (acima de √3) é paredão: desce escalando ou aterrissa
    let g = slope(696);
    assert_eq!(
        g.check_climb(170, &down),
        Err(ClimbRefusal {
            segment: 0,
            rise: -174,
            steep: true
        })
    );
    assert!(g.descent_checks(&down).is_empty());
    assert_eq!(
        walk(&g, Support::Biped, DOWN[0], DOWN[1], 1000),
        p(100, 100)
    );
}

#[test]
fn one_test_for_each_stretch_of_ramp() {
    // o caminho que vira no meio da rampa continua no mesmo trecho: um teste só
    let g = slope(516);
    let bent = path(&[(0, 100), (300, 120), (600, 100)]);
    let checks = g.descent_checks(&bent);
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert_eq!(checks[0].segment, 0);
    // a maior Dificuldade do trecho vale: entra a menos de 52° e termina acima
    let g = Ground::new(vec![
        GroundLevel::new(rect(-200, 0, 100, 200), Slope::Flat(520)),
        ramp_x(100, 500, 520, 0),
    ]);
    let gentle_then_steep = path(&[(0, 100), (200, 180), (600, 170)]);
    let checks = g.descent_checks(&gentle_then_steep);
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert_eq!(checks[0].difficulty, 10);
    // duas rampas com chão plano no meio: dois testes, cada um na sua entrada
    let two = Ground::new(vec![
        GroundLevel::new(rect(-200, 0, 100, 200), Slope::Flat(900)),
        ramp_x(100, 400, 900, 450),
        GroundLevel::new(rect(400, 0, 600, 200), Slope::Flat(450)),
        ramp_x(600, 900, 450, 0),
    ]);
    let long = path(&[(0, 100), (1000, 100)]);
    let checks = two.descent_checks(&long);
    assert_eq!(
        checks,
        vec![
            DescentCheck {
                segment: 0,
                entry: p(100, 100),
                difficulty: 10
            },
            DescentCheck {
                segment: 0,
                entry: p(600, 100),
                difficulty: 10
            },
        ]
    );
    // a maior Dificuldade fica, mesmo quando o pedaço mais íngreme vem primeiro
    let steep_then_gentle = path(&[(0, 100), (300, 102), (450, 180)]);
    let checks = g.descent_checks(&steep_then_gentle);
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert_eq!(checks[0].difficulty, 10);
    // um pedaço brando no meio da mesma rampa encerra o trecho: o caminho que desce, cruza de través e volta a
    // descer pede dois testes
    let zigzag = path(&[(0, 50), (200, 50), (200, 150), (450, 150)]);
    let checks = g.descent_checks(&zigzag);
    assert_eq!(checks.len(), 2, "{checks:?}");
    assert_eq!((checks[0].segment, checks[1].segment), (0, 2));
    assert_eq!(checks[1].entry, p(200, 150));
    // duas rampas encostadas, sem chão plano no meio: dois testes
    let joined = Ground::new(vec![
        GroundLevel::new(rect(-200, 0, 100, 200), Slope::Flat(900)),
        ramp_x(100, 400, 900, 450),
        ramp_x(400, 700, 450, 0),
    ]);
    let checks = joined.descent_checks(&path(&[(0, 100), (800, 100)]));
    assert_eq!(checks.len(), 2, "{checks:?}");
    assert_eq!(checks[1].entry, p(400, 100));
    // a entrada é o primeiro ponto inteiro andado na rampa: na diagonal, a reta do começo passa a borda x = 100 um
    // pouco depois do milésimo de baixo, e o ponto fica em x = 100
    let checks = g.descent_checks(&path(&[(0, 50), (600, 150)]));
    assert_eq!(checks.len(), 1, "{checks:?}");
    assert_eq!(checks[0].entry, p(100, 66));
    // de través na mesma rampa a inclinação andada é zero: nada
    assert!(g.descent_checks(&path(&[(300, 10), (300, 190)])).is_empty());
    assert_eq!(g.descent_gain(&path(&[(300, 10), (300, 190)])), 0);
    // sem chão, nada
    assert!(Ground::default().descent_checks(&long).is_empty());
    assert_eq!(Ground::default().descent_gain(&long), 0);
}

#[test]
fn a_step_down_gives_nothing_back() {
    let g = Ground::new(vec![GroundLevel::new(
        rect(-200, 0, 100, 200),
        Slope::Flat(150),
    )]);
    let down = path(&DOWN);
    assert_eq!(g.descent_gain(&down), 0);
    assert!(g.descent_checks(&down).is_empty());
}

fn ramp() -> impl Strategy<Value = GroundLevel> {
    (
        0_i32..300,
        50_i32..400,
        0_i32..2,
        -800_i32..800,
        any::<bool>(),
    )
        .prop_map(|(x0, len, axis, dz, up)| {
            let (z0, z1) = if up { (0, dz) } else { (dz.abs(), 0) };
            if axis == 0 {
                ramp_x(x0, x0 + len, z0, z1)
            } else {
                GroundLevel::new(
                    rect(0, x0, 200, x0 + len),
                    Slope::Ramp {
                        from: p(100, x0),
                        z_from: z0,
                        to: p(100, x0 + len),
                        z_to: z1,
                    },
                )
            }
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    // o ganho nunca passa de 0,25 × o comprimento, e o caminho de volta, subindo, não ganha nada onde o de ida
    // ganhou (o mesmo chão, só rampas)
    #[test]
    fn the_gain_is_at_most_a_quarter_of_the_length(
        levels in prop::collection::vec(ramp(), 1..4),
        pts in prop::collection::vec((-50_i32..700, -50_i32..700), 2..5),
    ) {
        let g = Ground::new(levels);
        let pts: Vec<Point> = pts.iter().map(|&(x, y)| p(x, y)).collect();
        let len: u64 = pts.windows(2).map(|w| length_millis(w[1].x() - w[0].x(), w[1].y() - w[0].y())).sum();
        let gain = g.descent_gain(&pts);
        prop_assert!(gain <= len / 4, "{gain} {len}");
        for c in g.descent_checks(&pts) {
            prop_assert!(c.difficulty == 5 || c.difficulty == 10);
        }
    }
}
