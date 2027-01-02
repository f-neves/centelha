//! "Meus mapas" no navegador: implementa [`Page`] com o DOM e liga o formulário, o arquivo e os botões da lista. Nada aqui
//! decide o que mostrar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{DrawingsApi, GuideApi, OpenedTable, TableDrawing};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Blob, BlobPropertyBag, Document, Element, File, HtmlAnchorElement, HtmlButtonElement,
    HtmlElement, HtmlInputElement, HtmlSelectElement, Url, Window,
};

use crate::dom::{date_text, here, listen, new_uuid, site_text};
use crate::ui_dialog::{self, Dialog, Field};

use super::{Act, Desk, FILE_MAX, Page, Table, ids, refuse, studio};

pub(super) struct DomPage {
    pub(super) window: Window,
    pub(super) doc: Document,
    /// Onde a fala aparece, e o link dela: na lista ou no editor.
    said: (&'static str, &'static str),
}

impl DomPage {
    pub(super) fn by_id<T: JsCast>(&self, id: &str) -> Option<T> {
        self.doc.get_element_by_id(id)?.dyn_into().ok()
    }
}

impl Page for DomPage {
    fn html(&self, html: &str) {
        if let Some(e) = self.doc.get_element_by_id(ids::LIST) {
            e.set_inner_html(html);
        }
    }

    fn tools(&self, on: bool) {
        if let Some(e) = self.by_id::<HtmlElement>(ids::TOOLS) {
            e.set_hidden(!on);
        }
    }

    fn say(&self, text: &str, link: Option<(&str, &str)>) {
        if let Some(e) = self.doc.get_element_by_id(self.said.0) {
            e.set_text_content(Some(text));
        }
        if let Some(a) = self.by_id::<HtmlAnchorElement>(self.said.1) {
            if let Some((href, text)) = link {
                a.set_href(href);
                a.set_text_content(Some(text));
            }
            a.set_hidden(link.is_none());
        }
    }

