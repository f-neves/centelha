//! Passar pela janela aberta (regra do autor, 27/12/2026): 2 Ticks, sem teste. A peça ao alcance gasta um Tick de Preparo e
//! o Tick da Ação ([`DoorUse::Pass`]), e no fechamento deste, depois de todos andarem, aparece do outro lado.
//!
//! O caminho comum continua barrado pela janela: só esta ação a atravessa. O destino é um ponto só, em frente ao vão, o mais
//! perto de onde a peça está ([`way`]).
//!
//! Três regras do autor (27/12/2026), cada uma num lugar só: a altura do peitoril ([`window_sill_cm`]), a queda no
//! Tick da Ação ([`DoorUse::ends_with_a_fall`]), e a descida grande do outro lado, que vira queda ([`falls`]).

use std::collections::{BTreeMap, BTreeSet};

use super::intent::{blockers, may_use, minus_wall, on_top, reaches_window, walls_for};
use super::{Board, Piece, Refusal};
use crate::door::{DoorRefusal, DoorUse};
use crate::elevation::window_sill_cm;
use crate::geometry::Point;
use crate::ground::{ClimbRefusal, Ground, JumpDown, is_drop};
use crate::map::{DoorState, Map};
use crate::path::check_path;

/// O que houve com quem estava no Tick da Ação para passar por uma janela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Through {
    /// Passou.
    Passed,
    /// A janela estava fechada.
    Shut,
    /// Não havia lugar: outra peça na passagem ou no destino, ou a peça já não estava onde cabia passar.
    NoRoom,
}

/// Por onde a peça passa, sem olhar as outras: o caminho, de onde ela está ao destino, e a queda do outro lado, se há.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Way {
    pub(super) route: Vec<Point>,
    pub(super) drop: Option<JumpDown>,
}

/// O que há do outro lado da janela, para quem vai passar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    /// O chão a que a peça chega andando.
    Level,
    /// A queda, com a altura em centímetros.
    Falls(i32),
    /// O grupo não vê o chão de lá agora: se há queda, a resposta não diz. Só a do jogador
    /// ([`preview::window_ahead`](super::preview::window_ahead)) a dá.
    Unseen,
}

/// O que há do outro lado da janela do muro `wall` para a peça posta em `at`, ou por que ela não passa ali. Só lê o que é fixo:
/// nem se a janela está aberta, nem as outras peças.
pub fn window_ahead(
    board: &Board,
    map: &Map,
    (piece, at): (u32, Point),
    wall: usize,
) -> Result<Landing, Refusal> {
    let map = &*board.objects().furnish(map);
    let p = placed(board, map, (piece, at), wall)?;
    let way = way(board, (map, &map.ground()), &p, wall)?;
    Ok(way
        .drop
        .map_or(Landing::Level, |d| Landing::Falls(d.height)))
}

/// Onde a peça posta em `at` chegaria pela janela do muro `wall`, sem ler o chão de lá. As recusas são as que o lado de cá e os
/// muros já dizem.
pub(super) fn landing_point(
    board: &Board,
    map: &Map,
    (piece, at): (u32, Point),
    wall: usize,
) -> Result<Point, Refusal> {
    let p = placed(board, map, (piece, at), wall)?;
    Ok(sill(board, (map, &map.ground()), &p, wall)?.far)
}

/// A peça posta em `at`, se ela pode usar a janela e a alcança dali.
fn placed(
    board: &Board,
    map: &Map,
    (piece, at): (u32, Point),
    wall: usize,
) -> Result<Piece, Refusal> {
    let p = board.pieces.get(piece).ok_or(Refusal::UnknownPiece)?;
    if !may_use(board, map, piece, (wall, DoorUse::Pass)) {
        return Err(Refusal::Door(DoorRefusal::NotAnOpening));
    }
    if !reaches_window(board, map, (piece, at), wall) {
        return Err(Refusal::Reach);
    }
    Ok(Piece { pos: at, ..*p })
}

/// A passagem de uma peça no fechamento do Tick.
pub(super) struct Crossing {
    pub(super) piece: u32,
    pub(super) wall: usize,
    pub(super) how: Through,
    /// O caminho de quem passou.
    pub(super) way: Option<Way>,
    /// A peça que barrou.
    pub(super) by: Option<u32>,
}

/// A descida que a peça não faz andando, do outro lado da janela, vira queda, como no salto para baixo. A subida grande e o
/// paredão recusam.
fn falls(r: &ClimbRefusal) -> bool {
    is_drop(r)
}

