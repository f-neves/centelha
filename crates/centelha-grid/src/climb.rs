//! O caminho por trechos (ADR 0024, seções 2 a 4): quem anda no chão, na parede e no teto, no mesmo Tick.
//!
//! Aqui só se confere o caminho que se recebe: `walk` anda por ele até onde o passo leva ou até o que barra, de posição em posição
//! inteira. O trecho de chão é o mesmo trajeto de sempre (`floor_walk`). Na parede a posição é `(s, z)`: quanto ao longo do muro, da
//! ponta `de`, e a altura do centro da base.
//!
//! O Tick se gasta em frações, com inteiros: de quem faz `c` no chão e `p` na parede, ele vale `c · p`; cada cm de chão gasta `p`, e
//! cada um de parede ou de teto gasta `c`.
//!
//! Trocar de apoio não custa nada, e a peça nunca para no meio da troca. A altura em que a parede encontra o chão ou o teto quem acha é
//! o motor: o caminho não precisa dizê-la.

use std::cell::RefCell;

use crate::board::{Face, Hold, clipped, foot, span};
use crate::geometry::{Dir, Point, REACH_MAX, dist2_segment_segment, length_millis, lerp};
use crate::low::fits;
use crate::map::{Map, Room};
use crate::path::{Astride, Wall, check_path};
use crate::stance::{FINE, Fine, cross, turn};
use crate::tick::{Body, Field, floor_walk};

/// Até onde a base pode pular de uma parede à outra, na quina para dentro, em cm: é o arredondamento dos dois lugares ao longo dos
/// muros, e se paga. Com contas exatas, ela encosta nas duas no mesmo ponto.
const JOIN_CM: i32 = 4;

/// Um trecho do caminho: os pontos em que a peça passa, no mesmo apoio. Depois de uma troca, o primeiro é o lugar dela.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Way {
    /// No chão.
    Floor(Vec<Point>),
    /// Numa face de um muro: `(s, z)`.
    Wall {
        /// O muro, no mapa do Mestre.
        wall: usize,
        /// A face.
        face: Face,
        /// Quanto ao longo do muro e a que altura, em cm. Além das pontas dele, é o muro que continua a mesma parede.
        points: Vec<(i32, i32)>,
    },
    /// No teto, pelos pontos embaixo dele.
    Ceiling(Vec<Point>),
}

impl Way {
    /// Quantos pontos tem.
    pub fn len(&self) -> usize {
        match self {
            Self::Floor(p) | Self::Ceiling(p) => p.len(),
            Self::Wall { points, .. } => points.len(),
        }
    }

    /// Não tem ponto nenhum.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// O mesmo trecho sem os `n` primeiros pontos.
    fn after(&self, n: usize) -> Self {
        let cut = |p: &[Point]| p.iter().skip(n).copied().collect();
        match self {
            Self::Floor(p) => Self::Floor(cut(p)),
            Self::Ceiling(p) => Self::Ceiling(cut(p)),
            Self::Wall { wall, face, points } => Self::Wall {
                wall: *wall,
                face: *face,
                points: points.iter().skip(n).copied().collect(),
            },
        }
    }
}

/// Quantos pontos o caminho tem.
pub(crate) fn points(route: &[Way]) -> usize {
    route.iter().map(Way::len).sum()
}

/// O caminho sem os `passed` primeiros pontos.
pub(crate) fn rest(route: &[Way], mut passed: usize) -> Vec<Way> {
    let mut out = Vec::new();
    for way in route {
        let n = passed.min(way.len());
        passed -= n;
        if n < way.len() {
            out.push(way.after(n));
        }
    }
    out
}

/// O lugar da peça: o ponto do chão e o apoio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pose {
    pub(crate) at: Point,
    pub(crate) hold: Option<Hold>,
}

/// O que existe no mapa agora: o que apoia e o que barra.
#[derive(Clone, Copy)]
pub(crate) struct Site<'a> {
    /// O mapa sem os objetos, que não servem de apoio.
    pub(crate) map: &'a Map,
    /// O chão e os tetos de `map`.
    pub(crate) room: &'a Room,
    /// Os muros, as portas, os objetos e o chão, com tudo o que barra.
    pub(crate) field: Field<'a>,
    /// Se o muro deste número serve de apoio.
    pub(crate) holds: &'a dyn Fn(usize) -> bool,
}

/// Os passos do Tick, em cm: no chão, e na parede e no teto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Rate {
    pub(crate) floor: i32,
    pub(crate) climb: i32,
}

impl Rate {
    /// O que o Tick vale, e o que gasta cada milésimo de chão e de parede. `None` no que a peça não anda.
    fn worth(self) -> (u64, Option<u64>, Option<u64>) {
        let (c, p) = (
            u64::from(self.floor.max(0).unsigned_abs()),
            u64::from(self.climb.max(0).unsigned_abs()),
        );
        let all = c.max(1) * p.max(1) * 1000;
        (
            (c | p).min(1) * all,
            (c > 0).then_some(p.max(1)),
            (p > 0).then_some(c.max(1)),
        )
    }
}

/// Um lugar do caminho: o gasto até ele, quantos pontos já passaram, e em que trecho do desenho ele está. `turn` diz que o rumo muda
/// ali.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Stop {
    pub(crate) pose: Pose,
    pub(crate) spent: u64,
    pub(crate) passed: u32,
    pub(crate) group: u32,
    pub(crate) turn: bool,
}

/// Por onde a peça anda: os lugares, do começo até onde o passo a leva, e quanto vale o Tick inteiro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Walk {
    pub(crate) stops: Vec<Stop>,
    pub(crate) total: u64,
    pub(crate) end: End,
}

