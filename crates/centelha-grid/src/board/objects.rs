//! Os objetos em jogo: o que mudou neles desde o mapa, e o que eles fazem com o caminho, a visão e o chão.
//!
//! O tabuleiro guarda só o objeto que difere do mapa ([`Kept`]): o combate sem objeto mexido tem os bytes e o hash de
//! antes, e o objeto que volta a ser o do mapa sai da lista. O número do objeto do mapa é o lugar dele na lista do arquivo;
//! o que o Mestre põe em jogo leva o número seguinte ao maior em uso. O número é do servidor e do Mestre: o jogador nunca o recebe,
//! porque diria quantos objetos há.
//!
//! O caminho e a visão não ganham conta nova: [`Objects::furnish`] devolve o mapa com os lados de cada objeto como muros,
//! depois dos muros do arquivo, para nenhum número de muro mudar, e com os escombros como terreno difícil.

use std::borrow::Cow;
use std::collections::BTreeSet;

use super::intent::viewer;
use super::{Board, BoardError, Piece, flag, len_max};
use crate::clock::ById;
use crate::codec::{Reader, Writer};
use crate::door::{Hurt, Wear, reaches_face};
use crate::geometry::{COORD_MAX, Dir, Point, dist2_point_segment};
use crate::ground::Ground;
use crate::hash::Canonical;
use crate::map::{
    MAX_OBJECTS, MAX_OUTLINE, Map, Object, ObjectKind, POSE_SPAN_MAX, Pose, Toughness, is_shape,
};
use crate::path::{Wall, check_path};
use crate::sight::{Sight, Viewer};

/// O que o tabuleiro guarda de um objeto que não está como o mapa o pôs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Kept {
    /// O objeto que o Mestre pôs em jogo; `None` no que é do mapa.
    pub added: Option<Object>,
    /// Onde está, se não é onde nasceu.
    pub pose: Option<Pose>,
    /// A Vida, se está ferido; 0 é quebrado.
    pub hurt: Option<Hurt>,
    /// O do mapa que o Mestre tirou. O número fica, para não servir a outro.
    pub gone: bool,
}

/// Um objeto como o grupo o conhece. Sem o número, que diria quantos há, e sem o peso, a Absorção, a Vida e o material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownObject {
    /// O que ele parece ([`ObjectKind::seen_as`]).
    pub kind: ObjectKind,
    /// O contorno, do menor vértice em diante e sempre na mesma volta: a ordem dos pontos não conta o giro nem o rumo da queda.
    pub outline: Vec<Point>,
    /// A altura, em cm.
    pub height: i32,
    /// Tombado.
    pub fallen: bool,
    /// O estrago à vista, nunca quanto.
    pub wear: Wear,
    /// O grupo não o vê agora: é como estava da última vez, e pode já não estar.
    pub remembered: bool,
}

impl KnownObject {
    /// O que se vê do objeto `s`.
    fn of(s: &Standing<'_>) -> Self {
        Self {
            kind: s.object.kind.seen_as(),
            outline: one_way(s.outline),
            height: s.height,
            fallen: s.fallen.is_some(),
            wear: match s.hurt {
                None => Wear::Whole,
                Some(h) if h.left == 0 => Wear::Broken,
                Some(_) => Wear::Damaged,
            },
            remembered: false,
        }
    }

    /// A ordem na vista: só do que o grupo sabe, para o lugar na lista não contar o número.
    pub(crate) fn order(&self) -> impl Ord + '_ {
        let wear = match self.wear {
            Wear::Whole => 0_u8,
            Wear::Damaged => 1,
            Wear::Broken => 2,
        };
        let signs = (self.kind.byte(), self.height, self.fallen, wear);
        (&self.outline, signs, self.remembered)
    }

    /// Se é um objeto possível, escrito do único jeito que a vista o escreve.
    pub(crate) fn is_valid(&self) -> bool {
        is_shape(&self.outline, self.height, POSE_SPAN_MAX)
            && self.kind == self.kind.seen_as()
            && turns_left(&self.outline)
            && self.outline.iter().min() == self.outline.first()
    }

    fn object(&self) -> Object {
        Object {
            kind: self.kind,
            outline: self.outline.clone(),
            height: self.height,
            own_weight: None,
            own: None,
        }
    }

    /// Os bytes no hash da vista: o tipo, os sinais (1 tombado, 2 danificado, 4 quebrado, 8 lembrado), a altura e os pontos.
    pub(super) fn write(&self, c: &mut Canonical) {
        let wear = match self.wear {
            Wear::Whole => 0,
            Wear::Damaged => 2,
            Wear::Broken => 4,
        };
        c.u8(self.kind.byte());
        c.u8(u8::from(self.fallen) + wear + 8 * u8::from(self.remembered));
        c.i32(self.height);
        c.u32(u32::try_from(self.outline.len()).unwrap_or(u32::MAX));
        for p in &self.outline {
            c.i32(p.x()).i32(p.y());
        }
    }
}

/// O contorno na única escrita que a vista lhe dá: do menor vértice em diante, na volta do x para o y.
fn one_way(outline: &[Point]) -> Vec<Point> {
    let mut outline = outline.to_vec();
    if !turns_left(&outline) {
        outline.reverse();
    }
    let first = outline.iter().enumerate().min_by_key(|&(_, p)| *p);
    let first = first.map_or(0, |(i, _)| i);
    outline.rotate_left(first);
    outline
}

/// A volta do contorno convexo é a do x para o y.
fn turns_left(outline: &[Point]) -> bool {
    let sides = outline.iter().zip(outline.iter().cycle().skip(1));
    let twice = sides
        .map(|(a, b)| i64::from(a.x()) * i64::from(b.y()) - i64::from(b.x()) * i64::from(a.y()));
    twice.sum::<i64>() > 0
}

