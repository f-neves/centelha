//! O bloco "Peças do ofício" da ficha: lê as escolhas, pede a conta ao motor e escreve as peças. As escolhas ficam só na
//! tela.

use std::rc::Rc;

use centelha_engine::sheet::{CraftChoice, craft_rows};
use wasm_bindgen::JsCast;
use web_sys::{Document, HtmlInputElement, HtmlSelectElement};

use super::Editor;

fn select(doc: &Document, id: &str) -> Option<String> {
    let el = doc.get_element_by_id(id)?;
    Some(el.dyn_into::<HtmlSelectElement>().ok()?.value())
}

fn choice(doc: &Document) -> CraftChoice {
    let number = |id: &str| {
        select(doc, id)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or_default()
    };
    CraftChoice {
        intelligence: select(doc, "oficio-atributo").as_deref() == Some("inteligencia"),
        grade: select(doc, "oficio-grau")
            .and_then(|v| v.parse().ok())
            .unwrap_or_default(),
        // vazio ou fora da faixa enquanto se digita: uma unidade, ou o teto do campo
        units: doc
            .get_element_by_id("oficio-unidades")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            .and_then(|i| i.value().parse::<u32>().ok())
            .unwrap_or(1)
            .clamp(1, 99),
        circumstance: number("oficio-oficina") + number("oficio-material"),
    }
}

/// Escreve as peças; sem nenhum ofício na ficha, o bloco some.
pub(super) fn render(ed: &Editor) {
    let doc = &ed.document;
    let rows = craft_rows(
        ed.tables.sheet_tables(),
        &ed.lists.craft,
        &ed.lit(),
        &choice(doc),
    );
    let hide = |id: &str, on: bool| {
        if let Some(e) = doc.get_element_by_id(id) {
            let _ = e.toggle_attribute_with_force("hidden", on);
        }
    };
    let (done, out) = crate::derived_calc::craft_html(&rows);
    if let Some(e) = doc.get_element_by_id("oficio-corpo") {
        e.set_inner_html(&done);
    }
    if let Ok(Some(e)) = doc.query_selector("#oficio-fora ul") {
        e.set_inner_html(&out);
    }
    hide("oficio-fora", out.is_empty());
    hide("oficio", rows.is_empty());
}

/// Cada escolha refaz a conta.
pub(super) fn bind(ed: &Rc<Editor>) {
    if let Some(choices) = ed.document.get_element_by_id("oficio-escolhas") {
        let ed = Rc::clone(ed);
        super::listen(&choices, "input", move |_| render(&ed));
    }
}
