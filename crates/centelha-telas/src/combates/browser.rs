//! Os combates da mesa no navegador: implementa [`Page`] com o DOM e liga os botões da lista (uma vez só, pelo clique que
//! sobe até a caixa dela). Nada aqui decide o que mostrar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{CombatsApi, DrawingsApi, SharedCombat, SharedCombatsApi, TableCombat};
use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, HtmlAnchorElement, HtmlButtonElement, HtmlElement, HtmlSelectElement,
    Window,
};

use crate::dom::{date_text, here, listen, site_text};
use crate::ui_dialog::{self, Dialog, Field};

use crate::mapas::{Table, list_href};

use super::mine::{self, Mine};
use super::{Act, Page, Turn, act, create, ids, show, show_shared};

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

impl DomPage {
    fn select(&self) -> Option<HtmlSelectElement> {
        self.doc.get_element_by_id(ids::MAP)?.dyn_into().ok()
    }

    /// Onde o navegador anota os mapas da mesa que já passaram na conferência.
    fn marks(table_id: &str) -> String {
        format!("rs:mapas-servem:{table_id}")
    }

    fn kept(&self, table_id: &str) -> String {
        let store = self.window.local_storage().ok().flatten();
        store
            .and_then(|s| s.get_item(&Self::marks(table_id)).ok().flatten())
            .unwrap_or_default()
    }

    fn keep(&self, table_id: &str, marks: &str) {
        if let Ok(Some(s)) = self.window.local_storage() {
            let _ = s.set_item(&Self::marks(table_id), marks);
        }
    }

    /// Põe os mapas do Mestre na escolha, antes dos prontos. A escolha de agora fica; se o mapa dela saiu, fica vazia, para o
    /// botão não abrir outro no lugar.
    fn mine(&self, new: &Mine) {
        if let Some(a) = self.doc.get_element_by_id(ids::MINE) {
            let _ = a.toggle_attribute_with_force("hidden", !new.link);
        }
        if let Some(e) = self.doc.get_element_by_id(ids::NOTE) {
            e.set_text_content(Some(&new.note));
        }
        let Some(select) = self.select() else {
            return;
        };
        let was = select.value();
        if let Ok(Some(old)) = select.query_selector("[data-meus]") {
            old.remove();
        }
        if !new.fit.is_empty()
            && let Ok(group) = self.doc.create_element("optgroup")
        {
            let _ = group.set_attribute("label", "Meus mapas");
            let _ = group.set_attribute("data-meus", "");
            group.set_inner_html(&mine::options_html(&new.fit));
            let _ = select.prepend_with_node_1(&group);
        }
        // um valor que não está na lista deixa a escolha vazia
        select.set_value(&was);
        // a planta do mapa escolhido ouve a troca
        if select.value() != was
            && let Ok(e) = Event::new("change")
        {
            let _ = select.dispatch_event(&e);
        }
    }
}

