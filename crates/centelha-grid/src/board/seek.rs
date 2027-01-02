//! A busca do caminho por trechos (ADR 0024, seção 3): do chão, da parede ou do teto a um lugar de um deles, para a tela propor a ordem.
//!
//! A busca propõe, e o motor confere, como na do chão ([`crate::way`]). Ela tem três tempos:
//! 1. o caminho de menor tempo numa grade de 20 cm, que tem o chão, o teto e cada face de parede, com os dois passos da peça;
//! 2. cada trecho esticado em reta, e o lugar de cada troca de apoio levado ao que gasta menos;
//! 3. a ordem inteira andada pelo motor. O que ele não aceita não se oferece.
//!
//! O tempo que decide é o do jogo, em Ticks: quem chega pelo chão no mesmo Tick vai pelo chão, e troca de apoio que não ganha um Tick não se
//! faz. Os trechos de chão saem da busca do chão, e o chão em linha reta, sem nada que o atrase, nem se compara: é a ordem de sempre.
//!
//! Tudo sai do tabuleiro e do mapa de quem pergunta. Para o jogador são os da vista dele ([`super::preview::board_of`]): a secreta que
//! ele não conhece é um muro nesse mapa, e a resposta não tem como dizer outra coisa.

use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::rc::Rc;

use super::holds::{Face, Hold};
use super::intent::walls_for;
use super::prone::meets;
use super::{Board, ROUTE_MAX, climbs};
use crate::climb::{Lean, Pose, Probe, Rate, Site, Solid, Stop, Way, priced};
use crate::geometry::{Point, Shape, length_millis, point_in_polygon};
use crate::map::Map;
use crate::run::{Run, Runs};
use crate::tick::{Body, Field, Order};
use crate::way::{Tiles, Walk, Walker};

/// O lado da célula da grade, em cm.
const CELL: i32 = 20;
/// A folga dos trechos de chão, em cm: a mesma da régua da tela.
const SLACK: i32 = 2;
/// Quanto a grade do chão aceita a base dentro de um muro, em cm: o centro da célula quase nunca cai no meio de um vão justo. Quem diz se
/// a peça passa é o motor, e se ele recusa a busca se refaz sem isto.
const LOOSE: i32 = 6;
/// O mesmo para o vão que a grade não viu: do centro da célula ao canto dela.
const CORNER: i32 = 14;
/// Quantas vezes a busca se refaz sem as passagens que o motor não aceitou.
const RETRIES: usize = 12;
/// Os passos da grade: os oito vizinhos, e os oito do cavalo, para o caminho torto não parecer bem mais longo que é.
const STEPS: [(i32, i32); 16] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (1, -1),
    (-1, 1),
    (-1, -1),
    (2, 1),
    (2, -1),
    (-2, 1),
    (-2, -1),
    (1, 2),
    (1, -2),
    (-1, 2),
    (-1, -2),
];

/// Aonde a peça quer ir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    /// Um ponto do chão.
    Floor(Point),
    /// Um lugar numa face de um muro. A altura que passa do que o muro apoia vira a mais perto que serve.
    Wall {
        /// O muro, no mapa de quem pergunta.
        wall: usize,
        /// A face.
        face: Face,
        /// Quanto ao longo do muro, em cm da ponta `de`.
        along: i32,
        /// A altura do centro da base, em cm absolutos.
        z: i32,
    },
    /// O teto, em cima deste ponto.
    Ceiling(Point),
}

/// O caminho achado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Os trechos da ordem. Vazio se a peça já está lá.
    pub route: Vec<Way>,
    /// Quanto do passo ele gasta: `spent` dividido por `tick` é o número de Ticks.
    pub spent: u64,
    /// Quanto vale um Tick inteiro.
    pub tick: u64,
    /// A peça sai do chão.
    grounded: bool,
}

impl Found {
    /// O caminho que é só de chão, de quem já está nele: os pontos da ordem de sempre, sem o lugar em que a peça está.
    pub fn on_floor(&self) -> Option<&[Point]> {
        match self.route.as_slice() {
            _ if !self.grounded => None,
            [] => Some(&[]),
            [Way::Floor(points)] => Some(points),
            _ => None,
        }
    }
}

/// A grade da busca do chão com os muros, as portas e os objetos de agora, para quem não tem a da tela.
pub fn tiles(board: &Board, map: &Map) -> Tiles {
    let map = board.objects.furnish(map);
    let (walls, difficult) = (walls_for(board, &map, true, &[]), map.difficult());
    let field = Field {
        walls: &walls,
        difficult: &difficult,
        ground: Some(&map.ground()),
    };
    Tiles::new(field, (map.width(), map.height()))
}

/// O caminho de menor tempo da peça `piece` até `goal`, com o passo de chão `speed` e o da parede que lhe corresponde. `None` se não há
/// caminho, se o lugar está tomado, ou se a peça está Caída.
///
/// `tiles` é a grade da busca do chão, feita com os muros e as portas de agora, e `tokens`, as peças que a régua desvia no chão. A peça que
/// não escala só anda no chão.
pub fn seek(
    board: &Board,
    map: &Map,
    (tiles, tokens): (&Tiles, &[Shape]),
    (piece, speed): (u32, i32),
    goal: Goal,
) -> Option<Found> {
    let p = board.pieces.get(piece).filter(|p| p.standing)?;
    let climber = board.climbers.get(piece);
    let rate = climbs::rate(board, &board.clock, piece, speed).unwrap_or(Rate {
        floor: speed,
        climb: 0,
    });
    let (furnished, bare) = (board.objects.furnish(map), map.bare());
    let (walls, difficult) = (
        walls_for(board, &furnished, true, &[]),
        furnished.difficult(),
    );
    let ground = furnished.ground();
    let (room, runs) = (bare.room(), Runs::new(bare.walls()));
    let plain = climbs::plain(board, &bare);
    let site = Site {
        map: &bare,
        room: &room,
        runs: &runs,
        field: Field {
            walls: &walls,
            difficult: &difficult,
            ground: Some(&ground),
        },
        holds: &plain,
    };
    let body = p.body();
    let others = board.pieces.iter().filter(|o| *o.0 != piece);
    let solid = |id: u32, q: &super::Piece| {
        let hold = board.climbers.get(id).and_then(|c| c.hold);
        Solid::new(&site, &q.body(), Pose { at: q.pos, hold })
    };
    let bars = others.filter(|o| p.blocked_by(o.1));
    let (foes, friends): (Vec<_>, Vec<_>) = bars
        .map(|(&id, q)| (q.side != p.side, solid(id, q)))
        .partition(|o| o.0);
    let desk = Desk {
        site: &site,
        body,
        ceiling: climber.is_some_and(|c| c.climbing.ceiling),
        rate,
        start: Pose {
            at: p.pos,
            hold: climber.and_then(|c| c.hold),
        },
        foes: foes.into_iter().map(|o| o.1).collect(),
        friends: friends.into_iter().map(|o| o.1).collect(),
        walk: Walk {
            tiles,
            field: site.field,
            tokens,
            body: Walker {
                radius: body.pass_radius(),
                steps: body.steps(),
                support: body.climber(),
                over: body.swarm.is_some(),
            },
        },
    };
    let found = desk.find(goal)?;
    let order = |route: &[Way]| Order::Climb {
        route: route.to_vec(),
        speed,
    };
    let fits = match found.on_floor() {
        Some(points) => points.len() <= ROUTE_MAX,
        None => {
            // pendurada, e já onde se quer
            found.route.is_empty()
                || climbs::shape(&found.route)
                    && climbs::serves(board, map, piece, &order(&found.route))
        }
    };
    fits.then_some(found)
}

/// A peça e o que há em volta dela.
struct Desk<'a> {
    site: &'a Site<'a>,
    body: Body,
    ceiling: bool,
    rate: Rate,
    start: Pose,
    /// Quem a barra, e quem só não a deixa parar por cima.
    foes: Vec<Solid>,
    friends: Vec<Solid>,
    walk: Walk<'a>,
}

/// O destino, no apoio dele.
#[derive(Clone, Copy)]
struct Target {
    pose: Pose,
    /// Na parede, `(s, z)` na conta da parede inteira.
    on_wall: Option<(i32, i32)>,
}

