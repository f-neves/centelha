//! Contas de geometria em inteiros que o editor e a compilação dividem: área com sinal, distância de ponto a
//! segmento, a conversão entre o `Point` do motor e o `IntPoint` do `i_overlay`.

use centelha_grid::Point;
use i_overlay::i_float::int::point::IntPoint;

/// Um contorno em cm.
pub type IntContour = Vec<IntPoint>;
/// Uma forma: o contorno de fora e os buracos.
pub type IntShape = Vec<IntContour>;
/// Uma lista de formas.
pub type IntShapes = Vec<IntShape>;

/// O ponto do motor como ponto do `i_overlay`.
pub fn ip(p: Point) -> IntPoint {
    IntPoint::new(p.x(), p.y())
}

/// O dobro da área com sinal de um contorno (fórmula do cadarço), em `i64`.
pub fn area2(contour: &[IntPoint]) -> i64 {
    let n = contour.len();
    let mut sum = 0i64;
    for i in 0..n {
        let (a, b) = (contour[i], contour[(i + 1) % n]);
        sum += i64::from(a.x) * i64::from(b.y) - i64::from(b.x) * i64::from(a.y);
    }
    sum
}

/// O dobro da área de uma forma: o contorno de fora menos os buracos, sem olhar o sentido de cada um.
pub fn shape_area2(shape: &IntShape) -> i64 {
    let mut parts = shape.iter().map(|c| area2(c).abs());
    let outer = parts.next().unwrap_or(0);
    outer - parts.sum::<i64>()
}

/// O dobro da área de uma lista de formas.
pub fn shapes_area2(shapes: &IntShapes) -> i64 {
    shapes.iter().map(shape_area2).sum()
}

/// O contorno no sentido da área positiva (anti-horário com y para cima), para a regra `NonZero` não cancelar
/// dois polígonos de sentidos opostos que se sobrepõem.
pub fn positive(mut contour: IntContour) -> IntContour {
    if area2(&contour) < 0 {
        contour.reverse();
    }
    contour
}

/// O quadrado da distância de `p` ao segmento `a-b`, como fração `num / den` (os dois em `i128`), sem raiz.
pub fn dist2_to_segment(p: IntPoint, a: IntPoint, b: IntPoint) -> (i128, i128) {
    let (dx, dy) = (i128::from(b.x - a.x), i128::from(b.y - a.y));
    let (px, py) = (i128::from(p.x - a.x), i128::from(p.y - a.y));
    let len2 = dx * dx + dy * dy;
    if len2 == 0 {
        return (px * px + py * py, 1);
    }
    let t = px * dx + py * dy;
    if t <= 0 {
        return (px * px + py * py, 1);
    }
    if t >= len2 {
        let (qx, qy) = (i128::from(p.x - b.x), i128::from(p.y - b.y));
        return (qx * qx + qy * qy, 1);
    }
    let cross = dx * py - dy * px;
    (cross * cross, len2)
}

/// Se `p` fica a menos de `d` cm do segmento `a-b`, entre as pontas (sem contar as pontas).
pub fn near_inside(p: IntPoint, a: IntPoint, b: IntPoint, d: i64) -> bool {
    if p == a || p == b {
        return false;
    }
    let (dx, dy) = (i128::from(b.x - a.x), i128::from(b.y - a.y));
    let (px, py) = (i128::from(p.x - a.x), i128::from(p.y - a.y));
    let len2 = dx * dx + dy * dy;
    let t = px * dx + py * dy;
    if len2 == 0 || t <= 0 || t >= len2 {
        return false;
    }
    let cross = dx * py - dy * px;
    cross * cross < i128::from(d) * i128::from(d) * len2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sq(x: i32, y: i32, s: i32) -> IntContour {
        vec![
            IntPoint::new(x, y),
            IntPoint::new(x + s, y),
            IntPoint::new(x + s, y + s),
            IntPoint::new(x, y + s),
        ]
    }

    #[test]
    fn the_area_has_a_sign_and_the_positive_turn_fixes_it() {
        let c = sq(0, 0, 10);
        assert_eq!(area2(&c), 200);
        let mut r = c.clone();
        r.reverse();
        assert_eq!(area2(&r), -200);
        assert_eq!(area2(&positive(r)), 200);
    }

    #[test]
    fn a_point_near_the_middle_of_an_edge_is_found_and_an_end_is_not() {
        let (a, b) = (IntPoint::new(0, 0), IntPoint::new(100, 0));
        assert!(near_inside(IntPoint::new(50, 0), a, b, 1));
        assert!(!near_inside(IntPoint::new(50, 1), a, b, 1));
        assert!(!near_inside(a, a, b, 1));
        assert!(!near_inside(IntPoint::new(-1, 0), a, b, 1));
        assert_eq!(
            dist2_to_segment(IntPoint::new(50, 3), a, b),
            (90_000, 10_000)
        );
    }
}
