//! O que está errado no desenho, e em que parte.
//!
//! O motor diz o erro, mas quase nunca o lugar. Por isso, quando o mapa inteiro não passa, cada parte vai sozinha ao motor, e
//! depois vai o que sobrou, sem as que falharam. Quem decide é sempre o motor; só duas coisas ele não tem como ver, porque
//! no mapa dele a porta já é um pedaço do muro: a abertura que passa da ponta e a que cobre outra.

use centelha_grid::GridError;
use centelha_grid::Point;
use centelha_grid::geometry::{point_in_polygon, segments_cross};
use centelha_grid::ground::Slope;
use centelha_grid::map::{Map, MapError, RegionKind, RegionPart};

use crate::drawing::{Drawing, DrawnWall, Part};
use crate::make::{COMBAT, parts, showing};

/// O que está errado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// A recusa do motor.
    Engine(GridError),
    /// A abertura não cabe no muro.
    GapOutside,
    /// A abertura cobre a anterior.
    GapOverlap,
    /// A espessura ou a altura do muro não serve.
    WallShape,
}

/// Um erro, com a parte; sem parte, é do mapa inteiro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Problem {
    pub part: Option<Part>,
    pub trouble: Trouble,
}

impl Problem {
    /// O erro em palavras, para quem desenha.
    pub fn text(&self) -> String {
        let text = match (self.trouble, self.part) {
            (Trouble::GapOutside, _) => "A abertura passa da ponta do muro.",
            (Trouble::GapOverlap, _) => "A abertura está por cima de outra.",
            (Trouble::WallShape, _) => "A espessura ou a altura deste muro não serve.",
            (Trouble::Engine(GridError::Map(e)), part) => match (e, part) {
                (MapError::DegenerateWall, Some(Part::Gap(..))) => "A abertura é estreita demais.",
                (MapError::DegenerateWall, _) => "Este muro não tem comprimento.",
                (MapError::DegenerateRegion, _) => "Este piso não fecha uma área.",
                (MapError::CrossingRegion, _) => "As bordas deste piso se cruzam.",
                (MapError::TooManyOpenings, _) => {
                    "O mapa tem portas e janelas demais: o máximo é 200."
                }
                (MapError::SecretInSeeThroughWall { .. }, _) => {
                    "Esta porta secreta se veria: o muro dela não tapa a visão."
                }
                (MapError::LowCeiling, _) => {
                    "O teto deste piso está na altura dele, ou abaixo. Suba o teto, ou deixe-o vazio."
                }
                (MapError::OutOfRange, Some(_)) => {
                    "Esta parte sai do mapa ou passa das medidas aceitas."
                }
                (MapError::OutOfRange, None) => {
                    "O mapa passa das medidas aceitas, ou tem muro demais."
                }
                (other, _) => return format!("O mapa não passa na conferência: {other}."),
            },
            (Trouble::Engine(other), _) => {
                return format!("O mapa não passa na conferência: {other}.");
            }
        };
        text.to_owned()
    }
}

/// O que não impede nada, mas costuma ser engano.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// A ponta do primeiro muro quase encosta no segundo, e sobra uma fresta.
    Chink { wall: usize, near: usize },
    /// O muro está fora de todo piso.
    OffFloor(usize),
    /// O grupo perceberia a porta secreta: o muro e a abertura.
    SecretShows(usize, usize),
    /// O objeto está em cima do muro, ou no vão de uma porta ou janela dele.
    ObjectOnWall { object: usize, wall: usize },
    /// O muro com topo passa do teto.
    WallOverCeiling(usize),
    /// O objeto não cabe debaixo do teto.
    ObjectOverCeiling(usize),
    /// O teto do piso `region` está na altura de outro piso que ele cobre, ou abaixo.
    CeilingUnderFloor { region: usize, floor: usize },
}

/// A conferência de um desenho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub problems: Vec<Problem>,
    /// O mapa do combate, se não há erro.
    pub map: Option<Map>,
}

