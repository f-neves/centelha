//! A importação UVTT (`.uvtt`, `.dd2vtt`, `.df2vtt`; pesquisa 14, §5.2; passo 6 da S4).
//!
//! Tudo no UVTT está em quadrados. O ponto em cm é `round((v - map_origin) × quadrado)`, com o tamanho do
//! quadrado em cm escolhido por quem importa (1,5 m por padrão). O mapa tem `map_size × quadrado`.
//!
//! - `line_of_sight`: cada polilinha vira trechos de muro que tapam, com espessura e altura padrão.
//! - `objects_line_of_sight`: trechos que barram e não tapam, baixos (como o Roll20 lê).
//! - `portals`: os dois primeiros pontos de `bounds` são o vão; `closed: true` é porta fechada e `false` é
//!   janela. O vão vira abertura do v4 de um destes jeitos, sempre com os vértices compartilhados:
//!   1. o vão fica sobre um trecho de muro (até 2 cm do eixo): o trecho se parte em três pelo `cut` do editor;
//!   2. o vão fica entre dois trechos (as pontas dele são pontas de muro, a até 2 cm): ele entra como trecho
//!      próprio, com as mesmas pontas dos vizinhos (é o que o Dungeondraft exporta);
//!   3. nenhum dos dois: o vão fica de fora e entra na lista `unmatched`, porque a geometria denunciaria a porta.
//!
//!   O UVTT não tem porta secreta; o campo `secret`, se algum exportador o puser, vira `secreta: true` (só na
//!   porta fechada, que é o que o motor aceita). O vão com uma ponta fora do mapa sai e conta em `outside`.
//! - Muros que saem do retângulo do mapa são cortados na borda; os que ficam todos fora saem (o Dungeondraft
//!   exporta os muros do nível inteiro, mesmo quando a imagem é um recorte).
//! - Luzes e `environment` ficam para depois (o motor ainda não tem luz).

use centelha_grid::Point;
use centelha_grid::map::{DoorState, Opener, OpeningKind, OpeningPart, Parts, WallPart};
use centelha_grid::path::Wall;
use serde::Deserialize;

use crate::cut::{CutError, cut};

/// O tamanho padrão do quadrado, em cm.
pub const SQUARE_CM: i32 = 150;

/// A espessura padrão dos muros importados, em cm.
pub const WALL_THICKNESS: i32 = 20;

/// A altura padrão dos muros (`line_of_sight`), de 0 a 300 cm.
pub const WALL_TOP: i32 = 300;

/// A altura dos objetos (`objects_line_of_sight`), de 0 a 100 cm.
pub const OBJECT_TOP: i32 = 100;

/// A distância máxima, em cm, entre a ponta do vão e o muro ou a ponta de muro que o recebe.
pub const SNAP_CM: i64 = 2;

#[derive(Debug, Clone, Copy, Deserialize)]
struct Xy {
    x: f64,
    y: f64,
}

#[derive(Debug, Deserialize)]
struct Resolution {
    map_origin: Xy,
    map_size: Xy,
    pixels_per_grid: f64,
}

#[derive(Debug, Deserialize)]
struct Portal {
    bounds: Vec<Xy>,
    #[serde(default)]
    closed: bool,
    #[serde(default)]
    secret: bool,
}

#[derive(Debug, Deserialize)]
struct File {
    resolution: Resolution,
    #[serde(default)]
    line_of_sight: Vec<Vec<Xy>>,
    #[serde(default)]
    objects_line_of_sight: Vec<Vec<Xy>>,
    #[serde(default)]
    portals: Vec<Portal>,
    #[serde(default)]
    image: Option<String>,
}

/// O que a importação deu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// O mapa, pronto para o `Map::from_parts`.
    pub parts: Parts,
    /// Pixels por quadrado da imagem (a escala dela: `pixels_per_grid` px por `square_cm` cm).
    pub pixels_per_grid: i32,
    /// A imagem, em base64, como veio.
    pub image: Option<String>,
    /// Os vãos que viraram abertura pelo corte de um trecho (jeito 1).
    pub cut: usize,
    /// Os vãos que entraram como trecho próprio entre dois muros (jeito 2).
    pub between: usize,
    /// Os vãos sem muro compatível (jeito 3): os dois pontos, em cm.
    pub unmatched: Vec<((i32, i32), (i32, i32))>,
    /// Os vãos que saíram por ter uma ponta fora do mapa.
    pub outside: usize,
    /// Os trechos que saíram por ficar fora do mapa, ou por ficar de comprimento zero.
    pub dropped: usize,
    /// Os trechos cortados na borda.
    pub clipped: usize,
}

