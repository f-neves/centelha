//! O menu do tabuleiro na página, nas duas telas do combate: a caixa ao lado do que se apontou, as teclas dela e o toque
//! longo. As linhas vêm de [`crate::menu`]; o que cada uma faz, a tela resolve.
//!
//! A caixa é uma só e fica na página, escondida: os ouvintes dela se põem uma vez.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{
    Document, Element, FocusOptions, HtmlCanvasElement, HtmlElement, KeyboardEvent, NodeList,
    PointerEvent,
};

use super::listen;
use crate::menu::{Does, Line, Menu};
use crate::num::fixed;

/// Quanto o dedo fica parado para abrir o menu, em milissegundos.
const LONG_PRESS_MS: i32 = 500;
/// A distância da caixa ao ponto, e a menor distância dela à beira da janela, em pixels.
const ASIDE: f64 = 12.0;
const EDGE: f64 = 8.0;
/// O segundo toque rápido no lugar do que abriu a caixa ainda é dele, e não de uma linha que nasceu ali: por quanto tempo, em
/// milissegundos, e até que distância, em pixels.
const AGAIN_MS: f64 = 500.0;
const AGAIN_PX: f64 = 24.0;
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

/// Onde e quando a caixa abriu, ou o dedo que a abriu subiu.
#[derive(Clone, Copy)]
struct Tap {
    at: (f64, f64),
    ms: f64,
}

impl Tap {
    fn of(e: &PointerEvent) -> Self {
        Self {
            at: (f64::from(e.client_x()), f64::from(e.client_y())),
            ms: e.time_stamp(),
        }
    }

    /// `self` repete `first`: logo depois dele, e no mesmo lugar.
    fn repeats(self, first: Self) -> bool {
        self.ms - first.ms < AGAIN_MS
            && (self.at.0 - first.at.0).abs() < AGAIN_PX
            && (self.at.1 - first.at.1).abs() < AGAIN_PX
    }
}

type Opened = Rc<Cell<Option<Tap>>>;

/// A caixa, e o que cada linha dela faz.
pub(super) struct MenuBox {
    el: HtmlElement,
    /// O tabuleiro, que recebe o foco quando ela fecha.
    canvas: HtmlCanvasElement,
    does: Vec<Option<Does>>,
    opened: Opened,
    /// O último toque dentro dela.
    pressed: Opened,
    /// Onde ela abriu por último, na janela.
    pub(super) spot: (f64, f64),
    /// A mesa mudou com a caixa aberta: os preços e as recusas são os de antes.
    stale: bool,
}

/// O que a escolha de uma linha deu.
pub(super) enum Picked {
    Does(Does),
    /// A mesa mudou com a caixa aberta.
    Stale,
}

/// O que se diz da linha escolhida depois que a mesa mudou.
pub(super) const STALE: &str = "A mesa mudou com o menu aberto: abra de novo e escolha.";

impl MenuBox {
    /// Põe a caixa no bloco do tabuleiro, que é o que a tela cheia mostra.
    pub(super) fn mount(canvas: &HtmlCanvasElement, act: fn(Act)) -> Option<Self> {
        let doc = canvas.owner_document()?;
        let el: HtmlElement = doc.create_element("div").ok()?.dyn_into().ok()?;
        el.set_class_name("grid-menu");
        let _ = el.set_attribute("role", "menu");
        let _ = el.set_attribute("tabindex", "-1");
        el.set_hidden(true);
        canvas.closest(".grid-jogo").ok()??.append_child(&el).ok()?;
        let opened = Opened::default();
        let pressed = Opened::default();
        wire(&doc, &el, (&opened, &pressed), act);
        Some(Self {
            el,
            canvas: canvas.clone(),
            does: Vec::new(),
            opened,
            pressed,
            spot: (0.0, 0.0),
            stale: false,
        })
    }

    pub(super) fn is_open(&self) -> bool {
        !self.el.hidden()
    }

