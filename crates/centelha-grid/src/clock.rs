//! O relógio da mesa (a fita do tempo, parte b1): a ação em curso de cada peça, a fase dela em cada Tick, a
//! Defesa que a fase cobra e o Tick que junta o tempo com o chão (`step`, por cima do [`resolve_tick_full`], que
//! continua só geometria).
//!
//! Pelas lacunas da fita aceitas em 18/12/2026:
//! - L2: o Tick da declaração é o primeiro do Preparo, e a peça fica livre no Tick seguinte ao último da
//!   Recuperação. A contagem começa no Tick 1.
//! - L7: a Defesa de cada fase (veja [`Clock::guard`]).
//! - L8: o motor guarda a fase e confere as travas de tempo; o que depende de dado chega como evento da mesa
//!   ([`Clock::apply`]), entre um Tick e outro.
//! - L11: o que a peça pode andar em cada fase (veja [`step`]). A besta não trava o passo no Preparo (a L10
//!   ainda é pergunta ao autor).
//!
//! A ação fora de hora, a dívida, o espelho, o limiar, a desistência, o corte da Rajada, a Corrida e a
//! Recuperação da queda entram na parte b2.

use std::collections::BTreeMap;
use std::fmt;

use crate::hash::Canonical;
use crate::tick::{Body, Field, Order, TickOutcome, resolve_tick_full};
use crate::timing::{Timing, TimingPhase};

/// O sistema de tempo da mesa (combate.md, "Dois sistemas de tempo"). A régua P/G/R é a mesma nos dois (L6); o
/// Simultâneo é o P/G/R rodando Tick a Tick, e não um terceiro sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Três fases: a Recuperação cobra −2 de Defesa por golpe pendurado.
    Pgr,
    /// A versão simplificada: a ação rola na declaração, e os Ticks só marcam a Defesa (−2 em cada Tick de
    /// Recuperação).
    Simplified,
}

/// A ação que a peça declara: a régua (com a Rajada, o Mirar e a dupla já feitos no [`Timing`]) e o que muda a
/// Defesa e o passo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Action {
    /// A régua.
    pub timing: Timing,
    /// Investida: o Preparo se gasta correndo (combate.md, "Investida"), com −2 a mais de Defesa no Preparo.
    pub charge: bool,
    /// Golpe saltando (R79): −2 a mais de Defesa no Preparo, no Golpe e na Recuperação.
    pub jumping: bool,
    /// Golpeia com uma mão e guarda com a outra arma (ou tem Ambidestria): o Golpe cobra −2 em vez de −4.
    pub off_hand_guard: bool,
}

/// A ação em curso de uma peça e o Tick em que foi declarada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Running {
    action: Action,
    declared_at: u32,
}

/// O tempo de uma peça.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PieceClock {
    running: Option<Running>,
}

/// Os passos da ficha que o Tick usa, em centímetros por Tick: o Deslocamento de Batalha, o Arranque e a
/// Corrida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// Deslocamento de Batalha.
    pub movement_cm: i32,
    /// Arranque (os 3 primeiros Ticks correndo).
    pub dash_cm: i32,
    /// Corrida (do 4º Tick correndo em diante).
    pub run_cm: i32,
}

/// Os Ticks do Arranque, antes da Corrida (combate.md, "Corrida": "os 3 primeiros Ticks").
pub const DASH_TICKS: u32 = 3;

/// Um evento da mesa para o relógio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockEvent {
    /// A peça declara uma ação, no Tick de agora.
    Declare {
        /// A peça.
        piece: u32,
        /// A ação.
        action: Action,
    },
}

/// O que o relógio recusa, com a trava que barrou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClockRefusal {
    /// A peça não está no relógio.
    UnknownPiece,
    /// A peça ainda está na ação dela, na fase dada: só quem está livre declara.
    Busy(TimingPhase),
}

impl fmt::Display for ClockRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPiece => f.write_str("a peça não está na luta"),
            Self::Busy(phase) => write!(
                f,
                "só quem está livre declara, e a peça está em {}",
                phase_name(*phase)
            ),
        }
    }
}

impl std::error::Error for ClockRefusal {}

fn phase_name(phase: TimingPhase) -> &'static str {
    match phase {
        TimingPhase::Windup => "Preparo",
        TimingPhase::Blow(_) => "Golpe",
        TimingPhase::Recovery => "Recuperação",
        TimingPhase::Idle => "nada",
    }
}

/// Por que a ordem de movimento de uma peça não andou neste Tick (L11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveRefusal {
    /// No Tick do Golpe não se anda.
    Blow,
    /// Na Recuperação só se anda pagando, como ação fora de hora (parte b2).
    Recovery,
    /// Em Preparo, sem os passos da ficha ([`Pace`]) não há como saber quanto anda.
    NoPace,
}

