//! A Vida e as condições de cada peça no combate (ADR 0021). Só o Mestre mexe, na hora e sem gastar Ticks. A conta das marcas é a
//! de [`crate::wounds`]; aqui estão o que se guarda por peça, os gestos e o que cada evento faz.
//!
//! **Desmaiada** é a peça com a Vida em 0 ou menos que nada mantém de pé ([`Vitals::is_faint`]): ela cai no evento que a leva a 0, a
//! ação e a ordem dela acabam, e até acordar ela não age. O enxame não cai, mas para do mesmo jeito.
//!
//! O Tick não lê nada daqui. O que o grupo recebe é a vista que diz ([`super::view::SeenVitals`]).

use super::intent::own;
use super::{Board, BoardError, EventKind, Intent, Refusal, Role, flag, len_max, prone};
use crate::clock::ById;
use crate::codec::{Reader, Writer};
use crate::geometry::Point;
use crate::hash::Canonical;
use crate::map::Map;
use crate::wounds::{Harm, MARK_MAX, WoundError, Wounds};

/// O máximo de condições numa peça.
pub const CONDITIONS_MAX: usize = 16;

/// O maior `id` de uma condição, em bytes.
pub const CONDITION_ID_MAX: usize = 32;

/// O menor tamanho no arquivo: o número da peça, o que há dela e a contagem das condições, um byte cada.
const VITALS_MIN: usize = 3;

/// O menor tamanho de uma condição no arquivo: o tamanho do `id`, uma letra e se está à vista, um byte cada.
const CONDITION_MIN: usize = 3;

/// Uma condição marcada numa peça. O motor não conhece o catálogo: confere só a forma do `id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConditionMark {
    /// O `id` do catálogo: letras minúsculas, algarismos e hífen.
    pub id: String,
    /// O grupo a vê.
    pub shown: bool,
}

/// O que se anota de uma peça, fora do corpo dela.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vitals {
    /// A Vida. A peça pode não ter.
    pub hp: Option<Wounds>,
    /// Não desmaia em 0: a Proeza que mantém de pé, o morto-vivo. Fica até o Mestre desligar.
    pub stays_up: bool,
    /// As condições, em ordem de `id`.
    pub conditions: Vec<ConditionMark>,
}

/// O gesto que muda a Vida pela diferença: dois seguidos somam. O número é o que o Mestre disse, de 1 a [`MARK_MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HpGesture {
    /// O dano, já sem a Absorção, inteiro na marca.
    Hurt(Harm, i32),
    /// Só derrubar: o dano não letal que para em 0.
    KnockOut(i32),
    /// A cura comum: o não letal, depois o letal.
    Heal(i32),
    /// A cura própria do agravado.
    HealAggravated(i32),
}

impl HpGesture {
    /// O número dito.
    pub fn amount(self) -> i32 {
        match self {
            Self::Hurt(_, n) | Self::KnockOut(n) | Self::Heal(n) | Self::HealAggravated(n) => n,
        }
    }

    fn is_valid(self) -> bool {
        (1..=MARK_MAX).contains(&self.amount())
    }

    fn on(self, hp: Wounds) -> Result<Wounds, WoundError> {
        match self {
            Self::Hurt(harm, n) => hp.hurt(harm, n),
            Self::KnockOut(n) => hp.knock_out(n),
            Self::Heal(n) => hp.heal(n),
            Self::HealAggravated(n) => hp.heal_aggravated(n),
        }
    }
}

/// A forma do `id` de uma condição.
pub(super) fn is_condition_id(id: &str) -> bool {
    let fits = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    (1..=CONDITION_ID_MAX).contains(&id.len()) && id.bytes().all(fits)
}

impl Vitals {
    fn is_empty(&self) -> bool {
        self.hp.is_none() && !self.stays_up && self.conditions.is_empty()
    }

    /// Está desmaiada: a Vida chegou a 0, e nada a mantém acordada.
    pub fn is_faint(&self) -> bool {
        !self.stays_up && self.hp.is_some_and(Wounds::is_out)
    }

    fn is_valid(&self) -> bool {
        self.conditions.len() <= CONDITIONS_MAX
            && self.conditions.iter().all(|c| is_condition_id(&c.id))
            && self.conditions.windows(2).all(|w| w[0].id < w[1].id)
    }

