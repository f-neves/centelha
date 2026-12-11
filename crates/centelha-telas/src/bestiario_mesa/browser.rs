//! A janela no navegador: acha os elementos que a página já tem, preenche, abre e liga os botões.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use centelha_supabase::{
    MasterTables, Remote, TableCreaturesApi, accounts_off_notice, no_tables_notice, sign_in_prompt,
    sign_in_url,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Document, Element, Event, HtmlDialogElement, HtmlElement, HtmlInputElement};

use super::{DONE_TITLE, changes, done_text, ids, list_html, subtitle, title};
use crate::UNREACHABLE_TEXT;
use crate::ui_dialog::{Dialog, open};

thread_local! {
    /// A janela está carregando, aberta ou gravando: outro clique não começa outra.
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Solta a trava quando o fluxo acaba, por qualquer caminho.
struct Busy;

impl Busy {
    fn take() -> Option<Self> {
        (!BUSY.replace(true)).then_some(Self)
    }
}

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.set(false);
    }
}

/// O `uiAviso`.
async fn notice(doc: &Document, title: &str, message: &str) {
    let _ = open(
        doc,
        &Dialog {
            title,
            message: Some(message),
            field: None,
            ok: "Entendi",
            cancel: None,
            danger: false,
        },
    )
    .await;
}

/// O `uiErro`.
async fn error(doc: &Document, message: &str) {
    let _ = open(
        doc,
        &Dialog {
            title: "Erro",
            message: Some(message),
            field: None,
            ok: "Fechar",
            cancel: None,
            danger: true,
        },
    )
    .await;
}

/// Sem sessão: a pergunta, e o "Entrar" leva à página de entrar.
async fn sign_in(doc: &Document, base: &str) {
    let p = sign_in_prompt();
    let answer = open(
        doc,
        &Dialog {
            title: p.title,
            message: Some(p.message),
            field: None,
            ok: p.confirm,
            cancel: Some("Cancelar"),
            danger: false,
        },
    )
    .await;
    if answer.is_some()
        && let Some(w) = web_sys::window()
    {
        let _ = w.location().set_href(&sign_in_url(base));
    }
}

/// As caixas no "Salvar": o `id` da mesa e se ficou marcada.
type Picked = Vec<(String, bool)>;

/// As fatias de texto de uma lista.
fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

fn by_id<T: JsCast>(doc: &Document, id: &str) -> Option<T> {
    doc.get_element_by_id(id)?.dyn_into::<T>().ok()
}

/// As caixas das mesas, com o `id` e se estão marcadas.
fn boxes(list: &Element) -> Vec<HtmlInputElement> {
    let Ok(nodes) = list.query_selector_all("[data-mesa]") else {
        return Vec::new();
    };
    (0..nodes.length())
        .filter_map(|i| nodes.get(i)?.dyn_into::<HtmlInputElement>().ok())
        .collect()
}

/// "Todas as mesas" marcada só quando todas estão.
fn sync_all(doc: &Document, list: &Element) {
    if let Some(all) = by_id::<HtmlInputElement>(doc, ids::ALL) {
        all.set_checked(boxes(list).iter().all(HtmlInputElement::checked));
    }
}

