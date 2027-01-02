//! ENSAIO da tarefa 181, para medir: a busca do caminho de quem persegue, só com inteiros. Não é para juntar.
#![allow(
    missing_docs,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use crate::geometry::{Point, Shape, length_millis, point_in_polygon};
use crate::ground::Ground;
use crate::path::{Wall, check_path};
use crate::tick::{Body, Field, Order};

pub const CELL: i32 = 20;
const MARGIN: i32 = 3;
const SLACK: i32 = 2;
const NEAR: i32 = 30;
const BLOCK: i32 = 200;
const FAR: u16 = u16::MAX;
const OPEN: u8 = 0;
const TIGHT: u8 = 1;
const SHUT: u8 = 2;

/// A grade do mapa: a folga de cada célula, em décimos de cm, o chão e o terreno difícil.
#[derive(Debug, Clone)]
pub struct Grid {
    cols: i32,
    rows: i32,
    mid: Vec<u16>,
    best: Vec<(u16, i8, i8)>,
    hard: Vec<bool>,
    floor: Vec<i32>,
    near: Vec<Vec<Wall>>,
    across: i32,
}

/// O que a busca gastou.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Spent {
    pub chasers: u32,
    pub barred: u32,
    pub groups: u32,
    pub cells: u64,
    pub lost: u32,
}

/// Como buscar: uma busca por peça, ou uma por alvo e tipo de corpo; e só com a reta barrada, ou sempre.
#[derive(Debug, Clone, Copy)]
pub struct How {
    /// De quantos perseguidores em diante a busca do mesmo alvo é uma só.
    pub together: usize,
    /// Guardar, dentro do Tick, o degrau já conferido entre duas células.
    pub cache: bool,
    pub only_barred: bool,
    /// O máximo de células que uma busca abre.
    pub most: u64,
}

fn off(w: &Wall, x: i32, y: i32) -> u16 {
    let l = |v: i32| i64::from(v);
    let (ax, ay, bx, by) = (l(w.a().x()), l(w.a().y()), l(w.b().x()), l(w.b().y()));
    let (dx, dy, px, py) = (bx - ax, by - ay, l(x) - ax, l(y) - ay);
    let den = dx * dx + dy * dy;
    let t = px * dx + py * dy;
    let d2 = if den == 0 || t <= 0 {
        (px * px + py * py) * 100
    } else if t >= den {
        ((px - dx) * (px - dx) + (py - dy) * (py - dy)) * 100
    } else {
        let c = px * dy - py * dx;
        (i128::from(c) * i128::from(c) * 100 / i128::from(den)) as i64
    };
    let d = d2.unsigned_abs().isqrt() as i64 - 5 * i64::from(w.thickness());
    d.clamp(0, 65_000) as u16
}

