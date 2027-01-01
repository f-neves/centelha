//! O painel de combate e o dos conjuntos de mãos, em dados (port do que
//! `renderCombate`, `statsConj`, `linhaPGR`, `statsBlocos`, `statsBlocosEscudo`,
//! `statsBlocosArmadura` e `optsItens` de `src/lib/ficha-engine.ts` escrevem em
//! HTML), mais as três tabelas de nomes do `motor.ts` (`MODO_NOME`,
//! `MODO_ORDEM`, `SOAK_CATS`).
//!
//! O motor entrega o dado; as frases de regra ("Atacar abre a guarda: −2 no
//! Preparo...", "escudo pequeno demais...") são de quem desenha. Só entram aqui
//! os textos curtos que são o próprio número ou o nome do livro (o pool, o dano
//! de uma versão, o nome de um modo), como o `pool_text` e o `damage_text` já
//! faziam.
//!
//! A conta de cada linha já existia (`hand_set`, `sheet_numbers`,
//! `sheet_anatomy`, `extra_lines`, `weapon_stats`); aqui está a montagem.
//! Preparo, Golpe e Recuperação são só a leitura que a ficha já mostra (R19).
//!
//! Quem confere é o teste de paridade da ficha interativa.

use centelha_data::{DamageMode, Shield, Weapon};
use serde_json::Value;

use super::equip::Catalog;
use super::hands::{DualAttack, dual_attack, pool_text};
use super::numbers::{
    DamageVersion, HandItem, HandKind, HandSet, active_hand_set, attack_damage_text, attack_text,
    hand_set, other_use_hands, sheet_numbers_read,
};
use super::pgr::{
    ExtraLine, OtherUseLine, anatomy_with, catalog_class, extra_lines, flurry_cap_with, other_use,
    other_use_line,
};
use super::text::{damage_text, shield_stats, signed_number, weapon_stats};
use super::value::{self as jv, to_js_string, truthy};
use super::{SheetTables, for_reading};
use crate::js;
use crate::small_sort::stable_sort_by_small_key;
use crate::timeline::{self, TimeClass};

/// `x || 0` de um número: `NaN`, 0 e -0 dão 0.
fn or_zero(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 { 0.0 } else { x }
}

// ------------------------------------------------------------- as tabelas

/// `MODO_NOME`: o nome de cada modo de ataque.
pub fn damage_mode_name(mode: DamageMode) -> &'static str {
    match mode {
        DamageMode::Cut => "Cortante",
        DamageMode::Pierce => "Perfurante",
        DamageMode::Impact => "Impacto",
    }
}

/// `MODO_ORDEM`: a ordem em que os modos aparecem: Impacto, Cortante,
/// Perfurante.
pub fn damage_mode_order(mode: DamageMode) -> u8 {
    match mode {
        DamageMode::Impact => 0,
        DamageMode::Cut => 1,
        DamageMode::Pierce => 2,
    }
}

/// A posição de um modo que a tabela não conhece (`?? 9`).
pub const UNKNOWN_MODE_ORDER: u8 = 9;

/// Uma das três categorias de Absorção da armadura (`SoakCat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoakCategory {
    Impact,
    Cut,
    Pierce,
}

/// `SOAK_CATS`: as categorias na ordem de sempre: Impacto, Corte, Perfuração.
pub const SOAK_CATEGORIES: [SoakCategory; 3] = [
    SoakCategory::Impact,
    SoakCategory::Cut,
    SoakCategory::Pierce,
];

impl SoakCategory {
    /// A chave gravada (`impacto`, `corte`, `perfuracao`).
    pub fn id(self) -> &'static str {
        match self {
            SoakCategory::Impact => "impacto",
            SoakCategory::Cut => "corte",
            SoakCategory::Pierce => "perfuracao",
        }
    }
}

// ------------------------------------------------------- o dano e o pool

/// Uma linha do dano de uma versão da arma (`rot: NdN +bônus`).
#[derive(Debug, Clone, PartialEq)]
pub struct DamageLine {
    /// O rótulo da versão (`2 mãos`); vazio na versão comum.
    pub label: String,
    /// O dado da arma, em d6.
    pub dice: f64,
    /// O fixo da versão.
    pub bonus: f64,
}

