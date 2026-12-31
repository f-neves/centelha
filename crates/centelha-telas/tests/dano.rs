//! A caixa da Vida de `personagem/` com uma página e uma API de mentira.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use centelha_grid::wounds::{Harm, WoundState, Wounds};
use centelha_supabase::{HarmApi, HarmRow, Remote};
use centelha_telas::UNREACHABLE_TEXT;
use centelha_telas::personagem::harm::{
    Gesture, HarmPage, TOO_MUCH_TEXT, Told, Tracker, Vitals, act, open, refresh, state_name, told,
};

fn run<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

fn marks(nonlethal: i32, lethal: i32, aggravated: i32) -> HarmRow {
    HarmRow {
        nonlethal,
        lethal,
        aggravated,
    }
}

struct FakePage {
    vitals: Cell<Option<Vitals>>,
    log: RefCell<Vec<String>>,
}

impl FakePage {
    fn new(max: i32) -> Self {
        Self {
            vitals: Cell::new(Some(Vitals {
                max,
                has_spark: true,
            })),
            log: RefCell::default(),
        }
    }
    fn last(&self) -> String {
        self.log.borrow().last().cloned().unwrap_or_default()
    }
}

impl HarmPage for FakePage {
    fn vitals(&self) -> Option<Vitals> {
        self.vitals.get()
    }
    fn tell(&self, told: Option<&Told>) {
        self.log
            .borrow_mut()
            .push(told.map_or_else(|| "some".to_owned(), |t| format!("{} {}", t.left, t.state)));
    }
    fn error(&self, text: &str) {
        self.log.borrow_mut().push(format!("erro {text}"));
    }
    fn replace(&self, url: &str) {
        self.log.borrow_mut().push(format!("troca {url}"));
    }
    fn here(&self) -> String {
        "/centelha/personagem/?id=p1".to_owned()
    }
}

type During = Box<dyn Fn()>;

/// O banco de mentira: guarda as marcas, e a próxima falha, se houver, sai no lugar da resposta.
#[derive(Default)]
struct FakeApi {
    row: Cell<HarmRow>,
    reads: Cell<u32>,
    saves: RefCell<Vec<HarmRow>>,
    read_fails: RefCell<Option<Remote<Result<HarmRow, String>>>>,
    save_fails: RefCell<Option<Remote<Result<HarmRow, String>>>>,
    /// O que acontece enquanto a primeira gravação corre.
    during: RefCell<Option<During>>,
}

impl HarmApi for FakeApi {
    async fn read_harm(&self, id: &str) -> Remote<Result<HarmRow, String>> {
        assert_eq!(id, "p1");
        self.reads.set(self.reads.get() + 1);
        let fails = self.read_fails.borrow_mut().take();
        fails.unwrap_or(Remote::Ready(Ok(self.row.get())))
    }
    async fn save_harm(&self, id: &str, m: HarmRow) -> Remote<Result<HarmRow, String>> {
        assert_eq!(id, "p1");
        self.saves.borrow_mut().push(m);
        let during = self.during.borrow_mut().take();
        if let Some(f) = during {
            f();
        }
        if let Some(fails) = self.save_fails.borrow_mut().take() {
            return fails;
        }
        self.row.set(m);
        Remote::Ready(Ok(m))
    }
}

fn opened(page: &FakePage, api: &FakeApi) -> Tracker {
    run(open(page, api, "p1", true)).unwrap()
}

/// A página e a API que o clique do meio da gravação também usa.
fn lasting() -> (&'static FakePage, &'static FakeApi) {
    (
        Box::leak(Box::new(FakePage::new(30))),
        Box::leak(Box::default()),
    )
}

fn click(page: &FakePage, api: &FakeApi, t: &Tracker, g: Gesture, points: i32) {
    run(act(page, api, "/centelha/", t, g, points));
}

#[test]
fn the_colleague_sees_nothing_and_nothing_is_asked() {
    let (page, api) = (FakePage::new(30), FakeApi::default());
    assert!(run(open(&page, &api, "p1", false)).is_none());
    assert_eq!(api.reads.get(), 0);
    assert!(page.log.borrow().is_empty());
}

