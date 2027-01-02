//! O estado da mesa (ADR 0017): um combate inteiro num valor só, o instantâneo em binário e o hash.
//!
//! A fonte da verdade são os eventos; o instantâneo ([`Board::encode`]) é cache. O que a leitura recusa, ou a
//! versão desconhecida, se refaz pelos eventos desde o começo do combate. O instantâneo guarda o `seq` do último
//! evento aplicado, e quem o usa confere esse `seq` com o último gravado antes de confiar nele.
//!
//! O formato (versões 3 a 8):
//! - `CGB` em ASCII e a versão num byte;
//! - o XXH64 do `Map::to_json` do Mestre em `u64` little-endian, o único campo de largura fixa;
//! - o `seq`, o relógio (na ordem do `Clock::write`), as portas, as peças em ordem de número, as ordens pendentes
//!   , as peças escondidas (ADR 0018, fatia d2), cada uma com o número e a marca num byte, e os aliados (fatia d3),
//!   cada um com o número e as intenções num byte;
//! - da versão 4 em diante, as portas que não estão como o mapa as fez (`Doors::encode_changed`) e a contagem dos golpes dados
//!   nelas no Tick, por peça;
//! - da versão 5 em diante, os objetos que não estão como o mapa os pôs ([`objects`]);
//! - da versão 7 em diante, a Vida e as condições de cada peça que as tem ([`Vitals`], ADR 0021);
//! - na 8, quem escala e o apoio de quem está fora do chão ([`Climber`], ADR 0024).
//!
//! O escritor grava a versão 5 só com objeto mexido, e a parte da 4 vai nela, vazia ou não. Grava a 4 só quando alguma porta difere do mapa, e a 3 em todo o resto: o combate sem porta mexida tem
//! os bytes e o hash de antes, e o que volta ao mapa volta à 3. A leitura recusa a 4 sem porta nenhuma, para cada estado ter
//! uma escrita só. Ela aceita também a 1, que acaba nas ordens e dá o estado sem escondida e sem aliado, e a 2, que acaba
//! nas escondidas e dá o estado sem aliado.
//!
//! Todo número depois do cabeçalho é LEB128 na escrita mais curta, com zigue-zague nos com sinal, e cada lista
//! leva a contagem na frente. A leitura é estrita ([`BoardError`]): não reserva memória pela contagem lida (cada
//! contagem cabe no que resta pelo menor tamanho dos itens), recusa a ordem quebrada e o valor que não existe, e
//! o arquivo passa de 4 MiB antes de qualquer leitura.

use std::fmt;

use crate::climb::Way;
use crate::clock::{ById, Clock, DeclareKey, Mode, Pace};
use crate::codec::{CodecError, Reader, Writer};
use crate::door::{DoorUse, Doors};
use crate::geometry::{Dir, Point, RADIUS_MAX, REACH_MAX, Shape};
use crate::ground::Support;
use crate::hash::{Canonical, hash_bytes};
use crate::map::{MAX_BYTES, Map};
use crate::tick::{Body, Order};
use objects::Objects;

pub mod batch;
mod chase;
mod climbs;
mod falls;
pub mod floor;
mod holds;
mod intent;
mod lots;
pub mod number;
pub mod objects;
mod one;
pub mod preview;
mod prone;
pub mod seek;
mod shown;
pub mod view;
mod vitals;
mod window;
pub mod wire;

pub use climbs::{Leg, On, Rested};
pub use falls::Fall;
pub use holds::{BARE_WALL_CM, Climber, Climbing, Face, Hold, foot, foot_on};
pub(crate) use holds::{clipped, span};
pub use intent::{
    ApplyError, Bump, DoorBlow, EVENT_VERSION, Entering, Event, EventKind, Going, History, Intent,
    ROUTE_MAX, Refusal, Role, Stretch, TICK_PATHS_MAX, TickMore, apply, asks_floor, history,
    placed_hidden, reaches_door, reaches_window, replay, restore, starts_after, stretch,
    strikes_after, undo, validate, validate_seen,
};

pub use prone::Rise;
pub use vitals::{CONDITION_ID_MAX, CONDITIONS_MAX, ConditionMark, HpGesture, Vitals};
pub use window::{Landing, Through, window_ahead};

pub use one::{PIECE_LOG_BYTES_MAX, PieceState, redo_piece, undo_piece};

pub use crate::tick::{PATH_POINTS_MAX as TICK_PATH_POINTS_MAX, TICK_END};

/// A marca do começo do instantâneo.
const MAGIC: &[u8; 3] = b"CGB";

/// A última versão do formato, a de quem tem peça que escala: traz todas as partes, também as vazias. A leitura aceita todas, desde
/// a 1.
pub const VERSION: u8 = 8;

/// A versão de quem tem Vida, condição ou o "não desmaia" anotado em alguma peça, ou a Vida dos inimigos à vista, e ninguém que
/// escale: as partes da 6 e da 5, também as vazias.
const VITALS_VERSION: u8 = 7;

/// A versão de quem tem alguém se levantando ([`crate::clock::ActionKind::Stand`]), sem Vida nem condição: as partes da 5, também as
/// vazias.
const RISING_VERSION: u8 = 6;

/// A versão de quem tem objeto mexido, e ninguém se levantando.
const OBJECTS_VERSION: u8 = 5;

/// A versão de quem tem porta mexida ou golpe contado, e nenhum objeto mexido.
const DOORS_VERSION: u8 = 4;

/// A versão de quem não tem nada da parte nova da 4: os bytes são os de antes dela.
const PLAIN_VERSION: u8 = 3;

