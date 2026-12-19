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

/// O sinal da orientação de `c` em relação à reta `a-b`.
fn orient(a: IntPoint, b: IntPoint, c: IntPoint) -> i64 {
    let v = (i64::from(b.x) - i64::from(a.x)) * (i64::from(c.y) - i64::from(a.y))
        - (i64::from(b.y) - i64::from(a.y)) * (i64::from(c.x) - i64::from(a.x));
    v.signum()
}

/// O cruzamento próprio dos segmentos `p-q` e `r-s` (cada um cruza o outro por dentro), arredondado para o
/// inteiro mais perto.
fn crossing(p: IntPoint, q: IntPoint, r: IntPoint, s: IntPoint) -> Option<IntPoint> {
    if orient(p, q, r) * orient(p, q, s) >= 0 || orient(r, s, p) * orient(r, s, q) >= 0 {
        return None;
    }
    let (dx, dy) = (i128::from(q.x - p.x), i128::from(q.y - p.y));
    let (ex, ey) = (i128::from(s.x - r.x), i128::from(s.y - r.y));
    let (fx, fy) = (i128::from(r.x - p.x), i128::from(r.y - p.y));
    let den = dx * ey - dy * ex;
    let num = fx * ey - fy * ex;
    // p + d·num/den, arredondado ao mais perto (o meio para cima)
    let round = |base: i32, d: i128| {
        let (n, m) = (i128::from(base) * den + d * num, den);
        let (n, m) = if m < 0 { (-n, -m) } else { (n, m) };
        (2 * n + m).div_euclid(2 * m) as i32
    };
    Some(IntPoint::new(round(p.x, dx), round(p.y, dy)))
}

/// O arredondamento das bordas de uma camada antes das operações (pesquisa 14, §2.8, o arredondamento iterado
/// em miniatura): todo cruzamento entre lados de regiões diferentes vira um vértice das duas, já arredondado, e
/// todo vértice que fica sobre o lado de outra região, ou a menos de 1 cm dele, entra nesse lado. Repete até
/// nada mudar (teto de 8 voltas). Depois disso, os lados de duas regiões só se encontram em vértices das duas,
/// e as diferenças do `i_overlay` não criam ponto novo: a borda que uma corta na outra é a mesma nas duas.
pub fn snap(contours: &mut [IntContour]) {
    for _ in 0..8 {
        // o que entra em cada lado: (contorno, lado) -> pontos
        let mut add: std::collections::BTreeMap<(usize, usize), Vec<IntPoint>> =
            std::collections::BTreeMap::new();
        let boxes: Vec<_> = contours
            .iter()
            .map(|c| bbox(&vec![vec![c.clone()]]))
            .collect();
        for i in 0..contours.len() {
            for j in 0..contours.len() {
                if i == j || !boxes_near(boxes[i], boxes[j], 1) {
                    continue;
                }
                let (ci, cj) = (&contours[i], &contours[j]);
                for ki in 0..ci.len() {
                    let (p, q) = (ci[ki], ci[(ki + 1) % ci.len()]);
                    for kj in 0..cj.len() {
                        let (r, s) = (cj[kj], cj[(kj + 1) % cj.len()]);
                        if i < j
                            && let Some(x) = crossing(p, q, r, s)
                        {
                            add.entry((i, ki)).or_default().push(x);
                            add.entry((j, kj)).or_default().push(x);
                        }
                        if near_inside(r, p, q, 1) {
                            add.entry((i, ki)).or_default().push(r);
                        }
                    }
                }
            }
        }
        let mut changed = false;
        for (i, c) in contours.iter_mut().enumerate() {
            let n = c.len();
            let mut out = Vec::with_capacity(n);
            for k in 0..n {
                let (a, b) = (c[k], c[(k + 1) % n]);
                out.push(a);
                if let Some(points) = add.get_mut(&(i, k)) {
                    points.sort_by_key(|p| {
                        let (dx, dy) = (i64::from(p.x - a.x), i64::from(p.y - a.y));
                        dx * dx + dy * dy
                    });
                    points.dedup();
                    for &p in points.iter() {
                        if p != a && p != b && out.last() != Some(&p) {
                            out.push(p);
                            changed = true;
                        }
                    }
                }
            }
            *c = unspike(out);
        }
        if !changed {
            break;
        }
    }
}

