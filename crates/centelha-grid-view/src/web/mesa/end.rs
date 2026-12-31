//! Encerrar e reabrir o combate da tela do Mestre (tarefa 145, F6a). Quem abre esta tela é sempre quem conduz o combate, então o
//! botão é dele. Encerrar pergunta antes; reabrir, não.

use wasm_bindgen::JsCast;
use web_sys::{Document, HtmlDialogElement};

use super::{Mesa, by_id, click, ids, with};
use crate::mesa::Aside;

fn dialog(doc: &Document) -> Option<HtmlDialogElement> {
    by_id(doc, ids::END_ASK)?.dyn_into().ok()
}

pub(super) fn wire(doc: &Document) {
    click(doc, ids::END, |a| {
        if a.closed {
            a.end(false);
        } else if let Some(d) = a.stage.win.document().and_then(|d| dialog(&d)) {
            let _ = d.show_modal();
        }
    });
    click(doc, ids::END_NO, |a| a.shut_ask());
    click(doc, ids::END_YES, |a| {
        a.shut_ask();
        a.end(true);
    });
}

/// O texto do botão segue o estado do combate; com o pedido no ar (`asked`), diz o que se espera.
pub(super) fn relabel(doc: &Document, closed: bool, asked: Option<bool>) {
    if let Some(b) = by_id(doc, ids::END) {
        b.set_text_content(Some(match (asked, closed) {
            (Some(true), _) => "Encerrando…",
            (Some(false), _) => "Reabrindo…",
            (None, true) => "Reabrir o combate",
            (None, false) => "Encerrar o combate",
        }));
    }
}

impl Mesa {
    fn shut_ask(&self) {
        if let Some(d) = self.stage.win.document().and_then(|d| dialog(&d)) {
            d.close();
        }
    }

    /// Pede ao servidor, um pedido por vez.
    fn end(&mut self, end: bool) {
        if self.ending {
            return;
        }
        self.ending = true;
        if let Some(doc) = self.stage.win.document() {
            relabel(&doc, self.closed, Some(end));
        }
        self.ask(Aside::End(end));
    }

    /// O servidor respondeu. O que deu certo vale na hora, sem esperar o aviso do canal.
    pub(super) fn ended(&mut self, end: bool, why: Option<String>) {
        self.ending = false;
        if let Some(doc) = self.stage.win.document() {
            relabel(&doc, self.closed, None);
        }
        if let Some(why) = why {
            self.say(format!(
                "O combate não foi {}: {why}.",
                if end { "encerrado" } else { "reaberto" }
            ));
            self.refresh_panels();
        } else {
            self.set_closed(end);
            if end {
                self.offer_carry();
            }
        }
    }
}

/// O combate está encerrado, ou aberto: o aviso, a linha no registro, e os gestos que deixam ou voltam a valer.
pub fn closed(closed: bool) {
    with(|a| a.set_closed(closed));
}
