//! CB5: o movimento no Tick simultâneo.
//!
//! Todas as peças que andam no mesmo Tick andam juntas, em subpassos (nenhum acima de 25 cm de caminho), e cada
//! decisão de um subpasso usa só o que valia no começo dele (posições, caminhos e quem já parou): nos subpassos,
//! o resultado não depende da ordem em que o motor percorre as peças. A exceção é o assentamento do fim, quando
//! peças de pé terminam uma sobre a outra (caso 3): entre inimigos decide a FAH e o número só desempata FAH
//! igual; entre aliados no mesmo lugar, fica a de menor número; com três ou mais, os pares se resolvem em ordem
//! de número, e a volta ao começo do Tick, se ainda sobrar alguém sobre alguém, também. Os quatro casos:
//!
//! 1. Caminhos que se cruzam, destinos diferentes: passam, se uma não quer interferir na outra (`Order::GoTo`).
//! 2. Uma vai de encontro à outra (`Order::Approach`): anda até a distância de combate (o alcance dela) e para;
//!    se as duas vão uma contra a outra, cada uma anda na proporção da própria velocidade.
//! 3. Mesmo destino: entre aliados, fica a de menor número (ou a que não andou) e a outra vai para o lado; entre
//!    inimigos, fica com o lugar quem tem a maior FAH, e a outra vai para o lugar livre mais perto, encostada;
//!    FAH igual, as duas recuam juntas até encostar.
//! 4. Uma segue a outra (`Order::Follow`): mira a posição do alvo no começo do Tick e para ao encostar.
//!
//! O destino de `Approach` e de `Follow` é a posição do alvo no começo do Tick; a distância de parada é medida
//! ao longo do caminho, contra onde o alvo está no mesmo instante. A busca do encontro mede em 1/16 de
//! centímetro (um raspão não escapa); a parada é conferida nas posições em centímetros (ninguém termina sobre o
//! alvo).

use std::collections::BTreeMap;

use crate::geometry::{Point, Shape, length_millis};
use crate::path::{Wall, check_path, segment_pieces};

/// O maior passo de um subpasso, em centímetros.
const MAX_SUBSTEP_CM: i32 = 25;

/// As frações de um subpasso na busca do ponto exato de parada.
const FINE: i64 = 1024;