impl mine::Check for DomPage {
    async fn combat_map(&self, text: &str) -> Option<Result<String, String>> {
        let get = |from: &JsValue, name: &str| {
            Reflect::get(from, &JsValue::from_str(name))
                .ok()?
                .dyn_into::<Function>()
                .ok()
        };
        let load = get(&self.window, mine::LOADER)?
            .call0(&JsValue::NULL)
            .ok()?;
        let module = JsFuture::from(load.dyn_into::<Promise>().ok()?)
            .await
            .ok()?;
        let made = get(&module, mine::EXPORT)?.call1(&JsValue::NULL, &JsValue::from_str(text));
        // a recusa é uma frase; outra coisa é o pacote que quebrou
        match made {
            Ok(map) => map.as_string().map(Ok),
            Err(why) => why.as_string().map(Err),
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
        site_text(&self.window, url).await
    }

    fn origin(&self) -> String {
        self.window.location().origin().unwrap_or_default()
    }

    fn replace(&self, url: &str) {
        let _ = self.window.location().replace(url);
    }

    fn here(&self) -> String {
        here(&self.window)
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

/// Lê os mapas do Mestre na abertura, a cada volta à página (ele os desenha noutra aba) e depois de abrir um combate num deles.
/// Devolve quem lê de novo.
fn watch_mine<A: DrawingsApi + 'static>(
    page: &Rc<DomPage>,
    api: &Rc<A>,
    table_id: &str,
) -> impl Fn() + Clone + 'static {
    let turn = Rc::new(Turn::default());
    let seen = Rc::new(Cell::new(false));
    let read = {
        let (page, api, turn) = (Rc::clone(page), Rc::clone(api), Rc::clone(&turn));
        let table_id = table_id.to_owned();
        move || {
            let (page, api, turn) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&turn));
            let (table_id, seen) = (table_id.clone(), Rc::clone(&seen));
            spawn_local(async move {
                loop {
                    let first = !seen.replace(true);
                    let (new, kept) =
                        mine::read(&*page, &*api, &table_id, &page.kept(&table_id)).await;
                    // a volta à página que não leu a lista deixa a que está à vista
                    if first || kept.is_some() {
                        page.mine(&new);
                    }
                    if let Some(kept) = kept {
                        page.keep(&table_id, &kept);
                    }
                    if !turn.again() {
                        break;
                    }
                }
            });
        }
    };
    let back = {
        let (turn, read) = (Rc::clone(&turn), read.clone());
        move || {
            if turn.back() {
                read();
            }
        }
    };
    {
        let (doc, turn, back) = (page.doc.clone(), Rc::clone(&turn), back.clone());
        listen(&page.doc, "visibilitychange", move |_| {
            if doc.hidden() {
                turn.left();
            } else {
                back();
            }
        });
    }
    read();
    move || {
        turn.left();
        back();
    }
}

/// Monta o bloco da mesa `table_id`. Sem ele na página, não faz nada.
pub async fn montar<A: CombatsApi + DrawingsApi + 'static>(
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
    if let Some(a) = doc
        .get_element_by_id(ids::MINE)
        .and_then(|a| a.dyn_into::<HtmlAnchorElement>().ok())
    {
        a.set_href(&list_href(&Table {
            base: base.to_owned(),
            id: table_id.clone(),
        }));
    }
    let again = watch_mine(&page, &api, &table_id);
    if let Some(form) = doc.get_element_by_id(ids::NEW) {
        // sem o pacote no ar, o botão mandaria o formulário para a própria página
        if let Some(b) = doc
            .get_element_by_id(ids::OPEN)
            .and_then(|b| b.dyn_into::<HtmlButtonElement>().ok())
        {
            b.set_disabled(false);
        }
        let (page, rows) = (Rc::clone(&page), Rc::clone(&rows));
        let (api, base, table_id) = (Rc::clone(&api), base.to_owned(), table_id.clone());
        let shown = list.clone();
        listen(&form, "submit", move |e| {
            e.prevent_default();
            if busy.get() {
                return;
            }
            let map = page.select().map(|s| s.value());
            let Some(map) = map.filter(|m| !m.is_empty()) else {
                return page.say("Escolha um mapa.");
            };
            busy.set(true);
            let _ = shown.set_attribute("aria-busy", "true");
            let shown = shown.clone();
            let (page, rows, busy) = (Rc::clone(&page), Rc::clone(&rows), Rc::clone(&busy));
            let (api, base, table_id) = (Rc::clone(&api), base.clone(), table_id.clone());
            let again = again.clone();
            spawn_local(async move {
                let drawn = mine::read_choice(&map);
                let new = match drawn {
                    Some(id) => mine::fight(&*page, &*api, &base, &table_id, id).await,
                    None => create(&*page, &*api, &base, &table_id, &map).await,
                };
                if let Some(new) = new {
                    *rows.borrow_mut() = new;
                } else if drawn.is_some() {
                    // o mapa pode ter sumido ou deixado de servir: confere todos de novo
                    page.keep(&table_id, "");
                    again();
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
