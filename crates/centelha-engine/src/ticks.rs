//! A régua do tempo em Ticks inteiros, para o Grid (CB16): a fronteira entre os dados, que o serde lê como
//! número do JavaScript, e o motor do tabuleiro, que só conta inteiros.
//!
//! A régua é a do livro (a tabela "Preparo, Golpe e Recuperação" do capítulo Combate Físico), e nunca a fórmula
//! velha de `combate.pgr.preparo` que o [`crate::timeline`] lê: a arma pela linha de `combate.pgr.reforma` (a
//! mesma que a ficha mostra, [`crate::sheet::sheet_book_row`]), a criatura pelo `pgr` do bestiário, e o teto da
//! Rajada e o ciclo a mais da dupla pelos números de `combate.rajada` e `combate.dupla`. Número quebrado,
//! negativo ou grande demais é recusado com o campo no erro: nada se arredonda calado.
//!
//! A Arte vem da `reforma.arte`, pela Velocidade do maior grau (5, 6 ou 7). A arma sem linha no livro dá
//! [`TickError::NoBookLine`], em vez de cair na fórmula velha.

use std::fmt;

use centelha_data::bestiary::{AttackClass, Timing};
use centelha_data::rules::PgrRow;
use centelha_data::{SheetRules, Weapon};
use serde_json::Value;

use crate::sheet::{sheet_book_row, sheet_time_class};
use crate::timeline::{TimeClass, TimeSystem, catalog_weapon, dual_wield_extra_cycle, flurry_cap};

/// O maior número de Ticks que um campo da régua aceita (a Besta Grande tem 15; a Arte esticada, 28).
pub const MAX_FIELD_TICKS: u32 = 1_000;

/// Uma linha da régua em Ticks inteiros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookLine {
    /// A Velocidade: a soma das três fases.
    pub speed: u32,
    /// Preparo.
    pub windup: u32,
    /// Golpe.
    pub blow: u32,
    /// Recuperação.
    pub recovery: u32,
    /// Arma a distância: a classe de tempo da arma é `distancia` (arco, besta) ou `arremesso`, ou a `classe` do
    /// ataque do bestiário. Não investe (combate.md, "Investida").
    pub ranged: bool,
    /// Arma com recarga (a tag `recarga` do catálogo, as três bestas; combate.md, "Recarga"): o Preparo não
    /// anda, nem no primeiro Tick de graça. Só a [`weapon_line`] a acende.
    pub reload: bool,
}

/// O que a fronteira recusa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TickError {
    /// O campo tem número quebrado (CB16).
    Fraction(&'static str),
    /// O campo é negativo, não é número, ou passa de [`MAX_FIELD_TICKS`].
    OutOfRange(&'static str),
    /// A Velocidade não é a soma do Preparo, do Golpe e da Recuperação.
    Sum,
    /// A arma não tem linha na tabela do livro (o aríete, a Arte fora das Velocidades 5 a 7, ou a arma editada
    /// com outra Velocidade).
    NoBookLine,
}

impl fmt::Display for TickError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Fraction(field) => write!(f, "o campo {field} tem número quebrado"),
            Self::OutOfRange(field) => write!(f, "o campo {field} está fora da régua"),
            Self::Sum => f.write_str("a Velocidade não é Preparo + Golpe + Recuperação"),
            Self::NoBookLine => f.write_str("sem linha no livro"),
        }
    }
}

impl std::error::Error for TickError {}

/// Um campo da régua em Ticks inteiros: de 0 a [`MAX_FIELD_TICKS`], sem parte quebrada.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "o valor já foi conferido: inteiro, de 0 a MAX_FIELD_TICKS"
)]
pub fn whole(field: &'static str, v: f64) -> Result<u32, TickError> {
    if !v.is_finite() || v < 0.0 || v > f64::from(MAX_FIELD_TICKS) {
        return Err(TickError::OutOfRange(field));
    }
    if v.fract() != 0.0 {
        return Err(TickError::Fraction(field));
    }
    Ok(v as u32)
}

/// A linha com a soma conferida.
fn line(speed: u32, windup: u32, blow: u32, recovery: u32) -> Result<BookLine, TickError> {
    if windup
        .checked_add(blow)
        .and_then(|s| s.checked_add(recovery))
        != Some(speed)
    {
        return Err(TickError::Sum);
    }
    Ok(BookLine {
        speed,
        windup,
        blow,
        recovery,
        ranged: false,
        reload: false,
    })
}

/// Uma linha de `combate.pgr.reforma` em Ticks inteiros.
pub fn book_line(row: &PgrRow) -> Result<BookLine, TickError> {
    line(
        whole("velocidade", row.speed)?,
        whole("preparo", row.windup)?,
        whole("golpe", row.blow)?,
        whole("recuperacao", row.recovery)?,
    )
}

/// A linha do livro de uma arma da ficha (o item, com `id` ou `nome`, `ticks` e `classe`), a mesma que a ficha
/// mostra; sem linha no livro, [`TickError::NoBookLine`]. A distância vem da classe de tempo que escolhe a linha
/// (`distancia` ou `arremesso`), e a recarga, da arma do catálogo (pelo `id`, senão pelo `nome`) com a tag
/// `recarga`.
pub fn weapon_line(
    rules: &SheetRules,
    weapons: &[Weapon],
    w: &Value,
) -> Result<BookLine, TickError> {
    let line = book_line(sheet_book_row(rules, weapons, w).ok_or(TickError::NoBookLine)?)?;
    let key = |k: &str| w.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
    let reload = catalog_weapon(weapons, key("id").or_else(|| key("nome")))
        .is_some_and(|c| c.tags.iter().any(|t| t == "recarga"));
    let ranged = matches!(
        sheet_time_class(weapons, w),
        TimeClass::Ranged | TimeClass::Thrown
    );
    Ok(BookLine {
        ranged,
        reload,
        ..line
    })
}