impl Desk<'_> {
    /// O gasto de um milésimo de cm no chão, e na parede ou no teto.
    fn weights(&self) -> (u64, u64) {
        let of = |cm: i32| u64::from(cm.max(1).unsigned_abs());
        (of(self.rate.climb), of(self.rate.floor))
    }

    /// O mesmo lugar, sem olhar para onde a peça se vira. Na quina, duas paredes têm o mesmo ponto do chão.
    fn same(&self, a: Pose, b: Pose) -> bool {
        let on = |wall: usize, face: Face| {
            let (run, part) = self.site.runs.get(wall)?;
            Some((run.id(), part.shift.face(face)))
        };
        a.at == b.at
            && match (a.hold, b.hold) {
                (None, None) => true,
                (Some(Hold::Ceiling { z }), Some(Hold::Ceiling { z: h })) => z == h,
                (
                    Some(Hold::Wall { wall, face, z, .. }),
                    Some(Hold::Wall {
                        wall: w,
                        face: f,
                        z: h,
                        ..
                    }),
                ) => z == h && on(wall, face) == on(w, f),
                _ => false,
            }
    }

    /// O gasto de um Tick inteiro.
    fn tick(&self) -> u64 {
        let (floor, climb) = self.weights();
        floor * climb * 1000
    }

    /// O caminho andado pelo motor, a partir de `from`. `None` se algo o barra, também uma peça inimiga fora do chão ou embaixo de quem está.
    /// `ruled` diz se o trecho de número dado veio da busca do chão, que já o conferiu com as peças.
    fn go(&self, from: Pose, route: &[Way], ruled: &dyn Fn(usize) -> bool) -> Option<Vec<Stop>> {
        let stops = priced(
            self.site,
            (&self.body, self.ceiling),
            from,
            route,
            self.rate,
        )?;
        let free = self.foes.is_empty() || stops.iter().all(|s| !self.meets(&self.foes, s.pose));
        (free && !self.treads(&stops, ruled)).then_some(stops)
    }

    /// O caminho passa no chão por cima de uma das peças que a régua desvia. Da que já está em cima da peça no começo, ela pode sair.
    /// O trecho da régua vale como ela o deu, mesmo rente à peça.
    fn treads(&self, stops: &[Stop], ruled: &dyn Fn(usize) -> bool) -> bool {
        let radius = self.body.radius;
        let ends = stops.first().zip(stops.last());
        let Some((first, last)) = ends.filter(|_| self.body.swarm.is_none()) else {
            return false;
        };
        let mut tokens = self.walk.tokens.iter();
        tokens.any(|t| {
            let near = |p: Pose, cm: i32| p.hold.is_none() && meets(radius + cm, t, (p.at, p.at));
            // no meio do caminho, a mesma folga da busca do chão: o Tick para a peça em lugares arredondados ao cm
            let close = near(first.pose, SLACK) || near(last.pose, SLACK);
            let radius = radius + if close { 0 } else { SLACK };
            !near(first.pose, 0)
                && stops.windows(2).any(|w| {
                    let (a, b) = (w[0].pose, w[1].pose);
                    // na troca de apoio a peça já pisa embaixo dela
                    let from = if a.hold.is_none() { a.at } else { b.at };
                    let own = || !ruled(size(w[1].group.cast_signed()));
                    b.hold.is_none() && meets(radius, t, (from, b.at)) && own()
                })
        })
    }

    /// A peça, no chão em `at`, ficaria em cima de uma das que a régua desvia.
    fn trodden(&self, at: Point) -> bool {
        let radius = self.body.radius;
        let mut tokens = self.walk.tokens.iter();
        self.body.swarm.is_none() && tokens.any(|t| meets(radius, t, (at, at)))
    }

    /// Alguém de `list` está no lugar, e um dos dois fora do chão. No chão, quem desvia é a busca do chão.
    fn meets(&self, list: &[Solid], pose: Pose) -> bool {
        let mut near = list.iter().filter(|o| {
            let most = Solid::reach(&self.body, pose.hold) + o.reach;
            let far = |a: i32, b: i32| (i64::from(a) - i64::from(b)).abs() > most;
            (pose.hold.is_some() || o.pose.hold.is_some())
                && !far(pose.at.x(), o.pose.at.x())
                && !far(pose.at.y(), o.pose.at.y())
        });
        near.next().is_some_and(|first| {
            let me = Solid::new(self.site, &self.body, pose);
            me.meets(first) || near.any(|o| me.meets(o))
        })
    }

    fn target(&self, goal: Goal, probe: &Probe<'_>) -> Option<Target> {
        let (pose, on_wall) = match goal {
            Goal::Floor(at) => (Pose { at, hold: None }, None),
            Goal::Ceiling(at) => {
                let z = self.site.room.ceiling_at(at)?;
                let hold = Some(Hold::Ceiling { z });
                (Pose { at, hold }, None)
            }
            Goal::Wall {
                wall,
                face,
                along,
                z,
            } => {
                let (run, part) = self.site.runs.get(wall)?;
                let (face, along) = (part.shift.face(face), part.shift.at(along));
                let lean = probe.lean(&run, face, along)?;
                let z = z.clamp(lean.low, lean.high);
                (probe.pose(&lean, face, (along, z))?, Some((along, z)))
            }
        };
        let free = match pose.hold {
            None => self.walk.passes(&[pose.at, pose.at]).is_ok(),
            Some(_) => self.rate.climb > 0 && probe.stands(pose),
        };
        let me = Solid::new(self.site, &self.body, pose);
        let taken = self.foes.iter().chain(&self.friends).any(|o| me.meets(o));
        (free && !taken).then_some(Target { pose, on_wall })
    }

    fn find(&self, goal: Goal) -> Option<Found> {
        let who = (&self.body, self.ceiling);
        let probe = Probe::new(self.site, who, self.start, self.rate);
        let to = self.target(goal, &probe)?;
        let (tick, floor) = (self.tick(), self.weights().0);
        let done = |(route, spent): (Vec<Way>, u64)| Found {
            route,
            spent,
            tick,
            grounded: self.start.hold.is_none(),
        };
        if self.same(self.start, to.pose) {
            return Some(done((Vec::new(), 0)));
        }
        let at = self.start.at;
        let stuck = self.start.hold.is_none() && self.walk.passes(&[at, at]).is_err();
        let level = self.start.hold.is_none() && to.pose.hold.is_none() && self.rate.floor > 0;
        // a ordem de hoje. Quem está pendurado no caminho a barra, e então se procura outra; se não há, vale ela
        let mut today = None;
        let by_floor = level
            .then(|| self.by_floor(self.start.at, to.pose.at))
            .flatten()
            .and_then(|points| {
                let straight = points.len() == 2 && {
                    let (a, b) = (points[0], points[1]);
                    let plain = length_millis(b.x() - a.x(), b.y() - a.y());
                    self.walk.check(&points).is_ok_and(|c| c.0 <= plain)
                };
                let route = vec![Way::Floor(points.get(1..)?.to_vec())];
                let spent = self.walk.check(&points).ok()?.0.saturating_mul(floor);
                today = Some((route.clone(), spent));
                let spent = self.go(self.start, &route, &|_| true)?.last()?.spent;
                Some(((route, spent), straight))
            });
        // de dentro de um muro só se sai pelo chão
        if self.rate.climb < 1 || stuck || matches!(by_floor, Some((_, true))) {
            return by_floor.map(|f| f.0).or(today).map(done);
        }
        // só se escala para chegar num Tick antes; a grade conta um pouco a mais que a reta
        let mut best = by_floor.map(|f| f.0);
        let most = best.as_ref().map(|f| (f.1.div_ceil(tick) - 1) * tick);
        if most == Some(0) {
            return best.map(done);
        }
        let limit = most.map(|m| m.saturating_add(m / 16));
        let mut grid = Grid::new(self, &probe, to);
        let mut marks = Marks::new(&grid);
        let mut found: Option<(Vec<Way>, u64)> = None;
        // com a base menor no chão; se o motor recusa, com ela inteira; e se não há caminho, com a folga do canto da célula
        let (mut shut, mut more) = (false, 3);
        'bases: for (loose, tries) in [(LOOSE, 4), (0, RETRIES), (CORNER, 4)] {
            if loose == CORNER && (found.is_some() || most.is_some()) {
                break;
            }
            // sem caminho com a base menor, com ela inteira também não há
            if shut && loose == 0 {
                continue;
            }
            grid.thin = thinner(self.body, loose);
            marks.state[..grid.cells].fill(NEW);
            for _ in 0..tries {
                let Some((nodes, cost)) = grid.search(&mut marks, limit) else {
                    shut = true;
                    break;
                };
                if let Some(new) = grid.drawn(&marks, &nodes) {
                    let spent = new.1;
                    if found.as_ref().is_none_or(|f| spent < f.1) {
                        found = Some(new);
                    }
                    // bem mais longo que na grade, o chão deu a volta num vão em que só a base menor passa: tenta mais um pouco
                    more -= 1;
                    if more < 1 || spent <= cost.saturating_add(cost / 16).saturating_add(tick) {
                        break 'bases;
                    }
                }
                // a passagem que o motor não aceita sai da busca
                let mut bad = grid.refused(&nodes);
                // com a base menor, a do chão a busca dele ainda pode contornar
                let floor = |&(a, b): &(usize, usize)| loose > 0 && a.max(b) < grid.cells;
                if !bad.iter().all(floor) {
                    bad.retain(|e| !floor(e));
                }
                if bad.is_empty() {
                    break;
                }
                marks.barred.extend(bad);
            }
        }
        if let Some(found) = found
            && most.is_none_or(|most| found.1 <= most)
        {
            best = Some(found);
        }
        best.or(today).map(done)
    }

    /// Os pontos do chão de `from` a `to`, com as duas pontas. O enxame passa por cima do muro baixo ou dá a volta, o que custar menos.
    fn by_floor(&self, from: Point, to: Point) -> Option<Vec<Point>> {
        if from == to {
            return Some(vec![from]);
        }
        let one = |over: bool| {
            let body = Walker {
                over,
                ..self.walk.body
            };
            let walk = Walk { body, ..self.walk };
            let line = walk.find(from, to, SLACK);
            let line = line.unwrap_or_else(|| vec![from, to]);
            let cost = walk.check(&line).ok()?.0;
            Some((cost, line))
        };
        let (first, flat) = (
            one(self.walk.body.over),
            self.walk.body.over.then(|| one(false)),
        );
        let found = first.into_iter().chain(flat.flatten());
        found.min_by_key(|f| f.0).map(|f| f.1)
    }
}

