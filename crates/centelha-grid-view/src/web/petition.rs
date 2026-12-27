//! A lista dos pedidos de "Outra coisa…" na página, no que as duas telas dividem: as linhas que não trocam de lugar, o clique
//! que não vale logo depois de uma mudança, e a hora de ler de novo. As frases e as contas são de [`crate::petition`].
//!
//! Tudo o que uma pessoa escreveu entra por `set_text_content`: nunca vira HTML.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Document, Element, FocusOptions, HtmlElement, MouseEvent, PointerEvent};

use super::{by_id, listen};
use crate::petition::too_early;

/// O pedido da linha, e o que o botão dela faz.
const ID: &str = "data-pedido";
const DOES: &str = "data-faz";

/// O botão clicado de uma linha.
pub(super) struct Click {
    pub(super) id: String,
    pub(super) does: String,
    /// Quando ele foi apertado, no relógio da página.
    press: f64,
}

/// A lista na página.
pub(super) struct Panel {
    pub(super) doc: Document,
    list: Element,
    said: Option<Element>,
    /// Quando o que ela mostra mudou por último.
    changed: f64,
}

pub(super) fn now() -> f64 {
    web_sys::window()
        .and_then(|w| Some(w.performance()?.now()))
        .unwrap_or_default()
}

/// Escreve só o que mudou: a região de estado não repete o que já disse.
pub(super) fn put(el: &Element, text: &str) {
    if el.text_content().as_deref() != Some(text) {
        el.set_text_content(Some(text));
    }
}

pub(super) fn child(doc: &Document, at: &Element, tag: &str, class: &str) -> Option<HtmlElement> {
    let e: HtmlElement = doc.create_element(tag).ok()?.dyn_into().ok()?;
    if !class.is_empty() {
        e.set_class_name(class);
    }
    at.append_child(&e).ok()?;
    Some(e)
}

/// O texto de uma pessoa: na direção em que foi escrito, sem mexer no que está em volta.
pub(super) fn words(doc: &Document, at: &Element, class: &str) -> Option<HtmlElement> {
    let e = child(doc, at, "span", class)?;
    let _ = e.set_attribute("dir", "auto");
    Some(e)
}

pub(super) fn button(
    doc: &Document,
    at: &Element,
    text: &str,
    does: &str,
) -> Option<web_sys::HtmlButtonElement> {
    let b: web_sys::HtmlButtonElement = child(doc, at, "button", "btn")?.dyn_into().ok()?;
    b.set_type("button");
    b.set_text_content(Some(text));
    let _ = b.set_attribute(DOES, does);
    Some(b)
}

/// O foco que não rola a página.
pub(super) fn stay_still() -> FocusOptions {
    let still = FocusOptions::new();
    still.set_prevent_scroll(true);
    still
}

/// Leva o foco a `el`, que não faz nada: quem o tinha saiu da tela.
pub(super) fn rest_on(el: &HtmlElement) {
    let _ = el.set_attribute("tabindex", "-1");
    let _ = el.focus_with_options(&stay_still());
}

impl Panel {
    /// `act` recebe o botão clicado de cada linha.
    pub(super) fn new(doc: &Document, list: &str, said: &str, act: fn(Click)) -> Option<Self> {
        let list = by_id(doc, list)?;
        let down = Rc::new(Cell::new(0.0));
        let seen = Rc::clone(&down);
        listen(
            list.as_ref(),
            "pointerdown",
            true,
            move |e: PointerEvent| {
                seen.set(e.time_stamp());
            },
        );
        listen(list.as_ref(), "click", true, move |e: MouseEvent| {
            let on: Option<Element> = e.target().and_then(|t| t.dyn_into().ok());
            let at = |name: &str| {
                let el = on.as_ref()?.closest(&format!("[{name}]")).ok()??;
                el.get_attribute(name)
            };
            if let (Some(does), Some(id)) = (at(DOES), at(ID)) {
                // o do teclado e o do leitor de tela não têm o apertar de um ponteiro
                let press = if e.detail() == 0 {
                    e.time_stamp()
                } else {
                    down.get()
                };
                act(Click { id, does, press });
            }
        });
        Some(Self {
            doc: doc.clone(),
            list,
            said: by_id(doc, said),
            changed: f64::NEG_INFINITY,
        })
    }

    pub(super) fn say(&self, text: &str) {
        if let Some(e) = &self.said {
            put(e, text);
        }
    }

    /// O que se vê mudou.
    pub(super) fn stirred(&mut self) {
        self.changed = now();
    }

    /// O clique vinha de antes da última mudança.
    pub(super) fn too_early(&self, c: &Click) -> bool {
        too_early(c.press, self.changed)
    }

    /// A linha nova do pedido `id`, no fim da lista.
    pub(super) fn row(&self, id: &str) -> Option<HtmlElement> {
        let el = child(&self.doc, &self.list, "div", "pedido")?;
        el.set_attribute(ID, id).ok()?;
        Some(el)
    }

    /// Tira a linha. O foco que estava nela vai para a fala da lista.
    pub(super) fn drop_row(&self, el: &HtmlElement) {
        let had = self.focused(el);
        el.remove();
        if had && let Some(said) = self.said.as_ref().and_then(|s| s.dyn_ref::<HtmlElement>()) {
            rest_on(said);
        }
    }

    /// O foco está em `el`, ou dentro dele.
    pub(super) fn focused(&self, el: &Element) -> bool {
        let on = self.doc.active_element();
        on.is_some_and(|a| el.contains(Some(&a)))
    }
}

/// Chama `f` de `ms` em `ms` milissegundos com a aba à vista, e quando ela volta a ficar à vista.
pub(super) fn keep_reading(doc: &Document, ms: i32, f: fn()) {
    let of = doc.clone();
    let seen = move || {
        if !of.hidden() {
            f();
        }
    };
    let again = seen.clone();
    listen(
        doc.as_ref(),
        "visibilitychange",
        true,
        move |_: web_sys::Event| {
            again();
        },
    );
    let tick = Closure::<dyn FnMut()>::new(seen);
    if let Some(win) = doc.default_view() {
        let _ = win.set_interval_with_callback_and_timeout_and_arguments_0(
            tick.as_ref().unchecked_ref(),
            ms,
        );
    }
    tick.forget();
}
