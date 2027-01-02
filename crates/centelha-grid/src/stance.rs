//! O corpo de quem está na parede ou no teto, para a visão, o alcance e as áreas (ADR 0024, seções 4 e 5).
//!
//! De pé, a peça é o cilindro da base. No teto, o mesmo cilindro, para baixo. Na parede, ela sai do muro: de cima é uma faixa da largura da
//! base e do comprimento do corpo, e na altura vai do centro da base menos o raio ao centro mais o raio, sem passar do chão nem do teto.
//!
//! A faixa sai só do `pos` e da direção do muro. Não lê onde ele começa nem que número tem: a parede de um trecho só e a que tem uma porta
//! secreta no meio dão o mesmo corpo.

use crate::board::Face;
use crate::geometry::{Dir, Point, Shape, Side, attack_side, length_millis, side_of};
use crate::ground::Ground;
use crate::path::Wall;
use crate::sight::Viewer;

/// Como o corpo se põe em relação aos pés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Stance {
    /// No chão ou no ar: dos pés para cima.
    #[default]
    Upright,
    /// No teto: dos pés para baixo.
    Hung,
    /// Na parede: dos pés para fora dela.
    Flat {
        /// A direção do muro, da ponta `de` à `ate`.
        along: Dir,
        /// A face em que a peça está.
        face: Face,
        /// De que altura a que altura o corpo vai, em cm absolutos.
        span: (i32, i32),
    },
}

/// Um ponto em 1/1024 de cm.
pub(crate) type Fine = (i64, i64);

pub(crate) const FINE: i64 = 1024;

/// O produto vetorial de `o-a` por `o-b`.
pub(crate) fn turn(o: Fine, a: Fine, b: Fine) -> i128 {
    let d = |p: Fine| (i128::from(p.0 - o.0), i128::from(p.1 - o.1));
    let (p, q) = (d(a), d(b));
    p.0 * q.1 - p.1 * q.0
}

/// Se duas faixas se invadem: nenhum lado de uma delas as separa.
pub(crate) fn cross(a: &[Fine; 4], b: &[Fine; 4]) -> bool {
    let apart = |p: &[Fine; 4], q: &[Fine; 4]| {
        (0..4).any(|i| {
            let (u, v) = (p[i], p[(i + 1) % 4]);
            // de que lado do lado `u-v` está a própria faixa
            let own = turn(u, v, p[(i + 2) % 4]).signum();
            q.iter().all(|&c| turn(u, v, c) * own <= 0)
        })
    };
    !apart(a, b) && !apart(b, a)
}

fn fine(p: Point) -> Fine {
    (i64::from(p.x()) * FINE, i64::from(p.y()) * FINE)
}

/// O ponto está na faixa, com a borda.
fn inside(strip: &[Fine; 4], c: Fine) -> bool {
    let turns = || (0..4).map(|i| turn(strip[i], strip[(i + 1) % 4], c));
    turns().all(|t| t >= 0) || turns().all(|t| t <= 0)
}

/// O ponto `c` está a até `far` (em 1/1024 de cm) do segmento `a-b`, com a borda.
fn close(c: Fine, (a, b): (Fine, Fine), far: i128) -> bool {
    let d = |p: Fine, q: Fine| (i128::from(q.0 - p.0), i128::from(q.1 - p.1));
    let dot = |u: (i128, i128), v: (i128, i128)| u.0 * v.0 + u.1 * v.1;
    let (ab, ac, bc) = (d(a, b), d(a, c), d(b, c));
    // longe demais para valer a conta, e para ela não passar do `i128`
    let most = far + ab.0.abs() + ab.1.abs();
    if ac.0.abs() > most || ac.1.abs() > most {
        return false;
    }
    let (len2, t) = (dot(ab, ab), dot(ab, ac));
    if t <= 0 {
        dot(ac, ac) <= far * far
    } else if t >= len2 {
        dot(bc, bc) <= far * far
    } else {
        let h = turn(a, b, c);
        h * h <= far * far * len2
    }
}

