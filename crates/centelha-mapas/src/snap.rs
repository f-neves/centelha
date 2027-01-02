//! O encaixe do ponteiro: o vértice mais perto, depois o muro, depois a grade de 50 cm.

use centelha_grid::Point;

use crate::check::nearest;
use crate::drawing::{Drawing, Part};
use crate::edit::Chosen;

/// O passo da grade, em cm. Ela só ajuda a desenhar: o tabuleiro não tem casas.
pub const GRID: i32 = 50;

/// Em que o ponteiro encaixou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    Vertex,
    /// O eixo de um muro, a tantos cm da ponta `a`.
    Wall(usize, i32),
    Grid,
    /// Em nada: o centímetro mais perto.
    Free,
}

/// O ponto encaixado, sempre dentro do mapa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapped {
    pub at: Point,
    pub to: To,
}

/// O centímetro mais perto, dentro do mapa.
fn round(d: &Drawing, (x, y): (f64, f64)) -> Option<Point> {
    // o `clamp` deixa o número na faixa do mapa antes da conversão; o NaN vira 0
    #[allow(clippy::cast_possible_truncation)]
    let whole = |v: f64, max: i32| v.round().clamp(0.0, f64::from(max.max(0))) as i32;
    Point::new(whole(x, d.width), whole(y, d.height)).ok()
}

/// Encaixa o ponteiro `p`, em cm do mapa. `reach` é a distância até onde o vértice e o muro puxam (a tela a tira do zoom); com
/// `off`, nada puxa. O que está em `skip`, que é o que se arrasta, não puxa a si mesmo.
pub fn snap(d: &Drawing, p: (f64, f64), reach: f64, off: bool, skip: &Chosen) -> Option<Snapped> {
    let free = round(d, p)?;
    if off {
        return Some(Snapped {
            at: free,
            to: To::Free,
        });
    }
    let far = |q: (f64, f64)| (q.0 - p.0).hypot(q.1 - p.1);
    let whole = |q: Point| (f64::from(q.x()), f64::from(q.y()));
    let walls = || {
        let all = d.walls.iter().enumerate();
        all.filter(|(i, _)| !skip.contains(&Part::Wall(*i)))
    };
    let regions = d.regions.iter().enumerate();
    let edges = d.edges.iter().enumerate();
    let vertices = walls()
        .flat_map(|(_, w)| [w.a, w.b])
        .chain(
            regions
                .filter(|(i, _)| !skip.contains(&Part::Region(*i)))
                .flat_map(|(_, r)| r.points.iter().copied()),
        )
        .chain(
            edges
                .filter(|(i, _)| !skip.contains(&Part::Edge(*i)))
                .flat_map(|(_, &(a, b))| [a, b]),
        );
    let best = vertices
        .map(|q| (far(whole(q)), q))
        .filter(|(f, _)| *f <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, at)) = best {
        return Some(Snapped { at, to: To::Vertex });
    }
    let best = walls()
        .map(|(i, w)| (far(nearest(p, w.a, w.b)), i, w))
        .filter(|(f, ..)| *f <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, i, w)) = best {
        let q = nearest(p, w.a, w.b);
        let (ax, ay) = whole(w.a);
        // dentro do muro: cabe no i32
        #[allow(clippy::cast_possible_truncation)]
        let along = (q.0 - ax).hypot(q.1 - ay).round() as i32;
        return Some(Snapped {
            at: w.at(along),
            to: To::Wall(i, along),
        });
    }
    let step = f64::from(GRID);
    let grid = ((p.0 / step).round() * step, (p.1 / step).round() * step);
    Some(Snapped {
        at: round(d, grid)?,
        to: To::Grid,
    })
}

/// O passo do objeto, em cm.
pub const STEP: i32 = 10;

/// Encaixa o meio de um objeto: de 10 em 10 cm, sem vértice nem muro que puxe. Assim ele encosta na parede, e não cai no eixo
/// dela.
pub fn step(d: &Drawing, p: (f64, f64), off: bool) -> Option<Snapped> {
    let step = f64::from(STEP);
    let (at, to) = if off {
        (p, To::Free)
    } else {
        let near = |v: f64| (v / step).round() * step;
        ((near(p.0), near(p.1)), To::Grid)
    };
    Some(Snapped {
        at: round(d, at)?,
        to,
    })
}
