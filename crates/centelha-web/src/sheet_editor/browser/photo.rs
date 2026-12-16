//! A ficha, fatia 10: a foto que o jogador pôs na peça (R31) e a ampliação
//! da arte.
//!
//! Port de `imgSlot`, `blocoEnquadra`, `enquadraFoto`, dos ouvintes da barra
//! de zoom, do "reenquadrar" e do arrasto da foto em `src/lib/ficha-engine.ts`,
//! e do lightbox do `FichaSkeleton.astro`. A conta do enquadramento é do motor
//! (`photo_frame`, `photo_zoom`, `set_photo_zoom`, `reset_photo_frame`,
//! `photo_placement`, `ZOOM_MAX`); aqui ficam o HTML, as medidas do quadro e
//! os eventos.
//!
//! Só a foto do jogador é enquadrada (a exceção da R31). A arte do sistema
//! continua inteira, e a ampliação a mostra inteira (R10 e R32). A arte do
//! sistema é a imagem do Armorium, quando o item tem (`super::armorium`), ou
//! a folha recortada antiga.
//!
//! Faltas de propósito: o envio e a remoção do arquivo (o ✎ "Trocar a
//! imagem", o × "Tirar a imagem", o "＋ imagem" e o "escolher uma imagem…")
//! são da fase 3, com o Supabase Storage.

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use std::rc::Rc;

use centelha_engine::js::{self, number_to_string as num};
use centelha_engine::sheet::{
    ZOOM_MAX, photo_frame, photo_placement, photo_zoom, reset_photo_frame, set_photo_zoom,
};
use leptos::serde_json::Value;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, HtmlImageElement, HtmlInputElement, PointerEvent};

use super::arsenal::{by_attr, elements, js_text};
use super::{Editor, escape, listen};

/// Os dois quadros com peças de foto.
const BOXES: [&str; 2] = ["eq-arsenal", "eq-armaduras"];

/// O endereço da foto que pode virar `src`: `https:` ou um caminho do próprio
/// site (`/...`, sem `//`). O site atual aceita qualquer texto (escapado);
/// aqui `javascript:`, `data:`, `http:` e o caminho de outro servidor ficam de
/// fora, e a peça mostra a arte como se não tivesse foto.
pub(super) fn safe_url(piece: &Value) -> Option<String> {
    let url = piece
        .get("img")
        .filter(|v| super::js_truthy(Some(v)))
        .map(js_text)?;
    let lower = url.trim_start().to_ascii_lowercase();
    let own_path = lower.starts_with('/') && !lower.starts_with("//") && !lower.starts_with("/\\");
    (lower.starts_with("https://") || own_path).then_some(url)
}

/// A lupa que abre a ampliação.
fn zoom_button(attr: &str, value: &str, name: &str) -> String {
    let n = escape(name);
    format!(
        "<button type=\"button\" class=\"eq-img-zoom\" {attr}=\"{}\" data-eq-zoom-nome=\"{n}\" title=\"Ampliar\" aria-label=\"Ampliar a imagem de {n}\"></button>",
        escape(value)
    )
}

