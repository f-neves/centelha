//! CB8: a conferência do caminho e o custo do terreno difícil.
//!
//! O caminho é uma linha de pontos inteiros (a tela procura, o motor confere). Cada trecho é a base da peça
//! arrastada: ela não pode invadir muro nem peça que barra (encostar pode, P2). O custo é o comprimento em
//! milésimos de centímetro, com o trecho dentro do terreno difícil contado em dobro (metade do passo, livro);
//! andar exatamente na divisa paga o de cima (P2: a borda pertence à região).
//!
//! Os cortes do trecho pelas divisas são frações exatas `n / d` do trecho; o comprimento de cada pedaço é
//! arredondado para cima e os pedaços são somados como inteiros (somar frações estouraria o `i128`).

use std::cmp::Ordering;

use crate::geometry::{Point, RADIUS_MAX, Shape, dist2_segment_segment, length_millis, on_segment};

/// Um muro: o segmento `a-b` com a metade da espessura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wall {
    pub(crate) a: Point,
    pub(crate) b: Point,
    pub(crate) thickness: i32,
    /// A base e o topo, em cm absolutos (CB3, fatia 5b); o muro de altura cheia vai de `i32::MIN` a `i32::MAX`.
    pub(crate) base: i32,
    pub(crate) top: i32,
}

impl Wall {
    /// O muro de `a` a `b` com a espessura total dada (de 0 a 2·`RADIUS_MAX`).
    pub fn new(a: Point, b: Point, thickness: i32) -> Result<Self, crate::GridError> {
        if (0..=2 * RADIUS_MAX).contains(&thickness) {
            Ok(Self {
                a,
                b,
                thickness,
                base: i32::MIN,
                top: i32::MAX,
            })
        } else {
            Err(crate::GridError::BadRadius)
        }
    }

    /// Uma ponta do eixo do muro.
    pub fn a(&self) -> Point {
        self.a
    }

    /// A outra ponta do eixo do muro.
    pub fn b(&self) -> Point {
        self.b
    }

    /// A espessura total, em cm (a metade fica de cada lado do eixo).
    pub fn thickness(&self) -> i32 {
        self.thickness
    }

    /// O mesmo muro com base e topo, em cm absolutos, `base < top` (CB3, fatia 5b). Só a visão olha a altura: o
    /// caminho continua barrado pelo muro inteiro, de qualquer altura.
    pub fn with_heights(self, base: i32, top: i32) -> Result<Self, crate::GridError> {
        if base < top {
            Ok(Self { base, top, ..self })
        } else {
            Err(crate::GridError::BadHeight)
        }
    }

    /// A base e o topo, em cm absolutos; `None` no muro de altura cheia.
    pub fn heights(&self) -> Option<(i32, i32)> {
        (self.base != i32::MIN || self.top != i32::MAX).then_some((self.base, self.top))
    }
}

/// O que barrou um trecho do caminho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    /// O muro de índice dado.
    Wall(u32),
    /// A peça de índice dado.
    Token(u32),
}

/// Por que o caminho não serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRefusal {
    /// O trecho de índice dado (do ponto `i` ao `i + 1`) bate no que está indicado.
    Blocked {
        /// O trecho.
        segment: u32,
        /// O que barrou.
        by: Blocker,
    },
    /// O custo passaria do limite do tipo.
    Overflow,
}

