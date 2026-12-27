//! A ficha salva (`personagem/`, tarefa 071, F4a): a ficha vem do banco pelo pacote da conta, e a ilha só a mostra.
//!
//! A ponte entre os dois pacotes é o DOM, sem código em comum: a tela da conta (`centelha_telas::personagem`)
//! grava a ficha em `<script type="application/json" id="ficha-salva">` (pelo `textContent`) e dispara
//! `centelha:ficha-salva` na janela. A ilha pode hidratar antes ou depois disso: lê o elemento se ele já existe e,
//! se não, espera o evento. Com `data-ficha="salva"` na página, a ilha não lê nem grava o `localStorage` da
//! `ficha/` nem o `#p=` do endereço. Numa ficha de mesa, o elemento traz também `data-orcamento`, o XP que o mestre
//! definiu: ele entra no lugar do orçamento da ficha e o campo do XP fica travado (`budgetValor` e `budgetLocked`).
//!
//! Só ler é a chave `Editor::read_only`, o `opts.readOnly` do `montarFicha` do site atual, ponto a ponto: o que lá
//! não se escreve aqui não se escreve, e o que lá se desliga aqui se desliga (a tabela está no relatório da tarefa
//! 071). A F4b desliga a chave para quem pode editar: a tela da conta põe `data-editar` no elemento, e cada
//! salvar da ilha (o `opts.salvar` do `montarFicha`) sai como o evento [`CHANGED`], com a ficha para gravar e o
//! resumo do banco (`resumoParaBanco(resumoFicha(S))`) já calculados aqui, onde estão as regras. A tela da conta
//! espera os 900 ms do site atual e grava.

use std::cell::RefCell;
use std::rc::Rc;

use centelha_engine::sheet::{
    MasterLimits, SheetTables, db_summary, lit_sheet, sheet_summary_read,
};
use leptos::serde_json::{self, Value, json};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{CustomEvent, CustomEventInit, Document, Element, Event, HtmlElement};

/// O elemento com a ficha salva.
pub(super) const DATA_ID: &str = "ficha-salva";
/// O evento que avisa que a ficha chegou.
pub(super) const EVENT: &str = "centelha:ficha-salva";
/// O atributo do elemento com o XP que o mestre definiu (`budgetValor`): presente, a ficha é de mesa e o XP não se
/// escolhe (`budgetLocked`).
const BUDGET: &str = "data-orcamento";
/// O atributo do elemento que diz que quem abriu pode editar a ficha (`canEdit` do site atual).
const EDIT: &str = "data-editar";
/// O atributo do elemento com os limites que o Mestre pôs na criação (o JSON de `mesas.limites_criacao`).
const LIMITS: &str = "data-limites";
/// O evento com a ficha mudada: o `detail` é o texto JSON `{ ficha, resumo }`.
pub(super) const CHANGED: &str = "centelha:ficha-mudou";
/// A marca da página da ficha salva.
const MARK: &str = "[data-ficha=\"salva\"]";

/// A página é a da ficha salva?
pub(super) fn is_saved(doc: &Document) -> bool {
    doc.query_selector(MARK).ok().flatten().is_some()
}

/// O que o elemento da ficha diz.
enum Read {
    /// O elemento ainda não existe: a ficha não chegou.
    Absent,
    /// A ficha chegou: `None` é a ficha em branco.
    Present(Option<Value>),
}

/// A ficha do elemento, se ele já existe.
fn read(doc: &Document) -> Read {
    match doc
        .get_element_by_id(DATA_ID)
        .and_then(|e| e.text_content())
    {
        Some(text) => Read::Present(
            serde_json::from_str::<Value>(&text)
                .ok()
                .filter(Value::is_object),
        ),
        None => Read::Absent,
    }
}

/// Quem abriu pode editar a ficha?
pub(super) fn editable(doc: &Document) -> bool {
    doc.get_element_by_id(DATA_ID)
        .is_some_and(|e| e.has_attribute(EDIT))
}

/// `resumoParaBanco(resumoFicha(S))`: os números que os colegas de mesa veem (`personagens.resumo`).
pub(super) fn db_summary_json(t: &SheetTables, saved: &Value) -> Value {
    let n = |x: f64| serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number);
    let b = db_summary(&sheet_summary_read(t, &lit_sheet(t, saved)));
    json!({
        "pv": n(b.hp), "energia": n(b.energy), "mana": n(b.mana), "arma": b.weapon,
        "ataque": b.attack, "dano": b.damage, "defesa": n(b.dodge), "defBloqueio": n(b.block),
        "defesaSocial": n(b.social_defense), "defesaMental": n(b.mental_defense),
        "soak": { "impacto": n(b.soak.impact), "corte": n(b.soak.cut), "perfuracao": n(b.soak.pierce) },
        "resistPerf": n(b.pierce_level), "iniciativa": b.initiative,
    })
}

/// Entrega a ficha mudada ao pacote da conta: o evento [`CHANGED`] na janela, com `{ ficha, resumo }` no
/// `detail` (os números como o `JSON.stringify` os escreve).
pub(super) fn changed(t: &SheetTables, saved: &Value) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let body = json!({ "ficha": saved, "resumo": db_summary_json(t, saved) });
    let init = CustomEventInit::new();
    init.set_detail(&super::js_stringify(&body, false).into());
    if let Ok(ev) = CustomEvent::new_with_event_init_dict(CHANGED, &init) {
        let _ = window.dispatch_event(&ev);
    }
}

/// O XP da mesa, se o elemento o traz.
pub(super) fn budget(doc: &Document) -> Option<i64> {
    doc.get_element_by_id(DATA_ID)?
        .get_attribute(BUDGET)?
        .parse()
        .ok()
}

/// Os limites do Mestre, se o elemento os traz.
pub(super) fn limits(doc: &Document) -> MasterLimits {
    doc.get_element_by_id(DATA_ID)
        .and_then(|e| e.get_attribute(LIMITS))
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map_or_else(MasterLimits::default, |v| MasterLimits::from_json(&v))
}

/// Chama `f` com a ficha: já, se o elemento existe; senão, no primeiro `centelha:ficha-salva`.
pub(super) fn when_ready(doc: &Document, f: impl FnOnce(&Document, Option<Value>) + 'static) {
    if let Read::Present(sheet) = read(doc) {
        f(doc, sheet);
        return;
    }
    let Some(window) = web_sys::window() else {
        return;
    };
    let pending = Rc::new(RefCell::new(Some(f)));
    let document = doc.clone();
    let listener = Closure::<dyn FnMut(Event)>::new(move |_| {
        let Read::Present(sheet) = read(&document) else {
            return;
        };
        if let Some(f) = pending.borrow_mut().take() {
            f(&document, sheet);
        }
    });
    let _ = window.add_event_listener_with_callback(EVENT, listener.as_ref().unchecked_ref());
    listener.forget();
}

fn hide(el: &Element) {
    if let Some(h) = el.dyn_ref::<HtmlElement>() {
        let _ = h.style().set_property("display", "none");
    }
}

/// O fim do `init` do `montarFicha` com `readOnly`: Importar, Resetar e o campo do arquivo somem. (Os botões de
/// rolar do Atributo, que o site atual também esconde, saíram da ficha a pedido do autor, 15/12/2026.)
pub(super) fn hide_editing(doc: &Document) {
    for id in ["f-import", "f-reset", "f-file"] {
        if let Some(e) = doc.get_element_by_id(id) {
            hide(&e);
        }
    }
}
