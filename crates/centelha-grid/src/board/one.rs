//! Desfazer e refazer a última mudança de uma peça só, sem tocar nas outras (só o Mestre).
//!
//! O histórico não guarda como a peça estava: o motor o refaz uma vez, do instantâneo até agora, e anota cada mudança dela
//! ([`Trail`]). O evento que sai ([`EventKind::PieceBack`]) leva o estado inteiro da peça, e aplicá-lo não procura nada para
//! trás. Para o desfazer de todos ([`super::undo`]) ele é um evento comum.

use std::collections::BTreeSet;

use super::climbs;
use super::intent::{
    apply_kind, bad_history, blockers, fits_place, history, is_turn, lost_after, marks_were_seen,
    may_hide, may_use, placed_hidden, starts_after, still_going, target, to_mark, use_fits,
};
use super::view::{Audience, seen_among};
use super::{
    Board, Climber, Event, EventKind, Going, Hold, MAX_PIECES, Piece, Refusal, Role, Vitals, holds,
    vitals,
};
use crate::clock::{ActionKind, ClockEvent, PieceClock};
use crate::map::Map;
use crate::path::check_path;
use crate::run::Runs;
use crate::tick::Order;

/// O histórico mais longo, em bytes de JSON, em que se procura a mudança de uma peça. O custo segue o tamanho do texto, e
/// não o número de eventos. Fica abaixo dos tetos da função (16 MiB e 100.000 eventos: neste tamanho não cabem 50.000), e
/// por isso quem recusa é o motor, com a frase dele.
pub const PIECE_LOG_BYTES_MAX: usize = 2_000_000;

/// Uma peça inteira: o corpo, o tempo no relógio, a ordem, se está escondida ou é aliada, com as marcas do
/// [`Board::hidden`] e do [`Board::allies`], a Vida e as condições, e como escala, com o apoio. É só do servidor e do Mestre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PieceState {
    /// O corpo.
    pub body: Piece,
    /// O tempo no relógio, se ela está na luta.
    pub time: Option<PieceClock>,
    /// A ordem pendente.
    pub order: Option<Order>,
    /// Escondida, com a marca.
    pub hidden: Option<bool>,
    /// Aliada, com as intenções.
    pub ally: Option<bool>,
    /// A Vida e as condições.
    pub vitals: Vitals,
    /// Como escala, e em que se apoia.
    pub climber: Option<Climber>,
}

impl PieceState {
    /// A peça `id` como está no tabuleiro. `None` se não está nele.
    pub fn of(board: &Board, id: u32) -> Option<Self> {
        Some(Self {
            body: *board.pieces.get(id)?,
            time: board.clock.piece(id).cloned(),
            order: board.orders.get(id).cloned(),
            hidden: board.hidden.get(id).copied(),
            ally: board.allies.get(id).copied(),
            vitals: board.vitals.get(id).cloned().unwrap_or_default(),
            climber: board.climbers.get(id).copied(),
        })
    }

    /// De um para o outro, que não são iguais, só muda a Vida, o "não desmaia" ou uma condição.
    fn only_vitals(this: Option<&Self>, other: Option<&Self>) -> bool {
        this.zip(other).is_some_and(|(a, b)| {
            let vitals = b.vitals.clone();
            Self {
                vitals,
                ..a.clone()
            } == *b
        })
    }

    /// O mesmo que comparar com o [`PieceState::of`], sem copiar.
    fn is(this: Option<&Self>, board: &Board, id: u32) -> bool {
        match (this, board.pieces.get(id)) {
            (None, None) => true,
            (Some(s), Some(body)) => {
                s.body == *body
                    && s.time.as_ref() == board.clock.piece(id)
                    && s.order.as_ref() == board.orders.get(id)
                    && s.hidden.as_ref() == board.hidden.get(id)
                    && s.ally.as_ref() == board.allies.get(id)
                    && s.vitals == board.vitals.get(id).cloned().unwrap_or_default()
                    && s.climber.as_ref() == board.climbers.get(id)
            }
            _ => false,
        }
    }
}