/// O `pgr` de um ataque do bestiário em Ticks inteiros. A distância vem da `classe` do ataque (`distancia` ou
/// `arremesso`, a mesma classe de tempo das armas): a criatura com ataque a distância não investe, como a arma. O
/// ataque natural não tem recarga (a tag é do catálogo); o que cita uma arma do catálogo vai pela [`weapon_line`].
pub fn creature_line(t: &Timing, class: Option<AttackClass>) -> Result<BookLine, TickError> {
    let field = |name: &'static str, v: i32| {
        u32::try_from(v)
            .ok()
            .filter(|&v| v <= MAX_FIELD_TICKS)
            .ok_or(TickError::OutOfRange(name))
    };
    let (windup, blow, recovery) = (
        field("preparo", t.windup)?,
        field("golpe", t.blow)?,
        field("recuperacao", t.recovery)?,
    );
    let line = line(windup + blow + recovery, windup, blow, recovery)?;
    Ok(BookLine {
        ranged: matches!(class, Some(AttackClass::Ranged | AttackClass::Thrown)),
        ..line
    })
}

/// O teto de golpes da Rajada pela classe da arma (`combate.rajada.teto`; sem linha, 1), em inteiros.
pub fn flurry_cap_ticks(rules: &SheetRules, class: TimeClass) -> Result<u32, TickError> {
    whole("teto", flurry_cap(rules, class))
}

/// Os Ticks que o ciclo da dupla cresce no P/G/R pela classe da arma mais lenta (`combate.dupla.cicloExtra`), em
/// inteiros.
pub fn dual_extra_ticks(rules: &SheetRules, class: TimeClass) -> Result<u32, TickError> {
    whole(
        "cicloExtra",
        dual_wield_extra_cycle(rules, class, TimeSystem::Pgr),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_refuses_fractions_and_out_of_range_with_the_field() {
        assert_eq!(whole("preparo", 3.0), Ok(3));
        assert_eq!(whole("preparo", 0.0), Ok(0));
        assert_eq!(whole("preparo", 1_000.0), Ok(1_000));
        assert_eq!(whole("preparo", 2.5), Err(TickError::Fraction("preparo")));
        assert_eq!(whole("golpe", 0.1), Err(TickError::Fraction("golpe")));
        assert_eq!(whole("golpe", -1.0), Err(TickError::OutOfRange("golpe")));
        assert_eq!(whole("golpe", 1_000.5), Err(TickError::OutOfRange("golpe")));
        assert_eq!(whole("golpe", 1_001.0), Err(TickError::OutOfRange("golpe")));
        assert_eq!(
            whole("golpe", f64::NAN),
            Err(TickError::OutOfRange("golpe"))
        );
        assert_eq!(
            whole("golpe", f64::INFINITY),
            Err(TickError::OutOfRange("golpe"))
        );
        assert_eq!(
            TickError::Fraction("preparo").to_string(),
            "o campo preparo tem número quebrado"
        );
    }

    #[test]
    fn the_sum_is_checked() {
        assert_eq!(
            line(5, 1, 1, 3),
            Ok(BookLine {
                speed: 5,
                windup: 1,
                blow: 1,
                recovery: 3,
                ranged: false,
                reload: false
            })
        );
        assert_eq!(line(6, 1, 1, 3), Err(TickError::Sum));
        assert_eq!(line(4, 1, 1, 3), Err(TickError::Sum));
        assert_eq!(line(0, u32::MAX, 1, 0), Err(TickError::Sum));
        let t = Timing {
            windup: -1,
            blow: 1,
            recovery: 3,
        };
        assert_eq!(
            creature_line(&t, None),
            Err(TickError::OutOfRange("preparo"))
        );
        let t = Timing {
            windup: 2,
            blow: 1,
            recovery: 1_001,
        };
        assert_eq!(
            creature_line(&t, None),
            Err(TickError::OutOfRange("recuperacao"))
        );
    }

    /// A distância do ataque da criatura vem da classe: `distancia` e `arremesso` são a distância, as outras e a
    /// falta de classe não; nenhuma tem recarga. O bestiário de hoje não tem ataque de arremesso, e por isso o
    /// ramo do arremesso se prova aqui.
    #[test]
    fn the_creature_range_is_the_class() {
        let t = Timing {
            windup: 2,
            blow: 1,
            recovery: 1,
        };
        let cases = [
            (None, false),
            (Some(AttackClass::Light), false),
            (Some(AttackClass::Medium), false),
            (Some(AttackClass::Heavy), false),
            (Some(AttackClass::Polearm), false),
            (Some(AttackClass::MediumPolearm), false),
            (Some(AttackClass::WarPolearm), false),
            (Some(AttackClass::Ranged), true),
            (Some(AttackClass::Thrown), true),
        ];
        for (class, ranged) in cases {
            assert_eq!(
                creature_line(&t, class),
                Ok(BookLine {
                    speed: 4,
                    windup: 2,
                    blow: 1,
                    recovery: 1,
                    ranged,
                    reload: false
                }),
                "{class:?}"
            );
        }
    }
}
