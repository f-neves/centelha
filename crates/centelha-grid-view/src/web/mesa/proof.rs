//! Os combates de teste (`?fixture=passo-NN`), com o servidor de mentira no navegador, sem rede. Só o pacote de prova
//! compila este arquivo.

use std::rc::Rc;

use centelha_grid::clock::Mode;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Document, Response, UrlSearchParams, Window};

use super::{mode_note, notice, open, page_arts};
use crate::mesa::{FakeServer, Table, fixture_name, is_uuid};

/// O aviso do combate de teste.
const TEST_NOTE: &str = "Versão de teste. O combate é um dos combates de teste e roda só neste navegador: nada vai para a mesa.";

/// Abre o combate de teste que o endereço pede (`base`, o caminho base do site). Diz se o endereço pedia um: sem o
/// `?fixture=`, a página segue para o combate de verdade.
pub async fn opened(base: &str) -> bool {
    let Some(win) = web_sys::window() else {
        return false;
    };
    let Some(doc) = win.document() else {
        return false;
    };
    let q = UrlSearchParams::new_with_str(&win.location().search().unwrap_or_default()).ok();
    let get = |k: &str| q.as_ref().and_then(|q| q.get(k)).unwrap_or_default();
    let (id, fixture) = (get("id"), get("fixture"));
    if fixture.is_empty() {
        return false;
    }
    if let Err(why) = start(&win, &doc, base, &id, &fixture).await {
        notice(&doc, &why);
    }
    true
}

async fn start(
    win: &Window,
    doc: &Document,
    base: &str,
    id: &str,
    fixture: &str,
) -> Result<(), String> {
    if !is_uuid(id) {
        return Err("Combate não informado.".to_owned());
    }
    if !fixture_name(fixture) {
        return Err("Este combate de teste não existe. Use &fixture=passo-00 (ou outro passo do cenário de teste) no endereço.".to_owned());
    }
    let failed = |e: String| format!("O combate de teste não abriu: {e}");
    let text = |name: String| async move {
        fetch_text(win, &format!("{base}mesa/combate/fixtures/{name}.json"))
            .await
            .map_err(|e| e.as_string().unwrap_or_default())
    };
    let map = text("mapa".to_owned()).await.map_err(failed)?;
    let log = text(fixture.to_owned()).await.map_err(failed)?;
    let table = Table::open(&map, Mode::Pgr, &log).map_err(failed)?;
    let fake = FakeServer::new(&map, Mode::Pgr, &log).map_err(failed)?;
    mode_note(doc, TEST_NOTE);
    open(win, doc, table, Rc::new(fake), page_arts(doc), None);
    Ok(())
}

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
