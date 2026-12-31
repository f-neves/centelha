//! O cartão que o Mestre abre pela peça (ADR 0022): a ficha resumida, ou o do bestiário, na caixa das duas telas
//! ([`crate::web::card`]).

use js_sys::Array;
use web_sys::Document;

use super::{Mesa, by_id, click, ids, with};
use crate::combat::capital;
use crate::mesa::Aside;
use crate::mesa::card::{Card, read_sheet};
use crate::web::card::{self, CardBox};

#[derive(Default)]
pub(super) struct Reading {
    shown: CardBox,
    /// O cartão que a caixa aberta espera ou mostra.
    card: Option<Card>,
}

pub(super) fn wire(doc: &Document) {
    click(doc, ids::CARD_SEE, |a| {
        if let Some(id) = a.stage.selected_id() {
            a.see_card(id);
        }
    });
    card::wire(doc, || {
        with(|a| {
            if a.card.shown.shut() {
                a.card.card = None;
            }
        });
    });
}

impl Mesa {
    /// Abre a caixa com o cartão da peça `piece`, que não precisa ser a escolhida.
    pub(super) fn see_card(&mut self, piece: u32) {
        let Some(card) = self.table.card(piece) else {
            return;
        };
        let title = capital(&self.table.who(piece));
        let Some(turn) = self.card.shown.open(&title, card.opening()) else {
            return;
        };
        card::about(card.note(), |base| card.page(base));
        match &card {
            Card::Sheet(id) => self.ask_in(Aside::Sheet(id.clone()), turn),
            Card::Creature(id) => {
                let image = self.stage.creature_picture(id).unwrap_or_default();
                card::draw(
                    "criatura",
                    &Array::of2(&id.into(), &image.into()),
                    move |got| {
                        with(|a| a.card_came(got, turn));
                    },
                );
            }
        }
        self.card.card = Some(card);
    }

    /// A ficha chegou do banco: falta desenhá-la.
    pub(super) fn sheet_came(&mut self, got: Result<String, String>, turn: u32) {
        if !self.card.shown.waits(turn) {
            return;
        }
        match got.and_then(|t| read_sheet(&t).map_err(str::to_owned)) {
            Ok(sheet) => card::draw_sheet(sheet, move |got| {
                with(|a| a.card_came(got, turn));
            }),
            Err(why) => self.card_came(Err(why), turn),
        }
    }

    fn card_came(&mut self, got: Result<String, String>, turn: u32) {
        if let Some(card) = self
            .card
            .card
            .as_ref()
            .filter(|_| self.card.shown.waits(turn))
        {
            self.card.shown.came(got.map_err(|why| card.failed(&why)));
        }
    }

    /// O botão do quadro, para a peça escolhida.
    pub(super) fn refresh_card(&self, doc: &Document) {
        let card = self.stage.selected_id().and_then(|id| self.table.card(id));
        if let Some(b) = by_id(doc, ids::CARD_SEE) {
            let _ = b.toggle_attribute_with_force("hidden", card.is_none());
            if let Some(card) = card {
                b.set_text_content(Some(card.verb()));
            }
        }
    }
}
