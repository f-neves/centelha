//! Quedas: o dano e o tempo da queda pela altura (livro, Ações · Corpo e Movimento, "Quedas"; R77 de 18/12/2026).
//!
//! Dois casos. **Aterrissar** ([`Landing::Land`]): quem cai livre e consciente testa o maior entre Destreza e Vigor
//! mais Atletismo (secundária Ginástica, com a penalidade da armadura) contra a Dificuldade da escada. Alcançou a
//! Dificuldade, chega de pé, e cada 6 acima dela tira 1d6; abaixo, toma o dano inteiro e fica Caído.
//! **Despencar** ([`Landing::Plummet`]): quem não pode agir não testa, toma o dano inteiro e fica sempre Caído.
//!
//! O dano é de dados (número de d6 mais um fixo, [`Damage`]): quem rola é o motor de regras. Até 30 m vem da
//! escada ([`LADDER`]); acima, é o valor fixo da tabela das grandes alturas ([`HIGH_TABLE`], interpolada para
//! baixo), e cada 6 acima da Dificuldade tira 3 dele. Depois da margem, o fator do Tamanho divide os dados e o
//! fixo, para baixo. A Absorção é só a da Centelha, 2 por ponto ([`spark_absorption`]), tirada do que se rolou;
//! nem o Vigor nem a armadura entram.
//!
//! O tempo conta pela altura inteira: os Ticks no ar ([`air_ticks`]), a Recuperação ([`recovery_ticks`]) e se a
//! ação em curso é interrompida ([`interrupts`]), com os limites do Tamanho (GitLab 200).
//!
//! Os números são os do livro, em constantes; o teste `fall_book` os compara com o capítulo. Tudo em inteiros: a
//! altura em centímetros, como o Grid mede a queda (`fall_height`).

use centelha_data::bestiary::Size;

/// A escada do Aterrissar: (altura em cm, Dificuldade, dados d6, fixo). Uma altura entre duas linhas usa a de
/// baixo; abaixo da primeira (1 m) não há teste nem dano.
pub const LADDER: [(i32, i32, u32, u32); 15] = [
    (100, 2, 0, 0),
    (200, 5, 0, 0),
    (300, 5, 0, 2),
    (400, 10, 1, 0),
    (500, 10, 2, 0),
    (600, 10, 2, 0),
    (700, 10, 3, 0),
    (800, 15, 3, 0),
    (900, 20, 4, 0),
    (1_000, 25, 5, 0),
    (1_200, 30, 7, 0),
    (1_500, 35, 9, 0),
    (2_000, 40, 12, 0),
    (2_500, 45, 15, 0),
    (3_000, 50, 18, 0),
];

/// A tabela das grandes alturas (acima de 30 m): (altura em cm, dano fixo). A primeira linha é a de 30 m; a
/// última, a de "300 m ou mais".
pub const HIGH_TABLE: [(i32, u32); 8] = [
    (3_000, 63),
    (4_000, 81),
    (5_000, 98),
    (7_500, 137),
    (10_000, 169),
    (15_000, 221),
    (20_000, 258),
    (30_000, 304),
];

/// O teto que o livro dá ao dano da queda ("304, teto em 355"), para a tela e para quem somar dano à queda.
pub const FALL_DAMAGE_CEILING: u32 = 355;

/// A margem que tira um degrau do dano: cada 6 acima da Dificuldade.
pub const MARGIN_STEP: i32 = 6;

/// O que cada degrau da margem tira do dano fixo acima de 30 m.
pub const HIGH_MARGIN_FLAT: u32 = 3;

/// Acima de 30 m, a Dificuldade sobe isto a cada [`HIGH_DIFFICULTY_EVERY_CM`] completos.
pub const HIGH_DIFFICULTY_STEP: i32 = 5;

/// A cada quantos cm, acima de 30 m, a Dificuldade sobe.
pub const HIGH_DIFFICULTY_EVERY_CM: i32 = 1_000;

/// Quanto cada ponto de Centelha absorve do dano da queda.
pub const SPARK_ABSORPTION: u32 = 2;

/// O dano da queda: `dice` d6 mais `flat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Damage {
    /// O número de d6.
    pub dice: u32,
    /// O valor fixo somado aos dados.
    pub flat: u32,
}

impl Damage {
    /// Sem dano: nenhum dado e nada fixo.
    pub fn is_zero(self) -> bool {
        self.dice == 0 && self.flat == 0
    }

    /// A média, em décimos (3,5 por d6), para quem compara alturas sem rolar.
    pub fn mean_tenths(self) -> u64 {
        u64::from(self.dice) * 35 + u64::from(self.flat) * 10
    }
}

/// Como a criatura chega ao chão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    /// Despencar: não pode agir (Atordoado, Paralisado, Imobilizado, Inconsciente, dormindo), ou caiu de costas ou
    /// Surpreso. Sem teste, o dano inteiro, sempre Caído.
    Plummet,
    /// Aterrissar: `total` é o total do teste e `circumstance` a Circunstância (−4 na água funda, −2 na neve, +2
    /// na pedra), que soma à Dificuldade.
    Land { total: i32, circumstance: i32 },
}

