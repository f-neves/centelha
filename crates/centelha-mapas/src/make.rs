//! Do desenho para o `mapa.json`, e de volta.
//!
//! O muro se corta nas aberturas, e cada pedaço termina no mesmo ponto em que o seguinte começa: não sobra fresta. No muro
//! inclinado o corte cai no centímetro mais perto, a menos de 1 cm do eixo.

use centelha_grid::GridError;
use centelha_grid::map::{Map, Parts, WallPart};
use centelha_grid::path::Wall;

use crate::check::{Problem, check};
use crate::drawing::{Drawing, DrawnWall, Gap, Part};

/// O nome, a fonte e a licença de todo mapa de combate feito de um desenho. O motor os exige, e o nome chega ao navegador do
/// jogador: por isso são sempre estes, e nenhum sai do desenho.
pub const COMBAT_NAME: &str = "Mapa da mesa";
const COMBAT_SOURCE: &str = "Mapa do Mestre";
const COMBAT_LICENSE: &str = "Uso na mesa";

/// Os pedaços do muro, na ordem, cada um com a posição da abertura que ele é (ou nada, no muro comum). Nunca sai vazio.
pub fn cut(wall: &DrawnWall) -> Vec<(WallPart, Option<usize>)> {
    let mut out = Vec::new();
    let mut push = |from: i32, to: i32, gap: Option<(usize, &Gap)>| {
        let (a, b) = (wall.at(from), wall.at(to));
        // o pedaço comum que some no arredondamento não é muro; a abertura que some fica, e a conferência a aponta
        if gap.is_none() && (to <= from || (a == b && wall.a != wall.b)) {
            return;
        }
        let piece = Wall::new(a, b, wall.thickness).and_then(|w| match (wall.base, wall.top) {
            (None, None) => Ok(w),
            (base, top) => w.with_heights(base.unwrap_or(i32::MIN), top.unwrap_or(i32::MAX)),
        });
        if let Ok(piece) = piece {
            out.push((
                WallPart {
                    wall: piece,
                    hides: gap.is_some() || wall.hides,
                    opening: gap.map(|(_, g)| g.part),
                },
                gap.map(|(i, _)| i),
            ));
        }
    };
    let mut from = 0;
    for (i, g) in wall.gaps.iter().enumerate() {
        push(from, g.from, None);
        push(g.from, g.end(), Some((i, g)));
        from = g.end();
    }
    push(from, i32::MAX, None);
    out
}

/// As partes do motor, e de que parte do desenho saiu cada muro. Só as partes que `keep` aceita.
pub(crate) fn parts(
    d: &Drawing,
    named: [&str; 3],
    keep: impl Fn(Part) -> bool,
) -> (Parts, Vec<Part>) {
    let mut walls = Vec::new();
    let mut origin = Vec::new();
    for (i, w) in d.walls.iter().enumerate() {
        if !keep(Part::Wall(i)) {
            continue;
        }
        for (piece, gap) in cut(w) {
            walls.push(piece);
            origin.push(gap.map_or(Part::Wall(i), |g| Part::Gap(i, g)));
        }
    }
    let kept = |part: Part| keep(part);
    let [name, source, license] = named.map(str::to_owned);
    let parts = Parts {
        name,
        source,
        license,
        width: d.width,
        height: d.height,
        regions: d
            .regions
            .iter()
            .enumerate()
            .filter(|(i, _)| kept(Part::Region(*i)))
            .map(|(_, r)| r.clone())
            .collect(),
        walls,
        edges: d
            .edges
            .iter()
            .enumerate()
            .filter(|(i, _)| kept(Part::Edge(*i)))
            .filter_map(|(_, &(a, b))| Wall::new(a, b, 0).ok())
            .collect(),
        objects: d
            .objects
            .iter()
            .enumerate()
            .filter(|(i, _)| kept(Part::Object(*i)))
            .map(|(_, o)| o.clone())
            .collect(),
    };
    (parts, origin)
}

/// Os textos fixos do combate.
pub(crate) const COMBAT: [&str; 3] = [COMBAT_NAME, COMBAT_SOURCE, COMBAT_LICENSE];

