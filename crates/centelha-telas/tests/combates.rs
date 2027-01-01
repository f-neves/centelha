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

use centelha_supabase::{
    CombatMap, CombatsApi, DrawingError, DrawingFault, DrawingSaved, DrawingsApi, NotOpened,
    Remote, SharedCombat, SharedCombatsApi, Shown, TableCombat, TableDrawing, WholeDrawing,
};
use centelha_telas::UNREACHABLE_TEXT;
use centelha_telas::combates::mine::{self, Check, Mine};
use centelha_telas::combates::{
    Act, Page, Turn, act, create, list_html, shared_html, show, show_shared,
};
use centelha_telas::mapas::combat_map;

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
        shown: None,
    }
}

fn shown(c: TableCombat, name: &str) -> TableCombat {
    TableCombat {
        shown: Some(Shown {
            name: name.to_owned(),
        }),
        ..c
    }
}

type Read = Remote<Result<Vec<TableCombat>, String>>;

/// O banco de mentira: a lista de agora, o que cada leitura e cada gravação responde (na falta, dá certo), e o que se pediu.
#[derive(Default)]
struct Bank {
    rows: RefCell<Vec<TableCombat>>,
    reads: RefCell<VecDeque<Read>>,
    writes: RefCell<VecDeque<Remote<Result<(), String>>>>,
    opens: RefCell<VecDeque<Remote<Result<String, NotOpened>>>>,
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

    async fn new_combat(
        &self,
        table_id: &str,
        name: &str,
        text: &str,
    ) -> Remote<Result<String, NotOpened>> {
        self.asked
            .borrow_mut()
            .push(format!("abre {table_id} {name} {text}"));
        if let Some(r) = self.opens.borrow_mut().pop_front() {
            return r;
        }
        let new = combat("novo", name, false, true);
        self.rows.borrow_mut().insert(0, new);
        Remote::Ready(Ok("novo".to_owned()))
    }

    async fn show_combat(&self, combat_id: &str, name: Option<&str>) -> Remote<Result<(), String>> {
        self.asked
            .borrow_mut()
            .push(format!("{combat_id} mostra {name:?}"));
        if let Some(r) = self.writes.borrow_mut().pop_front() {
            return r;
        }
        for c in self
            .rows
            .borrow_mut()
            .iter_mut()
            .filter(|c| c.id == combat_id)
        {
            c.shown = name.map(|n| Shown { name: n.to_owned() });
        }
        Remote::Ready(Ok(()))
    }
}

const MAP: &str = r#"{"version":4,"nome":"Sala <b>","largura":10}"#;

/// A página de mentira.
#[derive(Default)]
struct Fake {
    html: RefCell<String>,
    said: RefCell<Vec<String>>,
    asked: RefCell<Vec<String>>,
    sure: bool,
    unfolded: bool,
    /// O que a pessoa escreve na pergunta com campo (nada, desiste).
    types: Option<String>,
    prompts: RefCell<Vec<(String, String)>>,
    copies: bool,
    copied: RefCell<Vec<String>>,
    focus: RefCell<Vec<(String, Act)>>,
    went: RefCell<Vec<String>>,
    /// O arquivo do mapa, e o que se pediu e focou.
    map: Option<&'static str>,
    fetched: RefCell<Vec<String>>,
    links: RefCell<Vec<String>>,
    /// O pacote dos mapas não chega.
    no_package: bool,
}

