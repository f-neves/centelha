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

use crate::geometry::{Point, length_millis, lerp, next_turn, prev_turn};
use crate::known::KnownFloor;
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

/// O que a peça sobe e desce andando numa divisa, em cm. O da peça comum sai da altura dela.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Steps {
    /// Para cima.
    pub up: i32,
    /// Para baixo.
    pub down: i32,
}

impl From<i32> for Steps {
    fn from(height: i32) -> Self {
        Self {
            up: step_up_cm(height),
            down: step_down_cm(height),
        }
    }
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
    /// O plano, em todo o polígono: o chão que o grupo viu, montado de volta em células ([`crate::map::Map::with_floor`]).
    /// Nenhum arquivo de mapa o traz.
    Plane(Plane),
}

/// Um nível do chão: o polígono e a altura dentro dele.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundLevel {
    polygon: Vec<Point>,
    slope: Slope,
    /// A caixa do polígono (x mínimo, y mínimo, x máximo, y máximo): só poupa conta, nunca muda a resposta.
    bbox: (i32, i32, i32, i32),
    /// O feitio do polígono. Também só poupa conta.
    form: Form,
}

/// O feitio do polígono de um nível: quanto mais simples, mais barato achar o pedaço de uma reta dentro dele.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Form {
    /// A própria caixa: quatro cantos, com os lados nos eixos.
    Box,
    /// Convexo: a reta o corta num pedaço só.
    Convex,
    /// Qualquer outro.
    Any,
}

impl Form {
    fn of(polygon: &[Point], bbox: (i32, i32, i32, i32)) -> Self {
        let n = polygon.len();
        let turn = |i: usize| {
            let (p, q, r) = (polygon[i], polygon[(i + 1) % n], polygon[(i + 2) % n]);
            let d = |p: Point, q: Point| {
                (
                    i64::from(q.x()) - i64::from(p.x()),
                    i64::from(q.y()) - i64::from(p.y()),
                )
            };
            (d(p, q), d(q, r))
        };
        let is_box = n == 4
            && bbox.0 < bbox.2
            && bbox.1 < bbox.3
            && (0..4).all(|i| {
                let ((ax, ay), (bx, by)) = turn(i);
                // cada lado anda num eixo só, a caixa inteira, e o seguinte no outro
                (ax == 0) != (ay == 0) && (bx == 0) == (ay == 0) && (by == 0) == (ax == 0)
            });
        if is_box {
            return Self::Box;
        }
        // vira sempre para o mesmo lado, sem voltar sobre si, e dá uma volta só
        let (mut left, mut right, mut halves) = (false, false, 0);
        for i in 0..n {
            let ((ax, ay), (bx, by)) = turn(i);
            let cross = ax * by - ay * bx;
            left |= cross > 0;
            right |= cross < 0;
            if cross == 0 && ax * bx + ay * by <= 0 {
                return Self::Any;
            }
            let upper = |x: i64, y: i64| y > 0 || (y == 0 && x > 0);
            halves += i32::from(upper(ax, ay) != upper(bx, by));
        }
        if left != right && halves == 2 {
            Self::Convex
        } else {
            Self::Any
        }
    }
}

impl GroundLevel {
    /// O nível com o polígono (simples, conferido por quem chama, como o `Map`) e a altura.
    pub fn new(polygon: Vec<Point>, slope: Slope) -> Self {
        let bbox = polygon.iter().fold(
            (i32::MAX, i32::MAX, i32::MIN, i32::MIN),
            |(x0, y0, x1, y1), p| (x0.min(p.x()), y0.min(p.y()), x1.max(p.x()), y1.max(p.y())),
        );
        let form = Form::of(&polygon, bbox);
        Self {
            polygon,
            slope,
            bbox,
            form,
        }
    }

    /// Os pontos do trecho `a-b` (estritamente entre 0 e 1) em que ele cruza as retas que passam pelas pontas do
    /// eixo da rampa, de través: ali a altura da rampa deixa de ser constante. Fora da rampa, nenhum.
    fn axis_params(&self, a: Point, b: Point) -> Vec<Param> {
        let Slope::Ramp { from, to, .. } = self.slope else {
            return Vec::new();
        };
        let (vx, vy) = (
            i128::from(to.x()) - i128::from(from.x()),
            i128::from(to.y()) - i128::from(from.y()),
        );
        let (rx, ry) = (
            i128::from(b.x()) - i128::from(a.x()),
            i128::from(b.y()) - i128::from(a.y()),
        );
        let rv = rx * vx + ry * vy;
        if rv == 0 {
            return Vec::new(); // o trecho anda de través: a altura não muda ao longo dele
        }
        [from, to]
            .iter()
            .filter_map(|e| {
                let n = (i128::from(e.x()) - i128::from(a.x())) * vx
                    + (i128::from(e.y()) - i128::from(a.y())) * vy;
                let (n, d) = if rv < 0 { (-n, -rv) } else { (n, rv) };
                (0 < n && n < d).then_some(Param { n, d })
            })
            .collect()
    }

    /// A rampa ao longo do pedaço de `p` a `q` do trecho `a-b`, se a altura varia nele: `(dz·(r·v), |v|²)`, com a
    /// subida do pedaço igual a `dz·(r·v)·(q - p) / |v|²` centímetros. O pedaço não pode cruzar as retas das pontas
    /// do eixo (`axis_params`), e o meio dele diz de que lado ele está.
    fn ramp_on(&self, a: Point, b: Point, p: Param, q: Param) -> Option<(i128, i128)> {
        if let Slope::Plane(plane) = self.slope {
            let along = |k: i64, from: i32, to: i32| i128::from(k) * i128::from(to - from);
            let rise = along(plane.a, a.x(), b.x()) + along(plane.b, a.y(), b.y());
            return (rise != 0).then_some((rise, i128::from(plane.d)));
        }
        let Slope::Ramp {
            from,
            z_from,
            to,
            z_to,
        } = self.slope
        else {
            return None;
        };
        let (vx, vy) = (
            i128::from(to.x()) - i128::from(from.x()),
            i128::from(to.y()) - i128::from(from.y()),
        );
        let (rx, ry) = (
            i128::from(b.x()) - i128::from(a.x()),
            i128::from(b.y()) - i128::from(a.y()),
        );
        let vv = vx * vx + vy * vy;
        let m = mid(p, q);
        let px = i128::from(a.x()) * m.d + rx * m.n;
        let py = i128::from(a.y()) * m.d + ry * m.n;
        let num = (px - i128::from(from.x()) * m.d) * vx + (py - i128::from(from.y()) * m.d) * vy;
        // dentro do eixo: 0 < num / (|v|²·d) < 1
        if vv == 0 || num <= 0 || num >= vv * m.d {
            return None;
        }
        let dz = i128::from(z_to) - i128::from(z_from);
        Some((dz * (rx * vx + ry * vy), vv))
    }

    /// Se o ponto, que está na caixa do nível, está no polígono, borda incluída: o mesmo que [`inside_at`], que serve também
    /// para pontos fora dos inteiros.
    fn holds(&self, p: Point) -> bool {
        if self.form == Form::Box {
            return true;
        }
        let mut inside = false;
        let mut from = self.polygon.last().copied().unwrap_or(p);
        for &to in &self.polygon {
            let (a, b) = (from, to);
            from = to;
            if (a.y() < p.y() && b.y() < p.y()) || (a.y() > p.y() && b.y() > p.y()) {
                continue;
            }
            let (ax, ay) = (i64::from(a.x() - p.x()), i64::from(a.y() - p.y()));
            let (bx, by) = (i64::from(b.x() - p.x()), i64::from(b.y() - p.y()));
            let cross = ax * by - ay * bx;
            if cross == 0 && ax.min(bx) <= 0 && ax.max(bx) >= 0 {
                return true;
            }
            // a paridade dos lados à direita do ponto
            inside ^= (ay <= 0 && by > 0 && cross > 0) || (by <= 0 && ay > 0 && cross < 0);
        }
        inside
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

    /// Entre que alturas o nível fica, em cm: a de baixo para baixo, a de cima para cima.
    pub fn z_range(&self) -> (i32, i32) {
        match self.slope {
            Slope::Flat(z) => (z, z),
            Slope::Ramp { z_from, z_to, .. } => (z_from.min(z_to), z_from.max(z_to)),
            // o plano tem os extremos nos vértices
            Slope::Plane(_) => self.polygon.iter().fold((i32::MAX, i32::MIN), |z, p| {
                let at = |up| self.z_rounded(i128::from(p.x()), i128::from(p.y()), 1, up);
                (z.0.min(at(false)), z.1.max(at(true)))
            }),
        }
    }

    /// A altura no ponto `(px/d, py/d)`, com `d > 0`, arredondada para baixo.
    fn z_scaled(&self, px: i128, py: i128, d: i128) -> i32 {
        self.z_rounded(px, py, d, false)
    }

    /// Se o ponto está no polígono, borda incluída.
    pub(crate) fn contains(&self, p: Point) -> bool {
        self.meets_box(p, p) && self.holds(p)
    }

    /// A altura no ponto, arredondada para baixo.
    pub(crate) fn floor_at(&self, p: Point) -> i32 {
        self.z_rounded(i128::from(p.x()), i128::from(p.y()), 1, false)
    }

    /// A altura no ponto `(px/d, py/d)`, com `d > 0`, arredondada para baixo ou, com `up`, para cima.
    fn z_rounded(&self, px: i128, py: i128, d: i128, up: bool) -> i32 {
        match self.slope {
            Slope::Flat(z) => z,
            Slope::Plane(plane) => {
                let (num, den) = plane.exact(px, py, d);
                let z = if up {
                    -(-num).div_euclid(den)
                } else {
                    num.div_euclid(den)
                };
                i32::try_from(z).unwrap_or(0)
            }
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
                let step = if up {
                    (dz * num + den - 1).div_euclid(den)
                } else {
                    (dz * num).div_euclid(den)
                };
                let z = i128::from(z_from) + step;
                i32::try_from(z).unwrap_or(z_from)
            }
        }
    }
}

/// A altura do chão em volta de um ponto, como a conta `(a·x + b·y + c) / d`, na forma reduzida, com `d > 0`. No chão
/// liso, `a` e `b` são 0 e `d` é 1. A forma é da inclinação, e não da rampa: duas rampas iguais no pedaço à vista dão
/// o mesmo plano, acabem onde acabarem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Plane {
    /// Quanto sobe em x.
    pub a: i64,
    /// Quanto sobe em y.
    pub b: i64,
    /// A altura na origem do mapa.
    pub c: i64,
    /// O divisor dos três.
    pub d: i64,
}

impl Plane {
    /// O plano liso, na altura `z`.
    pub fn flat(z: i32) -> Self {
        Self {
            a: 0,
            b: 0,
            c: i64::from(z),
            d: 1,
        }
    }

    /// A altura exata no ponto `(px/t, py/t)`, como fração, com o divisor positivo.
    fn exact(self, px: i128, py: i128, t: i128) -> (i128, i128) {
        let [a, b, c, d] = [self.a, self.b, self.c, self.d].map(i128::from);
        (a * px + b * py + c * t, d.max(1) * t)
    }

    /// Se os quatro números estão na forma reduzida.
    pub(crate) fn is_reduced(self) -> bool {
        self.d > 0 && gcd(gcd(self.a, self.b), gcd(self.c, self.d)) == 1
    }
}

/// O maior divisor comum; 0 só se os dois são 0.
fn gcd(a: i64, b: i64) -> i64 {
    let (mut a, mut b) = (a.unsigned_abs(), b.unsigned_abs());
    while b != 0 {
        (a, b) = (b, a % b);
    }
    i64::try_from(a).unwrap_or(1)
}

impl GroundLevel {
    /// O plano do nível no ponto: o da rampa entre as pontas dela, com as duas, e o liso fora delas.
    fn plane(&self, p: Point) -> Plane {
        let (from, z_from, to, z_to) = match self.slope {
            Slope::Flat(z) => return Plane::flat(z),
            Slope::Plane(plane) => return plane,
            Slope::Ramp {
                from,
                z_from,
                to,
                z_to,
            } => (from, z_from, to, z_to),
        };
        let wide = i64::from;
        let (vx, vy) = (wide(to.x()) - wide(from.x()), wide(to.y()) - wide(from.y()));
        let along = |q: Point| wide(q.x()) * vx + wide(q.y()) * vy;
        let (at, rr) = (along(p) - along(from), vx * vx + vy * vy);
        if at < 0 || rr == 0 {
            return Plane::flat(z_from);
        }
        if at > rr {
            return Plane::flat(z_to);
        }
        // os números cabem: as coordenadas e as alturas vão até 2^15, e o maior produto fica abaixo de 2^50
        let dz = wide(z_to) - wide(z_from);
        let (a, b, c) = (dz * vx, dz * vy, wide(z_from) * rr - dz * along(from));
        let g = gcd(gcd(a, b), gcd(c, rr)).max(1);
        Plane {
            a: a / g,
            b: b / g,
            c: c / g,
            d: rr / g,
        }
    }
}

/// O chão inteiro: os níveis, em ordem (o último que contém o ponto vale).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ground {
    levels: Vec<GroundLevel>,
    /// A grade dos limites do chão, montada com os níveis: só poupa conta da visão, nunca muda a resposta.
    bounds: Bounds,
    /// As células que o grupo já viu, no chão montado só com elas ([`Map::with_floor`](crate::map::Map::with_floor)). Fora delas a
    /// altura é 0 por falta de notícia: quem apoia algo no chão pergunta antes. `None` no chão inteiro.
    seen: Option<KnownFloor>,
}

/// Quantas células a grade dos limites tem, no máximo (com a folga): 16.384, 128 KB (dois `i32` por célula).
const BOUNDS_CELLS: i64 = 16_384;

/// Quantos pontos inteiros depois da beira o salto olha para pousar (o primeiro que serve, em geral o primeiro).
const LANDING_TRIES: usize = 256;
/// O lado mínimo da célula da grade dos limites, em cm.
const BOUNDS_SIDE_MIN: i64 = 20;

/// A grade dos limites do chão: em cada célula quadrada fechada de lado `side`, a altura do chão (a exata, a da
/// visão) fica entre `lo` e `hi`. A grade cobre a caixa de todos os níveis com uma célula de folga de cada lado,
/// então uma célula fora dela não encosta em nenhum nível e tem o chão em 0.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Bounds {
    x0: i64,
    y0: i64,
    side: i64,
    nx: i64,
    ny: i64,
    lo: Vec<i32>,
    hi: Vec<i32>,
    /// O maior `hi` (no mínimo 0, o chão fora da grade): nenhum ponto do chão fica acima dele.
    peak: i32,
    /// Os níveis de cada célula, em ordem crescente: `ids[start[c]..start[c + 1]]`. São os que podem valer em algum
    /// ponto dela. Vazio quando passariam de [`BOUNDS_IDS`].
    start: Vec<u32>,
    ids: Vec<u32>,
}

/// Quantos níveis as células guardam somados, no máximo: 8 MB. Nenhum mapa chega aqui: são até 4.096 lados
/// ([`crate::map::MAX_LEVEL_VERTICES`]), e cada um passa por menos de 400 células.
const BOUNDS_IDS: usize = 2_097_152;

/// A maior altura, em módulo, que a conta em 64 bits de [`Ground::sees`] aceita, em cm.
const PLAIN_HEIGHT: i32 = 1 << 20;

