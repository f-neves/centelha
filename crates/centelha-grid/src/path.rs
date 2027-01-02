//! CB8: a conferência do caminho e o custo do terreno difícil.
//!
//! O caminho é uma linha de pontos inteiros (a tela procura, o motor confere). Cada trecho é a base da peça
//! arrastada: ela não pode invadir muro nem peça que barra (encostar pode, P2). O custo é o comprimento em
//! milésimos de centímetro, com o trecho dentro do terreno difícil contado em dobro (metade do passo, livro);
//! andar exatamente na divisa paga o de cima (P2: a borda pertence à região).
//!
//! Os cortes do trecho pelas divisas são frações exatas `n / d` do trecho; o comprimento de cada pedaço é
//! arredondado para cima e os pedaços são somados como inteiros (somar frações estouraria o `i128`).

use std::borrow::Cow;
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
    /// É uma porta que barra agora, de cuja linha a peça pode sair ([`Astride`]). Só `Map::walls_with_doors` o diz.
    pub(crate) door: bool,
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
                door: false,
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

/// Se a caixa do eixo do muro fica longe da do trecho de `a` a `b`, a mais que o raio e a espessura: nada que ande nele o invade. É só
/// para poupar a conta exata dos muros distantes, que são quase todos.
fn is_far(radius: i32, (a, b): (Point, Point), wall: &Wall) -> bool {
    let pad = i64::from(radius) + i64::from(wall.thickness);
    let apart = |p: i32, q: i32, c: i32, d: i32| {
        i64::from(p.min(q)) > i64::from(c.max(d)) + pad
            || i64::from(p.max(q)) < i64::from(c.min(d)) - pad
    };
    apart(a.x(), b.x(), wall.a.x(), wall.b.x()) || apart(a.y(), b.y(), wall.a.y(), wall.b.y())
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
            if is_far(radius, (a, b), wall) {
                continue;
            }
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

/// As portas sobre cuja linha a peça começou o movimento: a que se fechou com ela no vão, ou a secreta aberta em que ela
/// está e que barra como muro. Sobre a linha é invadir, a conta estrita de [`check_path`]: a encostada não está.
///
/// A porta não barra a peça até ela sair da linha, para qualquer dos lados; os outros muros barram sempre. O trecho que
/// começa sobre a linha passa, e só sai dela uma vez, porque é reto; a partir do primeiro ponto do caminho fora dela, a
/// porta barra como sempre. Quem começa fora de toda linha não tem isenção nenhuma, e nenhum movimento a põe sobre uma.
#[derive(Debug, Clone, Default)]
pub(crate) struct Astride {
    radius: i32,
    doors: Vec<Wall>,
}

impl Astride {
    /// As portas de `walls` sobre cuja linha está a peça de raio `radius` em `at`.
    pub(crate) fn new(radius: i32, at: Point, walls: &[Wall]) -> Self {
        let on = |w: &&Wall| w.door && on_line(radius, at, w);
        Self {
            radius,
            doors: walls.iter().filter(on).copied().collect(),
        }
    }

    /// Se a peça não começou sobre a linha de nenhuma.
    pub(crate) fn is_empty(&self) -> bool {
        self.doors.is_empty()
    }

    /// Dos `walls`, os que barram o trecho que sai do último ponto de `path`, o caminho da peça até ali.
    pub(crate) fn barring<'w>(&self, path: &[Point], walls: &'w [Wall]) -> Cow<'w, [Wall]> {
        let mut free = self.doors.clone();
        free.retain(|w| path.iter().all(|&q| on_line(self.radius, q, w)));
        if free.is_empty() {
            return Cow::Borrowed(walls);
        }
        Cow::Owned(
            walls
                .iter()
                .filter(|w| !free.contains(w))
                .copied()
                .collect(),
        )
    }
}

/// Se a peça de raio `radius` em `at` está sobre a linha do muro, e não só encostada nele.
pub(crate) fn on_line(radius: i32, at: Point, wall: &Wall) -> bool {
    // longe da caixa do muro não há o que contar, e a pergunta é feita a cada peça sobre cada porta do mapa
    let reach = i64::from(radius) + i64::from(wall.thickness);
    let far = |q: i32, a: i32, b: i32| {
        i64::from(q) < i64::from(a.min(b)) - reach || i64::from(q) > i64::from(a.max(b)) + reach
    };
    !far(at.x(), wall.a.x(), wall.b.x())
        && !far(at.y(), wall.a.y(), wall.b.y())
        && check_path(radius, &[at, at], std::slice::from_ref(wall), &[], &[]).is_err()
}

