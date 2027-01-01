//! A ficha do jogador: a forma gravada e a de leitura, o equipamento com o
//! item inteiro, e os números que a ficha, a mesa e o Grid mostram.
//!
//! Port de `equip.ts` e `ficha-formato.ts` (um módulo só: no TypeScript os
//! dois se importam), do miolo de `motor.ts` que serve ao personagem
//! (`numerosPersonagem`, `conjuntoPersonagem`, `combatePersonagem`) e de
//! `resumoFicha`/`resumoParaBanco` (`mesa-ficha.ts`). O Quase-Acerto
//! inteiro (`quase-acerto.ts`), os textos curtos do equipamento e a troca de
//! ids de arma da ficha gravada (`migrarRefsDeArma`) vêm junto.
//!
//! A ficha entra como `serde_json::Value`, como o TypeScript a trata: é dado
//! do jogador, gravado no banco em formas de várias épocas, com chaves que o
//! motor não conhece e que têm de voltar intactas na gravação. As regras do
//! JavaScript sobre valor ausente, `null`, falso e texto (`||`, `??`,
//! `Number()`, `String()`) estão em `value`. Os números de saída são tipados.
//!
//! Quem confere é o teste de paridade contra `tests/parity/sheets.json`.

mod actions;
mod armor_bags;
mod arsenal;
mod arts;
mod craft;
mod derived_terms;
mod editor;
mod equip;
mod format;
mod hands;
mod limits;
mod migrate;
mod near_miss;
mod normalize;
mod numbers;
mod panel;
mod pgr;
mod photo;
mod strength;
mod text;
mod traits;
pub(crate) mod value;

use std::collections::HashMap;

use centelha_data::{Ancestry, SheetRules};
use serde_json::Value;

pub use actions::{Courtship, FallRow, LandingRoll, SheetFall, courtship, sheet_fall};
pub use armor_bags::{
    AbsorptionPanel, ArmorPieceNumbers, absorption_panel, add_armor, add_bag_row, armor_piece,
    armor_piece_numbers, penalty_text, piece_by_key, remove_armor, remove_bag_row, rename_armor,
    rename_bag, set_bag_cell, set_bag_total, toggle_armor_worn, worn_armor_pieces,
};
pub use arsenal::{
    EditTarget, PieceGroup, activate_set, add_set, add_to_arsenal, clean_arsenal,
    custom_piece_note, differs_from_origin, edit_piece_field, edit_target, is_custom_piece,
    is_custom_ref, is_two_handed_item, item_fields, parse_field_input, piece_name, piece_role,
    remove_from_arsenal, remove_set, rename_arsenal_piece, reorder, reset_piece, same_field,
    set_hand_piece, show_field, write_piece_field,
};
pub use arts::{
    ArtLine, ArtPopup, EffectCard, EffectGroup, EffectPopup, EffectsBody, Flavor, GroupSummary,
    PopupParameter, ShortParameter, art_level, art_lines, art_name, art_popup, art_print_lines,
    arts_reached, effect_card, effect_groups, effect_popup, effects_body, short_parameters,
    short_parameters_text,
};
pub use craft::{CraftChoice, CraftReach, CraftRow, CraftWay, craft_rows, craft_time};
pub use derived_terms::{
    BattleTerms, BlockTerms, DashTerms, DerivedTerms, DodgeTerms, EnergyTerms, HandDefense,
    HitPointTerms, InitiativeTerms, ManaTerms, MentalDefenseTerms, MovementTerms, NAMELESS_HAND,
    RunTerms, RunningJumpTerms, SoakTerms, SocialDefenseTerms, SparkTerm, StandingJumpTerms,
    SwimTerms, VerticalJumpTerms, derived_terms, one_decimal,
};
pub use editor::{
    ABOVE_SPARK, EditorCatalogs, EditorTables, FREE_SECONDARY, FRESH_BUDGET, MAX_SPARK_LEVEL,
    PenalizedMovement, SUPERNATURAL_EXTRA_XP, Specialty, SpentXp, TechniqueStatus, attribute_floor,
    change_ancestry, clamp_specialties, effects_in_reach, fresh_sheet, half_movement_penalty,
    lit_sheet, mass_chosen, natural_cap, penalized_movement, specialty_cap, spent_xp,
    technique_status, trait_cap,
};
pub use equip::{
    ARMOR_EDIT_FIELDS, Catalog, EditField, FieldKind, HandRole, ItemKind, PieceKind,
    SHIELD_EDIT_FIELDS, WEAPON_EDIT_FIELDS, WEAPON_MORE_FIELDS, edit_field_base, flatten_item,
    is_fast_projectile, piece_kind, write_edit_field,
};
pub use format::{for_reading, for_saving, is_saved_form};
pub use hands::{
    DualAttack, DualAttackHand, dual_attack, dual_attack_from, dual_damage_text, piece_for,
    pool_text,
};
pub use limits::MasterLimits;
pub use migrate::{WEAPON_RENAMES, migrate_weapon_refs};
pub use near_miss::{
    ArmorNearMiss, AttackOutcome, Graze, NearMissAttacker, NearMissOutcome, NearMissTarget,
    WeaponNearMiss, attack_outcome, encounter_near_miss, grazes, missed_by,
};
pub use normalize::{FloorRaise, Normalized, normalize_sheet, safe_uid};
pub use numbers::{
    ArmorStack, ArtLevel, CombatSummary, DamageVersion, DbSummary, DualWield, HandItem, HandKind,
    HandSet, Initiative, Movement, NearMiss, Passive, SheetNumbers, SheetSummary, Step,
    active_hand_set, attack_damage_text, attack_text, average_damage_of_expr, combat_summary,
    db_summary, hand_item, hand_set, movement, other_use_hands, player_mass, sheet_numbers,
    sheet_numbers_read, sheet_summary, sheet_summary_read, stack_armor, swim_with_armor,
};
pub use panel::{
    ArmorBlocks, AttackPool, CombatPanel, CombatTiming, Damage, DamageLine, FastProjectile,
    ItemOption, ModeLine, OtherUseAttack, SOAK_CATEGORIES, SetSummary, ShieldBlocks, SoakCategory,
    UNKNOWN_MODE_ORDER, WeaponBlocks, WeaponLast, armor_blocks, combat_panel,
    combat_panel_from_catalog, damage_mode_name, damage_mode_order, item_options,
    item_options_from_catalog, set_summary, shield_blocks, weapon_blocks,
};
pub use pgr::{
    ExtraLine, OtherUseLine, extra_lines, other_use, other_use_line, sheet_anatomy,
    sheet_anatomy_from_catalog, sheet_book_row, sheet_flurry_cap, sheet_flurry_cap_from_catalog,
    sheet_time_class,
};
pub use photo::{
    PhotoFrame, PhotoPlacement, ZOOM_MAX, photo_frame, photo_placement, photo_zoom,
    reset_photo_frame, set_photo_zoom, set_piece_version,
};
pub use strength::{
    LoadBand, StrengthNumbers, bag_weight, carried_load, chart_min_weight, current_load,
    load_bands, load_speed_fraction, overhead_lift, penalized_speed, piece_weight, short_number,
    speed_table_weights, speed_under_load, strength_numbers, throw_cap, throw_range, throw_reserve,
    throw_table_weights, weight_from_text,
};
pub use text::{armor_stats, damage_text, shield_stats, signed_number, weapon_stats};
pub use traits::{
    SpecialtyScope, TraitKind, add_named_background, add_specialty, click_dot, close_specialties,
    effective_appearance, free_secondary_name, is_free_secondary, named_instance, open_specialties,
    racial_appearance_mod, racial_cap_bonus, racial_floor_bonus, remove_named_background,
    remove_specialty, rename_named_background, rename_specialty, set_body_mass, set_budget,
    set_free_secondary_name, set_identity_field, set_specialty_level, set_trait, specialty_count,
    specialty_skill_level, step_trait, toggle_effect, toggle_technique, trait_floor, trait_value,
};