impl Bounds {
    /// Monta a grade. Numa célula, o chão é o do nível de maior índice que contém o ponto, ou 0. Os níveis vão do
    /// último ao primeiro: a borda de um nível que encosta na célula põe a altura dele nos limites; um nível que
    /// cobre a célula inteira (nenhuma borda dele encosta e o centro está dentro) também, e os de índice menor
    /// deixam de valer ali. Célula que nenhum nível cobre inteira também tem chão 0 em algum ponto, ou pode ter.
    /// A borda é marcada com folga (pedaços do lado de no máximo uma célula, arredondados, com a caixa alargada),
    /// e marcar a mais só afrouxa os limites.
    fn new(levels: &[GroundLevel]) -> Self {
        // o nível sem vértice não contém ponto nenhum: fica de fora da grade
        let Some(first) = levels.iter().find(|l| !l.polygon.is_empty()) else {
            return Self::default();
        };
        let (mut bx0, mut by0, mut bx1, mut by1) = first.bbox;
        for l in levels.iter().filter(|l| !l.polygon.is_empty()) {
            bx0 = bx0.min(l.bbox.0);
            by0 = by0.min(l.bbox.1);
            bx1 = bx1.max(l.bbox.2);
            by1 = by1.max(l.bbox.3);
        }
        // o menor lado com as células (e a folga) dentro do teto, par, para o centro da célula cair num inteiro
        let (w, h) = (
            i64::from(bx1) - i64::from(bx0),
            i64::from(by1) - i64::from(by0),
        );
        // a grade tem `w / s + 3` colunas: a folga de cada lado e a célula do resto
        let count = |s: i64| (w / s + 3) * (h / s + 3);
        let mut top = BOUNDS_SIDE_MIN;
        while count(top) > BOUNDS_CELLS {
            top *= 2;
        }
        let mut low = top / 2;
        // `count(low) > teto` ou `low` abaixo do mínimo; `count(top) <= teto`
        while top - low > 1 {
            let m = low + (top - low) / 2;
            if m >= BOUNDS_SIDE_MIN && count(m) <= BOUNDS_CELLS {
                top = m;
            } else {
                low = m;
            }
        }
        let side = top + top % 2;
        let (x0, y0) = (i64::from(bx0) - side, i64::from(by0) - side);
        let nx = (i64::from(bx1) - x0) / side + 2;
        let ny = (i64::from(by1) - y0) / side + 2;
        let cells = usize::try_from(nx * ny).unwrap_or(0);
        let mut g = Self {
            x0,
            y0,
            side,
            nx,
            ny,
            lo: vec![i32::MAX; cells],
            hi: vec![i32::MIN; cells],
            peak: 0,
            start: Vec::new(),
            ids: Vec::new(),
        };
        // os pares (célula, nível), do último nível ao primeiro
        let mut held: Vec<(u32, u32)> = Vec::new();
        let hold = |held: &mut Vec<(u32, u32)>, c: usize, li: usize| {
            if held.len() <= BOUNDS_IDS
                && let (Ok(c), Ok(li)) = (u32::try_from(c), u32::try_from(li))
            {
                held.push((c, li));
            }
        };
        let mut covered = vec![false; cells];
        let mut mark = vec![usize::MAX; cells];
        // a próxima célula livre (não coberta) a partir de cada uma, com a sentinela no fim
        let mut next: Vec<usize> = (0..=cells).collect();
        let mut floors: Vec<i64> = Vec::new();
        for (li, l) in levels.iter().enumerate().rev() {
            if l.polygon.is_empty() {
                continue;
            }
            let whole = l.z_range();
            let n = l.polygon.len();
            // a borda
            for i in 0..n {
                let (p, q) = (l.polygon[i], l.polygon[(i + 1) % n]);
                let (px, py) = (i64::from(p.x()), i64::from(p.y()));
                let (dx, dy) = (i64::from(q.x()) - px, i64::from(q.y()) - py);
                // em pedaços de no máximo uma célula em cada eixo, com as pontas exatas vezes `k`: as células
                // fechadas que encostam na caixa de cada pedaço
                let k = dx.abs().max(dy.abs()) / side + 1;
                let ks = k * side;
                let cells_of = |a: i64, b: i64, n: i64| {
                    let (lo, hi) = (a.min(b), a.max(b));
                    (
                        (-((-lo).div_euclid(ks)) - 1).clamp(0, n - 1),
                        hi.div_euclid(ks).clamp(0, n - 1),
                    )
                };
                for j in 0..k {
                    let (cx0, cx1) =
                        cells_of((px - x0) * k + dx * j, (px - x0) * k + dx * (j + 1), nx);
                    let (cy0, cy1) =
                        cells_of((py - y0) * k + dy * j, (py - y0) * k + dy * (j + 1), ny);
                    for cy in cy0..=cy1 {
                        for cx in cx0..=cx1 {
                            let c = g.index(cx, cy);
                            if mark[c] != li && !covered[c] {
                                hold(&mut held, c, li);
                            }
                            mark[c] = li;
                            if !covered[c] {
                                let (zmin, zmax) = g.z_in(l, whole, cx, cy);
                                g.lo[c] = g.lo[c].min(zmin);
                                g.hi[c] = g.hi[c].max(zmax);
                            }
                        }
                    }
                }
            }
            // as células inteiras dentro, linha a linha pelo centro: a paridade dos lados que cruzam a reta do
            // centro à direita dele. Numa célula sem borda marcada, o cruzamento fica fora dela, à esquerda ou à
            // direita, e basta o piso dele para saber de que lado: a célula de borda direita `r` tem à direita os
            // cruzamentos de piso `>= r`. Cada célula coberta sai da lista das livres (`next`), e cada linha só
            // anda pelas livres
            let (bx0, by0, bx1, by1) = l.bbox;
            let (cx0, cx1) = g.span(i64::from(bx0) - x0, i64::from(bx1) - x0, nx);
            let (cy0, cy1) = g.span(i64::from(by0) - y0, i64::from(by1) - y0, ny);
            for cy in cy0..=cy1 {
                let yc = y0 + cy * side + side / 2;
                floors.clear();
                for i in 0..n {
                    let (c, d) = (l.polygon[i], l.polygon[(i + 1) % n]);
                    let (cx, cyy, dx, dyy) = (
                        i64::from(c.x()),
                        i64::from(c.y()),
                        i64::from(d.x()),
                        i64::from(d.y()),
                    );
                    if (cyy > yc) != (dyy > yc) {
                        // x = cx + (yc - cy)·(dx - cx) / (dy - cy), com o denominador positivo
                        let (mut num, mut den) = ((yc - cyy) * (dx - cx), dyy - cyy);
                        if den < 0 {
                            (num, den) = (-num, -den);
                        }
                        floors.push(cx + num.div_euclid(den));
                    }
                }
                floors.sort_unstable();
                let len = floors.len();
                // as células com `k` cruzamentos à esquerda (bordas direitas `r` em `(f[k-1], f[k]]`) ficam dentro
                // quando sobram ímpares à direita
                for k in 0..len {
                    if (len - k).is_multiple_of(2) {
                        continue;
                    }
                    let first = if k == 0 {
                        cx0
                    } else {
                        // a menor célula com a borda direita acima de f[k-1]
                        (floors[k - 1] - x0).div_euclid(side).max(cx0)
                    };
                    let last = ((floors[k] - x0).div_euclid(side) - 1).min(cx1);
                    if first > last {
                        continue;
                    }
                    let end = g.index(last, cy);
                    let mut c = find(&mut next, g.index(first, cy));
                    while c <= end {
                        if mark[c] != li {
                            let cx = i64::try_from(c).unwrap_or(0) - cy * g.nx;
                            let (zmin, zmax) = g.z_in(l, whole, cx, cy);
                            g.lo[c] = g.lo[c].min(zmin);
                            g.hi[c] = g.hi[c].max(zmax);
                            covered[c] = true;
                            hold(&mut held, c, li);
                            next[c] = c + 1;
                        }
                        c = find(&mut next, c + 1);
                    }
                }
            }
        }
        for c in 0..cells {
            if !covered[c] {
                g.lo[c] = g.lo[c].min(0);
                g.hi[c] = g.hi[c].max(0);
            }
            g.peak = g.peak.max(g.hi[c]);
        }
        g.keep(&held);
        g
    }

    /// Entre que alturas o nível `l` fica na célula `(cx, cy)`: a rampa tem os extremos nas quinas dela, e os outros
    /// ficam com `whole`, o do nível inteiro.
    fn z_in(&self, l: &GroundLevel, whole: (i32, i32), cx: i64, cy: i64) -> (i32, i32) {
        if !matches!(l.slope, Slope::Ramp { .. }) {
            return whole;
        }
        let (x, y) = (self.x0 + cx * self.side, self.y0 + cy * self.side);
        [(0, 0), (1, 0), (0, 1), (1, 1)]
            .iter()
            .fold((i32::MAX, i32::MIN), |z, &(i, j)| {
                let (px, py) = (i128::from(x + i * self.side), i128::from(y + j * self.side));
                (
                    z.0.min(l.z_rounded(px, py, 1, false)),
                    z.1.max(l.z_rounded(px, py, 1, true)),
                )
            })
    }

    /// Guarda os níveis de cada célula, se couberem.
    fn keep(&mut self, held: &[(u32, u32)]) {
        if held.len() > BOUNDS_IDS {
            return;
        }
        let at = |c: u32| usize::try_from(c).unwrap_or(0);
        let mut start = vec![0_u32; self.lo.len() + 1];
        for &(c, _) in held {
            start[at(c) + 1] += 1;
        }
        for c in 1..start.len() {
            start[c] += start[c - 1];
        }
        let mut fill = start.clone();
        self.ids = vec![0; held.len()];
        // de trás para a frente: os níveis de cada célula ficam em ordem crescente
        for &(c, li) in held.iter().rev() {
            let next = &mut fill[at(c)];
            self.ids[at(*next)] = li;
            *next += 1;
        }
        self.start = start;
    }

    /// Os níveis que podem valer em algum ponto da célula `(cx, cy)`, em ordem crescente; fora da grade, nenhum.
    /// `None` sem a lista.
    fn ids_at(&self, cx: i64, cy: i64) -> Option<&[u32]> {
        if !(0..self.nx).contains(&cx) || !(0..self.ny).contains(&cy) {
            return Some(&[]);
        }
        let c = self.index(cx, cy);
        let at = |i: usize| self.start.get(i).and_then(|&v| usize::try_from(v).ok());
        self.ids.get(at(c)?..at(c + 1)?)
    }

    /// As células (de 0 a `n - 1`) que encostam no intervalo fechado `[a, b]`, medido da origem da grade, com
    /// uma de folga para baixo.
    fn span(&self, a: i64, b: i64, n: i64) -> (i64, i64) {
        (
            (a.div_euclid(self.side) - 1).clamp(0, n - 1),
            b.div_euclid(self.side).clamp(0, n - 1),
        )
    }

    fn index(&self, cx: i64, cy: i64) -> usize {
        usize::try_from(cy * self.nx + cx).unwrap_or(0)
    }

    /// Os limites da célula `(cx, cy)`; fora da grade, o chão é 0.
    fn at(&self, cx: i64, cy: i64) -> (i32, i32) {
        if (0..self.nx).contains(&cx) && (0..self.ny).contains(&cy) {
            let c = self.index(cx, cy);
            (self.lo[c], self.hi[c])
        } else {
            (0, 0)
        }
    }

    /// Para cada altura `zs[i]`: `Some(false)` se o raio do olho (`eye`, `ez`) ao ponto (`to`, `zs[i]`) passa
    /// abaixo do limite de baixo de alguma célula onde está (logo, abaixo do chão), `Some(true)` se fica no
    /// limite de cima ou acima em todas as células por onde passa (logo, nunca abaixo do chão), e `None` se a
    /// grade não decide. Anda pelo raio em ordem e para quando todas as alturas ficam tapadas.
    fn verdict(&self, eye: Point, ez: i32, to: Point, zs: &[i32; 7]) -> [Option<bool>; 7] {
        let (ex, ey) = (i64::from(eye.x()), i64::from(eye.y()));
        let (dx, dy) = (i64::from(to.x()) - ex, i64::from(to.y()) - ey);
        let ez = i128::from(ez);
        let mut hidden = [false; 7];
        let mut unsure = [false; 7];
        let side = self.side.max(1);
        // a altura do raio é linear em t: a menor de um pedaço fica numa ponta dele. Abaixo do limite de baixo,
        // tapa; abaixo do de cima, a grade não decide
        let look = |enter: (i128, i128),
                    exit: (i128, i128),
                    (glo, ghi): (i32, i32),
                    hidden: &mut [bool; 7],
                    unsure: &mut [bool; 7]| {
            for (i, &z) in zs.iter().enumerate() {
                let slope = i128::from(z) - ez;
                let (n, d) = if slope >= 0 { enter } else { exit };
                let h = ez * d + slope * n;
                if h < i128::from(glo) * d {
                    hidden[i] = true;
                }
                if h < i128::from(ghi) * d {
                    unsure[i] = true;
                }
            }
        };
        // o raio cortado na caixa da grade, `[t_in, t_out]`; fora dela (a borda incluída) nenhuma célula encosta
        // num nível e o chão é 0, num pedaço só de cada lado
        let inside = (self.nx > 0 && self.ny > 0)
            .then(|| {
                let (bx1, by1) = (self.x0 + self.nx * side, self.y0 + self.ny * side);
                let x = clip(ex, dx, self.x0, bx1)?;
                let y = clip(ey, dy, self.y0, by1)?;
                let t_in = max_frac(max_frac(x.0, y.0), (0, 1));
                let t_out = min_frac(min_frac(x.1, y.1), (1, 1));
                (t_in.0 * t_out.1 <= t_out.0 * t_in.1).then_some((t_in, t_out))
            })
            .flatten();
        let Some((t_in, t_out)) = inside else {
            look((0, 1), (1, 1), (0, 0), &mut hidden, &mut unsure);
            return finish(hidden, unsure);
        };
        // só quando o raio sai mesmo da caixa: `t_in` e `t_out` ficam então na borda dela, onde o chão é 0
        if t_in.0 > 0 {
            look((0, 1), t_in, (0, 0), &mut hidden, &mut unsure);
        }
        if t_out.0 < t_out.1 {
            look(t_out, (1, 1), (0, 0), &mut hidden, &mut unsure);
        }
        // as células por onde o raio passa, em ordem (a do olho é a do piso das coordenadas dele). Em cada uma, o
        // pedaço `[enter, exit]` de `t`; o próximo corte com uma reta da grade em x é `tx = nx / |dx|`, e em y,
        // `ty = ny / |dy|`. Todo ponto do raio fica na célula fechada do pedaço que o contém
        // a primeira é a do piso das coordenadas do ponto em `t_in`
        let floor_at_t = |e: i64, d: i64, o: i64| {
            let (n, q) = t_in;
            i64::try_from(
                (i128::from(e - o) * q + i128::from(d) * n).div_euclid(q * i128::from(side)),
            )
            .unwrap_or(i64::MIN)
        };
        let (mut cx, mut cy) = (floor_at_t(ex, dx, self.x0), floor_at_t(ey, dy, self.y0));
        let next_line = |e: i64, o: i64, c: i64, d: i64| -> i64 {
            if d > 0 {
                o + (c + 1) * side - e
            } else {
                e - (o + c * side)
            }
        };
        let (adx, ady) = (i128::from(dx.abs()), i128::from(dy.abs()));
        let mut tx = (dx != 0).then(|| i128::from(next_line(ex, self.x0, cx, dx)));
        let mut ty = (dy != 0).then(|| i128::from(next_line(ey, self.y0, cy, dy)));
        let mut enter = t_in;
        loop {
            // a saída: o menor entre tx, ty e o fim na caixa
            let mut exit = t_out;
            if let Some(n) = tx {
                exit = min_frac(exit, (n, adx));
            }
            if let Some(n) = ty {
                exit = min_frac(exit, (n, ady));
            }
            look(enter, exit, self.at(cx, cy), &mut hidden, &mut unsure);
            if exit.0 * t_out.1 == t_out.0 * exit.1 || hidden.iter().all(|&h| h) {
                break;
            }
            // passa para a célula vizinha pela reta que o raio cruza (pelas duas, na quina)
            let at_x = tx.is_some_and(|n| n * exit.1 == exit.0 * adx);
            let at_y = ty.is_some_and(|n| n * exit.1 == exit.0 * ady);
            if at_x {
                cx += dx.signum();
                tx = tx.map(|n| n + i128::from(side));
            }
            if at_y {
                cy += dy.signum();
                ty = ty.map(|n| n + i128::from(side));
            }
            enter = exit;
        }
        finish(hidden, unsure)
    }
}