/// Se dois contornos convexos ocupam o mesmo lugar: nenhum lado de um deles separa os dois. Só encostados, não.
pub(super) fn overlaps(a: &[Point], b: &[Point]) -> bool {
    let splits = |of: &[Point], other: &[Point]| {
        let mut sides = of.iter().zip(of.iter().cycle().skip(1));
        sides.any(|(p, q)| {
            let (dx, dy) = (i64::from(q.x() - p.x()), i64::from(q.y() - p.y()));
            let far = |r: &Point| dx * i64::from(r.y() - p.y()) - dy * i64::from(r.x() - p.x());
            other.iter().all(|r| far(r) <= 0)
        })
    };
    !splits(a, b) && !splits(b, a)
}

/// Por que o objeto recusou o gesto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectRefusal {
    /// Não há objeto com esse número.
    Unknown,
    /// O tabuleiro chegou ao teto de objetos.
    TooMany,
    /// O objeto sai do mapa, ou o contorno não serve.
    DoesNotFit,
    /// A Vida passa da que ele tem inteiro.
    BadNumbers,
    /// Já está assim.
    Unchanged,
    /// Quem golpeia não vê objeto nenhum com esse contorno. É uma recusa só, para a resposta não contar se o lembrado mudou longe
    /// da vista ou se segue lá.
    NotInSight,
    /// Já está quebrado.
    Broken,
    /// Golpe não quebra a estátua, só o Romper.
    OnlyByForce,
    /// Já está tombado.
    Fallen,
    /// A estátua não se tomba pela regra dos outros: quem diz é o Mestre.
    TooHeavy,
}

impl ObjectRefusal {
    /// O porquê, em português, para a tela.
    pub fn text(self) -> &'static str {
        match self {
            Self::Unknown => "não há objeto com esse número",
            Self::TooMany => "o mapa já tem objetos demais",
            Self::DoesNotFit => "o objeto não cabe ali",
            Self::BadNumbers => "a Vida passa da que o objeto tem inteiro",
            Self::Unchanged => "já está assim",
            Self::NotInSight => {
                "não há objeto assim à vista (para a peça de jogador, vale o que o grupo vê)"
            }
            Self::Broken => "o objeto já está quebrado",
            Self::OnlyByForce => "golpe não quebra a estátua, só o teste de Romper",
            Self::Fallen => "o objeto já está tombado",
            Self::TooHeavy => "a estátua não se tomba assim: quem decide é o Mestre",
        }
    }

    /// O código, para a resposta do servidor.
    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Unknown => "desconhecido",
            Self::TooMany => "demais",
            Self::DoesNotFit => "nao_cabe",
            Self::BadNumbers => "numeros",
            Self::Unchanged => "sem_mudanca",
            Self::NotInSight => "fora_da_vista",
            Self::Broken => "quebrado",
            Self::OnlyByForce => "so_no_romper",
            Self::Fallen => "ja_tombado",
            Self::TooHeavy => "pesado_demais",
        }
    }
}

/// Como o Mestre quer o objeto: o lugar, o giro, a queda e a Vida, sempre os quatro. Um gesto só move, gira, tomba, levanta,
/// quebra e conserta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arranged {
    /// O centro do objeto de pé ([`Pose::center`]).
    pub center: Point,
    /// O giro ([`Pose::turn`]).
    pub turn: Dir,
    /// O rumo em que tombou; `None` de pé.
    pub fallen: Option<Dir>,
    /// A Vida que resta: `None` é o objeto inteiro, e 0 o quebrado.
    pub left: Option<u32>,
}

/// Os objetos que diferem do mapa, pelo número.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Objects(ById<Kept>);

/// Um objeto como está agora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing<'a> {
    /// O número.
    pub id: u32,
    /// O objeto, do mapa ou do Mestre.
    pub object: &'a Object,
    /// O contorno de agora.
    pub outline: &'a [Point],
    /// A altura de agora.
    pub height: i32,
    /// O rumo em que tombou.
    pub fallen: Option<Dir>,
    /// A Vida, se está ferido.
    pub hurt: Option<Hurt>,
}

impl Standing<'_> {
    /// Quebrado: não barra nem cobre mais.
    pub fn is_broken(&self) -> bool {
        self.hurt.is_some_and(|h| h.left == 0)
    }

    /// Se tapa a visão e cobre quem está atrás.
    pub fn hides(&self) -> bool {
        !self.is_broken() && (self.fallen.is_some() || !self.object.open_below())
    }
}

/// Os olhos do grupo, para procurar objetos.
struct Eyes<'a> {
    ground: Ground,
    sight: &'a Sight,
    /// Onde está cada olho e a altura absoluta dele.
    from: Vec<(Point, i32)>,
}

impl<'a> Eyes<'a> {
    fn new(map: &Map, sight: &'a Sight, eyes: &[Viewer]) -> Self {
        let ground = map.ground();
        let height = |v: &Viewer| {
            let foot = v.foot.max(ground.surface_ceil(v.pos));
            foot.saturating_add(v.height)
        };
        let from = eyes.iter().map(|v| (v.pos, height(v))).collect();
        Self {
            ground,
            sight,
            from,
        }
    }

    /// Se algum olho vê um objeto com esse contorno.
    fn see(&self, outline: &[Point], height: i32, broken: bool) -> bool {
        let points = around(outline);
        let mut eyes = self.from.iter();
        eyes.any(|&eye| self.one_sees(eye, &points, (outline, height, broken), &[]))
    }

