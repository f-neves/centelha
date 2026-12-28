//! Leitura e validação do conteúdo e dos dados de `content/`.
//!
//! Os JSON de `content/data` têm as chaves em português (vêm da fonte do
//! conteúdo). Os tipos daqui usam nomes em inglês, pelo `GLOSSARY.md`, e a
//! tradução acontece na leitura, com `serde(rename)`. O JSON nunca é reescrito.
//!
//! A leitura a partir de texto (`parse_*`) funciona em WebAssembly. A leitura a
//! partir de pasta (`load_*`) existe só no nativo.

// Etapa 3 dos lints (ADR 0008): o grupo `pedantic` do clippy vale neste crate,
// com as quatro lints que a ADR deixa de fora. O grupo é ligado aqui porque o
// `[lints] workspace = true` do Cargo.toml não aceita acréscimo por crate.
#![deny(clippy::pedantic)]
#![allow(
    clippy::module_name_repetitions,
    clippy::missing_errors_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use
)]

pub mod ancestry;
pub mod arcane;
pub mod armor;
pub mod arts;
pub mod attributes;
pub mod bestiary;
pub mod bestiary_ids;
pub mod bestiary_images;
mod catalog_item;
pub mod chapters;
pub mod craft;
mod damage_mode;
pub mod difficulty;
pub mod editor_data;
pub mod effects;
pub mod element_vocab;
mod error;
pub mod glossary;
mod json;
pub mod levels;
pub mod markers;
pub mod paths;
pub mod reward;
pub mod rules;
pub mod shields;
pub mod skills;
pub mod techniques;
pub mod virtues;
pub mod weapons;

#[cfg(not(target_arch = "wasm32"))]
pub use ancestry::load_ancestries;
pub use ancestry::{Ancestry, parse_ancestries};
pub use arcane::{
    DetourNumbers, ImprovisationCost, ManifestationNumbers, Node, SideState, StretchRow,
};
#[cfg(not(target_arch = "wasm32"))]
pub use armor::load_armors;
pub use armor::{Armor, ArmorSoak, ArmorStats, parse_armors};
#[cfg(not(target_arch = "wasm32"))]
pub use arts::load_arts;
pub use arts::{Art, parse_arts};
#[cfg(not(target_arch = "wasm32"))]
pub use attributes::load_attributes;
pub use attributes::{Attribute, parse_attributes};
#[cfg(not(target_arch = "wasm32"))]
pub use bestiary::load_bestiary;
pub use bestiary::{Creature, parse_creature};
#[cfg(not(target_arch = "wasm32"))]
pub use bestiary_ids::load_old_ids;
pub use bestiary_ids::{OldIds, parse_old_ids};
#[cfg(not(target_arch = "wasm32"))]
pub use bestiary_images::load_bestiary_images;
pub use bestiary_images::{
    BestiaryImages, CreatureImage, CreatureImages, ImageSex, parse_bestiary_images,
};
pub use catalog_item::Price;
#[cfg(not(target_arch = "wasm32"))]
pub use chapters::load_chapters;
pub use chapters::{Chapter, parse_chapter};
pub use damage_mode::DamageMode;
#[cfg(not(target_arch = "wasm32"))]
pub use difficulty::load_difficulty;
pub use difficulty::{DifficultyStep, parse_difficulty};
#[cfg(not(target_arch = "wasm32"))]
pub use effects::load_effects;
pub use effects::{Effect, parse_effects};
#[cfg(not(target_arch = "wasm32"))]
pub use element_vocab::load_element_vocabulary;
pub use element_vocab::{ElementGroup, ElementVocabulary, parse_element_vocabulary};
pub use error::DataError;
#[cfg(not(target_arch = "wasm32"))]
pub use glossary::load_glossary;
pub use glossary::{GlossaryEntry, parse_glossary};
pub use levels::LevelText;
pub use markers::{
    MarkerArt, MarkerBlocks, MarkerTechnique, parse_marker_arts, parse_marker_techniques,
};
#[cfg(not(target_arch = "wasm32"))]
pub use markers::{load_marker_blocks, marker_blocks};
#[cfg(not(target_arch = "wasm32"))]
pub use paths::load_paths;
pub use paths::parse_paths;
pub use reward::{
    ChallengeRow, Copper, IncomeBand, Job, Multiplier, RewardParams, Rounding, SkillRow,
    parse_income, parse_reward_params,
};
#[cfg(not(target_arch = "wasm32"))]
pub use reward::{load_income, load_reward_params};
pub use rules::{
    Rules, SheetRules, StrainRules, SummaryDerived, SummaryRules, parse_rules, parse_sheet_rules,
    parse_summary_rules,
};
#[cfg(not(target_arch = "wasm32"))]
pub use rules::{load_rules, load_strain};
#[cfg(not(target_arch = "wasm32"))]
pub use rules::{sheet_rules_json, summary_rules_json};
#[cfg(not(target_arch = "wasm32"))]
pub use shields::load_shields;
pub use shields::{FastProjectile, Shield, ShieldStats, parse_shields};
pub use skills::{SecondarySkill, Skill, parse_secondary_skills, parse_skills};
#[cfg(not(target_arch = "wasm32"))]
pub use skills::{load_secondary_skills, load_skills};
#[cfg(not(target_arch = "wasm32"))]
pub use techniques::load_techniques;
pub use techniques::{Technique, parse_techniques};
#[cfg(not(target_arch = "wasm32"))]
pub use virtues::load_virtues;
pub use virtues::{Virtue, parse_virtues};
#[cfg(not(target_arch = "wasm32"))]
pub use weapons::load_weapons;
pub use weapons::{AttackMode, RangeBand, Weapon, WeaponStats, parse_weapons};