/// A linha da escada da altura: a de baixo, ou nenhuma abaixo de 1 m. Acima de 30 m, a de 30 m.
fn ladder_row(height_cm: i32) -> Option<(i32, i32, u32, u32)> {
    LADDER.iter().rev().find(|r| height_cm >= r.0).copied()
}

/// O valor fixo da tabela das grandes alturas: entre duas linhas, a interpolação arredondada para baixo; de 300 m
/// para cima, 304; até 30 m, o da linha de 30 m.
pub fn high_damage(height_cm: i32) -> u32 {
    let (first, last) = (HIGH_TABLE[0], HIGH_TABLE[HIGH_TABLE.len() - 1]);
    if height_cm <= first.0 {
        return first.1;
    }
    if height_cm >= last.0 {
        return last.1;
    }
    let Some(w) = HIGH_TABLE.windows(2).find(|w| height_cm < w[1].0) else {
        return last.1;
    };
    let ((h0, d0), (h1, d1)) = (w[0], w[1]);
    // d0 + (d1 − d0)·(h − h0)/(h1 − h0), com h0 <= h < h1 e d1 >= d0: tudo positivo, a divisão inteira é o piso
    let num = u64::from(d1 - d0) * u64::try_from(height_cm - h0).unwrap_or(0);
    let den = u64::try_from(h1 - h0).unwrap_or(1);
    d0 + u32::try_from(num / den).unwrap_or(0)
}

/// A queda passa de 30 m: o dano é o fixo da tabela das grandes alturas.
fn is_high(height_cm: i32) -> bool {
    height_cm > HIGH_TABLE[0].0
}

/// A Dificuldade do Aterrissar na altura `height_cm`, sem a Circunstância; nenhuma abaixo de 1 m. Acima de 30 m,
/// +5 a cada 10 m completos.
pub fn difficulty(height_cm: i32) -> Option<i32> {
    let row = ladder_row(height_cm)?;
    if !is_high(height_cm) {
        return Some(row.1);
    }
    let over =
        (i64::from(height_cm) - i64::from(HIGH_TABLE[0].0)) / i64::from(HIGH_DIFFICULTY_EVERY_CM);
    i32::try_from(i64::from(row.1) + over * i64::from(HIGH_DIFFICULTY_STEP)).ok()
}

/// O dano inteiro da queda de `height_cm`, antes do Tamanho e da Centelha: os dados da escada ou, acima de 30 m,
/// o fixo da tabela.
pub fn full_damage(height_cm: i32) -> Damage {
    match ladder_row(height_cm) {
        None => Damage::default(),
        Some(_) if is_high(height_cm) => Damage {
            dice: 0,
            flat: high_damage(height_cm),
        },
        Some((_, _, dice, flat)) => Damage { dice, flat },
    }
}

/// O que sobra depois de `steps` degraus de margem. Até 30 m, um dado por degrau, e o fixo (os 2 dos 3 m) sai
/// inteiro no primeiro; acima, 3 do fixo por degrau.
fn after_margin(height_cm: i32, full: Damage, steps: u32) -> Damage {
    if is_high(height_cm) {
        return Damage {
            dice: 0,
            flat: full
                .flat
                .saturating_sub(steps.saturating_mul(HIGH_MARGIN_FLAT)),
        };
    }
    Damage {
        dice: full.dice.saturating_sub(steps),
        flat: if steps > 0 { 0 } else { full.flat },
    }
}

/// O fator do Tamanho sobre os dados e o fixo, como fração (numerador, denominador): Minúsculo 0, Miúdo ¼,
/// Pequeno ½, Médio ou maior 1.
pub fn size_factor(size: Size) -> (u32, u32) {
    match size {
        Size::Minuscule => (0, 1),
        Size::Tiny => (1, 4),
        Size::Small => (1, 2),
        Size::Medium | Size::Large | Size::Huge | Size::Immense | Size::Colossal => (1, 1),
    }
}

/// O dano com o fator do Tamanho: os dados e o fixo divididos, para baixo.
pub fn size_damage(damage: Damage, size: Size) -> Damage {
    let (num, den) = size_factor(size);
    let part =
        |v: u32| u32::try_from(u64::from(v) * u64::from(num) / u64::from(den)).unwrap_or(u32::MAX);
    Damage {
        dice: part(damage.dice),
        flat: part(damage.flat),
    }
}

/// O resultado da queda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fall {
    /// O dano a rolar, com a margem e o Tamanho, antes da Centelha.
    pub damage: Damage,
    /// Caído: despencou, ou ficou abaixo da Dificuldade.
    pub prone: bool,
}

