//! O apoio e a ordem por trechos no mapa dos jogadores (ADR 0024, item 7): o número do muro do Mestre, e onde ele começa, diriam
//! onde está a porta secreta.
//!
//! O muro dos jogadores pode cobrir vários do Mestre. A ordem do jogador se parte nas emendas, com o lugar da emenda no fim de um
//! trecho e no começo do outro; a da vista junta os trechos e tira a emenda, e volta a ser a que ele deu.

use super::holds::{Climber, Climbing, Face, Hold, foot};
use super::view::SeenHold;
use super::{Piece, ROUTE_MAX};
use crate::climb::{Way, points};
use crate::clock::Pace;
use crate::geometry::{Dir, Point};
use crate::map::Map;
use crate::path::Wall;

/// Um lugar numa face de um muro dos jogadores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Spot {
    wall: usize,
    face: Face,
    along: i32,
    z: i32,
}

/// Um muro do Mestre dentro do que os jogadores veem.
#[derive(Debug, Clone, Copy)]
struct Part {
    /// O muro do Mestre.
    wall: usize,
    /// A direção é a do muro dos jogadores.
    same: bool,
    /// Onde a ponta `de` dele está no dos jogadores.
    start: i32,
    /// O comprimento dele.
    len: i32,
}

impl Part {
    fn new(wall: usize, part: &Wall, whole: &Wall) -> Self {
        let (a, b) = (part.a(), part.b());
        let along = |p: Point, q: Point| {
            let (dx, dy) = (
                i64::from(q.x()) - i64::from(p.x()),
                i64::from(q.y()) - i64::from(p.y()),
            );
            (dx, dy)
        };
        let ((ux, uy), (vx, vy)) = (along(a, b), along(whole.a(), whole.b()));
        Self {
            wall,
            same: ux * vx + uy * vy >= 0,
            start: near(whole.a(), a),
            len: length(part),
        }
    }

    /// De onde a onde ele vai no dos jogadores.
    fn span(&self) -> (i32, i32) {
        let end = self.out(self.len);
        (self.start.min(end), self.start.max(end))
    }

    fn holds(&self, along: i32) -> bool {
        let (low, high) = self.span();
        (low..=high).contains(&along)
    }

    /// Do lugar no muro do Mestre ao no dos jogadores.
    fn out(&self, along: i32) -> i32 {
        if self.same {
            self.start + along
        } else {
            self.start - along
        }
    }

    /// Do lugar no muro dos jogadores ao no do Mestre.
    fn back(&self, along: i32) -> i32 {
        let s = if self.same {
            along - self.start
        } else {
            self.start - along
        };
        s.clamp(0, self.len)
    }

    fn face(&self, face: Face) -> Face {
        match (self.same, face) {
            (true, f) => f,
            (false, Face::Left) => Face::Right,
            (false, Face::Right) => Face::Left,
        }
    }
}

fn square(p: Point, q: Point) -> u64 {
    let d = |a: i32, b: i32| u64::from(a.abs_diff(b));
    let (dx, dy) = (d(p.x(), q.x()), d(p.y(), q.y()));
    dx * dx + dy * dy
}

/// A distância, no centímetro mais perto.
fn near(p: Point, q: Point) -> i32 {
    i32::try_from((4 * square(p, q)).isqrt().div_ceil(2)).unwrap_or(i32::MAX)
}

/// O comprimento do muro, em centímetros inteiros.
fn length(w: &Wall) -> i32 {
    i32::try_from(square(w.a(), w.b()).isqrt()).unwrap_or(i32::MAX)
}

/// Os muros dos dois mapas.
pub(super) struct Faces<'a> {
    map: &'a Map,
    players: &'a Map,
    origin: &'a [Vec<usize>],
}

impl<'a> Faces<'a> {
    /// `origin` diz, de cada muro do mapa dos jogadores, os do Mestre (`Doors::players_map`).
    pub(super) fn new(map: &'a Map, players: &'a Map, origin: &'a [Vec<usize>]) -> Self {
        Self {
            map,
            players,
            origin,
        }
    }

    /// Os muros do Mestre no muro `wall` dos jogadores, ao longo dele.
    fn parts(&self, wall: usize) -> Vec<Part> {
        let (Some(group), Some(whole)) = (self.origin.get(wall), self.players.walls().get(wall))
        else {
            return Vec::new();
        };
        let part = |&w: &usize| Some(Part::new(w, self.map.walls().get(w)?, whole));
        let mut parts: Vec<Part> = group.iter().filter_map(part).collect();
        parts.sort_by_key(Part::span);
        parts
    }

