//! A parede inteira: os muros da mesma reta e da mesma espessura que se encostam (ADR 0024).
//!
//! O mapa pode ter a parede em pedaços, com uma porta secreta no meio, e o dos jogadores a tem inteira. Por isso a conta de onde a base
//! encosta, a faixa do corpo e as quinas saem da parede, e não do pedaço: ela é a mesma nos dois mapas. O lugar de um muro é o da parede
//! mais ou menos um número inteiro de cm ([`Shift`]), e a ida e a volta são exatas, também na diagonal.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::board::Face;
use crate::geometry::{Dir, Point};
use crate::path::Wall;

/// Como os lugares de um muro ficam na parede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shift {
    /// Onde está a ponta `de` do muro.
    start: i32,
    /// O muro e a parede vão para o mesmo lado.
    same: bool,
}

impl Shift {
    /// O lugar do muro, na parede.
    pub(crate) fn at(self, along: i32) -> i32 {
        if self.same {
            self.start.saturating_add(along)
        } else {
            self.start.saturating_sub(along)
        }
    }

    /// O lugar da parede, no muro.
    pub(crate) fn back(self, along: i32) -> i32 {
        if self.same {
            along.saturating_sub(self.start)
        } else {
            self.start.saturating_sub(along)
        }
    }

    /// A face do muro na parede, e a da parede no muro.
    pub(crate) fn face(self, face: Face) -> Face {
        match (self.same, face) {
            (true, f) => f,
            (false, Face::Left) => Face::Right,
            (false, Face::Right) => Face::Left,
        }
    }

    /// A direção no plano do muro, no da parede, e a volta.
    pub(crate) fn look(self, look: Dir) -> Dir {
        let (along, up) = look.components();
        if self.same {
            return look;
        }
        Dir::new(-along, up).unwrap_or(look)
    }
}

/// Um muro da parede.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    /// O número dele no mapa.
    pub(crate) wall: usize,
    /// De onde a onde ele vai na parede, em cm.
    pub(crate) span: (i32, i32),
    /// Os lugares dele na parede.
    pub(crate) shift: Shift,
}

impl Part {
    pub(crate) fn has(&self, along: i32) -> bool {
        (self.span.0..=self.span.1).contains(&along)
    }
}

/// A parede.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Run {
    /// O eixo dela, da ponta de menor x (no empate, de menor y) à outra: a direção não conta a dos pedaços.
    pub(crate) axis: Wall,
    /// Os muros, na ordem em que começam.
    pub(crate) parts: Vec<Part>,
    /// O comprimento do maior deles.
    longest: i32,
}

fn from_to(p: Point, q: Point) -> (i64, i64) {
    let d = |p: i32, q: i32| i64::from(q) - i64::from(p);
    (d(p.x(), q.x()), d(p.y(), q.y()))
}

/// De `p` a `q`, em cm inteiros, para baixo.
fn apart(p: Point, q: Point) -> i32 {
    let (dx, dy) = from_to(p, q);
    i32::try_from((dx * dx + dy * dy).unsigned_abs().isqrt()).unwrap_or(i32::MAX)
}

fn order(p: Point) -> (i32, i32) {
    (p.x(), p.y())
}

/// As pontas do muro, a de menor x primeiro.
fn ends(w: &Wall) -> (Point, Point) {
    if order(w.a()) <= order(w.b()) {
        (w.a(), w.b())
    } else {
        (w.b(), w.a())
    }
}

