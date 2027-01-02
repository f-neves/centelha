//! As consequências (tarefa 143): o motor dá, na mesma intenção, eventos que vêm por causa do primeiro. São três:
//! o `esbarrou` (a rota ou o Tick em que a peça de um jogador parou no que o grupo não via), o `esbarroes_omitidos`
//! (quantos `esbarrou` do Tick não couberam) e a `ordem` convertida (a de seguir, ou de ir de encontro, cujo alvo saiu
//! da vista e que virou a ida à marca). O desfazer é sempre do último evento: a ordem convertida sai antes do que a
//! causou, e os esbarrões saem junto com ele (`undo`). O registro os mostra debaixo da causa, e o Desfazer diz o que vai sair.
//!
//! O evento não diz de que intenção veio: a causa sai do histórico, pelas regras do motor (CONTRACTS, `board`, fatia
//! c4 do ADR 0018). Os `esbarrou` de um Tick são os que o motor dá ao fechá-lo de novo no estado de antes.
//!
//! Um Tick pode trazer muitos `esbarrou`. O histórico guarda todos, e o registro os junta ([`Table::rows`]): uma linha
//! por peça de jogador, e uma só para as peças do Mestre.

use centelha_grid::Point;
use centelha_grid::board::{
    Board, Bump, Event, EventKind, Intent, Owner, Role, apply, placed_hidden, reaches_door, replay,
    validate,
};
use centelha_grid::clock::ActionKind;
use centelha_grid::door::DoorUse;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use std::cell::Ref;

use super::Table;
use super::stuck::{Stuck, stuck};
use crate::combat::{Held, capital, closing, held, listed, on_blow};

/// De que evento uma consequência veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    /// O evento que a causou.
    pub cause: u64,
    /// O alvo que saiu da vista (só na ordem convertida).
    pub target: Option<u32>,
}

/// Uma linha do registro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Os eventos que ela conta.
    pub seqs: Vec<u64>,
    /// A frase.
    pub text: String,
    /// Consequência do evento de antes.
    pub because: bool,
    /// O que a linha mostra ao abrir, um esbarrão por linha (nada: a frase já diz tudo).
    pub more: Vec<String>,
    /// Os eventos da linha igual do Tick de antes, que esta substitui.
    pub joins: Vec<u64>,
}

/// O que o evento de um Tick fechado, ou do completar, não diz, e sai do estado de antes e do de depois.
#[derive(Debug, Clone, Default)]
pub(super) struct TickFacts {
    /// As peças que estavam no Golpe.
    struck: Vec<u32>,
    /// As portas a que alguém chegou.
    pub(super) reached: Vec<usize>,
    /// As portas que alguém ia acabar de fechar e ficaram abertas.
    pub(super) held: Vec<Held>,
    /// As peças cuja ordem de passar por uma janela acabou no Tick com ela fechada.
    pub(super) shut_out: Vec<u32>,
    /// As peças que miram outra e não saíram do lugar neste Tick.
    pub(super) stuck: Vec<Stuck>,
}

/// Os `esbarrou` do fechamento de um Tick, ou do completar.
#[derive(Debug, Clone)]
pub(super) struct TickBumps {
    /// O evento do fechamento.
    tick: u64,
    /// Os `esbarrou` que o motor dá, na ordem dele, logo depois do fechamento.
    kinds: Vec<EventKind>,
    /// As peças de jogador no tabuleiro de antes: a peça pode ter saído depois.
    players: Vec<u32>,
}

/// Quantas coisas em que uma peça de jogador esbarrou a linha dela cita, sem abrir.
const BUMPS_SHOWN: usize = 6;

/// Quantos eventos a frase do "desfaça antes" cita.
const CHAIN_SHOWN: usize = 3;

/// O evento pode tirar uma peça da vista do grupo: só depois destes o motor converte uma ordem.
fn may_hide(k: &EventKind) -> bool {
    matches!(
        k,
        EventKind::Removed { .. }
            | EventKind::Moved { .. }
            | EventKind::Repositioned { .. }
            | EventKind::Downed { .. }
            | EventKind::Stood { .. }
            | EventKind::Door { .. }
            | EventKind::DoorAdjusted { .. }
            | EventKind::DoorStruck { .. }
            | EventKind::ObjectSet { .. }
            | EventKind::ObjectStruck { .. }
            | EventKind::Hidden { .. }
            | EventKind::Unallied { .. }
            | EventKind::HpSet { fell: true, .. }
            | EventKind::StaysUpSet { fell: true, .. }
            | EventKind::StaysUpSet { up: Some(_), .. }
    )
}

/// O alvo que a ordem de antes perseguia, se a de agora (`ir` até `now`) é a conversão dela.
fn converted(before: &Board, piece: u32, now: &Order) -> Option<u32> {
    let Order::GoTo { dest, speed, jump } = now else {
        return None;
    };
    let (target, was) = match before.orders().get(piece)? {
        Order::Approach {
            target,
            speed,
            jump,
        } => (*target, (*speed, *jump)),
        Order::Follow { target, speed } => (*target, (*speed, false)),
        _ => return None,
    };
    let player = matches!(before.pieces().get(piece)?.owner, Owner::Player(_));
    let mark = before.pieces().get(target)?.pos;
    (player && was == (*speed, *jump) && mark == *dest).then_some(target)
}

/// O que se deduz do evento `k`, o fechamento de um Tick ou o completar, que leva de `before` a `after`. Nada, se é outro.
pub(super) fn facts(map: &Map, before: &Board, after: &Board, k: &EventKind) -> Option<TickFacts> {
    let (struck, doors, more) = match k {
        EventKind::TickClosed { more, .. } => (on_blow(before), closing(before), more),
        EventKind::Completed { piece, more, .. } => {
            (Vec::new(), closed_by(*piece, before, after, map), more)
        }
        _ => return None,
    };
    let to = |&id: &u32| match before.orders().get(id)? {
        Order::Use { wall, .. } => Some(*wall),
        _ => None,
    };
    Some(TickFacts {
        struck,
        reached: more.users.iter().filter_map(to).collect(),
        held: held(before, after, map, doors),
        shut_out: shut_out(before, after, k),
        stuck: stuck(map, before, after, k),
    })
}

/// As peças que iam passar por uma janela, e a ordem acabou neste Tick com ela fechada, sem gastar a ação. O evento não o diz.
fn shut_out(before: &Board, after: &Board, k: &EventKind) -> Vec<u32> {
    if !matches!(k, EventKind::TickClosed { .. }) {
        return Vec::new();
    }
    // a que chega e começa a passar achou a janela aberta
    let ended = |(&id, o): (&u32, &Order)| match o {
        Order::Use {
            wall,
            what: DoorUse::Pass,
            ..
        } => {
            let shut = after.doors().get(*wall)?.state == DoorState::Closed;
            let gone = after.orders().get(id).is_none();
            (shut && gone).then_some(id)
        }
        _ => None,
    };
    before.orders().iter().filter_map(ended).collect()
}

/// As portas que a peça `id` fecharia ao completar o que faz: a da ação em curso, e a da ordem, se ela chegou lá.
fn closed_by(id: u32, before: &Board, after: &Board, map: &Map) -> Vec<usize> {
    let shuts = |what: DoorUse| what.state() == Some(DoorState::Closed);
    let now = match before.clock().action(id).map(|a| a.kind) {
        Some(ActionKind::Door { wall, what }) if shuts(what) => Some(wall),
        _ => None,
    };
    let then = match before.orders().get(id) {
        Some(Order::Use { wall, what, .. }) if shuts(*what) => {
            let at = after.pieces().get(id).map(|p| p.pos);
            at.filter(|&at| reaches_door(before, map, (id, at), *wall))
                .map(|_| *wall)
        }
        _ => None,
    };
    now.into_iter().chain(then).collect()
}

impl Table {
    /// O estado logo antes do evento de índice `i` do histórico.
    fn before(&self, i: usize) -> Option<Board> {
        if let Some((_, b)) = self.near.iter().find(|(at, _)| *at == i) {
            return Some(b.clone());
        }
        replay(&self.base, &self.map, self.log.get(..i)?).ok()
    }

    pub(super) fn at(&self, seq: u64) -> Option<(usize, &Event)> {
        self.log
            .iter()
            .enumerate()
            .rev()
            .find(|(_, e)| e.seq == seq)
    }

