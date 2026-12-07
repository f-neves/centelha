//! Os dados enxutos do editor do bestiário: o que a página `bestiario/editor/` carrega.
//!
//! O editor lê nove catálogos, mas só uma parte de cada um. Como a ficha faz com o
//! [`SheetRules`](crate::SheetRules), o gerador escreve na página só o que o editor lê, no mesmo
//! formato do arquivo (as mesmas chaves), e o navegador lê de volta com os leitores de sempre
//! (`parse_rules`, `parse_weapons`, `parse_armors`, `parse_shields`) e com os dois leitores de
//! lista deste módulo ([`parse_pairs`] e [`parse_ids`]).
//!
//! | catálogo | o que fica |
//! |---|---|
//! | `regras.json` | o [`SheetRules`](crate::SheetRules) serializado, mais `criatura`, `derivados.pv.massa` e `combate.escalaPorTamanho` (o que `parse_rules` lê além dele) e `combate.pgr.reforma.rajada` (que o card lê no JSON cru) |
//! | `armas.json` | por peça: `id`, `nome`, `tags`, `classe` (a classe da peça achatada) e o bloco `arma` só com as chaves de [`WeaponStats`](crate::WeaponStats) |
//! | `armaduras.json` | por peça: `id`, `nome`, `tags` e o bloco `armadura` só com as chaves de [`ArmorStats`](crate::ArmorStats) |
//! | `escudos.json` | por peça: `id`, `nome`, `tags` e o bloco `escudo` só com as chaves de [`ShieldStats`](crate::ShieldStats) |
//! | `habilidades.json` | só os `id` das Habilidades primárias |
//! | `tecnicas.json`, `artes.json` | só os pares `[id, nome]`, na ordem do arquivo |
//! | `efeitos.json` | só os `id`, na ordem do arquivo |
//! | `elementos-vocab.json` | só as palavras, na ordem do arquivo |
//!
//! O que o motor lê de cada tipo está provado por teste (`crates/centelha-engine/tests/editor_lean.rs`):
//! os tipos lidos dos dados enxutos são iguais aos lidos dos arquivos inteiros, e as saídas do
//! editor (prévia, card, contrato da fonte e do rascunho, JSON e rolagem de ataque) saem iguais nas
//! fontes todas, na criatura nova e numa grade de peças e tamanhos.

use crate::DataError;

/// O que o gerador escreve na página do editor: um texto JSON por catálogo.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorBlocks {
    pub rules: String,
    pub weapons: String,
    pub armors: String,
    pub shields: String,
    pub skills: String,
    pub techniques: String,
    pub arts: String,
    pub effects: String,
    pub element_vocab: String,
}

/// Os textos inteiros dos catálogos (os arquivos de `content/data/`).
#[derive(Debug, Clone, Copy)]
pub struct EditorTexts<'a> {
    pub rules: &'a str,
    pub weapons: &'a str,
    pub armors: &'a str,
    pub shields: &'a str,
    pub skills: &'a str,
    pub techniques: &'a str,
    pub arts: &'a str,
    pub effects: &'a str,
    pub element_vocab: &'a str,
}

/// As chaves do bloco `arma` que `WeaponStats` lê.
pub const WEAPON_STATS_KEYS: [&str; 23] = [
    "classe",
    "atrib",
    "pericia",
    "dado",
    "danoBonus",
    "acerto",
    "defesaArma",
    "maos",
    "ticks",
    "pgr",
    "forcaMult",
    "forcaCap",
    "forcaMin",
    "tipoDano",
    "pen",
    "modos",
    "fichaModo",
    "alcance",
    "distMax",
    "efetiva",
    "alcanceLivreFrac",
    "semDano",
    "alcancePelaMassa",
];
/// As chaves do bloco `armadura` que `ArmorStats` lê.
pub const ARMOR_STATS_KEYS: [&str; 4] = ["classe", "soak", "resistPerf", "penalidade"];
/// As chaves do bloco `escudo` que `ShieldStats` lê.
pub const SHIELD_STATS_KEYS: [&str; 3] = ["bloqCaC", "penalidade", "vsProjetilRapido"];

