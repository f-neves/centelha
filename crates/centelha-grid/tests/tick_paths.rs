//! Por onde andou cada peça no Tick (`TickOutcome::paths`, os `caminhos` do evento): as dobras, os instantes, e o que o
//! caminho não pode dizer sobre quem o grupo não vê.

use centelha_grid::Point;
use centelha_grid::geometry::length_millis;
use centelha_grid::ground::Support;
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{
    Body, Field, Order, PATH_POINTS_MAX, TICK_END, TickOutcome, resolve_tick_full,
};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn body(x: i32, y: i32, side: u32, lift: u32) -> Body {
    Body {
        pos: p(x, y),
        radius: 25,
        side,
        standing: true,
        overhead_lift: lift,
        reach: 100,
        height: 170,
        support: Support::Biped,
        swarm: None,
    }
}

fn along(path: &[(i32, i32)], speed: i32) -> Order {
    Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed,
        jump: false,
    }
}

fn run(pieces: &[(u32, Body, Option<Order>)], walls: &[Wall]) -> TickOutcome {
    let bodies = pieces.iter().map(|&(id, b, _)| (id, b)).collect();
    let orders = pieces
        .iter()
        .filter_map(|(id, _, o)| Some((*id, o.clone()?)))
        .collect();
    let field = Field {
        walls,
        difficult: &[],
        ground: None,
    };
    resolve_tick_full(&bodies, &orders, field)
}

fn path(out: &TickOutcome, id: u32) -> Vec<(i32, i32, u16)> {
    let list = out.paths.get(&id).map_or(&[][..], Vec::as_slice);
    list.iter().map(|(q, t)| (q.x(), q.y(), *t)).collect()
}

fn far2(q: (i32, i32, u16), c: (i32, i32)) -> i64 {
    let (x, y) = (i64::from(q.0 - c.0), i64::from(q.1 - c.1));
    x * x + y * y
}

#[test]
fn the_bends_and_the_instants() {
    let one = |order| path(&run(&[(1, body(0, 0, 0, 1), Some(order))], &[]), 1);
    let route = [(100, 0), (100, 100), (400, 100)];
    // 250 cm de passo: a dobra a 100 e a 200
    let now = vec![(0, 0, 0), (100, 0, 400), (100, 100, 800), (150, 100, 1000)];
    assert_eq!(one(along(&route, 250)), now);
    // quem chega antes do fim do Tick, no instante em que chega; e quem para bem na dobra
    assert_eq!(one(along(&route[..1], 250)), [(0, 0, 0), (100, 0, 400)]);
    assert_eq!(one(along(&route, 100)), [(0, 0, 0), (100, 0, 1000)]);
    // a volta ao começo também é caminho
    assert_eq!(
        one(along(&[(100, 0), (0, 0)], 400)),
        [(0, 0, 0), (100, 0, 250), (0, 0, 500)]
    );
    // quem não sai do lugar não tem
    for still in [along(&[], 250), along(&route, 0), along(&[(0, 0)], 250)] {
        assert!(one(still).is_empty());
    }
}

/// A peça que perde o lugar vai da última dobra direto a onde terminou: nada no caminho dela chega mais perto do lugar
/// ocupado do que o lugar em que ela ficou.
#[test]
fn who_is_put_aside_does_not_point_at_the_taken_place() {
    let taken = (300, 0);
    // com uma ou duas dobras perto do lugar, elas também saem do caminho
    for last in [
        &[(300, 0)][..],
        &[(290, 0), (300, 0)],
        &[(270, 0), (290, 0), (300, 0)],
    ] {
        let mut route = vec![(0, 200), (100, 0)];
        route.extend_from_slice(last);
        let me = (1, body(0, 0, 0, 1), Some(along(&route, 900)));
        // a 9 (que o grupo pode não ver) chega ao mesmo ponto no mesmo instante, com mais FAH
        let foe = (9, body(300, 623, 1, 50), Some(along(&[taken], 900)));
        let out = run(&[me, foe], &[]);
        assert_eq!(out.pushes, [(1, vec![9])]);
        assert_eq!(out.positions[&9], p(300, 0));
        let end = out.positions[&1];
        let got = path(&out, 1);
        assert_eq!(got[..3], [(0, 0, 0), (0, 200, 222), (100, 0, 470)]);
        assert_eq!(got.len(), 4, "{got:?}");
        // o fim é o instante em que ela parou
        assert_eq!((got[3].0, got[3].1, got[3].2 / 10), (end.x(), end.y(), 69));
        assert!(got.iter().all(|&q| far2(q, taken) >= 50 * 50), "{got:?}");
    }
}

