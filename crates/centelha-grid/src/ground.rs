//! CB10: a altura do chão, o degrau e a descida (fatia 5a; R63, R70 e R73).
//!
//! O chão é feito de níveis: polígonos com uma altura constante (piso, plataforma, fosso) ou com uma rampa (um
//! plano inclinado ao longo de um eixo). Fora de todos os níveis, o chão fica na altura 0. Quando dois níveis se
//! sobrepõem, vale o que vem **depois** na lista, também na borda (P2: a borda pertence à região). As alturas são
//! centímetros inteiros; na rampa, a altura num ponto é arredondada para baixo.
//!
//! Os números do corpo escalam pela altura da peça (`h`, em cm, no mínimo 1), com a referência de 170 cm (R70):
//!
//! - degrau que a peça sobe andando: 50 cm na referência, `50·h/170` arredondado para baixo, no mínimo 1 cm;
//! - descida que ainda é andar: 2 m na referência (R73, pergunta A4), `200·h/170` para baixo, no mínimo 1 cm.
//!   Acima disso, a peça declara "saltar para baixo" (a queda, que é do motor de regras).
//!
//! O caminho é conferido na divisa entre dois níveis: a diferença de altura no ponto em que o trecho a cruza.
//! Dentro de um nível a altura é contínua (constante ou a rampa), então nada mais precisa ser conferido. A
//! lateral de uma rampa é uma divisa como as outras: barra se a diferença passar do degrau.

use crate::geometry::Point;
use core::cmp::Ordering;
use std::collections::BTreeSet;

use crate::path::{Param, cuts, inside_at};

/// O meio entre dois pontos do trecho.
fn mid(p: Param, q: Param) -> Param {
    Param {
        n: p.n * q.d + q.n * p.d,
        d: 2 * p.d * q.d,
    }
}

/// Um nível visto ao longo de um trecho: os cortes do trecho com os lados dele (com as pontas 0 e 1, em ordem),
/// se cada corte está no nível e se cada pedaço entre dois cortes seguidos está. Entre dois cortes seguidos o
/// trecho não cruza a borda, então o pedaço inteiro fica dentro ou fora.
struct Strip {
    cuts: Vec<Param>,
    at: Vec<bool>,
    between: Vec<bool>,
}

impl Strip {
    fn new(a: Point, b: Point, polygon: &[Point]) -> Self {
        let ends = [Param { n: 0, d: 1 }, Param { n: 1, d: 1 }];
        let mut c = ends.to_vec();
        cuts(a, b, polygon, &mut c);
        // `sort_params` é por inserção, O(n²): aqui um nível pode ter mil cortes num trecho
        c.sort_unstable_by(|p, q| p.cmp(*q));
        c.dedup_by(|p, q| p.cmp(*q) == Ordering::Equal);
        // um corte de verdade está sobre um lado, então na borda, que é do nível (P2); só as pontas do trecho
        // precisam da conta
        let at = c
            .iter()
            .map(|&t| {
                !ends.iter().any(|e| e.cmp(t) == Ordering::Equal) || inside_at(a, b, t, polygon)
            })
            .collect();
        let mids: Vec<Param> = c.windows(2).map(|w| mid(w[0], w[1])).collect();
        let between = inside_all(a, b, polygon, &mids);
        Self {
            cuts: c,
            at,
            between,
        }
    }
}

/// A faixa dos `mids` (em ordem ao longo do trecho) em que vale `f`, que é monótona ao longo do trecho: o
/// começo, o fim, tudo ou nada.
fn range_of(mids: &[Param], f: impl Fn(Param) -> bool) -> (usize, usize) {
    match mids.first() {
        None => (0, 0),
        Some(&first) if f(first) => (0, mids.partition_point(|&t| f(t))),
        Some(_) => (mids.partition_point(|&t| !f(t)), mids.len()),
    }
}

