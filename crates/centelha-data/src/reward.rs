//! Os dados da Calculadora de Recompensa: `recompensas.json` (a tabela de desafio, a de Habilidade,
//! os multiplicadores) e `renda.json` (a renda e o Livre de cada faixa).
//!
//! A conta da bolsa mora no motor (`centelha_engine::reward`); aqui só a leitura. O que a página não
//! lê (as notas, as descrições, a curva por soma, os tetos de demanda) fica fora dos tipos.

use serde::Deserialize;

use crate::DataError;

/// Um preço em moedas de cobre (`preco: { pc }`).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Copper {
    /// `pc`: as peças de cobre.
    pub pc: f64,
}

/// Uma linha da tabela de desafio (`desafios` e `meios`): o desafio e o valor por pessoa, por semana.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct ChallengeRow {
    #[serde(rename = "desafio")]
    pub challenge: f64,
    #[serde(rename = "preco")]
    pub price: Copper,
}

/// Um degrau da tabela de Habilidade: as Dificuldades que ele cobre, o desafio equivalente (quando
/// há) e o valor.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct SkillRow {
    /// `dif_de`: a menor Dificuldade do degrau.
    #[serde(rename = "dif_de")]
    pub from: f64,
    /// `dif_ate`: a maior.
    #[serde(rename = "dif_ate")]
    pub to: f64,
    #[serde(rename = "desafio")]
    pub challenge: Option<f64>,
    #[serde(rename = "preco")]
    pub price: Copper,
}

/// Uma opção com multiplicador: a variação de um trabalho, um risco ou um tom.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Multiplier {
    pub id: String,
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(rename = "mult")]
    pub mult: f64,
}

/// Um tipo de trabalho e as suas variações.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Job {
    pub id: String,
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(rename = "tarefas")]
    pub tasks: Vec<Multiplier>,
}

/// Uma faixa da régua de arredondamento: até `below` (sem limite na última), de `step` em `step`.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct Rounding {
    #[serde(rename = "abaixo_de")]
    pub below: Option<f64>,
    #[serde(rename = "passo")]
    pub step: f64,
}

/// `recompensas.json`: tudo o que a conta da bolsa lê.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RewardParams {
    /// `desafios`: os desafios inteiros, de 0 a 9.
    #[serde(rename = "desafios")]
    pub challenges: Vec<ChallengeRow>,
    /// `meios`: os meios degraus entre eles.
    #[serde(rename = "meios")]
    pub halves: Vec<ChallengeRow>,
    /// `provisorio_desde`: do desafio em diante, a tabela é provisória.
    #[serde(rename = "provisorio_desde")]
    pub provisional_from: f64,
    /// `pericia`: a tabela de Habilidade, por Dificuldade.
    #[serde(rename = "pericia")]
    pub skill: Vec<SkillRow>,
    /// `divisor_por_desafio`: cada desafio abaixo do mais forte divide por isto.
    #[serde(rename = "divisor_por_desafio")]
    pub divisor_per_challenge: f64,
    /// `desafio_por_dobra`: quanto o desafio sobe a cada dobra dos equivalentes.
    #[serde(rename = "desafio_por_dobra")]
    pub challenge_per_doubling: f64,
    /// `dias_semana`: dias de uma semana de viagem.
    #[serde(rename = "dias_semana")]
    pub days_per_week: f64,
    /// `pessoas_padrao`: as pessoas que o contratante paga, sem dizer.
    #[serde(rename = "pessoas_padrao")]
    pub default_people: f64,
    #[serde(rename = "trabalhos")]
    pub jobs: Vec<Job>,
    #[serde(rename = "riscos")]
    pub risks: Vec<Multiplier>,
    #[serde(rename = "tons")]
    pub tones: Vec<Multiplier>,
    /// `urgencias`: o multiplicador de quanto quem paga junta.
    #[serde(rename = "urgencias")]
    pub urgencies: Vec<Multiplier>,
    #[serde(rename = "arredondamento")]
    pub rounding: Vec<Rounding>,
}

/// Lê `recompensas.json` a partir do texto.
pub fn parse_reward_params(json: &str) -> Result<RewardParams, DataError> {
    let p: RewardParams = crate::json::parse(json)?;
    if p.challenges.is_empty() {
        return Err(DataError::invalid(
            "desafios",
            "a tabela de desafio está vazia",
        ));
    }
    if p.skill.is_empty() {
        return Err(DataError::invalid(
            "pericia",
            "a tabela de Habilidade está vazia",
        ));
    }
    if p.rounding.is_empty() {
        return Err(DataError::invalid("arredondamento", "a régua está vazia"));
    }
    Ok(p)
}

/// Lê `<content_dir>/data/recompensas.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_reward_params(content_dir: &std::path::Path) -> Result<RewardParams, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "recompensas.json")?;
    parse_reward_params(&text).map_err(|e| e.in_file(name))
}

/// Um valor de `renda.json` por período (`por`: `semana`, `mes` ou `ano`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
struct PerPeriod {
    #[serde(rename = "por")]
    per: String,
    #[serde(rename = "preco")]
    price: Copper,
}

#[derive(Deserialize)]
struct IncomeBandFields {
    #[serde(rename = "faixa")]
    name: String,
    #[serde(rename = "livre")]
    free: Vec<PerPeriod>,
}

/// Uma faixa de renda: o nome e o Livre por ano (`anoDe`: o que sobra depois do custo de vida).
#[derive(Debug, Clone, PartialEq)]
pub struct IncomeBand {
    pub name: String,
    /// O Livre por ano, em moedas de cobre.
    pub free_per_year: f64,
}

#[derive(Deserialize)]
struct IncomeFields {
    #[serde(rename = "faixas")]
    bands: Vec<IncomeBandFields>,
}

/// Lê as faixas de `renda.json` a partir do texto: o nome e o Livre por ano de cada uma.
pub fn parse_income(json: &str) -> Result<Vec<IncomeBand>, DataError> {
    let f: IncomeFields = crate::json::parse(json)?;
    f.bands
        .into_iter()
        .enumerate()
        .map(|(i, b)| {
            let free_per_year = b
                .free
                .iter()
                .find(|p| p.per == "ano")
                .map(|p| p.price.pc)
                .ok_or_else(|| {
                    DataError::invalid(format!("faixas[{i}].livre"), "falta o valor por ano")
                })?;
            Ok(IncomeBand {
                name: b.name,
                free_per_year,
            })
        })
        .collect()
}

/// Lê `<content_dir>/data/renda.json` (só no nativo).
#[cfg(not(target_arch = "wasm32"))]
pub fn load_income(content_dir: &std::path::Path) -> Result<Vec<IncomeBand>, DataError> {
    let (name, text) = crate::json::read_data_file(content_dir, "renda.json")?;
    parse_income(&text).map_err(|e| e.in_file(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_income_bands_per_year() {
        let bands = parse_income(
            r#"{"faixas":[{"faixa":"Braçal","livre":[{"por":"semana","preco":{"pc":7}},{"por":"ano","preco":{"pc":370}}]}]}"#,
        )
        .unwrap();
        assert_eq!(
            bands,
            [IncomeBand {
                name: "Braçal".into(),
                free_per_year: 370.0
            }]
        );
        assert!(parse_income(r#"{"faixas":[{"faixa":"x","livre":[]}]}"#).is_err());
    }
}