/// Os dois lados da janela do muro `wall` para a peça `p`, e a altura do chão do lado dela.
struct Sill {
    near: Point,
    far: Point,
    floor: i32,
}

/// Os dois lados da janela para a peça `p`, se os muros a deixam passar. Não lê altura nenhuma.
fn ends(board: &Board, map: &Map, p: &Piece, wall: usize) -> Result<(Point, Point), Refusal> {
    let w = map
        .walls()
        .get(wall)
        .ok_or(Refusal::Door(DoorRefusal::NotAnOpening))?;
    let radius = p.pass_radius();
    let (near, far) = sides(p.pos, (w.a(), w.b()), radius, w.thickness()).ok_or(Refusal::Reach)?;
    let walls = walls_for(board, map, true, &[]);
    let others = minus_wall(walls.clone(), w);
    let free =
        |points: [Point; 2], walls: &[_]| check_path(radius, &points, walls, &[], &[]).is_ok();
    if !free([p.pos, near], &walls) {
        return Err(Refusal::Reach);
    }
    if map.is_solid(far) || !free([far, far], &walls) {
        return Err(Refusal::Occupied);
    }
    if !free([near, far], &others) {
        return Err(Refusal::Door(DoorRefusal::TooNarrow));
    }
    Ok((near, far))
}

/// O [`way`] que só olha os muros: nem o chão, nem o peitoril, nem as beiras.
pub(super) fn gap(board: &Board, map: &Map, p: &Piece, wall: usize) -> Result<Way, Refusal> {
    let (near, far) = ends(board, &map.without_floor(), p, wall)?;
    let mut route = vec![p.pos, near, far];
    route.dedup();
    Ok(Way { route, drop: None })
}

/// A parte de [`way`] que não lê o chão do outro lado: o vão, os muros, o peitoril e o chão até ele.
fn sill(
    board: &Board,
    (map, ground): (&Map, &Ground),
    p: &Piece,
    wall: usize,
) -> Result<Sill, Refusal> {
    let (near, far) = ends(board, map, p, wall)?;
    let floor = ground.surface_ceil(near);
    if let Some(w) = map.walls().get(wall)
        && w.base > i32::MIN
        && w.base.saturating_sub(floor) > window_sill_cm(p.height)
    {
        return Err(Refusal::Door(DoorRefusal::TooHigh));
    }
    ground
        .check_climb(p.body().steps(), &[p.pos, near])
        .map_err(Refusal::Climb)?;
    Ok(Sill { near, far, floor })
}

/// O caminho da peça `p` pela janela do muro `wall`, só com o que é fixo: o vão, os outros muros e o chão. Não olha se ela está
/// aberta, nem as outras peças. A secreta que o grupo não conhece barra como o muro, seja a peça de quem for, como no Tick.
pub(super) fn way(
    board: &Board,
    (map, ground): (&Map, &Ground),
    p: &Piece,
    wall: usize,
) -> Result<Way, Refusal> {
    let Sill { near, far, floor } = sill(board, (map, ground), p, wall)?;
    let steps = p.body().steps();
    let mut route = vec![p.pos, near, far];
    route.dedup();
    let segment = u32::try_from(route.len().saturating_sub(2)).unwrap_or(0);
    let drop = match ground.check_climb(steps, &[near, far]) {
        Ok(()) => None,
        Err(r) if falls(&r) => Some(JumpDown {
            segment,
            edge: near,
            land: far,
            height: ground.fall_height(floor, far),
        }),
        Err(r) => return Err(Refusal::Climb(ClimbRefusal { segment, ..r })),
    };
    Ok(Way { route, drop })
}

/// Em frente ao vão `a-b`, dos dois lados dele: o ponto do lado de `at` e o do outro, a 1 cm de encostar no muro de espessura
/// `thickness`. Ao longo do vão, onde o corpo cabe, o mais perto de `at`. `None` se `at` está sobre a reta do muro, ou se um
/// dos pontos sai do tabuleiro.
fn sides(at: Point, (a, b): (Point, Point), radius: i32, thickness: i32) -> Option<(Point, Point)> {
    let vec = |p: Point, q: Point| {
        (
            i64::from(q.x()) - i64::from(p.x()),
            i64::from(q.y()) - i64::from(p.y()),
        )
    };
    let ((dx, dy), (px, py)) = (vec(a, b), vec(a, at));
    // para baixo: o ponto sai no máximo mais longe do muro
    let len = (dx * dx + dy * dy).isqrt().max(1);
    let side = (dx * py - dy * px).signum();
    if side == 0 {
        return None;
    }
    let body = i64::from(radius) + (i64::from(thickness) + 1) / 2;
    let margin = body.min(len / 2);
    let along = ((px * dx + py * dy) / len).clamp(margin, len - margin);
    // o centímetro a mais cobre o arredondamento
    let off = side * (body + 1);
    let round = |n: i64| (2 * n + len).div_euclid(2 * len);
    let put = |off: i64| {
        let x = i64::from(a.x()) + round(dx * along - dy * off);
        let y = i64::from(a.y()) + round(dy * along + dx * off);
        Point::new(i32::try_from(x).ok()?, i32::try_from(y).ok()?).ok()
    };
    Some((put(off)?, put(-off)?))
}