impl DamageLine {
    /// O texto, como o painel o escreve: `1d6`, `1d6 +2`, `2 mãos: 1d6 −1`.
    pub fn text(&self) -> String {
        let label = if self.label.is_empty() {
            String::new()
        } else {
            format!("{}: ", self.label)
        };
        let bonus = if or_zero(self.bonus) == 0.0 {
            String::new()
        } else {
            format!(" {}", signed_number(self.bonus))
        };
        format!("{label}{}d6{bonus}", js::number_to_string(self.dice))
    }
}

/// O dano de uma arma por versão, ou "não causa dano".
#[derive(Debug, Clone, PartialEq)]
pub enum Damage {
    None,
    Lines(Vec<DamageLine>),
}

fn damage_of(weapon: &Value, versions: &[DamageVersion]) -> Damage {
    if truthy(weapon.get("semDano")) {
        return Damage::None;
    }
    let dice = jv::to_number(weapon.get("dado"));
    Damage::Lines(
        versions
            .iter()
            .map(|v| DamageLine {
                label: v.label.clone(),
                dice,
                bonus: v.bonus,
            })
            .collect(),
    )
}

/// O ataque do conjunto: o pool e o dano.
#[derive(Debug, Clone, PartialEq)]
pub struct AttackPool {
    pub dice: f64,
    pub roll_bonus: f64,
    pub flat: f64,
    pub damage: Damage,
}

impl AttackPool {
    /// O pool como o painel o escreve (`poolTxt`).
    pub fn pool(&self) -> String {
        pool_text(self.dice, self.roll_bonus, self.flat)
    }
}

// ---------------------------------------------------- o painel de combate

/// Um modo de dano da arma na linha "Modos".
#[derive(Debug, Clone, PartialEq)]
pub struct ModeLine {
    /// O modo; `None` quando o texto do catálogo não é um dos três.
    pub mode: Option<DamageMode>,
    /// O Nível de Perfuração do modo, quando ele tem.
    pub pierce_level: Option<f64>,
    /// O modo principal; o outro é o secundário (−2 de acerto e −1d6 de dano).
    pub primary: bool,
}

impl ModeLine {
    /// O nome do modo. Quando o modo não existe (`mode` é `None`) devolve
    /// `undefined`: é o texto que o JavaScript da fonte escreve ao ler
    /// `MODO_NOME` de um modo que a tabela não tem, mantido aqui só para a
    /// paridade. **A tela deve tratar `mode: None` por conta própria e não
    /// mostrar esse texto.**
    pub fn name(&self) -> &'static str {
        self.mode.map_or("undefined", damage_mode_name)
    }

    /// O texto: `Perfurante (N2)`, e ` *` no secundário.
    pub fn text(&self) -> String {
        let level = self.pierce_level.map_or(String::new(), |n| {
            format!(" (N{})", js::number_to_string(n))
        });
        format!(
            "{}{level}{}",
            self.name(),
            if self.primary { "" } else { " *" }
        )
    }
}

/// A anatomia da Velocidade que a ficha mostra: Preparo, Golpe e Recuperação.
/// Informativa (R19): só diz onde a arma é lenta.
#[derive(Debug, Clone, PartialEq)]
pub struct CombatTiming {
    pub windup: f64,
    pub blows: f64,
    pub recovery: f64,
    /// Os Ticks da Velocidade, repartidos entre os três.
    pub cycle: f64,
    /// Quantos golpes dá numa ação só (1 não tem rajada).
    pub flurry_cap: f64,
    /// As linhas do item extra que muda a arma.
    pub extras: Vec<ExtraLine>,
    /// A linha do outro uso da arma: a de mão arremessada, a azagaia na mão.
    pub other_use: Option<OtherUseLine>,
}

/// A jogada (`3d6+2 +2`) e o dano (`1d6 +1 (P)`, vazio na arma sem dano) do outro uso da arma.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtherUseAttack {
    pub roll: String,
    pub damage: String,
}

/// O que o escudo faz contra o projétil rápido (flecha, virote, bala de funda).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastProjectile {
    /// Sem escudo no conjunto: só Esquiva.
    NoShield,
    /// Há escudo hábil que bloqueia.
    ShieldBlocks,
    /// O escudo é pequeno demais: só Esquiva.
    ShieldTooSmall,
}

