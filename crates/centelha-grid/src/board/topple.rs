//! Tombar um objeto (regra do autor, 29/12/2026; ADR 0019). É uma ação de 4 Ticks ([`TOPPLE_TIMING`]), de quem já está encostado, e o
//! objeto cai no Tick da Ação. Fora da luta, na hora.
//!
//! **O que não deixa o objeto cair não recusa o pedido.** O peso, o muro, a borda do mapa e o outro objeto no caminho só se conferem na
//! queda: quem pediu gasta os Ticks, e o objeto não tomba, sem dizer por quê. A recusa contaria o que o grupo não vê.
//!
//! **Quem está sob a queda** sai dela para o lugar livre mais perto, tenha se esquivado ou não: a rolagem é da mesa, e quem é pego fica
//! Caído ali. Por isso nada fica pendente no estado.

use std::collections::BTreeSet;

use super::intent::{blockers, clock, own, walls_for};
use super::objects::{Disc, Objects, disc, near, overlaps};
use super::prone::{Glance, Sight, Spots, in_order};
use super::{Board, EventKind, Owner, Piece, Refusal, Role};
use crate::clock::{Action, ActionKind, ById, ClockEvent};
use crate::geometry::{Dir, Point, dist2};
use crate::map::{Map, ObjectKind, Pose};
use crate::rules::{CLOSE_CM, topples};
use crate::timing::{TOPPLE_TIMING, TimingPhase};

/// Quantas peças podem estar tombando ao mesmo tempo, contadas à parte as de jogador e as do Mestre: o fechamento do Tick cabe nos eventos
/// de um pedido só, e a recusa do jogador não conta as que ele não vê.
pub const TOPPLES_MAX: usize = 32;

/// Até onde, a partir do contorno do objeto caído, a borda da base de quem sai de baixo dele pode ficar, em cm.
const BESIDE: i32 = 100;

