//! O lote da vista (ADR 0018, fatia b): o que vai a uma audiência depois de cada intenção, no lugar dos eventos
//! do motor.
//!
//! O lote ([`ViewBatch`]) tem duas formas:
//! - **a diferença** ([`ViewBatch::Diff`]): as mudanças ([`Change`]) que levam a vista anterior à nova, e a
//!   narração, os eventos do motor sobre as peças do grupo que a diferença não diz (as de jogador e os aliados à
//!   vista com `mostra_intencoes`, as que vão à vista com os campos do dono);
//! - **a vista inteira** ([`ViewBatch::Whole`]): na primeira vez, quando o servidor perdeu a vista anterior, e no
//!   desfazer (ADR 0018, item 8).
//!
//! A diferença ([`diff`]) é uma função só das duas vistas: nunca lê o estado, e o que não está na vista nova não
//! entra nela. As mudanças vão numa ordem canônica, cada grupo em ordem de número: o Tick, as peças que
//! sumiram, as que apareceram, as que mudaram, as marcas que saíram, as que entraram ou mudaram, e a lista
//! inteira das portas, quando alguma porta muda (os números dos muros do mapa dos jogadores mudam quando o Mestre
//! revela uma secreta), e, no combate com o chão na vista, o que ele ganhou ([`FloorGain`]). Aplicar a diferença à vista anterior ([`apply_batch`]) dá a vista nova, byte a byte.
//!
//! A narração ([`narrate`]) vai na ordem dos eventos do motor, sem o `seq` e sem o `v` (o `seq` conta os eventos
//! escondidos), e nada nela conta os eventos que ficaram de fora:
//! - a `movida`, o `relogio` e a `ordem` de peça do grupo, inteiros; a `ordem` só quando o alvo, se houver, é do
//!   grupo ou está na vista nova;
//! - a `entrada`, só com as peças do grupo (sem nenhuma, não vai);
//! - o `tick`, só com o Tick, as recusas e os saltos das peças do grupo, sem as posições (a diferença as dá), e a recusa só
//!   da peça cuja ordem a vista de antes mostrava;
//! - nada mais: a `colocada`, a `retirada`, a `reposicionada`, a `virada`, a `escondida`, a `mostrada`, o `aliado` e o
//!   `sem_aliado` a diferença diz, a `porta` traz o número do muro do Mestre, que denuncia a secreta (a diferença
//!   traz as portas), e o `esbarrou` e o `esbarroes_omitidos` são só do Mestre (a `movida` cortada já diz onde a peça
//!   parou, e a conta dos omitidos diria quantas escondidas o grupo tocou).
//!
//! O lote vazio (sem mudança e sem narração) não existe: o [`filter`] devolve `None`, o servidor não grava nada e
//! o `aseq` da audiência não anda. O que o Mestre faz longe da vista não deixa nem um lote vazio.

use std::fmt;

use super::floor::FloorGain;
use super::objects::KnownObject;
use super::view::{Audience, KnownDoor, LastSeen, Memory, SeenPiece, View, project_with};
use super::{Board, Event, EventKind, MAX_PIECES, Owner, TickMore, intent::is_turn};
use crate::clock::{ActionKind, ClockEvent};
use crate::map::Map;
use crate::tick::Order;

/// Uma mudança da diferença.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// `tick`: o Tick novo.
    Tick(u32),
    /// `sumiu`: a peça sai da vista.
    Vanished(u32),
    /// `apareceu`: a peça entra na vista.
    Appeared(SeenPiece),
    /// `mudou`: a peça, inteira e nova.
    Changed(SeenPiece),
    /// `sem_marca`: a marca da peça sai.
    Unmarked(u32),
    /// `marca`: a marca entra, ou muda.
    Marked(LastSeen),
    /// `portas`: a lista inteira, nova.
    Doors(Vec<KnownDoor>),
    /// `chao`: o que o chão visto ganhou.
    Floor(FloorGain),
    /// `objetos`: a lista inteira, nova.
    Objects(Vec<KnownObject>),
}

