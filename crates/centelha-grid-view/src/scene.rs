//! A cena fixa da página `grid/` (tarefa G003, fatia 1): um mapa de 30 × 20 m (a imagem de 3000 × 2000 px, 100 px
//! por metro), três níveis de chão (o térreo, uma plataforma a 1,5 m e outra a 3 m) com duas rampas, 200 trechos
//! de muro, 30 ou 60 peças em cartões, duas áreas, um caminho fantasma e a névoa.
//!
//! Tudo sai de um gerador com semente fixa: a mesma cena em toda abertura e em toda máquina. As posições ficam
//! em metros, em `f32`, porque aqui só se desenha; nada daqui é regra (o motor, nas fatias 2 e 3, recebe
//! centímetros inteiros).

use crate::math::{Vec3, clamp, cos, sin, sqrt};

/// O tamanho do mapa, em metros.
pub const MAP_W: f32 = 30.0;
pub const MAP_H: f32 = 20.0;
/// A largura da moldura do cartão, em metros.
pub const FRAME: f32 = 0.05;
/// A caixa onde a ilustração cabe inteira, em metros (largura, altura).
pub const ART_BOX: (f32, f32) = (1.2, 1.3);
/// O raio do anel no chão, em metros.
pub const RING: f32 = 0.55;
/// Quantos trechos de muro a cena tem.
pub const WALLS: usize = 200;
/// Onde fica a primeira peça (o começo do caminho e o vértice do leque), no meio de uma sala.
pub const FIRST: (f32, f32) = (11.4, 7.4);

/// Para onde o chão sobe numa rampa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    Flat,
    /// Sobe de `h0` em `x0` até `h1` em `x1`.
    AlongX,
    /// Sobe de `h0` em `z0` até `h1` em `z1`.
    AlongZ,
}

/// Um pedaço de chão retangular: plano numa altura, ou rampa.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub x0: f32,
    pub z0: f32,
    pub x1: f32,
    pub z1: f32,
    pub h0: f32,
    pub h1: f32,
    pub slope: Slope,
}

impl Region {
    const fn flat(x0: f32, z0: f32, x1: f32, z1: f32, h: f32) -> Self {
        Self {
            x0,
            z0,
            x1,
            z1,
            h0: h,
            h1: h,
            slope: Slope::Flat,
        }
    }

    pub fn contains(&self, x: f32, z: f32) -> bool {
        x >= self.x0 && x <= self.x1 && z >= self.z0 && z <= self.z1
    }

    /// A inclinação: quanto a altura sobe por metro em x e em z.
    pub fn gradient(&self) -> (f32, f32) {
        match self.slope {
            Slope::Flat => (0.0, 0.0),
            Slope::AlongX => ((self.h1 - self.h0) / (self.x1 - self.x0), 0.0),
            Slope::AlongZ => (0.0, (self.h1 - self.h0) / (self.z1 - self.z0)),
        }
    }

    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        let (sx, sz) = self.gradient();
        self.h0 + sx * (x - self.x0) + sz * (z - self.z0)
    }
}

/// Um trecho de muro: de `a` até `b` no chão (x, z), a partir da altura `base`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wall {
    pub a: (f32, f32),
    pub b: (f32, f32),
    pub base: f32,
    pub height: f32,
    pub thickness: f32,
}

/// O tamanho de uma ilustração, em pixels, e o nome da criatura.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Art {
    pub name: String,
    pub width: u32,
    pub height: u32,
}

/// O tamanho da ilustração dentro do cartão, em metros: a maior que cabe em [`ART_BOX`] com a proporção da
/// imagem. Nada é cortado (regra 9): a imagem inteira, sem esticar.
pub fn art_size(width: u32, height: u32) -> (f32, f32) {
    let (bw, bh) = ART_BOX;
    let (w, h) = (width.max(1) as f32, height.max(1) as f32);
    let k = (bw / w).min(bh / h);
    (w * k, h * k)
}

/// Uma peça: o pé no chão, para onde olha, a camada da ilustração e o tamanho do cartão (com a moldura).
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub pos: Vec3,
    /// Para onde a frente aponta, em radianos (0 é +x, sentido de +x para +z).
    pub facing: f32,
    pub layer: u32,
    pub width: f32,
    pub height: f32,
    pub name: String,
}