/// A busca do contato mede em 1/16 de centímetro.
const SUB_CM: i128 = 16;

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
        lerp(self.start, self.goal, self.walked(spent), self.full)
    }

    /// Quanto anda (milésimos de centímetro) com o gasto `spent`.
    fn walked(&self, spent: u64) -> u64 {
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
        walked.min(self.full)
    }

    /// O passo gasto (milésimos de centímetro) até o instante `u` de `units`: proporcional ao tempo, para
    /// baixo, e preso entre o começo e o fim do Tick.
    fn spent_at(&self, u: i64, units: i64) -> u64 {
        if units <= 0 {
            return 0;
        }
        let u = u64::try_from(u.clamp(0, units)).unwrap_or(0);
        let units = u64::try_from(units).unwrap_or(1);
        let spent = u128::from(self.speed_millis) * u128::from(u) / u128::from(units);
        u64::try_from(spent).unwrap_or(u64::MAX)
    }

    /// A posição no instante `u` em 1/`SUB_CM` de centímetro, para a busca do contato: o arredondamento para o
    /// centímetro inteiro esconderia um encontro raspando.
    fn fine(&self, u: i64, units: i64) -> (i128, i128) {
        let walked = i128::from(self.walked(self.spent_at(u, units)));
        let full = i128::from(self.full);
        let at = |a: i32, b: i32| {
            let base = i128::from(a) * SUB_CM;
            if full == 0 {
                return base;
            }
            base + (i128::from(b) - i128::from(a)) * SUB_CM * walked / full
        };
        (
            at(self.start.x(), self.goal.x()),
            at(self.start.y(), self.goal.y()),
        )
    }

    /// A posição no instante `u` de `units` do Tick: o gasto é proporcional ao tempo.
    fn at(&self, u: i64, units: i64) -> Point {
        self.at_cost(self.spent_at(u, units))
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

/// Os instantes (em `u` de `units`) em `(from, to)` em que o trajeto muda de ritmo: as divisas do terreno
/// difícil, o teto e o destino. Entre dois deles a peça anda em reta com velocidade constante.
fn kinks(track: &Track, units: i64, from: i64, to: i64, out: &mut Vec<i64>) {
    if track.speed_millis == 0 {
        return;
    }
    let mut costs = Vec::with_capacity(track.pieces.len() + 1);
    let mut acc: u64 = 0;
    for &(len, doubled) in &track.pieces {
        acc = acc.saturating_add(if doubled { len.saturating_mul(2) } else { len });
        costs.push(acc);
    }
    costs.push(track.cap);
    for c in costs {
        let u = i128::from(c) * i128::from(units) / i128::from(track.speed_millis);
        // `u` e `u + 1`: o instante da divisa cai entre dois inteiros. Pendente de teste: tirar o `u + 1` mudou
        // um caso em 120 mil, em 1 cm, sem dar para dizer com segurança qual dos dois está certo.
        for v in [u, u + 1] {
            if let Ok(v) = i64::try_from(v)
                && from < v
                && v < to
            {
                out.push(v);
            }
        }
    }
}

/// O segmento de `r0` a `r1` passa a até `reach` da origem (a borda conta).
fn passes_within(r0: (i128, i128), r1: (i128, i128), reach: i128) -> bool {
    let rr = reach * reach;
    let (vx, vy) = (r1.0 - r0.0, r1.1 - r0.1);
    let vv = vx * vx + vy * vy;
    let a2 = r0.0 * r0.0 + r0.1 * r0.1;
    if vv == 0 {
        return a2 <= rr;
    }
    let t = -(r0.0 * vx + r0.1 * vy);
    if t <= 0 {
        a2 <= rr
    } else if t >= vv {
        r1.0 * r1.0 + r1.1 * r1.1 <= rr
    } else {
        // |r0|² - t²/vv <= reach², vezes vv
        a2 * vv - t * t <= rr * vv
    }
}

fn rel(p: Point, q: Point) -> (i128, i128) {
    (
        i128::from(p.x()) - i128::from(q.x()),
        i128::from(p.y()) - i128::from(q.y()),
    )
}

/// Uma peça andando no subpasso: o trajeto e o corpo.
struct Mover<'a> {
    body: &'a Body,
    track: &'a Track,
}

/// O primeiro instante em `[from, to]` em que `me` chega a `dist` (de borda a borda) do alvo, que está em
/// `target_at(u)`. Devolve o instante em que ela para: o do contato, se ali ela não invade o alvo; senão o de
/// antes. A busca olha o caminho inteiro do subpasso, pedaço a pedaço, e não só as pontas: quem cruza o alvo no
/// meio do subpasso para no encontro. A busca mede em 1/16 de centímetro; a parada é conferida nas posições em
/// centímetros.
fn first_contact(
    me: &Mover<'_>,
    target: &Body,
    target_at: &dyn Fn(i64) -> Point,
    target_fine: &dyn Fn(i64) -> (i128, i128),
    target_kinks: &[i64],
    dist: i32,
    (from, to, units): (i64, i64, i64),
) -> Option<i64> {
    let reach = i128::from(me.body.radius) + i128::from(target.radius) + i128::from(dist.max(0));
    let fine_reach = reach * SUB_CM;
    // o caminho relativo em 1/16 de cm, para achar o encontro; a parada confere as posições de verdade
    let rf = |u: i64| {
        let (m, t) = (me.track.fine(u, units), target_fine(u));
        (m.0 - t.0, m.1 - t.1)
    };
    let r = |u: i64| rel(me.track.at(u, units), target_at(u));
    // Pendente de teste: o segundo termo (já dentro do alcance em 1/16 de cm, mas não em cm, no começo do
    // subpasso) não apareceu em 120 mil cenários de busca; ele fica por coerência com a busca fina abaixo.
    if passes_within(r(from), r(from), reach) || passes_within(rf(from), rf(from), fine_reach) {
        return Some(from);
    }
    let mut cuts = vec![from, to];
    kinks(me.track, units, from, to, &mut cuts);
    cuts.extend(
        target_kinks
            .iter()
            .copied()
            .filter(|u| from < *u && *u < to),
    );
    cuts.sort_unstable();
    cuts.dedup();
    for w in cuts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ra = rf(a);
        if !passes_within(ra, rf(b), fine_reach) {
            continue;
        }
        let (mut lo, mut hi) = (a, b);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if passes_within(ra, rf(mid), fine_reach) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let clean = match (
            shape(me.body, me.track.at(hi, units)),
            shape(target, target_at(hi)),
        ) {
            (Some(x), Some(y)) => !x.overlaps(y),
            _ => false,
        };
        return Some(if clean && passes_within(r(hi), r(hi), reach) {
            hi
        } else {
            lo
        });
    }
    None
}

