//! Geometria em inteiros: pontos, direções, formas no chão, distâncias e o lado do ataque.
//!
//! Larguras de conta (plano do Grid, §4.2): coordenadas em ±32.767 cm, então uma diferença cabe em 17 bits e um
//! produto de duas diferenças em 34; `orient`, produto escalar e vetorial vão em `i64`. Quadrados de distância
//! de ponto a segmento são frações em `i128` (numerador até cerca de 2^67, denominador até 2^34), e comparar duas
//! frações multiplica em cruz (até cerca de 2^101), ainda dentro do `i128`. Nada aqui usa ponto flutuante.
//!
//! P2 (a borda pertence à forma): "até X" é menor ou igual; encostar não é invadir.

use std::cmp::Ordering;

use crate::GridError;

/// O maior valor absoluto de uma coordenada, em centímetros (mapas até 655 m de lado).
pub const COORD_MAX: i32 = 32_767;

/// O maior raio de uma forma no chão, em centímetros.
pub const RADIUS_MAX: i32 = 4_096;

/// O maior alcance aceito, em centímetros (a diagonal do maior mapa cabe com folga).
pub const REACH_MAX: i32 = 100_000;

/// Um ponto do chão, em centímetros. Só nasce dentro do mapa (`Point::new`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    x: i32,
    y: i32,
}

impl Point {
    /// O ponto `(x, y)`, se as duas coordenadas estiverem em ±`COORD_MAX`.
    pub fn new(x: i32, y: i32) -> Result<Self, GridError> {
        if (-COORD_MAX..=COORD_MAX).contains(&x) && (-COORD_MAX..=COORD_MAX).contains(&y) {
            Ok(Self { x, y })
        } else {
            Err(GridError::OutOfMap)
        }
    }

    /// A coordenada x, em centímetros.
    pub fn x(self) -> i32 {
        self.x
    }

    /// A coordenada y, em centímetros.
    pub fn y(self) -> i32 {
        self.y
    }
}

/// O vetor de `a` até `b`, em `i64` (cada componente cabe em 17 bits).
fn delta(a: Point, b: Point) -> (i64, i64) {
    (
        i64::from(b.x) - i64::from(a.x),
        i64::from(b.y) - i64::from(a.y),
    )
}

fn dot(u: (i64, i64), v: (i64, i64)) -> i64 {
    u.0 * v.0 + u.1 * v.1
}

fn cross(u: (i64, i64), v: (i64, i64)) -> i64 {
    u.0 * v.1 - u.1 * v.0
}

/// O produto vetorial de `a→b` com `a→c`: positivo se `c` está à esquerda de `a→b`, negativo à direita, zero
/// se os três são colineares.
pub fn orient(a: Point, b: Point, c: Point) -> i64 {
    cross(delta(a, b), delta(a, c))
}

/// `p` está no segmento `a-b`, pontas incluídas (P2).
pub fn on_segment(p: Point, a: Point, b: Point) -> bool {
    orient(a, b, p) == 0
        && a.x.min(b.x) <= p.x
        && p.x <= a.x.max(b.x)
        && a.y.min(b.y) <= p.y
        && p.y <= a.y.max(b.y)
}

/// Os segmentos `a-b` e `c-d` têm algum ponto em comum (encostar na ponta conta).
pub fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let o1 = orient(a, b, c).signum();
    let o2 = orient(a, b, d).signum();
    let o3 = orient(c, d, a).signum();
    let o4 = orient(c, d, b).signum();
    if o1 * o2 < 0 && o3 * o4 < 0 {
        return true;
    }
    (o1 == 0 && on_segment(c, a, b))
        || (o2 == 0 && on_segment(d, a, b))
        || (o3 == 0 && on_segment(a, c, d))
        || (o4 == 0 && on_segment(b, c, d))
}

/// `p` está dentro do polígono ou na borda dele (P2). O polígono é a lista dos vértices em ordem, sem repetir o
/// primeiro no fim; com menos de 3 vértices, só a borda conta.
pub fn point_in_polygon(p: Point, polygon: &[Point]) -> bool {
    let n = polygon.len();
    let mut inside = false;
    for i in 0..n {
        let a = polygon[i];
        let b = polygon[(i + 1) % n];
        if on_segment(p, a, b) {
            return true;
        }
        let o = orient(a, b, p);
        // a aresta sobe por cima de p com p à esquerda, ou desce com p à direita: o raio para +x a cruza
        let up = a.y <= p.y && b.y > p.y && o > 0;
        let down = b.y <= p.y && a.y > p.y && o < 0;
        if up || down {
            inside = !inside;
        }
    }
    inside
}