/// Erro ao montar as tabelas da ficha.
#[derive(Debug, Clone, PartialEq)]
pub enum SheetError {
    /// O arquivo do catálogo não é uma lista.
    CatalogNotList(&'static str),
    /// O texto do catálogo não é JSON.
    CatalogJson { file: &'static str, reason: String },
}

impl std::fmt::Display for SheetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SheetError::CatalogNotList(file) => {
                write!(f, "{file}: o catálogo precisa ser uma lista")
            }
            SheetError::CatalogJson { file, reason } => write!(f, "{file}: {reason}"),
        }
    }
}

impl std::error::Error for SheetError {}

/// O que as contas da ficha leem: as regras, as Raças e o catálogo de
/// equipamento.
#[derive(Debug, Clone)]
pub struct SheetTables {
    rules: SheetRules,
    ancestries: HashMap<String, Ancestry>,
    /// Os ids na ordem do arquivo (uma vez cada).
    ancestry_order: Vec<String>,
    catalog: Catalog,
}

impl SheetTables {
    /// Monta as tabelas. A Raça repetida fica com a última (como o
    /// `Object.fromEntries` do TypeScript).
    pub fn new(rules: impl Into<SheetRules>, ancestries: Vec<Ancestry>, catalog: Catalog) -> Self {
        let mut ancestry_order: Vec<String> = Vec::new();
        for a in &ancestries {
            if !ancestry_order.contains(&a.id) {
                ancestry_order.push(a.id.clone());
            }
        }
        let ancestries = ancestries.into_iter().map(|a| (a.id.clone(), a)).collect();
        SheetTables {
            rules: rules.into(),
            ancestries,
            ancestry_order,
            catalog,
        }
    }

    pub fn rules(&self) -> &SheetRules {
        &self.rules
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// As Raças na ordem do arquivo (a do seletor da ficha), cada id uma vez, com
    /// a última Raça repetida (como `Object.values(RACA)`).
    pub fn ancestries(&self) -> impl Iterator<Item = &Ancestry> {
        self.ancestry_order
            .iter()
            .filter_map(|id| self.ancestries.get(id))
    }

    /// A Raça pelo valor de `raca` na ficha (`RACA[S.raca]`).
    pub fn ancestry_of(&self, raca: &Value) -> Option<&Ancestry> {
        self.ancestry(Some(raca))
    }

    fn ancestry(&self, raca: Option<&Value>) -> Option<&Ancestry> {
        self.ancestries.get(&value::property_key(raca))
    }
}