/// CB5 e CB8: resolve o movimento de um Tick simultâneo. Devolve a posição final de cada peça (as que não andam
/// ficam onde estão).
///
/// Cada peça anda em reta para o destino, todas ao mesmo tempo, em subpassos. O terreno difícil gasta o passo
/// em dobro. Muro barra sempre; peça de pé barra quando está parada (não andou, ou já parou neste Tick); peças
/// andando se cruzam (caso 1). Quem vai de encontro ou segue para ao chegar à distância do alvo, conferida ao
/// longo do caminho e contra onde o alvo está no mesmo instante; dentro de um subpasso, quem para primeiro para
/// antes, e as outras passam a ver essa peça parada. Ordens de peças que não existem são ignoradas.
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
    // o muro baixa o teto de cada trajeto de uma vez; as peças paradas barram subpasso a subpasso
    let tracks: BTreeMap<u32, Track> = moving
        .iter()
        .filter_map(|(id, order, goal)| {
            let body = bodies.get(id)?;
            let mut t = Track::new(body.pos, *goal, order.speed(), field);
            t.limit(body.radius, field, &[]);
            Some((*id, t))
        })
        .collect();
    let mut progress: BTreeMap<u32, i64> = moving.iter().map(|(id, _, _)| (*id, 0)).collect();
    // parada: quem não tem ordem, ou cujo trajeto não sai do lugar
    let mut stopped: BTreeMap<u32, bool> = bodies
        .iter()
        .map(|(id, b)| {
            let still = tracks.get(id).is_none_or(|t| t.at_cost(t.cap) == b.pos);
            (*id, still)
        })
        .collect();

    for k in 1..=substeps {
        let to = k * FINE;
        let snapshot = cur.clone();
        let stopped_before = stopped.clone();
        let is_stopped = |id: &u32| stopped_before.get(id).copied().unwrap_or(true);
        // as peças de pé paradas no começo do subpasso, que barram quem anda
        let still: Vec<(u32, Shape)> = bodies
            .iter()
            .filter(|(id, b)| b.standing && is_stopped(id))
            .filter_map(|(id, b)| Some((*id, shape(b, snapshot.get(id).copied()?)?)))
            .collect();
        // quem anda neste subpasso, e até onde, se ninguém mais parar antes
        let active: Vec<(u32, Order)> = moving
            .iter()
            .filter(|(id, _, _)| !is_stopped(id))
            .map(|(id, o, _)| (*id, *o))
            .collect();
        let mut fixed: BTreeMap<u32, (i64, bool)> = BTreeMap::new();
        // o limite pelas peças paradas não depende de ninguém mais: uma vez só
        let mut blocked: BTreeMap<u32, i64> = BTreeMap::new();
        for (id, _) in &active {
            let (Some(body), Some(track)) = (bodies.get(id), tracks.get(id)) else {
                continue;
            };
            let from = progress.get(id).copied().unwrap_or(0);
            if !body.standing {
                continue;
            }
            let start = track.at(from, units);
            let end = track.at(to, units);
            // só as paradas perto do trecho do subpasso (a caixa do trecho com os dois raios em volta)
            let near_box = |s: &Shape| {
                let (a, b) = s.axis();
                let pad = i64::from(body.radius) + i64::from(s.radius());
                let lo = |p: i32, q: i32| i64::from(p.min(q));
                let hi = |p: i32, q: i32| i64::from(p.max(q));
                lo(a.x(), b.x()) <= hi(start.x(), end.x()) + pad
                    && hi(a.x(), b.x()) >= lo(start.x(), end.x()) - pad
                    && lo(a.y(), b.y()) <= hi(start.y(), end.y()) + pad
                    && hi(a.y(), b.y()) >= lo(start.y(), end.y()) - pad
            };
            let others: Vec<Shape> = still
                .iter()
                .filter(|(o, s)| o != id && near_box(s))
                .map(|(_, s)| *s)
                .collect();
            let ok = |u: i64| {
                check_path(body.radius, &[start, track.at(u, units)], &[], &others, &[]).is_ok()
            };
            if !ok(to) {
                let (mut lo, mut hi) = (from, to);
                while hi - lo > 1 {
                    let mid = lo + (hi - lo) / 2;
                    if ok(mid) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                blocked.insert(*id, lo);
            }
        }
        // quem chega primeiro ao alvo para primeiro; as outras passam a ver essa parada
        loop {
            let mut candidates: Vec<(i64, u32)> = Vec::new();
            for (id, order) in &active {
                if fixed.contains_key(id) {
                    continue;
                }
                let (Some(body), Some(track)) = (bodies.get(id), tracks.get(id)) else {
                    continue;
                };
                let from = progress.get(id).copied().unwrap_or(0);
                let mut when = blocked.get(id).copied();
                if let Some((target, dist)) = stop_distance(*order, body)
                    && let (Some(tb), Some(tpos)) =
                        (bodies.get(&target), snapshot.get(&target).copied())
                {
                    let moving_target = tracks.get(&target).filter(|_| !is_stopped(&target));
                    let cap_u = fixed.get(&target).map(|f| f.0);
                    let capped = |u: i64| cap_u.map_or(u, |c| u.min(c));
                    let target_at = |u: i64| moving_target.map_or(tpos, |t| t.at(capped(u), units));
                    let still_fine = (i128::from(tpos.x()) * SUB_CM, i128::from(tpos.y()) * SUB_CM);
                    let target_fine =
                        |u: i64| moving_target.map_or(still_fine, |t| t.fine(capped(u), units));
                    let mut tk = Vec::new();
                    if let Some(t) = moving_target {
                        kinks(t, units, from, to, &mut tk);
                    }
                    if let Some(c) = cap_u {
                        // Pendente de teste: o alvo que para no meio do subpasso dobra o caminho relativo
                        // ali; nenhum caso em 120 mil cenários de busca dependeu deste corte.
                        tk.push(c);
                    }
                    let me = Mover { body, track };
                    if let Some(u) = first_contact(
                        &me,
                        tb,
                        &target_at,
                        &target_fine,
                        &tk,
                        dist,
                        (from, to, units),
                    ) {
                        when = Some(when.map_or(u, |w| w.min(u)));
                    }
                }
                if let Some(u) = when {
                    candidates.push((u, *id));
                }
            }
            let Some(&(first, _)) = candidates.iter().min() else {
                break;
            };
            for (u, id) in candidates {
                if u == first {
                    fixed.insert(id, (u, true));
                }
            }
        }
        for (id, _) in &active {
            let (reached, stops) = fixed.get(id).copied().unwrap_or((to, false));
            let Some(track) = tracks.get(id) else {
                continue;
            };
            progress.insert(*id, reached);
            cur.insert(*id, track.at(reached, units));
            // chegou ao fim do trajeto (destino ou teto): também fica parada
            let done = track.at(reached, units) == track.at_cost(track.cap);
            if stops || done {
                stopped.insert(*id, true);
            }
        }
    }
    settle(bodies, field, &mut cur);
    cur
}