/// Onde o caminho parou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// Chegou ao fim.
    There,
    /// Acabou o passo.
    Spent,
    /// Algo barra, ou o caminho não se liga.
    Barred,
}

/// A altura do corpo que a peça ocupa em `pose`, do mais baixo ao mais alto, em cm.
pub(crate) fn heights(site: &Site<'_>, body: &Body, pose: Pose) -> (i32, i32) {
    let floor = || site.field.ground.map_or(0, |g| g.floor_at(pose.at));
    match pose.hold {
        None => {
            let foot = floor();
            (foot, foot.saturating_add(body.height))
        }
        Some(Hold::Ceiling { z }) => (z.saturating_sub(body.height), z),
        Some(Hold::Wall { z, .. }) => {
            let top = site.room.ceiling_at(pose.at).unwrap_or(i32::MAX);
            clipped(z, body.radius, (floor(), top))
        }
    }
}

/// O corpo de uma peça parada, para dizer quem barra quem: de cima, o círculo da base ou, na parede, a faixa que sai dela pelo
/// comprimento do corpo; e a faixa de altura.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Solid {
    pub(crate) pose: Pose,
    radius: i32,
    /// O muro em que a peça está.
    wall: Option<Wall>,
    /// Os cantos da faixa, com 1/16 de cm a menos de cada lado, para quem só encosta não invadir pelo arredondamento.
    strip: Option<[Fine; 4]>,
    low: i32,
    high: i32,
    /// O mais longe do `pos` a que o corpo chega, em cm.
    reach: i64,
}

impl Solid {
    pub(crate) fn new(site: &Site<'_>, body: &Body, pose: Pose) -> Self {
        let (low, high) = heights(site, body, pose);
        let (wall, strip) = match pose.hold {
            Some(Hold::Wall {
                wall, face, along, ..
            }) => {
                let w = site.map.walls().get(wall).copied();
                let strip = |w| strip(&w, face, along, (body.radius, body.height));
                (w, w.map(strip))
            }
            _ => (None, None),
        };
        Self {
            pose,
            radius: body.radius,
            wall,
            strip,
            low,
            high,
            reach: Self::reach(body, pose.hold),
        }
    }

    /// Até onde, de cima, a peça pode tocar outra, em cm do `pos`.
    pub(crate) fn reach(body: &Body, hold: Option<Hold>) -> i64 {
        let long = if matches!(hold, Some(Hold::Wall { .. })) {
            body.height
        } else {
            0
        };
        i64::from(body.radius) * 2 + i64::from(long)
    }

    /// Se as duas se invadem, de cima e na altura. Na mesma face, a conta é no plano dela, com `(s, z)` no lugar de `(x, y)`; as duas
    /// no chão, só de cima.
    pub(crate) fn meets(&self, other: &Self) -> bool {
        let circles = |(x, y): (i64, i64)| {
            let r = i64::from(self.radius) + i64::from(other.radius);
            x * x + y * y < r * r
        };
        let apart = |a: i32, b: i32| i64::from(a) - i64::from(b);
        let (p, q) = (self.pose.at, other.pose.at);
        let (dx, dy) = (apart(p.x(), q.x()), apart(p.y(), q.y()));
        let most = self.reach + other.reach;
        if dx.abs() > most || dy.abs() > most {
            return false;
        }
        match (self.pose.hold, other.pose.hold) {
            (None, None) => return circles((dx, dy)),
            (
                Some(Hold::Wall {
                    wall,
                    face,
                    along,
                    z,
                    ..
                }),
                Some(Hold::Wall {
                    wall: w,
                    face: f,
                    along: s,
                    z: h,
                    ..
                }),
            ) => {
                // a parede pode continuar em outro muro
                let s = if (wall, face) == (w, f) {
                    Some(s)
                } else {
                    let walls = self.wall.zip(other.wall);
                    walls.and_then(|(a, b)| Some(carry(&a, &b, (face, f))?.at(s)))
                };
                if let Some(s) = s {
                    return circles((apart(along, s), apart(z, h)));
                }
            }
            _ => {}
        }
        if self.low >= other.high || other.low >= self.high {
            return false;
        }
        match (&self.strip, &other.strip) {
            (None, None) => circles((dx, dy)),
            (Some(a), None) => near(a, q, other.radius),
            (None, Some(b)) => near(b, p, self.radius),
            (Some(a), Some(b)) => cross(a, b),
        }
    }
}

/// Como os lugares de um muro ficam em outro da mesma reta.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Shift {
    /// Onde está a ponta `de` do outro.
    start: i32,
    /// Os dois vão para o mesmo lado.
    pub(crate) same: bool,
}

/// De `p` a `q`.
fn from_to(p: Point, q: Point) -> (i64, i64) {
    let d = |p: i32, q: i32| i64::from(q) - i64::from(p);
    (d(p.x(), q.x()), d(p.y(), q.y()))
}

impl Shift {
    /// Os lugares de `b` em `a`, que são da mesma reta.
    pub(crate) fn of(a: &Wall, b: &Wall) -> Self {
        let dot = |u: (i64, i64), v: (i64, i64)| u.0 * v.0 + u.1 * v.1;
        let (u, v) = (from_to(a.a(), a.b()), from_to(b.a(), b.b()));
        let w = from_to(a.a(), b.a());
        let far = (4 * dot(w, w)).unsigned_abs().isqrt().div_ceil(2);
        let far = i32::try_from(far).unwrap_or(i32::MAX);
        Self {
            start: if dot(u, w) < 0 { -far } else { far },
            same: dot(u, v) > 0,
        }
    }

