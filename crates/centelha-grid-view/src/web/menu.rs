//! O menu do tabuleiro na página, nas duas telas do combate: a caixa ao lado do que se apontou, as teclas dela e o toque
//! longo. As linhas vêm de [`crate::menu`]; o que cada uma faz, a tela resolve.
//!
//! A caixa é uma só e fica na página, escondida: os ouvintes dela se põem uma vez.

use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Element, FocusOptions, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent,
};

use super::listen;
use crate::menu::{Does, Line, Menu};
use crate::num::fixed;

/// Quanto o dedo fica parado para abrir o menu, em milissegundos.
const LONG_PRESS_MS: i32 = 500;
/// A distância da caixa ao ponto, e a menor distância dela à beira da janela, em pixels.
const ASIDE: f64 = 12.0;
const EDGE: f64 = 8.0;
/// O número da linha no elemento dela.
const ROW: &str = "data-linha";
/// O ponteiro desceu dentro da caixa: o clique que vem é dela. Sem isto, soltar o dedo do toque longo escolheria a linha que
/// nasceu embaixo dele.
const PRESSED: &str = "data-apertado";

/// O que aconteceu na caixa.
pub(super) enum Act {
    /// A linha escolhida.
    Pick(usize),
    /// A pessoa a fechou.
    Close,
}

/// A caixa, e o que cada linha dela faz.
pub(super) struct MenuBox {
    el: HtmlElement,
    /// O tabuleiro, que recebe o foco quando ela fecha.
    canvas: HtmlCanvasElement,
    does: Vec<Option<Does>>,
}

impl MenuBox {
    /// Põe a caixa no bloco do tabuleiro, que é o que a tela cheia mostra.
    pub(super) fn mount(canvas: &HtmlCanvasElement, act: fn(Act)) -> Option<Self> {
        let doc = canvas.owner_document()?;
        let el: HtmlElement = doc.create_element("div").ok()?.dyn_into().ok()?;
        el.set_class_name("grid-menu");
        let _ = el.set_attribute("role", "menu");
        el.set_hidden(true);
        canvas
            .closest(".grid-jogo")
            .ok()??
            .append_child(&el)
            .ok()?;
        wire(&doc, &el, act);
        Some(Self {
            el,
            canvas: canvas.clone(),
            does: Vec::new(),
        })
    }

    pub(super) fn is_open(&self) -> bool {
        !self.el.hidden()
    }

    /// Abre `menu` ao lado de `at`, em pixels da janela, com `who` embaixo do título.
    pub(super) fn show(&mut self, menu: &Menu, who: &str, at: (f64, f64)) {
        let Some(doc) = self.el.owner_document() else {
            return;
        };
        self.el.set_text_content(None);
        let _ = self.el.remove_attribute(PRESSED);
        let _ = self.el.set_attribute("aria-label", &menu.title);
        self.does = menu
            .lines
            .iter()
            .map(|l| l.refused.is_none().then(|| l.does.clone()))
            .collect();
        if fill(&doc, &self.el, menu, who).is_none() {
            return;
        }
        self.el.set_hidden(false);
        self.put(at);
        step(&self.el, Step::First);
    }

    /// Ao lado do ponto, à direita dele ou, sem espaço, à esquerda; sempre inteira na janela.
    fn put(&self, (x, y): (f64, f64)) {
        let Some(win) = web_sys::window() else { return };
        let side = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
        let (w, h) = (side(win.inner_width()), side(win.inner_height()));
        let (wide, tall) = (
            f64::from(self.el.offset_width()),
            f64::from(self.el.offset_height()),
        );
        let left = if x + ASIDE + wide + EDGE <= w {
            x + ASIDE
        } else {
            x - ASIDE - wide
        };
        let within = |v: f64, size: f64, all: f64| v.min(all - size - EDGE).max(EDGE);
        let style = self.el.style();
        for (name, v) in [
            ("left", within(left, wide, w)),
            ("top", within(y - ASIDE, tall, h)),
        ] {
            let _ = style.set_property(name, &format!("{}px", fixed(v, 0)));
        }
    }

