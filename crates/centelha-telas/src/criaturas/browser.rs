//! As criaturas da mesa no navegador: implementa [`Page`] com o DOM e roda a tela num laço só. Os ouvintes ficam
//! nos contêineres (a busca, a grade, os filtros), ligados uma vez, e só põem um [`Event`] na fila; o laço os tira
//! em ordem e chama [`Creatures::handle`]. Nada aqui decide o que mostrar nem o que gravar.
//!
//! O card da criatura é a janela `#card-modal` da página: o X e o fundo a fecham, e o Esc também, como no
//! `MesaCab.astro`; o clique na arte do card e o "trocar" do equipamento vão para a fila. Diferença de propósito
//! (acessibilidade, como na ficha resumida): ao abrir, o foco vai para o ✕; enquanto o card está aberto, o Tab
//! fica dentro dele; ao fechar, o foco volta à arte ou ao "Card ›" que o abriu (o site atual deixava o foco
//! perdido no corpo da página).
//!
//! A janela da variante é o `<dialog>` da página: "Salvar" e "Voltar ao original" respondem sem fechá-la (a tela
//! fecha depois de perguntar), "Cancelar" e Esc fecham. Os avisos e as perguntas são os do site (`ui_dialog`).

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Poll, Waker};

use centelha_supabase::{RosterApi, RosterContext, VariantFields};
use js_sys::{Function, Promise, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, Element, HtmlDialogElement, HtmlElement, Response, Window};

use crate::dom::{listen, ms};
use crate::encode_component;
use crate::ui_dialog::{self, Dialog};

use super::card::{self, CARD_TABLES_FILE, CREATURE_DIR};
use super::{BESTIARY_FILE, Event, Page, VariantChoice, VariantOpen, WORN_KEY, ids, open};

/// A fila dos eventos: os ouvintes põem, o laço tira.
#[derive(Default)]
struct Queue {
    items: RefCell<VecDeque<Event>>,
    waker: RefCell<Option<Waker>>,
}

impl Queue {
    fn push(&self, e: Event) {
        self.items.borrow_mut().push_back(e);
        if let Some(w) = self.waker.borrow_mut().take() {
            w.wake();
        }
    }

    async fn next(&self) -> Event {
        poll_fn(|cx| {
            if let Some(e) = self.items.borrow_mut().pop_front() {
                return Poll::Ready(e);
            }
            *self.waker.borrow_mut() = Some(cx.waker().clone());
            Poll::Pending
        })
        .await
    }
}

struct DomPage {
    window: Window,
    doc: Document,
    queue: Rc<Queue>,
    /// As esperas do `debounce`, por chave.
    timers: RefCell<HashMap<String, i32>>,
    /// O pedido do bestiário magro, feito ao montar.
    bestiary: RefCell<Option<Promise>>,
    /// Quem a janela da variante responde agora.
    answer: Rc<RefCell<Option<Function>>>,
    /// O botão da variante clicado com a janela aberta e ninguém esperando (entre o "Voltar ao original" desistido
    /// e a espera seguinte): a espera seguinte o recebe, em vez de o clique se perder. Tarefa 110.
    early: Rc<RefCell<Option<&'static str>>>,
}

fn element(doc: &Document, id: &str) -> Option<HtmlElement> {
    doc.get_element_by_id(id)?.dyn_into().ok()
}

fn value_of(e: &JsValue) -> String {
    Reflect::get(e, &JsValue::from_str("value"))
        .ok()
        .and_then(|v| v.as_string())
        .unwrap_or_default()
}

fn set_value_of(e: &JsValue, v: &str) {
    let _ = Reflect::set(e, &JsValue::from_str("value"), &JsValue::from_str(v));
}

/// `document.body.style.overflow`: a página não rola atrás do card aberto.
fn body_overflow(doc: &Document, value: &str) {
    if let Some(body) = doc.body()
        && let Ok(style) = Reflect::get(&body, &JsValue::from_str("style"))
    {
        let _ = Reflect::set(
            &style,
            &JsValue::from_str("overflow"),
            &JsValue::from_str(value),
        );
    }
}

/// O que abre o card na lista.
const OPENER: &str = ".ver-card, .cri-arte";

