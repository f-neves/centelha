//! O chão na vista: o que o grupo já viu do chão ([`KnownFloor`]), com o que há em cada célula vista.
//!
//! No combate que nasce com ele, o mapa dos jogadores vai sem o chão ([`Map::without_floor`]), e tudo o que diz uma
//! altura chega por aqui, só do que já se viu:
//! - em cada célula, o plano do chão no centro dela ([`Plane`]) e se o terreno é difícil;
//! - das beiras, o pedaço dentro das células vistas;
//! - do muro que não é de altura cheia, a base e o topo, depois que o grupo vê o chão encostado nele.
//!
//! **O sigilo.** Tudo sai do mapa e das células vistas, e de mais nada: dois mapas iguais nelas dão o mesmo chão, byte
//! a byte. A lista dos planos vai na ordem em que aparecem nas células vistas, e não na das regiões; as faixas só se
//! partem onde o chão visto muda, e contam só células vistas. A passada que não acabou só continua quando o Tick
//! mudou, uma porta mudou ou alguém do grupo à vista se mexeu: se continuasse em qualquer intenção, um gesto
//! escondido do Mestre mandaria um lote. O aliado escondido não ensina chão: a memória diria que ele existe.
//!
//! O chão visto só cresce, também no desfazer: o que o grupo viu, viu.

use std::collections::BTreeMap;

use crate::geometry::{Point, dist2_point_segment, point_in_polygon};
use crate::ground::{Ground, Plane};
use crate::hash::Canonical;
use crate::known::{CELL_CM, FloorEye, KnownFloor};
use crate::map::Map;
use crate::path::Wall;
use crate::sight::Sight;

/// O limite de trabalho de uma passada da vista ([`KnownFloor::look`]).
pub const FLOOR_WORK: u64 = 2_000_000;

/// A base e o topo de um muro que o grupo já viu de perto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct WallHeights {
    /// O número do muro no mapa dos jogadores.
    pub wall: usize,
    /// A base, em cm absolutos; `None` se vai até o fundo.
    pub base: Option<i32>,
    /// O topo, em cm absolutos; `None` se vai até o céu.
    pub top: Option<i32>,
}

/// O chão visto. Dois chãos iguais têm os mesmos bytes: as listas estão sempre na ordem canônica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenFloor {
    known: KnownFloor,
    /// Os planos, na ordem em que aparecem nas células vistas, sem repetir.
    planes: Vec<Plane>,
    /// O que há em cada célula: 0 na não vista; na vista, 1 mais o dobro do número do plano, mais 1 no terreno difícil.
    cells: Vec<u32>,
    /// Os pedaços das beiras, em ordem de coordenada.
    edges: Vec<[i32; 4]>,
    /// As alturas dos muros, em ordem de muro.
    walls: Vec<WallHeights>,
}

/// O que o chão ganhou de uma vista para a outra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorGain {
    /// As células novas, em trechos `(primeira, quantas)`.
    pub cells: Vec<(usize, usize)>,
    /// Os planos delas, na ordem em que aparecem.
    pub planes: Vec<Plane>,
    /// O que há nelas, em faixas `(quantas, o dobro do plano mais o terreno difícil)`.
    pub runs: Vec<(usize, u32)>,
    /// Os pedaços novos das beiras.
    pub edges: Vec<[i32; 4]>,
    /// A lista inteira das alturas dos muros, quando muda.
    pub walls: Option<Vec<WallHeights>>,
    /// Onde a próxima passada começa.
    pub at: usize,
    /// Quantas células faltam para a volta acabar.
    pub left: usize,
}

/// O que há agora para o chão aprender.
pub(super) struct Glance<'a> {
    /// O mapa dos jogadores, inteiro.
    pub players: &'a Map,
    pub ground: &'a Ground,
    pub sight: &'a Sight,
    /// Os olhos do grupo, sem os escondidos.
    pub eyes: &'a [FloorEye],
    /// As outras peças à vista, com o raio da base: o chão embaixo delas entra.
    pub others: &'a [(Point, i32)],
    /// Uma porta mudou, pelo que o grupo sabe.
    pub doors: bool,
    /// O Tick mudou.
    pub tick: bool,
}

/// Os planos sem repetir, cada um com o número dele.
#[derive(Default)]
struct Planes {
    list: Vec<Plane>,
    at: BTreeMap<Plane, u32>,
}

impl Planes {
    fn number(&mut self, p: Plane) -> u32 {
        let next = u32::try_from(self.list.len()).unwrap_or(u32::MAX);
        *self.at.entry(p).or_insert_with(|| {
            self.list.push(p);
            next
        })
    }
}

