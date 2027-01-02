//! A barra do caminho traçado, por cima do tabuleiro, nas duas telas do combate: "Traçar caminho", "Ir" e "Limpar caminho",
//! o "Saltar para baixo", que vale para o próximo clique, e, a quem escala, "Na parede" e "No teto", onde o clique escolhe o lugar.
//! "Ir" e "Limpar" ficam no lugar mesmo sem ponto nenhum, apagados: o segundo clique de um clique duplo cai num botão que nada
//! faz, e não no tabuleiro.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, FocusOptions};

use super::climb::{Ground, Up};
use super::stage::Stage;
use super::{by_id, listen};

/// O que o botão pede.
#[derive(Clone, Copy)]
pub(super) enum Act {
    Toggle,
    Go,
    Clear,
    Jump,
    Up(Up),
}

pub(super) fn wire(doc: &Document, ids: [&str; 7], act: fn(Act)) {
    let [_, toggle, go, clear, jump, wall, ceiling] = ids;
    let acts = [
        (toggle, Act::Toggle),
        (go, Act::Go),
        (clear, Act::Clear),
        (jump, Act::Jump),
        (wall, Act::Up(Up::Wall)),
        (ceiling, Act::Up(Up::Ceiling)),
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
pub(super) fn show(stage: &mut Stage, ids: [&str; 7], piece: Option<u32>, ground: Ground<'_>) {
    stage.allow_way(piece);
    let who = piece.and_then(|_| stage.climber(ground));
    stage.allow_climb(who, ground.1);
    let Some(doc) = stage.win.document() else {
        return;
    };
    let on = |yes: bool| if yes { "true" } else { "false" };
    let [bar, toggle, go, clear, jump, wall, ceiling] = ids;
    // fora do chão não se traça nem se salta: o caminho se acha de um clique só
    let up = who.is_some_and(|w| w.up);
    if let Some(e) = by_id(&doc, bar) {
        let _ = e.toggle_attribute_with_force("hidden", piece.is_none());
    }
    if let Some(e) = by_id(&doc, toggle) {
        let _ = e.set_attribute("aria-pressed", on(stage.tracing()));
        let _ = e.toggle_attribute_with_force("hidden", up);
    }
    if let Some(e) = by_id(&doc, jump) {
        let _ = e.set_attribute("aria-pressed", on(stage.jumping()));
        // no mapa plano não há de onde saltar
        let _ = e.toggle_attribute_with_force("hidden", up || stage.board.ground().is_none());
    }
    let climbs = [
        (wall, Up::Wall, who.is_some()),
        (ceiling, Up::Ceiling, who.is_some_and(|w| w.ceiling)),
    ];
    for (id, way, can) in climbs {
        if let Some(e) = by_id(&doc, id) {
            let _ = e.set_attribute("aria-pressed", on(stage.up() == Some(way)));
            let _ = e.toggle_attribute_with_force("hidden", !can);
        }
    }
    let none = stage.way().path().is_empty() && stage.plan().is_none();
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
