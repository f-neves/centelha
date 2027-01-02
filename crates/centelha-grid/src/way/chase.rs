//! A busca de quem persegue, no fechamento do Tick (ADR 0025): do alvo para fora, para uma busca servir a várias peças.
//!
//! Ela sai dos lugares perto do alvo em que a peça para, e cada célula guarda a seguinte no caminho até ele. As peças do outro lado
//! contam onde estão no começo do Tick: a busca as contorna, e só passa por cima de uma se não há outro jeito, porque ela pode sair
//! dali. O lugar com aliada em cima também é o último que se escolhe.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::rc::Rc;

use super::{Clear, End, OPEN, SHUT, TIGHT, Tiles, Walk, length, walls_near};
use crate::geometry::{Point, Shape, dist2};
use crate::ground::{Ground, Steps};
use crate::known::KnownFloor;
use crate::low::{LOW_CM, over_walls};
use crate::path::check_path;
use crate::tick::Field;

/// O que passar por cima de uma peça do outro lado, ou parar em cima de uma aliada, pesa na busca: 1 km de caminho.
const CROWD: u32 = 100_000;
/// O que pesa parar num lugar em que a aliada ao lado pode barrar a chegada.
const CLOSE: u32 = 200;
/// A folga, em cm, que o caminho esticado guarda dos muros, onde cabe.
const SLACK_CM: i32 = 2;
/// O máximo de trechos no caminho de um Tick: com mais, o evento não o desenharia.
const LEGS: usize = 11;

/// A altura da célula que não se viu.
pub(super) const BLANK: i32 = i32::MIN;

/// O chão de verdade e por onde ele foi visto: a peça que só sabe o que o grupo viu não desvia do resto.
pub(crate) type Sure<'a> = (&'a Ground, &'a KnownFloor);

/// Uma peça que persegue, num tabuleiro como ela o conhece.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Chaser<'a> {
    pub(crate) walk: Walk<'a>,
    pub(crate) sure: Option<Sure<'a>>,
    /// As aliadas que ela conhece, onde estão: não barram, e ninguém para em cima delas.
    pub(crate) allies: &'a [Shape],
}

/// Onde a perseguição acaba: o alvo, a distância em que os corpos se encostam, de centro a centro, e a em que a peça para.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Goal {
    pub(crate) at: Point,
    pub(crate) touch: i32,
    pub(crate) far: i32,
}

/// O que cada célula é para um corpo, e quantas peças a ocupam.
#[derive(Debug)]
pub(crate) struct Layer {
    clear: Rc<Clear>,
    marks: Vec<u8>,
    busy: Vec<u8>,
    radius: i32,
}

impl Layer {
    pub(crate) fn new(walk: &Walk<'_>) -> Self {
        let clear = walk.tiles.clear(walk.field.walls, walk.body);
        let marks = clear.marks(walk.body.radius);
        Self {
            busy: vec![0; marks.len()],
            radius: walk.body.radius,
            marks,
            clear,
        }
    }

    /// Põe a peça na conta, ou a tira.
    pub(crate) fn stamp(&mut self, token: &Shape, on: bool) {
        let (c, _) = token.axis();
        let apart = self.radius + token.radius();
        let busy = &mut self.busy;
        let count = |k: usize| {
            busy[k] = if on {
                busy[k].saturating_add(1)
            } else {
                busy[k].saturating_sub(1)
            };
        };
        self.clear
            .covered(&self.marks, (c.x(), c.y()), apart, count);
    }
}

/// O rascunho das buscas de um tabuleiro, que passa de uma para a outra.
#[derive(Debug, Default)]
pub(crate) struct Draft {
    cost: Vec<u32>,
    next: Vec<u32>,
    touched: Vec<u32>,
    /// Por degrau que o corpo vence, o que já se conferiu de cada célula a cada vizinha: 0 nada, 1 passa, 2 barra.
    steps: BTreeMap<(i32, i32), Vec<[u8; 8]>>,
}

impl Draft {
    fn reset(&mut self, cells: usize) {
        if self.cost.len() == cells {
            for k in self.touched.drain(..) {
                self.cost[k as usize] = u32::MAX;
            }
        } else {
            self.touched.clear();
            self.cost = vec![u32::MAX; cells];
            self.next = vec![u32::MAX; cells];
        }
    }

    fn set(&mut self, k: usize, cost: u32, next: usize) {
        if self.cost[k] == u32::MAX {
            self.touched.push(k as u32);
        }
        (self.cost[k], self.next[k]) = (cost, next as u32);
    }
}