    pub(crate) fn at(self, along: i32) -> i32 {
        if self.same {
            self.start.saturating_add(along)
        } else {
            self.start.saturating_sub(along)
        }
    }

    /// O contrário do [`Shift::at`].
    pub(crate) fn back(self, along: i32) -> i32 {
        if self.same {
            along.saturating_sub(self.start)
        } else {
            self.start.saturating_sub(along)
        }
    }

    /// A mesma face no outro muro.
    pub(crate) fn face(self, face: Face) -> Face {
        match (self.same, face) {
            (true, f) => f,
            (false, Face::Left) => Face::Right,
            (false, Face::Right) => Face::Left,
        }
    }
}

/// O comprimento do muro, em centímetros inteiros.
pub(crate) fn long(w: &Wall) -> i32 {
    let (dx, dy) = from_to(w.a(), w.b());
    i32::try_from((dx * dx + dy * dy).unsigned_abs().isqrt()).unwrap_or(i32::MAX)
}

/// Se a face `f` de `b` continua a face `face` de `a`, no mesmo plano: como os lugares de `b` ficam em `a`. A porta secreta é um pedaço da
/// parede que o grupo vê inteira, e quem anda nela tem de ser barrado como numa parede só.
fn carry(a: &Wall, b: &Wall, (face, f): (Face, Face)) -> Option<Shift> {
    let cross = |u: (i64, i64), v: (i64, i64)| u.0 * v.1 - u.1 * v.0;
    let u = from_to(a.a(), a.b());
    let in_line = [b.a(), b.b()]
        .iter()
        .all(|&p| cross(u, from_to(a.a(), p)) == 0);
    let shift = Shift::of(a, b);
    (in_line && a.thickness() == b.thickness() && shift.face(face) == f).then_some(shift)
}

/// A faixa da peça de raio `radius` e comprimento `long` numa face do muro, vista de cima.
fn strip(w: &Wall, face: Face, along: i32, (radius, long): (i32, i32)) -> [Fine; 4] {
    let wide = i128::from;
    let (a, b) = (w.a(), w.b());
    let (dx, dy) = (wide(b.x()) - wide(a.x()), wide(b.y()) - wide(a.y()));
    // o comprimento do muro, vezes 2^20
    let len = (((dx * dx + dy * dy) << 40).unsigned_abs().isqrt()).max(1);
    let len = i128::try_from(len).unwrap_or(1);
    let side = if face == Face::Right { 1 } else { -1 };
    let slack = FINE / 16;
    let half = i64::from(w.thickness()) * FINE / 2;
    let (s, r) = (i64::from(along) * FINE, i64::from(radius) * FINE - slack);
    let (near, far) = (half + slack, half + i64::from(long) * FINE - slack);
    let at = |u: i64, v: i64| {
        let (u, v) = (i128::from(u), i128::from(v) * side);
        let fine =
            |o: i32, n: i128| i64::from(o) * FINE + i64::try_from((n << 20) / len).unwrap_or(0);
        (fine(a.x(), u * dx - v * dy), fine(a.y(), u * dy + v * dx))
    };
    [
        at(s - r, near),
        at(s + r, near),
        at(s + r, far),
        at(s - r, far),
    ]
}

/// Se o círculo de raio `radius` em `p` invade a faixa.
fn near(strip: &[Fine; 4], p: Point, radius: i32) -> bool {
    let c = (i64::from(p.x()) * FINE, i64::from(p.y()) * FINE);
    let sides = || (0..4).map(|i| (strip[i], strip[(i + 1) % 4]));
    let turns = || sides().map(|(a, b)| turn(a, b, c));
    if turns().all(|t| t >= 0) || turns().all(|t| t <= 0) {
        return true;
    }
    let reach = i128::from(radius) * i128::from(FINE);
    sides().any(|(a, b)| {
        let d = |p: Fine, q: Fine| (i128::from(q.0 - p.0), i128::from(q.1 - p.1));
        let (ab, ac, bc) = (d(a, b), d(a, c), d(b, c));
        let dot = |u: (i128, i128), v: (i128, i128)| u.0 * v.0 + u.1 * v.1;
        let (len2, t) = (dot(ab, ab), dot(ab, ac));
        if t <= 0 {
            dot(ac, ac) < reach * reach
        } else if t >= len2 {
            dot(bc, bc) < reach * reach
        } else {
            let h = turn(a, b, c);
            h * h < reach * reach * len2
        }
    })
}

struct Walker<'a> {
    site: &'a Site<'a>,
    body: &'a Body,
    /// Pode ir ao teto.
    ceiling: bool,
    /// O que gasta cada milésimo de parede ou de teto.
    climb: Option<u64>,
    /// O que gasta cada milésimo de chão.
    floor: Option<u64>,
    walk: Walk,
    /// Os muros perto de onde a peça anda, e o quadrado em que a lista vale: o centro e meio lado, em cm.
    close: RefCell<(Point, i64, Vec<&'a Wall>)>,
}

/// Meio lado do quadrado em que se guardam os muros de perto, em cm: a peça anda uns Ticks nele sem procurar de novo.
const CLOSE_CM: i64 = 300;

/// O caminho inteiro, de uma vez. `None` se ele pede mais que [`REACH_MAX`] de chão ou de parede, com ou sem o que o barre.
pub(crate) fn whole(
    site: &Site<'_>,
    who: (&Body, bool),
    start: Pose,
    route: &[Way],
    rate: Rate,
) -> Option<Walk> {
    let most = |cm: i32| if cm > 0 { REACH_MAX } else { 0 };
    let rate = Rate {
        floor: most(rate.floor),
        climb: most(rate.climb),
    };
    let mut w = walk(site, who, start, route, rate);
    w.total = w.stops.last().map_or(0, |s| s.spent).max(1);
    let far = w.end == End::Spent && rate.floor > 0 && rate.climb > 0;
    (!far).then_some(w)
}

