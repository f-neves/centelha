//! CB7 com o chão (5d-1; R80, GitLab 197): a área no chão acompanha o chão de cada ponto e pega até a altura que
//! quem chama dá (aqui 200 cm, e 0 e 50 cm nos casos do contato e do fogo, GitLab 196 e 202). Quem voa nunca é
//! pego. Os casos da tarefa à mão; depois as propriedades.

use proptest::prelude::*;

use centelha_grid::area::{
    AREA_ABOVE_GROUND_CM, AREA_CONTACT_CM, Area, Standing, fraction_inside, fraction_on_ground,
    fraction_seen,
};
use centelha_grid::elevation::FLY_MIN_CM;
use centelha_grid::ground::{Ground, GroundLevel, Slope};
use centelha_grid::path::Wall;
use centelha_grid::sight::Sight;
use centelha_grid::{GridError, Point, Shape};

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

fn base(x: i32, y: i32, r: i32) -> Shape {
    Shape::circle(p(x, y), r).unwrap_or_else(|_| bad("base"))
}

/// A altura da área nos testes: a recomendada da 196.
const H: i32 = 200;

/// A Explosão de 3 m de raio na origem.
fn burst() -> Area {
    Area::burst(p(0, 0), 300).unwrap_or_else(|_| bad("área"))
}

/// O degrau de 3 m: de x = 0 em diante, o chão está a 300 cm.
fn step() -> Ground {
    Ground::new(vec![GroundLevel::new(
        rect(0, -1000, 1000, 1000),
        Slope::Flat(300),
    )])
}

/// A fração da base de raio 25 em `(x, y)`, com o pé e a altura do corpo dados, na Explosão, com a altura `h`.
fn hit(g: Option<&Ground>, x: i32, y: i32, foot: i32, h: i32) -> u32 {
    fraction_on_ground(
        base(x, y, 25),
        Standing {
            foot,
            height: 170,
            flying: false,
        },
        burst(),
        g,
        None,
        h,
    )
    .unwrap_or_else(|_| bad("fração"))
}

#[test]
fn the_area_crosses_a_three_metre_step() {
    let g = step();
    // em cima e embaixo do degrau, cada um no próprio chão
    assert_eq!(hit(Some(&g), 150, 0, 300, H), 1000);
    assert_eq!(hit(Some(&g), -150, 0, 0, H), 1000);
    // na beira, com metade da base no ar sobre o chão de baixo: só a metade sobre o degrau conta (o pé dado em 0
    // sobe ao chão do degrau, porque o centro está na borda, que é do degrau)
    assert_eq!(hit(Some(&g), 0, 200, 0, H), 500);
    // com 3 m de altura, o chão de baixo também alcança o pé a 300
    assert_eq!(hit(Some(&g), 0, 200, 0, 300), 1000);
}

#[test]
fn each_point_takes_the_floor_of_the_nearest_centimetre() {
    // a base de raio 16 em x = 0 tem as colunas da amostra nos meios centímetros (de -15,5 a 15,5): a de -0,5
    // arredonda para 0, a borda do degrau, e conta; por isso passa da metade
    let g = step();
    let f = fraction_on_ground(
        base(0, 200, 16),
        Standing {
            foot: 300,
            height: 170,
            flying: false,
        },
        burst(),
        Some(&g),
        None,
        H,
    )
    .unwrap_or_else(|_| bad("fração"));
    assert!(f > 500 && f < 600, "{f}");
}

#[test]
fn a_long_base_stands_on_the_highest_end() {
    // a cápsula com uma ponta embaixo e a outra em cima do degrau: o pé sobe ao chão do degrau, e com 3 m de
    // altura a área ainda pega a parte de baixo
    let g = step();
    let horse = Shape::capsule(p(-100, 0), p(100, 0), 20).unwrap_or_else(|_| bad("base"));
    assert_eq!(
        fraction_on_ground(
            horse,
            Standing {
                foot: 0,
                height: 170,
                flying: false
            },
            burst(),
            Some(&g),
            None,
            300
        ),
        Ok(1000)
    );
    let back = Shape::capsule(p(100, 0), p(-100, 0), 20).unwrap_or_else(|_| bad("base"));
    assert_eq!(
        fraction_on_ground(
            back,
            Standing {
                foot: 0,
                height: 170,
                flying: false
            },
            burst(),
            Some(&g),
            None,
            300
        ),
        Ok(1000)
    );
    // com 2 m, a parte de baixo fica fora (o pé a 3 m passa do chão mais 2 m)
    let half = fraction_on_ground(
        horse,
        Standing {
            foot: 0,
            height: 170,
            flying: false,
        },
        burst(),
        Some(&g),
        None,
        H,
    )
    .unwrap_or_else(|_| bad("fração"));
    assert!(half > 400 && half < 600, "{half}");
}

