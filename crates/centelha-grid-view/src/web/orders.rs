//! As ordens das peças por cima do tabuleiro (tarefa 145): a linha tracejada de por onde cada uma quer ir, e, encostado na
//! peça escolhida, sob o ponteiro ou com o foco do teclado, o botão de parar, ou o que ela vai fazer, para quem não pode
//! pará-la. As duas telas do combate usam.
//!
//! Fica numa camada própria do palco: a dos rótulos é escondida do leitor de tela, e aqui há botões.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, EventTarget, HtmlElement};

use super::stage::Stage;
use crate::num::fixed;
use crate::orders::{Shown, beside};

const SVG: &str = "http://www.w3.org/2000/svg";
/// O que marca o botão ou o texto à vista. Os outros ficam na página sem aparecer, ao alcance do Tab.
const SHOWN: &str = "data-mostra";

/// O que aconteceu na camada.
pub(super) enum Act {
    /// O botão da peça foi clicado.
    Stop(u32),
    /// O ponteiro saiu de um botão, para este lugar.
    Left(Option<EventTarget>),
    /// O foco do teclado entrou num botão, ou saiu dele.
    Focus,
}

/// Se `to` está num botão da camada.
pub(super) fn holds(to: Option<EventTarget>) -> bool {
    to.and_then(|t| t.dyn_into::<Element>().ok())
        .is_some_and(|t| t.has_attribute(PIECE))
}

/// A linha e o texto de uma ordem.
struct Drawn {
    line: Option<Element>,
    tag: HtmlElement,
}

/// A camada, e o que ela mostra.
pub(super) struct Orders {
    layer: Option<(Document, Element, Element)>,
    list: Vec<Shown>,
    drawn: Vec<Drawn>,
}

impl Orders {
    /// Põe a camada no palco. `act` recebe o que acontece nela.
    pub(super) fn new(stage: &Stage, act: fn(Act)) -> Self {
        Self {
            layer: layer(stage, act),
            list: Vec::new(),
            drawn: Vec::new(),
        }
    }

    /// As peças que têm ordem na tela (para a P2).
    pub(super) fn pieces(&self) -> String {
        let all: Vec<String> = self.list.iter().map(|o| o.piece.to_string()).collect();
        format!("[{}]", all.join(","))
    }

    /// Mostra estas ordens. Sem mudança, nada se refaz, e o botão com o foco o mantém.
    pub(super) fn show(&mut self, list: Vec<Shown>) {
        if self.list == list {
            return;
        }
        let Some((doc, lines, tags)) = &self.layer else {
            return;
        };
        let focused = doc.active_element().and_then(|e| e.get_attribute(PIECE));
        for d in self.drawn.drain(..) {
            d.tag.remove();
            if let Some(l) = d.line {
                l.remove();
            }
        }
        for o in &list {
            let Some(tag) = doc
                .create_element("div")
                .ok()
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
            else {
                continue;
            };
            tag.set_class_name("mesa-ordem");
            // quem pode parar vê só o botão, para tapar pouco do tabuleiro; o que a peça vai fazer está no nome dele
            let button = if o.stops {
                doc.create_element("button").ok()
            } else {
                tag.set_text_content(Some(&o.text));
                None
            };
            if let Some(b) = &button {
                let _ = b.set_attribute("type", "button");
                let _ = b.set_attribute("class", "btn");
                let _ = b.set_attribute(PIECE, &o.piece.to_string());
                let _ = b.set_attribute("title", &o.text);
                let _ = b.set_attribute("aria-label", &format!("Parar: {}. {}", o.name, o.text));
                b.set_text_content(Some("Parar"));
                let _ = tag.append_child(b);
            }
            let _ = tags.append_child(&tag);
            if focused.as_deref() == Some(o.piece.to_string().as_str())
                && let Some(b) = button.and_then(|b| b.dyn_into::<HtmlElement>().ok())
            {
                let _ = b.focus();
            }
            let line = doc.create_element_ns(Some(SVG), "polyline").ok();
            if let Some(l) = &line {
                let _ = lines.append_child(l);
            }
            self.drawn.push(Drawn { line, tag });
        }
        self.list = list;
    }

