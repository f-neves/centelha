//! O desenho do mapa num canvas, visto de cima. Só pinta: o que se vê vem do [`Shown`] do quadro.

use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{DoorState, Object, OpeningKind, RegionKind, RegionPart};
use centelha_mapas::board::metres;
use centelha_mapas::hit;
use centelha_mapas::objects;
use centelha_mapas::snap::{GRID, To};
use centelha_mapas::view::View;
use centelha_mapas::{Drawing, DrawnWall, Gap, Guide, Part, Shown};
use wasm_bindgen::JsValue;
use web_sys::{CanvasRenderingContext2d, CssStyleDeclaration, ImageBitmap};

use super::editor::object_name;

/// Abaixo destes pixels por casa, a grade só suja.
const GRID_PX: f64 = 8.0;

/// As cores, do tema da página.
struct Inks {
    back: String,
    paper: String,
    grid: String,
    floor: String,
    wall: String,
    soft: String,
    chosen: String,
    wrong: String,
    door: String,
    window: String,
}

impl Inks {
    fn of(style: &CssStyleDeclaration) -> Self {
        let var = |name: &str| {
            let v = style.get_property_value(name).unwrap_or_default();
            v.trim().to_owned()
        };
        Self {
            back: var("--bg-soft"),
            paper: var("--panel"),
            grid: var("--rule"),
            floor: var("--accent-soft"),
            wall: var("--ink"),
            soft: var("--ink-soft"),
            chosen: var("--gold"),
            wrong: var("--perigo"),
            door: var("--dano"),
            window: var("--accent-soft"),
        }
    }
}

/// Um quadro da pintura.
struct Brush<'a> {
    ctx: &'a CanvasRenderingContext2d,
    view: View,
    inks: Inks,
}

fn whole(p: Point) -> (f64, f64) {
    (f64::from(p.x()), f64::from(p.y()))
}

/// O meio dos vértices.
fn middle(points: &[Point]) -> (f64, f64) {
    let n = f64::from(u32::try_from(points.len()).unwrap_or(1).max(1));
    points.iter().fold((0.0, 0.0), |(x, y), p| {
        (x + f64::from(p.x()) / n, y + f64::from(p.y()) / n)
    })
}

/// A altura de um piso, com o sinal.
fn level(z: i32) -> String {
    let plus = if z > 0 { "+" } else { "" };
    format!("{plus}{}", metres(f64::from(z))).replace('-', "−")
}

