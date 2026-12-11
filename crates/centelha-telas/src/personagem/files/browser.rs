//! O retrato e os arquivos no navegador: implementa [`Page`] com o DOM e liga os eventos. O enquadramento é o do
//! site atual: o arrasto (medindo o quadro na hora) e a barra de zoom gravam 500 ms depois do último movimento; a
//! ampliação abre com o clique na foto (fora do enquadramento e fora da faixa) e fecha com o clique ou o Esc. Os
//! seletores de arquivo ficam escondidos atrás de botões. Nada aqui decide o que mostrar nem o que gravar.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use centelha_supabase::{FileUpload, FilesApi, PortraitStyle};
use js_sys::Uint8Array;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, HtmlElement, HtmlImageElement, HtmlInputElement, KeyboardEvent,
    PointerEvent, Window,
};

use crate::dom::{Debounce, listen};
use crate::ui_dialog::{self, Dialog};

use super::{
    Character, Files, POSITION_DEBOUNCE_MS, Page, READ_FAILED_REASON, add_link, dragged, ids, open,
    open_item, read_failed, remove_item, remove_portrait, upload_attachment, upload_portrait, zoom,
};

/// O que fazer com o arquivo escolhido num seletor.
#[derive(Clone, Copy)]
enum Pick {
    Portrait,
    Attachment,
}

/// A classe do enquadramento, no quadro e na coluna.
const ADJUSTING: &str = "ajustando";
/// A faixa de ações sobre a foto: apertar nela não arrasta nem amplia.
const BAR_SELECTOR: &str = ".retrato-barra";

struct DomFiles<A> {
    window: Window,
    doc: Document,
    base: String,
    api: Rc<A>,
    files: RefCell<Option<Rc<Files>>>,
    adjusting: Cell<bool>,
    /// O arrasto em curso: a última posição do ponteiro.
    drag: Cell<Option<(f64, f64)>>,
    save: Rc<Debounce>,
    me: Weak<Self>,
}

fn element<T: JsCast>(doc: &Document, id: &str) -> Option<T> {
    doc.get_element_by_id(id)?.dyn_into().ok()
}

/// O clique veio da faixa de ações?
fn from_bar(e: &Event) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<Element>().ok())
        .and_then(|t| t.closest(BAR_SELECTOR).ok().flatten())
        .is_some()
}

/// Os bytes, o nome e o tipo do arquivo escolhido num seletor (que fica vazio para a mesma escolha valer de novo).
/// O arquivo escolhido: nada sem escolha; `Err` com o motivo do navegador quando ele não se deixa ler.
async fn chosen(input: &HtmlInputElement) -> Option<Result<(String, String, Vec<u8>), String>> {
    let file = input.files().and_then(|l| l.get(0))?;
    input.set_value("");
    Some(match JsFuture::from(file.array_buffer()).await {
        Ok(buffer) => Ok((file.name(), file.type_(), Uint8Array::new(&buffer).to_vec())),
        Err(e) => Err(e.dyn_ref::<js_sys::Error>().map_or_else(
            || READ_FAILED_REASON.to_owned(),
            |e| String::from(e.message()),
        )),
    })
}

