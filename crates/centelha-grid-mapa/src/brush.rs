//! O pincel que vira polígono (pesquisa 14, §2.4): máscara de 1 bit, fecho de uma célula, contorno por
//! marching squares, simplificação de Douglas-Peucker em inteiros e a limpeza pelo `i_overlay`.
//!
//! A célula tem `CELL` cm. As amostras ficam no centro das células, e os vértices do marching squares no meio
//! dos lados entre duas amostras: em meias células, as amostras têm coordenadas ímpares e os vértices uma par e
//! uma ímpar, sempre inteiras. A sela (dois cantos opostos cheios) liga sempre os cheios, igual em toda
//! máquina.

use std::collections::HashMap;

use i_overlay::i_float::int::point::IntPoint;

#[cfg(not(feature = "sem-overlay"))]
use crate::compile::union;
use crate::geom::{IntContour, IntShapes};

/// O lado da célula, em cm (par, para o meio da célula cair em cm inteiro).
pub const CELL: i32 = 4;

/// A tolerância da simplificação, em cm.
pub const TOLERANCE: i32 = 4;

/// A menor área que fica (dobro, em cm²): um quadrado de 20 cm.
pub const MIN_AREA2: i64 = 2 * 400;

/// Um lado do marching squares: de um meio de lado a outro, em meias células.
type Seg = ((i64, i64), (i64, i64));

/// O menor trecho reto, em meias células, dos dois lados de um chanfro que vira quina (duas células).
const SQUARE_RUN: i64 = 4;

/// Tira os pontos no meio de trechos retos.
fn corners(ring: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let n = ring.len();
    (0..n)
        .filter(|&k| {
            let (a, b, c) = (ring[(k + n - 1) % n], ring[k], ring[(k + 1) % n]);
            (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0) != 0
        })
        .map(|k| ring[k])
        .collect()
}

/// Desfaz o chanfro de meia célula que o marching squares põe em toda quina reta: um passo diagonal de uma meia
/// célula entre um trecho horizontal e um vertical, os dois com `SQUARE_RUN` ou mais, vira a quina. A diagonal
/// feita de degraus curtos (o lado a 45° de um traço) fica como está.
fn square(ring: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let n = ring.len();
    if n < 4 {
        return ring.to_vec();
    }
    let mut out = Vec::with_capacity(n);
    let mut k = 0;
    let mut skip_first = false;
    while k < n {
        let (a, b, c, d) = (
            ring[(k + n - 1) % n],
            ring[k],
            ring[(k + 1) % n],
            ring[(k + 2) % n],
        );
        let diag = (c.0 - b.0).abs() == 1 && (c.1 - b.1).abs() == 1;
        let run_in = (b.0 - a.0).abs() + (b.1 - a.1).abs();
        let run_out = (d.0 - c.0).abs() + (d.1 - c.1).abs();
        let axis_in = (b.0 == a.0) != (b.1 == a.1);
        let axis_out = (d.0 == c.0) != (d.1 == c.1);
        let perpendicular = (b.0 == a.0) != (d.0 == c.0);
        if diag
            && axis_in
            && axis_out
            && perpendicular
            && run_in >= SQUARE_RUN
            && run_out >= SQUARE_RUN
        {
            // a quina: a reta de entrada encontra a de saída
            let corner = if b.0 == a.0 { (b.0, c.1) } else { (c.0, b.1) };
            out.push(corner);
            if k + 1 == n {
                skip_first = true;
            }
            k += 2;
        } else {
            out.push(b);
            k += 1;
        }
    }
    if skip_first {
        out.remove(0);
    }
    out
}

/// A máscara do pincel: `w × h` células de `CELL` cm, com o canto em `(x0, y0)` cm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mask {
    x0: i32,
    y0: i32,
    w: usize,
    h: usize,
    bits: Vec<bool>,
}

