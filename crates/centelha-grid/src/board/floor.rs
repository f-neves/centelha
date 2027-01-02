//! O chão na vista: o que o grupo já viu do chão ([`KnownFloor`]), com o que há em cada célula vista.
//!
//! No combate que nasce com ele, o mapa dos jogadores vai sem o chão ([`Map::without_floor`]), e tudo o que diz uma
//! altura chega por aqui, só do que já se viu:
//! - em cada célula, o plano do chão no centro dela ([`Plane`]), se o terreno é difícil, e a altura do teto sobre ela, se há;
//! - das beiras, o pedaço dentro das células vistas;
//! - do muro que não é de altura cheia, a base e o topo, depois que o grupo vê o chão encostado nele.
//!
//! **O sigilo.** Tudo sai do mapa e das células vistas, e de mais nada: dois mapas iguais nelas dão o mesmo chão, byte
//! a byte. A lista dos planos vai na ordem em que aparecem nas células vistas, e não na das regiões; as faixas só se
//! partem onde o chão visto muda, e contam só células vistas. A passada que não acabou só continua quando o Tick
//! mudou, uma porta mudou ou alguém do grupo à vista se mexeu: se continuasse em qualquer intenção, um gesto
//! escondido do Mestre mandaria um lote. O aliado escondido não ensina chão: a memória diria que ele existe.
//!
//! O chão visto só cresce, também no desfazer: o que o grupo viu, viu. A passada para quando o texto
//! do que já se viu chega a [`FLOOR_BYTES`], porque a vista que não cabe no servidor travaria o combate. O resto fica
//! escuro, e só o chão encostado nas peças segue entrando.

use std::collections::BTreeMap;

use crate::geometry::{Point, dist2_point_segment, point_in_polygon};
use crate::ground::{Ground, Plane};
use crate::hash::Canonical;
use crate::known::{CELL_CM, FloorEye, KnownFloor, TOUCH_CM};
use crate::map::Map;
use crate::path::Wall;
use crate::sight::Sight;

/// O limite de trabalho de uma passada da vista ([`KnownFloor::look`]).
pub const FLOOR_WORK: u64 = 2_000_000;

/// Com quantos bytes de texto do chão já visto a passada para, e só entra o chão encostado nas peças. O maior mapa todo
/// visto, sem muita variação, gasta perto de 300 KB: só um mapa enorme e todo picado chega aqui.
pub const FLOOR_BYTES: usize = 1024 * 1024;

/// O maior texto do chão na vista, em bytes: o que o faria passar daqui não entra. A diferença para [`FLOOR_BYTES`] é a
/// folga da última passada e a reserva do chão encostado nas peças; o resto da vista fica com o que sobra do teto dela
/// (`wire::MAX_VIEW_BYTES`).
pub const FLOOR_BYTES_MAX: usize = 3 * 1024 * 1024;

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
    cells: Box<[u32]>,
    /// O teto sobre cada célula vista. Vazia enquanto não se viu nenhum: o combate sem teto não muda.
    ceilings: Box<[Option<i32>]>,
    /// Os pedaços das beiras, em ordem de coordenada.
    edges: Vec<[i32; 4]>,
    /// As alturas dos muros, em ordem de muro.
    walls: Vec<WallHeights>,
}

/// Quantas células seguidas têm o teto nesta altura, em cm absolutos; `None`, sem teto.
pub type CeilingRun = (usize, Option<i32>);

/// O que o chão ganhou de uma vista para a outra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloorGain {
    /// As células novas, em trechos `(primeira, quantas)`.
    pub cells: Vec<(usize, usize)>,
    /// Os planos delas, na ordem em que aparecem.
    pub planes: Vec<Plane>,
    /// O que há nelas, em faixas `(quantas, o dobro do plano mais o terreno difícil)`.
    pub runs: Vec<(usize, u32)>,
    /// O teto sobre elas, em faixas `(quantas, a altura)`. Vazia se nenhuma tem teto.
    pub ceilings: Vec<CeilingRun>,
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

