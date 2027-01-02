//! A busca do caminho de uma peça (ADR 0025): a tela e o motor usam esta mesma.
//!
//! A busca propõe, e o motor confere (CB8): ela corre numa grade de células de [`CELL_CM`], com o corpo de quem anda e uma
//! folga de 3 cm além do que o motor pede, que só falta no vão justo. O caminho achado é esticado: cada atalho só
//! entra se o motor o aceita e se não custa mais que o trecho que ele troca. Quem usa o caminho ainda o confere inteiro,
//! com o [`Walk::check`].
//!
//! Uma grade só vale para todos os raios: cada célula guarda a distância do centro dela até o muro mais perto, e a peça
//! passa onde essa distância é maior que o raio dela. Num vão estreito o centro da célula quase nunca cai no meio do vão:
//! ali a célula guarda também o ponto dela mais longe dos muros, e a peça que cabe justa passa por ele.

pub(crate) mod chase;
pub(crate) mod passage;

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::rc::Rc;

use crate::geometry::{Point, Shape, dist2, length_millis, point_in_polygon};
use crate::ground::{ClimbRefusal, Steps, Support};
use crate::low::{LOW_CM, over_walls};
use crate::path::{Blocker, PathRefusal, Wall, check_path};
use crate::tick::Field;

/// O lado da célula da busca do clique, em centímetros.
pub const CELL_CM: i32 = 10;
/// O lado da célula da busca de quem persegue, no fechamento do Tick.
pub(crate) const CHASE_CELL_CM: i32 = 20;
/// A folga da busca além do que o motor pede, em centímetros.
const MARGIN_CM: i32 = 3;
/// Quantas vezes a busca se refaz sem a passagem justa que o motor não aceitou.
const RETRIES: usize = 6;
/// A que distância, em cm, a busca procura por onde a peça encostada em algo sai do lugar, ou chega a ele. Sem nada aí,
/// procura até o dobro.
const NEAR_CM: i32 = 30;

/// As oito vizinhas de uma célula.
const AROUND: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
];

/// A célula livre, a que só dá passagem pelo ponto de maior folga, e a que barra.
const OPEN: u8 = 0;
const TIGHT: u8 = 1;
const SHUT: u8 = 2;
/// A folga que não se mediu, por ser maior que a de quem pergunta.
const FAR: u16 = u16::MAX;
/// O lado, em células, dos quadrados em que os muros se separam.
const BLOCK: i32 = 20;
/// Quanto a folga cai para os dois lados de quem está no meio de um vão, em décimos de cm. Ao lado de um muro só, a
/// queda de um lado é a subida do outro, e dá zero. É por cm do lado da célula.
const RIDGE: i32 = 5;

/// O comprimento do caminho em milésimos de centímetro, trecho a trecho.
fn length(points: &[Point]) -> u64 {
    points
        .windows(2)
        .map(|w| length_millis(w[1].x() - w[0].x(), w[1].y() - w[0].y()))
        .fold(0_u64, u64::saturating_add)
}

/// O centro da célula `k`, em cm.
fn center(k: usize, cols: i32, side: i32) -> (i32, i32) {
    let (i, j) = ((k as i32) % cols, (k as i32) / cols);
    (i * side + side / 2, j * side + side / 2)
}

/// O mesmo, como ponto do motor.
fn middle(k: usize, cols: i32, side: i32) -> Option<Point> {
    let (x, y) = center(k, cols, side);
    Point::new(x, y).ok()
}

/// Os de `walls` que o corpo de raio `radius` pode tocar em reta, pela caixa do trecho, e o lugar de cada um na lista inteira.
fn walls_near(walls: &[Wall], radius: i32, (a, b): (Point, Point)) -> (Vec<u32>, Vec<Wall>) {
    let apart = |p: i32, q: i32, s: i32, t: i32, room: i32| {
        p.max(q) + room < s.min(t) || s.max(t) + room < p.min(q)
    };
    let close = |w: &Wall| {
        let room = radius + w.thickness / 2 + 1;
        !apart(a.x(), b.x(), w.a.x(), w.b.x(), room) && !apart(a.y(), b.y(), w.a.y(), w.b.y(), room)
    };
    { (0_u32..).zip(walls) }
        .filter(|(_, w)| close(w))
        .map(|(i, w)| (i, *w))
        .unzip()
}