/// Confere o desenho: os erros, cada um com a parte, e o mapa do combate quando não há nenhum.
pub fn check(d: &Drawing) -> Checked {
    let mut problems: Vec<Problem> = d
        .walls
        .iter()
        .enumerate()
        .flat_map(|(i, w)| own(i, w))
        .collect();
    let build = |keep: &dyn Fn(Part) -> bool| {
        let (p, origin) = parts(d, COMBAT, keep);
        Map::from_parts(p).map_err(|e| (e, origin))
    };
    if problems.is_empty()
        && let Ok(map) = build(&|_| true)
    {
        return Checked {
            problems,
            map: Some(map),
        };
    }
    // o papel sozinho: as medidas do mapa
    if let Err((e, _)) = build(&|_| false) {
        problems.push(Problem {
            part: None,
            trouble: Trouble::Engine(e),
        });
        return Checked {
            problems,
            map: None,
        };
    }
    let mut bad: Vec<Part> = problems.iter().filter_map(|p| p.part).map(whole).collect();
    let all = (0..d.regions.len())
        .map(Part::Region)
        .chain((0..d.walls.len()).map(Part::Wall))
        .chain((0..d.edges.len()).map(Part::Edge))
        .chain((0..d.objects.len()).map(Part::Object));
    for part in all {
        if bad.contains(&part) {
            continue;
        }
        if let Err((e, origin)) = build(&|p| p == part) {
            problems.push(Problem {
                part: Some(place(&e, &origin).unwrap_or_else(|| alone(d, part, &e))),
                trouble: Trouble::Engine(e),
            });
            bad.push(part);
        }
    }
    if let Err((e, origin)) = build(&|p| !bad.contains(&p)) {
        problems.push(Problem {
            part: place(&e, &origin),
            trouble: Trouble::Engine(e),
        });
    }
    Checked {
        problems,
        map: None,
    }
}

/// A parte que vai inteira ao motor: a abertura vai com o muro.
fn whole(part: Part) -> Part {
    match part {
        Part::Gap(w, _) => Part::Wall(w),
        other => other,
    }
}

/// O lugar que o próprio erro diz.
fn place(e: &GridError, origin: &[Part]) -> Option<Part> {
    match e {
        GridError::Map(MapError::SecretInSeeThroughWall { wall }) => usize::try_from(*wall)
            .ok()
            .and_then(|w| origin.get(w))
            .copied(),
        _ => None,
    }
}

/// No muro que falhou, a abertura sem largura depois do arredondamento é a culpada, se houver uma.
fn alone(d: &Drawing, part: Part, e: &GridError) -> Part {
    let (Part::Wall(i), GridError::Map(MapError::DegenerateWall)) = (part, e) else {
        return part;
    };
    d.walls
        .get(i)
        .and_then(|w| {
            w.gaps
                .iter()
                .position(|g| w.a != w.b && w.at(g.from) == w.at(g.end()))
        })
        .map_or(part, |g| Part::Gap(i, g))
}

/// O que só o desenho sabe de um muro.
fn own(i: usize, w: &DrawnWall) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut say = |part, trouble| {
        out.push(Problem {
            part: Some(part),
            trouble,
        });
    };
    let shape = centelha_grid::path::Wall::new(w.a, w.b, w.thickness)
        .and_then(|x| x.with_heights(w.base.unwrap_or(i32::MIN), w.top.unwrap_or(i32::MAX)));
    if shape.is_err() {
        say(Part::Wall(i), Trouble::WallShape);
    }
    let mut end = 0;
    for (g, gap) in w.gaps.iter().enumerate() {
        if !w.holds(gap) {
            say(Part::Gap(i, g), Trouble::GapOutside);
        } else if gap.from < end {
            say(Part::Gap(i, g), Trouble::GapOverlap);
        }
        end = end.max(gap.end());
    }
    out
}

/// A fresta que ainda parece engano, em cm. Mais larga que isto, é passagem.
const CHINK_MAX: f64 = 30.0;

/// Se os dois muros podem se encostar ou deixar uma fresta: a conta rápida, que poupa a de verdade num mapa grande.
fn neighbours(w: &DrawnWall, o: &DrawnWall) -> bool {
    let room = f64::from(w.thickness) / 2.0 + f64::from(o.thickness) / 2.0 + CHINK_MAX;
    let apart = |a: i32, b: i32, c: i32, d: i32| f64::from(a.min(b)) - f64::from(c.max(d)) > room;
    let off = |a: i32, b: i32, c: i32, d: i32| apart(a, b, c, d) || apart(c, d, a, b);
    !off(w.a.x(), w.b.x(), o.a.x(), o.b.x()) && !off(w.a.y(), w.b.y(), o.a.y(), o.b.y())
}

