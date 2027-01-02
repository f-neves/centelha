//! CB3 com altura (fatia 5b): o olho no topo da peça (R73, A1), a peça caída na menor dimensão (A2), e o chão
//! tapando o raio que passa abaixo dele.

use centelha_grid::Point;
use centelha_grid::ground::{Ground, GroundLevel, Shade, Slope};
use centelha_grid::path::Wall;
use centelha_grid::sight::{Sight, Viewer, column_heights, lying_height};
use centelha_grid::stance::Stance;
use proptest::prelude::*;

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

fn open() -> Sight {
    Sight::new(&[])
}

fn at(x: i32, foot: i32, height: i32) -> Viewer {
    Viewer {
        pos: p(x, 500),
        radius: 25,
        foot,
        height,
        stance: Stance::Upright,
    }
}

/// Um palco de 3 m de `x0` a `x1`, largo em y.
fn stage(x0: i32, x1: i32) -> Ground {
    Ground::new(vec![GroundLevel::new(
        rect(x0, 0, x1, 1000),
        Slope::Flat(300),
    )])
}

#[test]
fn a_stage_hides_who_is_behind_it() {
    let g = stage(400, 600);
    let s = open();
    // os dois no chão, de 1,70 m, com o palco de 3 m entre eles
    assert!(!s.sees_with_height(Some(&g), at(0, 0, 170), at(1000, 0, 170)));
    // quem é mais alto que o palco vê por cima
    assert!(s.sees_with_height(Some(&g), at(0, 0, 600), at(1000, 0, 170)));
    // quem está em cima do palco vê e é visto
    assert!(s.sees_with_height(Some(&g), at(0, 0, 170), at(500, 300, 170)));
}

#[test]
fn the_edge_of_a_high_platform_hides_who_is_close_below() {
    // a pesquisa 12, §2.5: atirador num palco de 3 m, a 2 m da borda; o alvo de 1,80 m no chão, 1 m depois
    // dela, fica todo abaixo do raio (a borda tapa até 2,15 m); a 4 m da borda, aparece
    let g = stage(0, 1000);
    let s = open();
    let shooter = at(800, 300, 170);
    assert!(!s.sees_with_height(Some(&g), shooter, at(1100, 0, 180)));
    assert!(s.sees_with_height(Some(&g), shooter, at(1400, 0, 180)));
    // a conta da coluna do centro: o raio passa na borda (t = 2/3) acima de 3 m só de 215 cm para cima
    assert_eq!(
        g.shade(p(800, 500), 470, p(1100, 500)),
        Shade::Below {
            floor: 215,
            ceil: 215
        }
    );
}

#[test]
fn a_low_wall_of_ground_lets_a_tall_one_look_over() {
    // uma mureta de 1 m (um nível de 1 m de largura): o de 1,70 m vê o de 1,70 m do outro lado
    let g = Ground::new(vec![GroundLevel::new(
        rect(495, 0, 505, 1000),
        Slope::Flat(100),
    )]);
    let s = open();
    assert!(s.sees_with_height(Some(&g), at(0, 0, 170), at(1000, 0, 170)));
    // a peça caída (30 cm) atrás da mureta, perto dela, some
    let lying = lying_height(60, 180, 170);
    assert_eq!(lying, 60);
    assert!(!s.sees_with_height(Some(&g), at(0, 0, 170), at(560, 0, lying)));
}

#[test]
fn walls_still_hide_from_base_to_top() {
    let w = Wall::new(p(500, 0), p(500, 1000), 10).unwrap_or_else(|_| bad("muro"));
    let s = Sight::new(&[w]);
    let g = stage(2000, 2100);
    assert!(!s.sees_with_height(Some(&g), at(0, 0, 600), at(1000, 0, 170)));
}

#[test]
fn the_column_heights_are_the_middles_of_seven_bands() {
    assert_eq!(column_heights(0, 170), [12, 36, 61, 85, 109, 134, 158]);
    assert_eq!(column_heights(100, 14), [101, 103, 105, 107, 109, 111, 113]);
    // o meio exato arredonda para cima
    assert_eq!(column_heights(0, 1), [0, 0, 0, 1, 1, 1, 1]);
}