/// Junta os valores iguais seguidos em faixas.
fn runs(values: impl Iterator<Item = u32>) -> Vec<(usize, u32)> {
    let mut out: Vec<(usize, u32)> = Vec::new();
    for v in values {
        match out.last_mut() {
            Some((n, last)) if *last == v => *n += 1,
            _ => out.push((1, v)),
        }
    }
    out
}

/// Os pedaços da beira dentro das células `seen`, com as pontas no centímetro mais próximo. A que corre na divisa de duas
/// células é das duas.
fn pieces_of(edge: &Wall, seen: &dyn Fn(i64, i64) -> bool, out: &mut Vec<[i32; 4]>) {
    let wide = i64::from;
    let (ax, ay) = (wide(edge.a().x()), wide(edge.a().y()));
    let (dx, dy) = (wide(edge.b().x()) - ax, wide(edge.b().y()) - ay);
    let cell = wide(CELL_CM);
    // as frações do trecho têm todas o mesmo divisor
    let den = dx.abs().max(1) * dy.abs().max(1);
    let mut cuts = vec![0, den];
    for (from, d) in [(ax, dx), (ay, dy)] {
        if d != 0 {
            let (low, high) = (from.min(from + d), from.max(from + d));
            let lines = low.div_euclid(cell) + 1..=high.div_euclid(cell);
            cuts.extend(lines.map(|k| (k * cell - from) * d.signum() * (den / d.abs())));
        }
    }
    cuts.retain(|t| (0..=den).contains(t));
    cuts.sort_unstable();
    cuts.dedup();
    let place = |from: i64, d: i64, t: i64| from + (2 * d * t + den).div_euclid(2 * den);
    for w in cuts.windows(2) {
        // o meio do pedaço diz em que células ele está
        let sides = |from: i64, d: i64| {
            let middle = 2 * den * from + d * (w[0] + w[1]);
            let k = middle.div_euclid(2 * den * cell);
            let on_line = middle.rem_euclid(2 * den * cell) == 0;
            [k, k - i64::from(on_line)]
        };
        let (columns, rows) = (sides(ax, dx), sides(ay, dy));
        if !rows.iter().any(|&j| columns.iter().any(|&i| seen(i, j))) {
            continue;
        }
        let ends = [
            place(ax, dx, w[0]),
            place(ay, dy, w[0]),
            place(ax, dx, w[1]),
            place(ay, dy, w[1]),
        ];
        let ends = ends.map(|v| i32::try_from(v).unwrap_or(0));
        if (ends[0], ends[1]) != (ends[2], ends[3]) {
            out.push(ends);
        }
    }
}

impl SeenFloor {
    /// Nada visto, no mapa dos jogadores `players`.
    pub fn new(players: &Map) -> Self {
        Self::blank(KnownFloor::new(players.width(), players.height()))
    }

    fn blank(known: KnownFloor) -> Self {
        Self {
            cells: vec![0; known.total()],
            known,
            planes: Vec::new(),
            edges: Vec::new(),
            walls: Vec::new(),
        }
    }

    /// As células vistas, e o ponto em que a passada parou.
    pub fn known(&self) -> &KnownFloor {
        &self.known
    }

    /// O plano do chão na célula da coluna `i` e da linha `j`, e se o terreno é difícil; `None` na não vista.
    pub fn cell(&self, i: usize, j: usize) -> Option<(Plane, bool)> {
        if !self.known.has(i, j) {
            return None;
        }
        let v = self.value(j * self.known.columns() + i)?;
        let plane = self.planes.get(usize::try_from(v / 2).ok()?)?;
        Some((*plane, v % 2 == 1))
    }

    /// Os pedaços vistos das beiras (x e y de cada ponta).
    pub fn edges(&self) -> &[[i32; 4]] {
        &self.edges
    }

    /// As alturas dos muros já vistos de perto.
    pub fn walls(&self) -> &[WallHeights] {
        &self.walls
    }

    /// Os planos, na ordem em que aparecem.
    pub fn planes(&self) -> &[Plane] {
        &self.planes
    }

    /// O que há nas células vistas, em ordem, em faixas (veja [`FloorGain::runs`]).
    pub(super) fn runs(&self) -> Vec<(usize, u32)> {
        runs((0..self.cells.len()).filter_map(|c| self.value(c)))
    }

    fn value(&self, cell: usize) -> Option<u32> {
        self.cells.get(cell)?.checked_sub(1)
    }

