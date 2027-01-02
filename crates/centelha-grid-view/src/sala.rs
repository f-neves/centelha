//! A sala de teste (tarefas G008 e G009): a cena da página `grid/` sai do `mapa.json` do motor
//! (`crates/centelha-grid/maps/sala-de-teste/mapa-v3.json`, versão 3), lido e conferido pelo `Map`. A tela desenha só
//! o que o mapa traz: o piso em níveis (o térreo, um palco de 1 m, uma plataforma de 3 m), a rampa e a escada, o
//! terreno difícil, os muros (o que tapa a visão, o que não tapa, a mureta com topo e a viga com base) e as beiras.
//! Não há imagem do mapa; o chão fica na cor de base.
//!
//! O chão do motor (`Map::ground`) vai junto na cena: o pé de cada peça, o custo de subir e a visão com altura
//! saem dele. O desenho só repete as alturas em `f32`: cada piso do mapa vira o retângulo dele, ou, se tem outra forma,
//! trapézios (`levels.rs`), plano ou em rampa ao longo de x ou de z, e as faces verticais entre níveis são desenhadas em
//! pedaços de até 25 cm, da altura de baixo à de cima.
//!
//! As peças ficam numa disposição fixa que mostra as regras: a primeira (do jogador) encostada no muro que tapa,
//! com uma do mestre logo atrás dele; uma no terreno difícil; uma de cada lado do trecho de muro que não tapa; uma
//! do mestre no canto noroeste, escondida de todas as do jogador; uma caída e uma de pé atrás da mureta, que a
//! peça 4 olha; uma do jogador em cima do palco, com uma caída rente embaixo dele e uma de pé mais longe; um
//! quadrúpede ao pé da rampa; e uma do mestre na plataforma de 3 m, de onde só se sai saltando.
//!
//! A cena de carga (30 × 20 m, 200 trechos de muro) continua em [`scene::fixed`], para a medida (`?cena=carga`).

use core::f32::consts::PI;

use centelha_data::bestiary::Size;
use centelha_grid::GridError;
use centelha_grid::board::floor::SeenFloor;
use centelha_grid::ground::{Plane, Slope as GroundSlope, Support};
use centelha_grid::known::CELL_CM;
use centelha_grid::map::{Map, RegionKind};

use crate::doors::Doors;
use crate::levels;
use crate::scene::{self, Art, CLOSE_REACH_CM, Region, Scene, Slope, Wall};

/// O texto do mapa da sala, embutido no pacote.
pub const MAP_JSON: &str = include_str!("../../centelha-grid/maps/sala-de-teste/mapa.json");

/// A altura de desenho do muro que tapa e do que não tapa (uma grade baixa), em metros. O muro sem topo vai até o
/// céu para a visão; o desenho para nessa altura.
const WALL_H: f32 = 2.0;
const LOW_WALL_H: f32 = 1.0;

/// Uma peça da sala: o centro em cm, para onde olha (radianos), o lado, se está de pé e se é quadrúpede.
#[derive(Debug, Clone, Copy)]
pub struct Spot {
    pub cm: (i32, i32),
    pub facing: f32,
    pub side: u32,
    pub standing: bool,
    pub quadruped: bool,
    /// A peça que voa (G011): a altura do corpo e quanto o pé fica acima do chão, em cm (0: a de sempre, no chão).
    pub tall_cm: i32,
    pub fly_cm: i32,
    /// O Tamanho, para o dano da queda (G012): Médio, e Miúdo nas que voam. Aqui é dado da sala de teste; no jogo,
    /// o Tamanho vem da ficha e do bestiário, nunca da altura do corpo em cm (não derive um do outro).
    pub size: Size,
}

const fn spot(cm: (i32, i32), facing: f32, side: u32) -> Spot {
    Spot {
        cm,
        facing,
        side,
        standing: true,
        quadruped: false,
        tall_cm: 0,
        fly_cm: 0,
        size: Size::Medium,
    }
}

/// Uma peça pequena (60 cm) que voa parada a `fly_cm` do chão (G011).
const fn flyer(cm: (i32, i32), facing: f32, side: u32, fly_cm: i32) -> Spot {
    Spot {
        tall_cm: FLYER_TALL_CM,
        fly_cm,
        size: Size::Tiny,
        ..spot(cm, facing, side)
    }
}

/// A altura do corpo das peças que voam, em cm: o Rente delas vai até 1 m (`low_band_cm(60)`, o menor topo), e o terreno
/// alto contra elas começa em 36 cm (`high_ground_cm(60)`).
pub const FLYER_TALL_CM: i32 = 60;

const fn lying(cm: (i32, i32), facing: f32, side: u32) -> Spot {
    Spot {
        standing: false,
        ..spot(cm, facing, side)
    }
}

/// A altura e a medida do corpo do quadrúpede de teste, em cm (de pé; largura, comprimento).
pub const QUADRUPED_TALL_CM: i32 = 120;
pub const QUADRUPED_SIZE_CM: (i32, i32) = (40, 120);

/// As peças da sala.
pub const PIECES: [Spot; 16] = [
    // 0, do jogador: encostada no lado sul do muro que tapa, olhando para o leste ao longo dele
    spot((500, 790), 0.0, 0),
    // 1, do mestre: logo atrás do mesmo muro, ao norte
    spot((500, 560), PI / 2.0, 1),
    // 2, do jogador: no meio do terreno difícil
    spot((1080, 1120), PI, 0),
    // 3, do mestre: de pé ao pé do palco, que a peça 12 vê por cima da beira
    spot((1550, 1000), PI, 1),
    // 4, do jogador: ao norte da mureta, olhando para ela
    spot((350, 1060), PI / 2.0, 0),
    // 5, do mestre, caída atrás da mureta: a mureta a esconde da peça 4
    lying((280, 1340), 1.5 * PI, 1),
    // 6, do jogador: ao sul do trecho que não tapa
    spot((1560, 860), 1.5 * PI, 0),
    // 7, do mestre: ao norte do trecho que não tapa
    spot((1560, 540), PI / 2.0, 1),
    // 8, do jogador: o quadrúpede, ao pé da rampa
    Spot {
        quadruped: true,
        ..spot((1100, 1425), 0.0, 0)
    },
    // 9, do mestre: no canto noroeste, que nenhuma peça do jogador vê (CB8: fica fora da régua)
    spot((250, 150), 0.0, 1),
    // 10, do mestre: na plataforma de 3 m (descer dali passa dos 2 m: é salto)
    spot((1880, 150), PI / 2.0, 1),
    // 11, do mestre: de pé atrás da mureta, que não a esconde da peça 4
    spot((440, 1340), 1.5 * PI, 1),
    // 12, do jogador: em cima do palco, olhando para o oeste
    spot((1900, 1200), PI, 0),
    // 13, do mestre, caída rente ao palco: o palco a esconde da peça 12
    lying((1540, 1200), 0.0, 1),
    // 14, do mestre, voando a 1 m, o topo do Rente dela (a borda é da faixa de baixo: Rente)
    flyer((900, 450), PI / 2.0, 1, 100),
    // 15, do mestre, voando a 1,10 m: No ar; contra quem está de pé no chão é terreno alto (o desnível que conta
    // é o da altura do alvo, 1 m para 170 cm, e o Rente vai sempre até 1 m, GitLab 203)
    flyer((1200, 500), PI / 2.0, 1, 110),
];

/// A cena da sala com as ilustrações dadas (repetidas se faltarem), ou o erro do mapa em português.
pub fn scene(arts: &[Art]) -> Result<Scene, String> {
    from_json(MAP_JSON, arts)
}

/// A cena de um `mapa.json` qualquer: o erro do `Map` vira o texto da página, sem pânico.
pub fn from_json(text: &str, arts: &[Art]) -> Result<Scene, String> {
    let map = Map::from_json(text).map_err(|e| {
        // o erro do mapa sem o prefixo "mapa: " do `GridError`
        let why = match &e {
            GridError::Map(m) => m.to_string(),
            other => other.to_string(),
        };
        format!("O mapa não abriu: {why}")
    })?;
    Ok(from_map(&map, arts))
}

fn m(v: i32) -> f32 {
    v as f32 / 100.0
}

/// A altura da rampa do motor no ponto (x, y) em cm, em metros: linear ao longo do eixo `from-to`, constante
/// fora dele (a mesma regra de `Slope::Ramp`).
fn ramp_at(slope: GroundSlope, x: f32, y: f32) -> f32 {
    match slope {
        GroundSlope::Flat(z) => m(z),
        // só no chão visto, que se desenha por `seen_regions`
        GroundSlope::Plane(p) => {
            (p.a as f32 * x + p.b as f32 * y + p.c as f32) / p.d as f32 / 100.0
        }
        GroundSlope::Ramp {
            from,
            z_from,
            to,
            z_to,
        } => {
            let (fx, fy) = (from.x() as f32, from.y() as f32);
            let (dx, dy) = (to.x() as f32 - fx, to.y() as f32 - fy);
            let len2 = (dx * dx + dy * dy).max(1.0);
            let t = (((x - fx) * dx + (y - fy) * dy) / len2).clamp(0.0, 1.0);
            m(z_from) + t * (m(z_to) - m(z_from))
        }
    }
}

/// Os pisos do mapa no desenho, quando todos são retângulos ([`levels::all_square`]), com a altura do motor nos lados. O piso sem altura
/// fica no 0, como no motor.
///
/// Onde dois se cobrem vale o último da lista, como no motor (CB10), e quem desenha e quem clica ficam com o mais alto: o que um
/// piso posterior e mais baixo cobre sai do desenho ([`carve`]), e as duas contas passam a dar o mesmo. É o que abre o fosso no
/// térreo.
fn boxes(map: &Map) -> Vec<Region> {
    let ground = Region::flat(0.0, 0.0, m(map.width()), m(map.height()), 0.0);
    let (mut plain, mut levels) = (vec![ground], Vec::new());
    for r in map
        .regions()
        .iter()
        .filter(|r| r.kind() == RegionKind::Floor)
    {
        let xs = r.points().iter().map(|p| p.x());
        let ys = r.points().iter().map(|p| p.y());
        let (Some(x0), Some(x1), Some(y0), Some(y1)) =
            (xs.clone().min(), xs.max(), ys.clone().min(), ys.max())
        else {
            continue;
        };
        let slope = r.slope().unwrap_or(GroundSlope::Flat(0));
        let (cx, cy) = ((x0 + x1) as f32 * 0.5, (y0 + y1) as f32 * 0.5);
        let mut g = Region::flat(m(x0), m(y0), m(x1), m(y1), ramp_at(slope, cx, cy));
        if let GroundSlope::Ramp { from, to, .. } = slope {
            // a rampa ao longo de x (eixo mais em x) ou de z
            let along_x = (to.x() - from.x()).abs() >= (to.y() - from.y()).abs();
            let (a, b) = if along_x {
                ((x0 as f32, cy), (x1 as f32, cy))
            } else {
                ((cx, y0 as f32), (cx, y1 as f32))
            };
            g.h0 = ramp_at(slope, a.0, a.1);
            g.h1 = ramp_at(slope, b.0, b.1);
            g.slope = if along_x {
                Slope::AlongX
            } else {
                Slope::AlongZ
            };
        }
        // o piso sem altura não é um nível do motor: qualquer nível vale sobre ele, antes ou depois na lista
        if r.slope().is_some() {
            levels.push(g);
        } else {
            plain.push(g);
        }
    }
    plain.append(&mut levels);
    carve(plain)
}

/// As regiões sem o que uma posterior e mais baixa cobre. A que fica por cima em todo o pedaço comum não corta a de baixo.
fn carve(all: Vec<Region>) -> Vec<Region> {
    let mut out: Vec<Region> = Vec::with_capacity(all.len());
    for next in all {
        out = out.iter().flat_map(|r| carved(r, &next)).collect();
        out.push(next);
    }
    out
}

/// O que sobra de `r` com `next` por cima: ela inteira, ou os até quatro retângulos em volta do pedaço comum.
fn carved(r: &Region, next: &Region) -> Vec<Region> {
    let (x0, x1) = (r.x0.max(next.x0), r.x1.min(next.x1));
    let (z0, z1) = (r.z0.max(next.z0), r.z1.min(next.z1));
    let lower = |x, z| next.height_at(x, z) < r.height_at(x, z) - 1e-3;
    // as duas alturas são planos: a diferença mais funda está num canto
    let corners = [(x0, z0), (x1, z0), (x0, z1), (x1, z1)];
    if x0 >= x1 || z0 >= z1 || !corners.iter().any(|&(x, z)| lower(x, z)) {
        return vec![*r];
    }
    [
        (r.x0, r.z0, r.x1, z0),
        (r.x0, z1, r.x1, r.z1),
        (r.x0, z0, x0, z1),
        (x1, z0, r.x1, z1),
    ]
    .into_iter()
    .filter(|(a, b, c, d)| a < c && b < d)
    .map(|(x0, z0, x1, z1)| Region {
        x0,
        z0,
        x1,
        z1,
        h0: r.height_at(x0, z0),
        h1: r.height_at(x1, z1),
        slope: r.slope,
        lean: r.lean,
    })
    .collect()
}