/// O `mapa.json` do combate. Não recebe o nome do desenho, e não leva a fonte nem a licença dele: o mesmo desenho com outro nome
/// dá o mesmo texto, byte a byte.
///
/// # Errors
///
/// O que a conferência achou ([`check`]).
pub fn combat_text(d: &Drawing) -> Result<String, Vec<Problem>> {
    let found = check(d);
    match found.map {
        Some(map) if found.problems.is_empty() => Ok(map.to_json()),
        _ => Err(found.problems),
    }
}

/// O `mapa.json` que o Mestre baixa, com o nome, a fonte e a licença de verdade.
///
/// # Errors
///
/// O que a conferência achou ([`check`]), ou nada, se só o nome não serve.
pub fn download_text(d: &Drawing, name: &str) -> Result<String, Vec<Problem>> {
    let problems = check(d).problems;
    if !problems.is_empty() {
        return Err(problems);
    }
    let named = [
        name,
        d.source.as_deref().unwrap_or(COMBAT_SOURCE),
        d.license.as_deref().unwrap_or(COMBAT_LICENSE),
    ];
    Map::from_parts(parts(d, named, |_| true).0)
        .map(|m| m.to_json())
        .map_err(|_| Vec::new())
}

/// O mapa como chega ao grupo, com a conta do servidor ([`Map::for_players`]): a porta secreta é muro, e os objetos não vão.
pub fn group_view(map: &Map) -> Drawing {
    from_map(&map.for_players())
}

/// As portas secretas que o grupo perceberia: na versão dos jogadores, a porta não some dentro da parede, e fica um pedaço de muro
/// que começa ou acaba onde ela está.
pub(crate) fn showing(d: &Drawing, map: &Map) -> Vec<(usize, usize)> {
    let (_, origin) = parts(d, COMBAT, |_| true);
    let (group, from) = map.for_players_with_origin();
    let mut out = Vec::new();
    for (wall, pieces) in group.walls().iter().zip(&from) {
        for &i in pieces {
            let secret = map.openings().iter().any(|o| o.wall() == i && o.secret());
            let (Some(&Part::Gap(w, g)), Some(own)) = (origin.get(i), map.walls().get(i)) else {
                continue;
            };
            let ends = [wall.a(), wall.b()];
            if secret && (ends.contains(&own.a()) || ends.contains(&own.b())) {
                out.push((w, g));
            }
        }
    }
    out.sort_unstable();
    out
}

/// Por que um `mapa.json` não abriu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapRefused {
    /// A recusa do motor. O campo, o tipo e a versão que ele não conhece caem aqui: a leitura dele é estrita.
    Engine(GridError),
    /// O desenho não devolveria o mesmo mapa.
    Lossy,
}

impl MapRefused {
    /// A recusa em palavras.
    pub fn text(&self) -> String {
        match self {
            Self::Engine(e) => format!("Este arquivo não abre como mapa: {e}."),
            Self::Lossy => {
                "Este mapa tem algo que o editor não guardaria. Ele não foi aberto, para nada se perder."
                    .to_owned()
            }
        }
    }
}

/// Abre um `mapa.json`: o nome dele e o desenho.
///
/// # Errors
///
/// A recusa do motor, ou o desenho que não devolve o mesmo mapa.
pub fn from_map_text(text: &str) -> Result<(String, Drawing), MapRefused> {
    let map = Map::from_json(text).map_err(MapRefused::Engine)?;
    let d = from_map(&map);
    if gives_back(&d, &map) {
        Ok((map.name().to_owned(), d))
    } else {
        Err(MapRefused::Lossy)
    }
}

/// Se o desenho devolve o mapa inteiro: cada parte dele, na mesma ordem.
fn gives_back(d: &Drawing, map: &Map) -> bool {
    let named = [map.name(), map.source(), map.license()];
    Map::from_parts(parts(d, named, |_| true).0).is_ok_and(|back| back.parts() == map.parts())
}