/// O que recebe o Tab dentro do card.
const FOCUSABLE: &str = "button, a[href], input, select, textarea, [tabindex]:not([tabindex='-1'])";

/// O foco no ✕ do card (o card acabou de abrir, ou o que tinha o foco saiu com o redesenho).
fn focus_close(modal: &HtmlElement) {
    if let Ok(Some(x)) = modal.query_selector(".card-modal-x")
        && let Ok(x) = x.dyn_into::<HtmlElement>()
    {
        let _ = x.focus();
    }
}

/// O foco de volta a quem abriu o card. Se a lista se redesenhou, procura o mesmo lugar (a mesma criatura, a
/// arte ou o botão); a arte, que não recebe Tab, recebe o foco só por aqui (`tabindex="-1"`).
fn focus_opener(doc: &Document, opener: Option<&Element>) {
    let Some(o) = opener else { return };
    let el = if o.is_connected() {
        Some(o.clone())
    } else {
        let class = if o.class_list().contains("ver-card") {
            ".ver-card"
        } else {
            ".cri-arte"
        };
        let id = attr(o, "data-mon");
        let list = doc
            .query_selector_all(&format!("#{} {class}", ids::GRID))
            .ok();
        list.and_then(|l| {
            (0..l.length())
                .filter_map(|i| l.item(i)?.dyn_into::<Element>().ok())
                .find(|e| attr(e, "data-mon") == id)
        })
    };
    if let Some(el) = el.and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
        if !el.has_attribute("tabindex") && el.tag_name() != "BUTTON" {
            let _ = el.set_attribute("tabindex", "-1");
        }
        let _ = el.focus();
    }
}

/// O Tab preso no card aberto: do último volta ao primeiro, e o Shift+Tab ao contrário.
fn trap_tab(doc: &Document, modal: &HtmlElement, k: &web_sys::KeyboardEvent) {
    let Ok(list) = modal.query_selector_all(FOCUSABLE) else {
        return;
    };
    let targets: Vec<HtmlElement> = (0..list.length())
        .filter_map(|i| list.item(i)?.dyn_into::<HtmlElement>().ok())
        .collect();
    if targets.is_empty() {
        return;
    }
    let active = doc.active_element();
    let at = targets.iter().position(|t| {
        active.as_ref().is_some_and(|a| {
            let e: &Element = t;
            a == e
        })
    });
    let last = targets.len() - 1;
    let next = if k.shift_key() {
        match at {
            Some(0) | None => last,
            Some(i) => i - 1,
        }
    } else {
        match at {
            Some(i) if i < last => i + 1,
            _ => 0,
        }
    };
    k.prevent_default();
    let _ = targets[next].focus();
}

/// O elemento do evento, subindo até o seletor.
fn closest(e: &web_sys::Event, selector: &str) -> Option<Element> {
    e.target()?
        .dyn_into::<Element>()
        .ok()?
        .closest(selector)
        .ok()
        .flatten()
}

fn attr(e: &Element, name: &str) -> String {
    e.get_attribute(name).unwrap_or_default()
}

/// Os campos da janela, na ordem de [`VariantFields`].
const FIELDS: [&str; 11] = [
    ids::V_NICKNAME,
    ids::V_GROUP,
    ids::V_HP,
    ids::V_DEFENSE,
    ids::V_SPEED,
    ids::V_ATTACK,
    ids::V_DAMAGE,
    ids::V_ABS_IMPACT,
    ids::V_ABS_CUT,
    ids::V_ABS_PIERCE,
    ids::V_NOTES,
];

fn as_list(f: &VariantFields) -> [&str; 11] {
    [
        &f.nickname,
        &f.group,
        &f.hp,
        &f.defense,
        &f.speed,
        &f.attack,
        &f.damage,
        &f.absorb_impact,
        &f.absorb_cut,
        &f.absorb_pierce,
        &f.notes,
    ]
}

impl DomPage {
    fn dialog(&self) -> Option<HtmlDialogElement> {
        self.doc
            .get_element_by_id(ids::VARIANT_DIALOG)?
            .dyn_into()
            .ok()
    }

