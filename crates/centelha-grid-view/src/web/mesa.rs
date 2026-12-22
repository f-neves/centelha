//! A tela da mesa de verdade do Mestre, `mesa/combate/` (tarefa 135): o mesmo desenho da `grid/` (o contexto, o
//! desenhista, a câmera, o clique por raio, os rótulos e a régua), com o estado do `Board` do motor e os gestos em
//! intenções (`crate::mesa`). Só o pacote `centelha-mesa-combate` a liga (feature `mesa`).
//!
//! - Ao abrir: o mapa e os eventos do combate de teste (`?fixture=`, [`start`]) ou do combate da mesa (o pacote da
//!   página os lê do banco e chama [`open_real`]), o `replay` do motor e a cena dele.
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

use js_sys::{Array, Object, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlSelectElement,
    ImageBitmap, ImageBitmapOptions, PointerEvent, PremultiplyAlpha, ResizeObserver, ResizeQuality,
    Response, UrlSearchParams, WheelEvent, Window,
};

use centelha_grid::board::{Event, EventKind, Intent, Owner};
use centelha_grid::clock::Mode;
use centelha_grid::{Point, map::DoorState};

use super::gl::Renderer;
use super::{
    Config, Drag, MAX_PIXELS, bitmap, by_id, config, context, fetch_blob, listen, show_error,
};
use crate::board::{self, Board, Route};
use crate::camera::Camera;
use crate::ids::mesa as ids;
use crate::math::Vec3;
use crate::mesa::{
    self as m, Batch, FakeServer, Fed, NewPiece, Reply, Table, Transport, ally_intent,
    close_tick_intent, door_intent, floor_intent, hide_intent, initiative_intent, intent_text,
    place_intent, remove_intent, reposition_intent, show_intent, snap, unally_intent, undo_intent,
};
use crate::num::fixed;
use crate::pick::{Hit, pick, ray_region, to_cm};
use crate::scene::{Art, Scene};

mod notes;

use notes::Notes;

/// A velocidade das peças andando na tela, em metros por segundo (só o desenho).
const WALK_M_PER_S: f32 = 4.0;
/// Quantos Ticks a fita mostra, do de agora em diante.
const FITA_TICKS: u32 = 12;

/// O próximo clique no tabuleiro, quando um botão o armou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Armed {
    Place,
    Reposition,
    Reveal,
}

impl Armed {
    fn name(self) -> &'static str {
        match self {
            Self::Place => "por",
            Self::Reposition => "reposicionar",
            Self::Reveal => "revelar",
        }
    }
}

/// Uma peça andando na tela: pelo caminho do evento, de ponto em ponto.
#[derive(Debug, Clone)]
struct Walk {
    piece: usize,
    via: Vec<(i32, i32)>,
}

#[derive(Debug, Clone)]
struct Anim {
    walks: Vec<Walk>,
    started: Option<f64>,
    ms: f64,
}

/// A ilustração da página.
#[derive(Debug, Clone)]
struct ArtSrc {
    src: String,
    art: Art,
}

/// O que a tela mandou e ainda espera.
#[derive(Debug, Clone)]
struct Sent {
    /// A peça que já foi ao destino na tela (índice e onde estava), para voltar se vier a recusa.
    moved: Option<(usize, (i32, i32))>,
    /// O evento que ela pede para desfazer.
    undo: Option<u64>,
}

/// Uma linha do registro.
#[derive(Debug, Clone)]
struct Line {
    text: String,
    kind: LineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Plain,
    /// A consequência do evento de antes.
    Because,
    /// O aviso de um esbarrão em peça anotada.
    Notice,
}

impl From<String> for Line {
    fn from(text: String) -> Self {
        Self {
            text,
            kind: LineKind::Plain,
        }
    }
}

struct Mesa {
    cfg: Config,
    win: Window,
    canvas: HtmlCanvasElement,
    labels: Vec<HtmlElement>,
    ruler_el: Option<HtmlElement>,
    error_el: Option<HtmlElement>,
    log_el: Option<Element>,
    fita_el: Option<Element>,
    selected_el: Option<Element>,
    tick_el: Option<Element>,
    undo_el: Option<Element>,
    init_el: Option<Element>,
    scene: Scene,
    /// O número da peça de cada índice da cena.
    ids: Vec<u32>,
    cam: Camera,
    arts: Vec<ArtSrc>,
    r: Option<Renderer>,
    art_bmp: Vec<Option<ImageBitmap>>,
    art_queue: Vec<u32>,
    raf_pending: bool,
    chained: bool,
    dirty_inst: bool,
    drag: Option<Drag>,
    css: (f64, f64),
    size: (i32, i32),
    resize: bool,
    /// O tabuleiro da tela para a régua (os muros, as portas de agora e a grade da busca).
    board: Board,
    table: Table,
    transport: Rc<dyn Transport>,
    /// Pede a conferência com o servidor quando uma resposta chega com buraco de número.
    on_gap: Option<Rc<dyn Fn()>>,
    goal: Option<Point>,
    route: Option<Route>,
    route_dirty: bool,
    /// A prévia do motor para o gesto sob o ponteiro: o texto e se passa.
    preview: Option<(String, bool)>,
    anim: Option<Anim>,
    armed: Option<Armed>,
    waiting: Option<Sent>,
    /// As intenções mandadas e as respostas, em ordem (para a P2).
    sent: Vec<String>,
    replies: Vec<String>,
    /// Os ids dos pedidos, em ordem (para a P2).
    requests: Vec<String>,
    lines: Vec<Line>,
    /// Quantas linhas já estão na página.
    drawn: usize,
    notes: Notes,
    /// O hash da última resposta não bateu com o estado da tela.
    out_of_step: bool,
}

/// A peça que anda na tela assim que a intenção sai: o índice, de onde sai e aonde chega (em cm).
type Walked = (usize, (i32, i32), (i32, i32));

/// O quadro: um só, guardado para sempre.
type FrameCb = Closure<dyn FnMut(f64)>;