/// O que há com quem usa uma janela em `users` no fechamento do Tick, com as peças já em `positions`, em ordem de peça.
///
/// Todas passam ao mesmo tempo, e as que se cruzam trocam de lado (o autor, 112: quem tem destinos diferentes não se
/// atrapalha). Duas para o mesmo lugar: passa a de menor número. A que não passa continua ocupando o lugar dela, e a conta se
/// refaz sem ela, até ninguém mais mudar. Barram a passagem a inimiga de pé no caminho e qualquer uma de pé no destino.
pub(super) fn crossings(
    board: &Board,
    (map, ground): (&Map, &Ground),
    positions: &BTreeMap<u32, Point>,
    users: impl Iterator<Item = (u32, usize, DoorUse)>,
) -> Vec<Crossing> {
    let mut users: Vec<(u32, usize)> = users
        .filter(|u| u.2 == DoorUse::Pass)
        .map(|u| (u.0, u.1))
        .collect();
    if users.is_empty() {
        return Vec::new();
    }
    users.sort_unstable();
    let mut now = board.clone();
    for (&id, &at) in positions {
        if let Some(p) = now.pieces.get_mut(id) {
            p.pos = at;
        }
    }
    let mut out: Vec<Crossing> = users
        .into_iter()
        .filter_map(|(piece, wall)| {
            let open = board.doors.get(wall).map(|d| d.state) == Some(DoorState::Open);
            let way = way(&now, (map, ground), now.pieces.get(piece)?, wall).ok();
            let how = match (open, &way) {
                (false, _) => Through::Shut,
                (true, None) => Through::NoRoom,
                (true, Some(_)) => Through::Passed,
            };
            Some(Crossing {
                piece,
                wall,
                how,
                way: way.filter(|_| how == Through::Passed),
                by: None,
            })
        })
        .collect();
    loop {
        let going: BTreeSet<u32> = passing(&out).map(|(id, _)| id).collect();
        let mut there = now.clone();
        for (id, way) in passing(&out) {
            if let (Some(p), Some(&end)) = (there.pieces.get_mut(id), way.route.last()) {
                p.pos = end;
            }
        }
        // a que também passa só conta onde termina, e a de menor número primeiro
        let first = passing(&out).find_map(|(id, way)| {
            let ahead = |other: u32| !going.contains(&other) || other < id;
            let q = barred(&there, map, id, way, ahead, |other| going.contains(&other))?;
            Some((id, q))
        });
        let Some((id, q)) = first else {
            return out;
        };
        for c in out.iter_mut().filter(|c| c.piece == id) {
            c.how = Through::NoRoom;
            c.way = None;
            c.by = Some(q);
        }
    }
}

fn passing(list: &[Crossing]) -> impl Iterator<Item = (u32, &Way)> {
    list.iter().filter_map(|c| Some((c.piece, c.way.as_ref()?)))
}

/// A primeira das peças de `counts` que barra a peça `id` no caminho `way`: qualquer uma no destino, e a inimiga também no
/// resto dele, salvo as de `only_end`.
pub(super) fn barred(
    board: &Board,
    map: &Map,
    id: u32,
    way: &Way,
    counts: impl Fn(u32) -> bool,
    only_end: impl Fn(u32) -> bool,
) -> Option<u32> {
    let p = board.pieces.get(id)?;
    let end = *way.route.last()?;
    let list = blockers(board, map, Some(id), p);
    let hits = |other: &(u32, crate::geometry::Shape)| {
        let ally = board.pieces.get(other.0).is_some_and(|q| q.side == p.side);
        on_top(p.radius, end, std::slice::from_ref(other))
            .next()
            .is_some()
            || (!ally
                && !only_end(other.0)
                && check_path(p.radius, &way.route, &[], &[other.1], &[]).is_err())
    };
    list.iter()
        .find(|o| counts(o.0) && hits(o))
        .map(|&(other, _)| other)
}
