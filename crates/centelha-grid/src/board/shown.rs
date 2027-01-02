//! O apoio e a ordem por trechos no mapa dos jogadores (ADR 0024, item 7): o número do muro do Mestre, e onde ele começa, diriam
//! onde está a porta secreta.
//!
//! O muro dos jogadores pode cobrir vários do Mestre. A ordem do jogador fica num deles, com os lugares que passam das pontas dele, e quem
//! anda segue pela parede inteira ([`crate::climb`]). Na do Mestre, a vista junta os trechos que são da mesma parede.

use std::cell::OnceCell;

use super::Piece;
use super::holds::{Climber, Climbing, Face, Hold, foot_in};
use super::view::SeenHold;
use crate::climb::Way;
use crate::clock::Pace;
use crate::geometry::Point;
use crate::map::Map;
use crate::run::{Part, Runs};

/// Os muros dos dois mapas. A parede de um é a do outro, e um muro se acha no outro mapa por ela.
pub(super) struct Faces<'a> {
    map: Runs<'a>,
    seen: Runs<'a>,
    players: &'a Map,
    origin: &'a [Vec<usize>],
    /// De cada muro do Mestre, o dos jogadores que o cobre.
    cover: OnceCell<Vec<Option<usize>>>,
}

impl<'a> Faces<'a> {
    /// `origin` diz, de cada muro do mapa dos jogadores, os do Mestre (`Doors::players_map`).
    pub(super) fn new(map: &'a Map, players: &'a Map, origin: &'a [Vec<usize>]) -> Self {
        Self {
            map: Runs::new(map.walls()),
            seen: Runs::new(players.walls()),
            players,
            origin,
            cover: OnceCell::new(),
        }
    }

    /// As paredes do mapa do Mestre.
    pub(super) fn runs(&self) -> &Runs<'a> {
        &self.map
    }

    /// O muro do Mestre, e o dos jogadores que o cobre.
    fn whole(&self, wall: usize) -> Option<(Part, Part)> {
        let cover = self.cover.get_or_init(|| {
            let mut cover = vec![None; self.map.walls().len()];
            for (at, g) in self.origin.iter().enumerate() {
                for &w in g {
                    if let Some(c) = cover.get_mut(w) {
                        *c = Some(at);
                    }
                }
            }
            cover
        });
        let at = (*cover.get(wall)?)?;
        Some((self.map.get(wall)?.1, self.seen.get(at)?.1))
    }

    /// O apoio como a vista o diz.
    pub(super) fn hold(&self, hold: Hold) -> Option<SeenHold> {
        Some(match hold {
            Hold::Ceiling { z } => SeenHold::Ceiling { z },
            Hold::Wall {
                wall, z, facing, ..
            } => {
                let (part, whole) = self.whole(wall)?;
                let w = self.players.walls().get(whole.wall)?;
                SeenHold::Wall {
                    ends: (w.a(), w.b()),
                    z,
                    look: whole.shift.look(part.shift.look(facing)),
                }
            }
        })
    }

    /// A ordem que o jogador deu, nos muros do Mestre. `None` se um dos muros não é muro comum no mapa dele. O lugar pode passar das pontas
    /// do muro do Mestre: quem anda segue pela parede.
    pub(super) fn order_in(&self, route: &[Way]) -> Option<Vec<Way>> {
        let opens = |wall: usize| self.players.openings().iter().any(|o| o.wall() == wall);
        let way = |way: &Way| {
            let Way::Wall { wall, face, points } = way else {
                return Some(way.clone());
            };
            let whole = self.seen.get(*wall)?.1;
            let first = whole.shift.at(points.first()?.0);
            let group = self.origin.get(*wall)?;
            let (run, head) = self.map.get(*group.first()?)?;
            // o pedaço do primeiro lugar
            let mut parts = run.at(first).filter(|p| group.contains(&p.wall));
            let part = parts.next().copied().unwrap_or(head);
            (!opens(*wall)).then(|| Way::Wall {
                wall: part.wall,
                face: part.shift.face(whole.shift.face(*face)),
                points: points
                    .iter()
                    .map(|&(s, z)| (part.shift.back(whole.shift.at(s)), z))
                    .collect(),
            })
        };
        route.iter().map(way).collect()
    }

    /// A ordem como a vista a diz, da peça que está em `hold`. `None` se não sobra nada dela.
    pub(super) fn order_out(&self, route: &[Way], hold: Option<Hold>) -> Option<Vec<Way>> {
        // o muro, a face e o lugar no mapa dos jogadores
        let out_of = |(wall, face, along): (usize, Face, i32)| {
            let (part, whole) = self.whole(wall)?;
            let along = whole.shift.back(part.shift.at(along));
            Some((whole.wall, whole.shift.face(part.shift.face(face)), along))
        };
        let here = hold.and_then(|h| match h {
            Hold::Wall {
                wall,
                face,
                along,
                z,
                ..
            } => Some((out_of((wall, face, along))?, z)),
            Hold::Ceiling { .. } => None,
        });
        let mut out: Vec<Way> = Vec::new();
        for (i, way) in route.iter().enumerate() {
            let Way::Wall { wall, face, points } = way else {
                out.push(way.clone());
                continue;
            };
            let points = points.iter();
            let points = points.map(|&(s, z)| Some((out_of((*wall, *face, s))?, z)));
            let mut points = points.collect::<Option<Vec<_>>>()?;
            let (wall, face, _) = points.first()?.0;
            if i == 0 && here.is_some() && here == points.first().copied() {
                // o lugar em que ela já está
                points.remove(0);
            }
            let mut points: Vec<(i32, i32)> = points.into_iter().map(|(p, z)| (p.2, z)).collect();
            match out.last_mut() {
                Some(Way::Wall {
                    wall: w,
                    face: f,
                    points: before,
                }) if (*w, *f) == (wall, face) => {
                    // a emenda, em que o Mestre parte o caminho, não aparece
                    if before.last() == points.first() {
                        before.pop();
                        points.remove(0);
                    }
                    before.append(&mut points);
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
    runs: &Runs<'_>,
    p: &Piece,
    climbing: Option<Climbing>,
    hold: Option<SeenHold>,
) -> Option<Climber> {
    let hold = hold.and_then(|h| match h {
        SeenHold::Ceiling { z } => Some(Hold::Ceiling { z }),
        SeenHold::Wall { ends, z, look } => {
            let wall = runs.named(ends)?;
            let w = runs.walls().get(wall)?;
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
            let (run, part) = runs.get(wall)?;
            let (from, shift) = (run.axis.a(), part.shift);
            // da distância à ponta tira-se a do eixo; o lugar certo é o que dá o `pos`
            let out = i64::from(p.pass_radius()) + i64::from(w.thickness()) / 2;
            let (x, y) = (apart(p.pos.x(), from.x()), apart(p.pos.y(), from.y()));
            let flat = (x * x + y * y - out * out).max(0).unsigned_abs().isqrt();
            let guess = shift.back(i32::try_from(flat).ok()?.min(run.long()));
            let fits = |s: &i32| foot_in(&run, part, (face, *s), p.pass_radius()) == Some(p.pos);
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
