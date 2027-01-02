//! O que se repete de um Tick para o outro no registro do Mestre: a peça que insiste contra o mesmo obstáculo, sem sair
//! do lugar, dá o mesmo esbarrão a cada fechamento. A linha é uma só, a do último Tick, e conta há quantos Ticks seguidos
//! ele se repete; e a anotação que já foi dita não se diz de novo.
//!
//! O igual é o da mesma peça, no mesmo obstáculo e parada no mesmo ponto. Os Ticks seguidos são os que ainda valem: o
//! desfeito não conta.

use centelha_grid::board::{Event, EventKind};

use super::{Row, Table};

/// Quem a linha junta: uma peça de jogador, as do Mestre, ou a conta dos que não couberam.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    Player(u32),
    Master,
    Omitted,
}

fn group(k: &EventKind, players: &[u32]) -> Option<Group> {
    match k {
        EventKind::Bumped { piece, .. } if players.contains(piece) => Some(Group::Player(*piece)),
        EventKind::Bumped { .. } => Some(Group::Master),
        EventKind::BumpsOmitted { .. } => Some(Group::Omitted),
        _ => None,
    }
}

/// Os esbarrões do último Tick de `log`, e o que há antes dele.
fn last_tick<'a, 'b>(log: &'b [&'a Event]) -> Option<(&'b [&'a Event], &'b [&'a Event])> {
    let at = log
        .iter()
        .rposition(|e| matches!(e.kind, EventKind::TickClosed { .. }))?;
    let after = log.get(at + 1..)?;
    let many = after
        .iter()
        .take_while(|e| {
            matches!(
                e.kind,
                EventKind::Bumped { .. } | EventKind::BumpsOmitted { .. } | EventKind::Fell { .. }
            )
        })
        .count();
    Some((after.get(..many)?, log.get(..at)?))
}

impl Table {
    /// Os eventos que ainda valem antes do `seq`.
    pub(super) fn valid_before(&self, seq: u64) -> Vec<&Event> {
        // em ordem, como o histórico
        let valid = self.valid();
        let old = self.log.iter().take_while(|e| e.seq < seq);
        old.filter(|e| valid.binary_search(&e.seq).is_ok())
            .collect()
    }

    /// Junta a linha com a igual do Tick de antes, o último de `old`: a frase diz há quantos seguidos, e `joins` traz
    /// os eventos da linha que ela substitui.
    pub(super) fn join(&self, row: &mut Row, old: &[&Event], players: &[u32]) {
        let mine: Vec<&EventKind> = row
            .seqs
            .iter()
            .filter_map(|&s| self.at(s).map(|(_, e)| &e.kind))
            .collect();
        let Some(who) = mine.first().and_then(|k| group(k, players)) else {
            return;
        };
        let mut rest = old;
        let mut times = 1;
        while let Some((bumps, before)) = last_tick(rest) {
            let same = || {
                let bumps = bumps.iter();
                bumps.filter(|e| group(&e.kind, players) == Some(who))
            };
            if !same().map(|e| &e.kind).eq(mine.iter().copied()) {
                break;
            }
            if times == 1 {
                row.joins = same().map(|e| e.seq).collect();
            }
            times += 1;
            rest = before;
        }
        if times > 1 {
            row.text = format!(
                "{}, pelo {times}º Tick seguido.",
                row.text.trim_end_matches('.')
            );
        }
    }

    /// O esbarrão do Tick de antes igual ao `seq`, se o `seq` é de um Tick.
    pub fn same_before(&self, seq: u64) -> Option<u64> {
        let (_, e) = self.at(seq)?;
        let log = self.valid_before(self.tick_of(seq)?);
        let (bumps, _) = last_tick(&log)?;
        bumps.iter().find(|b| b.kind == e.kind).map(|b| b.seq)
    }
}
