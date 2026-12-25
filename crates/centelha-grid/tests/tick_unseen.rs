//! O Tick diz quem mudou o lugar de quem: com e sem algumas peças (as que o grupo não vê), o lugar e o salto das outras
//! só mudam se o resultado nomeia uma delas. É o que dá ao Mestre o `esbarrou` do encontro (ADR 0018, item 11).

use std::collections::BTreeMap;

use proptest::prelude::*;

use centelha_grid::ground::{Ground, GroundLevel, Slope, Support};
use centelha_grid::path::{Wall, check_path};
use centelha_grid::tick::{Body, Field, Order, TickOutcome, resolve_tick_full};
use centelha_grid::{Point, Shape};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// Uma peça sorteada: onde, o raio (de três), o lado, a FAH, e a ordem (o tipo, dois pontos, o alvo, o passo e o salto).
type Drawn = (
    (i32, i32),
    usize,
    u32,
    u32,
    (u8, (i32, i32), (i32, i32), u32, i32, bool),
);

/// O número da primeira peça que o grupo não vê, quando elas vêm depois das dele (de 100 em diante).
const UNSEEN: u32 = 200;

/// O lado da sala, pequena para as peças se amontoarem.
const ROOM: i32 = 500;

fn drawn(count: std::ops::Range<usize>) -> impl Strategy<Value = Vec<Drawn>> {
    let spot = || (40..ROOM - 40, 40..ROOM - 40);
    let order = (
        0..8_u8,
        spot(),
        spot(),
        0..64_u32,
        0..900_i32,
        any::<bool>(),
    );
    prop::collection::vec((spot(), 0..3_usize, 0..2_u32, 0..2_u32, order), count)
}

/// Põe as sorteadas a partir do número `first`, sem começar a menos de 1 cm de encostar noutra, nem num muro. O alvo é
/// sempre uma do grupo.
fn put(
    (bodies, orders): (&mut BTreeMap<u32, Body>, &mut BTreeMap<u32, Order>),
    walls: &[Wall],
    first: u32,
    targets: u32,
    list: &[Drawn],
) {
    let shape =
        |b: &Body, more: i32| Shape::circle(b.pos, b.radius + more).unwrap_or_else(|_| bad("raio"));
    for (id, &((x, y), r, side, lift, (kind, d1, d2, target, speed, jump))) in (first..).zip(list) {
        let b = Body {
            pos: p(x, y),
            radius: [5, 25, 40][r],
            side,
            standing: true,
            overhead_lift: lift * 10,
            reach: 50,
            height: 170,
            support: Support::Biped,
            swarm: None,
        };
        if bodies.values().any(|o| shape(o, 0).overlaps(shape(&b, 1)))
            || check_path(b.radius, &[b.pos, b.pos], walls, &[], &[]).is_err()
        {
            continue;
        }
        bodies.insert(id, b);
        let (dest, turn) = (p(d1.0, d1.1), p(d2.0, d2.1));
        let target = 100 + target % targets;
        let order = match kind {
            0 => continue,
            1..=4 => Order::GoTo { dest, speed, jump },
            5 => Order::GoAlong {
                path: vec![turn, dest],
                speed,
                jump,
            },
            _ if target == id => continue,
            6 => Order::Approach {
                target,
                speed,
                jump,
            },
            _ => Order::Follow { target, speed },
        };
        orders.insert(id, order);
    }
}

/// As peças do grupo em que o resultado nomeia só peças que ele não vê.
fn told(out: &TickOutcome, unseen: impl Fn(u32) -> bool) -> Vec<u32> {
    let hits = out
        .hits
        .iter()
        .filter(|(_, q)| unseen(**q))
        .map(|(&id, _)| id);
    let pushes = out
        .pushes
        .iter()
        .filter(|(_, by)| by.iter().all(|&q| unseen(q)))
        .map(|(id, _)| *id);
    hits.chain(pushes).filter(|&id| !unseen(id)).collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1024))]

    /// Uma sala apertada, com um muro, uma plataforma de 3 m e peças de três tamanhos, com e sem as que o grupo não vê,
    /// que também andam: se uma peça do grupo termina noutro lugar, ou salta só num dos dois, o resultado com elas diz que
    /// ao menos uma do grupo foi barrada ou mudou de lugar por causa delas.
    #[test]
    fn a_change_by_the_unseen_is_always_told(
        group in drawn(1..7),
        unseen in drawn(1..5),
        before in any::<bool>(),
        (wx, wy, vx, vy) in (40..460_i32, 40..460_i32, -200..200_i32, -200..200_i32),
        level in prop::option::of(100..400_i32),
    ) {
        let walls = [Wall::new(p(wx, wy), p(wx + vx, wy + vy), 10).unwrap_or_else(|_| bad("muro"))];
        let ground = level.map(|x| {
            let deck = vec![p(-1000, -1000), p(x, -1000), p(x, 2000), p(-1000, 2000)];
            Ground::new(vec![GroundLevel::new(deck, Slope::Flat(300))])
        });
        let field = Field { walls: &walls, difficult: &[], ground: ground.as_ref() };
        let (mut bodies, mut orders) = (BTreeMap::new(), BTreeMap::new());
        let targets = u32::try_from(group.len()).unwrap_or(1);
        put((&mut bodies, &mut orders), &walls, 100, targets, &group);
        orders.retain(|_, o| match o {
            Order::Approach { target, .. } | Order::Follow { target, .. } => bodies.contains_key(target),
            _ => true,
        });
        let alone = resolve_tick_full(&bodies, &orders, field);
        let mut all = bodies.clone();
        put((&mut all, &mut orders), &walls, if before { 1 } else { UNSEEN }, targets, &unseen);
        orders.retain(|_, o| match o {
            Order::Approach { target, .. } | Order::Follow { target, .. } => bodies.contains_key(target),
            _ => true,
        });
        let out = resolve_tick_full(&all, &orders, field);
        let changed = bodies.keys().any(|id| {
            alone.positions.get(id) != out.positions.get(id)
                || alone.drops.contains_key(id) != out.drops.contains_key(id)
        });
        let told = told(&out, |id| !bodies.contains_key(&id));
        prop_assert!(!changed || !told.is_empty(), "{:?}\n{:?}", alone, out);
    }
}
