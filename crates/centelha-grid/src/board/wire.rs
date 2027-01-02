//! O JSON da mesa (ADR 0017, fatia 4): o evento e a intenção em texto, e as chamadas que a função do servidor
//! usa ([`new_combat`], [`intent`], [`undo`] e [`undo_by_intent`], [`replay`] e [`apply`]), e a vista de uma audiência
//! em texto (ADR 0018: [`view_to_json`], [`view_from_json`], [`view_hash_text`] e a chamada [`view`]).
//!
//! A leitura é estrita: campo a mais, campo faltando, campo repetido, tipo desconhecido, versão diferente de 1,
//! número com fração ou expoente, número fora da faixa do campo ou acima de 2^53 − 1 em módulo (o maior inteiro
//! que o `JSON.parse` lê sem perder), e texto acima do teto ([`MAX_JSON_BYTES`] por evento ou intenção,
//! [`MAX_LOG_BYTES`] e [`MAX_LOG_EVENTS`] na lista do histórico) dão [`WireError`].
//!
//! As grafias que a versão 1 lê, para sempre (o `jsonb` do Postgres reordena, espaça e devolve os escapes curtos):
//! - aceita os campos em qualquer ordem, o espaço em branco entre os tokens e o escape só onde ele é preciso:
//!   `\"`, `\\` e os de controle, nas formas curtas (`\n`, `\t`, `\r`, `\b`, `\f`) e em `\u00XX`;
//! - recusa o `-0`, o BOM, o `\u` de caractere que não precisa de escape (como `\u0074`) e o `\/`
//!   (`WireError::Syntax`).
//!
//! A escrita é canônica: os campos na ordem do formato, sem espaço, os números em decimal e o texto com o escape
//! mínimo. O mesmo evento dá sempre os mesmos bytes, e um evento lido e escrito de novo dá o texto lido, se ele
//! já estava na forma canônica.
//!
//! O instantâneo e o hash que as chamadas devolvem são só do Mestre e do servidor (ADR 0017, item 7): o
//! instantâneo traz as portas secretas, e o hash muda quando o Mestre abre uma secreta longe da vista. Ao jogador
//! vai a vista (ADR 0018), com o número da peça da audiência pela chave do combate (`super::number`), e só
//! depois da fatia d inteira.

mod floor;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::batch::{
    Change, ViewBatch, apply_batch as apply_view_batch, canonical, filter_with as filter_view,
};
use super::climbs::drawn_fits;
use super::falls::{Fall, HEIGHT_MAX};
use super::number::{Key, renumber_batch, renumber_intent, renumber_view, to_audience, to_engine};
use super::objects::{Arranged, Kept, KnownObject};
use super::view::{
    Audience, KnownDoor, LastSeen, Memory, Own, SeenHold, SeenPiece, SeenVitals, VIEW_VERSION,
    View, project_with,
};
use super::vitals::{CONDITIONS_MAX, is_condition_id};
use super::{
    ApplyError, Board, BoardError, Bump, Climber, Climbing, ConditionMark, DoorBlow, EVENT_VERSION,
    Entering, Event, EventKind, Face, Going, Hold, HpGesture, Intent, Leg, MAX_PIECES, On, Owner,
    PIECE_LOG_BYTES_MAX, Piece, PieceState, ROUTE_MAX, Refusal, Rested, Rise, Role, TICK_END,
    TICK_PATH_POINTS_MAX, TICK_PATHS_MAX, Through, TickMore, Vitals,
};
use crate::climb::Way;
use crate::clock::{
    Action, ActionKind, ById, ClockEvent, ClockRefusal, DeclareKey, Entry, Mode, MoveRefusal,
    OffBeat, Pace, PieceClock, Running,
};
use crate::door::{Condition, DoorAction, DoorRefusal, DoorUse, Hurt, Weapon, Wear};
use crate::geometry::{COORD_MAX, Dir, Point};
use crate::ground::{JumpDown, Support};
use crate::json::{self, Json, JsonError};
use crate::map::{
    DoorMake, DoorState, MAX_OBJECTS, MAX_OPENINGS, Map, Material, Object, ObjectKind, Pose,
    Toughness,
};
use crate::tick::Order;
use crate::timing::TimingPhase;
use crate::wounds::{Harm, Wounds};

/// O maior texto de um evento ou de uma intenção, em bytes. O pior caso do formato é o `tick` com 1.024 peças, todas
/// andando e saltando, e os `caminhos` de 256 delas, medido no teste `the_largest_fits` com os espaços do `jsonb`. O que passar
/// disso, a intenção recusa antes de mudar o estado (`evento_grande`): gravado, não se leria mais.
pub const MAX_JSON_BYTES: usize = 256 * 1024;

/// O máximo de eventos na lista do histórico do desfazer e do refazer.
pub const MAX_LOG_EVENTS: usize = 100_000;

/// O maior texto da lista do histórico, em bytes. Cabem três Ticks no pior caso (uma ordem por peça, 1.024 com o
/// caminho de 256 pontos, e o `tick` cheio, medido no teste `the_worst_cases`).
pub const MAX_LOG_BYTES: usize = 16 * 1024 * 1024;

/// O maior texto de uma vista lida, em bytes: o do instantâneo. O pior caso das peças, 1.024 do grupo, fica perto de
/// 256 KiB (medido no teste `the_view_worst_case`); o resto é para as portas e as marcas.
pub const MAX_VIEW_BYTES: usize = 4 * 1024 * 1024;

/// O maior inteiro que entra ou sai do JSON, em módulo: 2^53 − 1, o maior que o `JSON.parse` lê sem perder.
pub const MAX_SAFE: u64 = (1 << 53) - 1;