/// Se cada ponto `mids` do trecho `a-b` (em ordem, nenhum sobre um corte do trecho com os lados) está no
/// polígono, com a mesma conta de `inside_at`, mas de uma vez: cada lado inverte a paridade numa faixa seguida
/// dos pontos, porque as três condições do lado (a altura do ponto entre as das pontas, e o lado da reta) são
/// lineares ao longo do trecho. Um lado na mesma reta do trecho não inverte nada, e os pontos sobre ele estão na
/// borda. O custo é o dos lados vezes o logaritmo dos pontos, e não o produto dos dois.
fn inside_all(a: Point, b: Point, polygon: &[Point], mids: &[Param]) -> Vec<bool> {
    let m = mids.len();
    let mut flip = vec![false; m + 1];
    let mut on_edge = vec![0_i64; m + 1];
    let (ax, ay) = (i128::from(a.x()), i128::from(a.y()));
    let (rx, ry) = (i128::from(b.x()) - ax, i128::from(b.y()) - ay);
    let px = |t: Param| ax * t.d + rx * t.n;
    let py = |t: Param| ay * t.d + ry * t.n;
    let n = polygon.len();
    for i in 0..n {
        let (c, d) = (polygon[i], polygon[(i + 1) % n]);
        let (cx, cy, dx, dy) = (
            i128::from(c.x()),
            i128::from(c.y()),
            i128::from(d.x()),
            i128::from(d.y()),
        );
        let (sx, sy) = (dx - cx, dy - cy);
        // orient(c, d, P)·t.d = cross(s, a - c)·t.d + cross(s, r)·t.n, como em `inside_at`
        let (k0, k1) = (sx * (ay - cy) - sy * (ax - cx), sx * ry - sy * rx);
        let o = |t: Param| k0 * t.d + k1 * t.n;
        let (lo, hi) = if k0 == 0 && k1 == 0 {
            // na mesma reta: a borda são os pontos dentro da caixa do lado
            let parts = [
                range_of(mids, |t| cx.min(dx) * t.d <= px(t)),
                range_of(mids, |t| px(t) <= cx.max(dx) * t.d),
                range_of(mids, |t| cy.min(dy) * t.d <= py(t)),
                range_of(mids, |t| py(t) <= cy.max(dy) * t.d),
            ];
            let (lo, hi) = intersect(&parts);
            if lo < hi {
                on_edge[lo] += 1;
                on_edge[hi] -= 1;
            }
            continue;
        } else if cy < dy {
            // o lado que sobe conta com o ponto à esquerda
            intersect(&[
                range_of(mids, |t| cy * t.d <= py(t)),
                range_of(mids, |t| py(t) < dy * t.d),
                range_of(mids, |t| o(t) > 0),
            ])
        } else if dy < cy {
            // o que desce, à direita
            intersect(&[
                range_of(mids, |t| dy * t.d <= py(t)),
                range_of(mids, |t| py(t) < cy * t.d),
                range_of(mids, |t| o(t) < 0),
            ])
        } else {
            continue; // o lado deitado nunca conta
        };
        if lo < hi {
            flip[lo] ^= true;
            flip[hi] ^= true;
        }
    }
    let (mut inside, mut edge) = (false, 0_i64);
    (0..m)
        .map(|k| {
            inside ^= flip[k];
            edge += on_edge[k];
            inside || edge > 0
        })
        .collect()
}

/// A interseção de faixas.
fn intersect(parts: &[(usize, usize)]) -> (usize, usize) {
    parts
        .iter()
        .fold((0, usize::MAX), |(lo, hi), &(a, b)| (lo.max(a), hi.min(b)))
}

/// A altura de referência dos números do corpo (R70, CB10), em cm.
pub const REFERENCE_HEIGHT_CM: i32 = 170;

/// O degrau na referência (CB10), em cm.
pub const STEP_UP_REF_CM: i32 = 50;

/// A descida que ainda é andar, na referência (R73, A4), em cm.
pub const STEP_DOWN_REF_CM: i32 = 200;

/// `reference · h / 170`, arredondado para baixo, no mínimo 1 cm; `h` vale no mínimo 1.
fn scaled_down(reference: i32, height: i32) -> i32 {
    let h = i64::from(height.max(1));
    let v = i64::from(reference) * h / i64::from(REFERENCE_HEIGHT_CM);
    i32::try_from(v).unwrap_or(i32::MAX).max(1)
}

/// O degrau que a peça de altura `height` sobe andando (CB10), em cm.
pub fn step_up_cm(height: i32) -> i32 {
    scaled_down(STEP_UP_REF_CM, height)
}

/// A maior descida que a peça de altura `height` faz andando (R73, A4), em cm. Acima dela, é salto.
pub fn step_down_cm(height: i32) -> i32 {
    scaled_down(STEP_DOWN_REF_CM, height)
}

/// Como a altura varia dentro de um nível.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    /// Constante.
    Flat(i32),
    /// Uma rampa: `z_from` no ponto `from`, `z_to` no ponto `to`, linear ao longo do eixo `from-to` e constante
    /// fora dele (antes de `from` vale `z_from`, depois de `to` vale `z_to`). `from` e `to` são diferentes.
    Ramp {
        /// O começo do eixo.
        from: Point,
        /// A altura no começo.
        z_from: i32,
        /// O fim do eixo.
        to: Point,
        /// A altura no fim.
        z_to: i32,
    },
}

