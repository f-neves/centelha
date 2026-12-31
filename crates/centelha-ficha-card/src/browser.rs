//! A ligação ao navegador: busca `dados/ficha-card.json` uma vez, monta o card e abre o modal que o gerador
//! deixou na página (`#fr-modal`, com o corpo em `#fr-body`), como o `abrirFichaResumo` do site atual.
//!
//! Diferença de propósito: no site atual, sem o dicionário o card saía com os ids. Aqui o mesmo arquivo traz
//! as tabelas do motor, sem as quais não há número nenhum; se ele não chega, a função devolve o erro e quem
//! chamou mostra a mensagem (nunca um clique morto).

use std::cell::RefCell;
use std::rc::Rc;

use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

use crate::{CardData, DATA_FILE, Opts, card_html, group_summaries};

thread_local! {
    /// O arquivo de dados já lido (uma busca por visita, como o `carregarNomes`).
    static DATA: RefCell<Option<Rc<CardData>>> = const { RefCell::new(None) };
}

fn fail(text: &str) -> JsValue {
    JsValue::from_str(text)
}

async fn data(base: &str) -> Result<Rc<CardData>, JsValue> {
    if let Some(d) = DATA.with(|d| d.borrow().clone()) {
        return Ok(d);
    }
    let window = web_sys::window().ok_or_else(|| fail("sem janela"))?;
    let url = format!("{base}{DATA_FILE}");
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str(&url))
        .await
        .map_err(|_| fail("os dados da ficha resumida não chegaram"))?
        .dyn_into()?;
    if !response.ok() {
        return Err(fail(&format!(
            "os dados da ficha resumida não chegaram ({})",
            response.status()
        )));
    }
    let text = JsFuture::from(response.text()?)
        .await?
        .as_string()
        .unwrap_or_default();
    let parsed = Rc::new(CardData::parse(&text).map_err(|e| fail(&e))?);
    DATA.with(|d| *d.borrow_mut() = Some(Rc::clone(&parsed)));
    Ok(parsed)
}

/// Lê as opções: `{"nome", "mesa", "retrato", "pos"}` (as que faltam ficam de fora).
fn opts(json: &str) -> Opts {
    let v: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let text = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
    Opts {
        retrato: text("retrato"),
        mesa: text("mesa"),
        nome: text("nome"),
        pos: v.get("pos").cloned(),
    }
}

/// O card em HTML, com todo texto escapado, para a página que o mostra na caixa dela (o combate da mesa). Os argumentos são
/// os do [`ficha_card_abrir`].
///
/// # Errors
/// O texto do problema, sem ponto final, quando os dados não chegam.
#[wasm_bindgen]
pub async fn ficha_card_html(
    base: String,
    ficha: String,
    opcoes: String,
) -> Result<String, JsValue> {
    let data = data(&base).await?;
    // o banco guarda a ficha vazia como nada, e ela abre vazia
    let sheet: Value =
        serde_json::from_str(&ficha).unwrap_or_else(|_| Value::Object(Default::default()));
    Ok(card_html(
        &data.tables,
        data.names.as_ref(),
        &sheet,
        &opts(&opcoes),
    ))
}

/// Abre a ficha resumida. `base`: o caminho base do site (com a barra final); `ficha`: a ficha crua em JSON
/// (`personagens.ficha`); `opcoes`: o nome, a mesa, o retrato assinado e o enquadramento, em JSON.
///
/// # Errors
/// O texto do problema, quando os dados não chegam ou a página não tem o modal.
#[wasm_bindgen]
pub async fn ficha_card_abrir(base: String, ficha: String, opcoes: String) -> Result<(), JsValue> {
    let html = ficha_card_html(base, ficha, opcoes).await?;
    let document = web_sys::window()
        .and_then(|w| w.document())
        .ok_or_else(|| fail("sem documento"))?;
    let (Some(modal), Some(body)) = (
        document.get_element_by_id("fr-modal"),
        document.get_element_by_id("fr-body"),
    ) else {
        return Err(fail("a página não tem o modal da ficha resumida"));
    };
    body.set_inner_html(&html);
    modal.remove_attribute("hidden")?;
    if let Some(b) = document.body() {
        b.style().set_property("overflow", "hidden")?;
    }
    if let Some(x) = modal
        .query_selector(".fr-x")?
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
    {
        x.focus()?;
    }
    Ok(())
}

/// Os resumos das fichas do Grupo da mesa. `fichas`: `{id: ficha}` em JSON; volta `{id: {"grupo", "banco"}}` em
/// JSON ([`crate::group`]).
///
/// # Errors
/// O texto do problema, quando os dados não chegam.
#[wasm_bindgen]
pub async fn ficha_card_resumos(base: String, fichas: String) -> Result<String, JsValue> {
    let data = data(&base).await?;
    let sheets: Value = serde_json::from_str(&fichas).unwrap_or(Value::Null);
    Ok(group_summaries(&data.tables, &sheets).to_string())
}
