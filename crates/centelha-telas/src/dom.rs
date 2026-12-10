//! Peças do DOM que mais de uma tela usa: os milissegundos para o `setTimeout`, o `debounce` do site atual e o
//! `addEventListener` que vive enquanto a página vive.

use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Event, EventTarget, Window};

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
