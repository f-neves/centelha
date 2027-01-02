//! O índice de um olho (`Sight::eye`): o par que ele dá como tapado nos dois sentidos nunca se vê pelo
//! `Sight::sees_with_height`. A vista usa o índice antes da conta dos raios, e a resposta tem de ser a mesma.

use centelha_grid::Point;
use centelha_grid::ground::{Ground, GroundLevel, Slope};
use centelha_grid::path::Wall;
use centelha_grid::sight::{Sight, Viewer};
use centelha_grid::stance::Stance;
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn wall(a: (i32, i32), b: (i32, i32), thickness: i32) -> Option<Wall> {
    Wall::new(p(a.0, a.1), p(b.0, b.1), thickness).ok()
}

/// A resposta com o índice na frente, como a vista faz: o par tapado nos dois sentidos não se vê; o resto vai à
/// conta. O índice dos olhos `ea` e `eb` passa de um par ao outro, com o último muro que tapou.
fn filtered(
    s: &Sight,
    g: Option<&Ground>,
    (a, ea): (Viewer, &mut centelha_grid::sight::Eye),
    (b, eb): (Viewer, &mut centelha_grid::sight::Eye),
) -> (bool, bool) {
    let hidden = ea.covers(b.pos, b.radius) && eb.covers(a.pos, a.radius);
    (hidden, !hidden && s.sees_with_height(g, a, b))
}

