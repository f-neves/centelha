//! O cabeçalho da mesa no navegador: acha os elementos de [`ids`], implementa [`Page`] com eles, abre os diálogos
//! (um `<dialog>` nativo com `showModal`, no visual `.ui-dlg` do site, sem `alert`, `confirm` nem `prompt`) e
//! liga os botões ao fluxo de [`super`]. Nada aqui decide o que mostrar.

use std::cell::RefCell;
use std::rc::Rc;

use centelha_supabase::{GroupApi, OpenedTable, TableApi, js_trim};
use js_sys::{Function, Promise};
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, HtmlAnchorElement, HtmlButtonElement, HtmlDialogElement, HtmlElement,
    HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, Url, UrlSearchParams, Window,
};

use super::group::{self, GroupConfirm, GroupPage, GroupState, GroupView, SlotForm};
use super::{Confirm, Page, ids};
use crate::escape;

#[derive(Debug)]
struct DomPage {
    window: Window,
    doc: Document,
    base: String,
}

fn by_id<T: JsCast>(doc: &Document, id: &str) -> Option<T> {
    doc.get_element_by_id(id)?.dyn_into::<T>().ok()
}

fn set_hidden(doc: &Document, id: &str, hidden: bool) {
    if let Some(e) = by_id::<HtmlElement>(doc, id) {
        e.set_hidden(hidden);
    }
}

fn set_text(doc: &Document, id: &str, text: &str) {
    if let Some(e) = doc.get_element_by_id(id) {
        e.set_text_content(Some(text));
    }
}

fn on(target: &web_sys::EventTarget, kind: &str, f: impl FnMut(Event) + 'static) {
    let f = Closure::<dyn FnMut(Event)>::new(f);
    let _ = target.add_event_listener_with_callback(kind, f.as_ref().unchecked_ref());
    // os elementos vivem enquanto a página vive
    f.forget();
}

impl DomPage {
    /// Abre um diálogo com `body` (já escapado) e espera fechar. Devolve o `returnValue` (`ok` no botão de
    /// confirmar; vazio no "Cancelar", no "✕", no Esc e no clique fora) e o próprio diálogo, para ler os campos.
    /// Sem `cancel`, o pé só tem o botão de confirmar (o `uiErro`). `required` é o campo que não pode ficar vazio
    /// sem os espaços das bordas (o `obrigatorio` do `montar`): vazio, o diálogo não fecha, o campo ganha
    /// `invalido` e o foco.
    async fn dialog(
        &self,
        title: &str,
        body: &str,
        ok: &str,
        cancel: bool,
        danger: bool,
        required: Option<&str>,
    ) -> (bool, Option<HtmlDialogElement>) {
        let Some(dlg) = self
            .doc
            .create_element("dialog")
            .ok()
            .and_then(|e| e.dyn_into::<HtmlDialogElement>().ok())
        else {
            return (false, None);
        };
        dlg.set_class_name(if danger { "ui-dlg perigo" } else { "ui-dlg" });
        dlg.set_inner_html(&format!(
            "<form method=\"dialog\" class=\"ui-dlg-form\"><div class=\"ui-dlg-head\"><h2 class=\"ui-dlg-tit\">{title}</h2><button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button></div><div class=\"ui-dlg-corpo\">{body}</div><div class=\"ui-dlg-pe\">{cancel}<button type=\"submit\" value=\"ok\" class=\"btn {kind} ui-dlg-ok\">{ok}</button></div></form>",
            title = escape(title),
            ok = escape(ok),
            kind = if danger { "perigo" } else { "primary" },
            cancel = if cancel {
                "<button type=\"button\" class=\"btn ui-dlg-cancelar\">Cancelar</button>"
            } else {
                ""
            },
        ));
        if let (Some(name), Ok(Some(form))) = (required, dlg.query_selector("form")) {
            let d = dlg.clone();
            let name = name.to_owned();
            on(&form, "submit", move |e| {
                let Ok(Some(el)) = d.query_selector(&format!("[name={name}]")) else {
                    return;
                };
                if js_trim(&field(&d, &name)).is_empty() {
                    e.prevent_default();
                    let _ = el.class_list().add_1("invalido");
                    if let Ok(h) = el.dyn_into::<HtmlElement>() {
                        let _ = h.focus();
                    }
                } else {
                    let _ = el.class_list().remove_1("invalido");
                }
            });
        }
        let Some(host) = self.doc.body() else {
            return (false, None);
        };
        let _ = host.append_child(&dlg);
        for sel in [".ui-dlg-x", ".ui-dlg-cancelar"] {
            if let Ok(Some(b)) = dlg.query_selector(sel) {
                let d = dlg.clone();
                on(&b, "click", move |_| d.close_with_return_value(""));
            }
        }
        // o clique que começou no fundo (e não o que só terminou nele) fecha, como no site atual
        let down = Rc::new(RefCell::new(false));
        let me: JsValue = dlg.clone().into();
        let (m, w) = (me.clone(), Rc::clone(&down));
        on(&dlg, "pointerdown", move |e| {
            *w.borrow_mut() = e.target().is_some_and(|t| JsValue::from(t) == m);
        });
        let d = dlg.clone();
        on(&dlg, "click", move |e| {
            if e.target().is_some_and(|t| JsValue::from(t) == me) && *down.borrow() {
                d.close_with_return_value("");
            }
        });
        let d = dlg.clone();
        let closed = Promise::new(&mut |resolve: Function, _| {
            on(&d, "close", move |_| {
                let _ = resolve.call0(&JsValue::NULL);
            });
        });
        dlg.set_return_value("");
        if dlg.show_modal().is_err() {
            dlg.remove();
            return (false, None);
        }
        // o foco do `montar`: o primeiro campo (com o texto selecionado), ou o primeiro botão do pé
        let first = dlg
            .query_selector(".ui-dlg-corpo input, .ui-dlg-corpo textarea")
            .ok()
            .flatten();
        if let Some(f) = first.and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
            let _ = f.focus();
            if let Some(i) = f.dyn_ref::<HtmlInputElement>()
                && !i.value().is_empty()
            {
                i.select();
            }
        } else if let Some(b) = dlg
            .query_selector(".ui-dlg-ok, .ui-dlg-cancelar")
            .ok()
            .flatten()
            .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        {
            let _ = b.focus();
        }
        let _ = JsFuture::from(closed).await;
        let ok = dlg.return_value() == "ok";
        dlg.remove();
        (ok, Some(dlg))
    }
}