/// Se a peça pode ficar no lugar `k` do caminho. No chão, o ponto inteiro de quem passa rente a um muro torto pode estar a menos de
/// 1 cm dentro dele: quem para antes do fim confere, pela mesma conta do Tick do chão.
pub(crate) fn rests(site: &Site<'_>, body: &Body, walk: &Walk, k: usize) -> bool {
    let (Some(stop), true) = (walk.stops.get(k), k > 0 && k + 1 < walk.stops.len()) else {
        return true;
    };
    if stop.pose.hold.is_some() {
        return true;
    }
    // os pontos do trecho de chão até ali
    let leg = walk.stops[..k].iter().enumerate();
    let first = walk.stops.partition_point(|s| s.group < stop.group);
    let leg: Vec<Point> = leg
        .filter(|(i, s)| *i == first || (*i > first && s.turn))
        .map(|(_, s)| s.pose.at)
        .collect();
    let (Some(&start), Some(&from)) = (leg.first(), leg.last()) else {
        return true;
    };
    let (r, at, field) = (body.pass_radius(), stop.pose.at, site.field);
    let astride = Astride::new(r, start, field.walls);
    let walls = astride.barring(&leg, field.walls);
    let free = if body.swarm.is_some() {
        fits(r, (from, at), &walls, field.ground)
    } else {
        check_path(r, &[from, at], &walls, &[], &[]).is_ok()
    };
    free && field
        .ground
        .is_none_or(|g| g.check_climb(body.steps(), &[from, at]).is_ok())
}

/// Anda pelo caminho `route` a partir de `start`, com os passos de `rate`, até o que barra: o muro, a porta, o objeto, a borda do teto, o
/// fim da parede. As outras peças, quem confere é o Tick. Serve ao caminho inteiro e a um trecho só, que é o que uma busca pergunta.
pub(crate) fn walk(
    site: &Site<'_>,
    (body, ceiling): (&Body, bool),
    start: Pose,
    route: &[Way],
    rate: Rate,
) -> Walk {
    let (total, floor, climb) = rate.worth();
    let first = Stop {
        pose: start,
        spent: 0,
        passed: 0,
        group: 0,
        turn: true,
    };
    let mut w = Walker {
        site,
        body,
        ceiling,
        climb,
        floor,
        walk: Walk {
            stops: vec![first],
            total,
            end: End::There,
        },
        close: RefCell::new((start.at, -1, Vec::new())),
    };
    let went = route.iter().try_for_each(|way| w.along(way));
    w.walk.end = went.err().unwrap_or(End::There);
    w.walk
}