    /// Abre `menu` ao lado de `at`, em pixels da janela, com `who` embaixo do título. Só o teclado (`by_key`) põe o foco na
    /// primeira linha, que pode gastar; com o ponteiro ele fica na caixa, e a seta desce à primeira.
    pub(super) fn show(&mut self, menu: &Menu, who: &str, at: (f64, f64), by_key: bool) {
        let Some(doc) = self.el.owner_document() else {
            return;
        };
        self.stale = false;
        let ms = web_sys::window().and_then(|w| Some(w.performance()?.now()));
        self.opened.set(ms.map(|ms| Tap { at, ms }));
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
        self.spot = at;
        beside(&self.el, at);
        if by_key {
            step(&self.el, Step::First);
        } else {
            let _ = self.el.focus_with_options(&stay_still());
        }
    }

    /// Pergunta, no mesmo lugar, antes do que a linha escolhida faz. O segundo toque rápido na linha de antes não escolhe a que
    /// nasceu ali. `calm`: a primeira linha não faz nada, e o foco vai a ela; sem isto ele fica na caixa, para um segundo Enter
    /// não agir.
    pub(super) fn ask(&mut self, menu: &Menu, what: &str, calm: bool) {
        self.show(menu, what, self.spot, calm);
        if let (Some(now), Some(last)) = (self.opened.get(), self.pressed.get()) {
            self.opened.set(Some(Tap { at: last.at, ..now }));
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
        let _ = self.canvas.focus_with_options(&stay_still());
        true
    }

    /// A cena é outra. A caixa fica: fechá-la sozinha entregaria ao tabuleiro o toque que já vinha para uma linha.
    pub(super) fn outdate(&mut self) {
        self.stale = true;
    }

    /// Fecha a caixa e dá o que a linha `row` faz. A apagada não faz nada, e a caixa fica.
    pub(super) fn pick(&mut self, row: usize) -> Option<Picked> {
        let does = self.does.get_mut(row)?.take()?;
        self.close();
        Some(if self.stale {
            Picked::Stale
        } else {
            Picked::Does(does)
        })
    }
}

/// Põe a caixa `el`, já à mostra, ao lado do ponto da janela: à direita dele ou, sem espaço, à esquerda; sempre inteira na
/// janela. O lugar das caixas do tabuleiro, no computador e no celular, se decide só aqui.
pub(super) fn beside(el: &HtmlElement, (x, y): (f64, f64)) {
    let Some(win) = web_sys::window() else { return };
    let side = |v: Result<JsValue, JsValue>| v.ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    let (w, h) = (side(win.inner_width()), side(win.inner_height()));
    let (wide, tall) = (f64::from(el.offset_width()), f64::from(el.offset_height()));
    let left = if x + ASIDE + wide + EDGE <= w {
        x + ASIDE
    } else {
        x - ASIDE - wide
    };
    let within = |v: f64, size: f64, all: f64| v.min(all - size - EDGE).max(EDGE);
    let style = el.style();
    for (name, v) in [
        ("left", within(left, wide, w)),
        ("top", within(y - ASIDE, tall, h)),
    ] {
        let _ = style.set_property(name, &format!("{}px", fixed(v, 0)));
    }
}

/// O foco que não rola a página.
pub(super) fn stay_still() -> FocusOptions {
    let still = FocusOptions::new();
    still.set_prevent_scroll(true);
    still
}

/// A tecla que abre o menu: a de menu, ou Shift e F10.
pub(super) fn asks_menu(e: &KeyboardEvent) -> bool {
    e.key() == "ContextMenu" || (e.shift_key() && e.key() == "F10")
}

/// O dedo desceu no tabuleiro: se ele ainda estiver parado daqui a pouco, `f` recebe o número dele e o ponto na janela.
pub(super) fn long_press(e: &PointerEvent, f: fn(i32, (f64, f64))) {
    if e.pointer_type() != "touch" {
        return;
    }
    let (id, at) = (
        e.pointer_id(),
        (f64::from(e.client_x()), f64::from(e.client_y())),
    );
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
            child(
                doc,
                el,
                "grid-menu-mestre",
                "Pelo Mestre · na hora, sem Ticks",
            )?;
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
    let rows: Result<NodeList, _> = el.query_selector_all(&format!("[{ROW}]"));
    let Ok(rows) = rows else { return };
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
    if let Some(r) = rows
        .get(next)
        .and_then(|r| r.dyn_into::<HtmlElement>().ok())
    {
        let _ = r.focus();
    }
}

fn row_of(target: Option<web_sys::EventTarget>) -> Option<usize> {
    let e: Element = target?.dyn_into().ok()?;
    let row = e.closest(&format!("[{ROW}]")).ok()??;
    row.get_attribute(ROW)?.parse().ok()
}

fn wire(doc: &Document, el: &HtmlElement, (opened, pressed): (&Opened, &Opened), act: fn(Act)) {
    let (of, first, last) = (el.clone(), Rc::clone(opened), Rc::clone(pressed));
    listen(el.as_ref(), "pointerdown", true, move |e: PointerEvent| {
        let again = first.get().is_some_and(|t| Tap::of(&e).repeats(t));
        last.set(Some(Tap::of(&e)));
        let _ = of.toggle_attribute_with_force(PRESSED, !again);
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
            let _ = r.focus_with_options(&stay_still());
        }
    });
    listen(el.as_ref(), "contextmenu", false, |e: web_sys::Event| {
        e.prevent_default();
    });
    // o dedo que sobe, ou o clique no cabeçalho, tiraria o foco da linha
    listen(el.as_ref(), "mousedown", false, |e: web_sys::Event| {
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
    close_outside(doc, el, opened, act);
    // o dedo que abriu a caixa sobe com ela aberta: o segundo toque se conta daí
    let (of, last) = (el.clone(), Rc::clone(opened));
    if let Some(win) = doc.default_view() {
        listen(win.as_ref(), "pointerup", true, move |e: PointerEvent| {
            if !of.hidden() && !of.has_attribute(PRESSED) {
                last.set(Some(Tap::of(&e)));
            }
        });
    }
}

/// O que se faz fora da caixa a fecha, menos o segundo toque rápido no lugar do que a abriu. O clique que a fecha não chega ao
/// tabuleiro: ele não manda a peça andar.
fn close_outside(doc: &Document, el: &HtmlElement, opened: &Opened, act: fn(Act)) {
    let Some(win) = doc.default_view() else {
        return;
    };
    for name in ["pointerdown", "wheel", "resize", "scroll"] {
        let (of, first) = (el.clone(), Rc::clone(opened));
        let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
            let at = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            let inside = at.as_ref().is_some_and(|t| of.contains(Some(t)));
            // a rolagem de um painel não tira o tabuleiro do lugar; a do registro vem sozinha, com cada linha nova
            let apart = e.type_() == "scroll" && at.is_some_and(|t| !t.contains(Some(&of)));
            if of.hidden() || inside || apart {
                return;
            }
            let press = e
                .dyn_ref::<PointerEvent>()
                .filter(|_| e.type_() == "pointerdown");
            let again = press
                .zip(first.get())
                .is_some_and(|(p, t)| Tap::of(p).repeats(t));
            if !again {
                act(Act::Close);
            }
            let main = press.is_some_and(|p| p.button() == 0);
            let on_board = e
                .target()
                .is_some_and(|t| t.dyn_ref::<HtmlCanvasElement>().is_some());
            if main && on_board {
                e.stop_propagation();
                // o toque levaria o foco da linha para o tabuleiro
                e.prevent_default();
            }
        });
        let _ =
            win.add_event_listener_with_callback_and_bool(name, cb.as_ref().unchecked_ref(), true);
        cb.forget();
    }
}
