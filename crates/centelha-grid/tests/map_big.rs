//! A leitura de um mapa grande (aceitação de custo): 50.000 muros curtos e 200 portas secretas, cada uma entre
//! dois pedaços que tapam, num texto de cerca de 3 MB gerado aqui. A leitura passa, as 200 secretas chegam, e o
//! tempo da leitura e da montagem por partes sai no `--nocapture` (o relatório mede em release).

use std::fmt::Write as _;
use std::time::Instant;

use centelha_grid::map::{MAX_BYTES, Map};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

/// Muros comuns que não tapam, de 1 m, com 50 cm de folga entre eles, em linhas de 60 cm; a cada tanto, no lugar
/// de três muros, a parede que tapa com a porta secreta no meio (esquerda, porta, direita, encostados).
fn big_map(walls: usize, secrets: usize) -> String {
    let mut list = String::new();
    let (mut count, mut placed) = (0_usize, 0_usize);
    let every = walls / secrets;
    let (mut x, mut y) = (100_i32, 100_i32);
    let mut next = |len: i32| {
        if x + len > 32_000 {
            x = 100;
            y += 60;
        }
        let at = (x, y);
        x += len + 50;
        at
    };
    while count < walls {
        if placed < secrets && count % every == 0 && walls - count >= 3 {
            let (x0, y0) = next(300);
            let _ = write!(
                list,
                r#"{{"de":[{x0},{y0}],"ate":[{},{y0}],"espessura":10,"tapa":true}},{{"de":[{},{y0}],"ate":[{},{y0}],"espessura":10,"tipo":"porta","estado":"fechada","secreta":true,"quem_abre":"mestre"}},{{"de":[{},{y0}],"ate":[{},{y0}],"espessura":10,"tapa":true}},"#,
                x0 + 100,
                x0 + 100,
                x0 + 200,
                x0 + 200,
                x0 + 300
            );
            count += 3;
            placed += 1;
        } else {
            let (x0, y0) = next(100);
            let _ = write!(
                list,
                r#"{{"de":[{x0},{y0}],"ate":[{},{y0}],"espessura":10,"tapa":false}},"#,
                x0 + 100
            );
            count += 1;
        }
    }
    list.pop();
    format!(
        r#"{{"version":4,"nome":"grande","fonte":"Centelha","licenca":"x","largura":32767,"altura":32767,"regioes":[],"muros":[{list}],"beiras":[]}}"#
    )
}

#[test]
fn a_big_map_with_200_secret_doors_reads() {
    let text = big_map(50_000, 200);
    assert!(
        text.len() > 2_500_000 && text.len() <= MAX_BYTES,
        "{}",
        text.len()
    );
    let t = Instant::now();
    let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")));
    let read = t.elapsed();
    assert_eq!(m.walls().len(), 50_000);
    assert_eq!(m.openings().iter().filter(|o| o.secret()).count(), 200);
    let parts = m.parts();
    let t = Instant::now();
    let again = Map::from_parts(parts).unwrap_or_else(|e| bad(&format!("devia montar: {e}")));
    let built = t.elapsed();
    assert_eq!(again, m);
    eprintln!(
        "mapa grande: {} bytes, from_json {:.1} ms, from_parts {:.1} ms",
        text.len(),
        read.as_secs_f64() * 1000.0,
        built.as_secs_f64() * 1000.0
    );
}
