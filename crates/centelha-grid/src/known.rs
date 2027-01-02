//! O chão que o grupo já viu: um bit por célula de 25 cm do mapa dos jogadores.
//!
//! A célula entra quando um olho do grupo vê o chão no centro dela ([`Sight::clear_with_height`], com o raio até
//! [`Ground::surface_ceil`]), e não sai mais. Uma célula maior passaria por cima de muro e de divisa de nível. O
//! chão encostado na peça ([`TOUCH_CM`] além da base, sem muro no meio) entra sem a conta do chão: quem para na
//! beira de um poço não vê o fundo logo abaixo, porque a própria beira tapa, e ficaria sem saber se pode descer.
//!
//! **O limite.** Conferir o mapa inteiro com muitos olhos custa segundos. Cada passada ([`KnownFloor::look`]) tem um
//! limite de trabalho, e o que faltou fica para a seguinte, a partir da célula em que esta parou, em ordem de célula
//! e dando a volta no mapa. Antes da volta, até metade do limite vai para o chão a até [`NEAR_CM`] de quem confere: num mapa
//! grande a volta leva muitos Ticks, e a sala em que o grupo entrou não pode esperar por ela. O chão encostado nas peças
//! que se mexeram não entra no limite: nunca falta.
//!
//! **O sigilo.** O ponto em que a passada para vai na memória, então ele não pode contar o que há no chão não
//! visto. O trabalho de uma célula sai só da distância dos olhos até ela. Conta todos os olhos, mesmo quando o
//! primeiro já a viu, e conta de novo na volta a que entrou pelo chão de perto: as respostas da visão nunca entram na
//! conta.
//!
//! A mesma memória com os mesmos olhos dá sempre a mesma memória, para o desfazer e o refazer.

use crate::geometry::Point;
use crate::ground::Ground;
use crate::sight::{Eye, Sight, Viewer};

/// O lado da célula, em cm.
pub const CELL_CM: i32 = 25;

/// Até quantos cm além da base o chão conta como encostado na peça.
pub const TOUCH_CM: i32 = 50;

/// Até onde o chão em volta do olho passa na frente da volta, em cm.
pub const NEAR_CM: i32 = 1000;

/// O trabalho de conferir uma célula com um olho: 1, mais 1 a cada tantos cm (o lado da grade da visão).
const WORK_STEP_CM: i32 = 200;

/// Um olho do grupo na passada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FloorEye {
    /// A peça, com o pé no chão dela.
    pub viewer: Viewer,
    /// Mexeu-se desde a passada anterior, ou acabou de entrar.
    pub moved: bool,
}

/// Até quantas células se procura o chão visto mais perto de um ponto: 6 m.
const NEAR_CELLS: usize = 24;

/// Até quantos olhos a passada monta o índice dos muros de cada um.
const INDEXED_EYES: usize = 64;

/// O chão conhecido do grupo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFloor {
    width: i32,
    height: i32,
    /// Um bit por célula, linha a linha, do bit baixo para o alto.
    bits: Box<[u8]>,
    /// A célula em que a próxima passada começa.
    at: usize,
    /// Quantas células faltam para a volta acabar; 0 é tudo conferido.
    left: usize,
}

/// Quantas células cobrem `cm`.
fn cells(cm: i32) -> usize {
    usize::try_from(cm.max(0).saturating_add(CELL_CM - 1) / CELL_CM).unwrap_or(0)
}

/// O centro da célula `i` num lado de `side` cm. A última célula pode sobrar do mapa: o centro fica dentro dele.
fn middle(i: usize, side: i32) -> i32 {
    let i = i32::try_from(i).unwrap_or(i32::MAX);
    i.saturating_mul(CELL_CM)
        .saturating_add(CELL_CM / 2)
        .min(side)
}

