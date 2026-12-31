//! A caixa com o cartão de uma peça (ADR 0022), a mesma nas duas telas do combate. O desenho vem do pacote do cartão, que o
//! módulo da página carrega no primeiro clique; o combate segue por baixo.

use js_sys::{Array, Function, JSON, Object, Promise, Reflect};
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{Document, HtmlDialogElement};

use super::{by_id, listen};
use crate::card::Sheet;
use crate::ids::card as ids;

/// O pacote do cartão que não carregou.
const NO_PACKAGE: &str = "a página não carregou o desenho dele";

#[derive(Default)]
pub(super) struct CardBox {
    /// Quantas vezes a caixa abriu ou fechou: a resposta de uma abertura velha não entra na de agora.
    turn: u32,
}

fn document() -> Option<Document> {
    web_sys::window()?.document()
}

fn dialog() -> Option<HtmlDialogElement> {
    by_id(&document()?, ids::BOX)?.dyn_into().ok()
}

fn put(id: &str, text: &str) {
    if let Some(e) = document().and_then(|d| by_id(&d, id)) {
        e.set_text_content(Some(text));
    }
}

/// Liga o fechar da caixa. `shut` roda depois que ela fecha, também pelo Esc.
pub(super) fn wire(doc: &Document, shut: fn()) {
    if let Some(b) = by_id(doc, ids::SHUT) {
        listen(b.as_ref(), "click", true, |_: web_sys::Event| {
            if let Some(d) = dialog() {
                d.close();
            }
        });
    }
    if let Some(d) = by_id(doc, ids::BOX) {
        listen(d.as_ref(), "close", true, move |_: web_sys::Event| shut());
    }
}

impl CardBox {
    /// Abre a caixa vazia, dizendo `said`. Devolve o número desta abertura.
    pub(super) fn open(&mut self, title: &str, said: &str) -> Option<u32> {
        let d = dialog()?;
        for (id, text) in [
            (ids::TITLE, title),
            (ids::SAID, said),
            (ids::NOTE, ""),
            (ids::PAGE, ""),
            (ids::BODY, ""),
        ] {
            put(id, text);
        }
        // o link da ficha de antes não fica
        if let Some(link) = document().and_then(|d| by_id(&d, ids::PAGE)) {
            let _ = link.remove_attribute("href");
        }
        if !d.open() {
            let _ = d.show_modal();
        }
        self.turn = self.turn.wrapping_add(1);
        Some(self.turn)
    }

    /// A resposta da abertura `turn` ainda serve?
    pub(super) fn waits(&self, turn: u32) -> bool {
        turn == self.turn
    }

    /// O cartão chegou, ou a frase de por que não.
    pub(super) fn came(&self, got: Result<String, String>) {
        let said = got.map(|html| {
            if let Some(e) = document().and_then(|d| by_id(&d, ids::BODY)) {
                e.set_inner_html(&html);
            }
        });
        put(ids::SAID, &said.err().unwrap_or_default());
    }

    /// A caixa fechou. Diz se fechou mesmo: o aviso vem depois, e ela pode já ter aberto de novo.
    pub(super) fn shut(&mut self) -> bool {
        if dialog().is_some_and(|d| d.open()) {
            return false;
        }
        self.turn = self.turn.wrapping_add(1);
        put(ids::BODY, "");
        true
    }
}

/// O que se diz em cima do cartão, e o link da página inteira. `page` recebe o caminho do site.
pub(super) fn about(note: &str, page: impl Fn(&str) -> (&'static str, String)) {
    put(ids::NOTE, note);
    if let Some(link) = document().and_then(|d| by_id(&d, ids::PAGE)) {
        let base = link.get_attribute("data-base").unwrap_or_default();
        let (text, to) = page(&base);
        link.set_text_content(Some(text));
        let _ = link.set_attribute("href", &to);
    }
}

/// Pede o cartão `kind` à página: o HTML, já com todo texto escapado por quem o desenha.
fn drawn(kind: &str, args: &Array) -> Option<Promise> {
    let win = web_sys::window()?;
    let loader = Reflect::get(&win, &ids::LOADER.into()).ok()?;
    let f: Function = Reflect::get(&loader, &kind.into()).ok()?.dyn_into().ok()?;
    Reflect::apply(&f, &loader, args).ok()?.dyn_into().ok()
}

/// Desenha o cartão `kind` e o entrega a `then`: o HTML, ou por que não veio, sem ponto final.
pub(super) fn draw(
    kind: &'static str,
    args: &Array,
    then: impl FnOnce(Result<String, String>) + 'static,
) {
    let made = drawn(kind, args);
    spawn_local(async move {
        let got = match made {
            Some(p) => JsFuture::from(p).await,
            None => Err(JsValue::NULL),
        };
        // o pacote recusa com uma frase; o que o navegador recusa vem com um erro dele, que não se mostra
        then(match got {
            Ok(html) => html.as_string().ok_or_else(|| NO_PACKAGE.to_owned()),
            Err(why) => Err(why.as_string().unwrap_or_else(|| NO_PACKAGE.to_owned())),
        });
    });
}

/// Desenha a ficha `sheet`.
pub(super) fn draw_sheet(sheet: Sheet, then: impl FnOnce(Result<String, String>) + 'static) {
    let options = Object::new();
    let set = |k: &str, v: JsValue| {
        let _ = Reflect::set(&options, &k.into(), &v);
    };
    set("nome", sheet.name.into());
    if let Some(url) = sheet.portrait {
        set("retrato", url.into());
    }
    if let Some(at) = sheet.framing.and_then(|f| JSON::parse(&f).ok()) {
        set("pos", at);
    }
    let options = JSON::stringify(&options).map_or(JsValue::NULL, Into::into);
    draw("ficha", &Array::of2(&sheet.raw.into(), &options), then);
}