/// `imgSlot`: a foto (com a moldura em enquadramento quando o ajuste está
/// aberto), a arte do sistema com a lupa, ou o quadro vazio. `ro`: a ficha
/// salva, só para ler (sem enquadramento, sem a dica do arrasto, e a arte num
/// `<span>`, como o `readOnly` do site atual).
pub(super) fn piece_slot(
    key: &str,
    piece: &Value,
    class: &str,
    name: &str,
    art: &str,
    open: bool,
    ro: bool,
) -> String {
    if let Some(url) = safe_url(piece) {
        let z = photo_zoom(piece.get("enq"));
        let k = escape(key);
        return format!(
            "<div class=\"eq-img {class} tem{}\" data-eq-quadro=\"{k}\"><img class=\"eq-foto\" src=\"{}\" alt=\"\" draggable=\"false\" data-eq-foto=\"{k}\" style=\"--z:{}\" />{}{}</div>",
            if open && !ro { " enq" } else { "" },
            escape(&url),
            num(z),
            zoom_button("data-eq-zoom", &url, name),
            if ro {
                ""
            } else {
                "<span class=\"eq-enq-dica\" aria-hidden=\"true\">arraste para deslocar</span>"
            }
        );
    }
    if art.is_empty() {
        return format!("<span class=\"eq-img {class}\" aria-hidden=\"true\"></span>");
    }
    let tag = if ro { "span" } else { "div" };
    // a imagem do Armorium, na versão guardada na peça (ADR 0014)
    // (a imagem inteira: o quadro da peça tem 20rem, mais que a miniatura)
    if let Some((_, full, version)) = super::armorium::image(art, Some(piece)) {
        let label = if name.is_empty() {
            "Arte da peça".to_owned()
        } else {
            format!("{name} ({version})")
        };
        return format!(
            "<{tag} class=\"eq-img {class} arte armorium\"><img class=\"eq-arte-img\" src=\"{}\" alt=\"{}\" loading=\"lazy\" decoding=\"async\" />{}</{tag}>",
            escape(&full),
            escape(&label),
            zoom_button("data-eq-zoom", &full, name)
        );
    }
    format!(
        "<{tag} class=\"eq-img {class} arte\"><span class=\"eq-arte arte-{}\" role=\"img\" aria-label=\"{}\"></span>{}</{tag}>",
        escape(art),
        escape(if name.is_empty() {
            "Arte da peça"
        } else {
            name
        }),
        zoom_button("data-eq-zoom-arte", art, name)
    )
}

/// `blocoEnquadra`: a barra de zoom e o "reenquadrar", no painel de ajuste,
/// só para a peça com foto. Nada na ficha salva (`ro`).
pub(super) fn frame_block(key: &str, piece: &Value, ro: bool) -> String {
    if ro || safe_url(piece).is_none() {
        return String::new();
    }
    let pct = num(js::round(photo_zoom(piece.get("enq")) * 100.0));
    let k = escape(key);
    format!(
        "<div class=\"eqm-enq\"><span class=\"eqm-enq-rot\">Enquadramento</span><div class=\"eqm-enq-linha\"><input type=\"range\" data-enq-z=\"{k}\" min=\"100\" max=\"{}\" step=\"5\" value=\"{pct}\" aria-label=\"Zoom da imagem\" /><output class=\"eqm-enq-v\" data-enq-v=\"{k}\">{pct}%</output><button type=\"button\" class=\"eqm-reset\" data-enq-reset=\"{k}\">reenquadrar</button></div></div>",
        num(ZOOM_MAX * 100.0)
    )
}

/// A peça de uma chave (`ars:<uid>` ou `arm:<uid>`), copiada.
fn piece_of(sheet: &Value, key: &str) -> Option<Value> {
    let (kind, uid) = key.split_once(':')?;
    let list = if kind == "arm" {
        sheet.get("equip")?.get("armaduras")?
    } else {
        sheet.get("arsenal")?
    };
    list.as_array()?
        .iter()
        .find(|p| p.get("uid").and_then(Value::as_str) == Some(uid))
        .cloned()
}

/// O que sobra para deslocar, em pixels (`maxX`, `maxY`).
type Room = (f64, f64);

