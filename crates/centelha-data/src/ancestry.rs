//! As Raças: `content/data/racas.json`.
//!
//! Os campos que os números da ficha do jogador leem (o Tamanho, a faixa de
//! massa, a fração do deslocamento, os bônus condicionais e os Atributos
//! raciais), mais o id, o nome e a prosa que a ficha mostra na linha da Raça (a
//! descrição e os traços) e a faixa de longevidade. O `aparenciaUniversal` ainda
//! é ignorado.

use std::fmt;

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::DataError;
use crate::bestiary::Size;

/// Uma Raça.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Ancestry {
    pub id: String,
    #[serde(rename = "nome")]
    pub name: String,
    /// `custo`: o XP que a Raça custa na ficha.
    #[serde(rename = "custo", default)]
    pub cost: Option<f64>,
    /// O Tamanho da Raça (o PV do jogador sai da linha dele).
    #[serde(rename = "porte", default)]
    pub size: Option<Size>,
    /// O que a Raça soma (ou tira) de cada Atributo, pela chave dos dados, **na
    /// ordem do arquivo** (a que a ficha mostra os modificadores). Para um
    /// Atributo só, [`Ancestry::attribute`].
    #[serde(rename = "atributos", default, deserialize_with = "ordered_pairs")]
    pub attributes: Vec<(String, f64)>,
    #[serde(rename = "aparenciaMod", default)]
    pub appearance_mod: Option<f64>,
    /// `descricao`: o parágrafo da Raça.
    #[serde(rename = "descricao", default)]
    pub description: Option<String>,
    /// `tracos`: os traços da Raça, um texto cada, na ordem do arquivo.
    #[serde(rename = "tracos", default)]
    pub traits: Vec<String>,
    /// A faixa de massa da Raça, em kg (a massa padrão é o meio dela).
    #[serde(rename = "massaKg", default)]
    pub mass_kg: Option<[f64; 2]>,
    /// A faixa de vida, que dá o intervalo do cortejo (`acoes.longevidadeFirula.porFaixa`).
    #[serde(rename = "longevidade", default)]
    pub longevity: Option<String>,
    /// A fração do deslocamento (a baixa estatura anda dois terços).
    #[serde(rename = "deslocamentoFrac", default)]
    pub movement_fraction: Option<f64>,
    #[serde(rename = "bonusCondicional", default)]
    pub conditional_bonuses: Vec<ConditionalBonus>,
}

/// Um bônus da Raça que vale numa situação (ou sempre, como a Vitalidade).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ConditionalBonus {
    /// O bônus como está nos dados (`+1d6`, `+2`, `vigor`).
    #[serde(default)]
    pub bonus: Option<String>,
    /// O número da ficha em que o bônus entra (`pv`), quando entra num.
    #[serde(rename = "campo", default)]
    pub field: Option<String>,
    #[serde(rename = "escopo", default)]
    pub scope: Option<String>,
    #[serde(rename = "nome", default)]
    pub name: Option<String>,
}

/// O objeto `{ "forca": 1, ... }` como lista de pares, na ordem em que as chaves
/// estão no arquivo.
fn ordered_pairs<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, f64)>, D::Error> {
    struct Pairs;
    impl<'de> Visitor<'de> for Pairs {
        type Value = Vec<(String, f64)>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("um objeto de números")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = Vec::with_capacity(map.size_hint().unwrap_or(0));
            while let Some(entry) = map.next_entry::<String, f64>()? {
                out.push(entry);
            }
            Ok(out)
        }
    }
    d.deserialize_map(Pairs)
}

impl Ancestry {
    /// O que a Raça soma do Atributo `key` (a última entrada, se o arquivo
    /// repetir a chave, como o objeto do JavaScript).
    pub fn attribute(&self, key: &str) -> Option<f64> {
        self.attributes
            .iter()
            .rev()
            .find(|(k, _)| k == key)
            .map(|(_, v)| *v)
    }

    /// A Raça soma o Vigor ao PV (a Vitalidade do orc e do meio-orc)?
    pub fn adds_stamina_to_hp(&self) -> bool {
        self.conditional_bonuses
            .iter()
            .any(|b| b.field.as_deref() == Some("pv") && b.bonus.as_deref() == Some("vigor"))
    }
}

/// Lê `racas.json` a partir do texto.
pub fn parse_ancestries(json: &str) -> Result<Vec<Ancestry>, DataError> {
    let list: Vec<Ancestry> = crate::json::parse(json)?;
    for (i, a) in list.iter().enumerate() {
        if !crate::bestiary::is_id(&a.id) {
            return Err(DataError::invalid(format!("[{i}].id"), "id inválido"));
        }
    }
    Ok(list)
}

/// Lê `<content_dir>/data/racas.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_ancestries(content_dir: &std::path::Path) -> Result<Vec<Ancestry>, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "racas.json")?;
    parse_ancestries(&text).map_err(|e| e.in_file(name))
}
