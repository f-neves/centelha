//! A tela de `personagem/` no navegador: implementa [`Page`] com o DOM e liga as esperas (`debounce`) do salvar.
//! Nada aqui decide o que mostrar nem o que gravar.

use std::cell::RefCell;
use std::rc::Rc;

use centelha_supabase::{
    FichaApi, FilesApi, FlowButton, HarmApi, SAVED_LABEL, SAVED_LABEL_MS, SaveApi, StrainApi,
};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{
    CustomEvent, Document, Element, Event, HtmlElement, HtmlInputElement, HtmlTextAreaElement,
    UrlSearchParams, Window,
};

use crate::dom::{Debounce, listen, ms};
use crate::ui_dialog::{self, Dialog, Field};

use super::harm::{self, Gesture, HarmPage, Told, Vitals};
use super::strain::{self, StrainPage};
use super::{
    Editing, Page, Question, SHEET_BUDGET, SHEET_CHANGED, SHEET_DEBOUNCE_MS, SHEET_EDIT,
    SHEET_EVENT, SHEET_LIMITS, TEXT_DEBOUNCE_MS, TEXT_FIELDS, ids, load, run_action, save_sheet,
    save_text, save_xp, text_field,
};

struct DomPage {
    window: Window,
    doc: Document,
}

impl DomPage {
    fn el(&self, id: &str) -> Option<Element> {
        self.doc.get_element_by_id(id)
    }

    fn textarea(&self, campo: &str) -> Option<HtmlTextAreaElement> {
        let selector = format!("textarea[data-campo=\"{campo}\"]");
        self.doc
            .query_selector(&selector)
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlTextAreaElement>().ok())
    }
}

impl Page for DomPage {
    fn query(&self, key: &str) -> Option<String> {
        let search = self.window.location().search().ok()?;
        UrlSearchParams::new_with_str(&search).ok()?.get(key)
    }

    fn text(&self, id: &str, text: &str) {
        if let Some(e) = self.el(id) {
            e.set_text_content(Some(text));
        }
    }

    fn html(&self, id: &str, html: &str) {
        if let Some(e) = self.el(id) {
            e.set_inner_html(html);
        }
    }

