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

use super::{Board, BoardError, Piece, flag, len_max};
use crate::clock::ById;
use crate::codec::{Reader, Writer};
use crate::door::{Hurt, Wear};
use crate::geometry::{Dir, Point};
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
fn overlaps(a: &[Point], b: &[Point]) -> bool {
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

    /// O pé e o topo dele no chão `ground`, em cm absolutos, como barram e tapam; o quebrado não tem altura.
    pub fn heights(&self, ground: &Ground) -> Option<(i32, i32)> {
        let (foot, rest) = crate::map::stand(self.outline, ground, |p| ground.floor_at(p))?;
        Some((foot, rest + if self.is_broken() { 0 } else { self.height }))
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
        let stand = crate::map::stand(outline, ground, |p| ground.surface_ceil(p));
        let floor = stand.map_or(0, |(_, rest)| rest);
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

/// O menor tamanho de um objeto no arquivo: o número e os sinais, um byte cada.
const KEPT_MIN: usize = 2;

fn direction(r: &mut Reader<'_>) -> Result<Dir, BoardError> {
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

fn put_direction(d: Dir, w: &mut Writer) {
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
    pub(super) fn seen(&self, map: &Map, sight: &Sight, eyes: &[Viewer]) -> BTreeSet<u32> {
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
        for &eye in &eyes.from {
            let far = |p: Point| {
                let (dx, dy) = (i64::from(p.x() - eye.0.x()), i64::from(p.y() - eye.0.y()));
                dx * dx + dy * dy
            };
            let near = |points: &[(Point, bool)]| points.iter().map(|p| far(p.0)).min();
            let mut order: Vec<_> = all.iter().map(|x| (near(&x.1), x)).collect();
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
        out.sort_by(|a, b| a.order().cmp(&b.order()));
        out.dedup();
        let eyes = Eyes::new(map, sight, eyes);
        let kept = before.iter().filter(|k| {
            // sai o que cai numa das duas perguntas. Nenhuma muda nada nem lê o que a outra achou: a ordem não muda a resposta, só o
            // tempo. Primeiro a barata: o que ainda se vê encosta em si mesmo, e nem chega à visão
            !out.iter().any(|o| overlaps(&o.outline, &k.outline))
                && !eyes.see(&k.outline, k.height, k.wear == Wear::Broken)
        });
        let mut kept: Vec<KnownObject> = kept.cloned().collect();
        for k in &mut kept {
            k.remembered = true;
        }
        kept.sort_by(|a, b| a.order().cmp(&b.order()));
        kept.dedup();
        // os vistos cabem sempre; dos lembrados, os que couberem
        kept.truncate(MAX_OBJECTS.saturating_sub(out.len()));
        out.append(&mut kept);
        out.sort_by(|a, b| a.order().cmp(&b.order()));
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
    use std::collections::BTreeSet;

    use super::{Arranged, Eyes, KnownObject, Objects, misses, overlaps};
    use crate::board::intent::viewer;
    use crate::board::view::Audience;
    use crate::board::{Board, Intent, Owner, Piece, Role, apply, validate, view};
    use crate::clock::{Mode, Pace};
    use crate::door::Wear;
    use crate::geometry::{Dir, Point};
    use crate::ground::{Ground, Support};
    use crate::map::Map;
    use crate::sight::{Sight, Viewer};
    use proptest::prelude::*;

    /// O sorteio das provas daqui: de 0 a `n` - 1.
    fn draw(seed: &mut u64, n: i32) -> i32 {
        *seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i32::try_from((*seed >> 33) % u64::from(n.unsigned_abs())).unwrap_or(0)
    }

    /// O Mestre faz o gesto, se ele couber.
    fn play(b: &mut Board, m: &Map, i: &Intent) -> bool {
        let events = validate(b, m, Role::Master, i).unwrap_or_default();
        events.iter().all(|e| apply(b, m, e).is_ok()) && !events.is_empty()
    }

    /// Move, gira, tomba, quebra ou conserta um objeto qualquer.
    fn stir(b: &mut Board, m: &Map, seed: &mut u64) {
        let turns = [(1, 0), (1, 1), (0, 1), (3, 1)];
        let turn = |seed: &mut u64| {
            let (x, y) = turns[usize::try_from(draw(seed, 4)).unwrap_or(0)];
            Dir::new(x, y).ok()
        };
        let id = draw(seed, 12);
        let place = (120 + id % 4 * 250, 120 + id / 4 * 350);
        let away = draw(seed, 3) == 0;
        let (x, y) = if away {
            (draw(seed, 1000), draw(seed, 1000))
        } else {
            place
        };
        let (Ok(center), Some(way)) = (Point::new(x, y), turn(seed)) else {
            return;
        };
        let to = Arranged {
            center,
            turn: way,
            fallen: if draw(seed, 3) == 0 { turn(seed) } else { None },
            left: (draw(seed, 4) == 0).then_some(0),
        };
        let id = u32::try_from(id).unwrap_or(0);
        play(b, m, &Intent::ArrangeObject { id, to });
    }

    /// O Mestre tira um objeto qualquer, se ele ainda estiver lá.
    fn take(b: &mut Board, m: &Map, seed: &mut u64) {
        let id = u32::try_from(draw(seed, 12)).unwrap_or(0);
        play(b, m, &Intent::RemoveObject { id });
    }

    /// A lembrança como era antes: a conta cara de todos, a barata de todos, e só então quem fica.
    fn kept_the_long_way(
        eyes: &Eyes<'_>,
        seen: &[KnownObject],
        before: &[KnownObject],
    ) -> (Vec<Vec<Point>>, [u32; 3]) {
        let looks: Vec<bool> = before
            .iter()
            .map(|k| eyes.see(&k.outline, k.height, k.wear == Wear::Broken))
            .collect();
        let under: Vec<bool> = before
            .iter()
            .map(|k| seen.iter().any(|o| overlaps(&o.outline, &k.outline)))
            .collect();
        let mut count = [0; 3];
        let mut kept = Vec::new();
        for ((k, look), under) in before.iter().zip(looks).zip(under) {
            match (look, under) {
                (false, false) => {
                    count[0] += 1;
                    kept.push(k.outline.clone());
                }
                (true, false) => count[1] += 1,
                (false, true) => count[2] += 1,
                (true, true) => {}
            }
        }
        kept.sort();
        kept.dedup();
        (kept, count)
    }

    /// A lembrança não depende de qual das duas perguntas vem antes: em salas sorteadas, com o que se lembra movido, tombado,
    /// quebrado e tirado sem ninguém ver, várias vezes seguidas, fica o mesmo que na conta inteira.
    #[test]
    fn the_memory_is_the_same_in_any_order() {
        let things: Vec<String> = (0..12)
            .map(|i| {
                let (x, y) = (60 + i % 4 * 250, 80 + i / 4 * 350);
                let (x1, y1) = (x + 120, y + 80);
                format!(r#"{{"tipo":"caixote","pontos":[[{x},{y}],[{x1},{y}],[{x1},{y1}],[{x},{y1}]],"altura":{}}}"#, 60 + 20 * i)
            })
            .collect();
        let text = format!(
            r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[],"muros":[
            {{"de":[500,0],"ate":[500,600],"espessura":10,"tapa":true}}],"beiras":[],"objetos":[{}]}}"#,
            things.join(",")
        );
        let map = Map::from_json(&text).unwrap_or_else(|e| panic!("mapa: {e}"));
        let facing = Dir::new(1, 0).unwrap_or_else(|_| panic!("direção"));
        let (seed, mut count) = (&mut 7_u64, [0_u32; 3]);
        let (mut again, mut gone) = (0, 0);
        for _ in 0..400 {
            let mut board = Board::new(&map, Mode::Pgr);
            for piece in 0..2 {
                let Ok(pos) = Point::new(30 + draw(seed, 940), 30 + draw(seed, 940)) else {
                    continue;
                };
                let body = Piece {
                    pos,
                    radius: 20,
                    facing,
                    standing: true,
                    side: 0,
                    overhead_lift: 60,
                    reach: 100,
                    height: 170,
                    support: Support::Biped,
                    owner: Owner::Player(7),
                    pace: Pace {
                        movement_cm: 400,
                        dash_cm: 700,
                        run_cm: 900,
                    },
                    key: None,
                    swarm: None,
                };
                play(&mut board, &map, &Intent::Place { piece, body });
            }
            // o que o grupo lembra: como as coisas estavam
            (0..6).for_each(|_| stir(&mut board, &map, seed));
            let mut before: Vec<KnownObject> = board
                .objects()
                .standing(&map)
                .map(|s| KnownObject::of(&s))
                .collect();
            // e o que mudou desde então, em rodadas: cada uma lembra do que a de antes deixou, já lembrado ou não
            for _ in 0..3 {
                (0..8).for_each(|_| stir(&mut board, &map, seed));
                (0..2).for_each(|_| take(&mut board, &map, seed));
                let (furnished, ids): (_, BTreeSet<u32>) =
                    view::visible(&board, &map, Audience::Players);
                let (ground, sight) = (map.ground(), furnished.sight_with(&[]));
                let party: Vec<Viewer> = board
                    .pieces()
                    .iter()
                    .map(|(_, p)| viewer(&ground, p))
                    .collect();
                let objects: &Objects = board.objects();
                let known = objects.known(&map, (&sight, &party, &ids), &before);
                let (mut kept, seen): (Vec<_>, Vec<_>) =
                    known.iter().cloned().partition(|k| k.remembered);
                let (want, n) = kept_the_long_way(&Eyes::new(&map, &sight, &party), &seen, &before);
                kept.sort_by(|a, b| a.outline.cmp(&b.outline));
                kept.dedup_by(|a, b| a.outline == b.outline);
                let still = |k: &KnownObject| {
                    before
                        .iter()
                        .any(|b| b.remembered && b.outline == k.outline)
                };
                again += kept.iter().filter(|k| still(k)).count();
                let there: Vec<&[Point]> = objects.standing(&map).map(|s| s.outline).collect();
                gone += kept
                    .iter()
                    .filter(|k| !there.contains(&&k.outline[..]))
                    .count();
                let got: Vec<Vec<Point>> = kept.into_iter().map(|k| k.outline).collect();
                assert_eq!(got, want);
                (0..3).for_each(|i| count[i] += n[i]);
                before = known;
            }
        }
        // os que ficam, os que saem só por se ver o lugar, e os que saem só por haver outro em cima
        assert!(count.iter().all(|&n| n > 50), "{count:?}");
        // os que seguem lembrados de uma rodada para a outra, e os que já não estão onde se lembra
        assert!(
            again > 50 && gone > 50,
            "{again} de novo, {gone} fora do lugar"
        );
    }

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