/// O teto de peças no tabuleiro e no relógio: limita a memória do instantâneo lido (com as pausas do espelho, no
/// pior caso de um arquivo válido, uns 8 MB).
pub const MAX_PIECES: usize = 1024;

/// O menor tamanho de uma peça no arquivo: o número, x, y, o raio, a direção (dois números), de pé, o lado, a
/// FAH, o alcance, a altura, o apoio, o dono, os três passos e as chaves, um byte cada.
const PIECE_MIN: usize = 17;

/// O menor tamanho de uma ordem pendente no arquivo: o número da peça, o tipo, o alvo (ou a contagem do caminho)
/// e o passo, um byte cada.
const ORDER_MIN: usize = 4;

/// O menor tamanho de uma peça escondida no arquivo: o número e a marca, um byte cada.
const HIDDEN_MIN: usize = 2;

/// O menor tamanho de um aliado no arquivo: o número e as intenções, um byte cada.
const ALLY_MIN: usize = 2;

/// De quem é a peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    /// Do Mestre (os NPC e as criaturas).
    Master,
    /// De um jogador: o número do membro da mesa.
    Player(u32),
}

/// Uma peça no tabuleiro: o corpo que o Tick usa, a direção, o dono, os passos da ficha e as chaves da ordem de
/// declaração, que o Mestre dá ao pôr a peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// O centro, em cm.
    pub pos: Point,
    /// O raio da base, de 1 a `RADIUS_MAX`.
    pub radius: i32,
    /// Para onde a peça olha.
    pub facing: Dir,
    /// De pé (`false`: caída).
    pub standing: bool,
    /// O lado (peças do mesmo lado são aliadas).
    pub side: u32,
    /// A FAH (levantar acima da cabeça).
    pub overhead_lift: u32,
    /// O alcance do ataque, de borda a borda, de 0 a `REACH_MAX`.
    pub reach: i32,
    /// A altura do corpo, de 1 a `REACH_MAX`.
    pub height: i32,
    /// O apoio.
    pub support: Support,
    /// O dono.
    pub owner: Owner,
    /// Os passos da ficha, cada um de 0 a `REACH_MAX`.
    pub pace: Pace,
    /// As chaves da ordem de declaração; `None` para quem não tem.
    pub key: Option<DeclareKey>,
    /// O enxame: o raio do indivíduo, de 1 ao raio da base. `None` na peça comum. A peça
    /// passa por muro, porta e terreno, vê e é vista com ele, e não barra nem é barrada por outra peça.
    pub swarm: Option<i32>,
}

impl Piece {
    /// As medidas estão nos limites do instantâneo: o raio de 1 a `RADIUS_MAX`, o alcance de 0 a `REACH_MAX`, a
    /// altura de 1 a `REACH_MAX`, cada passo de 0 a `REACH_MAX` e o raio do indivíduo do enxame de 1 ao da base.
    pub fn is_valid(&self) -> bool {
        (1..=RADIUS_MAX).contains(&self.radius)
            && (0..=REACH_MAX).contains(&self.reach)
            && (1..=REACH_MAX).contains(&self.height)
            && [self.pace.movement_cm, self.pace.dash_cm, self.pace.run_cm]
                .iter()
                .all(|v| (0..=REACH_MAX).contains(v))
            && self.swarm.is_none_or(|r| (1..=self.radius).contains(&r))
    }

    /// O byte do "de pé" no hash e no instantâneo: 1 de pé, e mais 2 no enxame, que traz o raio do indivíduo logo
    /// depois. A peça comum grava os mesmos bytes de antes do enxame.
    fn stance(&self) -> u8 {
        u8::from(self.standing) + 2 * u8::from(self.swarm.is_some())
    }

    /// O raio com que a peça passa, vê e é vista: o do indivíduo no enxame, o da base nas outras.
    pub(crate) fn pass_radius(&self) -> i32 {
        self.swarm.unwrap_or(self.radius)
    }

    /// Se a peça `other` barra esta: a outra de pé, e nenhuma das duas é enxame.
    pub(crate) fn blocked_by(&self, other: &Self) -> bool {
        self.swarm.is_none() && other.body().solid()
    }

    /// O corpo da peça para o Tick.
    pub fn body(&self) -> Body {
        Body {
            pos: self.pos,
            radius: self.radius,
            side: self.side,
            standing: self.standing,
            overhead_lift: self.overhead_lift,
            reach: self.reach,
            height: self.height,
            support: self.support,
            swarm: self.swarm,
        }
    }

    fn write(&self, c: &mut Canonical) {
        let (dx, dy) = self.facing.components();
        c.i32(self.pos.x())
            .i32(self.pos.y())
            .i32(self.radius)
            .i32(dx)
            .i32(dy)
            .u8(self.stance());
        if let Some(r) = self.swarm {
            c.i32(r);
        }
        c.u32(self.side)
            .u32(self.overhead_lift)
            .i32(self.reach)
            .i32(self.height)
            .u8(support_byte(self.support));
        match self.owner {
            Owner::Master => c.u8(0),
            Owner::Player(m) => c.u8(1).u32(m),
        };
        c.i32(self.pace.movement_cm)
            .i32(self.pace.dash_cm)
            .i32(self.pace.run_cm);
        match self.key {
            None => c.u8(0),
            Some(k) => c
                .u8(1)
                .i32(k.initiative)
                .i32(k.wits)
                .i32(k.alertness)
                .i32(k.dexterity)
                .u8(k.roll),
        };
    }

