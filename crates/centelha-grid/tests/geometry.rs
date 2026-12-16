//! A geometria do motor: casos de borda escritos e propriedades.

use std::cmp::Ordering;

use centelha_grid::geometry::{
    COORD_MAX, RADIUS_MAX, attack_side, dist2_point_segment, dist2_segment_segment, length_millis,
    on_segment, orient, point_in_polygon, segments_cross,
};
use centelha_grid::hash::{Canonical, hash_bytes};
use centelha_grid::{Dir, GridError, Point, Shape, Side};
use proptest::prelude::*;

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(unreachable_point)
}

#[allow(clippy::panic)]
fn unreachable_point(e: GridError) -> Point {
    panic!("ponto de teste fora do mapa: {e}")
}

fn circle(x: i32, y: i32, r: i32) -> Shape {
    Shape::circle(p(x, y), r).unwrap_or_else(|_| unreachable_shape())
}

#[allow(clippy::panic)]
fn unreachable_shape() -> Shape {
    panic!("forma de teste inválida")
}

fn dir(dx: i32, dy: i32) -> Dir {
    Dir::new(dx, dy).unwrap_or_else(|_| unreachable_dir())
}

#[allow(clippy::panic)]
fn unreachable_dir() -> Dir {
    panic!("direção de teste inválida")
}

#[test]
fn points_outside_the_map_are_refused() {
    assert_eq!(Point::new(COORD_MAX + 1, 0), Err(GridError::OutOfMap));
    assert_eq!(Point::new(0, -COORD_MAX - 1), Err(GridError::OutOfMap));
    assert!(Point::new(COORD_MAX, -COORD_MAX).is_ok());
    assert_eq!(
        Shape::circle(p(0, 0), RADIUS_MAX + 1),
        Err(GridError::BadRadius)
    );
    assert_eq!(Shape::circle(p(0, 0), -1), Err(GridError::BadRadius));
    assert_eq!(Dir::new(0, 0), Err(GridError::ZeroDirection));
}

#[test]
fn directions_are_reduced() {
    assert_eq!(dir(10, 20).components(), (1, 2));
    assert_eq!(dir(-6, 0).components(), (-1, 0));
    assert_eq!(dir(7, -7), dir(1, -1));
}

#[test]
fn orientation_and_segments() {
    assert!(orient(p(0, 0), p(10, 0), p(5, 1)) > 0);
    assert!(orient(p(0, 0), p(10, 0), p(5, -1)) < 0);
    assert_eq!(orient(p(0, 0), p(10, 0), p(20, 0)), 0);
    assert!(on_segment(p(10, 0), p(0, 0), p(10, 0)), "a ponta conta");
    assert!(!on_segment(p(11, 0), p(0, 0), p(10, 0)));
    assert!(segments_cross(p(0, 0), p(10, 10), p(0, 10), p(10, 0)));
    assert!(
        segments_cross(p(0, 0), p(10, 0), p(10, 0), p(10, 10)),
        "encostar na ponta conta"
    );
    assert!(
        segments_cross(p(0, 0), p(10, 0), p(5, 0), p(20, 0)),
        "colineares sobrepostos"
    );
    assert!(
        !segments_cross(p(0, 0), p(10, 0), p(11, 0), p(20, 0)),
        "colineares separados"
    );
    assert!(!segments_cross(p(0, 0), p(10, 0), p(0, 1), p(10, 1)));
}

#[test]
fn polygon_border_counts() {
    let square = [p(0, 0), p(100, 0), p(100, 100), p(0, 100)];
    assert!(point_in_polygon(p(50, 50), &square));
    assert!(point_in_polygon(p(0, 50), &square), "na borda");
    assert!(point_in_polygon(p(100, 100), &square), "no vértice");
    assert!(!point_in_polygon(p(101, 50), &square));
    assert!(!point_in_polygon(p(-1, -1), &square));
    // côncavo (um "L"): o canto de fora não é dentro
    let l = [
        p(0, 0),
        p(200, 0),
        p(200, 100),
        p(100, 100),
        p(100, 200),
        p(0, 200),
    ];
    assert!(point_in_polygon(p(50, 150), &l));
    assert!(!point_in_polygon(p(150, 150), &l));
    assert!(point_in_polygon(p(150, 100), &l), "na borda de dentro do L");
}

