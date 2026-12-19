//! A medida 3 da S4 no nativo: compilar os dois mapas sintéticos de 60 × 40 m e os tempos do motor. Fica de
//! fora da rodada comum (`--ignored`); grava os arquivos em `G004_OUT`, se a variável existir, para o gzip.

use std::time::Instant;

use centelha_grid::map::{DoorState, Map};
use centelha_grid_mapa::{codec, compile, sample};

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

#[allow(clippy::panic)]
fn measure(label: &str, walls: usize, openings: usize) {
    let parts = sample::grid_map(6000, 4000, walls, openings, 40, 7);
    let n_walls = parts.walls.len();
    let n_open = parts.walls.iter().filter(|w| w.opening.is_some()).count();
    let t = Instant::now();
    let map = match Map::from_parts(parts) {
        Ok(m) => m,
        Err(e) => panic!("{label}: o motor recusou: {e:?}"),
    };
    let t_parts = ms(t);
    let json = map.to_json();
    let t = Instant::now();
    let again = Map::from_json(&json);
    let t_read = ms(t);
    assert_eq!(again.as_ref().ok(), Some(&map), "ida e volta");
    let states: Vec<(usize, DoorState)> = map
        .openings()
        .iter()
        .map(|o| (o.wall(), DoorState::Open))
        .collect();
    let t = Instant::now();
    let pw = map.path_walls_with(&states);
    let t_path = ms(t);
    let t = Instant::now();
    let _sight = map.sight_with(&states);
    let t_sight = ms(t);
    let t = Instant::now();
    let players = map.for_players();
    let t_players = ms(t);
    let t = Instant::now();
    let master = compile::compile(&map);
    let t_compile = ms(t);
    let t = Instant::now();
    let player_c = compile::compile(&players);
    let t_compile_p = ms(t);
    let bin = codec::encode(&master);
    let cjson = codec::to_json(&master);
    let tris: usize = master.classes.iter().map(|c| c.triangles.len() / 3).sum();
    println!(
        "{label}: {n_walls} trechos, {n_open} aberturas, {} regiões | mapa.json {} B | from_parts {t_parts:.1} ms, \
         from_json {t_read:.1} ms, path_walls_with {t_path:.2} ms ({} barram), sight_with {t_sight:.1} ms, \
         for_players {t_players:.2} ms | compilar Mestre {t_compile:.0} ms, jogadores {t_compile_p:.0} ms | \
         {tris} triângulos | compilado bin {} B, json {} B | hash {:016x}",
        map.regions().len(),
        json.len(),
        pw.len(),
        bin.len(),
        cjson.len(),
        codec::hash(&master),
    );
    assert_eq!(codec::decode(&bin).as_ref(), Ok(&master));
    if let Ok(dir) = std::env::var("G004_OUT") {
        let dir = std::path::Path::new(&dir);
        let _ = std::fs::write(dir.join(format!("{label}.mapa.json")), &json);
        let _ = std::fs::write(dir.join(format!("{label}.compilado.bin")), &bin);
        let _ = std::fs::write(dir.join(format!("{label}.compilado.json")), &cjson);
        let _ = std::fs::write(
            dir.join(format!("{label}.jogadores.compilado.bin")),
            codec::encode(&player_c),
        );
    }
}

#[test]
#[ignore = "medida da S4, roda com --ignored --nocapture"]
fn measure_3() {
    measure("m500", 500, 0);
    measure("m1000", 1000, 200);
}

/// As medidas 2 e 6 no nativo, as mesmas do botão Medir da página: o pincel e os hashes (os do navegador têm de
/// sair iguais). `cargo test --release -p centelha-grid-mapa --test medidas -- --ignored nativo --nocapture`.
#[test]
#[ignore = "medida, roda à mão"]
fn nativo() {
    let t0 = Instant::now();
    let clock = move || t0.elapsed().as_secs_f64() * 1000.0;
    let out = serde_json::json!({
        "pincel": centelha_grid_mapa::bench::brush(&clock, 20),
        "mapas": centelha_grid_mapa::bench::maps(&clock),
        "hashes": centelha_grid_mapa::bench::hashes(),
    });
    println!("{out:#}");
}
