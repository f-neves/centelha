//! A tela de `admin/` no navegador: acha os elementos de [`ids`], implementa [`Page`] com eles e liga os botões
//! de cada linha ao fluxo de [`super`]. Os diálogos são os do site (`ui_dialog`), nunca os do navegador.

use std::rc::Rc;

use centelha_supabase::{AccountApi, AdminApi};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Element, HtmlButtonElement, HtmlElement, Window};

use crate::dom::listen;
use crate::ui_dialog::{self, Dialog};

use super::{AdminChange, Page, ids};

struct DomPage {
    window: Window,
    doc: Document,
    loading: HtmlElement,
    denied: HtmlElement,
    content: HtmlElement,
    table: HtmlElement,
}

fn by_id<T: JsCast>(doc: &Document, id: &str) -> Option<T> {
    doc.get_element_by_id(id)?.dyn_into::<T>().ok()
}

impl DomPage {
    fn find(doc: &Document) -> Option<Self> {
        Some(Self {
            window: web_sys::window()?,
            doc: doc.clone(),
            loading: by_id(doc, ids::LOADING)?,
            denied: by_id(doc, ids::DENIED)?,
            content: by_id(doc, ids::CONTENT)?,
            table: by_id(doc, ids::TABLE)?,
        })
    }
}

impl Page for DomPage {
    fn show_denied(&self) {
        self.loading.set_hidden(true);
        self.content.set_hidden(true);
        self.denied.set_hidden(false);
    }

    fn show_content(&self) {
        self.loading.set_hidden(true);
        self.denied.set_hidden(true);
        self.content.set_hidden(false);
    }

    fn loading_failed(&self, text: &str) {
        self.loading.set_text_content(Some(text));
        let _ = self.loading.class_list().add_1("erro");
        let _ = self.loading.set_attribute("role", "alert");
    }

    fn set_table(&self, html: &str) {
        self.table.set_inner_html(html);
    }

    fn set_busy(&self, busy: bool) {
        let Ok(buttons) = self
            .table
            .query_selector_all("[data-act]:not([data-preso])")
        else {
            return;
        };
        for b in (0..buttons.length())
            .filter_map(|i| buttons.item(i)?.dyn_into::<HtmlButtonElement>().ok())
        {
            b.set_disabled(busy);
        }
    }

    async fn confirm(&self, title: &str, text: &str, ok: &str) -> bool {
        let d = Dialog {
            title,
            message: Some(text),
            field: None,
            ok,
            cancel: Some("Cancelar"),
            danger: true,
        };
        ui_dialog::open(&self.doc, &d).await.is_some()
    }

    async fn error(&self, text: &str) {
        let d = Dialog {
            title: "Erro",
            message: Some(text),
            field: None,
            ok: "Fechar",
            cancel: None,
            danger: true,
        };
        let _ = ui_dialog::open(&self.doc, &d).await;
    }

    fn date(&self, iso: &str) -> String {
        let d = js_sys::Date::new(&JsValue::from_str(iso));
        if d.get_time().is_nan() {
            return String::new();
        }
        d.to_locale_date_string("pt-BR", &JsValue::UNDEFINED).into()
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

/// Monta `admin/`: confere o `eh_admin`, escreve a lista e liga os botões das linhas (um ouvinte só, na tabela).
pub async fn montar<A: AdminApi + AccountApi + 'static>(
    doc: &Document,
    base: &str,
    api: A,
    session_key: String,
) {
    let Some(page) = DomPage::find(doc) else {
        return;
    };
    let (page, api, base) = (Rc::new(page), Rc::new(api), Rc::new(base.to_owned()));
    let (p, a, b) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&base));
    listen(&page.window, "storage", move |e| {
        if e.unchecked_into::<web_sys::StorageEvent>().key().as_deref() == Some(&session_key) {
            p.content.set_hidden(true);
            let (p, a, b) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b));
            spawn_local(async move {
                super::reload(&*p, &*a, &b).await;
            });
        }
    });
    let (p, a, b) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&base));
    listen(&page.table, "click", move |e| {
        let Some(button) = e
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.closest("[data-act]").ok().flatten())
            .and_then(|t| t.dyn_into::<HtmlButtonElement>().ok())
        else {
            return;
        };
        if button.disabled() {
            return;
        }
        let Some(row) = button.closest("tr[data-uid]").ok().flatten() else {
            return;
        };
        let user_id = row.get_attribute("data-uid").unwrap_or_default();
        let label = row.get_attribute("data-label").unwrap_or_default();
        let (p, a, b) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b));
        let of = |name: &str| button.get_attribute(name).unwrap_or_default();
        if of("data-act") == "admin" {
            let change = AdminChange {
                actor: of("data-eu"),
                user_id,
                who: of("data-quem"),
                admin: of("data-admin") == "true",
            };
            spawn_local(async move {
                super::set_admin(&*p, &*a, &b, &change).await;
            });
            return;
        }
        spawn_local(async move {
            super::delete(&*p, &*a, &b, &user_id, &label, || row.remove()).await;
        });
    });
    super::load(&*page, &*api, &base).await;
}