/// O valor de um campo do diálogo, cru (o `montar` tira as bordas ao ler: veja [`trimmed`]).
fn field(dlg: &HtmlDialogElement, name: &str) -> String {
    let Ok(Some(e)) = dlg.query_selector(&format!("[name={name}]")) else {
        return String::new();
    };
    if let Some(i) = e.dyn_ref::<HtmlInputElement>() {
        return i.value();
    }
    e.dyn_ref::<HtmlTextAreaElement>()
        .map(HtmlTextAreaElement::value)
        .unwrap_or_default()
}

/// O valor como o `ler` do `montar` o devolve: sem os espaços das bordas.
fn trimmed(dlg: &HtmlDialogElement, name: &str) -> String {
    js_trim(&field(dlg, name)).to_owned()
}

impl Page for DomPage {
    fn failed(&self, text: &str) {
        set_hidden(&self.doc, ids::LOADING, true);
        set_text(&self.doc, ids::ERROR, text);
        set_hidden(&self.doc, ids::ERROR, false);
    }

    fn show(&self, table: &OpenedTable, crumbs_html: &str) {
        let doc = &self.doc;
        set_hidden(doc, ids::LOADING, true);
        set_hidden(doc, ids::TOP, false);
        set_hidden(doc, ids::BODY, false);
        if let Some(body) = doc.body() {
            let _ = body.class_list().add_2("area-mesa", table.body_class());
        }
        set_text(doc, ids::NAME, &table.name);
        set_text(doc, ids::DESCRIPTION, &table.description);
        if let Some(role) = doc.get_element_by_id(ids::ROLE) {
            role.set_text_content(Some(table.role_text()));
            let _ = role.class_list().add_1(table.role_class());
        }
        // as abas nascem no HTML (para não piscar) e recebem o `?id=` aqui; as de mestre nascem escondidas
        for tab in &table.tabs {
            let sel = format!(".{} a[data-slug=\"{}\"]", ids::TABS, tab.tab.slug);
            if let Ok(Some(a)) = doc.query_selector(&sel)
                && let Ok(a) = a.dyn_into::<HtmlAnchorElement>()
            {
                a.set_href(&tab.link.href(&self.base));
                a.set_hidden(!tab.visible);
            }
        }
        if let Some(back) = by_id::<HtmlAnchorElement>(doc, ids::BACK) {
            back.set_href(&table.back.href(&self.base));
        }
        if let Ok(Some(nav)) = doc.query_selector("main nav.crumbs") {
            nav.set_inner_html(crumbs_html);
        }
        doc.set_title(&table.title);
        set_hidden(doc, ids::INVITE, !table.is_master);
        set_hidden(doc, ids::EDIT, !table.is_master);
        set_hidden(doc, ids::LEAVE, table.is_master);
        if table.is_master {
            set_text(doc, ids::CODE, &table.invite_code);
        }
    }

