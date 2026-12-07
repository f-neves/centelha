//! Sonda do editor do bestiário (tarefa 072, só no ramo descartável, sem tela).
//!
//! Liga o que o editor precisa do motor, com exportações `wasm-bindgen` para o ligador não
//! descartar nada: o contrato da fonte (`bestiary_source`, com `zod_like`, `bestiary_powers` e
//! `js_regex`), o editor (`bestiary_editor`: a prévia dos valores, a rolagem do ataque, as faltas
//! do rascunho, os marcadores, a criatura nova e o JSON) e o card com as tabelas que ele lê.

use std::cell::RefCell;

use centelha_engine::bestiary_card::{CardTables, bestiary_card};
use centelha_engine::bestiary_editor as editor;
use centelha_engine::bestiary_source::{SourceCatalogs, SourceContract};
use centelha_engine::creature::Tables;
use leptos::serde_json::{self, Value};
use wasm_bindgen::prelude::*;

/// As tabelas e o contrato, montados uma vez com os catálogos.
struct State {
    tables: CardTables,
    contract: SourceContract,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn json(text: &str, what: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("{what}: {e}"))
}

/// Carrega os catálogos (o texto de cada arquivo de `content/data/`).
#[wasm_bindgen]
#[allow(clippy::too_many_arguments, reason = "a sonda recebe os nove arquivos")]
pub fn editor_load(
    rules: &str,
    weapons: &str,
    armors: &str,
    shields: &str,
    skills: &str,
    techniques: &str,
    arts: &str,
    effects: &str,
    element_vocab: &str,
) -> Result<(), String> {
    let e = |e: centelha_data::DataError| e.to_string();
    let creature = Tables::new(
        centelha_data::parse_rules(rules).map_err(e)?,
        centelha_data::parse_weapons(weapons).map_err(e)?,
        centelha_data::parse_armors(armors).map_err(e)?,
        centelha_data::parse_shields(shields).map_err(e)?,
    );
    let tables = CardTables::new(
        creature,
        json(weapons, "armas")?,
        json(rules, "regras")?,
        &json(skills, "habilidades")?,
        &centelha_data::parse_techniques(techniques).map_err(e)?,
        &centelha_data::parse_arts(arts).map_err(e)?,
    )
    .map_err(|e| format!("{e:?}"))?;
    let contract = SourceContract::new(&SourceCatalogs::from_json(arts, effects, element_vocab)?);
    STATE.with(|s| *s.borrow_mut() = Some(State { tables, contract }));
    Ok(())
}

fn with_state<T>(f: impl FnOnce(&State) -> Result<T, String>) -> Result<T, String> {
    STATE.with(|s| {
        let s = s.borrow();
        f(s.as_ref().ok_or("catálogos não carregados")?)
    })
}

/// `Nova criatura`: o rascunho em JSON.
#[wasm_bindgen]
pub fn editor_new() -> String {
    editor::to_json(&editor::new_creature())
}

/// Os textos que faltam ao rascunho (`faltasDoRascunho`), em JSON.
#[wasm_bindgen]
pub fn editor_gaps(source: &str) -> Result<String, String> {
    let v = json(source, "fonte")?;
    Ok(serde_json::to_string(&editor::draft_gaps(&v)).unwrap_or_default())
}

/// O rascunho com marcadores no lugar dos textos que faltam, em JSON.
#[wasm_bindgen]
pub fn editor_placeholders(source: &str) -> Result<String, String> {
    Ok(editor::to_json(&editor::draft_with_placeholders(&json(
        source, "fonte",
    )?)))
}

/// Confere a fonte contra o contrato (`draft`: o rascunho incompleto também vale). Devolve o JSON
/// da fonte lida ou o texto dos problemas.
#[wasm_bindgen]
pub fn editor_validate(source: &str, draft: bool) -> Result<String, String> {
    let v = json(source, "fonte")?;
    with_state(|s| {
        let out = if draft {
            s.contract.validate_draft(&v)
        } else {
            s.contract.validate_source(&v)
        };
        out.map(|ok| editor::to_json(&ok)).map_err(|issues| {
            issues
                .iter()
                .map(|i| format!("{}: {}", i.path_text(), i.message))
                .collect::<Vec<_>>()
                .join("\n")
        })
    })
}

/// A prévia dos valores calculados (`derivados`), em JSON.
#[wasm_bindgen]
pub fn editor_preview(source: &str) -> Result<String, String> {
    let v = json(source, "fonte")?;
    with_state(|s| {
        editor::derived_preview(&s.tables, &v)
            .map(|d| editor::to_json(&d))
            .map_err(|e| format!("{e:?}"))
    })
}

/// O pool e o dano do ataque (`rolagemAtaque`).
#[wasm_bindgen]
pub fn editor_attack(source: &str, name: &str) -> Result<String, String> {
    let v = json(source, "fonte")?;
    with_state(|s| {
        editor::attack_roll(&s.tables, &v, name)
            .map(|a| format!("{} / {}", a.pool, a.damage))
            .map_err(|e| format!("{e:?}"))
    })
}

/// O card da criatura (`bestiary_card`), em JSON.
#[wasm_bindgen]
pub fn editor_card(source: &str) -> Result<String, String> {
    let v = json(source, "fonte")?;
    with_state(|s| {
        bestiary_card(&s.tables, &v)
            .map(|c| editor::to_json(&c))
            .map_err(|e| format!("{e:?}"))
    })
}

/// O JSON para copiar e exportar, depois do contrato.
#[wasm_bindgen]
pub fn editor_export(source: &str) -> Result<String, String> {
    let v = json(source, "fonte")?;
    with_state(|s| {
        s.contract.to_json(&v).map_err(|issues| {
            issues
                .iter()
                .map(|i| i.message.clone())
                .collect::<Vec<_>>()
                .join("\n")
        })
    })
}
