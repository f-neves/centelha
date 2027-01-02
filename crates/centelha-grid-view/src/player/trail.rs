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
                // a peça parada não anda, mesmo com ordem
                None if closed && was.pos != now.pos => ordered(was, now.pos)?,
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
    let path = match was.own.as_ref()?.order.as_ref()? {
        Order::GoAlong { path, .. } | Order::Use { path, .. } => path.as_slice(),
        // o motor anda até ele em linha reta, como num caminho de um ponto só
        Order::GoTo { dest, .. } => std::slice::from_ref(dest),
        Order::Approach { .. } | Order::Follow { .. } | Order::Climb { .. } => return None,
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
    p == b || len > 0 && (0..=len).contains(&along) && across * across <= 2 * len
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

    /// A ordem de um caminho de dois trechos, e onde a peça parou nele.
    #[test]
    fn the_ordered_path_is_cut_where_the_piece_stopped() {
        use super::super::tests::fixture;
        let view = fixture("lotes/17.json")["vista_anterior"].to_string();
        let view = centelha_grid::board::wire::view_from_json(&view).unwrap();
        let mut was = view
            .pieces
            .iter()
            .find(|p| p.own.is_some())
            .unwrap()
            .clone();
        was.pos = p(100, 100);
        let mut go = |order: Option<Order>, end| {
            was.own.as_mut().unwrap().order = order;
            ordered(&was, end)
        };
        let along = || {
            Some(Order::GoAlong {
                path: vec![p(100, 100), p(200, 100), p(200, 300)],
                speed: 250,
                jump: false,
            })
        };
        let (start, corner) = (p(100, 100), p(200, 100));
        assert_eq!(
            go(along(), p(150, 100)),
            Some(vec![start, start, p(150, 100)])
        );
        assert_eq!(
            go(along(), p(200, 180)),
            Some(vec![start, start, corner, p(200, 180)])
        );
        // fora do caminho, ou sem ordem de caminho: não se sabe por onde foi
        assert_eq!(go(along(), p(160, 160)), None);
        assert_eq!(go(None, p(150, 100)), None);
        let follow = Order::Follow {
            target: 1,
            speed: 250,
        };
        assert_eq!(go(Some(follow), p(150, 100)), None);
    }

    /// O que não foi andado não se anima: a peça reposicionada, mesmo com uma ordem que passaria por ali, e a `movida`
    /// cujas pontas não são o lugar de antes e o de depois.
    #[test]
    fn what_was_not_walked_is_not_shown_walking() {
        use super::super::tests::fixture;
        let view = fixture("lotes/17.json")["vista_anterior"].to_string();
        let mut before = centelha_grid::board::wire::view_from_json(&view).unwrap();
        let i = before.pieces.iter().position(|p| p.own.is_some()).unwrap();
        let (from, middle, end) = (p(100, 100), p(150, 100), p(200, 100));
        before.pieces[i].pos = from;
        before.pieces[i].own.as_mut().unwrap().order = Some(Order::GoTo {
            dest: end,
            speed: 250,
            jump: false,
        });
        let piece = before.pieces[i].piece;
        let mut after = before.clone();
        after.pieces[i].pos = middle;
        let batch = |narration| ViewBatch::Diff {
            audience: before.audience,
            changes: Vec::new(),
            narration,
        };
        let closed = || EventKind::TickClosed {
            tick: 1,
            positions: Vec::new(),
            refused: Vec::new(),
            drops: Vec::new(),
            more: centelha_grid::board::TickMore::default(),
        };
        let walked = |path| EventKind::Moved {
            piece,
            path,
            cost: 0,
            hold: None,
        };
        let shown = |narration| trails(&before, &batch(narration), &after);
        // com o Tick fechado, a ordem explica o lugar novo; sem ele, não
        let by_order = vec![Trail {
            piece,
            via: vec![from, middle],
        }];
        assert_eq!(shown(vec![closed()]), by_order);
        assert_eq!(shown(Vec::new()), Vec::new());
        // a `movida` que casa, e as que não casam numa ponta ou na outra
        assert_eq!(shown(vec![walked(vec![from, middle])]), by_order);
        for path in [vec![from, end], vec![end, middle], vec![middle]] {
            assert_eq!(shown(vec![walked(path)]), Vec::new());
        }
    }
}