impl Grid {
    pub fn new(field: Field<'_>, (w, h): (i32, i32), reach: i32) -> Self {
        let (cols, rows) = ((w + CELL - 1) / CELL, (h + CELL - 1) / CELL);
        let n = (cols * rows) as usize;
        let across = w / BLOCK + 1;
        let mut g = Self {
            cols,
            rows,
            mid: vec![FAR; n],
            best: vec![(0, 0, 0); n],
            hard: vec![false; n],
            floor: field
                .ground
                .map_or_else(|| vec![0; n], |g| g.floor_grid(CELL, cols, rows)),
            near: vec![Vec::new(); (across * (h / BLOCK + 1)) as usize],
            across,
        };
        let span = |lo: i32, hi: i32, room: i32, side: i32, last: i32| {
            ((lo - room) / side).max(0)..=((hi + room) / side).min(last)
        };
        for wall in field.walls {
            let (x0, x1) = (
                wall.a().x().min(wall.b().x()),
                wall.a().x().max(wall.b().x()),
            );
            let (y0, y1) = (
                wall.a().y().min(wall.b().y()),
                wall.a().y().max(wall.b().y()),
            );
            let room = reach + MARGIN + 2 * CELL + wall.thickness();
            for j in span(y0, y1, room, CELL, rows - 1) {
                for i in span(x0, x1, room, CELL, cols - 1) {
                    let k = (j * cols + i) as usize;
                    let d = off(wall, i * CELL + CELL / 2, j * CELL + CELL / 2);
                    g.mid[k] = g.mid[k].min(d);
                }
            }
            for j in span(y0, y1, room + CELL, BLOCK, h / BLOCK) {
                for i in span(x0, x1, room + CELL, BLOCK, w / BLOCK) {
                    g.near[(j * across + i) as usize].push(*wall);
                }
            }
        }
        for poly in field.difficult {
            let xs = || poly.iter().map(|p| p.x());
            let ys = || poly.iter().map(|p| p.y());
            let (Some(x0), Some(x1), Some(y0), Some(y1)) =
                (xs().min(), xs().max(), ys().min(), ys().max())
            else {
                continue;
            };
            for j in span(y0, y1, 0, CELL, rows - 1) {
                for i in span(x0, x1, 0, CELL, cols - 1) {
                    if let Ok(p) = Point::new(i * CELL + CELL / 2, j * CELL + CELL / 2)
                        && point_in_polygon(p, poly)
                    {
                        g.hard[(j * cols + i) as usize] = true;
                    }
                }
            }
        }
        for j in 1..rows - 1 {
            for i in 1..cols - 1 {
                let k = (j * cols + i) as usize;
                let mid = i32::from(g.mid[k]);
                let at = |di: i32, dj: i32| i32::from(g.mid[((j + dj) * cols + i + di) as usize]);
                let ridge = g.mid[k] != FAR
                    && [(1, 0), (0, 1), (1, 1), (1, -1)]
                        .into_iter()
                        .any(|(a, b)| at(a, b) + at(-a, -b) + 5 * CELL <= 2 * mid);
                if ridge {
                    g.best[k] = g.most(i, j);
                }
            }
        }
        g
    }

