//! A página do editor no navegador (`grid-mapa-sonda/`, sonda S4): liga a casca que o gerador escreve (os `id`
//! de `ids`) ao editor. O desenho é um canvas 2D por cima da imagem; a textura do WebGL2 só entra na medida da
//! imagem.
//!
//! `window.centelhaMapa`: `estado()` (JSON do que a tela tem), `medir()` (as medidas da S4 no navegador, uma
//! promessa com o JSON) e `uvtt(texto, nome)` (importa um UVTT dado como texto, para a medida 7 sem o seletor
//! de arquivo).

mod image;
mod measure;

use std::cell::RefCell;
use std::rc::Rc;

use centelha_grid::ground::Slope;
use centelha_grid::map::{DoorState, Map, Opener, OpeningKind, OpeningPart, RegionKind};
use js_sys::{Array, Promise, Reflect};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::{JsFuture, future_to_promise, spawn_local};
use web_sys::{
    Blob, BlobPropertyBag, CanvasRenderingContext2d, Document, Element, Event, HtmlAnchorElement,
    HtmlCanvasElement, HtmlElement, HtmlInputElement, HtmlSelectElement, ImageBitmap,
    KeyboardEvent, PointerEvent, Url, WheelEvent, Window,
};

use crate::brush::stroke_regions as brush_regions;
use crate::compile::{Compiled, compile};
use crate::editor::{EditError, Editor};
use crate::snap::{Snap, SnapKind, snap};
use crate::{codec, ids, uvtt};

/// A chave do rascunho no `localStorage`.
const DRAFT_KEY: &str = "centelha-grid-mapa-rascunho";

/// O intervalo do rascunho, em ms.
const DRAFT_MS: i32 = 5000;

/// A tolerância do encaixe, em px da tela.
const SNAP_PX: f64 = 10.0;

/// O raio do pincel, em cm.
pub const BRUSH_CM: i32 = 30;

/// A ferramenta escolhida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tool {
    Scale,
    Polygon,
    Wall,
    Door,
    Window,
    Secret,
    Brush,
    Pan,
}

const TOOLS: [(Tool, &str); 8] = [
    (Tool::Scale, ids::TOOL_SCALE),
    (Tool::Polygon, ids::TOOL_POLYGON),
    (Tool::Wall, ids::TOOL_WALL),
    (Tool::Door, ids::TOOL_DOOR),
    (Tool::Window, ids::TOOL_WINDOW),
    (Tool::Secret, ids::TOOL_SECRET),
    (Tool::Brush, ids::TOOL_BRUSH),
    (Tool::Pan, ids::TOOL_PAN),
];

/// A imagem de fundo: o bitmap, o WebP gravado e quantos cm vale um px.
struct Picture {
    bitmap: ImageBitmap,
    webp: Option<Blob>,
    cm_per_px: f64,
}

struct App {
    win: Window,
    doc: Document,
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    status: Option<Element>,
    out: Option<Element>,
    editor: Editor,
    tool: Tool,
    /// px da tela por cm, e o deslocamento em px.
    zoom: f64,
    pan: (f64, f64),
    picture: Option<Picture>,
    pending: Vec<(i32, i32)>,
    door_wall: Option<usize>,
    hover: Option<Snap>,
    brush: Vec<(i32, i32)>,
    brushing: bool,
    brush_ms: Vec<f64>,
    drag: Option<(f64, f64)>,
    compiled: Option<Compiled>,
    message: String,
    image_timing: Option<image::Timing>,
    long_tasks: Rc<RefCell<Vec<f64>>>,
}

thread_local! {
    static APP: RefCell<Option<Rc<RefCell<App>>>> = const { RefCell::new(None) };
}

fn by_id(doc: &Document, id: &str) -> Option<Element> {
    doc.get_element_by_id(id)
}

fn input(doc: &Document, id: &str) -> Option<HtmlInputElement> {
    by_id(doc, id).and_then(|e| e.dyn_into().ok())
}

fn now(win: &Window) -> f64 {
    win.performance().map_or(0.0, |p| p.now())
}

fn door(tool: Tool) -> OpeningPart {
    match tool {
        Tool::Window => OpeningPart {
            kind: OpeningKind::Window,
            initial: DoorState::Closed,
            secret: false,
            opener: Opener::Everyone,
        },
        Tool::Secret => OpeningPart {
            kind: OpeningKind::Door,
            initial: DoorState::Closed,
            secret: true,
            opener: Opener::Master,
        },
        _ => OpeningPart {
            kind: OpeningKind::Door,
            initial: DoorState::Closed,
            secret: false,
            opener: Opener::Everyone,
        },
    }
}

