//! Cair: o dano bruto da queda pela altura (livro, Ações · Corpo e Movimento, "Cair"; R77 de 18/12/2026).
//!
//! O dano é de Impacto e é um valor fixo, não jogada: a tabela de Cair, com interpolação entre duas linhas
//! "arredondando para baixo", e "300 m ou mais" dando 304. Antes da tabela vem o Amortecer (Reflexiva na queda;
//! no salto de propósito, parte do movimento): cada Dificuldade de 5 que o total supera tira 2 m da queda, e o
//! que sobra vai à tabela. Depois da tabela vem o fator do Tamanho da postura atual, arredondando para baixo.
//! Com dano (antes da Absorção), Caído; sem dano, de pé.
//!
//! A Absorção de Impacto (Vigor, Centelha e armadura) não entra aqui: quem aplica o dano a tira. Quem rola, o
//! total da jogada, a Circunstância e o "anula as duas" (de costas, Surpreso, Inconsciente) são de quem chama.
//!
//! Os números são os do livro, em constantes; o teste `fall_book` os compara com o capítulo. Tudo em inteiros:
//! a altura em centímetros, como o Grid mede a queda (`fall_height`).

use centelha_data::bestiary::Size;

/// A tabela de Cair: (altura em cm, dano). A primeira linha é a de 2 m; a última, a de "300 m ou mais".
pub const FALL_TABLE: [(i32, u32); 17] = [
    (200, 5),
    (300, 7),
    (500, 11),
    (700, 16),
    (1_000, 22),
    (1_200, 27),
    (1_500, 33),
    (2_000, 43),
    (2_500, 53),
    (3_000, 63),
    (4_000, 81),
    (5_000, 98),
    (7_500, 137),
    (10_000, 169),
    (15_000, 221),
    (20_000, 258),
    (30_000, 304),
];

/// O teto que o livro dá ao dano da queda ("304, teto em 355"). A tabela nunca passa de 304, e o fator do Tamanho
/// nunca aumenta o dano; o teto fica aqui para a tela e para quem somar dano à queda.
pub const FALL_DAMAGE_CEILING: u32 = 355;

/// O degrau da escada do Amortecer: cada Dificuldade de 5 que o total supera.
pub const CUSHION_STEP_DIFFICULTY: i32 = 5;

/// O que cada degrau do Amortecer tira da queda, em cm.
pub const CUSHION_STEP_CM: i32 = 200;

/// O dano bruto da tabela de Cair para a altura `height_cm`: entre duas linhas, a interpolação arredondada para
/// baixo; de 300 m para cima, 304. Abaixo da primeira linha (2 m), 0.
pub fn table_damage(height_cm: i32) -> u32 {
    let (first, last) = (FALL_TABLE[0], FALL_TABLE[FALL_TABLE.len() - 1]);
    if height_cm < first.0 {
        return 0;
    }
    if height_cm >= last.0 {
        return last.1;
    }
    let Some(w) = FALL_TABLE.windows(2).find(|w| height_cm < w[1].0) else {
        return last.1;
    };
    let ((h0, d0), (h1, d1)) = (w[0], w[1]);
    // d0 + (d1 − d0)·(h − h0)/(h1 − h0), com h0 <= h < h1 e d1 >= d0: tudo positivo, a divisão inteira é o piso
    let num = u64::from(d1 - d0) * u64::try_from(height_cm - h0).unwrap_or(0);
    let den = u64::try_from(h1 - h0).unwrap_or(1);
    d0 + u32::try_from(num / den).unwrap_or(0)
}

/// O Amortecer da queda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CushionRoll {
    /// Sem jogada: de costas, Surpreso, Inconsciente, Atordoado (a Circunstância que "anula as duas"). A queda vai
    /// inteira à tabela.
    NotRolled,
    /// Rolou: `total` é o total da jogada (o maior entre Destreza e Vigor + Atletismo, secundária Ginástica) e
    /// `circumstance` é a Circunstância (−4 na água funda, −2 na neve, +2 na pedra), que move a escada inteira.
    Rolled { total: i32, circumstance: i32 },
}