    /// O ponto da célula com mais folga, no meio de um vão.
    fn most(&self, i: i32, j: i32) -> (u16, i8, i8) {
        let (cx, cy) = (i * CELL + CELL / 2, j * CELL + CELL / 2);
        let limit = self.mid[(j * self.cols + i) as usize].saturating_add(20 * CELL as u16);
        let walls = &self.near[(cy / BLOCK * self.across + cx / BLOCK) as usize];
        let near: Vec<&Wall> = walls.iter().filter(|w| off(w, cx, cy) <= limit).collect();
        let room = |x: i32, y: i32| {
            near.iter()
                .map(|w| off(w, cx + x, cy + y))
                .min()
                .unwrap_or(FAR)
        };
        let (mut at, mut most) = ((0, 0), self.mid[(j * self.cols + i) as usize]);
        for step in [3, 1] {
            loop {
                let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x * step, y * step)));
                let next = around
                    .map(|(x, y)| (at.0 + x, at.1 + y))
                    .filter(|q| {
                        (-CELL / 2..CELL / 2).contains(&q.0) && (-CELL / 2..CELL / 2).contains(&q.1)
                    })
                    .map(|q| (room(q.0, q.1), q))
                    .max_by_key(|n| n.0);
                match next {
                    Some((r, q)) if r > most => (most, at) = (r, q),
                    _ => break,
                }
            }
        }
        (most, at.0 as i8, at.1 as i8)
    }

    fn marks(&self, radius: i32, fixed: &[(Point, i32)]) -> Vec<u8> {
        let (fits, easy) = ((10 * radius) as u16, (10 * (radius + MARGIN)) as u16);
        let one = |(&mid, &(best, ..)): (&u16, &(u16, i8, i8))| match () {
            () if mid >= easy => OPEN,
            () if best >= fits => TIGHT,
            () => SHUT,
        };
        let mut out: Vec<u8> = self.mid.iter().zip(&self.best).map(one).collect();
        for &(c, r) in fixed {
            let apart = radius + r + MARGIN;
            let n = apart / CELL + 2;
            let (ci, cj) = (c.x() / CELL, c.y() / CELL);
            for j in (cj - n).max(0)..=(cj + n).min(self.rows - 1) {
                for i in (ci - n).max(0)..=(ci + n).min(self.cols - 1) {
                    let (dx, dy) = (i * CELL + CELL / 2 - c.x(), j * CELL + CELL / 2 - c.y());
                    if dx * dx + dy * dy < apart * apart {
                        out[(j * self.cols + i) as usize] = SHUT;
                    }
                }
            }
        }
        out
    }

    fn spot(&self, k: usize, mark: u8) -> Option<Point> {
        let (i, j) = (k as i32 % self.cols, k as i32 / self.cols);
        let (_, x, y) = if mark == TIGHT {
            self.best[k]
        } else {
            (0, 0, 0)
        };
        Point::new(
            i * CELL + CELL / 2 + i32::from(x),
            j * CELL + CELL / 2 + i32::from(y),
        )
        .ok()
    }

    fn cell(&self, p: Point) -> usize {
        let i = (p.x() / CELL).clamp(0, self.cols - 1);
        let j = (p.y() / CELL).clamp(0, self.rows - 1);
        (j * self.cols + i) as usize
    }

    fn around(&self, p: Point, n: i32) -> impl Iterator<Item = usize> + use<'_> {
        let k = self.cell(p) as i32;
        let (i, j) = (k % self.cols, k / self.cols);
        let js = (j - n).max(0)..=(j + n).min(self.rows - 1);
        js.flat_map(move |b| {
            ((i - n).max(0)..=(i + n).min(self.cols - 1)).map(move |a| (b * self.cols + a) as usize)
        })
    }

    /// Os muros que podem tocar um trecho que fica dentro da caixa de `a` e `b`, com cada um uma vez ou mais.
    fn walls_near(&self, a: Point, b: Point, room: i32) -> Vec<Wall> {
        let at = |v: i32, last: i32| (v / BLOCK).clamp(0, last);
        let (lx, ly) = (self.across - 1, self.near.len() as i32 / self.across - 1);
        let mut out: Vec<Wall> = Vec::new();
        for j in at(a.y().min(b.y()) - room, ly)..=at(a.y().max(b.y()) + room, ly) {
            for i in at(a.x().min(b.x()) - room, lx)..=at(a.x().max(b.x()) + room, lx) {
                for w in &self.near[(j * self.across + i) as usize] {
                    if !out.contains(w) {
                        out.push(*w);
                    }
                }
            }
        }
        out
    }
}

/// O corpo que busca, com o que o barra.
struct Seeker<'a> {
    body: Body,
    fixed: &'a [Shape],
    ground: Option<&'a Ground>,
    grid: &'a Grid,
}

impl Seeker<'_> {
    fn passes(&self, leg: &[Point], slack: i32) -> bool {
        let r = self.body.pass_radius() + slack;
        let walls = self.grid.walls_near(leg[0], leg[1], r + 20);
        check_path(r, leg, &walls, self.fixed, &[]).is_ok()
            && self
                .ground
                .is_none_or(|g| g.check_climb(self.body.steps(), leg).is_ok())
    }
}

