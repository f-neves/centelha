//! A anotação do Mestre na peça e o aviso do esbarrão (tarefa 143; CONTRACTS, "A anotação do Mestre"): um texto livre
//! por peça, que só o Mestre lê, e que volta como aviso quando a peça de um jogador esbarra nela. Nada disto é
//! evento: não entra no estado, no histórico nem no canal.

use centelha_grid::board::{Bump, Event, EventKind};

use super::{Row, Table, array_items, json_string, object_fields};

/// Quantas letras uma anotação leva (o teto do servidor).
pub const NOTE_MAX: usize = 2000;

/// O aviso de um esbarrão numa peça anotada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    /// O evento `esbarrou`.
    pub seq: u64,
    /// A peça anotada.
    pub piece: u32,
    /// A anotação.
    pub text: String,
}

/// Os eventos que chegaram de uma leitura, com os avisos deles (nada: a leitura dos avisos falhou).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    /// O texto de cada evento, em ordem.
    pub events: Vec<String>,
    pub notices: Option<Vec<Notice>>,
}

/// Lê uma lista de `{"seq","peca","texto"}`, com o `seq` dado como 0 onde ele não vem.
fn read_list(list: &str) -> Option<Vec<Notice>> {
    let mut out = Vec::new();
    for item in array_items(list)? {
        let mut n = Notice {
            seq: 0,
            piece: 0,
            text: String::new(),
        };
        let mut got = 0;
        for (name, v) in object_fields(&item)? {
            match name.as_str() {
                "seq" => n.seq = v.parse().ok()?,
                "peca" => {
                    n.piece = v.parse().ok()?;
                    got |= 1;
                }
                "texto" => {
                    n.text = json_string(&v)?;
                    got |= 2;
                }
                _ => {}
            }
        }
        if got != 3 {
            return None;
        }
        out.push(n);
    }
    Some(out)
}

/// Lê a lista `avisos`. Nada se ela veio `null` ou não se lê: os eventos valem do mesmo jeito, e a tela diz que não
/// leu os avisos.
pub fn read_notices(list: &str) -> Option<Vec<Notice>> {
    read_list(list).filter(|l| l.iter().all(|n| n.seq > 0))
}

/// Lê a resposta de `grid_anotacoes_do_mestre`: a peça e o texto de cada anotação (sem `seq`).
pub fn read_notes(list: &str) -> Option<Vec<Notice>> {
    read_list(list)
}

/// O contador de letras, e se o texto cabe.
pub fn count_text(text: &str) -> (String, bool) {
    let n = text.chars().count();
    (format!("{n} de {NOTE_MAX} letras"), n <= NOTE_MAX)
}

/// O primeiro esbarrão numa peça entre os eventos: só ele pode ter aviso.
fn first_bump(events: &[Event]) -> Option<u64> {
    events
        .iter()
        .find(|e| {
            matches!(
                e.kind,
                EventKind::Bumped {
                    into: Bump::Piece(_),
                    ..
                }
            )
        })
        .map(|e| e.seq)
}

/// O caderno do Mestre: as anotações gravadas, o que ele escreveu e ainda não gravou, os avisos já ditos e os que
/// falta ler.
#[derive(Debug, Clone, Default)]
pub struct Notebook {
    /// As gravadas; nada enquanto a leitura não deu certo (a tela não deixa escrever por cima do que não leu).
    saved: Option<Vec<Notice>>,
    drafts: Vec<Notice>,
    /// Os avisos que já chegaram, ditos ou calados por repetir o de antes.
    told: Vec<Notice>,
    /// O esbarrão mais velho cujo aviso não se leu.
    owed: Option<u64>,
}

fn put(list: &mut Vec<Notice>, piece: u32, text: Option<String>) {
    list.retain(|n| n.piece != piece);
    if let Some(text) = text {
        list.push(Notice {
            seq: 0,
            piece,
            text,
        });
    }
}

fn get(list: &[Notice], piece: u32) -> Option<&str> {
    list.iter()
        .find(|n| n.piece == piece)
        .map(|n| n.text.as_str())
}

