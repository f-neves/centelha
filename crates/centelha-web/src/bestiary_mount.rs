//! A ilha da página do bestiário: a montagem das fichas adiadas, o permalink e
//! os ids antigos (fatia 5, tarefa 051), e os filtros, a busca, a ordem, o
//! contador e as fixadas (fatia 6, tarefa 053).
//!
//! Port do script do `bestiario.astro` do site atual (fonte fixada em
//! 30d35272): o `apply()`, o `sortCards()`, as fixadas e as fichas adiadas. A
//! página nasce com as 40 primeiras fichas abertas e as outras em
//! `<template class="besta-adiada">`, que o navegador lê mas não estiliza, não
//! dispõe e não pinta. A ilha:
//! - lê as fixadas guardadas (`centelha:bestiario:fixadas`) e monta antes as
//!   adiadas que estão entre elas, para irem para o topo já na primeira ordem;
//! - liga o painel: as caixas e a busca reaplicam o filtro (`apply`), o
//!   critério e o sentido reordenam (`sort`), e o botão de fixar de cada card
//!   fixa ou desfixa, até 6, com o aviso do limite;
//! - sem `#id` no endereço, depois de dois quadros, monta 24 por quadro, na
//!   ordem da página, e reaplica filtro e ordem a cada fatia (montar todas de
//!   uma vez travaria a página numa máquina modesta, e sem reaplicar uma busca
//!   digitada no meio deixaria passar quem chegou depois);
//! - com `#id`, monta todas de uma vez, aplica filtro e ordem, acha o alvo
//!   (pelo id, ou pelo id novo de um id antigo, como o `alvoDoEndereco`), tira
//!   o `content-visibility` da lista (`.besta-list.sem-cv`, para a conta de
//!   onde a ficha está ser exata) e, no quadro seguinte, navega de novo para a
//!   âncora, o que rola até o card e o faz `:target`.
//!
//! A ilha não faz conta: lê os atributos que o gerador escreveu (`CardRow` e
//! os `data-ord-*` do `CardRanks`) e chama o motor (`matches_row`,
//! `sort_ranked`, `toggle_pin`). Nada de `serde_json` nem do `collate`.
//!
//! Diferença registrada (R35): o terreno compara pela lista de terrenos da
//! criatura (`matches_row`), e a caixa "qualquer; pântano e imundície" acha
//! quem o tem; o site atual nunca acha.
//!
//! No fim da montagem, `<html data-bestiario-montado>`: a P2 espera por ele
//! (ADR 0006, item 3). O site atual não tem esse atributo.
//!
//! Os ids antigos vêm do bloco `<script type="application/json"
//! id="ids-antigos">` que o gerador escreve com o
//! `content/data/ids-antigos.json`.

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

/// O texto do contador (`.bf-count`), como a fonte: "1 adversário", "N
/// adversários" (o zero também no plural).
pub fn count_text(n: usize) -> String {
    format!("{n} adversário{}", if n == 1 { "" } else { "s" })
}

/// O aviso de quem tenta fixar além do limite, como a fonte.
pub fn pins_full_text() -> String {
    format!(
        "Só dá para fixar {} criaturas ao mesmo tempo. Desfixe uma para trocar.",
        centelha_engine::bestiary_page::PINS_MAX
    )
}

/// A ilha da página do bestiário (sem desenho).
#[island]
pub fn BestiaryMount() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

#[cfg(feature = "hydrate")]
mod gallery;
#[cfg(feature = "hydrate")]
mod view;

#[cfg(feature = "hydrate")]
mod browser {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use centelha_engine::bestiary_page::{
        CardFilters, CardRanks, CardRow, PINS_STORAGE_KEY, PinChange, RankedCard, SortKey,
        matches_row, sort_ranked, toggle_pin,
    };
    use leptos::prelude::request_animation_frame;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use web_sys::{Document, Element, HtmlElement, HtmlTemplateElement, Window};

    use super::{MOUNTED_ATTRIBUTE, OLD_IDS_ID, PER_FRAME, count_text, pins_full_text};

