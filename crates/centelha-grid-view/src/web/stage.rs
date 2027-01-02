//! O palco das páginas do combate da mesa (tarefa 145): o canvas com a cena, a câmera, o ponteiro, o que está sob ele,
//! os rótulos, a régua e as peças andando. A página do Mestre e a do jogador o têm por dentro; o que cada clique faz,
//! a prévia e os painéis são delas.

use std::cell::{Cell, RefCell};

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{
    Element, HtmlCanvasElement, HtmlElement, KeyboardEvent, PointerEvent, WheelEvent, Window,
};

use centelha_grid::Point;

use super::drawer;
use super::gl::Renderer;
use super::pictures::Pictures;
use super::{Config, Drag, MAX_PIXELS, by_id, config, context, show_error};
use crate::board::{self, Board, Route};
use crate::camera::Camera;
use crate::math::Vec3;
use crate::names::{Want, stack};
use crate::num::fixed;
#[cfg(any(feature = "mestre", feature = "jogador"))]
use crate::orders::Area;
use crate::pick::{Hit, pick, ray_region, to_cm};
use crate::scene::{Piece, Scene};
use crate::way::{self, Changed, NO_WAY, Way};

/// A velocidade das peças andando na tela, em metros por segundo (só o desenho).
const WALK_M_PER_S: f32 = 4.0;
/// Uma peça andando na tela: pelo caminho do evento, de ponto em ponto.
#[derive(Debug, Clone)]
pub(super) struct Walk {
    pub(super) piece: usize,
    pub(super) via: Vec<(i32, i32)>,
    /// O instante de cada ponto no Tick, de 0 a 1000; vazia, a peça anda na velocidade de sempre.
    pub(super) at: Vec<u16>,
}

#[derive(Debug, Clone)]
struct Anim {
    walks: Vec<Walk>,
    started: Option<f64>,
    ms: f64,
}

/// O quadro: um só, guardado para sempre.
type FrameCb = Closure<dyn FnMut(f64)>;

thread_local! {
    static RAF: RefCell<Option<FrameCb>> = const { RefCell::new(None) };
}

/// O que a página faz a cada quadro pedido.
pub(super) fn on_frame(f: fn(f64)) {
    RAF.with(|c| *c.borrow_mut() = Some(Closure::new(f)));
}

/// Quanto a seta leva o ponto do teclado, em metros: sozinha, e com Shift.
const KEY_STEP_M: f32 = 0.25;
const KEY_LEAP_M: f32 = 1.0;

/// O que a tecla pediu, com o foco no tabuleiro.
pub(super) enum Key {
    /// O ponto andou.
    Aim,
    /// O clique no ponto.
    Click(Point),
    /// A próxima peça, ou a anterior.
    Next(bool),
}

/// Onde o ponteiro está no canvas, em pixels, e se o Shift está apertado.
#[derive(Clone, Copy)]
pub(super) struct At {
    x: f64,
    y: f64,
    pub(super) shift: bool,
}

/// O chão em `at`, para o Enter do teclado.
pub(super) fn floor_hit(at: Point) -> Hit {
    Hit::Floor {
        x_cm: at.x(),
        z_cm: at.y(),
        y: 0.0,
    }
}

impl From<&PointerEvent> for At {
    fn from(e: &PointerEvent) -> Self {
        Self {
            x: f64::from(e.offset_x()),
            y: f64::from(e.offset_y()),
            shift: e.shift_key(),
        }
    }
}

/// Os `id` do palco na página: os dois rótulos, a régua e o erro do desenho.
pub(super) struct StageIds {
    pub(super) labels: &'static [&'static str; 2],
    pub(super) ruler: &'static str,
    pub(super) error: &'static str,
}

/// O ponto da câmera em pixels de um canvas do tamanho `css`.
fn on_canvas(css: (f64, f64), x: f32, y: f32) -> (f64, f64) {
    (
        ((f64::from(x) * 0.5 + 0.5) * css.0).round(),
        ((0.5 - f64::from(y) * 0.5) * css.1).round(),
    )
}

/// O que o cartão da peça ocupa na tela, em pixels do canvas de tamanho `css`.
fn area_of(cam: &Camera, css: (f64, f64), p: &Piece) -> Option<Area> {
    let c = p.card(cam.sight());
    let (side, up) = (c.right * (p.width * 0.5), c.up * p.height);
    let corners = [c.base - side, c.base + side];
    let mut all: Option<Area> = None;
    for q in corners.into_iter().flat_map(|q| [q, q + up]) {
        let (x, y) = cam.project(q)?;
        let (x, y) = on_canvas(css, x, y);
        let one = Area {
            x0: x,
            y0: y,
            x1: x,
            y1: y,
        };
        all = Some(all.map_or(one, |a| Area {
            x0: a.x0.min(x),
            y0: a.y0.min(y),
            x1: a.x1.max(x),
            y1: a.y1.max(y),
        }));
    }
    all
}

/// O ponto logo acima da peça, para o nome, e a altura do pé dela, em pixels do canvas. Na parede e no teto, são os de cima e de
/// baixo do cartão como ele aparece.
fn ends(cam: &Camera, css: (f64, f64), p: &Piece) -> Option<((f64, f64), f64)> {
    if p.perch.is_some() {
        let a = area_of(cam, css, p)?;
        return Some(((f64::midpoint(a.x0, a.x1), a.y0 - 6.0), a.y1));
    }
    let px = |q: Vec3| cam.project(q).map(|(x, y)| on_canvas(css, x, y));
    let top = px(p.pos + Vec3::new(0.0, p.height + 0.12, 0.0))?;
    Some((top, px(p.pos)?.1))
}

/// Quanto da altura dela a régua fica abaixo do ponto: o `translate` de `.grid-regua`, na folha.
const RULER_DROP: f64 = 0.35;

/// Um nome por cima do canvas. O que já está escrito nele não se escreve de novo.
struct Label {
    el: HtmlElement,
    text: String,
    hidden: bool,
    /// O tamanho do texto, em pixels; zero até a página o medir.
    size: (f64, f64),
    at: Option<(f64, f64)>,
}

impl Label {
    /// Começa escondido.
    fn new(el: HtmlElement) -> Self {
        el.set_hidden(true);
        Self {
            el,
            text: String::new(),
            hidden: false,
            size: (0.0, 0.0),
            at: None,
        }
    }

    /// O texto e o sinal da escondida. O tamanho se mede depois, com todos escritos, para a página se arrumar uma vez só.
    fn write(&mut self, text: &str, hidden: bool) {
        if self.text == text && self.hidden == hidden {
            return;
        }
        text.clone_into(&mut self.text);
        self.hidden = hidden;
        self.size = (0.0, 0.0);
        let _ = self.el.set_attribute("data-nome", text);
        let _ = self.el.toggle_attribute_with_force("data-oculta", hidden);
        // sem lugar na página não há o que medir
        self.el.set_hidden(false);
        self.at = Some((f64::NAN, f64::NAN));
    }

    /// O que está escrito se escreve e se mede de novo: a letra ou a largura do palco mudou.
    fn forget(&mut self) {
        self.text.clear();
    }

    fn measure(&mut self) {
        if self.size.0 <= 0.0 {
            self.size = (
                f64::from(self.el.offset_width()),
                f64::from(self.el.offset_height()),
            );
        }
    }

    /// Leva o meio do lado de baixo ao ponto, ou esconde.
    fn put(&mut self, at: Option<(f64, f64)>) {
        if self.at == at {
            return;
        }
        if let Some((x, y)) = at {
            let _ = self.el.style().set_property(
                "transform",
                &format!("translate({}px, {}px)", fixed(x, 0), fixed(y, 0)),
            );
        }
        if self.at.is_some() != at.is_some() {
            self.el.set_hidden(at.is_none());
        }
        self.at = at;
    }
}

