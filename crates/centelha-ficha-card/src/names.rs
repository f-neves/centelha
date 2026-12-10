//! O dicionário de nomes da ficha resumida e o arquivo de dados que o pacote busca.
//!
//! O card traduz ids em nomes (`passo-veloz` vira "Passo Veloz"). Os catálogos de onde os nomes saem somam
//! quase meio megabyte; o que o card usa deles são duas palavras por linha. Como no site atual
//! (`src/pages/dados/nomes-ficha.json.ts`), o dicionário é montado no build e vai num arquivo à parte, que o
//! navegador busca na primeira vez que alguém abre um card.
//!
//! Aqui o mesmo arquivo leva também as regras enxutas, as Raças e o equipamento, que o motor precisa para o
//! `resumoFicha`: a página `mesas/` não carrega catálogo nenhum, e o card não pode depender de outra página.

#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

use serde_json::{Map, Value, json};

/// O arquivo, a partir da raiz do site.
pub const DATA_FILE: &str = "dados/ficha-card.json";

/// O `slug` do `nomes-ficha.json.ts`: minúsculas, sem acento, e tudo o que não é `a-z0-9` vira um `-`
/// (as pontas caem).
fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.to_lowercase().chars() {
        let c = fold(c);
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            if dash && !out.is_empty() {
                out.push('-');
            }
            dash = false;
            out.push(c);
        } else if !is_mark(c) {
            dash = true;
        }
    }
    out
}

/// A letra sem o acento (a decomposição NFD sem as marcas), nas letras latinas que os catálogos usam.
fn fold(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        _ => c,
    }
}

/// As marcas combinantes (U+0300 a U+036F), que o NFD separa e o `slug` apaga.
fn is_mark(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

fn text(v: &Value, k: &str) -> Value {
    v.get(k).cloned().unwrap_or(Value::Null)
}

/// `x || alt` do JavaScript, sobre um campo.
fn or(v: &Value, k: &str, alt: Value) -> Value {
    match v.get(k) {
        Some(x) if truthy(x) => x.clone(),
        _ => alt,
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// A chave de um item (`String(x.id)`).
fn key(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) => "null".to_owned(),
        None => "undefined".to_owned(),
        Some(other) => other.to_string(),
    }
}

/// Os catálogos de onde os nomes saem, já lidos (os arquivos de `content/data/`).
#[derive(Debug, Clone, Copy)]
pub struct NameSources<'a> {
    pub techniques: &'a Value,
    pub effects: &'a Value,
    pub arts: &'a Value,
    pub secondary: &'a Value,
    pub attributes: &'a Value,
    pub skills: &'a Value,
    pub virtues: &'a Value,
    pub paths: &'a Value,
}

/// O dicionário, no desenho do `GET()` do `nomes-ficha.json.ts`:
/// - `atr`: `[id, nome, grupo]` de cada Atributo (o grupo separa Físicos, Sociais e Mentais);
/// - `hab` e `vir`: `[id, nome]`;
/// - `sec`: o nome de cada Secundária pelo id e pelo `slug` do nome;
/// - `cam` e `art`: o nome pelo id; `tec`: `[nome, caminho, nível]`; `efe`: `[nome, nível]`.
#[must_use]
pub fn names(src: &NameSources<'_>) -> Value {
    let pairs = |v: &Value| -> Value {
        Value::Array(
            list(v)
                .iter()
                .map(|x| json!([text(x, "id"), text(x, "nome")]))
                .collect(),
        )
    };
    let mut sec = Map::new();
    for s in list(src.secondary) {
        sec.insert(key(s, "id"), text(s, "nome"));
        let name = s.get("nome").and_then(Value::as_str).unwrap_or("undefined");
        sec.insert(slug(name), text(s, "nome"));
    }
    let by_id = |v: &Value, f: &dyn Fn(&Value) -> Value| -> Value {
        Value::Object(list(v).iter().map(|x| (key(x, "id"), f(x))).collect())
    };
    json!({
        "atr": list(src.attributes)
            .iter()
            .map(|a| json!([text(a, "id"), text(a, "nome"), text(a, "grupo")]))
            .collect::<Vec<_>>(),
        "hab": pairs(src.skills),
        "vir": pairs(src.virtues),
        "sec": sec,
        "cam": by_id(src.paths, &|c| text(c, "nome")),
        "tec": by_id(src.techniques, &|t| json!([
            text(t, "nome"),
            or(t, "caminho", json!("")),
            or(t, "nivel", json!(0)),
        ])),
        "efe": by_id(src.effects, &|e| json!([text(e, "nome"), or(e, "nivel", json!(0))])),
        "art": by_id(src.arts, &|a| text(a, "nome")),
    })
}

