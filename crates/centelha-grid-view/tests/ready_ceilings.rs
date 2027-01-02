//! Os tetos dos mapas prontos (ADR 0024, fatia 6): quem tem e quem não tem, a folga acima do chão, dos muros com topo e dos móveis, até
//! onde se sobe no muro sem topo, e o que o teto não muda para quem está no chão.

#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::{
    Board, Climbing, Event, EventKind, Face, Hold, Intent, Owner, Piece, Role, apply, foot_on,
    validate, wire,
};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::map::{Map, RegionKind};
use centelha_grid::{Dir, Point};
use serde_json::{Value, json};

/// A folga de quem anda de pé, em cm.
const HEADROOM: i32 = 200;
/// Até onde se sobe no muro sem topo num lugar sem teto, em cm do chão.
const BARE: i32 = 200;

/// Os mapas abertos: nenhum teto.
const OPEN: [&str; 16] = [
    "acampamento-na-estrada",
    "arena",
    "beco-e-telhados",
    "clareira-na-floresta",
    "conves-de-um-navio",
    "desfiladeiro",
    "floresta-fechada",
    "oasis-no-deserto",
    "pantano",
    "passo-da-montanha",
    "planicie-com-colinas",
    "portao-da-muralha",
    "ruinas-na-mata",
    "terreno-aberto",
    "torre-em-ruinas",
    "vau-do-rio",
];

type Spot = (i32, i32);

/// Os lugares de cada mapa com teto: um ponto de dentro e a altura do teto ali. Depois, um ponto ao ar livre, se há.
fn rooms(id: &str) -> (&'static [(Spot, i32)], Option<Spot>) {
    match id {
        "aldeia" => (
            &[
                ((800, 600), 260),
                ((2100, 600), 260),
                ((3000, 800), 260),
                ((3550, 700), 260),
                ((900, 2400), 260),
                ((3300, 2250), 320),
            ],
            Some((2000, 1700)),
        ),
        "biblioteca" => (
            &[
                ((1000, 1200), 600),
                ((1400, 350), 600),
                ((2300, 850), 280),
                ((2300, 1450), 280),
            ],
            Some((100, 1900)),
        ),
        "cais-do-porto" => (&[((2600, 650), 400)], Some((1500, 900))),
        "caverna" => (
            &[
                ((100, 1230), 560),
                ((2500, 500), 560),
                ((900, 1200), 400),
                ((2450, 1480), 440),
                ((1300, 620), 680),
                ((1220, 1840), 220),
                ((1400, 2280), 320),
            ],
            None,
        ),
        "celas-da-prisao" => (
            &[
                ((50, 900), 280),
                ((250, 900), 280),
                ((1000, 200), 240),
                ((600, 650), 280),
                ((2050, 780), 280),
            ],
            None,
        ),
        "cemiterio" => (&[((1400, 760), 300)], Some((1400, 1100))),
        "corredor-com-duas-salas" => (&[((300, 200), 300), ((300, 550), 300)], None),
        "cripta" => (
            &[
                ((50, 900), 320),
                ((700, 900), 320),
                ((2000, 1050), 320),
                ((1000, 200), 240),
                ((1000, 1600), 240),
            ],
            None,
        ),
        "esgoto" => (
            &[
                ((100, 750), 300),
                ((1500, 300), 300),
                ((550, 350), 260),
                ((1300, 1650), 220),
                ((2300, 1600), 260),
            ],
            None,
        ),
        "fazenda-com-celeiro" => (
            &[((480, 450), 260), ((2100, 700), 550), ((2700, 900), 550)],
            Some((100, 100)),
        ),
        "labirinto" => (&[((50, 50), 260), ((1600, 1200), 400)], None),
        "lago-gelado" => (&[((2900, 550), 310)], Some((100, 1250))),
        "mina-abandonada" => (
            &[
                ((100, 1150), 220),
                ((900, 1150), 380),
                ((2150, 790), 380),
                ((2600, 790), -180),
                ((2800, 1200), -180),
                ((2400, 1410), 220),
            ],
            None,
        ),
        "patio-do-castelo" => (&[((1300, 150), 550)], Some((1300, 500))),
        "ponte-sobre-o-fosso" => (&[((1600, 700), 260)], Some((700, 700))),
        "praca-do-mercado" => (
            &[
                ((500, 200), 260),
                ((2650, 200), 260),
                ((1500, 2400), 350),
                ((2500, 2400), 260),
            ],
            Some((1600, 1000)),
        ),
        "praia-com-rochedos" => (&[((2850, 300), 280)], Some((100, 1250))),
        "sala-com-porta" => (&[((700, 300), 280)], Some((200, 300))),
        "salao-com-galeria" => (&[((1000, 1100), 600), ((1000, 300), 600)], Some((100, 100))),
        "salao-do-trono" => (
            &[((1300, 1100), 700), ((1400, 350), 700), ((2800, 1500), 320)],
            Some((100, 100)),
        ),
        "taverna" => (
            &[((700, 800), 350), ((270, 270), 350), ((1200, 900), 260)],
            Some((100, 100)),
        ),
        "templo-subterraneo" => (
            &[
                ((50, 1200), 320),
                ((300, 650), 320),
                ((1300, 1200), 700),
                ((2700, 1500), 700),
            ],
            None,
        ),
        _ => panic!("{id}: sem lugar na lista"),
    }
}