/// A peça num Tick.
#[derive(Clone)]
struct Moment {
    tick: u32,
    state: Option<PieceState>,
    /// A mudança que veio depois só mexeu na Vida, no "não desmaia" ou nas condições: a volta não mexe no resto.
    /// Nenhum evento da mesma intenção se junta a uma dessas: elas não tiram ninguém da vista.
    vitals_only: bool,
}

/// Uma mudança da peça que ainda se desfaz.
struct Step {
    /// O evento, o primeiro da intenção.
    seq: u64,
    /// Como ela estava antes dele.
    before: Moment,
    /// A ida à marca que o [`super::validate`] daria, se a mudança podia tirar o alvo da vista ([`may_hide`]).
    mark: Option<Order>,
    /// Desde o `seq` só veio o que é da mesma intenção.
    open: bool,
}

/// O que o histórico diz de uma peça.
struct Trail {
    /// O estado de agora.
    board: Board,
    /// As mudanças, da mais velha à mais nova.
    done: Vec<Step>,
    /// As desfeitas que ainda voltam: o evento, e a peça de antes de desfazer.
    undone: Vec<(u64, Moment)>,
    /// Algo novo mexeu na peça depois do `base`: o que se podia refazer antes dele não volta.
    fresh: bool,
}

/// O evento `e` é da mesma intenção que abriu a mudança `step`, cujo evento é `first`, ou é o esconder logo depois de pôr.
/// `lost` diz se o grupo não vê o alvo da ordem de antes: a ordem igual à ida à marca, com ele à vista, foi dada à mão.
fn joins(step: &Step, first: Option<&Event>, e: &Event, lost: impl Fn(u32) -> bool) -> bool {
    let Some(first) = first else {
        return false;
    };
    let next = first.seq.checked_add(1) == Some(e.seq);
    match (&first.kind, &e.kind) {
        (a, b) if next && (placed_hidden(a, b) || starts_after(a, b)) => true,
        // na luta, a peça só anda por fora do Tick no andar fora de hora
        (
            EventKind::Clock(ClockEvent::OffBeat { .. }),
            EventKind::Moved { .. } | EventKind::Stood { .. },
        )
        | (_, EventKind::Fell { .. }) => next,
        (_, EventKind::Ordered { order, .. }) => {
            let chased = step.before.state.as_ref().and_then(|s| s.order.as_ref());
            step.open
                && step.mark.as_ref() == Some(order)
                && chased.and_then(target).is_some_and(lost)
        }
        _ => false,
    }
}