#[test]
fn point_to_segment_distances() {
    assert_eq!(
        dist2_point_segment(p(5, 3), p(0, 0), p(10, 0)).cmp_int(9),
        Ordering::Equal
    );
    assert_eq!(
        dist2_point_segment(p(-3, 4), p(0, 0), p(10, 0)).cmp_int(25),
        Ordering::Equal,
        "antes da ponta"
    );
    assert_eq!(
        dist2_point_segment(p(3, 4), p(0, 0), p(0, 0)).cmp_int(25),
        Ordering::Equal,
        "segmento de um ponto"
    );
    // diagonal: o ponto (0, 10) até a reta y = x vale 50 de quadrado
    assert_eq!(
        dist2_point_segment(p(0, 10), p(0, 0), p(20, 20)).cmp_int(50),
        Ordering::Equal
    );
    assert_eq!(
        dist2_segment_segment(p(0, 0), p(10, 0), p(0, 5), p(10, 5)).cmp_int(25),
        Ordering::Equal
    );
    assert_eq!(
        dist2_segment_segment(p(0, 0), p(10, 10), p(0, 10), p(10, 0)).cmp_int(0),
        Ordering::Equal
    );
}

#[test]
fn reach_is_edge_to_edge_and_the_border_counts() {
    // P1: dois círculos de raio 25 com centros a 150 cm estão a 100 cm de borda a borda
    let a = circle(0, 0, 25);
    let b = circle(150, 0, 25);
    assert_eq!(a.edge_distance_ceil(b), 100);
    assert_eq!(
        a.within(b, 100),
        Ok(true),
        "distância igual ao alcance conta (P2)"
    );
    assert_eq!(a.within(b, 99), Ok(false));
    assert!(a.is_close(b), "CB13: a 1 m é colado");
    assert!(
        !a.is_close(circle(151, 0, 25)),
        "CB13: a 1,01 m não é colado"
    );
    assert_eq!(a.within(b, -1), Err(GridError::BadReach));
    // P2: encostar não é invadir
    let c = circle(50, 0, 25);
    assert!(a.touches(c));
    assert!(!a.overlaps(c));
    assert!(a.overlaps(circle(49, 0, 25)));
    assert_eq!(a.edge_distance_ceil(c), 0);
    // P6: a distância mostrada é arredondada para cima (√2·100 = 141,42... vira 142 menos os raios)
    assert_eq!(circle(0, 0, 0).edge_distance_ceil(circle(100, 100, 0)), 142);
}

#[test]
fn capsules_measure_from_the_whole_body() {
    // o cavalo: eixo de 2 m e raio 50; quem está ao lado do meio do corpo está perto, não do centro
    let horse = Shape::capsule(p(0, 0), p(200, 0), 50).unwrap_or_else(|_| unreachable_shape());
    let man = circle(100, 100, 25);
    assert_eq!(horse.edge_distance_ceil(man), 25);
    assert!(horse.is_close(man));
    let behind = circle(-200, 0, 25);
    assert_eq!(horse.edge_distance_ceil(behind), 125);
}