/// A que recua pelo próprio caminho termina onde parou: o caminho não vai até a que a tirou de lá e volta.
#[test]
fn who_backs_off_ends_where_it_stopped() {
    // um corredor de 60 cm, com os dois lugares ao lado da 9 ocupados: atrás a 8, na frente a 7, que deixam passar as
    // suas
    let wall = |y: i32| Wall::new(p(100, y), p(900, y), 0).unwrap_or_else(|_| bad("muro"));
    let walls = [wall(-30), wall(30)];
    let me = (1, body(0, 0, 0, 1), Some(along(&[(150, 0), (400, 0)], 900)));
    let foe = (9, body(800, 0, 1, 50), Some(along(&[(400, 0)], 900)));
    let friend = (8, body(330, 0, 0, 1), None);
    let other = (7, body(470, 0, 1, 1), None);
    let out = run(&[me, foe, friend, other], &walls);
    assert_eq!(out.positions[&9], p(400, 0));
    let end = out.positions[&1];
    assert!((270..=280).contains(&end.x()) && end.y() == 0, "{end:?}");
    // o instante é o da passagem por ali: ela fica parada até o fim do Tick
    let at = u16::try_from(end.x() * 10 / 9).unwrap_or(0);
    assert_eq!(path(&out, 1), [(0, 0, 0), (150, 0, 166), (end.x(), 0, at)]);
}

/// O teto de pontos conta os da ordem, e não os andados: num caminho que cruza a si mesmo, a que foi barrada no
/// cruzamento e a que deu a volta inteira terminam no mesmo lugar, e nenhuma das duas tem caminho.
#[test]
fn the_limit_does_not_tell_who_was_barred() {
    let turns: Vec<(i32, i32)> = (0..12)
        .map(|k| {
            if k % 2 == 0 {
                (200 + 5 * k, 60)
            } else {
                (200 + 5 * k, 0)
            }
        })
        .collect();
    let me = |n: usize| (1, body(0, 0, 0, 1), Some(along(&turns[..n], 5000)));
    // com o começo, 13 pontos cabem e 14 não
    let twelve = run(&[me(12)], &[]);
    assert_eq!(path(&twelve, 1).len(), PATH_POINTS_MAX);
    let mut longer = turns.clone();
    longer.push((600, 0));
    let order = |speed| Some(along(&longer, speed));
    assert!(path(&run(&[(1, body(0, 0, 0, 1), order(5000))], &[]), 1).is_empty());
    // barrada logo no primeiro trecho, com 2 pontos andados: também não
    let foe = (9, body(150, 45, 1, 50), None);
    let barred = run(&[(1, body(0, 0, 0, 1), order(5000)), foe], &[]);
    assert_ne!(barred.positions[&1], p(0, 0));
    assert_ne!(barred.positions[&1], p(600, 0));
    assert!(path(&barred, 1).is_empty());
    // nem barrada por um muro
    let wall = Wall::new(p(150, -100), p(150, 200), 0).unwrap_or_else(|_| bad("muro"));
    let walled = run(&[(1, body(0, 0, 0, 1), order(5000))], &[wall]);
    assert_ne!(walled.positions[&1], p(0, 0));
    assert!(path(&walled, 1).is_empty());
    // o passo que acaba bem na última dobra que cabe não conta a seguinte
    let mut stairs: Vec<(i32, i32)> = (0..12)
        .map(|k| (100 * (k / 2 + 1), 100 * i32::from(k % 4 == 1 || k % 4 == 2)))
        .collect();
    stairs.push((2000, 0));
    let just = run(&[(1, body(0, 0, 0, 1), Some(along(&stairs, 1200)))], &[]);
    assert_eq!(path(&just, 1).len(), PATH_POINTS_MAX);
    // os pontos além do passo não contam
    assert_eq!(
        path(&run(&[(1, body(0, 0, 0, 1), order(100))], &[]), 1).len(),
        2
    );
}