    fn set_code(&self, code: &str) {
        set_text(&self.doc, ids::CODE, code);
    }

    fn set_header(&self, name: &str, description: &str) {
        set_text(&self.doc, ids::NAME, name);
        set_text(&self.doc, ids::DESCRIPTION, description);
    }

    async fn confirm(&self, q: Confirm) -> bool {
        let body = format!("<p class=\"ui-dlg-msg\">{}</p>", escape(q.text));
        self.dialog(q.title, &body, q.ok, true, q.danger, None)
            .await
            .0
    }

    async fn edit_form(&self, name: &str, description: &str) -> Option<(String, String)> {
        use centelha_supabase::table_dialogs as d;
        let body = format!(
            "<label class=\"ui-dlg-campo\" for=\"uidlg-c0\"><span class=\"ui-dlg-rot\">{nl}</span><input id=\"uidlg-c0\" name=\"nome\" type=\"text\" value=\"{name}\" /></label><label class=\"ui-dlg-campo\" for=\"uidlg-c1\"><span class=\"ui-dlg-rot\">{dl}</span><textarea id=\"uidlg-c1\" name=\"descricao\" rows=\"4\" placeholder=\"{ph}\">{desc}</textarea></label>",
            nl = escape(d::EDIT_NAME_LABEL),
            name = escape(name),
            dl = escape(d::EDIT_DESCRIPTION_LABEL),
            ph = escape(d::EDIT_DESCRIPTION_PLACEHOLDER),
            desc = escape(description),
        );
        // o `uiFormulario` confirma com "Salvar"; o nome é `obrigatorio`
        match self
            .dialog(d::EDIT_TITLE, &body, "Salvar", true, false, Some("nome"))
            .await
        {
            (true, Some(dlg)) => Some((trimmed(&dlg, "nome"), trimmed(&dlg, "descricao"))),
            _ => None,
        }
    }

    async fn alert(&self, text: &str) {
        let body = format!("<p class=\"ui-dlg-msg\">{}</p>", escape(text));
        // o `uiErro`: "Fechar" e nenhum outro botão
        let _ = self
            .dialog("Erro", &body, "Fechar", false, true, None)
            .await;
    }

