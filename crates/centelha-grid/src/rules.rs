//! Os números das regras do campo de batalha que o motor usa, cada um com a regra que o decide.
//! Número que não está aqui nem no livro não entra no motor.

/// CB13 (R63, pergunta 119): "colado" é estar a até 1 m, de borda a borda, igual para todos os Tamanhos.
pub const CLOSE_CM: i32 = 100;

/// CB11 (R63, pergunta 114): cobertura parcial a partir de 30% do corpo coberto, em milésimos.
pub const PARTIAL_COVER_MILLIS: u32 = 300;

/// CB11 (R63, pergunta 114): cobertura pesada a partir de 70% do corpo coberto, em milésimos.
pub const HEAVY_COVER_MILLIS: u32 = 700;

/// CB11 (R63, pergunta 114): a tela marca "limítrofe" a menos de 5 pontos de um limite (30% ou 70%), em
/// milésimos.
pub const BORDERLINE_COVER_MILLIS: u32 = 50;

/// CB7 (R63, T175): mais de 50% do corpo dentro da área toma o dano inteiro, em milésimos.
pub const AREA_FULL_ABOVE_MILLIS: u32 = 500;

/// CB7 (R63, T175): mais de 10% (e até 50%) toma metade; 10% ou menos, metade com teste leve.
pub const AREA_HALF_ABOVE_MILLIS: u32 = 100;
