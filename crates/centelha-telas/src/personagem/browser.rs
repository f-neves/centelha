//! A tela de `personagem/` no navegador: implementa [`Page`] com o DOM e liga as esperas (`debounce`) do salvar.
//! Nada aqui decide o que mostrar nem o que gravar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{FichaApi, SAVED_LABEL, SAVED_LABEL_MS, SaveApi};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    CustomEvent, Document, Element, Event, HtmlElement, HtmlTextAreaElement, UrlSearchParams,
    Window,
};

use super::{
    Editing, Page, SHEET_BUDGET, SHEET_CHANGED, SHEET_DEBOUNCE_MS, SHEET_EDIT, SHEET_EVENT,
    TEXT_DEBOUNCE_MS, TEXT_FIELDS, ids, load, save_sheet, save_text, text_field,
};

struct DomPage {
    window: Window,
    doc: Document,
}

impl DomPage {
    fn el(&self, id: &str) -> Option<Element> {
        self.doc.get_element_by_id(id)
    }

    fn textarea(&self, campo: &str) -> Option<HtmlTextAreaElement> {
        let selector = format!("textarea[data-campo=\"{campo}\"]");
        self.doc
            .query_selector(&selector)
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok())
    }
}

fn ms(v: u32) -> i32 {
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// O `debounce` da página do site atual: cada chamada desfaz a espera anterior e marca outra.
struct Debounce {
    window: Window,
    ms: u32,
    pending: Cell<Option<i32>>,
}

impl Debounce {
    fn new(window: &Window, ms: u32) -> Rc<Self> {
        Rc::new(Self {
            window: window.clone(),
            ms,
            pending: Cell::new(None),
        })
    }

    fn call(&self, f: impl FnOnce() + 'static) {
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

fn listen(target: &web_sys::EventTarget, name: &str, f: impl FnMut(Event) + 'static) {
    let cb = Closure::<dyn FnMut(Event)>::new(f);
    let _ = target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
    cb.forget();
}

impl Page for DomPage {
    fn query(&self, key: &str) -> Option<String> {
        let search = self.window.location().search().ok()?;
        UrlSearchParams::new_with_str(&search).ok()?.get(key)
    }

    fn text(&self, id: &str, text: &str) {
        if let Some(e) = self.el(id) {
            e.set_text_content(Some(text));
        }
    }

    fn html(&self, id: &str, html: &str) {
        if let Some(e) = self.el(id) {
            e.set_inner_html(html);
        }
    }

    fn hidden(&self, id: &str, hidden: bool) {
        if let Some(e) = self.el(id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
            e.set_hidden(hidden);
        }
    }

    fn link(&self, id: &str, href: &str, text: &str) {
        if let Some(e) = self.el(id) {
            let _ = e.set_attribute("href", href);
            e.set_text_content(Some(text));
        }
    }

    fn field(&self, campo: &str, value: &str, editable: bool) {
        if let Some(t) = self.textarea(campo) {
            t.set_value(value);
            t.set_read_only(!editable);
        }
    }

    fn last_crumb(&self, label: &str) {
        let last = self
            .doc
            .query_selector("nav.crumbs")
            .ok()
            .flatten()
            .and_then(|nav| nav.last_element_child());
        if let Some(e) = last.filter(|_| !label.is_empty()) {
            e.set_text_content(Some(label));
        }
    }

    fn saved(&self) {
        let Some(status) = self.el(ids::TEXT_STATUS) else {
            return;
        };
        status.set_text_content(Some(SAVED_LABEL));
        // como no site atual: cada "Salvo" apaga o texto 1,2 s depois
        let clear = Closure::once_into_js(move || status.set_text_content(Some("")));
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                clear.unchecked_ref(),
                ms(SAVED_LABEL_MS),
            );
    }

    fn crumbs(&self, html: &str) {
        let Some(main) = self.doc.query_selector("main.content").ok().flatten() else {
            return;
        };
        let nav = match main.query_selector("nav.crumbs").ok().flatten() {
            Some(nav) => nav,
            None => {
                let Ok(nav) = self.doc.create_element("nav") else {
                    return;
                };
                nav.set_class_name("crumbs");
                let _ = nav.set_attribute("aria-label", "Trilha de navegação");
                let _ = nav.set_attribute("data-pagefind-ignore", "");
                let _ = main.insert_before(&nav, main.first_child().as_ref());
                nav
            }
        };
        nav.set_inner_html(html);
    }

    fn sheet(&self, json: &str, budget: Option<i64>, editable: bool) {
        let script = match self.el(ids::SHEET_DATA) {
            Some(e) => e,
            None => {
                let Ok(e) = self.doc.create_element("script") else {
                    return;
                };
                let _ = e.set_attribute("type", "application/json");
                e.set_id(ids::SHEET_DATA);
                let parent = self
                    .el(ids::SHEET_WRAP)
                    .or_else(|| self.doc.body().map(Into::into));
                if let Some(p) = parent {
                    let _ = p.append_child(&e);
                }
                e
            }
        };
        match budget {
            Some(v) => {
                let _ = script.set_attribute(SHEET_BUDGET, &v.to_string());
            }
            None => {
                let _ = script.remove_attribute(SHEET_BUDGET);
            }
        }
        if editable {
            let _ = script.set_attribute(SHEET_EDIT, "");
        } else {
            let _ = script.remove_attribute(SHEET_EDIT);
        }
        // pelo `textContent`: o texto nunca é lido como HTML, nem com um "</script>" dentro
        script.set_text_content(Some(json));
        if let Ok(ev) = Event::new(SHEET_EVENT) {
            let _ = self.window.dispatch_event(&ev);
        }
    }

    fn replace(&self, url: &str) {
        let _ = self.window.location().replace(url);
    }

    fn here(&self) -> String {
        let l = self.window.location();
        format!(
            "{}{}",
            l.pathname().unwrap_or_default(),
            l.search().unwrap_or_default()
        )
    }
}

/// Monta a tela no documento: pede a ficha, escreve o que veio e, para quem pode editar, liga o salvar dos
/// textos e da ficha.
pub async fn montar<A: FichaApi + SaveApi + 'static>(doc: &Document, base: &str, api: A) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let page = Rc::new(DomPage {
        window: window.clone(),
        doc: doc.clone(),
    });
    let api = Rc::new(api);
    // a ilha pode mandar a primeira mudança enquanto a tela ainda escreve: o ouvinte da ficha entra antes, e a
    // última mudança que chegar antes de a abertura terminar fica guardada e grava quando ela termina
    let editing: Rc<RefCell<Option<Rc<Editing>>>> = Rc::new(RefCell::new(None));
    let early: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    {
        let (p, a, ed, kept) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&editing),
            Rc::clone(&early),
        );
        let wait = Debounce::new(&window, SHEET_DEBOUNCE_MS);
        listen(&window, SHEET_CHANGED, move |e| {
            let Some(detail) = e
                .dyn_ref::<CustomEvent>()
                .and_then(|c| c.detail().as_string())
            else {
                return;
            };
            let (p, a, ed, kept) = (
                Rc::clone(&p),
                Rc::clone(&a),
                Rc::clone(&ed),
                Rc::clone(&kept),
            );
            wait.call(move || {
                let Some(editing) = ed.borrow().clone() else {
                    *kept.borrow_mut() = Some(detail);
                    return;
                };
                spawn_local(async move { save_sheet(&*p, &*a, &editing, &detail).await });
            });
        });
    }
    let Some(opened) = load(&*page, &*api, base).await else {
        return;
    };
    let opened = Rc::new(opened);
    *editing.borrow_mut() = Some(Rc::clone(&opened));
    let pending = early.borrow_mut().take();
    if let Some(detail) = pending {
        save_sheet(&*page, &*api, &opened, &detail).await;
    }
    for campo in TEXT_FIELDS {
        let (Some(area), Some(field)) = (page.textarea(campo), text_field(campo)) else {
            continue;
        };
        let (p, a, ed) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&opened));
        let wait = Debounce::new(&window, TEXT_DEBOUNCE_MS);
        let source = area.clone();
        listen(&area, "input", move |_| {
            let value = source.value();
            let (p, a, ed) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&ed));
            wait.call(move || {
                spawn_local(async move { save_text(&*p, &*a, &ed, field, &value).await });
            });
        });
    }
}
