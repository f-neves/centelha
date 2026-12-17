//! CB3, a linha de visão plana: muro tapa o raio que encosta nele, a peça vê se alguma coluna da silhueta do
//! outro aparece, e a resposta é a mesma nos dois sentidos e com os muros em qualquer ordem.

use centelha_grid::Point;
use centelha_grid::geometry::dist2_segment_segment;
use centelha_grid::path::Wall;
use centelha_grid::sight::Sight;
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

/// A conta sem grade: algum muro chega a meia espessura do segmento.
fn brute_clear(list: &[W], a: Point, b: Point) -> bool {
    !list.iter().any(|&((ax, ay), (bx, by), t)| {
        let d2 = dist2_segment_segment(a, b, p(ax, ay), p(bx, by));
        let t = i128::from(t);
        d2.num() * 4 <= t * t * d2.den()
    })
}

#[test]
fn an_open_field_sees_everyone() {
    let s = sight(&[]);
    assert!(s.clear(p(0, 0), p(30_000, -30_000)));
    assert!(s.sees(p(0, 0), 25, p(5000, 0), 25));
}

#[test]
fn a_wall_between_hides_both_ways() {
    let s = sight(&[((500, -200), (500, 200), 20)]);
    assert!(!s.sees(p(0, 0), 25, p(1000, 0), 25));
    assert!(!s.sees(p(1000, 0), 25, p(0, 0), 25));
    // de lado, fora do muro, as duas se veem
    assert!(s.sees(p(0, 400), 25, p(1000, 400), 25));
}

#[test]
fn any_column_in_sight_is_enough() {
    // O muro cobre o centro e metade da silhueta: a coluna de cima, a 6/7 do raio, passa a 10,5 cm da quina
    // (meia espessura 10) e aparece.
    let s = sight(&[((500, -200), (500, 0), 20)]);
    assert!(
        !s.clear(p(0, 0), p(1000, 0)),
        "o raio do centro encosta na quina"
    );
    assert!(s.sees(p(0, 0), 25, p(1000, 0), 25));
    // com o muro 40 cm mais alto, nenhuma coluna passa, em nenhum dos dois sentidos
    let s = sight(&[((500, -200), (500, 40), 20)]);
    assert!(!s.sees(p(0, 0), 25, p(1000, 0), 25));
}

#[test]
fn odd_thickness_does_not_round() {
    // espessura 21: meia espessura 10,5; o raio a 11 cm do eixo passa, a 10 encosta
    let odd = sight(&[((-500, 0), (500, 0), 21)]);
    assert!(odd.clear(p(-200, 11), p(200, 11)));
    assert!(!odd.clear(p(-200, 10), p(200, 10)));
    assert!(odd.clear(p(-200, -11), p(200, -11)));
    // espessura 22: o raio a 11 cm encosta na face e já não passa
    let even = sight(&[((-500, 0), (500, 0), 22)]);
    assert!(!even.clear(p(-200, 11), p(200, 11)));
    assert!(even.clear(p(-200, 12), p(200, 12)));
    // o mesmo na face de um muro em pé, pelos dois lados (a caixa do muro termina bem onde o raio passa)
    let up = sight(&[((0, 0), (0, 300), 20)]);
    assert!(!up.clear(p(10, -50), p(10, 350)));
    assert!(!up.clear(p(-10, -50), p(-10, 350)));
    assert!(up.clear(p(11, -50), p(11, 350)));
    assert!(up.clear(p(-11, -50), p(-11, 350)));
}

#[test]
fn a_ray_grazing_the_corner() {
    // A quina é redonda (meia espessura 10 em volta da ponta (0, 300)): o raio rente a ela, a 10 cm, encosta e
    // não passa; 1 cm além, passa. O mesmo na outra ponta e num raio inclinado tangente à quina.
    let s = sight(&[((0, 0), (0, 300), 20)]);
    assert!(!s.clear(p(-100, 310), p(100, 310)));
    assert!(s.clear(p(-100, 311), p(100, 311)));
    assert!(!s.clear(p(-100, -10), p(100, -10)));
    assert!(s.clear(p(-100, -11), p(100, -11)));
    // a reta 3x + 4y = 1250 fica a 1250/5 - 300·4/5 = 10 cm da ponta (0, 300)
    assert!(!s.clear(p(-150, 425), p(250, 125)));
    // a reta 3x + 4y = 1255 fica a 11 cm
    assert!(s.clear(p(-151, 427), p(249, 127)));
}