    fn read_fields(&self) -> VariantFields {
        let v = |id: &str| {
            self.doc
                .get_element_by_id(id)
                .map(|e| value_of(&e))
                .unwrap_or_default()
        };
        VariantFields {
            nickname: v(ids::V_NICKNAME),
            group: v(ids::V_GROUP),
            hp: v(ids::V_HP),
            defense: v(ids::V_DEFENSE),
            speed: v(ids::V_SPEED),
            attack: v(ids::V_ATTACK),
            damage: v(ids::V_DAMAGE),
            absorb_impact: v(ids::V_ABS_IMPACT),
            absorb_cut: v(ids::V_ABS_CUT),
            absorb_pierce: v(ids::V_ABS_PIERCE),
            notes: v(ids::V_NOTES),
        }
    }

    /// A resposta da janela da variante.
    fn choice(&self, got: Option<&str>) -> VariantChoice {
        match got {
            Some("salvar") => VariantChoice::Save(Box::new(self.read_fields())),
            Some("limpar") => VariantChoice::Clear,
            _ => VariantChoice::Cancel,
        }
    }

    /// Os botões da janela da variante, uma vez: cada um responde a quem espera.
    fn wire_variant(&self) {
        let Some(dlg) = self.dialog() else {
            return;
        };
        let reply = |answer: &Rc<RefCell<Option<Function>>>, what: &str| {
            let waiting = answer.borrow_mut().take();
            if let Some(f) = &waiting {
                let _ = f.call1(&JsValue::NULL, &JsValue::from_str(what));
            }
            waiting.is_some()
        };
        for (id, what) in [(ids::V_SAVE, "salvar"), (ids::V_CLEAR, "limpar")] {
            if let Some(b) = self.doc.get_element_by_id(id) {
                let (answer, early, d) =
                    (Rc::clone(&self.answer), Rc::clone(&self.early), dlg.clone());
                listen(&b, "click", move |_| {
                    if !reply(&answer, what) && d.open() {
                        *early.borrow_mut() = Some(what);
                    }
                });
            }
        }
        if let Some(b) = self.doc.get_element_by_id(ids::V_CANCEL) {
            let d = dlg.clone();
            listen(&b, "click", move |_| d.close());
        }
        // O `close` chega numa tarefa depois do `close()`: o de uma abertura anterior pode chegar com a janela já
        // reaberta, e não responde pela nova (a janela aberta é a prova). Tarefa 110.
        let (answer, early, d) = (Rc::clone(&self.answer), Rc::clone(&self.early), dlg.clone());
        listen(&dlg, "close", move |_| {
            if d.open() {
                return;
            }
            early.borrow_mut().take();
            reply(&answer, "cancelar");
        });
    }

    /// A janela do card: fechar (o X, o fundo, o Esc) e as trocas de dentro dele.
    fn wire_card(&self) {
        let Some(modal) = element(&self.doc, ids::CARD_MODAL) else {
            return;
        };
        // quem abriu o card (a arte ou o "Card ›"), para o foco voltar a ele ao fechar
        let opener: Rc<RefCell<Option<Element>>> = Rc::new(RefCell::new(None));
        {
            let o = Rc::clone(&opener);
            listen(&self.doc, "click", move |e| {
                if let Some(el) = closest(&e, OPENER) {
                    *o.borrow_mut() = Some(el);
                }
            });
        }
        let close = {
            let (m, doc, o) = (modal.clone(), self.doc.clone(), Rc::clone(&opener));
            move || {
                m.set_hidden(true);
                body_overflow(&doc, "");
                focus_opener(&doc, o.borrow().as_ref());
            }
        };
        if let Ok(list) = modal.query_selector_all("[data-fechar]") {
            for i in 0..list.length() {
                if let Some(n) = list.item(i) {
                    let close = close.clone();
                    listen(&n, "click", move |_| close());
                }
            }
        }
        let (m, doc) = (modal.clone(), self.doc.clone());
        listen(&self.doc, "keydown", move |e| {
            if m.hidden() {
                return;
            }
            let Some(k) = e.dyn_ref::<web_sys::KeyboardEvent>() else {
                return;
            };
            match k.key().as_str() {
                "Escape" => close(),
                "Tab" => trap_tab(&doc, &m, k),
                _ => {}
            }
        });
        if let Some(body) = self.doc.get_element_by_id(ids::CARD_BODY) {
            let q = Rc::clone(&self.queue);
            listen(&body, "click", move |e| {
                if let Some(img) = closest(&e, "img[data-troca]") {
                    q.push(Event::CardImage(attr(&img, "data-troca")));
                } else if let Some(b) = closest(&e, "[data-vestida]") {
                    q.push(Event::CardWorn(attr(&b, "data-vestida")));
                }
            });
        }
    }