/// A peça começa a tombar o objeto de contorno `outline` para o lado `to`; fora da luta, ele cai já. O objeto é o que a peça alcança
/// (a conta é a do golpe no objeto).
pub(super) fn topple(
    board: &Board,
    bare: &Map,
    role: Role,
    (piece, target, to): (u32, &super::objects::Standing<'_>, Dir),
) -> Result<Vec<EventKind>, Refusal> {
    use super::objects::ObjectRefusal::{Broken, Fallen, TooHeavy};
    let p = own(board, role, piece)?;
    if target.is_broken() {
        return Err(Refusal::Object(Broken));
    }
    if target.fallen.is_some() {
        return Err(Refusal::Object(Fallen));
    }
    // pelo tipo, que o grupo vê, e não pelo peso, que só o Mestre sabe
    if target.object.kind == ObjectKind::Statue {
        return Err(Refusal::Object(TooHeavy));
    }
    if board.clock.phase(piece).is_none() {
        let who = [(piece, target.id, to)];
        let glance = Glance::new(board, bare, discs(board, bare, &who));
        return Ok(fell(board, bare, &glance, &who));
    }
    let player = |p: &Piece| matches!(p.owner, Owner::Player(_));
    let alike = |id: &u32| {
        board
            .pieces
            .get(*id)
            .is_some_and(|q| player(q) == player(p))
    };
    let ids = board.clock.piece_ids().filter(|&id| is_toppling(board, id));
    if ids.filter(alike).count() >= TOPPLES_MAX {
        return Err(Refusal::ManyTopples);
    }
    let action = Action {
        timing: TOPPLE_TIMING,
        kind: ActionKind::Topple(Some((target.id, to))),
    };
    Ok(vec![clock(
        board,
        bare,
        ClockEvent::Declare { piece, action },
    )?])
}

/// O que a peça ainda vai tombar: está no Preparo ou no Tick da Ação.
fn aim(board: &Board, piece: u32) -> Option<(u32, u32, Dir)> {
    let ActionKind::Topple(Some((id, to))) = board.clock.action(piece)?.kind else {
        return None;
    };
    let phase = board.clock.phase(piece)?;
    matches!(phase, TimingPhase::Windup | TimingPhase::Blow(_)).then_some((piece, id, to))
}

/// A peça está tombando um objeto, e ele ainda não caiu.
pub(super) fn is_toppling(board: &Board, piece: u32) -> bool {
    let kind = board.clock.action(piece).map(|a| a.kind);
    let phase = board.clock.phase(piece);
    matches!(kind, Some(ActionKind::Topple(_)))
        && matches!(phase, Some(TimingPhase::Windup | TimingPhase::Blow(_)))
}

/// Quem tomba já, com o objeto e o rumo: as peças `ids` que estavam a fazer isso.
pub(super) fn aims(board: &Board, ids: impl Iterator<Item = u32>) -> Vec<(u32, u32, Dir)> {
    ids.filter_map(|id| aim(board, id)).collect()
}

/// Quem tomba no fechamento deste Tick, em ordem de número.
pub(super) fn now(board: &Board) -> Vec<(u32, u32, Dir)> {
    let blow = |id: &u32| matches!(board.clock.phase(*id), Some(TimingPhase::Blow(_)));
    aims(board, board.clock.piece_ids().filter(blow))
}

/// O contorno do objeto `id` caído para o lado `to`, de onde ele está.
fn laid(objects: &Objects, bare: &Map, id: u32, to: Dir) -> Option<Pose> {
    let s = objects.standing(bare).find(|s| s.id == id)?;
    let s = Some(s).filter(|s| s.fallen.is_none() && !s.is_broken())?;
    let pose = objects.kept(id).and_then(|k| k.pose.as_ref());
    let (center, turn) = match pose {
        Some(p) => (p.center, p.turn),
        None => (s.object.center()?, Dir::new(1, 0).ok()?),
    };
    let size = (bare.width(), bare.height());
    s.object.posed((center, turn, Some(to)), size)
}

/// Os círculos em que a queda de `who` olha o que o grupo vê: quem tomba, e tudo a que quem está na faixa pode ir.
pub(super) fn discs(board: &Board, bare: &Map, who: &[(u32, u32, Dir)]) -> Vec<Disc> {
    let mut out = Vec::new();
    let body = |p: &Piece| (p.pos, p.radius);
    for &(piece, id, to) in who {
        out.extend(board.pieces.get(piece).map(body));
        let Some(pose) = laid(&board.objects, bare, id, to) else {
            continue;
        };
        let strip = disc(&pose.outline);
        for (_, p) in board.pieces.iter() {
            let far = i64::from(strip.1) + i64::from(p.radius);
            if dist2(strip.0, p.pos) <= far * far {
                out.push((p.pos, reach(&pose.outline, p) + p.radius));
            }
        }
    }
    out
}

/// Até onde a peça na faixa `outline` procura lugar: o outro lado dela, e mais o [`BESIDE`]. Arredonda para cima, para quase todas
/// procurarem pela mesma grade.
fn reach(outline: &[Point], p: &Piece) -> i32 {
    const ROUND: i32 = 50;
    let far = |q: &Point| dist2(*q, p.pos).unsigned_abs().isqrt();
    let far = outline.iter().map(far).max().unwrap_or(0);
    let far = i32::try_from(far).unwrap_or(0) + p.radius + BESIDE;
    (far / ROUND + 1) * ROUND
}

/// O objeto de `aim` cai agora, com os que já caíram em `fallen`? O lugar dele, se cai. `walls` são os muros, sem os objetos.
fn lands(
    fallen: &Board,
    bare: &Map,
    walls: &[crate::path::Wall],
    (piece, id, to): (u32, u32, Dir),
) -> Option<Pose> {
    let p = fallen.pieces.get(piece)?;
    let pose = laid(&fallen.objects, bare, id, to)?;
    let mut standing = fallen.objects.standing(bare);
    let s = standing.find(|s| s.id == id)?;
    let free = near(&bare.ground(), p, &s, CLOSE_CM)
        && topples(p.overhead_lift, s.object.weight()?)
        && !walls
            .iter()
            .any(|w| overlaps(&pose.outline, &[w.a(), w.b()]))
        && !fallen
            .objects
            .standing(bare)
            .any(|o| o.id != id && !o.is_broken() && overlaps(&pose.outline, o.outline));
    free.then_some(pose)
}

/// Os objetos que as peças `who` tombam caem todos juntos, no estado `end`: um `tombou` por objeto que caiu, e um `nao_tombou` com as
/// peças que não conseguiram. `bare` é o mapa sem os objetos no lugar, e `glance`, o que o grupo vê antes da queda.
///
/// As quedas se resolvem na ordem do [`in_order`]: quem o grupo não vê vem depois, e no mesmo lugar só cai a primeira. Quem está sob mais de
/// uma muda de lugar uma vez só, para fora de todas, e nas outras vai só o número dela.
pub(super) fn fell(
    end: &Board,
    bare: &Map,
    glance: &Glance<'_>,
    who: &[(u32, u32, Dir)],
) -> Vec<EventKind> {
    let walls = walls_for(end, bare, true, &[]);
    let mut after = end.clone();
    // sem os que caem: é por onde passa quem sai de baixo
    let mut open = end.clone();
    let mut falls: Vec<Fall> = Vec::new();
    let mut failed = Vec::new();
    for piece in in_order(end, who.iter().map(|w| w.0).collect(), glance) {
        let Some(&aim) = who.iter().find(|w| w.0 == piece) else {
            continue;
        };
        let pose = lands(&after, bare, &walls, aim);
        let Some(pose) = pose.filter(|pose| after.objects.topple(bare, aim.1, pose)) else {
            failed.push(piece);
            continue;
        };
        open.objects.lift_out(aim.1);
        let caught = Objects::beneath(end, bare, aim.1, &pose);
        falls.push(Fall {
            piece,
            id: aim.1,
            pose,
            caught,
        });
    }
    let mut places = places(after, &open, bare, glance, &falls);
    let mut out = Vec::new();
    for fall in falls {
        let mut stuck = Vec::new();
        let place = |who: u32| {
            // só a primeira queda a tira do lugar
            let first = places.remove(who);
            if first == Some(None) {
                stuck.push(who);
            }
            (who, first.flatten())
        };
        let caught = fall.caught.into_iter().map(place).collect();
        out.push(EventKind::Toppled {
            piece: fall.piece,
            id: fall.id,
            pose: fall.pose,
            caught,
            stuck,
        });
    }
    failed.sort_unstable();
    if !failed.is_empty() {
        out.push(EventKind::NotToppled { pieces: failed });
    }
    out
}

/// Um objeto que caiu.
struct Fall {
    /// Quem o tombou.
    piece: u32,
    /// O número dele.
    id: u32,
    /// Como ficou.
    pose: Pose,
    /// Quem estava embaixo.
    caught: Vec<u32>,
}

/// Para onde vai cada uma das peças que as quedas `falls` pegam; `None` é a que não tem lugar. `after` é o estado com os objetos já
/// caídos, e `open`, o estado sem eles.
///
/// O lugar é o livre mais perto de onde ela estava, com a base a até [`BESIDE`] do contorno. No caminho até ele contam os muros e os
/// objetos que o grupo conhece, e não as peças: quem sai de baixo passa por entre elas. Quem ainda está embaixo não toma o lugar de ninguém.
fn places(
    mut after: Board,
    open: &Board,
    bare: &Map,
    glance: &Glance<'_>,
    falls: &[Fall],
) -> ById<Option<Point>> {
    let mut strips: ById<&[Point]> = ById::new();
    for f in falls.iter().rev() {
        for &who in &f.caught {
            strips.insert(who, &f.pose.outline);
        }
    }
    let mut waiting: BTreeSet<u32> = strips.iter().map(|(&id, _)| id).collect();
    let before = after.clone();
    let (map, open_map) = (before.objects.furnish(bare), open.objects.furnish(bare));
    let sight = Sight::new(&before, &map, glance);
    let way = Sight::new(open, &open_map, glance);
    let mut out = ById::new();
    for id in in_order(&before, waiting.iter().copied().collect(), glance) {
        let (Some(&p), Some(&strip)) = (before.pieces.get(id), strips.get(id)) else {
            continue;
        };
        waiting.remove(&id);
        let mut others = blockers(&after, Some(id), &p);
        others.retain(|o| !waiting.contains(&o.0));
        let spots = Spots::among(&after, &map, (id, &p), &sight, others);
        let to = spots.beside((strip, BESIDE), &way, reach(strip, &p));
        out.insert(id, to);
        if let (Some(to), Some(q)) = (to, after.pieces.get_mut(id)) {
            q.pos = to;
        }
    }
    out
}

/// O objeto cai, e quem estava embaixo muda de lugar. Quem não tinha para onde ir fica onde está, Caído, e o enxame, que não cai, só fica.
/// `false`, sem mexer em nada, se o evento não casa com o estado.
pub(super) fn apply(
    board: &mut Board,
    map: &Map,
    (piece, id, pose): (u32, u32, &Pose),
    (caught, stuck): (&[(u32, Option<Point>)], &[u32]),
) -> bool {
    let under = |id: &u32| caught.binary_search_by_key(id, |c| c.0);
    let fits = board.pieces.contains(piece)
        && caught.windows(2).all(|w| w[0].0 < w[1].0)
        && caught.iter().all(|c| board.pieces.contains(c.0))
        && stuck.windows(2).all(|w| w[0] < w[1])
        && stuck
            .iter()
            .all(|id| under(id).is_ok_and(|i| caught[i].1.is_none()));
    if !fits || !board.objects.topple(map, id, pose) {
        return false;
    }
    for &(who, to) in caught {
        if let (Some(p), Some(to)) = (board.pieces.get_mut(who), to) {
            p.pos = to;
        }
    }
    for &who in stuck {
        if let Some(p) = board.pieces.get_mut(who) {
            p.standing &= p.swarm.is_some();
        }
    }
    true
}
