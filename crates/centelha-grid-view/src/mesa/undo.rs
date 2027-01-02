//! O Desfazer em bloco: o último evento que mudou a mesa sai de uma vez com os esbarrões que vieram depois dele, que não
//! mudam nada nela. A ordem de parar que veio com a ação da porta e a peça posta escondida (`colocada` e `escondida`) são
//! pares: saem num gesto só, com ou sem esbarrão depois. O motor é quem aceita (`desfazer` com `ate`); se ele recusa o
//! bloco, o Desfazer é o de um evento só. O Refazer devolve o último gesto desfeito, e quem junta o que volta é o motor.

use std::ops::RangeInclusive;

use centelha_grid::board::{Event, EventKind, Intent, history};

use super::{Row, Table, capital, goes_with};

/// O que sai, ou volta, de uma vez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Block {
    /// O primeiro que sai: o que mudou a mesa, ou o de antes, se os dois são um par.
    first: u64,
    /// O evento que mudou a mesa.
    cause: u64,
    /// A peça que sai do mapa: o par é o da posta escondida.
    put: Option<u32>,
    /// O último que ainda vale.
    last: u64,
    /// Quantos esbarrões vieram depois dele, com os que não couberam na lista do Tick.
    bumps: u64,
    /// Todos são consequência dele.
    own: bool,
}

/// Quantos esbarrões o evento conta (nada: ele não é esbarrão).
fn bumps_in(k: &EventKind) -> Option<u64> {
    match k {
        EventKind::Bumped { .. } => Some(1),
        EventKind::BumpsOmitted { count } => Some(u64::from(*count)),
        // a queda sai com o que a causou, e não é esbarrão
        EventKind::Fell { .. } => Some(0),
        _ => None,
    }
}

impl Table {
    /// O bloco dos eventos `seqs`, do mais novo ao mais velho, até o primeiro que não é esbarrão. Nada, se não há
    /// esbarrão no fim ou nada antes deles.
    fn block(&self, mut seqs: impl Iterator<Item = u64>) -> Option<Block> {
        let (mut last, mut bumps, mut own) = (None, 0, Vec::new());
        while let Some(seq) = seqs.next() {
            let (_, e) = self.at(seq)?;
            let Some(n) = bumps_in(&e.kind) else {
                let put = self.put_hidden(seq);
                let before = seqs.next().filter(|n| n.checked_add(1) == Some(seq));
                let pair = |n: u64| {
                    let stops = self.at(n).is_some_and(|(_, p)| goes_with(&p.kind, &e.kind));
                    stops || put.is_some()
                };
                return Some(Block {
                    first: before.filter(|&n| pair(n)).unwrap_or(seq),
                    cause: seq,
                    put: put.filter(|_| before.is_some()),
                    last: last?,
                    bumps,
                    own: own
                        .iter()
                        .all(|&b| self.link(b).is_some_and(|l| l.cause == seq)),
                });
            };
            last = last.or(Some(seq));
            bumps += n;
            own.push(seq);
        }
        None
    }

    /// O bloco que o Desfazer leva agora, se o motor o aceita.
    fn undo_block(&self) -> Option<(Block, Intent)> {
        let b = self.block(self.valid().into_iter().rev())?;
        let intent = Intent::Undo {
            seq: b.first,
            until: Some(b.last),
        };
        self.preview(&intent).is_ok().then_some((b, intent))
    }

    /// O que o botão Desfazer manda: o bloco, ou o último evento que vale, com a parada que veio junto ([`Table::undo_ask`]).
    /// Nada, se não há o que desfazer.
    pub fn undo_next(&self) -> Option<Intent> {
        let block = self.undo_block().map(|(_, i)| i);
        block.or_else(|| self.last_valid().map(|seq| self.undo_ask(seq)))
    }

    /// Os eventos que o botão Desfazer, agora, leva: é o que a linha de um deles no registro oferece.
    pub fn undo_span(&self) -> Option<RangeInclusive<u64>> {
        match self.undo_next()? {
            Intent::Undo { seq, until } => Some(seq..=until.unwrap_or(seq)),
            _ => None,
        }
    }

    /// O botão Desfazer, agora, leva o evento `seq`.
    pub fn undoes(&self, seq: u64) -> bool {
        self.undo_span().is_some_and(|s| s.contains(&seq))
    }

    /// Os eventos que ainda podem ser o último: os que valem, e os desfeitos que o Refazer devolve. O que não está aqui não
    /// volta mais.
    pub fn may_be_last(&self) -> Vec<u64> {
        let h = history(self.base.seq(), &self.log).unwrap_or_default();
        [h.valid, h.undone].concat()
    }

    /// A prévia do bloco, em frase.
    pub(super) fn undo_block_line(&self) -> Option<String> {
        let (b, _) = self.undo_block()?;
        if let Some(piece) = b.put {
            let with = with_bumps(b, self);
            return Some(format!("Desfaz: {} sai do mapa{with}", self.who(piece)));
        }
        Some(self.block_line("Desfaz", b))
    }

    /// A linha do registro do bloco que os `desfeito` do começo de `events` contam, e quantos são. A peça posta escondida
    /// também é um gesto só.
    pub(super) fn undone_row(&self, events: &[Event]) -> Option<(Row, usize)> {
        let undone = || {
            events.iter().map_while(|e| match e.kind {
                EventKind::Reverted { seq } => Some(seq),
                _ => None,
            })
        };
        let first = undone().next()?;
        let (text, many) = if let Some(piece) = self.put_hidden(first)
            && undone().nth(1) == first.checked_sub(1)
        {
            (format!("Desfeito: {} saiu do mapa.", self.who(piece)), 2)
        } else {
            let b = self.block(undone())?;
            let text = match b.put {
                Some(piece) => format!(
                    "Desfeito: {} saiu do mapa{}",
                    self.who(piece),
                    with_bumps(b, self)
                ),
                None => self.block_line("Desfeito", b),
            };
            (text, undone().take_while(|&s| s != b.first).count() + 1)
        };
        let row = Row {
            seqs: events.iter().take(many).map(|e| e.seq).collect(),
            text,
            because: false,
            more: Vec::new(),
            joins: Vec::new(),
        };
        Some((row, many))
    }

