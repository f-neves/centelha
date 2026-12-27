//! O Desfazer em bloco: o último evento que mudou a mesa sai de uma vez com os esbarrões que vieram depois dele, que não
//! mudam nada nela. A ordem de parar que veio com a ação da porta e a peça posta escondida (`colocada` e `escondida`) são
//! pares: saem num gesto só, com ou sem esbarrão depois. O motor é quem aceita (`desfazer` com `ate`); se ele recusa o
//! bloco, o Desfazer é o de um evento só. O Refazer devolve o último gesto desfeito, e quem junta o que volta é o motor.

use centelha_grid::board::{Event, EventKind, Intent, history, starts_after};

use super::{Row, Table, capital};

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
                    let stops = self
                        .at(n)
                        .is_some_and(|(_, p)| starts_after(&p.kind, &e.kind));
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

    /// A prévia do bloco, em frase.
    pub(super) fn undo_block_line(&self) -> Option<String> {
        let (b, _) = self.undo_block()?;
        if let Some(piece) = b.put {
            let with = with_bumps(b, self);
            return Some(format!(
                "Desfaz {}{}: a peça {piece} sai do mapa.",
                self.block_name(b),
                with.trim_end_matches('.')
            ));
        }
        let what = if self.tick_number(b.cause).is_some() {
            self.block_name(b)
        } else {
            let (text, _) = self.line(b.cause);
            format!("{}: {}", self.block_name(b), text.trim_end_matches('.'))
        };
        Some(format!("Desfaz {what}{}", with_bumps(b, self)))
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
            let text =
                format!("Desfeito o evento {first} e o de antes: a peça {piece} saiu do mapa.");
            (text, 2)
        } else {
            let b = self.block(undone())?;
            let mut text = format!("Desfeito {}{}", self.block_name(b), with_bumps(b, self));
            if let Some(piece) = b.put {
                text.truncate(text.trim_end_matches('.').len());
                text.push_str(&format!(": a peça {piece} saiu do mapa."));
            }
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
        let text = if b.put.is_some() || (b.bumps > 0 && self.tick_number(b.cause).is_some()) {
            self.back_line("Refaz", "volta", b)
        } else {
            let what = self.told(b.cause, self.link(b.cause));
            let what = what.trim_end_matches('.');
            format!(
                "Refaz {}: {what}{}",
                self.block_name(b),
                with_bumps(b, self)
            )
        };
        (text, true)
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
            let starts = |(_, p): (usize, &Event)| starts_after(&e.kind, &p.kind);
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
        let name = self.block_name(b);
        let with = with_bumps(b, self);
        match b.put {
            Some(piece) => format!(
                "{did} {name}{}: a peça {piece} {comes} ao mapa.",
                with.trim_end_matches('.')
            ),
            None => format!("{did} {name}{with}"),
        }
    }

    /// O número do Tick que o evento `seq` fechou.
    fn tick_number(&self, seq: u64) -> Option<u32> {
        match self.at(seq)?.1.kind {
            EventKind::TickClosed { tick, .. } => Some(tick),
            _ => None,
        }
    }

    fn block_name(&self, b: Block) -> String {
        self.tick_number(b.cause).map_or_else(
            || {
                let pair = if b.first == b.cause {
                    ""
                } else {
                    " e o de antes"
                };
                format!("o evento {}{pair}", b.cause)
            },
            |t| format!("o Tick {t}"),
        )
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

/// ", com os 5 esbarrões dele." Só são "dele" os do próprio Tick, ou do próprio completar. Sem nenhum, só o ponto.
fn with_bumps(b: Block, t: &Table) -> String {
    let own = b.own && (t.tick_number(b.cause).is_some() || t.completes(b.cause));
    match (b.bumps, own) {
        (0, _) => ".".to_owned(),
        (1, true) => ", com o esbarrão dele.".to_owned(),
        (1, false) => ", com o esbarrão que veio depois.".to_owned(),
        (n, true) => format!(", com os {n} esbarrões dele."),
        (n, false) => format!(", com os {n} esbarrões que vieram depois."),
    }
}
