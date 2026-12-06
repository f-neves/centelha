//! A ficha: o modal do traço.
//!
//! Port do `openTraitModal` de `src/lib/ficha-engine.ts` do site atual:
//! clicar no nome de uma linha de traço (`.trow .nm`, fora do campo de texto
//! da Secundária livre) abre o diálogo das marcas (`crate::cards`) com o
//! tipo, o nome, a descrição, a régua de níveis e o endereço do traço.
//!
//! Quem diz de onde sai cada campo é o bloco `ficha-traco` que o gerador
//! escreve (`site::sheet_traits`), uma entrada por `data-kind` da régua da
//! linha: o catálogo da página onde o traço é achado pelo id (`fonte`), e o que
//! vale quando o catálogo não traz (`nome`, `descricao`, `niveis`). A ilha não
//! usa o estado da ficha: o nome da Secundária livre vem do próprio campo.
//!
//! A marca do glossário dentro do nome também abre o modal do traço, como no
//! site atual (lá os dois ouvintes rodam e o da ficha escreve por último):
//! aqui o clique na marca para no documento, antes do cartão das marcas, e
//! não segue o link.

// Código novo: o pedantic vale aqui, por cima do `allow` do `sheet_editor`.
#![deny(clippy::pedantic)]

use js_sys::{Array, JSON, Object, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Document, Element, HtmlInputElement};

use super::listen;

fn get(v: &JsValue, key: &str) -> JsValue {
    Reflect::get(v, &key.into()).unwrap_or(JsValue::UNDEFINED)
}

fn text(v: &JsValue, key: &str) -> Option<String> {
    get(v, key).as_string().filter(|s| !s.is_empty())
}

/// O JSON de um `<script type="application/json">` da página.
fn block(document: &Document, id: &str) -> JsValue {
    document
        .get_element_by_id(id)
        .and_then(|e| e.text_content())
        .and_then(|t| JSON::parse(&t).ok())
        .unwrap_or(JsValue::NULL)
}

/// O conteúdo do modal do nome `nm`, ou `None` se a linha não for de traço.
fn payload(document: &Document, nm: &Element) -> Option<Object> {
    let dots = nm.closest(".trow").ok()??.query_selector(".dots").ok()??;
    let kind = dots.get_attribute("data-kind")?;
    let key = dots.get_attribute("data-key")?;
    let table = block(document, "ficha-traco");
    let free = kind == "skill2" && key.starts_with("livre-");
    let entry = get(&table, if free { "livre" } else { &kind });
    if !entry.is_object() {
        return None;
    }
    // O traço no catálogo (o Antecedente Nomeado é `id~instância`).
    let id = key.split('~').next().unwrap_or_default();
    let item = match text(&entry, "fonte") {
        Some(source) => block(document, &source)
            .dyn_into::<Array>()
            .ok()?
            .find(&mut |x, _, _| get(&x, "id").as_string().as_deref() == Some(id)),
        None => JsValue::UNDEFINED,
    };
    if text(&entry, "fonte").is_some() && !item.is_object() {
        return None;
    }
    // Só a Secundária livre usa o nome digitado (o `nomeLivre`); o Antecedente
    // Nomeado, que também tem campo no nome, mostra o do catálogo.
    let typed = nm
        .query_selector("input")
        .ok()
        .flatten()
        .filter(|_| free)
        .and_then(|i| i.dyn_into::<HtmlInputElement>().ok())
        .map(|i| i.value().trim().to_owned())
        .filter(|s| !s.is_empty());
    let name = typed
        .or_else(|| text(&item, "nome"))
        .or_else(|| text(&entry, "nome"))
        .unwrap_or_default();
    let mut summary = text(&item, "descricao").or_else(|| text(&entry, "descricao"));
    if let (Some(s), Some(r)) = (summary.as_mut(), text(&item, "resiste")) {
        s.push_str(" Resiste ");
        s.push_str(&r);
        s.push('.');
    }
    let levels = get(&item, "niveis");
    let levels = if levels.is_object() {
        levels
    } else {
        get(&entry, "niveis")
    };
    let mut url = text(&entry, "url").unwrap_or_default();
    if get(&entry, "ancora").is_truthy() {
        url.push_str(&key);
    }
    let out = Object::new();
    for (k, v) in [
        ("kind", get(&entry, "tipo")),
        ("name", name.into()),
        ("summary", summary.map_or(JsValue::UNDEFINED, Into::into)),
        ("levels", levels),
        ("url", url.into()),
    ] {
        let _ = Reflect::set(&out, &k.into(), &v);
    }
    Some(out)
}

/// O ouvinte do clique no documento.
pub(super) fn bind(document: &Document) {
    let doc = document.clone();
    listen(document, "click", move |e| {
        let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        // O nome da Secundária livre é campo de texto: clicar nele é para escrever.
        if target.dyn_ref::<HtmlInputElement>().is_some() {
            return;
        }
        let Some(nm) = target.closest(".trow .nm").ok().flatten() else {
            return;
        };
        let Some(p) = payload(&doc, &nm) else {
            return;
        };
        if target.closest("a").ok().flatten().is_some() {
            e.stop_propagation();
            e.prevent_default();
        }
        crate::cards::open_payload(&p);
    });
}
