//! CB3: a linha de visão, por enquanto plana (sem altura): todo muro tapa da base ao topo.
//!
//! A peça vê a outra se do olho dela (o centro da base) sai um raio livre até alguma das 7 colunas da silhueta da
//! outra; e as duas se veem se uma vê a outra (nos dois sentidos, CB3). A silhueta de uma base redonda de raio
//! `r`, vista do olho, é a faixa de largura `2r` atravessada na linha de visão; as colunas ficam no meio de 7
//! fatias iguais dela, a ±6/7, ±4/7, ±2/7 e 0 do raio a partir do centro. A peça vê em volta toda (360°), outra
//! criatura não tapa e não há distância máxima. A base em cápsula (CB6) fica para depois; a altura
//! (CB10) entra por [`Sight::sees_with_height`] (fatia 5b), e a cobertura por muro e chão (CB11), por
//! [`Sight::cover`] (fatia 5d). A outra peça não tapa a visão, mas cobre: [`Sight::creature_cover`] (R80).
//!
//! Um muro tapa o raio que passa a meia espessura do eixo dele ou menos: encostar na face (ou na quina, que é
//! redonda, como no caminho) já tapa. Assim um muro de espessura zero tapa o raio que o toca, e dois muros que se
//! encontram numa quina não deixam frestas. A conta é a do caminho (`dist2_segment_segment` em frações exatas),
//! com a espessura em dobro para a meia espessura ímpar não arredondar.
//!
//! Para não testar todo muro em todo raio, os muros ficam numa grade de 2 m (célula com a caixa do muro mais a
//! meia espessura); o raio só olha as células por onde passa. O maior mapa (coordenadas em ±32.767 cm, muros
//! de até 81,92 m de espessura) dá 369 × 369 = 136.161 células. O resultado não depende da grade, só o tempo:
//! ela só escolhe quais muros testar.

use core::cell::{Cell, RefCell};
use core::cmp::Ordering;

use crate::geometry::{COORD_MAX, Point, dist2_point_segment, dist2_segment_segment};
use crate::ground::{Ground, Shade};
use crate::path::Wall;
use crate::rules::{BORDERLINE_COVER_MILLIS, HEAVY_COVER_MILLIS, PARTIAL_COVER_MILLIS};
use crate::stance::Stance;

/// O lado da célula da grade, em centímetros.
const CELL: i64 = 200;

/// O teto das alturas na conta do muro com base e topo, em cm.
const HEIGHT_CLAMP: i32 = 1 << 20;

/// As colunas da silhueta.
const COLUMNS: i64 = 7;

/// O teto de ids na grade (cada muro conta uma vez em cada célula que a caixa dele cobre): 2 milhões de `u32`,
/// 8 MB. Um mapa de 655 m com muros longos e grossos passaria de gigabytes sem ele.
pub const MAX_CELL_IDS: u64 = 2_000_000;

/// Quantos ids a grade de `Sight::new` guardaria para estes muros: a soma das células que a caixa de cada muro
/// (com a meia espessura) cobre. É conta só sobre as caixas, sem montar a grade.
pub fn cell_ids(walls: &[Wall]) -> u64 {
    let boxes: Vec<(i64, i64, i64, i64)> = walls.iter().map(wall_box).collect();
    let (x0, y0) = boxes
        .iter()
        .fold((i64::MAX, i64::MAX), |(a, c), &(bx0, _, by0, _)| {
            (a.min(bx0), c.min(by0))
        });
    boxes
        .iter()
        .map(|&(bx0, bx1, by0, by1)| {
            let cols = (bx1 - x0) / CELL - (bx0 - x0) / CELL + 1;
            let rows = (by1 - y0) / CELL - (by0 - y0) / CELL + 1;
            u64::try_from(cols * rows).unwrap_or(u64::MAX)
        })
        .fold(0_u64, u64::saturating_add)
}

/// Os muros de um mapa, prontos para a linha de visão.
#[derive(Debug, Clone)]
pub struct Sight {
    walls: Vec<Wall>,
    /// A caixa de cada muro com a meia espessura (`wall_box`), para descartar o muro longe do raio sem a conta.
    boxes: Vec<(i64, i64, i64, i64)>,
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
    /// Como `new`, mas recusa (`GridError::Overflow`) os muros que pediriam mais de `MAX_CELL_IDS` ids na grade.
    /// Use para muros que vêm de fora (o mapa já confere isso na leitura).
    pub fn try_new(walls: &[Wall]) -> Result<Self, crate::GridError> {
        if cell_ids(walls) > MAX_CELL_IDS {
            return Err(crate::GridError::Overflow);
        }
        Ok(Self::new(walls))
    }

