//! O cartão das referências: passar o mouse (ou focar pelo teclado) num
//! termo marcado, num link para um termo, Técnica, Arte ou Proeza, ou num nó
//! da árvore de uma Proeza abre um cartão com o tipo, o nome, o resumo,
//! "abrir →" e "📌 fixar"; o clique num termo marcado, ou num link para um
//! `#id` de termo, Técnica ou Arte, abre o detalhe num diálogo na própria
//! página.
//!
//! Port do cartão e do diálogo de `src/components/Referencias.astro` do site
//! atual. A ilha não tem propriedades: lê os itens da página no
//! `<script type="application/json" id="ref-data">` que o gerador grava (só os
//! que aparecem nela, cada um com o caminho por onde é achado: `via`, veja
//! `Site::refs_json`).
//! O "fixar" grava na mesma chave do site atual (`centelha:consulta`, no
//! `sessionStorage`); o painel dos fixados vem com os marcadores, na fase 2.

#[cfg(not(any(feature = "grid", feature = "grid-mapa-sonda")))]
use leptos::prelude::*;

/// Os ouvintes do cartão. Não desenha nada. A página `grid/` não tem cartão, e a ilha fica fora do
/// pacote dela; os marcadores de lá seguem com a chave do fixado e o diálogo sem rolagem.
#[cfg(not(any(feature = "grid", feature = "grid-mapa-sonda")))]
#[island]
pub fn RefCards() -> impl IntoView {
    Effect::new(move |_| browser::start());
}

/// O foco de ilha num elemento que pode estar fora da janela, sem rolagem
/// suave (tarefa 057). A ficha, o bestiário e o editor do bestiário o usam.
#[cfg(any(feature = "sheet", feature = "bestiary", feature = "bestiary-editor"))]
pub(crate) use browser::focus_steady;
/// Abre o diálogo do termo sem rolar a página (o `openNoScroll` do site
/// atual); a comparação dos fixados também o usa.
#[cfg(feature = "hydrate")]
pub(crate) use browser::open_no_scroll;
/// O diálogo com um conteúdo de fora: o modal do traço da ficha.
#[cfg(feature = "sheet")]
pub(crate) use browser::open_payload;
/// A chave do fixado (`tipo:id`) da entidade de um elemento da página, como
/// o `entityFor` + `keyOf` do site atual; os marcadores realçam com ela.
#[cfg(feature = "hydrate")]
pub(crate) use browser::pinned_key;

#[cfg(feature = "hydrate")]
mod browser {
    // Sem a ilha (pacote `grid`), os ouvintes do cartão ficam sem uso.
    #![cfg_attr(any(feature = "grid", feature = "grid-mapa-sonda"), allow(dead_code))]

    use std::cell::RefCell;
    use std::fmt::Write as _;
    use std::rc::Rc;

    use leptos::prelude::window_event_listener;
    use wasm_bindgen::JsCast;
    use wasm_bindgen::closure::Closure;
    use web_sys::{Document, Element, HtmlDialogElement, HtmlElement, Window};

    /// O que o cartão e o diálogo mostram de um termo.
    struct Item {
        id: String,
        /// `ref`, `hash` ou `path`.
        via: String,
        kind: String,
        name: String,
        url: String,
        summary: String,
        levels: Vec<Level>,
    }

    /// Um degrau da escala (as chaves do JSON vêm de `regras.json`).
    struct Level {
        number: String,
        label: String,
        text: String,
        conduct: String,
    }

    #[derive(Default)]
    struct State {
        pop: Option<Element>,
        current: Option<usize>,
        hide_timer: Option<i32>,
    }

    struct Cards {
        window: Window,
        document: Document,
        items: Vec<Item>,
        state: RefCell<State>,
    }

    /// Onde o cartão abre: um termo marcado, um link da página ou um nó da
    /// árvore.
    const SELECTOR: &str = "main a[href], main .ref, main .arv-node";
    /// O que o teclado foca para abrir o cartão.
    const FOCUS_SELECTOR: &str = "main .ref, main .arv-node";
    /// Onde o clique abre o diálogo (o nó da árvore tem o painel dele).
    const CLICK_SELECTOR: &str = "main a[href], main .ref";
    /// O tempo até o cartão sumir depois que o mouse sai (como no site atual).
    const HIDE_DELAY_MS: i32 = 240;

