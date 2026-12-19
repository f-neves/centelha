//! A imagem do mapa (passo 1 e medida 1 da S4): subir, reduzir no navegador, mandar à textura do WebGL2 e
//! gravar em WebP.
//!
//! - A imagem entra pelo `createImageBitmap`, já reduzida para no máximo `MAX_SIDE` px no lado maior (a de 8.192
//!   px é reduzida, não recusada).
//! - Com a escala conhecida (dois pontos e a distância, ou o `pixels_per_grid` do UVTT), a densidade fica entre
//!   100 e 150 px por metro: acima de 150, a imagem é reduzida a 150.
//! - A textura: `texStorage2D` e um `texSubImage2D` por faixa de `STRIP` linhas, cada faixa numa volta do laço
//!   de eventos, para nenhuma tarefa passar de 200 ms.
//! - O WebP sai do `canvas.toBlob("image/webp", 0.85)`.

use std::cell::RefCell;
use std::rc::Rc;

pub(super) use crate::raster::{MAX_DENSITY, target_size};
use js_sys::Promise;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Blob, HtmlCanvasElement, ImageBitmap, ImageBitmapOptions, ResizeQuality,
    WebGl2RenderingContext as Gl, Window,
};

/// As linhas de cada faixa mandada à textura.
pub(super) const STRIP: u32 = 1024;

/// Os tempos de uma subida, em ms.
#[derive(Debug, Clone, Default)]
pub(super) struct Timing {
    /// Do arquivo ao `ImageBitmap` (decodificar e reduzir).
    pub(super) bitmap_ms: f64,
    /// A textura, todas as faixas.
    pub(super) texture_ms: f64,
    /// O total, do arquivo à textura pronta.
    pub(super) total_ms: f64,
    /// O lado original e o que ficou.
    pub(super) source: (u32, u32),
    /// O tamanho que ficou.
    pub(super) size: (u32, u32),
}

/// Espera uma volta do laço de eventos (um `setTimeout` de 0).
pub(super) async fn yield_now(win: &Window) {
    let promise = Promise::new(&mut |resolve, _| {
        let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, 0);
    });
    let _ = JsFuture::from(promise).await;
}

/// Do arquivo à textura: decodifica (já reduzido ao lado máximo e, com a escala dada, à densidade máxima) e
/// manda à textura de um WebGL2 próprio. Devolve os tempos e o bitmap.
pub(super) async fn pipeline(
    win: &Window,
    doc: &web_sys::Document,
    blob: &Blob,
    cm_per_px: Option<f64>,
) -> Result<(Timing, ImageBitmap), JsValue> {
    let now = || win.performance().map_or(0.0, |p| p.now());
    let t0 = now();
    let full = bitmap(win, blob, None).await?;
    let source = (full.width(), full.height());
    let size = target_size(source.0, source.1, cm_per_px);
    let bmp = if size == source {
        full
    } else {
        full.close();
        bitmap(win, blob, Some(size)).await?
    };
    let t1 = now();
    let canvas: HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    let gl: Gl = canvas
        .get_context("webgl2")?
        .ok_or("sem WebGL2")?
        .dyn_into()?;
    upload(win, &gl, &bmp).await?;
    let t2 = now();
    Ok((
        Timing {
            bitmap_ms: t1 - t0,
            texture_ms: t2 - t1,
            total_ms: t2 - t0,
            source,
            size,
        },
        bmp,
    ))
}

/// Decodifica o `blob`, reduzido a `size` se for menor que o original (o original vem num primeiro
/// `createImageBitmap`, sem redução, só para saber o tamanho).
pub(super) async fn bitmap(
    win: &Window,
    blob: &Blob,
    size: Option<(u32, u32)>,
) -> Result<ImageBitmap, JsValue> {
    let promise = match size {
        Some((w, h)) => {
            let opts = ImageBitmapOptions::new();
            opts.set_resize_width(w);
            opts.set_resize_height(h);
            opts.set_resize_quality(ResizeQuality::High);
            win.create_image_bitmap_with_blob_and_image_bitmap_options(blob, &opts)?
        }
        None => win.create_image_bitmap_with_blob(blob)?,
    };
    JsFuture::from(promise).await?.dyn_into()
}

/// Manda o bitmap à textura em faixas, uma por volta do laço. A textura é recriada a cada imagem.
pub(super) async fn upload(win: &Window, gl: &Gl, bmp: &ImageBitmap) -> Result<(), JsValue> {
    let tex = gl.create_texture().ok_or("sem textura")?;
    gl.bind_texture(Gl::TEXTURE_2D, Some(&tex));
    let (w, h) = (bmp.width() as i32, bmp.height() as i32);
    gl.tex_storage_2d(Gl::TEXTURE_2D, 1, Gl::RGBA8, w, h);
    // cada faixa sai de um bitmap recortado (o recorte não decodifica de novo)
    let mut y = 0;
    while y < h {
        let rows = (STRIP as i32).min(h - y);
        let part: ImageBitmap = JsFuture::from(
            win.create_image_bitmap_with_image_bitmap_and_a_sx_and_a_sy_and_a_sw_and_a_sh(
                bmp, 0, y, w, rows,
            )?,
        )
        .await?
        .dyn_into()?;
        gl.tex_sub_image_2d_with_u32_and_u32_and_image_bitmap(
            Gl::TEXTURE_2D,
            0,
            0,
            y,
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            &part,
        )?;
        part.close();
        y += rows;
        yield_now(win).await;
    }
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, Gl::LINEAR as i32);
    // a leitura de um pixel força o envio a terminar antes de medir
    let fb = gl.create_framebuffer();
    gl.bind_framebuffer(Gl::FRAMEBUFFER, fb.as_ref());
    gl.framebuffer_texture_2d(
        Gl::FRAMEBUFFER,
        Gl::COLOR_ATTACHMENT0,
        Gl::TEXTURE_2D,
        Some(&tex),
        0,
    );
    let mut px = [0u8; 4];
    let _ =
        gl.read_pixels_with_opt_u8_array(0, 0, 1, 1, Gl::RGBA, Gl::UNSIGNED_BYTE, Some(&mut px));
    gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
    gl.delete_framebuffer(fb.as_ref());
    gl.delete_texture(Some(&tex));
    Ok(())
}

/// O bitmap em WebP, pelo `toBlob` de um canvas do tamanho dele.
pub(super) async fn webp(doc: &web_sys::Document, bmp: &ImageBitmap) -> Result<Blob, JsValue> {
    let canvas: HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    canvas.set_width(bmp.width());
    canvas.set_height(bmp.height());
    let ctx: web_sys::CanvasRenderingContext2d =
        canvas.get_context("2d")?.ok_or("sem 2d")?.dyn_into()?;
    ctx.draw_image_with_image_bitmap(bmp, 0.0, 0.0)?;
    let out: Rc<RefCell<Option<Blob>>> = Rc::new(RefCell::new(None));
    let promise = Promise::new(&mut |resolve, reject| {
        let slot = out.clone();
        let cb = Closure::once_into_js(move |b: JsValue| match b.dyn_into::<Blob>() {
            Ok(b) => {
                *slot.borrow_mut() = Some(b);
                let _ = resolve.call0(&JsValue::NULL);
            }
            Err(_) => {
                let _ = reject.call0(&JsValue::NULL);
            }
        });
        let _ = canvas.to_blob_with_type_and_encoder_options(
            cb.unchecked_ref(),
            "image/webp",
            &JsValue::from_f64(0.85),
        );
    });
    JsFuture::from(promise).await?;
    out.borrow_mut().take().ok_or_else(|| "sem WebP".into())
}