impl<A: FilesApi + 'static> DomFiles<A> {
    fn el(&self, id: &str) -> Option<HtmlElement> {
        element(&self.doc, id)
    }

    /// A coluna do retrato (o pai do quadro), onde mora a razão da foto.
    fn column(&self) -> Option<HtmlElement> {
        self.el(ids::FRAME)?.parent_element()?.dyn_into().ok()
    }

    /// Roda `f` com a tela e os arquivos abertos, fora do evento.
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

    /// Grava o enquadramento de agora depois da espera.
    fn save_position(&self) {
        let Some(me) = self.me.upgrade() else {
            return;
        };
        self.save.call(move || {
            me.run(|p, files| async move {
                let _ = p
                    .api
                    .save_position(&files.character.id, files.numbers())
                    .await;
            });
        });
    }

    /// Liga um clique a uma ação que precisa dos arquivos abertos.
    fn on_click<F, Fut>(&self, id: &str, f: F)
    where
        F: Fn(Rc<Self>, Rc<Files>) -> Fut + 'static,
        Fut: Future<Output = ()> + 'static,
    {
        let (Some(el), Some(me)) = (self.el(id), self.me.upgrade()) else {
            return;
        };
        let f = Rc::new(f);
        listen(&el, "click", move |_| {
            let f = Rc::clone(&f);
            me.run(move |p, files| f(p, files));
        });
    }

    /// O botão que abre um seletor escondido, e o que fazer com o arquivo escolhido (um caminho só para os dois
    /// seletores: o pacote leva uma cópia da espera do envio, não duas).
    fn picker(&self, button: &str, input: &str, pick: Pick) {
        let (Some(b), Some(i), Some(me)) = (
            self.el(button),
            element::<HtmlInputElement>(&self.doc, input),
            self.me.upgrade(),
        ) else {
            return;
        };
        let target = i.clone();
        listen(&b, "click", move |_| target.click());
        let target = i.clone();
        listen(&target, "change", move |_| {
            let i = i.clone();
            me.run(move |p, files| async move {
                let (name, kind, bytes) = match chosen(&i).await {
                    None => return,
                    Some(Ok(file)) => file,
                    Some(Err(reason)) => {
                        read_failed(&*p, matches!(pick, Pick::Portrait), &reason);
                        return;
                    }
                };
                let file = FileUpload {
                    file_name: &name,
                    content_type: &kind,
                    bytes: &bytes,
                };
                match pick {
                    Pick::Portrait => {
                        if upload_portrait(&*p, &*p.api, &p.base, &files, &file).await {
                            p.save_position();
                        }
                    }
                    Pick::Attachment => {
                        upload_attachment(&*p, &*p.api, &p.base, &files, &file).await;
                    }
                }
            });
        });
    }

    /// O retrato de quem pode editá-lo: enviar, excluir, enquadrar.
    fn wire_portrait(&self) {
        self.picker(ids::UPLOAD, ids::FILE, Pick::Portrait);
        for id in [ids::DELETE, ids::DELETE_OUTSIDE] {
            self.on_click(id, |p, files| async move {
                remove_portrait(&*p, &*p.api, &p.base, &files).await;
            });
        }
        let Some(me) = self.me.upgrade() else {
            return;
        };
        for (id, on) in [
            (ids::ADJUST, true),
            (ids::ADJUST_OUTSIDE, true),
            (ids::DONE, false),
        ] {
            if let Some(b) = self.el(id) {
                let m = Rc::clone(&me);
                listen(&b, "click", move |_| m.adjusting(on));
            }
        }
        let Some(frame) = self.el(ids::FRAME) else {
            return;
        };
        let (m, f) = (Rc::clone(&me), frame.clone());
        listen(&frame, "pointerdown", move |e| {
            if !m.adjusting.get() || from_bar(&e) {
                return;
            }
            let Some(pe) = e.dyn_ref::<PointerEvent>() else {
                return;
            };
            let _ = f.set_pointer_capture(pe.pointer_id());
            m.drag
                .set(Some((f64::from(pe.client_x()), f64::from(pe.client_y()))));
        });
        let (m, f) = (Rc::clone(&me), frame.clone());
        listen(&frame, "pointermove", move |e| {
            let (Some((lx, ly)), Some(pe)) = (m.drag.get(), e.dyn_ref::<PointerEvent>()) else {
                return;
            };
            if !m.adjusting.get() {
                return;
            }
            let (x, y) = (f64::from(pe.client_x()), f64::from(pe.client_y()));
            m.drag.set(Some((x, y)));
            let Some(files) = m.files.borrow().clone() else {
                return;
            };
            // o quadro muda de tamanho com a página: mede na hora
            let r = f.get_bounding_client_rect();
            let now = files.numbers();
            let (nx, ny) = dragged(now, x - lx, y - ly, r.width(), r.height());
            files.set_position(&*m, nx, ny, now.2);
        });
        for name in ["pointerup", "pointercancel"] {
            let m = Rc::clone(&me);
            listen(&frame, name, move |_| {
                if m.drag.take().is_some() {
                    m.save_position();
                }
            });
        }
        if let Some(range) = element::<HtmlInputElement>(&self.doc, ids::RANGE) {
            let (m, r) = (Rc::clone(&me), range.clone());
            listen(&range, "input", move |_| {
                let Some(files) = m.files.borrow().clone() else {
                    return;
                };
                let (x, y, _) = files.numbers();
                files.set_position(&*m, x, y, zoom(&r.value()));
                m.save_position();
            });
        }
    }

    /// A razão da foto, a ampliação e o que vale para todos.
    fn wire_view(&self) {
        let Some(me) = self.me.upgrade() else {
            return;
        };
        if let Some(img) = element::<HtmlImageElement>(&self.doc, ids::IMAGE) {
            let (m, i) = (Rc::clone(&me), img.clone());
            // o quadro toma a proporção da própria foto, presa entre 1:2 e 7:5 (`razaoDaFoto`)
            listen(&img, "load", move |_| {
                let (w, h) = (f64::from(i.natural_width()), f64::from(i.natural_height()));
                if w == 0.0 || h == 0.0 {
                    return;
                }
                if let Some(c) = m.column() {
                    let ratio = (w / h).clamp(0.5, 1.4);
                    let _ = c.style().set_property("--retrato-ar", &ratio.to_string());
                }
            });
        }
        let (Some(frame), Some(lb)) = (self.el(ids::FRAME), self.el(ids::ZOOMED)) else {
            return;
        };
        let (m, l) = (Rc::clone(&me), lb.clone());
        listen(&frame, "click", move |e| {
            if m.adjusting.get() || from_bar(&e) {
                return;
            }
            l.set_hidden(false);
            m.body_overflow("hidden");
        });
        let (m, l) = (Rc::clone(&me), lb.clone());
        listen(&lb, "click", move |_| {
            l.set_hidden(true);
            m.body_overflow("");
        });
        let m = Rc::clone(&me);
        listen(&self.doc, "keydown", move |e| {
            let esc = e
                .dyn_ref::<KeyboardEvent>()
                .is_some_and(|k| k.key() == "Escape");
            if esc && !lb.hidden() {
                lb.set_hidden(true);
                m.body_overflow("");
            }
        });
    }

    fn body_overflow(&self, value: &str) {
        if let Some(b) = self.doc.body() {
            let _ = b.style().set_property("overflow", value);
        }
    }

    /// As ferramentas do dono: o anexo e o link.
    fn wire_tools(&self) {
        self.picker(ids::FILES_UPLOAD, ids::FILES_FILE, Pick::Attachment);
        self.on_click(ids::LINK_ADD, |p, files| async move {
            add_link(&*p, &*p.api, &p.base, &files).await;
        });
    }

    /// Liga cada item da lista que acabou de ser escrita.
    fn wire_items(&self) {
        let (Some(me), Some(list)) = (self.me.upgrade(), self.el(ids::LIST)) else {
            return;
        };
        let Ok(items) = list.query_selector_all("li[data-arq]") else {
            return;
        };
        for li in (0..items.length()).filter_map(|i| items.item(i)?.dyn_into::<Element>().ok()) {
            let id: Rc<str> = Rc::from(li.get_attribute("data-arq").unwrap_or_default());
            if let Ok(Some(a)) = li.query_selector(".arq-abrir") {
                let (m, id) = (Rc::clone(&me), Rc::clone(&id));
                listen(&a, "click", move |e| {
                    e.prevent_default();
                    let id = Rc::clone(&id);
                    m.run(move |p, files| async move {
                        open_item(&*p, &*p.api, &p.base, &files, &id).await;
                    });
                });
            }
            if let Ok(Some(rm)) = li.query_selector(".arq-rm") {
                let (m, id) = (Rc::clone(&me), Rc::clone(&id));
                listen(&rm, "click", move |_| {
                    let id = Rc::clone(&id);
                    m.run(move |p, files| async move {
                        remove_item(&*p, &*p.api, &p.base, &files, &id).await;
                    });
                });
            }
        }
    }
}