#[test]
fn a_wall_with_heights_hides_only_between_them() {
    let low = |base: i32, top: i32| {
        Wall::new(p(500, 0), p(500, 1000), 10)
            .and_then(|w| w.with_heights(base, top))
            .unwrap_or_else(|_| bad("muro"))
    };
    // a mureta de 1 m: os de 1,70 m se veem por cima; o caído (40 cm) logo atrás dela some
    let s = Sight::new(&[low(0, 100)]);
    assert!(s.sees_with_height(None, at(0, 0, 170), at(1000, 0, 170)));
    assert!(!s.sees_with_height(None, at(0, 0, 40), at(560, 0, 40)));
    // a viga de 2 a 3 m: quem está embaixo dela se vê
    let s = Sight::new(&[low(200, 300)]);
    assert!(s.sees_with_height(None, at(0, 0, 170), at(1000, 0, 170)));
    // a mureta de altura cheia tapa todos
    let full = Wall::new(p(500, 0), p(500, 1000), 10).unwrap_or_else(|_| bad("muro"));
    assert!(!Sight::new(&[full]).sees_with_height(None, at(0, 0, 600), at(1000, 0, 600)));
    // base no topo ou acima é recusada
    assert!(full.with_heights(100, 100).is_err());
    assert_eq!(full.heights(), None);
    assert_eq!(low(0, 100).heights(), Some((0, 100)));
}

#[test]
fn under_a_beam_growing_can_hide() {
    // a viga de 2 m a 4,5 m no meio: os de 1,70 m se veem por baixo dela; os de 4 m, não, porque todo raio entre
    // eles passa na altura da viga. Por isso "crescer nunca esconde" só vale sem muro com base e topo
    let beam = Wall::new(p(500, 0), p(500, 1000), 10)
        .and_then(|w| w.with_heights(200, 450))
        .unwrap_or_else(|_| bad("viga"));
    let s = Sight::new(&[beam]);
    assert!(s.sees_with_height(None, at(0, 0, 170), at(1000, 0, 170)));
    assert!(!s.sees_with_height(None, at(0, 0, 400), at(1000, 0, 400)));
}

#[test]
fn the_point_ray_touches_the_ground_and_not_below() {
    // a rampa de 1 em 4 (de 0 em x = 0 a 100 em x = 400): no meio, o chão é 50 exato
    let ramp = Ground::new(vec![GroundLevel::new(
        rect(-100, -100, 600, 100),
        Slope::Ramp {
            from: p(0, 0),
            z_from: 0,
            to: p(400, 0),
            z_to: 100,
        },
    )]);
    // um plano de 30
    let flat = Ground::new(vec![GroundLevel::new(
        rect(-100, -100, 600, 100),
        Slope::Flat(30),
    )]);
    let s = open();
    for (g, eye_z, z) in [(&ramp, 170, 50), (&flat, 200, 30)] {
        // o raio chega ao chão exatamente no ponto: livre; um centímetro abaixo, tapado
        assert!(s.clear_with_height(Some(g), p(0, 0), eye_z, p(200, 0), z));
        assert!(!s.clear_with_height(Some(g), p(0, 0), eye_z, p(200, 0), z - 1));
    }
}

#[test]
fn lying_is_the_smallest_dimension() {
    assert_eq!(lying_height(50, 180, 170), 50);
    assert_eq!(lying_height(300, 200, 80), 80);
    assert_eq!(lying_height(0, 10, 10), 1);
}