impl fmt::Display for MoveRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Blow => "no Tick do Golpe não se anda",
            Self::Recovery => "na Recuperação só se anda pagando, como ação fora de hora",
            Self::NoPace => "falta o Deslocamento da peça",
        })
    }
}

/// O resultado de um Tick com o relógio.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StepOutcome {
    /// O Tick do chão (posições e saltos).
    pub tick: TickOutcome,
    /// As ordens que não andaram, e por quê.
    pub refused: BTreeMap<u32, MoveRefusal>,
}

/// O relógio da mesa: o Tick de agora, o sistema de tempo e o tempo de cada peça na luta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clock {
    tick: u32,
    mode: Mode,
    pieces: BTreeMap<u32, PieceClock>,
}

impl Clock {
    /// O relógio no Tick 1 (L2), sem peças.
    pub fn new(mode: Mode) -> Self {
        Self {
            tick: 1,
            mode,
            pieces: BTreeMap::new(),
        }
    }

    /// O Tick de agora: o próximo a se resolver.
    pub fn tick(&self) -> u32 {
        self.tick
    }

    /// O sistema de tempo.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Põe a peça na luta, livre. Se já estava, nada muda.
    pub fn join(&mut self, piece: u32) {
        self.pieces.entry(piece).or_default();
    }

    /// A ação em curso da peça, se houver.
    pub fn action(&self, piece: u32) -> Option<Action> {
        self.pieces.get(&piece)?.running.map(|r| r.action)
    }

    /// A fase da peça no Tick de agora; `None` se ela não está no relógio.
    pub fn phase(&self, piece: u32) -> Option<TimingPhase> {
        let p = self.pieces.get(&piece)?;
        Some(match p.running {
            None => TimingPhase::Idle,
            Some(r) => r
                .action
                .timing
                .phase(self.tick.saturating_sub(r.declared_at)),
        })
    }

    /// Aplica um evento da mesa, entre um Tick e outro. Se recusa, nada muda.
    pub fn apply(&mut self, event: ClockEvent) -> Result<(), ClockRefusal> {
        match event {
            ClockEvent::Declare { piece, action } => {
                let phase = self.phase(piece).ok_or(ClockRefusal::UnknownPiece)?;
                if phase != TimingPhase::Idle {
                    return Err(ClockRefusal::Busy(phase));
                }
                let tick = self.tick;
                if let Some(p) = self.pieces.get_mut(&piece) {
                    p.running = Some(Running {
                        action,
                        declared_at: tick,
                    });
                }
                Ok(())
            }
        }
    }

    /// A Defesa que a fase da peça cobra no Tick de agora (L7; combate.md, "O tempo de cada ataque", "Dois
    /// sistemas de tempo", "Investida" e "Golpe saltando"), sempre zero ou negativa:
    /// - Preparo: −2, com −2 a mais na Investida;
    /// - Golpe: −4, ou −2 para quem guarda com a outra arma;
    /// - Recuperação: no P/G/R, −2 por golpe pendurado (os da ação), e acaba nela; na versão simplificada, −2, qualquer que seja o número de golpes ("−2 até a próxima
    ///   ação");
    /// - Golpe saltando: −2 a mais no Preparo, no Golpe e na Recuperação;
    /// - livre: 0.
    ///
    /// As condições (Caído e as outras) são da mesa. `None` se a peça não está no relógio.
    pub fn guard(&self, piece: u32) -> Option<i32> {
        let phase = self.phase(piece)?;
        let Some(action) = self.action(piece) else {
            return Some(0);
        };
        let jumping = if action.jumping { -2 } else { 0 };
        Some(match phase {
            TimingPhase::Idle => 0,
            TimingPhase::Windup => -2 + if action.charge { -2 } else { 0 } + jumping,
            TimingPhase::Blow(_) => (if action.off_hand_guard { -2 } else { -4 }) + jumping,
            TimingPhase::Recovery => {
                let hanging = match self.mode {
                    // o teto da régua (1.000 Ticks) cabe folgado no i32
                    Mode::Pgr => i32::try_from(action.timing.blows()).unwrap_or(i32::MAX / 4),
                    Mode::Simplified => 1,
                };
                -2 * hanging + jumping
            }
        })
    }