/// Um nível do chão: o polígono e a altura dentro dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundLevel {
    polygon: Vec<Point>,
    slope: Slope,
    /// A caixa do polígono (x mínimo, y mínimo, x máximo, y máximo): só poupa conta, nunca muda a resposta.
    bbox: (i32, i32, i32, i32),
}

impl GroundLevel {
    /// O nível com o polígono (simples, conferido por quem chama, como o `Map`) e a altura.
    pub fn new(polygon: Vec<Point>, slope: Slope) -> Self {
        let bbox = polygon.iter().fold(
            (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
            |(x0, y0, x1, y1), p| (x0.min(p.x()), y0.min(p.y()), x1.max(p.x()), y1.max(p.y())),
        );
        Self {
            polygon,
            slope,
            bbox,
        }
    }

    /// Se a caixa do nível encosta na caixa do trecho `a-b` (borda incluída).
    fn meets_box(&self, a: Point, b: Point) -> bool {
        let (x0, y0, x1, y1) = self.bbox;
        a.x().max(b.x()) >= x0
            && a.x().min(b.x()) <= x1
            && a.y().max(b.y()) >= y0
            && a.y().min(b.y()) <= y1
    }

    /// O polígono.
    pub fn polygon(&self) -> &[Point] {
        &self.polygon
    }

    /// Como a altura varia.
    pub fn slope(&self) -> Slope {
        self.slope
    }

    /// A altura no ponto `(px/d, py/d)`, com `d > 0`, arredondada para baixo.
    fn z_scaled(&self, px: i128, py: i128, d: i128) -> i32 {
        match self.slope {
            Slope::Flat(z) => z,
            Slope::Ramp {
                from,
                z_from,
                to,
                z_to,
            } => {
                let (vx, vy) = (
                    i128::from(to.x()) - i128::from(from.x()),
                    i128::from(to.y()) - i128::from(from.y()),
                );
                // t = dot(P - from, v) / |v|², com P = (px, py)/d: numerador e denominador multiplicados por d
                let num =
                    (px - i128::from(from.x()) * d) * vx + (py - i128::from(from.y()) * d) * vy;
                let den = (vx * vx + vy * vy) * d;
                if den <= 0 || num <= 0 {
                    return z_from;
                }
                if num >= den {
                    return z_to;
                }
                let dz = i128::from(z_to) - i128::from(z_from);
                let z = i128::from(z_from) + (dz * num).div_euclid(den);
                i32::try_from(z).unwrap_or(z_from)
            }
        }
    }
}

/// O chão inteiro: os níveis, em ordem (o último que contém o ponto vale).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ground {
    levels: Vec<GroundLevel>,
}

/// Por que o caminho não sobe ou não desce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClimbRefusal {
    /// O trecho (do ponto `i` ao `i + 1`).
    pub segment: u32,
    /// A diferença de altura na divisa, em cm: positiva para cima, negativa para baixo.
    pub rise: i32,
}

impl Ground {
    /// O chão com os níveis dados.
    pub fn new(levels: Vec<GroundLevel>) -> Self {
        Self { levels }
    }

    /// Os níveis, na ordem.
    pub fn levels(&self) -> &[GroundLevel] {
        &self.levels
    }

    /// Sem nenhum nível (todo o chão na altura 0).
    pub fn is_flat(&self) -> bool {
        self.levels.is_empty()
    }

    /// O nível que vale no ponto (o último dos níveis `near` que o contém, borda incluída), ou `None` no chão de
    /// fora. `near` está em ordem crescente e traz todo nível cuja caixa encosta no trecho `a-b`.
    fn level_at(&self, near: &[usize], a: Point, b: Point, t: Param) -> Option<usize> {
        near.iter()
            .rev()
            .copied()
            .find(|&i| inside_at(a, b, t, &self.levels[i].polygon))
    }

    /// Os níveis cuja caixa encosta na caixa do trecho `a-b`, em ordem: os outros não tocam o trecho.
    fn near(&self, a: Point, b: Point) -> Vec<usize> {
        (0..self.levels.len())
            .filter(|&i| self.levels[i].meets_box(a, b))
            .collect()
    }

