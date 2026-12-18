//! Cair: o dano bruto da queda pela altura (livro, Ações · Corpo e Movimento, "Cair").
//!
//! O dano é de Impacto e é um valor fixo, não jogada: a tabela de Cair, com interpolação entre duas linhas
//! "arredondando para baixo", e "300 m ou mais" dando 304. A Absorção de Impacto (Vigor, Centelha e armadura) não
//! entra aqui: quem aplica o dano a tira. O Amortecer (Reflexiva, Destreza + Atletismo contra Dificuldade 10)
//! não tira dano bruto: o sucesso tira 4 m da altura efetiva, e cada Margem mais 3 m. A Circunstância (água,
//! neve, pedra, "anula as duas") e quem rola são de quem chama.
//!
//! Os números são os do livro, em constantes; o teste `fall_book` os compara com o capítulo. Tudo em inteiros:
//! a altura em centímetros, como o Grid mede a queda (`fall_height`).
//!
//! A altura segura por Tamanho (R76) e o teste abaixo dela (R77) entram depois, com a decisão do autor sobre a
//! altura que a tabela usa acima da altura segura.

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

/// O teto que o livro dá ao dano da queda ("304, teto em 355"). A tabela nunca passa de 304; o teto fica aqui
/// para a tela e para quem somar dano à queda.
pub const FALL_DAMAGE_CEILING: u32 = 355;

/// A Dificuldade do Amortecer.
pub const CUSHION_DIFFICULTY: i32 = 10;

/// O que o sucesso no Amortecer tira da altura efetiva, em cm.
pub const CUSHION_SUCCESS_CM: i32 = 400;

/// O que cada Margem do Amortecer tira a mais, em cm.
pub const CUSHION_MARGIN_CM: i32 = 300;

/// O dano bruto da tabela de Cair para a altura `height_cm`: entre duas linhas, a interpolação arredondada para
/// baixo; de 300 m para cima, 304. Abaixo da primeira linha (2 m), o livro de hoje não dá dano: a R77 pode mudar
/// esse trecho.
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

/// O resultado do Amortecer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CushionRoll {
    /// Não rolou (ou a Circunstância anulou a Reflexiva).
    NotRolled,
    /// Rolou e falhou: a altura fica a mesma.
    Failed,
    /// Passou, com `margins` Margens.
    Success { margins: u32 },
}

/// O dano bruto da queda de `height_cm` (a altura efetiva) depois do Amortecer: a tabela na altura que sobra,
/// nunca abaixo de zero.
pub fn cushioned_damage(height_cm: i32, roll: CushionRoll) -> u32 {
    let cut = match roll {
        CushionRoll::NotRolled | CushionRoll::Failed => 0,
        CushionRoll::Success { margins } => i64::from(CUSHION_SUCCESS_CM)
            .saturating_add(i64::from(CUSHION_MARGIN_CM).saturating_mul(i64::from(margins))),
    };
    let left = (i64::from(height_cm) - cut).max(0);
    table_damage(i32::try_from(left).unwrap_or(i32::MAX))
}
