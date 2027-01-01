//! As respostas que chegam à frente da tela. Entre dois gestos do Mestre, a mesa pode gravar o de um jogador: a resposta
//! do segundo traz então um evento que não segue o último da tela. Ela fica guardada aqui, a tela pede o que falta, e o
//! guardado entra com ele, na ordem do número.
//!
//! Enquanto o buraco está aberto nenhum gesto sai: o de antes valeu, e a tela ainda não o mostra. A espera tem prazo
//! ([`HOLE_MS`]) e teto ([`MOST`]). Passou deles, o guardado sai e a tela pede à mesa tudo o que vem depois do último
//! evento que ela tem.

use centelha_grid::board::Event;

use super::Notice;

/// Quanto um buraco segura os gestos, em ms.
pub const HOLE_MS: u32 = 5_000;
/// Quantas respostas se guardam.
pub const MOST: usize = 16;

/// Por que o gesto não sai com o buraco aberto.
pub const BEHIND: &str =
    "Outro gesto entrou na mesa antes do seu, e a tela o está buscando: espere um instante.";
/// O buraco não fechou a tempo.
pub const GAVE_UP: &str = "A tela pode estar atrás da mesa: falta um gesto que ainda não chegou.";

/// Eventos que chegaram juntos: os de uma resposta, com o hash do estado depois deles, ou os de uma conferência.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    pub events: Vec<Event>,
    pub hash: Option<String>,
    /// Os avisos dos esbarrões (nada: a mesa não os leu).
    pub notices: Option<Vec<Notice>>,
}

impl Arrival {
    /// Falta algum evento entre o último da tela e estes.
    pub fn leaves_hole(&self, known: u64) -> bool {
        self.events
            .first()
            .is_some_and(|e| e.seq > known.saturating_add(1))
    }

    fn last(&self) -> Option<u64> {
        self.events.last().map(|e| e.seq)
    }
}

/// O que espera o buraco fechar, na ordem do número.
#[derive(Debug, Default)]
pub struct Ahead {
    held: Vec<Arrival>,
    /// Conta os buracos: o prazo de um não vale para o seguinte.
    hole: u32,
}

impl Ahead {
    /// Há um buraco aberto.
    pub fn open(&self) -> bool {
        !self.held.is_empty()
    }

    /// O número do buraco de agora, para [`Self::expire`].
    pub fn hole(&self) -> u32 {
        self.hole
    }

    /// Guarda o que chegou à frente. Não cabe mais: nada fica guardado, e a resposta é falso.
    pub fn keep(&mut self, early: Arrival) -> bool {
        if self.held.len() >= MOST {
            self.held.clear();
            return false;
        }
        if self.held.is_empty() {
            self.hole = self.hole.wrapping_add(1);
        }
        let first = |a: &Arrival| a.events.first().map(|e| e.seq);
        let at = self.held.partition_point(|a| first(a) <= first(&early));
        self.held.insert(at, early);
        true
    }

    /// O que chegou, mais o guardado que o segue, numa chegada só. O que a tela já terá com ele sai daqui. `known`: o
    /// último evento da tela.
    pub fn join(&mut self, known: u64, came: Arrival) -> Arrival {
        let mut all = came;
        while let Some(next) = self.held.first() {
            let last = all.last().map_or(known, |n| n.max(known));
            if next.leaves_hole(last) {
                break;
            }
            let next = self.held.remove(0);
            if next.last().is_some_and(|n| n > last) {
                all.hash = next.hash;
            }
            all.events
                .extend(next.events.into_iter().filter(|e| e.seq > last));
            // um aviso repetido não se diz duas vezes: quem confere é o caderno das anotações
            all.notices = all.notices.zip(next.notices).map(|(mut a, b)| {
                a.extend(b);
                a
            });
        }
        all
    }

    /// Desiste do que está guardado. Diz se havia algo.
    pub fn give_up(&mut self) -> bool {
        let had = self.open();
        self.held.clear();
        had
    }

