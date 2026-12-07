//! O visor da arte, o cartão flutuante, o voltar ao topo e as faíscas da página
//! do bestiário (fatia 7, tarefa 054).
//!
//! Port do `bestiario.astro` do site atual (fonte fixada em 30d35272):
//! - **o visor** (`#lightbox`): o clique na arte de uma criatura sem carrossel
//!   abre a imagem inteira (`data-full`), com o nome na legenda e a legenda da
//!   imagem no `alt` (o `cliqueNaArte` e o `abrir`). Fecha no fundo, no ✕ e no
//!   `Esc`; ao fechar, a ficha rola até aparecer, sem rolagem suave (o
//!   `devolverFoco`, com o `rolarJa`), e o foco vai para a lupa, se houver;
//! - **o cartão flutuante** (`#infobox`): o clique em Poderes, Habilidades ou
//!   Informações copia o `<template>` do cartão (`.mech-tpl`, `.treino-tpl` ou
//!   `.lore-tpl`), o nome, o subtítulo (o porte, ou a descrição) e a arte (o
//!   `abrirModal`). Aqui ele é um `<dialog>` aberto com `showModal`: o Tab fica
//!   dentro dele e, ao fechar, o foco volta ao botão de origem. No site atual é
//!   um `div` (o Tab sai dele, e o foco não volta);
//! - **o voltar ao topo** (`#ao-topo`): aparece depois de 600 px de rolagem e
//!   rola até o alto, suave;
//! - **as faíscas** das Centelhas dos cards: as que estão fora da tela (com
//!   200 px de margem) ficam pausadas (`pauseAnimations` no SVG e o brilho em
//!   CSS, pela classe `fora-de-vista`), como o `CentelhaSpark.astro`. Diferença
//!   de propósito: o atual só observa as faíscas que existem quando a página
//!   carrega, e as das fichas montadas depois animam sempre; aqui toda ficha
//!   montada entra no observador. Com `prefers-reduced-motion`, a faísca
//!   animada nem aparece (a parada a substitui, pelo CSS do `Spark`), e o SMIL
//!   dela fica pausado.
//!
//! Diferença de propósito: o "Adicionar à Mesa" tem a classe `besta-info`, e no
//! site atual o clique nele abre também o cartão de Informações, por baixo do
//! diálogo da mesa. Aqui o botão fica fora do seletor do cartão; a mesa não é
//! desta fatia.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    Document, Element, HtmlDialogElement, HtmlElement, HtmlImageElement, IntersectionObserver,
    IntersectionObserverEntry, IntersectionObserverInit, Window,
};

fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    closure.forget();
}

fn by_id<T: JsCast>(document: &Document, id: &str) -> Option<T> {
    document.get_element_by_id(id)?.dyn_into().ok()
}

fn target_closest(ev: &web_sys::Event, selector: &str) -> Option<Element> {
    ev.target()?
        .dyn_into::<Element>()
        .ok()?
        .closest(selector)
        .ok()
        .flatten()
}

fn is_target(ev: &web_sys::Event, el: &Element) -> bool {
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
        .is_some_and(|n| n.is_same_node(Some(el)))
}

fn body_overflow(document: &Document, value: &str) {
    if let Some(body) = document.body() {
        let _ = body.style().set_property("overflow", value);
    }
}

/// `rolarJa`: rola só o necessário para o elemento aparecer, sem rolagem
/// suave.
fn scroll_now(el: &Element) {
    let options = web_sys::ScrollIntoViewOptions::new();
    options.set_block(web_sys::ScrollLogicalPosition::Nearest);
    options.set_behavior(web_sys::ScrollBehavior::Instant);
    el.scroll_into_view_with_scroll_into_view_options(&options);
}

