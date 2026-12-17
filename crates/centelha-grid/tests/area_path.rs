//! CB7 (a fração do corpo dentro da área) e CB8 (o caminho e o terreno difícil).

use centelha_grid::area::{Area, AreaBand, band, fraction_inside};
use centelha_grid::geometry::COORD_MAX;
use centelha_grid::path::{Blocker, PathRefusal, Wall, check_path};
use centelha_grid::{Dir, Point, Shape};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn circle(x: i32, y: i32, r: i32) -> Shape {
    Shape::circle(p(x, y), r).unwrap_or_else(|_| bad("círculo"))
}

fn dir(dx: i32, dy: i32) -> Dir {
    Dir::new(dx, dy).unwrap_or_else(|_| bad("direção"))
}

fn burst(x: i32, y: i32, r: i32) -> Area {
    Area::burst(p(x, y), r).unwrap_or_else(|_| bad("explosão"))
}

fn line(x: i32, y: i32, d: Dir, length: i32) -> Area {
    Area::line_from(circle(x, y, 0), d, length, 100).unwrap_or_else(|_| bad("linha"))
}

fn fan(x: i32, y: i32, d: Dir, length: i32) -> Area {
    Area::fan_from(circle(x, y, 0), d, length).unwrap_or_else(|_| bad("leque"))
}

#[test]
fn the_bands_follow_the_rule() {
    // T175: mais de 50% inteiro, mais de 10% metade, até 10% metade com teste, nada fora
    assert_eq!(band(0), AreaBand::Out);
    assert_eq!(band(1), AreaBand::Light);
    assert_eq!(band(100), AreaBand::Light);
    assert_eq!(band(101), AreaBand::Half);
    assert_eq!(band(500), AreaBand::Half, "metade exata não é mais de 50%");
    assert_eq!(band(501), AreaBand::Full);
    assert_eq!(band(1000), AreaBand::Full);
}

#[test]
fn whole_half_and_no_body_inside() {
    let token = circle(0, 0, 25);
    assert_eq!(fraction_inside(token, burst(0, 0, 200)), 1000);
    assert_eq!(fraction_inside(token, burst(1000, 0, 200)), 0);
    // a Explosão de raio enorme com o centro bem longe corta a peça quase numa reta pelo meio
    let half = fraction_inside(token, burst(10_000, 0, 10_000));
    assert!((480..=520).contains(&half), "{half}");
    // a Linha de 1 m de largura, com a borda passando pelo centro da peça: metade exata pela simetria da grade
    assert_eq!(fraction_inside(token, line(-500, 50, dir(1, 0), 1000)), 500);
    assert_eq!(band(500), AreaBand::Half);
}

#[test]
fn the_fan_opens_thirty_degrees_to_each_side() {
    // ponto de raio zero: dentro ou fora pelo ponto do eixo; tan 30° = 0,57735...
    let tip = |x, y| Shape::circle(p(x, y), 0).unwrap_or_else(|_| bad("ponto"));
    let f = fan(0, 0, dir(1, 0), 2000);
    assert_eq!(fraction_inside(tip(1000, 577), f), 1000);
    assert_eq!(fraction_inside(tip(1000, 578), f), 0);
    assert_eq!(fraction_inside(tip(1000, -577), f), 1000);
    assert_eq!(fraction_inside(tip(-10, 0), f), 0, "atrás de quem lança");
    assert_eq!(
        fraction_inside(tip(2000, 0), f),
        1000,
        "na ponta, a borda conta"
    );
    assert_eq!(fraction_inside(tip(2001, 0), f), 0);
}

#[test]
fn length_counts_from_the_edge_of_the_caster() {
    // P1 e R70: quem lança tem raio 50; a Linha de 4 m nasce na frente dele e chega a 4,5 m do centro
    let l = Area::line_from(circle(0, 0, 50), dir(1, 0), 400, 100).unwrap_or_else(|_| bad("linha"));
    let tip = |x| Shape::circle(p(x, 0), 0).unwrap_or_else(|_| bad("ponto"));
    assert_eq!(fraction_inside(tip(450), l), 1000);
    assert_eq!(fraction_inside(tip(451), l), 0);
}

#[test]
fn a_straight_walk_costs_its_length() {
    assert_eq!(
        check_path(25, &[p(0, 0), p(1000, 0)], &[], &[], &[]),
        Ok(1_000_000)
    );
    assert_eq!(check_path(25, &[p(0, 0)], &[], &[], &[]), Ok(0));
    assert_eq!(
        check_path(25, &[p(0, 0), p(300, 400), p(300, 400)], &[], &[], &[]),
        Ok(500_000)
    );
}

