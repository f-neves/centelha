//! As imagens de uma criatura para o visor (fatia 8, tarefa 056).
//!
//! A criatura com duas imagens ou mais no índice tem `data-galeria` no card
//! (`{ base, total, itens: [[arquivo, mini, legenda, sexo]] }`, escrito pelo
//! gerador). O visor (`view.rs`) lê daqui a lista: o endereço, a miniatura e
//! a legenda de cada imagem.
//!
//! Pedido do autor de 16/12/2026: a arte abre direto o visor; o carrossel
//! (`#galeria`, port do `galeria-criatura.ts` do site atual) saiu, e o visor
//! mostra as outras imagens na coluna de miniaturas.

use wasm_bindgen::JsCast;

use super::view::Shot;

/// As imagens de um `data-galeria` para o visor, todas, na ordem; nada se o
/// JSON não tem `base` ou tem menos de duas imagens.
pub(super) fn shots(text: &str) -> Option<Vec<Shot>> {
    let value = js_sys::JSON::parse(text).ok()?;
    let get = |v: &wasm_bindgen::JsValue, k: &str| js_sys::Reflect::get(v, &k.into()).ok();
    let base = get(&value, "base")?.as_string()?;
    let items = get(&value, "itens")?.dyn_into::<js_sys::Array>().ok()?;
    if items.length() < 2 {
        return None;
    }
    let text_at = |a: &js_sys::Array, i: u32| a.get(i).as_string().unwrap_or_default();
    Some(
        items
            .iter()
            .map(|it| {
                let a = it
                    .dyn_into::<js_sys::Array>()
                    .unwrap_or_else(|_| js_sys::Array::new());
                (
                    format!("{base}{}", text_at(&a, 0)),
                    format!("{base}{}", text_at(&a, 1)),
                    text_at(&a, 2),
                )
            })
            .collect(),
    )
}