/// CB8 no ponto exato da ordem: se a peça de raio `radius`, andando em reta de `s` até o ponto a `w / full` do
/// caminho de `s` a `e` (que não precisa cair num inteiro), não invade nenhum muro. É [`piece_free`] do começo
/// do caminho até `w`. Andar mais só aumenta o pedaço, então o resultado nunca volta a ser `true` quando `w`
/// cresce.
pub(crate) fn prefix_free(
    radius: i32,
    s: Point,
    e: Point,
    w: u64,
    full: u64,
    walls: &[Wall],
) -> bool {
    piece_free(radius, (s, e), (0, w), full, walls)
}

/// Se a peça de raio `radius`, andando em reta do ponto a `w0 / full` ao ponto a `w1 / full` do caminho de `s` a
/// `e` (`w0 <= w1`, pontas que não precisam cair num inteiro), não invade nenhum muro. É a conta de `check_path`
/// (invade quem fica a menos de raio + espessura/2 do eixo; encostar pode), em frações: a menor distância entre o
/// pedaço andado e o eixo é zero, se eles se cruzam, ou a de uma das quatro pontas ao outro segmento. As contas
/// cabem no `i128`: coordenadas até 2^16, `full` até 2^27 (o trecho mais longo do mapa em milésimos), produtos
/// até cerca de 2^124.
pub(crate) fn piece_free(
    radius: i32,
    (s, e): (Point, Point),
    (w0, w1): (u64, u64),
    full: u64,
    walls: &[Wall],
) -> bool {
    let f = i128::from(full.max(1));
    let (w1, w0) = (i128::from(w1.min(full)), i128::from(w0.min(w1.min(full))));
    let v = |p: Point| (i128::from(p.x()), i128::from(p.y()));
    let (sp, ep) = (v(s), v(e));
    let dir = (ep.0 - sp.0, ep.1 - sp.1);
    // as pontas do pedaço vezes `f`, e cada ponto inteiro vezes `f`
    let p0 = (sp.0 * f + dir.0 * w0, sp.1 * f + dir.1 * w0);
    let p1 = (sp.0 * f + dir.0 * w1, sp.1 * f + dir.1 * w1);
    let scaled = |p: (i128, i128)| (p.0 * f, p.1 * f);
    let sub = |p: (i128, i128), q: (i128, i128)| (p.0 - q.0, p.1 - q.1);
    let dot = |p: (i128, i128), q: (i128, i128)| p.0 * q.0 + p.1 * q.1;
    let cross = |p: (i128, i128), q: (i128, i128)| p.0 * q.1 - p.1 * q.0;
    walls.iter().all(|wall| {
        if is_far(radius, (s, e), wall) {
            return true;
        }
        let twice = 2 * i128::from(radius) + i128::from(wall.thickness);
        let t2 = twice * twice;
        let (a, b) = (v(wall.a), v(wall.b));
        let ab = sub(b, a);
        let den_ab = dot(ab, ab);
        // (1) o pedaço e o eixo se cruzam (fechados), nas coordenadas vezes `f`
        let (af, bf) = (scaled(a), scaled(b));
        let side = |p: (i128, i128), q: (i128, i128), r: (i128, i128)| {
            cross(sub(q, p), sub(r, p)).signum()
        };
        let within = |p: (i128, i128), q: (i128, i128), r: (i128, i128)| {
            r.0 >= p.0.min(q.0) && r.0 <= p.0.max(q.0) && r.1 >= p.1.min(q.1) && r.1 <= p.1.max(q.1)
        };
        let (o1, o2) = (side(p0, p1, af), side(p0, p1, bf));
        let (o3, o4) = (side(af, bf, p0), side(af, bf, p1));
        let cross_ok = if o1 == 0 && o2 == 0 && o3 == 0 && o4 == 0 {
            within(p0, p1, af) || within(p0, p1, bf) || within(af, bf, p0) || within(af, bf, p1)
        } else {
            o1 * o2 <= 0 && o3 * o4 <= 0
        };
        if cross_ok {
            return t2 <= 0;
        }
        // (2) as pontas do pedaço ao eixo (vezes `f`): passa se 4·dist² >= twice²
        let point_to_axis = |pf: (i128, i128)| -> bool {
            let ap = sub(pf, af);
            let t = dot(ap, ab);
            if den_ab == 0 || t <= 0 {
                return 4 * dot(ap, ap) >= t2 * f * f;
            }
            if t >= den_ab * f {
                let bp = sub(pf, bf);
                return 4 * dot(bp, bp) >= t2 * f * f;
            }
            4 * (dot(ap, ap) * den_ab - t * t) >= t2 * den_ab * f * f
        };
        if !point_to_axis(p0) || !point_to_axis(p1) {
            return false;
        }
        // (3) as pontas do eixo ao pedaço: a projeção na reta da ordem a partir de `p0`, presa entre 0 e
        // `w1 - w0` (em `|dir|²`)
        let den_d = dot(dir, dir);
        let end_to_piece = |q: (i128, i128)| -> bool {
            let sq = sub(scaled(q), p0);
            let u = dot(sq, dir);
            if den_d == 0 || u <= 0 {
                return 4 * dot(sq, sq) >= t2 * f * f;
            }
            if u >= (w1 - w0) * den_d {
                let pq = sub(scaled(q), p1);
                return 4 * dot(pq, pq) >= t2 * f * f;
            }
            let c = cross(sq, dir);
            4 * c * c >= t2 * den_d * f * f
        };
        end_to_piece(a) && end_to_piece(b)
    })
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
    use super::{Astride, Param, Wall, check_path, on_line, prefix_free, sort_params};
    use crate::geometry::Point;
    use proptest::prelude::*;

    #[allow(clippy::panic)]
    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap_or_else(|_| panic!("ponto"))
    }

    proptest! {
        /// A recusa pela caixa não muda a resposta: sobre a linha é o que a conta exata diz, perto e longe do muro.
        #[test]
        fn far_from_the_box_is_off_the_line(
            (ax, ay) in (-60..60, -60..60),
            (bx, by) in (-60..60, -60..60),
            (x, y) in (-160..160, -160..160),
            radius in 1..60,
            thickness in 1..60,
        ) {
            prop_assume!((ax, ay) != (bx, by));
            let Ok(wall) = Wall::new(p(ax, ay), p(bx, by), thickness) else {
                return Err(TestCaseError::reject("muro"));
            };
            let at = p(x, y);
            let exact = check_path(radius, &[at, at], &[wall], &[], &[]).is_err();
            prop_assert_eq!(on_line(radius, at, &wall), exact);
        }
    }

    // o limite da linha, ao lado do muro e além da ponta, em x e em y: com espessura 5, o raio 25 dá 27,5 cm, e a 27 a
    // peça está meio centímetro sobre ela, a 28 não; com espessura 4, a 27 ela só encosta
    #[test]
    fn half_a_centimeter_is_on_the_line() {
        for (thickness, gap, on) in [
            (5, 27_i32, true),
            (5, 28, false),
            (4, 26, true),
            (4, 27, false),
        ] {
            for d in [gap, -gap] {
                let tip = 100 * d.signum() + d;
                for (x, y) in [(d, 0), (0, tip)] {
                    let upright = Wall::new(p(0, -100), p(0, 100), thickness);
                    let level = Wall::new(p(-100, 0), p(100, 0), thickness);
                    let (Ok(upright), Ok(level)) = (upright, level) else {
                        panic!("muro");
                    };
                    assert_eq!(on_line(25, p(x, y), &upright), on, "{thickness} ({x}, {y})");
                    assert_eq!(on_line(25, p(y, x), &level), on, "{thickness} ({y}, {x})");
                }
            }
        }
    }

    // a porta volta a barrar desde o primeiro ponto do caminho fora da linha, mesmo que um ponto seguinte esteja sobre ela
    // (o centro da vencedora, por onde passa o caminho da que foi posta de lado); o muro comum barra sempre
    #[test]
    fn the_door_bars_again_after_the_first_point_off_its_line() {
        let plain = Wall::new(p(0, -100), p(0, 100), 10).unwrap_or_else(|_| panic!("muro"));
        let walls = [
            Wall {
                door: true,
                ..plain
            },
            plain,
        ];
        let astride = Astride::new(25, p(5, 0), &walls);
        let bars = |xs: &[i32]| {
            let path: Vec<Point> = xs.iter().map(|&x| p(x, 0)).collect();
            astride.barring(&path, &walls).to_vec()
        };
        assert_eq!(bars(&[5]), [plain]);
        assert_eq!(bars(&[5, -29]), [plain]);
        assert_eq!(bars(&[5, 30]), walls);
        assert_eq!(bars(&[5, 30, 20]), walls);
        assert!(Astride::new(25, p(30, 0), &walls).is_empty());
    }

    // encostar no muro pode, também no ponto exato: ao longo da face, e com a ponta do pedaço a raio da quina
    #[test]
    fn touching_is_not_intruding() {
        let w = Wall::new(p(0, 0), p(0, 100), 0).unwrap_or_else(|_| panic!("muro"));
        let ws = [w];
        assert!(prefix_free(5, p(5, -50), p(5, 150), 1000, 1000, &ws));
        assert!(!prefix_free(6, p(5, -50), p(5, 150), 1000, 1000, &ws));
        // a ponta andada em (3, -4), a 5 da quina (0, 0): a 16/17 do caminho de (3, -20) a (3, -3)
        assert!(prefix_free(5, p(3, -20), p(3, -3), 16, 17, &ws));
        assert!(!prefix_free(5, p(3, -20), p(3, -3), 17, 17, &ws));
        // e a quina a 5 do meio do pedaço, que passa em y = -5
        assert!(prefix_free(5, p(-8, -5), p(8, -5), 1, 1, &ws));
        assert!(!prefix_free(5, p(-8, -4), p(8, -4), 1, 1, &ws));
        for (s, e) in [
            ((5, -50), (5, 150)),
            ((3, -20), (3, -4)),
            ((-8, -5), (8, -5)),
            ((-8, -4), (8, -4)),
        ] {
            let (s, e) = (p(s.0, s.1), p(e.0, e.1));
            assert_eq!(
                prefix_free(5, s, e, 9, 9, &ws),
                check_path(5, &[s, e], &ws, &[], &[]).is_ok()
            );
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(20_000))]

        // o pedaço exato da ordem: quando o ponto andado cai num inteiro, dá o mesmo que `check_path` da reta até
        // ele; e andar mais nunca volta a passar
        #[test]
        fn the_exact_prefix_matches_the_path_check(
            (sx, sy, vx, vy) in (-300_i32..=300, -300_i32..=300, -40_i32..=40, -40_i32..=40),
            (k, j, j2) in (1_i32..=12, 0_i32..=12, 0_i32..=12),
            radius in 0_i32..=60,
            walls in prop::collection::vec((-400_i32..=400, -400_i32..=400, -400_i32..=400, -400_i32..=400, 0_i32..=40), 1..4),
        ) {
            let ws: Vec<Wall> = walls.iter().filter_map(|&(ax, ay, bx, by, t)| Wall::new(p(ax, ay), p(bx, by), t).ok()).collect();
            let (j, j2) = (j.min(k), j2.min(k));
            let (s, e) = (p(sx, sy), p(sx + k * vx, sy + k * vy));
            let at = p(sx + j * vx, sy + j * vy);
            let (ku, ju, j2u) = (k.unsigned_abs().into(), j.unsigned_abs().into(), j2.unsigned_abs().into());
            let exact = prefix_free(radius, s, e, ju, ku, &ws);
            prop_assert_eq!(exact, check_path(radius, &[s, at], &ws, &[], &[]).is_ok());
            // monótono: o mesmo pedaço com outro denominador, e um pedaço maior
            prop_assert_eq!(exact, prefix_free(radius, s, e, ju * 7, ku * 7, &ws));
            if j2 >= j && prefix_free(radius, s, e, j2u, ku, &ws) {
                prop_assert!(exact);
            }
        }
    }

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
