//! CB10 e CB4 (R73: A3 e A6): o terreno alto, as faixas de voo e o alcance com altura. Os casos do livro (Voar e
//! a tabela de situações do Combate) e os das perguntas A3 e A6, à mão; depois as propriedades.

use proptest::prelude::*;

use centelha_grid::elevation::{
    FLY_MIN_CM, FlightBand, LOW_BAND_MIN_CM, flight_band, high_ground, high_ground_cm, low_band_cm,
    reaches, reaches_jumping,
};
use centelha_grid::ground::{Ground, GroundLevel, Slope};
use centelha_grid::sight::Viewer;
use centelha_grid::stance::Stance;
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

/// Uma plataforma de altura `z`, de x −100 a 100, sobre o chão 0.
fn platform(z: i32) -> Ground {
    Ground::new(vec![GroundLevel::new(
        rect(-100, -100, 100, 100),
        Slope::Flat(z),
    )])
}

fn piece(x: i32, foot: i32, height: i32) -> Viewer {
    Viewer {
        pos: p(x, 0),
        radius: 25,
        foot,
        height,
        stance: Stance::Upright,
    }
}

#[test]
fn the_numbers_follow_the_size_table() {
    // CB10, a tabela por Tamanho: altura, terreno alto e Rente, em cm.
    let table = [
        (5, 3, 100),
        (30, 18, 100),
        (85, 50, 100),
        (86, 51, 101),
        (105, 62, 123),
        (170, 100, 200),
        (300, 177, 352),
        (600, 353, 705),
        (1000, 589, 1176),
        (1500, 883, 1764),
    ];
    for (h, high, low) in table {
        assert_eq!(
            (high_ground_cm(h), low_band_cm(h)),
            (high, low),
            "altura {h}"
        );
    }
    // GitLab 203: o Rente nunca acaba abaixo de 1 m
    assert_eq!((high_ground_cm(0), low_band_cm(0)), (1, 100));
    assert_eq!((high_ground_cm(-50), low_band_cm(1)), (1, 100));
}

#[test]
fn each_band_starts_where_the_one_below_ends() {
    // A3: o humano é Rente até 2 m, No ar até 10 m, Alto acima; a borda é da faixa de baixo.
    let human = |foot| flight_band(None, piece(0, foot, 170));
    assert_eq!(
        [
            human(-5),
            human(0),
            human(1),
            human(200),
            human(201),
            human(1000),
            human(1001)
        ],
        [
            FlightBand::Grounded,
            FlightBand::Grounded,
            FlightBand::Low,
            FlightBand::Low,
            FlightBand::Aloft,
            FlightBand::Aloft,
            FlightBand::High
        ]
    );
    // O dragão Imenso: Rente até 11,76 m, No ar até 23,52 m (o dobro do Rente), Alto acima.
    let dragon = |foot| flight_band(None, piece(0, foot, 1000));
    assert_eq!(dragon(1100), FlightBand::Low);
    assert_eq!(dragon(1176), FlightBand::Low);
    assert_eq!(dragon(1177), FlightBand::Aloft);
    assert_eq!(dragon(2000), FlightBand::Aloft);
    assert_eq!(dragon(2352), FlightBand::Aloft);
    assert_eq!(dragon(2353), FlightBand::High);
    assert_eq!(dragon(2400), FlightBand::High);
}

