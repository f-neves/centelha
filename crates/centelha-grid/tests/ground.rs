//! CB10 (fatia 5a): a altura do chão, o degrau e a descida escalados pela altura do corpo (R63, R70, R73), a
//! rampa, o caminho conferido nas divisas, o Tick que para na beira, e o `mapa.json` versão 2.

use std::collections::BTreeMap;

use centelha_grid::ground::{
    ClimbRefusal, Ground, GroundLevel, Slope, Support, step_down_cm, step_up_cm,
};
use centelha_grid::map::{Map, MapError};
use centelha_grid::tick::{Body, Field, Order, resolve_tick};
use centelha_grid::{GridError, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn rect(x0: i32, y0: i32, x1: i32, y1: i32) -> Vec<Point> {
    vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)]
}

fn flat(poly: Vec<Point>, z: i32) -> GroundLevel {
    GroundLevel::new(poly, Slope::Flat(z))
}

/// Uma rampa ao longo de x, de `x0` (altura `z0`) a `x1` (altura `z1`), de y 0 a 200.
fn ramp_x(x0: i32, x1: i32, z0: i32, z1: i32) -> GroundLevel {
    GroundLevel::new(
        rect(x0, 0, x1, 200),
        Slope::Ramp {
            from: p(x0, 100),
            z_from: z0,
            to: p(x1, 100),
            z_to: z1,
        },
    )
}

#[test]
fn the_body_numbers_scale_with_height() {
    // a referência (R70): 50 cm de degrau e 2 m de descida (R73, A4)
    assert_eq!((step_up_cm(170), step_down_cm(170)), (50, 200));
    // a tabela da CB13 por Tamanho, arredondada para baixo
    for (h, up, down) in [
        (5, 1, 5),
        (30, 8, 35),
        (105, 30, 123),
        (300, 88, 352),
        (600, 176, 705),
        (1000, 294, 1176),
        (1500, 441, 1764),
    ] {
        assert_eq!((step_up_cm(h), step_down_cm(h)), (up, down), "altura {h}");
    }
    // piso de 1 cm, também para altura 0 ou negativa
    for h in [-5, 0, 1, 3] {
        assert!(step_up_cm(h) >= 1 && step_down_cm(h) >= 1);
    }
    assert_eq!(
        i64::from(step_up_cm(i32::MAX)),
        50 * i64::from(i32::MAX) / 170
    );
}

#[test]
fn the_floor_height_comes_from_the_last_level_that_holds_the_point() {
    let g = Ground::new(vec![
        flat(rect(0, 0, 400, 400), 100),
        flat(rect(200, 200, 600, 600), -50),
    ]);
    assert_eq!(g.floor_at(p(100, 100)), 100);
    assert_eq!(g.floor_at(p(300, 300)), -50, "o último vale");
    assert_eq!(g.floor_at(p(500, 500)), -50);
    assert_eq!(g.floor_at(p(700, 700)), 0, "fora de tudo, 0");
    // a borda pertence ao nível (P2): na borda do segundo, vale o segundo
    assert_eq!(g.floor_at(p(200, 300)), -50);
    assert_eq!(g.floor_at(p(400, 100)), 100);
    assert!(Ground::default().is_flat());
    assert_eq!(Ground::default().floor_at(p(5, 5)), 0);
}

#[test]
fn the_ramp_is_linear_along_its_axis_and_rounds_down() {
    let g = Ground::new(vec![ramp_x(100, 400, 0, 90)]);
    assert_eq!(g.floor_at(p(100, 50)), 0);
    assert_eq!(g.floor_at(p(250, 150)), 45, "no meio");
    assert_eq!(g.floor_at(p(400, 0)), 90);
    // 90 · 1/300 = 0,3: para baixo
    assert_eq!(g.floor_at(p(101, 100)), 0);
    assert_eq!(g.floor_at(p(399, 100)), 89);
    // a rampa que desce arredonda para baixo também (−0,3 vira −1)
    let down = Ground::new(vec![ramp_x(100, 400, 0, -90)]);
    assert_eq!(down.floor_at(p(101, 100)), -1);
    // o eixo pode ser mais curto que o polígono: além das pontas, a altura fica constante
    let short = Ground::new(vec![GroundLevel::new(
        rect(0, 0, 1000, 200),
        Slope::Ramp {
            from: p(400, 100),
            z_from: 10,
            to: p(600, 100),
            z_to: 30,
        },
    )]);
    assert_eq!(short.floor_at(p(50, 10)), 10);
    assert_eq!(short.floor_at(p(500, 10)), 20);
    assert_eq!(short.floor_at(p(950, 190)), 30);
}

