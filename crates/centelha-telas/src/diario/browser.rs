//! O Diário no navegador: implementa [`Page`] com o DOM e, a cada lista escrita, liga os campos (o `autoSalvar` do
//! site atual: espera 700 ms sem digitar, grava e mostra "Salvo" por 1,1 s), as caixas de publicar e compartilhar
//! e os botões de excluir. Os diálogos são os do site (`ui_dialog`), nunca os do navegador. Nada aqui decide o que
//! mostrar nem o que gravar.

use std::rc::{Rc, Weak};

use centelha_supabase::{
    DIARY_DEBOUNCE_MS, DIARY_SAVED_MS, DiaryApi, DiaryContext, DiaryEdit, SAVED_LABEL,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Document, Element, HtmlElement, HtmlInputElement, HtmlTextAreaElement, Window};

use crate::dom::{Debounce, listen, ms};
use crate::ui_dialog::{self, Dialog};

use super::{List, Page, create, delete, edit, ids};

struct DomPage<A> {
    window: Window,
    doc: Document,
    base: String,
    ctx: DiaryContext,
    api: Rc<A>,
    /// A própria página, para os eventos dos cartões chamarem a tela com ela.
    me: Weak<Self>,
}

/// O que muda de uma lista para a outra nos cartões.
struct Card {
    selector: &'static str,
    id_attr: &'static str,
    saved: &'static str,
    visible: &'static str,
    remove: &'static str,
}

const SESSION_CARD: Card = Card {
    selector: ".ss-card[data-ss]",
    id_attr: "data-ss",
    saved: ".ss-salvo",
    visible: ".ss-vis",
    remove: ".ss-rm",
};

const NOTE_CARD: Card = Card {
    selector: ".nt-card[data-nt]",
    id_attr: "data-nt",
    saved: ".nt-salvo",
    visible: ".nt-vis",
    remove: ".nt-rm",
};

/// O valor de um campo do cartão (`<input>` ou `<textarea>`).
fn value_of(e: &Element) -> String {
    if let Some(i) = e.dyn_ref::<HtmlInputElement>() {
        return i.value();
    }
    e.dyn_ref::<HtmlTextAreaElement>()
        .map(HtmlTextAreaElement::value)
        .unwrap_or_default()
}

/// A data de hoje em UTC (`new Date().toISOString().slice(0, 10)`).
fn today() -> String {
    let iso: String = js_sys::Date::new_0().to_iso_string().into();
    iso.chars().take(10).collect()
}

