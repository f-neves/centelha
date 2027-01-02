//! A tela que se explica (tarefa 146): o que o gesto vai fazer, e por que não deu, na língua de quem usa. A conta é toda do
//! motor; aqui só se escolhem as palavras.

use centelha_grid::board::view::{Audience, seen};
use centelha_grid::board::{Bump, Event, EventKind, Intent, Owner, Refusal, apply, wire};
use centelha_grid::clock::{Action, ActionKind};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::tick::Order;
use centelha_grid::timing::TimingPhase;

use super::{Table, refusal_line};
use crate::combat::{self, capital, order_text};
use crate::menu::{name_opening, named, opening_noun};
use crate::orders::use_text;

/// A porta a que a peça não tem como ir.
const NO_WAY: &str = "não há caminho livre até a porta";

impl Table {
    /// O Tick em que a peça entra na luta, se ela ainda não entrou.
    pub fn enters_at(&self, id: u32) -> Option<u32> {
        combat::enters_at(self.board(), id)
    }

    /// A recusa de quem ainda não entrou na luta, com o Tick em que entra e o que fazer.
    fn too_early(&self, intent: &Intent, why: &Refusal) -> Option<String> {
        let (Intent::Order { piece, .. } | Intent::Move { piece, .. }) = intent else {
            return None;
        };
        combat::not_entered(why)
            .then(|| self.enters_at(*piece))
            .flatten()
            .map(|t| {
                let who = self.who(*piece);
                format!("{who} só entra na luta no Tick {t}. Feche o Tick até chegar lá")
            })
    }

    /// A linha do registro da recusa que o servidor deu à intenção `text`: a frase dele, ou uma que diz mais.
    pub fn refused(&self, text: &str, phrase: &str) -> String {
        let Ok(i) = wire::intent_from_json(text) else {
            return refusal_line(phrase);
        };
        // só diz mais se a tela chegou à mesma recusa que o servidor
        let better = self
            .preview(&i)
            .err()
            .filter(|why| why.to_string() == phrase)
            .and_then(|why| self.too_early(&i, &why));
        refusal_line(&better.unwrap_or_else(|| self.named_refusal(&i, phrase)))
    }

    /// A recusa `phrase` do gesto, com o nome da abertura. Na luta, a porta que se recusa pela distância é a que não tem
    /// caminho: com ele, o gesto teria virado a ordem de ir até ela.
    fn named_refusal(&self, intent: &Intent, phrase: &str) -> String {
        let far = combat::is_far_door(intent, phrase, |id| self.in_clock(id));
        let phrase = if far { NO_WAY } else { phrase };
        name_opening(self.map(), intent, phrase)
    }

    /// A prévia de andar pelo caminho `route` com `intent`, e se sai.
    pub fn tell_walk(&self, intent: &Intent, route: &crate::board::Route) -> (String, bool) {
        crate::way::tell_walk(intent, route, |i, cost| self.tell(i, cost))
    }

    /// A prévia do gesto sob o ponteiro, em texto, e se ele passa. `way` é o custo do caminho até lá, em milésimos de
    /// centímetro.
    pub fn tell(&self, intent: &Intent, way: Option<u64>) -> (String, bool) {
        let got = self.preview(intent);
        match (&got, intent) {
            (Err(why), _) => {
                if let Some(t) = self.too_early(intent, why) {
                    return (capital(&t), false);
                }
                if matches!(intent, Intent::Door { .. } | Intent::StrikeDoor { .. }) {
                    let why = self.named_refusal(intent, &why.to_string());
                    return (capital(&why), false);
                }
            }
            // a que já alcança a porta começa a ação, em vez de ficar com a ordem
            (
                Ok(events),
                Intent::Order {
                    order:
                        Order::Use {
                            wall, what, path, ..
                        },
                    ..
                },
            ) => {
                let kinds = events.iter().map(|e| &e.kind);
                return (use_text((self.map(), *wall), *what, path, kinds), true);
            }
            (Ok(events), Intent::Order { order, .. }) if ordered(events) => {
                if let (Order::GoAlong { speed, .. }, Some(way)) = (order, way) {
                    return (order_text(way, *speed), true);
                }
            }
            (Ok(events), Intent::UndoPiece { .. } | Intent::RedoPiece { .. }) => {
                return (self.giving_back(events), true);
            }
            (Ok(events), Intent::Complete { piece }) => {
                return (self.completing(*piece, events), true);
            }
            (Ok(_), Intent::Door { wall, action, .. }) => {
                let what = opening_noun(self.map(), *wall);
                let text = match action {
                    DoorAction::Open => format!("Clique para abrir a {what}"),
                    DoorAction::Close => format!("Clique para fechar a {what}"),
                    DoorAction::Reveal => format!("Clique para revelar a {what} aos jogadores"),
                    DoorAction::Lock => format!("Clique para trancar a {what}"),
                    DoorAction::Unlock => format!("Clique para destrancar a {what}"),
                    DoorAction::Pass => {
                        return (format!("Clique para passar pela {what}"), true);
                    }
                };
                let open = *action == DoorAction::Open;
                return (text + crate::window::hint(self.map(), *wall, open), true);
            }
            _ => {}
        }
        self.preview_text(&got)
    }
}

