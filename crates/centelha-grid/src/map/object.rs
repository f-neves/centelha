//! Os objetos do mapa (versão 6): a mesa, o baú, a estante e o resto do que se golpeia, tomba e empurra.
//!
//! O objeto é um contorno convexo de 3 a 8 vértices em cm inteiros, com uma altura. O contorno em pontos, e não em
//! centro e ângulo, deixa a conta toda em inteiros: o barril é um octógono, e empurrar é somar o mesmo passo a todo
//! vértice. O pé fica no chão mais baixo entre o centro e os vértices, para não sobrar fresta por baixo, e o topo sai do
//! chão em que ele se apoia ([`stand`]), o mais alto entre os cantos e o centro.
//!
//! O que é do Mestre (o peso, a Absorção e a Vida) está aqui e nunca vai ao jogador. O mapa dos jogadores não traz objeto
//! nenhum: o que o grupo vê chega pela vista.

use super::pose::over_root;
use super::{DOOR_NUMBER_MAX, Fields, Json, MapError, Toughness, point};
use crate::geometry::{Point, orient};
use crate::ground::Ground;
use crate::path::Wall;

/// O máximo de objetos de um mapa.
pub const MAX_OBJECTS: usize = 200;

/// O máximo de vértices do contorno de um objeto.
pub const MAX_OUTLINE: usize = 8;

/// O maior lado da caixa em volta do contorno de um objeto, em cm: com ele, os objetos pesam pouco na grade da visão onde
/// quer que os empurrem.
pub const OBJECT_SPAN_MAX: i32 = 1_000;

/// A maior altura de um objeto, em cm.
pub const OBJECT_HEIGHT_MAX: i32 = 1_000;

/// O maior lado da caixa em volta do objeto girado ou tombado, e a maior altura dele, em cm. O objeto de 10 m nos três lados
/// tem 14,1 m de diagonal e, tombado, 17,3 m; o resto é a folga do arredondamento dos vértices.
pub const POSE_SPAN_MAX: i32 = 1_740;

/// O maior peso de um objeto, em kg.
pub const OBJECT_WEIGHT_MAX: u32 = 1_000_000;

/// O que o objeto é. O peso e a Vida de cada um estão em [`crate::rules::OBJECTS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectKind {
    /// Cadeira.
    Chair,
    /// Mesa comum.
    Table,
    /// Mesa de carvalho.
    OakTable,
    /// Caixote ou baú.
    Crate,
    /// Baú com ferragens.
    BoundChest,
    /// Barril cheio.
    Barrel,
    /// Estante cheia.
    Shelf,
    /// Estátua de pedra: golpe não a quebra, só o Romper.
    Statue,
}

impl ObjectKind {
    /// Todos, na ordem da palavra.
    pub const ALL: [Self; 8] = [
        Self::Chair,
        Self::Table,
        Self::OakTable,
        Self::Crate,
        Self::BoundChest,
        Self::Barrel,
        Self::Shelf,
        Self::Statue,
    ];

    /// As palavras do formato, na ordem de [`ObjectKind::ALL`].
    pub(crate) const WORDS: [&'static str; 8] = [
        "cadeira",
        "mesa",
        "mesa-de-carvalho",
        "caixote",
        "bau-com-ferragens",
        "barril",
        "estante",
        "estatua",
    ];

    /// O tipo que o jogador vê: a madeira e as ferragens, que dizem o peso e a resistência, são do Mestre.
    pub fn seen_as(self) -> Self {
        match self {
            Self::OakTable => Self::Table,
            Self::BoundChest => Self::Crate,
            other => other,
        }
    }

    /// O byte no hash e no instantâneo.
    pub(crate) fn byte(self) -> u8 {
        let at = Self::ALL.iter().position(|k| *k == self);
        at.and_then(|i| u8::try_from(i).ok()).unwrap_or(u8::MAX)
    }

    pub(crate) fn from_byte(b: u8) -> Option<Self> {
        Self::ALL.get(usize::from(b)).copied()
    }

    /// A palavra do formato.
    pub(crate) fn word(self) -> &'static str {
        let at = Self::ALL.iter().position(|k| *k == self);
        at.and_then(|i| Self::WORDS.get(i))
            .copied()
            .unwrap_or_default()
    }
}

/// Um objeto do mapa, como o arquivo o põe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    /// O que é.
    pub kind: ObjectKind,
    /// O contorno convexo, em ordem, sem repetir o primeiro no fim.
    pub outline: Vec<Point>,
    /// A altura, em cm, a partir do chão do centro.
    pub height: i32,
    /// O peso próprio, em kg, no lugar do que é do tipo.
    pub own_weight: Option<u32>,
    /// A Absorção e a Vida próprias, no lugar das do tipo.
    pub own: Option<Toughness>,
}

