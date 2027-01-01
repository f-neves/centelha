//! A folga de cada lugar do mapa até o que barra, para a busca de caminho servir a corpos de qualquer tamanho.
//!
//! Uma grade só vale para todos os raios: cada célula guarda a distância do centro dela até o muro mais perto, e a peça
//! passa onde essa distância é maior que o raio dela. Num vão estreito o centro da célula quase nunca cai no meio do vão:
//! ali a célula guarda também o ponto dela mais longe dos muros, e a peça que cabe justa passa por ele.
//!
//! Nada daqui decide regra: a busca propõe, e o motor confere o caminho inteiro (`check_path`).

use crate::board::CELL_CM;
use crate::scene::dist_to_segment;

/// A folga da busca além do que o motor pede, em centímetros.
pub(crate) const MARGIN_CM: i32 = 3;
/// A célula livre, a que só dá passagem pelo ponto de maior folga, e a que barra.
pub(crate) const OPEN: u8 = 0;
pub(crate) const TIGHT: u8 = 1;
pub(crate) const SHUT: u8 = 2;
/// A folga que não se mediu, por ser maior que a de quem pergunta.
const FAR: u16 = u16::MAX;
/// O lado, em células, dos quadrados em que os trechos se separam.
const BLOCK: i32 = 20;
/// Quanto a folga cai para os dois lados de quem está no meio de um vão, em décimos de cm. Ao lado de um muro só, a
/// queda de um lado é a subida do outro, e dá zero.
const RIDGE: i32 = 50;

/// Um trecho que barra, em metros, com a meia espessura dele, em cm.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Bar {
    pub(crate) a: (f32, f32),
    pub(crate) b: (f32, f32),
    pub(crate) half_cm: f32,
}

impl Bar {
    /// A distância do ponto (cm) até a face do trecho, em décimos de cm.
    fn off(&self, p: (i32, i32)) -> u16 {
        let p = (p.0 as f32 / 100.0, p.1 as f32 / 100.0);
        let cm = dist_to_segment(p, self.a, self.b) * 100.0 - self.half_cm;
        libm::roundf((cm * 10.0).clamp(0.0, 65_000.0)) as u16
    }

    /// As células, de ponta a ponta, a até `reach` cm do trecho.
    fn cells(&self, reach: i32, cols: i32, rows: i32) -> [i32; 4] {
        let room = reach as f32 + self.half_cm;
        let lo = |v: f32| libm::floorf((v * 100.0 - room) / CELL_CM as f32) as i32;
        let hi = |v: f32| libm::ceilf((v * 100.0 + room) / CELL_CM as f32) as i32;
        [
            lo(self.a.0.min(self.b.0)).max(0),
            hi(self.a.0.max(self.b.0)).min(cols - 1),
            lo(self.a.1.min(self.b.1)).max(0),
            hi(self.a.1.max(self.b.1)).min(rows - 1),
        ]
    }
}

/// A folga de uma célula, em décimos de cm: no centro e, só no meio de um vão, no ponto dela com mais folga, que fica a `off`
/// cm do centro.
#[derive(Debug, Clone, Copy)]
struct Cell {
    mid: u16,
    best: u16,
    off: (i8, i8),
}

/// A grade da folga, boa para os corpos de raio até `reach`.
#[derive(Debug, Clone)]
pub(crate) struct Clear {
    cols: i32,
    reach: i32,
    cells: Vec<Cell>,
}

/// O centro da célula `k`, em cm.
pub(crate) fn center(k: usize, cols: i32) -> (i32, i32) {
    let (i, j) = ((k as i32) % cols, (k as i32) / cols);
    (i * CELL_CM + CELL_CM / 2, j * CELL_CM + CELL_CM / 2)
}