    fn date(&self, iso: &str) -> String {
        date_text(iso)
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

    async fn ask(&self, title: &str, label: &str, value: &str, ok: &str) -> Option<String> {
        let d = Dialog {
            title,
            message: None,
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

    fn focus(&self, drawing: &str) {
        let at = format!("#{} [data-mapa=\"{drawing}\"] a", ids::LIST);
        let button = self.doc.query_selector(&at).ok().flatten();
        let to = button
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
            .or_else(|| self.by_id(ids::NAME));
        if let Some(e) = to {
            let _ = e.focus();
        }
    }

    async fn file_text(&self, url: &str) -> Option<String> {
        site_text(&self.window, url).await
    }

    fn download(&self, name: &str, text: &str) -> bool {
        let options = BlobPropertyBag::new();
        options.set_type("application/json");
        let parts = js_sys::Array::of1(&JsValue::from_str(text));
        let url = Blob::new_with_str_sequence_and_options(&parts, &options)
            .and_then(|blob| Url::create_object_url_with_blob(&blob));
        let (Ok(url), Ok(a)) = (url, self.doc.create_element("a")) else {
            return false;
        };
        let Ok(a) = a.dyn_into::<HtmlAnchorElement>() else {
            return false;
        };
        a.set_href(&url);
        a.set_download(name);
        a.click();
        // o endereço só se solta depois que o navegador começou a baixar
        let free = Closure::once_into_js(move || {
            let _ = Url::revoke_object_url(&url);
        });
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(free.unchecked_ref(), 2000);
        true
    }

    fn new_id(&self) -> String {
        new_uuid(&self.window)
    }

    fn replace(&self, url: &str) {
        let _ = self.window.location().replace(url);
    }

    fn here(&self) -> String {
        here(&self.window)
    }
}

/// O botão clicado: o mapa e o que ele faz.
fn clicked(e: &web_sys::Event) -> Option<(String, Act)> {
    let target = e.target()?.dyn_into::<Element>().ok()?;
    let button = target.closest("[data-ato]").ok()??;
    let act = Act::read(&button.get_attribute("data-ato")?)?;
    let row = button.closest("[data-mapa]").ok()??;
    Some((row.get_attribute("data-mapa")?, act))
}

/// A tela montada.
struct Screen<A> {
    page: DomPage,
    api: Rc<A>,
    table: Table,
    rows: RefCell<Vec<TableDrawing>>,
    /// Um pedido por vez: o segundo clique espera o primeiro acabar.
    busy: Cell<bool>,
}

impl<A: DrawingsApi + 'static> Screen<A> {
    fn desk(&self) -> Desk<'_, DomPage, A> {
        Desk {
            page: &self.page,
            api: &*self.api,
            table: &self.table,
        }
    }

    /// Faz um pedido, se nenhum está em andamento, e guarda a lista que ele deu. A página diz que está ocupada: o clique que
    /// ela não atende não parece perdido.
    fn run<F>(self: &Rc<Self>, work: F)
    where
        F: AsyncFnOnce(&Self) -> Option<Vec<TableDrawing>> + 'static,
    {
        if self.busy.replace(true) {
            return;
        }
        let me = Rc::clone(self);
        spawn_local(async move {
            let list = me.page.doc.get_element_by_id(ids::LIST);
            if let Some(l) = &list {
                let _ = l.set_attribute("aria-busy", "true");
            }
            if let Some(new) = work(&me).await {
                *me.rows.borrow_mut() = new;
            }
            if let Some(l) = &list {
                let _ = l.remove_attribute("aria-busy");
            }
            me.busy.set(false);
        });
    }

    fn wire(self: &Rc<Self>) {
        if let Some(list) = self.page.doc.get_element_by_id(ids::LIST) {
            let me = Rc::clone(self);
            listen(&list, "click", move |e| {
                let Some((id, act)) = clicked(&e) else {
                    return;
                };
                let row = me.rows.borrow().iter().find(|d| d.id == id).cloned();
                if let Some(row) = row {
                    me.run(async move |s: &Self| s.desk().act(&row, act).await);
                }
            });
        }
        if let Some(form) = self.page.doc.get_element_by_id(ids::TOOLS) {
            let me = Rc::clone(self);
            listen(&form, "submit", move |e| {
                e.prevent_default();
                let (Some(name), Some(from)) = (
                    me.page.by_id::<HtmlInputElement>(ids::NAME),
                    me.page.by_id::<HtmlSelectElement>(ids::FROM),
                ) else {
                    return;
                };
                me.run(async move |s: &Self| {
                    let rows = s.desk().create(&name.value(), &from.value()).await;
                    if rows.is_some() {
                        name.set_value("");
                    }
                    rows
                });
            });
        }
        let (Some(button), Some(input)) = (
            self.page.by_id::<HtmlButtonElement>(ids::OPEN),
            self.page.by_id::<HtmlInputElement>(ids::FILE),
        ) else {
            return;
        };
        let picker = input.clone();
        listen(&button, "click", move |_| picker.click());
        let me = Rc::clone(self);
        listen(&input.clone(), "change", move |_| {
            let Some(file) = input.files().and_then(|l| l.get(0)) else {
                return;
            };
            // o mesmo arquivo pode ser escolhido de novo depois
            input.set_value("");
            me.run(async move |s: &Self| {
                let text = read_file(&file).await;
                s.desk().open_file(&file.name(), text.as_deref()).await
            });
        });
    }
}

/// O texto do arquivo escolhido. O que passa do teto nem se lê.
#[allow(clippy::cast_precision_loss, reason = "o teto é de poucos megabytes")]
async fn read_file(file: &File) -> Option<String> {
    if file.size() > FILE_MAX as f64 {
        return None;
    }
    JsFuture::from(file.text()).await.ok()?.as_string()
}

/// Monta a página, depois do cabeçalho da mesa. Só o Mestre chega ao banco.
pub async fn montar<A: DrawingsApi + GuideApi + 'static>(
    doc: &Document,
    base: &str,
    table: &OpenedTable,
    api: Rc<A>,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let mut page = DomPage {
        window,
        doc: doc.clone(),
        said: (ids::SAID, ids::LINK),
    };
    if !table.is_master {
        refuse(&page);
        return;
    }
    let search = page.window.location().search().unwrap_or_default();
    if let Some(id) = studio::asked(&search) {
        page.said = (ids::EDITOR_SAID, ids::EDITOR_LINK);
        let table = Table {
            base: base.to_owned(),
            id: table.id.clone(),
        };
        studio::open(page, api, table, &id).await;
        return;
    }
    let screen = Rc::new(Screen {
        page,
        api,
        table: Table {
            base: base.to_owned(),
            id: table.id.clone(),
        },
        rows: RefCell::default(),
        busy: Cell::new(false),
    });
    screen.wire();
    screen.run(async |s: &Screen<A>| s.desk().open().await);
}
