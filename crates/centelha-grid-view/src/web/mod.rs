//! O desenho no navegador: o contexto WebGL2, o laço sob demanda, a câmera pelo ponteiro, o clique por raio, as
//! imagens, a perda de contexto e a qualidade automática. E mover (fatia 2): com uma peça escolhida, o caminho
//! fantasma até o ponteiro e a régua, do motor; sobre outra peça, o lado do ataque, do motor. E o Tick (fatia 3):
//! o clique no chão (ou, no modo de encontro ou de seguir, em outra peça) guarda a ordem da peça escolhida; o botão
//! Tick manda todas as ordens ao `resolve_tick` do motor e anima o resultado; as áreas mostram quem pegam, com a
//! faixa do motor.
//!
//! Desenho sob demanda (pesquisa 13, §4.1): um só `requestAnimationFrame` guardado; um quadro só sai quando a
//! câmera, uma peça, uma imagem ou uma animação muda. Com a cena parada, nenhum quadro.
//!
//! Parâmetros pela barra de endereço (tarefa G003, item 7): `pecas` (30 ou 60), `camada` (256 ou 512), `aa` (0,
//! `contexto`, 2 ou 4), `aniso` (1 a 16), `escala` (a resolução interna, de 0,25 a 1), `mapa` (`inteiro` ou
//! `ladrilhos`). E `teste=cartao`, a cena do teste de imagem da P2 (um cartão só, de frente).

#[cfg(feature = "mesa")]
mod drawer;
mod fita;
mod full;
mod gl;
mod measure;
mod shaders;

use std::cell::RefCell;
use std::collections::VecDeque;

use js_sys::{Array, Object, Promise, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    AddEventListenerOptions, Blob, Document, Element, HtmlCanvasElement, HtmlElement, ImageBitmap,
    ImageBitmapOptions, Performance, PointerEvent, PremultiplyAlpha, ResizeObserver, ResizeQuality,
    Response, UrlSearchParams, WebGl2RenderingContext as G, WebGlContextAttributes,
    WebGlPowerPreference, WheelEvent, Window,
};

use centelha_grid::ground::Support;

use self::gl::{Aa, Renderer};
use crate::board::{self, Board, Route};
use crate::camera::{Camera, FOV_DEG, radians};
use centelha_grid::map::OpeningKind;

use crate::doors::{self, Doors, Note};
use crate::elevation;
use crate::ids;
use crate::json;
use crate::math::Vec3;
use crate::num::fixed;
use crate::pick::{Hit, pick};
use crate::sala;
use crate::scene::{self, Art, FRAME, Scene};
use crate::strike;
use crate::tick::{self as ticks, AreaHit, Move, Plan, Plans, Tool};
use crate::vision::{self, Vision};

/// O teto de pixels do desenho (1920 × 1080): acima disso, o canvas é desenhado menor e esticado.
const MAX_PIXELS: f64 = 1920.0 * 1080.0;
/// A qualidade automática: numa janela de 2 s com a cena mexendo, mais de 5% dos quadros acima de 20 ms baixa
/// a resolução para 75% e tira o antisserrilhado próprio.
const QUALITY_WINDOW_MS: f64 = 2000.0;
const QUALITY_SLOW_MS: f64 = 20.0;
const QUALITY_SLOW_SHARE: f64 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Config {
    pub(crate) pieces: usize,
    pub(crate) layer: i32,
    pub(crate) aa: Aa,
    pub(crate) aniso: f32,
    pub(crate) scale: f64,
    pub(crate) tiles: bool,
    pub(crate) test_card: bool,
    /// `medir=curto`: o roteiro em segundos, para conferir o botão sem esperar minuto e meio.
    pub(crate) short: bool,
    /// A cena: a sala de teste (padrão), a de carga (`cena=carga`, a da medida) ou a sala com o mapa quebrado
    /// (`cena=quebrada`, a prova da mensagem de erro).
    pub(crate) stage: Stage,
    /// `webgl=0`: a página faz de conta que o navegador não abriu o WebGL2 (a prova da fita sem o tabuleiro).
    pub(crate) no_gl: bool,
}

/// Qual cena a página abre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    Room,
    Load,
    Broken,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Self::Room => "sala",
            Self::Load => "carga",
            Self::Broken => "quebrada",
        }
    }
}

fn config(search: &str) -> Config {
    let q = UrlSearchParams::new_with_str(search).ok();
    let get = |k: &str| q.as_ref().and_then(|q| q.get(k)).unwrap_or_default();
    let pieces = if get("pecas") == "60" { 60 } else { 30 };
    let layer = match get("camada").as_str() {
        "256" => 256,
        "512" => 512,
        _ if pieces > 32 => 256,
        _ => 512,
    };
    let aa = match get("aa").as_str() {
        "0" => Aa::Off,
        "2" => Aa::Msaa(2),
        "4" => Aa::Msaa(4),
        _ => Aa::Context,
    };
    // `parseFloat` do navegador, e não `str::parse`: a leitura de número do `core` pesa uns 8 KB.
    let number = |k: &str, default: f64| {
        let v = js_sys::parse_float(&get(k).replace(',', "."));
        if v.is_finite() { v } else { default }
    };
    let aniso = number("aniso", 4.0) as f32;
    let scale = f64::from(crate::math::clamp(number("escala", 1.0) as f32, 0.25, 1.0));
    Config {
        pieces,
        layer,
        aa,
        aniso,
        scale,
        tiles: get("mapa") == "ladrilhos",
        test_card: get("teste") == "cartao",
        short: get("medir") == "curto",
        no_gl: get("webgl") == "0",
        stage: match get("cena").as_str() {
            "carga" => Stage::Load,
            "quebrada" => Stage::Broken,
            _ => Stage::Room,
        },
    }
}

/// Uma ilustração da página: o endereço e o tamanho original.
#[derive(Debug, Clone)]
struct ArtSrc {
    src: String,
    art: Art,
    /// O Raciocínio, a Prontidão e a Destreza da criatura do bestiário, para a ordem de declaração (G019).
    key: Option<[i32; 3]>,
}

/// As peças andando o resultado de um Tick: cada uma pelas dobras que o motor andou, de onde estava até onde ele
/// a pôs, todas juntas, a [`WALK_M_PER_S`].
#[derive(Debug, Clone)]
struct Anim {
    moves: Vec<Move>,
    started: Option<f64>,
    ms: f64,
}

/// A velocidade das peças andando na tela, em metros por segundo (só o desenho: o motor já decidiu onde param).
const WALK_M_PER_S: f32 = 4.0;

/// A ordem que o clique em outra peça dá (a escolha do modo na barra): ir até o chão clicado é sempre o clique no
/// chão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Go,
    Approach,
    Follow,
}

#[derive(Debug, Clone, Copy)]
struct Drag {
    id: i32,
    x: f64,
    y: f64,
    moved: bool,
    pan: bool,
    /// O segundo dedo no tabuleiro, com o lugar dele: os dois fazem a pinça.
    second: Option<(i32, f64, f64)>,
}

impl Drag {
    fn start(e: &PointerEvent) -> Self {
        Self {
            id: e.pointer_id(),
            x: f64::from(e.client_x()),
            y: f64::from(e.client_y()),
            moved: false,
            pan: e.button() == 2 || e.shift_key(),
            second: None,
        }
    }

    /// Outro dedo desceu. Diz se é o segundo; daí em diante o gesto não é clique.
    fn join(&mut self, e: &PointerEvent) -> bool {
        if self.second.is_some() || e.pointer_type() != "touch" {
            return false;
        }
        self.second = Some((
            e.pointer_id(),
            f64::from(e.client_x()),
            f64::from(e.client_y()),
        ));
        self.moved = true;
        true
    }

    /// O ponteiro `id` é deste gesto.
    fn has(&self, id: i32) -> bool {
        self.id == id || self.second.is_some_and(|s| s.0 == id)
    }

    /// Com os dois dedos no tabuleiro, leva a câmera pela pinça. Diz se foi.
    fn pinch(&mut self, e: &PointerEvent, cam: &mut Camera, screen_h: f32) -> bool {
        let Some((id, x, y)) = self.second else {
            return false;
        };
        let to = (f64::from(e.client_x()), f64::from(e.client_y()));
        if e.pointer_id() == id {
            cam.pinch((self.x, self.y), (x, y), to, screen_h);
            self.second = Some((id, to.0, to.1));
        } else if e.pointer_id() == self.id {
            cam.pinch((x, y), (self.x, self.y), to, screen_h);
            (self.x, self.y) = to;
        } else {
            return false;
        }
        true
    }
}

/// Os momentos da abertura e da perda de contexto (ms do `performance.now()`).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Times {
    pub(crate) first_frame: Option<f64>,
    pub(crate) map_full: Option<f64>,
    pub(crate) arts_full: Option<f64>,
    pub(crate) linked: Option<f64>,
    restored_at: Option<f64>,
    pub(crate) restored_ms: Option<f64>,
    /// A abertura por partes, em ms: a cena, o contexto, o desenhista e o resto do `start`.
    pub(crate) start: [f64; 4],
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Stats {
    pub(crate) frames: u64,
    pub(crate) calls: u32,
    pub(crate) draws: u32,
    pub(crate) cpu_ms: f64,
}