fn trail(base: &Board, map: &Map, log: &[Event], id: u32) -> Result<Trail, Refusal> {
    let valid = history(base.seq, log).map_err(bad_history)?.valid;
    let mut t = Trail {
        board: base.clone(),
        done: Vec::new(),
        undone: Vec::new(),
        fresh: false,
    };
    let at = |seq: u64| {
        let i = log.binary_search_by_key(&seq, |e| e.seq).ok()?;
        log.get(i)
    };
    let mut last = PieceState::of(base, id);
    for e in log {
        if is_turn(&e.kind) || valid.binary_search(&e.seq).is_err() {
            continue;
        }
        let tick = t.board.clock.tick();
        // a marca que o `validate` daria: onde o alvo está antes do evento
        let order = last.as_ref().and_then(|s| s.order.as_ref());
        let order = order.filter(|_| may_hide(&e.kind));
        let mark = order.and_then(|o| Some(to_mark(o, t.board.pieces.get(target(o)?)?.pos)));
        if !apply_kind(&mut t.board, map, &e.kind) {
            return Err(Refusal::BadHistory);
        }
        let same = PieceState::is(last.as_ref(), &t.board, id);
        let mut joined = false;
        match &e.kind {
            EventKind::PieceBack {
                piece, seq, redo, ..
            } if *piece == id => {
                let now = PieceState::of(&t.board, id);
                let vitals_only = PieceState::only_vitals(last.as_ref(), now.as_ref());
                let before = Moment {
                    tick,
                    state: std::mem::replace(&mut last, now),
                    vitals_only,
                };
                if *redo {
                    // o desfeito pode estar no base ou antes
                    let i = t.undone.iter().rposition(|u| u.0 == *seq).unwrap_or(0);
                    t.undone.truncate(i);
                    t.done.push(Step {
                        seq: *seq,
                        before,
                        mark: None,
                        open: false,
                    });
                } else {
                    // idem: com a mudança antes do base, nenhuma das de depois sobra
                    let i = t.done.iter().rposition(|s| s.seq == *seq).unwrap_or(0);
                    t.done.truncate(i);
                    t.undone.push((*seq, before));
                }
            }
            _ if !same => {
                let now = PieceState::of(&t.board, id);
                let vitals_only = PieceState::only_vitals(last.as_ref(), now.as_ref());
                let state = std::mem::replace(&mut last, now);
                t.fresh = true;
                t.undone.clear();
                let board = &t.board;
                let lost =
                    |t| seen_among(board, map, Audience::Players, &BTreeSet::from([t])).is_empty();
                if let Some(s) = t.done.last_mut().filter(|s| joins(s, at(s.seq), e, lost)) {
                    // no andar fora de hora, quem tira o alvo da vista é o segundo evento
                    s.mark = mark;
                    joined = true;
                } else {
                    t.done.push(Step {
                        seq: e.seq,
                        before: Moment {
                            tick,
                            state,
                            vitals_only,
                        },
                        mark,
                        open: true,
                    });
                    joined = true;
                }
            }
            _ => {}
        }
        // o que vem na mesma intenção e não mexe na peça: as outras que perdem o alvo, e os esbarrões
        let quiet = matches!(
            e.kind,
            EventKind::Ordered { .. }
                | EventKind::Bumped { .. }
                | EventKind::BumpsOmitted { .. }
                | EventKind::Fell { .. }
        );
        if let Some(s) = t.done.last_mut().filter(|_| !joined && !quiet) {
            s.open = false;
        }
    }
    t.board.seq = log.last().map_or(base.seq, |e| e.seq);
    Ok(t)
}

/// O Mestre desfaz a última mudança da peça `id`: ela volta inteira a como estava, com o tempo que faltava, e as outras e
/// as portas ficam. `base` e `log` são os do [`super::undo`]. Devolve o evento e o estado depois dele. Puro.
///
/// **É mudança** o que troca o corpo, o tempo, a ordem, a escondida, a aliada, a Vida ou uma condição, e o pôr e o tirar; o que saiu da mesma
/// intenção é uma só. A mudança que já não faria diferença é pulada. Cada pedido vai uma mudança mais para trás.
///
/// Sem mudança depois do `base`, a resposta é [`Refusal::OlderBase`], para quem chama descer a um mais antigo.
pub fn undo_piece(
    base: &Board,
    map: &Map,
    role: Role,
    log: &[Event],
    id: u32,
) -> Result<(Vec<Event>, Board), Refusal> {
    let mut t = start(base, map, role, log, id)?;
    while let Some(step) = t.done.pop() {
        // o base não diz o que foi o último evento dele, e este pode ser o resto da mesma intenção
        if base.seq > 0 && base.seq.checked_add(1) == Some(step.seq) {
            let first = log.iter().find(|e| e.seq == step.seq).map(|e| &e.kind);
            if first.is_some_and(may_follow) {
                return Err(Refusal::OlderBase);
            }
        }
        if let Some(done) = back(&t.board, map, id, (step.seq, false), step.before)? {
            return Ok(done);
        }
    }
    Err(match PieceState::of(&t.board, id) {
        _ if base.seq > 0 => Refusal::OlderBase,
        None if !t.fresh => Refusal::UnknownPiece,
        _ => Refusal::NothingToUndo,
    })
}

/// O Mestre refaz a última mudança desfeita da peça `id`, enquanto nada novo mexeu nela; as outras podem ter andado. É o
/// inverso do [`undo_piece`], com as mesmas regras.
pub fn redo_piece(
    base: &Board,
    map: &Map,
    role: Role,
    log: &[Event],
    id: u32,
) -> Result<(Vec<Event>, Board), Refusal> {
    let mut t = start(base, map, role, log, id)?;
    while let Some((seq, after)) = t.undone.pop() {
        if let Some(done) = back(&t.board, map, id, (seq, true), after)? {
            return Ok(done);
        }
    }
    Err(if base.seq > 0 && !t.fresh {
        Refusal::OlderBase
    } else {
        Refusal::NothingToRedo
    })
}