impl Run {
    /// A parede do muro `wall`.
    pub(crate) fn of(walls: &[Wall], wall: usize) -> Option<Self> {
        let w = walls.get(wall)?;
        let (from, to) = ends(w);
        let (ux, uy) = from_to(from, to);
        let on = |p: Point| {
            let (vx, vy) = from_to(from, p);
            ux * vy - uy * vx == 0
        };
        let mut line: Vec<(usize, Point, Point)> = walls
            .iter()
            .enumerate()
            .filter(|&(i, o)| {
                // o muro de um ponto só não tem reta
                let same = (ux, uy) != (0, 0) && on(o.a()) && on(o.b());
                i == wall || (same && o.thickness() == w.thickness())
            })
            .map(|(i, o)| (i, ends(o).0, ends(o).1))
            .collect();
        line.sort_unstable_by_key(|&(i, a, b)| (order(a), order(b), i));
        // na reta, a ordem de x e y é a dos lugares: cada um continua a parede de antes dele, ou começa outra
        let (mut first, mut to) = (0, from);
        let mut found = false;
        let mut end = line.len();
        for (k, &(i, a, b)) in line.iter().enumerate() {
            if k == 0 || order(a) > order(to) {
                if found {
                    end = k;
                    break;
                }
                (first, to) = (k, b);
            }
            to = if order(b) > order(to) { b } else { to };
            found |= i == wall;
        }
        let line = line.get(first..end)?;
        let from = line.first()?.1;
        let part = |&(i, a, b): &(usize, Point, Point)| {
            let o = walls.get(i)?;
            Some(Part {
                wall: i,
                span: (apart(from, a), apart(from, b)),
                shift: Shift {
                    start: apart(from, o.a()),
                    same: o.a() == a,
                },
            })
        };
        let parts: Vec<Part> = line.iter().filter_map(part).collect();
        Some(Self {
            axis: Wall::new(from, to, w.thickness()).ok()?,
            longest: parts.iter().map(|p| p.span.1 - p.span.0).max()?,
            parts,
        })
    }

    /// O que a distingue das outras do mapa: o número do primeiro muro dela.
    pub(crate) fn id(&self) -> usize {
        self.parts.first().map_or(usize::MAX, |p| p.wall)
    }

    /// Os muros em que fica o lugar `along`, do que começa mais longe ao que começa mais perto. Numa parede de muitos muros, olha só os
    /// que podem chegar até ele.
    pub(crate) fn at(&self, along: i32) -> impl Iterator<Item = &Part> {
        let started = self.parts.partition_point(|p| p.span.0 <= along);
        let parts = self.parts.iter().take(started).rev();
        let near = parts.take_while(move |p| along - p.span.0 <= self.longest);
        near.filter(move |p| p.has(along))
    }

    /// O comprimento, em cm inteiros.
    pub(crate) fn long(&self) -> i32 {
        apart(self.axis.a(), self.axis.b())
    }
}

/// A parede de um muro, e o pedaço dela que ele é.
type Place = (Rc<Run>, Part);

/// As paredes de um mapa, cada uma calculada só quando alguém precisa.
pub(crate) struct Runs<'a> {
    walls: &'a [Wall],
    /// De cada muro, a parede e o pedaço dela que ele é.
    known: RefCell<Vec<Option<Place>>>,
    /// O primeiro muro de cada par de pontas, `a` e `b`.
    names: OnceCell<BTreeMap<[(i32, i32); 2], usize>>,
}

impl<'a> Runs<'a> {
    pub(crate) fn new(walls: &'a [Wall]) -> Self {
        Self {
            walls,
            known: RefCell::default(),
            names: OnceCell::new(),
        }
    }

    pub(crate) fn walls(&self) -> &'a [Wall] {
        self.walls
    }

    /// O muro que vai da primeira ponta à segunda.
    pub(crate) fn named(&self, (a, b): (Point, Point)) -> Option<usize> {
        let names = self.names.get_or_init(|| {
            let mut names = BTreeMap::new();
            for (i, w) in self.walls.iter().enumerate() {
                names.entry([order(w.a()), order(w.b())]).or_insert(i);
            }
            names
        });
        names.get(&[order(a), order(b)]).copied()
    }

    /// A parede do muro, e o pedaço dela que ele é.
    pub(crate) fn get(&self, wall: usize) -> Option<Place> {
        let mut known = self.known.borrow_mut();
        if let Some(Some(found)) = known.get(wall) {
            return Some(found.clone());
        }
        let run = Rc::new(Run::of(self.walls, wall)?);
        known.resize(self.walls.len(), None);
        for p in &run.parts {
            if let Some(at) = known.get_mut(p.wall) {
                *at = Some((Rc::clone(&run), *p));
            }
        }
        known.get(wall)?.clone()
    }
}
