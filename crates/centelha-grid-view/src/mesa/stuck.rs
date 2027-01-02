//! A peça que vai ao encontro de outra, ou a segue, e não sai do lugar (tarefa 176). O motor guarda a ordem dela e anda em linha
//! reta: sem ninguém mexer em nada, ela fica ali, Tick após Tick. O registro do Mestre diz uma vez em quê ela parou, e cala
//! enquanto for a mesma coisa.

use centelha_grid::board::{Board, Event, EventKind, Going, Hold};
use centelha_grid::clock::MoveRefusal;
use centelha_grid::map::{DoorState, Map, ObjectKind};
use centelha_grid::tick::Order;

use super::Table;
use crate::combat::capital;
use crate::menu::opening_noun;
use crate::scene::dist_to_segment;

/// O que está na frente da peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Front {
    /// Nada: ela chegou à distância em que a ordem para.
    There,
    Piece(u32),
    Object(ObjectKind),
    /// O muro, ou a porta fechada, de número tal.
    Wall(usize),
    /// A tela não achou o quê: um degrau, a beira do chão.
    Unknown,
}

/// A peça com a ordem de mirar `target`, parada no lugar durante um Tick inteiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Stuck {
    pub piece: u32,
    target: u32,
    front: Front,
}

/// Quanto à frente da peça se procura o que a barrou, em metros: o motor a para a até 2 cm do obstáculo, e de lado um pouco mais.
const AHEAD_M: f32 = 0.1;

/// A folga da distância em que a ordem para, em metros.
const SLACK_M: f32 = 0.03;

/// As peças paradas assim no evento `k`, o fechamento de um Tick, que leva de `before` a `after`. A que não podia andar nesta fase
/// não conta: a linha do Tick já diz por quê.
pub(super) fn stuck(map: &Map, before: &Board, after: &Board, k: &EventKind) -> Vec<Stuck> {
    let EventKind::TickClosed { refused, more, .. } = k else {
        return Vec::new();
    };
    let still = |g: &Going| {
        let Going::Same { piece, .. } = *g else {
            return None;
        };
        let (Order::Approach { target, .. } | Order::Follow { target, .. }) =
            before.orders().get(piece)?
        else {
            return None;
        };
        let stayed = before.pieces().get(piece)?.pos == after.pieces().get(piece)?.pos;
        let could = refused.iter().all(|r| r.0 != piece);
        (stayed && could).then(|| Stuck {
            piece,
            target: *target,
            front: front(map, after, piece, *target, before.orders().get(piece)),
        })
    };
    more.going.iter().filter_map(still).collect()
}

/// O que está na frente da peça `id` na linha reta até `target`.
fn front(map: &Map, board: &Board, id: u32, target: u32, order: Option<&Order>) -> Front {
    let (Some(p), Some(q)) = (board.pieces().get(id), board.pieces().get(target)) else {
        return Front::Unknown;
    };
    let m = |cm: i32| cm as f32 / 100.0;
    let spot = |at: centelha_grid::Point| (m(at.x()), m(at.y()));
    let (from, to) = (spot(p.pos), spot(q.pos));
    let far = (to.0 - from.0).hypot(to.1 - from.1);
    let radius = m(p.swarm.unwrap_or(p.radius));
    let stop = match order {
        Some(Order::Approach { .. }) => m(p.reach.max(0)),
        _ => 0.0,
    };
    if far <= radius + m(q.radius) + stop + SLACK_M {
        return Front::There;
    }
    let step = (AHEAD_M / far).min(1.0);
    let next = (
        from.0 + (to.0 - from.0) * step,
        from.1 + (to.1 - from.1) * step,
    );
    // quem está na parede ou no teto só barra se desce até a altura do corpo dela
    let low = |other: u32, o: &centelha_grid::board::Piece| {
        let hold = board.climbers().get(other).and_then(|c| c.hold);
        let under = match hold {
            None => return true,
            Some(Hold::Wall { z, .. }) => z - o.radius,
            Some(Hold::Ceiling { z }) => z - o.height,
        };
        under < map.ground().surface_ceil(o.pos).saturating_add(p.height)
    };
    // quanto falta para o corpo encostar em cada coisa: o que barra é o que ele já invadiria um passo adiante
    let others = board.pieces().iter().filter(|&(&other, o)| {
        other != id && other != target && o.side != p.side && o.body().solid() && low(other, o)
    });
    let pieces = others.map(|(&other, o)| {
        let at = spot(o.pos);
        let gap = dist_to_segment(next, at, at) - radius - m(o.radius);
        (gap, Front::Piece(other))
    });
    let standing = board.objects().standing(map).filter(|s| !s.is_broken());
    let objects = standing.flat_map(|s| {
        let ends = s.outline.iter().cycle().skip(1);
        let sides = s.outline.iter().zip(ends);
        let gap = |(a, b): (&centelha_grid::Point, &centelha_grid::Point)| {
            dist_to_segment(next, spot(*a), spot(*b)) - radius
        };
        let kind = Front::Object(s.object.kind);
        sides.map(move |side| (gap(side), kind)).collect::<Vec<_>>()
    });
    let open = |wall: usize| {
        let door = board.doors().get(wall);
        door.is_some_and(|d| d.state == DoorState::Open)
    };
    let walls = map.walls().iter().enumerate().filter(|(i, _)| !open(*i));
    let walls = walls.map(|(i, w)| {
        let gap = dist_to_segment(next, spot(w.a()), spot(w.b())) - radius;
        (gap - m(w.thickness()) / 2.0, Front::Wall(i))
    });
    let near = pieces.chain(objects).chain(walls).filter(|c| c.0 < 0.0);
    near.min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(Front::Unknown, |c| c.1)
}

