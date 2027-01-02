//! A conferência aponta a parte certa.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_grid::GridError;
use centelha_grid::ground::Slope;
use centelha_grid::map::{DoorState, MapError, ObjectKind, OpeningKind, RegionKind, RegionPart};
use centelha_mapas::check::{Trouble, Warning, check, warnings};
use centelha_mapas::{Drawing, Gap, Part, edit, objects};
use common::{any_drawing, p, plain};
use proptest::prelude::*;

/// Duas salas separadas, sem erro.
fn good() -> Drawing {
    let mut d = Drawing::blank(3000, 2000);
    edit::room(&mut d, p(100, 100), p(700, 600)).unwrap();
    edit::room(&mut d, p(1000, 100), p(1700, 600)).unwrap();
    edit::opening(&mut d, 3, OpeningKind::Door, 200).unwrap();
    edit::opening(&mut d, 3, OpeningKind::Window, 400).unwrap();
    d
}

/// Os erros de um desenho estragado, um a um.
fn found(spoil: impl FnOnce(&mut Drawing)) -> Vec<(Option<Part>, Trouble)> {
    let mut d = good();
    assert_eq!(check(&d).problems, []);
    spoil(&mut d);
    let c = check(&d);
    assert!(c.map.is_none());
    assert!(c.problems.iter().all(|p| p.text().ends_with('.')));
    c.problems.iter().map(|p| (p.part, p.trouble)).collect()
}

fn engine(e: MapError) -> Trouble {
    Trouble::Engine(GridError::Map(e))
}

#[test]
fn each_trouble_is_shown_where_it_is() {
    use Part::{Edge, Region, Wall};
    let region = |points: &[(i32, i32)]| RegionPart {
        kind: RegionKind::Floor,
        points: points.iter().map(|&(x, y)| p(x, y)).collect(),
        slope: None,
        ceiling: None,
    };
    let cross = region(&[(0, 0), (100, 100), (100, 0), (0, 200)]);
    assert_eq!(
        found(|d| d.regions.insert(1, cross)),
        [(Some(Region(1)), engine(MapError::CrossingRegion))]
    );
    let line = region(&[(0, 0), (100, 0)]);
    assert_eq!(
        found(|d| d.regions.push(line)),
        [(Some(Region(2)), engine(MapError::DegenerateRegion))]
    );
    assert_eq!(
        found(|d| d.walls[5].b = d.walls[5].a),
        [(Some(Wall(5)), engine(MapError::DegenerateWall))]
    );
    assert_eq!(
        found(|d| d.walls[2].b = p(3100, 5)),
        [(Some(Wall(2)), engine(MapError::OutOfRange))]
    );
    assert_eq!(
        found(|d| d.walls[2].thickness = -1),
        [(Some(Wall(2)), Trouble::WallShape)]
    );
    assert_eq!(
        found(|d| (d.walls[2].base, d.walls[2].top) = (Some(9), Some(9))),
        [(Some(Wall(2)), Trouble::WallShape)]
    );
    assert_eq!(
        found(|d| d.edges.push((p(1, 1), p(1, 1)))),
        [(Some(Edge(0)), engine(MapError::DegenerateWall))]
    );
    assert_eq!(
        found(|d| d.walls[3].gaps[1].width = 900),
        [(Some(Part::Gap(3, 1)), Trouble::GapOutside)]
    );
    assert_eq!(
        found(|d| d.walls[3].gaps[0].from = -1),
        [(Some(Part::Gap(3, 0)), Trouble::GapOutside)]
    );
    assert_eq!(
        found(|d| d.walls[3].gaps[1].from = 249),
        [(Some(Part::Gap(3, 1)), Trouble::GapOverlap)]
    );
    assert_eq!(
        found(|d| d.width = 0),
        [(None, engine(MapError::OutOfRange))]
    );
    // a terceira está por cima da primeira, mesmo com uma curta no meio
    let long = found(|d| {
        let gap = d.walls[3].gaps[0];
        let gap = |from, width| Gap { from, width, ..gap };
        d.walls[3].gaps = vec![gap(0, 400), gap(100, 50), gap(300, 50)];
    });
    let over = |g| (Some(Part::Gap(3, g)), Trouble::GapOverlap);
    assert_eq!(long, [over(1), over(2)]);
    // os dois ao mesmo tempo, cada um no seu lugar
    let both = found(|d| {
        d.walls[3].gaps[1].from = 240;
        d.walls[5].b = d.walls[5].a;
    });
    assert_eq!(
        both,
        [
            (Some(Part::Gap(3, 1)), Trouble::GapOverlap),
            (Some(Wall(5)), engine(MapError::DegenerateWall))
        ]
    );
}

