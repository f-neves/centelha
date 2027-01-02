//! Cair e levantar-se (ADR 0020). O Mestre derruba na hora; levantar-se é uma ação ([`STAND_TIMING`]), ou os mesmos Ticks fora de
//! hora, e o Mestre também levanta na hora, sem gastar nada.
//!
//! **O lugar.** Quem tem alguém de pé por cima se levanta no lugar livre mais perto ([`Spots::first`]). A escolha não olha o
//! número da peça, e o que o grupo não vê só a muda quando ocupa o próprio lugar escolhido: no caminho até lá, não conta.

use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

use super::climbs::is_up;
use super::intent::{blockers, clock, master, on_top, own, walls_for};
use super::lots::{Floor, Lots};
use super::view::{Audience, Seen, seen_now};
use super::{Board, Bump, EventKind, Owner, Piece, Refusal, Role};
use crate::clock::{Action, ActionKind, ById, ClockEvent, OffBeat};
use crate::geometry::{COORD_MAX, Point, Shape};
use crate::ground::Ground;
use crate::map::{DoorState, Map};
use crate::path::{Wall, check_path};
use crate::tick::{PATH_POINTS_MAX, TICK_END, TickOutcome};
use crate::timing::{STAND_TIMING, TimingPhase};

/// Se algum da lista satisfaz `bars`, a começar pelo último que satisfez.
fn hit<T>(list: &[T], last: &mut usize, bars: impl Fn(&T) -> bool) -> bool {
    if list.get(*last).is_some_and(&bars) {
        return true;
    }
    let found = list.iter().position(bars);
    *last = found.unwrap_or(*last);
    found.is_some()
}

/// A peça de raio `radius` que vai de `p` a `q` invade a forma `s`. A mesma conta do [`check_path`], curta para o círculo.
pub(super) fn meets(radius: i32, s: &Shape, (p, q): (Point, Point)) -> bool {
    let (c, end) = s.axis();
    if c != end {
        return check_path(radius, &[p, q], &[], std::slice::from_ref(s), &[]).is_err();
    }
    let d = |a: i32, b: i32| i64::from(a) - i64::from(b);
    let (ux, uy) = (d(q.x(), p.x()), d(q.y(), p.y()));
    let (vx, vy) = (d(c.x(), p.x()), d(c.y(), p.y()));
    let limit = (i64::from(radius) + i64::from(s.radius())).pow(2);
    let (along, len) = (ux * vx + uy * vy, ux * ux + uy * uy);
    if along <= 0 {
        vx * vx + vy * vy < limit
    } else if along >= len {
        d(c.x(), q.x()).pow(2) + d(c.y(), q.y()).pow(2) < limit
    } else {
        let off = i128::from(ux * vy - uy * vx);
        off * off < i128::from(limit) * i128::from(len)
    }
}

/// O trecho de `p` a `q` corta o eixo do muro. É só a conta barata: quem não corta ainda pode encostar.
fn crosses(w: &Wall, p: Point, q: Point) -> bool {
    let side = |a: Point, b: Point, c: Point| {
        let d = |a: i32, b: i32| i64::from(a) - i64::from(b);
        (d(b.x(), a.x()) * d(c.y(), a.y()) - d(b.y(), a.y()) * d(c.x(), a.x())).signum()
    };
    let (a, b) = (w.a(), w.b());
    side(a, b, p) * side(a, b, q) < 0 && side(p, q, a) * side(p, q, b) < 0
}

/// Como a peça se levanta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rise {
    /// A ação, de quem está livre. Fora da luta, na hora.
    Action,
    /// Fora de hora: paga os Ticks da ação e fica de pé já.
    OffBeat,
    /// O Mestre a põe de pé já, sem gastar Ticks.
    Now,
}

/// Até onde se procura o lugar, além do bastante para sair de baixo de quem está por cima, em cm: "um lugar livre ao lado"
/// (Combate, *Derrubar*).
const BESIDE: i32 = 100;

/// De quanto em quanto se procura, em cm, e quantos passos, no máximo, para cada lado.
const STEP: i32 = 5;
const STEPS_MAX: i32 = 60;