#[test]
fn attack_sides_have_ninety_degrees_each() {
    // CB1: a peça olha para +x; frente até 45°, flanco de 45° a 135°, costas além
    let t = p(0, 0);
    let f = dir(1, 0);
    assert_eq!(attack_side(t, f, p(100, 0)), Side::Front);
    assert_eq!(attack_side(t, f, p(100, 99)), Side::Front);
    assert_eq!(attack_side(t, f, p(99, 100)), Side::Flank);
    assert_eq!(attack_side(t, f, p(0, 100)), Side::Flank);
    assert_eq!(attack_side(t, f, p(0, -100)), Side::Flank);
    assert_eq!(attack_side(t, f, p(-99, 100)), Side::Flank);
    assert_eq!(attack_side(t, f, p(-100, 99)), Side::Rear);
    assert_eq!(attack_side(t, f, p(-100, 0)), Side::Rear);
    // CB2: na linha exata, o lado melhor para quem defende
    assert_eq!(
        attack_side(t, f, p(100, 100)),
        Side::Front,
        "45° exatos: frente, não flanco"
    );
    assert_eq!(
        attack_side(t, f, p(-100, 100)),
        Side::Flank,
        "135° exatos: flanco, não costas"
    );
    assert_eq!(attack_side(t, f, p(0, 0)), Side::Front, "no mesmo centro");
    // diagonal da peça
    assert_eq!(attack_side(t, dir(1, 1), p(0, 100)), Side::Front);
    assert_eq!(attack_side(t, dir(1, 1), p(-1, 100)), Side::Flank);
}

#[test]
fn lengths_in_thousandths_round_up() {
    assert_eq!(length_millis(3, 4), 5_000);
    assert_eq!(length_millis(1, 1), 1_415); // √2 = 1,41421...
    assert_eq!(length_millis(0, 0), 0);
    assert_eq!(
        length_millis(5_000_000, 0),
        5_000_000_000,
        "fora do mapa também, sem saturar"
    );
    assert_eq!(
        length_millis(i32::MIN, i32::MIN),
        3_037_000_499_977,
        "2^31·√2 = 3.037.000.499,97..."
    );
    assert_eq!(length_millis(2 * COORD_MAX, 2 * COORD_MAX), 92_679_072); // 65534·√2 = 92.679,0715...
}

