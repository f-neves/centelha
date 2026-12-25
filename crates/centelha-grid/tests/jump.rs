//! R73 (A4): saltar para baixo. A peça que declara o salto passa pela primeira descida do caminho maior que a
//! dela, numa divisa, pousa no primeiro ponto inteiro do nível de baixo e para ali. O Grid só mede (a beira, o
//! pouso e a altura); o Aterrissar, o fator do Tamanho, o dano e o estado Caído são do motor de regras.

use std::collections::BTreeMap;

use proptest::prelude::*;

use centelha_grid::Point;
use centelha_grid::geometry::length_millis;
use centelha_grid::ground::{ClimbRefusal, Ground, GroundLevel, JumpDown, Slope, Support};
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, TickOutcome, resolve_tick, resolve_tick_full};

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

/// Uma plataforma de 3 m, de x 0 a 400 (a borda é dela), sobre o chão 0.
fn platform() -> Ground {
    Ground::new(vec![flat(rect(0, -200, 400, 200), 300)])
}

fn body(x: i32, y: i32) -> Body {
    Body {
        pos: p(x, y),
        radius: 25,
        side: 0,
        standing: true,
        overhead_lift: 100,
        reach: 100,
        height: 170,
        support: Support::Biped,
        swarm: None,
    }
}

fn field(g: &Ground) -> Field<'_> {
    Field {
        walls: &[],
        difficult: &[],
        ground: Some(g),
    }
}

fn go(g: &Ground, from: (i32, i32), to: (i32, i32), speed: i32, jump: bool) -> TickOutcome {
    let bodies = BTreeMap::from([(1, body(from.0, from.1))]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(to.0, to.1),
            speed,
            jump,
        },
    )]);
    resolve_tick_full(&bodies, &orders, field(g))
}

#[test]
fn without_the_jump_the_drop_is_refused_as_before() {
    let g = platform();
    let out = go(&g, (200, 0), (600, 0), 1000, false);
    assert_eq!(out.positions[&1], p(400, 0), "para na beira");
    assert!(out.drops.is_empty());
    // o mesmo que o resolve_tick
    let bodies = BTreeMap::from([(1, body(200, 0))]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(600, 0),
            speed: 1000,
            jump: false,
        },
    )]);
    assert_eq!(resolve_tick(&bodies, &orders, field(&g)), out.positions);
    assert_eq!(
        g.check_climb(170, &[p(200, 0), p(600, 0)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: -300,
            steep: false
        })
    );
}

#[test]
fn the_jump_lands_on_the_first_whole_point_below_and_ends_the_tick() {
    let g = platform();
    let leap = JumpDown {
        segment: 0,
        edge: p(400, 0),
        land: p(401, 0),
        height: 300,
    };
    // com passo para ir a 600, a peça pousa em 401 e para: o salto encerra o Tick
    let out = go(&g, (200, 0), (600, 0), 1000, true);
    assert_eq!(out.positions[&1], p(401, 0));
    assert_eq!(out.drops.get(&1), Some(&leap));
    assert_eq!(
        g.check_climb_jump(170, &[p(200, 0), p(600, 0)]),
        Ok(Some(leap))
    );
    // a altura é a do fall_height: do chão de cima na divisa ao pouso
    assert_eq!(g.fall_height(300, leap.land), leap.height);
    assert_eq!(g.floor_at(leap.land), 0);
    // na diagonal (400, 100): a divisa é na metade exata, mas o trecho mede 412.311 milésimos (para cima), e a
    // metade arredondada fica um pouco antes dela; x passa de 400 quando y já é 50
    let leap = JumpDown {
        segment: 0,
        edge: p(399, 49),
        land: p(401, 50),
        height: 300,
    };
    let out = go(&g, (200, 0), (600, 100), 1000, true);
    assert_eq!(out.positions[&1], p(401, 50));
    assert_eq!(out.drops.get(&1), Some(&leap));
    assert_eq!(
        g.check_climb_jump(170, &[p(200, 0), p(600, 100)]),
        Ok(Some(leap))
    );
}

#[test]
fn the_jump_costs_only_the_plane() {
    // de 200 a 401: 201 cm de passo, sem nada pela descida de 3 m
    let g = platform();
    let out = go(&g, (200, 0), (600, 0), 201, true);
    assert_eq!(out.positions[&1], p(401, 0));
    assert_eq!(out.drops.len(), 1);
    // sem passo para o pouso, não salta: para na beira, como sem o salto
    let out = go(&g, (200, 0), (600, 0), 200, true);
    assert_eq!(out.positions[&1], p(400, 0));
    assert!(out.drops.is_empty());
    let out = go(&g, (200, 0), (600, 0), 150, true);
    assert_eq!(out.positions[&1], p(350, 0));
    assert!(out.drops.is_empty());
}

#[test]
fn the_landing_is_after_the_edge_along_the_order() {
    // a borda corre em diagonal (3 para 1): o ponto arredondado da divisa exata, (−4, 11), já cai embaixo, mas
    // fica no milésimo da divisa; o pouso é o primeiro ponto depois dela, (−5, 11)
    let g = Ground::new(vec![flat(
        vec![p(1197, 411), p(-1203, -389), p(397, -1189)],
        300,
    )]);
    let d = g.check_climb_jump(170, &[p(6, 11), p(-60, 7)]);
    assert_eq!(d.map(|d| d.map(|d| d.land)), Ok(Some(p(-5, 11))));
    let out = go(&g, (6, 11), (-60, 7), 1000, true);
    assert_eq!(out.positions[&1], p(-5, 11));
    assert_eq!(d.ok().flatten().as_ref(), out.drops.get(&1));
}

#[test]
fn a_descent_within_the_walk_is_not_a_jump() {
    // 1 m desce andando (até 2 m para 170 cm): o salto declarado não muda nada
    let g = Ground::new(vec![flat(rect(0, -200, 400, 200), 100)]);
    let out = go(&g, (200, 0), (600, 0), 1000, true);
    assert_eq!(out.positions[&1], p(600, 0));
    assert!(out.drops.is_empty());
    assert_eq!(g.check_climb_jump(170, &[p(200, 0), p(600, 0)]), Ok(None));
}

#[test]
fn climbing_and_the_steep_ramp_are_not_jumps() {
    // subir os 3 m: a recusa de sempre, com o salto ou sem
    let g = platform();
    for jump in [false, true] {
        let out = go(&g, (600, 0), (200, 0), 1000, jump);
        assert_eq!(out.positions[&1], p(401, 0));
        assert!(out.drops.is_empty());
    }
    assert_eq!(
        g.check_climb_jump(170, &[p(600, 0), p(200, 0)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 300,
            steep: false
        })
    );
    // a rampa que desce 3 m em 1 m é paredão: continua recusada
    let steep = Ground::new(vec![
        flat(rect(0, -200, 400, 200), 300),
        GroundLevel::new(
            rect(400, -200, 500, 200),
            Slope::Ramp {
                from: p(400, 0),
                z_from: 300,
                to: p(500, 0),
                z_to: 0,
            },
        ),
    ]);
    let walk = go(&steep, (200, 0), (600, 0), 1000, false);
    let out = go(&steep, (200, 0), (600, 0), 1000, true);
    assert_eq!(out.positions, walk.positions);
    assert!(out.drops.is_empty());
    let refusal = steep.check_climb_jump(170, &[p(200, 0), p(600, 0)]);
    assert!(matches!(refusal, Err(r) if r.steep), "{refusal:?}");
}

