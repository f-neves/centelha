//! A queda de quem estava na parede ou no teto (ADR 0024, seção 6).
//!
//! Quem fica Caído, desmaia ou perde o apoio está no chão assim que o evento se aplica ([`super::holds::let_go`]), no `pos`. O evento
//! [`EventKind::Fell`], logo depois dele, diz de que altura cada um caiu, onde parou, se não foi ali, e se ficou Caído por falta de lugar
//! ([`prone::land`]). É do Mestre: a vista do jogador só mostra a peça onde ela está, e nem a altura nem a queda de quem ele não vê chegam a ele.
//!
//! O Mestre que tira a peça da parede com a mão, e a peça que volta a como estava, não caem.

use super::intent::{put_up, viewer};
use super::{Board, Climber, EventKind, Hold, prone};
use crate::climb::Way;
use crate::geometry::Point;
use crate::map::Map;
use crate::tick::Order;

/// A queda de uma peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fall {
    /// A peça.
    pub piece: u32,
    /// Da parte mais baixa do corpo ao chão onde ela parou, em cm.
    pub height: i32,
    /// Onde parou, se não foi embaixo de onde estava.
    pub to: Option<Point>,
    /// Estava de pé e ficou Caída, porque não havia lugar livre.
    pub down: bool,
}

/// A maior altura de uma queda, em cm: a distância entre os extremos das alturas.
pub(super) const HEIGHT_MAX: i32 = 2 * crate::geometry::COORD_MAX;

/// As quedas que os eventos `kinds`, aplicados a `board` nesta ordem, causam. `None` sem nenhuma.
pub(super) fn of(board: &Board, map: &Map, kinds: &[EventKind]) -> Option<EventKind> {
    let goes_up = |o: &Order| match o {
        Order::Climb { route, .. } => route.iter().any(|w| !matches!(w, Way::Floor(_))),
        _ => false,
    };
    let any = board
        .climbers
        .iter()
        .any(|(&id, c)| c.hold.is_some() || board.orders.get(id).is_some_and(goes_up));
    if !any {
        return None;
    }
    let mut after = board.clone();
    let mut low: Vec<(u32, i32)> = Vec::new();
    for k in kinds {
        let fell = put_up(&mut after, map, k)?;
        if !fell.is_empty() {
            low.extend(lowest(&after, map, &fell)?);
        }
    }
    if low.is_empty() {
        return None;
    }
    let ground = map.ground();
    let landed = prone::land(after, map, &low).into_iter();
    let mut falls: Vec<Fall> = landed
        .map(|l| Fall {
            piece: l.piece,
            height: l
                .low
                .saturating_sub(ground.surface_ceil(l.to))
                .clamp(0, HEIGHT_MAX),
            to: (l.to != l.from).then_some(l.to),
            down: l.down,
        })
        .collect();
    falls.sort_unstable_by_key(|f| f.piece);
    Some(EventKind::Fell { falls })
}

/// A altura da parte mais baixa do corpo de cada peça, no apoio que ela acabou de perder.
fn lowest(board: &Board, map: &Map, fell: &[(u32, Hold)]) -> Option<Vec<(u32, i32)>> {
    let (mut up, ground) = (board.clone(), map.ground());
    let each = fell.iter().map(|&(id, hold)| {
        let c = *up.climbers.get(id)?;
        let hold = Some(hold);
        up.climbers.insert(id, Climber { hold, ..c });
        // quem caiu estava de pé
        let mut p = *up.pieces.get(id)?;
        p.standing = true;
        let body = viewer(&up, (map, &ground), (id, &p));
        Some((id, body.span(Some(&ground)).0))
    });
    each.collect()
}

/// Aplica o `despencou`: quem já está no chão vai para onde parou. `false`, e nada muda, se não casa com o estado.
pub(super) fn apply(board: &mut Board, falls: &[Fall]) -> bool {
    let ground = |f: &Fall| {
        let p = board.pieces.get(f.piece);
        let at = p.map(|p| p.pos);
        board
            .climbers
            .get(f.piece)
            .is_some_and(|c| c.hold.is_none())
            && p.is_some_and(|p| !f.down || (p.standing && p.swarm.is_none()))
            && f.to != at
            && (0..=HEIGHT_MAX).contains(&f.height)
    };
    let fits = !falls.is_empty()
        && falls.windows(2).all(|w| w[0].piece < w[1].piece)
        && falls.iter().all(ground);
    if fits {
        for f in falls {
            if let (Some(p), Some(to)) = (board.pieces.get_mut(f.piece), f.to) {
                p.pos = to;
            }
            if f.down {
                prone::apply_down(board, f.piece);
            }
        }
    }
    fits
}
