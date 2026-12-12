//! Os arquivos da mesa no navegador: implementa [`Page`] com o DOM e, a cada lista escrita, liga o nome (abrir), a
//! caixa "todos", as caixas por jogador e o "✕". O "Enviar arquivo" abre o seletor escondido e lê os bytes do
//! arquivo escolhido; o "+ link" abre o `<dialog>` da página. Os avisos e as perguntas são os do site
//! (`ui_dialog`), nunca os do navegador. Nada aqui decide o que mostrar nem o que gravar.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use centelha_supabase::{FileUpload, TableFileItem, TableFilesApi, TableFilesContext, js_trim};
use js_sys::{Function, Promise, Uint8Array};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, Element, HtmlDialogElement, HtmlElement, HtmlInputElement, Window};

use crate::dom::listen;
use crate::personagem::files::READ_FAILED_REASON;
use crate::ui_dialog::{self, Dialog};

use super::{
    Files, LinkForm, Page, ids, link, open_item, read_failed, remove, set_targets, set_visible,
    upload,
};

struct DomPage<A> {
    window: Window,
    doc: Document,
    base: String,
    api: Rc<A>,
    /// O que [`super::open`] devolveu; os eventos só chegam depois dele.
    files: RefCell<Option<Rc<Files>>>,
    me: Weak<Self>,
}

fn input(doc: &Document, id: &str) -> Option<HtmlInputElement> {
    doc.get_element_by_id(id)?.dyn_into().ok()
}

/// Os itens da lista (`li[data-aq]`), em ordem.
fn items(doc: &Document) -> Vec<Element> {
    let Some(list) = doc
        .get_element_by_id(ids::LIST)
        .and_then(|l| l.query_selector_all("li[data-aq]").ok())
    else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|i| list.item(i).and_then(|n| n.dyn_into::<Element>().ok()))
        .collect()
}

fn attr(e: &Element, name: &str) -> String {
    e.get_attribute(name).unwrap_or_default()
}