/// Os avisos do desenho. `map` é o do [`check`]: sem ele, não há como saber das portas secretas nem dos tetos.
pub fn warnings(d: &Drawing, map: Option<&Map>) -> Vec<Warning> {
    let shown = map.map(|m| showing(d, m)).unwrap_or_default();
    let shown = shown.into_iter().map(|(w, g)| Warning::SecretShows(w, g));
    let mut out: Vec<Warning> = shown.collect();
    for (i, w) in d.walls.iter().enumerate() {
        for end in [w.a, w.b] {
            let near = d.walls.iter().enumerate();
            let near = near.filter(|&(j, o)| j != i && neighbours(w, o));
            let gap = |o: &DrawnWall| {
                let body = f64::from(w.thickness) / 2.0 + f64::from(o.thickness) / 2.0;
                far(end, o.a, o.b) - body
            };
            // se a ponta já encosta em algum muro, não há fresta nela
            let mut closest: Option<(f64, usize)> = None;
            for (j, o) in near {
                let g = if segments_cross(w.a, w.b, o.a, o.b) {
                    0.0
                } else {
                    gap(o)
                };
                if closest.is_none_or(|(c, _)| g < c) {
                    closest = Some((g, j));
                }
            }
            if let Some((g, near)) = closest
                && g > 0.0
                && g <= CHINK_MAX
            {
                let chink = Warning::Chink { wall: i, near };
                // as duas pontas podem dar com o mesmo muro
                if out.last() != Some(&chink) {
                    out.push(chink);
                }
            }
        }
        let on = |p: Point| {
            d.regions
                .iter()
                .any(|r| r.kind == RegionKind::Floor && point_in_polygon(p, &r.points))
        };
        #[allow(clippy::cast_possible_truncation)]
        let middle = w.at((w.length() / 2.0) as i32);
        if ![w.a, middle, w.b].into_iter().any(on) {
            out.push(Warning::OffFloor(i));
        }
    }
    let on_wall = d.objects.iter().enumerate().filter_map(|(object, o)| {
        let wall = d.walls.iter().position(|w| covers_wall(&o.outline, w))?;
        Some(Warning::ObjectOnWall { object, wall })
    });
    out.extend(on_wall);
    out.extend(map.map(|m| low_ceilings(d, m)).unwrap_or_default());
    out
}

/// De quantos em quantos cm se olha o teto ao longo do muro.
const LOOK: i32 = 50;
/// Em quantas partes se divide cada lado do pedaço comum a dois pisos.
const SHARES: i32 = 12;

/// Onde o teto fica abaixo do que está debaixo dele. O teto e o chão de cada ponto são os do motor.
fn low_ceilings(d: &Drawing, map: &Map) -> Vec<Warning> {
    let roofs = d
        .regions
        .iter()
        .filter_map(|r| Some((r.ceiling?, frame(&r.points)?)));
    let roofs: Vec<(i32, Frame)> = roofs.collect();
    if roofs.is_empty() {
        return Vec::new();
    }
    let ground = map.ground();
    // a conta rápida, que poupa a de verdade num mapa grande: se algum teto por perto é mais baixo que isto
    let near = |points: &[Point], room: i32, top: i32| {
        frame(points).is_some_and(|f| roofs.iter().any(|(z, o)| *z < top && f.meets(o, room)))
    };
    let walls = d.walls.iter().enumerate().filter_map(|(i, w)| {
        let top = w.top.filter(|z| near(&[w.a, w.b], w.thickness, *z))?;
        let over = beside(w).any(|p| map.ceiling_at(p).is_some_and(|z| z < top));
        over.then_some(Warning::WallOverCeiling(i))
    });
    let objects = d.objects.iter().enumerate().filter_map(|(i, o)| {
        let under = || o.outline.iter().copied().chain(crate::objects::middle(o));
        let top = under().map(|p| ground.floor_at(p)).max()? + o.height;
        if !near(&o.outline, 0, top) {
            return None;
        }
        let over = under().any(|p| map.ceiling_at(p).is_some_and(|z| z < top));
        over.then_some(Warning::ObjectOverCeiling(i))
    });
    let floors = d.regions.iter().enumerate().filter_map(|(region, r)| {
        let z = r.ceiling?;
        let hits = |f: &RegionPart| {
            common(r, f).any(|p| map.ceiling_at(p) == Some(z) && ground.floor_at(p) >= z)
        };
        let others = d.regions.iter().enumerate();
        let mut others = others.filter(|(i, f)| *i != region && highest(f) >= Some(z));
        let (floor, _) = others.find(|(_, f)| hits(f))?;
        Some(Warning::CeilingUnderFloor { region, floor })
    });
    walls.chain(objects).chain(floors).collect()
}

/// A altura do ponto mais alto do piso com altura, ou mais: o plano da rampa não passa das pontas dela.
fn highest(r: &RegionPart) -> Option<i32> {
    match r.slope? {
        Slope::Flat(z) => Some(z),
        Slope::Ramp { z_from, z_to, .. } => Some(z_from.max(z_to)),
        Slope::Plane(_) => None,
    }
}

/// A caixa de uma lista de pontos.
struct Frame {
    x: (i32, i32),
    y: (i32, i32),
}

