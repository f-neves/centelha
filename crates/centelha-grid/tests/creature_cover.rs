//! CB11 (R63, pergunta 114; R80, GitLab 198): a criatura no caminho cobre até parcial, e com muro vale o maior
//! dos dois. Os casos da tarefa e as bordas exatas do raio contra o corpo, à mão; depois as propriedades.

use proptest::prelude::*;

use centelha_grid::Point;
use centelha_grid::ground::{Ground, GroundLevel, Slope};
use centelha_grid::path::Wall;
use centelha_grid::sight::{Bystander, CoverLevel, Sight, Viewer};
use centelha_grid::stance::Stance;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn body(x: i32, y: i32, radius: i32, foot: i32, height: i32) -> Viewer {
    Viewer {
        pos: p(x, y),
        radius,
        foot,
        height,
        stance: Stance::Upright,
    }
}

fn at(x: i32, foot: i32, height: i32) -> Viewer {
    body(x, 0, 25, foot, height)
}

fn standing(v: Viewer) -> Bystander {
    Bystander {
        body: v,
        prone: false,
    }
}

fn open() -> Sight {
    Sight::new(&[])
}

/// Uma mureta fina em x = 300, larga em y, da base 0 ao topo `top` (a do `cover.rs`, mais perto do alvo).
fn low_wall(top: i32) -> Sight {
    let w = Wall::new(p(300, -1000), p(300, 1000), 0)
        .and_then(|w| w.with_heights(0, top))
        .unwrap_or_else(|_| bad("muro"));
    Sight::new(&[w])
}

/// O atacante de 1 m em x = 0 e o alvo de 1 m em x = 400.
fn pair() -> (Viewer, Viewer) {
    (at(0, 0, 100), at(400, 0, 100))
}

#[test]
fn a_creature_in_front_gives_partial_and_never_more() {
    // sem muro, um corpo de 2 m no meio tapa o alvo inteiro, e a cobertura fica em parcial
    let (a, t) = pair();
    let others = [standing(at(200, 0, 200))];
    let r = open().creature_cover(None, a, t, &others);
    assert_eq!((r.millis, r.level), (1000, CoverLevel::Partial));
    assert_eq!(
        open().cover_with_bystanders(None, a, t, &others).level,
        CoverLevel::Partial
    );
    // a fileira de três aliados também: parcial, nunca pesada
    let row = [
        standing(body(150, 0, 20, 0, 200)),
        standing(body(200, 0, 20, 0, 200)),
        standing(body(250, 0, 20, 0, 200)),
    ];
    let r = open().cover_with_bystanders(None, a, t, &row);
    assert_eq!((r.millis, r.level), (1000, CoverLevel::Partial));
}

#[test]
fn with_a_wall_the_larger_of_the_two_holds() {
    let (a, t) = pair();
    let others = [standing(at(200, 0, 200))];
    // a mureta em x = 300 tapa, na coluna do meio, as fatias com z <= (4·topo − 100) / 3: com 70 cm, 60%
    let partial = low_wall(70);
    let walls = partial.cover(None, a, t);
    assert_eq!(walls.level, CoverLevel::Partial);
    assert_eq!(partial.cover_with_bystanders(None, a, t, &others), walls);
    // o muro alto dá pesada, e a criatura não muda nada
    let heavy = low_wall(95);
    let walls = heavy.cover(None, a, t);
    assert_eq!(walls.level, CoverLevel::Heavy);
    assert_eq!(heavy.cover_with_bystanders(None, a, t, &others), walls);
    // a mureta baixa dá sem cobertura, e a criatura leva a parcial
    let low = low_wall(30);
    assert_eq!(low.cover(None, a, t).level, CoverLevel::Open);
    let r = low.cover_with_bystanders(None, a, t, &others);
    assert_eq!((r.millis, r.level), (1000, CoverLevel::Partial));
}

