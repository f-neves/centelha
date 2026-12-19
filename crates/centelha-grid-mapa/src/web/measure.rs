//! As medidas da S4 no navegador: `window.centelhaMapa.medir()` e o botão Medir.

use js_sys::Math;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{Blob, CanvasRenderingContext2d, HtmlCanvasElement};

use super::{image, long_tasks};
use crate::bench;

/// Uma imagem de teste de `side` px: fundo em gradiente e 4.000 retângulos ao acaso (para a decodificação ter
/// o custo de uma imagem de verdade), em WebP.
async fn test_image(doc: &web_sys::Document, side: u32) -> Result<Blob, JsValue> {
    let canvas: HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    canvas.set_width(side);
    canvas.set_height(side);
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d")?.ok_or("sem 2d")?.dyn_into()?;
    let g = ctx.create_linear_gradient(0.0, 0.0, f64::from(side), f64::from(side));
    let _ = g.add_color_stop(0.0, "#3b5d3a");
    let _ = g.add_color_stop(1.0, "#8a7a5c");
    ctx.set_fill_style_canvas_gradient(&g);
    ctx.fill_rect(0.0, 0.0, f64::from(side), f64::from(side));
    let s = f64::from(side);
    for _ in 0..4000 {
        let c = format!(
            "rgb({},{},{})",
            (Math::random() * 255.0) as u8,
            (Math::random() * 255.0) as u8,
            (Math::random() * 255.0) as u8
        );
        ctx.set_fill_style_str(&c);
        ctx.fill_rect(
            Math::random() * s,
            Math::random() * s,
            Math::random() * s / 20.0,
            Math::random() * s / 20.0,
        );
    }
    let bmp: web_sys::ImageBitmap = wasm_bindgen_futures::JsFuture::from(
        web_sys::window()
            .ok_or("sem janela")?
            .create_image_bitmap_with_html_canvas_element(&canvas)?,
    )
    .await?
    .dyn_into()?;
    let blob = image::webp(doc, &bmp).await;
    bmp.close();
    canvas.set_width(1);
    canvas.set_height(1);
    blob
}

/// Medida 1: as duas imagens, do arquivo à textura, e as tarefas longas que caíram no meio.
async fn images() -> Value {
    let Some(win) = web_sys::window() else {
        return json!("sem janela");
    };
    let Some(doc) = win.document() else {
        return json!("sem documento");
    };
    let mut out = serde_json::Map::new();
    for side in [4096u32, 8192] {
        let blob = match test_image(&doc, side).await {
            Ok(b) => b,
            Err(e) => {
                out.insert(
                    format!("{side}px"),
                    json!(format!("a imagem de teste falhou: {e:?}")),
                );
                continue;
            }
        };
        // deixa as tarefas longas da geração passarem antes de contar
        image::yield_now(&win).await;
        image::yield_now(&win).await;
        let before = long_tasks().len();
        let r = image::pipeline(&win, &doc, &blob, None).await;
        image::yield_now(&win).await;
        let tasks: Vec<f64> = long_tasks().into_iter().skip(before).collect();
        let max = tasks.iter().copied().fold(0.0, f64::max);
        let v = match r {
            Ok((t, bmp)) => {
                bmp.close();
                json!({
                    "arquivo_b": blob.size(), "origem": [t.source.0, t.source.1], "ficou": [t.size.0, t.size.1],
                    "bitmap_ms": t.bitmap_ms, "textura_ms": t.texture_ms, "total_ms": t.total_ms,
                    "tarefas_longas_ms": tasks, "maior_tarefa_ms": max,
                })
            }
            Err(e) => json!(format!("falhou: {e:?}")),
        };
        out.insert(format!("{side}px"), v);
    }
    Value::Object(out)
}

/// O tamanho da memória do WebAssembly, em bytes (só cresce: o pico até aqui).
fn memory() -> f64 {
    let buffer = js_sys::Reflect::get(&wasm_bindgen::memory(), &JsValue::from_str("buffer"));
    buffer
        .and_then(|b| js_sys::Reflect::get(&b, &JsValue::from_str("byteLength")))
        .ok()
        .and_then(|n| n.as_f64())
        .unwrap_or(0.0)
}

/// Todas as medidas, em JSON.
pub(super) async fn run() -> String {
    let now = || {
        web_sys::window()
            .and_then(|w| w.performance())
            .map_or(0.0, |p| p.now())
    };
    let start = memory();
    let img = images().await;
    let brush = bench::brush(&now, 20);
    let before_maps = memory();
    let maps = bench::maps(&now);
    let after_maps = memory();
    let hashes = bench::hashes();
    json!({
        "navegador": web_sys::window().map(|w| w.navigator().user_agent().unwrap_or_default()),
        "imagem": img,
        "pincel": brush,
        "mapas": maps,
        "hashes": hashes,
        "memoria_wasm_b": { "inicio": start, "antes_dos_mapas": before_maps, "depois_dos_mapas": after_maps },
    })
    .to_string()
}