#[test]
fn a_piece_on_the_landing_keeps_the_jumper_on_the_edge() {
    let g = platform();
    let run = |blocker: i32| {
        let bodies = BTreeMap::from([
            (1, body(200, 0)),
            (
                2,
                Body {
                    side: 1,
                    ..body(blocker, 0)
                },
            ),
        ]);
        let orders = BTreeMap::from([(
            1,
            Order::GoTo {
                dest: p(600, 0),
                speed: 1000,
                jump: true,
            },
        )]);
        resolve_tick_full(&bodies, &orders, field(&g))
    };
    // parada em 450, ela barra antes da beira (a 1 cm de folga): a peça para 2 cm antes de encostar, sem salto
    let out = run(450);
    assert!((397..=398).contains(&out.positions[&1].x()), "{out:?}");
    assert!(out.drops.is_empty());
    // em 451, ela barra depois da beira e antes do pouso: a peça para a 2 cm de encostar, 1 cm antes da beira, sem salto
    let out = run(451);
    assert_eq!(out.positions[&1], p(399, 0));
    assert!(out.drops.is_empty());
    // em 452, o pouso fica a 1 cm de encostar: não barra
    let out = run(452);
    assert_eq!(out.positions[&1], p(401, 0));
    assert_eq!(out.drops.get(&1).map(|d| d.land), Some(p(401, 0)));
}

#[test]
fn a_jumper_pushed_aside_after_landing_still_fell() {
    // as duas saltam para perto do mesmo lugar; a 2 perde o lugar no assentamento e vai para o lado, ainda
    // embaixo: o salto dela conta, com o pouso onde ela ficou
    let g = platform();
    let bodies = BTreeMap::from([(1, body(200, 0)), (2, body(200, 40))]);
    let go = |dest: Point| Order::GoTo {
        dest,
        speed: 1000,
        jump: true,
    };
    let orders = BTreeMap::from([(1, go(p(600, 0))), (2, go(p(600, 40)))]);
    let out = resolve_tick_full(&bodies, &orders, field(&g));
    assert_eq!(out.positions[&1], p(401, 0));
    let two = out.positions[&2];
    assert_ne!(two, p(401, 40), "a 2 foi para o lado");
    assert!(two.x() > 400, "{two:?} ficou embaixo");
    assert_eq!(out.drops.get(&1).map(|d| d.land), Some(p(401, 0)));
    let d = out
        .drops
        .get(&2)
        .copied()
        .unwrap_or_else(|| bad("o salto da 2"));
    assert_eq!((d.edge, d.land, d.height), (p(400, 40), two, 300));
}

#[test]
fn the_push_after_landing_keeps_the_height_of_the_landing() {
    // embaixo o chão é uma rampa que sobe com y: o lugar para onde a 2 é empurrada tem outra altura, e a queda dela segue
    // a do pouso original, em (400, 40)
    let ramp = Slope::Ramp {
        from: p(700, -200),
        z_from: 0,
        to: p(700, 400),
        z_to: 120,
    };
    let g = Ground::new(vec![
        flat(rect(0, -200, 400, 200), 300),
        GroundLevel::new(rect(400, -200, 1000, 400), ramp),
    ]);
    let bodies = BTreeMap::from([(1, body(200, 0)), (2, body(200, 40))]);
    let go = |dest: Point| Order::GoTo {
        dest,
        speed: 1000,
        jump: true,
    };
    let orders = BTreeMap::from([(1, go(p(600, 0))), (2, go(p(600, 40)))]);
    let out = resolve_tick_full(&bodies, &orders, field(&g));
    let two = out.positions[&2];
    let drop = out.drops.get(&2).copied();
    let drop = drop.unwrap_or_else(|| bad("o salto da 2"));
    assert_ne!(two, p(400, 40), "a 2 foi para o lado");
    assert_eq!((drop.edge, drop.land), (p(399, 40), two));
    let (landed, pushed) = (g.fall_height(300, p(400, 40)), g.fall_height(300, two));
    assert!(
        (landed - pushed).abs() > 1,
        "{landed} {pushed}: as alturas têm de ser outras"
    );
    assert_eq!(drop.height, landed);
}

#[test]
fn the_segment_is_the_one_of_the_order() {
    // o salto no terceiro trecho, contando o ponto repetido
    let g = platform();
    let path = vec![p(300, 0), p(300, 0), p(600, 0)];
    let bodies = BTreeMap::from([(1, body(200, 0))]);
    let orders = BTreeMap::from([(
        1,
        Order::GoAlong {
            path: path.clone(),
            speed: 1000,
            jump: true,
        },
    )]);
    let out = resolve_tick_full(&bodies, &orders, field(&g));
    let leap = JumpDown {
        segment: 2,
        edge: p(400, 0),
        land: p(401, 0),
        height: 300,
    };
    assert_eq!(out.drops.get(&1), Some(&leap));
    let mut all = vec![p(200, 0)];
    all.extend(path);
    assert_eq!(g.check_climb_jump(170, &all), Ok(Some(leap)));
}

#[test]
fn approach_jumps_down_to_its_target() {
    // o alvo está embaixo, em 600: com o alcance de 100, a peça pararia em 450, mas o salto para no pouso
    let g = platform();
    for (jump, end) in [(false, p(400, 0)), (true, p(401, 0))] {
        let bodies = BTreeMap::from([(1, body(200, 0)), (2, body(600, 0))]);
        let orders = BTreeMap::from([(
            1,
            Order::Approach {
                target: 2,
                speed: 1000,
                jump,
            },
        )]);
        let out = resolve_tick_full(&bodies, &orders, field(&g));
        assert_eq!(out.positions[&1], end);
        assert_eq!(out.drops.len(), usize::from(jump));
    }
}

#[test]
fn a_wall_past_the_edge_keeps_the_jumper_up() {
    // um muro a 25 cm da beira (o raio): a peça encosta nele na beira e não há onde pousar
    let g = platform();
    let wall = [Wall::new(p(425, -100), p(425, 100), 0).unwrap_or_else(|_| bad("muro"))];
    let bodies = BTreeMap::from([(1, body(200, 0))]);
    let orders = BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(600, 0),
            speed: 1000,
            jump: true,
        },
    )]);
    let f = Field {
        walls: &wall,
        difficult: &[],
        ground: Some(&g),
    };
    let out = resolve_tick_full(&bodies, &orders, f);
    assert_eq!(out.positions[&1], p(400, 0));
    assert!(out.drops.is_empty());
    // com o muro 1 cm mais longe, o pouso encosta nele
    let wall = [Wall::new(p(426, -100), p(426, 100), 0).unwrap_or_else(|_| bad("muro"))];
    let f = Field {
        walls: &wall,
        difficult: &[],
        ground: Some(&g),
    };
    let out = resolve_tick_full(&bodies, &orders, f);
    assert_eq!(out.positions[&1], p(401, 0));
    assert_eq!(out.drops.len(), 1);
}

#[test]
fn the_landing_line_must_clear_the_walls_and_a_stop_before_it_keeps_the_edge() {
    // um muro paralelo à ordem, a 25,2 cm dela: a reta exata passa, mas as retas arredondadas até (401, 50),
    // (402, 50) e (403, 50) chegam a menos de 25 cm (o raio), e o pouso é (404, 51), que fica na reta exata
    let g = platform();
    let wall = [Wall::new(p(400, 24), p(420, 29), 0).unwrap_or_else(|_| bad("muro"))];
    let f = Field {
        walls: &wall,
        difficult: &[],
        ground: Some(&g),
    };
    for q in [p(401, 50), p(402, 50), p(403, 50)] {
        assert!(check_path(25, &[p(200, 0), q], &wall, &[], &[]).is_err());
    }
    let run = |blocker: Option<Point>| {
        let mut bodies = BTreeMap::from([(1, body(200, 0))]);
        if let Some(at) = blocker {
            bodies.insert(2, body(at.x(), at.y()));
        }
        resolve_tick_full(&bodies, &order((600, 100), 1000, true), f)
    };
    let out = run(None);
    let leap = JumpDown {
        segment: 0,
        edge: p(396, 49),
        land: p(404, 51),
        height: 300,
    };
    assert_eq!(out.positions[&1], leap.land);
    assert_eq!(out.drops.get(&1), Some(&leap));
    // uma peça parada adiante encosta quando ela está entre a beira e o pouso: o salto não acontece, e ela volta
    // à beira, que é onde pararia sem saltar
    let out = run(Some(p(450, 62)));
    assert_eq!(out.positions[&1], leap.edge);
    assert!(out.drops.is_empty());
}

