//! A tela da mesa de verdade do Mestre, `mesa/combate/` (tarefa 135): o mesmo desenho da `grid/` (o contexto, o
//! desenhista, a câmera, o clique por raio, os rótulos e a régua), com o estado do `Board` do motor e os gestos em
//! intenções (`crate::mesa`). Só o pacote `centelha-mesa-combate` a liga (feature `mestre`).
//! O canvas, a câmera e o ponteiro são do palco comum às páginas do combate (`super::stage`).
//!
//! - Ao abrir: o mapa e os eventos do combate da mesa (o pacote da página os lê do banco e chama [`open_real`]), o
//!   `replay` do motor e a cena dele. O pacote de prova abre também os combates de teste (`proof.rs`).
//! - O clique no chão, na porta e os botões montam a intenção e a mandam ao transporte; a tela não muda nada antes
//!   da resposta, a não ser a peça que anda (ela vai ao destino e volta se vier a recusa).
//! - Os eventos que chegam passam pelo `Table::take`; o Tick fechado e a peça movida andam na tela pelo caminho do
//!   evento. A recusa vai ao registro com a frase do motor.
//! - Os eventos de outras telas chegam por [`feed`] (o canal, o pulso): entram os que a tela ainda não tem, e só com
//!   a tela livre (sem resposta pendente nem peça andando).
//! - A anotação da peça e o aviso do esbarrão ficam em [`notes`]: o painel, o destaque no mapa e o aviso do que não
//!   se leu. O registro põe a consequência debaixo do evento que a causou (`Table::line`).
//! - `window.centelhaMesa`: `estado()`, `tela(x, y)`, `peca(id)`, `muro(i)` e `mandar(texto)` (a intenção dada,
//!   pelo mesmo caminho dos gestos), para a P2.

use std::cell::RefCell;
use std::rc::Rc;

use js_sys::{Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, HtmlCanvasElement, HtmlElement, HtmlInputElement, PointerEvent,
    ResizeObserver, WheelEvent, Window,
};

use centelha_grid::board::{Event, EventKind, Intent};
use centelha_grid::{Point, map::DoorState};

use super::form::FormBox;
use super::menu::{MenuBox, asks_menu, long_press};
use super::orders::{Act, Orders};
use super::pictures::Came;
use super::stage::{At, Key, Stage, StageIds, Walk, floor_hit, on_frame};
use super::{by_id, listen, request_id, stay_still, typing};
use crate::board;
use crate::fita::Weapon;
use crate::ids::mesa as ids;
use crate::mesa::ahead::{Ahead, Arrival, BEHIND, GAVE_UP, HOLE_MS};
use crate::mesa::{
    self as m, Aside, Batch, CLOSED, Fed, Reply, Table, Transport, ally_intent, close_tick_intent,
    door_intent, floor_intent, hide_intent, intent_text, remove_intent, reposition_intent,
    show_intent, snap, unally_intent,
};
use crate::names::Tags;
use crate::num::fixed;
use crate::orders::{shift_hint, use_door};
use crate::pick::Hit;
use crate::things;
use crate::tick::Tool;
use crate::unread::{APART, MAYBE_IN, OLD_PAGE, Unread};
use crate::way;

mod act;
mod card;
mod carry;
mod end;
mod free;
mod gauge;
mod initiative;
mod menu;
mod notes;
mod own;
mod past;
mod petition;
mod place;
#[cfg(feature = "prova")]
pub mod proof;

use act::Acts;
use notes::Notes;
use place::Places;

pub use end::closed;

/// Quantos Ticks a fita mostra, do de agora em diante.
const FITA_TICKS: u32 = 12;

/// O próximo clique no tabuleiro, quando um botão o armou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Armed {
    Place,
    Reposition,
    Reveal,
    /// Abrir ou fechar como Mestre, com qualquer peça escolhida.
    Door,
    /// O objeto que espera o clique no chão.
    Object(things::Carry),
    /// Medir uma área: a régua a mostra, e nenhum clique manda nada.
    Area(Tool),
}

impl Armed {
    fn name(self) -> &'static str {
        match self {
            Self::Place => "por",
            Self::Reposition => "reposicionar",
            Self::Reveal => "revelar",
            Self::Door => "porta",
            Self::Object(_) => "objeto",
            Self::Area(tool) => tool.name(),
        }
    }
}

/// O que a tela mandou e ainda espera.
#[derive(Debug, Clone)]
struct Sent {
    /// A peça que já foi ao destino na tela (índice e onde estava), para voltar se vier a recusa.
    moved: Option<(usize, (i32, i32))>,
    /// O evento que ela pede para desfazer.
    undo: Option<u64>,
    /// O pedido põe uma peça.
    placing: bool,
    text: String,
}

/// O que o botão que mexe numa peça responde quando não há nenhuma escolhida.
const CHOOSE_FIRST: &str = "Antes, clique na peça no tabuleiro para escolhê-la.";

/// Uma linha do registro.
#[derive(Debug, Clone)]
struct Line {
    text: String,
    kind: LineKind,
    /// O que ela mostra ao abrir, um por linha.
    more: Vec<String>,
    /// Ela entra aberta: a que ela substitui estava.
    open: bool,
    /// Os eventos que ela conta (nenhum: não é de evento).
    seqs: Vec<u64>,
    /// O golpe numa porta que ela conta: a linha leva o botão que o desfaz.
    blow: Option<u64>,
}

impl Line {
    fn new(text: String, kind: LineKind) -> Self {
        Self {
            text,
            kind,
            more: Vec::new(),
            open: false,
            seqs: Vec::new(),
            blow: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Plain,
    /// A consequência do evento de antes.
    Because,
    /// O aviso só do Mestre: o esbarrão em peça anotada, o golpe, o barulho da porta e a peça no vão.
    Notice,
}

impl From<String> for Line {
    fn from(text: String) -> Self {
        Self::new(text, LineKind::Plain)
    }
}

/// A linha na página: o texto, ou, se ela abre, o resumo com o que vem dentro.
fn line_el(doc: &Document, l: &Line) -> Option<Element> {
    let text = |tag: &str, t: &str| {
        let el = doc.create_element(tag).ok()?;
        el.set_text_content(Some(t));
        Some(el)
    };
    if l.more.is_empty() {
        return text("span", &l.text);
    }
    let el = doc.create_element("details").ok()?;
    if l.open {
        el.set_attribute("open", "").ok()?;
    }
    let inside = l.more.iter().map(|t| text("div", t));
    for part in std::iter::once(text("summary", &l.text)).chain(inside) {
        let part = part?;
        el.append_child(&part).ok()?;
    }
    Some(el)
}

/// A linha pronta para a página, com a classe dela e o botão do golpe, que vai também para `blows`.
fn row_el(doc: &Document, l: &Line, blows: &mut Vec<(u64, Element)>) -> Option<Element> {
    let row = line_el(doc, l)?;
    let class = match l.kind {
        LineKind::Plain => "mesa-linha",
        LineKind::Because => "mesa-linha mesa-por-causa",
        LineKind::Notice => "mesa-linha mesa-linha-aviso",
    };
    row.set_attribute("class", class).ok()?;
    if let Some(seq) = l.blow
        && let Some(b) = undo_button(doc, seq)
    {
        row.append_child(&b).ok()?;
        blows.push((seq, b));
    }
    Some(row)
}

const UNDO_BLOW: &str = "mesa-desfaz-golpe";

/// O botão da linha de um golpe, que o desfaz.
fn undo_button(doc: &Document, seq: u64) -> Option<Element> {
    let b = doc.create_element("button").ok()?;
    b.set_attribute("type", "button").ok()?;
    b.set_attribute("class", UNDO_BLOW).ok()?;
    b.set_text_content(Some("Desfazer o golpe"));
    listen(b.as_ref(), "click", true, move |_: web_sys::Event| {
        with(|a| {
            // a linha pode ter ficado para trás entre o desenho e o clique
            if a.table.undoes(seq)
                && let Some(i) = a.table.undo_next()
            {
                a.send(i, None);
            }
        });
    });
    Some(b)
}

struct Mesa {
    stage: Stage,
    /// O número das peças de nome igual.
    tags: Tags,
    orders: Orders,
    log_el: Option<Element>,
    /// Os botões das linhas dos golpes, com o evento de cada um.
    blows: Vec<(u64, Element)>,
    past: past::Past,
    fita_el: Option<Element>,
    selected_el: Option<Element>,
    tick_el: Option<Element>,
    undo_el: Option<Element>,
    redo: Option<Element>,
    redo_el: Option<Element>,
    init_el: Option<Element>,
    table: Table,
    transport: Rc<dyn Transport>,
    /// Pede a conferência com o servidor quando uma resposta chega com buraco de número.
    on_gap: Option<Rc<dyn Fn()>>,
    armed: Option<Armed>,
    gauge: gauge::Gauge,
    waiting: Option<Sent>,
    /// As respostas que esperam um evento que a tela ainda não tem.
    ahead: Ahead,
    /// O combate está encerrado: nenhum gesto sai.
    closed: bool,
    /// As intenções mandadas e as respostas, em ordem (para a P2).
    sent: Vec<String>,
    replies: Vec<String>,
    /// Os ids dos pedidos, em ordem (para a P2).
    requests: Vec<String>,
    lines: Vec<Line>,
    /// Quantas linhas já estão na página.
    drawn: usize,
    /// As portas em destaque são as do botão sob o ponteiro ou com o foco, e saem com ele.
    hinted: bool,
    /// O botão sob o ponteiro, e o que tem o foco.
    over: Option<Next>,
    focus: Option<Next>,
    notes: Notes,
    acts: Acts,
    places: Places,
    /// O menu do que está sob o ponteiro ([`menu`]).
    menu: Option<MenuBox>,
    /// A caixa de números que uma linha do menu abre.
    form: Option<FormBox>,
    /// O pedido de encerrar ou reabrir está no ar.
    ending: bool,
    /// O cartão da peça ([`card`]).
    card: card::Reading,
    /// O dano que passa para a ficha ([`carry`]).
    carry: carry::Carry,
    /// O modo livre está ligado ([`free`]).
    free: bool,
    /// A leitura das peças postas pelo painel ([`own`]).
    own: own::Reading,
    /// Os pedidos dos jogadores ([`petition`]).
    asks: petition::Asks,
    /// Como se escolhe o caminho já foi dito.
    told: bool,
    /// O que só recarregar resolve já foi dito: nenhum gesto sai mais daqui.
    stuck: Option<&'static str>,
    /// O hash da última resposta não bateu com o estado da tela.
    out_of_step: bool,
}

/// O que um botão mandaria agora.
type Next = fn(&Table) -> Option<Intent>;

/// A peça que anda na tela assim que a intenção sai: o índice, de onde sai e aonde chega (em cm).
type Walked = (usize, (i32, i32), (i32, i32));

thread_local! {
    static MESA: RefCell<Option<Mesa>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Mesa) -> R) -> Option<R> {
    MESA.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

fn notice(doc: &Document, text: &str) {
    if let Some(e) = by_id(doc, ids::NOTICE) {
        e.set_text_content(Some(text));
        let _ = e.remove_attribute("hidden");
    }
}

/// As armas do livro, dos dados da página.
fn page_weapons(doc: &Document) -> Vec<Weapon> {
    let text = by_id(doc, ids::DATA)
        .and_then(|e| e.text_content())
        .unwrap_or_default();
    js_sys::JSON::parse(&text).map_or_else(|_| Vec::new(), |data| super::fita::weapons(&data))
}

/// Chegou a lista das criaturas, ou uma imagem.
fn picture_came(got: Came) {
    with(|a| match got {
        Came::List(list) => {
            a.stage.list_came(list);
            a.wear();
        }
        Came::Image(src, image) => a.stage.image_came(&src, image),
    });
}

/// As linhas do registro sobre o encerramento.
const REOPENED: &str = "O combate foi reaberto.";
/// O aviso do combate de verdade.
const REAL_NOTE: &str = "Combate da mesa. Cada ação vai para o servidor e fica gravada; a tela só muda com a resposta, e as mudanças feitas em outra tela chegam sozinhas.";

fn mode_note(doc: &Document, text: &str) {
    if let Some(e) = by_id(doc, ids::MODE_NOTE) {
        e.set_text_content(Some(text));
        let _ = e.remove_attribute("hidden");
    }
}

/// O aviso da página (o que impede de abrir): a frase dada, à vista.
pub fn show_notice(text: &str) {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        notice(&doc, text);
    }
}

/// A mesa mandou o que esta página não conhece: o aviso, com o botão de recarregar.
pub fn old_page() {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        super::tell_reload(&doc, ids::NOTICE, OLD_PAGE);
    }
}

