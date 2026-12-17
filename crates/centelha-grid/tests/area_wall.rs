//! CB7 com o muro e a origem do Leque e da Linha (R70): a área nasce na frente de quem lança, quem lança fica
//! fora dela, e só conta a parte da base que a origem vê.

use centelha_grid::area::{Area, fraction_inside, fraction_seen, front_of};
use centelha_grid::geometry::{COORD_MAX, dist2_segment_segment};
use centelha_grid::path::Wall;
use centelha_grid::sight::Sight;
use centelha_grid::{Dir, GridError, Point, Shape};
use proptest::prelude::*;

/// Um muro de teste: as duas pontas e a espessura.
type W = ((i32, i32), (i32, i32), i32);

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn dir(dx: i32, dy: i32) -> Dir {
    Dir::new(dx, dy).unwrap_or_else(|_| bad("direção"))
}

fn circle(x: i32, y: i32, r: i32) -> Shape {
    Shape::circle(p(x, y), r).unwrap_or_else(|_| bad("círculo"))
}

fn capsule(a: (i32, i32), b: (i32, i32), r: i32) -> Shape {
    Shape::capsule(p(a.0, a.1), p(b.0, b.1), r).unwrap_or_else(|_| bad("cápsula"))
}

fn burst(x: i32, y: i32, r: i32) -> Area {
    Area::burst(p(x, y), r).unwrap_or_else(|_| bad("explosão"))
}

fn walls(list: &[W]) -> Vec<Wall> {
    list.iter()
        .map(|&((ax, ay), (bx, by), t)| {
            Wall::new(p(ax, ay), p(bx, by), t).unwrap_or_else(|_| bad("muro"))
        })
        .collect()
}

fn sight(list: &[W]) -> Sight {
    Sight::new(&walls(list))
}

fn front(base: Shape, d: Dir) -> (i32, i32) {
    let q = front_of(base, d).unwrap_or_else(|_| bad("frente"));
    (q.x(), q.y())
}

#[test]
fn the_front_of_a_round_base() {
    let c = circle(0, 0, 50);
    assert_eq!(front(c, dir(1, 0)), (50, 0));
    assert_eq!(front(c, dir(-1, 0)), (-50, 0));
    assert_eq!(front(c, dir(0, 1)), (0, 50));
    assert_eq!(front(c, dir(0, -7)), (0, -50));
    // 50/√2 = 35,36: para fora, 36
    assert_eq!(front(c, dir(1, 1)), (36, 36));
    assert_eq!(front(c, dir(-1, 1)), (-36, 36));
    assert_eq!(front(c, dir(1, -1)), (36, -36));
    // 3-4-5: a borda cai em inteiros e fica onde está
    assert_eq!(front(c, dir(3, 4)), (30, 40));
    assert_eq!(front(c, dir(-6, -8)), (-30, -40));
    // raio zero: a própria peça
    assert_eq!(front(circle(7, -3, 0), dir(2, 5)), (7, -3));
}

#[test]
fn the_front_of_a_long_base_is_its_tip() {
    let horse = capsule((0, 0), (200, 0), 50);
    assert_eq!(front(horse, dir(1, 0)), (250, 0), "a ponta da frente");
    assert_eq!(front(horse, dir(-1, 0)), (-50, 0), "virado para trás");
    // de lado, as duas pontas empatam: o meio do eixo
    assert_eq!(front(horse, dir(0, 1)), (100, 50));
    assert_eq!(front(horse, dir(0, -1)), (100, -50));
    // um pouco para o lado: vale a ponta mais à frente
    assert_eq!(front(horse, dir(1, 100)), (201, 50));
    // o meio no meio centímetro: sem componente na direção, para baixo
    assert_eq!(front(capsule((0, 0), (201, 0), 50), dir(0, 1)), (100, 50));
    // eixo na diagonal, de lado: o meio (50,5; 50,5) para fora, mais 50/√2 para fora
    assert_eq!(front(capsule((0, 0), (101, 101), 50), dir(1, -1)), (87, 14));
}