struct App {
    cfg: Config,
    win: Window,
    perf: Performance,
    canvas: HtmlCanvasElement,
    labels: Vec<HtmlElement>,
    /// A etiqueta da faixa de voo de cada peça (G011), escondida no chão, e a faixa de cada uma, do motor.
    band_els: Vec<HtmlElement>,
    bands: Vec<centelha_grid::elevation::FlightBand>,
    /// A escolhida está em terreno alto contra a peça sob o ponteiro (do motor), quando há as duas.
    high: Option<bool>,
    /// O alcance e a cobertura da escolhida contra a peça sob o ponteiro (G013, do motor), quanto a última consulta
    /// levou, em ms, e quantas consultas houve: a cobertura roda por consulta, não por quadro.
    target: Option<strike::Target>,
    target_ms: f64,
    target_queries: u32,
    quality_el: Option<Element>,
    step_el: Option<Element>,
    numbers_el: Option<Element>,
    error_el: Option<HtmlElement>,
    scene: Scene,
    cam: Camera,
    arts: Vec<ArtSrc>,
    map_src: String,
    ctx: Option<G>,
    r: Option<Renderer>,
    software: bool,
    map_bmp: Option<ImageBitmap>,
    map_tiles: VecDeque<(ImageBitmap, i32, i32)>,
    map_alloc: bool,
    art_bmp: Vec<Option<ImageBitmap>>,
    art_queue: VecDeque<u32>,
    raf_pending: bool,
    chained: bool,
    last_ts: f64,
    dirty_inst: bool,
    drag: Option<Drag>,
    spin: Option<f32>,
    css: (f64, f64),
    size: (i32, i32),
    resize: bool,
    scale: f64,
    quality: u8,
    win_start: f64,
    win_frames: u32,
    win_slow: u32,
    /// O último quadro ainda subia textura (a qualidade automática não conta esses quadros).
    loading: bool,
    stats: Stats,
    times: Times,
    meas: Option<measure::Run>,
    card_rect: Option<[f64; 4]>,
    /// O tabuleiro do motor (muros, beiras, terreno difícil) e a grade da busca.
    board: Board,
    /// Quem vê quem e a névoa, do `Sight` do motor (G007).
    vision: Vision,
    /// Quanto a última conta da visão levou (ao abrir ou depois do Tick), em ms, e quantas vezes ela rodou depois
    /// de abrir.
    vision_ms: f64,
    vision_moves: u32,
    /// O ponto do chão sob o ponteiro, em cm do motor.
    goal: Option<centelha_grid::Point>,
    /// O caminho até `goal` com o que o motor disse; refeito no próximo quadro quando `route_dirty`.
    route: Option<Route>,
    route_dirty: bool,
    /// O lado do ataque da escolhida contra a peça sob o ponteiro (do motor) e o setor marcado no anel dela.
    side: Option<centelha_grid::Side>,
    /// As ordens guardadas, por peça, até o Tick.
    plans: Plans,
    anim: Option<Anim>,
    /// Quantas ordens a pessoa deu.
    orders: u32,
    /// O desenho das ordens guardadas mudou (refeito no próximo quadro, com o caminho fantasma).
    plans_dirty: bool,
    mode: Mode,
    /// A ferramenta de área ligada, o último ponto do chão sob o ponteiro e o que a área pega (do motor).
    tool: Option<Tool>,
    aim: Option<centelha_grid::Point>,
    area_hits: Vec<AreaHit>,
    /// A origem da área desenhada: o centro da Explosão ou a frente de quem lança (R70), de onde o muro tapa.
    area_origin: Option<centelha_grid::Point>,
    area_dirty: bool,
    /// "Saltar para baixo" ligado: a régua e a ordem de ir saltam a descida que barra (G011).
    jump: bool,
    jump_el: Option<Element>,
    plummet_el: Option<Element>,
    as_player_el: Option<Element>,
    reveal_el: Option<Element>,
    /// Quantas vezes as portas mudaram as listas do motor, e quanto levou a última vez, em ms (G015).
    door_changes: u32,
    door_ms: f64,
    /// "Revelar a porta" armado: o próximo clique num muro é o Mestre revelando aquela porta (G021).
    reveal_armed: bool,
    /// O registro do Tick: as notas de porta desde o último Tick (G021), o texto do último Tick (quedas e
    /// recusas) e a última recusa de porta; e as quedas do último Tick (peça, cm).
    log_el: Option<Element>,
    door_notes: Vec<Note>,
    tick_text: String,
    door_refusal: String,
    /// O último Tick fechou as notas de porta: a próxima mudança começa o registro de novo.
    notes_closed: bool,
    falls: Vec<(usize, i32)>,
    ruler_el: Option<HtmlElement>,
    /// Quanto levou a última conta do caminho (a busca, o esticar e o motor), em ms, e a maior até agora.
    route_ms: (f64, f64),
}

/// O quadro: um só, guardado para sempre (nenhuma alocação por quadro).
type FrameCb = Closure<dyn FnMut(f64)>;

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static RAF: RefCell<Option<FrameCb>> = const { RefCell::new(None) };
}

/// Mexe no estado do desenho. Nenhuma função chamada daqui chama `with` de novo.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f))
}

/// O foco que não rola a página.
fn stay_still() -> web_sys::FocusOptions {
    let still = web_sys::FocusOptions::new();
    still.set_prevent_scroll(true);
    still
}

fn by_id(doc: &Document, id: &str) -> Option<Element> {
    doc.get_element_by_id(id)
}

/// Quando a pessoa recarregou pelo aviso, para ele dizer mais se voltar logo; e por quanto tempo isso vale, em segundos.
#[cfg(feature = "mesa")]
const RELOADED_KEY: &str = "rs:recarregou";
#[cfg(feature = "mesa")]
const RELOADED_S: u32 = 900;

/// O relógio em segundos inteiros: ler e escrever um número com casas pesaria 12 KB em cada pacote.
#[cfg(feature = "mesa")]
fn now_seconds() -> u32 {
    (js_sys::Date::now() / 1000.0) as u32
}

#[cfg(feature = "mesa")]
fn session_store() -> Option<web_sys::Storage> {
    web_sys::window()?.session_storage().ok()?
}

/// A pessoa recarregou pelo aviso há pouco.
#[cfg(feature = "mesa")]
fn just_reloaded() -> bool {
    session_store()
        .and_then(|s| s.get_item(RELOADED_KEY).ok()?)
        .and_then(|t| t.parse::<u32>().ok())
        .is_some_and(|t| now_seconds().saturating_sub(t) < RELOADED_S)
}

/// Prende à janela o aviso `id` da página com o que só recarregar resolve (`text`) e o botão. Diz se o aviso é novo.
#[cfg(feature = "mesa")]
fn tell_reload(doc: &Document, id: &str, text: &str) -> bool {
    let Some(e) = by_id(doc, id).filter(|e| !e.has_attribute("data-antiga")) else {
        return false;
    };
    e.set_text_content(Some(text));
    if just_reloaded() {
        let more = format!(" {}", crate::unread::OLD_PAGE_AGAIN);
        let _ = e.append_with_str_1(&more);
    }
    if let Ok(b) = doc.create_element("button") {
        let _ = b.set_attribute("type", "button");
        let _ = b.set_attribute("class", "btn mini");
        b.set_text_content(Some("Recarregar"));
        listen(b.as_ref(), "click", true, |_: web_sys::Event| {
            if let Some(s) = session_store() {
                let _ = s.set_item(RELOADED_KEY, &now_seconds().to_string());
            }
            if let Some(w) = web_sys::window() {
                let _ = w.location().reload();
            }
        });
        let _ = e.append_child(&b);
    }
    let _ = e.set_attribute("data-antiga", "");
    let _ = e.remove_attribute("hidden");
    true
}

/// Chama `f` cada vez que a página termina de carregar fontes.
#[cfg(any(feature = "mestre", feature = "jogador"))]
fn on_fonts(canvas: &HtmlCanvasElement, f: fn()) {
    if let Some(doc) = canvas.owner_document() {
        let fonts = doc.fonts();
        listen(
            fonts.as_ref(),
            "loadingdone",
            true,
            move |_: web_sys::Event| f(),
        );
    }
}

fn listen<E: wasm_bindgen::convert::FromWasmAbi + 'static>(
    target: &web_sys::EventTarget,
    name: &str,
    passive: bool,
    f: impl FnMut(E) + 'static,
) {
    let cb = Closure::<dyn FnMut(E)>::new(f);
    let opts = AddEventListenerOptions::new();
    opts.set_passive(passive);
    let _ = target.add_event_listener_with_callback_and_add_event_listener_options(
        name,
        cb.as_ref().unchecked_ref(),
        &opts,
    );
    // Os ouvintes vivem enquanto a página: a página não tem outra tela para trocar.
    cb.forget();
}

/// O segundo dedo no tabuleiro é da pinça: sem isto, no celular, o navegador o tomaria para rolar a página, que é o que faz
/// um dedo só. É pelo Safari, e lá não foi provado: o Chrome já deixa os dois dedos com a página.
fn keep_pinch(canvas: &HtmlCanvasElement) {
    for name in ["touchstart", "touchmove"] {
        listen(canvas.as_ref(), name, false, |e: web_sys::Event| {
            let two = Reflect::get(&e, &"touches".into())
                .and_then(|t| Reflect::get(&t, &"length".into()))
                .is_ok_and(|n| n.as_f64() > Some(1.0));
            if two && e.cancelable() {
                e.prevent_default();
            }
        });
    }
}