/// O caminho de cada peça que persegue, com o último ponto perto do alvo. Quem não está na lista vai em reta, como hoje.
pub fn ways(
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    field: Field<'_>,
    grid: &Grid,
    how: How,
) -> (BTreeMap<u32, Vec<Point>>, Spent) {
    let mut spent = Spent::default();
    let mut out = BTreeMap::new();
    let still: Vec<(u32, &Body)> = bodies
        .iter()
        .filter(|(id, b)| b.solid() && !orders.contains_key(id))
        .map(|(&id, b)| (id, b))
        .collect();
    // (alvo, lado, raio, altura, alcance) -> quem
    let mut groups: BTreeMap<(u32, u32, i32, i32, i32), Vec<(u32, i32)>> = BTreeMap::new();
    for (&id, o) in orders {
        let (target, reach, speed) = match o {
            Order::Approach { target, speed, .. } => (*target, None, *speed),
            Order::Follow { target, speed } => (*target, Some(0), *speed),
            _ => continue,
        };
        let (Some(me), Some(it)) = (bodies.get(&id), bodies.get(&target)) else {
            continue;
        };
        let reach = reach.unwrap_or(me.reach.max(0));
        spent.chasers += 1;
        if how.only_barred && straight(grid, field, &still, (me, target, it), reach) {
            continue;
        }
        spent.barred += 1;
        groups
            .entry((target, me.side, me.pass_radius(), me.height, reach))
            .or_default()
            .push((id, speed));
    }
    // poucos atrás do mesmo alvo: cada um busca sozinho
    let groups: Vec<_> = groups
        .into_iter()
        .flat_map(|(key, who)| {
            if who.len() >= how.together {
                return vec![(key, who, true)];
            }
            who.into_iter().map(|w| (key, vec![w], false)).collect()
        })
        .collect();
    // o degrau entre duas células vizinhas, por corpo que sobe igual: 0 não se olhou, 1 passa, 2 barra
    let mut climbs: BTreeMap<i32, Vec<[u8; 8]>> = BTreeMap::new();
    for ((target, side, radius, height, reach), who, shared) in groups {
        let steps = climbs
            .entry(height)
            .or_insert_with(|| vec![[0; 8]; if how.cache { grid.mid.len() } else { 0 }]);
        spent.groups += 1;
        let Some(it) = bodies.get(&target) else {
            continue;
        };
        let Some(first) = who.first().and_then(|w| bodies.get(&w.0)) else {
            continue;
        };
        let fixed: Vec<(Point, i32)> = still
            .iter()
            .filter(|(id, b)| *id != target && b.side != side)
            .map(|(_, b)| (b.pos, b.radius))
            .collect();
        let shapes: Vec<Shape> = fixed
            .iter()
            .filter_map(|&(p, r)| Shape::circle(p, r).ok())
            .collect();
        let seeker = Seeker {
            body: *first,
            fixed: &shapes,
            ground: field.ground,
            grid,
        };
        let marks = grid.marks(radius, &fixed);
        let back = flood(
            &seeker,
            &marks,
            (it, reach),
            &who,
            bodies,
            (how, shared),
            steps,
            &mut spent,
        );
        for (id, speed) in who {
            let Some(me) = bodies.get(&id) else { continue };
            let way = back.as_ref().and_then(|(cost, next)| {
                let s = Seeker {
                    body: *me,
                    ..seeker
                };
                follow(&s, &marks, (cost, next), me.pos, speed)
            });
            match way {
                Some(w) => {
                    out.insert(id, w);
                }
                None => spent.lost += 1,
            }
        }
    }
    (out, spent)
}

fn straight(
    grid: &Grid,
    field: Field<'_>,
    still: &[(u32, &Body)],
    (me, target, it): (&Body, u32, &Body),
    reach: i32,
) -> bool {
    let long = length_millis(it.pos.x() - me.pos.x(), it.pos.y() - me.pos.y()) as i64;
    let apart = i64::from(me.radius + it.radius + reach) * 1000;
    if long <= apart {
        return true;
    }
    let part = long - apart;
    let on = |a: i32, b: i32| a + (i64::from(b - a) * part / long) as i32;
    let Ok(stop) = Point::new(on(me.pos.x(), it.pos.x()), on(me.pos.y(), it.pos.y())) else {
        return true;
    };
    let (x0, x1) = (me.pos.x().min(stop.x()), me.pos.x().max(stop.x()));
    let (y0, y1) = (me.pos.y().min(stop.y()), me.pos.y().max(stop.y()));
    let close = |b: &Body| {
        let r = me.radius + b.radius;
        b.pos.x() >= x0 - r && b.pos.x() <= x1 + r && b.pos.y() >= y0 - r && b.pos.y() <= y1 + r
    };
    let shapes: Vec<Shape> = still
        .iter()
        .filter(|(id, b)| *id != target && b.side != me.side && close(b))
        .filter_map(|(_, b)| Shape::circle(b.pos, b.radius).ok())
        .collect();
    let s = Seeker {
        body: *me,
        fixed: &shapes,
        ground: field.ground,
        grid,
    };
    let eye = Seeker {
        body: Body {
            radius: 1,
            swarm: None,
            ..*me
        },
        fixed: &[],
        ground: None,
        grid,
    };
    s.passes(&[me.pos, stop], 0) && eye.passes(&[stop, it.pos], 0)
}