/// O estado refeito na abertura não é o que o servidor guardou: o aviso, com o botão de recarregar.
pub fn apart() {
    if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
        super::tell_reload(&doc, ids::NOTICE, APART);
    }
}

/// Abre a tela com o combate que o servidor deu e o transporte da rede (a rota `mesa/combate/?id=`).
/// `on_gap`: chamado quando a resposta de um pedido não casa com o estado da tela (faltam eventos no meio, porque
/// o que o Mestre faz fora da vista dos jogadores não gera aviso no canal): quem o dá confere a tela com o servidor
/// na hora, sem esperar o pulso.
pub fn open_real(table: Table, transport: Rc<dyn Transport>, on_gap: Rc<dyn Fn()>) {
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    mode_note(&doc, REAL_NOTE);
    open(&win, &doc, table, transport, Some(on_gap));
}

/// De onde se pedem os eventos: depois do último que a tela conhece, ou de antes do esbarrão cujo aviso ela não leu.
/// Nada enquanto a tela não abriu.
pub fn known_seq() -> Option<u64> {
    with(|a| a.notes.book.since(a.table.seq()))
}

/// Entrega à tela os eventos do combate que chegaram de fora (o canal, o pulso, a volta de uma queda): um texto por
/// evento, e os avisos deles. Não entram os que a tela já tem.
pub fn feed(batch: &Batch) -> Fed {
    with(|a| a.on_remote(batch)).unwrap_or(Fed::Failed)
}

/// A conferência acabou: o buraco que ela não fechou não segura mais os gestos.
pub fn checked() {
    with(|a| {
        if a.ahead.give_up() {
            a.let_go();
        }
    });
}

/// O aviso discreto do canal ("sem tempo real"): o texto dado, ou nada para esconder.
pub fn net_note(text: Option<&str>) {
    let Some(e) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| by_id(&d, ids::NET_NOTE))
    else {
        return;
    };
    match text {
        Some(t) => {
            e.set_text_content(Some(t));
            let _ = e.remove_attribute("hidden");
        }
        None => {
            e.set_text_content(None);
            let _ = e.set_attribute("hidden", "");
        }
    }
}

/// Uma linha no registro da tela (o que não é evento do combate: a conexão que caiu e voltou).
pub fn log_line(text: &str) {
    with(|a| {
        a.say(text.to_owned());
        a.refresh_panels();
    });
}

fn open(
    win: &Window,
    doc: &Document,
    table: Table,
    transport: Rc<dyn Transport>,
    on_gap: Option<Rc<dyn Fn()>>,
) {
    let Some(canvas) = by_id(doc, ids::CANVAS).and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
    else {
        return;
    };
    let weapons = page_weapons(doc);
    let mut tags = Tags::default();
    let (scene, piece_ids) = m::scene_of(&table, &[], &mut tags);
    let stage = Stage::new(
        win,
        canvas.clone(),
        &StageIds {
            labels: &ids::LABELS,
            ruler: ids::RULER,
            error: ids::ERROR,
        },
        (scene, piece_ids),
    );
    let log_el = by_id(doc, ids::LOG);
    let app = Mesa {
        past: past::Past::new(doc, log_el.as_ref(), table.seq()),
        orders: Orders::new(&stage, |act| {
            with(|a| match act {
                Act::Stop(id) => a.stop(id),
                Act::Left(to) => a.stage.left_button(to),
                Act::Focus => a.stage.request(),
            });
        }),
        stage,
        tags,
        log_el,
        blows: Vec::new(),
        fita_el: by_id(doc, ids::FITA),
        selected_el: by_id(doc, ids::SELECTED),
        tick_el: by_id(doc, ids::TICK_N),
        undo_el: by_id(doc, ids::UNDO_PREVIEW),
        redo: by_id(doc, ids::REDO),
        redo_el: by_id(doc, ids::REDO_PREVIEW),
        init_el: by_id(doc, ids::INITIATIVE_LIST),
        table,
        transport,
        on_gap,
        armed: None,
        gauge: gauge::Gauge::default(),
        waiting: None,
        ahead: Ahead::default(),
        closed: false,
        sent: Vec::new(),
        replies: Vec::new(),
        requests: Vec::new(),
        lines: Vec::new(),
        drawn: 0,
        hinted: false,
        over: None,
        focus: None,
        notes: Notes::new(doc),
        acts: Acts::new(weapons),
        places: Places::default(),
        menu: MenuBox::mount(&canvas, |act| {
            with(|a| a.menu_act(act));
        }),
        form: FormBox::mount(&canvas, |sends| {
            with(|a| a.form_act(sends));
        }),
        ending: false,
        card: card::Reading::default(),
        carry: carry::Carry::default(),
        free: false,
        own: own::Reading::default(),
        asks: petition::Asks::new(doc),
        told: false,
        stuck: None,
        out_of_step: false,
    };
    MESA.with(|a| *a.borrow_mut() = Some(app));
    on_frame(|ts| {
        with(|a| a.frame(ts));
    });
    wire(doc, &canvas);
    super::keep_pinch(&canvas);
    super::full::mount(doc, ids::STAGE);
    super::drawer::mount(doc);
    expose(win);
    with(|a| {
        a.stage.read_size();
        a.refresh_panels();
        a.read_notes();
        a.ask(Aside::Players);
        a.ask(Aside::Own);
        a.read_petitions();
        if let Some(saved) = a.camera_box().and_then(|(b, k)| b.get_item(&k).ok()?) {
            a.stage.look_from(&saved);
        }
        a.stage.request();
    });
    if let Some(e) = by_id(doc, ids::NOTICE) {
        let _ = e.set_attribute("hidden", "");
    }
    if let Some(e) = by_id(doc, ids::STAGE) {
        let _ = e.set_attribute("data-pronto", "");
    }
}

fn click(doc: &Document, id: &str, f: impl Fn(&mut Mesa) + 'static) {
    if let Some(btn) = by_id(doc, id) {
        let t: &web_sys::EventTarget = btn.as_ref();
        listen(t, "click", true, move |_: web_sys::Event| {
            with(|a| f(a));
        });
    }
}

