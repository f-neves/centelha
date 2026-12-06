//! O filtro da página das Técnicas: busca, Atributo, Proeza, nível e tipo,
//! com o contador, os grupos por Proeza abertos só na tela larga (e todos os
//! que têm resultado, enquanto se filtra) e "Limpar". Escolher um Atributo
//! deixa na lista de Proezas só as dele.
//!
//! Port do script de `src/pages/tecnicas.astro` do site atual. A ilha não tem
//! propriedades: lê os campos (`[data-f]`), as linhas (`.tec-row`, com
//! `data-atributo`, `data-caminho`, `data-nivel`, `data-tipo`, `data-nome` e
//! `data-texto`) e os grupos (`details.tec-grupo`) do próprio documento. O
//! "aberto na tela larga" depende da tela, então entra depois de montar: o
//! gerador desenha os grupos fechados, como o site atual sem script.

use leptos::prelude::*;

/// Liga o filtro. Não desenha nada.
#[island]
pub fn TechniqueFilter() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod browser {
    use std::rc::Rc;

    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{
        Document, HtmlDetailsElement, HtmlElement, HtmlInputElement, HtmlOptionElement,
        HtmlSelectElement, NodeList,
    };

    fn collect<T: JsCast>(list: Result<NodeList, wasm_bindgen::JsValue>) -> Vec<T> {
        let Ok(list) = list else {
            return Vec::new();
        };
        (0..list.length())
            .filter_map(|i| list.item(i))
            .filter_map(|n| n.dyn_into::<T>().ok())
            .collect()
    }

    fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut() + 'static) {
        let closure = Closure::<dyn FnMut()>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    struct Page {
        document: Document,
        rows: Vec<HtmlElement>,
        groups: Vec<HtmlDetailsElement>,
        wide: bool,
    }

    impl Page {
        fn input(&self, key: &str) -> Option<HtmlInputElement> {
            self.document
                .query_selector(&format!("[data-f=\"{key}\"]"))
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into().ok())
        }

        fn select(&self, key: &str) -> Option<HtmlSelectElement> {
            self.document
                .query_selector(&format!("[data-f=\"{key}\"]"))
                .ok()
                .flatten()
                .and_then(|e| e.dyn_into().ok())
        }

        fn checked(&self, key: &str) -> Vec<String> {
            collect::<HtmlInputElement>(
                self.document
                    .query_selector_all(&format!("[data-f=\"{key}\"]:checked")),
            )
            .iter()
            .map(HtmlInputElement::value)
            .collect()
        }

        fn apply(&self) {
            let text = self
                .input("q")
                .map(|i| i.value().trim().to_lowercase())
                .unwrap_or_default();
            let attribute = self
                .select("atributo")
                .map(|s| s.value())
                .unwrap_or_default();
            let path = self
                .select("caminho")
                .map(|s| s.value())
                .unwrap_or_default();
            let levels = self.checked("nivel");
            let kinds = self.checked("tipo");
            let filtering = !text.is_empty()
                || !attribute.is_empty()
                || !path.is_empty()
                || !levels.is_empty()
                || !kinds.is_empty();
            let mut n = 0;
            for row in &self.rows {
                let d = row.dataset();
                let get = |k: &str| d.get(k).unwrap_or_default();
                let ok = (attribute.is_empty() || get("atributo") == attribute)
                    && (path.is_empty() || get("caminho") == path)
                    && (levels.is_empty() || levels.contains(&get("nivel")))
                    && (kinds.is_empty() || kinds.contains(&get("tipo")))
                    && (text.is_empty()
                        || get("nome").contains(&text)
                        || get("texto").contains(&text));
                let _ = row
                    .style()
                    .set_property("display", if ok { "" } else { "none" });
                if ok {
                    n += 1;
                }
            }
            if let Ok(Some(counter)) = self.document.query_selector("[data-f=\"count\"]") {
                let plural = if n == 1 { "" } else { "s" };
                counter.set_text_content(Some(&format!("{n} Técnica{plural}")));
            }
            for g in &self.groups {
                let rows: Vec<HtmlElement> = collect(g.query_selector_all(".tec-row"));
                let visible = rows
                    .iter()
                    .filter(|r| {
                        r.style().get_property_value("display").unwrap_or_default() != "none"
                    })
                    .count();
                g.set_hidden(visible == 0);
                if let Ok(Some(c)) = g.query_selector(".tg-count") {
                    let label = if visible < rows.len() {
                        format!("{visible} de {}", rows.len())
                    } else {
                        format!("{} Técnicas", rows.len())
                    };
                    c.set_text_content(Some(&label));
                }
                g.set_open(if filtering { true } else { self.wide });
            }
        }

        /// A Proeza restrita ao Atributo escolhido.
        fn restrict_paths(&self) {
            let attribute = self
                .select("atributo")
                .map(|s| s.value())
                .unwrap_or_default();
            let Some(select) = self.select("caminho") else {
                return;
            };
            let options: Vec<HtmlOptionElement> = collect(select.query_selector_all("option"));
            for o in &options {
                let of = o.get_attribute("data-atr").unwrap_or_default();
                o.set_hidden(!attribute.is_empty() && !of.is_empty() && of != attribute);
            }
            let chosen_hidden = select
                .selected_options()
                .item(0)
                .and_then(|o| o.dyn_into::<HtmlElement>().ok())
                .is_some_and(|o| o.hidden());
            if !attribute.is_empty() && chosen_hidden {
                select.set_value("");
            }
        }

        fn clear(&self) {
            if let Some(q) = self.input("q") {
                q.set_value("");
            }
            if let Some(a) = self.select("atributo") {
                a.set_value("");
            }
            if let Some(c) = self.select("caminho") {
                c.set_value("");
                for o in collect::<HtmlOptionElement>(c.query_selector_all("option")) {
                    o.set_hidden(false);
                }
            }
            for key in ["nivel", "tipo"] {
                for c in collect::<HtmlInputElement>(
                    self.document
                        .query_selector_all(&format!("[data-f=\"{key}\"]")),
                ) {
                    c.set_checked(false);
                }
            }
        }
    }

    pub(super) fn start() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let wide = window
            .match_media("(min-width: 901px)")
            .ok()
            .flatten()
            .is_some_and(|m| m.matches());
        let page = Rc::new(Page {
            rows: collect(document.query_selector_all(".tec-row")),
            groups: collect(document.query_selector_all(".tec-grupo")),
            document: document.clone(),
            wide,
        });
        // Os grupos: fechados no celular, abertos na tela larga.
        for g in &page.groups {
            g.set_open(wide);
        }
        if let Some(a) = page.select("atributo") {
            let p = page.clone();
            listen(&a, "change", move || {
                p.restrict_paths();
                p.apply();
            });
        }
        for field in collect::<web_sys::Element>(document.query_selector_all("[data-f]")) {
            let p = page.clone();
            listen(&field, "input", move || p.apply());
        }
        if let Ok(Some(clear)) = document.query_selector("[data-f=\"clear\"]") {
            let p = page.clone();
            listen(&clear, "click", move || {
                p.clear();
                p.apply();
            });
        }
        page.apply();
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}