impl Mask {
    /// Uma máscara vazia que cobre de `(x0, y0)` a `(x1, y1)` cm.
    pub fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        let w = usize::try_from((x1 - x0).max(0) / CELL + 1).unwrap_or(0);
        let h = usize::try_from((y1 - y0).max(0) / CELL + 1).unwrap_or(0);
        Self {
            x0,
            y0,
            w,
            h,
            bits: vec![false; w * h],
        }
    }

    /// A largura em células.
    pub fn width(&self) -> usize {
        self.w
    }

    /// A altura em células.
    pub fn height(&self) -> usize {
        self.h
    }

    fn get(&self, i: isize, j: isize) -> bool {
        if i < 0 || j < 0 {
            return false;
        }
        let (i, j) = (i as usize, j as usize);
        i < self.w && j < self.h && self.bits[j * self.w + i]
    }

    /// Liga a célula `(i, j)`.
    pub fn set(&mut self, i: usize, j: usize) {
        if i < self.w && j < self.h {
            self.bits[j * self.w + i] = true;
        }
    }

    /// Pinta um disco de raio `r` cm em volta de `(x, y)` cm: liga as células cujo centro fica dentro.
    pub fn disc(&mut self, x: i32, y: i32, r: i32) {
        let r2 = i64::from(r) * i64::from(r);
        let lo = |v: i32, o: i32| usize::try_from((v - r - o) / CELL - 1).unwrap_or(0);
        let hi = |v: i32, o: i32, n: usize| {
            usize::try_from((v + r - o) / CELL + 1)
                .unwrap_or(0)
                .min(n.saturating_sub(1))
        };
        for j in lo(y, self.y0)..=hi(y, self.y0, self.h) {
            for i in lo(x, self.x0)..=hi(x, self.x0, self.w) {
                let cx = self.x0 + i as i32 * CELL + CELL / 2;
                let cy = self.y0 + j as i32 * CELL + CELL / 2;
                let (dx, dy) = (i64::from(cx - x), i64::from(cy - y));
                if dx * dx + dy * dy <= r2 {
                    self.set(i, j);
                }
            }
        }
    }

    /// Pinta o traço do pincel: discos de raio `r` ao longo dos pontos, a cada meia célula.
    pub fn stroke(&mut self, points: &[(i32, i32)], r: i32) {
        let mut prev: Option<(i32, i32)> = None;
        for &(x, y) in points {
            if let Some((px, py)) = prev {
                let (dx, dy) = (x - px, y - py);
                let steps = (dx.abs().max(dy.abs()) / (CELL / 2)).max(1);
                for s in 1..=steps {
                    self.disc(px + dx * s / steps, py + dy * s / steps, r);
                }
            } else {
                self.disc(x, y, r);
            }
            prev = Some((x, y));
        }
    }

    /// O fecho de uma célula (dilatar e depois erodir, vizinhança de 8): tapa os furinhos e as frestas de uma
    /// célula.
    pub fn close(&mut self) {
        let dilated = self.morph(true);
        *self = dilated.morph(false);
    }

    fn morph(&self, dilate: bool) -> Self {
        let mut out = self.clone();
        for j in 0..self.h as isize {
            for i in 0..self.w as isize {
                let mut any = false;
                let mut all = true;
                for dj in -1..=1 {
                    for di in -1..=1 {
                        let v = self.get(i + di, j + dj);
                        any |= v;
                        all &= v;
                    }
                }
                out.bits[j as usize * self.w + i as usize] = if dilate { any } else { all };
            }
        }
        out
    }

    /// Os contornos pelo marching squares, em meias células (sem simplificar). Cada contorno deixa o cheio à
    /// esquerda (com y para baixo, como na tela).
    pub fn rings(&self) -> Vec<Vec<(i64, i64)>> {
        // os lados do quadrado: T (cima), R (direita), B (baixo), L (esquerda), em meias células a partir do
        // canto de cima e da esquerda do quadrado
        const T: (i64, i64) = (1, 0);
        const R: (i64, i64) = (2, 1);
        const B: (i64, i64) = (1, 2);
        const L: (i64, i64) = (0, 1);
        let mut next: HashMap<(i64, i64), (i64, i64)> = HashMap::new();
        for j in -1..self.h as isize {
            for i in -1..self.w as isize {
                let tl = self.get(i, j);
                let tr = self.get(i + 1, j);
                let br = self.get(i + 1, j + 1);
                let bl = self.get(i, j + 1);
                let case = u8::from(tl) | u8::from(tr) << 1 | u8::from(br) << 2 | u8::from(bl) << 3;
                let segs: &[Seg] = match case {
                    0 | 15 => &[],
                    1 => &[(L, T)],
                    2 => &[(T, R)],
                    4 => &[(R, B)],
                    8 => &[(B, L)],
                    14 => &[(T, L)],
                    13 => &[(R, T)],
                    11 => &[(B, R)],
                    7 => &[(L, B)],
                    3 => &[(L, R)],
                    6 => &[(T, B)],
                    12 => &[(R, L)],
                    9 => &[(B, T)],
                    // selas: o centro conta como cheio, e os dois cantos vazios ficam cortados
                    5 => &[(R, T), (L, B)],
                    10 => &[(T, L), (B, R)],
                    _ => &[],
                };
                let (ox, oy) = (2 * i as i64 + 1, 2 * j as i64 + 1);
                for &(a, b) in segs {
                    next.insert((ox + a.0, oy + a.1), (ox + b.0, oy + b.1));
                }
            }
        }
        let mut starts: Vec<(i64, i64)> = next.keys().copied().collect();
        starts.sort_unstable();
        let mut rings = Vec::new();
        for s in starts {
            if !next.contains_key(&s) {
                continue;
            }
            let mut ring = vec![s];
            let mut at = s;
            while let Some(n) = next.remove(&at) {
                if n == s {
                    break;
                }
                ring.push(n);
                at = n;
            }
            rings.push(ring);
        }
        rings
    }

    /// Meias células para cm.
    fn to_cm(&self, p: (i64, i64)) -> IntPoint {
        IntPoint::new(
            self.x0 + (p.0 * i64::from(CELL / 2)) as i32,
            self.y0 + (p.1 * i64::from(CELL / 2)) as i32,
        )
    }

    /// O polígono do pincel: fecho, contornos, simplificação e limpeza. As formas saem do `i_overlay` (sem
    /// auto-cruzamento, fora e buracos), sem as menores que `MIN_AREA2`.
    pub fn polygon(&mut self) -> IntShapes {
        self.close();
        let contours: Vec<IntContour> = self
            .rings()
            .iter()
            .map(|r| {
                let cm: IntContour = square(&corners(r)).iter().map(|&p| self.to_cm(p)).collect();
                simplify_ring(&cm, TOLERANCE)
            })
            .filter(|c| c.len() >= 3)
            .collect();
        // os contornos de fora e os buracos têm sentidos opostos: a regra `NonZero` com o sentido de cada um
        // já dá os buracos, e a união desfaz o que a simplificação cruzou
        #[cfg(not(feature = "sem-overlay"))]
        let mut shapes = union(&contours);
        // medida 4 (só a sonda): sem o i_overlay, cada contorno vira uma forma, sem a união
        #[cfg(feature = "sem-overlay")]
        let mut shapes: IntShapes = contours.into_iter().map(|c| vec![c]).collect();
        shapes.retain(|s| crate::geom::shape_area2(s) >= MIN_AREA2);
        shapes
    }
}

