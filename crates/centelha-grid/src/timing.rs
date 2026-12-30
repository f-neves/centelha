//! A régua do tempo de uma ação (a fita do tempo, parte a): Preparo, Golpe e Recuperação em Ticks inteiros
//! (CB16), e a fase de cada Tick da ação.
//!
//! A régua é a do livro (combate.md, "Preparo, Golpe e Recuperação"): Preparo + Golpe + Recuperação =
//! Velocidade, e toda ação tem ao menos 1 Tick de Preparo e 1 de Golpe. Quem lê os dados e recusa número quebrado
//! é a fronteira (`centelha_engine::ticks`); aqui só entram inteiros. As leituras do livro que valem aqui são as
//! da lista de lacunas da fita, aceitas em 18/12/2026:
//!
//! - **L2:** o Tick da declaração é o primeiro do Preparo, e a peça fica livre no Tick seguinte ao último da
//!   Recuperação ([`Timing::phase`]).
//! - **L3:** a Rajada de n golpes é P / n / R + (n − 1), até o teto da classe ([`Timing::flurry`]); Mirar m Ticks
//!   (1 a 3) é P + m ([`Timing::aim`]).
//! - **L4:** a dupla tem o ciclo da arma mais lenta mais o `cicloExtra` da classe dela, 2 Golpes e a
//!   Recuperação que sobra ([`Timing::dual`]).
//! - **L6:** a mesma régua vale nos três modos (P/G/R, versão simplificada e Tick simultâneo); o modo muda quando se
//!   rola, e não a forma.

use std::fmt;

/// O maior ciclo que a régua aceita, em Ticks: folga larga sobre a Besta Grande (15) e a Arte esticada (28).
pub const MAX_CYCLE_TICKS: u32 = 1_000;

/// O teto do Mirar, em Ticks a mais de Preparo (combate.md, "Mirar": 1 Tick, +2; 2, +4; 3, +6, que é o teto).
pub const AIM_MAX_TICKS: u32 = 3;

/// Os Golpes da empunhadura dupla: um por mão (combate.md, "Empunhadura dupla").
pub const DUAL_BLOWS: u32 = 2;

/// O que a régua recusa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingError {
    /// Sem Preparo: toda ação tem ao menos 1 Tick de Preparo (combate.md: "Toda arma tem ao menos 1 Tick de
    /// Preparo").
    NoWindup,
    /// Sem Golpe.
    NoBlow,
    /// O ciclo passa de [`MAX_CYCLE_TICKS`].
    TooLong,
    /// A Rajada, o Mirar ou a dupla partem de uma linha que já tem mais de um Golpe.
    NotSingle,
    /// A Rajada pede zero golpes, ou mais que o teto da classe.
    FlurryOutsideCap,
    /// O Mirar fora de 1 a [`AIM_MAX_TICKS`] (sem Mirar é não chamar o `aim`).
    AimOutsideRange,
    /// O ciclo da dupla não cabe o Preparo e os dois Golpes.
    DualShort,
}

impl fmt::Display for TimingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoWindup => "toda ação tem ao menos 1 Tick de Preparo",
            Self::NoBlow => "toda ação tem ao menos 1 Tick de Golpe",
            Self::TooLong => "ciclo longo demais",
            Self::NotSingle => "a linha já tem mais de um Golpe",
            Self::FlurryOutsideCap => "a Rajada passa do teto da arma",
            Self::AimOutsideRange => "o Mirar vai de 1 a 3 Ticks",
            Self::DualShort => "o ciclo da dupla não cabe os dois Golpes",
        })
    }
}

impl std::error::Error for TimingError {}

/// A régua de uma ação: Preparo, Golpe e Recuperação, em Ticks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    windup: u32,
    blows: u32,
    recovery: u32,
}

/// A régua da Corrida e do Salto (combate.md: "Corrida ou Salto, ambas Velocidade 3"; "A Corrida é uma ação de
/// 3 Ticks"): Preparo 2, Golpe 1 e Recuperação 0. O livro dá só a Velocidade; a divisão é leitura do Grid: o
/// último Tick é o da chegada (ou do impulso), e não há Recuperação, porque a Corrida seguinte emenda. Ela só pesa
/// no espelho e no limiar, que valem antes do Golpe; o passo e a Defesa da Corrida e do Salto não olham a fase.
pub const MOVEMENT_TIMING: Timing = Timing {
    windup: 2,
    blows: 1,
    recovery: 0,
};

/// A régua de se levantar: Velocidade 3 (Combate, *Derrubar*), em 1/1/1, de pé no Tick da Ação. O livro dá só a Velocidade; a
/// divisão é leitura, e fica só aqui.
pub const STAND_TIMING: Timing = Timing {
    windup: 1,
    blows: 1,
    recovery: 1,
};

/// A régua de tombar um objeto: Velocidade 4, em 2/1/1 (regra do autor, 29/12/2026). O objeto cai no Tick da Ação.
pub const TOPPLE_TIMING: Timing = Timing {
    windup: 2,
    blows: 1,
    recovery: 1,
};

/// A régua de abrir e de fechar uma porta: um Tick de Preparo e o Tick da Ação.
pub(crate) const DOOR_TIMING: Timing = Timing {
    windup: 1,
    blows: 1,
    recovery: 0,
};

/// A régua de fechar uma porta depressa: só o Tick da Ação. É a única sem Preparo, e o [`Timing::new`] a recusa.
pub(crate) const DOOR_SLAM_TIMING: Timing = Timing {
    windup: 0,
    blows: 1,
    recovery: 0,
};