#[test]
fn the_band_counts_from_the_floor_under_the_piece() {
    let g = platform(300);
    // de pé na plataforma, mesmo com o pé dado em 0
    assert_eq!(
        flight_band(Some(&g), piece(0, 0, 170)),
        FlightBand::Grounded
    );
    assert_eq!(
        flight_band(Some(&g), piece(0, 300, 170)),
        FlightBand::Grounded
    );
    assert_eq!(flight_band(Some(&g), piece(0, 500, 170)), FlightBand::Low);
    assert_eq!(flight_band(Some(&g), piece(0, 501, 170)), FlightBand::Aloft);
    // fora da plataforma, o chão é 0
    assert_eq!(
        flight_band(Some(&g), piece(300, 300, 170)),
        FlightBand::Aloft
    );
    // na rampa, o chão exato em x = 1 é 51,005 cm: o pé da visão (52, para cima) ainda é o chão
    let ramp = Ground::new(vec![GroundLevel::new(
        rect(-100, -100, 100, 100),
        Slope::Ramp {
            from: p(-100, 0),
            z_from: 0,
            to: p(100, 0),
            z_to: 101,
        },
    )]);
    assert_eq!(
        flight_band(Some(&ramp), piece(1, 52, 170)),
        FlightBand::Grounded
    );
    assert_eq!(flight_band(Some(&ramp), piece(1, 53, 170)), FlightBand::Low);
}

#[test]
fn high_ground_scales_with_the_target() {
    // A6: o humano numa mesa de 1,20 m contra o ogro Grande (3 m) não tem o −2: o limite é 1,77 m.
    let table = platform(120);
    let human_on_table = piece(0, 120, 170);
    assert!(!high_ground(
        Some(&table),
        human_on_table,
        piece(150, 0, 300)
    ));
    // contra outro humano, 1 m já é terreno alto, na borda; 99 cm não
    assert!(high_ground(
        Some(&platform(100)),
        piece(0, 100, 170),
        piece(150, 0, 170)
    ));
    assert!(!high_ground(
        Some(&platform(99)),
        piece(0, 99, 170),
        piece(150, 0, 170)
    ));
    // o rato Minúsculo (5 cm) leva o −2 de quem está 3 cm acima
    assert!(high_ground(
        Some(&platform(3)),
        piece(0, 3, 170),
        piece(150, 0, 5)
    ));
    assert!(!high_ground(
        Some(&platform(2)),
        piece(0, 2, 170),
        piece(150, 0, 5)
    ));
    // o pé dado abaixo do chão sobe até ele
    assert!(high_ground(
        Some(&platform(100)),
        piece(0, 0, 170),
        piece(150, 0, 170)
    ));
    // quem está embaixo nunca tem
    assert!(!high_ground(
        Some(&platform(100)),
        piece(150, 0, 170),
        piece(0, 100, 170)
    ));
}

#[test]
fn flying_low_gives_no_high_ground_and_flying_above_does() {
    // Voar: "o alvo no chão não sofre a penalidade de terreno alto contra quem voa Rente".
    let target = piece(100, 0, 170);
    assert!(!high_ground(None, piece(0, 150, 170), target));
    assert!(!high_ground(None, piece(0, 200, 170), target));
    // No ar e Alto, acima do alvo: o −2 (Combate, "terreno alto inclui quem voa acima do alvo")
    assert!(high_ground(None, piece(0, 201, 170), target));
    assert!(high_ground(None, piece(0, 1500, 170), target));
    // o dragão Rente a 11 m sobre um humano: sem −2
    assert!(!high_ground(None, piece(0, 1100, 1000), target));
}