/// Uma posição no segmento, de 0 a 1: `n / d`, com `d > 0`. Os dois ficam abaixo de 2^37.
#[derive(Debug, Clone, Copy)]
struct Place {
    n: i64,
    d: i64,
}

impl Place {
    fn new(n: i64, d: i64) -> Self {
        if d < 0 {
            Self { n: -n, d: -d }
        } else {
            Self { n, d }
        }
    }

    fn cmp(self, other: Self) -> Ordering {
        if self.d == other.d {
            return self.n.cmp(&other.n);
        }
        // nos mapas comuns os quatro cabem em 32 bits, e o produto em 64
        let small = |v: i64| i32::try_from(v).is_ok();
        if small(self.n) && small(self.d) && small(other.n) && small(other.d) {
            return (self.n * other.d).cmp(&(other.n * self.d));
        }
        (i128::from(self.n) * i128::from(other.d)).cmp(&(i128::from(other.n) * i128::from(self.d)))
    }

    fn min(self, other: Self) -> Self {
        if self.cmp(other).is_le() { self } else { other }
    }

    fn max(self, other: Self) -> Self {
        if self.cmp(other).is_ge() { self } else { other }
    }
}

/// Um pedaço do segmento, com as pontas, dentro de um nível: `order` é a ordem dele na célula, a partir de 1 (0 é o
/// chão de fora).
#[derive(Debug, Clone, Copy)]
struct Part {
    order: usize,
    from: Place,
    to: Place,
}

/// O espaço de trabalho de um raio.
#[derive(Default)]
struct Work {
    /// Os pedaços do raio dentro dos níveis da célula.
    parts: Vec<Part>,
    /// Os pedaços do raio todo dentro de cada polígono de [`Form::Any`] já encontrado, pelo nível.
    long: Vec<(u32, Vec<Part>)>,
}

impl Part {
    /// O pedaço que os dois têm em comum, borda incluída.
    fn cut(self, from: Place, to: Place) -> Option<Self> {
        let (from, to) = (self.from.max(from), self.to.min(to));
        from.cmp(to).is_le().then_some(Self { from, to, ..self })
    }
}

/// Quanto o raio fica acima de um chão reto ao longo dele, vezes um número positivo: `at + rise · t`.
#[derive(Debug, Clone, Copy)]
struct Gap {
    at: i64,
    rise: i64,
}

impl Gap {
    fn dips(self, t: Place) -> bool {
        i128::from(self.at) * i128::from(t.d) + i128::from(self.rise) * i128::from(t.n) < 0
    }

    /// Se o raio passa abaixo do chão em algum ponto de `own` fora de todos os `over` de ordem maior.
    fn dips_outside(self, own: Part, over: &[Part]) -> bool {
        // da ponta mais baixa para a outra. `open`: o ponto `at` já é de um nível de cima
        let up = self.rise >= 0;
        let (mut at, end) = if up {
            (own.from, own.to)
        } else {
            (own.to, own.from)
        };
        let mut open = false;
        while self.dips(at) {
            let past = over.iter().filter(|o| o.order > own.order).find_map(|o| {
                let covers = o.from.cmp(at).is_le() && at.cmp(o.to).is_le();
                let far = if up { o.to } else { o.from };
                (covers && (!open || far.cmp(at).is_ne())).then_some(far)
            });
            let Some(far) = past else {
                // nada cobre o ponto, ou o que vem logo depois dele
                return true;
            };
            at = far;
            open = true;
            let ahead = if up { at.cmp(end) } else { end.cmp(at) };
            if ahead.is_ge() {
                return false;
            }
        }
        false
    }
}

/// O segmento de [`Ground::walk`]: a posição nele é `t / full`.
struct Ray {
    /// Em x: a origem, quanto anda e quanto `t` anda por centímetro.
    x: (i64, i64, i64),
    /// Em y, o mesmo.
    y: (i64, i64, i64),
    full: i64,
    /// A altura na origem e quanto sobe até o fim.
    z: i64,
    rise: i64,
}

impl Ray {
    /// Se o raio passa abaixo da altura `z` em algum ponto do pedaço `[u, v]`: a altura dele é linear, então basta a
    /// ponta mais baixa.
    fn dips(&self, z: i32, (u, v): (i64, i64)) -> bool {
        let t = if self.rise >= 0 { u } else { v };
        (self.z - i64::from(z)) * self.full + self.rise * t < 0
    }

    fn at(&self, t: i64) -> Place {
        Place { n: t, d: self.full }
    }

    /// Os pedaços de `whole` dentro do polígono do nível, borda incluída, com a ordem `order`; `None` se a reta
    /// passa por um vértice de um polígono que não é convexo.
    fn parts_in(
        &self,
        l: &GroundLevel,
        whole: Part,
        order: usize,
        out: &mut Vec<Part>,
    ) -> Option<()> {
        let whole = Part { order, ..whole };
        if l.form == Form::Box {
            let (x0, y0, x1, y1) = l.bbox;
            let sides = (i64::from(x0), i64::from(y0), i64::from(x1), i64::from(y1));
            let part = self.inside(sides, (whole.from.n, whole.to.n));
            out.extend(part.map(|(u, v)| Part {
                order,
                from: self.at(u),
                to: self.at(v),
            }));
            return Some(());
        }
        let ((ax, dx, _), (ay, dy, _)) = (self.x, self.y);
        let from_start = |p: Point| (i64::from(p.x()) - ax, i64::from(p.y()) - ay);
        // de que lado da reta fica cada vértice
        let side = |(x, y): (i64, i64)| dx * y - dy * x;
        let convex = l.form == Form::Convex;
        let mut ends: Option<(Place, Place)> = None;
        let mut cuts: Vec<Place> = Vec::new();
        let mut take = |t: Place| {
            if convex {
                ends = Some(ends.map_or((t, t), |(u, v)| (u.min(t), v.max(t))));
            } else {
                cuts.push(t);
            }
        };
        let Some(&last) = l.polygon.last() else {
            return Some(());
        };
        let mut p = from_start(last);
        let mut sp = side(p);
        for &q in &l.polygon {
            let q = from_start(q);
            let sq = side(q);
            if sq == 0 {
                if !convex {
                    return None;
                }
                take(Place::new(q.0 * dx + q.1 * dy, dx * dx + dy * dy));
            } else if sp != 0 && (sp > 0) != (sq > 0) {
                let (ex, ey) = (q.0 - p.0, q.1 - p.1);
                take(Place::new(p.0 * ey - p.1 * ex, sq - sp));
            }
            (p, sp) = (q, sq);
        }
        out.extend(ends.and_then(|(u, v)| whole.cut(u, v)));
        cuts.sort_unstable_by(|a, b| a.cmp(*b));
        out.extend(
            cuts.as_chunks()
                .0
                .iter()
                .filter_map(|&[u, v]| whole.cut(u, v)),
        );
        Some(())
    }

    /// O pedaço `own` partido onde o chão com a altura `slope` muda de inclinação ao longo do raio, e em cada um o
    /// quanto o raio fica acima dele. `None` no plano, que só o mapa montado de volta tem.
    fn over(&self, slope: Slope, own: Part) -> Option<[Option<(Gap, Part)>; 3]> {
        let flat = |z: i32| Gap {
            at: self.z - i64::from(z),
            rise: self.rise,
        };
        let (from, z_from, to, z_to) = match slope {
            Slope::Flat(z) => return Some([Some((flat(z), own)), None, None]),
            Slope::Plane(_) => return None,
            Slope::Ramp {
                from,
                z_from,
                to,
                z_to,
            } => (from, z_from, to, z_to),
        };
        let ((ax, dx, _), (ay, dy, _)) = (self.x, self.y);
        let (vx, vy) = (
            i64::from(to.x()) - i64::from(from.x()),
            i64::from(to.y()) - i64::from(from.y()),
        );
        // a projeção no eixo da rampa ao longo do raio, `start + along · t`, de 0 a `length`
        let length = vx * vx + vy * vy;
        let start = (ax - i64::from(from.x())) * vx + (ay - i64::from(from.y())) * vy;
        let along = dx * vx + dy * vy;
        let climb = i64::from(z_to) - i64::from(z_from);
        let slant = Gap {
            at: (self.z - i64::from(z_from)) * length - climb * start,
            rise: self.rise * length - climb * along,
        };
        if along == 0 {
            let gap = if start <= 0 {
                flat(z_from)
            } else if start >= length {
                flat(z_to)
            } else {
                slant
            };
            return Some([Some((gap, own)), None, None]);
        }
        let (low, high) = (Place::new(-start, along), Place::new(length - start, along));
        let (first, second, before, after) = if along > 0 {
            (low, high, z_from, z_to)
        } else {
            (high, low, z_to, z_from)
        };
        let piece = |gap: Gap, part: Option<Part>| part.map(|p| (gap, p));
        Some([
            piece(flat(before), own.cut(own.from, first)),
            piece(slant, own.cut(first, second)),
            piece(flat(after), own.cut(second, own.to)),
        ])
    }

    /// O pedaço de `span` dentro da caixa (x mínimo, y mínimo, x máximo, y máximo), borda incluída.
    fn inside(
        &self,
        (x0, y0, x1, y1): (i64, i64, i64, i64),
        span: (i64, i64),
    ) -> Option<(i64, i64)> {
        let clip = |(e, d, k): (i64, i64, i64), lo: i64, hi: i64, (u, v): (i64, i64)| {
            let (near, far) = match d.signum() {
                1 => ((lo - e) * k, (hi - e) * k),
                -1 => ((e - hi) * k, (e - lo) * k),
                _ if lo <= e && e <= hi => (u, v),
                _ => return None,
            };
            let (u, v) = (u.max(near), v.min(far));
            (u <= v).then_some((u, v))
        };
        clip(self.y, y0, y1, clip(self.x, x0, x1, span)?)
    }
}

/// A decisão da grade para cada altura: tapada, sem decisão, ou à vista.
fn finish(hidden: [bool; 7], unsure: [bool; 7]) -> [Option<bool>; 7] {
    core::array::from_fn(|i| {
        if hidden[i] {
            Some(false)
        } else if unsure[i] {
            None
        } else {
            Some(true)
        }
    })
}

/// O intervalo de `t` (frações `(n, d)` com `d > 0`) em que `a + d·t` fica em `[lo, hi]`; com `d = 0`, todo `t`
/// ou nenhum.
fn clip(a: i64, d: i64, lo: i64, hi: i64) -> Option<((i128, i128), (i128, i128))> {
    let (a, d, lo, hi) = (i128::from(a), i128::from(d), i128::from(lo), i128::from(hi));
    if d == 0 {
        (lo <= a && a <= hi).then_some(((0, 1), (1, 1)))
    } else if d > 0 {
        Some(((lo - a, d), (hi - a, d)))
    } else {
        Some(((a - hi, -d), (a - lo, -d)))
    }
}

fn max_frac(p: (i128, i128), q: (i128, i128)) -> (i128, i128) {
    if p.0 * q.1 >= q.0 * p.1 { p } else { q }
}

/// A próxima célula livre a partir de `c` na lista `next` (cada célula aponta para si, se livre, ou para uma
/// adiante), encurtando o caminho.
fn find(next: &mut [usize], mut c: usize) -> usize {
    while next[c] != c {
        let n = next[next[c]];
        next[c] = n;
        c = n;
    }
    c
}

fn min_frac(p: (i128, i128), q: (i128, i128)) -> (i128, i128) {
    if p.0 * q.1 <= q.0 * p.1 { p } else { q }
}

/// Por que o caminho não sobe ou não desce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClimbRefusal {
    /// O trecho (do ponto `i` ao `i + 1`).
    pub segment: u32,
    /// Para cima, positivo; para baixo, negativo. Na divisa, a diferença de altura entre os dois níveis, em cm; no
    /// paredão, a inclinação da rampa na direção andada, em cm por metro, truncada (acima de 100 em módulo).
    pub rise: i32,
    /// Paredão: a rampa, na direção em que a peça anda, sobe mais que 1 em 1 (45°, R74 e R75) ou desce mais que
    /// √3 em 1 (60°, R78). Subir ali é escalar, e descer é escalar ou "saltar para baixo" (R73, A4): os dois são
    /// do motor de regras. A descida de 45° a 60° passa, com teste ([`Ground::descent_checks`]).
    pub steep: bool,
}

/// Um salto para baixo (R73, A4): a peça que declarou o salto passa pela primeira descida do caminho maior que
/// a dela, numa divisa, e pousa logo depois. O Grid só mede; o Aterrissar, o fator do Tamanho, o dano e o estado
/// Caído são do motor de regras (R77, `centelha_engine::fall`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JumpDown {
    /// O trecho do salto (do ponto `i` ao `i + 1`).
    pub segment: u32,
    /// A beira: onde a peça pararia sem saltar, o último ponto inteiro antes da divisa.
    pub edge: Point,
    /// O pouso: o primeiro ponto inteiro do trecho depois da divisa que serve ([`Ground::check_climb_jump`]), já no
    /// nível de baixo e abaixo da beira.
    pub land: Point,
    /// A altura da queda, em cm: [`Ground::fall_height`] do chão exato do nível de cima, na divisa, ao pouso. No Tick, a
    /// peça que o assentamento empurra depois do pouso termina em `land`, e a altura segue a do pouso original.
    pub height: i32,
}

/// A recusa é uma descida maior que a da peça numa divisa: a que a peça pode saltar (o paredão não).
pub(crate) fn is_drop(r: &ClimbRefusal) -> bool {
    !r.steep && r.rise < 0
}

/// O último milésimo andado de um trecho de `full` milésimos que passa por um bloqueio em `t`: `full · t` para
/// baixo se o ponto `t` passa (`upto`), e um milésimo antes de `full · t` para cima se não passa.
pub(crate) fn walked_limit(t: Param, upto: bool, full: u64) -> u64 {
    let (Ok(n), Ok(d)) = (u128::try_from(t.n), u128::try_from(t.d)) else {
        return 0;
    };
    let full = u128::from(full);
    let w = if upto {
        full * n / d.max(1)
    } else {
        (full * n).div_ceil(d.max(1)).saturating_sub(1)
    };
    u64::try_from(w).unwrap_or(u64::MAX)
}

/// O apoio do corpo (`corpo.apoio` da ficha de criatura): decide quanto custa subir (R75). A ficha de personagem
/// não tem o campo, e vale `Biped`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Support {
    /// Bípede (`bipede`).
    #[default]
    Biped,
    /// Quadrúpede (`quadrupede`).
    Quadruped,
    /// Outro (`outro`: serpente, amorfo, nadador e o resto), que sobe como o bípede.
    Other,
}

impl Support {
    /// O fator da subida em meios (R74 e R75): cada centímetro subido custa `k` centímetros de passo, com `k = 2`
    /// para o bípede e para `outro` e `k = 1,5` para o quadrúpede. Em meios, para a conta ficar inteira.
    pub fn climb_halves(self) -> u64 {
        match self {
            Self::Quadruped => CLIMB_HALVES_QUADRUPED,
            Self::Biped | Self::Other => CLIMB_HALVES_BIPED,
        }
    }
}

