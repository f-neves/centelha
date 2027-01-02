//! A ordem por trechos no tabuleiro (ADR 0024, fatia 3): quem a recebe, o Tick de quem está fora do chão, e o que o evento diz dele.
//!
//! O caminho se anda em [`crate::climb`], e quem barra quem é do [`crate::tick`]. Aqui entram o estado da mesa e o mapa.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::holds::{self, Face, Hold};
use super::intent::{Going, Intent, Refusal, halts, own, target};
use super::shown::Faces;
use super::{Board, Piece, ROUTE_MAX, Role, TICK_PATH_POINTS_MAX, vitals};
use crate::climb::{self, Pose, Rate, Site, Solid, Walk, Way};
use crate::clock::Clock;
use crate::geometry::{COORD_MAX, Point};
use crate::map::Map;
use crate::run::Runs;
use crate::tick::{
    Body, Chase, Climbed, Field, Order, TICK_END, TickOutcome, Ups, resolve_tick_up, resolve_whole,
};

/// Quem passou pela parede ou pelo teto num Tick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rested {
    /// Onde se apoia no fim. `None` no chão.
    pub hold: Option<Hold>,
    /// Por onde andou, trecho a trecho. É só o desenho, e nenhuma regra o lê. Vazio no tabuleiro com mais de [`super::TICK_PATHS_MAX`] peças, e
    /// na peça que passou por mais de [`TICK_PATH_POINTS_MAX`] lugares, com cada trecho além do primeiro contando por dois.
    pub legs: Vec<Leg>,
}

/// Um trecho andado: o apoio, e em cada lugar os dois números dele e o instante, de 0 a [`TICK_END`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leg {
    /// O apoio.
    pub on: On,
    /// `[x, y, t]` no chão e no teto, `[s, z, t]` na parede.
    pub points: Vec<(i32, i32, u16)>,
}

/// O apoio de um trecho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum On {
    /// O chão.
    Floor,
    /// Uma face de um muro, no mapa do Mestre.
    Wall(usize, Face),
    /// O teto.
    Ceiling,
}

impl On {
    fn of(hold: Option<Hold>) -> Self {
        match hold {
            None => Self::Floor,
            Some(Hold::Wall { wall, face, .. }) => Self::Wall(wall, face),
            Some(Hold::Ceiling { .. }) => Self::Ceiling,
        }
    }
}

/// O desenho com tantos trechos e lugares vai no evento: cada trecho além do primeiro conta por dois lugares, que é o que ele ocupa.
fn short(legs: usize, points: usize) -> bool {
    points + 2 * legs.saturating_sub(1) <= TICK_PATH_POINTS_MAX
}

/// O apoio, a peça e o lugar dela casam com o desenho de onde ela andou: os instantes não voltam, e o último lugar é o dela.
pub(super) fn drawn_fits(hold: Option<Hold>, legs: &[Leg], at: Option<Point>) -> bool {
    let Some(last) = legs.last() else {
        return true;
    };
    let count: usize = legs.iter().map(|l| l.points.len()).sum();
    let times = || legs.iter().flat_map(|l| &l.points).map(|p| p.2);
    let in_order = times().zip(times().skip(1)).all(|(a, b)| a <= b);
    let end = last.points.last().map(|p| (p.0, p.1));
    let there = match hold {
        Some(Hold::Wall { along, z, .. }) => end == Some((along, z)),
        _ => at.is_none_or(|q| end == Some((q.x(), q.y()))),
    };
    last.on == On::of(hold)
        && there
        && in_order
        && short(legs.len(), count)
        && times().next() == Some(0)
        && times().next_back().is_some_and(|t| t <= TICK_END)
        && legs.iter().all(|l| !l.points.is_empty())
}

/// O maior lugar na parede que se pede.
const ALONG_MAX: i32 = 4 * COORD_MAX;

/// O caminho está nos limites: até [`ROUTE_MAX`] pontos, nenhum trecho vazio, dois seguidos nunca no mesmo apoio, e as alturas e os
/// lugares na parede dentro do que o mapa tem.
///
/// O lugar que se pediu ([`asked`]) se confere num muro e se guarda em outro da mesma parede, até uma parede de distância: aqui o limite é
/// o dobro, para a conta do muro em que ele ficou não recusar o que já se aceitou.
pub(super) fn shape(route: &[Way]) -> bool {
    within(route, 2 * ALONG_MAX)
}

