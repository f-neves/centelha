//! Por onde cada peça andou num lote (tarefa 145): a única resposta que a tela usa para animar. Com caminho, a peça anda
//! por ele; sem caminho, aparece no lugar novo. A tela nunca inventa uma linha reta.
//!
//! Hoje só se sabe o caminho da peça que o grupo acompanha: o da `movida` narrada, ou o da ordem dela, até onde ela
//! chegou quando o Tick fechou. Quando o lote trouxer o trajeto das outras, só este arquivo muda.

use centelha_grid::Point;
use centelha_grid::board::EventKind;
use centelha_grid::board::batch::ViewBatch;
use centelha_grid::board::view::{SeenPiece, View};
use centelha_grid::tick::Order;

/// O caminho de uma peça: os pontos, de onde ela estava até onde está.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trail {
    pub piece: u32,
    pub via: Vec<Point>,
}

/// Os caminhos que o lote deixa saber, entre a vista de antes e a de depois.
pub(super) fn trails(before: &View, batch: &ViewBatch, after: &View) -> Vec<Trail> {
    let ViewBatch::Diff { narration, .. } = batch else {
        return Vec::new();
    };
    let closed = narration
        .iter()
        .any(|k| matches!(k, EventKind::TickClosed { .. }));
    after
        .pieces
        .iter()
        .filter_map(|now| {
            let was = before.pieces.iter().find(|p| p.piece == now.piece)?;
            let told = narration.iter().rev().find_map(|k| match k {
                EventKind::Moved { piece, path, .. } if *piece == now.piece => Some(path.clone()),
                _ => None,
            });
            let via = match told {
                Some(path) => path,
                None if closed => ordered(was, now.pos)?,
                None => return None,
            };
            let fits =
                via.len() > 1 && via.first() == Some(&was.pos) && via.last() == Some(&now.pos);
            fits.then_some(Trail {
                piece: now.piece,
                via,
            })
        })
        .collect()
}

/// O caminho da ordem que a peça tinha, cortado onde ela chegou. Nada se ela não parou nele.
fn ordered(was: &SeenPiece, end: Point) -> Option<Vec<Point>> {
    let Some(Order::GoAlong { path, .. }) = was.own.as_ref()?.order.as_ref() else {
        return None;
    };
    let mut via = vec![was.pos];
    for &next in path {
        let &from = via.last()?;
        if on_way(from, next, end) {
            via.push(end);
            return Some(via);
        }
        via.push(next);
    }
    None
}

/// O ponto está no trecho de `a` a `b`, a menos do arredondamento ao centímetro.
fn on_way(a: Point, b: Point, p: Point) -> bool {
    let sub = |q: Point| {
        (
            i64::from(q.x()) - i64::from(a.x()),
            i64::from(q.y()) - i64::from(a.y()),
        )
    };
    let ((dx, dy), (px, py)) = (sub(b), sub(p));
    let len = dx * dx + dy * dy;
    let (along, across) = (dx * px + dy * py, dx * py - dy * px);
    p == b || (0..=len).contains(&along) && across * across <= 2 * len
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    #[test]
    fn a_point_is_on_the_way_up_to_the_rounding() {
        let (a, b) = (p(100, 100), p(400, 300));
        for on in [a, b, p(250, 200), p(249, 200), p(251, 201)] {
            assert!(on_way(a, b, on), "{on:?}");
        }
        for off in [p(250, 204), p(401, 301), p(99, 99), p(400, 100)] {
            assert!(!on_way(a, b, off), "{off:?}");
        }
        assert!(!on_way(a, a, b));
    }
}
