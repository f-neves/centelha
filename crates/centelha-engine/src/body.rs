//! A base e a altura da peça do Grid, em centímetros, pelo corpo (R66 e R70; a base da peça é a da criatura).
//!
//! O raio é a metade da largura do corpo, para cima, no mínimo 1 cm. Quem não tem a largura na ficha fica com o do
//! Tamanho; quem não tem a altura, com o meio da faixa que o livro dá à Raça (o meio-orc, sem faixa, com 1,85 m). O módulo das fichas, o bestiário da mesa e
//! a prévia da tela leem daqui, para dizerem o mesmo.

use centelha_data::bestiary::Size;

use crate::js;

/// O raio da porção de um enxame: a que enche o espaço de um Médio conta como Médio (combate.md, "Enxame").
pub const SWARM_RADIUS_CM: u32 = 23;
/// A altura de quem não a diz na ficha e cuja Raça não tem outra (o humano).
pub const DEFAULT_HEIGHT_CM: u32 = 170;

/// O maior corpo aceito, em metros: acima disso o número está estragado.
const MAX_METERS: f64 = 10_000.0;

/// O raio da base de quem não tem a largura na ficha, pelo Tamanho: a metade da largura mediana do bestiário.
pub fn radius_of(size: Size) -> u32 {
    match size {
        Size::Minuscule => 2,
        Size::Tiny => 6,
        Size::Small => 15,
        Size::Medium => 23,
        Size::Large => 40,
        Size::Huge => 75,
        Size::Immense => 120,
        Size::Colossal => 230,
    }
}

/// O raio da base pela largura do corpo, em metros. `None` no número que não serve.
pub fn radius_of_width(meters: f64) -> Option<u32> {
    Some(tenths(meters)?.div_ceil(200).max(1))
}

/// O raio da base de uma criatura do bestiário: a do enxame é a da porção, a das outras, a da largura do corpo.
pub fn creature_radius(width: f64, swarm: bool) -> Option<u32> {
    if swarm {
        Some(SWARM_RADIUS_CM)
    } else {
        radius_of_width(width)
    }
}

/// Metros em centímetros inteiros, para cima. `None` no número que não serve.
pub fn cm_up(meters: f64) -> Option<u32> {
    Some(tenths(meters)?.div_ceil(100))
}

/// A altura de quem não a diz na ficha: o meio da faixa da Raça no livro (`racas.md`). O livro não dá faixa ao
/// meio-orc: 1,85 m é decisão do autor.
pub fn height_of(ancestry: &str) -> u32 {
    match ancestry {
        "anao" => 135,
        "elfo" => 155,
        "gnomo" => 115,
        "halfling" => 100,
        "meio-elfo" => 175,
        "meio-orc" => 185,
        "orc" => 205,
        _ => DEFAULT_HEIGHT_CM,
    }
}

/// Metros em décimos de milímetro inteiros: o menor corpo do bestiário tem 1,5 mm, e o erro do `f64` não sobe um
/// centímetro.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "o valor já foi conferido: de 0 a MAX_METERS"
)]
fn tenths(meters: f64) -> Option<u32> {
    (0.0..=MAX_METERS)
        .contains(&meters)
        .then(|| js::round(meters * 10_000.0) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_the_width_rounds_up_and_is_never_zero() {
        for (width, radius) in [
            (0.45, 23),
            (0.46, 23),
            (0.47, 24),
            (0.5, 25),
            (0.0015, 1),
            (0.0, 1),
            (9.59, 480),
        ] {
            assert_eq!(radius_of_width(width), Some(radius), "{width}");
        }
        for bad in [-0.1, f64::NAN, f64::INFINITY, 10_001.0] {
            assert_eq!((radius_of_width(bad), cm_up(bad)), (None, None), "{bad}");
        }
    }

    #[test]
    fn the_height_rounds_up_without_the_error_of_the_product() {
        // 1,75 × 100 e 0,57 × 100 não dão o inteiro exato em f64
        for (meters, cm) in [
            (1.75, 175),
            (0.57, 57),
            (1.1, 110),
            (0.0015, 1),
            (0.841, 85),
        ] {
            assert_eq!(cm_up(meters), Some(cm), "{meters}");
        }
    }

    #[test]
    fn the_table_by_size() {
        let table = Size::ALL.map(radius_of);
        assert_eq!(table, [2, 6, 15, 23, 40, 75, 120, 230]);
        assert_eq!(radius_of(Size::Medium), SWARM_RADIUS_CM);
    }
}
