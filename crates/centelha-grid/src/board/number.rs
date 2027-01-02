//! O número da peça por audiência (ADR 0018, item 13): a audiência nunca vê o número do motor, que diria quantas
//! peças o Mestre já pôs e em que ordem. Ela vê o número que uma permutação dos `u32` dá, com a chave secreta do
//! combate.
//!
//! A permutação é uma rede de Feistel de 8 voltas sobre as duas metades de 16 bits do número. A função de cada
//! volta é o SipHash-2-4 com a chave (uma função com chave feita para isso: quem não tem a chave não tira nada
//! dela, nem conhecendo pares de entrada e saída) sobre a audiência, a volta e a metade. É bijetora (a volta, [`to_engine`], é
//! exata), não guarda estado nem evento, não pesa no `replay` nem no desfazer, e a mesma peça tem sempre o mesmo
//! número para a mesma audiência. Sem a chave, os números parecem sorteados.
//!
//! A chave tem 128 bits. O servidor a sorteia ao criar o combate, a guarda onde o jogador não lê e a passa às
//! chamadas `vista` e `filtrar` como 32 dígitos hexadecimais. Ela não entra no estado, no instantâneo, na vista,
//! no lote nem em mensagem de erro, e o `Debug` da [`Key`] não a mostra.

use core::fmt;

use super::batch::{Change, ViewBatch};
use super::view::{Audience, SeenPiece, View};
use super::{Bump, EventKind, Going, Intent, TickMore};
use crate::clock::ClockEvent;
use crate::tick::Order;

/// As voltas da rede de Feistel.
const ROUNDS: u8 = 8;

/// A chave secreta do combate.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key {
    k0: u64,
    k1: u64,
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Key(..)")
    }
}

impl Key {
    /// A chave pelos 16 bytes, na ordem em que o servidor os sorteou (as duas palavras do SipHash em
    /// little-endian, como no artigo do algoritmo).
    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        let mut k0 = [0_u8; 8];
        let mut k1 = [0_u8; 8];
        k0.copy_from_slice(&bytes[..8]);
        k1.copy_from_slice(&bytes[8..]);
        Self {
            k0: u64::from_le_bytes(k0),
            k1: u64::from_le_bytes(k1),
        }
    }

    /// A chave pelos 32 dígitos hexadecimais minúsculos, como o `encode(..., 'hex')` do Postgres os escreve;
    /// qualquer outra grafia dá `None`.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.as_bytes();
        if digits.len() != 32 {
            return None;
        }
        let nibble = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        };
        let mut bytes = [0_u8; 16];
        let (pairs, _) = digits.as_chunks::<2>();
        for (b, &[hi, lo]) in bytes.iter_mut().zip(pairs) {
            *b = (nibble(hi)? << 4) | nibble(lo)?;
        }
        Some(Self::from_bytes(bytes))
    }
}

/// O número da audiência no hash da volta (`jogador:N`, no futuro, terá o seu).
fn audience_code(audience: Audience) -> u64 {
    match audience {
        Audience::Players => 0,
    }
}

/// O SipHash-2-4 da mensagem com a chave, como no artigo do algoritmo (a chave em duas palavras em little-endian).
#[allow(deprecated)] // o `SipHasher` da biblioteca padrão é o SipHash-2-4, e o algoritmo dele não muda
fn siphash(key: &Key, message: &[u8]) -> u64 {
    use core::hash::{Hasher, SipHasher};
    let mut h = SipHasher::new_with_keys(key.k0, key.k1);
    h.write(message);
    h.finish()
}

/// A função da volta `round` sobre a metade `half`: os 16 bits de baixo do SipHash da audiência, da volta e
/// da metade, em bytes little-endian.
fn mix(key: &Key, audience: u64, round: u8, half: u16) -> u16 {
    let mut m = [0_u8; 11];
    m[..8].copy_from_slice(&audience.to_le_bytes());
    m[8] = round;
    m[9..].copy_from_slice(&half.to_le_bytes());
    u16::try_from(siphash(key, &m) & 0xffff).unwrap_or(0)
}

fn halves(n: u32) -> (u16, u16) {
    let [a, b, c, d] = n.to_be_bytes();
    (u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]))
}

fn join(l: u16, r: u16) -> u32 {
    (u32::from(l) << 16) | u32::from(r)
}

