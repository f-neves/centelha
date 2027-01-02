//! O mapa montado por partes (`Map::from_parts`, para o editor): as partes da sala dão a mesma sala que o
//! `mapa.json`, as recusas são as do `from_json`, e partes quaisquer, quando aceitas, voltam iguais.

use centelha_grid::ground::Slope;
use centelha_grid::map::{
    DoorMake, DoorState, Map, MapError, Opener, OpeningKind, OpeningPart, Parts, RegionKind,
    RegionPart, WallPart,
};
use centelha_grid::path::Wall;
use centelha_grid::{GridError, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn wall(a: (i32, i32), b: (i32, i32), t: i32) -> Wall {
    Wall::new(p(a.0, a.1), p(b.0, b.1), t).unwrap_or_else(|_| bad("muro"))
}

const ROOM_V3: &str = include_str!("../maps/sala-de-teste/mapa-v3.json");
const ROOM_V4: &str = include_str!("../maps/sala-de-teste/mapa.json");

fn read(text: &str) -> Map {
    Map::from_json(text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

fn build(parts: Parts) -> Map {
    Map::from_parts(parts).unwrap_or_else(|e| bad(&format!("devia montar: {e}")))
}

fn err(parts: Parts) -> MapError {
    match Map::from_parts(parts) {
        Err(GridError::Map(e)) => e,
        other => bad(&format!("devia recusar, deu {other:?}")),
    }
}

/// Um mapa mínimo de 10 × 10 m: um piso, um muro comum, uma porta e uma beira.
fn small() -> Parts {
    Parts {
        name: "m".into(),
        source: "Centelha".into(),
        license: "x".into(),
        width: 1000,
        height: 1000,
        regions: vec![RegionPart {
            kind: RegionKind::Floor,
            points: vec![p(0, 0), p(1000, 0), p(1000, 1000), p(0, 1000)],
            slope: None,
            ceiling: None,
        }],
        walls: vec![
            WallPart {
                wall: wall((0, 500), (400, 500), 20),
                hides: true,
                opening: None,
            },
            WallPart {
                wall: wall((400, 500), (600, 500), 20),
                hides: true,
                opening: Some(OpeningPart {
                    kind: OpeningKind::Door,
                    initial: DoorState::Closed,
                    secret: false,
                    opener: Opener::Everyone,
                    make: DoorMake::usual(OpeningKind::Door),
                }),
            },
        ],
        edges: vec![wall((100, 100), (300, 100), 0)],
        objects: Vec::new(),
    }
}

/// A sala de hoje, desmontada e montada de novo, é a mesma sala, com o mesmo `mapa.json`.
#[test]
fn the_v4_room_is_its_parts() {
    let room = read(ROOM_V4);
    let parts = room.parts();
    assert_eq!(
        parts.walls.iter().filter(|w| w.opening.is_some()).count(),
        room.openings().len()
    );
    let again = build(parts);
    assert_eq!(again, room);
    assert_eq!(again.to_json(), room.to_json());
}

/// A sala v3 montada pelas partes sai na versão 4, e o resto é igual.
#[test]
fn the_parts_always_give_version_4() {
    let v3 = read(ROOM_V3);
    let m = build(v3.parts());
    assert_eq!(m.version(), 4);
    assert_eq!(m.parts(), v3.parts());
    assert_eq!(m.ground(), v3.ground());
    assert_eq!(m.walls(), v3.walls());
    assert_eq!(m.hides(), v3.hides());
}

/// O editor monta um mapa do zero: a porta não leva `tapa` (quem tapa é o tipo com o estado), a altura e o topo
/// do muro chegam pelo `Wall`.
#[test]
fn a_map_from_scratch() {
    let mut parts = small();
    if let Some(w) = parts.walls.first_mut() {
        w.wall = w
            .wall
            .with_heights(0, 120)
            .unwrap_or_else(|_| bad("alturas"));
    }
    if let Some(r) = parts.regions.first_mut() {
        r.slope = Some(Slope::Flat(30));
    }
    // o `hides` da porta é ignorado: a porta fechada tapa
    if let Some(w) = parts.walls.get_mut(1) {
        w.hides = false;
    }
    let m = build(parts.clone());
    assert_eq!(m.version(), 4);
    assert_eq!(m.hides(), &[true, true]);
    assert_eq!(m.walls().first().and_then(Wall::heights), Some((0, 120)));
    assert_eq!(m.openings().len(), 1);
    assert_eq!(
        m.openings().first().map(|o| (o.wall(), o.kind())),
        Some((1, OpeningKind::Door))
    );
    assert_eq!(read(&m.to_json()), m);
    // a janela: barra o passo e não tapa a visão, aberta ou fechada, como no from_json
    if let Some(w) = parts.walls.get_mut(1) {
        w.opening = Some(OpeningPart {
            kind: OpeningKind::Window,
            initial: DoorState::Open,
            secret: false,
            opener: Opener::Master,
            make: DoorMake::usual(OpeningKind::Window),
        });
    }
    assert_eq!(build(parts).hides(), &[true, false]);
}

/// As recusas são as da leitura do `mapa.json`, uma de cada família.
#[test]
fn the_refusals_are_the_reader_s() {
    let with = |f: fn(&mut Parts)| {
        let mut parts = small();
        f(&mut parts);
        err(parts)
    };
    assert_eq!(with(|m| m.name.clear()), MapError::EmptyText);
    assert_eq!(with(|m| m.license.clear()), MapError::EmptyText);
    assert_eq!(with(|m| m.width = 0), MapError::OutOfRange);
    assert_eq!(with(|m| m.height = 32_768), MapError::OutOfRange);
    // o muro fora do mapa
    assert_eq!(
        with(|m| m.walls.push(WallPart {
            wall: wall((0, 0), (2000, 0), 10),
            hides: true,
            opening: None
        })),
        MapError::OutOfRange
    );
    // a região de dois vértices, e a de lados que se cruzam
    assert_eq!(
        with(|m| m.regions.push(RegionPart {
            kind: RegionKind::Floor,
            points: vec![p(0, 0), p(10, 10)],
            slope: None,
            ceiling: None,
        })),
        MapError::DegenerateRegion
    );
    assert_eq!(
        with(|m| m.regions.push(RegionPart {
            kind: RegionKind::Difficult,
            points: vec![p(0, 0), p(100, 100), p(100, 0), p(0, 50)],
            slope: None,
            ceiling: None,
        })),
        MapError::CrossingRegion
    );
    // a altura no terreno difícil
    let mut parts = small();
    parts.regions.push(RegionPart {
        kind: RegionKind::Difficult,
        points: vec![p(0, 0), p(100, 0), p(100, 100)],
        slope: Some(Slope::Flat(10)),
        ceiling: None,
    });
    assert!(Map::from_parts(parts).is_err(), "a altura só vale no piso");
    // a porta secreta aberta e a janela secreta
    let secret = |kind, initial| {
        let mut parts = small();
        if let Some(w) = parts.walls.get_mut(1) {
            w.opening = Some(OpeningPart {
                kind,
                initial,
                secret: true,
                opener: Opener::Master,
                make: DoorMake::usual(OpeningKind::Window),
            });
        }
        err(parts)
    };
    assert_eq!(
        secret(OpeningKind::Door, DoorState::Open),
        MapError::SecretOpening
    );
    assert_eq!(
        secret(OpeningKind::Window, DoorState::Closed),
        MapError::SecretOpening
    );
    // e a porta secreta fechada passa
    let mut parts = small();
    if let Some(w) = parts.walls.get_mut(1) {
        w.opening = Some(OpeningPart {
            kind: OpeningKind::Door,
            initial: DoorState::Closed,
            secret: true,
            opener: Opener::Master,
            make: DoorMake::usual(OpeningKind::Door),
        });
    }
    assert_eq!(
        build(parts).openings().first().map(|o| o.secret()),
        Some(true)
    );
    // mais de 200 aberturas
    let mut parts = small();
    let door = parts.walls.get(1).copied().unwrap_or_else(|| bad("porta"));
    parts.walls.extend(std::iter::repeat_n(door, 200));
    assert_eq!(err(parts), MapError::TooManyOpenings);
}

/// A beira é só `de` e `ate`: a espessura, a base e o topo nela são recusados com o nome do campo, em vez de se
/// perderem na escrita.
#[test]
fn an_edge_with_more_than_its_ends_is_refused() {
    let edge = |e: Wall| {
        let mut parts = small();
        parts.edges = vec![e];
        err(parts)
    };
    assert_eq!(
        edge(wall((100, 100), (300, 100), 10)),
        MapError::EdgeField("espessura")
    );
    let high = |base: i32, top: i32| {
        wall((100, 100), (300, 100), 0)
            .with_heights(base, top)
            .unwrap_or_else(|_| bad("alturas"))
    };
    assert_eq!(edge(high(0, i32::MAX)), MapError::EdgeField("base"));
    assert_eq!(edge(high(i32::MIN, 100)), MapError::EdgeField("topo"));
    assert_eq!(
        MapError::EdgeField("base").to_string(),
        "a beira não tem o campo base"
    );
    build(small());
}

/// A porta secreta ao lado de um muro igual que não tapa é recusada também pelas partes, com o mesmo erro.
#[test]
fn the_parts_refuse_a_secret_door_in_a_see_through_wall() {
    let mut parts = small();
    if let Some(w) = parts.walls.first_mut() {
        w.hides = false;
    }
    if let Some(o) = parts.walls.get_mut(1).and_then(|w| w.opening.as_mut()) {
        o.secret = true;
        o.opener = Opener::Master;
    }
    assert_eq!(
        err(parts.clone()),
        MapError::SecretInSeeThroughWall { wall: 1 }
    );
    if let Some(w) = parts.walls.first_mut() {
        w.hides = true;
    }
    build(parts);
}

proptest! {
    // partes quaisquer: quando aceitas, desmontar e montar de novo dá o mesmo mapa; quando recusadas, o erro é o
    // da leitura do mesmo texto
    #[test]
    fn parts_read_back(
        (w, h) in (4900..=32_767_i32, 4900..=32_767_i32),
        walls in prop::collection::vec((0..=4000_i32, 0..=4000_i32, 0..=4000_i32, 0..=4000_i32, 0..=300_i32, any::<bool>(), 0..6_u8), 0..8),
        rects in prop::collection::vec((0..=4000_i32, 0..=4000_i32, 1..=900_i32, 1..=900_i32, any::<bool>(), -50..=50_i32), 0..4),
    ) {
        let mut parts = small();
        parts.width = w;
        parts.height = h;
        parts.walls.clear();
        parts.edges.clear();
        parts.regions = rects
            .iter()
            .map(|&(x, y, dx, dy, floor, z)| RegionPart {
                kind: if floor { RegionKind::Floor } else { RegionKind::Difficult },
                points: vec![p(x, y), p(x + dx, y), p(x + dx, y + dy), p(x, y + dy)],
                slope: (floor && z != 0).then_some(Slope::Flat(z)),
                ceiling: None,
            })
            .collect();
        for &(ax, ay, bx, by, t, hides, kind) in &walls {
            let Ok(wl) = Wall::new(p(ax, ay), p(bx, by), t) else { continue };
            let opening = match kind {
                0 => Some(OpeningPart { kind: OpeningKind::Door, initial: DoorState::Open, secret: false, opener: Opener::Everyone, make: DoorMake::usual(OpeningKind::Door) }),
                1 => Some(OpeningPart { kind: OpeningKind::Door, initial: DoorState::Closed, secret: true, opener: Opener::Master, make: DoorMake::usual(OpeningKind::Door) }),
                2 => Some(OpeningPart { kind: OpeningKind::Window, initial: DoorState::Closed, secret: false, opener: Opener::Everyone, make: DoorMake::usual(OpeningKind::Window) }),
                _ => None,
            };
            parts.walls.push(WallPart { wall: wl, hides, opening });
        }
        match Map::from_parts(parts) {
            Ok(m) => {
                prop_assert_eq!(m.version(), 4);
                let again = Map::from_parts(m.parts());
                prop_assert_eq!(again.as_ref(), Ok(&m));
                let read = Map::from_json(&m.to_json());
                prop_assert_eq!(read.as_ref(), Ok(&m));
            }
            Err(e) => prop_assert!(matches!(e, GridError::Map(_)), "{e:?}"),
        }
    }
}
