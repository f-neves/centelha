//! O registro refeito dos eventos que a tela já leu ao abrir: quem recarrega a página não perde o que aconteceu.
//!
//! A frase de uma linha depende do estado de quando ela saiu (o que a peça fazia, de quem era o golpe). Por isso as
//! linhas saem de um combate refeito gesto a gesto, desde o começo. Os nomes são os de agora.
//!
//! Os avisos do Mestre (a anotação, o barulho, a porta que se fechou sobre alguém) não voltam: pediam uma decisão na hora.

use centelha_grid::board::{Event, EventKind, apply, replay};

use super::{Row, Table};

/// O evento `next` conta junto com o `first`, o primeiro dos que vieram com ele: a consequência, ou mais um do mesmo desfazer.
fn together(first: &EventKind, next: &EventKind) -> bool {
    match next {
        EventKind::Bumped { .. } | EventKind::BumpsOmitted { .. } | EventKind::Fell { .. } => true,
        EventKind::Reverted { .. } => matches!(first, EventKind::Reverted { .. }),
        EventKind::Restored { .. } => matches!(first, EventKind::Restored { .. }),
        _ => false,
    }
}

/// Tira o primeiro gesto de `log`, com o que veio por causa dele.
fn gesture<'a>(log: &mut &'a [Event]) -> Option<&'a [Event]> {
    let (first, rest) = log.split_first()?;
    let more = rest
        .iter()
        .take_while(|e| together(&first.kind, &e.kind))
        .count();
    let (now, after) = log.split_at_checked(more + 1)?;
    *log = after;
    Some(now)
}

/// A linha que não é de um evento só: nenhuma outra a substitui.
fn aside(text: String) -> Row {
    Row {
        seqs: Vec::new(),
        text,
        because: false,
        more: Vec::new(),
        joins: Vec::new(),
    }
}

impl Table {
    /// As linhas do registro dos eventos depois do `from` e até o `until`, da mais velha à mais nova, como saíram na hora, sem
    /// os avisos.
    pub fn past_rows(&self, from: u64, until: u64) -> Vec<Row> {
        let upto = |seq| {
            let end = self.log.partition_point(|e| e.seq <= seq);
            self.log.get(..end).unwrap_or_default()
        };
        let (old, all) = (upto(from), upto(until));
        // o histórico da tela já passou pelo motor
        let Ok(board) = replay(&self.base, &self.map, old) else {
            return Vec::new();
        };
        let mut then = self.clone();
        then.board = board;
        then.log = old.to_vec();
        then.tick_facts.get_mut().clear();
        *then.tick_bumps.get_mut() = None;
        let mut rest = all.get(old.len()..).unwrap_or_default();
        let mut rows: Vec<Row> = Vec::new();
        while let Some(now) = gesture(&mut rest) {
            if then.step(now).is_none() {
                break;
            }
            for row in then.rows(now) {
                if !row.joins.is_empty()
                    && let Some(i) = rows.iter().rposition(|r| r.seqs == row.joins)
                {
                    rows.remove(i);
                }
                rows.push(row);
            }
            for e in now {
                rows.extend(then.going_told(e).into_iter().map(aside));
                rows.extend(then.fall_lines(&e.kind).into_iter().map(aside));
                rows.extend(then.door_lines(&e.kind).into_iter().map(aside));
                rows.extend(then.held_lines(e.seq).into_iter().map(aside));
            }
            if matches!(now, [e, ..] if matches!(e.kind, EventKind::TickClosed { .. })) {
                rows.extend(then.strike_line().map(aside));
            }
        }
        rows
    }

    /// Onde começa o gesto em que cai o evento de `many` antes do `until`: dali em diante saem as últimas linhas.
    pub fn past_from(&self, until: u64, many: usize) -> u64 {
        let end = self.log.partition_point(|e| e.seq <= until);
        let mut rest = self.log.get(..end).unwrap_or_default();
        let mut from = 0;
        while rest.len() > many {
            let Some(last) = gesture(&mut rest).and_then(<[Event]>::last) else {
                break;
            };
            from = last.seq;
        }
        from
    }

    /// Anda um gesto, sem conferir de novo o que a tela já conferiu. Guarda o estado de antes dos dois últimos: a frase de uma
    /// consequência o pede, e refazê-lo do começo a cada linha pesaria.
    fn step(&mut self, now: &[Event]) -> Option<()> {
        if self.near.len() > 1 {
            self.near.remove(0);
        }
        self.near.push((self.log.len(), self.board.clone()));
        self.log.extend_from_slice(now);
        if matches!(now, [e, ..] if matches!(e.kind, EventKind::Reverted { .. } | EventKind::Restored { .. }))
        {
            self.board = replay(&self.base, &self.map, &self.log).ok()?;
            return Some(());
        }
        for e in now {
            apply(&mut self.board, &self.map, e).ok()?;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::clock::Mode;

    use super::super::reposition_intent;
    use super::super::say::tests::{fight, go};
    use super::super::tests::{log_through, map};
    use super::*;

    /// O registro de uma tela que ficou aberta, gesto a gesto, sem os avisos.
    fn live(log: &[Event]) -> Vec<Row> {
        let mut t = Table::open(&map(), Mode::Pgr, "[]").unwrap();
        let mut rows: Vec<Row> = Vec::new();
        let mut rest = log;
        while let Some(now) = gesture(&mut rest) {
            let fresh = t.take_fresh(now.to_vec()).unwrap();
            for row in t.rows(&fresh) {
                rows.retain(|r| row.joins.is_empty() || r.seqs != row.joins);
                rows.push(row);
            }
            for e in &fresh {
                let lines = [
                    t.going_told(e),
                    t.fall_lines(&e.kind),
                    t.door_lines(&e.kind),
                    t.held_lines(e.seq),
                ];
                rows.extend(lines.concat().into_iter().map(aside));
            }
            let closed = |e: &Event| matches!(e.kind, EventKind::TickClosed { .. });
            if fresh.iter().any(closed) {
                rows.extend(t.strike_line().map(aside));
            }
        }
        rows
    }

    /// Recarregar dá as linhas que a tela aberta mostrava, em toda a partida das fixtures, e deixa o combate como estava.
    #[test]
    fn reloading_gives_the_lines_the_open_screen_had() {
        for n in [1, 14, 30, 60, 77] {
            let t = Table::open(&map(), Mode::Pgr, &log_through(n)).unwrap();
            let hash = t.hash_text();
            let rows = t.past_rows(0, t.seq());
            assert_eq!(rows, live(t.log()), "{n}");
            // as últimas são as mesmas, sem passar pelas linhas de antes
            for many in [0, 5, 20, 500] {
                let end = t.past_rows(t.past_from(t.seq(), many), t.seq());
                assert!(rows.ends_with(&end), "{n}, {many}");
                assert!(end.len() >= many.min(rows.len()) / 2, "{n}, {many}");
            }
            assert!(rows.iter().all(|r| !r.text.contains("Aviso:")), "{n}");
            assert_eq!(t.hash_text(), hash);
        }
    }

    /// O que chegou depois de abrir já tem a linha dele: o refeito para no evento pedido.
    #[test]
    fn it_stops_where_the_screen_opened() {
        let mut t = fight();
        let opened = t.seq();
        let before = t.past_rows(0, opened);
        go(&mut t, &reposition_intent(3, Point::new(500, 450).unwrap()));
        assert_eq!(t.past_rows(0, opened), before);
        assert_eq!(t.past_rows(0, t.seq()).len(), before.len() + 1);
        assert!(t.past_rows(0, 0).is_empty());
    }
}
