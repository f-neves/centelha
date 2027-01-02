//! CB11 (R63, pergunta 114): a cobertura por muro e chão, vista do olho de quem ataca. Os limites de 30% e 70%
//! com o empate para quem defende, o limítrofe a menos de 5 pontos, e o total só sem linha de visão.

use proptest::prelude::*;

use centelha_grid::Point;
use centelha_grid::ground::{Ground, GroundLevel, Slope};
use centelha_grid::path::Wall;
use centelha_grid::sight::{CoverLevel, CoverReading, Sight, Viewer};
use centelha_grid::stance::Stance;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn at(x: i32, foot: i32, height: i32) -> Viewer {
    Viewer {
        pos: p(x, 0),
        radius: 25,
        foot,
        height,
        stance: Stance::Upright,
    }
}

/// Uma mureta fina em x = 200, larga em y, da base 0 ao topo `top`.
fn low_wall(top: i32) -> Sight {
    let w = Wall::new(p(200, -1000), p(200, 1000), 0)
        .and_then(|w| w.with_heights(0, top))
        .unwrap_or_else(|_| bad("muro"));
    Sight::new(&[w])
}

/// O atacante de 1 m em x = 0 e o alvo de 1 m em x = 400: a mureta fica no meio do raio, e o raio do olho
/// (100 cm) à altura `z` do alvo passa nela a `(100 + z) / 2`. Tapa as fatias com `z <= 2·topo − 100`.
fn behind(top: i32) -> CoverReading {
    low_wall(top).cover(None, at(0, 0, 100), at(400, 0, 100))
}

fn reading(millis: u32, level: CoverLevel, borderline: bool) -> CoverReading {
    CoverReading {
        millis,
        level,
        borderline,
    }
}

#[test]
fn the_limits_go_to_who_defends() {
    // 30 de 100 fatias: exatamente 30% já é parcial; 28%, não, e é limítrofe
    assert_eq!(behind(65), reading(300, CoverLevel::Partial, true));
    assert_eq!(behind(64), reading(280, CoverLevel::Open, true));
    // 70% exatos já é pesada, e limítrofe; 68% é parcial, limítrofe
    assert_eq!(behind(85), reading(700, CoverLevel::Heavy, true));
    assert_eq!(behind(84), reading(680, CoverLevel::Partial, true));
    // longe dos limites
    assert_eq!(behind(60), reading(200, CoverLevel::Open, false));
    assert_eq!(behind(75), reading(500, CoverLevel::Partial, false));
    assert_eq!(behind(95), reading(900, CoverLevel::Heavy, false));
    // a 6 pontos do limite não é limítrofe; a 4, é
    assert_eq!(behind(62), reading(240, CoverLevel::Open, false));
    assert_eq!(behind(63), reading(260, CoverLevel::Open, true));
    assert_eq!(behind(68), reading(360, CoverLevel::Partial, false));
    // a 5 pontos exatos também não: com o olho a 101 cm, a mureta tapa z <= 2·topo − 101
    let odd = |top| low_wall(top).cover(None, at(0, 0, 101), at(400, 0, 100));
    assert_eq!(odd(63), reading(250, CoverLevel::Open, false));
    assert_eq!(odd(68), reading(350, CoverLevel::Partial, false));
    assert_eq!(odd(83), reading(650, CoverLevel::Partial, false));
    assert_eq!(odd(88), reading(750, CoverLevel::Heavy, false));
}

#[test]
fn total_is_only_without_any_line_of_sight() {
    // topo 99: 98% coberto, e os 49 pontos da visão (até 93 cm) ficam todos tapados; sem linha de visão, total
    let r = behind(99);
    assert_eq!(
        (r.millis, r.level, r.borderline),
        (980, CoverLevel::Total, false)
    );
    assert!(!low_wall(99).sees_with_height(None, at(0, 0, 100), at(400, 0, 100)));
    // uma mureta alta tapa tudo
    assert_eq!(behind(500), reading(1000, CoverLevel::Total, false));
    // e um muro de altura cheia também
    let full =
        Sight::new(&[Wall::new(p(200, -1000), p(200, 1000), 0).unwrap_or_else(|_| bad("muro"))]);
    assert_eq!(
        full.cover(None, at(0, 0, 100), at(400, 0, 100)),
        reading(1000, CoverLevel::Total, false)
    );
    // sem nada no caminho, nada cobre
    assert_eq!(
        Sight::new(&[]).cover(None, at(0, 0, 100), at(400, 0, 100)),
        reading(0, CoverLevel::Open, false)
    );
}

