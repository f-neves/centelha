//! A compilação do mapa (plano do Grid §7.1, passo 5 da S4): o que o motor não guarda no `mapa.json` e a mesa
//! usa para andar e desenhar.
//!
//! 1. **Regiões limpas por camada.** As regiões de cada tipo (`piso` e `terreno-dificil`) não se sobrepõem: na
//!    ordem do arquivo, a que vem depois fica por cima, como tinta, e corta as de antes (`B = B - A`). Depois,
//!    todo vértice de uma região que fica a menos de 1 cm de um lado de outra da mesma camada entra nesse lado
//!    (o "soldar" da pesquisa 14, §2.8): assim as vizinhas dividem exatamente a mesma borda, sem fresta nem
//!    dente do arredondamento das operações.
//! 2. **Muros inflados por raio.** Para cada classe de peça (25, 50 e 100 cm de raio), o que barra o caminho
//!    (`Map::path_walls`: muros, portas fechadas, janelas, beiras e a borda do mapa) vira um traço de raio
//!    `metade da espessura + raio da peça + 1 cm`, com ponta e junção redondas, e a união dos traços sai do
//!    retângulo do mapa. O que sobra é onde o centro da peça pode ficar.
//! 3. **Triangulação** da área andável de cada classe (Delaunay, do `i_triangle`).
//!
//! Tudo em inteiros (`i32`, em cm), com o `i_overlay` e o `i_triangle` no modo inteiro: a mesma entrada dá a
//! mesma saída no nativo e no navegador (medida 6 da S4, pelo hash XXH64 do binário).

use centelha_grid::map::{Map, RegionKind};
use centelha_grid::path::Wall;
use i_overlay::core::fill_rule::FillRule;
use i_overlay::core::overlay::Overlay;
use i_overlay::core::overlay_rule::OverlayRule;
use i_overlay::i_float::int::angle::Angle;
use i_overlay::i_float::int::point::IntPoint;
use i_overlay::mesh::int::arc::ArcOptions;
use i_overlay::mesh::int::stroke::offset::IntStrokeOffset;
use i_overlay::mesh::int::style::{IntLineCap, IntLineJoin, IntStrokeStyle};
use i_triangle::int::triangulatable::IntTriangulatable;
use serde::{Deserialize, Serialize};

use crate::geom::{IntContour, IntShapes, ip, near_inside, positive};

/// Os raios de peça das classes, em cm.
pub const RADII: [i32; 3] = [25, 50, 100];

/// A folga somada ao raio do traço: a classe sempre arredondada para cima (plano do Grid §7.1).
pub const MARGIN: i32 = 1;

/// O passo dos arcos das pontas e junções: 1/64 de volta. O polígono fica por dentro do círculo, a no máximo
/// `r·(1 - cos(2,8°))`, 0,12% do raio: com o raio de 100 cm mais a espessura, menos que a folga de 1 cm.
const ARC_STEP: Angle = Angle::from_bits(1 << 26);

/// Uma lista de formas para gravar: cada forma é o contorno de fora e os buracos, cada contorno uma lista de
/// pontos `[x, y]` em cm.
pub type Shapes = Vec<Vec<Vec<[i32; 2]>>>;

/// Uma região limpa: o índice dela em `Map::regions` e o que sobrou dela depois das que vêm por cima.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clean {
    /// O índice em `Map::regions`.
    pub source: u32,
    /// As formas (a região pode ter se partido ou ganhado buraco).
    pub shapes: Shapes,
}

/// A área andável de uma classe de peça.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Class {
    /// O raio da peça, em cm.
    pub radius: i32,
    /// Onde o centro da peça pode ficar.
    pub walkable: Shapes,
    /// Os vértices da triangulação.
    pub points: Vec<[i32; 2]>,
    /// Os triângulos, três índices em `points` cada.
    pub triangles: Vec<u32>,
}

