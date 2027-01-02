//! O desenhista: os programas, os buffers, as texturas e os passes de um quadro (pesquisa 13, "Arquitetura do
//! desenho em passes"). Tudo o que está aqui se refaz do modelo da cena e das imagens já decodificadas: é o que
//! deixa a perda de contexto voltar sem recarregar a página.
//!
//! O contador: toda chamada WebGL do quadro passa por [`Gl::c`] (e as de desenho por [`Gl::d`]), e a medida lê
//! quantas foram. As consultas de tempo da GPU, só na medida, ficam fora da conta.

use std::cell::Cell;

use wasm_bindgen::JsValue;
use web_sys::{
    ImageBitmap, WebGl2RenderingContext as G, WebGlBuffer, WebGlFramebuffer, WebGlProgram,
    WebGlRenderbuffer, WebGlShader, WebGlTexture, WebGlUniformLocation, WebGlVertexArrayObject,
};

use super::shaders::{self, source};
use crate::camera::Camera;
use crate::mesh::{self, Bytes};
use crate::scene::{AreaShape, FRAME, Scene};

/// O tamanho do bloco `Cena`, em bytes: a matriz, três `vec4`, os quatro do chão do lugar e o olho.
const CENA: usize = 64 + 8 * 16;

/// `COMPLETION_STATUS_KHR` do `KHR_parallel_shader_compile` (registro da Khronos).
const COMPLETION_STATUS_KHR: u32 = 0x91B1;
/// `TEXTURE_MAX_ANISOTROPY_EXT` e `MAX_TEXTURE_MAX_ANISOTROPY_EXT` do `EXT_texture_filter_anisotropic`.
const TEXTURE_MAX_ANISOTROPY_EXT: u32 = 0x84FE;
const MAX_TEXTURE_MAX_ANISOTROPY_EXT: u32 = 0x84FF;
/// O máximo de peças que os buffers de instância aceitam.
pub(crate) const MAX_PIECES: usize = 64;

/// O contexto com o contador de chamadas do quadro.
#[derive(Debug)]
pub(crate) struct Gl {
    pub(crate) raw: G,
    calls: Cell<u32>,
    draws: Cell<u32>,
}

impl Gl {
    fn new(raw: G) -> Self {
        Self {
            raw,
            calls: Cell::new(0),
            draws: Cell::new(0),
        }
    }

    /// Uma chamada WebGL contada.
    pub(crate) fn c(&self) -> &G {
        self.calls.set(self.calls.get() + 1);
        &self.raw
    }

    /// Uma chamada de desenho (conta nas duas).
    pub(crate) fn d(&self) -> &G {
        self.draws.set(self.draws.get() + 1);
        self.c()
    }

    /// As chamadas e os desenhos desde a última leitura, e zera.
    pub(crate) fn take(&self) -> (u32, u32) {
        (self.calls.replace(0), self.draws.replace(0))
    }
}

/// O antisserrilhado: nenhum, o do contexto (o navegador escolhe), ou o próprio com 2 ou 4 amostras.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Aa {
    Off,
    Context,
    Msaa(i32),
}

#[derive(Debug)]
struct Program {
    p: WebGlProgram,
    shaders: [WebGlShader; 2],
}

#[derive(Debug)]
struct Msaa {
    fb: WebGlFramebuffer,
    color: WebGlRenderbuffer,
    depth: WebGlRenderbuffer,
    size: (i32, i32),
    samples: i32,
}

/// Uma malha estática ou dinâmica: o VAO, o buffer e quantos vértices (ou instâncias).
#[derive(Debug)]
struct Mesh {
    vao: WebGlVertexArrayObject,
    buf: WebGlBuffer,
    count: i32,
}

#[derive(Debug)]
pub(crate) struct Renderer {
    pub(crate) gl: Gl,
    progs: Vec<Program>,
    linked: bool,
    parallel: bool,
    ubo: WebGlBuffer,
    floor: Mesh,
    /// A névoa é a do chão que o grupo viu: só o chão escurece.
    seen_floor: bool,
    /// As tintas do lugar.
    soil: [f32; 16],
    walls: Mesh,
    cards: Mesh,
    outline: Mesh,
    rings: Mesh,
    line: Mesh,
    tex_map: WebGlTexture,
    map_ready: bool,
    tex_art: WebGlTexture,
    pub(crate) layer: i32,
    art_ready: Vec<bool>,
    art_mips: bool,
    /// A névoa fica presa na unidade 2 (RG8: a névoa e o terreno difícil); reescrita quando a visão muda.
    tex_fog: WebGlTexture,
    /// O tamanho do mapa em metros (a névoa e a imagem cobrem o mapa inteiro).
    map_m: (f32, f32),
    area_locs: Option<(
        WebGlUniformLocation,
        WebGlUniformLocation,
        WebGlUniformLocation,
    )>,
    aniso: Option<f32>,
    pub(crate) samples: i32,
    max_samples: i32,
    msaa: Option<Msaa>,
    /// Bytes de textura e de buffer alocados (a conta da memória de vídeo).
    pub(crate) bytes_tex: f64,
    pub(crate) bytes_buf: f64,
}