    fn encode(&self, w: &mut Writer) {
        let (dx, dy) = self.facing.components();
        w.i(i64::from(self.pos.x()))
            .i(i64::from(self.pos.y()))
            .i(i64::from(self.radius))
            .i(i64::from(dx))
            .i(i64::from(dy))
            .byte(self.stance());
        if let Some(r) = self.swarm {
            w.i(i64::from(r));
        }
        w.u(u64::from(self.side))
            .u(u64::from(self.overhead_lift))
            .i(i64::from(self.reach))
            .i(i64::from(self.height))
            .byte(support_byte(self.support));
        match self.owner {
            Owner::Master => w.byte(0),
            Owner::Player(m) => w.byte(1).u(u64::from(m)),
        };
        w.i(i64::from(self.pace.movement_cm))
            .i(i64::from(self.pace.dash_cm))
            .i(i64::from(self.pace.run_cm));
        match self.key {
            None => w.byte(0),
            Some(k) => w
                .byte(1)
                .i(i64::from(k.initiative))
                .i(i64::from(k.wits))
                .i(i64::from(k.alertness))
                .i(i64::from(k.dexterity))
                .byte(k.roll),
        };
    }

    fn decode(r: &mut Reader<'_>) -> Result<Self, BoardError> {
        let within = |v: i32, lo: i32, hi: i32| {
            if (lo..=hi).contains(&v) {
                Ok(v)
            } else {
                Err(BoardError::Invalid)
            }
        };
        let pos = Point::new(r.i32()?, r.i32()?).map_err(|_| BoardError::Invalid)?;
        let radius = within(r.i32()?, 1, RADIUS_MAX)?;
        let (dx, dy) = (r.i32()?, r.i32()?);
        let facing = Dir::new(dx, dy).map_err(|_| BoardError::Invalid)?;
        // a direção vem reduzida: outro vetor da mesma direção daria outro arquivo para o mesmo estado
        if facing.components() != (dx, dy) {
            return Err(BoardError::Invalid);
        }
        let stance = r.byte()?;
        if stance > 3 {
            return Err(BoardError::Invalid);
        }
        let standing = stance % 2 == 1;
        let swarm = if stance >= 2 {
            Some(within(r.i32()?, 1, radius)?)
        } else {
            None
        };
        let side = r.u32()?;
        let overhead_lift = r.u32()?;
        let reach = within(r.i32()?, 0, REACH_MAX)?;
        let height = within(r.i32()?, 1, REACH_MAX)?;
        let support = match r.byte()? {
            0 => Support::Biped,
            1 => Support::Quadruped,
            2 => Support::Other,
            _ => return Err(BoardError::Invalid),
        };
        let owner = match r.byte()? {
            0 => Owner::Master,
            1 => Owner::Player(r.u32()?),
            _ => return Err(BoardError::Invalid),
        };
        let pace = Pace {
            movement_cm: within(r.i32()?, 0, REACH_MAX)?,
            dash_cm: within(r.i32()?, 0, REACH_MAX)?,
            run_cm: within(r.i32()?, 0, REACH_MAX)?,
        };
        let key = if flag(r)? {
            Some(DeclareKey {
                initiative: r.i32()?,
                wits: r.i32()?,
                alertness: r.i32()?,
                dexterity: r.i32()?,
                roll: r.byte()?,
            })
        } else {
            None
        };
        Ok(Self {
            pos,
            radius,
            facing,
            standing,
            side,
            overhead_lift,
            reach,
            height,
            support,
            owner,
            pace,
            key,
            swarm,
        })
    }
}

/// A ordem no hash ([`Board::write`]).
pub(crate) fn write_order(o: &Order, c: &mut Canonical) {
    match o {
        Order::GoTo { dest, speed, jump } => {
            c.u8(0)
                .i32(dest.x())
                .i32(dest.y())
                .i32(*speed)
                .u8(u8::from(*jump));
        }
        Order::GoAlong { path, speed, jump } => {
            c.u8(1).u32(u32::try_from(path.len()).unwrap_or(u32::MAX));
            for q in path {
                c.i32(q.x()).i32(q.y());
            }
            c.i32(*speed).u8(u8::from(*jump));
        }
        Order::Approach {
            target,
            speed,
            jump,
        } => {
            c.u8(2).u32(*target).i32(*speed).u8(u8::from(*jump));
        }
        Order::Follow { target, speed } => {
            c.u8(3).u32(*target).i32(*speed);
        }
        Order::Use {
            wall,
            what,
            path,
            speed,
        } => {
            c.u8(4)
                .u32(u32::try_from(*wall).unwrap_or(u32::MAX))
                .u8(what.byte())
                .u32(u32::try_from(path.len()).unwrap_or(u32::MAX));
            for q in path {
                c.i32(q.x()).i32(q.y());
            }
            c.i32(*speed);
        }
        Order::Climb { route, speed } => {
            let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
            c.u8(5).u32(count(route.len()));
            for way in route {
                let pairs: Vec<(i32, i32)> = match way {
                    Way::Floor(p) | Way::Ceiling(p) => {
                        c.u8(if matches!(way, Way::Floor(_)) { 0 } else { 2 });
                        p.iter().map(|q| (q.x(), q.y())).collect()
                    }
                    Way::Wall { wall, face, points } => {
                        c.u8(1).u32(count(*wall)).u8(u8::from(*face == Face::Right));
                        points.clone()
                    }
                };
                c.u32(count(pairs.len()));
                for (a, b) in pairs {
                    c.i32(a).i32(b);
                }
            }
            c.i32(*speed);
        }
    }
}

