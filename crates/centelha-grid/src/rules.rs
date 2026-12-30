//! Os números das regras do campo de batalha que o motor usa, cada um com a regra que o decide.
//! Número que não está aqui nem no livro não entra no motor.

use crate::door::Weapon;
use crate::map::{Material, ObjectKind, Toughness};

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

/// As armas boas contra cada material: `(material, armas)` (regra do autor, 28/12/2026). As outras dão metade do dano. No
/// vidro toda arma é boa, e o projétil não tem teto.
pub const DOOR_WEAPONS: [(Material, &[Weapon]); 6] = [
    (Material::Light, &[Weapon::Axe, Weapon::Impact]),
    (Material::Planks, &[Weapon::Axe, Weapon::Impact]),
    (Material::Reinforced, &[Weapon::Axe, Weapon::Impact]),
    (Material::Oak, &[Weapon::Axe, Weapon::Impact]),
    (Material::Metal, &[Weapon::Impact]),
    (Material::Glass, &Weapon::ALL),
];

/// O que passa do projétil que não é bom contra o material: no máximo 1 por golpe (regra do autor, 28/12/2026).
pub const DOOR_PROJECTILE_MAX: u32 = 1;

/// A Vida que um golpe tira da porta de `material` com a Absorção `absorption`: o dano rolado, pela metade para baixo se a
/// arma é ruim contra ele, mais o bônus, menos a Absorção.
pub(crate) fn door_damage(
    (material, absorption): (Material, u32),
    weapon: Weapon,
    (damage, bonus): (u32, u32),
) -> u32 {
    let line = DOOR_WEAPONS.iter().find(|l| l.0 == material);
    let good = line.is_some_and(|l| l.1.contains(&weapon));
    let rolled = if good { damage } else { damage / 2 };
    let through = rolled.saturating_add(bonus).saturating_sub(absorption);
    if weapon == Weapon::Projectile && !good {
        through.min(DOOR_PROJECTILE_MAX)
    } else {
        through
    }
}

/// O material do objeto diante do golpe: as armas boas contra ele são as da porta de tábuas.
pub(crate) const OBJECT_MATERIAL: Material = Material::Planks;

/// Uma linha de [`OBJECTS`]: o tipo, o peso em kg e a Absorção com a Vida.
pub type ObjectLine = (ObjectKind, Option<u32>, Option<(u32, u32)>);

/// O que cada objeto pesa e aguenta (regra do autor, 29/12/2026). A estátua de pedra não cai a
/// golpe, só no Romper 30, e o peso dela é o que o mapa disser.
pub const OBJECTS: [ObjectLine; 8] = [
    (ObjectKind::Chair, Some(5), Some((0, 5))),
    (ObjectKind::Table, Some(40), Some((2, 20))),
    (ObjectKind::OakTable, Some(100), Some((4, 25))),
    (ObjectKind::Crate, Some(40), Some((4, 25))),
    (ObjectKind::BoundChest, Some(60), Some((6, 35))),
    (ObjectKind::Barrel, Some(100), Some((4, 25))),
    (ObjectKind::Shelf, Some(120), Some((2, 20))),
    (ObjectKind::Statue, None, None),
];

/// O peso e a resistência do tipo em [`OBJECTS`].
pub(crate) fn object_numbers(kind: ObjectKind) -> (Option<u32>, Option<Toughness>) {
    let line = OBJECTS.iter().find(|l| l.0 == kind);
    line.map_or((None, None), |l| {
        let own = l.2.map(|(absorption, life)| Toughness { absorption, life });
        (l.1, own)
    })
}

/// Os dados de Impacto do objeto que cai em alguém, pelo peso em kg: 1d6 até 35 kg, 2d6 até 220 kg e 3d6 até 1,8 t (regra do
/// autor, 29/12/2026). Acima disso a regra não diz, e é `None`.
pub fn falling_dice(kg: u32) -> Option<u32> {
    [(35, 1), (220, 2), (1_800, 3)]
        .into_iter()
        .find_map(|(most, dice)| (kg <= most).then_some(dice))
}

/// Se quem levanta `overhead_lift` kg acima da cabeça tomba um objeto de `kg`: metade do peso contra o peso máximo P, que é o
/// dobro do que se levanta acima da cabeça (regra do autor, 29/12/2026).
pub fn topples(overhead_lift: u32, kg: u32) -> bool {
    kg <= overhead_lift.saturating_mul(4)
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