    /// Se um raio livre, que nenhum dos objetos `front` tapa, vai do olho a um dos pontos `points` em volta do contorno
    /// ([`around`]): no pé, a meia altura e 1 cm acima do topo; no centro, só acima do topo.
    fn one_sees(
        &self,
        (eye, z): (Point, i32),
        points: &[(Point, bool)],
        (outline, height, broken): (&[Point], i32, bool),
        front: &[(&[Point], Sight)],
    ) -> bool {
        let ground = &self.ground;
        let floor = crate::map::rest(outline, |p| ground.surface_ceil(p)).unwrap_or(0);
        let top = floor + if broken { 0 } else { height };
        // o que tapou o ponto anterior costuma tapar o seguinte: começa por ele
        let mut last = 0;
        points.iter().any(|&(at, inner)| {
            let foot = ground.surface_ceil(at);
            let low = [foot, foot.midpoint(top).max(foot), top.max(foot) + 1];
            // as alturas ainda livres: cada objeto da frente tira as que tapa
            let mut free = if inner {
                low[2..].to_vec()
            } else {
                low.to_vec()
            };
            free.retain(|&h| self.sight.clear_with_height(Some(ground), eye, z, at, h));
            for k in std::iter::once(last).chain(0..front.len()) {
                if free.is_empty() {
                    break;
                }
                let Some((_, f)) = front.get(k).filter(|(o, _)| !misses(o, eye, at)) else {
                    continue;
                };
                free.retain(|&h| f.clear_with_height(None, eye, z, at, h));
                if free.is_empty() {
                    last = k;
                }
            }
            !free.is_empty()
        })
    }
}

/// A peça `p` chega ao objeto `target` com `reach` cm, da borda da base ao lado dele.
pub(super) fn near(ground: &Ground, p: &Piece, target: &Standing<'_>, reach: i32) -> bool {
    let who = viewer(ground, p);
    let own_ground = i64::from(ground.surface_ceil(p.pos));
    let sides = crate::map::sides(target.outline, target.height, ground);
    crate::map::covers(target.outline, p.pos)
        || sides.iter().any(|w| {
            let (foot, top) = w.heights().unwrap_or((0, 0));
            let face = (w, i64::from(foot), i64::from(top));
            reaches_face(who, own_ground, reach, face)
        })
}

/// Um círculo: o centro e o raio, em cm.
pub(super) type Disc = (Point, i32);

/// O círculo em que cabe o contorno, com os pontos em que se procura o objeto ([`around`]).
pub(super) fn disc(outline: &[Point]) -> Disc {
    let center = crate::map::center(outline).unwrap_or_else(|| outline[0]);
    let far = |p: &Point| crate::geometry::dist2(center, *p).unsigned_abs().isqrt();
    let far = outline.iter().map(far).max().unwrap_or(0);
    (center, i32::try_from(far).unwrap_or(COORD_MAX) + 4)
}

/// Os dois círculos se tocam, ou o `a` toca algum raio que vai do ponto `eye` a algum ponto do `b`. Pode dizer que sim a mais, e nunca a
/// menos.
pub(super) fn between(eye: Point, a: Disc, b: Disc) -> bool {
    let reach = i128::from(a.1) + i128::from(b.1);
    let far = dist2_point_segment(a.0, eye, b.0);
    far.cmp_int(reach * reach).is_le()
}

/// De que objetos se pergunta se o grupo vê.
struct Asked {
    discs: Vec<Disc>,
    /// Os de que se quer a resposta, com o círculo de cada um.
    goals: Vec<Disc>,
    wanted: Vec<bool>,
}

impl Asked {
    /// Os que ficam entre algum dos olhos e um dos círculos `goals`.
    fn new(discs: Vec<Disc>, eyes: &[(Point, i32)], goals: &[Disc]) -> Self {
        let wanted = |d: &Disc| {
            let mut eyes = eyes.iter();
            eyes.any(|e| goals.iter().any(|&g| between(e.0, *d, g)))
        };
        let wanted: Vec<bool> = discs.iter().map(wanted).collect();
        let goals = discs.iter().zip(&wanted).filter(|(_, w)| **w);
        Self {
            goals: goals.map(|(d, _)| *d).collect(),
            wanted,
            discs,
        }
    }

    /// Os que podem tapar os de `goals` do olho em `eye`, e os que podem tapar esses, até o fim.
    fn from(&self, eye: Point, goals: &[Disc]) -> Vec<bool> {
        let mut asked = vec![false; self.discs.len()];
        let mut goals = goals.to_vec();
        while let Some(goal) = goals.pop() {
            for (k, d) in self.discs.iter().enumerate() {
                if !asked[k] && between(eye, *d, goal) {
                    asked[k] = true;
                    goals.push(*d);
                }
            }
        }
        asked
    }
}

/// O raio de `a` a `b` nem encosta no contorno: todos os vértices ficam do mesmo lado da reta dele, ou além de uma ponta. É a
/// conta barata antes da visão, e só poupa: quando diz que não encosta, a visão também não acharia nada.
fn misses(outline: &[Point], a: Point, b: Point) -> bool {
    let side = |p: &Point| {
        let (dx, dy) = (i64::from(b.x() - a.x()), i64::from(b.y() - a.y()));
        let (px, py) = (i64::from(p.x() - a.x()), i64::from(p.y() - a.y()));
        dx * py - dy * px
    };
    let beyond = |of: fn(Point) -> i32| {
        let (low, high) = (of(a).min(of(b)), of(a).max(of(b)));
        outline.iter().all(|p| of(*p) < low) || outline.iter().all(|p| of(*p) > high)
    };
    beyond(Point::x)
        || beyond(Point::y)
        || outline.iter().all(|p| side(p) > 0)
        || outline.iter().all(|p| side(p) < 0)
}

/// De quanto em quanto se procura o objeto ao longo de um lado, em cm.
const LOOK_STEP: i32 = 50;

/// Os pontos em que se procura o objeto ([`Eyes::one_sees`]): os vértices e, ao longo de cada lado, um a cada [`LOOK_STEP`] no
/// máximo, 2 cm para fora, para o lado dele mesmo não tapar; e o centro, que é o de dentro.
fn around(outline: &[Point]) -> Vec<(Point, bool)> {
    let Some(c) = crate::map::center(outline) else {
        return Vec::new();
    };
    let away = |v: i32, c: i32| v + 2 * (v - c).signum();
    let mut out = Vec::new();
    for (a, b) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        let (dx, dy) = (b.x() - a.x(), b.y() - a.y());
        // pelo menos o meio de cada lado
        let steps = (dx.abs().max(dy.abs()) / LOOK_STEP + 1).max(2);
        for i in 0..steps {
            let (x, y) = (a.x() + dx * i / steps, a.y() + dy * i / steps);
            out.extend(
                Point::new(away(x, c.x()), away(y, c.y()))
                    .ok()
                    .map(|p| (p, false)),
            );
        }
    }
    out.push((c, true));
    out
}