impl App {
    fn say(&mut self, msg: impl Into<String>) {
        self.message = msg.into();
        if let Some(s) = &self.status {
            s.set_text_content(Some(&self.message));
        }
    }

    fn to_cm(&self, x: f64, y: f64) -> (i32, i32) {
        (
            ((x - self.pan.0) / self.zoom).round() as i32,
            ((y - self.pan.1) / self.zoom).round() as i32,
        )
    }

    fn to_px(&self, p: (i32, i32)) -> (f64, f64) {
        (
            f64::from(p.0) * self.zoom + self.pan.0,
            f64::from(p.1) * self.zoom + self.pan.1,
        )
    }

    fn snap_tol(&self) -> i32 {
        (SNAP_PX / self.zoom).ceil() as i32
    }

    fn fit(&mut self) {
        let (cw, ch) = (
            f64::from(self.canvas.width()),
            f64::from(self.canvas.height()),
        );
        let map = self.editor.map();
        let (w, h) = (f64::from(map.width()), f64::from(map.height()));
        self.zoom = (cw / w).min(ch / h) * 0.95;
        self.pan = ((cw - w * self.zoom) / 2.0, (ch - h * self.zoom) / 2.0);
    }

    fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.pending.clear();
        self.door_wall = None;
        for (t, id) in TOOLS {
            if let Some(b) = by_id(&self.doc, id) {
                let _ = b.set_attribute("aria-pressed", if t == tool { "true" } else { "false" });
            }
        }
        self.draw();
    }

    fn region_kind(&self) -> (RegionKind, Option<Slope>) {
        let kind = by_id(&self.doc, ids::KIND)
            .and_then(|e| e.dyn_into::<HtmlSelectElement>().ok())
            .map(|s| s.value())
            .unwrap_or_default();
        let height =
            input(&self.doc, ids::HEIGHT).and_then(|i| i.value().trim().parse::<i32>().ok());
        if kind == "dificil" {
            (RegionKind::Difficult, None)
        } else {
            (RegionKind::Floor, height.map(Slope::Flat))
        }
    }

    fn report(&mut self, what: &str, r: Result<String, EditError>) {
        match r {
            Ok(m) => self.say(format!("{what}: {m}")),
            Err(e) => self.say(format!("{what}: não entrou ({e:?})")),
        }
        self.draw();
    }

    /// O clique com a ferramenta de agora, no ponto já encaixado. `finish` fecha o polígono ou o muro.
    fn click(&mut self, p: (i32, i32), finish: bool) {
        match self.tool {
            Tool::Polygon => {
                let closes = self.pending.first() == Some(&p) && self.pending.len() >= 3;
                if closes || finish {
                    let pts = std::mem::take(&mut self.pending);
                    let (kind, slope) = self.region_kind();
                    let r = self.editor.add_region(kind, &pts, slope);
                    self.report(
                        "região",
                        r.map(|i| format!("região {i}, {} vértices", pts.len())),
                    );
                } else {
                    self.pending.push(p);
                }
            }
            Tool::Wall => {
                if finish {
                    let pts = std::mem::take(&mut self.pending);
                    let r = self.editor.add_walls(&pts, 20, true);
                    let n = pts.len().saturating_sub(1);
                    self.report("muro", r.map(|i| format!("{n} trechos a partir do {i}")));
                } else {
                    self.pending.push(p);
                }
            }
            Tool::Door | Tool::Window | Tool::Secret => {
                if let (Some(w), Some(&from)) = (self.door_wall, self.pending.first()) {
                    self.pending.clear();
                    self.door_wall = None;
                    let r = self.editor.cut(w, from, p, door(self.tool));
                    self.report(
                        "abertura",
                        r.map(|c| {
                            format!(
                                "muro {}, vão de {} cm (passa peça de até {} cm de raio)",
                                c.opening, c.width, c.passes_radius
                            )
                        }),
                    );
                } else if let Some(w) = self.editor.nearest_wall(p, self.snap_tol().max(5)) {
                    self.door_wall = Some(w);
                    self.pending = vec![p];
                    self.say(format!("muro {w}: clique na outra ponta do vão"));
                } else {
                    self.say("clique sobre um muro");
                }
            }
            Tool::Scale => {
                self.pending.push(p);
                if self.pending.len() == 2 {
                    self.apply_scale();
                }
            }
            Tool::Brush | Tool::Pan => {}
        }
        self.draw();
    }

    /// A escala por dois pontos e a distância: a imagem e o que já está desenhado acompanham.
    fn apply_scale(&mut self) {
        let pts = std::mem::take(&mut self.pending);
        let (a, b) = (pts[0], pts[1]);
        let measured = (f64::from(a.0 - b.0).powi(2) + f64::from(a.1 - b.1).powi(2)).sqrt();
        let meters = input(&self.doc, ids::DISTANCE)
            .and_then(|i| i.value().replace(',', ".").trim().parse::<f64>().ok())
            .unwrap_or(0.0);
        if measured < 1.0 || meters <= 0.0 {
            self.say("escala: marque dois pontos diferentes e diga a distância em metros");
            return;
        }
        let f = meters * 100.0 / measured;
        let mut parts = self.editor.map().parts();
        let s = |v: i32| (f64::from(v) * f).round() as i32;
        parts.width = s(parts.width).max(1);
        parts.height = s(parts.height).max(1);
        let sp =
            |p: centelha_grid::Point| centelha_grid::Point::new(s(p.x()), s(p.y())).unwrap_or(p);
        for r in &mut parts.regions {
            for p in &mut r.points {
                *p = sp(*p);
            }
        }
        for w in &mut parts.walls {
            if let Some(nw) = crate::cut::piece(&w.wall, sp(w.wall.a()), sp(w.wall.b())) {
                w.wall = nw;
            }
        }
        // a beira vai sempre com espessura 0 (o motor não guarda espessura nem alturas nela)
        parts.edges = parts
            .edges
            .iter()
            .filter_map(|e| centelha_grid::path::Wall::new(sp(e.a()), sp(e.b()), 0).ok())
            .collect();
        match Map::from_parts(parts) {
            Ok(m) => {
                self.editor.replace(m);
                if let Some(p) = &mut self.picture {
                    p.cm_per_px *= f;
                }
                let density = self.picture.as_ref().map(|p| 100.0 / p.cm_per_px);
                self.fit();
                self.say(format!(
                    "escala: {:.1} px por metro; mapa de {:.1} × {:.1} m",
                    density.unwrap_or(0.0),
                    f64::from(self.editor.map().width()) / 100.0,
                    f64::from(self.editor.map().height()) / 100.0
                ));
                if density.is_some_and(|d| d > image::MAX_DENSITY) {
                    self.reduce_picture();
                }
            }
            Err(e) => self.say(format!("escala: o motor recusou ({e:?})")),
        }
    }

    /// Reduz a imagem para a densidade máxima (depois da escala).
    fn reduce_picture(&mut self) {
        let Some(p) = &self.picture else { return };
        let (w, h) = (p.bitmap.width(), p.bitmap.height());
        let target = image::target_size(w, h, Some(p.cm_per_px));
        if target == (w, h) {
            return;
        }
        let cm_per_px = p.cm_per_px * f64::from(w) / f64::from(target.0);
        let Some(blob) = p.webp.clone() else { return };
        spawn_local(async move {
            let Some(app) = APP.with(|a| a.borrow().clone()) else {
                return;
            };
            let (win, doc) = {
                let a = app.borrow();
                (a.win.clone(), a.doc.clone())
            };
            if let Ok(bmp) = image::bitmap(&win, &blob, Some(target)).await {
                let webp = image::webp(&doc, &bmp).await.ok();
                let mut a = app.borrow_mut();
                a.picture = Some(Picture {
                    bitmap: bmp,
                    webp,
                    cm_per_px,
                });
                a.say(format!(
                    "imagem reduzida a {} × {} px (150 px por metro)",
                    target.0, target.1
                ));
                a.draw();
            }
        });
    }

    fn draw(&self) {
        let ctx = &self.ctx;
        let (cw, ch) = (
            f64::from(self.canvas.width()),
            f64::from(self.canvas.height()),
        );
        ctx.set_fill_style_str("#1d1b19");
        ctx.fill_rect(0.0, 0.0, cw, ch);
        let map = self.editor.map();
        let (x0, y0) = self.to_px((0, 0));
        let (x1, y1) = self.to_px((map.width(), map.height()));
        ctx.set_fill_style_str("#3a352f");
        ctx.fill_rect(x0, y0, x1 - x0, y1 - y0);
        if let Some(p) = &self.picture {
            let w = f64::from(p.bitmap.width()) * p.cm_per_px * self.zoom;
            let h = f64::from(p.bitmap.height()) * p.cm_per_px * self.zoom;
            let _ = ctx.draw_image_with_image_bitmap_and_dw_and_dh(&p.bitmap, x0, y0, w, h);
        }
        for r in map.regions() {
            let pts: Vec<(i32, i32)> = r.points().iter().map(|p| (p.x(), p.y())).collect();
            let (fill, line) = match r.kind() {
                RegionKind::Floor => ("rgba(80, 140, 220, 0.25)", "#5f9be0"),
                RegionKind::Difficult => ("rgba(230, 150, 50, 0.3)", "#e09a3a"),
            };
            self.path(&pts, true);
            ctx.set_fill_style_str(fill);
            ctx.fill();
            ctx.set_stroke_style_str(line);
            ctx.set_line_width(1.5);
            ctx.stroke();
        }
        let openings = map.openings();
        for (i, w) in map.walls().iter().enumerate() {
            let o = openings.iter().find(|o| o.wall() == i);
            let color = match o {
                None if map.hides().get(i).copied().unwrap_or(true) => "#ece6da",
                None => "#9d968a",
                Some(o) if o.secret() => "#d04ad0",
                Some(o) if o.kind() == OpeningKind::Window => "#5ec8e8",
                Some(_) => "#a8642c",
            };
            self.path(&[(w.a().x(), w.a().y()), (w.b().x(), w.b().y())], false);
            ctx.set_stroke_style_str(color);
            ctx.set_line_width((f64::from(w.thickness()) * self.zoom).max(2.0));
            ctx.stroke();
        }
        // o que está sendo feito
        if !self.pending.is_empty() {
            let mut pts = self.pending.clone();
            if let Some(h) = self.hover {
                pts.push(h.point);
            }
            self.path(&pts, false);
            ctx.set_stroke_style_str("#f5d061");
            ctx.set_line_width(2.0);
            ctx.stroke();
        }
        if self.brushing && !self.brush.is_empty() {
            self.path(&self.brush, false);
            ctx.set_stroke_style_str("rgba(120, 220, 120, 0.6)");
            ctx.set_line_width(f64::from(2 * BRUSH_CM) * self.zoom);
            ctx.stroke();
        }
        if let Some(h) = self.hover {
            let (x, y) = self.to_px(h.point);
            ctx.begin_path();
            let _ = ctx.arc(x, y, 5.0, 0.0, std::f64::consts::TAU);
            ctx.set_stroke_style_str(match h.kind {
                SnapKind::Vertex => "#ff6060",
                SnapKind::Edge => "#60ff60",
                SnapKind::Angle => "#60a0ff",
                SnapKind::Free => "#ffffff",
            });
            ctx.set_line_width(2.0);
            ctx.stroke();
        }
    }

    fn path(&self, pts: &[(i32, i32)], close: bool) {
        self.ctx.begin_path();
        for (k, &p) in pts.iter().enumerate() {
            let (x, y) = self.to_px(p);
            if k == 0 {
                self.ctx.move_to(x, y);
            } else {
                self.ctx.line_to(x, y);
            }
        }
        if close {
            self.ctx.close_path();
        }
    }

    /// O fim de um traço do pincel: a máscara, o polígono e as regiões. Mede do soltar ao pronto.
    fn finish_brush(&mut self) {
        self.brushing = false;
        let pts = std::mem::take(&mut self.brush);
        if pts.is_empty() {
            return;
        }
        let t0 = now(&self.win);
        let (kind, slope) = self.region_kind();
        let mut added = 0;
        let mut refused = 0;
        for r in brush_regions(&pts, BRUSH_CM) {
            match self.editor.add_region(kind, &r, slope) {
                Ok(_) => added += 1,
                Err(_) => refused += 1,
            }
        }
        let ms = now(&self.win) - t0;
        self.brush_ms.push(ms);
        self.say(format!(
            "pincel: {added} região(ões), {refused} recusada(s), {ms:.1} ms do soltar ao polígono"
        ));
        self.draw();
    }

    fn state_json(&self) -> String {
        let map = self.editor.map();
        let (undo, redo) = self.editor.steps();
        let pic = self.picture.as_ref().map(|p| {
            serde_json::json!({
                "w": p.bitmap.width(), "h": p.bitmap.height(),
                "px_por_m": 100.0 / p.cm_per_px,
                "webp": p.webp.as_ref().map(Blob::size),
            })
        });
        let timing = self.image_timing.as_ref().map(|t| {
            serde_json::json!({
                "bitmap_ms": t.bitmap_ms, "textura_ms": t.texture_ms, "total_ms": t.total_ms,
                "origem": [t.source.0, t.source.1], "ficou": [t.size.0, t.size.1],
            })
        });
        serde_json::json!({
            "largura": map.width(), "altura": map.height(),
            "regioes": map.regions().len(), "muros": map.walls().len(),
            "aberturas": map.openings().len(),
            "desfazer": undo, "refazer": redo,
            "ferramenta": format!("{:?}", self.tool),
            "mensagem": self.message,
            "pincel_ms": self.brush_ms,
            "imagem": pic,
            "imagem_tempos": timing,
            "tarefas_longas_ms": *self.long_tasks.borrow(),
            "compilado": self.compiled.as_ref().map(|c| format!("{:016x}", codec::hash(c))),
        })
        .to_string()
    }
}

