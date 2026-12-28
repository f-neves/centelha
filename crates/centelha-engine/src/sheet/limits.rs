//! Os limites que o Mestre põe na criação (`mesas.limites_criacao`): o livro não tem limite próprio na criação, e a
//! ficha só avisa do que passa do que o Mestre pôs. Nada aqui muda a ficha nem trava uma bolinha.

use serde_json::Value;

use super::editor::EditorTables;
use super::traits::{TraitKind, racial_floor_bonus, trait_value};
use crate::js;

/// Até onde o Mestre deixou cada trilha ir. O que falta não tem limite; `0` é limite de verdade.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MasterLimits {
    pub attribute: Option<u32>,
    /// Vale para a primária e para a Secundária.
    pub skill: Option<u32>,
    pub spark: Option<u32>,
}

impl MasterLimits {
    /// O objeto do banco (`{"atributo", "habilidade", "centelha"}`). O que não for inteiro não limita nada.
    pub fn from_json(v: &Value) -> Self {
        let at = |k: &str| v.get(k)?.as_u64().and_then(|n| u32::try_from(n).ok());
        Self {
            attribute: at("atributo"),
            skill: at("habilidade"),
            spark: at("centelha"),
        }
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }

    fn of(self, kind: TraitKind) -> Option<(&'static str, u32)> {
        let (name, limit) = match kind {
            TraitKind::Attribute => ("Atributo", self.attribute),
            TraitKind::Skill | TraitKind::Secondary => ("Habilidade", self.skill),
            TraitKind::Spark => ("Centelha", self.spark),
            _ => return None,
        };
        limit.map(|n| (name, n))
    }

    /// Por que a trilha passa do limite, ou `None` se ela cabe. O ponto que a Raça dá ao Atributo soma ao limite; o que
    /// ela tira não o baixa.
    pub fn warning(
        self,
        t: &EditorTables,
        sheet: &Value,
        kind: TraitKind,
        key: &str,
    ) -> Option<String> {
        let (name, limit) = self.of(kind)?;
        let racial = if kind == TraitKind::Attribute {
            racial_floor_bonus(t, sheet, key)
        } else {
            0.0
        };
        if trait_value(sheet, kind, key) <= f64::from(limit) + racial {
            return None;
        }
        let racial = if racial > 0.0 {
            format!(", e a Raça soma {}", js::number_to_string(racial))
        } else {
            String::new()
        };
        Some(format!("O Mestre pôs {name} até {limit}{racial}"))
    }
}
