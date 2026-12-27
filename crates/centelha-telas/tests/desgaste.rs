//! A caixa do Desgaste de `personagem/` com uma página e uma API de mentira.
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

use centelha_supabase::{Remote, StrainApi};
use centelha_telas::personagem::strain::{StrainPage, changed, open};
use centelha_telas::{UNREACHABLE_TEXT, login_url};

fn run<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

#[derive(Default)]
struct FakePage {
    chosen: Cell<u32>,
    log: RefCell<Vec<String>>,
}

impl StrainPage for FakePage {
    fn show(&self, degree: u32, editable: bool) {
        self.chosen.set(degree);
        self.log
            .borrow_mut()
            .push(format!("mostra {degree} edita={editable}"));
    }
    fn chosen(&self) -> u32 {
        self.chosen.get()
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

struct FakeApi<'a> {
    read: Option<u32>,
    answers: RefCell<Vec<Remote<Result<u32, String>>>>,
    saves: RefCell<Vec<u32>>,
    /// Escolha que a pessoa faz enquanto a primeira gravação corre.
    meanwhile: Cell<Option<(&'a FakePage, u32)>>,
}

impl FakeApi<'_> {
    fn new(read: Option<u32>, mut answers: Vec<Remote<Result<u32, String>>>) -> Self {
        answers.reverse();
        Self {
            read,
            answers: RefCell::new(answers),
            saves: RefCell::new(Vec::new()),
            meanwhile: Cell::new(None),
        }
    }
}

impl StrainApi for FakeApi<'_> {
    async fn read_strain(&self, id: &str) -> Option<u32> {
        assert_eq!(id, "p1");
        self.read
    }
    async fn save_strain(&self, id: &str, degree: u32) -> Remote<Result<u32, String>> {
        assert_eq!(id, "p1");
        self.saves.borrow_mut().push(degree);
        if let Some((page, next)) = self.meanwhile.take() {
            page.chosen.set(next);
        }
        self.answers.borrow_mut().pop().expect("um pedido a mais")
    }
}

const BASE: &str = "/centelha/";

#[test]
fn without_the_table_the_box_stays_hidden() {
    let page = FakePage::default();
    let api = FakeApi::new(None, Vec::new());
    assert!(run(open(&page, &api, "p1", true)).is_none());
    assert!(page.log.borrow().is_empty());
}

#[test]
fn the_choice_is_saved_and_shows_what_the_bank_kept() {
    let page = FakePage::default();
    let api = FakeApi::new(Some(1), vec![Remote::Ready(Ok(3))]);
    let marker = run(open(&page, &api, "p1", true)).unwrap();
    page.chosen.set(3);
    run(changed(&page, &api, BASE, &marker));
    assert_eq!(*api.saves.borrow(), [3]);
    assert_eq!(
        *page.log.borrow(),
        ["mostra 1 edita=true", "mostra 3 edita=true"]
    );
}

#[test]
fn a_choice_made_during_a_save_is_saved_next() {
    let page = FakePage::default();
    let api = FakeApi::new(Some(0), vec![Remote::Ready(Ok(1)), Remote::Ready(Ok(4))]);
    let marker = run(open(&page, &api, "p1", true)).unwrap();
    page.chosen.set(1);
    api.meanwhile.set(Some((&page, 4)));
    run(changed(&page, &api, BASE, &marker));
    assert_eq!(*api.saves.borrow(), [1, 4]);
    assert_eq!(page.chosen.get(), 4);
}

#[test]
fn a_failed_save_goes_back_to_what_the_bank_has() {
    for (answer, last) in [
        (
            Remote::Ready(Err("Erro: x".to_owned())),
            "erro Erro: x".to_owned(),
        ),
        (Remote::Unreachable, format!("erro {UNREACHABLE_TEXT}")),
    ] {
        let page = FakePage::default();
        let api = FakeApi::new(Some(2), vec![answer]);
        let marker = run(open(&page, &api, "p1", true)).unwrap();
        page.chosen.set(4);
        run(changed(&page, &api, BASE, &marker));
        assert_eq!(page.chosen.get(), 2);
        assert_eq!(page.log.borrow().last(), Some(&last));
    }
    let page = FakePage::default();
    let api = FakeApi::new(Some(2), vec![Remote::NoSession]);
    let marker = run(open(&page, &api, "p1", true)).unwrap();
    run(changed(&page, &api, BASE, &marker));
    assert_eq!(
        page.log.borrow().last(),
        Some(&format!(
            "troca {}",
            login_url(BASE, "/centelha/personagem/?id=p1")
        ))
    );
}