fn along(a: (i32, i32), b: (i32, i32), q: Point) -> i64 {
    i64::from(q.x() - a.0) * i64::from(b.0 - a.0) + i64::from(q.y() - a.1) * i64::from(b.1 - a.1)
}

/// O salto é o da descida que barra a rota. A rota de (37, 28) a (-3, -18) entra na rampa descendo 16 cm, o limite
/// da peça de 14 cm, e só barra adiante, ao cair no triângulo. A reta até (3, -12), o primeiro ponto inteiro depois
/// dali, sai um pouco torta, desce 17 cm na entrada da rampa e barraria nela: não é o mesmo salto. O pouso é (1, -13),
/// dentro do triângulo, 18 cm abaixo da beira.
#[test]
fn the_landing_is_past_the_drop_that_stops_the_route() {
    let ramp = Slope::Ramp {
        from: p(32, 18),
        z_from: -18,
        to: p(-17, -18),
        z_to: 23,
    };
    let g = Ground::new(vec![
        flat(vec![p(0, 0), p(4, -10), p(0, -15)], -8),
        GroundLevel::new(rect(1, -12, 29, 18), ramp),
    ]);
    let route = [p(37, 28), p(-3, -18)];
    let walked = g.check_climb(14, &route);
    assert!(
        matches!(walked, Err(r) if r.rise == -18 && !r.steep),
        "{walked:?}"
    );
    let jump = JumpDown {
        segment: 0,
        edge: p(3, -11),
        land: p(1, -13),
        height: 18,
    };
    assert_eq!(g.check_climb_jump(14, &route), Ok(Some(jump)));
}

/// Os dois níveis contam, e não só o de baixo. A rota de (-14, 17) a (29, 0) cruza a ponta do triângulo de cima, a -4,
/// e barra ao cair dele no de baixo, a -20. A reta até (8, 9) já cairia do chão 0 no de baixo, sem passar pela ponta.
#[test]
fn the_landing_counts_the_level_above() {
    let g = Ground::new(vec![
        flat(vec![p(38, 16), p(1, 3), p(20, 22)], -4),
        flat(vec![p(8, -5), p(17, 10), p(6, 25)], -20),
    ]);
    let jump = JumpDown {
        segment: 0,
        edge: p(7, 9),
        land: p(8, 8),
        height: 16,
    };
    assert_eq!(
        g.check_climb_jump(8, &[p(-14, 17), p(29, 0)]),
        Ok(Some(jump))
    );
}

/// A altura sai do pé na divisa da rota. A de (6, 8) a (-1, 5) desce uma rampa e cai dela a 25 cm do chão; a reta até o
/// pouso, (0, 6), sai da rampa noutro ponto, a 24 cm.
#[test]
fn the_height_is_from_the_foot_on_the_route() {
    let ramp = Slope::Ramp {
        from: p(-3, 17),
        z_from: 7,
        to: p(9, 7),
        z_to: 36,
    };
    let g = Ground::new(vec![GroundLevel::new(
        vec![p(1, 3), p(-7, 32), p(27, 18)],
        ramp,
    )]);
    let jump = JumpDown {
        segment: 0,
        edge: p(1, 6),
        land: p(0, 6),
        height: 25,
    };
    assert_eq!(g.check_climb_jump(19, &[p(6, 8), p(-1, 5)]), Ok(Some(jump)));
}

/// A beira diante de um muro também é exata: descendo a rampa, a peça chega a (18, 0), o último ponto antes do muro, e
/// não para em (17, 0) porque o passo pulou o último milésimo.
#[test]
fn the_tick_reaches_the_wall_down_a_ramp() {
    let ramp = Slope::Ramp {
        from: p(28, 2),
        z_from: -19,
        to: p(5, 4),
        z_to: 6,
    };
    let g = Ground::new(vec![GroundLevel::new(rect(14, -9, 35, 7), ramp)]);
    let walls = [Wall::new(p(29, -19), p(20, 0), 4).unwrap_or_else(|_| bad("muro"))];
    let mut piece = body(7, 0);
    piece.height = 38;
    piece.radius = 0;
    let bodies = BTreeMap::from([(1, piece)]);
    let field = Field {
        walls: &walls,
        difficult: &[],
        ground: Some(&g),
    };
    let out = resolve_tick_full(&bodies, &order((28, 0), 5_000, false), field);
    assert_eq!(out.positions[&1], p(18, 0));
}

/// O pouso fica abaixo da beira. A rota de (24, 52) a (25, -2) barra ao cair do chão 0 na rampa, em y = 50, e só o fim
/// dela, 52 cm adiante, salta entre esses dois níveis; mas ali a rampa já subiu a 79 cm. Não é queda: fica a recusa.
#[test]
fn the_landing_is_below_the_edge() {
    let ramp = |from, z_from, to, z_to| Slope::Ramp {
        from,
        z_from,
        to,
        z_to,
    };
    let g = Ground::new(vec![
        GroundLevel::new(rect(-17, -14, 48, 50), ramp(p(-4, 13), -19, p(4, 0), 79)),
        GroundLevel::new(rect(5, -23, 24, 51), ramp(p(10, 36), 42, p(17, -13), -30)),
    ]);
    let route = [p(24, 52), p(25, -2)];
    let walked = g.check_climb(10, &route);
    assert!(
        matches!(walked, Err(r) if r.rise < 0 && !r.steep),
        "{walked:?}"
    );
    assert_eq!(g.floor_at(p(25, -2)), 79);
    assert_eq!(g.check_climb_jump(10, &route), walked.map(|()| None));
}

/// A beira do Tick é a do chão: na rampa, o passo gasto pode andar mais de um milésimo de centímetro de uma vez, e a
/// peça ainda chega ao último ponto antes da divisa, com o salto ou sem.
#[test]
fn the_tick_reaches_the_very_edge() {
    let ramp = Slope::Ramp {
        from: p(0, 9),
        z_from: 49,
        to: p(-7, 8),
        z_to: 50,
    };
    let g = Ground::new(vec![GroundLevel::new(
        vec![p(44, -21), p(-4, -15), p(-15, 6)],
        ramp,
    )]);
    let jump = JumpDown {
        segment: 0,
        edge: p(0, -1),
        land: p(0, 0),
        height: 49,
    };
    assert_eq!(
        g.check_climb_jump(8, &[p(-5, -13), p(25, 55)]),
        Ok(Some(jump))
    );
    let mut piece = body(-5, -13);
    piece.height = 8;
    piece.radius = 0;
    let bodies = BTreeMap::from([(1, piece)]);
    let out = resolve_tick_full(&bodies, &order((25, 55), 100_000, true), field(&g));
    assert_eq!(out.drops.get(&1), Some(&jump));
    let walk = resolve_tick_full(&bodies, &order((25, 55), 100_000, false), field(&g));
    assert_eq!(walk.positions[&1], p(0, -1));
}