#[test]
fn reach_crosses_the_height_of_the_target() {
    // CB4 (R79): o humano com 1 m de alcance chega, bem embaixo, ao voador cujo pé está até 2,70 m (1,70 m do
    // corpo mais 1 m)
    let human = piece(0, 0, 170);
    assert_eq!(reaches(None, human, piece(50, 270, 170), 100), Ok(true));
    assert_eq!(reaches(None, human, piece(50, 271, 170), 100), Ok(false));
    // na diagonal, borda a borda em 3D: 60 cm no plano e 80 cm na altura são 1 m (3, 4, 5)
    assert_eq!(reaches(None, human, piece(110, 250, 170), 100), Ok(true));
    assert_eq!(reaches(None, human, piece(110, 250, 170), 99), Ok(false));
    assert_eq!(reaches(None, human, piece(110, 251, 170), 100), Ok(false));
    // o que a caixa antiga (plano e altura cada um até o alcance) pegava e a distância em 3D não pega: 10 cm no
    // plano e 1 m na altura passam de 1 m
    assert_eq!(reaches(None, human, piece(60, 270, 170), 100), Ok(false));
    assert_eq!(reaches(None, human, piece(60, 270, 170), 101), Ok(true));
    // de cima de um palco de 2,90 m, à cabeça de quem está no chão: 90 cm no plano e 1,20 m na altura são 1,50 m
    let g = platform(290);
    let above = piece(0, 290, 170);
    assert_eq!(reaches(Some(&g), above, piece(140, 0, 170), 150), Ok(true));
    assert_eq!(reaches(Some(&g), above, piece(140, 0, 170), 149), Ok(false));
    // o mesmo com o pé dado em 0: o pé que conta é o chão do palco
    let stale = piece(0, 0, 170);
    assert_eq!(reaches(Some(&g), stale, piece(140, 0, 170), 150), Ok(true));
    assert_eq!(reaches(Some(&g), stale, piece(140, 0, 170), 149), Ok(false));
    // de baixo para cima é o mesmo: quem está no chão alcança quem está no palco
    assert_eq!(reaches(Some(&g), piece(140, 0, 170), stale, 150), Ok(true));
    assert_eq!(reaches(Some(&g), piece(140, 0, 170), stale, 149), Ok(false));
    // peças pontuais (raio 0): a distância é a dos eixos e das faixas
    let dot = |x, foot| Viewer {
        pos: p(x, 0),
        radius: 0,
        foot,
        height: 100,
        stance: Stance::Upright,
    };
    assert_eq!(reaches(None, dot(0, 0), dot(30, 140), 50), Ok(true));
    assert_eq!(reaches(None, dot(0, 0), dot(30, 141), 50), Ok(false));
    // longe no plano, a altura não salva
    assert_eq!(reaches(None, human, piece(151, 0, 170), 100), Ok(false));
    assert_eq!(reaches(None, human, piece(150, 0, 170), 100), Ok(true));
    // a altura do corpo tem piso de 1 cm: encostados, no mesmo pé, com alcance 0, alcança
    let flat = |x| Viewer {
        pos: p(x, 0),
        radius: 25,
        foot: 0,
        height: -5,
        stance: Stance::Upright,
    };
    assert_eq!(reaches(None, flat(0), flat(50), 0), Ok(true));
    // os limites da forma e do alcance
    assert_eq!(
        reaches(None, human, piece(0, 0, 170), -1),
        Err(GridError::BadReach)
    );
    let wide = Viewer {
        radius: 5_000,
        ..human
    };
    assert_eq!(reaches(None, wide, human, 100), Err(GridError::BadRadius));
}

#[test]
fn the_jumping_strike_adds_the_vertical_jump() {
    // Golpe saltando (R79, GitLab 194): a pessoa comum (Força 2, Atletismo 1, Destreza 2) salta 58 cm, e o
    // alcance para cima, com 1 m, passa de 2,70 m para 3,28 m
    let human = piece(0, 0, 170);
    assert_eq!(
        reaches_jumping(None, human, piece(50, 328, 170), 100, 58),
        Ok(true)
    );
    assert_eq!(
        reaches_jumping(None, human, piece(50, 329, 170), 100, 58),
        Ok(false)
    );
    // sem salto, é o `reaches`
    assert_eq!(
        reaches_jumping(None, human, piece(50, 270, 170), 100, 0),
        Ok(true)
    );
    assert_eq!(
        reaches_jumping(None, human, piece(50, 271, 170), 100, 0),
        Ok(false)
    );
    // o salto sobe do pé que conta: do palco de 2,90 m, com o pé dado em 0, o voador a 6,18 m (2,90 + 1,70 + 1 +
    // 0,58) ainda está ao alcance
    let g = platform(290);
    assert_eq!(
        reaches_jumping(Some(&g), human, piece(50, 618, 170), 100, 58),
        Ok(true)
    );
    assert_eq!(
        reaches_jumping(Some(&g), human, piece(50, 619, 170), 100, 58),
        Ok(false)
    );
    // subir pode tirar do alcance quem estava embaixo: no palco, 1,20 m acima de quem está no chão, com 1,50 m
    // de alcance chega; saltando 31 cm, não
    let above = piece(0, 290, 170);
    assert_eq!(
        reaches_jumping(Some(&g), above, piece(140, 0, 170), 150, 0),
        Ok(true)
    );
    assert_eq!(
        reaches_jumping(Some(&g), above, piece(140, 0, 170), 150, 31),
        Ok(false)
    );
    // os limites da altura do salto
    assert_eq!(
        reaches_jumping(None, human, human, 100, -1),
        Err(GridError::BadReach)
    );
    assert_eq!(
        reaches_jumping(None, human, human, 100, 100_001),
        Err(GridError::BadReach)
    );
    // o teto vale: 1 km de salto ainda é medido (o alvo 1 km acima, com o pé no topo de quem saltou)
    assert_eq!(
        reaches_jumping(None, human, piece(0, 100_170, 170), 0, 100_000),
        Ok(true)
    );
}

