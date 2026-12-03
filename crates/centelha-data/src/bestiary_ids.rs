//! Os ids antigos das criaturas: `content/data/ids-antigos.json`.
//!
//! Uma criatura trocou de id (`mon-aasimar` virou `aasimar`, e o
//! `camponis-assustado` corrigiu a grafia). Um link velho para o bestiário
//! (`#mon-aasimar`) tem de cair no card do id novo. O arquivo é um objeto do id
//! velho para o novo, na ordem em que foi escrito.

use serde_json::Value;

use crate::DataError;

/// O mapa do id antigo para o novo.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OldIds {
    entries: Vec<(String, String)>,
}

impl OldIds {
    /// O id novo de um id antigo, se o arquivo o conhece.
    pub fn new_id(&self, old: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(o, _)| o == old)
            .map(|(_, n)| n.as_str())
    }

    /// `alvoDoEndereco`: o id que a página mostra para o endereço pedido
    /// (`#id`). O que existe na página vale por si, e nunca é desviado; só o
    /// que não existe passa pelo mapa. `None` quando nem o mapa o conhece.
    pub fn resolve<'a>(
        &'a self,
        requested: &'a str,
        exists: impl Fn(&str) -> bool,
    ) -> Option<&'a str> {
        if exists(requested) {
            return Some(requested);
        }
        self.new_id(requested).filter(|id| exists(id))
    }

    /// Os pares (antigo, novo), na ordem do arquivo.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(o, n)| (o.as_str(), n.as_str()))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Lê `ids-antigos.json` a partir do texto: um objeto de texto para texto.
pub fn parse_old_ids(json: &str) -> Result<OldIds, DataError> {
    let value: Value = crate::json::parse(json)?;
    let Some(map) = value.as_object() else {
        return Err(DataError::Invalid {
            file: None,
            path: String::new(),
            reason: "esperava um objeto do id antigo para o novo".into(),
        });
    };
    let mut entries = Vec::with_capacity(map.len());
    for (old, new) in map {
        let Some(new) = new.as_str().filter(|s| !s.is_empty()) else {
            return Err(DataError::Invalid {
                file: None,
                path: old.clone(),
                reason: "esperava o id novo, em texto".into(),
            });
        };
        entries.push((old.clone(), new.to_owned()));
    }
    Ok(OldIds { entries })
}

/// Lê `<content_dir>/data/ids-antigos.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_old_ids(content_dir: &std::path::Path) -> Result<OldIds, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "ids-antigos.json")?;
    parse_old_ids(&text).map_err(|e| e.in_file(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"mon-aasimar": "aasimar", "camponis": "campones"}"#;

    #[test]
    fn maps_an_old_id_to_the_new_one() {
        let ids = parse_old_ids(JSON).unwrap();
        assert_eq!(ids.new_id("mon-aasimar"), Some("aasimar"));
        assert_eq!(ids.new_id("aasimar"), None);
        assert_eq!(ids.len(), 2);
    }

    #[test]
    fn an_id_that_exists_is_never_redirected() {
        let ids = parse_old_ids(JSON).unwrap();
        let exists = |id: &str| matches!(id, "aasimar" | "campones" | "mon-aasimar");
        // o id velho que ainda existe na página vale por si
        assert_eq!(ids.resolve("mon-aasimar", exists), Some("mon-aasimar"));
        let only_new = |id: &str| matches!(id, "aasimar" | "campones");
        assert_eq!(ids.resolve("mon-aasimar", only_new), Some("aasimar"));
        assert_eq!(ids.resolve("camponis", only_new), Some("campones"));
        assert_eq!(ids.resolve("troll", only_new), None);
        // o mapa aponta para um id que não existe: nada
        let none = |_: &str| false;
        assert_eq!(ids.resolve("camponis", none), None);
    }

    #[test]
    fn rejects_the_wrong_shape() {
        assert!(parse_old_ids("[]").is_err());
        assert!(parse_old_ids(r#"{"a": 1}"#).is_err());
        assert!(parse_old_ids(r#"{"a": ""}"#).is_err());
        assert!(parse_old_ids("não é json").is_err());
    }
}
