//! A montagem das fichas adiadas do bestiário, o permalink e os ids antigos
//! (fatia 5, tarefa 051).
//!
//! Port do trecho "as fichas adiadas" do `bestiario.astro` do site atual (fonte
//! fixada em 30d35272). A página nasce com as 40 primeiras fichas abertas e as
//! outras em `<template class="besta-adiada">`, que o navegador lê mas não
//! estiliza, não dispõe e não pinta. A ilha as põe na página:
//! - sem `#id` no endereço, depois de dois quadros, 24 por quadro, na ordem da
//!   página (montar todas de uma vez travaria a página numa máquina modesta);
//! - com `#id`, todas de uma vez; acha o alvo (pelo id, ou pelo id novo de um id
//!   antigo, como o `alvoDoEndereco`), tira o `content-visibility` da lista
//!   (`.besta-list.sem-cv`, para a conta de onde a ficha está ser exata) e, no
//!   quadro seguinte, navega de novo para a âncora, o que rola até o card e o
//!   faz `:target`.
//!
//! No fim, `<html data-bestiario-montado>`: a P2 espera por ele (ADR 0006, item
//! 3). O site atual não tem esse atributo.
//!
//! A ilha não desenha nada. Os ids antigos vêm do bloco
//! `<script type="application/json" id="ids-antigos">` que o gerador escreve
//! com o `content/data/ids-antigos.json`.

use leptos::prelude::*;

/// O id do bloco com os ids antigos.
pub const OLD_IDS_ID: &str = "ids-antigos";

/// O atributo de `<html>` que marca o fim da montagem.
pub const MOUNTED_ATTRIBUTE: &str = "data-bestiario-montado";

/// Quantas fichas adiadas entram por quadro, como no site atual.
pub const PER_FRAME: usize = 24;

/// `alvoDoEndereco`: o id do card a mostrar para o `#id` pedido. O pedido vale
/// se existe na página (`exists`), e nunca é desviado; só quando não existe, o
/// id novo do bloco de ids antigos (`new_id`), se ele existe na página. A
/// mesma regra do `OldIds::resolve` (`centelha_data::bestiary_ids`), sem o
/// `serde_json` no pacote: o navegador a chama com o `getElementById` e o
/// `JSON.parse` do bloco, e um teste nativo a prende ao `OldIds::resolve`
/// (`tests/bestiary_page.rs`).
pub fn resolve_target(
    requested: &str,
    exists: impl Fn(&str) -> bool,
    new_id: impl FnOnce(&str) -> Option<String>,
) -> Option<String> {
    if exists(requested) {
        return Some(requested.to_string());
    }
    new_id(requested).filter(|id| exists(id))
}

/// A ilha da página do bestiário (sem desenho).
#[island]
pub fn BestiaryMount() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod browser {
    use leptos::prelude::request_animation_frame;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{Document, Element, HtmlTemplateElement};

    use super::{MOUNTED_ATTRIBUTE, OLD_IDS_ID, PER_FRAME};

    /// Troca até `count` fichas adiadas pelo conteúdo, na ordem da página, e
    /// devolve quantas ainda faltam.
    fn mount_slice(list: &Element, count: usize) -> u32 {
        let Ok(deferred) = list.query_selector_all("template.besta-adiada") else {
            return 0;
        };
        let total = deferred.length();
        let take = u32::try_from(count).unwrap_or(u32::MAX).min(total);
        for i in 0..take {
            if let Some(t) = deferred
                .get(i)
                .and_then(|n| n.dyn_into::<HtmlTemplateElement>().ok())
            {
                let _ = t.replace_with_with_node_1(&t.content());
            }
        }
        total - take
    }

    fn mount_all(list: &Element) {
        while mount_slice(list, usize::MAX) > 0 {}
    }

    fn mark_mounted(document: &Document) {
        if let Some(html) = document.document_element() {
            let _ = html.set_attribute(MOUNTED_ATTRIBUTE, "");
        }
    }

    /// Uma fatia por quadro, até acabar.
    fn mount_step(document: Document, list: Element) {
        if mount_slice(&list, PER_FRAME) > 0 {
            request_animation_frame(move || mount_step(document, list));
        } else {
            mark_mounted(&document);
        }
    }

    /// O id novo de um id antigo, do bloco que o gerador escreve.
    fn new_id(document: &Document, old: &str) -> Option<String> {
        let text = document.get_element_by_id(OLD_IDS_ID)?.text_content()?;
        let map = js_sys::JSON::parse(&text).ok()?;
        js_sys::Reflect::get(&map, &JsValue::from_str(old))
            .ok()?
            .as_string()
            .filter(|s| !s.is_empty())
    }

    /// O alvo do endereço, pela [`super::resolve_target`].
    fn target(document: &Document, requested: &str) -> Option<String> {
        super::resolve_target(
            requested,
            |id| document.get_element_by_id(id).is_some(),
            |old| new_id(document, old),
        )
    }

    pub(super) fn start() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Ok(Some(list)) = document.query_selector(".besta-list") else {
            return;
        };
        let location = window.location();
        let hash = location.hash().unwrap_or_default();
        let requested = hash.strip_prefix('#').unwrap_or(&hash);
        if requested.is_empty() {
            // dois quadros antes da primeira fatia, como no site atual
            request_animation_frame(move || {
                request_animation_frame(move || mount_step(document, list));
            });
            return;
        }
        // Chegou por permalink: a ficha pode ser uma das adiadas, e o navegador
        // já passou da hora de rolar até ela. Monta tudo e rola na mão.
        mount_all(&list);
        let requested = js_sys::decode_uri_component(requested)
            .map_or_else(|_| requested.to_string(), String::from);
        if let Some(id) = target(&document, &requested) {
            let _ = list.class_list().add_1("sem-cv");
            // No quadro seguinte, já sem o `content-visibility`, navega de novo
            // para a âncora (`location.replace`, sem entrada nova no histórico):
            // o navegador rola até o card (com o `scroll-margin` e o
            // `scroll-behavior` da folha, como o `scrollIntoView` do site atual)
            // e o `:target` passa a ser ele, o que o site atual ganha por montar
            // antes de o navegador procurar a âncora. No id antigo, o endereço
            // passa a mostrar o novo e a página recebe o `hashchange`, como no
            // `alvoDoEndereco`.
            let fragment = if id == requested {
                hash.clone()
            } else {
                format!("#{id}")
            };
            request_animation_frame(move || {
                let _ = location.replace(&fragment);
            });
        }
        mark_mounted(&document);
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}