/// Um apoio da grade: o chão, o teto, ou uma face de parede, pelo número dela em [`Grid::sides`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum On {
    Floor,
    Ceiling,
    Side(usize),
}

/// Uma face de uma parede na grade.
struct Side {
    run: Rc<Run>,
    face: Face,
    long: i32,
    /// A primeira coluna dela em [`Grid::columns`], e quantas são.
    first: usize,
    count: usize,
    /// Em quantas partes se divide a altura, e o primeiro nó.
    levels: usize,
    node: usize,
}

/// Uma passagem entre duas paredes que se encontram: as faces e os lugares nelas.
#[derive(Debug, Clone, Copy)]
struct Turn {
    from: (usize, i32),
    to: (usize, i32),
    millis: u64,
    /// As alturas que as duas faces têm ali.
    low: i32,
    high: i32,
}

/// Uma troca de apoio do caminho.
#[derive(Debug, Clone, Copy)]
enum Joint {
    /// Entre a parede e o chão, ou o teto com `up`.
    Foot { side: usize, along: i32, up: bool },
    /// Por cima do muro, da face `from` para a `to`.
    Over { from: usize, to: usize, along: i32 },
    /// De uma parede à outra, na altura `z`.
    Turn { turn: Turn, z: i32 },
}

/// Um trecho do caminho, e os pontos dele entre as duas pontas.
#[derive(Debug, Clone)]
struct Leg {
    on: On,
    inner: Vec<(i32, i32)>,
    /// O desenho saiu da busca do chão.
    ruled: bool,
}

/// Aonde se vai de um nó, com o gasto, e se é preciso perguntar ao motor se dá para ir.
type Step = (usize, u64, bool);

/// O que já se sabe de um nó: nada, que serve, ou que não.
const NEW: u8 = 0;
const FREE: u8 = 1;
const SHUT: u8 = 2;

/// As duas pontas de um trecho de chão, e a linha da busca do chão.
type Line = ([(i32, i32); 2], Option<Vec<Point>>);

struct Grid<'a> {
    desk: &'a Desk<'a>,
    probe: &'a Probe<'a>,
    to: Target,
    /// A base com que se olha o chão.
    thin: Body,
    cols: i32,
    rows: i32,
    cells: usize,
    sides: Vec<Side>,
    columns: Vec<Option<Lean>>,
    /// Em que célula cai cada coluna, pela célula.
    feet: Vec<(usize, usize)>,
    turns: Vec<Turn>,
    nodes: usize,
    /// Os trechos de chão já pedidos: o esticar pede os mesmos muitas vezes.
    lines: RefCell<Vec<Line>>,
}

/// O que a procura guarda de cada nó.
struct Marks {
    state: Vec<u8>,
    cost: Vec<u64>,
    from: Vec<usize>,
    /// Do chão: a altura, e se o passo custa o dobro.
    floor: Vec<Option<(i32, bool)>>,
    /// As passagens de um nó a outro que o motor recusou.
    barred: BTreeSet<(usize, usize)>,
    /// E as que ele já aceitou, para não perguntar de novo.
    passed: BTreeSet<(usize, usize)>,
}

impl Marks {
    fn new(grid: &Grid<'_>) -> Self {
        let n = grid.nodes + 1;
        Self {
            state: vec![NEW; n],
            cost: vec![u64::MAX; n],
            from: vec![usize::MAX; n],
            floor: vec![None; grid.cells],
            barred: BTreeSet::new(),
            passed: BTreeSet::new(),
        }
    }
}

/// A base `cut` cm menor.
fn thinner(body: Body, cut: i32) -> Body {
    let less = |r: i32| (r - cut).max(1);
    Body {
        radius: less(body.radius),
        swarm: body.swarm.map(less),
        ..body
    }
}

fn size(n: i32) -> usize {
    usize::try_from(n).unwrap_or(0)
}

fn int(n: usize) -> i32 {
    i32::try_from(n).unwrap_or(i32::MAX)
}

fn apart(p: (i32, i32), q: (i32, i32)) -> u64 {
    length_millis(q.0 - p.0, q.1 - p.1)
}

fn pair(p: Point) -> (i32, i32) {
    (p.x(), p.y())
}

impl<'a> Grid<'a> {
    fn new(desk: &'a Desk<'a>, probe: &'a Probe<'a>, to: Target) -> Self {
        let map = desk.site.map;
        let (cols, rows) = (map.width() / CELL + 1, map.height() / CELL + 1);
        let cells = size(cols) * size(rows);
        let mut grid = Self {
            desk,
            probe,
            to,
            thin: desk.body,
            cols,
            rows,
            cells,
            sides: Vec::new(),
            columns: Vec::new(),
            feet: Vec::new(),
            turns: Vec::new(),
            nodes: 2 * cells,
            lines: RefCell::new(Vec::new()),
        };
        for wall in 0..map.walls().len() {
            let Some((run, _)) = desk.site.runs.get(wall).filter(|r| r.0.id() == wall) else {
                continue;
            };
            for face in [Face::Left, Face::Right] {
                grid.add(&run, face);
            }
        }
        for (k, lean) in grid.columns.iter().enumerate() {
            if let Some(cell) = lean.as_ref().and_then(|l| grid.cell_of(l.at)) {
                grid.feet.push((cell, k));
            }
        }
        grid.feet.sort_unstable();
        grid.turns = grid.corners();
        grid
    }

    fn add(&mut self, run: &Rc<Run>, face: Face) {
        let long = run.long();
        let count = size((long + CELL - 1) / CELL) + 1;
        let first = self.columns.len();
        let lean = |i: usize| self.probe.lean(run, face, (int(i) * CELL).min(long));
        let leans: Vec<Option<Lean>> = (0..count).map(lean).collect();
        let tall = leans.iter().flatten().map(|l| l.high - l.low).max();
        let levels = size(tall.unwrap_or(0) / CELL).max(1);
        self.columns.extend(leans);
        self.sides.push(Side {
            run: Rc::clone(run),
            face,
            long,
            first,
            count,
            levels,
            node: self.nodes,
        });
        self.nodes += count * (levels + 1);
    }

    fn cell_of(&self, p: Point) -> Option<usize> {
        let (i, j) = (p.x() / CELL, p.y() / CELL);
        self.cell(i, j)
    }

    fn cell(&self, i: i32, j: i32) -> Option<usize> {
        let inside = (0..self.cols).contains(&i) && (0..self.rows).contains(&j);
        inside.then(|| size(j) * size(self.cols) + size(i))
    }