/// Liga o desenho na página `grid/`. Sem WebGL2, mostra o aviso e para.
pub fn start() {
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    let Some(canvas) =
        by_id(&doc, ids::CANVAS).and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
    else {
        return;
    };
    let Some(perf) = win.performance() else {
        return;
    };
    let t0 = perf.now();
    let cfg = config(&win.location().search().unwrap_or_default());
    let error_el = by_id(&doc, ids::ERROR).and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let (mut map_src, arts, weapons) = page_data(&doc);
    let list: Vec<Art> = arts.iter().map(|a| a.art.clone()).collect();
    let scene = if cfg.test_card {
        arts.first()
            .map_or_else(|| scene::fixed(0, &[]), |a| scene::single_card(&a.art))
    } else if cfg.stage == Stage::Load {
        scene::fixed(cfg.pieces, &list)
    } else {
        // A sala de teste (G008): o mapa do motor; o mapa quebrado só para a prova da mensagem.
        let text = if cfg.stage == Stage::Broken {
            sala::MAP_JSON.replace("\"tapa\": true", "\"tapa\": 0")
        } else {
            sala::MAP_JSON.to_owned()
        };
        match sala::from_json(&text, &list) {
            Ok(s) => {
                // a sala não tem imagem: o chão fica na cor de base
                map_src.clear();
                s
            }
            Err(msg) => {
                if let Some(e) = &error_el {
                    e.set_text_content(Some(&msg));
                    e.set_hidden(false);
                }
                return;
            }
        }
    };
    let layers = if cfg.test_card {
        1
    } else {
        arts.len().min(scene.pieces.len())
    };
    let mut cam = Camera::new(scene.width, scene.height, 1.6);
    if cfg.test_card
        && let Some(p) = scene.pieces.first()
    {
        // De frente e na altura do meio do cartão: o retângulo da ilustração sai retângulo na tela.
        cam.pitch = 0.0;
        cam.yaw = 0.0;
        cam.target = p.pos + Vec3::new(0.0, p.height * 0.5, 0.0);
        cam.distance = (p.height * 0.5) / libm::tanf(radians(FOV_DEG) * 0.5) / 0.8;
    }

    // a fita do tempo antes do desenho: o relógio não depende do tabuleiro (G017)
    fita::start(
        &doc,
        weapons,
        scene.pieces.iter().map(|p| p.name.clone()).collect(),
        scene
            .pieces
            .iter()
            .map(|p| {
                usize::try_from(p.layer)
                    .ok()
                    .and_then(|l| arts.get(l))
                    .and_then(|a| a.key)
            })
            .collect(),
    );
    let t1 = perf.now();
    let (ctx, software) = match context(&canvas, cfg) {
        Some(c) => c,
        None => {
            // o texto do aviso já está no HTML do servidor (G022)
            if let Some(e) = &error_el {
                e.set_hidden(false);
            }
            fita::without_board(&doc);
            return;
        }
    };
    let t2 = perf.now();
    // A visão do motor (G007): o tabuleiro e a visão vêm antes do desenhista, que já sobe a névoa dela.
    let mut board = Board::new(&scene);
    let tv = perf.now();
    let vision = Vision::new(&scene, &board);
    let vision_ms = perf.now() - tv;
    board.set_seen(0, vision.seen_by(0));
    board.set_seen(1, vision.seen_by(1));
    let fog_now = vision.fog();
    let r = match Renderer::new(
        ctx.clone(),
        &scene,
        cfg.layer,
        layers,
        cfg.aa,
        cfg.aniso,
        &fog_now,
    ) {
        Ok(r) => Some(r),
        Err(e) => {
            show_error(error_el.as_ref(), &e);
            None
        }
    };
    let t3 = perf.now();
    let labels = ids::LABELS
        .iter()
        .filter_map(|id| by_id(&doc, id).and_then(|e| e.dyn_into::<HtmlElement>().ok()))
        .collect();
    let n_arts = layers;
    // uma etiqueta de faixa por peça, junto dos rótulos, escondida até a peça voar
    let holder = by_id(&doc, ids::LABELS[0]).and_then(|e| e.parent_element());
    let band_els: Vec<HtmlElement> = (0..scene.pieces.len())
        .filter_map(|i| {
            let el = doc.create_element("span").ok()?;
            el.set_class_name("grid-rotulo grid-faixa");
            let _ = el.set_attribute("data-peca", &i.to_string());
            let el = el.dyn_into::<HtmlElement>().ok()?;
            el.set_hidden(true);
            holder.as_ref()?.append_child(&el).ok()?;
            Some(el)
        })
        .collect();
    let bands = (0..scene.pieces.len())
        .map(|i| elevation::band(&scene, &board, i))
        .collect();
    let app = App {
        cfg,
        win: win.clone(),
        perf: perf.clone(),
        canvas: canvas.clone(),
        labels,
        band_els,
        bands,
        high: None,
        target: None,
        target_ms: 0.0,
        target_queries: 0,
        quality_el: by_id(&doc, ids::QUALITY),
        step_el: by_id(&doc, ids::STEP),
        numbers_el: by_id(&doc, ids::NUMBERS),
        error_el,
        scene,
        cam,
        arts,
        map_src,
        ctx: Some(ctx),
        r,
        software,
        map_bmp: None,
        map_tiles: VecDeque::new(),
        map_alloc: false,
        art_bmp: vec![None; n_arts],
        art_queue: VecDeque::new(),
        raf_pending: false,
        chained: false,
        last_ts: 0.0,
        dirty_inst: false,
        drag: None,
        spin: None,
        css: (0.0, 0.0),
        size: (0, 0),
        resize: true,
        scale: cfg.scale,
        quality: 0,
        win_start: 0.0,
        win_frames: 0,
        win_slow: 0,
        loading: true,
        stats: Stats::default(),
        times: Times::default(),
        meas: None,
        card_rect: None,
        board,
        vision,
        vision_ms,
        vision_moves: 0,
        goal: None,
        route: None,
        route_dirty: false,
        side: None,
        plans: Vec::new(),
        anim: None,
        orders: 0,
        plans_dirty: false,
        mode: Mode::Go,
        tool: None,
        aim: None,
        area_hits: Vec::new(),
        area_origin: None,
        area_dirty: false,
        jump: false,
        jump_el: by_id(&doc, ids::JUMP),
        plummet_el: by_id(&doc, ids::PLUMMET),
        as_player_el: by_id(&doc, ids::AS_PLAYER),
        reveal_el: by_id(&doc, ids::REVEAL),
        door_changes: 0,
        door_ms: 0.0,
        reveal_armed: false,
        log_el: by_id(&doc, ids::LOG),
        door_notes: Vec::new(),
        tick_text: String::new(),
        door_refusal: String::new(),
        notes_closed: false,
        falls: Vec::new(),
        ruler_el: by_id(&doc, ids::RULER).and_then(|e| e.dyn_into::<HtmlElement>().ok()),
        route_ms: (0.0, 0.0),
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    RAF.with(|c| {
        *c.borrow_mut() = Some(Closure::new(|ts: f64| {
            with(|a| a.frame(ts));
        }));
    });
    with(|a| {
        a.read_size();
        a.show_quality();
        a.request();
    });
    wire(&doc, &canvas);
    keep_pinch(&canvas);
    full::mount(&doc, ids::STAGE);
    measure::observe_long_frames();
    expose(&win);
    load(cfg);
    let t4 = perf.now();
    with(|a| a.times.start = [t1 - t0, t2 - t1, t3 - t2, t4 - t3]);
}

fn show_error(el: Option<&HtmlElement>, e: &JsValue) {
    if let Some(el) = el {
        el.set_text_content(Some(&format!(
            "O desenho parou: {}",
            e.as_string().unwrap_or_default()
        )));
        el.set_hidden(false);
    }
}

/// O contexto WebGL2: primeiro pedindo que não seja desenho por software; se falhar, aceitando (e avisando).
fn context(canvas: &HtmlCanvasElement, cfg: Config) -> Option<(G, bool)> {
    let attrs = |fail: bool| {
        let a = WebGlContextAttributes::new();
        a.set_antialias(cfg.aa == Aa::Context);
        a.set_stencil(false);
        a.set_depth(true);
        a.set_power_preference(WebGlPowerPreference::Default);
        // A P2 lê os pixels do cartão do teste de imagem: só nessa cena o quadro fica guardado.
        a.set_preserve_drawing_buffer(cfg.test_card);
        a.set_fail_if_major_performance_caveat(fail);
        a
    };
    if cfg.no_gl {
        return None;
    }
    for fail in [true, false] {
        if let Ok(Some(c)) = canvas.get_context_with_context_options("webgl2", &attrs(fail))
            && let Ok(g) = c.dyn_into::<G>()
        {
            return Some((g, !fail));
        }
    }
    None
}

/// O endereço do mapa e as ilustrações, do bloco de dados da página.
fn page_data(doc: &Document) -> (String, Vec<ArtSrc>, Vec<crate::fita::Weapon>) {
    let text = by_id(doc, ids::DATA)
        .and_then(|e| e.text_content())
        .unwrap_or_default();
    let Ok(data) = js_sys::JSON::parse(&text) else {
        return (String::new(), Vec::new(), Vec::new());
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
    let map = s(&data, "mapa");
    let list = Reflect::get(&data, &JsValue::from_str("artes"))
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
                    key: fita::art_key(&o),
                })
                .collect()
        })
        .unwrap_or_default();
    (map, list, fita::weapons(&data))
}

async fn fetch_blob(win: &Window, url: &str) -> Result<Blob, JsValue> {
    let resp: Response = JsFuture::from(win.fetch_with_str(url)).await?.dyn_into()?;
    if !resp.ok() {
        return Err(JsValue::from_str(&format!("{url}: {}", resp.status())));
    }
    JsFuture::from(resp.blob()?).await?.dyn_into()
}

#[cfg(any(feature = "mestre", feature = "jogador"))]
/// O texto de um arquivo do site.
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

async fn bitmap(p: Result<Promise, JsValue>) -> Result<ImageBitmap, JsValue> {
    JsFuture::from(p?).await?.dyn_into()
}

/// Baixa e decodifica as imagens fora da linha principal (`createImageBitmap`); cada uma pede um quadro ao
/// chegar, e o quadro sobe no máximo duas ilustrações e um ladrilho.
fn load(cfg: Config) {
    let Some(win) = web_sys::window() else { return };
    let (map_src, arts) = with(|a| (a.map_src.clone(), a.arts.clone())).unwrap_or_default();
    let layers = with(|a| a.art_bmp.len()).unwrap_or(0);
    if !cfg.test_card && !map_src.is_empty() {
        let win = win.clone();
        spawn_local(async move {
            let res = async {
                let blob = fetch_blob(&win, &map_src).await?;
                let bmp = bitmap(win.create_image_bitmap_with_blob(&blob)).await?;
                let tiles = if cfg.tiles {
                    let (w, h) = (bmp.width() as i32, bmp.height() as i32);
                    let (tw, th) = ((w + 2) / 3, (h + 1) / 2);
                    let mut out = Vec::new();
                    for j in 0..2 {
                        for i in 0..3 {
                            let (x, y) = (i * tw, j * th);
                            let (sw, sh) = (tw.min(w - x), th.min(h - y));
                            let t = bitmap(
                                win.create_image_bitmap_with_image_bitmap_and_a_sx_and_a_sy_and_a_sw_and_a_sh(
                                    &bmp, x, y, sw, sh,
                                ),
                            )
                            .await?;
                            out.push((t, x, y));
                        }
                    }
                    out
                } else {
                    Vec::new()
                };
                Ok::<_, JsValue>((bmp, tiles))
            }
            .await;
            with(|a| match res {
                Ok((bmp, tiles)) => {
                    a.map_tiles = tiles.into();
                    a.map_bmp = Some(bmp);
                    a.map_alloc = false;
                    a.request();
                }
                Err(e) => show_error(a.error_el.as_ref(), &e),
            });
        });
    }
    for (i, art) in arts.into_iter().take(layers).enumerate() {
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
                        a.art_queue.push_back(i as u32);
                        a.request();
                    }
                }
                Err(e) => show_error(a.error_el.as_ref(), &e),
            });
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
    if let Some(win) = web_sys::window() {
        let t: &web_sys::EventTarget = win.as_ref();
        listen(t, "keydown", true, |e: web_sys::KeyboardEvent| {
            // nos campos da página (a Rajada, o Mirar, as listas), as teclas são do campo; dentro da fita (as
            // células e os botões), também: Delete e Escape lá não mexem nas ordens nem na peça escolhida
            let typing = e
                .target()
                .and_then(|t| t.dyn_into::<Element>().ok())
                .is_some_and(|el| {
                    matches!(el.tag_name().as_str(), "INPUT" | "SELECT" | "TEXTAREA")
                        || el
                            .closest(&format!("#{}", ids::FITA))
                            .ok()
                            .flatten()
                            .is_some()
                });
            if typing {
                return;
            }
            match e.key().as_str() {
                "Escape" => {
                    let had = with(|a| {
                        let had = a.tool.is_some() || a.scene.selected.is_some();
                        if a.tool.is_some() {
                            a.set_tool(None);
                        } else {
                            a.select(None);
                        }
                        had
                    });
                    if had == Some(false) {
                        full::escape();
                    }
                }
                "Delete" | "Backspace" => {
                    with(App::drop_order);
                }
                _ => {}
            }
        });
    }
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
    listen(target, "webglcontextlost", false, |e: web_sys::Event| {
        // Sem o `preventDefault`, o navegador não devolve o contexto.
        e.prevent_default();
        with(|a| {
            a.r = None;
            a.map_alloc = false;
        });
    });
    listen(
        target,
        "webglcontextrestored",
        false,
        |_: web_sys::Event| {
            with(App::restore);
        },
    );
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
    if let Some(btn) = by_id(doc, ids::TICK) {
        let t: &web_sys::EventTarget = btn.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with(App::tick);
        });
    }
    for (id, mode) in ids::MODES
        .iter()
        .zip([Mode::Go, Mode::Approach, Mode::Follow])
    {
        if let Some(btn) = by_id(doc, id) {
            let t: &web_sys::EventTarget = btn.as_ref();
            listen(t, "click", true, move |_: web_sys::Event| {
                with(|a| a.set_mode(mode));
            });
        }
    }
    for (id, tool) in ids::TOOLS.iter().zip([Tool::Burst, Tool::Fan, Tool::Line]) {
        if let Some(btn) = by_id(doc, id) {
            let t: &web_sys::EventTarget = btn.as_ref();
            listen(t, "click", true, move |_: web_sys::Event| {
                with(|a| {
                    let next = (a.tool != Some(tool)).then_some(tool);
                    a.set_tool(next);
                });
            });
        }
    }
    if let Some(btn) = by_id(doc, ids::JUMP) {
        let t: &web_sys::EventTarget = btn.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with(App::toggle_jump);
        });
    }
    if let Some(btn) = by_id(doc, ids::PLUMMET) {
        let t: &web_sys::EventTarget = btn.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with(App::toggle_plummet);
        });
    }
    if let Some(btn) = by_id(doc, ids::AS_PLAYER) {
        let t: &web_sys::EventTarget = btn.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with(App::toggle_as_player);
        });
    }
    if let Some(btn) = by_id(doc, ids::REVEAL) {
        let t: &web_sys::EventTarget = btn.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with(App::reveal);
        });
    }
    if let Some(btn) = by_id(doc, ids::MEASURE) {
        let t: &web_sys::EventTarget = btn.as_ref();
        listen(t, "click", true, |_: web_sys::Event| {
            with(measure::start);
        });
    }
}

