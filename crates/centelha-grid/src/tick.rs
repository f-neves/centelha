//! CB5: o movimento no Tick simultâneo.
//!
//! Todas as peças que andam no mesmo Tick andam juntas, em subpassos (nenhum acima de 25 cm de caminho), e cada
//! decisão de um subpasso usa só o que valia no começo dele (posições, caminhos e quem já parou): o resultado não
//! depende da ordem em que o motor
//! percorre as peças. Os quatro casos:
//!
//! 1. Caminhos que se cruzam, destinos diferentes: passam, se uma não quer interferir na outra (`Order::GoTo`).
//! 2. Uma vai de encontro à outra (`Order::Approach`): anda até a distância de combate (o alcance dela) e para;
//!    se as duas vão uma contra a outra, cada uma anda na proporção da própria velocidade.
//! 3. Mesmo destino: aliados ficam lado a lado; entre inimigos, fica com o lugar quem tem o maior FAH, e o outro
//!    vai para o lugar livre mais perto, encostado; FAH igual, as duas param encostadas.
//! 4. Uma segue a outra (`Order::Follow`): mira a posição do alvo no começo do Tick e para ao encostar.
//!
//! O alvo de `Approach` e de `Follow` é a posição dele no começo do Tick, e a distância de
//! parada é medida contra a posição do alvo no começo de cada subpasso.

use std::collections::BTreeMap;

use crate::geometry::{Point, Shape, length_millis};

/// O maior passo de um subpasso, em centímetros.
const MAX_SUBSTEP_CM: i32 = 25;

/// As frações de um subpasso na busca do ponto exato de parada.
const FINE: i64 = 1024;

/// O teto de subpassos (uma Corrida de 1 km cabe).
const MAX_SUBSTEPS: i64 = 4096;

/// Uma peça no começo do Tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Body {
    /// O centro, em centímetros.
    pub pos: Point,
    /// O raio da base.
    pub radius: i32,
    /// O lado (peças do mesmo lado são aliadas).
    pub side: u32,
    /// De pé (quem está caído não barra nem é barrado).
    pub standing: bool,
    /// O FAH (o peso máximo que ergue), que decide o empurrão entre inimigos.
    pub fah: u32,
    /// O alcance do ataque declarado, em centímetros, de borda a borda (a distância de combate).
    pub reach: i32,
}

/// O que a peça declarou para o chão neste Tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// Ir a um ponto, sem interferir em ninguém.
    GoTo {
        /// O destino.
        dest: Point,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
    },
    /// Ir de encontro a uma peça para atacar ou segurar: para na distância de combate.
    Approach {
        /// A peça alvo.
        target: u32,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
    },
    /// Seguir uma peça: mira onde ela estava no começo do Tick e para ao encostar.
    Follow {
        /// A peça seguida.
        target: u32,
        /// Quanto anda neste Tick, em centímetros.
        speed: i32,
    },
}

impl Order {
    fn speed(self) -> i32 {
        match self {
            Self::GoTo { speed, .. }
            | Self::Approach { speed, .. }
            | Self::Follow { speed, .. } => speed.max(0),
        }
    }
}

fn shape(b: &Body, pos: Point) -> Option<Shape> {
    Shape::circle(pos, b.radius).ok()
}

/// A posição depois de andar `speed · u / units` centímetros de `start` para `goal`, sem passar do destino.
fn along(start: Point, goal: Point, speed: i32, u: i64, units: i64) -> Point {
    let (dx, dy) = (goal.x() - start.x(), goal.y() - start.y());
    let len = i128::from(length_millis(dx, dy));
    if len == 0 || units == 0 {
        return start;
    }
    let walked = (i128::from(speed) * 1000 * i128::from(u) / i128::from(units)).min(len);
    let step = |d: i32| i32::try_from(i128::from(d) * walked / len).unwrap_or(0);
    Point::new(start.x() + step(dx), start.y() + step(dy)).unwrap_or(start)
}

/// O destino da ordem, pelas posições do começo do Tick.
fn goal_of(order: Order, start: &BTreeMap<u32, Body>, own: Point) -> Point {
    match order {
        Order::GoTo { dest, .. } => dest,
        Order::Approach { target, .. } | Order::Follow { target, .. } => {
            start.get(&target).map_or(own, |t| t.pos)
        }
    }
}

/// A distância de parada contra o alvo: o alcance em `Approach`, encostar em `Follow`.
fn stop_distance(order: Order, body: &Body) -> Option<(u32, i32)> {
    match order {
        Order::GoTo { .. } => None,
        Order::Approach { target, .. } => Some((target, body.reach.max(0))),
        Order::Follow { target, .. } => Some((target, 0)),
    }
}