    /// O muro dos jogadores que cobre o `wall` do Mestre.
    fn whole(&self, wall: usize) -> Option<(usize, Part)> {
        let at = self.origin.iter().position(|g| g.contains(&wall))?;
        let (part, whole) = (self.map.walls().get(wall)?, self.players.walls().get(at)?);
        Some((at, Part::new(wall, part, whole)))
    }

    fn spot(&self, hold: Option<Hold>) -> Option<(Spot, usize)> {
        let Some(Hold::Wall {
            wall,
            face,
            along,
            z,
            ..
        }) = hold
        else {
            return None;
        };
        let (at, part) = self.whole(wall)?;
        let spot = Spot {
            wall: at,
            face: part.face(face),
            along: part.out(along),
            z,
        };
        Some((spot, wall))
    }

    /// O apoio como a vista o diz.
    pub(super) fn hold(&self, hold: Hold) -> Option<SeenHold> {
        Some(match hold {
            Hold::Ceiling { z } => SeenHold::Ceiling { z },
            Hold::Wall {
                wall, z, facing, ..
            } => {
                let (at, part) = self.whole(wall)?;
                let w = self.players.walls().get(at)?;
                let (dx, dy) = facing.components();
                SeenHold::Wall {
                    ends: (w.a(), w.b()),
                    z,
                    look: if part.same {
                        facing
                    } else {
                        Dir::new(-dx, dy).ok()?
                    },
                }
            }
        })
    }

    /// A ordem que o jogador deu, nos muros do Mestre, para a peça que está em `hold`. `None` se um dos muros não é muro comum no mapa
    /// dele. O lugar além da ponta do muro é a ponta.
    pub(super) fn order_in(&self, route: &[Way], hold: Option<Hold>) -> Option<Vec<Way>> {
        let opens = |wall: usize| self.players.openings().iter().any(|o| o.wall() == wall);
        // onde se está: o muro dos jogadores, e em qual do Mestre
        let mut now = self.spot(hold);
        let mut out = Vec::new();
        for way in route {
            let Way::Wall { wall, face, points } = way else {
                out.push(way.clone());
                now = None;
                continue;
            };
            let parts = self.parts(*wall);
            if parts.is_empty() || opens(*wall) {
                return None;
            }
            let end = self.players.walls().get(*wall).map_or(0, length);
            let goal = |p: &(i32, i32)| (p.0.min(end), p.1);
            let first = goal(points.first()?).0;
            // o mesmo lugar, se dá: quem passa por cima do muro continua no mesmo pedaço
            let same = now.filter(|(s, _)| s.wall == *wall).map(|(_, w)| w);
            let moves = now.is_some_and(|(s, _)| (s.wall, s.face) == (*wall, *face));
            let here = parts.iter().position(|p| Some(p.wall) == same);
            let mut at = match here {
                Some(i) if moves || parts.get(i).is_some_and(|p| p.holds(first)) => i,
                _ => parts.iter().position(|p| p.holds(first)).unwrap_or(0),
            };
            let mut from = now
                .filter(|_| moves && here.is_some())
                .map(|(s, _)| (s.along, s.z));
            let mut legs: Vec<(i32, i32)> = Vec::new();
            for to in points.iter().map(goal) {
                while let (Some(part), Some(f)) = (parts.get(at), from) {
                    let (low, high) = part.span();
                    let (next, seam) = if to.0 > high {
                        (at + 1, high)
                    } else if to.0 < low && at > 0 {
                        (at - 1, low)
                    } else {
                        break;
                    };
                    let Some(other) = parts.get(next) else {
                        break;
                    };
                    let z = between(f, to, seam);
                    legs.push((part.back(seam), z));
                    out.push(way_on(part, *face, std::mem::take(&mut legs)));
                    legs.push((other.back(seam), z));
                    (at, from) = (next, Some((seam, z)));
                }
                legs.push((parts.get(at)?.back(to.0), to.1));
                from = Some(to);
            }
            let part = parts.get(at)?;
            out.push(way_on(part, *face, legs));
            now = from.map(|(along, z)| {
                let (wall, face) = (*wall, *face);
                let spot = Spot {
                    wall,
                    face,
                    along,
                    z,
                };
                (spot, part.wall)
            });
        }
        shorten(&mut out);
        Some(out)
    }