#[test]
fn the_trouble_of_the_whole_map_has_no_part() {
    let many = found(|d| {
        for i in 0..40 {
            edit::wall(d, &[p(0, 700 + i * 20), p(3000, 700 + i * 20)]).unwrap();
            let w = d.walls.len() - 1;
            d.walls[w].gaps = (0..5)
                .map(|g| Gap {
                    from: g * 200,
                    width: 100,
                    part: plain(OpeningKind::Window),
                })
                .collect();
        }
    });
    assert_eq!(many, [(None, engine(MapError::TooManyOpenings))]);
}

#[test]
fn the_secret_door_in_a_wall_one_sees_through_is_the_one_shown() {
    let secret = |d: &mut Drawing| {
        d.walls[3].gaps[1].part = plain(OpeningKind::Door);
        d.walls[3].gaps[1].part.secret = true;
    };
    // na própria parede
    let own = found(|d| {
        secret(d);
        d.walls[3].hides = false;
    });
    assert!(matches!(own[..], [(Some(Part::Gap(3, 1)), _)]), "{own:?}");
    // na parede que continua, que é outra
    let next = found(|d| {
        secret(d);
        let w = &mut d.walls[3];
        w.gaps[1].from = 400;
        w.hides = true;
        let end = w.b;
        edit::wall(d, &[end, p(end.x(), 0)]).unwrap();
        d.walls.last_mut().unwrap().hides = false;
    });
    assert!(matches!(next[..], [(Some(Part::Gap(3, 1)), _)]), "{next:?}");
}

#[test]
fn an_open_door_with_the_lock_on_is_shown_in_its_wall() {
    let bad = found(|d| {
        d.walls[3].gaps[0].part.make.locked = true;
        d.walls[3].gaps[0].part.initial = DoorState::Open;
    });
    assert_eq!(
        bad,
        [(
            Some(Part::Wall(3)),
            engine(MapError::OpeningField("trancada"))
        )]
    );
}

proptest! {
    /// Sem erro há mapa, e com erro não; e tirar as partes apontadas deixa um desenho que o motor aceita.
    #[test]
    fn without_the_parts_shown_the_drawing_passes(d in any_drawing()) {
        let c = check(&d);
        prop_assert_eq!(c.map.is_some(), c.problems.is_empty());
        let mut d = d;
        for _ in 0..40 {
            let Some(part) = check(&d).problems.first().map(|p| p.part) else { return Ok(()) };
            match part {
                Some(Part::Region(i)) => drop(d.regions.remove(i)),
                Some(Part::Wall(i) | Part::Gap(i, _)) => drop(d.walls.remove(i)),
                Some(Part::Edge(i)) => drop(d.edges.remove(i)),
                Some(Part::Object(i)) => drop(d.objects.remove(i)),
                None => prop_assert!(false, "erro sem lugar: {:?}", check(&d).problems),
            }
        }
        prop_assert!(false, "não acabou");
    }
}

/// O piso na altura do teto, ou acima, tem a frase própria.
#[test]
fn the_floor_over_its_ceiling_says_so() {
    let wrong = |z| found(|d| d.regions[1].ceiling = Some(z));
    for z in [0, -50] {
        assert_eq!(
            wrong(z),
            [(Some(Part::Region(1)), engine(MapError::LowCeiling))]
        );
    }
    let mut d = good();
    d.regions[1].ceiling = Some(0);
    assert!(
        check(&d).problems[0]
            .text()
            .starts_with("O teto deste piso")
    );
}

