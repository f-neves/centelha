//! O bestiário magro da aba Criaturas da mesa: `dados/mesa-bestiario.json`.
//!
//! O site atual importa o `monsters-mesa.json` inteiro no pacote da página (`mesa-bestiario.ts`). Aqui a conta busca
//! um arquivo só com o que a aba lê, tirado do mesmo `monsters.json` do bestiário: o nome, a categoria, a Ameaça, a
//! Centelha, o tamanho, as imagens, as formas e, do combate, a Vida, as Defesas, a absorção, o nível de perfuração, o
//! primeiro ao último ataque (nome, pool, dano, velocidade), os elementos e o conjunto com o equipamento (D-206).
//! Cada campo sai como está no `monsters-mesa.json` do site atual (o teste confere), com uma conta já feita: os pools
//! do conjunto vestido (`vestida.pools`, um por ataque, com a Penalidade tirada como o `poolComPenalidade`), para a
//! conta não precisar do motor.

use std::path::Path;

use centelha_engine::bestiary_card::pool_with_penalty;
use centelha_engine::bestiary_source::js_compact;
use leptos::serde_json::{self, Map, Value};

use super::{SiteError, io_error};

/// O arquivo, dentro do site.
pub const TABLE_BESTIARY_FILE: &str = "dados/mesa-bestiario.json";

/// Os campos da criatura que a aba lê, na ordem do `monsters.json`.
pub const CREATURE_KEYS: [&str; 9] = [
    "id",
    "nome",
    "nomeIngles",
    "categoria",
    "ameaca",
    "centelha",
    "tamanho",
    "imagens",
    "formaPrincipal",
];

/// Os campos do combate.
pub const COMBAT_KEYS: [&str; 7] = [
    "pv",
    "defesa",
    "absorcao",
    "resistenciaPerfuracao",
    "fraquezas",
    "resistencias",
    "imunidades",
];

/// Os campos de cada ataque.
pub const ATTACK_KEYS: [&str; 4] = ["nome", "pool", "dano", "speed"];

/// Os campos do conjunto com o equipamento.
pub const WORN_KEYS: [&str; 4] = ["defesa", "absorcao", "nivel", "penalidade"];

fn pick(from: &Value, keys: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    if let Some(o) = from.as_object() {
        for k in keys {
            if let Some(v) = o.get(*k) {
                out.insert((*k).to_owned(), v.clone());
            }
        }
    }
    out
}

fn combat(c: &Value) -> Value {
    let mut out = pick(c, &COMBAT_KEYS);
    let attacks: Vec<Value> = c
        .get("ataques")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|a| Value::Object(pick(a, &ATTACK_KEYS)))
        .collect();
    if let Some(worn) = c.get("vestida").filter(|v| v.is_object()) {
        let mut w = pick(worn, &WORN_KEYS);
        let penalty = worn
            .get("penalidade")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        let pools = attacks
            .iter()
            .map(|a| {
                let pool = a.get("pool").and_then(Value::as_str).unwrap_or_default();
                Value::String(pool_with_penalty(pool, penalty))
            })
            .collect();
        w.insert("pools".to_owned(), Value::Array(pools));
        out.insert("vestida".to_owned(), Value::Object(w));
    }
    if c.get("ataques").is_some() {
        out.insert("ataques".to_owned(), Value::Array(attacks));
    }
    Value::Object(out)
}

/// Uma criatura (ou a criatura de uma forma) no bestiário magro.
pub fn slim(m: &Value) -> Value {
    let mut out = pick(m, &CREATURE_KEYS);
    out.insert(
        "combate".to_owned(),
        combat(m.get("combate").unwrap_or(&Value::Null)),
    );
    if let Some(forms) = m.get("formas").and_then(Value::as_array) {
        let forms = forms
            .iter()
            .map(|f| {
                let mut o = pick(f, &["id", "nome"]);
                if let Some(c) = f.get("criatura") {
                    o.insert("criatura".to_owned(), slim(c));
                }
                Value::Object(o)
            })
            .collect();
        out.insert("formas".to_owned(), Value::Array(forms));
    }
    Value::Object(out)
}

/// O texto do arquivo: a lista magra, na ordem do `monsters.json`.
pub fn table_bestiary_json(content_dir: &Path) -> Result<String, SiteError> {
    let path = content_dir.join("data").join("monsters.json");
    let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
    let monsters: Value = serde_json::from_str(&text).map_err(|e| {
        SiteError::Data(centelha_data::DataError::Json {
            file: Some("monsters.json".to_owned()),
            path: String::new(),
            reason: e.to_string(),
        })
    })?;
    let list = monsters.as_array().map_or(&[][..], Vec::as_slice);
    Ok(js_compact(&Value::Array(list.iter().map(slim).collect())))
}

/// Grava `<out_dir>/dados/mesa-bestiario.json` e devolve o tamanho em bytes.
pub fn write_table_bestiary(content_dir: &Path, out_dir: &Path) -> Result<usize, SiteError> {
    let path = out_dir.join(TABLE_BESTIARY_FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let body = table_bestiary_json(content_dir)?;
    std::fs::write(&path, &body).map_err(io_error(&path))?;
    Ok(body.len())
}