impl Brush<'_> {
    fn px(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            x * self.view.scale + self.view.x,
            y * self.view.scale + self.view.y,
        )
    }

    fn trace(&self, points: &[Point], close: bool) {
        self.ctx.begin_path();
        for (i, p) in points.iter().enumerate() {
            let (x, y) = self.px(whole(*p));
            if i == 0 {
                self.ctx.move_to(x, y);
            } else {
                self.ctx.line_to(x, y);
            }
        }
        if close {
            self.ctx.close_path();
        }
    }

    fn stroke(&self, color: &str, width: f64) {
        self.ctx.set_stroke_style_str(color);
        self.ctx.set_line_width(width);
        self.ctx.stroke();
    }

    fn dash(&self, px: &[f64]) {
        let list: js_sys::Array = px.iter().map(|v| JsValue::from_f64(*v)).collect();
        let _ = self.ctx.set_line_dash(&list);
    }

    fn segment(&self, a: Point, b: Point, color: &str, width: f64) {
        self.trace(&[a, b], false);
        self.stroke(color, width);
    }

    fn paper(&self, d: &Drawing, size: (f64, f64)) {
        self.ctx.set_fill_style_str(&self.inks.back);
        self.ctx.fill_rect(0.0, 0.0, size.0, size.1);
        let (x, y) = self.px((0.0, 0.0));
        let (w, h) = (
            f64::from(d.width) * self.view.scale,
            f64::from(d.height) * self.view.scale,
        );
        self.ctx.set_fill_style_str(&self.inks.paper);
        self.ctx.fill_rect(x, y, w, h);
    }

    /// A imagem do Mestre, no lugar dela e transparente, por baixo de tudo o que se desenhou.
    fn guide(&self, g: &Guide, under: &Under<'_>) {
        let (x, y) = g.corner();
        let (x, y) = self.px((f64::from(x), f64::from(y)));
        let (w, h) = g.covers((under.image.width(), under.image.height()));
        self.ctx.set_global_alpha(under.alpha);
        let _ = self.ctx.draw_image_with_image_bitmap_and_dw_and_dh(
            under.image,
            x,
            y,
            w * self.view.scale,
            h * self.view.scale,
        );
        self.ctx.set_global_alpha(1.0);
    }

    /// A grade por cima dos pisos, com a linha de cada metro mais forte.
    fn grid(&self, d: &Drawing) {
        let step = f64::from(GRID);
        for (every, alpha) in [(step, 0.35), (2.0 * step, 0.7)] {
            if every * self.view.scale < GRID_PX {
                continue;
            }
            self.ctx.begin_path();
            let (w, h) = (f64::from(d.width), f64::from(d.height));
            let line = |from: (f64, f64), to: (f64, f64)| {
                let ((ax, ay), (bx, by)) = (self.px(from), self.px(to));
                self.ctx.move_to(ax, ay);
                self.ctx.line_to(bx, by);
            };
            let mut x = 0.0;
            while x <= w {
                line((x, 0.0), (x, h));
                x += every;
            }
            let mut y = 0.0;
            while y <= h {
                line((0.0, y), (w, y));
                y += every;
            }
            self.ctx.set_global_alpha(alpha);
            self.stroke(&self.inks.grid, 1.0);
            self.ctx.set_global_alpha(1.0);
        }
    }

    fn regions(&self, d: &Drawing) {
        for r in &d.regions {
            self.trace(&r.points, true);
            let (color, alpha) = match r.kind {
                // o mais alto é mais claro, e o fosso, mais apagado
                RegionKind::Floor => match r.slope {
                    Some(Slope::Flat(z)) => (
                        &self.inks.floor,
                        (0.35 + f64::from(z) / 1000.0).clamp(0.12, 0.7),
                    ),
                    _ => (&self.inks.floor, 0.3),
                },
                RegionKind::Difficult => (&self.inks.door, 0.3),
            };
            self.ctx.set_global_alpha(alpha);
            self.ctx.set_fill_style_str(color);
            self.ctx.fill();
            self.ctx.set_global_alpha(1.0);
            // o terreno difícil e o piso com altura têm a borda tracejada
            if r.kind == RegionKind::Difficult || r.slope.is_some() {
                self.dash(&[6.0, 4.0]);
                self.stroke(&self.inks.soft, 1.0);
                self.dash(&[]);
            }
        }
    }

    /// As alturas por cima de tudo: a do nível no meio dele, e a da rampa nas duas pontas do caminho, com a seta para cima. O teto,
    /// no meio do piso, debaixo da altura.
    fn heights(&self, d: &Drawing) {
        for r in &d.regions {
            if let Some(z) = r.ceiling {
                self.ceiling(r, z);
            }
            match r.slope {
                Some(Slope::Flat(z)) => {
                    self.tag(&level(z), self.px(middle(&r.points)));
                }
                Some(Slope::Ramp {
                    from,
                    z_from,
                    to,
                    z_to,
                }) => {
                    self.segment(from, to, &self.inks.wall, 1.5);
                    let (low, high) = if z_from <= z_to {
                        (from, to)
                    } else {
                        (to, from)
                    };
                    self.arrow(self.px(whole(low)), self.px(whole(high)));
                    self.tag(&level(z_from), self.px(whole(from)));
                    self.tag(&level(z_to), self.px(whole(to)));
                }
                _ => {}
            }
        }
    }

    /// A ponta da seta, um pouco antes do fim, para o número não a cobrir.
    fn arrow(&self, a: (f64, f64), b: (f64, f64)) {
        let size = (b.0 - a.0).hypot(b.1 - a.1).max(1.0);
        let (ux, uy) = ((b.0 - a.0) / size, (b.1 - a.1) / size);
        let tip = (a.0 + ux * size * 0.7, a.1 + uy * size * 0.7);
        self.ctx.begin_path();
        for side in [-5.0, 5.0] {
            self.ctx
                .move_to(tip.0 - ux * 9.0 - uy * side, tip.1 - uy * 9.0 + ux * side);
            self.ctx.line_to(tip.0, tip.1);
        }
        self.stroke(&self.inks.wall, 1.5);
    }

    /// A marca do piso com teto: a altura dele, se cabe no piso, ou só um telhado.
    fn ceiling(&self, r: &RegionPart, z: i32) {
        let text = format!("teto {}", metres(f64::from(z))).replace('-', "−");
        let (x, y) = self.px(middle(&r.points));
        let y = if r.slope.is_some() { y + 18.0 } else { y };
        let xs = || r.points.iter().map(|p| f64::from(p.x()) * self.view.scale);
        let room = xs().fold(f64::MIN, f64::max) - xs().fold(f64::MAX, f64::min);
        if self.wide(&text) + 12.0 <= room {
            self.tag(&text, (x, y));
        } else {
            self.ctx.begin_path();
            self.ctx.move_to(x - 5.0, y + 2.0);
            self.ctx.line_to(x, y - 3.0);
            self.ctx.line_to(x + 5.0, y + 2.0);
            self.stroke(&self.inks.wall, 1.5);
        }
    }

    /// A largura do texto na letra das marcas, que fica posta.
    fn wide(&self, text: &str) -> f64 {
        self.ctx.set_font("600 12px 'EB Garamond', Georgia, serif");
        self.ctx.measure_text(text).map_or(30.0, |m| m.width())
    }

    fn tag(&self, text: &str, at: (f64, f64)) {
        let wide = self.wide(text);
        self.ctx.set_global_alpha(0.8);
        self.ctx.set_fill_style_str(&self.inks.paper);
        self.ctx
            .fill_rect(at.0 - wide / 2.0 - 3.0, at.1 - 8.0, wide + 6.0, 16.0);
        self.ctx.set_global_alpha(1.0);
        self.ctx.set_fill_style_str(&self.inks.wall);
        let _ = self.ctx.fill_text(text, at.0 - wide / 2.0, at.1 + 4.0);
    }

    fn things(&self, d: &Drawing) {
        self.dash(&[2.0, 3.0]);
        for &(a, b) in &d.edges {
            self.segment(a, b, &self.inks.soft, 2.0);
        }
        self.dash(&[]);
        for o in &d.objects {
            self.trace(&o.outline, true);
            self.ctx.set_global_alpha(0.5);
            self.ctx.set_fill_style_str(&self.inks.soft);
            self.ctx.fill();
            self.ctx.set_global_alpha(1.0);
            self.stroke(&self.inks.wall, 1.0);
            self.name(o);
        }
    }

    /// O nome do objeto, se cabe nele.
    fn name(&self, o: &Object) {
        let (Some(at), Some((w, h))) = (objects::middle(o), objects::size(o)) else {
            return;
        };
        let text = object_name(o.kind);
        self.ctx.set_font("600 11px 'EB Garamond', Georgia, serif");
        let wide = self.ctx.measure_text(text).map_or(f64::MAX, |m| m.width());
        if wide + 4.0 > f64::from(w) * self.view.scale || 14.0 > f64::from(h) * self.view.scale {
            return;
        }
        let (x, y) = self.px(whole(at));
        self.ctx.set_fill_style_str(&self.inks.wall);
        let _ = self.ctx.fill_text(text, x - wide / 2.0, y + 4.0);
    }

    fn thick(&self, w: &DrawnWall) -> f64 {
        (f64::from(w.thickness) * self.view.scale).max(3.0)
    }

    fn wall(&self, w: &DrawnWall) {
        let color = if w.hides {
            &self.inks.wall
        } else {
            &self.inks.soft
        };
        // o muro se pinta entre os vãos, para o piso aparecer neles
        let mut from = w.a;
        let mut gaps: Vec<&Gap> = w.gaps.iter().collect();
        gaps.sort_by_key(|g| g.from);
        for g in gaps {
            self.segment(from, w.at(g.from), color, self.thick(w));
            self.gap(w, g);
            from = w.at(g.end());
        }
        self.segment(from, w.b, color, self.thick(w));
    }

    /// A porta fechada é uma folha no meio do vão; a aberta, um vão com a folha de lado. A janela é um vão com vidro.
    fn gap(&self, w: &DrawnWall, g: &Gap) {
        let (a, b, thick) = (w.at(g.from), w.at(g.end()), self.thick(w));
        let color = if g.part.kind == OpeningKind::Window {
            &self.inks.window
        } else {
            &self.inks.door
        };
        // as ombreiras
        let (ax, ay) = self.px(whole(a));
        let (bx, by) = self.px(whole(b));
        let size = (bx - ax).hypot(by - ay).max(1.0);
        let (nx, ny) = (-(by - ay) / size, (bx - ax) / size);
        self.ctx.begin_path();
        for (x, y) in [(ax, ay), (bx, by)] {
            self.ctx.move_to(x - nx * thick / 2.0, y - ny * thick / 2.0);
            self.ctx.line_to(x + nx * thick / 2.0, y + ny * thick / 2.0);
        }
        self.stroke(&self.inks.wall, 1.5);
        self.ctx.begin_path();
        self.ctx.move_to(ax, ay);
        if g.part.initial == DoorState::Open {
            self.ctx.line_to(ax + nx * size, ay + ny * size);
        } else {
            self.ctx.line_to(bx, by);
        }
        if g.part.secret {
            self.dash(&[4.0, 3.0]);
        }
        self.stroke(color, (thick / 3.0).max(2.5));
        self.dash(&[]);
    }

    /// O contorno de uma parte, por cima dela.
    fn outline(&self, d: &Drawing, part: Part, color: &str) {
        match part {
            Part::Region(i) => {
                let Some(r) = d.regions.get(i) else { return };
                self.trace(&r.points, true);
                self.stroke(color, 2.5);
            }
            Part::Object(i) => {
                let Some(o) = d.objects.get(i) else { return };
                self.trace(&o.outline, true);
                self.stroke(color, 2.5);
            }
            Part::Edge(i) => {
                let Some(&(a, b)) = d.edges.get(i) else {
                    return;
                };
                self.segment(a, b, color, 3.0);
            }
            Part::Wall(i) | Part::Gap(i, _) => {
                let Some(w) = d.walls.get(i) else { return };
                let (a, b) = match part {
                    Part::Gap(_, g) => match w.gaps.get(g) {
                        Some(g) => (w.at(g.from), w.at(g.end())),
                        None => return,
                    },
                    _ => (w.a, w.b),
                };
                self.ctx.set_global_alpha(0.55);
                self.segment(a, b, color, self.thick(w) + 6.0);
                self.ctx.set_global_alpha(1.0);
            }
        }
    }

    fn dot(&self, p: Point, radius: f64, fill: &str) {
        let (x, y) = self.px(whole(p));
        self.ctx.begin_path();
        let _ = self.ctx.arc(x, y, radius, 0.0, std::f64::consts::TAU);
        self.ctx.set_fill_style_str(fill);
        self.ctx.fill();
        self.stroke(&self.inks.wall, 1.5);
    }

    fn hand(&self, shown: &Shown) {
        let color = if shown.refused.is_some() {
            &self.inks.wrong
        } else {
            &self.inks.chosen
        };
        if !shown.line.is_empty() {
            self.trace(&shown.line, false);
            self.stroke(color, 3.0);
            for p in &shown.line {
                self.dot(*p, 3.5, color);
            }
        }
        if let Some([a, b]) = shown.frame {
            let ((ax, ay), (bx, by)) = (self.px(a), self.px(b));
            self.dash(&[5.0, 4.0]);
            self.ctx.begin_path();
            self.ctx.rect(ax, ay, bx - ax, by - ay);
            self.stroke(&self.inks.chosen, 1.5);
            self.dash(&[]);
        }
        if let Some(mark) = shown.mark {
            let radius = if mark.to == To::Free { 2.5 } else { 5.0 };
            self.dot(mark.at, radius, color);
        }
    }

    /// O tamanho do que se desenha, ao lado do ponteiro.
    fn label(&self, text: &str, at: (f64, f64)) {
        self.ctx.set_font("600 14px 'EB Garamond', Georgia, serif");
        let wide = self.ctx.measure_text(text).map_or(60.0, |m| m.width());
        let (x, y) = (at.0 + 14.0, at.1 - 14.0);
        self.ctx.set_fill_style_str(&self.inks.paper);
        self.ctx.fill_rect(x - 5.0, y - 15.0, wide + 10.0, 21.0);
        self.ctx.set_fill_style_str(&self.inks.wall);
        let _ = self.ctx.fill_text(text, x, y);
    }
}