#[test]
fn a_chink_and_a_wall_off_the_floor_are_warned() {
    let mut d = good();
    assert_eq!(warnings(&d, check(&d).map.as_ref()), []);
    // a ponta a 15 cm do corpo do muro de cima: 15 mais as duas meias espessuras
    edit::wall(&mut d, &[p(400, 135), p(400, 300)]).unwrap();
    assert_eq!(
        warnings(&d, check(&d).map.as_ref()),
        [Warning::Chink { wall: 8, near: 0 }]
    );
    // encostada, não; e a 31 cm já é passagem
    for y in [100, 120, 151] {
        d.walls[8].a = p(400, y);
        assert_eq!(warnings(&d, check(&d).map.as_ref()), [], "{y}");
    }
    d.walls[8].a = p(400, 150);
    assert_eq!(warnings(&d, check(&d).map.as_ref()).len(), 1);
    // dos quatro lados da sala, a fresta de 30 cm avisa, e a de 31 não
    for (from, to) in [
        ((400, 150), (400, 300)),
        ((400, 550), (400, 400)),
        ((150, 300), (300, 300)),
        ((650, 300), (500, 300)),
    ] {
        let (a, b) = (p(from.0, from.1), p(to.0, to.1));
        (d.walls[8].a, d.walls[8].b) = (a, b);
        assert_eq!(warnings(&d, check(&d).map.as_ref()).len(), 1, "{a:?}");
        let inner = |v: i32, to: i32| v + (to - v).signum();
        d.walls[8].a = p(inner(from.0, to.0), inner(from.1, to.1));
        assert_eq!(warnings(&d, check(&d).map.as_ref()), [], "{a:?}");
    }
    // as duas pontas junto do mesmo muro são um aviso só
    (d.walls[8].a, d.walls[8].b) = (p(300, 140), p(500, 140));
    assert_eq!(
        warnings(&d, check(&d).map.as_ref()),
        [Warning::Chink { wall: 8, near: 0 }]
    );
    d.walls.pop();
    edit::wall(&mut d, &[p(2000, 1500), p(2500, 1500)]).unwrap();
    assert_eq!(warnings(&d, check(&d).map.as_ref()), [Warning::OffFloor(8)]);
}

/// O objeto em cima do muro ou no vão da porta se avisa; encostado, não. O combate abre dos dois jeitos.
#[test]
fn an_object_on_a_wall_is_warned() {
    let mut d = good();
    let said = |d: &Drawing| {
        let found = check(d);
        assert!(found.map.is_some());
        let on = |w: &Warning| matches!(w, Warning::ObjectOnWall { .. });
        let all = warnings(d, found.map.as_ref());
        all.into_iter().filter(on).collect::<Vec<_>>()
    };
    // o muro de cima está no y 100, com 20 cm: o corpo acaba no 110
    objects::put(&mut d, ObjectKind::Table, false, p(400, 150)).unwrap();
    assert_eq!(said(&d), []);
    let on = [Warning::ObjectOnWall { object: 0, wall: 0 }];
    for (x, y) in [(400, 145), (400, 100), (400, 60)] {
        d.objects.clear();
        objects::put(&mut d, ObjectKind::Table, false, p(x, y)).unwrap();
        assert_eq!(said(&d), on, "{x}, {y}");
    }
    // o muro inteiro debaixo do objeto, e a ponta do muro que entra nele
    let mut d = Drawing::blank(1000, 1000);
    edit::rect(&mut d, RegionKind::Floor, p(0, 0), p(1000, 1000)).unwrap();
    edit::wall(&mut d, &[p(480, 500), p(520, 500)]).unwrap();
    objects::put(&mut d, ObjectKind::OakTable, false, p(500, 500)).unwrap();
    assert_eq!(said(&d), on);
    d.walls[0].b = p(900, 500);
    assert_eq!(said(&d), on);
    // só a ponta encosta demais, e pode ser qualquer uma das duas
    d.walls[0].a = p(605, 500);
    assert_eq!(said(&d), on);
    (d.walls[0].a, d.walls[0].b) = (d.walls[0].b, d.walls[0].a);
    assert_eq!(said(&d), on);
    (d.walls[0].a, d.walls[0].b) = (p(620, 500), p(900, 500));
    assert_eq!(said(&d), []);
}