    /// Os ouvintes, uma vez, nos contêineres.
    fn wire(&self) {
        let q = &self.queue;
        let doc = &self.doc;
        if let Some(search) = doc.get_element_by_id(ids::SEARCH) {
            let (q, s) = (Rc::clone(q), search.clone());
            listen(&search, "input", move |_| {
                q.push(Event::Search(value_of(&s)))
            });
        }
        if let Some(results) = doc.get_element_by_id(ids::RESULTS) {
            let q = Rc::clone(q);
            listen(&results, "click", move |e| {
                if let Some(li) = closest(&e, "li[data-mon]") {
                    q.push(Event::Add(attr(&li, "data-mon")));
                }
            });
            // o clique fora da busca fecha os achados (só a tela, nada a decidir)
            let r = results.clone();
            listen(doc, "click", move |e| {
                if closest(&e, ".cri-busca").is_none()
                    && let Ok(r) = r.clone().dyn_into::<HtmlElement>()
                {
                    r.set_hidden(true);
                }
            });
        }
        for id in [ids::FILTER_TEXT, ids::FILTER_GROUP, ids::FILTER_ORDER] {
            if let Some(f) = doc.get_element_by_id(id) {
                let q = Rc::clone(q);
                listen(&f, "input", move |_| q.push(Event::Repaint));
            }
        }
        if let Some(b) = doc.get_element_by_id(ids::FILTER_VISIBLE) {
            let q = Rc::clone(q);
            listen(&b, "click", move |_| q.push(Event::CycleVisible));
        }
        let Some(grid) = doc.get_element_by_id(ids::GRID) else {
            return;
        };
        let qc = Rc::clone(q);
        listen(&grid, "click", move |e| {
            let by = |sel: &str, attr_name: &str| closest(&e, sel).map(|el| attr(&el, attr_name));
            if let Some(id) = by(".cri-vis", "data-cr") {
                qc.push(Event::ToggleVisible(id));
            } else if let Some(id) = by(".cri-rm", "data-cr") {
                qc.push(Event::Remove(id));
            } else if let Some(id) = by(".cri-edit", "data-cr") {
                qc.push(Event::Variant(id));
            } else if let Some(el) = closest(&e, ".ver-card, .cri-arte") {
                qc.push(Event::OpenCard {
                    id: attr(&el, "data-mon"),
                    form: attr(&el, "data-forma-card"),
                });
            }
        });
        let qi = Rc::clone(q);
        listen(&grid, "input", move |e| {
            if let Some(ta) = closest(&e, ".cri-notas") {
                let value = value_of(&ta);
                qi.push(Event::NotesInput {
                    id: attr(&ta, "data-cr"),
                    value,
                });
            }
        });
        let qs = Rc::clone(q);
        listen(&grid, "change", move |e| {
            if let Some(sel) = closest(&e, "select[data-forma-peca]") {
                qs.push(Event::Form {
                    row: attr(&sel, "data-forma-peca"),
                    monster: attr(&sel, "data-forma-monstro"),
                    form: value_of(&sel),
                });
            }
        });
    }
}

impl Page for DomPage {
    fn html(&self, id: &str, html: &str) {
        if let Some(e) = self.doc.get_element_by_id(id) {
            e.set_inner_html(html);
        }
    }

    fn hidden(&self, id: &str, hidden: bool) {
        if let Some(e) = element(&self.doc, id) {
            e.set_hidden(hidden);
        }
    }

    fn text(&self, id: &str, text: &str) {
        if let Some(e) = self.doc.get_element_by_id(id) {
            e.set_text_content(Some(text));
        }
    }

    fn value(&self, id: &str) -> String {
        self.doc
            .get_element_by_id(id)
            .map(|e| value_of(&e))
            .unwrap_or_default()
    }

