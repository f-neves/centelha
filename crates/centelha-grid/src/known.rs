//! O chão que o grupo já viu: um bit por célula de 25 cm do mapa dos jogadores.
//!
//! A célula entra quando um olho do grupo vê o chão no centro dela ([`Sight::clear_with_height`], com o raio até
//! [`Ground::surface_ceil`]), e não sai mais. Uma célula maior passaria por cima de muro e de divisa de nível. O
//! chão encostado na peça ([`TOUCH_CM`] além da base, sem muro no meio) entra sem a conta do chão: quem para na
//! beira de um poço não vê o fundo logo abaixo, porque a própria beira tapa, e ficaria sem saber se pode descer.
//!
//! **O limite.** Conferir o mapa inteiro com muitos olhos custa segundos. Cada passada ([`KnownFloor::look`]) tem um
//! limite de trabalho, e o que faltou fica para a seguinte, a partir da célula em que esta parou, em ordem de célula
//! e dando a volta no mapa. O chão encostado nas peças que se mexeram não entra no limite: nunca falta.
//!
//! **O sigilo.** O ponto em que a passada para vai na memória, então ele não pode contar o que há no chão não
//! visto. O trabalho de uma célula sai só da distância dos olhos até ela, e conta todos os olhos, mesmo quando o
//! primeiro já a viu: as respostas da visão nunca entram na conta.
//!
//! A mesma memória com os mesmos olhos dá sempre a mesma memória, para o desfazer e o refazer.

use crate::geometry::Point;
use crate::ground::Ground;
use crate::sight::{Sight, Viewer};

/// O lado da célula, em cm.
pub const CELL_CM: i32 = 25;

/// Até quantos cm além da base o chão conta como encostado na peça.
pub const TOUCH_CM: i32 = 50;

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

/// O chão conhecido do grupo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFloor {
    width: i32,
    height: i32,
    /// Um bit por célula, linha a linha, do bit baixo para o alto.
    bits: Vec<u8>,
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
    let (dx, dy) = (eye.x().abs_diff(to.x()), eye.y().abs_diff(to.y()));
    u64::from(1 + dx.max(dy) / WORK_STEP_CM.unsigned_abs())
}

/// Se o olho vê o chão em `to`.
fn sees(ground: &Ground, sight: &Sight, v: Viewer, to: Point, z: i32) -> bool {
    let eye = v.foot.saturating_add(v.height);
    sight.clear_with_height(Some(ground), v.pos, eye, to, z)
}

impl KnownFloor {
    /// Nada conhecido, num mapa de `width` por `height` cm.
    pub fn new(width: i32, height: i32) -> Self {
        let bytes = (cells(width) * cells(height)).div_ceil(8);
        Self {
            width,
            height,
            bits: vec![0; bytes],
            at: 0,
            left: 0,
        }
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

    /// O ponto da célula que o olho confere.
    pub fn center(&self, i: usize, j: usize) -> Option<Point> {
        Point::new(middle(i, self.width), middle(j, self.height)).ok()
    }

    fn bit(&self, cell: usize) -> bool {
        self.bits
            .get(cell / 8)
            .is_some_and(|b| b >> (cell % 8) & 1 == 1)
    }

    fn set(&mut self, cell: usize) {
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
        for e in eyes.iter().filter(|e| e.moved || changed) {
            self.touch(sight, e.viewer);
        }
        let everyone = changed || !self.is_settled();
        let mut looking: Vec<Viewer> = eyes
            .iter()
            .filter(|e| everyone || e.moved)
            .map(|e| e.viewer)
            .collect();
        // o olho repetido vê o mesmo
        let key = |v: &Viewer| (v.pos.x(), v.pos.y(), v.foot, v.height);
        looking.sort_unstable_by_key(key);
        looking.dedup_by_key(|v| key(v));
        let columns = self.columns();
        let total = columns * self.rows();
        if looking.is_empty() || total == 0 {
            self.left = 0;
            return;
        }
        if changed || eyes.iter().any(|e| e.moved) {
            self.left = total;
        }
        let mut spent: u64 = 0;
        while self.left > 0 && spent < limit {
            let cell = self.at;
            self.at = (cell + 1) % total;
            self.left -= 1;
            if self.bit(cell) {
                continue;
            }
            let Some(to) = self.center(cell % columns, cell / columns) else {
                continue;
            };
            let cost = looking.iter().map(|v| work(v.pos, to)).sum();
            spent = spent.saturating_add(cost);
            let z = ground.surface_ceil(to);
            if looking.iter().any(|&v| sees(ground, sight, v, to, z)) {
                self.set(cell);
            }
        }
    }

    /// O chão encostado na peça, sem muro no meio.
    fn touch(&mut self, sight: &Sight, v: Viewer) {
        let reach = v.radius.max(0).saturating_add(TOUCH_CM);
        let range = |at: i32, count: usize| {
            let cell = |cm: i32| usize::try_from(cm.max(0) / CELL_CM).unwrap_or(0);
            cell(at.saturating_sub(reach))..(cell(at.saturating_add(reach)) + 1).min(count)
        };
        let columns = self.columns();
        for j in range(v.pos.y(), self.rows()) {
            for i in range(v.pos.x(), columns) {
                let Some(to) = self.center(i, j) else {
                    continue;
                };
                let (dx, dy) = (
                    i64::from(v.pos.x()) - i64::from(to.x()),
                    i64::from(v.pos.y()) - i64::from(to.y()),
                );
                let near = dx * dx + dy * dy <= i64::from(reach) * i64::from(reach);
                if near && !self.has(i, j) && sight.clear(v.pos, to) {
                    self.set(j * columns + i);
                }
            }
        }
    }
}