fn wire(doc: &Document, canvas: &HtmlCanvasElement) {
    let target: &web_sys::EventTarget = canvas.as_ref();
    listen(target, "pointerdown", true, |e: PointerEvent| {
        // o que tinha o foco na barra o perde: as teclas passam a ser do tabuleiro
        if let Some(f) = web_sys::window()
            .and_then(|w| w.document()?.active_element())
            .and_then(|f| f.dyn_into::<HtmlElement>().ok())
        {
            let _ = f.blur();
        }
        with(|a| a.pointer_down(&e));
        long_press(&e, |id, at| {
            with(|a| a.long_press(id, at));
        });
    });
    listen(target, "pointermove", true, |e: PointerEvent| {
        with(|a| a.pointer_move(&e));
    });
    listen(target, "pointerup", true, |e: PointerEvent| {
        with(|a| a.pointer_up(&e));
    });
    listen(target, "pointercancel", true, |_: PointerEvent| {
        with(|a| a.stage.drop_drag());
    });
    // o navegador tirou o ponteiro do tabuleiro no meio do arrasto
    listen(target, "lostpointercapture", true, |_: PointerEvent| {
        with(|a| a.stage.let_go_stop());
    });
    listen(target, "pointerleave", true, |e: PointerEvent| {
        with(|a| {
            if !a.menu_open() {
                a.stage.pointer_left(&e);
            }
        });
    });
    listen(target, "wheel", false, |e: WheelEvent| {
        e.prevent_default();
        with(|a| {
            a.stage.zoom(&e);
            a.keep_camera();
        });
    });
    listen(target, "keydown", false, |e: web_sys::KeyboardEvent| {
        with(|a| a.key(&e));
    });
    listen(target, "contextmenu", false, |e: web_sys::Event| {
        e.prevent_default()
    });
    if let Some(win) = web_sys::window() {
        let t: &web_sys::EventTarget = win.as_ref();
        listen(t, "keydown", true, |e: web_sys::KeyboardEvent| {
            if e.key() == "Escape" && !typing(&e) && with(|a| a.cancel()) == Some(false) {
                super::full::escape();
            }
        });
        for (name, on) in [("keydown", true), ("keyup", false)] {
            listen(t, name, true, move |e: web_sys::KeyboardEvent| {
                if e.key() == "Shift" {
                    with(|a| a.turn_shift(on));
                }
            });
        }
    }
    let ro = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {
        with(|a| {
            a.stage.refit();
        });
    });
    super::on_fonts(canvas, || {
        with(|a| a.stage.refit());
    });
    if let Ok(obs) = ResizeObserver::new(ro.as_ref().unchecked_ref()) {
        obs.observe(canvas);
    }
    ro.forget();
    place::wire(doc);
    click(doc, ids::FREE_MODE, Mesa::toggle_free);
    click(doc, ids::REPOSITION, |a| {
        if a.chosen_or_say().is_some() || a.armed == Some(Armed::Reposition) {
            a.toggle_arm(Armed::Reposition);
        }
    });
    click(doc, ids::REVEAL, |a| a.toggle_arm(Armed::Reveal));
    click(doc, ids::MASTER_DOOR, |a| a.toggle_arm(Armed::Door));
    gauge::wire(doc);
    super::trace::wire(doc, ids::WAY, |act| {
        with(|a| a.trace(act));
    });
    click(doc, ids::RELEASE, |a| {
        a.stage.set_tracing(false);
        a.stage.set_jumping(false);
        a.stage.set_up(None, None, a.table.map());
        a.stage.way().clear();
        a.cancel();
    });
    click(doc, ids::REMOVE, |a| {
        if let Some(id) = a.chosen_or_say() {
            a.send(remove_intent(id), None);
        }
    });
    click(doc, ids::HIDE, |a| {
        if let Some(id) = a.chosen_or_say() {
            let mark = a.checked(ids::MARK);
            a.send(hide_intent(id, mark), None);
        }
    });
    click(doc, ids::SHOW, |a| {
        if let Some(id) = a.chosen_or_say() {
            a.send(show_intent(id), None);
        }
    });
    click(doc, ids::ALLY, |a| {
        if let Some(id) = a.chosen_or_say() {
            let shows = a.checked(ids::ALLY_INTENTS);
            a.send(ally_intent(id, shows), None);
        }
    });
    click(doc, ids::UNALLY, |a| {
        if let Some(id) = a.chosen_or_say() {
            a.send(unally_intent(id), None);
        }
    });
    notes::wire(doc);
    own::wire(doc);
    petition::wire(doc);
    act::wire(doc);
    end::wire(doc);
    card::wire(doc);
    carry::wire(doc);
    click(doc, ids::PLAYER_LINK, |a| a.copy_player_link());
    click(doc, ids::TICK, |a| {
        a.send(close_tick_intent(), None);
    });
    // o que o botão vai desfazer ou refazer fala de uma porta: ela se destaca enquanto o ponteiro ou o foco está nele
    let buttons: [(&str, Next); 2] = [(ids::UNDO, Table::undo_next), (ids::REDO, Table::redo_next)];
    for (id, next) in buttons {
        for (event, focus, on) in [
            ("pointerenter", false, true),
            ("focus", true, true),
            ("pointerleave", false, false),
            ("blur", true, false),
        ] {
            if let Some(b) = by_id(doc, id) {
                listen(b.as_ref(), event, true, move |_: web_sys::Event| {
                    with(|a| {
                        let place = if focus { &mut a.focus } else { &mut a.over };
                        *place = on.then_some(next);
                        if on || a.hinted {
                            a.hint();
                        }
                    });
                });
            }
        }
    }
    click(doc, ids::UNDO, |a| {
        if let Some(i) = a.table.undo_next() {
            a.send(i, None);
        }
    });
    click(doc, ids::REDO, |a| {
        if let Some(i) = a.table.redo_next() {
            a.send(i, None);
        }
    });
    initiative::wire(doc);
}

/// `window.centelhaMesa`.
fn expose(win: &Window) {
    let obj = Object::new();
    let set = |name: &str, v: &JsValue| {
        let _ = Reflect::set(&obj, &JsValue::from_str(name), v);
    };
    let estado = Closure::<dyn Fn() -> String>::new(|| with(|a| a.state()).unwrap_or_default());
    set("estado", estado.as_ref());
    estado.forget();
    let tela = Closure::<dyn Fn(i32, i32) -> String>::new(|x: i32, y: i32| {
        with(|a| a.stage.screen_json(a.stage.scene.foot((x, y)))).unwrap_or_default()
    });
    set("tela", tela.as_ref());
    tela.forget();
    let peca = Closure::<dyn Fn(u32) -> String>::new(|id: u32| {
        with(|a| {
            a.stage
                .index_of(id)
                .and_then(|i| a.stage.scene.pieces.get(i))
                .map_or_else(
                    || "null".to_owned(),
                    |p| a.stage.screen_json(a.stage.middle_of(p)),
                )
        })
        .unwrap_or_default()
    });
    set("peca", peca.as_ref());
    peca.forget();
    let muro = Closure::<dyn Fn(u32) -> String>::new(|i: u32| {
        with(|a| a.stage.wall_json(i as usize)).unwrap_or_default()
    });
    set("muro", muro.as_ref());
    muro.forget();
    // a intenção dada, pelo mesmo caminho dos gestos (o transporte, a resposta, o registro)
    let mandar = Closure::<dyn Fn(String) -> bool>::new(|text: String| {
        with(|a| a.send_text(text, None)).unwrap_or(false)
    });
    set("mandar", mandar.as_ref());
    mandar.forget();
    let _ = Reflect::set(win, &JsValue::from_str("centelhaMesa"), &obj);
}

impl Mesa {
    fn set_closed(&mut self, closed: bool) {
        if self.closed == closed {
            return;
        }
        self.closed = closed;
        self.close_menu();
        if let Some(f) = &mut self.form {
            f.close();
        }
        if let Some(doc) = self.stage.win.document() {
            if let Some(e) = by_id(&doc, ids::CLOSED) {
                let _ = e.toggle_attribute_with_force("hidden", !closed);
            }
            end::relabel(&doc, closed, None);
        }
        self.say(if closed { CLOSED } else { REOPENED }.to_owned());
        if !closed {
            self.shut_carry();
        }
        self.notes.reopened();
        self.refresh_panels();
        self.refresh_petitions();
        // encerrar cancela os abertos
        self.read_petitions();
        self.stage.request();
    }

    fn input(&self, id: &str) -> Option<HtmlInputElement> {
        self.stage
            .win
            .document()
            .and_then(|d| by_id(&d, id))
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
    }

    fn checked(&self, id: &str) -> bool {
        self.input(id).is_some_and(|i| i.checked())
    }

    fn select(&mut self, piece: Option<usize>) {
        if self.stage.scene.selected != piece {
            self.notes.leave();
            self.stage.scene.selected = piece;
            self.stage.dirty_inst = true;
            self.stage.route_dirty = true;
            if piece.is_some()
                && !self.closed
                && !self.free
                && !std::mem::replace(&mut self.told, true)
            {
                self.say(way::HOW.to_owned());
            }
            self.refresh_panels();
            self.read_open_note();
            self.read_own_again();
            self.stage.request();
        }
    }

    fn say(&mut self, text: String) {
        self.lines.push(text.into());
    }

    /// A peça escolhida, para o botão que mexe nela. Sem nenhuma, a tela diz o que falta, uma vez só.
    fn chosen_or_say(&mut self) -> Option<u32> {
        let id = self.stage.selected_id();
        if id.is_none() && self.lines.last().is_none_or(|l| l.text != CHOOSE_FIRST) {
            self.say(CHOOSE_FIRST.to_owned());
            self.refresh_panels();
        }
        id
    }

    fn toggle_arm(&mut self, what: Armed) {
        let next = (self.armed != Some(what)).then_some(what);
        self.arm(next);
    }