    thread_local! {
        /// Os itens da página, lidos uma vez (o cartão e os marcadores usam).
        #[expect(
            clippy::option_option,
            reason = "None é ainda não lido; Some(None) é lido e a página não tem itens"
        )]
        static PAGE: RefCell<Option<Option<Rc<Cards>>>> = const { RefCell::new(None) };
    }

    fn page() -> Option<Rc<Cards>> {
        PAGE.with(|p| p.borrow_mut().get_or_insert_with(read_page).clone())
    }

    fn read_page() -> Option<Rc<Cards>> {
        let window = web_sys::window()?;
        let document = window.document()?;
        let data = document.get_element_by_id("ref-data")?;
        let items = parse(&data.text_content().unwrap_or_default());
        if items.is_empty() {
            return None;
        }
        Some(Rc::new(Cards {
            window,
            document,
            items,
            state: RefCell::new(State::default()),
        }))
    }

    pub(super) fn start() {
        if let Some(cards) = page() {
            listen(&cards);
        }
    }

    pub(crate) fn pinned_key(el: &Element) -> Option<String> {
        let cards = page()?;
        let item = &cards.items[cards.item_for(el)?];
        Some(format!("{}:{}", item.kind, item.id))
    }

    fn listen(cards: &Rc<Cards>) {
        let c = cards.clone();
        forget(window_event_listener(leptos::ev::mouseover, move |e| {
            if let Some(el) = closest(e.target(), SELECTOR) {
                c.cancel_hide();
                if let Some(i) = c.item_for(&el) {
                    c.show(&el, i);
                }
            }
        }));
        let c = cards.clone();
        forget(window_event_listener(leptos::ev::mouseout, move |e| {
            if closest(e.target(), SELECTOR).is_some() {
                c.schedule_hide();
            }
        }));
        let c = cards.clone();
        forget(window_event_listener(leptos::ev::focusin, move |e| {
            if let Some(el) = closest(e.target(), FOCUS_SELECTOR)
                && let Some(i) = c.item_for(&el)
            {
                c.cancel_hide();
                c.show(&el, i);
            }
        }));
        let c = cards.clone();
        forget(window_event_listener(leptos::ev::focusout, move |_| {
            c.schedule_hide();
        }));
        let c = cards.clone();
        forget(window_event_listener(leptos::ev::scroll, move |_| c.hide()));
        let c = cards.clone();
        forget(window_event_listener(leptos::ev::keydown, move |e| {
            if e.key() == "Escape" {
                c.hide();
                return;
            }
            // A marca dentro de um link é um `<span role="button">`: o Enter e
            // o Espaço nela fazem o que o clique faz (abrem o diálogo), como o
            // `<a>` aninhado do site atual.
            if matches!(e.key().as_str(), "Enter" | " ")
                && let Some(el) = e.target().and_then(|t| t.dyn_into::<Element>().ok())
                && el.matches("main .ref:not([href])").unwrap_or(false)
                && let Some(i) = c.item_for_click(&el)
            {
                e.prevent_default();
                c.hide();
                c.open_modal(i);
                return;
            }
            let typing = c
                .document
                .active_element()
                .is_some_and(|a| matches!(a.tag_name().as_str(), "INPUT" | "TEXTAREA"));
            let current = c.state.borrow().current;
            let open = c.state.borrow().pop.is_some();
            if e.key().eq_ignore_ascii_case("f")
                && open
                && !typing
                && let Some(i) = current
            {
                e.prevent_default();
                c.pin(i);
                c.hide();
            }
        }));
        let c = cards.clone();
        forget(window_event_listener(leptos::ev::click, move |e| {
            let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
                return;
            };
            // O botão de fixar e os links do próprio cartão seguem o caminho deles.
            if target.closest(".ref-pop").ok().flatten().is_some() {
                return;
            }
            if let Some(dialog) = c.dialog() {
                let on_close = target.closest(".ref-modal-x").ok().flatten().is_some();
                let on_backdrop = target.is_same_node(Some(dialog.as_ref()));
                if on_close || on_backdrop {
                    dialog.close();
                    return;
                }
            }
            if let Some(el) = closest(Some(target.into()), CLICK_SELECTOR)
                && let Some(i) = c.item_for_click(&el)
            {
                e.prevent_default();
                c.hide();
                c.open_modal(i);
            }
        }));
    }

    impl Cards {
        /// O item de um elemento, como o `entityFor` do site atual: o
        /// `data-ref` do termo marcado; o `data-id` do nó da árvore; o `#id`
        /// do link; o último trecho do caminho do link (uma Proeza).
        fn item_for(&self, el: &Element) -> Option<usize> {
            if let Some(i) = el
                .get_attribute("data-ref")
                .and_then(|id| self.find("ref", &id))
            {
                return Some(i);
            }
            if let Some(i) = el
                .get_attribute("data-id")
                .and_then(|id| self.find("hash", &id))
            {
                return Some(i);
            }
            let href = el.get_attribute("href")?;
            // Só os links do próprio site (o gerador escreve o caminho com a
            // base, ou só o `#id`).
            if !(href.starts_with('#') || href.starts_with('/') && !href.starts_with("//")) {
                return None;
            }
            let (path, fragment) = href.split_once('#').unwrap_or((&href, ""));
            if !fragment.is_empty()
                && let Some(i) = self.find("hash", fragment)
            {
                return Some(i);
            }
            let segment = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
            self.find("path", segment)
        }

        /// O item do clique: o termo marcado, ou o `#id` do link (o link para
        /// uma Proeza segue para a página dela).
        fn item_for_click(&self, el: &Element) -> Option<usize> {
            if el.class_list().contains("ref") || el.has_attribute("data-ref") {
                return el
                    .get_attribute("data-ref")
                    .and_then(|id| self.find("ref", &id));
            }
            let href = el.get_attribute("href")?;
            let fragment = href.split_once('#')?.1;
            self.find("hash", fragment)
        }

        fn find(&self, via: &str, id: &str) -> Option<usize> {
            self.items
                .iter()
                .position(|it| it.via == via && it.id == id)
        }

        fn dialog(&self) -> Option<HtmlDialogElement> {
            self.document
                .query_selector(".ref-modal")
                .ok()
                .flatten()?
                .dyn_into()
                .ok()
        }

        fn cancel_hide(&self) {
            if let Some(timer) = self.state.borrow_mut().hide_timer.take() {
                self.window.clear_timeout_with_handle(timer);
            }
        }

        fn schedule_hide(self: &Rc<Self>) {
            self.cancel_hide();
            let me = self.clone();
            let callback = Closure::once_into_js(move || me.hide());
            let timer = self
                .window
                .set_timeout_with_callback_and_timeout_and_arguments_0(
                    callback.unchecked_ref(),
                    HIDE_DELAY_MS,
                )
                .ok();
            self.state.borrow_mut().hide_timer = timer;
        }

        fn hide(&self) {
            let mut state = self.state.borrow_mut();
            if let Some(pop) = state.pop.take() {
                pop.remove();
            }
            state.current = None;
        }

        #[expect(
            clippy::cast_possible_truncation,
            reason = "posição em pixels já arredondada: o valor cabe com folga e o número escrito é o mesmo"
        )]
        fn show(self: &Rc<Self>, el: &Element, i: usize) {
            self.hide();
            let item = &self.items[i];
            let Ok(pop) = self.document.create_element("div") else {
                return;
            };
            pop.set_class_name("ref-pop");
            let html = format!(
                "<span class=\"ref-tipo\">{}</span><b>{}</b><span class=\"ref-resumo\">{}</span>\
                 <span class=\"ref-bar\"><a class=\"ref-go\" href=\"{}\">abrir →</a>\
                 <button class=\"ref-pin\" type=\"button\" title=\"Fixar na consulta (tecla f)\">📌 fixar <kbd>f</kbd></button></span>",
                escape(&capitalize(&item.kind)),
                escape(&item.name),
                escape(&item.summary),
                escape(&item.url),
            );
            pop.set_inner_html(&html);
            if let Ok(Some(pin)) = pop.query_selector(".ref-pin") {
                let me = self.clone();
                let on_pin = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
                    e.prevent_default();
                    me.pin(i);
                    me.hide();
                });
                let _ =
                    pin.add_event_listener_with_callback("click", on_pin.as_ref().unchecked_ref());
                on_pin.forget();
            }
            let me = self.clone();
            let enter = Closure::<dyn FnMut()>::new(move || me.cancel_hide());
            let _ =
                pop.add_event_listener_with_callback("mouseenter", enter.as_ref().unchecked_ref());
            enter.forget();
            let me = self.clone();
            let leave = Closure::<dyn FnMut()>::new(move || me.schedule_hide());
            let _ =
                pop.add_event_listener_with_callback("mouseleave", leave.as_ref().unchecked_ref());
            leave.forget();
            let Some(body) = self.document.body() else {
                return;
            };
            let _ = body.append_child(&pop);
            // Abaixo do termo, sem passar da borda direita da tela.
            let rect = el.get_bounding_client_rect();
            let sx = self.window.scroll_x().unwrap_or(0.0);
            let sy = self.window.scroll_y().unwrap_or(0.0);
            let width = self
                .document
                .document_element()
                .map_or(0.0, |d| f64::from(d.client_width()));
            let pop_width = pop
                .dyn_ref::<HtmlElement>()
                .map_or(0.0, |p| f64::from(p.offset_width()));
            let left = (sx + rect.left())
                .min(sx + width - pop_width - 10.0)
                .max(8.0);
            if let Some(p) = pop.dyn_ref::<HtmlElement>() {
                let style = p.style();
                // Em pixels inteiros: formatar `f64` traria para o WebAssembly
                // o código de impressão de números com fração.
                let top = (sy + rect.bottom() + 6.0).round() as i64;
                let left = left.round() as i64;
                let _ = style.set_property("top", &format!("{top}px"));
                let _ = style.set_property("left", &format!("{left}px"));
            }
            let mut state = self.state.borrow_mut();
            state.pop = Some(pop);
            state.current = Some(i);
        }

        fn open_modal(&self, i: usize) {
            self.open_item(&self.items[i]);
        }

        /// O diálogo com o conteúdo de um item.
        fn open_item(&self, item: &Item) {
            let Some(dialog) = self.dialog() else {
                return;
            };
            let mut html = format!(
                "<div class=\"rm-head\"><span class=\"ref-tipo\">{}</span><b>{}</b></div>",
                escape(&capitalize(&item.kind)),
                escape(&item.name)
            );
            if !item.summary.is_empty() {
                let _ = write!(html, "<p class=\"rm-desc\">{}</p>", escape(&item.summary));
            }
            if !item.levels.is_empty() {
                html.push_str("<div class=\"rm-niveis\">");
                for n in &item.levels {
                    let label = if n.label.is_empty() {
                        String::new()
                    } else {
                        format!("<b>{}</b> · ", escape(&n.label))
                    };
                    let conduct = if n.conduct.is_empty() {
                        String::new()
                    } else {
                        format!(
                            "<span class=\"rm-conduta\"><b>Conduta:</b> {}</span>",
                            escape(&n.conduct)
                        )
                    };
                    let _ = write!(
                        html,
                        "<div class=\"rm-lv\"><span class=\"rm-n\">{}</span><span>{label}{}{conduct}</span></div>",
                        escape(&n.number),
                        escape(&n.text)
                    );
                }
                html.push_str("</div>");
            }
            let _ = write!(
                html,
                "<a class=\"rm-go\" href=\"{}\">ver no livro →</a>",
                escape(&item.url)
            );
            if let Ok(Some(body)) = dialog.query_selector(".ref-modal-body") {
                body.set_inner_html(&html);
            }
            open_no_scroll(&self.window, &dialog);
        }

        /// Grava o termo nos fixados (a mesma chave e o mesmo formato do site
        /// atual: uma lista de `termo:id`, sem repetir).
        fn pin(&self, i: usize) {
            let Ok(Some(storage)) = self.window.session_storage() else {
                return;
            };
            let key = "centelha:consulta";
            let entry = format!("{}:{}", self.items[i].kind, self.items[i].id);
            let list = storage
                .get_item(key)
                .ok()
                .flatten()
                .and_then(|s| js_sys::JSON::parse(&s).ok())
                .and_then(|v| v.dyn_into::<js_sys::Array>().ok())
                .unwrap_or_default();
            let present = list
                .iter()
                .any(|v| v.as_string().as_deref() == Some(entry.as_str()));
            if !present {
                list.push(&entry.into());
            }
            if let Ok(text) = js_sys::JSON::stringify(&list) {
                let _ = storage.set_item(key, &String::from(text));
            }
            // O painel dos fixados (`crate::bookmarks`) se redesenha.
            if let Ok(event) = web_sys::Event::new(crate::bookmarks::CHANGED) {
                let _ = self.window.dispatch_event(&event);
            }
        }
    }

    fn closest(target: Option<web_sys::EventTarget>, selector: &str) -> Option<Element> {
        target?
            .dyn_into::<Element>()
            .ok()?
            .closest(selector)
            .ok()
            .flatten()
    }

    /// O `openNoScroll` do site atual (`Referencias.astro`): abre o diálogo
    /// sem rolar a página. O `showModal()` foca um descendente e o navegador
    /// rolaria até ele; o foco vai para o próprio diálogo (fixo, já na tela)
    /// com `preventScroll`, e a rolagem de antes é devolvida na hora e por até
    /// três quadros. Diferente do atual, a devolução para quando o diálogo
    /// fecha: com o `preventScroll` ela não tem o que desfazer, e assim não
    /// pega a rolagem do leitor depois do fechamento.
    pub(crate) fn open_no_scroll(window: &Window, dialog: &HtmlDialogElement) {
        if dialog.open() {
            return;
        }
        let sx = window.scroll_x().unwrap_or(0.0);
        let sy = window.scroll_y().unwrap_or(0.0);
        let _ = dialog.show_modal();
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = dialog.focus_with_options(&options);
        restore_scroll(window.clone(), dialog.clone(), sx, sy, 0);
    }

    /// O foco de ilha num elemento que pode estar fora da janela (tarefas
    /// 057 e 057b). O `focus()` simples deixa a rolagem para o navegador, e
    /// com o `scroll-behavior: smooth` da folha a página anda por alguns
    /// quadros até o elemento: um clique dado nesse meio cai noutro lugar.
    /// Aqui o foco vem com `preventScroll` e, se o elemento não está à vista,
    /// a página salta até ele na hora (`instant`), com ele no meio da janela
    /// (`center`; `start` se for mais alto que ela), longe das barras fixas
    /// do alto e do pé. "À vista" é inteiro dentro do `visualViewport` (o
    /// teclado virtual encolhe a janela) e não coberto: o
    /// `elementFromPoint` no centro dele devolve ele mesmo. O site atual usa
    /// o `focus()` simples (`ficha-engine.ts:2496`, o nome da peça livre).
    #[cfg(any(feature = "sheet", feature = "bestiary", feature = "bestiary-editor"))]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "coordenadas da janela, em px: cabem em f32 com folga"
    )]
    pub(crate) fn focus_steady(el: &HtmlElement) {
        let options = web_sys::FocusOptions::new();
        options.set_prevent_scroll(true);
        let _ = el.focus_with_options(&options);
        let Some(window) = web_sys::window() else {
            return;
        };
        let num = |v: Result<wasm_bindgen::JsValue, wasm_bindgen::JsValue>| {
            v.ok().as_ref().and_then(wasm_bindgen::JsValue::as_f64)
        };
        let vv = js_sys::Reflect::get(&window, &"visualViewport".into())
            .ok()
            .filter(wasm_bindgen::JsValue::is_object);
        let prop = |k: &str| {
            vv.as_ref()
                .and_then(|v| num(js_sys::Reflect::get(v, &k.into())))
        };
        let top = prop("offsetTop").unwrap_or(0.0);
        let left = prop("offsetLeft").unwrap_or(0.0);
        let height = prop("height")
            .or_else(|| num(window.inner_height()))
            .unwrap_or(0.0);
        let width = prop("width")
            .or_else(|| num(window.inner_width()))
            .unwrap_or(0.0);
        let rect = el.get_bounding_client_rect();
        let inside = rect.top() >= top
            && rect.left() >= left
            && rect.bottom() <= top + height
            && rect.right() <= left + width;
        let uncovered = || {
            let (cx, cy) = (
                rect.left() + rect.width() / 2.0,
                rect.top() + rect.height() / 2.0,
            );
            window
                .document()
                .and_then(|d| d.element_from_point(cx as f32, cy as f32))
                .is_some_and(|hit| el.contains(Some(&hit)))
        };
        if inside && uncovered() {
            return;
        }
        let options = web_sys::ScrollIntoViewOptions::new();
        options.set_block(if rect.height() > height {
            web_sys::ScrollLogicalPosition::Start
        } else {
            web_sys::ScrollLogicalPosition::Center
        });
        options.set_inline(web_sys::ScrollLogicalPosition::Nearest);
        options.set_behavior(web_sys::ScrollBehavior::Instant);
        el.scroll_into_view_with_scroll_into_view_options(&options);
    }

    /// Uma devolução da rolagem, e a seguinte no próximo quadro, até a
    /// quarta (a primeira na hora, as outras em três `requestAnimationFrame`).
    fn restore_scroll(window: Window, dialog: HtmlDialogElement, sx: f64, sy: f64, n: u32) {
        if !dialog.open() {
            return;
        }
        window.scroll_to_with_x_and_y(sx, sy);
        if n < 3 {
            leptos::prelude::request_animation_frame(move || {
                restore_scroll(window, dialog, sx, sy, n + 1);
            });
        }
    }

    fn forget<T>(handle: T) {
        std::mem::forget(handle);
    }

    /// O diálogo com um conteúdo de fora (o modal do traço da ficha): um
    /// objeto com `kind`, `name`, `summary`, `levels` e `url`, nas chaves do
    /// JSON da página.
    #[cfg(feature = "sheet")]
    pub(crate) fn open_payload(v: &wasm_bindgen::JsValue) {
        if let Some(c) = page() {
            c.open_item(&item_from(v));
        }
    }

    /// Um item do JSON da página.
    fn item_from(v: &wasm_bindgen::JsValue) -> Item {
        Item {
            id: field(v, "id"),
            via: field(v, "via"),
            kind: field(v, "kind"),
            name: field(v, "name"),
            url: field(v, "url"),
            summary: field(v, "summary"),
            levels: js_sys::Reflect::get(v, &"levels".into())
                .ok()
                .and_then(|n| n.dyn_into::<js_sys::Array>().ok())
                .map_or_default(|levels| {
                    levels
                        .iter()
                        .map(|l| Level {
                            number: field(&l, "nivel"),
                            label: field(&l, "rotulo"),
                            text: field(&l, "texto"),
                            conduct: field(&l, "conduta"),
                        })
                        .collect()
                }),
        }
    }

    /// Os termos do JSON da página.
    fn parse(json: &str) -> Vec<Item> {
        let Ok(value) = js_sys::JSON::parse(json) else {
            return Vec::new();
        };
        let Ok(list) = value.dyn_into::<js_sys::Array>() else {
            return Vec::new();
        };
        list.iter().map(|v| item_from(&v)).collect()
    }

    /// Um campo de texto (ou número, como texto) de um objeto do JSON.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "os números do JSON aqui são inteiros: o texto mostrado é o do JavaScript, sem fração"
    )]
    fn field(v: &wasm_bindgen::JsValue, name: &str) -> String {
        let Ok(x) = js_sys::Reflect::get(v, &name.into()) else {
            return String::new();
        };
        if let Some(s) = x.as_string() {
            s
        } else if let Some(n) = x.as_f64() {
            // Os números do JSON (o nível de uma escala) são inteiros.
            (n as i64).to_string()
        } else {
            String::new()
        }
    }

    fn capitalize(s: &str) -> String {
        let mut chars = s.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().chain(chars).collect(),
            None => String::new(),
        }
    }

    fn escape(s: &str) -> String {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn start() {}
}
