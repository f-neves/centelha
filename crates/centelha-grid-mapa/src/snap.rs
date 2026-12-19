//! O encaixe do ponteiro (passo 2 da S4): em vértice, em aresta e a 45°/90° do ponto anterior, nessa ordem de
//! preferência, cada um só dentro da tolerância (em cm, a que a tela passa conforme o zoom).

use centelha_grid::map::Map;
use i_overlay::i_float::int::point::IntPoint;

use crate::geom::dist2_to_segment;

/// Onde o ponteiro encaixou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapKind {
    /// Num vértice de região ou ponta de muro.
    Vertex,
    /// Sobre um lado de região ou o eixo de um muro.
    Edge,
    /// Numa das oito direções a partir do ponto anterior.
    Angle,
    /// Em nenhum: o ponto como veio.
    Free,
}

/// O ponto encaixado e o tipo do encaixe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snap {
    /// O ponto, em cm.
    pub point: (i32, i32),
    /// O tipo.
    pub kind: SnapKind,
}

fn d2(a: (i32, i32), b: (i32, i32)) -> i64 {
    let (dx, dy) = (i64::from(a.0 - b.0), i64::from(a.1 - b.1));
    dx * dx + dy * dy
}

/// Os lados de tudo o que se encaixa: lados de região e eixos de muro.
fn segments(map: &Map) -> Vec<((i32, i32), (i32, i32))> {
    let mut out = Vec::new();
    for r in map.regions() {
        let pts = r.points();
        for k in 0..pts.len() {
            let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
            out.push(((a.x(), a.y()), (b.x(), b.y())));
        }
    }
    for w in map.walls() {
        out.push(((w.a().x(), w.a().y()), (w.b().x(), w.b().y())));
    }
    out
}

/// O ponto mais perto de `p` no segmento `a-b`, arredondado ao cm.
fn on_segment(p: (i32, i32), a: (i32, i32), b: (i32, i32)) -> (i32, i32) {
    let (dx, dy) = (i64::from(b.0 - a.0), i64::from(b.1 - a.1));
    let len2 = dx * dx + dy * dy;
    if len2 == 0 {
        return a;
    }
    let t = (i64::from(p.0 - a.0) * dx + i64::from(p.1 - a.1) * dy).clamp(0, len2);
    let r = |base: i32, d: i64| base + ((2 * d * t + len2).div_euclid(2 * len2)) as i32;
    (r(a.0, dx), r(a.1, dy))
}

/// Encaixa `p` no mapa, com `prev` o ponto anterior do traço (para o ângulo) e `tol` a tolerância em cm.
pub fn snap(map: &Map, p: (i32, i32), prev: Option<(i32, i32)>, tol: i32) -> Snap {
    let tol2 = i64::from(tol) * i64::from(tol);
    let segs = segments(map);
    let vertex = segs
        .iter()
        .flat_map(|&(a, b)| [a, b])
        .map(|v| (d2(v, p), v))
        .filter(|&(d, _)| d <= tol2)
        .min();
    if let Some((_, v)) = vertex {
        return Snap {
            point: v,
            kind: SnapKind::Vertex,
        };
    }
    let edge = segs
        .iter()
        .map(|&(a, b)| {
            let (n, d) = dist2_to_segment(
                IntPoint::new(p.0, p.1),
                IntPoint::new(a.0, a.1),
                IntPoint::new(b.0, b.1),
            );
            (n, d, a, b)
        })
        .filter(|&(n, d, _, _)| n <= i128::from(tol2) * d)
        .min_by(|x, y| (x.0 * y.1).cmp(&(y.0 * x.1)));
    if let Some((_, _, a, b)) = edge {
        return Snap {
            point: on_segment(p, a, b),
            kind: SnapKind::Edge,
        };
    }
    if let Some(q) = prev {
        // as oito direções: a projeção de p em cada uma, e a mais perto
        let dirs = [
            (1, 0),
            (1, 1),
            (0, 1),
            (-1, 1),
            (-1, 0),
            (-1, -1),
            (0, -1),
            (1, -1),
        ];
        let best = dirs
            .iter()
            .map(|&(dx, dy)| {
                let far = (q.0 + dx * 100_000, q.1 + dy * 100_000);
                on_segment(p, q, far)
            })
            .map(|c| (d2(c, p), c))
            .filter(|&(d, c)| d <= tol2 && c != q)
            .min();
        if let Some((_, c)) = best {
            return Snap {
                point: c,
                kind: SnapKind::Angle,
            };
        }
    }
    Snap {
        point: p,
        kind: SnapKind::Free,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::Editor;

    #[test]
    fn the_snap_prefers_the_vertex_then_the_edge_then_the_angle() {
        let mut e = Editor::blank("t", 2000, 2000).expect("mapa");
        e.add_walls(&[(100, 100), (1100, 100)], 10, true)
            .expect("muro");
        let m = e.map();
        assert_eq!(
            snap(m, (104, 97), None, 8),
            Snap {
                point: (100, 100),
                kind: SnapKind::Vertex
            }
        );
        assert_eq!(
            snap(m, (500, 106), None, 8),
            Snap {
                point: (500, 100),
                kind: SnapKind::Edge
            }
        );
        // 45° a partir de (300, 300): (503, 497) vai para (500, 500)
        assert_eq!(
            snap(m, (503, 497), Some((300, 300)), 8),
            Snap {
                point: (500, 500),
                kind: SnapKind::Angle
            }
        );
        assert_eq!(
            snap(m, (530, 497), Some((300, 300)), 8).kind,
            SnapKind::Free
        );
    }
}