/// Por que a importação falhou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UvttError {
    /// O JSON não é UVTT (a mensagem do leitor).
    Json(String),
    /// O mapa ficaria vazio ou grande demais (o motor aceita de 1 a 32.767 cm de lado).
    Size,
}

/// Corta o segmento `a-b` no retângulo `[0, w] × [0, h]` (Liang-Barsky). `None` se fica todo fora.
fn clip(a: (f64, f64), b: (f64, f64), w: f64, h: f64) -> Option<((f64, f64), (f64, f64))> {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [(-dx, a.0), (dx, w - a.0), (-dy, a.1), (dy, h - a.1)] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                t0 = t0.max(r);
            } else {
                t1 = t1.min(r);
            }
        }
    }
    (t0 <= t1).then_some((
        (a.0 + t0 * dx, a.1 + t0 * dy),
        (a.0 + t1 * dx, a.1 + t1 * dy),
    ))
}

fn round(v: f64) -> i32 {
    v.round() as i32
}

/// Importa o texto de um arquivo UVTT, com o quadrado de `square_cm` cm.
pub fn import(text: &str, square_cm: i32, name: &str) -> Result<Imported, UvttError> {
    let file: File = serde_json::from_str(text).map_err(|e| UvttError::Json(e.to_string()))?;
    let s = f64::from(square_cm);
    let o = file.resolution.map_origin;
    let width = round(file.resolution.map_size.x * s);
    let height = round(file.resolution.map_size.y * s);
    if !(1..=32_767).contains(&width) || !(1..=32_767).contains(&height) {
        return Err(UvttError::Size);
    }
    let cm = |p: Xy| ((p.x - o.x) * s, (p.y - o.y) * s);
    let mut parts = Parts {
        name: name.to_string(),
        source: "importado de UVTT".to_string(),
        license: "a do arquivo de origem".to_string(),
        width,
        height,
        regions: Vec::new(),
        walls: Vec::new(),
        edges: Vec::new(),
    };
    let (mut dropped, mut clipped) = (0, 0);
    for (lines, hides, top) in [
        (&file.line_of_sight, true, WALL_TOP),
        (&file.objects_line_of_sight, false, OBJECT_TOP),
    ] {
        for line in lines {
            for pair in line.windows(2) {
                let (a, b) = (cm(pair[0]), cm(pair[1]));
                let Some((ca, cb)) = clip(a, b, f64::from(width), f64::from(height)) else {
                    dropped += 1;
                    continue;
                };
                if ca != a || cb != b {
                    clipped += 1;
                }
                let (Ok(pa), Ok(pb)) = (
                    Point::new(round(ca.0), round(ca.1)),
                    Point::new(round(cb.0), round(cb.1)),
                ) else {
                    dropped += 1;
                    continue;
                };
                if pa == pb {
                    dropped += 1;
                    continue;
                }
                let wall = Wall::new(pa, pb, WALL_THICKNESS).and_then(|w| w.with_heights(0, top));
                match wall {
                    Ok(wall) => parts.walls.push(WallPart {
                        wall,
                        hides,
                        opening: None,
                    }),
                    Err(_) => dropped += 1,
                }
            }
        }
    }
    let mut imported = Imported {
        parts,
        pixels_per_grid: round(file.resolution.pixels_per_grid),
        image: file.image,
        cut: 0,
        between: 0,
        unmatched: Vec::new(),
        outside: 0,
        dropped,
        clipped,
    };
    for portal in &file.portals {
        let [a, b, ..] = portal.bounds.as_slice() else {
            continue;
        };
        let (a, b) = (cm(*a), cm(*b));
        let (pa, pb) = ((round(a.0), round(a.1)), (round(b.0), round(b.1)));
        let inside = |p: (i32, i32)| (0..=width).contains(&p.0) && (0..=height).contains(&p.1);
        if !inside(pa) || !inside(pb) {
            imported.outside += 1;
            continue;
        }
        let opening = if portal.closed {
            OpeningPart {
                kind: OpeningKind::Door,
                initial: DoorState::Closed,
                secret: portal.secret,
                opener: if portal.secret {
                    Opener::Master
                } else {
                    Opener::Everyone
                },
            }
        } else {
            OpeningPart {
                kind: OpeningKind::Window,
                initial: DoorState::Closed,
                secret: false,
                opener: Opener::Everyone,
            }
        };
        place(&mut imported, pa, pb, opening);
    }
    Ok(imported)
}

