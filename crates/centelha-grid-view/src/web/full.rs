//! O tabuleiro em tela cheia, nas três páginas: o bloco inteiro (`.grid-jogo`, o palco com os botões e as falas) cobre a
//! janela pelo CSS (`data-cheia`), e a tela cheia do navegador entra por cima quando ele a tem. No iPhone ela só existe para
//! vídeo, e o CSS faz tudo. O botão vem desligado no HTML, e é este módulo que o liga.

use std::cell::Cell;

use js_sys::{Array, Function, Object, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, FocusOptions, HtmlElement};

use super::{by_id, listen};
use crate::ids;

/// O bloco em tela cheia.
const FULL: &str = "data-cheia";
/// O que ele cobre e que se desligou por isso.
const COVERED: &str = "data-cheia-coberto";
/// O que nunca se desliga. A gaveta fechada o CSS já tira da página, e aberta ela se usa.
const LEFT: &str = "dialog, script, style, template, .grid-gaveta";
const EXIT: &str = "Sair da tela cheia";

thread_local! {
    /// Onde a página estava rolada antes de entrar.
    static SCROLL: Cell<f64> = const { Cell::new(0.0) };
}

/// Liga o botão que vem desligado no palco `stage` da página.
pub(super) fn mount(doc: &Document, stage: &str) {
    let Some(button) =
        by_id(doc, stage).and_then(|s| s.query_selector(".grid-cheia").ok().flatten())
    else {
        return;
    };
    let _ = button.remove_attribute("disabled");
    listen(button.as_ref(), "click", true, |_: web_sys::Event| {
        if let Some((_, block)) = block() {
            if block.has_attribute(FULL) {
                leave();
            } else {
                enter(&block);
            }
        }
    });
    listen(
        doc.as_ref(),
        "fullscreenchange",
        true,
        |_: web_sys::Event| {
            let Some((doc, block)) = block() else { return };
            if native(&doc).is_none() {
                // o navegador saiu, pedido daqui ou por conta própria: o Esc, o gesto de voltar, a troca de aba
                close();
            } else if block.has_attribute(FULL) {
                // o Esc chega à página, que solta a peça antes de sair; segurar o Esc sai sempre
                keyboard(&doc, "lock", &Array::of1(&Array::of1(&"Escape".into())));
            } else {
                // quem clicou duas vezes já saiu
                call(&doc, "exitFullscreen", &Array::new());
            }
        },
    );
}

/// O Esc sem nada para soltar. Com um diálogo aberto, a tecla é dele.
pub(super) fn escape() {
    let dialog = block().and_then(|(doc, _)| doc.query_selector("dialog[open]").ok().flatten());
    if dialog.is_none() {
        leave();
    }
}

fn leave() {
    if let Some((doc, _)) = block()
        && native(&doc).is_some()
    {
        // a página só volta ao lugar no `fullscreenchange`: antes dele ela não tem o que rolar
        return call(&doc, "exitFullscreen", &Array::new());
    }
    close();
}

fn enter(block: &Element) {
    if let Some(win) = web_sys::window() {
        SCROLL.set(win.scroll_y().unwrap_or(0.0));
    }
    let _ = block.set_attribute(FULL, "");
    label(block, EXIT);
    cover(block);
    let options = Object::new();
    let _ = Reflect::set(&options, &"navigationUI".into(), &"hide".into());
    // quem a pede é o artigo, que tem o tabuleiro e a gaveta dos painéis
    let whole = block.closest("article").ok().flatten();
    call(
        whole.as_ref().unwrap_or(block),
        "requestFullscreen",
        &Array::of1(&options),
    );
}

/// O que o bloco cobre sai do Tab e do leitor de tela. Os diálogos ficam: eles abrem por cima.
fn cover(block: &Element) {
    let mut inner = block.clone();
    while let Some(parent) = inner.parent_element() {
        let mut next = parent.first_element_child();
        while let Some(e) = next {
            if e != inner && !e.has_attribute("inert") && !e.matches(LEFT).unwrap_or(true) {
                let _ = e.set_attribute("inert", "");
                let _ = e.set_attribute(COVERED, "");
            }
            next = e.next_element_sibling();
        }
        if parent.tag_name() == "BODY" {
            break;
        }
        inner = parent;
    }
}

fn uncover(doc: &Document) {
    while let Ok(Some(e)) = doc.query_selector(&format!("[{COVERED}]")) {
        let _ = e.remove_attribute("inert");
        let _ = e.remove_attribute(COVERED);
    }
}

fn keyboard(doc: &Document, name: &str, args: &Array) {
    let nav = doc.default_view().map(|w| w.navigator());
    if let Some(k) = nav.and_then(|n| Reflect::get(&n, &"keyboard".into()).ok()) {
        call(&k, name, args);
    }
}

/// A página como estava: o bloco no lugar, a rolagem e o foco no botão.
fn close() {
    let Some((doc, block)) = block() else {
        return;
    };
    if !block.has_attribute(FULL) {
        return;
    }
    let _ = block.remove_attribute(FULL);
    #[cfg(feature = "mesa")]
    super::drawer::forget(&doc);
    uncover(&doc);
    keyboard(&doc, "unlock", &Array::new());
    if let Some(button) = label(&block, ids::FULL_ENTER) {
        let still = FocusOptions::new();
        still.set_prevent_scroll(true);
        let _ = button.focus_with_options(&still);
    }
    if let Some(win) = web_sys::window() {
        // de uma vez: a página rola macio, e aqui ela só volta ao lugar
        let to = Object::new();
        let _ = Reflect::set(&to, &"top".into(), &SCROLL.get().into());
        let _ = Reflect::set(&to, &"behavior".into(), &"instant".into());
        call(&win, "scrollTo", &Array::of1(&to));
    }
}

fn block() -> Option<(Document, Element)> {
    let doc = web_sys::window()?.document()?;
    let block = doc.query_selector(".grid-jogo").ok()??;
    Some((doc, block))
}

fn label(block: &Element, text: &str) -> Option<HtmlElement> {
    let button = block.query_selector(".grid-cheia").ok()??;
    button.set_text_content(Some(text));
    button.dyn_into().ok()
}

fn native(doc: &Document) -> Option<JsValue> {
    let el = Reflect::get(doc, &"fullscreenElement".into()).ok()?;
    (!el.is_null() && !el.is_undefined()).then_some(el)
}

/// Chama `name` em `on`, se ele existe. A recusa do navegador não é erro: o CSS já cobre a janela.
fn call(on: &JsValue, name: &str, args: &Array) {
    let Some(f) = Reflect::get(on, &name.into())
        .ok()
        .and_then(|f| f.dyn_into::<Function>().ok())
    else {
        return;
    };
    if let Ok(p) = Reflect::apply(&f, on, args)
        && let Ok(p) = p.dyn_into::<Promise>()
    {
        let quiet = Closure::once_into_js(|_: JsValue| {});
        let _ = Reflect::apply(
            &Function::from(Reflect::get(&p, &"catch".into()).unwrap_or_default()),
            &p,
            &Array::of1(&quiet),
        );
    }
}