/// Tira pontos repetidos em seguida e as pontas de ida e volta (`a, b, a` vira `a`), que a inserção pode criar
/// quando dois lados quase paralelos se cruzam e se tocam várias vezes.
fn unspike(mut c: IntContour) -> IntContour {
    loop {
        let n = c.len();
        if n < 3 {
            return c;
        }
        let drop = (0..n).find(|&k| {
            let (a, b, d) = (c[(k + n - 1) % n], c[k], c[(k + 1) % n]);
            a == b || a == d
        });
        match drop {
            Some(k) => {
                // em `a, b, a`, sai `b` e o segundo `a`; em `a, a`, sai um
                let (a, b) = (c[(k + n - 1) % n], c[k]);
                if a == b {
                    c.remove(k);
                } else {
                    let next = (k + 1) % n;
                    let (hi, lo) = if next > k { (next, k) } else { (k, next) };
                    c.remove(hi);
                    c.remove(lo);
                }
            }
            None => return c,
        }
    }
}

/// Se a região serve para a camada (as regras da pesquisa 14, §2.7, que o editor confere antes de aceitar):
/// 3 vértices ou mais, área de 400 cm² ou mais, e não fina demais: o dobro da área sobre o perímetro (perto da
/// largura média) de 2 cm ou mais. A tira fina de menos de 1 cm de largura é o caso em que o arredondamento
/// dos cruzamentos não tem como dar a mesma borda nas duas regiões.
pub fn region_ok(c: &[IntPoint]) -> bool {
    if c.len() < 3 {
        return false;
    }
    let area2 = crate::geom::area2(c).abs();
    let perimeter: i64 = (0..c.len())
        .map(|k| {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
            (dx * dx + dy * dy).isqrt()
        })
        .sum();
    area2 >= 800 && area2 >= 2 * perimeter
}

