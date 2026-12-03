//! O vocabulário de elementos: `content/data/elementos-vocab.json`.
//!
//! A fonte única das palavras de fraqueza, resistência e dano das criaturas: o
//! contrato da fonte da criatura só aceita estas (além de `fenomeno`,
//! `eletricidade` e `nao-se-aplica` no tipo de dano) e o editor do bestiário
//! desenha os botões na ordem dos grupos e com os rótulos de `rotulos`. Os
//! campos que o arquivo traz além destes (`_nota`) são ignorados.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::DataError;

/// Um grupo de palavras (`grupos[]`): `Elementos`, `Dano físico`, `Natureza e material`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ElementGroup {
    #[serde(rename = "nome")]
    pub name: String,
    /// As palavras do grupo, na ordem do arquivo (`fogo`, `agua`...).
    #[serde(rename = "palavras")]
    pub words: Vec<String>,
}

/// O vocabulário inteiro: os grupos, na ordem do arquivo, e o rótulo de cada palavra.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ElementVocabulary {
    #[serde(rename = "grupos")]
    pub groups: Vec<ElementGroup>,
    /// A palavra e o rótulo de leitura (`agua` e `Água`).
    #[serde(rename = "rotulos", default)]
    pub labels: BTreeMap<String, String>,
}

impl ElementVocabulary {
    /// Todas as palavras, grupo por grupo, na ordem do arquivo (a ordem que o
    /// contrato da fonte da criatura usa nas mensagens).
    pub fn words(&self) -> Vec<&str> {
        self.groups
            .iter()
            .flat_map(|g| g.words.iter().map(String::as_str))
            .collect()
    }

    /// O rótulo de uma palavra (`agua` dá `Água`); `None` se o arquivo não o traz.
    pub fn label(&self, word: &str) -> Option<&str> {
        self.labels.get(word).map(String::as_str)
    }
}

/// Lê `elementos-vocab.json` a partir do texto. Palavra vazia dá `Invalid`.
pub fn parse_element_vocabulary(json: &str) -> Result<ElementVocabulary, DataError> {
    let vocab: ElementVocabulary = crate::json::parse(json)?;
    for (g, group) in vocab.groups.iter().enumerate() {
        for (w, word) in group.words.iter().enumerate() {
            if word.is_empty() {
                return Err(DataError::invalid(
                    format!("grupos[{g}].palavras[{w}]"),
                    "palavra vazia",
                ));
            }
        }
    }
    Ok(vocab)
}

/// Lê `<content_dir>/data/elementos-vocab.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_element_vocabulary(
    content_dir: &std::path::Path,
) -> Result<ElementVocabulary, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "elementos-vocab.json")?;
    parse_element_vocabulary(&text).map_err(|e| e.in_file(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = r#"{"_nota": "x", "grupos": [{"nome": "Elementos", "palavras": ["fogo", "agua"], "extra": 1},
        {"nome": "Dano físico", "palavras": ["corte"]}], "rotulos": {"fogo": "Fogo", "agua": "Água", "corte": "Corte"}}"#;

    #[test]
    fn reads_the_groups_in_file_order() {
        let v = parse_element_vocabulary(ONE).unwrap();
        assert_eq!(v.groups[0].name, "Elementos");
        assert_eq!(v.words(), ["fogo", "agua", "corte"]);
        assert_eq!(v.label("agua"), Some("Água"));
        assert_eq!(v.label("sol"), None);
    }

    #[test]
    fn labels_are_optional() {
        let v =
            parse_element_vocabulary(r#"{"grupos": [{"nome": "A", "palavras": ["x"]}]}"#).unwrap();
        assert_eq!(v.words(), ["x"]);
        assert!(v.labels.is_empty());
    }

    #[test]
    fn rejects_an_empty_word_and_a_missing_group_list() {
        let bad = ONE.replace(r#""corte""#, r#""""#);
        let err = parse_element_vocabulary(&bad).unwrap_err();
        assert!(matches!(err, DataError::Invalid { .. }), "{err}");
        assert_eq!(err.path(), "grupos[1].palavras[0]");
        assert!(parse_element_vocabulary(r#"{"rotulos": {}}"#).is_err());
    }
}