/// Uma área no chão.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AreaShape {
    /// Círculo de centro (x, z) e raio.
    Circle { x: f32, z: f32, r: f32 },
    /// Leque a partir de (x, z), na direção `dir` (radianos), com meia abertura `half` e comprimento `len`.
    Fan {
        x: f32,
        z: f32,
        dir: f32,
        half: f32,
        len: f32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub regions: Vec<Region>,
    pub walls: Vec<Wall>,
    /// As faces verticais das plataformas (desenhadas com os muros, sem clique).
    pub sides: Vec<Wall>,
    pub pieces: Vec<Piece>,
    pub areas: Vec<AreaShape>,
    /// O caminho fantasma, já na altura do chão.
    pub path: Vec<Vec3>,
    pub selected: Option<usize>,
    pub hovered: Option<usize>,
}

/// Um gerador simples e fixo (LCG de 32 bits): a mesma cena em toda máquina.
#[derive(Debug)]
struct Lcg(u32);

impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / 16_777_216.0
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
}

/// O térreo, as duas plataformas e as duas rampas.
pub fn regions() -> Vec<Region> {
    vec![
        Region::flat(0.0, 0.0, MAP_W, MAP_H, 0.0),
        Region::flat(18.0, 1.0, 29.0, 9.0, 1.5),
        Region::flat(24.0, 1.5, 28.5, 5.5, 3.0),
        Region {
            x0: 14.0,
            z0: 5.0,
            x1: 18.0,
            z1: 7.5,
            h0: 0.0,
            h1: 1.5,
            slope: Slope::AlongX,
        },
        Region {
            x0: 20.5,
            z0: 2.5,
            x1: 24.0,
            z1: 4.5,
            h0: 1.5,
            h1: 3.0,
            slope: Slope::AlongX,
        },
    ]
}

/// A altura do chão no ponto: a da região mais alta que o contém.
pub fn height_at(regions: &[Region], x: f32, z: f32) -> f32 {
    region_at(regions, x, z).map_or(0.0, |r| r.height_at(x, z))
}

/// A região mais alta no ponto.
pub fn region_at(regions: &[Region], x: f32, z: f32) -> Option<&Region> {
    regions
        .iter()
        .filter(|r| r.contains(x, z))
        .max_by(|a, b| a.height_at(x, z).total_cmp(&b.height_at(x, z)))
}

/// A distância do ponto (x, z) ao segmento de `a` a `b`, no chão.
pub fn dist_to_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dz * dz;
    let t = if len2 > 0.0 {
        clamp(((p.0 - a.0) * dx + (p.1 - a.1) * dz) / len2, 0.0, 1.0)
    } else {
        0.0
    };
    let (qx, qz) = (a.0 + dx * t - p.0, a.1 + dz * t - p.1);
    sqrt(qx * qx + qz * qz)
}

