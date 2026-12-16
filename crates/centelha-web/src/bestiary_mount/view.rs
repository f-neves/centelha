//! O visor da arte, o cartão flutuante, o voltar ao topo e as faíscas da página
//! do bestiário (fatia 7, tarefa 054), e o andar entre criaturas (fatia 8,
//! tarefa 056; a lista das imagens de cada criatura vem de `gallery.rs`).
//!
//! Port do `bestiario.astro` do site atual (fonte fixada em 0f0c6e3e):
//! - **o visor** (`#lightbox`): o clique na arte de uma criatura abre a
//!   imagem inteira (`data-full`), com o nome na legenda e a legenda da
//!   imagem no `alt` (o `cliqueNaArte`, o `abrirCard` e o `abrir`). Pedido
//!   do autor de 16/12/2026: a arte abre direto o visor, também na criatura
//!   de várias imagens, que aparecem nas miniaturas; o carrossel do site
//!   atual saiu. Fecha no fundo, no ✕ e no `Esc`; ao fechar, a ficha rola até
//!   aparecer, sem rolagem suave (o `devolverFoco`, com o `rolarJa`), e o
//!   foco vai para a lupa, se houver;
//! - **o visor grande** (pedido do autor de 16/12/2026): a imagem no meio,
//!   os botões redondos de criatura anterior e próxima nas bordas da tela, e
//!   à direita as miniaturas das outras imagens da mesma criatura (quando ela
//!   tem mais de uma). As setas ← e → trocam de criatura e ↑ e ↓, de imagem;
//!   o arrasto na imagem para os lados (mouse, dedo ou caneta) também.
//!   O clique fora da imagem fecha;
//! - **o andar entre criaturas**: os botões "Criatura anterior" e "Próxima
//!   criatura" do visor, e ← e →, andam pela lista
//!   que a página mostra agora (na ordem dela, só as fichas à vista que têm
//!   arte), sem dar a volta: nas pontas o botão fica desligado. Se ainda há
//!   fichas adiadas, o primeiro passo monta todas antes de olhar (o
//!   `montarTodas`), e até lá o "Próxima" fica aceso. A vizinha abre pelo
//!   mesmo caminho do clique na arte, e o foco fica no botão usado (ou no ✕,
//!   se ele desligou);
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
//! - **a troca de Forma** (tarefa 107): o seletor "Forma" do card mostra o painel da forma escolhida (o
//!   script do `BestaCard.astro`, fonte 05ec83bc).
//!
//! Diferença de propósito: o "Adicionar à Mesa" tem a classe `besta-info`, e no
//! site atual o clique nele abre também o cartão de Informações, por baixo do
//! diálogo da mesa. Aqui o botão fica fora do seletor do cartão; a mesa não é
//! desta fatia.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    Document, Element, HtmlDialogElement, HtmlElement, HtmlImageElement, IntersectionObserver,
    IntersectionObserverEntry, IntersectionObserverInit, Window,
};

pub(super) fn listen(
    target: &web_sys::EventTarget,
    event: &str,
    f: impl FnMut(web_sys::Event) + 'static,
) {
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
    closure.forget();
}