/// Um muro entre a última dobra e o lugar em que ela foi posta não muda o caminho: ele acaba onde a peça ficou.
#[test]
fn the_wall_between_the_bend_and_the_place() {
    let wall = Wall::new(p(145, 147), p(0, 215), 0).unwrap_or_else(|_| bad("muro"));
    let scene = |route: &[(i32, i32)]| {
        let me = (1, body(171, 31, 0, 0), Some(along(route, 900)));
        let foe = (2, body(155, 328, 1, 2), Some(along(&[(178, 208)], 900)));
        let friend = (3, body(197, 135, 0, 0), Some(along(&[(226, 162)], 900)));
        let out = run(&[me, foe, friend], &[wall]);
        assert_eq!(out.positions[&1], p(130, 188));
        path(&out, 1).iter().map(|q| (q.0, q.1)).collect::<Vec<_>>()
    };
    let (start, bend, end) = ((171, 31), (175, 53), (130, 188));
    assert_eq!(scene(&[(204, 214)]), [start, end]);
    assert_eq!(scene(&[bend, (204, 214)]), [start, bend, end]);
    let last = [p(bend.0, bend.1), p(end.0, end.1)];
    assert!(check_path(1, &last, &[wall], &[], &[]).is_err());
}

/// Com o caminho no teto de pontos, a posta de lado ainda tem o lugar final: ele entra no do ponto que ela perdeu.
#[test]
fn the_place_fits_in_the_longest_path() {
    let mut turns: Vec<(i32, i32)> = (0..11)
        .map(|k| (100 * (k / 2 + 1), 100 * i32::from(k % 4 == 1 || k % 4 == 2)))
        .collect();
    let taken = (900, 100);
    turns.push(taken);
    let me = (1, body(0, 0, 0, 1), Some(along(&turns, 5000)));
    let alone = path(&run(std::slice::from_ref(&me), &[]), 1);
    assert_eq!(alone.len(), PATH_POINTS_MAX);
    let foe = (9, body(900, 1500, 1, 50), Some(along(&[taken], 5000)));
    let out = run(&[me, foe], &[]);
    assert_eq!(out.pushes, [(1, vec![9])]);
    let (got, end) = (path(&out, 1), out.positions[&1]);
    assert_ne!(end, p(taken.0, taken.1));
    assert_eq!(got.len(), PATH_POINTS_MAX);
    assert_eq!(got[..PATH_POINTS_MAX - 1], alone[..PATH_POINTS_MAX - 1]);
    assert_eq!(got.last().map(|q| (q.0, q.1)), Some((end.x(), end.y())));
}

/// Na lama o trecho custa o dobro: o instante da dobra é o do passo gasto, e não o da distância.
#[test]
fn the_mud_takes_its_time() {
    let mud = [vec![p(-50, -50), p(100, -50), p(100, 50), p(-50, 50)]];
    let bodies = [(1, body(0, 0, 0, 1))].into();
    let orders = [(1, along(&[(200, 0), (200, 300)], 400))].into();
    let field = Field {
        walls: &[],
        difficult: &mud,
        ground: None,
    };
    let out = resolve_tick_full(&bodies, &orders, field);
    // 100 cm na lama (200) e 100 fora: a dobra a 300 dos 400, e mais 100 depois dela
    assert_eq!(path(&out, 1), [(0, 0, 0), (200, 0, 750), (200, 100, 1000)]);
    // parada no meio do trecho da lama por quem está no caminho: 60 cm andados, 120 gastos, até a folga
    let bodies = [(1, body(0, 0, 0, 1)), (2, body(112, 0, 1, 1))].into();
    let out = resolve_tick_full(&bodies, &orders_to(400), field);
    let got = path(&out, 1);
    assert!(
        matches!(got[..], [_, (x, 0, at)] if x > 50 && i32::from(at) == x * 5),
        "{got:?}"
    );
}