impl Table {
    /// O que a peça completaria agora: a ação em curso e a ordem de movimento.
    fn unfinished(&self, id: u32) -> String {
        let action = self.board().clock().action(id).map(|a| match a.kind {
            ActionKind::Run => "a Corrida".to_owned(),
            ActionKind::Jump => "o Salto".to_owned(),
            ActionKind::Strike { .. } => "o ataque".to_owned(),
            ActionKind::Other => "a outra ação".to_owned(),
            ActionKind::Stand => "o levantar-se".to_owned(),
            ActionKind::Door { wall, what } => named(
                self.map(),
                wall,
                match what {
                    DoorUse::Open => "o abrir da porta",
                    DoorUse::Close | DoorUse::Slam => "o fechar da porta",
                    DoorUse::Pass => "a passagem pela janela",
                    DoorUse::Lock => "o trancar da porta",
                    DoorUse::Unlock => "o destrancar da porta",
                    DoorUse::Force => "o forçar da fechadura da porta",
                },
            ),
        });
        let order = self.board().orders().get(id).and_then(|o| match o {
            Order::GoAlong { path, .. } if path.is_empty() => None,
            Order::GoAlong { .. } | Order::GoTo { .. } => Some("a caminhada".to_owned()),
            Order::Climb { .. } => Some("a escalada".to_owned()),
            Order::Use { wall, .. } => Some(named(self.map(), *wall, "a ida até a porta")),
            Order::Follow { target, .. } | Order::Approach { target, .. } => {
                Some(format!("a ida até {}", self.who(*target)))
            }
        });
        let both: Vec<String> = action.into_iter().chain(order).collect();
        combat::listed(&both)
    }

    /// A prévia do completar: o que a peça completa, onde ela termina, em quem esbarra, o que a porta faz, e por que a que
    /// persegue quem o grupo não vê dá só um passo.
    fn completing(&self, id: u32, events: &[Event]) -> String {
        let end = events.iter().find_map(|e| match e.kind {
            EventKind::Completed { to, .. } => to,
            _ => None,
        });
        let how = if end.is_some() {
            "e muda de lugar"
        } else {
            "sem sair do lugar"
        };
        let who = capital(&self.who(id));
        let mut text = format!("{who} completa já {}, {how}", self.unfinished(id));
        if self.chases_unseen(id) {
            text.push_str(": vai só o passo deste Tick, porque o alvo está fora da vista do grupo");
        }
        text.push('.');
        text.push_str(&self.blows_due(id));
        for e in events {
            for line in self.door_lines(&e.kind) {
                text.push(' ');
                text.push_str(&line);
            }
            if let EventKind::Bumped { into, .. } = &e.kind {
                let into = match into {
                    Bump::Piece(other) => self.on(*other),
                    Bump::Wall(_) => "na porta".to_owned(),
                    Bump::Object(_) => "num objeto".to_owned(),
                };
                text.push_str(&format!(" Esbarra {into}."));
            }
        }
        text
    }