/// O aviso do teto baixo: o muro com topo, o objeto e o piso mais alto. Na altura exata não há aviso do muro nem do objeto, e com
/// aviso o combate abre do mesmo jeito.
#[test]
fn a_low_ceiling_is_warned() {
    let said = |d: &Drawing| {
        let found = check(d);
        assert!(found.map.is_some(), "{:?}", found.problems);
        let other = |w: &Warning| matches!(w, Warning::Chink { .. } | Warning::OffFloor(_));
        let mut all = warnings(d, found.map.as_ref());
        all.retain(|w| !other(w));
        all
    };
    let d = good();
    assert_eq!((d.regions[0].ceiling, said(&d)), (Some(300), vec![]));

    // o muro: o de fora da sala, o da divisa e o curto no meio
    let wall = |d: &Drawing, a, b, top| {
        let mut d = d.clone();
        edit::wall(&mut d, &[a, b]).unwrap();
        d.walls.last_mut().unwrap().top = Some(top);
        said(&d)
    };
    let over = [Warning::WallOverCeiling(8)];
    for (a, b) in [
        (p(200, 300), p(600, 300)),
        (p(400, 300), p(400, 320)),
        (p(300, 200), p(500, 400)),
    ] {
        assert_eq!(wall(&d, a, b, 300), [], "{a:?}");
        assert_eq!(wall(&d, a, b, 301), over, "{a:?}");
    }
    // só uma ponta debaixo do teto
    assert_eq!(wall(&d, p(600, 400), p(1000, 400), 301), over);
    // fora da sala não há teto
    assert_eq!(wall(&d, p(750, 300), p(950, 300), 900), []);
    // dos dois lados da divisa: cada sala tem o seu
    for (left, right) in [(300, 400), (400, 300)] {
        let mut d = Drawing::blank(3000, 2000);
        edit::room(&mut d, p(100, 100), p(700, 600)).unwrap();
        edit::rect(&mut d, RegionKind::Floor, p(700, 100), p(1200, 600)).unwrap();
        (d.regions[0].ceiling, d.regions[1].ceiling) = (Some(left), Some(right));
        d.walls[1].top = Some(350);
        assert_eq!(said(&d), [Warning::WallOverCeiling(1)], "{left}");
        // o que fica todo na sala mais alta, rente à divisa e na altura do teto dela, não passa dele
        d.walls[1].top = None;
        edit::wall(&mut d, &[p(712, 300), p(712, 500)]).unwrap();
        d.walls[4].top = Some(400);
        let over = [Warning::WallOverCeiling(4)];
        assert_eq!(said(&d), if right == 400 { &[][..] } else { &over[..] });
    }

    // o objeto: em cima do estrado, a altura dele conta do estrado
    let mut low = d.clone();
    objects::put(&mut low, ObjectKind::Shelf, false, p(400, 350)).unwrap();
    let height = low.objects[0].height;
    low.regions[0].ceiling = Some(height);
    assert_eq!(said(&low), []);
    low.regions[0].ceiling = Some(height - 1);
    assert_eq!(said(&low), [Warning::ObjectOverCeiling(0)]);
    low.regions[0].ceiling = Some(height + 99);
    assert_eq!(said(&low), []);
    let stage = edit::level(&mut low, p(300, 250), p(500, 450)).unwrap();
    assert_eq!(said(&low), [Warning::ObjectOverCeiling(0)]);

    // outro piso: o nível dentro da sala, e a sala inteira dentro dele
    let level = |a, b, z| {
        let mut d = d.clone();
        let part = edit::level(&mut d, a, b).unwrap();
        edit::set_slope(&mut d, part, Some(Slope::Flat(z))).unwrap();
        said(&d)
    };
    let under = |region| Warning::CeilingUnderFloor { region, floor: 2 };
    assert_eq!(stage, Part::Region(2));
    for (a, b) in [
        (p(200, 200), p(300, 300)),
        (p(600, 50), p(800, 900)),
        (p(50, 50), p(750, 650)),
    ] {
        assert_eq!(level(a, b, 299), [], "{a:?}");
        assert_eq!(level(a, b, 300), [under(0)], "{a:?}");
    }
    assert_eq!(level(p(0, 0), p(2000, 900), 300), [under(0), under(1)]);
    // encostado na sala por fora, não está debaixo do teto dela
    assert_eq!(level(p(700, 100), p(1000, 600), 500), []);
    // e com um teto próprio, o que vale é o dele
    let mut own = d.clone();
    let part = edit::level(&mut own, p(200, 200), p(400, 400)).unwrap();
    edit::set_slope(&mut own, part, Some(Slope::Flat(300))).unwrap();
    own.regions[2].ceiling = Some(600);
    assert_eq!(said(&own), []);

    // com o mapa por acertar, não há o que dizer do teto
    assert_eq!(warnings(&low, None), []);
}