fn orders_to(speed: i32) -> std::collections::BTreeMap<u32, Order> {
    [(1, along(&[(200, 0)], speed))].into()
}

/// Se a peça pode ter sido tirada do lugar em que parou: outra mexeu nela no assentamento, e ela não está só recuada no
/// próprio caminho. Quem cedeu metade (as duas se empurram) pode ter saído por 1 cm, e conta como tirada.
fn put_aside(out: &TickOutcome, id: u32, start: Point, order: Option<&Order>) -> bool {
    let by = |a: u32, b: u32| out.pushes.iter().any(|(x, y)| *x == a && y.contains(&b));
    let pushed = out.pushes.iter().filter(|x| x.0 == id);
    let halved = pushed.clone().flat_map(|x| &x.1).any(|&b| by(b, id));
    let last = out.paths.get(&id).and_then(|got| got.last());
    let backed = order
        .zip(last)
        .is_some_and(|(o, &q)| walked_there(start, o, q));
    pushed.count() > 0 && (halved || !backed)
}

/// Se `end` está a menos de 2 cm de um trecho da ordem, e o instante `at` é o de quando a peça passou por ali.
fn walked_there(start: Point, order: &Order, (end, at): (Point, u16)) -> bool {
    let Order::GoAlong { path, speed, .. } = order else {
        return false;
    };
    let speed = u64::try_from(*speed).unwrap_or(1).max(1);
    let (mut from, mut walked) = (start, 0);
    for &to in path {
        let here = walked + length_millis(end.x() - from.x(), end.y() - from.y());
        // a menos de 2 cm do trecho, como se ele fosse um muro sem espessura
        let near = Wall::new(from, to, 0)
            .is_ok_and(|leg| check_path(2, &[end, end], &[leg], &[], &[]).is_err());
        if near && u64::from(at).abs_diff(here / speed) <= 1 + 1500 / speed {
            return true;
        }
        walked += length_millis(to.x() - from.x(), to.y() - from.y());
        from = to;
    }
    false
}

type Runner = ((i32, i32), Vec<(i32, i32)>, i32, u32, u32, bool);