    /// Fecha a caixa e devolve o foco ao tabuleiro. Diz se ela estava aberta.
    pub(super) fn close(&mut self) -> bool {
        if !self.is_open() {
            return false;
        }
        self.el.set_hidden(true);
        self.el.set_text_content(None);
        self.does.clear();
        let still = FocusOptions::new();
        still.set_prevent_scroll(true);
        let _ = self.canvas.focus_with_options(&still);
        true
    }

    /// Fecha a caixa e dá o que a linha `row` faz. A apagada não faz nada, e a caixa fica.
    pub(super) fn pick(&mut self, row: usize) -> Option<Does> {
        let does = self.does.get_mut(row)?.take()?;
        self.close();
        Some(does)
    }

    /// As linhas à vista, para a prova.
    pub(super) fn json(&self) -> String {
        if self.is_open() {
            crate::combat::json_quoted(&self.el.inner_text())
        } else {
            "null".to_owned()
        }
    }
}

/// O dedo desceu no tabuleiro: se ele ainda estiver parado daqui a pouco, `f` recebe o número dele e o ponto na janela.
pub(super) fn long_press(e: &PointerEvent, f: fn(i32, (f64, f64))) {
    if e.pointer_type() != "touch" {
        return;
    }
    let (id, at) = (e.pointer_id(), (f64::from(e.client_x()), f64::from(e.client_y())));
    let late = Closure::once_into_js(move || f(id, at));
    if let Some(win) = web_sys::window() {
        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
            late.unchecked_ref(),
            LONG_PRESS_MS,
        );
    }
}

fn child(doc: &Document, at: &Element, class: &str, text: &str) -> Option<Element> {
    let e = doc.create_element("div").ok()?;
    e.set_class_name(class);
    e.set_text_content(Some(text));
    at.append_child(&e).ok()?;
    Some(e)
}

/// O cabeçalho, as linhas da peça e, depois do divisor, as do Mestre.
fn fill(doc: &Document, el: &Element, menu: &Menu, who: &str) -> Option<()> {
    let head = child(doc, el, "grid-menu-topo", "")?;
    child(doc, &head, "grid-menu-nome", &menu.title)?;
    if !who.is_empty() {
        child(doc, &head, "grid-menu-quem", who)?;
    }
    let mut master = false;
    for (i, line) in menu.lines.iter().enumerate() {
        if line.master && !master {
            master = true;
            child(doc, el, "grid-menu-mestre", "Pelo Mestre · na hora, sem Ticks")?;
        }
        row(doc, el, i, line)?;
    }
    Some(())
}

fn row(doc: &Document, el: &Element, i: usize, line: &Line) -> Option<()> {
    let r = child(doc, el, "grid-menu-linha", "")?;
    let _ = r.set_attribute("role", "menuitem");
    let _ = r.set_attribute("tabindex", "-1");
    let _ = r.set_attribute(ROW, &i.to_string());
    let _ = r.toggle_attribute_with_force("data-mestre", line.master);
    if line.refused.is_some() {
        let _ = r.set_attribute("aria-disabled", "true");
    }
    child(doc, &r, "grid-menu-texto", &line.text)?;
    if let Some(t) = line.refused.as_ref().or(line.price.as_ref()) {
        child(doc, &r, "grid-menu-preco", t)?;
    }
    Some(())
}

/// Para onde o foco vai entre as linhas.
#[derive(Clone, Copy)]
enum Step {
    First,
    Last,
    Next,
    Before,
}