#[test]
fn prone_behind_and_the_two_themselves_do_not_cover() {
    let (a, t) = pair();
    let none = |others: &[Bystander]| open().cover_with_bystanders(None, a, t, others);
    // caída
    let prone = [Bystander {
        body: at(200, 0, 200),
        prone: true,
    }];
    assert_eq!(none(&prone).millis, 0);
    assert_eq!(none(&prone).level, CoverLevel::Open);
    // atrás do alvo
    assert_eq!(none(&[standing(at(600, 0, 200))]).millis, 0);
    // atrás do atacante
    assert_eq!(none(&[standing(at(-200, 0, 200))]).millis, 0);
    // quem ataca e o alvo, se vierem na lista, ficam de fora
    assert_eq!(none(&[standing(a), standing(t)]).millis, 0);
    // um corpo baixo no meio não chega ao raio: no fim da corda (x = 225), o raio mais baixo passa a 44 cm
    assert_eq!(none(&[standing(at(200, 0, 30))]).millis, 0);
    // longe da linha, ao lado
    assert_eq!(none(&[standing(body(200, 200, 25, 0, 200))]).millis, 0);
    // o alvo voando acima: o corpo no chão não chega ao raio
    let high = at(400, 400, 100);
    assert_eq!(
        open()
            .creature_cover(None, at(0, 300, 100), high, &[standing(at(200, 0, 200))])
            .millis,
        0
    );
}

#[test]
fn the_ray_against_the_body_is_exact() {
    // o alvo pontual com 1 cm de corpo: uma coluna e uma fatia, e a cobertura é 1000 ou 0
    let one = |a: Viewer, target_foot: i32, b: Viewer| {
        open()
            .creature_cover(None, a, body(400, 0, 0, target_foot, 1), &[standing(b)])
            .millis
    };
    let eye = at(0, 0, 100);
    // o raio na horizontal, a 100 cm: o topo do corpo em 100 encosta e tapa; em 99, não
    assert_eq!(one(eye, 99, body(200, 0, 25, 0, 100)), 1000);
    assert_eq!(one(eye, 99, body(200, 0, 25, 0, 99)), 0);
    // de lado: o corpo a 25 cm da linha encosta; a 26, não
    assert_eq!(one(eye, 99, body(200, 25, 25, 0, 200)), 1000);
    assert_eq!(one(eye, 99, body(200, 26, 25, 0, 200)), 0);
    // o raio descendo de 100 a 0 cm: no fim da corda (x = 225) passa a 43,75 cm
    assert_eq!(one(eye, -1, body(200, 0, 25, 0, 44)), 1000);
    assert_eq!(one(eye, -1, body(200, 0, 25, 0, 43)), 0);
    // fora do eixo (20 cm de lado), a corda acaba em x = 215, onde o raio passa a 46,25 cm
    assert_eq!(one(eye, -1, body(200, 20, 25, 0, 47)), 1000);
    assert_eq!(one(eye, -1, body(200, 20, 25, 0, 46)), 0);
    // o corpo suspenso (o pé em 50): o raio horizontal a 40 cm passa por baixo
    assert_eq!(one(at(0, 0, 40), 39, body(200, 0, 25, 50, 100)), 0);
    assert_eq!(one(at(0, 0, 50), 49, body(200, 0, 25, 50, 100)), 1000);
}

#[test]
fn the_ray_going_up_and_the_ends_of_the_ray() {
    // o olho a 0 cm e o alvo pontual a 100 cm em x = 400: o raio sobe 1 cm a cada 4
    let one = |b: Viewer| {
        open()
            .creature_cover(
                None,
                body(0, 0, 0, -100, 100),
                body(400, 0, 0, 99, 1),
                &[standing(b)],
            )
            .millis
    };
    // no começo da corda (x = 175) o raio passa a 43,75 cm: o corpo com o topo em 44 tapa; em 43, não
    assert_eq!(one(body(200, 0, 25, 0, 44)), 1000);
    assert_eq!(one(body(200, 0, 25, 0, 43)), 0);
    // o corpo logo atrás do olho e logo depois do alvo não tapa, mesmo alto e perto da linha
    assert_eq!(one(body(-26, 0, 25, -100, 300)), 0);
    assert_eq!(one(body(426, 0, 25, -100, 300)), 0);
}

