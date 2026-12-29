//! O bestiário magro da aba Criaturas da mesa: `dados/mesa-bestiario.json`.
//!
//! O site atual importa o `monsters-mesa.json` inteiro no pacote da página (`mesa-bestiario.ts`). Aqui a conta busca
//! um arquivo só com o que a aba lê, tirado do mesmo `monsters.json` do bestiário: o nome, a categoria, a Ameaça, a
//! Centelha, o tamanho, as imagens, as formas e, do combate, a Vida, as Defesas, a absorção, o nível de perfuração, o
//! primeiro ao último ataque (nome, pool, dano, velocidade), os elementos e o conjunto com o equipamento (D-206).
//! Cada campo sai como está no `monsters-mesa.json` do site atual (o teste confere), com uma conta já feita: os pools
//! do conjunto vestido (`vestida.pools`, um por ataque, com a Penalidade tirada como o `poolComPenalidade`), para a
//! conta não precisar do motor. O `raio` da peça é o único campo que o site atual não tem, e as `imagens` são as da
//! galeria nova, pela mesma regra da página do bestiário (`creature_art`).

use std::path::Path;

use centelha_engine::bestiary_card::pool_with_penalty;
use centelha_engine::bestiary_source::js_compact;
use centelha_engine::body::creature_radius;
use leptos::serde_json::{self, Map, Value};

use super::creature_art::CreatureArt;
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

/// O raio da base da peça, que o `monsters-mesa.json` não tem: a prévia do pôr a peça o lê.
pub const RADIUS_KEY: &str = "raio";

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
pub fn slim(m: &Value, art: &CreatureArt) -> Value {
    let mut out = pick(m, &CREATURE_KEYS);
    // a criatura sem `imagens` no JSON pode ter galeria
    let images = art.paths(m);
    if !images.is_empty() {
        out.insert("imagens".to_owned(), Value::Array(images));
    }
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
                    o.insert("criatura".to_owned(), slim(c, art));
                }
                Value::Object(o)
            })
            .collect();
        out.insert("formas".to_owned(), Value::Array(forms));
    }
    Value::Object(out)
}

/// O raio da base da peça da criatura, em centímetros (a forma principal): o mesmo que o servidor dá a ela.
fn radius(m: &Value) -> Option<u32> {
    let width = m.get("corpo")?.get("largura")?.as_f64()?;
    creature_radius(width, m.get("enxame").is_some_and(|v| !v.is_null()))
}

/// As criaturas do `monsters.json`, na ordem dele.
pub(super) fn monsters(content_dir: &Path) -> Result<Vec<Value>, SiteError> {
    let path = content_dir.join("data").join("monsters.json");
    let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
    let monsters: Value = serde_json::from_str(&text).map_err(|e| {
        SiteError::Data(centelha_data::DataError::Json {
            file: Some("monsters.json".to_owned()),
            path: String::new(),
            reason: e.to_string(),
        })
    })?;
    Ok(match monsters {
        Value::Array(list) => list,
        _ => Vec::new(),
    })
}

/// O texto do arquivo: a lista magra, na ordem do `monsters.json`.
pub fn table_bestiary_json(content_dir: &Path) -> Result<String, SiteError> {
    let list = monsters(content_dir)?;
    let art = CreatureArt::load(content_dir);
    Ok(js_compact(&Value::Array(
        list.iter().map(|m| with_radius(m, &art)).collect(),
    )))
}

fn with_radius(m: &Value, art: &CreatureArt) -> Value {
    let mut out = slim(m, art);
    if let (Some(o), Some(r)) = (out.as_object_mut(), radius(m)) {
        o.insert(RADIUS_KEY.to_owned(), r.into());
    }
    out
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

// ------------------------------------------------------------ as tabelas do card da criatura (F7b)

/// As tabelas do card da criatura da mesa (F7b), dentro do site: o que o `cardCriaturaHTML` do site atual lê fora da
/// criatura. É o `CARD_TABLES_FILE` do `centelha_telas::criaturas::card`.
pub const CARD_TABLES_FILE: &str = "dados/mesa-card.json";

fn read_json(content_dir: &Path, name: &str) -> Result<Value, SiteError> {
    let path = content_dir.join("data").join(name);
    let text = std::fs::read_to_string(&path).map_err(io_error(&path))?;
    serde_json::from_str(&text).map_err(|e| {
        SiteError::Data(centelha_data::DataError::Json {
            file: Some(name.to_owned()),
            path: String::new(),
            reason: e.to_string(),
        })
    })
}

/// O texto do arquivo: `artes` (o nome de cada Arte pelo id, o `ARTE_NOME`), `linhasPV` (a Vida pela massa,
/// `derivados.pv.massa.conta` das regras, o `LINHAS_PV` do motor) e `densidadeIncorporeoKgM3` (a massa do incorpóreo,
/// `criatura.faixaMassa`). Com eles o card escreve o nome da Arte e a nota da linha de PV na zona de transição sem
/// levar o motor nem o catálogo das Artes no pacote.
pub fn card_tables_json(content_dir: &Path) -> Result<String, SiteError> {
    let arts = read_json(content_dir, "artes.json")?;
    let rules = read_json(content_dir, "regras.json")?;
    let names: Map<String, Value> = arts
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|a| Some((a.get("id")?.as_str()?.to_owned(), a.get("nome")?.clone())))
        .collect();
    let mut out = Map::new();
    out.insert("artes".to_owned(), Value::Object(names));
    out.insert(
        "linhasPV".to_owned(),
        rules
            .pointer("/derivados/pv/massa/conta")
            .cloned()
            .unwrap_or(Value::Null),
    );
    out.insert(
        "densidadeIncorporeoKgM3".to_owned(),
        rules
            .pointer("/criatura/faixaMassa/densidadeIncorporeoKgM3")
            .cloned()
            .unwrap_or(Value::Null),
    );
    Ok(js_compact(&Value::Object(out)))
}

/// Grava `<out_dir>/dados/mesa-card.json` e devolve o tamanho em bytes.
pub fn write_card_tables(content_dir: &Path, out_dir: &Path) -> Result<usize, SiteError> {
    let path = out_dir.join(CARD_TABLES_FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let body = card_tables_json(content_dir)?;
    std::fs::write(&path, &body).map_err(io_error(&path))?;
    Ok(body.len())
}