#[test]
fn the_hash_is_the_standard_xxh64() {
    // vetor público do XXH64 com semente 0 para a entrada vazia
    assert_eq!(hash_bytes(&[]), 0xEF46_DB37_51D8_E999);
    let mut c = Canonical::new();
    c.i32(-1).u32(2).u8(3).u64(4);
    assert_eq!(
        c.as_bytes(),
        [255, 255, 255, 255, 2, 0, 0, 0, 3, 4, 0, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(c.hash(), hash_bytes(c.as_bytes()));
    // vetores publicados do XXH64 com semente 0 para entradas não vazias
    assert_eq!(hash_bytes(b"a"), 0xD24E_C4F1_A98C_6E5B);
    assert_eq!(hash_bytes(b"abc"), 0x44BC_2CF5_AD77_0999);
}

#[test]
fn a_point_token_invades_only_from_inside() {
    // raio zero é uma peça pontual (P2, CB13): dentro de outra forma ela invade; na borda exata, só encosta
    let dot = circle(0, 0, 0);
    assert!(dot.overlaps(circle(10, 0, 25)));
    assert!(!dot.overlaps(circle(25, 0, 25)));
    assert!(dot.touches(circle(25, 0, 25)));
    // dois pontos no mesmo lugar encostam, mas nenhum tem dentro para invadir
    assert!(!dot.overlaps(circle(0, 0, 0)));
    assert!(dot.touches(circle(0, 0, 0)));
}

// ---- propriedades ----

/// Coordenadas no mapa inteiro, com os cantos sorteados de propósito (as contas no limite das larguras).
fn coord() -> impl Strategy<Value = i32> {
    prop_oneof![
        1 => Just(-COORD_MAX),
        1 => Just(COORD_MAX),
        1 => -COORD_MAX..=-COORD_MAX + 3,
        1 => COORD_MAX - 3..=COORD_MAX,
        6 => -COORD_MAX..=COORD_MAX,
    ]
}

fn radius() -> impl Strategy<Value = i32> {
    prop_oneof![1 => Just(0), 1 => Just(RADIUS_MAX), 4 => 0..=RADIUS_MAX]
}

fn point() -> impl Strategy<Value = Point> {
    (coord(), coord()).prop_map(|(x, y)| p(x, y))
}

fn shape() -> impl Strategy<Value = Shape> {
    (point(), point(), radius(), any::<bool>()).prop_map(|(a, b, r, round)| {
        let b = if round { a } else { b };
        Shape::capsule(a, b, r).unwrap_or_else(|_| unreachable_shape())
    })
}

fn rot90(q: Point) -> Point {
    p(-q.y(), q.x())
}

fn shift(q: Point, dx: i32, dy: i32) -> Option<Point> {
    Point::new(q.x() + dx, q.y() + dy).ok()
}

fn map_shape(s: Shape, f: impl Fn(Point) -> Option<Point>) -> Option<Shape> {
    let (a, b) = s.axis();
    Shape::capsule(f(a)?, f(b)?, s.radius()).ok()
}

/// Juiz da distância de ponto a segmento, por outro caminho: o ponto mais perto `a + t·(b - a)`, com `t = tn/td`
/// preso entre 0 e 1, e o quadrado de `td·(p - a) - tn·(b - a)` sobre `td²`. Devolve (numerador, denominador).
fn judge_point_segment(q: Point, a: Point, b: Point) -> (i128, i128) {
    let (rx, ry) = (
        i128::from(b.x()) - i128::from(a.x()),
        i128::from(b.y()) - i128::from(a.y()),
    );
    let (vx, vy) = (
        i128::from(q.x()) - i128::from(a.x()),
        i128::from(q.y()) - i128::from(a.y()),
    );
    let rr = rx * rx + ry * ry;
    let (tn, td) = if rr == 0 {
        (0, 1)
    } else {
        ((vx * rx + vy * ry).clamp(0, rr), rr)
    };
    let (ex, ey) = (td * vx - tn * rx, td * vy - tn * ry);
    (ex * ex + ey * ey, td * td)
}

/// Compara `a/b` com `c/d` (numeradores não negativos, denominadores positivos) sem multiplicar em cruz, pela
/// expansão em fração contínua: nada estoura, mesmo com numeradores perto de 2^100.
fn cmp_frac(mut a: i128, mut b: i128, mut c: i128, mut d: i128) -> Ordering {
    let mut flip = false;
    loop {
        let (q1, q2) = (a / b, c / d);
        if q1 != q2 {
            let o = q1.cmp(&q2);
            return if flip { o.reverse() } else { o };
        }
        let (r1, r2) = (a % b, c % d);
        match (r1 == 0, r2 == 0) {
            (true, true) => return Ordering::Equal,
            (true, false) => {
                return if flip {
                    Ordering::Greater
                } else {
                    Ordering::Less
                };
            }
            (false, true) => {
                return if flip {
                    Ordering::Less
                } else {
                    Ordering::Greater
                };
            }
            (false, false) => {
                // a/b = q + r1/b: comparar r1/b com r2/d é comparar d/r2 com b/r1
                (a, b, c, d) = (b, r1, d, r2);
                flip = !flip;
            }
        }
    }
}

fn cmp_with(f: centelha_grid::Frac, (n, d): (i128, i128)) -> Ordering {
    cmp_frac(f.num(), f.den(), n, d)
}

/// Juiz do cruzamento: resolve a interseção das retas em frações e, se forem paralelas, compara as projeções.
fn judge_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let f = |q: Point| (i128::from(q.x()), i128::from(q.y()));
    let (a, b, c, d) = (f(a), f(b), f(c), f(d));
    let r = (b.0 - a.0, b.1 - a.1);
    let s = (d.0 - c.0, d.1 - c.1);
    let ca = (c.0 - a.0, c.1 - a.1);
    // um dos dois é um ponto só: cruza se o ponto está no outro (na reta e dentro da caixa)
    let on = |p: (i128, i128), q0: (i128, i128), q1: (i128, i128)| {
        (q1.0 - q0.0) * (p.1 - q0.1) - (q1.1 - q0.1) * (p.0 - q0.0) == 0
            && q0.0.min(q1.0) <= p.0
            && p.0 <= q0.0.max(q1.0)
            && q0.1.min(q1.1) <= p.1
            && p.1 <= q0.1.max(q1.1)
    };
    if r == (0, 0) {
        return on(a, c, d);
    }
    if s == (0, 0) {
        return on(c, a, b);
    }
    let den = r.0 * s.1 - r.1 * s.0;
    if den != 0 {
        let t = ca.0 * s.1 - ca.1 * s.0;
        let u = ca.0 * r.1 - ca.1 * r.0;
        let (t, u, den) = if den < 0 { (-t, -u, -den) } else { (t, u, den) };
        return (0..=den).contains(&t) && (0..=den).contains(&u);
    }
    if ca.0 * r.1 - ca.1 * r.0 != 0 {
        return false; // paralelas em retas diferentes
    }
    // na mesma reta (ou pontos): os intervalos das projeções na maior direção se sobrepõem
    let key = |q: (i128, i128)| if r.0 != 0 || s.0 != 0 { q.0 } else { q.1 };
    let (lo1, hi1) = (key(a).min(key(b)), key(a).max(key(b)));
    let (lo2, hi2) = (key(c).min(key(d)), key(c).max(key(d)));
    lo1 <= hi2 && lo2 <= hi1
}

proptest! {
    #[test]
    fn distances_are_symmetric(a in shape(), b in shape()) {
        prop_assert_eq!(a.edge_distance_ceil(b), b.edge_distance_ceil(a));
        prop_assert_eq!(a.touches(b), b.touches(a));
        prop_assert_eq!(a.overlaps(b), b.overlaps(a));
    }

    #[test]
    fn touching_means_zero_distance(a in shape(), b in shape()) {
        prop_assert_eq!(a.touches(b), a.edge_distance_ceil(b) == 0);
        prop_assert!(!a.overlaps(b) || a.touches(b));
    }

    #[test]
    fn within_agrees_with_the_rounded_distance(a in shape(), b in shape(), reach in 0..20_000i32) {
        // a distância arredondada para cima cabe no alcance exatamente quando a exata cabe (alcance inteiro)
        prop_assert_eq!(a.within(b, reach), Ok(a.edge_distance_ceil(b) <= reach));
    }

    #[test]
    fn geometry_ignores_translation_and_quarter_turns(
        a in shape(), b in shape(), dx in -1000..=1000i32, dy in -1000..=1000i32,
    ) {
        let turned = |s| map_shape(s, |q| Some(rot90(q)));
        let (Some(ta), Some(tb)) = (turned(a), turned(b)) else { return Err(TestCaseError::fail("giro fora do mapa")) };
        prop_assert_eq!(ta.edge_distance_ceil(tb), a.edge_distance_ceil(b));
        prop_assert_eq!(ta.overlaps(tb), a.overlaps(b));
        let moved = |s| map_shape(s, |q| shift(q, dx, dy));
        if let (Some(ma), Some(mb)) = (moved(a), moved(b)) {
            prop_assert_eq!(ma.edge_distance_ceil(mb), a.edge_distance_ceil(b));
        }
    }

    #[test]
    fn attack_side_turns_with_the_board(t in point(), at in point(), fx in -50..=50i32, fy in -50..=50i32) {
        prop_assume!(fx != 0 || fy != 0);
        let f = dir(fx, fy);
        let side = attack_side(t, f, at);
        let turned = attack_side(rot90(t), dir(-fy, fx), rot90(at));
        prop_assert_eq!(side, turned);
        // espelhar pela direção da peça troca o flanco esquerdo pelo direito, mas não o lado
        let v = (i64::from(at.x()) - i64::from(t.x()), i64::from(at.y()) - i64::from(t.y()));
        let (fx64, fy64) = (i64::from(fx), i64::from(fy));
        let n = fx64 * fx64 + fy64 * fy64;
        // reflexão de v pela reta da direção: 2(v·f)f/n - v, só quando cai em inteiros
        let d = v.0 * fx64 + v.1 * fy64;
        if (2 * d * fx64) % n == 0 && (2 * d * fy64) % n == 0 {
            let rx = 2 * d * fx64 / n - v.0;
            let ry = 2 * d * fy64 / n - v.1;
            if let (Ok(x), Ok(y)) = (i32::try_from(i64::from(t.x()) + rx), i32::try_from(i64::from(t.y()) + ry))
                && let Ok(m) = Point::new(x, y)
            {
                prop_assert_eq!(attack_side(t, f, m), side);
            }
        }
    }

    #[test]
    fn length_bounds(dx in -2 * COORD_MAX..=2 * COORD_MAX, dy in -2 * COORD_MAX..=2 * COORD_MAX) {
        let l = u128::from(length_millis(dx, dy));
        let n = u128::from(dx.unsigned_abs()).pow(2) * 1_000_000 + u128::from(dy.unsigned_abs()).pow(2) * 1_000_000;
        // l = teto de √n: (l - 1)² < n <= l²
        prop_assert!(l * l >= n);
        prop_assert!(l == 0 || (l - 1) * (l - 1) < n);
    }

    #[test]
    fn point_distance_matches_a_judge(q in point(), a in point(), b in point()) {
        // o mesmo número por outra conta: os dois limites de uma vez
        prop_assert_eq!(cmp_with(dist2_point_segment(q, a, b), judge_point_segment(q, a, b)), Ordering::Equal);
    }

    #[test]
    fn segment_distance_matches_a_judge(a in point(), b in point(), c in point(), d in point()) {
        let crosses = judge_cross(a, b, c, d);
        prop_assert_eq!(segments_cross(a, b, c, d), crosses);
        let got = dist2_segment_segment(a, b, c, d);
        if crosses {
            prop_assert_eq!(got.cmp_int(0), Ordering::Equal);
        } else {
            let best = [
                judge_point_segment(a, c, d),
                judge_point_segment(b, c, d),
                judge_point_segment(c, a, b),
                judge_point_segment(d, a, b),
            ];
            // igual a uma das quatro e não maior que nenhuma: é a menor, pelo juiz
            prop_assert!(best.iter().any(|j| cmp_with(got, *j) == Ordering::Equal));
            prop_assert!(best.iter().all(|j| cmp_with(got, *j) != Ordering::Greater));
        }
    }

    #[test]
    fn segments_cross_near_each_other(a in point(), dx in -3..=3i32, dy in -3..=3i32, ex in -3..=3i32, ey in -3..=3i32, fx in -3..=3i32, fy in -3..=3i32) {
        // pontos amontoados: colineares, pontas que se tocam e segmentos de um ponto saem muito mais
        let near = |x: i32, y: i32| shift(a, x, y);
        if let (Some(b), Some(c), Some(d)) = (near(dx, dy), near(ex, ey), near(fx, fy)) {
            prop_assert_eq!(segments_cross(a, b, c, d), judge_cross(a, b, c, d));
        }
    }

    #[test]
    fn point_in_rectangle_matches_the_box(q in point(), c in point(), w in 0..=2000i32, h in 0..=2000i32) {
        let x2 = c.x().saturating_add(w).min(COORD_MAX);
        let y2 = c.y().saturating_add(h).min(COORD_MAX);
        let rect = [c, p(x2, c.y()), p(x2, y2), p(c.x(), y2)];
        let in_box = (c.x()..=x2).contains(&q.x()) && (c.y()..=y2).contains(&q.y());
        prop_assert_eq!(point_in_polygon(q, &rect), in_box);
        // perto do canto, para pegar a borda
        if let Some(r) = shift(c, w.min(3), h.min(3)) {
            let in_box = (c.x()..=x2).contains(&r.x()) && (c.y()..=y2).contains(&r.y());
            prop_assert_eq!(point_in_polygon(r, &rect), in_box);
        }
    }

    #[test]
    fn point_in_triangle_matches_the_signs(q in point(), a in point(), b in point(), c in point()) {
        prop_assume!(orient(a, b, c) != 0);
        // dentro ou na borda: os três produtos vetoriais têm o mesmo sinal ou são zero
        let s = [orient(a, b, q).signum(), orient(b, c, q).signum(), orient(c, a, q).signum()];
        let judge = !(s.contains(&1) && s.contains(&-1));
        prop_assert_eq!(point_in_polygon(q, &[a, b, c]), judge);
    }
}
