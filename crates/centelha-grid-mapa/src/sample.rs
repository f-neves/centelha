//! Os mapas sintéticos da medida 3 da S4: 60 × 40 m, uma grade de salas de 3 m com paredes partidas em
//! trechos, regiões de piso e terreno difícil sorteadas, e portas cortadas pelo mesmo `cut` do editor.

use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{
    DoorState, Opener, OpeningKind, OpeningPart, Parts, RegionKind, RegionPart, WallPart,
};
use centelha_grid::path::Wall;

use crate::cut::cut;

/// Um sorteio simples e igual em toda máquina (xorshift64).
#[derive(Debug, Clone)]
pub struct Rand(u64);

impl Rand {
    /// Começa da semente (zero vira um número fixo).
    pub fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    /// Um número de 0 a `n - 1`.
    pub fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n.max(1)
    }

    /// Um inteiro de `lo` a `hi`.
    pub fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.below(u64::try_from(hi - lo + 1).unwrap_or(1)) as i32
    }
}

fn pt(x: i32, y: i32) -> Option<Point> {
    Point::new(x, y).ok()
}

/// O mapa sintético: largura e altura em cm, a meta de trechos de muro (com as aberturas) e de aberturas, e o
/// número de regiões.
pub fn grid_map(
    width: i32,
    height: i32,
    walls: usize,
    openings: usize,
    regions: usize,
    seed: u64,
) -> Parts {
    let mut rand = Rand::new(seed);
    let cell = 300;
    let (cols, rows) = (width / cell - 1, height / cell - 1);
    // os trechos das paredes: cada lado de sala é um trecho, partido em `split` pedaços iguais
    let base = walls.saturating_sub(2 * openings);
    let sides = usize::try_from(cols * (rows + 1) + rows * (cols + 1)).unwrap_or(1);
    let split = base.div_ceil(sides).max(1);
    let mut segs: Vec<(Point, Point)> = Vec::new();
    let mut side = |a: (i32, i32), b: (i32, i32)| {
        let n = i32::try_from(split).unwrap_or(1);
        for k in 0..n {
            let p = (a.0 + (b.0 - a.0) * k / n, a.1 + (b.1 - a.1) * k / n);
            let q = (
                a.0 + (b.0 - a.0) * (k + 1) / n,
                a.1 + (b.1 - a.1) * (k + 1) / n,
            );
            if let (Some(p), Some(q)) = (pt(p.0, p.1), pt(q.0, q.1)) {
                segs.push((p, q));
            }
        }
    };
    let o = cell / 2;
    for r in 0..=rows {
        for c in 0..cols {
            side(
                (o + c * cell, o + r * cell),
                (o + (c + 1) * cell, o + r * cell),
            );
        }
    }
    for c in 0..=cols {
        for r in 0..rows {
            side(
                (o + c * cell, o + r * cell),
                (o + c * cell, o + (r + 1) * cell),
            );
        }
    }
    // tira trechos sorteados até a meta
    while segs.len() > base {
        let k = rand.below(segs.len() as u64) as usize;
        segs.swap_remove(k);
    }
    let mut parts = Parts {
        name: "Sintético".into(),
        source: "Centelha (sonda S4)".into(),
        license: "CC0".into(),
        width,
        height,
        regions: Vec::new(),
        walls: segs
            .iter()
            .filter_map(|&(a, b)| {
                Some(WallPart {
                    wall: Wall::new(a, b, 20).ok()?,
                    hides: true,
                    opening: None,
                })
            })
            .collect(),
        edges: Vec::new(),
    };
    // as aberturas: um vão de 100 a 200 cm no meio de um trecho comum sorteado, de cada tipo
    let mut made = 0;
    let mut tries = 0;
    while made < openings && tries < 100 * openings {
        tries += 1;
        let k = rand.below(parts.walls.len() as u64) as usize;
        let w = parts.walls[k];
        if w.opening.is_some() {
            continue;
        }
        let (a, b) = (w.wall.a(), w.wall.b());
        let len = (b.x() - a.x()).abs() + (b.y() - a.y()).abs();
        let gap = rand.range(100, 200).min(len - 20);
        if gap < 20 {
            continue;
        }
        let start = (len - gap) / 2;
        let at = |t: i32| {
            (
                a.x() + (b.x() - a.x()).signum() * t,
                a.y() + (b.y() - a.y()).signum() * t,
            )
        };
        let opening = match made % 4 {
            0 => OpeningPart {
                kind: OpeningKind::Door,
                initial: DoorState::Closed,
                secret: true,
                opener: Opener::Master,
            },
            1 => OpeningPart {
                kind: OpeningKind::Window,
                initial: DoorState::Closed,
                secret: false,
                opener: Opener::Everyone,
            },
            _ => OpeningPart {
                kind: OpeningKind::Door,
                initial: if made % 3 == 0 {
                    DoorState::Open
                } else {
                    DoorState::Closed
                },
                secret: false,
                opener: Opener::Everyone,
            },
        };
        if cut(&mut parts, k, at(start), at(start + gap), opening).is_ok() {
            made += 1;
        }
    }
    // as regiões: polígonos de 4 a 8 vértices em volta de um centro, metade piso (alguns com altura) e metade
    // terreno difícil, que se sobrepõem
    for k in 0..regions {
        let (cx, cy) = (rand.range(400, width - 400), rand.range(400, height - 400));
        let n = rand.range(4, 8);
        let points: Vec<Point> = (0..n)
            .filter_map(|j| {
                // um polígono estrelado em volta do centro, com o ângulo em oitavos de volta (sem ponto flutuante)
                let r = rand.range(150, 380);
                let (dx, dy) = octant(j * 8 / n);
                pt(cx + dx * r / 100, cy + dy * r / 100)
            })
            .collect();
        let floor = k % 2 == 0;
        parts.regions.push(RegionPart {
            kind: if floor {
                RegionKind::Floor
            } else {
                RegionKind::Difficult
            },
            points,
            slope: (floor && k % 4 == 0).then_some(Slope::Flat(rand.range(10, 120))),
        });
    }
    parts
}

/// As oito direções, em centésimos.
const OCTANTS: [(i32, i32); 8] = [
    (100, 0),
    (71, 71),
    (0, 100),
    (-71, 71),
    (-100, 0),
    (-71, -71),
    (0, -100),
    (71, -71),
];

/// A direção do oitavo de volta `k`, em centésimos.
pub fn octant(k: i32) -> (i32, i32) {
    OCTANTS[k.rem_euclid(8) as usize]
}