/// Uma fração não negativa `num / den` com `den > 0`, para quadrados de distância que não são inteiros.
#[derive(Debug, Clone, Copy)]
pub struct Frac {
    num: i128,
    den: i128,
}

impl Frac {
    fn whole(n: i128) -> Self {
        Self { num: n, den: 1 }
    }

    /// A mesma fração vezes um inteiro pequeno (para comparar com meias medidas sem arredondar).
    pub(crate) fn times(self, k: i128) -> Option<Self> {
        Some(Self {
            num: self.num.checked_mul(k)?,
            den: self.den,
        })
    }

    /// O numerador.
    pub fn num(self) -> i128 {
        self.num
    }

    /// O denominador (sempre positivo).
    pub fn den(self) -> i128 {
        self.den
    }

    /// Compara com o inteiro `n`, sem dividir.
    pub fn cmp_int(self, n: i128) -> Ordering {
        match n.checked_mul(self.den) {
            Some(scaled) => self.num.cmp(&scaled),
            // n·den passou do i128: como den > 0, o produto tem o sinal de n e é maior em módulo que num
            None if n > 0 => Ordering::Less,
            None => Ordering::Greater,
        }
    }

    /// A raiz quadrada arredondada para cima, em unidades inteiras (P6: a tela nunca promete o que a regra nega).
    pub fn ceil_sqrt(self) -> i128 {
        // floor(num / den) é não negativo; a raiz inteira dele, s, tem s² <= num/den < (s + 1)².
        let floor = self.num.div_euclid(self.den);
        let s = isqrt_i128(floor);
        if s * s * self.den == self.num {
            s
        } else {
            s + 1
        }
    }
}

impl PartialEq for Frac {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Frac {}

impl PartialOrd for Frac {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Frac {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.num * other.den).cmp(&(other.num * self.den))
    }
}

/// Raiz quadrada inteira (para baixo) de um `i128` não negativo; negativo dá zero.
fn isqrt_i128(n: i128) -> i128 {
    u128::try_from(n).map_or(0, |u| i128::try_from(u.isqrt()).unwrap_or(i128::MAX))
}

/// O quadrado da distância entre dois pontos.
pub fn dist2(a: Point, b: Point) -> i64 {
    let d = delta(a, b);
    dot(d, d)
}

/// O quadrado da distância de `p` ao segmento `a-b` (que pode ser um ponto só).
pub fn dist2_point_segment(p: Point, a: Point, b: Point) -> Frac {
    let ab = delta(a, b);
    let ap = delta(a, p);
    let den = dot(ab, ab);
    let t = dot(ap, ab);
    if den == 0 || t <= 0 {
        return Frac::whole(i128::from(dist2(p, a)));
    }
    if t >= den {
        return Frac::whole(i128::from(dist2(p, b)));
    }
    // |ap|² - t²/den, sobre den: os dois termos em i128 (cada produto até cerca de 2^67).
    let ap2 = i128::from(dot(ap, ap));
    let (t, den) = (i128::from(t), i128::from(den));
    Frac {
        num: ap2 * den - t * t,
        den,
    }
}

/// O quadrado da menor distância entre os segmentos `a-b` e `c-d` (zero se eles se tocam).
pub fn dist2_segment_segment(a: Point, b: Point, c: Point, d: Point) -> Frac {
    if segments_cross(a, b, c, d) {
        return Frac::whole(0);
    }
    [
        dist2_point_segment(a, c, d),
        dist2_point_segment(b, c, d),
        dist2_point_segment(c, a, b),
        dist2_point_segment(d, a, b),
    ]
    .into_iter()
    .min()
    .unwrap_or(Frac::whole(0))
}

