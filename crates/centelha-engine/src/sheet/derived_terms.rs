//! Os termos de cada Derivado da ficha, para o balão que mostra a conta (o
//! `data-calc` do `renderDerived` do site atual, `src/lib/ficha-engine.ts`). O motor
//! entrega os números (cada traço com o valor, cada parcela que a frase escreve, as
//! penalidades e o resultado); a tela monta a frase. Os resultados são os mesmos
//! números do [`sheet_numbers_read`] e do [`movement`], bit a bit.
//!
//! As constantes que a frase escreve (`×2`, `÷ 4`, `1 +`) são texto da tela: o site
//! atual as escreve na frase, e aqui elas não entram.

use serde_json::Value;

use super::SheetTables;
use super::format::for_reading;
use super::numbers::{hp_line, movement, sheet_numbers_read, swim_with_armor};
use super::traits::{TraitKind, trait_value};
use crate::creature::spark_in_roll;
use crate::js;

/// O bônus de Centelha de uma Defesa, como a frase o escreve: `Centelha {bonus}
/// (2×mín({spark}, {skill}))`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SparkTerm {
    pub spark: f64,
    /// A Habilidade que entra no `mín`.
    pub skill: f64,
    /// `2 × mín(Centelha, Habilidade)`, nunca negativo.
    pub bonus: f64,
}

impl SparkTerm {
    fn new(spark: f64, skill: f64) -> Self {
        SparkTerm {
            spark,
            skill,
            bonus: spark_in_roll(spark, skill),
        }
    }
}

/// Pontos de Vida: `base + Vigor × mult` e, na Raça com Vitalidade, `+ Vigor` de novo.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitPointTerms {
    pub base: f64,
    pub stamina: f64,
    pub stamina_mult: f64,
    /// A Raça tem Vitalidade: a frase soma o Vigor outra vez.
    pub vitality: bool,
    pub total: f64,
}

/// Esquiva: `(Destreza + Esquiva)×mult + Centelha − Armadura − Escudo`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DodgeTerms {
    pub dexterity: f64,
    pub dodge_skill: f64,
    pub spark: SparkTerm,
    /// A Penalidade da armadura (0 quando não há).
    pub armor_penalty: f64,
    /// A Penalidade do escudo e das mãos (0 quando não há).
    pub shield_penalty: f64,
    pub total: f64,
}

/// O texto que a fonte escreve no lugar do nome de uma peça da mão sem nome (`nomeMao` de `ficha-engine.ts`:
/// `it?.nome || 'a peça da mão'`): a conta da Defesa, o "Conjunto em uso" e o "Ataque:" não escrevem `undefined`.
pub const NAMELESS_HAND: &str = "a peça da mão";

/// O que uma mão soma à Defesa (a arma ou o escudo, pelo nome).
#[derive(Debug, Clone, PartialEq)]
pub struct HandDefense {
    /// O nome do item como a fonte o guarda (`None` quando falta); veja `HandItem::name`.
    pub name: Option<Value>,
    /// O que a frase escreve (`nomeMao`): o nome, ou [`NAMELESS_HAND`] se o valor do nome é falso.
    pub display_name: String,
    pub defense: f64,
}

/// Bloqueio: `(Destreza + Bloqueio)×mult + Centelha ± o que as mãos somam − Armadura`.
#[derive(Debug, Clone, PartialEq)]
pub struct BlockTerms {
    pub dexterity: f64,
    pub block_skill: f64,
    pub spark: SparkTerm,
    /// A mão hábil e a inábil que somam Defesa (as de Defesa 0 não entram).
    pub hands: Vec<HandDefense>,
    pub armor_penalty: f64,
    pub total: f64,
}

/// Defesa Social: `(Compostura + Sociabilidade)×mult + Centelha`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SocialDefenseTerms {
    pub composure: f64,
    pub socializing: f64,
    pub spark: SparkTerm,
    pub total: f64,
}