/// CB5: resolve o movimento de um Tick simultâneo. Devolve a posição final de cada peça (as que não andam
/// ficam onde estão). Ordens de peças que não existem são ignoradas.
pub fn resolve_tick(
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
) -> BTreeMap<u32, Point> {
    let mut cur: BTreeMap<u32, Point> = bodies.iter().map(|(id, b)| (*id, b.pos)).collect();
    let moving: Vec<(u32, Order, Point)> = orders
        .iter()
        .filter_map(|(id, o)| {
            bodies
                .get(id)
                .map(|b| (*id, *o, goal_of(*o, bodies, b.pos)))
        })
        .collect();
    let max_speed = moving.iter().map(|(_, o, _)| o.speed()).max().unwrap_or(0);
    let substeps = (i64::from(max_speed) + i64::from(MAX_SUBSTEP_CM) - 1)
        / i64::from(MAX_SUBSTEP_CM).clamp(1, MAX_SUBSTEPS);
    let units = substeps * FINE;
    let mut progress: BTreeMap<u32, i64> = moving.iter().map(|(id, _, _)| (*id, 0)).collect();
    let mut stopped: BTreeMap<u32, bool> = BTreeMap::new();

    for k in 1..=substeps {
        let snapshot = cur.clone();
        let stopped_before = stopped.clone();
        for (id, order, goal) in &moving {
            let (Some(body), Some(start)) = (bodies.get(id), bodies.get(id).map(|b| b.pos)) else {
                continue;
            };
            if stopped.get(id).copied().unwrap_or(false) {
                continue;
            }
            let speed = order.speed();
            let from = progress.get(id).copied().unwrap_or(0);
            let to = k * FINE;
            let mut reached = to;
            if let Some((target, dist)) = stop_distance(*order, body)
                && let (Some(tb), Some(tpos)) =
                    (bodies.get(&target), snapshot.get(&target).copied())
            {
                // onde o alvo está no mesmo instante u: parado, ele fica; andando, segue o caminho dele
                // (as duas que vão uma contra a outra param no mesmo instante, cada uma na sua velocidade)
                let target_move = moving
                    .iter()
                    .find(|(m, _, _)| *m == target)
                    .filter(|_| !stopped_before.get(&target).copied().unwrap_or(false));
                let target_at = |u: i64| match target_move {
                    Some((_, o, g)) => along(tb.pos, *g, o.speed(), u, units),
                    None => tpos,
                };
                let near = |u: i64| {
                    let (Some(me), Some(ts)) = (
                        shape(body, along(start, *goal, speed, u, units)),
                        shape(tb, target_at(u)),
                    ) else {
                        return false;
                    };
                    me.within(ts, dist).unwrap_or(false)
                };
                if near(from) {
                    stopped.insert(*id, true);
                    continue;
                }
                if near(to) {
                    // o último ponto fora da distância de parada, em 1/1024 do subpasso
                    let (mut lo, mut hi) = (from, to);
                    while hi - lo > 1 {
                        let mid = lo + (hi - lo) / 2;
                        if near(mid) { hi = mid } else { lo = mid }
                    }
                    reached = hi;
                    stopped.insert(*id, true);
                }
            }
            progress.insert(*id, reached);
            cur.insert(*id, along(start, *goal, speed, reached, units));
        }
    }
    settle(bodies, &moving, &mut cur);
    cur
}

/// Duas peças de pé terminam uma sobre a outra: aplica o caso 3 (mesmo destino).
fn settle(
    bodies: &BTreeMap<u32, Body>,
    moving: &[(u32, Order, Point)],
    cur: &mut BTreeMap<u32, Point>,
) {
    let moved = |id: u32| moving.iter().any(|(m, _, _)| *m == id);
    let ids: Vec<u32> = bodies.keys().copied().collect();
    // cada par uma vez, em ordem de id; uma peça deslocada não volta a ser conferida contra as anteriores
    for (i, &a) in ids.iter().enumerate() {
        for &b in ids.iter().skip(i + 1) {
            if !moved(a) && !moved(b) {
                continue;
            }
            let (Some(ba), Some(bb)) = (bodies.get(&a), bodies.get(&b)) else {
                continue;
            };
            if !ba.standing || !bb.standing {
                continue; // quem está de pé pode terminar sobre o caído
            }
            let (Some(pa), Some(pb)) = (cur.get(&a).copied(), cur.get(&b).copied()) else {
                continue;
            };
            let (Some(sa), Some(sb)) = (shape(ba, pa), shape(bb, pb)) else {
                continue;
            };
            if !sa.overlaps(sb) {
                continue;
            }
            // quem fica com o lugar: entre aliados, quem não andou ou o de menor id; entre inimigos, o maior FAH
            let winner = if ba.side == bb.side {
                if moved(a) && !moved(b) { b } else { a }
            } else if ba.fah > bb.fah {
                a
            } else if bb.fah > ba.fah {
                b
            } else {
                // FAH igual: nenhuma fica com o lugar; as duas recuam juntas pelo próprio caminho até encostar
                back_off_pair(bodies, a, b, cur);
                continue;
            };
            let loser = if winner == a { b } else { a };
            displace(bodies, winner, loser, cur);
        }
    }
}

