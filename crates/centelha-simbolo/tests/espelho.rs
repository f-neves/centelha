//! Os seis desenhos e a passagem Espelho. `espelho.json` são quadros do rascunho em que o autor a escolheu: os cantos de cada
//! forma na ordem em que ele as desenha, com o brilho do losango (`h`) ou o quanto a fresta aparece (`z`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_simbolo::{Kind, Shape, frame, shapes, svg};
use serde_json::Value;

fn close(got: &Shape, want: &Value, why: &str) {
    let p: Vec<f64> = want["p"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    let mine: Vec<f64> = got.corners.iter().flat_map(|c| [c.0, c.1]).collect();
    assert!(
        mine.iter().zip(&p).all(|(a, b)| (a - b).abs() < 0.02),
        "{why}: {mine:?}, e era {p:?}"
    );
    let (kind, heat) = want
        .get("z")
        .map_or((Kind::Gem, &want["h"]), |z| (Kind::Light, z));
    assert_eq!(got.kind, kind, "{why}");
    let heat = heat.as_f64().unwrap();
    assert!(
        (got.heat - heat).abs() < 0.002,
        "{why}: {} e era {heat}",
        got.heat
    );
}

#[test]
fn the_passage_is_the_one_the_author_chose() {
    let all: Vec<Value> = serde_json::from_str(include_str!("espelho.json")).unwrap();
    assert_eq!(all.len(), 36);
    for f in all {
        let level = |k: &str| u8::try_from(f[k].as_u64().unwrap()).unwrap();
        let (from, to, t) = (level("de"), level("para"), f["t"].as_f64().unwrap());
        let got = shapes(from, to, t);
        let want = f["formas"].as_array().unwrap();
        let why = format!("de {from} para {to}, em {t}");
        assert_eq!(got.len(), want.len(), "{why}");
        for (g, w) in got.iter().zip(want) {
            close(g, w, &why);
        }
    }
}

/// O meio de cada losango, em graus a partir do alto e sentido horário; -1 no centro.
fn places(level: u8) -> Vec<i32> {
    let mut at: Vec<i32> = shapes(level, level, 1.0)
        .iter()
        .map(|s| {
            let sum = s
                .corners
                .iter()
                .fold((0.0, 0.0), |m, c| (m.0 + c.0 / 4.0, m.1 + c.1 / 4.0));
            let (x, y): (f64, f64) = (sum.0 - 512.0, 512.0 - sum.1);
            if x.hypot(y) < 1.0 {
                return -1;
            }
            assert!((x.hypot(y) - 250.0).abs() < 0.01);
            (x.atan2(y).to_degrees().round() as i32).rem_euclid(360)
        })
        .collect();
    at.sort_unstable();
    at
}

#[test]
fn each_level_has_its_drawing() {
    assert_eq!(places(1), [-1]);
    assert_eq!(places(2), [30, 330]);
    assert_eq!(places(3), [0, 60, 300]);
    assert_eq!(places(4), [0, 60, 180, 300]);
    assert_eq!(places(5), [0, 60, 120, 240, 300]);
    assert_eq!(places(6), [0, 60, 120, 180, 240, 300]);
    assert_eq!(places(0), places(6));
    assert_eq!(svg(0).matches("class=\"contorno\"").count(), 6);
    assert_eq!(svg(6).matches("contorno").count(), 0);
}

/// Os cantos, sem a ordem em que se desenham.
fn sorted(list: &[Shape]) -> Vec<[i64; 8]> {
    let round = |v: f64| (v * 10.0).round() as i64;
    let mut out: Vec<[i64; 8]> = list
        .iter()
        .filter(|s| s.kind != Kind::Light)
        .map(|s| {
            let mut c = s.corners.map(|(x, y)| (round(x), round(y)));
            c.sort_unstable();
            let [a, b, c, d] = c;
            [a.0, a.1, b.0, b.1, c.0, c.1, d.0, d.1]
        })
        .collect();
    out.sort_unstable();
    out
}

#[test]
fn the_passage_starts_and_ends_on_the_still_symbols() {
    for from in 0..=6 {
        for to in 0..=6 {
            assert_eq!(frame(from, to, 1.0), frame(to, to, 1.0));
            assert_eq!(frame(from, to, 0.0), frame(from, from, 1.0));
            // e chega a eles sem salto
            for (t, at) in [(1e-6, from), (1.0 - 1e-6, to)] {
                let (got, want) = (shapes(from, to, t), shapes(at, at, 1.0));
                assert_eq!(sorted(&got), sorted(&want), "de {from} para {to}, em {t}");
                assert!(got.iter().all(|s| s.kind == Kind::Outline || s.heat < 0.01));
            }
        }
    }
}

#[test]
fn a_level_beyond_the_sixth_is_the_sixth() {
    assert_eq!(svg(9), svg(6));
}
