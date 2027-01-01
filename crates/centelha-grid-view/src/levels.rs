//! Os níveis de qualquer forma, no desenho (tarefa 175): o polígono que não é um retângulo reto, e a rampa na diagonal ou mais
//! curta que o piso dela.
//!
//! O mapa vira faixas entre duas alturas `y` em que nenhuma borda começa, acaba nem cruza outra. Em cada faixa as bordas vão da
//! esquerda para a direita, e entre duas delas vale um piso só: o último da lista, como no motor (CB10). Cada pedaço é um
//! trapézio, e eles não se cobrem. A conta é em centímetros, como no mapa.

use centelha_grid::ground::Slope as GroundSlope;
use centelha_grid::map::{Map, RegionKind};

use crate::scene::{Ledge, Region, Slope};

type Spot = (f64, f64);

/// Menos que isto, em cm, é a mesma medida.
const TINY: f64 = 1e-6;
/// O trabalho máximo: pares de bordas, e faixas vezes bordas. Um mapa além disto fica com as caixas, para a tela não parar.
const MOST_PAIRS: usize = 2_000_000;
const MOST_STEPS: usize = 20_000_000;

struct Level {
    points: Vec<Spot>,
    slope: GroundSlope,
}

/// Uma borda, de cima para baixo no desenho do mapa (`a.1 <= b.1`).
#[derive(Clone, Copy)]
struct Line {
    a: Spot,
    b: Spot,
    /// O piso de que ela é borda. `None`: a linha em que uma rampa começa ou acaba, no meio do piso.
    of: Option<usize>,
}

impl Line {
    fn new(a: Spot, b: Spot, of: Option<usize>) -> Self {
        let (a, b) = if a.1 <= b.1 { (a, b) } else { (b, a) };
        Self { a, b, of }
    }

    fn level(&self) -> bool {
        self.b.1 - self.a.1 < TINY
    }

    fn x_at(&self, y: f64) -> f64 {
        self.a.0 + (self.b.0 - self.a.0) * (y - self.a.1) / (self.b.1 - self.a.1)
    }
}

/// O pedaço da rampa: antes do começo, nela ou depois do fim. O piso plano é sempre [`Part::On`].
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Before,
    On,
    After,
}

/// Um trapézio que ainda pode crescer para baixo: as bordas dele, o piso, e de onde até onde.
#[derive(Clone, Copy)]
struct Cell {
    sides: (usize, usize),
    owner: (usize, Part),
    from: f64,
    to: f64,
}

/// Se o desenho de sempre, de caixas, serve: todo piso é um retângulo reto, e toda rampa vai de um lado ao outro do dela.
pub(crate) fn all_square(map: &Map) -> bool {
    map.regions()
        .iter()
        .filter(|r| r.kind() == RegionKind::Floor)
        .all(|r| {
            let p: Vec<(i32, i32)> = r.points().iter().map(|p| (p.x(), p.y())).collect();
            let &[a, b, c, d] = p.as_slice() else {
                return false;
            };
            let square = (a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && d.0 == a.0)
                || (a.0 == b.0 && b.1 == c.1 && c.0 == d.0 && d.1 == a.1);
            let ends =
                |u: i32, v: i32, s: i32, t: i32| (u.min(v), u.max(v)) == (s.min(t), s.max(t));
            square
                && match r.slope() {
                    Some(GroundSlope::Ramp { from, to, .. }) => {
                        (from.y() == to.y() && ends(from.x(), to.x(), a.0, c.0))
                            || (from.x() == to.x() && ends(from.y(), to.y(), a.1, c.1))
                    }
                    _ => true,
                }
        })
}

/// Os pisos do mapa, com o térreo primeiro. O sem altura não é nível do motor: fica antes de todos os que têm.
fn levels(map: &Map) -> Vec<Level> {
    let (w, h) = (f64::from(map.width()), f64::from(map.height()));
    let floors = || {
        map.regions()
            .iter()
            .filter(|r| r.kind() == RegionKind::Floor)
    };
    let sloped = floors().filter_map(|r| {
        Some(Level {
            points: r
                .points()
                .iter()
                .map(|p| (f64::from(p.x()), f64::from(p.y())))
                .collect(),
            slope: r.slope()?,
        })
    });
    // o piso sem altura é o próprio térreo
    std::iter::once(Level {
        points: vec![(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)],
        slope: GroundSlope::Flat(0),
    })
    .chain(sloped)
    .collect()
}

/// Onde o ponto fica ao longo da rampa: 0 no começo, 1 no fim.
fn along(slope: GroundSlope, p: Spot) -> f64 {
    let GroundSlope::Ramp { from, to, .. } = slope else {
        return 0.5;
    };
    let (fx, fy) = (f64::from(from.x()), f64::from(from.y()));
    let (dx, dy) = (f64::from(to.x()) - fx, f64::from(to.y()) - fy);
    ((p.0 - fx) * dx + (p.1 - fy) * dy) / (dx * dx + dy * dy).max(1.0)
}