/// O `k` da subida do bípede e de `outro`, em meios: 2 (R74).
pub const CLIMB_HALVES_BIPED: u64 = 4;

/// O `k` da subida do quadrúpede, em meios: 1,5 (R75).
pub const CLIMB_HALVES_QUADRUPED: u64 = 3;

/// A varredura de um trecho: os cortes em ordem e o nível em cada ponto olhado. `levels[2g]` é o nível no corte
/// `g`, e `levels[2g + 1]` é o do pedaço entre os cortes `g` e `g + 1`.
pub(crate) struct Sweep {
    pub(crate) params: Vec<Param>,
    pub(crate) levels: Vec<Option<usize>>,
}

/// O que o chão tapa numa coluna vertical vista de um olho ([`Ground::shade`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shade {
    /// Nada: o chão não passa por cima de nenhum raio.
    Clear,
    /// Os pontos da coluna abaixo de um limiar (cm, uma fração exata): `floor` e `ceil` são o piso e o teto
    /// dele. O ponto `z` fica à vista quando `z >= ceil`.
    Below { floor: i64, ceil: i64 },
    /// A coluna inteira: o olho está abaixo do chão.
    Full,
}

impl Shade {
    /// Se o ponto da coluna à altura `z` (cm) fica à vista pelo chão.
    pub fn sees(self, z: i32) -> bool {
        match self {
            Self::Clear => true,
            Self::Below { ceil, .. } => i64::from(z) >= ceil,
            Self::Full => false,
        }
    }

    /// Se algum trecho de altura positiva da coluna de `foot` a `top` (cm) fica à vista: `top` acima de
    /// `foot` e do limiar.
    pub fn sees_part(self, foot: i32, top: i32) -> bool {
        match self {
            Self::Clear => foot < top,
            Self::Below { floor, .. } => foot < top && i64::from(top) > floor,
            Self::Full => false,
        }
    }
}

/// O custo da subida ao longo de um trecho (`Ground::marks`).
pub(crate) struct Marks {
    /// Os cortes, em ordem, de 0 a 1.
    pub(crate) params: Vec<Param>,
    /// O custo dos degraus em cada corte, em milésimos de centímetro.
    pub(crate) steps: Vec<u64>,
    /// O custo da subida em cada pedaço de rampa, em milésimos de centímetro.
    pub(crate) ramps: Vec<u64>,
    /// O que a descida devolve em cada pedaço de rampa (R78), em milésimos de centímetro: 0,25 × a altura
    /// descida, no máximo 0,25 × o comprimento do pedaço.
    pub(crate) gains: Vec<u64>,
}

/// O comprimento andado até o corte `t` de um trecho de `full` milésimos: `full · t` para cima, como no Tick. Os
/// pedaços entre cortes somam `full`.
pub(crate) fn walked_upto(full: u64, t: Param) -> u64 {
    let (Ok(n), Ok(d)) = (u128::try_from(t.n), u128::try_from(t.d)) else {
        return 0;
    };
    u64::try_from((u128::from(full) * n).div_ceil(d.max(1))).unwrap_or(u64::MAX)
}

/// A inclinação de 52° na descida (R78), em cm por metro: 1,28 m de altura por metro no plano (52,0°).
pub const DESCENT_TEST_CM_PER_M: i32 = 128;

/// A Dificuldade-base do teste de Equilíbrio na descida de 45° a 52° (R78).
pub const DESCENT_DIFFICULTY_LOW: u8 = 5;

/// A Dificuldade-base do teste de Equilíbrio na descida de 52° a 60° (R78).
pub const DESCENT_DIFFICULTY_HIGH: u8 = 10;

/// A faixa de um pedaço de rampa pela inclinação na direção andada (R74, R75, R78).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Grade {
    /// Até 45°, subindo ou descendo: anda sem teste.
    Within,
    /// Descendo, de 45° a 52° (Dificuldade 5) ou de 52° a 60° (Dificuldade 10): anda com teste de Equilíbrio.
    Balance(u8),
    /// O paredão: subindo, acima de 45°; descendo, acima de 60°.
    Wall,
}

/// A faixa pela subida `slope` (o `dz·(r·v)` de `ramp_on`, positivo subindo), `rr = |r|²` e `vv = |v|²`. A
/// tangente da inclinação andada é `|slope| / (vv·|r|)`, e cada borda é comparada sem raiz, pelos quadrados:
/// `slope² ≤ c²·rr·vv²`, com `c` = 1 (45°), 1,28 (52°) e √3 (60°). A borda pertence à faixa mais branda.
fn grade(slope: i128, rr: i128, vv: i128) -> Grade {
    let (s2, base) = (slope * slope, rr * vv * vv);
    let per_m = i128::from(DESCENT_TEST_CM_PER_M);
    if s2 <= base {
        Grade::Within
    } else if slope > 0 {
        Grade::Wall
    } else if 100 * 100 * s2 <= per_m * per_m * base {
        Grade::Balance(DESCENT_DIFFICULTY_LOW)
    } else if s2 <= 3 * base {
        Grade::Balance(DESCENT_DIFFICULTY_HIGH)
    } else {
        Grade::Wall
    }
}

/// Um teste de Equilíbrio na descida de uma rampa íngreme (R78): um por trecho de rampa, na entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DescentCheck {
    /// O trecho do caminho em que a peça entra na rampa (do ponto `i` ao `i + 1`).
    pub segment: u32,
    /// A entrada: o primeiro ponto inteiro andado na rampa (o ponto a `ceil(full · t)` milésimos do trecho,
    /// arredondado para o lado do começo). Na falha, a peça fica Caída onde pisou.
    pub entry: Point,
    /// A Dificuldade-base: 5 de 45° a 52°, 10 de 52° a 60° (a maior do trecho de rampa). Correr, investir e o chão
    /// molhado, solto ou com gelo somam no motor de regras.
    pub difficulty: u8,
}

impl Ground {
    /// O chão com os níveis dados.
    pub fn new(levels: Vec<GroundLevel>) -> Self {
        let bounds = Bounds::new(&levels);
        Self {
            levels,
            bounds,
            seen: None,
        }
    }

    /// Este chão, que só vale nas células vistas `seen`.
    pub(crate) fn with_seen(self, seen: Option<KnownFloor>) -> Self {
        Self { seen, ..self }
    }

    /// Se este chão sabe a altura do ponto.
    pub(crate) fn knows(&self, at: Point) -> bool {
        self.seen.as_ref().is_none_or(|k| k.has_point(at))
    }