thread_local! {
    static MESA: RefCell<Option<Mesa>> = const { RefCell::new(None) };
    static RAF: RefCell<Option<FrameCb>> = const { RefCell::new(None) };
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

async fn fetch_text(win: &Window, url: &str) -> Result<String, JsValue> {
    let resp: Response = JsFuture::from(win.fetch_with_str(url)).await?.dyn_into()?;
    if !resp.ok() {
        return Err(JsValue::from_str(&format!("{url}: {}", resp.status())));
    }
    JsFuture::from(resp.text()?)
        .await?
        .as_string()
        .ok_or_else(|| JsValue::from_str("resposta sem texto"))
}

/// Os dados da página: o endereço das fixtures e as ilustrações.
fn page_data(doc: &Document) -> (String, Vec<ArtSrc>) {
    let text = by_id(doc, ids::DATA)
        .and_then(|e| e.text_content())
        .unwrap_or_default();
    let Ok(data) = js_sys::JSON::parse(&text) else {
        return (String::new(), Vec::new());
    };
    let s = |o: &JsValue, k: &str| {
        Reflect::get(o, &JsValue::from_str(k))
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default()
    };
    let n = |o: &JsValue, k: &str| {
        Reflect::get(o, &JsValue::from_str(k))
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0) as u32
    };
    let arts = Reflect::get(&data, &JsValue::from_str("artes"))
        .ok()
        .map(|v| Array::from(&v))
        .map(|a| {
            a.iter()
                .map(|o| ArtSrc {
                    src: s(&o, "src"),
                    art: Art {
                        name: s(&o, "nome"),
                        width: n(&o, "w"),
                        height: n(&o, "h"),
                    },
                })
                .collect()
        })
        .unwrap_or_default();
    (s(&data, "fixtures"), arts)
}

/// Liga a tela na página `mesa/combate/` (`base`, o caminho base do site): confere o id do combate e o combate de teste, baixa o mapa e os eventos,
/// e abre.
pub async fn start(base: &str) {
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    let q = UrlSearchParams::new_with_str(&win.location().search().unwrap_or_default()).ok();
    let get = |k: &str| q.as_ref().and_then(|q| q.get(k)).unwrap_or_default();
    let (id, fixture) = (get("id"), get("fixture"));
    if !m::is_uuid(&id) {
        notice(&doc, "Combate não informado.");
        return;
    }
    if !m::fixture_name(&fixture) {
        notice(
            &doc,
            "Este combate de teste não existe. Use &fixture=passo-00 (ou outro passo do cenário de teste) no endereço.",
        );
        return;
    }
    let (fixtures, arts) = page_data(&doc);
    let fixtures = if fixtures.is_empty() {
        format!("{base}mesa/combate/fixtures/")
    } else {
        fixtures
    };
    let got = async {
        let map = fetch_text(&win, &format!("{fixtures}mapa.json")).await?;
        let log = fetch_text(&win, &format!("{fixtures}{fixture}.json")).await?;
        Ok::<_, JsValue>((map, log))
    }
    .await;
    let (map, log) = match got {
        Ok(v) => v,
        Err(e) => {
            notice(
                &doc,
                &format!(
                    "O combate de teste não abriu: {}",
                    e.as_string().unwrap_or_default()
                ),
            );
            return;
        }
    };
    let opened = Table::open(&map, Mode::Pgr, &log).and_then(|t| {
        let fake = FakeServer::new(&map, Mode::Pgr, &log)?;
        Ok((t, fake))
    });
    let (table, fake) = match opened {
        Ok(v) => v,
        Err(e) => {
            notice(&doc, &format!("O combate de teste não abriu: {e}"));
            return;
        }
    };
    mode_note(&doc, TEST_NOTE);
    open(&win, &doc, table, Rc::new(fake), arts, None);
}

/// O aviso do combate de teste (a rota com `?fixture=`).
const TEST_NOTE: &str = "Versão de teste. O combate é um dos combates de teste e roda só neste navegador: nada vai para a mesa.";
/// O aviso do combate de verdade (a rota só com `?id=`).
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

/// Abre a tela com o combate que o servidor deu e o transporte da rede (a rota `mesa/combate/?id=`, sem
/// `?fixture=`): o mesmo desenho e os mesmos gestos, com a função `mesa-intencao` no lugar do servidor de mentira.
/// `on_gap`: chamado quando a resposta de um pedido não casa com o estado da tela (faltam eventos no meio, porque
/// o que o Mestre faz fora da vista dos jogadores não gera aviso no canal): quem o dá confere a tela com o servidor
/// na hora, sem esperar o pulso.
pub fn open_real(table: Table, transport: Rc<dyn Transport>, on_gap: Rc<dyn Fn()>) {
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    let (_, arts) = page_data(&doc);
    mode_note(&doc, REAL_NOTE);
    open(&win, &doc, table, transport, arts, Some(on_gap));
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
    arts: Vec<ArtSrc>,
    on_gap: Option<Rc<dyn Fn()>>,
) {
    let Some(canvas) = by_id(doc, ids::CANVAS).and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
    else {
        return;
    };
    let cfg = config(&win.location().search().unwrap_or_default());
    let error_el = by_id(doc, ids::ERROR).and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let list: Vec<Art> = arts.iter().map(|a| a.art.clone()).collect();
    let (scene, piece_ids) = m::scene_of(&table, &list);
    let cam = Camera::new(scene.width, scene.height, 1.6);
    let r = match context(&canvas, cfg) {
        Some((ctx, _)) => {
            let layers = arts.len().max(1);
            let fog = vec![255u8; crate::fog::size(&scene).0 * crate::fog::size(&scene).1];
            match Renderer::new(
                ctx.clone(),
                &scene,
                cfg.layer,
                layers,
                cfg.aa,
                cfg.aniso,
                &fog,
            ) {
                Ok(r) => Some(r),
                Err(e) => {
                    show_error(error_el.as_ref(), &e);
                    None
                }
            }
        }
        None => {
            if let Some(e) = &error_el {
                e.set_hidden(false);
            }
            None
        }
    };
    let board = Board::new(&scene);
    let labels = ids::LABELS
        .iter()
        .filter_map(|id| by_id(doc, id).and_then(|e| e.dyn_into::<HtmlElement>().ok()))
        .collect();
    let n_arts = arts.len();
    let app = Mesa {
        cfg,
        win: win.clone(),
        canvas: canvas.clone(),
        labels,
        ruler_el: by_id(doc, ids::RULER).and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        error_el,
        log_el: by_id(doc, ids::LOG),
        fita_el: by_id(doc, ids::FITA),
        selected_el: by_id(doc, ids::SELECTED),
        tick_el: by_id(doc, ids::TICK_N),
        undo_el: by_id(doc, ids::UNDO_PREVIEW),
        init_el: by_id(doc, ids::INITIATIVE_LIST),
        scene,
        ids: piece_ids,
        cam,
        arts,
        r,
        art_bmp: vec![None; n_arts],
        art_queue: Vec::new(),
        raf_pending: false,
        chained: false,
        dirty_inst: true,
        drag: None,
        css: (0.0, 0.0),
        size: (0, 0),
        resize: true,
        board,
        table,
        transport,
        on_gap,
        goal: None,
        route: None,
        route_dirty: false,
        preview: None,
        anim: None,
        armed: None,
        waiting: None,
        sent: Vec::new(),
        replies: Vec::new(),
        requests: Vec::new(),
        lines: Vec::new(),
        drawn: 0,
        notes: Notes::new(doc),
        out_of_step: false,
    };
    MESA.with(|a| *a.borrow_mut() = Some(app));
    RAF.with(|c| {
        *c.borrow_mut() = Some(Closure::new(|ts: f64| {
            with(|a| a.frame(ts));
        }));
    });
    wire(doc, &canvas);
    expose(win);
    load_arts(cfg);
    with(|a| {
        a.read_size();
        a.refresh_panels();
        a.read_notes();
        a.request();
    });
    if let Some(e) = by_id(doc, ids::NOTICE) {
        let _ = e.set_attribute("hidden", "");
    }
    if let Some(e) = by_id(doc, ids::STAGE) {
        let _ = e.set_attribute("data-pronto", "");
    }
}