    fn hidden(&self, id: &str, hidden: bool) {
        if let Some(e) = self.el(id).and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
            e.set_hidden(hidden);
        }
    }

    fn link(&self, id: &str, href: &str, text: &str) {
        if let Some(e) = self.el(id) {
            let _ = e.set_attribute("href", href);
            e.set_text_content(Some(text));
        }
    }

    fn field(&self, campo: &str, value: &str, editable: bool) {
        if let Some(t) = self.textarea(campo) {
            t.set_value(value);
            t.set_read_only(!editable);
        }
    }

    fn last_crumb(&self, label: &str) {
        let last = self
            .doc
            .query_selector("nav.crumbs")
            .ok()
            .flatten()
            .and_then(|nav| nav.last_element_child());
        if let Some(e) = last.filter(|_| !label.is_empty()) {
            e.set_text_content(Some(label));
        }
    }

    fn saved(&self) {
        let Some(status) = self.el(ids::TEXT_STATUS) else {
            return;
        };
        status.set_text_content(Some(SAVED_LABEL));
        // como no site atual: cada "Salvo" apaga o texto 1,2 s depois
        let clear = Closure::once_into_js(move || status.set_text_content(Some("")));
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                clear.unchecked_ref(),
                ms(SAVED_LABEL_MS),
            );
    }

    fn crumbs(&self, html: &str) {
        let Some(main) = self.doc.query_selector("main.content").ok().flatten() else {
            return;
        };
        let nav = match main.query_selector("nav.crumbs").ok().flatten() {
            Some(nav) => nav,
            None => {
                let Ok(nav) = self.doc.create_element("nav") else {
                    return;
                };
                nav.set_class_name("crumbs");
                let _ = nav.set_attribute("aria-label", "Trilha de navegação");
                let _ = nav.set_attribute("data-pagefind-ignore", "");
                let _ = main.insert_before(&nav, main.first_child().as_ref());
                nav
            }
        };
        nav.set_inner_html(html);
    }

    fn sheet(&self, json: &str, budget: Option<i64>, editable: bool, limits: Option<&Value>) {
        let script = match self.el(ids::SHEET_DATA) {
            Some(e) => e,
            None => {
                let Ok(e) = self.doc.create_element("script") else {
                    return;
                };
                let _ = e.set_attribute("type", "application/json");
                e.set_id(ids::SHEET_DATA);
                let parent = self
                    .el(ids::SHEET_WRAP)
                    .or_else(|| self.doc.body().map(Into::into));
                if let Some(p) = parent {
                    let _ = p.append_child(&e);
                }
                e
            }
        };
        match budget {
            Some(v) => {
                let _ = script.set_attribute(SHEET_BUDGET, &v.to_string());
            }
            None => {
                let _ = script.remove_attribute(SHEET_BUDGET);
            }
        }
        if editable {
            let _ = script.set_attribute(SHEET_EDIT, "");
        } else {
            let _ = script.remove_attribute(SHEET_EDIT);
        }
        match limits {
            Some(v) => {
                let _ = script.set_attribute(SHEET_LIMITS, &v.to_string());
            }
            None => {
                let _ = script.remove_attribute(SHEET_LIMITS);
            }
        }
        // pelo `textContent`: o texto nunca é lido como HTML, nem com um "</script>" dentro
        script.set_text_content(Some(json));
        if let Ok(ev) = Event::new(SHEET_EVENT) {
            let _ = self.window.dispatch_event(&ev);
        }
    }

    fn xp_editor(&self, value: &str) {
        self.hidden(ids::XP_EDITOR, false);
        if let Some(i) = self
            .el(ids::XP_INPUT)
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        {
            i.set_value(value);
        }
    }

    fn xp_status(&self, text: &str, error: bool) {
        if let Some(e) = self
            .el(ids::XP_STATUS)
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            e.set_text_content(Some(text));
            let _ = e
                .style()
                .set_property("color", if error { "var(--perigo)" } else { "" });
        }
    }

    fn buttons(&self, buttons: &[FlowButton]) {
        let Some(row) = self.el(ids::ACTIONS) else {
            return;
        };
        for b in buttons {
            let Ok(e) = self.doc.create_element("button") else {
                continue;
            };
            e.set_class_name(if b.primary { "btn primary" } else { "btn " });
            e.set_text_content(Some(b.label));
            let _ = row.append_child(&e);
        }
    }

    fn remaining_xp(&self) -> Option<String> {
        self.el(ids::XP_REMAINING)
            .map(|e| e.text_content().unwrap_or_default())
    }

    async fn confirm(&self, message: &str, title: &str, ok: &str) -> bool {
        let d = Dialog {
            title,
            message: Some(message),
            field: None,
            ok,
            cancel: Some("Cancelar"),
            danger: false,
        };
        ui_dialog::open(&self.doc, &d).await.is_some()
    }

    async fn ask(&self, q: &Question) -> Option<String> {
        let d = Dialog {
            title: q.title,
            message: Some(q.message).filter(|m| !m.is_empty()),
            field: Some(Field {
                label: q.label,
                value: q.value,
                placeholder: q.placeholder,
                long: q.long,
            }),
            ok: q.ok,
            cancel: Some("Cancelar"),
            danger: false,
        };
        ui_dialog::open(&self.doc, &d).await
    }

    fn error(&self, message: &str) {
        let doc = self.doc.clone();
        let message = message.to_owned();
        spawn_local(async move {
            let d = Dialog {
                title: "Erro",
                message: Some(&message),
                field: None,
                ok: "Fechar",
                cancel: None,
                danger: true,
            };
            let _ = ui_dialog::open(&doc, &d).await;
        });
    }

    fn reload(&self, ms_after: u32) {
        let location = self.window.location();
        if ms_after == 0 {
            let _ = location.reload();
            return;
        }
        let go = Closure::once_into_js(move || {
            let _ = location.reload();
        });
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                go.unchecked_ref(),
                ms(ms_after),
            );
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

impl DomPage {
    fn strain_radio(&self, selector: &str) -> Option<HtmlInputElement> {
        self.el(strain::BOX_ID)?
            .query_selector(selector)
            .ok()??
            .dyn_into()
            .ok()
    }
}

impl StrainPage for DomPage {
    fn show(&self, degree: u32, editable: bool) {
        if let Some(r) = self.strain_radio(&format!("input[value=\"{degree}\"]")) {
            r.set_checked(true);
        }
        if let Some(e) = self.el(strain::BOX_ID) {
            let _ = e.toggle_attribute_with_force("disabled", !editable);
        }
        self.hidden(strain::BOX_ID, false);
    }

