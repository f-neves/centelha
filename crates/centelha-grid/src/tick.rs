//! CB5: o movimento no Tick simultâneo.
//!
//! Todas as peças que andam no mesmo Tick andam juntas, em subpassos (nenhum acima de 25 cm de caminho), e cada
//! decisão de um subpasso usa só o que valia no começo dele (posições, caminhos e quem já parou): o resultado não
//! depende da ordem em que o motor percorre as peças. Os quatro casos:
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
use crate::path::{Wall, check_path, segment_pieces};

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
    /// A FAH (levantar acima da cabeça), que decide o lugar disputado entre inimigos: a maior fica com ele.
    pub overhead_lift: u32,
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

/// O chão do Tick (CB8): os muros e o terreno difícil.
#[derive(Debug, Clone, Copy, Default)]
pub struct Field<'a> {
    /// Os muros: ninguém atravessa nem termina dentro de um.
    pub walls: &'a [Wall],
    /// As regiões de terreno difícil (polígonos), onde o passo custa o dobro.
    pub difficult: &'a [Vec<Point>],
}

/// O trajeto de uma peça no Tick: a reta do começo ao destino, os pedaços com o custo de cada um, e o teto do
/// gasto (o passo, ou menos se um muro ou uma peça parada estiver no caminho), tudo em milésimos de centímetro.
#[derive(Debug, Clone)]
struct Track {
    start: Point,
    goal: Point,
    full: u64,
    pieces: Vec<(u64, bool)>,
    cap: u64,
    speed_millis: u64,
}

impl Track {
    fn new(start: Point, goal: Point, speed: i32, field: Field<'_>) -> Self {
        let full = length_millis(goal.x() - start.x(), goal.y() - start.y());
        let pieces = segment_pieces(start, goal, field.difficult).unwrap_or_default();
        let speed_millis = u64::try_from(speed).unwrap_or(0) * 1000;
        Self {
            start,
            goal,
            full,
            pieces,
            cap: speed_millis,
            speed_millis,
        }
    }

    /// A posição depois de gastar `spent` (milésimos de centímetro de passo), sem passar do destino nem do teto.
    fn at_cost(&self, spent: u64) -> Point {
        let mut left = spent.min(self.cap);
        let mut walked: u64 = 0;
        for &(len, doubled) in &self.pieces {
            let cost = if doubled { len.saturating_mul(2) } else { len };
            if left >= cost {
                left -= cost;
                walked = walked.saturating_add(len);
            } else {
                walked = walked.saturating_add(if doubled { left / 2 } else { left });
                break;
            }
        }
        lerp(self.start, self.goal, walked.min(self.full), self.full)
    }

    /// A posição no instante `u` de `units` do Tick: o gasto é proporcional ao tempo.
    fn at(&self, u: i64, units: i64) -> Point {
        if units <= 0 {
            return self.start;
        }
        let u = u64::try_from(u.clamp(0, units)).unwrap_or(0);
        let units = u64::try_from(units).unwrap_or(1);
        let spent = u128::from(self.speed_millis) * u128::from(u) / u128::from(units);
        self.at_cost(u64::try_from(spent).unwrap_or(u64::MAX))
    }