fn d2(p: (i32, i32), q: Point) -> i64 {
    let (dx, dy) = (i64::from(p.0 - q.x()), i64::from(p.1 - q.y()));
    dx * dx + dy * dy
}

/// A distância ao quadrado de `p` ao eixo do muro, se a projeção cai entre as pontas, como `num / den`.
fn to_axis(p: (i32, i32), w: &Wall) -> Option<(i128, i128)> {
    let (a, b) = (w.a(), w.b());
    let (dx, dy) = (i128::from(b.x() - a.x()), i128::from(b.y() - a.y()));
    let (px, py) = (i128::from(p.0 - a.x()), i128::from(p.1 - a.y()));
    let len2 = dx * dx + dy * dy;
    let t = px * dx + py * dy;
    if len2 == 0 || t < 0 || t > len2 {
        return None;
    }
    let c = dx * py - dy * px;
    Some((c * c, len2))
}

/// Põe o vão `a-b` no mapa pelo primeiro jeito que servir (veja o módulo).
fn place(imp: &mut Imported, a: (i32, i32), b: (i32, i32), opening: OpeningPart) {
    let snap2 = i128::from(SNAP_CM * SNAP_CM);
    // 1: um trecho comum que passa por baixo do vão inteiro
    let under = imp.parts.walls.iter().position(|w| {
        w.opening.is_none()
            && [a, b]
                .iter()
                .all(|&p| to_axis(p, &w.wall).is_some_and(|(n, d)| n <= snap2 * d))
    });
    if let Some(k) = under {
        match cut(&mut imp.parts, k, a, b, opening) {
            Ok(_) => {
                imp.cut += 1;
                return;
            }
            Err(CutError::TooShort | CutError::OffLattice(_)) => {}
            Err(_) => {
                imp.unmatched.push((a, b));
                return;
            }
        }
    }
    // 2: as pontas do vão são pontas de muro
    let vertex = |p: (i32, i32)| {
        imp.parts
            .walls
            .iter()
            .flat_map(|w| [w.wall.a(), w.wall.b()])
            .filter(|&q| d2(p, q) <= SNAP_CM * SNAP_CM)
            .min_by_key(|&q| d2(p, q))
    };
    if let (Some(pa), Some(pb)) = (vertex(a), vertex(b))
        && pa != pb
        && let Some(base) = imp.parts.walls.iter().find(|w| {
            w.opening.is_none() && [w.wall.a(), w.wall.b()].iter().any(|&q| q == pa || q == pb)
        })
        && let Some(wall) = crate::cut::piece(&base.wall, pa, pb)
    {
        let hides = base.hides;
        let total = imp
            .parts
            .walls
            .iter()
            .filter(|w| w.opening.is_some())
            .count();
        if total < centelha_grid::map::MAX_OPENINGS {
            imp.parts.walls.push(WallPart {
                wall,
                hides,
                opening: Some(opening),
            });
            imp.between += 1;
            return;
        }
    }
    imp.unmatched.push((a, b));
}

#[cfg(test)]
mod tests {
    use centelha_grid::map::Map;

    use super::*;

    const SALA: &str = include_str!("../../../tools/sonda-grid/mapas/sala-portas.uvtt");
    const CORREDOR: &str = include_str!("../../../tools/sonda-grid/mapas/corredor.uvtt");

