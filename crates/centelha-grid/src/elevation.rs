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
//! - Rente: 2 m na referência, `200·h/170` arredondado para baixo, e nunca abaixo de 1 m (A3; GitLab 203): todo
//!   voador tem pelo menos a faixa de 50 cm a 1 m.
//!
//! As faixas de voo (A3) começam onde a de baixo acaba, e o número que fecha uma faixa ainda é dela (como em
//! "Rente até o escalado"): pela elevação `e` do pé sobre o chão sob o centro, `e ≤ 0` é o chão, até o Rente é
//! Rente, até o maior entre 10 m e o dobro do Rente é No ar, e acima disso é Alto.

use crate::GridError;
use crate::geometry::{REACH_MAX, Shape, dist2};
use crate::ground::{Ground, REFERENCE_HEIGHT_CM};
use crate::sight::Viewer;
use crate::stance::Stance;

/// O desnível do terreno alto na referência (CB10), em cm.
pub const HIGH_GROUND_REF_CM: i32 = 100;

/// O peitoril mais alto por onde se passa por uma janela sem Escalar, na referência, em cm: leitura à espera do autor.
pub const WINDOW_SILL_REF_CM: i32 = 100;

/// O topo do Rente na referência (CB10, A3), em cm.
pub const LOW_BAND_REF_CM: i32 = 200;

/// O menor topo do Rente (GitLab 203), em cm: todo voador tem pelo menos a faixa Rente de 50 cm a 1 m.
pub const LOW_BAND_MIN_CM: i32 = 100;

/// O menor topo da faixa No ar (CB10, A3), em cm: 10 m, ou o dobro do Rente, se for maior.
pub const ALOFT_MIN_TOP_CM: i32 = 1_000;

/// A menor altura do voo (R80, GitLab 196), em cm acima do chão: quem voa fica a pelo menos 50 cm, que é onde o
/// Rente começa. A tela põe a peça que voa nessa altura ou acima; a [`flight_band`] continua lendo só a elevação.
pub const FLY_MIN_CM: i32 = 50;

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

/// Até que altura do chão a peça de altura `height` passa pelo peitoril de uma janela sem Escalar, em cm.
pub fn window_sill_cm(height: i32) -> i32 {
    scaled(WINDOW_SILL_REF_CM, height, true)
}

/// CB10 (A3): o topo do Rente da peça de altura `height`, em cm acima do chão: o escalado, e nunca menos que
/// [`LOW_BAND_MIN_CM`] (GitLab 203).
pub fn low_band_cm(height: i32) -> i32 {
    scaled(LOW_BAND_REF_CM, height, false).max(LOW_BAND_MIN_CM)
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
    if p.is_up() {
        i64::from(p.foot)
    } else {
        i64::from(p.foot).max(surface(ground, p))
    }
}

/// De que altura a que altura o corpo vai, com o pé de quem está de pé no chão ou acima dele.
fn span(ground: Option<&Ground>, p: Viewer) -> (i64, i64) {
    if p.is_up() {
        let (low, high) = p.span(ground);
        return (i64::from(low), i64::from(high));
    }
    let foot = foot(ground, p);
    (foot, foot + i64::from(p.height.max(1)))
}

/// CB10 (A3): a faixa de voo da peça, pela elevação do pé sobre o chão sob o centro. Quem está na parede ou no teto não voa.
pub fn flight_band(ground: Option<&Ground>, piece: Viewer) -> FlightBand {
    if piece.is_up() {
        return FlightBand::Grounded;
    }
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

/// CB4 (R79): o atacante alcança o alvo com o alcance `reach` (cm) em qualquer direção, também para cima: a
/// distância de borda a borda entre os dois corpos, em 3D, é no máximo `reach` (borda incluída, P2). Cada corpo
/// é o cilindro em pé da base (o círculo de centro `pos` e raio `radius`), do pé ao pé mais a altura (a altura
/// com piso de 1 cm). Entre dois cilindros em pé, a distância é `√(g² + v²)`: `g` é a folga no plano entre os
/// círculos (a do [`Shape::within`]) e `v` a folga entre as faixas `[pé, pé + h]` (zero se elas se cruzam). A
/// conta é exata, em inteiros. Com os dois no mesmo pé, dá o `within`, e o erro de raio ou de alcance é o dele.
///
/// Quem está no teto é o mesmo cilindro, para baixo; quem está na parede, a faixa que sai dela (ADR 0024, seção 4).
pub fn reaches(
    ground: Option<&Ground>,
    attacker: Viewer,
    target: Viewer,
    reach: i32,
) -> Result<bool, GridError> {
    let a = Shape::circle(attacker.pos, attacker.radius)?;
    let b = Shape::circle(target.pos, target.radius)?;
    let flat = |v: Viewer| matches!(v.stance, Stance::Flat { .. });
    let near = a.within(b, reach)?;
    let ((fa, ta), (fb, tb)) = (span(ground, attacker), span(ground, target));
    let v = (fb - ta).max(fa - tb).max(0);
    if flat(attacker) || flat(target) {
        return Ok(attacker.within(&target, v, reach));
    }
    if !near {
        return Ok(false);
    }
    let (r, v) = (i128::from(reach), i128::from(v));
    if v > r {
        return Ok(false);
    }
    // g ≤ √s, com s = r² − v², é o mesmo que |centro a centro| ≤ R + √s, com R a soma dos raios. Ao quadrado:
    // D − R² − s ≤ 2R√s (D, o quadrado da distância dos centros); e, com o lado esquerdo positivo, de novo ao
    // quadrado: (D − R² − s)² ≤ 4R²s. Em i128 nada estoura (D < 2^34, R² < 2^27, s ≤ 10^10).
    let s = r * r - v * v;
    let d2 = i128::from(dist2(attacker.pos, target.pos));
    let big_r = i128::from(attacker.radius) + i128::from(target.radius);
    let left = d2 - big_r * big_r - s;
    Ok(left <= 0 || left * left <= 4 * big_r * big_r * s)
}

/// CB4 com o Golpe saltando (R79, GitLab 194): quem gasta o Preparo saltando está, no Tick do Golpe, no alto do
/// Salto vertical, e o alcance para cima soma essa altura. É o [`reaches`] com o pé do atacante subido `jump` cm
/// acima do pé que conta (o dado, ou o chão sob o centro). A altura do salto é a da ficha (`Força × 20 + Atletismo ×
/// 10 + Destreza × 4 + 50 por Centelha`, menos a da armadura), que o motor de regras dá; o −2 na Defesa no
/// Preparo, no Golpe e na Recuperação, a soma com a Investida e o chão firme do impulso também são dele. Fora de
/// 0 a [`REACH_MAX`], dá `GridError::BadReach`.
pub fn reaches_jumping(
    ground: Option<&Ground>,
    attacker: Viewer,
    target: Viewer,
    reach: i32,
    jump: i32,
) -> Result<bool, GridError> {
    if !(0..=REACH_MAX).contains(&jump) {
        return Err(GridError::BadReach);
    }
    // fora do chão não há de onde saltar
    let jump = if attacker.is_up() { 0 } else { jump };
    let lifted =
        i32::try_from(foot(ground, attacker) + i64::from(jump)).map_err(|_| GridError::BadReach)?;
    let attacker = Viewer {
        foot: lifted,
        ..attacker
    };
    reaches(ground, attacker, target, reach)
}