    /// Monta a grade com os muros que tapam a visão. Sem teto: a memória cresce com as células que as caixas
    /// dos muros cobrem (`cell_ids`); para muros que vêm de fora, `try_new`.
    pub fn new(walls: &[Wall]) -> Self {
        let boxes: Vec<(i64, i64, i64, i64)> = walls.iter().map(wall_box).collect();
        let (x0, x1, y0, y1) = boxes.iter().fold(
            (i64::MAX, i64::MIN, i64::MAX, i64::MIN),
            |(a, b, c, d), &(x0, x1, y0, y1)| (a.min(x0), b.max(x1), c.min(y0), d.max(y1)),
        );
        let mut sight = Self {
            walls: walls.to_vec(),
            boxes: Vec::new(),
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
        let (cols, rows) = ((x1 - x0) / CELL + 1, (y1 - y0) / CELL + 1);
        let cells = usize::try_from(cols * rows).unwrap_or(0);
        sight.x0 = x0;
        sight.y0 = y0;
        sight.cols = cols;
        sight.rows = rows;
        // as células de cada muro (a caixa dele), contadas primeiro e guardadas em seguida
        let span = |&(bx0, bx1, by0, by1): &(i64, i64, i64, i64)| {
            (
                (bx0 - x0) / CELL,
                (bx1 - x0) / CELL,
                (by0 - y0) / CELL,
                (by1 - y0) / CELL,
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
        self.clear_with(from, to, |w| Self::blocks(w, from, to))
    }

    /// CB3 com altura, de ponto a ponto: o raio do olho em `eye`, à altura `eye_z` (cm absolutos), ao ponto `to`
    /// à altura `z` fica livre do chão e dos muros, com o mesmo teste que [`Sight::sees_with_height`] faz em cada
    /// um dos 49 pontos: o chão tapa onde o raio passa abaixo dele (`Ground::shade`), o muro de altura cheia como
    /// em [`Sight::clear`], o de base e topo só onde o raio passa entre os dois. Para a névoa, que olha um ponto
    /// do chão de cada célula, sem montar uma peça em cada uma.
    ///
    /// `eye_z` entra como vem: ao contrário de `sees_with_height`, que sobe o pé de cada peça ao chão exato
    /// ([`Ground::surface_ceil`]), aqui quem chama dá o olho já acima do chão (o pé subido mais a altura). Um olho
    /// abaixo do chão no próprio ponto não vê nada. O muro é conferido uma vez, antes do chão.
    pub fn clear_with_height(
        &self,
        ground: Option<&Ground>,
        eye: Point,
        eye_z: i32,
        to: Point,
        z: i32,
    ) -> bool {
        self.clear_at(eye, eye_z, to, z)
            && ground
                .filter(|g| !g.is_flat())
                .is_none_or(|g| g.sees(eye, eye_z, to, z))
    }

    /// Nenhum muro tapa o raio do olho em `eye`, à altura `ez` (cm absolutos), ao ponto `to` à altura `z`: o muro
    /// de altura cheia tapa como em [`Sight::clear`], e o de base e topo só onde o raio está entre os dois.
    fn clear_at(&self, eye: Point, ez: i32, to: Point, z: i32) -> bool {
        self.clear_with(eye, to, |w| match w.heights() {
            None => Self::blocks(w, eye, to),
            Some(_) if w.thickness == 0 => thin_hides_between(w, eye, ez, to, z),
            Some(_) => hides_between(w, eye, ez, to, z),
        })
    }

    /// Nenhum dos muros que podem encostar no segmento de `from` a `to` (pela grade e pela caixa) passa em
    /// `hides`.
    fn clear_with(&self, from: Point, to: Point, hides: impl Fn(&Wall) -> bool) -> bool {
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
        // o eixo do muro todo de um lado da reta do raio, a mais de meia espessura: nada do raio chega a ele. A soma dos lados do raio
        // passa do comprimento dele, e poupa a raiz
        let (rx, ry) = (qx - px, qy - py);
        let long = rx.abs() + ry.abs();
        let aside = |w: &Wall| {
            let off = |p: Point| rx * (i64::from(p.y()) - py) - ry * (i64::from(p.x()) - px);
            let (a, b) = (off(w.a), off(w.b));
            (a > 0) == (b > 0) && 2 * a.abs().min(b.abs()) > i64::from(w.thickness) * long
        };
        let col = |x: i64| (x - self.x0).div_euclid(CELL);
        let row = |y: i64| (y - self.y0).div_euclid(CELL);
        let (c0, c1) = (col(lo_x).max(0), col(hi_x).min(self.cols - 1));
        for c in c0..=c1 {
            // o pedaço do segmento dentro da coluna (fechada) e as linhas que ele cobre: a linha de um ponto é a do
            // y dele arredondado para baixo, então o piso das duas pontas basta
            let xa = (self.x0 + c * CELL).max(lo_x);
            let xb = (self.x0 + (c + 1) * CELL).min(hi_x);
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
                    if !aside(w) && hides(w) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Os muros cuja caixa (com a meia espessura) encosta na caixa dada, em cm: os únicos que podem tapar um raio
    /// que fica todo dentro dela. A área (CB7) pede uma vez por peça e testa só esses.
    pub(crate) fn walls_in_box(
        &self,
        lo_x: i128,
        hi_x: i128,
        lo_y: i128,
        hi_y: i128,
    ) -> Vec<usize> {
        self.boxes
            .iter()
            .enumerate()
            .filter(|&(_, &(bx0, bx1, by0, by1))| {
                let (bx0, bx1, by0, by1) = (
                    i128::from(bx0),
                    i128::from(bx1),
                    i128::from(by0),
                    i128::from(by1),
                );
                bx1 >= lo_x && bx0 <= hi_x && by1 >= lo_y && by0 <= hi_y
            })
            .map(|(k, _)| k)
            .collect()
    }

    /// Nenhum dos muros `near` (índices, como os de `walls_in_box`) tapa o segmento de `from` a `to`, dados em
    /// coordenadas vezes `scale` (a área conta em 1/64 de cm). A regra é a de `clear`: o muro a meia espessura
    /// ou menos tapa. Com `scale` 1 e pontos inteiros, a resposta é a de `clear`.
    pub(crate) fn clear_scaled(
        &self,
        near: &[usize],
        from: (i128, i128),
        to: (i128, i128),
        scale: i128,
    ) -> bool {
        let (lo_x, hi_x) = (from.0.min(to.0), from.0.max(to.0));
        let (lo_y, hi_y) = (from.1.min(to.1), from.1.max(to.1));
        near.iter().all(|&k| {
            let (Some(w), Some(&(bx0, bx1, by0, by1))) = (self.walls.get(k), self.boxes.get(k))
            else {
                return true;
            };
            let s = |v: i64| i128::from(v) * scale;
            if s(bx1) < lo_x || s(bx0) > hi_x || s(by1) < lo_y || s(by0) > hi_y {
                return true;
            }
            !blocks_scaled(w, from, to, scale)
        })
    }

    /// Do olho em `eye`, alguma coluna da silhueta da base redonda de centro `center` e raio `radius` está à
    /// vista.
    fn sees_one_way(&self, eye: Point, center: Point, radius: i32) -> bool {
        self.any_column(eye, center, radius, |q| self.clear(eye, q))
    }

    /// Alguma coluna da silhueta da base redonda de centro `center` e raio `radius`, vista de `eye`, passa em
    /// `visible`.
    fn any_column(
        &self,
        eye: Point,
        center: Point,
        radius: i32,
        visible: impl Fn(Point) -> bool,
    ) -> bool {
        // o mesmo centro
        let Some(frame) = column_frame(eye, center) else {
            return true;
        };
        (0..COLUMNS).any(|j| column_at(center, radius, frame, j).is_some_and(&visible))
    }

    /// O índice do olho em `at`: as sombras dos muros de altura cheia por ângulo, para [`Eye::covers`].
    pub fn eye(&self, at: Point) -> Eye {
        let (ex, ey) = (i64::from(at.x()), i64::from(at.y()));
        let mut walls = Vec::new();
        let mut near = vec![(u64::MAX, u32::MAX); SECTORS * PER_SECTOR];
        for w in self.walls.iter().filter(|w| w.heights().is_none()) {
            let a = (i64::from(w.a.x()) - ex, i64::from(w.a.y()) - ey);
            let b = (i64::from(w.b.x()) - ex, i64::from(w.b.y()) - ey);
            // o olho na reta do muro não fica com sombra dele; as pontas em ordem anti-horária
            let (a, b) = match cross(a, b).cmp(&0) {
                Ordering::Equal => continue,
                Ordering::Greater => (a, b),
                Ordering::Less => (b, a),
            };
            let Ok(id) = u32::try_from(walls.len()) else {
                break;
            };
            walls.push((a, b));
            let key = reach2(a, b);
            let (first, last) = (sector(a), sector(b));
            let mut k = first;
            loop {
                // o setor guarda os mais perto, em ordem
                let slots = near
                    .get_mut(k * PER_SECTOR..(k + 1) * PER_SECTOR)
                    .unwrap_or_default();
                if let Some(at) = slots.iter().position(|&(other, _)| key < other) {
                    slots[at..].rotate_right(1);
                    slots[at] = (key, id);
                }
                if k == last {
                    break;
                }
                k = (k + 1) % SECTORS;
            }
        }
        Eye {
            pos: at,
            at: (ex, ey),
            walls,
            near,
            last: None,
        }
    }

    /// CB3: as peças de base redonda (centro e raio) se veem: alguma das duas vê, do próprio olho, alguma coluna
    /// da silhueta da outra. A resposta é a mesma nos dois sentidos e não depende da ordem dos muros.
    pub fn sees(&self, a: Point, radius_a: i32, b: Point, radius_b: i32) -> bool {
        self.sees_one_way(a, b, radius_b) || self.sees_one_way(b, a, radius_a)
    }

    /// CB3 com altura (fatia 5b): `a` vê `b` se do olho de `a`, no topo da peça (R73, A1), algum dos 49 pontos
    /// da silhueta de `b` está à vista: as 7 colunas de [`Sight::sees`], cada uma com 7 alturas inteiras do pé
    /// ao topo ([`column_heights`]). O raio a um ponto é barrado pelo muro de altura cheia que ele toca, pelo
    /// muro de base e topo onde passa entre os dois, e pelo chão onde passa abaixo dele ([`Ground::shade`]). As
    /// duas se veem se uma vê a outra. Sem chão (ou com o chão plano) e sem muro com altura, a resposta é a de
    /// [`Sight::sees`].
    ///
    /// O pé de cada peça é levantado, se preciso, ao chão exato no centro arredondado para cima
    /// ([`Ground::surface_ceil`]): a visão usa o chão exato, e o pé de quem está de pé numa rampa, pelo
    /// `floor_at`, fica até 1 cm abaixo dele. Como a altura mínima é 1 cm, isso só protege quem passar um pé mais
    /// baixo que o chão.
    pub fn sees_with_height(&self, ground: Option<&Ground>, a: Viewer, b: Viewer) -> bool {
        let g = ground.filter(|g| !g.is_flat());
        let plain = g.is_none() && !self.walls.iter().any(|w| w.heights().is_some());
        let one_way = |from: Viewer, to: Viewer| {
            let (eye, ez) = from.eye(g);
            let (low, high) = to.span(g);
            let heights = column_heights(low, high.saturating_sub(low));
            let (center, half) = to.outline(eye);
            self.any_column(eye, center, half, |q| {
                if !to.shows(q) {
                    return false;
                }
                if plain {
                    return self.clear(eye, q);
                }
                let walls = |z: i32| self.clear_at(eye, ez, q, z);
                match g {
                    Some(g) => g.sees_any(eye, ez, q, &heights, walls),
                    None => heights.iter().any(|&z| walls(z)),
                }
            })
        };
        one_way(a, b) || one_way(b, a)
    }

    /// CB11 (R63, pergunta 114): quanto do corpo do alvo os muros e o chão cobrem, vistos do olho do atacante (no
    /// topo dele, R73, A1). Em cada uma das 7 colunas da silhueta ([`Sight::sees`]), a altura do corpo é cortada
    /// em fatias de 1 cm (de [`COVER_SAMPLES_MAX`] fatias iguais, no corpo mais alto que isso), e cada fatia é
    /// olhada no meio dela, arredondado como em [`column_heights`], com o mesmo teste de ponto de
    /// [`Sight::sees_with_height`]. A fração coberta é a das fatias tapadas nas 7 colunas juntas, em milésimos
    /// arredondados para cima: o empate vai para quem defende.
    ///
    /// O nível: `Total` quando as peças não se veem ([`Sight::sees_with_height`]; "total só sem nenhuma linha de
    /// visão"), qualquer que seja a fração; senão, `Heavy` a partir de [`HEAVY_COVER_MILLIS`] e `Partial` a partir
    /// de [`PARTIAL_COVER_MILLIS`], as bordas incluídas. `borderline` marca a fração a menos de
    /// [`BORDERLINE_COVER_MILLIS`] de um dos dois limites, fora do `Total`. A criatura no caminho fica na [`Sight::creature_cover`].
    ///
    /// A visão vale nos dois sentidos (CB3): se o alvo vê o atacante e o atacante não vê nada do alvo, as peças
    /// se veem, e o nível é `Heavy` com a fração em 1000, não `Total`.
    ///
    /// O custo cresce com os muros com altura no caminho vezes as fatias (uns 7 ms com 200 muros e o corpo de
    /// 5,12 m): é para uma consulta por ataque ou pelo cursor, não para todos os pares a cada quadro.
    pub fn cover(&self, ground: Option<&Ground>, attacker: Viewer, target: Viewer) -> CoverReading {
        let (g, (eye, ez), zs) = cover_slices(ground, attacker, target);
        let millis = self.covered_millis(eye, target, &zs, |q, zs| {
            self.covered_in_column(g, eye, ez, q, zs)
        });
        let level = if !self.sees_with_height(ground, attacker, target) {
            CoverLevel::Total
        } else if millis >= HEAVY_COVER_MILLIS {
            CoverLevel::Heavy
        } else if millis >= PARTIAL_COVER_MILLIS {
            CoverLevel::Partial
        } else {
            CoverLevel::Open
        };
        let borderline = level != CoverLevel::Total
            && [PARTIAL_COVER_MILLIS, HEAVY_COVER_MILLIS]
                .iter()
                .any(|&l| millis.abs_diff(l) < BORDERLINE_COVER_MILLIS);
        CoverReading {
            millis,
            level,
            borderline,
        }
    }

    /// Quantas das alturas `zs` da coluna em `to` ficam tapadas do olho (`eye`, `ez`): o muro de altura cheia
    /// tapa a coluna inteira, o de base e topo e o chão, ponto a ponto, como em [`Sight::sees_with_height`].
    fn covered_in_column(
        &self,
        g: Option<&Ground>,
        eye: Point,
        ez: i32,
        to: Point,
        zs: &[i32],
    ) -> u64 {
        let all = u64::try_from(zs.len()).unwrap_or(u64::MAX);
        let tall = RefCell::new(Vec::new());
        let open = self.clear_with(eye, to, |w| match w.heights() {
            None => Self::blocks(w, eye, to),
            Some(_) => {
                tall.borrow_mut().push(*w);
                false
            }
        });
        if !open {
            return all;
        }
        let tall = tall.into_inner();
        let shade = g.map_or(Shade::Clear, |g| g.shade(eye, ez, to));
        let seen = zs
            .iter()
            .filter(|&&z| shade.sees(z) && tall.iter().all(|w| !hides_between(w, eye, ez, to, z)))
            .count();
        all - u64::try_from(seen).unwrap_or(all)
    }

    /// A fração coberta, em milésimos arredondados para cima, das fatias `zs` nas 7 colunas da silhueta do alvo
    /// vista de `eye`: `covered(coluna, zs)` diz quantas fatias da coluna ficam tapadas.
    fn covered_millis(
        &self,
        eye: Point,
        target: Viewer,
        zs: &[i32],
        covered: impl Fn(Point, &[i32]) -> u64,
    ) -> u32 {
        let (sum, columns) = (Cell::new(0_u64), Cell::new(0_u64));
        let (center, half) = target.outline(eye);
        self.any_column(eye, center, half, |q| {
            if target.shows(q) {
                columns.set(columns.get() + 1);
                sum.set(sum.get() + covered(q, zs));
            }
            false
        });
        let total = columns.get() * u64::try_from(zs.len()).unwrap_or(1);
        if total == 0 {
            0 // o mesmo centro: nada cobre
        } else {
            u32::try_from((1000 * sum.get()).div_ceil(total)).unwrap_or(1000)
        }
    }

    /// CB11 (R63, pergunta 114; R80, GitLab 198): quanto do corpo do alvo os corpos das outras peças cobrem,
    /// vistos do olho do atacante, pelas mesmas fatias e colunas da [`Sight::cover`]. Cada corpo é o cilindro em pé
    /// da base (o círculo de centro `pos` e raio `radius`), do pé ao pé mais a altura (com piso de 1 cm), e o pé
    /// sobe ao chão como na `cover`. A fatia está tapada se o raio do olho a ela passa por algum corpo (encostar
    /// conta). Os muros e o chão não entram aqui: a [`Sight::cover_with_bystanders`] junta as duas medidas.
    ///
    /// O nível nunca passa de `Partial` ("outra criatura no caminho dá no máximo parcial"): `Partial` a partir de
    /// [`PARTIAL_COVER_MILLIS`], a borda incluída, e `Open` abaixo, mesmo com 1000 milésimos. `borderline` marca a
    /// fração a menos de [`BORDERLINE_COVER_MILLIS`] de 300. A peça Caída não cobre, e quem ataca e o alvo não
    /// cobrem a si mesmos: as peças iguais a um dos dois ficam de fora. Aliado e inimigo contam igual.
    ///
    /// Só os corpos perto do corredor entre o atacante e o alvo (a distância do centro ao segmento entre os centros
    /// até os dois raios, mais 2 cm do arredondamento das colunas) entram na conta.
    pub fn creature_cover(
        &self,
        ground: Option<&Ground>,
        attacker: Viewer,
        target: Viewer,
        bystanders: &[Bystander],
    ) -> CoverReading {
        let (g, (eye, ez), zs) = cover_slices(ground, attacker, target);
        let (center, half) = target.outline(eye);
        let near = |b: &Viewer| {
            let lim = i128::from(b.reach_out()) + i128::from(half) + 2;
            dist2_point_segment(b.pos, eye, center).cmp_int(lim * lim) != Ordering::Greater
        };
        let bodies: Vec<(Viewer, (i32, i32))> = bystanders
            .iter()
            .filter(|b| !b.prone && b.body != attacker && b.body != target)
            .map(|b| b.body)
            .filter(near)
            .map(|b| (b, b.span(g)))
            .collect();
        let millis = if bodies.is_empty() {
            0
        } else {
            self.covered_millis(eye, target, &zs, |q, zs| {
                let hidden = zs
                    .iter()
                    .filter(|&&z| {
                        bodies
                            .iter()
                            .any(|&(b, span)| body_hides(b, span, (eye, ez), (q, z)))
                    })
                    .count();
                u64::try_from(hidden).unwrap_or(u64::MAX)
            })
        };
        let level = if millis >= PARTIAL_COVER_MILLIS {
            CoverLevel::Partial
        } else {
            CoverLevel::Open
        };
        CoverReading {
            millis,
            level,
            borderline: millis.abs_diff(PARTIAL_COVER_MILLIS) < BORDERLINE_COVER_MILLIS,
        }
    }

    /// CB11 (R80, GitLab 198): a cobertura com os muros, o chão e as outras peças. O Grid mede os muros e o chão
    /// ([`Sight::cover`]) e, à parte, os corpos ([`Sight::creature_cover`]), e fica com a leitura de nível maior;
    /// no empate, a dos muros. Como a dos corpos para em `Partial`, ela só é medida quando os muros dão `Open`, e
    /// nunca sobe a cobertura acima de parcial.
    pub fn cover_with_bystanders(
        &self,
        ground: Option<&Ground>,
        attacker: Viewer,
        target: Viewer,
        bystanders: &[Bystander],
    ) -> CoverReading {
        let walls = self.cover(ground, attacker, target);
        if walls.level >= CoverLevel::Partial {
            return walls;
        }
        let bodies = self.creature_cover(ground, attacker, target, bystanders);
        if bodies.level > walls.level {
            bodies
        } else {
            walls
        }
    }
}

/// Uma peça que pode estar no caminho da cobertura (CB11, R80): o corpo e se está Caída (a peça Caída não cobre).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bystander {
    pub body: Viewer,
    pub prone: bool,
}

/// O chão que conta (sem o plano), o lugar e a altura do olho do atacante e as alturas das fatias do corpo do alvo
/// ([`Sight::cover`]): fatias de 1 cm, ou [`COVER_SAMPLES_MAX`] fatias iguais no corpo mais alto que isso, cada uma
/// olhada no meio, arredondado como em [`column_heights`].
fn cover_slices(
    ground: Option<&Ground>,
    attacker: Viewer,
    target: Viewer,
) -> (Option<&Ground>, (Point, i32), Vec<i32>) {
    let g = ground.filter(|g| !g.is_flat());
    let (low, high) = target.span(g);
    let (tf, th) = (i64::from(low), i64::from(high) - i64::from(low));
    let n = th.min(COVER_SAMPLES_MAX);
    let zs = (0..n)
        .map(|k| i32::try_from(tf + ((2 * k + 1) * th + n).div_euclid(2 * n)).unwrap_or(i32::MAX))
        .collect();
    (g, attacker.eye(g), zs)
}

/// O corpo de `body`, que vai da altura `bottom` à `top`, tapa o raio
/// do olho (`eye`, `ez`) ao ponto (`to`, `z`): algum ponto do raio fica dentro dele, a borda incluída. De pé ou no teto, é o cilindro da base. A altura do
/// raio é linear, então os pontos dele na faixa do corpo são um pedaço `[lo / d, hi / d]`; no plano, o quadrado da
/// distância ao centro, ao longo do raio, é uma parábola, e o ponto mais perto do pedaço é o vértice dela preso ao
/// pedaço. Tudo em inteiros, sem raiz.
fn body_hides(
    body: Viewer,
    (bottom, top): (i32, i32),
    (eye, ez): (Point, i32),
    (to, z): (Point, i32),
) -> bool {
    if matches!(body.stance, Stance::Flat { .. }) {
        return body.crossed((eye, ez), (to, z));
    }
    // as alturas presas a ±2^20 cm, como no muro com base e topo
    let clamp = |v: i32| i128::from(v.clamp(-HEIGHT_CLAMP, HEIGHT_CLAMP));
    let (bottom, top) = (clamp(bottom), clamp(top));
    let (ez, dz) = (clamp(ez), clamp(z) - clamp(ez));
    let (mut lo, mut hi, d) = if dz == 0 {
        if bottom <= ez && ez <= top {
            (0, 1, 1)
        } else {
            return false;
        }
    } else if dz > 0 {
        (bottom - ez, top - ez, dz)
    } else {
        (ez - top, ez - bottom, -dz)
    };
    lo = lo.max(0);
    hi = hi.min(d);
    if lo > hi {
        return false;
    }
    let v = |p: Point| (i128::from(p.x()), i128::from(p.y()));
    let ((ex, ey), (qx, qy), (cx, cy)) = (v(eye), v(to), v(body.pos));
    let (wx, wy) = (ex - cx, ey - cy);
    let (rx, ry) = (qx - ex, qy - ey);
    let r = i128::from(body.radius);
    // o ponto do raio em t = a / b (b > 0) está no círculo: |w·b + a·(q − e)|² ≤ r²·b². Em i128 nada estoura (os
    // vetores até 2^17, o b até 2^35, os quadrados até cerca de 2^106)
    let inside = |a: i128, b: i128| {
        let (px, py) = (wx * b + rx * a, wy * b + ry * a);
        px * px + py * py <= r * r * b * b
    };
    let m = rx * rx + ry * ry;
    if m == 0 {
        return inside(0, 1);
    }
    // o vértice da parábola em t = n / m, preso em [lo / d, hi / d]
    let n = -(wx * rx + wy * ry);
    if n * d < lo * m {
        inside(lo, d)
    } else if n * d > hi * m {
        inside(hi, d)
    } else {
        inside(n, m)
    }
}

/// O corpo mais alto que isso, em cm, é olhado em `COVER_SAMPLES_MAX` fatias iguais por coluna, e não de 1 em 1 cm
/// ([`Sight::cover`]).
pub const COVER_SAMPLES_MAX: i64 = 256;

/// O nível da cobertura (CB11; combate.md:544 e :558).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CoverLevel {
    /// Sem cobertura: menos de 30% coberto.
    Open,
    /// Parcial (+2): de 30% a menos de 70%.
    Partial,
    /// Pesada (+4): 70% ou mais, e as peças se veem (em algum dos dois sentidos, CB3). Com 1000 milésimos, é o
    /// alvo que vê o atacante.
    Heavy,
    /// Total: nenhuma linha de visão.
    Total,
}

/// A medida da cobertura ([`Sight::cover`]): a fração coberta em milésimos, o nível e o aviso de limítrofe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverReading {
    pub millis: u32,
    pub level: CoverLevel,
    pub borderline: bool,
}

/// As 7 alturas de uma coluna da silhueta, do pé `foot` com o corpo de altura `height`: os meios de 7 faixas
/// iguais, `foot + (2k + 1)·height / 14`, arredondados ao inteiro mais perto, com o meio para cima.
pub fn column_heights(foot: i32, height: i32) -> [i32; 7] {
    let (f, h) = (i64::from(foot), i64::from(height.max(1)));
    core::array::from_fn(|k| {
        let k = i64::try_from(k).unwrap_or(0);
        i32::try_from(f + ((2 * k + 1) * h + 7).div_euclid(14)).unwrap_or(i32::MAX)
    })
}

/// O muro de base e topo tapa o raio do olho (`eye`, `ez`) ao ponto (`to`, `z`): algum ponto do raio com a
/// altura entre a base e o topo (fechados) fica a meia espessura do eixo ou menos. A altura do raio é linear,
/// então esses pontos são um pedaço `[lo, hi]` dele; e a distância ao eixo, ao longo do raio, é convexa: se as
/// pontas do pedaço ficam longe, o mais perto fica no meio dele, onde o raio cruza o eixo ou passa mais perto de
/// uma ponta do eixo. Tudo em inteiros, sem raiz.
fn hides_between(w: &Wall, eye: Point, ez: i32, to: Point, z: i32) -> bool {
    // as alturas presas a ±2^20 cm (o mapa vai a ±32.767): a ordem entre elas não muda, e as contas abaixo cabem
    // no `i128` (diferenças de altura até 2^21, produtos até cerca de 2^108)
    let clamp = |v: i32| i128::from(v.clamp(-HEIGHT_CLAMP, HEIGHT_CLAMP));
    let (base, top) = (clamp(w.base), clamp(w.top));
    let (ez, dz) = (clamp(ez), clamp(z) - clamp(ez));
    // o pedaço [lo / d, hi / d] de t, com d > 0
    let (mut lo, mut hi, d) = if dz == 0 {
        if base <= ez && ez <= top {
            (0, 1, 1)
        } else {
            return false;
        }
    } else if dz > 0 {
        (base - ez, top - ez, dz)
    } else {
        (ez - top, ez - base, -dz)
    };
    lo = lo.max(0);
    hi = hi.min(d);
    if lo > hi {
        return false;
    }
    let v = |p: Point| (i128::from(p.x()), i128::from(p.y()));
    let ((ex, ey), (qx, qy), (ax, ay), (bx, by)) = (v(eye), v(to), v(w.a), v(w.b));
    let (rx, ry) = (qx - ex, qy - ey);
    let (abx, aby) = (bx - ax, by - ay);
    let th = i128::from(w.thickness);
    let th2 = th * th;
    // a ponta do pedaço em t = n / d, vezes d, perto do eixo: 4·dist² <= th²
    let near = |n: i128| {
        let (px, py) = (ex * d + rx * n, ey * d + ry * n);
        let (vx, vy) = (px - ax * d, py - ay * d);
        let len2 = abx * abx + aby * aby;
        let u = vx * abx + vy * aby;
        if len2 == 0 || u <= 0 {
            return 4 * (vx * vx + vy * vy) <= th2 * d * d;
        }
        if u >= len2 * d {
            let (wx, wy) = (px - bx * d, py - by * d);
            return 4 * (wx * wx + wy * wy) <= th2 * d * d;
        }
        let c = vx * aby - vy * abx;
        4 * c * c <= th2 * d * d * len2
    };
    if near(lo) || near(hi) {
        return true;
    }
    // `n / m` (com m > 0) dentro de [lo / d, hi / d]
    let within = |n: i128, m: i128| n * d >= lo * m && n * d <= hi * m;
    // o raio cruza o eixo
    let den = rx * aby - ry * abx;
    if den != 0 {
        let (aex, aey) = (ax - ex, ay - ey);
        let (tn, sn) = (aex * aby - aey * abx, aex * ry - aey * rx);
        let (tn, sn, den) = if den > 0 {
            (tn, sn, den)
        } else {
            (-tn, -sn, -den)
        };
        if (0..=den).contains(&sn) && within(tn, den) {
            return true;
        }
    }
    // o raio passa mais perto de uma ponta do eixo no meio do pedaço
    let rr = rx * rx + ry * ry;
    rr > 0
        && [(ax, ay), (bx, by)].iter().any(|&(px, py)| {
            let (x, y) = (px - ex, py - ey);
            let c = x * ry - y * rx;
            within(x * rx + y * ry, rr) && 4 * c * c <= th2 * rr
        })
}

// O maior número da `thin_hides_between` não passa de `4·l²·d`, em que `l` é a maior diferença entre duas coordenadas e `d`, a maior
// entre duas alturas. Dá menos de 2^55, e o `i64` vai a 2^63. Se um dos limites crescer e a folga acabar, isto não compila.
//
// Os dois limites são de quem faz a conta, e não do mapa: o `Point` só existe em ±`COORD_MAX`, seja o olho, o ponto que se olha ou o
// vértice de um objeto (que o contorno e a queda também dão em `Point`), e toda altura entra presa a ±`HEIGHT_CLAMP`. Por isso nada
// chega à conta fora deles, e não há caso que precise voltar à de 128 bits. A espessura não entra: é zero.
const _: () = {
    let (l, d) = (2 * COORD_MAX as i128, 2 * HEIGHT_CLAMP as i128);
    assert!(4 * l * l * d < 1 << 55);
};

/// O [`hides_between`] do muro sem espessura, que é o lado de um objeto: a mesma conta, em `i64`, que no WebAssembly custa uma
/// fração do `i128`. Ela cabe porque sem espessura não sobra nenhum quadrado: a distância só serve se for zero.
///
/// Com o `l` e o `d` da conferência acima, e tudo medido a partir do olho: `rx·n` e `ax·d` vão a `l·d`, e `vx`, a `2·l·d`; `u`, a soma de
/// dois `vx·abx`, vai a `4·l²·d`, que é o maior. `len2`, `rr`, `den`, `tn` e `sn` vão a `2·l²`, e vezes `d`, a `2·l²·d`.
fn thin_hides_between(w: &Wall, eye: Point, ez: i32, to: Point, z: i32) -> bool {
    let clamp = |v: i32| i64::from(v.clamp(-HEIGHT_CLAMP, HEIGHT_CLAMP));
    let (base, top) = (clamp(w.base), clamp(w.top));
    let (ez, dz) = (clamp(ez), clamp(z) - clamp(ez));
    let (lo, hi, d) = match dz.cmp(&0) {
        Ordering::Equal if base <= ez && ez <= top => (0, 1, 1),
        Ordering::Equal => return false,
        Ordering::Greater => (base - ez, top - ez, dz),
        Ordering::Less => (ez - top, ez - base, -dz),
    };
    let (lo, hi) = (lo.max(0), hi.min(d));
    if lo > hi {
        return false;
    }
    let v = |p: Point| (i64::from(p.x() - eye.x()), i64::from(p.y() - eye.y()));
    // tudo a partir do olho
    let ((rx, ry), (ax, ay), (bx, by)) = (v(to), v(w.a), v(w.b));
    let (abx, aby) = (bx - ax, by - ay);
    let len2 = abx * abx + aby * aby;
    // a ponta do pedaço em t = n / d está no eixo
    let on = |n: i64| {
        let (vx, vy) = (rx * n - ax * d, ry * n - ay * d);
        let u = vx * abx + vy * aby;
        if len2 == 0 || u <= 0 {
            return vx == 0 && vy == 0;
        }
        if u >= len2 * d {
            return rx * n == bx * d && ry * n == by * d;
        }
        vx * aby == vy * abx
    };
    // a outra ponta não precisa: se ela está no eixo e esta não, o raio cruza o eixo, ou passa por uma ponta dele, no meio do pedaço
    if on(lo) {
        return true;
    }
    let within = |n: i64, m: i64| n * d >= lo * m && n * d <= hi * m;
    let den = rx * aby - ry * abx;
    if den != 0 {
        let (tn, sn) = (ax * aby - ay * abx, ax * ry - ay * rx);
        let (tn, sn, den) = if den > 0 {
            (tn, sn, den)
        } else {
            (-tn, -sn, -den)
        };
        if (0..=den).contains(&sn) && within(tn, den) {
            return true;
        }
    }
    let rr = rx * rx + ry * ry;
    rr > 0
        && [(ax, ay), (bx, by)]
            .iter()
            .any(|&(x, y)| x * ry == y * rx && within(x * rx + y * ry, rr))
}

/// O quadro das colunas da silhueta de centro `center` vista de `eye`: o vetor do olho ao centro e o
/// denominador `7·|d|`, com |d| arredondado ao inteiro mais perto; `None` com o mesmo centro.
fn column_frame(eye: Point, center: Point) -> Option<(i64, i64, i64)> {
    let (dx, dy) = (
        i64::from(center.x()) - i64::from(eye.x()),
        i64::from(center.y()) - i64::from(eye.y()),
    );
    let d2 = u64::try_from(dx * dx + dy * dy).unwrap_or(0);
    if d2 == 0 {
        return None;
    }
    // |d| arredondado ao inteiro mais perto: s ou s + 1 (d² > s² + s quer dizer d > s + 1/2)
    let s = d2.isqrt();
    let len = i64::try_from(if d2 - s * s > s { s + 1 } else { s }).unwrap_or(i64::MAX);
    Some((dx, dy, COLUMNS * len))
}

/// A coluna `j` (de 0 a 6) da silhueta de centro `center` e raio `radius`, no quadro dado por [`column_frame`];
/// `None` se o ponto não existe no mapa.
fn column_at(center: Point, radius: i32, (dx, dy, den): (i64, i64, i64), j: i64) -> Option<Point> {
    // arredondado ao mais perto, o meio para longe do zero
    let round = |n: i64| {
        let q = (2 * n.abs() + den) / (2 * den);
        if n < 0 { -q } else { q }
    };
    let clamp = |v: i64| i32::try_from(v.clamp(-i64::from(COORD_MAX), i64::from(COORD_MAX)));
    // deslocamento lateral (2j + 1 - 7)·r/7, na perpendicular (-dy, dx) dividida por |d|
    let off = (2 * j + 1 - COLUMNS) * i64::from(radius);
    let (Ok(x), Ok(y)) = (
        clamp(i64::from(center.x()) + round(-dy * off)),
        clamp(i64::from(center.y()) + round(dx * off)),
    ) else {
        return None;
    };
    Point::new(x, y).ok()
}

/// Os setores do índice de um olho: 16 por quadrante, pelo ângulo em losango (sem raiz nem ponto flutuante).
const SECTORS_PER_QUADRANT: i64 = 16;
const SECTORS: usize = 64;

/// Quantos muros cada setor guarda: os mais perto do olho.
const PER_SECTOR: usize = 6;

fn cross((ax, ay): (i64, i64), (bx, by): (i64, i64)) -> i64 {
    ax * by - ay * bx
}

/// O setor da direção `(x, y)` (não nula): o ângulo em losango, que cresce no sentido anti-horário como o
/// ângulo, a partir do eixo x, em 16 partes por quadrante.
fn sector((x, y): (i64, i64)) -> usize {
    let k = SECTORS_PER_QUADRANT;
    let (q, n, m) = if x > 0 && y >= 0 {
        (0, y, x + y)
    } else if x <= 0 && y > 0 {
        (1, -x, y - x)
    } else if x < 0 && y <= 0 {
        (2, -y, -x - y)
    } else {
        (3, x, x - y)
    };
    if m == 0 {
        return 0;
    }
    usize::try_from(q * k + n * k / m).unwrap_or(0)
}

/// O quadrado da distância do olho (na origem) ao segmento `a-b`, arredondado para baixo: só ordena os muros de
/// um setor, sem pesar na resposta.
fn reach2(a: (i64, i64), b: (i64, i64)) -> u64 {
    let len2 = |(x, y): (i64, i64)| i128::from(x) * i128::from(x) + i128::from(y) * i128::from(y);
    let ab = (b.0 - a.0, b.1 - a.1);
    let along = -(i128::from(a.0) * i128::from(ab.0) + i128::from(a.1) * i128::from(ab.1));
    let d2 = if along > 0 && along < len2(ab) {
        let c = i128::from(cross(a, b));
        c * c / len2(ab)
    } else {
        len2(a).min(len2(b))
    };
    u64::try_from(d2).unwrap_or(u64::MAX)
}

/// O índice de um olho ([`Sight::eye`]): os muros de altura cheia, com as pontas relativas ao olho, e em cada
/// setor de ângulo os mais perto dele. Prova, sem a conta do raio, que um muro tapa um ponto: o segmento do olho
/// ao ponto cruza o eixo do muro, e o muro que o eixo toca tapa em qualquer espessura e altura (é o `blocks`
/// com distância zero). Só diz "tapado com certeza": quando não acha o muro, quem chama faz a conta inteira.
#[derive(Debug, Clone)]
pub struct Eye {
    pos: Point,
    at: (i64, i64),
    walls: Vec<((i64, i64), (i64, i64))>,
    near: Vec<(u64, u32)>,
    /// O último muro que tapou: o primeiro a tentar, porque os vizinhos costumam ficar atrás do mesmo muro.
    last: Option<usize>,
}

impl Eye {
    /// O muro `k` tapa o ponto `d` (relativo ao olho): `d` está no cone das pontas (menor que meia volta) e
    /// na reta do muro ou além dela; então o segmento do olho a `d` cruza o eixo.
    fn shades(&self, k: usize, d: (i64, i64)) -> bool {
        let Some(&(a, b)) = self.walls.get(k) else {
            return false;
        };
        d != (0, 0)
            && cross(a, d) >= 0
            && cross(d, b) >= 0
            && cross((b.0 - a.0, b.1 - a.1), (d.0 - a.0, d.1 - a.1)) <= 0
    }

    /// Os muros do setor da direção `d`, os mais perto primeiro.
    fn candidates(&self, d: (i64, i64)) -> impl Iterator<Item = usize> + '_ {
        let k = sector(d);
        self.near
            .get(k * PER_SECTOR..(k + 1) * PER_SECTOR)
            .unwrap_or_default()
            .iter()
            .take_while(|&&(_, id)| id != u32::MAX)
            .filter_map(|&(_, id)| usize::try_from(id).ok())
    }

    /// Algum muro do índice tapa todos os pontos `ds` (relativos ao olho), tentando o último que tapou e os do
    /// setor de `toward`.
    fn shaded_all(&mut self, toward: (i64, i64), ds: &[(i64, i64)]) -> bool {
        let found = self
            .last
            .into_iter()
            .chain(self.candidates(toward))
            .find(|&k| ds.iter().all(|&d| self.shades(k, d)));
        if found.is_some() {
            self.last = found;
        }
        found.is_some()
    }

    /// Um muro de altura cheia tapa o ponto com certeza: o [`Sight::clear_with_height`] do olho até ele dá `false`. Com
    /// `false`, não se sabe.
    pub fn hides(&mut self, to: Point) -> bool {
        let d = (i64::from(to.x()) - self.at.0, i64::from(to.y()) - self.at.1);
        self.shaded_all(d, &[d])
    }

    /// Do olho, nenhuma das 7 colunas da silhueta de centro `center` e raio `radius` fica à vista: cada uma
    /// está atrás de um muro de altura cheia. Com `true`, a ida deste olho a essa peça no
    /// [`Sight::sees_with_height`] (e no [`Sight::sees`]) dá `false`, com qualquer chão, altura e muro de base
    /// e topo, porque esses só tapam mais. Com `false`, não se sabe: a conta é a do `Sight`.
    pub fn covers(&mut self, center: Point, radius: i32) -> bool {
        // o mesmo centro: a coluna conta como vista
        let Some(frame) = column_frame(self.pos, center) else {
            return false;
        };
        let (ex, ey) = self.at;
        let rel = move |p: Point| (i64::from(p.x()) - ex, i64::from(p.y()) - ey);
        let c = rel(center);
        // as 7 colunas ficam na caixa de meio lado `h` em volta do centro: o deslocamento é de até
        // 6r/7 · |d|/len mais meio do arredondamento, com |d| <= len + 1/2; até 1,07 com len >= 8, até 1,5 abaixo
        // (o recorte ao mapa só aproxima o ponto do centro)
        let r = i64::from(radius);
        let h = if frame.2 >= 8 * COLUMNS {
            r + 1
        } else {
            2 * r + 2
        };
        let corners = [
            (c.0 - h, c.1 - h),
            (c.0 + h, c.1 - h),
            (c.0 + h, c.1 + h),
            (c.0 - h, c.1 + h),
        ];
        // a região tapada por um muro (o cone e o lado de lá da reta) é convexa: os quatro cantos dentro dela
        // põem a caixa inteira
        if self.shaded_all(c, &corners) {
            return true;
        }
        // senão, coluna por coluna, cada uma com o seu muro; a coluna que não existe no mapa não é vista
        (0..COLUMNS).all(|j| {
            column_at(center, radius, frame, j).is_none_or(|q| {
                let d = rel(q);
                self.shaded_all(d, &[d])
            })
        })
    }
}

/// Uma peça para a visão com altura: o centro e o raio da base, o pé (a altura absoluta da base, em cm), a
/// altura do corpo (de pé, ou caída pela [`lying_height`]) e como ele se põe. Na parede e no teto o pé é o do apoio, e a altura, o
/// comprimento do corpo a partir dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewer {
    pub pos: Point,
    pub radius: i32,
    pub foot: i32,
    pub height: i32,
    pub stance: Stance,
}