/// Os pisos do mapa no desenho, e as faces entre eles. O nível de outra forma sai pelo polígono ([`levels`]).
fn floors_of(map: &Map) -> (Vec<Region>, Vec<Wall>) {
    let (width, height) = (m(map.width()), m(map.height()));
    if !levels::all_square(map)
        && let Some((regions, edges)) = levels::regions(map)
    {
        let sides = along_edges(edges, &regions, width, height);
        return (regions, sides);
    }
    let regions = boxes(map);
    let sides = faces(&regions, width, height);
    (regions, sides)
}

/// As faces verticais entre níveis: as bordas dos pisos altos e os lados das rampas ([`scene::ledges`]), em
/// pedaços de até 25 cm, cada um da altura de um lado à do outro. Na borda do mapa não há face. Com chão abaixo do térreo, também
/// as bordas do que está no térreo ou abaixo, que o `ledges` não traz: as paredes do fosso e os lados da ponte.
fn faces(regions: &[Region], width: f32, height: f32) -> Vec<Wall> {
    let mut edges = scene::ledges(regions);
    if regions.iter().any(|r| r.h0.min(r.h1) < 0.0) {
        let low = regions
            .iter()
            .filter(|r| r.slope == Slope::Flat && r.h0 <= 0.0);
        edges.extend(low.flat_map(|r| {
            let c = [(r.x0, r.z0), (r.x1, r.z0), (r.x1, r.z1), (r.x0, r.z1)];
            [(c[0], c[1]), (c[1], c[2]), (c[2], c[3]), (c[3], c[0])]
        }));
    }
    along_edges(edges, regions, width, height)
}