    async fn copy(&self, text: &str) {
        let flash = by_id::<HtmlElement>(&self.doc, ids::COPY);
        let copied = JsFuture::from(self.window.navigator().clipboard().write_text(text))
            .await
            .is_ok();
        if !copied {
            // sem a área de transferência, o código fica selecionado na tela: o Ctrl+C continua sendo caminho
            if let (Some(code), Ok(Some(sel)), Ok(range)) = (
                self.doc.get_element_by_id(ids::CODE),
                self.window.get_selection(),
                self.doc.create_range(),
            ) && range.select_node_contents(&code).is_ok()
            {
                let _ = sel.remove_all_ranges();
                let _ = sel.add_range(&range);
            }
        }
        if let Some(b) = flash {
            let before = b.text_content().unwrap_or_default();
            b.set_text_content(Some(if copied { "✓" } else { "Ctrl+C" }));
            let back = Closure::once_into_js(move || b.set_text_content(Some(&before)));
            let _ = self
                .window
                .set_timeout_with_callback_and_timeout_and_arguments_0(back.unchecked_ref(), 1400);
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

impl GroupPage for DomPage {
    async fn sheet_summaries(&self, sheets: &str) -> Option<String> {
        // o carregador global que o módulo da página define (o mesmo de `mesas/`)
        let loader =
            js_sys::Reflect::get(&self.window, &JsValue::from_str(crate::mesas::CARD_LOADER))
                .ok()?
                .dyn_into::<Function>()
                .ok()?;
        let module = JsFuture::from(
            loader
                .call0(&JsValue::NULL)
                .ok()?
                .dyn_into::<Promise>()
                .ok()?,
        )
        .await
        .ok()?;
        let f = js_sys::Reflect::get(&module, &JsValue::from_str("ficha_card_resumos"))
            .ok()?
            .dyn_into::<Function>()
            .ok()?;
        let promise = f
            .call2(
                &JsValue::NULL,
                &JsValue::from_str(&self.base),
                &JsValue::from_str(sheets),
            )
            .ok()?
            .dyn_into::<Promise>()
            .ok()?;
        JsFuture::from(promise).await.ok()?.as_string()
    }

    fn show_group(&self, view: &GroupView) {
        let doc = &self.doc;
        let html = |id: &str, h: &str| {
            if let Some(e) = doc.get_element_by_id(id) {
                e.set_inner_html(h);
            }
        };
        html(group::ids::NOTICE, &view.notice);
        html(group::ids::GRID, &view.grid);
        for (section, id, h) in [
            (
                group::ids::PASSIVES_SECTION,
                group::ids::PASSIVES,
                &view.passives,
            ),
            (
                group::ids::OVERVIEW_SECTION,
                group::ids::OVERVIEW,
                &view.overview,
            ),
        ] {
            if let Some(h) = h {
                html(id, h);
            }
            set_hidden(doc, section, h.is_none());
        }
    }

    fn show_members(&self, html: &str) {
        if let Some(e) = self.doc.get_element_by_id(group::ids::MEMBERS) {
            e.set_inner_html(html);
        }
    }

    fn show_new_slot(&self) {
        set_hidden(&self.doc, group::ids::NEW_SLOT, false);
    }

    fn hide_slot_buttons(&self) {
        set_hidden(&self.doc, group::ids::NEW_SLOT, true);
        set_hidden(&self.doc, group::ids::CLAIM_CODE, true);
    }

    async fn confirm_group(&self, q: &GroupConfirm) -> bool {
        let body = format!("<p class=\"ui-dlg-msg\">{}</p>", escape(&q.text));
        self.dialog(q.title, &body, q.ok, true, q.danger, None)
            .await
            .0
    }

    async fn ask(&self, title: &str, label: &str, ok: &str) -> Option<String> {
        // o campo do `uiPerguntar` (`campoHTML`), vazio
        let body = format!(
            "<label class=\"ui-dlg-campo\" for=\"uidlg-c0\"><span class=\"ui-dlg-rot\">{}</span><input id=\"uidlg-c0\" name=\"v\" type=\"text\" value=\"\" placeholder=\"\" /></label>",
            escape(label)
        );
        match self.dialog(title, &body, ok, true, false, None).await {
            (true, Some(dlg)) => Some(field(&dlg, "v")),
            _ => None,
        }
    }

    async fn notice(&self, title: &str, text: &str) {
        let body = format!("<p class=\"ui-dlg-msg\">{}</p>", escape(text));
        let _ = self
            .dialog(title, &body, "Entendi", false, false, None)
            .await;
    }

    async fn slot_form(&self) -> Option<SlotForm> {
        use group::ids as g;
        let dlg = by_id::<HtmlDialogElement>(&self.doc, g::SLOT_DIALOG)?;
        let input = |id: &str| by_id::<HtmlInputElement>(&self.doc, id);
        for id in [g::SLOT_LABEL, g::SLOT_NAME, g::SLOT_CONCEPT] {
            if let Some(i) = input(id) {
                i.set_value("");
            }
        }
        if !self
            .wait(&dlg, g::SLOT_CREATE, g::SLOT_CANCEL, None, true)
            .await
        {
            return None;
        }
        let value = |id: &str| input(id).map(|i| i.value()).unwrap_or_default();
        Some(SlotForm {
            label: value(g::SLOT_LABEL),
            name: value(g::SLOT_NAME),
            concept: value(g::SLOT_CONCEPT),
        })
    }

    async fn choose_member(&self, title: &str, hint: &str, list_html: &str) -> Option<String> {
        use group::ids as g;
        let doc = &self.doc;
        let dlg = by_id::<HtmlDialogElement>(doc, g::ASSIGN_DIALOG)?;
        set_text(doc, g::ASSIGN_TITLE, title);
        set_text(doc, g::ASSIGN_HINT, hint);
        let ok = by_id::<HtmlButtonElement>(doc, g::ASSIGN_OK)?;
        ok.set_disabled(true);
        let list = doc.get_element_by_id(g::ASSIGN_LIST)?;
        list.set_inner_html(list_html);
        let chosen = Rc::new(RefCell::new(String::new()));
        let (c, l, b) = (Rc::clone(&chosen), list.clone(), ok.clone());
        let pick = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
            let Some(item) = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest(".at-item").ok().flatten())
            else {
                return;
            };
            if let Ok(all) = l.query_selector_all(".at-item") {
                for i in 0..all.length() {
                    if let Some(x) = all.item(i).and_then(|x| x.dyn_into::<Element>().ok()) {
                        let _ = x.class_list().remove_1("sel");
                    }
                }
            }
            let _ = item.class_list().add_1("sel");
            *c.borrow_mut() = item.get_attribute("data-u").unwrap_or_default();
            b.set_disabled(false);
        });
        if let Some(l) = list.dyn_ref::<HtmlElement>() {
            l.set_onclick(Some(pick.as_ref().unchecked_ref()));
        }
        pick.forget();
        if !self
            .wait(&dlg, g::ASSIGN_OK, g::ASSIGN_CANCEL, None, true)
            .await
        {
            return None;
        }
        let user = chosen.borrow().clone();
        (!user.is_empty()).then_some(user)
    }

