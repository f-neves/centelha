//! O apoio e a ordem por trechos no mapa dos jogadores (ADR 0024, item 7): o número do muro do Mestre, e onde ele começa, diriam
//! onde está a porta secreta.
//!
//! O muro dos jogadores pode cobrir vários do Mestre. A ordem do jogador fica num deles, com os lugares que passam das pontas dele, e quem
//! anda segue pela parede inteira ([`crate::climb`]). Na do Mestre, a vista junta os trechos que são da mesma parede.

use super::Piece;
use super::holds::{Climber, Climbing, Face, Hold, foot};
use super::view::SeenHold;
use crate::climb::{Shift, Way, long};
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
    /// Os lugares dele no dos jogadores.
    shift: Shift,
    /// De onde a onde ele vai no dos jogadores.
    span: (i32, i32),
}

impl Part {
    fn new(wall: usize, part: &Wall, whole: &Wall) -> Self {
        let shift = Shift::of(whole, part);
        let (a, b) = (shift.at(0), shift.at(long(part)));
        let span = (a.min(b), a.max(b));
        Self { wall, shift, span }
    }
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

    /// Os muros do Mestre no muro `wall` dos jogadores.
    fn parts(&self, wall: usize) -> Vec<Part> {
        let (Some(group), Some(whole)) = (self.origin.get(wall), self.players.walls().get(wall))
        else {
            return Vec::new();
        };
        let part = |&w: &usize| Some(Part::new(w, self.map.walls().get(w)?, whole));
        group.iter().filter_map(part).collect()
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
            face: part.shift.face(face),
            along: part.shift.at(along),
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
                    look: if part.shift.same {
                        facing
                    } else {
                        Dir::new(-dx, dy).ok()?
                    },
                }
            }
        })
    }

    /// A ordem que o jogador deu, nos muros do Mestre, para a peça que está em `hold`. `None` se um dos muros não é muro comum no mapa
    /// dele. O lugar pode passar das pontas do muro do Mestre: quem anda segue pela parede.
    pub(super) fn order_in(&self, route: &[Way], hold: Option<Hold>) -> Option<Vec<Way>> {
        let opens = |wall: usize| self.players.openings().iter().any(|o| o.wall() == wall);
        let here = self.spot(hold);
        let way = |way: &Way| {
            let Way::Wall { wall, face, points } = way else {
                return Some(way.clone());
            };
            let first = points.first()?.0;
            let parts = self.parts(*wall);
            // o pedaço em que a peça está, ou o do primeiro ponto
            let on = here.filter(|(s, _)| s.wall == *wall).map(|(_, w)| w);
            let mine = parts.iter().find(|p| Some(p.wall) == on);
            let near = || {
                parts
                    .iter()
                    .find(|p| (p.span.0..=p.span.1).contains(&first))
            };
            let part = mine.or_else(near).or(parts.first())?;
            (!opens(*wall)).then(|| Way::Wall {
                wall: part.wall,
                face: part.shift.face(*face),
                points: points
                    .iter()
                    .map(|&(s, z)| (part.shift.back(s), z))
                    .collect(),
            })
        };
        route.iter().map(way).collect()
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
            let face = part.shift.face(*face);
            let mut points: Vec<(i32, i32)> =
                points.iter().map(|&(s, z)| (part.shift.at(s), z)).collect();
            if i == 0
                && let (Some(h), Some(&(along, z))) = (here, points.first())
                && h == (Spot {
                    wall,
                    face,
                    along,
                    z,
                })
            {
                // o lugar em que ela já está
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
            let apart = |a: i32, b: i32| i64::from(a) - i64::from(b);
            let side = |q: Point| {
                let (a, b) = ends;
                let (dx, dy) = (apart(b.x(), a.x()), apart(b.y(), a.y()));
                dx * apart(q.y(), a.y()) - dy * apart(q.x(), a.x())
            };
            let face = if side(p.pos) > 0 {
                Face::Right
            } else {
                Face::Left
            };
            // da distância à ponta tira-se a do eixo; o lugar certo é o que dá o `pos`
            let out = i64::from(p.pass_radius()) + i64::from(w.thickness()) / 2;
            let (x, y) = (apart(p.pos.x(), ends.0.x()), apart(p.pos.y(), ends.0.y()));
            let flat = (x * x + y * y - out * out).max(0).unsigned_abs().isqrt();
            let guess = i32::try_from(flat).ok()?.min(long(w));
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