/// O plano do pedaço: a altura em cm no ponto, e quanto ela sobe por unidade em x e em y.
fn plane(slope: GroundSlope, part: Part, p: Spot) -> (f64, f64, f64) {
    match slope {
        GroundSlope::Flat(z) => (f64::from(z), 0.0, 0.0),
        GroundSlope::Plane(q) => {
            let d = q.d as f64;
            let (a, b) = (q.a as f64 / d, q.b as f64 / d);
            (a * p.0 + b * p.1 + q.c as f64 / d, a, b)
        }
        GroundSlope::Ramp {
            from,
            z_from,
            to,
            z_to,
        } => match part {
            Part::Before => (f64::from(z_from), 0.0, 0.0),
            Part::After => (f64::from(z_to), 0.0, 0.0),
            Part::On => {
                let (dx, dy) = (
                    f64::from(to.x()) - f64::from(from.x()),
                    f64::from(to.y()) - f64::from(from.y()),
                );
                let k = (f64::from(z_to) - f64::from(z_from)) / (dx * dx + dy * dy).max(1.0);
                (
                    f64::from(z_from) + along(slope, p) * (f64::from(z_to) - f64::from(z_from)),
                    dx * k,
                    dy * k,
                )
            }
        },
    }
}

/// As bordas de cada piso, e as linhas em que uma rampa começa e acaba, cortadas na caixa do piso dela.
fn lines(levels: &[Level]) -> Vec<Line> {
    let mut out = Vec::new();
    for (i, l) in levels.iter().enumerate() {
        let next = l.points.iter().cycle().skip(1);
        out.extend(
            l.points
                .iter()
                .zip(next)
                .map(|(&a, &b)| Line::new(a, b, Some(i))),
        );
        let GroundSlope::Ramp { from, to, .. } = l.slope else {
            continue;
        };
        let (dx, dy) = (
            f64::from(to.x()) - f64::from(from.x()),
            f64::from(to.y()) - f64::from(from.y()),
        );
        let fold = |f: fn(f64, f64) -> f64, of: fn(&Spot) -> f64, start: f64| {
            l.points.iter().map(of).fold(start, f)
        };
        let (x0, x1) = (
            fold(f64::min, |p| p.0, f64::INFINITY),
            fold(f64::max, |p| p.0, f64::NEG_INFINITY),
        );
        let (y0, y1) = (
            fold(f64::min, |p| p.1, f64::INFINITY),
            fold(f64::max, |p| p.1, f64::NEG_INFINITY),
        );
        for end in [from, to] {
            let (ex, ey) = (f64::from(end.x()), f64::from(end.y()));
            // a perpendicular à rampa, dentro da caixa
            let (mut t0, mut t1) = (f64::NEG_INFINITY, f64::INFINITY);
            for (at, step, low, high) in [(ex, -dy, x0, x1), (ey, dx, y0, y1)] {
                if step == 0.0 {
                    if at < low || at > high {
                        t1 = f64::NEG_INFINITY;
                    }
                } else {
                    let (a, b) = ((low - at) / step, (high - at) / step);
                    t0 = t0.max(a.min(b));
                    t1 = t1.min(a.max(b));
                }
            }
            if t0 < t1 && t0.is_finite() && t1.is_finite() {
                out.push(Line::new(
                    (ex - dy * t0, ey + dx * t0),
                    (ex - dy * t1, ey + dx * t1),
                    None,
                ));
            }
        }
    }
    out
}

/// Onde `p` corta `q`, ao longo de `p` (de 0 a 1). Duas na mesma reta: onde estão as pontas de `q`.
fn cuts(p: &Line, q: &Line) -> Vec<f64> {
    let (d, e) = (
        (p.b.0 - p.a.0, p.b.1 - p.a.1),
        (q.b.0 - q.a.0, q.b.1 - q.a.1),
    );
    let off = (q.a.0 - p.a.0, q.a.1 - p.a.1);
    let turn = d.0 * e.1 - d.1 * e.0;
    let size = d.0 * d.0 + d.1 * d.1;
    if size < TINY {
        return Vec::new();
    }
    let inside = |t: f64| (-1e-9..=1.0 + 1e-9).contains(&t);
    if turn.abs() < TINY {
        // paralelas: só contam na mesma reta
        if (d.0 * off.1 - d.1 * off.0).abs() > size.sqrt() * 1e-3 {
            return Vec::new();
        }
        return [q.a, q.b]
            .map(|r| ((r.0 - p.a.0) * d.0 + (r.1 - p.a.1) * d.1) / size)
            .into_iter()
            .filter(|&t| inside(t))
            .collect();
    }
    let t = (off.0 * e.1 - off.1 * e.0) / turn;
    let s = (off.0 * d.1 - off.1 * d.0) / turn;
    (inside(t) && inside(s)).then_some(t).into_iter().collect()
}