/// Quanto mais longe vai a procura de quem cai dentro de muro ou de objeto, em cm, uma depois da outra.
const WIDER: [i32; 3] = [0, 300, 900];

/// A ação de se levantar.
pub(super) const STAND: Action = Action {
    timing: STAND_TIMING,
    kind: ActionKind::Stand,
};

/// O Mestre derruba a peça. O que ela fazia segue: quem está Caído age normalmente. O enxame não cai.
pub(super) fn down(board: &Board, role: Role, piece: u32) -> Result<EventKind, Refusal> {
    master(role)?;
    let p = own(board, role, piece)?;
    if p.swarm.is_some() {
        return Err(Refusal::SwarmStays);
    }
    if !p.standing {
        return Err(Refusal::AlreadyDown);
    }
    Ok(EventKind::Downed { piece })
}

/// A peça se levanta, ou começa a se levantar. Sem lugar, quem age já recebe a recusa, e nada se gasta; na ação, o lugar só se
/// procura no Tick da Ação.
pub(super) fn stand(
    board: &Board,
    map: &Map,
    role: Role,
    (piece, how): (u32, Rise),
) -> Result<Vec<EventKind>, Refusal> {
    if how == Rise::Now {
        master(role)?;
    }
    let p = own(board, role, piece)?;
    if p.standing {
        return Err(Refusal::AlreadyUp);
    }
    let fights = board.clock.phase(piece).is_some();
    let mut out = Vec::new();
    if how == Rise::OffBeat {
        let what = OffBeat::Other {
            ticks: STAND_TIMING.speed(),
        };
        out.push(clock(board, map, ClockEvent::OffBeat { piece, what })?);
    } else if how == Rise::Action && fights {
        let action = STAND;
        out.push(clock(board, map, ClockEvent::Declare { piece, action })?);
        return Ok(out);
    }
    let sight = Sight::new(board, map);
    let spots = Spots::new(board, map, (piece, p), &sight);
    if let Some(to) = spots.first() {
        let to = (to != p.pos).then_some(to);
        out.push(EventKind::Stood { piece, to });
        return Ok(out);
    }
    // o jogador não ouve que o lugar acabou por causa de algo que o grupo não vê: a peça fica no chão, e só o Mestre sabe por quê
    match spots.kept_down_by().filter(|_| role != Role::Master) {
        Some(into) => {
            let pos = p.pos;
            out.push(EventKind::Bumped { piece, into, pos });
            Ok(out)
        }
        None => Err(Refusal::Occupied),
    }
}

/// Onde a peça caída ficaria de pé agora. `None` se não há lugar.
pub(super) fn place_to_stand(board: &Board, map: &Map, piece: u32, p: &Piece) -> Option<Point> {
    let sight = Sight::new(board, map);
    Spots::new(board, map, (piece, p), &sight).first()
}

/// O que não muda enquanto as peças se levantam: o que o grupo vê, o que barra, o chão e a ordem da procura. Cada parte só se calcula
/// se alguém precisar, e uma vez só.
struct Sight<'a> {
    board: &'a Board,
    map: &'a Map,
    seen: OnceCell<Seen>,
    /// O mapa só com os objetos que o grupo vê. `None` se não há objeto nenhum.
    known_map: OnceCell<Option<Map>>,
    /// Os muros de [`Sight::walls`]: os de quem o grupo não vê, os de quem ele vê, e estes só com o que ele vê.
    walls: [OnceCell<Vec<Wall>>; 3],
    ground: OnceCell<Ground>,
    /// A da última procura: quase todas são do mesmo tamanho.
    grid: RefCell<Option<Rc<Grid>>>,
}

impl<'a> Sight<'a> {
    fn new(board: &'a Board, map: &'a Map) -> Self {
        Self {
            board,
            map,
            seen: OnceCell::new(),
            known_map: OnceCell::new(),
            walls: Default::default(),
            ground: OnceCell::new(),
            grid: RefCell::default(),
        }
    }