/// De onde uma peça sai: o lugar dela, e as células por onde entra na busca, com o custo até cada uma.
#[derive(Debug, Clone)]
pub(crate) struct Start {
    pub(crate) at: Point,
    cells: Vec<(usize, u32)>,
}

/// Até onde o caminho de um Tick se desenha.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Until {
    /// Até passar de tantos centímetros, com poucos trechos.
    Walked(u32),
    /// Até o alvo.
    There,
}

impl Tiles {
    /// As células que `known` não viu não têm altura: entre elas e as outras não há degrau nem subida.
    pub(crate) fn forget(&mut self, known: &KnownFloor) {
        for k in 0..self.floor.len() {
            if !self.middle(k).is_some_and(|q| known.has_point(q)) {
                self.floor[k] = BLANK;
            }
        }
    }
}

/// Nada entre os dois pontos, para quem olha de um ao outro: nem muro alto nem degrau que o corpo não vence.
pub(crate) fn in_line(
    steps: Steps,
    field: Field<'_>,
    sure: Option<Sure<'_>>,
    ends: (Point, Point),
) -> bool {
    let (_, mut near) = walls_near(field.walls, 1, ends);
    // em cima do muro baixo, onde só o enxame passa, ele não tapa nada
    near.retain(|w| {
        let under = |q: Point| {
            let floor = field.ground.map_or(0, |g| g.floor_at(q));
            let on = || check_path(1, &[q, q], std::slice::from_ref(w), &[], &[]).is_err();
            i64::from(w.top) - i64::from(floor) <= i64::from(LOW_CM) && on()
        };
        !under(ends.0) && !under(ends.1)
    });
    over_walls(1, ends, &near, field.ground).stop.is_none() && climbs(steps, field, sure, ends)
}

/// Se o chão que a peça conhece a deixa ir em reta de um ponto ao outro.
fn climbs(steps: Steps, field: Field<'_>, sure: Option<Sure<'_>>, ends: (Point, Point)) -> bool {
    match (sure, field.ground) {
        (Some((ground, known)), _) => ground.climbs_where_seen(steps, ends, known),
        (None, Some(ground)) => ground.check_climb(steps, &[ends.0, ends.1]).is_ok(),
        (None, None) => true,
    }
}

