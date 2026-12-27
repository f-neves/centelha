//! O Desgaste na `ficha/`, sem conta (G024): a escolha fica no navegador, numa chave à parte, e por isso não vai na
//! ficha exportada nem no link. Em `personagem/` quem lê e grava é o pacote da conta.

use wasm_bindgen::JsCast;
use web_sys::{Document, HtmlInputElement, Storage};

const KEY: &str = "centelha:desgaste";

fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn choose(doc: &Document, value: &str) {
    let radio = doc
        .query_selector(&format!("#desgaste input[value=\"{value}\"]"))
        .ok()
        .flatten();
    if let Some(r) = radio.and_then(|e| e.dyn_into::<HtmlInputElement>().ok()) {
        r.set_checked(true);
    }
}

/// Mostra o degrau guardado e guarda cada escolha.
pub(super) fn start(doc: &Document) {
    // só um algarismo: o texto vai num seletor
    let kept = storage()
        .and_then(|s| s.get_item(KEY).ok().flatten())
        .filter(|v| v.len() == 1 && v.as_bytes()[0].is_ascii_digit());
    if let Some(v) = kept {
        choose(doc, &v);
    }
    let Some(marker) = doc.get_element_by_id("desgaste") else {
        return;
    };
    super::listen(&marker, "change", |e| {
        let chosen = e
            .target()
            .and_then(|t| t.dyn_into::<HtmlInputElement>().ok());
        if let (Some(r), Some(s)) = (chosen, storage()) {
            let _ = s.set_item(KEY, &r.value());
        }
    });
}

/// Outra ficha no lugar (Importar, Resetar): o Desgaste volta a 0. O da ficha salva é do banco, e não se mexe.
pub(super) fn clear(doc: &Document) {
    if super::saved::is_saved(doc) {
        return;
    }
    if let Some(s) = storage() {
        let _ = s.remove_item(KEY);
    }
    choose(doc, "0");
}
