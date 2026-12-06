//! A ficha, fatia 11 (parte 2): o balão da conta dos Derivados.
//!
//! Port do "popover de cálculo" de `src/lib/ficha-engine.ts` do site atual:
//! passar o mouse num valor com `data-calc` mostra a frase num `.calcpop`
//! (criado na primeira vez, no fim do `<body>`), embaixo do valor e 120 px à
//! esquerda dele, sem sair da tela; tirar o mouse esconde. Como no site atual,
//! só o mouse abre: no celular, o toque abre pelo `mouseover` que o navegador
//! simula, e o toque fora fecha pelo `mouseout`. A frase entra como texto.

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement};

use super::listen;

/// O `[data-calc]` mais próximo do alvo do evento.
fn calc_of(event: &web_sys::Event) -> Option<Element> {
    event
        .target()
        .and_then(|t| t.dyn_into::<Element>().ok())
        .and_then(|t| t.closest("[data-calc]").ok().flatten())
}

/// Os dois ouvintes no documento.
pub(super) fn bind(document: &Document) {
    let pop: Rc<RefCell<Option<HtmlElement>>> = Rc::new(RefCell::new(None));
    let doc = document.clone();
    let slot_over = pop.clone();
    listen(document, "mouseover", move |event| {
        let Some(target) = calc_of(&event) else {
            return;
        };
        let text = target.get_attribute("data-calc").unwrap_or_default();
        if text.is_empty() {
            return;
        }
        let mut slot = slot_over.borrow_mut();
        if slot.is_none() {
            let made = doc
                .create_element("div")
                .ok()
                .and_then(|x| x.dyn_into::<HtmlElement>().ok());
            if let (Some(made), Some(body)) = (made, doc.body()) {
                made.set_class_name("calcpop");
                let _ = body.append_child(&made);
                *slot = Some(made);
            }
        }
        let (Some(card), Some(win)) = (slot.as_ref(), web_sys::window()) else {
            return;
        };
        card.set_text_content(Some(&text));
        let style = card.style();
        let _ = style.set_property("display", "block");
        let rect = target.get_bounding_client_rect();
        let sx = win.scroll_x().unwrap_or(0.0);
        let sy = win.scroll_y().unwrap_or(0.0);
        let width = doc
            .document_element()
            .map_or(0.0, |root| f64::from(root.client_width()));
        let left = (sx + rect.left() - 120.0).min(sx + width - 288.0).max(8.0);
        let _ = style.set_property("left", &format!("{left}px"));
        let _ = style.set_property("top", &format!("{}px", sy + rect.bottom() + 4.0));
    });
    listen(document, "mouseout", move |event| {
        if calc_of(&event).is_some()
            && let Some(card) = pop.borrow().as_ref()
        {
            let _ = card.style().set_property("display", "none");
        }
    });
}