#[test]
fn difficult_ground_costs_double_only_inside() {
    // um quadrado de 2 m no meio de 10 m: 8 m normais e 2 m em dobro
    let sq = vec![p(400, -100), p(600, -100), p(600, 100), p(400, 100)];
    assert_eq!(
        check_path(
            25,
            &[p(0, 0), p(1000, 0)],
            &[],
            &[],
            std::slice::from_ref(&sq)
        ),
        Ok(1_200_000)
    );
    // andar exatamente na divisa paga o de cima (P2)
    assert_eq!(
        check_path(
            25,
            &[p(400, -100), p(600, -100)],
            &[],
            &[],
            std::slice::from_ref(&sq)
        ),
        Ok(400_000)
    );
    // passar raspando a quina não muda nada
    assert_eq!(
        check_path(
            25,
            &[p(0, -300), p(800, 500)],
            &[],
            &[],
            std::slice::from_ref(&sq)
        ),
        // 800·√2 cm, cortado na quina em dois pedaços de 565.685,4 milésimos, cada um para cima
        Ok(1_131_372)
    );
    // começa dentro e sai
    assert_eq!(
        check_path(25, &[p(500, 0), p(1000, 0)], &[], &[], &[sq]),
        Ok(100_000 * 2 + 400_000)
    );
}

#[test]
fn an_odd_line_keeps_its_half_centimetre() {
    // Linha de 101 cm de largura sobre o eixo x: um ponto a 50,5 cm do eixo ainda está dentro (borda)
    let wide = Area::line_from(
        circle(0, 0, 0),
        Dir::new(1, 0).unwrap_or_else(|_| bad("dir")),
        1000,
        101,
    )
    .unwrap_or_else(|_| bad("linha"));
    let narrow = Area::line_from(
        circle(0, 0, 0),
        Dir::new(1, 0).unwrap_or_else(|_| bad("dir")),
        1000,
        100,
    )
    .unwrap_or_else(|_| bad("linha"));
    // um ponto de raio zero em y = 50: dentro das duas; em y = 51: fora das duas (50,5 < 51)
    assert_eq!(fraction_inside(circle(500, 50, 0), wide), 1000);
    assert_eq!(fraction_inside(circle(500, 50, 0), narrow), 1000);
    assert_eq!(fraction_inside(circle(500, 51, 0), wide), 0);
    // a diferença aparece na base: um círculo de raio 1 em y = 51 tem parte dentro só na de 101
    assert!(
        fraction_inside(circle(500, 51, 1), wide) > fraction_inside(circle(500, 51, 1), narrow)
    );
}

#[test]
fn an_odd_wall_keeps_its_half_centimetre() {
    // muro de 1 cm sobre o eixo x: a peça de raio 25 a 25 cm do eixo invade meio centímetro dele
    let wall = [Wall::new(p(-100, 0), p(100, 0), 1).unwrap_or_else(|_| bad("muro"))];
    let along = |y: i32| check_path(25, &[p(-500, y), p(500, y)], &wall, &[], &[]);
    assert!(along(25).is_err());
    assert!(along(26).is_ok());
    // muro de 2 cm: a 26 cm encosta (pode)
    let wall = [Wall::new(p(-100, 0), p(100, 0), 2).unwrap_or_else(|_| bad("muro"))];
    assert!(check_path(25, &[p(-500, 26), p(500, 26)], &wall, &[], &[]).is_ok());
    assert!(check_path(25, &[p(-500, 25), p(500, 25)], &wall, &[], &[]).is_err());
}

#[test]
fn the_ten_percent_line_is_exact() {
    // 82 das 812 amostras da base (10,1%): mais de 10%, metade sem teste
    let f = fraction_inside(circle(0, 0, 25), burst(0, 1, 8));
    assert_eq!(f, 101);
    assert_eq!(band(f), AreaBand::Half);
}

#[test]
fn walls_and_tokens_stop_the_path_but_touching_is_fine() {
    let wall = Wall::new(p(500, -500), p(500, 500), 20).unwrap_or_else(|_| bad("muro"));
    assert_eq!(
        check_path(25, &[p(0, 0), p(1000, 0)], &[wall], &[], &[]),
        Err(PathRefusal::Blocked {
            segment: 0,
            by: Blocker::Wall(0)
        })
    );
    // parar encostado no muro: raio 25 mais meia espessura 10 = 35 cm do eixo
    assert_eq!(
        check_path(25, &[p(0, 0), p(465, 0)], &[wall], &[], &[]),
        Ok(465_000)
    );
    assert!(check_path(25, &[p(0, 0), p(466, 0)], &[wall], &[], &[]).is_err());
    let enemy = circle(500, 40, 25);
    assert_eq!(
        check_path(25, &[p(0, 0), p(100, 0), p(1000, 0)], &[], &[enemy], &[]),
        Err(PathRefusal::Blocked {
            segment: 1,
            by: Blocker::Token(0)
        })
    );
    // passar a 50 cm de centro a centro: encosta e passa
    assert!(check_path(25, &[p(0, 0), p(1000, 0)], &[], &[circle(500, 50, 25)], &[]).is_ok());
}

