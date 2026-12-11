//! O Escudo no navegador: implementa [`Page`] com o DOM, liga o botão "Ajustar", as opções e as caixas do painel e
//! os botões dele (uma vez só, na montagem; as opções nascem a cada abertura e chegam pelo `change` que sobe até a
//! caixa delas). O erro é o diálogo do site (`ui_dialog`), nunca o do navegador. Nada aqui decide o que mostrar
//! nem o que gravar.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use centelha_supabase::{ShieldApi, ShieldContext};
use js_sys::{Function, Promise};
use serde_json::Value;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, HtmlAnchorElement, HtmlDialogElement, HtmlElement, HtmlInputElement, Window,
};

use crate::dom::listen;
use crate::ui_dialog::{self, Dialog};

use super::{Page, Panel, ids, open, open_panel, save};

struct DomPage<A> {
    window: Window,
    doc: Document,
    base: String,
    ctx: ShieldContext,
    api: Rc<A>,
    /// O `mesas.revelar` de agora (muda quando o painel grava).
    reveal: RefCell<Value>,
    /// O painel aberto por último.
    panel: RefCell<Option<Panel>>,
    me: Weak<Self>,
}

fn by_id<T: JsCast>(doc: &Document, id: &str) -> Option<T> {
    doc.get_element_by_id(id)?.dyn_into::<T>().ok()
}

impl<A: ShieldApi + 'static> DomPage<A> {
    fn me(&self) -> Option<Rc<Self>> {
        self.me.upgrade()
    }

    /// Mexe no painel guardado e mostra o resultado nas caixas.
    fn change_panel(&self, f: impl FnOnce(&mut Panel)) {
        let mut slot = self.panel.borrow_mut();
        if let Some(p) = slot.as_mut() {
            f(p);
            self.panel(p);
        }
    }

    /// Liga o botão, as opções, as caixas e os botões do painel.
    fn wire(&self) {
        let Some(me) = self.me() else {
            return;
        };
        if let Some(b) = self.doc.get_element_by_id(ids::OPEN_PANEL) {
            let me = Rc::clone(&me);
            listen(&b, "click", move |_| {
                let me = Rc::clone(&me);
                spawn_local(async move {
                    let p = &*me;
                    let reveal = p.reveal.borrow().clone();
                    open_panel(p, &*p.api, &p.base, &p.ctx, &reveal, |panel| {
                        *p.panel.borrow_mut() = Some(panel);
                    })
                    .await;
                });
            });
        }
        // as opções: o `change` de um rádio sobe até a caixa dele
        for box_id in [ids::ENEMIES, ids::SHEETS] {
            let Some(b) = self.doc.get_element_by_id(box_id) else {
                continue;
            };
            let me = Rc::clone(&me);
            listen(&b, "change", move |e| {
                let Some(input) = e
                    .target()
                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                if input.checked() {
                    let (name, value) = (input.name(), input.value());
                    me.change_panel(|p| p.choose(&name, &value));
                }
            });
        }
        for id in [
            ids::STATS,
            ids::CONDITIONS,
            ids::STATUS,
            ids::LIFE,
            ids::ENERGY,
        ] {
            let Some(input) = by_id::<HtmlInputElement>(&self.doc, id) else {
                continue;
            };
            let me = Rc::clone(&me);
            let target = input.clone();
            listen(&target, "change", move |_| {
                let on = input.checked();
                me.change_panel(|p| p.mark(id, on));
            });
        }
        if let Some(b) = self.doc.get_element_by_id(ids::CANCEL) {
            let me = Rc::clone(&me);
            listen(&b, "click", move |_| me.panel_open(false));
        }
        if let Some(b) = self.doc.get_element_by_id(ids::SAVE) {
            listen(&b, "click", move |_| {
                let me = Rc::clone(&me);
                spawn_local(async move {
                    let p = &*me;
                    let Some(panel) = p.panel.borrow().clone() else {
                        return;
                    };
                    if let Some(new) = save(p, &*p.api, &p.base, &p.ctx, &panel).await {
                        *p.reveal.borrow_mut() = new;
                    }
                });
            });
        }
    }
}

impl<A: ShieldApi + 'static> Page for DomPage<A> {
    fn html(&self, id: &str, html: &str) {
        if let Some(e) = self.doc.get_element_by_id(id) {
            e.set_inner_html(html);
        }
    }

    fn href(&self, id: &str, url: &str) {
        if let Some(a) = by_id::<HtmlAnchorElement>(&self.doc, id) {
            a.set_href(url);
        }
    }

    async fn sheet_summaries(&self, sheets: &str) -> Option<String> {
        // o carregador global que o módulo da página define (o mesmo de `mesas/` e do Grupo)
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

    fn panel(&self, panel: &Panel) {
        for (id, checked, locked) in panel.boxes() {
            let Some(input) = by_id::<HtmlInputElement>(&self.doc, id) else {
                continue;
            };
            input.set_checked(checked);
            input.set_disabled(locked);
            if let Ok(Some(label)) = input.closest("label") {
                let _ = label.class_list().toggle_with_force("travada", locked);
            }
        }
        if let Some(e) = by_id::<HtmlElement>(&self.doc, ids::NOTICE) {
            e.set_hidden(!panel.locked());
        }
    }

    fn panel_open(&self, open: bool) {
        let Some(dlg) = by_id::<HtmlDialogElement>(&self.doc, ids::PANEL) else {
            return;
        };
        if open {
            if !dlg.open() {
                let _ = dlg.show_modal();
            }
        } else {
            dlg.close();
        }
    }

    fn error(&self, text: &str) {
        let doc = self.doc.clone();
        let text = text.to_owned();
        spawn_local(async move {
            let d = Dialog {
                title: "Erro",
                message: Some(&text),
                field: None,
                ok: "Fechar",
                cancel: None,
                danger: true,
            };
            let _ = ui_dialog::open(&doc, &d).await;
        });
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

/// Monta o Escudo depois do cabeçalho da mesa: `ctx` é a mesa aberta, `reveal` o `mesas.revelar` dela. Sem a
/// página do Escudo não faz nada.
pub async fn montar<A: ShieldApi + 'static>(
    doc: &Document,
    base: &str,
    ctx: ShieldContext,
    reveal: Value,
    api: Rc<A>,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if doc.get_element_by_id(ids::GROUP).is_none() {
        return;
    }
    let page = Rc::new_cyclic(|me| DomPage {
        window,
        doc: doc.clone(),
        base: base.to_owned(),
        ctx,
        api,
        reveal: RefCell::new(reveal),
        panel: RefCell::new(None),
        me: me.clone(),
    });
    page.wire();
    let p = &*page;
    let reveal = p.reveal.borrow().clone();
    open(p, &*p.api, &p.base, &p.ctx, &reveal).await;
}