fn with_app(f: impl FnOnce(&mut App)) {
    if let Some(app) = APP.with(|a| a.borrow().clone()) {
        f(&mut app.borrow_mut());
    }
}

fn listen<E: JsCast + 'static>(
    target: &web_sys::EventTarget,
    kind: &str,
    mut f: impl FnMut(E) + 'static,
) {
    let cb = Closure::<dyn FnMut(Event)>::new(move |e: Event| {
        if let Ok(e) = e.dyn_into::<E>() {
            f(e);
        }
    });
    let _ = target.add_event_listener_with_callback(kind, cb.as_ref().unchecked_ref());
    cb.forget();
}

/// Baixa um arquivo com o nome dado.
fn download(doc: &Document, name: &str, blob: &Blob) {
    let Ok(url) = Url::create_object_url_with_blob(blob) else {
        return;
    };
    if let Some(a) = doc
        .create_element("a")
        .ok()
        .and_then(|e| e.dyn_into::<HtmlAnchorElement>().ok())
    {
        a.set_href(&url);
        a.set_download(name);
        a.click();
    }
    let _ = Url::revoke_object_url(&url);
}

fn bytes_blob(bytes: &[u8], mime: &str) -> Option<Blob> {
    let arr = js_sys::Uint8Array::from(bytes);
    let parts = Array::of1(&arr);
    let opts = BlobPropertyBag::new();
    opts.set_type(mime);
    Blob::new_with_u8_array_sequence_and_options(&parts, &opts).ok()
}