/// O trabalho de conferir o ponto `to` com o olho em `eye`.
fn work(eye: Point, to: Point) -> u64 {
    u64::from(1 + apart(eye, to) / WORK_STEP_CM.unsigned_abs())
}

/// A distância no eixo em que os pontos estão mais longe.
fn apart(a: Point, b: Point) -> u32 {
    a.x().abs_diff(b.x()).max(a.y().abs_diff(b.y()))
}

/// As células a até `reach` cm de `from`, num lado de `count` células.
fn around(from: i32, reach: i32, count: usize) -> std::ops::Range<usize> {
    let cell = |cm: i32| usize::try_from(cm.max(0) / CELL_CM).unwrap_or(0);
    cell(from.saturating_sub(reach))..(cell(from.saturating_add(reach)) + 1).min(count)
}

/// Se o bit da célula está ligado.
fn bit(bits: &[u8], cell: usize) -> bool {
    bits.get(cell / 8).is_some_and(|b| b >> (cell % 8) & 1 == 1)
}

/// O que uma passada usa e quanto ela já gastou.
struct Pass<'a> {
    ground: &'a Ground,
    sight: &'a Sight,
    /// Cada olho, com o índice dos muros que tapam a vista dele, se há.
    eyes: Vec<(Viewer, Option<Eye>)>,
    /// O que já se tinha visto antes dela.
    before: Box<[u8]>,
    spent: u64,
}

/// Se o olho vê o chão em `to`.
fn sees(ground: &Ground, sight: &Sight, v: Viewer, to: Point, z: i32) -> bool {
    let (at, eye) = v.eye(None);
    sight.clear_with_height(Some(ground), at, eye, to, z)
}

impl KnownFloor {
    /// Nada conhecido, num mapa de `width` por `height` cm.
    pub fn new(width: i32, height: i32) -> Self {
        let bytes = (cells(width) * cells(height)).div_ceil(8);
        Self {
            width,
            height,
            bits: vec![0; bytes].into_boxed_slice(),
            at: 0,
            left: 0,
        }
    }

    /// A memória com as partes já prontas, se elas casam: os bits do tamanho do mapa, sem bit fora dele, a célula
    /// `at` dentro dele e `left` até uma volta.
    pub(crate) fn from_parts(
        (width, height): (i32, i32),
        bits: Vec<u8>,
        at: usize,
        left: usize,
    ) -> Option<Self> {
        let k = Self {
            width,
            height,
            bits: bits.into_boxed_slice(),
            at,
            left,
        };
        let total = k.total();
        let size = k.bits.len() == total.div_ceil(8) && at < total && left <= total;
        (size && (total..k.bits.len() * 8).all(|c| !k.bit(c))).then_some(k)
    }

    /// Os lados do mapa, em cm.
    pub fn sides(&self) -> (i32, i32) {
        (self.width, self.height)
    }

    /// Um bit por célula, linha a linha, do bit baixo para o alto.
    pub(crate) fn bits(&self) -> &[u8] {
        &self.bits
    }

    /// Onde a próxima passada começa, e quantas células faltam para a volta acabar.
    pub(crate) fn rest(&self) -> (usize, usize) {
        (self.at, self.left)
    }

    /// O número de células.
    pub(crate) fn total(&self) -> usize {
        self.columns() * self.rows()
    }

    /// Quantas células tem a linha.
    pub fn columns(&self) -> usize {
        cells(self.width)
    }

    /// Quantas linhas há.
    pub fn rows(&self) -> usize {
        cells(self.height)
    }

    /// Se a célula da coluna `i` e da linha `j` já foi vista; fora do mapa, não.
    pub fn has(&self, i: usize, j: usize) -> bool {
        i < self.columns() && j < self.rows() && self.bit(j * self.columns() + i)
    }

    /// Quantas células já foram vistas.
    pub fn count(&self) -> usize {
        let ones = self.bits.iter().map(|b| b.count_ones());
        usize::try_from(ones.sum::<u32>()).unwrap_or(usize::MAX)
    }