    fn find(&self, id: &str) -> Result<usize, usize> {
        self.conditions.binary_search_by(|c| c.id.as_str().cmp(id))
    }

    /// Põe a condição, à vista ou não, ou a tira (`None`).
    fn set(&mut self, id: &str, shown: Option<bool>) {
        match (self.find(id), shown) {
            (Ok(i), None) => {
                self.conditions.remove(i);
            }
            (Ok(i), Some(shown)) => {
                if let Some(c) = self.conditions.get_mut(i) {
                    c.shown = shown;
                }
            }
            (Err(i), Some(shown)) => self.conditions.insert(
                i,
                ConditionMark {
                    id: id.to_owned(),
                    shown,
                },
            ),
            (Err(_), None) => {}
        }
    }
}

/// O dano ou a cura.
pub(super) fn gesture(
    board: &Board,
    role: Role,
    piece: u32,
    gesture: HpGesture,
) -> Result<EventKind, Refusal> {
    own(board, role, piece)?;
    let now = board.vitals.get(piece).and_then(|v| v.hp);
    let now = now.ok_or(Refusal::NoHp)?;
    if !gesture.is_valid() {
        return Err(Refusal::BadHp);
    }
    let to = gesture.on(now).map_err(|_| Refusal::BadHp)?;
    if to == now {
        return Err(Refusal::SameHp);
    }
    Ok(set_hp(board, piece, Some(gesture), Some(to)))
}

/// O Mestre dá, corrige ou tira a Vida.
pub(super) fn adjust(
    board: &Board,
    role: Role,
    piece: u32,
    hp: Option<Wounds>,
) -> Result<EventKind, Refusal> {
    own(board, role, piece)?;
    if board.vitals.get(piece).and_then(|v| v.hp) == hp {
        return Err(Refusal::SameHp);
    }
    Ok(set_hp(board, piece, None, hp))
}

/// O que se anota da peça agora.
fn of(board: &Board, piece: u32) -> Vitals {
    board.vitals.get(piece).cloned().unwrap_or_default()
}

/// A peça está desmaiada.
pub(super) fn is_faint(board: &Board, piece: u32) -> bool {
    board.vitals.get(piece).is_some_and(Vitals::is_faint)
}

/// Com `to`, a peça que está de pé desmaia, e cai. A que já estava desmaiada está no chão, e o enxame não cai.
fn falls(board: &Board, piece: u32, to: &Vitals) -> bool {
    let stands = |p: &super::Piece| p.standing && p.swarm.is_none();
    to.is_faint() && board.pieces.get(piece).is_some_and(stands)
}

fn set_hp(board: &Board, piece: u32, gesture: Option<HpGesture>, hp: Option<Wounds>) -> EventKind {
    let mut to = of(board, piece);
    to.hp = hp;
    EventKind::HpSet {
        piece,
        gesture,
        hp,
        fell: falls(board, piece, &to),
    }
}

/// O Mestre liga ou desliga o "não desmaia". Ligado em quem está desmaiada, ela acorda e fica de pé na hora, no lugar que o
/// levantar-se escolheria; sem lugar, acorda e segue no chão. Desligado com a Vida em 0 ou menos, ela desmaia.
pub(super) fn stay_up(
    board: &Board,
    map: &Map,
    role: Role,
    (piece, on): (u32, bool),
) -> Result<EventKind, Refusal> {
    let p = own(board, role, piece)?;
    let mut to = of(board, piece);
    if to.stays_up == on {
        return Err(Refusal::SameStaysUp);
    }
    to.stays_up = on;
    let wakes = is_faint(board, piece) && !p.standing;
    Ok(EventKind::StaysUpSet {
        piece,
        on,
        fell: falls(board, piece, &to),
        up: wakes
            .then(|| prone::place_to_stand(board, map, piece, p))
            .flatten(),
    })
}

/// O Mestre mostra ao grupo a Vida das peças dele, todas juntas, ou deixa de mostrar.
pub(super) fn show_foes(board: &Board, on: bool) -> Result<EventKind, Refusal> {
    if board.foes_shown == on {
        return Err(Refusal::SameFoesShown);
    }
    Ok(EventKind::FoesShown { on })
}