    /// Escreve o relógio no hash, nesta ordem: o Tick (`u32`), o sistema (`u8`: 0 P/G/R, 1 simplificada), o
    /// número de peças (`u32`) e, peça a peça em ordem de número, o número (`u32`) e a ação (`u8` 0 sem ação; 1 e
    /// então o Preparo, os Golpes, a Recuperação e o Tick da declaração, em `u32`, e os três sinais num `u8`:
    /// Investida 1, saltando 2, guarda da outra mão 4).
    pub fn write(&self, c: &mut Canonical) {
        c.u32(self.tick).u8(match self.mode {
            Mode::Pgr => 0,
            Mode::Simplified => 1,
        });
        c.u32(u32::try_from(self.pieces.len()).unwrap_or(u32::MAX));
        for (id, p) in &self.pieces {
            c.u32(*id);
            match p.running {
                None => {
                    c.u8(0);
                }
                Some(r) => {
                    let t = r.action.timing;
                    let flags = u8::from(r.action.charge)
                        | (u8::from(r.action.jumping) << 1)
                        | (u8::from(r.action.off_hand_guard) << 2);
                    c.u8(1)
                        .u32(t.windup())
                        .u32(t.blows())
                        .u32(t.recovery())
                        .u32(r.declared_at)
                        .u8(flags);
                }
            }
        }
    }

    /// Quanto a peça pode andar neste Tick pela fase (L11): `Ok(None)` sem teto (livre, ou fora do relógio),
    /// `Ok(Some(cm))` com teto, ou a recusa.
    fn move_cap(&self, piece: u32, pace: Option<&Pace>) -> Result<Option<i32>, MoveRefusal> {
        let (Some(phase), Some(action)) = (self.phase(piece), self.action(piece)) else {
            return Ok(None);
        };
        match phase {
            TimingPhase::Idle => Ok(None),
            TimingPhase::Blow(_) => Err(MoveRefusal::Blow),
            TimingPhase::Recovery => Err(MoveRefusal::Recovery),
            TimingPhase::Windup => {
                let pace = pace.ok_or(MoveRefusal::NoPace)?;
                let cm = if action.charge {
                    // a Investida corre o Preparo: Arranque nos 3 primeiros Ticks, Corrida depois
                    let since = self
                        .pieces
                        .get(&piece)
                        .and_then(|p| p.running)
                        .map_or(0, |r| self.tick.saturating_sub(r.declared_at));
                    if since < DASH_TICKS {
                        pace.dash_cm
                    } else {
                        pace.run_cm
                    }
                } else {
                    pace.movement_cm
                };
                Ok(Some(cm.max(0)))
            }
        }
    }

    /// O relógio anda um Tick: a ação que terminou sai, e a peça fica livre.
    fn advance(&mut self) {
        self.tick = self.tick.saturating_add(1);
        let tick = self.tick;
        for p in self.pieces.values_mut() {
            if let Some(r) = p.running
                && r.action.timing.phase(tick.saturating_sub(r.declared_at)) == TimingPhase::Idle
            {
                p.running = None;
            }
        }
    }
}

/// A ordem com o passo cortado em `cap`.
fn capped(order: &Order, cap: i32) -> Order {
    let mut o = order.clone();
    match &mut o {
        Order::GoTo { speed, .. }
        | Order::GoAlong { speed, .. }
        | Order::Approach { speed, .. }
        | Order::Follow { speed, .. } => *speed = (*speed).min(cap),
    }
    o
}

/// Um Tick com o relógio: cada ordem passa pela fase da peça (L11), o chão anda ([`resolve_tick_full`]) e o
/// relógio passa ao Tick seguinte.
///
/// - Preparo: anda até o Deslocamento de Batalha; na Investida, até o Arranque nos 3 primeiros Ticks da ação e
///   até a Corrida depois. A ordem com passo maior é cortada no teto.
/// - Golpe: não anda ([`MoveRefusal::Blow`]).
/// - Recuperação: não anda ([`MoveRefusal::Recovery`]); andar ali é ação fora de hora, da parte b2.
/// - Livre, e a peça fora do relógio: anda como a ordem pede.
///
/// A ordem recusada fica de fora do Tick, e a peça fica onde está.
pub fn step(
    clock: &mut Clock,
    bodies: &BTreeMap<u32, Body>,
    orders: &BTreeMap<u32, Order>,
    field: Field<'_>,
    paces: &BTreeMap<u32, Pace>,
) -> StepOutcome {
    let mut allowed: BTreeMap<u32, Order> = BTreeMap::new();
    let mut refused = BTreeMap::new();
    for (id, order) in orders {
        match clock.move_cap(*id, paces.get(id)) {
            Ok(None) => {
                allowed.insert(*id, order.clone());
            }
            Ok(Some(cap)) => {
                allowed.insert(*id, capped(order, cap));
            }
            Err(why) => {
                refused.insert(*id, why);
            }
        }
    }
    let tick = resolve_tick_full(bodies, &allowed, field);
    clock.advance();
    StepOutcome { tick, refused }
}