/// Um nível pequeno: retângulo ou triângulo, plano ou rampa qualquer.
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
        3 => (-80_i32..=80).prop_map(Slope::Flat),
        1 => ((c.clone(), c.clone(), -80_i32..=80), (c.clone(), c, -80_i32..=80)).prop_map(
            |((fx, fy, zf), (tx, ty, zt))| {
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
            }
        ),
    ];
    (poly, slope).prop_map(|(poly, slope)| GroundLevel::new(poly, slope))
}

fn order(b: (i32, i32), speed: i32, jump: bool) -> BTreeMap<u32, Order> {
    BTreeMap::from([(
        1,
        Order::GoTo {
            dest: p(b.0, b.1),
            speed,
            jump,
        },
    )])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    // o salto do Tick é o do chão: com passo de sobra e sem muros, a peça pousa onde check_climb_jump diz, com a
    // mesma beira e a mesma altura; sem salto no chão, ela anda como sem a declaração
    #[test]
    fn the_tick_jump_is_the_ground_jump(
        levels in prop::collection::vec(small_level(), 1..4),
        a in (-30_i32..=60, -30_i32..=60),
        b in (-30_i32..=60, -30_i32..=60),
        height in 8_i32..=60,
    ) {
        if a == b {
            return Ok(());
        }
        let g = Ground::new(levels);
        let mut piece = body(a.0, a.1);
        piece.height = height;
        piece.radius = 0;
        let bodies = BTreeMap::from([(1, piece)]);
        let out = resolve_tick_full(&bodies, &order(b, 100_000, true), field(&g));
        let walk = resolve_tick_full(&bodies, &order(b, 100_000, false), field(&g));
        prop_assert!(walk.drops.is_empty());
        let end = out.positions[&1];
        match g.check_climb_jump(height, &[p(a.0, a.1), p(b.0, b.1)]) {
            Ok(None) => {
                prop_assert_eq!(end, p(b.0, b.1));
                prop_assert!(out.drops.is_empty());
            }
            Ok(Some(d)) => {
                prop_assert_eq!(out.drops.get(&1), Some(&d));
                prop_assert_eq!(end, d.land);
                // a beira é onde a peça para sem o salto, e o pouso não se alcança andando
                prop_assert_eq!(walk.positions[&1], d.edge);
                prop_assert!(g.check_climb(height, &[p(a.0, a.1), d.land]).is_err());
                prop_assert!(d.height > 0);
            }
            Err(_) => {
                prop_assert!(out.drops.is_empty());
                prop_assert_eq!(end, walk.positions[&1]);
            }
        }
    }

    // o check_climb_jump é o check_climb, menos a descida saltada
    #[test]
    fn the_jump_check_is_the_climb_check_but_the_drop(
        levels in prop::collection::vec(small_level(), 1..4),
        pts in prop::collection::vec((-30_i32..=60, -30_i32..=60), 2..4),
        height in 8_i32..=60,
    ) {
        let g = Ground::new(levels);
        let path: Vec<Point> = pts.iter().map(|&(x, y)| p(x, y)).collect();
        match (g.check_climb_jump(height, &path), g.check_climb(height, &path)) {
            (Ok(None), walked) => prop_assert_eq!(walked, Ok(())),
            (Err(r), walked) => prop_assert_eq!(walked, Err(r)),
            (Ok(Some(d)), walked) => {
                let Err(r) = walked else {
                    return Err(TestCaseError::fail("salto num caminho que passa andando"));
                };
                prop_assert!(r.rise < 0 && !r.steep, "{:?}", r);
                prop_assert_eq!(r.segment, d.segment);
                // até a beira, anda; o pouso é do nível de baixo
                let i = usize::try_from(d.segment).unwrap_or(0);
                let mut to_edge = path[..=i].to_vec();
                to_edge.push(d.edge);
                prop_assert_eq!(g.check_climb(height, &to_edge), Ok(()));
                let mut to_land = path[..=i].to_vec();
                to_land.push(d.land);
                prop_assert!(g.check_climb(height, &to_land).is_err());
                prop_assert!(d.height > 0);
            }
        }
    }

    // com o salto, mais passo nunca anda menos, com muros ou sem; quem salta para no pouso, e o pouso não muda
    // com o passo; quem não salta para onde a reta do começo passa andando, sem invadir muro
    #[test]
    fn the_jump_never_makes_more_speed_walk_less(
        levels in prop::collection::vec(small_level(), 1..3),
        walls in prop::collection::vec((-40_i32..=80, -40_i32..=80, -40_i32..=80, -40_i32..=80, 0_i32..=12), 0..3),
        a in (-30_i32..=60, -30_i32..=60),
        b in (-30_i32..=60, -30_i32..=60),
        radius in 0_i32..=6,
        height in 8_i32..=60,
    ) {
        if a == b {
            return Ok(());
        }
        let g = Ground::new(levels);
        let ws: Vec<Wall> = walls.iter().filter_map(|&(ax, ay, bx, by, t)| Wall::new(p(ax, ay), p(bx, by), t).ok()).collect();
        let start = p(a.0, a.1);
        let blocked_at_start = check_path(radius, &[start, start], &ws, &[], &[]).is_err();
        let top = i32::try_from(length_millis(b.0 - a.0, b.1 - a.1) / 1000 + 4).unwrap_or(i32::MAX);
        let mut before = start;
        let mut landed: Option<JumpDown> = None;
        for s in 0..=top {
            let mut piece = body(a.0, a.1);
            piece.radius = radius;
            piece.height = height;
            let bodies = BTreeMap::from([(1, piece)]);
            let f = Field { walls: &ws, difficult: &[], ground: Some(&g) };
            let out = resolve_tick_full(&bodies, &order(b, s, true), f);
            let end = out.positions[&1];
            prop_assert!(along(a, b, end) >= along(a, b, before), "{s}: {before:?} -> {end:?}");
            match (out.drops.get(&1), landed) {
                (Some(d), None) => {
                    prop_assert_eq!(end, d.land);
                    prop_assert!(check_path(radius, &[start, end], &ws, &[], &[]).is_ok());
                    prop_assert!(g.check_climb(height, &[start, end]).is_err());
                    landed = Some(*d);
                }
                (Some(d), Some(l)) => prop_assert_eq!(*d, l, "{}: o pouso mudou com o passo", s),
                (None, Some(_)) => return Err(TestCaseError::fail(format!("{s}: deixou de saltar"))),
                (None, None) => {
                    if blocked_at_start {
                        prop_assert_eq!(end, start);
                    } else {
                        prop_assert!(check_path(radius, &[start, end], &ws, &[], &[]).is_ok());
                    }
                    prop_assert_eq!(g.check_climb(height, &[start, end]), Ok(()));
                }
            }
            before = end;
        }
    }
}

/// Quem salta não pousa sobre a aliada parada: recua para a beira ou antes dela, e cada lugar deixado diz quem o tirou
/// dali. A que só estava embaixo do pouso vem sozinha, mesmo com outra junto da beira.
#[test]
fn the_jumper_does_not_land_on_an_ally() {
    let g = platform();
    let run = |allies: &[i32]| {
        let all = std::iter::once(body(200, 0)).chain(allies.iter().map(|&x| body(x, 0)));
        let orders = BTreeMap::from([(
            1,
            Order::GoTo {
                dest: p(600, 0),
                speed: 1000,
                jump: true,
            },
        )]);
        let out = resolve_tick_full(&(1..).zip(all).collect(), &orders, field(&g));
        let landed = !out.drops.is_empty();
        (out.positions[&1], landed, out.pushes)
    };
    // encostada no pouso, ela não o ocupa
    assert_eq!(run(&[451]), (p(401, 0), true, vec![]));
    assert_eq!(run(&[450]), (p(398, 0), false, vec![(1, vec![2])]));
    let sets = vec![(1, vec![2]), (1, vec![2, 3]), (1, vec![3])];
    assert_eq!(run(&[450, 349]), (p(297, 0), false, sets));
}