/// O que está errado no JSON da mesa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    /// O texto não é JSON, ou tem algo depois do fim; `at` é o byte em que a leitura parou.
    Syntax {
        /// O byte.
        at: u32,
    },
    /// Acima do teto do texto.
    TooLarge,
    /// Mais de 16 níveis de aninhamento.
    TooDeep,
    /// Número com fração ou expoente.
    NotInteger,
    /// A mesma chave duas vezes no mesmo objeto.
    DuplicateField,
    /// Mais de 16 chaves num objeto.
    TooManyFields,
    /// Uma chave que o formato não tem, no objeto dado.
    UnknownField(&'static str),
    /// Falta a chave dada.
    MissingField(&'static str),
    /// O valor do campo dado não é do tipo que ele pede.
    WrongType(&'static str),
    /// O número do campo dado está fora da faixa dele.
    OutOfRange(&'static str),
    /// O valor do campo dado não existe no formato (a palavra desconhecida, a direção que não está reduzida, a
    /// régua inválida, o sinal de ataque fora do ataque).
    BadValue(&'static str),
    /// O `v` não é 1.
    Version,
    /// A lista do histórico passa de [`MAX_LOG_EVENTS`].
    TooManyEvents,
    /// Na escrita, um número passaria de [`MAX_SAFE`].
    Unsafe,
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { at } => write!(f, "JSON malformado no byte {at}"),
            Self::TooLarge => f.write_str("texto grande demais"),
            Self::TooDeep => f.write_str("aninhamento fundo demais"),
            Self::NotInteger => f.write_str("número que não é inteiro"),
            Self::DuplicateField => f.write_str("campo repetido"),
            Self::TooManyFields => f.write_str("campos demais num objeto"),
            Self::UnknownField(within) => write!(f, "campo desconhecido em {within}"),
            Self::MissingField(key) => write!(f, "falta o campo {key}"),
            Self::WrongType(key) => write!(f, "tipo errado em {key}"),
            Self::OutOfRange(key) => write!(f, "número fora da faixa em {key}"),
            Self::BadValue(key) => write!(f, "valor desconhecido em {key}"),
            Self::Version => f.write_str("versão do formato desconhecida"),
            Self::TooManyEvents => write!(f, "o histórico passa de {MAX_LOG_EVENTS} eventos"),
            Self::Unsafe => f.write_str("um número passa do maior inteiro seguro do JavaScript"),
        }
    }
}

impl std::error::Error for WireError {}

impl From<JsonError> for WireError {
    fn from(e: JsonError) -> Self {
        match e {
            JsonError::Syntax { at } => Self::Syntax { at },
            JsonError::TooLarge => Self::TooLarge,
            JsonError::TooDeep => Self::TooDeep,
            JsonError::NotInteger => Self::NotInteger,
            JsonError::OutOfRange => Self::OutOfRange("número"),
            JsonError::DuplicateField => Self::DuplicateField,
            JsonError::TooManyFields => Self::TooManyFields,
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// As palavras do formato

const SUPPORTS: [&str; 3] = ["bipede", "quadrupede", "outro"];
const HOLDS: [&str; 2] = ["parede", "teto"];
const WAYS: [&str; 3] = ["chao", "parede", "teto"];
const FACES: [&str; 2] = ["esquerda", "direita"];
const DOOR_STATES: [&str; 2] = ["aberta", "fechada"];
const DOOR_WEAR: [&str; 2] = ["danificada", "quebrada"];
const DOOR_ACTIONS: [&str; 6] = [
    "abrir",
    "fechar",
    "revelar",
    "passar",
    "trancar",
    "destrancar",
];
/// As classes de arma no golpe em porta, na ordem do [`Weapon::ALL`].
const WEAPONS: [&str; 4] = ["machado", "impacto", "outra", "projetil"];
const ACTION_KINDS: [&str; 6] = ["ataque", "corrida", "salto", "porta", "outra", "levantar"];
/// Quem se levantou e quem não achou lugar, cada um na sua lista: a chave e se ficou de pé.
const RISEN: [(&str, bool); 2] = [("levantaram", true), ("sem_lugar", false)];
/// Como a peça se levanta.
const RISES: [&str; 3] = ["acao", "fora_de_hora", "agora"];
/// O que uma peça faz com a porta na luta, na ordem do [`DoorUse::ALL`].
const DOOR_USES: [&str; 7] = [
    "abrir",
    "fechar",
    "fechar_depressa",
    "passar",
    "trancar",
    "destrancar",
    "forcar",
];
/// As marcas de dano, na ordem do [`HARM_KINDS`].
const HARMS: [&str; 3] = ["nao_letal", "letal", "agravado"];
const HARM_KINDS: [Harm; 3] = [Harm::Nonlethal, Harm::Lethal, Harm::Aggravated];
/// O ajuste da Vida, no `gesto` do evento.
const ADJUSTED: &str = "ajustar";
/// O que houve com quem ia passar por uma janela, na ordem do [`Through`].
const THROUGH: [&str; 3] = ["passou", "fechada", "ocupada"];
const MOVE_REFUSALS: [&str; 10] = [
    "golpe",
    "recuperacao",
    "divida",
    "queda",
    "primeiro_tick",
    "sem_passo",
    "recarga",
    "fora_da_luta",
    "porta",
    "levantando",
];
const STRIKE_FLAGS: [&str; 6] = [
    "investida",
    "saltando",
    "guarda_outra_mao",
    "dupla",
    "distancia",
    "recarga",
];

fn support_word(s: Support) -> &'static str {
    match s {
        Support::Biped => SUPPORTS[0],
        Support::Quadruped => SUPPORTS[1],
        Support::Other => SUPPORTS[2],
    }
}

fn move_refusal_word(r: MoveRefusal) -> &'static str {
    MOVE_REFUSALS[match r {
        MoveRefusal::Blow => 0,
        MoveRefusal::Recovery => 1,
        MoveRefusal::Debt => 2,
        MoveRefusal::FallRest => 3,
        MoveRefusal::NotFirstTick => 4,
        MoveRefusal::NoPace => 5,
        MoveRefusal::Reload => 6,
        MoveRefusal::NotEntered => 7,
        MoveRefusal::Door => 8,
        MoveRefusal::Rising => 9,
    }]
}

/// As fases do relógio na vista, na ordem do byte do hash (1 a 7, [`View::write`]).
const PHASES: [&str; 7] = [
    "preparo",
    "golpe",
    "recuperacao",
    "livre",
    "divida",
    "queda",
    "fora_da_luta",
];

const MOVE_REFUSAL_LIST: [MoveRefusal; 10] = [
    MoveRefusal::Blow,
    MoveRefusal::Recovery,
    MoveRefusal::Debt,
    MoveRefusal::FallRest,
    MoveRefusal::NotFirstTick,
    MoveRefusal::NoPace,
    MoveRefusal::Reload,
    MoveRefusal::NotEntered,
    MoveRefusal::Door,
    MoveRefusal::Rising,
];

// ---------------------------------------------------------------------------------------------------------------
// A escrita

/// O texto canônico em construção. A vírgula entre os campos e os itens sai sozinha: antes de cada um, se o texto
/// não acaba numa abertura. Um número acima de [`MAX_SAFE`] marca o texto, que então não sai.
#[derive(Debug, Default)]
struct Out {
    s: String,
    unsafe_number: bool,
}

impl Out {
    fn sep(&mut self) {
        if !matches!(self.s.chars().last(), None | Some('{' | '[' | ':')) {
            self.s.push(',');
        }
    }

    fn open(&mut self) -> &mut Self {
        self.sep();
        self.s.push('{');
        self
    }

    fn close(&mut self) -> &mut Self {
        self.s.push('}');
        self
    }

    fn list(&mut self) -> &mut Self {
        self.sep();
        self.s.push('[');
        self
    }

    fn end(&mut self) -> &mut Self {
        self.s.push(']');
        self
    }

    fn key(&mut self, k: &str) -> &mut Self {
        self.sep();
        json::text(&mut self.s, k);
        self.s.push(':');
        self
    }

    fn int(&mut self, v: i64) -> &mut Self {
        self.sep();
        if v.unsigned_abs() > MAX_SAFE {
            self.unsafe_number = true;
        }
        self.s.push_str(&v.to_string());
        self
    }

    fn big(&mut self, v: u64) -> &mut Self {
        self.sep();
        if v > MAX_SAFE {
            self.unsafe_number = true;
        }
        self.s.push_str(&v.to_string());
        self
    }

    fn index(&mut self, v: usize) -> &mut Self {
        self.big(u64::try_from(v).unwrap_or(u64::MAX))
    }

    fn word(&mut self, w: &str) -> &mut Self {
        self.sep();
        json::text(&mut self.s, w);
        self
    }

    fn flag(&mut self, b: bool) -> &mut Self {
        self.sep();
        self.s.push_str(if b { "true" } else { "false" });
        self
    }

    fn null(&mut self) -> &mut Self {
        self.sep();
        self.s.push_str("null");
        self
    }

    fn point(&mut self, p: Point) -> &mut Self {
        self.list()
            .int(i64::from(p.x()))
            .int(i64::from(p.y()))
            .end()
    }

    fn points(&mut self, list: &[Point]) -> &mut Self {
        self.list();
        for q in list {
            self.point(*q);
        }
        self.end()
    }

    fn dir(&mut self, d: Dir) -> &mut Self {
        let (dx, dy) = d.components();
        self.list().int(i64::from(dx)).int(i64::from(dy)).end()
    }

    fn done(self) -> Result<String, WireError> {
        if self.unsafe_number {
            Err(WireError::Unsafe)
        } else {
            Ok(self.s)
        }
    }
}

/// A Vida, `null` em quem não tem.
fn write_hp(o: &mut Out, hp: Option<Wounds>) {
    o.key("vida");
    let Some(hp) = hp else {
        o.null();
        return;
    };
    o.open().key("maxima").int(i64::from(hp.max()));
    for (k, harm) in HARMS.into_iter().zip(HARM_KINDS) {
        o.key(k).int(i64::from(hp.mark(harm)));
    }
    o.close();
}

/// O `caiu`, só quando a peça cai.
fn write_fell(o: &mut Out, fell: bool) {
    if fell {
        o.key("caiu").flag(true);
    }
}

/// O campo que só existe quando é verdade.
fn read_only_true(f: &Fields<'_>, key: &'static str) -> Result<bool, WireError> {
    match f.has(key) {
        true if !f.flag(key)? => Err(WireError::BadValue(key)),
        has => Ok(has),
    }
}

fn read_hp(f: &Fields<'_>) -> Result<Option<Wounds>, WireError> {
    let v = match f.get("vida")? {
        Json::Null => return Ok(None),
        v => v,
    };
    let g = Fields::of(
        v,
        "vida",
        &["maxima", "nao_letal", "letal", "agravado"],
        &[],
    )?;
    let marks = (g.i32("nao_letal")?, g.i32("letal")?, g.i32("agravado")?);
    Wounds::new(g.i32("maxima")?, marks.0, marks.1, marks.2)
        .map(Some)
        .map_err(|_| WireError::OutOfRange("vida"))
}

/// O gesto no evento `vida`: a marca do dano, ou a palavra do gesto.
fn gesture_word(g: HpGesture) -> &'static str {
    match g {
        HpGesture::Hurt(Harm::Nonlethal, _) => HARMS[0],
        HpGesture::Hurt(Harm::Lethal, _) => HARMS[1],
        HpGesture::Hurt(Harm::Aggravated, _) => HARMS[2],
        HpGesture::KnockOut(_) => "derrubar",
        HpGesture::Heal(_) => "curar",
        HpGesture::HealAggravated(_) => "curar_agravado",
    }
}

fn read_gesture(f: &Fields<'_>) -> Result<Option<HpGesture>, WireError> {
    let words = [
        HARMS[0],
        HARMS[1],
        HARMS[2],
        "derrubar",
        "curar",
        "curar_agravado",
        ADJUSTED,
    ];
    let make = match f.word("gesto", &words)? {
        3 => HpGesture::KnockOut,
        4 => HpGesture::Heal,
        5 => HpGesture::HealAggravated,
        6 if f.has("valor") => return Err(WireError::BadValue("valor")),
        6 => return Ok(None),
        n => return Ok(Some(HpGesture::Hurt(HARM_KINDS[n], f.i32("valor")?))),
    };
    Ok(Some(make(f.i32("valor")?)))
}

/// O `id` da condição, já com a forma de um.
fn read_condition(f: &Fields<'_>) -> Result<String, WireError> {
    match f.get("condicao")? {
        Json::Str(s) if is_condition_id(s) => Ok(s.clone()),
        Json::Str(_) => Err(WireError::BadValue("condicao")),
        _ => Err(WireError::WrongType("condicao")),
    }
}

/// Como a peça escala, só se escala.
fn write_climbing(o: &mut Out, climbing: Option<Climbing>) {
    if let Some(c) = climbing {
        o.key("escalada")
            .open()
            .key("batalha")
            .int(i64::from(c.pace.movement_cm))
            .key("arranque")
            .int(i64::from(c.pace.dash_cm))
            .key("corrida")
            .int(i64::from(c.pace.run_cm))
            .key("teto")
            .flag(c.ceiling)
            .close();
    }
}

fn read_climbing(f: &Fields<'_>) -> Result<Option<Climbing>, WireError> {
    if !f.has("escalada") {
        return Ok(None);
    }
    let keys = &["batalha", "arranque", "corrida", "teto"];
    let g = Fields::of(f.get("escalada")?, "escalada", keys, &[])?;
    let pace = Pace {
        movement_cm: g.i32("batalha")?,
        dash_cm: g.i32("arranque")?,
        run_cm: g.i32("corrida")?,
    };
    let ceiling = g.flag("teto")?;
    let climbing = Climbing { pace, ceiling };
    let fits = climbing.is_valid().then_some(climbing);
    fits.map(Some).ok_or(WireError::OutOfRange("escalada"))
}

/// O apoio fora do chão, só se a peça está num.
fn write_hold(o: &mut Out, hold: Option<Hold>) {
    let Some(hold) = hold else {
        return;
    };
    o.key("apoio").open().key("em");
    match hold {
        Hold::Wall {
            wall,
            face,
            along,
            z,
            facing,
        } => {
            o.word(HOLDS[0]).key("muro").index(wall);
            o.key("lado").word(match face {
                Face::Left => FACES[0],
                Face::Right => FACES[1],
            });
            o.key("s").int(i64::from(along)).key("z").int(i64::from(z));
            o.key("direcao").dir(facing);
        }
        Hold::Ceiling { z } => {
            o.word(HOLDS[1]).key("z").int(i64::from(z));
        }
    }
    o.close();
}

fn read_hold(f: &Fields<'_>) -> Result<Option<Hold>, WireError> {
    if !f.has("apoio") {
        return Ok(None);
    }
    let v = f.get("apoio")?;
    let g = match peek(v, "em") {
        Some("parede") => &["em", "muro", "lado", "s", "z", "direcao"][..],
        _ => &["em", "z"],
    };
    let g = Fields::of(v, "apoio", g, &[])?;
    let kind = g.word("em", &HOLDS)?;
    let high = i64::from(COORD_MAX);
    let z = i32::try_from(g.int("z", -high, high)?).map_err(|_| WireError::OutOfRange("z"))?;
    Ok(Some(if kind == 1 {
        Hold::Ceiling { z }
    } else {
        Hold::Wall {
            wall: usize::try_from(g.u32("muro")?).map_err(|_| WireError::OutOfRange("muro"))?,
            face: match g.word("lado", &FACES)? {
                0 => Face::Left,
                _ => Face::Right,
            },
            along: g.i32("s")?,
            z,
            facing: g.dir("direcao")?,
        }
    }))
}

/// O corpo da peça que entra, com a `vida` e a `escalada` só se ela as tem.
fn write_body(o: &mut Out, p: &Piece, hp: Option<Wounds>, climbing: Option<Climbing>) {
    write_numbers(o, p);
    if hp.is_some() {
        write_hp(o, hp);
    }
    write_climbing(o, climbing);
    o.close();
}

fn write_piece(o: &mut Out, p: &Piece) {
    write_numbers(o, p);
    o.close();
}

/// O corpo, com o objeto ainda aberto.
fn write_numbers(o: &mut Out, p: &Piece) {
    o.open().key("pos").point(p.pos);
    o.key("raio").int(i64::from(p.radius));
    o.key("direcao").dir(p.facing);
    o.key("de_pe").flag(p.standing);
    o.key("lado").int(i64::from(p.side));
    o.key("fah").int(i64::from(p.overhead_lift));
    o.key("alcance").int(i64::from(p.reach));
    o.key("altura").int(i64::from(p.height));
    o.key("apoio").word(support_word(p.support));
    o.key("dono");
    owner_word(o, p.owner);
    o.key("passos")
        .open()
        .key("batalha")
        .int(i64::from(p.pace.movement_cm))
        .key("arranque")
        .int(i64::from(p.pace.dash_cm))
        .key("corrida")
        .int(i64::from(p.pace.run_cm))
        .close();
    o.key("chaves");
    match p.key {
        None => o.null(),
        Some(k) => o
            .open()
            .key("iniciativa")
            .int(i64::from(k.initiative))
            .key("raciocinio")
            .int(i64::from(k.wits))
            .key("prontidao")
            .int(i64::from(k.alertness))
            .key("destreza")
            .int(i64::from(k.dexterity))
            .key("d6")
            .int(i64::from(k.roll))
            .close(),
    };
    if let Some(r) = p.swarm {
        o.key("enxame").int(i64::from(r));
    }
}

fn write_action(o: &mut Out, a: &Action) {
    let t = a.timing;
    o.open()
        .key("regua")
        .list()
        .int(i64::from(t.windup()))
        .int(i64::from(t.blows()))
        .int(i64::from(t.recovery()))
        .end();
    let (kind, flags) = match a.kind {
        ActionKind::Strike {
            charge,
            jumping,
            off_hand_guard,
            dual,
            ranged,
            reload,
        } => (
            ACTION_KINDS[0],
            [charge, jumping, off_hand_guard, dual, ranged, reload],
        ),
        ActionKind::Run => (ACTION_KINDS[1], [false; 6]),
        ActionKind::Jump => (ACTION_KINDS[2], [false; 6]),
        ActionKind::Other => (ACTION_KINDS[4], [false; 6]),
        ActionKind::Stand => (ACTION_KINDS[5], [false; 6]),
        ActionKind::Door { wall, what } => {
            o.key("tipo").word(ACTION_KINDS[3]);
            write_use(o, wall, what);
            o.close();
            return;
        }
    };
    o.key("tipo").word(kind);
    for (k, b) in STRIKE_FLAGS.iter().zip(flags) {
        o.key(k).flag(b);
    }
    o.close();
}

/// O muro da porta e o que a peça faz com ela.
fn write_use(o: &mut Out, wall: usize, what: DoorUse) {
    let word = match what {
        DoorUse::Open => DOOR_USES[0],
        DoorUse::Close => DOOR_USES[1],
        DoorUse::Slam => DOOR_USES[2],
        DoorUse::Pass => DOOR_USES[3],
        DoorUse::Lock => DOOR_USES[4],
        DoorUse::Unlock => DOOR_USES[5],
        DoorUse::Force => DOOR_USES[6],
    };
    o.key("muro").index(wall).key("acao").word(word);
}

/// O inverso do [`write_use`].
fn read_use(f: &Fields<'_>) -> Result<(usize, DoorUse), WireError> {
    let what = DoorUse::ALL[f.word("acao", &DOOR_USES)?];
    Ok((wall(f)?, what))
}

fn write_order(o: &mut Out, order: &Order) {
    o.open();
    match order {
        Order::Use {
            wall,
            what,
            path,
            speed,
        } => {
            o.key("tipo").word("usar");
            write_use(o, *wall, *what);
            o.key("pontos").points(path);
            o.key("passo").int(i64::from(*speed));
        }
        Order::GoTo { dest, speed, jump } => {
            o.key("tipo").word("ir").key("destino").point(*dest);
            o.key("passo")
                .int(i64::from(*speed))
                .key("salto")
                .flag(*jump);
        }
        Order::GoAlong { path, speed, jump } => {
            o.key("tipo").word("caminho").key("pontos").points(path);
            o.key("passo")
                .int(i64::from(*speed))
                .key("salto")
                .flag(*jump);
        }
        Order::Approach {
            target,
            speed,
            jump,
        } => {
            o.key("tipo")
                .word("encontro")
                .key("alvo")
                .int(i64::from(*target));
            o.key("passo")
                .int(i64::from(*speed))
                .key("salto")
                .flag(*jump);
        }
        Order::Follow { target, speed } => {
            o.key("tipo")
                .word("seguir")
                .key("alvo")
                .int(i64::from(*target));
            o.key("passo").int(i64::from(*speed));
        }
        Order::Climb { route, speed } => {
            o.key("tipo").word("trechos").key("trechos").list();
            for way in route {
                o.open();
                match way {
                    Way::Floor(path) => {
                        write_on(o, On::Floor);
                        o.key("pontos").points(path);
                    }
                    Way::Ceiling(path) => {
                        write_on(o, On::Ceiling);
                        o.key("pontos").points(path);
                    }
                    Way::Wall { wall, face, points } => {
                        write_on(o, On::Wall(*wall, *face));
                        o.key("pontos").list();
                        for (s, z) in points {
                            o.list().int(i64::from(*s)).int(i64::from(*z)).end();
                        }
                        o.end();
                    }
                }
                o.close();
            }
            o.end().key("passo").int(i64::from(*speed));
        }
    }
    o.close();
}

/// O apoio de um trecho: `em` e, na parede, `muro` e `lado`.
fn write_on(o: &mut Out, on: On) {
    o.key("em").word(match on {
        On::Floor => WAYS[0],
        On::Wall(..) => WAYS[1],
        On::Ceiling => WAYS[2],
    });
    if let On::Wall(wall, face) = on {
        o.key("muro").index(wall).key("lado").word(match face {
            Face::Left => FACES[0],
            Face::Right => FACES[1],
        });
    }
}

/// O inverso do [`write_on`], com os `pontos` do trecho, cada um com dois números.
fn read_way(v: &Json, key: &'static str) -> Result<(On, Vec<[i32; 2]>), WireError> {
    let keys: &[&str] = match peek(v, "em") {
        Some("parede") => &["em", "muro", "lado", "pontos"],
        _ => &["em", "pontos"],
    };
    let f = Fields::of(v, key, keys, &[])?;
    let on = match f.word("em", &WAYS)? {
        0 => On::Floor,
        2 => On::Ceiling,
        _ => {
            let face = match f.word("lado", &FACES)? {
                0 => Face::Left,
                _ => Face::Right,
            };
            On::Wall(wall(&f)?, face)
        }
    };
    let list = f.list("pontos")?;
    if list.len() > ROUTE_MAX {
        return Err(WireError::OutOfRange("pontos"));
    }
    Ok((
        on,
        list.iter()
            .map(|v| pair(v, "pontos"))
            .collect::<Result<_, _>>()?,
    ))
}

/// Os trechos da ordem. Os limites quem confere é o [`super::climbs::shape`], na leitura do evento e no pedido.
fn read_route(f: &Fields<'_>) -> Result<Vec<Way>, WireError> {
    let list = f.list("trechos")?;
    if list.len() > ROUTE_MAX {
        return Err(WireError::OutOfRange("trechos"));
    }
    let ways = list.iter().map(|v| {
        let (on, pairs) = read_way(v, "trechos")?;
        let points = || {
            let point = |&[x, y]: &[i32; 2]| Point::new(x, y);
            let all: Result<Vec<_>, _> = pairs.iter().map(point).collect();
            all.map_err(|_| WireError::OutOfRange("pontos"))
        };
        Ok(match on {
            On::Floor => Way::Floor(points()?),
            On::Ceiling => Way::Ceiling(points()?),
            On::Wall(wall, face) => Way::Wall {
                wall,
                face,
                points: pairs.iter().map(|&[s, z]| (s, z)).collect(),
            },
        })
    });
    ways.collect()
}

/// O feitio da porta. A Absorção e a Vida próprias são `null` na que tem as do material.
fn write_make(o: &mut Out, make: DoorMake) {
    o.open().key("material").word(make.material.word());
    o.key("propria");
    match make.own {
        None => {
            o.null();
        }
        Some(t) => {
            o.open().key("absorcao").int(i64::from(t.absorption));
            o.key("vida").int(i64::from(t.life)).close();
        }
    }
    o.key("trancada").flag(make.locked);
    o.key("chave").flag(make.key).close();
}

/// O golpe na porta, como foi dito, no pedido e no evento.
fn write_blow(o: &mut Out, blow: DoorBlow) {
    let weapon = match blow.weapon {
        Weapon::Axe => WEAPONS[0],
        Weapon::Impact => WEAPONS[1],
        Weapon::Other => WEAPONS[2],
        Weapon::Projectile => WEAPONS[3],
    };
    o.key("dano").int(i64::from(blow.damage));
    o.key("bonus").int(i64::from(blow.bonus));
    o.key("arma").word(weapon);
}

fn read_blow(f: &Fields<'_>) -> Result<DoorBlow, WireError> {
    Ok(DoorBlow {
        damage: f.u32("dano")?,
        bonus: f.u32("bonus")?,
        weapon: Weapon::ALL[f.word("arma", &WEAPONS)?],
    })
}

/// A Vida da porta ferida; `null` na inteira.
fn write_hurt(o: &mut Out, hurt: Option<Hurt>) {
    o.key("ferida");
    match hurt {
        None => {
            o.null();
        }
        Some(h) => {
            o.open().key("resta").int(i64::from(h.left));
            o.key("inteira").int(i64::from(h.max)).close();
        }
    }
}

fn read_hurt(f: &Fields<'_>) -> Result<Option<Hurt>, WireError> {
    Ok(match f.get("ferida")? {
        Json::Null => None,
        v => {
            let g = Fields::of(v, "ferida", &["resta", "inteira"], &[])?;
            Some(Hurt {
                left: g.u32("resta")?,
                max: g.u32("inteira")?,
            })
        }
    })
}

/// O que muda no que o grupo sabe da tranca. Falta quando nada muda.
fn write_told(o: &mut Out, told: Option<bool>) {
    if let Some(told) = told {
        o.key("sabem").flag(told);
    }
}

fn read_told(f: &Fields<'_>) -> Result<Option<bool>, WireError> {
    if f.has("sabem") {
        f.flag("sabem").map(Some)
    } else {
        Ok(None)
    }
}

fn read_make(v: &Json) -> Result<DoorMake, WireError> {
    let f = Fields::of(
        v,
        "feitio",
        &["material", "propria", "trancada", "chave"],
        &[],
    )?;
    let own = match f.get("propria")? {
        Json::Null => None,
        v => {
            let g = Fields::of(v, "propria", &["absorcao", "vida"], &[])?;
            let own = Toughness {
                absorption: g.u32("absorcao")?,
                life: g.u32("vida")?,
            };
            if !own.is_valid() {
                return Err(WireError::OutOfRange("propria"));
            }
            Some(own)
        }
    };
    let material = Material::from_index(f.word("material", &Material::WORDS)?);
    Ok(DoorMake {
        material: material.ok_or(WireError::BadValue("material"))?,
        own,
        locked: f.flag("trancada")?,
        key: f.flag("chave")?,
    })
}

/// O objeto como o mapa o descreve ([`Object`]).
fn write_object(o: &mut Out, b: &Object) {
    o.open().key("tipo").word(b.kind.word());
    o.key("pontos").points(&b.outline);
    o.key("altura").int(i64::from(b.height));
    if let Some(kg) = b.own_weight {
        o.key("peso").int(i64::from(kg));
    }
    if let Some(own) = b.own {
        o.key("absorcao").int(i64::from(own.absorption));
        o.key("vida").int(i64::from(own.life));
    }
    o.close();
}

/// Lê o objeto como o mapa o lê: as mesmas chaves e os mesmos limites.
fn read_object(v: &Json) -> Result<Object, WireError> {
    Object::read(v, COORD_MAX, COORD_MAX).map_err(|_| WireError::BadValue("objeto"))
}

fn write_fallen(o: &mut Out, fallen: Option<Dir>) {
    o.key("tombado");
    match fallen {
        None => o.null(),
        Some(d) => o.dir(d),
    };
}

fn read_fallen(f: &Fields<'_>) -> Result<Option<Dir>, WireError> {
    match f.get("tombado")? {
        Json::Null => Ok(None),
        _ => f.dir("tombado").map(Some),
    }
}

/// O que se guarda de um objeto: `null` ou `{"posto","lugar","ferida","fora"}`.
fn write_object_now(o: &mut Out, kept: Option<&Kept>) {
    let Some(k) = kept else {
        o.null();
        return;
    };
    o.open().key("posto");
    match &k.added {
        None => {
            o.null();
        }
        Some(b) => write_object(o, b),
    }
    o.key("lugar");
    match &k.pose {
        None => {
            o.null();
        }
        Some(p) => {
            o.open().key("centro").point(p.center);
            o.key("giro").dir(p.turn);
            write_fallen(o, p.fallen);
            o.key("pontos").points(&p.outline);
            o.key("altura").int(i64::from(p.height)).close();
        }
    }
    write_hurt(o, k.hurt);
    o.key("fora").flag(k.gone).close();
}

/// O inverso do [`write_object_now`]. Se serve ao mapa, quem confere é o aplicar.
fn read_object_now(v: &Json) -> Result<Option<Kept>, WireError> {
    if matches!(v, Json::Null) {
        return Ok(None);
    }
    let f = Fields::of(v, "agora", &["posto", "lugar", "ferida", "fora"], &[])?;
    let added = match f.get("posto")? {
        Json::Null => None,
        b => Some(read_object(b)?),
    };
    let pose = match f.get("lugar")? {
        Json::Null => None,
        p => {
            let keys = ["centro", "giro", "tombado", "pontos", "altura"];
            let g = Fields::of(p, "lugar", &keys, &[])?;
            Some(Pose {
                center: g.point("centro")?,
                turn: g.dir("giro")?,
                fallen: read_fallen(&g)?,
                outline: g.points("pontos")?,
                height: g.i32("altura")?,
            })
        }
    };
    Ok(Some(Kept {
        added,
        pose,
        hurt: read_hurt(&f)?,
        gone: f.flag("fora")?,
    }))
}

/// O nome do evento no formato.
pub fn event_name(kind: &EventKind) -> &'static str {
    match kind {
        EventKind::Placed { .. } => "colocada",
        EventKind::Removed { .. } => "retirada",
        EventKind::Moved { .. } => "movida",
        EventKind::Repositioned { .. } => "reposicionada",
        EventKind::Downed { .. } => "caida",
        EventKind::Fell { .. } => "despencou",
        EventKind::Stood { .. } => "de_pe",
        EventKind::Faced { .. } => "virada",
        EventKind::Clock(_) => "relogio",
        EventKind::Door { .. } => "porta",
        EventKind::DoorAdjusted { .. } => "porta_ajustada",
        EventKind::DoorStruck { .. } => "porta_golpeada",
        EventKind::ObjectSet { .. } => "objeto",
        EventKind::ObjectStruck { .. } => "objeto_golpeado",
        EventKind::Entered { .. } => "entrada",
        EventKind::Ordered { .. } => "ordem",
        EventKind::TickClosed { .. } => "tick",
        EventKind::Completed { .. } => "completada",
        EventKind::PieceBack { .. } => "peca_devolvida",
        EventKind::Reverted { .. } => "desfeito",
        EventKind::Restored { .. } => "restaurado",
        EventKind::Hidden { .. } => "escondida",
        EventKind::Shown { .. } => "mostrada",
        EventKind::Allied { .. } => "aliado",
        EventKind::Unallied { .. } => "sem_aliado",
        EventKind::Bumped { .. } => "esbarrou",
        EventKind::BumpsOmitted { .. } => "esbarroes_omitidos",
        EventKind::HpSet { .. } => "vida",
        EventKind::StaysUpSet { .. } => "nao_desmaia",
        EventKind::FoesShown { .. } => "vida_dos_inimigos",
        EventKind::ConditionSet { .. } => "condicao",
    }
}

fn write_clock(o: &mut Out, e: &ClockEvent) {
    let piece = match e {
        ClockEvent::Declare { piece, .. }
        | ClockEvent::OffBeat { piece, .. }
        | ClockEvent::Delay { piece, .. }
        | ClockEvent::Dropped { piece }
        | ClockEvent::GiveUp { piece }
        | ClockEvent::NoTarget { piece }
        | ClockEvent::Fall { piece, .. } => *piece,
    };
    o.key("peca").int(i64::from(piece)).key("evento");
    match e {
        ClockEvent::Declare { action, .. } => {
            o.word("declarar").key("acao");
            write_action(o, action);
        }
        ClockEvent::OffBeat { what, .. } => match what {
            OffBeat::Other { ticks } => {
                o.word("fora_de_hora").key("ticks").int(i64::from(*ticks));
            }
            OffBeat::Move { cm } => {
                o.word("andar").key("cm").int(i64::from(*cm));
            }
            OffBeat::AreaDodge { cm } => {
                o.word("sair_da_area").key("cm").int(i64::from(*cm));
            }
        },
        ClockEvent::Delay { ticks, .. } => {
            o.word("espelho").key("ticks").int(i64::from(*ticks));
        }
        ClockEvent::Dropped { .. } => {
            o.word("limiar");
        }
        ClockEvent::GiveUp { .. } => {
            o.word("desistir");
        }
        ClockEvent::NoTarget { .. } => {
            o.word("sem_alvo");
        }
        ClockEvent::Fall { rest, .. } => {
            o.word("queda").key("recuperacao").int(i64::from(*rest));
        }
    }
}

fn write_event(o: &mut Out, e: &Event) {
    o.open().key("v").int(i64::from(e.v)).key("seq").big(e.seq);
    write_kind(o, &e.kind, true);
    o.close();
}

/// O texto do evento, se a leitura o aceita depois: com mais de `cap` bytes no `jsonb`, que põe um espaço depois de cada
/// vírgula e de cada dois-pontos, ele se gravaria, e o histórico com ele não se leria mais.
fn write_kept(o: &mut Out, e: &Event, cap: usize) -> Result<(), Fail> {
    let from = o.s.len();
    write_event(o, e);
    let text = o.s.get(from..).unwrap_or_default();
    let text = text.strip_prefix(',').unwrap_or(text);
    // os espaços não chegam a dobrar o texto: quase todo evento passa sem contar
    if text.len() > cap / 2 && stored_len(text) > cap {
        return Err(Fail::new(
            "evento_grande",
            "isto mexe em coisas demais de uma vez, e o registro não caberia: nada mudou na mesa. Faça por partes, com menos \
             peças agindo no mesmo Tick",
        ));
    }
    Ok(())
}

/// O tamanho do texto compacto `json` como o `jsonb` o devolve. Dentro de um texto entre aspas não entra espaço.
fn stored_len(json: &str) -> usize {
    let (mut quoted, mut escaped, mut spaces) = (false, false, 0);
    for b in json.bytes() {
        match b {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b',' | b':' if !quoted => spaces += 1,
            _ => {}
        }
    }
    json.len() + spaces
}

/// O `tipo` e os campos do evento, no objeto aberto. Sem `positions`, o `tick` sai sem as `posicoes` (a
/// narração do lote).
fn write_kind(o: &mut Out, kind: &EventKind, with_positions: bool) {
    o.key("tipo").word(event_name(kind));
    match kind {
        EventKind::Placed {
            piece,
            body,
            hp,
            climbing,
        } => {
            o.key("peca").int(i64::from(*piece)).key("corpo");
            write_body(o, body, *hp, *climbing);
        }
        EventKind::HpSet {
            piece,
            gesture,
            hp,
            fell,
        } => {
            o.key("peca").int(i64::from(*piece)).key("gesto");
            match gesture {
                None => {
                    o.word(ADJUSTED);
                }
                Some(g) => {
                    o.word(gesture_word(*g)).key("valor");
                    o.int(i64::from(g.amount()));
                }
            }
            write_hp(o, *hp);
            write_fell(o, *fell);
        }
        EventKind::StaysUpSet {
            piece,
            on,
            fell,
            up,
        } => {
            o.key("peca").int(i64::from(*piece)).key("sim").flag(*on);
            write_fell(o, *fell);
            if let Some(at) = up {
                o.key("de_pe").point(*at);
            }
        }
        EventKind::FoesShown { on } => {
            o.key("a_vista").flag(*on);
        }
        EventKind::ConditionSet { piece, id, shown } => {
            o.key("peca").int(i64::from(*piece));
            o.key("condicao").word(id).key("a_vista");
            match shown {
                Some(shown) => o.flag(*shown),
                None => o.null(),
            };
        }
        EventKind::Allied {
            piece,
            shows_intents,
        } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("mostra_intencoes")
                .flag(*shows_intents);
        }
        EventKind::Bumped { piece, into, pos } => {
            o.key("peca").int(i64::from(*piece)).key("em").open();
            match into {
                Bump::Piece(q) => o.key("peca").int(i64::from(*q)),
                Bump::Wall(w) => o.key("muro").index(*w),
                Bump::Object(n) => o.key("objeto").int(i64::from(*n)),
            };
            o.close().key("pos").point(*pos);
        }
        EventKind::Fell { falls } => {
            o.key("quedas").list();
            for f in falls {
                o.open().key("peca").int(i64::from(f.piece));
                o.key("altura").int(i64::from(f.height));
                if let Some(to) = f.to {
                    o.key("lugar").point(to);
                }
                if f.down {
                    o.key("caida").flag(true);
                }
                o.close();
            }
            o.end();
        }
        EventKind::BumpsOmitted { count } => {
            o.key("quantos").int(i64::from(*count));
        }
        EventKind::Removed { piece }
        | EventKind::Shown { piece }
        | EventKind::Unallied { piece } => {
            o.key("peca").int(i64::from(*piece));
        }
        EventKind::Hidden { piece, mark } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("marca")
                .flag(*mark);
        }
        EventKind::Moved {
            piece,
            path,
            cost,
            hold,
        } => {
            o.key("peca").int(i64::from(*piece));
            o.key("caminho").points(path).key("custo").big(*cost);
            write_hold(o, *hold);
        }
        EventKind::Repositioned { piece, to, hold } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("destino")
                .point(*to);
            write_hold(o, *hold);
        }
        EventKind::Faced { piece, facing } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("direcao")
                .dir(*facing);
        }
        EventKind::Clock(c) => write_clock(o, c),
        EventKind::DoorStruck {
            piece,
            wall,
            blow,
            state,
            revealed,
            hurt,
            told,
        } => {
            o.key("peca").int(i64::from(*piece));
            o.key("muro").index(*wall);
            write_blow(o, *blow);
            let state = match state {
                DoorState::Open => DOOR_STATES[0],
                DoorState::Closed => DOOR_STATES[1],
            };
            o.key("estado").word(state);
            o.key("revelou").flag(*revealed);
            write_hurt(o, *hurt);
            write_told(o, *told);
        }
        EventKind::Downed { piece } => {
            o.key("peca").int(i64::from(*piece));
        }
        EventKind::Stood { piece, to } => {
            o.key("peca").int(i64::from(*piece)).key("lugar");
            match to {
                Some(at) => o.point(*at),
                None => o.null(),
            };
        }
        EventKind::ObjectStruck {
            piece,
            id,
            blow,
            hurt,
        } => {
            o.key("peca").int(i64::from(*piece));
            o.key("objeto").int(i64::from(*id));
            write_blow(o, *blow);
            write_hurt(o, *hurt);
        }
        EventKind::Door {
            wall,
            state,
            revealed,
            told,
        } => {
            let state = match state {
                DoorState::Open => DOOR_STATES[0],
                DoorState::Closed => DOOR_STATES[1],
            };
            o.key("muro").index(*wall).key("estado").word(state);
            o.key("revelou").flag(*revealed);
            write_told(o, *told);
        }
        EventKind::DoorAdjusted {
            wall,
            state,
            revealed,
            now,
        } => {
            let state = match state {
                DoorState::Open => DOOR_STATES[0],
                DoorState::Closed => DOOR_STATES[1],
            };
            o.key("muro").index(*wall).key("estado").word(state);
            o.key("revelou").flag(*revealed).key("feitio");
            write_make(o, now.make);
            write_hurt(o, now.hurt);
            // sem o campo, o grupo não a tem por trancada
            write_told(o, now.told.then_some(true));
        }
        EventKind::ObjectSet { id, now } => {
            o.key("objeto").int(i64::from(*id)).key("agora");
            write_object_now(o, now.as_ref());
        }
        EventKind::Entered { entries } => {
            o.key("entradas").list();
            for e in entries {
                o.open().key("peca").int(i64::from(e.piece));
                o.key("tick").int(i64::from(e.entry.tick));
                o.key("degraus").int(i64::from(e.entry.steps));
                o.key("iniciativa").int(i64::from(e.initiative));
                o.key("d6").int(i64::from(e.roll)).close();
            }
            o.end();
        }
        EventKind::Ordered { piece, order } => {
            o.key("peca").int(i64::from(*piece)).key("ordem");
            write_order(o, order);
        }
        EventKind::TickClosed {
            tick,
            positions,
            refused,
            drops,
            more,
        } => {
            o.key("tick").int(i64::from(*tick));
            if with_positions {
                o.key("posicoes").list();
                for (id, at) in positions {
                    o.open()
                        .key("peca")
                        .int(i64::from(*id))
                        .key("pos")
                        .point(*at);
                    o.close();
                }
                o.end();
            }
            o.key("recusas").list();
            for (id, r) in refused {
                o.open().key("peca").int(i64::from(*id));
                o.key("motivo").word(move_refusal_word(*r)).close();
            }
            o.end();
            write_drops(o, drops);
            if with_positions {
                write_more(o, more);
            }
        }
        EventKind::Completed {
            piece,
            to,
            drops,
            more,
        } => {
            o.key("peca").int(i64::from(*piece));
            if let Some(to) = to {
                o.key("destino").point(*to);
            }
            if !drops.is_empty() {
                write_drops(o, drops);
            }
            write_more(o, more);
        }
        EventKind::PieceBack {
            piece,
            seq,
            redo,
            state,
            going,
        } => {
            o.key("peca").int(i64::from(*piece));
            o.key("evento").big(*seq);
            if *redo {
                o.key("refaz").flag(true);
            }
            if let Some(s) = state {
                o.key("estado");
                write_whole(o, s);
            }
            write_going(o, going);
        }
        EventKind::Reverted { seq } | EventKind::Restored { seq } => {
            o.key("evento").big(*seq);
        }
    }
}

fn write_drops(o: &mut Out, drops: &[(u32, JumpDown)]) {
    o.key("saltos").list();
    for (id, d) in drops {
        o.open().key("peca").int(i64::from(*id));
        o.key("trecho").int(i64::from(d.segment));
        o.key("beira").point(d.edge).key("pouso").point(d.land);
        o.key("altura").int(i64::from(d.height)).close();
    }
    o.end();
}

fn write_going(o: &mut Out, going: &[Going]) {
    if going.is_empty() {
        return;
    }
    o.key("seguem").list();
    for g in going {
        o.list().int(i64::from(g.piece()));
        match g {
            Going::Same { passed, .. } => o.int(i64::from(*passed)),
            Going::ToMark { mark, .. } => o.int(0).point(*mark),
        };
        o.end();
    }
    o.end();
}

/// A peça inteira do `peca_devolvida`: o `corpo`, e o `tempo`, a `ordem`, a `escondida` (a marca) e a `aliada` (as
/// intenções), a `vida`, as `condicoes`, a `escalada` e o `apoio` só se ela os tem.
fn write_whole(o: &mut Out, s: &PieceState) {
    o.open().key("corpo");
    write_piece(o, &s.body);
    if let Some(t) = &s.time {
        o.key("tempo");
        write_time(o, t);
    }
    if let Some(order) = &s.order {
        o.key("ordem");
        write_order(o, order);
    }
    for (key, on) in [("escondida", s.hidden), ("aliada", s.ally)] {
        if let Some(on) = on {
            o.key(key).flag(on);
        }
    }
    if s.vitals.hp.is_some() {
        write_hp(o, s.vitals.hp);
    }
    if s.vitals.stays_up {
        o.key("nao_desmaia").flag(true);
    }
    if !s.vitals.conditions.is_empty() {
        o.key("condicoes").list();
        for c in &s.vitals.conditions {
            o.open().key("condicao").word(&c.id);
            o.key("a_vista").flag(c.shown).close();
        }
        o.end();
    }
    write_climbing(o, s.climber.map(|c| c.climbing));
    write_hold(o, s.climber.and_then(|c| c.hold));
    o.close();
}

