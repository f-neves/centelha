//! Os combates da mesa no Escudo do mestre (tarefa 145, F6a): a lista, quem vê cada botão, a confirmação e cada resposta do
//! banco, com o cliente de verdade e respostas de mentira.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_supabase::{CombatMap, CombatsApi, Remote, TableCombat};
use centelha_telas::combates::{Act, Page, act, list_html, show};

const BASE: &str = "/centelha/";

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn combat(id: &str, map: &str, ended: bool, mine: bool) -> TableCombat {
    TableCombat {
        id: id.to_owned(),
        map: CombatMap {
            name: map.to_owned(),
        },
        created: "c".to_owned(),
        ended: ended.then(|| "e".to_owned()),
        mine,
    }
}

type Read = Remote<Result<Vec<TableCombat>, String>>;

/// O banco de mentira: a lista de agora, o que cada leitura e cada gravação responde (na falta, dá certo), e o que se pediu.
#[derive(Default)]
struct Bank {
    rows: RefCell<Vec<TableCombat>>,
    reads: RefCell<VecDeque<Read>>,
    writes: RefCell<VecDeque<Remote<Result<(), String>>>>,
    asked: RefCell<Vec<String>>,
}

impl CombatsApi for Bank {
    async fn combats(&self, table_id: &str) -> Read {
        self.asked.borrow_mut().push(format!("lista {table_id}"));
        let next = self.reads.borrow_mut().pop_front();
        next.unwrap_or_else(|| Remote::Ready(Ok(self.rows.borrow().clone())))
    }

    async fn end_combat(&self, combat_id: &str, end: bool) -> Remote<Result<(), String>> {
        self.asked.borrow_mut().push(format!("{combat_id} {end}"));
        if let Some(r) = self.writes.borrow_mut().pop_front() {
            return r;
        }
        for c in self
            .rows
            .borrow_mut()
            .iter_mut()
            .filter(|c| c.id == combat_id)
        {
            c.ended = end.then(|| "e".to_owned());
        }
        Remote::Ready(Ok(()))
    }
}

/// A página de mentira.
#[derive(Default)]
struct Fake {
    html: RefCell<String>,
    said: RefCell<Vec<String>>,
    asked: RefCell<Vec<String>>,
    sure: bool,
    unfolded: bool,
    copies: bool,
    copied: RefCell<Vec<String>>,
    focus: RefCell<Vec<(String, Act)>>,
    went: RefCell<Vec<String>>,
}

impl Page for Fake {
    fn html(&self, html: &str) {
        html.clone_into(&mut self.html.borrow_mut());
    }
    fn say(&self, text: &str) {
        self.said.borrow_mut().push(text.to_owned());
    }
    fn date(&self, iso: &str) -> String {
        format!("dia <{iso}>")
    }
    async fn confirm(&self, _: &str, message: &str, _: &str) -> bool {
        self.asked.borrow_mut().push(message.to_owned());
        self.sure
    }
    async fn copy(&self, text: &str) -> bool {
        self.copied.borrow_mut().push(text.to_owned());
        self.copies
    }
    fn ended_open(&self) -> bool {
        self.unfolded
    }
    fn focus(&self, combat: &str, act: Act) {
        self.focus.borrow_mut().push((combat.to_owned(), act));
    }
    fn origin(&self) -> String {
        "https://exemplo.test".to_owned()
    }
    fn replace(&self, url: &str) {
        self.went.borrow_mut().push(url.to_owned());
    }
    fn here(&self) -> String {
        "/centelha/mesa?id=m1".to_owned()
    }
}

fn bank(rows: &[TableCombat]) -> Bank {
    Bank {
        rows: RefCell::new(rows.to_vec()),
        ..Bank::default()
    }
}

fn press(page: &Fake, bank: &Bank, combat: &TableCombat, what: Act) -> Option<Vec<TableCombat>> {
    block_on(act(page, bank, BASE, "m1", combat, what))
}

fn last(page: &Fake) -> String {
    page.said.borrow().last().cloned().unwrap_or_default()
}

/// A linha de um combate, do `<li>` ao `</li>`.
fn row<'a>(html: &'a str, id: &str) -> &'a str {
    let at = html.find(&format!("data-combate=\"{id}\"")).unwrap();
    &html[at..at + html[at..].find("</li>").unwrap()]
}

#[test]
fn only_who_opened_the_combat_runs_it() {
    let rows = [
        combat("a", "Ponte", false, true),
        combat("b", "Sala", false, false),
        combat("c", "Torre", true, true),
        combat("d", "Poço", true, false),
    ];
    let html = list_html(&rows, &|d| d.to_owned(), BASE, false);
    let (a, b, c, d) = (
        row(&html, "a"),
        row(&html, "b"),
        row(&html, "c"),
        row(&html, "d"),
    );
    assert!(
        a.contains("href=\"/centelha/mesa/combate/?id=a\"") && a.contains("data-ato=\"encerrar\"")
    );
    assert!(!a.contains("reabrir") && !a.contains("outro Mestre"));
    assert!(c.contains("data-ato=\"reabrir\"") && !c.contains("data-ato=\"encerrar\""));
    for other in [b, d] {
        assert!(
            !other.contains("href=")
                && !other.contains("encerrar\"")
                && !other.contains("reabrir\"")
        );
        assert!(other.contains("conduzido por outro Mestre"));
    }
    // o link dos jogadores é de todos
    for r in [a, b, c, d] {
        assert!(r.contains("data-ato=\"link\""));
    }
}