    /// Põe cada linha no lugar, pela câmera e por onde a peça está na tela, e mostra os botões das peças em uso.
    pub(super) fn place(&self, stage: &Stage) {
        self.place_tags(stage);
        for (o, d) in self.list.iter().zip(&self.drawn) {
            let Some(line) = &d.line else { continue };
            // um ponto atrás da câmera não tem lugar na tela, e a linha some inteira
            let ends = o.way.iter().map(|p| stage.floor((p.x(), p.y())));
            let points: Option<Vec<_>> = std::iter::once(stage.foot(o.piece))
                .chain(ends)
                .chain(o.target.map(|t| stage.foot(t)))
                .collect();
            let points: Vec<String> = points
                .unwrap_or_default()
                .iter()
                .map(|(x, y)| format!("{},{}", fixed(*x, 0), fixed(*y, 0)))
                .collect();
            let _ = line.set_attribute("points", &points.join(" "));
        }
    }

    /// O botão ou o texto da peça escolhida, da que está sob o ponteiro e da que tem o foco do teclado.
    fn place_tags(&self, stage: &Stage) {
        let Some((doc, ..)) = &self.layer else { return };
        let focused = doc
            .active_element()
            .and_then(|e| e.get_attribute(PIECE)?.parse::<u32>().ok());
        let mut used = vec![];
        for id in [stage.selected_id(), stage.hovered_id(), focused] {
            used.extend(id.filter(|id| !used.contains(id)));
        }
        for (o, d) in self.list.iter().zip(&self.drawn) {
            if !used.contains(&o.piece) {
                let _ = d.tag.remove_attribute(SHOWN);
            }
        }
        stage.hold(None);
        let mut names = None;
        let mut placed = Vec::new();
        let (w, h) = stage.size();
        for id in &used {
            let Some((_, d)) = self
                .list
                .iter()
                .zip(&self.drawn)
                .find(|(o, _)| o.piece == *id)
            else {
                continue;
            };
            // fora da tela, só o que tem o foco aparece, na borda mais perto
            let card = stage.card(*id).filter(|c| {
                focused == Some(*id) || (c.x1 > 0.0 && c.y1 > 0.0 && c.x0 < w && c.y0 < h)
            });
            let Some(card) = card else {
                let _ = d.tag.remove_attribute(SHOWN);
                continue;
            };
            let size = (
                f64::from(d.tag.offset_width()),
                f64::from(d.tag.offset_height()),
            );
            let mut busy = stage.cards_but(*id);
            busy.extend(&placed);
            let names = names.get_or_insert_with(|| stage.names());
            let at = beside(&card, size, (w, h), &busy, names);
            placed.push(at);
            if stage.hovered_id() == Some(*id) {
                stage.hold(Some(card.with(&at)));
            }
            let _ = d.tag.style().set_property(
                "transform",
                &format!("translate({}px, {}px)", fixed(at.x0, 0), fixed(at.y0, 0)),
            );
            let _ = d.tag.set_attribute(SHOWN, "");
        }
    }
}

/// O atributo do botão com o número da peça.
const PIECE: &str = "data-parar";

/// A camada: as linhas num SVG, e os textos por cima.
fn layer(stage: &Stage, act: fn(Act)) -> Option<(Document, Element, Element)> {
    let labels = stage.labels_layer()?;
    let doc = labels.owner_document()?;
    let tags = doc.create_element("div").ok()?;
    let _ = tags.set_attribute("class", "mesa-pendentes");
    let lines = doc.create_element_ns(Some(SVG), "svg").ok()?;
    let _ = lines.set_attribute("aria-hidden", "true");
    tags.append_child(&lines).ok()?;
    labels.parent_element()?.append_child(&tags).ok()?;
    super::listen(tags.as_ref(), "click", true, move |e: web_sys::Event| {
        let piece = e
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.get_attribute(PIECE)?.parse().ok());
        if let Some(piece) = piece {
            act(Act::Stop(piece));
        }
    });
    super::listen(
        tags.as_ref(),
        "pointerout",
        true,
        move |e: web_sys::PointerEvent| act(Act::Left(e.related_target())),
    );
    for name in ["focusin", "focusout"] {
        super::listen(tags.as_ref(), name, true, move |_: web_sys::Event| {
            act(Act::Focus);
        });
    }
    Some((doc, lines, tags))
}