    /// O meio da célula vista mais perto do ponto, a até 6 m. `None` no chão inteiro, que não precisa dela.
    pub(crate) fn nearest_seen(&self, at: Point) -> Option<Point> {
        self.seen.as_ref()?.nearest(at)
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

    /// O nível que vale no ponto, ou `None` no chão de fora: o último que o contém, procurado na célula dele.
    fn top_at(&self, p: Point) -> Option<usize> {
        let b = &self.bounds;
        let side = b.side.max(1);
        let cell = |v: i32, o: i64| (i64::from(v) - o).div_euclid(side);
        let t = Param { n: 0, d: 1 };
        let Some(ids) = b.ids_at(cell(p.x(), b.x0), cell(p.y(), b.y0)) else {
            return self.level_at(&self.near(p, p), p, p, t);
        };
        ids.iter()
            .rev()
            .filter_map(|&i| usize::try_from(i).ok())
            .find(|&i| {
                let l = &self.levels[i];
                l.meets_box(p, p) && l.holds(p)
            })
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

    /// A altura exata do chão no ponto arredondada para cima, em cm: o pé de quem está de pé ali, para a visão
    /// (o `floor_at` arredonda para baixo, e na rampa o pé ficaria até 1 cm dentro do chão exato que a visão usa).
    pub fn surface_ceil(&self, p: Point) -> i32 {
        self.top_at(p).map_or(0, |i| {
            self.levels[i].z_rounded(i128::from(p.x()), i128::from(p.y()), 1, true)
        })
    }

    /// A altura do chão em volta do ponto ([`Plane`]).
    pub fn plane_at(&self, p: Point) -> Plane {
        self.top_at(p)
            .map_or(Plane::flat(0), |i| self.levels[i].plane(p))
    }

    /// O [`Ground::surface_ceil`] procurando o nível só entre os `near` (índices em ordem crescente, como os de
    /// [`Ground::levels_near`], que precisam trazer todo nível cuja caixa contém o ponto).
    pub(crate) fn surface_ceil_in(&self, near: &[usize], p: Point) -> i32 {
        let t = Param { n: 0, d: 1 };
        self.level_at(near, p, p, t).map_or(0, |i| {
            self.levels[i].z_rounded(i128::from(p.x()), i128::from(p.y()), 1, true)
        })
    }

    /// Os índices, em ordem, dos níveis cuja caixa encosta na caixa de `a` a `b`.
    pub(crate) fn levels_near(&self, a: Point, b: Point) -> Vec<usize> {
        self.near(a, b)
    }

    /// A altura do chão no ponto `t` do trecho `a-b`, em cm.
    pub(crate) fn floor_along(&self, a: Point, b: Point, t: Param) -> i32 {
        self.z_of(self.level_at(&self.near(a, b), a, b, t), a, b, t)
    }

    /// Uma altura de que nenhum ponto do chão passa.
    pub(crate) fn most(&self) -> i32 {
        self.bounds.peak
    }

    /// A altura do chão no ponto, em cm.
    pub fn floor_at(&self, p: Point) -> i32 {
        let t = Param { n: 0, d: 1 };
        self.z_of(self.top_at(p), p, p, t)
    }

    /// O [`Self::floor_at`] do centro de cada célula de `cell` cm de uma grade de `cols` por `rows`, linha por linha. O centro é
    /// arredondado para baixo; o que sai do tabuleiro fica em 0. Cada nível só olha as células da caixa dele.
    pub fn floor_grid(&self, cell: i32, cols: i32, rows: i32) -> Vec<i32> {
        let size = usize::try_from(i64::from(cols.max(0)) * i64::from(rows.max(0))).unwrap_or(0);
        let mut out = vec![0; size];
        if cell <= 0 {
            return out;
        }
        let t = Param { n: 0, d: 1 };
        for (l, level) in self.levels.iter().enumerate() {
            let (x0, y0, x1, y1) = level.bbox;
            for j in (y0 / cell).max(0)..=(y1 / cell).min(rows - 1) {
                for i in (x0 / cell).max(0)..=(x1 / cell).min(cols - 1) {
                    let Ok(p) = Point::new(i * cell + cell / 2, j * cell + cell / 2) else {
                        continue;
                    };
                    let k = usize::try_from(j * cols + i).unwrap_or(usize::MAX);
                    if inside_at(p, p, t, &level.polygon)
                        && let Some(z) = out.get_mut(k)
                    {
                        // o último nível que contém o ponto vale
                        *z = self.z_of(Some(l), p, p, t);
                    }
                }
            }
        }
        out
    }

    /// CB10: confere o caminho da peça de altura `height` contra as divisas do chão. Cada vez que um trecho passa
    /// de um nível a outro, a diferença de altura no ponto da divisa precisa caber no degrau (para cima) e na
    /// descida (para baixo), os [`Steps`] da peça, que saem da altura dela. Devolve a primeira divisa que não cabe.
    ///
    /// O nível é olhado em cada corte do trecho com os lados dos polígonos e no meio de cada pedaço entre dois
    /// cortes, em ordem. O ponto do corte entra sozinho porque a borda pertence ao nível (P2): a ponta que para na
    /// beira já subiu, e o trecho que só encosta no canto de um nível passa por ele, do mesmo jeito que o trecho
    /// que para exatamente nesse canto. Assim, o que barra um trecho barra todo trecho mais longo na mesma reta, e
    /// a busca do Tick pode cortar ao meio.
    pub fn check_climb(
        &self,
        steps: impl Into<Steps>,
        points: &[Point],
    ) -> Result<(), ClimbRefusal> {
        self.check_with(steps.into(), points, None, |a, b, extra| {
            self.sweep(a, b, extra)
        })
    }

    /// O [`Ground::check_climb`] da reta `a-b` só no que `known` viu: a divisa com chão não visto de um dos lados não conta, nem a rampa
    /// não vista. A resposta não depende do que há fora dele.
    pub(crate) fn climbs_where_seen(
        &self,
        steps: Steps,
        (a, b): (Point, Point),
        known: &KnownFloor,
    ) -> bool {
        if self.levels.is_empty() || a == b || self.climb_block(steps, a, b).is_none() {
            return true;
        }
        // cortada também nas linhas das células vistas, cada pedaço fica dentro de uma só
        let side = i64::from(crate::known::CELL_CM);
        let ends = [(a.x(), b.x()), (a.y(), b.y())];
        let mut lines: Vec<Param> = Vec::new();
        for (p, q) in ends.map(|(p, q)| (i64::from(p), i64::from(q))) {
            let (low, high) = (p.min(q), p.max(q));
            let inside = (low.div_euclid(side) + 1..=high.div_euclid(side)).map(|k| k * side);
            lines.extend(inside.filter(|&v| v < high).map(|v| Param {
                n: i128::from((v - p).abs()),
                d: i128::from(high - low),
            }));
        }
        let sw = self.sweep(a, b, &lines);
        let seen = |w: &[Param]| {
            let (p, q) = (w[0], w[1]);
            let (n, d) = (p.n * q.d + q.n * p.d, 2 * p.d * q.d);
            let cell = |(from, to): (i32, i32), count: usize| {
                let (from, to) = (i128::from(from), i128::from(to));
                let at = (from * d + (to - from) * n).div_euclid(d * i128::from(side));
                usize::try_from(at).map_or(0, |at| at.min(count.saturating_sub(1)))
            };
            known.has(cell(ends[0], known.columns()), cell(ends[1], known.rows()))
        };
        let seen: Vec<bool> = sw.params.windows(2).map(seen).collect();
        let mut from = 0;
        for run in seen.chunk_by(|x, y| x == y) {
            let to = from + run.len();
            if run[0] {
                // o corte das pontas é da divisa com o não visto: vale o nível do pedaço
                let mut part = Sweep {
                    params: sw.params[from..=to].to_vec(),
                    levels: sw.levels[2 * from..=2 * to].to_vec(),
                };
                let last = part.levels.len() - 1;
                if from > 0 {
                    part.levels[0] = part.levels[1];
                }
                if to < seen.len() {
                    part.levels[last] = part.levels[last - 1];
                }
                if self.first_refusal(0, steps, a, b, &part).is_some() {
                    return false;
                }
            }
            from = to;
        }
        true
    }

    /// `climb_block` sem o salto.
    #[cfg(test)]
    pub(crate) fn climb_limit(&self, steps: Steps, a: Point, b: Point) -> Option<(Param, bool)> {
        self.climb_block(steps, a, b).map(|(t, upto, _)| (t, upto))
    }

    /// Até onde o trecho `a-b` passa pela conferência de `check_climb`, numa varredura só: `None` se passa
    /// inteiro; `Some((t, true, _))` se o começo até a fração `last` passa exatamente quando `last <= t`, e
    /// `Some((t, false, _))` quando `last < t`. É o que o Tick confere enquanto anda: o ponto exato da ordem, e não
    /// a posição arredondada ao centímetro, que mudaria a direção do trecho e a inclinação andada.
    ///
    /// O que barra é o primeiro ponto olhado que não passa: um corte (o começo que chega a ele já o pisa, P2) ou
    /// um pedaço (o começo só entra nele depois do corte em que ele começa).
    ///
    /// O terceiro valor diz se o que barra é uma descida maior que a da peça numa divisa, que ela pode saltar
    /// (R73, A4); subida e paredão não.
    pub(crate) fn climb_block(
        &self,
        steps: Steps,
        a: Point,
        b: Point,
    ) -> Option<(Param, bool, bool)> {
        if self.levels.is_empty() || a == b {
            return None;
        }
        let sw = self.sweep(a, b, &[]);
        let (e, r) = self.first_refusal(0, steps, a, b, &sw)?;
        Some((sw.params[e / 2], e % 2 == 1, is_drop(&r)))
    }

    /// CB10 com o salto declarado (R73, A4): como [`Ground::check_climb`], mas a primeira descida do caminho maior
    /// que a da peça, numa divisa, vira salto, e o resto do caminho não é conferido (o salto encerra o movimento).
    /// `Ok(None)`: o caminho passa andando. `Ok(Some(salto))`: a peça anda até a beira e pousa no primeiro ponto
    /// inteiro do trecho depois da divisa, no nível de baixo. A recusa fica como em `check_climb` quando o que barra
    /// primeiro é subida ou paredão, ou quando nenhum ponto serve de pouso.
    ///
    /// Os pontos inteiros são os do Tick: o ponto a `w / full` do trecho, em milésimos de centímetro, arredondado
    /// para o lado do começo. A beira é o último deles, até a divisa, cuja reta do começo do trecho passa andando;
    /// o pouso, o primeiro depois da divisa (no milésimo andado) cuja reta do começo do trecho salta entre os mesmos
    /// dois níveis da descida que barra o caminho e fica, de lá até ele, no nível de baixo, com o chão abaixo da beira.
    /// O pouso é procurado em até 256 pontos depois da divisa. A altura é a do pé na divisa do caminho, e não na da
    /// reta até o pouso, ao chão do pouso.
    pub fn check_climb_jump(
        &self,
        steps: impl Into<Steps>,
        points: &[Point],
    ) -> Result<Option<JumpDown>, ClimbRefusal> {
        let steps = steps.into();
        if self.levels.is_empty() {
            return Ok(None);
        }
        for (i, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let sw = self.sweep(a, b, &[]);
            let Some((e, r)) = self.first_refusal(i, steps, a, b, &sw) else {
                continue;
            };
            if !is_drop(&r) {
                return Err(r);
            }
            let full = length_millis(b.x() - a.x(), b.y() - a.y());
            let from = walked_limit(sw.params[e / 2], e % 2 == 1, full);
            let Some((_, land, foot)) = self.landing(steps, a, b, (from, full, full), |_| true)
            else {
                return Err(r);
            };
            let (_, edge) = self.edge(steps, a, b, from, full);
            return Ok(Some(JumpDown {
                segment: r.segment,
                edge,
                land,
                height: self.fall_height(foot, land),
            }));
        }
        Ok(None)
    }

    /// O pouso do salto no trecho `a-b` de `full` milésimos, cuja divisa exata está logo depois do milésimo
    /// `from`: o primeiro ponto inteiro ([`lerp`]) depois dele, até o milésimo `until`, cuja reta desde `a` salta e
    /// pousa nele ([`Ground::jump_to`]) entre os mesmos dois níveis da divisa, com o chão abaixo da beira, e que `ok`
    /// aceita. Olha no máximo `LANDING_TRIES` pontos. Devolve o milésimo, o ponto e o pé na beira (cm).
    pub(crate) fn landing(
        &self,
        steps: Steps,
        a: Point,
        b: Point,
        (from, until, full): (u64, u64, u64),
        ok: impl Fn(Point) -> bool,
    ) -> Option<(u64, Point, i32)> {
        // a divisa é a da rota, e não a que a reta até o ponto inteiro, um pouco torta, encontrar antes: os dois níveis
        // e o pé na beira, o chão exato do nível de cima
        let sw = self.sweep(a, b, &[]);
        let (e, _) = self.first_refusal(0, steps, a, b, &sw)?;
        let over = (sw.levels[e - 1], sw.levels[e]);
        let foot = self.z_of(over.0, a, b, sw.params[e / 2]);
        let mut w = from.checked_add(1)?;
        for _ in 0..LANDING_TRIES {
            if w > until.min(full) {
                return None;
            }
            let p = lerp(a, b, w, full);
            if self.jump_to(steps, a, p) == Some(over) && self.fall_height(foot, p) > 0 && ok(p) {
                return Some((w, p, foot));
            }
            w = next_turn(a, b, w, full)?;
        }
        None
    }

    /// Se a primeira coisa que barra quem anda de `a` a `p` é uma descida numa divisa, e dali até `p` a reta fica no nível
    /// de baixo.
    pub(crate) fn jumps_down(&self, steps: Steps, a: Point, p: Point) -> bool {
        self.jump_to(steps, a, p).is_some()
    }

    /// Se a reta de `a` a `p` é um salto que pousa em `p`: o primeiro ponto dela que barra quem anda é uma descida
    /// numa divisa (não o paredão), e dali até `p` ela fica no mesmo nível. Devolve os dois níveis dessa divisa, o de
    /// cima e o de baixo.
    fn jump_to(&self, steps: Steps, a: Point, p: Point) -> Option<(Option<usize>, Option<usize>)> {
        if a == p {
            return None;
        }
        let sw = self.sweep(a, p, &[]);
        let (e, r) = self.first_refusal(0, steps, a, p, &sw)?;
        let below = sw.levels[e];
        if !is_drop(&r) || sw.levels[e..].iter().any(|&l| l != below) {
            return None;
        }
        Some((sw.levels[e - 1], below))
    }

    /// A beira do trecho `a-b` de `full` milésimos: do milésimo `from` (a divisa exata) para trás, o primeiro
    /// ponto inteiro ([`lerp`]) a que a reta desde `a` chega andando, e o milésimo. É o recuo do Tick, sem os muros.
    fn edge(&self, steps: Steps, a: Point, b: Point, from: u64, full: u64) -> (u64, Point) {
        let mut w = from;
        loop {
            let p = lerp(a, b, w, full);
            let whole = |s: i32, e: i32| {
                (i128::from(e) - i128::from(s)) * i128::from(w) % i128::from(full.max(1)) == 0
            };
            if (whole(a.x(), b.x()) && whole(a.y(), b.y()))
                || self.check_climb(steps, &[a, p]).is_ok()
            {
                return (w, p);
            }
            match prev_turn(a, b, w, full) {
                Some(v) => w = v,
                None => return (0, a),
            }
        }
    }

    /// `check_climb` com o último trecho só até a fração `last` dele, pela varredura com o corte em `last`: a
    /// conta de referência de `Ground::climb_limit`.
    #[cfg(test)]
    fn check_climb_until(
        &self,
        steps: Steps,
        points: &[Point],
        last: Param,
    ) -> Result<(), ClimbRefusal> {
        self.check_with(steps, points, Some(last), |a, b, extra| {
            self.sweep(a, b, extra)
        })
    }

    /// A conferência de `check_climb` sobre a varredura que `sweep` dá a cada trecho. Com `until`, o último
    /// trecho só conta até essa fração.
    fn check_with(
        &self,
        steps: Steps,
        points: &[Point],
        until: Option<Param>,
        sweep: impl Fn(Point, Point, &[Param]) -> Sweep,
    ) -> Result<(), ClimbRefusal> {
        if self.levels.is_empty() {
            return Ok(());
        }
        let segments = points.len().saturating_sub(1);
        for (i, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let cut = until.filter(|_| i + 1 == segments);
            let sw = sweep(a, b, cut.as_slice());
            // os pontos olhados vão até o corte `last` (o ponto `2g`), ou até o fim
            let end = match cut {
                Some(t) => {
                    let g = sw
                        .params
                        .binary_search_by(|p| p.cmp(t))
                        .unwrap_or_else(|g| g.min(sw.params.len() - 1));
                    2 * g + 1
                }
                None => sw.levels.len(),
            };
            if let Some((e, refusal)) = self.first_refusal(i, steps, a, b, &sw)
                && e < end
            {
                return Err(refusal);
            }
        }
        Ok(())
    }

    /// O primeiro ponto olhado da varredura `sw` do trecho `i` (`a-b`) que não passa, e a recusa.
    fn first_refusal(
        &self,
        i: usize,
        steps: Steps,
        a: Point,
        b: Point,
        sw: &Sweep,
    ) -> Option<(usize, ClimbRefusal)> {
        let (up, down) = (steps.up, steps.down);
        for e in 1..sw.levels.len() {
            let (before, after) = (sw.levels[e - 1], sw.levels[e]);
            // a divisa entre um corte e o pedaço que começa nele é o corte; entre o pedaço e o corte do fim, é
            // esse corte
            if after != before
                && let Err(r) = self.climb(i, up, down, (before, after), a, b, sw.params[e / 2])
            {
                return Some((e, r));
            }
            // o paredão: o pedaço de rampa mais íngreme que 1 em 1 subindo, ou que √3 em 1 descendo
            if e % 2 == 1 {
                let (p, q) = (sw.params[e / 2], sw.params[e / 2 + 1]);
                if let Some(per_m) = after.and_then(|l| self.steep(l, a, b, p, q)) {
                    let refusal = ClimbRefusal {
                        segment: u32::try_from(i).unwrap_or(u32::MAX),
                        rise: per_m,
                        steep: true,
                    };
                    return Some((e, refusal));
                }
            }
        }
        None
    }

    /// Se o pedaço de `p` a `q` do trecho `a-b`, no nível `l`, é paredão (sobe mais que 1 em 1, ou desce mais que
    /// √3 em 1, R78), a inclinação em cm por metro (truncada). A conta de sim ou não é exata e não tem raiz (a de
    /// [`grade`]), sem depender do tamanho do pedaço.
    fn steep(&self, l: usize, a: Point, b: Point, p: Param, q: Param) -> Option<i32> {
        let (slope, vv) = self.levels[l].ramp_on(a, b, p, q)?;
        let (rx, ry) = (
            i128::from(b.x()) - i128::from(a.x()),
            i128::from(b.y()) - i128::from(a.y()),
        );
        if grade(slope, rx * rx + ry * ry, vv) != Grade::Wall {
            return None;
        }
        // cm por metro = 100 · subida / comprimento = 100 · 1000 · slope / (|v|² · comprimento em milésimos)
        let len = i128::from(length_millis(b.x() - a.x(), b.y() - a.y()));
        let per_m = 100_000 * slope / (vv * len).max(1);
        Some(i32::try_from(per_m).unwrap_or(if per_m > 0 { i32::MAX } else { i32::MIN }))
    }

    /// A varredura do trecho `a-b` (que não pode ter comprimento zero), cortado nos lados dos níveis, nas retas das
    /// pontas das rampas e em `extra`. O nível é olhado em cada corte e no meio de cada pedaço. O ponto do corte
    /// entra sozinho porque a borda pertence ao nível (P2): a ponta que para na beira já subiu, e o trecho que só
    /// encosta no canto de um nível passa por ele, do mesmo jeito que o trecho que para exatamente nesse canto.
    /// Assim, o que barra um trecho barra todo trecho mais longo na mesma reta, e a busca do Tick pode cortar ao
    /// meio.
    pub(crate) fn sweep(&self, a: Point, b: Point, extra: &[Param]) -> Sweep {
        let near = self.near(a, b);
        let strips: Vec<Strip> = near
            .iter()
            .map(|&l| Strip::new(a, b, &self.levels[l].polygon))
            .collect();
        let mut params: Vec<Param> = vec![Param { n: 0, d: 1 }, Param { n: 1, d: 1 }];
        params.extend(strips.iter().flat_map(|s| s.cuts.iter().copied()));
        params.extend(near.iter().flat_map(|&l| self.levels[l].axis_params(a, b)));
        params.extend(extra.iter().copied());
        params.sort_unstable_by(|p, q| p.cmp(*q));
        params.dedup_by(|p, q| p.cmp(*q) == Ordering::Equal);
        // cada nível só muda nos próprios cortes: no corte e no pedaço que começa nele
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
        let mut levels = Vec::with_capacity(2 * params.len() - 1);
        for e in 0..2 * params.len() - 1 {
            while let Some(&&(_, k, inside)) = next.peek().filter(|c| c.0 == e) {
                if inside {
                    holding.insert(k);
                } else {
                    holding.remove(&k);
                }
                next.next();
            }
            levels.push(holding.last().map(|&k| near[k]));
        }
        Sweep { params, levels }
    }

    /// CB10 (R74, R75): quanto custa subir pelo caminho, em milésimos de centímetro de passo, por cima do
    /// comprimento e do terreno difícil, que `check_path` conta. Cada centímetro subido custa `k` centímetros (2
    /// para o bípede e para `outro`, 1,5 para o quadrúpede), no degrau da divisa e na rampa; descer não custa nada.
    /// Na rampa, a subida é a da reta exata, arredondada para baixo uma vez por pedaço; no degrau, a diferença
    /// entre as alturas inteiras dos dois níveis, a mesma de `check_climb`. Não confere o degrau alto nem o
    /// paredão: isso é `check_climb`. O que a descida devolve (R78) é [`Ground::descent_gain`].
    pub fn climb_cost(&self, support: Support, points: &[Point]) -> u64 {
        let mut total: u64 = 0;
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a == b || self.levels.is_empty() {
                continue;
            }
            let m = self.marks(support, a, b, &[]);
            let sum = m
                .steps
                .iter()
                .chain(&m.ramps)
                .fold(0_u64, |acc, &c| acc.saturating_add(c));
            total = total.saturating_add(sum);
        }
        total
    }

    /// R78: quanto a descida pelas rampas devolve de passo, em milésimos de centímetro, pelo caminho. Cada
    /// centímetro descido na rampa devolve 0,25 cm, e o ganho de cada pedaço fica em no máximo 0,25 × o comprimento
    /// dele (o de 45°): mais íngreme que isso, o corpo freia. O degrau da divisa não devolve nada. O custo do
    /// caminho no Tick é o comprimento (dobrado no terreno difícil) mais [`Ground::climb_cost`] menos este ganho,
    /// e nunca fica abaixo de 0,75 × o comprimento.
    pub fn descent_gain(&self, points: &[Point]) -> u64 {
        let mut total: u64 = 0;
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a == b || self.levels.is_empty() {
                continue;
            }
            let m = self.marks(Support::Biped, a, b, &[]);
            let sum = m.gains.iter().fold(0_u64, |acc, &c| acc.saturating_add(c));
            total = total.saturating_add(sum);
        }
        total
    }