/// Uma rampa de x 0 a 320 (y 100 a 200) sobe à plataforma de 3 m, de x 320 a 500; o pé da plataforma, em y menor que 100,
/// é chão 0.
fn ramp_and_cliff() -> Ground {
    let slope = Slope::Ramp {
        from: p(0, 150),
        z_from: 0,
        to: p(320, 150),
        z_to: 300,
    };
    let ramp = GroundLevel::new(rect(0, 100, 320, 200), slope);
    Ground::new(vec![ramp, flat(rect(320, -200, 500, 200), 300)])
}

/// Sobe a rampa, anda na plataforma até `y` e salta de volta, para `x`.
fn around(x: i32, y: i32) -> Order {
    Order::GoAlong {
        path: vec![p(-30, 150), p(350, 150), p(350, y), p(x, y)],
        speed: 3000,
        jump: true,
    }
}

fn walk(x: i32, y: i32, speed: i32) -> Order {
    let dest = p(x, y);
    Order::GoTo {
        dest,
        speed,
        jump: false,
    }
}

/// Uma peça da cena: o número, o começo, o raio, o lado, a FAH e a ordem.
type Runner = (u32, (i32, i32), i32, u32, u32, Order);

/// As peças no mapa da rampa.
fn crowd(list: &[Runner]) -> TickOutcome {
    let g = ramp_and_cliff();
    let bodies = list.iter().map(|&(id, at, radius, side, lift, _)| {
        let mut b = body(at.0, at.1);
        (b.radius, b.side, b.overhead_lift) = (radius, side, lift);
        (id, b)
    });
    let orders = list.iter().map(|(id, .., o)| (*id, o.clone()));
    resolve_tick_full(&bodies.collect(), &orders.collect(), field(&g))
}

/// Quem perde o lugar do pouso e recua até antes da beira não saltou: não há queda, mesmo que do pouso se vá andando até
/// onde a peça ficou.
#[test]
fn who_backs_off_before_the_edge_did_not_jump() {
    let out = crowd(&[
        (1, (185, -65), 25, 1, 2, around(232, -61)),
        (3, (-164, -158), 25, 0, 2, around(294, -17)),
        (17, (286, -105), 25, 0, 2, walk(316, 79, 26)),
    ]);
    // no caminho de ida à rampa, longe da beira (x 320)
    assert_eq!(out.positions[&1], p(-17, 137));
    assert_eq!(out.positions[&3], p(-52, 101));
    assert!(out.drops.is_empty(), "{:?}", out.drops);
}

/// Nem quem volta ao começo do Tick; a que ficou com o pouso, sim.
#[test]
fn who_returns_to_the_start_did_not_jump() {
    let out = crowd(&[
        (1, (250, -55), 25, 1, 0, around(261, 53)),
        (3, (157, -204), 25, 0, 2, around(297, -1)),
        (4, (235, -142), 60, 0, 0, around(209, 26)),
        (5, (301, -62), 25, 0, 0, walk(208, -49, 42)),
    ]);
    assert_eq!(out.positions[&1], p(250, -55));
    assert_eq!(out.drops.keys().copied().collect::<Vec<_>>(), [3]);
}

/// Quem pousa bem onde começou, sem ninguém o tirar de lá, caiu.
#[test]
fn landing_on_the_start_is_still_a_jump() {
    // dá a volta pelo pé da rampa
    let path = [(-30, -1), (-30, 150), (350, 150), (350, -1), (297, -1)];
    let order = Order::GoAlong {
        path: path.map(|(x, y)| p(x, y)).to_vec(),
        speed: 3000,
        jump: true,
    };
    let out = crowd(&[(1, (319, -1), 25, 0, 0, order)]);
    assert_eq!(out.positions[&1], p(319, -1));
    assert_eq!(out.drops.get(&1).map(|d| d.height), Some(300));
}

/// Duas inimigas de FAH igual, em fila, que saltam para o mesmo canto estreito: recuam juntas para o trecho logo antes do
/// salto, que começa ao pé da rampa.
#[test]
fn who_backs_off_to_the_leg_before_did_not_jump() {
    let g = ramp_and_cliff();
    let wall = |a: (i32, i32), b: (i32, i32)| {
        Wall::new(p(a.0, a.1), p(b.0, b.1), 10).unwrap_or_else(|_| bad("muro"))
    };
    let walls = [
        wall((200, 15), (320, 15)),
        wall((200, -98), (320, -98)),
        wall((284, -200), (284, 90)),
    ];
    let field = Field {
        walls: &walls,
        difficult: &[],
        ground: Some(&g),
    };
    let order = || Order::GoAlong {
        path: vec![p(350, 150), p(300, 3)],
        speed: 3000,
        jump: true,
    };
    let foe = |x: i32, side: u32| Body {
        side,
        ..body(x, 150)
    };
    let mut bodies = BTreeMap::from([(1, foe(-607, 0)), (2, foe(-677, 1))]);
    let orders = BTreeMap::from([(1, order()), (2, order())]);
    let out = resolve_tick_full(&bodies, &orders, field);
    assert_eq!(
        (out.positions[&1], out.positions[&2]),
        (p(-300, 150), p(-350, 150))
    );
    assert!(out.drops.is_empty(), "{:?}", out.drops);
    // sozinha, a primeira salta
    bodies.remove(&2);
    let alone = resolve_tick_full(&bodies, &BTreeMap::from([(1, order())]), field);
    assert_eq!(alone.drops.len(), 1);
}

/// Uma peça da cena da divisa: o número, o começo, o raio, o lado, a FAH, o caminho e a velocidade.
type Leaper = (u32, (i32, i32), i32, u32, u32, Vec<(i32, i32)>, i32);

/// As peças numa plataforma de 3 m, com um muro ao lado; todas saltam.
fn ledge(top: Vec<Point>, wall: Wall, list: &[Leaper]) -> TickOutcome {
    let g = Ground::new(vec![flat(top, 300)]);
    let mut bodies = BTreeMap::new();
    let mut orders = BTreeMap::new();
    for (id, at, radius, side, lift, path, speed) in list {
        let mut b = body(at.0, at.1);
        (b.radius, b.side, b.overhead_lift) = (*radius, *side, *lift);
        bodies.insert(*id, b);
        let order = Order::GoAlong {
            path: path.iter().map(|&(x, y)| p(x, y)).collect(),
            speed: *speed,
            jump: true,
        };
        orders.insert(*id, order);
    }
    let field = Field {
        walls: &[wall],
        difficult: &[],
        ground: Some(&g),
    };
    resolve_tick_full(&bodies, &orders, field)
}

fn wall(a: (i32, i32), b: (i32, i32), thickness: i32) -> Wall {
    Wall::new(p(a.0, a.1), p(b.0, b.1), thickness).unwrap_or_else(|_| bad("muro"))
}

/// Quem pousa, recua até antes da beira e é posta de lado no nível de baixo caiu: terminou embaixo sem ter descido andando.
#[test]
fn who_backs_off_and_is_put_below_fell() {
    let out = ledge(
        rect(1083, 500, 1500, 1000),
        wall((1094, 902), (3211, 746), 0),
        &[
            (1, (1297, 1087), 188, 2, 3, vec![(-131, 1131)], 1518),
            (
                2,
                (1116, 848),
                21,
                2,
                1,
                vec![(1084, 843), (981, 907)],
                1165,
            ),
            (3, (999, 982), 86, 1, 1, vec![(1009, 908)], 1518),
            (10, (1090, 807), 25, 1, 2, vec![(993, 880)], 400),
        ],
    );
    assert_eq!(out.positions[&2], p(1035, 813));
    let drop = out.drops.get(&2).map(|d| (d.edge, d.land, d.height));
    assert_eq!(drop, Some((p(1084, 843), p(1035, 813), 300)));
}