/// `window.centelhaGrid.estado()`: o que a P2 e a medida leem, em JSON, sem custo por quadro.
fn expose(win: &Window) {
    let obj = Object::new();
    let estado = Closure::<dyn Fn() -> String>::new(|| with(App::state).unwrap_or_default());
    let _ = Reflect::set(&obj, &JsValue::from_str("estado"), estado.as_ref());
    estado.forget();
    // `tela(x, y)`: o ponto do chão em cm na tela (pixels CSS do canvas); `peca(i)`: o meio do cartão da peça.
    let tela = Closure::<dyn Fn(i32, i32) -> String>::new(|x: i32, y: i32| {
        with(|a| {
            let p = a.scene.foot((x, y));
            a.screen_json(p)
        })
        .unwrap_or_default()
    });
    let _ = Reflect::set(&obj, &JsValue::from_str("tela"), tela.as_ref());
    tela.forget();
    let peca = Closure::<dyn Fn(u32) -> String>::new(|i: u32| {
        with(|a| {
            a.scene.pieces.get(i as usize).map_or_else(
                || "null".to_owned(),
                |p| a.screen_json(p.pos + Vec3::new(0.0, p.height * 0.5, 0.0)),
            )
        })
        .unwrap_or_default()
    });
    let _ = Reflect::set(&obj, &JsValue::from_str("peca"), peca.as_ref());
    peca.forget();
    // `muro(i)`: o meio do muro `i` como desenhado (a porta aberta é a folha), na metade da altura (G015)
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
    let _ = Reflect::set(&obj, &JsValue::from_str("muro"), muro.as_ref());
    muro.forget();
    let _ = Reflect::set(win, &JsValue::from_str("centelhaGrid"), &obj);
}

impl App {
    /// Pede um quadro, se ainda não houver um pedido.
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

    /// Pede o quadro seguinte de dentro do quadro: a animação continua.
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
        let (mut w, mut h) = (self.css.0 * dpr * self.scale, self.css.1 * dpr * self.scale);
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

    fn ndc(&self, e: &PointerEvent) -> (f32, f32) {
        let (w, h) = (self.css.0.max(1.0), self.css.1.max(1.0));
        (
            (2.0 * f64::from(e.offset_x()) / w - 1.0) as f32,
            (1.0 - 2.0 * f64::from(e.offset_y()) / h) as f32,
        )
    }

    fn pick_at(&self, e: &PointerEvent) -> Option<Hit> {
        let (x, y) = self.ndc(e);
        let ray = self.cam.ray(x, y)?;
        pick(&self.scene, &ray, self.cam.right())
    }

    fn hover(&mut self, piece: Option<usize>) {
        if self.scene.hovered != piece {
            self.scene.hovered = piece;
            self.refresh_side();
            self.dirty_inst = true;
            self.request();
        }
    }

    /// O lado do ataque da escolhida contra a peça sob o ponteiro, pelo motor.
    fn refresh_side(&mut self) {
        self.side = match (self.scene.selected, self.scene.hovered) {
            (Some(a), Some(t)) if a != t => board::side(&self.scene, a, t),
            _ => None,
        };
        self.high = match (self.scene.selected, self.scene.hovered) {
            (Some(a), Some(t)) if a != t => elevation::high(&self.scene, &self.board, a, t),
            _ => None,
        };
        self.target = match (self.scene.selected, self.scene.hovered) {
            (Some(a), Some(t)) if a != t => {
                let t0 = self.perf.now();
                let got = strike::target(&self.scene, &self.board, self.vision.sight(), a, t);
                self.target_ms = self.perf.now() - t0;
                self.target_queries += 1;
                got
            }
            _ => None,
        };
    }

    /// O setor marcado no anel da peça sob o ponteiro.
    fn mark(&self) -> Option<(usize, u8)> {
        Some((self.scene.hovered?, board::side_index(self.side?)))
    }

    fn select(&mut self, piece: Option<usize>) {
        if self.scene.selected != piece {
            self.scene.selected = piece;
            if let Some(i) = piece {
                fita::with_fita(|f| f.pick(i));
            }
            self.refresh_side();
            self.dirty_inst = true;
            self.route_dirty = true;
            self.area_dirty = true;
            self.request();
        }
    }

    fn set_goal(&mut self, goal: Option<centelha_grid::Point>) {
        if self.goal != goal {
            self.goal = goal;
            self.route_dirty = true;
            self.request();
        }
    }

    /// Refaz o caminho até o ponteiro (no quadro, uma vez por mudança) e o desenho dele, junto com o das ordens
    /// guardadas (uma faixa só). Com uma ferramenta de área ligada, ou com as peças andando, sem caminho fantasma.
    fn refresh_route(&mut self) {
        if !(self.route_dirty || self.plans_dirty) || self.anim.is_some() {
            return;
        }
        if self.r.is_none() {
            return;
        }
        if self.route_dirty {
            let t0 = self.perf.now();
            self.route = match (self.scene.selected, self.goal, self.tool) {
                (Some(i), Some(g), None) => self.board.route_with(&self.scene, i, g, self.jump),
                _ => None,
            };
            if self.route.is_some() {
                let ms = self.perf.now() - t0;
                self.route_ms = (ms, self.route_ms.1.max(ms));
            }
        }
        self.route_dirty = false;
        self.plans_dirty = false;
        let (line, kinds) = self
            .route
            .as_ref()
            .map(|route| self.board.drawn(&self.scene, route))
            .unwrap_or_default();
        let mut list = self.plan_lines();
        self.scene.path = line.clone();
        list.push((line, kinds));
        let (bytes, n) = crate::mesh::paths(&list, 0.12);
        if let Some(r) = self.r.as_mut() {
            r.set_path(&bytes.0, n);
        }
    }

    /// O desenho das ordens guardadas: o caminho que falta de cada uma (ir), ou a reta até o alvo.
    fn plan_lines(&self) -> Vec<(Vec<Vec3>, Vec<f32>)> {
        use crate::mesh::KIND_ORDER;
        let m = |p: (i32, i32)| (p.0 as f32 / 100.0, p.1 as f32 / 100.0);
        let mut out = Vec::new();
        for (i, plan) in self.plans.iter().enumerate() {
            let Some(plan) = plan else { continue };
            let Some(piece) = self.scene.pieces.get(i) else {
                continue;
            };
            let mut legs: Vec<((i32, i32), (i32, i32))> = Vec::new();
            match plan {
                Plan::Go(rest) | Plan::Jump(rest) => {
                    let mut at = piece.cm;
                    for q in rest {
                        legs.push((at, (q.x(), q.y())));
                        at = (q.x(), q.y());
                    }
                }
                Plan::Approach(t) | Plan::Follow(t) => {
                    if let Some(t) = self.scene.pieces.get(*t) {
                        legs.push((piece.cm, t.cm));
                    }
                }
            }
            for (a, b) in legs {
                let line = scene::path(&self.scene.regions, &[m(a), m(b)]);
                let kinds = vec![KIND_ORDER; line.len()];
                out.push((line, kinds));
            }
        }
        out
    }

    /// Guarda a ordem de ir até o ponto do clique, se o motor aceita o caminho (passar do passo de teste é só
    /// aviso). A peça só anda no Tick.
    fn order(&mut self, goal: centelha_grid::Point) {
        let Some(i) = self.scene.selected else { return };
        if self.anim.is_some() {
            return;
        }
        let Some(route) = self.board.route_with(&self.scene, i, goal, self.jump) else {
            return;
        };
        let ok = route.confirmable();
        self.goal = Some(goal);
        if ok {
            let plan = match &route.jump {
                Some(j) => Plan::Jump(j.path[1..].to_vec()),
                None => Plan::Go(route.points[1..].to_vec()),
            };
            self.set_plan(i, Some(plan));
            self.orders += 1;
            self.plans_dirty = true;
        }
        self.route = Some(route);
        self.route_dirty = false;
        self.plans_dirty = true;
    }

    /// Guarda a ordem de ir de encontro ou seguir a peça `target` (no modo escolhido na barra).
    fn order_piece(&mut self, target: usize) {
        let (Some(i), None) = (self.scene.selected, self.anim.as_ref()) else {
            return;
        };
        let plan = match self.mode {
            Mode::Approach => Plan::Approach(target),
            Mode::Follow => Plan::Follow(target),
            Mode::Go => return,
        };
        self.set_plan(i, Some(plan));
        self.orders += 1;
        self.plans_dirty = true;
        self.request();
    }

    fn set_plan(&mut self, i: usize, plan: Option<Plan>) {
        if self.plans.len() <= i {
            self.plans.resize(i + 1, None);
        }
        self.plans[i] = plan;
    }

    /// Liga ou desliga "saltar para baixo": a régua refaz o caminho até o ponteiro.
    fn toggle_jump(&mut self) {
        self.jump = !self.jump;
        if let Some(el) = &self.jump_el {
            let _ = el.set_attribute("aria-pressed", if self.jump { "true" } else { "false" });
        }
        self.route_dirty = true;
        self.request();
    }

    /// Liga ou desliga o interruptor de teste "Não pode agir" (G014): a régua do salto mostra o Despencar.
    fn toggle_plummet(&mut self) {
        self.board.plummet = !self.board.plummet;
        if let Some(el) = &self.plummet_el {
            let _ = el.set_attribute(
                "aria-pressed",
                if self.board.plummet { "true" } else { "false" },
            );
        }
        self.request();
    }

