//! As ordens das peças por cima do tabuleiro (tarefa 145): a linha tracejada de por onde cada uma quer ir, e,
//! encostado na peça escolhida, sob o ponteiro ou com o foco do teclado, o botão de parar, ou o que ela vai fazer,
//! para quem não pode pará-la. As duas telas do combate usam.
//!
//! Fica numa camada própria do palco: a dos rótulos é escondida do leitor de tela, e aqui há botões.

use wasm_bindgen::JsCast;
use web_sys::{Document, Element, EventTarget, FocusOptions, HtmlElement};

use super::stage::Stage;
use crate::num::fixed;
use crate::orders::{Area, Shown, beside};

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
    /// O tabuleiro, que recebe o foco do botão que some.
    rest: HtmlElement,
}

impl Orders {
    /// Põe a camada no palco. `act` recebe o que acontece nela.
    pub(super) fn new(stage: &Stage, act: fn(Act)) -> Self {
        let rest = stage.canvas();
        // só por aqui: o Tab não para nele
        let _ = rest.set_attribute("tabindex", "-1");
        Self {
            layer: layer(stage, act),
            list: Vec::new(),
            drawn: Vec::new(),
            rest: rest.into(),
        }
    }

    /// As peças que têm ordem na tela (para a P2).
    pub(super) fn pieces(&self) -> String {
        let all: Vec<String> = self.list.iter().map(|o| o.piece.to_string()).collect();
        format!("[{}]", all.join(","))
    }

    /// Mostra estas ordens. O botão da peça que continua com ordem é o mesmo elemento: ele não perde o foco nem o clique
    /// que está no meio. Se o botão com o foco sai, o foco vai para o tabuleiro.
    pub(super) fn show(&mut self, list: Vec<Shown>) {
        if self.list == list {
            return;
        }
        let Some((doc, lines, tags)) = &self.layer else {
            return;
        };
        let focused = doc.active_element().filter(|e| e.has_attribute(PIECE));
        let mut old: Vec<(Shown, Drawn)> = std::mem::take(&mut self.list)
            .into_iter()
            .zip(self.drawn.drain(..))
            .collect();
        let mut fresh = Vec::new();
        for o in &list {
            let kept = old
                .iter()
                .position(|(was, _)| was.piece == o.piece && was.stops == o.stops)
                .map(|at| old.swap_remove(at));
            let drawn = match kept {
                Some((was, d)) => {
                    if (&was.name, &was.text) != (&o.name, &o.text) {
                        fill(doc, &d.tag, o);
                    }
                    d
                }
                None => {
                    let Some(d) = draw(doc, lines, o) else {
                        continue;
                    };
                    fresh.push(self.drawn.len());
                    d
                }
            };
            self.drawn.push(drawn);
            self.list.push(o.clone());
        }
        for (_, d) in old {
            d.tag.remove();
            if let Some(l) = d.line {
                l.remove();
            }
        }
        // o Tab segue a ordem das peças: cada um que chega entra antes do seguinte, e os que ficam não saem do lugar
        for &at in fresh.iter().rev() {
            let next = self.drawn.get(at + 1).map(|d| d.tag.as_ref());
            if let Some(d) = self.drawn.get(at) {
                let _ = tags.insert_before(&d.tag, next);
            }
        }
        self.keep_focus(focused);
    }

    /// Se o botão que tinha o foco saiu da página, o foco vai para o tabuleiro.
    fn keep_focus(&self, focused: Option<Element>) {
        if focused.is_some_and(|b| !b.is_connected()) {
            let still = FocusOptions::new();
            still.set_prevent_scroll(true);
            let _ = self.rest.focus_with_options(&still);
        }
    }

    /// Põe cada linha no lugar, pela câmera e por onde a peça está na tela, e mostra os botões das peças em uso.
    pub(super) fn place(&self, stage: &Stage) {
        self.place_tags(stage);
        for (o, d) in self.list.iter().zip(&self.drawn) {
            let Some(line) = &d.line else { continue };
            // um ponto atrás da câmera não tem lugar na tela, e a linha some inteira
            let ends = o.way.iter().map(|p| stage.floor((p.x(), p.y())));
            let up = o.climb.iter().map(|&p| stage.spot(p));
            // a da parede e do teto já começa na peça
            let from = o.climb.is_empty().then(|| stage.foot(o.piece));
            let points: Option<Vec<_>> = from
                .into_iter()
                .chain(up)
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
        let Some((doc, ..)) = &self.layer else {
            return;
        };
        // o foco que o clique do mouse deixa no botão não conta
        let focused = doc
            .active_element()
            .filter(|e| e.matches(":focus-visible").unwrap_or(false))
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
            let names = stage.names();
            let at = beside(&card, size, (w, h), &busy, names);
            placed.push(at);
            if stage.hovered_id() == Some(*id) {
                stage.hold(Some(card.with(&at)));
            }
            move_to(&d.tag, &at);
            let _ = d.tag.set_attribute(SHOWN, "");
        }
    }
}

fn move_to(tag: &HtmlElement, at: &Area) {
    let _ = tag.style().set_property(
        "transform",
        &format!("translate({}px, {}px)", fixed(at.x0, 0), fixed(at.y0, 0)),
    );
}

/// O atributo do botão com o número da peça.
const PIECE: &str = "data-parar";
/// A linha e o texto (ou o botão) da ordem `o`. O texto ainda fora da página.
fn draw(doc: &Document, lines: &Element, o: &Shown) -> Option<Drawn> {
    let tag: HtmlElement = doc.create_element("div").ok()?.dyn_into().ok()?;
    tag.set_class_name("mesa-ordem");
    if o.stops {
        let b = doc.create_element("button").ok()?;
        let _ = b.set_attribute("type", "button");
        let _ = b.set_attribute("class", "btn");
        let _ = b.set_attribute(PIECE, &o.piece.to_string());
        b.set_text_content(Some("Parar"));
        let _ = tag.append_child(&b);
    }
    fill(doc, &tag, o);
    let line = doc.create_element_ns(Some(SVG), "polyline").ok();
    if let Some(l) = &line {
        let _ = lines.append_child(l);
    }
    Some(Drawn { line, tag })
}

/// O que a peça vai fazer. Quem pode parar vê só o botão, para tapar pouco do tabuleiro, e isto fica no nome dele; quem
/// não pode vê o texto, com o nome da peça só para o leitor de tela.
fn fill(doc: &Document, tag: &HtmlElement, o: &Shown) {
    if let Some(b) = tag.first_element_child().filter(|_| o.stops) {
        let _ = b.set_attribute("title", &o.text);
        let _ = b.set_attribute("aria-label", &format!("Parar: {}. {}", o.name, o.text));
        return;
    }
    tag.set_text_content(None);
    if let Ok(name) = doc.create_element("span") {
        let _ = name.set_attribute("class", "mesa-ordem-de");
        name.set_text_content(Some(&format!("{}: ", o.name)));
        let _ = tag.append_child(&name);
    }
    let _ = tag.append_with_str_1(&o.text);
}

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
        let Some(b) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        if let Some(piece) = b.get_attribute(PIECE).and_then(|n| n.parse().ok()) {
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
