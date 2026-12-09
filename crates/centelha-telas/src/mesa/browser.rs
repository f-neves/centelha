//! O cabeçalho da mesa no navegador: acha os elementos de [`ids`], implementa [`Page`] com eles, abre os diálogos
//! (um `<dialog>` nativo com `showModal`, no visual `.ui-dlg` do site, sem `alert`, `confirm` nem `prompt`) e
//! liga os botões ao fluxo de [`super`]. Nada aqui decide o que mostrar.

use std::cell::RefCell;
use std::rc::Rc;

use centelha_engine::sheet::{Catalog, SheetTables};
use centelha_supabase::{GroupApi, OpenedTable, TableApi};
use js_sys::{Function, Promise};
use wasm_bindgen::prelude::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Event, HtmlAnchorElement, HtmlDialogElement, HtmlElement, HtmlInputElement,
    HtmlTextAreaElement, UrlSearchParams, Window,
};

use super::group::{self, GroupPage, GroupView};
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
    async fn dialog(
        &self,
        title: &str,
        body: &str,
        ok: &str,
        danger: bool,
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
            "<form method=\"dialog\" class=\"ui-dlg-form\"><div class=\"ui-dlg-head\"><h2 class=\"ui-dlg-tit\">{title}</h2><button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button></div><div class=\"ui-dlg-corpo\">{body}</div><div class=\"ui-dlg-pe\"><button type=\"button\" class=\"btn ui-dlg-cancelar\">Cancelar</button><button type=\"submit\" value=\"ok\" class=\"btn {kind} ui-dlg-ok\">{ok}</button></div></form>",
            title = escape(title),
            ok = escape(ok),
            kind = if danger { "perigo" } else { "primary" },
        ));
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
        let _ = JsFuture::from(closed).await;
        let ok = dlg.return_value() == "ok";
        dlg.remove();
        (ok, Some(dlg))
    }
}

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
        self.dialog(q.title, &body, q.ok, q.danger).await.0
    }

    async fn edit_form(&self, name: &str, description: &str) -> Option<(String, String)> {
        use centelha_supabase::table_dialogs as d;
        let body = format!(
            "<label class=\"ui-dlg-campo\" for=\"uidlg-c0\"><span class=\"ui-dlg-rot\">{nl}</span><input id=\"uidlg-c0\" name=\"nome\" type=\"text\" value=\"{name}\" required /></label><label class=\"ui-dlg-campo\" for=\"uidlg-c1\"><span class=\"ui-dlg-rot\">{dl}</span><textarea id=\"uidlg-c1\" name=\"descricao\" rows=\"4\" placeholder=\"{ph}\">{desc}</textarea></label>",
            nl = escape(d::EDIT_NAME_LABEL),
            name = escape(name),
            dl = escape(d::EDIT_DESCRIPTION_LABEL),
            ph = escape(d::EDIT_DESCRIPTION_PLACEHOLDER),
            desc = escape(description),
        );
        match self.dialog(d::EDIT_TITLE, &body, "OK", false).await {
            (true, Some(dlg)) => Some((field(&dlg, "nome"), field(&dlg, "descricao"))),
            _ => None,
        }
    }

    async fn alert(&self, text: &str) {
        let body = format!("<p class=\"ui-dlg-msg\">{}</p>", escape(text));
        let _ = self.dialog("Erro", &body, "OK", true).await;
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
}

/// As tabelas da ficha, dos `<script type="application/json">` da página (as mesmas da ficha).
fn sheet_tables(doc: &Document) -> Option<SheetTables> {
    let d = |id: &str| {
        doc.get_element_by_id(id)
            .and_then(|e| e.text_content())
            .unwrap_or_default()
    };
    Some(SheetTables::new(
        centelha_data::parse_sheet_rules(&d("ficha-regras")).ok()?,
        centelha_data::parse_ancestries(&d("ficha-racas")).ok()?,
        Catalog::from_json(
            &d("ficha-armas"),
            &d("ficha-armaduras"),
            &d("ficha-escudos"),
        )
        .ok()?,
    ))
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
/// liga os botões. `base` é o caminho base do site (`/centelha/`). Sem a página da mesa não faz nada.
pub async fn montar<A: TableApi + GroupApi + 'static>(
    doc: &Document,
    base: &str,
    tab: &str,
    api: A,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if doc.get_element_by_id(ids::LOADING).is_none() {
        return;
    }
    let id = table_id(&window);
    let page = Rc::new(DomPage {
        window,
        doc: doc.clone(),
        base: base.to_owned(),
    });
    let (api, base) = (Rc::new(api), Rc::new(base.to_owned()));
    let Some(header) = super::open(&*page, &*api, &base, id.as_deref(), tab).await else {
        return;
    };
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
    // o corpo da aba: só o Grupo tem, por ora
    if tab == "grupo" && doc.get_element_by_id(group::ids::GRID).is_some() {
        let table_id = header.borrow().table.id.clone();
        let href = group::new_character_href(&base, &table_id);
        let p = Rc::clone(&page);
        click(doc, group::ids::NEW_CHARACTER, move |_| p.go(&href));
        let ctx = group::group_context(&header.borrow().table, &base);
        let tables = sheet_tables(doc);
        group::load_group(&*page, &*api, tables.as_ref(), &ctx).await;
    }
}
