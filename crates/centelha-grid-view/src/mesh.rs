//! As malhas e as instâncias, já em bytes para o `bufferData` (`f32` em little-endian, como o wasm guarda):
//! sem `unsafe` e sem dependência (pesquisa 13, §1.3, caminho A).
//!
//! | Buffer | Por vértice ou instância | Bytes |
//! |---|---|---|
//! | chão | posição (3) | 12 por vértice |
//! | muros e faces das plataformas | posição (3), luz (1) | 16 por vértice |
//! | cartões | pé (3), largura e altura (2), camada (1), estado (1), pronta (1) | 32 por instância |
//! | anel e sombra | pé (3), raio (1), frente (1), estado (1), inclinação em x e z (2) | 32 por instância |
//! | caminho | posição (3), distância percorrida (1) | 16 por vértice |

use crate::math::Vec3;
use crate::scene::{Piece, Region, Scene, Slope, Thing, Wall, region_at};

/// Escreve `f32` em bytes.
#[derive(Debug, Default)]
pub struct Bytes(pub Vec<u8>);

impl Bytes {
    pub fn with_capacity(n: usize) -> Self {
        Self(Vec::with_capacity(n))
    }

    pub fn f(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_le_bytes());
        self
    }

    pub fn v3(&mut self, v: Vec3) -> &mut Self {
        self.f(v.x).f(v.y).f(v.z)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// O estado de uma peça no desenho.
pub const STATE_NORMAL: f32 = 0.0;
pub const STATE_HOVER: f32 = 1.0;
pub const STATE_SELECTED: f32 = 2.0;

fn corners(r: &Region) -> [Vec3; 4] {
    let p = |x: f32, z: f32| Vec3::new(x, r.height_at(x, z), z);
    [
        p(r.x0, r.z0),
        p(r.x1, r.z0),
        p(r.x1 + r.lean[1], r.z1),
        p(r.x0 + r.lean[0], r.z1),
    ]
}

/// O chão: dois triângulos por região. Devolve os bytes e o número de vértices.
pub fn floor(scene: &Scene) -> (Bytes, i32) {
    let mut b = Bytes::with_capacity(scene.regions.len() * 6 * 12);
    for r in &scene.regions {
        let c = corners(r);
        for i in [0, 2, 1, 0, 3, 2] {
            b.v3(c[i]);
        }
    }
    let n = scene.regions.len() * 6;
    (b, n as i32)
}

/// A caixa do muro. `look` é o código do material ([`crate::doors::Look::code`]): vai somado ao dobro na luz, e
/// o shader separa os dois (a luz fica abaixo de 2).
fn wall_box(b: &mut Bytes, w: &Wall, look: f32) {
    let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
    let len = crate::math::sqrt(dx * dx + dz * dz).max(1e-6);
    let (ux, uz) = (dx / len, dz / len);
    let (nx, nz) = (-uz * w.thickness * 0.5, ux * w.thickness * 0.5);
    let (y0, y1) = (w.base, w.base + w.height);
    let p = |x: f32, z: f32, y: f32| Vec3::new(x, y, z);
    let a0 = p(w.a.0 + nx, w.a.1 + nz, y0);
    let a1 = p(w.a.0 - nx, w.a.1 - nz, y0);
    let b0 = p(w.b.0 + nx, w.b.1 + nz, y0);
    let b1 = p(w.b.0 - nx, w.b.1 - nz, y0);
    let up = Vec3::new(0.0, y1 - y0, 0.0);
    // A luz de cada face: de cima e de um lado, fixa (sem normal no shader).
    let side = |nx: f32, nz: f32| {
        0.62 + 0.25 * (nx * 0.6 - nz * 0.8) / (nx * nx + nz * nz).sqrt().max(1e-6)
    };
    let mut quad = |q: [Vec3; 4], light: f32| {
        for i in [0, 1, 2, 0, 2, 3] {
            b.v3(q[i]).f(light + 2.0 * look);
        }
    };
    quad([a0 + up, b0 + up, b1 + up, a1 + up], 1.0);
    quad([a0, b0, b0 + up, a0 + up], side(nx, nz));
    quad([b1, a1, a1 + up, b1 + up], side(-nx, -nz));
    quad([a1, a0, a0 + up, a1 + up], side(-ux, -uz));
    quad([b0, b1, b1 + up, b0 + up], side(ux, uz));
}

/// O código do material da moldura, depois dos de [`crate::doors::Look::code`].
const LOOK_FRAME: f32 = 5.0;
/// E o da parte do muro que subiu, quase toda vazia.
const LOOK_RISEN: f32 = 10.0;
/// A grossura da moldura, em metros: a mesma do contorno da peça.
const FRAME_M: f32 = 0.07;

/// A moldura em volta da porta destacada: dois postes e duas travessas, mais grossos que ela, para aparecerem dos
/// dois lados e de cima.
fn frame(w: &Wall) -> [Wall; 4] {
    let (dx, dz) = (w.b.0 - w.a.0, w.b.1 - w.a.1);
    let len = crate::math::sqrt(dx * dx + dz * dz).max(1e-6);
    let along = |at: f32| (w.a.0 + dx / len * at, w.a.1 + dz / len * at);
    let part = |from: f32, to: f32, up: f32, height: f32| Wall {
        a: along(from),
        b: along(to),
        base: w.base + up,
        height,
        thickness: w.thickness + 2.0 * FRAME_M,
        ..*w
    };
    [
        part(-FRAME_M, 0.0, 0.0, w.height + FRAME_M),
        part(len, len + FRAME_M, 0.0, w.height + FRAME_M),
        part(0.0, len, w.height, FRAME_M),
        part(0.0, len, 0.0, FRAME_M),
    ]
}

/// A grossura do tampo e das pernas da mesa e da cadeira, em metros.
const BOARD_M: f32 = 0.07;
/// Quanto o objeto sob o ponteiro clareia.
const LIT: f32 = 1.35;

/// O código da casca do tronco, depois dos de [`crate::things`].
const LOOK_BARK: f32 = 9.0;

/// Um contorno em pé, com a tampa e sem o fundo. Devolve o meio dele.
fn prism(
    b: &mut Bytes,
    outline: &[(f32, f32)],
    (bottom, top): (f32, f32),
    look: f32,
    shine: f32,
) -> Option<(f32, f32)> {
    let at = |(x, z): (f32, f32), y: f32| Vec3::new(x, y, z);
    let (&first, n) = (outline.first()?, outline.len() as f32);
    let mut put = |q: Vec3, light: f32| {
        b.v3(q).f((light * shine).min(1.9) + 2.0 * look);
    };
    for two in outline.windows(2).skip(1) {
        for p in [first, two[0], two[1]] {
            put(at(p, top), 1.0);
        }
    }
    let middle = outline
        .iter()
        .fold((0.0, 0.0), |a, p| (a.0 + p.0, a.1 + p.1));
    let middle = (middle.0 / n, middle.1 / n);
    for (&p, &q) in outline.iter().zip(outline.iter().cycle().skip(1)) {
        // a luz da face, pelo lado para onde ela olha
        let (mut nx, mut nz) = (q.1 - p.1, p.0 - q.0);
        if nx * (p.0 - middle.0) + nz * (p.1 - middle.1) < 0.0 {
            (nx, nz) = (-nx, -nz);
        }
        let len = crate::math::sqrt(nx * nx + nz * nz).max(1e-6);
        let light = 0.62 + 0.25 * (nx * 0.6 - nz * 0.8) / len;
        let face = [at(p, bottom), at(q, bottom), at(q, top), at(p, top)];
        for i in [0, 1, 2, 0, 2, 3] {
            put(face[i], light);
        }
    }
    Some(middle)
}

/// Um objeto: o contorno dele em pé. A mesa de pé é o tampo e uma perna em cada canto.
fn thing(b: &mut Bytes, t: &Thing, lit: bool) {
    let shine = if lit { LIT } else { 1.0 };
    let bottom = if t.legs {
        (t.top - BOARD_M).max(t.base)
    } else {
        t.base
    };
    let Some(middle) = prism(b, &t.outline, (bottom, t.top), t.look.code(), shine) else {
        return;
    };
    for &(x, z) in t.outline.iter().filter(|_| t.legs) {
        // um pouco para dentro do canto
        let (x, z) = (x + (middle.0 - x) * 0.12, z + (middle.1 - z) * 0.12);
        let leg = Wall {
            a: (x - BOARD_M * 0.5, z),
            b: (x + BOARD_M * 0.5, z),
            base: t.base,
            height: bottom - t.base,
            thickness: BOARD_M,
            hides: false,
            heights_cm: None,
        };
        wall_box(b, &leg, t.look.code());
    }
}

/// Os muros, os objetos e as faces das plataformas: caixas sem a tampa de baixo, 10 triângulos cada. A porta, a janela e a
/// porta secreta (no modo Mestre) levam o material próprio, e a porta aberta é a folha girada (G015).
/// Cada porta destacada leva a moldura, 4 caixas a mais.
pub fn walls(scene: &Scene) -> (Bytes, i32) {
    let frames: Vec<_> = scene.framed().flat_map(|w| frame(&w)).collect();
    let count = scene.walls.len() + scene.sides.len() + frames.len();
    let mut b = Bytes::with_capacity(count * 30 * 16);
    for i in 0..scene.walls.len() {
        if let (Some(t), Some(w)) = (scene.grown(i), scene.walls.get(i)) {
            let look = if t.tree { LOOK_BARK } else { 0.0 };
            prism(&mut b, &t.outline, (w.base, w.base + w.height), look, 1.0);
        } else if let Some(w) = scene.drawn_wall(i) {
            wall_box(&mut b, &w, scene.look(i).code());
        }
    }
    for i in 0..scene.raised.len() {
        if let Some(w) = scene.risen(i) {
            wall_box(&mut b, &w, LOOK_RISEN);
        }
    }
    for w in &scene.sides {
        wall_box(&mut b, w, 0.0);
    }
    for w in &frames {
        wall_box(&mut b, w, LOOK_FRAME);
    }
    for (i, t) in scene.things.iter().enumerate() {
        thing(&mut b, t, scene.lit_thing == Some(i));
    }
    let n = b.len() / 16;
    (b, n as i32)
}

fn state(scene: &Scene, i: usize) -> f32 {
    if scene.selected == Some(i) {
        STATE_SELECTED
    } else if scene.hovered == Some(i) {
        STATE_HOVER
    } else {
        STATE_NORMAL
    }
}

/// O que a peça escondida soma ao estado do cartão e ao do anel.
const HIDDEN_CARD: f32 = 4.0;
/// E o da desmaiada, também só no cartão.
const FAINT_CARD: f32 = 8.0;
const HIDDEN_RING: f32 = 64.0;

fn veil(p: &Piece, plus: f32) -> f32 {
    if p.hidden { plus } else { 0.0 }
}

/// Os bytes de cada instância, do cartão e do anel.
pub const INSTANCE: usize = 48;
/// Quantos anéis uma peça pode ter: o dela e, fora do chão, a sombra embaixo e o fio até lá.
pub const RINGS: usize = 3;
/// O estado do anel que é só a sombra de quem está na parede ou no teto, e o do fio.
const FALL: f32 = 128.0;
const THREAD: f32 = 129.0;

/// Onde o cartão ou o anel se prende, e o fim da instância: para onde o corpo sai e a altura do chão. Zeros, no chão.
fn end(b: &mut Bytes, p: &Piece) {
    match &p.perch {
        Some(q) => b.v3(q.out).f(q.floor),
        None => b.v3(Vec3::new(0.0, 0.0, 0.0)).f(0.0),
    };
}

fn base(p: &Piece) -> Vec3 {
    p.perch.map_or(p.pos, |q| q.at)
}

/// As instâncias dos cartões. `ready(camada)` diz se a ilustração já subiu.
pub fn cards(scene: &Scene, ready: &dyn Fn(u32) -> bool) -> Bytes {
    let mut b = Bytes::with_capacity(scene.pieces.len() * INSTANCE);
    for (i, p) in scene.pieces.iter().enumerate() {
        b.v3(base(p))
            .f(p.width)
            .f(p.height)
            .f(p.layer as f32)
            .f(state(scene, i) + veil(p, HIDDEN_CARD) + if p.faint { FAINT_CARD } else { 0.0 })
            .f(if ready(p.layer) { 1.0 } else { 0.0 });
        end(&mut b, p);
    }
    b
}

/// As instâncias do contorno: a peça sob o ponteiro e a selecionada, no formato dos cartões.
pub fn outlines(scene: &Scene) -> Bytes {
    let mut b = Bytes::with_capacity(2 * INSTANCE);
    let mut seen = None;
    for i in [scene.selected, scene.hovered].into_iter().flatten() {
        if seen == Some(i) {
            continue;
        }
        seen = Some(i);
        if let Some(p) = scene.pieces.get(i) {
            b.v3(base(p))
                .f(p.width)
                .f(p.height)
                .f(p.layer as f32)
                .f(state(scene, i))
                .f(1.0);
            end(&mut b, p);
        }
    }
    b
}

/// As instâncias do anel com a sombra: o pé, a frente (x, z) com comprimento 1, o estado e a inclinação do chão.
/// O estado leva também o setor marcado: `estado + 4 · (1 + setor)`, com o setor 0 frente, 1 flanco, 2 costas
/// (o lado do ataque contra a peça sob o ponteiro, que sai do motor), e a faixa da área em que a peça está:
/// `+ 16 · faixa` (0 fora, 1 leve, 2 metade, 3 inteiro, do motor). `bands` vem pelo índice da peça.
/// Quem está na parede ou no teto tem o anel ali; no chão embaixo ficam a sombra, onde ela cai, e o fio do chão ao corpo.
pub fn rings(scene: &Scene, mark: Option<(usize, u8)>, bands: &[u8]) -> Bytes {
    let mut b = Bytes::with_capacity(scene.pieces.len() * INSTANCE);
    for (i, p) in scene.pieces.iter().enumerate() {
        let (sx, sz) = region_at(&scene.regions, p.pos.x, p.pos.z)
            .filter(|r| r.slope != Slope::Flat)
            .map_or((0.0, 0.0), Region::gradient);
        let (fx, fz) = p.perch.map_or_else(|| p.facing_xz(), |q| q.face);
        let marked = mark
            .filter(|&(j, _)| j == i)
            .map_or(0.0, |(_, side)| 4.0 * (1.0 + f32::from(side)));
        if let Some(q) = &p.perch {
            b.v3(p.pos).f(0.0).f(0.0).f(FALL).f(sx).f(sz);
            b.v3(Vec3::new(0.0, 0.0, 0.0)).f(0.0);
            // no teto, o fio para na cabeça
            let hang = if q.out.y < -0.5 { p.height } else { 0.0 };
            let long = (q.at.y - hang - p.pos.y).max(0.0);
            b.v3(p.pos).f(0.0).f(0.0).f(THREAD).f(0.0).f(0.0);
            b.v3(Vec3::new(0.0, long, 0.0)).f(0.0);
        }
        b.v3(base(p))
            .f(fx)
            .f(fz)
            .f(state(scene, i)
                + marked
                + 16.0 * f32::from(bands.get(i).copied().unwrap_or(0))
                + veil(p, HIDDEN_RING))
            .f(sx)
            .f(sz);
        end(&mut b, p);
    }
    b
}

/// O setor do anel no ponto `v` (x, z) a partir do centro, com a frente `f` (x, z): 0 frente, 1 flanco, 2 costas.
/// É a conta do `RING_FS`, a mesma do `attack_side` do motor (CB1 e CB2): frente com `d >= |c|`, costas com
/// `-d > |c|`, sem ângulo nem constante.
pub fn ring_sector(f: (f32, f32), v: (f32, f32)) -> u8 {
    let d = f.0 * v.0 + f.1 * v.1;
    let c = (f.0 * v.1 - f.1 * v.0).abs();
    if d >= c {
        0
    } else if -d > c {
        2
    } else {
        1
    }
}

/// O tipo do trecho do caminho fantasma: normal, terreno difícil, além do passo, recusado pelo motor.
pub const KIND_NORMAL: f32 = 0.0;
pub const KIND_DIFFICULT: f32 = 1.0;
pub const KIND_OVER: f32 = 2.0;
pub const KIND_REFUSED: f32 = 3.0;
/// A ordem guardada: o caminho que falta.
pub const KIND_ORDER: f32 = 4.0;

/// O caminho fantasma: uma faixa de triângulos, dois vértices por ponto, abertos na perpendicular do chão, 2 cm
/// acima dele, cada um com a distância percorrida e o tipo do trecho. `width` em metros.
pub fn path(points: &[Vec3], kinds: &[f32], width: f32) -> (Bytes, i32) {
    let mut b = Bytes::with_capacity(points.len() * 2 * 20);
    let mut dist = 0.0;
    for (i, p) in points.iter().enumerate() {
        let kind = kinds.get(i).copied().unwrap_or(0.0);
        let prev = points.get(i.wrapping_sub(1)).copied().unwrap_or(*p);
        let next = points.get(i + 1).copied().unwrap_or(*p);
        let d = Vec3::new(next.x - prev.x, 0.0, next.z - prev.z).normalize();
        let n = Vec3::new(-d.z, 0.0, d.x) * (width * 0.5);
        if i > 0 {
            dist += (*p - prev).length();
        }
        let lift = Vec3::new(0.0, 0.02, 0.0);
        b.v3(*p + n + lift).f(dist).f(kind);
        b.v3(*p - n + lift).f(dist).f(kind);
    }
    (b, (points.len() * 2) as i32)
}

/// Vários caminhos numa faixa só: entre um e outro, dois vértices repetidos (triângulos sem área), para uma
/// chamada de desenho só.
pub fn paths(list: &[(Vec<Vec3>, Vec<f32>)], width: f32) -> (Bytes, i32) {
    const V: usize = 20;
    let mut out = Bytes::with_capacity(list.iter().map(|l| l.0.len() * 2 * V + 2 * V).sum());
    let mut n = 0;
    for (points, kinds) in list.iter().filter(|l| l.0.len() >= 2) {
        let (b, k) = path(points, kinds, width);
        if n > 0 {
            let last = out.0[out.0.len() - V..].to_vec();
            out.0.extend_from_slice(&last);
            out.0.extend_from_slice(&b.0[..V]);
            n += 2;
        }
        out.0.extend_from_slice(&b.0);
        n += k;
    }
    (out, n)
}

/// O caminho por trechos: cada pedaço, uma faixa deitada no apoio dele, 3 cm para fora. Entre um e outro, vértices repetidos.
#[cfg(feature = "mesa")]
pub fn bends(line: &[crate::climb::Bend], width: f32) -> (Bytes, i32) {
    let mut b = Bytes::with_capacity(line.len() * 6 * 20);
    let (mut n, mut dist) = (0, 0.0);
    for pair in line.windows(2) {
        let (from, to, out) = (pair[0].at, pair[1].at, pair[1].out);
        let way = to - from;
        let side = way.cross(out).normalize() * (width * 0.5);
        let end = dist + way.length();
        let (from, to) = (from + out * 0.03, to + out * 0.03);
        let corners = [
            (from + side, dist),
            (from - side, dist),
            (to + side, end),
            (to - side, end),
        ];
        for k in [0, 0, 1, 2, 3, 3] {
            let (at, d) = corners[k];
            b.v3(at).f(d).f(KIND_NORMAL);
        }
        n += 6;
        dist = end;
    }
    (b, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::{Art, fixed};

    fn scene() -> Scene {
        let arts: Vec<Art> = (0..60)
            .map(|i| Art {
                name: format!("c{i}"),
                width: 600,
                height: 400,
            })
            .collect();
        fixed(60, &arts)
    }

    #[test]
    fn sizes_match_the_layout() {
        let s = scene();
        let (f, nf) = floor(&s);
        assert_eq!(f.len(), nf as usize * 12);
        let (w, nw) = walls(&s);
        assert_eq!(w.len(), nw as usize * 16);
        assert_eq!(cards(&s, &|_| true).len(), 60 * INSTANCE);
        // o estado de cada cartão: a escondida soma 4, e a desmaiada, 8, sem se confundir com a escolhida
        let mut s = s;
        s.selected = Some(1);
        s.pieces[0].hidden = true;
        s.pieces[1].faint = true;
        (s.pieces[2].hidden, s.pieces[2].faint) = (true, true);
        let b = cards(&s, &|_| true);
        let state = |i: usize| {
            f32::from_le_bytes(
                b.0[i * INSTANCE + 24..i * INSTANCE + 28]
                    .try_into()
                    .unwrap(),
            )
        };
        assert_eq!([0, 1, 2, 3].map(state), [4.0, 10.0, 12.0, 0.0]);
        assert_eq!(rings(&s, None, &[]).len(), 60 * INSTANCE);
        let one = |pts: usize| (vec![Vec3::new(0.0, 0.0, 0.0); pts], vec![0.0; pts]);
        let (b, n) = paths(&[one(3), one(1), one(4)], 0.1);
        assert_eq!(
            n,
            6 + 2 + 8,
            "a segunda (um ponto só) fica de fora; a junta tem dois vértices"
        );
        assert_eq!(b.len(), n as usize * 20);
        let pts = [Vec3::new(1.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 1.0)];
        let (p, np) = path(&pts, &[0.0, 1.0], 0.12);
        assert_eq!(p.len(), np as usize * 20);
    }

    #[test]
    fn the_triangle_budget_holds() {
        // Plano §6.1: até 10 mil triângulos na cena.
        let s = scene();
        let tris = floor(&s).1 / 3 + walls(&s).1 / 3 + 2 * s.pieces.len() as i32 * 2 + 400 * 2;
        assert!(tris < 10_000, "{tris} triângulos");
    }

    #[test]
    fn outline_has_selected_and_hovered_once() {
        let mut s = scene();
        s.selected = Some(3);
        s.hovered = Some(3);
        assert_eq!(outlines(&s).len(), INSTANCE);
        s.hovered = Some(4);
        assert_eq!(outlines(&s).len(), 2 * INSTANCE);
    }
}
