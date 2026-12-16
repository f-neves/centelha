//! O carrossel das imagens de uma criatura (fatia 8, tarefa 056).
//!
//! Port do `galeria-criatura.ts` do site atual (fonte fixada em 0f0c6e3e). A
//! criatura com duas imagens ou mais no índice tem `data-galeria` no card
//! (`{ base, total, itens: [[arquivo, mini, legenda, sexo]] }`, escrito pelo
//! gerador), e o clique na arte ou na lupa abre a caixa `#galeria`:
//! - o quadro 3:2 com a imagem inteira (`object-fit: contain`), as setas, a
//!   contagem "1 de N" e a fileira de miniaturas (até [`MAX_IN_CAROUSEL`]);
//! - acima disso, "Ver todas as N imagens", que troca o carrossel por uma
//!   grade, e "← Voltar ao carrossel";
//! - o clique na imagem grande (ou numa célula da grade) abre o visor, por
//!   cima do carrossel;
//! - as setas ← e → do teclado trocam a imagem (com Shift, é a criatura
//!   vizinha, em `view.rs`); o `Esc` fecha, mas com o visor aberto o `Esc` é
//!   dele;
//! - o arrasto do dedo no quadro, acima de 40 px na horizontal, troca a
//!   imagem, e o clique que alguns navegadores disparam logo depois do arrasto
//!   (até 400 ms) não abre o visor;
//! - ao fechar, o foco volta a quem abriu (a lupa, ou a arte), sem rolagem
//!   suave.
//!
//! Diferenças de propósito (tarefa 058):
//! - a caixa é um `<dialog>` aberto com `showModal`: o Tab fica preso nela, a
//!   página de trás fica inerte e o `Esc` é o do navegador (fecha o diálogo
//!   de cima, o visor antes do carrossel). No site atual é um `div` com
//!   `aria-modal`, e o Tab sai para a página;
//! - ao fechar, o foco vai para a lupa do card também quando o carrossel
//!   abriu pelo clique na arte (no atual, para o `body`);
//! - a imagem grande tem `srcset` com a miniatura (384 px) e o arquivo (1200
//!   px), os dois que o índice já tem: no celular, o navegador baixa a
//!   miniatura. O `data-galeria` não muda;
//! - o arrasto só vale com um dedo do começo ao fim, e o `touchcancel`
//!   descarta o gesto (no atual, a pinça podia trocar a imagem).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Document, Element, HtmlDialogElement, HtmlElement, HtmlImageElement};

use super::view::{Lightbox, Shot, by_id, focus_now, is_target, listen};

/// Quantas imagens o carrossel mostra (`MAX_NO_CARROSSEL`).
pub(super) const MAX_IN_CAROUSEL: usize = 8;

/// O arrasto mínimo, em px, que troca a imagem.
const SWIPE_PX: f64 = 40.0;

/// Por quanto tempo, depois de um arrasto, o clique na imagem não abre o visor.
const CLICK_AFTER_SWIPE_MS: f64 = 400.0;

/// A largura da imagem grande no quadro: a caixa (até 980 px, menos 1 rem de
/// margem e de enchimento de cada lado), menos a coluna das miniaturas acima
/// de 700 px.
const FRAME_SIZES: &str =
    "(max-width: 700px) calc(100vw - 4rem), min(calc(100vw - 12.5rem), 51rem)";

/// Uma imagem do `data-galeria`: o arquivo, a miniatura e a legenda.
struct Item {
    file: String,
    thumbnail: String,
    caption: String,
}

/// O `data-galeria` lido (`DadosGaleria`).
struct Data {
    base: String,
    total: String,
    items: Vec<Item>,
}

/// `lerDadosGaleria`: o JSON do card, ou nada se não tem `base`, ou se tem
/// menos de duas imagens.
fn read_data(text: &str) -> Option<Data> {
    let value = js_sys::JSON::parse(text).ok()?;
    let get = |v: &wasm_bindgen::JsValue, k: &str| js_sys::Reflect::get(v, &k.into()).ok();
    let base = get(&value, "base")?.as_string()?;
    let items = get(&value, "itens")?.dyn_into::<js_sys::Array>().ok()?;
    if items.length() < 2 {
        return None;
    }
    let total = get(&value, "total")
        .and_then(|t| t.as_f64())
        .map_or_default(|t| {
            js_sys::Number::from(t)
                .to_string_with_radix(10)
                .ok()
                .map_or_default(String::from)
        });
    let text_at = |a: &js_sys::Array, i: u32| a.get(i).as_string().unwrap_or_default();
    let items = items
        .iter()
        .map(|it| {
            let a = it
                .dyn_into::<js_sys::Array>()
                .unwrap_or_else(|_| js_sys::Array::new());
            Item {
                file: text_at(&a, 0),
                thumbnail: text_at(&a, 1),
                caption: text_at(&a, 2),
            }
        })
        .collect();
    Some(Data { base, total, items })
}