impl Change {
    /// O grupo da mudança na ordem canônica (0 o Tick, ... 6 as portas, 7 o chão, 8 os objetos) e o número dentro dele.
    pub fn rank(&self) -> (u8, u32) {
        match self {
            Self::Tick(_) => (0, 0),
            Self::Vanished(id) => (1, *id),
            Self::Appeared(q) => (2, q.piece),
            Self::Changed(q) => (3, q.piece),
            Self::Unmarked(id) => (4, *id),
            Self::Marked(m) => (5, m.piece),
            Self::Doors(_) => (6, 0),
            Self::Floor(_) => (7, 0),
            Self::Objects(_) => (8, 0),
        }
    }
}

/// O lote de uma audiência.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewBatch {
    /// A diferença e a narração.
    Diff {
        /// Para quem.
        audience: Audience,
        /// As mudanças, em ordem canônica.
        changes: Vec<Change>,
        /// Os eventos narrados, na ordem do motor.
        narration: Vec<EventKind>,
    },
    /// A vista inteira.
    Whole(View),
}

/// Por que o lote não se aplica à vista: o navegador pede a vista inteira.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatchError {
    /// O lote é de outra audiência.
    Audience,
    /// As mudanças fora da ordem canônica, ou repetidas.
    Order,
    /// O Tick, a peça, a marca ou as portas já estão como a mudança diz: a diferença nunca traz o que não muda.
    Same,
    /// A peça que sumiu ou mudou não está na vista, ou a que apareceu já está; ou a marca que sai não existe.
    Missing,
    /// A vista que sai teria uma marca de peça que está na vista.
    MarkInView,
    /// A vista que sai teria mais peças que [`MAX_PIECES`].
    TooMany,
    /// O ganho do chão não casa com o chão da vista, ou ela não tem chão.
    Floor,
    /// A diferença sem mudança e sem narração: o lote vazio não existe.
    Empty,
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Audience => "o lote é de outra audiência",
            Self::Order => "as mudanças do lote estão fora de ordem ou repetidas",
            Self::Same => "o lote muda o que já está assim",
            Self::Missing => {
                "o lote mexe numa peça ou marca que a vista não tem, ou põe uma que ela já tem"
            }
            Self::MarkInView => "o lote deixaria a marca de uma peça que está na vista",
            Self::TooMany => "o lote deixaria a vista com peças demais",
            Self::Floor => "o chão do lote não casa com o da vista",
            Self::Empty => "o lote está vazio",
        })
    }
}

impl std::error::Error for BatchError {}

/// Se as mudanças estão em ordem canônica e sem repetir: o Tick, as portas e o chão no máximo uma vez, cada grupo em
/// ordem estritamente crescente, a mesma peça em no máximo um dos grupos `sumiu`, `apareceu` e `mudou`, e a mesma
/// marca em no máximo um dos grupos `sem_marca` e `marca`.
pub fn canonical(changes: &[Change]) -> bool {
    let ranks: Vec<(u8, u32)> = changes.iter().map(Change::rank).collect();
    if !ranks.windows(2).all(|w| w[0] < w[1]) {
        return false;
    }
    // em ordem, cada grupo é um trecho da lista, em ordem de número
    let group = |g: u8| {
        let from = ranks.partition_point(|&(h, _)| h < g);
        let to = ranks.partition_point(|&(h, _)| h <= g);
        ranks.get(from..to).unwrap_or(&[])
    };
    let has = |g: u8, id: u32| group(g).binary_search(&(g, id)).is_ok();
    group(2).iter().all(|&(_, id)| !has(1, id))
        && group(3).iter().all(|&(_, id)| !has(1, id) && !has(2, id))
        && group(5).iter().all(|&(_, id)| !has(4, id))
}

/// A peça de número `id` na lista em ordem de número.
fn piece_at(list: &[SeenPiece], id: u32) -> Option<&SeenPiece> {
    list.binary_search_by_key(&id, |q| q.piece)
        .ok()
        .and_then(|i| list.get(i))
}