    /// Os golpes que o completar faz contar agora. O do Tick de agora a tela já anunciou, e não se rola de novo; os que ainda
    /// não vieram, ninguém mais anuncia.
    fn blows_due(&self, id: u32) -> String {
        let clock = self.board().clock();
        let blows = match clock.action(id) {
            Some(Action {
                kind: ActionKind::Strike { .. },
                timing,
            }) => timing.blows(),
            _ => return String::new(),
        };
        let (told, left) = match clock.phase(id) {
            Some(TimingPhase::Windup) => ("", blows),
            Some(TimingPhase::Blow(n)) => (
                " O golpe deste Tick já foi anunciado: não role de novo.",
                blows.saturating_sub(n + 1),
            ),
            _ => return String::new(),
        };
        let now = match (left, told) {
            (0, _) => String::new(),
            (1, "") => " O golpe conta agora: hora de rolar.".to_owned(),
            (1, _) => " O golpe que falta conta agora: hora de rolar.".to_owned(),
            (n, "") => format!(" Os {n} golpes contam agora: hora de rolar."),
            (n, _) => format!(" Os {n} golpes que faltam contam agora: hora de rolar."),
        };
        let roll = self.wielding(id).filter(|_| left > 0);
        let roll = roll.map(|r| format!(" {r}.")).unwrap_or_default();
        format!("{told}{now}{roll}")
    }

    /// A prévia do desfazer e do refazer de uma peça: como ela fica, e quem o grupo passa a ver com isso, sem ver agora.
    fn giving_back(&self, events: &[Event]) -> String {
        let mut after = self.board().clone();
        let mut text = String::new();
        for e in events {
            if let EventKind::PieceBack {
                piece,
                seq,
                redo,
                state,
                ..
            } = &e.kind
            {
                let did = if *redo { "refaz" } else { "desfaz" };
                text.push_str(&capital(&self.only_on(*piece, did, *seq)));
                if state.is_none() && !redo {
                    text.push_str(&format!(" {} sai do mapa.", capital(&self.who(*piece))));
                }
            }
            for line in self.going_lines(&e.kind) {
                text.push(' ');
                text.push_str(&line);
            }
            // o motor acabou de o dar neste estado
            let _ = apply(&mut after, self.map(), e);
        }
        let now = seen(self.board(), self.map(), Audience::Players);
        let then = seen(&after, self.map(), Audience::Players);
        let new: Vec<u32> = then.difference(&now).copied().collect();
        if !new.is_empty() {
            text.push_str(&format!(
                " Atenção: o grupo passa a ver {}.",
                self.all(&new)
            ));
        }
        text
    }

    /// A peça de jogador com a ordem de ir até uma peça que o grupo não vê.
    fn chases_unseen(&self, id: u32) -> bool {
        let board = self.board();
        let player = self
            .piece(id)
            .is_some_and(|p| matches!(p.owner, Owner::Player(_)));
        let (Some(Order::Follow { target, .. } | Order::Approach { target, .. }), true) =
            (board.orders().get(id), player)
        else {
            return false;
        };
        !seen(board, self.map(), Audience::Players).contains(target)
    }
}

