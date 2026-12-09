//! Os marcadores (☆ e ★): os botões `[data-bm]` guardam no aparelho o que o
//! leitor marcou.
//!
//! Port de `src/components/Marcadores.astro` do site atual: a lista fica no
//! `localStorage`, chave `centelha:marcadores`, lista JSON de ids sem
//! repetição (a mesma chave e o mesmo formato, R26). O botão diz o estado em
//! `aria-pressed` e troca a estrela. Ao mudar, avisa o documento com o evento
//! `marcadores:change` (com a lista em `detail`), como lá.
//!
//! Na página `marcadores/` (tarefa 067), a mesma ilha escreve a lista do que está marcado no lugar
//! [`LIST_ID`], com os dois blocos de dados da página ([`TECHNIQUES_ID`], [`ARTS_ID`]); quem decide o que
//! entra e em que ordem é `centelha_engine::markers`. O ★ de cada item é um botão `[data-bm]` como os
//! outros: remove, grava e avisa, e a lista se refaz pelo `marcadores:change`; o foco vai para a lista,
//! no lugar do botão que sumiu.

use leptos::prelude::*;

/// O `id` do lugar da lista na página `marcadores/`.
pub const LIST_ID: &str = "mk-out";
/// O `id` do bloco das Técnicas (o mesmo de `site::marker_data`).
pub const TECHNIQUES_ID: &str = "marcadores-tecnicas";
/// O `id` do bloco das Artes (o mesmo de `site::marker_data`).
pub const ARTS_ID: &str = "marcadores-artes";

/// O texto de um item da lista, escapado para ir no HTML (no texto e entre aspas duplas).
pub fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
}

/// O HTML de um item: o nome com o link, o detalhe (o nível ou a categoria) e o ★ de remover.
pub fn item_html(href: &str, name: &str, detail: &str, mark: &str) -> String {
    let name = escape(name);
    format!(
        "<li><a href=\"{}\">{name}</a> <span class=\"muted\">{}</span> <button class=\"rm\" data-bm=\"{}\" aria-pressed=\"true\" aria-label=\"Remover {name} dos marcadores\">\u{2605}</button></li>",
        escape(href),
        escape(detail),
        escape(mark)
    )
}

/// O nível de uma Técnica, "N3" (os níveis são inteiros; sem a formatação de ponto flutuante, que pesa
/// no WebAssembly).
#[expect(
    clippy::cast_possible_truncation,
    reason = "o nível é um inteiro pequeno do dado"
)]
pub fn level_text(level: f64) -> String {
    format!("N{}", level as i64)
}