/// O comprimento de um vetor em milésimos de centímetro, arredondado para cima:
/// `1000·|v| <= length_millis(v) < 1000·|v| + 1`.
pub fn length_millis(dx: i32, dy: i32) -> u64 {
    // em u128 nada estoura (dx² + dy² < 2^63, vezes 10⁶ < 2^83); o resultado cabe em u64 para qualquer i32
    let (dx, dy) = (u128::from(dx.unsigned_abs()), u128::from(dy.unsigned_abs()));
    let n = (dx * dx + dy * dy) * 1_000_000;
    let s = n.isqrt();
    let l = if s * s == n { s } else { s + 1 };
    u64::try_from(l).unwrap_or(u64::MAX)
}

/// O ponto a `walked / full` do caminho de `a` a `b`, arredondado para o lado de `a` (a posição da peça no Tick).
pub(crate) fn lerp(a: Point, b: Point, walked: u64, full: u64) -> Point {
    if full == 0 {
        return a;
    }
    let (w, f) = (i128::from(walked), i128::from(full));
    let step = |d: i32| i32::try_from(i128::from(d) * w / f).unwrap_or(0);
    Point::new(a.x() + step(b.x() - a.x()), a.y() + step(b.y() - a.y())).unwrap_or(a)
}

/// As distâncias de `a` a `b`, em módulo, por eixo, e `full` (que não pode ser zero), para os passos de [`lerp`].
fn axes(a: Point, b: Point, full: u64) -> ([u128; 2], u128) {
    let d = |p: i32, q: i32| u128::from((i64::from(q) - i64::from(p)).unsigned_abs());
    ([d(a.x(), b.x()), d(a.y(), b.y())], u128::from(full.max(1)))
}

/// O primeiro milésimo depois de `w` em que [`lerp`] dá outro ponto: num eixo de distância `d`, o ponto muda
/// quando `d·w/full` passa ao inteiro seguinte. `None` se nenhum eixo anda.
pub(crate) fn next_turn(a: Point, b: Point, w: u64, full: u64) -> Option<u64> {
    let (ds, f) = axes(a, b, full);
    let w = u128::from(w);
    let next = ds
        .iter()
        .filter(|&&d| d > 0)
        .map(|&d| ((d * w / f + 1) * f).div_ceil(d))
        .min()?;
    u64::try_from(next).ok()
}

/// O último milésimo antes de `w` em que [`lerp`] dá outro ponto: num eixo de distância `d` em que `d·w/full`
/// tem parte inteira `k >= 1`, o último milésimo com parte inteira menor é `ceil(k·full/d) − 1`. `None` se o
/// ponto em `w` já é `a`.
pub(crate) fn prev_turn(a: Point, b: Point, w: u64, full: u64) -> Option<u64> {
    let (ds, f) = axes(a, b, full);
    let w = u128::from(w);
    let prev = ds
        .iter()
        .filter(|&&d| d > 0 && d * w / f >= 1)
        .map(|&d| (d * w / f * f).div_ceil(d) - 1)
        .max()?;
    u64::try_from(prev).ok()
}

/// A forma de uma peça no chão: um círculo ou uma cápsula (segmento com raio, como o cavalo).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    a: Point,
    b: Point,
    r: i32,
}

impl Shape {
    /// Um círculo de centro `c` e raio `r` (de 0 a `RADIUS_MAX`).
    pub fn circle(c: Point, r: i32) -> Result<Self, GridError> {
        Self::capsule(c, c, r)
    }

    /// Uma cápsula: o segmento `a-b` engordado pelo raio `r` (de 0 a `RADIUS_MAX`).
    pub fn capsule(a: Point, b: Point, r: i32) -> Result<Self, GridError> {
        if (0..=RADIUS_MAX).contains(&r) {
            Ok(Self { a, b, r })
        } else {
            Err(GridError::BadRadius)
        }
    }

    /// O raio.
    pub fn radius(self) -> i32 {
        self.r
    }

    /// As pontas do eixo (iguais no círculo).
    pub fn axis(self) -> (Point, Point) {
        (self.a, self.b)
    }

    /// O quadrado da distância entre os eixos das duas formas.
    fn axis_dist2(self, other: Self) -> Frac {
        dist2_segment_segment(self.a, self.b, other.a, other.b)
    }