impl Frame {
    /// Se as duas se encostam, ou ficam a menos de `room` cm.
    fn meets(&self, o: &Self, room: i32) -> bool {
        let on = |a: (i32, i32), b: (i32, i32)| a.0 - room <= b.1 && b.0 - room <= a.1;
        on(self.x, o.x) && on(self.y, o.y)
    }
}

fn frame(points: &[Point]) -> Option<Frame> {
    let ends = |axis: fn(&Point) -> i32| {
        let all = || points.iter().map(axis);
        Some((all().min()?, all().max()?))
    };
    Some(Frame {
        x: ends(|p| p.x())?,
        y: ends(|p| p.y())?,
    })
}

/// Os pontos dos dois lados do muro, na face dele: no eixo, a divisa de duas salas não diria de qual é o teto.
fn beside(w: &DrawnWall) -> impl Iterator<Item = Point> {
    let (dx, dy) = (f64::from(w.b.x() - w.a.x()), f64::from(w.b.y() - w.a.y()));
    let size = w.length().max(1.0);
    let out = f64::from(w.thickness.max(2)) / 2.0;
    #[allow(clippy::cast_possible_truncation, reason = "a face do muro, em cm")]
    let (nx, ny) = (
        (-dy / size * out).round() as i32,
        (dx / size * out).round() as i32,
    );
    #[allow(clippy::cast_possible_truncation, reason = "o muro cabe no mapa")]
    let count = (size as i32 / LOOK).max(1);
    #[allow(clippy::cast_possible_truncation, reason = "o muro cabe no mapa")]
    let at = move |i: i32| (size * (f64::from(i) + 0.5) / f64::from(count)) as i32;
    (0..count).flat_map(move |i| {
        let p = w.at(at(i));
        [(nx, ny), (-nx, -ny)]
            .into_iter()
            .filter_map(move |(x, y)| Point::new(p.x() + x, p.y() + y).ok())
    })
}

/// Pontos espalhados por dentro do que os dois pisos têm em comum. Nenhum cai na borda da caixa: os pisos que só se encostam não
/// têm nenhum.
fn common(a: &RegionPart, b: &RegionPart) -> impl Iterator<Item = Point> {
    let span = |a: (i32, i32), b: (i32, i32)| {
        let (from, to) = (a.0.max(b.0), a.1.min(b.1));
        (to - from >= 2).then_some((from, to))
    };
    let at = |(from, to): (i32, i32), i: i32| {
        (from + (to - from) * (2 * i + 1) / (2 * SHARES)).clamp(from + 1, to - 1)
    };
    let frames = frame(&a.points).zip(frame(&b.points));
    let both = frames.and_then(|(a, b)| span(a.x, b.x).zip(span(a.y, b.y)));
    both.into_iter().flat_map(move |(xs, ys)| {
        (0..SHARES * SHARES).filter_map(move |i| {
            let p = Point::new(at(xs, i % SHARES), at(ys, i / SHARES)).ok()?;
            (point_in_polygon(p, &a.points) && point_in_polygon(p, &b.points)).then_some(p)
        })
    })
}

/// Quanto o objeto pode entrar no muro sem aviso, em cm: o encosto do muro inclinado, depois do arredondamento.
const TOUCH: f64 = 1.5;

/// Se o contorno entra no corpo do muro, com os vãos dele.
fn covers_wall(outline: &[Point], w: &DrawnWall) -> bool {
    let room = f64::from(w.thickness) / 2.0 - TOUCH;
    let sides = || outline.iter().zip(outline.iter().cycle().skip(1));
    sides().any(|(a, b)| {
        segments_cross(*a, *b, w.a, w.b)
            || far(*a, w.a, w.b) < room
            || far(w.a, *a, *b) < room
            || far(w.b, *a, *b) < room
    }) || point_in_polygon(w.a, outline)
}

/// A distância do ponto ao segmento, em cm.
pub(crate) fn far(p: Point, a: Point, b: Point) -> f64 {
    let (px, py) = nearest((f64::from(p.x()), f64::from(p.y())), a, b);
    (px - f64::from(p.x())).hypot(py - f64::from(p.y()))
}

/// O ponto do segmento mais perto de `p`.
pub(crate) fn nearest(p: (f64, f64), a: Point, b: Point) -> (f64, f64) {
    let (ax, ay) = (f64::from(a.x()), f64::from(a.y()));
    let (dx, dy) = (f64::from(b.x()) - ax, f64::from(b.y()) - ay);
    let size = dx * dx + dy * dy;
    if size == 0.0 {
        return (ax, ay);
    }
    let t = (((p.0 - ax) * dx + (p.1 - ay) * dy) / size).clamp(0.0, 1.0);
    (ax + dx * t, ay + dy * t)
}
