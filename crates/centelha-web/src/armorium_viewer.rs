//! O visor da galeria do Armorium (ADR 0014): o clique numa peça abre a
//! imagem inteira cobrindo a tela, como o visor do bestiário, com o nome e a
//! versão embaixo. O clique na imagem amplia mais (`crate::zoom`); o clique
//! fora dela, o ✕ e o `Esc` fecham. Sem WebAssembly, o link da peça abre a
//! imagem sozinha.

use leptos::prelude::*;

/// Liga o visor. Não desenha nada: o `<dialog id="av-visor">` sai do gerador.
#[island]
pub fn ArmoriumViewer() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod browser {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Document, Element, HtmlDialogElement, HtmlImageElement};

    fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    fn body_overflow(document: &Document, value: &str) {
        if let Some(b) = document.body() {
            let _ = b.style().set_property("overflow", value);
        }
    }

    pub(super) fn start() {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let (Some(dialog), Some(img), Some(cap)) = (
            document
                .get_element_by_id("av-visor")
                .and_then(|e| e.dyn_into::<HtmlDialogElement>().ok()),
            document
                .get_element_by_id("av-visor-img")
                .and_then(|e| e.dyn_into::<HtmlImageElement>().ok()),
            document.get_element_by_id("av-visor-cap"),
        ) else {
            return;
        };
        crate::zoom::bind(&dialog, &img);
        // o clique numa peça da galeria: o visor no lugar do link
        {
            let (doc, dialog, img, cap) =
                (document.clone(), dialog.clone(), img.clone(), cap.clone());
            listen(&document, "click", move |ev| {
                // Ctrl, Cmd, Shift ou o botão do meio: o navegador abre a imagem
                // em outra aba, como num link comum
                if let Some(m) = ev.dyn_ref::<web_sys::MouseEvent>()
                    && (m.ctrl_key() || m.meta_key() || m.shift_key() || m.button() != 0)
                {
                    return;
                }
                let Some(a) = ev
                    .target()
                    .and_then(|t| t.dyn_into::<Element>().ok())
                    .and_then(|t| t.closest("a.av-img").ok().flatten())
                else {
                    return;
                };
                ev.prevent_default();
                let alt = a
                    .query_selector("img")
                    .ok()
                    .flatten()
                    .and_then(|i| i.get_attribute("alt"))
                    .unwrap_or_default();
                crate::zoom::reset(&dialog);
                img.set_src(&a.get_attribute("href").unwrap_or_default());
                img.set_alt(&alt);
                cap.set_text_content(Some(&alt));
                if !dialog.open() {
                    let _ = dialog.show_modal();
                }
                body_overflow(&doc, "hidden");
            });
        }
        // fora da imagem (o fundo, a legenda, o ✕) fecha; o clique na imagem
        // não chega aqui (é o zoom)
        {
            let dialog2 = dialog.clone();
            listen(&dialog, "click", move |_| dialog2.close());
        }
        let (doc, d, im) = (document.clone(), dialog.clone(), img.clone());
        listen(&dialog, "close", move |_| {
            crate::zoom::reset(&d);
            let _ = im.remove_attribute("src");
            body_overflow(&doc, "");
        });
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}