/// As imagens de um `data-galeria` para o visor, todas, na ordem.
pub(super) fn shots(text: &str) -> Option<Vec<Shot>> {
    let d = read_data(text)?;
    Some(
        d.items
            .iter()
            .map(|it| {
                (
                    format!("{}{}", d.base, it.file),
                    format!("{}{}", d.base, it.thumbnail),
                    it.caption.clone(),
                )
            })
            .collect(),
    )
}

#[derive(Default)]
struct State {
    data: Option<Data>,
    name: String,
    /// Quem abriu: recebe o foco ao fechar.
    opener: Option<HtmlElement>,
}

pub(super) struct Gallery {
    document: Document,
    lightbox: Lightbox,
    root: HtmlDialogElement,
    name: Element,
    frame: Element,
    image: HtmlImageElement,
    count: Element,
    thumbnails: Element,
    all: HtmlElement,
    grid: HtmlElement,
    body: HtmlElement,
    back: HtmlElement,
    close_button: HtmlElement,
    state: RefCell<State>,
    index: Cell<usize>,
    open: Cell<bool>,
    grid_mode: Cell<bool>,
    touch_start: Cell<(f64, f64)>,
    /// O gesto vale: começou com um dedo só e não passou a dois nem foi
    /// cancelado.
    touch_ok: Cell<bool>,
    swiped_at: Cell<f64>,
}

impl Gallery {
    /// Se a página tem a caixa: as peças dela e os ouvintes.
    pub(super) fn start(document: &Document, lightbox: Lightbox) -> Option<Rc<Gallery>> {
        let g = Rc::new(Gallery {
            document: document.clone(),
            lightbox,
            root: by_id(document, "galeria")?,
            name: by_id(document, "gal-nome")?,
            frame: by_id(document, "gal-quadro")?,
            image: by_id(document, "gal-img")?,
            count: by_id(document, "gal-cont")?,
            thumbnails: by_id(document, "gal-minis")?,
            all: by_id(document, "gal-todas")?,
            grid: by_id(document, "gal-grade")?,
            body: by_id(document, "gal-corpo")?,
            back: by_id(document, "gal-voltar")?,
            close_button: by_id(document, "gal-fechar")?,
            state: RefCell::new(State::default()),
            index: Cell::new(0),
            open: Cell::new(false),
            grid_mode: Cell::new(false),
            touch_start: Cell::new((0.0, 0.0)),
            touch_ok: Cell::new(false),
            swiped_at: Cell::new(0.0),
        });
        g.bind();
        Some(g)
    }

    pub(super) fn is_open(&self) -> bool {
        self.open.get()
    }

    /// Quantas o carrossel mostra (`nVisiveis`).
    fn shown(&self) -> usize {
        self.state
            .borrow()
            .data
            .as_ref()
            .map_or(0, |d| d.items.len().min(MAX_IN_CAROUSEL))
    }

    /// O endereço da imagem grande e da miniatura `i`, e a legenda (vazia
    /// quando a imagem não tem).
    fn item(&self, i: usize) -> Option<(String, String, String)> {
        let st = self.state.borrow();
        let d = st.data.as_ref()?;
        let it = d.items.get(i)?;
        Some((
            format!("{}{}", d.base, it.file),
            format!("{}{}", d.base, it.thumbnail),
            it.caption.clone(),
        ))
    }

    /// Todas as imagens, para o visor mostrar ao lado.
    fn all_shots(&self) -> Vec<Shot> {
        let len = self
            .state
            .borrow()
            .data
            .as_ref()
            .map_or(0, |d| d.items.len());
        (0..len).filter_map(|k| self.item(k)).collect()
    }

    /// Um passo para trás (`false`) ou para a frente (`true`), dando a volta
    /// nas pontas.
    fn step(&self, forward: bool) {
        let n = self.shown();
        if n == 0 {
            return;
        }
        let i = self.index.get();
        self.show(if forward {
            (i + 1) % n
        } else {
            (i + n - 1) % n
        });
    }