#[test]
fn walls_of_zero_thickness_leave_no_gap_at_a_corner() {
    let s = sight(&[((0, 0), (100, 0), 0), ((0, 0), (0, 100), 0)]);
    assert!(
        !s.clear(p(50, 50), p(-50, -50)),
        "pela quina exata não passa"
    );
    assert!(
        !s.clear(p(50, -50), p(50, 50)),
        "atravessar o muro não passa"
    );
    assert!(s.clear(p(150, -50), p(150, 50)), "ao lado da ponta passa");
}

#[test]
fn the_widest_map_gives_the_answer_of_every_wall() {
    // os muros nos cantos do maior mapa, um deles com a maior espessura: a grade de 369 × 369 células
    let list = [
        ((-32_767, -32_767), (-31_000, -32_767), 8192),
        ((32_000, 32_000), (32_000, 31_000), 20),
        ((32_767, 32_767), (32_767, 32_767), 0),
        ((0, -100), (0, 100), 10),
    ];
    let s = sight(&list);
    for (a, b) in [
        (p(-31_500, -32_500), p(-31_500, -31_500)),
        (p(31_500, 31_500), p(32_500, 31_500)),
        (p(-100, 0), p(100, 0)),
        (p(-100, 200), p(100, 200)),
        (p(-32_767, -32_767), p(32_767, 32_767)),
        (p(-32_767, -28_000), p(-20_000, -28_000)),
        (p(-32_767, -28_670), p(-20_000, -28_670)),
        (p(32_000, 32_767), p(32_767, 32_000)),
    ] {
        assert_eq!(s.clear(a, b), brute_clear(&list, a, b), "{a:?} {b:?}");
    }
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

proptest! {
    // a grade só escolhe quais muros testar: a resposta é a da conta com todos os muros
    #[test]
    fn the_grid_gives_the_answer_of_every_wall(
        list in wall_list(1500, 16),
        a in (coord(1500), coord(1500)),
        b in (coord(1500), coord(1500)),
    ) {
        let s = sight(&list);
        let (a, b) = (p(a.0, a.1), p(b.0, b.1));
        prop_assert_eq!(s.clear(a, b), brute_clear(&list, a, b));
    }

    #[test]
    fn the_grid_gives_the_answer_of_every_wall_on_a_wide_map(
        list in wall_list(32_000, 8),
        a in (coord(32_000), coord(32_000)),
        b in (coord(32_000), coord(32_000)),
    ) {
        let s = sight(&list);
        let (a, b) = (p(a.0, a.1), p(b.0, b.1));
        prop_assert_eq!(s.clear(a, b), brute_clear(&list, a, b));
    }

    // CB3: se uma vê, as duas se veem; e a ordem dos muros não muda nada
    #[test]
    fn seeing_is_symmetric_and_ignores_the_order_of_the_walls(
        list in wall_list(1000, 12),
        a in (coord(1000), coord(1000), 0..=60_i32),
        b in (coord(1000), coord(1000), 0..=60_i32),
    ) {
        let s = sight(&list);
        let mut rev = list.clone();
        rev.reverse();
        let r = sight(&rev);
        let (pa, pb) = (p(a.0, a.1), p(b.0, b.1));
        let ab = s.sees(pa, a.2, pb, b.2);
        prop_assert_eq!(ab, s.sees(pb, b.2, pa, a.2));
        prop_assert_eq!(ab, r.sees(pa, a.2, pb, b.2));
        prop_assert_eq!(s.clear(pa, pb), s.clear(pb, pa));
    }
}