#[test]
fn seven_thin_beams_hide_the_sight_points_but_not_the_body() {
    // vigas finas no meio do caminho, cada uma tapando poucos centímetros em volta de uma das 7 alturas que a
    // visão olha (7, 21, 36, 50, 64, 79 e 93 cm no alvo de 1 m): a visão não acha linha, e é total, mas só 33
    // fatias de 100 ficam tapadas; o total não é limítrofe
    let beam = |base: i32, top: i32| {
        Wall::new(p(200, -1000), p(200, 1000), 0)
            .and_then(|w| w.with_heights(base, top))
            .unwrap_or_else(|_| bad("viga"))
    };
    let beams: Vec<Wall> = [53, 60, 68, 75, 82, 89]
        .iter()
        .map(|&b| beam(b, b + 2))
        .chain([beam(96, 97)])
        .collect();
    let r = Sight::new(&beams).cover(None, at(0, 0, 100), at(400, 0, 100));
    assert_eq!(r, reading(330, CoverLevel::Total, false));
}

#[test]
fn a_person_behind_a_one_metre_wall() {
    // humano contra humano (1,70 m, olho a 170 cm), a mureta de 1 m no meio: o raio passa nela a (170 + z) / 2,
    // e tapa z <= 30, ou 30 de 170 fatias: 176,5, arredondado para cima
    let s = low_wall(100);
    assert_eq!(
        s.cover(None, at(0, 0, 170), at(400, 0, 170)),
        reading(177, CoverLevel::Open, false)
    );
    // agachado atrás dela (1 m de corpo), o mesmo raio do olho a 170 tapa z <= 30 de 100: parcial
    assert_eq!(
        s.cover(None, at(0, 0, 170), at(400, 0, 100)),
        reading(300, CoverLevel::Partial, true)
    );
    // colado à mureta, do outro lado (o alvo a 5 cm dela), ela cobre quase o que tem de altura
    let close = s.cover(None, at(0, 0, 170), at(230, 0, 170));
    assert_eq!(close.level, CoverLevel::Partial);
    assert!(close.millis > 500 && close.millis < 600, "{close:?}");
}

#[test]
fn the_ground_covers_like_a_wall() {
    // um palco de 3 m entre x 100 e 300: quem está atrás dele, no chão, fica sem linha de visão; quem é mais alto
    // que o palco aparece por cima, com cobertura
    let g = Ground::new(vec![GroundLevel::new(
        vec![p(100, -1000), p(300, -1000), p(300, 1000), p(100, 1000)],
        Slope::Flat(300),
    )]);
    let s = Sight::new(&[]);
    assert_eq!(
        s.cover(Some(&g), at(0, 0, 170), at(400, 0, 170)).level,
        CoverLevel::Total
    );
    let giant = s.cover(Some(&g), at(0, 0, 600), at(400, 0, 600));
    assert!(
        giant.level >= CoverLevel::Partial && giant.level < CoverLevel::Total,
        "{giant:?}"
    );
    // em cima do palco, o alvo fica à vista inteiro de quem também está em cima
    assert_eq!(
        s.cover(Some(&g), at(150, 300, 170), at(250, 300, 170)),
        reading(0, CoverLevel::Open, false)
    );
}

#[test]
fn the_feet_rise_to_the_floor_and_the_body_has_one_centimetre_at_least() {
    // no palco de 3 m, com o pé dado em 0, os dois contam do chão do palco: nada cobre
    let g = Ground::new(vec![GroundLevel::new(
        vec![p(100, -1000), p(300, -1000), p(300, 1000), p(100, 1000)],
        Slope::Flat(300),
    )]);
    let s = Sight::new(&[]);
    let open = reading(0, CoverLevel::Open, false);
    assert_eq!(s.cover(Some(&g), at(150, 0, 170), at(250, 300, 170)), open);
    assert_eq!(s.cover(Some(&g), at(150, 300, 170), at(250, 0, 170)), open);
    // o corpo de altura 0 vale 1 cm, numa fatia só, que a mureta tapa
    assert_eq!(behind_body(65, 0), reading(1000, CoverLevel::Total, false));
}

fn behind_body(top: i32, height: i32) -> CoverReading {
    low_wall(top).cover(None, at(0, 0, 100), at(400, 0, height))
}

#[test]
fn a_tall_body_is_seen_in_256_slices() {
    // o alvo de 5,12 m em 256 fatias de 2 cm, olhadas nas alturas ímpares (1, 3, ..., 511); o atacante de 5,11 m
    // e uma mureta de 4,34 m a 1/4 do caminho: o raio tapa z <= 511 − 4·(511 − 434) = 203, ou 102 fatias
    let w = Wall::new(p(100, -1000), p(100, 1000), 0)
        .and_then(|w| w.with_heights(0, 434))
        .unwrap_or_else(|_| bad("muro"));
    let r = Sight::new(&[w]).cover(None, at(0, 0, 511), at(400, 0, 512));
    assert_eq!(r, reading(399, CoverLevel::Partial, false));
}