    fn open_code(&self) {
        use group::ids as g;
        if let Some(i) = by_id::<HtmlInputElement>(&self.doc, g::CODE_INPUT) {
            i.set_value("");
        }
        set_hidden(&self.doc, g::CODE_ERROR, true);
        if let Some(dlg) = by_id::<HtmlDialogElement>(&self.doc, g::CODE_DIALOG) {
            let _ = dlg.show_modal();
        }
    }

    async fn next_code(&self, error: Option<&str>) -> Option<String> {
        use group::ids as g;
        if let Some(text) = error {
            set_text(&self.doc, g::CODE_ERROR, text);
            set_hidden(&self.doc, g::CODE_ERROR, false);
        }
        let dlg = by_id::<HtmlDialogElement>(&self.doc, g::CODE_DIALOG)?;
        if !dlg.open() {
            return None;
        }
        if !self
            .wait(&dlg, g::CODE_OK, g::CODE_CANCEL, Some(g::CODE_INPUT), false)
            .await
        {
            return None;
        }
        by_id::<HtmlInputElement>(&self.doc, g::CODE_INPUT).map(|i| i.value())
    }

    fn close_code(&self) {
        if let Some(dlg) = by_id::<HtmlDialogElement>(&self.doc, group::ids::CODE_DIALOG) {
            dlg.close();
        }
    }

    fn show_master_settings(&self, xp: &str, record_strikes: bool) {
        use group::ids as g;
        set_hidden(&self.doc, g::XP_SECTION, false);
        set_hidden(&self.doc, g::STRIKES_SECTION, false);
        if let Some(i) = by_id::<HtmlInputElement>(&self.doc, g::XP_INPUT) {
            i.set_value(xp);
        }
        self.set_record_strikes(record_strikes);
    }

    fn show_limits(&self, values: &[String; 3]) {
        use group::ids as g;
        set_hidden(&self.doc, g::LIMITS_BOX, false);
        for (id, text) in g::LIMIT_INPUTS.iter().zip(values) {
            if let Some(i) = by_id::<HtmlInputElement>(&self.doc, id) {
                i.set_value(text);
            }
        }
    }

    fn set_record_strikes(&self, on: bool) {
        if let Some(i) = by_id::<HtmlInputElement>(&self.doc, group::ids::STRIKES_BOX) {
            i.set_checked(on);
        }
    }

    fn flash(&self, id: &str, text: &str, ms: u32) {
        let Some(e) = self.doc.get_element_by_id(id) else {
            return;
        };
        e.set_text_content(Some(text));
        let back = Closure::once_into_js(move || e.set_text_content(Some("")));
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                back.unchecked_ref(),
                i32::try_from(ms).unwrap_or(i32::MAX),
            );
    }
}