/// Sobe a imagem: do arquivo à textura (medida 1) e ao WebP. `cm_per_px` é a escala do arquivo, se vier (UVTT).
async fn load_picture(blob: Blob, cm_per_px: Option<f64>) -> Result<image::Timing, JsValue> {
    let app = APP.with(|a| a.borrow().clone()).ok_or("sem app")?;
    let (win, doc) = {
        let a = app.borrow();
        (a.win.clone(), a.doc.clone())
    };
    let (timing, bmp) = image::pipeline(&win, &doc, &blob, cm_per_px).await?;
    let webp = image::webp(&doc, &bmp).await.ok();
    let mut a = app.borrow_mut();
    // sem escala, 1 px vale 1 cm (100 px/m) até a ferramenta de escala dizer outra coisa
    let cm = cm_per_px.map_or(1.0, |c| {
        c * f64::from(timing.source.0) / f64::from(timing.size.0)
    });
    a.picture = Some(Picture {
        bitmap: bmp,
        webp,
        cm_per_px: cm,
    });
    a.image_timing = Some(timing.clone());
    Ok(timing)
}

async fn read_text(file: &web_sys::File) -> Option<String> {
    JsFuture::from(file.text()).await.ok()?.as_string()
}

type Action = fn(&mut App);

fn wire_buttons(doc: &Document) {
    for (tool, id) in TOOLS {
        if let Some(b) = by_id(doc, id) {
            listen::<Event>(&b, "click", move |_| with_app(|a| a.set_tool(tool)));
        }
    }
    let buttons: [(&str, Action); 6] = [
        (ids::UNDO, |a| {
            let ok = a.editor.undo();
            a.say(if ok { "desfeito" } else { "nada a desfazer" });
            a.draw();
        }),
        (ids::REDO, |a| {
            let ok = a.editor.redo();
            a.say(if ok { "refeito" } else { "nada a refazer" });
            a.draw();
        }),
        (ids::COMPILE, |a| {
            let t0 = now(&a.win);
            let c = compile(a.editor.map());
            let ms = now(&a.win) - t0;
            let bin = codec::encode(&c);
            a.say(format!(
                "compilado em {ms:.0} ms: {} B em binário, hash {:016x}",
                bin.len(),
                codec::hash(&c)
            ));
            a.compiled = Some(c);
        }),
        (ids::SAVE, |a| {
            if let Some(b) = bytes_blob(a.editor.save().as_bytes(), "application/json") {
                download(&a.doc, "mapa.json", &b);
            }
            if let Some(b) = bytes_blob(a.editor.save_players().as_bytes(), "application/json") {
                download(&a.doc, "mapa.jogadores.json", &b);
            }
        }),
        (ids::SAVE_COMPILED, |a| {
            let c = a
                .compiled
                .clone()
                .unwrap_or_else(|| compile(a.editor.map()));
            if let Some(b) = bytes_blob(&codec::encode(&c), "application/octet-stream") {
                download(&a.doc, "mapa.compilado.bin", &b);
            }
        }),
        (ids::SAVE_IMAGE, |a| {
            if let Some(b) = a.picture.as_ref().and_then(|p| p.webp.clone()) {
                download(&a.doc, "mapa.webp", &b);
            } else {
                a.say("sem imagem");
            }
        }),
    ];
    for (id, f) in buttons {
        if let Some(b) = by_id(doc, id) {
            listen::<Event>(&b, "click", move |_| with_app(f));
        }
    }
    if let Some(b) = by_id(doc, ids::MEASURE) {
        listen::<Event>(&b, "click", move |_| {
            with_app(|a| a.say("medindo..."));
            spawn_local(async {
                let out = measure::run().await;
                with_app(|a| {
                    if let Some(o) = &a.out {
                        o.set_text_content(Some(&out));
                    }
                    a.say("medidas prontas");
                });
            });
        });
    }
}