impl<A: DiaryApi + 'static> DomPage<A> {
    fn me(&self) -> Option<Rc<Self>> {
        self.me.upgrade()
    }

    /// "+ nova sessão" ou "+ nova nota", depois de o botão nascer.
    fn wire_new(&self, button: &str, list: List) {
        let (Some(b), Some(me)) = (self.doc.get_element_by_id(button), self.me()) else {
            return;
        };
        listen(&b, "click", move |_| {
            let me = Rc::clone(&me);
            spawn_local(async move {
                let p = &*me;
                create(p, &*p.api, &p.base, &p.ctx, list, &today()).await;
            });
        });
    }

    /// Liga cada cartão da lista que acabou de ser escrita.
    fn wire_cards(&self, list: List) {
        let (box_id, card) = match list {
            List::Sessions => (ids::SESSIONS, &SESSION_CARD),
            List::Notes => (ids::NOTES, &NOTE_CARD),
        };
        let Some(me) = self.me() else {
            return;
        };
        let Some(cards) = self
            .doc
            .get_element_by_id(box_id)
            .and_then(|b| b.query_selector_all(card.selector).ok())
        else {
            return;
        };
        for i in 0..cards.length() {
            let Some(el) = cards.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                continue;
            };
            let Some(id) = el.get_attribute(card.id_attr) else {
                continue;
            };
            let saved = el.query_selector(card.saved).ok().flatten();
            if let Ok(fields) = el.query_selector_all("[data-k]") {
                for j in 0..fields.length() {
                    let Some(field) = fields.item(j).and_then(|n| n.dyn_into::<Element>().ok())
                    else {
                        continue;
                    };
                    self.wire_field(&me, list, &id, field, saved.clone());
                }
            }
            if let Some(check) = el
                .query_selector(card.visible)
                .ok()
                .flatten()
                .and_then(|c| c.dyn_into::<HtmlInputElement>().ok())
            {
                let (me, id, el) = (Rc::clone(&me), id.clone(), el.clone());
                let target = check.clone();
                listen(&target, "change", move |_| {
                    let on = check.checked();
                    let change = match list {
                        List::Sessions => DiaryEdit::SessionVisible { id: id.clone(), on },
                        List::Notes => DiaryEdit::NoteVisible { id: id.clone(), on },
                    };
                    let (me, el) = (Rc::clone(&me), el.clone());
                    spawn_local(async move {
                        let p = &*me;
                        if edit(p, &*p.api, &p.base, &change).await {
                            let _ = el.class_list().toggle_with_force("privada", !on);
                        }
                    });
                });
            }
            if let Some(rm) = el.query_selector(card.remove).ok().flatten() {
                let (me, id) = (Rc::clone(&me), id.clone());
                listen(&rm, "click", move |_| {
                    let (me, id) = (Rc::clone(&me), id.clone());
                    spawn_local(async move {
                        let p = &*me;
                        delete(p, &*p.api, &p.base, &p.ctx, list, &id).await;
                    });
                });
            }
        }
    }

    /// O `autoSalvar` de um campo: a cada tecla a espera recomeça; no fim grava o valor de agora.
    fn wire_field(
        &self,
        me: &Rc<Self>,
        list: List,
        id: &str,
        field: Element,
        saved: Option<Element>,
    ) {
        let Some(key) = field.get_attribute("data-k") else {
            return;
        };
        let wait = Debounce::new(&self.window, DIARY_DEBOUNCE_MS);
        let (me, id, target) = (Rc::clone(me), id.to_owned(), field.clone());
        listen(&target, "input", move |_| {
            let (me, id, key, field, saved) = (
                Rc::clone(&me),
                id.clone(),
                key.clone(),
                field.clone(),
                saved.clone(),
            );
            wait.call(move || {
                let typed = value_of(&field);
                let change = match list {
                    List::Sessions => DiaryEdit::SessionField { id, key, typed },
                    List::Notes => DiaryEdit::NoteField { id, key, typed },
                };
                spawn_local(async move {
                    let p = &*me;
                    if edit(p, &*p.api, &p.base, &change).await
                        && let Some(s) = saved
                    {
                        p.saved(&s);
                    }
                });
            });
        });
    }

    /// "Salvo" por 1,1 s (cada gravação marca a sua limpeza, como no site atual).
    fn saved(&self, el: &Element) {
        el.set_text_content(Some(SAVED_LABEL));
        let el = el.clone();
        let clear = Closure::once_into_js(move || el.set_text_content(Some("")));
        let _ = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                clear.unchecked_ref(),
                ms(DIARY_SAVED_MS),
            );
    }
}

impl<A: DiaryApi + 'static> Page for DomPage<A> {
    fn html(&self, id: &str, html: &str) {
        let Some(e) = self.doc.get_element_by_id(id) else {
            return;
        };
        e.set_inner_html(html);
        match id {
            ids::SESSIONS => self.wire_cards(List::Sessions),
            ids::NOTES => self.wire_cards(List::Notes),
            ids::SESSIONS_ACTIONS => self.wire_new(ids::NEW_SESSION, List::Sessions),
            ids::NOTES_ACTIONS => self.wire_new(ids::NEW_NOTE, List::Notes),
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

/// Monta o Diário depois do cabeçalho da mesa: `ctx` é a mesa aberta e o papel de quem vê. Sem a página do Diário
/// não faz nada.
pub async fn montar<A: DiaryApi + 'static>(
    doc: &Document,
    base: &str,
    ctx: DiaryContext,
    api: Rc<A>,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if doc.get_element_by_id(ids::SESSIONS).is_none() {
        return;
    }
    let page = Rc::new_cyclic(|me| DomPage {
        window,
        doc: doc.clone(),
        base: base.to_owned(),
        ctx,
        api,
        me: me.clone(),
    });
    let p = &*page;
    super::open(p, &*p.api, &p.base, &p.ctx).await;
}