/// O painel de combate (`renderCombate`).
#[derive(Debug, Clone, PartialEq)]
pub struct CombatPanel {
    /// O nome do conjunto em uso: `Espada + Escudo`.
    pub set_name: String,
    pub weapon_name: String,
    /// A jogada tem dado (a fonte escreve "rola").
    pub rolls_dice: bool,
    pub attack: AttackPool,
    /// A Velocidade da arma.
    pub speed: f64,
    /// Os modos, ordenados; `None` na arma que não causa dano.
    pub modes: Option<Vec<ModeLine>>,
    /// Algum modo é secundário (para a legenda do asterisco).
    pub has_secondary: bool,
    pub timing: Option<CombatTiming>,
    /// A jogada e o dano do outro uso da arma (`timing.other_use`), nos textos que os números da peça levam.
    pub other_use: Option<OtherUseAttack>,
    /// A Defesa por Bloqueio; `None` na arma de longe.
    pub block: Option<f64>,
    pub fast_projectile: FastProjectile,
    pub weapon_notes: Option<String>,
    /// Os nomes das peças de armadura vestidas.
    pub armor_names: Vec<String>,
}

fn name_of(item: &HandItem) -> String {
    item.display_name.clone()
}

fn modes_of(weapon: &Value) -> Vec<ModeLine> {
    let raw: Vec<Value> = match weapon.get("modos") {
        Some(Value::Array(m)) => m.clone(),
        // sem `modos`: o modo único da arma, principal
        _ => vec![serde_json::json!({
            "tipo": weapon.get("tipoDano").cloned().unwrap_or(Value::Null),
            "perf": weapon.get("pen").cloned().unwrap_or(Value::Null),
            "principal": true,
        })],
    };
    let lines: Vec<ModeLine> = raw
        .iter()
        .map(|m| ModeLine {
            mode: m
                .get("tipo")
                .and_then(Value::as_str)
                .and_then(DamageMode::from_id),
            pierce_level: m
                .get("perf")
                .filter(|p| !p.is_null())
                .map(|p| jv::to_number(Some(p))),
            primary: truthy(m.get("principal")),
        })
        .collect();
    // estável: os modos iguais ficam na ordem do arquivo. Os modos vêm da ficha (o
    // `#p=` e o arquivo importado podem trazer milhares), então a ordenação é por
    // balde, O(n): a chave só vale 0, 1, 2 (os modos que se conhecem) ou 9 (o resto).
    stable_sort_by_small_key(lines, |l| {
        l.mode.map_or(UNKNOWN_MODE_ORDER, damage_mode_order)
    })
}

fn timing_of(
    t: &SheetTables,
    extras: &Value,
    weapon: &Value,
    class_of: &impl Fn(Option<&str>, Option<f64>, Option<&str>) -> TimeClass,
) -> Option<CombatTiming> {
    let rules = t.rules();
    let a = anatomy_with(rules, weapon, class_of);
    if a.cycle <= 1.0 {
        return None;
    }
    Some(CombatTiming {
        windup: a.windup,
        blows: a.blows,
        recovery: a.recovery,
        cycle: a.cycle,
        flurry_cap: flurry_cap_with(rules, weapon, class_of),
        extras: extra_lines(rules, extras, weapon),
        other_use: other_use_line(rules, weapon),
    })
}

/// `renderCombate`: o painel do conjunto em uso. `weapons` é o catálogo
/// tipado (a classe de tempo da arma) e `extras` o `armas-extras.json`.
/// A ficha entra na forma de leitura.
pub fn combat_panel(
    t: &SheetTables,
    weapons: &[Weapon],
    extras: &Value,
    sheet: &Value,
) -> CombatPanel {
    combat_panel_with(t, extras, sheet, &|name, ticks, explicit| {
        timeline::time_class(weapons, name, ticks, explicit)
    })
}

/// [`combat_panel`] lendo as armas só do `Catalog` achatado de `t` (a classe de
/// tempo da arma), sem o catálogo tipado: o mesmo painel, e a ilha da ficha não
/// precisa dos desserializadores de `Weapon`.
pub fn combat_panel_from_catalog(t: &SheetTables, extras: &Value, sheet: &Value) -> CombatPanel {
    combat_panel_with(t, extras, sheet, &|name, ticks, explicit| {
        timeline::time_class_with(explicit, catalog_class(&t.catalog, name), ticks)
    })
}

