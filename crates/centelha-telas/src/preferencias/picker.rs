//! O seletor de cor de `configuracoes/`: a caixa ao lado da linha, com a área de saturação e brilho, a faixa de matiz, os
//! campos em HEX, RGB ou HSL, o conta-gotas e o botão de copiar. As contas são de [`super::color`]; o que a cor muda na página
//! e o que se guarda são da tela, que recebe cada mudança por `changed` e o fim por `ended`.
//!
//! A caixa é um `<dialog>` modal sem fundo escuro: a página inteira continua à vista enquanto muda. As cores dela são fixas
//! (`.cor-seletor` na folha de estilo), para continuar usável quando o leitor deixa o texto igual ao fundo.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    ClipboardEvent, Document, Element, Event, HtmlDialogElement, HtmlElement, HtmlInputElement,
    KeyboardEvent, PointerEvent,
};

use super::color::{Format, Hsv, parse, percent, typed};
use crate::dom::listen;

/// A largura da caixa, em px (a mesma da folha de estilo).
const WIDTH: f64 = 288.0;
/// A altura que se reserva para ela, em px.
const HEIGHT: f64 = 440.0;
/// O passo das setas na área, e o de Page Up, Page Down e Shift.
const STEP: f64 = 0.01;
const LEAP: f64 = 0.1;

const COPIED: &str = "Copiado.";
const NOT_COPIED: &str = "O navegador não deixou copiar.";

pub(super) struct Picker {
    dialog: HtmlDialogElement,
    area: HtmlElement,
    knob: Element,
    hue: HtmlInputElement,
    before: Element,
    now: Element,
    fields: Element,
    note: Element,
    color: Cell<Hsv>,
    format: Cell<Format>,
    /// O último `#rrggbb` que a tela recebeu; nada com a caixa fechada.
    told: RefCell<Option<String>>,
    /// O dedo ou o botão desceu fora da caixa.
    outside: Cell<bool>,
    changed: Box<dyn Fn(&str)>,
    /// `true` quando a cor fica; `false` quando a de antes volta.
    ended: Box<dyn Fn(bool)>,
}

fn html(dropper: bool) -> String {
    let formats: String = Format::ALL
        .iter()
        .map(|f| {
            format!(
                "<label><input type=\"radio\" name=\"cor-formato\" value=\"{0}\"/>{0}</label>",
                f.name()
            )
        })
        .collect();
    let dropper = if dropper {
        "<button type=\"button\" data-cor-faz=\"gotas\">Conta-gotas</button>"
    } else {
        ""
    };
    format!(
        "<p class=\"cor-sel-nome\" id=\"cor-sel-nome\"></p>\
<div class=\"cor-sel-area\" role=\"slider\" tabindex=\"0\" autofocus aria-label=\"Saturação e brilho\" aria-describedby=\"cor-sel-dica\" aria-valuemin=\"0\" aria-valuemax=\"100\"><i></i></div>\
<p hidden id=\"cor-sel-dica\">Esquerda e direita mudam a saturação; para cima e para baixo, o brilho.</p>\
<input class=\"cor-sel-matiz\" type=\"range\" min=\"0\" max=\"359\" step=\"1\" aria-label=\"Matiz\"/>\
<div class=\"cor-sel-par\"><span><i class=\"cor-sel-antes\"></i>Antes</span><span><i class=\"cor-sel-agora\"></i>Agora</span>{dropper}</div>\
<div class=\"cor-sel-formatos\" role=\"radiogroup\" aria-label=\"Formato\">{formats}</div>\
<div class=\"cor-sel-linha\"><div class=\"cor-sel-campos\"></div><button type=\"button\" data-cor-faz=\"copiar\">Copiar</button></div>\
<p class=\"cor-sel-aviso\" role=\"status\"></p>\
<div class=\"cor-sel-fim\"><button type=\"button\" data-cor-faz=\"cancelar\">Cancelar</button><button type=\"button\" class=\"cor-sel-pronto\" data-cor-faz=\"pronto\">Pronto</button></div>"
    )
}

/// O construtor do conta-gotas, onde o navegador tem um.
fn dropper() -> Option<Function> {
    Reflect::get(&js_sys::global(), &JsValue::from_str("EyeDropper"))
        .ok()?
        .dyn_into()
        .ok()
}

/// Abre o conta-gotas e devolve a cor apontada; nada se o leitor desiste.
async fn drop_color() -> Option<String> {
    let tool = Reflect::construct(&dropper()?, &js_sys::Array::new()).ok()?;
    let open: Function = Reflect::get(&tool, &JsValue::from_str("open"))
        .ok()?
        .dyn_into()
        .ok()?;
    let promise: Promise = open.call0(&tool).ok()?.dyn_into().ok()?;
    let got = JsFuture::from(promise).await.ok()?;
    Reflect::get(&got, &JsValue::from_str("sRGBHex"))
        .ok()?
        .as_string()
}