    /// De que evento o `seq` é consequência, se é de algum.
    pub fn link(&self, seq: u64) -> Option<Link> {
        let (i, e) = self.at(seq)?;
        // as consequências vêm coladas na causa, umas depois das outras
        let (c, cause) = self.log.get(..i)?.iter().enumerate().rev().find(|(_, p)| {
            !matches!(
                p.kind,
                EventKind::Bumped { .. }
                    | EventKind::Fell { .. }
                    | EventKind::Ordered {
                        order: Order::GoTo { .. },
                        ..
                    }
            )
        })?;
        let target = match (&e.kind, &cause.kind) {
            // a rota cortada: a `movida` da mesma peça, logo antes
            (EventKind::Bumped { piece, .. }, EventKind::Moved { piece: who, .. }) => {
                (piece == who && c + 1 == i).then_some(None)
            }
            // o Tick: a peça pode nem ter tido ordem nele, e o esbarrou logo depois pode ser de outra intenção
            (
                k @ EventKind::Bumped { .. },
                EventKind::TickClosed { .. } | EventKind::Completed { .. },
            ) => {
                // a queda vem entre o fechamento e eles
                let list = self.log.get(c + 1..i)?.iter();
                let nth = list.filter(|e| !matches!(e.kind, EventKind::Fell { .. }));
                (self.tick_bumps(c, cause.seq)?.kinds.get(nth.count()) == Some(k)).then_some(None)
            }
            (EventKind::Fell { .. }, _) => (c + 1 == i).then_some(None),
            // a conta dos que não couberam: fecha a lista dos `esbarrou` do Tick
            (
                EventKind::BumpsOmitted { .. },
                EventKind::TickClosed { .. } | EventKind::Completed { .. },
            ) => {
                let list = self.log.get(c + 1..i)?;
                let bumps =
                    |e: &Event| matches!(e.kind, EventKind::Bumped { .. } | EventKind::Fell { .. });
                list.iter().all(bumps).then_some(None)
            }
            (EventKind::Ordered { piece, order }, k) if may_hide(k) => {
                converted(&self.before(c)?, *piece, order).map(Some)
            }
            _ => None,
        }?;
        Some(Link {
            cause: cause.seq,
            target,
        })
    }

    /// O que se deduz do fechamento, ou do completar, de número `tick`, no índice `c` do histórico. Vazio, se ele é outro
    /// evento. O que chegou com a tela aberta já veio deduzido ([`Table::take`]).
    pub(super) fn tick_facts(&self, c: usize, tick: u64) -> TickFacts {
        if let Some(f) = self.tick_facts.borrow().get(&tick) {
            return f.clone();
        }
        let find = || {
            let e = self.log.get(c)?;
            if !matches!(
                e.kind,
                EventKind::TickClosed { .. } | EventKind::Completed { .. }
            ) {
                return None;
            }
            let before = self.before(c)?;
            let mut after = before.clone();
            apply(&mut after, &self.map, e).ok()?;
            facts(&self.map, &before, &after, &e.kind)
        };
        let found = find().unwrap_or_default();
        self.tick_facts.borrow_mut().insert(tick, found.clone());
        found
    }