/// A imagem que vai por baixo, e quanto ela se vê.
pub(super) struct Under<'a> {
    pub(super) image: &'a ImageBitmap,
    pub(super) alpha: f64,
}

/// O que vai com o desenho: as partes com erro, a imagem por baixo, se aparece, e o ponteiro, em pixels.
pub(super) struct Around<'a> {
    pub(super) wrong: &'a [Part],
    pub(super) under: Option<Under<'a>>,
    pub(super) pointer: Option<(f64, f64)>,
}

/// Pinta o quadro.
pub(super) fn paint(
    ctx: &CanvasRenderingContext2d,
    style: &CssStyleDeclaration,
    ratio: f64,
    view: View,
    shown: &Shown,
    Around {
        wrong,
        under,
        pointer,
    }: &Around<'_>,
) {
    let Some(canvas) = ctx.canvas() else { return };
    let size = (
        f64::from(canvas.client_width()),
        f64::from(canvas.client_height()),
    );
    // mudar a largura limpa o canvas: só quando mudou
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "o tamanho de uma tela"
    )]
    let (w, h) = (
        (size.0 * ratio).round() as u32,
        (size.1 * ratio).round() as u32,
    );
    if canvas.width() != w || canvas.height() != h {
        canvas.set_width(w);
        canvas.set_height(h);
    }
    let _ = ctx.set_transform(ratio, 0.0, 0.0, ratio, 0.0, 0.0);
    let b = Brush {
        ctx,
        view,
        inks: Inks::of(style),
    };
    let d = &shown.drawing;
    b.paper(d, size);
    if let (Some(g), Some(under)) = (&d.guide, under) {
        b.guide(g, under);
    }
    b.regions(d);
    b.grid(d);
    b.things(d);
    for w in &d.walls {
        b.wall(w);
    }
    b.heights(d);
    for part in *wrong {
        b.outline(d, *part, &b.inks.wrong);
    }
    for part in &shown.chosen {
        b.outline(d, *part, &b.inks.chosen);
    }
    if let (Some(only), 1) = (shown.chosen.first(), shown.chosen.len()) {
        for p in hit::points(d, *only) {
            b.dot(p, 5.0, &b.inks.paper);
        }
    }
    b.hand(shown);
    if let (Some(text), Some(at)) = (&shown.size, pointer) {
        b.label(text, *at);
    }
}
