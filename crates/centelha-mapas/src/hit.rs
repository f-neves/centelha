//! O que está sob o ponteiro.

use centelha_grid::Point;
use centelha_grid::geometry::point_in_polygon;
use centelha_grid::ground::Slope;

use crate::check::{far, nearest};
use crate::drawing::{Drawing, DrawnWall, Part};
use crate::edit::Chosen;
use crate::objects;

fn whole(p: Point) -> (f64, f64) {
    (f64::from(p.x()), f64::from(p.y()))
}

fn between(a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// O centímetro mais perto. Fora do que o motor aceita, nada.
fn cell((x, y): (f64, f64)) -> Option<Point> {
    // a conversão satura, e o que passa da faixa o `Point` recusa
    #[allow(clippy::cast_possible_truncation)]
    Point::new(x.round() as i32, y.round() as i32).ok()
}

/// O lugar de `p` no muro, em cm a partir da ponta `a`.
pub fn along(w: &DrawnWall, p: (f64, f64)) -> i32 {
    // dentro do muro: cabe no i32
    #[allow(clippy::cast_possible_truncation)]
    {
        between(nearest(p, w.a, w.b), whole(w.a)).round() as i32
    }
}

/// O muro mais perto de `p`, e o lugar nele. Conta a espessura, e `reach` cm além dela.
pub fn wall(d: &Drawing, p: (f64, f64), reach: f64) -> Option<(usize, i32)> {
    d.walls
        .iter()
        .enumerate()
        .map(|(i, w)| {
            let off = between(nearest(p, w.a, w.b), p) - f64::from(w.thickness) / 2.0;
            (off.max(0.0), i, w)
        })
        .filter(|(off, ..)| *off <= reach)
        // no cruzamento vale o de cima, que é o último
        .min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        .map(|(_, i, w)| (i, along(w, p)))
}

/// A parte sob `p`: a abertura, o muro, a beira, o objeto e, por baixo de tudo, o piso de cima.
pub fn part(d: &Drawing, p: (f64, f64), reach: f64) -> Option<Part> {
    if let Some((i, at)) = wall(d, p, reach) {
        let gap = d.walls.get(i).and_then(|w| {
            let on = |g: &crate::Gap| (g.from..=g.end()).contains(&at);
            w.gaps.iter().position(on)
        });
        return Some(gap.map_or(Part::Wall(i), |g| Part::Gap(i, g)));
    }
    let at = cell(p)?;
    let edge = d.edges.iter().position(|&(a, b)| far(at, a, b) <= reach);
    let object = || {
        let on = |o: &centelha_grid::map::Object| point_in_polygon(at, &o.outline);
        d.objects.iter().rposition(on)
    };
    let region = || {
        let on = |r: &centelha_grid::map::RegionPart| point_in_polygon(at, &r.points);
        d.regions.iter().rposition(on)
    };
    edge.map(Part::Edge)
        .or_else(|| object().map(Part::Object))
        .or_else(|| region().map(Part::Region))
}

/// Os pontos que se arrastam de uma parte, na ordem do [`crate::edit::vertex`]: os vértices do piso, e o começo e o fim da
/// rampa; ou as pontas do muro ou da beira.
pub fn points(d: &Drawing, part: Part) -> Vec<Point> {
    match part {
        Part::Region(i) => d.regions.get(i).map(|r| {
            let mut all = r.points.clone();
            if let Some(Slope::Ramp { from, to, .. }) = r.slope {
                all.extend([from, to]);
            }
            all
        }),
        Part::Wall(i) => d.walls.get(i).map(|w| vec![w.a, w.b]),
        Part::Edge(i) => d.edges.get(i).map(|&(a, b)| vec![a, b]),
        _ => None,
    }
    .unwrap_or_default()
}

/// O ponto mais perto de `p` entre os da parte, e qual é.
pub fn handle(d: &Drawing, part: Part, p: (f64, f64), reach: f64) -> Option<usize> {
    points(d, part)
        .into_iter()
        .enumerate()
        .map(|(i, q)| (between(whole(q), p), i))
        .filter(|(off, _)| *off <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| i)
}

/// Todos os pontos de uma parte: os de [`points`], ou o contorno do objeto, que não se arrasta ponto a ponto.
pub fn body(d: &Drawing, part: Part) -> Vec<Point> {
    match part {
        Part::Object(i) => d.objects.get(i).map(|o| o.outline.clone()),
        _ => None,
    }
    .unwrap_or_else(|| points(d, part))
}

/// O ponto que encaixa quando se arrasta o que está escolhido: o mais perto de `p` entre os das partes. Só com objetos, o meio
/// do mais perto.
pub fn anchor(d: &Drawing, chosen: &Chosen, p: (f64, f64)) -> Option<Point> {
    let nearest = |all: Vec<Point>| {
        let off = |q: &Point| between(whole(*q), p);
        all.into_iter().min_by(|a, b| off(a).total_cmp(&off(b)))
    };
    nearest(chosen.iter().flat_map(|part| points(d, *part)).collect()).or_else(|| {
        let middle = |part: &Part| match part {
            Part::Object(i) => objects::middle(d.objects.get(*i)?),
            _ => None,
        };
        nearest(chosen.iter().filter_map(middle).collect())
    })
}

/// Os pisos, os muros, as beiras e os objetos que cabem inteiros no retângulo.
pub fn boxed(d: &Drawing, a: (f64, f64), b: (f64, f64)) -> Chosen {
    let on = |v: f64, x: f64, y: f64| x.min(y) <= v && v <= x.max(y);
    let inside = |part: &Part| {
        body(d, *part)
            .into_iter()
            .map(whole)
            .all(|q| on(q.0, a.0, b.0) && on(q.1, a.1, b.1))
    };
    let regions = (0..d.regions.len()).map(Part::Region);
    regions
        .chain((0..d.walls.len()).map(Part::Wall))
        .chain((0..d.edges.len()).map(Part::Edge))
        .chain((0..d.objects.len()).map(Part::Object))
        .filter(inside)
        .collect()
}