impl<A: TableFilesApi + 'static> DomPage<A> {
    /// Roda `f` com a página e os arquivos abertos, fora do evento.
    fn run<F, Fut>(&self, f: F)
    where
        F: FnOnce(Rc<Self>, Rc<Files>) -> Fut + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        let (Some(me), Some(files)) = (self.me.upgrade(), self.files.borrow().clone()) else {
            return;
        };
        spawn_local(f(me, files));
    }

    /// Os botões do mestre, depois de nascerem.
    fn wire_actions(&self) {
        let Some(me) = self.me.upgrade() else {
            return;
        };
        let (Some(button), Some(file)) = (
            self.doc.get_element_by_id(ids::UPLOAD),
            input(&self.doc, ids::FILE),
        ) else {
            return;
        };
        let picker = file.clone();
        listen(&button, "click", move |_| picker.click());
        let m = Rc::clone(&me);
        let target = file.clone();
        listen(&target, "change", move |_| {
            let Some(chosen) = file.files().and_then(|l| l.get(0)) else {
                return;
            };
            // o mesmo arquivo pode ser escolhido de novo depois
            file.set_value("");
            m.run(move |p, files| async move {
                let buffer = match JsFuture::from(chosen.array_buffer()).await {
                    Ok(buffer) => buffer,
                    Err(e) => {
                        let reason = e
                            .dyn_ref::<js_sys::Error>()
                            .map(|e| String::from(e.message()));
                        read_failed(
                            &*p,
                            reason
                                .as_deref()
                                .filter(|s| !s.is_empty())
                                .unwrap_or(READ_FAILED_REASON),
                        );
                        return;
                    }
                };
                let bytes = Uint8Array::new(&buffer).to_vec();
                let (name, kind) = (chosen.name(), chosen.type_());
                let upload_file = FileUpload {
                    file_name: &name,
                    content_type: &kind,
                    bytes: &bytes,
                };
                // `Date.now()` é um inteiro em milissegundos dentro do `f64`
                #[allow(clippy::cast_possible_truncation, reason = "Date.now() é inteiro")]
                let now = js_sys::Date::now() as i64;
                upload(&*p, &*p.api, &p.base, &files, &upload_file, now).await;
            });
        });
        if let Some(b) = self.doc.get_element_by_id(ids::LINK) {
            listen(&b, "click", move |_| {
                me.run(|p, files| async move { link(&*p, &*p.api, &p.base, &files).await });
            });
        }
    }

    /// Liga cada item da lista que acabou de ser escrita.
    fn wire_items(&self) {
        let Some(me) = self.me.upgrade() else {
            return;
        };
        for li in items(&self.doc) {
            let (id, path, url) = (
                attr(&li, "data-aq"),
                attr(&li, "data-path"),
                attr(&li, "data-url"),
            );
            if let Ok(Some(name)) = li.query_selector(".aq-nome") {
                let (m, item) = (
                    Rc::clone(&me),
                    TableFileItem {
                        id: id.clone(),
                        path: path.clone(),
                        url,
                        icon: "",
                        name: String::new(),
                        kind_label: String::new(),
                        shared: false,
                        targets: Vec::new(),
                    },
                );
                listen(&name, "click", move |e| {
                    e.prevent_default();
                    let item = item.clone();
                    m.run(|p, _| async move { open_item(&*p, &*p.api, &p.base, &item).await });
                });
            }
            if let Some(cb) = li
                .query_selector(".aq-vis-cb")
                .ok()
                .flatten()
                .and_then(|c| c.dyn_into::<HtmlInputElement>().ok())
            {
                let (m, id, target) = (Rc::clone(&me), id.clone(), cb.clone());
                listen(&target, "change", move |_| {
                    let (id, on) = (id.clone(), cb.checked());
                    m.run(move |p, _| async move { set_visible(&*p, &*p.api, &p.base, &id, on).await });
                });
            }
            if let Ok(Some(details)) = li.query_selector(".aq-alvo")
                && let Ok(boxes) = details.query_selector_all(".aq-alvo-cb")
            {
                let boxes: Vec<HtmlInputElement> = (0..boxes.length())
                    .filter_map(|i| boxes.item(i).and_then(|n| n.dyn_into().ok()))
                    .collect();
                for cb in &boxes {
                    let (m, id, all) = (Rc::clone(&me), id.clone(), boxes.clone());
                    listen(cb, "change", move |_| {
                        let ids: Vec<String> = all
                            .iter()
                            .filter(|b| b.checked())
                            .filter_map(|b| b.get_attribute("data-u"))
                            .collect();
                        let id = id.clone();
                        m.run(move |p, _| async move {
                            set_targets(&*p, &*p.api, &p.base, &id, ids).await;
                        });
                    });
                }
            }
            if let Ok(Some(rm)) = li.query_selector(".aq-rm") {
                let (m, id, path) = (Rc::clone(&me), id.clone(), path.clone());
                listen(&rm, "click", move |_| {
                    let (id, path) = (id.clone(), path.clone());
                    m.run(move |p, files| async move {
                        remove(&*p, &*p.api, &p.base, &files, &id, &path).await;
                    });
                });
            }
        }
    }
}