    fn middle(&self, cell: usize) -> (i32, i32) {
        let (i, j) = (int(cell % size(self.cols)), int(cell / size(self.cols)));
        (i * CELL + CELL / 2, j * CELL + CELL / 2)
    }

    /// As nove células em volta do ponto, e a distância ao centro de cada uma.
    fn around(&self, p: Point) -> impl Iterator<Item = (usize, u64)> + '_ {
        let (i, j) = (p.x() / CELL, p.y() / CELL);
        let all = (-1..=1).flat_map(move |y| (-1..=1).map(move |x| (i + x, j + y)));
        all.filter_map(move |(i, j)| {
            let cell = self.cell(i, j)?;
            Some((cell, apart(pair(p), self.middle(cell))))
        })
    }

    /// A parede, a coluna e o nível do nó.
    fn on_side(&self, node: usize) -> Option<(usize, usize, usize)> {
        let side = self
            .sides
            .partition_point(|s| s.node <= node)
            .checked_sub(1)?;
        let s = self.sides.get(side)?;
        let k = node - s.node;
        Some((side, k / (s.levels + 1), k % (s.levels + 1)))
    }

    fn lean(&self, side: usize, column: usize) -> Option<&Lean> {
        let s = self.sides.get(side)?;
        self.columns.get(s.first + column)?.as_ref()
    }

    /// O lugar `(s, z)` de um nó de parede.
    fn place(&self, (side, column, level): (usize, usize, usize)) -> Option<(i32, i32)> {
        let (s, lean) = (self.sides.get(side)?, self.lean(side, column)?);
        let tall = i64::from(lean.high - lean.low) * i64::try_from(level).ok()?;
        let z = lean.low + i32::try_from(tall / i64::try_from(s.levels).ok()?).ok()?;
        Some(((int(column) * CELL).min(s.long), z))
    }

    /// Os nós da parede em volta de `(s, z)`, e a distância a cada um.
    fn about(&self, side: usize, (along, z): (i32, i32)) -> Vec<(usize, u64)> {
        let mut out = Vec::new();
        let Some(s) = self.sides.get(side) else {
            return out;
        };
        let c = along / CELL;
        for column in (c - 1).max(0)..=c + 2 {
            let column = size(column);
            let Some(lean) = self.lean(side, column).filter(|_| column < s.count) else {
                continue;
            };
            let tall = (lean.high - lean.low).max(1);
            let level = (z - lean.low).clamp(0, tall) * int(s.levels) / tall;
            for level in (level - 1).max(0)..=(level + 1).min(int(s.levels)) {
                let level = size(level);
                if let Some(at) = self.place((side, column, level)) {
                    let node = s.node + column * (s.levels + 1) + level;
                    out.push((node, apart((along, z), at)));
                }
            }
        }
        out
    }

    /// Onde uma parede encontra a outra, e a peça passa de uma a outra.
    fn corners(&self) -> Vec<Turn> {
        // na quina para dentro, as bases caem perto uma da outra; na de fora, as duas paredes acabam na mesma ponta
        let mut pairs: BTreeMap<(usize, usize), Vec<(i32, i32)>> = BTreeMap::new();
        let side_of = |column: usize| {
            let k = self.sides.partition_point(|s| s.first <= column);
            k.saturating_sub(1)
        };
        for &(cell, a) in &self.feet {
            let (i, j) = (int(cell % size(self.cols)), int(cell / size(self.cols)));
            for (x, y) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (i + x, j + y))) {
                let Some(there) = self.cell(x, y) else {
                    continue;
                };
                for &(_, b) in self.feet_in(there) {
                    let (p, q) = (side_of(a), side_of(b));
                    if p >= q || self.sides[p].run == self.sides[q].run {
                        continue;
                    }
                    let along = |k: usize, c: usize| {
                        (int(c - self.sides[k].first) * CELL).min(self.sides[k].long)
                    };
                    let list = pairs.entry((p, q)).or_default();
                    // duas paredes retas só se encontram num lugar: basta um de cada par de colunas para chegar a ele
                    if list.is_empty() {
                        list.push((along(p, a), along(q, b)));
                    }
                }
            }
        }
        for p in 0..self.sides.len() {
            for q in p + 1..self.sides.len() {
                let (a, b) = (&self.sides[p], &self.sides[q]);
                if a.run == b.run {
                    continue;
                }
                let ends = |s: &Side| [(s.run.axis.a(), 0), (s.run.axis.b(), s.long)];
                for (u, s) in ends(a) {
                    for (v, t) in ends(b) {
                        if u == v {
                            pairs.entry((p, q)).or_default().push((s, t));
                        }
                    }
                }
            }
        }
        let mut out = Vec::new();
        for ((p, q), starts) in pairs {
            for (s, t) in starts {
                let inner = self.closest((p, q), (s, t));
                for (s, t) in [inner, (s, t)] {
                    out.extend(self.turn((p, s), (q, t)));
                    out.extend(self.turn((q, t), (p, s)));
                }
            }
        }
        out.sort_unstable_by_key(|t| (t.from, t.to));
        out.dedup_by_key(|t| (t.from, t.to));
        out
    }

    fn feet_in(&self, cell: usize) -> &[(usize, usize)] {
        let from = self.feet.partition_point(|f| f.0 < cell);
        let to = self.feet.partition_point(|f| f.0 <= cell);
        self.feet.get(from..to).unwrap_or_default()
    }

    /// Os lugares das duas paredes em que as bases caem mais perto uma da outra, a partir de `(s, t)`.
    fn closest(&self, (p, q): (usize, usize), (s, t): (i32, i32)) -> (i32, i32) {
        let (a, b) = (&self.sides[p], &self.sides[q]);
        let (mut s, mut t) = (s, t);
        let gap = |s: i32, t: i32| {
            let (u, v) = (
                self.probe.lean(&a.run, a.face, s),
                self.probe.lean(&b.run, b.face, t),
            );
            Some(apart(pair(u?.at), pair(v?.at)))
        };
        let mut least = gap(s, t).unwrap_or(u64::MAX);
        for step in [32, 16, 8, 4, 2, 1, 1] {
            loop {
                let near = [-step, 0, step];
                let tries = near.iter().flat_map(|x| near.iter().map(move |y| (x, y)));
                let found = tries
                    .map(|(x, y)| (s + x, t + y))
                    .filter(|&(s, t)| (0..=a.long).contains(&s) && (0..=b.long).contains(&t))
                    .filter_map(|(s, t)| Some((gap(s, t)?, s, t)))
                    .min();
                match found {
                    Some((g, u, v)) if g < least => (least, s, t) = (g, u, v),
                    _ => break,
                }
            }
        }
        (s, t)
    }

    /// A passagem de um lugar a outro, se o motor a aceita na metade da altura que as duas têm.
    fn turn(&self, from: (usize, i32), to: (usize, i32)) -> Option<Turn> {
        let (a, b) = (self.sides.get(from.0)?, self.sides.get(to.0)?);
        let (u, v) = (
            self.probe.lean(&a.run, a.face, from.1)?,
            self.probe.lean(&b.run, b.face, to.1)?,
        );
        let (low, high) = (u.low.max(v.low), u.high.min(v.high));
        if low > high {
            return None;
        }
        let z = low + (high - low) / 2;
        let pose = self.probe.pose(&u, a.face, (from.1, z))?;
        let way = Way::Wall {
            wall: v.part.wall,
            face: v.part.shift.face(b.face),
            points: vec![(v.part.shift.back(to.1), z)],
        };
        let desk = self.desk;
        let who = (&desk.body, desk.ceiling);
        let stops = priced(desk.site, who, pose, &[way], desk.rate)?;
        let millis = stops.last()?.spent / desk.weights().1;
        Some(Turn {
            from,
            to,
            millis,
            low,
            high,
        })
    }

    /// O lugar do nó, e se a peça pode estar nele.
    fn pose(&self, node: usize) -> Option<Pose> {
        if node < 2 * self.cells {
            let (x, y) = self.middle(node % self.cells);
            let at = Point::new(x, y).ok()?;
            let hold = if node < self.cells {
                None
            } else {
                let z = self.desk.site.room.ceiling_at(at)?;
                Some(Hold::Ceiling { z })
            };
            return Some(Pose { at, hold });
        }
        let (side, column, level) = self.on_side(node)?;
        let at = self.place((side, column, level))?;
        let lean = self.lean(side, column)?;
        self.probe.pose(lean, self.sides.get(side)?.face, at)
    }

    /// `thin` é a sonda com a base de [`Self::thin`].
    fn is_free(&self, thin: &Probe<'_>, node: usize) -> bool {
        let Some(pose) = self.pose(node) else {
            return false;
        };
        if pose.hold.is_none() {
            let (r, at) = (self.thin.pass_radius(), pose.at);
            let Ok(me) = Shape::circle(at, r) else {
                return false;
            };
            let map = self.desk.site.map;
            let tokens = self.desk.walk.tokens;
            return self.desk.rate.floor > 0
                && at.x() < map.width()
                && at.y() < map.height()
                && thin.is_open(at)
                && !tokens.iter().any(|t| me.overlaps(*t))
                && !self.desk.meets(&self.desk.foes, pose);
        }
        self.probe.stands(pose) && !self.desk.meets(&self.desk.foes, pose)
    }

    /// O lugar na parede da peça que está nela, com a face.
    fn held(&self, pose: Pose) -> Option<(usize, (i32, i32))> {
        let Some(Hold::Wall {
            wall,
            face,
            along,
            z,
            ..
        }) = pose.hold
        else {
            return None;
        };
        let (run, part) = self.desk.site.runs.get(wall)?;
        let face = part.shift.face(face);
        let side = self
            .sides
            .iter()
            .position(|s| s.face == face && s.run == run)?;
        Some((side, (part.shift.at(along), z)))
    }

    /// Os nós em volta de um lugar, com o gasto até cada um.
    fn ends(&self, pose: Pose) -> Vec<(usize, u64)> {
        let (floor, climb) = self.desk.weights();
        if let Some((side, at)) = self.held(pose) {
            let near = self.about(side, at).into_iter();
            return near.map(|(n, d)| (n, d * climb)).collect();
        }
        let up = pose.hold.is_some();
        let (add, weight) = if up { (self.cells, climb) } else { (0, floor) };
        let near = self.around(pose.at);
        near.map(|(n, d)| (n + add, d * weight)).collect()
    }

    /// Os nós do caminho de menor tempo até `to`, com até `limit` de gasto.
    fn search(&self, m: &mut Marks, limit: Option<u64>) -> Option<(Vec<usize>, u64)> {
        let (desk, to) = (self.desk, self.to);
        // onde a base inteira não cabe no chão, só o trecho pronto diz se ela passa
        let fits = |node: usize| {
            node >= self.cells || self.pose(node).is_some_and(|p| self.probe.is_open(p.at))
        };
        let thin = Probe::new(desk.site, (&self.thin, desk.ceiling), desk.start, desk.rate);
        let (floor, climb) = desk.weights();
        let least = floor.min(climb);
        let goal = self.nodes;
        m.cost.fill(u64::MAX);
        m.from.fill(usize::MAX);
        m.state[goal] = FREE;
        let last = self.ends(to.pose);
        let left = |at: Point| apart(pair(at), pair(to.pose.at)) * least;
        let mut heap = BinaryHeap::new();
        let mut next: Vec<Step> = Vec::new();
        next.extend(self.ends(desk.start).into_iter().map(|e| (e.0, e.1, true)));
        let (mut here, mut spent) = (usize::MAX, 0);
        let limit = limit.unwrap_or(u64::MAX);
        loop {
            for (node, more, ask) in next.drain(..) {
                let cost = u64::saturating_add(spent, more);
                if cost >= m.cost[node]
                    || cost > limit
                    || m.barred.contains(&(here, node))
                    || !self.known(&thin, m, node)
                {
                    continue;
                }
                let edge = (here, node);
                // quem vai, volta; menos no degrau
                let pair = (here.min(node), here.max(node));
                let level = pair.1 < self.cells;
                if ask
                    && !m.passed.contains(if level { &edge } else { &pair })
                    && (level || fits(here) && fits(node))
                {
                    if !self.seems(here, node) {
                        m.barred.insert(edge);
                        continue;
                    }
                    m.passed.insert(if level { edge } else { pair });
                }
                m.cost[node] = cost;
                m.from[node] = here;
                let ahead = if node == goal {
                    0
                } else {
                    self.pose(node).map_or(0, |p| left(p.at))
                };
                heap.push(Reverse((cost.saturating_add(ahead), cost, node)));
            }
            let Reverse((_, cost, node)) = heap.pop()?;
            if node == goal {
                break;
            }
            if cost > m.cost[node] {
                continue;
            }
            (here, spent) = (node, cost);
            self.next(&thin, m, node, &mut next);
            next.extend(
                last.iter()
                    .filter(|e| e.0 == node)
                    .map(|e| (goal, e.1, true)),
            );
        }
        let mut out = Vec::new();
        let mut node = m.from[goal];
        while node != usize::MAX {
            out.push(node);
            node = m.from[node];
        }
        out.reverse();
        Some((out, m.cost[goal]))
    }

    fn known(&self, thin: &Probe<'_>, m: &mut Marks, node: usize) -> bool {
        if m.state[node] == NEW {
            let free = self.is_free(thin, node);
            m.state[node] = if free { FREE } else { SHUT };
        }
        m.state[node] == FREE
    }

    /// Aonde se vai de `node`, com o gasto.
    fn next(&self, thin: &Probe<'_>, m: &mut Marks, node: usize, out: &mut Vec<Step>) {
        if node < 2 * self.cells {
            self.on_plane(thin, m, node, out);
        } else if let Some(at) = self.on_side(node) {
            self.on_face(thin, m, at, out);
        }
    }

    fn on_plane(&self, thin: &Probe<'_>, m: &mut Marks, node: usize, out: &mut Vec<Step>) {
        let (floor, climb) = self.desk.weights();
        let (up, cell) = (node >= self.cells, node % self.cells);
        let add = if up { self.cells } else { 0 };
        let (i, j) = (int(cell % size(self.cols)), int(cell / size(self.cols)));
        let steps = self.desk.body.steps();
        for (di, dj) in STEPS {
            let Some(to) = self.cell(i + di, j + dj) else {
                continue;
            };
            let between = between((di, dj));
            let through = |&(x, y): &(i32, i32)| self.cell(i + x, j + y).map(|c| c + add);
            if !self.known(thin, m, to + add)
                || !between
                    .iter()
                    .all(|b| through(b).is_some_and(|c| self.known(thin, m, c)))
            {
                continue;
            }
            let (Some(a), Some(b)) = (self.pose(node), self.pose(to + add)) else {
                continue;
            };
            let millis = length_millis(di * CELL, dj * CELL);
            if let (Some(Hold::Ceiling { z }), Some(Hold::Ceiling { z: h })) = (a.hold, b.hold) {
                if (z - h).abs() <= steps.up {
                    out.push((to + add, millis * climb, false));
                }
                continue;
            }
            let (z, _) = self.floor(m, cell, a.at);
            let (h, hard) = self.floor(m, to, b.at);
            let rise = u64::from((h - z).max(0).unsigned_abs());
            let rise = rise * 1000 * self.desk.walk.body.support.climb_halves() / 2;
            let millis = millis * if hard { 2 } else { 1 } + rise;
            out.push((to, millis * floor, z != h));
        }
        // as paredes que a base encosta daqui
        let weight = if up { climb } else { floor };
        for (x, y) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (i + x, j + y))) {
            let Some(there) = self.cell(x, y) else {
                continue;
            };
            for &(_, column) in self.feet_in(there) {
                let side = self.sides.partition_point(|s| s.first <= column) - 1;
                let s = &self.sides[side];
                let lean = self.columns[column].filter(|l| self.touches(l, up));
                let Some(lean) = lean.filter(|l| self.is_level(m, l, cell, up)) else {
                    continue;
                };
                let level = if up { s.levels } else { 0 };
                let node = s.node + (column - s.first) * (s.levels + 1) + level;
                let hard = if !up && self.is_hard(m, cell) { 2 } else { 1 };
                let millis = apart(self.middle(cell), pair(lean.at)) * hard;
                out.push((node, millis * weight, true));
            }
        }
    }

    /// Se dali se passa ao chão, ou ao teto com `up`.
    fn touches(&self, lean: &Lean, up: bool) -> bool {
        let site = self.desk.site;
        if up {
            return self.desk.ceiling && site.room.ceiling_at(lean.at) == Some(lean.high);
        }
        let foot = site.field.ground.map_or(0, |g| g.surface_ceil(lean.at));
        self.desk.rate.floor > 0
            && lean.low - foot <= self.desk.body.steps().up
            && !self.desk.trodden(lean.at)
    }

    /// O chão da célula, ou o teto dela com `up`, está na altura em que a parede acaba.
    fn is_level(&self, m: &mut Marks, lean: &Lean, cell: usize, up: bool) -> bool {
        let (x, y) = self.middle(cell);
        let Ok(at) = Point::new(x, y) else {
            return false;
        };
        let most = self.desk.body.steps().up;
        if up {
            let z = self.desk.site.room.ceiling_at(at);
            return z.is_some_and(|z| (z - lean.high).abs() <= most);
        }
        (lean.low - self.floor(m, cell, at).0).abs() <= most
    }

    fn is_hard(&self, m: &mut Marks, cell: usize) -> bool {
        let (x, y) = self.middle(cell);
        Point::new(x, y).is_ok_and(|at| self.floor(m, cell, at).1)
    }

    fn floor(&self, m: &mut Marks, cell: usize, at: Point) -> (i32, bool) {
        let field = self.desk.site.field;
        *m.floor[cell].get_or_insert_with(|| {
            let z = field.ground.map_or(0, |g| g.surface_ceil(at));
            (z, field.difficult.iter().any(|d| point_in_polygon(at, d)))
        })
    }

    fn on_face(
        &self,
        thin: &Probe<'_>,
        m: &mut Marks,
        (side, column, level): (usize, usize, usize),
        out: &mut Vec<Step>,
    ) {
        let (floor, climb) = self.desk.weights();
        let s = &self.sides[side];
        let (Some(here), Some(lean)) = (
            self.place((side, column, level)),
            self.lean(side, column).copied(),
        ) else {
            return;
        };
        let (c, l) = (int(column), int(level));
        let node = |c: i32, l: i32| {
            let inside = (0..int(s.count)).contains(&c) && (0..=int(s.levels)).contains(&l);
            inside.then(|| s.node + size(c) * (s.levels + 1) + size(l))
        };
        for (dc, dl) in STEPS {
            let Some(to) = node(c + dc, l + dl) else {
                continue;
            };
            let mut free = self.known(thin, m, to);
            for &(x, y) in between((dc, dl)) {
                free = free && node(c + x, l + y).is_some_and(|n| self.known(thin, m, n));
            }
            if !free {
                continue;
            }
            let there = self.place((side, size(c + dc), size(l + dl)));
            // onde a altura da parede muda, quem diz se ela deixa passar é o motor
            let even = self.lean(side, size(c + dc)).is_some_and(|o| {
                let both = lean.low.max(o.low)..=lean.high.min(o.high);
                both.contains(&here.1) && there.is_some_and(|t| both.contains(&t.1))
            });
            if let Some(there) = there {
                out.push((to, apart(here, there) * climb, !even));
            }
        }
        for (up, edge) in [(false, 0), (true, s.levels)] {
            if level != edge || !self.touches(&lean, up) {
                continue;
            }
            let (add, weight) = if up { (self.cells, climb) } else { (0, floor) };
            for (n, d) in self.around(lean.at) {
                if self.is_level(m, &lean, n, up) {
                    let hard = if !up && self.is_hard(m, n) { 2 } else { 1 };
                    out.push((n + add, d * hard * weight, true));
                }
            }
        }
        if level == s.levels
            && let Some((other, millis)) = self.over(side, here)
        {
            let o = &self.sides[other];
            let to = o.node + column * (o.levels + 1) + o.levels;
            out.push((to, millis * climb, false));
        }
        for t in self.turns_of(side) {
            let off = (t.from.1 - here.0).abs();
            if off > CELL {
                continue;
            }
            let z = here.1.clamp(t.low, t.high);
            if !(lean.low..=lean.high).contains(&z) {
                continue;
            }
            let off = apart((t.from.1, z), here);
            for (n, d) in self.about(t.to.0, (t.to.1, z)) {
                // perto da quina costuma haver outra parede
                out.push((n, (d + off + t.millis) * climb, true));
            }
        }
    }

    fn turns_of(&self, side: usize) -> &[Turn] {
        let from = self.turns.partition_point(|t| t.from.0 < side);
        let to = self.turns.partition_point(|t| t.from.0 <= side);
        self.turns.get(from..to).unwrap_or_default()
    }

    /// A outra face, por cima do muro, se o motor deixa passar do topo `(s, z)` desta, e quanto custa.
    fn over(&self, side: usize, (along, z): (i32, i32)) -> Option<(usize, u64)> {
        // as duas faces de uma parede estão lado a lado
        let other = side ^ 1;
        let (a, b) = (self.sides.get(side)?, self.sides.get(other)?);
        let lean = self.probe.lean(&a.run, a.face, along)?;
        let pose = self.probe.pose(&lean, a.face, (along, z))?;
        let way = Way::Wall {
            wall: lean.part.wall,
            face: lean.part.shift.face(b.face),
            points: vec![(lean.part.shift.back(along), z)],
        };
        let desk = self.desk;
        let who = (&desk.body, desk.ceiling);
        let stops = priced(desk.site, who, pose, &[way], desk.rate)?;
        Some((other, stops.last()?.spent / desk.weights().1))
    }

    fn on(&self, node: usize) -> On {
        if node < self.cells {
            On::Floor
        } else if node < 2 * self.cells {
            On::Ceiling
        } else {
            On::Side(self.on_side(node).map_or(0, |s| s.0))
        }
    }

    /// Os trechos e as trocas que os nós dizem.
    fn split(&self, nodes: &[usize]) -> Option<(Vec<Leg>, Vec<Joint>)> {
        let (mut legs, mut joints): (Vec<Leg>, Vec<Joint>) = (Vec::new(), Vec::new());
        let along = |node: usize| {
            let at = self.on_side(node)?;
            self.place(at)
        };
        let mut last = None;
        // a peça pode sair do apoio dela sem passar por nó nenhum dele
        let first = self.held(self.desk.start).map(|h| On::Side(h.0));
        let first = first.unwrap_or(if self.desk.start.hold.is_some() {
            On::Ceiling
        } else {
            On::Floor
        });
        debug_assert!(nodes.first().is_none_or(|&n| self.on(n) == first));
        for &node in nodes {
            let on = self.on(node);
            let at = match on {
                On::Side(_) => along(node)?,
                _ => self.middle(node % self.cells),
            };
            let before = legs.last().map(|l| l.on);
            if before != Some(on) {
                if let (Some(before), Some(last)) = (before, last) {
                    joints.push(self.joint((before, last), (on, at))?);
                }
                legs.push(Leg {
                    on,
                    inner: Vec::new(),
                    ruled: false,
                });
            }
            legs.last_mut()?.inner.push(at);
            last = Some(at);
        }
        Some((legs, joints))
    }

    fn joint(&self, (a, p): (On, (i32, i32)), (b, q): (On, (i32, i32))) -> Option<Joint> {
        Some(match (a, b) {
            (On::Side(from), On::Side(to)) if from ^ 1 == to => Joint::Over {
                from,
                to,
                along: p.0,
            },
            (On::Side(from), On::Side(to)) => {
                let near = |t: &&Turn| (t.from.1 - p.0).abs() + (t.to.1 - q.0).abs();
                let turns = self.turns_of(from).iter().filter(|t| t.to.0 == to);
                let turn = *turns.min_by_key(near)?;
                Joint::Turn {
                    turn,
                    z: p.1.clamp(turn.low, turn.high),
                }
            }
            (On::Side(side), other) => Joint::Foot {
                side,
                along: p.0,
                up: other == On::Ceiling,
            },
            (other, On::Side(side)) => Joint::Foot {
                side,
                along: q.0,
                up: other == On::Ceiling,
            },
            _ => return None,
        })
    }

    fn lean_at(&self, side: usize, along: i32) -> Option<Lean> {
        let s = self.sides.get(side)?;
        self.probe.lean(&s.run, s.face, along)
    }

    /// O lugar da troca no trecho que acaba nela, e no que começa.
    fn at(&self, joint: Joint, on: (On, On)) -> Option<[(i32, i32); 2]> {
        Some(match joint {
            Joint::Foot { side, along, up } => {
                let lean = self.lean_at(side, along).filter(|l| self.touches(l, up))?;
                let wall = (along, if up { lean.high } else { lean.low });
                let of = |on: On| {
                    if matches!(on, On::Side(_)) {
                        wall
                    } else {
                        pair(lean.at)
                    }
                };
                [of(on.0), of(on.1)]
            }
            Joint::Over { from, along, .. } => {
                let z = self.lean_at(from, along)?.high;
                [(along, z), (along, z)]
            }
            Joint::Turn { turn, z } => {
                if !(turn.low..=turn.high).contains(&z) {
                    return None;
                }
                [(turn.from.1, z), (turn.to.1, z)]
            }
        })
    }

    /// Leva cada troca ao lugar em que o caminho gasta menos, entre o ponto de antes e o de depois dela.
    fn slide(&self, legs: &[Leg], joints: &mut [Joint], ends: [(i32, i32); 2]) {
        let (floor, climb) = self.desk.weights();
        let weight = |on: On| if on == On::Floor { floor } else { climb };
        let moved = |j: Joint, by: i32| match j {
            Joint::Foot { side, along, up } => Joint::Foot {
                side,
                along: along + by,
                up,
            },
            Joint::Over { from, to, along } => Joint::Over {
                from,
                to,
                along: along + by,
            },
            Joint::Turn { turn, z } => Joint::Turn { turn, z: z + by },
        };
        for _ in 0..8 {
            let mut any = false;
            for k in 0..joints.len() {
                let on = (legs[k].on, legs[k + 1].on);
                let before = legs[k].inner.last().copied().or_else(|| {
                    let Some(i) = k.checked_sub(1) else {
                        return Some(ends[0]);
                    };
                    Some(self.at(joints[i], (legs[i].on, legs[k].on))?[1])
                });
                let after = legs[k + 1].inner.first().copied().or_else(|| {
                    let Some(&next) = joints.get(k + 1) else {
                        return Some(ends[1]);
                    };
                    Some(self.at(next, (legs[k + 1].on, legs[k + 2].on))?[0])
                });
                let (Some(before), Some(after)) = (before, after) else {
                    continue;
                };
                let cost = |j: Joint| {
                    let [p, q] = self.at(j, on)?;
                    Some(apart(before, p) * weight(on.0) + apart(q, after) * weight(on.1))
                };
                let mut least = cost(joints[k]).unwrap_or(u64::MAX);
                for step in [64, 32, 16, 8, 4, 2, 1] {
                    for by in [-step, step] {
                        loop {
                            let to = moved(joints[k], by);
                            let Some(c) = cost(to).filter(|&c| c < least) else {
                                break;
                            };
                            if !self.rests(to, on) {
                                break;
                            }
                            (least, joints[k], any) = (c, to, true);
                        }
                    }
                }
            }
            if !any {
                break;
            }
        }
    }

    /// A peça cabe nos dois lados da troca.
    fn rests(&self, joint: Joint, on: (On, On)) -> bool {
        let Some([p, q]) = self.at(joint, on) else {
            return false;
        };
        let stands = |on: On, at: (i32, i32)| {
            self.pose_on(on, at).is_some_and(|pose| {
                let free = match pose.hold {
                    None => self.probe.is_open(pose.at) && !self.desk.trodden(pose.at),
                    Some(_) => self.probe.stands(pose),
                };
                free && !self.desk.meets(&self.desk.foes, pose)
            })
        };
        stands(on.0, p) && stands(on.1, q)
    }

    fn pose_on(&self, on: On, at: (i32, i32)) -> Option<Pose> {
        if let On::Side(side) = on {
            let lean = self.lean_at(side, at.0)?;
            return self.probe.pose(&lean, self.sides[side].face, at);
        }
        let at = Point::new(at.0, at.1).ok()?;
        let hold = match on {
            On::Ceiling => Some(Hold::Ceiling {
                z: self.desk.site.room.ceiling_at(at)?,
            }),
            _ => None,
        };
        Some(Pose { at, hold })
    }

    /// O lugar do nó no apoio dele.
    fn spot(&self, node: usize) -> Option<(i32, i32)> {
        match self.on(node) {
            On::Side(_) => self.place(self.on_side(node)?),
            _ => Some(self.middle(node % self.cells)),
        }
    }

    /// O que a busca pergunta antes de ir de um nó ao vizinho. Entre a parede e o chão ou o teto são muitas perguntas, e basta a base não
    /// invadir outro muro no caminho: o resto quem diz é o motor, na ordem pronta.
    fn seems(&self, a: usize, b: usize) -> bool {
        // no chão, o degrau
        if a.max(b) < self.cells {
            let (steps, ground) = (self.desk.body.steps(), self.desk.site.field.ground);
            let ends = self.pose(a).zip(self.pose(b));
            return ends.is_some_and(|(p, q)| {
                ground.is_none_or(|g| g.check_climb(steps, &[p.at, q.at]).is_ok())
            });
        }
        let plane = |n: usize| n < 2 * self.cells;
        if a == usize::MAX || b == self.nodes || plane(a) == plane(b) {
            return self.goes(a, b);
        }
        let (level, hung) = if plane(a) { (a, b) } else { (b, a) };
        let ends = self.pose(level).zip(self.pose(hung));
        ends.is_some_and(|(pose, from)| self.probe.slides(from.at, pose))
    }

    /// O motor aceita ir de um nó ao vizinho. `usize::MAX` é onde a peça está, e `self.nodes`, o destino.
    fn goes(&self, a: usize, b: usize) -> bool {
        let from = match a {
            usize::MAX => Some(self.desk.start),
            _ => self.pose(a),
        };
        let route = || {
            if a == usize::MAX {
                return Some(vec![self.way(self.on(b), &[self.spot(b)?])?]);
            }
            if b == self.nodes {
                let end = self.to.on_wall.unwrap_or(pair(self.to.pose.at));
                return Some(vec![self.way(self.on(a), &[end])?]);
            }
            let (on, p, q) = ((self.on(a), self.on(b)), self.spot(a)?, self.spot(b)?);
            if on.0 == on.1 {
                return Some(vec![self.way(on.0, &[q])?]);
            }
            let joint = self.joint((on.0, p), (on.1, q))?;
            let [u, v] = self.at(joint, on)?;
            Some(vec![self.way(on.0, &[u])?, self.way(on.1, &[v, q])?])
        };
        let went = from.zip(route());
        went.is_some_and(|(pose, route)| self.desk.go(pose, &route, &|_| false).is_some())
    }

    /// As passagens do caminho que o motor recusa, nó a nó. A do começo ao primeiro nó e a do último ao destino também.
    fn refused(&self, nodes: &[usize]) -> Vec<(usize, usize)> {
        let from = std::iter::once(usize::MAX).chain(nodes.iter().copied());
        let to = nodes.iter().copied().chain([self.nodes]);
        from.zip(to).filter(|&(a, b)| !self.goes(a, b)).collect()
    }

    /// O caminho dos nós, esticado, com as trocas no melhor lugar: o mais rápido que o motor aceita.
    fn drawn(&self, marks: &Marks, nodes: &[usize]) -> Option<(Vec<Way>, u64)> {
        let to = self.to;
        let (mut legs, mut joints) = self.split(nodes)?;
        let first = self.held(self.desk.start);
        let ends = [
            first.map_or(pair(self.desk.start.at), |h| h.1),
            to.on_wall.unwrap_or(pair(to.pose.at)),
        ];
        let went = |route: &[Way], legs: &[Leg]| {
            // cada troca de apoio começa um trecho
            let ruled = |leg: usize| legs.get(leg).is_some_and(|l| l.ruled);
            let stops = self.desk.go(self.desk.start, route, &ruled)?;
            stops
                .last()
                .filter(|s| self.desk.same(s.pose, to.pose))
                .map(|s| s.spent)
        };
        let mut best: Option<(Vec<Way>, u64)> = None;
        for round in 0..3 {
            let Some((route, drawn)) = self.build(Some(marks), &legs, &joints, ends) else {
                break;
            };
            match went(&route, &drawn) {
                Some(s) if best.as_ref().is_none_or(|b| s < b.1) => best = Some((route, s)),
                None if best.is_none() && round < 1 => {}
                _ => break,
            }
            legs = drawn;
            self.slide(&legs, &mut joints, ends);
        }
        let mut best = if let Some(best) = best {
            best
        } else {
            // nem esticado nem com as trocas no lugar delas: como a grade o achou
            (legs, joints) = self.split(nodes)?;
            let (route, drawn) = self.build(None, &legs, &joints, ends)?;
            let spent = went(&route, &drawn)?;
            (route, spent)
        };
        // a grade entra e sai de um apoio por pouco: o que não ganha um Tick com isso fica num trecho só
        let tick = self.desk.tick();
        let most = best.1.div_ceil(tick) * tick;
        let mut k = 0;
        while k + 2 < legs.len() {
            let shorter = [4, 3, 2].into_iter().find_map(|span| {
                legs.get(k + span).filter(|l| l.on == legs[k].on)?;
                let (mut fewer, mut links) = (legs.clone(), joints.clone());
                fewer.drain(k + 1..=k + span);
                links.drain(k..k + span);
                fewer[k].inner.clear();
                let (route, drawn) = self.build(Some(marks), &fewer, &links, ends)?;
                let spent = went(&route, &drawn).filter(|&s| s <= most)?;
                Some(((route, spent), drawn, links))
            });
            if let Some(found) = shorter {
                (best, legs, joints) = found;
                k = k.saturating_sub(4);
            } else {
                k += 1;
            }
        }
        Some(best)
    }

    /// O trecho de chão entre dois pontos, pela busca do chão.
    fn line(&self, ends: [(i32, i32); 2]) -> Option<Vec<Point>> {
        let mut known = self.lines.borrow_mut();
        if let Some(line) = known.iter().find(|l| l.0 == ends) {
            return line.1.clone();
        }
        let point = |p: (i32, i32)| Point::new(p.0, p.1).ok();
        let found = point(ends[0]).zip(point(ends[1]));
        let line = found.and_then(|(a, b)| self.desk.by_floor(a, b));
        known.push((ends, line.clone()));
        line
    }

    /// Os trechos da ordem, com cada um esticado se vier `marks`, e os mesmos trechos só com os pontos que ficaram.
    fn build(
        &self,
        marks: Option<&Marks>,
        legs: &[Leg],
        joints: &[Joint],
        ends: [(i32, i32); 2],
    ) -> Option<(Vec<Way>, Vec<Leg>)> {
        let (mut route, mut drawn) = (Vec::new(), Vec::new());
        for (k, leg) in legs.iter().enumerate() {
            let before = k.checked_sub(1);
            let from = match before {
                None => ends[0],
                Some(i) => self.at(joints[i], (legs[i].on, leg.on))?[1],
            };
            let to = match joints.get(k) {
                None => ends[1],
                Some(&j) => self.at(j, (leg.on, legs[k + 1].on))?[0],
            };
            let on_floor = marks.filter(|_| leg.on == On::Floor);
            let ruler = on_floor.and_then(|_| self.line([from, to]));
            let ruled = ruler.is_some();
            let line = match (ruler, marks) {
                (Some(line), _) => line.into_iter().map(pair).collect(),
                // no chão, a busca dele quer mais folga que esta grade
                (None, Some(marks)) => self.stretched(marks, leg, from, to),
                (None, None) => {
                    let mut line = vec![from];
                    line.extend(leg.inner.iter().copied().chain([to]));
                    line.dedup();
                    line
                }
            };
            let inner = line.get(1..line.len().max(2) - 1).unwrap_or_default();
            drawn.push(Leg {
                on: leg.on,
                inner: inner.to_vec(),
                ruled,
            });
            // o lugar em que a peça já está não se diz
            let mut line = if before.is_none() {
                &line[1..]
            } else {
                &line[..]
            };
            if let (On::Side(_), [a, b, ..], true) = (leg.on, line, before.is_some())
                && a.0 == b.0
            {
                line = &line[1..];
            }
            if !line.is_empty() {
                route.push(self.way(leg.on, line)?);
            }
        }
        Some((route, drawn))
    }

    fn way(&self, on: On, line: &[(i32, i32)]) -> Option<Way> {
        let points = || {
            line.iter()
                .map(|p| Point::new(p.0, p.1).ok())
                .collect::<Option<Vec<_>>>()
        };
        Some(match on {
            On::Floor => Way::Floor(points()?),
            On::Ceiling => Way::Ceiling(points()?),
            On::Side(side) => {
                let lean = self.lean_at(side, line.first()?.0)?;
                let back = |p: &(i32, i32)| (lean.part.shift.back(p.0), p.1);
                Way::Wall {
                    wall: lean.part.wall,
                    face: lean.part.shift.face(self.sides[side].face),
                    points: line.iter().map(back).collect(),
                }
            }
        })
    }

    /// A reta passa pelo meio de algo que a busca já viu fechado: poupa andar por ela com o motor.
    fn is_deep(&self, marks: &Marks, on: On, a: (i32, i32), b: (i32, i32)) -> bool {
        let side = match on {
            On::Side(k) => self.sides.get(k),
            _ => None,
        };
        let shut = |p: (i32, i32)| {
            let (node, row) = if let Some(s) = side {
                let c = size(p.0 / CELL);
                let Some(l) = self.columns.get(s.first + c).copied().flatten() else {
                    return false;
                };
                let tall = (l.high - l.low).max(1);
                let level = size((p.1 - l.low).clamp(0, tall) * int(s.levels) / tall);
                (s.node + c * (s.levels + 1) + level, s.levels + 1)
            } else {
                let Ok(p) = Point::new(p.0, p.1) else {
                    return false;
                };
                let Some(cell) = self.cell_of(p) else {
                    return false;
                };
                (cell + self.cells, size(self.cols))
            };
            let is = |n: Option<usize>| n.is_some_and(|n| marks.state.get(n) == Some(&SHUT));
            is(Some(node))
                && is(node.checked_sub(1))
                && is(Some(node + 1))
                && is(node.checked_sub(row))
                && is(Some(node + row))
        };
        let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()) / CELL + 1;
        let on = |a: i32, b: i32, k: i32| a + (b - a) * k / steps;
        (0..=steps).any(|k| shut((on(a.0, b.0, k), on(a.1, b.1, k))))
    }

    /// O trecho de parede ou de teto em retas: de cada ponto, a mais longe que o motor aceita. Com as duas pontas.
    fn stretched(
        &self,
        marks: &Marks,
        leg: &Leg,
        from: (i32, i32),
        to: (i32, i32),
    ) -> Vec<(i32, i32)> {
        if from == to {
            return vec![from];
        }
        let mut raw = vec![from];
        raw.extend(leg.inner.iter().copied().filter(|&p| p != from && p != to));
        raw.push(to);
        let passes = |a: (i32, i32), b: (i32, i32)| {
            if leg.on != On::Floor && self.is_deep(marks, leg.on, a, b) {
                return false;
            }
            let way = self.way(leg.on, &[b]);
            let pose = self.pose_on(leg.on, a);
            let stops = pose
                .zip(way)
                .and_then(|(p, w)| self.desk.go(p, &[w], &|_| false));
            stops.is_some()
        };
        let mut out = vec![from];
        let mut anchor = 0;
        while anchor + 1 < raw.len() {
            // a última que passa, cortando ao meio: o ponto seguinte da grade fica, passe ou não, e quem diz é a ordem inteira
            let (mut good, mut bad) = (anchor + 1, raw.len());
            let mut k = raw.len() - 1;
            while good + 1 < bad || (k == raw.len() - 1 && good < k) {
                if passes(raw[anchor], raw[k]) {
                    good = k;
                } else {
                    bad = k;
                }
                if good + 1 >= bad {
                    break;
                }
                k = good + (bad - good) / 2;
            }
            out.push(raw[good]);
            anchor = good;
        }
        out
    }
}

/// As células por onde o passo da grade passa.
fn between(step: (i32, i32)) -> &'static [(i32, i32)] {
    match step {
        (1, 1) => &[(1, 0), (0, 1)],
        (1, -1) => &[(1, 0), (0, -1)],
        (-1, 1) => &[(-1, 0), (0, 1)],
        (-1, -1) => &[(-1, 0), (0, -1)],
        (2, 1) => &[(1, 0), (1, 1)],
        (2, -1) => &[(1, 0), (1, -1)],
        (-2, 1) => &[(-1, 0), (-1, 1)],
        (-2, -1) => &[(-1, 0), (-1, -1)],
        (1, 2) => &[(0, 1), (1, 1)],
        (1, -2) => &[(0, -1), (1, -1)],
        (-1, 2) => &[(0, 1), (-1, 1)],
        (-1, -2) => &[(0, -1), (-1, -1)],
        _ => &[],
    }
}
