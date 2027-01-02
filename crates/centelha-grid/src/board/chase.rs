//! Quem persegue contorna os obstáculos no fechamento do Tick e no "completar a ação" (ADR 0025): o que cada peça sabe, quem é atendido
//! primeiro, e a busca de cada uma.
//!
//! **O segredo (ADR 0018).** O caminho de uma peça que o grupo vê é notícia. A de jogador, e a aliada que mostra as intenções, buscam só
//! com o que o grupo sabe: a porta fechada que ele não vê conta como aberta, e a peça, o objeto e o chão que ele não viu não contam. A
//! outra do Mestre conhece o lugar, mas não conta com a escondida. O limite de trabalho atende primeiro as peças do grupo, depois as
//! que ele vê e por último as outras, e só se juntam numa busca peças do mesmo grupo destes: uma multidão escondida não muda o caminho
//! de quem está à vista.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet};

use super::Board;
use super::climbs;
use super::floor::SeenFloor;
use super::intent::{is_player, shows, target};
use super::view::Seen;
use crate::climb::Solid;
use crate::geometry::{Point, Shape};
use crate::ground::Ground;
use crate::map::{DoorState, Map, OpeningKind};
use crate::path::Wall;
use crate::tick::{Body, Field, Order, Route};
use crate::way::chase::{Chaser, Draft, Goal, Layer, Start, Sure, Until, clear, in_line};
use crate::way::passage::Passage;
use crate::way::{CHASE_CELL_CM, Tiles, Walk, Walker};

/// Quantas células as buscas de um Tick abrem, somadas. A que passa do limite acaba, e as seguintes esperam o Tick seguinte.
const CELLS: u64 = 100_000;

/// Quanto as perguntas de um Tick olham, somadas, em células perto dos alvos. Daí em diante a resposta é "pode haver passagem".
const ASKED: u64 = 1_000_000;

#[cfg(not(test))]
const fn limit() -> u64 {
    CELLS
}

#[cfg(test)]
fn limit() -> u64 {
    tests::LIMIT.with(std::cell::Cell::get)
}

#[cfg(not(test))]
const fn questions() -> u64 {
    ASKED
}

#[cfg(test)]
fn questions() -> u64 {
    tests::QUESTIONS.with(std::cell::Cell::get)
}

/// De quantas peças iguais atrás do mesmo alvo em diante a busca é uma só.
const TOGETHER: usize = 3;

/// Quantas vezes a busca de uma peça se refaz sem a passagem justa que o motor não aceitou.
const RETRIES: usize = 6;

/// O tabuleiro como o grupo o conhece.
struct Own {
    walls: Vec<Wall>,
    difficult: Vec<Vec<Point>>,
    ground: Ground,
}

/// O que as peças sabem do tabuleiro no começo do Tick.
pub(super) struct Minds<'a> {
    board: &'a Board,
    /// O mapa com os objetos no lugar, e o que barra nele.
    map: &'a Map,
    field: Field<'a>,
    group: &'a dyn Fn() -> Seen,
    floor: Option<&'a SeenFloor>,
    seen: OnceCell<Seen>,
    own: OnceCell<Own>,
}

/// O que têm de igual as peças que dividem uma busca. Quem só sabe o que o grupo sabe vem primeiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Kind {
    target: u32,
    /// Sabe tudo, menos a escondida.
    knows: bool,
    side: u32,
    radius: i32,
    pass: i32,
    height: i32,
    /// O alcance em que para, ou encostar.
    reach: i32,
    halves: u64,
    swarm: bool,
}

/// Uma peça que precisa de caminho.
struct Hunter<'a> {
    id: u32,
    body: &'a Body,
    speed: i32,
    kind: Kind,
    /// As iguais a ela, com as sem passagem, são bastantes para uma busca só.
    packed: bool,
}

/// O que se monta uma vez para cada modo de saber.
struct Bench {
    tiles: Tiles,
    draft: Draft,
    /// Por onde se passa: para quem contorna o muro baixo, e para quem passa por cima.
    ways: [OnceCell<Passage>; 2],
    /// Por corpo e lado, as células com as peças que barram.
    layers: BTreeMap<(i32, i32, u32, bool), Layer>,
}

/// As peças que a de um lado encontra: as que a barram e as aliadas, com o número.
struct Others {
    foes: Vec<(u32, Shape)>,
    allies: Vec<(u32, Shape)>,
}

impl<'a> Minds<'a> {
    pub(super) fn new(
        board: &'a Board,
        (map, field): (&'a Map, Field<'a>),
        group: &'a dyn Fn() -> Seen,
        floor: Option<&'a SeenFloor>,
    ) -> Self {
        Self {
            board,
            map,
            field,
            group,
            floor,
            seen: OnceCell::new(),
            own: OnceCell::new(),
        }
    }

    fn seen(&self) -> &Seen {
        self.seen.get_or_init(self.group)
    }