    fn arm(&mut self, what: Option<Armed>) {
        self.armed = what;
        self.stage.free_aim = matches!(what, Some(Armed::Place | Armed::Area(_)));
        self.stage.way().clear();
        self.show_places();
        // o painel conta os pontos
        self.refresh_panels();
        if let Some(doc) = self.stage.win.document() {
            let tools = ids::TOOLS.into_iter().zip(gauge::TOOLS.map(Armed::Area));
            let buttons = [
                (ids::REPOSITION, Armed::Reposition),
                (ids::REVEAL, Armed::Reveal),
                (ids::MASTER_DOOR, Armed::Door),
            ];
            for (id, a) in buttons.into_iter().chain(tools) {
                if let Some(b) = by_id(&doc, id) {
                    let on = if what == Some(a) { "true" } else { "false" };
                    let _ = b.set_attribute("aria-pressed", on);
                }
            }
        }
        self.stage.route_dirty = true;
        self.stage.request();
    }

    fn frame(&mut self, ts: f64) {
        if !self.stage.begin(ts) {
            return;
        }
        self.find_climb();
        self.look_under();
        let again = self.stage.route_dirty;
        self.refresh_route();
        self.refresh_gauge(again);
        // com a área no chão, o anel diz a faixa de cada uma, e não a marca do aviso
        let bands = if self.gauge.aim.tool.is_some() {
            self.gauge.aim.bands(self.stage.ids.len())
        } else {
            self.notes.bands(&self.stage.ids)
        };
        self.stage.draw(&bands);
        self.place_marks();
        self.place_petitions();
        self.orders.place(&self.stage);
        self.stage.ask_pictures(picture_came);
        self.stage.told_hunt();
    }

    /// O caminho até o ponteiro (a busca da régua) e a prévia do motor para o clique ali.
    fn refresh_route(&mut self) {
        if !self.stage.route_dirty || self.stage.moving() {
            return;
        }
        self.stage.route_dirty = false;
        let ground = (self.table.board(), self.table.map());
        let asks = self.armed.is_none() && !self.free && !self.closed;
        if let Some(told) = self.stage.climb_preview(ground).filter(|_| asks) {
            self.stage.route = None;
            self.stage.base = None;
            self.stage.preview = Some(told);
            self.stage.show_route(self.table.map());
            return;
        }
        let walks = self.armed.is_none() && !self.free;
        let piece = self.stage.scene.selected.filter(|_| walks);
        self.stage.find_route(piece);
        self.stage.base = None;
        let loose = self.free_piece().zip(self.stage.goal);
        let fresh = self.stage.way().path().is_empty();
        let told = self.stage.stop_told.take();
        self.stage.preview = match (self.armed, self.stage.goal) {
            _ if told.is_some() => told,
            _ if let Some((id, at)) = loose => self.free_trial(id, at),
            (Some(Armed::Area(_)), _) => None,
            (Some(Armed::Place), Some(g)) => self.trial(g),
            (Some(Armed::Reposition), Some(g)) => {
                self.stage.selected_id().zip(snap(g)).map(|(id, to)| {
                    self.table
                        .preview_text(&self.table.preview(&reposition_intent(id, to)))
                })
            }
            (Some(Armed::Object(carry)), Some(g)) => {
                things::carried(self.table.board(), self.table.map(), carry, g)
                    .map(|i| self.table.tell(&i, None))
                    .map(|(why, fits)| (if fits { carry.go().to_owned() } else { why }, fits))
            }
            _ => match (&self.stage.route, self.stage.selected_id()) {
                (Some(route), Some(_)) if self.stage.passing() => Some(way::tell(route)),
                (route, Some(id)) if self.stage.jumping() && self.stage.goal.is_some() => {
                    let route = route.as_ref();
                    let intent = crate::combat::jump_intent(self.table.board(), id, route);
                    Some(match intent.map(|i| self.table.preview(&i)) {
                        Ok(Ok(_)) => (crate::combat::jump_text(route), true),
                        Ok(Err(why)) => (crate::combat::capital(&why.to_string()), false),
                        Err(why) => (why.to_owned(), false),
                    })
                }
                (Some(route), Some(id)) => floor_intent(&self.table, id, &route.points, false)
                    .map(|i| self.table.tell_walk(&i, route)),
                // a porta ou a janela sob o ponteiro
                _ => self
                    .stage
                    .wall
                    .filter(|&w| self.table.board().doors().get(w).is_some())
                    .map(|w| {
                        let intent = self.door(w, fresh && self.stage.shift);
                        let (mut text, fits) = self.table.tell(&intent, None);
                        if fits && fresh {
                            text.push_str(shift_hint(&intent));
                        }
                        (text, fits)
                    }),
            },
        };
        self.stage.show_route(self.table.map());
    }

    /// Manda a intenção. `moved`: a peça que vai ao destino na tela assim que a intenção sai (e volta se vier a
    /// recusa). Diz se saiu.
    fn send(&mut self, intent: Intent, moved: Option<Walked>) -> bool {
        intent_text(&intent).is_some_and(|text| self.send_text(text, moved))
    }

    fn send_text(&mut self, text: String, moved: Option<Walked>) -> bool {
        self.launch(text, moved, false)
    }

