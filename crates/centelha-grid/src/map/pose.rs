//! Onde um objeto está e como: movido, girado ou tombado.
//!
//! **A conta parte sempre do contorno do mapa** ([`Object::posed`]), com o centro, o giro e o rumo da queda de agora: vinte
//! giros seguidos dão o mesmo contorno que um só, e o arredondamento nunca se soma. Cada vértice é arredondado ao cm mais
//! perto, com a raiz exata, sem ponto flutuante. O servidor faz a conta uma vez e o evento guarda os pontos prontos
//! ([`Pose::outline`]): refazer o combate só os lê, e mudar a conta não mexe no que já foi jogado.
//!
//! **Tombar.** O objeto cai para o rumo dado por cima da beira da frente, e vira um retângulo: a beira continua onde
//! estava, com a largura que ele tem de lado a lado; o comprimento é a altura que ele tinha; e a altura nova é o quanto ele
//! media no rumo da queda.
//!
//! **Quando não dá.** O contorno que arredonda para algo que não é convexo (o objeto de 1 ou 2 cm, girado) ou que sai do
//! mapa não existe: a conta não devolve nada, e o gesto é recusado sem mexer no objeto.

use super::{MAX_OUTLINE, Object, ObjectKind};
use crate::geometry::{Dir, Point};
use crate::map::object::is_convex;

/// Onde o objeto está, fora de como o mapa o pôs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pose {
    /// Onde está o centro do objeto de pé. No tombado, é de onde ele caiu.
    pub center: Point,
    /// O giro: para onde aponta o que no mapa apontava para o x crescente.
    pub turn: Dir,
    /// O rumo em que tombou; `None` de pé.
    pub fallen: Option<Dir>,
    /// O contorno pronto.
    pub outline: Vec<Point>,
    /// A altura pronta, em cm.
    pub height: i32,
}

/// `n / √d`, arredondado ao inteiro mais perto; a metade se afasta do zero.
fn over_root(n: i64, d: i64) -> i64 {
    // o dobro do quociente, por baixo, é a raiz inteira de 4n²/d
    let n2 = u128::from(n.unsigned_abs()).pow(2) * 4;
    let twice = (n2 / u128::from(d.unsigned_abs().max(1))).isqrt();
    i64::try_from(twice.div_ceil(2)).unwrap_or(i64::MAX) * n.signum()
}

/// O vetor `(x, y)` girado: o x crescente vai para `(dx, dy)`.
fn turned((x, y): (i64, i64), (dx, dy): (i64, i64)) -> (i64, i64) {
    let d = dx * dx + dy * dy;
    (over_root(x * dx - y * dy, d), over_root(x * dy + y * dx, d))
}

fn wide(d: Dir) -> (i64, i64) {
    let (dx, dy) = d.components();
    (i64::from(dx), i64::from(dy))
}

impl Object {
    /// O objeto com o centro em `center`, girado para `turn` e, com `fallen`, tombado nesse rumo, num mapa de `size` cm.
    /// `None` se o contorno não couber no mapa ou deixar de ser convexo.
    pub fn posed(
        &self,
        (center, turn, fallen): (Point, Dir, Option<Dir>),
        (width, height): (i32, i32),
    ) -> Option<Pose> {
        let home = self.center()?;
        let from = |p: Point, c: Point| (i64::from(p.x() - c.x()), i64::from(p.y() - c.y()));
        let standing = self
            .outline
            .iter()
            .map(|&p| turned(from(p, home), wide(turn)));
        let (local, tall) = match fallen {
            None => (standing.collect::<Vec<_>>(), self.height),
            Some(to) => {
                // as medidas na direção da queda (o x) e de lado (o y)
                let (dx, dy) = wide(to);
                let along: Vec<_> = standing.map(|v| turned(v, (dx, -dy))).collect();
                let (back, front) = (
                    along.iter().map(|v| v.0).min()?,
                    along.iter().map(|v| v.0).max()?,
                );
                let (left, right) = (
                    along.iter().map(|v| v.1).min()?,
                    along.iter().map(|v| v.1).max()?,
                );
                let end = front + i64::from(self.height);
                let corners = [(front, left), (end, left), (end, right), (front, right)];
                let laid = corners.map(|v| turned(v, (dx, dy)));
                (laid.to_vec(), i32::try_from(front - back).ok()?)
            }
        };
        let place = |(x, y): (i64, i64)| {
            let x = i32::try_from(x + i64::from(center.x())).ok()?;
            let y = i32::try_from(y + i64::from(center.y())).ok()?;
            let inside = (0..=width).contains(&x) && (0..=height).contains(&y);
            Point::new(x, y).ok().filter(|_| inside)
        };
        let outline = local.into_iter().map(place).collect::<Option<Vec<_>>>()?;
        let pose = Pose {
            center,
            turn,
            fallen,
            outline,
            height: tall,
        };
        pose.is_valid().then_some(pose)
    }

    /// Se, de pé, ele deixa ver por baixo: a mesa e a cadeira barram o caminho, mas só cobrem alguém depois de tombadas.
    pub fn open_below(&self) -> bool {
        matches!(
            self.kind,
            ObjectKind::Chair | ObjectKind::Table | ObjectKind::OakTable
        )
    }

    /// Se, quebrado, ele deixa escombros (terreno difícil): todos, menos a cadeira.
    pub fn leaves_rubble(&self) -> bool {
        self.kind != ObjectKind::Chair
    }
}

impl Pose {
    /// Se o contorno e a altura servem a um objeto.
    pub(crate) fn is_valid(&self) -> bool {
        (3..=MAX_OUTLINE).contains(&self.outline.len())
            && is_convex(&self.outline)
            && self.height > 0
    }
}
