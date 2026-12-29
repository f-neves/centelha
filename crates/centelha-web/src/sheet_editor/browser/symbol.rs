//! O símbolo grande da Centelha, na aba da ficha: o desenho do nível, e a passagem até ele quando o nível muda. Ela só pinta: a
//! ficha já fez as contas e a gravação quando ela começa.

use std::cell::Cell;

use centelha_simbolo::{PASSAGE_MS, frame, svg};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, Element};

/// O nível do símbolo, no elemento dele.
const LEVEL: &str = "data-nivel";

thread_local! {
    /// A passagem de agora: a de antes para quando este número muda.
    static TURN: Cell<u32> = const { Cell::new(0) };
}

/// O nível que o valor da Centelha dá.
pub(super) fn level(value: f64) -> u8 {
    (1..=6).rev().find(|n| f64::from(*n) <= value).unwrap_or(0)
}

/// O símbolo já pronto. O leitor de tela ouve o nível na régua ao lado.
pub(super) fn html(level: u8) -> String {
    format!(
        "<span class=\"cent-simbolo\" {LEVEL}=\"{level}\" aria-hidden=\"true\">{}</span>",
        svg(level)
    )
}

/// Leva o símbolo a `to`. No meio de uma passagem, a nova parte do nível que se tinha pedido.
pub(super) fn go(doc: &Document, to: u8) {
    let Ok(Some(el)) = doc.query_selector(".cent-simbolo") else {
        return;
    };
    let from = el.get_attribute(LEVEL).and_then(|v| v.parse::<u8>().ok());
    let from = from.unwrap_or(to);
    let Some(draw) = el.first_element_child().filter(|_| from != to) else {
        return;
    };
    let _ = el.set_attribute(LEVEL, &to.to_string());
    let turn = TURN.get().wrapping_add(1);
    TURN.set(turn);
    let still = web_sys::window()
        .and_then(|w| {
            w.match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .is_some_and(|m| m.matches());
    if still {
        draw.set_inner_html(&frame(from, to, 1.0));
    } else {
        next(Passage {
            draw,
            from,
            to,
            turn,
            start: None,
        });
    }
}

struct Passage {
    draw: Element,
    from: u8,
    to: u8,
    turn: u32,
    start: Option<f64>,
}

/// Pede o próximo quadro. A passagem para no fim, quando outra começa, ou quando a ficha se redesenha sem ela.
fn next(mut p: Passage) {
    let Some(win) = web_sys::window() else { return };
    let cb = Closure::once_into_js(move |now: f64| {
        if TURN.get() != p.turn || !p.draw.is_connected() {
            return;
        }
        let start = *p.start.get_or_insert(now);
        let t = (now - start) / PASSAGE_MS;
        p.draw.set_inner_html(&frame(p.from, p.to, t));
        if t < 1.0 {
            next(p);
        }
    });
    let _ = win.request_animation_frame(cb.unchecked_ref());
}
