//! A geometria do motor: casos de borda escritos e propriedades.

use std::cmp::Ordering;

use centelha_grid::geometry::{
    COORD_MAX, RADIUS_MAX, attack_side, dist2, dist2_point_segment, dist2_segment_segment,
    length_millis, on_segment, orient, point_in_polygon, segments_cross,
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
    Shape::circle(p(x, y), r)
        .unwrap_or_else(|_| Shape::circle(p(0, 0), 0).unwrap_or_else(|_| unreachable_shape()))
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
}

// ---- propriedades ----

fn coord() -> impl Strategy<Value = i32> {
    -COORD_MAX / 2..=COORD_MAX / 2
}

fn point() -> impl Strategy<Value = Point> {
    (coord(), coord()).prop_map(|(x, y)| p(x, y))
}

fn shape() -> impl Strategy<Value = Shape> {
    (point(), point(), 0..=RADIUS_MAX, any::<bool>()).prop_map(|(a, b, r, round)| {
        let b = if round { a } else { b };
        Shape::capsule(a, b, r).unwrap_or_else(|_| unreachable_shape())
    })
}

fn rot90(q: Point) -> Point {
    p(-q.y(), q.x())
}

fn shift(q: Point, dx: i32, dy: i32) -> Point {
    p(q.x() + dx, q.y() + dy)
}

fn map_shape(s: Shape, f: impl Fn(Point) -> Point) -> Shape {
    let (a, b) = s.axis();
    Shape::capsule(f(a), f(b), s.radius()).unwrap_or_else(|_| unreachable_shape())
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
        let moved = |s| map_shape(s, |q| shift(q, dx, dy));
        let turned = |s| map_shape(s, rot90);
        prop_assert_eq!(moved(a).edge_distance_ceil(moved(b)), a.edge_distance_ceil(b));
        prop_assert_eq!(turned(a).edge_distance_ceil(turned(b)), a.edge_distance_ceil(b));
        prop_assert_eq!(turned(a).overlaps(turned(b)), a.overlaps(b));
    }

    #[test]
    fn attack_side_turns_with_the_board(t in point(), at in point(), fx in -50..=50i32, fy in -50..=50i32) {
        prop_assume!(fx != 0 || fy != 0);
        let f = dir(fx, fy);
        let side = attack_side(t, f, at);
        let turned = attack_side(rot90(t), dir(-fy, fx), rot90(at));
        prop_assert_eq!(side, turned);
        // espelhar pela direção da peça troca o flanco esquerdo pelo direito, mas não o lado
        let v = (i64::from(at.x() - t.x()), i64::from(at.y() - t.y()));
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
        let n = (i128::from(dx) * i128::from(dx) + i128::from(dy) * i128::from(dy)) as u128 * 1_000_000;
        // l = teto de √n: (l - 1)² < n <= l²
        prop_assert!(l * l >= n);
        prop_assert!(l == 0 || (l - 1) * (l - 1) < n);
    }

    #[test]
    fn point_distance_matches_a_brute_judge(q in point(), a in point(), b in point()) {
        // juiz: o exato nunca passa da distância a um ponto que está no segmento, e nunca é negativo
        let exact = dist2_point_segment(q, a, b);
        prop_assert!(exact.cmp_int(0) != Ordering::Less);
        let mut best = i128::from(dist2(q, a)).min(i128::from(dist2(q, b)));
        let (ax, ay) = (i64::from(a.x()), i64::from(a.y()));
        let (dx, dy) = (i64::from(b.x()) - ax, i64::from(b.y()) - ay);
        for k in 0..=64i64 {
            // só os pontos que caem exatamente no segmento
            if (dx * k) % 64 != 0 || (dy * k) % 64 != 0 {
                continue;
            }
            let ex = i128::from(ax + dx * k / 64) - i128::from(q.x());
            let ey = i128::from(ay + dy * k / 64) - i128::from(q.y());
            best = best.min(ex * ex + ey * ey);
        }
        // a amostra nunca fica abaixo do exato (o exato é o mínimo sobre o segmento contínuo)
        prop_assert!(exact.cmp_int(best) != Ordering::Greater);
    }
}
