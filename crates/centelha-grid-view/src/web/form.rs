//! A caixa de números na página, nas duas telas do combate: o golpe na porta e, na do Mestre, os números dela. Abre no lugar do
//! menu, como a de "Outra coisa…". O que ela pergunta e o que os números viram é de [`crate::breach`].

use centelha_grid::board::Intent;
#[cfg(feature = "mestre")]
use centelha_grid::{board::Board, map::Map};
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlSelectElement,
    KeyboardEvent, MouseEvent,
};

use super::listen;
use super::menu::beside;
use super::petition::{DOES, button, child, put};
use super::stay_still;
use crate::breach::{Field, Form};

const SEND: &str = "mandar";
const CHOOSE: &str = "Escolha…";

enum Input {
    Number(HtmlInputElement),
    Choice(HtmlSelectElement),
}

impl Input {
    fn value(&self) -> String {
        match self {
            Self::Number(e) => e.value(),
            // a primeira é a que pede a escolha
            Self::Choice(e) => (e.selected_index() - 1).to_string(),
        }
    }
}

/// A caixa, uma só na página, que cada menu refaz.
pub(super) struct FormBox {
    el: HtmlElement,
    canvas: HtmlCanvasElement,
    form: Option<Form>,
    inputs: Vec<Input>,
    said: Option<HtmlElement>,
}

impl FormBox {
    /// `act` recebe se a pessoa manda (`true`) ou volta.
    pub(super) fn mount(canvas: &HtmlCanvasElement, act: fn(bool)) -> Option<Self> {
        let doc = canvas.owner_document()?;
        let block = canvas.closest(".grid-jogo").ok()??;
        let el = child(&doc, &block, "div", "grid-pedir")?;
        el.set_hidden(true);
        let _ = el.set_attribute("role", "dialog");
        let _ = el.set_attribute("data-numeros", "");
        listen(el.as_ref(), "keydown", false, move |e: KeyboardEvent| {
            let on = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok());
            match e.key().as_str() {
                "Escape" => act(false),
                "Enter" if on.is_some() => act(true),
                _ => return,
            }
            // o Esc da página soltaria a peça escolhida
            e.prevent_default();
            e.stop_propagation();
        });
        listen(el.as_ref(), "click", true, move |e: MouseEvent| {
            let on = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            let does = on.and_then(|b| b.closest(&format!("[{DOES}]")).ok()?);
            if let Some(does) = does.and_then(|b| b.get_attribute(DOES)) {
                act(does == SEND);
            }
        });
        Some(Self {
            el,
            canvas: canvas.clone(),
            form: None,
            inputs: Vec::new(),
            said: None,
        })
    }

    /// Abre `form` ao lado de `spot`, com `who` embaixo do título, se ela é de um gesto da peça, e o foco no primeiro campo.
    pub(super) fn show(&mut self, form: Form, who: &str, spot: (f64, f64)) {
        let Some(doc) = self.el.owner_document() else {
            return;
        };
        self.el.set_text_content(None);
        self.inputs.clear();
        let _ = self.el.set_attribute("aria-label", &form.title);
        if self.fill(&doc, &form, who).is_none() {
            return;
        }
        self.form = Some(form);
        self.el.set_hidden(false);
        beside(&self.el, spot);
        if let Some(Input::Number(first)) = self.inputs.first() {
            let _ = first.focus_with_options(&stay_still());
            first.select();
        }
    }

    fn fill(&mut self, doc: &Document, form: &Form, who: &str) -> Option<()> {
        let head = child(doc, &self.el, "div", "grid-menu-topo")?;
        child(doc, &head, "div", "grid-menu-nome")?.set_text_content(Some(&form.title));
        if form.of_the_piece() {
            child(doc, &head, "div", "grid-menu-quem")?.set_text_content(Some(who));
        }
        child(doc, &self.el, "p", "grid-pedir-fala")?.set_text_content(Some(form.note));
        for f in &form.fields {
            let label = child(doc, &self.el, "label", "")?;
            let name = child(doc, &label, "span", "")?;
            self.inputs.push(match f {
                Field::Number { label: text, value } => {
                    name.set_text_content(Some(text));
                    let e: HtmlInputElement = child(doc, &label, "input", "")?.dyn_into().ok()?;
                    e.set_type("number");
                    e.set_value(value);
                    for (k, v) in [("min", "0"), ("step", "1"), ("inputmode", "numeric")] {
                        let _ = e.set_attribute(k, v);
                    }
                    Input::Number(e)
                }
                Field::Choice {
                    label: text,
                    options,
                } => {
                    name.set_text_content(Some(text));
                    let e: HtmlSelectElement = child(doc, &label, "select", "")?.dyn_into().ok()?;
                    for o in std::iter::once(&CHOOSE).chain(*options) {
                        child(doc, &e, "option", "")?.set_text_content(Some(o));
                    }
                    Input::Choice(e)
                }
            });
        }
        let foot = child(doc, &self.el, "div", "grid-pedir-pe")?;
        button(doc, &foot, form.go, SEND)?;
        button(doc, &foot, "Voltar", "voltar")?;
        let said = child(doc, &self.el, "p", "grid-pedir-fala")?;
        let _ = said.set_attribute("role", "status");
        self.said = Some(said);
        Some(())
    }

    /// A porta mudou com a caixa aberta: ela o diz, e nada se manda desta vez.
    #[cfg(feature = "mestre")]
    pub(super) fn renewed(&mut self, board: &Board, map: &Map) -> bool {
        let told = self.form.as_mut().and_then(|f| f.renew(board, map));
        if let Some(t) = &told {
            self.say(t);
        }
        told.is_some()
    }

    /// O que os números de agora pedem. O que falta se diz na caixa.
    pub(super) fn intent(&self) -> Option<Intent> {
        let said: Vec<String> = self.inputs.iter().map(Input::value).collect();
        match self.form.as_ref()?.intent(&said) {
            Ok(i) => Some(i),
            Err(why) => {
                self.say(&why);
                None
            }
        }
    }

    pub(super) fn say(&self, text: &str) {
        if let Some(e) = &self.said {
            put(e, text);
        }
    }

    /// Fecha a caixa e devolve o foco ao tabuleiro.
    pub(super) fn close(&mut self) {
        if self.form.take().is_some() {
            self.el.set_hidden(true);
            let _ = self.canvas.focus_with_options(&stay_still());
        }
    }
}
