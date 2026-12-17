//! CB10 (R74, R75): subir custa passo. Cada centímetro subido custa `k` centímetros (2 para o bípede e para
//! `outro`, 1,5 para o quadrúpede), no degrau e na rampa; descer não custa nada; a rampa mais íngreme que 45° na
//! direção andada é paredão, para todos.

use std::collections::BTreeMap;

use centelha_grid::Point;
use centelha_grid::ground::{ClimbRefusal, Ground, GroundLevel, Slope, Support};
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
    }
}

fn walk(g: &Ground, support: Support, from: (i32, i32), to: (i32, i32), speed: i32) -> Point {
    let bodies = BTreeMap::from([(1, body(from.0, from.1, support))]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(to.0, to.1),
            speed,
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
    // 150 cm em 1 m: paredão subindo e descendo, para todos
    let g = Ground::new(vec![ramp_x(100, 200, 0, 150)]);
    assert_eq!(
        g.check_climb(170, &[p(0, 100), p(300, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 150,
            steep: true
        })
    );
    assert_eq!(
        g.check_climb(1000, &[p(300, 100), p(0, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: -150,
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
    let end = walk(&g, Support::Quadruped, (0, 100), (800, 100), 900);
    assert!(
        end.x() <= 400 && end.x() > 380,
        "parou no pé do paredão: {end:?}"
    );
}
