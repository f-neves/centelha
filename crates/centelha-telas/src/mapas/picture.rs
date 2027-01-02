//! A imagem de fundo no navegador: o arquivo escolhido vira webp, e os bytes do banco viram o que o canvas pinta.
//!
//! O navegador redesenha a imagem num canvas antes do envio. Só os pontos passam: o lugar da foto, o aparelho e o nome do arquivo
//! ficam no computador.

use centelha_mapas::guide::SIDE_MAX;
use centelha_supabase::GUIDE_BYTES_MAX;
use js_sys::{Promise, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    Blob, BlobPropertyBag, CanvasRenderingContext2d, Document, File, HtmlCanvasElement,
    HtmlImageElement, ImageBitmap, Url, Window,
};

use super::guide::{NO_WEBP, STILL_BIG, UNREAD, reductions, refuse_file};

const WEBP: &str = "image/webp";

/// A imagem pronta para enviar, e a mesma para pintar.
pub(super) struct Ready {
    pub(super) bytes: Vec<u8>,
    pub(super) bitmap: ImageBitmap,
}

async fn bytes_of(blob: &Blob) -> Option<Vec<u8>> {
    let buffer = JsFuture::from(blob.array_buffer()).await.ok()?;
    Some(Uint8Array::new(&buffer).to_vec())
}

async fn bitmap_of(window: &Window, blob: &Blob) -> Option<ImageBitmap> {
    let made = window.create_image_bitmap_with_blob(blob).ok()?;
    JsFuture::from(made).await.ok()?.dyn_into().ok()
}

/// A imagem que veio do banco. A que passa do maior lado não serve: outro programa a pôs lá.
pub(super) async fn open(window: &Window, bytes: &[u8]) -> Option<ImageBitmap> {
    let options = BlobPropertyBag::new();
    options.set_type(WEBP);
    let parts = js_sys::Array::of1(&Uint8Array::from(bytes));
    let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &options).ok()?;
    let bitmap = bitmap_of(window, &blob).await?;
    (bitmap.width().max(bitmap.height()) <= SIDE_MAX).then_some(bitmap)
}

/// O canvas em webp. O navegador que não sabe devolve outro tipo, calado.
async fn webp(canvas: &HtmlCanvasElement, quality: f64) -> Option<Blob> {
    let made = Promise::new(&mut |done, fail| {
        let asked = canvas.to_blob_with_type_and_encoder_options(&done, WEBP, &quality.into());
        if asked.is_err() {
            let _ = fail.call0(&JsValue::NULL);
        }
    });
    let blob: Blob = JsFuture::from(made).await.ok()?.dyn_into().ok()?;
    (blob.type_() == WEBP).then_some(blob)
}

/// Lê o arquivo escolhido, e o reduz até caber no balde.
pub(super) async fn prepare(
    window: &Window,
    doc: &Document,
    file: &File,
) -> Result<Ready, &'static str> {
    if let Some(why) = refuse_file(&file.type_(), file.size()) {
        return Err(why);
    }
    let image = HtmlImageElement::new().map_err(|_| UNREAD)?;
    let url = Url::create_object_url_with_blob(file).map_err(|_| UNREAD)?;
    let ready = async {
        image.set_src(&url);
        JsFuture::from(image.decode()).await.map_err(|_| UNREAD)?;
        reduce(window, doc, &image).await
    }
    .await;
    let _ = Url::revoke_object_url(&url);
    ready
}

async fn reduce(
    window: &Window,
    doc: &Document,
    image: &HtmlImageElement,
) -> Result<Ready, &'static str> {
    let tries = reductions((image.natural_width(), image.natural_height()));
    if tries.is_empty() {
        return Err("A imagem é grande demais: o máximo é 16.384 pontos de lado.");
    }
    let canvas = doc.create_element("canvas").map_err(|_| UNREAD)?;
    let canvas: HtmlCanvasElement = canvas.dyn_into().map_err(|_| UNREAD)?;
    for ((w, h), quality) in tries {
        // mudar o tamanho limpa o canvas
        canvas.set_width(w);
        canvas.set_height(h);
        let ctx = canvas.get_context("2d").ok().flatten().ok_or(UNREAD)?;
        let ctx: CanvasRenderingContext2d = ctx.dyn_into().map_err(|_| UNREAD)?;
        ctx.draw_image_with_html_image_element_and_dw_and_dh(
            image,
            0.0,
            0.0,
            f64::from(w),
            f64::from(h),
        )
        .map_err(|_| UNREAD)?;
        let blob = webp(&canvas, quality).await.ok_or(NO_WEBP)?;
        let bytes = bytes_of(&blob).await.ok_or(UNREAD)?;
        if bytes.len() <= GUIDE_BYTES_MAX {
            let bitmap = bitmap_of(window, &blob).await.ok_or(UNREAD)?;
            return Ok(Ready { bytes, bitmap });
        }
    }
    Err(STILL_BIG)
}