/// Defesa Mental: `Raciocínio + Integridade + Vontade + Centelha`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MentalDefenseTerms {
    pub wits: f64,
    pub integrity: f64,
    pub willpower: f64,
    pub spark: SparkTerm,
    pub total: f64,
}

/// Absorção de Impacto, Corte e Perfuração, e o Nível da armadura.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoakTerms {
    pub stamina: f64,
    pub spark: f64,
    /// O que a armadura soma a cada tipo.
    pub armor_impact: f64,
    pub armor_cut: f64,
    pub armor_pierce: f64,
    pub impact: f64,
    pub cut: f64,
    pub pierce: f64,
    /// O Nível de Resistência à Perfuração da armadura.
    pub pierce_level: f64,
}

/// Energia: `(Vigor + Compostura + Raciocínio + Vontade) ÷ 2 + Centelha×2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnergyTerms {
    pub stamina: f64,
    pub composure: f64,
    pub wits: f64,
    pub willpower: f64,
    pub spark: f64,
    pub total: f64,
}

/// Mana: `Centelha×2 + Vontade`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ManaTerms {
    pub spark: f64,
    pub willpower: f64,
    pub total: f64,
}

/// Iniciativa: `1d6 + Raciocínio + Prontidão`.
#[derive(Debug, Clone, PartialEq)]
pub struct InitiativeTerms {
    pub wits: f64,
    pub alertness: f64,
    /// O que se soma ao dado.
    pub bonus: f64,
    /// O valor que a ficha mostra (`1d6 + 6`).
    pub text: String,
}

/// Os deslocamentos e os saltos, com a fração da Raça e a meia Penalidade.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MovementTerms {
    /// A fração da Raça (`1` sem baixa estatura); a frase a escreve quando não é 1.
    pub fraction: f64,
    /// A Penalidade física: a da armadura mais a do escudo.
    pub penalty: f64,
    /// A meia Penalidade (arredondada para baixo), que desconta nas medidas em metros.
    pub half_penalty: f64,
    pub battle: BattleTerms,
    pub dash: DashTerms,
    pub run: RunTerms,
    pub swim: SwimTerms,
    pub vertical_jump: VerticalJumpTerms,
    pub standing_jump: StandingJumpTerms,
    pub running_jump: RunningJumpTerms,
}

/// Deslocamento de Batalha (m/Tick): `2 + (Destreza + Atletismo) ÷ 4`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BattleTerms {
    pub dexterity: f64,
    pub athletics: f64,
    pub result: f64,
}

/// Velocidade de Arranque (m/s): `2 + Força ÷ 4 + Atletismo ÷ 4 + Destreza ÷ 2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DashTerms {
    pub strength: f64,
    pub athletics: f64,
    pub dexterity: f64,
    pub result: f64,
}

/// Velocidade de Corrida (m/s): `4 + Destreza × ¾ + Atletismo ÷ 2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunTerms {
    pub dexterity: f64,
    pub athletics: f64,
    pub result: f64,
}

/// Velocidade de Natação (m/s): `0,5 + Vigor × 0,15 + (Atletismo + Natação) ÷ 12`, de uma
/// casa decimal, menos 40% por ponto da meia Penalidade (`result` vem sem arredondar de
/// novo; a linha o arredonda a uma casa para mostrar).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwimTerms {
    pub stamina: f64,
    pub athletics: f64,
    pub swimming: f64,
    pub result: f64,
}

/// Salto Vertical (cm): `Força×20 + Atletismo×10 + Destreza×4 + Centelha×50`, com a
/// Penalidade ×10 descontada do resultado (a frase não a escreve).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalJumpTerms {
    pub strength: f64,
    pub athletics: f64,
    pub dexterity: f64,
    pub spark: f64,
    pub result: f64,
}

/// Salto Horizontal parado (m): `(Força + Atletismo + Centelha) ÷ 2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StandingJumpTerms {
    pub strength: f64,
    pub athletics: f64,
    pub spark: f64,
    pub result: f64,
}