    /// Um card na página: o elemento, o botão de fixar e o que o filtro e a
    /// ordem leem dos atributos.
    struct Card {
        el: HtmlElement,
        pin: Option<Element>,
        row: CardRow,
        ranks: CardRanks,
    }

    impl Card {
        fn read(el: Element) -> Option<Card> {
            let attr = |names: &[&'static str]| -> Vec<(&'static str, String)> {
                names
                    .iter()
                    .map(|n| (*n, el.get_attribute(n).unwrap_or_default()))
                    .collect()
            };
            let row = attr(&CardRow::ATTRIBUTES);
            let ranks = attr(&CardRanks::ATTRIBUTES);
            Some(Card {
                row: CardRow::from_attributes(row.iter().map(|(n, v)| (*n, v.as_str()))),
                ranks: CardRanks::from_attributes(ranks.iter().map(|(n, v)| (*n, v.as_str()))),
                pin: el.query_selector(".besta-pin").ok().flatten(),
                el: el.dyn_into().ok()?,
            })
        }
    }

    struct Page {
        window: Window,
        document: Document,
        list: Element,
        cards: RefCell<Vec<Card>>,
        pins: RefCell<Vec<String>>,
        /// O sentido da ordem: `1` cresce, `-1` decresce.
        dir: Cell<i32>,
        /// As faíscas das fichas, pausadas fora da tela.
        sparks: super::view::Sparks,
    }

    fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let _ = target.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        closure.forget();
    }

    fn value_of(el: &JsValue) -> String {
        js_sys::Reflect::get(el, &JsValue::from_str("value"))
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default()
    }

    impl Page {
        /// `lerFixadas`: a lista guardada, ou vazia se não há ou não é uma
        /// lista.
        fn read_pins(&self) -> Vec<String> {
            let Some(text) = self
                .window
                .local_storage()
                .ok()
                .flatten()
                .and_then(|s| s.get_item(PINS_STORAGE_KEY).ok().flatten())
            else {
                return Vec::new();
            };
            js_sys::JSON::parse(&text)
                .ok()
                .and_then(|v| v.dyn_into::<js_sys::Array>().ok())
                .map_or_default(|a| a.iter().filter_map(|v| v.as_string()).collect())
        }

        /// `salvarFixadas`: com o armazenamento bloqueado, fica sem guardar.
        fn save_pins(&self) {
            let list = self
                .pins
                .borrow()
                .iter()
                .map(|p| JsValue::from_str(p))
                .collect::<js_sys::Array>();
            if let (Ok(Some(storage)), Ok(text)) =
                (self.window.local_storage(), js_sys::JSON::stringify(&list))
            {
                let _ = storage.set_item(PINS_STORAGE_KEY, &String::from(text));
            }
        }

        /// Troca uma ficha adiada pelo conteúdo e guarda o card.
        fn mount(&self, t: &HtmlTemplateElement) {
            let content = t.content();
            let card = content.query_selector(".besta").ok().flatten();
            let _ = t.replace_with_with_node_1(&content);
            if let Some(card) = &card {
                self.sparks.watch(card);
            }
            if let Some(card) = card.and_then(Card::read) {
                self.cards.borrow_mut().push(card);
            }
        }

        fn deferred(&self) -> Vec<HtmlTemplateElement> {
            let Ok(found) = self.list.query_selector_all("template.besta-adiada") else {
                return Vec::new();
            };
            (0..found.length())
                .filter_map(|i| found.get(i)?.dyn_into().ok())
                .collect()
        }

        /// `montarFatia`: troca até `count` fichas adiadas, na ordem da
        /// página, e devolve quantas ainda faltam.
        fn mount_slice(&self, count: usize) -> usize {
            let deferred = self.deferred();
            let take = count.min(deferred.len());
            for t in &deferred[..take] {
                self.mount(t);
            }
            deferred.len() - take
        }

        /// Os filtros marcados no painel (`val` e `checked` da fonte).
        fn filters(&self) -> CardFilters {
            let val = |key: &str| {
                self.document
                    .query_selector(&format!("[data-bf=\"{key}\"]"))
                    .ok()
                    .flatten()
                    .map_or_default(|el| value_of(&el).trim().to_lowercase())
            };
            let checked = |key: &str| -> Vec<String> {
                let Ok(found) = self
                    .document
                    .query_selector_all(&format!("[data-bf=\"{key}\"]:checked"))
                else {
                    return Vec::new();
                };
                (0..found.length())
                    .filter_map(|i| found.get(i))
                    .map(|el| value_of(&el))
                    .collect()
            };
            CardFilters {
                text: val("q"),
                spark: val("centelha"),
                kinds: checked("tipo"),
                sizes: checked("porte"),
                terrains: checked("terreno"),
                climates: checked("clima"),
                path: val("proeza"),
                art: val("feiticaria"),
                only_without_image: !checked("semimg").is_empty(),
            }
        }

        /// `apply()`: mostra quem passa no filtro e as fixadas (mesmo fora
        /// dele), acende o botão de fixar e conta só quem passa.
        fn apply(&self) {
            let filters = self.filters();
            let pins = self.pins.borrow();
            let mut n = 0;
            for c in self.cards.borrow().iter() {
                let ok = matches_row(&c.row, &filters);
                let pinned = pins.contains(&c.row.id);
                let _ =
                    c.el.style()
                        .set_property("display", if ok || pinned { "" } else { "none" });
                n += usize::from(ok);
                let _ = c.el.class_list().toggle_with_force("fixada", pinned);
                if let Some(pin) = &c.pin {
                    let _ = pin.class_list().toggle_with_force("ativo", pinned);
                    let _ =
                        pin.set_attribute("aria-pressed", if pinned { "true" } else { "false" });
                    let _ = pin.set_attribute(
                        "title",
                        if pinned {
                            "Desfixar"
                        } else {
                            "Fixar para comparar"
                        },
                    );
                    if let Ok(Some(icon)) = pin.query_selector(".besta-pin-ic") {
                        icon.set_text_content(Some(if pinned { "★" } else { "☆" }));
                    }
                }
            }
            if let Ok(Some(count)) = self.document.query_selector(".bf-count") {
                count.set_text_content(Some(&count_text(n)));
            }
        }

        fn sort_key(&self) -> SortKey {
            self.document
                .get_element_by_id("ord-key")
                .and_then(|el| SortKey::from_id(&value_of(&el)))
                .unwrap_or(SortKey::Name)
        }

        /// `sortCards()`: as fixadas na frente, na ordem em que foram fixadas,
        /// e o resto pelo critério e o sentido, com o desempate por nome; os
        /// cards vão para o fim da lista, nessa ordem.
        fn sort(&self) {
            let cards = self.cards.borrow();
            let mut ranked: Vec<RankedCard<'_>> = cards
                .iter()
                .map(|c| RankedCard {
                    id: &c.row.id,
                    ranks: c.ranks,
                })
                .collect();
            sort_ranked(
                &mut ranked,
                self.sort_key(),
                self.dir.get(),
                &self.pins.borrow(),
            );
            let fragment = self.document.create_document_fragment();
            for r in &ranked {
                if let Some(el) = self.document.get_element_by_id(r.id) {
                    let _ = fragment.append_child(&el);
                }
            }
            let _ = self.list.append_child(&fragment);
        }

        fn set_arrow(&self) {
            if let Ok(Some(arrow)) = self.document.query_selector("#ord-dir .ord-arw") {
                arrow.set_text_content(Some(if self.dir.get() == 1 { "↑" } else { "↓" }));
            }
        }

        /// O clique em fixar: fixa ou desfixa; no limite, só o aviso.
        fn toggle(&self, id: &str) {
            let change = toggle_pin(&mut self.pins.borrow_mut(), id);
            if change == PinChange::Full {
                crate::ui_dialog::dialog(
                    &self.document,
                    "Limite de fixadas",
                    &pins_full_text(),
                    "Entendi",
                    None,
                    false,
                    || {},
                );
                return;
            }
            self.save_pins();
            self.sort();
            self.apply();
        }
    }

    fn bind(page: &Rc<Page>) {
        if let Ok(found) = page.document.query_selector_all("[data-bf]") {
            for i in 0..found.length() {
                let Some(el) = found.get(i) else { continue };
                for event in ["input", "change"] {
                    let p = page.clone();
                    listen(&el, event, move |_| p.apply());
                }
            }
        }
        if let Some(key) = page.document.get_element_by_id("ord-key") {
            let p = page.clone();
            listen(&key, "change", move |_| {
                p.dir.set(p.sort_key().default_direction());
                p.set_arrow();
                p.sort();
            });
        }
        if let Some(dir) = page.document.get_element_by_id("ord-dir") {
            let p = page.clone();
            listen(&dir, "click", move |_| {
                p.dir.set(-p.dir.get());
                p.set_arrow();
                p.sort();
            });
        }
        let p = page.clone();
        listen(&page.list, "click", move |ev| {
            let card = ev
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .and_then(|t| t.closest(".besta-pin").ok().flatten())
                .and_then(|b| b.closest(".besta").ok().flatten());
            if let Some(card) = card {
                p.toggle(&card.id());
            }
        });
    }

    fn mark_mounted(document: &Document) {
        if let Some(html) = document.document_element() {
            let _ = html.set_attribute(MOUNTED_ATTRIBUTE, "");
        }
    }

    /// `montarAosPoucos`: uma fatia por quadro, com filtro e ordem a cada
    /// uma, até acabar.
    fn mount_step(page: Rc<Page>) {
        let left = page.mount_slice(PER_FRAME);
        page.apply();
        page.sort();
        if left > 0 {
            request_animation_frame(move || mount_step(page));
        } else {
            mark_mounted(&page.document);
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
        let (sparks, mount_all) = super::view::start(&window, &document, &list);
        let page = Rc::new(Page {
            window,
            document,
            list,
            cards: RefCell::new(Vec::new()),
            pins: RefCell::new(Vec::new()),
            dir: Cell::new(1),
            sparks,
        });
        // `montarTodas`, para o andar entre criaturas do visor
        let p = page.clone();
        *mount_all.borrow_mut() = Some(Rc::new(move || {
            while p.mount_slice(usize::MAX) > 0 {}
            p.apply();
            p.sort();
        }));
        let pins = page.read_pins();
        // Uma fixada pode estar entre as adiadas: monta só ela agora, antes da
        // primeira ordem, e o resto segue aos poucos.
        if !pins.is_empty() {
            for t in page.deferred() {
                let id = t
                    .content()
                    .query_selector(".besta")
                    .ok()
                    .flatten()
                    .map(|a| a.id());
                if id.is_some_and(|id| pins.contains(&id)) {
                    page.mount(&t);
                }
            }
        }
        *page.pins.borrow_mut() = pins;
        // os cards abertos (as fixadas já montadas entraram acima)
        if let Ok(open) = page.list.query_selector_all(".besta") {
            let mut cards = page.cards.borrow_mut();
            for i in 0..open.length() {
                let Some(el) = open.get(i).and_then(|n| n.dyn_into::<Element>().ok()) else {
                    continue;
                };
                let id = el.id();
                if cards.iter().any(|c| c.row.id == id) {
                    continue;
                }
                if let Some(card) = Card::read(el) {
                    cards.push(card);
                }
            }
        }
        bind(&page);
        page.apply();
        page.set_arrow();
        page.sort();

        let location = page.window.location();
        let hash = location.hash().unwrap_or_default();
        let requested = hash.strip_prefix('#').unwrap_or(&hash);
        if requested.is_empty() {
            // dois quadros antes da primeira fatia, como no site atual
            request_animation_frame(move || {
                request_animation_frame(move || mount_step(page));
            });
            return;
        }
        // Chegou por permalink: a ficha pode ser uma das adiadas, e o navegador
        // já passou da hora de rolar até ela. Monta tudo e rola na mão.
        while page.mount_slice(usize::MAX) > 0 {}
        page.apply();
        page.sort();
        let requested = js_sys::decode_uri_component(requested)
            .map_or_else(|_| requested.to_string(), String::from);
        if let Some(id) = target(&page.document, &requested) {
            let _ = page.list.class_list().add_1("sem-cv");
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
        mark_mounted(&page.document);
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}
