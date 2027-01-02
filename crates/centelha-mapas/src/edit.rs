//! O que as ferramentas do editor fazem no desenho.
//!
//! Cada uma muda o desenho inteiro ou diz por que não. O meio do caminho não aparece: quem chama é o [`crate::Editor`], que
//! trabalha numa cópia.

use std::collections::BTreeSet;

use centelha_grid::Point;
use centelha_grid::geometry::point_in_polygon;
use centelha_grid::ground::Slope;
use centelha_grid::map::{
    DoorMake, DoorState, Opener, OpeningKind, OpeningPart, RegionKind, RegionPart,
};

use crate::drawing::{Drawing, DrawnWall, Gap, Part};
use crate::hit;

/// A espessura do muro novo, em cm: a dos mapas prontos.
pub const THICK: i32 = 20;
/// A largura da porta e da janela novas, em cm.
pub const OPENING: i32 = 100;
/// A menor largura que o editor dá a uma abertura, em cm.
pub const OPENING_MIN: i32 = 30;
/// A altura do nível novo e do alto da rampa nova, em cm: o que se sobe num passo é menos que isto.
pub const LEVEL: i32 = 100;
/// A altura do teto que a sala nova propõe, em cm acima do piso.
pub const CEILING: i32 = 300;
/// O menor lado de uma sala ou de um piso retangular, em cm.
pub const ROOM_MIN: i32 = 50;
/// O maior lado do mapa no editor, em cm (ADR 0023).
pub const SIDE_MAX: i32 = 10_000;

/// Por que a ferramenta não fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// O desenho abriu trancado.
    Locked,
    /// A parte não existe mais.
    Missing,
    /// Pequeno demais para ser uma sala, um piso, um muro ou uma abertura.
    TooSmall,
    /// Ficaria fora do mapa.
    OffMap,
    /// A abertura não cabe no muro.
    NoRoom,
    /// Há outra abertura ali.
    Taken,
    /// A porta e a janela só nascem num muro.
    NoWall,
    /// Só a porta fechada se esconde.
    SecretOpen,
    /// O objeto pequeno ou grande demais.
    ObjectSize,
    /// Os dois pontos da escala estão perto demais.
    GuidePoints,
    /// A imagem não tem tamanho que sirva, ou ficaria grande ou pequena demais.
    GuideSize,
}

impl Refusal {
    /// A recusa em palavras.
    pub fn text(self) -> &'static str {
        match self {
            Self::Locked => {
                "Este desenho tem partes que esta versão do editor não conhece. Dá para ver, mas não para mudar."
            }
            Self::Missing => "Esta parte não existe mais.",
            Self::TooSmall => "Ficou pequeno demais.",
            Self::OffMap => "Não cabe no mapa.",
            Self::NoRoom => "A abertura não cabe neste muro.",
            Self::Taken => "Já há uma abertura aqui.",
            Self::NoWall => "Clique num muro: a porta e a janela ficam nele.",
            Self::SecretOpen => "Só a porta fechada pode ser secreta.",
            Self::ObjectSize => "O objeto mede de 10 cm a 10 m de lado, e até 10 m de altura.",
            Self::GuidePoints => "Os dois pontos estão perto demais um do outro.",
            Self::GuideSize => "A imagem ficaria grande ou pequena demais.",
        }
    }
}

type Done<T = ()> = Result<T, Refusal>;

fn inside(d: &Drawing, x: i32, y: i32) -> Done<Point> {
    if (0..=d.width).contains(&x) && (0..=d.height).contains(&y) {
        Point::new(x, y).map_err(|_| Refusal::OffMap)
    } else {
        Err(Refusal::OffMap)
    }
}

/// Os lados do retângulo de dois cantos: x0, y0, x1, y1.
fn sides(d: &Drawing, a: Point, b: Point) -> Done<[i32; 4]> {
    let out = [
        a.x().min(b.x()),
        a.y().min(b.y()),
        a.x().max(b.x()),
        a.y().max(b.y()),
    ];
    let [x0, y0, x1, y1] = out;
    inside(d, x0, y0)?;
    inside(d, x1, y1)?;
    if x1 - x0 < ROOM_MIN || y1 - y0 < ROOM_MIN {
        return Err(Refusal::TooSmall);
    }
    Ok(out)
}

