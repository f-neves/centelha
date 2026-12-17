//! A névoa: uma textura de uma célula a cada 25 cm (pesquisa 13, §2.9), com três estados num byte: 0 nunca visto,
//! 128 já visto, 255 visível agora. Quem decide o que cada peça vê é o motor (`vision`, tarefa G007); aqui é só a
//! grade e a textura.
//!
//! A mesma textura leva, no segundo canal, o terreno difícil (255 dentro, pelo `point_in_polygon` do motor no
//! centro de cada célula): o chão o pinta sem outra chamada de desenho.

use crate::scene::{MAP_H, MAP_W};

/// Células por metro.
pub const CELLS_PER_M: f32 = 4.0;

/// A largura e a altura da textura, em células.
pub fn size() -> (usize, usize) {
    (
        (MAP_W * CELLS_PER_M) as usize,
        (MAP_H * CELLS_PER_M) as usize,
    )
}

/// O lado da célula, em cm.
pub const CELL_CM: i32 = 25;

/// O centro da célula `(i, j)` em cm inteiros (`(x, y)` do motor).
pub fn cell_center(i: i32, j: i32) -> (i32, i32) {
    (i * CELL_CM + CELL_CM / 2, j * CELL_CM + CELL_CM / 2)
}

/// Os bytes da textura RG8: a névoa (`fog`, um byte por célula) e o terreno difícil, dois por célula.
pub fn texels(difficult: &[Vec<(i32, i32)>], fog: &[u8]) -> Vec<u8> {
    use centelha_grid::geometry::point_in_polygon;
    let polys: Vec<Vec<centelha_grid::Point>> = difficult
        .iter()
        .map(|p| p.iter().filter_map(|&q| crate::board::point(q)).collect())
        .collect();
    let (w, _) = size();
    let step = 100.0 / CELLS_PER_M;
    let mut out = Vec::new();
    for (k, &fog) in fog.iter().enumerate() {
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
    fn the_second_channel_marks_the_difficult_ground() {
        let (w0, h0) = size();
        let t = texels(&crate::scene::difficult(), &vec![0; w0 * h0]);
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
