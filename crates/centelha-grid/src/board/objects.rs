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
use crate::door::Hurt;
use crate::geometry::{Dir, Point};
use crate::hash::Canonical;
use crate::map::{MAX_OBJECTS, MAX_OUTLINE, Map, Object, ObjectKind, Pose, Toughness};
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

/// O ponto está dentro do contorno convexo, ou na borda dele.
fn covers(outline: &[Point], at: Point) -> bool {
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

/// Os pontos em que se procura o objeto ([`Objects::seen`]): os vértices e os meios dos lados, 2 cm para fora, e o centro, que é
/// o de dentro.
fn around(outline: &[Point]) -> Vec<(Point, bool)> {
    let Some(c) = crate::map::center(outline) else {
        return Vec::new();
    };
    let away = |v: i32, c: i32| v + 2 * (v - c).signum();
    let out = |x: i32, y: i32| Point::new(away(x, c.x()), away(y, c.y())).ok();
    let next = outline.iter().cycle().skip(1);
    let sides = outline.iter().zip(next);
    sides
        .flat_map(|(a, b)| {
            [
                out(a.x(), a.y()),
                out(a.x().midpoint(b.x()), a.y().midpoint(b.y())),
            ]
        })
        .flatten()
        .map(|p| (p, false))
        .chain([(c, true)])
        .collect()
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
            covers(outline, p.pos)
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
        for s in self.standing(map).filter(|s| only(s.id)) {
            if s.is_broken() {
                if s.object.leaves_rubble() {
                    rubble.push(s.outline.to_vec());
                }
                continue;
            }
            let sides = crate::map::sides(s.outline, s.height, &ground);
            walls.extend(sides.into_iter().map(|w| (w, s.hides())));
        }
        Cow::Owned(onto.with_furniture(walls, rubble))
    }

    /// Os que algum dos olhos `eyes` vê, com a visão `sight`, que já traz os objetos.
    ///
    /// O objeto está à vista se um raio livre chega a algum ponto em volta dele: cada vértice e o meio de cada lado, 2 cm para
    /// fora do contorno, para o lado dele mesmo não tapar, no pé, a meia altura e 1 cm acima do topo; e o centro, acima do topo.
    pub(super) fn seen(&self, map: &Map, sight: &Sight, eyes: &[Viewer]) -> BTreeSet<u32> {
        if eyes.is_empty() || (map.objects().is_empty() && self.is_empty()) {
            return BTreeSet::new();
        }
        let ground = map.ground();
        let from: Vec<(Point, i32)> = eyes
            .iter()
            .map(|v| {
                (
                    v.pos,
                    v.foot
                        .max(ground.surface_ceil(v.pos))
                        .saturating_add(v.height),
                )
            })
            .collect();
        self.standing(map)
            .filter(|s| {
                let floor = crate::map::center(s.outline).map_or(0, |c| ground.surface_ceil(c));
                let top = floor + if s.is_broken() { 0 } else { s.height };
                around(s.outline).into_iter().any(|(at, inner)| {
                    let foot = ground.surface_ceil(at);
                    let low = [foot, foot.midpoint(top).max(foot), top.max(foot) + 1];
                    let heights = if inner { &low[2..] } else { &low[..] };
                    from.iter().any(|&(eye, z)| {
                        let clear =
                            |&h: &i32| sight.clear_with_height(Some(&ground), eye, z, at, h);
                        heights.iter().any(clear)
                    })
                })
            })
            .map(|s| s.id)
            .collect()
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