fn start(base: &Board, map: &Map, role: Role, log: &[Event], id: u32) -> Result<Trail, Refusal> {
    if role != Role::Master {
        return Err(Refusal::MasterOnly);
    }
    if base.map != Board::map_hash(map) {
        return Err(Refusal::MapMismatch);
    }
    trail(base, map, log, id)
}

/// O evento que pode ser o segundo de uma intenção ([`joins`]).
fn may_follow(kind: &EventKind) -> bool {
    match kind {
        EventKind::Hidden { mark, .. } => !mark,
        EventKind::Moved { .. }
        | EventKind::Stood { .. }
        | EventKind::Ordered { .. }
        | EventKind::Fell { .. } => true,
        EventKind::Clock(ClockEvent::Declare { action, .. }) => {
            matches!(action.kind, ActionKind::Door { .. })
        }
        _ => false,
    }
}

/// O evento que devolve a peça `id` a `then`, e o estado depois dele. `None` se ela já está assim.
fn back(
    board: &Board,
    map: &Map,
    id: u32,
    (seq, redo): (u64, bool),
    then: Moment,
) -> Result<Option<(Vec<Event>, Board)>, Refusal> {
    let passed = board.clock.tick().checked_sub(then.tick);
    let passed = passed.ok_or(Refusal::BadHistory)?;
    let now = PieceState::of(board, id).filter(|_| then.vitals_only);
    let state = then.state.map(|mut s| {
        // o relógio e a ordem ficam os de agora: o grupo veria o tempo da peça mudar sem motivo à vista
        if let Some(now) = now {
            let vitals = s.vitals;
            return PieceState { vitals, ..now };
        }
        s.time = s.time.map(|t| t.later(passed));
        // o alvo que não existe mais leva a ordem
        let gone = |o: &Order| target(o).is_some_and(|t| !board.pieces.contains(t));
        s.order = s.order.filter(|o| !gone(o));
        s
    });
    // o apoio pode não existir mais: a porta secreta que o grupo passou a conhecer. A peça volta ao chão, onde estava
    let state = state.map(|mut s| {
        let there = (&s.body, s.body.pos);
        let bare = &*map.bare();
        let runs = Runs::new(bare.walls());
        let lost = |c: &Climber| !holds::holds(board, (bare, &runs), there, c);
        if s.climber.as_ref().is_some_and(lost) {
            s.climber = s.climber.map(|c| Climber { hold: None, ..c });
        }
        s
    });
    if PieceState::is(state.as_ref(), board, id) {
        return Ok(None);
    }
    if let Some(s) = &state {
        room(board, map, id, (&s.body, s.climber.and_then(|c| c.hold)))?;
    }
    let event = |state, going| EventKind::PieceBack {
        piece: id,
        seq,
        redo,
        state,
        going,
    };
    let kind = event(state.clone().map(Box::new), Vec::new());
    let before = |ids: &_| seen_among(board, map, Audience::Players, ids);
    let mut state = state;
    let mut going = Vec::new();
    for (piece, mark) in lost_after(board, map, std::slice::from_ref(&kind), &before) {
        let Some(mark) = mark else {
            continue;
        };
        match &mut state {
            // a volta dela mesma tirou o alvo da vista: a ordem já volta como a ida à marca
            Some(s) if piece == id => s.order = s.order.take().map(|o| to_mark(&o, mark)),
            _ => going.push(Going::ToMark { piece, mark }),
        }
    }
    let kind = event(state.map(Box::new), going);
    let mut after = board.clone();
    if !apply_kind(&mut after, map, &kind) {
        return Err(Refusal::BadHistory);
    }
    after.seq = board.seq.checked_add(1).ok_or(Refusal::Overflow)?;
    let event = Event {
        v: kind.version(),
        seq: after.seq,
        kind,
    };
    Ok(Some((vec![event], after)))
}

