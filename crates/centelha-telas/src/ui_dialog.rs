//! Os diálogos do site atual (`lib/ui-dialog.ts`, o `montar`) para as telas do pacote da conta: o `uiConfirmar`, o
//! `uiPerguntar` e o `uiErro`, num `<dialog>` com as classes `ui-dlg` do site (o CSS já está no `site.css`). Nunca
//! o `alert`, o `confirm` ou o `prompt` do navegador.
//!
//! Como no `montar`: o ✕ e o "Cancelar" fecham sem resposta; o clique no fundo fecha se o botão também desceu no
//! fundo (`fecharNoFundo`); o foco vai para o campo (com o texto selecionado) ou para o primeiro botão do pé; o
//! texto do campo volta sem os espaços das bordas. Fica de fora o arrastar pela cabeça.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Document, Event, EventTarget, HtmlDialogElement, HtmlElement, HtmlTextAreaElement};

use crate::escape;

/// O campo de texto do `uiPerguntar`.
pub(crate) struct Field<'a> {
    pub label: &'a str,
    pub value: &'a str,
    pub placeholder: &'a str,
    /// `longo`: um `<textarea>` no lugar do `<input>`.
    pub long: bool,
}

/// Um diálogo (o `Cfg` do `montar`, só com o que as telas usam).
pub(crate) struct Dialog<'a> {
    pub title: &'a str,
    pub message: Option<&'a str>,
    pub field: Option<Field<'a>>,
    pub ok: &'a str,
    /// O botão de cancelar; `None` não o põe (o `uiErro`).
    pub cancel: Option<&'a str>,
    /// `perigo`: a caixa e o botão de confirmar em vermelho.
    pub danger: bool,
}

fn listen(target: &EventTarget, name: &str, f: impl FnMut(Event) + 'static) {
    let cb = Closure::<dyn FnMut(Event)>::new(f);
    let _ = target.add_event_listener_with_callback(name, cb.as_ref().unchecked_ref());
    cb.forget();
}

fn html(d: &Dialog<'_>) -> String {
    let message = d.message.map_or_else(String::new, |m| {
        format!(
            "<p class=\"ui-dlg-msg\">{}</p>",
            escape(m).replace('\n', "<br>")
        )
    });
    let field = d.field.as_ref().map_or_else(String::new, |f| {
        let control = if f.long {
            format!(
                "<textarea id=\"uidlg-c0\" name=\"v\" rows=\"4\" placeholder=\"{}\">{}</textarea>",
                escape(f.placeholder),
                escape(f.value)
            )
        } else {
            format!(
                "<input id=\"uidlg-c0\" name=\"v\" type=\"text\" value=\"{}\" placeholder=\"{}\" />",
                escape(f.value),
                escape(f.placeholder)
            )
        };
        format!(
            "<label class=\"ui-dlg-campo\" for=\"uidlg-c0\"><span class=\"ui-dlg-rot\">{}</span>{control}</label>",
            escape(f.label)
        )
    });
    let cancel = d.cancel.map_or_else(String::new, |c| {
        format!(
            "<button type=\"button\" class=\"btn ui-dlg-cancelar\">{}</button>",
            escape(c)
        )
    });
    format!(
        "<form method=\"dialog\" class=\"ui-dlg-form\"><div class=\"ui-dlg-head\"><h2 class=\"ui-dlg-tit\">{}</h2><button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button></div><div class=\"ui-dlg-corpo\">{message}{field}</div><div class=\"ui-dlg-pe\">{cancel}<button type=\"submit\" class=\"btn {} ui-dlg-ok\">{}</button></div></form>",
        escape(d.title),
        if d.danger { "perigo" } else { "primary" },
        escape(d.ok)
    )
}

/// `fecharNoFundo`: o clique no fundo fecha, se o botão também desceu no fundo.
fn close_on_backdrop(dlg: &HtmlDialogElement) {
    let down = Rc::new(RefCell::new(false));
    let on_self = |dlg: &HtmlDialogElement, e: &Event| {
        e.target()
            .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
            .is_some_and(|n| n.is_same_node(Some(dlg)))
    };
    let (d, flag) = (dlg.clone(), Rc::clone(&down));
    listen(dlg, "pointerdown", move |e| {
        *flag.borrow_mut() = on_self(&d, &e);
    });
    let d = dlg.clone();
    listen(dlg, "click", move |e| {
        if on_self(&d, &e) && *down.borrow() {
            d.close();
        }
    });
}

/// Abre o diálogo e espera: `Some` com o texto do campo (vazio sem campo) quando a pessoa confirma, `None` quando
/// fecha de outro jeito.
pub(crate) async fn open(doc: &Document, d: &Dialog<'_>) -> Option<String> {
    let dlg = doc.create_element("dialog").ok()?;
    dlg.set_class_name(if d.danger { "ui-dlg perigo" } else { "ui-dlg" });
    dlg.set_inner_html(&html(d));
    doc.body()?.append_child(&dlg).ok()?;
    let dlg = dlg.dyn_into::<HtmlDialogElement>().ok()?;
    let answer: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    if let Ok(Some(form)) = dlg.query_selector("form") {
        let (a, d2) = (Rc::clone(&answer), dlg.clone());
        listen(&form, "submit", move |_| {
            let value = d2
                .query_selector("[name=v]")
                .ok()
                .flatten()
                .map(|e| {
                    e.dyn_ref::<HtmlTextAreaElement>().map_or_else(
                        || {
                            e.dyn_ref::<web_sys::HtmlInputElement>()
                                .map(web_sys::HtmlInputElement::value)
                                .unwrap_or_default()
                        },
                        HtmlTextAreaElement::value,
                    )
                })
                .unwrap_or_default();
            *a.borrow_mut() = Some(value.trim().to_owned());
        });
    }
    for sel in [".ui-dlg-x", ".ui-dlg-cancelar"] {
        if let Ok(Some(b)) = dlg.query_selector(sel) {
            let d2 = dlg.clone();
            listen(&b, "click", move |_| d2.close());
        }
    }
    close_on_backdrop(&dlg);
    let closed = js_sys::Promise::new(&mut |resolve, _| {
        let d2 = dlg.clone();
        listen(&dlg, "close", move |_| {
            d2.remove();
            let _ = resolve.call0(&wasm_bindgen::JsValue::NULL);
        });
    });
    if dlg.show_modal().is_err() {
        // Sem a janela na tela, ninguém vai fechá-la: ela sai do documento com os ouvintes dela, e a resposta é a do
        // Esc, sem esperar.
        dlg.remove();
        return None;
    }
    let first = dlg
        .query_selector(".ui-dlg-corpo input, .ui-dlg-corpo textarea")
        .ok()
        .flatten();
    if let Some(f) = first.and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        let _ = f.focus();
        if let Some(i) = f.dyn_ref::<web_sys::HtmlInputElement>()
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
    answer.borrow_mut().take()
}