    /// A ordem como a vista a diz, da peça que está em `hold`. `None` se não sobra nada dela.
    pub(super) fn order_out(&self, route: &[Way], hold: Option<Hold>) -> Option<Vec<Way>> {
        let here = self.spot(hold).map(|s| s.0);
        let mut out: Vec<Way> = Vec::new();
        for (i, way) in route.iter().enumerate() {
            let Way::Wall { wall, face, points } = way else {
                out.push(way.clone());
                continue;
            };
            let (wall, part) = self.whole(*wall)?;
            let face = part.face(*face);
            let mut points: Vec<(i32, i32)> =
                points.iter().map(|&(s, z)| (part.out(s), z)).collect();
            if i == 0
                && let (Some(h), Some(&(along, z))) = (here, points.first())
                && h == (Spot {
                    wall,
                    face,
                    along,
                    z,
                })
            {
                // parou na emenda
                points.remove(0);
            }
            match out.last_mut() {
                Some(Way::Wall {
                    wall: w,
                    face: f,
                    points: before,
                }) if (*w, *f) == (wall, face) => {
                    before.pop();
                    before.extend(points.into_iter().skip(1));
                }
                _ => out.push(Way::Wall { wall, face, points }),
            }
        }
        out.retain(|w| !matches!(w, Way::Wall { points, .. } if points.is_empty()));
        (!out.is_empty()).then_some(out)
    }
}

fn way_on(part: &Part, face: Face, points: Vec<(i32, i32)>) -> Way {
    Way::Wall {
        wall: part.wall,
        face: part.face(face),
        points,
    }
}

/// A altura na reta de `from` a `to`, no lugar `along`.
fn between(from: (i32, i32), to: (i32, i32), along: i32) -> i32 {
    let (run, rise) = (i64::from(to.0 - from.0), i64::from(to.1 - from.1));
    if run == 0 {
        return from.1;
    }
    let part = rise * i64::from(along - from.0) * run.signum();
    let run = run.abs();
    let z = (2 * part + run).div_euclid(2 * run);
    from.1 + i32::try_from(z).unwrap_or(0)
}

/// As emendas podem passar do limite: o fim do caminho sai.
fn shorten(route: &mut Vec<Way>) {
    while points(route) > ROUTE_MAX {
        let empty = match route.last_mut() {
            Some(Way::Floor(p) | Way::Ceiling(p)) => {
                p.pop();
                p.is_empty()
            }
            Some(Way::Wall { points, .. }) => {
                points.pop();
                points.is_empty()
            }
            None => return,
        };
        if empty {
            route.pop();
        }
    }
}

/// A peça da vista como quem escala, no mapa dos jogadores `players`: o apoio que a vista diz e, na do jogador, como ela escala.
pub(super) fn climber(
    players: &Map,
    p: &Piece,
    climbing: Option<Climbing>,
    hold: Option<SeenHold>,
) -> Option<Climber> {
    let hold = hold.and_then(|h| match h {
        SeenHold::Ceiling { z } => Some(Hold::Ceiling { z }),
        SeenHold::Wall { ends, z, look } => {
            let mut walls = players.walls().iter().enumerate();
            let (wall, w) = walls.find(|(_, w)| (w.a(), w.b()) == ends)?;
            let side = |q: Point| {
                let d = |a: i32, b: i32| i64::from(a) - i64::from(b);
                let (a, b) = ends;
                d(b.x(), a.x()) * d(q.y(), a.y()) - d(b.y(), a.y()) * d(q.x(), a.x())
            };
            let face = if side(p.pos) > 0 {
                Face::Right
            } else {
                Face::Left
            };
            // da distância à ponta tira-se a do eixo; o lugar certo é o que dá o `pos`
            let out = i64::from(p.pass_radius()) + i64::from(w.thickness()) / 2;
            let flat = square(ends.0, p.pos).saturating_sub((out * out).unsigned_abs());
            let guess = i32::try_from(flat.isqrt()).ok()?.min(length(w));
            let fits = |s: &i32| foot(w, face, *s, p.pass_radius()) == Some(p.pos);
            let mut tries = (0..=3).flat_map(|k| [guess - k, guess + k]);
            Some(Hold::Wall {
                wall,
                face,
                along: tries.find(fits).unwrap_or(guess),
                z,
                facing: look,
            })
        }
    });
    // da peça do Mestre a vista não diz como ela escala: o que vale é onde ela está
    let unknown = Climbing {
        pace: Pace {
            movement_cm: 1,
            dash_cm: 0,
            run_cm: 0,
        },
        ceiling: true,
    };
    (climbing.is_some() || hold.is_some()).then(|| Climber {
        climbing: climbing.unwrap_or(unknown),
        hold,
    })
}