fn encode_path(path: &[Point], w: &mut Writer) {
    w.len(path.len());
    for q in path {
        w.i(i64::from(q.x())).i(i64::from(q.y()));
    }
}

/// A ordem no instantâneo: o tipo num byte e os campos na ordem do hash, em LEB128.
fn encode_order(o: &Order, w: &mut Writer) {
    match o {
        Order::GoTo { dest, speed, jump } => {
            w.byte(0)
                .i(i64::from(dest.x()))
                .i(i64::from(dest.y()))
                .i(i64::from(*speed))
                .byte(u8::from(*jump));
        }
        Order::GoAlong { path, speed, jump } => {
            w.byte(1);
            encode_path(path, w);
            w.i(i64::from(*speed)).byte(u8::from(*jump));
        }
        Order::Approach {
            target,
            speed,
            jump,
        } => {
            w.byte(2)
                .u(u64::from(*target))
                .i(i64::from(*speed))
                .byte(u8::from(*jump));
        }
        Order::Follow { target, speed } => {
            w.byte(3).u(u64::from(*target)).i(i64::from(*speed));
        }
        Order::Use {
            wall,
            what,
            path,
            speed,
        } => {
            w.byte(4).len(*wall).byte(what.byte());
            encode_path(path, w);
            w.i(i64::from(*speed));
        }
        Order::Climb { route, speed } => {
            w.byte(5).len(route.len());
            for way in route {
                match way {
                    Way::Floor(path) => encode_path(path, w.byte(0)),
                    Way::Ceiling(path) => encode_path(path, w.byte(2)),
                    Way::Wall { wall, face, points } => {
                        w.byte(1)
                            .len(*wall)
                            .byte(u8::from(*face == Face::Right))
                            .len(points.len());
                        for (s, z) in points {
                            w.i(i64::from(*s)).i(i64::from(*z));
                        }
                    }
                }
            }
            w.i(i64::from(*speed));
        }
    }
}

fn decode_order(r: &mut Reader<'_>) -> Result<Order, BoardError> {
    let point = |r: &mut Reader<'_>| -> Result<Point, BoardError> {
        Point::new(r.i32()?, r.i32()?).map_err(|_| BoardError::Invalid)
    };
    let points = |r: &mut Reader<'_>| -> Result<Vec<Point>, BoardError> {
        let n = len_max(r, 2, ROUTE_MAX)?;
        (0..n).map(|_| point(r)).collect()
    };
    Ok(match r.byte()? {
        0 => Order::GoTo {
            dest: point(r)?,
            speed: r.i32()?,
            jump: flag(r)?,
        },
        1 => Order::GoAlong {
            path: points(r)?,
            speed: r.i32()?,
            jump: flag(r)?,
        },
        2 => Order::Approach {
            target: r.u32()?,
            speed: r.i32()?,
            jump: flag(r)?,
        },
        3 => Order::Follow {
            target: r.u32()?,
            speed: r.i32()?,
        },
        4 => Order::Use {
            wall: usize::try_from(r.u()?).map_err(|_| BoardError::Overflow)?,
            what: DoorUse::from_byte(r.byte()?).ok_or(BoardError::Invalid)?,
            path: points(r)?,
            speed: r.i32()?,
        },
        5 => {
            let n = len_max(r, 4, ROUTE_MAX)?;
            let way = |r: &mut Reader<'_>| {
                Ok(match r.byte()? {
                    0 => Way::Floor(points(r)?),
                    1 => Way::Wall {
                        wall: usize::try_from(r.u()?).map_err(|_| BoardError::Overflow)?,
                        face: if flag(r)? { Face::Right } else { Face::Left },
                        points: {
                            let n = len_max(r, 2, ROUTE_MAX)?;
                            let pair = |_| Ok((r.i32()?, r.i32()?));
                            (0..n).map(pair).collect::<Result<_, BoardError>>()?
                        },
                    },
                    2 => Way::Ceiling(points(r)?),
                    _ => return Err(BoardError::Invalid),
                })
            };
            Order::Climb {
                route: (0..n).map(|_| way(r)).collect::<Result<_, _>>()?,
                speed: r.i32()?,
            }
        }
        _ => return Err(BoardError::Invalid),
    })
}

fn support_byte(s: Support) -> u8 {
    match s {
        Support::Biped => 0,
        Support::Quadruped => 1,
        Support::Other => 2,
    }
}

/// O estado de um combate: o mapa (pelo hash), o último evento aplicado, o relógio, as portas e as peças.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    map: u64,
    seq: u64,
    clock: Clock,
    doors: Doors,
    pieces: ById<Piece>,
    orders: ById<Order>,
    hidden: ById<bool>,
    allies: ById<bool>,
    /// Quantos golpes cada peça já deu em porta neste Tick. Não é do [`PieceState`]: desfazer só na peça não mexe nele.
    struck: ById<u32>,
    objects: Objects,
    /// A Vida e as condições, fora do corpo que o Tick lê. Só de quem tem alguma.
    vitals: ById<Vitals>,
    /// O grupo vê a Vida das peças do Mestre.
    foes_shown: bool,
    /// Quem escala, e em que se apoia. Só as peças que escalam.
    climbers: ById<Climber>,
}