/// A desmaiada não age, nem pela mão do Mestre: ele a acorda, ou a muda de lugar. A recusa é da peça de quem pede, que já se
/// conferiu, e não olha o resto do pedido.
pub(super) fn awake(board: &Board, role: Role, intent: &Intent) -> Result<(), Refusal> {
    let acts = match intent {
        Intent::Move { piece, .. }
        | Intent::Order { piece, .. }
        | Intent::Declare { piece, .. }
        | Intent::GiveUp { piece }
        | Intent::OffBeat { piece, .. }
        | Intent::OffBeatMove { piece, .. }
        | Intent::StrikeDoor { piece, .. }
        | Intent::StrikeObject { piece, .. }
        | Intent::Stand { piece, .. } => Some(*piece),
        Intent::Door { piece, .. } => *piece,
        // o Mestre a vira como a arrasta
        Intent::Face { piece, .. } if role != Role::Master => Some(*piece),
        _ => None,
    };
    match acts.filter(|&id| own(board, role, id).is_ok() && is_faint(board, id)) {
        Some(_) => Err(Refusal::Fainted),
        None => Ok(()),
    }
}

/// O Mestre marca, mostra, esconde ou tira (`None`) uma condição.
pub(super) fn condition(
    board: &Board,
    role: Role,
    piece: u32,
    (id, shown): (&str, Option<bool>),
) -> Result<EventKind, Refusal> {
    own(board, role, piece)?;
    if !is_condition_id(id) {
        return Err(Refusal::BadCondition);
    }
    let of = board.vitals.get(piece);
    let now = of.and_then(|v| Some(v.conditions.get(v.find(id).ok()?)?.shown));
    match (now, shown) {
        (None, None) => return Err(Refusal::NoCondition),
        (now, shown) if now == shown => return Err(Refusal::SameCondition),
        (None, _) if of.is_some_and(|v| v.conditions.len() >= CONDITIONS_MAX) => {
            return Err(Refusal::TooManyConditions);
        }
        _ => {}
    }
    Ok(EventKind::ConditionSet {
        piece,
        id: id.to_owned(),
        shown,
    })
}

/// Troca o que se anota da peça. Quem desmaia para o que fazia, e cai se estava de pé. `false`, e nada muda, se ela não existe, se
/// o novo não vale, se já está assim ou se o `fell` do evento não é o que acontece.
fn change(board: &mut Board, piece: u32, fell: bool, f: impl FnOnce(&mut Vitals)) -> bool {
    if !board.pieces.contains(piece) {
        return false;
    }
    let now = of(board, piece);
    let mut to = now.clone();
    f(&mut to);
    if to == now || !to.is_valid() || falls(board, piece, &to) != fell {
        return false;
    }
    if to.is_faint() && !now.is_faint() {
        // os Ticks da ação se gastaram, e nada fica marcado no tempo dela: a secreta que o grupo não conhece não se conta
        board.clock.stop(piece);
        board.orders.remove(piece);
        prone::apply_down(board, piece);
    }
    put(board, piece, to);
    true
}

/// O que a peça passa a ter. O vazio não se guarda: dois estados iguais têm os mesmos bytes.
pub(super) fn put(board: &mut Board, piece: u32, to: Vitals) {
    if to.is_empty() {
        board.vitals.remove(piece);
    } else {
        board.vitals.insert(piece, to);
    }
}

/// Aplica o `vida`: vale a Vida que ele traz, e a conta não se refaz. Só o ajuste dá Vida a quem não tem, ou a tira.
pub(super) fn apply_hp(
    board: &mut Board,
    piece: u32,
    gesture: Option<HpGesture>,
    (hp, fell): (Option<Wounds>, bool),
) -> bool {
    let has = board.vitals.get(piece).is_some_and(|v| v.hp.is_some());
    let fits = gesture.is_none_or(|g| g.is_valid() && has && hp.is_some());
    fits && change(board, piece, fell, |v| v.hp = hp)
}

/// Aplica o `nao_desmaia`: `up` é onde a peça que acorda ficou de pé.
pub(super) fn apply_stays_up(
    board: &mut Board,
    piece: u32,
    on: bool,
    (fell, up): (bool, Option<Point>),
) -> bool {
    let down = board.pieces.get(piece).is_some_and(|p| !p.standing);
    if up.is_some() && !(down && is_faint(board, piece)) {
        return false;
    }
    let fits = change(board, piece, fell, |v| v.stays_up = on);
    if let Some(p) = board.pieces.get_mut(piece).filter(|_| fits)
        && let Some(at) = up
    {
        p.pos = at;
        p.standing = true;
    }
    fits
}