    /// `mostrar`: a imagem `i`, a contagem e a miniatura atual.
    fn show(&self, i: usize) {
        let n = self.shown();
        if n == 0 {
            return;
        }
        let idx = i % n;
        self.index.set(idx);
        let Some((src, mini, caption)) = self.item(idx) else {
            return;
        };
        self.image.set_sizes(FRAME_SIZES);
        self.image.set_srcset(&format!("{mini} 384w, {src} 1200w"));
        self.image.set_src(&src);
        let alt = if caption.is_empty() {
            let st = self.state.borrow();
            let total = st.data.as_ref().map_or_default(|d| d.total.clone());
            format!("{}, imagem {} de {}", st.name, idx + 1, total)
        } else {
            caption
        };
        self.image.set_alt(&alt);
        self.count
            .set_text_content(Some(&format!("{} de {}", idx + 1, n)));
        let Ok(minis) = self.thumbnails.query_selector_all(".gal-mini") else {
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
                options.set_inline(web_sys::ScrollLogicalPosition::Center);
                b.scroll_into_view_with_scroll_into_view_options(&options);
            }
        }
    }

    /// Um botão com uma miniatura (`lazy`, sem `alt`).
    fn thumb_button(&self, class: &str, label: &str, src: &str) -> Option<Element> {
        let b = self.document.create_element("button").ok()?;
        let _ = b.set_attribute("type", "button");
        b.set_class_name(class);
        let _ = b.set_attribute("aria-label", label);
        let m = self
            .document
            .create_element("img")
            .ok()?
            .dyn_into::<HtmlImageElement>()
            .ok()?;
        m.set_src(src);
        m.set_alt("");
        let _ = m.set_attribute("loading", "lazy");
        m.set_decoding("async");
        let _ = b.append_child(&m);
        Some(b)
    }

    /// `montarMinis`: as miniaturas do carrossel.
    fn build_thumbnails(self: &Rc<Self>) {
        self.thumbnails.set_text_content(None);
        let n = self.shown();
        for k in 0..n {
            let Some((_, mini, _)) = self.item(k) else {
                continue;
            };
            let Some(b) = self.thumb_button("gal-mini", &format!("Imagem {} de {n}", k + 1), &mini)
            else {
                continue;
            };
            let g = self.clone();
            listen(&b, "click", move |_| g.show(k));
            let _ = self.thumbnails.append_child(&b);
        }
    }

    /// `montarGrade`: todas as imagens, cada uma abre o visor.
    fn build_grid(self: &Rc<Self>) {
        self.grid.set_text_content(None);
        let len = self
            .state
            .borrow()
            .data
            .as_ref()
            .map_or(0, |d| d.items.len());
        for k in 0..len {
            let Some((_, mini, caption)) = self.item(k) else {
                continue;
            };
            let label = if caption.is_empty() {
                format!("Ver a imagem {} em tela cheia", k + 1)
            } else {
                caption.clone()
            };
            let Some(b) = self.thumb_button("gal-celula", &label, &mini) else {
                continue;
            };
            let g = self.clone();
            listen(&b, "click", move |_| {
                let name = g.state.borrow().name.clone();
                g.lightbox.open_set(g.all_shots(), k, &name);
            });
            let _ = self.grid.append_child(&b);
        }
    }

    /// `modo`: o carrossel ou a grade.
    fn set_grid(self: &Rc<Self>, grid: bool) {
        self.grid_mode.set(grid);
        self.body.set_hidden(grid);
        self.grid.set_hidden(!grid);
        self.back.set_hidden(!grid);
        let few = self
            .state
            .borrow()
            .data
            .as_ref()
            .is_none_or(|d| d.items.len() <= MAX_IN_CAROUSEL);
        self.all.set_hidden(grid || few);
        if grid {
            self.build_grid();
        }
    }

    /// `abrir`: lê o `data-galeria`, monta e mostra a primeira; o foco vai
    /// para o ✕.
    pub(super) fn open(self: &Rc<Self>, text: &str, name: &str, opener: Option<HtmlElement>) {
        let Some(data) = read_data(text) else {
            return;
        };
        let total = data.total.clone();
        {
            let mut st = self.state.borrow_mut();
            st.data = Some(data);
            st.name = name.to_string();
            st.opener = opener;
        }
        self.name.set_text_content(Some(name));
        self.all
            .set_text_content(Some(&format!("Ver todas as {total} imagens")));
        self.build_thumbnails();
        self.set_grid(false);
        self.show(0);
        if !self.root.open() {
            let _ = self.root.show_modal();
        }
        self.open.set(true);
        super::view::body_overflow(&self.document, "hidden");
        let _ = self.close_button.focus();
    }

    /// `fechar`: com `no_focus` (quem troca de criatura por dentro do
    /// visor), o foco não volta ao card.
    pub(super) fn close(&self, no_focus: bool) {
        if !self.open.get() {
            return;
        }
        self.open.set(false);
        self.root.close();
        let _ = self.image.remove_attribute("srcset");
        let _ = self.image.remove_attribute("src");
        self.thumbnails.set_text_content(None);
        self.grid.set_text_content(None);
        if !self.lightbox.is_open() {
            super::view::body_overflow(&self.document, "");
        }
        if !no_focus {
            let opener = self.state.borrow().opener.clone();
            if let Some(el) = opener {
                focus_now(&el);
            }
        }
    }

    fn bind(self: &Rc<Self>) {
        for (id, forward) in [("gal-ant", false), ("gal-prox", true)] {
            if let Some(b) = self.document.get_element_by_id(id) {
                let g = self.clone();
                listen(&b, "click", move |_| g.step(forward));
            }
        }
        let g = self.clone();
        listen(&self.close_button, "click", move |_| g.close(false));
        let g = self.clone();
        // O botão que se clicou some na troca: o foco vai para o que toma o
        // lugar dele (o "Voltar" na grade, o "Ver todas" no carrossel), e não
        // cai no `body` com o diálogo aberto.
        listen(&self.all, "click", move |_| {
            g.set_grid(true);
            focus_now(&g.back);
        });
        let g = self.clone();
        listen(&self.back, "click", move |_| {
            g.set_grid(false);
            let to = if g.all.hidden() {
                &g.close_button
            } else {
                &g.all
            };
            focus_now(to);
        });
        let g = self.clone();
        listen(&self.root, "click", move |ev| {
            if is_target(&ev, &g.root) {
                g.close(false);
            }
        });
        // O `Esc` é o do navegador (fecha o diálogo de cima); se foi ele que
        // fechou o carrossel, a limpeza e o foco vêm aqui.
        let g = self.clone();
        listen(&self.root, "close", move |_| {
            if g.open.get() && !g.root.open() {
                g.close(false);
            }
        });
        // As setas: com o visor aberto, o teclado é dele.
        let g = self.clone();
        listen(&self.document, "keydown", move |ev| {
            if !g.open.get() || g.lightbox.is_open() {
                return;
            }
            let Some(k) = ev.dyn_ref::<web_sys::KeyboardEvent>() else {
                return;
            };
            // Shift com a seta é a criatura vizinha (`view.rs`)
            if g.grid_mode.get() || k.shift_key() {
                return;
            }
            let forward = match k.key().as_str() {
                "ArrowLeft" => false,
                "ArrowRight" => true,
                _ => return,
            };
            ev.prevent_default();
            g.step(forward);
        });
        self.bind_touch();
        // O clique na imagem grande abre o visor.
        let g = self.clone();
        listen(&self.image, "click", move |_| {
            if js_sys::Date::now() - g.swiped_at.get() < CLICK_AFTER_SWIPE_MS {
                return;
            }
            let name = g.state.borrow().name.clone();
            g.lightbox.open_set(g.all_shots(), g.index.get(), &name);
        });
    }

    /// O arrasto no quadro troca a imagem.
    fn bind_touch(self: &Rc<Self>) {
        let passive = web_sys::AddEventListenerOptions::new();
        passive.set_passive(true);
        let g = self.clone();
        let start =
            Closure::<dyn FnMut(web_sys::TouchEvent)>::new(move |e: web_sys::TouchEvent| {
                // um segundo dedo desfaz o gesto
                let one = e.touches().length() == 1;
                g.touch_ok.set(one);
                if one && let Some(t) = e.touches().get(0) {
                    g.touch_start
                        .set((f64::from(t.client_x()), f64::from(t.client_y())));
                }
            });
        let _ = self
            .frame
            .add_event_listener_with_callback_and_add_event_listener_options(
                "touchstart",
                start.as_ref().unchecked_ref(),
                &passive,
            );
        start.forget();
        let g = self.clone();
        let end = Closure::<dyn FnMut(web_sys::TouchEvent)>::new(move |e: web_sys::TouchEvent| {
            // só o fim de um gesto de um dedo, que não passou a dois
            if !g.touch_ok.replace(false)
                || e.touches().length() > 0
                || e.changed_touches().length() != 1
            {
                return;
            }
            let Some(t) = e.changed_touches().get(0) else {
                return;
            };
            let (x0, y0) = g.touch_start.get();
            let dx = f64::from(t.client_x()) - x0;
            let dy = f64::from(t.client_y()) - y0;
            if dx.abs() > SWIPE_PX && dx.abs() > dy.abs() {
                g.swiped_at.set(js_sys::Date::now());
                g.step(dx < 0.0);
            }
        });
        let _ = self
            .frame
            .add_event_listener_with_callback_and_add_event_listener_options(
                "touchend",
                end.as_ref().unchecked_ref(),
                &passive,
            );
        end.forget();
        // o `touchcancel` descarta o gesto
        let g = self.clone();
        let cancel =
            Closure::<dyn FnMut(web_sys::TouchEvent)>::new(move |_: web_sys::TouchEvent| {
                g.touch_ok.set(false);
            });
        let _ = self
            .frame
            .add_event_listener_with_callback_and_add_event_listener_options(
                "touchcancel",
                cancel.as_ref().unchecked_ref(),
                &passive,
            );
        cancel.forget();
    }
}