fn coord() -> impl Strategy<Value = i32> {
    -COORD_MAX / 4..=COORD_MAX / 4
}

fn point() -> impl Strategy<Value = Point> {
    (coord(), coord()).prop_map(|(x, y)| p(x, y))
}

fn rot90(q: Point) -> Point {
    p(-q.y(), q.x())
}

proptest! {
    #[test]
    fn path_cost_is_between_one_and_two_lengths(a in point(), b in point(), c in point(), w in 1..3000i32, h in 1..3000i32) {
        let sq = vec![c, p(c.x() + w.min(COORD_MAX - c.x()), c.y()), p(c.x() + w.min(COORD_MAX - c.x()), c.y() + h.min(COORD_MAX - c.y())), p(c.x(), c.y() + h.min(COORD_MAX - c.y()))];
        let plain = check_path(10, &[a, b], &[], &[], &[]);
        let rough = check_path(10, &[a, b], &[], &[], std::slice::from_ref(&sq));
        let back = check_path(10, &[b, a], &[], &[], &[sq]);
        let (Ok(plain), Ok(rough), Ok(back)) = (plain, rough, back) else { return Err(TestCaseError::fail("recusou sem muro")) };
        // cada pedaço arredonda para cima: no máximo 1 milésimo a mais por pedaço (até 5 pedaços num retângulo)
        prop_assert!(rough + 10 >= plain);
        prop_assert!(rough <= 2 * plain + 10);
        prop_assert_eq!(rough, back, "o mesmo caminho nos dois sentidos custa o mesmo");
    }

    #[test]
    fn area_fraction_turns_with_the_board(c in point(), t in point(), r in 0..300i32, len in 0..3000i32, dx in -20..=20i32, dy in -20..=20i32) {
        prop_assume!(dx != 0 || dy != 0);
        let token = Shape::circle(t, r).unwrap_or_else(|_| bad("peça"));
        let turned = Shape::circle(rot90(t), r).unwrap_or_else(|_| bad("peça"));
        let (cs, ct) = (Shape::circle(c, 0).unwrap_or_else(|_| bad("ponto")), Shape::circle(rot90(c), 0).unwrap_or_else(|_| bad("ponto")));
        let l = Area::line_from(cs, dir(dx, dy), len, 100).unwrap_or_else(|_| bad("linha"));
        let lt = Area::line_from(ct, dir(-dy, dx), len, 100).unwrap_or_else(|_| bad("linha"));
        prop_assert_eq!(fraction_inside(token, l), fraction_inside(turned, lt));
        let f = Area::fan_from(cs, dir(dx, dy), len).unwrap_or_else(|_| bad("leque"));
        let ft = Area::fan_from(ct, dir(-dy, dx), len).unwrap_or_else(|_| bad("leque"));
        prop_assert_eq!(fraction_inside(token, f), fraction_inside(turned, ft));
        prop_assert!(fraction_inside(token, f) <= 1000);
    }
}

/// O pior caso da ordenação dos cortes: um pente de lama com 250 dentes, que o trecho atravessa, com as bordas
/// listadas de trás para a frente (cada corte novo vai para o começo da lista). São 500 cortes, cerca de 18 vezes o
/// máximo da cena de teste; o custo sai exato e a conta não passa de um segundo mesmo sem otimização.
#[test]
fn a_comb_of_mud_crossed_backwards_stays_fast() {
    let teeth: i32 = 250;
    // dente k em x de 20k a 20k + 10, de y = 0 a 100, sobre uma base de y = -100 a 0
    let mut comb = vec![p(0, -100), p(20 * teeth - 10, -100)];
    for k in (0..teeth).rev() {
        comb.push(p(20 * k + 10, 100));
        comb.push(p(20 * k, 100));
        if k > 0 {
            comb.push(p(20 * k, 0));
            comb.push(p(20 * k - 10, 0));
        }
    }
    let start = std::time::Instant::now();
    let cost = check_path(0, &[p(-10, 50), p(20 * teeth, 50)], &[], &[], &[comb]);
    let took = start.elapsed();
    // o trecho mede 20·250 + 10 cm, dos quais 250 dentes de 10 cm em dobro
    let full = i64::from(20 * teeth + 10);
    let mud = i64::from(10 * teeth);
    assert_eq!(cost, Ok(u64::try_from((full + mud) * 1000).unwrap_or(0)));
    assert!(took < std::time::Duration::from_secs(1), "levou {took:?}");
}