/// A distância do ponto (em cm) até a face do muro, em décimos de cm, para baixo.
fn off(w: &Wall, (x, y): (i32, i32)) -> u16 {
    let [ax, ay, bx, by, x, y] = [w.a.x(), w.a.y(), w.b.x(), w.b.y(), x, y].map(i64::from);
    let (dx, dy, px, py) = (bx - ax, by - ay, x - ax, y - ay);
    let long = dx * dx + dy * dy;
    let along = px * dx + py * dy;
    // o quadrado da distância até o eixo, em centésimos de cm²
    let square = if long == 0 || along <= 0 {
        100 * (px * px + py * py)
    } else if along >= long {
        let (qx, qy) = (x - bx, y - by);
        100 * (qx * qx + qy * qy)
    } else {
        let c = px * dy - py * dx;
        // no `i64` enquanto cabe, que é quase sempre
        match c.checked_mul(c).and_then(|v| v.checked_mul(100)) {
            Some(v) => v / long,
            None => {
                let c = i128::from(c);
                i64::try_from(100 * c * c / i128::from(long)).unwrap_or(i64::MAX)
            }
        }
    };
    let tenths = square.unsigned_abs().isqrt();
    let face = tenths.saturating_sub(5 * u64::from(w.thickness.unsigned_abs()));
    face.min(u64::from(FAR - 1)) as u16
}

/// As células de lado `side`, de ponta a ponta, a até `reach` cm do muro.
fn cells(w: &Wall, reach: i32, (cols, rows): (i32, i32), side: i32) -> [i32; 4] {
    let room = reach + w.thickness / 2 + 1;
    let lo = |p: i32, q: i32| ((p.min(q) - room) / side).max(0);
    let hi = |p: i32, q: i32, last: i32| ((p.max(q) + room) / side).min(last);
    [
        lo(w.a.x(), w.b.x()),
        hi(w.a.x(), w.b.x(), cols - 1),
        lo(w.a.y(), w.b.y()),
        hi(w.a.y(), w.b.y(), rows - 1),
    ]
}

/// A folga de uma célula, em décimos de cm: no centro e, só no meio de um vão, no ponto dela com mais folga, que fica a `off`
/// cm do centro.
#[derive(Debug, Clone, Copy)]
struct Cell {
    mid: u16,
    best: u16,
    off: (i8, i8),
}

impl Cell {
    /// O que ela é para um corpo de raio `radius`.
    fn mark(&self, radius: i32) -> u8 {
        let tenths = |cm: i32| u16::try_from(10 * cm).unwrap_or(FAR - 1);
        match () {
            () if self.mid >= tenths(radius + MARGIN_CM) => OPEN,
            () if self.best >= tenths(radius) => TIGHT,
            () => SHUT,
        }
    }

    /// O maior raio que não a acha fechada.
    fn widest(&self) -> i32 {
        (i32::from(self.mid) / 10 - MARGIN_CM).max(i32::from(self.best) / 10)
    }
}

/// A grade da folga, boa para os corpos de raio até `reach`.
#[derive(Debug, Clone)]
pub(crate) struct Clear {
    cols: i32,
    side: i32,
    reach: i32,
    cells: Vec<Cell>,
}

