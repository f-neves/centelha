//! CB3: a linha de visão, por enquanto plana (sem altura): todo muro tapa da base ao topo.
//!
//! A peça vê a outra se do olho dela (o centro da base) sai um raio livre até alguma das 7 colunas da silhueta da
//! outra; e as duas se veem se uma vê a outra (nos dois sentidos, CB3). A silhueta de uma base redonda de raio
//! `r`, vista do olho, é a faixa de largura `2r` atravessada na linha de visão; as colunas ficam no meio de 7
//! fatias iguais dela, a ±6/7, ±4/7, ±2/7 e 0 do raio a partir do centro. A peça vê em volta toda (360°), outra
//! criatura não tapa e não há distância máxima. A base em cápsula (CB6) e a altura (CB10, com os trapézios
//! verticais e a cobertura da CB11) ficam para as próximas entregas.
//!
//! Um muro tapa o raio que passa a meia espessura do eixo dele ou menos: encostar na face (ou na quina, que é
//! redonda, como no caminho) já tapa. Assim um muro de espessura zero tapa o raio que o toca, e dois muros que se
//! encontram numa quina não deixam frestas. A conta é a do caminho (`dist2_segment_segment` em frações exatas),
//! com a espessura em dobro para a meia espessura ímpar não arredondar.
//!
//! Para não testar todo muro em todo raio, os muros ficam numa grade de 2 m (célula com a caixa do muro mais a
//! meia espessura); o raio só olha as células por onde passa. A grade dobra a célula se o mapa passar de
//! `MAX_CELLS` células. O resultado não depende da grade, só o tempo: ela só escolhe quais muros testar.

use crate::geometry::{COORD_MAX, Point, dist2_segment_segment};
use crate::path::Wall;

/// O lado da célula da grade, em centímetros, antes de dobrar.
const CELL_CM: i64 = 200;

/// O maior número de células da grade (um mapa de 655 m de lado em células de 2 m dá cerca de 107 mil).
const MAX_CELLS: i64 = 1 << 18;

/// As colunas da silhueta.
const COLUMNS: i64 = 7;

/// Os muros de um mapa, prontos para a linha de visão.
#[derive(Debug, Clone)]
pub struct Sight {
    walls: Vec<Wall>,
    /// A caixa de cada muro com a meia espessura (`wall_box`), para descartar o muro longe do raio sem a conta.
    boxes: Vec<(i64, i64, i64, i64)>,
    /// O lado da célula, em cm.
    cell: i64,
    /// O canto da grade (o menor x e o menor y), em cm.
    x0: i64,
    y0: i64,
    cols: i64,
    rows: i64,
    /// Os muros de cada célula: `ids[start[c]..start[c + 1]]`, célula `c = linha · cols + coluna`.
    start: Vec<u32>,
    ids: Vec<u32>,
}

/// A caixa do muro com a meia espessura (arredondada para cima) em volta: tudo o que pode encostar nele.
fn wall_box(w: &Wall) -> (i64, i64, i64, i64) {
    let h = (i64::from(w.thickness) + 1) / 2;
    let (ax, ay, bx, by) = (
        i64::from(w.a.x()),
        i64::from(w.a.y()),
        i64::from(w.b.x()),
        i64::from(w.b.y()),
    );
    (
        ax.min(bx) - h,
        ax.max(bx) + h,
        ay.min(by) - h,
        ay.max(by) + h,
    )
}