fn combat_panel_with(
    t: &SheetTables,
    extras: &Value,
    sheet: &Value,
    class_of: &impl Fn(Option<&str>, Option<f64>, Option<&str>) -> TimeClass,
) -> CombatPanel {
    let cj = active_hand_set(t, sheet);
    let act = hand_set(t, sheet, &cj);
    let w = &act.attack_weapon;
    let modes = (!truthy(w.get("semDano"))).then(|| modes_of(w));
    let shields: Vec<&HandItem> = [&act.main_hand, &act.off_hand]
        .into_iter()
        .filter(|i| i.kind == HandKind::Shield)
        .collect();
    let fast_projectile = if shields.is_empty() {
        FastProjectile::NoShield
    } else if shields.iter().any(|s| {
        truthy(
            s.vs_fast_projectile
                .as_ref()
                .and_then(|v| v.get("bloqueia")),
        )
    }) {
        FastProjectile::ShieldBlocks
    } else {
        FastProjectile::ShieldTooSmall
    };
    let read = for_reading(&t.catalog, sheet);
    let notes = w
        .get("notas")
        .filter(|n| truthy(Some(n)))
        .map(|n| to_js_string(Some(n)));
    CombatPanel {
        set_name: format!(
            "{}{}",
            name_of(&act.main_hand),
            if act.off_hand.kind == HandKind::Nothing {
                String::new()
            } else {
                format!(" + {}", name_of(&act.off_hand))
            }
        ),
        weapon_name: if truthy(w.get("nome")) {
            to_js_string(w.get("nome"))
        } else {
            super::derived_terms::NAMELESS_HAND.to_owned()
        },
        rolls_dice: act.dice > 0.0,
        attack: AttackPool {
            dice: act.dice,
            roll_bonus: act.roll_bonus,
            flat: act.flat,
            damage: damage_of(w, &act.versions),
        },
        speed: jv::to_number(w.get("ticks")),
        has_secondary: modes.as_ref().is_some_and(|m| m.iter().any(|l| !l.primary)),
        modes,
        timing: timing_of(t, extras, w, class_of),
        other_use: other_use(t.rules(), w)
            .and_then(|(_, other)| other_use_hands(sheet, &act, other))
            .map(|hands| OtherUseAttack {
                roll: attack_text(&hands),
                damage: attack_damage_text(&hands),
            }),
        block: (!act.ranged).then(|| sheet_numbers_read(t, &read).block),
        fast_projectile,
        weapon_notes: notes,
        armor_names: t
            .catalog
            .worn_armor_read(&read)
            .iter()
            .map(|p| to_js_string(p.get("nome")))
            .collect(),
    }
}

// ---------------------------------------------------- o painel dos conjuntos

/// O resumo de um conjunto de mãos (`statsConj` e `duplaConj`).
#[derive(Debug, Clone, PartialEq)]
pub struct SetSummary {
    pub attack: AttackPool,
    /// O que as mãos somam ao Bloqueio.
    pub defense: f64,
    /// A arma da hábil é de duas mãos: a inábil fica travada.
    pub off_hand_locked: bool,
    /// A Força que a arma pede e o braço não tem (`None` quando cumpre).
    pub strength_missing: Option<f64>,
    /// O ataque duplo, quando há segunda arma.
    pub dual: Option<DualAttack>,
}

/// `statsConj`: o resumo de um conjunto já calculado (`hand_set`).
pub fn set_summary(set: &HandSet) -> SetSummary {
    SetSummary {
        attack: AttackPool {
            dice: set.dice,
            roll_bonus: set.roll_bonus,
            flat: set.flat,
            damage: damage_of(&set.attack_weapon, &set.versions),
        },
        defense: set.hands_defense,
        off_hand_locked: super::arsenal::is_two_handed_item(&set.main_hand),
        strength_missing: (or_zero(set.strength_missing) != 0.0).then_some(set.strength_missing),
        dual: dual_attack(set),
    }
}

// ------------------------------------------------- os números de cada peça

/// O quarto bloco dos números da arma: a Efetiva (arma de longe), a
/// Distância (arma livre antiga com `distMax`) ou a Defesa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WeaponLast {
    /// `efetiva`, em metros.
    Effective(f64),
    /// `distMax`, em metros.
    MaxRange(f64),
    /// `defesaArma`.
    Defense(f64),
}

