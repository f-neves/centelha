//! Os combates da mesa no navegador: implementa [`Page`] com o DOM e liga os botões da lista (uma vez só, pelo clique que
//! sobe até a caixa dela). Nada aqui decide o que mostrar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{CombatsApi, SharedCombat, SharedCombatsApi, TableCombat};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AbortSignal, Document, Element, HtmlButtonElement, HtmlElement, HtmlSelectElement, RequestInit,
    Response, Window,
};

use crate::dom::listen;
use crate::ui_dialog::{self, Dialog, Field};

use super::{Act, Page, Turn, act, create, ids, show, show_shared};

/// Quanto se espera o arquivo do mapa, em milissegundos: sem prazo, ele prenderia os botões da lista.
const MAP_MS: u32 = 10_000;

struct DomPage {
    window: Window,
    doc: Document,
}

impl DomPage {
    fn focus_in(&self, combat: &str, what: &str) {
        let at = format!("#{} [data-combate=\"{combat}\"] {what}", ids::LIST);
        if let Some(e) = self
            .doc
            .query_selector(&at)
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let _ = e.focus();
        }
    }
}

impl Page for DomPage {
    fn html(&self, html: &str) {
        let Some(e) = self.doc.get_element_by_id(ids::LIST) else {
            return;
        };
        // a lista nova troca os elementos: quem estava no link de um combate continua nele
        let link = self.doc.active_element().filter(|a| a.tag_name() == "A");
        let link = link
            .and_then(|a| a.closest("[data-combate]").ok().flatten())
            .and_then(|row| row.get_attribute("data-combate"));
        e.set_inner_html(html);
        if let Some(id) = link {
            self.focus_link(&id);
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
        self.focus_in(combat, &format!("[data-ato=\"{}\"]", act.name()));
    }

    fn focus_link(&self, combat: &str) {
        self.focus_in(combat, "a");
    }

    async fn map_text(&self, url: &str) -> Option<String> {
        let init = RequestInit::new();
        init.set_signal(Some(&AbortSignal::timeout_with_u32(MAP_MS)));
        let r: Response = JsFuture::from(self.window.fetch_with_str_and_init(url, &init))
            .await
            .ok()?
            .dyn_into()
            .ok()?;
        if !r.ok() {
            return None;
        }
        JsFuture::from(r.text().ok()?).await.ok()?.as_string()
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
        let busy = Rc::clone(&busy);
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
    if let Some(form) = doc.get_element_by_id(ids::NEW) {
        // sem o pacote no ar, o botão mandaria o formulário para a própria página
        if let Some(b) = doc
            .get_element_by_id(ids::OPEN)
            .and_then(|b| b.dyn_into::<HtmlButtonElement>().ok())
        {
            b.set_disabled(false);
        }
        let (page, rows, doc) = (Rc::clone(&page), Rc::clone(&rows), doc.clone());
        let (api, base, table_id) = (Rc::clone(&api), base.to_owned(), table_id.clone());
        let shown = list.clone();
        listen(&form, "submit", move |e| {
            e.prevent_default();
            let map = doc
                .get_element_by_id(ids::MAP)
                .and_then(|s| s.dyn_into::<HtmlSelectElement>().ok())
                .map(|s| s.value());
            let Some(map) = map.filter(|m| !m.is_empty()) else {
                return;
            };
            if busy.replace(true) {
                return;
            }
            let _ = shown.set_attribute("aria-busy", "true");
            let shown = shown.clone();
            let (page, rows, busy) = (Rc::clone(&page), Rc::clone(&rows), Rc::clone(&busy));
            let (api, base, table_id) = (Rc::clone(&api), base.clone(), table_id.clone());
            spawn_local(async move {
                if let Some(new) = create(&*page, &*api, &base, &table_id, &map).await {
                    *rows.borrow_mut() = new;
                }
                busy.set(false);
                let _ = shown.remove_attribute("aria-busy");
            });
        });
    }
    if let Some(got) = show(&*page, &*api, base, &table_id, false, None).await {
        *rows.borrow_mut() = got;
    }
}

/// Monta a lista do grupo (a aba Grupo) e a lê de novo a cada volta à página: o Mestre mostra um combate enquanto o jogador
/// está noutra aba. Sem o bloco na página, não faz nada.
pub async fn montar_grupo<A: SharedCombatsApi + 'static>(
    doc: &Document,
    base: &str,
    table_id: &str,
    api: Rc<A>,
) {
    let (Some(window), Some(_)) = (web_sys::window(), doc.get_element_by_id(ids::LIST)) else {
        return;
    };
    let page = Rc::new(DomPage {
        window: window.clone(),
        doc: doc.clone(),
    });
    let rows: Rc<RefCell<Option<Vec<SharedCombat>>>> = Rc::default();
    let turn = Rc::new(Turn::default());
    if doc.hidden() || !doc.has_focus().unwrap_or(true) {
        turn.left();
    }
    let read = {
        let (page, turn) = (Rc::clone(&page), Rc::clone(&turn));
        let (base, table_id) = (base.to_owned(), table_id.to_owned());
        move || {
            let (page, rows, turn) = (Rc::clone(&page), Rc::clone(&rows), Rc::clone(&turn));
            let (api, base, table_id) = (Rc::clone(&api), base.clone(), table_id.clone());
            async move {
                loop {
                    let shown = rows.take();
                    let got = show_shared(&*page, &*api, &base, &table_id, shown).await;
                    *rows.borrow_mut() = got;
                    if !turn.again() {
                        break;
                    }
                }
            }
        }
    };
    let seen = {
        let (doc, turn, read) = (doc.clone(), Rc::clone(&turn), read.clone());
        move || {
            if doc.hidden() {
                turn.left();
            } else if turn.back() {
                spawn_local(read());
            }
        }
    };
    let focused = seen.clone();
    listen(doc, "visibilitychange", move |_| seen());
    listen(&window, "focus", move |_| focused());
    listen(&window, "blur", move |_| turn.left());
    read().await;
}