/// A régua de forçar uma fechadura: 10 Ticks de Preparo, e nada mais (regra do autor, 28/12/2026). É a única sem Tick da
/// Ação, e o [`Timing::new`] a recusa.
pub(crate) const DOOR_FORCE_TIMING: Timing = Timing {
    windup: 10,
    blows: 0,
    recovery: 0,
};

/// Em que fase a ação está num Tick, contado da declaração.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimingPhase {
    /// Preparo.
    Windup,
    /// Golpe: o índice do golpe na ação, a partir de 0 (a Rajada e a dupla têm mais de um).
    Blow(u32),
    /// Recuperação.
    Recovery,
    /// Livre: a ação acabou, e quem está livre declara no Tick (GLOSSARY, a parte do tempo de uma peça).
    Idle,
    /// A dívida: os Ticks de ação fora de hora, pagos depois da Recuperação, que empurram a próxima ação. Só o
    /// relógio (`clock`) dá esta fase; a régua de uma ação, não.
    Debt,
    /// L9: a Recuperação da queda, do Tick seguinte ao pouso em diante. Só o
    /// relógio (`clock`) dá esta fase.
    FallRest,
    /// L13: fora da luta, antes do Tick de entrada (a iniciativa diz quando a peça entra). Não declara, não anda
    /// e não reage. Só o relógio (`clock`) dá esta fase.
    OutOfCombat,
}

impl Timing {
    /// A régua com Preparo `windup`, `blows` Ticks de Golpe e Recuperação `recovery`.
    pub fn new(windup: u32, blows: u32, recovery: u32) -> Result<Self, TimingError> {
        if windup == 0 {
            return Err(TimingError::NoWindup);
        }
        if blows == 0 {
            return Err(TimingError::NoBlow);
        }
        let t = Self {
            windup,
            blows,
            recovery,
        };
        match t.cycle() {
            Some(c) if c <= MAX_CYCLE_TICKS => Ok(t),
            _ => Err(TimingError::TooLong),
        }
    }

    fn cycle(&self) -> Option<u32> {
        self.windup
            .checked_add(self.blows)
            .and_then(|s| s.checked_add(self.recovery))
    }

    /// Preparo, em Ticks.
    pub fn windup(&self) -> u32 {
        self.windup
    }

    /// Golpes (Ticks de Golpe).
    pub fn blows(&self) -> u32 {
        self.blows
    }

    /// Recuperação, em Ticks.
    pub fn recovery(&self) -> u32 {
        self.recovery
    }

    /// A Velocidade: Preparo + Golpe + Recuperação.
    pub fn speed(&self) -> u32 {
        // a soma foi conferida em `new` (até MAX_CYCLE_TICKS)
        self.windup + self.blows + self.recovery
    }

    /// A Rajada de `n` golpes com a mesma arma (L3): o mesmo Preparo, `n` Ticks de Golpe e 1 Tick de Recuperação a
    /// mais por golpe extra. `cap` é o teto da classe da arma (`combate.rajada.teto`). Parte da linha de um golpe só.
    pub fn flurry(&self, n: u32, cap: u32) -> Result<Self, TimingError> {
        if self.blows != 1 {
            return Err(TimingError::NotSingle);
        }
        if n == 0 || n > cap {
            return Err(TimingError::FlurryOutsideCap);
        }
        let extra = n - 1;
        let recovery = self
            .recovery
            .checked_add(extra)
            .ok_or(TimingError::TooLong)?;
        Self::new(self.windup, n, recovery)
    }

    /// Mirar `m` Ticks (L3): o Preparo cresce `m` (de 1 a [`AIM_MAX_TICKS`]; sem Mirar, não se chama o `aim`), e com ele a Velocidade. Na Rajada,
    /// vale só para o primeiro golpe, o único que tem Preparo: o resultado é o mesmo.
    pub fn aim(&self, m: u32) -> Result<Self, TimingError> {
        if m == 0 || m > AIM_MAX_TICKS {
            return Err(TimingError::AimOutsideRange);
        }
        let windup = self.windup.checked_add(m).ok_or(TimingError::TooLong)?;
        Self::new(windup, self.blows, self.recovery)
    }

    /// A empunhadura dupla (L4), a partir da linha da arma mais lenta das duas: o ciclo é a Velocidade dela mais
    /// `extra` (o `cicloExtra` da classe dela), com o Preparo dela, 2 Golpes e a Recuperação que sobra.
    pub fn dual(&self, extra: u32) -> Result<Self, TimingError> {
        if self.blows != 1 {
            return Err(TimingError::NotSingle);
        }
        let cycle = self
            .speed()
            .checked_add(extra)
            .ok_or(TimingError::TooLong)?;
        let recovery = cycle
            .checked_sub(self.windup)
            .and_then(|r| r.checked_sub(DUAL_BLOWS))
            .ok_or(TimingError::DualShort)?;
        Self::new(self.windup, DUAL_BLOWS, recovery)
    }

    /// A fase da ação `ticks` Ticks depois da declaração (L2): o Tick da declaração (0) é o primeiro do Preparo, e
    /// a partir de `speed()` a peça está livre.
    pub fn phase(&self, ticks: u32) -> TimingPhase {
        if ticks < self.windup {
            TimingPhase::Windup
        } else if ticks - self.windup < self.blows {
            TimingPhase::Blow(ticks - self.windup)
        } else if ticks < self.speed() {
            TimingPhase::Recovery
        } else {
            TimingPhase::Idle
        }
    }

    /// Os Ticks dos golpes, contados da declaração (0 = o Tick da declaração), em ordem.
    pub fn blow_ticks(&self) -> impl Iterator<Item = u32> + '_ {
        (0..self.blows).map(|k| self.windup + k)
    }
}