    /// A altura do nível `level` (ou do chão de fora) no ponto `a + (b - a)·t`.
    fn z_of(&self, level: Option<usize>, a: Point, b: Point, t: Param) -> i32 {
        let Some(i) = level else { return 0 };
        let (rx, ry) = (
            i128::from(b.x()) - i128::from(a.x()),
            i128::from(b.y()) - i128::from(a.y()),
        );
        let px = i128::from(a.x()) * t.d + rx * t.n;
        let py = i128::from(a.y()) * t.d + ry * t.n;
        self.levels[i].z_scaled(px, py, t.d)
    }

    /// A altura do chão no ponto, em cm.
    pub fn floor_at(&self, p: Point) -> i32 {
        let t = Param { n: 0, d: 1 };
        self.z_of(self.level_at(&self.near(p, p), p, p, t), p, p, t)
    }

    /// CB10: confere o caminho da peça de altura `height` contra as divisas do chão. Cada vez que um trecho passa
    /// de um nível a outro, a diferença de altura no ponto da divisa precisa caber no degrau (para cima) e na
    /// descida (para baixo). Devolve a primeira divisa que não cabe.
    ///
    /// O nível é olhado em cada corte do trecho com os lados dos polígonos e no meio de cada pedaço entre dois
    /// cortes, em ordem. O ponto do corte entra sozinho porque a borda pertence ao nível (P2): a ponta que para na
    /// beira já subiu, e o trecho que só encosta no canto de um nível passa por ele, do mesmo jeito que o trecho
    /// que para exatamente nesse canto. Assim, o que barra um trecho barra todo trecho mais longo na mesma reta, e
    /// a busca do Tick pode cortar ao meio.
    pub fn check_climb(&self, height: i32, points: &[Point]) -> Result<(), ClimbRefusal> {
        if self.levels.is_empty() {
            return Ok(());
        }
        let (up, down) = (step_up_cm(height), step_down_cm(height));
        for (i, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let near = self.near(a, b);
            if near.is_empty() {
                continue; // o trecho todo no chão de fora
            }
            let strips: Vec<Strip> = near
                .iter()
                .map(|&l| Strip::new(a, b, &self.levels[l].polygon))
                .collect();
            let mut params: Vec<Param> =
                strips.iter().flat_map(|s| s.cuts.iter().copied()).collect();
            params.sort_unstable_by(|p, q| p.cmp(*q));
            params.dedup_by(|p, q| p.cmp(*q) == Ordering::Equal);
            // os pontos olhados, em ordem: o corte `g` é o ponto `2g`, e o meio entre os cortes `g` e `g + 1` é o
            // ponto `2g + 1`. Cada nível só muda nos próprios cortes: no corte e no pedaço que começa nele
            let mut changes: Vec<(usize, usize, bool)> = Vec::new();
            for (k, s) in strips.iter().enumerate() {
                for (j, &t) in s.cuts.iter().enumerate() {
                    let g = params.binary_search_by(|p| p.cmp(t)).unwrap_or_else(|g| g);
                    changes.push((2 * g, k, s.at[j]));
                    if let Some(&inside) = s.between.get(j) {
                        changes.push((2 * g + 1, k, inside));
                    }
                }
            }
            changes.sort_unstable();
            // os níveis em que o ponto está, pela posição em `near`: vale o maior
            let mut holding: BTreeSet<usize> = BTreeSet::new();
            let mut next = changes.iter().peekable();
            let mut before = None;
            for e in 0..2 * params.len() - 1 {
                while let Some(&&(_, k, inside)) = next.peek().filter(|c| c.0 == e) {
                    if inside {
                        holding.insert(k);
                    } else {
                        holding.remove(&k);
                    }
                    next.next();
                }
                let after = holding.last().map(|&k| near[k]);
                // a divisa entre um corte e o pedaço que começa nele é o corte; entre o pedaço e o corte do fim,
                // é esse corte
                if e > 0 && after != before {
                    let at = params[e / 2];
                    self.climb(i, up, down, (before, after), a, b, at)?;
                }
                before = after;
            }
        }
        Ok(())
    }

    /// Confere a divisa entre os níveis `before` e `after` no ponto `at` do trecho `i`.
    #[allow(clippy::too_many_arguments)]
    fn climb(
        &self,
        i: usize,
        up: i32,
        down: i32,
        (before, after): (Option<usize>, Option<usize>),
        a: Point,
        b: Point,
        at: Param,
    ) -> Result<(), ClimbRefusal> {
        let rise = i64::from(self.z_of(after, a, b, at)) - i64::from(self.z_of(before, a, b, at));
        if rise > i64::from(up) || -rise > i64::from(down) {
            return Err(ClimbRefusal {
                segment: u32::try_from(i).unwrap_or(u32::MAX),
                rise: i32::try_from(rise).unwrap_or(if rise > 0 { i32::MAX } else { i32::MIN }),
            });
        }
        Ok(())
    }