/// Erro ao montar o arquivo de dados (só no gerador, fora do `wasm32`).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub enum DataFileError {
    /// Um arquivo de `content/data/` não abriu.
    Read { file: String, reason: String },
    /// Um arquivo não é JSON.
    Json { file: String, reason: String },
    /// As regras não se leram.
    Rules(centelha_data::DataError),
}

#[cfg(not(target_arch = "wasm32"))]
impl std::fmt::Display for DataFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DataFileError::Read { file, reason } => write!(f, "{file}: {reason}"),
            DataFileError::Json { file, reason } => write!(f, "{file}: não é JSON ({reason})"),
            DataFileError::Rules(e) => write!(f, "regras.json: {e}"),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl std::error::Error for DataFileError {}

/// O texto de `dados/ficha-card.json`: `nomes` (o dicionário), `regras` (as enxutas, as mesmas do bloco da
/// ficha), `racas`, `armas`, `armaduras` e `escudos`, lidos de `content/data/`.
///
/// # Errors
/// Um arquivo que falta, que não é JSON, ou as regras que não se leem.
#[cfg(not(target_arch = "wasm32"))]
pub fn data_json(content_dir: &Path) -> Result<String, DataFileError> {
    let read = |file: &str| -> Result<Value, DataFileError> {
        let path = content_dir.join("data").join(file);
        let t = std::fs::read_to_string(&path).map_err(|e| DataFileError::Read {
            file: file.to_owned(),
            reason: e.to_string(),
        })?;
        serde_json::from_str(&t).map_err(|e| DataFileError::Json {
            file: file.to_owned(),
            reason: e.to_string(),
        })
    };
    let (tec, efe, art, sec) = (
        read("tecnicas.json")?,
        read("efeitos.json")?,
        read("artes.json")?,
        read("habilidades-secundarias.json")?,
    );
    let (atr, hab, vir, cam) = (
        read("atributos.json")?,
        read("habilidades.json")?,
        read("virtudes.json")?,
        read("caminhos.json")?,
    );
    let nomes = names(&NameSources {
        techniques: &tec,
        effects: &efe,
        arts: &art,
        secondary: &sec,
        attributes: &atr,
        skills: &hab,
        virtues: &vir,
        paths: &cam,
    });
    let rules_text =
        std::fs::read_to_string(content_dir.join("data/regras.json")).map_err(|e| {
            DataFileError::Read {
                file: "regras.json".to_owned(),
                reason: e.to_string(),
            }
        })?;
    let lean = centelha_data::parse_sheet_rules(&rules_text).map_err(DataFileError::Rules)?;
    let lean = centelha_data::summary_rules_json(&lean).map_err(|e| DataFileError::Json {
        file: "regras.json".to_owned(),
        reason: e.to_string(),
    })?;
    let regras: Value = serde_json::from_str(&lean).map_err(|e| DataFileError::Json {
        file: "regras.json".to_owned(),
        reason: e.to_string(),
    })?;
    let data = json!({
        "nomes": nomes,
        "regras": regras,
        "racas": read("racas.json")?,
        "armas": read("armas.json")?,
        "armaduras": read("armaduras.json")?,
        "escudos": read("escudos.json")?,
    });
    Ok(data.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_like_the_source() {
        assert_eq!(slug("Halterofilismo"), "halterofilismo");
        assert_eq!(slug("Ofícios Gerais"), "oficios-gerais");
        assert_eq!(slug("  Arte (de) Ação!  "), "arte-de-acao");
        assert_eq!(slug("Língua: Élfico"), "lingua-elfico");
    }
}