/// Quem pousa e divide o lugar com a de FAH igual ganha um ponto no caminho, e caiu.
#[test]
fn who_parts_on_the_landing_fell() {
    let out = crowd(&[
        (1, (-75, -238), 25, 1, 2, around(307, -82)),
        (3, (309, -95), 40, 0, 2, around(232, -175)),
    ]);
    assert_eq!(out.positions[&1], p(315, -87));
    // a outra foi parada em cima, antes da beira
    assert_eq!(out.positions[&3], p(354, -33));
    assert_eq!(out.drops.keys().copied().collect::<Vec<_>>(), [1]);
}

/// Quem pousa e é posta de lado por fora do muro que barra a reta ganha dois pontos no caminho; recuando por eles, não
/// volta para antes do salto.
#[test]
fn who_backs_off_after_the_landing_fell() {
    let out = ledge(
        rect(972, 564, 1500, 906),
        wall((1100, 899), (3208, 736), 10),
        &[
            (1, (1287, 1094), 190, 2, 3, vec![(-133, 1140)], 1518),
            (
                2,
                (1125, 842),
                27,
                2,
                1,
                vec![(1107, 842), (969, 909)],
                1165,
            ),
            (3, (997, 980), 89, 1, 1, vec![(1008, 914)], 74),
        ],
    );
    assert_eq!(out.positions[&2], p(1034, 1090));
    let drop = out.drops.get(&2).map(|d| (d.land, d.height));
    assert_eq!(drop, Some((p(1034, 1090), 300)));
}

/// Quem pousa, é posta de lado e recua dentro do último trecho continua embaixo: caiu.
#[test]
fn who_backs_off_within_the_last_leg_fell() {
    let out = ledge(
        rect(978, 500, 1500, 1000),
        wall((1097, 896), (3202, 739), 0),
        &[
            (1, (1306, 1087), 186, 2, 3, vec![(-134, 1129)], 1518),
            (2, (1113, 851), 22, 2, 1, vec![(982, 846), (977, 909)], 1165),
            (3, (998, 970), 86, 1, 1, vec![(994, 901)], 400),
            (10, (1220, 795), 40, 2, 1, vec![(1098, 889)], 50),
        ],
    );
    assert_eq!(out.positions[&2], p(962, 868));
    assert_eq!(out.drops.get(&2).map(|d| d.height), Some(300));
}

/// Quem não acha lugar em todo o caminho e volta ao começo do Tick, ao pé da rampa, não caiu.
#[test]
fn who_finds_no_place_on_the_way_back_did_not_jump() {
    let down = Order::GoAlong {
        path: vec![p(350, 150), p(212, 68)],
        speed: 3000,
        jump: true,
    };
    let out = crowd(&[
        (1, (106, -106), 150, 1, 3, around(251, 7)),
        (2, (-253, -2), 188, 1, 3, down),
        (3, (476, 47), 150, 1, 1, around(306, -154)),
    ]);
    assert_eq!(out.positions[&1], p(106, -106));
    assert!(out.drops.is_empty(), "{:?}", out.drops);
}

/// Quem recua até antes da beira e é posta de lado onde se chega andando continua sem ter caído.
#[test]
fn who_backs_off_and_is_put_on_the_same_level_did_not_jump() {
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let twice = along(&[(-30, 150), (350, 150), (350, -19), (319, -19), (183, -5)]);
    let out = crowd(&[
        (1, (-65, -12), 100, 1, 2, twice),
        (6, (444, 156), 60, 0, 2, around(294, -125)),
        (11, (258, -197), 188, 0, 2, around(243, -29)),
        (16, (-242, 83), 100, 1, 2, along(&[(350, 150), (256, 23)])),
    ]);
    assert_eq!(out.positions[&1], p(-32, 141));
    assert!(out.drops.is_empty(), "{:?}", out.drops);
}

/// O salto que é no último trecho de verdade, sem ponto do caminho no pouso: quem recua dentro dele até antes da beira,
/// e desce a rampa andando para o lugar em que é posta, não saltou. Com o pouso repetido no caminho, dá no mesmo.
#[test]
fn who_backs_off_within_the_leg_of_the_jump_did_not_jump() {
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let goto = |x, y, speed| Order::GoTo {
        dest: p(x, y),
        speed,
        jump: true,
    };
    let run = |five: &[(i32, i32)]| {
        crowd(&[
            (1, (35, 29), 25, 1, 2, around(245, 9)),
            (2, (463, -31), 100, 0, 2, around(302, -1)),
            (4, (237, -120), 25, 0, 2, goto(253, 0, 250)),
            (5, (-25, -124), 25, 0, 2, along(five)),
            (6, (269, 31), 100, 0, 2, goto(244, -38, 42)),
        ])
    };
    let out = run(&[(-30, 150), (237, 150), (255, -98)]);
    assert_eq!(out.positions[&5], p(152, 80));
    assert!(out.drops.is_empty(), "{:?}", out.drops);
    assert_eq!(out, run(&[(-30, 150), (237, 150), (240, 99), (255, -98)]));
}

/// Quem recua até a rampa, no chão 213, e de lá é posta embaixo caiu essa altura, e não a da beira, mesmo que do pouso
/// não se vá andando em reta até onde ela ficou.
#[test]
fn who_backs_off_falls_from_where_it_was() {
    let g = ramp_and_cliff();
    let walls = [
        wall((212, -178), (281, -178), 0),
        wall((222, -196), (368, -196), 10),
    ];
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let list = [
        (1, (-220, -87), 25, 0, walk(245, -39, 100)),
        (2, (304, -35), 100, 0, walk(245, 77, 10)),
        (4, (5, -165), 150, 1, around(231, -89)),
        (
            5,
            (134, 3),
            10,
            1,
            along(&[(-30, 150), (350, 150), (350, 55), (319, 55), (241, 38)]),
        ),
        (10, (11, 85), 100, 1, around(246, 78)),
        (11, (187, -192), 25, 1, along(&[(350, 150), (300, -133)])),
        (13, (-276, -41), 25, 1, along(&[(350, 150), (233, -175)])),
    ];
    let bodies = list.iter().map(|&(id, at, radius, side, _)| {
        let mut b = body(at.0, at.1);
        (b.radius, b.side, b.overhead_lift) = (radius, side, 2);
        (id, b)
    });
    let orders = list.iter().map(|(id, .., o)| (*id, o.clone()));
    let field = Field {
        walls: &walls,
        difficult: &[],
        ground: Some(&g),
    };
    let out = resolve_tick_full(&bodies.collect(), &orders.collect(), field);
    let from = p(228, 150);
    assert!(g.check_climb(170, &[p(319, 78), p(312, 328)]).is_err());
    let drops: Vec<_> = out
        .drops
        .iter()
        .map(|(&id, d)| (id, d.land, d.height))
        .collect();
    assert_eq!(drops, [(10, p(312, 328), g.floor_at(from))]);
    assert_eq!(g.floor_at(from), 213);
}

