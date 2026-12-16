//! O zoom a mais do visor de imagem (o do bestiário e o do Armorium): com o
//! visor aberto, o clique na imagem a amplia mais, a partir do ponto clicado;
//! mexer o ponteiro sobre ela anda pela imagem ampliada; outro clique volta ao
//! tamanho do visor. A imagem continua inteira no visor; a ampliação é só
//! enquanto o leitor quer (como a lupa da foto da peça na ficha).
//!
//! Só o comportamento: o CSS (`.zoom-mais`) e o fechar ficam com cada visor.

/// A classe do visor com o zoom a mais.
pub const CLASS: &str = "zoom-mais";

#[cfg(feature = "hydrate")]
mod browser {
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Element, HtmlElement, HtmlImageElement, MouseEvent};

    use super::CLASS;

    fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    /// O ponto do ponteiro na imagem, em porcentagem inteira, como origem da
    /// escala. Inteira de propósito: formatar `f64` traz para o WebAssembly a
    /// máquina de texto de ponto flutuante (uns 10 KB com gzip).
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a porcentagem já está entre 0 e 100"
    )]
    fn aim(img: &HtmlImageElement, ev: &MouseEvent) {
        let r = img.get_bounding_client_rect();
        if r.width() <= 0.0 || r.height() <= 0.0 {
            return;
        }
        let pct = |v: f64| (v * 100.0).clamp(0.0, 100.0).round() as u32;
        let x = pct((f64::from(ev.client_x()) - r.left()) / r.width());
        let y = pct((f64::from(ev.client_y()) - r.top()) / r.height());
        let el: &HtmlElement = img;
        let _ = el
            .style()
            .set_property("transform-origin", &format!("{x}% {y}%"));
    }

    /// Liga o zoom a mais na imagem do visor `root`. O clique na imagem não
    /// chega ao visor (que fecha no clique fora dela).
    pub fn bind(root: &Element, img: &HtmlImageElement) {
        {
            let (root, im) = (root.clone(), img.clone());
            listen(img, "click", move |ev| {
                ev.stop_propagation();
                let on = !root.class_list().contains(CLASS);
                if let Some(m) = ev.dyn_ref::<MouseEvent>() {
                    aim(&im, m);
                }
                let _ = root.class_list().toggle_with_force(CLASS, on);
            });
        }
        {
            // as medidas naturais, para o CSS dar o maior tamanho que cabe
            let im = img.clone();
            listen(img, "load", move |_| {
                let el: &HtmlElement = &im;
                let style = el.style();
                let _ = style.set_property("--w", &im.natural_width().to_string());
                let _ = style.set_property("--h", &im.natural_height().to_string());
            });
        }
        let (root, im) = (root.clone(), img.clone());
        listen(img, "pointermove", move |ev| {
            if root.class_list().contains(CLASS)
                && let Some(m) = ev.dyn_ref::<MouseEvent>()
            {
                aim(&im, m);
            }
        });
    }

    /// Volta ao tamanho do visor (ao trocar de imagem ou fechar).
    pub fn reset(root: &Element) {
        let _ = root.class_list().remove_1(CLASS);
    }
}

#[cfg(feature = "hydrate")]
pub use browser::{bind, reset};