fn new_wall(a: Point, b: Point) -> DrawnWall {
    DrawnWall {
        a,
        b,
        thickness: THICK,
        base: None,
        top: None,
        hides: true,
        gaps: Vec::new(),
    }
}

/// O piso ou o terreno difícil pelos vértices.
///
/// # Errors
///
/// Com menos de três vértices, ou com um fora do mapa.
pub fn region(d: &mut Drawing, kind: RegionKind, points: &[Point]) -> Done<Part> {
    for p in points {
        inside(d, p.x(), p.y())?;
    }
    if points.len() < 3 {
        return Err(Refusal::TooSmall);
    }
    d.regions.push(RegionPart {
        kind,
        points: points.to_vec(),
        slope: None,
        ceiling: None,
    });
    Ok(Part::Region(d.regions.len() - 1))
}

/// O piso ou o terreno difícil retangular, por dois cantos.
///
/// # Errors
///
/// Pequeno demais, ou fora do mapa.
pub fn rect(d: &mut Drawing, kind: RegionKind, a: Point, b: Point) -> Done<Part> {
    let [x0, y0, x1, y1] = sides(d, a, b)?;
    let corners = [
        inside(d, x0, y0)?,
        inside(d, x1, y0)?,
        inside(d, x1, y1)?,
        inside(d, x0, y1)?,
    ];
    region(d, kind, &corners)
}

/// O nível retangular: um piso com altura própria.
///
/// # Errors
///
/// As de [`rect`].
pub fn level(d: &mut Drawing, a: Point, b: Point) -> Done<Part> {
    let made = rect(d, RegionKind::Floor, a, b)?;
    set_slope(d, made, Some(Slope::Flat(LEVEL)))?;
    Ok(made)
}

/// A rampa retangular: sobe do chão a [`LEVEL`] ao longo do lado maior, de `a` para `b`.
///
/// # Errors
///
/// As de [`rect`].
pub fn ramp(d: &mut Drawing, a: Point, b: Point) -> Done<Part> {
    let made = rect(d, RegionKind::Floor, a, b)?;
    let (mx, my) = (i32::midpoint(a.x(), b.x()), i32::midpoint(a.y(), b.y()));
    let wide = (b.x() - a.x()).abs() >= (b.y() - a.y()).abs();
    let (from, to) = if wide {
        (inside(d, a.x(), my)?, inside(d, b.x(), my)?)
    } else {
        (inside(d, mx, a.y())?, inside(d, mx, b.y())?)
    };
    let slope = Slope::Ramp {
        from,
        z_from: 0,
        to,
        z_to: LEVEL,
    };
    set_slope(d, made, Some(slope))?;
    Ok(made)
}

/// Dá ao piso uma altura, uma rampa, ou nada (ele fica na altura do que estiver por baixo).
///
/// # Errors
///
/// Não é piso, ou a rampa não tem comprimento.
pub fn set_slope(d: &mut Drawing, part: Part, slope: Option<Slope>) -> Done {
    let Part::Region(i) = part else {
        return Err(Refusal::Missing);
    };
    let r = d.regions.get_mut(i).ok_or(Refusal::Missing)?;
    if r.kind != RegionKind::Floor {
        return Err(Refusal::Missing);
    }
    if let Some(Slope::Ramp { from, to, .. }) = slope
        && from == to
    {
        return Err(Refusal::TooSmall);
    }
    r.slope = slope;
    Ok(())
}

/// Se a região pode mudar de teto: o piso, e o terreno difícil que já veio com um.
pub fn takes_ceiling(r: &RegionPart) -> bool {
    r.kind == RegionKind::Floor || r.ceiling.is_some()
}

/// Dá a cada piso o teto `to`, em cm a partir do nível 0, ou nenhum. O resto fica como está. Se ele serve, quem diz é a conferência.
///
/// # Errors
///
/// Não há piso nenhum entre as partes.
pub fn set_ceiling(d: &mut Drawing, parts: &Chosen, to: Option<i32>) -> Done {
    let mut any = false;
    for part in parts {
        if let Part::Region(i) = part
            && let Some(r) = d.regions.get_mut(*i)
            && takes_ceiling(r)
        {
            r.ceiling = to;
            any = true;
        }
    }
    if any { Ok(()) } else { Err(Refusal::Missing) }
}

