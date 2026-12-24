//! O alcance do corpo a corpo de um ataque, em metros, de borda a borda (`combate.alcance.corpoACorpo` de
//! `regras.json`; combate.md, "Alcance do corpo a corpo"): o alcance do corpo mais o que a ponta da arma passa da
//! mão. Port de `alcanceDoAtaque` (`scripts/lib-alcance-ataque.mjs`).
//!
//! O bestiário já traz a conta gravada em cada ataque (`alcance`), e às vezes outro número, escrito pelo autor: na
//! criatura vale o gravado. A ficha do jogador não grava, e é dela que esta conta serve.

use serde_json::Value;

use crate::js;

/// As partes de um ataque natural que são uma arma: somam a arma ao corpo, pela classe do próprio ataque.
const PARTS_THAT_ARE_WEAPONS: [&str; 4] = [
    "espada-longa-duas-maos",
    "maos-em-foice-de-quitina",
    "glaive",
    "corrente-farpada",
];
/// A Velocidade que separa a Haste de Guerra da haste média.
const WAR_POLEARM_SPEED: f64 = 7.0;
/// O quadrúpede sem comprimento: este fator da altura (`regras.json` só o diz por extenso).
const QUADRUPED_BY_HEIGHT: f64 = 0.4;

/// Os números da regra.
#[derive(Debug, Clone, PartialEq)]
pub struct ReachRules {
    biped: f64,
    quadruped: f64,
    other: f64,
    light: f64,
    medium: f64,
    heavy: f64,
    polearm: f64,
    war_polearm: f64,
    per_size: f64,
    sizes: Vec<String>,
}

/// O corpo de quem ataca, em metros.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ReachBody<'a> {
    /// `bipede`, `quadrupede` ou outro.
    pub support: Option<&'a str>,
    pub height: Option<f64>,
    pub length: Option<f64>,
}

/// O que bate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReachBlow<'a> {
    /// O punho (`desarmado`): só o corpo.
    Unarmed,
    /// Uma arma do catálogo, com a classe, a Velocidade e o Tamanho para o qual foi feita (`medio` sem ele).
    Weapon {
        class: &'a str,
        speed: f64,
        size: Option<&'a str>,
    },
    /// Um ataque natural, com a parte do corpo, a classe e a Velocidade.
    Natural {
        part: Option<&'a str>,
        class: &'a str,
        speed: f64,
        size: Option<&'a str>,
    },
}

/// Por que o ataque não tem alcance de corpo a corpo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoReach {
    /// Tiro ou arremesso: o alcance dele é a Efetiva.
    Ranged,
    /// A regra não diz quanto uma arma desta classe passa da mão.
    UnknownWeapon,
    /// Falta a medida do corpo que o apoio pede.
    NoMeasure,
}

impl ReachRules {
    /// Lê a regra do texto de `regras.json`. No erro, o caminho que falta.
    pub fn from_json(rules: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(rules).map_err(|e| e.to_string())?;
        let number = |path: &str| {
            v.pointer(&format!("/combate/alcance/corpoACorpo/{path}"))
                .and_then(Value::as_f64)
                .ok_or_else(|| format!("combate.alcance.corpoACorpo: falta {path}"))
        };
        let sizes = v
            .pointer("/porteAcerto/ordem")
            .and_then(Value::as_array)
            .ok_or("falta porteAcerto.ordem")?
            .iter()
            .map(|s| s.as_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
            .ok_or("porteAcerto.ordem tem item que não é texto")?;
        Ok(Self {
            biped: number("corpo/bipede/fator")?,
            quadruped: number("corpo/quadrupede/fator")?,
            other: number("corpo/outro/fator")?,
            light: number("arma/passaDaMao/leve")?,
            medium: number("arma/passaDaMao/media")?,
            heavy: number("arma/passaDaMao/pesada")?,
            polearm: number("arma/passaDaMao/haste")?,
            war_polearm: number("arma/passaDaMao/hasteGuerra")?,
            per_size: number("arma/porCategoriaAcimaDeMedio")?,
            sizes,
        })
    }

    /// `alcanceDoCorpo`: o alcance sem arma. A medida zero é medida que falta.
    pub fn body(&self, body: &ReachBody<'_>) -> Option<f64> {
        let measure = |m: Option<f64>| m.filter(|x| *x != 0.0 && !x.is_nan());
        let (height, length) = (measure(body.height), measure(body.length));
        match body.support {
            Some("bipede") => height.map(|h| self.biped * h),
            Some("quadrupede") => length
                .map(|l| self.quadruped * l)
                .or_else(|| height.map(|h| QUADRUPED_BY_HEIGHT * h)),
            _ => length.map(|l| self.other * l),
        }
    }

    /// `alcanceDoAtaque`: o alcance em metros, com duas casas.
    pub fn attack(&self, body: &ReachBody<'_>, blow: ReachBlow<'_>) -> Result<f64, NoReach> {
        let weapon = match blow {
            ReachBlow::Weapon {
                class: "distancia" | "arremesso",
                ..
            }
            | ReachBlow::Natural {
                class: "distancia" | "arremesso",
                ..
            } => return Err(NoReach::Ranged),
            ReachBlow::Weapon { class, speed, size } => self.past_the_hand(class, speed, size)?,
            ReachBlow::Natural {
                part: Some(part),
                class,
                speed,
                size,
            } if PARTS_THAT_ARE_WEAPONS.contains(&part) => {
                self.past_the_hand(class, speed, size)?
            }
            ReachBlow::Unarmed | ReachBlow::Natural { .. } => 0.0,
        };
        let body = self.body(body).ok_or(NoReach::NoMeasure)?;
        Ok(js::round((body + weapon) * 100.0) / 100.0)
    }

    /// O que a ponta da arma passa da mão, com o Tamanho dela.
    fn past_the_hand(&self, class: &str, speed: f64, size: Option<&str>) -> Result<f64, NoReach> {
        let base = match class {
            "leve" => self.light,
            "media" => self.medium,
            "pesada" => self.heavy,
            "haste" if (speed - WAR_POLEARM_SPEED).abs() < f64::EPSILON => self.war_polearm,
            "haste" => self.polearm,
            _ => return Err(NoReach::UnknownWeapon),
        };
        let size = size.filter(|s| !s.is_empty()).unwrap_or("medio");
        let steps = self.position(size) - self.position("medio");
        Ok(base * js::pow(self.per_size, f64::from(steps)))
    }

    /// `ordem.indexOf`: −1 para o Tamanho que a regra não tem.
    fn position(&self, size: &str) -> i32 {
        (0_i32..)
            .zip(&self.sizes)
            .find_map(|(i, s)| (s == size).then_some(i))
            .unwrap_or(-1)
    }
}