/// Se o contorno é convexo: todo vértice fica do mesmo lado de todo lado, e nenhum em cima da reta de um lado que não é o
/// dele. Pega também o contorno que dá mais de uma volta.
pub(super) fn is_convex(outline: &[Point]) -> bool {
    let n = outline.len();
    let mut turn = 0;
    (0..n).all(|i| {
        let next = (i + 1) % n;
        (0..n).filter(|&k| k != i && k != next).all(|k| {
            let side = orient(outline[i], outline[next], outline[k]).signum();
            if turn == 0 {
                turn = side;
            }
            side != 0 && side == turn
        })
    })
}

impl Object {
    /// Lê um objeto da lista `objetos`.
    pub(crate) fn read(v: &Json, width: i32, height: i32) -> Result<Self, MapError> {
        let keys = ["tipo", "pontos", "altura", "peso", "absorcao", "vida"];
        let g = Fields::of(v, "objeto", &keys)?;
        let has = |k: &str| g.0.iter().any(|(key, _)| key == k);
        let kind = g.word("tipo", &ObjectKind::WORDS)?;
        let kind = ObjectKind::ALL.get(kind).copied();
        let outline = g
            .list("pontos", MAX_OUTLINE)?
            .iter()
            .map(|p| point(p, width, height))
            .collect::<Result<Vec<_>, _>>()?;
        if outline.len() < 3 || !is_convex(&outline) {
            return Err(MapError::ObjectOutline);
        }
        if span(&outline) > OBJECT_SPAN_MAX {
            return Err(MapError::OutOfRange);
        }
        let number = |key, lo, max: u32| {
            let n = g.int(key, lo, i32::try_from(max).unwrap_or(i32::MAX))?;
            u32::try_from(n).map_err(|_| MapError::OutOfRange)
        };
        let own = if has("absorcao") || has("vida") {
            Some(Toughness {
                absorption: number("absorcao", 0, DOOR_NUMBER_MAX)?,
                life: number("vida", 1, DOOR_NUMBER_MAX)?,
            })
        } else {
            None
        };
        let own_weight = if has("peso") {
            Some(number("peso", 1, OBJECT_WEIGHT_MAX)?)
        } else {
            None
        };
        Ok(Self {
            kind: kind.ok_or(MapError::BadValue("tipo"))?,
            outline,
            height: g.int("altura", 1, OBJECT_HEIGHT_MAX)?,
            own_weight,
            own,
        })
    }

    /// O peso, em kg; `None` no que é pesado demais para se mover à mão (a estátua sem peso próprio).
    pub fn weight(&self) -> Option<u32> {
        self.own_weight
            .or_else(|| crate::rules::object_numbers(self.kind).0)
    }

    /// A Absorção e a Vida inteira; `None` no que golpe não quebra.
    pub fn toughness(&self) -> Option<Toughness> {
        self.own
            .or_else(|| crate::rules::object_numbers(self.kind).1)
    }

    /// Se um golpe pode quebrá-lo. A estátua, nunca, mesmo com números próprios no mapa: só o Romper.
    pub fn breaks_by_blow(&self) -> bool {
        self.kind != ObjectKind::Statue && self.toughness().is_some()
    }

    /// O centro do contorno: a média dos vértices, arredondada para baixo.
    pub fn center(&self) -> Option<Point> {
        center(&self.outline)
    }

    /// Os lados onde o mapa o pôs, como muros de espessura 0 com o pé e o topo sobre o chão `ground`.
    pub fn sides(&self, ground: &Ground) -> Vec<Wall> {
        sides(&self.outline, self.height, ground)
    }

    /// Se o objeto que não veio do arquivo respeita os limites dele, fora o mapa em que cabe.
    pub(crate) fn is_valid(&self) -> bool {
        let own = |t: Toughness| t.is_valid();
        is_shape(&self.outline, self.height, OBJECT_SPAN_MAX)
            && self.height <= OBJECT_HEIGHT_MAX
            && self
                .own_weight
                .is_none_or(|kg| (1..=OBJECT_WEIGHT_MAX).contains(&kg))
            && self.own.is_none_or(own)
    }
}

/// Se o contorno e a altura servem a um objeto que mede até `max` cm. É a mesma conta para o objeto do mapa, com
/// [`OBJECT_SPAN_MAX`], e para o girado ou tombado e o que a vista conta dele, com [`POSE_SPAN_MAX`].
pub(crate) fn is_shape(outline: &[Point], height: i32, max: i32) -> bool {
    (3..=MAX_OUTLINE).contains(&outline.len())
        && is_convex(outline)
        && span(outline) <= max
        && (1..=max).contains(&height)
}

