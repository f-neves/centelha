//! CB10 e CB4: o terreno alto, as faixas de voo e o alcance com altura (R63, R70, R73: A3 e A6).
//!
//! Só medidas: o Grid diz se há terreno alto e em que faixa a peça voa; o −2 na Defesa (com piso 0) e o que cada
//! faixa permite são do motor de regras. A peça é a [`Viewer`] da visão: o centro e o raio da base, o pé (a
//! altura absoluta da base) e a altura do corpo. O pé que conta é o maior entre o pé dado e o chão sob o centro
//! (o [`Ground::surface_ceil`], o mesmo da visão): quem está de pé no chão nunca fica abaixo dele.
//!
//! Os números escalam pela altura do corpo `h` (em cm, no mínimo 1), com a referência de 170 cm (R70):
//!
//! - terreno alto (o −2 do livro): 1 m na referência, `100·h/170` arredondado **para cima** (P3: o empate vai
//!   para quem defende, e é a altura de quem defende que escala, A6), no mínimo 1 cm;
//! - Rente: 2 m na referência, `200·h/170` arredondado para baixo, no mínimo 1 cm (A3).
//!
//! As faixas de voo (A3) começam onde a de baixo acaba, e o número que fecha uma faixa ainda é dela (como em
//! "Rente até o escalado"): pela elevação `e` do pé sobre o chão sob o centro, `e ≤ 0` é o chão, até o Rente é
//! Rente, até o maior entre 10 m e o dobro do Rente é No ar, e acima disso é Alto.

use crate::GridError;
use crate::geometry::Shape;
use crate::ground::{Ground, REFERENCE_HEIGHT_CM};
use crate::sight::Viewer;

/// O desnível do terreno alto na referência (CB10), em cm.
pub const HIGH_GROUND_REF_CM: i32 = 100;

/// O topo do Rente na referência (CB10, A3), em cm.
pub const LOW_BAND_REF_CM: i32 = 200;

/// O menor topo da faixa No ar (CB10, A3), em cm: 10 m, ou o dobro do Rente, se for maior.
pub const ALOFT_MIN_TOP_CM: i32 = 1_000;

/// `reference · h / 170`, arredondado para cima ou para baixo; `h` vale no mínimo 1, e com as referências daqui o
/// resultado já fica em pelo menos 1 cm.
fn scaled(reference: i32, height: i32, up: bool) -> i32 {
    let num = i64::from(reference) * i64::from(height.max(1));
    let den = i64::from(REFERENCE_HEIGHT_CM);
    let v = if up { (num + den - 1) / den } else { num / den };
    i32::try_from(v).unwrap_or(i32::MAX)
}

/// CB10 (A6): o desnível a partir do qual o atacante está em terreno alto contra um alvo de altura `height`, em
/// cm.
pub fn high_ground_cm(height: i32) -> i32 {
    scaled(HIGH_GROUND_REF_CM, height, true)
}

/// CB10 (A3): o topo do Rente da peça de altura `height`, em cm acima do chão.
pub fn low_band_cm(height: i32) -> i32 {
    scaled(LOW_BAND_REF_CM, height, false)
}

/// A faixa de voo (CB10, A3; Voar, no livro).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FlightBand {
    /// No chão: o pé não passa do chão sob o centro.
    Grounded,
    /// Rente: acima do chão, até o [`low_band_cm`].
    Low,
    /// No ar: acima do Rente, até o maior entre 10 m e o dobro do Rente.
    Aloft,
    /// Alto: acima disso.
    High,
}

/// O chão sob o centro, arredondado para cima (0 sem chão).
fn surface(ground: Option<&Ground>, p: Viewer) -> i64 {
    i64::from(ground.map_or(0, |g| g.surface_ceil(p.pos)))
}

/// O pé que conta: o dado, ou o chão sob o centro, se for mais alto.
fn foot(ground: Option<&Ground>, p: Viewer) -> i64 {
    i64::from(p.foot).max(surface(ground, p))
}

/// CB10 (A3): a faixa de voo da peça, pela elevação do pé sobre o chão sob o centro.
pub fn flight_band(ground: Option<&Ground>, piece: Viewer) -> FlightBand {
    let e = i64::from(piece.foot) - surface(ground, piece);
    let low = i64::from(low_band_cm(piece.height));
    if e <= 0 {
        FlightBand::Grounded
    } else if e <= low {
        FlightBand::Low
    } else if e <= i64::from(ALOFT_MIN_TOP_CM).max(2 * low) {
        FlightBand::Aloft
    } else {
        FlightBand::High
    }
}

/// CB10 (A6, e Voar no livro): o atacante está em terreno alto contra o alvo. O pé dele passa o do alvo por pelo
/// menos o [`high_ground_cm`] da altura do alvo, e ele não voa Rente ("o alvo no chão não sofre a penalidade de
/// terreno alto contra quem voa Rente"). Em pé numa plataforma, ou voando No ar ou Alto, conta. Nunca vale nos
/// dois sentidos ao mesmo tempo.
pub fn high_ground(ground: Option<&Ground>, attacker: Viewer, target: Viewer) -> bool {
    flight_band(ground, attacker) != FlightBand::Low
        && foot(ground, attacker) - foot(ground, target) >= i64::from(high_ground_cm(target.height))
}

/// CB4: o atacante alcança o alvo com o alcance `reach` (cm). No plano, de borda a borda ([`Shape::within`]); na
/// altura, a faixa do corpo do atacante aumentada pelo alcance para cima e para baixo, `[pé − r, pé + h + r]`,
/// cruza a faixa do corpo do alvo, `[pé, pé + h]`, borda incluída (P2). Com todos no mesmo pé, dá o `within`.
/// O que cada faixa de voo deixa alcançar (No ar só com haste, ataque natural longo, tiro, arremesso ou Arte) é
/// do motor de regras, não daqui.
pub fn reaches(
    ground: Option<&Ground>,
    attacker: Viewer,
    target: Viewer,
    reach: i32,
) -> Result<bool, GridError> {
    let a = Shape::circle(attacker.pos, attacker.radius)?;
    let b = Shape::circle(target.pos, target.radius)?;
    if !a.within(b, reach)? {
        return Ok(false);
    }
    let (fa, fb) = (foot(ground, attacker), foot(ground, target));
    let (ha, hb) = (
        i64::from(attacker.height.max(1)),
        i64::from(target.height.max(1)),
    );
    let r = i64::from(reach);
    Ok(fa - r <= fb + hb && fa + ha + r >= fb)
}