/// A altura da peça caída (R73, A2): a menor entre a largura, o comprimento e a altura da ficha, no mínimo
/// 1 cm.
pub fn lying_height(width: i32, length: i32, height: i32) -> i32 {
    width.min(length).min(height).max(1)
}

type P = (i128, i128);

fn orient_s(a: P, b: P, c: P) -> i128 {
    (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
}

fn on_segment_s(p: P, a: P, b: P) -> bool {
    orient_s(a, b, p) == 0
        && a.0.min(b.0) <= p.0
        && p.0 <= a.0.max(b.0)
        && a.1.min(b.1) <= p.1
        && p.1 <= a.1.max(b.1)
}

/// O mesmo teste de `geometry::segments_cross`, em coordenadas escaladas.
fn cross_s(a: P, b: P, c: P, d: P) -> bool {
    let o1 = orient_s(a, b, c).signum();
    let o2 = orient_s(a, b, d).signum();
    let o3 = orient_s(c, d, a).signum();
    let o4 = orient_s(c, d, b).signum();
    if o1 * o2 < 0 && o3 * o4 < 0 {
        return true;
    }
    (o1 == 0 && on_segment_s(c, a, b))
        || (o2 == 0 && on_segment_s(d, a, b))
        || (o3 == 0 && on_segment_s(a, c, d))
        || (o4 == 0 && on_segment_s(b, c, d))
}

/// O ponto `p` fica a meia espessura do segmento `a-b` ou menos: 4·d² <= t², com `t2` = t².
fn near_s(p: P, a: P, b: P, t2: i128) -> bool {
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let (apx, apy) = (p.0 - a.0, p.1 - a.1);
    let den = abx * abx + aby * aby;
    let t = apx * abx + apy * aby;
    if den == 0 || t <= 0 {
        return 4 * (apx * apx + apy * apy) <= t2;
    }
    if t >= den {
        let (bpx, bpy) = (p.0 - b.0, p.1 - b.1);
        return 4 * (bpx * bpx + bpy * bpy) <= t2;
    }
    // |ap|² - t²/den <= t2/4, multiplicado por 4·den
    4 * ((apx * apx + apy * apy) * den - t * t) <= t2 * den
}

/// `Sight::blocks` em coordenadas vezes `scale`: o muro tapa se o segmento `p-q` o cruza ou passa a meia
/// espessura do eixo dele ou menos. As contas cabem no `i128`: diferenças escaladas até cerca de 2^24,
/// produtos de quatro delas até cerca de 2^97.
fn blocks_scaled(w: &Wall, p: P, q: P, scale: i128) -> bool {
    let pt = |v: Point| (i128::from(v.x()) * scale, i128::from(v.y()) * scale);
    let (a, b) = (pt(w.a), pt(w.b));
    let t = i128::from(w.thickness) * scale;
    let t2 = t * t;
    cross_s(p, q, a, b)
        || near_s(p, a, b, t2)
        || near_s(q, a, b, t2)
        || near_s(a, p, q, t2)
        || near_s(b, p, q, t2)
}

#[cfg(test)]
mod tests {
    use super::{
        HEIGHT_CLAMP, Sight, Viewer, blocks_scaled, column_heights, hides_between,
        thin_hides_between,
    };
    use crate::geometry::{COORD_MAX, Point};
    use crate::ground::{Ground, GroundLevel, Slope};
    use crate::path::Wall;
    use crate::stance::Stance;
    use proptest::prelude::*;

    #[allow(clippy::panic)]
    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| panic!("ponto"))
    }

    /// O muro sem espessura de `a` a `b`, com a base e o topo.
    #[allow(clippy::panic)]
    fn thin(a: Point, b: Point, (base, top): (i32, i32)) -> Wall {
        Wall::new(a, b, 0)
            .and_then(|w| w.with_heights(base, top))
            .unwrap_or_else(|_| panic!("muro"))
    }

    /// As duas contas do muro sem espessura respondem o mesmo; devolve a resposta.
    fn both(w: &Wall, (eye, ez): (Point, i32), (to, z): (Point, i32)) -> bool {
        let wide = hides_between(w, eye, ez, to, z);
        let narrow = thin_hides_between(w, eye, ez, to, z);
        assert_eq!(narrow, wide, "{w:?}, de {eye:?} a {ez} até {to:?} a {z}");
        narrow
    }

    /// Todos os raios e muros de uma grade de 3 por 3, com alturas abaixo, rentes, dentro e acima do muro. Passam por aqui todas
    /// as bordas: o raio que toca a ponta, o que acaba no lado, o colinear, o olho em cima da linha ou do muro, a altura rente ao
    /// topo e à base, o raio e o muro de comprimento zero.
    #[test]
    fn the_thin_wall_gives_the_same_on_every_edge() {
        let at = |k: i32| p(k % 3, k / 3);
        let mut hidden = [0_u32; 2];
        for k in 0..9 * 9 * 9 * 9 {
            let [a, b, eye, to] = [k % 9, k / 9 % 9, k / 81 % 9, k / 729].map(at);
            let w = thin(a, b, (0, 2));
            for (ez, z) in (-1..=3).flat_map(|ez| (-1..=3).map(move |z| (ez, z))) {
                hidden[usize::from(both(&w, (eye, ez), (to, z)))] += 1;
            }
        }
        assert!(hidden.iter().all(|&n| n > 10_000), "{hidden:?}");
        // cada borda, pelo nome
        let w = thin(p(0, 0), p(2, 0), (0, 2));
        for (what, eye, to, want) in [
            ("toca a ponta", (p(2, 1), 1), (p(2, -1), 1), true),
            ("passa ao lado da ponta", (p(3, 1), 1), (p(3, -1), 1), false),
            ("acaba no lado", (p(1, 1), 1), (p(1, 0), 1), true),
            ("colinear", (p(-1, 0), 1), (p(3, 0), 1), true),
            (
                "colinear, antes do muro",
                (p(-2, 0), 1),
                (p(-1, 0), 1),
                false,
            ),
            ("o olho em cima do muro", (p(1, 0), 1), (p(1, 1), 1), true),
            ("rente ao topo", (p(1, 1), 2), (p(1, -1), 2), true),
            ("logo acima do topo", (p(1, 1), 3), (p(1, -1), 3), false),
            ("rente à base", (p(1, 1), 0), (p(1, -1), 0), true),
            ("desce ao topo no lado", (p(1, 1), 3), (p(1, -1), 1), true),
            ("sem comprimento, no muro", (p(1, 0), 1), (p(1, 0), 1), true),
            ("sem comprimento, fora", (p(1, 1), 1), (p(1, 1), 1), false),
        ] {
            assert_eq!(both(&w, eye, to), want, "{what}");
        }
    }

    /// Nos cantos do que um ponto e uma altura podem ser, a conta não estoura, e dá o mesmo que a larga. No perfil de
    /// desenvolvimento a soma conferida acusa o estouro; no de entrega, sem ela, quem o acusa é a resposta diferente.
    #[test]
    fn the_thin_wall_fits_at_the_largest_numbers() {
        let far = [-COORD_MAX, 1, COORD_MAX];
        let at = |k: usize| p(far[k % 3], far[k / 3]);
        let high = [i32::MIN, -HEIGHT_CLAMP, 0, HEIGHT_CLAMP, i32::MAX];
        for k in 0..9 * 9 * 9 * 9 {
            let [a, b, eye, to] = [k % 9, k / 9 % 9, k / 81 % 9, k / 729].map(at);
            for heights in [(-HEIGHT_CLAMP, HEIGHT_CLAMP), (-1, 0), (i32::MIN, 1)] {
                let w = thin(a, b, heights);
                for (ez, z) in high.iter().flat_map(|&ez| high.map(|z| (ez, z))) {
                    both(&w, (eye, ez), (to, z));
                }
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        // as duas contas do muro sem espessura, longe e perto: as pontas do raio saem dos vértices, de um passo ao lado deles, do meio
        // do muro, ou de qualquer lugar
        #[test]
        fn the_thin_wall_gives_the_same_anywhere(
            small in any::<bool>(),
            raw in proptest::array::uniform8(-COORD_MAX..=COORD_MAX),
            (from, till) in (0_u8..12, 0_u8..12),
            (base, span) in (-300_i32..=300, 1_i32..=300),
            (ez, z) in (-700_i32..=700, -700_i32..=700),
            flush in 0_u8..6,
        ) {
            let [ax, ay, bx, by, ex, ey, qx, qy] = raw.map(|v| if small { v % 200 } else { v });
            let (a, b) = (p(ax, ay), p(bx, by));
            let near = |k: u8, other: Point| match k {
                0 => a,
                1 => b,
                2 => p((ax + 1).min(COORD_MAX), ay),
                3 => p(bx, (by - 1).max(-COORD_MAX)),
                4 => p(ax.midpoint(bx), ay.midpoint(by)),
                _ => other,
            };
            let (ez, z) = match flush {
                0 => (base + span, base + span),
                1 => (ez, base + span),
                2 => (ez, base),
                3 => (base + span + 1, base + span + 1),
                _ => (ez, z),
            };
            let w = thin(a, b, (base, base + span));
            both(&w, (near(from, p(ex, ey)), ez), (near(till, p(qx, qy)), z));
        }

        // o muro de base e topo tapa o raio exatamente quando o pedaço do raio entre a base e o topo (achado à
        // parte, em frações) encosta na cápsula do muro, pela conta escalada da área
        #[test]
        fn a_wall_with_heights_hides_the_part_of_the_ray_between_them(
            (ax, ay, bx, by) in (0_i32..=12, 0_i32..=12, 0_i32..=12, 0_i32..=12),
            (ex, ey, qx, qy) in (0_i32..=12, 0_i32..=12, 0_i32..=12, 0_i32..=12),
            thickness in 0_i32..=6,
            (base, span) in (-20_i32..=20, 1_i32..=20),
            (ez, z) in (-25_i32..=25, -25_i32..=25),
        ) {
            if (ax, ay) == (bx, by) {
                return Ok(());
            }
            #[allow(clippy::panic)]
            let w = Wall::new(p(ax, ay), p(bx, by), thickness)
                .and_then(|w| w.with_heights(base, base + span))
                .unwrap_or_else(|_| panic!("muro"));
            let (e, q) = (p(ex, ey), p(qx, qy));
            // t em [lo/d, hi/d], pelas duas desigualdades da altura, uma a uma
            let (top, dz) = (base + span, z - ez);
            let ts: Vec<(i32, i32)> = (0..=2 * 60)
                .map(|k| (k, 2 * 60))
                .filter(|&(n, d)| {
                    let alt2 = ez * d + dz * n; // altura · d
                    base * d <= alt2 && alt2 <= top * d
                })
                .collect();
            let want_coarse = ts.iter().any(|&(n, d)| {
                let s = |v: Point, o: Point, n: i32| (
                    i128::from(o.x()) * i128::from(d) + i128::from(v.x() - o.x()) * i128::from(n),
                    i128::from(o.y()) * i128::from(d) + i128::from(v.y() - o.y()) * i128::from(n),
                );
                let pt = s(q, e, n);
                blocks_scaled(&w, pt, pt, i128::from(d))
            });
            // o pedaço exato
            let (lo, hi, d) = if dz == 0 {
                if base <= ez && ez <= top { (0, 1, 1) } else { (1, 0, 1) }
            } else if dz > 0 {
                (base - ez, top - ez, dz)
            } else {
                (ez - top, ez - base, -dz)
            };
            let (lo, hi) = (lo.max(0), hi.min(d));
            let want = lo <= hi && {
                let s = |n: i32| (
                    i128::from(e.x()) * i128::from(d) + i128::from(q.x() - e.x()) * i128::from(n),
                    i128::from(e.y()) * i128::from(d) + i128::from(q.y() - e.y()) * i128::from(n),
                );
                blocks_scaled(&w, s(lo), s(hi), i128::from(d))
            };
            let got = hides_between(&w, e, ez, q, z);
            prop_assert_eq!(got, want);
            // um ponto sorteado do raio que encosta já tapa
            if want_coarse {
                prop_assert!(got);
            }
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2048))]

        // o raio de ponto a ponto monta a visão das peças: uma vê a outra se e só se, num sentido ou no outro, o
        // raio do olho chega a algum dos 49 pontos da silhueta
        #[test]
        fn the_point_ray_builds_the_piece_sight(
            (ax, ay, bx, by) in (0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=1000),
            (fa, fb) in (0_i32..=300, 0_i32..=300),
            (ha, hb) in (1_i32..=400, 1_i32..=400),
            levels in prop::collection::vec((0_i32..=1000, 1_i32..=300, 0_i32..=500, any::<bool>()), 0..4),
            walls in prop::collection::vec((0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=1000, 0_i32..=300, 1_i32..=300, any::<bool>()), 0..3),
        ) {
            let g = Ground::new(levels.iter().map(|&(x0, w, z, ramp)| {
                let rect = vec![p(x0, 0), p(x0 + w, 0), p(x0 + w, 1000), p(x0, 1000)];
                let slope = if ramp {
                    Slope::Ramp { from: p(x0, 500), z_from: 0, to: p(x0 + w, 500), z_to: z }
                } else {
                    Slope::Flat(z)
                };
                GroundLevel::new(rect, slope)
            }).collect());
            let ws: Vec<Wall> = walls.iter().filter_map(|&(x0, y0, x1, y1, base, tall, full)| {
                let w = Wall::new(p(x0, y0), p(x1, y1), 10).ok()?;
                if full { Some(w) } else { w.with_heights(base, base + tall).ok() }
            }).collect();
            let s = Sight::new(&ws);
            let (pa, pb) = (p(ax, ay), p(bx, by));
            let a = Viewer { pos: pa, radius: 25, foot: fa.max(g.surface_ceil(pa)), height: ha, stance: Stance::Upright };
            let b = Viewer { pos: pb, radius: 25, foot: fb.max(g.surface_ceil(pb)), height: hb, stance: Stance::Upright };
            let one_way = |f: Viewer, t: Viewer| {
                let hs = column_heights(t.foot, t.height);
                s.any_column(f.pos, t.pos, t.radius, |q| {
                    hs.iter().any(|&z| s.clear_with_height(Some(&g), f.pos, f.foot + f.height, q, z))
                })
            };
            prop_assert_eq!(s.sees_with_height(Some(&g), a, b), one_way(a, b) || one_way(b, a));
        }
    }
}