#[test]
fn a_long_base_sideways_on_a_3_4_5_direction() {
    // o eixo de lado e a direção 3-4-5: 40·(3, 4)/5 cai em cm inteiro, nada arredonda, e a frente fica na borda
    // de lado da cápsula; a borda de trás da Linha e do Leque não conta, e quem lança fica fora
    let horse = capsule((0, 0), (40, -30), 40);
    for d in [dir(-3, -4), dir(-9, -12), dir(3, 4)] {
        let (fx, fy) = d.components();
        assert_eq!(front(horse, d), (20 + 8 * fx, -15 + 8 * fy), "{d:?}");
        let line = Area::line_from(horse, d, 1000, 100).unwrap_or_else(|_| bad("linha"));
        let fan = Area::fan_from(horse, d, 1000).unwrap_or_else(|_| bad("leque"));
        assert_eq!(fraction_inside(horse, line), 0, "{d:?}");
        assert_eq!(fraction_inside(horse, fan), 0, "{d:?}");
    }
    // a origem em si não conta, nem para uma peça pontual parada nela
    let line = Area::line_from(horse, dir(-3, -4), 1000, 100).unwrap_or_else(|_| bad("linha"));
    let o = line.origin();
    assert_eq!(fraction_inside(circle(o.x(), o.y(), 0), line), 0);
    assert_eq!(fraction_inside(circle(o.x() - 3, o.y() - 4, 0), line), 1000);
    // o ápice do Leque também não conta
    let fan = Area::fan_from(horse, dir(-3, -4), 1000).unwrap_or_else(|_| bad("leque"));
    let o = fan.origin();
    assert_eq!(fraction_inside(circle(o.x(), o.y(), 0), fan), 0);
    assert_eq!(fraction_inside(circle(o.x() - 3, o.y() - 4, 0), fan), 1000);
}

#[test]
fn a_wall_box_that_just_touches_counts() {
    // espessura par: a caixa do muro (x de -20 a 0) encosta na caixa da origem e da peça (x de 0 a 300) só na
    // borda, e o muro tapa: a origem fica a meia espessura do eixo dele
    let area = burst(0, 0, 1000);
    let s = sight(&[((-10, -100), (-10, 100), 20)]);
    assert_eq!(fraction_seen(circle(300, 0, 0), area, &s), 0);
    assert!(!s.clear(p(0, 0), p(300, 0)));
    let s = sight(&[((-11, -100), (-11, 100), 20)]);
    assert_eq!(fraction_seen(circle(300, 0, 0), area, &s), 1000);
}

#[test]
fn the_front_must_be_on_the_map() {
    let c = circle(COORD_MAX - 10, 0, 50);
    assert_eq!(front_of(c, dir(1, 0)), Err(GridError::OutOfMap));
    assert_eq!(Area::fan_from(c, dir(1, 0), 600), Err(GridError::OutOfMap));
    assert!(Area::fan_from(c, dir(-1, 0), 600).is_ok());
}

#[test]
fn fan_and_line_start_at_the_front() {
    let c = circle(0, 0, 50);
    let fan = Area::fan_from(c, dir(1, 0), 600).unwrap_or_else(|_| bad("leque"));
    assert_eq!(fan.origin(), p(50, 0));
    let tip = |x, y| circle(x, y, 0);
    // o raio conta da frente: 50 + 600
    assert_eq!(fraction_inside(tip(650, 0), fan), 1000);
    assert_eq!(fraction_inside(tip(651, 0), fan), 0);
    // o ápice na frente estreita o leque perto de quem lança: tan 30° a partir de x = 50
    assert_eq!(fraction_inside(tip(150, 57), fan), 1000);
    assert_eq!(fraction_inside(tip(150, 58), fan), 0);
    let line = Area::line_from(c, dir(0, -1), 1000, 100).unwrap_or_else(|_| bad("linha"));
    assert_eq!(line.origin(), p(0, -50));
    assert_eq!(fraction_inside(tip(0, -1050), line), 1000);
    assert_eq!(fraction_inside(tip(0, -1051), line), 0);
    assert_eq!(fraction_inside(tip(0, -49), line), 0, "atrás da frente");
    assert_eq!(burst(3, 4, 10).origin(), p(3, 4));
}