fn walls(regions: &[Region], rng: &mut Lcg) -> Vec<Wall> {
    let mut out = Vec::with_capacity(WALLS);
    let wall = |a: (f32, f32), b: (f32, f32), height: f32, out: &mut Vec<Wall>| {
        let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        out.push(Wall {
            a,
            b,
            base: height_at(regions, mid.0, mid.1),
            height,
            thickness: 0.2,
        });
    };
    // As salas: 18 salas de 3,6 m, cada lado em dois trechos com uma porta de 1 m no meio (144 trechos).
    let mut rooms = Vec::new();
    for x in [0.8, 5.2, 9.6] {
        for z in [0.8, 5.6, 10.4, 15.2] {
            rooms.push((x, z));
        }
    }
    for x in [15.2, 19.6, 24.0] {
        for z in [10.6, 15.6] {
            rooms.push((x, z));
        }
    }
    const SIDE: f32 = 3.6;
    const DOOR: f32 = 1.0;
    let half = (SIDE - DOOR) * 0.5;
    for (x, z) in rooms {
        let corners = [(x, z), (x + SIDE, z), (x + SIDE, z + SIDE), (x, z + SIDE)];
        for k in 0..4 {
            let (a, b) = (corners[k], corners[(k + 1) % 4]);
            let (ux, uz) = ((b.0 - a.0) / SIDE, (b.1 - a.1) / SIDE);
            wall(a, (a.0 + ux * half, a.1 + uz * half), 2.0, &mut out);
            wall((b.0 - ux * half, b.1 - uz * half), b, 2.0, &mut out);
        }
    }
    // As ruínas: o resto em trechos curtos e baixos, espalhados fora das salas.
    // Com limite de tentativas: a cena é fixa, e o teste confere que saem os 200.
    let mut tries = 0;
    while out.len() < WALLS && tries < 100_000 {
        tries += 1;
        let (x, z) = (rng.range(1.0, MAP_W - 1.0), rng.range(1.0, MAP_H - 1.0));
        let (len, ang) = (rng.range(0.8, 1.8), rng.range(0.0, core::f32::consts::PI));
        let b = (x + cos(ang) * len, z + sin(ang) * len);
        if b.0 < 0.5 || b.0 > MAP_W - 0.5 || b.1 < 0.5 || b.1 > MAP_H - 0.5 {
            continue;
        }
        let clear = dist_to_segment(FIRST, (x, z), b) > 1.6
            && out.iter().all(|w| {
                dist_to_segment((x, z), w.a, w.b) > 0.6 && dist_to_segment(b, w.a, w.b) > 0.6
            });
        if clear {
            wall((x, z), b, 1.1, &mut out);
        }
    }
    out
}

/// As faces verticais das duas plataformas.
fn sides(regions: &[Region]) -> Vec<Wall> {
    let mut out = Vec::new();
    for r in regions
        .iter()
        .filter(|r| r.slope == Slope::Flat && r.h0 > 0.0)
    {
        let under = height_at(
            &regions
                .iter()
                .copied()
                .filter(|o| o.h0 < r.h0 && o.slope == Slope::Flat)
                .collect::<Vec<_>>(),
            (r.x0 + r.x1) * 0.5,
            (r.z0 + r.z1) * 0.5,
        );
        let c = [(r.x0, r.z0), (r.x1, r.z0), (r.x1, r.z1), (r.x0, r.z1)];
        for k in 0..4 {
            out.push(Wall {
                a: c[k],
                b: c[(k + 1) % 4],
                base: under,
                height: r.h0 - under,
                thickness: 0.02,
            });
        }
    }
    out
}

fn piece(regions: &[Region], x: f32, z: f32, facing: f32, layer: u32, art: &Art) -> Piece {
    let (w, h) = art_size(art.width, art.height);
    Piece {
        pos: Vec3::new(x, height_at(regions, x, z), z),
        facing,
        layer,
        width: w + 2.0 * FRAME,
        height: h + 2.0 * FRAME,
        name: art.name.clone(),
    }
}

/// A cena fixa com `count` peças. As ilustrações se repetem se houver menos que peças; a camada de cada peça é
/// o índice da ilustração.
pub fn fixed(count: usize, arts: &[Art]) -> Scene {
    let regions = regions();
    let mut rng = Lcg(0x00C3_A7E1);
    let walls = walls(&regions, &mut rng);
    let sides = sides(&regions);
    let mut pieces: Vec<Piece> = Vec::with_capacity(count);
    let mut tries = 0;
    while pieces.len() < count && !arts.is_empty() && tries < 20_000 {
        tries += 1;
        let (x, z) = if pieces.is_empty() {
            FIRST
        } else {
            (rng.range(0.8, MAP_W - 0.8), rng.range(0.8, MAP_H - 0.8))
        };
        let facing = rng.range(0.0, core::f32::consts::TAU);
        // A primeira peça (a do caminho e do leque) fica sempre no meio da sala dela.
        let free = pieces.is_empty()
            || walls
                .iter()
                .all(|w| dist_to_segment((x, z), w.a, w.b) > 0.7)
                && pieces.iter().all(|p| {
                    let (dx, dz) = (p.pos.x - x, p.pos.z - z);
                    dx * dx + dz * dz > 1.3 * 1.3
                });
        if free {
            let i = pieces.len();
            let layer = i % arts.len();
            pieces.push(piece(&regions, x, z, facing, layer as u32, &arts[layer]));
        }
    }
    let path = path(
        &regions,
        &[
            FIRST,
            (13.6, 7.4),
            (14.2, 6.3),
            (17.9, 6.3),
            (20.0, 6.0),
            (21.5, 4.8),
        ],
    );
    Scene {
        regions,
        walls,
        sides,
        pieces,
        areas: vec![
            AreaShape::Circle {
                x: 6.6,
                z: 13.0,
                r: 2.6,
            },
            AreaShape::Fan {
                x: FIRST.0,
                z: FIRST.1,
                dir: -0.35,
                half: 0.52,
                len: 5.5,
            },
        ],
        path,
        selected: (count > 0).then_some(0),
        hovered: None,
    }
}

