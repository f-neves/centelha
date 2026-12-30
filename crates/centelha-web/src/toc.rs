//! "Nesta página": o sumário flutuante dos títulos da página (h2 e h3), com a
//! seção visível em realce.
//!
//! Port de `src/components/NestaPagina.astro` do site atual, com uma troca: lá
//! o botão e a lista são montados por JavaScript a partir dos títulos; aqui o
//! gerador já desenha a lista (os títulos e as âncoras saem do Markdown) num
//! `<details>`, que abre e fecha sem JavaScript. A ilha, sem propriedades,
//! só acrescenta o que o site atual faz além disso: fechar ao escolher um
//! título, com Esc ou com um clique fora; esconder o botão ao rolar para baixo
//! e mostrar ao rolar para cima; e marcar o título da seção que está no alto
//! da tela. Ela lê a lista do próprio documento: com os títulos nas
//! propriedades, o WebAssembly levaria o leitor de JSON e quase dobraria de
//! tamanho.
//!
//! Com espaço à direita do texto, a ilha deixa a mesma lista fixa ali (classe
//! `fixo`, tarefa 159): o botão some, e nada a fecha. O espaço é medido, porque
//! a largura do texto e a das tabelas mudam em Configurações.
//!
//! Fixa, ela é uma folha de livro (tarefas 160 e 166): o nome do capítulo,
//! todos os títulos e subtítulos, e o fitilho, que para no título atual. A
//! lista rola sozinha até esse título, menos com o ponteiro ou o foco do
//! teclado nela; a roda do mouse na folha rola só a lista, e nunca a página.

use leptos::prelude::*;

/// Um título da página.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    /// A âncora (`id` do título).
    pub id: String,
    /// 2 ou 3.
    pub level: u8,
    pub text: String,
}

/// O sumário (HTML do gerador) com a ilha que o completa no navegador. A
/// casca só o põe na página quando há dois títulos ou mais, como no site
/// atual.
#[component]
pub fn OnThisPage(entries: Vec<TocEntry>, numeral: &'static str, title: String) -> impl IntoView {
    let links = entries
        .into_iter()
        .map(|e| {
            let class = if e.level == 3 { "otp-h3" } else { "otp-h2" };
            view! {
                <a href=format!("#{}", e.id) data-id=e.id.clone() class=class>
                    {e.text}
                </a>
            }
        })
        .collect_view();
    view! {
        <details class="otp" id="otp">
            <summary class="btn" id="otp-fab">"❡ Nesta página"</summary>
            <nav id="otp-panel" aria-label="Nesta página">
                <div class="otp-capa" aria-hidden="true">
                    {(!numeral.is_empty()).then(|| view! { <span>"Capítulo " {numeral}</span> })}
                    <b>{title}</b>
                    <i>
                        <svg viewBox=crate::spark::VIEWBOX fill="currentColor">
                            <path d=crate::spark::PICO></path>
                        </svg>
                    </i>
                </div>
                <div class="otp-lista">{links}</div>
                <i class="otp-trilho" aria-hidden="true"></i>
                <i class="otp-marca" aria-hidden="true"></i>
                <i class="otp-fita" aria-hidden="true"></i>
            </nav>
        </details>
        <OnThisPageControls/>
    }
}

/// Os ouvintes do sumário. Não desenha nada.
#[island]
pub fn OnThisPageControls() -> impl IntoView {
    Effect::new(move |_| browser::enhance());
}

#[cfg(feature = "hydrate")]
mod browser {
    use std::cell::Cell;
    use std::rc::Rc;

    use leptos::prelude::window_event_listener_untyped;
    use wasm_bindgen::JsCast;
    use web_sys::{Element, HtmlDetailsElement, HtmlElement, ResizeObserver, WheelEvent};