fn wire_files(doc: &Document) {
    if let Some(i) = input(doc, ids::IMAGE) {
        let el = i.clone();
        listen::<Event>(&i, "change", move |_| {
            let Some(file) = el.files().and_then(|f| f.get(0)) else {
                return;
            };
            spawn_local(async move {
                let r = load_picture(file.into(), None).await;
                with_app(|a| {
                    match r {
                        Ok(t) => {
                            let map = a.editor.map();
                            // o mapa em branco ganha o tamanho da imagem (1 px = 1 cm até a escala)
                            if map.walls().is_empty()
                                && map.regions().is_empty()
                                && let Ok(e) =
                                    Editor::blank("Mapa novo", t.size.0 as i32, t.size.1 as i32)
                            {
                                a.editor.replace(e.map().clone());
                                a.fit();
                            }
                            a.say(format!(
                                "imagem: {} × {} px (de {} × {}), {:.0} ms até a textura; marque a escala",
                                t.size.0, t.size.1, t.source.0, t.source.1, t.total_ms
                            ));
                        }
                        Err(e) => a.say(format!("imagem: falhou ({e:?})")),
                    }
                    a.draw();
                });
            });
        });
    }
    if let Some(i) = input(doc, ids::UVTT) {
        let el = i.clone();
        listen::<Event>(&i, "change", move |_| {
            let Some(file) = el.files().and_then(|f| f.get(0)) else {
                return;
            };
            spawn_local(async move {
                if let Some(text) = read_text(&file).await {
                    import_uvtt(text, file.name()).await;
                }
            });
        });
    }
    if let Some(i) = input(doc, ids::OPEN) {
        let el = i.clone();
        listen::<Event>(&i, "change", move |_| {
            let Some(file) = el.files().and_then(|f| f.get(0)) else {
                return;
            };
            spawn_local(async move {
                let Some(text) = read_text(&file).await else {
                    return;
                };
                with_app(|a| {
                    match Map::from_json(&text) {
                        Ok(m) => {
                            a.editor.replace(m);
                            a.fit();
                            a.say("mapa aberto");
                        }
                        Err(e) => a.say(format!("o motor recusou o arquivo ({e:?})")),
                    }
                    a.draw();
                });
            });
        });
    }
}