fn ordered(events: &[Event]) -> bool {
    matches!(
        events.first().map(|e| &e.kind),
        Some(EventKind::Ordered { .. })
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::{
        door_lines, door_notices, event_line, going_lines, log_through, map, uid,
    };
    use super::super::*;
    use super::*;
    use centelha_grid::board::{DoorBlow, Going, TickMore};
    use centelha_grid::clock::MoveRefusal;
    use centelha_grid::door::{Condition, Hurt, Weapon};
    use centelha_grid::map::{DoorMake, DoorState, Material};
    use centelha_grid::timing::Timing;

    /// O passo 14 da partida: as peças 1 e 3 entram no Tick 1, e a 2, no Tick 2.
    fn fight() -> Table {
        Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap()
    }

    /// A porta diz o que o clique faz, ao alcance, onde a ação já começa, e de longe, onde fica a ordem.
    #[test]
    fn the_door_tells_what_the_click_does() {
        let t = fight();
        let mut busy = t.clone();
        let strike = wire::intent_from_json(
            r#"{"v":1,"tipo":"declarar","peca":1,"acao":{"regua":[1,1,1],"tipo":"ataque","investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false}}"#,
        );
        let events = busy.preview(&strike.unwrap()).unwrap();
        busy.take(&events).unwrap();
        let far = vec![Point::new(565, 450).unwrap()];
        for (t, piece, path, text) in [
            (&t, 1, vec![], "Clique para fechar a porta em 2 Ticks"),
            (&t, 3, far, "Clique para ir até a porta e fechar"),
            // a ocupada só guarda a ordem
            (
                &busy,
                1,
                vec![],
                "Clique para fechar a porta quando a peça ficar livre",
            ),
        ] {
            let order = Order::Use {
                wall: 1,
                what: DoorUse::Close,
                path,
                speed: 250,
            };
            let ask = Intent::Order { piece, order };
            assert_eq!(t.tell(&ask, None), (text.to_owned(), true));
        }
    }

    /// A prévia de desfazer e refazer uma peça só diz o que ela fica, e avisa de toda peça que o grupo passa a ver: a
    /// escondida que se mostra, e a que volta a um lugar à vista.
    #[test]
    fn one_piece_back_tells_who_the_group_starts_to_see() {
        let mut t = fight();
        let go = |t: &mut Table, it: &Intent| {
            let events = t.preview(it).unwrap();
            t.take(&events).unwrap();
        };
        let undo = |piece| Intent::UndoPiece { piece };
        let warns = "Atenção: o grupo passa a ver a peça 3.";
        go(&mut t, &hide_intent(3, false));
        let (text, ok) = t.tell(&undo(3), None);
        assert!(ok && text.starts_with("Só na peça 3, desfaz: a peça 3 se escondeu, sem marca."));
        assert!(text.ends_with(warns), "{text}");
        go(&mut t, &undo(3));
        let (text, ok) = t.tell(&Intent::RedoPiece { piece: 3 }, None);
        assert!(ok && text.starts_with("Só na peça 3, refaz: a peça 3 se escondeu, sem marca."));
        assert!(!text.contains("Atenção"), "{text}");
        // tirada, e de volta à vista
        go(&mut t, &Intent::Remove { piece: 3 });
        assert!(t.tell(&undo(3), None).0.ends_with(warns));
        go(&mut t, &undo(3));
        let (text, _) = t.tell(&Intent::RedoPiece { piece: 3 }, None);
        assert_eq!(text, "Só na peça 3, refaz: a peça 3 saiu do mapa.");
        // a que já se via não avisa, e a que não existe recusa
        let face = Intent::Face {
            piece: 1,
            facing: Dir::new(0, -1).unwrap(),
        };
        go(&mut t, &face);
        let (text, ok) = t.tell(&undo(1), None);
        assert!(ok && !text.contains("Atenção"), "{text}");
        assert!(!t.tell(&undo(99), None).1);
        // o registro
        go(&mut t, &undo(1));
        let e = t.log().last().unwrap();
        assert_eq!(
            capital(&t.event_line(&e.kind)),
            "Só na peça 1, desfeito: a peça 1 virou."
        );
        // o Tick, que é de todas: só a peça volta
        let was = t.piece(3).unwrap().pos;
        let order = Order::GoAlong {
            path: vec![Point::new(was.x() + 60, was.y()).unwrap()],
            speed: 250,
            jump: false,
        };
        go(&mut t, &Intent::Order { piece: 3, order });
        go(&mut t, &close_tick_intent());
        assert_ne!(t.piece(3).unwrap().pos, was);
        let tick = t.board().clock().tick() - 1;
        let (text, _) = t.tell(&undo(3), None);
        assert_eq!(text, format!("Só na peça 3, desfaz o Tick {tick}."));
        go(&mut t, &undo(3));
        assert_eq!(t.piece(3).unwrap().pos, was);
    }

    /// A prévia do completar diz onde a peça termina, e por que a que persegue a escondida anda só o passo do Tick.
    #[test]
    fn completing_tells_where_it_ends_and_why_so_near() {
        let done = |orders: &[Intent]| {
            let mut t = fight();
            for it in orders {
                let events = t.preview(it).unwrap();
                t.take(&events).unwrap();
            }
            t.tell(&Intent::Complete { piece: 1 }, None)
        };
        let follow = |target| Intent::Order {
            piece: 1,
            order: Order::Follow { target, speed: 100 },
        };
        let why = "vai só o passo deste Tick, porque o alvo está fora da vista do grupo";
        let (text, ok) = done(&[follow(3)]);
        assert_eq!(
            text,
            "A peça 1 completa já a ida até a peça 3, e muda de lugar."
        );
        assert!(ok);
        assert!(!text.contains(why), "{text}");
        let (text, ok) = done(&[hide_intent(3, false), follow(3)]);
        assert!(ok && text.contains(why), "{text}");
        assert!(!done(&[]).1);
        // a ação em curso: o ataque, com o golpe que ainda não veio, e a Corrida
        let act = |kind| {
            let timing = Timing::new(2, 1, 3).unwrap();
            done(&[declare_intent(1, Action { timing, kind })]).0
        };
        let strike = ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        };
        assert_eq!(
            act(strike),
            "A peça 1 completa já o ataque, sem sair do lugar. O golpe conta agora: hora de rolar."
        );
        assert_eq!(
            act(ActionKind::Run),
            "A peça 1 completa já a Corrida, sem sair do lugar."
        );
        // a outra ação não é golpe: ninguém manda rolar
        assert_eq!(
            act(ActionKind::Other),
            "A peça 1 completa já a outra ação, sem sair do lugar."
        );
        // a cada fase, o que ainda se rola: `ticks` fechados depois de declarar 2 Ticks de Preparo e `blows` golpes
        let after = |ticks: usize, blows| {
            let timing = Timing::new(2, blows, 3).unwrap();
            let kind = strike;
            let mut orders = vec![declare_intent(1, Action { timing, kind })];
            orders.extend(std::iter::repeat_n(close_tick_intent(), ticks));
            let text = done(&orders).0;
            let start = "A peça 1 completa já o ataque, sem sair do lugar.";
            text.strip_prefix(start).unwrap().to_owned()
        };
        let told = " O golpe deste Tick já foi anunciado: não role de novo.";
        assert_eq!(after(1, 1), " O golpe conta agora: hora de rolar.");
        assert_eq!(after(2, 1), told);
        assert_eq!(after(3, 1), "");
        // a Rajada: os golpes que ainda não vieram não se perdem
        assert_eq!(after(0, 3), " Os 3 golpes contam agora: hora de rolar.");
        assert_eq!(
            after(2, 3),
            format!("{told} Os 2 golpes que faltam contam agora: hora de rolar.")
        );
        assert_eq!(
            after(3, 3),
            format!("{told} O golpe que falta conta agora: hora de rolar.")
        );
        assert_eq!(after(4, 3), told);
        assert_eq!(after(5, 3), "");
    }

    fn step(t: &Table, piece: u32, dx: i32) -> Intent {
        let p = t.piece(piece).unwrap().pos;
        floor_intent(
            t,
            piece,
            &[p, Point::new(p.x() + dx, p.y()).unwrap()],
            false,
        )
        .unwrap()
    }

    #[test]
    fn the_piece_that_has_not_entered_says_when_and_what_to_do() {
        let t = fight();
        assert_eq!(
            (t.enters_at(1), t.enters_at(2), t.enters_at(99)),
            (None, Some(2), None)
        );
        assert_eq!(t.full_label(2), "Peça 2 · entra no Tick 2");
        assert_eq!(
            (t.label(2), t.full_label(1)),
            ("Peça 2".to_owned(), "Peça 1".to_owned())
        );
        let order = step(&t, 2, -30);
        let want = "a peça 2 só entra na luta no Tick 2. Feche o Tick até chegar lá";
        assert_eq!(t.tell(&order, Some(30_000)), (capital(want), false));
        // a recusa do servidor vira a mesma frase
        let f = FakeServer::new(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let text = intent_text(&order).unwrap();
        let Ok(Reply::Refused { phrase, .. }) = read_reply(&f.answer(&text, &uid(1))) else {
            panic!("era para recusar");
        };
        assert_eq!(t.refused(&text, &phrase), format!("Recusado: {want}."));
        // a recusa que a tela não reconhece fica como veio
        assert_eq!(t.refused(&text, "outra coisa"), "Recusado: outra coisa.");
        assert_eq!(t.refused("{}", &phrase), refusal_line(&phrase));
        let hide = intent_text(&hide_intent(1, true)).unwrap();
        let why = Refusal::PlayerPiece.to_string();
        assert_eq!(t.refused(&hide, &why), refusal_line(&why));
    }

    #[test]
    fn the_order_says_how_much_fits_in_the_tick() {
        assert_eq!(
            order_text(210_000, 250),
            "O caminho custa 2,10 m de movimento: pode chegar neste Tick, se nada barrar"
        );
        assert_eq!(
            order_text(250_000, 250),
            "O caminho custa 2,50 m de movimento: pode chegar neste Tick, se nada barrar"
        );
        assert_eq!(
            order_text(640_000, 250),
            "O caminho custa 6,40 m de movimento, e neste Tick a peça gasta até 2,50 m"
        );
        let t = fight();
        assert_eq!(
            t.tell(&step(&t, 1, -30), Some(30_000)),
            (
                "O caminho custa 0,30 m de movimento: pode chegar neste Tick, se nada barrar"
                    .to_owned(),
                true
            )
        );
        assert_eq!(t.tell(&step(&t, 1, -30), None).0, "Clique para dar a ordem");
    }

    /// O Tick diz quem saiu do lugar, e de cada ordem recusada, de quem ela é e por quê. De muitas, só a conta.
    #[test]
    fn the_closed_tick_says_what_moved_and_whose_order_was_refused() {
        let closed = |positions: Vec<(u32, Point)>, refused: Vec<(u32, MoveRefusal)>| {
            event_line(&EventKind::TickClosed {
                tick: 3,
                positions,
                refused,
                drops: Vec::new(),
                more: TickMore::default(),
            })
        };
        let at = Point::new(100, 100).unwrap();
        let no = || vec![(1, MoveRefusal::NotEntered)];
        assert_eq!(
            closed(vec![], vec![]),
            "Tick 3 fechado: nenhuma peça andou."
        );
        assert_eq!(
            closed(vec![], no()),
            "Tick 3 fechado: nenhuma peça andou; a ordem da peça 1 foi recusada: a peça ainda não entrou na luta."
        );
        assert_eq!(
            closed(vec![(2, at)], no()),
            "Tick 3 fechado: a peça 2 andou; a ordem da peça 1 foi recusada: a peça ainda não entrou na luta."
        );
        let two = vec![(1, MoveRefusal::Blow), (4, MoveRefusal::Rising)];
        assert_eq!(
            closed(vec![], two),
            "Tick 3 fechado: nenhuma peça andou; foram recusadas as ordens da peça 1 (no Tick do Golpe não se anda) e da peça 4 (a peça está se levantando, e não anda até acabar)."
        );
        let many = (1..=5).map(|id| (id, MoveRefusal::Blow)).collect();
        assert_eq!(
            closed(vec![], many),
            "Tick 3 fechado: nenhuma peça andou; 5 ordens foram recusadas."
        );
    }

    /// As ordens que seguem: uma peça, algumas, muitas, e a que perdeu o alvo. Sem nenhuma (e com a função antiga),
    /// nada.
    #[test]
    fn the_orders_that_go_on_have_their_own_line() {
        let lines = |going: Vec<Going>| {
            going_lines(&EventKind::TickClosed {
                tick: 3,
                positions: Vec::new(),
                refused: Vec::new(),
                drops: Vec::new(),
                more: TickMore {
                    going,
                    ..Default::default()
                },
            })
        };
        let same = |piece| Going::Same { piece, passed: 0 };
        assert_eq!(lines(vec![]), [""; 0]);
        assert_eq!(lines(vec![same(1)]), ["Segue com a ordem: a peça 1."]);
        assert_eq!(
            lines(vec![same(1), same(3)]),
            ["Seguem com a ordem: a peça 1 e a peça 3."]
        );
        let mark = Point::new(300, 310).unwrap();
        assert_eq!(
            lines(vec![same(1), Going::ToMark { piece: 3, mark }, same(5)]),
            [
                "Seguem com a ordem: a peça 1, a peça 3 e a peça 5.",
                "A peça 3 perdeu o alvo de vista e vai até onde ele estava."
            ]
        );
        assert_eq!(
            lines((1..=12).map(same).collect()),
            [format!(
                "Seguem com a ordem: {} e a peça 12.",
                (1..12)
                    .map(|n| format!("a peça {n}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            )]
        );
        assert_eq!(
            lines((1..=13).map(same).collect()),
            ["Seguem com a ordem: 13 peças."]
        );
        let none = EventKind::BumpsOmitted { count: 1 };
        assert_eq!(going_lines(&none), [""; 0]);
    }

    /// O que as portas fizeram no Tick: quem chegou, as que mudaram, e os dois avisos que só o Mestre recebe. Sem nada
    /// (e com a função antiga), nenhuma linha.
    #[test]
    fn the_doors_of_the_tick_have_their_lines() {
        let tick = |more| EventKind::TickClosed {
            tick: 3,
            positions: Vec::new(),
            refused: Vec::new(),
            drops: Vec::new(),
            more,
        };
        let (open, shut) = (DoorState::Open, DoorState::Closed);
        let full = tick(TickMore {
            users: vec![1, 5],
            doors: vec![(1, shut, false), (2, open, true)],
            noise: vec![(1, 4)],
            in_gap: vec![(1, 9)],
            ..TickMore::default()
        });
        assert_eq!(
            door_lines(&full),
            [
                "A peça 1 chegou à porta: a ação começa no Tick seguinte.",
                "A peça 5 chegou à porta: a ação começa no Tick seguinte.",
                "Porta fechada.",
                "Porta aberta, revelada aos jogadores."
            ]
        );
        // o mesmo na janela, pelo nome dela
        let window = tick(TickMore {
            doors: vec![(4, shut, false)],
            noise: vec![(4, 4)],
            in_gap: vec![(4, 9)],
            ..TickMore::default()
        });
        assert_eq!(door_lines(&window), ["Janela fechada."]);
        let told: Vec<String> = door_notices(&window).into_iter().map(|n| n.0).collect();
        assert!(told[0].contains("a peça 4 fechou a janela depressa"));
        assert!(told[1].contains("a janela se fechou com a peça 9"));
        assert_eq!(
            door_notices(&full),
            [
                (
                    "Aviso: a peça 4 fechou a porta depressa, com barulho. Os jogadores não recebem nada: decida quem ouviu.".to_owned(),
                    4
                ),
                (
                    "Aviso: a porta se fechou com a peça 9 no vão. Os jogadores não recebem nada: decida o que acontece.".to_owned(),
                    9
                )
            ]
        );
        assert!(doors_changed(&full));
        // o completar diz as mesmas portas, e das ordens, só a que perdeu o alvo
        let mark = Point::new(300, 310).unwrap();
        let done = EventKind::Completed {
            piece: 4,
            to: None,
            drops: Vec::new(),
            more: TickMore {
                going: vec![Going::ToMark { piece: 3, mark }],
                doors: vec![(1, shut, false)],
                noise: vec![(1, 4)],
                ..TickMore::default()
            },
        };
        assert_eq!(event_line(&done), "A peça 4 completou já o que fazia.");
        assert_eq!(door_lines(&done), ["Porta fechada."]);
        assert_eq!(door_notices(&done).len(), 1);
        assert_eq!(
            going_lines(&done),
            ["A peça 3 perdeu o alvo de vista e vai até onde ele estava."]
        );
        assert!(doors_changed(&done));
        let users = tick(TickMore {
            users: vec![1],
            ..TickMore::default()
        });
        let door = EventKind::Door {
            wall: 1,
            state: open,
            revealed: false,
            told: None,
        };
        let adjusted = |left: Option<u32>, revealed| {
            let whole = left != Some(0);
            let make = DoorMake {
                material: Material::Oak,
                own: None,
                locked: whole,
                key: whole,
            };
            EventKind::DoorAdjusted {
                wall: 1,
                state: if whole { shut } else { open },
                revealed,
                now: Condition {
                    make,
                    hurt: left.map(|left| Hurt { left, max: 45 }),
                    told: false,
                },
            }
        };
        for (k, changed) in [
            (tick(TickMore::default()), false),
            (users, false),
            (door, true),
            (adjusted(None, false), true),
            (EventKind::Reverted { seq: 3 }, true),
            (EventKind::Restored { seq: 3 }, true),
            (EventKind::Removed { piece: 1 }, false),
        ] {
            assert_eq!(doors_changed(&k), changed, "{k:?}");
            assert_eq!(door_notices(&k), []);
        }
        assert_eq!(door_lines(&tick(TickMore::default())), [""; 0]);
        assert_eq!(
            event_line(&adjusted(None, false)),
            "Porta ajustada: carvalho com barra, Absorção 9, Vida 45, trancada, com chave."
        );
        assert_eq!(
            event_line(&adjusted(Some(12), false)),
            "Porta ajustada: carvalho com barra, Absorção 9, Vida 12 de 45, trancada, com chave."
        );
        assert_eq!(
            event_line(&adjusted(Some(0), true)),
            "Porta ajustada: carvalho com barra, Absorção 9, quebrada, revelada aos jogadores."
        );
        // a tranca, quem a forçou e o golpe
        let more = TickMore {
            locks: vec![(1, true, true), (4, false, true)],
            forced: vec![(4, 1)],
            ..TickMore::default()
        };
        let turned = tick(more);
        assert_eq!(
            door_lines(&turned),
            [
                "Porta trancada, e o grupo sabe.",
                "Janela destrancada, e o grupo ainda a tem por trancada."
            ]
        );
        assert!(doors_changed(&turned));
        let notices = door_notices(&turned);
        assert_eq!(notices.len(), 1);
        assert_eq!(notices[0].1, 4);
        let tried = EventKind::Door {
            wall: 1,
            state: shut,
            revealed: false,
            told: Some(true),
        };
        assert_eq!(
            event_line(&tried),
            "Porta trancada: não abriu, e o grupo sabe que ela está trancada."
        );
        let struck = |state, hurt| EventKind::DoorStruck {
            piece: 4,
            wall: 1,
            blow: DoorBlow {
                damage: 14,
                bonus: 3,
                weapon: Weapon::Axe,
            },
            state,
            revealed: false,
            hurt,
            told: None,
        };
        let hurt = |left| Some(Hurt { left, max: 25 });
        for (k, says) in [
            (struck(shut, None), "não a feriu"),
            (struck(shut, hurt(9)), "Vida 9 de 25"),
            (struck(open, hurt(0)), "ela se quebrou e ficou aberta"),
        ] {
            assert_eq!(
                event_line(&k),
                format!("A peça 4 golpeou a porta com machado, dano 14 mais 3 de bônus: {says}.")
            );
            assert!(doors_changed(&k));
        }
        // sem bônus, ela não fala dele; e cada arma tem o seu nome
        for (weapon, name) in [
            (Weapon::Axe, "machado"),
            (Weapon::Impact, "arma de impacto"),
            (Weapon::Other, "outra arma"),
            (Weapon::Projectile, "projétil"),
        ] {
            let mut k = struck(shut, hurt(9));
            if let EventKind::DoorStruck { blow, .. } = &mut k {
                *blow = DoorBlow {
                    damage: 20,
                    bonus: 0,
                    weapon,
                };
            }
            let says = format!("A peça 4 golpeou a porta com {name}, dano 20: Vida 9 de 25.");
            assert_eq!(event_line(&k), says);
        }
    }

    #[test]
    fn the_door_under_the_pointer_says_what_the_click_does() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        let door = |open, reveal| t.tell(&door_intent(None, 1, Some(open), reveal), None);
        assert_eq!(
            door(false, false),
            ("Clique para abrir a porta".to_owned(), true)
        );
        // a porta 2 é a secreta, aberta no passo 1
        assert_eq!(
            t.tell(&door_intent(None, 2, Some(true), false), None),
            ("Clique para fechar a porta".to_owned(), true)
        );
        assert_eq!(
            t.tell(&door_intent(None, 2, Some(true), true), None),
            ("Clique para revelar a porta aos jogadores".to_owned(), true)
        );
        // a janela, que o Mestre abre e fecha do mesmo jeito
        let window = |open| t.tell(&door_intent(None, 4, Some(open), false), None).0;
        assert_eq!(
            [window(false), window(true)],
            [
                "Clique para abrir a janela: deixa ver e, pelo menu, passar",
                "Já está fechada"
            ]
        );
        let ask = door_intent(Some(1), 4, Some(false), false);
        assert_eq!(
            t.tell(&ask, None),
            ("A peça não alcança a janela".to_owned(), false)
        );
        let why = Refusal::Reach.to_string();
        let sent = intent_text(&ask).unwrap();
        assert_eq!(
            t.refused(&sent, &why),
            "Recusado: a peça não alcança a janela."
        );
        // a peça longe: a frase do motor
        let (far, ok) = t.tell(&door_intent(Some(1), 1, Some(false), false), None);
        assert!(!ok && far.contains("alcança"), "{far}");
    }
}