fn read_whole(v: &Json) -> Result<PieceState, WireError> {
    let more = &[
        "tempo",
        "ordem",
        "escondida",
        "aliada",
        "vida",
        "nao_desmaia",
        "condicoes",
        "escalada",
        "apoio",
    ];
    let f = Fields::of(v, "estado", &["corpo"], more)?;
    let mut vitals = Vitals {
        stays_up: read_only_true(&f, "nao_desmaia")?,
        ..Vitals::default()
    };
    if f.has("vida") {
        // o `null` escrito daria outro texto para o mesmo evento
        vitals.hp = Some(read_hp(&f)?.ok_or(WireError::BadValue("vida"))?);
    }
    if f.has("condicoes") {
        for c in f.list("condicoes")? {
            let g = Fields::of(c, "condicoes", &["condicao", "a_vista"], &[])?;
            vitals.conditions.push(ConditionMark {
                id: read_condition(&g)?,
                shown: g.flag("a_vista")?,
            });
        }
        if vitals.conditions.is_empty() {
            return Err(WireError::BadValue("condicoes"));
        }
    }
    let flag = |key| f.has(key).then(|| f.flag(key)).transpose();
    let hold = read_hold(&f)?;
    let climber = read_climbing(&f)?.map(|climbing| Climber { climbing, hold });
    // só quem escala sai do chão
    if hold.is_some() && climber.is_none() {
        return Err(WireError::MissingField("escalada"));
    }
    Ok(PieceState {
        body: read_piece(f.get("corpo")?)?,
        time: f
            .has("tempo")
            .then(|| read_time(f.get("tempo")?))
            .transpose()?,
        order: f
            .has("ordem")
            .then(|| read_order(f.get("ordem")?))
            .transpose()?,
        hidden: flag("escondida")?,
        ally: flag("aliada")?,
        vitals,
        climber,
    })
}

/// O que o `tick` e o `completada` só trazem quando têm o que dizer.
fn write_more(o: &mut Out, more: &TickMore) {
    write_going(o, &more.going);
    if !more.users.is_empty() {
        o.key("usam").list();
        for id in &more.users {
            o.int(i64::from(*id));
        }
        o.end();
    }
    if !more.doors.is_empty() {
        o.key("portas").list();
        for (wall, state, revealed) in &more.doors {
            let state = match state {
                DoorState::Open => DOOR_STATES[0],
                DoorState::Closed => DOOR_STATES[1],
            };
            o.list().index(*wall).word(state).flag(*revealed).end();
        }
        o.end();
    }
    for (key, pairs) in [("barulho", &more.noise), ("no_vao", &more.in_gap)] {
        if !pairs.is_empty() {
            o.key(key).list();
            for (wall, id) in pairs {
                o.list().index(*wall).int(i64::from(*id)).end();
            }
            o.end();
        }
    }
    if !more.windows.is_empty() {
        o.key("janelas").list();
        for (id, wall, how) in &more.windows {
            let how = match how {
                Through::Passed => THROUGH[0],
                Through::Shut => THROUGH[1],
                Through::NoRoom => THROUGH[2],
            };
            o.list().int(i64::from(*id)).index(*wall).word(how).end();
        }
        o.end();
    }
    if !more.locks.is_empty() {
        o.key("trancas").list();
        for (wall, locked, told) in &more.locks {
            o.list().index(*wall).flag(*locked).flag(*told).end();
        }
        o.end();
    }
    if !more.forced.is_empty() {
        o.key("forcadas").list();
        for (id, wall) in &more.forced {
            o.list().int(i64::from(*id)).index(*wall).end();
        }
        o.end();
    }
    for (key, up) in RISEN {
        let mut ids = more.risen.iter().filter(|r| r.1 == up).peekable();
        if ids.peek().is_some() {
            o.key(key).list();
            for (id, _) in ids {
                o.int(i64::from(*id));
            }
            o.end();
        }
    }
    if !more.paths.is_empty() {
        o.key("caminhos").list();
        for (id, path) in &more.paths {
            o.list().int(i64::from(*id)).list();
            for (q, at) in path {
                o.list().int(i64::from(q.x())).int(i64::from(q.y()));
                o.int(i64::from(*at)).end();
            }
            o.end().end();
        }
        o.end();
    }
    if !more.climbs.is_empty() {
        o.key("apoios").list();
        for (id, r) in &more.climbs {
            o.list().int(i64::from(*id)).list();
            match r.hold {
                None => {}
                Some(Hold::Ceiling { z }) => {
                    o.int(i64::from(z));
                }
                Some(Hold::Wall {
                    wall,
                    face,
                    along,
                    z,
                    facing,
                }) => {
                    o.index(wall).word(face_word(face)).int(i64::from(along));
                    o.int(i64::from(z)).dir(facing);
                }
            }
            o.end();
            if !r.legs.is_empty() {
                o.list();
                for leg in &r.legs {
                    o.list();
                    match leg.on {
                        On::Floor => o.word(WAYS[0]),
                        On::Ceiling => o.word(WAYS[2]),
                        On::Wall(wall, face) => o.index(wall).word(face_word(face)),
                    };
                    o.list();
                    for (a, b, at) in &leg.points {
                        o.list().int(i64::from(*a)).int(i64::from(*b));
                        o.int(i64::from(*at)).end();
                    }
                    o.end().end();
                }
                o.end();
            }
            o.end();
        }
        o.end();
    }
}

fn face_word(face: Face) -> &'static str {
    match face {
        Face::Left => FACES[0],
        Face::Right => FACES[1],
    }
}

/// Os `apoios`, que faltam quando ninguém passou pela parede nem pelo teto: a peça, onde se apoia (nada no chão, a altura no teto, e na
/// parede o muro, o lado, o lugar, a altura e a direção) e os trechos. Se cada um serve no mapa, quem confere é o `apply`.
fn read_climbs(
    f: &Fields<'_>,
    positions: &[(u32, Point)],
) -> Result<Vec<(u32, Rested)>, WireError> {
    const KEY: &str = "apoios";
    let rows = |v: &Json| match v {
        Json::List(parts) => Ok(parts.clone()),
        _ => Err(WireError::WrongType(KEY)),
    };
    let high = i64::from(COORD_MAX);
    let height = |v: &Json| {
        i32::try_from(int_of(v, KEY, -high, high)?).map_err(|_| WireError::OutOfRange(KEY))
    };
    let face = |wall: &Json, face: &Json| -> Result<(usize, Face), WireError> {
        let wall = usize::try_from(u32_of(wall, KEY)?).map_err(|_| WireError::OutOfRange(KEY))?;
        Ok((wall, [Face::Left, Face::Right][word_of(face, KEY, &FACES)?]))
    };
    let leg = |v: &Json| {
        let parts = rows(v)?;
        let (on, points) = match parts.as_slice() {
            [word, points] => match word_of(word, KEY, &WAYS)? {
                0 => (On::Floor, points),
                2 => (On::Ceiling, points),
                _ => return Err(WireError::BadValue(KEY)),
            },
            [wall, side, points] => {
                let (wall, face) = face(wall, side)?;
                (On::Wall(wall, face), points)
            }
            _ => return Err(WireError::BadValue(KEY)),
        };
        let point = |v: &Json| match rows(v)?.as_slice() {
            [a, b, at] => {
                let at = u16::try_from(u32_of(at, KEY)?);
                let at = at.map_err(|_| WireError::OutOfRange(KEY))?;
                Ok((i32_of(a, KEY)?, i32_of(b, KEY)?, at))
            }
            _ => Err(WireError::BadValue(KEY)),
        };
        let points = rows(points)?.iter().map(point).collect::<Result<_, _>>()?;
        Ok(Leg { on, points })
    };
    let mut out: Vec<(u32, Rested)> = Vec::new();
    let mut drawn = 0;
    for v in some_list(f, KEY, MAX_PIECES)? {
        let parts = rows(v)?;
        let (piece, hold, legs) = match parts.as_slice() {
            [piece, hold] => (piece, hold, Vec::new()),
            [piece, hold, legs] => {
                let legs = rows(legs)?.iter().map(leg).collect::<Result<Vec<_>, _>>()?;
                if legs.is_empty() {
                    return Err(WireError::BadValue(KEY));
                }
                (piece, hold, legs)
            }
            _ => return Err(WireError::BadValue(KEY)),
        };
        let piece = u32_of(piece, KEY)?;
        let hold = match rows(hold)?.as_slice() {
            [] => None,
            [z] => Some(Hold::Ceiling { z: height(z)? }),
            [wall, side, along, z, facing] => {
                let (wall, face) = face(wall, side)?;
                let [dx, dy] = pair(facing, KEY)?;
                Some(Hold::Wall {
                    wall,
                    face,
                    along: i32_of(along, KEY)?,
                    z: height(z)?,
                    facing: Dir::new(dx, dy).map_err(|_| WireError::OutOfRange(KEY))?,
                })
            }
            _ => return Err(WireError::BadValue(KEY)),
        };
        drawn += usize::from(!legs.is_empty());
        let at = positions.iter().find(|p| p.0 == piece).map(|p| p.1);
        let in_order = out.last().is_none_or(|l| l.0 < piece);
        if !in_order || !drawn_fits(hold, &legs, at) || drawn > TICK_PATHS_MAX {
            return Err(WireError::BadValue(KEY));
        }
        out.push((piece, Rested { hold, legs }));
    }
    Ok(out)
}

/// O evento em JSON canônico. Recusa só o número que passaria de [`MAX_SAFE`] (`Unsafe`).
pub fn event_to_json(e: &Event) -> Result<String, WireError> {
    let mut o = Out::default();
    write_event(&mut o, e);
    o.done()
}

/// O nome da intenção no formato.
pub fn intent_name(i: &Intent) -> &'static str {
    match i {
        Intent::Place { .. } => "por",
        Intent::Remove { .. } => "tirar",
        Intent::Move { .. } => "mover",
        Intent::Reposition { .. } => "reposicionar",
        Intent::Down { .. } => "cair",
        Intent::Stand { .. } => "levantar",
        Intent::Face { .. } => "virar",
        Intent::Declare { .. } => "declarar",
        Intent::GiveUp { .. } => "desistir",
        Intent::OffBeat { .. } => "fora_de_hora",
        Intent::OffBeatMove { .. } => "andar_fora_de_hora",
        Intent::Delay { .. } => "espelho",
        Intent::Dropped { .. } => "limiar",
        Intent::NoTarget { .. } => "sem_alvo",
        Intent::Fall { .. } => "queda",
        Intent::Door { .. } => "porta",
        Intent::AdjustDoor { .. } => "ajustar_porta",
        Intent::AddObject { .. } => "por_objeto",
        Intent::ArrangeObject { .. } => "ajustar_objeto",
        Intent::RemoveObject { .. } => "tirar_objeto",
        Intent::StrikeDoor { .. } => "golpear_porta",
        Intent::StrikeObject { .. } => "golpear_objeto",
        Intent::Initiative { .. } => "iniciativa",
        Intent::Order { .. } => "ordem",
        Intent::CloseTick => "fechar_tick",
        Intent::Undo { .. } => "desfazer",
        Intent::Restore { .. } => "restaurar",
        Intent::Complete { .. } => "completar",
        Intent::UndoPiece { .. } => "desfazer_peca",
        Intent::RedoPiece { .. } => "refazer_peca",
        Intent::Hide { .. } => "esconder",
        Intent::Show { .. } => "mostrar",
        Intent::PlaceHidden { .. } => "por_escondida",
        Intent::Ally { .. } => "aliar",
        Intent::Unally { .. } => "desaliar",
        Intent::PlaceWithHp { hidden: false, .. } | Intent::PlaceClimber { hidden: false, .. } => {
            "por"
        }
        Intent::PlaceWithHp { hidden: true, .. } | Intent::PlaceClimber { hidden: true, .. } => {
            "por_escondida"
        }
        Intent::Hp { gesture, .. } => match gesture {
            HpGesture::Hurt(..) | HpGesture::KnockOut(_) => "ferir",
            HpGesture::Heal(_) | HpGesture::HealAggravated(_) => "curar",
        },
        Intent::AdjustHp { .. } => "ajustar_vida",
        Intent::Condition { shown: Some(_), .. } => "marcar",
        Intent::Condition { shown: None, .. } => "desmarcar",
        Intent::StaysUp { .. } => "nao_desmaia",
        Intent::ShowFoes { .. } => "mostrar_vida",
    }
}

/// A intenção em JSON canônico, para o navegador mandar. Recusa só o número que passaria de [`MAX_SAFE`].
pub fn intent_to_json(i: &Intent) -> Result<String, WireError> {
    let mut o = Out::default();
    o.open()
        .key("v")
        .int(i64::from(i.version()))
        .key("tipo")
        .word(intent_name(i));
    match i {
        Intent::Place { piece, body } | Intent::PlaceHidden { piece, body } => {
            o.key("peca").int(i64::from(*piece)).key("corpo");
            write_piece(&mut o, body);
        }
        Intent::PlaceWithHp {
            piece, body, hp, ..
        } => {
            o.key("peca").int(i64::from(*piece)).key("corpo");
            write_body(&mut o, body, Some(*hp), None);
        }
        Intent::PlaceClimber {
            piece,
            body,
            climbing,
            hp,
            ..
        } => {
            o.key("peca").int(i64::from(*piece)).key("corpo");
            write_body(&mut o, body, *hp, Some(*climbing));
        }
        Intent::Hp { piece, gesture } => {
            o.key("peca").int(i64::from(*piece));
            let n = i64::from(gesture.amount());
            match gesture {
                HpGesture::Hurt(..) | HpGesture::KnockOut(_) => {
                    let harm = match gesture {
                        HpGesture::Hurt(..) => gesture_word(*gesture),
                        _ => HARMS[0],
                    };
                    let only = matches!(gesture, HpGesture::KnockOut(_));
                    o.key("dano").int(n).key("marca").word(harm);
                    o.key("so_derrubar").flag(only);
                }
                HpGesture::Heal(_) | HpGesture::HealAggravated(_) => {
                    let grave = matches!(gesture, HpGesture::HealAggravated(_));
                    o.key("cura").int(n).key("agravado").flag(grave);
                }
            }
        }
        Intent::AdjustHp { piece, hp } => {
            o.key("peca").int(i64::from(*piece));
            write_hp(&mut o, *hp);
        }
        Intent::ShowFoes { on } => {
            o.key("inimigos").flag(*on);
        }
        Intent::StaysUp { piece, on } => {
            o.key("peca").int(i64::from(*piece)).key("sim").flag(*on);
        }
        Intent::Condition { piece, id, shown } => {
            o.key("peca").int(i64::from(*piece));
            o.key("condicao").word(id);
            if let Some(shown) = shown {
                o.key("a_vista").flag(*shown);
            }
        }
        Intent::Remove { piece }
        | Intent::Show { piece }
        | Intent::Complete { piece }
        | Intent::UndoPiece { piece }
        | Intent::RedoPiece { piece }
        | Intent::Unally { piece }
        | Intent::Down { piece }
        | Intent::GiveUp { piece }
        | Intent::Dropped { piece }
        | Intent::NoTarget { piece } => {
            o.key("peca").int(i64::from(*piece));
        }
        Intent::Move {
            piece,
            route,
            expect,
        } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("rota")
                .points(route);
            o.key("visto").point(*expect);
        }
        Intent::Reposition { piece, to } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("destino")
                .point(*to);
        }
        Intent::Face { piece, facing } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("direcao")
                .dir(*facing);
        }
        Intent::Declare { piece, action } => {
            o.key("peca").int(i64::from(*piece)).key("acao");
            write_action(&mut o, action);
        }
        Intent::OffBeat { piece, ticks } | Intent::Delay { piece, ticks } => {
            o.key("peca").int(i64::from(*piece));
            o.key("ticks").int(i64::from(*ticks));
        }
        Intent::OffBeatMove {
            piece,
            route,
            expect,
            area,
        } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("rota")
                .points(route);
            o.key("visto").point(*expect).key("area").flag(*area);
        }
        Intent::Fall { piece, rest } => {
            o.key("peca").int(i64::from(*piece));
            o.key("recuperacao").int(i64::from(*rest));
        }
        Intent::Door {
            piece,
            wall,
            action,
        } => {
            o.key("peca");
            match piece {
                Some(id) => o.int(i64::from(*id)),
                None => o.null(),
            };
            let action = match action {
                DoorAction::Open => DOOR_ACTIONS[0],
                DoorAction::Close => DOOR_ACTIONS[1],
                DoorAction::Reveal => DOOR_ACTIONS[2],
                DoorAction::Pass => DOOR_ACTIONS[3],
                DoorAction::Lock => DOOR_ACTIONS[4],
                DoorAction::Unlock => DOOR_ACTIONS[5],
            };
            o.key("muro").index(*wall).key("acao").word(action);
        }
        Intent::StrikeDoor {
            piece,
            wall,
            blow,
            price,
        } => {
            o.key("peca").int(i64::from(*piece));
            o.key("muro").index(*wall);
            write_blow(&mut o, *blow);
            o.key("preco");
            opt_u32(&mut o, *price);
        }
        Intent::Stand { piece, how } => {
            let how = match how {
                Rise::Action => RISES[0],
                Rise::OffBeat => RISES[1],
                Rise::Now => RISES[2],
            };
            o.key("peca").int(i64::from(*piece)).key("como").word(how);
        }
        Intent::StrikeObject {
            piece,
            outline,
            blow,
            price,
        } => {
            o.key("peca").int(i64::from(*piece));
            o.key("pontos").points(outline);
            write_blow(&mut o, *blow);
            o.key("preco");
            opt_u32(&mut o, *price);
        }
        Intent::AdjustDoor {
            wall,
            make,
            left,
            told,
        } => {
            o.key("muro").index(*wall).key("feitio");
            write_make(&mut o, *make);
            o.key("resta");
            match left {
                None => o.null(),
                Some(n) => o.int(i64::from(*n)),
            };
            write_told(&mut o, *told);
        }
        Intent::AddObject { object } => {
            o.key("corpo");
            write_object(&mut o, object);
        }
        Intent::ArrangeObject { id, to } => {
            o.key("objeto").int(i64::from(*id));
            o.key("centro").point(to.center).key("giro").dir(to.turn);
            write_fallen(&mut o, to.fallen);
            o.key("resta");
            opt_u32(&mut o, to.left);
        }
        Intent::RemoveObject { id } => {
            o.key("objeto").int(i64::from(*id));
        }
        Intent::Initiative { rolls } => {
            o.key("rolagens").list();
            for &(piece, initiative, roll) in rolls {
                o.open().key("peca").int(i64::from(piece));
                o.key("iniciativa").int(i64::from(initiative));
                o.key("d6").int(i64::from(roll)).close();
            }
            o.end();
        }
        Intent::Order { piece, order } => {
            o.key("peca").int(i64::from(*piece)).key("ordem");
            write_order(&mut o, order);
        }
        Intent::CloseTick => {}
        Intent::Undo { seq, until } => {
            o.key("evento").big(*seq);
            if let Some(until) = until {
                o.key("ate").big(*until);
            }
        }
        Intent::Restore { seq } => {
            o.key("evento").big(*seq);
        }
        Intent::Ally {
            piece,
            shows_intents,
        } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("mostra_intencoes")
                .flag(*shows_intents);
        }
        Intent::Hide { piece, mark } => {
            o.key("peca")
                .int(i64::from(*piece))
                .key("marca")
                .flag(*mark);
        }
    }
    o.close();
    o.done()
}

// ---------------------------------------------------------------------------------------------------------------
// A leitura

/// Os campos de um objeto, conferidos contra a lista do formato.
struct Fields<'a>(&'a [(String, Json)]);

impl<'a> Fields<'a> {
    fn of(
        v: &'a Json,
        within: &'static str,
        head: &[&str],
        rest: &[&str],
    ) -> Result<Self, WireError> {
        let Json::Object(list) = v else {
            return Err(WireError::WrongType(within));
        };
        if list
            .iter()
            .any(|(k, _)| !head.contains(&k.as_str()) && !rest.contains(&k.as_str()))
        {
            return Err(WireError::UnknownField(within));
        }
        Ok(Self(list))
    }

    fn has(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }

    fn get(&self, key: &'static str) -> Result<&'a Json, WireError> {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
            .ok_or(WireError::MissingField(key))
    }

    fn int(&self, key: &'static str, lo: i64, hi: i64) -> Result<i64, WireError> {
        int_of(self.get(key)?, key, lo, hi)
    }

    fn i32(&self, key: &'static str) -> Result<i32, WireError> {
        i32_of(self.get(key)?, key)
    }

    fn u32(&self, key: &'static str) -> Result<u32, WireError> {
        u32_of(self.get(key)?, key)
    }

    fn u8(&self, key: &'static str) -> Result<u8, WireError> {
        let n = self.int(key, 0, i64::from(u8::MAX))?;
        u8::try_from(n).map_err(|_| WireError::OutOfRange(key))
    }

    fn big(&self, key: &'static str) -> Result<u64, WireError> {
        let n = self.int(key, 0, i64::try_from(MAX_SAFE).unwrap_or(i64::MAX))?;
        u64::try_from(n).map_err(|_| WireError::OutOfRange(key))
    }

    fn flag(&self, key: &'static str) -> Result<bool, WireError> {
        match self.get(key)? {
            Json::Bool(b) => Ok(*b),
            _ => Err(WireError::WrongType(key)),
        }
    }

    fn word(&self, key: &'static str, words: &[&str]) -> Result<usize, WireError> {
        word_of(self.get(key)?, key, words)
    }

    fn list(&self, key: &'static str) -> Result<&'a [Json], WireError> {
        match self.get(key)? {
            Json::List(items) => Ok(items),
            _ => Err(WireError::WrongType(key)),
        }
    }

    fn point(&self, key: &'static str) -> Result<Point, WireError> {
        point_of(self.get(key)?, key)
    }

    fn points(&self, key: &'static str) -> Result<Vec<Point>, WireError> {
        let mut out = Vec::new();
        for q in self.list(key)? {
            out.push(point_of(q, key)?);
        }
        Ok(out)
    }

    fn dir(&self, key: &'static str) -> Result<Dir, WireError> {
        let [dx, dy] = pair(self.get(key)?, key)?;
        let d = Dir::new(dx, dy).map_err(|_| WireError::BadValue(key))?;
        // a direção vem reduzida: outro vetor da mesma direção daria outro texto para o mesmo evento
        if d.components() == (dx, dy) {
            Ok(d)
        } else {
            Err(WireError::BadValue(key))
        }
    }
}

fn int_of(v: &Json, key: &'static str, lo: i64, hi: i64) -> Result<i64, WireError> {
    let Json::Int(n) = v else {
        return Err(WireError::WrongType(key));
    };
    // fora de ±(2^53 − 1), o número não chegaria inteiro ao JavaScript, mesmo que caiba no campo
    if (lo..=hi).contains(n) && n.unsigned_abs() <= MAX_SAFE {
        Ok(*n)
    } else {
        Err(WireError::OutOfRange(key))
    }
}

fn i32_of(v: &Json, key: &'static str) -> Result<i32, WireError> {
    let n = int_of(v, key, i64::from(i32::MIN), i64::from(i32::MAX))?;
    i32::try_from(n).map_err(|_| WireError::OutOfRange(key))
}

fn u32_of(v: &Json, key: &'static str) -> Result<u32, WireError> {
    let n = int_of(v, key, 0, i64::from(u32::MAX))?;
    u32::try_from(n).map_err(|_| WireError::OutOfRange(key))
}

fn word_of(v: &Json, key: &'static str, words: &[&str]) -> Result<usize, WireError> {
    let Json::Str(s) = v else {
        return Err(WireError::WrongType(key));
    };
    words
        .iter()
        .position(|w| w == s)
        .ok_or(WireError::BadValue(key))
}

fn pair(v: &Json, key: &'static str) -> Result<[i32; 2], WireError> {
    let Json::List(xy) = v else {
        return Err(WireError::WrongType(key));
    };
    let [x, y] = xy.as_slice() else {
        return Err(WireError::WrongType(key));
    };
    Ok([i32_of(x, key)?, i32_of(y, key)?])
}

fn point_of(v: &Json, key: &'static str) -> Result<Point, WireError> {
    let [x, y] = pair(v, key)?;
    Point::new(x, y).map_err(|_| WireError::OutOfRange(key))
}

/// O texto do campo `key`, se houver, para escolher a lista de campos antes de conferir o objeto.
fn peek<'a>(v: &'a Json, key: &str) -> Option<&'a str> {
    let Json::Object(list) = v else {
        return None;
    };
    list.iter().find_map(|(k, v)| match v {
        Json::Str(s) if k == key => Some(s.as_str()),
        _ => None,
    })
}

/// A versão do tipo de evento ou de intenção de nome `name`: 2 para os que vieram com o ADR 0018 (esconder e
/// mostrar, o aliado, o `esbarrou` e o `esbarroes_omitidos`), 1 para os outros.
fn name_version(name: &str) -> u8 {
    match name {
        "escondida" | "mostrada" | "aliado" | "sem_aliado" | "esbarrou" | "esbarroes_omitidos"
        | "porta_ajustada" | "ajustar_porta" | "porta_golpeada" | "golpear_porta" | "esconder"
        | "mostrar" | "por_escondida" | "aliar" | "desaliar" | "objeto" | "por_objeto"
        | "ajustar_objeto" | "tirar_objeto" | "objeto_golpeado" | "golpear_objeto" | "caida"
        | "de_pe" | "cair" | "levantar" | "vida" | "condicao" | "ferir" | "curar"
        | "ajustar_vida" | "marcar" | "desmarcar" | "nao_desmaia" | "vida_dos_inimigos"
        | "mostrar_vida" | "despencou" => 2,
        _ => EVENT_VERSION,
    }
}