impl Check for Fake {
    async fn combat_map(&self, text: &str) -> Option<Result<String, String>> {
        (!self.no_package).then(|| combat_map(text))
    }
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
    async fn ask(&self, _: &str, message: &str, _: &str, value: &str, _: &str) -> Option<String> {
        self.prompts
            .borrow_mut()
            .push((message.to_owned(), value.to_owned()));
        self.types.clone()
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
    fn focus_link(&self, combat: &str) {
        self.links.borrow_mut().push(combat.to_owned());
    }
    async fn map_text(&self, url: &str) -> Option<String> {
        self.fetched.borrow_mut().push(url.to_owned());
        self.map.map(str::to_owned)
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
        assert!(!other.contains("mostrar\"") && !other.contains("tirar\""));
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
    assert_eq!(last(&page), UNREACHABLE_TEXT);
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
    assert!(says.ends_with(UNREACHABLE_TEXT));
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

/// Mostrar e tirar da lista também releem depois da recusa: outro aparelho encerrou o combate, por exemplo.
#[test]
fn showing_a_combat_that_changed_reads_the_list_again() {
    let a = combat("a", "Ponte", false, true);
    for what in [Act::Show, Act::Unshow] {
        let b = bank(&[combat("a", "Ponte", true, true)]);
        let why = "Este combate está encerrado: reabra-o antes de mostrar.";
        b.writes
            .borrow_mut()
            .push_back(Remote::Ready(Err(why.to_owned())));
        let page = Fake {
            types: Some("A travessia".to_owned()),
            ..Fake::default()
        };
        let rows = press(&page, &b, &a, what).unwrap();
        assert!(rows[0].ended.is_some());
        assert!(!row(&page.html.borrow(), "a").contains("encerrar\""));
        assert_eq!(last(&page), why);
        assert_eq!(*page.focus.borrow(), [("a".to_owned(), Act::Reopen)]);
    }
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
    for a in [Act::Copy, Act::End, Act::Reopen, Act::Show, Act::Unshow] {
        assert_eq!(Act::read(a.name()), Some(a));
    }
    assert_eq!(Act::read("apagar"), None);
}

#[test]
fn each_state_offers_only_what_the_bank_takes() {
    let of = |c: TableCombat| list_html(&[c], &|d| d.to_owned(), BASE, false);
    let open = of(combat("a", "Ponte", false, true));
    assert!(
        open.contains(">Mostrar aos jogadores<")
            && !open.contains("tirar")
            && !open.contains("veem como")
    );
    let seen = of(shown(combat("a", "Ponte", false, true), "A <travessia>"));
    assert!(seen.contains(">Trocar o nome<") && seen.contains("data-ato=\"tirar\""));
    assert!(seen.contains("os jogadores veem como <b>A &lt;travessia&gt;</b>"));
    // encerrado, só sai da lista
    let ended = of(shown(combat("a", "Ponte", true, true), "x"));
    assert!(!ended.contains("data-ato=\"mostrar\"") && ended.contains("data-ato=\"tirar\""));
    let hidden = of(combat("a", "Ponte", true, true));
    assert!(!hidden.contains("data-ato=\"mostrar\"") && !hidden.contains("data-ato=\"tirar\""));
}

/// Dar o nome mostra o combate: a pergunta diz isso antes, e desistir não grava nada.
#[test]
fn showing_warns_before_it_reveals() {
    let a = combat("a", "Ponte", false, true);
    let b = bank(std::slice::from_ref(&a));
    let no = Fake::default();
    assert!(press(&no, &b, &a, Act::Show).is_none());
    let (message, value) = no.prompts.borrow()[0].clone();
    assert!(
        message.contains("O grupo inteiro passa a ver este combate"),
        "{message}"
    );
    assert_eq!(
        value, "",
        "o nome do mapa não vai sugerido: ele pode entregar algo"
    );
    assert!(b.asked.borrow().is_empty() && no.said.borrow().is_empty());

    let page = Fake {
        types: Some("  A travessia ".to_owned()),
        ..Fake::default()
    };
    let rows = press(&page, &b, &a, Act::Show).unwrap();
    assert_eq!(
        *b.asked.borrow(),
        ["a mostra Some(\"A travessia\")", "lista m1"]
    );
    assert_eq!(last(&page), "Os jogadores veem o combate como A travessia.");
    assert_eq!(page.focus.borrow()[0], ("a".to_owned(), Act::Show));
    // trocar o nome parte do que está lá, e não promete revelar de novo
    press(&page, &b, &rows[0], Act::Show).unwrap();
    let (message, value) = page.prompts.borrow()[1].clone();
    assert!(message.contains("já vê") && value == "A travessia");

    let rows = press(&page, &b, &rows[0], Act::Unshow).unwrap();
    assert!(rows[0].shown.is_none());
    assert_eq!(b.asked.borrow()[4], "a mostra None");
    assert!(
        last(&page).contains("saiu da lista")
            && last(&page).contains("Quem tem o link ainda o abre")
    );
}

#[test]
fn a_name_that_does_not_fit_is_not_sent() {
    let a = combat("a", "Ponte", false, true);
    for bad in ["", "   ", "a\nb", &"é".repeat(81)] {
        let b = bank(std::slice::from_ref(&a));
        let page = Fake {
            types: Some(bad.to_owned()),
            ..Fake::default()
        };
        assert!(press(&page, &b, &a, Act::Show).is_none());
        assert!(b.asked.borrow().is_empty(), "{bad:?}");
        assert!(last(&page).starts_with("O nome tem de ter"));
    }
    let b = bank(std::slice::from_ref(&a));
    let page = Fake {
        types: Some("é".repeat(80)),
        ..Fake::default()
    };
    assert!(press(&page, &b, &a, Act::Show).is_some());
}

#[test]
fn an_ended_combat_leaves_the_list_and_the_focus_stays_near() {
    let a = shown(combat("a", "Ponte", true, true), "x");
    let b = bank(std::slice::from_ref(&a));
    let page = Fake::default();
    press(&page, &b, &a, Act::Unshow).unwrap();
    assert_eq!(*page.focus.borrow(), [("a".to_owned(), Act::Reopen)]);
    assert!(
        page.html
            .borrow()
            .contains("<details class=\"cb-fim\" open>")
    );
}

type Seen = Remote<Result<Vec<SharedCombat>, String>>;

struct Group(RefCell<VecDeque<Seen>>);

impl SharedCombatsApi for Group {
    async fn shared_combats(&self, _: &str) -> Seen {
        self.0.borrow_mut().pop_front().unwrap()
    }
}

#[test]
fn the_group_sees_only_the_name_the_master_gave() {
    let one = |id: &str, name: &str, ended| SharedCombat {
        id: id.to_owned(),
        name: name.to_owned(),
        since: "s".to_owned(),
        ended,
    };
    let html = shared_html(
        &[one("a", "A <b>ponte", false), one("b", "Torre", true)],
        &|d| d.to_owned(),
        BASE,
    );
    assert!(
        html.contains("href=\"/centelha/mesa/jogador/?id=a\"") && !html.contains("mesa/combate")
    );
    assert!(html.contains("A &lt;b&gt;ponte") && !html.contains("data-ato"));
    assert!(!row(&html, "a").contains("encerrado") && row(&html, "b").contains("encerrado"));
    // o leitor de tela ouve a data e o estado: dois combates podem ter o mesmo nome
    assert!(row(&html, "a").contains("aria-label=\"Abrir: A &lt;b&gt;ponte, desde s\""));
    assert!(row(&html, "b").contains("aria-label=\"Abrir: Torre, desde s, encerrado\""));
    assert!(shared_html(&[], &|d| d.to_owned(), BASE).contains("ainda não mostrou"));

    let g = Group(RefCell::new(VecDeque::from([
        Remote::Ready(Ok(vec![one("a", "Ponte", false)])),
        Remote::Ready(Err("<i>caiu".to_owned())),
        Remote::NoSession,
    ])));
    let page = Fake::default();
    let read = || block_on(show_shared(&page, &g, BASE, "m1", None));
    assert!(read().is_some_and(|rows| rows.len() == 1));
    assert!(page.html.borrow().contains("Ponte"));
    assert!(read().is_none());
    assert_eq!(*page.html.borrow(), "<p class=\"erro\">&lt;i&gt;caiu</p>");
    read();
    assert_eq!(page.went.borrow().len(), 1);
}

#[test]
fn coming_back_to_the_page_reads_the_list_again_without_losing_it() {
    let one = |name: &str| {
        vec![SharedCombat {
            id: "a".to_owned(),
            name: name.to_owned(),
            since: "s".to_owned(),
            ended: false,
        }]
    };
    let g = Group(RefCell::new(VecDeque::from([
        Remote::Ready(Ok(one("Ponte"))),
        Remote::Ready(Err("caiu".to_owned())),
        Remote::Unreachable,
        Remote::NoSession,
        Remote::Ready(Ok(one("Torre"))),
    ])));
    let page = Fake::default();
    "na tela".clone_into(&mut page.html.borrow_mut());
    let mut shown = Some(one("Ponte"));
    // sem novidade, sem resposta ou sem sessão: nem a lista nem a página mudam
    for _ in 0..4 {
        shown = block_on(show_shared(&page, &g, BASE, "m1", shown));
        assert_eq!(shown, Some(one("Ponte")));
        assert_eq!(*page.html.borrow(), "na tela");
    }
    assert!(page.went.borrow().is_empty());
    shown = block_on(show_shared(&page, &g, BASE, "m1", shown));
    assert_eq!(shown, Some(one("Torre")));
    assert!(page.html.borrow().contains("Torre"));
}

fn open(page: &Fake, bank: &Bank) -> Option<Vec<TableCombat>> {
    block_on(create(page, bank, BASE, "m1", "sala"))
}

#[test]
fn a_new_combat_opens_on_the_ready_map() {
    let page = Fake {
        map: Some(MAP),
        ..Fake::default()
    };
    let bank = bank(&[combat("a", "Ponte", false, true)]);
    let rows = open(&page, &bank).unwrap();
    assert_eq!(
        *page.fetched.borrow(),
        ["/centelha/assets/grid/mapas/sala.json"]
    );
    // o texto do arquivo vai como veio, e a lista se lê uma vez
    assert_eq!(
        *bank.asked.borrow(),
        [format!("abre m1 Sala <b> {MAP}"), "lista m1".to_owned()]
    );
    assert_eq!((rows.len(), rows[0].id.as_str()), (2, "novo"));
    assert_eq!(
        last(&page),
        "Combate aberto: Sala <b>. Os jogadores ainda não o veem na lista deles."
    );
    assert_eq!(*page.links.borrow(), ["novo"]);
}

#[test]
fn a_combat_that_does_not_open_says_why() {
    // o arquivo que não chega, ou que chega torto (a página de erro do site), não pede nada ao banco
    for map in [None, Some("<html>")] {
        let page = Fake {
            map,
            ..Fake::default()
        };
        let bank = bank(&[]);
        assert!(open(&page, &bank).is_none());
        assert!(last(&page).contains("nada foi aberto"), "{}", last(&page));
        assert!(bank.asked.borrow().is_empty());
    }
    let refused = |answer: Remote<Result<String, NotOpened>>| {
        let page = Fake {
            map: Some(MAP),
            ..Fake::default()
        };
        let bank = bank(&[]);
        bank.opens.borrow_mut().push_back(answer);
        let rows = open(&page, &bank);
        (page, bank, rows)
    };
    let no = |maybe| {
        Remote::Ready(Err(NotOpened {
            text: "Porque não.".to_owned(),
            maybe,
        }))
    };
    // a recusa e a dúvida releem a lista, e a fala fica
    for maybe in [false, true] {
        let (page, bank, rows) = refused(no(maybe));
        assert_eq!(
            (last(&page).as_str(), bank.asked.borrow().len()),
            ("Porque não.", 2)
        );
        assert!(rows.is_some() && page.links.borrow().is_empty());
    }
    // a leitura que falha depois: aberto ou em dúvida, a fala diz que a lista ficou velha; recusado, nada mudou nela
    let stale = |answer: Option<Remote<Result<String, NotOpened>>>| {
        let page = Fake {
            map: Some(MAP),
            ..Fake::default()
        };
        let bank = bank(&[]);
        bank.opens.borrow_mut().extend(answer);
        bank.reads
            .borrow_mut()
            .push_back(Remote::Ready(Err("Caiu.".to_owned())));
        assert!(open(&page, &bank).is_none() && page.links.borrow().is_empty());
        last(&page)
    };
    let said = stale(None);
    assert!(
        said.starts_with("Combate aberto: ") && said.ends_with(" A lista não se atualizou. Caiu.")
    );
    assert_eq!(
        stale(Some(no(true))),
        "Porque não. A lista não se atualizou. Caiu."
    );
    assert_eq!(stale(Some(no(false))), "Porque não.");
    // sem sessão, vai para a entrada
    let (page, _, rows) = refused(Remote::NoSession);
    assert!(rows.is_none() && page.went.borrow().len() == 1);
}

type Drawings = Remote<Result<Vec<TableDrawing>, DrawingError>>;

/// Os desenhos de mentira: a linha e o texto (sem ele, não chega), e o combate no mesmo banco dos outros.
struct Maps {
    bank: Bank,
    list: RefCell<Option<Drawings>>,
    rows: RefCell<Vec<(TableDrawing, Option<&'static str>)>>,
}

const EMPTY: &str = r#"{"desenho":1,"largura":2000,"altura":1500,"regioes":[],"muros":[],"beiras":[],"objetos":[]}"#;
/// A porta no muro curto demais para ela.
const BROKEN: &str = r#"{"desenho":1,"largura":2000,"altura":1500,"regioes":[],"muros":[{"de":[100,100],"ate":[300,100],"espessura":20,"tapa":true,"aberturas":[{"em":150,"largura":100,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos","material":"tabuas","trancada":false,"chave":false}]}],"beiras":[],"objetos":[]}"#;
const NEWER: &str = r#"{"desenho":2,"largura":2000,"altura":1500,"regioes":[],"muros":[],"beiras":[],"objetos":[]}"#;

fn drawing(id: &str, name: &str, version: i64) -> TableDrawing {
    TableDrawing {
        id: id.to_owned(),
        name: name.to_owned(),
        version,
        created: "c".to_owned(),
        changed: "m".to_owned(),
        size: 90,
    }
}

fn maps(rows: &[(&str, &str, i64, Option<&'static str>)]) -> Maps {
    let rows = rows.iter().map(|(id, n, v, t)| (drawing(id, n, *v), *t));
    Maps {
        bank: Bank::default(),
        list: RefCell::default(),
        rows: RefCell::new(rows.collect()),
    }
}

impl Maps {
    /// O que se pediu desde a última vez.
    fn asked(&self) -> Vec<String> {
        self.bank.asked.take()
    }
}

impl DrawingsApi for Maps {
    async fn drawings(&self, _: &str) -> Drawings {
        let answer = self.list.borrow_mut().take();
        let rows = || self.rows.borrow().iter().map(|(d, _)| d.clone()).collect();
        answer.unwrap_or_else(|| Remote::Ready(Ok(rows())))
    }
    async fn drawing(&self, id: &str) -> Remote<Result<WholeDrawing, DrawingError>> {
        self.bank.asked.borrow_mut().push(format!("lê {id}"));
        let rows = self.rows.borrow();
        let gone = DrawingError::new(DrawingFault::Gone, "Este mapa não existe mais.");
        match rows.iter().find(|(d, _)| d.id == id) {
            None => Remote::Ready(Err(gone)),
            Some((_, Some("some"))) => Remote::Ready(Err(gone)),
            Some((_, None)) => Remote::Unreachable,
            Some((d, Some(text))) => Remote::Ready(Ok(WholeDrawing {
                row: d.clone(),
                table_id: "m1".to_owned(),
                text: (*text).to_owned(),
            })),
        }
    }
    async fn new_drawn_combat(
        &self,
        t: &str,
        n: &str,
        x: &str,
    ) -> Remote<Result<String, NotOpened>> {
        self.bank.new_combat(t, n, x).await
    }
    async fn create_drawing(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) -> Remote<Result<TableDrawing, DrawingError>> {
        panic!("a escolha do mapa não pede isto")
    }
    async fn save_drawing(
        &self,
        _: &str,
        _: i64,
        _: &str,
    ) -> Remote<Result<DrawingSaved, DrawingError>> {
        panic!("a escolha do mapa não pede isto")
    }
    async fn rename_drawing(&self, _: &str, _: &str) -> Remote<Result<(), DrawingError>> {
        panic!("a escolha do mapa não pede isto")
    }
    async fn delete_drawing(&self, _: &str) -> Remote<Result<(), DrawingError>> {
        panic!("a escolha do mapa não pede isto")
    }
}

impl CombatsApi for Maps {
    async fn combats(&self, t: &str) -> Read {
        self.bank.combats(t).await
    }
    async fn end_combat(&self, _: &str, _: bool) -> Remote<Result<(), String>> {
        panic!("a escolha do mapa não pede isto")
    }
    async fn new_combat(&self, _: &str, _: &str, _: &str) -> Remote<Result<String, NotOpened>> {
        panic!("a escolha do mapa não pede isto")
    }
    async fn show_combat(&self, _: &str, _: Option<&str>) -> Remote<Result<(), String>> {
        panic!("a escolha do mapa não pede isto")
    }
}

fn names(m: &Mine) -> Vec<&str> {
    m.fit.iter().map(|d| d.name.as_str()).collect()
}

#[test]
fn only_the_maps_that_serve_are_offered() {
    let bank = maps(&[
        ("a", "Cripta <b>", 3, Some(EMPTY)),
        ("b", "Quebrado", 1, Some(BROKEN)),
        ("c", "Do futuro", 1, Some(NEWER)),
        ("d", "Apagado agora", 1, Some("some")),
        ("e", "Torre", 1, Some(EMPTY)),
    ]);
    let (mine, kept) = block_on(mine::read(&Fake::default(), &bank, "m1", ""));
    assert_eq!(names(&mine), ["Cripta <b>", "Torre"]);
    assert!(mine.link);
    assert_eq!(
        mine.note,
        "2 mapas seus ainda não servem para um combate e não estão na lista. Veja em Meus mapas."
    );
    let html = mine::options_html(&mine.fit);
    assert!(
        html.starts_with("<option value=\"meu:a\">Cripta &lt;b&gt;</option>"),
        "{html}"
    );
    assert_eq!(mine::read_choice("meu:a"), Some("a"));
    assert_eq!(mine::read_choice("taverna"), None);
    // o que passou não se lê de novo; o que não passou, sim
    let kept = kept.unwrap();
    assert_eq!(kept, "a:3 e:1");
    bank.asked();
    let (again, same) = block_on(mine::read(&Fake::default(), &bank, "m1", &kept));
    assert_eq!(
        (bank.asked(), again),
        (
            vec!["lê b".to_owned(), "lê c".to_owned(), "lê d".to_owned()],
            mine
        )
    );
    assert_eq!(same.unwrap(), kept);
    // a versão nova se confere, e a que tem erro sai da lista e da anotação
    bank.rows.borrow_mut()[0] = (drawing("a", "Cripta", 4), Some(BROKEN));
    bank.rows.borrow_mut().truncate(1);
    let (mine, kept) = block_on(mine::read(&Fake::default(), &bank, "m1", &kept));
    assert!(mine.fit.is_empty() && mine.note.starts_with("Um mapa seu ainda não serve"));
    assert_eq!(kept.unwrap(), "");
}

#[test]
fn without_the_maps_the_choice_stays_as_it_was() {
    // sem a tabela no banco, ou para quem não é o Mestre: nem o link
    let bank = maps(&[("a", "Cripta", 1, Some(EMPTY))]);
    for fault in [DrawingFault::NotYet, DrawingFault::NotMaster] {
        *bank.list.borrow_mut() = Some(Remote::Ready(Err(DrawingError::new(fault, "x"))));
        assert_eq!(
            block_on(mine::read(&Fake::default(), &bank, "m1", "a:1")),
            (Mine::default(), None)
        );
    }
    *bank.list.borrow_mut() = Some(Remote::NoSession);
    assert_eq!(
        block_on(mine::read(&Fake::default(), &bank, "m1", "a:1")),
        (Mine::default(), None)
    );
    // a rede: o link fica, a frase diz, e a anotação não se perde
    let down = DrawingError::new(DrawingFault::Unsure, "x");
    for answer in [Remote::Unreachable, Remote::Ready(Err(down))] {
        *bank.list.borrow_mut() = Some(answer);
        let (mine, kept) = block_on(mine::read(&Fake::default(), &bank, "m1", "a:1"));
        assert!(mine.link && mine.fit.is_empty() && kept.is_none());
        assert!(mine.note.starts_with("Seus mapas não chegaram."));
    }
    // um que não chegou, e nenhum mapa
    let bank = maps(&[("a", "Cripta", 1, None)]);
    let (mine, _) = block_on(mine::read(&Fake::default(), &bank, "m1", ""));
    assert!(mine.fit.is_empty() && mine.note.starts_with("Um mapa seu não chegou."));
    let (mine, _) = block_on(mine::read(&Fake::default(), &maps(&[]), "m1", ""));
    assert!(mine.link && mine.fit.is_empty() && mine.note.is_empty());
}

#[test]
fn a_combat_opens_on_a_map_of_the_master() {
    let fight = |bank: &Maps, id: &str| {
        let page = Fake::default();
        let rows = block_on(mine::fight(&page, bank, BASE, "m1", id));
        (page, rows)
    };
    let bank = maps(&[
        ("a", "Cripta", 3, Some(EMPTY)),
        ("b", "Quebrado", 1, Some(BROKEN)),
        ("c", "Longe", 1, None),
    ]);
    let (page, rows) = fight(&bank, "a");
    assert_eq!(rows.unwrap().len(), 1);
    assert!(last(&page).starts_with("Combate aberto: Cripta."));
    assert_eq!(*page.links.borrow(), ["novo"]);
    // o nome vai à parte: o texto, que o jogador recebe, não o traz
    let asked = bank.asked();
    assert_eq!(
        (asked.len(), asked[0].as_str(), asked[2].as_str()),
        (3, "lê a", "lista m1")
    );
    let text = asked[1].strip_prefix("abre m1 Cripta ").unwrap();
    assert!(
        !text.contains("Cripta") && text.contains("\"nome\":\"Mapa da mesa\""),
        "{text}"
    );
    // o que mudou no meio, sumiu ou não chegou: a frase, e nada se abre
    for (id, why) in [
        (
            "x",
            "Este mapa foi apagado, e nada foi aberto. Escolha outro.",
        ),
        ("b", "Este mapa ainda não serve para um combate."),
        ("c", UNREACHABLE_TEXT),
    ] {
        let (page, rows) = fight(&bank, id);
        assert!(
            rows.is_none() && last(&page).starts_with(why),
            "{}",
            last(&page)
        );
        assert_eq!(bank.asked(), [format!("lê {id}")]);
    }
    // a recusa do servidor relê a lista, como no mapa pronto
    let no = NotOpened {
        text: "Porque não.".to_owned(),
        maybe: false,
    };
    bank.bank
        .opens
        .borrow_mut()
        .push_back(Remote::Ready(Err(no)));
    let (page, rows) = fight(&bank, "a");
    assert!(rows.is_some() && last(&page) == "Porque não.");
}

/// Sem o pacote dos mapas, os que já passaram seguem na lista, os outros nem se leem, e nada se abre.
#[test]
fn without_the_package_nothing_is_guessed() {
    let page = Fake {
        no_package: true,
        ..Fake::default()
    };
    let bank = maps(&[
        ("a", "Cripta", 1, Some(EMPTY)),
        ("b", "Torre", 2, Some(EMPTY)),
        ("c", "Ponte", 1, Some(EMPTY)),
    ]);
    let (mine, kept) = block_on(mine::read(&page, &bank, "m1", "b:2"));
    assert_eq!(
        (names(&mine), kept.as_deref()),
        (vec!["Torre"], Some("b:2"))
    );
    assert!(mine.note.starts_with("Alguns mapas seus não chegaram."));
    assert_eq!(bank.asked(), ["lê a"]);
    assert!(block_on(mine::fight(&page, &bank, BASE, "m1", "b")).is_none());
    assert_eq!(
        (last(&page).as_str(), bank.asked()),
        (UNREACHABLE_TEXT, vec!["lê b".to_owned()])
    );
}

/// A volta à lista do grupo: o par de avisos dá uma leitura, e a que chega no meio de outra fica para o fim, uma só.
#[test]
fn each_return_reads_the_shared_list_once() {
    let t = Turn::default();
    // sem ter saído, nada; a primeira leitura acaba
    assert!(!t.back() && !t.again());
    assert!(!t.back());
    for _ in 0..2 {
        t.left();
        assert!(t.back() && !t.back());
        // duas voltas no meio da leitura
        for _ in 0..2 {
            t.left();
            t.left();
            assert!(!t.back() && !t.back());
        }
        assert!(t.again() && !t.again());
    }
    // a volta no meio da segunda leitura também não se perde
    t.left();
    assert!(t.back());
    t.left();
    assert!(!t.back() && t.again());
    t.left();
    assert!(!t.back() && t.again() && !t.again());
}
