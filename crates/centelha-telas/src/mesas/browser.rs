//! A tela de `mesas/` no navegador: acha os elementos de [`ids`], implementa [`Page`] com eles e liga os
//! botões, as abas e os formulários ao fluxo de [`super`]. Nada aqui decide o que mostrar.

use std::rc::Rc;

use centelha_supabase::MesasApi;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Document, Event, HtmlButtonElement, HtmlElement, HtmlFormElement, HtmlInputElement,
    KeyboardEvent, Storage, Window,
};

use super::{Action, Page, TAB_KEY, Tab, choose_tab, ids, tab_key};

#[derive(Debug)]
struct DomPage {
    window: Window,
    loading: HtmlElement,
    content: HtmlElement,
    characters_tab: HtmlButtonElement,
    tables_tab: HtmlButtonElement,
    characters_count: HtmlElement,
    tables_count: HtmlElement,
    new_character: HtmlButtonElement,
    characters: HtmlElement,
    tables: HtmlElement,
    create_form: HtmlFormElement,
    join_form: HtmlFormElement,
    message: HtmlElement,
}

fn by_id<T: JsCast>(doc: &Document, id: &str) -> Option<T> {
    doc.get_element_by_id(id)?.dyn_into::<T>().ok()
}

fn submit_button(form: &HtmlFormElement) -> Option<HtmlButtonElement> {
    form.query_selector("button[type=submit]")
        .ok()??
        .dyn_into()
        .ok()
}

fn input_value(form: &HtmlFormElement, name: &str) -> String {
    form.query_selector(&format!("input[name={name}]"))
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        .map(|i| i.value())
        .unwrap_or_default()
}

impl DomPage {
    fn find(doc: &Document) -> Option<Self> {
        Some(Self {
            window: web_sys::window()?,
            loading: by_id(doc, ids::LOADING)?,
            content: by_id(doc, ids::CONTENT)?,
            characters_tab: by_id(doc, ids::CHARACTERS_TAB)?,
            tables_tab: by_id(doc, ids::TABLES_TAB)?,
            characters_count: by_id(doc, ids::CHARACTERS_COUNT)?,
            tables_count: by_id(doc, ids::TABLES_COUNT)?,
            new_character: by_id(doc, ids::NEW_CHARACTER)?,
            characters: by_id(doc, ids::CHARACTERS)?,
            tables: by_id(doc, ids::TABLES)?,
            create_form: by_id(doc, ids::CREATE_FORM)?,
            join_form: by_id(doc, ids::JOIN_FORM)?,
            message: by_id(doc, ids::MESSAGE)?,
        })
    }

    fn storage(&self) -> Option<Storage> {
        self.window.local_storage().ok().flatten()
    }

    fn tab_button(&self, tab: Tab) -> &HtmlButtonElement {
        match tab {
            Tab::Characters => &self.characters_tab,
            Tab::Tables => &self.tables_tab,
        }
    }

    /// A ação já corre (o botão dela está desligado)? Liga a trava antes de o pedido sair: dois cliques
    /// seguidos, antes de a tarefa começar, fariam dois pedidos.
    fn start(&self, action: Action) -> bool {
        let button = match action {
            Action::NewCharacter => Some(self.new_character.clone()),
            Action::CreateTable => submit_button(&self.create_form),
            Action::JoinTable => submit_button(&self.join_form),
        };
        if button.as_ref().is_some_and(HtmlButtonElement::disabled) {
            return false;
        }
        self.set_busy(action, true);
        true
    }

    fn current_tab(&self) -> Tab {
        if self.content.class_list().contains(Tab::Tables.class()) {
            Tab::Tables
        } else {
            Tab::Characters
        }
    }
}

impl Page for DomPage {
    fn show_content(&self) {
        self.loading.set_hidden(true);
        self.content.set_hidden(false);
    }

    fn loading_failed(&self, text: &str) {
        self.loading.set_text_content(Some(text));
        let _ = self.loading.class_list().add_1("erro");
        let _ = self.loading.set_attribute("role", "alert");
    }

    fn set_characters(&self, html: &str) {
        self.characters.set_inner_html(html);
    }

