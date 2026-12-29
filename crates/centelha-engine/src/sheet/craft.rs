//! As peças do ofício na ficha: o que o personagem alcança, contra que Dificuldade e em quanto tempo
//! (`acoes-oficio-e-mundo.md`). A conta é a da Longa: a média do pool, uma vez por intervalo, sem Centelha.

use centelha_data::craft::{CraftData, CraftInterval, CraftPiece, GENERAL_CRAFTS, GENERAL_FACTOR};
use serde_json::Value;

use super::SheetTables;
use super::format::for_reading;
use super::traits::{TraitKind, trait_value};
use crate::dice::pool;

/// O que se escolhe na tela.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CraftChoice {
    /// Inteligência (projeto, traçado, cálculo) no lugar de Destreza (trabalho de mão).
    pub intelligence: bool,
    /// O grau de qualidade; Comum é 0.
    pub grade: i32,
    /// As unidades iguais do mesmo lote.
    pub units: u32,
    /// O que a oficina e o material somam à Dificuldade.
    pub circumstance: f64,
}

impl Default for CraftChoice {
    fn default() -> Self {
        CraftChoice {
            intelligence: false,
            grade: 0,
            units: 1,
            circumstance: 0.0,
        }
    }
}

/// A Habilidade que abre a peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CraftWay {
    /// O ofício da linha.
    Craft,
    /// Ofícios Gerais: o dobro do Requisito, e a Dificuldade mais alta.
    General,
}

/// O que sai da conta de uma peça.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CraftReach {
    /// Os intervalos que o lote leva, sem arredondar e já com o Piso.
    Done { intervals: f64 },
    /// Nem o ofício nem Ofícios Gerais chegam ao Requisito.
    Requirement,
    /// A média não passa da Dificuldade.
    Difficulty,
}

/// Uma peça para quem a ficha descreve.
#[derive(Debug, Clone, PartialEq)]
pub struct CraftRow {
    pub name: String,
    pub interval: CraftInterval,
    pub craft_requirement: f64,
    pub general_requirement: f64,
    /// A via da conta. Sem o Requisito, a que a ficha tem (o ofício, com as duas).
    pub way: CraftWay,
    pub difficulty: f64,
    pub average: f64,
    /// O Acúmulo do lote inteiro.
    pub work: f64,
    pub reach: CraftReach,
}

/// A peça no grau escolhido, antes da oficina, do material e de quem faz.
struct Graded {
    craft_requirement: f64,
    general_requirement: f64,
    difficulty: f64,
    factor: f64,
    interval: CraftInterval,
}

fn next(interval: CraftInterval) -> CraftInterval {
    match interval {
        CraftInterval::Hour => CraftInterval::Day,
        CraftInterval::Day => CraftInterval::Week,
        CraftInterval::Week | CraftInterval::Season => CraftInterval::Season,
    }
}

fn graded(d: &CraftData, p: &CraftPiece, interval: CraftInterval, grade: i32) -> Graded {
    let steps = f64::from(grade.abs());
    let craft = p.craft_requirement();
    if grade < 0 {
        return Graded {
            craft_requirement: (craft - steps * d.below.requirement).max(1.0),
            general_requirement: (p.requirement - steps * d.below.requirement * GENERAL_FACTOR)
                .max(1.0),
            difficulty: (p.difficulty - steps * d.below.difficulty).max(1.0),
            factor: d.below.work.powi(-grade),
            interval,
        };
    }
    let raw = craft + steps * d.above.requirement;
    let excess = (raw - d.above.requirement_cap).max(0.0);
    let climbs = grade / d.above.grades_per_interval.max(1);
    Graded {
        craft_requirement: raw - excess,
        // o teto é da subida: a peça que já pede mais que ele fica como está
        general_requirement: (p.requirement + steps * d.above.requirement * GENERAL_FACTOR)
            .min((d.above.requirement_cap * GENERAL_FACTOR).max(p.requirement)),
        difficulty: p.difficulty
            + steps * d.above.difficulty
            + excess * d.above.difficulty_per_excess,
        factor: d.above.work.powi(grade),
        interval: (0..climbs).fold(interval, |i, _| next(i)),
    }
}