/// Por que o instantâneo foi recusado. Qualquer recusa leva ao mesmo caminho: o estado se refaz pelos eventos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoardError {
    /// Maior que 4 MiB.
    TooBig,
    /// Não começa com `CGB`.
    Magic,
    /// Outra versão do formato.
    Version(u8),
    /// Acabou no meio.
    Truncated,
    /// Número que não cabe no campo.
    Overflow,
    /// LEB128 com byte sobrando.
    NotMinimal,
    /// Contagem maior que os bytes que restam.
    Count,
    /// Mais peças que `MAX_PIECES`, ou mais portas que `MAX_OPENINGS`.
    TooMany,
    /// Sobrou algo no fim.
    Trailing,
    /// Peça ou porta repetida ou fora de ordem.
    Order,
    /// Valor que não existe (escolha fora da lista, régua inválida, medida fora do limite, peça do relógio que
    /// não está no tabuleiro).
    Invalid,
    /// O instantâneo é de outro mapa, ou as portas não são as do mapa.
    MapMismatch,
}

impl fmt::Display for BoardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooBig => write!(f, "o instantâneo passa de {MAX_BYTES} bytes"),
            Self::Magic => f.write_str("o instantâneo não começa com CGB"),
            Self::Version(v) => {
                write!(
                    f,
                    "o instantâneo é da versão {v}, e este lê da 1 à {VERSION}"
                )
            }
            Self::Truncated => f.write_str("o instantâneo acaba no meio"),
            Self::Overflow => f.write_str("um número do instantâneo não cabe no campo"),
            Self::NotMinimal => f.write_str("um número do instantâneo tem byte sobrando"),
            Self::Count => f.write_str("uma contagem do instantâneo passa dos bytes que restam"),
            Self::TooMany => f.write_str("o instantâneo tem peças ou portas demais"),
            Self::Trailing => f.write_str("sobram bytes no fim do instantâneo"),
            Self::Order => f.write_str("peças ou portas repetidas ou fora de ordem no instantâneo"),
            Self::Invalid => f.write_str("um valor do instantâneo não existe"),
            Self::MapMismatch => f.write_str("o instantâneo é de outro mapa"),
        }
    }
}

impl std::error::Error for BoardError {}

impl From<CodecError> for BoardError {
    fn from(e: CodecError) -> Self {
        match e {
            CodecError::Truncated => Self::Truncated,
            CodecError::Overflow => Self::Overflow,
            CodecError::NotMinimal => Self::NotMinimal,
            CodecError::Count => Self::Count,
        }
    }
}

/// Um byte que só pode valer 0 ou 1.
pub(crate) fn flag(r: &mut Reader<'_>) -> Result<bool, BoardError> {
    match r.byte()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(BoardError::Invalid),
    }
}

/// Uma lista de peças com um sinal cada (as escondidas, os aliados): a contagem e, em ordem estrita de número, o
/// número e o sinal num byte.
fn flags(r: &mut Reader<'_>, min: usize) -> Result<ById<bool>, BoardError> {
    let n = len_max(r, min, MAX_PIECES)?;
    let mut out = ById::new();
    let mut last: Option<u32> = None;
    for _ in 0..n {
        let id = r.u32()?;
        if last.is_some_and(|l| l >= id) {
            return Err(BoardError::Order);
        }
        last = Some(id);
        out.insert(id, flag(r)?);
    }
    Ok(out)
}

/// Uma contagem de itens de ao menos `min` bytes cada ([`Reader::len`]), com o teto de `max` itens.
pub(crate) fn len_max(r: &mut Reader<'_>, min: usize, max: usize) -> Result<usize, BoardError> {
    let n = r.len(min)?;
    if n > max {
        return Err(BoardError::TooMany);
    }
    Ok(n)
}

impl Board {
    /// O combate novo no mapa: o relógio no Tick 1 no sistema dado, as portas nos estados iniciais, sem peças e
    /// sem nenhum evento (`seq` 0).
    pub fn new(map: &Map, mode: Mode) -> Self {
        Self {
            map: Self::map_hash(map),
            seq: 0,
            clock: Clock::new(mode),
            doors: Doors::new(map),
            pieces: ById::new(),
            orders: ById::new(),
            hidden: ById::new(),
            allies: ById::new(),
            struck: ById::new(),
            objects: Objects::default(),
            vitals: ById::new(),
            foes_shown: false,
            climbers: ById::new(),
        }
    }

    /// O estado montado pelas partes, para refazer pelos eventos e para os testes, sem ordens pendentes. As peças
    /// do relógio têm de estar no tabuleiro.
    pub fn from_parts(
        map: u64,
        seq: u64,
        clock: Clock,
        doors: Doors,
        pieces: ById<Piece>,
    ) -> Result<Self, BoardError> {
        let b = Self {
            map,
            seq,
            clock,
            doors,
            pieces,
            orders: ById::new(),
            hidden: ById::new(),
            allies: ById::new(),
            struck: ById::new(),
            objects: Objects::default(),
            vitals: ById::new(),
            foes_shown: false,
            climbers: ById::new(),
        };
        b.check()?;
        Ok(b)
    }

    /// O XXH64 do `Map::to_json` do Mestre: o mapa a que o estado se refere.
    pub fn map_hash(map: &Map) -> u64 {
        hash_bytes(map.to_json().as_bytes())
    }

    /// O hash do mapa do estado.
    pub fn map(&self) -> u64 {
        self.map
    }

    /// O número do último evento aplicado (0 antes do primeiro).
    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// O relógio.
    pub fn clock(&self) -> &Clock {
        &self.clock
    }

    /// As portas.
    pub fn doors(&self) -> &Doors {
        &self.doors
    }

    /// As peças, em ordem de número.
    pub fn pieces(&self) -> &ById<Piece> {
        &self.pieces
    }

