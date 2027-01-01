//! O que as ferramentas do editor fazem no desenho.
//!
//! Cada uma muda o desenho inteiro ou diz por que não. O meio do caminho não aparece: quem chama é o [`crate::Editor`], que
//! trabalha numa cópia.

use std::collections::BTreeSet;

use centelha_grid::Point;
use centelha_grid::map::{
    DoorMake, DoorState, Opener, OpeningKind, OpeningPart, RegionKind, RegionPart,
};

use crate::drawing::{Drawing, DrawnWall, Gap, Part};

/// A espessura do muro novo, em cm: a dos mapas prontos.
pub const THICK: i32 = 20;
/// A largura da porta e da janela novas, em cm.
pub const OPENING: i32 = 100;
/// A menor largura que o editor dá a uma abertura, em cm.
pub const OPENING_MIN: i32 = 30;
/// O menor lado de uma sala ou de um piso retangular, em cm.
pub const ROOM_MIN: i32 = 50;
/// O maior lado do mapa no editor, em cm (ADR 0023).
pub const SIDE_MAX: i32 = 10_000;

/// Por que a ferramenta não fez.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// O desenho abriu trancado.
    Locked,
    /// Esta versão do editor ainda não muda esta parte.
    Reserved,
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
}

impl Refusal {
    /// A recusa em palavras.
    pub fn text(self) -> &'static str {
        match self {
            Self::Locked => {
                "Este desenho tem partes que esta versão do editor não conhece. Dá para ver, mas não para mudar."
            }
            Self::Reserved => "O editor ainda não muda esta parte.",
            Self::Missing => "Esta parte não existe mais.",
            Self::TooSmall => "Ficou pequeno demais.",
            Self::OffMap => "Não cabe no mapa.",
            Self::NoRoom => "A abertura não cabe neste muro.",
            Self::Taken => "Já há uma abertura aqui.",
            Self::NoWall => "Clique num muro: a porta e a janela ficam nele.",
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

/// A sala: o piso e os quatro muros, pelos dois cantos. Os muros deitados passam meia espessura de cada ponta, para o canto ficar
/// cheio.
///
/// # Errors
///
/// Pequena demais, ou fora do mapa.
pub fn room(d: &mut Drawing, a: Point, b: Point) -> Done<Vec<Part>> {
    let [x0, y0, x1, y1] = sides(d, a, b)?;
    let mut made = vec![rect(d, RegionKind::Floor, a, b)?];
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
    for p in points {
        inside(d, p.x(), p.y())?;
    }
    let mut made = Vec::new();
    for pair in points.windows(2) {
        if let [a, b] = pair
            && a != b
        {
            d.walls.push(new_wall(*a, *b));
            made.push(Part::Wall(d.walls.len() - 1));
        }
    }
    if made.is_empty() {
        return Err(Refusal::TooSmall);
    }
    Ok(made)
}

fn free_wall(d: &mut Drawing, i: usize) -> Done<&mut DrawnWall> {
    if d.reserved(Part::Wall(i)) {
        return Err(Refusal::Reserved);
    }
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
    let w = free_wall(d, wall)?;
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
/// Não cabe, cobre outra, é estreita demais, ou vira secreta.
pub fn set_opening(d: &mut Drawing, wall: usize, gap: usize, mut to: Gap) -> Done<Part> {
    if to.part.secret {
        return Err(Refusal::Reserved);
    }
    if to.width < OPENING_MIN {
        return Err(Refusal::TooSmall);
    }
    let w = free_wall(d, wall)?;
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
/// O muro não existe, ou tem porta secreta.
pub fn set_wall(d: &mut Drawing, wall: usize, look: WallLook) -> Done {
    let w = free_wall(d, wall)?;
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

/// Se tudo o que se escolheu existe e se pode mudar.
fn free(d: &Drawing, chosen: &Chosen) -> Done {
    for &part in chosen {
        if !d.has(part) {
            return Err(Refusal::Missing);
        }
        if d.reserved(part) {
            return Err(Refusal::Reserved);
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
                for p in d.regions.get_mut(i).into_iter().flat_map(|r| &mut r.points) {
                    *p = moved(*p)?;
                }
            }
            Part::Wall(i) => {
                if let Some(w) = d.walls.get_mut(i) {
                    (w.a, w.b) = (moved(w.a)?, moved(w.b)?);
                }
            }
            // sozinha, a abertura anda pelo muro com `set_opening`; as outras partes são reservadas
            Part::Gap(..) | Part::Edge(_) | Part::Object(_) => {}
        }
    }
    Ok(())
}

/// Move as partes escolhidas.
///
/// # Errors
///
/// Uma delas sairia do mapa, não existe ou é reservada.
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
            Part::Region(i) => d.regions.get(i).map(|r| r.points.clone()),
            Part::Wall(i) => d.walls.get(i).map(|w| vec![w.a, w.b]),
            _ => None,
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
            Part::Gap(..) | Part::Edge(_) | Part::Object(_) => {}
        }
    }
    shift(d, &made, dx, dy)?;
    Ok(made)
}

/// Apaga as partes escolhidas.
///
/// # Errors
///
/// Uma delas não existe ou é reservada.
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
            Part::Gap(..) | Part::Edge(_) | Part::Object(_) => {}
        }
    }
    Ok(())
}

/// Leva um vértice do piso, ou uma ponta do muro (0 é a `a`), a outro ponto. As aberturas do muro ficam à mesma distância da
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
    if d.reserved(part) {
        return Err(Refusal::Reserved);
    }
    match part {
        Part::Region(i) => {
            let r = d.regions.get_mut(i).ok_or(Refusal::Missing)?;
            *r.points.get_mut(which).ok_or(Refusal::Missing)? = to;
        }
        Part::Wall(i) => {
            let w = free_wall(d, i)?;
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
        Part::Gap(..) | Part::Edge(_) | Part::Object(_) => return Err(Refusal::Missing),
    }
    Ok(())
}