/// Os números de uma arma (`statsBlocos`).
#[derive(Debug, Clone, PartialEq)]
pub struct WeaponBlocks {
    pub speed: f64,
    pub accuracy: f64,
    /// O dano (`1d6+2`), ou `None` na arma que não causa dano.
    pub damage: Option<String>,
    pub last: WeaponLast,
}

/// `statsBlocos` de uma arma achatada.
pub fn weapon_blocks(w: &Value) -> WeaponBlocks {
    let n = |k: &str| or_zero(jv::to_number(w.get(k)));
    let last = if truthy(w.get("efetiva")) {
        WeaponLast::Effective(jv::to_number(w.get("efetiva")))
    } else if truthy(w.get("distMax")) {
        WeaponLast::MaxRange(jv::to_number(w.get("distMax")))
    } else {
        WeaponLast::Defense(n("defesaArma"))
    };
    WeaponBlocks {
        speed: jv::to_number(w.get("ticks")),
        accuracy: n("acerto"),
        damage: (!truthy(w.get("semDano"))).then(|| damage_text(w)),
        last,
    }
}

/// Os números de um escudo (`statsBlocosEscudo`).
#[derive(Debug, Clone, PartialEq)]
pub struct ShieldBlocks {
    /// A Defesa do escudo no corpo a corpo (`bloqCaC`).
    pub defense: f64,
    pub penalty: f64,
    /// Bloqueia projétil rápido com a mão hábil: o bônus (`Some(0)` bloqueia
    /// sem bônus).
    pub fast_projectile_bonus: Option<f64>,
}

/// `statsBlocosEscudo` de um escudo achatado.
pub fn shield_blocks(s: &Value) -> ShieldBlocks {
    let fast = s.get("vsProjetilRapido");
    ShieldBlocks {
        defense: or_zero(jv::to_number(s.get("bloqCaC"))),
        penalty: or_zero(jv::to_number(s.get("penalidade"))),
        fast_projectile_bonus: truthy(fast.and_then(|f| f.get("bloqueia")))
            .then(|| or_zero(jv::to_number(fast.and_then(|f| f.get("bonus"))))),
    }
}

/// Os números de uma armadura (`statsBlocosArmadura`).
#[derive(Debug, Clone, PartialEq)]
pub struct ArmorBlocks {
    pub impact: f64,
    pub cut: f64,
    pub pierce: f64,
    pub pierce_level: f64,
    pub penalty: f64,
}

/// `statsBlocosArmadura` de uma armadura achatada.
pub fn armor_blocks(a: &Value) -> ArmorBlocks {
    let soak = a.get("soak");
    let at = |k: &str| jv::to_number(soak.and_then(|s| s.get(k)));
    ArmorBlocks {
        impact: at("impacto"),
        cut: at("corte"),
        pierce: at("perfuracao"),
        pierce_level: or_zero(jv::to_number(a.get("resistPerf"))),
        penalty: or_zero(jv::to_number(a.get("penalidade"))),
    }
}

// ---------------------------------------------------- o seletor de itens

/// Uma opção do seletor de itens do conjunto (`optsItens`): a arma ou o
/// escudo do catálogo com os números ao lado do nome.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemOption {
    /// `a:<id>` (arma) ou `e:<id>` (escudo).
    pub value: String,
    pub name: String,
    /// Os números curtos (`4/+1/2d6+1/+0`, `+1 Def · −1 Pen`).
    pub stats: String,
}

impl ItemOption {
    /// O rótulo: `Nome: números`.
    pub fn label(&self) -> String {
        format!("{}: {}", self.name, self.stats)
    }
}

