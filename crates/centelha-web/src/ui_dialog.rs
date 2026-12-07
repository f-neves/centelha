//! Os diálogos do site atual (`lib/ui-dialog.ts`, o `montar`): o aviso, a
//! confirmação e o erro, com o fechamento no fundo (`fecharNoFundo`). A ficha
//! e o bestiário os usam (o aviso do limite de fixadas, tarefa 053).

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, HtmlDialogElement, HtmlElement};

fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    closure.forget();
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Um diálogo do site atual (o `montar`): título, mensagem e os botões;
/// `on_ok` roda na confirmação. O `uiAviso` é este sem o `cancel`, com o
/// "Entendi" no `ok`.
pub(crate) fn dialog(
    document: &Document,
    title: &str,
    msg: &str,
    ok: &str,
    cancel: Option<&str>,
    danger: bool,
    on_ok: impl FnOnce() + 'static,
) {
    let Ok(dlg) = document.create_element("dialog") else {
        return;
    };
    dlg.set_class_name(if danger { "ui-dlg perigo" } else { "ui-dlg" });
    let cancel_html = cancel.map_or_default(|c| {
        format!(
            "<button type=\"button\" class=\"btn ui-dlg-cancelar\">{}</button>",
            escape(c)
        )
    });
    dlg.set_inner_html(&format!(
        "<form method=\"dialog\" class=\"ui-dlg-form\"><div class=\"ui-dlg-head\"><h2 class=\"ui-dlg-tit\">{}</h2><button type=\"button\" class=\"ui-dlg-x\" aria-label=\"Fechar\">✕</button></div><div class=\"ui-dlg-corpo\"><p class=\"ui-dlg-msg\">{}</p></div><div class=\"ui-dlg-pe\">{cancel_html}<button type=\"submit\" class=\"btn {} ui-dlg-ok\">{}</button></div></form>",
        escape(title),
        escape(msg).replace('\n', "<br>"),
        if danger { "perigo" } else { "primary" },
        escape(ok)
    ));
    if let Some(body) = document.body() {
        let _ = body.append_child(&dlg);
    }
    let Ok(dlg) = dlg.dyn_into::<HtmlDialogElement>() else {
        return;
    };
    let confirmed = Rc::new(RefCell::new(false));
    if let Ok(Some(form)) = dlg.query_selector("form") {
        let c = confirmed.clone();
        listen(&form, "submit", move |_| *c.borrow_mut() = true);
    }
    for sel in [".ui-dlg-x", ".ui-dlg-cancelar"] {
        if let Ok(Some(b)) = dlg.query_selector(sel) {
            let d = dlg.clone();
            listen(&b, "click", move |_| d.close());
        }
    }
    let d = dlg.clone();
    let on_ok = RefCell::new(Some(on_ok));
    listen(&dlg, "close", move |_| {
        if *confirmed.borrow()
            && let Some(f) = on_ok.borrow_mut().take()
        {
            f();
        }
        d.remove();
    });
    close_on_backdrop(&dlg);
    let _ = dlg.show_modal();
    // O foco no primeiro botão do pé (o Cancelar, quando há), como o
    // `montar` do site atual.
    if let Ok(Some(b)) = dlg.query_selector(".ui-dlg-ok, .ui-dlg-cancelar")
        && let Ok(b) = b.dyn_into::<HtmlElement>()
    {
        let _ = b.focus();
    }
}

/// `fecharNoFundo`: o clique no fundo fecha o diálogo, se o botão também
/// desceu no fundo (arrastar uma seleção de dentro para fora não fecha).
pub(crate) fn close_on_backdrop(dlg: &HtmlDialogElement) {
    let down = Rc::new(RefCell::new(false));
    let d = dlg.clone();
    let flag = down.clone();
    listen(dlg, "pointerdown", move |ev| {
        *flag.borrow_mut() = ev.target().is_some_and(|t| {
            t.dyn_ref::<web_sys::Node>()
                .is_some_and(|n| n.is_same_node(Some(&d)))
        });
    });
    let d = dlg.clone();
    listen(dlg, "click", move |ev| {
        let on_dialog = ev.target().is_some_and(|t| {
            t.dyn_ref::<web_sys::Node>()
                .is_some_and(|n| n.is_same_node(Some(&d)))
        });
        if on_dialog && *down.borrow() {
            d.close();
        }
    });
}
