//! As medidas da S4 que rodam igual no nativo e no navegador (2, 3 e 6), com o relógio de quem chama
//! (`Instant` no nativo, `performance.now()` no navegador). A medida 1 (a imagem) só existe no navegador.

use centelha_grid::map::{DoorState, Map};
use serde_json::{Value, json};

use crate::brush::stroke_regions;
use crate::{codec, compile, sample};

/// A sala de teste do motor (a mesma da página `grid/`).
pub const SALA: &str = include_str!("../../centelha-grid/maps/sala-de-teste/mapa.json");

/// O raio do pincel da medida, em cm.
const BRUSH_R: i32 = 30;

/// O traço em zigue-zague que pinta um quadrado de `side` cm: linhas a cada 40 cm, um ponto a cada 20 cm.
pub fn zigzag(side: i32) -> Vec<(i32, i32)> {
    let mut pts = Vec::new();
    let mut y = 100;
    let mut left = true;
    while y <= 100 + side {
        let xs: Vec<i32> = (0..=side / 20).map(|k| 100 + k * 20).collect();
        if left {
            pts.extend(xs.iter().map(|&x| (x, y)));
        } else {
            pts.extend(xs.iter().rev().map(|&x| (x, y)));
        }
        left = !left;
        y += 40;
    }
    pts
}

fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| {
        let k = ((v.len() as f64 - 1.0) * q).round() as usize;
        v.get(k).copied().unwrap_or(0.0)
    };
    json!({ "n": v.len(), "p50": at(0.5), "p95": at(0.95), "max": at(1.0) })
}

/// Medida 2: do soltar ao polígono, `runs` vezes, para a região de 2 × 2 m e a de 20 × 20 m.
pub fn brush(clock: &dyn Fn() -> f64, runs: usize) -> Value {
    let mut out = serde_json::Map::new();
    for (label, side) in [("2x2m", 200), ("20x20m", 2000)] {
        let pts = zigzag(side);
        let mut times = Vec::with_capacity(runs);
        let mut vertices = 0;
        for _ in 0..runs {
            let t = clock();
            let regions = stroke_regions(&pts, BRUSH_R);
            times.push(clock() - t);
            vertices = regions.iter().map(Vec::len).sum();
        }
        out.insert(
            label.into(),
            json!({ "ms": stats(times), "pontos_do_traco": pts.len(), "vertices": vertices }),
        );
    }
    Value::Object(out)
}

/// Medida 3: os dois mapas sintéticos, com os tempos do motor e da compilação e os tamanhos.
pub fn maps(clock: &dyn Fn() -> f64) -> Value {
    let mut out = serde_json::Map::new();
    for (label, walls, openings) in [("m500", 500, 0), ("m1000", 1000, 200)] {
        let parts = sample::grid_map(6000, 4000, walls, openings, 40, 7);
        let Ok(map) = Map::from_parts(parts) else {
            out.insert(label.into(), json!("o motor recusou"));
            continue;
        };
        let text = map.to_json();
        let t = clock();
        let read = Map::from_json(&text);
        let from_json = clock() - t;
        let states: Vec<(usize, DoorState)> = map
            .openings()
            .iter()
            .map(|o| (o.wall(), DoorState::Open))
            .collect();
        let t = clock();
        let barring = map.path_walls_with(&states).len();
        let path = clock() - t;
        let t = clock();
        let _sight = map.sight_with(&states);
        let sight = clock() - t;
        let t = clock();
        let players = map.for_players();
        let for_players = clock() - t;
        let t = clock();
        let master = compile::compile(&map);
        let compile_master = clock() - t;
        let t = clock();
        let player_c = compile::compile(&players);
        let compile_players = clock() - t;
        let bin = codec::encode(&master);
        out.insert(
            label.into(),
            json!({
                "trechos": map.walls().len(),
                "aberturas": map.openings().len(),
                "regioes": map.regions().len(),
                "mapa_json_b": text.len(),
                "le_igual": read.as_ref().ok() == Some(&map),
                "from_json_ms": from_json,
                "path_walls_with_ms": path,
                "barram": barring,
                "sight_with_ms": sight,
                "for_players_ms": for_players,
                "compilar_mestre_ms": compile_master,
                "compilar_jogadores_ms": compile_players,
                "triangulos": master.classes.iter().map(|c| c.triangles.len() / 3).sum::<usize>(),
                "compilado_bin_b": bin.len(),
                "compilado_json_b": codec::to_json(&master).len(),
                "hash_mestre": format!("{:016x}", codec::hash(&master)),
                "hash_jogadores": format!("{:016x}", codec::hash(&player_c)),
            }),
        );
    }
    Value::Object(out)
}

/// Medida 6: os hashes XXH64 dos compilados (sala de teste e os dois sintéticos, Mestre e jogadores).
pub fn hashes() -> Value {
    let mut out = serde_json::Map::new();
    if let Ok(sala) = Map::from_json(SALA) {
        out.insert(
            "sala".into(),
            json!(format!("{:016x}", codec::hash(&compile::compile(&sala)))),
        );
        out.insert(
            "sala_jogadores".into(),
            json!(format!(
                "{:016x}",
                codec::hash(&compile::compile(&sala.for_players()))
            )),
        );
    }
    for (label, walls, openings) in [("m500", 500, 0), ("m1000", 1000, 200)] {
        if let Ok(map) = Map::from_parts(sample::grid_map(6000, 4000, walls, openings, 40, 7)) {
            out.insert(
                label.into(),
                json!(format!("{:016x}", codec::hash(&compile::compile(&map)))),
            );
        }
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zigzag_paints_one_region_of_the_side() {
        let r = stroke_regions(&zigzag(200), BRUSH_R);
        assert_eq!(r.len(), 1);
        let xs: Vec<i32> = r[0].iter().map(|p| p.0).collect();
        let (lo, hi) = (xs.iter().min().copied(), xs.iter().max().copied());
        assert_eq!((lo, hi), (Some(100 - BRUSH_R), Some(300 + BRUSH_R)));
    }
}