impl Walker<'_> {
    fn last(&self) -> Stop {
        // a lista nunca fica vazia: o começo está nela desde o `walk`
        self.walk.stops[self.walk.stops.len() - 1]
    }

    fn here(&self) -> Pose {
        self.last().pose
    }

    /// Mais um ponto do caminho passou, sem sair do lugar.
    fn pass(&mut self) {
        if let Some(s) = self.walk.stops.last_mut() {
            s.passed = s.passed.saturating_add(1);
            s.turn = true;
        }
    }

    /// A peça vai a `pose`, com o gasto `spent` desde o começo; `swap` se é uma troca de apoio.
    fn go(&mut self, pose: Pose, spent: u64, swap: bool) -> Result<(), End> {
        if spent > self.walk.total {
            return Err(End::Spent);
        }
        let last = self.last();
        self.walk.stops.push(Stop {
            pose,
            spent,
            passed: last.passed,
            group: last.group + u32::from(swap),
            turn: swap,
        });
        Ok(())
    }

    /// A troca de apoio para `pose`, que custa `cm` na parede.
    fn swap(&mut self, pose: Pose, cm: u64) -> Result<(), End> {
        if !self.fits(pose) {
            return Err(End::Barred);
        }
        let each = self.climb.ok_or(End::Spent)?;
        let spent = self.last().spent.saturating_add(each * cm * 1000);
        self.go(pose, spent, true)
    }

    fn support(&self, wall: usize) -> Result<&Wall, End> {
        let w = self.site.map.walls().get(wall);
        w.filter(|_| (self.site.holds)(wall)).ok_or(End::Barred)
    }

    /// O lugar na parede, com o `pos` que sai dele.
    fn on(
        &self,
        (wall, face): (usize, Face),
        (along, z): (i32, i32),
        facing: Dir,
    ) -> Result<Pose, End> {
        let w = self.support(wall)?;
        let at = foot(w, face, along, self.body.pass_radius()).ok_or(End::Barred)?;
        Ok(Pose {
            at,
            hold: Some(Hold::Wall {
                wall,
                face,
                along,
                z,
                facing,
            }),
        })
    }

    /// De que altura a que altura o muro apoia a peça em `at`, com os objetos no chão.
    fn span(&self, wall: usize, at: Point) -> Result<(i32, i32), End> {
        let (low, high) = span(self.site.room, self.support(wall)?, at);
        let floor = self.site.field.ground.map_or(0, |g| g.surface_ceil(at));
        let low = low.max(floor);
        (low <= high).then_some((low, high)).ok_or(End::Barred)
    }

    /// Se a peça pode estar em `pose`, na parede ou no teto: o apoio serve ali, e nenhum muro entra no corpo dela.
    fn fits(&self, pose: Pose) -> bool {
        let holds = match pose.hold {
            None => return true,
            Some(Hold::Wall { wall, z, .. }) => self
                .span(wall, pose.at)
                .is_ok_and(|(low, high)| (low..=high).contains(&z)),
            Some(Hold::Ceiling { z }) => {
                let floor = self
                    .site
                    .field
                    .ground
                    .map_or(0, |g| g.surface_ceil(pose.at));
                self.ceiling
                    && self.site.room.ceiling_at(pose.at) == Some(z)
                    && i64::from(z) - i64::from(self.body.height) >= i64::from(floor)
            }
        };
        holds
            && self.clear(
                (pose.at, self.tip(pose)),
                heights(self.site, self.body, pose),
                &[],
            )
    }

    /// Até onde vai o eixo do corpo, de cima: na parede, o corpo mais comprido que a base sai dela.
    fn tip(&self, pose: Pose) -> Point {
        let long = self.body.height - 2 * self.body.pass_radius();
        let Some(Hold::Wall { wall, face, .. }) = pose.hold else {
            return pose.at;
        };
        let Some(w) = self.site.map.walls().get(wall).filter(|_| long > 0) else {
            return pose.at;
        };
        let wide = i64::from;
        let (dx, dy) = (
            wide(w.b().x()) - wide(w.a().x()),
            wide(w.b().y()) - wide(w.a().y()),
        );
        let len =
            i64::try_from(length_millis(w.b().x() - w.a().x(), w.b().y() - w.a().y())).unwrap_or(1);
        let side = if face == Face::Right { 1 } else { -1 };
        // arredondado para o lado da parede
        let off = |n: i64| i32::try_from(n * side * wide(long) * 1000 / len.max(1)).unwrap_or(0);
        Point::new(pose.at.x() + off(-dy), pose.at.y() + off(dx)).unwrap_or(pose.at)
    }

    /// Nenhum muro que chega às alturas de `low` a `high` invade o corpo cujo eixo vai de `a` a `b`, sem contar os de `but`.
    fn clear(&self, (a, b): (Point, Point), (low, high): (i32, i32), but: &[usize]) -> bool {
        let r = self.body.pass_radius();
        let gap = |p: Point, q: Point| {
            let apart = |a: i32, b: i32| (i64::from(a) - i64::from(b)).abs();
            apart(p.x(), q.x()).max(apart(p.y(), q.y()))
        };
        let mut close = self.close.borrow_mut();
        if gap(close.0, a).max(gap(close.0, b)) > close.1 {
            let half = CLOSE_CM + gap(a, b);
            let near = |w: &&Wall| {
                let pad = half + i64::from(r) + i64::from(w.thickness());
                let far = |c: i32, p: i32, q: i32| {
                    i64::from(c) > i64::from(p.max(q)) + pad
                        || i64::from(c) < i64::from(p.min(q)) - pad
                };
                !far(a.x(), w.a().x(), w.b().x()) && !far(a.y(), w.a().y(), w.b().y())
            };
            *close = (a, half, self.site.field.walls.iter().filter(near).collect());
        }
        let out = |w: &Wall| {
            let pad = i64::from(r) + i64::from(w.thickness());
            let far = |p: i32, q: i32, c: i32, d: i32| {
                i64::from(p.min(q)) > i64::from(c.max(d)) + pad
                    || i64::from(p.max(q)) < i64::from(c.min(d)) - pad
            };
            far(a.x(), b.x(), w.a().x(), w.b().x()) || far(a.y(), b.y(), w.a().y(), w.b().y())
        };
        let skip = |w: &Wall| {
            let same = |o: &Wall| (o.a(), o.b(), o.thickness()) == (w.a(), w.b(), w.thickness());
            but.iter()
                .any(|&i| self.site.map.walls().get(i).is_some_and(same))
        };
        !close.2.iter().any(|w| {
            let (base, top) = w.heights().unwrap_or((i32::MIN, i32::MAX));
            if base >= high || top <= low || out(w) || skip(w) {
                return false;
            }
            let twice = 2 * i128::from(r) + i128::from(w.thickness());
            let apart = dist2_segment_segment(a, b, w.a(), w.b()).times(4);
            apart.is_none_or(|d| d.cmp_int(twice * twice).is_lt())
        })
    }

    /// Anda por um trecho: troca de apoio, se for o caso, e passa pelos pontos dele.
    fn along(&mut self, way: &Way) -> Result<(), End> {
        match way {
            Way::Floor(path) => {
                if self.here().hold.is_some() {
                    self.down(path)?;
                }
                self.floor(path)
            }
            Way::Ceiling(path) => {
                if !matches!(self.here().hold, Some(Hold::Ceiling { .. })) {
                    self.up(path)?;
                }
                path.iter().try_for_each(|&q| self.under(q))
            }
            Way::Wall { wall, face, points } => {
                let on = (*wall, *face);
                let same = match self.here().hold {
                    Some(Hold::Wall { wall, face, .. }) => self.carried(on, (wall, face)).is_some(),
                    _ => false,
                };
                if !same {
                    let first = points.first().ok_or(End::Barred)?;
                    let (on, along) = self.place(on, first.0)?;
                    self.onto(on, along)?;
                }
                points.iter().try_for_each(|&q| {
                    self.climb_to(on, q)?;
                    self.pass();
                    Ok(())
                })
            }
        }
    }

    fn floor(&mut self, path: &[Point]) -> Result<(), End> {
        let each = self.floor.ok_or(End::Spent)?;
        let start = self.last();
        let left = (self.walk.total - start.spent) / each;
        let body = Body {
            pos: start.pose.at,
            ..*self.body
        };
        let (stops, end) = floor_walk(&body, path, self.site.field, left);
        for s in stops {
            let pose = Pose {
                at: s.at,
                hold: None,
            };
            self.go(pose, start.spent + s.millis * each, false)?;
            if let Some(last) = self.walk.stops.last_mut() {
                let passed = u32::try_from(s.passed).unwrap_or(u32::MAX);
                let passed = start.passed.saturating_add(passed);
                last.turn |= passed > last.passed;
                last.passed = passed;
            }
        }
        if let End::Spent | End::Barred = end {
            return Err(end);
        }
        // os pontos em cima da peça também passaram
        if let Some(last) = self.walk.stops.last_mut() {
            let all = u32::try_from(path.len()).unwrap_or(u32::MAX);
            last.passed = start.passed.saturating_add(all);
            last.turn = true;
        }
        Ok(())
    }

    /// Da parede ao chão: desce até ele, e sai no ponto em que a base está.
    fn down(&mut self, path: &[Point]) -> Result<(), End> {
        let pose = self.here();
        let Some(Hold::Wall {
            wall, face, along, ..
        }) = pose.hold
        else {
            return Err(End::Barred);
        };
        if path.first() != Some(&pose.at) {
            return Err(End::Barred);
        }
        let (low, _) = self.span(wall, pose.at)?;
        self.climb_to((wall, face), (along, low))?;
        let foot = self
            .site
            .field
            .ground
            .map_or(0, |g| g.surface_ceil(pose.at));
        if low - foot > self.body.steps().down {
            return Err(End::Barred);
        }
        let to = Pose { hold: None, ..pose };
        self.go(to, self.last().spent, true)
    }

    /// Da parede ao teto: sobe até ele.
    fn up(&mut self, path: &[Point]) -> Result<(), End> {
        let pose = self.here();
        let Some(Hold::Wall {
            wall, face, along, ..
        }) = pose.hold
        else {
            return Err(End::Barred);
        };
        let (_, high) = self.span(wall, pose.at)?;
        let meets = self.site.room.ceiling_at(pose.at) == Some(high);
        if path.first() != Some(&pose.at) || !meets {
            return Err(End::Barred);
        }
        self.climb_to((wall, face), (along, high))?;
        let hold = Some(Hold::Ceiling { z: high });
        self.swap(Pose { hold, ..pose }, 0)
    }

    /// Passa à face `on`, no lugar `along` dela: do chão, do teto, de outra parede, ou por cima do muro, da outra face.
    fn onto(&mut self, on: (usize, Face), along: i32) -> Result<(), End> {
        let pose = self.here();
        let up = self.facing(0, 1)?;
        let to = self.on(on, (along, 0), up)?;
        let ends = || self.span(on.0, to.at);
        match pose.hold {
            None => {
                let (low, _) = ends()?;
                let floor = self
                    .site
                    .field
                    .ground
                    .map_or(0, |g| g.surface_ceil(pose.at));
                if to.at != pose.at || low - floor > self.body.steps().up {
                    return Err(End::Barred);
                }
                let to = self.on(on, (along, low), up)?;
                self.swap(to, 0)
            }
            Some(Hold::Ceiling { z }) => {
                if to.at != pose.at || ends()?.1 != z {
                    return Err(End::Barred);
                }
                let to = self.on(on, (along, z), self.facing(0, -1)?)?;
                self.swap(to, 0)
            }
            Some(Hold::Wall { wall, along: s, .. }) if wall == on.0 => {
                if s != along {
                    return Err(End::Barred);
                }
                self.over(on, (s, up))
            }
            Some(Hold::Wall {
                wall,
                face,
                along: s,
                z,
                ..
            }) => {
                let cm = self.corner(((wall, face), s), (on, along), (pose.at, to.at))?;
                let to = self.on(on, (along, z), up)?;
                self.swap(to, cm)
            }
        }
    }

    fn facing(&self, along: i32, up: i32) -> Result<Dir, End> {
        Dir::new(along, up).map_err(|_| End::Barred)
    }

    /// Por cima do muro, para a outra face: sobe até o topo e paga a espessura. O corpo precisa caber entre o topo e o teto. O muro que
    /// o mapa não diz até onde vai não se passa.
    fn over(&mut self, on: (usize, Face), (along, up): (i32, Dir)) -> Result<(), End> {
        let w = *self.support(on.0)?;
        let (_, top) = w.heights().ok_or(End::Barred)?;
        let from = self.here().at;
        let to = self.on(on, (along, top), up)?;
        let head = i64::from(top) + i64::from(self.body.height);
        let room = |at: Point| {
            let ceiling = self.site.room.ceiling_at(at);
            ceiling.is_none_or(|c| i64::from(c) >= head)
        };
        let high = i32::try_from(head).unwrap_or(i32::MAX);
        if top == i32::MAX
            || self.span(on.0, from)?.1 != top
            || !(room(from) && room(to.at))
            || !self.clear((from, to.at), (top, high), &[on.0])
        {
            return Err(End::Barred);
        }
        let Some(Hold::Wall { wall, face, .. }) = self.here().hold else {
            return Err(End::Barred);
        };
        self.climb_to((wall, face), (along, top))?;
        self.swap(to, u64::from(w.thickness().unsigned_abs()))
    }

    /// Quanto custa, em cm, passar de uma parede a outra, na mesma altura. Na quina para dentro, a base encosta nas duas no mesmo
    /// ponto, e só se paga o arredondamento. Para fora, os dois muros acabam no mesmo lugar, e se paga o que falta até a ponta.
    fn corner(
        &self,
        ((wall, face), s): ((usize, Face), i32),
        ((other, side), t): ((usize, Face), i32),
        (from, to): (Point, Point),
    ) -> Result<u64, End> {
        let gap = length_millis(to.x() - from.x(), to.y() - from.y()).div_ceil(1000);
        if gap <= u64::from(JOIN_CM.unsigned_abs()) {
            return Ok(gap);
        }
        let (a, b) = (*self.support(wall)?, *self.support(other)?);
        // quanto falta até a ponta, e se é a `ate`
        let ends = |w: &Wall, s: i32| {
            let (dx, dy) = (w.b().x() - w.a().x(), w.b().y() - w.a().y());
            let left = length_millis(dx, dy).saturating_sub(u64::from(s.unsigned_abs()) * 1000);
            [
                (w.a(), u64::from(s.unsigned_abs()), false),
                (w.b(), left / 1000, true),
            ]
        };
        let ends_a = ends(&a, s);
        let meet = ends_a.into_iter().flat_map(|p| {
            let shared = move |q: &(Point, u64, bool)| q.0 == p.0;
            ends(&b, t).into_iter().filter(shared).map(move |q| (p, q))
        });
        let low = heights(self.site, self.body, self.here());
        meet.filter(|(p, q)| {
            // dando a volta na ponta, o lado que era a direita continua sendo, se um muro segue o outro
            (p.2 != q.2) == (face == side)
        })
        .map(|(p, q)| p.1 + q.1)
        .filter(|&cm| cm <= 2 * u64::from(self.body.pass_radius().unsigned_abs()))
        .min()
        .filter(|_| self.clear((from, to), low, &[wall, other]))
        .ok_or(End::Barred)
    }

    /// Como os lugares da face `other` ficam na face `on`, se as duas são da mesma parede.
    fn carried(&self, on: (usize, Face), other: (usize, Face)) -> Option<Shift> {
        if on == other {
            return Some(Shift {
                start: 0,
                same: true,
            });
        }
        let walls = self.site.map.walls();
        carry(walls.get(on.0)?, walls.get(other.0)?, (on.1, other.1))
    }

    /// O muro em que fica o lugar `along` da face `on`, que pode passar das pontas dela, e onde ele é nesse muro. Na emenda, vale o muro em
    /// que a peça está, e depois o da própria face.
    fn place(&self, on: (usize, Face), along: i32) -> Result<((usize, Face), i32), End> {
        let walls = self.site.map.walls();
        let inside = |other: (usize, Face)| {
            let s = self.carried(on, other)?.back(along);
            let w = walls.get(other.0)?;
            ((0..=long(w)).contains(&s) && (self.site.holds)(other.0)).then_some((other, s))
        };
        let here = match self.here().hold {
            Some(Hold::Wall { wall, .. }) => Some(wall),
            _ => None,
        };
        let on_face = |wall: usize| {
            let faces = [(wall, Face::Left), (wall, Face::Right)];
            let same = |&f: &(usize, Face)| self.carried(on, f).is_some();
            inside(faces.into_iter().find(same)?)
        };
        here.and_then(on_face)
            .or_else(|| inside(on))
            .or_else(|| (0..walls.len()).find_map(on_face))
            .ok_or(End::Barred)
    }

    /// Anda na parede, em reta, até `(s, z)` da face `on`, que é dela. Se a parede continua em outro muro, passa a ele sem parar: a emenda
    /// não custa nem se nota.
    fn climb_to(&mut self, on: (usize, Face), (s, z): (i32, i32)) -> Result<(), End> {
        let pose = self.here();
        let Some(Hold::Wall {
            wall,
            face,
            along,
            z: from,
            ..
        }) = pose.hold
        else {
            return Err(End::Barred);
        };
        let mut here = (wall, face);
        let mut shift = self.carried(on, here).ok_or(End::Barred)?;
        let along = shift.at(along);
        let (ds, dz) = (s.saturating_sub(along), z.saturating_sub(from));
        if (ds, dz) == (0, 0) {
            return Ok(());
        }
        let mut end = long(self.support(wall)?);
        self.turn();
        let start = self.last().spent;
        let each = self.climb.ok_or(End::Spent)?;
        let (full, steps) = (length_millis(ds, dz), span_of(ds, dz));
        for k in 1..=steps {
            let walked = (full * k).div_ceil(steps);
            let part = |d: i32| {
                let n = i128::from(d) * i128::from(walked) / i128::from(full);
                i32::try_from(n).unwrap_or(0)
            };
            let (s, z) = (along + part(ds), from + part(dz));
            let mut s_here = shift.back(s);
            let swaps = !(0..=end).contains(&s_here);
            if swaps {
                (here, s_here) = self.place(on, s)?;
                shift = self.carried(on, here).ok_or(End::Barred)?;
                end = long(self.support(here.0)?);
            }
            let facing = self.facing(if shift.same { ds } else { -ds }, dz)?;
            let ((wall, face), s) = (here, s_here);
            let to = match self.here() {
                // a prumo, o lugar no chão não muda
                Pose {
                    at,
                    hold: Some(Hold::Wall { along, .. }),
                } if along == s && !swaps => Pose {
                    at,
                    hold: Some(Hold::Wall {
                        wall,
                        face,
                        along,
                        z,
                        facing,
                    }),
                },
                _ => self.on((wall, face), (s, z), facing)?,
            };
            let spent = start.saturating_add(walked.saturating_mul(each));
            if spent > self.walk.total {
                return Err(End::Spent);
            }
            if !self.fits(to) {
                return Err(End::Barred);
            }
            self.go(to, spent, false)?;
            if swaps && let Some(s) = self.walk.stops.last_mut() {
                // outro trecho do desenho, sem mudar de rumo
                s.group += 1;
            }
        }
        self.turn();
        Ok(())
    }

    /// Anda no teto, em reta, até embaixo de `to`. De um teto a outro, só até o degrau que a peça sobe andando.
    fn under(&mut self, to: Point) -> Result<(), End> {
        let pose = self.here();
        let Some(Hold::Ceiling { z: mut height }) = pose.hold else {
            return Err(End::Barred);
        };
        let from = pose.at;
        let (dx, dy) = (to.x() - from.x(), to.y() - from.y());
        let (full, steps) = (length_millis(dx, dy), span_of(dx, dy));
        self.turn();
        let start = self.last().spent;
        let each = self.climb.ok_or(End::Spent)?;
        for k in 1..=steps {
            let walked = (full * k).div_ceil(steps);
            let at = lerp(from, to, walked, full);
            let spent = start.saturating_add(walked.saturating_mul(each));
            if spent > self.walk.total {
                return Err(End::Spent);
            }
            let z = self.site.room.ceiling_at(at).ok_or(End::Barred)?;
            let hold = Some(Hold::Ceiling { z });
            let next = Pose { at, hold };
            if (i64::from(z) - i64::from(height)).abs() > i64::from(self.body.steps().up)
                || !self.fits(next)
            {
                return Err(End::Barred);
            }
            height = z;
            self.go(next, spent, false)?;
        }
        self.pass();
        Ok(())
    }

    /// O rumo muda aqui.
    fn turn(&mut self) {
        if let Some(s) = self.walk.stops.last_mut() {
            s.turn = true;
        }
    }
}

