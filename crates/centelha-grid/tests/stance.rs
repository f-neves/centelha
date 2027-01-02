//! O corpo de quem está na parede e no teto, nas contas do combate (ADR 0024, seção 5).

mod table;

use centelha_grid::area::{Area, fraction_in_volume, fraction_of_body};
use centelha_grid::board::Face;
use centelha_grid::elevation::{FlightBand, flight_band, high_ground, reaches, reaches_jumping};
use centelha_grid::path::Wall;
use centelha_grid::sight::{Bystander, Sight, Viewer};
use centelha_grid::stance::Stance;
use centelha_grid::{Dir, Side};
use proptest::prelude::*;
use table::{bad, p};

fn dir(x: i32, y: i32) -> Dir {
    Dir::new(x, y).unwrap_or_else(|_| bad("direção"))
}

fn wall(a: (i32, i32), b: (i32, i32)) -> Wall {
    Wall::new(p(a.0, a.1), p(b.0, b.1), 20).unwrap_or_else(|_| bad("muro"))
}

fn person(x: i32, y: i32) -> Viewer {
    Viewer {
        pos: p(x, y),
        radius: 25,
        foot: 0,
        height: 170,
        stance: Stance::Upright,
    }
}

/// A aranha gigante, pendurada do teto `z`.
fn hung(x: i32, y: i32, z: i32) -> Viewer {
    Viewer {
        pos: p(x, y),
        radius: 75,
        foot: z,
        height: 33,
        stance: Stance::Hung,
    }
}

/// Um corpo de raio 25 e 170 de comprimento, com o centro da base na altura `z`, na face de cima (y menor) ou de baixo do muro deitado em `y`.
fn flat(x: i32, wall_y: i32, z: i32, below: bool) -> Viewer {
    Viewer {
        pos: p(x, wall_y + if below { 35 } else { -35 }),
        radius: 25,
        foot: z,
        height: 170,
        stance: Stance::Flat {
            along: dir(1, 0),
            face: if below { Face::Right } else { Face::Left },
            span: (z - 25, z + 25),
        },
    }
}

fn near(a: Viewer, b: Viewer, reach: i32) -> bool {
    let one = reaches(None, a, b, reach).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(Ok(one), reaches(None, b, a, reach), "os dois sentidos");
    one
}

/// O exemplo do ADR: de um teto de 3 m faltam 97 cm para a pessoa embaixo, e de um de 4 m, 197.
#[test]
fn the_reach_to_the_ceiling() {
    let me = person(500, 500);
    for (z, gap) in [(300, 97), (400, 197)] {
        let spider = hung(500, 500, z);
        assert!(near(me, spider, gap));
        assert!(!near(me, spider, gap - 1));
    }
    assert!(near(me, hung(500, 500, 300), 100));
    assert!(!near(me, hung(500, 500, 400), 100));
    // quem está no teto não salta: não há de onde
    let jump = |a| reaches_jumping(None, a, me, 0, 200);
    assert_eq!(jump(hung(500, 500, 300)), Ok(false));
}

/// Na parede, o corpo sai do muro pelo comprimento dele.
#[test]
fn the_reach_to_the_wall() {
    // o muro em y = 100, com a face em 110: o corpo vai de y = 110 a 280, de x = 475 a 525, e de 200 a 250 de altura
    let on = flat(500, 100, 225, true);
    // ao lado da cabeça: a base vai até y = 375, 95 cm além dela, e os 30 de altura
    let side = person(500, 400);
    assert!(near(side, on, 100));
    assert!(!near(side, on, 99));
    // embaixo: só a altura
    assert!(near(person(500, 200), on, 30));
    assert!(!near(person(500, 200), on, 29));
    // ao longo do muro, na mesma altura: de lado a lado
    let next = flat(650, 100, 225, true);
    assert!(near(next, on, 100));
    assert!(!near(next, on, 99));
    // do outro lado do muro, são os 20 dele
    let back = flat(500, 100, 225, false);
    assert!(near(back, on, 20));
    assert!(!near(back, on, 19));
}

