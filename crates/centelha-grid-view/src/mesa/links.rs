//! As consequências (tarefa 143): o motor dá, na mesma intenção, eventos que vêm por causa do primeiro. São três:
//! o `esbarrou` (a rota ou o Tick em que a peça de um jogador parou no que o grupo não via), o `esbarroes_omitidos`
//! (quantos `esbarrou` do Tick não couberam) e a `ordem` convertida (a de seguir, ou de ir de encontro, cujo alvo saiu
//! da vista e que virou a ida à marca). O desfazer é sempre do último evento: para desfazer o que os causou, eles saem
//! antes. O registro os mostra debaixo da causa, e o Desfazer diz o que vai sair.
//!
//! O evento não diz de que intenção veio: a causa sai do histórico, pelas regras do motor (CONTRACTS, `board`, fatia
//! c4 do ADR 0018).

use centelha_grid::board::{Board, Event, EventKind, Owner, replay};
use centelha_grid::tick::Order;

use super::{Table, event_line};

/// De que evento uma consequência veio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Link {
    /// O evento que a causou.
    pub cause: u64,
    /// O alvo que saiu da vista (só na ordem convertida).
    pub target: Option<u32>,
}

/// Quantos eventos a frase do "desfaça antes" cita.
const CHAIN_SHOWN: usize = 3;