    fn chosen(&self) -> u32 {
        self.strain_radio("input:checked")
            .and_then(|r| r.value().parse().ok())
            .unwrap_or_default()
    }

    fn error(&self, text: &str) {
        Page::error(self, text);
    }

    fn replace(&self, url: &str) {
        Page::replace(self, url);
    }

    fn here(&self) -> String {
        Page::here(self)
    }
}

impl HarmPage for DomPage {
    fn vitals(&self) -> Option<Vitals> {
        let b = self.el(harm::BOX_ID)?;
        Some(Vitals {
            max: b.get_attribute(harm::MAX_ATTR)?.parse().ok()?,
            has_spark: b.has_attribute(harm::SPARK_ATTR),
        })
    }

    fn tell(&self, told: Option<&Told>) {
        let Some(b) = self.el(harm::BOX_ID) else {
            return;
        };
        if let Some(t) = told {
            for (part, text) in [
                ("vida", t.left.as_str()),
                ("estado", t.state),
                ("marcas", &t.marks),
                ("limite", &t.limit),
            ] {
                if let Ok(Some(e)) = b.query_selector(&format!("[data-dano=\"{part}\"]")) {
                    e.set_text_content(Some(text));
                }
            }
        }
        self.hidden(harm::BOX_ID, told.is_none());
    }

    fn error(&self, text: &str) {
        Page::error(self, text);
    }

    fn replace(&self, url: &str) {
        Page::replace(self, url);
    }

    fn here(&self) -> String {
        Page::here(self)
    }
}

/// A caixa da Vida: abre ao lado, sem segurar o resto, e grava cada golpe e cada cura.
async fn harm_box<A: HarmApi + 'static>(
    page: Rc<DomPage>,
    api: Rc<A>,
    base: String,
    id: String,
    allowed: bool,
) {
    let Some(tracker) = harm::open(&*page, &*api, &id, allowed).await else {
        return;
    };
    let Some(el) = page.el(harm::BOX_ID) else {
        return;
    };
    let (tracker, base) = (Rc::new(tracker), Rc::<str>::from(base));
    {
        let (p, t) = (Rc::clone(&page), Rc::clone(&tracker));
        listen(&el, harm::VITALS_EVENT, move |_| harm::refresh(&*p, &t));
    }
    // a ficha pode ter chegado à caixa durante a leitura
    harm::refresh(&*page, &tracker);
    let field = el
        .query_selector("input")
        .ok()
        .flatten()
        .and_then(|e| e.dyn_into::<HtmlInputElement>().ok());
    listen(&el, "click", move |e| {
        let gesture = e
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.closest("[data-gesto]").ok().flatten())
            .and_then(|b| b.get_attribute("data-gesto"))
            .and_then(|name| Gesture::from_button(&name));
        let (Some(gesture), Some(field)) = (gesture, &field) else {
            return;
        };
        // o navegador diz o que há de errado no número
        if !field.report_validity() {
            return;
        }
        let Ok(points) = field.value().parse::<i32>() else {
            return;
        };
        let (p, a, b, t) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&base),
            Rc::clone(&tracker),
        );
        spawn_local(async move { harm::act(&*p, &*a, &b, &t, gesture, points).await });
    });
}

/// A caixa do Desgaste: abre ao lado, sem segurar o resto, e grava cada escolha.
async fn strain_box<A: StrainApi + 'static>(
    page: Rc<DomPage>,
    api: Rc<A>,
    base: String,
    id: String,
    editable: bool,
) {
    let Some(marker) = strain::open(&*page, &*api, &id, editable).await else {
        return;
    };
    let Some(el) = page.el(strain::BOX_ID) else {
        return;
    };
    let (marker, base) = (Rc::new(marker), Rc::<str>::from(base));
    listen(&el, "change", move |_| {
        let (p, a, b, m) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&base),
            Rc::clone(&marker),
        );
        spawn_local(async move { strain::changed(&*p, &*a, &b, &m).await });
    });
}