    fn set_value(&self, id: &str, value: &str) {
        if let Some(e) = self.doc.get_element_by_id(id) {
            set_value_of(&e, value);
        }
    }

    fn cycle_button(&self, label: &str, title: &str, primary: bool) {
        if let Some(b) = element(&self.doc, ids::FILTER_VISIBLE) {
            b.set_text_content(Some(label));
            b.set_title(title);
            let _ = b.class_list().toggle_with_force("primary", primary);
        }
    }

    async fn confirm(&self, text: &str, title: &str, ok: &str, danger: bool) -> bool {
        let d = Dialog {
            title,
            message: Some(text),
            field: None,
            ok,
            cancel: Some("Cancelar"),
            danger,
        };
        ui_dialog::open(&self.doc, &d).await.is_some()
    }

    fn error(&self, text: &str) {
        let doc = self.doc.clone();
        let text = text.to_owned();
        spawn_local(async move {
            let d = Dialog {
                title: "Erro",
                message: Some(&text),
                field: None,
                ok: "Fechar",
                cancel: None,
                danger: true,
            };
            let _ = ui_dialog::open(&doc, &d).await;
        });
    }

    async fn variant(&self, opened: Option<&VariantOpen>) -> VariantChoice {
        let Some(dlg) = self.dialog() else {
            return VariantChoice::Cancel;
        };
        // a janela nova esquece o clique de antes; a que segue aberta recebe o clique que chegou sem ninguém esperando
        let early = self.early.borrow_mut().take();
        if opened.is_none()
            && let Some(what) = early
        {
            return self.choice(Some(what));
        }
        let answer = Rc::clone(&self.answer);
        let wait = Promise::new(&mut |resolve: Function, _| {
            *answer.borrow_mut() = Some(resolve);
        });
        if let Some(o) = opened {
            if let Some(t) = self.doc.get_element_by_id(ids::VARIANT_TITLE) {
                t.set_text_content(Some(&o.title));
            }
            let (values, holders) = (as_list(&o.fields), as_list(&o.placeholders));
            for (i, id) in FIELDS.iter().enumerate() {
                if let Some(e) = self.doc.get_element_by_id(id) {
                    set_value_of(&e, values[i]);
                    // o apelido, o grupo e as notas têm a dica fixa da página
                    if (2..=9).contains(&i) {
                        let _ = e.set_attribute("placeholder", holders[i]);
                    }
                }
            }
            if dlg.show_modal().is_err() {
                self.answer.borrow_mut().take();
                return VariantChoice::Cancel;
            }
        }
        let got = JsFuture::from(wait).await.ok().and_then(|v| v.as_string());
        self.choice(got.as_deref())
    }

    fn close_variant(&self) {
        if let Some(d) = self.dialog() {
            d.close();
        }
    }

    fn later(&self, key: &str, wait: u32, event: Event) {
        if let Some(t) = self.timers.borrow_mut().remove(key) {
            self.window.clear_timeout_with_handle(t);
        }
        let q = Rc::clone(&self.queue);
        let run = Closure::once_into_js(move || q.push(event));
        if let Ok(t) = self
            .window
            .set_timeout_with_callback_and_timeout_and_arguments_0(run.unchecked_ref(), ms(wait))
        {
            self.timers.borrow_mut().insert(key.to_owned(), t);
        }
    }

    fn open_card(&self, html: &str) {
        self.card_body(html);
        if let Some(m) = element(&self.doc, ids::CARD_MODAL) {
            m.set_hidden(false);
            body_overflow(&self.doc, "hidden");
            focus_close(&m);
        }
    }

    fn card_body(&self, html: &str) {
        // o botão que tinha o foco (trocar o equipamento) sai com o redesenho: o foco vai para o novo, ou fica no ✕
        let worn = self
            .doc
            .active_element()
            .is_some_and(|a| a.has_attribute("data-vestida"));
        if let Some(b) = self.doc.get_element_by_id(ids::CARD_BODY) {
            b.set_inner_html(html);
            if worn
                && let Ok(Some(w)) = b.query_selector("[data-vestida]")
                && let Ok(w) = w.dyn_into::<HtmlElement>()
            {
                let _ = w.focus();
            }
        }
        if let Some(m) = element(&self.doc, ids::CARD_MODAL)
            && !m.hidden()
            && !self
                .doc
                .active_element()
                .is_some_and(|a| m.contains(Some(&a)))
        {
            focus_close(&m);
        }
    }