#[test]
fn the_part_of_the_base_under_a_higher_floor_needs_the_body_to_reach_it() {
    // a peça embaixo, encostada no degrau, com parte da base sobre ele: ali o chão está a 300, e só o corpo que
    // chega a 300 cm conta
    let g = step();
    let at = |height| {
        fraction_on_ground(
            base(-10, 0, 25),
            Standing {
                foot: 0,
                height,
                flying: false,
            },
            burst(),
            Some(&g),
            None,
            H,
        )
        .unwrap_or_else(|_| bad("fração"))
    };
    assert_eq!(at(300), 1000);
    let short = at(299);
    assert!(short > 500 && short < 1000, "{short}");
    assert_eq!(at(170), short);
    // com um pilar de 4 m também sob a base, a conta vai ponto a ponto: o topo a 300 ainda chega ao degrau (a
    // borda conta), e a 299 não
    let pillar = Ground::new(vec![
        GroundLevel::new(rect(0, -1000, 1000, 1000), Slope::Flat(300)),
        GroundLevel::new(rect(-30, -40, -20, 40), Slope::Flat(400)),
    ]);
    let at = |height| {
        fraction_on_ground(
            base(-10, 0, 25),
            Standing {
                foot: 0,
                height,
                flying: false,
            },
            burst(),
            Some(&pillar),
            None,
            H,
        )
        .unwrap_or_else(|_| bad("fração"))
    };
    assert!(at(300) > at(299), "{} {}", at(300), at(299));
    assert!(at(300) < 1000);
}

#[test]
fn whoever_flies_is_never_caught_by_an_area_on_the_ground() {
    // R80 (GitLab 196): quem voa fica a pelo menos 50 cm do chão, e nenhuma área no chão o pega, qualquer que seja a
    // altura dela: só volume
    assert_eq!(
        (FLY_MIN_CM, AREA_CONTACT_CM, AREA_ABOVE_GROUND_CM),
        (50, 0, 50)
    );
    let g = step();
    let fly = |foot: i32, h: i32, flying: bool, ground: Option<&Ground>| {
        let body = Standing {
            foot,
            height: 170,
            flying,
        };
        fraction_on_ground(base(-150, 0, 25), body, burst(), ground, None, h)
    };
    for h in [0, AREA_ABOVE_GROUND_CM, H, 100_000] {
        assert_eq!(fly(FLY_MIN_CM, h, true, Some(&g)), Ok(0), "{h}");
        assert_eq!(fly(0, h, true, None), Ok(0), "{h}");
    }
    // sem voar, o mesmo corpo a 50 cm cai no fogo (a borda conta) e não no contato
    assert_eq!(fly(FLY_MIN_CM, AREA_ABOVE_GROUND_CM, false, None), Ok(1000));
    assert_eq!(
        fly(FLY_MIN_CM + 1, AREA_ABOVE_GROUND_CM, false, None),
        Ok(0)
    );
    assert_eq!(fly(FLY_MIN_CM, AREA_CONTACT_CM, false, None), Ok(0));
    assert_eq!(fly(0, AREA_CONTACT_CM, false, None), Ok(1000));
    // quem voa e passa altura errada continua com o erro
    assert_eq!(fly(FLY_MIN_CM, -1, true, None), Err(GridError::BadReach));
}