/// Quem recua do salto para a plataforma e dali é posta na rampa ao lado, por cima do canto vazio, a uma altura que se
/// desce andando, não caiu.
#[test]
fn who_backs_off_and_is_put_on_the_ramp_did_not_fall() {
    let down = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let walls = [wall((254, -20), (254, -53), 10)];
    let list = [
        (1, (-203, -122), 25, 1, around(226, -58)),
        (2, (-266, -4), 100, 0, down(&[(350, 150), (214, -44)])),
        (4, (-3, -49), 25, 0, around(215, -105)),
        (5, (76, -14), 60, 0, walk(172, -181, 100)),
        (6, (447, -142), 150, 1, walk(269, 90, 42)),
        (7, (348, 188), 188, 0, around(277, 73)),
        (8, (-58, -30), 25, 0, around(294, -148)),
        (10, (-59, -89), 25, 0, around(259, -89)),
    ];
    let g = ramp_and_cliff();
    let mut bodies: BTreeMap<u32, _> = list
        .iter()
        .map(|&(id, at, radius, side, _)| {
            let mut b = body(at.0, at.1);
            (b.radius, b.side, b.overhead_lift) = (radius, side, 2);
            (id, b)
        })
        .collect();
    let mut still = body(143, -214);
    (still.radius, still.side, still.overhead_lift) = (150, 0, 2);
    bodies.insert(9, still);
    let orders = list.iter().map(|(id, .., o)| (*id, o.clone())).collect();
    let field = Field {
        walls: &walls,
        difficult: &[],
        ground: Some(&g),
    };
    let out = resolve_tick_full(&bodies, &orders, field);
    let end = out.positions[&4];
    assert_eq!((end, g.floor_at(end)), (p(150, 106), 140));
    assert!(!out.drops.contains_key(&4), "{:?}", out.drops);
}

/// Quem pousa e é empurrada para um lugar embaixo a que não se vai em reta andando do pouso (há a plataforma no meio)
/// caiu, da altura do pouso.
#[test]
fn who_is_pushed_past_the_corner_after_the_landing_fell() {
    let out = crowd(&[
        (1, (163, -152), 150, 1, 2, walk(214, 83, 10)),
        (2, (-261, -20), 188, 1, 2, around(282, -158)),
    ]);
    let end = out.positions[&2];
    assert_eq!(end, p(479, -273));
    let drop = out.drops.get(&2).copied();
    let drop = drop.unwrap_or_else(|| bad("o salto da 2"));
    assert_eq!((drop.land, drop.height), (end, 300));
    let g = ramp_and_cliff();
    assert!(g.check_climb(170, &[p(319, -158), end]).is_err());
}

/// Quem perde o lugar do pouso e é posta de volta em cima, no alto da rampa, não caiu: da beira se desce andando até lá.
#[test]
fn who_is_pushed_back_up_did_not_fall() {
    let out = crowd(&[
        (1, (-89, -206), 25, 0, 1, around(266, 77)),
        (2, (149, -254), 25, 1, 3, around(221, -59)),
    ]);
    let (end, g) = (out.positions[&1], ramp_and_cliff());
    assert_eq!((end, g.floor_at(end)), (p(313, 109), 293));
    assert!(out.drops.is_empty(), "{:?}", out.drops);
}

/// Quem pousa e termina embaixo caiu, mesmo que a reta da beira até lá desça a rampa andando.
#[test]
fn who_ends_below_fell_though_the_ramp_goes_there() {
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let first = along(&[(350, 150), (218, -23)]);
    let second = along(&[(-30, 150), (164, 150), (265, 89)]);
    let out = crowd(&[
        (1, (-114, -129), 188, 0, 0, first),
        (2, (257, -190), 25, 0, 2, second),
    ]);
    let end = out.positions[&2];
    let drop = out.drops.get(&2).copied();
    let drop = drop.unwrap_or_else(|| bad("o salto da 2"));
    assert_eq!((end, drop.land, drop.height), (p(52, 99), end, 231));
    let g = ramp_and_cliff();
    assert!(g.check_climb(170, &[drop.edge, end]).is_ok());
}

/// Quem pousa e é posta, por cima do vão, num chão mais baixo que a beira só o que se desce andando (2 m) não caiu; um
/// centímetro a mais, caiu, da altura do pouso.
#[test]
fn the_other_side_of_the_gap_counts_by_what_is_walked_down() {
    let end_on = |z: i32| {
        let g = Ground::new(vec![
            flat(rect(0, -400, 400, 400), 300),
            flat(rect(403, -400, 600, 400), z),
        ]);
        let (mut other, mut jumper) = (body(415, 80), body(360, 0));
        (other.radius, other.side, other.overhead_lift) = (10, 0, 0);
        (jumper.side, jumper.overhead_lift) = (0, 1);
        let bodies = BTreeMap::from([(2, other), (3, jumper)]);
        let go = |x: i32, y: i32, speed: i32, jump: bool| Order::GoTo {
            dest: p(x, y),
            speed,
            jump,
        };
        let orders = BTreeMap::from([(2, go(405, -20, 400, false)), (3, go(402, 0, 1000, true))]);
        let out = resolve_tick_full(&bodies, &orders, field(&g));
        assert_eq!(out.positions[&3], p(405, 16));
        out.drops.get(&3).map(|d| d.height)
    };
    assert_eq!((end_on(180), end_on(100)), (None, None));
    assert_eq!(end_on(99), Some(300));
}

/// Quem para antes do pouso, barrada por outra peça, e é posta embaixo pelo assentamento caiu da mesma altura que cairia
/// sem a outra: a queda não conta ao grupo que há alguém escondido junto ao pouso.
#[test]
fn who_is_stopped_at_the_edge_falls_as_without_the_hidden_one() {
    let ramp = |from: Point, z_from: i32, to: Point, z_to: i32| Slope::Ramp {
        from,
        z_from,
        to,
        z_to,
    };
    let g = Ground::new(vec![
        GroundLevel::new(rect(0, 100, 320, 200), ramp(p(0, 150), 0, p(320, 150), 300)),
        flat(rect(320, -200, 500, 200), 300),
        GroundLevel::new(
            rect(320, -300, 500, -200),
            ramp(p(410, -200), 300, p(410, -300), 0),
        ),
        flat(rect(150, -60, 260, 60), 201),
    ]);
    let list: [Runner; 5] = [
        (2, (80, 120), 10, 0, 0, around(310, 67)),
        (4, (742, 113), 150, 0, 3, around(200, -153)),
        (5, (-290, 142), 150, 0, 1, around(218, -27)),
        (6, (223, -6), 10, 2, 2, walk(257, -59, 3000)),
        (8, (684, -194), 100, 2, 2, around(275, -2)),
    ];
    let run = |hidden: Option<u32>| {
        let here = list.iter().filter(|(id, ..)| Some(*id) != hidden);
        let bodies = here.clone().map(|&(id, at, radius, side, lift, _)| {
            let mut b = body(at.0, at.1);
            (b.radius, b.side, b.overhead_lift) = (radius, side, lift);
            match id {
                2 | 4 => b.height = 300,
                8 => (b.standing, b.swarm) = (false, Some(5)),
                _ => {}
            }
            (id, b)
        });
        let orders = here.map(|(id, .., o)| (*id, o.clone()));
        resolve_tick_full(&bodies.collect(), &orders.collect(), field(&g))
    };
    let (with, without) = (run(None), run(Some(6)));
    // com a 6 junto ao pouso, a 5 para na beira
    assert_eq!(with.hits.get(&5), Some(&6));
    assert!(without.hits.is_empty());
    for (id, end) in &without.positions {
        assert_eq!(with.positions[id], *end);
    }
    assert_eq!(with.positions[&5], p(149, 67));
    assert_eq!(with.drops, without.drops);
    assert_eq!(with.drops[&5].height, 300);
}