impl Clear {
    fn new(walls: &[&Wall], (cols, rows): (i32, i32), side: i32, reach: i32) -> Self {
        let size = (cols, rows);
        let far = Cell {
            mid: FAR,
            best: 0,
            off: (0, 0),
        };
        let mut grid = vec![far; (cols * rows) as usize];
        // duas células a mais, para a vizinha de quem interessa também ter a folga dela
        let room = reach + MARGIN_CM + 2 * side;
        // os muros perto de cada quadrado do mapa: o meio de um vão só olha os dele
        let across = cols / BLOCK + 1;
        let mut near = vec![Vec::new(); (across * (rows / BLOCK + 1)) as usize];
        for &wall in walls {
            let [i0, i1, j0, j1] = cells(wall, room, size, side);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = (j * cols + i) as usize;
                    grid[k].mid = grid[k].mid.min(off(wall, center(k, cols, side)));
                }
            }
            let [i0, i1, j0, j1] = cells(wall, room + 2 * side, size, side);
            for j in j0 / BLOCK..=j1 / BLOCK {
                for i in i0 / BLOCK..=i1 / BLOCK {
                    near[(j * across + i) as usize].push(wall);
                }
            }
        }
        let mut out = Self {
            cols,
            side,
            reach,
            cells: grid,
        };
        for k in 0..out.cells.len() {
            if out.ridge(k, rows) {
                let (i, j) = ((k as i32) % cols / BLOCK, (k as i32) / cols / BLOCK);
                let (best, off) = out.best(k, &near[(j * across + i) as usize]);
                (out.cells[k].best, out.cells[k].off) = (best, off);
            }
        }
        out
    }

    /// A célula está no meio de um vão: numa das quatro direções, a folga cai para os dois lados.
    fn ridge(&self, k: usize, rows: i32) -> bool {
        let (i, j) = ((k as i32) % self.cols, (k as i32) / self.cols);
        let mid = self.cells[k].mid;
        if mid == FAR || i == 0 || j == 0 || i == self.cols - 1 || j == rows - 1 {
            return false;
        }
        let at =
            |di: i32, dj: i32| i32::from(self.cells[((j + dj) * self.cols + i + di) as usize].mid);
        [(1, 0), (0, 1), (1, 1), (1, -1)]
            .into_iter()
            .any(|(di, dj)| at(di, dj) + at(-di, -dj) + RIDGE * self.side <= 2 * i32::from(mid))
    }

    /// O ponto inteiro da célula com mais folga, e quanta.
    fn best(&self, k: usize, walls: &[&Wall]) -> (u16, (i8, i8)) {
        let c = center(k, self.cols, self.side);
        let limit = self.cells[k].mid.saturating_add(20 * self.side as u16);
        let near: Vec<&Wall> = { walls.iter().copied() }
            .filter(|w| off(w, c) <= limit)
            .collect();
        let room = |(x, y): (i32, i32)| {
            let p = (c.0 + x, c.1 + y);
            near.iter().map(|w| off(w, p)).min().unwrap_or(FAR)
        };
        let half = self.side / 2;
        let (mut at, mut most) = ((0, 0), self.cells[k].mid);
        for step in [3, 1] {
            loop {
                let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x * step, y * step)));
                let next = around
                    .map(|(x, y)| (at.0 + x, at.1 + y))
                    .filter(|q| (-half..half).contains(&q.0) && (-half..half).contains(&q.1))
                    .map(|q| (room(q), q))
                    .max_by_key(|n| n.0);
                match next {
                    Some((r, q)) if r > most => (most, at) = (r, q),
                    _ => break,
                }
            }
        }
        (most, (at.0 as i8, at.1 as i8))
    }

    /// O que cada célula é para um corpo de raio `radius`.
    fn marks(&self, radius: i32) -> Vec<u8> {
        self.cells.iter().map(|c| c.mark(radius)).collect()
    }

    /// O ponto por onde se passa na célula `k`, em cm: o centro, ou o de mais folga na apertada.
    fn at(&self, k: usize, mark: u8) -> (i32, i32) {
        let c = center(k, self.cols, self.side);
        if mark == TIGHT {
            let (x, y) = self.cells[k].off;
            (c.0 + i32::from(x), c.1 + i32::from(y))
        } else {
            c
        }
    }

    /// O mesmo, como ponto do motor.
    fn spot(&self, k: usize, mark: u8) -> Option<Point> {
        let (x, y) = self.at(k, mark);
        Point::new(x, y).ok()
    }

    /// Fecha as células em que o corpo encosta num círculo: `apart` cm é a distância entre os centros.
    fn stamp(&self, marks: &mut [u8], c: (i32, i32), apart: i32) {
        let mut shut = Vec::new();
        self.covered(marks, c, apart, |k| shut.push(k));
        for k in shut {
            marks[k] = SHUT;
        }
    }

    /// Chama `each` com cada célula em que o corpo encosta no círculo.
    fn covered(&self, marks: &[u8], c: (i32, i32), apart: i32, mut each: impl FnMut(usize)) {
        let rows = marks.len() as i32 / self.cols;
        let r = (apart + MARGIN_CM) / self.side + 2;
        let (ci, cj) = (c.0 / self.side, c.1 / self.side);
        for j in (cj - r).max(0)..=(cj + r).min(rows - 1) {
            for i in (ci - r).max(0)..=(ci + r).min(self.cols - 1) {
                let k = (j * self.cols + i) as usize;
                let q = self.at(k, marks[k]);
                let far = apart + if marks[k] == TIGHT { 0 } else { MARGIN_CM };
                let (dx, dy) = (i64::from(q.0 - c.0), i64::from(q.1 - c.1));
                if dx * dx + dy * dy < i64::from(far) * i64::from(far) {
                    each(k);
                }
            }
        }
    }
}

/// A grade da busca num tabuleiro: o terreno difícil, a altura do chão e a folga de cada célula. A folga se mede na primeira
/// busca, e de novo só para o primeiro corpo maior que os de antes.
#[derive(Debug, Clone)]
pub struct Tiles {
    cols: i32,
    rows: i32,
    /// O lado da célula.
    side: i32,
    hard: Vec<bool>,
    floor: Vec<i32>,
    /// Os muros por cima dos quais o enxame passa, pela ordem dos muros.
    low: Vec<bool>,
    /// Para quem contorna o muro baixo, e para quem passa por cima.
    clear: [RefCell<Option<Rc<Clear>>>; 2],
}

impl Tiles {
    /// A grade do tabuleiro `field`, num mapa de `w` por `h` cm.
    pub fn new(field: Field<'_>, size: (i32, i32)) -> Self {
        Self::with_side(field, size, CELL_CM)
    }

    /// Só o lado da célula, para quem ainda não precisa da grade.
    pub(crate) fn bare(side: i32) -> Self {
        let empty = Field {
            walls: &[],
            difficult: &[],
            ground: None,
        };
        Self::with_side(empty, (0, 0), side)
    }