/// A altura do piso com altura que está no ponto; da rampa, a do alto. Sem nenhum, 0.
fn floor_near(d: &Drawing, p: Point) -> i32 {
    let under = |r: &&RegionPart| r.slope.is_some() && point_in_polygon(p, &r.points);
    match d.regions.iter().rev().find(under).and_then(|r| r.slope) {
        Some(Slope::Flat(z)) => z,
        Some(Slope::Ramp { z_from, z_to, .. }) => z_from.max(z_to),
        _ => 0,
    }
}

/// O caminho da rampa que cobre o polígono pelo lado maior da caixa dele, para o piso que vira rampa.
pub fn ramp_over(points: &[Point], z_from: i32, z_to: i32) -> Option<Slope> {
    let xs = points.iter().map(|p| p.x());
    let ys = points.iter().map(|p| p.y());
    let (x0, x1) = (xs.clone().min()?, xs.max()?);
    let (y0, y1) = (ys.clone().min()?, ys.max()?);
    let (mx, my) = (i32::midpoint(x0, x1), i32::midpoint(y0, y1));
    let (from, to) = if x1 - x0 >= y1 - y0 {
        ((x0, my), (x1, my))
    } else {
        ((mx, y0), (mx, y1))
    };
    Some(Slope::Ramp {
        from: Point::new(from.0, from.1).ok()?,
        z_from,
        to: Point::new(to.0, to.1).ok()?,
        z_to,
    })
}

/// Põe o piso por cima dos outros: onde dois se cobrem, vale o último.
///
/// # Errors
///
/// A parte não é um piso do desenho.
pub fn raise(d: &mut Drawing, part: Part) -> Done<Part> {
    let Part::Region(i) = part else {
        return Err(Refusal::Missing);
    };
    if i >= d.regions.len() {
        return Err(Refusal::Missing);
    }
    let r = d.regions.remove(i);
    d.regions.push(r);
    Ok(Part::Region(d.regions.len() - 1))
}

/// As beiras de uma linha de pontos, uma por trecho. O ponto repetido se pula.
///
/// # Errors
///
/// As de [`wall`].
pub fn edge(d: &mut Drawing, points: &[Point]) -> Done<Vec<Part>> {
    let from = d.edges.len();
    for (a, b) in segments(d, points)? {
        d.edges.push((a, b));
    }
    Ok((from..d.edges.len()).map(Part::Edge).collect())
}

/// Os trechos com comprimento de uma linha de pontos.
fn segments(d: &Drawing, points: &[Point]) -> Done<Vec<(Point, Point)>> {
    for p in points {
        inside(d, p.x(), p.y())?;
    }
    let pairs = points.iter().zip(points.iter().skip(1));
    let out: Vec<_> = pairs
        .filter(|(a, b)| a != b)
        .map(|(a, b)| (*a, *b))
        .collect();
    if out.is_empty() {
        return Err(Refusal::TooSmall);
    }
    Ok(out)
}

/// A sala: o piso e os quatro muros, pelos dois cantos. Os muros deitados passam meia espessura de cada ponta, para o canto ficar
/// cheio. O teto fica a [`CEILING`] do piso que há no meio dela; no fosso, a [`CEILING`] do nível 0, que é o que o motor conta como o
/// piso dela.
///
/// # Errors
///
/// Pequena demais, ou fora do mapa.
pub fn room(d: &mut Drawing, a: Point, b: Point) -> Done<Vec<Part>> {
    let [x0, y0, x1, y1] = sides(d, a, b)?;
    let middle = inside(d, i32::midpoint(x0, x1), i32::midpoint(y0, y1))?;
    let ceiling = floor_near(d, middle).max(0) + CEILING;
    let floor = rect(d, RegionKind::Floor, a, b)?;
    set_ceiling(d, &Chosen::from([floor]), Some(ceiling))?;
    let mut made = vec![floor];
    let (w0, w1) = ((x0 - THICK / 2).max(0), (x1 + THICK / 2).min(d.width));
    for [ax, ay, bx, by] in [
        [w0, y0, w1, y0],
        [x1, y0, x1, y1],
        [w1, y1, w0, y1],
        [x0, y1, x0, y0],
    ] {
        made.extend(wall(d, &[inside(d, ax, ay)?, inside(d, bx, by)?])?);
    }
    Ok(made)
}