#[test]
fn a_wall_hides_the_body_behind_it() {
    let area = burst(0, 0, 500);
    let body = circle(300, 0, 50);
    let open = sight(&[]);
    let wall = sight(&[((200, -1000), (200, 1000), 10)]);
    assert_eq!(fraction_inside(body, area), 1000);
    assert_eq!(fraction_seen(body, area, &open), 1000);
    assert_eq!(fraction_seen(body, area, &wall), 0);
    // o mesmo muro atrás da peça não muda nada
    let behind = sight(&[((400, -1000), (400, 1000), 10)]);
    assert_eq!(fraction_seen(body, area, &behind), 1000);
    // um muro longe da origem e da peça nem entra na conta
    let far = sight(&[((-3000, 3000), (3000, 3000), 40)]);
    assert_eq!(fraction_seen(body, area, &far), 1000);
}

#[test]
fn a_wall_hides_half_of_the_body() {
    // o muro cobre só y >= 0: a metade de cima da peça fica atrás dele, a de baixo à vista
    let area = burst(0, 0, 500);
    let body = circle(300, 0, 50);
    let s = sight(&[((200, 0), (200, 1000), 0)]);
    assert_eq!(fraction_seen(body, area, &s), 500);
}

#[test]
fn the_line_stops_at_the_wall() {
    let caster = circle(0, 0, 50);
    let line = Area::line_from(caster, dir(1, 0), 1000, 100).unwrap_or_else(|_| bad("linha"));
    let s = sight(&[((500, -300), (500, 300), 20)]);
    assert_eq!(
        fraction_seen(circle(300, 0, 40), line, &s),
        1000,
        "antes do muro"
    );
    assert_eq!(
        fraction_seen(circle(800, 0, 40), line, &s),
        0,
        "depois do muro"
    );
}

#[test]
fn casting_against_a_wall_hits_nothing() {
    // quem lança encosta no muro e lança contra ele: a frente fica no muro, que tapa tudo
    let caster = circle(0, 0, 50);
    let fan = Area::fan_from(caster, dir(1, 0), 600).unwrap_or_else(|_| bad("leque"));
    let s = sight(&[((60, -500), (60, 500), 20)]);
    assert_eq!(fraction_inside(circle(300, 0, 50), fan), 1000);
    assert_eq!(fraction_seen(circle(300, 0, 50), fan, &s), 0);
}

#[test]
fn touching_the_wall_already_hides() {
    // as regras da linha de visão: o raio que encosta na face, na quina ou na ponta do muro é tapado
    let area = burst(0, 0, 1000);
    let at = |x, y| circle(x, y, 0);
    let face = sight(&[((100, 10), (200, 10), 20)]);
    assert_eq!(fraction_seen(at(300, 0), area, &face), 0, "rente à face");
    assert_eq!(
        fraction_seen(at(300, -1), area, &face),
        1000,
        "a 1 cm da face"
    );
    // a quina do muro chega à linha do raio, e a caixa do muro só encosta na caixa do raio
    let corner = sight(&[((200, 10), (200, 50), 20)]);
    assert_eq!(fraction_seen(at(300, 0), area, &corner), 0, "rente à quina");
    assert_eq!(fraction_seen(at(300, -1), area, &corner), 1000);
    // o muro começa logo depois da ponta do raio, na mesma linha
    let ahead = sight(&[((310, 0), (400, 0), 20)]);
    assert_eq!(
        fraction_seen(at(300, 0), area, &ahead),
        0,
        "a ponta encosta"
    );
    assert_eq!(fraction_seen(at(299, 0), area, &ahead), 1000);
    // um poste (muro de comprimento zero) encostado no centro da Explosão: o raio de comprimento zero até a peça
    // que está no centro também é tapado
    let post = sight(&[((10, 0), (10, 0), 20)]);
    assert_eq!(
        fraction_seen(at(0, 0), area, &post),
        0,
        "o poste encosta no centro"
    );
    assert_eq!(
        fraction_seen(at(0, 0), area, &sight(&[((11, 0), (11, 0), 20)])),
        1000
    );
    for (s, x, y) in [
        (&post, 0, 0),
        (&face, 300, 0),
        (&corner, 300, 0),
        (&ahead, 300, 0),
        (&ahead, 299, 0),
    ] {
        let want = if s.clear(p(0, 0), p(x, y)) { 1000 } else { 0 };
        assert_eq!(fraction_seen(at(x, y), area, s), want);
    }
}