/// Salto Horizontal correndo (m): `Vel. de Corrida + Atletismo ÷ 2 + Centelha`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunningJumpTerms {
    pub athletics: f64,
    pub spark: f64,
    pub result: f64,
}

/// Os termos de todos os Derivados da ficha.
#[derive(Debug, Clone, PartialEq)]
pub struct DerivedTerms {
    pub hit_points: HitPointTerms,
    pub dodge: DodgeTerms,
    pub block: BlockTerms,
    pub social_defense: SocialDefenseTerms,
    pub mental_defense: MentalDefenseTerms,
    pub soak: SoakTerms,
    pub energy: EnergyTerms,
    pub mana: ManaTerms,
    pub initiative: InitiativeTerms,
    pub movement: MovementTerms,
}

/// Os traços que os Derivados leem, de uma vez.
struct Traits {
    stamina: f64,
    dexterity: f64,
    athletics: f64,
    strength: f64,
    composure: f64,
    wits: f64,
    spark: f64,
    willpower: f64,
    integrity: f64,
    swimming: f64,
}

impl Traits {
    fn read(sheet: &Value) -> Self {
        let attr = |k: &str| trait_value(sheet, TraitKind::Attribute, k);
        let skill = |k: &str| trait_value(sheet, TraitKind::Skill, k);
        Traits {
            stamina: attr("vigor"),
            dexterity: attr("destreza"),
            athletics: skill("atletismo"),
            strength: attr("forca"),
            composure: attr("compostura"),
            wits: attr("raciocinio"),
            spark: trait_value(sheet, TraitKind::Spark, "centelha"),
            willpower: trait_value(sheet, TraitKind::Willpower, ""),
            integrity: skill("integridade"),
            swimming: trait_value(sheet, TraitKind::Secondary, "natacao"),
        }
    }
}

/// O `f1` do `renderDerived`: o número a uma casa decimal, com vírgula
/// (`String(Math.round(n * 10) / 10).replace('.', ',')`).
pub fn one_decimal(n: f64) -> String {
    js::number_to_string(js::round(n * 10.0) / 10.0).replace('.', ",")
}

/// Os termos dos Derivados da ficha (`renderDerived`). Aceita as duas formas da ficha.
pub fn derived_terms(t: &SheetTables, sheet: &Value) -> DerivedTerms {
    let read = for_reading(&t.catalog, sheet);
    let n = sheet_numbers_read(t, &read);
    let tr = Traits::read(&read);
    let skill = |k: &str| trait_value(&read, TraitKind::Skill, k);
    let arm = n.armor;
    let (hp_base, hp_mult, _) = hp_line(t, read.get("raca"), tr.stamina);

    let hands = [&n.hands.main_hand, &n.hands.off_hand]
        .into_iter()
        .filter(|h| h.defense != 0.0 && !h.defense.is_nan())
        .map(|h| HandDefense {
            name: h.name.clone(),
            display_name: h.display_name.clone(),
            defense: h.defense,
        })
        .collect();

    DerivedTerms {
        hit_points: HitPointTerms {
            base: hp_base,
            stamina: tr.stamina,
            stamina_mult: hp_mult,
            vitality: is_vitality(t, &read),
            total: n.hp,
        },
        dodge: DodgeTerms {
            dexterity: tr.dexterity,
            dodge_skill: skill("esquiva"),
            spark: SparkTerm::new(tr.spark, skill("esquiva")),
            armor_penalty: arm.penalty,
            shield_penalty: n.hands.penalty,
            total: n.dodge,
        },
        block: BlockTerms {
            dexterity: tr.dexterity,
            block_skill: skill("bloqueio"),
            spark: SparkTerm::new(tr.spark, skill("bloqueio")),
            hands,
            armor_penalty: arm.penalty,
            total: n.block,
        },
        social_defense: SocialDefenseTerms {
            composure: tr.composure,
            socializing: skill("sociabilidade"),
            spark: SparkTerm::new(tr.spark, skill("sociabilidade")),
            total: n.social_defense,
        },
        mental_defense: MentalDefenseTerms {
            wits: tr.wits,
            integrity: tr.integrity,
            willpower: tr.willpower,
            spark: SparkTerm::new(tr.spark, tr.integrity),
            total: n.mental_defense,
        },
        soak: SoakTerms {
            stamina: tr.stamina,
            spark: tr.spark,
            armor_impact: arm.soak.impact,
            armor_cut: arm.soak.cut,
            armor_pierce: arm.soak.pierce,
            impact: n.soak.impact,
            cut: n.soak.cut,
            pierce: n.soak.pierce,
            pierce_level: arm.pierce_level,
        },
        energy: EnergyTerms {
            stamina: tr.stamina,
            composure: tr.composure,
            wits: tr.wits,
            willpower: tr.willpower,
            spark: tr.spark,
            total: n.energy,
        },
        mana: ManaTerms {
            spark: tr.spark,
            willpower: tr.willpower,
            total: n.mana,
        },
        initiative: InitiativeTerms {
            wits: tr.wits,
            alertness: skill("prontidao"),
            bonus: n.initiative.bonus,
            text: n.initiative.text,
        },
        movement: movement_terms(t, &read, &tr, arm.penalty + n.hands.penalty),
    }
}

