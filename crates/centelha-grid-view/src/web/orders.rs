//! As ordens das peças por cima do tabuleiro (tarefa 145): a linha tracejada de por onde cada uma quer ir, e em cima dela
//! o botão de parar, ou o que ela vai fazer, para quem não pode pará-la. As duas telas do combate usam.
//!
//! Fica numa camada própria do palco: a dos rótulos é escondida do leitor de tela, e aqui há botões.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, HtmlElement};

use super::stage::Stage;
use crate::num::fixed;
use crate::orders::Shown;

const SVG: &str = "http://www.w3.org/2000/svg";
/// O texto não passa desta altura, em pixels: perto da borda de cima, o botão sairia do palco.
const TOP: f64 = 64.0;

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
    /// Põe a camada no palco. `stop` recebe a peça do botão clicado.
    pub(super) fn new(stage: &Stage, stop: fn(u32)) -> Self {
        Self {
            layer: layer(stage, stop),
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
            tag.set_hidden(true);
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

    /// Põe cada linha e cada texto no lugar, pela câmera e por onde a peça está na tela.
    pub(super) fn place(&self, stage: &Stage) {
        for (o, d) in self.list.iter().zip(&self.drawn) {
            let at = stage.above(o.piece);
            d.tag.set_hidden(at.is_none());
            if let Some((x, y)) = at {
                let _ = d.tag.style().set_property(
                    "transform",
                    &format!("translate({}px, {}px)", fixed(x, 0), fixed(y.max(TOP), 0)),
                );
            }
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
}

/// O atributo do botão com o número da peça.
const PIECE: &str = "data-parar";

/// A camada: as linhas num SVG, e os textos por cima.
fn layer(stage: &Stage, stop: fn(u32)) -> Option<(Document, Element, Element)> {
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
            stop(piece);
        }
    });
    Some((doc, lines, tags))
}