    /// O que o botão Refazer manda: o último evento desfeito. Volta com ele o que é do mesmo gesto. Nada, se nada foi
    /// desfeito ou se algo novo aconteceu depois.
    pub fn redo_next(&self) -> Option<Intent> {
        // o histórico da tela já passou pelo motor
        let undone = history(self.base.seq(), &self.log)
            .unwrap_or_default()
            .undone;
        undone.last().map(|&seq| Intent::Restore { seq })
    }

    /// O que o Refazer faria agora, em texto, e se passa: o gesto que volta, ou a recusa do motor.
    pub fn redo_preview(&self) -> (String, bool) {
        let Some(ask) = self.redo_next() else {
            return ("Nada a refazer.".to_owned(), false);
        };
        let back = match self.preview(&ask) {
            Err(why) => return (capital(&why.to_string()), false),
            Ok(events) => restored(&events),
        };
        let Some((b, _)) = self.back_block(&back) else {
            return ("Nada a refazer.".to_owned(), false);
        };
        (self.back_line("Refaz", "volta", b), true)
    }

    /// A linha do registro do gesto que os `restaurado` do começo de `events` contam, e quantos são. Nada, se é um só.
    pub(super) fn redone_row(&self, events: &[Event]) -> Option<(Row, usize)> {
        let (b, many) = self.back_block(&restored(events))?;
        let row = Row {
            seqs: events.iter().take(many).map(|e| e.seq).collect(),
            text: self.back_line("Refeito", "voltou", b),
            because: false,
            more: Vec::new(),
            joins: Vec::new(),
        };
        (many > 1).then_some((row, many))
    }

    /// O gesto que volta com o primeiro dos eventos `seqs`, do mais velho ao mais novo, e quantos deles são dele: o par, se
    /// é um, e os esbarrões que vêm depois.
    fn back_block(&self, seqs: &[u64]) -> Option<(Block, usize)> {
        let &first = seqs.first()?;
        let (_, e) = self.at(first)?;
        let second = seqs.get(1).copied();
        let second = second.filter(|&n| first.checked_add(1) == Some(n));
        let put = second.and_then(|n| self.put_hidden(n));
        let pair = second.filter(|&n| {
            let starts = |(_, p): (usize, &Event)| goes_with(&e.kind, &p.kind);
            put.is_some() || self.at(n).is_some_and(starts)
        });
        let cause = pair.unwrap_or(first);
        let mut many = 1 + usize::from(pair.is_some());
        let (mut last, mut bumps, mut own) = (cause, 0, true);
        for &seq in seqs.iter().skip(many) {
            let Some(n) = self.at(seq).and_then(|(_, e)| bumps_in(&e.kind)) else {
                break;
            };
            (last, many) = (seq, many + 1);
            bumps += n;
            own &= self.link(seq).is_some_and(|l| l.cause == cause);
        }
        let block = Block {
            first,
            cause,
            put,
            last,
            bumps,
            own,
        };
        Some((block, many))
    }

    fn back_line(&self, did: &str, comes: &str, b: Block) -> String {
        match b.put {
            Some(piece) => {
                let with = with_bumps(b, self);
                format!("{did}: {} {comes} ao mapa{with}", self.who(piece))
            }
            None => self.block_line(did, b),
        }
    }

    /// O número do Tick que o evento `seq` fechou.
    pub(super) fn tick_number(&self, seq: u64) -> Option<u32> {
        match self.at(seq)?.1.kind {
            EventKind::TickClosed { tick, .. } => Some(tick),
            _ => None,
        }
    }

    /// "Desfeito o Tick 2", ou "Desfeito: Lobo virou", sem o ponto.
    pub(super) fn turned(&self, did: &str, seq: u64) -> String {
        self.tick_number(seq).map_or_else(
            || {
                let what = self.told(seq, self.link(seq));
                format!("{did}: {}", what.trim_end_matches('.'))
            },
            |t| format!("{did} o Tick {t}"),
        )
    }

    fn block_line(&self, did: &str, b: Block) -> String {
        let pair = if b.first == b.cause {
            ""
        } else {
            ", com a ordem de parar que veio junto"
        };
        let what = self.turned(did, b.cause);
        format!("{what}{pair}{}", with_bumps(b, self))
    }
}

/// Os eventos que os `restaurado` do começo de `events` devolvem.
fn restored(events: &[Event]) -> Vec<u64> {
    let seq = |e: &Event| match e.kind {
        EventKind::Restored { seq } => Some(seq),
        _ => None,
    };
    events.iter().map_while(seq).collect()
}

/// ", com os 5 esbarrões dele." Só são "dele" os do próprio Tick, e só vêm "junto" os do completar. Sem nenhum, só o ponto.
fn with_bumps(b: Block, t: &Table) -> String {
    let (one, many) = match (b.own, t.tick_number(b.cause)) {
        (true, Some(_)) => ("dele", "dele"),
        (true, None) => ("que veio junto", "que vieram junto"),
        (false, _) => ("que veio depois", "que vieram depois"),
    };
    match b.bumps {
        0 => ".".to_owned(),
        1 => format!(", com o esbarrão {one}."),
        n => format!(", com os {n} esbarrões {many}."),
    }
}