fn runner() -> impl Strategy<Value = Runner> {
    let at = || (0..500_i32, 0..500_i32);
    (
        at(),
        prop::collection::vec(at(), 1..5),
        0..900_i32,
        0..2_u32,
        0..3_u32,
        any::<bool>(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// Num amontoado com muros: o caminho começa onde a peça estava, o tempo não volta, e ele acaba onde ela terminou.
    /// Só o último trecho de quem foi tirada do lugar pode cruzar muro, e o de quem só recuou não.
    #[test]
    fn the_paths_in_a_crowd(
        crowd in prop::collection::vec(runner(), 1..12),
        walls in prop::collection::vec(((0..500_i32, 0..500_i32), (0..500_i32, 0..500_i32)), 0..4),
    ) {
        let walls: Vec<Wall> = walls.iter()
            .filter_map(|&(a, b)| Wall::new(p(a.0, a.1), p(b.0, b.1), 4).ok())
            .collect();
        let mut pieces: Vec<(u32, Body, Option<Order>)> = Vec::new();
        for (id, (at, route, speed, side, lift, goes)) in (1..).zip(&crowd) {
            let b = body(at.0, at.1, *side, *lift);
            let clear = check_path(25, &[b.pos, b.pos], &walls, &[], &[]).is_ok();
            let apart = pieces.iter().all(|(_, o, _)| far2((at.0, at.1, 0), (o.pos.x(), o.pos.y())) > 52 * 52);
            if clear && apart {
                pieces.push((id, b, goes.then(|| along(route, *speed))));
            }
        }
        let out = run(&pieces, &walls);
        for (id, b, order) in &pieces {
            let end = out.positions[id];
            let Some(got) = out.paths.get(id) else {
                // sem caminho: não saiu do lugar, ou não tinha ordem
                prop_assert!(end == b.pos || order.is_none());
                continue;
            };
            prop_assert!((2..=PATH_POINTS_MAX).contains(&got.len()));
            prop_assert_eq!(got.first().copied(), Some((b.pos, 0)));
            prop_assert!(got.is_sorted_by_key(|q| q.1) && got.iter().all(|q| q.1 <= TICK_END));
            let points: Vec<Point> = got.iter().map(|q| q.0).collect();
            prop_assert!(points.windows(2).all(|w| w[0] != w[1]));
            prop_assert_eq!(points.last().copied(), Some(end));
            let aside = put_aside(&out, *id, b.pos, order.as_ref());
            let walked = &points[..points.len() - usize::from(aside)];
            prop_assert!(check_path(0, walked, &walls, &[], &[]).is_ok(), "{:?}", points);
            // sem ninguém a tirar a peça do lugar, os instantes são os do passo dela, a menos do arredondamento ao
            // centímetro
            if let Some(Order::GoAlong { speed, .. }) = order
                && out.pushes.iter().all(|x| x.0 != *id)
            {
                let mut walked = 0_u64;
                for w in got.windows(2) {
                    walked += length_millis(w[1].0.x() - w[0].0.x(), w[1].0.y() - w[0].0.y());
                    let at = walked / u64::try_from(*speed).unwrap_or(1).max(1);
                    prop_assert!(u64::from(w[1].1).abs_diff(at) <= 1 + 1500 / u64::try_from(*speed).unwrap_or(1).max(1), "{:?} {}", got, at);
                }
            }
        }
    }

    /// O aperto: várias querem o mesmo canto, com um muro no meio. A ordem tem um trecho só, e o caminho também, mesmo
    /// o de quem perdeu o lugar para uma que depois saiu dele; e só o de quem foi tirada do lugar pode cruzar o muro.
    #[test]
    fn the_paths_in_a_huddle(
        crowd in prop::collection::vec(
            ((0..400_i32, 0..400_i32), (150..250_i32, 150..250_i32), 0..2_u32, 0..3_u32, any::<bool>()), 2..8),
        (a, b) in ((0..400_i32, 0..400_i32), (0..400_i32, 0..400_i32)),
    ) {
        let walls: Vec<Wall> = Wall::new(p(a.0, a.1), p(b.0, b.1), 0).into_iter().collect();
        let mut pieces: Vec<(u32, Body, Option<Order>)> = Vec::new();
        for (id, (at, to, side, lift, goes)) in (1..).zip(&crowd) {
            let one = body(at.0, at.1, *side, *lift);
            let clear = check_path(25, &[one.pos, one.pos], &walls, &[], &[]).is_ok();
            let apart = pieces.iter().all(|(_, o, _)| far2((at.0, at.1, 0), (o.pos.x(), o.pos.y())) > 52 * 52);
            if clear && apart {
                pieces.push((id, one, goes.then(|| along(&[*to], 900))));
            }
        }
        let out = run(&pieces, &walls);
        for (id, one, order) in &pieces {
            let Some(got) = out.paths.get(id) else { continue };
            prop_assert_eq!(got.len(), 2, "{:?}", got);
            prop_assert_eq!(got[1].0, out.positions[id]);
            let aside = put_aside(&out, *id, one.pos, order.as_ref());
            prop_assert!(aside || check_path(0, &[got[0].0, got[1].0], &walls, &[], &[]).is_ok(), "{:?}", got);
        }
    }
}
