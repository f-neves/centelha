//! A tela de `mesas/` no navegador: acha os elementos de [`ids`], implementa [`Page`] com eles e liga os
//! botões, as abas e os formulários ao fluxo de [`super`]. Nada aqui decide o que mostrar.

use std::rc::Rc;

use centelha_supabase::{MesasApi, SheetApi};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    Document, Event, HtmlButtonElement, HtmlElement, HtmlFormElement, HtmlInputElement,
    KeyboardEvent, Storage, Window,
};

use super::{
    Action, CARD_LOADER, OPENING_TEXT, Page, SUMMARY_TEXT, Summary, SummaryCard, TAB_KEY, Tab,
    choose_tab, ids, tab_key,
};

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

impl DomPage {
    /// O botão "Ver ficha resumida" da ficha `id`.
    fn summary_button(&self, id: &str) -> Option<HtmlButtonElement> {
        let list = self.characters.query_selector_all("[data-resumo]").ok()?;
        (0..list.length())
            .filter_map(|i| list.item(i)?.dyn_into::<HtmlButtonElement>().ok())
            .find(|b| b.get_attribute("data-resumo").as_deref() == Some(id))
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

    fn summary_busy(&self, id: &str, busy: bool) {
        if let Some(b) = self.summary_button(id) {
            b.set_text_content(Some(if busy { OPENING_TEXT } else { SUMMARY_TEXT }));
            b.set_disabled(busy);
        }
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

/// O pacote da ficha resumida pelo carregador global que o módulo da página define ([`CARD_LOADER`]): a
/// promessa do `import()` começa na chamada de [`SummaryCard::load`], e o módulo fica guardado.
#[derive(Debug)]
struct DomCard {
    base: String,
    module: std::cell::RefCell<Option<JsValue>>,
}

impl DomCard {
    fn loader(&self) -> Result<js_sys::Promise, String> {
        let window = web_sys::window().ok_or("sem janela")?;
        let f = js_sys::Reflect::get(&window, &JsValue::from_str(CARD_LOADER))
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
            .ok_or("a página não tem o carregador da ficha resumida")?;
        f.call0(&JsValue::NULL)
            .ok()
            .and_then(|p| p.dyn_into::<js_sys::Promise>().ok())
            .ok_or_else(|| "o carregador da ficha resumida falhou".to_owned())
    }
}

impl SummaryCard for DomCard {
    fn load(&self) -> impl Future<Output = Result<(), String>> {
        // a promessa sai já aqui, antes de qualquer `await`: o pacote carrega junto com a leitura da ficha
        // e o `JsFuture` também: ele põe o tratador na promessa já, e uma recusa que chega enquanto a ficha é lida
        // não vira "promessa recusada sem tratador" no console
        let waiting = self.loader().map(JsFuture::from);
        async move {
            let module = waiting?
                .await
                .map_err(|_| "o pacote da ficha resumida não carregou".to_owned())?;
            *self.module.borrow_mut() = Some(module);
            Ok(())
        }
    }

    async fn open(&self, sheet: &Value, opts: &Value) -> Result<(), String> {
        let module = self.module.borrow().clone().ok_or("sem o pacote")?;
        let f = js_sys::Reflect::get(&module, &JsValue::from_str("ficha_card_abrir"))
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok())
            .ok_or("o pacote não tem ficha_card_abrir")?;
        let promise = f
            .call3(
                &JsValue::NULL,
                &JsValue::from_str(&self.base),
                &JsValue::from_str(&sheet.to_string()),
                &JsValue::from_str(&opts.to_string()),
            )
            .map_err(|_| "ficha_card_abrir falhou".to_owned())?;
        let promise = promise
            .dyn_into::<js_sys::Promise>()
            .map_err(|_| "ficha_card_abrir não devolveu promessa".to_owned())?;
        JsFuture::from(promise).await.map(|_| ()).map_err(|e| {
            e.as_string()
                .unwrap_or_else(|| "o card não abriu".to_owned())
        })
    }
}

/// O que o botão "Ver ficha resumida" leva nos `data-*`.
fn summary_of(b: &HtmlButtonElement) -> Summary {
    let attr = |k: &str| b.get_attribute(k).unwrap_or_default();
    Summary {
        id: attr("data-resumo"),
        name: attr("data-nome"),
        table: attr("data-mesa"),
        portrait: attr("data-img"),
        pos: attr("data-pos"),
    }
}

/// Monta a tela de `mesas/`: lê as listas com `api`, desenha e liga as abas, os botões e os formulários.
/// `base` é o caminho base do site (`/centelha/`). Sem os elementos da página não faz nada.
pub async fn montar<A: MesasApi + SheetApi + 'static>(doc: &Document, base: &str, api: A) {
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

    // "Ver ficha resumida": um ouvinte só na lista, que acha o botão pelo alvo do clique.
    let card = Rc::new(DomCard {
        base: base.to_string(),
        module: std::cell::RefCell::new(None),
    });
    let (p, a, b) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&base));
    on(&page.characters, "click", move |e| {
        let Some(button) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|t| t.closest("[data-resumo]").ok().flatten())
            .and_then(|t| t.dyn_into::<HtmlButtonElement>().ok())
        else {
            return;
        };
        if button.disabled() {
            return;
        }
        let summary = summary_of(&button);
        // desliga já, antes de a tarefa começar: dois cliques seguidos fariam duas leituras
        p.summary_busy(&summary.id, true);
        let (p, a, b, c) = (
            Rc::clone(&p),
            Rc::clone(&a),
            Rc::clone(&b),
            Rc::clone(&card),
        );
        spawn_local(async move { super::open_summary(&*p, &*a, &*c, &b, &summary).await });
    });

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