fn index(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// CB8: confere o caminho da peça de raio `radius` contra os muros e as peças que barram, e soma o custo com o
/// terreno difícil (polígonos) em dobro. Devolve o custo em milésimos de centímetro, ou a recusa com o primeiro
/// trecho que bate. Caminho de um ponto só custa zero.
pub fn check_path(
    radius: i32,
    points: &[Point],
    walls: &[Wall],
    blockers: &[Shape],
    difficult: &[Vec<Point>],
) -> Result<u64, PathRefusal> {
    let mut total: u64 = 0;
    for (i, pair) in points.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        let seg = index(i);
        for (w, wall) in walls.iter().enumerate() {
            // invade se a distância ao eixo do muro é menor que raio + espessura/2; em dobro, sem arredondar
            let twice = 2 * i128::from(radius) + i128::from(wall.thickness);
            let d2 = dist2_segment_segment(a, b, wall.a, wall.b);
            if d2
                .times(4)
                .is_none_or(|q| q.cmp_int(twice * twice) == Ordering::Less)
            {
                return Err(PathRefusal::Blocked {
                    segment: seg,
                    by: Blocker::Wall(index(w)),
                });
            }
        }
        for (k, other) in blockers.iter().enumerate() {
            let (c, d) = other.axis();
            let limit = i128::from(radius) + i128::from(other.radius());
            if dist2_segment_segment(a, b, c, d).cmp_int(limit * limit) == Ordering::Less {
                return Err(PathRefusal::Blocked {
                    segment: seg,
                    by: Blocker::Token(index(k)),
                });
            }
        }
        let cost = segment_cost(a, b, difficult).ok_or(PathRefusal::Overflow)?;
        total = total.checked_add(cost).ok_or(PathRefusal::Overflow)?;
    }
    Ok(total)
}

/// Uma posição ao longo de um trecho: a fração `n / d` dele, com `d > 0`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Param {
    pub(crate) n: i128,
    pub(crate) d: i128,
}

impl Param {
    pub(crate) fn cmp(self, other: Self) -> Ordering {
        (self.n * other.d).cmp(&(other.n * self.d))
    }
}

fn sub(p: Point, q: Point) -> (i128, i128) {
    (
        i128::from(p.x()) - i128::from(q.x()),
        i128::from(p.y()) - i128::from(q.y()),
    )
}

fn cross(u: (i128, i128), v: (i128, i128)) -> i128 {
    u.0 * v.1 - u.1 * v.0
}

fn dot(u: (i128, i128), v: (i128, i128)) -> i128 {
    u.0 * v.0 + u.1 * v.1
}

/// As posições ao longo de `a-b` em que ele encontra a borda do polígono.
pub(crate) fn cuts(a: Point, b: Point, polygon: &[Point], out: &mut Vec<Param>) {
    let r = sub(b, a);
    let rr = dot(r, r);
    let n = polygon.len();
    for i in 0..n {
        let (c, d) = (polygon[i], polygon[(i + 1) % n]);
        let s = sub(d, c);
        let ca = sub(c, a);
        let denom = cross(r, s);
        if denom != 0 {
            let (mut t, mut u, mut den) = (cross(ca, s), cross(ca, r), denom);
            if den < 0 {
                (t, u, den) = (-t, -u, -den);
            }
            if (0..=den).contains(&t) && (0..=den).contains(&u) {
                out.push(Param { n: t, d: den });
            }
        } else if cross(ca, r) == 0 && rr > 0 {
            // colineares: as pontas da aresta que caem no trecho
            for e in [c, d] {
                if on_segment(e, a, b) {
                    out.push(Param {
                        n: dot(sub(e, a), r),
                        d: rr,
                    });
                }
            }
        }
    }
}

/// O ponto `a + (b - a)·n/d` está no polígono, borda incluída (P2). As contas vão multiplicadas por `d`.
pub(crate) fn inside_at(a: Point, b: Point, t: Param, polygon: &[Point]) -> bool {
    let r = sub(b, a);
    let px = i128::from(a.x()) * t.d + r.0 * t.n;
    let py = i128::from(a.y()) * t.d + r.1 * t.n;
    let n = polygon.len();
    let mut inside = false;
    for i in 0..n {
        let (c, d) = (polygon[i], polygon[(i + 1) % n]);
        let s = sub(d, c);
        // orient(c, d, p)·t.d = cross(s, (a - c)·t.d + r·t.n)
        let o = cross(s, sub(a, c)) * t.d + cross(s, r) * t.n;
        let (cx, cy, dx, dy) = (
            i128::from(c.x()) * t.d,
            i128::from(c.y()) * t.d,
            i128::from(d.x()) * t.d,
            i128::from(d.y()) * t.d,
        );
        if o == 0 && cx.min(dx) <= px && px <= cx.max(dx) && cy.min(dy) <= py && py <= cy.max(dy) {
            return true;
        }
        let up = cy <= py && dy > py && o > 0;
        let down = dy <= py && cy > py && o < 0;
        if up || down {
            inside = !inside;
        }
    }
    inside
}