/// A folga do arredondamento dos cantos, em 1/1024 de cm: a borda conta.
const EDGE: i128 = 4;

/// O corpo visto de cima.
#[derive(Debug, Clone, Copy)]
enum Plan {
    /// A base, com o raio.
    Round(Fine, i32),
    /// A faixa.
    Strip([Fine; 4]),
}

impl Plan {
    fn sides(strip: &[Fine; 4]) -> impl Iterator<Item = (Fine, Fine)> + '_ {
        (0..4).map(|i| (strip[i], strip[(i + 1) % 4]))
    }

    /// A folga entre os dois, de borda a borda, é de até `far`, em 1/1024 de cm.
    fn within(&self, other: &Self, far: i128) -> bool {
        let wide = |r: i32| i128::from(r) * i128::from(FINE);
        match (self, other) {
            (Self::Round(a, r), Self::Round(b, s)) => {
                close(*a, (*b, *b), far + wide(*r) + wide(*s))
            }
            (Self::Strip(s), Self::Round(c, r)) | (Self::Round(c, r), Self::Strip(s)) => {
                inside(s, *c) || Self::sides(s).any(|side| close(*c, side, far + wide(*r) + EDGE))
            }
            (Self::Strip(a), Self::Strip(b)) => {
                let near = |p: &[Fine; 4], q: &[Fine; 4]| {
                    p.iter()
                        .any(|&c| Self::sides(q).any(|side| close(c, side, far + EDGE)))
                };
                cross(a, b) || near(a, b) || near(b, a)
            }
        }
    }

    /// A folga até o eixo `w`, engordado pela meia espessura, é de até `far`, em 1/1024 de cm.
    fn within_wall(&self, w: &Wall, far: i128) -> bool {
        let axis = (fine(w.a()), fine(w.b()));
        let half = i128::from(w.thickness()) * i128::from(FINE) / 2;
        match self {
            Self::Round(c, r) => close(*c, axis, far + half + i128::from(*r) * i128::from(FINE)),
            Self::Strip(s) => {
                let most = far + half + EDGE;
                inside(s, axis.0)
                    || Self::sides(s).any(|side| {
                        let (a, b) = side;
                        let (o, p) = (turn(a, b, axis.0), turn(a, b, axis.1));
                        let (q, t) = (turn(axis.0, axis.1, a), turn(axis.0, axis.1, b));
                        let meets = o.signum() * p.signum() < 0 && q.signum() * t.signum() < 0;
                        meets || close(axis.0, side, most) || close(axis.1, side, most)
                    })
                    || s.iter().any(|&c| close(c, axis, most))
            }
        }
    }
}

/// O que sobra do alcance `reach` no plano, em 1/1024 de cm, com a folga `v` na altura. `None` se ela sozinha já passa dele.
fn left(reach: i32, v: i64) -> Option<i128> {
    let (r, v) = (i128::from(reach), i128::from(v.max(0)));
    let one = i128::from(FINE);
    let s = u128::try_from(r * r - v * v).ok()? * (one * one).unsigned_abs();
    i128::try_from(s.isqrt()).ok()
}

impl Viewer {
    /// Está na parede ou no teto.
    pub fn is_up(&self) -> bool {
        self.stance != Stance::Upright
    }

    /// Os pés, em cm absolutos: a altura do apoio, ou a dada subida ao chão embaixo do centro, se for mais baixa.
    pub(crate) fn feet(&self, ground: Option<&Ground>) -> i32 {
        match self.stance {
            Stance::Upright => {
                ground.map_or(self.foot, |g| self.foot.max(g.surface_ceil(self.pos)))
            }
            Stance::Hung | Stance::Flat { .. } => self.foot,
        }
    }

    /// De que altura a que altura o corpo vai.
    pub(crate) fn span(&self, ground: Option<&Ground>) -> (i32, i32) {
        let (feet, tall) = (self.feet(ground), self.height.max(1));
        match self.stance {
            Stance::Upright => (feet, feet.saturating_add(tall)),
            Stance::Hung => (feet.saturating_sub(tall), feet),
            Stance::Flat { span, .. } => span,
        }
    }