impl Chaser<'_> {
    fn climbs(&self, a: Point, b: Point) -> bool {
        climbs(self.walk.body.steps, self.walk.field, self.sure, (a, b))
    }

    fn sees(&self, a: Point, b: Point) -> bool {
        in_line(self.walk.body.steps, self.walk.field, self.sure, (a, b))
    }

    /// Quanto pesa parar em `at`, pelas aliadas que estão perto.
    fn crowd(&self, at: Point) -> u32 {
        let square = |cm: i32| i64::from(cm) * i64::from(cm);
        let radius = self.walk.body.radius;
        // da célula ao ponto em que a peça para, antes dela, cabe um passo da diagonal
        let (_, slant) = self.walk.tiles.paces();
        let weigh = |ally: &Shape| {
            let (d, touch) = (dist2(ally.axis().0, at), radius + ally.radius() + 2);
            match () {
                () if d < square(touch) => CROWD,
                () if d < square(touch + slant as i32) => CLOSE,
                () => 0,
            }
        };
        self.allies.iter().map(weigh).max().unwrap_or(0)
    }

    /// Se a peça não precisa de caminho: já está perto do alvo, com a linha livre, ou chega em reta a um lugar sem ninguém em cima.
    /// Com `jump`, a descida que se salta não barra a reta.
    pub(crate) fn straight(&self, start: Point, goal: Goal, jump: bool) -> bool {
        let full = length(&[start, goal.at]);
        let near = goal.far.max(goal.touch + 3 * self.walk.tiles.side / 2);
        if full <= 1000 * u64::from(near.unsigned_abs()) {
            return self.sees(start, goal.at);
        }
        let walked = full.saturating_sub(1000 * u64::from(goal.far.unsigned_abs()));
        let (w, f) = (i128::from(walked), i128::from(full.max(1)));
        let on = |p: i32, q: i32| {
            let d = i128::from(q) - i128::from(p);
            i32::try_from(i128::from(p) + (2 * d * w + f).div_euclid(2 * f)).unwrap_or(q)
        };
        let Ok(stop) = Point::new(on(start.x(), goal.at.x()), on(start.y(), goal.at.y())) else {
            return true;
        };
        if self.walk.passes(&[start, stop]).is_err() {
            return false;
        }
        if jump
            && let Some(ground) = self.walk.field.ground
            && !self.climbs(start, stop)
        {
            let steps = self.walk.body.steps;
            return ground
                .climb_block(steps, start, stop)
                .is_some_and(|(_, _, drop)| drop);
        }
        self.climbs(start, stop) && self.sees(stop, goal.at) && self.crowd(stop) < CROWD
    }

    /// Por onde a peça em `at` entra na busca. Nada, se ela não tem por onde sair do lugar.
    pub(crate) fn start(&self, layer: &Layer, at: Point) -> Start {
        let k = self.walk.tiles.cell_of(at);
        let spot = layer.clear.spot(k, layer.marks[k]);
        let fits =
            |q: Point| self.climbs(at, q) && { q == at || self.walk.passes(&[at, q]).is_ok() };
        let cells = if layer.marks[k] == OPEN && spot.is_some_and(fits) {
            vec![(k, 0)]
        } else {
            let (clear, marks) = (&layer.clear, &layer.marks);
            let around = |walk: &Walk<'_>| walk.around_point(clear, marks, (at, End::From));
            let mut cells = around(&self.walk);
            if cells.is_empty() {
                // espremida entre as peças
                cells = around(&self.alone());
            }
            let free = |c: &(usize, u32)| {
                let spot = clear.spot(c.0, marks[c.0]);
                spot.is_some_and(|q| self.climbs(at, q))
            };
            if cells.iter().any(free) {
                cells.retain(free);
            }
            cells
        };
        Start { at, cells }
    }

    /// O mesmo passeio sem as outras peças.
    fn alone(&self) -> Walk<'_> {
        Walk {
            tokens: &[],
            ..self.walk
        }
    }

    /// Do alvo para fora, até as células de todos em `starts`. O rascunho fica com o custo de cada célula até o alvo e a seguinte no
    /// caminho. Devolve quantas células abriu. As de `shut` não dão passagem.
    pub(crate) fn flood(
        &self,
        layer: &Layer,
        goal: Goal,
        starts: &[Start],
        shut: &BTreeSet<usize>,
        draft: &mut Draft,
    ) -> u64 {
        let (tiles, marks) = (self.walk.tiles, &layer.marks);
        let (cols, rows) = (tiles.cols, tiles.rows);
        draft.reset(marks.len());
        // uma célula serve a várias peças, e cada peça entra por várias
        let mut doors: BTreeMap<usize, Vec<(usize, u32)>> = BTreeMap::new();
        for (n, s) in starts.iter().enumerate() {
            for &(k, c) in &s.cells {
                doors.entry(k).or_default().push((n, c));
            }
        }
        let mut best = vec![u32::MAX; starts.len()];
        let mut left = starts.iter().filter(|s| !s.cells.is_empty()).count();
        if left == 0 {
            return 0;
        }
        // com uma peça só, a estimativa puxa a busca para ela
        let (long, slant) = tiles.paces();
        let lone = match starts {
            [s] => Some((
                tiles.cell_of(s.at) as i32,
                if s.cells.len() > 1 { 4 * slant } else { 0 },
            )),
            _ => None,
        };
        let guess = |k: usize| {
            lone.map_or(0, |(to, off)| {
                let k = k as i32;
                let dx = (k % cols - to % cols).unsigned_abs();
                let dy = (k / cols - to / cols).unsigned_abs();
                (long * dx.max(dy) + (slant - long) * dx.min(dy)).saturating_sub(off)
            })
        };
        let mut heap = BinaryHeap::new();
        // quem entra num destes lugares para nele: o caminho de outro não passa por ali
        let mut ends = BTreeSet::new();
        let (places, mut opened) = self.places(layer, goal);
        for (k, c) in places {
            if !shut.contains(&k) {
                draft.set(k, c, k);
                ends.insert(k);
                heap.push(Reverse((c.saturating_add(guess(k)), k as u32)));
            }
        }
        let steps = self.walk.body.steps;
        let mut known = draft.steps.remove(&(steps.up, steps.down));
        if self.walk.field.ground.is_some() && known.is_none() {
            known = Some(vec![[0; 8]; marks.len()]);
        }
        while let Some(Reverse((f, k))) = heap.pop() {
            let k = k as usize;
            let here = draft.cost[k];
            if f > here.saturating_add(guess(k)) {
                continue;
            }
            // todas já têm um caminho, e o que falta abrir não o melhora
            if left == 0 && best.iter().all(|&b| b == u32::MAX || b <= f) {
                break;
            }
            opened += 1;
            for &(n, c) in doors.get(&k).into_iter().flatten() {
                left -= usize::from(best[n] == u32::MAX);
                best[n] = best[n].min(here.saturating_add(c));
            }
            let (i, j) = ((k as i32) % cols, (k as i32) / cols);
            for (way, (di, dj)) in super::AROUND.into_iter().enumerate() {
                let (ni, nj) = (i + di, j + dj);
                if ni < 0 || nj < 0 || ni >= cols || nj >= rows {
                    continue;
                }
                let m = (nj * cols + ni) as usize;
                let closed = |q: usize| marks[q] == SHUT || shut.contains(&q);
                if closed(m) {
                    continue;
                }
                let diagonal = di != 0 && dj != 0;
                let sides = [(j * cols + ni) as usize, (nj * cols + i) as usize];
                if diagonal && sides.into_iter().any(closed) {
                    continue;
                }
                // anda-se de `m` para `k`
                let mut toll = self.walk.toll(marks, (m, k), diagonal);
                if layer.busy[k] > 0 {
                    toll = toll.saturating_add(CROWD);
                }
                let c = here.saturating_add(toll);
                if c >= draft.cost[m] || ends.contains(&m) {
                    continue;
                }
                if let Some(known) = &mut known
                    && self.walk.uneven((m, k), diagonal.then_some(sides))
                {
                    let seen = &mut known[k][way];
                    if *seen == 0 {
                        let leg = (tiles.middle(m), tiles.middle(k));
                        let free = matches!(leg, (Some(a), Some(b)) if self.climbs(a, b));
                        *seen = if free { 1 } else { 2 };
                    }
                    if *seen == 2 {
                        continue;
                    }
                }
                draft.set(m, c, k);
                heap.push(Reverse((c.saturating_add(guess(m)), m as u32)));
            }
        }
        if let Some(known) = known {
            draft.steps.insert((steps.up, steps.down), known);
        }
        opened
    }

    /// As células em que a peça para, perto do alvo e com a linha livre até ele, com o que pesa parar em cada uma. E quantas
    /// olhou, que contam no limite: o alcance pode ser grande.
    fn places(&self, layer: &Layer, goal: Goal) -> (Vec<(usize, u32)>, u64) {
        let tiles = self.walk.tiles;
        let far = goal.far.max(goal.touch + 3 * tiles.side / 2);
        let square = |cm: i32| i64::from(cm) * i64::from(cm);
        let ring = square(goal.touch)..=square(far);
        let n = far / tiles.side + 1;
        let g = tiles.cell_of(goal.at) as i32;
        let (i, j) = (g % tiles.cols, g / tiles.cols);
        let (mut out, mut looked) = (Vec::new(), 0);
        for b in (j - n).max(0)..=(j + n).min(tiles.rows - 1) {
            for a in (i - n).max(0)..=(i + n).min(tiles.cols - 1) {
                let k = (b * tiles.cols + a) as usize;
                looked += 1;
                let spot = layer.clear.spot(k, layer.marks[k]);
                let Some(q) = spot.filter(|_| layer.marks[k] != SHUT) else {
                    continue;
                };
                if ring.contains(&dist2(q, goal.at)) && self.sees(q, goal.at) {
                    let taken = if layer.busy[k] > 0 { CROWD } else { 0 };
                    out.push((k, self.crowd(q).max(taken)));
                }
            }
        }
        (out, looked)
    }

    /// O caminho da peça pelo que a busca deixou no rascunho, esticado. `Ok(None)`, se ela não chega ao alvo; `Err`, com as passagens
    /// justas que o motor não aceita.
    pub(crate) fn draw(
        &self,
        layer: &Layer,
        goal: Goal,
        start: &Start,
        until: Until,
        draft: &Draft,
    ) -> Result<Option<Vec<Point>>, Vec<usize>> {
        let marks = &layer.marks;
        let reached = start.cells.iter().filter(|c| draft.cost[c.0] != u32::MAX);
        let total = |c: &&(usize, u32)| (draft.cost[c.0].saturating_add(c.1), c.0);
        let Some(first) = reached.min_by_key(total) else {
            return Ok(None);
        };
        let mut k = first.0;
        // cada ponto com a célula dele e o que falta até o alvo
        let mut raw = vec![(start.at, k, total(&first).0)];
        let most = match until {
            Until::Walked(cm) => 1000 * u64::from(cm),
            Until::There => u64::MAX,
        };
        let (mut gone, mut there) = (0_u64, false);
        while !there && gone <= most {
            if let Some(q) = layer.clear.spot(k, marks[k]) {
                let last = raw[raw.len() - 1].0;
                if q != last {
                    gone += length(&[last, q]);
                    raw.push((q, k, draft.cost[k]));
                }
            }
            let next = draft.next[k] as usize;
            there = next == k;
            k = next;
        }
        // daqui em diante o caminho passa por cima de alguém, que pode sair
        let over = { 1..raw.len() }.find(|&n| layer.busy[raw[n].1] > 0);
        let over = over.unwrap_or(raw.len());
        let alone = self.alone();
        // entrar perto do alvo por cima de uma aliada, quando a busca achou um lugar sem ninguém, pararia ali
        let free = there && raw[raw.len() - 1].2 < CROWD;
        let lands = |a: Point, b: Point| {
            let stop = entry((a, b), goal).filter(|_| free);
            stop.is_some_and(|q| self.crowd(q) >= CROWD && self.sees(q, goal.at))
        };
        let fits = |a: usize, b: usize, slack: i32| {
            let walk = if b < over { &self.walk } else { &alone };
            let leg = [raw[a].0, raw[b].0];
            let radius = walk.body.radius + slack;
            let Ok(cost) = walk.passes_at(radius, &leg) else {
                return false;
            };
            // a reta não custa mais que o que ela troca, com a folga de uma célula no arredondamento
            let most = raw[a].2.saturating_sub(raw[b].2) + walk.tiles.side as u32;
            let climb = walk.field.ground.map_or(0, |g| {
                if self.sure.is_some() {
                    0
                } else {
                    g.climb_cost(walk.body.support, &leg)
                }
            });
            (b == a + 1 || cost.saturating_add(climb) <= 1000 * u64::from(most))
                && self.climbs(leg[0], leg[1])
                && (b == a + 1 || !lands(leg[0], leg[1]))
        };
        let mut out: Vec<Point> = Vec::new();
        let mut a = 0;
        while a + 1 < raw.len() {
            if matches!(until, Until::Walked(_)) && out.len() + 1 >= LEGS {
                return Ok(Some(out));
            }
            let last = raw.len() - 1;
            let limit = if a + 1 < over {
                last.min(over - 1)
            } else {
                last
            };
            let mut b = limit;
            while b > a + 1 && !fits(a, b, SLACK_CM) && !(b == a + 2 && fits(a, b, 0)) {
                b = a + 1 + (b - a - 1) / 2;
            }
            if b == a + 1 && !fits(a, b, 0) {
                let walk = if b < over { &self.walk } else { &alone };
                let (p, q) = (raw[a].0, raw[b].0);
                let corners = [(q.x(), p.y()), (p.x(), q.y())];
                let corners = { corners.into_iter() }.filter_map(|(x, y)| Point::new(x, y).ok());
                let turn = |&c: &Point| {
                    walk.passes(&[p, c, q]).is_ok() && self.climbs(p, c) && self.climbs(c, q)
                };
                if let Some(corner) = { corners }.find(turn) {
                    out.push(corner);
                } else {
                    let tight = [raw[a].1, raw[b].1].into_iter();
                    let tight: Vec<usize> = tight.filter(|&k| marks[k] == TIGHT).collect();
                    if !tight.is_empty() {
                        return Err(tight);
                    }
                }
            }
            out.push(raw[b].0);
            a = b;
        }
        if there {
            out.push(goal.at);
        }
        out.dedup();
        Ok((!out.is_empty()).then_some(out))
    }
}