    /// P1 e P2: a distância de borda a borda é no máximo `reach` centímetros.
    pub fn within(self, other: Self, reach: i32) -> Result<bool, GridError> {
        if !(0..=REACH_MAX).contains(&reach) {
            return Err(GridError::BadReach);
        }
        let limit = i128::from(self.r) + i128::from(other.r) + i128::from(reach);
        Ok(self.axis_dist2(other).cmp_int(limit * limit) != Ordering::Greater)
    }

    /// As formas se tocam (encostar conta, P2).
    pub fn touches(self, other: Self) -> bool {
        let limit = i128::from(self.r) + i128::from(other.r);
        self.axis_dist2(other).cmp_int(limit * limit) != Ordering::Greater
    }

    /// As formas se invadem: a distância entre os eixos é menor que a soma dos raios (encostar não é bater, P2).
    /// Uma forma de raio zero é uma peça pontual; dentro de outra forma, ela invade.
    pub fn overlaps(self, other: Self) -> bool {
        let limit = i128::from(self.r) + i128::from(other.r);
        self.axis_dist2(other).cmp_int(limit * limit) == Ordering::Less
    }

    /// P1 e P6: a distância de borda a borda em centímetros, arredondada para cima; zero quando se tocam.
    pub fn edge_distance_ceil(self, other: Self) -> i32 {
        let axis = self.axis_dist2(other).ceil_sqrt();
        let edge = axis - i128::from(self.r) - i128::from(other.r);
        i32::try_from(edge.max(0)).unwrap_or(i32::MAX)
    }

    /// CB13: o alvo está "colado" (a até 1 m, de borda a borda).
    pub fn is_close(self, other: Self) -> bool {
        self.within(other, crate::rules::CLOSE_CM).unwrap_or(false)
    }
}

/// Uma direção no chão, como vetor inteiro reduzido pelo mdc (a mesma direção dá sempre o mesmo vetor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Dir {
    dx: i32,
    dy: i32,
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

impl Dir {
    /// A direção do vetor `(dx, dy)`, reduzido. Recusa o vetor nulo e componentes fora de ±2·`COORD_MAX`.
    pub fn new(dx: i32, dy: i32) -> Result<Self, GridError> {
        let lim = 2 * COORD_MAX;
        if !(-lim..=lim).contains(&dx) || !(-lim..=lim).contains(&dy) {
            return Err(GridError::OutOfMap);
        }
        let g = gcd(dx.unsigned_abs(), dy.unsigned_abs());
        let g = i32::try_from(g).map_err(|_| GridError::Overflow)?;
        if g == 0 {
            return Err(GridError::ZeroDirection);
        }
        Ok(Self {
            dx: dx / g,
            dy: dy / g,
        })
    }

    /// A direção de `from` até `to`.
    pub fn between(from: Point, to: Point) -> Result<Self, GridError> {
        Self::new(to.x - from.x, to.y - from.y)
    }

    /// Os componentes.
    pub fn components(self) -> (i32, i32) {
        (self.dx, self.dy)
    }
}

/// O lado do alvo de onde vem o ataque (CB1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// A frente: até 45° para cada lado da direção da peça.
    Front,
    /// Um dos flancos: de 45° a 135°.
    Flank,
    /// As costas: além de 135°.
    Rear,
}

/// CB1 (R66, pergunta 123): frente, flancos e costas com 90° cada, a partir da direção do alvo; decide a
/// posição do centro de quem ataca. CB2 (R63, pergunta 108): na linha, vale o lado melhor para quem defende
/// (frente antes de flanco, flanco antes de costas), o que o `>=` e o `>` abaixo já fazem. Atacante no mesmo
/// centro conta como frente.
pub fn attack_side(target: Point, facing: Dir, attacker: Point) -> Side {
    let f = (i64::from(facing.dx), i64::from(facing.dy));
    let v = delta(target, attacker);
    side_of(dot(f, v), cross(f, v).abs())
}

/// O lado, com o quanto o ataque vem da frente (`d`) e o quanto se desvia dela (`c`, sem sinal).
pub(crate) fn side_of<T>(d: T, c: T) -> Side
where
    T: Copy + PartialOrd + std::ops::Neg<Output = T>,
{
    if d >= c {
        Side::Front
    } else if -d > c {
        Side::Rear
    } else {
        Side::Flank
    }
}