impl Picker {
    /// Põe a caixa na página, fechada.
    pub(super) fn new(
        doc: &Document,
        changed: impl Fn(&str) + 'static,
        ended: impl Fn(bool) + 'static,
    ) -> Option<Rc<Self>> {
        let dialog: HtmlDialogElement = doc.create_element("dialog").ok()?.dyn_into().ok()?;
        dialog.set_class_name("cor-seletor");
        dialog
            .set_attribute("aria-labelledby", "cor-sel-nome")
            .ok()?;
        dialog.set_inner_html(&html(dropper().is_some()));
        doc.body()?.append_child(&dialog).ok()?;
        let find = |s: &str| dialog.query_selector(s).ok().flatten();
        let me = Rc::new(Self {
            area: find(".cor-sel-area")?.dyn_into().ok()?,
            knob: find(".cor-sel-area i")?,
            hue: find(".cor-sel-matiz")?.dyn_into().ok()?,
            before: find(".cor-sel-antes")?,
            now: find(".cor-sel-agora")?,
            fields: find(".cor-sel-campos")?,
            note: find(".cor-sel-aviso")?,
            dialog,
            color: Cell::new(Hsv::default()),
            format: Cell::new(Format::Hex),
            told: RefCell::new(None),
            outside: Cell::new(false),
            changed: Box::new(changed),
            ended: Box::new(ended),
        });
        me.bind();
        Some(me)
    }

    /// Abre a caixa ao lado de `anchor`, com a cor `hex` de `label`.
    pub(super) fn open(&self, anchor: &Element, label: &str, hex: &str) {
        if let Ok(Some(name)) = self.dialog.query_selector("#cor-sel-nome") {
            name.set_text_content(Some(label));
        }
        // o matiz de outra linha não vale para o cinza desta
        self.color.set(Hsv::default());
        self.set(hex);
        // embaixo da linha, ou em cima dela quando embaixo não cabe; os limites da janela ficam com o CSS
        let r = anchor.get_bounding_client_rect();
        let room = anchor
            .owner_document()
            .and_then(|d| d.document_element())
            .map_or(0.0, |h| f64::from(h.client_height()));
        let top = if r.bottom() + 6.0 + HEIGHT > room && r.top() > room - r.bottom() {
            r.top() - 6.0 - HEIGHT
        } else {
            r.bottom() + 6.0
        };
        let _ = self.dialog.set_attribute(
            "style",
            &format!(
                "left:max(8px,min({:.0}px,calc(100vw - {WIDTH}px - 8px)));top:max(8px,min({top:.0}px,calc(100dvh - {HEIGHT}px - 8px)))",
                r.left()
            ),
        );
        let _ = self.dialog.show_modal();
    }

    fn set(&self, hex: &str) {
        let c = parse(hex, self.color.get()).unwrap_or_default();
        self.color.set(c);
        *self.told.borrow_mut() = Some(c.hex());
        self.set_before(hex);
        self.build_fields();
        self.paint();
    }

    fn set_before(&self, hex: &str) {
        let _ = self
            .before
            .set_attribute("style", &format!("background:{hex}"));
    }

    /// A conta chegou com a caixa aberta: `now` é a cor em vigor, e `before` a que volta se o leitor cancela. O que ele está
    /// digitando só se perde se a cor for mesmo outra.
    pub(super) fn meet(&self, now: &str, before: &str) {
        if self.told.borrow().as_deref() != Some(now) {
            self.set(now);
        }
        self.set_before(before);
    }

    /// Fecha a caixa: com `keep`, a cor fica.
    pub(super) fn finish(&self, keep: bool) {
        if self.told.take().is_none() {
            return;
        }
        self.dialog.close();
        (self.ended)(keep);
    }

    /// A caixa em dia com a cor.
    fn paint(&self) {
        let c = self.color.get();
        let hex = c.hex();
        let (s, v) = (percent(c.s), percent(c.v));
        let _ = self.area.set_attribute(
            "style",
            &format!("background-color:hsl({:.1} 100% 50%)", c.h),
        );
        let _ = self.area.set_attribute("aria-valuenow", &s.to_string());
        let _ = self.area.set_attribute(
            "aria-valuetext",
            &format!("saturação {s}%, brilho {v}%, {hex}"),
        );
        let _ = self.knob.set_attribute(
            "style",
            &format!(
                "left:{:.2}%;top:{:.2}%;background:{hex}",
                c.s * 100.0,
                (1.0 - c.v) * 100.0
            ),
        );
        let degrees = c.degrees().to_string();
        if self.hue.value() != degrees {
            self.hue.set_value(&degrees);
        }
        let _ = self
            .hue
            .set_attribute("aria-valuetext", &format!("{degrees} graus, {hex}"));
        let _ = self
            .now
            .set_attribute("style", &format!("background:{hex}"));
        self.paint_fields();
    }

