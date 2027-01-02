//! Os mapas de teste e os desenhos ao acaso.

#![allow(dead_code, reason = "cada arquivo de teste usa uma parte")]

use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{
    DoorMake, DoorState, Material, Object, ObjectKind, Opener, OpeningKind, OpeningPart,
    RegionKind, RegionPart, Toughness,
};
use centelha_mapas::guide::{FileId, PLACE_MAX, SCALE_MAX};
use centelha_mapas::{Drawing, DrawnWall, Gap, Guide, Part, check};
use proptest::prelude::*;

/// Os mapas prontos da mesa e os de teste do motor, que têm feitio de porta, alturas e objetos.
pub(crate) const MAPS: [(&str, &str); 42] = [
    (
        "sala",
        include_str!("../../../centelha-web/art/grid/mapas/sala-com-porta.json"),
    ),
    (
        "corredor",
        include_str!("../../../centelha-web/art/grid/mapas/corredor-com-duas-salas.json"),
    ),
    (
        "campo",
        include_str!("../../../centelha-web/art/grid/mapas/terreno-aberto.json"),
    ),
    (
        "taverna",
        include_str!("../../../centelha-web/art/grid/mapas/taverna.json"),
    ),
    (
        "galeria",
        include_str!("../../../centelha-web/art/grid/mapas/salao-com-galeria.json"),
    ),
    (
        "ponte",
        include_str!("../../../centelha-web/art/grid/mapas/ponte-sobre-o-fosso.json"),
    ),
    (
        "clareira",
        include_str!("../../../centelha-web/art/grid/mapas/clareira-na-floresta.json"),
    ),
    (
        "floresta",
        include_str!("../../../centelha-web/art/grid/mapas/floresta-fechada.json"),
    ),
    (
        "planicie",
        include_str!("../../../centelha-web/art/grid/mapas/planicie-com-colinas.json"),
    ),
    (
        "pantano",
        include_str!("../../../centelha-web/art/grid/mapas/pantano.json"),
    ),
    (
        "vau",
        include_str!("../../../centelha-web/art/grid/mapas/vau-do-rio.json"),
    ),
    (
        "praca",
        include_str!("../../../centelha-web/art/grid/mapas/praca-do-mercado.json"),
    ),
    (
        "beco",
        include_str!("../../../centelha-web/art/grid/mapas/beco-e-telhados.json"),
    ),
    (
        "portao",
        include_str!("../../../centelha-web/art/grid/mapas/portao-da-muralha.json"),
    ),
    (
        "cais",
        include_str!("../../../centelha-web/art/grid/mapas/cais-do-porto.json"),
    ),
    (
        "cemiterio",
        include_str!("../../../centelha-web/art/grid/mapas/cemiterio.json"),
    ),
    (
        "cripta",
        include_str!("../../../centelha-web/art/grid/mapas/cripta.json"),
    ),
    (
        "celas",
        include_str!("../../../centelha-web/art/grid/mapas/celas-da-prisao.json"),
    ),
    (
        "templo",
        include_str!("../../../centelha-web/art/grid/mapas/templo-subterraneo.json"),
    ),
    (
        "esgoto",
        include_str!("../../../centelha-web/art/grid/mapas/esgoto.json"),
    ),
    (
        "caverna",
        include_str!("../../../centelha-web/art/grid/mapas/caverna.json"),
    ),
    (
        "acampamento",
        include_str!("../../../centelha-web/art/grid/mapas/acampamento-na-estrada.json"),
    ),
    (
        "fazenda",
        include_str!("../../../centelha-web/art/grid/mapas/fazenda-com-celeiro.json"),
    ),
    (
        "patio",
        include_str!("../../../centelha-web/art/grid/mapas/patio-do-castelo.json"),
    ),
    (
        "desfiladeiro",
        include_str!("../../../centelha-web/art/grid/mapas/desfiladeiro.json"),
    ),
    (
        "praia",
        include_str!("../../../centelha-web/art/grid/mapas/praia-com-rochedos.json"),
    ),
    (
        "navio",
        include_str!("../../../centelha-web/art/grid/mapas/conves-de-um-navio.json"),
    ),
    (
        "arena",
        include_str!("../../../centelha-web/art/grid/mapas/arena.json"),
    ),
    (
        "mina",
        include_str!("../../../centelha-web/art/grid/mapas/mina-abandonada.json"),
    ),
    (
        "ruinas",
        include_str!("../../../centelha-web/art/grid/mapas/ruinas-na-mata.json"),
    ),
    (
        "passo",
        include_str!("../../../centelha-web/art/grid/mapas/passo-da-montanha.json"),
    ),
    (
        "torre",
        include_str!("../../../centelha-web/art/grid/mapas/torre-em-ruinas.json"),
    ),
    (
        "trono",
        include_str!("../../../centelha-web/art/grid/mapas/salao-do-trono.json"),
    ),
    (
        "biblioteca",
        include_str!("../../../centelha-web/art/grid/mapas/biblioteca.json"),
    ),
    (
        "aldeia",
        include_str!("../../../centelha-web/art/grid/mapas/aldeia.json"),
    ),
    (
        "oasis",
        include_str!("../../../centelha-web/art/grid/mapas/oasis-no-deserto.json"),
    ),
    (
        "lago",
        include_str!("../../../centelha-web/art/grid/mapas/lago-gelado.json"),
    ),
    (
        "labirinto",
        include_str!("../../../centelha-web/art/grid/mapas/labirinto.json"),
    ),
    (
        "mesa",
        include_str!("../../../centelha-grid/tests/fixtures/mesa/mapa.json"),
    ),
    (
        "chao",
        include_str!("../../../centelha-grid/tests/fixtures/mesa/mapa-chao.json"),
    ),
    (
        "canto",
        include_str!("../../../centelha-grid/tests/fixtures/mesa/mapa-canto.json"),
    ),
    (
        "objetos",
        include_str!("../../../centelha-grid/tests/fixtures/mesa/mapa-objetos.json"),
    ),
];
/// Quantos dos primeiros são os prontos.
pub(crate) const READY: usize = 38;

