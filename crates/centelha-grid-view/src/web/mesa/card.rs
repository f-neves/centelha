//! A caixa com o cartão da peça (ADR 0022). O desenho vem do pacote da ficha resumida ou do pacote das criaturas, que o módulo
//! da página carrega no primeiro clique; o combate segue por baixo.

use js_sys::{Array, Function, JSON, Object, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, HtmlDialogElement};

use super::{Mesa, by_id, click, ids, listen, with};
use crate::combat::capital;
use crate::mesa::Aside;
use crate::mesa::card::{Card, read_sheet};

/// O pacote do cartão que não carregou.
const NO_PACKAGE: &str = "a página não carregou o desenho dele";

#[derive(Default)]
pub(super) struct Reading {
    /// Quantas vezes a caixa abriu ou fechou: a resposta de uma abertura velha não entra na de agora.
    turn: u32,
    /// O cartão que a caixa aberta espera ou mostra.
    card: Option<Card>,
}

pub(super) fn wire(doc: &Document) {
    click(doc, ids::CARD_SEE, |a| {
        if let Some(id) = a.stage.selected_id() {
            a.see_card(id);
        }
    });
    click(doc, ids::CARD_SHUT, |a| {
        if let Some(d) = a.card_box() {
            d.close();
        }
    });
    if let Some(d) = by_id(doc, ids::CARD_BOX) {
        // o Esc também fecha
        listen(d.as_ref(), "close", true, |_: web_sys::Event| {
            with(Mesa::card_shut);
        });
    }
}

/// Pede o cartão `kind` à página: o HTML, já com todo texto escapado por quem o desenha.
fn drawn(kind: &str, args: &Array) -> Option<Promise> {
    let win = web_sys::window()?;
    let loader = Reflect::get(&win, &ids::CARD_LOADER.into()).ok()?;
    let f: Function = Reflect::get(&loader, &kind.into()).ok()?.dyn_into().ok()?;
    Reflect::apply(&f, &loader, args).ok()?.dyn_into().ok()
}

impl Mesa {
    fn card_box(&self) -> Option<HtmlDialogElement> {
        let doc = self.stage.win.document()?;
        by_id(&doc, ids::CARD_BOX)?.dyn_into().ok()
    }

    /// Abre a caixa com o cartão da peça `piece`, que não precisa ser a escolhida.
    pub(super) fn see_card(&mut self, piece: u32) {
        let (Some(card), Some(doc), Some(d)) = (
            self.table.card(piece),
            self.stage.win.document(),
            self.card_box(),
        ) else {
            return;
        };
        let put = |id, text: &str| {
            if let Some(e) = by_id(&doc, id) {
                e.set_text_content(Some(text));
            }
        };
        put(ids::CARD_TITLE, &capital(&self.table.who(piece)));
        put(ids::CARD_NOTE, card.note());
        put(ids::CARD_SAID, card.opening());
        put(ids::CARD_BODY, "");
        if let Some(link) = by_id(&doc, ids::CARD_PAGE) {
            let base = link.get_attribute("data-base").unwrap_or_default();
            let (text, to) = card.page(&base);
            link.set_text_content(Some(text));
            let _ = link.set_attribute("href", &to);
        }
        if !d.open() {
            let _ = d.show_modal();
        }
        self.card.turn = self.card.turn.wrapping_add(1);
        let turn = self.card.turn;
        match &card {
            Card::Sheet(id) => self.ask_in(Aside::Sheet(id.clone()), turn),
            Card::Creature(id) => {
                let image = self.stage.creature_picture(id).unwrap_or_default();
                draw("criatura", &Array::of2(&id.into(), &image.into()), turn);
            }
        }
        self.card.card = Some(card);
    }

    /// A ficha chegou do banco: falta desenhá-la.
    pub(super) fn sheet_came(&mut self, got: Result<String, String>, turn: u32) {
        if turn != self.card.turn {
            return;
        }
        match got.and_then(|t| read_sheet(&t).map_err(str::to_owned)) {
            Ok(sheet) => {
                let options = Object::new();
                let set = |k: &str, v: JsValue| {
                    let _ = Reflect::set(&options, &k.into(), &v);
                };
                set("nome", sheet.name.into());
                if let Some(url) = sheet.portrait {
                    set("retrato", url.into());
                }
                if let Some(at) = sheet.framing.and_then(|f| JSON::parse(&f).ok()) {
                    set("pos", at);
                }
                let options = JSON::stringify(&options).map_or(JsValue::NULL, Into::into);
                draw("ficha", &Array::of2(&sheet.raw.into(), &options), turn);
            }
            Err(why) => self.card_came(Err(why), turn),
        }
    }

    fn card_came(&mut self, got: Result<String, String>, turn: u32) {
        let (Some(doc), Some(card)) = (self.stage.win.document(), &self.card.card) else {
            return;
        };
        if turn != self.card.turn {
            return;
        }
        let said = match got {
            Ok(html) => {
                if let Some(e) = by_id(&doc, ids::CARD_BODY) {
                    e.set_inner_html(&html);
                }
                String::new()
            }
            Err(why) => card.failed(&why),
        };
        if let Some(e) = by_id(&doc, ids::CARD_SAID) {
            e.set_text_content(Some(&said));
        }
    }

    fn card_shut(&mut self) {
        // o aviso de que fechou vem depois, e a caixa pode já ter aberto de novo
        if self.card_box().is_some_and(|d| d.open()) {
            return;
        }
        self.card.turn = self.card.turn.wrapping_add(1);
        self.card.card = None;
        let body = self.stage.win.document();
        if let Some(e) = body.and_then(|d| by_id(&d, ids::CARD_BODY)) {
            e.set_text_content(None);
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

fn draw(kind: &'static str, args: &Array, turn: u32) {
    let made = drawn(kind, args);
    spawn_local(async move {
        let got = match made {
            Some(p) => JsFuture::from(p).await,
            None => Err(JsValue::NULL),
        };
        // o pacote recusa com uma frase; o que o navegador recusa vem com um erro dele, que não se mostra
        let got = match got {
            Ok(html) => html.as_string().ok_or_else(|| NO_PACKAGE.to_owned()),
            Err(why) => Err(why.as_string().unwrap_or_else(|| NO_PACKAGE.to_owned())),
        };
        with(|a| a.card_came(got, turn));
    });
}