#[test]
fn the_open_ones_come_first_and_the_ended_ones_are_folded() {
    let rows = [
        combat("c", "Torre", true, true),
        combat("a", "Ponte", false, true),
    ];
    let html = list_html(&rows, &|d| d.to_owned(), BASE, false);
    assert!(html.find("Ponte").unwrap() < html.find("<details").unwrap());
    assert!(html.contains("<details class=\"cb-fim\"><summary>Encerrados (1)</summary>"));
    assert!(html.find("<details").unwrap() < html.find("Torre").unwrap());
    assert!(
        list_html(&rows, &|d| d.to_owned(), BASE, true).contains("<details class=\"cb-fim\" open>")
    );
    let only_ended = list_html(&rows[..1], &|d| d.to_owned(), BASE, false);
    assert!(only_ended.contains("Nenhum combate aberto."));
    assert!(!list_html(&rows[1..], &|d| d.to_owned(), BASE, false).contains("<details"));
    assert!(list_html(&[], &|d| d.to_owned(), BASE, false).contains("ainda não tem combates"));
}

/// O nome do mapa é texto de alguém: nunca vira HTML, nem dentro de um atributo.
#[test]
fn the_map_name_is_always_text() {
    let evil = "<img src=x onerror=alert(1)>\"' x";
    let page = Fake::default();
    let b = bank(&[combat("a", evil, false, true)]);
    block_on(show(&page, &b, BASE, "m1", false, None)).unwrap();
    let html = page.html.borrow();
    assert!(
        !html.contains("<img") && !html.contains("alert(1)>\""),
        "{html}"
    );
    assert!(html.contains("&lt;img") && html.contains("dia &lt;c&gt;"));
}

#[test]
fn ending_asks_first_and_reopening_does_not() {
    let a = combat("a", "Ponte", false, true);
    let b = bank(std::slice::from_ref(&a));
    let no = Fake::default();
    assert!(press(&no, &b, &a, Act::End).is_none());
    assert_eq!(no.asked.borrow().len(), 1);
    assert!(
        no.asked.borrow()[0].contains("Ponte") && no.asked.borrow()[0].contains("Nada se apaga")
    );
    assert!(
        b.asked.borrow().is_empty() && no.said.borrow().is_empty(),
        "desistir não faz nada"
    );

    let yes = Fake {
        sure: true,
        ..Fake::default()
    };
    let rows = press(&yes, &b, &a, Act::End).unwrap();
    assert_eq!(*b.asked.borrow(), ["a true", "lista m1"]);
    assert!(rows[0].ended.is_some());
    assert_eq!(last(&yes), "Combate encerrado: Ponte.");
    // o encerrado foi para a parte recolhida: ela fica aberta, e o foco vai ao botão que o traz de volta
    assert!(
        yes.html
            .borrow()
            .contains("<details class=\"cb-fim\" open>")
    );
    assert_eq!(*yes.focus.borrow(), [("a".to_owned(), Act::Reopen)]);

    let rows = press(&yes, &b, &rows[0], Act::Reopen).unwrap();
    assert_eq!(yes.asked.borrow().len(), 1, "reabrir não pergunta");
    assert!(rows[0].ended.is_none());
    assert_eq!(last(&yes), "Combate reaberto: Ponte.");
    assert_eq!(yes.focus.borrow()[1], ("a".to_owned(), Act::End));
}

#[test]
fn a_refusal_says_why_and_keeps_the_list() {
    let a = combat("a", "Ponte", true, true);
    let b = bank(std::slice::from_ref(&a));
    let page = Fake::default();
    block_on(show(&page, &b, BASE, "m1", false, None)).unwrap();
    let before = page.html.borrow().clone();
    b.writes.borrow_mut().extend([
        Remote::Ready(Err("Esta mesa já tem 100 combates abertos.".to_owned())),
        Remote::Unreachable,
        Remote::NoSession,
    ]);
    let rows = press(&page, &b, &a, Act::Reopen).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(last(&page), "Esta mesa já tem 100 combates abertos.");
    assert_eq!(*page.focus.borrow(), [("a".to_owned(), Act::Reopen)]);
    b.asked.borrow_mut().clear();
    assert!(press(&page, &b, &a, Act::Reopen).is_none());
    assert_eq!(last(&page), centelha_telas::UNREACHABLE_TEXT);
    assert!(page.went.borrow().is_empty());
    assert!(press(&page, &b, &a, Act::Reopen).is_none());
    assert!(page.went.borrow()[0].starts_with("/centelha/entrar/?proximo="));
    assert_eq!(*page.html.borrow(), before);
    // o pedido que nem saiu não pede leitura
    assert_eq!(*b.asked.borrow(), ["a false", "a false"]);
    // encerrou, e a leitura seguinte caiu: a lista de antes fica, e a fala conta
    b.reads.borrow_mut().push_back(Remote::Unreachable);
    assert!(press(&page, &b, &a, Act::Reopen).is_none());
    assert_eq!(*page.html.borrow(), before);
    let says = last(&page);
    assert!(says.starts_with("Combate reaberto: Ponte. A lista não se atualizou. "));
    assert!(says.ends_with(centelha_telas::UNREACHABLE_TEXT));
}