fn within(route: &[Way], most: i32) -> bool {
    let on = |w: &Way| match w {
        Way::Floor(_) => On::Floor,
        Way::Ceiling(_) => On::Ceiling,
        Way::Wall { wall, face, .. } => On::Wall(*wall, *face),
    };
    let fits = |w: &Way| match w {
        Way::Wall { points, .. } => points
            .iter()
            .all(|(s, z)| (-most..=most).contains(s) && (-COORD_MAX..=COORD_MAX).contains(z)),
        _ => true,
    };
    !route.is_empty()
        && climb::points(route) <= ROUTE_MAX
        && route.iter().all(|w| !w.is_empty() && fits(w))
        && route.windows(2).all(|w| on(&w[0]) != on(&w[1]))
}

/// A peça está na parede ou no teto.
pub(super) fn is_up(board: &Board, id: u32) -> bool {
    board.climbers.get(id).is_some_and(|c| c.hold.is_some())
}

/// A ordem por trechos serve à peça e ao mapa: ela escala, só vai ao teto quem pode, e cada muro serve de apoio. Se o caminho se liga e
/// se algo o barra, quem diz é o Tick, como no chão. As outras ordens servem sempre.
pub(super) fn serves(board: &Board, map: &Map, id: u32, order: &Order) -> bool {
    let Order::Climb { route, .. } = order else {
        return true;
    };
    let Some(c) = board.climbers.get(id) else {
        return false;
    };
    let map = &*map.bare();
    route.iter().all(|w| match w {
        Way::Floor(_) => true,
        Way::Ceiling(_) => c.climbing.ceiling,
        // a secreta aberta também: o jogador que não a conhece a pede como muro, e o Tick para a peça nela
        Way::Wall { wall, .. } => {
            *wall < map.walls().len()
                && (holds::is_plain(board, map, *wall) || board.doors.unknown(map, *wall))
        }
    })
}

/// A ordem que se pede, com os muros do mapa do Mestre. O jogador fala nos do mapa dele, e a conferência usa só o que ele vê: o muro que
/// é uma secreta aberta passa, e quem para a peça é o Tick.
pub(super) fn asked<'a>(
    board: &Board,
    map: &Map,
    role: Role,
    (id, order): (u32, &'a Order),
) -> Result<Cow<'a, Order>, Refusal> {
    let (Order::Climb { route, speed }, Role::Player(_)) = (order, role) else {
        // ao Mestre, que sabe dela, a secreta aberta se recusa
        let bare = map.bare();
        let plain =
            |w: &Way| !matches!(w, Way::Wall { wall, .. } if !holds::is_plain(board, &bare, *wall));
        let plain = !matches!(order, Order::Climb { route, .. } if !route.iter().all(plain));
        let near = !matches!(order, Order::Climb { route, .. } if !within(route, ALONG_MAX));
        let fits = plain && near && serves(board, map, id, order);
        return fits
            .then_some(Cow::Borrowed(order))
            .ok_or(Refusal::BadOrder);
    };
    let c = board.climbers.get(id).ok_or(Refusal::BadOrder)?;
    let high = route.iter().any(|w| matches!(w, Way::Ceiling(_)));
    let (players, origin) = board.doors.players_map(map);
    let faces = Faces::new(map, &players, &origin);
    // só os números que ele mandou: os do mapa do Mestre diriam onde um muro se parte
    let fits = (c.climbing.ceiling || !high) && within(route, ALONG_MAX);
    let route = faces.order_in(route).filter(|_| fits);
    let (route, speed) = (route.ok_or(Refusal::BadOrder)?, *speed);
    Ok(Cow::Owned(Order::Climb { route, speed }))
}

/// Se a ordem ainda anda: fora do chão, só a por trechos; a que mira uma peça, só se as duas estão no chão; e a por trechos pede a peça
/// de pé. A que não anda acaba com o Tick.
pub(super) fn may_walk(board: &Board, id: u32, order: &Order) -> bool {
    match order {
        Order::Climb { .. } => {
            let up = board.pieces.get(id).is_some_and(|p| p.standing);
            up && board.climbers.contains(id) && !vitals::is_faint(board, id)
        }
        _ => !is_up(board, id) && target(order).is_none_or(|t| !is_up(board, t)),
    }
}