    /// Por que nenhum gesto sai agora. Um por vez: o próximo espera a resposta, e as peças pararem.
    fn held(&self) -> Option<&'static str> {
        let busy = self.waiting.is_some() || self.stage.moving();
        m::held(self.stuck, self.closed, busy).or(self.ahead.open().then_some(BEHIND))
    }

    /// Manda o texto: a intenção, ou, com `placing`, o pedido de pôr uma peça.
    fn launch(&mut self, text: String, moved: Option<Walked>, placing: bool) -> bool {
        if let Some(why) = self.held() {
            self.say(why.to_owned());
            self.refresh_panels();
            return false;
        }
        let id = request_id(&self.stage.win);
        self.requests.push(id.clone());
        self.sent.push(text.clone());
        self.waiting = Some(Sent {
            moved: moved.map(|(i, from, _)| (i, from)),
            undo: m::undo_target(&text),
            placing,
            text: text.clone(),
        });
        self.mark(Vec::new());
        self.show_doors_told(Vec::new());
        // a peça só vai ao destino com a intenção já saída: barrada aqui, ela fica onde o motor a tem
        if let Some((i, _, to)) = moved {
            self.stage.put(i, to);
        }
        self.refresh_panels();
        let pending = if placing {
            self.transport.place(text, id)
        } else {
            let tick = m::tick_to_close(&text, self.table.board());
            self.transport.send(text, id, tick)
        };
        spawn_local(async move {
            let res = pending.await;
            with(|a| a.on_reply(res));
        });
        true
    }

    fn on_reply(&mut self, res: Result<String, String>) {
        let Some(sent) = self.waiting.take() else {
            return;
        };
        let life = self.life_asked();
        let mut placed = None;
        let mut failed = sent.placing.then(String::new);
        let reply = res.map_err(Unread::Why).and_then(|t| {
            placed = sent.placing.then(|| m::place::read_placed(&t)).flatten();
            self.replies.push(t.clone());
            m::read_reply(&t)
        });
        match reply {
            Ok(Reply::Events {
                events,
                hash,
                notices,
                ..
            }) => {
                self.replied(Arrival {
                    events,
                    hash: Some(hash),
                    notices,
                });
                if failed.take().is_some() {
                    self.placed(placed);
                }
            }
            Ok(Reply::Refused { code, phrase }) => {
                if let Some(why) = &mut failed {
                    why.clone_from(&code);
                }
                self.acts.sent = None;
                // a peça volta para onde estava
                if let Some((i, from)) = sent.moved {
                    self.stage.put(i, from);
                }
                match sent.undo.filter(|_| code == m::NOT_LAST) {
                    Some(seq) => {
                        self.say(self.table.not_last_line(seq));
                        // a mesa pode ter um evento que a tela ainda não tem
                        if let Some(on_gap) = self.on_gap.clone() {
                            on_gap();
                        }
                    }
                    None if code == m::TICK_GONE => {
                        self.say(phrase);
                        self.ask_missing();
                    }
                    None => {
                        let line = self.table.refused(&sent.text, &phrase);
                        self.life_refused(life, &line);
                        self.say(line);
                        // o dono escolhido já saiu da mesa: a lista de jogadores estava velha
                        if code == m::OWNER_GONE {
                            self.ask(Aside::Players);
                        }
                    }
                }
            }
            Err(e) => {
                if let Some((i, from)) = sent.moved {
                    self.stage.put(i, from);
                }
                match e {
                    // a mesa respondeu, e pode ter gravado: quem não entende é a tela
                    Unread::Old => {
                        self.old_page();
                        self.say(MAYBE_IN.to_owned());
                    }
                    Unread::Why(e) => {
                        let line = format!("Sem resposta da mesa: {e}.");
                        self.life_refused(life, &line);
                        self.say(line);
                    }
                }
            }
        }
        if let Some(code) = failed {
            self.not_placed(&code);
        }
        self.stage.route_dirty = true;
        self.refresh_panels();
        self.stage.request();
    }

    /// Pede a conferência com o servidor.
    fn ask_missing(&self) {
        if let Some(on_gap) = self.on_gap.clone() {
            on_gap();
        }
    }

    /// Os eventos da resposta entram, ou esperam os que faltam antes deles.
    fn replied(&mut self, came: Arrival) {
        if self.on_gap.is_none() || !came.leaves_hole(self.table.seq()) {
            if self.arrived(came).is_none() {
                self.ask_missing();
            }
            return;
        }
        let fresh_hole = !self.ahead.open();
        if !self.ahead.keep(came) {
            self.let_go();
        } else if fresh_hole {
            self.expect(self.ahead.hole());
        }
        self.ask_missing();
    }

    /// O que chegou entra, com o guardado que o segue.
    fn arrived(&mut self, came: Arrival) -> Option<usize> {
        let all = self.ahead.join(self.table.seq(), came);
        let done = self.apply_events(all.events, all.hash.as_deref(), all.notices);
        // outro buraco mais adiante: a conferência dá mais uma volta
        if done.is_some_and(|n| n > 0) && self.ahead.open() {
            self.ask_missing();
        }
        done
    }

    /// O prazo do buraco: passou dele, a tela pede à mesa tudo o que vem depois do último evento dela.
    fn expect(&self, hole: u32) {
        let late = Closure::once_into_js(move || {
            with(|a| {
                if a.ahead.expire(hole) {
                    a.let_go();
                    a.ask_missing();
                }
            });
        });
        let _ = self
            .stage
            .win
            .set_timeout_with_callback_and_timeout_and_arguments_0(
                late.unchecked_ref(),
                HOLE_MS.cast_signed(),
            );
    }

    /// O buraco não fechou: os gestos voltam a sair, e a cena fica no que a tela sabe.
    fn let_go(&mut self) {
        let pieces = self.stage.scene.pieces.iter().map(|p| p.cm);
        let before: Vec<_> = self.stage.ids.iter().copied().zip(pieces).collect();
        self.rebuild(&before, &[]);
        self.say(GAVE_UP.to_owned());
        self.refresh_panels();
        self.stage.request();
    }

    /// Os eventos de uma resposta (com o hash dela) ou de fora: entram os que a tela ainda não tem, cada um com a
    /// linha no registro (e o aviso, se a peça em que alguém esbarrou tem anotação), e a cena anda pelo caminho
    /// deles. Diz quantos entraram, ou nada se não casam.
    fn apply_events(
        &mut self,
        events: Vec<Event>,
        hash: Option<&str>,
        notices: Option<Vec<m::Notice>>,
    ) -> Option<usize> {
        let before: Vec<(u32, (i32, i32))> = self
            .stage
            .ids
            .iter()
            .zip(&self.stage.scene.pieces)
            .map(|(&id, p)| (id, p.cm))
            .collect();
        let last = events.last().map(|e| e.seq);
        match self.table.take_fresh(events.clone()) {
            Ok(fresh) => {
                if let Some(m) = self.menu.as_mut().filter(|_| !fresh.is_empty()) {
                    m.outdate();
                }
                self.notes.book.happened(&fresh);
                if self.table.own_changed(&fresh) {
                    self.ask(Aside::Own);
                }
                let mut notices = self.notes.book.notices(&events, notices);
                let mut marks = Vec::new();
                // o hash da resposta vale para o estado dela: só se compara quando a tela está nele
                if let Some(h) = hash
                    && last == Some(self.table.seq())
                {
                    self.out_of_step = self.table.hash_text() != h;
                }
                self.log_rows(&fresh, &mut notices, &mut marks);
                // os de esbarrões que a tela já tinha: a leitura dos avisos deles falhou antes
                for n in &notices {
                    self.notice(n, &mut marks);
                }
                // depois das consequências: o "por causa disso" delas fala do Tick
                let mut doors = Vec::new();
                for e in &fresh {
                    let going = self.table.going_told(e);
                    self.lines.extend(going.into_iter().map(Line::from));
                    let fell = self.table.fall_lines(&e.kind);
                    self.lines.extend(fell.into_iter().map(Line::from));
                    let lines = self.table.door_lines(&e.kind);
                    self.lines.extend(lines.into_iter().map(Line::from));
                    for text in self.table.held_lines(e.seq) {
                        self.lines.push(Line::new(text, LineKind::Notice));
                    }
                    // a porta que o próprio clique abriu ou fechou já estava destacada sob o ponteiro
                    if hash.is_none()
                        || !matches!(
                            e.kind,
                            EventKind::Door { .. }
                                | EventKind::DoorAdjusted { .. }
                                | EventKind::DoorStruck { .. }
                        )
                    {
                        doors.extend(self.table.doors_told(e.seq));
                    }
                    let loose = self.table.loose_notice(&e.kind);
                    for (text, piece) in self.table.door_notices(&e.kind).into_iter().chain(loose) {
                        self.lines.push(Line::new(text, LineKind::Notice));
                        if !marks.contains(&piece) {
                            marks.push(piece);
                        }
                    }
                }
                // o golpe é do Tick que começou agora
                let closed = |e: &Event| matches!(e.kind, EventKind::TickClosed { .. });
                if fresh.iter().any(closed)
                    && let Some(text) = self.table.strike_line()
                {
                    self.lines.push(Line::new(text, LineKind::Notice));
                }
                if self.out_of_step {
                    self.stick(APART);
                }
                self.rebuild(
                    &before,
                    &fresh.iter().map(|e| e.kind.clone()).collect::<Vec<_>>(),
                );
                if !marks.is_empty() {
                    self.mark(marks);
                }
                if !doors.is_empty() {
                    self.show_doors_told(doors);
                }
                Some(fresh.len())
            }
            Err(e) => {
                self.say(format!("A tela não aplicou a resposta: {e}."));
                // nada entrou no estado: a cena volta ao que o Board tem, sem animar o que não aconteceu
                self.rebuild(&before, &[]);
                None
            }
        }
    }

    /// Destaca as portas do botão sob o ponteiro ou, sem ele, do que tem o foco. Sem nenhum, o destaque sai.
    fn hint(&mut self) {
        let next = self.over.or(self.focus);
        let ask = next.and_then(|f| f(&self.table));
        let doors = ask.map(|i| self.table.doors_of(&i));
        self.show_doors_told(doors.unwrap_or_default());
        self.hinted = next.is_some();
    }

    /// Destaca no mapa as portas de que o registro ou o botão fala, no lugar das de antes.
    fn show_doors_told(&mut self, doors: Vec<usize>) {
        self.hinted = false;
        if self.stage.told != doors {
            self.stage.told = doors;
            self.stage.request();
        }
    }

    /// As linhas dos eventos novos, cada uma com os avisos dela logo depois.
    fn log_rows(&mut self, fresh: &[Event], notices: &mut Vec<m::Notice>, marks: &mut Vec<u32>) {
        for row in self.table.rows(fresh) {
            let note = m::omitted_note(&self.table, &self.notes.book, &row);
            let mut text = row.text + note.unwrap_or_default();
            let e = fresh.iter().find(|e| row.seqs.first() == Some(&e.seq));
            let sent = self.acts.sent.as_ref();
            if let Some((said, seq)) =
                e.and_then(|e| Some((m::declared_line(&self.table, e, sent?)?, e.seq)))
            {
                text = said;
                if let Some(sent) = self.acts.sent.take() {
                    self.table.declared_with(seq, &sent);
                }
            }
            let blow = fresh
                .iter()
                .find(|e| {
                    let blow = EventKind::is_blow_on_things;
                    row.seqs.contains(&e.seq) && blow(&e.kind)
                })
                .map(|e| e.seq);
            let kind = if blow.is_some() {
                LineKind::Notice
            } else if row.because {
                LineKind::Because
            } else {
                LineKind::Plain
            };
            let open = self.take_line(&row.joins);
            self.lines.push(Line {
                text,
                kind,
                more: row.more,
                open,
                seqs: row.seqs.clone(),
                blow,
            });
            while let Some(i) = notices.iter().position(|n| row.seqs.contains(&n.seq)) {
                let n = notices.remove(i);
                self.notice(&n, marks);
            }
        }
    }

    /// Tira do registro a linha dos eventos `seqs`, que outra substitui. Diz se ela estava aberta.
    fn take_line(&mut self, seqs: &[u64]) -> bool {
        if seqs.is_empty() {
            return false;
        }
        let Some(i) = self.lines.iter().rposition(|l| l.seqs == seqs) else {
            return self.past.take(seqs);
        };
        let was = self.lines.remove(i);
        if i >= self.drawn {
            return was.open;
        }
        // as linhas já desenhadas são os filhos do registro, na mesma ordem, depois do lugar das de antes
        self.drawn -= 1;
        let nth = i + 1 + usize::from(self.past.placed());
        let nth = format!(":scope > :nth-child({nth})");
        let old = |el: &Element| el.query_selector(&nth).ok().flatten();
        let Some(el) = self.log_el.as_ref().and_then(old) else {
            return false;
        };
        el.remove();
        el.has_attribute("open")
    }

    fn old_page(&mut self) {
        self.stick(OLD_PAGE);
    }

    /// O que só recarregar resolve: o aviso preso à janela, a mesma frase no registro, uma vez, e nenhum gesto mais.
    fn stick(&mut self, why: &'static str) {
        if self.stuck.is_some() {
            return;
        }
        self.stuck = Some(why);
        if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
            super::tell_reload(&doc, ids::NOTICE, why);
        }
        self.say(why.to_owned());
    }

    /// Os eventos que chegaram de fora (o canal, o pulso): só com a tela livre.
    fn on_remote(&mut self, batch: &Batch) -> Fed {
        if self.waiting.is_some() || self.stage.moving() {
            return Fed::Busy;
        }
        let events = match m::read_events(&batch.events) {
            Ok(v) => v,
            Err(Unread::Old) => {
                self.old_page();
                self.refresh_panels();
                return Fed::Old;
            }
            Err(Unread::Why(e)) => {
                self.say(format!("A tela não abriu o que veio da mesa: {e}."));
                self.refresh_panels();
                return Fed::Failed;
            }
        };
        let done = self.arrived(Arrival {
            events,
            hash: None,
            notices: batch.notices.clone(),
        });
        self.stage.route_dirty = true;
        self.refresh_panels();
        self.stage.request();
        done.map_or(Fed::Failed, Fed::Applied)
    }

    /// Refaz a cena pelo estado novo, mantendo a escolha e a câmera; quem andou (o Tick, a peça movida) anda na
    /// tela pelo caminho do evento.
    fn rebuild(&mut self, before: &[(u32, (i32, i32))], kinds: &[EventKind]) {
        let chosen = self.stage.selected_id();
        let (mut scene, ids) = m::scene_of(&self.table, &[], &mut self.tags);
        scene.selected = chosen.and_then(|id| ids.iter().position(|&n| n == id));
        let doors_changed = kinds.iter().any(m::doors_changed);
        // as peças que andam começam de onde estavam
        let mut walks = Vec::new();
        for k in kinds {
            match k {
                EventKind::Moved { piece, path, .. } => {
                    if let Some(i) = ids.iter().position(|n| n == piece) {
                        walks.push(Walk {
                            piece: i,
                            via: path.iter().map(|p| (p.x(), p.y())).collect(),
                            at: Vec::new(),
                        });
                    }
                }
                EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => {
                    let cm = |p: &Point| (p.x(), p.y());
                    let moved: Vec<_> = match k {
                        EventKind::TickClosed { positions, .. } => {
                            positions.iter().map(|(n, p)| (*n, cm(p))).collect()
                        }
                        EventKind::Completed { piece, to, .. } => {
                            to.iter().map(|p| (*piece, cm(p))).collect()
                        }
                        _ => Vec::new(),
                    };
                    let paths: Vec<_> = more
                        .paths
                        .iter()
                        .map(|(n, path)| (*n, path.iter().map(|(p, t)| (cm(p), *t)).collect()))
                        .collect();
                    for (id, via, at) in crate::tick::tick_walks(before, &moved, &paths) {
                        if let Some(piece) = ids.iter().position(|&n| n == id) {
                            walks.push(Walk { piece, via, at });
                        }
                    }
                }
                _ => {}
            }
        }
        self.stage.replace(scene, ids, walks, doors_changed);
        self.stage.raise(self.table.map());
        self.gauge.outdate();
        self.wear();
    }

    /// A imagem de cada peça.
    fn wear(&mut self) {
        let table = &self.table;
        self.stage
            .wear(|id, list| table.picture(id, list).map(str::to_owned));
    }

    /// Os painéis fora do canvas: a escolhida, o Tick, a fita, a lista da iniciativa e o registro.
    fn refresh_panels(&mut self) {
        if let Some(doc) = self.stage.win.document() {
            // o cursor e o tabuleiro dizem que a mesa está respondendo
            if let Some(el) = by_id(&doc, ids::STAGE) {
                let on = self.waiting.is_some() || self.ahead.open();
                let _ = el.toggle_attribute_with_force("data-esperando", on);
            }
            let none = self.stage.scene.selected.is_none();
            // antes de esconder: o navegador tira o foco do botão na hora em que ele some
            let focused = doc.active_element();
            if let Some(el) = by_id(&doc, ids::RELEASE) {
                let _ = el.toggle_attribute_with_force("hidden", none);
            }
            if let Some(bar) = by_id(&doc, ids::CHOSEN_BAR) {
                let _ = bar.toggle_attribute_with_force("data-vazia", none);
                // o foco que estava no botão que some volta ao tabuleiro
                if none && focused.is_some_and(|f| bar.contains(Some(&f))) {
                    let _ = self.stage.canvas().focus_with_options(&stay_still());
                }
            }
        }
        self.refresh_carry();
        self.orders.show(crate::orders::shown(
            self.table.board(),
            self.table.map(),
            &|id| self.table.label(id),
            &|_| !self.closed,
        ));
        let walker = self.walker();
        super::trace::show(
            &mut self.stage,
            ids::WAY,
            walker,
            (self.table.board(), self.table.map()),
        );
        let chosen = self.stage.selected_id();
        let way = self.stage.way().label();
        if let Some(el) = &self.selected_el {
            let text = chosen.map_or_else(
                || self.table.next_step(self.closed).to_owned(),
                |id| format!("Escolhida: {}.{way}", self.table.full_label(id)),
            );
            el.set_text_content(Some(&text));
        }
        // no mapa vazio, o botão por onde se começa fica em destaque
        if let Some(el) = self
            .stage
            .win
            .document()
            .and_then(|d| by_id(&d, ids::PLACE))
        {
            let first = self.table.ids().is_empty() && !self.closed;
            let _ = el.toggle_attribute_with_force("data-proximo", first);
        }
        if let Some(el) = &self.tick_el {
            el.set_text_content(Some(&self.table.board().clock().tick().to_string()));
        }
        if let Some(el) = &self.undo_el {
            let (text, ok) = self.table.undo_preview();
            el.set_text_content(Some(&text));
            let _ = el.set_attribute("data-ok", if ok { "1" } else { "0" });
        }
        let (text, ok) = self.table.redo_preview();
        let ok = ok && !self.closed;
        if let Some(el) = &self.redo_el {
            el.set_text_content(Some(&text));
        }
        if let Some(el) = &self.redo {
            // `disabled` tiraria o foco de quem o aperta pelo teclado
            let _ = el.set_attribute("aria-disabled", if ok { "false" } else { "true" });
        }
        self.refresh_fita();
        if let Some(doc) = self.stage.win.document() {
            self.refresh_action(&doc);
        }
        self.refresh_initiative();
        self.refresh_log();
        self.refresh_own();
        self.refresh_note();
    }

    /// A fita, com a ação do formulário prevista na linha da peça escolhida.
    fn refresh_fita(&self) {
        let Some(el) = &self.fita_el else { return };
        let names: Vec<String> = self
            .stage
            .ids
            .iter()
            .map(|&id| self.table.label(id))
            .collect();
        let clock = self.table.board().clock();
        let ahead = self.foreseen();
        let shown = ahead.as_ref().map_or(clock, |(_, c)| c);
        let mut cols = m::fita_columns(shown, &self.stage.ids, FITA_TICKS);
        crate::combat::mark_faint(&mut cols, &self.stage.ids, &|id| self.table.is_faint(id));
        let planned = ahead.as_ref().and_then(|(id, _)| self.stage.index_of(*id));
        let now = clock.tick();
        super::fita::redraw(el, names.len(), &cols, now, |at| {
            crate::fita::html_with(&names, &cols, now, at, planned)
        });
    }

    /// Copia o link da página do jogador neste combate. Se o navegador não deixa, o registro o mostra.
    fn copy_player_link(&mut self) {
        let Some(link) = self
            .stage
            .win
            .location()
            .href()
            .ok()
            .and_then(|h| m::player_link(&h))
        else {
            return;
        };
        let copied = self.stage.win.navigator().clipboard().write_text(&link);
        spawn_local(async move {
            let ok = JsFuture::from(copied).await.is_ok();
            with(|a| {
                a.say(if ok {
                    format!("Link do jogador copiado: {link}")
                } else {
                    format!("O navegador não deixou copiar. O link do jogador é: {link}")
                });
                a.refresh_panels();
            });
        });
    }

    /// O registro: só as linhas novas entram na página (o leitor de tela diz o que chega), e a primeira delas fica à
    /// vista, ou o primeiro aviso, se veio algum. O texto vai como texto: a anotação é livre.
    fn refresh_log(&mut self) {
        let (Some(el), Some(doc)) = (&self.log_el, self.stage.win.document()) else {
            return;
        };
        let mut first: Option<(bool, HtmlElement)> = None;
        for l in self.lines.get(self.drawn..).unwrap_or_default() {
            let Some(row) = row_el(&doc, l, &mut self.blows) else {
                return;
            };
            let _ = el.append_child(&row);
            let notice = l.kind == LineKind::Notice;
            if first.as_ref().is_none_or(|(n, _)| notice && !n)
                && let Ok(row) = row.dyn_into()
            {
                first = Some((notice, row));
            }
        }
        self.drawn = self.lines.len();
        // só o último evento se desfaz: o botão aparece na linha dele, e volta à de antes quando ela passa a ser a última
        if !self.blows.is_empty() {
            let alive = self.table.may_be_last();
            self.blows.retain(|(seq, b)| {
                let stays = alive.contains(seq);
                if !stays {
                    b.remove();
                }
                stays
            });
            let next = self.table.undo_span().filter(|_| !self.closed);
            let focused = doc.active_element();
            for (seq, b) in &self.blows {
                let shown = next.as_ref().is_some_and(|n| n.contains(seq));
                let _ = b.toggle_attribute_with_force("hidden", !shown);
            }
            // o foco que estava no botão que some volta ao tabuleiro
            if focused.is_some_and(|f| f.class_name() == UNDO_BLOW && f.has_attribute("hidden")) {
                let _ = self.stage.canvas().focus_with_options(&stay_still());
            }
        }
        if let Some((_, row)) = first {
            el.set_scroll_top(row.offset_top());
        }
    }

    /// O que está sob o ponteiro, para o gesto de agora. Com Pôr ou Reposicionar armado, só o chão: o cartão de uma peça na
    /// frente não tapa o lugar. Com Shift e uma peça escolhida, o chão do ponto de passagem, ou a porta; no modo
    /// livre não há caminho, e o Shift não muda nada.
    fn under(&mut self, at: At) -> Option<Hit> {
        if self.stage.tracing() {
            return self.stage.traced_at(at);
        }
        if self.stage.up().is_some() {
            return self.stage.upward(at);
        }
        let walks = self.armed.is_none() && !self.free;
        if walks && at.shift && self.stage.scene.selected.is_some() {
            if let Some(Hit::Wall(w)) = self.stage.shifted_wall(at)
                && self.table.preview(&self.door(w, true)).is_ok()
            {
                return Some(Hit::Wall(w));
            }
            return self.stage.pick_at(at, true);
        }
        let floor = matches!(
            self.armed,
            Some(Armed::Place | Armed::Reposition | Armed::Object(_))
        );
        self.stage.pick_at(at, floor)
    }

    /// O que está sob o ponteiro parado se procura de novo a cada quadro: a roda, a câmera e os eventos o mudam sem que ele
    /// se mexa, e a moldura, a régua e a prévia têm de falar do que o clique acharia.
    fn look_under(&mut self) {
        if let Some(at) = self.stage.at_rest() {
            let hit = self.under(at);
            self.stage.point_at(at, hit);
        }
    }

    /// O Shift desceu ou subiu: com o ponteiro parado no tabuleiro, o que está embaixo dele muda.
    fn turn_shift(&mut self, on: bool) {
        let Some(at) = self.stage.resting(on) else {
            return self.stage.set_shift(on);
        };
        let hit = self.under(at);
        self.stage.point_at(at, hit);
    }

    /// A tecla com o foco no tabuleiro.
    fn key(&mut self, e: &web_sys::KeyboardEvent) {
        if asks_menu(e) {
            e.prevent_default();
            return self.menu_by_key();
        }
        match self.stage.key(e) {
            Some(Key::Click(at)) => match self.stage.stop_at(at) {
                Some(k) if self.stage.tracing() => self.take_stop(k),
                _ if self.climb_click(floor_hit(at), None) => {}
                _ => self.floor_click(at, e.shift_key()),
            },
            Some(Key::Next(on)) => {
                let next = self.stage.next_piece(on, |_| true);
                self.select(next);
            }
            Some(Key::Aim) => {}
            None => return,
        }
        self.stage.request();
    }

    /// O botão de parar da peça `id`.
    fn stop(&mut self, id: u32) {
        if let Some(i) = crate::orders::stop_intent(self.table.board(), id) {
            self.send(i, None);
        }
    }

    fn pointer_move(&mut self, e: &PointerEvent) {
        if !self.stage.drag_to(e) && !self.menu_open() {
            let at = e.into();
            let hit = self.under(at);
            self.stage.point_at(at, hit);
        }
    }

    /// O clique: na peça, escolhe (ou solta); no chão, o gesto armado (pôr, reposicionar) ou o da peça escolhida
    /// (andar fora da luta, a ordem na luta); no muro, a porta (ou revelar, armado).
    fn pointer_up(&mut self, e: &PointerEvent) {
        if self.drop_at(e) {
            return;
        }
        if let Some(done) = self.stage.dropped_stop(e) {
            return self.stop_said(done);
        }
        let button = self.stage.clicked(e);
        self.keep_camera();
        match button {
            Some(0) => {}
            Some(2) => {
                let at = (f64::from(e.client_x()), f64::from(e.client_y()));
                if !self.menu_at(at) {
                    self.cancel();
                }
                return;
            }
            _ => return,
        }
        if self.stage.tracing()
            && let Some(k) = self.stage.stop_under(e.into(), e.pointer_type() == "touch")
        {
            return self.take_stop(k);
        }
        let hit = self.under(e.into());
        if hit.is_some_and(|h| self.climb_click(h, Some(e.into()))) {
            return;
        }
        match hit {
            Some(Hit::Piece(i)) if self.armed.is_none() || self.measuring().is_some() => {
                let next = if self.stage.scene.selected == Some(i) {
                    None
                } else {
                    Some(i)
                };
                self.select(next);
            }
            Some(Hit::Floor { x_cm, z_cm, .. }) => {
                if let Some(g) = board::point((x_cm, z_cm)) {
                    self.floor_click(g, e.shift_key());
                }
            }
            Some(Hit::Wall(w)) if self.measuring().is_none() => {
                self.wall_click(w, e.shift_key());
            }
            Some(Hit::Thing(_)) => {
                self.menu_at((f64::from(e.client_x()), f64::from(e.client_y())));
            }
            // fora do tabuleiro
            None => {
                self.cancel();
            }
            Some(Hit::Piece(_) | Hit::Wall(_)) => {}
        }
        self.stage.request();
    }

    /// O clique no chão. Com `shift`, um ponto de passagem do caminho da peça escolhida.
    fn floor_click(&mut self, g: Point, shift: bool) {
        match self.armed {
            Some(Armed::Place) => {
                if self.stage.ids.len() >= super::gl::MAX_PIECES {
                    self.say(format!(
                        "A tela desenha até {} peças: tire uma antes de pôr outra.",
                        super::gl::MAX_PIECES
                    ));
                    self.refresh_panels();
                    return;
                }
                self.place_at(g);
            }
            Some(Armed::Reposition) => {
                if let (Some(id), Some(to)) = (self.stage.selected_id(), snap(g)) {
                    self.arm(None);
                    self.send(reposition_intent(id, to), None);
                }
            }
            Some(Armed::Reveal | Armed::Door | Armed::Area(_)) => {}
            Some(Armed::Object(carry)) => {
                let intent = things::carried(self.table.board(), self.table.map(), carry, g);
                let Some(intent) = intent else { return };
                let (why, fits) = self.table.tell(&intent, None);
                if fits {
                    self.arm(None);
                    self.send(intent, None);
                } else {
                    // continua armado: o Mestre escolhe outro lugar
                    self.say(why);
                    self.refresh_panels();
                }
            }
            None => {
                let Some(i) = self.stage.scene.selected else {
                    return;
                };
                let Some(id) = self.stage.ids.get(i).copied() else {
                    return;
                };
                if self.free {
                    return self.put_free(id, g);
                }
                if shift || self.stage.tracing() {
                    if let Err(why) = self.stage.add_way_point(g) {
                        self.say(why.to_owned());
                    }
                    self.refresh_panels();
                    return;
                }
                let route = self.stage.route_by_way(i, g, true);
                if self.stage.jumping() {
                    match crate::combat::jump_intent(self.table.board(), id, route.as_ref()) {
                        Ok(intent) => self.send_walk(i, intent),
                        Err(why) => {
                            self.say(format!("{why}."));
                            self.refresh_panels();
                        }
                    }
                    return;
                }
                let Some(route) = route else {
                    return;
                };
                let Some(intent) = floor_intent(&self.table, id, &route.points, false) else {
                    return;
                };
                // o que a prévia recusou, o clique não manda
                if let Some(why) = way::barred(&intent, &route) {
                    self.say(why.to_owned());
                    self.refresh_panels();
                    return;
                }
                if !way::fits(&intent) {
                    self.say(way::TOO_LONG.to_owned());
                    self.refresh_panels();
                    return;
                }
                self.send_walk(i, intent);
            }
        }
    }

    /// Manda andar a peça de índice `i`. Fora da luta, ela vai ao destino quando a intenção sai, e volta se vier a recusa.
    fn send_walk(&mut self, i: usize, intent: Intent) {
        let moved = match (&intent, self.stage.scene.pieces.get(i)) {
            (Intent::Move { route, .. }, Some(p)) => {
                route.last().map(|to| (i, p.cm, (to.x(), to.y())))
            }
            _ => None,
        };
        if self.send(intent, moved) {
            self.stage.set_tracing(false);
            self.stage.set_jumping(false);
            self.stage.way().clear();
        }
        self.refresh_panels();
    }

    fn wall_click(&mut self, wall: usize, hurry: bool) {
        let intent = self.door(wall, hurry);
        if matches!(self.armed, Some(Armed::Reveal | Armed::Door)) {
            self.arm(None);
        }
        // o gesto que vale leva o caminho que estava começado
        let fits = self.table.preview(&intent).is_ok();
        if self.send(intent, None) && fits {
            self.stage.way().clear();
            self.refresh_panels();
        }
    }

    /// O que o clique no muro pede: da peça escolhida, ou do Mestre sem peça ou com o botão dele armado. Com
    /// `hurry`, a peça na luta fecha a porta depressa.
    fn door(&self, wall: usize, hurry: bool) -> Intent {
        let open = self
            .table
            .board()
            .doors()
            .get(wall)
            .map(|d| d.state == DoorState::Open);
        let who = self
            .stage
            .selected_id()
            .filter(|_| self.armed != Some(Armed::Door) && !self.free);
        // na luta, a peça vai até a porta
        if self.armed != Some(Armed::Reveal)
            && let Some(i) = self.stage.scene.selected.zip(who).and_then(|who| {
                let (board, map) = (self.table.board(), self.table.map());
                use_door(
                    (board, map),
                    (&self.stage.board, &self.stage.scene),
                    who,
                    wall,
                    hurry,
                )
            })
        {
            return i;
        }
        door_intent(who, wall, open, self.armed == Some(Armed::Reveal))
    }

    /// Desfaz o que está armado, tira o último ponto de passagem, ou solta a peça escolhida, nesta ordem (o Esc, o clique fora do tabuleiro, o botão da direita onde não há menu).
    /// Diz se havia o que soltar.
    fn cancel(&mut self) -> bool {
        if self.close_menu() || self.stage.drop_piece() {
            // só o menu, ou a peça ou o ponto que ele levava: fica onde estava
        } else if self.armed == Some(Armed::Place) {
            self.stop_placing();
        } else if self.armed.is_some() {
            self.arm(None);
        } else if self.stage.leave_climb(self.table.map()) {
            self.refresh_panels();
        } else if self.stage.jumping() {
            self.stage.set_jumping(false);
            self.refresh_panels();
        } else if self.stage.way().back() {
            self.stage.route_dirty = true;
            self.refresh_panels();
            self.stage.request();
        } else if self.stage.tracing() {
            self.stage.set_tracing(false);
            self.refresh_panels();
        } else {
            let had = self.stage.scene.selected.is_some();
            self.mark(Vec::new());
            self.show_doors_told(Vec::new());
            self.select(None);
            return had;
        }
        true
    }

    /// Onde a câmera deste combate fica guardada enquanto a aba vive.
    fn camera_box(&self) -> Option<(web_sys::Storage, String)> {
        let store = self.stage.win.session_storage().ok().flatten()?;
        let query = self.stage.win.location().search().ok()?;
        Some((store, format!("centelha-camera{query}")))
    }

    fn keep_camera(&self) {
        if let Some((store, key)) = self.camera_box() {
            let _ = store.set_item(&key, &self.stage.camera());
        }
    }

    /// O estado da tela em JSON, para a P2.
    fn state(&self) -> String {
        let q = m::json_quoted;
        let list = |items: Vec<String>| format!("[{}]", items.join(","));
        let b = self.table.board();
        let pieces = self.stage
            .ids
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                let p = self.table.piece(id)?;
                let s = self.stage.scene.pieces.get(i)?;
                Some(format!(
                    "{{\"id\":{id},\"pos\":[{},{}],\"tela\":[{},{}],\"escondida\":{},\"aliada\":{},\"lado\":{},\"naLuta\":{},\"imagem\":{}}}",
                    p.pos.x(),
                    p.pos.y(),
                    fixed(f64::from(s.pos.x) * 100.0, 0),
                    fixed(f64::from(s.pos.z) * 100.0, 0),
                    self.table.hidden(id),
                    self.table.ally(id).map_or("null", |v| if v { "\"com intenções\"" } else { "\"sem intenções\"" }),
                    p.side,
                    self.table.in_clock(id),
                    self.stage.picture_json(id)
                ))
            })
            .collect();
        let doors = b
            .doors()
            .all()
            .iter()
            .map(|d| {
                format!(
                    "{{\"muro\":{},\"aberta\":{},\"revelada\":{}}}",
                    d.wall,
                    d.state == DoorState::Open,
                    d.revealed
                )
            })
            .collect();
        let preview = self.stage.preview.as_ref().map_or_else(
            || "null".to_owned(),
            |(t, ok)| format!("{{\"texto\":{},\"ok\":{ok}}}", q(t)),
        );
        let opt = |v: Option<String>| v.unwrap_or_else(|| "null".to_owned());
        format!(
            "{{\"sob\":{},\"pronto\":{},\"desenho\":{},\"hash\":{},\"seq\":{},\"tick\":{},\"pecas\":{},\"portas\":{},\"escolhida\":{},\"armado\":{},\"previa\":{},\"rota\":{},\"esperando\":{},\"animando\":{},\"foraDePasso\":{},\"desfazivel\":{},\"hashRefeito\":{},\"previaDesfazer\":{},\"previaRefazer\":{},\"intencoes\":{},\"respostas\":{},\"pedidos\":{},\"registro\":{},\"destacadas\":{},\"ordens\":{},\"passagens\":{},\"tracando\":{},\"arrastando\":{},\"livre\":{},\"levando\":{},\"muro\":{},\"destaque\":{},\"portasDitas\":{},\"escalar\":{},{}}}",
            opt(self
                .stage
                .scene
                .hovered
                .and_then(|i| self.stage.ids.get(i))
                .map(u32::to_string)),
            true,
            self.stage.drawing(),
            q(&self.table.hash_text()),
            b.seq(),
            b.clock().tick(),
            list(pieces),
            list(doors),
            opt(self.stage.selected_id().map(|v| v.to_string())),
            opt(self.armed.map(|a| q(a.name()))),
            preview,
            opt(self.stage.route.as_ref().map(|r| list(
                r.points
                    .iter()
                    .map(|p| format!("[{},{}]", p.x(), p.y()))
                    .collect()
            ))),
            self.waiting.is_some() || self.ahead.open(),
            self.stage.moving(),
            self.out_of_step,
            opt(self.table.last_valid().map(|v| v.to_string())),
            opt(self.table.replayed_hash().map(|h| q(&h))),
            q(&self.table.undo_preview().0),
            q(&self.table.redo_preview().0),
            list(self.sent.iter().map(|t| q(t)).collect()),
            list(self.replies.iter().map(|t| q(t)).collect()),
            list(self.requests.iter().map(|t| q(t)).collect()),
            list(self.lines.iter().map(|l| q(&l.text)).collect()),
            list(self.notes.marked.iter().map(u32::to_string).collect()),
            self.orders.pieces(),
            self.stage.way_json(),
            self.stage.tracing(),
            self.stage.carries_stop(),
            self.free,
            opt(self.stage.carried().map(|id| id.to_string())),
            opt(self.stage.wall.map(|w| w.to_string())),
            self.stage.lit_json(),
            list(self.stage.told.iter().map(usize::to_string).collect()),
            self.stage.climb_json(),
            self.gauge_json(),
        )
    }
}