    /// O chão aprende o que há para ver agora.
    pub(super) fn learn(&mut self, g: &Glance<'_>, limit: u64) {
        if g.tick || g.doors || g.eyes.iter().any(|e| e.moved) {
            self.known.look(g.ground, g.sight, g.eyes, g.doors, limit);
        }
        for &(at, radius) in g.others {
            // o chão embaixo da peça, com a célula em que ela pisa
            self.known.stand(g.sight, at, radius.max(CELL_CM));
        }
        let columns = self.known.columns();
        let fresh: Vec<usize> = (0..self.cells.len())
            .filter(|&c| self.cells[c] == 0 && self.known.bit(c))
            .collect();
        if !fresh.is_empty() {
            let hard = g.players.difficult();
            let mut values = Vec::with_capacity(fresh.len());
            for &c in &fresh {
                if let Some(p) = self.known.center(c % columns, c / columns) {
                    let difficult = hard.iter().any(|poly| point_in_polygon(p, poly));
                    values.push((c, g.ground.plane_at(p), difficult));
                }
            }
            self.fill(&values);
            let mut edges = Vec::new();
            let seen = |i: i64, j: i64| match (usize::try_from(i), usize::try_from(j)) {
                (Ok(i), Ok(j)) => self.known.has(i, j),
                _ => false,
            };
            for e in g.players.edges() {
                pieces_of(e, &seen, &mut edges);
            }
            edges.sort_unstable();
            edges.dedup();
            self.edges = edges;
        }
        if !fresh.is_empty() || g.doors {
            // a secreta revelada muda os números dos muros
            let walls = g.players.walls().iter().enumerate();
            self.walls = walls
                .filter(|(_, w)| self.is_beside(w))
                .filter_map(|(wall, w)| {
                    let (base, top) = w.heights()?;
                    Some(WallHeights {
                        wall,
                        base: (base != i32::MIN).then_some(base),
                        top: (top != i32::MAX).then_some(top),
                    })
                })
                .collect();
        }
    }

    /// Há chão visto encostado no muro, que não é de altura cheia.
    fn is_beside(&self, w: &Wall) -> bool {
        if w.heights().is_none() {
            return false;
        }
        let cell = |cm: i32| usize::try_from(cm.max(0) / CELL_CM).unwrap_or(0);
        let gap = w.thickness() / 2 + CELL_CM;
        let range = |a: i32, b: i32| {
            cell(a.min(b).saturating_sub(gap))..=cell(a.max(b).saturating_add(gap))
        };
        // o centro da célula a até uma célula da face: 2·d <= espessura + 2 células
        let near = i128::from(w.thickness()) + 2 * i128::from(CELL_CM);
        let (columns, rows) = (range(w.a().x(), w.b().x()), range(w.a().y(), w.b().y()));
        rows.into_iter().any(|j| {
            columns.clone().any(|i| {
                self.known.has(i, j)
                    && self.known.center(i, j).is_some_and(|p| {
                        let d2 = dist2_point_segment(p, w.a(), w.b());
                        4 * d2.num() <= near * near * d2.den()
                    })
            })
        })
    }

    /// Põe o que há em cada célula nova, e refaz a ordem canônica dos planos.
    fn fill(&mut self, values: &[(usize, Plane, bool)]) {
        let mut all = Planes::default();
        for &p in &self.planes {
            all.number(p);
        }
        for &(c, plane, hard) in values {
            let n = all.number(plane);
            if let Some(slot) = self.cells.get_mut(c) {
                *slot = 1 + 2 * n + u32::from(hard);
            }
        }
        let mut order: Vec<Option<u32>> = vec![None; all.list.len()];
        self.planes.clear();
        for slot in self.cells.iter_mut().filter(|v| **v > 0) {
            let v = *slot - 1;
            let old = usize::try_from(v / 2).unwrap_or(usize::MAX);
            let (Some(place), Some(&plane)) = (order.get_mut(old), all.list.get(old)) else {
                continue;
            };
            let n = *place.get_or_insert_with(|| {
                self.planes.push(plane);
                u32::try_from(self.planes.len() - 1).unwrap_or(u32::MAX)
            });
            *slot = 1 + 2 * n + v % 2;
        }
    }

    /// O chão visto com as partes lidas, se elas são canônicas.
    pub(super) fn from_parts(
        known: KnownFloor,
        planes: &[Plane],
        runs: &[(usize, u32)],
        edges: Vec<[i32; 4]>,
        walls: Vec<WallHeights>,
    ) -> Option<Self> {
        let cells: Vec<usize> = (0..known.total()).filter(|&c| known.bit(c)).collect();
        let mut out = Self::blank(known);
        out.fill(&spread(&cells, planes, runs)?);
        out.edges = edges;
        out.walls = walls;
        (out.planes == planes && out.runs() == runs && out.in_order()).then_some(out)
    }