fn hold_of(board: &Board, id: u32) -> Option<Hold> {
    board.climbers.get(id)?.hold
}

/// A peça cabe de volta onde estava: sem muro, porta fechada nem peça que a barre. A que não sai do lugar cabe sempre.
/// Na parede e no teto, só quem está à altura dela a barra.
fn room(
    board: &Board,
    map: &Map,
    id: u32,
    (body, hold): (&Piece, Option<Hold>),
) -> Result<(), Refusal> {
    let size = |p: &Piece| (p.pos, p.radius, p.standing, p.swarm);
    match board.pieces.get(id) {
        Some(now) if size(now) == size(body) && hold == hold_of(board, id) => return Ok(()),
        None if board.pieces.len() >= MAX_PIECES => return Err(Refusal::TooMany),
        _ => {}
    }
    if hold.is_some() {
        let taken = climbs::taken_by(board, map, (id, body), hold);
        return taken.map_or(Ok(()), |piece| Err(Refusal::TakenBy { piece }));
    }
    if fits_place(board, map, (Some(id), body), body.pos) {
        return Ok(());
    }
    let there = [body.pos, body.pos];
    let bars = |s| check_path(body.pass_radius(), &there, &[], &[s], &[]).is_err();
    let mut others = blockers(board, map, Some(id), body).into_iter();
    Err(match others.find(|&(_, s)| bars(s)) {
        Some((piece, _)) => Refusal::TakenBy { piece },
        None => Refusal::Occupied,
    })
}

/// Aplica o `peca_devolvida`. `false`, e nada muda, se ele não casa com o estado: a peça já está assim, o estado não caberia
/// num instantâneo, ou a ida à marca é de quem o fechamento do Tick também não aceitaria.
pub(super) fn apply_back(
    board: &mut Board,
    map: &Map,
    id: u32,
    state: Option<&PieceState>,
    going: &[Going],
) -> bool {
    let mut marks = Vec::with_capacity(going.len());
    for &g in going {
        let mark = matches!(g, Going::ToMark { .. }) && g.piece() != id;
        let Some(order) = still_going(board, g).filter(|_| mark) else {
            return false;
        };
        marks.push((g.piece(), order));
    }
    let listed = going.windows(2).all(|w| w[0].piece() < w[1].piece());
    if !listed || PieceState::is(state, board, id) || !marks_were_seen(board, map, going) {
        return false;
    }
    let mut b = board.clone();
    match state {
        None => {
            if !apply_kind(&mut b, map, &EventKind::Removed { piece: id }) {
                return false;
            }
        }
        Some(s) => {
            let new = b.pieces.insert(id, s.body).is_none();
            b.clock.put(id, s.time.clone());
            b.orders.remove(id);
            b.hidden.remove(id);
            b.allies.remove(id);
            if let Some(o) = &s.order {
                b.orders.insert(id, o.clone());
            }
            if let Some(mark) = s.hidden {
                b.hidden.insert(id, mark);
            }
            if let Some(shows) = s.ally {
                b.allies.insert(id, shows);
            }
            vitals::put(&mut b, id, s.vitals.clone());
            b.climbers.remove(id);
            if let Some(c) = s.climber {
                b.climbers.insert(id, c);
            }
            let door = b.clock.at_doors().find(|d| d.0 == id);
            let bare = &*map.bare();
            let runs = Runs::new(bare.walls());
            let fits = (!new || b.pieces.len() <= MAX_PIECES)
                && s.body.is_valid()
                && s.time.as_ref().is_none_or(PieceClock::is_valid)
                && s.order
                    .as_ref()
                    .is_none_or(|o| use_fits(&b, map, id, o) && climbs::serves(&b, map, id, o))
                && door.is_none_or(|(_, wall, what)| may_use(&b, map, id, (wall, what)))
                && (s.climber.as_ref())
                    .is_none_or(|c| holds::holds(&b, (bare, &runs), (&s.body, s.body.pos), c));
            if !fits {
                return false;
            }
        }
    }
    for (piece, order) in marks {
        b.orders.insert(piece, order);
    }
    if b.check().is_err() {
        return false;
    }
    *board = b;
    true
}