/// Duas peças de pé terminam uma sobre a outra: aplica o caso 3 (mesmo destino). Os pares são vistos em ordem
/// de número, de novo e de novo, até nenhum par se invadir; com três ou mais no mesmo lugar, a ordem dos números
/// decide quem é resolvido antes. Quando uma volta não muda mais nada (ou depois de `4·n` voltas), quem ainda
/// invade alguém volta ao começo do Tick.
fn settle(bodies: &BTreeMap<u32, Body>, field: Field<'_>, cur: &mut BTreeMap<u32, Point>) {
    let ids: Vec<u32> = bodies.keys().copied().collect();
    let moved = |cur: &BTreeMap<u32, Point>, id: u32| {
        cur.get(&id).copied() != bodies.get(&id).map(|b| b.pos)
    };
    let overlapping = |cur: &BTreeMap<u32, Point>, a: u32, b: u32| {
        let (Some(ba), Some(bb)) = (bodies.get(&a), bodies.get(&b)) else {
            return false;
        };
        if !ba.standing || !bb.standing {
            return false; // quem está de pé pode terminar sobre o caído
        }
        match (
            cur.get(&a).and_then(|p| shape(ba, *p)),
            cur.get(&b).and_then(|p| shape(bb, *p)),
        ) {
            (Some(x), Some(y)) => x.overlaps(y),
            _ => false,
        }
    };
    let rounds = 4 * ids.len().max(1);
    for _ in 0..rounds {
        let before = cur.clone();
        for (i, &a) in ids.iter().enumerate() {
            for &b in ids.iter().skip(i + 1) {
                if !moved(cur, a) && !moved(cur, b) {
                    continue;
                }
                if !overlapping(cur, a, b) {
                    continue;
                }
                let (Some(ba), Some(bb)) = (bodies.get(&a), bodies.get(&b)) else {
                    continue;
                };
                // quem fica com o lugar: entre aliados, quem não andou ou o de menor número; entre inimigos, a
                // maior FAH
                let winner = if ba.side == bb.side {
                    if moved(cur, a) && !moved(cur, b) {
                        b
                    } else {
                        a
                    }
                } else if ba.overhead_lift > bb.overhead_lift {
                    a
                } else if bb.overhead_lift > ba.overhead_lift {
                    b
                } else {
                    // FAH igual: nenhuma fica com o lugar; as duas recuam juntas pelo próprio caminho
                    back_off_pair(bodies, a, b, cur);
                    continue;
                };
                let loser = if winner == a { b } else { a };
                if moved(cur, loser) || !moved(cur, winner) {
                    displace(bodies, winner, loser, field, cur);
                } else {
                    // quem perdeu estava parado: quem chegou não fica, volta pelo próprio caminho
                    back_off_pair(bodies, a, b, cur);
                }
            }
        }
        if *cur == before {
            break; // nenhuma volta mexe mais em ninguém
        }
    }
    // o que sobrou: quem ainda invade alguém volta ao começo, até ninguém invadir
    loop {
        let mut back = None;
        'pairs: for (i, &a) in ids.iter().enumerate() {
            for &b in ids.iter().skip(i + 1) {
                if overlapping(cur, a, b) {
                    back = [a, b].into_iter().find(|id| moved(cur, *id));
                    if back.is_some() {
                        break 'pairs;
                    }
                }
            }
        }
        let Some(id) = back else {
            return;
        };
        if let Some(b) = bodies.get(&id) {
            cur.insert(id, b.pos);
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