/// Os muros de uma linha de pontos, um por trecho. O ponto repetido se pula.
///
/// # Errors
///
/// Nenhum trecho com comprimento, ou um ponto fora do mapa.
pub fn wall(d: &mut Drawing, points: &[Point]) -> Done<Vec<Part>> {
    let from = d.walls.len();
    for (a, b) in segments(d, points)? {
        d.walls.push(new_wall(a, b));
    }
    Ok((from..d.walls.len()).map(Part::Wall).collect())
}

fn wall_of(d: &mut Drawing, i: usize) -> Done<&mut DrawnWall> {
    d.walls.get_mut(i).ok_or(Refusal::Missing)
}

/// Se a abertura cabe no muro sem cobrir as outras.
fn fits(w: &DrawnWall, gap: &Gap) -> Done {
    if !w.holds(gap) {
        return Err(Refusal::NoRoom);
    }
    if w.gaps
        .iter()
        .any(|o| gap.from < o.end() && o.from < gap.end())
    {
        return Err(Refusal::Taken);
    }
    Ok(())
}

/// Põe a abertura no lugar dela na ordem, e devolve a posição.
fn insert(w: &mut DrawnWall, gap: Gap) -> usize {
    let at = w.gaps.partition_point(|o| o.from < gap.from);
    w.gaps.insert(at, gap);
    at
}

/// O comprimento em que a abertura cabe, em cm inteiros.
fn room_for(w: &DrawnWall) -> i32 {
    // no máximo a diagonal do maior mapa: cabe no i32
    #[allow(clippy::cast_possible_truncation)]
    {
        w.length().round() as i32
    }
}

/// Uma porta ou janela no muro, com o meio a `at` cm da ponta `a`. Perto da ponta, ela encosta nela.
///
/// # Errors
///
/// O muro curto demais, ou outra abertura no lugar.
pub fn opening(d: &mut Drawing, wall: usize, kind: OpeningKind, at: i32) -> Done<Part> {
    let w = wall_of(d, wall)?;
    let size = room_for(w);
    if size < OPENING_MIN {
        return Err(Refusal::NoRoom);
    }
    let width = OPENING.min(size);
    let gap = Gap {
        from: at.saturating_sub(width / 2).clamp(0, size - width),
        width,
        part: OpeningPart {
            kind,
            initial: DoorState::Closed,
            secret: false,
            opener: Opener::Everyone,
            make: DoorMake::usual(kind),
        },
    };
    fits(w, &gap)?;
    Ok(Part::Gap(wall, insert(w, gap)))
}

/// Troca a abertura por outra, no mesmo muro: o lugar, a largura, o estado ou o feitio. Aberta, ela se destranca.
///
/// # Errors
///
/// Não cabe, cobre outra, é estreita demais, ou é secreta sem ser uma porta fechada.
pub fn set_opening(d: &mut Drawing, wall: usize, gap: usize, mut to: Gap) -> Done<Part> {
    let shut = to.part.kind == OpeningKind::Door && to.part.initial == DoorState::Closed;
    if to.part.secret && !shut {
        return Err(Refusal::SecretOpen);
    }
    if to.width < OPENING_MIN {
        return Err(Refusal::TooSmall);
    }
    let w = wall_of(d, wall)?;
    if gap >= w.gaps.len() {
        return Err(Refusal::Missing);
    }
    w.gaps.remove(gap);
    if to.part.initial == DoorState::Open {
        to.part.make.locked = false;
    }
    fits(w, &to)?;
    Ok(Part::Gap(wall, insert(w, to)))
}

/// O quadro do muro: a espessura, a base, o topo e se tapa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallLook {
    pub thickness: i32,
    pub base: Option<i32>,
    pub top: Option<i32>,
    pub hides: bool,
}

/// Muda o quadro do muro. Se os números servem, diz a conferência.
///
/// # Errors
///
/// O muro não existe.
pub fn set_wall(d: &mut Drawing, wall: usize, look: WallLook) -> Done {
    let w = wall_of(d, wall)?;
    w.thickness = look.thickness;
    w.base = look.base;
    w.top = look.top;
    w.hides = look.hides;
    Ok(())
}

