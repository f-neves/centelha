//! O quadro da peça escolhida (F7d): o que o banco guarda de quem veio do painel, debaixo do tabuleiro, e nele o aviso de
//! "o grupo vê as intenções".

use web_sys::Document;

use super::{Mesa, by_id, ids, listen, with};
use crate::mesa::{Aside, read_own};

/// A leitura das peças: só vale a resposta do último pedido.
#[derive(Debug, Default)]
pub(super) struct Reading {
    turn: u32,
    /// Uma já deu certo: a tela sabe de que criatura é cada peça.
    pub(super) known: bool,
    /// A última não deu certo: a próxima escolha de peça a repete.
    failed: bool,
}

impl Reading {
    /// Um pedido novo saiu: o número dele.
    pub(super) fn asked(&mut self) -> u32 {
        self.turn = self.turn.wrapping_add(1);
        self.turn
    }
}

pub(super) fn wire(doc: &Document) {
    if let Some(shows) = by_id(doc, ids::ALLY_INTENTS) {
        listen(shows.as_ref(), "change", true, |_: web_sys::Event| {
            with(|a| a.refresh_own());
        });
    }
}

impl Mesa {
    /// A resposta do pedido `turn`. Sem ela, fica o que já se sabia.
    pub(super) fn own_came(&mut self, got: Option<&str>, turn: u32) {
        if turn != self.own.turn {
            return;
        }
        let list = got.and_then(read_own);
        self.own.failed = list.is_none();
        if let Some(list) = list {
            self.own.known = true;
            self.table.read_own(list);
            self.relabel();
        }
        self.refresh_own();
    }

    /// A leitura que falhou, das peças ou dos nomes públicos, se repete quando o Mestre escolhe outra peça.
    pub(super) fn read_own_again(&mut self) {
        if self.stage.selected_id().is_none() {
            return;
        }
        if self.own.failed {
            self.own.failed = false;
            self.ask(Aside::Own);
        }
        if self.notes.names_failed {
            self.ask_names();
        }
    }

    /// O quadro e o aviso, para a peça escolhida. Os textos são de quem os escreveu: entram só como texto.
    pub(super) fn refresh_own(&self) {
        let Some(doc) = self.stage.win.document() else {
            return;
        };
        let chosen = self.stage.selected_id();
        let lines = chosen.map_or_else(Vec::new, |id| self.table.sheet_lines(id));
        let show = |id, on: bool| {
            if let Some(e) = by_id(&doc, id) {
                let _ = e.toggle_attribute_with_force("hidden", !on);
            }
        };
        let tells = chosen.is_some_and(|id| self.table.ally_tells(id));
        show(ids::ALLY_TELLS, tells && self.checked(ids::ALLY_INTENTS));
        show(ids::OWN_FAILED, self.own.failed);
        show(ids::OWN_PANEL, !lines.is_empty());
        let Some(list) = by_id(&doc, ids::OWN_LIST) else {
            return;
        };
        list.set_text_content(None);
        for (what, said) in lines {
            for (tag, text) in [("dt", what), ("dd", said.as_str())] {
                if let Ok(e) = doc.create_element(tag) {
                    e.set_text_content(Some(text));
                    let _ = list.append_child(&e);
                }
            }
        }
    }
}