/// O desenho de um mapa. Os pedaços seguidos da mesma parede voltam a ser um muro, mas só quando o corte dele dá de novo os
/// mesmos pedaços. Quem abre um arquivo passa pelo [`from_map_text`], que confere se nada se perdeu.
fn from_map(map: &Map) -> Drawing {
    let p = map.parts();
    let mut walls = Vec::new();
    let mut rest = p.walls.as_slice();
    while !rest.is_empty() {
        let (wall, taken) = joined(rest);
        walls.extend(wall);
        rest = rest.get(taken.max(1)..).unwrap_or_default();
    }
    Drawing {
        width: p.width,
        height: p.height,
        source: Some(p.source),
        license: Some(p.license),
        regions: p.regions,
        walls,
        edges: p.edges.iter().map(|e| (e.a(), e.b())).collect(),
        objects: p.objects,
        guide: None,
    }
}

/// O muro mais comprido que os primeiros pedaços da lista formam, e quantos eles são.
fn joined(pieces: &[WallPart]) -> (Option<DrawnWall>, usize) {
    let mut best = (None, 0);
    for n in 1..=pieces.len() {
        let Some(wall) = pieces.get(..n).and_then(join) else {
            break;
        };
        best = (Some(wall), n);
    }
    best
}

/// Os pedaços como um muro só, se o corte dele os devolve.
fn join(pieces: &[WallPart]) -> Option<DrawnWall> {
    let (first, last) = (pieces.first()?, pieces.last()?);
    let (base, top) = first.wall.heights().unwrap_or((i32::MIN, i32::MAX));
    let plain = pieces.iter().find(|p| p.opening.is_none());
    let mut wall = DrawnWall {
        a: first.wall.a(),
        b: last.wall.b(),
        thickness: first.wall.thickness(),
        base: (base != i32::MIN).then_some(base),
        top: (top != i32::MAX).then_some(top),
        hides: plain.is_none_or(|p| p.hides),
        gaps: Vec::new(),
    };
    let along = |p: centelha_grid::Point| {
        let to = DrawnWall {
            b: p,
            gaps: Vec::new(),
            ..wall.clone()
        };
        // no máximo a diagonal do maior mapa: cabe no i32
        #[allow(clippy::cast_possible_truncation)]
        {
            to.length().round() as i32
        }
    };
    let gaps = pieces
        .iter()
        .filter_map(|p| {
            let from = along(p.wall.a());
            p.opening.map(|part| Gap {
                from,
                width: along(p.wall.b()) - from,
                part,
            })
        })
        .collect();
    wall.gaps = gaps;
    let same = |(piece, _): &(WallPart, Option<usize>), p: &WallPart| {
        piece.wall == p.wall
            && piece.opening == p.opening
            && (p.opening.is_some() || piece.hides == p.hides)
    };
    let back = cut(&wall);
    (back.len() == pieces.len() && back.iter().zip(pieces).all(|(a, b)| same(a, b))).then_some(wall)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]
mod tests {
    use super::*;

    /// O desenho que perdeu, trocou ou mudou qualquer parte não passa por igual ao mapa.
    #[test]
    fn a_drawing_that_lost_anything_does_not_give_the_map_back() {
        let spoils: [fn(&mut Drawing); 7] = [
            |d| drop(d.walls.pop()),
            |d| d.walls.reverse(),
            |d| d.walls[0].thickness += 1,
            |d| drop(d.regions.pop()),
            |d| drop(d.objects.pop()),
            |d| d.width += 1,
            |d| {
                let gap = d.walls.iter_mut().flat_map(|w| &mut w.gaps).next();
                if let Some(g) = gap {
                    g.part.make.key ^= true;
                }
            },
        ];
        let mut seen = [false; 7];
        for text in [
            include_str!("../../centelha-grid/tests/fixtures/mesa/mapa-objetos.json"),
            include_str!("../../centelha-web/art/grid/mapas/taverna.json"),
        ] {
            let map = Map::from_json(text).unwrap();
            let whole = from_map(&map);
            assert!(gives_back(&whole, &map));
            for (spoil, seen) in spoils.iter().zip(&mut seen) {
                let mut d = whole.clone();
                spoil(&mut d);
                if d != whole {
                    assert!(!gives_back(&d, &map));
                    *seen = true;
                }
            }
        }
        assert_eq!(seen, [true; 7]);
    }
}