/// Por onde se trabalha: a via que cumpre o Requisito, e o ofício (sem o acréscimo) quando as duas cumprem. `None`: nenhuma.
fn way_in(craft: f64, general: f64, g: &Graded) -> Option<CraftWay> {
    if craft >= g.craft_requirement {
        Some(CraftWay::Craft)
    } else if general >= g.general_requirement {
        Some(CraftWay::General)
    } else {
        None
    }
}

/// O tempo como o capítulo o escreve: à meia unidade em horas e dias, à inteira em semanas e estações. `None`:
/// menos de um intervalo.
pub fn craft_time(intervals: f64, interval: CraftInterval) -> Option<f64> {
    if intervals < 1.0 {
        return None;
    }
    Some(match interval {
        CraftInterval::Hour | CraftInterval::Day => (intervals * 2.0).round() / 2.0,
        CraftInterval::Week | CraftInterval::Season => intervals.round(),
    })
}

/// As peças em que o personagem tem com que trabalhar: o ofício da linha ou Ofícios Gerais. Vazio para quem não tem
/// nenhum. A peça de dois ofícios fica fora, porque quem divide o Acúmulo é o Mestre.
pub fn craft_rows(
    t: &SheetTables,
    d: &CraftData,
    sheet: &Value,
    choice: &CraftChoice,
) -> Vec<CraftRow> {
    let read = for_reading(&t.catalog, sheet);
    let attribute = trait_value(
        &read,
        TraitKind::Attribute,
        if choice.intelligence {
            "inteligencia"
        } else {
            "destreza"
        },
    );
    let general = trait_value(&read, TraitKind::Skill, GENERAL_CRAFTS);
    let mut rows = Vec::new();
    for scale in &d.scales {
        for p in scale.pieces.iter().filter(|p| !p.shared) {
            let craft = p
                .crafts
                .iter()
                .map(|id| trait_value(&read, TraitKind::Secondary, id))
                .fold(0.0, f64::max);
            if craft <= 0.0 && general <= 0.0 {
                continue;
            }
            rows.push(row(d, p, scale.interval, choice, attribute, craft, general));
        }
    }
    rows
}

fn row(
    d: &CraftData,
    p: &CraftPiece,
    interval: CraftInterval,
    choice: &CraftChoice,
    attribute: f64,
    craft: f64,
    general: f64,
) -> CraftRow {
    let g = graded(d, p, interval, choice.grade);
    let met = way_in(craft, general, &g);
    let way = met.unwrap_or(if craft > 0.0 {
        CraftWay::Craft
    } else {
        CraftWay::General
    });
    let extra = match way {
        CraftWay::Craft => 0.0,
        CraftWay::General => d.general_difficulty,
    };
    // oficina e material não levam a Dificuldade abaixo de 1, como o grau
    let difficulty = (g.difficulty + choice.circumstance + extra).max(1.0);
    // a maior das duas Habilidades no pool, a menor como bônus fixo
    let dice = pool(attribute, craft.max(general));
    let average = 3.0 * dice.dice + dice.bonus + craft.min(general);
    let work = ((p.setup + p.unit * f64::from(choice.units.max(1))) * g.factor).round();
    let reach = if met.is_none() {
        CraftReach::Requirement
    } else if average <= difficulty {
        CraftReach::Difficulty
    } else {
        CraftReach::Done {
            intervals: (work / (average - difficulty)).max(p.minimum.unwrap_or(0.0)),
        }
    };
    CraftRow {
        name: p.name.clone(),
        interval: g.interval,
        craft_requirement: g.craft_requirement,
        general_requirement: g.general_requirement,
        way,
        difficulty,
        average,
        work,
        reach,
    }
}