/// Os deslocamentos e os saltos: o `movement` do motor, menos a meia Penalidade (em
/// metros) ou dez vezes ela (o salto vertical, em cm); a Natação perde 40% por ponto dela.
fn movement_terms(t: &SheetTables, read: &Value, tr: &Traits, penalty: f64) -> MovementTerms {
    let fraction = t
        .ancestry_of(read.get("raca").unwrap_or(&Value::Null))
        .and_then(|a| a.movement_fraction)
        .unwrap_or(1.0);
    let dz = movement(
        t,
        |k| match k {
            "forca" => Some(tr.strength),
            "destreza" => Some(tr.dexterity),
            "atletismo" => Some(tr.athletics),
            "centelha" => Some(tr.spark),
            "vigor" => Some(tr.stamina),
            "natacao" => Some(tr.swimming),
            _ => None,
        },
        fraction,
    );
    let half = (penalty / 2.0).floor();
    let metric = |v: f64| js::max(0.0, v - half);
    MovementTerms {
        fraction,
        penalty,
        half_penalty: half,
        battle: BattleTerms {
            dexterity: tr.dexterity,
            athletics: tr.athletics,
            result: metric(dz.battle),
        },
        dash: DashTerms {
            strength: tr.strength,
            athletics: tr.athletics,
            dexterity: tr.dexterity,
            result: metric(dz.dash),
        },
        run: RunTerms {
            dexterity: tr.dexterity,
            athletics: tr.athletics,
            result: metric(dz.run),
        },
        swim: SwimTerms {
            stamina: tr.stamina,
            athletics: tr.athletics,
            swimming: tr.swimming,
            result: swim_with_armor(t, dz.swim, half),
        },
        vertical_jump: VerticalJumpTerms {
            strength: tr.strength,
            athletics: tr.athletics,
            dexterity: tr.dexterity,
            spark: tr.spark,
            result: js::max(0.0, dz.vertical_jump - half * 10.0),
        },
        standing_jump: StandingJumpTerms {
            strength: tr.strength,
            athletics: tr.athletics,
            spark: tr.spark,
            result: metric(dz.standing_jump),
        },
        running_jump: RunningJumpTerms {
            athletics: tr.athletics,
            spark: tr.spark,
            result: metric(dz.running_jump),
        },
    }
}

/// A Raça tem Vitalidade (o Vigor conta duas vezes no PV), mesmo com Vigor 0.
fn is_vitality(t: &SheetTables, read: &Value) -> bool {
    t.ancestry_of(read.get("raca").unwrap_or(&Value::Null))
        .is_some_and(centelha_data::Ancestry::adds_stamina_to_hp)
}