    fn in_order(&self) -> bool {
        self.edges.windows(2).all(|w| w[0] < w[1])
            && self.walls.windows(2).all(|w| w[0].wall < w[1].wall)
    }

    /// O que leva este chão ao `new`; `None` se são iguais. O chão só cresce.
    pub(super) fn gain(&self, new: &Self) -> Option<FloorGain> {
        if self == new {
            return None;
        }
        let fresh: Vec<usize> = (0..new.cells.len())
            .filter(|&c| new.known.bit(c) && !self.known.bit(c))
            .collect();
        let mut cells: Vec<(usize, usize)> = Vec::new();
        for &c in &fresh {
            match cells.last_mut() {
                Some((from, n)) if *from + *n == c => *n += 1,
                _ => cells.push((c, 1)),
            }
        }
        let mut planes = Planes::default();
        let values = fresh.iter().filter_map(|&c| {
            let v = new.value(c)?;
            let plane = new.planes.get(usize::try_from(v / 2).ok()?)?;
            Some(2 * planes.number(*plane) + v % 2)
        });
        let runs = runs(values);
        let (at, left) = new.known.rest();
        let is_new = |e: &&[i32; 4]| self.edges.binary_search(e).is_err();
        Some(FloorGain {
            cells,
            planes: planes.list,
            runs,
            edges: new.edges.iter().filter(is_new).copied().collect(),
            walls: (self.walls != new.walls).then(|| new.walls.clone()),
            at,
            left,
        })
    }

    /// Este chão com o que ganhou; `None` se o ganho não casa com ele, ou não muda nada.
    pub(super) fn grown(&self, gain: &FloorGain) -> Option<Self> {
        let mut known = self.known.clone();
        let mut cells = Vec::new();
        for &(from, n) in &gain.cells {
            for c in from..from.checked_add(n)? {
                if c >= known.total() || known.bit(c) {
                    return None;
                }
                known.set(c);
                cells.push(c);
            }
        }
        let known =
            KnownFloor::from_parts(known.sides(), known.bits().to_vec(), gain.at, gain.left)?;
        let mut out = Self {
            known,
            ..self.clone()
        };
        if !cells.is_empty() {
            out.fill(&spread(&cells, &gain.planes, &gain.runs)?);
        }
        out.edges.extend(&gain.edges);
        out.edges.sort_unstable();
        if let Some(walls) = &gain.walls {
            out.walls.clone_from(walls);
        }
        // o ganho tem uma forma só: o que se calcula das duas pontas
        (out.in_order() && self.gain(&out).as_ref() == Some(gain)).then_some(out)
    }

    /// Os bytes no hash da vista: os lados (`i32`), onde a passada parou e quanto falta (`u32`), os bits, e as quatro
    /// listas, cada uma com a contagem (`u32`) na frente: os planos (quatro `i64`), as faixas (quantas e o que há,
    /// `u32`), as beiras (quatro `i32`) e os muros (o número em `u32`; a base e o topo em `i32`, os extremos do
    /// tipo sem eles).
    pub(super) fn write(&self, c: &mut Canonical) {
        let len = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let (width, height) = self.known.sides();
        let (at, left) = self.known.rest();
        c.i32(width).i32(height).u32(len(at)).u32(len(left));
        for &b in self.known.bits() {
            c.u8(b);
        }
        c.u32(len(self.planes.len()));
        for p in &self.planes {
            for v in [p.a, p.b, p.c, p.d] {
                c.u64(u64::from_le_bytes(v.to_le_bytes()));
            }
        }
        let runs = self.runs();
        c.u32(len(runs.len()));
        for (n, v) in runs {
            c.u32(len(n)).u32(v);
        }
        c.u32(len(self.edges.len()));
        for v in self.edges.iter().flatten() {
            c.i32(*v);
        }
        c.u32(len(self.walls.len()));
        for w in &self.walls {
            c.u32(len(w.wall))
                .i32(w.base.unwrap_or(i32::MIN))
                .i32(w.top.unwrap_or(i32::MAX));
        }
    }
}

/// O que há em cada célula de `cells`, das faixas `runs`; `None` se a conta não fecha.
fn spread(
    cells: &[usize],
    planes: &[Plane],
    runs: &[(usize, u32)],
) -> Option<Vec<(usize, Plane, bool)>> {
    let mut left = cells.iter();
    let mut out = Vec::with_capacity(cells.len());
    for &(n, v) in runs {
        let plane = *planes.get(usize::try_from(v / 2).ok()?)?;
        for _ in 0..n {
            out.push((*left.next()?, plane, v % 2 == 1));
        }
    }
    (left.next().is_none() && planes.iter().all(|p| p.is_reduced())).then_some(out)
}