    fn inputs(&self) -> Vec<HtmlInputElement> {
        super::browser::all_in(&self.fields, "input")
            .into_iter()
            .filter_map(|i| i.dyn_into().ok())
            .collect()
    }

    fn paint_fields(&self) {
        for (i, text) in self
            .inputs()
            .iter()
            .zip(self.color.get().fields(self.format.get()))
        {
            i.set_value(&text);
            let _ = i.remove_attribute("aria-invalid");
        }
        self.say("");
    }

    /// Os campos do formato escolhido.
    fn build_fields(&self) {
        let format = self.format.get();
        let html: String = format
            .labels()
            .iter()
            .map(|(short, long)| {
                format!(
                    "<label><span aria-hidden=\"true\">{short}</span><input type=\"text\" aria-label=\"{long}\" autocomplete=\"off\" spellcheck=\"false\"/></label>"
                )
            })
            .collect();
        self.fields.set_inner_html(&html);
        if let Ok(Some(i)) = self
            .dialog
            .query_selector(&format!("input[value=\"{}\"]", format.name()))
            && let Ok(i) = i.dyn_into::<HtmlInputElement>()
        {
            i.set_checked(true);
        }
    }

    fn say(&self, text: &str) {
        if self.note.text_content().as_deref() != Some(text) {
            self.note.set_text_content(Some(text));
        }
    }

    /// Uma cor nova, do gesto que for: a caixa se pinta, e a tela só ouve quando o `#rrggbb` muda.
    fn take(&self, c: Hsv) {
        if self.told.borrow().is_none() {
            return;
        }
        self.color.set(c);
        self.paint();
        let hex = c.hex();
        if self.told.replace(Some(hex.clone())).as_deref() != Some(hex.as_str()) {
            (self.changed)(&hex);
        }
    }

    /// O ponteiro na área: a saturação de lado, o brilho de baixo para cima.
    fn point(&self, e: &PointerEvent) {
        let r = self.area.get_bounding_client_rect();
        if r.width() <= 0.0 || r.height() <= 0.0 {
            return;
        }
        let s = (f64::from(e.client_x()) - r.left()) / r.width();
        let v = 1.0 - (f64::from(e.client_y()) - r.top()) / r.height();
        self.take(Hsv {
            s: s.clamp(0.0, 1.0),
            v: v.clamp(0.0, 1.0),
            ..self.color.get()
        });
    }

    fn key(&self, e: &KeyboardEvent) {
        let step = if e.shift_key() { LEAP } else { STEP };
        let (ds, dv) = match e.key().as_str() {
            "ArrowRight" => (step, 0.0),
            "ArrowLeft" => (-step, 0.0),
            "ArrowUp" => (0.0, step),
            "ArrowDown" => (0.0, -step),
            "PageUp" => (0.0, LEAP),
            "PageDown" => (0.0, -LEAP),
            "Home" => (-1.0, 0.0),
            "End" => (1.0, 0.0),
            _ => return,
        };
        e.prevent_default();
        let c = self.color.get();
        self.take(Hsv {
            s: (c.s + ds).clamp(0.0, 1.0),
            v: (c.v + dv).clamp(0.0, 1.0),
            ..c
        });
    }

    /// O que o leitor digitou em `edited`. O que não é cor avisa e não muda nada. Devolve se valeu.
    fn typed(&self, edited: usize) -> bool {
        let inputs = self.inputs();
        let values: Vec<String> = inputs.iter().map(HtmlInputElement::value).collect();
        let format = self.format.get();
        if values == self.color.get().fields(format) {
            self.paint_fields();
            return true;
        }
        if let Some(c) = typed(format, edited, &values, self.color.get()) {
            self.take(c);
            return true;
        }
        if let Some(i) = inputs.get(edited) {
            let _ = i.set_attribute("aria-invalid", "true");
        }
        self.say(format.refusal());
        false
    }

    /// O campo do evento, pela posição.
    fn field_of(&self, e: &Event) -> Option<usize> {
        let target = e.target()?.dyn_into::<HtmlInputElement>().ok()?;
        self.inputs().iter().position(|i| *i == target)
    }