fn step(el: &Element, to: Step) {
    let Ok(rows) = el.query_selector_all(&format!("[{ROW}]")) else {
        return;
    };
    let Some(last) = rows.length().checked_sub(1) else {
        return;
    };
    let focused = el.owner_document().and_then(|d| d.active_element());
    let now = focused.and_then(|f| f.get_attribute(ROW)?.parse::<u32>().ok());
    let next = match (to, now) {
        (Step::First, _) | (Step::Next, None) => 0,
        (Step::Last, _) | (Step::Before, None | Some(0)) => last,
        (Step::Next, Some(n)) if n >= last => 0,
        (Step::Next, Some(n)) => n + 1,
        (Step::Before, Some(n)) => n - 1,
    };
    if let Some(r) = rows.get(next).and_then(|r| r.dyn_into::<HtmlElement>().ok()) {
        let _ = r.focus();
    }
}

fn row_of(target: Option<web_sys::EventTarget>) -> Option<usize> {
    let e: Element = target?.dyn_into().ok()?;
    let row = e.closest(&format!("[{ROW}]")).ok()??;
    row.get_attribute(ROW)?.parse().ok()
}

fn wire(doc: &Document, el: &HtmlElement, act: fn(Act)) {
    let of = el.clone();
    listen(el.as_ref(), "pointerdown", true, move |_: PointerEvent| {
        let _ = of.set_attribute(PRESSED, "");
    });
    let of = el.clone();
    listen(el.as_ref(), "click", true, move |e: web_sys::MouseEvent| {
        // sem ponteiro nenhum (o leitor de tela), o clique vem com 0
        if (of.has_attribute(PRESSED) || e.detail() == 0)
            && let Some(i) = row_of(e.target())
        {
            act(Act::Pick(i));
        }
    });
    // a linha sob o ponteiro é a que tem o foco: uma só fica clara
    listen(el.as_ref(), "pointermove", true, |e: PointerEvent| {
        let row = e.target().and_then(|t| t.dyn_into::<Element>().ok());
        let row = row.and_then(|t| t.closest(&format!("[{ROW}]")).ok()?);
        if let Some(r) = row.and_then(|r| r.dyn_into::<HtmlElement>().ok()) {
            let still = FocusOptions::new();
            still.set_prevent_scroll(true);
            let _ = r.focus_with_options(&still);
        }
    });
    listen(el.as_ref(), "contextmenu", false, |e: web_sys::Event| {
        e.prevent_default();
    });
    let of = el.clone();
    listen(el.as_ref(), "keydown", false, move |e: KeyboardEvent| {
        match e.key().as_str() {
            "ArrowDown" => step(&of, Step::Next),
            "ArrowUp" => step(&of, Step::Before),
            "Home" => step(&of, Step::First),
            "End" => step(&of, Step::Last),
            "Enter" | " " => {
                if let Some(i) = row_of(e.target()) {
                    act(Act::Pick(i));
                }
            }
            "Escape" | "Tab" => act(Act::Close),
            _ => return,
        }
        // o Esc da página soltaria a peça escolhida
        e.prevent_default();
        e.stop_propagation();
    });
    close_outside(doc, el, act);
}

/// O que se faz fora da caixa a fecha. O clique que a fecha não chega ao tabuleiro: ele não manda a peça andar.
fn close_outside(doc: &Document, el: &HtmlElement, act: fn(Act)) {
    let Some(win) = doc.default_view() else {
        return;
    };
    for name in ["pointerdown", "wheel", "resize", "scroll"] {
        let of = el.clone();
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
            let inside = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            if of.hidden() || inside.is_some_and(|t| of.contains(Some(&t))) {
                return;
            }
            act(Act::Close);
            let main = e.dyn_ref::<PointerEvent>().is_some_and(|p| p.button() == 0);
            let on_board = e
                .target()
                .is_some_and(|t| t.dyn_ref::<HtmlCanvasElement>().is_some());
            if main && on_board {
                e.stop_propagation();
            }
        });
        let _ = win.add_event_listener_with_callback_and_bool(
            name,
            cb.as_ref().unchecked_ref(),
            true,
        );
        cb.forget();
    }
}
