//! A barra do caminho traçado, por cima do tabuleiro, nas duas telas do combate: "Traçar caminho", "Ir" e "Limpar caminho",
//! e o "Saltar para baixo", que vale para o próximo clique.
//! "Ir" e "Limpar" ficam no lugar mesmo sem ponto nenhum, apagados: o segundo clique de um clique duplo cai num botão que nada
//! faz, e não no tabuleiro.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, FocusOptions};

use super::stage::Stage;
use super::{by_id, listen};

/// O que o botão pede.
#[derive(Clone, Copy)]
pub(super) enum Act {
    Toggle,
    Go,
    Clear,
    Jump,
}

pub(super) fn wire(doc: &Document, ids: [&str; 5], act: fn(Act)) {
    let [_, toggle, go, clear, jump] = ids;
    let acts = [
        (toggle, Act::Toggle),
        (go, Act::Go),
        (clear, Act::Clear),
        (jump, Act::Jump),
    ];
    for (id, what) in acts {
        if let Some(b) = by_id(doc, id) {
            listen(b.as_ref(), "click", true, move |_: web_sys::Event| {
                act(what);
            });
            // o segundo clique de um clique duplo cai no botão já apagado, e não tira o foco do tabuleiro
            listen(b.as_ref(), "mousedown", false, |e: web_sys::Event| {
                let off = e
                    .current_target()
                    .and_then(|t| t.dyn_into::<Element>().ok())
                    .and_then(|b| b.get_attribute("aria-disabled"));
                if off.as_deref() == Some("true") {
                    e.prevent_default();
                }
            });
        }
    }
}

/// Escreve a barra. `piece` é a peça que pode traçar um caminho agora; sem ela, a barra some e o modo se desliga.
pub(super) fn show(stage: &mut Stage, ids: [&str; 5], piece: Option<u32>) {
    stage.allow_way(piece);
    let Some(doc) = stage.win.document() else {
        return;
    };
    let on = |yes: bool| if yes { "true" } else { "false" };
    let [bar, toggle, go, clear, jump] = ids;
    if let Some(e) = by_id(&doc, bar) {
        let _ = e.toggle_attribute_with_force("hidden", piece.is_none());
    }
    if let Some(e) = by_id(&doc, toggle) {
        let _ = e.set_attribute("aria-pressed", on(stage.tracing()));
    }
    if let Some(e) = by_id(&doc, jump) {
        let _ = e.set_attribute("aria-pressed", on(stage.jumping()));
        // no mapa plano não há de onde saltar
        let _ = e.toggle_attribute_with_force("hidden", stage.board.ground().is_none());
    }
    let none = stage.way().path().is_empty();
    for id in [go, clear] {
        if let Some(e) = by_id(&doc, id) {
            // `disabled` tiraria o foco de quem o aperta pelo teclado
            let _ = e.set_attribute("aria-disabled", on(none));
        }
    }
}

/// O foco volta ao tabuleiro.
pub(super) fn focus(stage: &Stage) {
    let still = FocusOptions::new();
    still.set_prevent_scroll(true);
    let _ = stage.canvas().focus_with_options(&still);
}