    fn act(self: &Rc<Self>, what: &str) {
        match what {
            // com um campo recusado, a caixa fica aberta com o aviso à vista
            "pronto" => {
                let refused = self
                    .inputs()
                    .iter()
                    .any(|i| i.has_attribute("aria-invalid"));
                if !refused {
                    self.finish(true);
                }
            }
            "cancelar" => self.finish(false),
            "copiar" => {
                let text = self.color.get().text(self.format.get());
                let me = Rc::clone(self);
                spawn_local(async move {
                    let done = me.copy(&text).await.is_some();
                    me.say(if done { COPIED } else { NOT_COPIED });
                });
            }
            "gotas" => {
                let me = Rc::clone(self);
                spawn_local(async move {
                    if let Some(c) = drop_color()
                        .await
                        .and_then(|hex| parse(&hex, me.color.get()))
                    {
                        me.take(c);
                    }
                });
            }
            _ => {}
        }
    }

    async fn copy(&self, text: &str) -> Option<()> {
        let navigator = web_sys::window()?.navigator();
        // fora de https não há área de transferência
        let clipboard = Reflect::get(&navigator, &JsValue::from_str("clipboard")).ok()?;
        if !clipboard.is_object() {
            return None;
        }
        JsFuture::from(navigator.clipboard().write_text(text))
            .await
            .ok()
            .map(drop)
    }

    fn bind(self: &Rc<Self>) {
        let me = Rc::clone(self);
        listen(&self.area, "pointerdown", move |e| {
            if let Ok(e) = e.dyn_into::<PointerEvent>()
                && e.button() == 0
            {
                let _ = me.area.set_pointer_capture(e.pointer_id());
                me.point(&e);
            }
        });
        let me = Rc::clone(self);
        listen(&self.area, "pointermove", move |e| {
            if let Ok(e) = e.dyn_into::<PointerEvent>()
                && me.area.has_pointer_capture(e.pointer_id())
            {
                me.point(&e);
            }
        });
        let me = Rc::clone(self);
        listen(&self.area, "keydown", move |e| {
            if let Ok(e) = e.dyn_into::<KeyboardEvent>() {
                me.key(&e);
            }
        });
        let me = Rc::clone(self);
        listen(&self.hue, "input", move |_| {
            if let Ok(h) = me.hue.value().parse() {
                me.take(Hsv {
                    h,
                    ..me.color.get()
                });
            }
        });
        let me = Rc::clone(self);
        listen(&self.fields, "change", move |e| {
            if let Some(i) = me.field_of(&e) {
                me.typed(i);
            }
        });
        // a cor inteira colada troca tudo na hora, em qualquer campo; o resto entra no campo como texto
        let me = Rc::clone(self);
        listen(&self.fields, "paste", move |e| {
            let Ok(e) = e.dyn_into::<ClipboardEvent>() else {
                return;
            };
            let text = e
                .clipboard_data()
                .and_then(|d| d.get_data("text").ok())
                .unwrap_or_default();
            let whole = me.format.get() == Format::Hex || text.contains(['#', '(']);
            if let Some(c) = parse(&text, me.color.get()).filter(|_| whole) {
                e.prevent_default();
                me.take(c);
            }
        });
        let me = Rc::clone(self);
        listen(&self.dialog, "change", move |e| {
            if let Some(f) = e
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                .filter(|i| i.type_() == "radio")
                .and_then(|i| Format::from_name(&i.value()))
            {
                me.format.set(f);
                me.build_fields();
                me.paint_fields();
            }
        });
        let me = Rc::clone(self);
        listen(&self.dialog, "pointerdown", move |e| {
            let on_dialog = e
                .target()
                .is_some_and(|t| t.dyn_ref::<HtmlDialogElement>().is_some());
            let r = me.dialog.get_bounding_client_rect();
            me.outside.set(
                on_dialog
                    && e.dyn_ref::<PointerEvent>().is_some_and(|e| {
                        let (x, y) = (f64::from(e.client_x()), f64::from(e.client_y()));
                        x < r.left() || x > r.right() || y < r.top() || y > r.bottom()
                    }),
            );
        });
        let me = Rc::clone(self);
        listen(&self.dialog, "click", move |e| {
            // o clique fora fecha e a cor fica, como no seletor do navegador
            if me.outside.take() {
                me.finish(true);
                return;
            }
            if let Some(what) = super::browser::closest(e.target(), "button[data-cor-faz]")
                .and_then(|b| b.get_attribute("data-cor-faz"))
            {
                me.act(&what);
            }
        });
        // o Esc fecha o `<dialog>` por conta do navegador: a cor de antes volta
        let me = Rc::clone(self);
        listen(&self.dialog, "close", move |_| me.finish(false));
    }
}