fn wire_canvas(canvas: &HtmlCanvasElement, doc: &Document) {
    listen::<PointerEvent>(canvas, "pointerdown", move |e| {
        with_app(|a| {
            let (x, y) = (f64::from(e.offset_x()), f64::from(e.offset_y()));
            if a.tool == Tool::Pan || e.button() == 2 || e.shift_key() {
                a.drag = Some((x, y));
                return;
            }
            if a.tool == Tool::Brush {
                a.brushing = true;
                a.brush = vec![a.to_cm(x, y)];
                return;
            }
            let p = a.hover.map_or_else(|| a.to_cm(x, y), |h| h.point);
            a.click(p, e.detail() >= 2);
        });
    });
    listen::<PointerEvent>(canvas, "pointermove", move |e| {
        with_app(|a| {
            let (x, y) = (f64::from(e.offset_x()), f64::from(e.offset_y()));
            if let Some((px, py)) = a.drag {
                a.pan.0 += x - px;
                a.pan.1 += y - py;
                a.drag = Some((x, y));
            } else if a.brushing {
                let p = a.to_cm(x, y);
                a.brush.push(p);
            } else {
                let p = a.to_cm(x, y);
                let tol = a.snap_tol();
                a.hover = Some(snap(a.editor.map(), p, a.pending.last().copied(), tol));
            }
            a.draw();
        });
    });
    listen::<PointerEvent>(canvas, "pointerup", move |_| {
        with_app(|a| {
            a.drag = None;
            if a.brushing {
                a.finish_brush();
            }
        });
    });
    listen::<WheelEvent>(canvas, "wheel", move |e| {
        e.prevent_default();
        with_app(|a| {
            let (x, y) = (f64::from(e.offset_x()), f64::from(e.offset_y()));
            let f = if e.delta_y() < 0.0 { 1.15 } else { 1.0 / 1.15 };
            a.pan = (x - (x - a.pan.0) * f, y - (y - a.pan.1) * f);
            a.zoom *= f;
            a.draw();
        });
    });
    listen::<Event>(canvas, "contextmenu", |e| e.prevent_default());
    listen::<KeyboardEvent>(doc, "keydown", move |e| {
        with_app(|a| {
            let k = e.key();
            if (e.ctrl_key() || e.meta_key()) && k == "z" {
                a.editor.undo();
            } else if (e.ctrl_key() || e.meta_key()) && k == "y" {
                a.editor.redo();
            } else if k == "Escape" {
                a.pending.clear();
                a.door_wall = None;
            } else if k == "Enter" {
                if let Some(&p) = a.pending.last() {
                    a.click(p, true);
                }
            } else {
                return;
            }
            a.draw();
        });
    });
}