#[test]
fn the_height_decides_who_is_in_the_air() {
    let g = step();
    // no ar acima da altura: fora; na borda exata (o pé a 200 sobre o chão 0): dentro
    assert_eq!(hit(Some(&g), -150, 0, 250, H), 0);
    assert_eq!(hit(Some(&g), -150, 0, 201, H), 0);
    assert_eq!(hit(Some(&g), -150, 0, 200, H), 1000);
    // quem pulou e está a meio metro: dentro
    assert_eq!(hit(Some(&g), -150, 0, 50, H), 1000);
    // em cima do degrau, a borda sobe junto: o pé a 500 ainda está dentro, a 501 não
    assert_eq!(hit(Some(&g), 150, 0, 500, H), 1000);
    assert_eq!(hit(Some(&g), 150, 0, 501, H), 0);
    // sem chão, o chão é 0
    assert_eq!(hit(None, -150, 0, 200, H), 1000);
    assert_eq!(hit(None, -150, 0, 201, H), 0);
}

#[test]
fn a_piece_on_a_crate_is_measured_from_the_crate() {
    // um caixote de 1 m embaixo da peça, dentro do raio
    let crate_box = Ground::new(vec![GroundLevel::new(
        rect(-180, -30, -120, 30),
        Slope::Flat(100),
    )]);
    // voando a 2,80 m: acima do caixote por 1,80 m, dentro; sem o caixote, 2,80 m acima do chão, fora
    assert_eq!(hit(Some(&crate_box), -150, 0, 280, H), 1000);
    assert_eq!(hit(None, -150, 0, 280, H), 0);
    // de pé no caixote (o pé dado em 0 sobe a 100)
    assert_eq!(hit(Some(&crate_box), -150, 0, 0, H), 1000);
}

#[test]
fn height_zero_takes_only_who_touches_the_floor() {
    assert_eq!(hit(None, -150, 0, 0, 0), 1000);
    assert_eq!(hit(None, -150, 0, 1, 0), 0);
    // o pé abaixo do chão sobe ao chão (0, sem chão), e a altura do corpo tem piso de 1 cm
    let sunk = fraction_on_ground(
        base(-150, 0, 25),
        Standing {
            foot: -40,
            height: 1,
            flying: false,
        },
        burst(),
        None,
        None,
        0,
    );
    assert_eq!(sunk, Ok(1000));
    let flat = fraction_on_ground(
        base(-150, 0, 25),
        Standing {
            foot: 0,
            height: -5,
            flying: false,
        },
        burst(),
        None,
        None,
        0,
    );
    assert_eq!(flat, Ok(1000));
    // na rampa o chão exato a x = -151 é 74,5 cm, e quem está de pé ali (pé em 75) toca o chão da área
    let ramp = Ground::new(vec![GroundLevel::new(
        rect(-300, -100, -100, 100),
        Slope::Ramp {
            from: p(-300, 0),
            z_from: 0,
            to: p(-100, 0),
            z_to: 100,
        },
    )]);
    let point = |foot, h| {
        fraction_on_ground(
            base(-151, 0, 0),
            Standing {
                foot,
                height: 170,
                flying: false,
            },
            burst(),
            Some(&ramp),
            None,
            h,
        )
    };
    assert_eq!(point(0, 0), Ok(1000));
    assert_eq!(point(75, 0), Ok(1000));
    assert_eq!(point(76, 0), Ok(0));
    assert_eq!(point(76, 1), Ok(1000));
}

#[test]
fn the_wall_still_blocks_and_the_height_is_checked() {
    // um muro de altura cheia em x = -60: quem está atrás dele não é pego, com ou sem altura
    let wall = Wall::new(p(-60, -500), p(-60, 500), 0).unwrap_or_else(|_| bad("muro"));
    let sight = Sight::new(&[wall]);
    let b = base(-150, 0, 25);
    assert_eq!(fraction_seen(b, burst(), &sight), 0);
    assert_eq!(
        fraction_on_ground(
            b,
            Standing {
                foot: 0,
                height: 170,
                flying: false
            },
            burst(),
            None,
            Some(&sight),
            H
        ),
        Ok(0)
    );
    // do lado de cá, o mesmo que sem altura
    let front = base(150, 0, 25);
    assert_eq!(
        fraction_on_ground(
            front,
            Standing {
                foot: 0,
                height: 170,
                flying: false
            },
            burst(),
            None,
            Some(&sight),
            H
        ),
        Ok(fraction_seen(front, burst(), &sight))
    );
    // a altura fora de 0 a REACH_MAX
    assert_eq!(
        fraction_on_ground(
            b,
            Standing {
                foot: 0,
                height: 170,
                flying: false
            },
            burst(),
            None,
            None,
            -1
        ),
        Err(GridError::BadReach)
    );
}