/// O caminho traçado ponto a ponto.
impl Mesa {
    /// A peça que pode ter um caminho traçado agora.
    fn walker(&self) -> Option<u32> {
        let on = self.armed.is_none() && !self.free && !self.closed;
        self.stage.selected_id().filter(|_| on)
    }

    fn trace(&mut self, act: super::trace::Act) {
        use super::trace::Act;
        match act {
            Act::Toggle => {
                let on = !self.stage.tracing();
                self.stage.set_up(None, None, self.table.map());
                self.stage.set_tracing(on);
            }
            Act::Jump => {
                let on = !self.stage.jumping();
                self.stage.set_up(None, None, self.table.map());
                self.stage.set_jumping(on);
            }
            Act::Up(up) => {
                let who = self.stage.climber((self.table.board(), self.table.map()));
                let next = (self.stage.up() != Some(up)).then_some(up);
                self.stage.set_up(who, next, self.table.map());
                super::trace::focus(&self.stage);
            }
            Act::Go => {
                let Some(plan) = self.stage.take_plan() else {
                    return self.go_way();
                };
                super::trace::focus(&self.stage);
                return self.send_plan(plan);
            }
            Act::Clear => {
                self.stage.forget_climb();
                self.stage.way().clear();
                super::trace::focus(&self.stage);
            }
        }
        self.stage.route_dirty = true;
        self.refresh_panels();
    }