impl DomPage {
    /// Espera um diálogo fixo da página (os `.mesa-dlg` do Grupo): `true` no botão `ok` (ou no Enter do campo
    /// `enter`), `false` no "Cancelar", no Esc ou se fechar. `close_on_ok` fecha no `ok` (o do código fica aberto
    /// até dar certo). Os ouvintes são as propriedades `onclick`/`onclose`, trocadas a cada abertura, como o site.
    async fn wait(
        &self,
        dlg: &HtmlDialogElement,
        ok: &str,
        cancel: &str,
        enter: Option<&str>,
        close_on_ok: bool,
    ) -> bool {
        let doc = &self.doc;
        let (ok_b, cancel_b) = (
            by_id::<HtmlElement>(doc, ok),
            by_id::<HtmlElement>(doc, cancel),
        );
        let input = enter.and_then(|id| by_id::<HtmlInputElement>(doc, id));
        let done = Promise::new(&mut |resolve: Function, _| {
            let yes = {
                let (r, d) = (resolve.clone(), dlg.clone());
                Closure::<dyn FnMut(Event)>::new(move |_| {
                    let _ = r.call1(&JsValue::NULL, &JsValue::TRUE);
                    if close_on_ok {
                        d.close();
                    }
                })
            };
            // O `close` chega numa tarefa depois do `close()`: o de uma abertura anterior pode chegar com o diálogo
            // já reaberto, e não responde por esta (o diálogo aberto é a prova). Tarefa 110.
            let no = {
                let (r, d) = (resolve.clone(), dlg.clone());
                Closure::<dyn FnMut(Event)>::new(move |_| {
                    if d.open() {
                        return;
                    }
                    let _ = r.call1(&JsValue::NULL, &JsValue::FALSE);
                })
            };
            let shut = {
                let d = dlg.clone();
                Closure::<dyn FnMut(Event)>::new(move |_| d.close())
            };
            if let Some(b) = &ok_b {
                b.set_onclick(Some(yes.as_ref().unchecked_ref()));
            }
            if let Some(b) = &cancel_b {
                b.set_onclick(Some(shut.as_ref().unchecked_ref()));
            }
            dlg.set_onclose(Some(no.as_ref().unchecked_ref()));
            if let Some(i) = &input {
                let r = resolve.clone();
                let key = Closure::<dyn FnMut(KeyboardEvent)>::new(move |e: KeyboardEvent| {
                    if e.key() == "Enter" {
                        e.prevent_default();
                        let _ = r.call1(&JsValue::NULL, &JsValue::TRUE);
                    }
                });
                i.set_onkeydown(Some(key.as_ref().unchecked_ref()));
                key.forget();
            }
            yes.forget();
            no.forget();
            shut.forget();
        });
        if !dlg.open() && dlg.show_modal().is_err() {
            return false;
        }
        JsFuture::from(done).await.is_ok_and(|v| v.is_truthy())
    }

    /// `copiarTexto(texto, origem, fonte)`: copia; sem a área de transferência, seleciona a `fonte`. A `origem`
    /// pisca "✓", "Ctrl+C" ou "✕". Devolve se copiou.
    async fn copy_text(
        &self,
        text: &str,
        origin: Option<&HtmlElement>,
        source: Option<&Element>,
    ) -> bool {
        let copied = JsFuture::from(self.window.navigator().clipboard().write_text(text))
            .await
            .is_ok();
        let mut flash = if copied { "✓" } else { "✕" };
        if !copied
            && let (Some(src), Ok(Some(sel)), Ok(range)) =
                (source, self.window.get_selection(), self.doc.create_range())
            && range.select_node_contents(src).is_ok()
        {
            let _ = sel.remove_all_ranges();
            let _ = sel.add_range(&range);
            flash = "Ctrl+C";
        }
        if let Some(b) = origin {
            let before = b.text_content().unwrap_or_default();
            b.set_text_content(Some(flash));
            let b = b.clone();
            let back = Closure::once_into_js(move || b.set_text_content(Some(&before)));
            let _ = self
                .window
                .set_timeout_with_callback_and_timeout_and_arguments_0(back.unchecked_ref(), 1400);
        }
        copied
    }

