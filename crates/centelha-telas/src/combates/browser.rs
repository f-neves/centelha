//! Os combates da mesa no navegador: implementa [`Page`] com o DOM e liga os botões da lista (uma vez só, pelo clique que
//! sobe até a caixa dela). Nada aqui decide o que mostrar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{CombatsApi, SharedCombatsApi, TableCombat};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, Element, HtmlElement, Window};

use crate::dom::listen;
use crate::ui_dialog::{self, Dialog, Field};

use super::{Act, Page, act, ids, show, show_shared};

struct DomPage {
    window: Window,
    doc: Document,
}

impl Page for DomPage {
    fn html(&self, html: &str) {
        if let Some(e) = self.doc.get_element_by_id(ids::LIST) {
            e.set_inner_html(html);
        }
    }

    fn say(&self, text: &str) {
        if let Some(e) = self.doc.get_element_by_id(ids::SAID) {
            e.set_text_content(Some(text));
        }
    }

    fn date(&self, iso: &str) -> String {
        let d = js_sys::Date::new(&JsValue::from_str(iso));
        if d.get_time().is_nan() {
            return String::new();
        }
        let day = String::from(d.to_locale_date_string("pt-BR", &JsValue::UNDEFINED));
        format!("{day} às {:02}:{:02}", d.get_hours(), d.get_minutes())
    }

    async fn confirm(&self, title: &str, message: &str, ok: &str) -> bool {
        let d = Dialog {
            title,
            message: Some(message),
            field: None,
            ok,
            cancel: Some("Cancelar"),
            danger: true,
        };
        ui_dialog::open(&self.doc, &d).await.is_some()
    }

    async fn ask(
        &self,
        title: &str,
        message: &str,
        label: &str,
        value: &str,
        ok: &str,
    ) -> Option<String> {
        let d = Dialog {
            title,
            message: Some(message),
            field: Some(Field {
                label,
                value,
                placeholder: "",
                long: false,
            }),
            ok,
            cancel: Some("Cancelar"),
            danger: false,
        };
        ui_dialog::open(&self.doc, &d).await
    }

    async fn copy(&self, text: &str) -> bool {
        JsFuture::from(self.window.navigator().clipboard().write_text(text))
            .await
            .is_ok()
    }

    fn ended_open(&self) -> bool {
        let at = format!("#{} details[open]", ids::LIST);
        self.doc.query_selector(&at).is_ok_and(|e| e.is_some())
    }

    fn focus(&self, combat: &str, act: Act) {
        let at = format!(
            "#{} [data-combate=\"{combat}\"] [data-ato=\"{}\"]",
            ids::LIST,
            act.name()
        );
        if let Some(b) = self
            .doc
            .query_selector(&at)
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let _ = b.focus();
        }
    }

    fn origin(&self) -> String {
        self.window.location().origin().unwrap_or_default()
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

/// O botão clicado: o combate e o que ele faz.
fn clicked(e: &web_sys::Event) -> Option<(String, Act)> {
    let button = e
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest("[data-ato]")
        .ok()??;
    let act = Act::read(&button.get_attribute("data-ato")?)?;
    let row = button.closest("[data-combate]").ok()??;
    Some((row.get_attribute("data-combate")?, act))
}

/// Monta o bloco da mesa `table_id`. Sem ele na página, não faz nada.
pub async fn montar<A: CombatsApi + 'static>(
    doc: &Document,
    base: &str,
    table_id: String,
    api: Rc<A>,
) {
    let (Some(window), Some(list)) = (web_sys::window(), doc.get_element_by_id(ids::LIST)) else {
        return;
    };
    let page = Rc::new(DomPage {
        window,
        doc: doc.clone(),
    });
    let rows: Rc<RefCell<Vec<TableCombat>>> = Rc::default();
    // um botão por vez: o segundo clique espera o primeiro acabar
    let busy = Rc::new(Cell::new(false));
    {
        let (page, rows) = (Rc::clone(&page), Rc::clone(&rows));
        let (api, base, table_id) = (Rc::clone(&api), base.to_owned(), table_id.clone());
        let shown = list.clone();
        listen(&list, "click", move |e| {
            let Some((id, what)) = clicked(&e) else {
                return;
            };
            let Some(combat) = rows.borrow().iter().find(|c| c.id == id).cloned() else {
                return;
            };
            // copiar não pede nada ao banco: não espera a vez, nem a segura
            let copy = what == Act::Copy;
            if !copy && busy.replace(true) {
                return;
            }
            // a lista diz que está ocupada: o clique que ela não atende não parece perdido
            if !copy {
                let _ = shown.set_attribute("aria-busy", "true");
            }
            let shown = shown.clone();
            let (page, rows, busy) = (Rc::clone(&page), Rc::clone(&rows), Rc::clone(&busy));
            let (api, base, table_id) = (Rc::clone(&api), base.clone(), table_id.clone());
            spawn_local(async move {
                if let Some(new) = act(&*page, &*api, &base, &table_id, &combat, what).await {
                    *rows.borrow_mut() = new;
                }
                if !copy {
                    busy.set(false);
                    let _ = shown.remove_attribute("aria-busy");
                }
            });
        });
    }
    if let Some(got) = show(&*page, &*api, base, &table_id, false, None).await {
        *rows.borrow_mut() = got;
    }
}

/// Monta a lista do grupo (a aba Grupo). Sem o bloco na página, não faz nada.
pub async fn montar_grupo<A: SharedCombatsApi>(
    doc: &Document,
    base: &str,
    table_id: &str,
    api: Rc<A>,
) {
    let (Some(window), Some(_)) = (web_sys::window(), doc.get_element_by_id(ids::LIST)) else {
        return;
    };
    let page = DomPage {
        window,
        doc: doc.clone(),
    };
    show_shared(&page, &*api, base, table_id).await;
}
