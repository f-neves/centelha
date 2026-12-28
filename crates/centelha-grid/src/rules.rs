//! Os números das regras do campo de batalha que o motor usa, cada um com a regra que o decide.
//! Número que não está aqui nem no livro não entra no motor.

use crate::map::Material;

/// O que cada porta aguenta: `(material, Absorção, Vida)` (regra do autor, 28/12/2026). Mudar um número não mexe no combate
/// gravado: a porta já ferida guarda a Vida que resta e a que tinha inteira.
pub const DOOR_TOUGHNESS: [(Material, u32, u32); 6] = [
    (Material::Light, 2, 20),
    (Material::Planks, 4, 25),
    (Material::Reinforced, 6, 35),
    (Material::Oak, 9, 45),
    (Material::Metal, 15, 60),
    (Material::Glass, 0, 5),
];

/// A Absorção e a Vida do material em [`DOOR_TOUGHNESS`].
pub(crate) fn door_toughness(material: Material) -> (u32, u32) {
    let line = DOOR_TOUGHNESS.iter().find(|l| l.0 == material);
    line.map_or((0, 1), |l| (l.1, l.2))
}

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