/// O envelope: o objeto, o `v` (1 ou 2) e o `tipo`, entre os nomes dados, com o `v` igual à versão do tipo (cada
/// tipo tem uma versão só).
fn head<'a>(v: &'a Json, within: &'static str, names: &[&str]) -> Result<&'a str, WireError> {
    let Json::Object(list) = v else {
        return Err(WireError::WrongType(within));
    };
    let version = match list.iter().find(|(k, _)| k == "v") {
        None => return Err(WireError::MissingField("v")),
        Some((_, Json::Int(n @ (1 | 2)))) => *n,
        Some((_, Json::Int(_))) => return Err(WireError::Version),
        Some(_) => return Err(WireError::WrongType("v")),
    };
    let name = match list.iter().find(|(k, _)| k == "tipo") {
        None => return Err(WireError::MissingField("tipo")),
        Some((_, Json::Str(s))) if names.contains(&s.as_str()) => s.as_str(),
        Some((_, Json::Str(_))) => return Err(WireError::BadValue("tipo")),
        Some(_) => return Err(WireError::WrongType("tipo")),
    };
    if version == i64::from(name_version(name)) {
        Ok(name)
    } else {
        Err(WireError::Version)
    }
}

/// O corpo da peça que entra, com a Vida dela e como ela escala, se os tem.
fn read_placed(v: &Json) -> Result<(Piece, Option<Wounds>, Option<Climbing>), WireError> {
    let piece = read_numbers(v, &["enxame", "vida", "escalada"])?;
    let Json::Object(list) = v else {
        return Err(WireError::WrongType("corpo"));
    };
    Ok((piece, read_body_hp(v)?, read_climbing(&Fields(list))?))
}

fn read_body_hp(v: &Json) -> Result<Option<Wounds>, WireError> {
    let Json::Object(list) = v else {
        return Err(WireError::WrongType("corpo"));
    };
    let f = Fields(list);
    if !f.has("vida") {
        return Ok(None);
    }
    // o `null` escrito daria outro texto para o mesmo evento
    read_hp(&f)?.ok_or(WireError::BadValue("vida")).map(Some)
}

fn read_piece(v: &Json) -> Result<Piece, WireError> {
    read_numbers(v, &["enxame"])
}

fn read_numbers(v: &Json, more: &[&str]) -> Result<Piece, WireError> {
    let f = Fields::of(
        v,
        "corpo",
        &[
            "pos", "raio", "direcao", "de_pe", "lado", "fah", "alcance", "altura", "apoio", "dono",
            "passos", "chaves",
        ],
        more,
    )?;
    let support = match f.word("apoio", &SUPPORTS)? {
        0 => Support::Biped,
        1 => Support::Quadruped,
        _ => Support::Other,
    };
    let owner = owner_of(f.get("dono")?)?;
    let p = Fields::of(
        f.get("passos")?,
        "passos",
        &["batalha", "arranque", "corrida"],
        &[],
    )?;
    let pace = Pace {
        movement_cm: p.i32("batalha")?,
        dash_cm: p.i32("arranque")?,
        run_cm: p.i32("corrida")?,
    };
    let key = match f.get("chaves")? {
        Json::Null => None,
        k => {
            let k = Fields::of(
                k,
                "chaves",
                &["iniciativa", "raciocinio", "prontidao", "destreza", "d6"],
                &[],
            )?;
            Some(DeclareKey {
                initiative: k.i32("iniciativa")?,
                wits: k.i32("raciocinio")?,
                alertness: k.i32("prontidao")?,
                dexterity: k.i32("destreza")?,
                roll: k.u8("d6")?,
            })
        }
    };
    Ok(Piece {
        pos: f.point("pos")?,
        radius: f.i32("raio")?,
        facing: f.dir("direcao")?,
        standing: f.flag("de_pe")?,
        side: f.u32("lado")?,
        overhead_lift: f.u32("fah")?,
        reach: f.i32("alcance")?,
        height: f.i32("altura")?,
        support,
        owner,
        pace,
        key,
        swarm: f.has("enxame").then(|| f.i32("enxame")).transpose()?,
    })
}

fn read_action(v: &Json) -> Result<Action, WireError> {
    let door = peek(v, "tipo") == Some(ACTION_KINDS[3]);
    let rest: &[&str] = if door {
        &["muro", "acao"]
    } else {
        &STRIKE_FLAGS
    };
    let f = Fields::of(v, "acao", &["regua", "tipo"], rest)?;
    let Json::List(r) = f.get("regua")? else {
        return Err(WireError::WrongType("regua"));
    };
    let [w, b, rc] = r.as_slice() else {
        return Err(WireError::WrongType("regua"));
    };
    let ruler = (
        u32_of(w, "regua")?,
        u32_of(b, "regua")?,
        u32_of(rc, "regua")?,
    );
    let bad = WireError::BadValue("regua");
    if door {
        let (wall, what) = read_use(&f)?;
        let kind = ActionKind::Door { wall, what };
        let timing = kind.timing(ruler).ok_or(bad)?;
        return Ok(Action { timing, kind });
    }
    let mut flags = [false; 6];
    for (slot, k) in flags.iter_mut().zip(STRIKE_FLAGS) {
        *slot = f.flag(k)?;
    }
    let [charge, jumping, off_hand_guard, dual, ranged, reload] = flags;
    let kind = match f.word("tipo", &ACTION_KINDS)? {
        0 => ActionKind::Strike {
            charge,
            jumping,
            off_hand_guard,
            dual,
            ranged,
            reload,
        },
        // fora do ataque, os seis sinais são falsos: outro valor daria outro texto para a mesma ação
        _ if flags.contains(&true) => return Err(WireError::BadValue("acao")),
        1 => ActionKind::Run,
        4 => ActionKind::Other,
        5 => ActionKind::Stand,
        _ => ActionKind::Jump,
    };
    let timing = kind.timing(ruler).ok_or(bad)?;
    Ok(Action { timing, kind })
}

fn read_order(v: &Json) -> Result<Order, WireError> {
    let kinds = ["ir", "caminho", "encontro", "seguir", "usar", "trechos"];
    let keys: &[&str] = match peek(v, "tipo") {
        Some("ir") => &["destino", "passo", "salto"],
        Some("caminho") => &["pontos", "passo", "salto"],
        Some("encontro") => &["alvo", "passo", "salto"],
        Some("seguir") => &["alvo", "passo"],
        Some("usar") => &["muro", "acao", "pontos", "passo"],
        Some("trechos") => &["trechos", "passo"],
        _ => &[],
    };
    let f = Fields::of(v, "ordem", &["tipo"], keys)?;
    Ok(match f.word("tipo", &kinds)? {
        0 => Order::GoTo {
            dest: f.point("destino")?,
            speed: f.i32("passo")?,
            jump: f.flag("salto")?,
        },
        1 => Order::GoAlong {
            path: f.points("pontos")?,
            speed: f.i32("passo")?,
            jump: f.flag("salto")?,
        },
        2 => Order::Approach {
            target: f.u32("alvo")?,
            speed: f.i32("passo")?,
            jump: f.flag("salto")?,
        },
        3 => Order::Follow {
            target: f.u32("alvo")?,
            speed: f.i32("passo")?,
        },
        5 => Order::Climb {
            route: read_route(&f)?,
            speed: f.i32("passo")?,
        },
        _ => {
            let (wall, what) = read_use(&f)?;
            Order::Use {
                wall,
                what,
                path: f.points("pontos")?,
                speed: f.i32("passo")?,
            }
        }
    })
}

const EVENT_NAMES: [&str; 31] = [
    "colocada",
    "retirada",
    "movida",
    "reposicionada",
    "virada",
    "relogio",
    "porta",
    "porta_ajustada",
    "porta_golpeada",
    "objeto",
    "objeto_golpeado",
    "entrada",
    "ordem",
    "tick",
    "completada",
    "peca_devolvida",
    "desfeito",
    "restaurado",
    "escondida",
    "mostrada",
    "aliado",
    "sem_aliado",
    "esbarrou",
    "esbarroes_omitidos",
    "caida",
    "de_pe",
    "vida",
    "condicao",
    "nao_desmaia",
    "vida_dos_inimigos",
    "despencou",
];

const CLOCK_NAMES: [&str; 9] = [
    "declarar",
    "desistir",
    "fora_de_hora",
    "andar",
    "sair_da_area",
    "espelho",
    "limiar",
    "sem_alvo",
    "queda",
];

fn read_clock(v: &Json, envelope: &[&str]) -> Result<ClockEvent, WireError> {
    let extra: &[&str] = match peek(v, "evento") {
        Some("declarar") => &["peca", "evento", "acao"],
        Some("fora_de_hora" | "espelho") => &["peca", "evento", "ticks"],
        Some("andar" | "sair_da_area") => &["peca", "evento", "cm"],
        Some("queda") => &["peca", "evento", "recuperacao"],
        _ => &["peca", "evento"],
    };
    let f = Fields::of(v, "relogio", envelope, extra)?;
    let piece = f.u32("peca")?;
    Ok(match CLOCK_NAMES[f.word("evento", &CLOCK_NAMES)?] {
        "declarar" => ClockEvent::Declare {
            piece,
            action: read_action(f.get("acao")?)?,
        },
        "desistir" => ClockEvent::GiveUp { piece },
        "fora_de_hora" => ClockEvent::OffBeat {
            piece,
            what: OffBeat::Other {
                ticks: f.u32("ticks")?,
            },
        },
        "andar" => ClockEvent::OffBeat {
            piece,
            what: OffBeat::Move { cm: f.i32("cm")? },
        },
        "sair_da_area" => ClockEvent::OffBeat {
            piece,
            what: OffBeat::AreaDodge { cm: f.i32("cm")? },
        },
        "espelho" => ClockEvent::Delay {
            piece,
            ticks: f.u32("ticks")?,
        },
        "limiar" => ClockEvent::Dropped { piece },
        "sem_alvo" => ClockEvent::NoTarget { piece },
        _ => ClockEvent::Fall {
            piece,
            rest: f.u32("recuperacao")?,
        },
    })
}

fn event_from(v: &Json) -> Result<Event, WireError> {
    let name = head(v, "evento", &EVENT_NAMES)?;
    let kind = kind_from(v, name, &["v", "seq", "tipo"], true)?;
    let seq = seq_of(v)?;
    Ok(Event {
        v: kind.version(),
        seq,
        kind,
    })
}

/// O corpo do evento de nome `name`, com os campos do `envelope` em volta. Sem `with_positions`, o `tick` vem
/// sem as `posicoes` (a narração do lote).
fn kind_from(
    v: &Json,
    name: &str,
    envelope: &[&str],
    with_positions: bool,
) -> Result<EventKind, WireError> {
    let keys: &[&str] = match name {
        "colocada" => &["peca", "corpo"],
        "retirada" => &["peca"],
        // a narração do lote não diz o apoio: o número do muro é o do mapa do Mestre
        "movida" if with_positions => &["peca", "caminho", "custo", "apoio"],
        "movida" => &["peca", "caminho", "custo"],
        "reposicionada" => &["peca", "destino", "apoio"],
        "virada" => &["peca", "direcao"],
        "porta" => &["muro", "estado", "revelou", "sabem"],
        "porta_ajustada" => &["muro", "estado", "revelou", "feitio", "ferida", "sabem"],
        "porta_golpeada" => &[
            "peca", "muro", "dano", "bonus", "arma", "estado", "revelou", "ferida", "sabem",
        ],
        "objeto" => &["objeto", "agora"],
        "objeto_golpeado" => &["peca", "objeto", "dano", "bonus", "arma", "ferida"],
        "entrada" => &["entradas"],
        "ordem" => &["peca", "ordem"],
        "tick" if with_positions => &[
            "tick",
            "posicoes",
            "recusas",
            "saltos",
            "seguem",
            "usam",
            "portas",
            "barulho",
            "no_vao",
            "janelas",
            "trancas",
            "forcadas",
            "levantaram",
            "sem_lugar",
            "caminhos",
            "apoios",
        ],
        "tick" => &["tick", "recusas", "saltos"],
        "completada" => &[
            "peca",
            "destino",
            "saltos",
            "seguem",
            "portas",
            "barulho",
            "no_vao",
            "janelas",
            "trancas",
            "forcadas",
            "levantaram",
            "sem_lugar",
            "caminhos",
            "apoios",
        ],
        "peca_devolvida" => &["peca", "evento", "refaz", "estado", "seguem"],
        "desfeito" | "restaurado" => &["evento"],
        "escondida" => &["peca", "marca"],
        "mostrada" | "sem_aliado" | "caida" => &["peca"],
        "de_pe" => &["peca", "lugar"],
        "despencou" => &["quedas"],
        "vida" => &["peca", "gesto", "valor", "vida", "caiu"],
        "nao_desmaia" => &["peca", "sim", "caiu", "de_pe"],
        "vida_dos_inimigos" => &["a_vista"],
        "condicao" => &["peca", "condicao", "a_vista"],
        "esbarrou" => &["peca", "em", "pos"],
        "esbarroes_omitidos" => &["quantos"],
        "aliado" => &["peca", "mostra_intencoes"],
        _ => &[],
    };
    Ok(if name == "relogio" {
        EventKind::Clock(read_clock(v, envelope)?)
    } else {
        let f = Fields::of(v, "evento", envelope, keys)?;
        match name {
            "colocada" => {
                let (body, hp, climbing) = read_placed(f.get("corpo")?)?;
                let piece = f.u32("peca")?;
                EventKind::Placed {
                    piece,
                    body,
                    hp,
                    climbing,
                }
            }
            "vida" => EventKind::HpSet {
                piece: f.u32("peca")?,
                gesture: read_gesture(&f)?,
                hp: read_hp(&f)?,
                fell: read_only_true(&f, "caiu")?,
            },
            "vida_dos_inimigos" => EventKind::FoesShown {
                on: f.flag("a_vista")?,
            },
            "nao_desmaia" => EventKind::StaysUpSet {
                piece: f.u32("peca")?,
                on: f.flag("sim")?,
                fell: read_only_true(&f, "caiu")?,
                up: f.has("de_pe").then(|| f.point("de_pe")).transpose()?,
            },
            "condicao" => EventKind::ConditionSet {
                piece: f.u32("peca")?,
                id: read_condition(&f)?,
                shown: match f.get("a_vista")? {
                    Json::Null => None,
                    _ => Some(f.flag("a_vista")?),
                },
            },
            "retirada" => EventKind::Removed {
                piece: f.u32("peca")?,
            },
            "movida" => EventKind::Moved {
                piece: f.u32("peca")?,
                path: f.points("caminho")?,
                cost: f.big("custo")?,
                hold: read_hold(&f)?,
            },
            "reposicionada" => EventKind::Repositioned {
                piece: f.u32("peca")?,
                to: f.point("destino")?,
                hold: read_hold(&f)?,
            },
            "caida" => EventKind::Downed {
                piece: f.u32("peca")?,
            },
            "de_pe" => EventKind::Stood {
                piece: f.u32("peca")?,
                to: match f.get("lugar")? {
                    Json::Null => None,
                    _ => Some(f.point("lugar")?),
                },
            },
            "despencou" => EventKind::Fell {
                falls: read_falls(&f)?,
            },
            "virada" => EventKind::Faced {
                piece: f.u32("peca")?,
                facing: f.dir("direcao")?,
            },
            "porta" => EventKind::Door {
                wall: wall(&f)?,
                state: if f.word("estado", &DOOR_STATES)? == 0 {
                    DoorState::Open
                } else {
                    DoorState::Closed
                },
                revealed: f.flag("revelou")?,
                told: read_told(&f)?,
            },
            "porta_golpeada" => EventKind::DoorStruck {
                piece: f.u32("peca")?,
                wall: wall(&f)?,
                blow: read_blow(&f)?,
                state: if f.word("estado", &DOOR_STATES)? == 0 {
                    DoorState::Open
                } else {
                    DoorState::Closed
                },
                revealed: f.flag("revelou")?,
                hurt: read_hurt(&f)?,
                told: read_told(&f)?,
            },
            "porta_ajustada" => EventKind::DoorAdjusted {
                wall: wall(&f)?,
                state: if f.word("estado", &DOOR_STATES)? == 0 {
                    DoorState::Open
                } else {
                    DoorState::Closed
                },
                revealed: f.flag("revelou")?,
                now: Condition {
                    make: read_make(f.get("feitio")?)?,
                    hurt: read_hurt(&f)?,
                    // o `false` escrito daria outro texto para o mesmo evento
                    told: match read_told(&f)? {
                        Some(false) => return Err(WireError::BadValue("sabem")),
                        told => told.is_some(),
                    },
                },
            },
            "objeto_golpeado" => EventKind::ObjectStruck {
                piece: f.u32("peca")?,
                id: f.u32("objeto")?,
                blow: read_blow(&f)?,
                hurt: read_hurt(&f)?,
            },
            "objeto" => EventKind::ObjectSet {
                id: f.u32("objeto")?,
                now: read_object_now(f.get("agora")?)?,
            },
            "entrada" => {
                let mut entries = Vec::new();
                for e in f.list("entradas")? {
                    let g = Fields::of(
                        e,
                        "entrada",
                        &["peca", "tick", "degraus", "iniciativa", "d6"],
                        &[],
                    )?;
                    entries.push(Entering {
                        piece: g.u32("peca")?,
                        entry: Entry {
                            tick: g.u32("tick")?,
                            steps: g.u32("degraus")?,
                        },
                        initiative: g.i32("iniciativa")?,
                        roll: g.u8("d6")?,
                    });
                }
                EventKind::Entered { entries }
            }
            "ordem" => EventKind::Ordered {
                piece: f.u32("peca")?,
                order: read_order(f.get("ordem")?)?,
            },
            "tick" => read_tick(&f, with_positions)?,
            "completada" => read_completed(&f)?,
            "peca_devolvida" => EventKind::PieceBack {
                piece: f.u32("peca")?,
                seq: f.big("evento")?,
                // só vem quando é verdadeiro
                redo: match f.has("refaz").then(|| f.flag("refaz")).transpose()? {
                    Some(false) => return Err(WireError::BadValue("refaz")),
                    redo => redo.is_some(),
                },
                state: f
                    .has("estado")
                    .then(|| read_whole(f.get("estado")?).map(Box::new))
                    .transpose()?,
                going: read_going(&f, &[])?,
            },
            "escondida" => EventKind::Hidden {
                piece: f.u32("peca")?,
                mark: f.flag("marca")?,
            },
            "aliado" => EventKind::Allied {
                piece: f.u32("peca")?,
                shows_intents: f.flag("mostra_intencoes")?,
            },
            "esbarrou" => EventKind::Bumped {
                piece: f.u32("peca")?,
                into: read_bump(f.get("em")?)?,
                pos: f.point("pos")?,
            },
            "esbarroes_omitidos" => EventKind::BumpsOmitted {
                count: f.u32("quantos")?,
            },
            "sem_aliado" => EventKind::Unallied {
                piece: f.u32("peca")?,
            },
            "mostrada" => EventKind::Shown {
                piece: f.u32("peca")?,
            },
            "restaurado" => EventKind::Restored {
                seq: f.big("evento")?,
            },
            _ => EventKind::Reverted {
                seq: f.big("evento")?,
            },
        }
    })
}

fn seq_of(v: &Json) -> Result<u64, WireError> {
    let Json::Object(list) = v else {
        return Err(WireError::WrongType("evento"));
    };
    let s = list
        .iter()
        .find(|(k, _)| k == "seq")
        .map(|(_, v)| v)
        .ok_or(WireError::MissingField("seq"))?;
    let n = int_of(s, "seq", 0, i64::try_from(MAX_SAFE).unwrap_or(i64::MAX))?;
    u64::try_from(n).map_err(|_| WireError::OutOfRange("seq"))
}

/// O `em` do `esbarrou`: `{"peca": n}`, `{"muro": n}` ou `{"objeto": n}`.
fn read_bump(v: &Json) -> Result<Bump, WireError> {
    if let Ok(f) = Fields::of(v, "em", &["peca"], &[]) {
        return Ok(Bump::Piece(f.u32("peca")?));
    }
    if let Ok(f) = Fields::of(v, "em", &["objeto"], &[]) {
        return Ok(Bump::Object(f.u32("objeto")?));
    }
    let f = Fields::of(v, "em", &["muro"], &[])?;
    Ok(Bump::Wall(wall(&f)?))
}

fn wall(f: &Fields<'_>) -> Result<usize, WireError> {
    usize::try_from(f.u32("muro")?).map_err(|_| WireError::OutOfRange("muro"))
}

fn read_drops(f: &Fields<'_>) -> Result<Vec<(u32, JumpDown)>, WireError> {
    let mut drops = Vec::new();
    for e in f.list("saltos")? {
        let g = Fields::of(
            e,
            "salto",
            &["peca", "trecho", "beira", "pouso", "altura"],
            &[],
        )?;
        drops.push((
            g.u32("peca")?,
            JumpDown {
                segment: g.u32("trecho")?,
                edge: g.point("beira")?,
                land: g.point("pouso")?,
                height: g.i32("altura")?,
            },
        ));
    }
    Ok(drops)
}

fn read_tick(f: &Fields<'_>, with_positions: bool) -> Result<EventKind, WireError> {
    let mut positions = Vec::new();
    let listed: &[Json] = if with_positions {
        f.list("posicoes")?
    } else {
        &[]
    };
    for e in listed {
        let g = Fields::of(e, "posicao", &["peca", "pos"], &[])?;
        positions.push((g.u32("peca")?, g.point("pos")?));
    }
    let mut refused = Vec::new();
    for e in f.list("recusas")? {
        let g = Fields::of(e, "recusa", &["peca", "motivo"], &[])?;
        let r = MOVE_REFUSAL_LIST[g.word("motivo", &MOVE_REFUSALS)?];
        refused.push((g.u32("peca")?, r));
    }
    let drops = read_drops(f)?;
    // a narração não traz nada disto: lá, são campos desconhecidos
    let more = read_more(f, &positions, &drops)?;
    Ok(EventKind::TickClosed {
        tick: f.u32("tick")?,
        positions,
        refused,
        drops,
        more,
    })
}

/// O `completada`: o `destino` falta em quem não saiu do lugar, e cada lista, quando vazia.
fn read_completed(f: &Fields<'_>) -> Result<EventKind, WireError> {
    let piece = f.u32("peca")?;
    let to = f.has("destino").then(|| f.point("destino")).transpose()?;
    let drops = if f.has("saltos") {
        read_drops(f)?
    } else {
        Vec::new()
    };
    if f.has("saltos") && drops.len() != 1 {
        return Err(WireError::BadValue("saltos"));
    }
    let ends: Vec<(u32, Point)> = to.map(|at| (piece, at)).into_iter().collect();
    Ok(EventKind::Completed {
        piece,
        to,
        more: read_more(f, &ends, &drops)?,
        drops,
    })
}

/// O `seguem` do `tick`, que falta quando nenhuma ordem continua (a lista vazia não é canônica). A peça que saltou, uma de
/// `drops`, não segue: o salto acaba com a ordem. Se cada uma casa com a ordem que a peça tinha, quem confere é o `apply`.
fn read_going(f: &Fields<'_>, drops: &[(u32, JumpDown)]) -> Result<Vec<Going>, WireError> {
    if !f.has("seguem") {
        return Ok(Vec::new());
    }
    let items = f.list("seguem")?;
    if items.is_empty() {
        return Err(WireError::BadValue("seguem"));
    }
    if items.len() > MAX_PIECES {
        return Err(WireError::OutOfRange("seguem"));
    }
    let leapt: BTreeSet<u32> = drops.iter().map(|d| d.0).collect();
    let mut going: Vec<Going> = Vec::with_capacity(items.len());
    for item in items {
        let Json::List(parts) = item else {
            return Err(WireError::WrongType("seguem"));
        };
        let most = i64::try_from(ROUTE_MAX).unwrap_or(0);
        let one = match parts.as_slice() {
            [piece, passed] => Going::Same {
                piece: u32_of(piece, "seguem")?,
                passed: u32::try_from(int_of(passed, "seguem", 0, most - 1)?)
                    .map_err(|_| WireError::OutOfRange("seguem"))?,
            },
            [piece, Json::Int(0), mark] => Going::ToMark {
                piece: u32_of(piece, "seguem")?,
                mark: point_of(mark, "seguem")?,
            },
            _ => return Err(WireError::BadValue("seguem")),
        };
        // as peças em ordem, sem repetição
        let in_order = going.last().is_none_or(|g| g.piece() < one.piece());
        if !in_order || leapt.contains(&one.piece()) {
            return Err(WireError::BadValue("seguem"));
        }
        going.push(one);
    }
    Ok(going)
}