pub(crate) fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap()
}

pub(crate) fn plain(kind: OpeningKind) -> OpeningPart {
    OpeningPart {
        kind,
        initial: DoorState::Closed,
        secret: false,
        opener: Opener::Everyone,
        make: DoorMake::usual(kind),
    }
}

pub(crate) fn any_point() -> impl Strategy<Value = Point> {
    (0..=3000, 0..=2000).prop_map(|(x, y)| p(x, y))
}

fn own() -> impl Strategy<Value = Option<Toughness>> {
    prop::option::of(
        (0..50u32, 1..200u32).prop_map(|(absorption, life)| Toughness { absorption, life }),
    )
}

pub(crate) fn any_part() -> impl Strategy<Value = OpeningPart> {
    let flags = (
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
        any::<bool>(),
    );
    (flags, 0..6usize, own()).prop_map(|((door, open, secret, all, locked, key), m, own)| {
        let kind = if door {
            OpeningKind::Door
        } else {
            OpeningKind::Window
        };
        OpeningPart {
            kind,
            initial: if open {
                DoorState::Open
            } else {
                DoorState::Closed
            },
            secret: secret && door && !open,
            opener: if all {
                Opener::Everyone
            } else {
                Opener::Master
            },
            make: DoorMake {
                material: Material::ALL[m],
                own,
                locked: locked && !open,
                key,
            },
        }
    })
}