/// A queda de `height_cm` chegando ao chão por `landing`, para uma criatura de Tamanho `size` (o da postura
/// atual). Abaixo de 1 m, nada: sem dano e de pé, mesmo despencando.
pub fn fall(height_cm: i32, landing: Landing, size: Size) -> Fall {
    let full = full_damage(height_cm);
    let Some(base) = difficulty(height_cm) else {
        return Fall {
            damage: Damage::default(),
            prone: false,
        };
    };
    let (damage, prone) = match landing {
        Landing::Plummet => (full, true),
        Landing::Land {
            total,
            circumstance,
        } => {
            let margin = i64::from(total) - i64::from(base) - i64::from(circumstance);
            if margin < 0 {
                (full, true)
            } else {
                let steps = u32::try_from(margin / i64::from(MARGIN_STEP)).unwrap_or(u32::MAX);
                (after_margin(height_cm, full, steps), false)
            }
        }
    };
    Fall {
        damage: size_damage(damage, size),
        prone,
    }
}

/// O menor total do Aterrissar que chega de pé e sem dano na queda de `height_cm`, sem Circunstância (ela soma à
/// Dificuldade, e quem chama a aplica); nenhum abaixo de 1 m.
pub fn clean_total(height_cm: i32, size: Size) -> Option<i32> {
    let base = difficulty(height_cm)?;
    let full = full_damage(height_cm);
    // o maior número de degraus que pode faltar: um por dado, ou um por 3 do fixo acima de 30 m
    let most = full.dice + full.flat.div_ceil(HIGH_MARGIN_FLAT) + 1;
    let steps =
        (0..=most).find(|&s| size_damage(after_margin(height_cm, full, s), size).is_zero())?;
    i32::try_from(i64::from(base) + i64::from(steps) * i64::from(MARGIN_STEP)).ok()
}

/// O que a Centelha absorve do dano da queda: 2 por ponto.
pub fn spark_absorption(spark: u32) -> u32 {
    spark.saturating_mul(SPARK_ABSORPTION)
}

/// O dano final da queda: o que se rolou (`rolled`, os dados mais o fixo) menos 2 × Centelha, nunca abaixo de 0.
pub fn final_damage(rolled: u32, spark: u32) -> u32 {
    rolled.saturating_sub(spark_absorption(spark))
}

/// O tempo no ar por faixa: (até a altura em cm, Ticks). O número que fecha a faixa é dela.
pub const AIR_TICKS: [(i32, u32); 9] = [
    (200, 0),
    (500, 1),
    (800, 1),
    (2_000, 2),
    (3_000, 3),
    (5_000, 4),
    (10_000, 5),
    (20_000, 7),
    (30_000, 9),
];

/// Acima de 300 m, +1 Tick no ar a cada isto (cm), ou fração.
pub const AIR_TICK_EVERY_CM_ABOVE: i32 = 5_000;

/// Até esta altura (cm), a Recuperação é de 1 Tick depois do primeiro limite.
pub const RECOVERY_ONE_TICK_UPTO_CM: i64 = 2_000;

/// O teto da Recuperação acima de 20 m, em Ticks.
pub const RECOVERY_MAX_TICKS: u32 = 5;

/// Os Ticks no ar na queda de `height_cm`, iguais para todos os Tamanhos: até 2 m, instantâneo (0).
pub fn air_ticks(height_cm: i32) -> u32 {
    if let Some(&(_, t)) = AIR_TICKS.iter().find(|r| height_cm <= r.0) {
        return t;
    }
    let (top, t) = AIR_TICKS[AIR_TICKS.len() - 1];
    let over = i64::from(height_cm) - i64::from(top);
    let every = i64::from(AIR_TICK_EVERY_CM_ABOVE);
    let extra = over.div_euclid(every) + i64::from(over.rem_euclid(every) > 0);
    t.saturating_add(u32::try_from(extra).unwrap_or(u32::MAX))
}

/// Os dois limites da Recuperação, em cm: até o primeiro, nada (a ação continua); até o segundo, 1 Tick. Médio e
/// menores usam 5 m e 8 m; do Grande para cima, 3 e 5 vezes a altura do corpo (`body_cm`).
pub fn recovery_limits(size: Size, body_cm: i32) -> (i64, i64) {
    match size {
        Size::Large | Size::Huge | Size::Immense | Size::Colossal => {
            let body = i64::from(body_cm.max(0));
            (3 * body, 5 * body)
        }
        Size::Minuscule | Size::Tiny | Size::Small | Size::Medium => (500, 800),
    }
}

/// A ação em curso é interrompida pela queda de `height_cm`: acima do primeiro limite da Recuperação.
pub fn interrupts(height_cm: i32, size: Size, body_cm: i32) -> bool {
    i64::from(height_cm) > recovery_limits(size, body_cm).0
}

/// Os Ticks de Recuperação depois da queda de `height_cm` (para quem continua em condição de agir): nenhum até o
/// primeiro limite; 1 até o segundo e até 20 m; acima, os Ticks no ar, no máximo 5. O Minúsculo nunca entra em
/// Recuperação.
pub fn recovery_ticks(height_cm: i32, size: Size, body_cm: i32) -> u32 {
    if size == Size::Minuscule || !interrupts(height_cm, size, body_cm) {
        return 0;
    }
    let (_, second) = recovery_limits(size, body_cm);
    let h = i64::from(height_cm);
    if h <= second || h <= RECOVERY_ONE_TICK_UPTO_CM {
        return 1;
    }
    air_ticks(height_cm).min(RECOVERY_MAX_TICKS)
}
