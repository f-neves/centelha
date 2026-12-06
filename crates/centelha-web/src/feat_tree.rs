//! A árvore das Técnicas na página de uma Proeza: as setas dos
//! pré-requisitos e o painel do nó escolhido.
//!
//! Port do script de `src/components/ArvoreTecnicas.astro` do site atual. Lá o
//! script monta os nós e o painel a partir do JSON das Técnicas; aqui o
//! gerador já desenha os nós (`.arv-node`, com `data-prereq` e `data-chain`)
//! e o painel de cada um (`.arv-detalhe[data-for]`, escondido). A ilha não tem
//! propriedades: desenha as setas no SVG medindo os nós (de novo ao mudar a
//! largura), mostra o painel do nó clicado com a cadeia realçada, fecha pelo
//! ✕ e abre o nó da âncora do endereço (`#<técnica>`).

use leptos::prelude::*;

/// Liga a árvore. Não desenha nada no gerador.
#[island]
pub fn FeatTree() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod browser {
    use std::rc::Rc;

    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Document, Element, HtmlElement, NodeList};

    const SVG: &str = "http://www.w3.org/2000/svg";

    fn collect<T: JsCast>(list: Result<NodeList, wasm_bindgen::JsValue>) -> Vec<T> {
        let Ok(list) = list else {
            return Vec::new();
        };
        (0..list.length())
            .filter_map(|i| list.item(i))
            .filter_map(|n| n.dyn_into::<T>().ok())
            .collect()
    }

    struct Tree {
        document: Document,
        svg: Element,
        nodes: Vec<HtmlElement>,
        panels: Vec<HtmlElement>,
    }

    impl Tree {
        fn node(&self, id: &str) -> Option<&HtmlElement> {
            self.nodes
                .iter()
                .find(|n| n.dataset().get("id").as_deref() == Some(id))
        }

        /// As setas, com as da cadeia realçadas.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "posição em pixels já arredondada: o valor cabe com folga e o número escrito é o mesmo"
        )]
        fn draw(&self, highlight: &[String]) {
            self.svg.set_inner_html("");
            let Some(wrap) = self.svg.parent_element() else {
                return;
            };
            let w = wrap.get_bounding_client_rect();
            // Em pixels inteiros: formatar número com fração pesa no WebAssembly.
            let _ = self
                .svg
                .set_attribute("width", &(w.width().round() as i32).to_string());
            let _ = self
                .svg
                .set_attribute("height", &(w.height().round() as i32).to_string());
            for node in &self.nodes {
                let id = node.dataset().get("id").unwrap_or_default();
                let prereq = node.dataset().get("prereq").unwrap_or_default();
                for p in prereq.split(' ').filter(|p| !p.is_empty()) {
                    let Some(a) = self.node(p) else {
                        continue;
                    };
                    let ra = a.get_bounding_client_rect();
                    let rb = node.get_bounding_client_rect();
                    let x1 = (ra.left() + ra.width() / 2.0 - w.left()).round() as i32;
                    let y1 = (ra.bottom() - w.top()).round() as i32;
                    let x2 = (rb.left() + rb.width() / 2.0 - w.left()).round() as i32;
                    let y2 = (rb.top() - w.top()).round() as i32;
                    let my = i32::midpoint(y1, y2);
                    let Ok(path) = self.document.create_element_ns(Some(SVG), "path") else {
                        continue;
                    };
                    let on = highlight.iter().any(|h| h == p) && highlight.contains(&id);
                    let _ = path.set_attribute(
                        "d",
                        &format!("M{x1} {y1} C {x1} {my}, {x2} {my}, {x2} {y2}"),
                    );
                    let _ = path
                        .set_attribute("stroke", if on { "var(--gold)" } else { "var(--rule)" });
                    let _ = path.set_attribute("stroke-width", if on { "2.2" } else { "1.2" });
                    let _ = path.set_attribute("fill", "none");
                    let _ = self.svg.append_child(&path);
                }
            }
        }

        fn select(&self, id: &str) {
            let chain: Vec<String> = self
                .node(id)
                .and_then(|n| n.dataset().get("chain"))
                .unwrap_or_default()
                .split(' ')
                .filter(|c| !c.is_empty())
                .map(str::to_string)
                .collect();
            for n in &self.nodes {
                let nid = n.dataset().get("id").unwrap_or_default();
                let _ = n.set_attribute("aria-pressed", if nid == id { "true" } else { "false" });
                let _ = n
                    .class_list()
                    .toggle_with_force("chain", nid != id && chain.contains(&nid));
            }
            let mut shown = None;
            for p in &self.panels {
                let mine = p.dataset().get("for").as_deref() == Some(id);
                p.set_hidden(!mine);
                if mine {
                    shown = Some(p.clone());
                }
            }
            self.draw(&chain);
            if let Some(p) = shown {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_behavior(web_sys::ScrollBehavior::Smooth);
                options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                p.scroll_into_view_with_scroll_into_view_options(&options);
            }
        }

        /// Redesenha mantendo o realce da cadeia do nó escolhido, se houver.
        fn redraw(&self) {
            let chain: Vec<String> = self
                .nodes
                .iter()
                .find(|n| n.get_attribute("aria-pressed").as_deref() == Some("true"))
                .and_then(|n| n.dataset().get("chain"))
                .unwrap_or_default()
                .split(' ')
                .filter(|c| !c.is_empty())
                .map(str::to_string)
                .collect();
            self.draw(&chain);
        }

        fn clear(&self) {
            for p in &self.panels {
                p.set_hidden(true);
            }
            for n in &self.nodes {
                let _ = n.set_attribute("aria-pressed", "false");
                let _ = n.class_list().remove_1("chain");
            }
            self.draw(&[]);
        }
    }

    fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut() + 'static) {
        let closure = Closure::<dyn FnMut()>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    pub(super) fn start() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let Some(document) = window.document() else {
            return;
        };
        let Ok(Some(svg)) = document.query_selector(".arv-edges") else {
            return;
        };
        let tree = Rc::new(Tree {
            nodes: collect(document.query_selector_all(".arv-node")),
            panels: collect(document.query_selector_all(".arv-detalhe[data-for]")),
            document: document.clone(),
            svg,
        });
        for n in &tree.nodes {
            let t = tree.clone();
            let id = n.dataset().get("id").unwrap_or_default();
            listen(n, "click", move || t.select(&id));
        }
        for p in &tree.panels {
            if let Ok(Some(x)) = p.query_selector(".x") {
                let t = tree.clone();
                listen(&x, "click", move || t.clear());
            }
        }
        // As setas depois do primeiro quadro (o layout pronto) e a cada
        // mudança de largura.
        let t = tree.clone();
        let first = Closure::once_into_js(move || t.draw(&[]));
        let _ = window.request_animation_frame(first.unchecked_ref());
        let t = tree.clone();
        listen(&window, "resize", move || t.draw(&[]));
        // De novo quando as fontes chegam (o tamanho dos nós muda com elas) e
        // no `load`: a ilha monta antes, com o layout ainda mexendo.
        let t = tree.clone();
        listen(&window, "load", move || t.redraw());
        if let Some(ready) = js_sys::Reflect::get(&document, &"fonts".into())
            .ok()
            .and_then(|f| js_sys::Reflect::get(&f, &"ready".into()).ok())
            .and_then(|r| r.dyn_into::<js_sys::Promise>().ok())
        {
            let t = tree.clone();
            let done = Closure::once_into_js(move |_: wasm_bindgen::JsValue| t.redraw());
            if let Ok(then) = js_sys::Reflect::get(&ready, &"then".into())
                .and_then(JsCast::dyn_into::<js_sys::Function>)
            {
                let _ = then.call1(&ready, &done);
            }
        }
        // O nó da âncora do endereço.
        if let Ok(hash) = window.location().hash()
            && let Some(id) = hash.strip_prefix('#')
            && tree.node(id).is_some()
        {
            tree.select(id);
        }
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}