/// O resultado da compilação de um mapa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Compiled {
    /// A largura do mapa, em cm.
    pub width: i32,
    /// A altura do mapa, em cm.
    pub height: i32,
    /// Os pisos limpos.
    pub floors: Vec<Clean>,
    /// Os terrenos difíceis limpos.
    pub difficult: Vec<Clean>,
    /// Uma classe por raio de `RADII`.
    pub classes: Vec<Class>,
}

/// As formas do `i_overlay` para gravar.
pub fn to_shapes(shapes: &IntShapes) -> Shapes {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|c| c.iter().map(|p| [p.x, p.y]).collect())
                .collect()
        })
        .collect()
}

/// As formas gravadas de volta para o `i_overlay`.
pub fn from_shapes(shapes: &Shapes) -> IntShapes {
    shapes
        .iter()
        .map(|s| {
            s.iter()
                .map(|c| c.iter().map(|p| IntPoint::new(p[0], p[1])).collect())
                .collect()
        })
        .collect()
}

/// A união de contornos ou formas (regra `NonZero`): limpa auto-cruzamento e junta o que se sobrepõe.
pub fn union(contours: &[IntContour]) -> IntShapes {
    Overlay::from_subj(contours).overlay(OverlayRule::Subject, FillRule::NonZero)
}

/// `a - b`.
pub fn difference(a: &IntShapes, b: &IntShapes) -> IntShapes {
    Overlay::from_subj_and_clip(a, b).overlay(OverlayRule::Difference, FillRule::NonZero)
}

/// A caixa de uma lista de formas: `(x0, y0, x1, y1)`.
fn bbox(shapes: &IntShapes) -> Option<(i32, i32, i32, i32)> {
    let mut it = shapes.iter().flatten().flatten();
    let first = it.next()?;
    Some(it.fold(
        (first.x, first.y, first.x, first.y),
        |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)),
    ))
}

/// Se duas caixas se tocam ou ficam a até `d` cm.
fn boxes_near(a: Option<(i32, i32, i32, i32)>, b: Option<(i32, i32, i32, i32)>, d: i32) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.0 <= b.2 + d && b.0 <= a.2 + d && a.1 <= b.3 + d && b.1 <= a.3 + d,
        _ => false,
    }
}

/// Uma camada limpa: cada região, na ordem, corta as de antes que ela toca; as vazias saem; e as vizinhas são
/// soldadas (`weld`).
pub fn clean_layer(regions: &[(u32, IntContour)]) -> Vec<(u32, IntShapes)> {
    let mut out: Vec<(u32, IntShapes)> = Vec::new();
    for (source, contour) in regions {
        let a = union(std::slice::from_ref(&positive(contour.clone())));
        let a_box = bbox(&a);
        for (_, b) in out.iter_mut() {
            if boxes_near(bbox(b), a_box, 0) {
                *b = difference(b, &a);
            }
        }
        out.push((*source, a));
    }
    out.retain(|(_, s)| !s.is_empty());
    weld(&mut out);
    out
}

/// Põe em cada lado de cada região os vértices das outras que ficam a menos de 1 cm dele, até nada mudar (em
/// geral uma volta basta; o teto é 4).
pub fn weld(layer: &mut [(u32, IntShapes)]) {
    for _ in 0..4 {
        let mut changed = false;
        let boxes: Vec<_> = layer.iter().map(|(_, s)| bbox(s)).collect();
        for i in 0..layer.len() {
            for j in 0..layer.len() {
                if i == j || !boxes_near(boxes[i], boxes[j], 1) {
                    continue;
                }
                let others: Vec<IntPoint> =
                    layer[j].1.iter().flatten().flatten().copied().collect();
                for contour in layer[i].1.iter_mut().flatten() {
                    changed |= insert_near(contour, &others);
                }
            }
        }
        if !changed {
            break;
        }
    }
}