proptest! {
    // num chão plano (sem níveis, ou um nível só, plano, cobrindo tudo), a visão com altura é a plana
    #[test]
    fn flat_ground_sees_like_the_flat_sight(
        (ax, ay, bx, by) in (0_i32..=2000, 0_i32..=2000, 0_i32..=2000, 0_i32..=2000),
        (ra, rb) in (1_i32..=100, 1_i32..=100),
        (ha, hb) in (1_i32..=400, 1_i32..=400),
        z in -200_i32..=200,
        wall in (0_i32..=2000, 0_i32..=2000, 0_i32..=2000, 0_i32..=2000, 0_i32..=40),
    ) {
        let walls: Vec<Wall> = Wall::new(p(wall.0, wall.1), p(wall.2, wall.3), wall.4).into_iter().collect();
        let s = Sight::new(&walls);
        // um muro de base e topo longe de tudo obriga a conta dos 49 pontos, que tem de dar o mesmo
        let mut far = walls.clone();
        far.extend(Wall::new(p(30000, 30000), p(30100, 30000), 10).and_then(|w| w.with_heights(0, 100)));
        let s49 = Sight::new(&far);
        let a = Viewer { pos: p(ax, ay), radius: ra, foot: z, height: ha, stance: Stance::Upright };
        let b = Viewer { pos: p(bx, by), radius: rb, foot: z, height: hb, stance: Stance::Upright };
        let flat = s.sees(a.pos, ra, b.pos, rb);
        let one = Ground::new(vec![GroundLevel::new(rect(-200, -200, 2200, 2200), Slope::Flat(z))]);
        prop_assert_eq!(s.sees_with_height(Some(&one), a, b), flat);
        prop_assert_eq!(s.sees_with_height(None, a, b), flat);
        prop_assert_eq!(s49.sees_with_height(None, a, b), flat);
        prop_assert_eq!(s49.sees_with_height(Some(&one), a, b), flat);
    }

    // crescer nunca esconde: o olho mais alto só levanta o raio (no ponto t, sobe (1 - t) vezes o que o olho
    // subiu), e o topo mais alto só aumenta a coluna
    #[test]
    fn growing_never_hides(
        (ax, bx) in (0_i32..=1000, 0_i32..=1000),
        (fa, fb) in (0_i32..=300, 0_i32..=300),
        (ha, hb, grow) in (1_i32..=400, 1_i32..=400, 0_i32..=300),
        levels in prop::collection::vec((0_i32..=1000, 1_i32..=300, 0_i32..=500, any::<bool>()), 1..4),
    ) {
        let g = Ground::new(levels.iter().map(|&(x0, w, z, ramp)| {
            let slope = if ramp {
                Slope::Ramp { from: p(x0, 500), z_from: 0, to: p(x0 + w, 500), z_to: z }
            } else {
                Slope::Flat(z)
            };
            GroundLevel::new(rect(x0, 0, x0 + w, 1000), slope)
        }).collect());
        let s = open();
        let (a, b) = (at(ax, fa, ha), at(bx, fb, hb));
        if s.sees_with_height(Some(&g), a, b) {
            prop_assert!(s.sees_with_height(Some(&g), at(ax, fa, ha + grow), b));
            prop_assert!(s.sees_with_height(Some(&g), a, at(bx, fb, hb + grow)));
        }
    }

    // de pé em qualquer ponto de uma rampa (no trecho plano dela), com o pé pelo `floor_at`, a peça é sempre
    // vista por quem está a até 1 m na mesma rampa, sem nada no meio, qualquer que seja a altura das duas
    #[test]
    fn a_piece_on_a_ramp_is_seen_from_close(
        (fx, fy, vx, vy) in (-200_i32..=200, -200_i32..=200, -400_i32..=400, -400_i32..=400),
        (z0, dz) in (-300_i32..=300, -400_i32..=400),
        (ax, ay) in (-150_i32..=150, -150_i32..=150),
        (dx, dy) in (-70_i32..=70, -70_i32..=70),
        (ha, hb, ra, rb) in (1_i32..=400, 1_i32..=400, 1_i32..=60, 1_i32..=60),
    ) {
        if (vx, vy) == (0, 0) {
            return Ok(());
        }
        // o eixo atravessa todo o quadro: o chão é um plano só em volta das peças
        let from = p(fx - 10 * vx.signum() * 200, fy - 10 * vy.signum() * 200);
        let to = p(fx + 10 * vx.signum() * 200 + vx, fy + 10 * vy.signum() * 200 + vy);
        let g = Ground::new(vec![GroundLevel::new(
            rect(-5000, -5000, 5000, 5000),
            Slope::Ramp { from, z_from: z0, to, z_to: z0 + dz },
        )]);
        let (pa, pb) = (p(ax, ay), p(ax + dx, ay + dy));
        let a = Viewer { pos: pa, radius: ra, foot: g.floor_at(pa), height: ha, stance: Stance::Upright };
        let b = Viewer { pos: pb, radius: rb, foot: g.floor_at(pb), height: hb, stance: Stance::Upright };
        prop_assert!(open().sees_with_height(Some(&g), a, b));
    }

    // a resposta é a mesma trocando as duas peças: basta uma ver a outra
    #[test]
    fn swapping_the_pieces_gives_the_same(
        (ax, ay, bx, by) in (0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=1000),
        (fa, fb) in (0_i32..=300, 0_i32..=300),
        (ha, hb) in (1_i32..=400, 1_i32..=400),
        levels in prop::collection::vec((0_i32..=1000, 1_i32..=300, 0_i32..=500, any::<bool>()), 0..4),
        walls in prop::collection::vec((0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=300, 1_i32..=300), 0..3),
    ) {
        let g = Ground::new(levels.iter().map(|&(x0, w, z, ramp)| {
            let slope = if ramp {
                Slope::Ramp { from: p(x0, 500), z_from: 0, to: p(x0 + w, 500), z_to: z }
            } else {
                Slope::Flat(z)
            };
            GroundLevel::new(rect(x0, 0, x0 + w, 1000), slope)
        }).collect());
        let ws: Vec<Wall> = walls.iter().filter_map(|&(x0, y0, x1, y1, base, tall)| {
            Wall::new(p(x0, y0), p(x1, y1), 10).and_then(|w| w.with_heights(base, base + tall)).ok()
        }).collect();
        let s = Sight::new(&ws);
        let a = Viewer { pos: p(ax, ay), radius: 25, foot: fa, height: ha, stance: Stance::Upright };
        let b = Viewer { pos: p(bx, by), radius: 25, foot: fb, height: hb, stance: Stance::Upright };
        prop_assert_eq!(s.sees_with_height(Some(&g), a, b), s.sees_with_height(Some(&g), b, a));
    }
}