    fn set_tables(&self, html: &str, any: bool) {
        self.tables.set_inner_html(html);
        let _ = self.tables.class_list().toggle_with_force("tem-mesas", any);
    }

    fn set_count(&self, tab: Tab, text: &str) {
        let e = match tab {
            Tab::Characters => &self.characters_count,
            Tab::Tables => &self.tables_count,
        };
        e.set_text_content(Some(text));
    }

    fn say(&self, text: &str, error: bool) {
        self.message.set_text_content(Some(text));
        let _ = self.message.class_list().toggle_with_force("erro", error);
    }

    fn set_busy(&self, action: Action, busy: bool) {
        let button = match action {
            Action::NewCharacter => Some(self.new_character.clone()),
            Action::CreateTable => submit_button(&self.create_form),
            Action::JoinTable => submit_button(&self.join_form),
        };
        if let Some(b) = button {
            b.set_disabled(busy);
        }
    }

    fn show_tab(&self, tab: Tab) {
        for t in [Tab::Characters, Tab::Tables] {
            let _ = self
                .content
                .class_list()
                .toggle_with_force(t.class(), t == tab);
            let b = self.tab_button(t);
            let _ = b.set_attribute("aria-selected", if t == tab { "true" } else { "false" });
            b.set_tab_index(if t == tab { 0 } else { -1 });
        }
    }

    fn focus_tab(&self, tab: Tab) {
        let _ = self.tab_button(tab).focus();
    }

    fn stored_tab(&self) -> Option<String> {
        self.storage()?.get_item(TAB_KEY).ok().flatten()
    }

    fn store_tab(&self, key: &str) {
        if let Some(s) = self.storage() {
            let _ = s.set_item(TAB_KEY, key);
        }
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

fn on(target: &web_sys::EventTarget, kind: &str, f: impl FnMut(Event) + 'static) {
    let f = Closure::<dyn FnMut(Event)>::new(f);
    let _ = target.add_event_listener_with_callback(kind, f.as_ref().unchecked_ref());
    // os elementos vivem enquanto a página vive
    f.forget();
}

/// Monta a tela de `mesas/`: lê as listas com `api`, desenha e liga as abas, o botão e os formulários.
/// `base` é o caminho base do site (`/centelha/`). Sem os elementos da página não faz nada.
pub async fn montar<A: MesasApi + 'static>(doc: &Document, base: &str, api: A) {
    let Some(page) = DomPage::find(doc) else {
        return;
    };
    let (page, api, base) = (Rc::new(page), Rc::new(api), Rc::new(base.to_owned()));
    if !super::load(&*page, &*api, &base).await {
        return;
    }

    for tab in [Tab::Characters, Tab::Tables] {
        let p = Rc::clone(&page);
        on(page.tab_button(tab), "click", move |_| choose_tab(&*p, tab));
        let p = Rc::clone(&page);
        on(page.tab_button(tab), "keydown", move |e| {
            let Some(key) = e.dyn_ref::<KeyboardEvent>().map(KeyboardEvent::key) else {
                return;
            };
            if tab_key(&*p, p.current_tab(), &key) {
                e.prevent_default();
            }
        });
    }

    let (p, a, b) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&base));
    on(&page.new_character, "click", move |_| {
        if !p.start(Action::NewCharacter) {
            return;
        }
        let (p, a, b) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b));
        spawn_local(async move { super::new_character(&*p, &*a, &b).await });
    });

    let (p, a, b) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&base));
    on(&page.create_form, "submit", move |e| {
        e.prevent_default();
        if !p.start(Action::CreateTable) {
            return;
        }
        let name = input_value(&p.create_form, "nome");
        let description = input_value(&p.create_form, "descricao");
        let (p, a, b) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b));
        spawn_local(async move { super::create_table(&*p, &*a, &b, &name, &description).await });
    });

    let (p, a, b) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&base));
    on(&page.join_form, "submit", move |e| {
        e.prevent_default();
        if !p.start(Action::JoinTable) {
            return;
        }
        let code = input_value(&p.join_form, "codigo");
        let (p, a, b) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b));
        spawn_local(async move { super::join_table(&*p, &*a, &b, &code).await });
    });
}