/// A marca da peça `id` na lista em ordem de peça.
fn mark_at(list: &[LastSeen], id: u32) -> Option<&LastSeen> {
    list.binary_search_by_key(&id, |m| m.piece)
        .ok()
        .and_then(|i| list.get(i))
}

/// As mudanças que levam `a` a `b`, em ordem canônica (veja o módulo). Vazia se as duas são iguais. As duas vistas
/// têm as peças e as marcas em ordem de número, como a projeção e a leitura dão, e as duas têm o chão visto, ou nenhuma: ele
/// não começa nem acaba no meio de um combate.
pub fn diff(a: &View, b: &View) -> Vec<Change> {
    let mut out = Vec::new();
    if a.tick != b.tick {
        out.push(Change::Tick(b.tick));
    }
    for q in &a.pieces {
        if piece_at(&b.pieces, q.piece).is_none() {
            out.push(Change::Vanished(q.piece));
        }
    }
    for q in &b.pieces {
        if piece_at(&a.pieces, q.piece).is_none() {
            out.push(Change::Appeared(q.clone()));
        }
    }
    for q in &b.pieces {
        if piece_at(&a.pieces, q.piece).is_some_and(|p| p != q) {
            out.push(Change::Changed(q.clone()));
        }
    }
    for m in &a.marks {
        if mark_at(&b.marks, m.piece).is_none() {
            out.push(Change::Unmarked(m.piece));
        }
    }
    for m in &b.marks {
        if mark_at(&a.marks, m.piece) != Some(m) {
            out.push(Change::Marked(*m));
        }
    }
    if a.doors != b.doors {
        out.push(Change::Doors(b.doors.clone()));
    }
    if let (Some(old), Some(new)) = (&a.floor, &b.floor)
        && let Some(gain) = old.gain(new)
    {
        out.push(Change::Floor(gain));
    }
    if a.objects != b.objects {
        out.push(Change::Objects(b.objects.clone()));
    }
    out
}

/// Aplica o lote à vista. A vista inteira substitui; a diferença tem de casar com a vista, mudança por mudança
/// ([`BatchError`]), e então dá a vista nova, igual byte a byte à que o servidor projetou.
pub fn apply_batch(v: &View, batch: &ViewBatch) -> Result<View, BatchError> {
    let (audience, changes) = match batch {
        ViewBatch::Whole(w) => {
            return if w.audience == v.audience {
                Ok(w.clone())
            } else {
                Err(BatchError::Audience)
            };
        }
        ViewBatch::Diff {
            audience,
            changes,
            narration,
        } => {
            if changes.is_empty() && narration.is_empty() {
                return Err(BatchError::Empty);
            }
            (*audience, changes)
        }
    };
    if audience != v.audience {
        return Err(BatchError::Audience);
    }
    if !canonical(changes) {
        return Err(BatchError::Order);
    }
    let mut out = v.clone();
    for c in changes {
        match c {
            Change::Tick(t) => {
                if *t == out.tick {
                    return Err(BatchError::Same);
                }
                out.tick = *t;
            }
            Change::Vanished(id) => match out.pieces.binary_search_by_key(id, |q| q.piece) {
                Ok(i) => {
                    out.pieces.remove(i);
                }
                Err(_) => return Err(BatchError::Missing),
            },
            Change::Appeared(q) => match out.pieces.binary_search_by_key(&q.piece, |p| p.piece) {
                Ok(_) => return Err(BatchError::Missing),
                Err(i) => out.pieces.insert(i, q.clone()),
            },
            Change::Changed(q) => match out.pieces.binary_search_by_key(&q.piece, |p| p.piece) {
                Err(_) => return Err(BatchError::Missing),
                Ok(i) if out.pieces.get(i) == Some(q) => return Err(BatchError::Same),
                Ok(i) => out.pieces[i] = q.clone(),
            },
            Change::Unmarked(id) => match out.marks.binary_search_by_key(id, |m| m.piece) {
                Ok(i) => {
                    out.marks.remove(i);
                }
                Err(_) => return Err(BatchError::Missing),
            },
            Change::Marked(m) => match out.marks.binary_search_by_key(&m.piece, |k| k.piece) {
                Ok(i) if out.marks.get(i) == Some(m) => return Err(BatchError::Same),
                Ok(i) => out.marks[i] = *m,
                Err(i) => out.marks.insert(i, *m),
            },
            Change::Doors(list) => {
                if *list == out.doors {
                    return Err(BatchError::Same);
                }
                out.doors.clone_from(list);
            }
            Change::Objects(list) => {
                if *list == out.objects {
                    return Err(BatchError::Same);
                }
                out.objects.clone_from(list);
            }
            Change::Floor(gain) => {
                let grown = out.floor.as_ref().and_then(|f| f.grown(gain));
                out.floor = Some(grown.ok_or(BatchError::Floor)?);
            }
        }
    }
    if out
        .marks
        .iter()
        .any(|m| piece_at(&out.pieces, m.piece).is_some())
    {
        return Err(BatchError::MarkInView);
    }
    if out.pieces.len() > MAX_PIECES {
        return Err(BatchError::TooMany);
    }
    Ok(out)
}