/// Abre a janela já preenchida e espera: `Some` com as caixas no "Salvar", `None` quando ela fecha de outro jeito
/// ("Cancelar", `Esc`).
async fn choose(doc: &Document, dlg: &HtmlDialogElement, list: &HtmlElement) -> Option<Picked> {
    let cancel = by_id::<HtmlElement>(doc, ids::CANCEL)?;
    let save = by_id::<HtmlElement>(doc, ids::SAVE)?;
    let chosen: Rc<RefCell<Option<Picked>>> = Rc::new(RefCell::new(None));

    let (d, l) = (doc.clone(), list.clone());
    let on_change = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        let target = e
            .target()
            .and_then(|t| t.dyn_into::<HtmlInputElement>().ok());
        match target {
            Some(all) if all.id() == ids::ALL => {
                for b in boxes(&l) {
                    b.set_checked(all.checked());
                }
            }
            _ => sync_all(&d, &l),
        }
    });
    let dc = dlg.clone();
    let on_cancel = Closure::<dyn FnMut(Event)>::new(move |_| dc.close());
    let (dc, l, c) = (dlg.clone(), list.clone(), Rc::clone(&chosen));
    let on_save = Closure::<dyn FnMut(Event)>::new(move |_| {
        let picked = boxes(&l)
            .iter()
            .map(|b| {
                (
                    b.get_attribute("data-mesa").unwrap_or_default(),
                    b.checked(),
                )
            })
            .collect();
        *c.borrow_mut() = Some(picked);
        dc.close();
    });
    // As propriedades `on...` trocam o ouvinte da abertura anterior, como no site atual; no fim, elas se
    // desligam antes de as funções saírem da memória.
    list.set_onchange(Some(on_change.as_ref().unchecked_ref()));
    cancel.set_onclick(Some(on_cancel.as_ref().unchecked_ref()));
    save.set_onclick(Some(on_save.as_ref().unchecked_ref()));
    let closed = js_sys::Promise::new(&mut |resolve, _| {
        let done = Closure::once_into_js(move || {
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        });
        dlg.set_onclose(Some(done.unchecked_ref()));
    });
    sync_all(doc, list);
    let release = || {
        dlg.set_onclose(None);
        list.set_onchange(None);
        cancel.set_onclick(None);
        save.set_onclick(None);
    };
    // a janela que não abriu nunca fecha: sem isto a espera não acabava e o clique seguinte ficava preso
    if dlg.show_modal().is_err() {
        release();
        return None;
    }
    let _ = JsFuture::from(closed).await;
    release();
    drop((on_change, on_cancel, on_save));
    chosen.borrow_mut().take()
}

/// O clique em "Adicionar à Mesa" da criatura `creature_id` (o nome vai no título e no aviso). `api` é `None`
/// quando o site foi montado sem a conta.
pub async fn abrir<A: TableCreaturesApi>(
    doc: &Document,
    base: &str,
    api: Option<&A>,
    creature_id: &str,
    name: &str,
) {
    let Some(dlg) = by_id::<HtmlDialogElement>(doc, ids::DIALOG) else {
        return;
    };
    let Some(_busy) = Busy::take() else {
        return;
    };
    if dlg.open() {
        return;
    }
    let Some(api) = api else {
        let n = accounts_off_notice();
        notice(doc, n.title, n.message).await;
        return;
    };
    let (tables, inside) = match api.master_tables(creature_id).await {
        Remote::NoSession => return sign_in(doc, base).await,
        Remote::Unreachable => return error(doc, UNREACHABLE_TEXT).await,
        Remote::Ready(MasterTables::Failed(t)) => return error(doc, &t).await,
        Remote::Ready(MasterTables::Read { tables, inside }) => (tables, inside),
    };
    if tables.is_empty() {
        let n = no_tables_notice();
        return notice(doc, n.title, n.message).await;
    }
    let Some(list) = by_id::<HtmlElement>(doc, ids::LIST) else {
        return;
    };
    if let Some(t) = doc.get_element_by_id(ids::TITLE) {
        t.set_text_content(Some(&title(name)));
    }
    if let Some(s) = doc.get_element_by_id(ids::SUBTITLE) {
        s.set_text_content(Some(subtitle(tables.len())));
    }
    if let Some(n) = by_id::<HtmlElement>(doc, ids::NOTE) {
        n.set_hidden(inside.is_empty());
    }
    list.set_inner_html(&list_html(&tables, &inside));
    let Some(picked) = choose(doc, &dlg, &list).await else {
        return;
    };
    let (add, remove) = changes(&picked, &inside);
    if add.is_empty() && remove.is_empty() {
        return;
    }
    match api
        .save_creature_tables(creature_id, &strs(&add), &strs(&remove))
        .await
    {
        Remote::NoSession => sign_in(doc, base).await,
        Remote::Unreachable => error(doc, UNREACHABLE_TEXT).await,
        Remote::Ready(Err(t)) => error(doc, &t).await,
        Remote::Ready(Ok(())) => {
            notice(doc, DONE_TITLE, &done_text(name, &tables, &add, &remove)).await;
        }
    }
}