impl Clear {
    pub(crate) fn new(bars: &[Bar], (cols, rows): (i32, i32), reach: i32) -> Self {
        let far = Cell {
            mid: FAR,
            best: 0,
            off: (0, 0),
        };
        let mut cells = vec![far; (cols * rows) as usize];
        // duas células a mais, para a vizinha de quem interessa também ter a folga dela
        let room = reach + MARGIN_CM + 2 * CELL_CM;
        for bar in bars {
            let [i0, i1, j0, j1] = bar.cells(room, cols, rows);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let k = (j * cols + i) as usize;
                    let off = bar.off(center(k, cols));
                    if off < cells[k].mid {
                        cells[k].mid = off;
                    }
                }
            }
        }
        // os trechos perto de cada quadrado do mapa: o meio de um vão só olha os dele
        let across = cols / BLOCK + 1;
        let mut near = vec![Vec::new(); (across * (rows / BLOCK + 1)) as usize];
        for bar in bars {
            let [i0, i1, j0, j1] = bar.cells(room + 2 * CELL_CM, cols, rows);
            for j in j0 / BLOCK..=j1 / BLOCK {
                for i in i0 / BLOCK..=i1 / BLOCK {
                    near[(j * across + i) as usize].push(*bar);
                }
            }
        }
        let mut out = Self { cols, reach, cells };
        for k in 0..out.cells.len() {
            if out.ridge(k, rows) {
                let (i, j) = ((k as i32) % cols / BLOCK, (k as i32) / cols / BLOCK);
                let (best, off) = out.best(k, &near[(j * across + i) as usize]);
                (out.cells[k].best, out.cells[k].off) = (best, off);
            }
        }
        out
    }

    /// Tudo fechado.
    #[cfg(test)]
    pub(crate) fn shut((cols, rows): (i32, i32), reach: i32) -> Self {
        let none = Cell {
            mid: 0,
            best: 0,
            off: (0, 0),
        };
        Self {
            cols,
            reach,
            cells: vec![none; (cols * rows) as usize],
        }
    }

    /// A célula está no meio de um vão: numa das quatro direções, a folga cai para os dois lados.
    fn ridge(&self, k: usize, rows: i32) -> bool {
        let (i, j) = ((k as i32) % self.cols, (k as i32) / self.cols);
        let mid = self.cells[k].mid;
        if mid == FAR || i == 0 || j == 0 || i == self.cols - 1 || j == rows - 1 {
            return false;
        }
        let at =
            |di: i32, dj: i32| i32::from(self.cells[((j + dj) * self.cols + i + di) as usize].mid);
        [(1, 0), (0, 1), (1, 1), (1, -1)]
            .into_iter()
            .any(|(di, dj)| at(di, dj) + at(-di, -dj) + RIDGE <= 2 * i32::from(mid))
    }

    /// O ponto inteiro da célula com mais folga, e quanta.
    fn best(&self, k: usize, bars: &[Bar]) -> (u16, (i8, i8)) {
        let c = center(k, self.cols);
        let limit = self.cells[k].mid.saturating_add(20 * CELL_CM as u16);
        let near: Vec<&Bar> = bars.iter().filter(|b| b.off(c) <= limit).collect();
        let room = |(x, y): (i32, i32)| {
            let p = (c.0 + x, c.1 + y);
            near.iter().map(|b| b.off(p)).min().unwrap_or(FAR)
        };
        let half = CELL_CM / 2;
        let (mut at, mut most) = ((0, 0), self.cells[k].mid);
        for step in [3, 1] {
            loop {
                let around = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x * step, y * step)));
                let next = around
                    .map(|(x, y)| (at.0 + x, at.1 + y))
                    .filter(|q| (-half..half).contains(&q.0) && (-half..half).contains(&q.1))
                    .map(|q| (room(q), q))
                    .max_by_key(|n| n.0);
                match next {
                    Some((r, q)) if r > most => (most, at) = (r, q),
                    _ => break,
                }
            }
        }
        (most, (at.0 as i8, at.1 as i8))
    }

    /// Até que raio a grade serve.
    pub(crate) fn reach(&self) -> i32 {
        self.reach
    }

    /// O que cada célula é para um corpo de raio `radius`.
    pub(crate) fn marks(&self, radius: i32) -> Vec<u8> {
        let tenths = |cm: i32| u16::try_from(10 * cm).unwrap_or(FAR - 1);
        let (fits, easy) = (tenths(radius), tenths(radius + MARGIN_CM));
        let mark = |c: &Cell| match c {
            c if c.mid >= easy => OPEN,
            c if c.best >= fits => TIGHT,
            _ => SHUT,
        };
        self.cells.iter().map(mark).collect()
    }

    /// O ponto por onde se passa na célula `k`, em cm: o centro, ou o de mais folga na apertada.
    pub(crate) fn spot(&self, k: usize, mark: u8) -> (i32, i32) {
        let c = center(k, self.cols);
        if mark == TIGHT {
            let (x, y) = self.cells[k].off;
            (c.0 + i32::from(x), c.1 + i32::from(y))
        } else {
            c
        }
    }

    /// Fecha as células em que o corpo encosta num círculo: `apart` cm é a distância entre os centros.
    pub(crate) fn stamp(&self, marks: &mut [u8], c: (i32, i32), apart: i32) {
        let rows = marks.len() as i32 / self.cols;
        let r = (apart + MARGIN_CM) / CELL_CM + 2;
        let (ci, cj) = (c.0 / CELL_CM, c.1 / CELL_CM);
        for j in (cj - r).max(0)..=(cj + r).min(rows - 1) {
            for i in (ci - r).max(0)..=(ci + r).min(self.cols - 1) {
                let k = (j * self.cols + i) as usize;
                let q = self.spot(k, marks[k]);
                let far = apart + if marks[k] == TIGHT { 0 } else { MARGIN_CM };
                let (dx, dy) = (i64::from(q.0 - c.0), i64::from(q.1 - c.1));
                if dx * dx + dy * dy < i64::from(far) * i64::from(far) {
                    marks[k] = SHUT;
                }
            }
        }
    }
}