pub(super) struct Stage {
    pub(super) cfg: Config,
    pub(super) win: Window,
    canvas: HtmlCanvasElement,
    /// O nome da peça escolhida e o da que está sob o ponteiro.
    labels: Vec<Label>,
    /// O nome curto de cada peça da cena, na ordem dela.
    tags: Vec<Label>,
    /// Os riscos que ligam à peça o nome que saiu de cima dela, e o que está desenhado neles.
    threads: Option<Element>,
    thread: String,
    /// O que os nomes à vista ocupam, em pixels do canvas.
    named: Vec<Area>,
    ruler_el: Option<HtmlElement>,
    error_el: Option<HtmlElement>,
    pub(super) scene: Scene,
    /// O número da peça de cada índice da cena.
    pub(super) ids: Vec<u32>,
    pub(super) cam: Camera,
    /// Com a gaveta aberta, a câmera de antes e a que trouxe a peça escolhida para o que sobrou do tabuleiro.
    lent: Option<(Camera, Camera)>,
    /// As ilustrações das peças.
    pub(super) pictures: Pictures,
    pub(super) r: Option<Renderer>,
    raf_pending: bool,
    chained: bool,
    pub(super) dirty_inst: bool,
    /// O objeto sob o ponteiro é outro: os muros se desenham de novo.
    pub(super) dirty_walls: bool,
    /// A peça que saiu da parede ou do teto antes da resposta da mesa: o lugar e o apoio, se ela voltar.
    #[cfg(feature = "mestre")]
    off: Option<(usize, (i32, i32), crate::perch::Perch)>,
    drag: Option<Drag>,
    /// A peça que o ponteiro pegou, no modo livre do Mestre: ele a leva, e não a câmera.
    taken: Option<u32>,
    css: (f64, f64),
    size: (i32, i32),
    resize: bool,
    /// O tabuleiro da tela para a régua (os muros, as portas de agora e a grade da busca).
    pub(super) board: Board,
    pub(super) goal: Option<Point>,
    /// O Shift está apertado: o clique no chão poria um ponto de passagem, e o da porta a fecharia depressa.
    pub(super) shift: bool,
    /// Onde o ponteiro parou, enquanto o alvo é o dele, e não o do teclado.
    pub(super) last: Option<At>,
    /// O clique na parede e no teto.
    pub(super) climb: super::climb::Climb,
    /// A peça sob o ponteiro e o botão dela: ver [`Stage::hold`].
    held: Cell<Option<Area>>,
    /// O muro sob o ponteiro.
    pub(super) wall: Option<usize>,
    /// As portas de que o registro ou o botão sob o ponteiro fala: a moldura delas fica até o gesto seguinte.
    pub(super) told: Vec<usize>,
    pub(super) route: Option<Route>,
    pub(super) route_dirty: bool,
    /// A prévia do motor para o gesto sob o ponteiro: o texto e se passa.
    pub(super) preview: Option<(String, bool)>,
    anim: Option<Anim>,
    /// O caminho que a pessoa está escolhendo, com os pontos de passagem, e os rótulos deles.
    way: Way,
    /// A base da peça que está para entrar: onde, o raio e se ela cabe ali.
    #[cfg(feature = "mestre")]
    pub(super) base: Option<(Point, i32, bool)>,
    /// O que a régua do Mestre diz, e onde, no lugar da prévia; e o setor marcado no anel do alvo.
    #[cfg(feature = "mestre")]
    pub(super) gauge: Option<(Vec3, String)>,
    #[cfg(feature = "mestre")]
    pub(super) sector: Option<(usize, u8)>,
    /// Sem peça escolhida, as setas levam o ponto a partir do meio da vista.
    pub(super) free_aim: bool,
    way_els: Vec<HtmlElement>,
    /// A peça que pode ter um caminho traçado agora, e a que está com o "Traçar caminho" ligado.
    walker: Option<u32>,
    tracer: Option<u32>,
    /// A peça com o "Saltar para baixo" ligado: o próximo clique no chão é o salto dela.
    jumper: Option<u32>,
    /// O ponto de passagem que o ponteiro pegou: ele o leva, e não a câmera.
    grab: Option<usize>,
    /// O que dizer do ponto de passagem que se arrasta, ou do que está sob o ponteiro.
    pub(super) stop_told: Option<(String, bool)>,
    /// A hora do clique ou da tecla de agora, e a do que pôs o último ponto: o segundo clique de um clique duplo não o tira. As
    /// duas são as dos próprios eventos, que não mudam se a página demora a tratá-los.
    acted_at: f64,
    put_at: f64,
}

/// A que distância do meio de um ponto de passagem ainda é ele, em pixels: com o mouse e com o dedo.
const STOP_PX: f64 = 14.0;
const STOP_TOUCH_PX: f64 = 22.0;
const DOUBLE_CLICK_MS: f64 = 400.0;