/// A peça do evento do relógio.
fn clock_piece(c: &ClockEvent) -> u32 {
    match c {
        ClockEvent::Declare { piece, .. }
        | ClockEvent::OffBeat { piece, .. }
        | ClockEvent::Delay { piece, .. }
        | ClockEvent::Dropped { piece }
        | ClockEvent::GiveUp { piece }
        | ClockEvent::NoTarget { piece }
        | ClockEvent::Fall { piece, .. } => *piece,
    }
}

/// A narração dos eventos `events` para a audiência (veja o módulo), com o estado depois deles e a vista nova. As recusas do
/// `tick` saem todas: quem tira as da ordem que o grupo não via é o [`filter`], que tem a vista de antes.
pub fn narrate(audience: Audience, board: &Board, new: &View, events: &[Event]) -> Vec<EventKind> {
    let party = |id: u32| {
        board.pieces().get(id).is_some_and(|p| match audience {
            Audience::Players => {
                matches!(p.owner, Owner::Player(_))
                    || (board.allies().get(id) == Some(&true) && !board.hidden().contains(id))
            }
        })
    };
    let shown = |id: u32| {
        let own = new.pieces.iter().find(|q| q.piece == id)?.own.as_ref()?;
        own.order.as_ref()
    };
    let known = |id: u32| party(id) || new.pieces.iter().any(|q| q.piece == id);
    let mut out = Vec::new();
    for e in events {
        match &e.kind {
            EventKind::Moved { piece, .. } if party(*piece) => out.push(e.kind.clone()),
            // a ação na porta vai com o número dela na vista; a de uma secreta que o grupo não conhece, a vista não traz
            EventKind::Clock(ClockEvent::Declare { piece, action })
                if matches!(action.kind, ActionKind::Door { .. }) =>
            {
                let own = new.pieces.iter().find(|q| q.piece == *piece);
                let time = own.and_then(|q| q.own.as_ref()?.time.as_ref());
                let running = time.and_then(|t| t.running.as_ref()).map(|r| r.action);
                if let Some(action) = running.filter(|a| matches!(a.kind, ActionKind::Door { .. }))
                {
                    out.push(EventKind::Clock(ClockEvent::Declare {
                        piece: *piece,
                        action,
                    }));
                }
            }
            // e a de tombar vai sem o objeto
            EventKind::Clock(ClockEvent::Declare { piece, action })
                if matches!(action.kind, ActionKind::Topple(_)) =>
            {
                if party(*piece) {
                    let (piece, mut action) = (*piece, *action);
                    action.kind = ActionKind::Topple(None);
                    out.push(EventKind::Clock(ClockEvent::Declare { piece, action }));
                }
            }
            EventKind::Clock(c) if party(clock_piece(c)) => out.push(e.kind.clone()),
            EventKind::Ordered { piece, order } if party(*piece) => {
                let told = match order {
                    Order::Approach { target, .. } | Order::Follow { target, .. } => known(*target),
                    // a de caminho que cruza um muro do grupo a vista não traz
                    Order::GoTo { .. } | Order::GoAlong { .. } => shown(*piece) == Some(order),
                    // a de usar vai com a porta no número do mapa dos jogadores, o da vista
                    Order::Use { .. } => {
                        if let Some(order @ Order::Use { .. }) = shown(*piece) {
                            out.push(EventKind::Ordered {
                                piece: *piece,
                                order: order.clone(),
                            });
                        }
                        false
                    }
                };
                if told {
                    out.push(e.kind.clone());
                }
            }
            EventKind::Entered { entries } => {
                let entries: Vec<_> = entries.iter().filter(|x| party(x.piece)).copied().collect();
                if !entries.is_empty() {
                    out.push(EventKind::Entered { entries });
                }
            }
            EventKind::TickClosed {
                tick,
                refused,
                drops,
                ..
            } => out.push(EventKind::TickClosed {
                tick: *tick,
                positions: Vec::new(),
                refused: refused
                    .iter()
                    .filter(|(id, _)| party(*id))
                    .copied()
                    .collect(),
                drops: drops.iter().filter(|(id, _)| party(*id)).copied().collect(),
                // nada disto é do jogador
                more: TickMore::default(),
            }),
            _ => {}
        }
    }
    out
}