/// O oráculo: a mesma grade de 32 × 32 pontos da área sobre a caixa da base redonda, contada aqui à parte, com o
/// chão de cada ponto pelo `surface_ceil` do ponto arredondado ao centímetro mais perto.
fn oracle(g: Option<&Ground>, x: i32, y: i32, r: i32, foot: i32, height: i32, h: i32) -> u32 {
    let floor = |q: Point| g.map_or(0, |g| i64::from(g.surface_ceil(q)));
    let foot = i64::from(foot).max(floor(p(x, y)));
    // sem chão, o pé sobe a 0 do mesmo jeito (floor dá 0)
    let top = foot + i64::from(height.max(1));
    let (cx, cy, r) = (i128::from(x), i128::from(y), i128::from(r));
    let (mut in_base, mut in_area) = (0_i128, 0_i128);
    for i in 0..32 {
        let sx = 64 * (cx - r) + (2 * i + 1) * 2 * r;
        for j in 0..32 {
            let sy = 64 * (cy - r) + (2 * j + 1) * 2 * r;
            let (dx, dy) = (sx - 64 * cx, sy - 64 * cy);
            if dx * dx + dy * dy > 64 * 64 * r * r {
                continue;
            }
            in_base += 1;
            if sx * sx + sy * sy > (64 * 300) * (64 * 300) {
                continue;
            }
            let round = |v: i128| i32::try_from((v + 32).div_euclid(64)).unwrap_or(0);
            let f = floor(p(round(sx), round(sy)));
            if foot <= f + i64::from(h) && top >= f {
                in_area += 1;
            }
        }
    }
    u32::try_from((in_area * 1000 + in_base - 1) / in_base).unwrap_or(1000)
}

fn coord() -> impl Strategy<Value = i32> {
    -400..400i32
}

fn ground() -> impl Strategy<Value = Option<Ground>> {
    prop_oneof![
        Just(None),
        proptest::collection::vec((coord(), coord(), 1..300i32, -100..400i32), 1..4).prop_map(
            |ls| Some(Ground::new(
                ls.into_iter()
                    .map(|(x, y, s, z)| GroundLevel::new(rect(x, y, x + s, y + s), Slope::Flat(z)))
                    .collect()
            ))
        ),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_count_matches_the_oracle(
        g in ground(), x in coord(), y in coord(), r in 0..80i32, foot in -100..800i32,
        height in 1..300i32, h in 0..600i32,
    ) {
        let got = fraction_on_ground(base(x, y, r), Standing { foot, height, flying: false }, burst(), g.as_ref(), None, h);
        prop_assert_eq!(got, Ok(oracle(g.as_ref(), x, y, r, foot, height, h)));
    }

    #[test]
    fn more_height_never_takes_less(
        g in ground(), x in coord(), y in coord(), r in 0..80i32, foot in -100..800i32,
        height in 1..300i32, h in 0..600i32, more in 0..600i32,
    ) {
        let b = base(x, y, r);
        let at = |h| {
            fraction_on_ground(b, Standing { foot, height, flying: false }, burst(), g.as_ref(), None, h)
                .unwrap_or_else(|_| bad("fração"))
        };
        prop_assert!(at(h + more) >= at(h));
    }

    #[test]
    fn standing_on_flat_ground_is_the_plane_fraction(
        x in coord(), y in coord(), r in 0..80i32, height in 1..300i32, h in 0..600i32,
    ) {
        // sem chão e de pé no chão, a altura não muda nada
        let b = base(x, y, r);
        prop_assert_eq!(
            fraction_on_ground(b, Standing { foot: 0, height, flying: false }, burst(), None, None, h),
            Ok(fraction_inside(b, burst()))
        );
    }

    #[test]
    fn never_more_than_the_plane_fraction(
        g in ground(), x in coord(), y in coord(), r in 0..80i32, foot in -100..800i32,
        height in 1..300i32, h in 0..600i32,
    ) {
        let b = base(x, y, r);
        let got = fraction_on_ground(b, Standing { foot, height, flying: false }, burst(), g.as_ref(), None, h)
            .unwrap_or_else(|_| bad("fração"));
        prop_assert!(got <= fraction_inside(b, burst()));
    }
}