#[test]
fn a_human_steps_up_fifty_and_down_two_metres() {
    for (z, up_ok) in [(50, true), (51, false)] {
        let g = Ground::new(vec![flat(rect(200, 0, 600, 200), z)]);
        let up = g.check_climb(170, &[p(0, 100), p(400, 100)]);
        assert_eq!(up.is_ok(), up_ok, "subir {z}");
        if !up_ok {
            assert_eq!(
                up,
                Err(ClimbRefusal {
                    segment: 0,
                    rise: z,
                    steep: false
                })
            );
        }
    }
    for (z, down_ok) in [(200, true), (201, false)] {
        let g = Ground::new(vec![flat(rect(0, 0, 200, 200), z)]);
        let down = g.check_climb(170, &[p(100, 100), p(100, 150), p(400, 150)]);
        assert_eq!(down.is_ok(), down_ok, "descer {z}");
        if !down_ok {
            assert_eq!(
                down,
                Err(ClimbRefusal {
                    segment: 1,
                    rise: -z,
                    steep: false
                })
            );
        }
    }
    // um Grande (3 m) sobe 88 cm; um Pequeno (1,05 m) não sobe 31
    let step = Ground::new(vec![flat(rect(200, 0, 600, 200), 88)]);
    assert!(step.check_climb(300, &[p(0, 100), p(400, 100)]).is_ok());
    let small = Ground::new(vec![flat(rect(200, 0, 600, 200), 31)]);
    assert!(small.check_climb(105, &[p(0, 100), p(400, 100)]).is_err());
}