/// Muda o tamanho do mapa. O que fica de fora não se apaga: a conferência o aponta.
///
/// # Errors
///
/// Um lado fora de [`ROOM_MIN`] a [`SIDE_MAX`].
pub fn resize(d: &mut Drawing, width: i32, height: i32) -> Done {
    if width < ROOM_MIN || height < ROOM_MIN {
        return Err(Refusal::TooSmall);
    }
    if width > SIDE_MAX || height > SIDE_MAX {
        return Err(Refusal::OffMap);
    }
    (d.width, d.height) = (width, height);
    Ok(())
}

/// As partes escolhidas.
pub type Chosen = BTreeSet<Part>;

/// Se tudo o que se escolheu existe.
fn free(d: &Drawing, chosen: &Chosen) -> Done {
    for &part in chosen {
        if !d.has(part) {
            return Err(Refusal::Missing);
        }
    }
    Ok(())
}

/// Leva cada ponto das partes escolhidas por `to`. A abertura anda com o muro dela.
fn carry(d: &mut Drawing, chosen: &Chosen, to: impl Fn(Point) -> (i64, i64)) -> Done {
    free(d, chosen)?;
    let (width, height) = (d.width, d.height);
    let moved = |p: Point| {
        let (x, y) = to(p);
        let (x, y) = (i32::try_from(x).ok(), i32::try_from(y).ok());
        let x = x.filter(|x| (0..=width).contains(x));
        let y = y.filter(|y| (0..=height).contains(y));
        let (x, y) = x.zip(y).ok_or(Refusal::OffMap)?;
        Point::new(x, y).map_err(|_| Refusal::OffMap)
    };
    for &part in chosen {
        match part {
            Part::Region(i) => {
                let Some(r) = d.regions.get_mut(i) else {
                    continue;
                };
                for p in &mut r.points {
                    *p = moved(*p)?;
                }
                // o caminho da rampa anda com ela
                if let Some(Slope::Ramp { from, to, .. }) = &mut r.slope {
                    (*from, *to) = (moved(*from)?, moved(*to)?);
                }
            }
            Part::Wall(i) => {
                if let Some(w) = d.walls.get_mut(i) {
                    (w.a, w.b) = (moved(w.a)?, moved(w.b)?);
                }
            }
            Part::Edge(i) => {
                if let Some((a, b)) = d.edges.get_mut(i) {
                    (*a, *b) = (moved(*a)?, moved(*b)?);
                }
            }
            Part::Object(i) => {
                if let Some(o) = d.objects.get_mut(i) {
                    for p in &mut o.outline {
                        *p = moved(*p)?;
                    }
                }
            }
            // sozinha, a abertura anda pelo muro com `set_opening`
            Part::Gap(..) => {}
        }
    }
    Ok(())
}

/// Move as partes escolhidas.
///
/// # Errors
///
/// Uma delas sairia do mapa, não existe.
pub fn shift(d: &mut Drawing, chosen: &Chosen, dx: i32, dy: i32) -> Done {
    carry(d, chosen, |p| {
        (
            i64::from(p.x()) + i64::from(dx),
            i64::from(p.y()) + i64::from(dy),
        )
    })
}

/// Gira as partes escolhidas um quarto de volta em torno de `pivot`, do eixo x para o y. Quatro vezes com o mesmo `pivot`
/// volta ao começo.
///
/// # Errors
///
/// As de [`shift`].
pub fn turn(d: &mut Drawing, chosen: &Chosen, pivot: Point) -> Done {
    let (cx, cy) = (i64::from(pivot.x()), i64::from(pivot.y()));
    carry(d, chosen, |p| {
        (cx - (i64::from(p.y()) - cy), cy + (i64::from(p.x()) - cx))
    })
}

/// O meio das partes escolhidas, para girar em torno dele; nada, se não há ponto nenhum.
pub fn middle(d: &Drawing, chosen: &Chosen) -> Option<Point> {
    let points: Vec<Point> = chosen
        .iter()
        .flat_map(|part| match *part {
            // sem o caminho da rampa, que pode sair do piso dela
            Part::Region(i) => d.regions.get(i).map(|r| r.points.clone()),
            other => Some(hit::body(d, other)),
        })
        .flatten()
        .collect();
    let half = |of: fn(Point) -> i32| {
        let all = points.iter().map(|p| of(*p));
        Some((all.clone().min()? + all.max()?) / 2)
    };
    Point::new(half(Point::x)?, half(Point::y)?).ok()
}