/// Quem é parada no caminho, antes da beira, e o assentamento a põe num chão a que se desce andando de onde ela estava
/// não caiu; nem a que já tinha descido andando e é posta mais adiante, no chão.
#[test]
fn who_is_stopped_far_from_the_edge_did_not_fall() {
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    // a 1 para no meio da rampa, e a 2, que saltou do lado dela, cai
    let first = along(&[(-30, 150), (190, 150), (316, -25)]);
    let out = crowd(&[
        (1, (-87, -231), 25, 0, 0, around(314, 87)),
        (2, (66, 57), 150, 1, 3, first),
    ]);
    assert_eq!(out.hits.get(&1), Some(&2));
    assert_eq!(out.positions[&1], p(50, 99));
    assert_eq!(out.drops.keys().copied().collect::<Vec<_>>(), [2]);
    // a 1 desce a rampa, para perto do pé dela, e é posta no chão ao lado
    let out = crowd(&[
        (1, (398, 161), 150, 1, 0, around(214, -154)),
        (2, (265, -18), 25, 0, 1, around(270, 17)),
    ]);
    assert_eq!(out.positions[&1], p(234, 99));
    assert!(out.drops.is_empty(), "{:?}", out.drops);
}

/// Quem pousa numa rampa e é empurrada rampa acima caiu enquanto fica abaixo da beira, mesmo que dali à beira já se suba
/// andando; à altura da beira ou acima, não.
#[test]
fn who_is_pushed_up_the_ramp_below_fell_until_the_edge() {
    let slope = Slope::Ramp {
        from: p(700, -400),
        z_from: 0,
        to: p(700, 400),
        z_to: 600,
    };
    let g = Ground::new(vec![
        flat(rect(0, -400, 400, 400), 300),
        GroundLevel::new(rect(400, -400, 1000, 400), slope),
    ]);
    // o fim, o chão dele e a queda de quem mede `height` e salta em `y`, com outra de 1 m de raio vindo ao pouso
    let run = |height: i32, y: i32| {
        let (mut other, mut jumper) = (body(700, y - 30), body(360, y));
        (other.radius, other.side, other.overhead_lift) = (100, 0, 0);
        (jumper.side, jumper.overhead_lift, jumper.height) = (0, 1, height);
        let bodies = BTreeMap::from([(2, other), (3, jumper)]);
        let go = |x: i32, y: i32, speed: i32, jump: bool| Order::GoTo {
            dest: p(x, y),
            speed,
            jump,
        };
        let orders = BTreeMap::from([
            (2, go(430, y - 30, 400, false)),
            (3, go(402, y, 1000, true)),
        ]);
        let out = resolve_tick_full(&bodies, &orders, field(&g));
        let at = out.positions[&3];
        assert!(g.check_climb(height, &[p(401, y), at]).is_ok());
        (g.floor_at(at), out.drops.get(&3).map(|d| d.height))
    };
    assert_eq!(run(170, -270), (169, Some(203)));
    // a de 60 cm desce 70 andando: pousa 74 e 72 abaixo da beira, e sobe a rampa até 2 cm abaixo dela, e até ela
    assert_eq!(run(60, -98), (298, Some(74)));
    assert_eq!(run(60, -97), (299, Some(73)));
    assert_eq!(run(60, -96), (300, None));
}

/// Quem é barrada ainda na rampa, um metro abaixo da beira de que ia saltar, e é posta no chão não cai da altura do salto
/// planejado: a descida dela foi menor.
#[test]
fn who_is_stopped_on_the_ramp_does_not_fall_from_the_edge() {
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let out = crowd(&[
        (
            1,
            (-298, 64),
            25,
            0,
            2,
            along(&[(-30, 150), (350, 150), (350, -179), (203, -179)]),
        ),
        (
            2,
            (458, 81),
            25,
            1,
            0,
            along(&[(-30, 150), (350, 150), (350, -124), (316, -124)]),
        ),
        (7, (-19, 41), 25, 0, 2, along(&[(350, 150), (262, -12)])),
    ]);
    assert_eq!(out.positions[&2], p(231, 99));
    assert!(out.drops.is_empty(), "{:?}", out.drops);
}

/// O limite: a que parou na rampa com o chão 5 cm abaixo da beira cai do pouso, como quem parou nela; com 6 cm, não. E a
/// que parou na plataforma e é posta onde se desce andando dali também não.
#[test]
fn who_is_stopped_near_the_edge_falls_within_five_centimeters() {
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let height = |out: &TickOutcome, id: u32| out.drops.get(&id).map(|d| d.height);
    // a 7 para em x = 315, com o chão a 295
    let short = |x: i32, y: i32, speed: i32, jump: bool| Order::GoTo {
        dest: p(x, y),
        speed,
        jump,
    };
    let out = crowd(&[
        (1, (-11, -222), 60, 1, 3, short(181, 50, 26, false)),
        (6, (480, -56), 25, 1, 2, along(&[(350, 150), (240, -65)])),
        (7, (166, -85), 60, 1, 3, around(281, -29)),
        (9, (411, 99), 25, 0, 1, short(210, 16, 250, true)),
    ]);
    assert_eq!(out.positions[&7], p(233, 90));
    assert_eq!(height(&out, 7), Some(300));
    // a 6, em x = 314, a 294
    let out = crowd(&[
        (
            1,
            (-203, -192),
            100,
            1,
            0,
            along(&[(-30, 150), (256, 150), (218, -70)]),
        ),
        (6, (382, 95), 25, 1, 3, around(313, 13)),
        (7, (184, -258), 100, 0, 0, around(312, -118)),
    ]);
    assert_eq!(out.positions[&6], p(297, -18));
    assert_eq!(height(&out, 6), None);
    // a 2 para em cima e é posta no pé da rampa
    let mut list: Vec<Runner> = vec![
        (1, (323, -51), 60, 0, 2, along(&[(350, 150), (211, 70)])),
        (
            2,
            (-197, 49),
            188,
            0,
            0,
            along(&[(-30, 150), (350, 150), (350, -95), (319, -95), (190, -69)]),
        ),
        (7, (193, -96), 25, 0, 2, along(&[(350, 150), (251, -40)])),
    ];
    list.extend([
        (9, (38, -179), 60, 1, 0, walk(38, -179, 0)),
        (14, (456, -32), 25, 1, 3, walk(456, -32, 0)),
    ]);
    let out = crowd(&list);
    assert_eq!(
        (out.positions[&2], out.hits.get(&2)),
        (p(13, 99), Some(&14))
    );
    assert_eq!(height(&out, 2), None);
}

/// Quem ia saltar, não chegou ao pouso e recuou não caiu, mesmo que o assentamento a ponha noutro nível.
#[test]
fn who_backs_off_before_the_landing_did_not_fall() {
    let along = |path: &[(i32, i32)]| Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 3000,
        jump: true,
    };
    let up = |x: i32, y: i32| along(&[(-30, 150), (350, 150), (350, y), (x, y)]);
    let short = Order::GoTo {
        dest: p(314, 35),
        speed: 26,
        jump: true,
    };
    let out = crowd(&[
        (
            1,
            (-187, 27),
            188,
            0,
            2,
            along(&[(-30, 150), (350, 150), (538, 142)]),
        ),
        (3, (306, -177), 100, 1, 2, up(244, -84)),
        (8, (433, -53), 25, 1, 2, short),
        (13, (375, 181), 188, 1, 2, up(237, -111)),
        (
            14,
            (157, -63),
            25,
            0,
            2,
            along(&[(-30, 150), (211, 150), (294, -64)]),
        ),
        (16, (74, -22), 60, 0, 2, along(&[(350, 150), (299, -13)])),
        (18, (-51, -233), 100, 0, 2, up(314, 74)),
        (20, (87, -149), 10, 0, 2, up(288, 1)),
    ]);
    assert_eq!(out.positions[&13], p(274, -305));
    assert!(!out.drops.contains_key(&13), "{:?}", out.drops);
}