#[test]
fn the_ramp_leads_up_and_its_side_bars() {
    // rampa de 0 a 100 cm em 4 m, e no fim uma plataforma de 100 cm
    let g = Ground::new(vec![
        ramp_x(0, 400, 0, 100),
        flat(rect(400, 0, 800, 200), 100),
    ]);
    // pela rampa, sobe sem degrau nenhum
    assert!(g.check_climb(170, &[p(0, 100), p(700, 100)]).is_ok());
    // pelo lado da plataforma, são 100 cm
    assert_eq!(
        g.check_climb(170, &[p(600, 300), p(600, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 100,
            steep: false
        })
    );
    // pelo lado da rampa: no x = 100 a rampa está a 25 cm (passa); no x = 300, a 75 cm (barra)
    assert!(g.check_climb(170, &[p(100, 300), p(100, 100)]).is_ok());
    assert_eq!(
        g.check_climb(170, &[p(300, 300), p(300, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 75,
            steep: false
        })
    );
    // e no chão plano ninguém é barrado
    assert!(
        Ground::default()
            .check_climb(1, &[p(0, 0), p(900, 900)])
            .is_ok()
    );
}

#[test]
fn going_over_and_back_checks_both_edges() {
    // um degrau de 40 cm entre duas plataformas de 0: sobe e desce
    let g = Ground::new(vec![flat(rect(200, 0, 400, 200), 40)]);
    assert!(g.check_climb(170, &[p(0, 100), p(600, 100)]).is_ok());
    // a mesma travessia para alguém de 1 m (degrau 29, descida 117): barra na subida
    assert_eq!(
        g.check_climb(100, &[p(0, 100), p(600, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 40,
            steep: false
        })
    );
    // andar rente à borda (sobre ela) não sobe: a borda é da plataforma, então a peça está nela o tempo todo
    assert!(g.check_climb(100, &[p(200, 0), p(200, 200)]).is_ok());
}

#[test]
fn the_fall_is_the_difference_between_the_feet() {
    let g = Ground::new(vec![flat(rect(0, 0, 200, 200), 300)]);
    assert_eq!(g.fall_height(300, p(500, 500)), 300);
    assert_eq!(g.fall_height(300, p(100, 100)), 0);
    assert_eq!(g.fall_height(0, p(100, 100)), 0, "nunca negativa");
}

fn body(x: i32, y: i32) -> Body {
    Body {
        pos: p(x, y),
        radius: 25,
        side: 0,
        standing: true,
        overhead_lift: 100,
        reach: 100,
        height: 170,
        support: Support::Biped,
        swarm: None,
    }
}

#[test]
fn the_tick_stops_at_an_edge_too_high_and_climbs_the_ramp() {
    let bodies = BTreeMap::from([(1, body(0, 100))]);
    let go = |x: i32| {
        BTreeMap::from([(
            1,
            Order::GoTo {
                dest: p(x, 100),
                speed: 900,
                jump: false,
            },
        )])
    };
    // um palco de 80 cm em x ≥ 400: a peça anda até a beira e para (CB8: não recusa, para)
    let stage = Ground::new(vec![flat(rect(400, 0, 900, 200), 80)]);
    let field = Field {
        walls: &[],
        difficult: &[],
        ground: Some(&stage),
    };
    let end = resolve_tick(&bodies, &go(800), field)[&1];
    assert!(end.x() < 400 && end.x() > 350, "parou na beira: {end:?}");
    // com uma rampa até o palco, sobe; os 80 cm subidos custam 160 cm de passo (R74), então dos 900 cm ela anda
    // 740 no plano
    let ramp = Ground::new(vec![
        ramp_x(0, 400, 0, 80),
        flat(rect(400, 0, 900, 200), 80),
    ]);
    let field = Field {
        walls: &[],
        difficult: &[],
        ground: Some(&ramp),
    };
    assert_eq!(resolve_tick(&bodies, &go(800), field)[&1], p(740, 100));
    // sem chão (plano), igual a hoje
    let field = Field {
        walls: &[],
        difficult: &[],
        ground: None,
    };
    assert_eq!(resolve_tick(&bodies, &go(800), field)[&1], p(800, 100));
}

fn v2(regions: &str) -> String {
    format!(
        r#"{{"version": 2, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{regions}], "muros": [], "beiras": []}}"#
    )
}

fn err(text: &str) -> MapError {
    match Map::from_json(text) {
        Err(GridError::Map(e)) => e,
        other => bad(&format!("devia recusar, deu {other:?}")),
    }
}

#[test]
fn the_map_version_two_reads_heights_and_ramps() {
    let m = Map::from_json(&v2(
        r#"{"tipo": "piso", "pontos": [[0, 0], [400, 0], [400, 200], [0, 200]], "rampa": {"de": [0, 100, 0], "ate": [400, 100, 100]}},
           {"tipo": "piso", "pontos": [[400, 0], [800, 0], [800, 200], [400, 200]], "altura": 100},
           {"tipo": "piso", "pontos": [[0, 500], [300, 500], [300, 800]]},
           {"tipo": "terreno-dificil", "pontos": [[0, 0], [400, 0], [400, 200], [0, 200]]}"#,
    ))
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(m.version(), 2);
    let g = m.ground();
    assert_eq!(
        g.levels().len(),
        2,
        "o piso sem altura e o terreno difícil não são níveis"
    );
    assert_eq!(g.floor_at(p(200, 100)), 50);
    assert_eq!(g.floor_at(p(600, 100)), 100);
    assert_eq!(g.floor_at(p(100, 600)), 0);
    // a escada: a rampa com terreno difícil por cima (R73, A5)
    assert_eq!(m.difficult().len(), 1);
    // o fosso, abaixo de 0
    let pit = Map::from_json(&v2(
        r#"{"tipo": "piso", "pontos": [[0, 0], [400, 0], [400, 200]], "altura": -32767}"#,
    ))
    .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(pit.ground().floor_at(p(300, 50)), -32767);
}

#[test]
fn the_map_version_two_refuses_bad_heights() {
    let tri = r#""pontos": [[0, 0], [400, 0], [400, 200]]"#;
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "piso", {tri}, "altura": 10, "rampa": {{"de": [0, 0, 0], "ate": [1, 0, 1]}}}}"#
        ))),
        MapError::HeightAndRamp
    );
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "piso", {tri}, "altura": 32768}}"#
        ))),
        MapError::OutOfRange
    );
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "piso", {tri}, "altura": "10"}}"#
        ))),
        MapError::WrongType
    );
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "piso", {tri}, "rampa": {{"de": [5, 5, 0], "ate": [5, 5, 10]}}}}"#
        ))),
        MapError::DegenerateRegion
    );
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "piso", {tri}, "rampa": {{"de": [5, 5], "ate": [9, 5, 10]}}}}"#
        ))),
        MapError::WrongType
    );
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "piso", {tri}, "rampa": {{"de": [5, 5, 0], "ate": [1001, 5, 10]}}}}"#
        ))),
        MapError::OutOfRange
    );
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "piso", {tri}, "rampa": {{"de": [5, 5, 0], "ate": [9, 5, 10], "x": 1}}}}"#
        ))),
        MapError::UnknownField("rampa")
    );
    // só o piso tem altura
    assert_eq!(
        err(&v2(&format!(
            r#"{{"tipo": "terreno-dificil", {tri}, "altura": 10}}"#
        ))),
        MapError::UnknownField("regiao")
    );
    // a versão 1 não tem altura, e não há versão 5
    let one = v2(&format!(r#"{{"tipo": "piso", {tri}, "altura": 10}}"#))
        .replace("\"version\": 2", "\"version\": 1");
    assert_eq!(err(&one), MapError::UnknownField("regiao"));
    let five = v2("").replace("\"version\": 2", "\"version\": 5");
    assert_eq!(err(&five), MapError::Version);
}

#[test]
fn the_test_room_reads_the_same_as_version_two() {
    let room = include_str!("../maps/sala-de-teste/mapa-v1.json");
    let one = Map::from_json(room).unwrap_or_else(|e| bad(&format!("{e}")));
    let two = Map::from_json(&room.replacen("\"version\": 1", "\"version\": 2", 1))
        .unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!((one.version(), two.version()), (1, 2));
    assert_eq!(one.walls(), two.walls());
    assert_eq!(one.regions(), two.regions());
    assert!(one.ground().is_flat() && two.ground().is_flat());
}

proptest! {
    // sem níveis, nada barra; e a altura de qualquer ponto fica entre as alturas dos níveis (ou 0)
    #[test]
    fn heights_stay_between_the_levels(
        z0 in -500_i32..=500, z1 in -500_i32..=500, z2 in -500_i32..=500,
        x in 0_i32..=1000, y in 0_i32..=400, h in 1_i32..=2000,
        path in prop::collection::vec((0_i32..=1000, 0_i32..=400), 2..6),
    ) {
        let g = Ground::new(vec![
            ramp_x(0, 600, z0, z1),
            flat(rect(500, 100, 1000, 400), z2),
        ]);
        let z = g.floor_at(p(x, y));
        let (lo, hi) = (z0.min(z1).min(z2).min(0), z0.max(z1).max(z2).max(0));
        prop_assert!((lo..=hi).contains(&z), "{z} fora de {lo}..={hi}");
        let pts: Vec<Point> = path.iter().map(|&(a, b)| p(a, b)).collect();
        prop_assert!(Ground::default().check_climb(h, &pts).is_ok());
        // o que barra um caminho barra qualquer caminho que comece por ele (o Tick depende disso)
        if g.check_climb(h, &pts[..2]).is_err() {
            prop_assert!(g.check_climb(h, &pts).is_err());
        }
    }
}

#[test]
fn stopping_on_the_edge_already_climbs() {
    // a ponta sobre a borda está no nível (P2): chegar à beira de um palco de 80 cm já é subir
    let stage = Ground::new(vec![flat(rect(400, 0, 900, 200), 80)]);
    assert_eq!(
        stage.check_climb(170, &[p(0, 100), p(400, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 80,
            steep: false
        })
    );
    // e sair da beira já é descer: 80 cm cabem na descida, 3 m não
    assert!(stage.check_climb(170, &[p(400, 100), p(0, 100)]).is_ok());
    let wall = Ground::new(vec![flat(rect(400, 0, 900, 200), 300)]);
    assert_eq!(
        wall.check_climb(170, &[p(400, 100), p(0, 100)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: -300,
            steep: false
        })
    );
    // o trecho de comprimento zero na beira não sobe nem desce
    assert!(wall.check_climb(170, &[p(400, 100), p(400, 100)]).is_ok());
}

#[test]
fn a_short_body_walks_up_a_gentle_ramp() {
    // a rampa começa no chão: quem entra nela não sobe degrau nenhum, mesmo com degrau de 29 cm
    let g = Ground::new(vec![ramp_x(100, 500, 0, 100)]);
    assert_eq!(step_up_cm(100), 29);
    assert!(g.check_climb(100, &[p(0, 100), p(300, 100)]).is_ok());
    assert!(g.check_climb(100, &[p(0, 100), p(500, 100)]).is_ok());
    // e quem desce do alto da rampa para o chão do lado de lá cai 1 m, que cabe na descida dele (117)
    assert!(g.check_climb(100, &[p(450, 100), p(700, 100)]).is_ok());
}

#[test]
fn the_displaced_loser_is_not_put_up_on_a_platform() {
    // dois inimigos no mesmo destino (CB5, caso 3): o de FAH maior fica com o lugar, e o outro vai para o lugar
    // livre mais perto, começando pelo lado em que ele começou (leste; ele chega pelo sul, ao mesmo tempo). Ali há um pilar de 3 m: o lugar no
    // alto não serve, porque ninguém sobe 3 m sendo empurrado.
    let mut winner = body(500, 0);
    winner.overhead_lift = 300;
    let mut loser = body(900, 500);
    loser.side = 1;
    let bodies = BTreeMap::from([(1, winner), (2, loser)]);
    let orders = BTreeMap::from([
        (
            1,
            Order::GoTo {
                dest: p(500, 500),
                speed: 1000,
                jump: false,
            },
        ),
        (
            2,
            Order::GoAlong {
                path: vec![p(900, 900), p(500, 900), p(500, 500)],
                speed: 2400,
                jump: false,
            },
        ),
    ]);
    let pillar = Ground::new(vec![flat(rect(530, 470, 600, 530), 300)]);
    let field = Field {
        walls: &[],
        difficult: &[],
        ground: Some(&pillar),
    };
    let out = resolve_tick(&bodies, &orders, field);
    assert_eq!(out[&1], p(500, 500));
    assert_eq!(
        pillar.floor_at(out[&2]),
        0,
        "o perdedor ficou no chão: {:?}",
        out[&2]
    );
    assert_ne!(out[&2], p(500, 500));
    // sem o pilar, ele iria para o leste, a 51 cm
    let field = Field {
        walls: &[],
        difficult: &[],
        ground: None,
    };
    assert_eq!(resolve_tick(&bodies, &orders, field)[&2], p(551, 500));
}

#[test]
fn touching_a_corner_counts_as_entering_the_level() {
    // o caso da revisão: um fosso de 164 cm (x de 0 a 20, y de 30 a 40) e uma peça de 1 cm (desce 1 cm), andando
    // de (41, 44) em passos de (−3, −2). No passo 7 ela para no canto (20, 30); no 8 passa por ele. Os dois barram:
    // a borda é do fosso (P2), então encostar no canto é descer nele.
    let pit = Ground::new(vec![flat(rect(0, 30, 20, 40), -164)]);
    let walk = |k: i32| pit.check_climb(1, &[p(41, 44), p(41 - 3 * k, 44 - 2 * k)]);
    assert_eq!(walk(6), Ok(()));
    for k in 7..=12 {
        assert_eq!(
            walk(k),
            Err(ClimbRefusal {
                segment: 0,
                rise: -164,
                steep: false
            }),
            "passo {k}"
        );
    }
    // e o canto de uma plataforma alta: passar raspando nele também é subir
    let block = Ground::new(vec![flat(rect(100, 100, 200, 200), 80)]);
    assert_eq!(
        block.check_climb(170, &[p(0, 200), p(200, 0)]),
        Err(ClimbRefusal {
            segment: 0,
            rise: 80,
            steep: false
        })
    );
    assert!(block.check_climb(170, &[p(0, 199), p(199, 0)]).is_ok());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4096))]

    // o que barra um trecho barra todo trecho mais longo na mesma reta, a partir do mesmo ponto: é o que deixa a
    // busca do Tick cortar ao meio (CB8)
    #[test]
    fn a_refused_walk_stays_refused_further_on(
        levels in prop::collection::vec((0_i32..=6, 0_i32..=6, 1_i32..=3, 1_i32..=3, -300_i32..=300), 1..4),
        ramp in (-100_i32..=100, -100_i32..=100),
        start in (0_i32..=20, 0_i32..=20),
        step in (-3_i32..=3, -3_i32..=3),
        (k1, k2) in (0_i32..=12, 0_i32..=12),
        h in 1_i32..=400,
    ) {
        let mut all: Vec<GroundLevel> = levels
            .iter()
            .map(|&(x, y, w, d, z)| flat(rect(2 * x, 2 * y, 2 * (x + w), 2 * (y + d)), z))
            .collect();
        all.insert(0, GroundLevel::new(
            rect(4, 4, 12, 12),
            Slope::Ramp { from: p(4, 8), z_from: ramp.0, to: p(12, 8), z_to: ramp.1 },
        ));
        let g = Ground::new(all);
        let (k1, k2) = (k1.min(k2), k1.max(k2));
        let at = |k: i32| p(start.0 + step.0 * k, start.1 + step.1 * k);
        let a = p(start.0, start.1);
        if g.check_climb(h, &[a, at(k1)]).is_err() {
            prop_assert!(g.check_climb(h, &[a, at(k2)]).is_err(), "k1 {k1} k2 {k2}");
        }
        // e com uma dobra antes: o caminho de dois trechos também
        let b = p(start.0 + 1, start.1);
        let bent = |k: i32| p(b.x() + step.0 * k, b.y() + step.1 * k);
        if g.check_climb(h, &[a, b, bent(k1)]).is_err() {
            prop_assert!(g.check_climb(h, &[a, b, bent(k2)]).is_err());
        }
    }
}