impl Stage {
    pub(super) fn new(
        win: &Window,
        canvas: HtmlCanvasElement,
        at: &StageIds,
        (scene, ids): (Scene, Vec<u32>),
    ) -> Self {
        let el = |id| {
            win.document()
                .and_then(|d| by_id(&d, id))
                .and_then(|e| e.dyn_into::<HtmlElement>().ok())
        };
        let cfg = config(&win.location().search().unwrap_or_default());
        let error_el = el(at.error);
        let r = match context(&canvas, cfg) {
            Some((ctx, _)) => {
                let fog = scene.fog();
                match Renderer::new(ctx.clone(), &scene, cfg.layer, 1, cfg.aa, cfg.aniso, &fog) {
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
        Self {
            cfg,
            win: win.clone(),
            canvas,
            labels: at
                .labels
                .iter()
                .filter_map(|id| el(id))
                .map(Label::new)
                .collect(),
            tags: Vec::new(),
            threads: None,
            thread: String::new(),
            named: Vec::new(),
            ruler_el: el(at.ruler),
            error_el,
            cam: Camera::new(scene.width, scene.height, 1.6),
            board: Board::new(&scene),
            scene,
            ids,
            pictures: Pictures::default(),
            r,
            raf_pending: false,
            chained: false,
            dirty_inst: true,
            dirty_walls: false,
            #[cfg(feature = "mestre")]
            off: None,
            drag: None,
            taken: None,
            lent: None,
            css: (0.0, 0.0),
            size: (0, 0),
            resize: true,
            goal: None,
            shift: false,
            last: None,
            climb: super::climb::Climb::default(),
            held: Cell::new(None),
            wall: None,
            told: Vec::new(),
            route: None,
            route_dirty: false,
            preview: None,
            anim: None,
            way: Way::default(),
            #[cfg(feature = "mestre")]
            base: None,
            #[cfg(feature = "mestre")]
            gauge: None,
            #[cfg(feature = "mestre")]
            sector: None,
            free_aim: false,
            way_els: Vec::new(),
            walker: None,
            tracer: None,
            jumper: None,
            grab: None,
            stop_told: None,
            acted_at: 0.0,
            put_at: f64::NEG_INFINITY,
        }
    }

    /// O desenho ligou.
    pub(super) fn drawing(&self) -> bool {
        self.r.is_some()
    }

    /// As peças estão andando na tela.
    pub(super) fn moving(&self) -> bool {
        self.anim.is_some()
    }

    pub(super) fn request(&mut self) {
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

    pub(super) fn read_size(&mut self) {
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
        self.lend();
    }

    /// A gaveta abriu ou fechou, ou a janela mudou com ela aberta. Se a peça escolhida ficou fora do tabuleiro menor, a câmera
    /// anda até ela aparecer, e volta quando a gaveta fecha, a não ser que a pessoa a tenha mexido.
    fn lend(&mut self) {
        let aspect = self.cam.aspect;
        if let Some((before, after)) = self.lent.take()
            && self.cam == (Camera { aspect, ..after })
        {
            self.cam = Camera { aspect, ..before };
        }
        let open = self.win.document().is_some_and(|d| drawer::is_open(&d));
        let piece = self.selected_id().and_then(|id| self.index_of(id));
        if let Some(p) = piece
            .filter(|_| open)
            .and_then(|i| self.scene.pieces.get(i))
        {
            let before = self.cam;
            if self.cam.bring(p.middle(before.sight())) {
                self.lent = Some((before, self.cam));
            }
        }
    }

    /// O meio do cartão da peça, como a câmera o vê.
    #[cfg(feature = "mestre")]
    pub(super) fn middle_of(&self, p: &Piece) -> Vec3 {
        p.middle(self.cam.sight())
    }

    /// Põe a peça `i` da cena no ponto, no chão. De volta ao lugar de que saiu, ela volta ao apoio que tinha.
    #[cfg(feature = "mestre")]
    pub(super) fn put(&mut self, i: usize, cm: (i32, i32)) {
        let foot = self.scene.foot(cm);
        if let Some(p) = self.scene.pieces.get_mut(i) {
            if let Some(perch) = p.perch.take() {
                self.off = Some((i, p.cm, perch));
            }
            if let Some((_, _, perch)) = self.off.filter(|o| (o.0, o.1) == (i, cm)) {
                p.perch = Some(perch);
            }
            p.cm = cm;
            p.pos = p.lifted(foot);
            self.dirty_inst = true;
        }
    }

    pub(super) fn index_of(&self, id: u32) -> Option<usize> {
        self.ids.iter().position(|&n| n == id)
    }

    pub(super) fn selected_id(&self) -> Option<u32> {
        self.scene.selected.and_then(|i| self.ids.get(i).copied())
    }

    /// O chão sob o ponteiro. O ponteiro capturado sai do tabuleiro, e o raio dele ainda acharia um chão que não se vê.
    pub(super) fn floor_at(&self, at: At) -> Option<Point> {
        let inside = (0.0..=self.css.0).contains(&at.x) && (0.0..=self.css.1).contains(&at.y);
        match self.pick_at(at, true).filter(|_| inside)? {
            Hit::Floor { x_cm, z_cm, .. } => board::point((x_cm, z_cm)),
            _ => None,
        }
    }

    /// O raio da câmera pelo ponteiro.
    pub(super) fn ray(&self, at: At) -> Option<crate::camera::Ray> {
        let (w, h) = (self.css.0.max(1.0), self.css.1.max(1.0));
        let x = (2.0 * at.x / w - 1.0) as f32;
        let y = (1.0 - 2.0 * at.y / h) as f32;
        self.cam.ray(x, y)
    }

    /// O que está sob o ponteiro. Com `floor_only`, só o chão: o cartão de uma peça na frente não tapa o lugar.
    pub(super) fn pick_at(&self, at: At, floor_only: bool) -> Option<Hit> {
        let ray = self.ray(at)?;
        if floor_only {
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
        pick(&self.scene, &ray, self.cam.sight())
    }

    pub(super) fn hover(&mut self, piece: Option<usize>) {
        if self.scene.hovered != piece {
            self.scene.hovered = piece;
            self.held.set(None);
            self.dirty_inst = true;
            self.request();
        }
    }

    pub(super) fn set_goal(&mut self, goal: Option<Point>) {
        if self.goal != goal {
            self.goal = goal;
            self.route_dirty = true;
            self.request();
        }
    }

    /// O Shift desceu ou subiu: a régua troca de regra.
    pub(super) fn set_shift(&mut self, on: bool) {
        if self.shift != on {
            self.shift = on;
            self.route_dirty = true;
            self.request();
        }
    }

    /// O ponteiro parado, com o Shift como está agora, para achar de novo o que há embaixo dele.
    pub(super) fn resting(&self, shift: bool) -> Option<At> {
        let at = self.last.filter(|_| self.drag.is_none())?;
        Some(At { shift, ..at })
    }

    /// O ponteiro parado, no quadro que se vai desenhar: a câmera ou a cena podem ter mudado embaixo dele. Com as peças
    /// andando, fica o que estava.
    pub(super) fn at_rest(&self) -> Option<At> {
        self.resting(self.shift).filter(|_| !self.moving())
    }

    pub(super) fn zoom(&mut self, e: &WheelEvent) {
        self.cam.zoom(libm::expf(e.delta_y() as f32 * 0.001));
        self.request();
    }

    pub(super) fn pointer_down(&mut self, e: &PointerEvent) {
        if let Some(d) = self.drag.as_mut() {
            if d.join(e) {
                // o segundo dedo é da câmera: a peça que o primeiro levava fica onde estava
                self.taken = None;
                self.grab = None;
                self.route_dirty = true;
                self.set_goal(None);
            }
            return;
        }
        let _ = self.canvas.set_pointer_capture(e.pointer_id());
        self.drag = Some(Drag::start(e));
        self.grab = self
            .stop_under(e.into(), e.pointer_type() == "touch")
            .filter(|_| e.button() == 0);
    }

    /// O ponteiro solto passou por cima de `hit`.
    pub(super) fn point_at(&mut self, at: At, hit: Option<Hit>) {
        self.last = Some(at);
        let held = self.held.get().is_some_and(|a| a.has(at.x, at.y));
        self.hover(match hit {
            Some(Hit::Piece(i)) => Some(i),
            _ if held => self.scene.hovered,
            _ => None,
        });
        let floor = match hit {
            Some(Hit::Floor { x_cm, z_cm, .. }) => board::point((x_cm, z_cm)),
            _ => None,
        };
        self.set_goal(floor);
        let wall = match hit {
            Some(Hit::Wall(w)) => Some(w),
            _ => None,
        };
        let thing = match hit {
            Some(Hit::Thing(i)) => Some(i),
            _ => None,
        };
        if self.scene.lit_thing != thing {
            self.scene.lit_thing = thing;
            self.dirty_walls = true;
            self.request();
        }
        self.set_shift(at.shift);
        let over = self.stop_under(at, false).is_some();
        let _ = self.canvas.toggle_attribute_with_force("data-ponto", over);
        if self.wall != wall {
            self.wall = wall;
            self.route_dirty = true;
            self.request();
        }
    }

    /// O movimento do ponteiro que arrasta a câmera. Diz se é ele.
    pub(super) fn drag_to(&mut self, e: &PointerEvent) -> bool {
        if let Some(d) = self.drag.as_mut()
            && d.pinch(e, &mut self.cam, self.css.1 as f32)
        {
            self.request();
            return true;
        }
        let Some(mut d) = self.drag.filter(|d| d.id == e.pointer_id()) else {
            return false;
        };
        let (x, y) = (f64::from(e.client_x()), f64::from(e.client_y()));
        let (dx, dy) = ((x - d.x) as f32, (y - d.y) as f32);
        if !d.moved && dx.abs() + dy.abs() < 4.0 {
            return true;
        }
        d.moved = true;
        self.last = Some(e.into());
        if self.taken.is_some() || self.grab.is_some() {
            self.drag = Some(d);
            let floor = self.floor_at(e.into());
            self.wall = None;
            self.set_goal(floor);
            return true;
        }
        d.x = x;
        d.y = y;
        if d.pan {
            self.cam.pan(dx, dy, self.css.1 as f32);
        } else {
            self.cam.orbit(-dx * 0.006, dy * 0.004);
        }
        self.drag = Some(d);
        self.request();
        true
    }

    /// O ponteiro que acabou de descer leva a peça `id`, e não a câmera.
    #[cfg(feature = "mestre")]
    pub(super) fn take_piece(&mut self, e: &PointerEvent, id: u32) {
        if self.drag.is_some_and(|d| d.id == e.pointer_id()) {
            self.taken = Some(id);
        }
    }

    /// A peça que o ponteiro está levando: a que ele pegou e já saiu do lugar.
    pub(super) fn carried(&self) -> Option<u32> {
        self.taken.filter(|_| self.drag.is_some_and(|d| d.moved))
    }

    /// O ponteiro soltou a peça que levava.
    #[cfg(feature = "mestre")]
    pub(super) fn dropped(&mut self, e: &PointerEvent) -> Option<u32> {
        let id = self.carried()?;
        self.drag.filter(|d| d.id == e.pointer_id())?;
        self.last = Some(e.into());
        self.drag = None;
        self.taken = None;
        Some(id)
    }

    /// Larga a peça ou o ponto de passagem que o ponteiro pegou, mesmo sem o ter movido: fica onde estava. Soltar o botão
    /// depois não é clique. Diz se havia um.
    pub(super) fn drop_piece(&mut self) -> bool {
        if self.taken.is_none() && self.grab.is_none() {
            return false;
        }
        self.drag = None;
        self.taken = None;
        self.grab = None;
        self.route_dirty = true;
        self.set_goal(None);
        true
    }

    /// O dedo `id` ainda está parado onde desceu, sozinho.
    pub(super) fn held_still(&self, id: i32) -> bool {
        self.drag
            .is_some_and(|d| d.id == id && !d.moved && d.second.is_none())
    }

    /// O ponto `(x, y)` da janela no canvas, sem Shift.
    pub(super) fn inside(&self, (x, y): (f64, f64)) -> At {
        let r = self.canvas.get_bounding_client_rect();
        At {
            x: x - r.left(),
            y: y - r.top(),
            shift: false,
        }
    }

    /// Os dois caminhos da peça escolhida até `at`: o de quem para ali e o de quem só passa.
    pub(super) fn both_ways(&mut self, at: Point) -> (Option<Route>, Option<Route>) {
        let Some(i) = self.scene.selected else {
            return (None, None);
        };
        (
            self.route_by_way(i, at, true),
            self.route_by_way(i, at, false),
        )
    }

    /// O que o teclado aponta, e onde isso está na janela: a peça ou a porta em cima do ponto dele, o chão ali, ou, sem ponto,
    /// a peça escolhida.
    pub(super) fn aimed(&self) -> Option<(Hit, (f64, f64))> {
        let hit = match self.goal {
            None => Hit::Piece(self.scene.selected?),
            // sobre a própria peça escolhida, o ponto é do chão: o menu dela é o de sem ponto
            Some(g) => match self.scene.near((g.x(), g.y())) {
                Some(hit) if self.scene.selected.map(Hit::Piece) != Some(hit) => hit,
                _ => Hit::Floor {
                    x_cm: g.x(),
                    z_cm: g.y(),
                    y: 0.0,
                },
            },
        };
        let at = match (hit, self.goal) {
            (Hit::Piece(i), _) => {
                let c = self.card_at(i)?;
                (f64::midpoint(c.x0, c.x1), f64::midpoint(c.y0, c.y1))
            }
            (_, Some(g)) => self.floor((g.x(), g.y()))?,
            _ => return None,
        };
        let r = self.canvas.get_bounding_client_rect();
        Some((hit, (r.left() + at.0, r.top() + at.1)))
    }

    pub(super) fn drop_drag(&mut self) {
        self.drop_piece();
        self.drag = None;
        self.taken = None;
        self.request();
    }

    /// O ponteiro soltou sem arrastar: o botão do clique (0, o principal; 2, o da direita).
    pub(super) fn clicked(&mut self, e: &PointerEvent) -> Option<i16> {
        self.acts(e.time_stamp());
        let d = self.drag.filter(|d| d.has(e.pointer_id()))?;
        // quem arrastou parou noutro lugar
        self.last = Some(e.into());
        self.drag = None;
        self.taken = None;
        self.grab = None;
        self.request();
        (!d.moved).then(|| e.button())
    }

    /// Põe a câmera que `f` escolher para a cena, dadas as proporções da tela.
    #[cfg(feature = "jogador")]
    pub(super) fn look(&mut self, f: impl FnOnce(&Scene, &[u32], f32) -> Camera) {
        let aspect = if self.css.1 > 0.0 {
            (self.css.0 / self.css.1) as f32
        } else {
            self.cam.aspect
        };
        self.cam = f(&self.scene, &self.ids, aspect);
    }

    /// Onde a câmera está, em texto, para guardar e voltar a ela.
    #[cfg(feature = "mestre")]
    pub(super) fn camera(&self) -> String {
        let c = &self.cam;
        [c.target.x, c.target.z, c.yaw, c.pitch, c.distance]
            .map(|v| fixed(f64::from(v), 3))
            .join(" ")
    }

    /// Volta à câmera guardada. O que não se lê, ou sai dos limites, não muda nada.
    #[cfg(feature = "mestre")]
    pub(super) fn look_from(&mut self, saved: &str) {
        let v: Vec<f32> = saved.split(' ').filter_map(|t| t.parse().ok()).collect();
        if let [x, z, yaw, pitch, distance] = v[..] {
            self.cam.restore(x, z, yaw, pitch, distance);
        }
    }

    /// A peça escolhida e onde ela está.
    fn chosen(&self) -> Option<way::Of> {
        let i = self.scene.selected?;
        Some((*self.ids.get(i)?, self.scene.pieces.get(i)?.cm))
    }

    /// O caminho que a pessoa está escolhendo para a peça de agora.
    pub(super) fn way(&mut self) -> &mut Way {
        self.way.keep(self.chosen());
        &mut self.way
    }

    /// O muro que o Shift pode apontar: só sem caminho começado. Com um ponto posto, o Shift põe outro, também sobre a porta.
    pub(super) fn shifted_wall(&mut self, at: At) -> Option<Hit> {
        self.way()
            .path()
            .is_empty()
            .then(|| self.pick_at(at, false))?
    }

    /// O caminho da peça até `goal`, por todos os pontos de passagem. Com `stop`, ela para ali; sem, é mais um ponto.
    pub(super) fn route_by_way(&mut self, piece: usize, goal: Point, stop: bool) -> Option<Route> {
        self.way.keep(self.chosen());
        if self.jumping() {
            return self.board.route_with(&self.scene, piece, goal, true);
        }
        self.board
            .route_on(&self.scene, piece, self.way.path(), goal, stop)
    }

    /// Refaz o caminho até o ponteiro, para a régua; com pontos de passagem e o ponteiro fora do chão, até o último deles.
    pub(super) fn find_route(&mut self, piece: Option<usize>) {
        self.stop_told = None;
        if let Some((k, Some(to))) = self.carried_stop() {
            let changed = self.changed_way(k, Some(to));
            self.stop_told = Some(way::tell_moved(&changed));
            self.route = changed.1;
            return;
        }
        let last = self.way().path().last().copied();
        let mut goal = self.goal;
        if let Some(k) = self.stop_aimed() {
            self.stop_told = Some((way::over(k), true));
            goal = None;
        }
        let goal = goal.or(last.filter(|_| self.wall.is_none()));
        let stop = !self.passing();
        self.route = piece
            .zip(goal)
            .and_then(|(i, g)| self.route_by_way(i, g, stop));
    }

    /// Põe um ponto de passagem para a peça escolhida.
    pub(super) fn add_way_point(&mut self, at: Point) -> Result<(), &'static str> {
        let (Some(i), Some(of)) = (self.scene.selected, self.chosen()) else {
            return Ok(());
        };
        self.route_dirty = true;
        // o salto não tem ponto de passagem
        self.jumper = None;
        let route = self.route_by_way(i, at, false).ok_or(NO_WAY)?;
        let was = self.way.stops().count();
        self.way.add(of, route)?;
        if self.way.stops().count() > was {
            self.put_at = self.acted_at;
        } else if !self.just_put() {
            return Err(way::HERE);
        }
        Ok(())
    }

    /// O clique ou a tecla de agora é o do evento de `ms` (o `timeStamp` dele).
    pub(super) fn acts(&mut self, ms: f64) {
        self.acted_at = ms;
    }

    /// O último ponto acabou de entrar: este clique é o segundo de um clique duplo.
    pub(super) fn just_put(&self) -> bool {
        self.acted_at - self.put_at < DOUBLE_CLICK_MS
    }

    /// A peça que pode ter um caminho traçado agora. Outra, ou nenhuma, desliga o "Traçar caminho"; e o ponto que se arrastava
    /// num caminho que já não existe fica solto.
    pub(super) fn allow_way(&mut self, piece: Option<u32>) {
        self.walker = piece;
        if self.tracer.is_some() && self.tracer != piece {
            self.set_tracing(false);
        }
        if self.jumper.is_some() && self.jumper != piece {
            self.set_jumping(false);
        }
        let n = self.way().stops().count();
        if piece.is_none() || self.grab.is_some_and(|k| k >= n) {
            self.let_go_stop();
        }
    }

    /// Com o "Traçar caminho" ligado, o clique no chão põe um ponto de passagem, como com o Shift.
    pub(super) fn tracing(&self) -> bool {
        self.tracer.is_some()
    }

    pub(super) fn set_tracing(&mut self, on: bool) {
        self.tracer = self.walker.filter(|_| on);
        if on {
            self.jumper = None;
        }
        self.route_dirty = true;
        self.request();
    }

    /// O próximo clique no chão é o salto para baixo da peça escolhida.
    pub(super) fn jumping(&self) -> bool {
        self.jumper.is_some()
    }

    /// Liga ou desliga o salto. Ligado, o caminho traçado sai: a peça salta de onde está, em linha reta.
    pub(super) fn set_jumping(&mut self, on: bool) {
        if on {
            self.set_tracing(false);
            self.way().clear();
        }
        self.jumper = self.walker.filter(|_| on);
        self.route_dirty = true;
        self.request();
    }

    /// O clique no chão poria um ponto de passagem.
    pub(super) fn passing(&self) -> bool {
        self.shift || self.tracing()
    }

    /// O que o clique acha com o "Traçar caminho" ligado: o chão, também atrás de uma peça. Se atrás da peça ou do muro não há
    /// chão, o lugar dela, para o clique ter resposta.
    pub(super) fn traced_at(&self, at: At) -> Option<Hit> {
        self.pick_at(at, true).or_else(|| {
            let cm = match self.pick_at(at, false)? {
                Hit::Piece(i) => self.scene.pieces.get(i)?.cm,
                Hit::Wall(w) => {
                    let w = self.scene.drawn_wall(w)?;
                    (to_cm((w.a.0 + w.b.0) * 0.5)?, to_cm((w.a.1 + w.b.1) * 0.5)?)
                }
                Hit::Thing(i) => {
                    let p = self.scene.things.get(i)?.middle();
                    (to_cm(p.0)?, to_cm(p.1)?)
                }
                hit @ Hit::Floor { .. } => return Some(hit),
            };
            Some(Hit::Floor {
                x_cm: cm.0,
                z_cm: cm.1,
                y: 0.0,
            })
        })
    }

    /// O ponto de passagem sob o ponteiro: o mais perto do meio dele e, no empate, o último.
    pub(super) fn stop_under(&mut self, at: At, touch: bool) -> Option<usize> {
        self.walker?;
        let near = if touch { STOP_TOUCH_PX } else { STOP_PX };
        let stops: Vec<Point> = self.way().stops().collect();
        let mut best: Option<(f64, usize)> = None;
        for (k, p) in stops.into_iter().enumerate() {
            let Some((x, y)) = self.floor((p.x(), p.y())) else {
                continue;
            };
            let far = (x - at.x) * (x - at.x) + (y - at.y) * (y - at.y);
            if far <= best.map_or(near * near, |b| b.0) {
                best = Some((far, k));
            }
        }
        best.map(|b| b.1)
    }

    /// O ponto de passagem que o clique ou o Enter de agora tiraria: só com o "Traçar caminho" ligado.
    fn stop_aimed(&mut self) -> Option<usize> {
        if !self.tracing() {
            return None;
        }
        match self.last {
            Some(at) => self.stop_under(at, false),
            None => self.goal.and_then(|g| self.stop_at(g)),
        }
    }

    /// O ponto de passagem que está em `at`.
    pub(super) fn stop_at(&mut self, at: Point) -> Option<usize> {
        self.way().stops().position(|p| p == at)
    }

    /// O ponto de passagem que o ponteiro está levando, e o chão embaixo dele: nada, fora do tabuleiro.
    fn carried_stop(&self) -> Option<(usize, Option<Point>)> {
        let k = self.grab.filter(|_| self.drag.is_some_and(|d| d.moved))?;
        Some((k, self.goal))
    }

    pub(super) fn carries_stop(&self) -> bool {
        self.carried_stop().is_some()
    }

    fn changed_way(&mut self, k: usize, to: Option<Point>) -> Changed {
        self.way.keep(self.chosen());
        let Some(i) = self.scene.selected else {
            return (Err(NO_WAY), None);
        };
        self.way.changed(k, to, |so_far, at| {
            self.board.route_on(&self.scene, i, so_far, at, false)
        })
    }

    /// Leva o ponto `k` para `to`, ou o tira. Se o caminho não fecha, nada muda.
    pub(super) fn change_stop(&mut self, k: usize, to: Option<Point>) -> Result<(), &'static str> {
        self.route_dirty = true;
        self.request();
        self.way = match self.changed_way(k, to).0 {
            Ok(way) => way,
            Err(way::TOO_LONG) => return Err(way::TOO_LONG),
            Err(_) if to.is_some() => return Err(way::KEPT),
            Err(_) => return Err(way::NEEDED),
        };
        Ok(())
    }

    /// O ponteiro soltou o ponto de passagem que levava, se levava um: o que se diz, se ele não ficou ali.
    pub(super) fn dropped_stop(&mut self, e: &PointerEvent) -> Option<Result<(), &'static str>> {
        let (k, _) = self.carried_stop()?;
        self.drag.filter(|d| d.id == e.pointer_id())?;
        self.last = Some(e.into());
        self.let_go_stop();
        Some(match self.floor_at(e.into()) {
            Some(to) => self.change_stop(k, Some(to)),
            None => Err(way::OUTSIDE),
        })
    }

    /// O ponto de passagem que o ponteiro pegou volta para onde estava. Soltar o botão depois de arrastar não é clique.
    pub(super) fn let_go_stop(&mut self) {
        if self.carries_stop() {
            self.drag = None;
            self.set_goal(None);
        }
        if self.grab.take().is_some() {
            self.route_dirty = true;
            self.request();
        }
    }

    /// O caminho até o último ponto de passagem, se a peça escolhida pode parar nele. Sem ponto nenhum, nada.
    pub(super) fn whole_way(&mut self) -> Option<Result<Route, &'static str>> {
        let to = self.way().path().last().copied()?;
        let route = self.route_by_way(self.scene.selected?, to, true);
        Some(route.filter(Route::confirmable).ok_or(way::NO_STOP))
    }

    /// O meio da vista no chão, em cm, quando o ponto do teclado não depende de peça.
    fn view_middle(&self) -> Option<(i32, i32)> {
        let on = |v: f32, size: f32| to_cm(v.max(0.0).min(size));
        self.free_aim.then_some(())?;
        Some((
            on(self.cam.target.x, self.scene.width)?,
            on(self.cam.target.z, self.scene.height)?,
        ))
    }

    /// A tecla no tabuleiro. As setas levam o ponto pelo chão, no rumo da câmera, a partir do último ponto ou da peça.
    pub(super) fn key(&mut self, e: &KeyboardEvent) -> Option<Key> {
        self.acts(e.time_stamp());
        // o Shift pode ter subido com o foco fora da página
        self.set_shift(e.shift_key());
        if e.ctrl_key() || e.alt_key() || e.meta_key() {
            return None;
        }
        let far = if e.shift_key() {
            KEY_LEAP_M
        } else {
            KEY_STEP_M
        };
        let (right, ahead) = match e.key().as_str() {
            "ArrowRight" => (far, 0.0),
            "ArrowLeft" => (-far, 0.0),
            "ArrowUp" => (0.0, far),
            "ArrowDown" => (0.0, -far),
            // a tecla segurada na linha do menu continua aqui
            "Enter" if e.repeat() => return None,
            "Enter" => return self.goal.map(Key::Click),
            "n" | "N" => return Some(Key::Next(!e.shift_key())),
            _ => return None,
        };
        let from = self.goal.or_else(|| self.way().path().last().copied());
        let from = from
            .map(|p| (p.x(), p.y()))
            .or(self.chosen().map(|c| c.1))
            .or(self.view_middle())?;
        e.prevent_default();
        let (r, f) = (self.cam.right(), self.cam.forward());
        let on = |from: i32, r: f32, f: f32, size: f32| {
            // sem o `clamp`: o pânico dele traz a escrita de números com vírgula para o pacote
            to_cm(
                (from as f32 / 100.0 + r * right + f * ahead)
                    .max(0.0)
                    .min(size),
            )
        };
        let to = (
            on(from.0, r.x, f.x, self.scene.width)?,
            on(from.1, r.z, f.z, self.scene.height)?,
        );
        self.wall = None;
        self.last = None;
        self.set_goal(board::point(to));
        Some(Key::Aim)
    }

    /// A próxima peça que serve, na ordem dos números (ou a anterior), dando a volta. O ponto do teclado recomeça nela.
    pub(super) fn next_piece(&mut self, on: bool, fits: impl Fn(u32) -> bool) -> Option<usize> {
        let n = self.ids.len();
        let at = self
            .scene
            .selected
            .unwrap_or(if on { n.checked_sub(1)? } else { 0 });
        let i = (1..=n)
            .map(|k| (at + if on { k } else { n - k }) % n)
            .find(|&i| self.ids.get(i).is_some_and(|&id| fits(id)))?;
        self.goal = None;
        self.last = None;
        Some(i)
    }

    /// Desenha o caminho achado no chão, ou a base da peça que está para entrar.
    pub(super) fn show_route(&mut self, map: &centelha_grid::map::Map) {
        #[cfg(feature = "mestre")]
        if let Some((at, radius, fits)) = self.base {
            let line = self.scene.ring((at.x(), at.y()), radius);
            let kind = if fits {
                crate::mesh::KIND_NORMAL
            } else {
                crate::mesh::KIND_REFUSED
            };
            let kinds = vec![kind; line.len()];
            self.scene.path.clear();
            let (bytes, n) = crate::mesh::path(&line, &kinds, 0.04);
            if let Some(r) = self.r.as_mut() {
                r.set_path(&bytes.0, n);
            }
            return;
        }
        if let Some(line) = self.climb_line(map) {
            self.scene.path = line.iter().map(|b| b.at).collect();
            let (bytes, n) = crate::mesh::bends(&line, 0.12);
            if let Some(r) = self.r.as_mut() {
                r.set_path(&bytes.0, n);
            }
            return;
        }
        let accepted = self.preview.as_ref().is_some_and(|p| p.1);
        let (line, kinds) = self
            .route
            .as_ref()
            .map(|route| self.board.drawn(&self.scene, route, accepted))
            .unwrap_or_default();
        self.scene.path = line.clone();
        let (bytes, n) = crate::mesh::paths(&[(line, kinds)], 0.12);
        if let Some(r) = self.r.as_mut() {
            r.set_path(&bytes.0, n);
        }
    }

    /// Quem pede menos movimento ao sistema (`prefers-reduced-motion`) não vê as peças andarem: elas já aparecem onde ficam.
    fn still(&self) -> bool {
        let query = self.win.match_media("(prefers-reduced-motion: reduce)");
        query.ok().flatten().is_some_and(|m| m.matches())
    }

    /// Troca a cena pela nova; quem está em `walks` anda na tela pelo caminho dado, de onde estava.
    pub(super) fn replace(
        &mut self,
        mut scene: Scene,
        ids: Vec<u32>,
        mut walks: Vec<Walk>,
        doors_changed: bool,
    ) {
        if !walks.is_empty() && self.still() {
            walks.clear();
            if let Some(r) = self.r.as_mut() {
                r.set_path(&[], 0);
            }
            self.route_dirty = true;
        }
        // na parede e no teto ninguém anda na tela: a peça já aparece onde está
        walks.retain(|w| {
            let on = scene.pieces.get(w.piece);
            on.is_none_or(|p| p.perch.is_none())
        });
        for w in &walks {
            if let Some(&from) = w.via.first() {
                let foot = scene.foot(from);
                if let Some(p) = scene.pieces.get_mut(w.piece) {
                    p.pos = p.lifted(foot);
                }
            }
        }
        // sem subir os muros de novo, a moldura desenhada é a de antes
        if !doors_changed {
            scene.lit = self.scene.lit;
            scene.told.clone_from(&self.scene.told);
            scene.lit_thing = self.scene.lit_thing;
        }
        // o muro sobe e desce com quem está nele
        let tall = |s: &Scene| {
            let up = |i| s.raised.get(i).copied().unwrap_or(0.0);
            (0..s.walls.len()).map(up).collect::<Vec<_>>()
        };
        self.dirty_walls |= tall(&self.scene) != tall(&scene);
        self.new_scene();
        #[cfg(feature = "mestre")]
        {
            self.off = None;
        }
        self.scene = scene;
        self.ids = ids;
        self.board = Board::new(&self.scene);
        if doors_changed && let Some(r) = self.r.as_mut() {
            r.set_walls(&self.scene);
            if self.scene.known.is_some() {
                r.set_floor(&self.scene);
                if let Err(e) = r.set_fog(&self.scene, &self.scene.fog()) {
                    show_error(self.error_el.as_ref(), &e);
                }
            }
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
        // a mesa mudou embaixo do arrasto: ele acaba, e nada sai dele
        self.let_go_stop();
        self.way.keep(self.chosen());
        self.dirty_inst = true;
    }

    fn step_anim(&mut self, ts: f64) {
        let Some(a) = self.anim.as_mut() else { return };
        let t0 = *a.started.get_or_insert(ts);
        let walked = ((ts - t0) / 1000.0) as f32 * WALK_M_PER_S * 100.0;
        let done = ts - t0 >= a.ms;
        let instant = ((ts - t0) / a.ms * 1000.0) as f32;
        for w in &a.walks {
            let at = if done {
                w.via.last().copied()
            } else if !w.at.is_empty() {
                Some(crate::tick::at_instant(&w.via, &w.at, instant))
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

    /// O começo do quadro: o tamanho, as ilustrações que chegaram e as peças andando. Diz se há o que desenhar.
    pub(super) fn begin(&mut self, ts: f64) -> bool {
        self.raf_pending = false;
        self.chained = false;
        if self.resize {
            self.apply_size();
        }
        let status = match self.r.as_mut() {
            Some(r) => r.ready(&self.scene),
            None => return false,
        };
        match status {
            Ok(true) => {}
            Ok(false) => {
                self.chain();
                return false;
            }
            Err(e) => {
                show_error(self.error_el.as_ref(), &e);
                self.r = None;
                return false;
            }
        }
        if self.uploads() {
            self.chain();
        }
        self.step_anim(ts);
        true
    }

    /// A porta que recebe o clique: a que está sob o ponteiro, enquanto a prévia fala dela.
    fn lit(&self) -> Option<usize> {
        self.wall
            .filter(|_| self.preview.is_some() && self.anim.is_none())
            .filter(|&w| self.scene.look(w) != crate::doors::Look::Stone)
    }

    /// A porta com a moldura, para a prova.
    pub(super) fn lit_json(&self) -> String {
        self.scene
            .lit
            .map_or_else(|| "null".to_owned(), |w| w.to_string())
    }

    /// Desenha a cena, com a faixa do anel de cada peça, e põe os rótulos e a régua.
    pub(super) fn draw(&mut self, bands: &[u8]) {
        let lit = self.lit();
        let Some(r) = self.r.as_mut() else { return };
        if self.scene.lit != lit || self.scene.told != self.told || self.dirty_walls {
            self.dirty_walls = false;
            self.scene.lit = lit;
            self.scene.told.clone_from(&self.told);
            r.set_walls(&self.scene);
        }
        if self.dirty_inst {
            #[cfg(feature = "mestre")]
            let sector = self.sector;
            #[cfg(not(feature = "mestre"))]
            let sector = None;
            r.update_instances(&self.scene, sector, bands);
            self.dirty_inst = false;
        }
        let (w, h) = self.size;
        if let Err(e) = r.draw(&self.cam, w, h) {
            show_error(self.error_el.as_ref(), &e);
        }
        let _ = r.gl.take();
        self.place_way();
        let cards = self.cards();
        let ruler = self.place_ruler(&cards);
        self.place_labels(cards, ruler);
    }

    fn px(&self, x: f32, y: f32) -> (f64, f64) {
        on_canvas(self.css, x, y)
    }

    /// Onde ficam os rótulos, por cima do canvas.
    pub(super) fn labels_layer(&self) -> Option<Element> {
        self.labels.first()?.el.parent_element()
    }

    /// Um rótulo novo por cima do canvas.
    pub(super) fn new_label(&self, class: &str, text: &str) -> Option<HtmlElement> {
        let el = self.win.document()?.create_element("span").ok()?;
        let el = el.dyn_into::<HtmlElement>().ok()?;
        let _ = el.set_attribute("class", class);
        let _ = el.set_attribute("data-nome", text);
        self.labels_layer()?.append_child(&el).ok()?;
        Some(el)
    }

    /// Os pontos de passagem, numerados, no chão.
    fn place_way(&mut self) {
        let mut stops: Vec<Point> = self.way().stops().collect();
        if let Some((k, Some(to))) = self.carried_stop()
            && let Some(p) = stops.get_mut(k)
        {
            *p = to;
        }
        for el in self.way_els.drain(stops.len().min(self.way_els.len())..) {
            el.remove();
        }
        for n in self.way_els.len()..stops.len() {
            let el = self.new_label("grid-rotulo grid-passagem", &(n + 1).to_string());
            self.way_els.extend(el);
        }
        for (el, p) in self.way_els.iter().zip(stops) {
            self.place_on_floor(el, (p.x(), p.y()));
        }
    }

    /// Leva o rótulo ao ponto do chão, ou o esconde se ele está fora da câmera.
    pub(super) fn place_on_floor(&self, el: &HtmlElement, cm: (i32, i32)) {
        self.place_at(el, self.scene.foot(cm));
    }

    /// Leva o rótulo ao ponto `at`.
    pub(super) fn place_at(&self, el: &HtmlElement, at: Vec3) {
        let at = self.cam.project(at).map(|(x, y)| self.px(x, y));
        el.set_hidden(at.is_none());
        if let Some((x, y)) = at {
            let _ = el.style().set_property(
                "transform",
                &format!("translate({}px, {}px)", fixed(x, 0), fixed(y, 0)),
            );
        }
    }

    /// Leva a marca ao ponto do chão, acima dos nomes que ela cobriria: o bico cresce até o ponto. Sem lugar, só o bico
    /// fica à vista. Os botões das peças desviam dela como desviam dos nomes.
    #[cfg(feature = "mestre")]
    pub(super) fn place_mark(&mut self, el: &HtmlElement, cm: (i32, i32)) {
        /// Do ponto ao lado de baixo da marca, como no CSS.
        const TAIL: f64 = 9.0;
        let at = self.floor(cm);
        el.set_hidden(at.is_none());
        let Some((x, y)) = at else { return };
        let (wide, tall) = (f64::from(el.offset_width()), f64::from(el.offset_height()));
        let low = y - TAIL;
        let free = crate::names::rise(
            Area {
                x0: x - wide * 0.5,
                y0: low - tall,
                x1: x + wide * 0.5,
                y1: low,
            },
            &self.named,
        );
        let up = free.map_or(0.0, |a| low - a.y1);
        let _ = el.toggle_attribute_with_force("data-curto", free.is_none());
        let style = el.style();
        let _ = style.set_property("--sobe", &format!("{}px", fixed(up, 0)));
        let _ = style.set_property(
            "transform",
            &format!("translate({}px, {}px)", fixed(x, 0), fixed(y - up, 0)),
        );
        self.named.extend(free);
    }

    /// Os pontos de passagem em JSON, para a P2.
    pub(super) fn way_json(&self) -> String {
        let of: Vec<String> = self
            .way
            .stops()
            .map(|p| format!("[{},{}]", p.x(), p.y()))
            .collect();
        format!("[{}]", of.join(","))
    }

    /// O ponto do chão em `cm`, em pixels do canvas.
    pub(super) fn floor(&self, cm: (i32, i32)) -> Option<(f64, f64)> {
        let (x, y) = self.cam.project(self.scene.foot(cm))?;
        Some(self.px(x, y))
    }

    /// O ponto `(x, altura, z)`, em cm, em pixels do canvas.
    pub(super) fn spot(&self, (x, y, z): (i32, i32, i32)) -> Option<(f64, f64)> {
        let m = |v: i32| v as f32 / 100.0;
        let (x, y) = self.cam.project(Vec3::new(m(x), m(y), m(z)))?;
        Some(self.px(x, y))
    }

    /// O pé da peça de número `id` onde ela está na tela, também andando, em pixels do canvas.
    pub(super) fn foot(&self, id: u32) -> Option<(f64, f64)> {
        let p = self.scene.pieces.get(self.index_of(id)?)?;
        let (x, y) = self.cam.project(p.pos)?;
        Some(self.px(x, y))
    }

    /// O meio do cartão da peça de número `id`, em pixels do canvas (para a P2).
    #[cfg(feature = "jogador")]
    pub(super) fn middle(&self, id: u32) -> Option<(f64, f64)> {
        let p = self.scene.pieces.get(self.index_of(id)?)?;
        let (x, y) = self.cam.project(p.middle(self.cam.sight()))?;
        Some(self.px(x, y))
    }

    /// O que a peça de número `id` ocupa na tela, em pixels do canvas.
    pub(super) fn card(&self, id: u32) -> Option<Area> {
        self.card_at(self.index_of(id)?)
    }

    /// O que as outras peças ocupam na tela.
    pub(super) fn cards_but(&self, id: u32) -> Vec<Area> {
        let own = self.index_of(id);
        (0..self.scene.pieces.len())
            .filter(|&i| Some(i) != own)
            .filter_map(|i| self.card_at(i))
            .collect()
    }

    /// O que cada peça ocupa na tela.
    fn cards(&self) -> Vec<Area> {
        (0..self.scene.pieces.len())
            .filter_map(|i| self.card_at(i))
            .collect()
    }

    fn card_at(&self, i: usize) -> Option<Area> {
        let p = self.scene.pieces.get(i)?;
        area_of(&self.cam, self.css, p)
    }

    /// O palco mudou de tamanho, ou uma fonte acabou de chegar: os nomes se medem de novo.
    pub(super) fn refit(&mut self) {
        self.read_size();
        for l in self.labels.iter_mut().chain(&mut self.tags) {
            l.forget();
        }
        self.request();
    }

    /// O que os nomes à vista ocupam, em pixels do canvas.
    pub(super) fn names(&self) -> &[Area] {
        &self.named
    }

    /// O canvas do tabuleiro.
    pub(super) fn canvas(&self) -> HtmlCanvasElement {
        self.canvas.clone()
    }

    /// O tamanho do canvas, em pixels.
    pub(super) fn size(&self) -> (f64, f64) {
        self.css
    }

    /// Entre a peça sob o ponteiro e o botão dela, o ponteiro ainda conta como sobre a peça.
    pub(super) fn hold(&self, area: Option<Area>) {
        self.held.set(area);
    }

    /// A peça sob o ponteiro.
    pub(super) fn hovered_id(&self) -> Option<u32> {
        self.scene.hovered.and_then(|i| self.ids.get(i).copied())
    }

    /// O ponteiro saiu do canvas. Indo para o botão da peça, ela continua sob ele, e o botão não some.
    pub(super) fn pointer_left(&mut self, e: &PointerEvent) {
        if !super::orders::holds(e.related_target()) {
            self.hover(None);
        }
        self.point_nowhere();
    }

    /// O ponteiro já não aponta nada no tabuleiro.
    pub(super) fn point_nowhere(&mut self) {
        self.last = None;
        self.set_goal(None);
        // de cima do chão ou de um muro, o caminho se refaz até o último ponto de passagem
        if self.wall.take().is_some() {
            self.route_dirty = true;
            self.request();
        }
    }

    /// O ponteiro saiu do botão da peça. De volta ao canvas, o movimento dele diz o que está embaixo.
    pub(super) fn left_button(&mut self, to: Option<web_sys::EventTarget>) {
        let canvas: &web_sys::EventTarget = self.canvas.as_ref();
        if to.as_ref() != Some(canvas) && !super::orders::holds(to) {
            self.hover(None);
        }
    }

    /// O ponto logo acima da peça de número `id`, em pixels do canvas.
    #[cfg(feature = "mestre")]
    pub(super) fn above(&self, id: u32) -> Option<(f64, f64)> {
        let p = self.scene.pieces.get(self.index_of(id)?)?;
        ends(&self.cam, self.css, p).map(|e| e.0)
    }

    /// Os nomes: o da escolhida, o da peça sob o ponteiro, inteiro, e o curto de cada uma das outras. A ilustração não
    /// tira o nome: duas peças da mesma criatura têm a mesma imagem. Nenhum cobre os cartões nem a régua.
    fn place_labels(&mut self, mut solid: Vec<Area>, ruler: Option<Area>) {
        solid.extend(ruler);
        let count = self.scene.pieces.len();
        for l in self.tags.drain(count.min(self.tags.len())..) {
            l.el.remove();
        }
        for _ in self.tags.len()..count {
            let label = self.new_label("grid-rotulo grid-nome", "");
            self.tags.extend(label.map(Label::new));
        }
        let (selected, hovered) = (self.scene.selected, self.scene.hovered);
        let pieces = &self.scene.pieces;
        // quem tem nome à vista, na ordem de quem escolhe o lugar primeiro
        let mut shown: Vec<(usize, &mut Label)> = Vec::with_capacity(count + 1);
        let own = [selected, hovered.filter(|_| hovered != selected)];
        for (label, piece) in self.labels.iter_mut().zip(own) {
            match piece {
                Some(i) => shown.push((i, label)),
                None => label.put(None),
            }
        }
        let first = shown.len();
        for (i, label) in self.tags.iter_mut().enumerate() {
            if own.contains(&Some(i)) {
                label.put(None);
            } else {
                shown.push((i, label));
            }
        }
        for (i, label) in &mut shown {
            if let Some(p) = pieces.get(*i) {
                let whole = hovered == Some(*i) || p.tag.is_empty();
                let (name, note) = if whole {
                    (&p.name, &p.note[0])
                } else if own.contains(&Some(*i)) {
                    (&p.tag, &p.note[0])
                } else {
                    (&p.tag, &p.note[1])
                };
                let perch = p.perch.map(|q| q.note()).unwrap_or_default();
                let short = !whole && !own.contains(&Some(*i));
                let mut text = name.clone();
                for part in [&perch[usize::from(short)], note] {
                    if !part.is_empty() {
                        text.push_str(" · ");
                        text.push_str(part);
                    }
                }
                label.write(&text, p.hidden);
            }
        }
        let (cam, css) = (&self.cam, self.css);
        let wants: Vec<Want> = shown
            .iter_mut()
            .map(|(i, label)| {
                label.measure();
                let both = pieces.get(*i).and_then(|p| ends(cam, css, p));
                // atrás da câmera: fora da tela
                let (at, foot) = both.unwrap_or(((f64::NEG_INFINITY, 0.0), 0.0));
                Want {
                    at,
                    foot,
                    size: label.size,
                }
            })
            .collect();
        let spots = stack(&wants, first, &solid, css);
        let mut thread = String::new();
        for (((_, label), want), spot) in shown.into_iter().zip(&wants).zip(&spots) {
            label.put(spot.map(|a| ((a.x0 + a.x1) * 0.5, a.y1)));
            if let Some(a) = spot {
                let end = if a.y1 < want.at.1 { a.y1 } else { a.y0 };
                if a.y1 < want.at.1 || a.y0 > want.at.1 {
                    let (x, end, top) = (fixed(want.at.0, 0), fixed(end, 0), fixed(want.at.1, 0));
                    thread.push_str(&format!("M{x} {end}V{top}"));
                }
            }
        }
        self.named.clear();
        self.named.extend(spots.into_iter().flatten());
        self.draw_thread(thread);
    }

    /// Os riscos, por baixo dos nomes.
    fn draw_thread(&mut self, thread: String) {
        if self.thread == thread {
            return;
        }
        if self.threads.is_none() {
            self.threads = self.thread_layer();
        }
        if let Some(path) = &self.threads {
            let _ = path.set_attribute("d", &thread);
        }
        self.thread = thread;
    }

    fn thread_layer(&self) -> Option<Element> {
        const SVG: &str = "http://www.w3.org/2000/svg";
        let doc = self.win.document()?;
        let svg = doc.create_element_ns(Some(SVG), "svg").ok()?;
        let _ = svg.set_attribute("class", "grid-riscos");
        let path = doc.create_element_ns(Some(SVG), "path").ok()?;
        svg.append_child(&path).ok()?;
        self.labels_layer()?.prepend_with_node_1(&svg).ok()?;
        Some(path)
    }

    /// A régua: o caminho desenhado e, no ponto de chegada, a prévia do motor. Desce dos cartões que cobriria, e devolve o
    /// que ocupa.
    fn place_ruler(&self, cards: &[Area]) -> Option<Area> {
        let el = self.ruler_el.as_ref()?;
        #[cfg(feature = "mestre")]
        let gauge = self.gauge.as_ref();
        #[cfg(not(feature = "mestre"))]
        let gauge: Option<&(Vec3, String)> = None;
        let at = match (&self.preview, self.anim.is_none()) {
            (_, true) if let Some((p, text)) = gauge => {
                self.cam.project(*p).map(|s| (s, text, true))
            }
            (Some((text, ok)), true) => {
                let end = self
                    .scene
                    .path
                    .last()
                    .copied()
                    .or_else(|| self.goal.map(|g| self.scene.foot((g.x(), g.y()))))
                    .or_else(|| {
                        let w = self.scene.drawn_wall(self.wall?)?;
                        Some(Vec3::new(
                            (w.a.0 + w.b.0) * 0.5,
                            w.base,
                            (w.a.1 + w.b.1) * 0.5,
                        ))
                    });
                end.and_then(|p| self.cam.project(p))
                    .map(|s| (s, text, *ok))
            }
            _ => None,
        };
        let Some(((x, y), text, ok)) = at else {
            el.set_hidden(true);
            return None;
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
        // a folha a põe um pouco abaixo do ponto
        let tall = f64::from(el.offset_height());
        let y0 = py + tall * RULER_DROP;
        let spot = Area {
            x0: px - half,
            y0,
            x1: px + half,
            y1: y0 + tall,
        };
        let spot = crate::names::sink(spot, cards, self.css.1);
        let _ = el.style().set_property(
            "transform",
            &format!(
                "translate({}px, {}px)",
                fixed(px, 0),
                fixed(py + spot.y0 - y0, 0)
            ),
        );
        Some(spot)
    }

    /// O meio do muro `i`, na tela.
    pub(super) fn wall_json(&self, i: usize) -> String {
        self.scene.drawn_wall(i).map_or_else(
            || "null".to_owned(),
            |w| {
                self.screen_json(Vec3::new(
                    (w.a.0 + w.b.0) * 0.5,
                    w.base + w.height * 0.5,
                    (w.a.1 + w.b.1) * 0.5,
                ))
            },
        )
    }

    pub(super) fn screen_json(&self, p: Vec3) -> String {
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
}
