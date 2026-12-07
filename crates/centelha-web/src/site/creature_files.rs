//! O card completo de cada criatura, um arquivo por criatura: `dados/criatura/<id>.json`.
//!
//! É o `src/pages/dados/criatura/[id].json.ts` do site atual: o `monsters.json` de uma criatura
//! com as Técnicas resolvidas (`id`, `nome` e `caminho`) e o `treino` (as Habilidades com o nome do
//! livro, em ordem alfabética), escrito como o `JSON.stringify` o escreve. O editor do bestiário
//! busca o arquivo da criatura que o usuário abre e lê dele a `edicao`, a fonte editável.

use std::collections::HashMap;
use std::path::Path;

use centelha_engine::bestiary_source::js_compact;
use centelha_engine::card_text::{Training, training_of};
use leptos::serde_json::{self, Value, json};

use super::{SiteError, io_error};

/// A pasta, dentro do site, em que os arquivos ficam.
pub const CREATURE_DIR: &str = "dados/criatura";

fn read(content_dir: &Path, name: &str) -> Result<Value, SiteError> {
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

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn training_json(t: &Training) -> Value {
    let side = |l: &[centelha_engine::card_text::TrainedSkill]| {
        Value::Array(
            l.iter()
                .map(|s| json!({"id": s.id, "nome": s.name, "valor": s.value}))
                .collect(),
        )
    };
    json!({"primarias": side(&t.primary), "secundarias": side(&t.secondary)})
}

/// `comTecnicas`: as Técnicas da criatura com o nome e o Caminho do catálogo (o próprio `id` e vazio
/// quando a Técnica não está nele).
fn with_techniques(m: &mut Value, catalog: &HashMap<String, (String, String)>) {
    let Some(items) = m
        .get("tecnicas")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty())
    else {
        return;
    };
    let resolved: Vec<Value> = items
        .iter()
        .map(|t| {
            let id = t
                .as_str()
                .map(str::to_owned)
                .or_else(|| text(t, "id"))
                .unwrap_or_default();
            let (name, path) = catalog.get(&id).cloned().unwrap_or_default();
            json!({
                "id": id,
                "nome": if name.is_empty() { id.clone() } else { name },
                "caminho": path,
            })
        })
        .collect();
    m["tecnicas"] = Value::Array(resolved);
}

/// `comTreino`: o `treino` da criatura e o de cada forma.
fn with_training(m: &mut Value, names: &HashMap<String, String>) {
    let training = training_json(&training_of(m, names));
    if let Some(forms) = m.get_mut("formas").and_then(Value::as_array_mut) {
        for f in forms {
            let Some(c) = f.get_mut("criatura").filter(|c| c.is_object()) else {
                continue;
            };
            let t = training_json(&training_of(c, names));
            c["treino"] = t;
        }
    }
    m["treino"] = training;
}

/// Os arquivos de todas as criaturas do `monsters.json`, na ordem dele: o `id` e o texto.
pub fn creature_files(content_dir: &Path) -> Result<Vec<(String, String)>, SiteError> {
    let monsters = read(content_dir, "monsters.json")?;
    let catalog: HashMap<String, (String, String)> = list(&read(content_dir, "tecnicas.json")?)
        .iter()
        .filter_map(|t| {
            let id = text(t, "id")?;
            Some((
                id,
                (
                    text(t, "nome").unwrap_or_default(),
                    text(t, "caminho").unwrap_or_default(),
                ),
            ))
        })
        .collect();
    let mut names = HashMap::new();
    for file in ["habilidades.json", "habilidades-secundarias.json"] {
        for h in list(&read(content_dir, file)?) {
            if let (Some(id), Some(nome)) = (text(h, "id"), text(h, "nome")) {
                names.insert(id, nome);
            }
        }
    }
    list(&monsters)
        .iter()
        .map(|m| {
            let id = text(m, "id").ok_or_else(|| {
                SiteError::Data(centelha_data::DataError::Invalid {
                    file: Some("monsters.json".to_owned()),
                    path: String::new(),
                    reason: "criatura sem id".to_owned(),
                })
            })?;
            let mut card: Value = m.clone();
            with_techniques(&mut card, &catalog);
            with_training(&mut card, &names);
            Ok((id, js_compact(&card)))
        })
        .collect()
}

/// Grava os arquivos em `<out_dir>/dados/criatura/<id>.json`.
pub fn write_creature_files(content_dir: &Path, out_dir: &Path) -> Result<usize, SiteError> {
    let dir = out_dir.join(CREATURE_DIR);
    std::fs::create_dir_all(&dir).map_err(io_error(&dir))?;
    let files = creature_files(content_dir)?;
    for (id, body) in &files {
        let path = dir.join(format!("{id}.json"));
        std::fs::write(&path, body).map_err(io_error(&path))?;
    }
    Ok(files.len())
}