/// Recusa à peça na parede ou no teto o que só se faz do chão: a rota, a porta, a janela e as outras ordens. Parar, ela pode.
pub(super) fn grounded(board: &Board, role: Role, intent: &Intent) -> Result<(), Refusal> {
    let piece = match intent {
        Intent::Move { piece, .. } | Intent::OffBeatMove { piece, .. } => *piece,
        Intent::Door {
            piece: Some(piece), ..
        } => *piece,
        Intent::Order { piece, order }
            if !halts(order) && !matches!(order, Order::Climb { .. }) =>
        {
            *piece
        }
        _ => return Ok(()),
    };
    // a peça que não é de quem pede recusa por isso, mais adiante
    if is_up(board, piece) && own(board, role, piece).is_ok() {
        return Err(Refusal::OffTheFloor);
    }
    Ok(())
}

/// Os passos da peça para a ordem de passo `floor`, no chão e na parede.
pub(super) fn rate(board: &Board, clock: &Clock, id: u32, floor: i32) -> Option<Rate> {
    let (p, c) = (board.pieces.get(id)?, board.climbers.get(id)?);
    Some(Rate {
        floor,
        climb: clock.climb_cm(id, (&p.pace, &c.climbing.pace), floor),
    })
}

/// Se cada muro de `map`, o mapa sem os objetos, serve de apoio agora.
pub(super) fn plain(board: &Board, map: &Map) -> impl Fn(usize) -> bool + use<> {
    let mut doors: Vec<usize> = map.openings().iter().map(|o| o.wall()).collect();
    doors.retain(|&wall| !holds::is_plain(board, map, wall));
    doors.sort_unstable();
    move |wall| doors.binary_search(&wall).is_err()
}

