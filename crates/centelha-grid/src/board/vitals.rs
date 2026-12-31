//! A Vida e as condições de cada peça no combate (ADR 0021). Só o Mestre mexe, na hora e sem gastar Ticks. A conta das marcas é a
//! de [`crate::wounds`]; aqui estão o que se guarda por peça, os gestos e o que cada evento faz.
//!
//! O Tick não lê nada daqui, e a vista do grupo ainda não traz nada disto.

use super::intent::own;
use super::{Board, BoardError, EventKind, Refusal, Role, flag, len_max};
use crate::codec::{Reader, Writer};
use crate::hash::Canonical;
use crate::wounds::{Harm, MARK_MAX, WoundError, Wounds};

/// O máximo de condições numa peça.
pub const CONDITIONS_MAX: usize = 16;

/// O maior `id` de uma condição, em bytes.
pub const CONDITION_ID_MAX: usize = 32;

/// O menor tamanho no arquivo: o número da peça, se há Vida e a contagem das condições, um byte cada.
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
        self.hp.is_none() && self.conditions.is_empty()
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
    Ok(EventKind::HpSet {
        piece,
        gesture: Some(gesture),
        hp: Some(to),
    })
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
    Ok(EventKind::HpSet {
        piece,
        gesture: None,
        hp,
    })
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

/// Troca o que se anota da peça. `false`, e nada muda, se ela não existe, se o novo não vale ou se já está assim.
fn change(board: &mut Board, piece: u32, f: impl FnOnce(&mut Vitals)) -> bool {
    if !board.pieces.contains(piece) {
        return false;
    }
    let now = board.vitals.get(piece).cloned().unwrap_or_default();
    let mut to = now.clone();
    f(&mut to);
    if to == now || !to.is_valid() {
        return false;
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
    hp: Option<Wounds>,
) -> bool {
    let has = board.vitals.get(piece).is_some_and(|v| v.hp.is_some());
    let fits = gesture.is_none_or(|g| g.is_valid() && has && hp.is_some());
    fits && change(board, piece, |v| v.hp = hp)
}

/// Aplica o `condicao`.
pub(super) fn apply_condition(
    board: &mut Board,
    piece: u32,
    id: &str,
    shown: Option<bool>,
) -> bool {
    change(board, piece, |v| v.set(id, shown))
}

/// Cada anotação é de uma peça do tabuleiro, diz alguma coisa e vale.
pub(super) fn check(board: &Board) -> bool {
    let mut all = board.vitals.iter();
    all.all(|(&id, v)| board.pieces.contains(id) && !v.is_empty() && v.is_valid())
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
fn numbers(hp: Wounds) -> [i32; 4] {
    let [n, l, a] = [Harm::Nonlethal, Harm::Lethal, Harm::Aggravated].map(|h| hp.mark(h));
    [hp.max(), n, l, a]
}

/// No instantâneo, a contagem e, por peça em ordem de número: ela, se tem Vida (com a máxima, o não letal, o letal e o
/// agravado) e as condições, cada uma com o tamanho do `id`, os bytes dele e se está à vista.
pub(super) fn encode(board: &Board, w: &mut Writer) {
    w.len(board.vitals.len());
    for (&id, v) in board.vitals.iter() {
        w.u(u64::from(id)).byte(u8::from(v.hp.is_some()));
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
}

/// Lê o que o [`encode`] escreve. A ordem das condições e o resto quem confere é o [`check`].
pub(super) fn decode(r: &mut Reader<'_>) -> Result<Vec<(u32, Vitals)>, BoardError> {
    let n = len_max(r, VITALS_MIN, super::MAX_PIECES)?;
    let mut out: Vec<(u32, Vitals)> = Vec::new();
    for _ in 0..n {
        let id = r.u32()?;
        if out.last().is_some_and(|l| l.0 >= id) {
            return Err(BoardError::Order);
        }
        let hp = if flag(r)? {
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
        out.push((id, Vitals { hp, conditions }));
    }
    Ok(out)
}
