//! Os lugares em que quem cai do alto pode parar (ADR 0024, seção 6), para muitas peças caindo juntas.
//!
//! São os pontos de 5 em 5 cm do mapa. O que barra uma peça parada em cada um (muro, objeto, peça de pé) se conta uma vez por raio, por
//! quadros, só onde alguém procura, e a peça que para muda só os pontos perto dela.

use crate::geometry::{Point, Shape};
use crate::path::{Wall, check_path};

/// De quanto em quanto são os pontos, em cm.
const CELL: i32 = 5;
/// Quantos pontos tem o lado de um quadro.
const SIDE: i32 = 64;
/// Quantos passos vai a procura, no máximo, para cada lado. Quem vai mais longe anda de passo maior.
const STEPS: i32 = 60;

/// Quantos pontos as peças de um evento olham com a conta toda. Cabem umas dez sem lugar nenhum, e centenas com lugar perto; depois, cada uma só olha os mais perto
/// ([`LATE`]), e fica com o primeiro em que não há muro nem objeto.
const LOOKS: u32 = 300_000;
/// Quantos pontos olha quem cai depois disso.
const LATE: u32 = 300;

/// O que barra em cada ponto de um quadro.
struct Tile {
    /// Muro ou objeto.
    shut: Vec<bool>,
    /// Quantas peças de pé.
    over: Vec<u16>,
}

fn slot(i: i32, j: i32) -> usize {
    usize::try_from(i * SIDE + j).unwrap_or(usize::MAX)
}

/// O que há no chão: os muros, os contornos dos objetos e as peças de pé, com o número.
pub(super) struct Floor<'a> {
    pub(super) walls: &'a [Wall],
    pub(super) solids: Vec<&'a [Point]>,
}

/// Os pontos, para as peças que caem de um evento.
pub(super) struct Lots {
    /// Os passos da procura, do mais perto ao mais longe: o quadrado da distância e os dois passos, num número só.
    steps: Vec<u64>,
    /// Por quem o grupo vê ou não (os muros mudam), pelo raio e pelo quadro.
    tiles: Vec<((bool, i32, i32, i32), Tile)>,
    standing: Vec<(u32, Shape)>,
    /// Quantos pontos ainda se olham.
    left: u32,
}

/// Os índices dos pontos a até `far` cm de `at`, do quadro que começa em `from`, numa direção.
fn close((low, high): (i32, i32), far: i32, from: i32) -> std::ops::Range<i32> {
    let first = (low - far).div_euclid(CELL) - from * SIDE;
    let last = (high + far).div_euclid(CELL) + 1 - from * SIDE;
    first.clamp(0, SIDE)..(last + 1).clamp(0, SIDE)
}

impl Tile {
    /// Chama `mark` nos pontos do quadro `(x, y)` em que a peça de raio `radius` invade a forma `s`.
    fn each((x, y): (i32, i32), radius: i32, s: Shape, mut mark: impl FnMut(usize)) {
        let (a, b) = s.axis();
        let far = radius + s.radius();
        let span = |p: i32, q: i32| (p.min(q), p.max(q));
        for i in close(span(a.x(), b.x()), far, x) {
            for j in close(span(a.y(), b.y()), far, y) {
                let over = at((x, y), (i, j)).is_some_and(|q| {
                    let d = |p: i32, q: i32| i64::from(p - q).pow(2);
                    if a == b {
                        d(q.x(), a.x()) + d(q.y(), a.y()) < i64::from(far).pow(2)
                    } else {
                        check_path(radius, &[q, q], &[], &[s], &[]).is_err()
                    }
                });
                if over {
                    mark(slot(i, j));
                }
            }
        }
    }

    fn new(tile: (i32, i32), radius: i32, floor: &Floor<'_>, standing: &[(u32, Shape)]) -> Self {
        let n = slot(SIDE, 0);
        let (mut shut, mut over) = (vec![false; n], vec![0; n]);
        let span = |p: i32, q: i32| (p.min(q), p.max(q));
        for w in floor.walls {
            let (a, b, far) = (w.a(), w.b(), radius + w.thickness());
            for i in close(span(a.x(), b.x()), far, tile.0) {
                for j in close(span(a.y(), b.y()), far, tile.1) {
                    let Some(s) = shut.get_mut(slot(i, j)).filter(|s| !**s) else {
                        continue;
                    };
                    let wall = std::slice::from_ref(w);
                    let free = |q: Point| check_path(radius, &[q, q], wall, &[], &[]).is_ok();
                    *s = !at(tile, (i, j)).is_some_and(free);
                }
            }
        }
        for outline in &floor.solids {
            let (x, y) = (outline.iter().map(|q| q.x()), outline.iter().map(|q| q.y()));
            let x = (x.clone().min().unwrap_or(0), x.max().unwrap_or(0));
            let y = (y.clone().min().unwrap_or(0), y.max().unwrap_or(0));
            for i in close(x, 0, tile.0) {
                for j in close(y, 0, tile.1) {
                    if let Some(s) = shut.get_mut(slot(i, j)).filter(|s| !**s) {
                        *s = at(tile, (i, j)).is_some_and(|q| crate::map::covers(outline, q));
                    }
                }
            }
        }
        for &(_, s) in standing {
            Self::each(tile, radius, s, |k| {
                over.get_mut(k).into_iter().for_each(|n| *n += 1);
            });
        }
        Self { shut, over }
    }
}