impl<A: FilesApi + 'static> Page for DomFiles<A> {
    fn hidden(&self, id: &str, hidden: bool) {
        if let Some(e) = self.el(id) {
            e.set_hidden(hidden);
        }
    }

    fn html(&self, id: &str, html: &str) {
        let Some(e) = self.el(id) else {
            return;
        };
        e.set_inner_html(html);
        if id == ids::LIST {
            self.wire_items();
        }
    }

    fn portrait(&self, url: &str) {
        for id in [ids::IMAGE, ids::ZOOMED_IMAGE] {
            if let Some(img) = element::<HtmlImageElement>(&self.doc, id) {
                if url.is_empty() {
                    let _ = img.remove_attribute("src");
                } else {
                    img.set_src(url);
                }
            }
        }
    }

    fn plain_frame(&self) {
        if let Some(c) = self.column() {
            let _ = c.style().remove_property("--retrato-ar");
        }
    }

    fn adjusting(&self, on: bool) {
        self.adjusting.set(on);
        if !on {
            self.drag.set(None);
        }
        for e in [self.el(ids::FRAME), self.column()].into_iter().flatten() {
            let _ = e.class_list().toggle_with_force(ADJUSTING, on);
        }
    }

    fn position(&self, s: &PortraitStyle) {
        if let Some(img) = self.el(ids::IMAGE) {
            let style = img.style();
            let _ = style.set_property("object-position", &s.object_position);
            let _ = style.set_property("transform-origin", &s.transform_origin);
            let _ = style.set_property("transform", &s.transform);
        }
        if let Some(r) = element::<HtmlInputElement>(&self.doc, ids::RANGE) {
            r.set_value(&s.zoom);
        }
    }

    fn clear_file(&self) {
        if let Some(i) = element::<HtmlInputElement>(&self.doc, ids::FILE) {
            i.set_value("");
        }
    }

    fn link_fields(&self) -> (String, String) {
        let value = |id| {
            element::<HtmlInputElement>(&self.doc, id)
                .map(|i| i.value())
                .unwrap_or_default()
        };
        (value(ids::LINK_URL), value(ids::LINK_NAME))
    }

    fn clear_link_fields(&self) {
        for id in [ids::LINK_URL, ids::LINK_NAME] {
            if let Some(i) = element::<HtmlInputElement>(&self.doc, id) {
                i.set_value("");
            }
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

    fn notice(&self, title: &str, text: &str) {
        self.dialog(title, text, "Entendi", false);
    }

    fn error(&self, text: &str) {
        self.dialog("Erro", text, "Fechar", true);
    }

    fn open_url(&self, url: &str) {
        let _ = self
            .window
            .open_with_url_and_target_and_features(url, "_blank", "noopener");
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

impl<A> DomFiles<A> {
    /// O aviso do site (`uiAviso`, `uiErro`), sem esperar fechar.
    fn dialog(&self, title: &str, text: &str, ok: &'static str, danger: bool) {
        let doc = self.doc.clone();
        let (title, text) = (title.to_owned(), text.to_owned());
        spawn_local(async move {
            let d = Dialog {
                title: &title,
                message: Some(&text),
                field: None,
                ok,
                cancel: None,
                danger,
            };
            let _ = ui_dialog::open(&doc, &d).await;
        });
    }
}

/// Monta o retrato e os arquivos da ficha aberta. Sem a lista na página não faz nada.
pub(in crate::personagem) async fn montar<A: FilesApi + 'static>(
    doc: &Document,
    base: &str,
    api: Rc<A>,
    character: Character,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if doc.get_element_by_id(ids::LIST).is_none() {
        return;
    }
    let page = Rc::new_cyclic(|me| DomFiles {
        save: Debounce::new(&window, POSITION_DEBOUNCE_MS),
        window,
        doc: doc.clone(),
        base: base.to_owned(),
        api,
        files: RefCell::new(None),
        adjusting: Cell::new(false),
        drag: Cell::new(None),
        me: me.clone(),
    });
    page.wire_view();
    if character.can_portrait {
        page.wire_portrait();
    }
    if character.owner {
        page.wire_tools();
    }
    let p = &*page;
    let files = open(p, &*p.api, &p.base, character).await;
    *p.files.borrow_mut() = Some(Rc::new(files));
}