const P_FLOOR: usize = 0;
const P_WALL: usize = 1;
const P_CARD: usize = 2;
const P_OUTLINE: usize = 3;
const P_AREA: usize = 4;
const P_RING: usize = 5;
const P_LINE: usize = 6;

fn err(what: &str) -> JsValue {
    JsValue::from_str(what)
}

/// Quantos níveis de mipmap uma textura de `w` × `h` tem.
pub(crate) fn levels(w: i32, h: i32) -> i32 {
    32 - (w.max(h).max(1) as u32).leading_zeros() as i32
}

fn compile(gl: &G, vs: &str, fs: &str) -> Result<Program, JsValue> {
    let p = gl.create_program().ok_or_else(|| err("sem programa"))?;
    let mut out = Vec::with_capacity(2);
    for (kind, body) in [(G::VERTEX_SHADER, vs), (G::FRAGMENT_SHADER, fs)] {
        let s = gl.create_shader(kind).ok_or_else(|| err("sem shader"))?;
        gl.shader_source(&s, &source(body));
        gl.compile_shader(&s);
        gl.attach_shader(&p, &s);
        out.push(s);
    }
    gl.link_program(&p);
    let [a, b]: [WebGlShader; 2] = out.try_into().map_err(|_| err("shaders"))?;
    Ok(Program { p, shaders: [a, b] })
}

fn new_buffer(gl: &G, target: u32, bytes: &[u8], usage: u32) -> Result<WebGlBuffer, JsValue> {
    let b = gl.create_buffer().ok_or_else(|| err("sem buffer"))?;
    gl.bind_buffer(target, Some(&b));
    gl.buffer_data_with_u8_array(target, bytes, usage);
    Ok(b)
}

fn new_vao(gl: &G) -> Result<WebGlVertexArrayObject, JsValue> {
    let v = gl.create_vertex_array().ok_or_else(|| err("sem VAO"))?;
    gl.bind_vertex_array(Some(&v));
    Ok(v)
}

/// `(posição, tamanho, deslocamento)` de cada atributo, com o passo e o divisor.
fn attribs(gl: &G, list: &[(u32, i32, i32)], stride: i32, divisor: u32) {
    for &(loc, size, offset) in list {
        gl.enable_vertex_attrib_array(loc);
        gl.vertex_attrib_pointer_with_i32(loc, size, G::FLOAT, false, stride, offset);
        gl.vertex_attrib_divisor(loc, divisor);
    }
}

fn quad(gl: &G, corners: [f32; 8]) -> Result<WebGlBuffer, JsValue> {
    let mut b = Bytes::with_capacity(32);
    for v in corners {
        b.f(v);
    }
    new_buffer(gl, G::ARRAY_BUFFER, &b.0, G::STATIC_DRAW)
}

/// Uma malha de instâncias: o quadrilátero (atributo 0) e o buffer de instâncias com os atributos dados.
fn instanced(
    gl: &G,
    corners: &WebGlBuffer,
    capacity: usize,
    list: &[(u32, i32, i32)],
) -> Result<Mesh, JsValue> {
    let vao = new_vao(gl)?;
    gl.bind_buffer(G::ARRAY_BUFFER, Some(corners));
    attribs(gl, &[(0, 2, 0)], 8, 0);
    let buf = gl.create_buffer().ok_or_else(|| err("sem buffer"))?;
    gl.bind_buffer(G::ARRAY_BUFFER, Some(&buf));
    gl.buffer_data_with_i32(
        G::ARRAY_BUFFER,
        (capacity * mesh::INSTANCE) as i32,
        G::DYNAMIC_DRAW,
    );
    attribs(gl, list, mesh::INSTANCE as i32, 1);
    Ok(Mesh { vao, buf, count: 0 })
}

/// Reserva a memória das ilustrações na textura presa, com todos os níveis. Devolve quantos bytes ela toma.
fn art_storage(gl: &G, layer: i32, layers: usize) -> f64 {
    gl.tex_storage_3d(
        G::TEXTURE_2D_ARRAY,
        levels(layer, layer),
        G::RGBA8,
        layer,
        layer,
        layers as i32,
    );
    f64::from(layer) * f64::from(layer) * 4.0 * layers as f64 * 4.0 / 3.0
}