/// Lê a lista de pares `[id, nome]` (Técnicas e Artes), na ordem do texto.
pub fn parse_pairs(json: &str) -> Result<Vec<(String, String)>, DataError> {
    crate::json::parse(json)
}

/// Lê a lista de textos (os ids das Habilidades e dos Efeitos, as palavras dos elementos), na ordem
/// do texto.
pub fn parse_ids(json: &str) -> Result<Vec<String>, DataError> {
    crate::json::parse(json)
}

#[cfg(not(target_arch = "wasm32"))]
mod build {
    use serde_json::{Map, Value, json};

    use super::{
        ARMOR_STATS_KEYS, EditorBlocks, EditorTexts, SHIELD_STATS_KEYS, WEAPON_STATS_KEYS,
    };
    use crate::DataError;

    fn parse(text: &str, file: &str) -> Result<Value, DataError> {
        serde_json::from_str(text).map_err(|e| DataError::Json {
            file: Some(file.to_owned()),
            path: String::new(),
            reason: e.to_string(),
        })
    }

    fn list<'a>(v: &'a Value, file: &str) -> Result<&'a Vec<Value>, DataError> {
        v.as_array()
            .ok_or_else(|| DataError::invalid(file, "esperava uma lista"))
    }

    fn text_of(item: &Value, key: &str, file: &str, i: usize) -> Result<String, DataError> {
        item.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| DataError::invalid(format!("{file}[{i}].{key}"), "falta o texto"))
    }

    /// Deixa em `v` só as chaves de `keep`, na ordem de `v`.
    fn keep_keys(v: &Value, keep: &dyn Fn(&str) -> bool) -> Value {
        match v {
            Value::Object(m) => Value::Object(
                m.iter()
                    .filter(|(k, _)| keep(k))
                    .map(|(k, x)| (k.clone(), x.clone()))
                    .collect::<Map<_, _>>(),
            ),
            other => other.clone(),
        }
    }

    /// Junta `b` em `a`: objeto com objeto chave a chave, o resto troca.
    fn deep_merge(a: &mut Value, b: Value) {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                for (k, v) in y {
                    match x.get_mut(&k) {
                        Some(slot) => deep_merge(slot, v),
                        None => {
                            x.insert(k, v);
                        }
                    }
                }
            }
            (slot, v) => *slot = v,
        }
    }

    fn strip_nulls(v: &mut Value) {
        match v {
            Value::Object(m) => {
                m.retain(|_, x| !x.is_null());
                m.values_mut().for_each(strip_nulls);
            }
            Value::Array(a) => a.iter_mut().for_each(strip_nulls),
            _ => {}
        }
    }

    fn to_value<T: serde::Serialize>(t: &T) -> Result<Value, DataError> {
        let mut v = serde_json::to_value(t).map_err(|e| DataError::Json {
            file: Some("regras.json".to_owned()),
            path: String::new(),
            reason: e.to_string(),
        })?;
        strip_nulls(&mut v);
        Ok(v)
    }

    /// `regras.json` enxuto: ver a tabela do módulo.
    fn rules(text: &str) -> Result<String, DataError> {
        let typed = crate::parse_rules(text)?;
        let raw = parse(text, "regras.json")?;
        let mut out = parse(
            &crate::sheet_rules_json(&typed.sheet).map_err(|e| DataError::Json {
                file: Some("regras.json".to_owned()),
                path: String::new(),
                reason: e.to_string(),
            })?,
            "regras.json",
        )?;
        deep_merge(
            &mut out,
            json!({
                "criatura": to_value(&typed.creature)?,
                "derivados": {"pv": {"massa": to_value(&typed.hp_by_mass)?}},
                "combate": {"escalaPorTamanho": to_value(&typed.scale_by_size)?},
            }),
        );
        // O que o card lê do JSON cru, fora dos tipos: a tabela da Rajada.
        if let Some(r) = raw.pointer("/combate/pgr/reforma/rajada") {
            deep_merge(
                &mut out,
                json!({"combate": {"pgr": {"reforma": {"rajada": r}}}}),
            );
        }
        Ok(out.to_string())
    }

    /// Um catálogo de peças: as chaves da peça e as do bloco de números.
    fn items(
        text: &str,
        file: &str,
        item_keys: &[&str],
        block: &str,
        block_keys: &dyn Fn(&str) -> bool,
    ) -> Result<String, DataError> {
        let v = parse(text, file)?;
        let out: Vec<Value> = list(&v, file)?
            .iter()
            .map(|item| {
                let mut m = keep_keys(item, &|k| item_keys.contains(&k) || k == block);
                if let Some(b) = m.get_mut(block) {
                    *b = keep_keys(b, block_keys);
                }
                m
            })
            .collect();
        Ok(Value::Array(out).to_string())
    }

    fn pairs(text: &str, file: &str) -> Result<String, DataError> {
        let v = parse(text, file)?;
        let out = list(&v, file)?
            .iter()
            .enumerate()
            .map(|(i, x)| {
                Ok(json!([
                    text_of(x, "id", file, i)?,
                    text_of(x, "nome", file, i)?
                ]))
            })
            .collect::<Result<Vec<_>, DataError>>()?;
        Ok(Value::Array(out).to_string())
    }

    fn ids(text: &str, file: &str) -> Result<String, DataError> {
        let v = parse(text, file)?;
        let out = list(&v, file)?
            .iter()
            .enumerate()
            .map(|(i, x)| text_of(x, "id", file, i).map(Value::from))
            .collect::<Result<Vec<_>, DataError>>()?;
        Ok(Value::Array(out).to_string())
    }

    /// As palavras do vocabulário de elementos, na ordem do arquivo (a do
    /// `SourceCatalogs::from_json`).
    fn words(text: &str) -> Result<String, DataError> {
        let v = parse(text, "elementos-vocab.json")?;
        let groups = v
            .get("grupos")
            .and_then(Value::as_array)
            .ok_or_else(|| DataError::invalid("elementos-vocab.json", "sem grupos"))?;
        let mut out = Vec::new();
        for g in groups {
            for w in g
                .get("palavras")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                out.push(Value::from(w.as_str().ok_or_else(|| {
                    DataError::invalid("elementos-vocab.json", "palavra que não é texto")
                })?));
            }
        }
        Ok(Value::Array(out).to_string())
    }

    /// Escreve os dados enxutos do editor a partir dos catálogos inteiros.
    pub fn editor_blocks(t: &EditorTexts<'_>) -> Result<EditorBlocks, DataError> {
        Ok(EditorBlocks {
            rules: rules(t.rules)?,
            weapons: items(
                t.weapons,
                "armas.json",
                &["id", "nome", "tags", "classe"],
                "arma",
                &|k| WEAPON_STATS_KEYS.contains(&k),
            )?,
            armors: items(
                t.armors,
                "armaduras.json",
                &["id", "nome", "tags"],
                "armadura",
                &|k| ARMOR_STATS_KEYS.contains(&k),
            )?,
            shields: items(
                t.shields,
                "escudos.json",
                &["id", "nome", "tags"],
                "escudo",
                &|k| SHIELD_STATS_KEYS.contains(&k),
            )?,
            skills: ids(t.skills, "habilidades.json")?,
            techniques: pairs(t.techniques, "tecnicas.json")?,
            arts: pairs(t.arts, "artes.json")?,
            effects: ids(t.effects, "efeitos.json")?,
            element_vocab: words(t.element_vocab)?,
        })
    }

    /// Lê os nove arquivos de `<content_dir>/data/` e escreve os dados enxutos.
    pub fn load_editor_blocks(content_dir: &std::path::Path) -> Result<EditorBlocks, DataError> {
        let read = |name: &str| crate::json::read_data_file(content_dir, name).map(|(_, t)| t);
        let (rules, weapons, armors, shields, skills, techniques, arts, effects, vocab) = (
            read("regras.json")?,
            read("armas.json")?,
            read("armaduras.json")?,
            read("escudos.json")?,
            read("habilidades.json")?,
            read("tecnicas.json")?,
            read("artes.json")?,
            read("efeitos.json")?,
            read("elementos-vocab.json")?,
        );
        editor_blocks(&EditorTexts {
            rules: &rules,
            weapons: &weapons,
            armors: &armors,
            shields: &shields,
            skills: &skills,
            techniques: &techniques,
            arts: &arts,
            effects: &effects,
            element_vocab: &vocab,
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use build::{editor_blocks, load_editor_blocks};