/// O número que a audiência vê para a peça `piece` do motor.
pub fn to_audience(key: &Key, audience: Audience, piece: u32) -> u32 {
    let a = audience_code(audience);
    let (mut l, mut r) = halves(piece);
    for k in 0..ROUNDS {
        let t = l ^ mix(key, a, k, r);
        l = r;
        r = t;
    }
    join(l, r)
}

/// A volta: o número do motor da peça que a audiência vê como `number`. Todo `u32` tem volta; se ela é uma peça
/// do tabuleiro, quem chama confere.
pub fn to_engine(key: &Key, audience: Audience, number: u32) -> u32 {
    let a = audience_code(audience);
    let (mut l, mut r) = halves(number);
    for k in (0..ROUNDS).rev() {
        let t = r ^ mix(key, a, k, l);
        r = l;
        l = t;
    }
    join(l, r)
}

/// Põe a lista na ordem de `key`: ordena só as chaves com o índice e leva cada item ao lugar por trocas. Assim
/// há um `sort` só para todos os tipos, o que poupa o WebAssembly da mesa. As chaves de uma lista são todas
/// diferentes.
fn order_by<T>(items: &mut [T], key: impl Fn(&T) -> u64) {
    let mut keys: Vec<(u64, usize)> = items.iter().map(key).zip(0..).collect();
    keys.sort_unstable();
    let from: Vec<usize> = keys.into_iter().map(|(_, i)| i).collect();
    permute(items, &from);
}

/// Leva a cada lugar `i` o item que estava em `from[i]`, por trocas: o item de `from[i]` que já saiu do lugar
/// por uma troca anterior é achado seguindo o ciclo.
fn permute<T>(items: &mut [T], from: &[usize]) {
    for (i, &start) in from.iter().enumerate() {
        let mut j = start;
        while j < i {
            j = from.get(j).copied().unwrap_or(i);
        }
        items.swap(i, j);
    }
}

fn order_mut(order: &mut Order, f: &dyn Fn(u32) -> u32) {
    if let Order::Approach { target, .. } | Order::Follow { target, .. } = order {
        *target = f(*target);
    }
}

/// A ordem com o alvo renumerado.
pub fn renumber_order(order: &Order, f: &dyn Fn(u32) -> u32) -> Order {
    let mut out = order.clone();
    order_mut(&mut out, f);
    out
}

/// A peça da vista com o número e o alvo da ordem passados por `f`.
fn piece_mut(q: &mut SeenPiece, f: &dyn Fn(u32) -> u32) {
    q.piece = f(q.piece);
    if let Some(order) = q.own.as_mut().and_then(|own| own.order.as_mut()) {
        order_mut(order, f);
    }
}

fn view_mut(v: &mut View, f: &dyn Fn(u32) -> u32) {
    for q in &mut v.pieces {
        piece_mut(q, f);
    }
    for m in &mut v.marks {
        m.piece = f(m.piece);
    }
    order_by(&mut v.pieces, |q| u64::from(q.piece));
    order_by(&mut v.marks, |m| u64::from(m.piece));
}

/// A vista com cada número de peça passado por `f` (as peças, as marcas e o alvo das ordens), de volta à ordem de
/// número.
pub fn renumber_view(v: &View, f: &dyn Fn(u32) -> u32) -> View {
    let mut out = v.clone();
    view_mut(&mut out, f);
    out
}

fn clock_mut(c: &mut ClockEvent, f: &dyn Fn(u32) -> u32) {
    match c {
        ClockEvent::Declare { piece, .. }
        | ClockEvent::OffBeat { piece, .. }
        | ClockEvent::Delay { piece, .. }
        | ClockEvent::Dropped { piece }
        | ClockEvent::GiveUp { piece }
        | ClockEvent::NoTarget { piece }
        | ClockEvent::Fall { piece, .. } => *piece = f(*piece),
    }
}

/// A lista de pares com o número passado por `f`, de volta à ordem de número.
fn pairs_mut<T>(list: &mut [(u32, T)], f: &dyn Fn(u32) -> u32) {
    for x in list.iter_mut() {
        x.0 = f(x.0);
    }
    order_by(list, |x| u64::from(x.0));
}

fn going_mut(going: &mut [Going], f: &dyn Fn(u32) -> u32) {
    for g in going.iter_mut() {
        match g {
            Going::Same { piece, .. } | Going::ToMark { piece, .. } => *piece = f(*piece),
        }
    }
    order_by(going, |g| u64::from(g.piece()));
}