fn texture(gl: &G, target: u32, min: u32) -> Result<WebGlTexture, JsValue> {
    let t = gl.create_texture().ok_or_else(|| err("sem textura"))?;
    gl.bind_texture(target, Some(&t));
    gl.tex_parameteri(target, G::TEXTURE_MIN_FILTER, min as i32);
    gl.tex_parameteri(target, G::TEXTURE_MAG_FILTER, G::LINEAR as i32);
    gl.tex_parameteri(target, G::TEXTURE_WRAP_S, G::CLAMP_TO_EDGE as i32);
    gl.tex_parameteri(target, G::TEXTURE_WRAP_T, G::CLAMP_TO_EDGE as i32);
    Ok(t)
}

impl Renderer {
    /// Cria tudo e dispara a compilação dos programas (que corre em paralelo com o resto, e com as imagens).
    pub(crate) fn new(
        raw: G,
        scene: &Scene,
        layer: i32,
        layers: usize,
        aa: Aa,
        aniso: f32,
        fog: &[u8],
    ) -> Result<Self, JsValue> {
        let gl = &raw;
        let parallel = gl
            .get_extension("KHR_parallel_shader_compile")
            .ok()
            .flatten()
            .is_some();
        let aniso_max = gl
            .get_extension("EXT_texture_filter_anisotropic")
            .ok()
            .flatten()
            .and_then(|_| gl.get_parameter(MAX_TEXTURE_MAX_ANISOTROPY_EXT).ok())
            .and_then(|v| v.as_f64());
        let aniso = aniso_max.map(|m| crate::math::clamp(aniso, 1.0, m as f32));
        let max_samples = gl
            .get_parameter(G::MAX_SAMPLES)
            .ok()
            .and_then(|v| v.as_f64())
            .unwrap_or(0.0) as i32;
        let progs = vec![
            compile(gl, shaders::FLOOR_VS, shaders::FLOOR_FS)?,
            compile(gl, shaders::WALL_VS, shaders::WALL_FS)?,
            compile(gl, shaders::CARD_VS, shaders::CARD_FS)?,
            compile(gl, shaders::CARD_VS, shaders::OUTLINE_FS)?,
            compile(gl, shaders::FLOOR_VS, shaders::AREA_FS)?,
            compile(gl, shaders::RING_VS, shaders::RING_FS)?,
            compile(gl, shaders::LINE_VS, shaders::LINE_FS)?,
        ];

        let mut bytes_buf = 0.0;
        let ubo = gl.create_buffer().ok_or_else(|| err("sem buffer"))?;
        gl.bind_buffer(G::UNIFORM_BUFFER, Some(&ubo));
        gl.buffer_data_with_i32(G::UNIFORM_BUFFER, CENA as i32, G::DYNAMIC_DRAW);
        gl.bind_buffer_base(G::UNIFORM_BUFFER, 0, Some(&ubo));

        let (fb, nf) = mesh::floor(scene);
        let vao = new_vao(gl)?;
        let buf = new_buffer(gl, G::ARRAY_BUFFER, &fb.0, G::STATIC_DRAW)?;
        attribs(gl, &[(0, 3, 0)], 12, 0);
        let floor = Mesh {
            vao,
            buf,
            count: nf,
        };
        let (wb, nw) = mesh::walls(scene);
        let vao = new_vao(gl)?;
        let buf = new_buffer(gl, G::ARRAY_BUFFER, &wb.0, G::STATIC_DRAW)?;
        attribs(gl, &[(0, 4, 0)], 16, 0);
        let walls = Mesh {
            vao,
            buf,
            count: nw,
        };
        let card_quad = quad(gl, [-0.5, 0.0, 0.5, 0.0, -0.5, 1.0, 0.5, 1.0])?;
        let card_attrs = [(1, 3, 0), (2, 2, 12), (3, 3, 20), (4, 4, 32)];
        let cards = instanced(gl, &card_quad, MAX_PIECES, &card_attrs)?;
        let outline = instanced(gl, &card_quad, 2, &card_attrs)?;
        let ring_quad = quad(gl, [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0])?;
        let rings = instanced(
            gl,
            &ring_quad,
            MAX_PIECES * mesh::RINGS,
            &[(1, 3, 0), (2, 3, 12), (3, 2, 24), (4, 4, 32)],
        )?;
        let (lb, nl) = mesh::path(&scene.path, &[], 0.12);
        let vao = new_vao(gl)?;
        let buf = new_buffer(gl, G::ARRAY_BUFFER, &lb.0, G::DYNAMIC_DRAW)?;
        attribs(gl, &[(0, 4, 0), (1, 1, 16)], 20, 0);
        let line = Mesh {
            vao,
            buf,
            count: nl,
        };
        gl.bind_vertex_array(None);
        bytes_buf += (fb.len()
            + wb.len()
            + lb.len()
            + CENA
            + 64
            + (MAX_PIECES * (1 + mesh::RINGS) + 2) * mesh::INSTANCE) as f64;

        // O mapa começa num pixel só (sem textura incompleta nem aviso no console) até a imagem chegar.
        gl.active_texture(G::TEXTURE0);
        let tex_map = texture(gl, G::TEXTURE_2D, G::LINEAR)?;
        gl.tex_storage_2d(G::TEXTURE_2D, 1, G::RGBA8, 1, 1);
        gl.active_texture(G::TEXTURE1);
        let tex_art = texture(gl, G::TEXTURE_2D_ARRAY, G::LINEAR)?;
        let layers = layers.max(1);
        let mut bytes_tex = art_storage(gl, layer, layers);
        gl.active_texture(G::TEXTURE2);
        let tex_fog = texture(gl, G::TEXTURE_2D, G::LINEAR)?;
        let (w, h) = crate::fog::size(scene);
        gl.tex_storage_2d(G::TEXTURE_2D, 1, G::RG8, w as i32, h as i32);
        gl.pixel_storei(G::UNPACK_ALIGNMENT, 1);
        gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            G::TEXTURE_2D,
            0,
            0,
            0,
            w as i32,
            h as i32,
            G::RG,
            G::UNSIGNED_BYTE,
            Some(&crate::fog::texels(scene, fog)),
        )?;
        gl.pixel_storei(G::UNPACK_ALIGNMENT, 4);
        bytes_tex += (w * h * 2) as f64 + 4.0;