    /// A direção para fora da parede, com o comprimento dela em milésimos.
    fn out(along: Dir, face: Face) -> ((i64, i64), i64) {
        let (x, y) = along.components();
        let side = if face == Face::Right { 1 } else { -1 };
        let long = i64::try_from(length_millis(x, y)).unwrap_or(i64::MAX);
        ((i64::from(-y) * side, i64::from(x) * side), long.max(1))
    }

    /// O ponto do chão a `cm` do `pos`, para fora da parede.
    fn ahead(&self, along: Dir, face: Face, cm: i32) -> Point {
        let ((x, y), long) = Self::out(along, face);
        let step = |d: i64| {
            let n = 2000 * d * i64::from(cm);
            i32::try_from((n + long).div_euclid(2 * long)).unwrap_or(0)
        };
        Point::new(self.pos.x() + step(x), self.pos.y() + step(y)).unwrap_or(self.pos)
    }

    /// Os olhos: o lugar e a altura absoluta, na ponta do corpo oposta aos pés.
    pub(crate) fn eye(&self, ground: Option<&Ground>) -> (Point, i32) {
        match self.stance {
            Stance::Upright => (self.pos, self.feet(ground).saturating_add(self.height)),
            Stance::Hung => (self.pos, self.foot.saturating_sub(self.height)),
            Stance::Flat { along, face, .. } => {
                // pelo menos 2 cm para fora, que é o que o arredondamento pode comer
                let at = self.ahead(along, face, self.height.max(2) - self.radius);
                let floor = ground.map_or(i32::MIN, |g| g.surface_ceil(at));
                (at, self.foot.max(floor))
            }
        }
    }

    /// O lugar dos olhos, visto de cima.
    pub(crate) fn eye_at(&self) -> Point {
        self.eye(None).0
    }

    /// A silhueta de quem olha de `eye`: o meio e a meia largura.
    pub(crate) fn outline(&self, eye: Point) -> (Point, i32) {
        let Stance::Flat { along, face, .. } = self.stance else {
            return (self.pos, self.radius);
        };
        let middle = self.ahead(along, face, self.height / 2 - self.radius);
        let ((x, y), long) = Self::out(along, face);
        let (dx, dy) = (middle.x() - eye.x(), middle.y() - eye.y());
        let far = i128::from(length_millis(dx, dy));
        let (dx, dy) = (i64::from(dx), i64::from(dy));
        // as duas meias medidas da faixa, na perpendicular do olhar
        let across = i128::from((dx * y - dy * x).abs()) * i128::from(self.height);
        let over = i128::from((dx * x + dy * y).abs()) * i128::from(2 * self.radius);
        let half = (across + over) * 1_000_000 / (2 * far.max(1) * i128::from(long));
        (middle, i32::try_from(half).unwrap_or(self.radius))
    }

    /// O ponto da silhueta não cai na parede em que a peça se apoia: o que cai nela não conta.
    pub(crate) fn shows(&self, q: Point) -> bool {
        let Stance::Flat { along, face, .. } = self.stance else {
            return true;
        };
        let ((x, y), long) = Self::out(along, face);
        let (dx, dy) = (
            i64::from(q.x()) - i64::from(self.pos.x()),
            i64::from(q.y()) - i64::from(self.pos.y()),
        );
        (dx * x + dy * y) * 1000 > -i64::from(self.radius) * long
    }