    /// O sumário fixo, em px: o vão até o texto, a borda da janela, e a
    /// largura menor e a maior da lista. Com menos que a menor, fica o botão.
    const GAP: f64 = 24.0;
    const EDGE: f64 = 16.0;
    const NARROW: f64 = 192.0;
    const BROAD: f64 = 272.0;

    /// O que se apaga em cada ponta da lista, com folga. O mesmo número está no
    /// CSS da folha.
    const FADE: i32 = 24;

    /// Um título da página e o link dele na lista.
    struct Row {
        head: Element,
        link: HtmlElement,
        topic: bool,
    }

    struct Toc {
        details: HtmlDetailsElement,
        fab: HtmlElement,
        panel: HtmlElement,
        list: HtmlElement,
        rail: HtmlElement,
        mark: HtmlElement,
        ribbon: HtmlElement,
        /// O `<article>` da página; `None` onde a lista nunca fica fixa.
        article: Option<Element>,
        rows: Vec<Row>,
        last_y: Cell<f64>,
        /// O título marcado.
        marked: Cell<Option<usize>>,
        /// O ponteiro está na folha.
        inside: Cell<bool>,
    }

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    fn find<T: JsCast>(selector: &str) -> Option<T> {
        document()?
            .query_selector(selector)
            .ok()??
            .dyn_into::<T>()
            .ok()
    }