/// As regiões do desenho e as bordas dos níveis, cada trecho uma vez, em metros. `None`: o mapa passa de [`MOST_PAIRS`] ou de [`MOST_STEPS`].
pub(crate) fn regions(map: &Map) -> Option<(Vec<Region>, Vec<Ledge>)> {
    let levels = levels(map);
    let lines = lines(&levels);
    if lines.len() * lines.len() > MOST_PAIRS {
        return None;
    }
    let mut ys: Vec<f64> = lines.iter().flat_map(|l| [l.a.1, l.b.1]).collect();
    // cada borda de nível nos trechos em que as outras a cortam; a chave, em centésimos de cm, tira a repetida
    let mut edges = Vec::new();
    for p in &lines {
        let mut at = vec![0.0, 1.0];
        for q in &lines {
            at.extend(cuts(p, q));
        }
        let on = |t: f64| (p.a.0 + (p.b.0 - p.a.0) * t, p.a.1 + (p.b.1 - p.a.1) * t);
        ys.extend(at.iter().map(|&t| on(t).1));
        if p.of.is_none_or(|i| i == 0) {
            continue;
        }
        at.sort_unstable_by(f64::total_cmp);
        for w in at.windows(2) {
            let (a, b) = (on(w[0]), on(w[1]));
            if (a.0 - b.0).abs().max((a.1 - b.1).abs()) < 0.01 {
                continue;
            }
            let key = |p: Spot| ((p.0 * 100.0).round() as i64, (p.1 * 100.0).round() as i64);
            edges.push((
                (key(a).min(key(b)), key(a).max(key(b))),
                (metres(a), metres(b)),
            ));
        }
    }
    ys.sort_unstable_by(f64::total_cmp);
    ys.dedup_by(|b, a| *b - *a < 1e-4);
    if ys.len() * lines.len() > MOST_STEPS {
        return None;
    }
    edges.sort_unstable_by_key(|e| e.0);
    edges.dedup_by_key(|e| e.0);
    // o trapézio que continua igual na faixa de baixo cresce em vez de virar outro. Os que continuam guardam a ordem
    let (mut out, mut open) = (Vec::new(), Vec::<Cell>::new());
    for w in ys.windows(2) {
        let mut next = slab(&levels, &lines, w[0], w[1]);
        let mut done = 0;
        for c in &mut next {
            let same = |o: &Cell| (o.sides, o.owner) == (c.sides, c.owner);
            if let Some(k) = open[done..].iter().position(same) {
                out.extend(
                    open[done..done + k]
                        .iter()
                        .map(|o| region(&levels, &lines, o)),
                );
                c.from = open[done + k].from;
                done += k + 1;
            }
        }
        out.extend(open[done..].iter().map(|o| region(&levels, &lines, o)));
        open = next;
    }
    out.extend(open.iter().map(|o| region(&levels, &lines, o)));
    Some((out, edges.into_iter().map(|e| e.1).collect()))
}

/// Os trapézios de uma faixa, da esquerda para a direita. Dois vizinhos do mesmo piso são um só.
fn slab(levels: &[Level], lines: &[Line], top: f64, bottom: f64) -> Vec<Cell> {
    let y = f64::midpoint(top, bottom);
    let mut across: Vec<(f64, usize)> = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| !l.level() && l.a.1 < y && l.b.1 > y)
        .map(|(i, l)| (l.x_at(y), i))
        .collect();
    across.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    // os pisos em que se está, em ordem
    let (mut row, mut inside) = (Vec::<Cell>::new(), Vec::new());
    for w in across.windows(2) {
        let ((x0, i), (x1, j)) = (w[0], w[1]);
        // o piso começa numa borda dele e acaba na seguinte
        if let Some(l) = lines[i].of {
            match inside.binary_search(&l) {
                Ok(k) => _ = inside.remove(k),
                Err(k) => inside.insert(k, l),
            }
        }
        let Some(&l) = inside.last() else { continue };
        if x1 - x0 < 1e-4 {
            continue;
        }
        let t = along(levels[l].slope, (f64::midpoint(x0, x1), y));
        let part = match t {
            t if t < 0.0 => Part::Before,
            t if t > 1.0 => Part::After,
            _ => Part::On,
        };
        let owner = (l, part);
        match row.last_mut() {
            Some(last) if last.owner == owner => last.sides.1 = j,
            _ => row.push(Cell {
                sides: (i, j),
                owner,
                from: top,
                to: bottom,
            }),
        }
    }
    row
}

fn metres(p: Spot) -> (f32, f32) {
    ((p.0 / 100.0) as f32, (p.1 / 100.0) as f32)
}

fn region(levels: &[Level], lines: &[Line], c: &Cell) -> Region {
    let side = |i: usize, y: f64| metres((lines[i].x_at(y), y));
    let ((x0, z0), (x1, _)) = (side(c.sides.0, c.from), side(c.sides.1, c.from));
    let ((low0, z1), (low1, _)) = (side(c.sides.0, c.to), side(c.sides.1, c.to));
    let corner = (lines[c.sides.0].x_at(c.from), c.from);
    let (h, sx, sz) = plane(levels[c.owner.0].slope, c.owner.1, corner);
    let mut r = Region::flat(x0, z0, x1, z1, (h / 100.0) as f32);
    r.lean = [low0 - x0, low1 - x1];
    if (sx, sz) != (0.0, 0.0) {
        r.slope = Slope::Tilted(sx as f32, sz as f32);
    }
    r
}