/// Os pedaços de um trecho, em ordem: o comprimento de cada um em milésimos de centímetro (para cima) e se ele
/// está no terreno difícil. Trecho de comprimento zero não tem pedaço.
pub(crate) fn segment_pieces(
    a: Point,
    b: Point,
    difficult: &[Vec<Point>],
) -> Option<Vec<(u64, bool)>> {
    let full = u128::from(length_millis(b.x() - a.x(), b.y() - a.y()));
    if full == 0 {
        return Some(Vec::new());
    }
    let mut params = vec![Param { n: 0, d: 1 }, Param { n: 1, d: 1 }];
    params.extend(difficult_cuts(a, b, difficult));
    sort_params(&mut params);
    params.dedup_by(|p, q| p.cmp(*q) == Ordering::Equal);
    let mut pieces = Vec::with_capacity(params.len());
    for pair in params.windows(2) {
        let (p, q) = (pair[0], pair[1]);
        // o meio do pedaço decide se ele está dentro (o status não muda entre dois cortes)
        let mid = Param {
            n: p.n * q.d + q.n * p.d,
            d: 2 * p.d * q.d,
        };
        let doubled = difficult.iter().any(|poly| inside_at(a, b, mid, poly));
        // comprimento do pedaço: full · (q - p), para cima
        let num = u128::try_from(q.n * p.d - p.n * q.d).ok()?;
        let den = u128::try_from(p.d * q.d).ok()?;
        pieces.push((u64::try_from((full * num).div_ceil(den)).ok()?, doubled));
    }
    Some(pieces)
}

/// Os cortes do trecho `a-b` com as bordas do terreno difícil, fora de ordem e com repetidos.
pub(crate) fn difficult_cuts(a: Point, b: Point, difficult: &[Vec<Point>]) -> Vec<Param> {
    let mut out = Vec::new();
    for polygon in difficult {
        cuts(a, b, polygon, &mut out);
    }
    out
}

/// Põe os cortes em ordem, por inserção: estável, com o mesmo resultado do `sort_by`, e sem levar para o pacote
/// o código da ordenação da biblioteca. É O(n²) no pior caso, com `n` = 2 + os cortes do trecho com as bordas do
/// terreno difícil (até 2 por aresta, quando a aresta está sobre o trecho; muros e peças não entram). Na cena de
/// teste (3 polígonos convexos, 13 arestas), `n` fica em no máximo 28, e na prática entre 2 e 6. O teste
/// `a_comb_of_mud_crossed_backwards_stays_fast` passa por 500 cortes em ordem inversa.
pub(crate) fn sort_params(v: &mut [Param]) {
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && v[j - 1].cmp(v[j]) == Ordering::Greater {
            v.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// O custo de um trecho: o comprimento, com o que fica dentro do terreno difícil em dobro.
fn segment_cost(a: Point, b: Point, difficult: &[Vec<Point>]) -> Option<u64> {
    let mut total: u64 = 0;
    for (len, doubled) in segment_pieces(a, b, difficult)? {
        total = total.checked_add(if doubled { len.checked_mul(2)? } else { len })?;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::{Param, sort_params};
    use proptest::prelude::*;

    proptest! {
        // a ordenação por inserção dá a mesma lista, item por item, que a ordenação estável da biblioteca, também
        // com frações iguais escritas de jeitos diferentes (1/2 e 2/4)
        #[test]
        fn insertion_sort_matches_the_stable_sort(
            raw in prop::collection::vec((-6_i128..=6, 1_i128..=4, 1_i128..=3), 0..40),
        ) {
            let v: Vec<Param> = raw.iter().map(|&(n, d, k)| Param { n: n * k, d: d * k }).collect();
            let mut mine = v.clone();
            sort_params(&mut mine);
            let mut std = v;
            std.sort_by(|p, q| p.cmp(*q));
            let pairs = |w: &[Param]| w.iter().map(|p| (p.n, p.d)).collect::<Vec<_>>();
            prop_assert_eq!(pairs(&mine), pairs(&std));
        }
    }
}