    /// O espaço que cada enxame ocupa agora, em ordem: o número dele e as peças cuja base a dele invade, de pé ou
    /// caídas, outros enxames inclusive. É só a medida: encostar não conta, e ela não olha muro nem quem vê quem.
    pub fn swarms_over(&self) -> Vec<(u32, Vec<u32>)> {
        let shape = |p: &Piece| Shape::circle(p.pos, p.radius).ok();
        let under = |id: u32, me: Option<Shape>| {
            let over = |q: &Piece| matches!((me, shape(q)), (Some(a), Some(b)) if a.overlaps(b));
            let others = self.pieces.iter().filter(|&(&q, _)| q != id);
            others.filter(|(_, q)| over(q)).map(|(&q, _)| q).collect()
        };
        let swarms = self.pieces.iter().filter(|(_, p)| p.swarm.is_some());
        swarms.map(|(&id, p)| (id, under(id, shape(p)))).collect()
    }

    /// As ordens do Tick que ainda não fechou (ADR 0017, fatia 3), pela peça.
    pub fn orders(&self) -> &ById<Order> {
        &self.orders
    }

    /// As peças escondidas dos jogadores (ADR 0018, fatia d2), cada uma com a marca: `true` se, ao esconder, a peça
    /// que o grupo via deixou a marca "visto por último".
    pub fn hidden(&self) -> &ById<bool> {
        &self.hidden
    }

    /// Os NPC aliados (ADR 0018, fatia d3), cada um com `mostra_intencoes`: `true` se o grupo vê as intenções dele (o
    /// tempo, a ordem, o alcance e os passos) quando ele está à vista.
    pub fn allies(&self) -> &ById<bool> {
        &self.allies
    }

    /// A Vida e as condições das peças que têm alguma (ADR 0021).
    pub fn vitals(&self) -> &ById<Vitals> {
        &self.vitals
    }

    /// O grupo vê a Vida das peças do Mestre, também a das aliadas (ADR 0021, item 6). Nasce desligado, e vale para todas.
    pub fn shows_foes(&self) -> bool {
        self.foes_shown
    }

    /// As peças que escalam, com o apoio das que estão fora do chão (ADR 0024). Só do servidor e do Mestre.
    pub fn climbers(&self) -> &ById<Climber> {
        &self.climbers
    }

    /// Só da versão 7 do instantâneo em diante se guarda.
    fn has_vitals(&self) -> bool {
        self.foes_shown || !self.vitals.is_empty()
    }

    /// As peças do relógio estão no tabuleiro, cada ordem pendente é de uma peça do relógio e vale
    /// ([`intent::order_fits`]), cada escondida e cada aliado é uma peça do Mestre no tabuleiro, e a Vida e as condições valem.
    fn check(&self) -> Result<(), BoardError> {
        let orders_ok = self.orders.iter().all(|(&id, o)| {
            let climbs = !matches!(o, Order::Climb { .. }) || self.climbers.contains(id);
            climbs && self.clock.phase(id).is_some() && intent::order_fits(id, o, &self.pieces)
        });
        // a porta da ordem de usar e a da ação em curso são do mapa
        let used = self.orders.iter().filter_map(|(_, o)| match o {
            Order::Use { wall, .. } => Some(*wall),
            _ => None,
        });
        let mut walls = used.chain(self.clock.at_doors().map(|d| d.1));
        let doors_ok = walls.all(|w| self.doors.get(w).is_some());
        let master = |(&id, _): (&u32, &bool)| {
            self.pieces
                .get(id)
                .is_some_and(|p| p.owner == Owner::Master)
        };
        let hidden_ok = self.hidden.iter().all(master) && self.allies.iter().all(master);
        // o golpe contado é de uma peça do tabuleiro. Ela pode já não estar na luta: desfazer só nela até antes de entrar não
        // devolve o golpe, e o refazer tem de o achar contado
        let struck_ok = |(&id, &n): (&u32, &u32)| n > 0 && self.pieces.contains(id);
        // quem ainda se levanta está no chão
        let on_the_floor = |id: u32| {
            let p = self.pieces.get(id);
            !prone::is_rising(self, id) || p.is_some_and(|p| !p.standing)
        };
        if orders_ok
            && self.clock.piece_ids().all(on_the_floor)
            && self.struck.iter().all(struck_ok)
            && doors_ok
            && hidden_ok
            && vitals::check(self)
            && holds::check(self)
            && self.clock.piece_ids().all(|id| self.pieces.contains(id))
        {
            Ok(())
        } else {
            Err(BoardError::Invalid)
        }
    }

    /// Os objetos que não estão como o mapa os pôs.
    pub fn objects(&self) -> &Objects {
        &self.objects
    }

    /// Os objetos, para quem monta um estado (os testes e o `apply`).
    pub fn objects_mut(&mut self) -> &mut Objects {
        &mut self.objects
    }