    /// O clique da peça que escala: num lugar da parede, do teto ou do chão. Diz se era dele.
    fn climb_click(&mut self, hit: Hit, at: Option<At>) -> bool {
        let Some(id) = self.walker() else {
            return false;
        };
        let ground = (self.table.board(), self.table.map());
        let Some(goal) = self.stage.aim_climb(ground, hit, at) else {
            return false;
        };
        if let Some(why) = self.held() {
            self.say(why.to_owned());
        } else if let Some(plan) = self.stage.click_climb(id, goal) {
            self.send_plan(plan);
        }
        self.refresh_panels();
        self.stage.request();
        true
    }

    /// A busca que o clique pediu, se o aviso dela já se desenhou.
    fn find_climb(&mut self) {
        use crate::climb::{Answer, HERE, NOWHERE};
        let Some((goal, answer)) = self.stage.hunt((self.table.board(), self.table.map())) else {
            return;
        };
        match answer {
            Answer::Floor(intent) => {
                if let Some(i) = self.stage.scene.selected {
                    self.send_walk(i, intent);
                }
            }
            Answer::Plan(plan) => {
                let text = match self.table.preview(&plan.intent) {
                    Ok(_) => self.stage.keep_plan(plan),
                    Err(why) => crate::combat::capital(&why.to_string()),
                };
                self.say(text);
            }
            Answer::Here => self.say(HERE.to_owned()),
            // a pé, a resposta de sempre diz por que não
            Answer::Nowhere => match goal {
                centelha_grid::board::seek::Goal::Floor(at) if !self.hangs() => {
                    self.floor_click(at, false);
                }
                _ => self.say(NOWHERE.to_owned()),
            },
        }
        self.refresh_panels();
    }