/// O ponto `(i, j)` do quadro `tile`.
fn at(tile: (i32, i32), (i, j): (i32, i32)) -> Option<Point> {
    Point::new((tile.0 * SIDE + i) * CELL, (tile.1 * SIDE + j) * CELL).ok()
}

/// De quanto em quanto vai a procura até `reach`, em cm.
fn step(reach: i32) -> i32 {
    CELL * ((reach - 1) / (CELL * STEPS) + 1)
}

impl Lots {
    /// `standing` são as bases das peças de pé que estão no chão, com o número.
    pub(super) fn new(standing: Vec<(u32, Shape)>) -> Self {
        let mut steps = Vec::new();
        for i in -STEPS..=STEPS {
            for j in -STEPS..=STEPS {
                let d = i * i + j * j;
                if d <= STEPS * STEPS {
                    let parts = [d, i + STEPS, j + STEPS];
                    let packed = |n: u64, v: &i32| n << 16 | u64::from(v.unsigned_abs());
                    steps.push(parts.iter().fold(0, packed));
                }
            }
        }
        steps.sort_unstable();
        Self {
            steps,
            tiles: Vec::new(),
            standing,
            left: LOOKS,
        }
    }

    /// Já se olharam pontos demais neste evento: a procura é a curta.
    pub(super) fn is_late(&self) -> bool {
        self.left == 0
    }

    /// A peça `id` passa a estar de pé em `s`, ou sai do chão.
    pub(super) fn put(&mut self, id: u32, s: Option<Shape>) {
        let old = self.standing.iter().position(|o| o.0 == id);
        let old = old.map(|k| self.standing.swap_remove(k).1);
        self.standing.extend(s.map(|s| (id, s)));
        for &mut ((_, radius, x, y), ref mut tile) in &mut self.tiles {
            for (s, more) in [(old, false), (s, true)] {
                let Some(s) = s else { continue };
                Tile::each((x, y), radius, s, |k| {
                    if let Some(n) = tile.over.get_mut(k) {
                        *n = if more { *n + 1 } else { n.saturating_sub(1) };
                    }
                });
            }
        }
    }

    /// Os pontos livres de muro e de objeto de `past` a `reach` cm de `from`, do mais perto ao mais longe, para a peça de raio `radius`, e se alguém de
    /// pé está ali. Para no primeiro em que `found` dá `true`.
    pub(super) fn find(
        &mut self,
        floor: &Floor<'_>,
        (from, radius, blind): (Point, i32, bool),
        (past, reach): (i32, i32),
        mut found: impl FnMut(Point, bool) -> bool,
    ) {
        let step = step(reach);
        let middle = |v: i32| (v + step / 2).div_euclid(step) * (step / CELL);
        let (x, y) = (middle(from.x()), middle(from.y()));
        let wide = reach / CELL + 1;
        let tile = |v: i32| v.div_euclid(SIDE);
        let (left, top) = (tile(x - wide), tile(y - wide));
        let (right, bottom) = (tile(x + wide), tile(y + wide));
        for i in left..=right {
            for j in top..=bottom {
                let standing = &self.standing;
                let key = (blind, radius, i, j);
                if !self.tiles.iter().any(|t| t.0 == key) {
                    let new = Tile::new((i, j), radius, floor, standing);
                    self.tiles.push((key, new));
                }
            }
        }
        let mut tiles: Vec<&Tile> = Vec::new();
        for i in left..=right {
            for j in top..=bottom {
                let found = self.tiles.iter().find(|t| t.0 == (blind, radius, i, j));
                tiles.extend(found.map(|t| &t.1));
            }
        }
        let high = bottom - top + 1;
        let (near, far) = (past / step, reach / step);
        let mut looks = if self.left == 0 { LATE } else { self.left };
        let late = self.left == 0;
        for &packed in &self.steps {
            let part = |k: u32| i32::try_from(packed >> (16 * k) & 0xffff).unwrap_or(0);
            let (d, i, j) = (part(2), part(1) - STEPS, part(0) - STEPS);
            if d > far * far {
                break;
            }
            if past > 0 && d <= near * near {
                continue;
            }
            let (i, j) = (x + i * (step / CELL), y + j * (step / CELL));
            let (ti, tj) = (tile(i), tile(j));
            let t = usize::try_from((ti - left) * high + tj - top).ok();
            let Some(t) = t.and_then(|t| tiles.get(t)) else {
                continue;
            };
            let (pi, pj) = (i - ti * SIDE, j - tj * SIDE);
            let k = slot(pi, pj);
            if t.shut.get(k) != Some(&false) {
                continue;
            }
            let Some(q) = at((ti, tj), (pi, pj)) else {
                continue;
            };
            looks -= 1;
            if found(q, t.over.get(k) != Some(&0)) || looks == 0 {
                break;
            }
        }
        self.left = if late { 0 } else { looks };
    }
}