/// Uma camada limpa: as bordas arredondadas juntas (`snap`); cada região, na ordem, corta as de antes que ela
/// toca; as vazias saem; e as vizinhas são soldadas (`weld`), para os vértices que o `i_overlay` tirou do meio
/// de um lado reto voltarem.
pub fn clean_layer(regions: &[(u32, IntContour)]) -> Vec<(u32, IntShapes)> {
    let mut contours: Vec<IntContour> = regions.iter().map(|(_, c)| positive(c.clone())).collect();
    snap(&mut contours);
    let mut out: Vec<(u32, IntShapes)> = Vec::new();
    for ((source, _), contour) in regions.iter().zip(contours) {
        let a = union(std::slice::from_ref(&contour));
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
    // Medida 4 (só a sonda): sem a triangulação, o i_triangle sai do pacote.
    if shapes.is_empty() || cfg!(feature = "sem-triangulo") {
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
#[cfg_attr(feature = "sem-overlay", allow(dead_code))]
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

/// Medida 4 (só a sonda): sem a compilação, o i_overlay e o i_triangle saem do pacote (o compilado sai vazio).
#[cfg(feature = "sem-overlay")]
pub fn compile(map: &Map) -> Compiled {
    Compiled {
        width: map.width(),
        height: map.height(),
        floors: Vec::new(),
        difficult: Vec::new(),
        classes: Vec::new(),
    }
}

/// Compila o mapa, com as aberturas nos estados iniciais.
#[cfg(not(feature = "sem-overlay"))]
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

#[cfg(test)]
mod tests {
    use centelha_grid::map::Map;
    use proptest::prelude::*;

    use super::*;
    use crate::geom::shapes_area2;

    const SALA: &str = include_str!("../../centelha-grid/maps/sala-de-teste/mapa.json");

    fn intersect(a: &IntShapes, b: &IntShapes) -> IntShapes {
        Overlay::from_subj_and_clip(a, b).overlay(OverlayRule::Intersect, FillRule::NonZero)
    }

    fn union_all(list: &[IntShapes]) -> IntShapes {
        let all: IntShapes = list.iter().flatten().cloned().collect();
        Overlay::from_subj(&all).overlay(OverlayRule::Subject, FillRule::NonZero)
    }

    /// O que a medida 5 confere numa camada:
    /// - nenhuma sobreposição: a interseção de duas quaisquer tem área zero, e a soma das áreas é a da união;
    /// - a mesma borda: nenhum vértice de uma região fica sobre o lado de outra, ou a menos de 1 cm dele, sem
    ///   ser também vértice dela (sem "T" nem dente);
    /// - nenhuma fresta: a área do que muda entre a união de antes e a de depois (o ou-exclusivo) não passa do
    ///   que o arredondamento dobra, menos de 1 cm ao longo dos lados (o perímetro, no dobro da área). Contar
    ///   buracos não serve: duas regiões que se sobrepõem em menos de 1 cm fecham ou abrem um buraco grande
    ///   conforme o arredondamento do cruzamento, antes e depois.
    fn common_border(regions: &[(u32, IntContour)]) -> Result<(), String> {
        let layer = clean_layer(regions);
        let shapes: Vec<IntShapes> = layer.iter().map(|(_, s)| s.clone()).collect();
        for i in 0..shapes.len() {
            for j in i + 1..shapes.len() {
                let x = shapes_area2(&intersect(&shapes[i], &shapes[j]));
                if x != 0 {
                    return Err(format!("sobreposição {i} e {j}: {x}"));
                }
            }
        }
        let sum: i64 = shapes.iter().map(shapes_area2).sum();
        let joined = shapes_area2(&union_all(&shapes));
        if sum != joined {
            return Err(format!("soma {sum} e união {joined}"));
        }
        for i in 0..shapes.len() {
            for j in 0..shapes.len() {
                if i == j {
                    continue;
                }
                for v in shapes[i].iter().flatten().flatten() {
                    for c in shapes[j].iter().flatten() {
                        for k in 0..c.len() {
                            if near_inside(*v, c[k], c[(k + 1) % c.len()], 1) {
                                return Err(format!("vértice {v:?} de {i} no lado de {j}"));
                            }
                        }
                    }
                }
            }
        }
        let before: Vec<IntShapes> = regions
            .iter()
            .map(|(_, c)| union(std::slice::from_ref(&positive(c.clone()))))
            .collect();
        let (u0, u1) = (union_all(&before), union_all(&shapes));
        let perimeter: i64 = shapes
            .iter()
            .flatten()
            .flatten()
            .map(|c| {
                (0..c.len())
                    .map(|k| {
                        let (a, b) = (c[k], c[(k + 1) % c.len()]);
                        i64::from((a.x - b.x).abs() + (a.y - b.y).abs())
                    })
                    .sum::<i64>()
            })
            .sum();
        let changed = shapes_area2(
            &Overlay::from_subj_and_clip(&u0, &u1).overlay(OverlayRule::Xor, FillRule::NonZero),
        );
        if changed > perimeter {
            return Err(format!(
                "fresta: {changed} de área mudou, perímetro {perimeter}"
            ));
        }
        Ok(())
    }

    fn polygon() -> impl Strategy<Value = IntContour> {
        prop_oneof![
            // retângulo
            (0..900i32, 0..900i32, 10..400i32, 10..400i32).prop_map(|(x, y, w, h)| vec![
                IntPoint::new(x, y),
                IntPoint::new(x + w, y),
                IntPoint::new(x + w, y + h),
                IntPoint::new(x, y + h),
            ]),
            // triângulo qualquer (os dois sentidos)
            proptest::collection::vec((0..1000i32, 0..1000i32), 3)
                .prop_map(|v| v.into_iter().map(|(x, y)| IntPoint::new(x, y)).collect()),
            // polígono estrelado em volta de um centro
            (
                200..800i32,
                200..800i32,
                proptest::collection::vec(20..200i32, 5..9)
            )
                .prop_map(|(cx, cy, rs)| {
                    let n = rs.len() as i32;
                    rs.iter()
                        .enumerate()
                        .map(|(j, &r)| {
                            let (dx, dy) = crate::sample::octant(j as i32 * 8 / n);
                            IntPoint::new(cx + dx * r / 100, cy + dy * r / 100)
                        })
                        .collect()
                }),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(10_000))]

        /// Medida 5 da S4: 10.000 casos de 2 a 4 regiões na mesma camada.
        #[test]
        fn neighbours_share_the_same_border(
            list in proptest::collection::vec(polygon().prop_filter("região válida", |c| region_ok(c)), 2..5)
        ) {
            let regions: Vec<(u32, IntContour)> =
                list.into_iter().enumerate().map(|(i, c)| (i as u32, c)).collect();
            prop_assert_eq!(common_border(&regions), Ok(()));
        }
    }

    #[test]
    fn the_later_region_is_on_top() {
        let a = vec![
            IntPoint::new(0, 0),
            IntPoint::new(100, 0),
            IntPoint::new(100, 100),
            IntPoint::new(0, 100),
        ];
        let b: IntContour = a.iter().map(|p| IntPoint::new(p.x + 50, p.y)).collect();
        let layer = clean_layer(&[(0, a), (1, b)]);
        assert_eq!(shapes_area2(&layer[0].1), 2 * 50 * 100);
        assert_eq!(shapes_area2(&layer[1].1), 2 * 100 * 100);
    }

    #[test]
    fn the_room_compiles_and_the_doors_change_the_walkable_area() {
        let map = Map::from_json(SALA).unwrap_or_else(|_| std::process::abort());
        let c = compile(&map);
        assert_eq!(c.classes.len(), 3);
        for class in &c.classes {
            assert!(!class.triangles.is_empty());
            assert_eq!(class.triangles.len() % 3, 0);
            // a área triangulada é a área andável
            let tri: i64 = class
                .triangles
                .chunks(3)
                .map(|t| {
                    let p = |k: usize| {
                        let q = class.points[t[k] as usize];
                        IntPoint::new(q[0], q[1])
                    };
                    crate::geom::area2(&[p(0), p(1), p(2)]).abs()
                })
                .sum();
            assert_eq!(tri, shapes_area2(&from_shapes(&class.walkable)));
        }
        // a peça maior tem menos lugar
        let areas: Vec<i64> = c
            .classes
            .iter()
            .map(|k| shapes_area2(&from_shapes(&k.walkable)))
            .collect();
        assert!(areas[0] > areas[1] && areas[1] > areas[2], "{areas:?}");
        // a versão dos jogadores (a secreta vira muro) não anda mais que a do Mestre
        let p = compile(&map.for_players());
        assert!(shapes_area2(&from_shapes(&p.classes[0].walkable)) <= areas[0]);
        // o mesmo mapa dá o mesmo compilado
        assert_eq!(crate::codec::hash(&c), crate::codec::hash(&compile(&map)));
    }

    #[test]
    fn a_wall_keeps_the_piece_one_radius_and_a_margin_away() {
        let wall = |a: (i32, i32), b: (i32, i32)| {
            Wall::new(
                centelha_grid::Point::new(a.0, a.1).unwrap_or_else(|_| std::process::abort()),
                centelha_grid::Point::new(b.0, b.1).unwrap_or_else(|_| std::process::abort()),
                20,
            )
            .unwrap_or_else(|_| std::process::abort())
        };
        let obstacle = inflate(&[wall((0, 500), (1000, 500))], 50);
        let free = walkable(1000, 1000, &obstacle);
        let inside = |x: i32, y: i32| {
            let probe: IntShapes = vec![vec![vec![
                IntPoint::new(x, y),
                IntPoint::new(x + 1, y),
                IntPoint::new(x + 1, y + 1),
                IntPoint::new(x, y + 1),
            ]]];
            shapes_area2(&intersect(&free, &probe)) == 2
        };
        // 10 (meia espessura) + 50 (raio) + 1 (folga) = 61 cm do eixo
        assert!(!inside(500, 500 - 61));
        assert!(inside(500, 500 - 63));
        assert!(inside(500, 500 + 62));
    }
}
