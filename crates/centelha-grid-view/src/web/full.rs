//! O tabuleiro em tela cheia, nas três páginas: o bloco inteiro (`.grid-jogo`, o palco com os botões e as falas) cobre a
//! janela pelo CSS (`data-cheia`), e a tela cheia do navegador entra por cima quando ele a tem. No iPhone ela só existe para
//! vídeo, e o CSS faz tudo. O botão nasce aqui: sem este módulo ligado, ele não aparece.

use std::cell::Cell;

use js_sys::{Array, Function, Object, Promise, Reflect};
use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, FocusOptions, HtmlElement};

use super::{by_id, listen};

/// O bloco em tela cheia.
const FULL: &str = "data-cheia";
const ENTER: &str = "Tela cheia";
const EXIT: &str = "Sair da tela cheia";

thread_local! {
    /// Onde a página estava rolada antes de entrar.
    static SCROLL: Cell<f64> = const { Cell::new(0.0) };
}

/// Põe o botão no canto do palco `stage`.
pub(super) fn mount(doc: &Document, stage: &str) {
    let Some(stage) = by_id(doc, stage) else {
        return;
    };
    let Ok(button) = doc.create_element("button") else {
        return;
    };
    let _ = button.set_attribute("type", "button");
    button.set_class_name("btn grid-cheia");
    button.set_text_content(Some(ENTER));
    let _ = stage.append_child(&button);
    listen(button.as_ref(), "click", true, |_: web_sys::Event| {
        if let Some((doc, block)) = block() {
            if block.has_attribute(FULL) {
                leave();
            } else {
                enter(&doc, &block);
            }
        }
    });
    // o navegador saiu por conta própria: o Esc, o gesto de voltar, a troca de aba
    listen(
        doc.as_ref(),
        "fullscreenchange",
        true,
        |_: web_sys::Event| {
            if block().is_some_and(|(doc, _)| native(&doc).is_none()) {
                close();
            }
        },
    );
}

/// Sai da tela cheia, se ela está ligada.
pub(super) fn leave() {
    if let Some((doc, _)) = block()
        && native(&doc).is_some()
    {
        // a página só volta ao lugar no `fullscreenchange`: antes dele ela não tem o que rolar
        return call(&doc, "exitFullscreen", &Array::new());
    }
    close();
}

fn enter(doc: &Document, block: &Element) {
    if let Some(win) = web_sys::window() {
        SCROLL.set(win.scroll_y().unwrap_or(0.0));
    }
    let _ = block.set_attribute(FULL, "");
    label(block, EXIT);
    let options = Object::new();
    let _ = Reflect::set(&options, &"navigationUI".into(), &"hide".into());
    call(block, "requestFullscreen", &Array::of1(&options));
    // com ela, o Esc chega à página, que solta a peça antes de sair; segurar o Esc sai sempre
    if let Some(keyboard) = doc
        .default_view()
        .and_then(|w| Reflect::get(&w.navigator(), &"keyboard".into()).ok())
    {
        call(
            &keyboard,
            "lock",
            &Array::of1(&Array::of1(&"Escape".into())),
        );
    }
}

/// A página como estava: o bloco no lugar, a rolagem e o foco no botão.
fn close() {
    let Some((_, block)) = block() else { return };
    if !block.has_attribute(FULL) {
        return;
    }
    let _ = block.remove_attribute(FULL);
    if let Some(button) = label(&block, ENTER) {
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