#[test]
fn a_body_beside_the_target_covers_the_near_columns() {
    // 40 cm de lado e 50 cm à frente do alvo: o centro fica longe da linha entre os centros, mas o corpo chega às
    // colunas daquele lado da silhueta
    let (a, t) = pair();
    let r = open().creature_cover(None, a, t, &[standing(body(350, 40, 25, 0, 200))]);
    assert!(r.millis > 0 && r.millis < 1000, "{r:?}");
}

#[test]
fn the_partial_limit_and_the_warning_are_exact() {
    // o olho a 0 cm e o alvo pontual com 10 (ou 20) cm de corpo; o corpo de x = 350 a 400 com o topo em `top`:
    // a fatia z fica tapada se 0,875·z <= top
    let at_top = |height: i32, top: i32| {
        open().creature_cover(
            None,
            body(0, 0, 0, -100, 100),
            body(400, 0, 0, 0, height),
            &[standing(body(375, 0, 25, -100, 100 + top))],
        )
    };
    // 3 de 10 fatias: 300, parcial e limítrofe
    let r = at_top(10, 3);
    assert_eq!(
        (r.millis, r.level, r.borderline),
        (300, CoverLevel::Partial, true)
    );
    // 2 de 10: 200, sem cobertura e longe do limite
    let r = at_top(10, 2);
    assert_eq!(
        (r.millis, r.level, r.borderline),
        (200, CoverLevel::Open, false)
    );
    // 5 de 20: 250, a 50 exatos do limite, não é limítrofe
    let r = at_top(20, 5);
    assert_eq!(
        (r.millis, r.level, r.borderline),
        (250, CoverLevel::Open, false)
    );
}

#[test]
fn with_nothing_on_the_way_the_reading_is_the_walls() {
    // a mureta baixa dá uma leitura sem cobertura, e sem ninguém no caminho é ela que volta, com os milésimos dela
    let (a, t) = pair();
    let low = low_wall(30);
    let walls = low.cover(None, a, t);
    assert!(walls.millis > 0);
    assert_eq!(low.cover_with_bystanders(None, a, t, &[]), walls);
}

#[test]
fn the_feet_rise_to_the_floor() {
    // o corpo de 60 cm no palco de 50 cm tapa o raio a 100 cm; com o pé dado em 0 também, porque o pé sobe
    let stage = Ground::new(vec![GroundLevel::new(
        vec![p(150, -100), p(250, -100), p(250, 100), p(150, 100)],
        Slope::Flat(50),
    )]);
    let eye = at(0, 0, 100);
    let target = body(400, 0, 0, 99, 1);
    let r = open().creature_cover(
        Some(&stage),
        eye,
        target,
        &[standing(body(200, 0, 25, 0, 60))],
    );
    assert_eq!(r.millis, 1000);
    let r = open().creature_cover(None, eye, target, &[standing(body(200, 0, 25, 0, 60))]);
    assert_eq!(r.millis, 0);
}

#[test]
fn the_warning_is_only_near_thirty() {
    // um corpo baixo cobre um pouco do pé do alvo; o aviso vem a menos de 5 pontos de 300
    let (a, t) = pair();
    for h in 40..100 {
        let r = open().creature_cover(None, a, t, &[standing(at(200, 0, h))]);
        assert!(r.level <= CoverLevel::Partial);
        assert_eq!(r.borderline, r.millis.abs_diff(300) < 50, "altura {h}");
        assert_eq!(
            r.level == CoverLevel::Partial,
            r.millis >= 300,
            "altura {h}"
        );
    }
}

fn coord() -> impl Strategy<Value = i32> {
    -600..600i32
}