/// Aplica o `condicao`.
pub(super) fn apply_condition(
    board: &mut Board,
    piece: u32,
    id: &str,
    shown: Option<bool>,
) -> bool {
    change(board, piece, false, |v| v.set(id, shown))
}

/// Cada anotação é de uma peça do tabuleiro, diz alguma coisa e vale; e a desmaiada está no chão, sem ação e sem ordem.
pub(super) fn check(board: &Board) -> bool {
    let rests = |id: u32| {
        let down = |p: &super::Piece| !p.standing || p.swarm.is_some();
        board.pieces.get(id).is_some_and(down)
            && board.clock.action(id).is_none()
            && !board.orders.contains(id)
    };
    board.vitals.iter().all(|(&id, v)| {
        board.pieces.contains(id) && !v.is_empty() && v.is_valid() && (!v.is_faint() || rests(id))
    })
}

/// No hash: o tamanho em `u32` e os bytes do instantâneo.
pub(super) fn write(board: &Board, c: &mut Canonical) {
    let mut w = Writer(Vec::new());
    encode(board, &mut w);
    c.u32(u32::try_from(w.0.len()).unwrap_or(u32::MAX));
    for b in w.0 {
        c.u8(b);
    }
}

/// A máxima e as três marcas, na ordem do [`Wounds::new`].
pub(super) fn numbers(hp: Wounds) -> [i32; 4] {
    let [n, l, a] = [Harm::Nonlethal, Harm::Lethal, Harm::Aggravated].map(|h| hp.mark(h));
    [hp.max(), n, l, a]
}

/// No instantâneo, a contagem e, por peça em ordem de número: ela, o que há dela (1 a Vida, 2 se não desmaia, e a soma), a Vida
/// (a máxima, o não letal, o letal e o agravado) e as condições, cada uma com o tamanho do `id`, os bytes dele e se está à vista.
/// No fim, se o grupo vê a Vida dos inimigos.
pub(super) fn encode(board: &Board, w: &mut Writer) {
    w.len(board.vitals.len());
    for (&id, v) in board.vitals.iter() {
        let has = u8::from(v.hp.is_some()) + 2 * u8::from(v.stays_up);
        w.u(u64::from(id)).byte(has);
        for n in v.hp.iter().flat_map(|hp| numbers(*hp)) {
            w.i(i64::from(n));
        }
        w.len(v.conditions.len());
        for x in &v.conditions {
            w.len(x.id.len());
            for b in x.id.bytes() {
                w.byte(b);
            }
            w.byte(u8::from(x.shown));
        }
    }
    w.byte(u8::from(board.foes_shown));
}

/// Lê o que o [`encode`] escreve. A ordem das condições e o resto quem confere é o [`check`].
pub(super) fn decode(r: &mut Reader<'_>) -> Result<(ById<Vitals>, bool), BoardError> {
    let n = len_max(r, VITALS_MIN, super::MAX_PIECES)?;
    let mut out: Vec<(u32, Vitals)> = Vec::new();
    for _ in 0..n {
        let id = r.u32()?;
        if out.last().is_some_and(|l| l.0 >= id) {
            return Err(BoardError::Order);
        }
        let has = r.byte()?;
        if has > 3 {
            return Err(BoardError::Invalid);
        }
        let hp = if has & 1 == 1 {
            let hp = Wounds::new(r.i32()?, r.i32()?, r.i32()?, r.i32()?);
            Some(hp.map_err(|_| BoardError::Invalid)?)
        } else {
            None
        };
        let mut conditions = Vec::new();
        for _ in 0..len_max(r, CONDITION_MIN, CONDITIONS_MAX)? {
            let size = len_max(r, 1, CONDITION_ID_MAX)?;
            let bytes: Result<Vec<u8>, _> = (0..size).map(|_| r.byte()).collect();
            let id = String::from_utf8(bytes?).map_err(|_| BoardError::Invalid)?;
            let shown = flag(r)?;
            conditions.push(ConditionMark { id, shown });
        }
        let stays_up = has & 2 == 2;
        let v = Vitals {
            hp,
            stays_up,
            conditions,
        };
        out.push((id, v));
    }
    Ok((out.into_iter().collect(), flag(r)?))
}