        let samples = match aa {
            Aa::Msaa(n) => n.min(max_samples),
            Aa::Off | Aa::Context => 0,
        };
        let mut r = Self {
            gl: Gl::new(raw),
            progs,
            linked: false,
            parallel,
            ubo,
            floor,
            seen_floor: scene.known.is_some(),
            soil: crate::place::Soil::packed(scene.soil.as_ref()),
            walls,
            cards,
            outline,
            rings,
            line,
            tex_map,
            map_ready: false,
            tex_art,
            layer,
            art_ready: vec![false; layers],
            art_mips: false,
            tex_fog,
            map_m: (scene.width, scene.height),
            area_locs: None,
            aniso,
            samples,
            max_samples,
            msaa: None,
            bytes_tex,
            bytes_buf,
        };
        r.update_instances(scene, None, &[]);
        Ok(r)
    }

    /// Os programas terminaram de ligar? Com o `KHR_parallel_shader_compile`, pergunta sem travar; sem ele, a
    /// primeira pergunta espera. Na primeira vez que sim, confere a ligação e prende as unidades e o bloco.
    pub(crate) fn ready(&mut self, scene: &Scene) -> Result<bool, JsValue> {
        if self.linked {
            return Ok(true);
        }
        let gl = &self.gl.raw;
        if self.parallel
            && !self.progs.iter().all(|p| {
                gl.get_program_parameter(&p.p, COMPLETION_STATUS_KHR)
                    .as_bool()
                    .unwrap_or(true)
            })
        {
            return Ok(false);
        }
        for p in &self.progs {
            if gl.get_program_parameter(&p.p, G::LINK_STATUS).as_bool() != Some(true) {
                let mut why = gl.get_program_info_log(&p.p).unwrap_or_default();
                for s in &p.shaders {
                    why.push_str(&gl.get_shader_info_log(s).unwrap_or_default());
                }
                return Err(err(&format!("um programa não ligou: {why}")));
            }
        }
        for (i, p) in self.progs.iter().enumerate() {
            let block = gl.get_uniform_block_index(&p.p, "Cena");
            gl.uniform_block_binding(&p.p, block, 0);
            gl.use_program(Some(&p.p));
            for (name, unit) in [("u_mapt", 0), ("u_art", 1), ("u_fog", 2)] {
                if let Some(loc) = gl.get_uniform_location(&p.p, name) {
                    gl.uniform1i(Some(&loc), unit);
                }
            }
            if let Some(loc) = gl.get_uniform_location(&p.p, "u_grow") {
                gl.uniform1f(Some(&loc), if i == P_OUTLINE { 0.07 } else { 0.0 });
            }
        }
        let area = &self.progs[P_AREA].p;
        self.area_locs = match (
            gl.get_uniform_location(area, "u_a"),
            gl.get_uniform_location(area, "u_b"),
            gl.get_uniform_location(area, "u_n"),
        ) {
            (Some(a), Some(b), Some(n)) => Some((a, b, n)),
            _ => None,
        };
        self.linked = true;
        self.set_areas(&scene.areas);
        gl.use_program(None);
        Ok(true)
    }

    /// As formas das áreas, nos uniformes do programa delas.
    pub(crate) fn set_areas(&self, areas: &[AreaShape]) {
        let Some((la, lb, ln)) = &self.area_locs else {
            return;
        };
        let gl = &self.gl.raw;
        let (mut a, mut b) = ([0.0f32; 16], [0.0f32; 16]);
        let n = areas.len().min(4);
        for (i, s) in areas.iter().take(4).enumerate() {
            let (va, vb) = match *s {
                AreaShape::Circle { x, z, r } => ([0.0, x, z, r], [0.0; 4]),
                AreaShape::Fan {
                    x,
                    z,
                    dir,
                    half,
                    len,
                } => (
                    [1.0, x, z, len],
                    [
                        crate::math::cos(dir),
                        crate::math::sin(dir),
                        crate::math::cos(half),
                        0.0,
                    ],
                ),
                AreaShape::Line {
                    x,
                    z,
                    dir,
                    len,
                    width,
                } => (
                    [2.0, x, z, len],
                    [
                        crate::math::cos(dir),
                        crate::math::sin(dir),
                        width * 0.5,
                        0.0,
                    ],
                ),
            };
            a[i * 4..i * 4 + 4].copy_from_slice(&va);
            b[i * 4..i * 4 + 4].copy_from_slice(&vb);
        }
        gl.use_program(Some(&self.progs[P_AREA].p));
        gl.uniform4fv_with_f32_array(Some(la), &a);
        gl.uniform4fv_with_f32_array(Some(lb), &b);
        gl.uniform1i(Some(ln), n as i32);
    }

    /// Reescreve a névoa (um byte por célula, da visão do motor) com o terreno difícil no segundo canal.
    pub(crate) fn set_fog(&self, scene: &Scene, fog: &[u8]) -> Result<(), JsValue> {
        let gl = self.gl.c();
        let (w, h) = crate::fog::size(scene);
        gl.active_texture(G::TEXTURE2);
        gl.bind_texture(G::TEXTURE_2D, Some(&self.tex_fog));
        gl.pixel_storei(G::UNPACK_ALIGNMENT, 1);
        let res = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            G::TEXTURE_2D,
            0,
            0,
            0,
            w as i32,
            h as i32,
            G::RG,
            G::UNSIGNED_BYTE,
            Some(&crate::fog::texels(scene, fog)),
        );
        // o alinhamento volta a 4 mesmo quando a subida falha
        gl.pixel_storei(G::UNPACK_ALIGNMENT, 4);
        res
    }

    /// Reescreve o chão (o grupo viu mais dele).
    #[cfg(feature = "mesa")]
    pub(crate) fn set_floor(&mut self, scene: &Scene) {
        let (bytes, count) = mesh::floor(scene);
        let gl = self.gl.c();
        gl.bind_buffer(G::ARRAY_BUFFER, Some(&self.floor.buf));
        gl.buffer_data_with_u8_array(G::ARRAY_BUFFER, &bytes.0, G::STATIC_DRAW);
        self.floor.count = count;
    }

    /// Reescreve os muros (uma porta abriu ou fechou, ou o modo da tela mudou: G015).
    pub(crate) fn set_walls(&mut self, scene: &Scene) {
        let (bytes, count) = mesh::walls(scene);
        let gl = self.gl.c();
        gl.bind_buffer(G::ARRAY_BUFFER, Some(&self.walls.buf));
        gl.buffer_data_with_u8_array(G::ARRAY_BUFFER, &bytes.0, G::STATIC_DRAW);
        self.walls.count = count;
    }

    /// Reescreve o caminho fantasma (o buffer cresce se precisar).
    pub(crate) fn set_path(&mut self, bytes: &[u8], count: i32) {
        let gl = self.gl.c();
        gl.bind_buffer(G::ARRAY_BUFFER, Some(&self.line.buf));
        gl.buffer_data_with_u8_array(G::ARRAY_BUFFER, bytes, G::DYNAMIC_DRAW);
        self.line.count = count;
    }

    /// Reescreve as instâncias dos cartões, do contorno e dos anéis (ao escolher, passar sobre uma peça ou mover).
    /// `mark` é a peça sob o ponteiro com o setor do lado do ataque.
    pub(crate) fn update_instances(
        &mut self,
        scene: &Scene,
        mark: Option<(usize, u8)>,
        bands: &[u8],
    ) {
        let ready = &self.art_ready;
        let gl = self.gl.c();
        let cards = mesh::cards(scene, &|l| ready.get(l as usize).copied().unwrap_or(false));
        gl.bind_buffer(G::ARRAY_BUFFER, Some(&self.cards.buf));
        gl.buffer_sub_data_with_i32_and_u8_array(G::ARRAY_BUFFER, 0, &cards.0);
        self.cards.count = (cards.len() / mesh::INSTANCE) as i32;
        let outline = mesh::outlines(scene);
        gl.bind_buffer(G::ARRAY_BUFFER, Some(&self.outline.buf));
        gl.buffer_sub_data_with_i32_and_u8_array(G::ARRAY_BUFFER, 0, &outline.0);
        self.outline.count = (outline.len() / mesh::INSTANCE) as i32;
        let rings = mesh::rings(scene, mark, bands);
        gl.bind_buffer(G::ARRAY_BUFFER, Some(&self.rings.buf));
        gl.buffer_sub_data_with_i32_and_u8_array(G::ARRAY_BUFFER, 0, &rings.0);
        self.rings.count = (rings.len() / mesh::INSTANCE) as i32;
    }

    /// A ilustração da camada já aparece nos cartões.
    #[cfg(any(feature = "mestre", feature = "jogador"))]
    pub(crate) fn has_art(&self, layer: u32) -> bool {
        self.art_ready.get(layer as usize).copied().unwrap_or(false)
    }

    pub(crate) fn map_ready(&self) -> bool {
        self.map_ready
    }

    /// Prepara o mapa de `w` × `h` (a textura com todos os níveis), antes de subir a imagem.
    pub(crate) fn alloc_map(&mut self, w: i32, h: i32) -> Result<(), JsValue> {
        let gl = &self.gl.raw;
        gl.active_texture(G::TEXTURE0);
        gl.delete_texture(Some(&self.tex_map));
        self.tex_map = texture(gl, G::TEXTURE_2D, G::LINEAR_MIPMAP_LINEAR)?;
        if let Some(a) = self.aniso {
            gl.tex_parameterf(G::TEXTURE_2D, TEXTURE_MAX_ANISOTROPY_EXT, a);
        }
        gl.tex_storage_2d(G::TEXTURE_2D, levels(w, h), G::RGBA8, w, h);
        self.bytes_tex += f64::from(w) * f64::from(h) * 4.0 * 4.0 / 3.0;
        self.map_ready = false;
        Ok(())
    }

    /// Sobe um pedaço do mapa (a imagem inteira, ou um ladrilho na posição dele).
    pub(crate) fn upload_map(&mut self, bmp: &ImageBitmap, x: i32, y: i32) -> Result<(), JsValue> {
        let gl = &self.gl.raw;
        gl.active_texture(G::TEXTURE0);
        gl.bind_texture(G::TEXTURE_2D, Some(&self.tex_map));
        gl.tex_sub_image_2d_with_u32_and_u32_and_image_bitmap(
            G::TEXTURE_2D,
            0,
            x,
            y,
            G::RGBA,
            G::UNSIGNED_BYTE,
            bmp,
        )
    }

    /// O mapa subiu inteiro: os mipmaps, e o chão passa a mostrá-lo.
    pub(crate) fn finish_map(&mut self) {
        let gl = &self.gl.raw;
        gl.active_texture(G::TEXTURE0);
        gl.bind_texture(G::TEXTURE_2D, Some(&self.tex_map));
        gl.generate_mipmap(G::TEXTURE_2D);
        self.map_ready = true;
    }

    /// Sobe a ilustração (já do tamanho da camada) na camada dela.
    pub(crate) fn upload_art(&mut self, layer: u32, bmp: &ImageBitmap) -> Result<(), JsValue> {
        let gl = &self.gl.raw;
        gl.active_texture(G::TEXTURE1);
        gl.bind_texture(G::TEXTURE_2D_ARRAY, Some(&self.tex_art));
        gl.tex_sub_image_3d_with_image_bitmap(
            G::TEXTURE_2D_ARRAY,
            0,
            0,
            0,
            layer as i32,
            self.layer,
            self.layer,
            1,
            G::RGBA,
            G::UNSIGNED_BYTE,
            bmp,
        )?;
        if let Some(r) = self.art_ready.get_mut(layer as usize) {
            *r = true;
        }
        Ok(())
    }

    /// Todas as ilustrações subiram? Então os mipmaps da matriz, uma vez só.
    pub(crate) fn finish_arts(&mut self) -> bool {
        if self.art_mips || !self.art_ready.iter().all(|r| *r) {
            return self.art_mips;
        }
        self.mip_arts();
        true
    }

    /// Quantas ilustrações cabem.
    #[cfg(any(feature = "mestre", feature = "jogador"))]
    pub(crate) fn art_layers(&self) -> usize {
        self.art_ready.len()
    }

    /// Troca a textura das ilustrações por uma com lugar para `layers`. As que já tinham subido sobem de novo.
    #[cfg(any(feature = "mestre", feature = "jogador"))]
    pub(crate) fn grow_arts(&mut self, layers: usize) -> Result<(), JsValue> {
        let gl = &self.gl.raw;
        gl.active_texture(G::TEXTURE1);
        let new = texture(gl, G::TEXTURE_2D_ARRAY, G::LINEAR)?;
        gl.delete_texture(Some(&self.tex_art));
        self.tex_art = new;
        let gone = self.art_ready.len() as f64 / layers as f64;
        let bytes = art_storage(gl, self.layer, layers);
        self.bytes_tex += bytes * (1.0 - gone);
        self.art_ready = vec![false; layers];
        self.art_mips = false;
        Ok(())
    }

    /// A camada vai receber outra ilustração: a de antes não aparece mais.
    #[cfg(any(feature = "mestre", feature = "jogador"))]
    pub(crate) fn drop_art(&mut self, layer: usize) {
        if let Some(r) = self.art_ready.get_mut(layer) {
            *r = false;
        }
    }

    /// Uma ilustração nova vai subir: até os mipmaps se refazerem, a leitura é a do nível inteiro.
    #[cfg(any(feature = "mestre", feature = "jogador"))]
    pub(crate) fn unmip_arts(&mut self) {
        if self.art_mips {
            let gl = &self.gl.raw;
            gl.active_texture(G::TEXTURE1);
            gl.bind_texture(G::TEXTURE_2D_ARRAY, Some(&self.tex_art));
            gl.tex_parameteri(G::TEXTURE_2D_ARRAY, G::TEXTURE_MIN_FILTER, G::LINEAR as i32);
            self.art_mips = false;
        }
    }

    /// Os mipmaps das ilustrações que estão na textura.
    pub(crate) fn mip_arts(&mut self) {
        if self.art_mips || !self.art_ready.contains(&true) {
            return;
        }
        let gl = &self.gl.raw;
        gl.active_texture(G::TEXTURE1);
        gl.bind_texture(G::TEXTURE_2D_ARRAY, Some(&self.tex_art));
        gl.generate_mipmap(G::TEXTURE_2D_ARRAY);
        gl.tex_parameteri(
            G::TEXTURE_2D_ARRAY,
            G::TEXTURE_MIN_FILTER,
            G::LINEAR_MIPMAP_LINEAR as i32,
        );
        self.art_mips = true;
    }

    /// Liga ou desliga o antisserrilhado próprio (a qualidade automática desliga).
    pub(crate) fn set_samples(&mut self, n: i32) {
        self.samples = n.min(self.max_samples).max(0);
    }

    fn ensure_msaa(&mut self, w: i32, h: i32) -> Result<(), JsValue> {
        if self.samples == 0 {
            if let Some(m) = self.msaa.take() {
                let gl = &self.gl.raw;
                gl.delete_framebuffer(Some(&m.fb));
                gl.delete_renderbuffer(Some(&m.color));
                gl.delete_renderbuffer(Some(&m.depth));
            }
            return Ok(());
        }
        if self
            .msaa
            .as_ref()
            .is_some_and(|m| m.size == (w, h) && m.samples == self.samples)
        {
            return Ok(());
        }
        let gl = &self.gl.raw;
        if let Some(m) = self.msaa.take() {
            gl.delete_framebuffer(Some(&m.fb));
            gl.delete_renderbuffer(Some(&m.color));
            gl.delete_renderbuffer(Some(&m.depth));
        }
        let fb = gl
            .create_framebuffer()
            .ok_or_else(|| err("sem framebuffer"))?;
        gl.bind_framebuffer(G::FRAMEBUFFER, Some(&fb));
        let rb = |format: u32, attachment: u32| -> Result<WebGlRenderbuffer, JsValue> {
            let r = gl
                .create_renderbuffer()
                .ok_or_else(|| err("sem renderbuffer"))?;
            gl.bind_renderbuffer(G::RENDERBUFFER, Some(&r));
            gl.renderbuffer_storage_multisample(G::RENDERBUFFER, self.samples, format, w, h);
            gl.framebuffer_renderbuffer(G::FRAMEBUFFER, attachment, G::RENDERBUFFER, Some(&r));
            Ok(r)
        };
        let color = rb(G::RGBA8, G::COLOR_ATTACHMENT0)?;
        let depth = rb(G::DEPTH_COMPONENT24, G::DEPTH_ATTACHMENT)?;
        gl.bind_framebuffer(G::FRAMEBUFFER, None);
        self.msaa = Some(Msaa {
            fb,
            color,
            depth,
            size: (w, h),
            samples: self.samples,
        });
        Ok(())
    }

    /// Um quadro: os sete passes, de 4 a 7 chamadas de desenho.
    pub(crate) fn draw(&mut self, cam: &Camera, w: i32, h: i32) -> Result<(), JsValue> {
        self.ensure_msaa(w, h)?;
        let g = &self.gl;
        let fb = self.msaa.as_ref().map(|m| &m.fb);
        if fb.is_some() {
            g.c().bind_framebuffer(G::FRAMEBUFFER, fb);
        }
        g.c().viewport(0, 0, w, h);
        g.c().clear_color(0.07, 0.06, 0.05, 1.0);
        g.c().clear(G::COLOR_BUFFER_BIT | G::DEPTH_BUFFER_BIT);
        g.c().enable(G::DEPTH_TEST);
        g.c().depth_func(G::LEQUAL);

        let mut ubo = Bytes::with_capacity(CENA);
        for v in cam.view_proj().0 {
            ubo.f(v);
        }
        let right = cam.right();
        ubo.f(right.x).f(0.0).f(right.z).f(0.0);
        ubo.f(1.0 / self.map_m.0)
            .f(1.0 / self.map_m.1)
            .f(if self.map_ready { 1.0 } else { 0.0 })
            .f(if self.seen_floor { 1.0 } else { 0.0 });
        ubo.f(FRAME).f(crate::scene::RING).f(0.0).f(0.0);
        for v in self.soil {
            ubo.f(v);
        }
        ubo.v3(cam.eye()).f(0.0);
        g.c().bind_buffer(G::UNIFORM_BUFFER, Some(&self.ubo));
        g.c()
            .buffer_sub_data_with_i32_and_u8_array(G::UNIFORM_BUFFER, 0, &ubo.0);

        let p = &self.progs;
        // Os opacos: chão, muros, cartões e o contorno.
        g.c().use_program(Some(&p[P_FLOOR].p));
        g.c().bind_vertex_array(Some(&self.floor.vao));
        g.d().draw_arrays(G::TRIANGLES, 0, self.floor.count);
        g.c().use_program(Some(&p[P_WALL].p));
        g.c().bind_vertex_array(Some(&self.walls.vao));
        g.d().draw_arrays(G::TRIANGLES, 0, self.walls.count);
        g.c().use_program(Some(&p[P_CARD].p));
        g.c().bind_vertex_array(Some(&self.cards.vao));
        g.d()
            .draw_arrays_instanced(G::TRIANGLE_STRIP, 0, 4, self.cards.count);
        if self.outline.count > 0 {
            g.c().use_program(Some(&p[P_OUTLINE].p));
            g.c().bind_vertex_array(Some(&self.outline.vao));
            g.d()
                .draw_arrays_instanced(G::TRIANGLE_STRIP, 0, 4, self.outline.count);
        }
        // Os decalques no chão: misturados, sem escrever profundidade, puxados para a frente.
        g.c().enable(G::BLEND);
        g.c().blend_func(G::SRC_ALPHA, G::ONE_MINUS_SRC_ALPHA);
        g.c().depth_mask(false);
        g.c().enable(G::POLYGON_OFFSET_FILL);
        g.c().polygon_offset(-1.0, -1.0);
        if self.area_locs.is_some() {
            g.c().use_program(Some(&p[P_AREA].p));
            g.c().bind_vertex_array(Some(&self.floor.vao));
            g.d().draw_arrays(G::TRIANGLES, 0, self.floor.count);
        }
        g.c().use_program(Some(&p[P_RING].p));
        g.c().bind_vertex_array(Some(&self.rings.vao));
        g.d()
            .draw_arrays_instanced(G::TRIANGLE_STRIP, 0, 4, self.rings.count);
        if self.line.count > 0 {
            g.c().use_program(Some(&p[P_LINE].p));
            g.c().bind_vertex_array(Some(&self.line.vao));
            g.d().draw_arrays(G::TRIANGLE_STRIP, 0, self.line.count);
        }
        g.c().disable(G::POLYGON_OFFSET_FILL);
        g.c().depth_mask(true);
        g.c().disable(G::BLEND);
        if let Some(fb) = fb {
            g.c().bind_framebuffer(G::READ_FRAMEBUFFER, Some(fb));
            g.c().bind_framebuffer(G::DRAW_FRAMEBUFFER, None);
            g.c()
                .blit_framebuffer(0, 0, w, h, 0, 0, w, h, G::COLOR_BUFFER_BIT, G::NEAREST);
        }
        Ok(())
    }
}