    /// R78: os testes de Equilíbrio da descida pelo caminho, em ordem. Cada trecho de rampa (os pedaços seguidos
    /// do mesmo nível, mesmo atravessando um ponto do caminho) que desce mais que 45° na direção andada pede um
    /// teste, na entrada, com a Dificuldade-base da faixa mais íngreme do trecho: 5 até 52° (1,28 m por metro,
    /// [`DESCENT_TEST_CM_PER_M`]) e 10 até 60°, bordas incluídas na faixa mais branda. Um pedaço mais brando, de
    /// outro nível ou fora de rampa encerra o trecho. Acima de 60° não é rampa: [`Ground::check_climb`] recusa
    /// como paredão, e aqui o pedaço só encerra o trecho. A jogada e as somas da Dificuldade são do motor de
    /// regras.
    pub fn descent_checks(&self, points: &[Point]) -> Vec<DescentCheck> {
        let mut out: Vec<DescentCheck> = Vec::new();
        if self.levels.is_empty() {
            return out;
        }
        // o nível do trecho de rampa aberto e a posição do teste dele em `out`
        let mut open: Option<(usize, usize)> = None;
        for (i, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if a == b {
                continue;
            }
            let sw = self.sweep(a, b, &[]);
            let full = length_millis(b.x() - a.x(), b.y() - a.y());
            let (rx, ry) = (
                i128::from(b.x()) - i128::from(a.x()),
                i128::from(b.y()) - i128::from(a.y()),
            );
            for (g, w) in sw.params.windows(2).enumerate() {
                let (p, q) = (w[0], w[1]);
                let band = sw.levels[2 * g + 1].and_then(|l| {
                    let (slope, vv) = self.levels[l].ramp_on(a, b, p, q)?;
                    match grade(slope, rx * rx + ry * ry, vv) {
                        Grade::Balance(d) => Some((l, d)),
                        Grade::Within | Grade::Wall => None,
                    }
                });
                let Some((l, d)) = band else {
                    open = None;
                    continue;
                };
                match open {
                    Some((ol, k)) if self.same_ramp(ol, l) => {
                        out[k].difficulty = out[k].difficulty.max(d)
                    }
                    _ => {
                        out.push(DescentCheck {
                            segment: u32::try_from(i).unwrap_or(u32::MAX),
                            entry: lerp(a, b, walked_upto(full, p), full),
                            difficulty: d,
                        });
                        open = Some((l, out.len() - 1));
                    }
                }
            }
        }
        out
    }

    /// Os dois níveis são a mesma rampa: um só, ou dois pedaços do mesmo plano, como o chão visto a corta.
    fn same_ramp(&self, a: usize, b: usize) -> bool {
        let plane = |l: usize| match self.levels[l].slope {
            Slope::Plane(p) => Some(p),
            Slope::Flat(_) | Slope::Ramp { .. } => None,
        };
        a == b || plane(a).is_some_and(|p| plane(b) == Some(p))
    }