/// O evento pode tirar uma peça da vista do grupo: só depois destes o motor converte uma ordem.
fn may_hide(k: &EventKind) -> bool {
    matches!(
        k,
        EventKind::Removed { .. }
            | EventKind::Moved { .. }
            | EventKind::Repositioned { .. }
            | EventKind::Door { .. }
            | EventKind::Hidden { .. }
            | EventKind::Unallied { .. }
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

impl Table {
    /// O estado logo antes do evento de índice `i` do histórico.
    fn before(&self, i: usize) -> Option<Board> {
        replay(&self.base, &self.map, self.log.get(..i)?).ok()
    }

    fn at(&self, seq: u64) -> Option<(usize, &Event)> {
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
            // o Tick: a peça tinha ordem nele
            (EventKind::Bumped { piece, .. }, EventKind::TickClosed { .. }) => {
                self.before(c)?.orders().contains(*piece).then_some(None)
            }
            // a conta dos que não couberam: fecha a lista dos `esbarrou` do Tick
            (EventKind::BumpsOmitted { .. }, EventKind::TickClosed { .. }) => {
                let list = self.log.get(c + 1..i)?;
                let bumps = |e: &Event| matches!(e.kind, EventKind::Bumped { .. });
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

    /// O que o evento `seq` fez, em frase: a da consequência diz também por que a peça mudou de ordem.
    fn told(&self, seq: u64, link: Option<Link>) -> String {
        let Some((_, e)) = self.at(seq) else {
            return String::new();
        };
        match (&e.kind, link.and_then(|l| l.target)) {
            (
                EventKind::Ordered {
                    piece,
                    order: Order::GoTo { dest, .. },
                },
                Some(target),
            ) => format!(
                "A peça {piece} perdeu a peça {target} de vista e vai até onde a viu, em ({}, {}).",
                dest.x(),
                dest.y()
            ),
            (k, _) => event_line(k),
        }
    }

    /// A linha do registro do evento `seq`, e se ele é consequência do de antes.
    pub fn line(&self, seq: u64) -> (String, bool) {
        let link = self.link(seq);
        let text = self.told(seq, link);
        if link.is_some() {
            (format!("Por causa disso: {}", lower(&text)), true)
        } else {
            (text, false)
        }
    }

    /// O que o Desfazer do evento `seq` faz, em frase.
    pub(super) fn undo_line(&self, seq: u64) -> String {
        let link = self.link(seq);
        let mut t = format!("Desfaz o evento {seq}: {}", self.told(seq, link));
        if let Some(l) = link {
            t.push_str(&format!(
                " Ele veio por causa do evento {}, que se desfaz depois.",
                l.cause
            ));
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
                format!("o evento {s} ({})", lower(text.trim_end_matches('.')))
            })
            .collect();
        let mut t = format!("Recusado: desfaça antes: {}", shown.join(", depois "));
        if let Some(more) = after.len().checked_sub(CHAIN_SHOWN).filter(|&n| n > 0) {
            t.push_str(&format!(", e mais {more}"));
        }
        t.push('.');
        t
    }
}

/// A frase com a primeira letra minúscula (as do registro começam sem acento).
fn lower(t: &str) -> String {
    let mut t = t.to_owned();
    if let Some(f) = t.get_mut(..1) {
        f.make_ascii_lowercase();
    }
    t
}

#[cfg(test)]
mod tests {
    use centelha_grid::Point;
    use centelha_grid::board::{Bump, Intent};

    use super::super::tests::{log_through, map, uid};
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
            ("Peça 7 escondida, com a marca.".to_owned(), false)
        );
        assert_eq!(
            t.line(29),
            (
                "Por causa disso: a peça 1 perdeu a peça 7 de vista e vai até onde a viu, em (300, 300)."
                    .to_owned(),
                true
            )
        );
        assert_eq!(
            t.line(31),
            (
                "Por causa disso: a peça 1 esbarrou na peça 7 e parou em (352, 300).".to_owned(),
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
            assert_eq!(
                t.line(seq),
                ("Peça 1 com ordem, só para este Tick.".to_owned(), false)
            );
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
        let lost = |setup: &[Intent], gesture: &Intent, mark: Point| {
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
                    .ends_with(&format!("em ({}, {}).", mark.x(), mark.y())),
                "{}",
                t.line(order).0
            );
        };
        lost(&[], &reposition_intent(7, p(550, 50)), p(300, 300));
        lost(
            &[reposition_intent(7, p(900, 450))],
            &door_intent(None, 1, Some(true), false),
            p(900, 450),
        );
        lost(
            &[reposition_intent(7, p(550, 50)), ally_intent(3, false)],
            &unally_intent(3),
            p(550, 50),
        );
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
            (
                "Desfaz o evento 31: A peça 1 esbarrou na peça 7 e parou em (352, 300). Ele veio por causa do evento 30, que se desfaz depois.".to_owned(),
                true
            )
        );
        go(&mut t, &f, &undo_intent(31));
        assert_eq!(
            t.undo_preview(),
            (
                "Desfaz o evento 30: Tick 2 fechado: 1 peça(s) andaram.".to_owned(),
                true
            )
        );
        go(&mut t, &f, &undo_intent(30));
        assert!(t.undo_preview().0.starts_with(
            "Desfaz o evento 29: A peça 1 perdeu a peça 7 de vista e vai até onde a viu, em (300, 300). Ele veio por causa do evento 28,"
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
            "Recusado: desfaça antes: o evento 32 (esbarrões deste Tick fora da lista: 36), depois o evento 31 (a peça 1 esbarrou na peça 7 e parou em (352, 300))."
        );
        assert_eq!(
            t.undo_preview().0,
            "Desfaz o evento 32: Esbarrões deste Tick fora da lista: 36. Ele veio por causa do evento 30, que se desfaz depois."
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
            "Recusado: desfaça antes: o evento 31 (a peça 1 esbarrou na peça 7 e parou em (352, 300))."
        );
        assert_eq!(
            t.not_last_line(28),
            "Recusado: desfaça antes: o evento 31 (a peça 1 esbarrou na peça 7 e parou em (352, 300)), depois o evento 30 (tick 2 fechado: 1 peça(s) andaram), depois o evento 29 (a peça 1 perdeu a peça 7 de vista e vai até onde a viu, em (300, 300))."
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
                "Peça 7 escondida, com a marca. A peça 1 perde o alvo de vista e vai até a marca."
                    .to_owned(),
                true
            )
        );
    }
}