impl Editor {
    /// `enquadraFoto`: aplica o enquadramento da peça na foto e devolve quanto
    /// ainda dá para deslocar.
    fn frame_photo(&self, img: &HtmlImageElement) -> Option<Room> {
        let key = img.get_attribute("data-eq-foto")?;
        let piece = piece_of(&self.sheet.borrow(), &key)?;
        let frame = photo_frame(Some(&piece));
        let style = img.style();
        let _ = style.set_property("--z", &num(frame.zoom));
        let quad = img.parent_element()?;
        let r = quad.get_bounding_client_rect();
        let natural = (
            f64::from(img.natural_width()),
            f64::from(img.natural_height()),
        );
        let place = photo_placement(&frame, natural, (r.width(), r.height()))?;
        let _ = style.set_property("--tx", &format!("{}px", num(place.shift_x)));
        let _ = style.set_property("--ty", &format!("{}px", num(place.shift_y)));
        let _ = quad
            .class_list()
            .toggle_with_force("desloca", place.can_shift);
        Some((place.max_x, place.max_y))
    }

    /// `enquadraTodas`: as fotos que já carregaram (as outras, no `load`).
    pub(super) fn frame_all(&self) {
        for id in BOXES {
            let Some(b) = self.el(id) else { continue };
            for img in elements(&b, ".eq-foto") {
                if let Ok(img) = img.dyn_into::<HtmlImageElement>()
                    && img.complete()
                {
                    self.frame_photo(&img);
                }
            }
        }
    }
}

fn photo_in(b: &Element, key: &str) -> Option<HtmlImageElement> {
    by_attr(b, "data-eq-foto", key).and_then(|i| i.dyn_into().ok())
}

/// Com o ajuste aberto, a foto entra em enquadramento (o arrasto dela desloca
/// a imagem em vez de reordenar o card).
pub(super) fn toggle_frame_mode(b: &Element, key: &str, open: bool) {
    if let Some(q) = by_attr(b, "data-eq-quadro", key) {
        let _ = q.class_list().toggle_with_force("enq", open);
    }
}

/// Um arrasto de foto em curso.
struct Drag {
    quad: Element,
    img: HtmlImageElement,
    key: String,
    start: centelha_engine::sheet::PhotoFrame,
    room: Room,
    x0: f64,
    y0: f64,
}

type DragCell = Rc<std::cell::RefCell<Option<Drag>>>;

/// O `pointerdown` na foto em enquadramento: começa o arrasto se sobra o que
/// deslocar.
fn start_drag(ed: &Editor, cell: &DragCell, quad: &Element, ev: &PointerEvent) {
    let Some(img) = quad
        .query_selector(".eq-foto")
        .ok()
        .flatten()
        .and_then(|i| i.dyn_into::<HtmlImageElement>().ok())
    else {
        return;
    };
    let Some(key) = quad.get_attribute("data-eq-quadro") else {
        return;
    };
    let Some(piece) = piece_of(&ed.sheet.borrow(), &key) else {
        return;
    };
    let Some(room) = ed.frame_photo(&img) else {
        return;
    };
    if room.0 == 0.0 && room.1 == 0.0 {
        return;
    }
    ev.prevent_default();
    let _ = quad.class_list().add_1("puxando");
    *cell.borrow_mut() = Some(Drag {
        quad: quad.clone(),
        img,
        key,
        start: photo_frame(Some(&piece)),
        room,
        x0: client(ev, "clientX"),
        y0: client(ev, "clientY"),
    });
}

fn move_drag(ed: &Editor, d: &Drag, ev: &PointerEvent) {
    let (max_x, max_y) = d.room;
    // o ponteiro anda na tela; a foto anda dentro da escala, daí o zoom
    let px = if max_x == 0.0 {
        0.0
    } else {
        d.start.offset_x + (client(ev, "clientX") - d.x0) / d.start.zoom / max_x
    };
    let py = if max_y == 0.0 {
        0.0
    } else {
        d.start.offset_y + (client(ev, "clientY") - d.y0) / d.start.zoom / max_y
    };
    let clamp = |v: f64| js::max(-1.0, js::min(1.0, v));
    if let Some(o) = piece_mut(&mut ed.sheet.borrow_mut(), &d.key).and_then(Value::as_object_mut) {
        o.insert(
            "enq".into(),
            leptos::serde_json::json!({"z": d.start.zoom, "px": clamp(px), "py": clamp(py)}),
        );
    }
    ed.frame_photo(&d.img);
}