/// A fração da Explosão com o muro, sem o motor: a mesma grade de 32 × 32 pontos, escalada por 64 para virar
/// pontos inteiros, e o raio testado contra cada muro com a conta da geometria. Só serve a coordenadas pequenas
/// (vezes 64, ainda dentro do mapa).
fn brute_burst_seen(list: &[W], center: (i32, i32), radius: i32, body: (i32, i32, i32)) -> u32 {
    let (bx, by, br) = body;
    let s = 64;
    let q = |x: i32, y: i32| p(x, y);
    let o = q(center.0 * s, center.1 * s);
    let scaled: Vec<(Point, Point, i32)> = list
        .iter()
        .map(|&((ax, ay), (cx, cy), t)| (q(ax * s, ay * s), q(cx * s, cy * s), t * s))
        .collect();
    let (min_x, min_y, span) = (bx - br, by - br, 2 * br);
    let (mut in_base, mut in_area) = (0_i64, 0_i64);
    for i in 0..32 {
        let x = s * min_x + (2 * i + 1) * span;
        for j in 0..32 {
            let y = s * min_y + (2 * j + 1) * span;
            let (dx, dy) = (i64::from(x - s * bx), i64::from(y - s * by));
            if dx * dx + dy * dy > i64::from(s * br).pow(2) {
                continue;
            }
            in_base += 1;
            let (ex, ey) = (i64::from(x - s * center.0), i64::from(y - s * center.1));
            if ex * ex + ey * ey > i64::from(s * radius).pow(2) {
                continue;
            }
            let free = scaled.iter().all(|&(a, b, t)| {
                let d2 = dist2_segment_segment(o, q(x, y), a, b);
                let t = i128::from(t);
                d2.num() * 4 > t * t * d2.den()
            });
            if free {
                in_area += 1;
            }
        }
    }
    u32::try_from((in_area * 1000 + in_base - 1) / in_base).unwrap_or(1000)
}

fn coord(span: i32) -> impl Strategy<Value = i32> {
    -span..=span
}

fn wall_list(span: i32, n: usize) -> impl Strategy<Value = Vec<W>> {
    prop::collection::vec(
        (
            (coord(span), coord(span)),
            (coord(span), coord(span)),
            0..=41_i32,
        ),
        0..n,
    )
}

fn base_shape() -> impl Strategy<Value = Shape> {
    (
        (coord(2000), coord(2000)),
        (coord(300), coord(300)),
        1..=300_i32,
        any::<bool>(),
    )
        .prop_map(|((x, y), (dx, dy), r, long)| {
            if long {
                capsule((x, y), (x + dx, y + dy), r)
            } else {
                circle(x, y, r)
            }
        })
}

fn any_dir() -> impl Strategy<Value = Dir> {
    (coord(50), coord(50))
        .prop_filter("direção nula", |&(x, y)| x != 0 || y != 0)
        .prop_map(|(x, y)| dir(x, y))
}