    /// O texto do `[data-fb]` da vaga por 1,6 s (o `piscar` do Grupo).
    fn blink(&self, id: &str, text: &str) {
        let Some(grid) = self.doc.get_element_by_id(group::ids::GRID) else {
            return;
        };
        let Ok(Some(fb)) =
            grid.query_selector(&format!("[data-fb=\"{}\"]", id.replace(['"', '\\'], "")))
        else {
            return;
        };
        fb.set_text_content(Some(text));
        let back = Closure::once_into_js(move || fb.set_text_content(Some("")));
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(back.unchecked_ref(), 1600);
    }
}

/// Os cliques do Grupo: um ouvinte na grade e um na lista de membros (sobrevivem à repintura), mais os botões fixos.
fn wire_group<A: GroupApi + 'static>(
    doc: &Document,
    page: &Rc<DomPage>,
    api: &Rc<A>,
    state: &Rc<GroupState>,
) {
    let run = {
        let (p, a, s) = (Rc::clone(page), Rc::clone(api), Rc::clone(state));
        move |c: group::GroupClick| {
            let (p, a, s) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&s));
            spawn_local(async move { group::act(&*p, &*a, &s, c).await });
        }
    };
    for box_id in [group::ids::GRID, group::ids::MEMBERS] {
        let (run, p) = (run.clone(), Rc::clone(page));
        let Some(container) = doc.get_element_by_id(box_id) else {
            continue;
        };
        on(&container, "click", move |e| {
            let Some(b) = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest("button").ok().flatten())
            else {
                return;
            };
            let attr = |n: &str| b.get_attribute(n);
            // copiar o código e o link da vaga são só da página
            if let Some(code) = attr("data-copcod") {
                let p = Rc::clone(&p);
                let source = b
                    .closest(".vg-cod")
                    .ok()
                    .flatten()
                    .and_then(|v| v.query_selector("code").ok().flatten());
                let origin = b.clone().dyn_into::<HtmlElement>().ok();
                spawn_local(async move {
                    p.copy_text(&code, origin.as_ref(), source.as_ref()).await;
                });
                return;
            }
            if let Some(id) = attr("data-coplink") {
                let p = Rc::clone(&p);
                let origin = b.clone().dyn_into::<HtmlElement>().ok();
                spawn_local(async move {
                    let href = p.window.location().origin().ok().and_then(|o| {
                        Url::new_with_base(&group::sheet_url(&p.base, &id), &o)
                            .ok()
                            .map(|u| u.href())
                    });
                    let ok = match href {
                        Some(h) => p.copy_text(&h, origin.as_ref(), None).await,
                        None => false,
                    };
                    p.blink(
                        &id,
                        if ok {
                            "link copiado"
                        } else {
                            "não consegui copiar"
                        },
                    );
                });
                return;
            }
            if let Some(c) = group::click_of(attr) {
                run(c);
            }
        });
    }
    let r = run.clone();
    click(doc, group::ids::NEW_SLOT, move |_| {
        r(group::GroupClick::NewSlot)
    });
    let r = run.clone();
    click(doc, group::ids::CLAIM_CODE, move |_| {
        r(group::GroupClick::ClaimByCode)
    });
    // o XP inicial e a caixa de gravar (só o mestre os vê)
    let (r, d) = (run.clone(), doc.clone());
    click(doc, group::ids::XP_SAVE, move |_| {
        let raw = by_id::<HtmlInputElement>(&d, group::ids::XP_INPUT)
            .map(|i| i.value())
            .unwrap_or_default();
        r(group::GroupClick::SaveXp { raw });
    });
    let (r, d) = (run.clone(), doc.clone());
    click(doc, group::ids::LIMITS_SAVE, move |_| {
        // o campo numérico com texto que não é número entrega vazio: sem isto, ele apagaria o limite
        let raw = group::ids::LIMIT_INPUTS.map(|id| {
            by_id::<HtmlInputElement>(&d, id).map_or_else(String::new, |i| {
                if i.validity().bad_input() {
                    "?".to_owned()
                } else {
                    i.value()
                }
            })
        });
        r(group::GroupClick::SaveLimits { raw });
    });
    if let Some(boxed) = by_id::<HtmlInputElement>(doc, group::ids::STRIKES_BOX) {
        let b = boxed.clone();
        on(&boxed, "change", move |_| {
            run(group::GroupClick::RecordStrikes { on: b.checked() });
        });
    }
}