fn wire(app: &Rc<RefCell<App>>) {
    let (doc, canvas, win) = {
        let a = app.borrow();
        (a.doc.clone(), a.canvas.clone(), a.win.clone())
    };
    wire_buttons(&doc);
    wire_files(&doc);
    wire_canvas(&canvas, &doc);
    // o rascunho a cada 5 s, só quando mudou
    let draft = Closure::<dyn FnMut()>::new(move || {
        with_app(|a| {
            if a.editor.take_dirty()
                && let Ok(Some(s)) = a.win.local_storage()
            {
                let _ = s.set_item(DRAFT_KEY, &a.editor.save());
            }
        });
    });
    let _ = win.set_interval_with_callback_and_timeout_and_arguments_0(
        draft.as_ref().unchecked_ref(),
        DRAFT_MS,
    );
    draft.forget();
}

/// O tipo da imagem pelos primeiros bytes (PNG, WebP ou JPEG), como o importador do Foundry faz.
fn sniff(bytes: &[u8]) -> &'static str {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => "image/webp",
        [0xff, 0xd8, ..] => "image/jpeg",
        _ => "application/octet-stream",
    }
}

/// Importa o texto de um UVTT: o mapa e a imagem que vem dentro.
async fn import_uvtt(text: String, name: String) {
    let square = APP
        .with(|a| a.borrow().clone())
        .and_then(|a| input(&a.borrow().doc, ids::SQUARE))
        .and_then(|i| i.value().trim().parse::<i32>().ok())
        .unwrap_or(uvtt::SQUARE_CM);
    let imp = match uvtt::import(&text, square, &name) {
        Ok(imp) => imp,
        Err(e) => {
            with_app(|a| a.say(format!("UVTT: não deu ({e:?})")));
            return;
        }
    };
    let map = Map::from_parts(imp.parts.clone());
    let summary = format!(
        "UVTT: {} trechos, {} vãos cortados, {} entre muros, {} fora do mapa, {} sem muro {:?}",
        imp.parts.walls.len(),
        imp.cut,
        imp.between,
        imp.outside,
        imp.unmatched.len(),
        imp.unmatched
    );
    with_app(|a| {
        match map {
            Ok(m) => {
                a.editor.replace(m);
                a.fit();
                a.say(summary.clone());
            }
            Err(e) => a.say(format!("UVTT: o motor recusou ({e:?})")),
        }
        a.draw();
    });
    // a imagem: base64 para Blob, e a escala pelo pixels_per_grid
    if let Some(b64) = imp.image
        && let Some(win) = web_sys::window()
        && let Ok(bin) = win.atob(&b64)
    {
        let bytes: Vec<u8> = bin.chars().map(|c| c as u32 as u8).collect();
        if let Some(blob) = bytes_blob(&bytes, sniff(&bytes)) {
            let cm_per_px = f64::from(square) / f64::from(imp.pixels_per_grid.max(1));
            let r = load_picture(blob, Some(cm_per_px)).await;
            with_app(|a| {
                if let Err(e) = r {
                    a.say(format!("{summary}; a imagem falhou ({e:?})"));
                }
                a.draw();
            });
        }
    }
}