/// Liga os marcadores da página. Não desenha nada.
#[island]
pub fn Markers() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod browser {
    use centelha_data::{MarkerArt, MarkerTechnique};
    use centelha_engine::markers::{MarkerList, NOTHING_AVAILABLE, NOTHING_MARKED, marker_list};
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Document, Element, HtmlElement};

    use super::{ARTS_ID, LIST_ID, TECHNIQUES_ID, item_html, level_text};

    const KEY: &str = "centelha:marcadores";
    const EMPTY: &str = "\u{2606}";
    const FULL: &str = "\u{2605}";

    fn load() -> Vec<String> {
        let list: Vec<String> = web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item(KEY).ok().flatten())
            .and_then(|t| js_sys::JSON::parse(&t).ok())
            .and_then(|v| v.dyn_into::<js_sys::Array>().ok())
            .map_or_default(|a| a.iter().filter_map(|x| x.as_string()).collect());
        let mut seen = std::collections::HashSet::new();
        list.into_iter()
            .filter(|k| seen.insert(k.clone()))
            .collect()
    }

    fn to_array(list: &[String]) -> js_sys::Array {
        let array = js_sys::Array::new();
        for k in list {
            array.push(&k.into());
        }
        array
    }

    fn save(list: &[String]) {
        let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
            return;
        };
        if let Ok(text) = js_sys::JSON::stringify(&to_array(list)) {
            let _ = storage.set_item(KEY, &String::from(text));
        }
    }

    fn reflect(document: &Document, list: &[String]) {
        let Ok(buttons) = document.query_selector_all("[data-bm]") else {
            return;
        };
        for i in 0..buttons.length() {
            let Some(b) = buttons.item(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                continue;
            };
            let id = b.get_attribute("data-bm").unwrap_or_default();
            let on = list.contains(&id);
            let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
            let text = b.text_content().unwrap_or_default();
            if text == EMPTY || text == FULL {
                b.set_text_content(Some(if on { FULL } else { EMPTY }));
            }
        }
    }

    /// Os dois blocos da página `marcadores/`, lidos com o `JSON.parse` do navegador.
    fn catalog(doc: &Document) -> (Vec<MarkerTechnique>, Vec<MarkerArt>) {
        let rows = |id: &str| -> Vec<js_sys::Array> {
            doc.get_element_by_id(id)
                .and_then(|e| e.text_content())
                .and_then(|t| js_sys::JSON::parse(&t).ok())
                .and_then(|v| v.dyn_into::<js_sys::Array>().ok())
                .map_or_default(|a| a.iter().filter_map(|r| r.dyn_into().ok()).collect())
        };
        let text = |r: &js_sys::Array, i: u32| r.get(i).as_string().unwrap_or_default();
        let techniques = rows(TECHNIQUES_ID)
            .iter()
            .map(|r| {
                MarkerTechnique(
                    text(r, 0),
                    text(r, 1),
                    text(r, 2),
                    r.get(3).as_f64().unwrap_or(0.0),
                )
            })
            .collect();
        let arts = rows(ARTS_ID)
            .iter()
            .map(|r| MarkerArt(text(r, 0), text(r, 1), text(r, 2)))
            .collect();
        (techniques, arts)
    }

    /// Escreve a lista (`render` da página do site atual).
    fn render(
        out: &Element,
        base: &str,
        list: &[String],
        cat: &(Vec<MarkerTechnique>, Vec<MarkerArt>),
    ) {
        let html = match marker_list(list, &cat.0, &cat.1) {
            MarkerList::NothingMarked => format!("<p class=\"muted\">{NOTHING_MARKED}</p>"),
            MarkerList::NothingAvailable => format!("<p class=\"muted\">{NOTHING_AVAILABLE}</p>"),
            MarkerList::Items { techniques, arts } => {
                let mut h = String::new();
                if !techniques.is_empty() {
                    h.push_str("<h2>T\u{e9}cnicas</h2><ul class=\"mk-list\">");
                    for t in techniques {
                        h.push_str(&item_html(
                            &format!("{base}caminhos/{}/#{}", t.path(), t.id()),
                            t.name(),
                            &level_text(t.level()),
                            &format!("tecnica:{}", t.id()),
                        ));
                    }
                    h.push_str("</ul>");
                }
                if !arts.is_empty() {
                    h.push_str("<h2>Artes</h2><ul class=\"mk-list\">");
                    for a in arts {
                        h.push_str(&item_html(
                            &format!("{base}artes/catalogo/#{}", a.id()),
                            a.name(),
                            a.category(),
                            &format!("arte:{}", a.id()),
                        ));
                    }
                    h.push_str("</ul>");
                }
                h
            }
        };
        out.set_inner_html(&html);
    }

    /// Depois de remover pelo ★ da lista, o botão some: o foco vai para a lista, e não se perde.
    /// Sem rolar: com `scroll-behavior: smooth`, o `focus()` simples levaria a página até o topo de uma
    /// lista mais alta que a janela (o defeito que a tarefa 057 tirou das outras ilhas).
    fn refocus(out: &Element) {
        if let Some(e) = out.dyn_ref::<HtmlElement>() {
            let options = web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = e.focus_with_options(&options);
        }
    }

    /// A lista da página `marcadores/`, quando a página tem o lugar dela.
    fn start_list(document: &Document) {
        let Some(out) = document.get_element_by_id(LIST_ID) else {
            return;
        };
        let base = out.get_attribute("data-base").unwrap_or_else(|| "/".into());
        let cat = std::rc::Rc::new(catalog(document));
        render(&out, &base, &load(), &cat);
        let on_change = {
            let (out, base, cat) = (out.clone(), base.clone(), cat.clone());
            Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
                render(&out, &base, &load(), &cat);
            })
        };
        let _ = document.add_event_listener_with_callback(
            "marcadores:change",
            on_change.as_ref().unchecked_ref(),
        );
        on_change.forget();
    }

    pub(super) fn start() {
        let Some(document) = web_sys::window().and_then(|w| w.document()) else {
            return;
        };
        let doc = document.clone();
        let on_click = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
            let Some(button) = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest("[data-bm]").ok().flatten())
            else {
                return;
            };
            let id = button.get_attribute("data-bm").unwrap_or_default();
            let list_out = doc
                .get_element_by_id(LIST_ID)
                .filter(|o| o.contains(Some(button.unchecked_ref())));
            // Relê a lista: outra aba pode ter mudado.
            let mut list = load();
            if let Some(i) = list.iter().position(|k| *k == id) {
                list.remove(i);
            } else {
                list.push(id);
            }
            save(&list);
            reflect(&doc, &list);
            let init = web_sys::CustomEventInit::new();
            init.set_detail(&to_array(&list));
            if let Ok(event) =
                web_sys::CustomEvent::new_with_event_init_dict("marcadores:change", &init)
            {
                let _ = doc.dispatch_event(&event);
            }
            if let Some(out) = list_out {
                refocus(&out);
            }
        });
        let _ =
            document.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref());
        on_click.forget();
        start_list(&document);
        reflect(&document, &load());
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_escapes_the_name_and_names_what_the_star_removes() {
        let h = item_html("/c/caminhos/vento/#a", "Golpe <\"x\">", "N3", "tecnica:a");
        assert_eq!(
            h,
            "<li><a href=\"/c/caminhos/vento/#a\">Golpe &lt;&quot;x&quot;></a> <span class=\"muted\">N3</span> <button class=\"rm\" data-bm=\"tecnica:a\" aria-pressed=\"true\" aria-label=\"Remover Golpe &lt;&quot;x&quot;> dos marcadores\">\u{2605}</button></li>"
        );
        assert_eq!(level_text(3.0), "N3");
    }
}
