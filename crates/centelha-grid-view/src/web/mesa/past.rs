//! O registro de antes de a página abrir: as linhas refeitas dos eventos ([`Table::past_rows`]), no alto do registro.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement};

use super::super::stay_still;
use super::{Aside, Line, LineKind, Mesa, listen, with};

/// De quantos eventos de antes as linhas entram ao abrir; as mais velhas ficam atrás de um botão, e só se refazem com ele.
const SHOWN: usize = 200;

/// As linhas de antes de a página abrir.
#[derive(Default)]
pub(super) struct Past {
    /// O último evento que a tela já tinha ao abrir.
    until: u64,
    /// As leituras que dão nome às peças e ainda não voltaram: sem elas a linha diria só o número.
    waits: Vec<Aside>,
    lines: Vec<Line>,
    /// Quantas entraram ao abrir.
    shown: usize,
    /// Onde elas ficam: o primeiro filho do registro.
    el: Option<Element>,
    more: Option<Element>,
}

impl Past {
    /// Guarda o lugar das linhas, antes de qualquer outra.
    pub(super) fn new(doc: &Document, log: Option<&Element>, until: u64) -> Self {
        let place = || {
            let el = doc.create_element("span").ok()?;
            // o leitor de tela diz o que chega, não o que já passou
            el.set_attribute("aria-live", "off").ok()?;
            log?.append_child(&el).ok()?;
            Some(el)
        };
        Self {
            until,
            waits: vec![Aside::Players, Aside::Own, Aside::Names],
            el: (until > 0).then(place).flatten(),
            ..Self::default()
        }
    }

    /// O registro já tem o lugar delas como primeiro filho.
    pub(super) fn placed(&self) -> bool {
        self.el.is_some()
    }

    /// Tira a linha dos eventos `seqs`, que uma nova substitui. Diz se ela estava aberta.
    pub(super) fn take(&mut self, seqs: &[u64]) -> bool {
        let Some(i) = self.lines.iter().rposition(|l| l.seqs == seqs) else {
            return false;
        };
        self.lines.remove(i);
        let nth = i + 1 + usize::from(self.more.is_some());
        let find = |el: &Element| {
            let found = el.query_selector(&format!(":scope > :nth-child({nth})"));
            found.ok().flatten()
        };
        let Some(el) = self.el.as_ref().and_then(find) else {
            return false;
        };
        el.remove();
        el.has_attribute("open")
    }
}

fn more_button(doc: &Document) -> Option<Element> {
    let b = doc.create_element("button").ok()?;
    b.set_attribute("type", "button").ok()?;
    b.set_attribute("class", "btn mini").ok()?;
    b.set_text_content(Some("Ver o começo do registro"));
    listen(b.as_ref(), "click", true, |_: web_sys::Event| {
        with(Mesa::show_older);
    });
    Some(b)
}

impl Mesa {
    /// A leitura `what` voltou, com ou sem resposta: com a última das que dão nome às peças, as linhas entram.
    pub(super) fn past_waits(&mut self, what: &Aside) {
        let waits = &mut self.past.waits;
        let many = waits.len();
        waits.retain(|w| w != what);
        if waits.is_empty() && many > 0 && self.past.placed() {
            self.show_past();
        }
    }

    /// As linhas dos eventos depois do `from` e até o `until`, prontas para a página.
    fn past_lines(&self, from: u64, until: u64) -> Vec<Line> {
        let blow = |seq: u64| {
            let e = self.table.log().iter().find(|e| e.seq == seq)?;
            e.kind.is_blow_on_things().then_some(seq)
        };
        let rows = self.table.past_rows(from, until).into_iter();
        rows.map(|r| Line {
            blow: r.seqs.iter().find_map(|&s| blow(s)),
            text: r.text,
            kind: if r.because {
                LineKind::Because
            } else {
                LineKind::Plain
            },
            more: r.more,
            open: false,
            seqs: r.seqs,
        })
        .collect()
    }

    fn show_past(&mut self) {
        let (Some(el), Some(doc)) = (self.past.el.clone(), self.stage.win.document()) else {
            return;
        };
        let from = self.table.past_from(self.past.until, SHOWN);
        self.past.lines = self.past_lines(from, self.past.until);
        self.past.shown = self.past.lines.len();
        if from > 0
            && let Some(b) = more_button(&doc)
        {
            let _ = el.append_child(&b);
            self.past.more = Some(b);
        }
        for l in &self.past.lines {
            if let Some(row) = super::row_el(&doc, l, &mut self.blows) {
                let _ = el.append_child(&row);
            }
        }
        self.refresh_log();
        // a última linha fica à vista, como ficaria na tela que não fechou
        if let Some(log) = &self.log_el {
            log.set_scroll_top(log.scroll_height());
        }
    }

    /// As linhas mais velhas entram acima das outras, sem mexer no que se lia; o foco vai para a mais nova delas.
    fn show_older(&mut self) {
        let (Some(el), Some(log), Some(doc)) = (
            self.past.el.clone(),
            self.log_el.clone(),
            self.stage.win.document(),
        ) else {
            return;
        };
        // antes de o botão sair: a altura dele também conta
        let (was, top) = (log.scroll_height(), log.scroll_top());
        if let Some(b) = self.past.more.take() {
            b.remove();
        }
        // todas, e não só até as que já estão ali: a primeira delas pode ter tomado o lugar de uma de antes
        let mut older = self.past_lines(0, self.past.until);
        older.truncate(older.len().saturating_sub(self.past.shown));
        let first = el.first_child();
        let mut last = None;
        for l in &older {
            if let Some(row) = super::row_el(&doc, l, &mut self.blows) {
                let _ = el.insert_before(&row, first.as_ref());
                last = Some(row);
            }
        }
        self.past.lines.splice(0..0, older);
        self.refresh_log();
        log.set_scroll_top(top + log.scroll_height() - was);
        if let Some(row) = last.and_then(|r| r.dyn_into::<HtmlElement>().ok()) {
            let _ = row.set_attribute("tabindex", "-1");
            let _ = row.focus_with_options(&stay_still());
        }
    }
}
