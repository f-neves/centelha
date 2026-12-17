//! A névoa da cena de teste: uma textura R8 de uma célula a cada 25 cm (pesquisa 13, §2.9), com três estados num
//! byte: 0 nunca visto, 128 já visto, 255 visível agora. Na cena fixa, quem vê é a primeira peça (até 9 m), e a
//! metade oeste do mapa já foi vista. Na fatia que liga o motor, a visão sai dele; aqui é só o desenho.
//!
//! A mesma textura leva, no segundo canal, o terreno difícil (255 dentro, pelo `point_in_polygon` do motor no
//! centro de cada célula): o chão o pinta sem outra chamada de desenho.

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

/// O ponto (em metros) está visível agora: até 9 m de onde a primeira peça começa. É a visão de teste da cena
/// (fixa, desenhada na névoa); a de verdade sai do motor quando ele tiver visão.
pub fn seen_now(x: f32, z: f32) -> bool {
    let (dx, dz) = (x - FIRST.0, z - FIRST.1);
    dx * dx + dz * dz <= 81.0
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
            out.push(if seen_now(x, z) {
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

/// Os bytes da textura RG8: a névoa e o terreno difícil, dois por célula.
pub fn texels(difficult: &[Vec<(i32, i32)>]) -> Vec<u8> {
    use centelha_grid::geometry::point_in_polygon;
    let polys: Vec<Vec<centelha_grid::Point>> = difficult
        .iter()
        .map(|p| p.iter().filter_map(|&q| crate::board::point(q)).collect())
        .collect();
    let (w, _) = size();
    let step = 100.0 / CELLS_PER_M;
    let mut out = Vec::new();
    for (k, fog) in cells().into_iter().enumerate() {
        let (i, j) = (k % w, k / w);
        let c = (
            libm::roundf((i as f32 + 0.5) * step) as i32,
            libm::roundf((j as f32 + 0.5) * step) as i32,
        );
        let hard = crate::board::point(c)
            .is_some_and(|p| polys.iter().any(|poly| point_in_polygon(p, poly)));
        out.push(fog);
        out.push(if hard { 255 } else { 0 });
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

    #[test]
    fn the_second_channel_marks_the_difficult_ground() {
        let t = texels(&crate::scene::difficult());
        let (w, h) = size();
        assert_eq!(t.len(), w * h * 2);
        // O centro do lamaçal (14,1 m; 9,7 m) é difícil; o meio do mapa a oeste não.
        let at = |x: f32, z: f32| {
            let (i, j) = ((x * CELLS_PER_M) as usize, (z * CELLS_PER_M) as usize);
            t[(j * w + i) * 2 + 1]
        };
        assert_eq!(at(14.1, 9.7), 255);
        assert_eq!(at(3.0, 10.0), 0);
    }
}