    /// O custo da subida ao longo do trecho `a-b` (comprimento maior que zero), cortado também em `extra`: o dos
    /// degraus em cada corte (`steps`, um por corte) e o das rampas em cada pedaço (`ramps`, um por pedaço), em
    /// milésimos de centímetro.
    pub(crate) fn marks(&self, support: Support, a: Point, b: Point, extra: &[Param]) -> Marks {
        let half_millis = u128::from(support.climb_halves()) * 500;
        let sw = self.sweep(a, b, extra);
        let full = length_millis(b.x() - a.x(), b.y() - a.y());
        let mut steps = vec![0_u64; sw.params.len()];
        let mut ramps = vec![0_u64; sw.params.len() - 1];
        let mut gains = vec![0_u64; sw.params.len() - 1];
        for e in 1..sw.levels.len() {
            let (before, after) = (sw.levels[e - 1], sw.levels[e]);
            let at = sw.params[e / 2];
            if after != before {
                let rise =
                    i64::from(self.z_of(after, a, b, at)) - i64::from(self.z_of(before, a, b, at));
                if let Ok(rise) = u128::try_from(rise) {
                    let c = u64::try_from(half_millis * rise).unwrap_or(u64::MAX);
                    steps[e / 2] = steps[e / 2].saturating_add(c);
                }
            }
            if e % 2 == 1 {
                let (p, q) = (sw.params[e / 2], sw.params[e / 2 + 1]);
                let ramp = after.and_then(|l| self.levels[l].ramp_on(a, b, p, q));
                // a descida (R78): 0,25 × a altura descida, 250 milésimos por centímetro, para baixo, e no máximo
                // 0,25 × o comprimento do pedaço; mais íngreme que 45° o ganho fica no de 45°
                if let Some((slope, vv)) = ramp.filter(|&(slope, _)| slope < 0) {
                    let dn = q.n * p.d - p.n * q.d;
                    if let (Ok(drop), Ok(dn), Ok(vv), Ok(dd)) = (
                        u128::try_from(-slope),
                        u128::try_from(dn),
                        u128::try_from(vv),
                        u128::try_from(p.d * q.d),
                    ) {
                        let len = walked_upto(full, q).saturating_sub(walked_upto(full, p));
                        let gain = u64::try_from(250 * (drop * dn) / (vv * dd)).unwrap_or(u64::MAX);
                        gains[e / 2] = gain.min(len / 4);
                    }
                }
                if let Some((slope, vv)) = ramp.filter(|&(slope, _)| slope > 0) {
                    // subida = slope·(q - p) / |v|², com q - p = (q.n·p.d - p.n·q.d) / (p.d·q.d)
                    let dn = q.n * p.d - p.n * q.d;
                    let (Ok(slope), Ok(dn), Ok(vv), Ok(dd)) = (
                        u128::try_from(slope),
                        u128::try_from(dn),
                        u128::try_from(vv),
                        u128::try_from(p.d * q.d),
                    ) else {
                        continue;
                    };
                    let c = half_millis * (slope * dn) / (vv * dd);
                    ramps[e / 2] = u64::try_from(c).unwrap_or(u64::MAX);
                }
            }
        }
        Marks {
            params: sw.params,
            steps,
            ramps,
            gains,
        }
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
                steep: false,
            });
        }
        Ok(())
    }

    /// A mesma varredura, olhando todos os níveis em cada ponto, sem as faixas: a referência dos testes.
    #[cfg(test)]
    fn sweep_naive(&self, a: Point, b: Point, extra: &[Param]) -> Sweep {
        let all: Vec<usize> = (0..self.levels.len()).collect();
        let mut params = vec![Param { n: 0, d: 1 }, Param { n: 1, d: 1 }];
        for level in &self.levels {
            cuts(a, b, &level.polygon, &mut params);
            params.extend(level.axis_params(a, b));
        }
        params.extend(extra.iter().copied());
        crate::path::sort_params(&mut params);
        params.dedup_by(|p, q| p.cmp(*q) == Ordering::Equal);
        let mut levels = vec![self.level_at(&all, a, b, params[0])];
        for w in params.windows(2) {
            levels.push(self.level_at(&all, a, b, mid(w[0], w[1])));
            levels.push(self.level_at(&all, a, b, w[1]));
        }
        Sweep { params, levels }
    }

    /// O chão exato do nível `level` (ou de fora) no ponto `t` do trecho `a-b`, como fração `(num, den)`.
    #[cfg(test)]
    fn z_exact(&self, level: Option<usize>, a: Point, b: Point, t: Param) -> (i128, i128) {
        let slope = level.map_or(Slope::Flat(0), |l| self.levels[l].slope);
        match slope {
            Slope::Flat(z) => (i128::from(z), 1),
            Slope::Plane(plane) => {
                let at =
                    |a: i32, b: i32| i128::from(a) * t.d + (i128::from(b) - i128::from(a)) * t.n;
                plane.exact(at(a.x(), b.x()), at(a.y(), b.y()), t.d)
            }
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
                let vv = vx * vx + vy * vy;
                let px = i128::from(a.x()) * t.d + (i128::from(b.x()) - i128::from(a.x())) * t.n;
                let py = i128::from(a.y()) * t.d + (i128::from(b.y()) - i128::from(a.y())) * t.n;
                let proj =
                    (px - i128::from(from.x()) * t.d) * vx + (py - i128::from(from.y()) * t.d) * vy;
                if vv == 0 || proj <= 0 {
                    (i128::from(z_from), 1)
                } else if proj >= vv * t.d {
                    (i128::from(z_to), 1)
                } else {
                    let dz = i128::from(z_to) - i128::from(z_from);
                    (i128::from(z_from) * vv * t.d + dz * proj, vv * t.d)
                }
            }
        }
    }

    /// O raio do olho (`eye`, `ez`) ao ponto `z` da coluna em `to` passa abaixo do chão do nível `level` no
    /// ponto `t`: a comparação direta das duas alturas, em frações.
    #[cfg(test)]
    fn under(
        &self,
        level: Option<usize>,
        eye: Point,
        ez: i32,
        to: Point,
        z: i32,
        t: Param,
    ) -> bool {
        let (gn, gd) = self.z_exact(level, eye, to, t);
        let alt = i128::from(ez) * t.d + (i128::from(z) - i128::from(ez)) * t.n;
        alt * gd < gn * t.d
    }

    /// `shade` de referência para um ponto `z`: a varredura ingênua e a comparação direta em cada corte e nas
    /// pontas de cada pedaço.
    #[cfg(test)]
    fn hidden_naive(&self, eye: Point, ez: i32, to: Point, z: i32) -> bool {
        if eye == to {
            return false;
        }
        let sw = self.sweep_naive(eye, to, &[]);
        sw.levels.iter().enumerate().any(|(e, &level)| {
            let ends: &[Param] = if e % 2 == 0 {
                &sw.params[e / 2..=e / 2]
            } else {
                &sw.params[e / 2..=e / 2 + 1]
            };
            ends.iter().any(|&t| self.under(level, eye, ez, to, z, t))
        })
    }

    /// `check_climb` sobre a varredura de referência.
    #[cfg(test)]
    fn check_climb_naive(&self, steps: Steps, points: &[Point]) -> Result<(), ClimbRefusal> {
        self.check_with(steps, points, None, |a, b, extra| {
            self.sweep_naive(a, b, extra)
        })
    }

    /// Se alguma das alturas `zs` da coluna de `to` fica à vista do olho pelo chão e passa em `accept` (os
    /// muros, para a visão): o mesmo que `zs.iter().any(|&z| self.shade(eye, eye_z, to).sees(z) && accept(z))`,
    /// com `accept` sem efeito. Primeiro sem conta, as alturas cujo raio nunca desce abaixo do chão mais alto;
    /// depois pela grade dos limites (o raio passa abaixo do limite de baixo de alguma célula, e fica tapado, ou
    /// fica no de cima ou acima em todas, e fica à vista); e só pela varredura quando a grade não decide. O raio
    /// do olho ao ponto fica à vista se não passa abaixo do chão em nenhum ponto, que é a conta do `shade`.
    pub fn sees_any(
        &self,
        eye: Point,
        eye_z: i32,
        to: Point,
        zs: &[i32; 7],
        accept: impl Fn(i32) -> bool,
    ) -> bool {
        if self.levels.is_empty() || eye == to {
            return zs.iter().any(|&z| accept(z));
        }
        let mut done = [false; 7];
        for (i, &z) in zs.iter().enumerate() {
            if eye_z.min(z) >= self.bounds.peak {
                if accept(z) {
                    return true;
                }
                done[i] = true;
            }
        }
        if done.iter().all(|&d| d) {
            return false;
        }
        let v = self.bounds.verdict(eye, eye_z, to, zs);
        for (i, &z) in zs.iter().enumerate() {
            if !done[i] && v[i].is_some() {
                if v[i] == Some(true) && accept(z) {
                    return true;
                }
                done[i] = true;
            }
        }
        if done.iter().all(|&d| d) {
            return false;
        }
        let shade = self.shade(eye, eye_z, to);
        zs.iter()
            .zip(done)
            .any(|(&z, d)| !d && shade.sees(z) && accept(z))
    }

    /// O chão não tapa o raio do olho (`eye`, `eye_z`) ao ponto (`to`, `z`): o mesmo que [`Ground::sees_any`] com uma
    /// altura só, para quem confere muitos pontos.
    ///
    /// Anda pela grade do ponto ao olho, porque é perto do ponto que o raio passa baixo, e para quando ele sobe
    /// acima do chão mais alto. A célula que os limites não decidem sai dos níveis dela (`dips_in`); o que
    /// ela não resolve fica com a conta de [`Ground::sees_any`].
    pub fn sees(&self, eye: Point, eye_z: i32, to: Point, z: i32) -> bool {
        if self.levels.is_empty() || eye == to || eye_z.min(z) >= self.bounds.peak {
            return true;
        }
        self.walk(to, z, eye, eye_z)
            .unwrap_or_else(|| self.sees_any(eye, eye_z, to, &[z; 7], |_| true))
    }

    /// Se o segmento de (`a`, `az`) a (`b`, `bz`) nunca passa abaixo do chão, ou `None` se a grade e os níveis das
    /// células não decidem. A posição no segmento é `t / full`, com `t` inteiro em todo corte: `full` é o produto dos dois lados,
    /// e as retas da grade e os lados das caixas são de x ou de y inteiro.
    fn walk(&self, a: Point, az: i32, b: Point, bz: i32) -> Option<bool> {
        let g = &self.bounds;
        let plain = |z: i32| (-PLAIN_HEIGHT..=PLAIN_HEIGHT).contains(&z);
        if !plain(az) || !plain(bz) || g.start.is_empty() {
            return None;
        }
        let (ax, ay) = (i64::from(a.x()), i64::from(a.y()));
        let (dx, dy) = (i64::from(b.x()) - ax, i64::from(b.y()) - ay);
        let (kx, ky) = (dy.abs().max(1), dx.abs().max(1));
        let ray = Ray {
            x: (ax, dx, kx),
            y: (ay, dy, ky),
            full: if dx == 0 { dy.abs() } else { dx.abs() * kx },
            z: i64::from(az),
            rise: i64::from(bz) - i64::from(az),
        };
        let side = g.side.max(1);
        // fora da caixa da grade o chão é 0
        let Some((t_in, t_out)) = ray.inside(
            (g.x0, g.y0, g.x0 + g.nx * side, g.y0 + g.ny * side),
            (0, ray.full),
        ) else {
            return Some(!ray.dips(0, (0, ray.full)));
        };
        if (t_in > 0 && ray.dips(0, (0, t_in)))
            || (t_out < ray.full && ray.dips(0, (t_out, ray.full)))
        {
            return Some(false);
        }
        let cell = |(e, d, _): (i64, i64, i64), o: i64| {
            ((e - o) * ray.full + d * t_in).div_euclid(ray.full * side)
        };
        let (mut cx, mut cy) = (cell(ray.x, g.x0), cell(ray.y, g.y0));
        // o `t` em que o raio cruza a próxima reta da grade, e o quanto ele anda de uma à outra
        let next = |(e, d, k): (i64, i64, i64), o: i64, c: i64| match d.signum() {
            1 => (o + (c + 1) * side - e) * k,
            -1 => (e - (o + c * side)) * k,
            _ => i64::MAX,
        };
        let (mut tx, mut ty) = (next(ray.x, g.x0, cx), next(ray.y, g.y0, cy));
        let mut enter = t_in;
        let mut sure = true;
        let mut work = Work::default();
        loop {
            let exit = t_out.min(tx).min(ty);
            let span = (enter, exit);
            let (lo, hi) = g.at(cx, cy);
            if ray.dips(lo, span) {
                return Some(false);
            }
            if ray.dips(hi, span) {
                match self.dips_in(&ray, g.ids_at(cx, cy)?, span, &mut work) {
                    Some(true) => return Some(false),
                    Some(false) => {}
                    None => sure = false,
                }
            }
            if exit >= t_out || (ray.rise >= 0 && !ray.dips(g.peak, (exit, exit))) {
                return sure.then_some(true);
            }
            if tx == exit {
                cx += dx.signum();
                tx += side * kx;
            }
            if ty == exit {
                cy += dy.signum();
                ty += side * ky;
            }
            enter = exit;
        }
    }

    /// Se o raio passa abaixo do chão no pedaço `span`, dentro de uma célula com os níveis `ids`; `None` se a conta
    /// não serve para algum deles.
    ///
    /// Cada nível, e o chão de fora por baixo de todos, vale onde nenhum dos seguintes o cobre. Então basta achar um
    /// ponto do raio dentro dele, abaixo dele e fora dos seguintes.
    fn dips_in(&self, ray: &Ray, ids: &[u32], span: (i64, i64), work: &mut Work) -> Option<bool> {
        let level = |i: u32| usize::try_from(i).ok().and_then(|i| self.levels.get(i));
        let whole = Part {
            order: 0,
            from: ray.at(span.0),
            to: ray.at(span.1),
        };
        // o primeiro acima do raio em algum ponto da célula; os de antes dele não importam
        let above = |i: u32| level(i).is_none_or(|l| ray.dips(l.z_range().1, span));
        let first = if ray.dips(0, span) {
            0
        } else {
            1 + ids.iter().position(|&i| above(i)).unwrap_or(ids.len())
        };
        let Work { parts, long } = work;
        parts.clear();
        if first == 0 {
            parts.push(whole);
        }
        for (k, &i) in ids.iter().enumerate().skip(first.saturating_sub(1)) {
            let l = level(i)?;
            if l.form != Form::Any {
                ray.parts_in(l, whole, k + 1, parts)?;
                continue;
            }
            // o polígono qualquer pode ter muitos lados: corta-se o raio todo uma vez, e cada célula tira daí o dela
            let at = match long.iter().position(|(j, _)| *j == i) {
                Some(at) => at,
                None => {
                    let ray_whole = Part {
                        order: 0,
                        from: ray.at(0),
                        to: ray.at(ray.full),
                    };
                    let mut cuts = Vec::new();
                    ray.parts_in(l, ray_whole, 0, &mut cuts)?;
                    long.push((i, cuts));
                    long.len() - 1
                }
            };
            let cuts = long.get(at).map_or(&[][..], |(_, c)| c.as_slice());
            let own = cuts.iter().filter_map(|c| whole.cut(c.from, c.to));
            parts.extend(own.map(|c| Part { order: k + 1, ..c }));
        }
        for (n, own) in parts.iter().enumerate() {
            let slope = match own.order.checked_sub(1) {
                None => Slope::Flat(0),
                Some(k) => level(*ids.get(k)?)?.slope,
            };
            let over = &parts[n + 1..];
            for (line, piece) in ray.over(slope, *own)?.into_iter().flatten() {
                if line.dips_outside(piece, over) {
                    return Some(true);
                }
            }
        }
        Some(false)
    }

    /// CB3 com altura: o que o chão tapa na coluna vertical em `to`, vista do olho em `eye` à altura `eye_z` (cm
    /// absolutos). O raio do olho a um ponto `z` da coluna é barrado se, em algum ponto do caminho, passa abaixo
    /// do chão; tocar a superfície não barra. O chão aqui é o exato, sem o arredondamento de `floor_at`: cada
    /// nível é um plano, ou uma rampa constante além das pontas, e o raio é uma reta, então a diferença entre os
    /// dois só muda de sentido nos cortes da varredura (lados dos polígonos e retas das pontas das rampas). Basta
    /// olhar o chão em cada corte (a borda é do nível que vale no ponto, P2) e, de cada pedaço, as duas pontas pelo
    /// nível do pedaço (o limite de quem chega à beira por dentro).
    ///
    /// Num corte em `t` (de 0 a 1) com chão `g`, o raio passa abaixo dele quando `z < eye_z + (g - eye_z) / t`;
    /// em `t = 0` (o próprio olho), quando `eye_z < g`, qualquer que seja `z`. O limiar de cada ponto é uma fração
    /// exata, guardada só pelo piso e pelo teto, que bastam para comparar com alturas inteiras.
    pub fn shade(&self, eye: Point, eye_z: i32, to: Point) -> Shade {
        if self.levels.is_empty() || eye == to {
            return Shade::Clear;
        }
        let sw = self.sweep(eye, to, &[]);
        let ez = i128::from(eye_z);
        let (rx, ry) = (
            i128::from(to.x()) - i128::from(eye.x()),
            i128::from(to.y()) - i128::from(eye.y()),
        );
        let mut worst: Option<(i128, i128)> = None;
        // o limiar menos `ez`, `num / den` com `den > 0`, do nível `level` no ponto `t`; `None` com `t = 0` e o
        // olho abaixo do chão
        let mut look = |level: Option<usize>, t: Param| -> bool {
            let slope = level.map_or(Slope::Flat(0), |l| self.levels[l].slope);
            // a altura do chão no ponto, `g = gn / gd`, e o limiar `(g - ez) · t.d / t.n`, sem o `t.d` da rampa
            let (num, den) = match slope {
                Slope::Flat(z) => ((i128::from(z) - ez) * t.d, t.n),
                Slope::Plane(plane) => {
                    let (px, py) = (
                        i128::from(eye.x()) * t.d + rx * t.n,
                        i128::from(eye.y()) * t.d + ry * t.n,
                    );
                    // g = gn / gd, com gd = d·t.d: o limiar é (gn - ez·gd) / (d·t.n)
                    let (gn, gd) = plane.exact(px, py, t.d);
                    (gn - ez * gd, i128::from(plane.d.max(1)) * t.n)
                }
                Slope::Ramp {
                    from,
                    z_from,
                    to: end,
                    z_to,
                } => {
                    let (vx, vy) = (
                        i128::from(end.x()) - i128::from(from.x()),
                        i128::from(end.y()) - i128::from(from.y()),
                    );
                    let vv = vx * vx + vy * vy;
                    // a projeção no eixo, (P - from)·v, vezes t.d
                    let proj = ((i128::from(eye.x()) - i128::from(from.x())) * vx
                        + (i128::from(eye.y()) - i128::from(from.y())) * vy)
                        * t.d
                        + (rx * vx + ry * vy) * t.n;
                    if proj <= 0 {
                        ((i128::from(z_from) - ez) * t.d, t.n)
                    } else if proj >= vv * t.d {
                        ((i128::from(z_to) - ez) * t.d, t.n)
                    } else {
                        let dz = i128::from(z_to) - i128::from(z_from);
                        ((i128::from(z_from) - ez) * vv * t.d + dz * proj, vv * t.n)
                    }
                }
            };
            if t.n == 0 {
                return num > 0; // o olho abaixo do chão: tapa tudo
            }
            let (lo, hi) = (
                ez + num.div_euclid(den),
                ez + (num + den - 1).div_euclid(den),
            );
            worst = Some(worst.map_or((lo, hi), |(a, b)| (a.max(lo), b.max(hi))));
            false
        };
        for (e, &level) in sw.levels.iter().enumerate() {
            let full = if e % 2 == 0 {
                look(level, sw.params[e / 2])
            } else {
                look(level, sw.params[e / 2]) || look(level, sw.params[e / 2 + 1])
            };
            if full {
                return Shade::Full;
            }
        }
        match worst {
            Some((floor, ceil)) => Shade::Below {
                floor: i64::try_from(floor).unwrap_or(i64::MAX),
                ceil: i64::try_from(ceil).unwrap_or(i64::MAX),
            },
            None => Shade::Clear,
        }
    }

    /// A altura da queda de quem sai de `from` e chega ao chão em `to`, em cm: a diferença entre as bases (CB10),
    /// nunca negativa. O Aterrissar e o dano de cada criatura são do motor de regras (R73, A7; R77).
    pub fn fall_height(&self, from_foot: i32, to: Point) -> i32 {
        (i64::from(from_foot) - i64::from(self.floor_at(to)))
            .clamp(0, i64::from(i32::MAX))
            .try_into()
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::{Form, Ground, GroundLevel, Shade, Slope, Strip, mid};

    use crate::geometry::Point;
    use crate::path::{Param, inside_at};
    use proptest::prelude::*;

    #[allow(clippy::panic)]
    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| panic!("ponto"))
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        // o salto é o da descida que barra a rota: a reta do começo ao pouso salta entre os mesmos dois níveis, a
        // altura é a do pé nessa divisa ao chão do pouso, e o pouso fica abaixo da beira
        #[test]
        fn the_jump_is_over_the_drop_that_stops_the_route(
            levels in prop::collection::vec(
                (
                    prop::collection::vec((-30_i32..=60, -30_i32..=60), 3..5),
                    (-30_i32..=60, -30_i32..=60, -80_i32..=80),
                    (-30_i32..=60, -30_i32..=60, -80_i32..=80),
                    any::<bool>(),
                ),
                1..4,
            ),
            (ax, ay, bx, by) in (-30_i32..=60, -30_i32..=60, -30_i32..=60, -30_i32..=60),
            height in 8_i32..=60,
        ) {
            let g = Ground::new(levels.into_iter().map(|(poly, (fx, fy, zf), (tx, ty, zt), ramp)| {
                let slope = if ramp && (fx, fy) != (tx, ty) {
                    Slope::Ramp { from: p(fx, fy), z_from: zf, to: p(tx, ty), z_to: zt }
                } else {
                    Slope::Flat(zf)
                };
                GroundLevel::new(poly.into_iter().map(|(x, y)| p(x, y)).collect(), slope)
            }).collect());
            let (a, b) = (p(ax, ay), p(bx, by));
            let Ok(Some(d)) = g.check_climb_jump(height, &[a, b]) else {
                return Ok(());
            };
            // os níveis e o pé da primeira divisa que barra na reta `a-q`
            let over = |q: Point| {
                let sw = g.sweep(a, q, &[]);
                g.first_refusal(0, height.into(), a, q, &sw).map(|(e, _)| {
                    let (up, down) = (sw.levels[e - 1], sw.levels[e]);
                    ((up, down), g.z_of(up, a, q, sw.params[e / 2]))
                })
            };
            let Some((route, foot)) = over(b) else {
                return Err(TestCaseError::fail("a rota que salta não barra"));
            };
            prop_assert_eq!(over(d.land).map(|o| o.0), Some(route));
            prop_assert_eq!(d.height, foot - g.floor_at(d.land));
            prop_assert!(d.height > 0);
        }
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
            prop_assert_eq!(g.check_climb(h, &pts), g.check_climb_naive(h.into(), &pts));
        }

        // a varredura dá, em cada corte e em cada meio, o mesmo nível que olhar todos os níveis naquele ponto
        #[test]
        fn the_sweep_matches_level_at(
            levels in prop::collection::vec(
                (prop::collection::vec((0_i32..=8, 0_i32..=8), 3..6), -300_i32..=300, any::<bool>()),
                1..5,
            ),
            (ax, ay, bx, by) in (0_i32..=10, 0_i32..=10, 0_i32..=10, 0_i32..=10),
        ) {
            let g = Ground::new(levels.iter().map(|(pts, z, ramp)| {
                let poly: Vec<Point> = pts.iter().map(|&(x, y)| p(2 * x, 2 * y)).collect();
                let slope = if *ramp && poly[0] != poly[1] {
                    Slope::Ramp { from: poly[0], z_from: 0, to: poly[1], z_to: *z }
                } else {
                    Slope::Flat(*z)
                };
                GroundLevel::new(poly, slope)
            }).collect());
            let (a, b) = (p(2 * ax, 2 * ay), p(2 * bx, 2 * by));
            if a == b {
                return Ok(());
            }
            let sw = g.sweep(a, b, &[]);
            let all: Vec<usize> = (0..g.levels.len()).collect();
            prop_assert_eq!(sw.levels.len(), 2 * sw.params.len() - 1);
            for (e, &level) in sw.levels.iter().enumerate() {
                let t = if e % 2 == 0 {
                    sw.params[e / 2]
                } else {
                    mid(sw.params[e / 2], sw.params[e / 2 + 1])
                };
                prop_assert_eq!(level, g.level_at(&all, a, b, t), "ponto {}", e);
            }
        }

        // o limite de uma varredura só dá a mesma resposta que conferir o começo do trecho até cada fração, com o
        // corte nela
        #[test]
        fn the_climb_limit_matches_the_prefix_check(
            levels in prop::collection::vec(
                (prop::collection::vec((0_i32..=8, 0_i32..=8), 3..6), -300_i32..=300, any::<bool>()),
                1..5,
            ),
            (ax, ay, bx, by) in (0_i32..=10, 0_i32..=10, 0_i32..=10, 0_i32..=10),
            h in 1_i32..=400,
            (n, d) in (0_i128..=64, 1_i128..=64),
        ) {
            let g = Ground::new(levels.iter().map(|(pts, z, ramp)| {
                let poly: Vec<Point> = pts.iter().map(|&(x, y)| p(2 * x, 2 * y)).collect();
                let slope = if *ramp && poly[0] != poly[1] {
                    Slope::Ramp { from: poly[0], z_from: 0, to: poly[1], z_to: *z }
                } else {
                    Slope::Flat(*z)
                };
                GroundLevel::new(poly, slope)
            }).collect());
            let (a, b) = (p(2 * ax, 2 * ay), p(2 * bx, 2 * by));
            if a == b {
                return Ok(());
            }
            let sw = g.sweep(a, b, &[]);
            // as frações sorteadas e as dos próprios cortes, onde a diferença entre `<` e `<=` aparece
            let mut lasts = vec![Param { n: n.min(d), d }];
            lasts.extend(sw.params.iter().copied());
            for last in lasts {
                let want = g.check_climb_until(h.into(), &[a, b], last).is_ok();
                let got = match g.climb_limit(h.into(), a, b) {
                    None => true,
                    Some((t, true)) => last.cmp(t) != std::cmp::Ordering::Greater,
                    Some((t, false)) => last.cmp(t) == std::cmp::Ordering::Less,
                };
                prop_assert_eq!(got, want, "até {:?}", last);
            }
        }

        // o que o chão tapa numa coluna: o limiar dá, para cada altura inteira, o mesmo que comparar o raio com o
        // chão ponto a ponto na varredura ingênua; e nenhum ponto sorteado no caminho tem o raio abaixo do chão
        // sem que a coluna esteja tapada ali
        #[test]
        fn the_shade_matches_the_naive_ray(
            levels in prop::collection::vec(
                (prop::collection::vec((0_i32..=8, 0_i32..=8), 3..6), -300_i32..=300, any::<bool>(), (0_i32..=8, 0_i32..=8, -300_i32..=300)),
                1..5,
            ),
            (ax, ay, bx, by) in (0_i32..=10, 0_i32..=10, 0_i32..=10, 0_i32..=10),
            ez in -350_i32..=400,
            ks in prop::collection::vec(1_i128..64, 8),
        ) {
            let g = Ground::new(levels.iter().map(|(pts, z, ramp, (fx, fy, zt))| {
                let poly: Vec<Point> = pts.iter().map(|&(x, y)| p(2 * x, 2 * y)).collect();
                let from = poly[0];
                let to = p(2 * fx, 2 * fy);
                let slope = if *ramp && from != to {
                    Slope::Ramp { from, z_from: *z, to, z_to: *zt }
                } else {
                    Slope::Flat(*z)
                };
                GroundLevel::new(poly, slope)
            }).collect());
            let (eye, to) = (p(2 * ax, 2 * ay), p(2 * bx, 2 * by));
            let shade = g.shade(eye, ez, to);
            let all: Vec<usize> = (0..g.levels.len()).collect();
            for z in -320_i32..=420 {
                prop_assert_eq!(shade.sees(z), !g.hidden_naive(eye, ez, to, z), "z {}: {:?}", z, shade);
                for &k in &ks {
                    let t = Param { n: k, d: 64 };
                    let level = g.level_at(&all, eye, to, t);
                    if eye != to && g.under(level, eye, ez, to, z, t) {
                        prop_assert!(!shade.sees(z), "z {} tapado em {}/64", z, k);
                    }
                }
            }
            // `sees_part`: ver um trecho de altura positiva pede ver o topo, e basta ver um centímetro abaixo dele
            if let Shade::Below { floor, ceil } = shade {
                prop_assert!(ceil == floor || ceil == floor + 1);
            }
            for (foot, top) in [(-5, 0), (0, 170), (100, 101), (-300, 400), (10, 10)] {
                if shade.sees_part(foot, top) {
                    prop_assert!(foot < top && shade.sees(top));
                }
                if foot < top && shade.sees(top - 1) {
                    prop_assert!(shade.sees_part(foot, top));
                }
            }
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

    /// Um nível sorteado num campo de 30 m: retângulo, pente (dentes em cima), rampa ou polígono qualquer.
    fn shape(kind: u8, (x, y, w, h): (i32, i32, i32, i32), z: i32, zt: i32, n: i32) -> GroundLevel {
        let (w, h) = (w.max(4), h.max(4));
        let rect = vec![p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)];
        match kind % 5 {
            // o nível sem vértice, que não contém nada
            4 => GroundLevel::new(Vec::new(), Slope::Flat(z)),
            0 => GroundLevel::new(rect, Slope::Flat(z)),
            1 => {
                let teeth = n.clamp(1, 40);
                let tw = (w / (2 * teeth)).max(1);
                let mut poly = vec![p(x, y), p(x + 2 * teeth * tw, y)];
                for j in (0..2 * teeth).rev() {
                    let top = if j % 2 == 0 { y + h } else { y + h / 2 };
                    poly.push(p(x + (j + 1) * tw, top));
                    poly.push(p(x + j * tw, top));
                }
                GroundLevel::new(poly, Slope::Flat(z))
            }
            2 => GroundLevel::new(
                rect,
                Slope::Ramp {
                    from: p(x + w / 4, y),
                    z_from: z,
                    to: p(x + w - w / 4, y + n),
                    z_to: zt,
                },
            ),
            _ => GroundLevel::new(
                vec![
                    p(x, y),
                    p(x + w, y + n),
                    p(x + w / 2, y + h),
                    p(x + n, y + h / 3),
                ],
                Slope::Flat(z),
            ),
        }
    }

    // um nível sem vértice não contém ponto nenhum, nem quebra a grade; com um nível pequeno num campo grande,
    // o raio fora da caixa da grade é um pedaço só
    #[test]
    fn a_level_without_vertices_is_left_out() {
        let empty = GroundLevel::new(Vec::new(), Slope::Flat(500));
        let g = Ground::new(vec![empty.clone()]);
        assert_eq!(g.bounds.nx, 0);
        assert_eq!(g.floor_at(p(10, 10)), 0);
        let zs = [10, 20, 30, 40, 50, 60, 70];
        assert!(g.sees_any(p(0, 0), 100, p(30000, 0), &zs, |_| true));
        let small = GroundLevel::new(
            vec![p(15000, -100), p(15200, -100), p(15200, 100), p(15000, 100)],
            Slope::Flat(300),
        );
        let g = Ground::new(vec![empty, small]);
        assert_eq!(
            g.bounds.verdict(p(0, 0), 100, p(30000, 0), &zs),
            [Some(false); 7]
        );
        assert_eq!(
            g.bounds.verdict(p(0, 500), 100, p(30000, 500), &zs),
            [Some(true); 7]
        );
        assert!(!g.sees_any(p(0, 0), 100, p(30000, 0), &zs, |_| true));
    }

    // o raio que atravessa a rampa de lado anda numa altura só dela, no pé, no meio e no alto
    #[test]
    fn the_ray_across_a_ramp() {
        let rect = vec![p(0, 0), p(300, 0), p(300, 400), p(0, 400)];
        let slope = Slope::Ramp {
            from: p(50, 0),
            z_from: 0,
            to: p(250, 0),
            z_to: 200,
        };
        let g = Ground::new(vec![GroundLevel::new(rect, slope)]);
        let (mut seen, mut hidden) = (0, 0);
        for x in (0..=300).step_by(7) {
            for (ez, z) in (0..=220)
                .step_by(5)
                .flat_map(|h| [(h, h), (h + 3, h - 3), (h - 3, h + 3)])
            {
                let (eye, to) = (p(x, -30), p(x, 430));
                let want = g.shade(eye, ez, to).sees(z);
                assert_eq!(g.sees(eye, ez, to, z), want, "{x} {ez} {z}");
                assert_eq!(g.sees(to, ez, eye, z), g.shade(to, ez, eye).sees(z));
                *(if want { &mut seen } else { &mut hidden }) += 1;
            }
        }
        assert!(seen > 1000 && hidden > 1000, "{seen} {hidden}");
    }

    // a grade nunca passa do teto de células, nem nos mapas mais largos ou mais finos
    #[test]
    fn the_grid_stays_under_its_cap() {
        for (w, h) in [
            (65_534, 65_534),
            (116, 63_392),
            (63_392, 116),
            (1, 1),
            (40, 65_534),
            (20_000, 333),
        ] {
            let g = Ground::new(vec![GroundLevel::new(
                vec![
                    p(-32_767, -32_767),
                    p(-32_767 + w, -32_767),
                    p(-32_767 + w, -32_767 + h),
                    p(-32_767, -32_767 + h),
                ],
                Slope::Flat(10),
            )]);
            let b = &g.bounds;
            assert!(b.nx * b.ny <= 16_384, "{w} x {h}: {} x {}", b.nx, b.ny);
            assert_eq!(usize::try_from(b.nx * b.ny).ok(), Some(b.lo.len()));
            assert!(b.side >= 20 && b.side % 2 == 0);
        }
    }

    fn field() -> impl Strategy<Value = Ground> {
        prop::collection::vec(
            (
                any::<u8>(),
                (0_i32..3000, 0_i32..3000, 0_i32..3000, 0_i32..3000),
                -300_i32..=300,
                -300_i32..=300,
                0_i32..60,
            ),
            1..12,
        )
        .prop_map(|v| {
            Ground::new(
                v.into_iter()
                    .map(|(k, r, z, zt, n)| shape(k, r, z, zt, n))
                    .collect(),
            )
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        // a grade dos limites: o chão exato em todo ponto fica entre os limites de cada célula fechada que o contém
        #[test]
        fn the_bounds_hold_the_ground(
            g in field(),
            pts in prop::collection::vec((-100_i32..6100, -100_i32..6100), 64),
        ) {
            let b = &g.bounds;
            let t = Param { n: 0, d: 1 };
            let all: Vec<usize> = (0..g.levels.len()).collect();
            // sem grade (só níveis sem vértice), o chão é 0 em toda parte
            if b.nx == 0 {
                for &(x, y) in &pts {
                    prop_assert_eq!(g.floor_at(p(x, y)), 0);
                }
                return Ok(());
            }
            // os pontos sorteados, os vértices e as quinas das células perto deles
            let mut probe: Vec<Point> = pts.iter().map(|&(x, y)| p(x, y)).collect();
            probe.extend(g.levels.iter().flat_map(|l| l.polygon.iter().copied()));
            for &(x, y) in &pts {
                let (cx, cy) = ((i64::from(x) - b.x0).div_euclid(b.side), (i64::from(y) - b.y0).div_euclid(b.side));
                let (qx, qy) = (b.x0 + cx * b.side, b.y0 + cy * b.side);
                if let (Ok(qx), Ok(qy)) = (i32::try_from(qx), i32::try_from(qy)) {
                    probe.push(p(qx, qy));
                }
            }
            for q in probe {
                let (num, den) = g.z_exact(g.level_at(&all, q, q, t), q, q, t);
                prop_assert!(den > 0);
                let (rx, ry) = (i64::from(q.x()) - b.x0, i64::from(q.y()) - b.y0);
                let cxs = [rx.div_euclid(b.side), (rx - 1).div_euclid(b.side)];
                let cys = [ry.div_euclid(b.side), (ry - 1).div_euclid(b.side)];
                for &cx in &cxs {
                    for &cy in &cys {
                        // a célula fechada contém o ponto
                        if rx < cx * b.side || rx > (cx + 1) * b.side || ry < cy * b.side || ry > (cy + 1) * b.side {
                            continue;
                        }
                        let (lo, hi) = b.at(cx, cy);
                        prop_assert!(
                            i128::from(lo) * den <= num && num <= i128::from(hi) * den,
                            "ponto {:?} na célula {},{}: chão {}/{} fora de [{}, {}]", q, cx, cy, num, den, lo, hi
                        );
                    }
                }
            }
        }

        // o raio de uma altura só dá o mesmo que a varredura, com caixas que se cobrem e se encostam nos mesmos
        // lados, e com o raio pelas retas delas
        #[test]
        fn one_ray_sees_like_the_sweep(
            boxes in prop::collection::vec(((0_i32..12, 0_i32..12), (1_i32..7, 1_i32..7), -3_i32..=3, any::<bool>()), 1..14),
            step in prop::sample::select(vec![20_i32, 25, 50, 137, 500]),
            (heights, odd) in (1_i32..60, prop::option::of(any::<u8>())),
            rays in prop::collection::vec(((-2_i32..20, -2_i32..20, 0_i32..20, 0_i32..20), (-2_i32..20, -2_i32..20, 0_i32..20, 0_i32..20), -4_i32..8, -4_i32..8, any::<bool>()), 24),
        ) {
            let mut levels: Vec<GroundLevel> = boxes
                .iter()
                .map(|&((x, y), (w, h), z, turn)| {
                    let (x0, y0, x1, y1) = (x * step, y * step, (x + w) * step, (y + h) * step);
                    let mut poly = vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
                    if turn {
                        poly.reverse();
                    }
                    GroundLevel::new(poly, Slope::Flat(z * heights))
                })
                .collect();
            prop_assert!(levels.iter().all(|l| l.form == Form::Box));
            if let Some(k) = odd {
                levels.push(shape(k, (step, step, 3 * step, 2 * step), heights, -heights, 7));
            }
            let g = Ground::new(levels);
            for ((ax, ay, fx, fy), (bx, by, gx, gy), ez, z, whole) in rays {
                let f = |k: i32, f: i32| k * step + if whole { 0 } else { f };
                let (eye, to) = (p(f(ax, fx), f(ay, fy)), p(f(bx, gx), f(by, gy)));
                for (ez, z) in [(ez * heights, z * heights), (ez * heights + 1, z * heights), (ez * heights, z * heights - 1)] {
                    let want = eye == to || g.shade(eye, ez, to).sees(z);
                    prop_assert_eq!(g.sees(eye, ez, to, z), want, "{:?} {} {:?} {}", eye, ez, to, z);
                }
                let all: Vec<usize> = (0..g.levels.len()).collect();
                for q in [eye, to] {
                    prop_assert_eq!(g.top_at(q), g.level_at(&all, q, q, Param { n: 0, d: 1 }));
                }
            }
        }

        // o mesmo com rampas, convexos e côncavos numa grade miúda, em que o raio passa muito por vértices, lados e
        // pontas de rampa
        #[test]
        fn one_ray_sees_like_the_sweep_on_a_lattice(
            shapes in prop::collection::vec(
                (prop::collection::vec((0_i32..=8, 0_i32..=8), 3..7), (0_i32..8, 0_i32..8), -3_i32..=3, prop::option::of((0_i32..=8, 0_i32..=8, 0_i32..=8, 0_i32..=8, -3_i32..=3))),
                1..7,
            ),
            step in prop::sample::select(vec![5_i32, 40, 170]),
            heights in 1_i32..60,
            rays in prop::collection::vec((-1_i32..17, -1_i32..17, -1_i32..17, -1_i32..17, -4_i32..8, -4_i32..8, -1_i32..=1), 24),
        ) {
            let g = Ground::new(shapes.iter().map(|(pts, (ox, oy), z, ramp)| {
                let at = |x: i32, y: i32| p((ox + x) * step, (oy + y) * step);
                let poly = pts.iter().map(|&(x, y)| at(x, y)).collect();
                let slope = match *ramp {
                    Some((ax, ay, bx, by, end)) if (ax, ay) != (bx, by) => Slope::Ramp {
                        from: at(ax, ay), z_from: z * heights, to: at(bx, by), z_to: end * heights,
                    },
                    _ => Slope::Flat(z * heights),
                };
                GroundLevel::new(poly, slope)
            }).collect());
            for (ax, ay, bx, by, ez, z, off) in rays {
                let (eye, to) = (p(ax * step, ay * step), p(bx * step + off, by * step));
                let (ez, z) = (ez * heights, z * heights + off);
                let want = eye == to || g.shade(eye, ez, to).sees(z);
                prop_assert_eq!(g.sees(eye, ez, to, z), want, "{:?} {} {:?} {}", eye, ez, to, z);
            }
        }

        // o convexo é o que a reta corta num pedaço só: contra a varredura, em todas as retas de uma grade
        #[test]
        fn the_convex_is_cut_once(pts in prop::collection::vec((0_i32..=6, 0_i32..=6), 3..7)) {
            let poly: Vec<Point> = pts.iter().map(|&(x, y)| p(x, y)).collect();
            let l = GroundLevel::new(poly.clone(), Slope::Flat(0));
            if l.form == Form::Any {
                return Ok(());
            }
            for (ax, ay) in (0..=6).flat_map(|k| [(k, -1), (-1, k)]) {
                for (bx, by) in (0..=6).flat_map(|k| [(k, 7), (7, k)]) {
                    let s = Strip::new(p(ax, ay), p(bx, by), &poly);
                    let marks: Vec<bool> = (0..s.cuts.len())
                        .flat_map(|j| [Some(s.at[j]), s.between.get(j).copied()])
                        .flatten()
                        .collect();
                    let starts = marks.windows(2).filter(|w| !w[0] && w[1]).count() + usize::from(marks[0]);
                    prop_assert!(starts <= 1, "{:?}", poly);
                }
            }
        }

        // o mesmo com qualquer nível: rampa, pente, polígono e nível vazio
        #[test]
        fn one_ray_sees_like_the_sweep_on_any_ground(
            g in field(),
            rays in prop::collection::vec(((-100_i32..6100, -100_i32..6100), (-100_i32..6100, -100_i32..6100), -350_i32..450, -350_i32..450), 32),
        ) {
            let all: Vec<usize> = (0..g.levels.len()).collect();
            for ((ax, ay), (bx, by), ez, z) in rays {
                let (eye, to) = (p(ax, ay), p(bx, by));
                let want = eye == to || g.shade(eye, ez, to).sees(z);
                prop_assert_eq!(g.sees(eye, ez, to, z), want, "{:?} {} {:?} {}", eye, ez, to, z);
                prop_assert_eq!(g.top_at(to), g.level_at(&all, to, to, Param { n: 0, d: 1 }));
            }
        }

        // a visão pela grade dá o mesmo que pela varredura, altura por altura
        #[test]
        fn the_bounds_see_like_the_sweep(
            g in field(),
            rays in prop::collection::vec(((-100_i32..6100, -100_i32..6100), (-100_i32..6100, -100_i32..6100), -350_i32..450, prop::array::uniform7(-350_i32..450)), 16),
        ) {
            for ((ax, ay), (bx, by), ez, zs) in rays {
                let (eye, to) = (p(ax, ay), p(bx, by));
                let shade = g.shade(eye, ez, to);
                let sees = |z: i32| eye == to || shade.sees(z);
                // o que a grade decide é o que a varredura diz
                if eye != to {
                    let v = g.bounds.verdict(eye, ez, to, &zs);
                    for i in 0..7 {
                        if let Some(b) = v[i] {
                            prop_assert_eq!(b, sees(zs[i]), "altura {} de {:?}: {:?} {} {:?} {:?}", i, zs, eye, ez, to, shade);
                        }
                    }
                }
                // e `sees_any`, com cada subconjunto das alturas aceito pelos muros, dá o mesmo que a varredura
                for mask in [0_u32, 1, 0x7f, 0x40, 0x2a, 0x15, 0x08] {
                    let accept = |z: i32| zs.iter().enumerate().any(|(i, &w)| w == z && mask >> i & 1 == 1);
                    let want = zs.iter().any(|&z| sees(z) && accept(z));
                    prop_assert_eq!(g.sees_any(eye, ez, to, &zs, accept), want, "máscara {:#x}", mask);
                }
            }
        }
    }
}
