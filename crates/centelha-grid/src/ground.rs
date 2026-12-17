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
use crate::path::{Param, cuts, inside_at};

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
}

impl GroundLevel {
    /// O nível com o polígono (simples, conferido por quem chama, como o `Map`) e a altura.
    pub fn new(polygon: Vec<Point>, slope: Slope) -> Self {
        Self { polygon, slope }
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

    /// O nível que vale no ponto (o último que o contém, borda incluída), ou `None` no chão de fora.
    fn level_at(&self, a: Point, b: Point, t: Param) -> Option<usize> {
        (0..self.levels.len())
            .rev()
            .find(|&i| inside_at(a, b, t, &self.levels[i].polygon))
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
        self.z_of(self.level_at(p, p, t), p, p, t)
    }

    /// CB10: confere o caminho da peça de altura `height` contra as divisas do chão. Cada vez que um trecho passa
    /// de um nível a outro, a diferença de altura no ponto da divisa precisa caber no degrau (para cima) e na
    /// descida (para baixo). Devolve a primeira divisa que não cabe.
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
            let mut params = vec![Param { n: 0, d: 1 }, Param { n: 1, d: 1 }];
            for level in &self.levels {
                cuts(a, b, &level.polygon, &mut params);
            }
            crate::path::sort_params(&mut params);
            params.dedup_by(|p, q| p.cmp(*q) == core::cmp::Ordering::Equal);
            // o nível de cada pedaço, pelo meio dele, entre o nível da ponta de saída e o da ponta de chegada: a
            // ponta sobre a borda de um nível está nele (P2), então parar na beira já conta como subir
            let (first, last) = (params[0], params[params.len() - 1]);
            let mut levels: Vec<(Option<usize>, Param)> = vec![(self.level_at(a, b, first), first)];
            for w in params.windows(2) {
                let (p, q) = (w[0], w[1]);
                let mid = Param {
                    n: p.n * q.d + q.n * p.d,
                    d: 2 * p.d * q.d,
                };
                // o corte em que o pedaço começa é onde ele encontra o anterior
                levels.push((self.level_at(a, b, mid), p));
            }
            levels.push((self.level_at(a, b, last), last));
            for pair in levels.windows(2) {
                let ((before, _), (after, at)) = (pair[0], pair[1]);
                if before == after {
                    continue;
                }
                let rise =
                    i64::from(self.z_of(after, a, b, at)) - i64::from(self.z_of(before, a, b, at));
                if rise > i64::from(up) || -rise > i64::from(down) {
                    return Err(ClimbRefusal {
                        segment: u32::try_from(i).unwrap_or(u32::MAX),
                        rise: i32::try_from(rise).unwrap_or(if rise > 0 {
                            i32::MAX
                        } else {
                            i32::MIN
                        }),
                    });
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