    /// Não sobrou célula para a passada seguinte.
    pub fn is_settled(&self) -> bool {
        self.left == 0
    }

    /// O caminho por `points` passa por chão que o grupo ainda não viu.
    pub fn misses(&self, points: &[Point]) -> bool {
        points.windows(2).any(|w| {
            let [a, b] = w else { return false };
            let (dx, dy) = (
                i64::from(b.x()) - i64::from(a.x()),
                i64::from(b.y()) - i64::from(a.y()),
            );
            // de meia em meia célula
            let steps = (dx.abs().max(dy.abs()) / 12).max(1);
            (0..=steps).any(|k| {
                let on = |from: i32, d: i64| {
                    i32::try_from(i64::from(from) + d * k / steps).unwrap_or(from)
                };
                Point::new(on(a.x(), dx), on(a.y(), dy)).is_ok_and(|p| !self.has_point(p))
            })
        })
    }

    /// Se o grupo já viu a célula do ponto.
    pub fn has_point(&self, at: Point) -> bool {
        let cell = |cm: i32| usize::try_from(cm / CELL_CM).unwrap_or(usize::MAX);
        // o ponto na beira de fora do mapa é da última célula
        let (i, j) = (cell(at.x()), cell(at.y()));
        self.has(
            i.min(self.columns().saturating_sub(1)),
            j.min(self.rows().saturating_sub(1)),
        )
    }

    /// O ponto ([`KnownFloor::center`]) da célula vista mais perto de `at`, a até [`NEAR_CELLS`] células; no empate, a da linha e da
    /// coluna menores.
    pub(crate) fn nearest(&self, at: Point) -> Option<Point> {
        let cell = |cm: i32| usize::try_from(cm / CELL_CM).unwrap_or(0);
        let across = |n: usize| n.saturating_sub(NEAR_CELLS)..=n + NEAR_CELLS;
        let far = |p: &Point| {
            let (dx, dy) = (i64::from(p.x() - at.x()), i64::from(p.y() - at.y()));
            dx * dx + dy * dy
        };
        across(cell(at.y()))
            .flat_map(|j| across(cell(at.x())).map(move |i| (i, j)))
            .filter(|&(i, j)| self.has(i, j))
            .filter_map(|(i, j)| self.center(i, j))
            .min_by_key(far)
    }

    /// O ponto da célula que o olho confere.
    pub fn center(&self, i: usize, j: usize) -> Option<Point> {
        Point::new(middle(i, self.width), middle(j, self.height)).ok()
    }

    /// Se a célula de número `cell` já foi vista.
    pub(crate) fn bit(&self, cell: usize) -> bool {
        bit(&self.bits, cell)
    }

    /// A célula entra.
    pub(crate) fn set(&mut self, cell: usize) {
        if let Some(b) = self.bits.get_mut(cell / 8) {
            *b |= 1 << (cell % 8);
        }
    }