/// As faces ao longo de cada trecho de borda, onde os dois lados têm alturas diferentes.
fn along_edges(edges: Vec<scene::Ledge>, regions: &[Region], width: f32, height: f32) -> Vec<Wall> {
    let inside = |(x, z): (f32, f32)| x >= 0.0 && z >= 0.0 && x <= width && z <= height;
    let mut out = Vec::new();
    for (a, b) in edges {
        let (dx, dz) = (b.0 - a.0, b.1 - a.1);
        let len = crate::math::sqrt(dx * dx + dz * dz);
        if len <= 0.0 {
            continue;
        }
        let (nx, nz) = (-dz / len * 0.02, dx / len * 0.02);
        let n = libm::ceilf(len / 0.25).max(1.0) as usize;
        for k in 0..n {
            let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            let p0 = (a.0 + dx * t0, a.1 + dz * t0);
            let p1 = (a.0 + dx * t1, a.1 + dz * t1);
            let mid = ((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5);
            let (s0, s1) = ((mid.0 + nx, mid.1 + nz), (mid.0 - nx, mid.1 - nz));
            if !inside(s0) || !inside(s1) {
                continue;
            }
            let (h0, h1) = (
                scene::height_at(regions, s0.0, s0.1),
                scene::height_at(regions, s1.0, s1.1),
            );
            let (lo, hi) = (h0.min(h1), h0.max(h1));
            if hi - lo > 0.01 {
                out.push(Wall {
                    a: p0,
                    b: p1,
                    base: lo,
                    height: hi - lo,
                    thickness: 0.02,
                    hides: false,
                    heights_cm: None,
                });
            }
        }
    }
    out
}

/// O chão que o grupo viu, no desenho: os retângulos dele, e os do que falta, todos no nível 0. Eles não se cobrem, então
/// o fosso visto aparece no fundo dele.
fn seen_regions(floor: &SeenFloor) -> Vec<Region> {
    let unseen = floor.unseen().into_iter().map(|s| (s, Plane::flat(0)));
    let seen = floor.patches().into_iter().map(|(s, plane, _)| (s, plane));
    let region = |([x0, y0, x1, y1], p): ([i32; 4], Plane)| {
        let d = p.d as f32;
        let h = (p.a * i64::from(x0) + p.b * i64::from(y0) + p.c) as f32 / d / 100.0;
        let mut g = Region::flat(m(x0), m(y0), m(x1), m(y1), h);
        if (p.a, p.b) != (0, 0) {
            g.slope = Slope::Tilted(p.a as f32 / d, p.b as f32 / d);
        }
        g
    };
    seen.chain(unseen).map(region).collect()
}

/// As faces verticais do chão visto: entre duas células vizinhas, as duas vistas, de alturas diferentes. Ao lado do que não se
/// viu não há face: ela diria que ali há um desnível.
fn seen_faces(floor: &SeenFloor) -> Vec<Wall> {
    let known = floor.known();
    let (columns, rows) = (known.columns(), known.rows());
    let (width, height) = known.sides();
    let line = |k: usize, side: i32| m((k as i32 * CELL_CM).min(side));
    let mut out: Vec<Wall> = Vec::new();
    // `across`: a divisa entre colunas, que corre ao longo de z; senão, a entre linhas
    let mut run = |across: bool, k: usize, n: usize| {
        let mut last: Option<Wall> = None;
        for at in 0..n {
            let (one, other) = if across {
                ((k - 1, at), (k, at))
            } else {
                ((at, k - 1), (at, k))
            };
            let ends = if across {
                let x = line(k, width);
                ((x, line(at, height)), (x, line(at + 1, height)))
            } else {
                let z = line(k, height);
                ((line(at, width), z), (line(at + 1, width), z))
            };
            let middle = ((ends.0.0 + ends.1.0) * 50.0, (ends.0.1 + ends.1.1) * 50.0);
            let z = |(i, j): (usize, usize)| {
                let (p, _) = floor.cell(i, j)?;
                let up = p.a as f32 * middle.0 + p.b as f32 * middle.1 + p.c as f32;
                Some(up / p.d as f32 / 100.0)
            };
            let face = z(one).zip(z(other)).and_then(|(a, b)| {
                let (low, high) = (a.min(b), a.max(b));
                (high - low > 0.01).then_some(Wall {
                    a: ends.0,
                    b: ends.1,
                    base: low,
                    height: high - low,
                    thickness: 0.02,
                    hides: false,
                    heights_cm: None,
                })
            });
            match (last.as_mut(), face) {
                (Some(l), Some(f)) if (l.base, l.height) == (f.base, f.height) => l.b = f.b,
                _ => {
                    out.extend(last.take());
                    last = face;
                }
            }
        }
        out.extend(last);
    };
    for k in 1..columns {
        run(true, k, rows);
    }
    for k in 1..rows {
        run(false, k, columns);
    }
    out
}

/// A cena do mapa conferido.
pub fn from_map(map: &Map, arts: &[Art]) -> Scene {
    from_seen(map, None, arts)
}

/// A cena do mapa montado com o chão que o grupo viu ([`Map::with_floor`]). Sem ele, a do mapa inteiro.
pub fn from_seen(map: &Map, floor: Option<&SeenFloor>, arts: &[Art]) -> Scene {
    let (width, height) = (m(map.width()), m(map.height()));
    let (regions, mut sides) = floor.map_or_else(
        || floors_of(map),
        |seen| (seen_regions(seen), seen_faces(seen)),
    );
    let ground = map.ground();
    let difficult = map
        .regions()
        .iter()
        .filter(|r| r.kind() == RegionKind::Difficult)
        .map(|r| r.points().iter().map(|p| (p.x(), p.y())).collect())
        .collect();
    let walls = map
        .walls()
        .iter()
        .zip(map.hides())
        .enumerate()
        .map(|(i, (w, &hides))| {
            let (a, b) = ((m(w.a().x()), m(w.a().y())), (m(w.b().x()), m(w.b().y())));
            let floor = scene::height_at(&regions, (a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
            // a porta e a janela têm a altura do muro alto, abertas ou fechadas; o muro que não tapa é uma grade
            let opening = map.openings().iter().any(|o| o.wall() == i);
            let tall = if hides || opening { WALL_H } else { LOW_WALL_H };
            let (bottom, top) = match w.heights() {
                None => (floor, floor + tall),
                Some((lo, hi)) => {
                    let bottom = if lo == i32::MIN { floor } else { m(lo) };
                    let top = if hi == i32::MAX {
                        (floor + tall).max(bottom + 1.0)
                    } else {
                        m(hi)
                    };
                    (bottom, top)
                }
            };
            Wall {
                a,
                b,
                base: bottom,
                height: (top - bottom).max(0.01),
                thickness: m(w.thickness()),
                hides,
                heights_cm: w.heights(),
            }
        })
        .collect();
    let ledges = map
        .edges()
        .iter()
        .map(|e| ((m(e.a().x()), m(e.a().y())), (m(e.b().x()), m(e.b().y()))))
        .collect::<Vec<_>>();
    // além das faces entre níveis, a beira do mapa como um friso baixo no chão, para ver onde barra
    sides.extend(ledges.iter().map(|&(a, b)| Wall {
        a,
        b,
        base: scene::height_at(&regions, (a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5),
        height: 0.08,
        thickness: 0.04,
        hides: false,
        heights_cm: None,
    }));
    let mut pieces = Vec::new();
    if !arts.is_empty() {
        for (i, s) in PIECES.iter().enumerate() {
            let layer = i % arts.len();
            let mut p = scene::piece(
                &regions,
                m(s.cm.0),
                m(s.cm.1),
                s.facing,
                layer as u32,
                &arts[layer],
            );
            p.side = s.side;
            p.standing = s.standing;
            p.lift = 100 + ((i as u32 * 73) % 201);
            if s.quadruped {
                p.support = Support::Quadruped;
                p.tall_cm = QUADRUPED_TALL_CM;
                p.size_cm = QUADRUPED_SIZE_CM;
            }
            if s.tall_cm > 0 {
                p.tall_cm = s.tall_cm;
            }
            p.set_fly(s.fly_cm);
            p.size = s.size;
            pieces.push(p);
        }
    }
    // o par de inimigos com a FAH igual (CB5, caso 3) e a peça de alcance 2 m, como na cena de carga
    if pieces.len() > 3 {
        pieces[3].lift = pieces[2].lift;
    }
    if let Some(p) = pieces.get_mut(1) {
        p.reach = 2 * CLOSE_REACH_CM;
    }
    let selected = (!pieces.is_empty()).then_some(0);
    let mut s = Scene {
        width,
        height,
        regions,
        walls,
        raised: Vec::new(),
        ledges,
        difficult,
        sides,
        pieces,
        things: Vec::new(),
        lit_thing: None,
        areas: Vec::new(),
        path: Vec::new(),
        selected,
        hovered: None,
        lit: None,
        told: Vec::new(),
        ground: Some(ground),
        known: floor.map(|f| f.known().clone()),
        doors: Some(Doors::new(map)),
        soil: crate::place::soil(map.name()),
    };
    // o pé de cada peça pelo chão do motor
    for i in 0..s.pieces.len() {
        s.pieces[i].pos = s.pieces[i].lifted(s.foot(s.pieces[i].cm));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O Tick com todas as peças livres no relógio (as ordens andam inteiras).
    #[allow(unused_qualifications)]
    fn run_free(
        s: &crate::scene::Scene,
        b: &crate::board::Board,
        plans: &mut crate::tick::Plans,
    ) -> Vec<crate::tick::Move> {
        let mut f = crate::fita::Fita::new(centelha_grid::clock::Mode::Pgr, s.pieces.len());
        crate::tick::run(s, b, plans, &mut f).0
    }
    use crate::board::{Board, Outcome, climb_text, point};
    use crate::doors::{self as door_view, Look, Note};
    use crate::scene::{TOKEN_R_CM, dist_to_segment};
    use crate::tick::{Tool, hits};
    use crate::vision::Vision;
    use centelha_grid::area::fraction_inside;
    use centelha_grid::door::{DoorAction, DoorActor, DoorRefusal};
    use centelha_grid::sight::Viewer;
    use centelha_grid::stance::Stance;
    use centelha_grid::{Point, Shape};

    fn arts(n: usize) -> Vec<Art> {
        (0..n)
            .map(|i| Art {
                name: format!("c{i}"),
                width: 600,
                height: 400,
            })
            .collect()
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).expect("ponto")
    }

    /// Os muros que tapam saem de duas fontes, a cena (em metros, desenhada) e o `Map`: as duas têm de dar os
    /// mesmos muros do motor, ponta a ponta e na espessura.
    #[test]
    fn the_board_walls_are_the_maps() {
        let map = Map::from_json(MAP_JSON).expect("mapa");
        let ends = |ws: &[centelha_grid::path::Wall]| -> Vec<_> {
            ws.iter().map(|w| (w.a(), w.b(), w.thickness())).collect()
        };
        let s = from_map(&map, &arts(10));
        let b = Board::new(&s);
        // sem mexer em porta, o que barra é o `path_walls` do motor, na mesma ordem (o `Blocker::Wall` conta nela)
        assert_eq!(ends(b.walls()), ends(&map.path_walls()));
    }

    #[test]
    fn the_room_is_what_the_map_brings() {
        let s = scene(&arts(16)).expect("a sala abre");
        assert_eq!((s.width, s.height), (20.0, 15.0));
        // mapa v4 (G015): o muro 0 cortado em três (0, a porta secreta 10 e o 11), a janela no 2 e a porta 9 no vão;
        // no estado inicial, não tapam a janela e a porta aberta
        assert_eq!(s.walls.len(), 12);
        assert_eq!(s.walls.iter().filter(|w| !w.hides).count(), 2);
        // a mureta (topo 1 m) e a viga (base 2 m) desenhadas na altura real
        let low = &s.walls[7];
        assert_eq!(
            (low.base, low.height, low.heights_cm),
            (0.0, 1.0, Some((i32::MIN, 100)))
        );
        let beam = &s.walls[8];
        assert_eq!((beam.base, beam.heights_cm), (2.0, Some((200, i32::MAX))));
        assert_eq!(s.ledges.len(), 2);
        assert_eq!(s.difficult.len(), 3);
        assert_eq!(s.pieces.len(), PIECES.len());
        assert_eq!(s.selected, Some(0));
        // os níveis: o palco a 1 m, a plataforma a 3 m, a rampa de 0 a 1 m ao longo de x e a escada ao longo de z
        let h = |x: f32, z: f32| scene::height_at(&s.regions, x, z);
        assert_eq!((h(18.0, 12.0), h(17.0, 2.0), h(5.0, 5.0)), (1.0, 3.0, 0.0));
        assert!((h(14.0, 14.25) - 0.5).abs() < 1e-5);
        assert!((h(18.0, 9.0) - 0.5).abs() < 1e-5);
        // as faces: a beira oeste do palco (de 0 a 1 m), sem face onde a rampa e a escada chegam
        let face_at = |x: f32, z: f32| {
            s.sides
                .iter()
                .any(|w| dist_to_segment((x, z), w.a, w.b) < 0.01 && w.height > 0.05)
        };
        assert!(face_at(16.0, 12.0));
        assert!(!face_at(16.0, 14.0), "a rampa chega ao palco");
        assert!(!face_at(18.0, 10.0), "a escada chega ao palco");
        assert!(face_at(14.5, 2.0), "a plataforma tem face");
    }

    #[test]
    fn the_pieces_stand_on_the_engine_floor() {
        let s = scene(&arts(16)).expect("sala");
        let g = s.ground.as_ref().expect("chão");
        for (i, q) in s.pieces.iter().enumerate() {
            let floor = g.floor_at(point(q.cm).expect("p")) as f32 / 100.0;
            assert_eq!(q.pos.y, floor + q.fly_cm() as f32 / 100.0, "peça {i}");
        }
        assert_eq!((s.pieces[14].fly_cm(), s.pieces[15].fly_cm()), (100, 110));
        assert_eq!(s.pieces[12].pos.y, 1.0);
        assert_eq!(s.pieces[10].pos.y, 3.0);
        assert_eq!(s.pieces[8].support, Support::Quadruped);
        assert_eq!(s.pieces.iter().filter(|p| !p.standing).count(), 2);
        // caída, a altura é a menor medida da ficha (50 cm), e não a de pé
        assert_eq!(s.pieces[5].body_height(), 50);
        assert_eq!(s.pieces[11].body_height(), 170);
    }

    #[test]
    fn the_low_wall_hides_who_lies_and_not_who_stands() {
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        assert!(v.sees(4, 11), "a de pé aparece por cima da mureta");
        assert!(!v.sees(4, 5), "a caída fica atrás da mureta");
        // sem a altura (o `sees` plano), a mureta tapa a de pé também
        let (a, c) = (
            point(s.pieces[4].cm).expect("p"),
            point(s.pieces[11].cm).expect("p"),
        );
        assert!(!v.sight().sees(a, TOKEN_R_CM, c, TOKEN_R_CM));
        // com a altura de pé, a caída apareceria
        let mut up = s.clone();
        up.pieces[5].standing = true;
        assert!(Vision::new(&up, &b).sees(4, 5));
    }

    #[test]
    fn the_stage_hides_who_lies_right_below_it() {
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        assert!(v.sees(12, 3), "a de pé ao pé do palco aparece");
        assert!(
            !v.sees(12, 13),
            "a caída rente ao palco fica embaixo da beira"
        );
        let mut up = s.clone();
        up.pieces[13].standing = true;
        assert!(Vision::new(&up, &b).sees(12, 13));
        // o jogador segue sem ver a 9, nem da plataforma de ninguém
        assert!(!v.side_sees(0, 9));
    }

    #[test]
    fn the_beam_hides_only_what_grows_into_it() {
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        let at = |x, y, h| Viewer {
            pos: p(x, y),
            radius: TOKEN_R_CM,
            foot: 0,
            height: h,
            stance: Stance::Upright,
        };
        let g = b.ground();
        assert!(
            v.sight()
                .sees_with_height(g, at(1200, 150, 170), at(1200, 450, 170))
        );
        assert!(
            !v.sight()
                .sees_with_height(g, at(1200, 150, 400), at(1200, 450, 400))
        );
    }

    #[test]
    fn the_climb_costs_k_times_the_rise_by_support() {
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        // o quadrúpede sobe a rampa até o palco: 1 m, com k = 1,5
        let r = b.route(&s, 8, p(1700, 1425)).expect("rota");
        assert_eq!(r.outcome, Outcome::Ok, "{}", b.ruler(&s, &r));
        assert!((148_000..=150_000).contains(&r.climb), "{}", r.climb);
        assert!(
            b.ruler(&s, &r).contains("subida +1,5 m"),
            "{}",
            b.ruler(&s, &r)
        );
        // a mesma conta do motor, ponto a ponto
        let g = b.ground().expect("chão");
        assert_eq!(r.climb, g.climb_cost(Support::Quadruped, &r.points));
        // o bípede sobe a escada: k = 2
        let r = b.route(&s, 6, p(1800, 1100)).expect("rota");
        assert!(r.confirmable(), "{}", b.ruler(&s, &r));
        assert!((198_000..=200_000).contains(&r.climb), "{}", r.climb);
        assert!(
            b.ruler(&s, &r).contains("subida +2,0 m"),
            "{}",
            b.ruler(&s, &r)
        );
        assert_eq!(r.climb, g.climb_cost(Support::Biped, &r.points));
    }

    #[test]
    fn the_drop_from_the_platform_is_refused_with_the_engine_numbers() {
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let r = b.route(&s, 10, p(1880, 520)).expect("rota");
        let Outcome::Climb(c) = r.outcome else {
            panic!("{:?}: {}", r.outcome, b.ruler(&s, &r));
        };
        assert_eq!((c.rise, c.steep), (-300, false));
        assert_eq!(
            b.ruler(&s, &r),
            "descida de 3,0 m: acima do que se desce andando (saltar para baixo)"
        );
        // subir ao palco pelo lado é degrau de 1 m: a busca dá a volta pela rampa ou pela escada
        let g = b.ground().expect("chão");
        let c = g
            .check_climb(170, &[p(1550, 1200), p(1650, 1200)])
            .expect_err("degrau");
        assert_eq!(
            climb_text(c),
            "degrau de 1,0 m: alto demais para subir andando"
        );
        let r = b.route(&s, 6, p(1700, 1200)).expect("rota");
        assert!(!matches!(r.outcome, Outcome::Climb(_)), "{:?}", r.outcome);
    }

    #[test]
    fn a_steep_ramp_is_a_wall_to_climb() {
        let text = r#"{"version": 3, "nome": "Paredão", "fonte": "Centelha", "licenca": "teste",
            "largura": 2000, "altura": 1500,
            "regioes": [{ "tipo": "piso", "pontos": [[700, 0], [800, 0], [800, 1500], [700, 1500]],
                          "rampa": { "de": [700, 790, 0], "ate": [800, 790, 200] } },
                        { "tipo": "piso", "pontos": [[800, 0], [2000, 0], [2000, 1500], [800, 1500]], "altura": 200 }],
            "muros": [], "beiras": []}"#;
        let s = from_json(text, &arts(1)).expect("mapa");
        let b = Board::new(&s);
        let r = b.route(&s, 0, p(760, 790)).expect("rota");
        let Outcome::Climb(c) = r.outcome else {
            panic!("{:?}: {}", r.outcome, b.ruler(&s, &r));
        };
        assert!(c.steep && c.rise > 0, "{c:?}");
        assert_eq!(b.ruler(&s, &r), "paredão: subir aqui é escalar");
        // com o salto ligado, o paredão continua recusado: subindo, e descendo também
        let r = b.route_with(&s, 0, p(760, 790), true).expect("rota");
        assert!(
            matches!(r.outcome, Outcome::Climb(c) if c.steep),
            "{:?}",
            r.outcome
        );
        let g = b.ground().expect("chão");
        let c = g
            .check_climb_jump(170, &[p(900, 790), p(600, 790)])
            .expect_err("o paredão não se salta");
        assert!(c.steep && c.rise < 0, "{c:?}");
    }

    #[test]
    fn the_cost_going_down_a_ramp_is_the_cost_of_the_tick() {
        use centelha_grid::tick::{Body, Field, Order, resolve_tick};
        use std::collections::BTreeMap;
        // um patamar a 2 m e uma rampa de 4 m no plano que desce até o chão (27°): a descida devolve 50 cm (R78)
        let text = r#"{"version": 3, "nome": "Ladeira", "fonte": "Centelha", "licenca": "teste",
            "largura": 2000, "altura": 1500,
            "regioes": [{ "tipo": "piso", "pontos": [[0, 0], [700, 0], [700, 1500], [0, 1500]], "altura": 200 },
                        { "tipo": "piso", "pontos": [[700, 0], [1100, 0], [1100, 1500], [700, 1500]],
                          "rampa": { "de": [700, 790, 200], "ate": [1100, 790, 0] } }],
            "muros": [], "beiras": []}"#;
        let mut s = from_json(text, &arts(1)).expect("mapa");
        s.pieces[0].cm = (500, 790);
        let b = Board::new(&s);
        let r = b.route(&s, 0, p(1300, 790)).expect("rota");
        assert_eq!(r.outcome, Outcome::Ok, "{}", b.ruler(&s, &r));
        let cost = r.cost.expect("custo");
        let g = b.ground().expect("chão");
        assert_eq!(g.descent_gain(&r.points), 50_000);
        assert_eq!(cost, r.length - 50_000);
        // o Tick chega com o passo do custo da tela, e não chega com 1 cm a menos
        let piece = &s.pieces[0];
        let walk = |speed: i32| {
            let body = Body {
                pos: p(500, 790),
                radius: TOKEN_R_CM,
                side: 0,
                standing: true,
                overhead_lift: 100,
                reach: 100,
                height: piece.tall_cm,
                support: piece.support,
                swarm: None,
            };
            let order = Order::GoAlong {
                path: r.points[1..].to_vec(),
                speed,
                jump: false,
            };
            let field = Field {
                walls: &[],
                difficult: &[],
                ground: Some(g),
            };
            resolve_tick(
                &BTreeMap::from([(0, body)]),
                &BTreeMap::from([(0, order)]),
                field,
            )[&0]
        };
        let speed = i32::try_from(cost.div_ceil(1000)).expect("passo");
        assert_eq!(cost % 1000, 0, "{cost}");
        assert_eq!(walk(speed), p(1300, 790));
        assert_ne!(walk(speed - 1), p(1300, 790));
    }

    #[test]
    fn the_cost_of_a_jump_down_a_ramp_is_the_cost_of_the_tick() {
        use centelha_grid::tick::{Body, Field, Order, resolve_tick};
        use std::collections::BTreeMap;
        // um patamar a 6 m, uma rampa de 4 m no plano que desce a 4 m (27°) e, na ponta dela, a beira de 4 m até o
        // chão: a rota anda a rampa (que devolve 50 cm, R78) e salta
        let text = r#"{"version": 3, "nome": "Beira", "fonte": "Centelha", "licenca": "teste",
            "largura": 2000, "altura": 1500,
            "regioes": [{ "tipo": "piso", "pontos": [[0, 0], [700, 0], [700, 1500], [0, 1500]], "altura": 600 },
                        { "tipo": "piso", "pontos": [[700, 0], [1100, 0], [1100, 1500], [700, 1500]],
                          "rampa": { "de": [700, 790, 600], "ate": [1100, 790, 400] } }],
            "muros": [], "beiras": []}"#;
        let mut s = from_json(text, &arts(1)).expect("mapa");
        s.pieces[0].cm = (500, 790);
        let b = Board::new(&s);
        let r = b.route_with(&s, 0, p(1300, 790), true).expect("rota");
        assert_eq!(r.outcome, Outcome::Jump, "{}", b.ruler(&s, &r));
        let cost = r.cost.expect("custo");
        let g = b.ground().expect("chão");
        assert_eq!(g.descent_gain(&r.points), 50_000);
        assert_eq!(cost, r.length - 50_000);
        let land = *r.points.last().expect("pouso");
        // o Tick pousa com o passo do custo da tela, e não pousa com 1 cm a menos
        let piece = &s.pieces[0];
        let jump = r.jump.as_ref().expect("salto");
        let walk = |speed: i32| {
            let body = Body {
                pos: p(500, 790),
                radius: TOKEN_R_CM,
                side: 0,
                standing: true,
                overhead_lift: 100,
                reach: 100,
                height: piece.tall_cm,
                support: piece.support,
                swarm: None,
            };
            let order = Order::GoAlong {
                path: jump.path[1..].to_vec(),
                speed,
                jump: true,
            };
            let field = Field {
                walls: &[],
                difficult: &[],
                ground: Some(g),
            };
            resolve_tick(
                &BTreeMap::from([(0, body)]),
                &BTreeMap::from([(0, order)]),
                field,
            )[&0]
        };
        let speed = i32::try_from(cost.div_ceil(1000)).expect("passo");
        assert_eq!(walk(speed), land);
        assert_ne!(walk(speed - 1), land);
    }

    #[test]
    fn the_flyers_wear_the_band_of_the_engine() {
        use crate::elevation::{band, band_text};
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let texts: Vec<Option<&str>> = (0..16).map(|i| band_text(band(&s, &b, i))).collect();
        // a 1 m, o topo do Rente da peça de 60 cm: a borda fica na faixa de baixo
        assert_eq!(texts[14], Some("Rente"));
        assert_eq!(texts[15], Some("No ar"));
        assert!(texts[..14].iter().all(Option::is_none), "{texts:?}");
        // na rampa, o pé de quem voa conta do chão exato (`surface_ceil`): a 50 cm e a 1 m segue Rente em todo
        // ponto, e a 101 cm, No ar (do `floor_at`, que arredonda para baixo, a de 101 cm cairia no Rente). Ao mover
        // pela rampa, o pé fica sempre a pelo menos 50 cm do chão sob ela
        let mut s = s;
        let g = s.ground.clone().expect("chão");
        let mut odd = 0;
        for y in (1360..1500).step_by(7) {
            for x in (1210..1600).step_by(13) {
                let at = p(x, y);
                odd += usize::from(g.floor_at(at) != g.surface_ceil(at));
                s.pieces[14].cm = (x, y);
                for (fly, want) in [(50, "Rente"), (100, "Rente"), (101, "No ar")] {
                    s.pieces[14].set_fly(fly);
                    assert_eq!(
                        band_text(band(&s, &b, 14)),
                        Some(want),
                        "({x}, {y}) a {fly} cm"
                    );
                }
                s.pieces[14].set_fly(30);
                let v = crate::elevation::viewer(&s, &b, 14).expect("peça");
                assert_eq!(v.foot - g.surface_ceil(at), 50, "({x}, {y}) pedindo 30 cm");
            }
        }
        assert!(odd > 0, "a rampa devia ter pontos em que o chão arredonda");
    }

    #[test]
    fn the_high_ground_scales_with_the_target() {
        use crate::elevation::high;
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        // do palco (1 m) sobre a peça de pé ao pé dele: 1 m para 170 cm, terreno alto; de baixo, não
        assert_eq!(high(&s, &b, 12, 3), Some(true));
        assert_eq!(high(&s, &b, 3, 12), Some(false));
        // da plataforma (3 m) sobre quem está no chão
        assert_eq!(high(&s, &b, 10, 7), Some(true));
        // No ar a 1,10 m sobre quem está de pé no chão: o desnível que conta é o do alvo (1 m), e não o de quem
        // ataca (36 cm para 60 cm); com o Rente até 1 m no mínimo (GitLab 203), quem está No ar sobre um alvo de
        // 1,70 m no mesmo chão está sempre em terreno alto
        assert_eq!(high(&s, &b, 15, 7), Some(true));
        // Rente nunca está em terreno alto, nem sobre a caída
        assert_eq!(high(&s, &b, 14, 5), Some(false));
        assert_eq!(high(&s, &b, 99, 3), None);
    }

    /// A6: o desnível que conta é o da altura do alvo, nos dois sentidos. Na rampa a 80 cm (x = 1520, de 0 a 1 m
    /// em 4 m), o humano (170 cm) está em terreno alto contra o quadrúpede (120 cm, 71 cm) ao pé dela, e o
    /// quadrúpede na mesma altura não está contra o humano (100 cm). Pela altura de quem ataca, seria o contrário.
    #[test]
    fn the_high_ground_is_the_target_height_both_ways() {
        use crate::elevation::high;
        use centelha_grid::elevation::high_ground_cm;
        let on_ramp = (1520, 1425);
        let s = scene(&arts(16)).expect("sala");
        assert_eq!(
            (high_ground_cm(QUADRUPED_TALL_CM), high_ground_cm(170)),
            (71, 100)
        );
        // o humano (peça 3) sobe a rampa; o quadrúpede (peça 8) fica ao pé dela, no chão
        let mut up = s.clone();
        up.pieces[3].cm = on_ramp;
        let b = Board::new(&up);
        assert_eq!(b.ground().map(|g| g.floor_at(p(1520, 1425))), Some(80));
        assert_eq!(high(&up, &b, 3, 8), Some(true));
        // o quadrúpede sobe a rampa; o humano fica no chão, ao pé do palco
        let mut up = s;
        up.pieces[8].cm = on_ramp;
        let b = Board::new(&up);
        assert_eq!(high(&up, &b, 8, 3), Some(false));
    }

    #[test]
    fn the_jump_from_the_platform_lands_and_stops() {
        use crate::tick::Plan;
        let mut s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let goal = p(1880, 520);
        // sem o salto, recusado; com ele, o motor mede a queda e a régua mostra a altura, sem dano
        assert!(matches!(
            b.route_with(&s, 10, goal, false).expect("rota").outcome,
            Outcome::Climb(_)
        ));
        let r = b.route_with(&s, 10, goal, true).expect("rota");
        assert_eq!(r.outcome, Outcome::Jump, "{}", b.ruler(&s, &r));
        assert!(r.confirmable());
        let j = r.jump.clone().expect("salto");
        assert_eq!(j.down.height, 300);
        assert_eq!(r.points.last(), Some(&j.down.land));
        assert_eq!(j.path.last(), Some(&goal));
        let text = b.ruler(&s, &r);
        assert!(
            text.starts_with(
                "salta para baixo: queda de 3,0 m · 1 Tick no ar · D5 de pé · 2 de dano · sem dano com 11 · anda "
            ),
            "{text}"
        );
        assert!(text.ends_with(" m até o pouso"), "{text}");
        // o dano segue o Tamanho de quem salta, pelo motor: Pequeno ½ (os 2 fixos viram 1), Minúsculo nada
        let mut small = s.clone();
        small.pieces[10].size = Size::Small;
        let text = b.ruler(&small, &b.route_with(&small, 10, goal, true).expect("rota"));
        assert!(
            text.starts_with(
                "salta para baixo: queda de 3,0 m · 1 Tick no ar · D5 de pé · 1 de dano · sem dano com 11 · anda "
            ),
            "{text}"
        );
        small.pieces[10].size = Size::Minuscule;
        let text = b.ruler(&small, &b.route_with(&small, 10, goal, true).expect("rota"));
        assert!(
            text.starts_with(
                "salta para baixo: queda de 3,0 m · 1 Tick no ar · D5 de pé · sem dano · anda "
            ),
            "{text}"
        );
        // um Grande de corpo baixo (90 cm): 3 m passam de 3 vezes o corpo, e a ação é interrompida
        small.pieces[10].size = Size::Large;
        small.pieces[10].tall_cm = 90;
        let text = b.ruler(&small, &b.route_with(&small, 10, goal, true).expect("rota"));
        assert!(
            text.starts_with(
                "salta para baixo: queda de 3,0 m · 1 Tick no ar · 1 de Recuperação · interrompe a ação · D5 de pé · 2 de dano · "
            ),
            "{text}"
        );
        // o interruptor "não pode agir": Despencar, o dano inteiro e Caído
        let mut fallen = b.clone();
        fallen.plummet = true;
        let text = fallen.ruler(&s, &r);
        assert!(
            text.starts_with(
                "salta para baixo: queda de 3,0 m · 1 Tick no ar · 2 de dano · Caído · anda "
            ),
            "{text}"
        );
        // o Tick: a peça para no pouso, com a altura da queda, e a ordem acaba
        let mut plans = vec![None; 16];
        plans[10] = Some(Plan::Jump(j.path[1..].to_vec()));
        let moves = run_free(&s, &b, &mut plans);
        let m = moves.iter().find(|m| m.piece == 10).expect("andou");
        assert_eq!(m.to, (j.down.land.x(), j.down.land.y()));
        assert_eq!(m.fall, Some(300));
        assert_eq!(plans[10], None);
        // no próximo Tick ela fica no pouso
        s.pieces[10].cm = m.to;
        s.pieces[10].pos = s.foot(m.to);
        assert!(run_free(&s, &b, &mut plans).iter().all(|m| m.piece != 10));
        assert_eq!(s.pieces[10].pos.y, 0.0);
    }

    #[test]
    fn the_reach_counts_in_three_dimensions() {
        use crate::elevation::viewer;
        use crate::strike::target;
        let mut s = scene(&arts(16)).expect("sala");
        // a peça 2 no terreno difícil (chão 0) e a peça 0 a 60 cm de borda a borda no plano, a leste dela
        let at = (1080, 1120);
        let gap = 60;
        s.pieces[2].cm = at;
        s.pieces[0].cm = (at.0 + 2 * TOKEN_R_CM + gap, at.1);
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        let tall = s.pieces[2].tall_cm;
        let reach = |s: &Scene, r: i32| {
            let mut s = s.clone();
            s.pieces[2].reach = r;
            target(&s, &b, v.sight(), 2, 0).expect("alvo").reaches
        };
        // mesmo pé: igual ao plano (o `within` do motor)
        let (va, vt) = (viewer(&s, &b, 2).expect("2"), viewer(&s, &b, 0).expect("0"));
        assert_eq!((va.foot, vt.foot), (0, 0));
        for r in [59, 60, 61, 99, 100] {
            let flat = Shape::circle(va.pos, va.radius)
                .expect("base")
                .within(Shape::circle(vt.pos, vt.radius).expect("base"), r)
                .expect("alcance");
            assert_eq!(reach(&s, r), flat, "alcance {r}");
        }
        assert!(!reach(&s, 59) && reach(&s, 60));
        // o alvo 80 cm acima da cabeça: 60 no plano e 80 na vertical são 100 de borda a borda
        s.pieces[0].set_fly(tall + 80);
        assert_eq!(viewer(&s, &b, 0).expect("0").foot, tall + 80);
        assert!(reach(&s, 100), "1 m alcança");
        assert!(!reach(&s, 99), "99 cm não alcança");
    }

    #[test]
    fn the_cover_counts_the_pieces_in_the_way() {
        use crate::strike::{target, target_text, wall_cover};
        use centelha_grid::sight::CoverLevel;
        let mut s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        // a peça 3 contra a 7: o trecho que não tapa fica no meio, e a peça 6, de pé, está no caminho
        let open = wall_cover(&s, &b, v.sight(), 3, 7).expect("muros");
        assert_eq!(open.level, CoverLevel::Open);
        let t = target(&s, &b, v.sight(), 3, 7).expect("alvo");
        assert_eq!(t.cover.level, CoverLevel::Partial, "{:?}", t.cover);
        assert_eq!(target_text(t), " · não alcança · cobertura parcial");
        // caída, a peça 6 não cobre. Quem ataca e o alvo ficam com 40 cm de corpo, abaixo dos 50 cm da 6 deitada:
        // o corpo dela ainda estaria no caminho, e só o Caído a tira da conta
        s.pieces[3].tall_cm = 40;
        s.pieces[7].tall_cm = 40;
        let t = target(&s, &b, v.sight(), 3, 7).expect("alvo");
        assert_eq!(
            t.cover.level,
            CoverLevel::Partial,
            "de pé, baixos: {:?}",
            t.cover
        );
        s.pieces[6].standing = false;
        assert!(s.pieces[6].body_height() > 40);
        let t = target(&s, &b, v.sight(), 3, 7).expect("alvo");
        assert_eq!(t.cover.level, CoverLevel::Open, "{:?}", t.cover);
        assert_eq!(target_text(t), " · não alcança · sem cobertura");
        // o muro que dá pesada continua pesada com uma peça de pé no meio do caminho
        let s = {
            let mut s = scene(&arts(16)).expect("sala");
            let (a, z) = (s.pieces[1].cm, s.pieces[12].cm);
            s.pieces[9].cm = ((a.0 + z.0) / 2, (a.1 + z.1) / 2);
            s
        };
        // o tabuleiro e a visão da cena nova, e não os da anterior
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        let walls = wall_cover(&s, &b, v.sight(), 1, 12).expect("muros");
        assert_eq!(walls.level, CoverLevel::Heavy);
        // a peça 9 sozinha, sem os muros, cobre o alvo: ela está mesmo no caminho
        let body = |i| crate::elevation::viewer(&s, &b, i).expect("peça");
        let alone = v.sight().creature_cover(
            b.ground(),
            body(1),
            body(12),
            &[centelha_grid::sight::Bystander {
                body: body(9),
                prone: false,
            }],
        );
        assert_eq!(alone.level, CoverLevel::Partial, "{alone:?}");
        let t = target(&s, &b, v.sight(), 1, 12).expect("alvo");
        assert_eq!(t.cover, walls);
        // o limítrofe aparece no texto
        let edge = target(&s, &b, v.sight(), 6, 1).expect("alvo");
        assert!(edge.cover.borderline, "{:?}", edge.cover);
        assert_eq!(
            target_text(edge),
            " · não alcança · cobertura pesada (limítrofe)"
        );
        // perto: a 6 alcança a 3, sem cobertura; contra si mesma, nada
        let near = target(&s, &b, v.sight(), 6, 3).expect("alvo");
        assert_eq!(target_text(near), " · alcança · sem cobertura");
        assert_eq!(target(&s, &b, v.sight(), 6, 6), None);
        assert_eq!(target(&s, &b, v.sight(), 6, 99), None);
    }

    #[test]
    fn the_jump_fall_comes_from_the_engine() {
        use crate::board::{fall_text, jump_fall};
        use centelha_engine::fall::Damage;
        let land = |h, size, body| fall_text(jump_fall(h, size, body), false);
        let plummet = |h, size, body| fall_text(jump_fall(h, size, body), true);
        // 7 m Médio, o exemplo do livro: 1 Tick no ar, 1 de Recuperação, a ação interrompida, D10, 3d6, sem dano
        // com 28
        let f = jump_fall(700, Size::Medium, 170);
        assert_eq!(
            (f.difficulty, f.damage, f.clean),
            (Some(10), Damage { dice: 3, flat: 0 }, Some(28))
        );
        assert_eq!((f.air, f.recovery, f.interrupts), (1, 1, true));
        assert_eq!(
            fall_text(f, false),
            "1 Tick no ar · 1 de Recuperação · interrompe a ação · D10 de pé · 3d6 · sem dano com 28"
        );
        // despencando: o dano inteiro e Caído, sem teste
        assert!(f.plummet.prone);
        assert_eq!(fall_text(f, true), "1 Tick no ar · 3d6 · Caído");
        // 3 m Médio: 1 Tick no ar, sem Recuperação, a ação continua
        let f = jump_fall(300, Size::Medium, 170);
        assert_eq!((f.air, f.recovery, f.interrupts), (1, 0, false));
        assert_eq!(
            land(300, Size::Medium, 170),
            "1 Tick no ar · D5 de pé · 2 de dano · sem dano com 11"
        );
        // Grande de 3 m de corpo, caindo 10 m: os limites são 3 e 5 vezes o corpo (9 m e 15 m), então interrompe e
        // fica com 1 de Recuperação; a 7 m, onde o Médio já para, ele continua
        let f = jump_fall(1000, Size::Large, 300);
        assert_eq!((f.air, f.recovery, f.interrupts), (2, 1, true));
        assert_eq!(
            land(1000, Size::Large, 300),
            "2 Ticks no ar · 1 de Recuperação · interrompe a ação · D25 de pé · 5d6 · sem dano com 55"
        );
        let f = jump_fall(700, Size::Large, 300);
        assert_eq!((f.recovery, f.interrupts), (0, false));
        // o Tamanho divide os dados: o Pequeno fica com 2d6 e chega sem dano com 4 degraus
        assert_eq!(
            land(1000, Size::Small, 100),
            "2 Ticks no ar · 1 de Recuperação · interrompe a ação · D25 de pé · 2d6 · sem dano com 49"
        );
        // o Minúsculo tem a ação interrompida, mas nunca entra em Recuperação
        assert_eq!(
            land(1000, Size::Minuscule, 10),
            "2 Ticks no ar · interrompe a ação · D25 de pé · sem dano"
        );
        // o Despencar é sempre Caído, mesmo sem dano (o Minúsculo)
        for size in [Size::Minuscule, Size::Small, Size::Medium, Size::Large] {
            for h in [100, 300, 700, 1000, 4000] {
                assert!(jump_fall(h, size, 170).plummet.prone, "{size:?} {h}");
            }
        }
        assert_eq!(
            plummet(1000, Size::Minuscule, 10),
            "2 Ticks no ar · sem dano · Caído"
        );
        // as grandes alturas: o valor fixo e a Recuperação pelos Ticks no ar
        assert_eq!(
            land(4000, Size::Medium, 170),
            "4 Ticks no ar · 4 de Recuperação · interrompe a ação · D55 de pé · 81 de dano · sem dano com 217"
        );
        // até 2 m não há Tick no ar; abaixo de 1 m não há teste nem dano, nem despencando
        assert_eq!(land(199, Size::Medium, 170), "D2 de pé · sem dano");
        assert_eq!(land(99, Size::Medium, 170), "sem teste");
        assert_eq!(plummet(99, Size::Medium, 170), "sem dano");
    }

    #[test]
    fn the_pieces_stand_clear_of_walls_and_each_other() {
        let s = scene(&arts(16)).expect("sala");
        let r = TOKEN_R_CM as f32 / 100.0;
        for (i, q) in s.pieces.iter().enumerate() {
            let at = (q.pos.x, q.pos.z);
            for w in &s.walls {
                assert!(
                    dist_to_segment(at, w.a, w.b) > r + w.thickness * 0.5,
                    "peça {i} no muro"
                );
            }
            for &(a, b) in &s.ledges {
                assert!(dist_to_segment(at, a, b) > r, "peça {i} na beira");
            }
            for o in &s.pieces[i + 1..] {
                let (dx, dz) = (o.pos.x - at.0, o.pos.z - at.1);
                assert!(
                    dx * dx + dz * dz > (2.0 * r) * (2.0 * r),
                    "peça {i} encosta em outra"
                );
            }
        }
        // a peça 2 fica no terreno difícil
        let b = Board::new(&s);
        assert!(b.is_difficult(point(s.pieces[2].cm).expect("p")));
    }

    #[test]
    fn the_wall_cuts_the_area_and_the_low_wall_does_not() {
        let s = scene(&arts(16)).expect("sala");
        let b = Board::new(&s);
        let v = Vision::new(&s, &b);
        // a explosão ao lado da peça 0 alcança a base da 1, mas o muro está no meio
        let at = p(620, 800);
        let area = Tool::Burst.area(None, at).expect("área");
        let base1 = Shape::circle(point(s.pieces[1].cm).expect("p"), TOKEN_R_CM).expect("s");
        assert!(fraction_inside(base1, area) > 0, "sem muro, a 1 entraria");
        let h = hits(&s, &b, area, None, v.sight());
        assert!(h.iter().all(|h| h.piece != 1), "o muro tapa: {h:?}");
        assert!(h.iter().any(|h| h.piece == 0));
        // o trecho que não tapa deixa a explosão passar: no centro da 7, ao norte, ela pega a 6, ao sul
        let at = point(s.pieces[7].cm).expect("p");
        let area = Tool::Burst.area(None, at).expect("área");
        let h = hits(&s, &b, area, None, v.sight());
        assert!(h.iter().any(|h| h.piece == 6), "a grade não tapa: {h:?}");
        // e a visão: a 6 vê a 7 pela grade; a 0 não vê a 1; o jogador não vê a 9, e a régua não a conta
        assert!(v.sees(6, 7));
        assert!(!v.sees(0, 1));
        assert!(!v.side_sees(0, 9));
        let mut b = b;
        b.set_seen(0, v.seen_by(0));
        assert!(!b.blocker_ids(&s, 0).contains(&9));
    }

    #[test]
    fn the_fan_starts_in_front_of_the_caster_against_the_wall() {
        let s = scene(&arts(16)).expect("sala");
        let c = point(s.pieces[0].cm).expect("p");
        let area = Tool::Fan
            .area(Shape::circle(c, TOKEN_R_CM).ok(), p(c.x() + 300, c.y()))
            .expect("leque");
        assert_eq!(area.origin(), p(c.x() + TOKEN_R_CM, c.y()));
    }

    #[test]
    fn a_broken_map_gives_the_error_in_portuguese() {
        let e = from_json("{\"version\": 1}", &arts(1)).expect_err("quebrado");
        assert_eq!(e, "O mapa não abriu: falta o campo nome");
        let e = from_json("{", &arts(1)).expect_err("quebrado");
        assert!(e.starts_with("O mapa não abriu: JSON malformado"), "{e}");
        let bad = MAP_JSON.replace("\"tapa\": true", "\"tapa\": 0");
        let e = from_json(&bad, &arts(1)).expect_err("quebrado");
        assert_eq!(e, "O mapa não abriu: tipo errado");
    }

    // ---- as portas e as janelas (G015): os índices da sala v4
    const WINDOW: usize = 2;
    const DOOR: usize = 9;
    const SECRET: usize = 10;

    fn walks(b: &Board, from: (i32, i32), to: (i32, i32)) -> bool {
        centelha_grid::path::check_path(
            TOKEN_R_CM,
            &[p(from.0, from.1), p(to.0, to.1)],
            b.walls(),
            &[],
            &[],
        )
        .is_ok()
    }

    fn clear(b: &Board, from: (i32, i32), to: (i32, i32)) -> bool {
        b.sight().clear(p(from.0, from.1), p(to.0, to.1))
    }

    fn doors(s: &mut Scene) -> &mut Doors {
        s.doors.as_mut().expect("a sala tem portas")
    }

    /// O Mestre clica no muro: abre a fechada, fecha a aberta (pelo motor). Devolve se mudou.
    fn master_click(s: &mut Scene, wall: usize) -> bool {
        let d = doors(s);
        d.click_action(wall)
            .is_some_and(|a| d.act(DoorActor::Master, a, wall, &[], None).is_ok())
    }

    /// O Mestre revela a porta do muro `wall`. Devolve se revelou.
    fn master_reveal(s: &mut Scene, wall: usize) -> bool {
        doors(s)
            .act(DoorActor::Master, DoorAction::Reveal, wall, &[], None)
            .is_ok()
    }

    #[test]
    fn the_room_doors_are_the_maps() {
        let s = scene(&arts(16)).expect("a sala abre");
        let d = s.doors.as_ref().expect("portas");
        let got: Vec<_> = d
            .doors()
            .iter()
            .map(|o| (o.wall, o.kind, o.is_open(), o.secret, o.opener))
            .collect();
        use centelha_grid::map::{Opener, OpeningKind};
        assert_eq!(
            got,
            vec![
                (WINDOW, OpeningKind::Window, false, false, Opener::Everyone),
                (DOOR, OpeningKind::Door, true, false, Opener::Everyone),
                (SECRET, OpeningKind::Door, false, true, Opener::Master),
            ]
        );
    }

    #[test]
    fn a_closed_door_bars_the_path_and_the_sight_and_an_open_one_does_not() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        let (n, so) = ((900, 600), (900, 800));
        let open = Board::new(&s);
        assert!(
            walks(&open, n, so) && clear(&open, n, so),
            "a porta 9 começa aberta"
        );
        assert!(master_click(&mut s, DOOR));
        let shut = open.rebuilt(&s);
        assert!(!walks(&shut, n, so), "fechada, barra");
        assert!(!clear(&shut, n, so), "fechada, tapa");
        // a lista do motor tem o muro a mais, e é a `path_walls_with` com a porta fechada
        assert_eq!(shut.walls().len(), open.walls().len() + 1);
        // a visão das peças: a 14 (voando ao norte) e a 2 (ao sul) se veem pela porta aberta, e não pela fechada
        assert!(Vision::new(&scene(&arts(16)).expect("sala"), &open).sees(2, 14));
        assert!(!Vision::new(&s, &shut).sees(2, 14));
        assert!(master_click(&mut s, DOOR));
        let again = shut.rebuilt(&s);
        assert!(
            walks(&again, n, so) && clear(&again, n, so),
            "aberta de novo"
        );
    }

    #[test]
    fn the_window_lets_the_sight_through_and_not_the_path() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        let b = Board::new(&s);
        let (n, so) = ((1550, 600), (1550, 800));
        assert!(!walks(&b, n, so));
        assert!(clear(&b, n, so));
        // a janela não muda o que barra: o clique não a abre
        assert!(!doors(&mut s).can_toggle(WINDOW));
        assert_eq!(doors(&mut s).click_action(WINDOW), None);
    }

    #[test]
    fn opening_and_closing_redoes_the_route() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        // a peça 1 está ao norte do muro do meio, que vai de ponta a ponta: o vão é a porta 9
        let goal = p(900, 900);
        let open = Board::new(&s);
        let through = open.route(&s, 1, goal).expect("rota");
        assert!(through.confirmable(), "{:?}", through.outcome);
        assert!(master_click(&mut s, DOOR));
        let shut = open.rebuilt(&s);
        let blocked = shut.route(&s, 1, goal);
        assert!(
            blocked.as_ref().is_none_or(|r| !r.confirmable()),
            "com a porta fechada, não há caminho: {blocked:?}"
        );
        assert!(master_click(&mut s, DOOR));
        let back = shut.rebuilt(&s).route(&s, 1, goal).expect("rota");
        assert_eq!(back.points, through.points);
    }

    #[test]
    fn the_player_view_does_not_show_the_secret_door() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        let (n, so) = ((400, 600), (400, 800));
        assert_eq!(
            s.look(SECRET),
            Look::Secret,
            "o Mestre vê a porta secreta marcada"
        );
        // o Mestre abre a porta secreta: para ele, ela passa
        assert!(master_click(&mut s, SECRET));
        let master = Board::new(&s);
        assert!(clear(&master, n, so), "visão");
        assert!(walks(&master, n, so), "caminho");
        // como jogador: a versão dos jogadores, com o muro 0 inteiro no lugar da porta secreta, que segue barrando
        doors(&mut s).set_as_player(true);
        let player = master.rebuilt(&s);
        assert!(!walks(&player, n, so) && !clear(&player, n, so));
        assert_eq!(s.look(SECRET), Look::Stone, "sem nada que a distinga");
        assert!(!doors(&mut s).can_toggle(SECRET));
        let map = Map::from_json(MAP_JSON).expect("mapa");
        let players = map.for_players();
        assert_eq!(
            player.walls().len(),
            players.walls().len() - 1 + map.edges().len() + 4,
            "a porta 9, aberta, não barra"
        );
        let whole = (p(0, 700), p(800, 700));
        assert!(
            player.walls().iter().any(|w| (w.a(), w.b()) == whole),
            "o muro 0 inteiro"
        );
        assert!(!master.walls().iter().any(|w| (w.a(), w.b()) == whole));
        // a porta que todos abrem, o jogador abre; a janela, não
        assert!(doors(&mut s).can_toggle(DOOR));
        assert_eq!(
            doors(&mut s).act(DoorActor::Player, DoorAction::Reveal, SECRET, &[], None),
            Err(DoorRefusal::NotAnOpening),
            "o jogador não revela, e para ele ali é muro"
        );
    }

    #[test]
    fn revealing_shows_the_door_to_the_players() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        let (n, so) = ((400, 600), (400, 800));
        assert!(master_click(&mut s, SECRET));
        assert!(master_reveal(&mut s, SECRET));
        assert!(!master_reveal(&mut s, SECRET), "uma vez só");
        doors(&mut s).set_as_player(true);
        let player = Board::new(&s);
        // revelada, a porta é comum para os jogadores: aparece, e o estado do Mestre (aberta) vale para eles
        assert_eq!(s.look(SECRET), Look::DoorOpen);
        assert!(walks(&player, n, so) && clear(&player, n, so));
        assert!(
            !player
                .walls()
                .iter()
                .any(|w| (w.a(), w.b()) == (p(0, 700), p(800, 700)))
        );
        // quem abre continua sendo o Mestre
        assert!(!doors(&mut s).can_toggle(SECRET));
        doors(&mut s).set_as_player(false);
        assert!(master_click(&mut s, SECRET));
        assert_eq!(
            s.look(SECRET),
            Look::DoorClosed,
            "revelada e fechada, sem a marca de secreta"
        );
    }

    #[test]
    fn the_board_sight_at_the_start_is_the_maps() {
        // a visão do tabuleiro, sem mexer em porta, é a `sight` do motor: os mesmos `clear` numa grade de pontos
        let map = Map::from_json(MAP_JSON).expect("mapa");
        let s = from_map(&map, &arts(16));
        let (board, engine) = (Board::new(&s), map.sight());
        let points: Vec<Point> = (0..=10)
            .flat_map(|i| (0..=7).map(move |j| p(i * 200, j * 200 + 50)))
            .collect();
        let mut blocked = 0;
        for &a in &points {
            for &b in &points {
                let want = engine.clear(a, b);
                assert_eq!(board.sight().clear(a, b), want, "{a:?} {b:?}");
                blocked += usize::from(!want);
            }
        }
        // a grade cruza os muros: a conta não é só de pares livres
        assert!(blocked > 1000, "{blocked}");
    }

    #[test]
    fn the_frame_goes_around_the_lit_door_and_never_around_a_plain_wall() {
        const BOX: usize = 30 * 16;
        let mut s = scene(&arts(16)).expect("a sala abre");
        let plain = crate::mesh::walls(&s).0.0;
        let framed = |s: &mut Scene, lit: Option<usize>| {
            s.lit = lit;
            let (b, n) = crate::mesh::walls(s);
            assert_eq!(b.len(), n as usize * 16);
            b.0
        };
        // a moldura cresce para todos os lados da porta, também na folha aberta; o resto do desenho não muda
        assert_eq!(s.look(DOOR), Look::DoorOpen);
        for i in [DOOR, SECRET] {
            let with = framed(&mut s, Some(i));
            assert_eq!(with.len(), plain.len() + 4 * BOX, "o muro {i}");
            assert_eq!(with[..plain.len()], plain[..]);
            let at: Vec<[f32; 4]> = with[plain.len()..]
                .as_chunks::<16>()
                .0
                .iter()
                .map(|v| {
                    std::array::from_fn(|k| {
                        f32::from_le_bytes(v[k * 4..k * 4 + 4].try_into().expect("quatro bytes"))
                    })
                })
                .collect();
            assert!(at.iter().all(|v| v[3] >= 10.0 && v[3] < 12.0), "o material");
            let w = s.drawn_wall(i).expect("o muro");
            let span = |k: usize| {
                at.iter()
                    .fold((f32::MAX, f32::MIN), |m, v| (m.0.min(v[k]), m.1.max(v[k])))
            };
            let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
            for (k, a, b) in [(0, w.a.0, w.b.0), (2, w.a.1, w.b.1)] {
                let (lo, hi) = span(k);
                assert!(lo < a.min(b) - 0.06 && hi > a.max(b) + 0.06, "o lado {k}");
            }
            let (lo, hi) = span(1);
            assert!(near(lo, w.base) && near(hi, w.base + w.height + 0.07));
        }
        // o muro comum, o que não existe e, para quem joga, a porta secreta escondida: nada
        assert_eq!(framed(&mut s, Some(0)), plain);
        assert_eq!(framed(&mut s, Some(999)), plain);
        doors(&mut s).set_as_player(true);
        let shown = framed(&mut s, None);
        assert_eq!(framed(&mut s, Some(SECRET)), shown);
        assert_ne!(framed(&mut s, Some(DOOR)), shown);
    }

    #[test]
    fn the_player_list_has_nothing_of_the_secret_door() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        let map = Map::from_json(MAP_JSON).expect("mapa");
        assert_eq!(
            doors(&mut s).player_walls(),
            None,
            "no modo Mestre, os muros são os da cena"
        );
        doors(&mut s).set_as_player(true);
        let shown = doors(&mut s).shown();
        // a janela e a porta 9, pelos índices da versão dos jogadores (os mesmos aqui: a junção é a do muro 0)
        assert_eq!(
            shown.iter().map(|(j, _)| *j).collect::<Vec<_>>(),
            vec![WINDOW, DOOR]
        );
        assert!(shown.iter().all(|(_, d)| !d.secret && !d.revealed));
        let players = map.for_players();
        let hides = players.hides().iter().filter(|&&h| h).count();
        assert_eq!(
            doors(&mut s).player_walls(),
            Some((players.walls().len(), hides))
        );
        assert_eq!(doors(&mut s).player_walls(), Some((10, 8)));
        // revelada, a porta aparece aos jogadores, comum, no índice dela
        doors(&mut s).set_as_player(false);
        assert!(master_reveal(&mut s, SECRET));
        doors(&mut s).set_as_player(true);
        let shown = doors(&mut s).shown();
        assert_eq!(
            shown.iter().map(|(j, _)| *j).collect::<Vec<_>>(),
            vec![WINDOW, DOOR, SECRET]
        );
        assert!(shown.iter().all(|(_, d)| !d.secret && !d.revealed));
        assert_eq!(doors(&mut s).player_walls(), Some((12, 10)));
    }

    // ---- a porta em jogo (G021): pela peça, pelo motor

    /// A peça `i` da sala clica no muro `wall`, no modo Mestre: o ator vem do lado dela, e os vigias são as peças
    /// de jogador da visão.
    fn piece_click(s: &mut Scene, i: usize, wall: usize) -> Result<Note, DoorRefusal> {
        let board = Board::new(s);
        let watchers = Vision::new(s, &board).viewers(0);
        let side = s.pieces[i].side;
        let name = s.pieces[i].name.clone();
        let d = doors(s);
        let actor = door_view::actor(d.as_player(), Some(side));
        let action = d.click_action(wall).expect("não é janela");
        d.act(actor, action, wall, &watchers, Some(name))
    }

    #[test]
    fn who_acts_comes_from_the_mode_and_the_side_of_the_piece() {
        assert_eq!(door_view::actor(false, None), DoorActor::Master);
        assert_eq!(door_view::actor(false, Some(0)), DoorActor::Player);
        assert_eq!(door_view::actor(false, Some(1)), DoorActor::Npc);
        // no modo jogador, quem está na tela é o jogador, com qualquer peça
        assert_eq!(door_view::actor(true, None), DoorActor::Player);
        assert_eq!(door_view::actor(true, Some(1)), DoorActor::Player);
    }

    #[test]
    fn a_piece_opens_and_closes_the_door() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        // a peça 0, de jogador, fecha a porta 9 (todos abrem) e abre de novo
        let shut = piece_click(&mut s, 0, DOOR).expect("o jogador fecha a porta 9");
        assert_eq!(
            (shut.action, shut.revealed, shut.hidden),
            (DoorAction::Close, false, false)
        );
        assert!(!doors(&mut s).at(DOOR).expect("porta").is_open());
        assert_eq!(shut.text(), format!("{} fechou a porta.", s.pieces[0].name));
        let open = piece_click(&mut s, 0, DOOR).expect("e abre");
        assert_eq!(open.action, DoorAction::Open);
        assert!(doors(&mut s).at(DOOR).expect("porta").is_open());
        // o estado é o do motor
        assert_eq!(
            doors(&mut s).at(DOOR).map(|d| d.state),
            Some(centelha_grid::map::DoorState::Open)
        );
        // a peça 1, do Mestre (NPC), abre a porta secreta, que só o Mestre abre
        assert!(piece_click(&mut s, 1, SECRET).is_ok());
        assert!(doors(&mut s).at(SECRET).expect("porta").is_open());
        // a peça de jogador não abre a do Mestre depois de revelada: a frase do motor
        assert_eq!(
            piece_click(&mut s, 0, SECRET),
            Err(DoorRefusal::MasterOpens)
        );
    }

    #[test]
    fn the_players_refusal_on_the_secret_door_is_the_walls() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        // o muro 0 é muro comum; a 10 é a porta secreta escondida
        let wall = piece_click(&mut s, 0, 0);
        let secret = piece_click(&mut s, 0, SECRET);
        assert_eq!(wall, Err(DoorRefusal::NotAnOpening));
        assert_eq!(secret, wall, "a mesma variante");
        let name = s.pieces[0].name.clone();
        let text = |r: &Result<Note, DoorRefusal>| {
            door_view::refusal_text(
                Some(&name),
                door_view::Refused::Door(*r.as_ref().expect_err("recusa")),
            )
        };
        assert_eq!(text(&secret), text(&wall), "a mesma frase");
        assert_eq!(
            text(&secret),
            format!("{name}: aqui não há porta nem janela.")
        );
        // e nada mudou: a porta segue fechada e escondida
        let d = doors(&mut s).at(SECRET).expect("porta");
        assert!(!d.is_open() && d.hidden());
        // o que a tela mostra ao jogador: o mesmo do muro (pedra), e nada da porta no estado
        doors(&mut s).set_as_player(true);
        assert_eq!(s.look(SECRET), Look::Stone);
        assert_eq!(s.look(SECRET), s.look(0));
        assert!(
            doors(&mut s)
                .shown()
                .iter()
                .all(|(_, d)| d.kind != centelha_grid::map::OpeningKind::Door || d.wall == DOOR)
        );
        // no modo jogador, quem age é o jogador, mesmo com a peça do Mestre escolhida
        let actor = door_view::actor(true, Some(1));
        let d = doors(&mut s);
        assert_eq!(
            d.act(actor, DoorAction::Open, SECRET, &[], None),
            d.clone().act(actor, DoorAction::Open, 0, &[], None)
        );
    }

    #[test]
    fn opening_in_sight_reveals_and_far_from_sight_does_not() {
        // à vista: a peça 0, de jogador, está logo ao sul da porta secreta; a peça 1, do Mestre, abre do norte
        let mut s = scene(&arts(16)).expect("a sala abre");
        let seen = piece_click(&mut s, 1, SECRET).expect("o NPC abre");
        assert!(seen.revealed && !seen.hidden);
        assert!(
            seen.text()
                .ends_with("à vista de uma peça de jogador: ela fica revelada.")
        );
        assert!(doors(&mut s).at(SECRET).expect("porta").revealed);
        // longe da vista: sem peça de jogador que veja o trecho, ela abre e segue secreta
        let mut s = scene(&arts(16)).expect("a sala abre");
        for p in s.pieces.iter_mut().filter(|p| p.side == 0) {
            p.cm = FAR;
        }
        let far = piece_click(&mut s, 1, SECRET).expect("o NPC abre");
        assert!(!far.revealed && far.hidden);
        let d = doors(&mut s).at(SECRET).expect("porta");
        assert!(d.is_open() && d.hidden());
        // fechar não revela
        let shut = piece_click(&mut s, 1, SECRET).expect("o NPC fecha");
        assert!(!shut.revealed && shut.hidden);
        // e a nota da porta escondida não aparece no registro do jogador
        let notes = [far, shut];
        assert_eq!(door_view::notes_text(&notes, true), "");
        assert!(door_view::notes_text(&notes, false).contains("longe da vista dos jogadores"));
    }

    /// Um lugar da sala de onde nenhuma peça vê o trecho da porta secreta.
    const FAR: (i32, i32) = (1700, 1300);

    #[test]
    fn after_the_reveal_the_player_sees_the_door() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        let (n, so) = ((400, 600), (400, 800));
        let note = piece_click(&mut s, 1, SECRET).expect("o NPC abre à vista");
        assert!(note.revealed);
        doors(&mut s).set_as_player(true);
        let player = Board::new(&s);
        // revelada e aberta: o jogador a vê aberta, passa e vê por ela, e o registro dele tem a nota
        assert_eq!(s.look(SECRET), Look::DoorOpen);
        assert!(walks(&player, n, so) && clear(&player, n, so));
        assert!(door_view::notes_text(&[note], true).contains("fica revelada"));
        let shown = doors(&mut s).shown();
        assert!(
            shown
                .iter()
                .any(|(j, d)| *j == SECRET && d.is_open() && !d.secret && !d.revealed)
        );
        // o jogador fecha? não: quem abre é o Mestre (a frase do motor)
        assert!(!doors(&mut s).can_toggle(SECRET));
        assert_eq!(
            doors(&mut s).act(DoorActor::Player, DoorAction::Close, SECRET, &[], None),
            Err(DoorRefusal::MasterOpens)
        );
    }

    /// Uma peça de jogador de teste no ponto, como a visão a olha, com o alcance de toque de teste (1 m).
    fn body_at(x: i32, y: i32) -> Option<(Viewer, i32)> {
        Some((
            Viewer {
                pos: p(x, y),
                radius: TOKEN_R_CM,
                foot: 0,
                height: 170,
                stance: Stance::Upright,
            },
            100,
        ))
    }

    /// O jogador tenta pela peça `body` no muro `wall`: o clique, na ordem do `attempt`.
    fn player_try(
        s: &mut Scene,
        wall: usize,
        body: Option<(Viewer, i32)>,
    ) -> Result<Note, door_view::Refused> {
        let d = doors(s);
        let action = d.click_action(wall).expect("não é janela");
        d.attempt(
            DoorActor::Player,
            action,
            wall,
            &[],
            Some("Lobo".to_owned()),
            body,
        )
    }

    #[test]
    fn the_reach_is_asked_only_after_the_engine_accepts() {
        let mut s = scene(&arts(16)).expect("a sala abre");
        let not_here = Err(door_view::Refused::Door(DoorRefusal::NotAnOpening));
        // a peça encostada no sul da porta secreta (300 a 500, y 700) e do muro 0 (0 a 300): ao alcance dos dois, a
        // porta secreta escondida dá a mesma recusa do muro comum
        let near = body_at(300, 790);
        let secret = player_try(&mut s, SECRET, near);
        let wall = player_try(&mut s, 0, near);
        assert_eq!(secret, not_here);
        assert_eq!(secret, wall, "ao alcance, igual ao muro");
        // longe dos dois (no canto sudeste): a mesma recusa, e não a de alcance, que denunciaria a porta
        let far = body_at(1900, 1400);
        let secret_far = player_try(&mut s, SECRET, far);
        let wall_far = player_try(&mut s, 0, far);
        assert_eq!(secret_far, not_here);
        assert_eq!(secret_far, wall_far, "fora de alcance, igual ao muro");
        assert_eq!(
            door_view::refusal_text(Some("Lobo"), secret_far.expect_err("recusa")),
            door_view::refusal_text(Some("Lobo"), wall_far.expect_err("recusa"))
        );
        // sem peça escolhida: também a recusa do muro antes de qualquer outra
        assert_eq!(player_try(&mut s, SECRET, None), not_here);
        assert_eq!(player_try(&mut s, 0, None), not_here);
        // a porta 9 (800 a 1000, y 700), que o jogador conhece: longe, não alcança; sem peça, não age; nada muda
        let door = player_try(&mut s, DOOR, far);
        assert_eq!(door, Err(door_view::Refused::Reach));
        assert_eq!(
            door_view::refusal_text(Some("Lobo"), door.expect_err("recusa")),
            "Lobo: a peça não alcança a porta."
        );
        assert_eq!(
            player_try(&mut s, DOOR, None),
            Err(door_view::Refused::NoPiece)
        );
        assert!(
            doors(&mut s).at(DOOR).expect("porta").is_open(),
            "nada mudou"
        );
        // ao alcance, fecha
        let shut = player_try(&mut s, DOOR, body_at(900, 790)).expect("ao alcance, fecha");
        assert_eq!(shut.action, DoorAction::Close);
        assert!(!doors(&mut s).at(DOOR).expect("porta").is_open());
        // o Mestre pelo controle não tem alcance
        let d = doors(&mut s);
        assert!(
            d.attempt(DoorActor::Master, DoorAction::Open, DOOR, &[], None, None)
                .is_ok()
        );
    }

    #[test]
    fn the_players_door_states_follow_the_players_map_with_the_secret_first() {
        // a sugestão da revisão (G022): com a secreta antes das portas comuns na lista de muros, os índices do Mestre
        // e os dos jogadores deixam de coincidir; o que barra e a visão do jogador têm de ser os da sala de sempre
        let line = r#"
    { "de": [300, 700], "ate": [500, 700], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre" },"#;
        assert!(MAP_JSON.contains(line));
        let first = MAP_JSON.replace(line, "").replacen(
            "\"muros\": [",
            &["\"muros\": [", line].concat(),
            1,
        );
        let mut usual = scene(&arts(16)).expect("a sala abre");
        let mut moved = from_json(&first, &arts(16)).expect("a sala com a secreta primeiro");
        assert_eq!(
            doors(&mut moved)
                .doors()
                .iter()
                .map(|d| d.wall)
                .collect::<Vec<_>>(),
            vec![0, 3, 10],
            "a secreta é o muro 0, a janela o 3, a porta o 10"
        );
        let seen = |s: &mut Scene| {
            doors(s).set_as_player(true);
            let d = s.doors.as_ref().expect("portas");
            let mut walls: Vec<_> = d
                .path_walls()
                .iter()
                .map(|w| {
                    let (a, b) = (w.a(), w.b());
                    let key = |q: Point| (q.x(), q.y());
                    if key(a) <= key(b) {
                        (key(a), key(b))
                    } else {
                        (key(b), key(a))
                    }
                })
                .collect();
            walls.sort_unstable();
            let sight = d.sight();
            let points: Vec<Point> = (0..=10)
                .flat_map(|i| (0..=7).map(move |j| p(i * 200, j * 200 + 50)))
                .collect();
            let clear: Vec<bool> = points
                .iter()
                .flat_map(|&a| points.iter().map(move |&b| (a, b)))
                .map(|(a, b)| sight.clear(a, b))
                .collect();
            doors(s).set_as_player(false);
            (walls, clear)
        };
        assert_eq!(seen(&mut usual), seen(&mut moved), "a porta 9 aberta");
        assert!(master_click(&mut usual, DOOR) && master_click(&mut moved, 10));
        assert_eq!(seen(&mut usual), seen(&mut moved), "a porta 9 fechada");
    }

    type PlayerView = (
        Vec<(usize, door_view::Door)>,
        Option<(usize, usize)>,
        Vec<(Point, Point)>,
        Vec<Look>,
        Vec<bool>,
    );

    /// O que a vista do jogador mostra: as aberturas do estado da P2, os muros, o que barra, o desenho de cada muro
    /// da cena e a visão numa grade de pontos.
    fn player_view(s: &mut Scene) -> PlayerView {
        doors(s).set_as_player(true);
        let d = s.doors.as_ref().expect("portas");
        // o desenho de cada muro da cena, fora a linha do meio a oeste da porta 9 (y 700, x até 800), que a versão
        // dos jogadores junta num muro só: ali, tudo pedra
        let on_line = |w: &Wall| w.a.1 == 7.0 && w.b.1 == 7.0 && w.a.0.max(w.b.0) <= 8.0;
        assert!(
            (0..s.walls.len())
                .filter(|&i| on_line(&s.walls[i]))
                .all(|i| s.look(i) == Look::Stone),
            "a linha a oeste da porta 9 é pedra"
        );
        let looks = (0..s.walls.len())
            .filter(|&i| !on_line(&s.walls[i]))
            .map(|i| s.look(i))
            .collect();
        let sight = d.sight();
        let points: Vec<Point> = (0..=10)
            .flat_map(|i| (0..=7).map(move |j| p(i * 200, j * 200 + 50)))
            .collect();
        let clear = points
            .iter()
            .flat_map(|&a| points.iter().map(move |&b| (a, b)))
            .map(|(a, b)| sight.clear(a, b))
            .collect();
        (
            d.shown(),
            d.player_walls(),
            d.path_walls().iter().map(|w| (w.a(), w.b())).collect(),
            looks,
            clear,
        )
    }

    #[test]
    fn the_hidden_secret_door_looks_like_a_plain_wall_to_the_player() {
        hidden_secret_canary(false);
    }

    #[test]
    fn the_secret_door_opened_by_the_master_far_from_sight_still_looks_like_a_wall() {
        // a sugestão da revisão (G022): a secreta aberta pelo Mestre, longe da vista, segue um muro para o jogador
        hidden_secret_canary(true);
    }

    /// O canário na tela: a sala com a porta secreta escondida (fechada, ou aberta pelo Mestre sem ninguém ver) e a
    /// mesma sala com aquele trecho de muro comum (o muro do meio a oeste da porta 9 inteiro, como a versão dos
    /// jogadores o junta) dão ao jogador a mesma vista, depois da mesma recusa no mesmo trecho.
    fn hidden_secret_canary(open: bool) {
        let mut plain = MAP_JSON.replace(
            r#"{ "de": [0, 700], "ate": [300, 700], "espessura": 20, "tapa": true }"#,
            r#"{ "de": [0, 700], "ate": [800, 700], "espessura": 20, "tapa": true }"#,
        );
        for gone in [
            r#",
    { "de": [300, 700], "ate": [500, 700], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre" }"#,
            r#",
    { "de": [500, 700], "ate": [800, 700], "espessura": 20, "tapa": true }"#,
        ] {
            assert!(plain.contains(gone), "{gone}");
            plain = plain.replace(gone, "");
        }
        let mut secret = scene(&arts(16)).expect("a sala abre");
        if open {
            assert!(master_click(&mut secret, SECRET), "o Mestre abre");
            let d = doors(&mut secret).at(SECRET).expect("porta");
            assert!(d.is_open() && d.hidden(), "aberta e ainda secreta");
        }
        let mut wall = from_json(&plain, &arts(16)).expect("a sala sem a porta secreta");
        let near = body_at(400, 790);
        let tried = (
            player_try(&mut secret, SECRET, near),
            player_try(&mut wall, SECRET, near),
        );
        assert_eq!(tried.0, tried.1);
        assert_eq!(player_view(&mut secret), player_view(&mut wall));
        // e o registro do jogador: a recusa, letra por letra
        assert_eq!(
            door_view::refusal_text(Some("Lobo"), tried.0.expect_err("recusa")),
            door_view::refusal_text(Some("Lobo"), tried.1.expect_err("recusa"))
        );
    }

    /// Um mapa de 20 m por 14 m só com os pisos dados.
    fn floors(regions: &str) -> Map {
        let text = format!(
            r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1400,"regioes":[{regions}],"muros":[],"beiras":[]}}"#
        );
        Map::from_json(&text).expect("mapa")
    }

    fn floor_text((x0, y0, x1, y1): (i32, i32, i32, i32), more: &str) -> String {
        format!(
            r#"{{"tipo":"piso","pontos":[[{x0},{y0}],[{x1},{y0}],[{x1},{y1}],[{x0},{y1}]]{more}}}"#
        )
    }

    /// A altura do chão no desenho, em cm.
    fn drawn_at(s: &Scene, x: i32, y: i32) -> f32 {
        scene::height_at(&s.regions, x as f32 / 100.0, y as f32 / 100.0) * 100.0
    }

    /// Onde dois pisos se cobrem vale o último da lista, mesmo que o outro seja mais alto: o buraco na plataforma, a ponte sobre o
    /// buraco, a rampa que desce nele e o piso sem altura, que não é nível nenhum.
    #[test]
    fn the_last_floor_wins_over_a_higher_one() {
        let map = floors(
            &[
                floor_text((200, 200, 1400, 1200), r#","altura":200"#),
                floor_text((400, 300, 1200, 1000), r#","altura":-300"#),
                floor_text((700, 200, 900, 1200), r#","altura":50"#),
                floor_text(
                    (400, 400, 700, 600),
                    r#","rampa":{"de":[400,500,200],"ate":[700,500,-300]}"#,
                ),
                floor_text((500, 800, 600, 900), ""),
            ]
            .join(","),
        );
        let s = from_map(&map, &[]);
        for (at, want) in [
            ((100, 100), 0.0),
            ((300, 700), 200.0),
            ((1000, 700), -300.0),
            ((800, 700), 50.0),
            ((550, 500), -50.0),
            ((550, 850), -300.0),
        ] {
            assert!((drawn_at(&s, at.0, at.1) - want).abs() < 0.1, "{at:?}");
        }
        // o raio que desce reto acerta o chão que vale, e não um piso por cima dele
        for (x, y, want) in [(1000, 700, -3.0), (800, 700, 0.5), (300, 700, 2.0)] {
            let ray = crate::camera::Ray {
                origin: crate::math::Vec3::new(x as f32 / 100.0, 20.0, y as f32 / 100.0),
                dir: crate::math::Vec3::new(0.0, -1.0, 0.0),
            };
            let hit = crate::pick::pick(&s, &ray, facing_south(&ray));
            let Some(crate::pick::Hit::Floor { y: got, .. }) = hit else {
                panic!("({x}, {y}): {hit:?}")
            };
            assert!((got - want).abs() < 1e-3, "({x}, {y}): {got}");
        }
    }

    /// A peça no fundo do fosso está à vista: o raio que vem de cima, da margem, acerta nela, e não num térreo que a tape.
    #[test]
    fn the_piece_in_the_moat_can_be_clicked() {
        let map = floors(
            &[
                floor_text((0, 0, 2000, 1400), ""),
                floor_text((800, 0, 1200, 1400), r#","altura":-300"#),
            ]
            .join(","),
        );
        let mut s = from_map(&map, &[]);
        let mut piece = scene::piece(&s.regions, 10.0, 3.0, 0.0, 0, &arts(1)[0]);
        piece.pos = s.foot((1000, 300));
        assert_eq!(piece.pos.y, -3.0);
        let middle = piece.pos + crate::math::Vec3::new(0.0, piece.height * 0.5, 0.0);
        s.pieces.push(piece);
        let from = crate::math::Vec3::new(10.0, 12.0, 11.0);
        let ray = crate::camera::Ray {
            origin: from,
            dir: middle - from,
        };
        let hit = crate::pick::pick(&s, &ray, facing_south(&ray));
        assert_eq!(hit, Some(crate::pick::Hit::Piece(0)));
    }

    fn facing_south(ray: &crate::camera::Ray) -> crate::perch::Eye {
        crate::perch::Eye {
            at: ray.origin,
            right: crate::math::Vec3::new(1.0, 0.0, 0.0),
        }
    }

    /// As paredes do fosso e os lados da ponte aparecem, e onde a rampa chega ao fundo não há parede.
    #[test]
    fn the_moat_has_walls_and_the_foot_of_the_ramp_has_none() {
        let map = floors(
            &[
                floor_text((800, 0, 1200, 1400), r#","altura":-300"#),
                floor_text(
                    (200, 1100, 800, 1300),
                    r#","rampa":{"de":[200,1200,0],"ate":[800,1200,-300]}"#,
                ),
                floor_text((800, 600, 1200, 800), r#","altura":0"#),
            ]
            .join(","),
        );
        let s = from_map(&map, &[]);
        let face = |x: f32, z: f32| {
            s.sides
                .iter()
                .find(|w| dist_to_segment((x, z), w.a, w.b) < 0.01)
                .map(|w| (w.base, w.base + w.height))
        };
        assert_eq!(face(8.0, 3.0), Some((-3.0, 0.0)), "a parede do fosso");
        assert_eq!(face(10.0, 6.0), Some((-3.0, 0.0)), "o lado da ponte");
        assert_eq!(face(8.0, 12.0), None, "o pé da rampa");
        assert_eq!(face(8.0, 7.0), None, "a cabeceira da ponte");
        assert!(face(5.0, 11.0).is_some(), "o lado da rampa");
    }

    /// O corte só mexe no que um piso mais baixo cobre: sem nenhum, as regiões são as do mapa, uma a uma, com o térreo antes.
    #[test]
    fn a_map_with_nothing_lower_on_top_is_drawn_whole() {
        for text in [
            MAP_JSON,
            include_str!("../../centelha-web/art/grid/mapas/terreno-aberto.json"),
            include_str!("../../centelha-web/art/grid/mapas/salao-com-galeria.json"),
            include_str!("../../centelha-web/art/grid/mapas/taverna.json"),
        ] {
            let map = Map::from_json(text).expect("mapa");
            let floors = map
                .regions()
                .iter()
                .filter(|r| r.kind() == RegionKind::Floor);
            assert_eq!(boxes(&map).len(), 1 + floors.count(), "{}", map.name());
        }
    }

    fn polygon_text(points: &[(i32, i32)], more: &str) -> String {
        let list: Vec<String> = points.iter().map(|(x, y)| format!("[{x},{y}]")).collect();
        format!(r#"{{"tipo":"piso","pontos":[{}]{more}}}"#, list.join(","))
    }

    /// O nível tem a forma do polígono: o canto da caixa dele, fora do triângulo, é o térreo, no desenho e no clique. A face
    /// segue a borda inclinada, e não há face onde a caixa acabava.
    #[test]
    fn a_level_has_the_shape_of_its_polygon() {
        let triangle = polygon_text(&[(400, 200), (1200, 200), (400, 1000)], r#","altura":150"#);
        let s = from_map(&floors(&triangle), &[]);
        for (at, want) in [((500, 300), 150.0), ((1100, 900), 0.0), ((700, 600), 150.0)] {
            assert!((drawn_at(&s, at.0, at.1) - want).abs() < 0.1, "{at:?}");
        }
        let ray = crate::camera::Ray {
            origin: crate::math::Vec3::new(11.0, 20.0, 9.0),
            dir: crate::math::Vec3::new(0.0, -1.0, 0.0),
        };
        let hit = crate::pick::pick(&s, &ray, facing_south(&ray));
        assert!(
            matches!(hit, Some(crate::pick::Hit::Floor { y, .. }) if y == 0.0),
            "{hit:?}"
        );
        let face = |x: f32, z: f32| {
            s.sides
                .iter()
                .find(|w| dist_to_segment((x, z), w.a, w.b) < 0.01)
                .map(|w| (w.base, w.base + w.height))
        };
        assert_eq!(face(8.0, 6.0), Some((0.0, 1.5)), "a borda inclinada");
        assert_eq!(face(4.0, 5.0), Some((0.0, 1.5)), "a borda reta");
        assert_eq!(face(12.0, 9.0), None, "o lado da caixa");
        assert_eq!(face(8.0, 10.0), None, "o outro lado da caixa");
    }

    /// As regiões do desenho pelo polígono cobrem o mapa inteiro, sem uma sobre a outra, e as faces não se repetem.
    #[test]
    fn the_pieces_cover_the_map_once() {
        let map = floors(
            &[
                // encosta no seguinte, numa borda inclinada
                polygon_text(&[(1500, 100), (1900, 300), (1700, 900)], r#","altura":200"#),
                polygon_text(
                    &[
                        (300, 200),
                        (1500, 100),
                        (1700, 900),
                        (900, 600),
                        (500, 1300),
                    ],
                    r#","altura":100"#,
                ),
                polygon_text(
                    &[(200, 900), (1000, 300), (1200, 1200)],
                    r#","altura":-100"#,
                ),
                floor_text(
                    (600, 400, 1000, 800),
                    r#","rampa":{"de":[650,450,100],"ate":[950,750,-100]}"#,
                ),
            ]
            .join(","),
        );
        let s = from_map(&map, &[]);
        let area: f32 = s
            .regions
            .iter()
            .map(|r| (r.x1 - r.x0 + (r.lean[1] - r.lean[0]) * 0.5) * (r.z1 - r.z0))
            .sum();
        assert!((area - 280.0).abs() < 0.01, "{area}");
        // e a malha é a das regiões: os triângulos dela somam o mesmo
        let (bytes, count) = crate::mesh::floor(&s);
        let v: Vec<f32> = bytes
            .0
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| f32::from_le_bytes(b))
            .collect();
        assert_eq!(v.len(), count as usize * 3);
        let drawn: f32 = v
            .as_chunks::<9>()
            .0
            .iter()
            .map(|t| ((t[3] - t[0]) * (t[8] - t[2]) - (t[6] - t[0]) * (t[5] - t[2])).abs() * 0.5)
            .sum();
        assert!((drawn - 280.0).abs() < 0.01, "{drawn}");
        for (i, w) in s.sides.iter().enumerate() {
            let middle = |w: &Wall| ((w.a.0 + w.b.0) * 0.5, (w.a.1 + w.b.1) * 0.5);
            let (x, z) = middle(w);
            let twice = s.sides[..i]
                .iter()
                .map(middle)
                .any(|(a, b)| (a - x).abs() + (b - z).abs() < 1e-3);
            assert!(!twice, "a face em ({x}, {z}) aparece duas vezes");
        }
    }

    /// A rampa mais curta que o piso dela: plana antes do começo e depois do fim, como no motor.
    #[test]
    fn a_ramp_shorter_than_its_floor_is_flat_past_its_ends() {
        let ramp = r#","rampa":{"de":[600,300,0],"ate":[1000,300,200]}"#;
        let s = from_map(&floors(&floor_text((400, 200, 1200, 400), ramp)), &[]);
        for (x, want) in [(500, 0.0), (700, 50.0), (900, 150.0), (1100, 200.0)] {
            assert!((drawn_at(&s, x, 300) - want).abs() < 0.1, "{x}");
        }
    }

    /// Os mapas prontos de pisos retos seguem no desenho de caixas, o de antes: os mesmos vértices.
    #[test]
    fn todays_maps_are_all_square() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../centelha-web/art/grid/mapas"
        );
        for e in std::fs::read_dir(dir).expect("a pasta") {
            let path = e.expect("arquivo").path();
            let map =
                Map::from_json(&std::fs::read_to_string(&path).expect("texto")).expect("mapa");
            // os de chão em polígonos: a rocha, a areia, o casco, a arquibancada e a torre
            let id = path.file_stem().expect("nome").to_string_lossy();
            let rough = [
                "arena",
                "caverna",
                "conves-de-um-navio",
                "desfiladeiro",
                "lago-gelado",
                "oasis-no-deserto",
                "passo-da-montanha",
                "praia-com-rochedos",
                "torre-em-ruinas",
            ]
            .contains(&&*id);
            assert_eq!(levels::all_square(&map), !rough, "{id}");
        }
        assert!(levels::all_square(&Map::from_json(MAP_JSON).expect("mapa")));
    }

    /// Um mapa no limite do motor, com bordas que se cruzam por toda parte, ainda abre, com as caixas.
    #[test]
    fn a_map_with_too_many_edges_keeps_the_boxes() {
        let one = |i: i32| {
            let y = i % 340 * 4;
            polygon_text(
                &[(0, y), (2000, 1396 - y), (2000, 1400 - y), (0, y + 4)],
                r#","altura":50"#,
            )
        };
        let map = floors(&(0..1000).map(one).collect::<Vec<_>>().join(","));
        assert!(levels::regions(&map).is_none());
        assert!(!from_map(&map, &[]).regions.is_empty());
    }

    proptest::proptest! {
        /// Com níveis de qualquer forma, e rampas em qualquer direção, a altura do desenho é a do chão do motor longe das bordas.
        #[test]
        fn the_drawn_polygons_are_the_engines(
            list in proptest::collection::vec(
                (
                    proptest::collection::vec((0..41_i32, 0..29_i32), 3..6),
                    -4..5_i32,
                    proptest::option::of(((0..41_i32, 0..29_i32), (0..41_i32, 0..29_i32), -4..5_i32)),
                ),
                1..5,
            ),
            spots in proptest::collection::vec((0..2000_i32, 0..1400_i32), 40),
        ) {
            let mut texts = Vec::new();
            for (points, z, ramp) in &list {
                let points: Vec<(i32, i32)> = points.iter().map(|&(x, y)| (x * 50, y * 50)).collect();
                let more = match ramp {
                    Some((a, b, z1)) if a != b => format!(
                        r#","rampa":{{"de":[{},{},{}],"ate":[{},{},{}]}}"#,
                        a.0 * 50, a.1 * 50, z * 50, b.0 * 50, b.1 * 50, z1 * 50
                    ),
                    _ => format!(r#","altura":{}"#, z * 50),
                };
                let text = polygon_text(&points, &more);
                // o que o motor recusa (borda que se cruza, polígono sem área) não entra
                let alone = format!(
                    r#"{{"version":4,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":1400,"regioes":[{text}],"muros":[],"beiras":[]}}"#
                );
                if Map::from_json(&alone).is_ok() {
                    texts.push((text, points));
                }
            }
            let map = floors(&texts.iter().map(|t| t.0.clone()).collect::<Vec<_>>().join(","));
            let (s, ground) = (from_map(&map, &[]), map.ground());
            for (x, y) in spots {
                let near = texts.iter().any(|(_, points)| {
                    (0..points.len()).any(|i| {
                        let end = |k: usize| {
                            let (a, b) = points[k % points.len()];
                            (a as f32, b as f32)
                        };
                        dist_to_segment((x as f32, y as f32), end(i), end(i + 1)) < 1.0
                    })
                });
                if near {
                    continue;
                }
                let (got, want) = (drawn_at(&s, x, y), ground.floor_at(p(x, y)) as f32);
                proptest::prop_assert!((got - want).abs() <= 1.1, "({x}, {y}): {got} e {want}");
            }
        }
    }

    proptest::proptest! {
        /// Fora das divisas, a altura do desenho é a do chão do motor, sejam quais forem os pisos, e a ordem deles.
        #[test]
        fn the_drawn_floor_is_the_engines(
            floors_of in proptest::collection::vec(
                (0..19_i32, 0..13_i32, 1..20_i32, 1..14_i32, proptest::option::of((-4..5_i32, -4..5_i32)), 0..3_u8),
                1..7,
            ),
            spots in proptest::collection::vec((0..20_i32, 0..14_i32), 20),
        ) {
            let list: Vec<String> = floors_of
                .iter()
                .map(|&(x, y, w, h, z, along)| {
                    let (x0, y0) = (x * 100, y * 100);
                    let (x1, y1) = (((x + w) * 100).min(2000), ((y + h) * 100).min(1400));
                    let more = match (z, along) {
                        (None, _) => String::new(),
                        (Some((a, _)), 0) => format!(r#","altura":{}"#, a * 75),
                        (Some((a, b)), 1) => format!(r#","rampa":{{"de":[{x0},{y0},{}],"ate":[{x1},{y0},{}]}}"#, a * 75, b * 75),
                        (Some((a, b)), _) => format!(r#","rampa":{{"de":[{x0},{y0},{}],"ate":[{x0},{y1},{}]}}"#, a * 75, b * 75),
                    };
                    floor_text((x0, y0, x1, y1), &more)
                })
                .collect();
            let map = floors(&list.join(","));
            let (s, ground) = (from_map(&map, &[]), map.ground());
            for (x, y) in spots {
                let (x, y) = (x * 100 + 50, y * 100 + 50);
                let (got, want) = (drawn_at(&s, x, y), ground.floor_at(p(x, y)) as f32);
                proptest::prop_assert!((got - want).abs() <= 1.1, "({x}, {y}): {got} e {want}");
            }
        }
    }
}