/// Quem está fora do chão e quem anda por trechos com as ordens `orders`, já com o passo da fase. `None` sem ninguém assim, e o Tick é o
/// de sempre.
fn with_ups<T>(
    board: &Board,
    map: &Map,
    field: Field<'_>,
    walks: &dyn Fn(&Site<'_>) -> BTreeMap<u32, Walk>,
    run: impl FnOnce(Option<&Ups<'_>>) -> T,
) -> T {
    if board.climbers.is_empty() {
        return run(None);
    }
    let map = &*map.bare();
    let plain = plain(board, map);
    let (room, runs) = (map.room(), Runs::new(map.walls()));
    let site = Site {
        map,
        room: &room,
        runs: &runs,
        field,
        holds: &plain,
    };
    let held = board.climbers.iter();
    let ups = Ups {
        site,
        holds: held.filter_map(|(&id, c)| Some((id, c.hold?))).collect(),
        walks: walks(&site),
    };
    let any = !ups.holds.is_empty() || !ups.walks.is_empty();
    run(any.then_some(&ups))
}

/// As peças de pé na parede e no teto, com o corpo de cada uma.
pub(super) fn bodies_up(board: &Board, map: &Map, field: Field<'_>) -> Vec<(u32, Solid)> {
    with_ups(board, map, field, &|_| BTreeMap::new(), |ups| {
        let ups = ups?;
        let solid = |(&id, &hold): (&u32, &Hold)| {
            let p = board.pieces.get(id).filter(|p| p.body().solid())?;
            let pose = Pose {
                at: p.pos,
                hold: Some(hold),
            };
            Some((id, Solid::new(&ups.site, &p.body(), pose)))
        };
        Some(ups.holds.iter().filter_map(solid).collect())
    })
    .unwrap_or_default()
}

/// Quem está no lugar em que a peça `p`, de número `id`, ficaria no apoio `hold`, de cima e na altura.
pub(super) fn taken_by(
    board: &Board,
    map: &Map,
    (id, p): (u32, &Piece),
    hold: Option<Hold>,
) -> Option<u32> {
    let (map, ground) = (&*map.bare(), map.ground());
    let (room, runs) = (map.room(), Runs::new(map.walls()));
    let site = Site {
        map,
        room: &room,
        runs: &runs,
        field: Field {
            walls: &[],
            difficult: &[],
            ground: Some(&ground),
        },
        holds: &|_| true,
    };
    let solid = |p: &Piece, hold| Solid::new(&site, &p.body(), Pose { at: p.pos, hold });
    let me = solid(p, hold);
    let mut others = board.pieces.iter();
    let taken = others.find(|&(&other, q)| {
        let hold = board.climbers.get(other).and_then(|c| c.hold);
        other != id && p.blocked_by(q) && me.meets(&solid(q, hold))
    });
    taken.map(|(&other, _)| other)
}

/// Onde a peça está e o que ela pode, para andar por trechos.
fn start(board: &Board, id: u32) -> Option<(Body, bool, Pose)> {
    let (p, c) = (board.pieces.get(id)?, board.climbers.get(id)?);
    let pose = Pose {
        at: p.pos,
        hold: c.hold,
    };
    Some((p.body(), c.climbing.ceiling, pose))
}

/// O chão do Tick com todas as peças, no chão ou fora dele.
pub(super) fn tick(
    board: &Board,
    map: &Map,
    (bodies, orders): (&BTreeMap<u32, Body>, &BTreeMap<u32, Order>),
    field: Field<'_>,
    clock: &Clock,
    chase: Option<Chase<'_>>,
) -> TickOutcome {
    let walks = |site: &Site<'_>| {
        let one = |(&id, o): (&u32, &Order)| {
            let Order::Climb { route, speed } = o else {
                return None;
            };
            let (body, ceiling, pose) = start(board, id)?;
            let rate = rate(board, clock, id, *speed)?;
            Some((id, climb::walk(site, (&body, ceiling), pose, route, rate)))
        };
        orders.iter().filter_map(one).collect()
    };
    with_ups(board, map, field, &walks, |ups| {
        resolve_tick_up(bodies, orders, field, ups, chase)
    })
}

/// A ordem inteira da peça, de uma vez, com as outras paradas ([`resolve_whole`]). `None` se o caminho passa do limite.
pub(super) fn complete(
    board: &Board,
    map: &Map,
    (id, order): (u32, &Order),
    bodies: &BTreeMap<u32, Body>,
    field: Field<'_>,
    chase: Option<Chase<'_>>,
) -> Option<TickOutcome> {
    let Order::Climb { route, speed } = order else {
        return with_ups(board, map, field, &|_| BTreeMap::new(), |ups| {
            resolve_whole(bodies, (id, order), field, ups, chase)
        });
    };
    let walk = |site: &Site<'_>| {
        let (body, ceiling, pose) = start(board, id)?;
        let pace = board.pieces.get(id)?.pace.movement_cm;
        // a ordem que não anda num Tick, pelo passo 0, também não anda de uma vez
        let step = rate(board, &board.clock, id, *speed)?;
        let rate = if (step.floor, step.climb) == (0, 0) {
            step
        } else {
            rate(board, &board.clock, id, pace)?
        };
        climb::whole(site, (&body, ceiling), pose, route, rate)
    };
    let walks = |site: &Site<'_>| walk(site).map(|w| (id, w)).into_iter().collect();
    with_ups(board, map, field, &walks, |ups| {
        let ups = ups.filter(|u| u.walks.contains_key(&id))?;
        Some(resolve_tick_up(
            bodies,
            &BTreeMap::new(),
            field,
            Some(ups),
            None,
        ))
    })
}

/// Quem passou pela parede ou pelo teto, para o evento; com `drawn`, por onde.
pub(super) fn told(tick: &TickOutcome, drawn: bool) -> Vec<(u32, Rested)> {
    let up = |c: &Climbed| c.moved && c.trail.iter().any(|t| t.2.is_some());
    let climbs = tick.climbs.iter().filter(|(_, c)| up(c));
    let rested = |c: &Climbed| {
        let mut legs = if drawn { legs(c) } else { Vec::new() };
        if !short(legs.len(), c.trail.len()) {
            legs.clear();
        }
        Rested { hold: c.hold, legs }
    };
    climbs.map(|(&id, c)| (id, rested(c))).collect()
}

