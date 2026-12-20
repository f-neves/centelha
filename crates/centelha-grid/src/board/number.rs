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
use super::{Entering, EventKind};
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

/// A ordem com o alvo renumerado.
pub fn renumber_order(order: &Order, f: &impl Fn(u32) -> u32) -> Order {
    match order {
        Order::Approach {
            target,
            speed,
            jump,
        } => Order::Approach {
            target: f(*target),
            speed: *speed,
            jump: *jump,
        },
        Order::Follow { target, speed } => Order::Follow {
            target: f(*target),
            speed: *speed,
        },
        other => other.clone(),
    }
}

/// A peça da vista com o número e o alvo da ordem passados por `f`.
fn renumber_piece(q: &SeenPiece, f: &impl Fn(u32) -> u32) -> SeenPiece {
    let mut out = q.clone();
    out.piece = f(q.piece);
    if let Some(own) = out.own.as_mut() {
        own.order = own.order.as_ref().map(|o| renumber_order(o, f));
    }
    out
}

/// A vista com cada número de peça passado por `f` (as peças, as marcas e o alvo das ordens), de volta à ordem de
/// número.
pub fn renumber_view(v: &View, f: &impl Fn(u32) -> u32) -> View {
    let mut out = v.clone();
    out.pieces = v.pieces.iter().map(|q| renumber_piece(q, f)).collect();
    for m in &mut out.marks {
        m.piece = f(m.piece);
    }
    out.pieces.sort_by_key(|q| q.piece);
    out.marks.sort_by_key(|m| m.piece);
    out
}

fn renumber_clock(c: &ClockEvent, f: &impl Fn(u32) -> u32) -> ClockEvent {
    match *c {
        ClockEvent::Declare { piece, action } => ClockEvent::Declare {
            piece: f(piece),
            action,
        },
        ClockEvent::OffBeat { piece, what } => ClockEvent::OffBeat {
            piece: f(piece),
            what,
        },
        ClockEvent::Delay { piece, ticks } => ClockEvent::Delay {
            piece: f(piece),
            ticks,
        },
        ClockEvent::Dropped { piece } => ClockEvent::Dropped { piece: f(piece) },
        ClockEvent::GiveUp { piece } => ClockEvent::GiveUp { piece: f(piece) },
        ClockEvent::NoTarget { piece } => ClockEvent::NoTarget { piece: f(piece) },
        ClockEvent::Fall { piece, rest } => ClockEvent::Fall {
            piece: f(piece),
            rest,
        },
    }
}

/// A lista de pares com o número passado por `f`, de volta à ordem de número.
fn pairs<T: Copy>(list: &[(u32, T)], f: &impl Fn(u32) -> u32) -> Vec<(u32, T)> {
    let mut out: Vec<(u32, T)> = list.iter().map(|&(id, x)| (f(id), x)).collect();
    out.sort_by_key(|&(id, _)| id);
    out
}

/// O evento com cada número de peça passado por `f`, e as listas de volta à ordem de número.
pub fn renumber_kind(kind: &EventKind, f: &impl Fn(u32) -> u32) -> EventKind {
    match kind {
        EventKind::Placed { piece, body } => EventKind::Placed {
            piece: f(*piece),
            body: *body,
        },
        EventKind::Removed { piece } => EventKind::Removed { piece: f(*piece) },
        EventKind::Moved { piece, path, cost } => EventKind::Moved {
            piece: f(*piece),
            path: path.clone(),
            cost: *cost,
        },
        EventKind::Repositioned { piece, to } => EventKind::Repositioned {
            piece: f(*piece),
            to: *to,
        },
        EventKind::Faced { piece, facing } => EventKind::Faced {
            piece: f(*piece),
            facing: *facing,
        },
        EventKind::Clock(c) => EventKind::Clock(renumber_clock(c, f)),
        EventKind::Entered { entries } => {
            let mut out: Vec<Entering> = entries
                .iter()
                .map(|e| Entering {
                    piece: f(e.piece),
                    ..*e
                })
                .collect();
            out.sort_by_key(|e| e.piece);
            EventKind::Entered { entries: out }
        }
        EventKind::Ordered { piece, order } => EventKind::Ordered {
            piece: f(*piece),
            order: renumber_order(order, f),
        },
        EventKind::TickClosed {
            tick,
            positions,
            refused,
            drops,
        } => EventKind::TickClosed {
            tick: *tick,
            positions: pairs(positions, f),
            refused: pairs(refused, f),
            drops: pairs(drops, f),
        },
        EventKind::Door { .. } | EventKind::Reverted { .. } => kind.clone(),
    }
}

/// O lote com cada número de peça passado por `f`: a vista inteira renumerada, ou cada mudança e cada evento da
/// narração renumerados, com as mudanças de volta à ordem do lote ([`Change::rank`]). Para `f` bijetora, a
/// diferença renumerada é a diferença das duas vistas renumeradas.
pub fn renumber_batch(b: &ViewBatch, f: &impl Fn(u32) -> u32) -> ViewBatch {
    match b {
        ViewBatch::Whole(v) => ViewBatch::Whole(renumber_view(v, f)),
        ViewBatch::Diff {
            audience,
            changes,
            narration,
        } => {
            let mut changes: Vec<Change> = changes
                .iter()
                .map(|c| match c {
                    Change::Tick(t) => Change::Tick(*t),
                    Change::Vanished(id) => Change::Vanished(f(*id)),
                    Change::Appeared(q) => Change::Appeared(renumber_piece(q, f)),
                    Change::Changed(q) => Change::Changed(renumber_piece(q, f)),
                    Change::Unmarked(id) => Change::Unmarked(f(*id)),
                    Change::Marked(m) => {
                        let mut m = *m;
                        m.piece = f(m.piece);
                        Change::Marked(m)
                    }
                    Change::Doors(d) => Change::Doors(d.clone()),
                })
                .collect();
            changes.sort_by_key(Change::rank);
            ViewBatch::Diff {
                audience: *audience,
                changes,
                narration: narration.iter().map(|k| renumber_kind(k, f)).collect(),
            }
        }
    }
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