    /// Liga ou desliga "Ver como jogador" (G015): as listas saem da versão do mapa dos jogadores.
    fn toggle_as_player(&mut self) {
        let Some(d) = self.scene.doors.as_mut() else {
            return;
        };
        let on = !d.as_player();
        d.set_as_player(on);
        if let Some(el) = &self.as_player_el {
            let _ = el.set_attribute("aria-pressed", if on { "true" } else { "false" });
        }
        // a recusa ficou para quem estava na tela; no outro modo, o registro só tem o que esse modo conhece
        self.door_refusal.clear();
        self.reveal_armed = false;
        self.doors_changed();
        self.write_log();
    }

    /// "Revelar a porta" (G021): arma ou desarma o próximo clique num muro como o Mestre revelando aquela porta.
    fn reveal(&mut self) {
        let can = self
            .scene
            .doors
            .as_ref()
            .is_some_and(|d| !d.as_player() && d.any_hidden());
        self.reveal_armed = can && !self.reveal_armed;
        self.reveal_button();
    }

    /// O botão de revelar: ligado só no modo Mestre com porta secreta escondida, e marcado quando armado.
    fn reveal_button(&self) {
        let Some(el) = &self.reveal_el else { return };
        let can = self
            .scene
            .doors
            .as_ref()
            .is_some_and(|d| !d.as_player() && d.any_hidden());
        if can {
            let _ = el.remove_attribute("disabled");
        } else {
            let _ = el.set_attribute("disabled", "");
        }
        let pressed = if can && self.reveal_armed {
            "true"
        } else {
            "false"
        };
        let _ = el.set_attribute("aria-pressed", pressed);
    }

    /// O clique num muro (G021): com "Revelar a porta" armado, o Mestre revela aquela; senão, quem está na tela
    /// (`doors::actor`) abre ou fecha a porta, pelo motor. A recusa vai ao registro com a frase do motor; a janela
    /// fica de fora.
    fn door_click(&mut self, wall: usize) {
        let piece = self.scene.selected;
        let watchers = self.vision.viewers(0);
        let Some(d) = self.scene.doors.as_mut() else {
            return;
        };
        let (actor, action) = if self.reveal_armed && !d.as_player() {
            self.reveal_armed = false;
            (
                centelha_grid::door::DoorActor::Master,
                centelha_grid::door::DoorAction::Reveal,
            )
        } else {
            let Some(action) = d.click_action(wall) else {
                return;
            };
            let side = piece.and_then(|i| self.scene.pieces.get(i)).map(|p| p.side);
            (doors::actor(d.as_player(), side), action)
        };
        // quem agiu, no registro: a peça escolhida; no modo jogador, só a peça do jogador tem nome ali
        let named = piece
            .and_then(|i| self.scene.pieces.get(i))
            .filter(|p| !d.as_player() || p.side == 0)
            .map(|p| p.name.clone());
        let who = match actor {
            centelha_grid::door::DoorActor::Master => None,
            _ => named.or_else(|| Some("O jogador".to_owned())),
        };
        // a peça que age, para o alcance de toque: só a do jogador no modo jogador
        let body = piece
            .filter(|&i| !d.as_player() || self.scene.pieces.get(i).is_some_and(|p| p.side == 0))
            .and_then(|i| {
                let p = self.scene.pieces.get(i)?;
                let touch = centelha_grid::door::touch_reach(p.support, p.tall_cm, p.reach);
                Some((self.vision.viewer(i)?, touch))
            });
        match d.attempt(actor, action, wall, &watchers, who.clone(), body) {
            Ok(note) => {
                if self.notes_closed {
                    self.door_notes.clear();
                    self.tick_text.clear();
                    self.notes_closed = false;
                }
                self.door_notes.push(note);
                self.door_refusal.clear();
                self.doors_changed();
            }
            Err(why) => {
                self.door_refusal = doors::refusal_text(who.as_deref(), why);
                self.reveal_button();
            }
        }
        self.write_log();
    }

    /// Escreve o registro: as notas de porta (no modo jogador, sem as da porta escondida), o último Tick e a
    /// última recusa de porta.
    fn write_log(&self) {
        let Some(el) = &self.log_el else { return };
        let as_player = self.scene.doors.as_ref().is_some_and(Doors::as_player);
        let text = [
            doors::notes_text(&self.door_notes, as_player),
            self.tick_text.clone(),
            self.door_refusal.clone(),
        ]
        .into_iter()
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
        el.set_text_content(Some(&text));
        // o mais novo fica no fim: a faixa rola até ele
        el.set_scroll_top(el.scroll_height());
    }

    /// As portas mudaram (estado, modo ou revelação): refaz uma vez as listas do motor, a visão, a névoa e o
    /// desenho dos muros, e a régua refaz o caminho.
    fn doors_changed(&mut self) {
        let t = self.perf.now();
        self.board = self.board.rebuilt(&self.scene);
        self.vision.set_sight(self.board.sight().clone());
        self.board.set_seen(0, self.vision.seen_by(0));
        self.board.set_seen(1, self.vision.seen_by(1));
        if let Some(r) = self.r.as_mut() {
            r.set_walls(&self.scene);
            if let Err(e) = r.set_fog(&self.scene, &self.vision.fog()) {
                show_error(self.error_el.as_ref(), &e);
            }
        }
        self.reveal_button();
        self.door_changes += 1;
        self.door_ms = self.perf.now() - t;
        self.route_dirty = true;
        self.area_dirty = true;
        self.refresh_side();
        self.request();
    }

    /// Tira a ordem da peça escolhida.
    fn drop_order(&mut self) {
        if let Some(i) = self.scene.selected
            && self.plans.get_mut(i).and_then(Option::take).is_some()
        {
            self.plans_dirty = true;
            self.request();
        }
    }

    /// O botão Tick: o motor resolve todas as ordens juntas, e as peças andam até onde ele as pôs.
    fn tick(&mut self) {
        if self.anim.is_some() {
            return;
        }
        let (scene, board, plans) = (&self.scene, &self.board, &mut self.plans);
        let Some((moves, refused)) = fita::with_fita(|f| {
            let out = ticks::run(scene, board, plans, &mut f.fita);
            f.render();
            out
        }) else {
            return;
        };
        if !refused.is_empty() {
            // a ordem recusada segue guardada: o caminho fantasma volta a aparecer
            self.plans_dirty = true;
        }
        // o registro: quem saltou e a altura da queda (sem dano: a queda é do motor de regras)
        self.falls = moves
            .iter()
            .filter_map(|m| Some((m.piece, m.fall?)))
            .collect();
        {
            self.tick_text = self
                .falls
                .iter()
                .map(|&(i, cm)| {
                    let name = self.scene.pieces.get(i).map_or("", |p| p.name.as_str());
                    format!(
                        "{name} saltou para baixo: queda de {} m.",
                        crate::num::comma(f64::from(cm) / 100.0, 1)
                    )
                })
                .chain(refused.iter().map(|(&id, &why)| {
                    let name = self
                        .scene
                        .pieces
                        .get(id as usize)
                        .map_or("", |p| p.name.as_str());
                    crate::fita::refusal_text(name, why)
                }))
                .collect::<Vec<_>>()
                .join(" ");
            // as notas de porta antes deste Tick entram no registro dele; as de antes do Tick anterior já saíram
            if self.notes_closed {
                self.door_notes.clear();
            }
            self.notes_closed = true;
            self.door_refusal.clear();
            self.write_log();
        }
        let far = moves
            .iter()
            .map(|m| ticks::via_len(&m.via))
            .fold(0.0f32, f32::max)
            / 100.0;
        self.anim = Some(Anim {
            moves,
            started: None,
            ms: f64::from(far / WALK_M_PER_S * 1000.0).max(250.0),
        });
        // durante a animação, sem caminho nem ordens desenhados
        if let Some(r) = self.r.as_mut() {
            r.set_path(&[], 0);
        }
        self.scene.path.clear();
        self.route = None;
        self.request();
    }

    /// A visão depois que peças andaram: os pares e a névoa delas, o que cada lado vê na régua e a textura.
    fn refresh_vision(&mut self, moved: &[usize]) {
        if moved.is_empty() {
            return;
        }
        let t = self.perf.now();
        self.vision.moved(&self.scene, moved);
        self.board.set_seen(0, self.vision.seen_by(0));
        self.board.set_seen(1, self.vision.seen_by(1));
        if let Some(r) = self.r.as_ref()
            && let Err(e) = r.set_fog(&self.scene, &self.vision.fog())
        {
            show_error(self.error_el.as_ref(), &e);
        }
        self.vision_ms = self.perf.now() - t;
        self.vision_moves += 1;
    }

    /// Um quadro das peças andando o Tick; no fim, cada uma fica no ponto em cm que o motor deu.
    fn step_anim(&mut self, ts: f64) {
        let Some(a) = self.anim.as_mut() else { return };
        let t0 = *a.started.get_or_insert(ts);
        // Cada peça anda pelo próprio caminho na mesma velocidade e para no fim dele: a ordem de chegada na tela é
        // a do motor (CB5). A animação dura o caminho mais longo.
        let walked = ((ts - t0) / 1000.0) as f32 * WALK_M_PER_S * 100.0;
        let done = ts - t0 >= a.ms;
        for m in &a.moves {
            let floor = self.scene.foot(if done {
                m.to
            } else {
                ticks::at_distance(&m.via, walked)
            });
            let Some(p) = self.scene.pieces.get_mut(m.piece) else {
                continue;
            };
            p.pos = p.lifted(floor);
            if done {
                p.cm = m.to;
                p.dir = m.dir;
            }
        }
        self.dirty_inst = true;
        if done {
            // Só quem saiu do lugar refaz os pares e a névoa (n - 1 pares por peça, CONTRACTS `sight`).
            let moved: Vec<usize> = a
                .moves
                .iter()
                .filter(|m| m.from != m.to)
                .map(|m| m.piece)
                .collect();
            self.anim = None;
            self.refresh_vision(&moved);
            for &i in &moved {
                if let Some(b) = self.bands.get_mut(i) {
                    *b = elevation::band(&self.scene, &self.board, i);
                }
            }
            self.refresh_side();
            self.route_dirty = true;
            self.plans_dirty = true;
            self.area_dirty = true;
        }
        self.chain();
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        if let Some(doc) = self.win.document() {
            for (id, m) in ids::MODES
                .iter()
                .zip([Mode::Go, Mode::Approach, Mode::Follow])
            {
                if let Some(b) = by_id(&doc, id) {
                    let _ =
                        b.set_attribute("aria-pressed", if m == mode { "true" } else { "false" });
                }
            }
        }
    }

    fn set_tool(&mut self, tool: Option<Tool>) {
        self.tool = tool;
        if let Some(doc) = self.win.document() {
            for (id, t) in ids::TOOLS.iter().zip([Tool::Burst, Tool::Fan, Tool::Line]) {
                if let Some(b) = by_id(&doc, id) {
                    let on = Some(t) == tool;
                    let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
                }
            }
        }
        self.area_dirty = true;
        self.route_dirty = true;
        self.request();
    }

