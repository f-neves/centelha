//! Peças do DOM que mais de uma tela usa: os milissegundos para o `setTimeout`, o `debounce` do site atual e o
//! `addEventListener` que vive enquanto a página vive.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, Event, EventTarget, RequestInit, Response, Window};

/// Quanto se espera um arquivo do site, em milissegundos: sem prazo, ele prenderia os botões da lista.
const SITE_MS: u32 = 10_000;

/// Os milissegundos como o `setTimeout` os recebe.
pub(crate) fn ms(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// O `debounce` do site atual: cada chamada desfaz a espera anterior e marca outra.
pub(crate) struct Debounce {
    window: Window,
    ms: u32,
    pending: Cell<Option<i32>>,
}

impl Debounce {
    pub(crate) fn new(window: &Window, ms: u32) -> Rc<Self> {
        Rc::new(Self {
            window: window.clone(),
            ms,
            pending: Cell::new(None),
        })
    }

    pub(crate) fn call(&self, f: impl FnOnce() + 'static) {
        if let Some(id) = self.pending.take() {
            self.window.clear_timeout_with_handle(id);
        }
        let run = Closure::once_into_js(f);
        self.pending.set(
            self.window
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    run.unchecked_ref(),
                    ms(self.ms),
                )
                .ok(),
        );
    }
}

/// Liga `f` ao evento `name`; os elementos vivem enquanto a página vive.
pub(crate) fn listen(target: &EventTarget, name: &str, f: impl FnMut(Event) + 'static) {
    let cb = Closure::<dyn FnMut(Event)>::new(f);
    let _ = target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
    cb.forget();
}

/// A data de um instante em ISO, na hora de quem lê. O que não é data dá vazio.
pub(crate) fn date_text(iso: &str) -> String {
    let d = js_sys::Date::new(&JsValue::from_str(iso));
    if d.get_time().is_nan() {
        return String::new();
    }
    let day = String::from(d.to_locale_date_string("pt-BR", &JsValue::UNDEFINED));
    format!("{day} às {:02}:{:02}", d.get_hours(), d.get_minutes())
}

/// O texto de um arquivo do próprio site, com prazo.
pub(crate) async fn site_text(window: &Window, url: &str) -> Option<String> {
    let init = RequestInit::new();
    init.set_signal(Some(&AbortSignal::timeout_with_u32(SITE_MS)));
    let r: Response = JsFuture::from(window.fetch_with_str_and_init(url, &init))
        .await
        .ok()?
        .dyn_into()
        .ok()?;
    if !r.ok() {
        return None;
    }
    JsFuture::from(r.text().ok()?).await.ok()?.as_string()
}

/// O caminho da página, com a consulta.
pub(crate) fn here(window: &Window) -> String {
    let l = window.location();
    format!(
        "{}{}",
        l.pathname().unwrap_or_default(),
        l.search().unwrap_or_default()
    )
}

/// Um UUID v4 em minúsculas: o `crypto.randomUUID()` do navegador; sem ele (fora de contexto seguro), pelo `Math.random`.
pub(crate) fn new_uuid(window: &Window) -> String {
    let own = || {
        let crypto = js_sys::Reflect::get(window, &JsValue::from_str("crypto")).ok()?;
        let make = js_sys::Reflect::get(&crypto, &JsValue::from_str("randomUUID")).ok()?;
        let make = make.dyn_into::<js_sys::Function>().ok()?;
        make.call0(&crypto).ok()?.as_string()
    };
    own().unwrap_or_else(|| crate::uuid_from(js_sys::Math::random))
}