#[test]
fn without_the_table_the_box_stays_hidden_and_silent() {
    for fails in [
        Remote::Ready(Err("Erro: x".to_owned())),
        Remote::Unreachable,
        Remote::NoSession,
    ] {
        let (page, api) = (FakePage::new(30), FakeApi::default());
        *api.read_fails.borrow_mut() = Some(fails);
        assert!(run(open(&page, &api, "p1", true)).is_none());
        assert!(page.log.borrow().is_empty());
    }
}

/// O exemplo do autor no ADR 0021, clique a clique, e a cura.
#[test]
fn each_click_saves_the_three_marks() {
    let (page, api) = (FakePage::new(30), FakeApi::default());
    let t = opened(&page, &api);
    assert_eq!(page.last(), "30 de 30 Saudável");
    for (gesture, points, want, said) in [
        (
            Gesture::Hurt(Harm::Nonlethal),
            20,
            marks(20, 0, 0),
            "10 de 30 Machucado",
        ),
        (
            Gesture::Hurt(Harm::Lethal),
            5,
            marks(20, 5, 0),
            "5 de 30 Grave",
        ),
        (
            Gesture::Hurt(Harm::Lethal),
            10,
            marks(20, 15, 0),
            "−5 de 30 Desacordado",
        ),
        (
            Gesture::Hurt(Harm::Aggravated),
            15,
            marks(20, 15, 15),
            "−20 de 30 Incapacitado",
        ),
        (Gesture::Heal, 25, marks(0, 10, 15), "5 de 30 Grave"),
        (
            Gesture::HealAggravated,
            100,
            marks(0, 10, 0),
            "20 de 30 Saudável",
        ),
    ] {
        click(&page, &api, &t, gesture, points);
        assert_eq!(api.saves.borrow().last(), Some(&want));
        assert_eq!(page.last(), said);
    }
    // o que não muda nada não se grava
    let before = api.saves.borrow().len();
    click(&page, &api, &t, Gesture::HealAggravated, 3);
    assert_eq!(api.saves.borrow().len(), before);
}

#[test]
fn a_click_adds_to_what_the_bank_has_now() {
    let (page, api) = (FakePage::new(30), FakeApi::default());
    let t = opened(&page, &api);
    // o Mestre feriu pela tela dele depois que esta abriu
    api.row.set(marks(0, 10, 0));
    click(&page, &api, &t, Gesture::Hurt(Harm::Lethal), 3);
    assert_eq!(*api.saves.borrow(), [marks(0, 13, 0)]);
}

#[test]
fn the_clicks_made_during_a_save_wait_their_turn() {
    let (page, api) = lasting();
    let t: &Tracker = Box::leak(Box::new(opened(page, api)));
    *api.during.borrow_mut() = Some(Box::new(|| {
        click(page, api, t, Gesture::Hurt(Harm::Lethal), 2);
        click(page, api, t, Gesture::Hurt(Harm::Aggravated), 1);
    }));
    click(page, api, t, Gesture::Hurt(Harm::Nonlethal), 4);
    assert_eq!(
        *api.saves.borrow(),
        [marks(4, 0, 0), marks(4, 2, 0), marks(4, 2, 1)]
    );
    assert_eq!(page.last(), "23 de 30 Saudável");
}