    fn get(&self) -> &Seen {
        self.seen
            .get_or_init(|| seen_now(self.board, &self.map.bare(), Audience::Players))
    }

    /// O grupo vê a peça. A de jogador, sempre, e a escondida, nunca, sem a conta da vista.
    fn has(&self, id: u32) -> bool {
        let player = |p: &Piece| matches!(p.owner, Owner::Player(_));
        self.board.pieces.get(id).is_some_and(player)
            || (!self.board.hidden.contains(id) && self.get().pieces.contains(&id))
    }

    /// O mapa com os objetos; com `known`, só com os que o grupo vê.
    fn map(&self, known: bool) -> &Map {
        let known_map = || {
            let bare = self.map.bare();
            self.board.objects.standing(&bare).next()?;
            let seen = |id: u32| self.get().objects.contains(&id);
            let map = self.board.objects.furnish_onto(&bare, &bare, &seen);
            Some(map.into_owned())
        };
        let known = known.then(|| self.known_map.get_or_init(known_map).as_ref());
        known.flatten().unwrap_or(self.map)
    }

    /// O que barra a peça. De quem o grupo não vê (`blind`), tudo como está.
    ///
    /// Para quem ele vê, o lugar não pode contar o estado de uma passagem: a secreta não revelada é o muro que ele vê, mesmo aberta, e
    /// a porta aberta fora da vista dele barra como a fechada. Com `known`, faltam os objetos que ele não vê.
    fn walls(&self, blind: bool, known: bool) -> &[Wall] {
        let known = known && !blind;
        self.walls[usize::from(!blind) + usize::from(known)].get_or_init(|| {
            let map = self.map(known);
            let mut walls = walls_for(self.board, map, !blind, &[]);
            let doors = self.board.doors.all();
            let open = doors
                .iter()
                .filter(|d| !blind && d.state != DoorState::Closed);
            let unseen = open.filter(|d| !self.get().doors.contains(&d.wall));
            let shut = unseen.filter_map(|d| self.map.walls().get(d.wall));
            // de altura cheia, como a fechada
            walls.extend(shut.filter_map(|w| Wall::new(w.a(), w.b(), w.thickness()).ok()));
            walls
        })
    }

    fn ground(&self) -> &Ground {
        self.ground.get_or_init(|| self.map.ground())
    }

    fn grid(&self, reach: i32) -> Rc<Grid> {
        let mut last = self.grid.borrow_mut();
        if let Some(grid) = last.as_ref().filter(|g| g.reach == reach) {
            return Rc::clone(grid);
        }
        let grid = Rc::new(Grid::new(reach));
        *last = Some(Rc::clone(&grid));
        grid
    }
}

/// Os pontos em volta de uma peça, do mais perto ao mais longe.
struct Grid {
    reach: i32,
    step: i32,
    /// Quantos passos para cada lado, no máximo [`STEPS_MAX`].
    n: i32,
    /// Cada ponto num número só, na ordem da procura: o quadrado da distância e os passos em x e em y, a partir de `-n`.
    list: Vec<u64>,
}

impl Grid {
    /// Até `reach` cm. Quem é grande procura de passo maior: os pontos não passam de uns 12 mil.
    fn new(reach: i32) -> Self {
        let step = STEP * ((reach - 1) / (STEP * STEPS_MAX) + 1);
        let n = reach / step;
        let mut list = Vec::new();
        for i in -n..=n {
            for j in -n..=n {
                let d = i * i + j * j;
                if d > 0 && d <= n * n {
                    list.push(packed(&[(d, 32), (i + n, 16), (j + n, 16)]));
                }
            }
        }
        list.sort_unstable();
        Self {
            reach,
            step,
            n,
            list,
        }
    }

    /// Os passos em x e em y de um ponto da lista.
    fn steps(&self, point: u64) -> (i32, i32) {
        let part = |v: u64| i32::try_from(v & 0xffff).unwrap_or(0) - self.n;
        (part(point >> 16), part(point))
    }

    /// O índice do ponto no quadrado de lado `2n + 1`.
    fn index(&self, i: i32, j: i32) -> usize {
        usize::try_from((i + self.n) * (2 * self.n + 1) + j + self.n).unwrap_or(usize::MAX)
    }
}

