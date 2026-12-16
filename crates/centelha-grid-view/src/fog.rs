//! A névoa da cena de teste: uma textura R8 de uma célula a cada 25 cm (pesquisa 13, §2.9), com três estados num
//! byte: 0 nunca visto, 128 já visto, 255 visível agora. Na cena fixa, quem vê é a primeira peça (até 9 m), e a
//! metade oeste do mapa já foi vista. Na fatia que liga o motor, a visão sai dele; aqui é só o desenho.

use crate::scene::{FIRST, MAP_H, MAP_W};

/// Células por metro.
pub const CELLS_PER_M: f32 = 4.0;

/// A largura e a altura da textura, em células.
pub fn size() -> (usize, usize) {
    (
        (MAP_W * CELLS_PER_M) as usize,
        (MAP_H * CELLS_PER_M) as usize,
    )
}

/// Os bytes da textura, linha a linha (z), de oeste para leste (x).
pub fn cells() -> Vec<u8> {
    let (w, h) = size();
    let mut out = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let (x, z) = (
                (i as f32 + 0.5) / CELLS_PER_M,
                (j as f32 + 0.5) / CELLS_PER_M,
            );
            let (dx, dz) = (x - FIRST.0, z - FIRST.1);
            out.push(if dx * dx + dz * dz <= 81.0 {
                255
            } else if x < 21.0 {
                128
            } else {
                0
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_states_are_there() {
        let c = cells();
        let (w, h) = size();
        assert_eq!(c.len(), w * h);
        for v in [0u8, 128, 255] {
            assert!(c.contains(&v), "falta o estado {v}");
        }
    }
}