    /// Os `esbarrou` do fechamento, ou do completar, de número `tick`, no índice `c` do histórico. O último fica guardado: a
    /// prévia do Desfazer pergunta a cada gesto.
    fn tick_bumps(&self, c: usize, tick: u64) -> Option<Ref<'_, TickBumps>> {
        if self
            .tick_bumps
            .borrow()
            .as_ref()
            .is_none_or(|b| b.tick != tick)
        {
            let e = self.log.get(c)?;
            let who = match e.kind {
                EventKind::Completed { piece, .. } => Some(piece),
                EventKind::TickClosed { .. } => None,
                _ => return None,
            };
            let before = self.before(c)?;
            let intent = who.map_or(Intent::CloseTick, |piece| Intent::Complete { piece });
            let events = validate(&before, &self.map, Role::Master, &intent).ok()?;
            let pieces = before.pieces().iter();
            *self.tick_bumps.borrow_mut() = Some(TickBumps {
                tick,
                kinds: events
                    .into_iter()
                    .map(|e| e.kind)
                    .filter(|k| matches!(k, EventKind::Bumped { .. }))
                    .collect(),
                players: pieces
                    .filter(|(_, p)| matches!(p.owner, Owner::Player(_)))
                    .map(|(&id, _)| id)
                    .collect(),
            });
        }
        Ref::filter_map(self.tick_bumps.borrow(), Option::as_ref).ok()
    }

    /// As linhas do registro dos eventos `fresh`, que a tela já tem: uma por evento, menos nos esbarrões de um Tick,
    /// que saem numa linha por peça de jogador e depois numa só para todas as do Mestre. A igual à do Tick de antes a
    /// substitui.
    pub fn rows(&self, fresh: &[Event]) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut rest = fresh;
        while let Some((e, after)) = rest.split_first() {
            if let Some((row, many)) = self.undone_row(rest).or_else(|| self.redone_row(rest)) {
                rows.push(row);
                rest = rest.get(many..).unwrap_or_default();
                continue;
            }
            let Some(tick) = self.tick_of(e.seq) else {
                rows.push(self.row(e.seq));
                rest = after;
                continue;
            };
            let many = rest
                .iter()
                .take_while(|e| self.tick_of(e.seq) == Some(tick))
                .count();
            let (bumps, after) = rest.split_at(many);
            rest = after;
            rows.extend(self.tick_rows(bumps, tick));
        }
        rows
    }

    /// As linhas dos esbarrões `bumps`, do Tick de número `tick`; no fim, a conta dos que não couberam nele.
    fn tick_rows(&self, bumps: &[Event], tick: u64) -> Vec<Row> {
        let known = self.at(tick).and_then(|(c, _)| self.tick_bumps(c, tick));
        let players = known.map(|k| k.players.clone()).unwrap_or_default();
        let mine: Vec<(u64, u32, Bump, Point)> = bumps
            .iter()
            .filter_map(|e| match e.kind {
                EventKind::Bumped { piece, into, pos } => Some((e.seq, piece, into, pos)),
                _ => None,
            })
            .collect();
        let (own, others): (Vec<_>, Vec<_>) =
            mine.into_iter().partition(|b| players.contains(&b.1));
        // o motor os dá em ordem de peça
        let fell = |e: &&Event| matches!(e.kind, EventKind::Fell { .. });
        let falls = bumps.iter().filter(fell);
        let mut rows: Vec<Row> = falls.map(|e| self.row(e.seq)).collect();
        let own = own.chunk_by(|a, b| a.1 == b.1);
        rows.extend(own.filter_map(|g| self.piece_row(g)));
        if !others.is_empty() {
            let text = format!(
                "peças do Mestre esbarraram {} vezes no que o grupo não via.",
                others.len()
            );
            rows.push(self.folded(1, &others, &text));
        }
        let omitted = |e: &&Event| matches!(e.kind, EventKind::BumpsOmitted { .. });
        rows.extend(bumps.iter().filter(omitted).map(|e| self.row(e.seq)));
        let old = self.valid_before(tick);
        for row in &mut rows {
            self.join(row, &old, &players);
        }
        rows
    }

    /// O fechamento de Tick de que o evento `seq` é consequência.
    pub(super) fn tick_of(&self, seq: u64) -> Option<u64> {
        let (_, e) = self.at(self.link(seq)?.cause)?;
        matches!(e.kind, EventKind::TickClosed { .. }).then_some(e.seq)
    }

    fn row(&self, seq: u64) -> Row {
        let (text, because) = self.line(seq);
        Row {
            seqs: vec![seq],
            text,
            because,
            more: Vec::new(),
            joins: Vec::new(),
        }
    }

    /// A linha dos esbarrões de uma peça de jogador num Tick: todos param no mesmo ponto, o do fim dele.
    fn piece_row(&self, bumps: &[(u64, u32, Bump, Point)]) -> Option<Row> {
        let piece = bumps.first()?.1;
        let mut pieces = Vec::new();
        let mut walls = Vec::new();
        let mut objects = Vec::new();
        for (_, _, into, _) in bumps {
            match into {
                Bump::Piece(p) => pieces.push(self.on(*p)),
                Bump::Wall(_) => walls.push("na porta".to_owned()),
                Bump::Object(_) => objects.push("num objeto".to_owned()),
            }
        }
        let long = bumps.len() > BUMPS_SHOWN;
        if long && pieces.len() > 1 {
            pieces = vec![format!("em {} peças", pieces.len())];
        }
        if walls.len() > 1 {
            walls = vec![format!("em {} portas", walls.len())];
        }
        if objects.len() > 1 {
            objects = vec![format!("em {} objetos", objects.len())];
        }
        pieces.append(&mut walls);
        pieces.append(&mut objects);
        let text = format!("{} esbarrou {} e parou.", self.who(piece), listed(&pieces));
        Some(self.folded(BUMPS_SHOWN, bumps, &text))
    }

    /// A linha de vários esbarrões, que abre se eles passam de `shown`; a de um só fica como sempre.
    fn folded(&self, shown: usize, bumps: &[(u64, u32, Bump, Point)], text: &str) -> Row {
        if let [(seq, ..)] = bumps {
            return self.row(*seq);
        }
        let more = if bumps.len() > shown {
            bumps
                .iter()
                .map(|b| capital(&self.told(b.0, None)))
                .collect()
        } else {
            Vec::new()
        };
        Row {
            seqs: bumps.iter().map(|b| b.0).collect(),
            text: format!("Por causa disso: {text}"),
            because: true,
            more,
            joins: Vec::new(),
        }
    }

    /// O que o evento `seq` fez, como no meio da frase: a da consequência diz também por que a peça mudou de ordem, e a do
    /// Tick, de quem foi o golpe.
    pub(super) fn told(&self, seq: u64, link: Option<Link>) -> String {
        let Some((c, e)) = self.at(seq) else {
            return String::new();
        };
        match (&e.kind, link.and_then(|l| l.target)) {
            (
                EventKind::TickClosed {
                    tick,
                    positions,
                    refused,
                    ..
                },
                _,
            ) => {
                let struck = self.tick_facts(c, seq).struck;
                let moved = positions.iter().map(|p| p.0);
                self.tick_line(*tick, moved, &self.fresh_refusals(seq, refused), &struck)
            }
            (
                EventKind::Ordered {
                    piece,
                    order: Order::GoTo { .. },
                },
                Some(target),
            ) => format!(
                "{} perdeu {} de vista e vai até onde o alvo estava.",
                self.who(*piece),
                self.who(target)
            ),
            (k, _) => self.event_line(k),
        }
    }

    /// A linha do registro do evento `seq`, e se ele é consequência do de antes.
    pub fn line(&self, seq: u64) -> (String, bool) {
        let link = self.link(seq);
        let mut text = self.told(seq, link);
        // só na linha do registro: a do desfazer repete a abertura, e não explica de novo
        if let Some((
            _,
            Event {
                kind:
                    EventKind::Door {
                        wall,
                        state: DoorState::Open,
                        ..
                    },
                ..
            },
        )) = self.at(seq)
        {
            let more = crate::window::hint(self.map(), *wall, true);
            text = format!("{}{more}.", text.trim_end_matches('.'));
        }
        if link.is_some() {
            (format!("Por causa disso: {text}"), true)
        } else {
            (capital(&text), false)
        }
    }

    /// A peça que o evento `seq` escondeu logo depois de o anterior a pôr: os dois saem num pedido só.
    pub(super) fn put_hidden(&self, seq: u64) -> Option<u32> {
        let (_, put) = self.at(seq.checked_sub(1)?)?;
        let (_, hid) = self.at(seq)?;
        match hid.kind {
            EventKind::Hidden { piece, .. } if placed_hidden(&put.kind, &hid.kind) => Some(piece),
            _ => None,
        }
    }

    /// O que o Desfazer do evento `seq` faz, em frase.
    pub(super) fn undo_line(&self, seq: u64) -> String {
        if let Some(piece) = self.put_hidden(seq) {
            return format!("Desfaz: {} sai do mapa.", self.who(piece));
        }
        let mut t = format!("{}.", self.turned("Desfaz", seq));
        if let Some(l) = self.link(seq) {
            let cause = self.told(l.cause, None);
            t.push_str(&format!(" Veio disto, que se desfaz depois: {cause}"));
        }
        t
    }

    /// A recusa de desfazer o evento `asked`, que não é o último: o que desfazer antes, do mais novo ao mais velho.
    /// Se para esta tela ele é o último, foi a mesa que andou: a tela ainda não tem o evento mais novo.
    pub fn not_last_line(&self, asked: u64) -> String {
        let after: Vec<u64> = self
            .valid()
            .into_iter()
            .rev()
            .take_while(|&s| s > asked)
            .collect();
        if after.is_empty() {
            return "Recusado: outra tela já mudou a mesa depois disso. Espere a mudança chegar e desfaça o que veio por último.".to_owned();
        }
        let shown: Vec<String> = after
            .iter()
            .take(CHAIN_SHOWN)
            .map(|&s| {
                let text = self.told(s, self.link(s));
                format!("“{}”", capital(text.trim_end_matches('.')))
            })
            .collect();
        let mut t = format!("Recusado: desfaça antes {}", shown.join(", depois "));
        if let Some(more) = after.len().checked_sub(CHAIN_SHOWN).filter(|&n| n > 0) {
            t.push_str(&format!(", e mais {more}"));
        }
        t.push('.');
        t
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::board::{Bump, Intent, Piece};

    use super::super::tests::{event_line, going_lines, log_through, map, preview_text, uid};
    use super::super::*;
    use super::*;

    /// A mesa depois do passo `n` do cenário das fixtures, e o servidor de mentira nela.
    fn at(n: usize) -> (Table, FakeServer) {
        (
            Table::open(&map(), Mode::Pgr, &log_through(n)).unwrap(),
            FakeServer::new(&map(), Mode::Pgr, &log_through(n)).unwrap(),
        )
    }

    /// Manda a intenção e põe a resposta na mesa: os números dos eventos.
    fn go(t: &mut Table, f: &FakeServer, i: &Intent) -> Vec<u64> {
        let n = f.received().len() + 1;
        match read_reply(&f.answer(&intent_text(i).unwrap(), &uid(n))).unwrap() {
            Reply::Events { events, .. } => t
                .take_fresh(events)
                .unwrap()
                .iter()
                .map(|e| e.seq)
                .collect(),
            Reply::Refused { phrase, .. } => panic!("recusado: {phrase}"),
        }
    }

    /// Os passos 44 a 47: a ordem convertida pertence ao esconder, e o esbarrou, ao fechamento do Tick.
    #[test]
    fn the_converted_order_and_the_tick_bump_belong_to_what_caused_them() {
        let (t, _) = at(47);
        let links: Vec<(u64, Link)> = t
            .log()
            .iter()
            .filter_map(|e| t.link(e.seq).map(|l| (e.seq, l)))
            .collect();
        let bump = |cause| Link {
            cause,
            target: None,
        };
        assert_eq!(
            links,
            vec![
                // o passo 43: a rota cortada e o esbarrou
                (25, bump(24)),
                (
                    29,
                    Link {
                        cause: 28,
                        target: Some(7)
                    }
                ),
                (31, bump(30)),
            ]
        );
        assert_eq!(
            t.line(28),
            ("A peça 7 se escondeu, com a marca.".to_owned(), false)
        );
        assert_eq!(
            t.line(29),
            (
                "Por causa disso: a peça 1 perdeu a peça 7 de vista e vai até onde o alvo estava."
                    .to_owned(),
                true
            )
        );
        assert_eq!(
            t.line(31),
            (
                "Por causa disso: a peça 1 esbarrou na peça 7 e parou.".to_owned(),
                true
            )
        );
        assert_eq!(t.link(99), None);
        assert_eq!(t.line(99), (String::new(), false));
    }

    /// A ordem dada de propósito não é consequência, nem a que chega ao mesmo ponto com outro passo.
    #[test]
    fn an_order_given_by_hand_is_not_a_consequence() {
        let (t, _) = at(46);
        assert!(t.link(29).is_some());
        let (mut t, f) = at(45);
        // a peça 7 à vista ainda: esconder converte; a ordem nova do Mestre à peça 1 não vem do esconder
        assert_eq!(go(&mut t, &f, &hide_intent(7, false)), vec![28, 29]);
        for (dest, speed) in [((300, 310), 100), ((300, 300), 101)] {
            let again = Intent::Order {
                piece: 1,
                order: Order::GoTo {
                    dest: Point::new(dest.0, dest.1).unwrap(),
                    speed,
                    jump: false,
                },
            };
            let seq = go(&mut t, &f, &again)[0];
            assert_eq!(t.link(seq), None, "{dest:?} {speed}");
            assert_eq!(t.line(seq), ("A peça 1 vai andar.".to_owned(), false));
        }
        // a ordem de ir aonde o alvo está, depois de um evento que não tira ninguém da vista: foi dada por alguém
        let (mut t, f) = at(45);
        let turn = Intent::Face {
            piece: 3,
            facing: Dir::new(0, 1).unwrap(),
        };
        go(&mut t, &f, &turn);
        let there = Intent::Order {
            piece: 1,
            order: Order::GoTo {
                dest: Point::new(300, 300).unwrap(),
                speed: 100,
                jump: false,
            },
        };
        let seq = go(&mut t, &f, &there)[0];
        assert_eq!(t.link(seq), None);
        // e o esconder de uma peça que ninguém persegue não puxa nada
        let (mut t, f) = at(44);
        assert_eq!(go(&mut t, &f, &hide_intent(7, true)), vec![28 - 1]);
    }

    /// Tirar o alvo também converte: o estado de antes ainda tem a peça.
    #[test]
    fn the_target_that_was_removed_or_moved_away_gives_the_same_line() {
        let (mut t, f) = at(45);
        let seqs = go(&mut t, &f, &remove_intent(7));
        assert_eq!(seqs, vec![28, 29]);
        assert_eq!(t.link(29).unwrap().target, Some(7));
        assert!(t.line(29).0.contains("perdeu a peça 7 de vista"));
    }

    /// Os outros três gestos que tiram o alvo da vista, no motor de verdade: levar a peça para trás do muro, fechar a
    /// porta por onde o grupo a via, e desaliar o NPC que a via.
    #[test]
    fn the_target_lost_by_a_move_a_door_or_an_ally_also_links() {
        let p = |x, y| Point::new(x, y).unwrap();
        // a peça 7 no ponto dado, com os gestos de antes, e a peça 1 atrás dela; depois o gesto que a tira da vista
        let lost = |setup: &[Intent], gesture: &Intent| {
            let (mut t, f) = at(44);
            for i in setup {
                go(&mut t, &f, i);
            }
            let follow = Intent::Order {
                piece: 1,
                order: Order::Follow {
                    target: 7,
                    speed: 100,
                },
            };
            go(&mut t, &f, &follow);
            let seqs = go(&mut t, &f, gesture);
            let [cause, order] = seqs[..] else {
                panic!("{gesture:?}: vieram os eventos {seqs:?}");
            };
            assert_eq!(
                t.link(order),
                Some(Link {
                    cause,
                    target: Some(7)
                }),
                "{gesture:?}"
            );
            assert_eq!(t.link(cause), None);
            assert!(
                t.line(order)
                    .0
                    .ends_with("perdeu a peça 7 de vista e vai até onde o alvo estava."),
                "{}",
                t.line(order).0
            );
        };
        lost(&[], &reposition_intent(7, p(550, 50)));
        lost(
            &[reposition_intent(7, p(900, 450))],
            &door_intent(None, 1, Some(true), false),
        );
        lost(
            &[reposition_intent(7, p(550, 50)), ally_intent(3, false)],
            &unally_intent(3),
        );
    }

    /// O completar: a frase, o esbarrou que veio com ele, e o Desfazer, que leva os dois num pedido só. O que ele não daria
    /// não é dele.
    #[test]
    fn completing_undoes_in_one_go() {
        let at = |x, y| Point::new(x, y).unwrap();
        for hidden in [false, true] {
            let mut t = Table::open(&map(), Mode::Pgr, &log_through(47)).unwrap();
            let ask = |t: &mut Table, i: &Intent| {
                let events = t.preview(i).unwrap();
                t.take(&events).unwrap();
                events
            };
            ask(&mut t, &reposition_intent(1, at(300, 100)));
            if hidden {
                let body = *t.board().pieces().get(3).unwrap();
                let body = Piece {
                    pos: at(300, 190),
                    ..body
                };
                ask(&mut t, &Intent::PlaceHidden { piece: 20, body });
            }
            let order = Order::GoTo {
                dest: at(300, 200),
                speed: 100,
                jump: false,
            };
            ask(&mut t, &Intent::Order { piece: 1, order });
            let (seq, before) = (t.seq(), t.board().clone());
            let done = ask(&mut t, &Intent::Complete { piece: 1 });
            assert_eq!(done.len(), 1 + usize::from(hidden), "{done:?}");
            let end = t.board().pieces().get(1).unwrap().pos;
            let line = "A peça 1 completou já o que fazia.";
            assert_eq!(event_line(&done[0].kind), line);
            assert!(!doors_changed(&done[0].kind));
            let last = t.seq();
            if hidden {
                let link = Link {
                    cause: seq + 1,
                    target: None,
                };
                assert_eq!(t.link(last), Some(link));
                assert!(t.rows(&done)[1].because);
                let undo = Intent::Undo {
                    seq: seq + 1,
                    until: Some(last),
                };
                assert_eq!(t.undo_next(), Some(undo));
                let text =
                    "Desfaz: a peça 1 completou já o que fazia, com o esbarrão que veio junto."
                        .to_owned();
                assert_eq!(t.undo_preview(), (text, true));
            } else {
                assert_eq!(end, at(300, 200));
                assert_eq!(t.undo_next(), Some(undo_intent(last)));
                // um esbarrou de outra intenção, logo depois
                let mut other = t.clone();
                let kind = EventKind::Bumped {
                    piece: 1,
                    into: Bump::Piece(2),
                    pos: end,
                };
                let v = kind.version();
                let seq = last + 1;
                other.take(&[Event { v, seq, kind }]).unwrap();
                assert_eq!(other.link(seq), None);
                assert!(other.undo_preview().0.ends_with("que veio depois."));
            }
            let (undo, after) = (t.undo_next().unwrap(), t.board().clone());
            ask(&mut t, &undo);
            assert_eq!(t.board().pieces(), before.pieces());
            assert_eq!(t.board().orders(), before.orders());
            assert_eq!(t.last_valid(), Some(seq));
            // o Refazer devolve os dois num gesto só, também numa linha só no registro
            let with = if hidden {
                ", com o esbarrão que veio junto."
            } else {
                "."
            };
            let line = |did: &str| format!("{did}: a peça 1 completou já o que fazia{with}");
            assert_eq!(t.redo_preview(), (line("Refaz"), true));
            let again = t.redo_next().unwrap();
            let back = ask(&mut t, &again);
            assert_eq!(back.len(), done.len());
            let rows = t.rows(&back);
            assert_eq!(rows.len(), 1, "{rows:?}");
            assert_eq!(rows[0].text, line("Refeito"));
            assert_eq!(t.board().pieces(), after.pieces());
            assert_eq!(t.board().orders(), after.orders());
            assert_eq!(t.last_valid(), Some(last));
        }
    }

    /// O esbarrou logo depois de um Tick em que a peça não tinha ordem não veio dele.
    #[test]
    fn a_bump_after_a_tick_of_others_does_not_belong_to_it() {
        let (mut t, f) = at(43);
        let bump = t.log().last().unwrap().clone();
        assert!(matches!(bump.kind, EventKind::Bumped { piece: 6, .. }));
        assert!(!t.board().orders().contains(6));
        go(&mut t, &f, &close_tick_intent());
        assert!(matches!(
            t.log().last().unwrap().kind,
            EventKind::TickClosed { .. }
        ));
        t.take(&[Event {
            seq: t.seq() + 1,
            ..bump
        }])
        .unwrap();
        assert_eq!(t.link(t.seq()), None);
        assert!(!t.line(t.seq()).1);
    }

    /// O esbarrou sozinho (a peça nem saiu do lugar) não tem causa; o da rota tem a `movida` da mesma peça.
    #[test]
    fn the_bump_alone_has_no_cause() {
        let (t, _) = at(43);
        let mut t2 = t.clone();
        let again = Event {
            seq: t.seq() + 1,
            ..t.log().last().unwrap().clone()
        };
        assert!(matches!(
            again.kind,
            EventKind::Bumped {
                into: Bump::Piece(4),
                ..
            }
        ));
        t2.take(std::slice::from_ref(&again)).unwrap();
        assert_eq!(t2.link(t.seq()).unwrap().cause, t.seq() - 1);
        assert_eq!(t2.link(t2.seq()), None);
        // logo depois de outra peça andar, também não: a `movida` tem de ser a da peça que esbarrou
        let (mut t3, f) = at(43);
        let from = t3.piece(4).unwrap().pos;
        let to = Point::new(from.x(), from.y() + 20).unwrap();
        go(
            &mut t3,
            &f,
            &floor_intent(&t, 4, &[from, to], false).unwrap(),
        );
        assert!(matches!(
            t3.log().last().unwrap().kind,
            EventKind::Moved { piece: 4, .. }
        ));
        t3.take(&[Event {
            seq: t3.seq() + 1,
            ..again
        }])
        .unwrap();
        assert_eq!(t3.link(t3.seq()), None);
    }

    /// O Desfazer com uma consequência no fim: diz o que sai e de onde veio; depois dela, a causa.
    #[test]
    fn the_undo_says_the_consequence_and_then_the_cause() {
        let (mut t, f) = at(47);
        assert_eq!(
            t.undo_preview(),
            ("Desfaz o Tick 2, com o esbarrão dele.".to_owned(), true)
        );
        go(&mut t, &f, &undo_intent(31));
        assert_eq!(t.undo_preview(), ("Desfaz o Tick 2.".to_owned(), true));
        go(&mut t, &f, &undo_intent(30));
        assert!(t.undo_preview().0.starts_with(
            "Desfaz: a peça 1 perdeu a peça 7 de vista e vai até onde o alvo estava. Veio disto, que se desfaz depois: a peça 7 se escondeu, com a marca."
        ));
        go(&mut t, &f, &undo_intent(29));
        go(&mut t, &f, &undo_intent(28));
        assert_eq!(t.last_valid(), Some(27));
        assert_eq!(t.hash_text(), f.hash_text());
    }

    /// O Tick cheio: o `tick`, o `esbarrou` e, no fim, o `esbarroes_omitidos`, que também é do Tick. O desfazer vai em
    /// cadeia, pelo motor de verdade: a conta, o esbarrou e o Tick.
    #[test]
    fn the_omitted_bumps_belong_to_the_tick_and_are_undone_first() {
        let omitted = |seq| {
            let kind = EventKind::BumpsOmitted { count: 36 };
            Event {
                v: kind.version(),
                seq,
                kind,
            }
        };
        let log = log_through(47);
        let log = format!(
            r#"{},{{"v":2,"seq":32,"tipo":"esbarroes_omitidos","quantos":36}}]"#,
            log.trim_end().strip_suffix(']').unwrap()
        );
        let mut t = Table::open(&map(), Mode::Pgr, &log).unwrap();
        let f = FakeServer::new(&map(), Mode::Pgr, &log).unwrap();
        let tick = Link {
            cause: 30,
            target: None,
        };
        assert_eq!((t.link(31), t.link(32)), (Some(tick), Some(tick)));
        assert_eq!(
            t.line(32),
            (
                "Por causa disso: esbarrões deste Tick fora da lista: 36.".to_owned(),
                true
            )
        );
        assert_eq!(
            t.not_last_line(30),
            "Recusado: desfaça antes “Esbarrões deste Tick fora da lista: 36”, depois “A peça 1 esbarrou na peça 7 e parou”."
        );
        assert_eq!(
            t.undo_preview().0,
            "Desfaz o Tick 2, com os 37 esbarrões dele."
        );
        for (seq, left) in [(32, 31), (31, 30), (30, 29)] {
            go(&mut t, &f, &undo_intent(seq));
            assert_eq!(t.last_valid(), Some(left));
            assert_eq!(t.hash_text(), f.hash_text());
        }
        // sem o Tick logo antes da lista, ela não é dele: outra ordem no meio, ou nenhum Tick
        let (mut t, f) = at(47);
        let by_hand = Intent::Order {
            piece: 1,
            order: Order::GoTo {
                dest: Point::new(300, 310).unwrap(),
                speed: 100,
                jump: false,
            },
        };
        go(&mut t, &f, &by_hand);
        t.take(&[omitted(t.seq() + 1)]).unwrap();
        assert_eq!(t.link(t.seq()), None);
        let (mut t, _) = at(43);
        t.take(&[omitted(t.seq() + 1)]).unwrap();
        assert_eq!(t.link(t.seq()), None);
    }

    /// O botão desfaz de uma vez o evento e os esbarrões dele, o registro conta numa linha só, e a mesa volta ao de antes.
    #[test]
    fn the_button_undoes_the_event_with_the_bumps_after_it() {
        let (mut t, f) = at(47);
        let before = Table::open(&map(), Mode::Pgr, &log_through(46)).unwrap();
        let next = t.undo_next().unwrap();
        let text = intent_text(&next).unwrap();
        assert_eq!(text, r#"{"v":1,"tipo":"desfazer","evento":30,"ate":31}"#);
        assert_eq!(undo_target(&text), Some(31));
        let n = t.log().len();
        go(&mut t, &f, &next);
        assert_eq!(t.hash_text(), f.hash_text());
        assert_eq!(t.last_valid(), before.last_valid());
        // a mesa é a de antes do Tick, e não só a mesma do servidor
        assert_ne!(
            Table::open(&map(), Mode::Pgr, &log_through(47))
                .unwrap()
                .piece(1),
            before.piece(1)
        );
        for id in before.ids() {
            assert_eq!(t.piece(id), before.piece(id), "a peça {id}");
        }
        assert_eq!(t.ids(), before.ids());
        assert_eq!(t.board().clock(), before.board().clock());
        assert_eq!(t.board().orders(), before.board().orders());
        let rows = t.rows(&t.log()[n..]);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].text, "Desfeito o Tick 2, com o esbarrão dele.");
        assert_eq!(
            (rows[0].seqs.clone(), rows[0].because),
            (vec![32, 33], false)
        );
        // sem esbarrão no fim, um evento só, como sempre
        let one = t.undo_next().unwrap();
        assert_eq!(one, undo_intent(29));
        go(&mut t, &f, &one);
        assert_eq!(
            t.rows(&t.log()[n..])[1].text,
            "Desfeito: a peça 1 perdeu a peça 7 de vista e vai até onde o alvo estava."
        );
    }

    /// O esbarrão solto, que não é do Tick, não é "dele"; e o bloco que o motor recusa vira o desfazer de um só.
    #[test]
    fn the_loose_bump_goes_along_and_the_refused_block_becomes_one_event() {
        let (mut t, _) = at(47);
        let pos = t.piece(1).unwrap().pos;
        let bump = |seq| {
            let kind = EventKind::Bumped {
                piece: 1,
                into: Bump::Piece(7),
                pos,
            };
            Event {
                v: kind.version(),
                seq,
                kind,
            }
        };
        t.take(&[bump(32)]).unwrap();
        assert_eq!(
            t.undo_preview().0,
            "Desfaz o Tick 2, com os 2 esbarrões que vieram depois."
        );
        let many: Vec<Event> = (33..=32 + 256).map(bump).collect();
        t.take(&many).unwrap();
        assert_eq!(t.undo_next(), Some(undo_intent(288)));
        let (said, ok) = t.undo_preview();
        assert!(ok && said.starts_with("Desfaz: "), "{said}");
        // sem nada que valha
        let t = Table::open(&map(), Mode::Pgr, "[]").unwrap();
        assert_eq!(t.undo_next(), None);
    }

    /// Um esbarrão solto, da peça que já estava encostada, logo depois dos eventos da mesa.
    fn loose(t: &mut Table) {
        let kind = EventKind::Bumped {
            piece: 1,
            into: Bump::Piece(2),
            pos: t.piece(1).unwrap().pos,
        };
        let seq = t.seq() + 1;
        let v = kind.version();
        t.take(&[Event { v, seq, kind }]).unwrap();
    }

    /// Manda o que o botão manda, pelo motor: quantos eventos saíram e a única linha do registro.
    fn press_undo(t: &mut Table) -> (usize, String) {
        let undone = t.preview(&t.undo_next().unwrap()).unwrap();
        t.take(&undone).unwrap();
        let rows = t.rows(&undone);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].seqs.len(), undone.len());
        (undone.len(), rows[0].text.clone())
    }

    /// O mesmo com o Refazer.
    fn press_redo(t: &mut Table) -> (usize, String) {
        let back = t.preview(&t.redo_next().unwrap()).unwrap();
        t.take(&back).unwrap();
        let rows = t.rows(&back);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].seqs.len(), back.len());
        assert_eq!(t.replayed_hash(), Some(t.hash_text()));
        (back.len(), rows[0].text.clone())
    }

    /// O Refazer devolve o Tick com o esbarrão dele, também se saíram um por um, e o registro conta uma linha só. O que
    /// acontece de novo na mesa esvazia o botão.
    #[test]
    fn the_button_brings_the_tick_back_with_its_bumps() {
        let (mut t, f) = at(47);
        let nothing = ("Nada a refazer.".to_owned(), false);
        assert_eq!((t.redo_next(), t.redo_preview()), (None, nothing.clone()));
        let (board, last) = (t.board().clone(), t.last_valid());
        for one_by_one in [false, true] {
            if one_by_one {
                go(&mut t, &f, &undo_intent(31));
                assert_eq!(
                    t.redo_preview(),
                    (
                        "Refaz: a peça 1 esbarrou na peça 7 e parou.".to_owned(),
                        true
                    )
                );
                go(&mut t, &f, &undo_intent(30));
            } else {
                let block = t.undo_next().unwrap();
                go(&mut t, &f, &block);
            }
            let next = t.redo_next().unwrap();
            assert_eq!(
                intent_text(&next).unwrap(),
                r#"{"v":1,"tipo":"restaurar","evento":30}"#
            );
            let said = "Refaz o Tick 2, com o esbarrão dele.".to_owned();
            assert_eq!(t.redo_preview(), (said, true));
            let n = t.log().len();
            assert_eq!(go(&mut t, &f, &next).len(), 2);
            let rows = t.rows(&t.log()[n..]);
            assert_eq!(rows.len(), 1, "{rows:?}");
            assert_eq!(rows[0].text, "Refeito o Tick 2, com o esbarrão dele.");
            assert_eq!(t.hash_text(), f.hash_text());
            assert_eq!(t.last_valid(), last);
            assert_eq!(t.board().pieces(), board.pieces());
            assert_eq!(t.board().clock(), board.clock());
            assert_eq!(t.board().orders(), board.orders());
            assert_eq!(t.redo_preview(), nothing);
        }
        // dois gestos desfeitos voltam um de cada vez, do mais velho ao mais novo
        let block = t.undo_next().unwrap();
        go(&mut t, &f, &block);
        go(&mut t, &f, &undo_intent(29));
        let next = t.redo_next().unwrap();
        assert_eq!(next, Intent::Restore { seq: 29 });
        assert!(
            t.redo_preview().0.starts_with(
                "Refaz: a peça 1 perdeu a peça 7 de vista e vai até onde o alvo estava."
            )
        );
        go(&mut t, &f, &next);
        assert_eq!(
            t.rows(&t.log()[t.log().len() - 1..])[0].text,
            "Refeito: a peça 1 perdeu a peça 7 de vista e vai até onde o alvo estava."
        );
        assert_eq!(t.redo_next(), Some(Intent::Restore { seq: 30 }));
        // os dois gestos na mesma leva de eventos: uma linha de cada
        let n = t.log().len() - 1;
        go(&mut t, &f, &Intent::Restore { seq: 30 });
        let rows: Vec<String> = t.rows(&t.log()[n..]).into_iter().map(|r| r.text).collect();
        assert_eq!(
            rows,
            [
                "Refeito: a peça 1 perdeu a peça 7 de vista e vai até onde o alvo estava.",
                "Refeito o Tick 2, com o esbarrão dele."
            ]
        );
        // um gesto novo, e não há o que refazer
        let block = t.undo_next().unwrap();
        go(&mut t, &f, &block);
        go(&mut t, &f, &show_intent(7));
        assert_eq!((t.redo_next(), t.redo_preview()), (None, nothing));
    }

    /// A parada que veio com a ação da porta sai com ela, também com um esbarrão solto depois: a ordem de antes volta.
    #[test]
    fn the_loose_bump_does_not_split_the_stop_from_the_door() {
        let (mut t, _) = at(14);
        let order = Order::GoAlong {
            path: vec![Point::new(300, 450).unwrap()],
            speed: 100,
            jump: false,
        };
        let walk = t.preview(&Intent::Order { piece: 1, order }).unwrap();
        t.take(&walk).unwrap();
        let (orders, clock) = (t.board().orders().clone(), t.board().clock().clone());
        let door = t
            .preview(&door_intent(Some(1), 1, Some(true), false))
            .unwrap();
        assert_eq!(door.len(), 2);
        t.take(&door).unwrap();
        assert_ne!(t.board().orders(), &orders);
        loose(&mut t);
        let last = t.seq();
        let whole = Intent::Undo {
            seq: last - 2,
            until: Some(last),
        };
        assert_eq!(t.undo_next(), Some(whole));
        let (said, ok) = t.undo_preview();
        let line = |did: &str| {
            format!(
                "{did}: a peça 1 começou a fechar a porta, com a ordem de parar que veio junto, com o esbarrão que veio depois."
            )
        };
        assert_eq!((said, ok), (line("Desfaz"), true));
        assert_eq!(press_undo(&mut t), (3, line("Desfeito")));
        assert_eq!(t.board().orders(), &orders);
        assert_eq!(t.board().clock(), &clock);
        // e volta inteira
        let (said, ok) = t.redo_preview();
        assert_eq!((said, ok), (line("Refaz"), true));
        assert_eq!(press_redo(&mut t), (3, line("Refeito")));
        assert_ne!(t.board().orders(), &orders);
        // sem o esbarrão, o par também é um gesto só
        t.take(&t.preview(&undo_intent(last)).unwrap()).unwrap();
        let pair = t.preview(&t.undo_next().unwrap()).unwrap();
        assert_eq!(pair.len(), 2);
        t.take(&pair).unwrap();
        // o esbarrão desfeito à parte volta junto: é o motor que junta
        assert_eq!(press_redo(&mut t).0, 3);
    }

    /// A peça posta escondida sai do mapa com o esbarrão solto que veio depois, e a prévia o diz.
    #[test]
    fn the_loose_bump_does_not_hide_that_the_piece_leaves() {
        let (mut t, _) = at(76);
        let ids = t.ids();
        let new = NewPiece {
            at: Point::new(250, 200).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: true,
        };
        let put = t.preview(&place_intent(9, &new).unwrap()).unwrap();
        t.take(&put).unwrap();
        loose(&mut t);
        let last = t.seq();
        let whole = Intent::Undo {
            seq: last - 2,
            until: Some(last),
        };
        assert_eq!(t.undo_next(), Some(whole));
        let line = |did: &str, leaves: &str| {
            format!("{did}: a peça 9 {leaves} do mapa, com o esbarrão que veio depois.")
        };
        assert_eq!(t.undo_preview(), (line("Desfaz", "sai"), true));
        assert_eq!(press_undo(&mut t), (3, line("Desfeito", "saiu")));
        assert_eq!(t.ids(), ids);
        let line = |did: &str, comes: &str| line(did, comes).replace("do mapa", "ao mapa");
        assert_eq!(t.redo_preview(), (line("Refaz", "volta"), true));
        assert_eq!(press_redo(&mut t), (3, line("Refeito", "voltou")));
        assert!(t.hidden(9));
    }

    /// A recusa do motor vira o que desfazer antes, do mais novo ao mais velho.
    #[test]
    fn the_refusal_of_an_older_event_says_what_to_undo_before() {
        let (t, f) = at(47);
        let raw = f.answer(&intent_text(&undo_intent(30)).unwrap(), &uid(1));
        assert_eq!(
            read_reply(&raw),
            Ok(Reply::Refused {
                code: NOT_LAST.to_owned(),
                phrase: Refusal::NotLast.to_string()
            })
        );
        assert_eq!(
            t.not_last_line(30),
            "Recusado: desfaça antes “A peça 1 esbarrou na peça 7 e parou”."
        );
        assert_eq!(
            t.not_last_line(28),
            "Recusado: desfaça antes “A peça 1 esbarrou na peça 7 e parou”, depois “Tick 2 fechado: a peça 1 e a peça 3 andaram”, depois “A peça 1 perdeu a peça 7 de vista e vai até onde o alvo estava”."
        );
        assert!(
            t.not_last_line(26).ends_with(", e mais 2."),
            "{}",
            t.not_last_line(26)
        );
        // a tela não sabe de evento mais novo: foi a mesa que andou
        assert!(
            t.not_last_line(31)
                .starts_with("Recusado: outra tela já mudou a mesa")
        );
        assert_eq!(
            undo_target(r#"{"v":1,"tipo":"desfazer","evento":30}"#),
            Some(30)
        );
        assert_eq!(undo_target(r#"{"v":1,"tipo":"fechar_tick"}"#), None);
    }

    /// A prévia do gesto que tira o alvo da vista diz a consequência.
    #[test]
    fn the_preview_of_the_gesture_tells_the_lost_target() {
        let (t, _) = at(45);
        assert_eq!(
            preview_text(&t.preview(&hide_intent(7, true))),
            (
                "A peça 7 se escondeu, com a marca. A peça 1 perde o alvo de vista e vai até a marca."
                    .to_owned(),
                true
            )
        );
    }

    fn walk(t: &mut Table, f: &FakeServer, piece: u32, (x, y): (i32, i32)) {
        let order = Order::GoTo {
            dest: Point::new(x, y).unwrap(),
            speed: 250,
            jump: false,
        };
        go(t, f, &Intent::Order { piece, order });
    }

    /// Quatro corredores depois do passo `n`: as peças 1 e 2, de jogador, e a 8 e a 9, do Mestre e à vista, cada uma
    /// com ordem de ir em frente, e no meio do caminho de cada uma, parada, uma inimiga que o grupo não vê. A que anda para a 2 ou 3 cm dela, e por
    /// isso o motor repete o esbarrão no Tick seguinte.
    fn lanes(n: usize) -> (Table, FakeServer) {
        let (mut t, f) = at(n);
        let p = |x, y| Point::new(x, y).unwrap();
        for (piece, y) in [(1, 450), (2, 600)] {
            go(&mut t, &f, &reposition_intent(piece, p(560, y)));
        }
        for (piece, side, x, y) in [
            (8, 1, 560, 750),
            (9, 1, 560, 900),
            (10, 1, 698, 450),
            (12, 1, 698, 600),
            (13, 0, 698, 750),
            (14, 0, 698, 900),
        ] {
            let new = NewPiece {
                at: p(x, y),
                side,
                owner: Owner::Master,
                hidden: piece > 9,
            };
            go(&mut t, &f, &place_intent(piece, &new).unwrap());
        }
        let rolls = vec![(8, 30, 6), (9, 30, 6)];
        go(&mut t, &f, &Intent::Initiative { rolls });
        for _ in 0..3 {
            go(&mut t, &f, &close_tick_intent());
        }
        for (piece, y) in [(1, 450), (2, 600), (8, 750), (9, 900)] {
            walk(&mut t, &f, piece, (800, y));
        }
        (t, f)
    }

    /// Fecha o Tick: os eventos novos e as linhas deles.
    fn closed(t: &mut Table, f: &FakeServer) -> (Vec<Event>, Vec<Row>) {
        let n = t.log().len();
        go(t, f, &close_tick_intent());
        let fresh = t.log()[n..].to_vec();
        let rows = t.rows(&fresh);
        (fresh, rows)
    }

    /// Um Tick com os esbarrões dados, como se o motor os desse: a conta das linhas não depende das regras dele.
    fn given(bumps: &[(u32, u32)]) -> (Table, Vec<Event>) {
        let (mut t, f) = at(46);
        let n = t.log().len();
        let players = vec![1, 2, 6];
        go(&mut t, &f, &close_tick_intent());
        let end = t.log()[n].seq;
        // cada uma para onde o Tick a deixa
        let kinds: Vec<EventKind> = bumps
            .iter()
            .map(|&(piece, into)| EventKind::Bumped {
                piece,
                into: Bump::Piece(into),
                pos: t.piece(piece).unwrap().pos,
            })
            .collect();
        for e in (end + 1..=t.seq()).rev() {
            go(&mut t, &f, &undo_intent(e));
        }
        go(&mut t, &f, &undo_intent(end));
        let tick = t.seq() + 1;
        let close = Event {
            seq: tick,
            ..t.log()[n].clone()
        };
        *t.tick_bumps.borrow_mut() = Some(TickBumps {
            tick,
            kinds: kinds.clone(),
            players,
        });
        let mut fresh = vec![close];
        fresh.extend((tick + 1..).zip(kinds).map(|(seq, kind)| Event {
            v: kind.version(),
            seq,
            kind,
        }));
        t.take(&fresh).unwrap();
        (t, fresh)
    }

    fn texts(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|r| r.text.as_str()).collect()
    }

    /// Uma linha por peça de jogador, e uma só para as do Mestre, com o que abre. O histórico fica com todos.
    #[test]
    fn the_bumps_of_a_tick_share_lines() {
        let (t, fresh) = given(&[(1, 4), (2, 3), (2, 7), (3, 7), (4, 7)]);
        let rows = t.rows(&fresh);
        assert_eq!(
            texts(&rows)[1..],
            [
                "Por causa disso: a peça 1 esbarrou na peça 4 e parou.",
                "Por causa disso: a peça 2 esbarrou na peça 3 e na peça 7 e parou.",
                "Por causa disso: peças do Mestre esbarraram 2 vezes no que o grupo não via.",
            ]
        );
        let seqs: Vec<u64> = rows.iter().flat_map(|r| r.seqs.clone()).collect();
        assert_eq!(seqs, fresh.iter().map(|e| e.seq).collect::<Vec<_>>());
        assert_eq!(
            rows[3].more,
            [
                "A peça 3 esbarrou na peça 7 e parou.",
                "A peça 4 esbarrou na peça 7 e parou.",
            ]
        );
        assert!(rows[..3].iter().all(|r| r.more.is_empty()));
        assert_eq!(
            rows.iter().map(|r| r.because).collect::<Vec<_>>(),
            [false, true, true, true]
        );
    }

    /// O motor de verdade: os quatro corredores, e o Desfazer de um em um, cada um dizendo de onde veio.
    #[test]
    fn the_engine_gives_the_bumps_of_the_tick() {
        let (mut t, f) = lanes(46);
        let (fresh, rows) = closed(&mut t, &f);
        let first = fresh[0].seq;
        assert_eq!(
            rows.iter().map(|r| r.seqs.clone()).collect::<Vec<_>>(),
            [
                vec![first],
                vec![first + 1],
                vec![first + 2],
                vec![first + 3, first + 4]
            ]
        );
        for (row, said) in rows[1..].iter().zip([
            "a peça 1 esbarrou na peça 10 e",
            "a peça 2 esbarrou na peça 12 e",
            "peças do Mestre esbarraram 2 vezes",
        ]) {
            assert!(row.text.contains(said), "{}", row.text);
        }
        for seq in (first + 1..first + 5).rev() {
            assert_eq!(t.link(seq).unwrap().cause, first);
            let said = match seq - first {
                1 => "o esbarrão dele.".to_owned(),
                n => format!("os {n} esbarrões dele."),
            };
            assert_eq!(t.undo_preview().0, format!("Desfaz o Tick 5, com {said}"));
            go(&mut t, &f, &undo_intent(seq));
        }
        assert!(t.undo_preview().0.starts_with("Desfaz o Tick 5."));
    }

    /// O dono é o do tabuleiro de antes: a peça de jogador que saiu no mesmo lote continua com a linha dela, e o que
    /// vem depois dos esbarrões tem a sua.
    #[test]
    fn the_owner_is_the_one_before_the_tick() {
        let (mut t, f) = lanes(46);
        let n = t.log().len();
        let mut other = t.clone();
        go(&mut other, &f, &close_tick_intent());
        go(&mut other, &f, &remove_intent(2));
        let fresh = other.log()[n..].to_vec();
        t.take_fresh(fresh.clone()).unwrap();
        let rows = t.rows(&fresh);
        assert_eq!(rows.len(), 5);
        assert!(rows[2].text.contains("a peça 2 esbarrou na peça 12 e"));
        assert_eq!(rows[3].seqs.len(), 2);
        assert_eq!(rows[4].text, "A peça 2 saiu do mapa.");
    }

    /// Dois Ticks com esbarrões: cada um com os seus, em qualquer ordem de pergunta.
    #[test]
    fn the_bumps_of_two_ticks_do_not_mix() {
        let (mut t, f) = lanes(47);
        assert_eq!(t.link(31).unwrap().cause, 30);
        let (fresh, _) = closed(&mut t, &f);
        assert_eq!(fresh.len(), 5);
        for e in &fresh[1..] {
            assert_eq!(t.link(e.seq).unwrap().cause, fresh[0].seq);
        }
        assert_eq!(t.link(31).unwrap().cause, 30);
    }

    /// O esbarrou da peça sem ordem é do Tick, se o motor o dá; o mesmo, repetido depois, é de outra intenção.
    #[test]
    fn the_bump_of_a_piece_without_order_belongs_to_the_tick() {
        let (mut t, fresh) = given(&[(2, 3), (6, 4)]);
        assert!(!t.board().orders().contains(6));
        assert_eq!(t.link(fresh[2].seq).unwrap().cause, fresh[0].seq);
        let again = Event {
            seq: t.seq() + 1,
            ..fresh[2].clone()
        };
        t.take(std::slice::from_ref(&again)).unwrap();
        assert_eq!(t.link(again.seq), None);
        assert_eq!(t.rows(&[fresh[2].clone(), again]).len(), 2);
    }

    /// O mesmo com o fechamento do motor e nada guardado: a escondida chega junto com a aliada 8, perde o lugar
    /// e para encostada na peça de jogador, que não andou. A conta refeita do histórico põe o esbarrou debaixo do Tick.
    #[test]
    fn the_engine_bumps_a_piece_without_order_and_the_log_tells_why() {
        let (mut t, f) = at(46);
        let p = |x, y| Point::new(x, y).unwrap();
        go(&mut t, &f, &reposition_intent(6, p(600, 850)));
        for (piece, at) in [(8, p(549, 600)), (10, p(749, 762))] {
            let new = NewPiece {
                at,
                side: 1,
                owner: Owner::Master,
                hidden: piece == 10,
            };
            go(&mut t, &f, &place_intent(piece, &new).unwrap());
        }
        let rolls = vec![(8, 30, 6), (10, 30, 6)];
        go(&mut t, &f, &Intent::Initiative { rolls });
        for _ in 0..3 {
            go(&mut t, &f, &close_tick_intent());
        }
        for piece in [8, 10] {
            walk(&mut t, &f, piece, (549, 800));
        }
        assert!(!t.board().orders().contains(6));
        let n = t.log().len();
        go(&mut t, &f, &close_tick_intent());
        let fresh = t.log()[n..].to_vec();
        let bump = fresh
            .iter()
            .find(|e| matches!(e.kind, EventKind::Bumped { piece: 6, .. }))
            .unwrap();
        *t.tick_bumps.borrow_mut() = None;
        assert_eq!(t.link(bump.seq).unwrap().cause, fresh[0].seq);
        let kept = t.tick_bumps.borrow().as_ref().unwrap().kinds.clone();
        assert!(kept.contains(&bump.kind));
        *t.tick_bumps.borrow_mut() = None;
        let rows = t.rows(&fresh);
        let row = rows.iter().find(|r| r.seqs == [bump.seq]).unwrap();
        assert!(row.because && row.text.contains("a peça 6 esbarrou na peça 10 e"));
    }

    /// Muitos numa peça de jogador só: a linha conta e abre. As portas vêm depois das peças.
    #[test]
    fn many_bumps_of_one_piece_are_counted() {
        let (t, _) = at(47);
        let pos = Point::new(1, 2).unwrap();
        let list = |pieces: u32, walls: usize| -> Vec<(u64, u32, Bump, Point)> {
            let p = (1..=pieces).map(Bump::Piece);
            let w = (1..=walls).map(Bump::Wall);
            p.chain(w).map(|b| (31, 1, b, pos)).collect()
        };
        for (pieces, walls, said, more) in [
            (3, 0, "na peça 1, na peça 2 e na peça 3", 0),
            (1, 1, "na peça 1 e na porta", 0),
            (0, 2, "em 2 portas", 0),
            (
                4,
                2,
                "na peça 1, na peça 2, na peça 3, na peça 4 e em 2 portas",
                0,
            ),
            (6, 1, "em 6 peças e na porta", 7),
            (5, 2, "em 5 peças e em 2 portas", 7),
        ] {
            let row = t.piece_row(&list(pieces, walls)).unwrap();
            assert_eq!(
                row.text,
                format!("Por causa disso: a peça 1 esbarrou {said} e parou.")
            );
            assert_eq!((row.more.len(), row.because), (more, true));
        }
    }

    /// A peça que insiste contra o mesmo obstáculo: a linha é a do último Tick, conta há quantos seguidos e substitui a
    /// de antes. Quem não saiu do lugar perde a ordem, e a recebe de novo.
    #[test]
    fn the_same_bumps_of_ticks_in_a_row_share_one_line() {
        let (mut t, f) = lanes(46);
        let (fresh, mut old) = closed(&mut t, &f);
        assert!(old.iter().all(|r| r.joins.is_empty()));
        assert_eq!(
            going_lines(&fresh[0].kind),
            ["Seguem com a ordem: a peça 1, a peça 2, a peça 8 e a peça 9."]
        );
        let push = |t: &mut Table, f: &FakeServer| {
            for (piece, y) in [(1, 450), (2, 600), (8, 750), (9, 900)] {
                walk(t, f, piece, (800, y));
            }
        };
        for times in 2..5 {
            push(&mut t, &f);
            let (fresh, rows) = closed(&mut t, &f);
            assert_eq!((fresh.len(), rows.len()), (5, 4));
            assert!(going_lines(&fresh[0].kind).is_empty());
            assert!(
                rows[0].text.ends_with(" fechado: nenhuma peça andou."),
                "{}",
                rows[0].text
            );
            assert_eq!(rows[0].joins, Vec::<u64>::new());
            for (row, was) in rows[1..].iter().zip(&old[1..]) {
                assert_eq!(row.joins, was.seqs);
                assert!(
                    row.text
                        .ends_with(&format!(", pelo {times}º Tick seguido.")),
                    "{}",
                    row.text
                );
            }
            assert_eq!(rows[3].more.len(), 2);
            old = rows;
        }
        // o Tick desfeito não conta: fechado de novo, é o mesmo número de Ticks seguidos
        let tick = old[0].seqs[0];
        for seq in (tick..tick + 5).rev() {
            go(&mut t, &f, &undo_intent(seq));
        }
        let (_, rows) = closed(&mut t, &f);
        assert_eq!(rows[1].text, old[1].text);
        assert_eq!(t.same_before(rows[1].seqs[0]), Some(tick - 8));
        // um Tick sem o esbarrão no meio: a conta recomeça
        push(&mut t, &f);
        go(
            &mut t,
            &f,
            &reposition_intent(1, Point::new(300, 450).unwrap()),
        );
        let (_, rows) = closed(&mut t, &f);
        assert!(!rows.iter().any(|r| r.text.contains("a peça 1 esbarrou")));
        assert!(rows[1].text.ends_with(", pelo 5º Tick seguido."));
        go(
            &mut t,
            &f,
            &reposition_intent(1, Point::new(560, 450).unwrap()),
        );
        push(&mut t, &f);
        let (_, rows) = closed(&mut t, &f);
        assert!(rows[1].text.contains("a peça 1 esbarrou na peça 10 e"));
        assert!(rows[1].joins.is_empty() && !rows[1].text.contains("seguido"));
        assert_eq!(t.same_before(rows[1].seqs[0]), None);
    }

    /// Muda uma coisa só (o obstáculo, o ponto ou uma peça a mais) e a linha é nova. A conta dos que não couberam vem
    /// depois das linhas e também se junta.
    #[test]
    fn a_bump_that_changed_is_another_line() {
        let (t, _) = at(46);
        let p = |x| Point::new(x, 100).unwrap();
        let bump = |piece, into, x| EventKind::Bumped {
            piece,
            into: Bump::Piece(into),
            pos: p(x),
        };
        let omitted = |count| EventKind::BumpsOmitted { count };
        let tick = t
            .log()
            .iter()
            .rfind(|e| matches!(e.kind, EventKind::TickClosed { .. }));
        let tick = tick.unwrap().kind.clone();
        let players: Vec<u32> = vec![1, 2];
        // o Tick de antes, e a linha do de agora
        let told = |old: &[EventKind], now: &[EventKind]| {
            let mut t = t.clone();
            let put = |t: &mut Table, k: &EventKind| {
                let seq = t.log.last().unwrap().seq + 1;
                let e = Event {
                    v: k.version(),
                    seq,
                    kind: k.clone(),
                };
                t.log.push(e);
                seq
            };
            put(&mut t, &tick);
            for k in old {
                put(&mut t, k);
            }
            let end = put(&mut t, &tick);
            let mut row = Row {
                seqs: now.iter().map(|k| put(&mut t, k)).collect(),
                text: "Foi.".to_owned(),
                because: true,
                more: Vec::new(),
                joins: Vec::new(),
            };
            t.join(&mut row, &t.valid_before(end), &players);
            assert_eq!(row.joins.is_empty(), row.text == "Foi.");
            (row.text, row.joins.len())
        };
        let twice = |n| ("Foi, pelo 2º Tick seguido.".to_owned(), n);
        let new = ("Foi.".to_owned(), 0);
        let old = [bump(1, 4, 10), bump(2, 4, 20), bump(3, 4, 30), omitted(7)];
        assert_eq!(told(&old, &[bump(1, 4, 10)]), twice(1));
        assert_eq!(told(&old, &[bump(3, 4, 30)]), twice(1));
        assert_eq!(told(&old, &[omitted(7)]), twice(1));
        for now in [
            vec![bump(1, 5, 10)],
            vec![bump(1, 4, 11)],
            vec![bump(2, 4, 10)],
            vec![bump(1, 4, 10), bump(1, 5, 10)],
            vec![bump(3, 4, 30), bump(5, 4, 30)],
            vec![omitted(8)],
        ] {
            assert_eq!(told(&old, &now), new, "{now:?}");
        }
        assert_eq!(told(&[], &[bump(1, 4, 10)]), new);
    }

    /// O Tick que passou do limite: a conta dos que ficaram de fora vem depois das linhas dele, e é dele.
    #[test]
    fn the_omitted_bumps_come_after_the_lines() {
        let (mut t, mut fresh) = given(&[(1, 4), (3, 7), (4, 7)]);
        let kind = EventKind::BumpsOmitted { count: 36 };
        let last = Event {
            v: kind.version(),
            seq: t.seq() + 1,
            kind,
        };
        t.take(std::slice::from_ref(&last)).unwrap();
        fresh.push(last);
        let rows = t.rows(&fresh);
        assert_eq!(
            texts(&rows)[1..],
            [
                "Por causa disso: a peça 1 esbarrou na peça 4 e parou.",
                "Por causa disso: peças do Mestre esbarraram 2 vezes no que o grupo não via.",
                "Por causa disso: esbarrões deste Tick fora da lista: 36.",
            ]
        );

        // a anotação que pode estar entre eles: a de peça da mesa que não teve aviso neste Tick
        let note = |seq, piece, text: &str| Notice {
            seq,
            piece,
            text: text.to_owned(),
        };
        let told_of = |saved: Option<&[Notice]>, told: &[Notice]| {
            let mut b = Notebook::default();
            assert!(b.notices(&[], Some(told.to_vec())).len() == told.len());
            if let Some(saved) = saved {
                b.read(saved.to_vec());
            }
            let notes: Vec<_> = rows.iter().map(|r| omitted_note(&t, &b, r)).collect();
            assert_eq!(notes[..3], [None; 3]);
            notes[3]
        };
        let maybe = Some(" Pode haver anotação entre eles.");
        let bump = fresh[1].seq;
        // o caderno que ainda não se leu não sabe; o lido e vazio, sim
        assert_eq!(told_of(None, &[]), maybe);
        let said = |saved: &[Notice], told: &[Notice]| told_of(Some(saved), told);
        assert_eq!(said(&[], &[]), None);
        assert_eq!(said(&[note(0, 4, "ataca")], &[]), maybe);
        assert_eq!(
            said(&[note(0, 4, "ataca")], &[note(bump, 4, "ataca")]),
            None
        );
        // o aviso de um Tick de antes não conta, nem o de outra peça
        let old = note(fresh[0].seq - 1, 4, "ataca");
        assert_eq!(said(&[note(0, 4, "ataca")], &[old]), maybe);
        let both = [note(0, 4, "ataca"), note(0, 7, "foge")];
        assert_eq!(said(&both, &[note(bump, 4, "ataca")]), maybe);
        assert_eq!(said(&[note(0, 4, " ")], &[]), None);
        assert_eq!(said(&[note(0, 999, "saiu")], &[]), None);
    }
}