fn bind_drag(ed: &Rc<Editor>) -> DragCell {
    let cell: DragCell = Rc::new(std::cell::RefCell::new(None));
    let Some(window) = web_sys::window() else {
        return cell;
    };
    {
        let (e, c) = (ed.clone(), cell.clone());
        listen(&window, "pointermove", move |ev| {
            if let (Some(d), Some(p)) = (c.borrow().as_ref(), ev.dyn_ref::<PointerEvent>()) {
                move_drag(&e, d, p);
            }
        });
    }
    for t in ["pointerup", "pointercancel"] {
        let (e, c) = (ed.clone(), cell.clone());
        listen(&window, t, move |_| {
            if let Some(d) = c.borrow_mut().take() {
                let _ = d.quad.class_list().remove_1("puxando");
                e.save();
            }
        });
    }
    cell
}

/// A peça de uma chave, para mudar o enquadramento no arrasto.
fn piece_mut<'a>(sheet: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    let (kind, uid) = key.split_once(':')?;
    let list = if kind == "arm" {
        sheet.get_mut("equip")?.get_mut("armaduras")?
    } else {
        sheet.get_mut("arsenal")?
    };
    list.as_array_mut()?
        .iter_mut()
        .find(|p| p.get("uid").and_then(Value::as_str) == Some(uid))
}

/// `clientX`/`clientY` com a fração (o `web_sys` dá inteiro).
fn client(ev: &PointerEvent, k: &str) -> f64 {
    js_sys::Reflect::get(ev, &k.into())
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0)
}

fn bind_box(ed: &Rc<Editor>, b: &Element, cell: &DragCell) {
    {
        // `load` não sobe na árvore: só se pega na captura
        let e = ed.clone();
        let cb = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
            move |ev: web_sys::Event| {
                if let Some(img) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlImageElement>().ok())
                    && img.class_list().contains("eq-foto")
                {
                    e.frame_photo(&img);
                }
            },
        );
        let _ =
            b.add_event_listener_with_callback_and_bool("load", cb.as_ref().unchecked_ref(), true);
        cb.forget();
    }
    {
        let (e, bx) = (ed.clone(), b.clone());
        listen(b, "click", move |ev| {
            let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            let Some(z) = t
                .closest("[data-enq-reset]")
                .ok()
                .flatten()
                .filter(|_| !e.read_only)
            else {
                return;
            };
            let key = z.get_attribute("data-enq-reset").unwrap_or_default();
            reset_photo_frame(&mut e.sheet.borrow_mut(), &key);
            e.save();
            if let Some(r) =
                by_attr(&bx, "data-enq-z", &key).and_then(|r| r.dyn_into::<HtmlInputElement>().ok())
            {
                r.set_value("100");
            }
            if let Some(v) = by_attr(&bx, "data-enq-v", &key) {
                v.set_text_content(Some("100%"));
            }
            if let Some(img) = photo_in(&bx, &key) {
                e.frame_photo(&img);
            }
        });
    }
    {
        let (e, bx) = (ed.clone(), b.clone());
        listen(b, "input", move |ev| {
            let Some(r) = ev
                .target()
                .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                .filter(|r| !e.read_only && r.has_attribute("data-enq-z"))
            else {
                return;
            };
            let key = r.get_attribute("data-enq-z").unwrap_or_default();
            set_photo_zoom(&mut e.sheet.borrow_mut(), &key, &r.value());
            let z = piece_of(&e.sheet.borrow(), &key).map_or(1.0, |p| photo_zoom(p.get("enq")));
            if let Some(v) = by_attr(&bx, "data-enq-v", &key) {
                v.set_text_content(Some(&format!("{}%", num(js::round(z * 100.0)))));
            }
            if let Some(img) = photo_in(&bx, &key) {
                e.frame_photo(&img);
            }
            e.save();
        });
    }
    let (e, cell) = (ed.clone(), cell.clone());
    listen(b, "pointerdown", move |ev| {
        if e.read_only {
            return;
        }
        let Some(p) = ev.dyn_ref::<PointerEvent>() else {
            return;
        };
        if let Some(q) = p
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.closest(".eq-img.enq").ok().flatten())
        {
            start_drag(&e, &cell, &q, p);
        }
    });
}

