//! A Vida e as três marcas de dano de uma peça (ADR 0021, item 2): só a conta. Quem fere, quem cura e o que acontece com a
//! peça em 0 é do tabuleiro.
//!
//! As marcas só somam, e nenhuma vira outra: Vida = máxima − (agravado + letal + não letal), que pode ficar negativa.
//! Os números dos estados e da metade são os do livro (Vida, Ferimentos & Cura), conferidos com o `regras.json` em
//! `tests/wounds.rs`.

/// A maior Vida máxima.
pub const HP_MAX: i32 = 10_000;
/// O máximo de cada marca. Fica bem além da morte, que nunca passa de duas vezes a máxima.
pub const MARK_MAX: i32 = 100_000;

/// A marca que o dano deixa, da mais leve à mais grave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Harm {
    Nonlethal,
    Lethal,
    /// Não fecha com a cura comum.
    Aggravated,
}

/// O estado pela Vida que resta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WoundState {
    /// Saudável: de 61% para cima.
    Healthy,
    /// Machucado: de 31% a 60%.
    Hurt,
    /// Grave: de 11% a 30%.
    Severe,
    /// Crítico: de 1% a 10%.
    Critical,
    /// Desacordado: em 0 ou menos, com o agravado e o letal abaixo da máxima.
    Unconscious,
    /// Incapacitado: o agravado e o letal chegam à máxima.
    Incapacitated,
}

/// Por que a conta não se faz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WoundError {
    /// A máxima vai de 1 a [`HP_MAX`].
    BadMax,
    /// A marca, ou o que se soma a ela, é negativa ou passa de [`MARK_MAX`].
    BadMark,
}

/// A Vida de uma peça: a máxima e as três marcas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wounds {
    max: i32,
    nonlethal: i32,
    lethal: i32,
    aggravated: i32,
}

/// A metade da Vida máxima, para o limite da morte: a que não é exata sobe com Centelha e desce sem ela.
pub fn half(max: i32, has_spark: bool) -> i32 {
    max / 2 + if has_spark { max % 2 } else { 0 }
}

impl Wounds {
    /// Sem marca nenhuma.
    pub fn whole(max: i32) -> Result<Self, WoundError> {
        Self::new(max, 0, 0, 0)
    }

    pub fn new(max: i32, nonlethal: i32, lethal: i32, aggravated: i32) -> Result<Self, WoundError> {
        if !(1..=HP_MAX).contains(&max) {
            return Err(WoundError::BadMax);
        }
        if [nonlethal, lethal, aggravated]
            .iter()
            .any(|m| !(0..=MARK_MAX).contains(m))
        {
            return Err(WoundError::BadMark);
        }
        Ok(Self {
            max,
            nonlethal,
            lethal,
            aggravated,
        })
    }

    pub fn max(self) -> i32 {
        self.max
    }

    pub fn mark(self, harm: Harm) -> i32 {
        match harm {
            Harm::Nonlethal => self.nonlethal,
            Harm::Lethal => self.lethal,
            Harm::Aggravated => self.aggravated,
        }
    }

    /// A Vida que resta. Negativa abaixo de zero.
    pub fn hp(self) -> i32 {
        self.max - self.nonlethal - self.lethal - self.aggravated
    }

    /// Em 0 ou menos: desmaia, se nada a mantém acordada.
    pub fn is_out(self) -> bool {
        self.hp() <= 0
    }

    pub fn state(self) -> WoundState {
        if self.lethal + self.aggravated >= self.max {
            return WoundState::Incapacitated;
        }
        if self.is_out() {
            return WoundState::Unconscious;
        }
        // arredonda para baixo; o que não chega a 1% ainda é Crítico
        match self.hp() * 100 / self.max {
            61.. => WoundState::Healthy,
            31..=60 => WoundState::Hurt,
            11..=30 => WoundState::Severe,
            _ => WoundState::Critical,
        }
    }

    /// O dano, já sem a Absorção, inteiro na marca dada.
    pub fn hurt(self, harm: Harm, damage: i32) -> Result<Self, WoundError> {
        if !(0..=MARK_MAX).contains(&damage) {
            return Err(WoundError::BadMark);
        }
        let mut to = self;
        match harm {
            Harm::Nonlethal => to.nonlethal += damage,
            Harm::Lethal => to.lethal += damage,
            Harm::Aggravated => to.aggravated += damage,
        }
        Self::new(to.max, to.nonlethal, to.lethal, to.aggravated)
    }

    /// Só derrubar: o dano não letal que para em 0. O que sobra se perde, e em quem já está em 0 ou menos nada entra.
    pub fn knock_out(self, damage: i32) -> Result<Self, WoundError> {
        self.hurt(Harm::Nonlethal, damage.min(self.hp().max(0)))
    }

    /// A cura comum: fecha o não letal, depois o letal, e nunca o agravado. O que sobra se perde.
    pub fn heal(self, cure: i32) -> Result<Self, WoundError> {
        if cure < 0 {
            return Err(WoundError::BadMark);
        }
        let light = cure.min(self.nonlethal);
        let grave = (cure - light).min(self.lethal);
        Ok(Self {
            nonlethal: self.nonlethal - light,
            lethal: self.lethal - grave,
            ..self
        })
    }

    /// A cura própria do agravado: fecha só ele. O que sobra se perde.
    pub fn heal_aggravated(self, cure: i32) -> Result<Self, WoundError> {
        if cure < 0 {
            return Err(WoundError::BadMark);
        }
        Ok(Self {
            aggravated: self.aggravated - cure.min(self.aggravated),
            ..self
        })
    }

    /// A Vida em que se morre, com a `half` da máxima ([`half`]): cada ponto não letal a afasta, até a máxima inteira.
    pub fn death_line(self, half: i32) -> i32 {
        -half.saturating_add(self.nonlethal).min(self.max)
    }

    /// A Vida chegou ao limite da morte. Quem decide se morreu é o Mestre.
    pub fn is_past_death(self, half: i32) -> bool {
        self.hp() <= self.death_line(half)
    }
}
