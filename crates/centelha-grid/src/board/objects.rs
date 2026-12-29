//! Os objetos em jogo: o que mudou neles desde o mapa, e o que eles fazem com o caminho, a visão e o chão.
//!
//! O tabuleiro guarda só o objeto que difere do mapa ([`Kept`]): o combate sem objeto mexido tem os bytes e o hash de
//! antes, e o objeto que volta a ser o do mapa sai da lista. O número do objeto do mapa é o lugar dele na lista do arquivo;
//! o que o Mestre põe em jogo leva o número livre seguinte, e o número não se repete no combate.
//!
//! O caminho e a visão não ganham conta nova: [`Objects::furnish`] devolve o mapa com os lados de cada objeto como muros,
//! depois dos muros do arquivo, para nenhum número de muro mudar, e com os escombros como terreno difícil.

use super::{BoardError, flag, len_max};
use crate::clock::ById;
use crate::codec::{Reader, Writer};
use crate::door::Hurt;
use crate::geometry::{Dir, Point};
use crate::hash::Canonical;
use crate::map::{MAX_OBJECTS, MAX_OUTLINE, Map, Object, ObjectKind, Pose, Toughness};
use crate::path::Wall;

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
    /// terreno difícil. É do servidor e do Mestre: diz onde está o que o grupo não viu.
    pub fn furnish(&self, map: &Map) -> Map {
        let ground = map.ground();
        let (mut walls, mut rubble): (Vec<(Wall, bool)>, Vec<Vec<Point>>) = Default::default();
        for s in self.standing(map) {
            if s.is_broken() {
                if s.object.leaves_rubble() {
                    rubble.push(s.outline.to_vec());
                }
                continue;
            }
            let sides = crate::map::sides(s.outline, s.height, &ground);
            walls.extend(sides.into_iter().map(|w| (w, s.hides())));
        }
        map.with_furniture(walls, rubble)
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