fn click(doc: &Document, id: &str, f: impl FnMut(Event) + 'static) {
    if let Some(e) = doc.get_element_by_id(id) {
        on(&e, "click", f);
    }
}

/// O `?id=` do endereço (`URLSearchParams.get('id')`).
fn table_id(window: &Window) -> Option<String> {
    let search = window.location().search().ok()?;
    UrlSearchParams::new_with_str(&search).ok()?.get("id")
}

/// Monta o cabeçalho da mesa: abre a mesa do `?id=` para a aba `tab` (`escudo`, `grupo`...) com `api`, desenha e
/// liga os botões. `base` é o caminho base do site (`/centelha/`). Devolve o cabeçalho quando a mesa abriu, para o
/// corpo da aba seguir (o Diário, por exemplo); sem a página da mesa não faz nada.
pub async fn montar<A: TableApi + 'static>(
    doc: &Document,
    base: &str,
    tab: &str,
    api: Rc<A>,
) -> Option<super::Header> {
    let window = web_sys::window()?;
    doc.get_element_by_id(ids::LOADING)?;
    let id = table_id(&window);
    let page = Rc::new(DomPage {
        window,
        doc: doc.clone(),
        base: base.to_owned(),
    });
    let base = Rc::new(base.to_owned());
    let header = super::open(&*page, &*api, &base, id.as_deref(), tab).await?;
    let opened = header.clone();
    let master = header.table.is_master;
    let header = Rc::new(RefCell::new(header));
    if master {
        // copiar clicando no botão OU no próprio código, como no site atual
        for target in [ids::COPY, ids::CODE] {
            let (p, h) = (Rc::clone(&page), Rc::clone(&header));
            click(doc, target, move |_| {
                let (p, h) = (Rc::clone(&p), Rc::clone(&h));
                spawn_local(async move { super::copy_code(&*p, &h).await });
            });
        }
        let (p, a, b, h) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&base),
            Rc::clone(&header),
        );
        click(doc, ids::REGENERATE, move |_| {
            let (p, a, b, h) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b), Rc::clone(&h));
            spawn_local(async move { super::regenerate(&*p, &*a, &b, &h).await });
        });
        let (p, a, b, h) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&base),
            Rc::clone(&header),
        );
        click(doc, ids::EDIT, move |_| {
            let (p, a, b, h) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b), Rc::clone(&h));
            spawn_local(async move { super::edit(&*p, &*a, &b, &h).await });
        });
    } else {
        let (p, a, b, h) = (
            Rc::clone(&page),
            Rc::clone(&api),
            Rc::clone(&base),
            Rc::clone(&header),
        );
        click(doc, ids::LEAVE, move |_| {
            let (p, a, b, h) = (Rc::clone(&p), Rc::clone(&a), Rc::clone(&b), Rc::clone(&h));
            spawn_local(async move { super::leave(&*p, &*a, &b, &h).await });
        });
    }
    Some(opened)
}

/// Monta o corpo da aba Grupo (F6) depois do cabeçalho: `table` é a mesa aberta ([`montar`] a devolve), `api` a
/// leitura e as mudanças do Grupo. Separado do cabeçalho para o Grupo poder morar num pacote próprio, carregado só
/// em `mesa/grupo` (ADR 0010); sem a grade do Grupo na página não faz nada.
pub async fn montar_grupo<A: GroupApi + 'static>(
    doc: &Document,
    base: &str,
    table: &OpenedTable,
    api: Rc<A>,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if doc.get_element_by_id(group::ids::GRID).is_none() {
        return;
    }
    let page = Rc::new(DomPage {
        window,
        doc: doc.clone(),
        base: base.to_owned(),
    });
    let href = group::new_character_href(base, &table.id);
    let p = Rc::clone(&page);
    click(doc, group::ids::NEW_CHARACTER, move |_| p.go(&href));
    let ctx = group::group_context(table, base);
    let state = Rc::new(GroupState::new(ctx));
    wire_group(doc, &page, &api, &state);
    group::load_group(&*page, &*api, &state).await;
}
