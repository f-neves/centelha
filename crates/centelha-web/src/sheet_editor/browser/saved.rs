//! A ficha salva (`personagem/`, tarefa 071, F4a): a ficha vem do banco pelo pacote da conta, e a ilha só a mostra.
//!
//! A ponte entre os dois pacotes é o DOM, sem código em comum: a tela da conta (`centelha_telas::personagem`)
//! grava a ficha em `<script type="application/json" id="ficha-salva">` (pelo `textContent`) e dispara
//! `centelha:ficha-salva` na janela. A ilha pode hidratar antes ou depois disso: lê o elemento se ele já existe e,
//! se não, espera o evento. Com `data-ficha="salva"` na página, a ilha não lê nem grava o `localStorage` da
//! `ficha/` nem o `#p=` do endereço.
//!
//! Andaime da fatia 1 (diferença temporária): a ficha fica parada por uma trava única ([`lock`]): os campos
//! desligados, os cliques de edição barrados e Importar, Resetar e os botões de rolar escondidos. A fatia 2 troca a
//! trava pelo `readOnly` ponto a ponto do `montarFicha` do site atual.

use std::cell::RefCell;
use std::rc::Rc;

use leptos::serde_json::{self, Value};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, Element, Event, HtmlElement};

/// O elemento com a ficha salva.
pub(super) const DATA_ID: &str = "ficha-salva";
/// O evento que avisa que a ficha chegou.
pub(super) const EVENT: &str = "centelha:ficha-salva";
/// A marca da página da ficha salva.
const MARK: &str = "[data-ficha=\"salva\"]";
/// O que continua respondendo ao clique com a trava: as abas, as seções que abrem e fecham, os Derivados, o
/// "Expandir todos", o menu do celular, os links e o rolador da aba Rolar.
const ALLOWED: &str = ".ftab-bar, .barh-tog, #deriv-toggle, #cam-all, #fx-mais, summary, a[href], .rolador";

/// A página é a da ficha salva?
pub(super) fn is_saved(doc: &Document) -> bool {
    doc.query_selector(MARK).ok().flatten().is_some()
}

/// A ficha do elemento, se ele já existe: `Some(None)` quando a ficha está vazia (a ficha em branco).
fn read(doc: &Document) -> Option<Option<Value>> {
    let text = doc.get_element_by_id(DATA_ID)?.text_content()?;
    Some(serde_json::from_str::<Value>(&text).ok().filter(Value::is_object))
}

/// Chama `f` com a ficha: já, se o elemento existe; senão, no primeiro `centelha:ficha-salva`.
pub(super) fn when_ready(doc: &Document, f: impl FnOnce(&Document, Option<Value>) + 'static) {
    if let Some(sheet) = read(doc) {
        f(doc, sheet);
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let pending = Rc::new(RefCell::new(Some(f)));
    let document = doc.clone();
    let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
        let Some(sheet) = read(&document) else {
            return;
        };
        if let Some(f) = pending.borrow_mut().take() {
            f(&document, sheet);
        }
    });
    let _ = window.add_event_listener_with_callback(EVENT, listener.as_ref().unchecked_ref());
    listener.forget();
}

fn closest(target: Option<web_sys::EventTarget>, selector: &str) -> bool {
    target
        .and_then(|t| t.dyn_into::<Element>().ok())
        .and_then(|e| e.closest(selector).ok().flatten())
        .is_some()
}

fn hide(el: &Element) {
    if let Some(h) = el.dyn_ref::<HtmlElement>() {
        let _ = h.style().set_property("display", "none");
    }
}

/// A trava do andaime: nada na ficha muda pela mão de quem lê.
pub(super) fn lock(doc: &Document) {
    for id in ["f-import", "f-reset", "f-file"] {
        if let Some(e) = doc.get_element_by_id(id) {
            hide(&e);
        }
    }
    if let Ok(list) = doc.query_selector_all(".rollv") {
        for i in 0..list.length() {
            if let Some(e) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                hide(&e);
            }
        }
    }
    let Some(wrap) = doc.query_selector(MARK).ok().flatten() else {
        return;
    };
    if let Ok(list) = wrap.query_selector_all("input, select, textarea:not([data-campo])") {
        for i in 0..list.length() {
            if let Some(e) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                if e.closest(".rolador").ok().flatten().is_none() {
                    let _ = e.set_attribute("disabled", "");
                }
            }
        }
    }
    // os cliques de edição e qualquer digitação ou troca, na captura, antes das ligações da ilha
    let block = |kind: &str, check: bool| {
        let f = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            if closest(e.target(), ".rolador") || (check && closest(e.target(), ALLOWED)) {
                return;
            }
            e.prevent_default();
            e.stop_immediate_propagation();
        });
        let _ = wrap.add_event_listener_with_callback_and_bool(kind, f.as_ref().unchecked_ref(), true);
        f.forget();
    };
    block("click", true);
    block("beforeinput", false);
    block("input", false);
    block("change", false);
}