/// Monta a tela no documento: pede a ficha, escreve o que veio, liga os botões do fluxo e o XP do mestre e, para
/// quem pode editar, o salvar dos textos e da ficha. O retrato e os arquivos ([`super::files`]) abrem ao lado, sem
/// segurar o resto.
pub async fn montar<A: FichaApi + SaveApi + FilesApi + StrainApi + HarmApi + 'static>(
    doc: &Document,
    base: &str,
    api: A,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let page = Rc::new(DomPage {
        window: window.clone(),
        doc: doc.clone(),
    });
    let api = Rc::new(api);
    // a ilha pode mandar a primeira mudança enquanto a tela ainda escreve: o ouvinte da ficha entra antes, e a
    // última mudança que chegar antes de a abertura terminar fica guardada e grava quando ela termina
    let editing: Rc<RefCell<Option<Rc<Editing>>>> = Rc::new(RefCell::new(None));
    let early: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    {
        let (p, a, ed, kept) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&editing),
            Rc::clone(&early),
        );
        let wait = Debounce::new(&window, SHEET_DEBOUNCE_MS);
        listen(&window, SHEET_CHANGED, move |e| {
            let Some(detail) = e
                .dyn_ref::<CustomEvent>()
                .and_then(|c| c.detail().as_string())
            else {
                return;
            };
            let (p, a, ed, kept) = (
                Rc::clone(&p),
                Rc::clone(&a),
                Rc::clone(&ed),
                Rc::clone(&kept),
            );
            wait.call(move || {
                let Some(editing) = ed.borrow().clone() else {
                    *kept.borrow_mut() = Some(detail);
                    return;
                };
                spawn_local(async move { save_sheet(&*p, &*a, &editing, &detail).await });
            });
        });
    }
    let Some(shown) = load(&*page, &*api, base).await else {
        return;
    };
    {
        let (doc, base, api, character) = (
            doc.clone(),
            base.to_owned(),
            Rc::clone(&api),
            shown.files.clone(),
        );
        spawn_local(
            async move { super::files::browser::montar(&doc, &base, api, character).await },
        );
    }
    spawn_local(strain_box(
        Rc::clone(&page),
        Rc::clone(&api),
        base.to_owned(),
        shown.id.clone(),
        shown.files.owner || shown.is_game_master,
    ));
    spawn_local(harm_box(
        Rc::clone(&page),
        Rc::clone(&api),
        base.to_owned(),
        shown.id.clone(),
        shown.files.owner || shown.is_game_master,
    ));
    let base: Rc<str> = Rc::from(base);
    let id: Rc<str> = Rc::from(shown.id.as_str());
    // os botões que a página acabou de pôr, na ordem de `shown.buttons`
    let rendered = page.el(ids::ACTIONS).map(|row| row.children());
    for (i, b) in shown.buttons.iter().enumerate() {
        let Some(el) = rendered
            .as_ref()
            .and_then(|c| c.item(u32::try_from(i).ok()?))
        else {
            continue;
        };
        let (p, a, b2, id2, kind) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&base),
            Rc::clone(&id),
            b.kind,
        );
        listen(&el, "click", move |_| {
            let (p, a, b2, id2) = (
                Rc::clone(&p),
                Rc::clone(&a),
                Rc::clone(&b2),
                Rc::clone(&id2),
            );
            spawn_local(async move { run_action(&*p, &*a, &b2, &id2, kind).await });
        });
    }
    if shown.is_game_master
        && let Some(button) = page.el(ids::XP_SAVE)
    {
        let (p, a, b2, id2) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&base),
            Rc::clone(&id),
        );
        listen(&button, "click", move |_| {
            let input = p
                .el(ids::XP_INPUT)
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                .map(|i| i.value())
                .unwrap_or_default();
            let (p, a, b2, id2) = (
                Rc::clone(&p),
                Rc::clone(&a),
                Rc::clone(&b2),
                Rc::clone(&id2),
            );
            spawn_local(async move { save_xp(&*p, &*a, &b2, &id2, &input).await });
        });
    }
    let Some(opened) = shown.editing() else {
        return;
    };
    let opened = Rc::new(opened);
    *editing.borrow_mut() = Some(Rc::clone(&opened));
    let pending = early.borrow_mut().take();
    if let Some(detail) = pending {
        save_sheet(&*page, &*api, &opened, &detail).await;
    }
    for campo in TEXT_FIELDS {
        let (Some(area), Some(field)) = (page.textarea(campo), text_field(campo)) else {
            continue;
        };
        let (p, a, ed) = (Rc::clone(&page), Rc::clone(&api), Rc::clone(&opened));
        let wait = Debounce::new(&window, TEXT_DEBOUNCE_MS);
        let source = area.clone();
        listen(&area, "input", move |_| {
            let value = source.value();
            let (p, a, ed) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&ed));
            wait.call(move || {
                spawn_local(async move { save_text(&*p, &*a, &ed, field, &value).await });
            });
        });
    }
}