/// Na ordem da vista ([`KnownObject::order`]). Numa função só: cada ordenação a mais pesa uns quilobytes na página.
fn in_order(list: &mut [KnownObject]) {
    list.sort_by(|a, b| a.order().cmp(&b.order()));
}

/// O menor tamanho de um objeto no arquivo: o número e os sinais, um byte cada.
const KEPT_MIN: usize = 2;

pub(crate) fn direction(r: &mut Reader<'_>) -> Result<Dir, BoardError> {
    let (dx, dy) = (r.i32()?, r.i32()?);
    let d = Dir::new(dx, dy).map_err(|_| BoardError::Invalid)?;
    // só a direção reduzida: cada estado tem uma escrita
    if d.components() == (dx, dy) {
        Ok(d)
    } else {
        Err(BoardError::Invalid)
    }
}

fn spot(r: &mut Reader<'_>) -> Result<Point, BoardError> {
    let (x, y) = (r.i32()?, r.i32()?);
    Point::new(x, y).map_err(|_| BoardError::Invalid)
}

fn outline(r: &mut Reader<'_>) -> Result<Vec<Point>, BoardError> {
    let n = len_max(r, 2, MAX_OUTLINE)?;
    (0..n).map(|_| spot(r)).collect()
}

fn put_spot(p: Point, w: &mut Writer) {
    w.i(i64::from(p.x())).i(i64::from(p.y()));
}

pub(crate) fn put_direction(d: Dir, w: &mut Writer) {
    let (dx, dy) = d.components();
    w.i(i64::from(dx)).i(i64::from(dy));
}

fn put_outline(points: &[Point], w: &mut Writer) {
    w.len(points.len());
    for p in points {
        put_spot(*p, w);
    }
}

impl Kept {
    /// Se é o objeto do mapa sem nada mudado.
    fn is_plain(&self) -> bool {
        *self == Self::default()
    }

    /// O que se confere sem o mapa.
    fn is_valid(&self) -> bool {
        let alone = self.added.is_none() && self.pose.is_none() && self.hurt.is_none();
        !self.is_plain()
            && (!self.gone || alone)
            && self.added.as_ref().is_none_or(Object::is_valid)
            && self.pose.as_ref().is_none_or(Pose::is_valid)
            && self.hurt.is_none_or(Hurt::is_valid)
    }

    fn encode(&self, w: &mut Writer) {
        let pose = self.pose.as_ref();
        let signs = [
            self.added.is_some(),
            pose.is_some(),
            self.hurt.is_some(),
            self.gone,
        ];
        let signs = signs
            .iter()
            .rev()
            .fold(0, |acc, &on| acc << 1 | u8::from(on));
        w.byte(signs);
        if let Some(o) = &self.added {
            w.byte(o.kind.byte());
            put_outline(&o.outline, w);
            w.i(i64::from(o.height));
            // 0 é "o do tipo": o peso próprio é de 1 para cima, e a Vida também
            w.u(u64::from(o.own_weight.unwrap_or(0)));
            w.u(u64::from(o.own.map_or(0, |t| t.life)));
            if let Some(t) = o.own {
                w.u(u64::from(t.absorption));
            }
        }
        if let Some(p) = pose {
            put_spot(p.center, w);
            put_direction(p.turn, w);
            w.byte(u8::from(p.fallen.is_some()));
            if let Some(d) = p.fallen {
                put_direction(d, w);
            }
            put_outline(&p.outline, w);
            w.i(i64::from(p.height));
        }
        if let Some(h) = self.hurt {
            w.u(u64::from(h.left)).u(u64::from(h.max));
        }
    }

    fn decode(r: &mut Reader<'_>) -> Result<Self, BoardError> {
        let signs = r.byte()?;
        if signs >> 4 != 0 {
            return Err(BoardError::Invalid);
        }
        let on = |bit: u8| signs >> bit & 1 == 1;
        let added = if on(0) {
            let kind = ObjectKind::from_byte(r.byte()?).ok_or(BoardError::Invalid)?;
            let (outline, height) = (outline(r)?, r.i32()?);
            let (weight, life) = (r.u32()?, r.u32()?);
            let absorption = if life > 0 { r.u32()? } else { 0 };
            Some(Object {
                kind,
                outline,
                height,
                own_weight: (weight > 0).then_some(weight),
                own: (life > 0).then_some(Toughness { absorption, life }),
            })
        } else {
            None
        };
        let pose = if on(1) {
            Some(Pose {
                center: spot(r)?,
                turn: direction(r)?,
                fallen: if flag(r)? { Some(direction(r)?) } else { None },
                outline: outline(r)?,
                height: r.i32()?,
            })
        } else {
            None
        };
        let hurt = if on(2) {
            Some(Hurt {
                left: r.u32()?,
                max: r.u32()?,
            })
        } else {
            None
        };
        let kept = Self {
            added,
            pose,
            hurt,
            gone: on(3),
        };
        if kept.is_valid() {
            Ok(kept)
        } else {
            Err(BoardError::Invalid)
        }
    }
}

impl Objects {
    /// Se nenhum objeto difere do mapa.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// O que está guardado do objeto `id`.
    pub fn kept(&self, id: u32) -> Option<&Kept> {
        self.0.get(id)
    }

    /// O número do próximo objeto que o Mestre puser; `None` se o tabuleiro já teve o máximo deles.
    pub fn next_id(&self, map: &Map) -> Option<u32> {
        let last = self.0.iter().map(|(id, _)| id + 1).max().unwrap_or(0);
        let next = u32::try_from(map.objects().len()).ok()?.max(last);
        (usize::try_from(next).ok()? < MAX_OBJECTS).then_some(next)
    }