/// Uma parede em x = `x`, de y 0 a 2000, cortada nos pontos `cuts` (em ordem ou não), com frestas `gaps` entre
/// os pedaços, de espessura `thickness`; alguns pedaços com base e topo.
fn split_wall(x: i32, cuts: &[i32], gap: i32, thickness: i32, low: &[bool]) -> Vec<Wall> {
    let mut ends: Vec<i32> = cuts.iter().map(|&c| c.clamp(0, 2000)).collect();
    ends.push(0);
    ends.push(2000);
    ends.sort_unstable();
    ends.dedup();
    ends.windows(2)
        .enumerate()
        .filter_map(|(i, w)| {
            let piece = wall((x, w[0]), (x, (w[1] - gap).max(w[0])), thickness)?;
            if low.get(i).copied().unwrap_or(false) {
                piece.with_heights(0, 120).ok()
            } else {
                Some(piece)
            }
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Peças dos dois lados de uma parede cortada (pedaços de altura cheia ou baixos, com ou sem fresta, com
    /// espessura de 0 a 40), mais muros soltos e, às vezes, um palco no chão: com o índice na frente, a resposta
    /// é a do `sees_with_height` para todo par, com os índices reaproveitados de par em par.
    #[test]
    fn the_eye_gives_the_same_answer(
        cuts in prop::collection::vec(0_i32..=2000, 0..12),
        gap in prop_oneof![Just(0_i32), 0_i32..=60],
        thickness in 0_i32..=40,
        low in prop::collection::vec(prop::bool::weighted(0.2), 13),
        loose in prop::collection::vec((0_i32..=2000, 0_i32..=2000, -300_i32..=300, -300_i32..=300, 0_i32..=30, any::<bool>()), 0..5),
        left in prop::collection::vec((0_i32..=990, 0_i32..=2000, 1_i32..=80, 1_i32..=400), 1..5),
        right in prop::collection::vec((1010_i32..=2000, 0_i32..=2000, 1_i32..=80, 1_i32..=400), 1..5),
        stage in prop::option::of((0_i32..=1500, 1_i32..=500, 0_i32..=300)),
    ) {
        let mut walls = split_wall(1000, &cuts, gap, thickness, &low);
        walls.extend(loose.iter().filter_map(|&(x, y, dx, dy, t, half)| {
            let w = wall((x, y), (x + dx, y + dy), t)?;
            if half { w.with_heights(50, 200).ok() } else { Some(w) }
        }));
        let s = Sight::new(&walls);
        let ground = stage.map(|(x0, w, z)| {
            Ground::new(vec![GroundLevel::new(
                vec![p(x0, 0), p(x0 + w, 0), p(x0 + w, 2000), p(x0, 2000)],
                Slope::Flat(z),
            )])
        });
        let g = ground.as_ref();
        let viewer = |&(x, y, r, h): &(i32, i32, i32, i32)| Viewer { pos: p(x, y), radius: r, foot: 0, height: h, stance: Stance::Upright };
        let a: Vec<Viewer> = left.iter().map(viewer).collect();
        let b: Vec<Viewer> = right.iter().map(viewer).collect();
        let mut ea: Vec<_> = a.iter().map(|v| s.eye(v.pos)).collect();
        let mut eb: Vec<_> = b.iter().map(|v| s.eye(v.pos)).collect();
        for (&va, e1) in a.iter().zip(ea.iter_mut()) {
            for (&vb, e2) in b.iter().zip(eb.iter_mut()) {
                let (_, got) = filtered(&s, g, (va, e1), (vb, e2));
                prop_assert_eq!(got, s.sees_with_height(g, va, vb));
            }
        }
    }

    /// Em qualquer lugar, com muros quaisquer: o índice nunca dá como tapada a peça que se vê.
    #[test]
    fn the_eye_never_hides_what_is_seen(
        walls in prop::collection::vec((0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=40, any::<bool>()), 0..8),
        pieces in prop::collection::vec((0_i32..=1000, 0_i32..=1000, 1_i32..=200, 1_i32..=300), 2..6),
    ) {
        let ws: Vec<Wall> = walls.iter().filter_map(|&(x0, y0, x1, y1, t, half)| {
            let w = wall((x0, y0), (x1, y1), t)?;
            if half { w.with_heights(0, 100).ok() } else { Some(w) }
        }).collect();
        let s = Sight::new(&ws);
        let vs: Vec<Viewer> = pieces.iter().map(|&(x, y, r, h)| Viewer { pos: p(x, y), radius: r, foot: 0, height: h, stance: Stance::Upright }).collect();
        let mut eyes: Vec<_> = vs.iter().map(|v| s.eye(v.pos)).collect();
        for i in 0..vs.len() {
            for j in 0..vs.len() {
                if i == j {
                    continue;
                }
                let (lo, hi) = eyes.split_at_mut(i.max(j));
                let (ei, ej) = if i < j { (&mut lo[i], &mut hi[0]) } else { (&mut hi[0], &mut lo[j]) };
                let (_, got) = filtered(&s, None, (vs[i], ei), (vs[j], ej));
                prop_assert_eq!(got, s.sees_with_height(None, vs[i], vs[j]));
            }
        }
    }

    /// Um ponto do chão que o índice dá como tapado não se vê, de altura nenhuma.
    #[test]
    fn the_eye_never_hides_a_seen_point(
        walls in prop::collection::vec((0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=40, any::<bool>()), 0..8),
        eye in (0_i32..=1000, 0_i32..=1000, 1_i32..=300),
        points in prop::collection::vec((0_i32..=1000, 0_i32..=1000), 1..20),
    ) {
        let ws: Vec<Wall> = walls.iter().filter_map(|&(x0, y0, x1, y1, t, half)| {
            let w = wall((x0, y0), (x1, y1), t)?;
            if half { w.with_heights(0, 100).ok() } else { Some(w) }
        }).collect();
        let s = Sight::new(&ws);
        let at = p(eye.0, eye.1);
        let mut index = s.eye(at);
        for (x, y) in points {
            let hidden = index.hides(p(x, y));
            prop_assert!(!(hidden && s.clear_with_height(None, at, eye.2, p(x, y), 0)));
        }
    }
}

/// O índice resolve sem a conta o caso que ele existe para cortar: a parede inteira, a parede em 64 pedaços
/// que se tocam e a parede com a porta fechada. E não resolve o que precisa da conta: a parede baixa, e a
/// fresta. E duas peças no mesmo ponto se veem, com a parede onde for.
#[test]
fn the_eye_hides_behind_full_walls() {
    let a = Viewer {
        pos: p(300, 700),
        radius: 25,
        foot: 0,
        height: 170,
        stance: Stance::Upright,
    };
    let b = Viewer {
        pos: p(1700, 1300),
        radius: 25,
        foot: 0,
        height: 170,
        stance: Stance::Upright,
    };
    let cuts: Vec<i32> = (1..64).map(|k| k * 2000 / 64).collect();
    for (walls, hidden) in [
        (split_wall(1000, &[], 0, 10, &[]), true),
        (split_wall(1000, &cuts, 0, 10, &[]), true),
        (split_wall(1000, &[900, 1000], 0, 0, &[]), true),
        (split_wall(1000, &[], 0, 10, &[true]), false),
        (split_wall(1000, &[1000], 40, 10, &[]), false),
    ] {
        let s = Sight::new(&walls);
        let (mut ea, mut eb) = (s.eye(a.pos), s.eye(b.pos));
        let (got, _) = filtered(&s, None, (a, &mut ea), (b, &mut eb));
        assert_eq!(got, hidden, "{} muros", walls.len());
        if got {
            assert!(!s.sees_with_height(None, a, b));
        }
    }
    let s = Sight::new(&split_wall(1000, &[], 0, 10, &[]));
    let same = Viewer { radius: 40, ..b };
    let (mut ea, mut eb) = (s.eye(b.pos), s.eye(same.pos));
    assert_eq!(
        filtered(&s, None, (b, &mut ea), (same, &mut eb)),
        (false, true)
    );
}

/// A fresta de 1 cm: dois muros de espessura 0 na reta x = 1000, um de y 1 a 1000 e outro de y −1000 a 0. O raio
/// de (0,0) a (2000,1) passa a 0,5 cm da ponta de cada um, sem tocar nenhum: as peças se veem, e o índice não
/// pode dar o par como tapado.
#[test]
fn the_eye_leaves_a_one_cm_gap_to_the_rays() {
    let walls: Vec<Wall> = [
        wall((1000, 1), (1000, 1000), 0),
        wall((1000, -1000), (1000, 0), 0),
    ]
    .into_iter()
    .map(|w| w.unwrap_or_else(|| bad("muro")))
    .collect();
    let s = Sight::new(&walls);
    let at = |x, y| Viewer {
        pos: p(x, y),
        radius: 1,
        foot: 0,
        height: 170,
        stance: Stance::Upright,
    };
    let (a, b) = (at(0, 0), at(2000, 1));
    assert!(s.sees_with_height(None, a, b));
    let (mut ea, mut eb) = (s.eye(a.pos), s.eye(b.pos));
    assert_eq!(
        filtered(&s, None, (a, &mut ea), (b, &mut eb)),
        (false, true)
    );
}