/// Quantas posições inteiras tem a reta.
fn span_of(dx: i32, dy: i32) -> u64 {
    u64::from(dx.unsigned_abs().max(dy.unsigned_abs()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::foot;
    use proptest::prelude::*;

    #[allow(clippy::panic)]
    fn bad<T>(what: &str) -> T {
        panic!("{what}")
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
    }

    /// Uma sala de 3 m com um muro torto de 1,5 m no meio.
    const MAP: &str = r#"{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000, "regioes": [
        {"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]], "teto": 300},
        {"tipo": "terreno-dificil", "pontos": [[300, 300], [600, 300], [600, 800], [300, 800]]}], "beiras": [], "muros": [
        {"de": [100, 100], "ate": [900, 100], "espessura": 20, "tapa": true},
        {"de": [900, 100], "ate": [900, 900], "espessura": 20, "tapa": true},
        {"de": [200, 500], "ate": [640, 830], "espessura": 20, "tapa": true, "topo": 150}]}"#;

    proptest! {
        #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]

        /// O mesmo passo em mais Ticks nunca leva mais longe que de uma vez: o que falta do caminho não fica menor.
        #[test]
        fn more_ticks_never_go_farther(
            (floor, climb) in (20..400_i32, 10..400_i32), ticks in 2..7_i32,
            (x, s, z) in (100..800_i32, 50..700_i32, 1..300_i32), (c, d) in (50..500_i32, 50..440_i32),
        ) {
            let map = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
            let walls = map.walls().to_vec();
            let (difficult, ground) = (map.difficult(), map.ground());
            let field = Field { walls: &walls, difficult: &difficult, ground: Some(&ground) };
            let room = map.room();
            let site = Site { map: &map, room: &room, field, holds: &|_| true };
            let body = Body {
                pos: p(x, 200),
                radius: 25,
                side: 0,
                standing: true,
                overhead_lift: 0,
                reach: 0,
                height: 40,
                support: crate::ground::Support::Biped,
                swarm: None,
            };
            let at = |w: usize, face, s| foot(&walls[w], face, s, 25).unwrap_or_else(|| bad("pé"));
            let route = [
                Way::Floor(vec![at(0, Face::Right, s)]),
                Way::Wall { wall: 0, face: Face::Right, points: vec![(s, z), (c, z)] },
                Way::Ceiling(vec![at(0, Face::Right, c), at(1, Face::Right, c)]),
                Way::Wall { wall: 1, face: Face::Right, points: vec![(c, z), (d, 0)] },
                Way::Floor(vec![at(1, Face::Right, d), at(2, Face::Left, d)]),
                Way::Wall { wall: 2, face: Face::Left, points: vec![(d, 40)] },
                Way::Wall { wall: 2, face: Face::Right, points: vec![(d, 20)] },
            ];
            let who = (&body, true);
            let start = Pose { at: body.pos, hold: None };
            let end = |w: &Walk, from: Pose| w.stops.last().map_or(from, |s| s.pose);
            let once = walk(&site, who, start, &route, Rate { floor: floor * ticks, climb: climb * ticks });
            let (mut pose, mut left) = (start, route.to_vec());
            for _ in 0..ticks {
                let w = walk(&site, who, pose, &left, Rate { floor, climb });
                let passed = w.stops.last().map_or(0, |s| s.passed);
                pose = end(&w, pose);
                left = rest(&left, usize::try_from(passed).unwrap_or(0));
            }
            let far = rest(&route, usize::try_from(once.stops.last().map_or(0, |s| s.passed)).unwrap_or(0));
            // o que falta, no passo de um Tick só
            let rate = Rate { floor: floor * ticks, climb: climb * ticks };
            let cost = |from: Pose, left: &[Way]| {
                let all = Rate { floor: rate.floor * 600, climb: rate.climb * 600 };
                let w = walk(&site, who, from, left, all);
                (points(left), w.stops.last().map_or(0, |s| s.spent), w.end)
            };
            let (cut, whole) = (cost(pose, &left), cost(end(&once, start), &far));
            prop_assert!(cut.0 > whole.0 || (cut.0 == whole.0 && cut.1 >= whole.1), "{cut:?} {whole:?} {pose:?} {:?}", end(&once, start));
        }
    }
}