proptest! {
    // R70: o Leque e a Linha nascem na frente; nenhum ponto da base de quem lança fica dentro
    #[test]
    fn the_caster_is_never_in_its_own_area(
        caster in base_shape(),
        d in any_dir(),
        length in 0..=2000_i32,
    ) {
        let fan = Area::fan_from(caster, d, length).unwrap_or_else(|_| bad("leque"));
        let line = Area::line_from(caster, d, length, 100).unwrap_or_else(|_| bad("linha"));
        prop_assert_eq!(fraction_inside(caster, fan), 0);
        prop_assert_eq!(fraction_inside(caster, line), 0);
    }

    // o caso exato: cápsula de lado e direção pitagórica (o arredondamento não empurra nada)
    #[test]
    fn the_caster_is_never_in_its_own_area_on_exact_edges(
        (x, y) in (coord(2000), coord(2000)),
        k in 1..=60_i32,
        r in 1..=300_i32,
        which in 0..8_usize,
        sx in prop::bool::ANY,
        sy in prop::bool::ANY,
        scale in 1..=4_i32,
        length in 0..=2000_i32,
    ) {
        let triples = [(3, 4), (4, 3), (5, 12), (12, 5), (8, 15), (7, 24), (1, 0), (0, 1)];
        let (a, b) = triples[which];
        let (fx, fy) = (if sx { -a } else { a } * scale, if sy { -b } else { b } * scale);
        let caster = capsule((x, y), (x - k * fy / scale, y + k * fx / scale), r);
        let d = dir(fx, fy);
        let fan = Area::fan_from(caster, d, length).unwrap_or_else(|_| bad("leque"));
        let line = Area::line_from(caster, d, length, 100).unwrap_or_else(|_| bad("linha"));
        prop_assert_eq!(fraction_inside(caster, fan), 0);
        prop_assert_eq!(fraction_inside(caster, line), 0);
        let round = circle(x, y, r);
        let fan = Area::fan_from(round, d, length).unwrap_or_else(|_| bad("leque"));
        let line = Area::line_from(round, d, length, 100).unwrap_or_else(|_| bad("linha"));
        prop_assert_eq!(fraction_inside(round, fan), 0);
        prop_assert_eq!(fraction_inside(round, line), 0);
    }

    // a frente fica fora da base, a menos de 1,5 cm por eixo da borda exata: medida na direção, de r a r + 3
    #[test]
    fn the_front_is_on_the_edge(caster in base_shape(), d in any_dir()) {
        let f = front_of(caster, d).unwrap_or_else(|_| bad("frente"));
        let (fx, fy) = d.components();
        let (a, b) = caster.axis();
        let ahead = |q: Point| i64::from(q.x()) * i64::from(fx) + i64::from(q.y()) * i64::from(fy);
        // quanto a frente passa da ponta do eixo, vezes |dir|
        let lead = ahead(f) - ahead(a).max(ahead(b));
        let n = i64::from(fx).pow(2) + i64::from(fy).pow(2);
        let r = i64::from(caster.radius());
        prop_assert!(lead >= 0);
        prop_assert!(lead * lead >= r * r * n, "{lead} {r} {n}");
        prop_assert!(lead * lead < (r + 3) * (r + 3) * n, "{lead} {r} {n}");
    }

    // a conta do motor é a da grade escalada com o raio testado muro a muro pela geometria
    #[test]
    fn the_wall_count_matches_the_plain_count(
        list in wall_list(400, 8),
        center in (coord(300), coord(300)),
        radius in 0..=500_i32,
        body in (coord(300), coord(300), 1..=60_i32),
    ) {
        let s = sight(&list);
        let area = burst(center.0, center.1, radius);
        let base = circle(body.0, body.1, body.2);
        prop_assert_eq!(fraction_seen(base, area, &s), brute_burst_seen(&list, center, radius, body));
    }

    // o ponto (raio zero) segue a linha de visão: dentro da área e à vista da origem
    #[test]
    fn a_point_follows_the_line_of_sight(
        list in wall_list(1500, 12),
        center in (coord(1500), coord(1500)),
        at in (coord(1500), coord(1500)),
    ) {
        let s = sight(&list);
        let area = burst(center.0, center.1, 5000);
        let want = if s.clear(p(center.0, center.1), p(at.0, at.1)) { 1000 } else { 0 };
        prop_assert_eq!(fraction_seen(circle(at.0, at.1, 0), area, &s), want);
    }

    // o muro só tira: nunca mais do que sem ele, e a ordem dos muros não muda nada
    #[test]
    fn walls_only_take_away(
        list in wall_list(1500, 12),
        caster in base_shape(),
        d in any_dir(),
        body in base_shape(),
    ) {
        let s = sight(&list);
        let mut rev = list.clone();
        rev.reverse();
        let r = sight(&rev);
        let fan = Area::fan_from(caster, d, 1500).unwrap_or_else(|_| bad("leque"));
        let seen = fraction_seen(body, fan, &s);
        prop_assert!(seen <= fraction_inside(body, fan));
        prop_assert_eq!(seen, fraction_seen(body, fan, &r));
        prop_assert_eq!(fraction_seen(body, fan, &sight(&[])), fraction_inside(body, fan));
    }
}