    /// A grade com células de lado `side`.
    pub(crate) fn with_side(field: Field<'_>, (w, h): (i32, i32), side: i32) -> Self {
        let count = |cm: i32| (cm.max(1) + side - 1) / side;
        let (cols, rows) = (count(w), count(h));
        // só as células dentro da caixa de cada polígono fazem a conta
        let mut hard = vec![false; (cols * rows) as usize];
        for poly in field.difficult {
            let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
                poly.iter().map(|p| p.x()).min(),
                poly.iter().map(|p| p.x()).max(),
                poly.iter().map(|p| p.y()).min(),
                poly.iter().map(|p| p.y()).max(),
            ) else {
                continue;
            };
            for j in (y0 / side).max(0)..=(y1 / side).min(rows - 1) {
                for i in (x0 / side).max(0)..=(x1 / side).min(cols - 1) {
                    let k = (j * cols + i) as usize;
                    let (x, y) = center(k, cols, side);
                    if Point::new(x, y).is_ok_and(|p| point_in_polygon(p, poly)) {
                        hard[k] = true;
                    }
                }
            }
        }
        // baixo é o que tem o topo até [`LOW_CM`] do chão, nas pontas e no meio
        let floor_at = |q: Point| field.ground.map_or(0, |g| g.floor_at(q));
        let is_low = |w: &Wall| {
            w.heights().is_some_and(|(_, top)| {
                let (a, b) = (w.a, w.b);
                let mid = Point::new(i32::midpoint(a.x(), b.x()), i32::midpoint(a.y(), b.y()));
                let ends = [Some(a), Some(b), mid.ok()].into_iter().flatten();
                top - ends.map(floor_at).min().unwrap_or(0) <= LOW_CM
            })
        };
        Self {
            cols,
            rows,
            side,
            hard,
            floor: { field.ground }.map_or_else(Vec::new, |g| g.floor_grid(side, cols, rows)),
            low: field.walls.iter().map(is_low).collect(),
            clear: Default::default(),
        }
    }

    fn clear(&self, walls: &[Wall], body: Walker) -> Rc<Clear> {
        let slot = &self.clear[usize::from(body.over)];
        if let Some(c) = slot.borrow().as_ref().filter(|c| c.reach >= body.radius) {
            return Rc::clone(c);
        }
        let barring: Vec<&Wall> = { walls.iter().zip(&self.low) }
            .filter(|&(_, &low)| !(body.over && low))
            .map(|(w, _)| w)
            .collect();
        let new = Rc::new(Clear::new(
            &barring,
            (self.cols, self.rows),
            self.side,
            body.radius,
        ));
        *slot.borrow_mut() = Some(Rc::clone(&new));
        new
    }

    /// O passo de uma célula à do lado e à da diagonal, em cm.
    fn paces(&self) -> (u32, u32) {
        let side = self.side as u32;
        (side, 14 * side / 10)
    }

    /// O centro da célula `k`.
    fn middle(&self, k: usize) -> Option<Point> {
        middle(k, self.cols, self.side)
    }

    fn cell_of(&self, p: Point) -> usize {
        let i = (p.x() / self.side).clamp(0, self.cols - 1);
        let j = (p.y() / self.side).clamp(0, self.rows - 1);
        (j * self.cols + i) as usize
    }
}

/// O corpo de quem anda.
#[derive(Debug, Clone, Copy)]
pub struct Walker {
    /// O raio com que passa.
    pub radius: i32,
    /// O degrau que sobe e o que desce.
    pub steps: Steps,
    /// Em quantas pernas, para o custo da subida.
    pub support: Support,
    /// Passa por cima do muro baixo, como o enxame; sem isto, o contorna.
    pub over: bool,
}

/// O que o motor recusou no caminho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// O muro ou a peça.
    Path(PathRefusal),
    /// O degrau, a descida ou o paredão.
    Climb(ClimbRefusal),
}

/// A ponta do caminho: de onde a peça sai, ou aonde chega.
#[derive(Debug, Clone, Copy)]
enum End {
    From,
    To,
}

/// Uma peça a andar num tabuleiro.
#[derive(Debug, Clone, Copy)]
pub struct Walk<'a> {
    /// A grade, feita deste mesmo `field`.
    pub tiles: &'a Tiles,
    /// Os muros, o terreno difícil e o chão.
    pub field: Field<'a>,
    /// As peças que barram, nos lugares delas.
    pub tokens: &'a [Shape],
    /// O corpo de quem anda.
    pub body: Walker,
}