#[test]
fn the_map_caps_the_levels() {
    let tri = |i: usize| {
        let x = 10 * (i % 90);
        let y = 10 * (i / 90);
        format!(
            r#"{{"tipo": "piso", "pontos": [[{x}, {y}], [{}, {y}], [{x}, {}]], "altura": 5}}"#,
            x + 5,
            y + 5
        )
    };
    let many = |n: usize| v2(&(0..n).map(tri).collect::<Vec<_>>().join(","));
    let ok = Map::from_json(&many(1024)).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(ok.ground().levels().len(), 1024);
    assert_eq!(err(&many(1025)), MapError::OutOfRange);
    // os pisos sem altura não contam
    let flat_floors = (0..1025)
        .map(|i| tri(i).replace(r#", "altura": 5"#, ""))
        .collect::<Vec<_>>()
        .join(",");
    assert!(Map::from_json(&v2(&flat_floors)).is_ok());
    // e a soma dos vértices: 4 pisos de 1.024 vértices cabem, mais um triângulo não
    let comb = |i: usize, n: usize| {
        let y0 = 60 * i;
        let mut pts: Vec<String> = (0..n - 2)
            .map(|k| format!("[{}, {}]", k, y0 + 10 + 20 * (k % 2)))
            .collect();
        pts.push(format!("[{}, {y0}]", n - 3));
        pts.push(format!("[0, {y0}]"));
        format!(
            r#"{{"tipo": "piso", "pontos": [{}], "altura": 5}}"#,
            pts.join(", ")
        )
    };
    let wide = (0..4).map(|i| comb(i, 1024)).collect::<Vec<_>>().join(",");
    let wide_map = |regions: &str| v2(regions).replace(r#""largura": 1000"#, r#""largura": 2000"#);
    assert!(Map::from_json(&wide_map(&wide)).is_ok());
    let over = format!("{wide},{}", tri(899));
    assert_eq!(err(&wide_map(&over)), MapError::OutOfRange);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1_000))]

    /// O plano no lugar da rampa dá a mesma resposta em tudo: a altura, a visão, o caminho, o preço e a descida. A
    /// rampa vai de ponta a ponta do polígono, ao longo de x ou em diagonal, com um degrau do lado.
    #[test]
    fn the_plane_answers_like_the_ramp(
        (z0, z1, step) in (-300_i32..300, -300_i32..300, -250_i32..250),
        lean in 0_i32..=100,
        route in prop::collection::vec((0_i32..=500, 0_i32..=200), 2..5),
        (eye_z, tall) in (0_i32..=600, 5_i32..=300),
    ) {
        // com o eixo inclinado, a rampa segue além do polígono dos dois lados, para nunca ficar lisa dentro dele
        let slope = Slope::Ramp {
            from: p(0, 0),
            z_from: z0,
            to: p(700, 7 * lean),
            z_to: z1,
        };
        let whole = |slope| {
            let ramp = GroundLevel::new(rect(0, 0, 350, 200), slope);
            Ground::new(vec![ramp, flat(rect(350, 0, 500, 200), step)])
        };
        let ramp = whole(slope);
        let plane = whole(Slope::Plane(ramp.plane_at(p(100, 50))));
        let points: Vec<Point> = route.iter().map(|&(x, y)| p(x, y)).collect();
        for &at in &points {
            prop_assert_eq!(ramp.floor_at(at), plane.floor_at(at));
            prop_assert_eq!(ramp.surface_ceil(at), plane.surface_ceil(at));
            prop_assert_eq!(ramp.plane_at(at), plane.plane_at(at));
        }
        for w in points.windows(2) {
            let eye = ramp.surface_ceil(w[0]) + eye_z;
            prop_assert_eq!(ramp.shade(w[0], eye, w[1]), plane.shade(w[0], eye, w[1]));
            let z = ramp.surface_ceil(w[1]);
            let zs = [z, z + 20, z + 40, z + 60, z + 80, z + 120, z + 170];
            let sees = |g: &Ground| g.sees_any(w[0], eye, w[1], &zs, |_| true);
            prop_assert_eq!(sees(&ramp), sees(&plane));
        }
        prop_assert_eq!(ramp.check_climb(tall, &points), plane.check_climb(tall, &points));
        prop_assert_eq!(ramp.check_climb_jump(tall, &points), plane.check_climb_jump(tall, &points));
        for who in [Support::Biped, Support::Quadruped] {
            prop_assert_eq!(ramp.climb_cost(who, &points), plane.climb_cost(who, &points));
        }
        prop_assert_eq!(ramp.descent_gain(&points), plane.descent_gain(&points));
        prop_assert_eq!(ramp.descent_checks(&points), plane.descent_checks(&points));
    }
}