fn more_mut(more: &mut TickMore, f: &dyn Fn(u32) -> u32) {
    pairs_mut(&mut more.paths, f);
    going_mut(&mut more.going, f);
    for piece in &mut more.users {
        *piece = f(*piece);
    }
    order_by(&mut more.users, |&piece| u64::from(piece));
    for (piece, ..) in &mut more.windows {
        *piece = f(*piece);
    }
    order_by(&mut more.windows, |w| u64::from(w.0));
    pairs_mut(&mut more.forced, f);
    pairs_mut(&mut more.risen, f);
    pairs_mut(&mut more.climbs, f);
    for (_, piece) in more.noise.iter_mut().chain(&mut more.in_gap) {
        *piece = f(*piece);
    }
}

fn kind_mut(kind: &mut EventKind, f: &dyn Fn(u32) -> u32) {
    match kind {
        EventKind::Placed { piece, .. }
        | EventKind::Removed { piece }
        | EventKind::Moved { piece, .. }
        | EventKind::Repositioned { piece, .. }
        | EventKind::Downed { piece }
        | EventKind::Stood { piece, .. }
        | EventKind::Faced { piece, .. }
        | EventKind::Hidden { piece, .. }
        | EventKind::Shown { piece }
        | EventKind::Allied { piece, .. }
        | EventKind::HpSet { piece, .. }
        | EventKind::StaysUpSet { piece, .. }
        | EventKind::ConditionSet { piece, .. }
        | EventKind::Unallied { piece } => *piece = f(*piece),
        EventKind::Bumped { piece, into, .. } => {
            *piece = f(*piece);
            if let Bump::Piece(q) = into {
                *q = f(*q);
            }
        }
        EventKind::Clock(c) => clock_mut(c, f),
        EventKind::Entered { entries } => {
            for e in entries.iter_mut() {
                e.piece = f(e.piece);
            }
            order_by(entries, |e| u64::from(e.piece));
        }
        EventKind::Ordered { piece, order } => {
            *piece = f(*piece);
            order_mut(order, f);
        }
        EventKind::TickClosed {
            positions,
            refused,
            drops,
            more,
            ..
        } => {
            pairs_mut(positions, f);
            pairs_mut(refused, f);
            pairs_mut(drops, f);
            more_mut(more, f);
        }
        EventKind::Completed {
            piece, drops, more, ..
        } => {
            *piece = f(*piece);
            pairs_mut(drops, f);
            more_mut(more, f);
        }
        EventKind::PieceBack {
            piece,
            state,
            going,
            ..
        } => {
            *piece = f(*piece);
            if let Some(order) = state.as_mut().and_then(|s| s.order.as_mut()) {
                order_mut(order, f);
            }
            going_mut(going, f);
        }
        EventKind::DoorStruck { piece, .. } | EventKind::ObjectStruck { piece, .. } => {
            *piece = f(*piece)
        }
        EventKind::Fell { falls } => {
            for fall in falls.iter_mut() {
                fall.piece = f(fall.piece);
            }
            order_by(falls, |fall| u64::from(fall.piece));
        }
        EventKind::Door { .. }
        | EventKind::DoorAdjusted { .. }
        | EventKind::ObjectSet { .. }
        | EventKind::FoesShown { .. }
        | EventKind::Reverted { .. }
        | EventKind::Restored { .. }
        | EventKind::BumpsOmitted { .. } => {}
    }
}

/// O evento com cada número de peça passado por `f`, e as listas de volta à ordem de número.
pub fn renumber_kind(kind: &EventKind, f: &dyn Fn(u32) -> u32) -> EventKind {
    let mut out = kind.clone();
    kind_mut(&mut out, f);
    out
}

fn change_mut(c: &mut Change, f: &dyn Fn(u32) -> u32) {
    match c {
        Change::Tick(_) | Change::Doors(_) | Change::Floor(_) | Change::Objects(_) => {}
        Change::Vanished(id) | Change::Unmarked(id) => *id = f(*id),
        Change::Appeared(q) | Change::Changed(q) => piece_mut(q, f),
        Change::Marked(m) => m.piece = f(m.piece),
    }
}