/// O subtítulo do cartão: o texto dos filhos do primeiro `.besta-porte`,
/// unidos por espaço (ou o da descrição, `.besta-con`), com o `·` entre
/// espaços e os espaços juntos, como o `abrirModal`.
fn subtitle(card: &Element) -> String {
    let text = match card.query_selector(".besta-porte").ok().flatten() {
        Some(size) => {
            let nodes = size.child_nodes();
            (0..nodes.length())
                .filter_map(|i| nodes.get(i)?.text_content())
                .collect::<Vec<_>>()
                .join(" ")
        }
        None => String::new(),
    };
    let text = if text.is_empty() {
        card.query_selector(".besta-con")
            .ok()
            .flatten()
            .and_then(|c| c.text_content())
            .unwrap_or_default()
    } else {
        text
    };
    text.replace('·', " · ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

struct View {
    window: Window,
    document: Document,
    lightbox: HtmlElement,
    image: HtmlImageElement,
    caption: Element,
    /// A ficha da criatura que está no visor (`cardDoVisor`).
    card: RefCell<Option<Element>>,
}

impl View {
    /// `abrir`: a imagem, o `alt` (a legenda, ou "Ilustração de" e o nome) e
    /// o nome embaixo.
    fn open(&self, src: &str, name: &str, legend: &str) {
        self.image.set_src(src);
        if legend.is_empty() {
            self.image.set_alt(&format!("Ilustração de {name}"));
        } else {
            self.image.set_alt(legend);
        }
        self.caption.set_text_content(Some(name));
        self.lightbox.set_hidden(false);
        body_overflow(&self.document, "hidden");
    }

    /// `fechar`: esconde, solta a imagem e devolve a página (`devolverFoco`).
    fn close(&self) {
        self.lightbox.set_hidden(true);
        let _ = self.image.remove_attribute("src");
        body_overflow(&self.document, "");
        let Some(card) = self.card.borrow().clone() else {
            return;
        };
        match card
            .query_selector(".arte-lupa")
            .ok()
            .flatten()
            .and_then(|l| l.dyn_into::<HtmlElement>().ok())
        {
            Some(lens) => {
                scroll_now(&lens);
                let options = web_sys::FocusOptions::new();
                options.set_prevent_scroll(true);
                let _ = lens.focus_with_options(&options);
            }
            None => scroll_now(&card),
        }
    }

    /// `cliqueNaArte` de uma criatura sem carrossel: abre o visor.
    fn click_art(&self, target: &Element) {
        let Some(img) = target
            .closest(".arte")
            .ok()
            .flatten()
            .and_then(|a| a.query_selector("img[data-full]").ok().flatten())
        else {
            return;
        };
        let Some(card) = img.closest(".besta").ok().flatten() else {
            return;
        };
        let attr = |n: &str| img.get_attribute(n).unwrap_or_default();
        *self.card.borrow_mut() = Some(card);
        self.open(
            &attr("data-full"),
            &attr("data-nome"),
            &attr("data-legenda"),
        );
    }
}

/// `abrirModal`: o cartão de uma criatura, com o `<template>` pedido.
fn open_card(document: &Document, dialog: &HtmlDialogElement, card: &Element, template: &str) {
    let set = |id: &str, text: &str| {
        if let Some(el) = document.get_element_by_id(id) {
            el.set_text_content(Some(text));
        }
    };
    if let Some(body) = document.get_element_by_id("ib-body") {
        body.set_text_content(None);
        if let Some(t) = card
            .query_selector(template)
            .ok()
            .flatten()
            .and_then(|t| t.dyn_into::<web_sys::HtmlTemplateElement>().ok())
            && let Ok(copy) = t.content().clone_node_with_deep(true)
        {
            let _ = body.append_child(&copy);
        }
    }
    // O nome: o `data-nome` da ficha no site atual; aqui, o primeiro texto
    // do `.besta-nome` (o mesmo, sem o nome em inglês).
    let name = card
        .query_selector(".besta-nome")
        .ok()
        .flatten()
        .and_then(|n| n.first_child())
        .and_then(|n| n.text_content())
        .map_or_default(|t| t.trim().to_string());
    set("ib-nome", &name);
    set("ib-sub", &subtitle(card));
    // A arte da ficha (no site atual, a `img[data-full]`, que toda criatura
    // tem lá; aqui as de carrossel ainda não têm o atributo).
    if let Some(art) = by_id::<HtmlImageElement>(document, "ib-art") {
        if let Some(img) = card
            .query_selector(".arte img")
            .ok()
            .flatten()
            .and_then(|i| i.dyn_into::<HtmlImageElement>().ok())
        {
            art.set_src(&img.src());
            art.set_alt(&name);
            art.set_hidden(false);
        } else {
            let _ = art.remove_attribute("src");
            art.set_hidden(true);
        }
    }
    let _ = dialog.show_modal();
    body_overflow(document, "hidden");
    if let Ok(Some(x)) = dialog.query_selector(".ib-fechar")
        && let Ok(x) = x.dyn_into::<HtmlElement>()
    {
        let _ = x.focus();
    }
}

fn bind_card(document: &Document, list: &Element) {
    let Some(dialog) = by_id::<HtmlDialogElement>(document, "infobox") else {
        return;
    };
    let (doc, dlg) = (document.clone(), dialog.clone());
    listen(list, "click", move |ev| {
        let Some(button) = target_closest(
            &ev,
            ".besta-foot .besta-info:not(.besta-editar):not(.besta-mesa)",
        ) else {
            return;
        };
        let Some(card) = button.closest(".besta").ok().flatten() else {
            return;
        };
        let classes = button.class_list();
        let template = if classes.contains("besta-mech") {
            ".mech-tpl"
        } else if classes.contains("besta-treino") {
            ".treino-tpl"
        } else {
            ".lore-tpl"
        };
        open_card(&doc, &dlg, &card, template);
    });
    // fecha no fundo (o próprio diálogo cobre a tela) e no ✕; o `Esc` é o do
    // navegador
    let d = dialog.clone();
    listen(&dialog, "click", move |ev| {
        let on_close = target_closest(&ev, ".ib-fechar").is_some();
        if on_close || is_target(&ev, &d) {
            d.close();
        }
    });
    let doc = document.clone();
    listen(&dialog, "close", move |_| {
        if let Some(body) = doc.get_element_by_id("ib-body") {
            body.set_text_content(None);
        }
        body_overflow(&doc, "");
    });
}

fn bind_viewer(window: &Window, document: &Document, list: &Element) {
    let (Some(lightbox), Some(image), Some(caption)) = (
        by_id::<HtmlElement>(document, "lightbox"),
        by_id::<HtmlImageElement>(document, "lb-img"),
        document.get_element_by_id("lb-cap"),
    ) else {
        return;
    };
    let view = Rc::new(View {
        window: window.clone(),
        document: document.clone(),
        lightbox,
        image,
        caption,
        card: RefCell::new(None),
    });
    let v = view.clone();
    listen(list, "click", move |ev| {
        if let Some(target) = target_closest(&ev, ".arte img[data-full], .arte .arte-lupa") {
            v.click_art(&target);
        }
    });
    let v = view.clone();
    listen(&view.lightbox, "click", move |ev| {
        let on_close = ev
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .is_some_and(|t| t.class_list().contains("lb-fechar"));
        if on_close || is_target(&ev, &v.lightbox) {
            v.close();
        }
    });
    let v = view.clone();
    listen(&view.window, "keydown", move |ev| {
        let escape = ev
            .dyn_ref::<web_sys::KeyboardEvent>()
            .is_some_and(|k| k.key() == "Escape");
        if escape && !v.lightbox.hidden() {
            v.close();
        }
    });
}

/// O voltar ao topo: aparece depois de 600 px, com a transição da folha.
fn bind_back_to_top(window: &Window, document: &Document) {
    let Some(button) = by_id::<HtmlElement>(document, "ao-topo") else {
        return;
    };
    let update = {
        let (w, b) = (window.clone(), button.clone());
        move || {
            if w.scroll_y().unwrap_or(0.0) > 600.0 {
                b.set_hidden(false);
                let (w, b) = (w.clone(), b.clone());
                leptos::prelude::request_animation_frame(move || {
                    // a rolagem pode ter voltado antes do quadro
                    if w.scroll_y().unwrap_or(0.0) > 600.0 {
                        let _ = b.class_list().add_1("show");
                    }
                });
            } else if !b.hidden() {
                let _ = b.class_list().remove_1("show");
                // O `hidden` volta no `transitionend`, como no site atual. Mas
                // sem transição não há o evento, e o botão ficava invisível e
                // clicável: com movimento reduzido (`transition: none`), ou
                // quando o `show` sai antes de o navegador desenhá-lo. Se a
                // opacidade já é 0 logo depois de tirar a classe, nada vai
                // animar: esconde agora.
                let faded = w
                    .get_computed_style(&b)
                    .ok()
                    .flatten()
                    .and_then(|c| c.get_property_value("opacity").ok())
                    .is_some_and(|o| o.trim() == "0");
                if faded {
                    b.set_hidden(true);
                }
            }
        }
    };
    let b = button.clone();
    listen(&button, "transitionend", move |_| {
        if !b.class_list().contains("show") {
            b.set_hidden(true);
        }
    });
    let w = window.clone();
    listen(&button, "click", move |_| {
        let options = web_sys::ScrollToOptions::new();
        options.set_top(0.0);
        options.set_behavior(web_sys::ScrollBehavior::Smooth);
        w.scroll_to_with_scroll_to_options(&options);
    });
    update();
    listen(window, "scroll", move |_| update());
}

/// As faíscas dos cards: pausadas fora da tela.
pub(super) struct Sparks {
    observer: Option<IntersectionObserver>,
    reduced: bool,
}

impl Sparks {
    fn new(window: &Window) -> Sparks {
        let reduced = window
            .match_media("(prefers-reduced-motion: reduce)")
            .ok()
            .flatten()
            .is_some_and(|m| m.matches());
        if reduced {
            return Sparks {
                observer: None,
                reduced,
            };
        }
        let callback = Closure::<dyn FnMut(js_sys::Array)>::new(|entries: js_sys::Array| {
            for e in entries.iter() {
                let Ok(e) = e.dyn_into::<IntersectionObserverEntry>() else {
                    continue;
                };
                let Ok(svg) = e.target().dyn_into::<web_sys::SvgsvgElement>() else {
                    continue;
                };
                let on = e.is_intersecting();
                let _ = svg.class_list().toggle_with_force("fora-de-vista", !on);
                if on {
                    svg.unpause_animations();
                } else {
                    svg.pause_animations();
                }
            }
        });
        let init = IntersectionObserverInit::new();
        init.set_root_margin("200px");
        let observer =
            IntersectionObserver::new_with_options(callback.as_ref().unchecked_ref(), &init).ok();
        callback.forget();
        Sparks { observer, reduced }
    }

    /// Observa as faíscas animadas dentro de `root` (um card que entrou).
    pub(super) fn watch(&self, root: &Element) {
        let Ok(found) = root.query_selector_all("svg.centelha-spark.animated") else {
            return;
        };
        for i in 0..found.length() {
            let Some(svg) = found
                .get(i)
                .and_then(|n| n.dyn_into::<web_sys::SvgsvgElement>().ok())
            else {
                continue;
            };
            match &self.observer {
                Some(io) => io.observe(&svg),
                None if self.reduced => svg.pause_animations(),
                None => {}
            }
        }
    }
}

/// Liga o visor, o cartão, o voltar ao topo e as faíscas, e devolve as
/// faíscas para a montagem observar as fichas que entram.
pub(super) fn start(window: &Window, document: &Document, list: &Element) -> Sparks {
    bind_viewer(window, document, list);
    bind_card(document, list);
    bind_back_to_top(window, document);
    let sparks = Sparks::new(window);
    sparks.watch(list);
    sparks
}