/// As quedas do `despencou`: pelo menos uma, em ordem de peça e sem repetição.
fn read_falls(f: &Fields<'_>) -> Result<Vec<Fall>, WireError> {
    f.get("quedas")?;
    let one = |v: &Json| {
        let f = Fields::of(v, "quedas", &["peca", "altura", "lugar", "caida"], &[])?;
        Ok(Fall {
            piece: f.u32("peca")?,
            height: i32::try_from(f.int("altura", 0, i64::from(HEIGHT_MAX))?)
                .map_err(|_| WireError::OutOfRange("altura"))?,
            to: f.has("lugar").then(|| f.point("lugar")).transpose()?,
            down: read_only_true(&f, "caida")?,
        })
    };
    let falls = some_list(f, "quedas", MAX_PIECES)?.iter().map(one);
    let falls: Vec<Fall> = falls.collect::<Result<_, WireError>>()?;
    if falls.windows(2).all(|w| w[0].piece < w[1].piece) {
        Ok(falls)
    } else {
        Err(WireError::BadValue("quedas"))
    }
}

/// A lista opcional `key` do `tick`, com até `max` itens: vazia quando falta, e a vazia escrita não é canônica.
fn some_list<'a>(f: &Fields<'a>, key: &'static str, max: usize) -> Result<&'a [Json], WireError> {
    if !f.has(key) {
        return Ok(&[]);
    }
    match f.list(key)? {
        [] => Err(WireError::BadValue(key)),
        items if items.len() > max => Err(WireError::OutOfRange(key)),
        items => Ok(items),
    }
}

/// O que o `tick` traz das portas: `usam`, `portas`, `barulho` e `no_vao`, cada lista em ordem e sem repetição. Se elas casam
/// com o estado, quem confere é o `apply`.
fn read_doors_of_tick(f: &Fields<'_>) -> Result<TickMore, WireError> {
    let wall_of = |v: &Json, key: &'static str| {
        usize::try_from(u32_of(v, key)?).map_err(|_| WireError::OutOfRange(key))
    };
    let pairs = |key: &'static str| -> Result<Vec<(usize, u32)>, WireError> {
        let list = some_list(f, key, MAX_OPENINGS)?;
        let list = list.iter().map(|v| match v {
            Json::List(parts) => match parts.as_slice() {
                [wall, piece] => Ok((wall_of(wall, key)?, u32_of(piece, key)?)),
                _ => Err(WireError::BadValue(key)),
            },
            _ => Err(WireError::WrongType(key)),
        });
        let list = list.collect::<Result<Vec<_>, _>>()?;
        if !increasing(list.iter().map(|p| p.0)) {
            return Err(WireError::BadValue(key));
        }
        Ok(list)
    };
    let users = some_list(f, "usam", MAX_PIECES)?.iter();
    let users = users.map(|v| u32_of(v, "usam"));
    let users = users.collect::<Result<Vec<_>, _>>()?;
    let doors = some_list(f, "portas", MAX_OPENINGS)?.iter().map(|v| {
        let Json::List(parts) = v else {
            return Err(WireError::WrongType("portas"));
        };
        let [wall, state, Json::Bool(revealed)] = parts.as_slice() else {
            return Err(WireError::BadValue("portas"));
        };
        let state = [DoorState::Open, DoorState::Closed][word_of(state, "portas", &DOOR_STATES)?];
        Ok((wall_of(wall, "portas")?, state, *revealed))
    });
    let doors = doors.collect::<Result<Vec<_>, _>>()?;
    let windows = some_list(f, "janelas", MAX_PIECES)?.iter().map(|v| {
        let Json::List(parts) = v else {
            return Err(WireError::WrongType("janelas"));
        };
        let [piece, wall, how] = parts.as_slice() else {
            return Err(WireError::BadValue("janelas"));
        };
        let how =
            [Through::Passed, Through::Shut, Through::NoRoom][word_of(how, "janelas", &THROUGH)?];
        Ok((u32_of(piece, "janelas")?, wall_of(wall, "janelas")?, how))
    });
    let windows = windows.collect::<Result<Vec<_>, _>>()?;
    let locks = some_list(f, "trancas", MAX_OPENINGS)?.iter().map(|v| {
        let Json::List(parts) = v else {
            return Err(WireError::WrongType("trancas"));
        };
        let [wall, Json::Bool(locked), Json::Bool(told)] = parts.as_slice() else {
            return Err(WireError::BadValue("trancas"));
        };
        Ok((wall_of(wall, "trancas")?, *locked, *told))
    });
    let locks = locks.collect::<Result<Vec<_>, _>>()?;
    if !increasing(locks.iter().map(|l| l.0)) {
        return Err(WireError::BadValue("trancas"));
    }
    let forced = some_list(f, "forcadas", MAX_PIECES)?.iter().map(|v| {
        let Json::List(parts) = v else {
            return Err(WireError::WrongType("forcadas"));
        };
        let [piece, wall] = parts.as_slice() else {
            return Err(WireError::BadValue("forcadas"));
        };
        Ok((u32_of(piece, "forcadas")?, wall_of(wall, "forcadas")?))
    });
    let forced = forced.collect::<Result<Vec<_>, _>>()?;
    if !increasing(forced.iter().map(|p| p.0)) {
        return Err(WireError::BadValue("forcadas"));
    }
    let mut risen = ById::new();
    for (key, up) in RISEN {
        let mut last = None;
        for v in some_list(f, key, MAX_PIECES)? {
            let id = u32_of(v, key)?;
            // em ordem, e a mesma peça nas duas listas não vale
            if last >= Some(id) || risen.insert(id, up).is_some() {
                return Err(WireError::BadValue(key));
            }
            last = Some(id);
        }
    }
    let risen = risen.iter().map(|(&id, &up)| (id, up)).collect();
    if !increasing(windows.iter().map(|w| w.0)) {
        return Err(WireError::BadValue("janelas"));
    }
    if !increasing(users.iter()) {
        return Err(WireError::BadValue("usam"));
    }
    if !increasing(doors.iter().map(|d| d.0)) {
        return Err(WireError::BadValue("portas"));
    }
    Ok(TickMore {
        users,
        doors,
        noise: pairs("barulho")?,
        in_gap: pairs("no_vao")?,
        windows,
        locks,
        forced,
        risen,
        ..TickMore::default()
    })
}

/// O que o `tick` só traz quando tem o que dizer: o `seguem` ([`read_going`]) e os `caminhos`, que faltam quando não há
/// nenhum (a lista vazia não é canônica). `positions` são as posições do mesmo evento: é nelas que os caminhos acabam.
fn read_more(
    f: &Fields<'_>,
    positions: &[(u32, Point)],
    drops: &[(u32, JumpDown)],
) -> Result<TickMore, WireError> {
    let mut more = TickMore {
        going: read_going(f, drops)?,
        paths: Vec::new(),
        climbs: read_climbs(f, positions)?,
        ..read_doors_of_tick(f)?
    };
    if !f.has("caminhos") {
        return Ok(more);
    }
    let items = f.list("caminhos")?;
    if items.is_empty() {
        return Err(WireError::BadValue("caminhos"));
    }
    if items.len() > TICK_PATHS_MAX {
        return Err(WireError::OutOfRange("caminhos"));
    }
    let ends: BTreeMap<u32, Point> = positions.iter().copied().collect();
    for item in items {
        let Json::List(parts) = item else {
            return Err(WireError::WrongType("caminhos"));
        };
        let [piece, Json::List(points)] = parts.as_slice() else {
            return Err(WireError::BadValue("caminhos"));
        };
        let piece = u32_of(piece, "caminhos")?;
        if !(2..=TICK_PATH_POINTS_MAX).contains(&points.len()) {
            return Err(WireError::OutOfRange("caminhos"));
        }
        let mut path = Vec::with_capacity(points.len());
        for q in points {
            let Json::List(q) = q else {
                return Err(WireError::WrongType("caminhos"));
            };
            let [x, y, at] = q.as_slice() else {
                return Err(WireError::BadValue("caminhos"));
            };
            let to = Point::new(i32_of(x, "caminhos")?, i32_of(y, "caminhos")?)
                .map_err(|_| WireError::OutOfRange("caminhos"))?;
            let at = int_of(at, "caminhos", 0, i64::from(TICK_END))?;
            path.push((
                to,
                u16::try_from(at).map_err(|_| WireError::OutOfRange("caminhos"))?,
            ));
        }
        let (Some(&(start, at)), Some(&(end, _))) = (path.first(), path.last()) else {
            return Err(WireError::OutOfRange("caminhos"));
        };
        // começa no começo do Tick, o tempo não volta, e a peça sai de cada ponto
        let goes = path
            .windows(2)
            .all(|w| w[0].0 != w[1].0 && w[0].1 <= w[1].1);
        // acaba onde a peça ficou; a que não mudou de lugar foi e voltou
        let ends_there = end == ends.get(&piece).copied().unwrap_or(start);
        // as peças em ordem, sem repetição
        let in_order = more.paths.last().is_none_or(|p| p.0 < piece);
        if at != 0 || !goes || !ends_there || !in_order {
            return Err(WireError::BadValue("caminhos"));
        }
        more.paths.push((piece, path));
    }
    Ok(more)
}

/// Lê um evento, com até [`MAX_JSON_BYTES`].
pub fn event_from_json(text: &str) -> Result<Event, WireError> {
    event_from(&json::parse_strict(text, MAX_JSON_BYTES)?)
}

/// Lê a lista do histórico, evento por evento (cada um sai do JSON antes do seguinte): até
/// [`MAX_LOG_EVENTS`] eventos, [`MAX_LOG_BYTES`] no total e [`MAX_JSON_BYTES`] cada um.
pub fn log_from_json(text: &str) -> Result<Vec<Event>, WireError> {
    let mut out = Vec::new();
    json::each(text, MAX_LOG_BYTES, |v, n| {
        if n > MAX_JSON_BYTES {
            return Err(WireError::TooLarge);
        }
        if out.len() == MAX_LOG_EVENTS {
            return Err(WireError::TooManyEvents);
        }
        out.push(event_from(&v)?);
        Ok(())
    })?;
    Ok(out)
}

const INTENT_NAMES: [&str; 42] = [
    "por",
    "tirar",
    "mover",
    "reposicionar",
    "virar",
    "declarar",
    "desistir",
    "fora_de_hora",
    "andar_fora_de_hora",
    "espelho",
    "limiar",
    "sem_alvo",
    "queda",
    "porta",
    "ajustar_porta",
    "golpear_porta",
    "golpear_objeto",
    "por_objeto",
    "ajustar_objeto",
    "tirar_objeto",
    "iniciativa",
    "ordem",
    "fechar_tick",
    "desfazer",
    "restaurar",
    "completar",
    "desfazer_peca",
    "refazer_peca",
    "esconder",
    "mostrar",
    "por_escondida",
    "aliar",
    "desaliar",
    "cair",
    "levantar",
    "ferir",
    "curar",
    "ajustar_vida",
    "marcar",
    "desmarcar",
    "nao_desmaia",
    "mostrar_vida",
];

/// Lê uma intenção, com até [`MAX_JSON_BYTES`].
pub fn intent_from_json(text: &str) -> Result<Intent, WireError> {
    let v = json::parse_strict(text, MAX_JSON_BYTES)?;
    let name = head(&v, "intencao", &INTENT_NAMES)?;
    let keys: &[&str] = match name {
        "por" | "por_escondida" => &["peca", "corpo"],
        "aliar" => &["peca", "mostra_intencoes"],
        "esconder" => &["peca", "marca"],
        "mover" => &["peca", "rota", "visto"],
        "reposicionar" => &["peca", "destino"],
        "virar" => &["peca", "direcao"],
        "declarar" => &["peca", "acao"],
        "fora_de_hora" | "espelho" => &["peca", "ticks"],
        "andar_fora_de_hora" => &["peca", "rota", "visto", "area"],
        "queda" => &["peca", "recuperacao"],
        "porta" => &["peca", "muro", "acao"],
        "ajustar_porta" => &["muro", "feitio", "resta", "sabem"],
        "golpear_porta" => &["peca", "muro", "dano", "bonus", "arma", "preco"],
        "golpear_objeto" => &["peca", "pontos", "dano", "bonus", "arma", "preco"],
        "por_objeto" => &["corpo"],
        "levantar" => &["peca", "como"],
        "ajustar_objeto" => &["objeto", "centro", "giro", "tombado", "resta"],
        "tirar_objeto" => &["objeto"],
        "iniciativa" => &["rolagens"],
        "ordem" => &["peca", "ordem"],
        "fechar_tick" => &[],
        "desfazer" => &["evento", "ate"],
        "restaurar" => &["evento"],
        "ferir" => &["peca", "dano", "marca", "so_derrubar"],
        "curar" => &["peca", "cura", "agravado"],
        "ajustar_vida" => &["peca", "vida"],
        "marcar" => &["peca", "condicao", "a_vista"],
        "desmarcar" => &["peca", "condicao"],
        "nao_desmaia" => &["peca", "sim"],
        "mostrar_vida" => &["inimigos"],
        _ => &["peca"],
    };
    let f = Fields::of(&v, "intencao", &["v", "tipo"], keys)?;
    Ok(match name {
        "por" | "por_escondida" => {
            let piece = f.u32("peca")?;
            let hidden = name == "por_escondida";
            match read_placed(f.get("corpo")?)? {
                (body, hp, Some(climbing)) => Intent::PlaceClimber {
                    piece,
                    body,
                    climbing,
                    hp,
                    hidden,
                },
                (body, Some(hp), None) => Intent::PlaceWithHp {
                    piece,
                    body,
                    hp,
                    hidden,
                },
                (body, None, None) if hidden => Intent::PlaceHidden { piece, body },
                (body, None, None) => Intent::Place { piece, body },
            }
        }
        "ferir" => {
            let harm = HARM_KINDS[f.word("marca", &HARMS)?];
            let damage = f.i32("dano")?;
            let gesture = match (f.flag("so_derrubar")?, harm) {
                (false, _) => HpGesture::Hurt(harm, damage),
                (true, Harm::Nonlethal) => HpGesture::KnockOut(damage),
                (true, _) => return Err(WireError::BadValue("so_derrubar")),
            };
            let piece = f.u32("peca")?;
            Intent::Hp { piece, gesture }
        }
        "curar" => {
            let cure = f.i32("cura")?;
            let gesture = if f.flag("agravado")? {
                HpGesture::HealAggravated(cure)
            } else {
                HpGesture::Heal(cure)
            };
            let piece = f.u32("peca")?;
            Intent::Hp { piece, gesture }
        }
        "ajustar_vida" => Intent::AdjustHp {
            piece: f.u32("peca")?,
            hp: read_hp(&f)?,
        },
        "marcar" => Intent::Condition {
            piece: f.u32("peca")?,
            id: read_condition(&f)?,
            shown: Some(f.flag("a_vista")?),
        },
        "desmarcar" => Intent::Condition {
            piece: f.u32("peca")?,
            id: read_condition(&f)?,
            shown: None,
        },
        "mostrar_vida" => Intent::ShowFoes {
            on: f.flag("inimigos")?,
        },
        "nao_desmaia" => Intent::StaysUp {
            piece: f.u32("peca")?,
            on: f.flag("sim")?,
        },
        "tirar" => Intent::Remove {
            piece: f.u32("peca")?,
        },
        "mover" => Intent::Move {
            piece: f.u32("peca")?,
            route: f.points("rota")?,
            expect: f.point("visto")?,
        },
        "reposicionar" => Intent::Reposition {
            piece: f.u32("peca")?,
            to: f.point("destino")?,
        },
        "virar" => Intent::Face {
            piece: f.u32("peca")?,
            facing: f.dir("direcao")?,
        },
        "declarar" => Intent::Declare {
            piece: f.u32("peca")?,
            action: read_action(f.get("acao")?)?,
        },
        "desistir" => Intent::GiveUp {
            piece: f.u32("peca")?,
        },
        "fora_de_hora" => Intent::OffBeat {
            piece: f.u32("peca")?,
            ticks: f.u32("ticks")?,
        },
        "andar_fora_de_hora" => Intent::OffBeatMove {
            piece: f.u32("peca")?,
            route: f.points("rota")?,
            expect: f.point("visto")?,
            area: f.flag("area")?,
        },
        "espelho" => Intent::Delay {
            piece: f.u32("peca")?,
            ticks: f.u32("ticks")?,
        },
        "limiar" => Intent::Dropped {
            piece: f.u32("peca")?,
        },
        "sem_alvo" => Intent::NoTarget {
            piece: f.u32("peca")?,
        },
        "queda" => Intent::Fall {
            piece: f.u32("peca")?,
            rest: f.u32("recuperacao")?,
        },
        "porta" => Intent::Door {
            piece: match f.get("peca")? {
                Json::Null => None,
                n => Some(u32_of(n, "peca")?),
            },
            wall: wall(&f)?,
            action: match f.word("acao", &DOOR_ACTIONS)? {
                0 => DoorAction::Open,
                1 => DoorAction::Close,
                2 => DoorAction::Reveal,
                3 => DoorAction::Pass,
                4 => DoorAction::Lock,
                _ => DoorAction::Unlock,
            },
        },
        "ajustar_porta" => Intent::AdjustDoor {
            wall: wall(&f)?,
            make: read_make(f.get("feitio")?)?,
            left: read_opt_u32(&f, "resta")?,
            told: read_told(&f)?,
        },
        "golpear_porta" => Intent::StrikeDoor {
            piece: f.u32("peca")?,
            wall: wall(&f)?,
            blow: read_blow(&f)?,
            price: read_opt_u32(&f, "preco")?,
        },
        "golpear_objeto" => Intent::StrikeObject {
            piece: f.u32("peca")?,
            outline: f.points("pontos")?,
            blow: read_blow(&f)?,
            price: read_opt_u32(&f, "preco")?,
        },
        "cair" => Intent::Down {
            piece: f.u32("peca")?,
        },
        "levantar" => Intent::Stand {
            piece: f.u32("peca")?,
            how: [Rise::Action, Rise::OffBeat, Rise::Now][f.word("como", &RISES)?],
        },
        "por_objeto" => Intent::AddObject {
            object: read_object(f.get("corpo")?)?,
        },
        "ajustar_objeto" => Intent::ArrangeObject {
            id: f.u32("objeto")?,
            to: Arranged {
                center: f.point("centro")?,
                turn: f.dir("giro")?,
                fallen: read_fallen(&f)?,
                left: read_opt_u32(&f, "resta")?,
            },
        },
        "tirar_objeto" => Intent::RemoveObject {
            id: f.u32("objeto")?,
        },
        "iniciativa" => {
            let mut rolls = Vec::new();
            for r in f.list("rolagens")? {
                let g = Fields::of(r, "rolagem", &["peca", "iniciativa", "d6"], &[])?;
                rolls.push((g.u32("peca")?, g.i32("iniciativa")?, g.u8("d6")?));
            }
            Intent::Initiative { rolls }
        }
        "ordem" => Intent::Order {
            piece: f.u32("peca")?,
            order: read_order(f.get("ordem")?)?,
        },
        "fechar_tick" => Intent::CloseTick,
        "aliar" => Intent::Ally {
            piece: f.u32("peca")?,
            shows_intents: f.flag("mostra_intencoes")?,
        },
        "desaliar" => Intent::Unally {
            piece: f.u32("peca")?,
        },
        "esconder" => Intent::Hide {
            piece: f.u32("peca")?,
            mark: f.flag("marca")?,
        },
        "mostrar" => Intent::Show {
            piece: f.u32("peca")?,
        },
        "completar" => Intent::Complete {
            piece: f.u32("peca")?,
        },
        "desfazer_peca" => Intent::UndoPiece {
            piece: f.u32("peca")?,
        },
        "refazer_peca" => Intent::RedoPiece {
            piece: f.u32("peca")?,
        },
        "restaurar" => Intent::Restore {
            seq: f.big("evento")?,
        },
        _ => Intent::Undo {
            seq: f.big("evento")?,
            until: f.has("ate").then(|| f.big("ate")).transpose()?,
        },
    })
}

/// O papel em texto: `mestre`, ou `jogador:N` com o número do membro (sem espaço, sem sinal, sem zero à
/// esquerda, exceto o próprio 0, e dentro do `u32`). Na função, vem do banco, pela conta do JWT.
pub fn role_from_text(t: &str) -> Option<Role> {
    if t == "mestre" {
        return Some(Role::Master);
    }
    let n = t.strip_prefix("jogador:")?;
    let digits = !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    if !digits || (n.len() > 1 && n.starts_with('0')) {
        return None;
    }
    n.parse::<u32>().ok().map(Role::Player)
}

