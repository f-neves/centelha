//! O símbolo da Centelha na ficha (tarefa 157): um desenho por nível, no lugar da fila de seis faíscas, e a passagem Espelho
//! entre dois níveis, em que o losango novo se abre do vizinho como uma porta de vidro.
//!
//! Tudo sai como texto de SVG, no quadro de 1024 por 1024 da faísca da marca, com seis lugares em torno de (512, 512). A cor é
//! da folha de estilo: aqui só há formas, o brilho de cada uma e a classe da fresta de luz (`luz`) e do contorno (`contorno`).

/// Quais losangos o nível tem, de 0 (o do alto) em sentido horário até 5, e quantos graus o conjunto gira.
struct Drawing {
    petals: &'static [u8],
    turn: f64,
}

/// O desenho de cada Centelha, de 1 a 6. Com um losango só, ele vai ao centro.
const DRAWINGS: [Drawing; 6] = [
    drawing(&[0], 0.0),
    drawing(&[0, 5], 30.0),
    drawing(&[0, 1, 5], 0.0),
    drawing(&[0, 1, 3, 5], 0.0),
    drawing(&[0, 1, 2, 4, 5], 0.0),
    drawing(&[0, 1, 2, 3, 4, 5], 0.0),
];

const fn drawing(petals: &'static [u8], turn: f64) -> Drawing {
    Drawing { petals, turn }
}

/// Quanto dura a passagem, em milissegundos.
pub const PASSAGE_MS: f64 = 3400.0;

const MIDDLE: f64 = 512.0;
/// Do centro do símbolo ao meio do losango, e do meio dele às pontas: a comprida e a curta.
const OUT: f64 = 250.0;
const LONG: f64 = 200.0;
const SHORT: f64 = 115.47;
/// Quanto da cor da luz (`--luz`, da folha de estilo) o losango mais aceso leva, em centésimos.
const GLOW: f64 = 75.0;

type Xy = (f64, f64);

/// O seno e o cosseno de `deg` graus. À mão, pela série: os da biblioteca trazem uns 8 KB de tabelas para o pacote.
fn sin_cos(deg: f64) -> Xy {
    (sin(deg), sin(deg + 90.0))
}

fn sin(deg: f64) -> f64 {
    // de -90 a 90, onde a série de sete termos erra menos de um bilionésimo
    let turn = deg - (deg / 360.0).round() * 360.0;
    let turn = if turn.abs() > 90.0 {
        180.0_f64.copysign(turn) - turn
    } else {
        turn
    };
    let x = turn.to_radians();
    let mut term = x;
    let mut sum = x;
    let mut n = 1.0;
    for _ in 0..6 {
        term *= -x * x / ((n + 1.0) * (n + 2.0));
        n += 2.0;
        sum += term;
    }
    sum
}

fn long((x, y): Xy) -> f64 {
    (x * x + y * y).sqrt()
}

/// Onde está um losango: a distância e a direção a partir do centro, e a inclinação dele, em graus.
#[derive(Clone, Copy)]
struct Pose {
    r: f64,
    th: f64,
    a: f64,
}

impl Pose {
    fn middle(self) -> Xy {
        let (s, c) = sin_cos(self.th);
        (MIDDLE + self.r * s, MIDDLE - self.r * c)
    }

    fn corners(self) -> [Xy; 4] {
        let (x, y) = self.middle();
        let (s, c) = sin_cos(self.a);
        [(0.0, -LONG), (SHORT, 0.0), (0.0, LONG), (-SHORT, 0.0)]
            .map(|(u, v)| (x + u * c - v * s, y + u * s + v * c))
    }

    fn far(self, other: Self) -> f64 {
        let ((a, b), (c, d)) = (self.middle(), other.middle());
        long((a - c, b - d))
    }

    /// O caminho de `self` a `to`, em `e` de 0 a 1, pelo lado mais curto. O do centro não tem direção: usa a do outro.
    fn mix(self, to: Self, e: f64) -> Self {
        let th = if self.r < 1.0 {
            to.th
        } else if to.r < 1.0 {
            self.th
        } else {
            self.th + near(self.th, to.th, 360.0) * e
        };
        let a = if self.r >= 1.0 && to.r >= 1.0 {
            th
        } else {
            self.a + near(self.a, to.a, 180.0) * e
        };
        Self {
            r: self.r + (to.r - self.r) * e,
            th,
            a,
        }
    }
}

/// De `a` a `b` numa volta de `turn` graus, pelo lado mais curto.
fn near(a: f64, b: f64, turn: f64) -> f64 {
    let d = (b - a) % turn;
    if d > turn / 2.0 {
        d - turn
    } else if d < -turn / 2.0 {
        d + turn
    } else {
        d
    }
}