    /// Refaz a área (a forma e quem ela pega, do motor) quando a ferramenta, a escolha ou o ponto mudam.
    fn refresh_area(&mut self) {
        if !self.area_dirty || self.anim.is_some() {
            return;
        }
        self.area_dirty = false;
        let caster = self
            .scene
            .selected
            .and_then(|i| self.scene.pieces.get(i))
            .and_then(|p| board::point(p.cm));
        let area = match (self.tool, self.aim) {
            (Some(Tool::Burst), Some(at)) => Tool::Burst.area(at, at),
            (Some(t), Some(at)) => caster.and_then(|c| t.area(c, at)),
            _ => None,
        };
        self.area_hits = area
            .map(|a| ticks::hits(&self.scene, a, self.scene.selected, self.vision.sight()))
            .unwrap_or_default();
        self.area_origin = area.map(centelha_grid::area::Area::origin);
        self.scene.areas = area.map(ticks::shape).into_iter().collect();
        if let Some(r) = self.r.as_ref() {
            r.set_areas(&self.scene.areas);
        }
        self.dirty_inst = true;
    }

    /// A faixa de cada peça na área (para o anel), pelo índice.
    fn bands(&self) -> Vec<u8> {
        let mut out = vec![0; self.scene.pieces.len()];
        for h in &self.area_hits {
            if let Some(b) = out.get_mut(h.piece) {
                *b = ticks::band_index(h.band);
            }
        }
        out
    }

    fn pointer_down(&mut self, e: &PointerEvent) {
        if let Some(d) = self.drag.as_mut() {
            d.join(e);
            return;
        }
        let _ = self.canvas.set_pointer_capture(e.pointer_id());
        self.drag = Some(Drag::start(e));
    }

