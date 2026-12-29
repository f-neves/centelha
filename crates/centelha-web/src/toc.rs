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
//! Fixa, ela é uma folha de livro com a página em miniatura (tarefa 160): o
//! nome do capítulo, os títulos, riscos no lugar do texto, a marca do trecho
//! na tela e o fitilho. O gerador já escreve o resumo dos riscos de cada
//! título (`site::toc_lines`), e o CSS reparte a altura entre eles; a ilha só
//! desenha os que couberam, move a marca e o fitilho, e leva a página quando
//! se clica ou se arrasta na folha.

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
                // o gerador troca pelos riscos (`site::toc_lines`)
                <i data-de=e.id.clone()></i>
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
    use std::cell::{Cell, RefCell};
    use std::fmt::Write as _;
    use std::rc::Rc;

    use leptos::prelude::{window_event_listener, window_event_listener_untyped};
    use wasm_bindgen::JsCast;
    use web_sys::{Element, HtmlDetailsElement, HtmlElement, ResizeObserver};

    /// O sumário fixo, em px: o vão até o texto, a borda da janela, e a
    /// largura menor e a maior da lista. Com menos que a menor, fica o botão.
    const GAP: f64 = 24.0;
    const EDGE: f64 = 16.0;
    const NARROW: f64 = 192.0;
    const BROAD: f64 = 272.0;

    /// De um risco ao seguinte, em px. O mesmo número está no CSS da folha.
    const PITCH: i32 = 4;
    /// O que os riscos de um título ocupam quando só cabe um: ele e o vão.
    const LEAST: i32 = 11;
    /// A menor altura da marca do trecho na tela.
    const MARK: f64 = 18.0;

    /// Um título da página, o link dele na lista e os riscos embaixo do link.
    struct Row {
        head: Element,
        link: HtmlElement,
        lines: HtmlElement,
        topic: bool,
        runs: Runs,
    }

    /// Os trechos de um título: o feitio (`t`, `i`, `q`, `l`) e as linhas.
    type Runs = Vec<(u8, i32)>;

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
        /// O ponteiro arrasta a folha.
        dragging: Cell<bool>,
        /// Ela foi arrastada, e o ponteiro ainda está nela: não se rearruma.
        held: Cell<bool>,
        /// O alto de cada link à vista, e o fim da lista, em px da folha.
        spots: RefCell<Vec<(Option<usize>, f64)>>,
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
                    let lines: HtmlElement = link.next_element_sibling()?.dyn_into().ok()?;
                    rows.push(Row {
                        head,
                        runs: parse(&lines.get_attribute("data-r").unwrap_or_default()),
                        lines,
                        topic: link.class_list().contains("otp-h2"),
                        link,
                    });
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
                dragging: Cell::new(false),
                held: Cell::new(false),
                spots: RefCell::default(),
            })
        }

        fn listen(self: &Rc<Self>) {
            let toc = self.clone();
            std::mem::forget(window_event_listener(leptos::ev::click, move |e| {
                let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
                let Some(target) = target else { return };
                // Um clique num título, ou fora do sumário, fecha.
                let on_link = target.closest("#otp-panel a").ok().flatten().is_some();
                if (on_link || !toc.details.contains(Some(&target))) && !toc.docked() {
                    toc.details.set_open(false);
                }
            }));
            let toc = self.clone();
            std::mem::forget(window_event_listener(leptos::ev::keydown, move |e| {
                if e.key() == "Escape" && !toc.docked() {
                    toc.details.set_open(false);
                }
            }));
            // no fim da página, escolher um título já à vista não rola nada
            for event in ["scroll", "hashchange"] {
                let toc = self.clone();
                std::mem::forget(window_event_listener_untyped(event, move |_| {
                    toc.update(false);
                }));
            }
            // a altura da janela e a letra que chega mudam o que cabe na folha
            for event in ["resize", "load"] {
                let toc = self.clone();
                std::mem::forget(window_event_listener_untyped(event, move |_| {
                    toc.place();
                    toc.update(true);
                }));
            }
            let (Some(content), Some(article)) = (find::<Element>("#conteudo"), &self.article)
            else {
                return;
            };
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
            for event in ["pointerdown", "pointermove", "pointerup", "pointercancel"] {
                let toc = self.clone();
                std::mem::forget(window_event_listener_untyped(event, move |e| {
                    if let Some(e) = e.dyn_ref::<web_sys::MouseEvent>() {
                        toc.pointer(event, e);
                    }
                }));
            }
        }

        /// Clicar na folha fora dos links, ou arrastar, leva a página ao
        /// trecho. Ela só se rearruma quando o ponteiro sai: nada foge de
        /// baixo dele.
        fn pointer(&self, event: &str, e: &web_sys::MouseEvent) {
            let target = e.target().and_then(|t| t.dyn_into::<Element>().ok());
            let inside = self.panel.contains(target.as_deref());
            match event {
                "pointerdown" => {
                    let link = target.is_some_and(|t| t.closest("a").ok().flatten().is_some());
                    if inside && !link && e.button() == 0 && self.docked() {
                        self.dragging.set(true);
                        self.held.set(true);
                        self.lead(f64::from(e.client_y()));
                    } else {
                        self.held.set(false);
                    }
                }
                "pointermove" if self.dragging.get() => self.lead(f64::from(e.client_y())),
                _ => {
                    if event != "pointermove" {
                        self.dragging.set(false);
                    }
                    if !inside && self.held.replace(false) {
                        self.update(true);
                    }
                }
            }
        }

        fn docked(&self) -> bool {
            self.details.class_list().contains("fixo")
        }

        /// Deixa a lista fixa ao lado do texto, ou volta ao botão, conforme o
        /// espaço. Diz se a folha mudou.
        fn place(&self) -> bool {
            let Some(article) = &self.article else {
                return false;
            };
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
        /// que está no alto da tela, e move a da folha. `anew`: a folha se
        /// arruma mesmo com o título de antes.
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
            let docked = self.docked();
            if !self.held.get() {
                let active = self.active(height, y + height >= page_height - 2.0);
                if self.marked.replace(active) != active || anew {
                    self.mark(active);
                    if docked {
                        self.arrange();
                        self.reveal(active);
                    }
                }
            }
            if docked {
                self.follow(y, height);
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

        /// Realça o título ativo e marca (`perto`) o tópico dele e os
        /// subtópicos desse tópico, que são os que a lista fixa mostra.
        fn mark(&self, active: Option<usize>) {
            let topic_of = |i: usize| (0..=i).rev().find(|&k| self.rows[k].topic);
            let current = active.and_then(topic_of);
            for (i, row) in self.rows.iter().enumerate() {
                let topic = topic_of(i);
                let classes = row.link.class_list();
                let _ = classes.toggle_with_force("active", Some(i) == active);
                // um subtópico antes do primeiro tópico não tem de quem depender
                let near = topic.is_none() || topic == current;
                let _ = classes.toggle_with_force("perto", near);
            }
        }

        /// Desenha os riscos que o CSS deixou caber em cada título e guarda
        /// onde cada um ficou.
        fn arrange(&self) {
            for row in &self.rows {
                let _ = row.lines.class_list().remove_1("fora");
            }
            // janela baixa: saem primeiro os riscos dos trechos mais curtos
            let mut over = self.list.scroll_height() - self.list.client_height();
            while over > 0 {
                let lines = |i: &usize| self.runs(*i).iter().map(|(_, n)| n).sum::<i32>();
                let shortest = (0..self.rows.len())
                    .filter(|&i| self.rows[i].lines.offset_height() > 0)
                    .min_by_key(lines);
                let Some(i) = shortest else { break };
                let _ = self.rows[i].lines.class_list().add_1("fora");
                over -= LEAST;
            }
            let mut spots = Vec::new();
            let mut drawn = Vec::new();
            for (i, row) in self.rows.iter().enumerate() {
                if row.link.offset_height() > 0 {
                    spots.push((Some(i), f64::from(row.link.offset_top())));
                }
                let rows = row.lines.offset_height() / PITCH;
                if rows > 0 {
                    drawn.push((row, draw(&self.runs(i), rows)));
                }
            }
            let (start, height) = (self.list.offset_top(), self.list.client_height());
            let end = start + self.list.scroll_height();
            spots.push((None, f64::from(end)));
            self.spots.replace(spots);
            for (row, html) in drawn {
                row.lines.set_inner_html(&html);
            }
            px(&self.rail, "top", f64::from(start));
            px(&self.rail, "height", f64::from(height));
        }

        /// Os trechos que os riscos do título `i` mostram: os dele e, no
        /// tópico em que o leitor não está, os dos subtópicos escondidos.
        fn runs(&self, i: usize) -> Runs {
            let mut runs = self.rows[i].runs.clone();
            if self.rows[i].topic && !self.rows[i].link.class_list().contains("perto") {
                let parts = self.rows[i + 1..].iter().take_while(|r| !r.topic);
                runs.extend(parts.flat_map(|r| &r.runs));
            }
            runs
        }

        /// Rola a lista fixa, e só ela, até o título marcado ficar à vista.
        fn reveal(&self, active: Option<usize>) {
            let Some(row) = active.map(|i| &self.rows[i]) else {
                self.list.set_scroll_top(0);
                return;
            };
            let view = self.list.get_bounding_client_rect();
            let item = row.link.get_bounding_client_rect();
            if item.top() < view.top() || item.bottom() > view.bottom() {
                let delta = item.top() - view.top() - view.height() / 2.0;
                self.list.scroll_by_with_x_and_y(0.0, delta);
            }
        }

        /// Os pontos em que a altura da página casa com a da folha: o começo,
        /// cada título à vista e o fim do texto.
        fn pairs(&self, y: f64) -> Vec<(f64, f64)> {
            let rolled = f64::from(self.list.scroll_top());
            let mut pairs = vec![(0.0, f64::from(self.list.offset_top()))];
            for &(row, spot) in self.spots.borrow().iter() {
                let at = match (row, &self.article) {
                    (Some(i), _) => top(&self.rows[i].head),
                    (None, Some(a)) => a.get_bounding_client_rect().bottom(),
                    _ => 0.0,
                };
                pairs.push((at + y, spot - rolled));
            }
            pairs
        }

        /// Põe a marca no trecho que está na tela, e o fitilho até ela.
        fn follow(&self, y: f64, height: f64) {
            let pairs = self.pairs(y);
            let (from, to) = (along(&pairs, y), along(&pairs, y + height));
            let tall = (to - from).max(MARK);
            let start = f64::from(self.list.offset_top());
            let end = start + f64::from(self.list.client_height());
            let at = from.min(end - tall).max(start);
            px(&self.mark, "top", at);
            px(&self.mark, "height", tall);
            px(&self.ribbon, "height", at + tall / 2.0 + 14.0);
        }

        /// Leva a página ao trecho da folha que está em `client_y`.
        fn lead(&self, client_y: f64) {
            let back: Vec<_> = self
                .pairs(scroll_y())
                .iter()
                .map(|&(page, sheet)| (sheet, page))
                .collect();
            let half = f64::from(self.mark.offset_height()) / 2.0;
            let options = web_sys::ScrollToOptions::new();
            options.set_behavior(web_sys::ScrollBehavior::Instant);
            options.set_top(along(&back, client_y - top(&self.panel) - half));
            if let Some(window) = web_sys::window() {
                window.scroll_to_with_scroll_to_options(&options);
            }
        }
    }

    /// `x` levado de uma régua à outra, entre os dois pontos vizinhos dele.
    fn along(pairs: &[(f64, f64)], x: f64) -> f64 {
        let next = pairs.iter().position(|p| p.0 > x);
        match next.unwrap_or(pairs.len()) {
            0 => pairs.first().map_or(0.0, |p| p.1),
            i if i == pairs.len() => pairs[i - 1].1,
            i => {
                let ((x0, y0), (x1, y1)) = (pairs[i - 1], pairs[i]);
                y0 + (x - x0) / (x1 - x0) * (y1 - y0)
            }
        }
    }

    /// Lê o resumo que o gerador escreveu: `t5i8` são cinco linhas de texto e
    /// oito de lista.
    fn parse(text: &str) -> Runs {
        let mut runs = Runs::new();
        for b in text.bytes() {
            match runs.last_mut() {
                Some((_, n)) if b.is_ascii_digit() => *n = *n * 10 + i32::from(b - b'0'),
                _ => runs.push((b, 0)),
            }
        }
        runs
    }

    /// Os riscos de `runs` em `rows` linhas. Lista, quadro e tabela só
    /// aparecem com três linhas ou mais: menos que isso vira sujeira.
    fn draw(runs: &Runs, rows: i32) -> String {
        let total: i32 = runs.iter().map(|(_, n)| n).sum();
        let kind = |row: i32| {
            let mut left = row * total / rows;
            let run = runs.iter().find(|(_, n)| {
                left -= n;
                left < 0
            });
            run.map_or(b't', |r| r.0)
        };
        let mut groups = Runs::new();
        let mut add = |kind: u8, n: i32| match groups.last_mut() {
            Some((k, m)) if *k == kind => *m += n,
            _ => groups.push((kind, n)),
        };
        let (mut of, mut n) = (kind(0), 0);
        for row in 0..=rows {
            let next = if row < rows { kind(row) } else { 0 };
            if next != of {
                add(if n < 3 { b't' } else { of }, n);
                (of, n) = (next, 0);
            }
            n += 1;
        }
        let mut html = String::new();
        for (kind, n) in groups {
            let _ = write!(
                html,
                "<b class={} style=height:{}px></b>",
                kind as char,
                n * PITCH
            );
        }
        html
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
        let changes = window_event_listener(leptos::ev::hashchange, move |_| {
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
    #[expect(
        clippy::cast_possible_truncation,
        reason = "dois dígitos hexadecimais: no máximo 255"
    )]
    fn percent_decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if bytes[i] == b'%'
                && i + 2 < bytes.len()
                && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
            {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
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