type Back = (Vec<u32>, Vec<u32>);

/// Do alvo para fora, até alcançar todos de `who`: o custo de cada célula até ele e a seguinte no caminho.
fn flood(
    s: &Seeker<'_>,
    marks: &[u8],
    (it, reach): (&Body, i32),
    who: &[(u32, i32)],
    bodies: &BTreeMap<u32, Body>,
    (how, shared): (How, bool),
    steps: &mut [[u8; 8]],
    spent: &mut Spent,
) -> Option<Back> {
    let g = s.grid;
    let cols = g.cols;
    let mut cost = vec![u32::MAX; marks.len()];
    let mut next = vec![u32::MAX; marks.len()];
    let mut heap = BinaryHeap::new();
    let touch = s.body.radius + it.radius;
    let far = (touch + reach).max(touch + 3 * CELL / 2);
    // com uma peça só, a estimativa puxa a busca para ela
    let lone = match who {
        [(id, _)] if !shared => bodies.get(id).map(|b| g.cell(b.pos) as i32),
        _ => None,
    };
    let guess = |k: usize| {
        lone.map_or(0, |to| {
            let (dx, dy) = (
                (k as i32 % cols - to % cols).unsigned_abs(),
                (k as i32 / cols - to / cols).unsigned_abs(),
            );
            (10 * dx.max(dy) + 4 * dx.min(dy)) * CELL as u32 / 10
        })
    };
    let eye = Seeker {
        body: Body {
            radius: 1,
            swarm: None,
            ..s.body
        },
        fixed: &[],
        ground: s.ground,
        grid: g,
    };
    for k in g.around(it.pos, far / CELL + 1) {
        if marks[k] == SHUT {
            continue;
        }
        let Some(q) = g.spot(k, marks[k]) else {
            continue;
        };
        let (dx, dy) = (q.x() - it.pos.x(), q.y() - it.pos.y());
        let d2 = dx * dx + dy * dy;
        if d2 > far * far || d2 < touch * touch || !eye.passes(&[q, it.pos], 0) {
            continue;
        }
        cost[k] = 0;
        next[k] = k as u32;
        heap.push(Reverse((guess(k), k as u32)));
    }
    // as células de onde cada um sai
    let mut wait: BTreeMap<u32, u32> = BTreeMap::new();
    for (id, _) in who {
        if let Some(b) = bodies.get(id) {
            *wait.entry(g.cell(b.pos) as u32).or_default() += 1;
        }
    }
    let starts: Vec<(i32, i32)> = wait
        .keys()
        .map(|&k| (k as i32 % cols, k as i32 / cols))
        .collect();
    let mut left: Vec<bool> = vec![true; starts.len()];
    let mut open = 0_u64;
    while let Some(Reverse((f, k))) = heap.pop() {
        let k = k as usize;
        if f > cost[k].saturating_add(guess(k)) {
            continue;
        }
        open += 1;
        if open > how.most {
            break;
        }
        let (i, j) = (k as i32 % cols, k as i32 / cols);
        // quem está encostado em algo sai por uma célula livre perto
        for (n, &(a, b)) in starts.iter().enumerate() {
            let at = (b * cols + a) as usize;
            let room = if marks[at] == SHUT { 2 } else { 0 };
            if left[n] && (a - i).abs() <= room && (b - j).abs() <= room {
                left[n] = false;
            }
        }
        if !left.contains(&true) {
            break;
        }
        for (way, (di, dj)) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
        ]
        .into_iter()
        .enumerate()
        {
            let (ni, nj) = (i + di, j + dj);
            if ni < 0 || nj < 0 || ni >= cols || nj >= g.rows {
                continue;
            }
            let m = (nj * cols + ni) as usize;
            if marks[m] == SHUT {
                continue;
            }
            let diagonal = di != 0 && dj != 0;
            let sides = [(j * cols + ni) as usize, (nj * cols + i) as usize];
            if diagonal && sides.into_iter().any(|q| marks[q] == SHUT) {
                continue;
            }
            // anda-se de `m` para `k`
            let mut step: u32 = (if diagonal { 14 * CELL / 10 } else { CELL }) as u32
                * if g.hard[k] { 2 } else { 1 };
            if marks[k] == TIGHT {
                step += step / 2;
            }
            let rise = (g.floor[k] - g.floor[m]).max(0) as u64;
            step = step.saturating_add((rise * s.body.climber().climb_halves() / 2) as u32);
            let c = cost[k].saturating_add(step);
            if c >= cost[m] {
                continue;
            }
            if let Some(ground) = s.ground
                && (g.floor[m] != g.floor[k]
                    || diagonal && sides.into_iter().any(|q| g.floor[q] != g.floor[k]))
            {
                let known = steps.get(k).map_or(0, |c| c[way]);
                let ok = if known == 0 {
                    let (Some(a), Some(b)) = (g.spot(m, OPEN), g.spot(k, OPEN)) else {
                        continue;
                    };
                    let ok = ground.check_climb(s.body.steps(), &[a, b]).is_ok();
                    if let Some(c) = steps.get_mut(k) {
                        c[way] = if ok { 1 } else { 2 };
                    }
                    ok
                } else {
                    known == 1
                };
                if !ok {
                    continue;
                }
            }
            cost[m] = c;
            next[m] = k as u32;
            heap.push(Reverse((c + guess(m), m as u32)));
        }
    }
    spent.cells += open;
    (!cost.is_empty()).then_some((cost, next))
}