/// Os olhos ficam na ponta oposta aos pés, e o muro do apoio não cobre quem está nele.
#[test]
fn the_eyes_and_the_cover() {
    let low = wall((300, 400), (700, 400));
    let low = low.with_heights(0, 200);
    let low = low.unwrap_or_else(|_| bad("alturas"));
    let sight = Sight::new(&[low]);
    // por cima do muro de 2 m, quem está no teto de 3 m vê quem está de pé longe dele; do chão, não
    let far = person(500, 900);
    assert!(sight.sees_with_height(None, hung(500, 300, 300), far));
    assert!(!sight.sees_with_height(None, person(500, 300), far));

    let high = Sight::new(&[wall((0, 100), (1000, 100))]);
    let on = flat(500, 100, 225, true);
    for from in [person(500, 600), person(900, 130), person(100, 400)] {
        assert!(high.sees_with_height(None, from, on));
        let c = high.cover(None, from, on);
        assert_eq!(c.millis, 0, "{from:?}");
    }
    // do outro lado, o muro tapa
    assert!(!high.sees_with_height(None, person(500, 0), on));
    assert!(!high.sees_with_height(None, flat(500, 100, 225, false), on));
}

/// Quem está na parede cobre quem está atrás dele, e quem passa por baixo não é coberto.
#[test]
fn the_body_on_the_wall_covers() {
    let none = Sight::new(&[]);
    let covers = |z: i32, eye: Viewer, target: Viewer| {
        let body = flat(500, 100, z, true);
        let b = Bystander { body, prone: false };
        none.creature_cover(None, eye, target, &[b]).millis
    };
    let (left, right) = (person(200, 200), person(800, 200));
    assert!(covers(100, left, right) > 0);
    assert_eq!(covers(300, left, right), 0);
    // além da cabeça dele
    let beyond = |x| person(x, 400);
    assert_eq!(covers(100, beyond(200), beyond(800)), 0);
}

#[test]
fn the_high_ground_is_the_hold() {
    let me = person(500, 500);
    assert!(high_ground(None, hung(500, 500, 300), me));
    assert!(!high_ground(None, me, hung(500, 500, 300)));
    // a partir de 1 m; entre 50 cm e 2 m quem voa estaria Rente, e não teria a vantagem
    assert!(high_ground(None, flat(500, 100, 100, true), me));
    assert!(!high_ground(None, flat(500, 100, 99, true), me));
    for z in [60, 120, 250] {
        assert_eq!(
            flight_band(None, flat(500, 100, z, true)),
            FlightBand::Grounded
        );
    }
}

/// No teto, de cima, como no chão. Na parede, no plano dela: de frente para o muro, sem desvio, é pela frente.
#[test]
fn the_side_of_the_attack() {
    let ceiling = hung(500, 500, 300);
    let side = |t: Viewer, facing, a| t.attacked_from(facing, &a, None);
    assert_eq!(side(ceiling, dir(0, 1), person(500, 700)), Side::Front);
    assert_eq!(side(ceiling, dir(0, 1), person(500, 300)), Side::Rear);
    assert_eq!(side(ceiling, dir(0, 1), person(700, 500)), Side::Flank);

    // na altura do corpo de quem ataca, só conta o lado
    let low = flat(500, 100, 100, true);
    for look in [dir(0, 1), dir(0, -1), dir(1, 0), dir(-1, 0)] {
        assert_eq!(side(low, look, person(500, 400)), Side::Front);
    }
    assert_eq!(side(low, dir(1, 0), person(800, 400)), Side::Front);
    assert_eq!(side(low, dir(-1, 0), person(800, 400)), Side::Rear);
    assert_eq!(side(low, dir(0, 1), person(800, 400)), Side::Flank);
    // acima da cabeça dele, quem ataca do chão vem de baixo
    let high = flat(500, 100, 400, true);
    assert_eq!(side(high, dir(0, 1), person(500, 400)), Side::Rear);
    assert_eq!(side(high, dir(0, -1), person(500, 400)), Side::Front);
}