/// Os pontos de [`rooms`] que não estão no térreo, e a altura do chão em cada um.
const RAISED: [(&str, Spot, i32); 15] = [
    ("biblioteca", (1400, 350), 250),
    ("caverna", (2500, 500), 200),
    ("esgoto", (1500, 300), -100),
    ("fazenda-com-celeiro", (2700, 900), 250),
    ("labirinto", (1600, 1200), 50),
    ("lago-gelado", (2900, 550), 50),
    ("mina-abandonada", (2150, 790), -400),
    ("mina-abandonada", (2600, 790), -400),
    ("mina-abandonada", (2800, 1200), -400),
    ("patio-do-castelo", (1300, 150), 200),
    ("salao-com-galeria", (1000, 300), 250),
    ("salao-do-trono", (1400, 350), 250),
    ("taverna", (270, 270), 50),
    ("templo-subterraneo", (1300, 1200), -400),
    ("templo-subterraneo", (2700, 1500), 100),
];

fn ready() -> Vec<(String, Map)> {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../centelha-web/art/grid/mapas"
    );
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    files.sort();
    let read = |p: &std::path::PathBuf| {
        let map = Map::from_json(&std::fs::read_to_string(p).unwrap()).unwrap();
        (p.file_stem().unwrap().to_string_lossy().into_owned(), map)
    };
    files.iter().map(read).collect()
}

/// Os que têm teto.
fn roofed() -> impl Iterator<Item = (String, Map)> {
    ready()
        .into_iter()
        .filter(|(id, _)| !OPEN.contains(&id.as_str()))
}

fn at(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap()
}

/// Os pontos do mapa, de `step` em `step` cm.
fn grid(map: &Map, step: usize) -> impl Iterator<Item = Point> {
    let (w, h) = (map.width(), map.height());
    (0..=h)
        .step_by(step)
        .flat_map(move |y| (0..=w).step_by(step).map(move |x| at(x, y)))
}

/// O mapa como era antes dos tetos.
fn without_ceilings(map: &Map) -> Map {
    let mut v: Value = serde_json::from_str(&map.to_json()).unwrap();
    for r in v["regioes"].as_array_mut().unwrap() {
        r.as_object_mut().unwrap().retain(|k, _| k != "teto");
    }
    v["version"] = json!(if map.objects().is_empty() { 4 } else { 6 });
    Map::from_json(&v.to_string()).unwrap()
}

/// O lugar aberto não tem teto, e cada lugar fechado tem o dele, que acaba nas paredes.
#[test]
fn the_interiors_have_a_ceiling_and_the_open_air_has_none() {
    for (id, m) in ready() {
        if OPEN.contains(&id.as_str()) {
            assert!(m.regions().iter().all(|r| r.ceiling().is_none()), "{id}");
            continue;
        }
        let (inside, outside) = rooms(&id);
        for &((x, y), z) in inside {
            assert_eq!(m.ceiling_at(at(x, y)), Some(z), "{id}: ({x}, {y})");
        }
        // o teto não mexe no chão debaixo dele
        for &(spot, _) in inside {
            let raised = RAISED.iter().find(|r| (r.0, r.1) == (id.as_str(), spot));
            let floor = m.ground().floor_at(at(spot.0, spot.1));
            let slope = id == "mina-abandonada" && spot == (2400, 1410);
            assert!(
                slope || floor == raised.map_or(0, |r| r.2),
                "{id}: {spot:?} a {floor}"
            );
        }
        if let Some((x, y)) = outside {
            assert_eq!(m.ceiling_at(at(x, y)), None, "{id}: ({x}, {y})");
        }
    }
}