impl<A: TableFilesApi + 'static> Page for DomPage<A> {
    fn html(&self, id: &str, html: &str) {
        let Some(e) = self.doc.get_element_by_id(id) else {
            return;
        };
        e.set_inner_html(html);
        match id {
            ids::LIST => self.wire_items(),
            ids::ACTIONS => self.wire_actions(),
            _ => {}
        }
    }

    fn hidden(&self, id: &str, hidden: bool) {
        if let Some(e) = self
            .doc
            .get_element_by_id(id)
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            e.set_hidden(hidden);
        }
    }

    async fn confirm(&self, text: &str, title: &str, ok: &str) -> bool {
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

    fn error(&self, text: &str) {
        self.notice("Erro", text);
    }

    fn notice(&self, title: &str, text: &str) {
        let doc = self.doc.clone();
        let (title, text) = (title.to_owned(), text.to_owned());
        spawn_local(async move {
            let d = Dialog {
                title: &title,
                message: Some(&text),
                field: None,
                ok: "Fechar",
                cancel: None,
                danger: true,
            };
            let _ = ui_dialog::open(&doc, &d).await;
        });
    }

    async fn link_form(&self) -> Option<LinkForm> {
        let doc = &self.doc;
        let dlg: HtmlDialogElement = doc.get_element_by_id(ids::LINK_DIALOG)?.dyn_into().ok()?;
        let (name, url, visible) = (
            input(doc, ids::LINK_NAME)?,
            input(doc, ids::LINK_URL)?,
            input(doc, ids::LINK_VISIBLE)?,
        );
        name.set_value("");
        url.set_value("");
        visible.set_checked(false);
        dlg.set_return_value("");
        // os botões trocam de dono a cada abertura (o `onclick` do site atual), sem acumular
        let (d, u) = (dlg.clone(), url.clone());
        let save = Closure::<dyn FnMut()>::new(move || {
            // o endereço em branco não fecha (o `if (!url) return` do site atual)
            if js_trim(&u.value()).is_empty() {
                let _ = u.focus();
                return;
            }
            d.close_with_return_value("ok");
        });
        let d = dlg.clone();
        let cancel = Closure::<dyn FnMut()>::new(move || d.close());
        let buttons = [ids::LINK_SAVE, ids::LINK_CANCEL].map(|id| {
            doc.get_element_by_id(id)
                .and_then(|b| b.dyn_into::<HtmlElement>().ok())
        });
        let [save_b, cancel_b] = &buttons;
        if let Some(b) = save_b {
            b.set_onclick(Some(save.as_ref().unchecked_ref()));
        }
        if let Some(b) = cancel_b {
            b.set_onclick(Some(cancel.as_ref().unchecked_ref()));
        }
        // O `close` chega numa tarefa depois do `close()`: o de uma abertura anterior pode chegar com o diálogo já
        // reaberto, e não responde por esta (o diálogo aberto é a prova). Tarefa 110.
        let resolver: Rc<RefCell<Option<Function>>> = Rc::new(RefCell::new(None));
        let closed = Promise::new(&mut |resolve: Function, _| {
            *resolver.borrow_mut() = Some(resolve);
        });
        let (d, r) = (dlg.clone(), Rc::clone(&resolver));
        let on_close = Closure::<dyn FnMut()>::new(move || {
            if d.open() {
                return;
            }
            if let Some(resolve) = r.borrow_mut().take() {
                let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
            }
        });
        dlg.set_onclose(Some(on_close.as_ref().unchecked_ref()));
        // os ouvintes saem dos botões e do diálogo antes de os fechos irem embora: um clique que chegue depois não
        // cai num fecho largado
        let release = || {
            dlg.set_onclose(None);
            for b in buttons.iter().flatten() {
                b.set_onclick(None);
            }
        };
        if dlg.show_modal().is_err() {
            release();
            return None;
        }
        let _ = name.focus();
        let _ = JsFuture::from(closed).await;
        release();
        drop((save, cancel, on_close));
        (dlg.return_value() == "ok").then(|| LinkForm {
            name: name.value(),
            url: url.value(),
            visible: visible.checked(),
        })
    }

    fn open_url(&self, url: &str) {
        let _ = self
            .window
            .open_with_url_and_target_and_features(url, "_blank", "noopener");
    }

    fn summary(&self, id: &str, label: &str) {
        let li = items(&self.doc)
            .into_iter()
            .find(|li| attr(li, "data-aq") == id);
        if let Some(s) = li.and_then(|li| li.query_selector(".aq-alvo summary").ok().flatten()) {
            s.set_text_content(Some(label));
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

/// Monta os arquivos depois do cabeçalho da mesa: `ctx` é a mesa aberta, quem abriu e o papel. Sem a página dos
/// arquivos não faz nada.
pub async fn montar<A: TableFilesApi + 'static>(
    doc: &Document,
    base: &str,
    ctx: TableFilesContext,
    api: Rc<A>,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if doc.get_element_by_id(ids::LIST).is_none() {
        return;
    }
    let page = Rc::new_cyclic(|me| DomPage {
        window,
        doc: doc.clone(),
        base: base.to_owned(),
        api,
        files: RefCell::new(None),
        me: me.clone(),
    });
    let p = &*page;
    if let Some(files) = super::open(p, &*p.api, &p.base, ctx).await {
        *p.files.borrow_mut() = Some(Rc::new(files));
    }
}