/// Os números de `parts`, cada um com os seus bits, num só: a ordem dele é a deles, do primeiro ao último.
fn packed(parts: &[(i32, u32)]) -> u64 {
    let one = |out: u64, &(v, bits): &(i32, u32)| (out << bits) | u64::try_from(v).unwrap_or(0);
    parts.iter().fold(0, one)
}

/// Onde a peça pode ficar de pé.
struct Spots<'a> {
    board: &'a Board,
    map: &'a Map,
    piece: u32,
    p: &'a Piece,
    sight: &'a Sight<'a>,
    /// As de pé, com o número.
    others: Vec<(u32, Shape)>,
}

/// O que barra em volta da peça.
struct Around {
    /// O que barra no lugar.
    walls: Vec<Wall>,
    others: Vec<(u32, Shape)>,
    /// O que barra no caminho até ele.
    way: Vec<Wall>,
    on_way: Vec<Shape>,
    /// Até onde se procura.
    reach: i32,
    /// Só o que o grupo vê.
    known: bool,
}

impl<'a> Spots<'a> {
    fn new(
        board: &'a Board,
        map: &'a Map,
        (piece, p): (u32, &'a Piece),
        sight: &'a Sight<'a>,
    ) -> Self {
        Self {
            others: blockers(board, map, Some(piece), p),
            board,
            map,
            piece,
            p,
            sight,
        }
    }

    /// Ninguém de pé por cima da peça.
    fn clear(&self) -> bool {
        on_top(self.p.radius, self.p.pos, &self.others)
            .next()
            .is_none()
    }

    /// O primeiro lugar livre: o dela, se ninguém está por cima; senão, o mais perto, e no empate o de menor x, e depois o de
    /// menor y.
    fn first(&self) -> Option<Point> {
        if self.clear() {
            return Some(self.p.pos);
        }
        self.search(&self.around(false))
    }

    /// Onde para quem cai do alto, com a parte mais baixa do corpo em `low`, e se fica Caído por falta de lugar.
    ///
    /// No lugar dela, se está livre; senão, no mais perto, como no [`Spots::first`]. Embaixo do teto pode haver um muro baixo ou um objeto, e
    /// dele se cai para qualquer lado: no caminho não barra o muro de topo até `low`. A porta e a janela barram sempre.
    ///
    /// Sem lugar livre, ela fica Caída embaixo de onde estava, por baixo de quem está de pé. Dentro de muro ou de objeto não se fica: a
    /// procura vai mais longe, e depois aceita, Caída, o lugar de quem está de pé. Só se nem assim há lugar ela fica onde estava.
    fn landing(&self, low: i32, lots: &mut Lots) -> (Point, bool) {
        let (at, r) = (self.p.pos, self.p.pass_radius());
        let bare = self.map.bare();
        let under = self.board.objects.standing(&bare);
        let under = under.filter(|s| !s.is_broken() && crate::map::covers(s.outline, at));
        let corners = under.flat_map(|s| s.outline.iter());
        let far = corners.map(|c| (c.x() - at.x()).abs().max((c.y() - at.y()).abs()));
        let inside = far.max();
        let around = self.around(false);
        let stands = inside.is_none()
            && !self.map.is_solid(at)
            && check_path(r, &[at, at], &around.walls, &[], &[]).is_ok();
        if stands && self.clear() {
            return (at, false);
        }
        let over = |w: &Wall| stands || w.heights().is_none_or(|(_, top)| top > low);
        let (mut past, mut down) = (0, stands.then_some(at));
        // de onde se pode ficar, a procura é a do levantar-se
        let rings = if stands { &WIDER[..1] } else { &WIDER[..] };
        for &more in rings {
            // já caíram peças demais neste evento: só os lugares mais perto
            if lots.is_late() && past > 0 {
                break;
            }
            let mut around = self.around_to(false, inside.unwrap_or(0) + more);
            around.way.retain(over);
            let free = self.ring(&around, past, lots, &mut down);
            if let Some(to) = free {
                return (to, false);
            }
            past = around.reach;
        }
        (down.unwrap_or(at), true)
    }

    /// O primeiro lugar livre de quem cai, de `past` cm até onde vai `around`. Em `down`, se ainda não há, o primeiro em que só há peça de pé.
    fn ring(
        &self,
        around: &Around,
        past: i32,
        lots: &mut Lots,
        down: &mut Option<Point>,
    ) -> Option<Point> {
        let (from, r) = (self.p.pos, self.p.pass_radius());
        let blind = !self.sight.has(self.piece);
        let floor = Floor {
            walls: self.sight.walls(blind, false),
            solids: self.map.solids().collect(),
        };
        let inside = |v: i32, size: i32| v >= r && v <= size - r;
        // quem está na parede ou no teto e desce até o corpo dela
        let up = around.others.iter().filter(|o| is_up(self.board, o.0));
        let up: Vec<Shape> = up.map(|o| o.1).collect();
        let swarm = self.p.swarm.is_some();
        // de perto para longe: quem está perto barra mais
        let mut on_way = around.on_way.clone();
        on_way.sort_by_key(|s| {
            let (q, d) = (s.axis().0, |a: i32, b: i32| i64::from(a - b).pow(2));
            d(q.x(), from.x()) + d(q.y(), from.y())
        });
        // o que barrou o último quase sempre barra o seguinte
        let (mut wall, mut token) = (0, 0);
        let mut free = None;
        let late = lots.is_late();
        lots.find(
            &floor,
            (from, r, blind),
            (past, around.reach),
            |at, taken| {
                let taken = taken && !swarm;
                if (taken && down.is_some())
                    || !inside(at.x(), self.map.width())
                    || !inside(at.y(), self.map.height())
                {
                    return false;
                }
                let bars = |w: &Wall| {
                    crosses(w, from, at)
                        || check_path(r, &[from, at], std::slice::from_ref(w), &[], &[]).is_err()
                };
                if hit(&around.way, &mut wall, bars) {
                    return false;
                }
                let steps = self.p.body().steps();
                let climbs = || self.sight.ground().check_climb(steps, &[from, at]).is_ok();
                let taken = taken
                    || up.iter().any(|s| meets(r, s, (at, at)))
                    || hit(&on_way, &mut token, |s| meets(r, s, (from, at)));
                if (taken && down.is_some()) || !climbs() {
                    return false;
                }
                if taken {
                    *down = Some(at);
                    return late;
                }
                free = Some(at);
                true
            },
        );
        free
    }

    /// O que o grupo não vê e ocupa o lugar que ele acharia livre. `None` se também para ele não há lugar.
    fn kept_down_by(&self) -> Option<Bump> {
        let known = self.around(true);
        let over = on_top(self.p.radius, self.p.pos, &known.others).next();
        let at = match over {
            None => self.p.pos,
            Some(_) => self.search(&known)?,
        };
        let piece = on_top(self.p.radius, at, &self.others).next();
        let object = || {
            let bare = self.map.bare();
            let mut standing = self.board.objects.standing(&bare);
            // no meio de um objeto grande não se toca lado nenhum
            let around = standing.find(|s| !s.is_broken() && crate::map::covers(s.outline, at));
            if let Some(s) = around {
                return Some(s.id);
            }
            let bars = self.board.objects.bars(&bare, &|_| true);
            let hit = |w: &Wall| {
                let w = std::slice::from_ref(w);
                check_path(self.p.pass_radius(), &[at, at], w, &[], &[]).is_err()
            };
            bars.into_iter().find(|(_, w)| hit(w)).map(|b| b.0)
        };
        piece
            .map(Bump::Piece)
            .or_else(|| object().map(Bump::Object))
    }

    /// O que está em volta. Com `known`, só o que o grupo vê.
    fn around(&self, known: bool) -> Around {
        self.around_to(known, 0)
    }

    /// O [`Spots::around`], com a procura `more` cm mais longe.
    fn around_to(&self, known: bool, more: i32) -> Around {
        let (r, at) = (self.p.radius, self.p.pos);
        // de quem o grupo não vê, tudo conta: o lugar dela ele também não vê
        let blind = !self.sight.has(self.piece);
        let knows = |id: u32| blind || self.sight.has(id);
        let mut over: Vec<u32> = on_top(r, at, &self.others).collect();
        if over.iter().any(|&id| knows(id)) {
            over.retain(|&id| knows(id));
        }
        let radius = |id: &u32| self.board.pieces.get(*id).map_or(0, |q| q.radius);
        let widest = over.iter().map(radius).max().unwrap_or(0);
        let reach = widest + r + BESIDE + more;
        let near = |w: &&Wall| {
            let far = reach + r + w.thickness();
            let apart = |a: i32, b: i32, c: i32| a.min(b) > c + far || a.max(b) < c - far;
            !apart(w.a().x(), w.b().x(), at.x()) && !apart(w.a().y(), w.b().y(), at.y())
        };
        let walls = |known| {
            let walls = self.sight.walls(blind, known).iter();
            walls.filter(near).copied().collect::<Vec<Wall>>()
        };
        let way = walls(!blind);
        let close = |s: &Shape| {
            let ((a, b), far) = (s.axis(), reach + r + s.radius());
            let apart = |a: i32, b: i32, c: i32| a.min(b) > c + far || a.max(b) < c - far;
            !apart(a.x(), b.x(), at.x()) && !apart(a.y(), b.y(), at.y())
        };
        let others = self.others.iter().filter(|o| close(&o.1));
        let others: Vec<_> = others.filter(|o| !known || knows(o.0)).copied().collect();
        let on: Vec<u32> = on_top(r, at, &others).collect();
        Around {
            on_way: others
                .iter()
                .filter(|o| knows(o.0) && !on.contains(&o.0))
                .map(|o| o.1)
                .collect(),
            walls: if known { way.clone() } else { walls(false) },
            others,
            way,
            reach,
            known,
        }
    }

    fn search(&self, around: &Around) -> Option<Point> {
        let (from, r) = (self.p.pos, self.p.pass_radius());
        let grid = self.sight.grid(around.reach);
        let at =
            |i: i32, j: i32| Point::new(from.x() + i * grid.step, from.y() + j * grid.step).ok();
        // os pontos que cada uma de pé toma: cada uma só olha os que lhe ficam perto. Encostar não é invadir
        let mut taken = vec![false; grid.index(grid.n, grid.n) + 1];
        // quem está na parede não é redondo de cima: confere-se ponto a ponto
        let round = |s: &Shape| s.axis().0 == s.axis().1;
        for q in around
            .others
            .iter()
            .filter(|o| round(&o.1))
            .filter_map(|o| self.board.pieces.get(o.0))
        {
            let limit = r + q.radius;
            let far = limit / grid.step + 1;
            let (x, y) = (q.pos.x() - from.x(), q.pos.y() - from.y());
            let side = |c: i32| {
                let k = c.div_euclid(grid.step);
                (k - far).max(-grid.n)..=(k + far + 1).min(grid.n)
            };
            let apart = |a: i32, b: i32| i64::from(a - b).pow(2);
            for i in side(x) {
                let dx = apart(i * grid.step, x);
                for j in side(y) {
                    let over = dx + apart(j * grid.step, y) < i64::from(limit).pow(2);
                    taken[grid.index(i, j)] |= over;
                }
            }
        }
        let long = around.others.iter().map(|o| o.1).filter(|s| !round(s));
        let long: Vec<Shape> = long.collect();
        let apart =
            |at: Point| long.is_empty() || check_path(r, &[at, at], &[], &long, &[]).is_ok();
        let list = grid.list.iter().map(|&point| grid.steps(point));
        list.filter(|&(i, j)| !taken[grid.index(i, j)])
            .filter_map(|(i, j)| at(i, j))
            .find(|&at| apart(at) && self.is_free(around, at))
    }

    /// Nem muro nem objeto no lugar, e nada no caminho até ele. As peças de pé no lugar, quem já olhou foi a procura.
    fn is_free(&self, around: &Around, at: Point) -> bool {
        let (r, from) = (self.p.pass_radius(), self.p.pos);
        let inside = |v: i32, size: i32| v >= r && v <= size - r;
        inside(at.x(), self.map.width())
            && inside(at.y(), self.map.height())
            && !self.sight.map(around.known).is_solid(at)
            && check_path(r, &[at, at], &around.walls, &[], &[]).is_ok()
            && check_path(r, &[from, at], &around.way, &around.on_way, &[]).is_ok()
            && self
                .sight
                .ground()
                .check_climb(self.p.body().steps(), &[from, at])
                .is_ok()
    }
}

/// Quem está se levantando e ainda não ficou de pé: no Preparo ou no Tick da Ação.
pub(super) fn is_rising(board: &Board, piece: u32) -> bool {
    let stands = board.clock.action(piece) == Some(STAND);
    let phase = board.clock.phase(piece);
    stands && matches!(phase, Some(TimingPhase::Windup | TimingPhase::Blow(_)))
}

/// Quem se levanta no fechamento deste Tick, em ordem de número.
pub(super) fn rising_now(board: &Board) -> Vec<u32> {
    let blow = |id: &u32| matches!(board.clock.phase(*id), Some(TimingPhase::Blow(_)));
    let ids = board.clock.piece_ids();
    ids.filter(|&id| is_rising(board, id))
        .filter(blow)
        .collect()
}

/// As peças `who` na ordem em que escolhem lugar: primeiro quem o grupo vê, e entre esses quem está no menor x, e depois no menor y.
fn in_order(after: &Board, map: &Map, who: Vec<u32>) -> Vec<u32> {
    if who.len() > 1 {
        let sight = Sight::new(after, map);
        // o lugar vai de -COORD_MAX a COORD_MAX, e no fim o índice, que é a ordem do número
        let key = |(k, id): (usize, &u32)| {
            let p = after.pieces.get(*id)?;
            let far = |v: i32| (v + COORD_MAX, 16);
            let k = i32::try_from(k).unwrap_or(0);
            let hidden = i32::from(!sight.has(*id));
            let (x, y) = (far(p.pos.x()), far(p.pos.y()));
            Some(packed(&[(hidden, 1), x, y, (p.radius, 13), (k, 12)]))
        };
        let mut keys: Vec<u64> = who.iter().enumerate().filter_map(key).collect();
        keys.sort_unstable();
        let nth = |k: &u64| who.get(usize::try_from(k & 0xfff).unwrap_or(0)).copied();
        return keys.iter().filter_map(nth).collect();
    }
    who
}

/// Onde parou quem caiu da parede ou do teto.
pub(super) struct Landed {
    pub(super) piece: u32,
    pub(super) from: Point,
    pub(super) to: Point,
    /// A parte mais baixa do corpo, de onde caiu.
    pub(super) low: i32,
    /// Estava de pé e ficou Caída, por falta de lugar.
    pub(super) down: bool,
}

/// Onde para cada uma das peças `low`, que acabam de cair da parede ou do teto, no estado `after`, com a altura da parte mais baixa do corpo
/// de cada uma. Uma escolhe depois da outra ([`in_order`]), e a que não acha lugar fica Caída ([`Spots::landing`]).
pub(super) fn land(mut after: Board, map: &Map, low: &[(u32, i32)]) -> Vec<Landed> {
    let map = &*after.objects.furnish(map);
    let who = in_order(&after, map, low.iter().map(|l| l.0).collect());
    let before = after.clone();
    let sight = Sight::new(&before, map);
    let base = |p: &Piece| Shape::circle(p.pos, p.radius).ok();
    let stands = after.pieces.iter();
    let stands = stands.filter(|&(&id, p)| p.body().solid() && !is_up(&after, id));
    let mut lots = Lots::new(stands.filter_map(|(&id, p)| Some((id, base(p)?))).collect());
    let mut out = Vec::with_capacity(who.len());
    for id in who {
        let Some(&p) = after.pieces.get(id) else {
            continue;
        };
        let Some(&(_, low)) = low.iter().find(|l| l.0 == id) else {
            continue;
        };
        lots.put(id, None);
        let spots = Spots::new(&after, map, (id, &p), &sight);
        let (to, down) = spots.landing(low, &mut lots);
        if let Some(q) = after.pieces.get_mut(id) {
            q.pos = to;
        }
        let down = down && apply_down(&mut after, id);
        let now = after.pieces.get(id).filter(|q| q.body().solid());
        lots.put(id, now.and_then(base));
        out.push(Landed {
            piece: id,
            from: p.pos,
            to,
            low,
            down,
        });
    }
    out
}

/// Põe de pé as peças `who` onde elas terminaram em `tick`, que ganha os lugares novos, com as portas de `after`, o estado do
/// fim. Devolve o `levantaram` do evento: cada uma e se ficou de pé.
///
/// Escolhe primeiro quem o grupo vê, e entre esses quem está no menor x, e depois no menor y; os que ele não vê vêm depois, e
/// não mudam o lugar dos outros. Só as do mesmo ponto e do mesmo tamanho se separam pelo número. Quem caiu de um salto neste Tick segue no chão.
pub(super) fn raise(
    mut after: Board,
    map: &Map,
    tick: &mut TickOutcome,
    who: Vec<u32>,
) -> Vec<(u32, bool)> {
    let who: Vec<u32> = who
        .into_iter()
        .filter(|id| !tick.drops.contains_key(id))
        .collect();
    if who.is_empty() {
        return Vec::new();
    }
    for (&id, &at) in &tick.positions {
        if let Some(p) = after.pieces.get_mut(id) {
            p.pos = at;
        }
    }
    let who = in_order(&after, map, who);
    let before = after.clone();
    // a vista é a de antes de se levantarem: a ordem entre eles não a muda
    let sight = Sight::new(&before, map);
    let mut out = ById::new();
    for id in who {
        let Some(&p) = after.pieces.get(id) else {
            continue;
        };
        let to = Spots::new(&after, map, (id, &p), &sight).first();
        out.insert(id, to.is_some());
        let Some(to) = to else {
            continue;
        };
        if let Some(q) = after.pieces.get_mut(id) {
            q.pos = to;
            q.standing = true;
        }
        if to != p.pos {
            tick.positions.insert(id, to);
            let path = tick.paths.entry(id).or_insert_with(|| vec![(p.pos, 0)]);
            path.push((to, TICK_END));
            if path.len() > PATH_POINTS_MAX {
                tick.paths.remove(&id);
            }
        }
    }
    out.iter().map(|(&id, &up)| (id, up)).collect()
}

/// O `levantaram` do evento é o de quem se levanta: as mesmas peças, em ordem.
pub(super) fn raised_fits(list: &[(u32, bool)], who: impl Iterator<Item = u32>) -> bool {
    who.eq(list.iter().map(|r| r.0))
}

/// Põe de pé quem o evento diz.
pub(super) fn lift(board: &mut Board, list: &[(u32, bool)]) {
    for &(id, _) in list.iter().filter(|r| r.1) {
        if let Some(p) = board.pieces.get_mut(id) {
            p.standing = true;
        }
    }
}

/// A peça de pé cai onde está. O enxame não cai.
pub(super) fn apply_down(board: &mut Board, piece: u32) -> bool {
    let p = board.pieces.get_mut(piece);
    let p = p.filter(|p| p.standing && p.swarm.is_none());
    p.map(|p| p.standing = false).is_some()
}

/// A peça fica de pé, em `to` se mudou de lugar. A ação de se levantar que ela ainda fazia acaba.
pub(super) fn apply_stand(board: &mut Board, piece: u32, to: Option<Point>) -> bool {
    let rising = is_rising(board, piece);
    let p = board.pieces.get_mut(piece);
    let Some(p) = p.filter(|p| !p.standing && to != Some(p.pos)) else {
        return false;
    };
    p.standing = true;
    p.pos = to.unwrap_or(p.pos);
    if rising {
        board.clock.stop(piece);
    }
    true
}