    /// O estado no hash: o mapa (`u64`), o `seq` (`u64`), o relógio (`Clock::write`), as portas (`Doors::write`)
    /// e as peças (a contagem em `u32` e, peça a peça em ordem de número, o número em `u32`, x, y, o raio e a
    /// direção em `i32`, de pé em `u8` (e mais 2 no enxame, com o raio do indivíduo em `i32` logo depois), o lado e a FAH em `u32`, o alcance e a altura em `i32`, o apoio em `u8`
    /// (bípede 0, quadrúpede 1, outro 2), o dono (`u8` 0 do Mestre, ou 1 e o membro em `u32`), os três passos em
    /// `i32` e as chaves (`u8` 0, ou 1, as quatro em `i32` e o 1d6 em `u8`)), e as ordens pendentes (a contagem em
    /// `u32` e, por ordem em ordem de número, a peça em `u32` e a ordem: o tipo em `u8` (0 ir a um ponto, 1 ir pelo
    /// caminho, 2 ir de encontro, 3 seguir, 4 usar a porta, 5 ir por trechos), o destino (x, y em `i32`), o caminho (a contagem em `u32` e
    /// os pontos), o alvo (`u32`) ou o muro (`u32`), o que se faz (`u8`) e o caminho, o passo em `i32` e, menos no seguir
    /// e no usar, o salto em `u8`). Com peça escondida, segue o marcador
    /// 2 em `u8`, a contagem em `u32` e, por escondida em ordem de número, a peça em `u32` e a marca em `u8`; sem
    /// nenhuma, nada segue, e o hash é o mesmo de antes da fatia d2. Com aliado, segue o marcador 3 em `u8`, a
    /// contagem em `u32` e, por aliado em ordem de número, a peça em `u32` e as intenções em `u8`; sem nenhum, nada
    /// segue. Com porta fora de como o mapa a fez, o marcador 4 em `u8` e a lista delas (`Doors::write_changed`). Com golpe dado
    /// em porta neste Tick, o marcador 5 em `u8`, a contagem em `u32` e, por peça em ordem de número, ela e os golpes em
    /// `u32`. Com objeto mexido, o marcador 6 em `u8`, o tamanho em `u32` e os bytes deles no instantâneo. Com Vida, condição ou
    /// a Vida dos inimigos à vista, o marcador 7, e com quem escala, o 8, do mesmo jeito. Só para o Mestre, a função e os testes (ADR
    /// 0017, item 7).
    pub fn write(&self, c: &mut Canonical) {
        c.u64(self.map).u64(self.seq);
        self.clock.write(c);
        self.doors.write(c);
        c.u32(u32::try_from(self.pieces.len()).unwrap_or(u32::MAX));
        for (id, p) in self.pieces.iter() {
            c.u32(*id);
            p.write(c);
        }
        c.u32(u32::try_from(self.orders.len()).unwrap_or(u32::MAX));
        for (id, o) in self.orders.iter() {
            c.u32(*id);
            write_order(o, c);
        }
        if !self.hidden.is_empty() {
            c.u8(2)
                .u32(u32::try_from(self.hidden.len()).unwrap_or(u32::MAX));
            for (id, mark) in self.hidden.iter() {
                c.u32(*id).u8(u8::from(*mark));
            }
        }
        if !self.allies.is_empty() {
            c.u8(3)
                .u32(u32::try_from(self.allies.len()).unwrap_or(u32::MAX));
            for (id, shows_intents) in self.allies.iter() {
                c.u32(*id).u8(u8::from(*shows_intents));
            }
        }
        if self.doors.any_changed() {
            c.u8(4);
            self.doors.write_changed(c);
        }
        if !self.struck.is_empty() {
            c.u8(5)
                .u32(u32::try_from(self.struck.len()).unwrap_or(u32::MAX));
            for (id, blows) in self.struck.iter() {
                c.u32(*id).u32(*blows);
            }
        }
        if !self.objects.is_empty() {
            c.u8(6);
            self.objects.write(c);
        }
        if self.has_vitals() {
            c.u8(7);
            vitals::write(self, c);
        }
        if !self.climbers.is_empty() {
            c.u8(8);
            holds::write(self, c);
        }
    }

    /// Se há algo que só a versão 4 do instantâneo guarda.
    fn is_plain_no_more(&self) -> bool {
        self.doors.any_changed() || !self.struck.is_empty()
    }

    /// O XXH64 do estado ([`Board::write`]).
    pub fn hash(&self) -> u64 {
        let mut c = Canonical::new();
        self.write(&mut c);
        c.hash()
    }

    /// O instantâneo. Recusa só o que passaria de 4 MiB: o escritor nunca grava o que não se lê de volta.
    pub fn encode(&self) -> Result<Vec<u8>, BoardError> {
        let mut w = Writer(Vec::new());
        w.0.extend_from_slice(MAGIC);
        let rising = self.clock.has_risers();
        let climbing = !self.climbers.is_empty();
        let alive = climbing || self.has_vitals();
        let furniture = alive || rising || !self.objects.is_empty();
        let changed = furniture || self.is_plain_no_more();
        w.0.push(match () {
            () if climbing => VERSION,
            () if alive => VITALS_VERSION,
            () if rising => RISING_VERSION,
            () if furniture => OBJECTS_VERSION,
            () if changed => DOORS_VERSION,
            () => PLAIN_VERSION,
        });
        w.0.extend_from_slice(&self.map.to_le_bytes());
        w.u(self.seq);
        self.clock.encode(&mut w);
        self.doors.encode(&mut w);
        w.len(self.pieces.len());
        for (id, p) in self.pieces.iter() {
            w.u(u64::from(*id));
            p.encode(&mut w);
        }
        w.len(self.orders.len());
        for (id, o) in self.orders.iter() {
            w.u(u64::from(*id));
            encode_order(o, &mut w);
        }
        w.len(self.hidden.len());
        for (id, mark) in self.hidden.iter() {
            w.u(u64::from(*id)).byte(u8::from(*mark));
        }
        w.len(self.allies.len());
        for (id, shows_intents) in self.allies.iter() {
            w.u(u64::from(*id)).byte(u8::from(*shows_intents));
        }
        if changed {
            self.doors.encode_changed(&mut w);
            w.len(self.struck.len());
            for (id, blows) in self.struck.iter() {
                w.u(u64::from(*id)).u(u64::from(*blows));
            }
        }
        if furniture {
            self.objects.encode(&mut w);
        }
        if alive {
            vitals::encode(self, &mut w);
        }
        if climbing {
            holds::encode(self, &mut w);
        }
        if w.0.len() > MAX_BYTES {
            return Err(BoardError::TooBig);
        }
        Ok(w.0)
    }