/// O que o Amortecer tira da queda, em cm: 2 m por Dificuldade de 5 que o total supera, com a Circunstância
/// movendo a escada (o total conta com a Circunstância de sinal trocado), nunca negativo e sem teto.
pub fn cushion_cm(roll: CushionRoll) -> i64 {
    match roll {
        CushionRoll::NotRolled => 0,
        CushionRoll::Rolled {
            total,
            circumstance,
        } => {
            let against = i64::from(total) - i64::from(circumstance);
            // superar a Dificuldade 5k é chegar a 5k + 1: os degraus vencidos são floor((total − 1) / 5)
            let steps = (against - 1)
                .div_euclid(i64::from(CUSHION_STEP_DIFFICULTY))
                .max(0);
            steps * i64::from(CUSHION_STEP_CM)
        }
    }
}

/// A altura que sobra para a tabela depois do Amortecer, em cm, nunca abaixo de zero.
pub fn cushioned_height_cm(height_cm: i32, roll: CushionRoll) -> i32 {
    let left = (i64::from(height_cm) - cushion_cm(roll)).max(0);
    i32::try_from(left).unwrap_or(i32::MAX)
}

/// O dano da tabela de Cair na altura que sobra depois do Amortecer, sem o fator do Tamanho.
pub fn cushioned_damage(height_cm: i32, roll: CushionRoll) -> u32 {
    table_damage(cushioned_height_cm(height_cm, roll))
}

/// O fator do Tamanho sobre o valor da tabela, como fração (numerador, denominador): Minúsculo 0, Miúdo ¼,
/// Pequeno ½, Médio ou maior 1.
pub fn size_factor(size: Size) -> (u32, u32) {
    match size {
        Size::Minuscule => (0, 1),
        Size::Tiny => (1, 4),
        Size::Small => (1, 2),
        Size::Medium | Size::Large | Size::Huge | Size::Immense | Size::Colossal => (1, 1),
    }
}

/// O dano `damage` vezes o fator do Tamanho, arredondando para baixo.
pub fn size_damage(damage: u32, size: Size) -> u32 {
    let (num, den) = size_factor(size);
    u32::try_from(u64::from(damage) * u64::from(num) / u64::from(den)).unwrap_or(u32::MAX)
}

/// A menor Dificuldade da escada do Amortecer que, superada, faz pousar sem dano a queda de `height_cm` para uma
/// criatura de Tamanho `size` (sem Circunstância; ela move a escada, e quem chama a aplica). `None` quando a queda
/// já não dá dano sem jogada (o Minúsculo, ou menos de 2 m). É o menor múltiplo de 5 cujos degraus deixam menos
/// de 2 m: `5 × floor(altura / 200)`; igualar a Dificuldade ainda é o degrau de baixo.
pub fn landing_difficulty(height_cm: i32, size: Size) -> Option<i32> {
    if fall(height_cm, CushionRoll::NotRolled, size).damage == 0 {
        return None;
    }
    // o menor k com altura − k·degrau abaixo da primeira linha (2 m): k = floor((altura − 2 m) / degrau) + 1,
    // com altura >= 2 m porque há dano; com o degrau de 2 m, é floor(altura / 200)
    let first = i64::from(FALL_TABLE[0].0);
    let steps = (i64::from(height_cm) - first).div_euclid(i64::from(CUSHION_STEP_CM)) + 1;
    i32::try_from(steps * i64::from(CUSHION_STEP_DIFFICULTY)).ok()
}

/// O resultado da queda.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fall {
    /// A altura que sobrou para a tabela, em cm.
    pub table_cm: i32,
    /// O dano bruto de Impacto: a tabela vezes o fator do Tamanho, antes da Absorção.
    pub damage: u32,
    /// Caído: houve dano (antes da Absorção, mesmo que ela o zere).
    pub prone: bool,
}

/// A queda de `height_cm` com o Amortecer `roll`, para uma criatura de Tamanho `size` (o da postura atual).
pub fn fall(height_cm: i32, roll: CushionRoll, size: Size) -> Fall {
    let table_cm = cushioned_height_cm(height_cm, roll);
    let damage = size_damage(table_damage(table_cm), size);
    Fall {
        table_cm,
        damage,
        prone: damage > 0,
    }
}
