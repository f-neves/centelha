//! As peças do ofício (`oficio.json`): os números de cada peça, a régua de qualidade, a oficina e o material. O
//! capítulo `acoes-oficio-e-mundo.md` tem as mesmas tabelas, e um teste do motor compara os dois.

use serde::Deserialize;

use crate::DataError;

/// O id de Ofícios Gerais, a primária do faz-tudo.
pub const GENERAL_CRAFTS: &str = "oficios-gerais";

/// Quantas vezes o Requisito, o passo do grau e o teto de Ofícios Gerais são os do ofício.
pub const GENERAL_FACTOR: f64 = 2.0;

/// `oficio.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CraftData {
    /// O que a Dificuldade sobe para quem trabalha com Ofícios Gerais.
    #[serde(rename = "comOficiosGerais")]
    pub general_difficulty: f64,
    #[serde(rename = "graus")]
    pub grades: Vec<Grade>,
    #[serde(rename = "porGrauAcima")]
    pub above: GradeAbove,
    #[serde(rename = "porGrauAbaixo")]
    pub below: GradeBelow,
    #[serde(rename = "oficina")]
    pub workshop: Vec<CraftCircumstance>,
    #[serde(rename = "material")]
    pub material: Vec<CraftCircumstance>,
    #[serde(rename = "escalas")]
    pub scales: Vec<CraftScale>,
}

/// Um grau de qualidade; Comum é 0.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Grade {
    #[serde(rename = "grau")]
    pub step: i32,
    #[serde(rename = "nome")]
    pub name: String,
}

/// O que cada grau acima de Comum muda. O Requisito e o teto são os do ofício ([`GENERAL_FACTOR`]).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct GradeAbove {
    #[serde(rename = "requisito")]
    pub requirement: f64,
    #[serde(rename = "tetoRequisito")]
    pub requirement_cap: f64,
    /// Cada ponto de Requisito acima do teto vira isto na Dificuldade.
    #[serde(rename = "dificuldadePorExcesso")]
    pub difficulty_per_excess: f64,
    #[serde(rename = "dificuldade")]
    pub difficulty: f64,
    /// O fator da Montagem e da Peça.
    #[serde(rename = "acumulo")]
    pub work: f64,
    /// De quantos em quantos graus o intervalo sobe um degrau.
    #[serde(rename = "grausPorIntervalo")]
    pub grades_per_interval: i32,
}

/// O que cada grau abaixo de Comum tira. O Requisito é o do ofício ([`GENERAL_FACTOR`]).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct GradeBelow {
    #[serde(rename = "requisito")]
    pub requirement: f64,
    #[serde(rename = "dificuldade")]
    pub difficulty: f64,
    #[serde(rename = "acumulo")]
    pub work: f64,
}

/// Uma oficina ou um material, e o que muda na Dificuldade.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CraftCircumstance {
    #[serde(rename = "dificuldade")]
    pub difficulty: f64,
    #[serde(rename = "nome")]
    pub name: String,
}

/// O intervalo em que o ofício trabalha, do menor para o maior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum CraftInterval {
    #[serde(rename = "hora")]
    Hour,
    #[serde(rename = "dia")]
    Day,
    #[serde(rename = "semana")]
    Week,
    #[serde(rename = "estacao")]
    Season,
}

/// Uma das tabelas de referência.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CraftScale {
    #[serde(rename = "intervalo")]
    pub interval: CraftInterval,
    #[serde(rename = "pecas")]
    pub pieces: Vec<CraftPiece>,
}

/// Uma linha da tabela.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CraftPiece {
    #[serde(rename = "nome")]
    pub name: String,
    /// Os ids das secundárias que fazem a peça.
    #[serde(rename = "oficios")]
    pub crafts: Vec<String>,
    /// O Requisito de Ofícios Gerais; o do ofício é [`CraftPiece::craft_requirement`].
    #[serde(rename = "requisito")]
    pub requirement: f64,
    /// A Dificuldade de quem trabalha pelo ofício.
    #[serde(rename = "dificuldade")]
    pub difficulty: f64,
    #[serde(rename = "montagem")]
    pub setup: f64,
    #[serde(rename = "peca")]
    pub unit: f64,
    /// O número mínimo de intervalos.
    #[serde(rename = "piso", default)]
    pub minimum: Option<f64>,
    /// Cada ofício faz a sua parte, e o Mestre divide o Acúmulo entre eles.
    #[serde(rename = "doisOficios", default)]
    pub shared: bool,
}

impl CraftPiece {
    /// O Requisito do ofício: a metade do de Ofícios Gerais, para baixo, no mínimo 1.
    #[must_use]
    pub fn craft_requirement(&self) -> f64 {
        (self.requirement / GENERAL_FACTOR).floor().max(1.0)
    }
}

/// Lê `oficio.json` a partir do texto.
pub fn parse_craft(json: &str) -> Result<CraftData, DataError> {
    crate::json::parse(json)
}

/// Lê `<content_dir>/data/oficio.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_craft(content_dir: &std::path::Path) -> Result<CraftData, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "oficio.json")?;
    parse_craft(&text).map_err(|e| e.in_file(name))
}
