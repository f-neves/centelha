//! A imagem por baixo do desenho, sem o navegador: a redução, o envio e o quadro.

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

use centelha_mapas::Tool;
use centelha_mapas::guide::{FileId, SIDE_MAX};
use centelha_supabase::{GuideApi, GuideError, GuideFault, GuideFile, Remote};
use centelha_telas::mapas::guide::{
    CLEAR, Corner, Picture, SOURCE_BYTES_MAX, SOURCE_SIDE_MAX, corner_html, fetch, reductions,
    refuse_file, send,
};

const ID: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";

fn block_on<F: Future>(f: F) -> F::Output {
    let mut f = pin!(f);
    let mut cx = Context::from_waker(Waker::noop());
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
    }
}

type Answer = Remote<Result<(), GuideError>>;

#[derive(Default)]
struct Bank {
    answers: RefCell<VecDeque<Answer>>,
    asked: RefCell<Vec<String>>,
}

impl GuideApi for Bank {
    async fn send_guide(&self, table: &str, file: &str, bytes: &[u8]) -> Answer {
        let line = format!("{table} {file} {}", bytes.len());
        self.asked.borrow_mut().push(line);
        self.answers.borrow_mut().pop_front().unwrap()
    }

    async fn read_guide(&self, _: &str, _: &str) -> Remote<Result<Vec<u8>, GuideError>> {
        match self.answers.borrow_mut().pop_front().unwrap() {
            Remote::Ready(r) => Remote::Ready(r.map(|()| vec![7])),
            Remote::NoSession => Remote::NoSession,
            Remote::Unreachable => Remote::Unreachable,
        }
    }

    async fn guides(&self, _: &str) -> Remote<Result<Vec<GuideFile>, GuideError>> {
        panic!("o editor não lista as imagens")
    }

    async fn delete_guide(&self, _: &str, _: &str) -> Remote<Result<(), GuideError>> {
        panic!("o editor não apaga imagem")
    }
}

fn fails(fault: GuideFault) -> Answer {
    Remote::Ready(Err(GuideError::new(fault, "Não deu.")))
}

fn bank(answers: impl IntoIterator<Item = Answer>) -> Bank {
    Bank {
        answers: RefCell::new(answers.into_iter().collect()),
        asked: RefCell::default(),
    }
}

#[test]
fn a_lost_answer_is_asked_again_once_with_the_same_name() {
    let id = FileId::read(ID).unwrap();
    let go = |answers: Vec<Answer>| {
        let b = bank(answers);
        let out = block_on(send(&b, "m1", id, &[1, 2, 3]));
        (out, b.asked.into_inner())
    };
    let line = format!("m1 {ID} 3");
    assert_eq!(
        go(vec![Remote::Ready(Ok(()))]),
        (Ok(()), vec![line.clone()])
    );
    for lost in [fails(GuideFault::Unsure), Remote::Unreachable] {
        let (out, asked) = go(vec![lost, Remote::Ready(Ok(()))]);
        assert_eq!((out, asked), (Ok(()), vec![line.clone(), line.clone()]));
    }
    let (out, asked) = go(vec![fails(GuideFault::Unsure), fails(GuideFault::Unsure)]);
    assert_eq!(out, Err("A imagem não foi enviada. Não deu.".to_owned()));
    assert_eq!(asked.len(), 2);
    // a recusa não se repete
    for no in [
        fails(GuideFault::NotYet),
        fails(GuideFault::Refused),
        Remote::NoSession,
    ] {
        let (out, asked) = go(vec![no]);
        assert!(out.unwrap_err().starts_with("A imagem não foi enviada. "));
        assert_eq!(asked.len(), 1);
    }
    let read = |a| block_on(fetch(&bank([a]), "m1", id));
    assert_eq!(read(Remote::Ready(Ok(()))), Ok(vec![7]));
    assert_eq!(
        read(fails(GuideFault::Gone)),
        Err("A imagem de fundo não chegou. Não deu.".to_owned())
    );
}

#[test]
fn the_image_shrinks_until_it_fits() {
    assert!(refuse_file("image/png", SOURCE_BYTES_MAX).is_none());
    assert!(refuse_file("image/png", SOURCE_BYTES_MAX + 1.0).is_some());
    for kind in ["image/svg+xml", "text/html", "application/pdf", ""] {
        assert!(refuse_file(kind, 10.0).is_some(), "{kind}");
    }
    let sizes = |size| -> Vec<_> { reductions(size).into_iter().map(|(s, _)| s).collect() };
    // a que já cabe não muda de tamanho antes de baixar a qualidade
    assert_eq!(
        sizes((1000, 500)),
        [(1000, 500), (1000, 500), (750, 375), (500, 250), (250, 125)]
    );
    assert_eq!(sizes((8192, 4096))[0], (4096, 2048));
    assert_eq!(sizes((4096, 8192))[0], (2048, 4096));
    assert_eq!(sizes((SOURCE_SIDE_MAX, 1))[4], (1024, 1));
    assert_eq!(sizes((1, 1)), [(1, 1); 5]);
    for w in [1, 3, 4095, 4097, 9999, SOURCE_SIDE_MAX] {
        for h in [1, 2, 4096, 5001, SOURCE_SIDE_MAX] {
            for (a, b) in sizes((w, h)) {
                assert!((1..=SIDE_MAX).contains(&a) && (1..=SIDE_MAX).contains(&b));
            }
        }
    }
    for bad in [(0, 5), (5, 0), (SOURCE_SIDE_MAX + 1, 5), (5, u32::MAX)] {
        assert!(sizes(bad).is_empty());
    }
}

fn corner() -> Corner {
    Corner {
        picture: Picture::Here,
        sending: false,
        shown: true,
        clear: CLEAR,
        tool: Tool::Choose,
        points: 0,
    }
}

#[test]
fn the_panel_offers_what_can_be_done() {
    let has = |c: &Corner, all: &[&str], none: &[&str]| {
        let html = corner_html(c);
        for what in all {
            assert!(html.contains(what), "falta {what}: {html}");
        }
        for what in none {
            assert!(!html.contains(what), "sobra {what}: {html}");
        }
    };
    let empty = Corner {
        picture: Picture::None,
        ..corner()
    };
    has(
        &empty,
        &["guia-por", "não vai ao combate"],
        &["guia-tirar", "guia-mover", "guia-mostrar"],
    );
    has(
        &corner(),
        &[
            "guia-por",
            "guia-tirar",
            "guia-mover",
            "guia-escala",
            "guia-mostrar\" checked",
            "value=\"30\"",
        ],
        &["guia-distancia", "guia-buscar", "aria-pressed=\"true\""],
    );
    let hidden = Corner {
        shown: false,
        ..corner()
    };
    has(&hidden, &["guia-mostrar\">"], &[]);
    let missing = Corner {
        picture: Picture::Missing,
        ..corner()
    };
    has(&missing, &["guia-buscar", "guia-tirar"], &["guia-mostrar"]);
    // enquanto uma vai, não se põe outra
    for picture in [Picture::None, Picture::Here] {
        let sending = Corner {
            picture,
            sending: true,
            ..corner()
        };
        has(&sending, &["Enviando a imagem…"], &["guia-por"]);
    }
    for (points, field) in [(0, false), (1, false), (2, true)] {
        let c = Corner {
            tool: Tool::ScaleGuide,
            points,
            ..corner()
        };
        has(&c, &["data-faz=\"guia-escala\" aria-pressed=\"true\""], &[]);
        assert_eq!(corner_html(&c).contains("guia-distancia"), field);
    }
}
