//! A criatura do bestiário entra pelo id, os números da peça saem. O alcance é o gravado na fonte, ataque a ataque: às
//! vezes é número do autor, e não o da fórmula. Vale a forma principal da criatura.

use std::sync::OnceLock;

use centelha_data::bestiary::{AttackClass, Body, Size, Timing};
use centelha_engine::body::creature_radius;
use centelha_engine::creature::{creature_hp, lifted_weight, lifting_mass};
use centelha_engine::reach::ReachBody;
use centelha_engine::sheet::{is_fast_projectile, overhead_lift};
use centelha_engine::ticks::{BookLine, creature_line, flurry_cap_ticks};
use serde_json::{Map, Value, json};

use crate::piece::{
    Climbing, Paces, PieceAttack, PieceError, PieceNumbers, Roll, Tables, WithoutReach, answer,
    centimeters, centimeters_up, kilos, tables, whole,
};

/// A tabela que o `build.rs` tira de `content/data/bestiario/`.
fn bestiary() -> Result<&'static Map<String, Value>, PieceError> {
    static TABLE: OnceLock<Result<Map<String, Value>, String>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/criaturas.json")))
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(|e| PieceError::Tables(e.clone()))
}

/// Os ids do bestiário, em ordem.
pub fn ids() -> Result<impl Iterator<Item = &'static str>, PieceError> {
    Ok(bestiary()?.keys().map(String::as_str))
}

/// A peça de uma criatura, no mesmo JSON da peça de uma ficha.
pub fn from_creature_id(id: &str) -> String {
    answer(&tables().and_then(|t| t.creature(id)))
}

impl Tables {
    /// Os números da peça de uma criatura.
    pub fn creature(&self, id: &str) -> Result<PieceNumbers, PieceError> {
        let c = bestiary()?.get(id).ok_or(PieceError::UnknownCreature)?;
        let number = |k: &'static str| {
            c.get(k)
                .and_then(Value::as_f64)
                .ok_or(PieceError::Missing(k))
        };
        let text = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default();
        let paces = |k: &'static str| {
            let pace = |i: usize| {
                c.pointer(&format!("/{k}/{i}"))
                    .and_then(Value::as_f64)
                    .ok_or(PieceError::Missing(k))
                    .and_then(|m| centimeters(m, k))
            };
            Ok::<_, PieceError>(Paces {
                battle: pace(0)?,
                dash: pace(1)?,
                run: pace(2)?,
            })
        };
        let climbing = match c.get("escalada") {
            None | Some(Value::Null) => None,
            Some(e) => Some(Climbing {
                paces: paces("escalada")?,
                ceiling: e.get(3) != Some(&Value::Bool(false)),
            }),
        };
        let rules = self.sheet.rules();
        let of_mass = |k: &str| c.pointer(&format!("/corpo/{k}"));
        let mass = Body {
            mass: of_mass("massa").and_then(Value::as_f64),
            massless: of_mass("semMassa") == Some(&Value::Bool(true)),
            volume: of_mass("volume").and_then(Value::as_f64),
            cannot_lift: of_mass("naoErgue") == Some(&Value::Bool(true)),
            hp_line: of_mass("linhaPV").and_then(|v| serde_json::from_value(v.clone()).ok()),
            ..Body::default()
        };
        let lifted = match lifting_mass(&self.rules.creature.mass_band, &mass) {
            None => 0.0,
            Some(kg) => lifted_weight(
                rules,
                kg,
                number("forca")?,
                number("halterofilismo")?,
                number("musculatura")?,
            ),
        };
        let attacks = c
            .get("ataques")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|a| self.creature_attack(a))
            .collect::<Result<Vec<_>, _>>()?;
        let body = ReachBody {
            support: Some(text("apoio")),
            height: Some(number("altura")?),
            length: c.get("comprimento").and_then(Value::as_f64),
        };
        // o Tamanho que o enxame vale
        let swarm_size: Option<Size> = c
            .get("enxame")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let swarm = swarm_size.is_some();
        let bonus = c.get("bonusPV").and_then(Value::as_f64).unwrap_or(0.0);
        let hp = creature_hp(&self.rules, (number("vigor")?, bonus), &mass, swarm_size);
        Ok(PieceNumbers {
            wits: whole(number("raciocinio")?, "Raciocínio")?,
            alertness: whole(number("prontidao")?, "Prontidão")?,
            dexterity: whole(number("destreza")?, "Destreza")?,
            paces: paces("passos")?,
            climbing,
            mode: text("modo").to_owned(),
            support: text("apoio").to_owned(),
            radius: creature_radius(number("largura")?, swarm)
                .ok_or(PieceError::BadNumber("largura"))?,
            height: centimeters_up(number("altura")?, "altura")?.max(1),
            assumed_height: false,
            swarm,
            overhead_lift: kilos(overhead_lift(rules, lifted))?,
            life: self.life(hp, number("centelha")?),
            reach: self.piece_reach(&attacks, &body)?.or(swarm.then_some(0)),
            attacks,
        })
    }

    fn creature_attack(&self, a: &Value) -> Result<PieceAttack, PieceError> {
        let text = |k: &str| a.get(k).and_then(Value::as_str);
        let (line, flurry_cap) = match text("arma") {
            Some(id) => self
                .weapons
                .iter()
                .find(|w| w.id == id)
                .and_then(|w| Some((w, w.stats.as_ref()?)))
                .map(|(w, stats)| json!({"id": id, "nome": w.name, "ticks": stats.ticks}))
                .map_or(Ok((None, 1)), |w| {
                    Ok::<_, PieceError>((self.weapon_line(&w)?, self.flurry_cap(&w)?))
                })?,
            None => {
                let class = natural_class(a)?;
                let cap = class.map_or(Ok(1), |c| {
                    flurry_cap_ticks(self.sheet.rules(), c.into())
                        .map_err(|_| PieceError::BadNumber("teto da Rajada"))
                })?;
                (Some(natural_line(a, class)?), cap.max(1))
            }
        };
        let reach = match a.get("alcance").and_then(Value::as_f64) {
            Some(m) => Ok(centimeters(m, "alcance")?),
            None if line.is_some_and(|l| l.ranged) => Err(WithoutReach::Ranged),
            None => Err(WithoutReach::Unknown),
        };
        let roll = |k: &str| match a.get(k) {
            None => Roll::Unknown,
            Some(v) => v
                .as_str()
                .map_or(Roll::Without, |t| Roll::Text(t.to_owned())),
        };
        Ok(PieceAttack {
            roll: roll("jogada"),
            roll_in_armor: roll("jogada_vestida"),
            damage: roll("dano"),
            name: text("nome").unwrap_or_default().to_owned(),
            line,
            reach,
            unlike_the_book: false,
            flurry_cap,
            fast_projectile: text("arma")
                .and_then(|id| self.sheet.catalog().weapon(id))
                .is_some_and(is_fast_projectile),
        })
    }
}

/// A linha de um ataque natural: o `pgr` e a classe da fonte.
fn natural_line(a: &Value, class: Option<AttackClass>) -> Result<BookLine, PieceError> {
    let bad = PieceError::BadNumber("Velocidade do ataque");
    let timing: Timing = serde_json::from_value(a.get("pgr").cloned().unwrap_or(Value::Null))
        .map_err(|_| bad.clone())?;
    creature_line(&timing, class).map_err(|_| bad)
}

fn natural_class(a: &Value) -> Result<Option<AttackClass>, PieceError> {
    serde_json::from_value(a.get("classe").cloned().unwrap_or(Value::Null))
        .map_err(|_| PieceError::BadNumber("classe do ataque"))
}