/// Copia as partes escolhidas, com a cópia deslocada, e devolve as novas. O muro leva as aberturas.
///
/// # Errors
///
/// As de [`shift`].
pub fn copy(d: &mut Drawing, chosen: &Chosen, dx: i32, dy: i32) -> Done<Chosen> {
    free(d, chosen)?;
    let mut made = Chosen::new();
    for &part in chosen {
        match part {
            Part::Region(i) => {
                if let Some(r) = d.regions.get(i).cloned() {
                    d.regions.push(r);
                    made.insert(Part::Region(d.regions.len() - 1));
                }
            }
            Part::Wall(i) => {
                if let Some(w) = d.walls.get(i).cloned() {
                    d.walls.push(w);
                    made.insert(Part::Wall(d.walls.len() - 1));
                }
            }
            Part::Edge(i) => {
                if let Some(e) = d.edges.get(i).copied() {
                    d.edges.push(e);
                    made.insert(Part::Edge(d.edges.len() - 1));
                }
            }
            Part::Object(i) => {
                if let Some(o) = d.objects.get(i).cloned() {
                    d.objects.push(o);
                    made.insert(Part::Object(d.objects.len() - 1));
                }
            }
            Part::Gap(..) => {}
        }
    }
    shift(d, &made, dx, dy)?;
    Ok(made)
}

/// Apaga as partes escolhidas.
///
/// # Errors
///
/// Uma delas não existe.
pub fn remove(d: &mut Drawing, chosen: &Chosen) -> Done {
    free(d, chosen)?;
    // de trás para a frente, para as posições que faltam não mudarem: as aberturas antes dos muros
    for &part in chosen.iter().rev() {
        if let Part::Gap(w, i) = part
            && let Some(w) = d.walls.get_mut(w)
        {
            w.gaps.remove(i);
        }
    }
    for &part in chosen.iter().rev() {
        match part {
            Part::Region(i) => {
                d.regions.remove(i);
            }
            Part::Wall(i) => {
                d.walls.remove(i);
            }
            Part::Edge(i) => {
                d.edges.remove(i);
            }
            Part::Object(i) => {
                d.objects.remove(i);
            }
            Part::Gap(..) => {}
        }
    }
    Ok(())
}

/// Leva um vértice do piso, ou uma ponta do muro ou da beira (0 é a `a`), a outro ponto. Na rampa, depois dos vértices vêm o
/// começo e o fim do caminho dela. As aberturas do muro ficam à mesma distância da
/// ponta que não se mexeu.
///
/// # Errors
///
/// Fora do mapa, o muro sem comprimento, ou uma abertura que deixa de caber.
pub fn vertex(d: &mut Drawing, part: Part, which: usize, to: Point) -> Done {
    let to = inside(d, to.x(), to.y())?;
    if !d.has(part) {
        return Err(Refusal::Missing);
    }
    match part {
        Part::Region(i) => {
            let r = d.regions.get_mut(i).ok_or(Refusal::Missing)?;
            let n = r.points.len();
            if let Some(p) = r.points.get_mut(which) {
                *p = to;
            } else if let Some(Slope::Ramp { from, to: end, .. }) = &mut r.slope
                && which < n + 2
            {
                *(if which == n { &mut *from } else { &mut *end }) = to;
                if from == end {
                    return Err(Refusal::TooSmall);
                }
            } else {
                return Err(Refusal::Missing);
            }
        }
        Part::Wall(i) => {
            let w = wall_of(d, i)?;
            let was = room_for(w);
            match which {
                0 => w.a = to,
                1 => w.b = to,
                _ => return Err(Refusal::Missing),
            }
            if w.a == w.b {
                return Err(Refusal::TooSmall);
            }
            if which == 0 {
                let grown = room_for(w) - was;
                for g in &mut w.gaps {
                    g.from += grown;
                }
            }
            if !w.gaps.iter().all(|g| w.holds(g)) {
                return Err(Refusal::NoRoom);
            }
        }
        Part::Edge(i) => {
            let (a, b) = d.edges.get_mut(i).ok_or(Refusal::Missing)?;
            match which {
                0 => *a = to,
                1 => *b = to,
                _ => return Err(Refusal::Missing),
            }
            if a == b {
                return Err(Refusal::TooSmall);
            }
        }
        Part::Gap(..) | Part::Object(_) => return Err(Refusal::Missing),
    }
    Ok(())
}