fn coord() -> impl Strategy<Value = i32> {
    -2_000..2_000i32
}

fn viewer() -> impl Strategy<Value = Viewer> {
    (coord(), coord(), 0..300i32, -500..3_000i32, -10..2_000i32).prop_map(
        |(x, y, radius, foot, height)| Viewer {
            pos: p(x, y),
            radius,
            foot,
            height,
            stance: Stance::Upright,
        },
    )
}

/// Duas peças perto uma da outra (a segunda a até 4 m da primeira em cada eixo), para o alcance acertar às vezes.
fn pair() -> impl Strategy<Value = (Viewer, Viewer)> {
    (viewer(), viewer(), -400..400i32, -400..400i32).prop_map(|(a, b, dx, dy)| {
        let b = Viewer {
            pos: p(a.pos.x() + dx, a.pos.y() + dy),
            ..b
        };
        (a, b)
    })
}

/// O pé que conta, como no `elevation`: o dado, ou o chão sob o centro, se for mais alto.
fn foot_of(g: Option<&Ground>, v: Viewer) -> i64 {
    i64::from(v.foot).max(i64::from(g.map_or(0, |g| g.surface_ceil(v.pos))))
}

fn ground() -> impl Strategy<Value = Option<Ground>> {
    prop_oneof![
        Just(None),
        (coord(), coord(), 1..800i32, -300..800i32).prop_map(|(x, y, s, z)| Some(Ground::new(
            vec![GroundLevel::new(rect(x, y, x + s, y + s), Slope::Flat(z))]
        ))),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    #[test]
    fn the_band_never_goes_down_as_the_foot_goes_up(g in ground(), v in viewer(), up in 0..3_000i32) {
        let higher = Viewer { foot: v.foot + up, ..v };
        prop_assert!(flight_band(g.as_ref(), v) <= flight_band(g.as_ref(), higher));
    }

    #[test]
    fn high_ground_is_never_both_ways(g in ground(), a in viewer(), b in viewer()) {
        prop_assert!(!(high_ground(g.as_ref(), a, b) && high_ground(g.as_ref(), b, a)));
    }

    #[test]
    fn on_the_same_foot_reach_is_the_plane_reach(a in viewer(), b in viewer(), reach in 0..3_000i32) {
        let b = Viewer { foot: a.foot, ..b };
        let plane = Shape::circle(a.pos, a.radius)
            .and_then(|sa| Shape::circle(b.pos, b.radius).and_then(|sb| sa.within(sb, reach)));
        prop_assert_eq!(reaches(None, a, b, reach), plane);
    }

    #[test]
    fn more_reach_never_reaches_less(
        g in ground(), (a, b) in pair(), reach in 0..3_000i32, more in 0..3_000i32,
    ) {
        if reaches(g.as_ref(), a, b, reach) == Ok(true) {
            prop_assert_eq!(reaches(g.as_ref(), a, b, reach + more), Ok(true));
        }
    }

    #[test]
    fn the_jump_is_the_attacker_standing_higher(
        g in ground(), (a, b) in pair(), reach in 0..3_000i32, jump in 0..400i32,
    ) {
        // saltar `jump` é estar de pé `jump` cm acima do pé que conta; sem salto, é o `reaches`
        let up = Viewer { foot: i32::try_from(foot_of(g.as_ref(), a)).unwrap_or(0) + jump, ..a };
        prop_assert_eq!(reaches_jumping(g.as_ref(), a, b, reach, jump), reaches(g.as_ref(), up, b, reach));
        prop_assert_eq!(reaches_jumping(g.as_ref(), a, b, reach, 0), reaches(g.as_ref(), a, b, reach));
    }

    #[test]
    fn reach_is_the_same_both_ways(
        g in ground(), (a, b) in pair(), reach in 0..3_000i32,
    ) {
        prop_assert_eq!(reaches(g.as_ref(), a, b, reach), reaches(g.as_ref(), b, a, reach));
    }

    #[test]
    fn the_3d_reach_is_inside_the_old_box(g in ground(), (a, b) in pair(), reach in 0..3_000i32) {
        // a caixa de antes: o plano até o alcance e a faixa do corpo aumentada pelo alcance; a distância em 3D
        // nunca alcança fora dela
        if reaches(g.as_ref(), a, b, reach) == Ok(true) {
            let (fa, fb) = (foot_of(g.as_ref(), a), foot_of(g.as_ref(), b));
            let (ha, hb) = (i64::from(a.height.max(1)), i64::from(b.height.max(1)));
            let r = i64::from(reach);
            prop_assert!(fa - r <= fb + hb && fa + ha + r >= fb);
        }
    }

    #[test]
    fn the_reach_is_the_3d_edge_distance(g in ground(), (a, b) in pair(), reach in 0..3_000i32) {
        // o oráculo em f64, longe da borda (a borda exata fica com os casos à mão)
        let (fa, fb) = (foot_of(g.as_ref(), a), foot_of(g.as_ref(), b));
        let (ha, hb) = (i64::from(a.height.max(1)), i64::from(b.height.max(1)));
        let v = f64::from(i32::try_from((fb - (fa + ha)).max(fa - (fb + hb)).max(0)).unwrap_or(i32::MAX));
        let (dx, dy) = (f64::from(b.pos.x() - a.pos.x()), f64::from(b.pos.y() - a.pos.y()));
        let gap = ((dx * dx + dy * dy).sqrt() - f64::from(a.radius) - f64::from(b.radius)).max(0.0);
        let dist = (gap * gap + v * v).sqrt();
        let r = f64::from(reach);
        if (dist - r).abs() > 1e-6 {
            prop_assert_eq!(reaches(g.as_ref(), a, b, reach), Ok(dist < r));
        }
    }
}

/// GitLab 203: a frase do Voar no capítulo diz os números do Grid: o Rente vai de 50 cm a 2 m para 1,70 m, na
/// proporção da altura, e nunca acaba abaixo de 1 m.
#[test]
fn the_low_band_floor_is_the_book() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../content/chapters/acoes-corpo-e-movimento.md");
    let text = std::fs::read_to_string(path).unwrap_or_default();
    assert!(text.contains(
        "No tabuleiro, a faixa Rente vai de 50 cm até 2 m para um corpo de 1,70 m, na proporção da altura de quem \
         voa, e nunca acaba abaixo de 1 m: todo voador tem pelo menos a faixa de 50 cm a 1 m."
    ));
    assert_eq!(
        (
            FLY_MIN_CM,
            low_band_cm(170),
            LOW_BAND_MIN_CM,
            low_band_cm(60)
        ),
        (50, 200, 100, 100)
    );
}