/// Um muro com aberturas que cabem: cada par (espaço antes, largura) entra enquanto há muro.
pub(crate) fn any_wall() -> impl Strategy<Value = DrawnWall> {
    let gaps = prop::collection::vec((0..300i32, 2..200i32, any_part()), 0..4);
    let heights = (prop::option::of(-300..0i32), prop::option::of(1..400i32));
    (any_point(), any_point(), 0..60i32, heights, gaps)
        .prop_filter("com comprimento", |(a, b, ..)| a != b)
        .prop_map(|(a, b, thickness, (base, top), list)| {
            let mut w = DrawnWall {
                a,
                b,
                thickness,
                base,
                top,
                hides: true,
                gaps: Vec::new(),
            };
            let mut from = 0;
            for (space, width, part) in list {
                let gap = Gap {
                    from: from + space,
                    width,
                    part,
                };
                if w.holds(&gap) {
                    from = gap.end();
                    w.gaps.push(gap);
                }
            }
            w
        })
}

fn any_slope() -> impl Strategy<Value = Option<Slope>> {
    prop_oneof![
        Just(None),
        (-500..500i32).prop_map(|z| Some(Slope::Flat(z))),
        (any_point(), any_point(), -500..500i32, -500..500i32).prop_map(
            |(from, to, z_from, z_to)| Some(Slope::Ramp {
                from,
                z_from,
                to,
                z_to
            })
        ),
    ]
}

/// Uma imagem qualquer, dentro dos limites.
pub(crate) fn any_guide() -> impl Strategy<Value = Guide> {
    (
        any::<u128>(),
        -PLACE_MAX..=PLACE_MAX,
        -PLACE_MAX..=PLACE_MAX,
        1..=SCALE_MAX,
    )
        .prop_map(|(id, x, y, scale)| {
            let hex = format!("{id:032x}");
            let cut = [0..8, 8..12, 12..16, 16..20, 20..32].map(|r| hex[r].to_owned());
            let file = FileId::read(&cut.join("-")).expect("um uuid");
            Guide::new(file, (x, y), scale).expect("dentro dos limites")
        })
}

/// Um desenho qualquer, também o que não passa no motor.
pub(crate) fn any_drawing() -> impl Strategy<Value = Drawing> {
    let region = (
        any::<bool>(),
        prop::collection::vec(any_point(), 0..6),
        any_slope(),
        prop::option::of(-300..900i32),
    )
        .prop_map(|(floor, points, slope, ceiling)| RegionPart {
            kind: if floor {
                RegionKind::Floor
            } else {
                RegionKind::Difficult
            },
            points,
            slope,
            ceiling,
        });
    let object = (
        0..8usize,
        prop::collection::vec(any_point(), 0..6),
        1..300i32,
        prop::option::of(1..500u32),
        own(),
    )
        .prop_map(|(k, outline, height, own_weight, own)| Object {
            kind: ObjectKind::ALL[k],
            outline,
            height,
            own_weight,
            own,
        });
    (
        prop::option::of(".{0,12}"),
        prop::option::of(".{0,12}"),
        prop::collection::vec(region, 0..4),
        prop::collection::vec(any_wall(), 0..5),
        prop::collection::vec((any_point(), any_point()), 0..3),
        prop::collection::vec(object, 0..3),
        prop::option::of(any_guide()),
    )
        .prop_map(
            |(source, license, regions, walls, edges, objects, guide)| Drawing {
                width: 3000,
                height: 2000,
                source,
                license,
                regions,
                walls,
                edges,
                objects,
                guide,
            },
        )
}

/// O desenho sem as partes que a conferência aponta.
pub(crate) fn without_problems(mut d: Drawing) -> Drawing {
    while let Some(problem) = check(&d).problems.first() {
        match problem.part.expect("o erro tem lugar") {
            Part::Region(i) => drop(d.regions.remove(i)),
            Part::Wall(i) | Part::Gap(i, _) => drop(d.walls.remove(i)),
            Part::Edge(i) => drop(d.edges.remove(i)),
            Part::Object(i) => drop(d.objects.remove(i)),
        }
    }
    d
}
