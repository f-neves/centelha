//! A tela de `personagem/` no navegador: implementa [`Page`] com o DOM. Nada aqui decide o que mostrar.

use centelha_supabase::FichaApi;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, Event, HtmlElement, HtmlTextAreaElement, UrlSearchParams, Window,
};

use super::{Page, SHEET_BUDGET, SHEET_EVENT, ids, load};

struct DomPage {
    window: Window,
    doc: Document,
}

impl DomPage {
    fn el(&self, id: &str) -> Option<Element> {
        self.doc.get_element_by_id(id)
    }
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

    fn field(&self, campo: &str, value: &str) {
        let selector = format!("textarea[data-campo=\"{campo}\"]");
        if let Some(t) = self
            .doc
            .query_selector(&selector)
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok())
        {
            t.set_value(value);
            t.set_read_only(true);
        }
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

    fn sheet(&self, json: &str, budget: Option<i64>) {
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

/// Monta a tela no documento: pede a ficha e escreve o que veio.
pub async fn montar<A: FichaApi>(doc: &Document, base: &str, api: A) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let page = DomPage {
        window,
        doc: doc.clone(),
    };
    load(&page, &api, base).await;
}