    /// De que lado vem o ataque de `attacker` ([`attack_side`]), para o alvo que olha para `facing`. Na parede, `facing` é a direção no plano
    /// dela, ao longo do muro e para cima, e conta o desvio de quem ataca nesse plano, com a altura do corpo dele mais perto do centro da base
    /// do alvo. Sem desvio, é pela frente: na dúvida, ganha quem defende.
    pub fn attacked_from(&self, facing: Dir, attacker: &Self, ground: Option<&Ground>) -> Side {
        let Stance::Flat { along, .. } = self.stance else {
            return attack_side(self.pos, facing, attacker.pos);
        };
        let (ax, ay) = along.components();
        let (dx, dy) = (
            i64::from(attacker.pos.x() - self.pos.x()),
            i64::from(attacker.pos.y() - self.pos.y()),
        );
        let (low, high) = attacker.span(ground);
        let up = i128::from(self.foot.clamp(low, high.max(low))) - i128::from(self.foot);
        // os dois vezes o comprimento de `along`, em milésimos
        let side = i128::from(dx * i64::from(ax) + dy * i64::from(ay)) * 1000;
        let up = up * i128::from(length_millis(ax, ay));
        let (fx, fy) = facing.components();
        let (fx, fy) = (i128::from(fx), i128::from(fy));
        side_of(fx * side + fy * up, (fx * up - fy * side).abs())
    }

    /// O corpo visto de cima, numa forma só: a base ou, na parede, a maior cápsula que cabe na faixa.
    pub(crate) fn plan_shape(&self) -> Option<Shape> {
        let Stance::Flat { along, face, .. } = self.stance else {
            return Shape::circle(self.pos, self.radius).ok();
        };
        let (r, tall) = (self.radius, self.height.max(1));
        if tall >= 2 * r {
            let end = self.ahead(along, face, tall - 2 * r);
            return Shape::capsule(self.pos, end, r).ok();
        }
        // mais larga que comprida: deitada ao longo do muro
        let thick = tall / 2;
        let middle = self.ahead(along, face, thick - r);
        let (x, y) = along.components();
        let long = i64::try_from(length_millis(x, y)).ok()?.max(1);
        let side = |n: i32, d: i32| {
            let v = i64::from(r - thick) * i64::from(n) * 1000 / long;
            i32::try_from(v).ok().map(|v| d * v)
        };
        let at = |d: i32| Point::new(middle.x() + side(x, d)?, middle.y() + side(y, d)?).ok();
        Shape::capsule(at(-1)?, at(1)?, thick).ok()
    }

    /// O mais longe do `pos` a que o corpo chega, de cima, em cm.
    pub(crate) fn reach_out(&self) -> i32 {
        match self.stance {
            Stance::Flat { .. } => self.radius.saturating_add(self.height),
            _ => self.radius,
        }
    }

    /// Os cantos da faixa, de quem está na parede: junto dela, e depois do outro lado.
    fn strip(&self) -> Option<[Fine; 4]> {
        let Stance::Flat { along, face, .. } = self.stance else {
            return None;
        };
        let (x, y) = along.components();
        let (x, y) = (i128::from(x), i128::from(y));
        let ((ox, oy), _) = Self::out(along, face);
        let (ox, oy) = (i128::from(ox), i128::from(oy));
        // o comprimento da direção, vezes 2^20
        let long = ((x * x + y * y) << 40).unsigned_abs().isqrt().max(1);
        let long = i128::try_from(long).unwrap_or(1);
        let c = fine(self.pos);
        let r = i128::from(self.radius) * i128::from(FINE);
        let tall = i128::from(self.height.max(1)) * i128::from(FINE);
        let at = |u: i128, v: i128| {
            let one = |n: i128| i64::try_from((n << 20) / long).unwrap_or(0);
            (c.0 + one(u * x + v * ox), c.1 + one(u * y + v * oy))
        };
        Some([at(-r, -r), at(r, -r), at(r, tall - r), at(-r, tall - r)])
    }

    /// A caixa da faixa, em cm: o canto menor e o maior. `None` de quem não está na parede.
    pub(crate) fn strip_box(&self) -> Option<((i128, i128), (i128, i128))> {
        let strip = self.strip()?;
        let mut least = (i64::MAX, i64::MAX);
        let mut most = (i64::MIN, i64::MIN);
        for c in strip {
            least = (least.0.min(c.0), least.1.min(c.1));
            most = (most.0.max(c.0), most.1.max(c.1));
        }
        // os cantos exatos ficam a menos de 2/1024 de cm destes
        let low = |v: i64| i128::from((v + 2).div_euclid(FINE));
        let high = |v: i64| i128::from((v - 2).div_euclid(FINE) + 1);
        Some(((low(least.0), low(least.1)), (high(most.0), high(most.1))))
    }