    fn top(e: &Element) -> f64 {
        e.get_bounding_client_rect().top()
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "medidas da janela em px, longe do limite do i32"
    )]
    fn px(e: &HtmlElement, name: &str, value: f64) {
        // em inteiros: escrever um f64 por extenso levaria ao pacote a
        // conversão de números com vírgula, de uns 7 KB
        let _ = e.style().set_property(name, &format!("{}px", value as i32));
    }

    /// Liga os ouvintes. Rodam enquanto a página viver.
    pub(super) fn enhance() {
        let Some(toc) = Toc::read().map(Rc::new) else {
            return;
        };
        toc.place();
        toc.update(true);
        toc.listen();
        hold_anchor();
    }

    impl Toc {
        fn read() -> Option<Self> {
            let list: HtmlElement = find(".otp-lista")?;
            let mut rows = Vec::new();
            let anchors = list.query_selector_all("a").ok()?;
            for i in 0..anchors.length() {
                let link: HtmlElement = anchors.item(i)?.dyn_into().ok()?;
                let id = link.get_attribute("data-id").unwrap_or_default();
                if let Some(head) = document()?.get_element_by_id(&id) {
                    let topic = link.class_list().contains("otp-h2");
                    rows.push(Row { head, link, topic });
                }
            }
            // a ficha tem as abas dela
            let tabs = find::<Element>("#conteudo .ftab-bar").is_some();
            Some(Self {
                details: find("#otp")?,
                fab: find("#otp-fab")?,
                panel: find("#otp-panel")?,
                list,
                rail: find(".otp-trilho")?,
                mark: find(".otp-marca")?,
                ribbon: find(".otp-fita")?,
                article: find("#conteudo > article").filter(|_| !tabs),
                rows,
                last_y: Cell::new(scroll_y()),
                marked: Cell::new(None),
                inside: Cell::new(false),
            })
        }

        fn listen(self: &Rc<Self>) {
            for event in ["click", "keydown", "scroll", "hashchange", "resize", "load"] {
                let toc = self.clone();
                std::mem::forget(window_event_listener_untyped(event, move |e| {
                    toc.on(event, &e);
                }));
            }
            let (Some(content), Some(article)) = (find::<Element>("#conteudo"), &self.article)
            else {
                return;
            };
            if cfg!(feature = "sheet") {
                return;
            }
            // O texto ou a área dele mudou de tamanho (a barra recolhida, as
            // Configurações). A marca se refaz junto: com o layout preguiçoso,
            // os blocos ganham a altura certa depois da rolagem, e o título do
            // alto muda sem outra rolagem que avise.
            let toc = self.clone();
            let on_resize = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
                let moved = toc.place();
                toc.update(moved);
            });
            if let Ok(observer) = ResizeObserver::new(on_resize.as_ref().unchecked_ref()) {
                observer.observe(&content);
                observer.observe(article);
            }
            on_resize.forget();
            // na própria folha, e não na janela: ali o navegador deixa a roda
            // ser barrada
            let toc = self.clone();
            let on_panel =
                wasm_bindgen::closure::Closure::<dyn FnMut(_)>::new(move |e: web_sys::Event| {
                    toc.on_panel(&e);
                });
            let callback = on_panel.as_ref().unchecked_ref();
            for event in ["wheel", "pointerenter", "pointerleave"] {
                let _ = self.panel.add_event_listener_with_callback(event, callback);
            }
            let _ = self
                .list
                .add_event_listener_with_callback("scroll", callback);
            on_panel.forget();
        }

        fn on(&self, event: &str, e: &web_sys::Event) {
            match event {
                // no fim da página, escolher um título já à vista não rola nada
                "scroll" | "hashchange" => self.update(false),
                // a altura da janela e a letra que chega mudam o que cabe
                "resize" | "load" => {
                    self.place();
                    self.update(true);
                }
                "click" if !self.docked() => {
                    let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
                    let Some(target) = target else { return };
                    // Um clique num título, ou fora do sumário, fecha.
                    let on_link = target.closest("#otp-panel a").ok().flatten().is_some();
                    if on_link || !self.details.contains(Some(&target)) {
                        self.details.set_open(false);
                    }
                }
                "keydown" if !self.docked() => {
                    let e = e.dyn_ref::<web_sys::KeyboardEvent>();
                    if e.is_some_and(|e| e.key() == "Escape") {
                        self.details.set_open(false);
                    }
                }
                _ => {}
            }
        }

        fn on_panel(&self, e: &web_sys::Event) {
            if let Some(e) = e.dyn_ref::<WheelEvent>() {
                // com Ctrl é o zoom do navegador
                if !self.docked() || e.ctrl_key() {
                    return;
                }
                // a página fica, mesmo com a lista no fim ou sem o que rolar
                e.prevent_default();
                // nem conta como o leitor mexendo na página (`hold_anchor`)
                e.stop_propagation();
                let step = match e.delta_mode() {
                    WheelEvent::DOM_DELTA_LINE => 18.0,
                    WheelEvent::DOM_DELTA_PAGE => f64::from(self.list.client_height()),
                    _ => 1.0,
                };
                self.list.scroll_by_with_x_and_y(0.0, e.delta_y() * step);
                return;
            }
            match e.type_().as_str() {
                "pointerenter" => self.inside.set(true),
                "pointerleave" => {
                    self.inside.set(false);
                    self.update(true);
                }
                _ => self.thread(),
            }
        }

        /// Com o ponteiro na lista, ou o foco do teclado, ela não anda sozinha:
        /// nada foge de baixo dele.
        fn held(&self) -> bool {
            let focus = self.panel.query_selector(":focus-visible");
            self.inside.get() || focus.is_ok_and(|e| e.is_some())
        }

        fn docked(&self) -> bool {
            // o pacote da ficha não leva a folha: lá o botão fica sempre
            !cfg!(feature = "sheet") && self.details.class_list().contains("fixo")
        }

        /// Deixa a lista fixa ao lado do texto, ou volta ao botão, conforme o
        /// espaço. Diz se a folha mudou.
        fn place(&self) -> bool {
            let Some(article) = &self.article else {
                return false;
            };
            if cfg!(feature = "sheet") {
                return false;
            }
            // a borda direita do texto e a do bloco que passa dele (uma tabela
            // larga), na página inteira: o sumário não some e volta ao rolar
            let mut right = article.get_bounding_client_rect().right();
            if let Ok(blocks) = article.query_selector_all(":scope > *, .chapter-body > *") {
                for i in 0..blocks.length() {
                    if let Some(block) = blocks.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                        right = right.max(block.get_bounding_client_rect().right());
                    }
                }
            }
            let window = document()
                .and_then(|d| d.document_element())
                .map_or(0.0, |root| f64::from(root.client_width()));
            let left = right.ceil() + GAP;
            let width = (window - EDGE - left).min(BROAD);
            let fits = width >= NARROW;
            let before = f64::from(self.panel.offset_width());
            if fits {
                px(&self.panel, "--otp-esq", left);
                px(&self.panel, "--otp-larg", width);
            }
            if fits != self.docked() {
                let _ = self.details.class_list().toggle_with_force("fixo", fits);
                self.details.set_open(fits);
                return true;
            }
            fits && (before - width).abs() >= 1.0
        }

        /// A cada rolagem: esconde ou mostra o botão, refaz a marca do título
        /// que está no alto da tela, e leva a lista até ele. `anew`: mesmo com
        /// o título de antes.
        fn update(&self, anew: bool) {
            let y = scroll_y();
            let previous = self.last_y.replace(y);
            let (height, page_height) = sizes();
            let at_edge = y < 80.0 || y + height > page_height - 80.0;
            // o botão some ao descer e volta ao subir, e nas pontas da página
            if !self.details.open() {
                let classes = self.fab.class_list();
                if y > previous + 4.0 && !at_edge {
                    let _ = classes.add_1("otp-hidden");
                } else if y < previous - 4.0 || at_edge {
                    let _ = classes.remove_1("otp-hidden");
                }
            }
            let active = self.active(height, y + height >= page_height - 2.0);
            let moved = self.marked.replace(active) != active;
            if moved || anew {
                self.mark(active);
                if self.docked() {
                    if !self.held() {
                        self.reveal(active);
                    }
                    self.thread();
                }
            }
        }

        /// O último título que já passou do primeiro quarto da tela. No fim da
        /// página, onde os últimos não chegam lá, vale o do endereço, se
        /// estiver à vista: é o que o leitor acabou de escolher.
        fn active(&self, height: f64, at_end: bool) -> Option<usize> {
            if at_end {
                let hash = web_sys::window().and_then(|w| w.location().hash().ok());
                let id = percent_decode(hash.unwrap_or_default().trim_start_matches('#'));
                let chosen = self
                    .rows
                    .iter()
                    .position(|r| r.head.id() == id && (0.0..height).contains(&top(&r.head)));
                if chosen.is_some() {
                    return chosen;
                }
            }
            self.rows
                .iter()
                .rposition(|r| top(&r.head) <= height * 0.25)
        }

        /// Realça o título ativo e marca (`perto`) o tópico dele.
        fn mark(&self, active: Option<usize>) {
            let topic = active.and_then(|i| (0..=i).rev().find(|&k| self.rows[k].topic));
            for (i, row) in self.rows.iter().enumerate() {
                let classes = row.link.class_list();
                let _ = classes.toggle_with_force("active", Some(i) == active);
                let _ = classes.toggle_with_force("perto", Some(i) == topic);
            }
        }

        /// Rola a lista fixa, e só ela, até o título marcado ficar à vista.
        fn reveal(&self, active: Option<usize>) {
            let Some(row) = active.map(|i| &self.rows[i]) else {
                self.list.set_scroll_top(0);
                return;
            };
            let (at, view) = (row.link.offset_top(), self.list.client_height());
            let top = at - self.list.scroll_top();
            if top < FADE || top + row.link.offset_height() > view - FADE {
                self.list.set_scroll_top(at - view / 2);
            }
        }

        /// O fio à direita, que só aparece quando a lista não cabe e diz quanto
        /// falta; as pontas que se apagam; e o fitilho, até o título atual.
        fn thread(&self) {
            let (start, view) = (self.list.offset_top(), self.list.client_height());
            let (rolled, all) = (self.list.scroll_top(), self.list.scroll_height());
            let rolls = all > view + 1;
            let set = |e: &Element, class, on| {
                let _ = e.class_list().toggle_with_force(class, on);
            };
            set(&self.details, "rola", rolls);
            set(&self.list, "mais-acima", rolls && rolled > 1);
            set(&self.list, "mais-abaixo", rolls && rolled + view < all - 1);
            if rolls {
                let tall = (view * view / all).max(FADE);
                let at = start + rolled * (view - tall) / (all - view);
                px(&self.rail, "top", f64::from(start));
                px(&self.rail, "height", f64::from(view));
                px(&self.mark, "top", f64::from(at));
                px(&self.mark, "height", f64::from(tall));
            }
            let tip = self.marked.get().map_or(0, |i| {
                let link = &self.rows[i].link;
                let middle = link.offset_top() + link.offset_height() / 2;
                (middle - rolled).clamp(0, view)
            });
            px(&self.ribbon, "height", f64::from(start + tip + 14));
        }
    }

    /// O corpo do capítulo faz o layout preguiçoso (`content-visibility`), e
    /// as fontes chegam depois da primeira rolagem: os blocos acima do alvo
    /// de um `#âncora` mudam de altura depois que o navegador rolou até ele,
    /// e o alvo sai do lugar. Por isso, ao abrir a página com âncora e a cada
    /// troca de âncora, rola de novo até o alvo algumas vezes no primeiro
    /// segundo e meio, a menos que o leitor mexa na página nesse meio-tempo.
    fn hold_anchor() {
        let touched = Rc::new(Cell::new(false));
        for event in ["wheel", "touchstart", "keydown", "mousedown"] {
            let touched = touched.clone();
            let handle = window_event_listener_untyped(event, move |_| touched.set(true));
            std::mem::forget(handle);
        }
        let schedule = {
            let touched = touched.clone();
            move || {
                for delay in [0, 150, 400, 800, 1500] {
                    let touched = touched.clone();
                    let again = wasm_bindgen::closure::Closure::once_into_js(move || {
                        if !touched.get() {
                            scroll_to_hash();
                        }
                    });
                    if let Some(window) = web_sys::window() {
                        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                            again.unchecked_ref(),
                            delay,
                        );
                    }
                }
            }
        };
        schedule();
        let changes = window_event_listener_untyped("hashchange", move |_| {
            touched.set(false);
            schedule();
        });
        std::mem::forget(changes);
    }

    /// Põe no alto da tela o elemento da âncora do endereço, se houver.
    fn scroll_to_hash() {
        let Some(window) = web_sys::window() else {
            return;
        };
        let hash = window.location().hash().unwrap_or_default();
        let id = percent_decode(hash.trim_start_matches('#'));
        if id.is_empty() {
            return;
        }
        let target = window.document().and_then(|d| d.get_element_by_id(&id));
        if let Some(target) = target {
            let options = web_sys::ScrollIntoViewOptions::new();
            options.set_behavior(web_sys::ScrollBehavior::Instant);
            target.scroll_into_view_with_scroll_into_view_options(&options);
        }
    }

    /// Desfaz o `%XX` da âncora (os `id` têm letras acentuadas).
    fn percent_decode(text: &str) -> String {
        js_sys::decode_uri_component(text).map_or_else(|_| String::new(), String::from)
    }

    fn scroll_y() -> f64 {
        web_sys::window()
            .and_then(|w| w.scroll_y().ok())
            .unwrap_or(0.0)
    }

    /// A altura da janela e a da página.
    fn sizes() -> (f64, f64) {
        let window = web_sys::window();
        let height = window
            .as_ref()
            .and_then(|w| w.inner_height().ok())
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0);
        let page = window
            .and_then(|w| w.document())
            .and_then(|d| d.body())
            .map_or(0.0, |b| f64::from(b.scroll_height()));
        (height, page)
    }
}

#[cfg(not(feature = "hydrate"))]
mod browser {
    pub(super) fn enhance() {}
}