/// Quantos bytes o número gasta numa lista, com a vírgula.
fn digits(n: i64) -> usize {
    let mut left = n.unsigned_abs() / 10;
    let mut count = 2 + usize::from(n < 0);
    while left > 0 {
        left /= 10;
        count += 1;
    }
    count
}

/// Junta os valores iguais seguidos em faixas.
fn runs<T: PartialEq>(values: impl Iterator<Item = T>) -> Vec<(usize, T)> {
    let mut out: Vec<(usize, T)> = Vec::new();
    for v in values {
        match out.last_mut() {
            Some((n, last)) if *last == v => *n += 1,
            _ => out.push((1, v)),
        }
    }
    out
}

/// Os valores das faixas `runs`, um a um; `None` se elas não somam `count`, se há uma vazia ou se duas seguidas são iguais.
fn unroll<T: PartialEq + Copy>(runs: &[(usize, T)], count: usize) -> Option<Vec<T>> {
    let mut out = Vec::with_capacity(count);
    for &(n, v) in runs {
        if n == 0 || n > count - out.len() || out.last() == Some(&v) {
            return None;
        }
        out.resize(out.len() + n, v);
    }
    (out.len() == count).then_some(out)
}

/// As faixas do teto; vazia se nenhuma célula tem um.
fn ceiling_runs(values: impl Iterator<Item = Option<i32>>) -> Vec<CeilingRun> {
    let mut all = runs(values);
    if all.iter().all(|r| r.1.is_none()) {
        all.clear();
    }
    all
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

/// O mapa inteiro em retângulos de células iguais, com o que há nelas (`None` na não vista): o trecho de uma linha que se repete nas linhas de
/// baixo é um só.
fn blocks<T: PartialEq + Copy>(
    known: &KnownFloor,
    value: impl Fn(usize) -> Option<T>,
) -> Vec<([i32; 4], Option<T>)> {
    let (columns, rows) = (known.columns(), known.rows());
    let (width, height) = known.sides();
    let cm = |cells: usize, side: i32| {
        let v = i32::try_from(cells).unwrap_or(i32::MAX);
        v.saturating_mul(CELL_CM).min(side)
    };
    let mut done: Vec<([usize; 4], Option<T>)> = Vec::new();
    // os que a linha de cima ainda pode esticar, em ordem de coluna
    let mut open: Vec<([usize; 4], Option<T>)> = Vec::new();
    for j in 0..rows {
        let line: Vec<Option<T>> = (j * columns..(j + 1) * columns).map(&value).collect();
        let mut now = Vec::new();
        let mut i = 0;
        for run in line.chunk_by(|a, b| a == b) {
            let (from, to) = (i, i + run.len());
            i = to;
            let Some(&v) = run.first() else {
                continue;
            };
            let above = open.binary_search_by_key(&from, |(s, _)| s[0]);
            match above.ok().and_then(|k| open.get_mut(k)) {
                Some((s, w)) if s[2] == to && *w == v => {
                    s[3] = j + 1;
                    now.push((*s, v));
                    // já está na linha nova: não fecha
                    s[3] = 0;
                }
                _ => now.push(([from, j, to, j + 1], v)),
            }
        }
        done.extend(open.drain(..).filter(|(s, _)| s[3] > 0));
        open = now;
    }
    done.extend(open);
    done.sort_unstable_by_key(|(s, _)| (s[1], s[0]));
    let sides = |[i0, j0, i1, j1]: [usize; 4]| {
        [cm(i0, width), cm(j0, height), cm(i1, width), cm(j1, height)]
    };
    done.into_iter().map(|(s, v)| (sides(s), v)).collect()
}

impl SeenFloor {
    /// Nada visto, no mapa dos jogadores `players`.
    pub fn new(players: &Map) -> Self {
        Self::blank(KnownFloor::new(players.width(), players.height()))
    }

    fn blank(known: KnownFloor) -> Self {
        Self {
            cells: vec![0; known.total()].into_boxed_slice(),
            known,
            planes: Vec::new(),
            ceilings: Box::default(),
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
        self.patch(self.value(j * self.known.columns() + i)?)
    }

    /// A altura do teto sobre a célula da coluna `i` e da linha `j`; `None` na não vista e na que não tem teto.
    pub fn ceiling(&self, i: usize, j: usize) -> Option<i32> {
        if !self.known.has(i, j) {
            return None;
        }
        self.over(j * self.known.columns() + i)
    }

    fn over(&self, cell: usize) -> Option<i32> {
        self.ceilings.get(cell).copied().flatten()
    }

    /// O chão visto em retângulos `[x0, y0, x1, y1]`, em cm, cada um com o plano dele e se o terreno é difícil.
    pub fn patches(&self) -> Vec<([i32; 4], Plane, bool)> {
        let blocks = blocks(&self.known, |c| self.value(c)).into_iter();
        let patch = |(sides, v)| self.patch(v?).map(|(plane, hard)| (sides, plane, hard));
        blocks.filter_map(patch).collect()
    }

    /// Os mesmos retângulos, partidos também onde o teto muda, com a altura dele.
    pub(crate) fn rooms(&self) -> Vec<([i32; 4], Plane, bool, Option<i32>)> {
        let value = |c| self.value(c).map(|v| (v, self.over(c)));
        let room = |(sides, v): (_, Option<(u32, Option<i32>)>)| {
            let (v, ceiling) = v?;
            let (plane, hard) = self.patch(v)?;
            Some((sides, plane, hard, ceiling))
        };
        let blocks = blocks(&self.known, value).into_iter();
        blocks.filter_map(room).collect()
    }

    /// O plano e o terreno difícil do valor `v` de uma célula vista.
    fn patch(&self, v: u32) -> Option<(Plane, bool)> {
        let plane = self.planes.get(usize::try_from(v / 2).ok()?)?;
        Some((*plane, v % 2 == 1))
    }

    /// O que falta ver, nos mesmos retângulos.
    pub fn unseen(&self) -> Vec<[i32; 4]> {
        let blocks = blocks(&self.known, |c| self.value(c)).into_iter();
        blocks.filter(|b| b.1.is_none()).map(|b| b.0).collect()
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

    /// O teto sobre as células vistas, em ordem, em faixas (veja [`FloorGain::ceilings`]).
    pub(super) fn ceiling_runs(&self) -> Vec<CeilingRun> {
        if self.ceilings.is_empty() {
            return Vec::new();
        }
        ceiling_runs(self.seen_cells().into_iter().map(|c| self.over(c)))
    }

    fn value(&self, cell: usize) -> Option<u32> {
        self.cells.get(cell)?.checked_sub(1)
    }

    /// O tamanho do texto deste chão na vista, com até umas centenas de bytes a mais.
    pub fn weight(&self) -> usize {
        // os nomes dos campos, os lados e o ponto em que a passada parou
        let mut sum = 200 + self.known.bits().len().div_ceil(3) * 4;
        for p in &self.planes {
            sum += 2 + [p.a, p.b, p.c, p.d].map(digits).iter().sum::<usize>();
        }
        let wide = |n: usize| digits(i64::try_from(n).unwrap_or(i64::MAX));
        for (n, v) in self.runs() {
            sum += wide(n) + digits(i64::from(v));
        }
        let height = |z: Option<i32>| z.map_or(5, |z| digits(i64::from(z)));
        for (n, z) in self.ceiling_runs() {
            sum += wide(n) + height(z);
        }
        for e in &self.edges {
            sum += 2 + e.iter().map(|&v| digits(i64::from(v))).sum::<usize>();
        }
        for w in &self.walls {
            sum += 2 + wide(w.wall) + height(w.base) + height(w.top);
        }
        sum
    }

    /// O chão aprende o que há para ver agora, com os tetos `stop` ([`FLOOR_BYTES`]) e `most` ([`FLOOR_BYTES_MAX`]). O que
    /// para a passada é só o que já se viu.
    pub(super) fn learn(&mut self, g: &Glance<'_>, limit: u64, (stop, most): (usize, usize)) {
        let before = self.clone();
        let looks = g.tick || g.doors || g.eyes.iter().any(|e| e.moved);
        if looks && self.weight() < stop {
            self.known.look(g.ground, g.sight, g.eyes, g.doors, limit);
            self.stand_and_fill(g);
            if self.weight() <= most {
                return;
            }
            self.clone_from(&before);
        }
        self.stand_and_fill(g);
        if self.weight() > most {
            *self = before;
            if g.doors {
                self.set_walls(g.players);
            }
        }
    }

    /// O chão encostado nas peças, e o que há em cada célula nova.
    fn stand_and_fill(&mut self, g: &Glance<'_>) {
        for e in g.eyes.iter().filter(|e| e.moved || g.doors) {
            let reach = e.viewer.radius.saturating_add(TOUCH_CM);
            self.known.stand(g.sight, e.viewer.pos, reach);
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
            let hard = self.difficult(g.players, &fresh);
            let mut values = Vec::with_capacity(fresh.len());
            for &c in &fresh {
                if let Some(p) = self.known.center(c % columns, c / columns) {
                    values.push((c, g.ground.plane_at(p), hard[c]));
                }
            }
            self.fill(&values);
            self.raise(&fresh, &self.over_fresh(g.players, &fresh));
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
            self.set_walls(g.players);
        }
    }

    /// As células `fresh` com o centro em terreno difícil.
    fn difficult(&self, players: &Map, fresh: &[usize]) -> Vec<bool> {
        // falta conferir: a que já se sabe difícil sai
        let mut open = self.marked(fresh);
        let mut hard = vec![false; self.cells.len()];
        for poly in players.difficult() {
            for c in self.inside(&open, &poly) {
                (open[c], hard[c]) = (false, true);
            }
        }
        hard
    }

    /// A altura do teto no centro das células `fresh`, em ordem: a da última região com teto, como em [`Map::ceiling_at`].
    fn over_fresh(&self, players: &Map, fresh: &[usize]) -> Vec<Option<i32>> {
        if !players.has_ceiling() {
            return vec![None; fresh.len()];
        }
        let mut open = self.marked(fresh);
        let mut over = vec![None; self.cells.len()];
        for r in players.regions().iter().rev() {
            let Some(z) = r.ceiling() else {
                continue;
            };
            for c in self.inside(&open, r.points()) {
                (open[c], over[c]) = (false, Some(z));
            }
        }
        fresh.iter().map(|&c| over[c]).collect()
    }

    /// Um sim em cada célula de `fresh`.
    fn marked(&self, fresh: &[usize]) -> Vec<bool> {
        let mut open = vec![false; self.cells.len()];
        for &c in fresh {
            open[c] = true;
        }
        open
    }

    /// As células de `open` com o centro no polígono. Só olha as da caixa dele: com muitas regiões, cada célula olhar todas custa
    /// demais.
    fn inside(&self, open: &[bool], poly: &[Point]) -> Vec<usize> {
        let columns = self.known.columns();
        let range = |of: fn(&Point) -> i32| {
            let cell = |cm: i32| usize::try_from(cm.max(0) / CELL_CM).unwrap_or(0);
            let (low, high) = (poly.iter().map(of).min(), poly.iter().map(of).max());
            cell(low.unwrap_or(0))..cell(high.unwrap_or(0)) + 1
        };
        let across = range(|p| p.x());
        let mut out = Vec::new();
        for j in range(|p| p.y()) {
            for i in across.start..across.end.min(columns) {
                let c = j * columns + i;
                let center = || self.known.center(i, j);
                if open.get(c).is_some_and(|&o| o)
                    && center().is_some_and(|p| point_in_polygon(p, poly))
                {
                    out.push(c);
                }
            }
        }
        out
    }

    /// Põe o teto `over` sobre as células novas `fresh`.
    fn raise(&mut self, fresh: &[usize], over: &[Option<i32>]) {
        if self.ceilings.is_empty() {
            if over.iter().all(Option::is_none) {
                return;
            }
            self.ceilings = vec![None; self.cells.len()].into_boxed_slice();
        }
        for (&c, &z) in fresh.iter().zip(over) {
            if let Some(slot) = self.ceilings.get_mut(c) {
                *slot = z;
            }
        }
    }

    /// As alturas dos muros com chão visto encostado.
    fn set_walls(&mut self, players: &Map) {
        let walls = players.walls().iter().enumerate();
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
        (runs, over): (&[(usize, u32)], &[CeilingRun]),
        edges: Vec<[i32; 4]>,
        walls: Vec<WallHeights>,
    ) -> Option<Self> {
        // a ordem canônica se confere nas faixas, sem refazer a conta de cada célula
        let mut named = 0;
        for (k, &(n, v)) in runs.iter().enumerate() {
            let plane = usize::try_from(v / 2).ok()?;
            let again = k > 0 && runs.get(k - 1).is_some_and(|r| r.1 == v);
            if n == 0 || again || plane > named {
                return None;
            }
            named += usize::from(plane == named);
        }
        let mut once = Planes::default();
        for &p in planes {
            once.number(p);
        }
        if named != planes.len() || once.list != planes || !planes.iter().all(|p| p.is_reduced()) {
            return None;
        }
        let mut cells = vec![0; known.total()].into_boxed_slice();
        let mut runs = runs.iter();
        let (mut left, mut value) = (0, 0);
        for (c, slot) in cells.iter_mut().enumerate() {
            if !known.bit(c) {
                continue;
            }
            if left == 0 {
                let &(n, v) = runs.next()?;
                (left, value) = (n, v + 1);
            }
            left -= 1;
            *slot = value;
        }
        let mut out = Self {
            known,
            planes: planes.to_vec(),
            cells,
            ceilings: Box::default(),
            edges,
            walls,
        };
        if !over.is_empty() {
            let seen = out.seen_cells();
            out.raise(&seen, &unroll(over, seen.len())?);
            // a lista sem teto nenhum não se escreve
            if out.ceilings.is_empty() {
                return None;
            }
        }
        (left == 0 && runs.next().is_none() && out.in_order()).then_some(out)
    }

    /// As células vistas, em ordem.
    fn seen_cells(&self) -> Vec<usize> {
        let all = 0..self.cells.len();
        all.filter(|&c| self.known.bit(c)).collect()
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
            ceilings: ceiling_runs(fresh.iter().map(|&c| new.over(c))),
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
        if !gain.ceilings.is_empty() {
            out.raise(&cells, &unroll(&gain.ceilings, cells.len())?);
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

    /// Os bytes do teto no hash da vista, depois de todo o resto e só quando se viu algum: a marca 4, quantas faixas (`u32`), e de cada
    /// uma quantas células (`u32`) e a altura (`i32`, o menor do tipo sem teto).
    pub(super) fn write_ceilings(&self, c: &mut Canonical) {
        let len = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let runs = self.ceiling_runs();
        if runs.is_empty() {
            return;
        }
        c.u8(4).u32(len(runs.len()));
        for (n, z) in runs {
            c.u32(len(n)).i32(z.unwrap_or(i32::MIN));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sight::Viewer;
    use crate::stance::Stance;

    const STRIPES: &str = r#"{"version":4,"nome":"m","fonte":"m","licenca":"m","largura":1000,"altura":1000,"regioes":[
        {"tipo":"terreno-dificil","pontos":[[100,0],[125,0],[125,1000],[100,1000]]},
        {"tipo":"terreno-dificil","pontos":[[300,0],[320,0],[320,1000],[300,1000]]}],"beiras":[],
        "muros":[{"de":[900,0],"ate":[900,100],"espessura":10,"tapa":true},{"de":[900,200],"ate":[900,300],"espessura":10,"tapa":true},
        {"de":[900,100],"ate":[900,200],"espessura":10,"tipo":"porta","estado":"fechada","secreta":true,"quem_abre":"todos"},
        {"de":[700,300],"ate":[760,300],"espessura":10,"tapa":true,"base":-20,"topo":60}]}"#;

    /// A leitura célula a célula, que refaz a ordem canônica e a compara: a conta de que a [`SeenFloor::from_parts`] é o atalho.
    fn cell_by_cell(
        known: KnownFloor,
        planes: &[Plane],
        runs: &[(usize, u32)],
    ) -> Option<SeenFloor> {
        let cells: Vec<usize> = (0..known.total()).filter(|&c| known.bit(c)).collect();
        let mut out = SeenFloor::blank(known);
        out.fill(&spread(&cells, planes, runs)?);
        (out.planes == planes && out.runs() == runs).then_some(out)
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(4000))]
        /// Partes canônicas ou não, a leitura aceita as mesmas que a conta célula a célula, e dá o mesmo chão.
        #[test]
        fn the_short_reading_is_the_long_one(
            bits in proptest::collection::vec(0..10_u8, 12),
            heights in proptest::collection::vec((0..4_i64, 1..3_i64), 0..4),
            runs in proptest::collection::vec((0..5_usize, 0..8_u32), 0..6),
            fits in 0..10_u8,
        ) {
            let mut known = KnownFloor::new(100, 75);
            let mut seen = 0;
            for (c, _) in bits.iter().enumerate().filter(|(_, b)| **b < 7) {
                known.set(c);
                seen += 1;
            }
            let planes: Vec<Plane> = heights.iter().map(|&(c, d)| Plane { a: 0, b: 0, c, d }).collect();
            let mut runs = runs;
            // sem o acerto, quase nenhum sorteio fecharia a conta das células
            if fits < 7 {
                let mut left = seen;
                runs.retain_mut(|r| {
                    r.0 = r.0.min(left);
                    left -= r.0;
                    r.0 > 0
                });
                if let Some(last) = runs.last_mut() {
                    last.0 += left;
                }
            }
            let short = SeenFloor::from_parts(known.clone(), &planes, (&runs, &[]), Vec::new(), Vec::new());
            proptest::prop_assert_eq!(short, cell_by_cell(known, &planes, &runs));
        }
    }

    /// O motivo, os planos, as faixas, e se a leitura aceita.
    type Case<'a> = (&'a str, &'a [Plane], &'a [(usize, u32)], bool);

    /// O que o sorteio de cima quase não acerta: cada motivo da recusa, sozinho, ao lado das partes boas.
    #[test]
    fn each_part_out_of_order_is_refused() {
        let flat = |c| Plane {
            a: 0,
            b: 0,
            c,
            d: 1,
        };
        let mut known = KnownFloor::new(100, 75);
        for c in [0, 1, 2, 5, 6, 11] {
            known.set(c);
        }
        let good: &[(usize, u32)] = &[(2, 0), (1, 1), (2, 2), (1, 0)];
        let cases: [Case<'_>; 10] = [
            ("as boas", &[flat(0), flat(9)], good, true),
            (
                "faixa vazia",
                &[flat(0), flat(9)],
                &[(2, 0), (0, 1), (4, 2)],
                false,
            ),
            ("vizinhas iguais", &[flat(0)], &[(2, 0), (4, 0)], false),
            (
                "plano fora de ordem",
                &[flat(0), flat(9)],
                &[(3, 2), (3, 0)],
                false,
            ),
            ("plano que não há", &[flat(0)], &[(3, 0), (3, 2)], false),
            ("plano sem célula", &[flat(0), flat(9)], &[(6, 0)], false),
            (
                "plano repetido",
                &[flat(9), flat(9)],
                &[(3, 0), (3, 2)],
                false,
            ),
            (
                "plano não reduzido",
                &[Plane {
                    a: 0,
                    b: 0,
                    c: 4,
                    d: 2,
                }],
                &[(6, 0)],
                false,
            ),
            ("célula sobrando", &[flat(0)], &[(5, 0)], false),
            ("faixa sobrando", &[flat(0)], &[(6, 0), (1, 1)], false),
        ];
        for (why, planes, runs, reads) in cases {
            let read =
                SeenFloor::from_parts(known.clone(), planes, (runs, &[]), Vec::new(), Vec::new());
            assert_eq!(read.is_some(), reads, "{why}");
            assert_eq!(read, cell_by_cell(known.clone(), planes, runs), "{why}");
        }
        let long =
            SeenFloor::from_parts(known, &[flat(0)], (&[(7, 0)], &[]), Vec::new(), Vec::new());
        assert_eq!(long, None, "faixa mais longa que o visto");
    }

    /// O chão que não cabe não entra, e a passada não anda; as alturas dos muros seguem os números novos mesmo assim.
    #[test]
    fn what_does_not_fit_stays_dark() -> Result<(), Box<dyn std::error::Error>> {
        let map = Map::from_json(STRIPES)?;
        let (ground, sight) = (map.ground(), Sight::new(&[]));
        let eye = FloorEye {
            viewer: Viewer {
                pos: Point::new(500, 500)?,
                radius: 25,
                foot: 0,
                height: 170,
                stance: Stance::Upright,
            },
            moved: true,
        };
        let look = |f: &mut SeenFloor, players: &Map, doors: bool, room: (usize, usize)| {
            let glance = Glance {
                players,
                ground: &ground,
                sight: &sight,
                eyes: &[eye],
                others: &[],
                doors,
                tick: true,
            };
            f.learn(&glance, FLOOR_WORK, room);
        };
        let hidden = crate::door::Doors::new(&map).players_map(&map).0;
        let mut all = SeenFloor::new(&hidden);
        let free = (usize::MAX, usize::MAX);
        look(&mut all, &hidden, false, free);
        assert_eq!(all.known.count(), 1600);
        // duas faixas de uma célula em cada linha
        assert!(all.runs().len() > 40);
        assert_eq!(all.cell(12, 7), Some((Plane::flat(0), true)));

        // já no teto: só o chão encostado na peça
        let blank = SeenFloor::new(&hidden);
        let mut beside = blank.clone();
        look(&mut beside, &hidden, false, (0, usize::MAX));
        assert!((1..60).contains(&beside.known.count()) && beside.known.has(20, 20));
        // a última passada pode passar de onde ela para, e não do teto
        let mut last = blank.clone();
        look(
            &mut last,
            &hidden,
            false,
            (blank.weight() + 1, all.weight()),
        );
        assert_eq!(last, all);
        let mut over = blank.clone();
        look(&mut over, &hidden, false, (usize::MAX, all.weight() - 1));
        assert_eq!(over, beside);
        let mut none = blank.clone();
        look(&mut none, &hidden, false, (usize::MAX, beside.weight() - 1));
        assert_eq!(none, blank);

        // sem espaço, e com os números dos muros de outro mapa
        let mut kept = all.clone();
        look(&mut kept, &map, true, (0, 0));
        assert_eq!(kept.cells, all.cells);
        let height = |f: &SeenFloor, m: &Map| {
            let w = f.walls.first().map(|w| w.wall);
            w.and_then(|w| m.walls().get(w)?.heights())
        };
        assert_eq!(height(&kept, &map), Some((-20, 60)));
        Ok(())
    }
}