/// O papel em texto ([`role_from_text`]).
pub fn role_to_text(r: Role) -> String {
    match r {
        Role::Master => "mestre".to_string(),
        Role::Player(m) => format!("jogador:{m}"),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A vista (ADR 0018)

/// O apoio na vista, só de quem está fora do chão.
fn write_seen_hold(o: &mut Out, hold: Option<SeenHold>) {
    let Some(hold) = hold else {
        return;
    };
    o.key("no_alto").open().key("em");
    match hold {
        SeenHold::Wall { ends, z, look } => {
            o.word(HOLDS[0]).key("pontas").points(&[ends.0, ends.1]);
            o.key("z").int(i64::from(z)).key("direcao").dir(look);
        }
        SeenHold::Ceiling { z } => {
            o.word(HOLDS[1]).key("z").int(i64::from(z));
        }
    }
    o.close();
}

fn read_seen_hold(f: &Fields<'_>) -> Result<Option<SeenHold>, WireError> {
    if !f.has("no_alto") {
        return Ok(None);
    }
    let v = f.get("no_alto")?;
    let keys = match peek(v, "em") {
        Some("parede") => &["em", "pontas", "z", "direcao"][..],
        _ => &["em", "z"],
    };
    let g = Fields::of(v, "no_alto", keys, &[])?;
    let kind = g.word("em", &HOLDS)?;
    let high = i64::from(COORD_MAX);
    let z = i32::try_from(g.int("z", -high, high)?).map_err(|_| WireError::OutOfRange("z"))?;
    if kind == 1 {
        return Ok(Some(SeenHold::Ceiling { z }));
    }
    match g.points("pontas")?[..] {
        [a, b] if a != b => Ok(Some(SeenHold::Wall {
            ends: (a, b),
            z,
            look: g.dir("direcao")?,
        })),
        _ => Err(WireError::BadValue("pontas")),
    }
}

fn write_seen(o: &mut Out, q: &SeenPiece) {
    o.open().key("peca").int(i64::from(q.piece));
    o.key("pos").point(q.pos);
    o.key("direcao").dir(q.facing);
    o.key("raio").int(i64::from(q.radius));
    o.key("altura").int(i64::from(q.height));
    o.key("lado").int(i64::from(q.side));
    o.key("de_pe").flag(q.standing);
    o.key("apoio").word(support_word(q.support));
    o.key("aliado").flag(q.ally);
    if q.swarm {
        o.key("enxame").flag(true);
    }
    if q.vitals.hp.is_some() {
        write_hp(o, q.vitals.hp);
    }
    if q.vitals.faint {
        o.key("desmaiada").flag(true);
    }
    if !q.vitals.conditions.is_empty() {
        o.key("condicoes").list();
        for id in &q.vitals.conditions {
            o.word(id);
        }
        o.end();
    }
    write_seen_hold(o, q.hold);
    if let Some(own) = &q.own {
        o.key("dono");
        owner_word(o, own.owner);
        o.key("alcance").int(i64::from(own.reach));
        o.key("passos")
            .open()
            .key("batalha")
            .int(i64::from(own.pace.movement_cm))
            .key("arranque")
            .int(i64::from(own.pace.dash_cm))
            .key("corrida")
            .int(i64::from(own.pace.run_cm))
            .close();
        let (word, blow) = match own.phase {
            None => (None, None),
            Some(TimingPhase::Windup) => (Some(PHASES[0]), None),
            Some(TimingPhase::Blow(n)) => (Some(PHASES[1]), Some(n)),
            Some(TimingPhase::Recovery) => (Some(PHASES[2]), None),
            Some(TimingPhase::Idle) => (Some(PHASES[3]), None),
            Some(TimingPhase::Debt) => (Some(PHASES[4]), None),
            Some(TimingPhase::FallRest) => (Some(PHASES[5]), None),
            Some(TimingPhase::OutOfCombat) => (Some(PHASES[6]), None),
        };
        o.key("fase");
        match word {
            Some(w) => o.word(w),
            None => o.null(),
        };
        o.key("golpe");
        match blow {
            Some(n) => o.int(i64::from(n)),
            None => o.null(),
        };
        o.key("tempo");
        match &own.time {
            Some(t) => write_time(o, t),
            None => {
                o.null();
            }
        }
        o.key("ordem");
        match &own.order {
            Some(order) => write_order(o, order),
            None => {
                o.null();
            }
        }
        if let Some(r) = own.passes {
            o.key("passa").int(i64::from(r));
        }
        write_climbing(o, own.climbing);
    }
    o.close();
}

fn opt_u32(o: &mut Out, v: Option<u32>) {
    match v {
        Some(n) => o.int(i64::from(n)),
        None => o.null(),
    };
}

/// O tempo da peça do grupo na vista: `{"acao","divida","fora_de_hora_usada","agiu","correndo","defesa_ate_agir",
/// "desistiu","pago_cm","queda_ate","entrada"}`, com a `acao` `null` ou `{"acao","declarada","pausas"}`.
fn write_time(o: &mut Out, t: &PieceClock) {
    o.open().key("acao");
    match &t.running {
        None => {
            o.null();
        }
        Some(r) => {
            o.open().key("acao");
            write_action(o, &r.action);
            o.key("declarada").int(i64::from(r.declared_at));
            o.key("pausas").list();
            for &(start, len) in &r.pauses {
                o.list().int(i64::from(start)).int(i64::from(len)).end();
            }
            o.end().close();
        }
    }
    o.key("divida").int(i64::from(t.debt));
    o.key("fora_de_hora_usada").flag(t.off_beat_used);
    o.key("agiu").flag(t.acted);
    o.key("correndo").int(i64::from(t.run_streak));
    o.key("defesa_ate_agir").int(i64::from(t.guard_carry));
    o.key("desistiu");
    opt_u32(o, t.gave_up_at);
    o.key("pago_cm").int(i64::from(t.move_paid));
    o.key("queda_ate");
    opt_u32(o, t.fall_until);
    o.key("entrada");
    match t.entry {
        Some(e) => {
            o.open().key("tick").int(i64::from(e.tick));
            o.key("degraus").int(i64::from(e.steps)).close();
        }
        None => {
            o.null();
        }
    }
    o.close();
}

fn read_opt_u32(f: &Fields<'_>, key: &'static str) -> Result<Option<u32>, WireError> {
    match f.get(key)? {
        Json::Null => Ok(None),
        n => Ok(Some(u32_of(n, key)?)),
    }
}

fn read_time(v: &Json) -> Result<PieceClock, WireError> {
    let f = Fields::of(
        v,
        "tempo",
        &[
            "acao",
            "divida",
            "fora_de_hora_usada",
            "agiu",
            "correndo",
            "defesa_ate_agir",
            "desistiu",
            "pago_cm",
            "queda_ate",
            "entrada",
        ],
        &[],
    )?;
    let running = match f.get("acao")? {
        Json::Null => None,
        a => {
            let g = Fields::of(a, "acao_em_curso", &["acao", "declarada", "pausas"], &[])?;
            let mut pauses = Vec::new();
            for p in g.list("pausas")? {
                let Json::List(pair) = p else {
                    return Err(WireError::WrongType("pausas"));
                };
                let [start, len] = pair.as_slice() else {
                    return Err(WireError::BadValue("pausas"));
                };
                pauses.push((u32_of(start, "pausas")?, u32_of(len, "pausas")?));
            }
            Some(Running {
                action: read_action(g.get("acao")?)?,
                declared_at: g.u32("declarada")?,
                pauses,
            })
        }
    };
    let entry = match f.get("entrada")? {
        Json::Null => None,
        e => {
            let g = Fields::of(e, "entrada", &["tick", "degraus"], &[])?;
            Some(Entry {
                tick: g.u32("tick")?,
                steps: g.u32("degraus")?,
            })
        }
    };
    Ok(PieceClock {
        running,
        debt: f.u32("divida")?,
        off_beat_used: f.flag("fora_de_hora_usada")?,
        acted: f.flag("agiu")?,
        run_streak: f.u32("correndo")?,
        guard_carry: f.i32("defesa_ate_agir")?,
        gave_up_at: read_opt_u32(&f, "desistiu")?,
        move_paid: f.i32("pago_cm")?,
        fall_until: read_opt_u32(&f, "queda_ate")?,
        entry,
    })
}

fn write_doors(o: &mut Out, doors: &[KnownDoor]) {
    o.list();
    for d in doors {
        o.open().key("muro").index(d.wall);
        o.key("pontas").points(&[d.ends.0, d.ends.1]);
        o.key("estado").word(match d.state {
            DoorState::Open => DOOR_STATES[0],
            DoorState::Closed => DOOR_STATES[1],
        });
        match d.wear {
            Wear::Whole => {}
            Wear::Damaged => {
                o.key("dano").word(DOOR_WEAR[0]);
            }
            Wear::Broken => {
                o.key("dano").word(DOOR_WEAR[1]);
            }
        }
        for (key, on) in [("trancada", d.locked), ("chave", d.key)] {
            if on {
                o.key(key).flag(true);
            }
        }
        o.close();
    }
    o.end();
}

/// As portas da vista, em ordem estritamente crescente de muro.
fn read_doors(list: &[Json]) -> Result<Vec<KnownDoor>, WireError> {
    let mut doors = Vec::new();
    for d in list {
        let head = ["muro", "pontas", "estado"];
        let g = Fields::of(d, "porta", &head, &["dano", "trancada", "chave"])?;
        // o que falta é `false`, e escrito daria outro texto para a mesma vista
        let only_true = |key: &'static str| match g.has(key) {
            true if !g.flag(key)? => Err(WireError::BadValue(key)),
            has => Ok(has),
        };
        let ends = match g.points("pontas")?.as_slice() {
            &[a, b] => (a, b),
            _ => return Err(WireError::BadValue("pontas")),
        };
        let state = match g.word("estado", &DOOR_STATES)? {
            0 => DoorState::Open,
            _ => DoorState::Closed,
        };
        let locked = only_true("trancada")?;
        if locked && state == DoorState::Open {
            return Err(WireError::BadValue("trancada"));
        }
        let wear = match g.has("dano") {
            false => Wear::Whole,
            _ if g.word("dano", &DOOR_WEAR)? == 0 => Wear::Damaged,
            _ if state == DoorState::Closed => return Err(WireError::BadValue("dano")),
            _ => Wear::Broken,
        };
        doors.push(KnownDoor {
            wall: wall(&g)?,
            ends,
            state,
            wear,
            locked,
            key: only_true("chave")?,
        });
    }
    if !increasing(doors.iter().map(|d| d.wall)) {
        return Err(WireError::BadValue("portas"));
    }
    Ok(doors)
}

fn write_view(o: &mut Out, v: &View) {
    o.open().key("v").int(i64::from(VIEW_VERSION));
    o.key("audiencia").word(audience_word(v.audience));
    o.key("tick").int(i64::from(v.tick));
    o.key("modo").word(match v.mode {
        Mode::Pgr => "pgr",
        Mode::Simplified => "simplificado",
    });
    o.key("pecas").list();
    for q in &v.pieces {
        write_seen(o, q);
    }
    o.end().key("portas");
    write_doors(o, &v.doors);
    o.key("marcas").list();
    for m in &v.marks {
        o.open().key("peca").int(i64::from(m.piece));
        o.key("pos").point(m.pos);
        o.key("tick").int(i64::from(m.tick));
        write_seen_hold(o, m.hold);
        o.close();
    }
    o.end();
    if let Some(f) = &v.floor {
        o.key("chao");
        floor::write(o, f);
    }
    if !v.objects.is_empty() {
        o.key("objetos");
        write_known_objects(o, &v.objects);
    }
    o.close();
}

/// Os objetos da vista: `{"tipo","pontos","altura"}`, com `tombado`, `dano` e `lembrado` só quando há.
fn write_known_objects(o: &mut Out, list: &[KnownObject]) {
    o.list();
    for k in list {
        o.open().key("tipo").word(k.kind.word());
        o.key("pontos").points(&k.outline);
        o.key("altura").int(i64::from(k.height));
        if k.fallen {
            o.key("tombado").flag(true);
        }
        match k.wear {
            Wear::Whole => {}
            Wear::Damaged => {
                o.key("dano").word(DOOR_WEAR[0]);
            }
            Wear::Broken => {
                o.key("dano").word(DOOR_WEAR[1]);
            }
        }
        if k.remembered {
            o.key("lembrado").flag(true);
        }
        o.close();
    }
    o.end();
}

/// Os objetos da vista, na ordem dela, sem repetir e sem passar do teto.
fn read_known_objects(list: &[Json]) -> Result<Vec<KnownObject>, WireError> {
    if list.len() > MAX_OBJECTS {
        return Err(WireError::BadValue("objetos"));
    }
    let mut out: Vec<KnownObject> = Vec::new();
    for v in list {
        let head = ["tipo", "pontos", "altura"];
        let g = Fields::of(v, "objeto", &head, &["tombado", "dano", "lembrado"])?;
        // o que falta é `false`, e escrito daria outro texto para a mesma vista
        let only_true = |key: &'static str| match g.has(key) {
            true if !g.flag(key)? => Err(WireError::BadValue(key)),
            has => Ok(has),
        };
        let kind = ObjectKind::ALL.get(g.word("tipo", &ObjectKind::WORDS)?);
        let known = KnownObject {
            kind: *kind.ok_or(WireError::BadValue("tipo"))?,
            outline: g.points("pontos")?,
            height: g.i32("altura")?,
            fallen: only_true("tombado")?,
            wear: match g.has("dano") {
                false => Wear::Whole,
                _ if g.word("dano", &DOOR_WEAR)? == 0 => Wear::Damaged,
                _ => Wear::Broken,
            },
            remembered: only_true("lembrado")?,
        };
        let after = out.last().is_none_or(|l| l.order() < known.order());
        if !known.is_valid() || !after {
            return Err(WireError::BadValue("objetos"));
        }
        out.push(known);
    }
    Ok(out)
}

/// A vista em texto canônico (veja o módulo).
pub fn view_to_json(v: &View) -> Result<String, WireError> {
    let mut o = Out::default();
    write_view(&mut o, v);
    o.done()
}

/// O hash da vista ([`View::hash`]) em 16 dígitos hexadecimais minúsculos, como o do estado.
pub fn view_hash_text(v: &View) -> String {
    format!("{:016x}", v.hash())
}

/// O dono em JSON: `"mestre"` ou o número do membro.
fn owner_word(o: &mut Out, owner: Owner) {
    match owner {
        Owner::Master => o.word("mestre"),
        Owner::Player(m) => o.int(i64::from(m)),
    };
}

/// O dono lido ([`owner_word`]).
fn owner_of(v: &Json) -> Result<Owner, WireError> {
    match v {
        Json::Str(s) if s == "mestre" => Ok(Owner::Master),
        Json::Str(_) => Err(WireError::BadValue("dono")),
        n @ Json::Int(_) => Ok(Owner::Player(u32_of(n, "dono")?)),
        _ => Err(WireError::WrongType("dono")),
    }
}

/// Os campos do corpo, que toda peça da vista tem.
const SEEN_BODY: [&str; 9] = [
    "peca", "pos", "direcao", "raio", "altura", "lado", "de_pe", "apoio", "aliado",
];

/// Os campos do dono, que só a peça do grupo tem, todos juntos.
const SEEN_OWN: [&str; 7] = [
    "dono", "alcance", "passos", "fase", "golpe", "tempo", "ordem",
];

/// Os campos que só o enxame tem: o sinal, em todo enxame, e o raio do indivíduo, com os campos do dono.
const SEEN_SWARM: [&str; 2] = ["enxame", "passa"];

/// A Vida e as condições, cada campo só quando há o que dizer.
const SEEN_VITALS: [&str; 3] = ["vida", "desmaiada", "condicoes"];

/// O apoio de quem está fora do chão, e como a peça do jogador escala.
const SEEN_CLIMB: [&str; 2] = ["no_alto", "escalada"];

fn read_seen_vitals(f: &Fields<'_>) -> Result<SeenVitals, WireError> {
    let mut out = SeenVitals {
        hp: None,
        faint: read_only_true(f, "desmaiada")?,
        conditions: Vec::new(),
    };
    if f.has("vida") {
        out.hp = Some(read_hp(f)?.ok_or(WireError::BadValue("vida"))?);
    }
    if f.has("condicoes") {
        for c in f.list("condicoes")? {
            match c {
                Json::Str(id) if is_condition_id(id) => out.conditions.push(id.clone()),
                _ => return Err(WireError::BadValue("condicoes")),
            }
        }
        let fits = (1..=CONDITIONS_MAX).contains(&out.conditions.len());
        if !fits || !increasing(&out.conditions) {
            return Err(WireError::BadValue("condicoes"));
        }
    }
    // a Vida acima de 0 não desmaia
    if out.faint && out.hp.is_some_and(|hp| !hp.is_out()) {
        return Err(WireError::BadValue("desmaiada"));
    }
    Ok(out)
}

fn read_seen(v: &Json) -> Result<SeenPiece, WireError> {
    let rest = [&SEEN_OWN[..], &SEEN_SWARM, &SEEN_VITALS, &SEEN_CLIMB].concat();
    let f = Fields::of(v, "peca_vista", &SEEN_BODY, &rest)?;
    let swarm = f.has("enxame");
    if swarm && !f.flag("enxame")? {
        return Err(WireError::BadValue("enxame"));
    }
    if f.has("passa") && !swarm {
        return Err(WireError::BadValue("passa"));
    }
    let support = match f.word("apoio", &SUPPORTS)? {
        0 => Support::Biped,
        1 => Support::Quadruped,
        _ => Support::Other,
    };
    // a peça de fora do grupo não tem nenhum campo do dono, e a do grupo os tem todos; os do enxame, da Vida e das condições vêm à parte
    let own = if f.has("dono") {
        let p = Fields::of(
            f.get("passos")?,
            "passos",
            &["batalha", "arranque", "corrida"],
            &[],
        )?;
        let phase = match f.get("fase")? {
            Json::Null => None,
            w => Some(word_of(w, "fase", &PHASES)?),
        };
        let blow = match f.get("golpe")? {
            Json::Null => None,
            n => Some(u32_of(n, "golpe")?),
        };
        let phase = match (phase, blow) {
            (None, None) => None,
            (Some(1), Some(n)) => Some(TimingPhase::Blow(n)),
            (Some(0), None) => Some(TimingPhase::Windup),
            (Some(2), None) => Some(TimingPhase::Recovery),
            (Some(3), None) => Some(TimingPhase::Idle),
            (Some(4), None) => Some(TimingPhase::Debt),
            (Some(5), None) => Some(TimingPhase::FallRest),
            (Some(6), None) => Some(TimingPhase::OutOfCombat),
            _ => return Err(WireError::BadValue("golpe")),
        };
        Some(Own {
            owner: owner_of(f.get("dono")?)?,
            reach: f.i32("alcance")?,
            pace: Pace {
                movement_cm: p.i32("batalha")?,
                dash_cm: p.i32("arranque")?,
                run_cm: p.i32("corrida")?,
            },
            phase,
            time: match f.get("tempo")? {
                Json::Null => None,
                t => Some(read_time(t)?),
            },
            order: match f.get("ordem")? {
                Json::Null => None,
                o => Some(read_order(o)?),
            },
            passes: match swarm {
                false => None,
                true => match f.i32("passa")? {
                    // o do corpo da peça: de 1 ao raio da base
                    r if (1..=f.i32("raio")?).contains(&r) => Some(r),
                    _ => return Err(WireError::OutOfRange("passa")),
                },
            },
            climbing: read_climbing(&f)?,
        })
    } else if !SEEN_OWN
        .iter()
        .chain(&["passa", "escalada"])
        .any(|k| f.has(k))
    {
        None
    } else {
        return Err(WireError::UnknownField("peca_vista"));
    };
    Ok(SeenPiece {
        piece: f.u32("peca")?,
        pos: f.point("pos")?,
        facing: f.dir("direcao")?,
        radius: f.i32("raio")?,
        height: f.i32("altura")?,
        side: f.u32("lado")?,
        standing: f.flag("de_pe")?,
        support,
        ally: f.flag("aliado")?,
        swarm,
        vitals: read_seen_vitals(&f)?,
        hold: read_seen_hold(&f)?,
        own,
    })
}

/// Se os números vêm em ordem estritamente crescente.
fn increasing<T: Ord>(list: impl IntoIterator<Item = T>) -> bool {
    let mut last: Option<T> = None;
    for x in list {
        if last.as_ref().is_some_and(|l| *l >= x) {
            return false;
        }
        last = Some(x);
    }
    true
}

/// Lê uma vista, com até [`MAX_VIEW_BYTES`], pelas grafias da versão 1 (veja o módulo). Além da forma, confere as
/// ordens (as peças por número, as portas por muro e as marcas por peça, sem repetir), as 1.024 peças no máximo e
/// que nenhuma peça na vista tem marca.
pub fn view_from_json(text: &str) -> Result<View, WireError> {
    read_view(&json::parse_strict(text, MAX_VIEW_BYTES)?)
}

fn read_view(v: &Json) -> Result<View, WireError> {
    let f = Fields::of(
        v,
        "vista",
        &[
            "v",
            "audiencia",
            "tick",
            "modo",
            "pecas",
            "portas",
            "marcas",
        ],
        &["chao", "objetos"],
    )?;
    match f.get("v")? {
        Json::Int(n) if *n == i64::from(VIEW_VERSION) => {}
        Json::Int(_) => return Err(WireError::Version),
        _ => return Err(WireError::WrongType("v")),
    }
    f.word("audiencia", &["jogadores"])?;
    let audience = Audience::Players;
    let mut pieces = Vec::new();
    for q in f.list("pecas")? {
        pieces.push(read_seen(q)?);
    }
    if pieces.len() > MAX_PIECES || !increasing(pieces.iter().map(|q| q.piece)) {
        return Err(WireError::BadValue("pecas"));
    }
    let doors = read_doors(f.list("portas")?)?;
    let mut marks = Vec::new();
    for m in f.list("marcas")? {
        let g = Fields::of(m, "marca", &["peca", "pos", "tick"], &["no_alto"])?;
        marks.push(LastSeen {
            piece: g.u32("peca")?,
            pos: g.point("pos")?,
            tick: g.u32("tick")?,
            hold: read_seen_hold(&g)?,
        });
    }
    let in_view = |id: u32| pieces.binary_search_by_key(&id, |q| q.piece).is_ok();
    if !increasing(marks.iter().map(|m| m.piece)) || marks.iter().any(|m| in_view(m.piece)) {
        return Err(WireError::BadValue("marcas"));
    }
    Ok(View {
        audience,
        tick: f.u32("tick")?,
        mode: match f.word("modo", &["pgr", "simplificado"])? {
            0 => Mode::Pgr,
            _ => Mode::Simplified,
        },
        pieces,
        doors,
        marks,
        floor: if f.has("chao") {
            Some(floor::read(f.get("chao")?)?)
        } else {
            None
        },
        objects: if f.has("objetos") {
            let list = read_known_objects(f.list("objetos")?)?;
            // a lista vazia não se escreve
            if list.is_empty() {
                return Err(WireError::BadValue("objetos"));
            }
            list
        } else {
            Vec::new()
        },
    })
}

// ---------------------------------------------------------------------------------------------------------------
// O lote da vista (ADR 0018, fatia b)

/// O maior texto de um lote lido, em bytes: a vista inteira (até [`MAX_VIEW_BYTES`]) ou a diferença, mais a
/// narração de uma intenção.
pub const MAX_BATCH_BYTES: usize = 8 * 1024 * 1024;

/// Os eventos que a narração do lote pode trazer.
const NARRATED: [&str; 5] = ["movida", "relogio", "ordem", "entrada", "tick"];

fn write_change(o: &mut Out, c: &Change) {
    o.open().key("op");
    match c {
        Change::Tick(t) => {
            o.word("tick").key("tick").int(i64::from(*t));
        }
        Change::Vanished(id) => {
            o.word("sumiu").key("peca").int(i64::from(*id));
        }
        Change::Appeared(q) => {
            o.word("apareceu").key("peca");
            write_seen(o, q);
        }
        Change::Changed(q) => {
            o.word("mudou").key("peca");
            write_seen(o, q);
        }
        Change::Unmarked(id) => {
            o.word("sem_marca").key("peca").int(i64::from(*id));
        }
        Change::Marked(m) => {
            o.word("marca").key("peca").int(i64::from(m.piece));
            o.key("pos").point(m.pos).key("tick").int(i64::from(m.tick));
            write_seen_hold(o, m.hold);
        }
        Change::Doors(list) => {
            o.word("portas").key("portas");
            write_doors(o, list);
        }
        Change::Floor(gain) => {
            o.word("chao").key("chao");
            floor::write_gain(o, gain);
        }
        Change::Objects(list) => {
            o.word("objetos").key("objetos");
            write_known_objects(o, list);
        }
    }
    o.close();
}

fn audience_word(a: Audience) -> &'static str {
    match a {
        Audience::Players => "jogadores",
    }
}

fn write_batch(o: &mut Out, b: &ViewBatch) {
    o.open().key("v").int(i64::from(VIEW_VERSION));
    match b {
        ViewBatch::Diff {
            audience,
            changes,
            narration,
        } => {
            o.key("tipo").word("diferenca");
            o.key("audiencia").word(audience_word(*audience));
            o.key("diferenca").list();
            for c in changes {
                write_change(o, c);
            }
            o.end().key("narracao").list();
            for k in narration {
                o.open();
                write_kind(o, k, false);
                o.close();
            }
            o.end();
        }
        ViewBatch::Whole(v) => {
            o.key("tipo").word("vista");
            o.key("audiencia").word(audience_word(v.audience));
            o.key("vista");
            write_view(o, v);
        }
    }
    o.close();
}

/// O lote em texto canônico.
pub fn batch_to_json(b: &ViewBatch) -> Result<String, WireError> {
    let mut o = Out::default();
    write_batch(&mut o, b);
    o.done()
}

fn read_change(v: &Json) -> Result<Change, WireError> {
    let Json::Object(list) = v else {
        return Err(WireError::WrongType("mudanca"));
    };
    let op = match list.iter().find(|(k, _)| k == "op") {
        None => return Err(WireError::MissingField("op")),
        Some((_, Json::Str(s))) => s.as_str(),
        Some(_) => return Err(WireError::WrongType("op")),
    };
    let keys: &[&str] = match op {
        "tick" => &["tick"],
        "sumiu" | "apareceu" | "mudou" | "sem_marca" => &["peca"],
        "marca" => &["peca", "pos", "tick", "no_alto"],
        "portas" => &["portas"],
        "chao" => &["chao"],
        "objetos" => &["objetos"],
        _ => return Err(WireError::BadValue("op")),
    };
    let f = Fields::of(v, "mudanca", &["op"], keys)?;
    Ok(match op {
        "tick" => Change::Tick(f.u32("tick")?),
        "sumiu" => Change::Vanished(f.u32("peca")?),
        "apareceu" => Change::Appeared(read_seen(f.get("peca")?)?),
        "mudou" => Change::Changed(read_seen(f.get("peca")?)?),
        "sem_marca" => Change::Unmarked(f.u32("peca")?),
        "marca" => Change::Marked(LastSeen {
            piece: f.u32("peca")?,
            pos: f.point("pos")?,
            tick: f.u32("tick")?,
            hold: read_seen_hold(&f)?,
        }),
        "objetos" => Change::Objects(read_known_objects(f.list("objetos")?)?),
        "chao" => Change::Floor(floor::read_gain(f.get("chao")?)?),
        _ => Change::Doors(read_doors(f.list("portas")?)?),
    })
}

/// Lê um lote, com até [`MAX_BATCH_BYTES`], pelas grafias da versão 1. Recusa a diferença fora da ordem canônica ou
/// com a mesma peça (ou a mesma marca) em dois grupos ([`canonical`]), a diferença vazia
/// (sem mudança e sem narração), o evento que a narração não traz, e a vista inteira de outra audiência.
pub fn batch_from_json(text: &str) -> Result<ViewBatch, WireError> {
    let v = json::parse_strict(text, MAX_BATCH_BYTES)?;
    let Json::Object(list) = &v else {
        return Err(WireError::WrongType("lote"));
    };
    let tipo = match list.iter().find(|(k, _)| k == "tipo") {
        None => return Err(WireError::MissingField("tipo")),
        Some((_, Json::Str(s))) => s.as_str(),
        Some(_) => return Err(WireError::WrongType("tipo")),
    };
    let rest: &[&str] = match tipo {
        "diferenca" => &["diferenca", "narracao"],
        "vista" => &["vista"],
        _ => return Err(WireError::BadValue("tipo")),
    };
    let f = Fields::of(&v, "lote", &["v", "tipo", "audiencia"], rest)?;
    match f.get("v")? {
        Json::Int(n) if *n == i64::from(VIEW_VERSION) => {}
        Json::Int(_) => return Err(WireError::Version),
        _ => return Err(WireError::WrongType("v")),
    }
    f.word("audiencia", &["jogadores"])?;
    let audience = Audience::Players;
    if tipo == "vista" {
        let view = read_view(f.get("vista")?)?;
        if view.audience != audience {
            return Err(WireError::BadValue("vista"));
        }
        return Ok(ViewBatch::Whole(view));
    }
    let mut changes = Vec::new();
    for c in f.list("diferenca")? {
        changes.push(read_change(c)?);
    }
    if !canonical(&changes) {
        return Err(WireError::BadValue("diferenca"));
    }
    let mut narration = Vec::new();
    for e in f.list("narracao")? {
        let Some(name) = peek(e, "tipo") else {
            return Err(WireError::MissingField("tipo"));
        };
        if !NARRATED.contains(&name) {
            return Err(WireError::BadValue("tipo"));
        }
        narration.push(kind_from(e, name, &["tipo"], false)?);
    }
    if changes.is_empty() && narration.is_empty() {
        return Err(WireError::BadValue("lote"));
    }
    Ok(ViewBatch::Diff {
        audience,
        changes,
        narration,
    })
}

// ---------------------------------------------------------------------------------------------------------------
// Os códigos das recusas e dos erros