/// Uma forma do quadro. `heat`: o brilho a mais do losango, de 0 a 1; na fresta de luz, o quanto ela aparece.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub corners: [Xy; 4],
    pub heat: f64,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gem,
    /// A fresta da porta que se abre.
    Light,
    /// O losango só em contorno, da Centelha 0.
    Outline,
}

fn gem(pose: Pose, heat: f64) -> Shape {
    Shape {
        corners: pose.corners(),
        heat,
        kind: Kind::Gem,
    }
}

fn poses(level: u8) -> Vec<Pose> {
    let Some(d) = usize::from(level)
        .checked_sub(1)
        .and_then(|i| DRAWINGS.get(i))
    else {
        return Vec::new();
    };
    let r = if d.petals.len() == 1 { 0.0 } else { OUT };
    let at = |p: &u8| {
        let th = f64::from(*p) * 60.0 + d.turn;
        Pose { r, th, a: th }
    };
    d.petals.iter().map(at).collect()
}

fn outline(shown: f64) -> impl Iterator<Item = Shape> {
    poses(6).into_iter().map(move |p| Shape {
        heat: shown,
        kind: Kind::Outline,
        ..gem(p, 0.0)
    })
}

/// O símbolo parado.
fn still(level: u8) -> Vec<Shape> {
    if level == 0 {
        return outline(1.0).collect();
    }
    poses(level).into_iter().map(|p| gem(p, 0.0)).collect()
}

/// Quem vira quem: os pares cuja soma dos caminhos é a menor. Devolve, para cada pose de `few`, a posição dela em `many`.
fn pairs(few: &[Pose], many: &[Pose]) -> Vec<usize> {
    struct Search<'a> {
        few: &'a [Pose],
        many: &'a [Pose],
        best: f64,
        pick: Vec<usize>,
    }
    fn go(s: &mut Search<'_>, way: &mut Vec<usize>, sum: f64) {
        if sum >= s.best {
            return;
        }
        let Some(p) = s.few.get(way.len()).copied() else {
            s.best = sum;
            s.pick.clone_from(way);
            return;
        };
        let mut tie = 0.0;
        for (j, q) in s.many.iter().enumerate() {
            if !way.contains(&j) {
                way.push(j);
                go(s, way, sum + p.far(*q) + tie);
                way.pop();
            }
            // no empate, o de número menor
            tie += 1e-3;
        }
    }
    let mut s = Search {
        few,
        many,
        best: f64::INFINITY,
        pick: Vec::new(),
    };
    go(&mut s, &mut Vec::new(), 0.0);
    s.pick
}

/// O trecho de `a` a `b` do tempo `t`, de 0 a 1.
fn part(t: f64, a: f64, b: f64) -> f64 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// Devagar nas pontas.
fn ease(t: f64) -> f64 {
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        let u = 2.0 - 2.0 * t;
        1.0 - u * u * u / 2.0
    }
}

/// A porta: `shape` vista em `k` da volta (0 e 1, de frente; 0,5, de perfil), em torno do eixo que passa por `at` na direção
/// perpendicular à da folha, `(c, s)`. Com ela vem a fresta de luz do eixo.
fn door(shape: Shape, at: Xy, (c, s): Xy, k: f64) -> [Shape; 2] {
    let (bow, face) = sin_cos(k * 180.0);
    let (wide, tall) = (face.abs().max(0.02), 1.0 + 0.1 * bow);
    let from = |u: f64, v: f64| (at.0 + u * c - v * s, at.1 + u * s + v * c);
    let turned = shape.corners.map(|(x, y)| {
        let (dx, dy) = (x - at.0, y - at.1);
        from((dx * c + dy * s) * wide, (dy * c - dx * s) * tall)
    });
    let z = bow * bow * bow;
    let half = 190.0 * z;
    [
        Shape {
            corners: turned,
            heat: bow,
            ..shape
        },
        Shape {
            corners: [
                from(-2.0, -half),
                from(2.0, -half),
                from(2.0, half),
                from(-2.0, half),
            ],
            heat: z,
            kind: Kind::Light,
        },
    ]
}

/// De nenhum losango aos de `level`: cada um se abre no próprio lugar, do perfil à frente, e o contorno some.
fn opening(level: u8, t: f64) -> Vec<Shape> {
    let mut out: Vec<Shape> = Vec::new();
    let shown = 1.0 - ease(part(t, 0.0, 0.5));
    if shown > 0.0 {
        out.extend(outline(shown));
    }
    let k = ease(part(t, 0.1, 0.86));
    if k > 0.0 {
        for p in poses(level) {
            let (s, c) = sin_cos(p.a);
            out.extend(door(gem(p, 0.0), p.middle(), (c, s), 0.5 + k / 2.0));
        }
    }
    out
}

