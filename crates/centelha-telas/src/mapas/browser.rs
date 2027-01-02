//! "Meus mapas" no navegador: implementa [`Page`] com o DOM e liga o formulário, o arquivo e os botões da lista. Nada aqui
//! decide o que mostrar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{DrawingsApi, GuideApi, GuideFile, OpenedTable, TableDrawing};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Blob, BlobPropertyBag, Document, Element, File, HtmlAnchorElement, HtmlButtonElement,
    HtmlElement, HtmlImageElement, HtmlInputElement, HtmlSelectElement, Url, Window,
};

use crate::dom::{date_text, here, listen, new_uuid, site_text};
use crate::ui_dialog::{self, Dialog, Field};

use super::spare::SpareAct;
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
        for id in [ids::TOOLS, ids::SPARE] {
            if let Some(e) = self.by_id::<HtmlElement>(id) {
                e.set_hidden(!on);
            }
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

    fn spare_said(&self, text: &str) {
        if let Some(e) = self.doc.get_element_by_id(ids::SPARE_SAID) {
            e.set_text_content(Some(text));
        }
    }

    fn spares(&self, html: &str) {
        let Some(list) = self.doc.get_element_by_id(ids::SPARE_LIST) else {
            return;
        };
        // o foco que estava na lista velha iria para o começo da página
        let inside = self.doc.active_element();
        let inside = inside.is_some_and(|e| list.contains(Some(&e)));
        list.set_inner_html(html);
        if let (true, Some(b)) = (inside, self.by_id::<HtmlElement>(ids::SPARE_FIND)) {
            let _ = b.focus();
        }
    }

    fn picture(&self, file: &str, bytes: &[u8]) {
        let at = format!("#{} [data-imagem=\"{file}\"]", ids::SPARE_LIST);
        let Some(row) = self.doc.query_selector(&at).ok().flatten() else {
            return;
        };
        let options = BlobPropertyBag::new();
        options.set_type("image/webp");
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
        let url = Blob::new_with_u8_array_sequence_and_options(&parts, &options)
            .and_then(|blob| Url::create_object_url_with_blob(&blob));
        let (Ok(url), Ok(image)) = (url, HtmlImageElement::new()) else {
            return;
        };
        image.set_class_name("mapa-sobra");
        image.set_alt("A imagem de fundo");
        for name in ["load", "error"] {
            let url = url.clone();
            listen(&image, name, move |_| {
                let _ = Url::revoke_object_url(&url);
            });
        }
        image.set_src(&url);
        let _ = row.append_child(&image);
    }

    fn day_old(&self, iso: &str) -> bool {
        // o que não é data dá NaN, e nenhuma comparação com ele vale
        let sent = js_sys::Date::new(&JsValue::from_str(iso)).get_time();
        js_sys::Date::now() - sent > 86_400_000.0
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

/// O botão clicado de uma imagem sem uso: a linha dela e o que ele faz.
fn spare_clicked(e: &web_sys::Event) -> Option<(Element, SpareAct)> {
    let target = e.target()?.dyn_into::<Element>().ok()?;
    let button = target.closest("[data-sobra]").ok()??;
    let act = SpareAct::read(&button.get_attribute("data-sobra")?)?;
    Some((button.closest("[data-imagem]").ok()??, act))
}

/// A tela montada.
struct Screen<A> {
    page: DomPage,
    api: Rc<A>,
    table: Table,
    rows: RefCell<Vec<TableDrawing>>,
    spares: RefCell<Vec<GuideFile>>,
    /// Um pedido por vez: o segundo clique espera o primeiro acabar.
    busy: Cell<bool>,
}

impl<A: DrawingsApi + GuideApi + 'static> Screen<A> {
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

    /// As imagens sem uso: o botão que as confere, e os de cada uma.
    fn wire_spares(self: &Rc<Self>) {
        if let Some(find) = self.page.doc.get_element_by_id(ids::SPARE_FIND) {
            let me = Rc::clone(self);
            listen(&find, "click", move |_| {
                me.run(async |s: &Self| {
                    let now = s.desk().spares().await;
                    s.spares.replace(now.map(|n| n.old).unwrap_or_default());
                    None
                });
            });
        }
        let Some(list) = self.page.doc.get_element_by_id(ids::SPARE_LIST) else {
            return;
        };
        let me = Rc::clone(self);
        listen(&list, "click", move |e| {
            let Some((row, act)) = spare_clicked(&e) else {
                return;
            };
            // o segundo clique em Ver guarda a imagem
            if let (SpareAct::See, Ok(Some(image))) = (act, row.query_selector("img")) {
                image.remove();
                return;
            }
            let id = row.get_attribute("data-imagem");
            let file = me
                .spares
                .borrow()
                .iter()
                .find(|f| id.as_ref() == Some(&f.file))
                .cloned();
            let Some(file) = file else {
                return;
            };
            me.run(async move |s: &Self| {
                match act {
                    SpareAct::See => s.desk().see_spare(&file).await,
                    SpareAct::Delete => {
                        if let Some(now) = s.desk().delete_spare(&file).await {
                            s.spares.replace(now.old);
                        }
                    }
                }
                None
            });
        });
    }

    fn wire(self: &Rc<Self>) {
        self.wire_spares();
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
        spares: RefCell::default(),
        busy: Cell::new(false),
    });
    screen.wire();
    screen.run(async |s: &Screen<A>| s.desk().open().await);
}
