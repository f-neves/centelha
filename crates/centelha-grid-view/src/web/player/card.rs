//! A ficha resumida que quem joga abre pela própria peça (ADR 0022), na caixa das duas telas ([`crate::web::card`]). De que
//! ficha a peça veio, só o banco sabe, e ele o diz a cada clique.

use wasm_bindgen_futures::spawn_local;
use web_sys::Document;

use super::{Player, with};
use crate::card::{self, NONE, NOTE, OPENING, failed};
use crate::web::card::{about, draw_sheet, wire as wire_box};

pub(super) fn wire(doc: &Document) {
    wire_box(doc, || {
        with(|a| a.card.shut());
    });
}

impl Player {
    pub(super) fn see_card(&mut self, piece: u32) {
        let Some(turn) = self.card.open(&self.seat.label(piece), OPENING) else {
            return;
        };
        let answer = (self.ask_sheet)(piece);
        spawn_local(async move {
            let got = answer.await;
            with(|a| a.sheet_came(got, turn));
        });
    }

    fn sheet_came(&mut self, got: Result<String, String>, turn: u32) {
        if !self.card.waits(turn) {
            return;
        }
        let end = |why: &str| self.card.came(Err(failed("a ficha", why)));
        match got.and_then(|t| card::read(&t).map_err(str::to_owned)) {
            Err(why) => end(&why),
            // a mesma frase em todo caso: a tela não sabe qual foi
            Ok(None) => self.card.came(Err(NONE.to_owned())),
            Ok(Some(sheet)) => {
                if let Some(id) = &sheet.id {
                    about(NOTE, |base| card::page(base, id));
                }
                draw_sheet(sheet, move |got| {
                    with(|a| {
                        if a.card.waits(turn) {
                            a.card.came(got.map_err(|why| failed("a ficha", &why)));
                        }
                    });
                });
            }
        }
    }
}