/// O quadro `t`, de 0 a 1, da subida de `from` a `to`: os que ficam andam, e cada novo se abre do vizinho mais perto.
fn rising(from: u8, to: u8, t: f64) -> Vec<Shape> {
    let (a, b) = (poses(from), poses(to));
    let pick = pairs(&a, &b);
    let e = ease(part(t, 0.0, 0.3));
    // o vizinho mais perto de cada novo, entre os que ficam; no empate, o último
    let born: Vec<(usize, Pose)> = (0..b.len())
        .filter(|j| !pick.contains(j))
        .filter_map(|j| {
            let q = *b.get(j)?;
            let far = |i: usize| {
                let end = pick.get(i).and_then(|k| b.get(*k));
                end.map_or(f64::INFINITY, |p| p.far(q))
            };
            let near = (0..pick.len()).reduce(|m, i| if far(i) < far(m) + 1e-6 { i } else { m })?;
            Some((near, q))
        })
        .collect();
    let mut out = Vec::new();
    for (i, (start, end)) in a.iter().zip(&pick).enumerate() {
        let Some(end) = b.get(*end) else { continue };
        let p = start.mix(*end, e);
        let kids: Vec<Pose> = born.iter().filter(|k| k.0 == i).map(|k| k.1).collect();
        let warm = if kids.is_empty() {
            0.0
        } else {
            0.35 * sin(part(t, 0.2, 0.7) * 180.0)
        };
        out.push(gem(p, warm));
        // os irmãos saem um depois do outro, sem passar do fim
        let step = 0.055 / kids.len().saturating_sub(1).max(1) as f64;
        let mut late = 0.0;
        for q in kids {
            let k = ease(part(t, 0.26 + late, 0.86 + late));
            late += step;
            if k > 0.0 {
                let ((x, y), (u, v)) = (p.middle(), q.middle());
                let side = if k < 0.5 { p } else { q };
                let far = p.far(q);
                out.extend(door(
                    gem(side, 0.0),
                    ((x + u) / 2.0, (y + v) / 2.0),
                    ((u - x) / far, (v - y) / far),
                    k,
                ));
            }
        }
    }
    out
}

/// As formas do quadro `t`, de 0 a 1, da passagem de `from` a `to`. A descida é a subida ao contrário.
#[must_use]
pub fn shapes(from: u8, to: u8, t: f64) -> Vec<Shape> {
    let (from, to) = (from.min(6), to.min(6));
    if from == to || t >= 1.0 {
        return still(to);
    }
    if t <= 0.0 {
        return still(from);
    }
    let (low, high, t) = if from < to {
        (from, to, t)
    } else {
        (to, from, 1.0 - t)
    };
    if low == 0 {
        opening(high, t)
    } else {
        rising(low, high, t)
    }
}

/// `v` com uma casa decimal. À mão: a escrita de números com vírgula pesa no pacote.
fn tenth(out: &mut String, v: f64) {
    let n = (v * 10.0).round() as i32;
    if n < 0 {
        out.push('-');
    }
    let n = n.unsigned_abs();
    out.push_str(&(n / 10).to_string());
    if !n.is_multiple_of(10) {
        out.push('.');
        out.push_str(&(n % 10).to_string());
    }
}

/// O miolo do SVG no quadro `t` da passagem.
#[must_use]
pub fn frame(from: u8, to: u8, t: f64) -> String {
    paths(shapes(from, to, t))
}

fn paths(shapes: Vec<Shape>) -> String {
    let mut out = String::new();
    for s in shapes {
        out.push_str("<path d=\"");
        for (i, (x, y)) in s.corners.into_iter().enumerate() {
            out.push(if i == 0 { 'M' } else { 'L' });
            tenth(&mut out, x);
            out.push(' ');
            tenth(&mut out, y);
        }
        out.push_str("Z\"");
        out.push_str(match s.kind {
            Kind::Gem => "",
            Kind::Light => " class=\"luz\"",
            Kind::Outline => " class=\"contorno\"",
        });
        // em centésimos; o losango parado e o contorno inteiro ficam sem estilo
        let n = (s.heat * if s.kind == Kind::Gem { GLOW } else { 100.0 }).round() as i32;
        let (before, after, plain) = if s.kind == Kind::Gem {
            ("fill:color-mix(in srgb,var(--luz) ", "%,currentColor)", 0)
        } else {
            ("opacity:", "%", 100)
        };
        if n != plain {
            out.push_str(" style=\"");
            out.push_str(before);
            out.push_str(&n.to_string());
            out.push_str(after);
            out.push('"');
        }
        out.push_str("/>");
    }
    out
}

/// O símbolo parado do nível, inteiro. Não passa pelo [`frame`]: o card, que só tem este, não leva a passagem no pacote.
#[must_use]
pub fn svg(level: u8) -> String {
    format!(
        "<svg class=\"cent-desenho\" viewBox=\"62 62 900 900\" aria-hidden=\"true\" focusable=\"false\">{}</svg>",
        paths(still(level.min(6)))
    )
}
