//! A caixa que passa o dano do combate para a ficha dos personagens (ADR 0021, item 8). Abre sozinha quando o Mestre encerra
//! e há o que passar; depois, pelo botão da barra. O encerramento não depende dela.

use wasm_bindgen::JsCast;
use web_sys::{Document, HtmlDialogElement, HtmlElement, HtmlInputElement};

use super::{Line, LineKind, Mesa, by_id, click, ids, listen, with};
use crate::mesa::Aside;
use crate::mesa::carry::{Desk, NOTHING, Row};
use crate::web::petition::{child, put, rest_on, words};

#[derive(Default)]
pub(super) struct Carry {
    desk: Desk,
    /// As linhas que estão na página, com a caixa de cada uma.
    drawn: Vec<(Row, String, HtmlInputElement)>,
    /// O Mestre acabou de encerrar: a caixa abre sozinha se há o que dizer.
    offers: bool,
}

pub(super) fn wire(doc: &Document) {
    click(doc, ids::CARRY, |a| {
        a.read_harms();
        a.open_carry();
    });
    click(doc, ids::CARRY_NO, |a| a.shut_carry());
    click(doc, ids::CARRY_YES, Mesa::pass_harms);
    if let Some(list) = by_id(doc, ids::CARRY_LIST) {
        listen(list.as_ref(), "change", true, |e: web_sys::Event| {
            let box_ = e.target().and_then(|t| t.dyn_into().ok());
            with(|a| a.harm_picked(box_.as_ref()));
        });
    }
}

impl Mesa {
    fn carry_box(&self) -> Option<HtmlDialogElement> {
        let doc = self.stage.win.document()?;
        by_id(&doc, ids::CARRY_ASK)?.dyn_into().ok()
    }

    fn open_carry(&mut self) {
        self.refresh_carry();
        if let Some(d) = self.carry_box().filter(|d| !d.open()) {
            let _ = d.show_modal();
        }
    }

    pub(super) fn shut_carry(&mut self) {
        self.carry.offers = false;
        if let Some(d) = self.carry_box() {
            d.close();
        }
    }

    /// O Mestre acabou de encerrar. Sem Vida em peça nenhuma, não há o que ler.
    pub(super) fn offer_carry(&mut self) {
        if self.table.has_life() {
            self.carry.offers = true;
            self.read_harms();
        }
    }

    fn read_harms(&mut self) {
        if let Some(turn) = self.carry.desk.start_reading() {
            self.ask_in(Aside::Harms, turn);
        }
    }

    pub(super) fn harms_came(&mut self, got: Result<String, String>, turn: u32) {
        if !self.carry.desk.read(got, turn) {
            return;
        }
        let offers = std::mem::take(&mut self.carry.offers);
        if offers && self.closed && !self.carry.desk.is_calm(&self.table) {
            self.open_carry();
        } else {
            self.refresh_carry();
        }
    }

    fn harm_picked(&mut self, at: Option<&HtmlInputElement>) {
        let drawn = &self.carry.drawn;
        if let Some((row, _, e)) = drawn.iter().find(|d| Some(&d.2) == at) {
            self.carry.desk.pick(row, e.checked());
        }
        self.refresh_carry();
    }

    fn pass_harms(&mut self) {
        // a tela que não bate com o servidor passaria um dano errado
        if let Some(why) = self.stuck {
            self.say(why.to_owned());
            return self.shut_carry();
        }
        if self.carry.drawn.is_empty() {
            return;
        }
        for row in self.carry.desk.pass(&self.table) {
            self.ask_in(Aside::PassHarm(row), 0);
        }
        self.refresh_carry();
    }

    pub(super) fn harm_passed(&mut self, row: &Row, why: Option<String>) {
        let who = self.table.who(row.piece);
        if let Some(told) = self.carry.desk.passed(row, &who, why) {
            self.lines.push(Line::new(told, LineKind::Notice));
        }
        self.refresh_carry();
    }

    /// O botão, que só o combate encerrado com Vida tem, e a lista como ela está agora.
    pub(super) fn refresh_carry(&mut self) {
        let Some(doc) = self.stage.win.document() else {
            return;
        };
        if let Some(b) = by_id(&doc, ids::CARRY) {
            let on = self.closed && self.table.has_life();
            let _ = b.toggle_attribute_with_force("hidden", !on);
        }
        if !self.closed {
            return;
        }
        let (Some(list), Some(said)) = (
            by_id(&doc, ids::CARRY_LIST),
            by_id(&doc, ids::CARRY_SAID).and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        ) else {
            return;
        };
        let Carry { desk, drawn, .. } = &mut self.carry;
        let line = |r: Row| {
            let text = r.line(&self.table.who(r.piece));
            (r, text)
        };
        let rows: Vec<(Row, String)> = desk.rows(&self.table).into_iter().map(line).collect();
        let same = drawn.iter().map(|d| (&d.0, &d.1));
        if !same.eq(rows.iter().map(|r| (&r.0, &r.1))) {
            let focus = doc.active_element();
            let had = focus.is_some_and(|f| list.contains(Some(&f)));
            list.set_text_content(None);
            let draw = |(row, text): (Row, String)| {
                let item = child(&doc, &list, "li", "")?;
                let label = child(&doc, &item, "label", "")?;
                let e: HtmlInputElement = child(&doc, &label, "input", "")?.dyn_into().ok()?;
                e.set_type("checkbox");
                put(words(&doc, &label, "")?.as_ref(), &text);
                Some((row, text, e))
            };
            *drawn = rows.into_iter().filter_map(draw).collect();
            if had {
                rest_on(&said);
            }
        }
        for (row, _, e) in drawn.iter() {
            e.set_checked(desk.is_picked(row));
            e.set_disabled(desk.is_sending());
        }
        let calm = desk.said().is_empty() && desk.is_calm(&self.table);
        put(&said, if calm { NOTHING } else { desk.said() });
        if let Some(b) = by_id(&doc, ids::CARRY_YES) {
            let off = desk.is_sending() || drawn.is_empty();
            let _ = b.set_attribute("aria-disabled", if off { "true" } else { "false" });
        }
    }
}