    fn own(&self) -> &Own {
        self.own.get_or_init(|| {
            let (board, seen) = (self.board, self.seen());
            let bare = &*self.map.bare();
            let (players, origin) = board.doors.players_map(bare);
            let is_door = |wall: usize| {
                let mut list = players.openings().iter();
                list.any(|o| o.wall() == wall && o.kind() == OpeningKind::Door)
            };
            let sees = |wall: usize| {
                let from = origin.get(wall).map_or(&[][..], Vec::as_slice);
                from.iter().any(|w| seen.doors.contains(w))
            };
            let mut states = board.doors.players_states(bare);
            for (wall, state) in &mut states {
                if is_door(*wall) && !sees(*wall) {
                    *state = DoorState::Open;
                }
            }
            let openings: Vec<usize> = players.openings().iter().map(|o| o.wall()).collect();
            let base = match self.floor {
                Some(floor) => players.without_floor().with_floor(floor),
                None => players,
            };
            let knows = |id: u32| seen.objects.contains(&id);
            let map = board.objects.furnish_onto(bare, &base, &knows);
            Own {
                walls: map.walls_with_doors(&states, &|wall| openings.contains(&wall)),
                difficult: map.difficult(),
                ground: map.ground(),
            }
        })
    }

    /// O tabuleiro como a peça que sabe tudo (`knows`), ou só o que o grupo sabe, o conhece.
    fn field(&self, knows: bool) -> Field<'_> {
        if knows {
            return self.field;
        }
        let own = self.own();
        Field {
            walls: &own.walls,
            difficult: &own.difficult,
            ground: Some(&own.ground),
        }
    }

    /// O chão de verdade, para quem só conta com o que o grupo viu dele. O da vista vem em células, e a beira dele fica até meia célula
    /// longe da verdadeira: por ele, a peça pararia nela Tick após Tick.
    fn sure(&self, knows: bool) -> Option<Sure<'_>> {
        let floor = self.floor.filter(|_| !knows)?;
        Some((self.field.ground?, floor.known()))
    }

    fn knows(&self, id: u32) -> bool {
        !shows(self.board, id)
    }

    /// Nada entre a peça, em `a`, e o alvo dela, em `b`, pelo que ela sabe.
    pub(super) fn in_line(&self, id: u32, a: Point, b: Point) -> bool {
        let knows = self.knows(id);
        let Some(p) = self.board.pieces.get(id) else {
            return true;
        };
        in_line(
            p.body().steps(),
            self.field(knows),
            self.sure(knows),
            (a, b),
        )
    }

    /// O que `order` anda da peça `id` até `at`, e o que andaria sem as outras peças, pelo que ela sabe: a que as outras seguram anda
    /// menos de um décimo.
    pub(super) fn is_held(&self, id: u32, order: &Order, at: Point) -> bool {
        let Some(p) = self.board.pieces.get(id) else {
            return false;
        };
        let walked = |field| crate::tick::walked_of(&p.body(), order, at, field);
        // quem andou um décimo do passo inteiro também andou um décimo do que podia
        let step = 1000 * u64::from(order.speed().unsigned_abs());
        if walked(self.field).0.saturating_mul(10) >= step {
            return false;
        }
        let (done, would) = walked(self.field(self.knows(id)));
        done.saturating_mul(10) < would
    }

    /// As peças que a de tipo `kind` conhece. As que estão na parede e no teto só contam se o corpo delas chega à altura da dela.
    fn others(&self, kind: &Kind, up: &[(u32, Solid)]) -> Others {
        let board = self.board;
        let known = |id: u32| {
            if kind.knows {
                !board.hidden.contains(id)
            } else {
                self.seen().pieces.contains(&id)
            }
        };
        let mut out = Others {
            foes: Vec::new(),
            allies: Vec::new(),
        };
        // o enxame não barra nem é barrado, e não disputa lugar
        if kind.swarm {
            return out;
        }
        for (&id, p) in board.pieces.iter() {
            if !p.body().solid() || !known(id) {
                continue;
            }
            let rounds = match up.iter().find(|u| u.0 == id) {
                Some((_, solid)) => {
                    let foot = self.field.ground.map_or(0, |g| g.floor_at(p.pos));
                    solid.over_floor(foot, kind.height)
                }
                None => vec![(p.pos, p.radius)],
            };
            let list = if p.side == kind.side {
                &mut out.allies
            } else {
                &mut out.foes
            };
            let circles = rounds
                .into_iter()
                .filter_map(|(q, r)| Shape::circle(q, r).ok());
            list.extend(circles.map(|c| (id, c)));
        }
        out
    }

    /// Por onde vai cada peça de `orders` que persegue com a reta barrada. `whole` é a ordem inteira de uma vez, sem o limite do Tick.
    pub(super) fn routes(
        &self,
        bodies: &BTreeMap<u32, Body>,
        orders: &BTreeMap<u32, Order>,
        whole: bool,
    ) -> BTreeMap<u32, Route> {
        let mut out = BTreeMap::new();
        let chasing = |(&id, order): (&u32, &'_ Order)| {
            let to = target(order).filter(|t| bodies.contains_key(t))?;
            (order.speed() > 0 && bodies.contains_key(&id)).then_some((id, to))
        };
        let all: Vec<(u32, u32)> = orders.iter().filter_map(chasing).collect();
        if all.is_empty() {
            return out;
        }
        let up = climbs::bodies_up(self.board, self.map, self.field);
        // a reta não olha as células: a grade só se monta para a primeira barrada
        let bare = Tiles::bare(CHASE_CELL_CM);
        let mut benches: BTreeMap<bool, Bench> = BTreeMap::new();
        let mut others: BTreeMap<(bool, u32, i32, bool), Others> = BTreeMap::new();
        let tier = |id: u32| match () {
            () if is_player(self.board, id) => 0,
            () if self.seen().pieces.contains(&id) => 1,
            () => 2,
        };
        let mut left = if whole { u64::MAX } else { limit() };
        let mut asked = 0;
        // a folga das células se mede uma vez só, para o maior corpo
        let widest = { all.iter() }.filter_map(|a| bodies.get(&a.0));
        let widest = widest.map(Body::pass_radius).max().unwrap_or(0);
        for turn in 0..3 {
            let mut mine: Vec<(u32, u32)> =
                all.iter().copied().filter(|a| tier(a.0) == turn).collect();
            // a vez começa, a cada Tick, na peça seguinte
            let count = u32::try_from(mine.len()).unwrap_or(u32::MAX).max(1);
            let first = usize::try_from(self.board.clock.tick() % count).unwrap_or(0);
            mine.rotate_left(first);
            let mut hunters: Vec<Hunter<'_>> = Vec::new();
            for (id, to) in mine {
                let (Some(body), Some(it), Some(order)) =
                    (bodies.get(&id), bodies.get(&to), orders.get(&id))
                else {
                    continue;
                };
                let knows = self.knows(id);
                // o caminho até quem o grupo não vê contaria onde ele está
                if !knows && !self.seen().pieces.contains(&to) {
                    continue;
                }
                let kind = Kind {
                    target: to,
                    knows,
                    side: body.side,
                    radius: body.radius,
                    pass: body.pass_radius(),
                    height: body.height,
                    reach: match order {
                        Order::Approach { .. } => body.reach.max(0),
                        _ => 0,
                    },
                    halves: body.climber().climb_halves(),
                    swarm: body.swarm.is_some(),
                };
                let others = others
                    .entry((knows, kind.side, kind.height, kind.swarm))
                    .or_insert_with(|| self.others(&kind, &up));
                let foes = without(&others.foes, &[to]);
                let allies = without(&others.allies, &[to, id]);
                let chaser = self.chaser(body, knows, &bare, (&foes, &allies));
                if !chaser.straight(body.pos, goal(body, it, kind.reach), order.jump()) {
                    hunters.push(Hunter {
                        id,
                        body,
                        speed: order.speed(),
                        kind,
                        packed: false,
                    });
                }
            }
            let mut count: BTreeMap<Kind, usize> = BTreeMap::new();
            for h in &hunters {
                *count.entry(h.kind).or_default() += 1;
            }
            let mut ends: BTreeMap<Kind, Option<BTreeSet<usize>>> = BTreeMap::new();
            hunters.retain_mut(|h| {
                let kind = h.kind;
                h.packed = count.get(&kind).is_some_and(|&n| n >= TOGETHER);
                let (Some(others), Some(it)) = (
                    others.get(&(kind.knows, kind.side, kind.height, kind.swarm)),
                    bodies.get(&kind.target),
                ) else {
                    return true;
                };
                let bench = { benches.entry(kind.knows) }.or_insert_with(|| self.bench(kind.knows));
                // sem passagem, vai em reta, e não gasta a vez das outras
                !self.is_apart(bench, others, (h, it, widest), &mut ends, &mut asked)
            });
            let mut done: BTreeSet<u32> = BTreeSet::new();
            let mut served = false;
            for n in 0..hunters.len() {
                let hunter = &hunters[n];
                if done.contains(&hunter.id) {
                    continue;
                }
                if served && left == 0 {
                    out.insert(hunter.id, Route::Wait);
                    continue;
                }
                served = true;
                let kind = hunter.kind;
                let pack: Vec<&Hunter<'_>> = if hunter.packed {
                    hunters.iter().filter(|h| h.kind == kind).collect()
                } else {
                    vec![hunter]
                };
                done.extend(pack.iter().map(|h| h.id));
                let (Some(others), Some(it)) = (
                    others.get(&(kind.knows, kind.side, kind.height, kind.swarm)),
                    bodies.get(&kind.target),
                ) else {
                    continue;
                };
                let bench = { benches.entry(kind.knows) }.or_insert_with(|| self.bench(kind.knows));
                // a primeira da vez não espera, nem pelas tentativas de novo
                let room = (left, n == 0);
                let spent = self.search(bench, others, (&pack, it), (whole, room), &mut out);
                left = left.saturating_sub(spent);
            }
        }
        out
    }

    fn bench(&self, knows: bool) -> Bench {
        let size = (self.map.width(), self.map.height());
        let mut tiles = Tiles::with_side(self.field(knows), size, CHASE_CELL_CM);
        if let Some((_, known)) = self.sure(knows) {
            tiles.forget(known);
        }
        Bench {
            tiles,
            draft: Draft::default(),
            ways: Default::default(),
            layers: BTreeMap::new(),
        }
    }

    fn chaser<'b>(
        &'b self,
        body: &Body,
        knows: bool,
        tiles: &'b Tiles,
        (foes, allies): (&'b [Shape], &'b [Shape]),
    ) -> Chaser<'b> {
        let walk = Walk {
            tiles,
            field: self.field(knows),
            tokens: foes,
            body: Walker {
                radius: body.pass_radius(),
                steps: body.steps(),
                support: body.climber(),
                over: body.swarm.is_some(),
            },
        };
        Chaser {
            walk,
            sure: self.sure(knows),
            allies,
        }
    }

    /// Se não há passagem da peça até o alvo, pelo que ela sabe. Na dúvida, há. `ends` guarda, por tipo, onde se para perto do alvo, e
    /// `asked`, quanto já se olhou.
    fn is_apart(
        &self,
        bench: &Bench,
        others: &Others,
        (h, it, widest): (&Hunter<'_>, &Body, i32),
        ends: &mut BTreeMap<Kind, Option<BTreeSet<usize>>>,
        asked: &mut u64,
    ) -> bool {
        let foes = without(&others.foes, &[h.kind.target]);
        let chaser = self.chaser(h.body, h.kind.knows, &bench.tiles, (&foes, &[]));
        let clear = clear(&chaser.walk, widest);
        let ways = bench.ways[usize::from(h.kind.swarm)].get_or_init(|| Passage::new(&clear));
        let parts = ends.entry(h.kind).or_insert_with(|| {
            if *asked >= questions() {
                return None;
            }
            let (parts, looked) = chaser.parts(&clear, ways, goal(h.body, it, h.kind.reach));
            *asked += looked;
            Some(parts)
        });
        let Some(parts) = parts else {
            return false;
        };
        chaser.is_apart(ways, &chaser.start(&clear, h.body.pos), parts)
    }

    /// A busca de `pack`, todas do mesmo tipo, até `it`. Devolve quantas células abriu. Passadas as `left`, quem ainda precisa de uma
    /// busca própria espera, menos a primeira do grupo, com `first`.
    fn search(
        &self,
        bench: &mut Bench,
        others: &Others,
        (pack, it): (&[&Hunter<'_>], &Body),
        (whole, (left, first)): (bool, (u64, bool)),
        out: &mut BTreeMap<u32, Route>,
    ) -> u64 {
        let Some(lead) = pack.first() else {
            return 0;
        };
        let kind = lead.kind;
        let (foes, allies) = (
            without(&others.foes, &[kind.target]),
            without(&others.allies, &[kind.target]),
        );
        let Bench {
            tiles,
            draft,
            layers,
            ..
        } = bench;
        let chaser = self.chaser(lead.body, kind.knows, tiles, (&foes, &allies));
        let layer = layers
            .entry((kind.pass, kind.height, kind.side, kind.swarm))
            .or_insert_with(|| {
                let mut layer = Layer::new(&chaser.walk);
                for (_, token) in &others.foes {
                    layer.stamp(token, true);
                }
                layer
            });
        let aimed: Vec<&Shape> = { others.foes.iter() }
            .filter(|f| f.0 == kind.target)
            .map(|f| &f.1)
            .collect();
        for token in &aimed {
            layer.stamp(token, false);
        }
        let goal = goal(lead.body, it, kind.reach);
        let until = |h: &Hunter<'_>| {
            if whole {
                Until::There
            } else {
                Until::Walked(2 * h.speed.unsigned_abs())
            }
        };
        let starts: Vec<Start> = { pack.iter() }
            .map(|h| chaser.start(&layer.clear, h.body.pos))
            .collect();
        let mut opened = chaser.flood(
            layer,
            goal,
            (&starts, !lead.packed),
            &BTreeSet::new(),
            draft,
        );
        let mut again = Vec::new();
        for (h, start) in pack.iter().zip(starts) {
            match chaser.draw(layer, goal, &start, until(h), draft) {
                Ok(Some(path)) => {
                    out.insert(h.id, Route::Along(path));
                }
                // sem caminho, vai em reta
                Ok(None) => {}
                Err(tight) => again.push((h, start, BTreeSet::from_iter(tight))),
            }
        }
        for (h, start, mut shut) in again {
            let starts = [start];
            let sure = first && h.id == lead.id;
            for _ in 0..RETRIES {
                if opened >= left && !sure {
                    out.insert(h.id, Route::Wait);
                    break;
                }
                opened += chaser.flood(layer, goal, (&starts, true), &shut, draft);
                match chaser.draw(layer, goal, &starts[0], until(h), draft) {
                    Ok(path) => {
                        out.extend(path.map(|p| (h.id, Route::Along(p))));
                        break;
                    }
                    Err(tight) => shut.extend(tight),
                }
            }
        }
        for token in &aimed {
            layer.stamp(token, true);
        }
        opened
    }
}

/// As formas das peças da lista, sem as de número `ids`.
fn without(list: &[(u32, Shape)], ids: &[u32]) -> Vec<Shape> {
    let rest = list.iter().filter(|s| !ids.contains(&s.0));
    rest.map(|s| s.1).collect()
}

/// Onde a peça `me`, que alcança `reach` cm além da base, para perto de `it`.
fn goal(me: &Body, it: &Body, reach: i32) -> Goal {
    // o enxame entra no alvo, até a base menor ficar dentro da maior
    let (touch, far) = if me.swarm.is_some() {
        (0, (me.radius - it.radius).abs())
    } else {
        let touch = me.radius.saturating_add(it.radius);
        (touch, touch.saturating_add(reach))
    };
    Goal {
        at: it.pos,
        touch,
        far,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::super::{Board, EventKind, Intent, Owner, Piece, Role, apply, validate};
    use super::*;
    use crate::Dir;
    use crate::clock::{Mode, Pace};
    use crate::geometry::length_millis;
    use crate::ground::Support;
    use crate::timing::TimingPhase;

    thread_local!(pub(super) static LIMIT: Cell<u64> = const { Cell::new(CELLS) });
    thread_local!(pub(super) static QUESTIONS: Cell<u64> = const { Cell::new(ASKED) });

    /// O beco aberto para a esquerda, com o alvo do outro lado do fundo.
    const ALLEY: &str = r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[{"tipo":"piso","pontos":[[0,0],[1000,0],[1000,1000],[0,1000]]}],"beiras":[],"muros":[
        {"de":[300,300],"ate":[600,300],"espessura":10,"tapa":true},
        {"de":[600,300],"ate":[600,700],"espessura":10,"tapa":true},
        {"de":[300,700],"ate":[600,700],"espessura":10,"tapa":true}]}"#;

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).expect("ponto")
    }

    fn piece(x: i32, y: i32, owner: Owner) -> Piece {
        Piece {
            pos: p(x, y),
            radius: 25,
            facing: Dir::new(1, 0).expect("direção"),
            standing: true,
            side: u32::from(owner == Owner::Master),
            overhead_lift: 10,
            reach: 100,
            height: 170,
            support: Support::Biped,
            owner,
            pace: Pace {
                movement_cm: 250,
                dash_cm: 600,
                run_cm: 900,
            },
            key: None,
            swarm: None,
        }
    }

    fn go(b: &mut Board, m: &Map, intent: &Intent) -> Vec<EventKind> {
        let events = validate(b, m, Role::Master, intent).expect("o pedido");
        for e in &events {
            apply(b, m, e).expect("o evento");
        }
        events.into_iter().map(|e| e.kind).collect()
    }

    /// O alvo, peça 1, e quem o persegue de dentro do beco, da peça 2 em diante.
    fn alley(hunters: &[(i32, i32, Owner)]) -> (Map, Board) {
        let m = Map::from_json(ALLEY).expect("mapa");
        let b = on(&m, hunters);
        (m, b)
    }

    /// O mesmo, no mapa `m`.
    fn on(m: &Map, hunters: &[(i32, i32, Owner)]) -> Board {
        let mut b = Board::new(m, Mode::Pgr);
        let all: Vec<(u32, Piece)> = { 1.. }
            .zip(
                [piece(800, 500, Owner::Player(7))]
                    .into_iter()
                    .chain(hunters.iter().map(|&(x, y, owner)| piece(x, y, owner))),
            )
            .collect();
        for &(piece, body) in &all {
            go(&mut b, m, &Intent::Place { piece, body });
        }
        let rolls = all.iter().map(|&(id, _)| (id, 12, 1)).collect();
        go(&mut b, m, &Intent::Initiative { rolls });
        while all
            .iter()
            .any(|&(id, _)| b.clock().phase(id) != Some(TimingPhase::Idle))
        {
            go(&mut b, m, &Intent::CloseTick);
        }
        for &(piece, _) in &all[1..] {
            let order = Order::Approach {
                target: 1,
                speed: 100,
                jump: false,
            };
            go(&mut b, m, &Intent::Order { piece, order });
        }
        b
    }

    fn routes(b: &Board, m: &Map) -> BTreeMap<u32, Route> {
        let (walls, ground) = (m.path_walls(), m.ground());
        let field = Field {
            walls: &walls,
            difficult: &[],
            ground: Some(&ground),
        };
        let group = || super::super::view::seen_now(b, m, super::super::view::Audience::Players);
        let minds = Minds::new(b, (m, field), &group, None);
        let bodies = b.pieces().iter().map(|(&id, q)| (id, q.body())).collect();
        let orders = b.orders().iter().map(|(&id, o)| (id, o.clone())).collect();
        minds.routes(&bodies, &orders, false)
    }

    /// Quanto falta de caminho da peça `id` até o alvo, pela busca fina e sem as outras peças, em cm.
    fn left(b: &Board, m: &Map, id: u32) -> u64 {
        let walls = m.path_walls();
        let field = Field {
            walls: &walls,
            difficult: &[],
            ground: None,
        };
        let tiles = Tiles::new(field, (1000, 1000));
        let (me, it) = (b.pieces.get(id).expect("peça"), p(800, 500));
        let walk = Walk {
            tiles: &tiles,
            field,
            tokens: &[],
            body: Walker {
                radius: me.radius,
                steps: me.body().steps(),
                support: me.support,
                over: false,
            },
        };
        let way = walk.find(me.pos, it, 0).expect("caminho");
        let legs = [vec![me.pos], way].concat();
        let long = |w: &[Point]| length_millis(w[1].x() - w[0].x(), w[1].y() - w[0].y());
        legs.windows(2).map(long).sum::<u64>() / 1000
    }

    #[test]
    fn with_one_search_a_tick_all_get_there() {
        LIMIT.with(|l| l.set(1));
        // de duas em duas de raios diferentes, para nenhuma dividir a busca
        let at: Vec<(i32, i32, Owner)> = (0..6)
            .map(|n| (380 + 80 * (n % 2), 400 + 90 * (n / 2), Owner::Master))
            .collect();
        let (m, mut b) = alley(&at);
        for (n, id) in (2..8).enumerate() {
            let q = b.pieces.get_mut(id).expect("peça");
            q.radius = 20 + n as i32;
        }
        let mut waited = 0;
        let rest = |b: &Board| (2..8).map(|id| left(b, &m, id)).collect::<Vec<u64>>();
        let mut before = rest(&b);
        for _ in 0..120 {
            let found = routes(&b, &m);
            let waits = |id: &u32| found.get(id) == Some(&Route::Wait);
            let along = found.values().filter(|r| **r != Route::Wait).count();
            // uma das que o grupo vê e uma das outras
            assert!(along <= 2, "{found:?}");
            let stay: Vec<(u32, Point)> = { b.pieces().iter() }
                .filter(|(id, _)| waits(id))
                .map(|(&id, q)| (id, q.pos))
                .collect();
            waited += stay.len();
            go(&mut b, &m, &Intent::CloseTick);
            // quem espera fica no lugar, com a ordem viva
            for (id, pos) in stay {
                assert_eq!(b.pieces().get(id).map(|q| q.pos), Some(pos), "{id}");
                assert!(b.orders().get(id).is_some(), "{id}");
            }
            // o que falta de cada uma nunca aumenta
            let now = rest(&b);
            let back = now.iter().zip(&before).any(|(n, was)| n > was);
            assert!(!back, "{now:?} depois de {before:?}");
            before = now;
        }
        assert!(waited > 10, "{waited}");
        for (&id, q) in b.pieces().iter().filter(|q| *q.0 > 1) {
            let far = 100 + 25 + q.radius;
            let d2 = crate::geometry::dist2(q.pos, p(800, 500));
            assert!(
                q.pos.x() > 600 && d2 <= i64::from((far + 1).pow(2)),
                "{id}: {:?}",
                q.pos
            );
        }
        LIMIT.with(|l| l.set(CELLS));
    }

    #[test]
    fn the_group_is_served_first() {
        LIMIT.with(|l| l.set(1));
        let (m, b) = alley(&[
            (400, 400, Owner::Master),
            (400, 480, Owner::Master),
            (400, 560, Owner::Player(8)),
            (400, 640, Owner::Player(8)),
        ]);
        let served = |found: &BTreeMap<u32, Route>, ids: [u32; 2]| {
            { ids.into_iter() }
                .filter(|id| matches!(found.get(id), Some(Route::Along(_))))
                .count()
        };
        // a primeira de cada vez é sempre atendida; a outra espera
        let found = routes(&b, &m);
        assert_eq!((served(&found, [2, 3]), served(&found, [4, 5])), (1, 1));
        // com o limite para três, a que espera não é do grupo
        let three = (1..200).find_map(|n| {
            LIMIT.with(|l| l.set(50 * n));
            let found = routes(&b, &m);
            let both = (served(&found, [2, 3]), served(&found, [4, 5]));
            (both.0 + both.1 == 3).then_some(both)
        });
        assert_eq!(three, Some((1, 2)));
        LIMIT.with(|l| l.set(CELLS));
    }

    /// Num grupo, cada peça cuja passagem justa o motor recusa faz buscas próprias: elas também contam no limite.
    #[test]
    fn the_tries_again_count_too() {
        // um vão da largura exata do corpo, num muro um pouco torto
        let m = Map::from_json(
            r#"{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[{"tipo":"piso","pontos":[[0,0],[1000,0],[1000,1000],[0,1000]]}],"beiras":[],"muros":[
            {"de":[410,0],"ate":[389,466],"espessura":10,"tapa":true},
            {"de":[386,526],"ate":[364,1000],"espessura":10,"tapa":true}]}"#,
        )
        .expect("mapa");
        let at: Vec<(i32, i32, Owner)> = (0..40)
            .map(|n| (40 + 60 * (n % 5), 250 + 60 * (n / 5), Owner::Master))
            .collect();
        let b = on(&m, &at);
        let waits = |limit: u64| {
            LIMIT.with(|l| l.set(limit));
            let found = routes(&b, &m);
            found.values().filter(|r| **r == Route::Wait).count()
        };
        let all = [waits(u64::MAX), waits(1)];
        LIMIT.with(|l| l.set(CELLS));
        assert_eq!(all[0], 0);
        assert!(all[1] >= 5, "{all:?}");
    }

    /// Uma multidão escondida que estoura o limite não muda a rota de quem está à vista.
    #[test]
    fn a_hidden_crowd_takes_nothing_from_who_is_seen() {
        let base = [
            (400, 400, Owner::Player(8)),
            (400, 480, Owner::Player(8)),
            (400, 560, Owner::Master),
            (480, 560, Owner::Master),
        ];
        let text = ALLEY.replace(
            r#"{"de":[300,300]"#,
            r#"{"de":[20,860],"ate":[880,860],"espessura":10,"tapa":true},{"de":[300,300]"#,
        );
        let m = Map::from_json(&text).expect("mapa");
        let plain = on(&m, &base);
        let mut crowded = plain.clone();
        for n in 0..30 {
            let body = Piece {
                radius: 20 + n % 7,
                ..piece(50 + 54 * (n % 17), 895 + 54 * (n / 17), Owner::Master)
            };
            let id = 100 + n as u32;
            let hide = Intent::PlaceHidden { piece: id, body };
            go(&mut crowded, &m, &hide);
        }
        let rolls = (100..130).map(|id| (id, 12, 1)).collect();
        go(&mut crowded, &m, &Intent::Initiative { rolls });
        for piece in 100..130 {
            let order = Order::Follow {
                target: 1,
                speed: 100,
            };
            go(&mut crowded, &m, &Intent::Order { piece, order });
        }
        for limit in [1, 1_000, 5_000] {
            LIMIT.with(|l| l.set(limit));
            let (a, mut b) = (routes(&plain, &m), routes(&crowded, &m));
            let hidden = b.split_off(&100);
            assert_eq!(a, b, "{limit}");
            assert!(!a.is_empty());
            assert!(hidden.values().any(|r| *r == Route::Wait), "{limit}");
        }
        LIMIT.with(|l| l.set(CELLS));
    }

    #[test]
    fn three_together_make_one_search() {
        LIMIT.with(|l| l.set(1));
        let at = |n: i32| (400, 380 + 70 * n, Owner::Master);
        for (count, waits) in [(2, 1), (3, 0), (5, 0)] {
            let hunters: Vec<(i32, i32, Owner)> = (0..count).map(at).collect();
            let (m, b) = alley(&hunters);
            let found = routes(&b, &m);
            let waiting = found.values().filter(|r| **r == Route::Wait).count();
            assert_eq!(waiting, waits, "{count}: {found:?}");
        }
        LIMIT.with(|l| l.set(CELLS));
    }

    /// Três numa sala fechada e uma no beco, cada uma de um tamanho: seja de quem for a vez, a do beco anda já, e as outras vão em reta.
    #[test]
    fn who_has_no_way_takes_no_turn() {
        LIMIT.with(|l| l.set(1));
        let room = r#"{"de":[0,860],"ate":[1000,860],"espessura":10,"tapa":true},{"de":[300,300]"#;
        let m = Map::from_json(&ALLEY.replace(r#"{"de":[300,300]"#, room)).expect("mapa");
        let at = [(100, 930), (200, 930), (300, 930), (400, 400)];
        let mut b = on(&m, &at.map(|(x, y)| (x, y, Owner::Master)));
        for (n, id) in (0..).zip(2..6) {
            b.pieces.get_mut(id).expect("peça").radius = 20 + n;
        }
        for _ in 0..4 {
            let found = routes(&b, &m);
            let along: Vec<u32> = found.keys().copied().collect();
            assert!(matches!(found.get(&5), Some(Route::Along(_))), "{found:?}");
            assert_eq!(along, [5]);
            // sem a pergunta, a vez roda entre as quatro
            QUESTIONS.with(|q| q.set(0));
            assert!(routes(&b, &m).values().any(|r| *r == Route::Wait));
            QUESTIONS.with(|q| q.set(ASKED));
            go(&mut b, &m, &Intent::CloseTick);
        }
        LIMIT.with(|l| l.set(CELLS));
    }

    /// Um mapa de salas de 200 cm: cada divisa aberta, fechada, baixa ou com um vão, e uns pisos mais altos.
    fn rooms(sides: &[(u8, i32)], floors: &[i32]) -> String {
        let mut walls = Vec::new();
        for (n, &(kind, gap)) in (0..).zip(sides) {
            let (i, j) = (n % 5, n / 5 % 5);
            let (x, y) = (200 * i, 200 * j);
            let mut wall = |a: i32, b: i32| {
                let [p, q] = [a, b].map(|t| if n < 25 { (x + t, y) } else { (x, y + t) });
                let what = if kind == 1 {
                    r#""tapa":false"#
                } else {
                    r#""tapa":true"#
                };
                walls.push(format!(
                    r#"{{"de":[{},{}],"ate":[{},{}],"espessura":10,{what}}}"#,
                    p.0, p.1, q.0, q.1
                ));
            };
            match kind {
                0 | 5..=8 => {}
                1..=4 => wall(0, 200),
                _ => {
                    wall(0, 40);
                    wall(40 + gap, 200);
                }
            }
        }
        let floors: Vec<String> = { (0..).zip(floors) }
            .map(|(n, &high)| {
                let (x, y) = (200 * (n % 5), 200 * (n / 5));
                let (u, v) = (x + 200, y + 200);
                let at = format!("[[{x},{y}],[{u},{y}],[{u},{v}],[{x},{v}]]");
                format!(r#"{{"tipo":"piso","altura":{high},"pontos":{at}}}"#)
            })
            .collect();
        format!(
            r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[{}],"beiras":[],"muros":[{}]}}"#,
            floors.join(","),
            walls.join(",")
        )
    }

    thread_local!(static ASIDE: Cell<(usize, usize)> = const { Cell::new((0, 0)) });

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig { cases: 200, failure_persistence: None, ..Default::default() })]

        /// Sem o limite, a pergunta não muda nada: onde ela diz que não há passagem, a busca inteira também não acha.
        fn asks(
            sides in proptest::collection::vec((0..14_u8, 20..130_i32), 50),
            floors in proptest::collection::vec(proptest::sample::select(vec![0, 0, 0, 0, 30, 100]), 25),
            hunters in proptest::collection::vec(((10..990_i32, 10..990_i32), 5..60_i32, 0..6_u8), 1..9),
            prey in (10..990_i32, 10..990_i32),
        ) {
            let m = Map::from_json(&rooms(&sides, &floors)).expect("mapa");
            let owner = |k: u8| if k == 0 { Owner::Player(8) } else { Owner::Master };
            // põem-se num mapa vazio, e só depois vão para o lugar sorteado
            let at: Vec<(i32, i32, Owner)> = { (0..).zip(&hunters) }
                .map(|(n, h)| (50 + 100 * n, 100, owner(h.2)))
                .collect();
            let bare = Map::from_json(&rooms(&[], &[0; 25])).expect("mapa");
            let mut b = on(&bare, &at);
            b.pieces.get_mut(1).expect("alvo").pos = p(prey.0, prey.1);
            for (id, &((x, y), radius, kind)) in (2..).zip(&hunters) {
                let q = b.pieces.get_mut(id).expect("peça");
                q.pos = p(x, y);
                // umas iguais, para dividirem a busca
                q.radius = if kind < 4 { 25 } else { radius };
                q.swarm = (kind == 5).then_some(radius / 2 + 1);
            }
            LIMIT.with(|l| l.set(u64::MAX));
            QUESTIONS.with(|q| q.set(0));
            let all = routes(&b, &m);
            QUESTIONS.with(|q| q.set(ASKED));
            assert_eq!(all, routes(&b, &m));
            // com o limite no mínimo, some da fila quem não tem passagem
            LIMIT.with(|l| l.set(1));
            let asked = routes(&b, &m).len();
            QUESTIONS.with(|q| q.set(0));
            let plain = routes(&b, &m).len();
            QUESTIONS.with(|q| q.set(ASKED));
            LIMIT.with(|l| l.set(CELLS));
            let (none, some) = ASIDE.get();
            ASIDE.set((none + plain.saturating_sub(asked), some + all.len()));
        }
    }

    #[test]
    fn no_passage_means_no_way() {
        asks();
        let (none, some) = ASIDE.get();
        println!("{none} a mais fora da fila, {some} com caminho");
        assert!(none > 20 && some > 100, "{none} {some}");
    }
}
