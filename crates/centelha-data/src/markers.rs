//! O bloco de dados da página `marcadores/`: o que a lista de marcadores precisa para escrever cada item.
//!
//! O site atual põe o `tecnicas.json` e o `artes.json` inteiros no JavaScript da página (uns 42 KB com
//! gzip a mais). Aqui o gerador escreve só o que a lista mostra, na ordem dos arquivos:
//!
//! | catálogo | por item |
//! |---|---|
//! | Técnicas | `[id, nome, caminho, nível]` |
//! | Artes | `[id, nome, categoria]` |
//!
//! A chave do navegador é `centelha:marcadores` (R26): lista JSON de textos `tipo:id` (`tecnica:<id>` e
//! `arte:<id>`), sem repetição, e quem marca é a ilha `Markers`.

use serde::Deserialize;

use crate::DataError;

/// Uma Técnica da lista: o nome, o Caminho (o endereço do link é `caminhos/<caminho>#<id>`) e o nível.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MarkerTechnique(
    /// `id`.
    pub String,
    /// `nome`.
    pub String,
    /// `caminho`: o id da Proeza.
    pub String,
    /// `nivel`.
    pub f64,
);

impl MarkerTechnique {
    pub fn id(&self) -> &str {
        &self.0
    }
    pub fn name(&self) -> &str {
        &self.1
    }
    pub fn path(&self) -> &str {
        &self.2
    }
    pub fn level(&self) -> f64 {
        self.3
    }
}

/// Uma Arte da lista: o nome e a categoria (o endereço do link é `artes/catalogo#<id>`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct MarkerArt(
    /// `id`.
    pub String,
    /// `nome`.
    pub String,
    /// `categoria`.
    pub String,
);

impl MarkerArt {
    pub fn id(&self) -> &str {
        &self.0
    }
    pub fn name(&self) -> &str {
        &self.1
    }
    pub fn category(&self) -> &str {
        &self.2
    }
}

/// Lê o bloco das Técnicas.
pub fn parse_marker_techniques(json: &str) -> Result<Vec<MarkerTechnique>, DataError> {
    crate::json::parse(json)
}

/// Lê o bloco das Artes.
pub fn parse_marker_arts(json: &str) -> Result<Vec<MarkerArt>, DataError> {
    crate::json::parse(json)
}

/// O que o gerador escreve na página: o texto JSON de cada bloco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkerBlocks {
    pub techniques: String,
    pub arts: String,
}

#[cfg(not(target_arch = "wasm32"))]
mod build {
    use serde_json::{Value, json};

    use super::MarkerBlocks;
    use crate::DataError;

    fn rows(text: &str, file: &str, fields: &[&str]) -> Result<String, DataError> {
        let v: Value = serde_json::from_str(text).map_err(|e| DataError::Json {
            file: Some(file.to_owned()),
            path: String::new(),
            reason: e.to_string(),
        })?;
        let list = v
            .as_array()
            .ok_or_else(|| DataError::invalid(file, "esperava uma lista"))?;
        let out = list
            .iter()
            .enumerate()
            .map(|(i, item)| {
                fields
                    .iter()
                    .map(|k| {
                        item.get(*k).cloned().ok_or_else(|| {
                            DataError::invalid(format!("{file}[{i}].{k}"), "falta o campo")
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()
                    .map(Value::Array)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!(out).to_string())
    }

    /// Escreve os dois blocos a partir do texto de `tecnicas.json` e de `artes.json`.
    pub fn marker_blocks(techniques: &str, arts: &str) -> Result<MarkerBlocks, DataError> {
        Ok(MarkerBlocks {
            techniques: rows(
                techniques,
                "tecnicas.json",
                &["id", "nome", "caminho", "nivel"],
            )?,
            arts: rows(arts, "artes.json", &["id", "nome", "categoria"])?,
        })
    }

    /// Lê `tecnicas.json` e `artes.json` de `<content_dir>/data/` e escreve os dois blocos.
    pub fn load_marker_blocks(content_dir: &std::path::Path) -> Result<MarkerBlocks, DataError> {
        let (_, t) = crate::json::read_data_file(content_dir, "tecnicas.json")?;
        let (_, a) = crate::json::read_data_file(content_dir, "artes.json")?;
        marker_blocks(&t, &a)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use build::{load_marker_blocks, marker_blocks};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_reads_back_the_two_blocks() {
        let t = r#"[{"id":"a","nome":"Ataque","caminho":"vento","nivel":2,"x":1}]"#;
        let a = r#"[{"id":"fogo","nome":"Fogo","categoria":"elemental"}]"#;
        let b = marker_blocks(t, a).unwrap();
        assert_eq!(b.techniques, r#"[["a","Ataque","vento",2]]"#);
        assert_eq!(b.arts, r#"[["fogo","Fogo","elemental"]]"#);
        let tec = parse_marker_techniques(&b.techniques).unwrap();
        assert_eq!(
            (tec[0].id(), tec[0].path(), tec[0].level()),
            ("a", "vento", 2.0)
        );
        assert_eq!(
            parse_marker_arts(&b.arts).unwrap()[0].category(),
            "elemental"
        );
        assert!(marker_blocks(r#"[{"id":"a"}]"#, a).is_err());
    }
}