    /// Lê o instantâneo, sem conferir de que mapa ele é (para isso, [`Board::read`]).
    pub fn decode(bytes: &[u8]) -> Result<Self, BoardError> {
        if bytes.len() > MAX_BYTES {
            return Err(BoardError::TooBig);
        }
        let mut r = Reader { bytes, at: 0 };
        let mut magic = [0_u8; 3];
        for m in &mut magic {
            *m = r.byte().map_err(|_| BoardError::Magic)?;
        }
        if &magic != MAGIC {
            return Err(BoardError::Magic);
        }
        let version = r.byte()?;
        if !(1..=VERSION).contains(&version) {
            return Err(BoardError::Version(version));
        }
        let mut map = [0_u8; 8];
        for b in &mut map {
            *b = r.byte()?;
        }
        let seq = r.u()?;
        let clock = Clock::decode(&mut r)?;
        let mut doors = Doors::decode(&mut r)?;
        let n = len_max(&mut r, PIECE_MIN, MAX_PIECES)?;
        let mut pieces = ById::new();
        let mut last: Option<u32> = None;
        for _ in 0..n {
            let id = r.u32()?;
            if last.is_some_and(|l| l >= id) {
                return Err(BoardError::Order);
            }
            last = Some(id);
            pieces.insert(id, Piece::decode(&mut r)?);
        }
        let n = len_max(&mut r, ORDER_MIN, MAX_PIECES)?;
        let mut orders = ById::new();
        let mut last: Option<u32> = None;
        for _ in 0..n {
            let id = r.u32()?;
            if last.is_some_and(|l| l >= id) {
                return Err(BoardError::Order);
            }
            last = Some(id);
            orders.insert(id, decode_order(&mut r)?);
        }
        let hidden = if version >= 2 {
            flags(&mut r, HIDDEN_MIN)?
        } else {
            ById::new()
        };
        let allies = if version >= 3 {
            flags(&mut r, ALLY_MIN)?
        } else {
            ById::new()
        };
        let mut struck = ById::new();
        if version >= 4 {
            doors.decode_changed(&mut r)?;
            let n = len_max(&mut r, 2, MAX_PIECES)?;
            let mut last: Option<u32> = None;
            for _ in 0..n {
                let (id, blows) = (r.u32()?, r.u32()?);
                if last.is_some_and(|l| l >= id) {
                    return Err(BoardError::Order);
                }
                last = Some(id);
                struck.insert(id, blows);
            }
            // sem nada da parte nova, o estado se grava na versão de antes
            if version == DOORS_VERSION && struck.is_empty() && !doors.any_changed() {
                return Err(BoardError::Invalid);
            }
        }
        let mut objects = Objects::default();
        if version >= OBJECTS_VERSION {
            objects = Objects::decode(&mut r)?;
            if version == OBJECTS_VERSION && objects.is_empty() {
                return Err(BoardError::Invalid);
            }
        }
        let (vitals, foes_shown) = if version >= VITALS_VERSION {
            vitals::decode(&mut r)?
        } else {
            (ById::new(), false)
        };
        let climbers = if version == VERSION {
            holds::decode(&mut r)?
        } else {
            ById::new()
        };
        if r.at != bytes.len() {
            return Err(BoardError::Trailing);
        }
        // quem se levanta só vai da versão 6 em diante. A 6 só existe para isso, a 7, para a Vida e as
        // condições, e a 8, para quem escala
        let fits = match version {
            VERSION => !climbers.is_empty(),
            VITALS_VERSION => foes_shown || !vitals.is_empty(),
            RISING_VERSION => clock.has_risers(),
            _ => !clock.has_risers(),
        };
        if !fits {
            return Err(BoardError::Invalid);
        }
        let b = Self {
            map: u64::from_le_bytes(map),
            seq,
            clock,
            doors,
            pieces,
            orders,
            hidden,
            allies,
            struck,
            objects,
            vitals,
            foes_shown,
            climbers,
        };
        b.check()?;
        Ok(b)
    }

    /// Lê o instantâneo do combate no mapa dado: o arquivo ([`Board::decode`]), o hash do mapa e as portas, que
    /// têm de ser as do mapa (os mesmos muros, revelada só a secreta). Senão, `MapMismatch`.
    pub fn read(bytes: &[u8], map: &Map) -> Result<Self, BoardError> {
        let b = Self::decode(bytes)?;
        if b.map != Self::map_hash(map) || !b.doors.fits(map) || !b.objects.fits(map) {
            return Err(BoardError::MapMismatch);
        }
        // a ordem de usar e a ação numa porta servem ao mapa e à peça, como no `apply`
        let used = b.orders.iter().filter_map(|(&id, o)| match o {
            Order::Use { wall, what, .. } => Some((id, *wall, *what)),
            _ => None,
        });
        let mut doors = used.chain(b.clock.at_doors());
        let fits = doors.all(|(id, wall, what)| intent::may_use(&b, map, id, (wall, what)));
        drop(doors);
        // e o apoio de quem está fora do chão é do mapa, e bate com o `pos`
        if fits && holds::fits(&b, map) {
            Ok(b)
        } else {
            Err(BoardError::Invalid)
        }
    }
}