/// A grade das alturas é a altura no centro de cada célula: níveis um sobre o outro, um que sai do mapa, a rampa e a beira
/// no centro da célula.
#[test]
fn the_grid_of_heights_is_the_height_at_each_center() {
    let g = Ground::new(vec![
        flat(rect(-40, 20, 210, 170), 60),
        ramp_x(100, 300, 0, 150),
        flat(rect(125, 25, 185, 95), -200),
        flat(vec![p(200, 100), p(480, 130), p(260, 390)], 35),
    ]);
    for (cell, cols, rows) in [(10, 45, 38), (25, 12, 9), (7, 60, 50)] {
        let grid = g.floor_grid(cell, cols, rows);
        let centers = (0..rows).flat_map(|j| (0..cols).map(move |i| (i, j)));
        let each: Vec<i32> = centers
            .map(|(i, j)| g.floor_at(p(i * cell + cell / 2, j * cell + cell / 2)))
            .collect();
        assert_eq!(grid, each, "{cell}");
    }
    assert!(g.floor_grid(0, 3, 3).iter().all(|&z| z == 0));
}

/// A rampa íngreme cortada em pedaços do mesmo plano pede um teste de Equilíbrio só, como a inteira.
#[test]
fn the_cut_ramp_asks_one_balance_test() {
    let whole = Ground::new(vec![ramp_x(0, 400, 480, 0)]);
    let slope = Slope::Plane(whole.plane_at(p(200, 100)));
    let pieces = [(0, 100), (100, 275), (275, 400)];
    let cut = pieces.map(|(x0, x1)| GroundLevel::new(rect(x0, 0, x1, 200), slope));
    let route = [p(0, 100), p(400, 100)];
    let checks = whole.descent_checks(&route);
    assert_eq!(checks.len(), 1);
    assert_eq!(Ground::new(cut.to_vec()).descent_checks(&route), checks);
}