/// As regiões de um traço do pincel de raio `r`: o contorno de fora de cada forma (as regiões do mapa não têm
/// buraco).
pub fn stroke_regions(pts: &[(i32, i32)], r: i32) -> Vec<Vec<(i32, i32)>> {
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(x, y) in pts {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    let m = r + 2 * CELL;
    let mut mask = Mask::new(x0 - m, y0 - m, x1 + m, y1 + m);
    mask.stroke(pts, r);
    mask.polygon()
        .iter()
        .filter_map(|s| s.first())
        .map(|c| c.iter().map(|p| (p.x.max(0), p.y.max(0))).collect())
        .collect()
}

/// Douglas-Peucker num trecho aberto, em inteiros: guarda em `keep` os pontos que ficam.
fn rdp(points: &[IntPoint], lo: usize, hi: usize, tol: i32, keep: &mut [bool]) {
    if hi <= lo + 1 {
        return;
    }
    let (a, b) = (points[lo], points[hi]);
    let (dx, dy) = (i128::from(b.x - a.x), i128::from(b.y - a.y));
    let len2 = dx * dx + dy * dy;
    let mut best = (0i128, 0usize);
    for (k, p) in points.iter().enumerate().take(hi).skip(lo + 1) {
        let (px, py) = (i128::from(p.x - a.x), i128::from(p.y - a.y));
        // distância ao quadrado vezes |b - a|² (ou à ponta, se as duas pontas coincidem)
        let d = if len2 == 0 {
            px * px + py * py
        } else {
            let c = dx * py - dy * px;
            c * c
        };
        if d > best.0 {
            best = (d, k);
        }
    }
    let limit = i128::from(tol) * i128::from(tol) * len2.max(1);
    if best.0 > limit {
        keep[best.1] = true;
        rdp(points, lo, best.1, tol, keep);
        rdp(points, best.1, hi, tol, keep);
    }
}

/// Simplifica um contorno fechado: corta no primeiro ponto e no mais longe dele, e simplifica as duas metades.
pub fn simplify_ring(ring: &[IntPoint], tol: i32) -> IntContour {
    let n = ring.len();
    if n < 4 {
        return ring.to_vec();
    }
    let first = ring[0];
    let far = (1..n)
        .max_by_key(|&k| {
            let (dx, dy) = (
                i64::from(ring[k].x - first.x),
                i64::from(ring[k].y - first.y),
            );
            (dx * dx + dy * dy, std::cmp::Reverse(k))
        })
        .unwrap_or(1);
    let mut closed: Vec<IntPoint> = ring.to_vec();
    closed.push(first);
    let mut keep = vec![false; n + 1];
    keep[0] = true;
    keep[far] = true;
    keep[n] = true;
    rdp(&closed, 0, far, tol, &mut keep);
    rdp(&closed, far, n, tol, &mut keep);
    (0..n).filter(|&k| keep[k]).map(|k| ring[k]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::shapes_area2;

    #[test]
    fn a_painted_square_becomes_a_square() {
        let mut m = Mask::new(0, 0, 400, 400);
        for j in 10..60 {
            for i in 10..60 {
                m.set(i, j);
            }
        }
        let shapes = m.polygon();
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].len(), 1, "sem buraco");
        // as quinas chanfradas do marching squares voltam a ser quinas
        assert_eq!(shapes[0][0].len(), 4, "{:?}", shapes[0][0]);
        assert_eq!(shapes_area2(&shapes), 2 * 200 * 200);
    }

    #[test]
    fn a_ring_keeps_its_hole() {
        let mut m = Mask::new(0, 0, 400, 400);
        for j in 0..80 {
            for i in 0..80 {
                if !(20..60).contains(&i) || !(20..60).contains(&j) {
                    m.set(i, j);
                }
            }
        }
        let shapes = m.polygon();
        assert_eq!(shapes.len(), 1);
        assert_eq!(shapes[0].len(), 2, "o buraco fica");
    }

    #[test]
    fn a_saddle_joins_the_filled_corners() {
        // duas células na diagonal: com o centro cheio, um contorno só
        let mut m = Mask::new(0, 0, 40, 40);
        m.set(2, 2);
        m.set(3, 3);
        assert_eq!(m.rings().len(), 1);
    }

    #[test]
    fn a_stroke_of_the_brush_is_one_shape_and_the_same_every_time() {
        let pts: Vec<(i32, i32)> = (0..50).map(|k| (100 + k * 6, 100 + (k * k) % 37)).collect();
        let mut a = Mask::new(0, 0, 600, 300);
        a.stroke(&pts, 30);
        let mut b = a.clone();
        let (sa, sb) = (a.polygon(), b.polygon());
        assert_eq!(sa, sb);
        assert_eq!(sa.len(), 1);
    }

    #[test]
    fn the_simplification_drops_a_straight_line_and_keeps_a_corner() {
        let ring: Vec<IntPoint> = (0..10)
            .map(|k| IntPoint::new(k * 10, 0))
            .chain((0..10).map(|k| IntPoint::new(100, k * 10)))
            .chain((0..10).map(|k| IntPoint::new(100 - k * 10, 100)))
            .chain((0..10).map(|k| IntPoint::new(0, 100 - k * 10)))
            .collect();
        let s = simplify_ring(&ring, 2);
        assert_eq!(s.len(), 4, "{s:?}");
    }
}