/// O primeiro ponto do trecho à distância em que a peça para do alvo, se ele chega a ela.
fn entry((a, b): (Point, Point), goal: Goal) -> Option<Point> {
    let (dx, dy) = (i64::from(b.x() - a.x()), i64::from(b.y() - a.y()));
    let parts = dx.abs().max(dy.abs()).max(1);
    let on = |t: i64| {
        let at = |p: i32, d: i64| i32::try_from(i64::from(p) + (d * t).div_euclid(parts)).ok();
        Point::new(at(a.x(), dx)?, at(a.y(), dy)?).ok()
    };
    let far = i64::from(goal.far) * i64::from(goal.far);
    let near = |t: i64| on(t).is_some_and(|q| dist2(q, goal.at) <= far);
    // o mais perto do alvo: dali para trás, a distância só cresce
    let (gx, gy) = (
        i64::from(goal.at.x() - a.x()),
        i64::from(goal.at.y() - a.y()),
    );
    let along = (gx * dx + gy * dy).clamp(0, (dx * dx + dy * dy).max(1));
    let (mut low, mut high) = (0, along * parts / (dx * dx + dy * dy).max(1));
    if !near(high) {
        return None;
    }
    while low < high {
        let mid = low + (high - low) / 2;
        if near(mid) {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    on(high)
}