#[test]
fn when_only_the_target_sees_it_is_heavy_and_not_total() {
    // uma viga de 40 a 75 cm no meio do caminho: do olho do atacante (100 cm), o raio a qualquer altura do alvo de
    // 50 cm passa nela a (100 + z) / 2, entre 50,5 e 75, e fica tapado; do olho do alvo (50 cm), o raio à altura 7
    // do atacante passa a 28,5, abaixo da viga. A visão vale nos dois sentidos (CB3): as peças se veem, e a
    // cobertura é pesada com tudo coberto
    let beam = Wall::new(p(200, -1000), p(200, 1000), 0)
        .and_then(|w| w.with_heights(40, 75))
        .unwrap_or_else(|_| bad("viga"));
    let s = Sight::new(&[beam]);
    let (attacker, target) = (at(0, 0, 100), at(400, 0, 50));
    assert!(s.sees_with_height(None, attacker, target));
    assert_eq!(
        s.cover(None, attacker, target),
        reading(1000, CoverLevel::Heavy, false)
    );
    // ao contrário, do olho de 50 cm, a viga tapa o atacante de antes de z = 30 a 100: 71 de 100 fatias
    assert_eq!(
        s.cover(None, target, attacker),
        reading(710, CoverLevel::Heavy, true)
    );
}

#[test]
fn the_same_place_is_not_covered() {
    let s = low_wall(500);
    assert_eq!(
        s.cover(None, at(400, 0, 170), at(400, 0, 170)),
        reading(0, CoverLevel::Open, false)
    );
}

fn coord() -> impl Strategy<Value = i32> {
    -1_000..1_000i32
}

fn viewer() -> impl Strategy<Value = Viewer> {
    (coord(), coord(), 0..60i32, -50..400i32, -5..400i32).prop_map(
        |(x, y, radius, foot, height)| Viewer {
            pos: p(x, y),
            radius,
            foot,
            height,
            stance: Stance::Upright,
        },
    )
}

fn wall() -> impl Strategy<Value = Wall> {
    (
        coord(),
        coord(),
        coord(),
        coord(),
        0..60i32,
        prop::option::of((-100..300i32, 1..400i32)),
    )
        .prop_map(|(ax, ay, bx, by, t, h)| {
            let w = Wall::new(p(ax, ay), p(bx, by), t).unwrap_or_else(|_| bad("muro"));
            h.map_or(w, |(base, up)| {
                w.with_heights(base, base + up)
                    .unwrap_or_else(|_| bad("alturas"))
            })
        })
}

fn ground() -> impl Strategy<Value = Option<Ground>> {
    prop_oneof![
        Just(None),
        (coord(), coord(), 1..800i32, -100..400i32).prop_map(|(x, y, s, z)| Some(Ground::new(
            vec![GroundLevel::new(
                vec![p(x, y), p(x + s, y), p(x + s, y + s), p(x, y + s)],
                Slope::Flat(z)
            )]
        ))),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn total_is_exactly_no_line_of_sight(
        walls in prop::collection::vec(wall(), 0..4), g in ground(), a in viewer(), b in viewer(),
    ) {
        let s = Sight::new(&walls);
        let r = s.cover(g.as_ref(), a, b);
        prop_assert_eq!(r.level == CoverLevel::Total, !s.sees_with_height(g.as_ref(), a, b));
        prop_assert!(r.millis <= 1000);
    }

    #[test]
    fn a_taller_wall_never_covers_less(
        ax in coord(), ay in coord(), bx in coord(), by in coord(), t in 0..60i32, base in -100..300i32,
        up in 1..400i32, more in 0..400i32, g in ground(), a in viewer(), b in viewer(),
    ) {
        let w = Wall::new(p(ax, ay), p(bx, by), t).unwrap_or_else(|_| bad("muro"));
        let low = w.with_heights(base, base + up).unwrap_or_else(|_| bad("alturas"));
        let high = w.with_heights(base, base + up + more).unwrap_or_else(|_| bad("alturas"));
        let (r1, r2) = (Sight::new(&[low]).cover(g.as_ref(), a, b), Sight::new(&[high]).cover(g.as_ref(), a, b));
        prop_assert!(r1.millis <= r2.millis && r1.level <= r2.level, "{r1:?} {r2:?}");
    }

    #[test]
    fn another_wall_never_covers_less(
        walls in prop::collection::vec(wall(), 0..3), extra in wall(), g in ground(), a in viewer(), b in viewer(),
    ) {
        let mut more = walls.clone();
        more.push(extra);
        let r1 = Sight::new(&walls).cover(g.as_ref(), a, b);
        let r2 = Sight::new(&more).cover(g.as_ref(), a, b);
        prop_assert!(r1.millis <= r2.millis && r1.level <= r2.level, "{r1:?} {r2:?}");
    }

    #[test]
    fn the_limits_and_the_warning_follow_the_fraction(
        walls in prop::collection::vec(wall(), 0..4), g in ground(), a in viewer(), b in viewer(),
    ) {
        let r = Sight::new(&walls).cover(g.as_ref(), a, b);
        if r.level != CoverLevel::Total {
            let level = if r.millis >= 700 {
                CoverLevel::Heavy
            } else if r.millis >= 300 {
                CoverLevel::Partial
            } else {
                CoverLevel::Open
            };
            prop_assert_eq!(r.level, level);
            prop_assert_eq!(r.borderline, r.millis.abs_diff(300) < 50 || r.millis.abs_diff(700) < 50);
        } else {
            prop_assert!(!r.borderline);
        }
    }
}