/// Insere no contorno cada ponto de `points` que fica a menos de 1 cm de um lado dele, entre as pontas do
/// lado. Diz se mudou.
fn insert_near(contour: &mut IntContour, points: &[IntPoint]) -> bool {
    let mut changed = false;
    let mut k = 0;
    while k < contour.len() {
        let (a, b) = (contour[k], contour[(k + 1) % contour.len()]);
        // o mais perto de `a` primeiro, para os pontos entrarem em ordem ao longo do lado
        let hit = points
            .iter()
            .filter(|&&p| near_inside(p, a, b, 1))
            .min_by_key(|p| {
                let (dx, dy) = (i64::from(p.x - a.x), i64::from(p.y - a.y));
                dx * dx + dy * dy
            });
        if let Some(&p) = hit {
            contour.insert(k + 1, p);
            changed = true;
        }
        k += 1;
    }
    changed
}

/// O que barra o caminho, inflado pelo raio `radius` da peça (com a folga de 1 cm): a união dos traços.
pub fn inflate(walls: &[Wall], radius: i32) -> IntShapes {
    let mut by_thickness: std::collections::BTreeMap<i32, Vec<IntContour>> =
        std::collections::BTreeMap::new();
    for w in walls {
        by_thickness
            .entry(w.thickness())
            .or_default()
            .push(vec![ip(w.a()), ip(w.b())]);
    }
    let arc = ArcOptions {
        max_step: ARC_STEP,
        ..ArcOptions::default()
    };
    let mut all: IntShapes = Vec::new();
    for (thickness, paths) in by_thickness {
        let r = (thickness + 1) / 2 + radius + MARGIN;
        let style = IntStrokeStyle::new(2 * r)
            .start_cap(IntLineCap::Round(arc))
            .end_cap(IntLineCap::Round(arc))
            .line_join(IntLineJoin::Round(arc));
        if let Ok(shapes) = paths.stroke(&style, false) {
            all.extend(shapes);
        }
    }
    Overlay::from_subj(&all).overlay(OverlayRule::Subject, FillRule::NonZero)
}

/// A área andável de uma classe: o retângulo do mapa menos os obstáculos inflados.
pub fn walkable(width: i32, height: i32, obstacles: &IntShapes) -> IntShapes {
    let rect: IntShapes = vec![vec![vec![
        IntPoint::new(0, 0),
        IntPoint::new(width, 0),
        IntPoint::new(width, height),
        IntPoint::new(0, height),
    ]]];
    difference(&rect, obstacles)
}

/// A triangulação de Delaunay das formas: os pontos e os índices.
pub fn triangulate(shapes: &IntShapes) -> (Vec<[i32; 2]>, Vec<u32>) {
    if shapes.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let t = shapes
        .triangulate()
        .into_delaunay()
        .into_raw()
        .into_triangulation::<u32>();
    (t.points.iter().map(|p| [p.x, p.y]).collect(), t.indices)
}

/// As regiões de um tipo, com o índice de cada uma em `Map::regions`.
fn layer(map: &Map, kind: RegionKind) -> Vec<(u32, IntContour)> {
    map.regions()
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind() == kind)
        .map(|(i, r)| {
            (
                u32::try_from(i).unwrap_or(u32::MAX),
                r.points().iter().map(|&p| ip(p)).collect(),
            )
        })
        .collect()
}

/// Compila o mapa, com as aberturas nos estados iniciais.
pub fn compile(map: &Map) -> Compiled {
    let clean = |kind| {
        clean_layer(&layer(map, kind))
            .into_iter()
            .map(|(source, shapes)| Clean {
                source,
                shapes: to_shapes(&shapes),
            })
            .collect()
    };
    let walls = map.path_walls();
    let classes = RADII
        .iter()
        .map(|&radius| {
            let free = walkable(map.width(), map.height(), &inflate(&walls, radius));
            let (points, triangles) = triangulate(&free);
            Class {
                radius,
                walkable: to_shapes(&free),
                points,
                triangles,
            }
        })
        .collect();
    Compiled {
        width: map.width(),
        height: map.height(),
        floors: clean(RegionKind::Floor),
        difficult: clean(RegionKind::Difficult),
        classes,
    }
}