    fn card_open(&self) -> bool {
        element(&self.doc, ids::CARD_MODAL).is_some_and(|m| !m.hidden())
    }

    async fn fetch_text(&self, url: &str) -> Option<String> {
        fetch_text(&self.window, url).await
    }

    fn stored(&self, key: &str) -> Option<String> {
        self.window
            .local_storage()
            .ok()
            .flatten()?
            .get_item(key)
            .ok()
            .flatten()
    }

    fn store(&self, key: &str, value: &str) {
        if let Ok(Some(s)) = self.window.local_storage() {
            let _ = s.set_item(key, value);
        }
    }

    async fn bestiary(&self) -> Option<String> {
        let promise = self.bestiary.borrow_mut().take()?;
        let response: Response = JsFuture::from(promise).await.ok()?.dyn_into().ok()?;
        if !response.ok() {
            return None;
        }
        JsFuture::from(response.text().ok()?)
            .await
            .ok()?
            .as_string()
    }

    fn replace(&self, url: &str) {
        let _ = self.window.location().replace(url);
    }

    fn here(&self) -> String {
        let l = self.window.location();
        format!(
            "{}{}",
            l.pathname().unwrap_or_default(),
            l.search().unwrap_or_default()
        )
    }
}

async fn fetch_text(window: &Window, url: &str) -> Option<String> {
    let response: Response = JsFuture::from(window.fetch_with_str(url))
        .await
        .ok()?
        .dyn_into()
        .ok()?;
    if !response.ok() {
        return None;
    }
    JsFuture::from(response.text().ok()?)
        .await
        .ok()?
        .as_string()
}

/// O card de leitura da criatura `id`, em HTML com todo texto escapado, para a página que o mostra na caixa dela.
/// `image` é o endereço da imagem, com a base; vazio, a primeira da criatura. Nada, se a criatura não chegou.
pub async fn card_alone(base: &str, id: &str, image: &str) -> Option<String> {
    let window = web_sys::window()?;
    let url = format!("{base}{CREATURE_DIR}/{}.json", encode_component(id));
    let creature = fetch_text(&window, &url).await?;
    // sem as tabelas o card ainda abre: a Arte sai pelo id
    let tables = fetch_text(&window, &format!("{base}{CARD_TABLES_FILE}")).await;
    let stored = window.local_storage().ok().flatten();
    let worn = stored.and_then(|s| s.get_item(WORN_KEY).ok().flatten());
    card::card_alone(
        &creature,
        &tables.unwrap_or_default(),
        base,
        image,
        &worn.unwrap_or_default(),
    )
}

/// Monta as criaturas depois do cabeçalho da mesa: `ctx` é a mesa aberta e o papel. Sem a página das criaturas não
/// faz nada. Pede o bestiário magro já, liga os ouvintes e deixa o laço da tela rodando.
pub async fn montar<A: RosterApi + 'static>(
    doc: &Document,
    base: &str,
    ctx: RosterContext,
    api: Rc<A>,
) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if doc.get_element_by_id(ids::GRID).is_none() {
        return;
    }
    let bestiary = window.fetch_with_str(&format!("{base}{BESTIARY_FILE}"));
    let page = Rc::new(DomPage {
        window,
        doc: doc.clone(),
        queue: Rc::new(Queue::default()),
        timers: RefCell::new(HashMap::new()),
        bestiary: RefCell::new(Some(bestiary)),
        answer: Rc::new(RefCell::new(None)),
        early: Rc::new(RefCell::new(None)),
    });
    page.wire();
    page.wire_variant();
    page.wire_card();
    let base = base.to_owned();
    spawn_local(async move {
        let Some(mut screen) = open(&*page, &*api, &base, ctx).await else {
            return;
        };
        loop {
            let e = page.queue.next().await;
            if !screen.handle(&*page, &*api, e).await {
                break;
            }
        }
    });
}