    fn pointer_move(&mut self, e: &PointerEvent) {
        if let Some(d) = self.drag.as_mut()
            && d.pinch(e, &mut self.cam, self.css.1 as f32)
        {
            return self.request();
        }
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
            if floor.is_some() && floor != self.aim {
                self.aim = floor;
                if self.tool.is_some() {
                    self.area_dirty = true;
                    self.request();
                }
            }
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

    fn pointer_up(&mut self, e: &PointerEvent) {
        let Some(d) = self.drag.filter(|d| d.has(e.pointer_id())) else {
            return;
        };
        self.drag = None;
        if d.moved || e.button() != 0 {
            return;
        }
        // O clique: numa peça, escolhe (ou solta, se já era a escolhida), ou, no modo de encontro ou de seguir,
        // guarda essa ordem para a escolhida; no chão, guarda a ordem de ir até ali, se o motor aceita o caminho.
        // Com uma ferramenta de área ligada, o chão não dá ordem.
        match self.pick_at(e) {
            Some(Hit::Piece(i))
                if self.mode != Mode::Go
                    && self.tool.is_none()
                    && self.scene.selected.is_some_and(|s| s != i) =>
            {
                self.order_piece(i);
            }
            Some(Hit::Piece(i)) => {
                let next = if self.scene.selected == Some(i) {
                    None
                } else {
                    Some(i)
                };
                self.select(next);
            }
            Some(Hit::Floor { x_cm, z_cm, .. }) => {
                if let Some(g) = board::point((x_cm, z_cm))
                    && self.tool.is_none()
                {
                    self.order(g);
                }
            }
            Some(Hit::Wall(i)) => self.door_click(i),
            // a página de demonstração não tem objeto
            Some(Hit::Thing(_)) | None => {}
        }
        if let Some(m) = self.meas.as_mut() {
            m.clicked();
        }
        // Todo clique pinta um quadro: é o que a medida do clique até a pintura mede.
        self.request();
        measure::after_click(self);
    }

    /// A volta do contexto: refaz o desenhista e sobe de novo as imagens já decodificadas, de uma vez.
    fn restore(&mut self) {
        let Some(ctx) = self.ctx.clone() else { return };
        let layers = self.art_bmp.len();
        match Renderer::new(
            ctx,
            &self.scene,
            self.cfg.layer,
            layers,
            self.cfg.aa,
            self.cfg.aniso,
            &self.vision.fog(),
        ) {
            Ok(r) => self.r = Some(r),
            Err(e) => {
                show_error(self.error_el.as_ref(), &e);
                return;
            }
        }
        if self.quality > 0
            && let Some(r) = self.r.as_mut()
        {
            r.set_samples(0);
        }
        self.art_queue = (0..layers as u32)
            .filter(|&i| self.art_bmp[i as usize].is_some())
            .collect();
        self.map_alloc = false;
        if self.cfg.tiles {
            // Os ladrilhos já subiram uma vez: na volta, a imagem inteira.
            self.map_tiles.clear();
        }
        self.route_dirty = true;
        self.plans_dirty = true;
        self.dirty_inst = true;
        self.times.restored_at = Some(self.perf.now());
        self.times.restored_ms = None;
        self.size = (0, 0);
        self.resize = true;
        self.request();
    }

    /// Sobe o que chegou: no máximo um ladrilho (ou o mapa inteiro) e duas ilustrações por quadro; depois de uma
    /// volta de contexto, tudo de uma vez. Devolve se ainda falta subir algo.
    fn uploads(&mut self) -> bool {
        let Some(r) = self.r.as_mut() else {
            return false;
        };
        let burst = self.times.restored_at.is_some();
        if let Some(bmp) = &self.map_bmp
            && !r.map_ready()
        {
            if !self.map_alloc {
                if r.alloc_map(bmp.width() as i32, bmp.height() as i32).is_ok() {
                    self.map_alloc = true;
                }
            } else if let Some((t, x, y)) = self.map_tiles.pop_front() {
                let _ = r.upload_map(&t, x, y);
                t.close();
                if self.map_tiles.is_empty() {
                    r.finish_map();
                }
            } else if r.upload_map(bmp, 0, 0).is_ok() {
                r.finish_map();
            }
        }
        let per_frame = if burst { usize::MAX } else { 2 };
        let mut n = 0;
        while n < per_frame {
            let Some(i) = self.art_queue.pop_front() else {
                break;
            };
            if let Some(Some(bmp)) = self.art_bmp.get(i as usize) {
                let _ = r.upload_art(i, bmp);
                self.dirty_inst = true;
            }
            n += 1;
        }
        r.finish_arts();
        let map_pending = self.map_bmp.is_some() && !r.map_ready();
        if burst && map_pending {
            return self.uploads();
        }
        map_pending || !self.art_queue.is_empty()
    }

    fn frame(&mut self, ts: f64) {
        self.raf_pending = false;
        self.stats.frames += 1;
        let continuous = self.chained;
        self.chained = false;
        let dt = if continuous && self.last_ts > 0.0 {
            ts - self.last_ts
        } else {
            0.0
        };
        self.last_ts = ts;
        if !continuous || self.loading {
            // A janela da qualidade automática só conta a cena mexendo de seguida: uma pausa (sem quadro) ou a
            // subida das texturas (quadros lentos de propósito) recomeça a janela.
            self.win_frames = 0;
            self.win_slow = 0;
        }
        if dt > 0.0 && !self.loading {
            self.auto_quality(ts, dt);
            if let Some(m) = self.meas.as_mut() {
                m.delta(dt);
            }
        }
        if self.resize {
            self.apply_size();
        }
        if let Some(speed) = self.spin {
            self.cam.orbit(speed * (dt as f32) / 1000.0, 0.0);
        }
        let t0 = self.perf.now();
        let status = match self.r.as_mut() {
            Some(r) => r.ready(&self.scene),
            None => return,
        };
        match status {
            Ok(true) => {
                self.times.linked.get_or_insert(t0);
            }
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
        if let Some(r) = self.r.as_ref() {
            let _ = r.gl.take();
        }
        let pending = self.uploads();
        self.loading = pending;
        self.step_anim(ts);
        self.refresh_route();
        self.refresh_area();
        let mark = self.mark();
        let bands = if self.dirty_inst {
            self.bands()
        } else {
            Vec::new()
        };
        let Some(r) = self.r.as_mut() else { return };
        if self.dirty_inst {
            r.update_instances(&self.scene, mark, &bands);
            self.dirty_inst = false;
        }
        let gpu = self.meas.as_mut().map(|m| m.gpu_begin(&r.gl.raw));
        let (w, h) = self.size;
        if let Err(e) = r.draw(&self.cam, w, h) {
            show_error(self.error_el.as_ref(), &e);
        }
        if let (Some(m), Some(true)) = (self.meas.as_mut(), gpu) {
            m.gpu_end(&r.gl.raw);
        }
        let (calls, draws) = r.gl.take();
        let map_ready = r.map_ready();
        let arts_ready = r.finish_arts();
        let now = self.perf.now();
        self.stats.calls = calls;
        self.stats.draws = draws;
        self.stats.cpu_ms = now - t0;
        if let Some(m) = self.meas.as_mut() {
            m.frame(calls, draws, now - t0);
        }
        self.times.first_frame.get_or_insert(now);
        if map_ready {
            self.times.map_full.get_or_insert(now);
        }
        if arts_ready {
            self.times.arts_full.get_or_insert(now);
        }
        if let Some(at) = self.times.restored_at
            && !pending
        {
            self.times.restored_ms = Some(now - at);
            self.times.restored_at = None;
        }
        self.place_labels();
        self.place_bands();
        self.place_ruler();
        if self.cfg.test_card {
            self.card_rect = self.art_rect();
        }
        if pending || self.spin.is_some() {
            self.chain();
        }
    }

    /// A qualidade automática (tarefa G003, item 6), só com a cena mexendo: numa janela de 2 s, mais de 5% dos
    /// quadros acima de 20 ms baixa a resolução interna para 75% e tira o antisserrilhado próprio.
    fn auto_quality(&mut self, ts: f64, dt: f64) {
        if self.quality > 0 {
            return;
        }
        if self.win_frames == 0 {
            self.win_start = ts;
        }
        self.win_frames += 1;
        if dt > QUALITY_SLOW_MS {
            self.win_slow += 1;
        }
        if ts - self.win_start >= QUALITY_WINDOW_MS {
            let share = f64::from(self.win_slow) / f64::from(self.win_frames.max(1));
            self.win_frames = 0;
            self.win_slow = 0;
            if share > QUALITY_SLOW_SHARE {
                self.quality = 1;
                self.scale *= 0.75;
                self.resize = true;
                if let Some(r) = self.r.as_mut() {
                    r.set_samples(0);
                }
                self.show_quality();
            }
        }
    }

    fn show_quality(&self) {
        let Some(el) = &self.quality_el else { return };
        let aa = match self.cfg.aa {
            Aa::Off => "sem antisserrilhado".to_owned(),
            Aa::Context => "antisserrilhado do navegador".to_owned(),
            Aa::Msaa(n) if self.quality == 0 => format!("antisserrilhado {n}×"),
            Aa::Msaa(_) => "sem antisserrilhado".to_owned(),
        };
        let level = if self.quality == 0 {
            "normal"
        } else {
            "reduzida pela qualidade automática"
        };
        let pct = fixed(self.scale * 100.0, 0);
        let mut text = format!("Qualidade {level}: resolução {pct}%, {aa}.");
        if self.software {
            text.push_str(" Sem aceleração de vídeo: o desenho pode ficar lento.");
        }
        el.set_text_content(Some(&text));
    }

    /// Os nomes: só na peça escolhida e na peça sob o ponteiro (plano §6.5), em HTML por cima do canvas.
    fn place_labels(&self) {
        let mut shown = [None, None];
        shown[0] = self.scene.selected;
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
            let px = ((f64::from(x) * 0.5 + 0.5) * self.css.0).round();
            let py = ((0.5 - f64::from(y) * 0.5) * self.css.1).round();
            // O nome vai num atributo e aparece pelo `::after` do CSS: o rótulo segue o ponteiro e a escolha,
            // e não entra no texto da página.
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

    /// As etiquetas da faixa de voo (G011): na peça que não está no chão, acima do nome, se o jogador a vê (a
    /// etiqueta não revela quem ele não vê, CB8).
    fn place_bands(&self) {
        for (i, el) in self.band_els.iter().enumerate() {
            let text = self
                .bands
                .get(i)
                .copied()
                .and_then(elevation::band_text)
                .filter(|_| self.board.side_sees(0, i));
            let at = text.and_then(|t| {
                let p = self.scene.pieces.get(i)?;
                let top = p.pos + Vec3::new(0.0, p.height + 0.12, 0.0);
                self.cam.project(top).map(|s| (s, t))
            });
            let Some(((x, y), text)) = at else {
                el.set_hidden(true);
                continue;
            };
            let px = ((f64::from(x) * 0.5 + 0.5) * self.css.0).round();
            let py = ((0.5 - f64::from(y) * 0.5) * self.css.1).round();
            if el.get_attribute("data-nome").as_deref() != Some(text) {
                let _ = el.set_attribute("data-nome", text);
            }
            let _ = el.style().set_property(
                "transform",
                &format!("translate({}px, {}px)", fixed(px, 0), fixed(py, 0)),
            );
            el.set_hidden(false);
        }
    }

    /// A régua: o lado do ataque sob a peça apontada, ou o caminho no ponto de chegada. O texto sai do motor.
    /// Com o atacante em terreno alto contra a peça apontada (G011), a marca "terreno alto", sem número.
    fn place_ruler(&self) {
        let Some(el) = &self.ruler_el else { return };
        let what = if let (Some(side), Some(t)) = (self.side, self.scene.hovered) {
            self.scene.pieces.get(t).map(|p| {
                let mark = if self.high == Some(true) {
                    " · terreno alto"
                } else {
                    ""
                };
                let aim = self.target.map(strike::target_text).unwrap_or_default();
                (p.pos, format!("{}{mark}{aim}", board::side_text(side)))
            })
        } else if let (Some(tool), Some(at)) = (self.tool, self.aim.filter(|_| self.anim.is_none()))
        {
            let p = self.scene.foot((at.x(), at.y()));
            let drawn = !self.scene.areas.is_empty();
            Some((
                p,
                ticks::area_text(&self.scene, tool, &self.area_hits, drawn),
            ))
        } else if let Some(route) = self.route.as_ref().filter(|_| self.anim.is_none()) {
            self.scene
                .path
                .last()
                .map(|&end| (end, self.board.ruler(&self.scene, route)))
        } else {
            None
        };
        let at = what.and_then(|(p, text)| self.cam.project(p).map(|s| (s, text)));
        let Some(((x, y), text)) = at else {
            el.set_hidden(true);
            return;
        };
        let px = ((f64::from(x) * 0.5 + 0.5) * self.css.0).round();
        let py = ((0.5 - f64::from(y) * 0.5) * self.css.1).round();
        if el.get_attribute("data-nome").as_deref() != Some(text.as_str()) {
            let _ = el.set_attribute("data-nome", &text);
        }
        let ok = if self.side.is_some() || self.tool.is_some() {
            "1"
        } else {
            match self.route.as_ref().map(|r| r.outcome) {
                Some(board::Outcome::Ok) => "1",
                Some(board::Outcome::Over) => "aviso",
                Some(board::Outcome::Jump) => {
                    let over = self.route.as_ref().and_then(|r| r.cost).unwrap_or(0)
                        > u64::from(scene::STEP_CM.unsigned_abs()) * 1000;
                    if over { "aviso" } else { "1" }
                }
                _ => "0",
            }
        };
        let _ = el.set_attribute("data-ok", ok);
        // a régua longa (o salto com o dano, G012) não sai pela borda do canvas: o centro fica a meia largura dela
        el.set_hidden(false);
        let half = f64::from(el.offset_width()) * 0.5;
        let px = if self.css.0 > 2.0 * half {
            // max e min, e não clamp: o assert do clamp traz a formatação de f64 (uns 10 KB no pacote)
            px.max(half).min(self.css.0 - half)
        } else {
            self.css.0 * 0.5
        };
        let _ = el.style().set_property(
            "transform",
            &format!("translate({}px, {}px)", fixed(px, 0), fixed(py, 0)),
        );
    }

    /// Um ponto do mundo em pixels CSS do canvas, como `[x,y]`, ou `null` fora da tela.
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

    /// O retângulo da ilustração do cartão do teste, em pixels CSS do canvas: x, y, largura, altura.
    fn art_rect(&self) -> Option<[f64; 4]> {
        let p = self.scene.pieces.first()?;
        let right = self.cam.right();
        let half = p.width * 0.5 - FRAME;
        let a = p.pos + right * (-half) + Vec3::new(0.0, FRAME, 0.0);
        let b = p.pos + right * half + Vec3::new(0.0, p.height - FRAME, 0.0);
        let (ax, ay) = self.cam.project(a)?;
        let (bx, by) = self.cam.project(b)?;
        let px = |x: f32| (f64::from(x) * 0.5 + 0.5) * self.css.0;
        let py = |y: f32| (0.5 - f64::from(y) * 0.5) * self.css.1;
        let (x0, x1) = (px(ax).min(px(bx)), px(ax).max(px(bx)));
        let (y0, y1) = (py(ay).min(py(by)), py(ay).max(py(by)));
        Some([x0, y0, x1 - x0, y1 - y0])
    }

    fn state(&mut self) -> String {
        // aos pedaços, sem `format!` (G022): o mesmo texto de antes, campo a campo e na mesma ordem
        let t = self.times;
        let mut s = String::with_capacity(4096);
        let o = &mut s;
        o.push('{');
        json::key(o, "quadros");
        json::put(o, self.stats.frames);
        json::key(o, "chamadas");
        json::put(o, self.stats.calls);
        json::key(o, "desenhos");
        json::put(o, self.stats.draws);
        json::key(o, "cpu_ms");
        o.push_str(&fixed(self.stats.cpu_ms, 2));
        json::key(o, "perdido");
        json::put(o, self.r.is_none());
        json::key(o, "mapa");
        json::put(o, t.map_full.is_some() || self.map_src.is_empty());
        json::key(o, "artes");
        json::put(o, t.arts_full.is_some());
        for (k, v) in [
            ("primeiro_quadro_ms", t.first_frame),
            ("mapa_ms", t.map_full),
            ("artes_ms", t.arts_full),
            ("restaurado_ms", t.restored_ms),
        ] {
            json::key(o, k);
            match v {
                Some(v) => o.push_str(&fixed(v, 1)),
                None => o.push_str("null"),
            }
        }
        json::key(o, "qualidade");
        json::put(o, self.quality);
        json::key(o, "largura");
        json::put(o, self.size.0);
        json::key(o, "altura");
        json::put(o, self.size.1);
        json::key(o, "pecas");
        json::put(o, self.scene.pieces.len());
        json::key(o, "camada");
        json::put(o, self.cfg.layer);
        let (tex, buf) = self
            .r
            .as_ref()
            .map_or((0.0, 0.0), |r| (r.bytes_tex, r.bytes_buf));
        json::key(o, "textura_bytes");
        o.push_str(&fixed(tex, 0));
        json::key(o, "buffer_bytes");
        o.push_str(&fixed(buf, 0));
        json::key(o, "cartao");
        match self.card_rect {
            None => o.push_str("null"),
            Some(r) => {
                o.push('{');
                for (k, v) in ["x", "y", "w", "h"].into_iter().zip(r) {
                    json::key(o, k);
                    o.push_str(&fixed(v, 2));
                }
                o.push('}');
            }
        }
        json::key(o, "selecionada");
        json::opt(o, self.scene.selected);
        json::key(o, "sob_o_ponteiro");
        json::opt(o, self.scene.hovered);
        json::key(o, "software");
        json::put(o, self.software);
        json::key(o, "inicio");
        o.push('[');
        json::list(o, t.start, |o, v| o.push_str(&fixed(v, 1)));
        o.push(']');
        json::key(o, "rota");
        match self.route.as_ref() {
            None => o.push_str("null"),
            Some(r) => self.route_state(o, r),
        }
        json::key(o, "lado");
        match self.side {
            None => o.push_str("null"),
            Some(side) => json::quoted(o, board::side_text(side)),
        }
        json::key(o, "andando");
        json::put(o, self.anim.is_some());
        json::key(o, "ordens");
        json::put(o, self.orders);
        json::key(o, "pecas_cm");
        o.push('[');
        json::list(o, &self.scene.pieces, |o, p| json::pair(o, p.cm.0, p.cm.1));
        o.push(']');
        json::key(o, "pecas_dir");
        o.push('[');
        json::list(o, &self.scene.pieces, |o, p| {
            json::pair(o, p.dir.0, p.dir.1)
        });
        o.push(']');
        json::key(o, "rota_ms");
        o.push('[');
        o.push_str(&fixed(self.route_ms.0, 2));
        o.push(',');
        o.push_str(&fixed(self.route_ms.1, 2));
        o.push(']');
        json::key(o, "tick");
        json::put(o, fita::with_fita(|f| f.fita.clock().tick()).unwrap_or(0));
        json::key(o, "planos");
        o.push('[');
        let plans = self
            .plans
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i, p.as_ref()?)));
        json::list(o, plans, |o, (i, p)| {
            o.push_str("{\"peca\":");
            json::put(o, i);
            o.push_str(",\"tipo\":");
            json::quoted(o, p.kind());
            match p {
                Plan::Go(rest) | Plan::Jump(rest) => {
                    o.push_str(",\"pontos\":[");
                    json::list(o, rest, |o, q| json::pair(o, q.x(), q.y()));
                    o.push(']');
                }
                Plan::Approach(t) | Plan::Follow(t) => {
                    o.push_str(",\"alvo\":");
                    json::put(o, t);
                }
            }
            o.push('}');
        });
        o.push(']');
        json::key(o, "corpos");
        o.push('[');
        json::list(o, &self.scene.pieces, |o, p| {
            o.push('[');
            let support = match p.support {
                Support::Biped => 0,
                Support::Quadruped => 1,
                Support::Other => 2,
            };
            json::list(
                o,
                [
                    i64::from(p.side),
                    i64::from(u8::from(p.standing)),
                    i64::from(p.lift),
                    i64::from(p.reach),
                    i64::from(p.body_height()),
                    support,
                ],
                json::put,
            );
            o.push(']');
        });
        o.push(']');
        json::key(o, "area");
        match self.tool {
            None => o.push_str("null"),
            Some(t) => {
                o.push_str("{\"tipo\":");
                json::quoted(o, t.name());
                o.push_str(",\"desenho\":");
                json::put(o, self.scene.areas.len());
                o.push_str(",\"origem\":");
                match self.area_origin {
                    None => o.push_str("null"),
                    Some(p) => json::pair(o, p.x(), p.y()),
                }
                o.push_str(",\"pega\":[");
                json::list(o, &self.area_hits, |o, h| {
                    o.push('[');
                    json::put(o, h.piece);
                    o.push(',');
                    json::put(o, h.millis);
                    o.push(',');
                    json::put(o, ticks::band_index(h.band));
                    o.push(']');
                });
                o.push_str("],\"texto\":");
                let text = ticks::area_text(
                    &self.scene,
                    t,
                    &self.area_hits,
                    !self.scene.areas.is_empty(),
                );
                json::quoted(o, &text.replace('"', "'"));
                o.push('}');
            }
        }
        json::key(o, "vistas");
        o.push('[');
        json::list(o, [0, 1], |o, side| {
            o.push('[');
            json::list(o, self.vision.seen_by(side), |o, v| {
                o.push(if v { '1' } else { '0' });
            });
            o.push(']');
        });
        o.push(']');
        // quantas células da névoa estão nunca vistas, já vistas e visíveis agora
        let mut fog_count = [0u32; 3];
        for v in self.vision.fog() {
            fog_count[match v {
                vision::NEVER => 0,
                vision::SEEN => 1,
                _ => 2,
            }] += 1;
        }
        json::key(o, "visao");
        o.push('{');
        json::key(o, "pares");
        json::put(o, self.vision.last_sees);
        json::key(o, "raios");
        json::put(o, self.vision.last_clear);
        json::key(o, "ms");
        o.push_str(&fixed(self.vision_ms, 1));
        json::key(o, "vezes");
        json::put(o, self.vision_moves);
        json::key(o, "nevoa");
        o.push('[');
        json::list(o, fog_count, json::put);
        o.push_str("]}");
        json::key(o, "cena");
        json::quoted(
            o,
            if self.cfg.test_card {
                "cartao"
            } else {
                self.cfg.stage.name()
            },
        );
        json::key(o, "mapa_cm");
        json::pair(
            o,
            libm::roundf(self.scene.width * 100.0) as i32,
            libm::roundf(self.scene.height * 100.0) as i32,
        );
        let walls_shown = self
            .scene
            .doors
            .as_ref()
            .and_then(Doors::player_walls)
            .unwrap_or_else(|| {
                (
                    self.scene.walls.len(),
                    self.scene.walls.iter().filter(|w| w.hides).count(),
                )
            });
        json::key(o, "muros");
        json::pair(o, walls_shown.0, walls_shown.1);
        // quem vê quem, peça a peça: uma linha de 0 e 1 por peça
        let n = self.scene.pieces.len();
        json::key(o, "veem");
        o.push('[');
        json::list(o, 0..n, |o, i| {
            o.push('"');
            for j in 0..n {
                o.push(if self.vision.sees(i, j) { '1' } else { '0' });
            }
            o.push('"');
        });
        o.push(']');
        // o pé de cada peça no desenho, em cm (o chão do motor)
        json::key(o, "pes_cm");
        o.push('[');
        json::list(o, &self.scene.pieces, |o, p| {
            o.push_str(&fixed(f64::from(p.pos.y) * 100.0, 0));
        });
        o.push(']');
        json::key(o, "saltar");
        json::put(o, self.jump);
        json::key(o, "quedas");
        o.push('[');
        json::list(o, &self.falls, |o, &(i, cm)| json::pair(o, i, cm));
        o.push(']');
        json::key(o, "nao_age");
        json::put(o, self.board.plummet);
        json::key(o, "terreno_alto");
        json::opt(o, self.high);
        json::key(o, "faixas");
        o.push('[');
        json::list(o, &self.bands, |o, &b| {
            json::quoted(o, elevation::band_name(b))
        });
        o.push(']');
        json::key(o, "alvo");
        match self.target {
            None => o.push_str("null"),
            Some(t) => {
                o.push_str("{\"alcanca\":");
                json::put(o, t.reaches);
                o.push_str(",\"cobertura\":");
                json::quoted(o, strike::cover_name(t.cover.level));
                o.push_str(",\"milesimos\":");
                json::put(o, t.cover.millis);
                o.push_str(",\"limitrofe\":");
                json::put(o, t.cover.borderline);
                o.push('}');
            }
        }
        json::key(o, "alvo_ms");
        o.push_str(&fixed(self.target_ms, 3));
        json::key(o, "alvo_consultas");
        json::put(o, self.target_queries);
        // as aberturas: [muro, "porta" ou "janela", aberta, secreta, revelada, pode abrir agora]; no modo jogador,
        // só o que vem da versão dos jogadores, pelo índice dela
        json::key(o, "portas");
        o.push('[');
        if let Some(d) = self.scene.doors.as_ref() {
            json::list(o, d.shown(), |o, (index, door)| {
                o.push('[');
                json::put(o, index);
                o.push(',');
                json::quoted(
                    o,
                    if door.kind == OpeningKind::Door {
                        "porta"
                    } else {
                        "janela"
                    },
                );
                for v in [
                    door.is_open(),
                    door.secret,
                    door.revealed,
                    d.can_toggle(door.wall),
                ] {
                    o.push(',');
                    json::put(o, v);
                }
                o.push(']');
            });
        }
        o.push(']');
        json::key(o, "ver_jogador");
        json::put(o, self.scene.doors.as_ref().is_some_and(Doors::as_player));
        json::key(o, "barram");
        json::put(o, self.board.walls().len());
        json::key(o, "portas_mudancas");
        json::put(o, self.door_changes);
        json::key(o, "portas_ms");
        o.push_str(&fixed(self.door_ms, 2));
        json::key(o, "fita");
        match fita::with_fita(|f| f.state()) {
            Some(f) => o.push_str(&f),
            None => o.push_str("null"),
        }
        o.push('}');
        s
    }