/// O maior lado da caixa em volta dos pontos.
fn span(outline: &[Point]) -> i32 {
    let of = |axis: fn(Point) -> i32| {
        let all = || outline.iter().map(|p| axis(*p));
        all().max().unwrap_or(0) - all().min().unwrap_or(0)
    };
    of(Point::x).max(of(Point::y))
}

/// O centro: a média dos vértices, arredondada para baixo. Fica dentro do contorno, ou a menos de 1 cm dele.
pub(crate) fn center(outline: &[Point]) -> Option<Point> {
    let n = i64::try_from(outline.len()).ok()?;
    let mean = |of: fn(Point) -> i32| {
        let sum: i64 = outline.iter().map(|p| i64::from(of(*p))).sum();
        i32::try_from(sum.checked_div_euclid(n)?).ok()
    };
    Point::new(mean(Point::x)?, mean(Point::y)?).ok()
}

/// Quanto o canto se recua para dentro do contorno, ao longo de cada um dos dois lados dele, para se ler o chão embaixo dele, em cm.
const REST_INSET: i64 = 3;

/// O pé e o apoio do objeto, com `floor` dizendo a altura do chão em cada ponto. O pé é o chão mais baixo entre os cantos e o centro.
/// O apoio é o mais alto deles: por cima de um buraco, o objeto fica na beira; todo dentro, no fundo. Ali o canto conta um pouco para
/// dentro ([`REST_INSET`]): encostar num degrau não é se apoiar nele.
///
/// No chão que só tem o que o grupo viu, contam os pontos vistos; sem nenhum, o chão visto mais perto. Nada mais entra na conta: o que
/// o grupo não viu não a muda. `None` sem contorno.
pub(crate) fn stand(
    outline: &[Point],
    ground: &Ground,
    floor: impl Fn(Point) -> i32,
) -> Option<(i32, i32)> {
    let toward = |a: Point, b: Point| {
        let (x, y) = (i64::from(b.x() - a.x()), i64::from(b.y() - a.y()));
        let d = x * x + y * y;
        // o lado curto se recua no máximo até o meio, para o ponto não sair do contorno
        if d < 4 * REST_INSET * REST_INSET {
            return (x / 2, y / 2);
        }
        (over_root(x * REST_INSET, d), over_root(y * REST_INSET, d))
    };
    let around = outline.iter().cycle();
    let before = around.clone().skip(outline.len().saturating_sub(1));
    let corners = outline.iter().zip(before.zip(around.skip(1)));
    let inner = corners.filter_map(|(&at, (&a, &b))| {
        let ((ax, ay), (bx, by)) = (toward(at, a), toward(at, b));
        let x = i32::try_from(i64::from(at.x()) + ax + bx).ok()?;
        let y = i32::try_from(i64::from(at.y()) + ay + by).ok()?;
        Point::new(x, y).ok()
    });
    let center = center(outline)?;
    let read = |p: Point| ground.knows(p).then(|| floor(p));
    let near = || Some(ground.nearest_seen(center).map_or(0, &floor));
    let rest = inner.chain([center]).filter_map(read).max().or_else(near)?;
    let foot = outline.iter().copied().chain([center]).filter_map(read);
    Some((foot.min().map_or(rest, |z| z.min(rest)), rest))
}

/// Os lados do contorno, como muros de espessura 0 com o pé e o topo sobre o chão `ground`.
pub(crate) fn sides(outline: &[Point], height: i32, ground: &Ground) -> Vec<Wall> {
    let Some((foot, rest)) = stand(outline, ground, |p| ground.floor_at(p)) else {
        return Vec::new();
    };
    let next = outline.iter().cycle().skip(1);
    outline
        .iter()
        .zip(next)
        .filter_map(|(a, b)| {
            let side = Wall::new(*a, *b, 0).ok()?;
            side.with_heights(foot, rest + height).ok()
        })
        .collect()
}

/// O ponto está dentro do contorno convexo, ou na borda dele.
pub(crate) fn covers(outline: &[Point], at: Point) -> bool {
    let cross = |(a, b): (&Point, &Point)| {
        let far = |p: Point, q: Point| (i64::from(q.x() - p.x()), i64::from(q.y() - p.y()));
        let ((ux, uy), (vx, vy)) = (far(*a, *b), far(*a, at));
        (ux * vy - uy * vx).signum()
    };
    let sides = || {
        outline
            .iter()
            .zip(outline.iter().cycle().skip(1))
            .map(cross)
    };
    sides().all(|s| s >= 0) || sides().all(|s| s <= 0)
}
