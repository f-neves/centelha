//! A tela de `conta/` no navegador: acha os elementos de [`ids`], implementa [`Page`] com eles e liga o botão ao
//! fluxo de [`super`]. Os diálogos são os do site (`ui_dialog`), nunca os do navegador.

use std::rc::Rc;

use centelha_supabase::AccountApi;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, HtmlButtonElement, HtmlElement, Window};

use crate::dom::listen;
use crate::ui_dialog::{self, Dialog};

use super::{Page, ids};

struct DomPage {
    window: Window,
    doc: Document,
    loading: HtmlElement,
    content: HtmlElement,
    email: HtmlElement,
    admin_link: HtmlElement,
    delete: HtmlButtonElement,
    message: HtmlElement,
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
            content: by_id(doc, ids::CONTENT)?,
            email: by_id(doc, ids::EMAIL)?,
            admin_link: by_id(doc, ids::ADMIN_LINK)?,
            delete: by_id(doc, ids::DELETE)?,
            message: by_id(doc, ids::DELETE_MESSAGE)?,
        })
    }
}

impl Page for DomPage {
    fn show_content(&self, email: &str, admin: bool) {
        self.email.set_text_content(Some(email));
        self.admin_link.set_hidden(!admin);
        self.loading.set_hidden(true);
        self.content.set_hidden(false);
    }

    fn loading_failed(&self, text: &str) {
        self.loading.set_text_content(Some(text));
        let _ = self.loading.class_list().add_1("erro");
        let _ = self.loading.set_attribute("role", "alert");
    }

    fn say(&self, text: &str, error: bool) {
        self.message.set_text_content(Some(text));
        self.message
            .set_class_name(if error { "msg erro" } else { "msg" });
    }

    fn set_busy(&self, busy: bool) {
        self.delete.set_disabled(busy);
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

    fn reload(&self) {
        let _ = self.window.location().reload();
    }

    fn go(&self, url: &str) {
        let _ = self.window.location().set_href(url);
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

/// Monta `conta/`: abre a conta e liga "Excluir minha conta".
pub async fn montar<A: AccountApi + 'static>(doc: &Document, base: &str, api: A) {
    let Some(page) = DomPage::find(doc) else {
        return;
    };
    let (page, api, base) = (Rc::new(page), Rc::new(api), Rc::new(base.to_owned()));
    let Some(shown) = super::load(&*page, &*api, &base).await else {
        return;
    };
    let shown = Rc::new(shown);
    let (p, a, b) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&base));
    listen(&page.delete, "click", move |_| {
        if p.delete.disabled() {
            return;
        }
        let (p, a, b, s) = (
            Rc::clone(&p),
            Rc::clone(&a),
            Rc::clone(&b),
            Rc::clone(&shown),
        );
        spawn_local(async move { super::delete(&*p, &*a, &b, &s).await });
    });
}