/// O lote e a vista nova da audiência depois dos eventos `events` de uma intenção, no estado `board` de depois
/// deles: a vista nova é a [`project`](super::view::project) com a memória de `previous`. Sem a vista anterior, o lote é a vista inteira.
/// Com um `desfeito` ou um `restaurado` entre os eventos, também, salvo se a vista nova é igual à anterior: o desfazer de uma ação
/// longe da vista não deixa lote, como a ação não deixou. Sem mudança e sem narração, não há lote (`None`).
pub fn filter(
    previous: Option<&View>,
    board: &Board,
    map: &Map,
    audience: Audience,
    events: &[Event],
) -> (Option<ViewBatch>, View) {
    filter_with(previous.into(), board, map, audience, events)
}

/// O [`filter`] com o que se sabe de antes, que diz também se o chão vai na vista ([`Memory`]).
pub fn filter_with(
    memory: Memory<'_>,
    board: &Board,
    map: &Map,
    audience: Audience,
    events: &[Event],
) -> (Option<ViewBatch>, View) {
    let previous = memory.view();
    let new = project_with(board, map, audience, memory);
    let undone = events.iter().any(|e| is_turn(&e.kind));
    let batch = match previous {
        Some(prev) if !undone => {
            let changes = diff(prev, &new);
            let mut narration = narrate(audience, board, &new, events);
            // a recusa do passo diz que há uma ordem: só a de quem a vista já mostrava com uma
            for k in &mut narration {
                if let EventKind::TickClosed { refused, .. } = k {
                    refused.retain(|&(id, _)| {
                        let piece = prev.pieces.iter().find(|q| q.piece == id);
                        piece.is_some_and(|q| q.own.as_ref().is_some_and(|o| o.order.is_some()))
                    });
                }
            }
            // o que só acontece a quem age, numa peça que o grupo via livre: ela estava numa secreta que ele não conhece
            narration.retain(|k| match k {
                EventKind::Clock(
                    ClockEvent::GiveUp { piece }
                    | ClockEvent::Dropped { piece }
                    | ClockEvent::Delay { piece, .. },
                ) => piece_at(&prev.pieces, *piece)
                    .and_then(|q| q.own.as_ref()?.time.as_ref())
                    .is_some_and(|t| t.running.is_some()),
                _ => true,
            });
            (!changes.is_empty() || !narration.is_empty()).then_some(ViewBatch::Diff {
                audience,
                changes,
                narration,
            })
        }
        Some(prev) if *prev == new => None,
        _ => Some(ViewBatch::Whole(new.clone())),
    };
    (batch, new)
}