    fn plan(&self) -> Plan {
        self.strip()
            .map_or(Plan::Round(fine(self.pos), self.radius), Plan::Strip)
    }

    /// A folga entre os dois corpos, a `v` cm um do outro na altura, é de até `reach` cm. Vale quando um deles está na parede.
    pub(crate) fn within(&self, other: &Self, v: i64, reach: i32) -> bool {
        left(reach, v).is_some_and(|far| self.plan().within(&other.plan(), far))
    }

    /// A folga entre o corpo e o retângulo em pé sobre o muro `w`, a `v` cm dele na altura, é de até `reach` cm.
    pub(crate) fn within_wall(&self, w: &Wall, v: i64, reach: i32) -> bool {
        left(reach, v).is_some_and(|far| self.plan().within_wall(w, far))
    }

    /// O raio do olho (`eye`, `ez`) ao ponto (`to`, `z`) passa pelo corpo de quem está na parede; encostar conta.
    pub(crate) fn crossed(&self, (eye, ez): (Point, i32), (to, z): (Point, i32)) -> bool {
        let (Some(strip), Stance::Flat { span, .. }) = (self.strip(), self.stance) else {
            return false;
        };
        // o pedaço `[lo, hi]` do raio que fica entre cada par de faces: cada ponta é uma fração de denominador positivo
        let (mut lo, mut hi) = ((0_i128, 1_i128), (1_i128, 1_i128));
        let less = |a: (i128, i128), b: (i128, i128)| a.0 * b.1 < b.0 * a.1;
        let mut slab = |from: i128, to: i128, min: i128, max: i128| {
            let (min, max) = (min.min(max), min.max(max));
            let d = to - from;
            if d == 0 {
                return (min..=max).contains(&from);
            }
            let (a, b) = if d > 0 {
                ((min - from, d), (max - from, d))
            } else {
                ((from - max, -d), (from - min, -d))
            };
            if less(lo, a) {
                lo = a;
            }
            if less(b, hi) {
                hi = b;
            }
            !less(hi, lo)
        };
        let (e, t) = (fine(eye), fine(to));
        slab(
            i128::from(ez),
            i128::from(z),
            i128::from(span.0),
            i128::from(span.1),
        ) && [(0, 1), (1, 2)].into_iter().all(|(i, j)| {
            // as duas faces paralelas ao lado `i-j`
            let (a, b, c) = (strip[i], strip[j], strip[(j + 1) % 4]);
            slab(turn(a, b, e), turn(a, b, t), 0, turn(a, b, c))
        })
    }

    /// O ponto do plano em coordenadas vezes `scale` está no corpo visto de cima, com a borda. Só de quem está na parede.
    pub(crate) fn covers_scaled(&self, (x, y): (i128, i128), scale: i128) -> bool {
        let Stance::Flat { along, face, .. } = self.stance else {
            return false;
        };
        let ((ox, oy), _) = Self::out(along, face);
        let (ox, oy) = (i128::from(ox), i128::from(oy));
        let n = ox * ox + oy * oy;
        let (dx, dy) = (
            x - i128::from(self.pos.x()) * scale,
            y - i128::from(self.pos.y()) * scale,
        );
        // `v ≤ cm·|o|`, sem raiz
        let most = |v: i128, cm: i128| {
            let c = cm * scale;
            v.signum() * v * v <= c.signum() * c * c * n
        };
        let (r, tall) = (i128::from(self.radius), i128::from(self.height.max(1)));
        let (out, side) = (dx * ox + dy * oy, dx * oy - dy * ox);
        most(out, tall - r) && most(-out, r) && most(side.abs(), r)
    }
}