    /// A rota no estado da P2: o resultado, os pontos, o salto e o texto da régua.
    fn route_state(&self, o: &mut String, r: &Route) {
        let outcome = match r.outcome {
            board::Outcome::Ok => "ok",
            board::Outcome::Over => "passa",
            board::Outcome::Refused(_) => "recusado",
            board::Outcome::NoRoom(_) => "sem_lugar",
            board::Outcome::OnAlly => "sobre_aliado",
            board::Outcome::NoPath => "sem_caminho",
            board::Outcome::Climb(_) => "subida_recusada",
            board::Outcome::Unseen => "nao_visto",
            board::Outcome::Jump => "salto",
        };
        o.push('{');
        json::key(o, "resultado");
        json::quoted(o, outcome);
        json::key(o, "pontos");
        json::put(o, r.points.len());
        json::key(o, "ate");
        match r.points.last() {
            None => o.push_str("null"),
            Some(p) => json::pair(o, p.x(), p.y()),
        }
        json::key(o, "comprimento");
        json::put(o, r.length);
        json::key(o, "custo");
        json::opt(o, r.cost);
        json::key(o, "subida");
        json::put(o, r.climb);
        json::key(o, "salto");
        match r.jump.as_ref() {
            None => o.push_str("null"),
            Some(j) => {
                o.push('{');
                json::key(o, "queda");
                json::put(o, j.down.height);
                json::key(o, "ar");
                json::put(o, j.fall.air);
                json::key(o, "recuperacao");
                json::put(o, j.fall.recovery);
                json::key(o, "interrompe");
                json::put(o, j.fall.interrupts);
                json::key(o, "despenca");
                o.push('[');
                json::put(o, j.fall.plummet.damage.dice);
                o.push(',');
                json::put(o, j.fall.plummet.damage.flat);
                o.push(',');
                json::put(o, j.fall.plummet.prone);
                o.push(']');
                json::key(o, "dificuldade");
                json::opt(o, j.fall.difficulty);
                json::key(o, "dados");
                json::put(o, j.fall.damage.dice);
                json::key(o, "fixo");
                json::put(o, j.fall.damage.flat);
                json::key(o, "sem_dano");
                json::opt(o, j.fall.clean);
                json::key(o, "pouso");
                json::pair(o, j.down.land.x(), j.down.land.y());
                json::key(o, "beira");
                json::pair(o, j.down.edge.x(), j.down.edge.y());
                o.push('}');
            }
        }
        json::key(o, "regua");
        json::quoted(o, &self.board.ruler(&self.scene, r).replace('"', "'"));
        o.push('}');
    }
}

// A tela da mesa de verdade do Mestre (tarefa 135). No fim do arquivo para não mudar as linhas do código de antes: o
// pacote da `grid/` leva o arquivo e a linha de cada pânico, e ficaria diferente sem mudar nada.
/// O foco da tecla está onde se escreve: só ali o Esc é do campo. Numa caixa de marcar, num botão ou numa lista, ele é da
/// tela.
#[cfg(any(feature = "mestre", feature = "jogador"))]
fn typing(e: &web_sys::KeyboardEvent) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<Element>().ok())
        .is_some_and(|el| {
            el.matches("textarea, input:not([type=checkbox])")
                .unwrap_or(false)
        })
}

/// O id do pedido: um UUID v4 em minúsculas (o `crypto.randomUUID()` do navegador), como a função `mesa-intencao`
/// exige para reconhecer o pedido repetido. Sem ele (fora de contexto seguro), monta um v4 pelo `Math.random`.
#[cfg(any(feature = "mestre", feature = "jogador"))]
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
        .filter(|t| crate::combat::is_uuid(t));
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

#[cfg(any(feature = "mestre", feature = "jogador"))]
mod form;
#[cfg(any(feature = "mestre", feature = "jogador"))]
mod menu;
#[cfg(feature = "mestre")]
pub mod mesa;
#[cfg(any(feature = "mestre", feature = "jogador"))]
mod orders;
#[cfg(any(feature = "mestre", feature = "jogador"))]
mod petition;
#[cfg(any(feature = "mestre", feature = "jogador"))]
mod pictures;
// A tela do jogador e o palco das duas páginas do combate (tarefa 145).
#[cfg(feature = "jogador")]
pub mod player;
#[cfg(any(feature = "mestre", feature = "jogador"))]
#[cfg_attr(
    not(feature = "mestre"),
    allow(dead_code, reason = "o que só a tela do Mestre usa do palco")
)]
mod stage;
#[cfg(any(feature = "mestre", feature = "jogador"))]
mod trace;