/// Recua `a` e `b` juntas, cada uma pela reta de onde veio e na mesma fração do caminho, até a última fração
/// em que não se invadem. A mesma conta para as duas, sem depender de qual vem primeiro.
fn back_off_pair(bodies: &BTreeMap<u32, Body>, a: u32, b: u32, cur: &mut BTreeMap<u32, Point>) {
    let (Some(ba), Some(bb)) = (bodies.get(&a), bodies.get(&b)) else {
        return;
    };
    let (Some(ea), Some(eb)) = (cur.get(&a).copied(), cur.get(&b).copied()) else {
        return;
    };
    let speed = |s: Point, e: Point| {
        i32::try_from(length_millis(e.x() - s.x(), e.y() - s.y()).div_ceil(1000))
            .unwrap_or(i32::MAX)
    };
    let (sa, sb) = (speed(ba.pos, ea), speed(bb.pos, eb));
    let at = |u: i64| {
        (
            along(ba.pos, ea, sa, u, FINE),
            along(bb.pos, eb, sb, u, FINE),
        )
    };
    let clear = |u: i64| {
        let (pa, pb) = at(u);
        matches!((shape(ba, pa), shape(bb, pb)), (Some(x), Some(y)) if !x.overlaps(y))
    };
    if !clear(0) {
        return; // já começaram uma sobre a outra: não há para onde recuar pela reta
    }
    let (mut lo, mut hi) = (0, FINE);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if clear(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let (pa, pb) = at(lo);
    cur.insert(a, pa);
    cur.insert(b, pb);
}

/// Põe `loser` no lugar livre mais perto, encostado em `winner`, começando pelo lado de onde ele veio.
fn displace(bodies: &BTreeMap<u32, Body>, winner: u32, loser: u32, cur: &mut BTreeMap<u32, Point>) {
    let (Some(w), Some(l)) = (bodies.get(&winner), bodies.get(&loser)) else {
        return;
    };
    let Some(wp) = cur.get(&winner).copied() else {
        return;
    };
    let gap = i64::from(w.radius) + i64::from(l.radius) + 1;
    // as 16 direções, por vetores inteiros, a partir da que aponta para o começo do perdedor
    const DIRS: [(i64, i64); 16] = [
        (1000, 0),
        (924, 383),
        (707, 707),
        (383, 924),
        (0, 1000),
        (-383, 924),
        (-707, 707),
        (-924, 383),
        (-1000, 0),
        (-924, -383),
        (-707, -707),
        (-383, -924),
        (0, -1000),
        (383, -924),
        (707, -707),
        (924, -383),
    ];
    let back = (
        i64::from(l.pos.x()) - i64::from(wp.x()),
        i64::from(l.pos.y()) - i64::from(wp.y()),
    );
    let first = DIRS
        .iter()
        .enumerate()
        .max_by_key(|(i, d)| (d.0 * back.0 + d.1 * back.1, std::cmp::Reverse(*i)))
        .map_or(0, |(i, _)| i);
    // ordem de procura: a primeira, depois alternando um passo para cada lado
    let order = (0..16).map(|n: usize| {
        let step = n.div_ceil(2);
        if n % 2 == 1 {
            (first + step) % 16
        } else {
            (first + 16 - step) % 16
        }
    });
    for i in order {
        let (dx, dy) = DIRS[i];
        // gap / 1000 · (dx, dy), arredondado para longe do vencedor
        let off = |d: i64| {
            let v = gap * d;
            if v >= 0 {
                (v + 999) / 1000
            } else {
                (v - 999) / 1000
            }
        };
        let (Ok(x), Ok(y)) = (
            i32::try_from(i64::from(wp.x()) + off(dx)),
            i32::try_from(i64::from(wp.y()) + off(dy)),
        ) else {
            continue;
        };
        let Ok(spot) = Point::new(x, y) else { continue };
        let Some(ls) = shape(l, spot) else { continue };
        let free = bodies.iter().all(|(id, b)| {
            *id == loser
                || !b.standing
                || cur
                    .get(id)
                    .and_then(|p| shape(b, *p))
                    .is_none_or(|s| !s.overlaps(ls))
        });
        if free {
            cur.insert(loser, spot);
            return;
        }
    }
    // sem lugar livre em volta: fica onde estava no começo do Tick
    cur.insert(loser, l.pos);
}