/// Debaixo de todo teto se anda de pé, também em cima do nível mais alto.
#[test]
fn there_is_room_to_stand_under_every_ceiling() {
    for (id, m) in roofed() {
        let ground = m.ground();
        for p in grid(&m, 10) {
            if let Some(z) = m.ceiling_at(p) {
                let room = z - ground.floor_at(p);
                assert!(room >= HEADROOM, "{id}: {room} cm em {p:?}");
            }
        }
    }
}

/// O teto passa acima de todo muro com topo e de todo móvel que está debaixo dele.
#[test]
fn every_ceiling_clears_the_walls_and_the_furniture() {
    for (id, m) in roofed() {
        for w in m.walls() {
            let Some((_, top)) = w.heights().filter(|h| h.1 != i32::MAX) else {
                continue;
            };
            let (a, b) = (w.a(), w.b());
            for k in 0..=20 {
                let p = at(
                    a.x() + (b.x() - a.x()) * k / 20,
                    a.y() + (b.y() - a.y()) * k / 20,
                );
                let over = m.ceiling_at(p);
                assert!(
                    over.is_none_or(|z| z > top),
                    "{id}: muro de topo {top} em {p:?}, teto {over:?}"
                );
            }
        }
        let ground = m.ground();
        let v: Value = serde_json::from_str(&m.to_json()).unwrap();
        for o in v["objetos"].as_array().into_iter().flatten() {
            let tall = i32::try_from(o["altura"].as_i64().unwrap()).unwrap();
            for corner in o["pontos"].as_array().unwrap() {
                let n = |k: usize| i32::try_from(corner[k].as_i64().unwrap()).unwrap();
                let p = at(n(0), n(1));
                let top = ground.floor_at(p) + tall;
                assert!(m.ceiling_at(p).is_none_or(|z| z > top), "{id}: {o}");
            }
        }
    }
}

/// Uma aranha, que vai à parede e ao teto.
fn spider(pos: Point) -> (Piece, Climbing) {
    let body = include_str!("../../centelha-grid/tests/fixtures/mesa/cenario/02-por-a-peca-1.json");
    let mut v: Value = serde_json::from_str(body).unwrap();
    let mut body = v["intencao"]["corpo"].take();
    body["pos"] = json!([pos.x(), pos.y()]);
    (body["raio"], body["altura"]) = (json!(30), json!(33));
    body["dono"] = json!("mestre");
    let ask = json!({"v": 1, "tipo": "por", "peca": 1, "corpo": body}).to_string();
    let Ok(Intent::Place { body, .. }) = wire::intent_from_json(&ask) else {
        panic!("o corpo da fixture")
    };
    let pace = Pace {
        movement_cm: 200,
        dash_cm: 200,
        run_cm: 200,
    };
    let climbing = Climbing {
        pace,
        ceiling: true,
    };
    (body, climbing)
}

/// O próximo evento da mesa.
fn next(board: &Board, kind: EventKind) -> Event {
    Event {
        v: kind.version(),
        seq: board.seq() + 1,
        kind,
    }
}

fn keep(board: &mut Board, map: &Map, events: &[Event]) {
    for e in events {
        apply(board, map, e).unwrap();
    }
}

/// A mesa só com a aranha, num lugar livre do mapa.
fn with_spider(map: &Map) -> Board {
    let board = Board::new(map, Mode::Pgr);
    for p in grid(map, 50) {
        let (body, climbing) = spider(p);
        let place = Intent::Place { piece: 1, body };
        if validate(&board, map, Role::Master, &place).is_err() {
            continue;
        }
        let mut full = board.clone();
        let placed = EventKind::Placed {
            piece: 1,
            body,
            hp: None,
            climbing: Some(climbing),
        };
        apply(&mut full, map, &next(&board, placed)).unwrap();
        return full;
    }
    panic!("a aranha não coube");
}