#[test]
fn the_areas() {
    let burst = Area::burst(p(500, 500), 200).unwrap_or_else(|_| bad("explosão"));
    let ground = |who, height| {
        let n = fraction_of_body((who, false), burst, None, None, height);
        n.unwrap_or_else(|_| bad("altura"))
    };
    // no chão, só até onde o corpo desce
    assert_eq!(ground(hung(500, 500, 300), 50), 0);
    assert_eq!(ground(hung(500, 500, 300), 266), 0);
    assert_eq!(ground(hung(500, 500, 300), 267), 1000);
    assert_eq!(ground(flat(500, 400, 100, true), 74), 0);
    assert!(ground(flat(500, 400, 100, true), 75) > 900);
    assert_eq!(ground(person(500, 500), 0), 1000);

    // o volume conta o raio também na altura: a 267 do chão, uma explosão de 2 m não chega; uma de 3 m pega o meio do corpo
    let volume = |who, area, from| fraction_in_volume(who, area, from, None, None);
    let spider = hung(500, 500, 300);
    assert_eq!(volume(spider, burst, (0, 0)), 0);
    assert_eq!(volume(spider, burst, (0, 170)), 1000);
    let wide = Area::burst(p(640, 500), 300).unwrap_or_else(|_| bad("explosão"));
    assert!((1..1000).contains(&volume(spider, wide, (0, 0))));
    assert_eq!(volume(spider, wide, (267, 300)), 1000);
    // a linha, só na altura de quem a lança
    let line = Area::Line {
        start: p(100, 500),
        dir: dir(1, 0),
        length: 1000,
        width: 200,
    };
    assert_eq!(volume(spider, line, (0, 170)), 0);
    assert_eq!(volume(spider, line, (100, 270)), 1000);
    assert_eq!(volume(person(500, 500), line, (900, 900)), 1000);
}

/// A distância entre dois corpos, à força: os pontos da faixa, de 2 em 2 cm, contra o círculo.
fn gap(flat: &Viewer, round: &Viewer) -> f64 {
    let Stance::Flat { along, face, span } = flat.stance else {
        return bad("na parede");
    };
    let (x, y) = along.components();
    let (x, y) = (f64::from(x), f64::from(y));
    let n = x.hypot(y);
    let s = if face == Face::Right { 1.0 } else { -1.0 };
    let (x, y) = (x / n, y / n);
    let (ox, oy) = (-y * s, x * s);
    let c = (f64::from(flat.pos.x()), f64::from(flat.pos.y()));
    let o = (
        f64::from(round.pos.x()) - c.0,
        f64::from(round.pos.y()) - c.1,
    );
    let (u, v) = (o.0 * x + o.1 * y, o.0 * ox + o.1 * oy);
    let (r, tall) = (f64::from(flat.radius), f64::from(flat.height));
    let du = (u.abs() - r).max(0.0);
    let dv = (v - (tall - r)).max(-r - v).max(0.0);
    let plan = (du.hypot(dv) - f64::from(round.radius)).max(0.0);
    let (low, high) = match round.stance {
        Stance::Hung => (round.foot - round.height, round.foot),
        _ => (round.foot, round.foot + round.height),
    };
    plan.hypot(f64::from((low - span.1).max(span.0 - high).max(0)))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2_000))]

    /// Em qualquer parede, o alcance é o da conta com números quebrados, a menos de 2 centésimos de cm da borda.
    #[test]
    fn the_reach_is_the_true_one(
        (ax, ay) in (-300..300, -300..300),
        right in any::<bool>(),
        (x, y) in (-600..600, -600..600),
        (z, foot, ceiling) in (0..400, 0..400, any::<bool>()),
        (radius, height, reach) in (10..150, 1..400, 0..500),
    ) {
        prop_assume!((ax, ay) != (0, 0));
        let on = Viewer {
            pos: p(0, 0),
            radius,
            foot: z,
            height,
            stance: Stance::Flat {
                along: dir(ax, ay),
                face: if right { Face::Right } else { Face::Left },
                span: (z - radius, z + radius),
            },
        };
        let mut other = Viewer { foot, ..person(x, y) };
        if ceiling {
            other.stance = Stance::Hung;
        }
        let far = gap(&on, &other) - f64::from(reach);
        if far.abs() > 0.02 {
            prop_assert_eq!(near(on, other, reach), far < 0.0, "{}", far);
        }
    }

    /// Duas peças na parede: virar as duas junto com o muro não muda o alcance, e quem se invade se alcança.
    #[test]
    fn two_on_the_walls(
        (x, y, z) in (-500..500, -500..500, 0..300),
        (turn, below) in (any::<bool>(), any::<bool>()),
        reach in 0..400,
    ) {
        let a = flat(0, 0, 150, true);
        let mut b = flat(x, y, z, below);
        if turn {
            b.stance = Stance::Flat { along: dir(0, 1), face: Face::Right, span: (z - 25, z + 25) };
        }
        let quarter = |v: Viewer| {
            let Stance::Flat { along, face, span } = v.stance else { return bad("na parede") };
            let (ax, ay) = along.components();
            let stance = Stance::Flat { along: dir(-ay, ax), face, span };
            Viewer { pos: p(-v.pos.y(), v.pos.x()), stance, ..v }
        };
        prop_assert_eq!(near(a, b, reach), near(quarter(a), quarter(b), reach));
    }
}