fn legs(c: &Climbed) -> Vec<Leg> {
    let mut out: Vec<(u32, Leg)> = Vec::new();
    for &(group, at, hold, when) in &c.trail {
        let point = match hold {
            Some(Hold::Wall { along, z, .. }) => (along, z, when),
            _ => (at.x(), at.y(), when),
        };
        match out.last_mut() {
            Some((g, leg)) if *g == group => leg.points.push(point),
            _ => out.push((
                group,
                Leg {
                    on: On::of(hold),
                    points: vec![point],
                },
            )),
        }
    }
    out.into_iter().map(|l| l.1).collect()
}

/// Os `caminhos` do evento, com os de quem tem uma ordem por trechos e, neste Tick, só andou no chão.
pub(super) fn with_floor_paths(tick: &TickOutcome) -> Vec<(u32, Vec<(Point, u16)>)> {
    let mut paths = tick.paths.clone();
    for (&id, c) in &tick.climbs {
        let floor = c.moved && c.trail.iter().all(|t| t.2.is_none());
        if floor && (2..=TICK_PATH_POINTS_MAX).contains(&c.trail.len()) {
            paths.insert(id, c.trail.iter().map(|t| (t.1, t.3)).collect());
        }
    }
    paths.into_iter().collect()
}

/// Como a ordem por trechos segue no Tick seguinte. `None` se acabou: chegou ao fim, ou podia andar e não saiu do lugar. Quem não podia
/// andar nesta fase guarda a ordem inteira.
pub(super) fn goes_on(
    board: &Board,
    (id, order): (u32, &Order),
    tick: &TickOutcome,
) -> Option<Going> {
    let Order::Climb { route, .. } = order else {
        return None;
    };
    let p = board.pieces.get(id)?;
    let same = |passed| Going::Same { piece: id, passed };
    if board.clock.move_cap(id, Some(&p.pace)).is_err() {
        return Some(same(0));
    }
    let c = tick.climbs.get(&id)?;
    let left = usize::try_from(c.passed).is_ok_and(|n| n < climb::points(route));
    (c.moved && left).then(|| same(c.passed))
}

/// A peça termina o Tick fora do chão.
pub(super) fn ends_up(board: &Board, tick: &TickOutcome, id: u32) -> bool {
    let climbed = tick.climbs.get(&id);
    climbed.map_or_else(|| is_up(board, id), |c| c.hold.is_some())
}

/// Onde a peça termina: o lugar novo, se o evento o traz.
fn end_of(board: &Board, positions: &[(u32, Point)], id: u32) -> Option<Point> {
    let moved = positions.iter().find(|p| p.0 == id).map(|p| p.1);
    moved.or_else(|| Some(board.pieces.get(id)?.pos))
}

/// Os `apoios` do evento casam com o estado: em ordem, de quem tem a ordem por trechos, e cada apoio serve onde a peça termina.
pub(super) fn fit(
    board: &Board,
    map: &Map,
    climbs: &[(u32, Rested)],
    positions: &[(u32, Point)],
) -> bool {
    let bare = &*map.bare();
    let runs = Runs::new(bare.walls());
    climbs.windows(2).all(|w| w[0].0 < w[1].0)
        && climbs.iter().all(|(id, r)| {
            let ordered = matches!(board.orders.get(*id), Some(Order::Climb { .. }));
            let fits = || {
                let (p, at) = (board.pieces.get(*id)?, end_of(board, positions, *id)?);
                let mut c = *board.climbers.get(*id)?;
                c.hold = r.hold;
                let up = p.standing && !vitals::is_faint(board, *id);
                let holds =
                    (r.hold.is_none() || up) && holds::holds(board, (bare, &runs), (p, at), &c);
                Some(holds && drawn_fits(r.hold, &r.legs, Some(at)))
            };
            ordered && fits() == Some(true)
        })
}

/// Aplica os `apoios` já conferidos por [`fit`].
pub(super) fn settle(
    board: &mut Board,
    map: &Map,
    climbs: &[(u32, Rested)],
    positions: &[(u32, Point)],
) {
    let map = &*map.bare();
    let runs = Runs::new(map.walls());
    for (id, r) in climbs {
        if let Some(at) = end_of(board, positions, *id) {
            holds::settle(board, (map, &runs), (*id, at), r.hold);
        }
    }
}