/// "numa mesa", "num barril".
const fn on_object(kind: ObjectKind) -> &'static str {
    match kind {
        ObjectKind::Chair => "numa cadeira",
        ObjectKind::Table => "numa mesa",
        ObjectKind::OakTable => "numa mesa de carvalho",
        ObjectKind::Crate => "num caixote ou baú",
        ObjectKind::BoundChest => "num baú com ferragens",
        ObjectKind::Barrel => "num barril",
        ObjectKind::Shelf => "numa estante",
        ObjectKind::Statue => "numa estátua",
    }
}

impl Table {
    /// As linhas do registro depois da do evento `e`, com as ordens que seguem ([`Table::going_lines`]). A peça que mira outra e
    /// não saiu do lugar tem a sua, uma vez só: nada, enquanto ela está parada na mesma coisa, pela mesma ordem.
    pub fn going_told(&self, e: &Event) -> Vec<String> {
        let now = self.at(e.seq).map(|(c, _)| self.tick_facts(c, e.seq).stuck);
        let now = now.unwrap_or_default();
        if now.is_empty() {
            return self.going_lines(&e.kind);
        }
        let old = self.valid_before(e.seq);
        let last = old
            .iter()
            .rposition(|e| matches!(e.kind, EventKind::TickClosed { .. }));
        let (was, since) = last.map_or((Vec::new(), &[][..]), |i| {
            let seq = old[i].seq;
            let facts = self.at(seq).map(|(c, _)| self.tick_facts(c, seq));
            (facts.unwrap_or_default().stuck, &old[i + 1..])
        });
        let again = |id: u32| {
            let given =
                |e: &&Event| matches!(e.kind, EventKind::Ordered { piece, .. } if piece == id);
            since.iter().any(given)
        };
        let fresh = now
            .iter()
            .filter(|s| !was.contains(s) || again(s.piece))
            .map(|s| self.stuck_line(s));
        let quiet: Vec<u32> = now.iter().map(|s| s.piece).collect();
        fresh.chain(self.going_but(&e.kind, &quiet)).collect()
    }