    /// O prazo do buraco `hole` acabou. Diz se ele ainda estava aberto.
    pub fn expire(&mut self, hole: u32) -> bool {
        hole == self.hole && self.give_up()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{log_through, map};
    use super::super::{Table, close_tick_intent};
    use super::*;
    use centelha_grid::clock::Mode;

    /// A mesa com `n` Ticks fechados depois do que a tela abriu, cada um como a resposta dele, e a tela, no 9.
    fn replies(n: usize) -> (Table, Vec<Arrival>) {
        let open = || Table::open(&map(), Mode::Pgr, &log_through(16)).unwrap();
        let mut server = open();
        let all = (0..n)
            .map(|_| {
                let events = server.preview(&close_tick_intent()).unwrap();
                server.take(&events).unwrap();
                Arrival {
                    events,
                    hash: Some(server.hash_text()),
                    notices: Some(Vec::new()),
                }
            })
            .collect();
        (open(), all)
    }

    /// O que a tela faz com cada chegada.
    fn arrive(t: &mut Table, ahead: &mut Ahead, came: Arrival) -> usize {
        if came.leaves_hole(t.seq()) {
            assert!(ahead.keep(came));
            return 0;
        }
        let all = ahead.join(t.seq(), came);
        let fresh = t.take_fresh(all.events.clone()).unwrap();
        if let Some(h) = all.hash
            && all.events.last().map(|e| e.seq) == Some(t.seq())
        {
            assert_eq!(h, t.hash_text());
        }
        fresh.len()
    }

    fn check(mut from: Arrival) -> Arrival {
        from.hash = None;
        from
    }

    #[test]
    fn the_reply_that_came_ahead_enters_when_the_hole_closes() {
        let (mut t, all) = replies(4);
        let mut ahead = Ahead::default();
        let end = all[3].hash.clone().unwrap();
        // a segunda e a quarta chegam antes da primeira, com a terceira no meio
        for i in [1, 3, 2] {
            assert_eq!(arrive(&mut t, &mut ahead, all[i].clone()), 0);
        }
        assert!(ahead.open());
        let total: usize = all.iter().map(|a| a.events.len()).sum();
        assert_eq!(arrive(&mut t, &mut ahead, check(all[0].clone())), total);
        assert!(!ahead.open());
        assert_eq!(t.hash_text(), end);
    }

    #[test]
    fn any_order_with_repeats_ends_the_same_and_nothing_enters_twice() {
        let (_, all) = replies(4);
        let total: usize = all.iter().map(|a| a.events.len()).sum();
        let end = all[3].hash.clone().unwrap();
        // todas as ordens das quatro, com cada uma repetida logo depois ou no fim
        for code in 0..256usize {
            let order = [code & 3, (code >> 2) & 3, (code >> 4) & 3, code >> 6];
            let mut seen = order;
            seen.sort_unstable();
            if seen != [0, 1, 2, 3] {
                continue;
            }
            for late in [false, true] {
                let (mut t, _) = replies(0);
                let mut ahead = Ahead::default();
                let twice: Vec<usize> = if late {
                    order.iter().chain(&order).copied().collect()
                } else {
                    order.iter().flat_map(|&i| [i, i]).collect()
                };
                let sum: usize = twice
                    .iter()
                    .map(|&i| arrive(&mut t, &mut ahead, all[i].clone()))
                    .sum();
                assert_eq!((sum, t.hash_text()), (total, end.clone()), "{order:?}");
                assert!(!ahead.open(), "{order:?}");
            }
        }
    }

    #[test]
    fn a_second_hole_keeps_what_is_past_it() {
        let (mut t, all) = replies(5);
        let mut ahead = Ahead::default();
        arrive(&mut t, &mut ahead, all[1].clone());
        arrive(&mut t, &mut ahead, all[4].clone());
        arrive(&mut t, &mut ahead, check(all[0].clone()));
        assert_eq!(Some(t.hash_text()), all[1].hash);
        assert!(ahead.open(), "a quinta ainda espera a terceira e a quarta");
        // a conferência que traz tudo, a guardada inclusive
        let mut rest = check(all[2].clone());
        rest.events.extend(all[3].events.clone());
        rest.events.extend(all[4].events.clone());
        arrive(&mut t, &mut ahead, rest);
        assert_eq!(Some(t.hash_text()), all[4].hash);
        assert!(!ahead.open());
    }

    #[test]
    fn the_lost_event_lets_go_by_the_deadline_or_by_the_ceiling() {
        let (_, all) = replies(2);
        let mut ahead = Ahead::default();
        assert!(ahead.keep(all[1].clone()));
        let first = ahead.hole();
        assert!(ahead.expire(first) && !ahead.open());
        assert!(!ahead.expire(first), "uma vez só");
        // o prazo do buraco de antes não solta o de agora
        assert!(ahead.keep(all[1].clone()));
        assert!(!ahead.expire(first) && ahead.open());
        for _ in 1..MOST {
            assert!(ahead.keep(all[1].clone()));
        }
        assert!(!ahead.keep(all[1].clone()) && !ahead.open());
    }

    /// O hash que vai com a chegada é o do último evento dela: a tela confere o estado com ele.
    #[test]
    fn the_hash_is_the_one_of_the_last_event() {
        let (t, all) = replies(3);
        let mut ahead = Ahead::default();
        ahead.keep(all[1].clone());
        assert_eq!(ahead.join(t.seq(), check(all[0].clone())).hash, all[1].hash);
        // a conferência que já passou do guardado: o hash dele não vale para ela
        ahead.keep(all[1].clone());
        let mut more = check(all[0].clone());
        more.events.extend(all[1].events.clone());
        more.events.extend(all[2].events.clone());
        assert_eq!(ahead.join(t.seq(), more.clone()), more);
        assert!(!ahead.open());
        // o repetido de trás não segura o guardado cuja vez chegou
        ahead.keep(all[2].clone());
        let last = |a: &Arrival| a.events.last().map(|e| e.seq);
        let known = last(&all[1]).unwrap();
        assert_eq!(last(&ahead.join(known, all[0].clone())), last(&all[2]));
    }

    #[test]
    fn the_notices_join_and_the_missing_ones_stay_missing() {
        let (t, all) = replies(2);
        let note = |seq| Notice {
            seq,
            piece: 1,
            text: "x".to_owned(),
        };
        let joined = |first: Option<Vec<Notice>>, second: Option<Vec<Notice>>| {
            let mut ahead = Ahead::default();
            let with = |a: &Arrival, notices| Arrival {
                notices,
                ..a.clone()
            };
            ahead.keep(with(&all[1], second));
            ahead.join(t.seq(), with(&all[0], first)).notices
        };
        let (a, b) = (note(10), note(11));
        let both = joined(Some(vec![a.clone()]), Some(vec![b.clone()]));
        assert_eq!(both, Some(vec![a.clone(), b]));
        assert_eq!(joined(Some(vec![a]), None), None);
        assert_eq!(joined(None, Some(Vec::new())), None);
    }
}