    /// A peça escolhida está fora do chão.
    fn hangs(&self) -> bool {
        let who = self.stage.climber((self.table.board(), self.table.map()));
        who.is_some_and(|w| w.up)
    }

    fn send_plan(&mut self, plan: crate::climb::Plan) {
        if self.send(plan.intent, None) {
            self.stage.set_up(None, None, self.table.map());
        }
        self.refresh_panels();
    }

    /// Manda a peça pelo caminho posto, até o último ponto. Sem ponto, nada.
    fn go_way(&mut self) {
        let (Some(id), Some(i)) = (self.walker(), self.stage.scene.selected) else {
            return;
        };
        let Some(route) = self.stage.whole_way() else {
            return;
        };
        super::trace::focus(&self.stage);
        let intent = match route {
            Ok(r) => floor_intent(&self.table, id, &r.points, false),
            Err(why) => {
                self.say(why.to_owned());
                return self.refresh_panels();
            }
        };
        match intent {
            Some(intent) if way::fits(&intent) => self.send_walk(i, intent),
            Some(_) => {
                self.say(way::TOO_LONG.to_owned());
                self.refresh_panels();
            }
            None => {}
        }
    }

    /// O clique ou o Enter em cima do ponto `k`, com o "Traçar caminho" ligado: ele sai.
    fn take_stop(&mut self, k: usize) {
        if self.stage.just_put() {
            return;
        }
        let done = self.stage.change_stop(k, None);
        self.stop_said(done);
    }

    /// O que se diz do ponto que mudou, ou que ficou onde estava.
    fn stop_said(&mut self, done: Result<(), &'static str>) {
        if let Err(why) = done {
            self.say(why.to_owned());
        }
        self.refresh_panels();
    }
}