    /// Todos os que estão em jogo, em ordem de número, os quebrados também.
    pub fn standing<'a>(&'a self, map: &'a Map) -> impl Iterator<Item = Standing<'a>> {
        let own = map.objects().iter().enumerate();
        let own = own.filter_map(|(i, o)| Some((u32::try_from(i).ok()?, o)));
        let added = self.0.iter();
        let added = added.filter_map(|(&id, k)| Some((id, k.added.as_ref()?)));
        own.chain(added).filter_map(|(id, object)| {
            let kept = self.0.get(id);
            if kept.is_some_and(|k| k.gone) {
                return None;
            }
            let pose = kept.and_then(|k| k.pose.as_ref());
            Some(Standing {
                id,
                object,
                outline: pose.map_or(&object.outline, |p| &p.outline),
                height: pose.map_or(object.height, |p| p.height),
                fallen: pose.and_then(|p| p.fallen),
                hurt: kept.and_then(|k| k.hurt),
            })
        })
    }

    /// O objeto de contorno `outline`, dos que `only` aceita. Com mais de um no mesmo contorno, vale o inteiro antes do quebrado,
    /// depois o mais alto, e por fim o de menor número.
    pub(super) fn at<'a>(
        &'a self,
        map: &'a Map,
        outline: &[Point],
        only: &dyn Fn(u32) -> bool,
    ) -> Option<Standing<'a>> {
        let asked = one_way(outline);
        self.standing(map)
            .filter(|s| only(s.id) && one_way(s.outline) == asked)
            .min_by_key(|s| (s.is_broken(), -s.height, s.id))
    }

    /// Se a peça `who` vê o objeto `target`, com a visão `sight` do mapa sem objeto nenhum: só tapam os outros que `only` aceita.
    pub(super) fn sees(
        &self,
        (map, sight): (&Map, &Sight),
        who: Viewer,
        target: &Standing<'_>,
        only: &dyn Fn(u32) -> bool,
    ) -> bool {
        let eyes = Eyes::new(map, sight, &[who]);
        let front: Vec<(&[Point], Sight)> = self
            .standing(map)
            .filter(|s| s.id != target.id && s.hides() && only(s.id))
            .map(|s| {
                let sides = crate::map::sides(s.outline, s.height, &eyes.ground);
                (s.outline, Sight::new(&sides))
            })
            .collect();
        let body = (target.outline, target.height, target.is_broken());
        let points = around(target.outline);
        let mut from = eyes.from.iter();
        from.any(|&eye| eyes.one_sees(eye, &points, body, &front))
    }

    /// Guarda o que ficou do objeto `id`; o que é igual ao do mapa sai da lista. `false`, sem mexer em nada, se o que se quer
    /// guardar não serve ao mapa.
    #[must_use]
    pub fn keep(&mut self, map: &Map, id: u32, kept: Kept) -> bool {
        if kept.is_plain() && usize::try_from(id).is_ok_and(|i| i < map.objects().len()) {
            self.0.remove(id);
            return true;
        }
        let serves = kept.is_valid() && Self::one_fits(map, id, &kept);
        if serves {
            self.0.insert(id, kept);
        }
        serves
    }

    /// Guarda o estado `now` do objeto `id`: `None` é o do mapa sem nada mudado, e o que o Mestre pôs e tirou. `false`, sem
    /// mexer em nada, se não serve ao mapa ou se nada muda.
    #[must_use]
    pub(super) fn set(&mut self, map: &Map, id: u32, now: Option<&Kept>) -> bool {
        if self.0.get(id) == now {
            return false;
        }
        match now {
            None => self.0.remove(id).is_some(),
            // o igual ao do mapa se escreve `None`: cada estado tem uma escrita
            Some(k) => !k.is_plain() && self.keep(map, id, k.clone()),
        }
    }

    /// Se há uma peça de pé onde ficaria um objeto com esse contorno e essa altura. O enxame passa por cima, e a caída não
    /// atrapalha.
    fn hits_piece(board: &Board, map: &Map, outline: &[Point], height: i32) -> bool {
        let walls = crate::map::sides(outline, height, &map.ground());
        let touched = |p: &Piece| {
            crate::map::covers(outline, p.pos)
                || check_path(p.pass_radius(), &[p.pos, p.pos], &walls, &[], &[]).is_err()
        };
        let mut pieces = board.pieces.iter().map(|(_, p)| p);
        pieces.any(|p| p.standing && p.swarm.is_none() && touched(p))
    }

    /// O Mestre põe um objeto novo em jogo: o número e o que se guarda. `Ok(None)` diz que há uma peça ali.
    pub(super) fn added(
        board: &Board,
        map: &Map,
        object: &Object,
    ) -> Result<Option<(u32, Kept)>, ObjectRefusal> {
        let id = board.objects.next_id(map).ok_or(ObjectRefusal::TooMany)?;
        let kept = Kept {
            added: Some(object.clone()),
            ..Kept::default()
        };
        if !kept.is_valid() || !Self::one_fits(map, id, &kept) {
            return Err(ObjectRefusal::DoesNotFit);
        }
        let taken = Self::hits_piece(board, map, &object.outline, object.height);
        Ok((!taken).then_some((id, kept)))
    }

    /// O que se guarda do objeto `id` depois de o Mestre o deixar como `to` diz; sem `to`, ele sai do jogo. O de fora `None` diz
    /// que há uma peça ali, e o de dentro é o [`Objects::set`].
    pub(super) fn arranged(
        board: &Board,
        map: &Map,
        id: u32,
        to: Option<Arranged>,
    ) -> Result<Option<Option<Kept>>, ObjectRefusal> {
        let now = board.objects.standing(map).find(|s| s.id == id);
        let now = now.ok_or(ObjectRefusal::Unknown)?;
        let before = board.objects.kept(id);
        let added = before.and_then(|k| k.added.clone());
        let Some(to) = to else {
            // o do mapa fica guardado como tirado; o que o Mestre pôs some da lista
            let gone = Kept {
                gone: true,
                ..Kept::default()
            };
            return Ok(Some(added.is_none().then_some(gone)));
        };
        let object = now.object;
        let home = to.turn.components() == (1, 0) && Some(to.center) == object.center();
        let pose = if home && to.fallen.is_none() {
            None
        } else {
            let size = (map.width(), map.height());
            let same = before.and_then(|k| k.pose.as_ref());
            let same =
                same.filter(|p| (p.center, p.turn, p.fallen) == (to.center, to.turn, to.fallen));
            // o que não saiu do lugar mantém os pontos do evento que o pôs ali
            let pose = same.cloned();
            let pose = pose.or_else(|| object.posed((to.center, to.turn, to.fallen), size));
            Some(pose.ok_or(ObjectRefusal::DoesNotFit)?)
        };
        // a ferida continua contada da Vida de quando se feriu, e a estátua não se fere
        let whole = object.toughness().map(|t| t.life);
        let max = now.hurt.map(|h| h.max).or(whole);
        let hurt = match (to.left, max) {
            (None, _) => None,
            (Some(left), Some(max)) if left <= max => (left < max).then_some(Hurt { left, max }),
            _ => return Err(ObjectRefusal::BadNumbers),
        };
        let kept = Kept {
            added,
            pose,
            hurt,
            gone: false,
        };
        if before.map_or(kept.is_plain(), |k| *k == kept) {
            return Err(ObjectRefusal::Unchanged);
        }
        // a peça só atrapalha o que muda de lugar ou volta a barrar; o quebrado não ocupa o lugar
        let (outline, height) = match &kept.pose {
            Some(p) => (&p.outline, p.height),
            None => (&object.outline, object.height),
        };
        let stays = now.outline == outline && now.height == height && !now.is_broken();
        let broken = kept.hurt.is_some_and(|h| h.left == 0);
        if !stays && !broken && Self::hits_piece(board, map, outline, height) {
            return Ok(None);
        }
        Ok(Some((!kept.is_plain()).then_some(kept)))
    }

    /// Se o guardado do objeto `id` é de um objeto deste mapa ou de um posto pelo Mestre, com número e lugar que servem.
    fn one_fits(map: &Map, id: u32, kept: &Kept) -> bool {
        let index = usize::try_from(id).unwrap_or(usize::MAX);
        let native = map.objects().get(index);
        let Some(object) = native.or(kept.added.as_ref()) else {
            return false;
        };
        let inside = |points: &[Point]| {
            let fits = |p: &Point| {
                (0..=map.width()).contains(&p.x()) && (0..=map.height()).contains(&p.y())
            };
            points.iter().all(fits)
        };
        // parado onde nasceu não se guarda lugar
        let moved = |p: &Pose| {
            inside(&p.outline)
                && (p.fallen.is_some()
                    || p.turn.components() != (1, 0)
                    || Some(p.center) != object.center())
        };
        index < MAX_OBJECTS
            && native.is_some() != kept.added.is_some()
            && inside(&object.outline)
            && kept.pose.as_ref().is_none_or(moved)
    }

    /// Se tudo o que está guardado serve ao mapa.
    pub(crate) fn fits(&self, map: &Map) -> bool {
        self.0.iter().all(|(&id, k)| Self::one_fits(map, id, k))
    }

    /// O golpe deixa o objeto `id` com a Vida `hurt`. `false`, sem mexer em nada, se ele não está em jogo, já quebrou, não se quebra
    /// a golpe, ou se a Vida aumenta ou muda de conta.
    pub(super) fn wound(&mut self, map: &Map, id: u32, hurt: Option<Hurt>) -> bool {
        let Some(now) = self.standing(map).find(|s| s.id == id) else {
            return false;
        };
        let fits = match (now.hurt, hurt) {
            (Some(a), Some(b)) => a.max == b.max && b.left <= a.left,
            (Some(_), None) => false,
            (None, _) => true,
        };
        if !fits || now.is_broken() || !now.object.breaks_by_blow() {
            return false;
        }
        if now.hurt == hurt {
            return true;
        }
        let mut kept = self.0.get(id).cloned().unwrap_or_default();
        kept.hurt = hurt;
        self.keep(map, id, kept)
    }

    /// O objeto `id` cai como `pose` diz, e o resto dele fica. `false`, sem mexer em nada, se ele não está inteiro e de pé, ou se a queda
    /// não serve ao mapa.
    pub(super) fn topple(&mut self, map: &Map, id: u32, pose: &Pose) -> bool {
        let now = self.standing(map).find(|s| s.id == id);
        let up = now.is_some_and(|s| s.fallen.is_none() && !s.is_broken());
        if !up || pose.fallen.is_none() {
            return false;
        }
        let mut kept = self.0.get(id).cloned().unwrap_or_default();
        kept.pose = Some(pose.clone());
        self.keep(map, id, kept)
    }

    /// Tira o objeto `id` do jogo, sem conferir nada: é para uma conta à parte.
    pub(super) fn lift_out(&mut self, id: u32) {
        let added = self.0.remove(id).is_some_and(|k| k.added.is_some());
        if !added {
            let gone = Kept {
                gone: true,
                ..Kept::default()
            };
            self.0.insert(id, gone);
        }
    }

    /// As peças que o objeto `id` pega ao tombar para `to`, em ordem de número, as caídas e os enxames também. `map` é o do Mestre.
    /// Vazio se `to` não é uma queda, ou se o objeto não está inteiro e de pé.
    ///
    /// No plano, a base tem de entrar na faixa da queda; só encostar não conta. Na altura, o objeto caído se apoia no chão mais
    /// alto entre os cantos e o meio da faixa: pega quem fica em parte entre esse apoio e o topo dele, e quem está mais alto mas
    /// dentro do arco que ele faz ao cair, com a dobradiça no chão de onde ele estava. Quem cabe todo num buraco, abaixo do apoio,
    /// escapa, e quem está à altura do topo do objeto de pé, ou mais alto, também.
    ///
    /// É do servidor e do Mestre: conta a peça escondida.
    pub fn beneath(board: &Board, map: &Map, id: u32, to: &Pose) -> Vec<u32> {
        let standing = board.objects.standing(map).find(|s| s.id == id);
        let standing = standing.filter(|s| s.fallen.is_none() && !s.is_broken());
        let (Some(s), Some(_), &[a, .., d]) = (standing, to.fallen, to.outline.as_slice()) else {
            return Vec::new();
        };
        let ground = map.ground();
        let sides = crate::map::sides(&to.outline, to.height, &ground);
        let Some(rest) = crate::map::rest(&to.outline, |q| ground.floor_at(q)) else {
            return Vec::new();
        };
        let hinge = Wall::new(a, d, 0).ok();
        let floor = crate::map::rest(s.outline, |q| ground.floor_at(q)).unwrap_or(rest);
        let caught = |p: &Piece| {
            let who = Viewer {
                radius: p.radius,
                ..viewer(&ground, p)
            };
            let r = i128::from(p.radius);
            let inside = crate::map::covers(&to.outline, p.pos)
                || sides.iter().any(|w| {
                    dist2_point_segment(p.pos, w.a(), w.b())
                        .cmp_int(r * r)
                        .is_lt()
                });
            let up = who.foot - floor;
            let in_arc = || {
                let line = i64::from(floor);
                hinge.as_ref().is_some_and(|w| {
                    reaches_face(who, i64::from(who.foot), s.height, (w, line, line))
                })
            };
            inside
                && up < s.height
                && who.foot + who.height > rest
                && (who.foot < rest + to.height || in_arc())
        };
        let pieces = board.pieces.iter();
        pieces
            .filter(|&(_, p)| caught(p))
            .map(|(&id, _)| id)
            .collect()
    }

    /// O mapa com os objetos no lugar: os lados de cada um viram muros sem abertura, depois dos do arquivo, e os escombros,
    /// terreno difícil. É do servidor e do Mestre: diz onde está o que o grupo não viu. O mapa sem objeto, e o que já os tem no
    /// lugar, voltam como vieram.
    pub fn furnish<'a>(&self, map: &'a Map) -> Cow<'a, Map> {
        self.furnish_onto(map, map, &|_| true)
    }

    /// O [`Objects::furnish`] só com os objetos que `only` aceita, postos no mapa `onto`, que é `map` ou `map` sem o chão.
    pub(super) fn furnish_onto<'a>(
        &self,
        map: &Map,
        onto: &'a Map,
        only: &dyn Fn(u32) -> bool,
    ) -> Cow<'a, Map> {
        if map.is_furnished()
            || onto.is_furnished()
            || (map.objects().is_empty() && self.is_empty())
        {
            return Cow::Borrowed(onto);
        }
        let ground = map.ground();
        let (mut walls, mut rubble): (Vec<(Wall, bool)>, Vec<Vec<Point>>) = Default::default();
        let mut solid = Vec::new();
        for s in self.standing(map).filter(|s| only(s.id)) {
            if s.is_broken() {
                if s.object.leaves_rubble() {
                    rubble.push(s.outline.to_vec());
                }
                continue;
            }
            let sides = crate::map::sides(s.outline, s.height, &ground);
            walls.extend(sides.into_iter().map(|w| (w, s.hides())));
            solid.push(s.outline.to_vec());
        }
        Cow::Owned(onto.with_furniture(walls, rubble, solid))
    }

    /// Os que algum dos olhos `eyes` vê. A visão `sight` é a do mapa sem objeto nenhum.
    ///
    /// Para cada olho, do mais perto ao mais longe, um objeto só fica atrás dos que esse olho já viu. Assim **o que o grupo não vê
    /// não muda o que ele vê**: tirar do mapa um objeto que não está na lista dá a mesma lista. E quem monta a vista só põe os da
    /// lista no caminho dos raios ([`super::view::visible`]): o que tapa alguma coisa é sempre um objeto que o grupo vê.
    ///
    /// Com `near`, só se pergunta dos objetos que ficam nesses círculos, ou que podem entrar num raio que vai de um olho a um deles: a
    /// resposta para cada um é a de perguntar por todos, porque o que os tapa também se pergunta ([`Asked`]).
    pub(super) fn seen(
        &self,
        map: &Map,
        sight: &Sight,
        eyes: &[Viewer],
        near: Option<&[Disc]>,
    ) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        if eyes.is_empty() || (map.objects().is_empty() && self.is_empty()) {
            return out;
        }
        let eyes = Eyes::new(map, sight, eyes);
        let all: Vec<(Standing<'_>, Vec<(Point, bool)>)> = self
            .standing(map)
            .map(|s| {
                let points = around(s.outline);
                (s, points)
            })
            .collect();
        let discs = || all.iter().map(|(s, _)| disc(s.outline)).collect();
        let asked = near.map(|goals| Asked::new(discs(), &eyes.from, goals));
        for &eye in &eyes.from {
            let asked = asked.as_ref().map(|a| a.from(eye.0, &a.goals));
            let asks = |k: usize| asked.as_ref().is_none_or(|a| a[k]);
            let far = |p: Point| {
                let (dx, dy) = (i64::from(p.x() - eye.0.x()), i64::from(p.y() - eye.0.y()));
                dx * dx + dy * dy
            };
            let near = |points: &[(Point, bool)]| points.iter().map(|p| far(p.0)).min();
            let asks = all.iter().enumerate().filter(|(k, _)| asks(*k));
            let mut order: Vec<_> = asks.map(|(_, x)| (near(&x.1), x)).collect();
            // o empate se resolve pela forma, e não pelo número
            order.sort_by(|(m, (a, _)), (n, (b, _))| {
                (m, a.outline, a.height).cmp(&(n, b.outline, b.height))
            });
            let mut front: Vec<(&[Point], Sight)> = Vec::new();
            for (_, (s, points)) in order {
                if !eyes.one_sees(eye, points, (s.outline, s.height, s.is_broken()), &front) {
                    continue;
                }
                out.insert(s.id);
                if s.hides() {
                    let sides = crate::map::sides(s.outline, s.height, &eyes.ground);
                    front.push((s.outline, Sight::new(&sides)));
                }
            }
        }
        if let Some(a) = &asked {
            let ids = all.iter().zip(&a.wanted).filter(|(_, w)| **w);
            let ids: BTreeSet<u32> = ids.map(|((s, _), _)| s.id).collect();
            out.retain(|id| ids.contains(id));
        }
        out
    }

    /// Os objetos como o grupo os conhece agora: os que ele vê, e os de `before`, a vista anterior, que ele não vê e podem ainda
    /// estar onde estavam. O lembrado sai quando o grupo vê o lugar dele, ou outro objeto no lugar.
    ///
    /// `ids` são os que ele vê ([`Objects::seen`]), e `sight`, a visão com eles no lugar. Nada do que não se vê entra na conta: nem o lembrado que mudou longe da vista, nem o que nunca se viu.
    pub(super) fn known(
        &self,
        map: &Map,
        (sight, eyes, ids): (&Sight, &[Viewer], &BTreeSet<u32>),
        before: &[KnownObject],
    ) -> Vec<KnownObject> {
        if before.is_empty() && map.objects().is_empty() && self.is_empty() {
            return Vec::new();
        }
        let seen = self.standing(map).filter(|s| ids.contains(&s.id));
        let mut out: Vec<KnownObject> = seen.map(|s| KnownObject::of(&s)).collect();
        in_order(&mut out);
        out.dedup();
        let eyes = Eyes::new(map, sight, eyes);
        let kept = before.iter().filter(|k| {
            !eyes.see(&k.outline, k.height, k.wear == Wear::Broken)
                && !out.iter().any(|o| overlaps(&o.outline, &k.outline))
        });
        let mut kept: Vec<KnownObject> = kept.cloned().collect();
        for k in &mut kept {
            k.remembered = true;
        }
        in_order(&mut kept);
        kept.dedup();
        // os vistos cabem sempre; dos lembrados, os que couberem
        kept.truncate(MAX_OBJECTS.saturating_sub(out.len()));
        out.append(&mut kept);
        in_order(&mut out);
        out
    }

    /// Os objetos da vista num tabuleiro sobre o mapa dos jogadores, que não tem nenhum: o número de cada um é o lugar dele na
    /// lista `known`.
    pub fn from_known(players: &Map, known: &[KnownObject]) -> Self {
        let mut out = Self::default();
        for (id, k) in (0_u32..).zip(known) {
            let object = k.object();
            // o rumo da queda não vem, e só diz que está tombado
            let fallen = Dir::new(1, 0).ok().filter(|_| k.fallen);
            let pose = fallen.zip(object.center()).map(|(d, center)| Pose {
                center,
                turn: d,
                fallen: Some(d),
                outline: k.outline.clone(),
                height: k.height,
            });
            let hurt = match k.wear {
                Wear::Whole => None,
                Wear::Damaged => Some(Hurt { left: 1, max: 2 }),
                Wear::Broken => Some(Hurt { left: 0, max: 2 }),
            };
            let kept = Kept {
                added: Some(object),
                pose,
                hurt,
                gone: false,
            };
            // o girado e o tombado passam do teto de um objeto do mapa: vale o da vista. O que não serve fica de fora
            let inside = |p: &Point| {
                (0..=players.width()).contains(&p.x()) && (0..=players.height()).contains(&p.y())
            };
            if k.is_valid() && k.outline.iter().all(inside) {
                out.0.insert(id, kept);
            }
        }
        out
    }

    /// Os lados dos que barram agora e que `only` aceita, com o número de cada um.
    pub(super) fn bars(&self, map: &Map, only: &dyn Fn(u32) -> bool) -> Vec<(u32, Wall)> {
        let ground = map.ground();
        self.standing(map)
            .filter(|s| !s.is_broken() && only(s.id))
            .flat_map(|s| {
                let sides = crate::map::sides(s.outline, s.height, &ground);
                sides.into_iter().map(move |w| (s.id, w))
            })
            .collect()
    }

    pub(super) fn encode(&self, w: &mut Writer) {
        w.len(self.0.len());
        for (id, k) in self.0.iter() {
            w.u(u64::from(*id));
            k.encode(w);
        }
    }

    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self, BoardError> {
        let n = len_max(r, KEPT_MIN, MAX_OBJECTS)?;
        let mut out = ById::new();
        let mut last: Option<u32> = None;
        for _ in 0..n {
            let id = r.u32()?;
            if last.is_some_and(|l| l >= id) {
                return Err(BoardError::Order);
            }
            last = Some(id);
            out.insert(id, Kept::decode(r)?);
        }
        Ok(Self(out))
    }

    /// Os objetos no hash: o tamanho e os bytes do instantâneo, que têm uma escrita só por estado.
    pub(super) fn write(&self, c: &mut Canonical) {
        let mut w = Writer(Vec::new());
        self.encode(&mut w);
        c.u32(u32::try_from(w.0.len()).unwrap_or(u32::MAX));
        for b in w.0 {
            c.u8(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::misses;
    use crate::geometry::Point;
    use crate::ground::Ground;
    use crate::sight::Sight;
    use proptest::prelude::*;

    proptest! {
        /// A conta barata só poupa: o raio que ela diz que não encosta no objeto passa livre pelos lados dele.
        #[test]
        fn what_misses_is_clear(
            (x, y) in (0..60_i32, 0..60_i32), (w, h) in (1..40_i32, 1..40_i32),
            a in (0..100_i32, 0..100_i32), b in (0..100_i32, 0..100_i32),
        ) {
            let point = |(x, y): (i32, i32)| Point::new(x, y).ok();
            let corners = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
            let outline: Vec<Point> = corners.into_iter().filter_map(point).collect();
            let (Some(a), Some(b)) = (point(a), point(b)) else { return Ok(()) };
            let sides = crate::map::sides(&outline, 100, &Ground::default());
            if misses(&outline, a, b) {
                prop_assert!(Sight::new(&sides).clear(a, b));
            }
        }
    }
}
