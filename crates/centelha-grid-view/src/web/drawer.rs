//! A gaveta da tela cheia, nas duas telas do combate: os painéis que na página ficam embaixo do tabuleiro. Eles não mudam
//! de lugar no documento: o bloco que os envolve é que passa, pelo CSS, para o lado ou para o pé da janela, e o tabuleiro
//! fica com o que sobra. Fechada, na tela cheia, o CSS a tira da página: nem o Tab nem o leitor de tela a alcançam.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, FocusOptions, HtmlElement, KeyboardEvent, PointerEvent};

use super::{by_id, listen};
use crate::ids;

/// No bloco do tabuleiro: a gaveta está aberta.
const OPEN: &str = "data-gaveta";
/// Num botão dela: o `id` do título para onde ela rola.
const GOES: &str = "data-ir";
/// Quanto a faixa do alto se arrasta para fechar, em pixels.
const SWIPE_PX: f64 = 40.0;

pub(super) fn mount(doc: &Document) {
    let (Some(button), Some(drawer)) = (by_id(doc, ids::DRAWER_OPEN), by_id(doc, ids::DRAWER))
    else {
        return;
    };
    let of = doc.clone();
    listen(button.as_ref(), "click", true, move |_: web_sys::Event| {
        open(&of);
    });
    let of = doc.clone();
    listen(drawer.as_ref(), "click", true, move |e: web_sys::Event| {
        let on = |s: &str| {
            let t: Element = e.target()?.dyn_into().ok()?;
            t.closest(s).ok()?
        };
        if on(".gaveta-fecha").is_some() {
            shut(&of);
        } else if let Some(id) = on("[data-ir]").and_then(|b| b.get_attribute(GOES)) {
            go(&of, &id);
        }
    });
    if let Ok(Some(top)) = drawer.query_selector(".gaveta-topo") {
        swipe(doc, &top);
    }
    // antes do Esc da página, que ouve na janela e soltaria a peça: com a gaveta aberta a tecla é dela, também num campo de
    // número, e com um diálogo aberto é dele. O menu do tabuleiro não deixa o Esc dele chegar aqui
    let of = doc.clone();
    listen(doc.as_ref(), "keydown", true, move |e: KeyboardEvent| {
        let dialog = || matches!(of.query_selector("dialog[open]"), Ok(Some(_)));
        if e.key() == "Escape" && (dialog() || shut(&of)) {
            e.stop_propagation();
        }
    });
}

/// Aberta agora?
pub(super) fn is_open(doc: &Document) -> bool {
    block(doc).is_some_and(|b| b.has_attribute(OPEN))
}

/// A tela cheia acabou: os painéis são outra vez os da página.
pub(super) fn forget(doc: &Document) {
    mark(doc, false);
}

fn block(doc: &Document) -> Option<Element> {
    doc.query_selector(".grid-jogo[data-cheia]").ok()?
}

fn mark(doc: &Document, on: bool) {
    if let Ok(Some(b)) = doc.query_selector(".grid-jogo") {
        let _ = b.toggle_attribute_with_force(OPEN, on);
    }
    if let Some(b) = by_id(doc, ids::DRAWER_OPEN) {
        let _ = b.set_attribute("aria-expanded", if on { "true" } else { "false" });
    }
}

/// O foco vai para o botão de fechar: nunca para um que mexe na mesa.
fn open(doc: &Document) {
    let Some(drawer) = by_id(doc, ids::DRAWER).filter(|_| block(doc).is_some()) else {
        return;
    };
    mark(doc, true);
    focus(drawer.query_selector(".gaveta-fecha").ok().flatten());
}

/// Na tela cheia, abre a gaveta no título `id`. Falso fora dela, onde os painéis são os da página.
#[cfg(feature = "mestre")]
pub(super) fn show(doc: &Document, id: &str) -> bool {
    if block(doc).is_none() {
        return false;
    }
    open(doc);
    go(doc, id);
    true
}

/// Onde estão os painéis agora, para quem não os vê.
#[cfg(feature = "jogador")]
pub(super) fn place(doc: &Document) -> &'static str {
    if block(doc).is_some() {
        "no painel do botão “Fita”"
    } else {
        "embaixo do tabuleiro"
    }
}

/// Fecha, e o foco volta ao botão que abre. Diz se ela estava aberta.
fn shut(doc: &Document) -> bool {
    if !is_open(doc) {
        return false;
    }
    mark(doc, false);
    focus(by_id(doc, ids::DRAWER_OPEN));
    true
}

fn focus(e: Option<Element>) {
    if let Some(e) = e.and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let still = FocusOptions::new();
        still.set_prevent_scroll(true);
        let _ = e.focus_with_options(&still);
    }
}

/// Rola a gaveta, e só ela, até o título `id` ficar logo embaixo da faixa do alto.
fn go(doc: &Document, id: &str) {
    let (Some(drawer), Some(to)) = (by_id(doc, ids::DRAWER), by_id(doc, id)) else {
        return;
    };
    if let Ok(Some(top)) = drawer.query_selector(".gaveta-topo") {
        let by = to.get_bounding_client_rect().top() - top.get_bounding_client_rect().bottom();
        drawer.set_scroll_top(drawer.scroll_top() + by as i32);
    }
}

/// Arrastar a faixa do alto para fora fecha: para baixo, se a gaveta sobe do pé da janela, ou para a direita.
fn swipe(doc: &Document, top: &Element) {
    let from = Rc::new(Cell::new(None::<(f64, f64)>));
    let at = |e: &PointerEvent| (f64::from(e.client_x()), f64::from(e.client_y()));
    let start = Rc::clone(&from);
    listen(top.as_ref(), "pointerdown", true, move |e: PointerEvent| {
        start.set(e.is_primary().then(|| at(&e)));
    });
    let (of, start, top) = (doc.clone(), Rc::clone(&from), top.clone());
    listen(doc.as_ref(), "pointerup", true, move |e: PointerEvent| {
        let Some((x, y)) = start.take().filter(|_| e.is_primary()) else {
            return;
        };
        let to = at(&e);
        let foot = top.get_bounding_client_rect().left() < 40.0;
        if (if foot { to.1 - y } else { to.0 - x }) > SWIPE_PX {
            shut(&of);
        }
    });
    listen(
        doc.as_ref(),
        "pointercancel",
        true,
        move |_: PointerEvent| {
            from.set(None);
        },
    );
}