/// O lote com cada número de peça passado por `f`: a vista inteira renumerada, ou cada mudança e cada evento da
/// narração renumerados, com as mudanças de volta à ordem do lote ([`Change::rank`]). Para `f` bijetora, a
/// diferença renumerada é a diferença das duas vistas renumeradas.
pub fn renumber_batch(b: &ViewBatch, f: &dyn Fn(u32) -> u32) -> ViewBatch {
    let mut out = b.clone();
    match &mut out {
        ViewBatch::Whole(v) => view_mut(v, f),
        ViewBatch::Diff {
            changes, narration, ..
        } => {
            for c in changes.iter_mut() {
                change_mut(c, f);
            }
            order_by(changes, |c| {
                let (rank, id) = c.rank();
                (u64::from(rank) << 32) | u64::from(id)
            });
            for k in narration.iter_mut() {
                kind_mut(k, f);
            }
        }
    }
    out
}

/// A intenção com cada número de peça passado por `f`: a peça, a do `porta`, as da iniciativa e o alvo da ordem
/// (ADR 0018, item 11, fatia c5: a intenção do jogador chega nos números da audiência). A ordem das listas fica.
pub fn renumber_intent(intent: &Intent, f: &dyn Fn(u32) -> u32) -> Intent {
    let mut out = intent.clone();
    match &mut out {
        Intent::Place { piece, .. }
        | Intent::PlaceWithHp { piece, .. }
        | Intent::PlaceClimber { piece, .. }
        | Intent::Hp { piece, .. }
        | Intent::AdjustHp { piece, .. }
        | Intent::StaysUp { piece, .. }
        | Intent::Condition { piece, .. }
        | Intent::Remove { piece }
        | Intent::Move { piece, .. }
        | Intent::Reposition { piece, .. }
        | Intent::Face { piece, .. }
        | Intent::Declare { piece, .. }
        | Intent::GiveUp { piece }
        | Intent::OffBeat { piece, .. }
        | Intent::OffBeatMove { piece, .. }
        | Intent::Delay { piece, .. }
        | Intent::Dropped { piece }
        | Intent::NoTarget { piece }
        | Intent::Fall { piece, .. }
        | Intent::Hide { piece, .. }
        | Intent::Show { piece }
        | Intent::Complete { piece }
        | Intent::UndoPiece { piece }
        | Intent::RedoPiece { piece }
        | Intent::PlaceHidden { piece, .. }
        | Intent::Ally { piece, .. }
        | Intent::StrikeDoor { piece, .. }
        | Intent::StrikeObject { piece, .. }
        | Intent::Down { piece }
        | Intent::Stand { piece, .. }
        | Intent::Unally { piece } => *piece = f(*piece),
        Intent::Door { piece, .. } => *piece = piece.map(f),
        Intent::Initiative { rolls } => {
            for r in rolls.iter_mut() {
                r.0 = f(r.0);
            }
        }
        Intent::Order { piece, order } => {
            *piece = f(*piece);
            order_mut(order, f);
        }
        Intent::CloseTick
        | Intent::ShowFoes { .. }
        | Intent::AdjustDoor { .. }
        | Intent::AddObject { .. }
        | Intent::ArrangeObject { .. }
        | Intent::RemoveObject { .. }
        | Intent::Undo { .. }
        | Intent::Restore { .. } => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{Key, siphash};

    /// O vetor do artigo do SipHash: a chave 00..0f e a mensagem 00..0e dão a129ca6149be45e5.
    #[test]
    fn the_round_function_is_siphash_2_4() {
        let mut key = [0_u8; 16];
        for (i, b) in key.iter_mut().enumerate() {
            *b = u8::try_from(i).unwrap_or(0);
        }
        let mut message = [0_u8; 15];
        for (i, b) in message.iter_mut().enumerate() {
            *b = u8::try_from(i).unwrap_or(0);
        }
        assert_eq!(
            siphash(&Key::from_bytes(key), &message),
            0xa129_ca61_49be_45e5
        );
        assert_eq!(
            Key::from_hex("000102030405060708090a0b0c0d0e0f"),
            Some(Key::from_bytes(key))
        );
    }

    #[test]
    fn the_key_reads_only_lowercase_hex() {
        for bad in [
            "",
            "000102030405060708090a0b0c0d0e0",
            "000102030405060708090a0b0c0d0e0f0",
            "000102030405060708090A0B0C0D0E0F",
            "00010203040506070809 a0b0c0d0e0f",
            "g00102030405060708090a0b0c0d0e0f"[..32].as_ref(),
        ] {
            assert_eq!(Key::from_hex(bad), None, "{bad}");
        }
        assert_eq!(format!("{:?}", Key::from_bytes([7; 16])), "Key(..)");
    }
}
