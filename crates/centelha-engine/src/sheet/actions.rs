//! O que a ficha mostra das regras de ações: a queda de quem a ficha descreve ([`crate::fall`], com o teste do
//! Aterrissar já somado) e o intervalo do cortejo pela longevidade da Raça (`acoes.longevidadeFirula`).

use serde_json::Value;

use super::SheetTables;
use super::format::for_reading;
use super::numbers::sheet_numbers_read;
use super::traits::{TraitKind, trait_value};
use crate::creature::spark_in_roll;
use crate::dice::{Pool, pool};
use crate::fall::{Damage, difficulty, full_damage, size_damage, spark_absorption};
use centelha_data::bestiary::Size;

/// As alturas que a ficha lista, em cm. São linhas da escada do livro.
const FALL_HEIGHTS: [i32; 7] = [300, 500, 700, 1_000, 1_500, 2_000, 3_000];

/// O teste do Aterrissar: o maior entre Destreza e Vigor, mais Atletismo e Ginástica (a maior no pool, a menor como
/// bônus fixo), a Centelha e as Penalidades da armadura e do escudo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandingRoll {
    pub stamina_leads: bool,
    pub attribute: f64,
    pub athletics: f64,
    pub gymnastics: f64,
    pub pool: Pool,
    /// A menor das duas Habilidades.
    pub lower_skill: f64,
    pub spark: f64,
    pub armor_penalty: f64,
    pub shield_penalty: f64,
}

impl LandingRoll {
    /// O que se soma aos dados.
    pub fn flat(&self) -> f64 {
        self.pool.bonus + self.lower_skill + self.spark - self.armor_penalty - self.shield_penalty
    }
}

/// Uma altura: a Dificuldade para ficar de pé e o dano inteiro, já com o Tamanho e sem a Centelha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FallRow {
    pub height_cm: i32,
    pub difficulty: i32,
    pub damage: Damage,
}

/// A queda na ficha.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetFall {
    pub roll: LandingRoll,
    pub rows: Vec<FallRow>,
    /// Quanto a Centelha tira do dano.
    pub absorbed: u32,
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a Centelha é inteira e pequena, e o `max` tira o negativo"
)]
fn whole(x: f64) -> u32 {
    x.max(0.0) as u32
}

/// A queda de quem a ficha descreve. Sem Raça, o Tamanho é Médio, como no PV.
pub fn sheet_fall(t: &SheetTables, sheet: &Value) -> SheetFall {
    let read = for_reading(&t.catalog, sheet);
    let n = sheet_numbers_read(t, &read);
    let of = |kind, key| trait_value(&read, kind, key);
    let (dexterity, stamina) = (
        of(TraitKind::Attribute, "destreza"),
        of(TraitKind::Attribute, "vigor"),
    );
    let (athletics, gymnastics) = (
        of(TraitKind::Skill, "atletismo"),
        of(TraitKind::Secondary, "ginastica"),
    );
    let spark = of(TraitKind::Spark, "centelha");
    let (attribute, skill) = (dexterity.max(stamina), athletics.max(gymnastics));
    let size = t
        .ancestry(read.get("raca"))
        .and_then(|r| r.size)
        .unwrap_or(Size::Medium);
    SheetFall {
        roll: LandingRoll {
            stamina_leads: stamina > dexterity,
            attribute,
            athletics,
            gymnastics,
            pool: pool(attribute, skill),
            lower_skill: athletics.min(gymnastics),
            spark: spark_in_roll(spark, skill),
            armor_penalty: n.armor.penalty,
            shield_penalty: n.hands.penalty,
        },
        rows: FALL_HEIGHTS
            .into_iter()
            .filter_map(|height_cm| {
                Some(FallRow {
                    height_cm,
                    difficulty: difficulty(height_cm)?,
                    damage: size_damage(full_damage(height_cm), size),
                })
            })
            .collect(),
        absorbed: spark_absorption(whole(spark)),
    }
}

/// O intervalo do cortejo: os dias da base, o multiplicador da faixa da Raça e o produto.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Courtship {
    pub base_days: f64,
    pub multiplier: f64,
    pub days: f64,
}

/// `None` sem Raça, com a Raça sem `longevidade` ou com uma faixa que as regras não têm.
pub fn courtship(t: &SheetTables, sheet: &Value) -> Option<Courtship> {
    let read = for_reading(&t.catalog, sheet);
    let band = t.ancestry(read.get("raca"))?.longevity.as_deref()?;
    let rule = &t.rules.actions.as_ref()?.courtship;
    let multiplier = rule.by_band.get(band)?.multiplier;
    Some(Courtship {
        base_days: rule.base_days,
        multiplier,
        days: rule.base_days * multiplier,
    })
}