pub(super) fn by_id<T: JsCast>(document: &Document, id: &str) -> Option<T> {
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

pub(super) fn is_target(ev: &web_sys::Event, el: &Element) -> bool {
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
        .is_some_and(|n| n.is_same_node(Some(el)))
}

pub(super) fn body_overflow(document: &Document, value: &str) {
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

/// `devolverFocoJa`: o foco no elemento, sem rolagem suave e, se ele não
/// está à vista, no meio da janela, longe das barras fixas (o
/// `focus_steady` da tarefa 057; tarefa 058).
pub(super) fn focus_now(el: &HtmlElement) {
    crate::cards::focus_steady(el);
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

/// O visor: um `<dialog>` modal (tarefa 058).
#[derive(Clone)]
pub(super) struct Lightbox {
    document: Document,
    root: HtmlDialogElement,
    image: HtmlImageElement,
    caption: Element,
    /// A coluna das miniaturas (`#lb-minis`): as imagens da mesma criatura.
    thumbs: Option<Element>,
    shots: Rc<RefCell<Vec<Shot>>>,
    index: Rc<Cell<usize>>,
    name: Rc<RefCell<String>>,
}

/// Uma imagem do visor: o endereço, o da miniatura (vazio se não há) e a
/// legenda (vazia se não há).
pub(super) type Shot = (String, String, String);

impl Lightbox {
    /// As imagens de uma criatura, mostrando a `start`; com duas ou mais, as
    /// miniaturas aparecem ao lado.
    pub(super) fn open_set(&self, shots: Vec<Shot>, start: usize, name: &str) {
        name.clone_into(&mut self.name.borrow_mut());
        *self.shots.borrow_mut() = shots;
        self.build_thumbs();
        if !self.root.open() {
            let _ = self.root.show_modal();
        }
        // depois do `show_modal`: com o diálogo à vista, a miniatura marcada
        // rola até aparecer
        self.show(start);
        body_overflow(&self.document, "hidden");
    }

    /// A imagem `i`: o `alt` (a legenda, ou "Ilustração de" e o nome), o
    /// nome embaixo e a miniatura marcada.
    fn show(&self, i: usize) {
        let n = self.shots.borrow().len();
        if n == 0 {
            return;
        }
        let idx = i % n;
        self.index.set(idx);
        let Some((src, _, legend)) = self.shots.borrow().get(idx).cloned() else {
            return;
        };
        let name = self.name.borrow().clone();
        // a imagem nova começa no tamanho do visor
        crate::zoom::reset(&self.root);
        self.image.set_src(&src);
        if legend.is_empty() {
            self.image.set_alt(&format!("Ilustração de {name}"));
        } else {
            self.image.set_alt(&legend);
        }
        self.caption.set_text_content(Some(&name));
        let Some(thumbs) = &self.thumbs else {
            return;
        };
        let Ok(minis) = thumbs.query_selector_all(".lb-mini") else {
            return;
        };
        for k in 0..minis.length() {
            let Some(b) = minis.get(k).and_then(|b| b.dyn_into::<Element>().ok()) else {
                continue;
            };
            let current = k as usize == idx;
            let _ = b.class_list().toggle_with_force("atual", current);
            let _ = b.set_attribute("aria-current", if current { "true" } else { "false" });
            if current {
                let options = web_sys::ScrollIntoViewOptions::new();
                options.set_block(web_sys::ScrollLogicalPosition::Nearest);
                options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
                b.scroll_into_view_with_scroll_into_view_options(&options);
            }
        }
    }

    /// A imagem anterior ou a seguinte da mesma criatura, dando a volta.
    pub(super) fn step(&self, forward: bool) {
        let n = self.shots.borrow().len();
        if n < 2 {
            return;
        }
        let i = self.index.get();
        self.show(if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        });
    }

    /// As miniaturas: só com duas imagens ou mais.
    fn build_thumbs(&self) {
        let Some(thumbs) = &self.thumbs else {
            return;
        };
        thumbs.set_text_content(None);
        let shots = self.shots.borrow().clone();
        let n = shots.len();
        let _ = thumbs.toggle_attribute_with_force("hidden", n < 2);
        if n < 2 {
            return;
        }
        for (k, (src, mini, _)) in shots.iter().enumerate() {
            let Ok(b) = self.document.create_element("button") else {
                continue;
            };
            let _ = b.set_attribute("type", "button");
            b.set_class_name("lb-mini");
            let _ = b.set_attribute("aria-label", &format!("Imagem {} de {n}", k + 1));
            let _ = b.set_attribute("data-i", &k.to_string());
            if let Ok(img) = self.document.create_element("img") {
                let _ = img.set_attribute("src", if mini.is_empty() { src } else { mini });
                let _ = img.set_attribute("alt", "");
                let _ = img.set_attribute("loading", "lazy");
                let _ = img.set_attribute("decoding", "async");
                let _ = b.append_child(&img);
            }
            let _ = thumbs.append_child(&b);
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.root.open()
    }
}

/// Os dois botões de andar entre criaturas de um visor.
struct NavPair {
    previous: HtmlElement,
    next: HtmlElement,
}

impl NavPair {
    fn read(document: &Document, prefix: &str) -> Option<NavPair> {
        Some(NavPair {
            previous: by_id(document, &format!("{prefix}-crt-ant"))?,
            next: by_id(document, &format!("{prefix}-crt-prox"))?,
        })
    }
}

/// `pintarBotao`: desligado sem vizinha; o nome dela embaixo do rótulo, no
/// `aria-label` e o atalho no `title`.
fn paint(button: &HtmlElement, neighbor: Option<&Element>, on: bool, label: &str, shortcut: &str) {
    let _ = js_sys::Reflect::set(button, &"disabled".into(), &(!on).into());
    let name = if on {
        neighbor
            .and_then(|n| n.get_attribute("data-nome"))
            .unwrap_or_default()
    } else {
        String::new()
    };
    if let Ok(Some(span)) = button.query_selector(".crt-nome") {
        span.set_text_content(Some(&name));
    }
    let aria = if name.is_empty() {
        label.to_string()
    } else {
        format!("{label}: {name}")
    };
    let _ = button.set_attribute("aria-label", &aria);
    button.set_title(&format!("{label} ({shortcut})"));
}

struct View {
    document: Document,
    list: Element,
    lightbox: Lightbox,
    nav: Option<NavPair>,
    /// A ficha da criatura que está no visor (`cardDoVisor`).
    card: RefCell<Option<Element>>,
    /// `montarTodas`: a montagem a liga depois de criar a página.
    mount_all: MountAll,
}

/// O `montarTodas` da montagem, para o andar entre criaturas.
pub(super) type MountAll = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

impl View {
    /// `fechar`: esconde, solta a imagem e devolve a página (`devolverFoco`).
    fn close(&self, no_focus: bool) {
        self.lightbox.root.close();
        let _ = self.lightbox.image.remove_attribute("src");
        if let Some(t) = &self.lightbox.thumbs {
            t.set_text_content(None);
        }
        body_overflow(&self.document, "");
        if !no_focus {
            self.return_focus();
        }
    }

    /// `devolverFoco`: a lupa da criatura em que se fechou, ou, sem lupa, a
    /// ficha só rola até aparecer.
    fn return_focus(&self) {
        let Some(card) = self.card.borrow().clone() else {
            return;
        };
        match card
            .query_selector(".arte-lupa")
            .ok()
            .flatten()
            .and_then(|l| l.dyn_into::<HtmlElement>().ok())
        {
            Some(lens) => focus_now(&lens),
            None => scroll_now(&card),
        }
    }

    /// `abrirCard`: a criatura no visor, com todas as imagens dela, a
    /// primeira à vista. Pedido do autor de 16/12/2026: a arte abre direto o
    /// visor; o carrossel saiu.
    fn open_card(&self, card: &Element) {
        let Some(img) = card.query_selector(".arte img[data-full]").ok().flatten() else {
            return;
        };
        *self.card.borrow_mut() = Some(card.clone());
        let attr = |n: &str| img.get_attribute(n).unwrap_or_default();
        let name = attr("data-nome");
        let shots = img
            .get_attribute("data-galeria")
            .and_then(|t| super::gallery::shots(&t))
            .unwrap_or_else(|| vec![(attr("data-full"), String::new(), attr("data-legenda"))]);
        self.lightbox.open_set(shots, 0, &name);
        self.update_nav();
    }

    /// `cliqueNaArte`: a arte ou a lupa de uma ficha.
    fn click_art(&self, target: &Element) {
        let Some(card) = target
            .closest(".arte")
            .ok()
            .flatten()
            .filter(|a| a.query_selector("img[data-full]").ok().flatten().is_some())
            .and_then(|a| a.closest(".besta").ok().flatten())
        else {
            return;
        };
        // ao fechar, o foco vai para a lupa do card (`devolverFoco`)
        self.open_card(&card);
    }

    /// As fichas à vista que têm arte, na ordem da página.
    fn visible(&self) -> Vec<Element> {
        let Ok(found) = self.list.query_selector_all(".besta") else {
            return Vec::new();
        };
        (0..found.length())
            .filter_map(|i| found.get(i)?.dyn_into::<HtmlElement>().ok())
            .filter(|c| {
                c.style().get_property_value("display").unwrap_or_default() != "none"
                    && c.query_selector(".arte img[data-full]")
                        .ok()
                        .flatten()
                        .is_some()
            })
            .map(Element::from)
            .collect()
    }

    fn deferred_left(&self) -> bool {
        self.list
            .query_selector("template.besta-adiada")
            .ok()
            .flatten()
            .is_some()
    }

    /// `vizinha`: a ficha antes (`-1`) ou depois (`1`) da do visor; com
    /// `mount`, monta antes as adiadas que faltam.
    fn neighbor(&self, dir: isize, mount: bool) -> Option<Element> {
        let card = self.card.borrow().clone()?;
        if mount && self.deferred_left() {
            let f = self.mount_all.borrow().clone();
            if let Some(f) = f {
                f();
            }
        }
        let v = self.visible();
        let k = v.iter().position(|c| c.is_same_node(Some(&card)))?;
        let j = k.checked_add_signed(dir)?;
        v.get(j).cloned()
    }

    /// `atualizarNav`
    fn update_nav(&self) {
        let (previous, next) = (self.neighbor(-1, false), self.neighbor(1, false));
        // Com fichas ainda adiadas, o fim da lista de agora não é o fim.
        let next_on = next.is_some() || (self.card.borrow().is_some() && self.deferred_left());
        if let Some(pair) = &self.nav {
            paint(
                &pair.previous,
                previous.as_ref(),
                previous.is_some(),
                "Criatura anterior",
                "←",
            );
            paint(&pair.next, next.as_ref(), next_on, "Próxima criatura", "→");
        }
    }

    /// `navegar`: abre a vizinha; o foco fica no botão usado, ou no ✕ se ele
    /// desligou.
    fn navigate(&self, dir: isize) {
        let Some(target) = self.neighbor(dir, true) else {
            self.update_nav();
            return;
        };
        self.open_card(&target);
        let Some(pair) = &self.nav else {
            return;
        };
        let button = if dir > 0 { &pair.next } else { &pair.previous };
        let disabled = js_sys::Reflect::get(button, &"disabled".into())
            .ok()
            .and_then(|d| d.as_bool())
            .unwrap_or(false);
        let close = self
            .lightbox
            .root
            .query_selector(".lb-fechar")
            .ok()
            .flatten()
            .and_then(|x| x.dyn_into::<HtmlElement>().ok());
        let focus = if disabled {
            close
        } else {
            Some(button.clone())
        };
        if let Some(f) = focus {
            let _ = f.focus();
        }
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

/// O seletor "Forma" de cada card (port do script do `BestaCard.astro`): a forma escolhida mostra o seu painel e
/// esconde os outros, e fora da forma principal os botões de Poderes e de Habilidades somem (as formas trazem os
/// delas no próprio painel). Ouve o `change` no documento, como o site atual: vale para as fichas montadas depois.
fn bind_forms(document: &Document) {
    listen(document, "change", |ev| {
        let Some(select) = target_closest(&ev, ".besta-forma-escolha")
            .and_then(|e| e.dyn_into::<web_sys::HtmlSelectElement>().ok())
        else {
            return;
        };
        let Some(card) = select.closest(".besta").ok().flatten() else {
            return;
        };
        let value = select.value();
        let main = select.selected_index() == 0;
        let each = |selector: &str, hide: &dyn Fn(&HtmlElement) -> bool| {
            let Ok(found) = card.query_selector_all(selector) else {
                return;
            };
            for i in 0..found.length() {
                if let Some(el) = found.get(i).and_then(|n| n.dyn_into::<HtmlElement>().ok()) {
                    el.set_hidden(hide(&el));
                }
            }
        };
        each("[data-forma-painel]", &|p| {
            p.get_attribute("data-forma-painel").as_deref() != Some(value.as_str())
        });
        each(".besta-mech, .besta-treino", &|_| !main);
    });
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

/// O arrasto mínimo, em px, que troca a imagem do visor.
const SWIPE_PX: f64 = 40.0;

/// Por quanto tempo, depois de um arrasto, o clique na imagem não amplia.
const CLICK_AFTER_SWIPE_MS: f64 = 400.0;

/// O arrasto na imagem, para os lados e de 40 px ou mais, passa para a imagem
/// anterior ou a seguinte da mesma criatura: com o mouse, o dedo ou a caneta
/// (pedido do autor de 16/12/2026; o carrossel só tinha o toque). Vale só
/// com um ponteiro do começo ao fim e sem a ampliação do clique; o clique que
/// vem logo depois do arrasto não amplia nem fecha. Arrasto menor continua
/// sendo clique. A imagem não se arrasta como arquivo (`dragstart`), e o CSS
/// (`touch-action: pan-y`) deixa a rolagem vertical do celular com a página.
fn bind_swipe(lightbox: &Lightbox) {
    // o ponteiro que começou o gesto e onde; nada sem gesto válido
    let start = Rc::new(Cell::new(None::<(i32, f64, f64)>));
    let swiped_at = Rc::new(Cell::new(f64::NEG_INFINITY));
    let image = lightbox.image.clone();
    let _ = image.set_attribute("draggable", "false");
    listen(&image, "dragstart", |ev| ev.prevent_default());
    let pointer = |ev: &web_sys::Event| ev.dyn_ref::<web_sys::PointerEvent>().cloned();
    let (s, root, img) = (start.clone(), lightbox.root.clone(), image.clone());
    listen(&image, "pointerdown", move |ev| {
        let Some(p) = pointer(&ev) else {
            return;
        };
        // um segundo ponteiro, outro botão ou a imagem ampliada desfazem o
        // gesto
        if s.get().is_some() || p.button() != 0 || root.class_list().contains("zoom-mais") {
            s.set(None);
            return;
        }
        s.set(Some((
            p.pointer_id(),
            f64::from(p.client_x()),
            f64::from(p.client_y()),
        )));
        let _ = img.set_pointer_capture(p.pointer_id());
    });
    let (s, w, lb) = (start.clone(), swiped_at.clone(), lightbox.clone());
    listen(&image, "pointerup", move |ev| {
        let Some(p) = pointer(&ev) else {
            return;
        };
        let Some((id, x0, y0)) = s.get() else {
            return;
        };
        if id != p.pointer_id() {
            return;
        }
        s.set(None);
        let dx = f64::from(p.client_x()) - x0;
        let dy = f64::from(p.client_y()) - y0;
        if dx.abs() >= SWIPE_PX && dx.abs() > dy.abs() {
            // no toque o navegador não dispara clique depois do arrasto: a
            // trava é só do mouse e da caneta
            if p.pointer_type() != "touch" {
                w.set(js_sys::Date::now());
            }
            lb.step(dx < 0.0);
        }
    });
    for event in ["pointercancel", "lostpointercapture"] {
        let s = start.clone();
        listen(&image, event, move |_| s.set(None));
    }
    // O clique que o navegador dispara no fim do arrasto para no visor, antes
    // da imagem (não amplia) e do fundo (não fecha). A trava vale para um
    // clique só, e nunca para um botão: o ✕, as miniaturas e os de andar.
    let options = web_sys::AddEventListenerOptions::new();
    options.set_capture(true);
    let img = image.clone();
    let c = Closure::<dyn FnMut(web_sys::Event)>::new(move |ev: web_sys::Event| {
        if js_sys::Date::now() - swiped_at.get() >= CLICK_AFTER_SWIPE_MS {
            return;
        }
        swiped_at.set(f64::NEG_INFINITY);
        let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let on_image = t.is_same_node(Some(&img));
        let on_background = t.closest("figure, button").ok().flatten().is_none();
        if on_image || on_background {
            ev.stop_immediate_propagation();
            ev.prevent_default();
        }
    });
    let _ = lightbox
        .root
        .add_event_listener_with_callback_and_add_event_listener_options(
            "click",
            c.as_ref().unchecked_ref(),
            &options,
        );
    c.forget();
}

fn bind_viewer(document: &Document, list: &Element) -> MountAll {
    let mount_all: MountAll = Rc::new(RefCell::new(None));
    let (Some(root), Some(image), Some(caption)) = (
        by_id::<HtmlDialogElement>(document, "lightbox"),
        by_id::<HtmlImageElement>(document, "lb-img"),
        document.get_element_by_id("lb-cap"),
    ) else {
        return mount_all;
    };
    let lightbox = Lightbox {
        document: document.clone(),
        root,
        image,
        caption,
        thumbs: document.get_element_by_id("lb-minis"),
        shots: Rc::new(RefCell::new(Vec::new())),
        index: Rc::new(Cell::new(0)),
        name: Rc::new(RefCell::new(String::new())),
    };
    // o clique na imagem amplia mais (e não fecha o visor)
    crate::zoom::bind(&lightbox.root, &lightbox.image);
    // um ouvinte só para as miniaturas, que mudam a cada abertura
    if let Some(thumbs) = &lightbox.thumbs {
        let lb = lightbox.clone();
        listen(thumbs, "click", move |ev| {
            let i = target_closest(&ev, ".lb-mini[data-i]")
                .and_then(|b| b.get_attribute("data-i"))
                .and_then(|i| i.parse::<usize>().ok());
            if let Some(i) = i {
                lb.show(i);
            }
        });
    }
    bind_swipe(&lightbox);
    let nav = NavPair::read(document, "lb");
    let view = Rc::new(View {
        document: document.clone(),
        list: list.clone(),
        lightbox,
        nav,
        card: RefCell::new(None),
        mount_all: mount_all.clone(),
    });
    let v = view.clone();
    listen(list, "click", move |ev| {
        if let Some(target) = target_closest(&ev, ".arte img[data-full], .arte .arte-lupa") {
            v.click_art(&target);
        }
    });
    let v = view.clone();
    listen(&view.lightbox.root, "click", move |ev| {
        let on_close = ev
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .is_some_and(|t| t.class_list().contains("lb-fechar"));
        // fora da imagem fecha: o fundo, a moldura, a legenda; os botões de
        // andar entre criaturas, não (o clique na imagem nem chega aqui)
        let on_button = ev
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .and_then(|t| t.closest("button").ok().flatten())
            .is_some();
        if on_close || is_target(&ev, &v.lightbox.root) || !on_button {
            v.close(false);
        }
    });
    // O `Esc` é o do navegador: fecha o diálogo de cima. Se foi ele que
    // fechou o visor, a limpeza e o foco vêm aqui (a imagem ainda está lá).
    let v = view.clone();
    listen(&view.lightbox.root, "close", move |_| {
        if !v.lightbox.is_open() && v.lightbox.image.has_attribute("src") {
            v.close(false);
        }
    });
    if let Some(pair) = &view.nav {
        for (button, dir) in [(&pair.previous, -1), (&pair.next, 1)] {
            let v = view.clone();
            listen(button, "click", move |_| v.navigate(dir));
        }
    }
    // No visor, ← e → (com ou sem Shift) trocam de criatura e ↑ e ↓, de
    // imagem.
    let v = view.clone();
    listen(document, "keydown", move |ev| {
        let Some(k) = ev.dyn_ref::<web_sys::KeyboardEvent>() else {
            return;
        };
        if k.ctrl_key() || k.alt_key() || k.meta_key() {
            return;
        }
        if !v.lightbox.is_open() {
            return;
        }
        match k.key().as_str() {
            "ArrowLeft" => v.navigate(-1),
            "ArrowRight" => v.navigate(1),
            "ArrowUp" => v.lightbox.step(false),
            "ArrowDown" => v.lightbox.step(true),
            _ => return,
        }
        ev.prevent_default();
    });
    mount_all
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

/// Liga o visor, o cartão, o voltar ao topo e as faíscas, e
/// devolve as faíscas, para a montagem observar as fichas que entram, e o
/// lugar do `montarTodas`, que a montagem preenche.
pub(super) fn start(window: &Window, document: &Document, list: &Element) -> (Sparks, MountAll) {
    let mount_all = bind_viewer(document, list);
    bind_card(document, list);
    bind_forms(document);
    bind_back_to_top(window, document);
    let sparks = Sparks::new(window);
    sparks.watch(list);
    (sparks, mount_all)
}