fn clock_code(r: ClockRefusal) -> &'static str {
    match r {
        ClockRefusal::UnknownPiece => "fora_do_relogio",
        ClockRefusal::Busy(_) => "ocupada",
        ClockRefusal::AttackAfterGiveUp => "ataque_depois_de_desistir",
        ClockRefusal::WindupDoesNotReact => "preparo_nao_reage",
        ClockRefusal::BeforeFirstAction => "antes_da_primeira_acao",
        ClockRefusal::OneOffBeatPerAction => "uma_fora_de_hora_por_acao",
        ClockRefusal::NoOffBeatNow(_) => "sem_fora_de_hora_agora",
        ClockRefusal::NoAction => "sem_acao",
        ClockRefusal::NotEntered => "nao_entrou",
        ClockRefusal::NotDelayable(_) => "nao_atrasa",
        ClockRefusal::PastTheWindup(_) => "depois_do_preparo",
        ClockRefusal::BetweenBlows => "entre_golpes",
        ClockRefusal::JumpCannotStop => "salto_nao_para",
        ClockRefusal::OnlyInPgr => "so_no_pgr",
        ClockRefusal::NotInBlow(_) => "fora_do_golpe",
        ClockRefusal::NoTicks => "sem_ticks",
        ClockRefusal::TooLong => "longa_demais",
        ClockRefusal::ChargeNeedsMelee => "investida_corpo_a_corpo",
        ClockRefusal::DoorByOrder => "porta_pela_ordem",
        ClockRefusal::OneActionTick => "um_tick_de_acao",
    }
}

fn door_code(r: DoorRefusal) -> &'static str {
    match r {
        DoorRefusal::NotAnOpening => "nao_e_abertura",
        DoorRefusal::MasterOpens => "so_o_mestre_abre",
        DoorRefusal::AlreadyOpen => "ja_aberta",
        DoorRefusal::AlreadyClosed => "ja_fechada",
        DoorRefusal::MasterReveals => "so_o_mestre_revela",
        DoorRefusal::NotSecret => "nao_e_secreta",
        DoorRefusal::AlreadyRevealed => "ja_revelada",
        DoorRefusal::Shut => "esta_fechada",
        DoorRefusal::TooHigh => "alta_demais",
        DoorRefusal::TooNarrow => "nao_cabe",
        DoorRefusal::Locked => "trancada",
        DoorRefusal::Broken => "quebrada",
        DoorRefusal::LockNeedsShut => "so_fechada_se_tranca",
        DoorRefusal::BadNumbers => "numeros",
        DoorRefusal::Unchanged => "sem_mudanca",
        DoorRefusal::NoKey => "sem_chave",
        DoorRefusal::NotTheBlow => "fora_do_golpe",
        DoorRefusal::BlowsSpent => "golpes_dados",
    }
}

/// O código estável da recusa, em português com sublinhado. A peça de outro e a que não existe dão o mesmo
/// código para o jogador (`nao_e_sua`), e a porta secreta escondida o do muro comum, na porta
/// (`porta_nao_e_abertura`) e no caminho (`bloqueado`).
pub fn refusal_code(r: &Refusal) -> String {
    let plain = match r {
        Refusal::Clock(c) => return format!("relogio_{}", clock_code(*c)),
        Refusal::Object(e) => return format!("objeto_{}", e.code()),
        Refusal::Door(d) => return format!("porta_{}", door_code(*d)),
        Refusal::Move(m) => return format!("passo_{}", move_refusal_word(*m)),
        Refusal::MapMismatch => "mapa_errado",
        Refusal::MasterOnly => "so_mestre",
        Refusal::NotYours => "nao_e_sua",
        Refusal::UnknownPiece => "peca_desconhecida",
        Refusal::Taken => "numero_ocupado",
        Refusal::TooMany => "tabuleiro_cheio",
        Refusal::BadPiece => "peca_invalida",
        Refusal::Occupied => "lugar_ocupado",
        Refusal::Moved => "peca_saiu_do_lugar",
        Refusal::BadRoute => "rota_invalida",
        Refusal::InCombat => "na_luta",
        Refusal::Blocked { .. } => "bloqueado",
        Refusal::OnAlly => "sobre_aliado",
        Refusal::Climb(_) => "subida",
        Refusal::TooLong => "longo_demais",
        Refusal::Reach => "nao_alcanca",
        Refusal::NeedsPiece => "sem_peca",
        Refusal::Overflow => "fim_da_numeracao",
        Refusal::AlreadyIn => "ja_na_luta",
        Refusal::Repeated => "repetida",
        Refusal::BadRoll => "rolagem_invalida",
        Refusal::BadOrder => "ordem_invalida",
        Refusal::NeedsHistory => "pede_historico",
        Refusal::BadHistory => "historico_quebrado",
        Refusal::OlderBase => "base_antiga",
        Refusal::NothingToUndo => "nada_a_desfazer",
        Refusal::NotLast => "nao_e_o_ultimo",
        Refusal::UndoUndo => "desfazer_desfeito",
        Refusal::TooManyToUndo => "desfazer_demais",
        Refusal::NothingToRedo => "nada_a_refazer",
        Refusal::LongHistory => "historia_longa",
        Refusal::TakenBy { .. } => "lugar_de_outra",
        Refusal::OffTheFloor => "fora_do_chao",
        Refusal::NothingToComplete => "nada_a_completar",
        Refusal::NotLastUndone => "nao_e_o_ultimo_desfeito",
        Refusal::AlreadyHidden => "ja_escondida",
        Refusal::AlreadyDown => "ja_caida",
        Refusal::AlreadyUp => "ja_de_pe",
        Refusal::SwarmStays => "enxame_nao_cai",
        Refusal::StandByGesture => "levantar_pelo_gesto",
        Refusal::NotHidden => "nao_escondida",
        Refusal::PlayerPiece => "peca_de_jogador",
        Refusal::AlreadyAlly => "ja_aliado",
        Refusal::NotAlly => "nao_aliado",
        Refusal::InGap => "vao_ocupado",
        Refusal::NoWay => "sem_passagem",
        Refusal::NoHp => "sem_vida",
        Refusal::BadHp => "vida_fora_do_limite",
        Refusal::SameHp => "vida_igual",
        Refusal::BadCondition => "condicao_invalida",
        Refusal::TooManyConditions => "condicoes_demais",
        Refusal::SameCondition => "condicao_igual",
        Refusal::NoCondition => "sem_condicao",
        Refusal::SameStaysUp => "nao_desmaia_igual",
        Refusal::Fainted => "desmaiada",
        Refusal::SameFoesShown => "vida_dos_inimigos_igual",
    };
    plain.to_string()
}

/// O código estável do erro de aplicar.
pub fn apply_code(e: ApplyError) -> &'static str {
    match e {
        ApplyError::Version => "versao",
        ApplyError::Seq => "fora_de_ordem",
        ApplyError::MapMismatch => "mapa_errado",
        ApplyError::Mismatch => "nao_casa",
        ApplyError::NeedsHistory => "pede_historico",
        ApplyError::OlderBase => "base_antiga",
    }
}

fn board_code(e: BoardError) -> &'static str {
    match e {
        BoardError::MapMismatch => "mapa_errado",
        _ => "instantaneo_invalido",
    }
}

fn wire_code(e: WireError) -> &'static str {
    match e {
        WireError::Unsafe => "numero_grande",
        _ => "json_invalido",
    }
}

// ---------------------------------------------------------------------------------------------------------------
// As chamadas

/// Uma falha das chamadas: a chave da resposta (`recusa` ou `erro`), o código e a frase.
#[derive(Debug)]
struct Fail {
    code: String,
    phrase: String,
}

impl Fail {
    fn new(code: &str, phrase: impl fmt::Display) -> Self {
        Self {
            code: code.to_string(),
            phrase: phrase.to_string(),
        }
    }

    fn json(&self, key: &str) -> String {
        let mut o = Out::default();
        o.open()
            .key(key)
            .word(&self.code)
            .key("frase")
            .word(&self.phrase);
        o.close();
        o.s
    }
}

impl From<WireError> for Fail {
    fn from(e: WireError) -> Self {
        Self::new(wire_code(e), e)
    }
}

impl From<BoardError> for Fail {
    fn from(e: BoardError) -> Self {
        Self::new(board_code(e), e)
    }
}

impl From<Refusal> for Fail {
    fn from(r: Refusal) -> Self {
        Self::new(&refusal_code(&r), r)
    }
}

impl From<ApplyError> for Fail {
    fn from(e: ApplyError) -> Self {
        Self::new(apply_code(e), e)
    }
}

fn read_map(map_json: &str) -> Result<Map, Fail> {
    Map::from_json(map_json).map_err(|e| Fail::new("mapa_invalido", e))
}

