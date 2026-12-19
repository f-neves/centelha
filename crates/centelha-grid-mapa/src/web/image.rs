//! A imagem do mapa (passo 1 e medida 1 da S4): subir, reduzir no navegador, mandar à textura do WebGL2 e
//! gravar em WebP.
//!
//! - A imagem é decodificada e reduzida num worker, para no máximo `MAX_SIDE` px no lado maior (a de 8.192 px é
//!   reduzida, não recusada).
//! - Com a escala conhecida (dois pontos e a distância, ou o `pixels_per_grid` do UVTT), a densidade fica entre
//!   100 e 150 px por metro: acima de 150, a imagem é reduzida a 150.
//! - A textura: `texStorage2D` e um `texSubImage2D` por faixa de `STRIP` linhas, cada faixa numa volta do laço
//!   de eventos, para nenhuma tarefa passar de 200 ms.
//! - O WebP sai do `canvas.toBlob("image/webp", 0.85)`.

use std::cell::RefCell;
use std::rc::Rc;

pub(super) use crate::raster::{MAX_DENSITY, target_size};
use js_sys::Promise;
use js_sys::Reflect;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Blob, BlobPropertyBag, HtmlCanvasElement, ImageBitmap, MessageEvent, Url,
    WebGl2RenderingContext as Gl, Window, Worker,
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

/// O worker que decodifica e reduz. A primeira mensagem leva o `Blob` e volta com o tamanho original; a segunda
/// leva o tamanho final e volta com o bitmap (transferido). A redução é um `drawImage` num `OffscreenCanvas` com
/// `imageSmoothingQuality = "medium"`: no Chrome, o `createImageBitmap` com `resizeWidth` reduz na linha
/// principal (uma tarefa de 700 a 800 ms para 8.192 px), e o `"high"` do canvas também passa de 1 s. O bitmap
/// volta por `createImageBitmap(canvas)`: o do `transferToImageBitmap` fica na GPU do worker, e recortar as faixas
/// dele para a textura deu uma tarefa de 1,1 s.
const WORKER: &str = "let b;onmessage=async e=>{const m=e.data;try{if(m.blob){b=await createImageBitmap(m.blob);\
postMessage({w:b.width,h:b.height});return}let r=b;if(m.w!==b.width||m.h!==b.height){const c=new OffscreenCanvas(m.w,m.h);\
const x=c.getContext('2d');x.imageSmoothingQuality='medium';x.drawImage(b,0,0,m.w,m.h);b.close();\
r=await createImageBitmap(c)}b=null;postMessage({bmp:r},[r])}catch(err){postMessage({erro:String(err)})}};";

/// A próxima mensagem do worker (o `data`), ou o erro dele.
async fn next_message(worker: &Worker) -> Result<JsValue, JsValue> {
    let promise = Promise::new(&mut |resolve, reject| {
        let on_message = Closure::once_into_js(move |e: MessageEvent| {
            let _ = resolve.call1(&JsValue::NULL, &e.data());
        });
        let on_error = Closure::once_into_js(move |e: JsValue| {
            let _ = reject.call1(&JsValue::NULL, &e);
        });
        worker.set_onmessage(Some(on_message.unchecked_ref()));
        worker.set_onerror(Some(on_error.unchecked_ref()));
    });
    let data = JsFuture::from(promise).await?;
    let err = Reflect::get(&data, &JsValue::from_str("erro"))?;
    if err.is_undefined() {
        Ok(data)
    } else {
        Err(err)
    }
}

/// Decodifica o `blob` num worker e o reduz ao tamanho que `size` dá para o original. Devolve o tamanho original
/// e o bitmap.
pub(super) async fn decode(
    blob: &Blob,
    size: impl FnOnce(u32, u32) -> (u32, u32),
) -> Result<((u32, u32), ImageBitmap), JsValue> {
    let parts = js_sys::Array::of1(&JsValue::from_str(WORKER));
    let opts = BlobPropertyBag::new();
    opts.set_type("text/javascript");
    let script = Blob::new_with_str_sequence_and_options(&parts, &opts)?;
    let url = Url::create_object_url_with_blob(&script)?;
    let worker = Worker::new(&url)?;
    let _ = Url::revoke_object_url(&url);
    let result = async {
        let msg = js_sys::Object::new();
        Reflect::set(&msg, &JsValue::from_str("blob"), blob)?;
        worker.post_message(&msg)?;
        let dims = next_message(&worker).await?;
        let get = |k: &str| {
            Reflect::get(&dims, &JsValue::from_str(k))
                .ok()
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0) as u32
        };
        let source = (get("w"), get("h"));
        let (w, h) = size(source.0, source.1);
        let msg = js_sys::Object::new();
        Reflect::set(&msg, &JsValue::from_str("w"), &JsValue::from(w))?;
        Reflect::set(&msg, &JsValue::from_str("h"), &JsValue::from(h))?;
        worker.post_message(&msg)?;
        let out = next_message(&worker).await?;
        let bmp: ImageBitmap = Reflect::get(&out, &JsValue::from_str("bmp"))?.dyn_into()?;
        Ok::<_, JsValue>((source, bmp))
    }
    .await;
    worker.terminate();
    result
}

/// Do arquivo à textura: decodifica num worker (já reduzido ao lado máximo e, com a escala dada, à densidade
/// máxima) e manda à textura de um WebGL2 próprio. Devolve os tempos e o bitmap.
pub(super) async fn pipeline(
    win: &Window,
    doc: &web_sys::Document,
    blob: &Blob,
    cm_per_px: Option<f64>,
) -> Result<(Timing, ImageBitmap), JsValue> {
    let now = || win.performance().map_or(0.0, |p| p.now());
    let t0 = now();
    let (source, bmp) = decode(blob, |w, h| target_size(w, h, cm_per_px)).await?;
    let size = (bmp.width(), bmp.height());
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