impl Sight {
    /// Monta a grade com os muros que tapam a visão.
    pub fn new(walls: &[Wall]) -> Self {
        let boxes: Vec<(i64, i64, i64, i64)> = walls.iter().map(wall_box).collect();
        let (x0, x1, y0, y1) = boxes.iter().fold(
            (i64::MAX, i64::MIN, i64::MAX, i64::MIN),
            |(a, b, c, d), &(x0, x1, y0, y1)| (a.min(x0), b.max(x1), c.min(y0), d.max(y1)),
        );
        let mut sight = Self {
            walls: walls.to_vec(),
            boxes: Vec::new(),
            cell: CELL_CM,
            x0: 0,
            y0: 0,
            cols: 0,
            rows: 0,
            start: vec![0],
            ids: Vec::new(),
        };
        if walls.is_empty() {
            return sight;
        }
        let mut cell = CELL_CM;
        while ((x1 - x0) / cell + 1) * ((y1 - y0) / cell + 1) > MAX_CELLS {
            cell *= 2;
        }
        let (cols, rows) = ((x1 - x0) / cell + 1, (y1 - y0) / cell + 1);
        let cells = usize::try_from(cols * rows).unwrap_or(0);
        sight.cell = cell;
        sight.x0 = x0;
        sight.y0 = y0;
        sight.cols = cols;
        sight.rows = rows;
        // as células de cada muro (a caixa dele), contadas primeiro e guardadas em seguida
        let span = |&(bx0, bx1, by0, by1): &(i64, i64, i64, i64)| {
            (
                (bx0 - x0) / cell,
                (bx1 - x0) / cell,
                (by0 - y0) / cell,
                (by1 - y0) / cell,
            )
        };
        let mut count = vec![0_u32; cells + 1];
        for b in &boxes {
            let (c0, c1, r0, r1) = span(b);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    if let Ok(i) = usize::try_from(r * cols + c) {
                        count[i + 1] += 1;
                    }
                }
            }
        }
        for i in 0..cells {
            count[i + 1] += count[i];
        }
        let total = usize::try_from(count[cells]).unwrap_or(0);
        let mut fill = count.clone();
        let mut ids = vec![0_u32; total];
        for (k, b) in boxes.iter().enumerate() {
            let (c0, c1, r0, r1) = span(b);
            let id = u32::try_from(k).unwrap_or(u32::MAX);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    if let Ok(i) = usize::try_from(r * cols + c) {
                        if let Ok(at) = usize::try_from(fill[i]) {
                            ids[at] = id;
                        }
                        fill[i] += 1;
                    }
                }
            }
        }
        sight.start = count;
        sight.ids = ids;
        sight.boxes = boxes;
        sight
    }

    /// O muro tapa o segmento `p-q`: a distância dele ao eixo é de meia espessura ou menos.
    fn blocks(w: &Wall, p: Point, q: Point) -> bool {
        let t = i128::from(w.thickness);
        let d2 = dist2_segment_segment(p, q, w.a, w.b);
        // d² <= t²/4, sem dividir: 4·num <= t²·den (num até cerca de 2^67, den até 2^34)
        d2.num().saturating_mul(4) <= (t * t).saturating_mul(d2.den())
    }

    /// Nenhum muro tapa o segmento de `from` a `to`.
    pub fn clear(&self, from: Point, to: Point) -> bool {
        if self.cols == 0 {
            return true;
        }
        let (px, py, qx, qy) = (
            i64::from(from.x()),
            i64::from(from.y()),
            i64::from(to.x()),
            i64::from(to.y()),
        );
        let (lo_x, hi_x) = (px.min(qx), px.max(qx));
        let (lo_y, hi_y) = (py.min(qy), py.max(qy));
        let col = |x: i64| (x - self.x0).div_euclid(self.cell);
        let row = |y: i64| (y - self.y0).div_euclid(self.cell);
        let (c0, c1) = (col(lo_x).max(0), col(hi_x).min(self.cols - 1));
        for c in c0..=c1 {
            // o pedaço do segmento dentro da coluna (fechada) e as linhas que ele cobre: a linha de um ponto é a do
            // y dele arredondado para baixo, então o piso das duas pontas basta
            let xa = (self.x0 + c * self.cell).max(lo_x);
            let xb = (self.x0 + (c + 1) * self.cell).min(hi_x);
            let (ya, yb) = if px == qx {
                (py.min(qy), py.max(qy))
            } else {
                // y(x) = py + (x - px)·(qy - py)/(qx - px), com o denominador positivo
                let (num, den) = if qx > px {
                    (qy - py, qx - px)
                } else {
                    (py - qy, px - qx)
                };
                let at = |x: i64| (py * den + (x - px) * num, den);
                let ((na, d), (nb, _)) = (at(xa), at(xb));
                let (lo, hi) = (na.min(nb), na.max(nb));
                (lo.div_euclid(d), hi.div_euclid(d))
            };
            let (r0, r1) = (row(ya).max(0), row(yb).min(self.rows - 1));
            for r in r0..=r1 {
                let Ok(i) = usize::try_from(r * self.cols + c) else {
                    continue;
                };
                let (Some(&s), Some(&e)) = (self.start.get(i), self.start.get(i + 1)) else {
                    continue;
                };
                let (s, e) = (
                    usize::try_from(s).unwrap_or(0),
                    usize::try_from(e).unwrap_or(0),
                );
                for &k in self.ids.get(s..e).unwrap_or(&[]) {
                    let Ok(k) = usize::try_from(k) else { continue };
                    let (Some(w), Some(&(bx0, bx1, by0, by1))) =
                        (self.walls.get(k), self.boxes.get(k))
                    else {
                        continue;
                    };
                    // a caixa do muro não encosta na do raio: nada do raio chega a meia espessura dele
                    if bx1 < lo_x || bx0 > hi_x || by1 < lo_y || by0 > hi_y {
                        continue;
                    }
                    if Self::blocks(w, from, to) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Do olho em `eye`, alguma coluna da silhueta da base redonda de centro `center` e raio `radius` está à
    /// vista.
    fn sees_one_way(&self, eye: Point, center: Point, radius: i32) -> bool {
        let (dx, dy) = (
            i64::from(center.x()) - i64::from(eye.x()),
            i64::from(center.y()) - i64::from(eye.y()),
        );
        let d2 = u64::try_from(dx * dx + dy * dy).unwrap_or(0);
        if d2 == 0 {
            return true; // o mesmo centro
        }
        // |d| arredondado ao inteiro mais perto: s ou s + 1 (d² > s² + s quer dizer d > s + 1/2)
        let s = d2.isqrt();
        let len = i64::try_from(if d2 - s * s > s { s + 1 } else { s }).unwrap_or(i64::MAX);
        let den = COLUMNS * len;
        // arredondado ao mais perto, o meio para longe do zero
        let round = |n: i64| {
            let q = (2 * n.abs() + den) / (2 * den);
            if n < 0 { -q } else { q }
        };
        let clamp = |v: i64| i32::try_from(v.clamp(-i64::from(COORD_MAX), i64::from(COORD_MAX)));
        let r = i64::from(radius);
        (0..COLUMNS).any(|j| {
            // deslocamento lateral (2j + 1 - 7)·r/7, na perpendicular (-dy, dx) dividida por |d|
            let off = (2 * j + 1 - COLUMNS) * r;
            let (Ok(x), Ok(y)) = (
                clamp(i64::from(center.x()) + round(-dy * off)),
                clamp(i64::from(center.y()) + round(dx * off)),
            ) else {
                return false;
            };
            Point::new(x, y).is_ok_and(|q| self.clear(eye, q))
        })
    }

    /// CB3: as peças de base redonda (centro e raio) se veem: alguma das duas vê, do próprio olho, alguma coluna
    /// da silhueta da outra. A resposta é a mesma nos dois sentidos e não depende da ordem dos muros.
    pub fn sees(&self, a: Point, radius_a: i32, b: Point, radius_b: i32) -> bool {
        self.sees_one_way(a, b, radius_b) || self.sees_one_way(b, a, radius_a)
    }
}