fn expose(win: &Window) {
    let obj = js_sys::Object::new();
    let estado = Closure::<dyn Fn() -> JsValue>::new(|| {
        let mut s = String::new();
        with_app(|a| s = a.state_json());
        JsValue::from_str(&s)
    });
    let _ = Reflect::set(&obj, &JsValue::from_str("estado"), estado.as_ref());
    estado.forget();
    let medir = Closure::<dyn Fn() -> Promise>::new(|| {
        future_to_promise(async { Ok(JsValue::from_str(&measure::run().await)) })
    });
    let _ = Reflect::set(&obj, &JsValue::from_str("medir"), medir.as_ref());
    medir.forget();
    let uvtt_fn =
        Closure::<dyn Fn(String, String) -> Promise>::new(|text: String, name: String| {
            future_to_promise(async move {
                import_uvtt(text, name).await;
                let mut s = String::new();
                with_app(|a| s = a.state_json());
                Ok(JsValue::from_str(&s))
            })
        });
    let _ = Reflect::set(&obj, &JsValue::from_str("uvtt"), uvtt_fn.as_ref());
    uvtt_fn.forget();
    let _ = Reflect::set(win, &JsValue::from_str("centelhaMapa"), &obj);
}

/// As tarefas longas (acima de 50 ms), pela `PerformanceObserver`, para a medida 1.
fn observe_long_tasks(list: Rc<RefCell<Vec<f64>>>) {
    let cb = Closure::<dyn FnMut(web_sys::PerformanceObserverEntryList)>::new(
        move |entries: web_sys::PerformanceObserverEntryList| {
            for e in entries.get_entries().iter() {
                if let Ok(d) = Reflect::get(&e, &JsValue::from_str("duration")) {
                    list.borrow_mut().push(d.as_f64().unwrap_or(0.0));
                }
            }
        },
    );
    if let Ok(obs) = web_sys::PerformanceObserver::new(cb.as_ref().unchecked_ref()) {
        let init =
            web_sys::PerformanceObserverInit::new(&Array::of1(&JsValue::from_str("longtask")));
        obs.observe(&init);
    }
    cb.forget();
}

/// As tarefas longas vistas até agora.
fn long_tasks() -> Vec<f64> {
    let mut out = Vec::new();
    with_app(|a| out = a.long_tasks.borrow().clone());
    out
}

/// Liga a página.
pub fn start() {
    let Some(win) = web_sys::window() else { return };
    let Some(doc) = win.document() else { return };
    let Some(canvas) =
        by_id(&doc, ids::CANVAS).and_then(|e| e.dyn_into::<HtmlCanvasElement>().ok())
    else {
        return;
    };
    let Ok(Some(ctx)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = ctx.dyn_into::<CanvasRenderingContext2d>() else {
        return;
    };
    // o canvas no tamanho em que aparece
    if let Some(el) = canvas.dyn_ref::<HtmlElement>() {
        let (w, h) = (el.client_width().max(300), el.client_height().max(200));
        canvas.set_width(w as u32);
        canvas.set_height(h as u32);
    }
    // o rascunho, se houver; senão um mapa em branco de 20 × 15 m
    let draft = win
        .local_storage()
        .ok()
        .flatten()
        .and_then(|s| s.get_item(DRAFT_KEY).ok().flatten())
        .and_then(|t| Map::from_json(&t).ok());
    let recovered = draft.is_some();
    let editor = match draft {
        Some(m) => Editor::new(m),
        None => match Editor::blank("Mapa novo", 2000, 1500) {
            Ok(e) => e,
            Err(_) => return,
        },
    };
    let long = Rc::new(RefCell::new(Vec::new()));
    observe_long_tasks(long.clone());
    let app = App {
        win: win.clone(),
        doc: doc.clone(),
        canvas,
        ctx,
        status: by_id(&doc, ids::STATUS),
        out: by_id(&doc, ids::OUTPUT),
        editor,
        tool: Tool::Polygon,
        zoom: 1.0,
        pan: (0.0, 0.0),
        picture: None,
        pending: Vec::new(),
        door_wall: None,
        hover: None,
        brush: Vec::new(),
        brushing: false,
        brush_ms: Vec::new(),
        drag: None,
        compiled: None,
        message: String::new(),
        image_timing: None,
        long_tasks: long,
    };
    let app = Rc::new(RefCell::new(app));
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    wire(&app);
    expose(&win);
    let mut a = app.borrow_mut();
    a.fit();
    a.set_tool(Tool::Polygon);
    a.say(if recovered {
        "rascunho recuperado"
    } else {
        "pronto"
    });
    a.draw();
}