    /// A mesma conferência, olhando todos os níveis em cada ponto, sem as faixas: a referência dos testes.
    #[cfg(test)]
    fn check_climb_naive(&self, height: i32, points: &[Point]) -> Result<(), ClimbRefusal> {
        let (up, down) = (step_up_cm(height), step_down_cm(height));
        let all: Vec<usize> = (0..self.levels.len()).collect();
        for (i, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let mut params = vec![Param { n: 0, d: 1 }, Param { n: 1, d: 1 }];
            for level in &self.levels {
                cuts(a, b, &level.polygon, &mut params);
            }
            crate::path::sort_params(&mut params);
            params.dedup_by(|p, q| p.cmp(*q) == Ordering::Equal);
            let mut before = self.level_at(&all, a, b, params[0]);
            for w in params.windows(2) {
                let (p, q) = (w[0], w[1]);
                for (t, at) in [(mid(p, q), p), (q, q)] {
                    let after = self.level_at(&all, a, b, t);
                    if after != before {
                        self.climb(i, up, down, (before, after), a, b, at)?;
                    }
                    before = after;
                }
            }
        }
        Ok(())
    }

    /// A altura da queda de quem sai de `from` e chega ao chão em `to`, em cm: a diferença entre as bases (CB10),
    /// nunca negativa. O dano e a altura segura de cada criatura são do motor de regras (R73, A7).
    pub fn fall_height(&self, from_foot: i32, to: Point) -> i32 {
        (i64::from(from_foot) - i64::from(self.floor_at(to)))
            .clamp(0, i64::from(i32::MAX))
            .try_into()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Ground, GroundLevel, Slope, Strip, mid};
    use crate::geometry::Point;
    use crate::path::inside_at;
    use proptest::prelude::*;

    #[allow(clippy::panic)]
    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| panic!("ponto"))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4096))]

        // as faixas dão a mesma resposta, divisa por divisa, que olhar todos os níveis em todo ponto: níveis
        // pequenos numa grade estreita, para o trecho cair muito em canto, lado e borda
        #[test]
        fn strips_match_the_naive_check(
            levels in prop::collection::vec(
                (prop::collection::vec((0_i32..=8, 0_i32..=8), 3..6), -300_i32..=300, any::<bool>()),
                1..5,
            ),
            path in prop::collection::vec((0_i32..=10, 0_i32..=10), 2..5),
            h in 1_i32..=400,
        ) {
            // polígonos quaisquer (até com lados que se cruzam): as duas contas têm de dar o mesmo mesmo assim
            let g = Ground::new(levels.iter().map(|(pts, z, ramp)| {
                let poly: Vec<Point> = pts.iter().map(|&(x, y)| p(2 * x, 2 * y)).collect();
                let slope = if *ramp && poly[0] != poly[1] {
                    Slope::Ramp { from: poly[0], z_from: 0, to: poly[1], z_to: *z }
                } else {
                    Slope::Flat(*z)
                };
                GroundLevel::new(poly, slope)
            }).collect());
            let pts: Vec<Point> = path.iter().map(|&(x, y)| p(2 * x, 2 * y)).collect();
            prop_assert_eq!(g.check_climb(h, &pts), g.check_climb_naive(h, &pts));
        }

        // a paridade de uma vez dá o mesmo que `inside_at` em cada corte e em cada meio, com polígonos quaisquer
        #[test]
        fn strips_match_inside_at(
            pts in prop::collection::vec((0_i32..=8, 0_i32..=8), 3..8),
            (ax, ay, bx, by) in (0_i32..=8, 0_i32..=8, 0_i32..=8, 0_i32..=8),
        ) {
            let poly: Vec<Point> = pts.iter().map(|&(x, y)| p(x, y)).collect();
            let (a, b) = (p(ax, ay), p(bx, by));
            if a == b {
                return Ok(()); // trecho de comprimento zero não tem corte
            }
            let s = Strip::new(a, b, &poly);
            for (j, &t) in s.cuts.iter().enumerate() {
                prop_assert_eq!(s.at[j], inside_at(a, b, t, &poly), "corte {}", j);
            }
            for (j, w) in s.cuts.windows(2).enumerate() {
                prop_assert_eq!(s.between[j], inside_at(a, b, mid(w[0], w[1]), &poly), "pedaço {}", j);
            }
        }
    }
}