    /// Baixa o teto até o último gasto em que a peça, arrastada do começo, não invade muro nem peça parada.
    fn limit(&mut self, radius: i32, field: Field<'_>, still: &[Shape]) {
        let ok = |spent: u64| {
            check_path(
                radius,
                &[self.start, self.at_cost(spent)],
                field.walls,
                still,
                &[],
            )
            .is_ok()
        };
        if ok(self.cap) {
            return;
        }
        let (mut lo, mut hi) = (0, self.cap);
        if !ok(0) {
            self.cap = 0; // já começou sobre o que barra: fica onde está
            return;
        }
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if ok(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        self.cap = lo;
    }
}

/// O ponto a `walked / full` do caminho de `a` a `b`, arredondado para o lado de `a`.
fn lerp(a: Point, b: Point, walked: u64, full: u64) -> Point {
    if full == 0 {
        return a;
    }
    let (w, f) = (i128::from(walked), i128::from(full));
    let step = |d: i32| i32::try_from(i128::from(d) * w / f).unwrap_or(0);
    Point::new(a.x() + step(b.x() - a.x()), a.y() + step(b.y() - a.y())).unwrap_or(a)
}

fn shape(b: &Body, pos: Point) -> Option<Shape> {
    Shape::circle(pos, b.radius).ok()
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

/// CB5 e CB8: resolve o movimento de um Tick simultâneo. Devolve a posição final de cada peça (as que não andam
/// ficam onde estão). Cada peça anda em reta para o destino; o terreno difícil gasta o passo em dobro; muro e
/// peça de pé que não anda barram (encostar pode). Ordens de peças que não existem são ignoradas.
pub fn resolve_tick(
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    field: Field<'_>,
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
    let substeps = ((i64::from(max_speed) + i64::from(MAX_SUBSTEP_CM) - 1)
        / i64::from(MAX_SUBSTEP_CM))
    .clamp(1, MAX_SUBSTEPS);
    let units = substeps * FINE;
    // as peças de pé que não andam barram o caminho das outras, como os muros
    let tracks: BTreeMap<u32, Track> = moving
        .iter()
        .filter_map(|(id, order, goal)| {
            let body = bodies.get(id)?;
            let still: Vec<Shape> = bodies
                .iter()
                .filter(|(o, b)| *o != id && b.standing && body.standing && !orders.contains_key(o))
                .filter_map(|(_, b)| shape(b, b.pos))
                .collect();
            let mut t = Track::new(body.pos, *goal, order.speed(), field);
            t.limit(body.radius, field, &still);
            Some((*id, t))
        })
        .collect();
    let mut progress: BTreeMap<u32, i64> = moving.iter().map(|(id, _, _)| (*id, 0)).collect();
    let mut stopped: BTreeMap<u32, bool> = BTreeMap::new();

    for k in 1..=substeps {
        let snapshot = cur.clone();
        let stopped_before = stopped.clone();
        for (id, order, _) in &moving {
            let (Some(body), Some(track)) = (bodies.get(id), tracks.get(id)) else {
                continue;
            };
            if stopped.get(id).copied().unwrap_or(false) {
                continue;
            }
            let from = progress.get(id).copied().unwrap_or(0);
            let to = k * FINE;
            let mut reached = to;
            if let Some((target, dist)) = stop_distance(*order, body)
                && let (Some(tb), Some(tpos)) =
                    (bodies.get(&target), snapshot.get(&target).copied())
            {
                // onde o alvo está no mesmo instante u: parado, ele fica; andando, segue o caminho dele
                // (as duas que vão uma contra a outra param no mesmo instante, cada uma na sua velocidade)
                let target_track = tracks
                    .get(&target)
                    .filter(|_| !stopped_before.get(&target).copied().unwrap_or(false));
                let target_at = |u: i64| target_track.map_or(tpos, |t| t.at(u, units));
                let near = |u: i64| {
                    let (Some(me), Some(ts)) =
                        (shape(body, track.at(u, units)), shape(tb, target_at(u)))
                    else {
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
            cur.insert(*id, track.at(reached, units));
        }
    }
    settle(bodies, &moving, field, &mut cur);
    cur
}

/// Duas peças de pé terminam uma sobre a outra: aplica o caso 3 (mesmo destino).
fn settle(
    bodies: &BTreeMap<u32, Body>,
    moving: &[(u32, Order, Point)],
    field: Field<'_>,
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
            } else if ba.overhead_lift > bb.overhead_lift {
                a
            } else if bb.overhead_lift > ba.overhead_lift {
                b
            } else {
                // FAH igual: nenhuma fica com o lugar; as duas recuam juntas pelo próprio caminho até encostar
                back_off_pair(bodies, a, b, cur);
                continue;
            };
            let loser = if winner == a { b } else { a };
            displace(bodies, winner, loser, field, cur);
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
    let fine = FINE.unsigned_abs();
    let at = |u: i64| {
        let u = u.unsigned_abs();
        (lerp(ba.pos, ea, u, fine), lerp(bb.pos, eb, u, fine))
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
fn displace(
    bodies: &BTreeMap<u32, Body>,
    winner: u32,
    loser: u32,
    field: Field<'_>,
    cur: &mut BTreeMap<u32, Point>,
) {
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
        }) && check_path(l.radius, &[spot, spot], field.walls, &[], &[]).is_ok();
        if free {
            cur.insert(loser, spot);
            return;
        }
    }
    // sem lugar livre em volta: fica onde estava no começo do Tick
    cur.insert(loser, l.pos);
}