/// A ampliação da arte (`#eq-lightbox`): a foto no `<img>`, a arte do
/// sistema no recorte de CSS, inteira.
fn bind_lightbox(ed: &Editor) {
    let doc = ed.document.clone();
    let get = |id: &str| doc.get_element_by_id(id);
    let (Some(lb), Some(img), Some(cap), Some(art)) = (
        get("eq-lightbox").and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        get("eq-lb-img").and_then(|e| e.dyn_into::<HtmlImageElement>().ok()),
        get("eq-lb-cap"),
        get("eq-lb-arte").and_then(|e| e.dyn_into::<HtmlElement>().ok()),
    ) else {
        return;
    };
    let close = {
        let (lb, img, art, doc) = (lb.clone(), img.clone(), art.clone(), doc.clone());
        Rc::new(move || {
            lb.set_hidden(true);
            img.set_src("");
            art.set_class_name("eq-arte");
            if let Some(b) = doc.body() {
                let _ = b.style().set_property("overflow", "");
            }
        })
    };
    {
        let (lb, close, doc) = (lb.clone(), close.clone(), doc.clone());
        listen(&ed.document, "click", move |ev| {
            let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            if let Some(z) = t
                .closest("[data-eq-zoom], [data-eq-zoom-arte]")
                .ok()
                .flatten()
            {
                let name = z.get_attribute("data-eq-zoom-nome").unwrap_or_default();
                let label = format!("Imagem de {}", if name.is_empty() { "item" } else { &name });
                if let Some(id) = z.get_attribute("data-eq-zoom-arte") {
                    // a proporção vem da arte de origem (arma, escudo ou armadura)
                    let mold = z
                        .closest(".eq-img")
                        .ok()
                        .flatten()
                        .and_then(|i| i.query_selector(".eq-arte").ok().flatten())
                        .unwrap_or_else(|| z.clone());
                    let ar = web_sys::window()
                        .and_then(|w| w.get_computed_style(&mold).ok().flatten())
                        .and_then(|s| s.get_property_value("--arte-ar").ok())
                        .unwrap_or_default();
                    img.set_hidden(true);
                    art.set_hidden(false);
                    art.set_class_name(&format!("eq-arte arte-{id}"));
                    let _ = art.style().set_property("--arte-ar", &ar);
                    let _ = art.set_attribute("aria-label", &label);
                } else {
                    art.set_hidden(true);
                    img.set_hidden(false);
                    img.set_src(&z.get_attribute("data-eq-zoom").unwrap_or_default());
                    img.set_alt(&label);
                }
                cap.set_text_content(Some(&name));
                lb.set_hidden(false);
                if let Some(b) = doc.body() {
                    let _ = b.style().set_property("overflow", "hidden");
                }
                return;
            }
            let on_lb = t.is_same_node(Some(&lb));
            if !lb.hidden() && (on_lb || t.closest(".eq-lb-fechar").ok().flatten().is_some()) {
                close();
            }
        });
    }
    listen(&ed.document, "keydown", move |ev| {
        if let Some(k) = ev.dyn_ref::<web_sys::KeyboardEvent>()
            && k.key() == "Escape"
            && !lb.hidden()
        {
            close();
        }
    });
}

pub(super) fn bind(ed: &Rc<Editor>) {
    let cell = bind_drag(ed);
    for id in BOXES {
        if let Some(b) = ed.el(id) {
            bind_box(ed, &b, &cell);
        }
    }
    bind_lightbox(ed);
}