    /// Uma passada: o chão que os olhos veem agora entra na memória, até o limite de trabalho `limit` (veja o módulo).
    ///
    /// Só os olhos que se mexeram conferem, salvo quando a passada anterior não acabou ou quando `changed` diz que uma
    /// porta mudou: aí conferem todos.
    pub fn look(
        &mut self,
        ground: &Ground,
        sight: &Sight,
        eyes: &[FloorEye],
        changed: bool,
        limit: u64,
    ) {
        let sorted = |all: bool| {
            let mut list: Vec<Viewer> = eyes
                .iter()
                .filter(|e| all || e.moved)
                .map(|e| e.viewer)
                .collect();
            // o olho repetido vê o mesmo
            let key = |v: &Viewer| (v.pos.x(), v.pos.y(), v.foot, v.height, v.eye(None));
            list.sort_unstable_by_key(key);
            list.dedup_by_key(|v| key(v));
            list
        };
        for e in eyes.iter().filter(|e| e.moved || changed) {
            self.stand(
                sight,
                e.viewer.pos,
                e.viewer.radius.saturating_add(TOUCH_CM),
            );
        }
        let (fresh, looking) = (sorted(changed), sorted(changed || !self.is_settled()));
        let total = self.total();
        if looking.is_empty() || total == 0 {
            self.left = 0;
            return;
        }
        if !fresh.is_empty() {
            self.left = total;
        }
        let few = looking.len() <= INDEXED_EYES;
        let mut pass = Pass {
            ground,
            sight,
            // o índice dos muros poupa a conta do raio; com muita gente, montá-lo custa mais que ela
            eyes: looking
                .into_iter()
                .map(|v| (v, few.then(|| sight.eye(v.eye_at()))))
                .collect(),
            before: self.bits.clone(),
            spent: 0,
        };
        self.look_near(&fresh, &mut pass, limit / 2);
        while self.left > 0 && pass.spent < limit {
            let cell = self.at;
            self.at = (cell + 1) % total;
            self.left -= 1;
            self.check(cell, &mut pass, i32::MAX);
        }
    }

    /// Confere a célula, se ela ainda não foi vista, com os olhos a até `reach` cm dela.
    fn check(&mut self, cell: usize, pass: &mut Pass<'_>, reach: i32) {
        if bit(&pass.before, cell) {
            return;
        }
        let columns = self.columns();
        let Some(to) = self.center(cell % columns, cell / columns) else {
            return;
        };
        let is_near = |v: &Viewer| apart(v.pos, to) <= reach.unsigned_abs();
        let near = pass.eyes.iter().filter(|(v, _)| is_near(v));
        let cost: u64 = near.map(|(v, _)| work(v.pos, to)).sum();
        // procurar quem está perto também custa, pouco
        let search = u64::try_from(pass.eyes.len() / 16).unwrap_or(u64::MAX);
        pass.spent = pass.spent.saturating_add(cost).saturating_add(search);
        if self.bit(cell) {
            return;
        }
        let z = pass.ground.surface_ceil(to);
        let seen = pass.eyes.iter_mut().any(|(v, index)| {
            is_near(v)
                && !index.as_mut().is_some_and(|e| e.hides(to))
                && sees(pass.ground, pass.sight, *v, to, z)
        });
        if seen {
            self.set(cell);
        }
    }

    /// O chão a até [`NEAR_CM`] de cada um dos olhos `fresh`, em ordem de olho, cada célula uma vez.
    fn look_near(&mut self, fresh: &[Viewer], pass: &mut Pass<'_>, limit: u64) {
        let mut done = vec![false; self.total()];
        let columns = self.columns();
        for v in fresh {
            for j in around(v.pos.y(), NEAR_CM, self.rows()) {
                for i in around(v.pos.x(), NEAR_CM, columns) {
                    if pass.spent >= limit {
                        return;
                    }
                    let cell = j * columns + i;
                    if let Some(d) = done.get_mut(cell)
                        && !*d
                    {
                        *d = true;
                        self.check(cell, pass, NEAR_CM);
                    }
                }
            }
        }
    }

    /// O chão a até `reach` cm de `at`, sem muro no meio.
    pub(crate) fn stand(&mut self, sight: &Sight, at: Point, reach: i32) {
        let columns = self.columns();
        for j in around(at.y(), reach, self.rows()) {
            for i in around(at.x(), reach, columns) {
                let Some(to) = self.center(i, j) else {
                    continue;
                };
                let (dx, dy) = (
                    i64::from(at.x()) - i64::from(to.x()),
                    i64::from(at.y()) - i64::from(to.y()),
                );
                let near = dx * dx + dy * dy <= i64::from(reach) * i64::from(reach);
                if near && !self.has(i, j) && sight.clear(at, to) {
                    self.set(j * columns + i);
                }
            }
        }
    }
}