impl Walk<'_> {
    /// O motor no caminho: os muros, as peças e, com chão, a subida. Devolve o custo do Tick e a parte dele que é subida, em
    /// milésimos de centímetro; a descida pela rampa devolve passo (R78).
    pub fn check(&self, points: &[Point]) -> Result<(u64, u64), Refusal> {
        let cost = self.passes(points).map_err(Refusal::Path)?;
        let Some(g) = self.field.ground else {
            return Ok((cost, 0));
        };
        g.check_climb(self.body.steps, points)
            .map_err(Refusal::Climb)?;
        let climb = g.climb_cost(self.body.support, points);
        let cost = cost
            .saturating_add(climb)
            .saturating_sub(g.descent_gain(points));
        Ok((cost, climb))
    }

    /// Os muros e as peças no caminho, e o que ele custa no plano.
    pub fn passes(&self, points: &[Point]) -> Result<u64, PathRefusal> {
        self.passes_at(self.body.radius, points)
    }

    fn passes_at(&self, radius: i32, points: &[Point]) -> Result<u64, PathRefusal> {
        let mut total: u64 = 0;
        for (n, leg) in (0_u32..).zip(points.windows(2)) {
            let (at, near) = self.near(radius, (leg[0], leg[1]));
            let blocked = |i: usize| PathRefusal::Blocked {
                segment: n,
                by: Blocker::Wall(at.get(i).copied().unwrap_or(u32::MAX)),
            };
            let walls: &[Wall] = if self.body.over { &[] } else { &near };
            let plain = check_path(radius, leg, walls, self.tokens, self.field.difficult);
            let cost = plain.map_err(|e| match e {
                PathRefusal::Blocked { by, .. } => match by {
                    Blocker::Wall(i) => blocked(i as usize),
                    by @ Blocker::Token(_) => PathRefusal::Blocked { segment: n, by },
                },
                e @ PathRefusal::Overflow => e,
            })?;
            total = total.checked_add(cost).ok_or(PathRefusal::Overflow)?;
            if self.body.over && !near.is_empty() {
                let ends = (leg[0], leg[1]);
                let over = over_walls(radius, ends, &near, self.field.ground);
                if over.stop.is_some() {
                    // o que barra sozinho; sem nenhum, é a fila deles, e vale o primeiro em que ela encosta
                    let alone = |w: &Wall| {
                        let one = std::slice::from_ref(w);
                        over_walls(radius, ends, one, self.field.ground)
                            .stop
                            .is_some()
                    };
                    let hit = |w: &Wall| {
                        check_path(radius, leg, std::slice::from_ref(w), &[], &[]).is_err()
                    };
                    let who = { near.iter().position(alone) }.or_else(|| near.iter().position(hit));
                    return Err(blocked(who.unwrap_or(0)));
                }
                let climbs = over.climbs.iter().map(|c| c.1);
                total = total.saturating_add(climbs.fold(0, u64::saturating_add));
            }
        }
        Ok(total)
    }

    /// Os muros que o trecho pode tocar, pela caixa dele, e o lugar de cada um na lista inteira.
    fn near(&self, radius: i32, ends: (Point, Point)) -> (Vec<u32>, Vec<Wall>) {
        walls_near(self.field.walls, radius, ends)
    }

    /// O corpo de raio `radius`, parado em `q`, fica por cima de um muro baixo.
    fn on_low(&self, radius: i32, q: Point) -> bool {
        let (at, near) = self.near(radius, (q, q));
        at.iter().zip(&near).any(|(&i, w)| {
            self.tiles.low.get(i as usize) == Some(&true)
                && check_path(radius, &[q, q], std::slice::from_ref(w), &[], &[]).is_err()
        })
    }

    /// O caminho de `start` a `goal`, esticado com `slack` cm de folga, ou nada, se a busca não acha. Quem o usa ainda o confere:
    /// o último que se achou volta mesmo que o motor o recuse, para se dizer o que barra.
    pub fn find(&self, start: Point, goal: Point, slack: i32) -> Option<Vec<Point>> {
        let clear = self.tiles.clear(self.field.walls, self.body);
        let mut marks = self.marks(&clear);
        let mut from = self.beside(&clear, &marks, (start, End::From));
        let mut to = self.beside(&clear, &marks, (goal, End::To));
        let mut found = None;
        for _ in 0..RETRIES {
            let far = if to.len() > 1 { 2 * NEAR_CM } else { 0 };
            let Some(cells) =
                self.search(&marks, &from, (goal, far), &|k| to.iter().any(|t| t.0 == k))
            else {
                // o centro da célula da ponta pode estar do outro lado de um degrau, de onde não se chega ao resto
                let center = |list: &[(usize, u32)]| {
                    let k = list.first()?.0;
                    clear.spot(k, marks[k])
                };
                let first = [start, center(&from).unwrap_or(start)];
                let last = [center(&to).unwrap_or(goal), goal];
                let out = self.step_off(&clear, &marks, (&mut from, first), End::From);
                let into = self.step_off(&clear, &marks, (&mut to, last), End::To);
                if out || into {
                    continue;
                }
                break;
            };
            // a célula da peça e a do destino, com folga, dão lugar ao ponto exato
            let first = usize::from(from.len() == 1);
            let last = cells.len() - usize::from(to.len() == 1);
            let inner = cells.get(first..last).unwrap_or_default();
            let spots = { inner.iter() }.filter_map(|&k| Some((k, clear.spot(k, marks[k])?)));
            // o enxame não dobra por cima do muro baixo
            let spots = spots
                .filter(|&(_, q)| !self.body.over || !self.on_low(self.body.radius + slack, q));
            let (ks, mut raw): (Vec<usize>, Vec<Point>) = spots.unzip();
            raw.insert(0, start);
            raw.push(goal);
            // a busca confere a subida entre os centros: à beira de uma rampa, do centro ao ponto exato pode haver um degrau
            let first = [start, raw[1]];
            let last = [raw[raw.len() - 2], goal];
            let out = self.step_off(&clear, &marks, (&mut from, first), End::From);
            let into = self.step_off(&clear, &marks, (&mut to, last), End::To);
            if out || into {
                continue;
            }
            let draw = |raw: &[Point]| {
                let line = self.stretched(raw, slack);
                // sem rota com a folga, vale a sem ela
                if slack > 0 && self.check(&line).is_err() {
                    return self.stretched(raw, 0);
                }
                line
            };
            let mut line = draw(&raw);
            let mut fits = self.passes(&line).is_ok();
            if !fits && let Some(square) = self.squared(&raw) {
                line = draw(&square);
                fits = self.passes(&line).is_ok();
            }
            found = Some(line);
            if fits {
                break;
            }
            // a passagem justa que o motor não aceita sai da busca; sem nenhuma, a recusa dele é a resposta
            let mut again = false;
            for (n, leg) in raw.windows(2).enumerate() {
                if self.passes(leg).is_err() {
                    for &k in [n.checked_sub(1).and_then(|n| ks.get(n)), ks.get(n)]
                        .into_iter()
                        .flatten()
                    {
                        again |= marks[k] == TIGHT;
                        marks[k] = if marks[k] == TIGHT { SHUT } else { marks[k] };
                    }
                }
            }
            if !again {
                break;
            }
        }
        found
    }

    /// Se a peça vai em reta de `start` até ficar a `far` cm de `goal`, de centro a centro, com nada dali até lá. As peças do
    /// passeio não contam a que está em `goal`.
    pub fn straight(&self, start: Point, goal: Point, far: i32) -> bool {
        let full = length(&[start, goal]);
        let walked = full.saturating_sub(1000 * u64::from(far.unsigned_abs()));
        // o centímetro mais perto: cortar para baixo endireitaria a reta que entra de leve num muro
        let (w, f) = (i128::from(walked), i128::from(full.max(1)));
        let on = |p: i32, q: i32| {
            let d = i128::from(q) - i128::from(p);
            i32::try_from(i128::from(p) + (2 * d * w + f).div_euclid(2 * f)).unwrap_or(q)
        };
        let Ok(stop) = Point::new(on(start.x(), goal.x()), on(start.y(), goal.y())) else {
            return false;
        };
        self.check(&[start, stop]).is_ok() && self.sees(stop, goal)
    }

    /// A linha entre os dois pontos está livre de muro alto e de degrau.
    fn sees(&self, from: Point, goal: Point) -> bool {
        chase::in_line(self.body.steps, self.field, None, (from, goal))
    }

    /// O lugar mais barato de alcançar a partir de `start`, de `touch` a `far` cm de `goal`, de centro a centro, com nada entre os
    /// dois e em que `free` deixa parar.
    pub fn close_to(
        &self,
        start: Point,
        goal: Point,
        (touch, far): (i32, i32),
        free: &dyn Fn(Point) -> bool,
    ) -> Option<Point> {
        let far = far.max(touch + self.tiles.side + self.tiles.side / 2);
        let ring = {
            let square = |cm: i32| i64::from(cm) * i64::from(cm);
            square(touch)..=square(far)
        };
        let clear = self.tiles.clear(self.field.walls, self.body);
        let marks = self.marks(&clear);
        let from = self.beside(&clear, &marks, (start, End::From));
        let accept = |k: usize| {
            marks[k] != SHUT
                && clear.spot(k, marks[k]).is_some_and(|q| {
                    ring.contains(&dist2(q, goal)) && free(q) && self.sees(q, goal)
                })
        };
        let found = self.search(&marks, &from, (goal, far), &accept)?;
        let &k = found.last()?;
        clear.spot(k, marks[k])
    }

    /// O que cada célula é para este corpo, com as peças no lugar delas.
    fn marks(&self, clear: &Clear) -> Vec<u8> {
        let mut marks = clear.marks(self.body.radius);
        for t in self.tokens {
            let (c, _) = t.axis();
            clear.stamp(&mut marks, (c.x(), c.y()), self.body.radius + t.radius());
        }
        marks
    }

    /// As células por onde a busca sai de um ponto, ou chega a ele, com o custo até o centro de cada uma: a dele, se tem
    /// folga; com a peça encostada em algo, as livres em volta a que o motor a deixa ir em linha reta.
    fn beside(&self, clear: &Clear, marks: &[u8], at: (Point, End)) -> Vec<(usize, u32)> {
        let k = self.tiles.cell_of(at.0);
        if marks[k] == OPEN {
            return vec![(k, 0)];
        }
        self.around_point(clear, &|k| marks[k], at)
    }

    /// Se um degrau separa a ponta do caminho da única célula dela, pelo trecho `leg`, troca-a pelas de em volta. Diz se trocou.
    fn step_off(
        &self,
        clear: &Clear,
        marks: &[u8],
        (list, leg): (&mut Vec<(usize, u32)>, [Point; 2]),
        end: End,
    ) -> bool {
        if list.len() != 1 || !matches!(self.check(&leg), Err(Refusal::Climb(_))) {
            return false;
        }
        let at = match end {
            End::From => leg[0],
            End::To => leg[1],
        };
        let near = self.around_point(clear, &|k| marks[k], (at, end));
        if near.len() > 1 {
            *list = near;
            return true;
        }
        false
    }

    /// As células em volta de um ponto a que o motor deixa a peça ir dele, ou de que a deixa chegar a ele, em linha reta. Se um
    /// degrau o separa de todas, valem as que só ele separa: a recusa do motor diz o que barra.
    fn around_point(
        &self,
        clear: &Clear,
        mark: &dyn Fn(usize) -> u8,
        (at, end): (Point, End),
    ) -> Vec<(usize, u32)> {
        let k = self.tiles.cell_of(at);
        let (i, j) = ((k as i32) % self.tiles.cols, (k as i32) / self.tiles.cols);
        let n = (NEAR_CM + self.tiles.side - 1) / self.tiles.side;
        let around = |n: i32| (-n..=n).flat_map(move |y| (-n..=n).map(move |x| (i + x, j + y)));
        let free = |(i, j): (i32, i32), climb: bool| {
            let inside = (0..self.tiles.cols).contains(&i) && (0..self.tiles.rows).contains(&j);
            let m = inside.then_some((j * self.tiles.cols + i) as usize)?;
            let spot = clear.spot(m, mark(m)).filter(|_| mark(m) != SHUT)?;
            let leg = match end {
                End::From => [at, spot],
                End::To => [spot, at],
            };
            self.passes(&leg).ok()?;
            if climb && let Some(g) = self.field.ground {
                g.check_climb(self.body.steps, &leg).ok()?;
            }
            Some((m, (length(&[at, spot]) / 1000) as u32))
        };
        [(n, true), (2 * n, true), (n, false), (2 * n, false)]
            .into_iter()
            .map(|(n, climb)| {
                let cells = around(n).filter_map(|c| free(c, climb));
                cells.collect::<Vec<_>>()
            })
            .find(|l| !l.is_empty())
            .unwrap_or_default()
    }

    /// A* em 8 direções (sem cortar quina), com o passo em dobro na célula de terreno difícil. Com chão, o passo
    /// entre células de alturas diferentes só vale se o motor aceita subir ou descer ali (`check_climb` entre os
    /// centros), e a subida soma `k` vezes o que sobe.
    ///
    /// Sai das células `from_cells`, cada uma com o que custa chegar a ela, e acaba na primeira que `there` aceita, a até `far`
    /// cm de `goal`.
    fn search(
        &self,
        marks: &[u8],
        from_cells: &[(usize, u32)],
        (goal, far): (Point, i32),
        there: &dyn Fn(usize) -> bool,
    ) -> Option<Vec<usize>> {
        let g = self.tiles.cell_of(goal);
        let open = |k: usize| marks[k] != SHUT;
        let cols = self.tiles.cols;
        let (gi, gj) = ((g as i32) % cols, (g as i32) / cols);
        let (long, slant) = self.tiles.paces();
        let h = |k: usize| {
            let (i, j) = ((k as i32) % cols, (k as i32) / cols);
            let (dx, dy) = ((i - gi).unsigned_abs(), (j - gj).unsigned_abs());
            // no pior rumo, cada 10 cm da grade custam 10,8
            (long * dx.max(dy) + (slant - long) * dx.min(dy))
                .saturating_sub(11 * far as u32 / 10 + slant * u32::from(far > 0))
        };
        let n = marks.len();
        let mut cost = vec![u32::MAX; n];
        let mut from = vec![u32::MAX; n];
        let mut heap = BinaryHeap::new();
        for &(s, c) in from_cells {
            cost[s] = c;
            from[s] = s as u32;
            heap.push(Reverse((c + h(s), s)));
        }
        while let Some(Reverse((f, k))) = heap.pop() {
            // já se achou um caminho melhor até ela
            if f > cost[k].saturating_add(h(k)) {
                continue;
            }
            if there(k) {
                let mut out = vec![k];
                let mut c = k;
                while from[c] as usize != c {
                    c = from[c] as usize;
                    out.push(c);
                }
                out.reverse();
                return Some(out);
            }
            let (i, j) = ((k as i32) % cols, (k as i32) / cols);
            for (di, dj) in AROUND {
                let (ni, nj) = (i + di, j + dj);
                if ni < 0 || nj < 0 || ni >= cols || nj >= self.tiles.rows {
                    continue;
                }
                let m = (nj * cols + ni) as usize;
                if !open(m) {
                    continue;
                }
                let diagonal = di != 0 && dj != 0;
                let sides = [(j * cols + ni) as usize, (nj * cols + i) as usize];
                if diagonal && !sides.into_iter().all(open) {
                    continue;
                }
                let c = cost[k].saturating_add(self.toll(marks, (k, m), diagonal));
                if c >= cost[m] {
                    continue;
                }
                // a conta do degrau é cara: só para o passo que melhora o caminho
                if let Some(g) = self.field.ground
                    && self.uneven((k, m), diagonal.then_some(sides))
                {
                    let ends = (self.tiles.middle(k), self.tiles.middle(m));
                    let (Some(a), Some(b)) = ends else { continue };
                    if g.check_climb(self.body.steps, &[a, b]).is_err() {
                        continue;
                    }
                }
                cost[m] = c;
                from[m] = k as u32;
                heap.push(Reverse((c + h(m), m)));
            }
        }
        None
    }

    /// O que custa ir da célula `k` à vizinha `m`, em cm de passo: o dobro no terreno difícil, e a subida.
    fn toll(&self, marks: &[u8], (k, m): (usize, usize), diagonal: bool) -> u32 {
        let (long, slant) = self.tiles.paces();
        let mut step = if diagonal { slant } else { long };
        if self.tiles.hard[m] {
            step *= 2;
        }
        // a passagem justa só compensa se poupa uma volta
        if marks[m] == TIGHT {
            step += step / 2;
        }
        if self.field.ground.is_some() {
            // o passo da grade é 1 por cm; a subida, k por cm (em meios)
            let ends = (self.tiles.floor[k], self.tiles.floor[m]);
            let seen = ends.0 != chase::BLANK && ends.1 != chase::BLANK;
            let rise = if seen { (ends.1 - ends.0).max(0) } else { 0 } as u64;
            step = step.saturating_add((rise * self.body.support.climb_halves() / 2) as u32);
        }
        step
    }

    /// Se pode haver um degrau entre as duas células: as alturas são outras ou, na diagonal, a de uma das duas do lado, que pode ser a
    /// quina de um estrado.
    fn uneven(&self, (k, m): (usize, usize), sides: Option<[usize; 2]>) -> bool {
        let floor = &self.tiles.floor;
        floor[m] != floor[k] || sides.is_some_and(|s| s.into_iter().any(|q| floor[q] != floor[k]))
    }

    /// O caminho da grade com cada trecho que o motor recusa trocado por dois em ângulo reto, se assim a peça passa: no vão da
    /// largura exata dela, só se entra de frente. Nada, se algum continua recusado.
    fn squared(&self, raw: &[Point]) -> Option<Vec<Point>> {
        let mut out = vec![*raw.first()?];
        for leg in raw.windows(2) {
            let (a, b) = (leg[0], leg[1]);
            if self.passes(leg).is_err() {
                let corners = [(b.x(), a.y()), (a.x(), b.y())];
                let turn = corners
                    .into_iter()
                    .filter_map(|(x, y)| Point::new(x, y).ok());
                let pass = |&q: &Point| self.passes(&[a, q, b]).is_ok();
                out.push({ turn }.find(pass)?);
            }
            out.push(b);
        }
        Some(out)
    }

    /// Estica o caminho da grade: de cada ponto fixo, segue o mais longe que o motor aceita em linha reta, com `slack`
    /// cm de folga, sem custar mais que os trechos que o atalho troca. Por um lugar justo demais para a folga (um vão da
    /// largura da peça, ou a saída de onde ela encosta num muro), o atalho passa sem ela, e acaba onde a folga volta.
    fn stretched(&self, raw: &[Point], slack: i32) -> Vec<Point> {
        if raw.len() <= 2 {
            return raw.to_vec();
        }
        // O custo acumulado pelos trechos da grade (um trecho que o motor recusa pesa muito).
        let mut acc = Vec::with_capacity(raw.len());
        acc.push(0_u64);
        // e quantos trechos da grade não têm a folga: o atalho que só troca desses também não precisa dela
        let mut tight = vec![0_usize];
        let wide = self.body.radius + slack;
        let loose = |line: &[Point]| slack == 0 || self.passes_at(wide, line).is_ok();
        for pair in raw.windows(2) {
            tight.push(tight[tight.len() - 1] + usize::from(!loose(pair)));
            let c = self.check(pair).map_or(u64::MAX / 4, |c| c.0);
            acc.push(acc[acc.len() - 1].saturating_add(c));
        }
        let fits = |a: usize, b: usize| {
            let line = [raw[a], raw[b]];
            self.check(&line).is_ok_and(|c| c.0 <= acc[b] - acc[a])
                && (tight[b] - tight[a] == b - a || loose(&line))
        };
        let mut out = vec![raw[0]];
        let mut anchor = 0;
        for k in 2..raw.len() {
            if !fits(anchor, k) {
                out.push(raw[k - 1]);
                anchor = k - 1;
            }
        }
        out.push(raw[raw.len() - 1]);
        out
    }
}