/// O muro sem topo passa a ir até o teto do lado de dentro; do lado de fora, e no mapa sem teto, continua em 2 m.
#[test]
fn the_wall_with_no_top_is_climbed_to_the_ceiling() {
    for (id, m) in roofed() {
        let board = with_spider(&m);
        let ground = m.ground();
        let (mut inside, mut outside) = (0, 0);
        for (i, w) in m.walls().iter().enumerate() {
            let opens = m.openings().iter().any(|o| o.wall() == i);
            if opens || w.heights().is_some_and(|h| h.1 != i32::MAX) {
                continue;
            }
            let size = f64::from(w.b().x() - w.a().x()).hypot(f64::from(w.b().y() - w.a().y()));
            for face in [Face::Left, Face::Right] {
                #[allow(clippy::cast_possible_truncation, reason = "até o tamanho do mapa")]
                let along = (size / 2.0) as i32;
                let Some(to) = foot_on(&m, i, face, along, 30) else {
                    continue;
                };
                if to.x() > m.width() || to.y() > m.height() || to.x() < 0 || to.y() < 0 {
                    continue;
                }
                let sits = |z: i32| {
                    let hold = Hold::Wall {
                        wall: i,
                        face,
                        along,
                        z,
                        facing: Dir::new(0, 1).unwrap(),
                    };
                    let kind = EventKind::Repositioned {
                        piece: 1,
                        to,
                        hold: Some(hold),
                    };
                    apply(&mut board.clone(), &m, &next(&board, kind)).is_ok()
                };
                let over = m.ceiling_at(to);
                let high = over.unwrap_or_else(|| ground.surface_ceil(to) + BARE);
                // no pé do muro não cabe: um pilar, um móvel ou outro muro
                if !sits(high) {
                    continue;
                }
                assert!(!sits(high + 1), "{id}: o muro {i} passa de {high}");
                if over.is_some() {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
        println!("{id}: {inside} faces até o teto, {outside} até 2 m");
        assert!(inside > 0, "{id}");
        // na masmorra, o lado de fora é rocha
        assert!(outside > 0 || rooms(&id).1.is_none(), "{id}");
    }
}

/// Para quem está no chão nada muda: os muros, as portas, o chão, e quem vê quem são os de antes.
#[test]
fn on_the_floor_nothing_changes() {
    for (id, m) in roofed() {
        let old = without_ceilings(&m);
        assert_eq!(
            (m.walls(), m.hides(), m.openings(), m.objects()),
            (old.walls(), old.hides(), old.openings(), old.objects()),
            "{id}"
        );
        // o teto sobre o chão comum é um piso sem altura: sem ele, o chão é o mesmo
        let mut v: Value = serde_json::from_str(&m.to_json()).unwrap();
        v["regioes"].as_array_mut().unwrap().retain(|r| {
            r.get("teto").is_none() || r.get("altura").is_some() || r.get("rampa").is_some()
        });
        let bare = Map::from_json(&v.to_string()).unwrap();
        let (now, before) = (m.ground(), bare.ground());
        for p in grid(&m, 20) {
            assert_eq!(now.floor_at(p), before.floor_at(p), "{id}: {p:?}");
        }
        let hard = |m: &Map| {
            let hard = m
                .regions()
                .iter()
                .filter(|r| r.kind() == RegionKind::Difficult);
            hard.map(|r| r.points().to_vec()).collect::<Vec<_>>()
        };
        assert_eq!(hard(&m), hard(&bare), "{id}");
        // vinte e quatro peças espalhadas, metade do grupo: a vista do grupo é a mesma
        let (mut new, mut was) = (Board::new(&m, Mode::Pgr), Board::new(&old, Mode::Pgr));
        let mut id_of = 1;
        for (k, p) in grid(&m, 130).enumerate() {
            if k % 4 != 0 || id_of > 24 {
                continue;
            }
            let (mut body, _) = spider(p);
            body.height = 170;
            body.side = u32::from(id_of % 2 == 0);
            body.owner = if id_of % 2 == 0 {
                Owner::Master
            } else {
                Owner::Player(7)
            };
            let place = Intent::Place { piece: id_of, body };
            let (a, b) = (
                validate(&new, &m, Role::Master, &place),
                validate(&was, &old, Role::Master, &place),
            );
            assert_eq!(a, b, "{id}: {p:?}");
            if let Ok(events) = a {
                keep(&mut new, &m, &events);
                keep(&mut was, &old, &events);
                id_of += 1;
            }
        }
        assert!(id_of > 10, "{id}: só {id_of} peças");
        let seen = |b: &Board, m: &Map| project(b, m, Audience::Players, None);
        assert_eq!(seen(&new, &m), seen(&was, &old), "{id}");
    }
}