/// Baixa as ilustrações (cada uma pede um quadro ao chegar).
fn load_arts(cfg: Config) {
    let Some(win) = web_sys::window() else { return };
    let arts = with(|a| a.arts.clone()).unwrap_or_default();
    for (i, art) in arts.into_iter().enumerate() {
        let win = win.clone();
        spawn_local(async move {
            let res = async {
                let blob = fetch_blob(&win, &art.src).await?;
                let o = ImageBitmapOptions::new();
                o.set_resize_width(cfg.layer as u32);
                o.set_resize_height(cfg.layer as u32);
                o.set_resize_quality(ResizeQuality::High);
                o.set_premultiply_alpha(PremultiplyAlpha::Premultiply);
                bitmap(win.create_image_bitmap_with_blob_and_image_bitmap_options(&blob, &o)).await
            }
            .await;
            with(|a| match res {
                Ok(bmp) => {
                    if let Some(slot) = a.art_bmp.get_mut(i) {
                        *slot = Some(bmp);
                        a.art_queue.push(i as u32);
                        a.request();
                    }
                }
                Err(e) => show_error(a.error_el.as_ref(), &e),
            });
        });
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
        with(|a| a.pointer_down(&e));
    });
    listen(target, "pointermove", true, |e: PointerEvent| {
        with(|a| a.pointer_move(&e));
    });
    listen(target, "pointerup", true, |e: PointerEvent| {
        with(|a| a.pointer_up(&e));
    });
    listen(target, "pointercancel", true, |_: PointerEvent| {
        with(|a| a.drag = None);
    });
    listen(target, "pointerleave", true, |_: PointerEvent| {
        with(|a| {
            a.hover(None);
            a.set_goal(None);
        });
    });
    listen(target, "wheel", false, |e: WheelEvent| {
        e.prevent_default();
        with(|a| {
            a.cam.zoom(libm::expf(e.delta_y() as f32 * 0.001));
            a.request();
        });
    });
    listen(target, "contextmenu", false, |e: web_sys::Event| {
        e.prevent_default()
    });
    if let Some(win) = web_sys::window() {
        let t: &web_sys::EventTarget = win.as_ref();
        listen(t, "keydown", true, |e: web_sys::KeyboardEvent| {
            let typing = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .is_some_and(|el| {
                    matches!(el.tag_name().as_str(), "INPUT" | "SELECT" | "TEXTAREA")
                });
            if !typing && e.key() == "Escape" {
                with(|a| {
                    if a.armed.is_some() {
                        a.arm(None);
                    } else {
                        a.mark(Vec::new());
                        a.select(None);
                    }
                });
            }
        });
    }
    let ro = Closure::<dyn FnMut(JsValue)>::new(|_: JsValue| {
        with(|a| {
            a.read_size();
            a.request();
        });
    });
    if let Ok(obs) = ResizeObserver::new(ro.as_ref().unchecked_ref()) {
        obs.observe(canvas);
    }
    ro.forget();
    click(doc, ids::PLACE, |a| a.toggle_arm(Armed::Place));
    click(doc, ids::REPOSITION, |a| a.toggle_arm(Armed::Reposition));
    click(doc, ids::REVEAL, |a| a.toggle_arm(Armed::Reveal));
    click(doc, ids::REMOVE, |a| {
        if let Some(id) = a.selected_id() {
            a.send(remove_intent(id), None);
        }
    });
    click(doc, ids::HIDE, |a| {
        if let Some(id) = a.selected_id() {
            let mark = a.checked(ids::MARK);
            a.send(hide_intent(id, mark), None);
        }
    });
    click(doc, ids::SHOW, |a| {
        if let Some(id) = a.selected_id() {
            a.send(show_intent(id), None);
        }
    });
    click(doc, ids::ALLY, |a| {
        if let Some(id) = a.selected_id() {
            let shows = a.checked(ids::ALLY_INTENTS);
            a.send(ally_intent(id, shows), None);
        }
    });
    click(doc, ids::UNALLY, |a| {
        if let Some(id) = a.selected_id() {
            a.send(unally_intent(id), None);
        }
    });
    notes::wire(doc);
    click(doc, ids::TICK, |a| {
        a.send(close_tick_intent(), None);
    });
    click(doc, ids::UNDO, |a| {
        if let Some(seq) = a.table.last_valid() {
            a.send(undo_intent(seq), None);
        }
    });
    click(doc, ids::INITIATIVE, |a| {
        let rolls = a.rolls();
        if let Some(i) = initiative_intent(&rolls) {
            a.send(i, None);
        }
    });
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
        with(|a| a.screen_json(a.scene.foot((x, y)))).unwrap_or_default()
    });
    set("tela", tela.as_ref());
    tela.forget();
    let peca = Closure::<dyn Fn(u32) -> String>::new(|id: u32| {
        with(|a| {
            a.index_of(id)
                .and_then(|i| a.scene.pieces.get(i))
                .map_or_else(
                    || "null".to_owned(),
                    |p| a.screen_json(p.pos + Vec3::new(0.0, p.height * 0.5, 0.0)),
                )
        })
        .unwrap_or_default()
    });
    set("peca", peca.as_ref());
    peca.forget();
    let muro = Closure::<dyn Fn(u32) -> String>::new(|i: u32| {
        with(|a| {
            a.scene.drawn_wall(i as usize).map_or_else(
                || "null".to_owned(),
                |w| {
                    a.screen_json(Vec3::new(
                        (w.a.0 + w.b.0) * 0.5,
                        w.base + w.height * 0.5,
                        (w.a.1 + w.b.1) * 0.5,
                    ))
                },
            )
        })
        .unwrap_or_default()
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
    fn request(&mut self) {
        if self.raf_pending {
            return;
        }
        self.raf_pending = true;
        let win = &self.win;
        RAF.with(|c| {
            if let Some(cb) = c.borrow().as_ref() {
                let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
            }
        });
    }

    fn chain(&mut self) {
        self.request();
        self.chained = true;
    }

    fn read_size(&mut self) {
        let (w, h) = (
            f64::from(self.canvas.client_width()),
            f64::from(self.canvas.client_height()),
        );
        if (w, h) != self.css {
            self.css = (w, h);
            self.resize = true;
        }
    }

    fn apply_size(&mut self) {
        let dpr = self.win.device_pixel_ratio().max(1.0);
        let (mut w, mut h) = (
            self.css.0 * dpr * self.cfg.scale,
            self.css.1 * dpr * self.cfg.scale,
        );
        if w * h > MAX_PIXELS {
            let k = (MAX_PIXELS / (w * h)).sqrt();
            w *= k;
            h *= k;
        }
        let (w, h) = ((w.round() as i32).max(1), (h.round() as i32).max(1));
        if (w, h) != self.size {
            self.size = (w, h);
            self.canvas.set_width(w as u32);
            self.canvas.set_height(h as u32);
        }
        self.cam.aspect = w as f32 / h as f32;
        self.resize = false;
    }

    /// Põe a peça `i` da cena no ponto, no chão.
    fn put(&mut self, i: usize, cm: (i32, i32)) {
        let foot = self.scene.foot(cm);
        if let Some(p) = self.scene.pieces.get_mut(i) {
            p.cm = cm;
            p.pos = p.lifted(foot);
            self.dirty_inst = true;
        }
    }

    fn index_of(&self, id: u32) -> Option<usize> {
        self.ids.iter().position(|&n| n == id)
    }

    fn selected_id(&self) -> Option<u32> {
        self.scene.selected.and_then(|i| self.ids.get(i).copied())
    }

    fn input(&self, id: &str) -> Option<HtmlInputElement> {
        self.win
            .document()
            .and_then(|d| by_id(&d, id))
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
    }

    fn checked(&self, id: &str) -> bool {
        self.input(id).is_some_and(|i| i.checked())
    }

    /// O que está sob o ponteiro. Com Pôr ou Reposicionar armado, só o chão: o cartão de uma peça na frente não
    /// tapa o lugar.
    fn pick_at(&self, e: &PointerEvent) -> Option<Hit> {
        let (w, h) = (self.css.0.max(1.0), self.css.1.max(1.0));
        let x = (2.0 * f64::from(e.offset_x()) / w - 1.0) as f32;
        let y = (1.0 - 2.0 * f64::from(e.offset_y()) / h) as f32;
        let ray = self.cam.ray(x, y)?;
        if matches!(self.armed, Some(Armed::Place | Armed::Reposition)) {
            let t = self
                .scene
                .regions
                .iter()
                .filter_map(|r| ray_region(&ray, r))
                .fold(None, |best: Option<f32>, t| {
                    Some(best.map_or(t, |b| b.min(t)))
                })?;
            let p = ray.at(t);
            return Some(Hit::Floor {
                x_cm: to_cm(p.x)?,
                z_cm: to_cm(p.z)?,
                y: p.y,
            });
        }
        pick(&self.scene, &ray, self.cam.right())
    }

    fn hover(&mut self, piece: Option<usize>) {
        if self.scene.hovered != piece {
            self.scene.hovered = piece;
            self.dirty_inst = true;
            self.request();
        }
    }

    fn select(&mut self, piece: Option<usize>) {
        if self.scene.selected != piece {
            self.scene.selected = piece;
            self.dirty_inst = true;
            self.route_dirty = true;
            self.refresh_panels();
            self.read_open_note();
            self.request();
        }
    }

    fn say(&mut self, text: String) {
        self.lines.push(text.into());
    }

    fn set_goal(&mut self, goal: Option<Point>) {
        if self.goal != goal {
            self.goal = goal;
            self.route_dirty = true;
            self.request();
        }
    }

    fn toggle_arm(&mut self, what: Armed) {
        let next = (self.armed != Some(what)).then_some(what);
        self.arm(next);
    }

    fn arm(&mut self, what: Option<Armed>) {
        self.armed = what;
        if let Some(doc) = self.win.document() {
            for (id, a) in [
                (ids::PLACE, Armed::Place),
                (ids::REPOSITION, Armed::Reposition),
                (ids::REVEAL, Armed::Reveal),
            ] {
                if let Some(b) = by_id(&doc, id) {
                    let on = if what == Some(a) { "true" } else { "false" };
                    let _ = b.set_attribute("aria-pressed", on);
                }
            }
        }
        self.route_dirty = true;
        self.request();
    }

    /// O caminho até o ponteiro (a busca da régua) e a prévia do motor para o clique ali.
    fn refresh_route(&mut self) {
        if !self.route_dirty || self.anim.is_some() {
            return;
        }
        self.route_dirty = false;
        let piece = self.scene.selected.filter(|_| self.armed.is_none());
        self.route = match (piece, self.goal) {
            (Some(i), Some(g)) => self.board.route_with(&self.scene, i, g, false),
            _ => None,
        };
        self.preview = match (self.armed, self.goal) {
            (Some(Armed::Place), Some(g)) => self
                .new_piece(g)
                .and_then(|p| place_intent(self.table.next_number(), &p))
                .map(|i| m::preview_text(&self.table.preview(&i))),
            (Some(Armed::Reposition), Some(g)) => self
                .selected_id()
                .zip(snap(g))
                .map(|(id, to)| m::preview_text(&self.table.preview(&reposition_intent(id, to)))),
            _ => match (&self.route, self.selected_id()) {
                (Some(route), Some(id)) => floor_intent(&self.table, id, &route.points, false)
                    .map(|i| m::preview_text(&self.table.preview(&i))),
                _ => None,
            },
        };
        let (line, kinds) = self
            .route
            .as_ref()
            .map(|route| self.board.drawn(&self.scene, route))
            .unwrap_or_default();
        self.scene.path = line.clone();
        let (bytes, n) = crate::mesh::paths(&[(line, kinds)], 0.12);
        if let Some(r) = self.r.as_mut() {
            r.set_path(&bytes.0, n);
        }
    }

    /// A peça nova do botão Pôr no ponto: o lado e o dono dos campos ao lado do botão.
    fn new_piece(&self, at: Point) -> Option<NewPiece> {
        let doc = self.win.document()?;
        let side = by_id(&doc, ids::PLACE_SIDE)
            .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
            .map_or(1, |s| s.value().parse().unwrap_or(1));
        let owner_text = self
            .input(ids::PLACE_OWNER)
            .map(|i| i.value())
            .unwrap_or_default();
        let owner = match owner_text.trim().parse::<u32>() {
            Ok(n) => Owner::Player(n),
            Err(_) => Owner::Master,
        };
        Some(NewPiece {
            at: snap(at)?,
            side,
            owner,
            hidden: self.checked(ids::PLACE_HIDDEN),
        })
    }

    /// As rolagens da lista da iniciativa: cada peça fora da luta com o campo da iniciativa preenchido.
    fn rolls(&self) -> Vec<(u32, i32, u8)> {
        let Some(list) = &self.init_el else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for &id in self.ids.iter().filter(|&&id| !self.table.in_clock(id)) {
            let val = |k: &str| {
                list.query_selector(&format!("[data-peca=\"{id}\"] [data-k=\"{k}\"]"))
                    .ok()
                    .flatten()
                    .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                    .map(|i| i.value())
                    .unwrap_or_default()
            };
            if let Ok(init) = val("iniciativa").trim().parse::<i32>() {
                let d6 = val("d6").trim().parse::<u8>().unwrap_or(0);
                out.push((id, init, d6));
            }
        }
        out
    }

    /// Manda a intenção. `moved`: a peça que vai ao destino na tela assim que a intenção sai (e volta se vier a
    /// recusa). Diz se saiu.
    fn send(&mut self, intent: Intent, moved: Option<Walked>) -> bool {
        intent_text(&intent).is_some_and(|text| self.send_text(text, moved))
    }

    fn send_text(&mut self, text: String, moved: Option<Walked>) -> bool {
        if self.waiting.is_some() || self.anim.is_some() {
            // um gesto por vez: o próximo espera a resposta (e as peças pararem), e o registro diz por quê
            self.say("Espere a resposta da mesa antes da próxima ação.".to_owned());
            self.refresh_panels();
            return false;
        }
        let id = request_id(&self.win);
        self.requests.push(id.clone());
        self.sent.push(text.clone());
        self.waiting = Some(Sent {
            moved: moved.map(|(i, from, _)| (i, from)),
            undo: m::undo_target(&text),
        });
        self.mark(Vec::new());
        // a peça só vai ao destino com a intenção já saída: barrada aqui, ela fica onde o motor a tem
        if let Some((i, _, to)) = moved {
            self.put(i, to);
        }
        let pending = self.transport.send(text, id);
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
        let reply = res.and_then(|t| {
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
                if self.apply_events(events, Some(&hash), notices).is_none()
                    && let Some(on_gap) = self.on_gap.clone()
                {
                    on_gap();
                }
            }
            Ok(Reply::Refused { code, phrase }) => {
                // a peça volta para onde estava
                if let Some((i, from)) = sent.moved {
                    self.put(i, from);
                }
                match sent.undo.filter(|_| code == m::NOT_LAST) {
                    Some(seq) => {
                        self.say(self.table.not_last_line(seq));
                        // a mesa pode ter um evento que a tela ainda não tem
                        if let Some(on_gap) = self.on_gap.clone() {
                            on_gap();
                        }
                    }
                    None => self.say(m::refusal_line(&phrase)),
                }
            }
            Err(e) => {
                if let Some((i, from)) = sent.moved {
                    self.put(i, from);
                }
                self.say(format!("Sem resposta da mesa: {e}."));
            }
        }
        self.route_dirty = true;
        self.refresh_panels();
        self.request();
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
            .ids
            .iter()
            .zip(&self.scene.pieces)
            .map(|(&id, p)| (id, p.cm))
            .collect();
        let last = events.last().map(|e| e.seq);
        match self.table.take_fresh(events.clone()) {
            Ok(fresh) => {
                self.notes.book.happened(&fresh);
                let mut notices = self.notes.book.notices(&events, notices);
                let mut marks = Vec::new();
                // o hash da resposta vale para o estado dela: só se compara quando a tela está nele
                if let Some(h) = hash
                    && last == Some(self.table.seq())
                {
                    self.out_of_step = self.table.hash_text() != h;
                }
                for e in &fresh {
                    let (text, because) = self.table.line(e.seq);
                    let kind = if because {
                        LineKind::Because
                    } else {
                        LineKind::Plain
                    };
                    self.lines.push(Line { text, kind });
                    while let Some(i) = notices.iter().position(|n| n.seq == e.seq) {
                        let n = notices.remove(i);
                        self.notice(&n, &mut marks);
                    }
                }
                // os de esbarrões que a tela já tinha: a leitura dos avisos deles falhou antes
                for n in &notices {
                    self.notice(n, &mut marks);
                }
                if self.out_of_step {
                    self.say(
                        "O estado da tela não bate com o do servidor: recarregue a página."
                            .to_owned(),
                    );
                }
                self.rebuild(
                    &before,
                    &fresh.iter().map(|e| e.kind.clone()).collect::<Vec<_>>(),
                );
                if !marks.is_empty() {
                    self.mark(marks);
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

    /// Os eventos que chegaram de fora (o canal, o pulso): só com a tela livre.
    fn on_remote(&mut self, batch: &Batch) -> Fed {
        if self.waiting.is_some() || self.anim.is_some() {
            return Fed::Busy;
        }
        let events = match m::read_events(&batch.events) {
            Ok(v) => v,
            Err(e) => {
                self.say(format!("A tela não abriu o que veio da mesa: {e}."));
                self.refresh_panels();
                return Fed::Failed;
            }
        };
        let done = self.apply_events(events, None, batch.notices.clone());
        self.route_dirty = true;
        self.refresh_panels();
        self.request();
        done.map_or(Fed::Failed, Fed::Applied)
    }

    /// Refaz a cena pelo estado novo, mantendo a escolha e a câmera; quem andou (o Tick, a peça movida) anda na
    /// tela pelo caminho do evento.
    fn rebuild(&mut self, before: &[(u32, (i32, i32))], kinds: &[EventKind]) {
        let chosen = self.selected_id();
        let list: Vec<Art> = self.arts.iter().map(|a| a.art.clone()).collect();
        let (mut scene, ids) = m::scene_of(&self.table, &list);
        scene.selected = chosen.and_then(|id| ids.iter().position(|&n| n == id));
        let doors_changed = kinds.iter().any(|k| matches!(k, EventKind::Door { .. }))
            || kinds
                .iter()
                .any(|k| matches!(k, EventKind::Reverted { .. }));
        // as peças que andam começam de onde estavam
        let mut walks = Vec::new();
        for k in kinds {
            match k {
                EventKind::Moved { piece, path, .. } => {
                    if let Some(i) = ids.iter().position(|n| n == piece) {
                        walks.push(Walk {
                            piece: i,
                            via: path.iter().map(|p| (p.x(), p.y())).collect(),
                        });
                    }
                }
                EventKind::TickClosed { positions, .. } => {
                    for (piece, to) in positions {
                        let from = before.iter().find(|(n, _)| n == piece).map(|(_, c)| *c);
                        if let (Some(i), Some(from)) = (ids.iter().position(|n| n == piece), from) {
                            walks.push(Walk {
                                piece: i,
                                via: vec![from, (to.x(), to.y())],
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        for w in &walks {
            if let Some(&from) = w.via.first() {
                let foot = scene.foot(from);
                if let Some(p) = scene.pieces.get_mut(w.piece) {
                    p.pos = p.lifted(foot);
                }
            }
        }
        self.scene = scene;
        self.ids = ids;
        self.board = Board::new(&self.scene);
        if doors_changed && let Some(r) = self.r.as_mut() {
            r.set_walls(&self.scene);
        }
        if !walks.is_empty() {
            let far = walks
                .iter()
                .map(|w| crate::tick::via_len(&w.via))
                .fold(0.0f32, f32::max)
                / 100.0;
            self.anim = Some(Anim {
                walks,
                started: None,
                ms: f64::from(far / WALK_M_PER_S * 1000.0).max(250.0),
            });
            self.scene.path.clear();
            if let Some(r) = self.r.as_mut() {
                r.set_path(&[], 0);
            }
        }
        self.dirty_inst = true;
    }

    fn step_anim(&mut self, ts: f64) {
        let Some(a) = self.anim.as_mut() else { return };
        let t0 = *a.started.get_or_insert(ts);
        let walked = ((ts - t0) / 1000.0) as f32 * WALK_M_PER_S * 100.0;
        let done = ts - t0 >= a.ms;
        for w in &a.walks {
            let at = if done {
                w.via.last().copied()
            } else {
                Some(crate::tick::at_distance(&w.via, walked))
            };
            let Some(at) = at else { continue };
            let foot = self.scene.foot(at);
            if let Some(p) = self.scene.pieces.get_mut(w.piece) {
                p.pos = p.lifted(foot);
            }
        }
        self.dirty_inst = true;
        if done {
            self.anim = None;
            self.route_dirty = true;
        }
        self.chain();
    }

    /// Os painéis fora do canvas: a escolhida, o Tick, a fita, a lista da iniciativa e o registro.
    fn refresh_panels(&mut self) {
        let chosen = self.selected_id();
        if let Some(el) = &self.selected_el {
            let text = chosen.map_or_else(
                || "Nenhuma peça escolhida.".to_owned(),
                |id| format!("Escolhida: {}.", self.table.label(id)),
            );
            el.set_text_content(Some(&text));
        }
        if let Some(el) = &self.tick_el {
            el.set_text_content(Some(&self.table.board().clock().tick().to_string()));
        }
        if let Some(el) = &self.undo_el {
            let (text, ok) = self.table.undo_preview();
            el.set_text_content(Some(&text));
            let _ = el.set_attribute("data-ok", if ok { "1" } else { "0" });
        }
        if let Some(el) = &self.fita_el {
            let names: Vec<String> = self.ids.iter().map(|&id| self.table.label(id)).collect();
            let cols = m::fita_columns(self.table.board().clock(), &self.ids, FITA_TICKS);
            let now = self.table.board().clock().tick();
            el.set_inner_html(&crate::fita::html(&names, &cols, now, (0, now)));
        }
        if let Some(el) = &self.init_el {
            let out: Vec<u32> = self
                .ids
                .iter()
                .copied()
                .filter(|&id| !self.table.in_clock(id))
                .collect();
            let have = el.get_attribute("data-pecas").unwrap_or_default();
            let want = out.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
            if have != want {
                let mut html = String::new();
                for id in &out {
                    html.push_str(&format!(
                        "<p class=\"mesa-ini\" data-peca=\"{id}\"><span>Peça {id}</span> <label>Iniciativa <input type=\"number\" inputmode=\"numeric\" data-k=\"iniciativa\"></label> <label>1d6 <input type=\"number\" inputmode=\"numeric\" min=\"0\" max=\"6\" data-k=\"d6\" value=\"0\"></label></p>"
                    ));
                }
                if out.is_empty() {
                    html.push_str("<p class=\"muted\">Todas as peças já estão na luta.</p>");
                }
                el.set_inner_html(&html);
                let _ = el.set_attribute("data-pecas", &want);
            }
        }
        self.refresh_log();
        self.refresh_note();
    }

    /// O registro: só as linhas novas entram na página (o leitor de tela diz o que chega), e a primeira delas fica à
    /// vista, ou o primeiro aviso, se veio algum. O texto vai como texto: a anotação é livre.
    fn refresh_log(&mut self) {
        let (Some(el), Some(doc)) = (&self.log_el, self.win.document()) else {
            return;
        };
        let mut first: Option<(bool, HtmlElement)> = None;
        for l in self.lines.get(self.drawn..).unwrap_or_default() {
            let Ok(row) = doc.create_element("span") else {
                return;
            };
            row.set_text_content(Some(&l.text));
            let class = match l.kind {
                LineKind::Plain => "mesa-linha",
                LineKind::Because => "mesa-linha mesa-por-causa",
                LineKind::Notice => "mesa-linha mesa-linha-aviso",
            };
            let _ = row.set_attribute("class", class);
            let _ = el.append_child(&row);
            let notice = l.kind == LineKind::Notice;
            if first.as_ref().is_none_or(|(n, _)| notice && !n)
                && let Ok(row) = row.dyn_into()
            {
                first = Some((notice, row));
            }
        }
        self.drawn = self.lines.len();
        if let Some((_, row)) = first {
            el.set_scroll_top(row.offset_top());
        }
    }

    fn pointer_down(&mut self, e: &PointerEvent) {
        if self.drag.is_some() {
            return;
        }
        let _ = self.canvas.set_pointer_capture(e.pointer_id());
        self.drag = Some(Drag {
            id: e.pointer_id(),
            x: f64::from(e.client_x()),
            y: f64::from(e.client_y()),
            moved: false,
            pan: e.button() == 2 || e.shift_key(),
        });
    }

    fn pointer_move(&mut self, e: &PointerEvent) {
        let Some(mut d) = self.drag.filter(|d| d.id == e.pointer_id()) else {
            let hit = self.pick_at(e);
            self.hover(match hit {
                Some(Hit::Piece(i)) => Some(i),
                _ => None,
            });
            let floor = match hit {
                Some(Hit::Floor { x_cm, z_cm, .. }) => board::point((x_cm, z_cm)),
                _ => None,
            };
            self.set_goal(floor);
            return;
        };
        let (x, y) = (f64::from(e.client_x()), f64::from(e.client_y()));
        let (dx, dy) = ((x - d.x) as f32, (y - d.y) as f32);
        if !d.moved && dx.abs() + dy.abs() < 4.0 {
            return;
        }
        d.moved = true;
        d.x = x;
        d.y = y;
        if d.pan {
            self.cam.pan(dx, dy, self.css.1 as f32);
        } else {
            self.cam.orbit(-dx * 0.006, dy * 0.004);
        }
        self.drag = Some(d);
        self.request();
    }

    /// O clique: na peça, escolhe (ou solta); no chão, o gesto armado (pôr, reposicionar) ou o da peça escolhida
    /// (andar fora da luta, a ordem na luta); no muro, a porta (ou revelar, armado).
    fn pointer_up(&mut self, e: &PointerEvent) {
        let Some(d) = self.drag.filter(|d| d.id == e.pointer_id()) else {
            return;
        };
        self.drag = None;
        if d.moved || e.button() != 0 {
            return;
        }
        match self.pick_at(e) {
            Some(Hit::Piece(i)) if self.armed.is_none() => {
                let next = if self.scene.selected == Some(i) {
                    None
                } else {
                    Some(i)
                };
                self.select(next);
            }
            Some(Hit::Floor { x_cm, z_cm, .. }) => {
                if let Some(g) = board::point((x_cm, z_cm)) {
                    self.floor_click(g);
                }
            }
            Some(Hit::Wall(w)) => self.wall_click(w),
            _ => {}
        }
        self.request();
    }

    fn floor_click(&mut self, g: Point) {
        match self.armed {
            Some(Armed::Place) => {
                if self.ids.len() >= super::gl::MAX_PIECES {
                    self.say(format!(
                        "A tela desenha até {} peças: tire uma antes de pôr outra.",
                        super::gl::MAX_PIECES
                    ));
                    self.refresh_panels();
                    return;
                }
                let number = self.table.next_number();
                if let Some(i) = self.new_piece(g).and_then(|p| place_intent(number, &p)) {
                    self.arm(None);
                    self.send(i, None);
                }
            }
            Some(Armed::Reposition) => {
                if let (Some(id), Some(to)) = (self.selected_id(), snap(g)) {
                    self.arm(None);
                    self.send(reposition_intent(id, to), None);
                }
            }
            Some(Armed::Reveal) => {}
            None => {
                let Some(i) = self.scene.selected else { return };
                let Some(id) = self.ids.get(i).copied() else {
                    return;
                };
                let route = self
                    .board
                    .route_with(&self.scene, i, g, false)
                    .map(|r| r.points)
                    .unwrap_or_default();
                let Some(intent) = floor_intent(&self.table, id, &route, false) else {
                    return;
                };
                // fora da luta, a peça vai ao destino quando a intenção sai; volta se vier a recusa
                let moved = match (&intent, self.scene.pieces.get(i)) {
                    (Intent::Move { route, .. }, Some(p)) => {
                        route.last().map(|to| (i, p.cm, (to.x(), to.y())))
                    }
                    _ => None,
                };
                self.send(intent, moved);
            }
        }
    }

    fn wall_click(&mut self, wall: usize) {
        let reveal = self.armed == Some(Armed::Reveal);
        if reveal {
            self.arm(None);
        }
        let open = self
            .table
            .board()
            .doors()
            .get(wall)
            .map(|d| d.state == DoorState::Open);
        self.send(door_intent(self.selected_id(), wall, open, reveal), None);
    }

    fn uploads(&mut self) -> bool {
        let Some(r) = self.r.as_mut() else {
            return false;
        };
        let mut n = 0;
        while n < 2 {
            if self.art_queue.is_empty() {
                break;
            }
            let i = self.art_queue.remove(0);
            if let Some(Some(bmp)) = self.art_bmp.get(i as usize) {
                let _ = r.upload_art(i, bmp);
                self.dirty_inst = true;
            }
            n += 1;
        }
        r.finish_arts();
        !self.art_queue.is_empty()
    }

    fn frame(&mut self, ts: f64) {
        self.raf_pending = false;
        self.chained = false;
        if self.resize {
            self.apply_size();
        }
        let status = match self.r.as_mut() {
            Some(r) => r.ready(&self.scene),
            None => return,
        };
        match status {
            Ok(true) => {}
            Ok(false) => {
                self.chain();
                return;
            }
            Err(e) => {
                show_error(self.error_el.as_ref(), &e);
                self.r = None;
                return;
            }
        }
        let pending = self.uploads();
        self.step_anim(ts);
        self.refresh_route();
        let Some(r) = self.r.as_mut() else { return };
        if self.dirty_inst {
            r.update_instances(&self.scene, None, &self.notes.bands(&self.ids));
            self.dirty_inst = false;
        }
        let (w, h) = self.size;
        if let Err(e) = r.draw(&self.cam, w, h) {
            show_error(self.error_el.as_ref(), &e);
        }
        let _ = r.gl.take();
        self.place_labels();
        self.place_marks();
        self.place_ruler();
        if pending {
            self.chain();
        }
    }

    fn px(&self, x: f32, y: f32) -> (f64, f64) {
        (
            ((f64::from(x) * 0.5 + 0.5) * self.css.0).round(),
            ((0.5 - f64::from(y) * 0.5) * self.css.1).round(),
        )
    }

    fn place_labels(&self) {
        let mut shown = [self.scene.selected, None];
        if self.scene.hovered != self.scene.selected {
            shown[1] = self.scene.hovered;
        }
        for (el, piece) in self.labels.iter().zip(shown) {
            let at = piece.and_then(|i| self.scene.pieces.get(i)).and_then(|p| {
                let top = p.pos + Vec3::new(0.0, p.height + 0.12, 0.0);
                self.cam.project(top).map(|s| (s, p.name.as_str()))
            });
            let Some(((x, y), name)) = at else {
                el.set_hidden(true);
                continue;
            };
            let (px, py) = self.px(x, y);
            if el.get_attribute("data-nome").as_deref() != Some(name) {
                let _ = el.set_attribute("data-nome", name);
            }
            let _ = el.style().set_property(
                "transform",
                &format!("translate({}px, {}px)", fixed(px, 0), fixed(py, 0)),
            );
            el.set_hidden(false);
        }
    }

    /// A régua: o caminho desenhado e, no ponto de chegada, a prévia do motor.
    fn place_ruler(&self) {
        let Some(el) = &self.ruler_el else { return };
        let at = match (&self.preview, self.anim.is_none()) {
            (Some((text, ok)), true) => {
                let end = self
                    .scene
                    .path
                    .last()
                    .copied()
                    .or_else(|| self.goal.map(|g| self.scene.foot((g.x(), g.y()))));
                end.and_then(|p| self.cam.project(p))
                    .map(|s| (s, text, *ok))
            }
            _ => None,
        };
        let Some(((x, y), text, ok)) = at else {
            el.set_hidden(true);
            return;
        };
        let (px, py) = self.px(x, y);
        if el.get_attribute("data-nome").as_deref() != Some(text.as_str()) {
            let _ = el.set_attribute("data-nome", text);
        }
        let _ = el.set_attribute("data-ok", if ok { "1" } else { "0" });
        el.set_hidden(false);
        let half = f64::from(el.offset_width()) * 0.5;
        let px = if self.css.0 > 2.0 * half {
            px.max(half).min(self.css.0 - half)
        } else {
            self.css.0 * 0.5
        };
        let _ = el.style().set_property(
            "transform",
            &format!("translate({}px, {}px)", fixed(px, 0), fixed(py, 0)),
        );
    }

    fn screen_json(&self, p: Vec3) -> String {
        self.cam.project(p).map_or_else(
            || "null".to_owned(),
            |(x, y)| {
                format!(
                    "[{},{}]",
                    fixed((f64::from(x) * 0.5 + 0.5) * self.css.0, 1),
                    fixed((0.5 - f64::from(y) * 0.5) * self.css.1, 1)
                )
            },
        )
    }

    /// O estado da tela em JSON, para a P2.
    fn state(&self) -> String {
        let q = m::json_quoted;
        let list = |items: Vec<String>| format!("[{}]", items.join(","));
        let b = self.table.board();
        let pieces = self
            .ids
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                let p = self.table.piece(id)?;
                let s = self.scene.pieces.get(i)?;
                Some(format!(
                    "{{\"id\":{id},\"pos\":[{},{}],\"tela\":[{},{}],\"escondida\":{},\"aliada\":{},\"lado\":{},\"naLuta\":{}}}",
                    p.pos.x(),
                    p.pos.y(),
                    fixed(f64::from(s.pos.x) * 100.0, 0),
                    fixed(f64::from(s.pos.z) * 100.0, 0),
                    self.table.hidden(id),
                    self.table.ally(id).map_or("null", |v| if v { "\"com intenções\"" } else { "\"sem intenções\"" }),
                    p.side,
                    self.table.in_clock(id)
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
        let preview = self.preview.as_ref().map_or_else(
            || "null".to_owned(),
            |(t, ok)| format!("{{\"texto\":{},\"ok\":{ok}}}", q(t)),
        );
        let opt = |v: Option<String>| v.unwrap_or_else(|| "null".to_owned());
        format!(
            "{{\"sob\":{},\"pronto\":{},\"desenho\":{},\"hash\":{},\"seq\":{},\"tick\":{},\"pecas\":{},\"portas\":{},\"escolhida\":{},\"armado\":{},\"previa\":{},\"rota\":{},\"esperando\":{},\"animando\":{},\"foraDePasso\":{},\"desfazivel\":{},\"hashRefeito\":{},\"previaDesfazer\":{},\"intencoes\":{},\"respostas\":{},\"pedidos\":{},\"registro\":{},\"destacadas\":{}}}",
            opt(self
                .scene
                .hovered
                .and_then(|i| self.ids.get(i))
                .map(u32::to_string)),
            true,
            self.r.is_some(),
            q(&self.table.hash_text()),
            b.seq(),
            b.clock().tick(),
            list(pieces),
            list(doors),
            opt(self.selected_id().map(|v| v.to_string())),
            opt(self.armed.map(|a| q(a.name()))),
            preview,
            opt(self.route.as_ref().map(|r| list(
                r.points
                    .iter()
                    .map(|p| format!("[{},{}]", p.x(), p.y()))
                    .collect()
            ))),
            self.waiting.is_some(),
            self.anim.is_some(),
            self.out_of_step,
            opt(self.table.last_valid().map(|v| v.to_string())),
            opt(self.table.replayed_hash().map(|h| q(&h))),
            q(&self.table.undo_preview().0),
            list(self.sent.iter().map(|t| q(t)).collect()),
            list(self.replies.iter().map(|t| q(t)).collect()),
            list(self.requests.iter().map(|t| q(t)).collect()),
            list(self.lines.iter().map(|l| q(&l.text)).collect()),
            list(self.notes.marked.iter().map(u32::to_string).collect()),
        )
    }
}

/// O id do pedido: um UUID v4 em minúsculas (o `crypto.randomUUID()` do navegador), como a função `mesa-intencao`
/// exige para reconhecer o pedido repetido. Sem ele (fora de contexto seguro), monta um v4 pelo `Math.random`.
fn request_id(win: &Window) -> String {
    let from_crypto = Reflect::get(win, &JsValue::from_str("crypto"))
        .ok()
        .and_then(|c| {
            let f = Reflect::get(&c, &JsValue::from_str("randomUUID"))
                .ok()?
                .dyn_into::<js_sys::Function>()
                .ok()?;
            f.call0(&c).ok()?.as_string()
        })
        .map(|t| t.to_ascii_lowercase())
        .filter(|t| m::is_uuid(t));
    from_crypto.unwrap_or_else(|| {
        let hex = |n: usize| -> String {
            (0..n)
                .map(|_| {
                    let d = (js_sys::Math::random() * 16.0) as u32 & 15;
                    char::from_digit(d, 16).unwrap_or('0')
                })
                .collect()
        };
        let variant =
            char::from_digit(8 + ((js_sys::Math::random() * 4.0) as u32 & 3), 16).unwrap_or('8');
        format!(
            "{}-{}-4{}-{variant}{}-{}",
            hex(8),
            hex(4),
            hex(3),
            hex(3),
            hex(12)
        )
    })
}