/// A cena do teste de imagem: um cartão só, grande, de frente para a câmera.
pub fn single_card(art: &Art) -> Scene {
    let regions = vec![Region::flat(0.0, 0.0, MAP_W, MAP_H, 0.0)];
    let card = piece(&regions, MAP_W * 0.5, MAP_H * 0.5, 0.0, 0, art);
    Scene {
        regions,
        walls: Vec::new(),
        sides: Vec::new(),
        pieces: vec![card],
        areas: Vec::new(),
        path: Vec::new(),
        selected: None,
        hovered: None,
    }
}

/// O caminho pelos pontos, cortado a cada 25 cm e posto na altura do chão.
pub fn path(regions: &[Region], points: &[(f32, f32)]) -> Vec<Vec3> {
    let mut out = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let len = sqrt((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2));
        let steps = ((len / 0.25) as usize).max(1);
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let (x, z) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            out.push(Vec3::new(x, height_at(regions, x, z), z));
        }
    }
    if let Some(&(x, z)) = points.last() {
        out.push(Vec3::new(x, height_at(regions, x, z), z));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arts(n: usize) -> Vec<Art> {
        (0..n)
            .map(|i| Art {
                name: format!("criatura {i}"),
                width: if i % 3 == 0 { 400 } else { 600 },
                height: if i % 3 == 1 { 600 } else { 400 },
            })
            .collect()
    }

    #[test]
    fn the_scene_has_what_the_task_asks() {
        for n in [30, 60] {
            let s = fixed(n, &arts(60));
            assert_eq!(s.pieces.len(), n);
            assert_eq!(s.walls.len(), WALLS);
            let levels: std::collections::BTreeSet<i32> = s
                .regions
                .iter()
                .filter(|r| r.slope == Slope::Flat)
                .map(|r| (r.h0 * 10.0) as i32)
                .collect();
            assert_eq!(levels.len(), 3, "três níveis de chão");
            assert_eq!(
                s.regions.iter().filter(|r| r.slope != Slope::Flat).count(),
                2
            );
            assert_eq!(s.areas.len(), 2);
            assert!(s.path.len() > 10);
        }
    }

    #[test]
    fn the_scene_is_the_same_every_time() {
        assert_eq!(fixed(60, &arts(60)), fixed(60, &arts(60)));
    }

    #[test]
    fn the_art_keeps_its_proportion() {
        for (w, h) in [(600, 400), (400, 600), (600, 600), (1, 1000)] {
            let (aw, ah) = art_size(w, h);
            let want = w as f32 / h as f32;
            assert!((aw / ah - want).abs() < 1e-4, "{w}x{h}: {aw}x{ah}");
            assert!(aw <= ART_BOX.0 + 1e-6 && ah <= ART_BOX.1 + 1e-6);
        }
    }

    #[test]
    fn pieces_stand_on_the_floor() {
        let s = fixed(60, &arts(60));
        for p in &s.pieces {
            assert!((p.pos.y - height_at(&s.regions, p.pos.x, p.pos.z)).abs() < 1e-5);
        }
        // O meio da rampa do térreo à plataforma fica a meia altura.
        assert!((height_at(&s.regions, 16.0, 6.0) - 0.75).abs() < 1e-5);
    }
}