/// A recusa quer dizer que a tela está velha: a lista se relê, os botões que não valem mais saem, e a fala da recusa fica.
#[test]
fn a_refusal_reads_the_list_again() {
    let (a, z) = (
        combat("a", "Ponte", false, true),
        combat("z", "Vau", false, true),
    );
    let gone = "Este combate não existe mais, ou não é você quem o conduz.";
    let refuse = |b: &Bank| {
        b.writes
            .borrow_mut()
            .push_back(Remote::Ready(Err(gone.to_owned())));
    };
    let page = Fake {
        sure: true,
        ..Fake::default()
    };
    // sumiu
    let b = bank(std::slice::from_ref(&z));
    refuse(&b);
    let rows = press(&page, &b, &a, Act::End).unwrap();
    assert_eq!(rows.len(), 1);
    assert!(!page.html.borrow().contains("data-combate=\"a\""));
    assert_eq!(last(&page), gone);
    assert!(page.focus.borrow().is_empty());
    // é de outro Mestre, ou já está encerrado
    for (now, focus) in [
        (combat("a", "Ponte", false, false), Act::Copy),
        (combat("a", "Ponte", true, true), Act::Reopen),
    ] {
        let b = bank(&[now, z.clone()]);
        refuse(&b);
        press(&page, &b, &a, Act::End).unwrap();
        assert!(!row(&page.html.borrow(), "a").contains("encerrar\""));
        assert_eq!(last(&page), gone);
        assert_eq!(page.focus.borrow().last(), Some(&("a".to_owned(), focus)));
    }
    // a leitura também falha: a lista de antes fica, com a frase da recusa
    let before = page.html.borrow().clone();
    let b = bank(std::slice::from_ref(&z));
    refuse(&b);
    b.reads.borrow_mut().push_back(Remote::Unreachable);
    assert!(press(&page, &b, &a, Act::End).is_none());
    assert_eq!(
        (last(&page), page.html.borrow().clone()),
        (gone.to_owned(), before)
    );
}

#[test]
fn the_ended_ones_stay_unfolded_after_a_button() {
    let rows = [
        combat("a", "Ponte", true, true),
        combat("c", "Torre", true, true),
    ];
    for unfolded in [true, false] {
        let b = bank(&rows);
        let page = Fake {
            unfolded,
            ..Fake::default()
        };
        press(&page, &b, &rows[0], Act::Reopen).unwrap();
        assert_eq!(page.html.borrow().contains("cb-fim\" open>"), unfolded);
    }
}

#[test]
fn the_first_reading_that_fails_shows_the_reason_in_the_place_of_the_list() {
    let b = Bank::default();
    b.reads.borrow_mut().extend([
        Remote::Ready(Err("<b>não</b>".to_owned())),
        Remote::NoSession,
    ]);
    let page = Fake::default();
    assert!(block_on(show(&page, &b, BASE, "m1", false, None)).is_none());
    assert_eq!(
        *page.html.borrow(),
        "<p class=\"erro\">&lt;b&gt;não&lt;/b&gt;</p>"
    );
    assert!(block_on(show(&page, &b, BASE, "m1", false, None)).is_none());
    assert_eq!(page.went.borrow().len(), 1);
}

#[test]
fn the_players_link_is_copied_or_shown() {
    let a = combat("a", "Ponte", false, false);
    let b = bank(std::slice::from_ref(&a));
    let link = "https://exemplo.test/centelha/mesa/jogador/?id=a";
    let page = Fake {
        copies: true,
        ..Fake::default()
    };
    assert!(press(&page, &b, &a, Act::Copy).is_none());
    assert_eq!(*page.copied.borrow(), [link]);
    assert_eq!(last(&page), "Link dos jogadores copiado: Ponte.");
    let page = Fake::default();
    press(&page, &b, &a, Act::Copy);
    assert!(last(&page).ends_with(link));
    assert!(b.asked.borrow().is_empty());
}

#[test]
fn the_buttons_are_read_back_by_name() {
    for a in [Act::Copy, Act::End, Act::Reopen] {
        assert_eq!(Act::read(a.name()), Some(a));
    }
    assert_eq!(Act::read("apagar"), None);
}