impl Notebook {
    /// A leitura das anotações deu certo alguma vez.
    pub fn is_read(&self) -> bool {
        self.saved.is_some()
    }

    /// O que o servidor tem agora.
    pub fn read(&mut self, notes: Vec<Notice>) {
        self.saved = Some(notes);
    }

    /// A anotação gravada da peça (vazia sem nenhuma).
    pub fn saved(&self, piece: u32) -> &str {
        self.saved
            .as_deref()
            .and_then(|l| get(l, piece))
            .unwrap_or_default()
    }

    /// O texto do campo: o que o Mestre escreveu e não gravou, ou a anotação.
    pub fn text(&self, piece: u32) -> &str {
        get(&self.drafts, piece).unwrap_or_else(|| self.saved(piece))
    }

    /// O Mestre escreveu.
    pub fn write(&mut self, piece: u32, text: String) {
        let draft = (text != self.saved(piece)).then_some(text);
        put(&mut self.drafts, piece, draft);
    }

    /// O servidor gravou `text` (só espaço apaga). O que o Mestre escreveu depois de mandar continua no campo.
    pub fn wrote(&mut self, piece: u32, text: &str) {
        let keep = (!text.trim().is_empty()).then(|| text.to_owned());
        put(self.saved.get_or_insert_default(), piece, keep);
        if get(&self.drafts, piece) == Some(text) {
            put(&mut self.drafts, piece, None);
        }
    }

    /// Os eventos entraram na tela: a peça nova começa sem anotação, como no servidor.
    pub fn happened(&mut self, events: &[Event]) {
        for e in events {
            if let EventKind::Placed { piece, .. } = e.kind {
                if let Some(l) = &mut self.saved {
                    put(l, piece, None);
                }
                put(&mut self.drafts, piece, None);
            }
        }
    }

    /// Os avisos que chegaram com `events`: os que ainda não foram ditos. Sem a leitura deles, o primeiro esbarrão
    /// fica devendo, e a próxima conferência os pede de novo.
    pub fn notices(&mut self, events: &[Event], got: Option<Vec<Notice>>) -> Vec<Notice> {
        let Some(got) = got else {
            if let Some(b) = first_bump(events).filter(|&b| !self.has(b)) {
                self.owed = Some(self.owed.map_or(b, |o| o.min(b)));
            }
            return Vec::new();
        };
        if events.iter().any(|e| Some(e.seq) == self.owed) {
            self.owed = None;
        }
        let mut new = got;
        new.retain(|n| !self.has(n.seq));
        self.told.extend(new.iter().cloned());
        new
    }

    /// O aviso do esbarrão `seq` já chegou.
    fn has(&self, seq: u64) -> bool {
        self.told.iter().any(|n| n.seq == seq)
    }

    /// O aviso repete o do esbarrão `before`, o igual do Tick de antes: aquele já trazia a mesma anotação. A escrita
    /// ou mudada depois do primeiro contato se diz.
    pub fn repeats(&self, n: &Notice, before: Option<u64>) -> bool {
        let same = |t: &&Notice| t.piece == n.piece && t.text == n.text;
        let mut old = self.told.iter().filter(same);
        old.any(|t| Some(t.seq) == before)
    }

    /// Alguma peça da mesa tem anotação gravada e nenhum aviso entre os eventos `tick` e `end`. Enquanto as anotações não
    /// se leram, pode ter.
    fn untold(&self, t: &Table, tick: u64, end: u64) -> bool {
        let Some(saved) = &self.saved else {
            return true;
        };
        let told = |piece| {
            let mut told = self.told.iter();
            told.any(|n| n.piece == piece && (tick..end).contains(&n.seq))
        };
        let on_table = |piece| t.board().pieces().contains(piece);
        saved
            .iter()
            .any(|n| !n.text.trim().is_empty() && on_table(n.piece) && !told(n.piece))
    }

    /// Há avisos que não se leram.
    pub fn owes(&self) -> bool {
        self.owed.is_some()
    }