fn read_role(role: &str) -> Result<Role, Fail> {
    role_from_text(role).ok_or_else(|| {
        Fail::new(
            "papel_invalido",
            "o papel é mestre ou jogador: com o número do membro",
        )
    })
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Os bytes em base64 padrão, com `=` no fim.
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0_u32, |n, (i, &b)| n | (u32::from(b) << (16 - 8 * i)));
        for i in 0..4 {
            if i <= c.len() {
                out.push(char::from(B64[((n >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// O hash do estado em 16 dígitos hexadecimais minúsculos (o `u64` não cabe no número do JavaScript).
pub fn hash_text(b: &Board) -> String {
    format!("{:016x}", b.hash())
}

/// Escreve o `hash` e o `instantaneo` do estado no objeto aberto.
fn write_state(o: &mut Out, b: &Board) -> Result<(), Fail> {
    let bytes = b.encode()?;
    o.key("hash").word(&hash_text(b));
    o.key("instantaneo").word(&base64(&bytes));
    Ok(())
}

fn finish(o: Out) -> Result<String, Fail> {
    o.done().map_err(Fail::from)
}

/// O combate novo no mapa: `system` é `pgr` ou `simplificado`. Devolve `{"hash","instantaneo"}`, ou
/// `{"recusa","frase"}`.
pub fn new_combat(map_json: &str, system: &str) -> String {
    let run = || -> Result<String, Fail> {
        let map = read_map(map_json)?;
        let mode = match system {
            "pgr" => Mode::Pgr,
            "simplificado" => Mode::Simplified,
            _ => {
                return Err(Fail::new(
                    "sistema_invalido",
                    "o sistema é pgr ou simplificado",
                ));
            }
        };
        let mut o = Out::default();
        o.open();
        write_state(&mut o, &Board::new(&map, mode))?;
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("recusa"))
}

/// A intenção de quem pede (`role`, [`role_from_text`]) no estado do instantâneo: valida, aplica e devolve
/// `{"eventos":[...],"hash","instantaneo"}`, com os eventos novos e o estado depois deles, ou
/// `{"recusa","frase"}`. A intenção `desfazer` vai por [`undo`].
///
/// O evento que a leitura recusaria pelo tamanho ([`MAX_JSON_BYTES`]) dá `evento_grande`, sem estado novo.
pub fn intent(snapshot: &[u8], map_json: &str, role: &str, intent_json: &str) -> String {
    let call = (snapshot, map_json, role, intent_json);
    intent_within(call, None, MAX_JSON_BYTES)
}

/// A [`intent`] com a vista dos jogadores que o servidor guardou (`view_json`, como a `previous_json` da [`view`]) e a chave do
/// combate. Ao fechar o Tick e ao completar a ação, a peça que só sabe o que o grupo sabe persegue pelo chão que está na vista
/// (ADR 0025). Sem o chão nela, a resposta é a da [`intent`], byte a byte. A vista que não se lê dá `vista_invalida`. Só se lê se alguma
/// peça que se move persegue outra: nos outros pedidos, qualquer texto dá a resposta da [`intent`].
pub fn intent_seen(
    snapshot: &[u8],
    map_json: &str,
    role: &str,
    intent_json: &str,
    key_hex: &str,
    view_json: &str,
) -> String {
    let call = (snapshot, map_json, role, intent_json);
    intent_within(call, Some((key_hex, view_json)), MAX_JSON_BYTES)
}

/// O chão que o grupo já viu, pela vista guardada; nada, se ela não o traz.
fn read_floor(
    view_json: &str,
    key: &Key,
    map: &Map,
) -> Result<Option<super::floor::SeenFloor>, Fail> {
    Ok(match read_previous(view_json, key, Audience::Players)? {
        (Some(v), _) => v.floor,
        (None, true) => Some(super::floor::SeenFloor::new(map)),
        (None, false) => None,
    })
}

fn intent_within(
    (snapshot, map_json, role, intent_json): (&[u8], &str, &str, &str),
    seen: Option<(&str, &str)>,
    cap: usize,
) -> String {
    let run = || -> Result<String, Fail> {
        let role = read_role(role)?;
        let map = read_map(map_json)?;
        let mut board = Board::read(snapshot, &map)?;
        let intent = intent_from_json(intent_json)?;
        // a leitura da vista com o chão pesa: só quem persegue a paga
        let floor = match seen {
            Some((key, view)) if super::intent::moves_a_chaser(&board, &intent) => {
                read_floor(view, &read_key(key)?, &map)?
            }
            _ => None,
        };
        let events = match &floor {
            Some(floor) => super::validate_seen(&board, &map, role, &intent, floor)?,
            None => super::validate(&board, &map, role, &intent)?,
        };
        let mut o = Out::default();
        o.open().key("eventos").list();
        for e in &events {
            write_kept(&mut o, e, cap)?;
            super::apply(&mut board, &map, e)?;
        }
        o.end();
        write_state(&mut o, &board)?;
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("recusa"))
}

/// O teto do texto da intenção do jogador, em bytes (ADR 0018, item 11, fatia c5). A maior intenção que vale é a
/// rota de [`super::ROUTE_MAX`] pontos (a `mover`, a `mover_fora_de_hora` ou a ordem de ir por um caminho), que no
/// texto canônico, com os pontos nos extremos do mapa ([`crate::geometry::COORD_MAX`]), dá menos de 4.500 bytes: o
/// teto é quase o dobro. O jogador é menos confiável que o Mestre: o teto dele é bem menor que o [`MAX_JSON_BYTES`]
/// e vem antes de ler o mapa e o instantâneo.
pub const MAX_PLAYER_INTENT_BYTES: usize = 8 * 1024;

/// O código e a frase que o jogador recebe quando a falha é do servidor (o papel, a chave, o mapa, o instantâneo):
/// o motivo de verdade fica só na resposta ao servidor.
const SERVER_FAULT: (&str, &str) = (
    "erro_do_servidor",
    "o servidor não conseguiu atender a intenção agora",
);

/// O que o jogador pede pela porta dele ([`player_intent`] e [`preview`]): mover, a ordem (nos quatro tipos), virar e
/// a porta. O que é do relógio (declarar, desistir, a ação fora de hora e andar fora de hora) é o Mestre quem declara,
/// e dá `mestre_declara` só pela intenção lida, sem olhar o estado: a resposta é a mesma, exista a peça ou não. O
/// que já era só do Mestre segue para o [`super::validate`], que dá `so_mestre`. Uma intenção ou uma ordem nova não
/// compila aqui até alguém dizer se o jogador pode.
fn player_asks(intent: &Intent) -> Result<(), Fail> {
    match intent {
        Intent::Move { .. }
        | Intent::Order {
            order:
                Order::GoTo { .. }
                | Order::GoAlong { .. }
                | Order::Use { .. }
                | Order::Approach { .. }
                | Order::Follow { .. }
                // quem a recusa ao jogador é o motor, como o que é só do Mestre
                | Order::Climb { .. },
            ..
        }
        | Intent::Face { .. }
        | Intent::Door { .. }
        | Intent::StrikeDoor { price: None, .. }
        | Intent::StrikeObject { price: None, .. }
        | Intent::Stand {
            how: Rise::Action, ..
        } => Ok(()),
        // só do Mestre: o `validate` recusa
        Intent::Place { .. }
        | Intent::PlaceHidden { .. }
        | Intent::Remove { .. }
        | Intent::Reposition { .. }
        | Intent::Hide { .. }
        | Intent::Show { .. }
        | Intent::Ally { .. }
        | Intent::Unally { .. }
        | Intent::Down { .. }
        | Intent::PlaceWithHp { .. }
        | Intent::PlaceClimber { .. }
        | Intent::Hp { .. }
        | Intent::AdjustHp { .. }
        | Intent::ShowFoes { .. }
        | Intent::StaysUp { .. }
        | Intent::Condition { .. }
        | Intent::Stand { how: Rise::Now, .. }
        | Intent::Delay { .. }
        | Intent::Dropped { .. }
        | Intent::NoTarget { .. }
        | Intent::Fall { .. }
        | Intent::Initiative { .. }
        | Intent::AdjustDoor { .. }
        | Intent::AddObject { .. }
        | Intent::ArrangeObject { .. }
        | Intent::RemoveObject { .. }
        | Intent::CloseTick
        | Intent::Undo { .. }
        | Intent::Restore { .. }
        | Intent::UndoPiece { .. }
        | Intent::RedoPiece { .. }
        | Intent::Complete { .. } => Ok(()),
        Intent::Declare { .. }
        | Intent::GiveUp { .. }
        | Intent::OffBeat { .. }
        | Intent::StrikeDoor { price: Some(_), .. }
        | Intent::StrikeObject { price: Some(_), .. }
        | Intent::Stand {
            how: Rise::OffBeat, ..
        }
        | Intent::OffBeatMove { .. } => Err(Fail::new(
            "mestre_declara",
            "quem declara é o Mestre: diga a ele o que a sua peça faz",
        )),
    }
}

/// A resposta da falha: o código e a frase para o servidor e, em `jogador`, o que vai ao jogador.
fn reply_both(server: &Fail, player: &Fail) -> String {
    let mut o = Out::default();
    o.open()
        .key("recusa")
        .word(&server.code)
        .key("frase")
        .word(&server.phrase)
        .key("jogador")
        .open()
        .key("recusa")
        .word(&player.code)
        .key("frase")
        .word(&player.phrase)
        .close();
    o.close();
    o.s
}

/// A intenção do jogador (ADR 0018, item 11, fatia c5), como ela chega do navegador: nos números de peça da
/// audiência `jogadores` (a peça, a do `porta`, o `alvo` da ordem, que a chave do combate, `key_hex`, leva de volta
/// aos do motor) e com a porta no número do mapa dos jogadores. `role` é o `jogador:N` que o banco deu.
///
/// Aceita, devolve `{"eventos":[...],"hash","instantaneo","jogador":{"ok":true}}`: os eventos nos números do motor e
/// o estado depois deles são do servidor (para gravar e para o `filtrar`), e ao jogador vai só o `jogador`; ele vê
/// o efeito pelo lote. Recusada, `{"recusa","frase","jogador":{"recusa","frase"}}`, com o mesmo código e a mesma
/// frase nos dois quando a recusa vem da intenção (a leitura, o teto [`MAX_PLAYER_INTENT_BYTES`], com
/// `intencao_grande`, o que só o Mestre declara, com `mestre_declara`, e as regras do [`super::validate`]), e `erro_do_servidor` no `jogador` quando a falha é do
/// servidor (`papel_invalido`, `nao_e_jogador` para o papel `mestre`, `chave_invalida`, o mapa, o instantâneo).
/// Nenhuma recusa carrega número de peça, e a peça que não existe e a que o jogador não vê dão a mesma.
///
/// O evento que não caberia (`evento_grande`, como no [`intent`]) é falha do servidor para o jogador, que não ouve o motivo.
pub fn player_intent(
    snapshot: &[u8],
    map_json: &str,
    role: &str,
    intent_json: &str,
    key_hex: &str,
) -> String {
    let call = (snapshot, map_json, role, intent_json);
    player_intent_within(call, key_hex, "", MAX_JSON_BYTES)
}

/// A [`player_intent`] com a vista que o servidor guardou (`view_json`, como a `previous_json` da [`view`]: o texto dela, `""` ou
/// `chao`). Se o chão vai nela, vale o [`super::validate_seen`]: o que o grupo não viu do chão não recusa nem muda o preço. Sem ele, a
/// resposta é a da [`player_intent`], byte a byte. A vista que não se lê é falha do servidor (`vista_invalida`). Só o pedido que
/// olha o chão ([`super::asks_floor`]) a lê: nos outros, qualquer texto dá a resposta da [`player_intent`].
pub fn player_intent_seen(
    snapshot: &[u8],
    map_json: &str,
    role: &str,
    intent_json: &str,
    key_hex: &str,
    view_json: &str,
) -> String {
    let call = (snapshot, map_json, role, intent_json);
    player_intent_within(call, key_hex, view_json, MAX_JSON_BYTES)
}

fn player_intent_within(
    (snapshot, map_json, role, intent_json): (&[u8], &str, &str, &str),
    key_hex: &str,
    view_json: &str,
    cap: usize,
) -> String {
    let fault = Fail::new(SERVER_FAULT.0, SERVER_FAULT.1);
    let server = |f: Fail| reply_both(&f, &fault);
    let player = |f: Fail| reply_both(&f, &f);
    let role = match read_role(role) {
        Ok(r @ Role::Player(_)) => r,
        Ok(Role::Master) => {
            return server(Fail::new(
                "nao_e_jogador",
                "a chamada é a do jogador; o Mestre usa a intencao",
            ));
        }
        Err(f) => return server(f),
    };
    let key = match read_key(key_hex) {
        Ok(k) => k,
        Err(f) => return server(f),
    };
    if intent_json.len() > MAX_PLAYER_INTENT_BYTES {
        return player(Fail::new(
            "intencao_grande",
            format!("a intenção passa de {MAX_PLAYER_INTENT_BYTES} bytes"),
        ));
    }
    let intent = match intent_from_json(intent_json) {
        Ok(i) => i,
        Err(e) => return player(e.into()),
    };
    if let Err(f) = player_asks(&intent) {
        return player(f);
    }
    let map = match read_map(map_json) {
        Ok(m) => m,
        Err(f) => return server(f),
    };
    let mut board = match Board::read(snapshot, &map) {
        Ok(b) => b,
        Err(e) => return server(e.into()),
    };
    let intent = renumber_intent(&intent, &|n| to_engine(&key, Audience::Players, n));
    // a leitura da vista com o chão pesa mais que o resto do pedido: só quem olha o chão a paga
    let view_json = if super::asks_floor(&intent) {
        view_json
    } else {
        ""
    };
    let floor = match read_floor(view_json, &key, &map) {
        Ok(floor) => floor,
        Err(f) => return server(f),
    };
    let answer = match &floor {
        Some(floor) => super::validate_seen(&board, &map, role, &intent, floor),
        None => super::validate(&board, &map, role, &intent),
    };
    let events = match answer {
        Ok(events) => events,
        // o `Board::read` já confere o mapa; o braço fica para o caso de o `validate` passar a conferir mais
        Err(r @ Refusal::MapMismatch) => return server(r.into()),
        Err(r) => return player(r.into()),
    };
    let mut o = Out::default();
    o.open().key("eventos").list();
    for e in &events {
        if let Err(f) = write_kept(&mut o, e, cap) {
            return server(f);
        }
        if let Err(err) = super::apply(&mut board, &map, e) {
            return server(err.into());
        }
    }
    o.end();
    if let Err(f) = write_state(&mut o, &board) {
        return server(f);
    }
    o.key("jogador").open().key("ok").flag(true).close();
    o.close();
    finish(o).unwrap_or_else(server)
}

/// A prévia do jogador (ADR 0018, item 11, fatia c3; [`super::preview`]): a intenção `intent_json` de quem pede
/// (`role`) pela vista que o navegador tem (`view_json`, nos números que ela traz, e a intenção nos mesmos) e pelo
/// mapa dos jogadores (`players_map_json`). Devolve `{"eventos":[...]}`, os eventos sem `v` e sem `seq`, como na
/// narração, ou `{"recusa","frase"}`, a mesma do servidor fora das divergências aceitas. A vista que não se lê
/// dá `vista_invalida`.
pub fn preview(view_json: &str, players_map_json: &str, role: &str, intent_json: &str) -> String {
    let run = || -> Result<String, Fail> {
        let role = read_role(role)?;
        let map = read_map(players_map_json)?;
        let view = view_from_json(view_json).map_err(|e| Fail::new("vista_invalida", e))?;
        let intent = intent_from_json(intent_json)?;
        if matches!(role, Role::Player(_)) {
            player_asks(&intent)?;
        }
        let kinds = super::preview::preview(&view, &map, role, &intent)?;
        let mut o = Out::default();
        o.open().key("eventos").list();
        for k in &kinds {
            o.open();
            write_kind(&mut o, k, true);
            o.close();
        }
        o.end();
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("recusa"))
}

/// O Mestre desfaz o evento `seq` (o último que ainda vale): `base` é o instantâneo do começo de um Tick, ou o do
/// combate novo, e `log_json` a lista dos eventos depois dele ([`log_from_json`]). Devolve
/// `{"eventos":[desfeito],"hash","instantaneo"}`, ou `{"recusa","frase"}`.
pub fn undo(base: &[u8], map_json: &str, role: &str, log_json: &str, seq: u64) -> String {
    let run = || -> Result<String, Fail> {
        let role = read_role(role)?;
        undo_reply(
            base,
            map_json,
            role,
            log_json,
            &Intent::Undo { seq, until: None },
        )
    };
    run().unwrap_or_else(|f| f.json("recusa"))
}

/// O desfazer e o refazer pela intenção, como ela chega do navegador (`{"v":1,"tipo":"desfazer","evento":seq}`, com
/// `"ate":seq` se são vários, ou `{"v":1,"tipo":"restaurar","evento":seq}`): a chamada do servidor, que assim não passa o `seq` como número. A ordem da conferência: a leitura
/// estrita da intenção, o tipo (outra intenção dá `nao_e_desfazer`), o papel (só o Mestre) e as regras de [`undo`]
/// (que dá a mesma resposta) ou do `restore` do motor.
pub fn undo_by_intent(
    base: &[u8],
    map_json: &str,
    role: &str,
    log_json: &str,
    intent_json: &str,
) -> String {
    let run = || -> Result<String, Fail> {
        let intent = intent_from_json(intent_json)?;
        if !matches!(
            intent,
            Intent::Undo { .. }
                | Intent::Restore { .. }
                | Intent::UndoPiece { .. }
                | Intent::RedoPiece { .. }
        ) {
            return Err(Fail::new(
                "nao_e_desfazer",
                "a chamada desfazer pede a intenção desfazer ou restaurar",
            ));
        }
        let role = read_role(role)?;
        if role != Role::Master {
            return Err(Refusal::MasterOnly.into());
        }
        undo_reply(base, map_json, role, log_json, &intent)
    };
    run().unwrap_or_else(|f| f.json("recusa"))
}

fn undo_reply(
    base: &[u8],
    map_json: &str,
    role: Role,
    log_json: &str,
    intent: &Intent,
) -> Result<String, Fail> {
    let map = read_map(map_json)?;
    let base = Board::read(base, &map)?;
    // antes de ler o histórico: é a leitura que custa
    if matches!(intent, Intent::UndoPiece { .. } | Intent::RedoPiece { .. })
        && log_json.len() > PIECE_LOG_BYTES_MAX
    {
        return Err(Refusal::LongHistory.into());
    }
    let log = log_from_json(log_json)?;
    let (events, board) = match *intent {
        Intent::Undo { seq, until } => super::undo(&base, &map, role, &log, seq, until)?,
        Intent::Restore { seq } => super::restore(&base, &map, role, &log, seq)?,
        Intent::UndoPiece { piece } => super::undo_piece(&base, &map, role, &log, piece)?,
        Intent::RedoPiece { piece } => super::redo_piece(&base, &map, role, &log, piece)?,
        _ => return Err(Refusal::NeedsHistory.into()),
    };
    let mut o = Out::default();
    o.open().key("eventos").list();
    for event in &events {
        write_kept(&mut o, event, MAX_JSON_BYTES)?;
    }
    o.end();
    write_state(&mut o, &board)?;
    o.close();
    finish(o)
}

/// Refaz o estado a partir do `base` com a lista dos eventos depois dele, pulando os desfeitos: para quando o
/// instantâneo gravado não bate com o último `seq`. Devolve `{"hash","instantaneo"}`, ou `{"erro","frase"}`.
pub fn replay(base: &[u8], map_json: &str, log_json: &str) -> String {
    let run = || -> Result<String, Fail> {
        let map = read_map(map_json)?;
        let base = Board::read(base, &map)?;
        let log = log_from_json(log_json)?;
        let board = super::replay(&base, &map, &log)?;
        let mut o = Out::default();
        o.open();
        write_state(&mut o, &board)?;
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

/// Aplica um evento ao estado do instantâneo, para o Mestre e para a conferência (o navegador do jogador espera a
/// frente 3, com o mapa dos jogadores). Devolve `{"hash","instantaneo"}`, ou `{"erro","frase"}`.
pub fn apply(snapshot: &[u8], map_json: &str, event_json: &str) -> String {
    let run = || -> Result<String, Fail> {
        let map = read_map(map_json)?;
        let mut board = Board::read(snapshot, &map)?;
        let event = event_from_json(event_json)?;
        super::apply(&mut board, &map, &event)?;
        let mut o = Out::default();
        o.open();
        write_state(&mut o, &board)?;
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

fn read_audience(a: &str) -> Result<Audience, Fail> {
    match a {
        "jogadores" => Ok(Audience::Players),
        _ if matches!(role_from_text(a), Some(Role::Player(_))) => Err(Fail::new(
            "audiencia_reservada",
            "a audiência de um jogador só fica para depois (ADR 0018)",
        )),
        _ => Err(Fail::new(
            "audiencia_invalida",
            "a vista é da audiência jogadores; o Mestre vê o estado inteiro",
        )),
    }
}

/// A chave do combate (ADR 0018, item 13): 32 dígitos hexadecimais minúsculos. A frase do erro não repete o
/// texto recebido.
fn read_key(text: &str) -> Result<Key, Fail> {
    Key::from_hex(text).ok_or_else(|| {
        Fail::new(
            "chave_invalida",
            "a chave do combate tem 32 dígitos hexadecimais minúsculos",
        )
    })
}

/// A palavra que, no lugar da vista anterior, pede a vista sem memória e com o chão visto.
const FLOOR_FROM_NOTHING: &str = "chao";

/// A vista anterior guardada, nos números da audiência, de volta aos números do motor, e se o chão vai na nova.
fn read_previous(
    previous_json: &str,
    key: &Key,
    audience: Audience,
) -> Result<(Option<View>, bool), Fail> {
    if previous_json.is_empty() || previous_json == FLOOR_FROM_NOTHING {
        return Ok((None, !previous_json.is_empty()));
    }
    let v = view_from_json(previous_json).map_err(|e| Fail::new("vista_invalida", e))?;
    let v = renumber_view(&v, &|n| to_engine(key, audience, n));
    let floor = v.floor.is_some();
    Ok((Some(v), floor))
}

/// O que a projeção sabe de antes, pelo [`read_previous`].
fn memory((previous, floor): &(Option<View>, bool)) -> Memory<'_> {
    match (previous, floor) {
        (Some(v), _) => Memory::View(v),
        (None, true) => Memory::Floor,
        (None, false) => Memory::Nothing,
    }
}

/// O mapa dos jogadores no estado do instantâneo (ADR 0018, item 12): as secretas não reveladas viram muro,
/// juntas aos vizinhos, e as reveladas viram porta comum, com a numeração dos muros do mapa dos jogadores
/// ([`crate::door::Doors::players_map`]), a mesma que a vista, a prévia e a intenção do jogador usam. Devolve
/// `{"mapa":{...}}`, o texto do `mapa.json` na versão 3 ou 4 ([`Map::players_text`]: sem abertura, a 3, para a
/// versão não dizer que há secreta), ou `{"erro","frase"}` com `mapa_invalido`, `instantaneo_invalido` ou
/// `mapa_errado`. O estado das portas não vai no mapa (todas no estado inicial do
/// mapa): o grupo sabe o estado de agora pela vista.
pub fn players_map(snapshot: &[u8], map_json: &str) -> String {
    let run = || -> Result<String, Fail> {
        let map = read_map(map_json)?;
        let board = Board::read(snapshot, &map)?;
        let text = board.doors().players_map(&map).0.players_text();
        Ok(format!(r#"{{"mapa":{text}}}"#))
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

/// O [`players_map`] do combate em que o chão vai na vista: o mesmo mapa, sem nada que diga uma altura nem o terreno
/// ([`Map::without_floor`]).
pub fn players_map_without_floor(snapshot: &[u8], map_json: &str) -> String {
    let run = || -> Result<String, Fail> {
        let map = read_map(map_json)?;
        let board = Board::read(snapshot, &map)?;
        let players = board.doors().players_map(&map).0;
        let text = players.without_floor().players_text();
        Ok(format!(r#"{{"mapa":{text}}}"#))
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

/// A vista da audiência (`jogadores`) no estado do instantâneo, com a memória da vista anterior
/// (`previous_json`, a `vista` que esta chamada devolveu da última vez, ou `""` sem ela: a primeira vez, ou
/// quando o servidor a perdeu, e a vista sai sem memória; ou `chao`, também sem memória, no combate em que o chão
/// vai na vista. Com a vista anterior, é ela que diz se ele vai), nos números da audiência pela chave do combate
/// (`key_hex`, [`super::number`]). Devolve `{"vista","hash_visao"}`, ou `{"erro","frase"}`: a vista anterior que
/// não se lê dá `vista_invalida`, e o servidor pode chamar de novo sem ela; a chave fora da grafia dá
/// `chave_invalida`. A vista anterior é só a que o servidor guardou, nunca texto vindo do cliente (ADR 0018,
/// item 3).
pub fn view(
    snapshot: &[u8],
    map_json: &str,
    audience: &str,
    previous_json: &str,
    key_hex: &str,
) -> String {
    let run = || -> Result<String, Fail> {
        let audience = read_audience(audience)?;
        let key = read_key(key_hex)?;
        let map = read_map(map_json)?;
        let board = Board::read(snapshot, &map)?;
        let previous = read_previous(previous_json, &key, audience)?;
        let v = project_with(&board, &map, audience, memory(&previous));
        let v = renumber_view(&v, &|id| to_audience(&key, audience, id));
        let mut o = Out::default();
        o.open().key("vista");
        write_view(&mut o, &v);
        o.key("hash_visao").word(&view_hash_text(&v));
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

/// O lote da audiência depois dos eventos de uma intenção (ADR 0018, fatia b): `previous_json` é a vista que o
/// servidor guardou da última vez para a audiência (`""` sem ela, ou `chao`, como na [`view`]), `snapshot` o estado depois da intenção e
/// `events_json` a lista dos eventos dela, como a do histórico. Devolve `{"lote","vista","hash_visao"}`, com o
/// `lote` `null` quando não há o que mandar (o servidor não grava, e o `aseq` não anda), ou `{"erro","frase"}`.
/// Os números das peças são os da audiência, pela chave do combate (`key_hex`), como na [`view`]: a conta é
/// feita nos números do motor, e a vista nova e o lote saem renumerados. A vista anterior é só a que o servidor guardou, nunca texto vindo do cliente.
pub fn filter(
    previous_json: &str,
    snapshot: &[u8],
    map_json: &str,
    audience: &str,
    events_json: &str,
    key_hex: &str,
) -> String {
    let run = || -> Result<String, Fail> {
        let audience = read_audience(audience)?;
        let key = read_key(key_hex)?;
        let map = read_map(map_json)?;
        let board = Board::read(snapshot, &map)?;
        let previous = read_previous(previous_json, &key, audience)?;
        let events = log_from_json(events_json).map_err(|e| Fail::new("eventos_invalidos", e))?;
        let (batch, v) = filter_view(memory(&previous), &board, &map, audience, &events);
        let forward = |id| to_audience(&key, audience, id);
        let v = renumber_view(&v, &forward);
        let batch = batch.map(|b| renumber_batch(&b, &forward));
        let mut o = Out::default();
        o.open().key("lote");
        match &batch {
            Some(b) => write_batch(&mut o, b),
            None => {
                o.null();
            }
        }
        o.key("vista");
        write_view(&mut o, &v);
        o.key("hash_visao").word(&view_hash_text(&v));
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

/// O número que a audiência vê para a peça `piece` do motor, pela chave do combate: `{"numero"}`, ou
/// `{"erro","frase"}` com `audiencia_invalida`, `audiencia_reservada` ou `chave_invalida`. Para o servidor juntar
/// o nome e a arte da tabela (que guarda o número do motor) à peça da vista.
pub fn audience_number(key_hex: &str, audience: &str, piece: u32) -> String {
    let run = || -> Result<String, Fail> {
        let audience = read_audience(audience)?;
        let key = read_key(key_hex)?;
        let mut o = Out::default();
        o.open()
            .key("numero")
            .int(i64::from(to_audience(&key, audience, piece)));
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

/// A volta: a peça do motor que a audiência vê como `number`, para ler a intenção do jogador (fatia c). Devolve
/// `{"peca"}` para qualquer número, sem olhar o tabuleiro, ou `{"erro","frase"}` com `audiencia_invalida`,
/// `audiencia_reservada` ou `chave_invalida`. Quem decide se a peça existe é a intenção: para o jogador, a peça que
/// não existe e a de outro dão a mesma recusa (`nao_e_sua`), e assim o número de peça nenhuma e o de uma peça que
/// ele não vê dão a mesma resposta final.
pub fn piece_of_number(key_hex: &str, audience: &str, number: u32) -> String {
    let run = || -> Result<String, Fail> {
        let audience = read_audience(audience)?;
        let key = read_key(key_hex)?;
        let mut o = Out::default();
        o.open()
            .key("peca")
            .int(i64::from(to_engine(&key, audience, number)));
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

/// Aplica o lote à vista (a do navegador do jogador): devolve `{"vista","hash_visao"}`, ou `{"erro","frase"}` com
/// `vista_invalida`, `lote_invalido` ou `lote_nao_casa` (o navegador então pede a vista inteira).
pub fn apply_batch(view_json: &str, batch_json: &str) -> String {
    let run = || -> Result<String, Fail> {
        let v = view_from_json(view_json).map_err(|e| Fail::new("vista_invalida", e))?;
        let b = batch_from_json(batch_json).map_err(|e| Fail::new("lote_invalido", e))?;
        let v = apply_view_batch(&v, &b).map_err(|e| Fail::new("lote_nao_casa", e))?;
        let mut o = Out::default();
        o.open().key("vista");
        write_view(&mut o, &v);
        o.key("hash_visao").word(&view_hash_text(&v));
        o.close();
        finish(o)
    };
    run().unwrap_or_else(|f| f.json("erro"))
}

#[cfg(test)]
mod kept_tests {
    use super::*;

    const MAP: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}], "muros": [], "beiras": []}"#;
    const KEY: &str = "000102030405060708090a0b0c0d0e0f";
    const CLOSE: &str = r#"{"v":1,"tipo":"fechar_tick"}"#;

    fn unbase64(text: &str) -> Vec<u8> {
        let digit = |c: u8| match c {
            b'A'..=b'Z' => u32::from(c - b'A'),
            b'a'..=b'z' => u32::from(c - b'a') + 26,
            b'0'..=b'9' => u32::from(c - b'0') + 52,
            b'+' => 62,
            _ => 63,
        };
        let digits: Vec<u32> = text.bytes().filter(|&c| c != b'=').map(digit).collect();
        let mut out = Vec::new();
        for four in digits.chunks(4) {
            let n = four.iter().fold(0, |n, d| n << 6 | d) << (6 * (4 - four.len()));
            out.extend(n.to_be_bytes().iter().skip(1).take(four.len() - 1));
        }
        out
    }

    /// O campo `key`, um texto, da resposta.
    fn field<'a>(reply: &'a str, key: &str) -> &'a str {
        let (_, rest) = reply
            .split_once(&format!("\"{key}\":\""))
            .unwrap_or_default();
        rest.split('"').next().unwrap_or_default()
    }

    /// Os `eventos` da resposta, no texto compacto e no do `jsonb`.
    fn events(reply: &str) -> (String, String) {
        let (list, _) = reply.split_once(",\"hash\"").unwrap_or_default();
        let list = list.trim_start_matches("{\"eventos\":").to_owned();
        let spaced = list.replace(',', ", ").replace(':', ": ");
        (list, spaced)
    }

    /// A peça 1 do jogador e a 2 do Mestre, na luta, a 1 com a ordem de andar.
    fn fight() -> Vec<u8> {
        let mut now = unbase64(field(&new_combat(MAP, "pgr"), "instantaneo"));
        let body = |x: i32, owner: &str| {
            format!(
                r#"{{"pos":[{x},500],"raio":25,"direcao":[1,0],"de_pe":true,"lado":0,"fah":10,"alcance":100,"altura":170,"apoio":"bipede","dono":{owner},"passos":{{"batalha":250,"arranque":600,"corrida":900}},"chaves":null}}"#
            )
        };
        for it in [
            format!(r#"{{"v":1,"tipo":"por","peca":1,"corpo":{}}}"#, body(200, "7")),
            format!(r#"{{"v":1,"tipo":"por","peca":2,"corpo":{}}}"#, body(600, "\"mestre\"")),
            r#"{"v":1,"tipo":"iniciativa","rolagens":[{"peca":1,"iniciativa":12,"d6":6},{"peca":2,"iniciativa":12,"d6":6}]}"#.to_owned(),
            r#"{"v":1,"tipo":"ordem","peca":1,"ordem":{"tipo":"ir","destino":[400,500],"passo":200,"salto":false}}"#
                .to_owned(),
        ] {
            let reply = intent(&now, MAP, "mestre", &it);
            assert!(reply.starts_with("{\"eventos\""), "{it}: {reply}");
            now = unbase64(field(&reply, "instantaneo"));
        }
        now
    }

    /// No limite exato do texto do `jsonb`, o Tick fecha, se relê e se desfaz. Um byte a menos, recusa, sem evento nem
    /// estado: quem chama fica com o que tinha.
    #[test]
    fn at_the_cap_it_reads_back_and_past_it_nothing_changes() {
        let now = fight();
        let whole = intent(&now, MAP, "mestre", CLOSE);
        let (compact, spaced) = events(&whole);
        // o evento, sem os colchetes da lista
        let size = spaced.len() - 2;
        assert!(compact.len() < spaced.len());
        assert_eq!(
            intent_within((&now, MAP, "mestre", CLOSE), None, size),
            whole
        );
        let event = &spaced[1..=size];
        assert!(event_from_json(event).is_ok(), "{event}");
        let seq = event_from_json(event).map_or(0, |e| e.seq);
        let back = undo(&now, MAP, "mestre", &spaced, seq);
        assert!(!field(&back, "instantaneo").is_empty(), "{back}");
        let after = replay(&now, MAP, &spaced);
        assert_eq!(field(&after, "hash"), field(&whole, "hash"));

        let refused = intent_within((&now, MAP, "mestre", CLOSE), None, size - 1);
        assert_eq!(field(&refused, "recusa"), "evento_grande");
        assert!(refused.contains("nada mudou na mesa"));
        assert!(!refused.contains("instantaneo") && !refused.contains("eventos"));
        assert_eq!(intent(&now, MAP, "mestre", CLOSE), whole);
    }

    /// O jogador não ouve o motivo: é a mesma resposta de qualquer falha do servidor.
    #[test]
    fn the_player_does_not_hear_why() {
        let now = fight();
        let number = audience_number(KEY, "jogadores", 1);
        let digits: String = number.chars().filter(char::is_ascii_digit).collect();
        let turn = format!(r#"{{"v":1,"tipo":"virar","peca":{digits},"direcao":[0,1]}}"#);
        let ask = |role, cap| player_intent_within((&now, MAP, role, &turn), KEY, "", cap);
        assert!(ask("jogador:7", MAX_JSON_BYTES).contains(r#""jogador":{"ok":true}"#));
        let big = ask("jogador:7", 10);
        assert_eq!(field(&big, "recusa"), "evento_grande");
        let told = |reply: &str| reply.split_once("\"jogador\":").map(|r| r.1.to_owned());
        assert_eq!(told(&big), told(&ask("papel torto", 10)));
        assert!(told(&big).is_some_and(|t| t.contains(SERVER_FAULT.0)));
    }

    /// O segundo evento da mesma resposta conta sozinho: nem o primeiro, nem a vírgula entre os dois.
    #[test]
    fn each_event_counts_alone() {
        let event = Event {
            v: 1,
            seq: 5,
            kind: EventKind::Removed { piece: 3 },
        };
        let size = event_to_json(&event).map_or(0, |t| stored_len(&t));
        let two = |cap| {
            let mut o = Out::default();
            o.open().key("eventos").list();
            write_kept(&mut o, &event, cap).and_then(|()| write_kept(&mut o, &event, cap))
        };
        assert!(two(size).is_ok());
        assert!(two(size - 1).is_err());
    }

    #[test]
    fn the_spaces_of_the_jsonb() {
        for (json, len) in [
            ("{}", 2),
            (r#"{"a":[1,2]}"#, 13),
            (r#"{"a":"x,y:z"}"#, 14),
            (r#"{"a":"x\",,:","b":1}"#, 23),
        ] {
            assert_eq!(stored_len(json), len, "{json}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{View, view_from_json, view_to_json};
    use crate::board::view::{Audience, Own, SeenPiece};
    use crate::clock::{Action, ActionKind, Entry, Pace, PieceClock, Running};
    use crate::geometry::{Dir, Point};
    use crate::ground::Support;
    use crate::hash::Canonical;
    use crate::timing::Timing;

    /// O tempo com todo campo fora do padrão e cada um diferente dos outros.
    fn full() -> Option<PieceClock> {
        let timing = Timing::new(2, 3, 4).ok()?;
        Some(PieceClock {
            running: Some(Running {
                action: Action {
                    timing,
                    kind: ActionKind::Run,
                },
                declared_at: 5,
                pauses: vec![(1, 2), (6, 3)],
            }),
            debt: 7,
            off_beat_used: true,
            acted: true,
            run_streak: 8,
            guard_carry: -4,
            gave_up_at: Some(9),
            move_paid: 150,
            fall_until: Some(11),
            entry: Some(Entry {
                tick: 12,
                steps: 13,
            }),
        })
    }

    fn view_of(time: Option<PieceClock>) -> Option<View> {
        Some(View {
            audience: Audience::Players,
            tick: 14,
            mode: crate::clock::Mode::Pgr,
            pieces: vec![SeenPiece {
                piece: 1,
                pos: Point::new(300, 450).ok()?,
                facing: Dir::new(1, 0).ok()?,
                radius: 25,
                height: 170,
                side: 0,
                standing: true,
                ally: false,
                swarm: false,
                vitals: super::SeenVitals::default(),
                support: Support::Biped,
                own: Some(Own {
                    owner: super::Owner::Player(7),
                    reach: 100,
                    pace: Pace {
                        movement_cm: 250,
                        dash_cm: 600,
                        run_cm: 900,
                    },
                    phase: None,
                    time,
                    order: None,
                    passes: None,
                    climbing: None,
                }),
                hold: None,
            }],
            doors: Vec::new(),
            marks: Vec::new(),
            floor: None,
            objects: Vec::new(),
        })
    }

    fn bytes(t: &PieceClock) -> Vec<u8> {
        let mut c = Canonical::new();
        t.write(&mut c);
        c.as_bytes().to_vec()
    }

    /// O tempo da peça do grupo vai e volta pelo JSON com cada campo, e cada campo pesa nos bytes do hash.
    #[test]
    fn the_time_in_the_view() -> Result<(), &'static str> {
        let t = full().ok_or("tempo")?;
        let v = view_of(Some(t.clone())).ok_or("vista")?;
        let text = view_to_json(&v).unwrap_or_default();
        assert!(
            text.contains(concat!(
                r#""tempo":{"acao":{"acao":"#,
                r#"{"regua":[2,3,4],"tipo":"corrida","investida":false,"saltando":false,"#,
                r#""guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false},"#,
                r#""declarada":5,"pausas":[[1,2],[6,3]]},"#,
                r#""divida":7,"fora_de_hora_usada":true,"agiu":true,"correndo":8,"defesa_ate_agir":-4,"#,
                r#""desistiu":9,"pago_cm":150,"queda_ate":11,"entrada":{"tick":12,"degraus":13}},"ordem":null"#
            )),
            "{text}"
        );
        assert_eq!(view_from_json(&text).ok(), Some(v.clone()));
        // a pausa é um par: nem mais, nem menos
        for pair in ["[1,2,0]", "[1]"] {
            let odd = text.replacen("[1,2]", pair, 1);
            assert!(view_from_json(&odd).is_err(), "{odd}");
        }
        // cada campo muda os bytes do tempo, e o hash da vista
        let base = bytes(&t);
        // as pausas, cada uma (início, Ticks), depois da contagem
        let pauses: Vec<u8> = [2_u32, 1, 2, 6, 3]
            .iter()
            .flat_map(|n| n.to_le_bytes())
            .collect();
        assert!(base.windows(pauses.len()).any(|w| w == pauses.as_slice()));
        let mut other = Vec::new();
        let mut each = |f: &dyn Fn(&mut PieceClock)| {
            let mut u = t.clone();
            f(&mut u);
            other.push(u);
        };
        each(&|u| u.running = None);
        each(&|u| {
            if let Some(r) = u.running.as_mut() {
                r.declared_at = 4;
            }
        });
        each(&|u| {
            if let Some(r) = u.running.as_mut() {
                r.pauses = vec![(2, 1), (6, 3)];
            }
        });
        each(&|u| u.debt = 0);
        each(&|u| u.off_beat_used = false);
        each(&|u| u.acted = false);
        each(&|u| u.run_streak = 0);
        each(&|u| u.guard_carry = 0);
        each(&|u| u.gave_up_at = Some(11));
        each(&|u| u.move_paid = 0);
        each(&|u| u.fall_until = Some(9));
        each(&|u| {
            u.entry = Some(Entry {
                tick: 13,
                steps: 12,
            })
        });
        for u in other {
            assert_ne!(bytes(&u), base, "{u:?}");
            let w = view_of(Some(u));
            assert_ne!(w.as_ref().map(View::hash), Some(v.hash()));
            let back = w.as_ref().and_then(|w| view_to_json(w).ok());
            assert_eq!(back.as_deref().and_then(|s| view_from_json(s).ok()), w);
        }
        Ok(())
    }
}