/// `optsItens`, sem as opções fixas: as armas do catálogo (menos as só de
/// criatura) e os escudos (menos o `nenhum`), na ordem dos arquivos (`weapons` e `shields` são as listas
/// tipadas, que guardam a ordem; os números saem do catálogo achatado).
pub fn item_options(
    catalog: &Catalog,
    weapons: &[Weapon],
    shields: &[Shield],
) -> (Vec<ItemOption>, Vec<ItemOption>) {
    let weapon_options = weapons
        .iter()
        .filter_map(|w| catalog.weapon(&w.id).map(|flat| (w.id.as_str(), flat)))
        // as armas só de criatura não entram (`ARMAS` é `TODAS_AS_ARMAS` sem elas)
        .filter(|(_, flat)| !truthy(flat.get("soCriatura")))
        .map(|(id, w)| ItemOption {
            value: format!("a:{id}"),
            name: to_js_string(w.get("nome")),
            stats: weapon_stats(w),
        })
        .collect();
    let shield_options = shields
        .iter()
        .filter(|s| s.id != "nenhum")
        .filter_map(|s| catalog.shield(&s.id).map(|flat| (s.id.as_str(), flat)))
        .map(|(id, s)| ItemOption {
            value: format!("e:{id}"),
            name: to_js_string(s.get("nome")),
            stats: shield_stats(s),
        })
        .collect();
    (weapon_options, shield_options)
}

/// `item_options` lendo só o catálogo: o mesmo resultado, opção por opção, sem
/// pedir as listas tipadas (`Weapon` e `Shield`), que levam os desserializadores
/// do `centelha-data` para o WebAssembly da ficha. O catálogo guarda as peças
/// na ordem dos arquivos; as armas só de criatura e o escudo `nenhum` ficam
/// de fora.
pub fn item_options_from_catalog(catalog: &Catalog) -> (Vec<ItemOption>, Vec<ItemOption>) {
    let weapon_options = catalog
        .weapon_entries()
        .filter(|(_, flat)| !truthy(flat.get("soCriatura")))
        .map(|(id, w)| ItemOption {
            value: format!("a:{id}"),
            name: to_js_string(w.get("nome")),
            stats: weapon_stats(w),
        })
        .collect();
    let shield_options = catalog
        .shield_entries()
        .filter(|(id, _)| *id != "nenhum")
        .map(|(id, s)| ItemOption {
            value: format!("e:{id}"),
            name: to_js_string(s.get("nome")),
            stats: shield_stats(s),
        })
        .collect();
    (weapon_options, shield_options)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ids(modes: &[ModeLine]) -> Vec<Option<DamageMode>> {
        modes.iter().map(|m| m.mode).collect()
    }

    #[test]
    fn the_modes_come_out_impact_cut_pierce() {
        let w = json!({"modos": [
            {"tipo": "perfurante", "perf": 2, "principal": true},
            {"tipo": "corte"},
            {"tipo": "impacto"}]});
        let m = modes_of(&w);
        assert_eq!(
            ids(&m),
            [
                Some(DamageMode::Impact),
                Some(DamageMode::Cut),
                Some(DamageMode::Pierce)
            ]
        );
        assert_eq!(
            m.iter().map(ModeLine::text).collect::<Vec<_>>(),
            ["Impacto *", "Cortante *", "Perfurante (N2)"]
        );
    }

    #[test]
    fn an_unknown_mode_goes_last_and_equal_ones_keep_the_file_order() {
        let w = json!({"modos": [
            {"tipo": "fogo"},
            {"tipo": "gelo", "principal": true},
            {"tipo": "corte", "principal": true}]});
        let m = modes_of(&w);
        assert_eq!(ids(&m), [Some(DamageMode::Cut), None, None]);
        // o secundário "fogo" vem antes do principal "gelo": a ordem do arquivo
        assert_eq!(m[1].text(), "undefined *");
        assert_eq!(m[2].text(), "undefined");
    }

    #[test]
    fn without_modes_the_weapon_has_its_single_principal_mode() {
        let w = json!({"tipoDano": "impacto", "pen": 1});
        let m = modes_of(&w);
        assert_eq!(ids(&m), [Some(DamageMode::Impact)]);
        assert!(m[0].primary);
        assert_eq!(m[0].pierce_level, Some(1.0));
        let none = modes_of(&json!({"tipoDano": "corte"}));
        assert_eq!(none[0].pierce_level, None);
    }

    #[test]
    fn a_damage_line_names_the_version_and_the_bonus() {
        let line = |label: &str, bonus: f64| DamageLine {
            label: label.into(),
            dice: 1.0,
            bonus,
        };
        assert_eq!(line("", 0.0).text(), "1d6");
        assert_eq!(line("", 2.0).text(), "1d6 +2");
        assert_eq!(line("2 mãos", -1.0).text(), "2 mãos: 1d6 \u{2212}1");
    }
}