fn viewer() -> impl Strategy<Value = Viewer> {
    (coord(), coord(), 0..60i32, -100..300i32, 1..300i32)
        .prop_map(|(x, y, r, foot, h)| body(x, y, r, foot, h))
}

fn bystander() -> impl Strategy<Value = Bystander> {
    (viewer(), proptest::bool::weighted(0.2)).prop_map(|(body, prone)| Bystander { body, prone })
}

fn walls() -> impl Strategy<Value = Sight> {
    proptest::collection::vec(
        (coord(), coord(), coord(), coord(), 0..30i32, 0..200i32),
        0..3,
    )
    .prop_map(|ws| {
        let ws: Vec<Wall> = ws
            .into_iter()
            .filter_map(|(x0, y0, x1, y1, th, top)| {
                Wall::new(p(x0, y0), p(x1, y1), th)
                    .and_then(|w| w.with_heights(0, top))
                    .ok()
            })
            .collect();
        Sight::new(&ws)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn the_result_is_the_larger_and_creatures_stop_at_partial(
        s in walls(), a in viewer(), t in viewer(), others in proptest::collection::vec(bystander(), 0..6),
    ) {
        let walls = s.cover(None, a, t);
        let bodies = s.creature_cover(None, a, t, &others);
        prop_assert!(bodies.level <= CoverLevel::Partial);
        let both = s.cover_with_bystanders(None, a, t, &others);
        prop_assert_eq!(both.level, walls.level.max(bodies.level));
        prop_assert!(both == walls || both == bodies);
    }

    #[test]
    fn one_more_creature_never_covers_less(
        a in viewer(), t in viewer(), others in proptest::collection::vec(bystander(), 0..5), more in bystander(),
    ) {
        let before = open().creature_cover(None, a, t, &others);
        let mut all = others.clone();
        all.push(more);
        let after = open().creature_cover(None, a, t, &all);
        prop_assert!(after.millis >= before.millis);
    }

    #[test]
    fn prone_pieces_count_as_nothing(
        a in viewer(), t in viewer(), others in proptest::collection::vec(viewer(), 0..5),
    ) {
        let prone: Vec<Bystander> = others.iter().map(|&body| Bystander { body, prone: true }).collect();
        prop_assert_eq!(open().creature_cover(None, a, t, &prone).millis, 0);
    }

    #[test]
    fn the_body_test_matches_sampling(
        eye_z in -50..250i32, z in -50..250i32, b in viewer(), qx in -600..600i32, qy in -600..600i32,
    ) {
        // o oráculo em f64: o raio cortado em 20.000 pontos, contra o cilindro. Só se compara longe da borda
        // (a folga, no plano e na altura, de mais de 0,1 cm em todo ponto mais perto)
        let a = body(0, 0, 0, eye_z - 1, 1);
        let t = body(qx, qy, 0, z - 1, 1);
        prop_assume!(qx != 0 || qy != 0);
        let got = open().creature_cover(None, a, t, &[standing(b)]).millis == 1000;
        let (ex, ey, ez) = (0.0, 0.0, f64::from(eye_z));
        let (tx, ty, tz) = (f64::from(qx), f64::from(qy), f64::from(z));
        let (cx, cy, r) = (f64::from(b.pos.x()), f64::from(b.pos.y()), f64::from(b.radius));
        let (lo, hi) = (f64::from(b.foot), f64::from(b.foot + b.height.max(1)));
        // a margem: quanto o ponto mais fundo fica dentro (positivo) ou fora (negativo)
        let mut best = f64::NEG_INFINITY;
        for k in 0..=20_000 {
            let s = f64::from(k) / 20_000.0;
            let (x, y, zz) = (ex + (tx - ex) * s, ey + (ty - ey) * s, ez + (tz - ez) * s);
            let plane = r - ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            let height = (zz - lo).min(hi - zz);
            best = best.max(plane.min(height));
        }
        if best.abs() > 0.1 {
            prop_assert_eq!(got, best > 0.0);
        }
    }
}
