//! Os degraus de Dificuldade de `regras.json` (`dificuldade`): a régua que a Área do Mestre mostra
//! em palavras.

use serde::Deserialize;

use crate::DataError;

/// Um degrau da régua: a Dificuldade, o nome e a Soma de cara-ou-coroa (`aaltura`, "3 · Iniciante").
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DifficultyStep {
    /// `dif`: a Dificuldade do degrau (5, 10, 15...).
    pub dif: f64,
    /// `desafio`: o nome do degrau ("Fácil", "Média", "Limite humano"...).
    #[serde(rename = "desafio")]
    pub name: String,
    /// `aaltura`: a Soma de cara-ou-coroa, e depois do ` · ` o nome de quem a tem.
    #[serde(rename = "aaltura")]
    pub height: String,
}

#[derive(Deserialize)]
struct Wrapper {
    #[serde(rename = "dificuldade")]
    steps: Vec<DifficultyStep>,
}

/// Lê os degraus do texto de `regras.json`. O resto do arquivo não se lê.
pub fn parse_difficulty(json: &str) -> Result<Vec<DifficultyStep>, DataError> {
    let w: Wrapper = crate::json::parse(json)?;
    if w.steps.is_empty() {
        return Err(DataError::invalid("dificuldade", "a régua não tem degrau"));
    }
    Ok(w.steps)
}

/// Lê os degraus de `<content_dir>/data/regras.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_difficulty(content_dir: &std::path::Path) -> Result<Vec<DifficultyStep>, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "regras.json")?;
    parse_difficulty(&text).map_err(|e| e.in_file(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_steps_and_ignores_the_rest_of_the_file() {
        let steps = parse_difficulty(
            r#"{"outra": 1, "dificuldade": [{"dif": 5, "desafio": "Fácil", "aaltura": "3 · Iniciante"}]}"#,
        )
        .unwrap();
        assert_eq!(
            steps,
            [DifficultyStep {
                dif: 5.0,
                name: "Fácil".into(),
                height: "3 · Iniciante".into()
            }]
        );
        assert!(parse_difficulty(r#"{"dificuldade": []}"#).is_err());
        assert!(parse_difficulty(r#"{"dificuldade": [{"dif": 5}]}"#).is_err());
    }
}