    /// Sem fresta (medida 7): cada abertura encosta, nas duas pontas, numa ponta de muro comum (o mesmo
    /// ponto, não um vizinho).
    fn no_gap(parts: &Parts) -> Result<(), String> {
        for (i, w) in parts.walls.iter().enumerate() {
            if w.opening.is_none() {
                continue;
            }
            for end in [w.wall.a(), w.wall.b()] {
                let touches = parts
                    .walls
                    .iter()
                    .any(|v| v.opening.is_none() && (v.wall.a() == end || v.wall.b() == end));
                if !touches {
                    return Err(format!("abertura {i}: a ponta {end:?} não encosta em muro"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn the_room_portals_are_between_walls() {
        let imp = import(SALA, SQUARE_CM, "Sala com portas");
        let Ok(imp) = imp else {
            panic!("{imp:?}");
        };
        assert_eq!((imp.cut, imp.between, imp.unmatched.len()), (0, 3, 0));
        assert_eq!((imp.parts.width, imp.parts.height), (1500, 1200));
        assert_eq!(no_gap(&imp.parts), Ok(()));
        let kinds: Vec<_> = imp
            .parts
            .walls
            .iter()
            .filter_map(|w| w.opening.map(|o| (o.kind, o.initial)))
            .collect();
        assert_eq!(
            kinds,
            vec![
                (OpeningKind::Door, DoorState::Closed),
                (OpeningKind::Door, DoorState::Closed),
                (OpeningKind::Window, DoorState::Closed)
            ]
        );
        assert!(Map::from_parts(imp.parts).is_ok());
    }

    #[test]
    fn the_corridor_cuts_the_wall_clips_the_edge_and_reports_the_lost_door() {
        let imp = import(CORREDOR, SQUARE_CM, "Corredor");
        let Ok(imp) = imp else {
            panic!("{imp:?}");
        };
        // a origem é (2, 1): o muro de (2, 3) a (12, 3) vai de (0, 300) a (1500, 300)
        assert_eq!(
            imp.parts.walls[0].wall.a(),
            Point::new(0, 300).unwrap_or(imp.parts.walls[0].wall.b())
        );
        assert_eq!((imp.cut, imp.between), (2, 0));
        assert_eq!(imp.unmatched, vec![((375, 600), (525, 600))]);
        assert_eq!(imp.clipped, 1);
        assert_eq!(imp.dropped, 1);
        assert_eq!(no_gap(&imp.parts), Ok(()));
        // a secreta do arquivo (campo `secret`) e o objeto baixo que não tapa
        assert!(
            imp.parts
                .walls
                .iter()
                .any(|w| w.opening.is_some_and(|o| o.secret))
        );
        assert!(
            imp.parts
                .walls
                .iter()
                .any(|w| !w.hides && w.opening.is_none())
        );
        let map = Map::from_parts(imp.parts.clone());
        assert!(map.is_ok(), "{map:?}");
    }

    /// Os três UVTT de terceiros (CC BY-SA 4.0, fora do git): só quando `G004_UVTT` aponta o diretório.
    #[test]
    fn uvtt_terceiros() {
        let Ok(dir) = std::env::var("G004_UVTT") else {
            return;
        };
        for name in [
            "Blue_Tower_-_Base.dd2vtt",
            "demo.dd2vtt",
            "the-litch-and-his-tomb.dd2vtt",
        ] {
            let text = std::fs::read_to_string(std::path::Path::new(&dir).join(name));
            let Ok(text) = text else {
                panic!("{name}: {text:?}");
            };
            let t = std::time::Instant::now();
            let imp = import(&text, SQUARE_CM, name);
            let Ok(imp) = imp else {
                panic!("{name}: {imp:?}");
            };
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            let walls = imp.parts.walls.len();
            let gap = no_gap(&imp.parts);
            let map = Map::from_parts(imp.parts.clone());
            println!(
                "{name}: {} × {} cm, {walls} trechos ({} cortados na borda, {} fora), vãos: {} cortados, {} entre \
                 muros, {} fora do mapa, {} sem muro {:?}; sem fresta: {gap:?}; motor: {}; {ms:.1} ms",
                imp.parts.width,
                imp.parts.height,
                imp.clipped,
                imp.dropped,
                imp.cut,
                imp.between,
                imp.outside,
                imp.unmatched.len(),
                imp.unmatched,
                match &map {
                    Ok(_) => "lê".to_string(),
                    Err(e) => format!("{e:?}"),
                },
            );
            assert_eq!(gap, Ok(()), "{name}");
            assert!(map.is_ok(), "{name}");
        }
    }
}