    /// As recusas do Tick `seq` que ainda não se disseram: a mesma ordem, recusada pelo mesmo motivo que no Tick de antes, cala.
    pub(super) fn fresh_refusals(
        &self,
        seq: u64,
        refused: &[(u32, MoveRefusal)],
    ) -> Vec<(u32, MoveRefusal)> {
        if refused.is_empty() {
            return Vec::new();
        }
        let old = self.valid_before(seq);
        let last = old
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, e)| match &e.kind {
                EventKind::TickClosed { refused, .. } => Some((i, refused)),
                _ => None,
            });
        let Some((at, was)) = last else {
            return refused.to_vec();
        };
        let given = |id: u32| {
            let mut since = old.iter().skip(at + 1);
            since.any(|e| matches!(e.kind, EventKind::Ordered { piece, .. } if piece == id))
        };
        let fresh = refused.iter().filter(|r| !was.contains(r) || given(r.0));
        fresh.copied().collect()
    }

    fn stuck_line(&self, s: &Stuck) -> String {
        let (who, of) = (capital(&self.who(s.piece)), self.of(s.target));
        let on = match s.front {
            Front::There => return format!("{who} está junto {of}, e a ordem segue."),
            Front::Unknown => return format!("{who} parou a caminho {of}, e a ordem segue."),
            Front::Piece(id) => self.on(id),
            Front::Object(kind) => on_object(kind).to_owned(),
            Front::Wall(w) if self.board().doors().get(w).is_some() => {
                format!("numa {}", opening_noun(self.map(), w))
            }
            Front::Wall(_) => "num muro".to_owned(),
        };
        format!("{who} parou {on}, a caminho {of}. A ordem segue.")
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::board::{Intent, Owner};
    use centelha_grid::clock::Mode;

    use super::super::{NewPiece, close_tick_intent, place_intent, reposition_intent, undo_intent};
    use super::*;
    use crate::orders::{Aim, aim, stop_intent};

    /// Um salão em corredores sem volta, cada um fechado por uma mesa, um muro baixo ou uma porta; no de y = 1300, uma peça
    /// cabe e duas não.
    const HALL: &str = r#"{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":3000,"altura":1600,
        "regioes":[{"tipo":"piso","pontos":[[0,0],[3000,0],[3000,1600],[0,1600]]}],"muros":[
        {"de":[0,400],"ate":[3000,400],"espessura":10,"tapa":true},
        {"de":[1000,400],"ate":[1000,800],"espessura":10,"tapa":false},
        {"de":[0,800],"ate":[3000,800],"espessura":10,"tapa":true},
        {"de":[1000,800],"ate":[1000,900],"espessura":10,"tapa":true},
        {"de":[1000,1000],"ate":[1000,1240],"espessura":10,"tapa":true},
        {"de":[0,1240],"ate":[3000,1240],"espessura":10,"tapa":true},
        {"de":[0,1360],"ate":[3000,1360],"espessura":10,"tapa":true},
        {"de":[1000,900],"ate":[1000,1000],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"}],
        "beiras":[],"objetos":[{"tipo":"mesa","pontos":[[950,10],[1050,10],[1050,390],[950,390]],"altura":80}]}"#;

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    fn go(t: &mut Table, i: &Intent) -> Vec<Event> {
        let events = t.preview(i).unwrap();
        t.take_fresh(events).unwrap()
    }

    fn chase(t: &mut Table, how: Aim) {
        let i = aim(t.board(), 1, 2, how).unwrap();
        go(t, &i);
    }

    /// O lobo (1) a caminho de Ana (2), na faixa `y`, com a peça 3, de outro lado, em `third`.
    fn lane(y: i32, third: Option<Point>, how: Aim) -> Table {
        let mut t = Table::open(HALL, Mode::Pgr, "[]").unwrap();
        let all = [(1, p(700, y), 1), (2, p(1500, y), 0)];
        for (id, at, side) in all.into_iter().chain(third.map(|at| (3, at, 0))) {
            let new = NewPiece {
                at,
                side,
                owner: Owner::Master,
                hidden: false,
            };
            go(&mut t, &place_intent(id, &new).unwrap());
        }
        let rolls = vec![(1, 30, 6), (2, 30, 6)];
        go(&mut t, &Intent::Initiative { rolls });
        for _ in 0..3 {
            go(&mut t, &close_tick_intent());
        }
        for (id, name) in [(1, "Lobo"), (2, "Ana"), (3, "Beto")] {
            t.people_mut().named(id, name);
        }
        chase(&mut t, how);
        t
    }

    fn tick(t: &mut Table) -> Vec<String> {
        let e = go(t, &close_tick_intent());
        t.going_told(&e[0])
    }

    const NONE: [&str; 0] = [];

    /// Anda até parar, e diz uma vez em quê. Depois, nada, Tick após Tick.
    fn told_once(t: &mut Table) -> String {
        let mut said = tick(t);
        for _ in 0..12 {
            if said != ["Segue com a ordem: Lobo."] {
                break;
            }
            said = tick(t);
        }
        assert_eq!(said.len(), 1, "{said:?}");
        for _ in 0..3 {
            assert_eq!(tick(t), NONE);
        }
        said.remove(0)
    }

    #[test]
    fn the_stuck_piece_says_once_what_it_ran_into() {
        let third = Some(p(1000, 1300));
        for (y, want) in [
            (200, "numa mesa"),
            (600, "num muro"),
            (950, "numa porta"),
            (1300, "em Beto"),
        ] {
            let mut t = lane(y, third, Aim::Approach);
            assert_eq!(
                told_once(&mut t),
                format!("Lobo parou {want}, a caminho de Ana. A ordem segue.")
            );
            assert!(t.piece(1).unwrap().pos.x() < 1000);
        }
        for how in [Aim::Approach, Aim::Follow] {
            let mut t = lane(1500, None, how);
            let said = told_once(&mut t);
            assert_eq!(said, "Lobo está junto de Ana, e a ordem segue.");
        }
    }

    /// O que muda volta a ser dito: a mesma ordem dada de novo, outro obstáculo, o caminho livre. O Tick desfeito não conta.
    #[test]
    fn what_changes_is_told_again() {
        let third = Some(p(1000, 1300));
        let mut t = lane(1300, third, Aim::Approach);
        let first = told_once(&mut t);
        chase(&mut t, Aim::Approach);
        assert_eq!(tick(&mut t).concat(), first);
        assert_eq!(tick(&mut t), NONE);
        // desfeitos os dois, o primeiro fechado de novo é o que fala
        for _ in 0..2 {
            let seq = t.last_valid().unwrap();
            go(&mut t, &undo_intent(seq));
        }
        assert_eq!(tick(&mut t), [first]);
        go(&mut t, &reposition_intent(3, p(1200, 1100)));
        assert_eq!(tick(&mut t), ["Segue com a ordem: Lobo."]);
        // quem recebe a ordem de parar não está preso
        let mut t = lane(200, None, Aim::Approach);
        told_once(&mut t);
        let stop = stop_intent(t.board(), 1).unwrap();
        go(&mut t, &stop);
        assert_eq!(tick(&mut t), NONE);
    }

    /// O registro lido do zero deduz o mesmo que a tela aberta, e diz as mesmas linhas.
    #[test]
    fn the_page_that_opens_now_tells_the_same() {
        let mut t = lane(200, None, Aim::Approach);
        told_once(&mut t);
        let mut whole = Table::open(HALL, Mode::Pgr, "[]").unwrap();
        whole.take(t.log()).unwrap();
        whole.tick_facts.borrow_mut().clear();
        for (id, name) in [(1, "Lobo"), (2, "Ana")] {
            whole.people_mut().named(id, name);
        }
        for e in t.log() {
            assert_eq!(whole.going_told(e), t.going_told(e));
        }
    }

    /// A ordem que espera o golpe é recusada a cada Tick: a linha diz uma vez, e de novo só se algo mudar.
    #[test]
    fn the_order_that_waits_for_the_blow_is_refused_once() {
        use centelha_grid::clock::{Action, ActionKind};
        use centelha_grid::timing::Timing;
        let mut t = lane(1300, None, Aim::Approach);
        let kind = ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        };
        let timing = Timing::new(1, 4, 2).unwrap();
        let action = Action { timing, kind };
        go(&mut t, &Intent::Declare { piece: 1, action });
        let close = |t: &mut Table| {
            let fresh = go(t, &close_tick_intent());
            let refused = matches!(&fresh[0].kind, EventKind::TickClosed { refused, .. } if !refused.is_empty());
            (refused, t.rows(&fresh)[0].text.contains("foi recusada"))
        };
        // o Preparo anda; o Golpe, de 4 Ticks, recusa a mesma ordem em cada um
        let seen: Vec<_> = (0..5).map(|_| close(&mut t)).collect();
        let want = [
            (false, false),
            (true, true),
            (true, false),
            (true, false),
            (true, false),
        ];
        assert_eq!(seen, want);
        // desfeito e fechado de novo, o Tick continua calado
        let seq = t.last_valid().unwrap();
        go(&mut t, &undo_intent(seq));
        assert_eq!(close(&mut t), (true, false));
    }
}