/// Do lugar da peça pelas células, esticado, até passar do que ela anda em dois Ticks.
fn follow(
    s: &Seeker<'_>,
    marks: &[u8],
    (cost, next): (&[u32], &[u32]),
    from: Point,
    speed: i32,
) -> Option<Vec<Point>> {
    let g = s.grid;
    let here = g.cell(from);
    let start = if marks[here] == OPEN && cost[here] != u32::MAX {
        here
    } else {
        let ok = |&k: &usize| {
            marks[k] != SHUT
                && cost[k] != u32::MAX
                && g.spot(k, marks[k])
                    .is_some_and(|q| q == from || s.passes(&[from, q], 0))
        };
        let near = |n: i32| {
            g.around(from, n).filter(ok).min_by_key(|&k| {
                let q = g.spot(k, marks[k]).unwrap_or(from);
                (
                    cost[k] + (length_millis(q.x() - from.x(), q.y() - from.y()) / 1000) as u32,
                    k,
                )
            })
        };
        near(NEAR / CELL).or_else(|| near(2 * NEAR / CELL))?
    };
    let mut raw = vec![from];
    let (mut k, mut gone) = (start, 0_u64);
    let most = 2 * u64::try_from(speed.max(50)).unwrap_or(50) * 1000;
    let mut ended = false;
    loop {
        if let Some(q) = g.spot(k, marks[k])
            && raw.last() != Some(&q)
        {
            let p = raw[raw.len() - 1];
            gone += length_millis(q.x() - p.x(), q.y() - p.y());
            raw.push(q);
        }
        let n = next[k] as usize;
        if n == k {
            ended = true;
        }
        if ended || gone > most || raw.len() > 400 {
            break;
        }
        k = n;
    }
    // o ponto mais longe a que se vai em reta, por busca ao meio a partir do último
    let mut out = Vec::new();
    let mut a = 0;
    while a + 1 < raw.len() && out.len() < 12 {
        let mut b = raw.len() - 1;
        while b > a + 1
            && !s.passes(&[raw[a], raw[b]], SLACK)
            && !(b == a + 2 && s.passes(&[raw[a], raw[b]], 0))
        {
            b = a + 1 + (b - a - 1) / 2;
        }
        out.push(raw[b]);
        a = b;
    }
    (!out.is_empty()).then_some(out)
}