#[test]
fn a_failure_shows_what_the_bank_has_and_drops_the_waiting_clicks() {
    for (fails, said) in [
        (
            Remote::Ready(Err("Erro: x".to_owned())),
            "erro Erro: x".to_owned(),
        ),
        (Remote::Unreachable, format!("erro {UNREACHABLE_TEXT}")),
    ] {
        let (page, api) = lasting();
        let t: &Tracker = Box::leak(Box::new(opened(page, api)));
        *api.save_fails.borrow_mut() = Some(fails);
        *api.during.borrow_mut() = Some(Box::new(|| {
            click(page, api, t, Gesture::Hurt(Harm::Lethal), 2);
        }));
        click(page, api, t, Gesture::Hurt(Harm::Lethal), 9);
        assert_eq!(*api.saves.borrow(), [marks(0, 9, 0)]);
        let log = page.log.borrow();
        assert_eq!(log[log.len() - 2..], ["30 de 30 Saudável".to_owned(), said]);
        drop(log);
        // e a caixa segue servindo
        click(page, api, t, Gesture::Hurt(Harm::Lethal), 1);
        assert_eq!(api.row.get(), marks(0, 1, 0));
    }
    let (page, api) = (FakePage::new(30), FakeApi::default());
    let t = opened(&page, &api);
    *api.read_fails.borrow_mut() = Some(Remote::NoSession);
    click(&page, &api, &t, Gesture::Heal, 1);
    assert!(page.last().starts_with("troca /centelha/entrar/"));
    click(&page, &api, &t, Gesture::Hurt(Harm::Lethal), 100_000);
    click(&page, &api, &t, Gesture::Hurt(Harm::Lethal), 1);
    assert_eq!(page.last(), format!("erro {TOO_MUCH_TEXT}"));
}

#[test]
fn the_box_follows_the_open_sheet() {
    let (page, api) = (FakePage::new(30), FakeApi::default());
    page.vitals.set(None);
    api.row.set(marks(0, 10, 0));
    let t = opened(&page, &api);
    assert_eq!(page.last(), "some");
    for (max, said) in [
        (30, "20 de 30 Saudável"),
        (35, "25 de 35 Saudável"),
        (0, "some"),
    ] {
        page.vitals.set(Some(Vitals {
            max,
            has_spark: false,
        }));
        refresh(&page, &t);
        assert_eq!(page.last(), said);
    }
}

#[test]
fn the_sentences_and_the_death_line() {
    let w = Wounds::new(31, 0, 20, 0).unwrap();
    let t = told(w, true);
    assert_eq!(t.marks, "Não letal 0 · Letal 20 · Agravado 0");
    assert_eq!(t.limit, "Limite da morte: −16.");
    // sem Centelha a metade desce, e quem está nela passou
    let w = Wounds::new(31, 0, 46, 0).unwrap();
    assert_eq!(told(w, true).limit, "Limite da morte: −16.");
    let past = told(w, false).limit;
    assert_eq!(past, "A Vida chegou ao limite da morte, −15.");
}

/// Os nomes são os do `regras.json`: as faixas de `ferimentos`, e os dois da queda em `morte`.
#[test]
fn the_states_are_the_ones_in_the_rules() {
    let rules = include_str!("../../../content/data/regras.json");
    let rules: serde_json::Value = serde_json::from_str(rules).unwrap();
    let names = [
        WoundState::Healthy,
        WoundState::Hurt,
        WoundState::Severe,
        WoundState::Critical,
        WoundState::Incapacitated,
    ]
    .map(state_name);
    let book = rules["ferimentos"].as_array().unwrap();
    let book: Vec<&str> = book.iter().map(|f| f["estado"].as_str().unwrap()).collect();
    assert_eq!(book, names);
    // em 0 ou menos, quem chega à máxima só com letal e agravado; e quem não chega
    for (key, nonlethal, lethal) in [("estadoQueda", 0, 30), ("estadoQuedaNaoLetal", 1, 29)] {
        let state = Wounds::new(30, nonlethal, lethal, 0).unwrap().state();
        assert_eq!(rules["morte"][key], state_name(state));
    }
}

#[test]
fn every_button_has_its_gesture() {
    for (name, gesture) in [
        ("nao_letal", Some(Gesture::Hurt(Harm::Nonlethal))),
        ("letal", Some(Gesture::Hurt(Harm::Lethal))),
        ("agravado", Some(Gesture::Hurt(Harm::Aggravated))),
        ("curar", Some(Gesture::Heal)),
        ("curar_agravado", Some(Gesture::HealAggravated)),
        ("outro", None),
    ] {
        assert_eq!(Gesture::from_button(name), gesture);
    }
}