    /// De onde pedir os eventos: depois do último da tela, ou de antes do esbarrão cujo aviso falta.
    pub fn since(&self, known: u64) -> u64 {
        self.owed.map_or(known, |o| known.min(o.saturating_sub(1)))
    }
}

/// O que a linha dos esbarrões que não couberam no Tick diz a mais: o servidor só avisa dos que vieram, e um dos outros
/// pode ser numa peça anotada. Nada se toda peça anotada já teve aviso nesse Tick, ou se a linha é outra.
pub fn omitted_note(t: &Table, book: &Notebook, row: &Row) -> Option<&'static str> {
    let (_, e) = t.at(*row.seqs.first()?)?;
    let EventKind::BumpsOmitted { .. } = e.kind else {
        return None;
    };
    book.untold(t, t.tick_of(e.seq)?, e.seq)
        .then_some(" Pode haver anotação entre eles.")
}

/// O aviso no registro, e as duas peças para o destaque: a que esbarrou e a anotada.
pub fn notice_line(t: &Table, n: &Notice) -> Option<(String, [u32; 2])> {
    let who = t.log().iter().find_map(|e| match e.kind {
        EventKind::Bumped { piece, .. } if e.seq == n.seq => Some(piece),
        _ => None,
    })?;
    Some((
        format!(
            "Aviso: {} esbarrou {}{}: {}",
            t.who(who),
            t.on(n.piece),
            if t.hidden(n.piece) {
                " (peça escondida)"
            } else {
                ""
            },
            n.text
        ),
        [who, n.piece],
    ))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{log_through, map, uid};
    use super::super::*;
    use super::*;
    use centelha_grid::Point;
    use centelha_grid::board::wire;

    fn fake(n: usize) -> FakeServer {
        FakeServer::new(&map(), Mode::Pgr, &log_through(n)).unwrap()
    }

    fn notice(seq: u64, piece: u32, text: &str) -> Notice {
        Notice {
            seq,
            piece,
            text: text.to_owned(),
        }
    }

    fn reply(f: &FakeServer, i: &Intent, n: usize) -> (Vec<Event>, Option<Vec<Notice>>, String) {
        let raw = f.answer(&intent_text(i).unwrap(), &uid(n));
        match read_reply(&raw).unwrap() {
            Reply::Events {
                events, notices, ..
            } => (events, notices, raw),
            Reply::Refused { phrase, .. } => panic!("recusado: {phrase}"),
        }
    }

    #[test]
    fn the_notices_are_a_list_and_anything_else_is_not_read() {
        let list = r#"[{"seq": 31, "peca": 7, "texto": "ataca \"quem\"\n encostar"}, {"seq":32,"peca":8,"texto":"b"}]"#;
        assert_eq!(
            read_notices(list),
            Some(vec![
                notice(31, 7, "ataca \"quem\"\n encostar"),
                notice(32, 8, "b")
            ])
        );
        assert_eq!(read_notices("[]"), Some(Vec::new()));
        for bad in [
            "null",
            "{}",
            "[1]",
            r#"[{"seq":31,"peca":7}]"#,
            r#"[{"seq":31,"texto":"a"}]"#,
            r#"[{"peca":7,"texto":"a"}]"#,
            r#"[{"seq":31,"peca":-7,"texto":"a"}]"#,
            r#"[{"seq":31,"peca":7,"texto":null}]"#,
        ] {
            assert_eq!(read_notices(bad), None, "{bad}");
        }
        assert_eq!(
            read_notes(r#"[{"peca": 7, "texto": "a"}]"#),
            Some(vec![notice(0, 7, "a")])
        );
        assert_eq!(read_notes(r#"{"code":"P0002"}"#), None);
    }

    /// A resposta com `avisos: null` é uma resposta que vale; sem o campo, não há aviso.
    #[test]
    fn the_reply_with_null_notices_still_has_the_events() {
        let with = |tail: &str| {
            read_reply(&format!(
                r#"{{"eventos":[{{"v":1,"seq":11,"tipo":"desfeito","evento":10}}],"hash":"ab","seq":11{tail}}}"#
            ))
            .unwrap()
        };
        for (tail, want) in [
            ("", Some(Vec::new())),
            (r#","avisos":null"#, None),
            (r#","avisos":"x""#, None),
            (
                r#","avisos":[{"seq":11,"peca":7,"texto":"a"}]"#,
                Some(vec![notice(11, 7, "a")]),
            ),
        ] {
            let Reply::Events {
                events, notices, ..
            } = with(tail)
            else {
                panic!("{tail}")
            };
            assert_eq!((events.len(), notices), (1, want), "{tail}");
        }
    }

    #[test]
    fn the_count_goes_by_letters_like_the_server() {
        assert_eq!(count_text(""), ("0 de 2000 letras".to_owned(), true));
        assert_eq!(count_text("ação 🐉").0, "6 de 2000 letras");
        assert!(count_text(&"é".repeat(NOTE_MAX)).1);
        assert!(!count_text(&"é".repeat(NOTE_MAX + 1)).1);
    }

    #[test]
    fn the_draft_stays_until_it_is_saved_and_the_saved_text_is_what_the_server_has() {
        let mut b = Notebook::default();
        assert!(!b.is_read());
        assert_eq!((b.saved(7), b.text(7)), ("", ""));
        b.read(vec![notice(0, 7, "antiga")]);
        assert!(b.is_read());
        b.write(7, "nova".to_owned());
        b.write(8, "outra".to_owned());
        assert_eq!((b.saved(7), b.text(7)), ("antiga", "nova"));
        assert_eq!((b.saved(8), b.text(8)), ("", "outra"));
        // o Mestre escreveu mais enquanto a mesa gravava: o que ele escreveu fica no campo
        b.write(7, "nova e mais".to_owned());
        b.wrote(7, "nova");
        assert_eq!((b.saved(7), b.text(7)), ("nova", "nova e mais"));
        b.wrote(7, "nova e mais");
        assert_eq!((b.saved(7), b.text(7)), ("nova e mais", "nova e mais"));
        // voltar ao texto gravado não é rascunho: o que outra tela gravar aparece
        b.write(7, "x".to_owned());
        b.write(7, "nova e mais".to_owned());
        b.read(vec![notice(0, 7, "de outra tela")]);
        assert_eq!(b.text(7), "de outra tela");
        // só espaço apaga
        b.write(7, " \n ".to_owned());
        b.wrote(7, " \n ");
        assert_eq!((b.saved(7), b.text(7)), ("", ""));
    }

    #[test]
    fn the_new_piece_starts_without_a_note_and_the_removed_one_keeps_it() {
        let mut b = Notebook::default();
        b.read(vec![notice(0, 3, "a"), notice(0, 1, "b")]);
        b.write(3, "rascunho".to_owned());
        let t = Table::open(&map(), Mode::Pgr, &log_through(4)).unwrap();
        b.happened(&t.preview(&remove_intent(3)).unwrap());
        assert_eq!((b.saved(3), b.text(3)), ("a", "rascunho"));
        let placed = t.log().last().unwrap().clone();
        assert!(matches!(placed.kind, EventKind::Placed { piece: 3, .. }));
        b.happened(&[placed]);
        assert_eq!((b.saved(3), b.text(3), b.saved(1)), ("", "", "b"));
    }

    /// O aviso que chega pela resposta e pela conferência sai uma vez. O que não se leu fica devendo, e a próxima
    /// leitura parte de antes dele, sem perder o de um esbarrão seguinte.
    #[test]
    fn a_notice_is_told_once_and_the_unread_one_is_asked_again() {
        let t = Table::open(&map(), Mode::Pgr, &log_through(47)).unwrap();
        let events = |from: u64| -> Vec<Event> {
            t.log().iter().filter(|e| e.seq > from).cloned().collect()
        };
        let mut b = Notebook::default();
        let n = notice(31, 7, "a");
        assert_eq!(
            b.notices(&events(29), Some(vec![n.clone()])),
            vec![n.clone()]
        );
        assert!(b.notices(&events(29), Some(vec![n.clone()])).is_empty());
        // já dito: a leitura que falha não o cobra de novo
        assert!(b.notices(&events(29), None).is_empty());
        assert!(!b.owes());

        let mut b = Notebook::default();
        assert_eq!(b.since(31), 31);
        b.notices(&events(29), None);
        assert!(b.owes());
        assert_eq!((b.since(31), b.since(40), b.since(10)), (30, 30, 10));
        // uma falha mais velha puxa para trás; outra mais nova, não
        b.notices(&events(23), None);
        assert_eq!(b.since(31), 24);
        b.notices(&events(29), None);
        assert_eq!(b.since(31), 24);
        // uma leitura que não passa pelo esbarrão devido não quita a dívida
        b.notices(&events(29), Some(Vec::new()));
        assert!(b.owes());
        assert_eq!(b.notices(&events(24), Some(vec![n.clone()])), vec![n]);
        assert!(!b.owes());
        // sem esbarrão em peça, a falha não deve nada
        b.notices(&events(27)[..1], None);
        assert!(!b.owes());
        // nem o esbarrão numa porta: o servidor não avisa dele (num caderno novo, que ainda não disse nada)
        let mut b = Notebook::default();
        let mut door = events(30);
        for e in &mut door {
            if let EventKind::Bumped { into, .. } = &mut e.kind {
                *into = Bump::Wall(1);
            }
        }
        assert_eq!(door.len(), 1);
        b.notices(&door, None);
        assert!(!b.owes());
        assert_eq!(b.since(31), 31);
    }

    /// O passo 47 com a peça 7 anotada, no motor de verdade: um aviso. Com a peça 8 também escondida e anotada, rente
    /// ao caminho antes da 7, a peça 1 para na 8 (a folga de 1 cm do Tick) e o aviso é só o dela: a nota da 7 não avisa.
    #[test]
    fn the_fake_server_gives_one_notice_for_each_bump_in_a_noted_piece() {
        let f = fake(46);
        f.note(7, "ataca quem encostar").unwrap();
        f.note(3, "ninguém esbarra aqui").unwrap();
        let (events, notices, raw) = reply(&f, &close_tick_intent(), 1);
        assert_eq!(events.len(), 2);
        assert_eq!(notices, Some(vec![notice(31, 7, "ataca quem encostar")]));
        // o mesmo pedido de novo: os mesmos avisos, com o texto de agora
        f.note(7, "outra coisa").unwrap();
        let again = f.answer(&intent_text(&close_tick_intent()).unwrap(), &uid(1));
        assert_ne!(again, raw);
        assert!(again.contains("outra coisa"));

        let f = fake(46);
        let hidden = NewPiece {
            at: Point::new(350, 350).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: true,
        };
        reply(&f, &place_intent(8, &hidden).unwrap(), 1);
        f.note(7, "a \"sete\"").unwrap();
        f.note(8, "a oito").unwrap();
        let mut t = Table::open(&map(), Mode::Pgr, &log_through(46)).unwrap();
        t.take(&t.preview(&place_intent(8, &hidden).unwrap()).unwrap())
            .unwrap();
        let (events, notices, _) = reply(&f, &close_tick_intent(), 2);
        assert_eq!(events.len(), 2);
        let notices = notices.unwrap();
        assert_eq!(notices, vec![notice(33, 8, "a oito")]);
        assert_eq!(
            notice_line(&t, &notices[0]),
            None,
            "o evento ainda não entrou"
        );
        t.take_fresh(events).unwrap();
        assert_eq!(
            notice_line(&t, &notices[0]),
            Some((
                "Aviso: a peça 1 esbarrou na peça 8 (peça escondida): a oito".to_owned(),
                [1, 8]
            ))
        );
        // o esbarrão é consequência do Tick
        assert_eq!(t.link(33).unwrap().cause, 32);
    }

    #[test]
    fn the_fake_server_refuses_and_forgets_notes_like_the_function() {
        let f = fake(4);
        assert_eq!(
            f.note(3, &"a".repeat(NOTE_MAX + 1)).unwrap_err(),
            "a anotação tem de ter até 2.000 letras"
        );
        assert_eq!(
            f.note(3, "a\u{1}b").unwrap_err(),
            "a anotação não leva caractere de controle"
        );
        f.note(3, "linha\n\ttab \"aspas\"").unwrap();
        let list = |f: &FakeServer| {
            let mut p = f.aside(Aside::Notes);
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            match p.as_mut().poll(&mut cx) {
                std::task::Poll::Ready(v) => read_notes(&v.unwrap()).unwrap(),
                std::task::Poll::Pending => panic!("não respondeu na hora"),
            }
        };
        assert_eq!(list(&f), vec![notice(0, 3, "linha\n\ttab \"aspas\"")]);
        // a peça nova com o número da que saiu começa sem anotação
        reply(&f, &remove_intent(3), 1);
        assert_eq!(list(&f).len(), 1);
        let new = NewPiece {
            at: Point::new(700, 200).unwrap(),
            side: 1,
            owner: Owner::Master,
            hidden: false,
        };
        reply(&f, &place_intent(3, &new).unwrap(), 2);
        assert!(list(&f).is_empty());
        f.note(3, "a").unwrap();
        f.note(3, "  ").unwrap();
        assert!(list(&f).is_empty());
    }

    /// O canário: o texto da anotação não entra em nenhum evento, nem no lote e na vista que o motor filtra para os
    /// jogadores, e o esbarrou também não.
    #[test]
    fn the_note_never_reaches_what_the_players_receive() {
        const CANARY: &str = "canario-143-so-do-mestre";
        let f = fake(46);
        let key = "000102030405060708090a0b0c0d0e0f";
        let snapshot = |f: &FakeServer| f.state.borrow().table.board().encode().unwrap();
        let first = wire::view(&snapshot(&f), &map(), "jogadores", "", key);
        let view = object_fields(&first)
            .unwrap()
            .into_iter()
            .find(|(n, _)| n == "vista")
            .unwrap()
            .1;
        f.note(7, CANARY).unwrap();
        let (_, _, raw) = reply(&f, &close_tick_intent(), 1);
        assert!(raw.contains(CANARY), "o Mestre recebe o aviso");
        let s = f.state.borrow();
        let log = s.log.join(",");
        assert!(!log.contains(CANARY));
        assert!(!s.received.join(",").contains(CANARY));
        let events = format!("[{}]", s.log[s.log.len() - 2..].join(","));
        assert!(events.contains("esbarrou"));
        let sent = wire::filter(
            &view,
            &s.table.board().encode().unwrap(),
            &map(),
            "jogadores",
            &events,
            key,
        );
        assert!(sent.contains("lote"), "{sent}");
        for word in [CANARY, "esbarrou", "avisos"] {
            assert!(!sent.contains(word), "{word}: {sent}");
        }
    }

    /// O aviso que o Tick de antes já deu se cala; o da anotação escrita, ou mudada, depois do primeiro contato, não.
    #[test]
    fn a_notice_repeats_only_what_the_one_before_said() {
        let mut b = Notebook::default();
        assert!(!b.repeats(&notice(41, 7, "ataca"), Some(31)));
        for n in [notice(31, 7, "ataca"), notice(41, 7, "ataca")] {
            b.notices(&[], Some(vec![n]));
        }
        assert!(b.repeats(&notice(41, 7, "ataca"), Some(31)));
        // o calado também conta como o de antes do seguinte
        assert!(b.repeats(&notice(51, 7, "ataca"), Some(41)));
        assert!(!b.repeats(&notice(41, 7, "foge"), Some(31)));
        assert!(!b.repeats(&notice(41, 8, "ataca"), Some(31)));
        assert!(!b.repeats(&notice(41, 7, "ataca"), Some(30)));
        assert!(!b.repeats(&notice(41, 7, "ataca"), None));
    }
}
