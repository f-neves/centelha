//! As ferramentas, o encaixe e o desfazer.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{DoorState, ObjectKind, OpeningKind, RegionKind, Toughness};
use centelha_mapas::check::{self, check};
use centelha_mapas::edit::{self, Chosen, Refusal};
use centelha_mapas::editor::STEPS;
use centelha_mapas::file::{self, Opened};
use centelha_mapas::snap::{To, snap};
use centelha_mapas::{Drawing, Editor, Gap, Part, hit, make, objects};
use common::{MAPS, p};
use proptest::prelude::*;

fn house() -> Drawing {
    let mut d = Drawing::blank(2000, 1500);
    edit::room(&mut d, p(500, 200), p(1200, 800)).unwrap();
    edit::opening(&mut d, 0, OpeningKind::Door, 200).unwrap();
    edit::opening(&mut d, 0, OpeningKind::Window, 500).unwrap();
    d
}

fn open(d: Drawing) -> Editor {
    Editor::open(Opened {
        name: None,
        drawing: d,
        locked: false,
    })
}

fn all(d: &Drawing) -> Chosen {
    (0..d.regions.len())
        .map(Part::Region)
        .chain((0..d.walls.len()).map(Part::Wall))
        .collect()
}

/// Uma ferramenta ao acaso, também a que se recusa.
#[derive(Debug, Clone)]
enum Tool {
    Room([i32; 4]),
    Wall([i32; 4]),
    Floor([i32; 4]),
    Open(usize, bool, i32),
    Slide(usize, usize, i32, i32),
    Shift(Vec<usize>, i32, i32),
    Turn(Vec<usize>),
    Copy(Vec<usize>, i32, i32),
    Remove(Vec<usize>, Option<(usize, usize)>),
    Vertex(bool, usize, usize, i32, i32),
    Put(usize, bool, i32, i32),
    Objects(usize, u8, i32, i32),
}

fn tool() -> impl Strategy<Value = Tool> {
    let c = || [0..2100i32, 0..1600i32, 0..2100i32, 0..1600i32];
    let some = || prop::collection::vec(0..8usize, 0..4);
    prop_oneof![
        c().prop_map(Tool::Room),
        c().prop_map(Tool::Wall),
        c().prop_map(Tool::Floor),
        (0..9usize, any::<bool>(), -50..1500i32).prop_map(|(w, k, a)| Tool::Open(w, k, a)),
        (0..9usize, 0..3usize, -50..900i32, 0..300i32)
            .prop_map(|(w, g, f, l)| Tool::Slide(w, g, f, l)),
        (some(), -300..300i32, -300..300i32).prop_map(|(s, x, y)| Tool::Shift(s, x, y)),
        some().prop_map(Tool::Turn),
        (some(), -300..300i32, -300..300i32).prop_map(|(s, x, y)| Tool::Copy(s, x, y)),
        (some(), prop::option::of((0..8usize, 0..3usize))).prop_map(|(s, g)| Tool::Remove(s, g)),
        (any::<bool>(), 0..9usize, 0..5usize, 0..2100i32, 0..1600i32)
            .prop_map(|(r, i, w, x, y)| Tool::Vertex(r, i, w, x, y)),
        (0..8usize, any::<bool>(), 0..2100i32, 0..1600i32)
            .prop_map(|(k, t, x, y)| Tool::Put(k, t, x, y)),
        (0..4usize, 0..4u8, -400..400i32, -400..400i32)
            .prop_map(|(i, w, x, y)| Tool::Objects(i, w, x, y)),
    ]
}

/// Os pares viram pisos, os ímpares muros.
fn chosen(list: &[usize]) -> Chosen {
    list.iter()
        .map(|&i| {
            if i % 2 == 0 {
                Part::Region(i / 2)
            } else {
                Part::Wall(i / 2)
            }
        })
        .collect()
}

fn run(d: &mut Drawing, t: &Tool) -> Result<(), Refusal> {
    match t {
        Tool::Room([a, b, c, e]) => edit::room(d, p(*a, *b), p(*c, *e)).map(drop),
        Tool::Wall([a, b, c, e]) => edit::wall(d, &[p(*a, *b), p(*c, *e)]).map(drop),
        Tool::Floor([a, b, c, e]) => {
            edit::rect(d, RegionKind::Difficult, p(*a, *b), p(*c, *e)).map(drop)
        }
        Tool::Open(w, door, at) => {
            let kind = if *door {
                OpeningKind::Door
            } else {
                OpeningKind::Window
            };
            edit::opening(d, *w, kind, *at).map(drop)
        }
        Tool::Slide(w, g, from, width) => {
            let Some(gap) = d.walls.get(*w).and_then(|w| w.gaps.get(*g)).copied() else {
                return Err(Refusal::Missing);
            };
            edit::set_opening(
                d,
                *w,
                *g,
                Gap {
                    from: *from,
                    width: *width,
                    ..gap
                },
            )
            .map(drop)
        }
        Tool::Shift(s, x, y) => edit::shift(d, &chosen(s), *x, *y),
        Tool::Turn(s) => {
            let s = chosen(s);
            let pivot = edit::middle(d, &s).ok_or(Refusal::Missing)?;
            edit::turn(d, &s, pivot)
        }
        Tool::Copy(s, x, y) => edit::copy(d, &chosen(s), *x, *y).map(drop),
        Tool::Remove(s, g) => {
            let mut s = chosen(s);
            s.extend(g.map(|(w, g)| Part::Gap(w, g)));
            edit::remove(d, &s)
        }
        Tool::Vertex(r, i, w, x, y) => edit::vertex(
            d,
            if *r { Part::Region(*i) } else { Part::Wall(*i) },
            *w,
            p(*x, *y),
        ),
        Tool::Put(k, t, x, y) => objects::put(d, ObjectKind::ALL[*k], *t, p(*x, *y)).map(drop),
        Tool::Objects(i, what, x, y) => {
            let one = Chosen::from([Part::Object(*i)]);
            match what {
                0 => edit::shift(d, &one, *x, *y),
                1 => edit::copy(d, &one, *x, *y).map(drop),
                2 => edit::remove(d, &one),
                _ => {
                    let pivot = edit::middle(d, &one).ok_or(Refusal::Missing)?;
                    edit::turn(d, &one, pivot)
                }
            }
        }
    }
}

proptest! {
    /// Desfeita inteira, a sequência volta ao começo; refeita, ao fim. As aberturas ficam em ordem, no muro e sem se cobrir, e a
    /// recusa não muda nada.
    #[test]
    fn undone_to_the_start_and_redone_to_the_end(tools in prop::collection::vec(tool(), 0..40)) {
        let mut e = open(house());
        let mut steps = 0;
        for t in &tools {
            let before = e.drawing().clone();
            let r = e.edit(|d| run(d, t));
            if r.is_err() {
                prop_assert_eq!(e.drawing(), &before);
            }
            steps += usize::from(e.drawing() != &before);
            for (i, w) in e.drawing().walls.iter().enumerate() {
                let mut end = 0;
                for g in &w.gaps {
                    prop_assert!(w.holds(g) && g.from >= end, "muro {} depois de {:?}", i, t);
                    end = g.end();
                }
            }
        }
        let last = e.drawing().clone();
        prop_assert_eq!(e.dirty(), last != house());
        for _ in 0..steps {
            prop_assert!(e.undo());
        }
        prop_assert!(!e.undo());
        prop_assert_eq!(e.drawing(), &house());
        prop_assert!(!e.dirty());
        while e.redo() {}
        prop_assert_eq!(e.drawing(), &last);
    }
}

#[test]
fn a_new_step_drops_what_was_undone_and_the_oldest_step_goes_away() {
    let mut e = open(house());
    for i in 0..3 {
        e.edit(|d| edit::shift(d, &all(d), 10 + i, 0)).unwrap();
    }
    assert!(e.undo());
    assert_eq!(e.steps(), (true, true));
    // o passo que não muda nada não conta
    e.edit(|d| edit::shift(d, &all(d), 0, 0)).unwrap();
    assert_eq!(e.steps(), (true, true));
    e.edit(|d| edit::shift(d, &all(d), 1, 1)).unwrap();
    assert_eq!(e.steps(), (true, false));
    for i in 0..150 {
        e.edit(|d| edit::shift(d, &all(d), if i % 2 == 0 { 1 } else { -1 }, 0))
            .unwrap();
    }
    let mut n = 0;
    while e.undo() {
        n += 1;
    }
    assert_eq!(n, STEPS);
}

#[test]
fn what_changes_while_it_saves_is_still_to_save() {
    let mut e = open(house());
    e.edit(|d| edit::shift(d, &all(d), 10, 0)).unwrap();
    let sent = e.text().unwrap();
    e.edit(|d| edit::shift(d, &all(d), 10, 0)).unwrap();
    e.stored(&sent);
    assert!(e.dirty());
    assert!(e.undo());
    assert!(!e.dirty());
    assert_eq!(file::read(&sent).unwrap().drawing, *e.drawing());
}

#[test]
fn the_room_has_full_corners_and_stays_on_the_map() {
    let d = house();
    let ends: Vec<_> = d
        .walls
        .iter()
        .map(|w| [w.a.x(), w.a.y(), w.b.x(), w.b.y()])
        .collect();
    assert_eq!(
        ends,
        [
            [490, 200, 1210, 200],
            [1200, 200, 1200, 800],
            [1210, 800, 490, 800],
            [500, 800, 500, 200]
        ]
    );
    let mut d = Drawing::blank(700, 600);
    edit::room(&mut d, p(0, 0), p(700, 600)).unwrap();
    assert!(check(&d).problems.is_empty());
    assert_eq!(
        edit::room(&mut d, p(0, 0), p(49, 600)),
        Err(Refusal::TooSmall)
    );
    assert_eq!(
        edit::room(&mut d, p(0, 0), p(701, 600)),
        Err(Refusal::OffMap)
    );
}

#[test]
fn an_opening_stays_on_its_wall_and_off_the_others() {
    let mut d = house();
    let put = |d: &mut Drawing, at| edit::opening(d, 0, OpeningKind::Door, at);
    assert_eq!(put(&mut d, 200), Err(Refusal::Taken));
    assert_eq!(put(&mut d, 101), Err(Refusal::Taken));
    // perto da ponta, encosta nela; e uma ao lado da outra pode
    assert_eq!(put(&mut d, 10), Ok(Part::Gap(0, 0)));
    assert_eq!((d.walls[0].gaps[0].from, d.walls[0].gaps[1].from), (0, 150));
    assert_eq!(put(&mut d, 300), Ok(Part::Gap(0, 2)));
    assert_eq!(put(&mut d, 5000), Ok(Part::Gap(0, 4)));
    assert_eq!(d.walls[0].gaps[4].end(), 720);
    // no muro curto ela tem a largura dele, e no mais curto não cabe
    edit::wall(&mut d, &[p(100, 100), p(160, 100), p(160, 129)]).unwrap();
    edit::opening(&mut d, 4, OpeningKind::Window, 30).unwrap();
    assert_eq!(d.walls[4].gaps[0].width, 60);
    assert_eq!(
        edit::opening(&mut d, 5, OpeningKind::Door, 10),
        Err(Refusal::NoRoom)
    );
    assert!(check(&d).problems.is_empty());
}

#[test]
fn an_opened_door_is_unlocked_and_never_turns_secret() {
    let mut d = house();
    let mut g = d.walls[0].gaps[0];
    g.part.make.locked = true;
    edit::set_opening(&mut d, 0, 0, g).unwrap();
    assert!(d.walls[0].gaps[0].part.make.locked);
    g.part.initial = DoorState::Open;
    edit::set_opening(&mut d, 0, 0, g).unwrap();
    assert!(!d.walls[0].gaps[0].part.make.locked);
    assert!(check(&d).problems.is_empty());
    // só a porta fechada se esconde
    let mut secret = g;
    secret.part.secret = true;
    assert_eq!(
        edit::set_opening(&mut d, 0, 0, secret),
        Err(Refusal::SecretOpen)
    );
    secret.part.initial = DoorState::Closed;
    edit::set_opening(&mut d.clone(), 0, 0, secret).unwrap();
    secret.part.kind = OpeningKind::Window;
    assert_eq!(
        edit::set_opening(&mut d, 0, 0, secret),
        Err(Refusal::SecretOpen)
    );
    assert_eq!(
        edit::set_opening(&mut d, 0, 0, Gap { width: 29, ..g }),
        Err(Refusal::TooSmall)
    );
}

#[test]
fn the_openings_keep_their_place_when_the_other_end_moves() {
    let mut d = house();
    let was = d.walls[0].clone();
    edit::vertex(&mut d, Part::Wall(0), 0, p(390, 200)).unwrap();
    let now = &d.walls[0];
    for (g, o) in now.gaps.iter().zip(&was.gaps) {
        assert_eq!(now.at(g.from), was.at(o.from));
        assert_eq!(now.at(g.end()), was.at(o.end()));
    }
    edit::vertex(&mut d, Part::Wall(0), 1, p(1100, 200)).unwrap();
    assert_eq!(
        d.walls[0].at(d.walls[0].gaps[0].from),
        was.at(was.gaps[0].from)
    );
    // e o muro não encolhe por cima delas
    assert_eq!(
        edit::vertex(&mut d, Part::Wall(0), 0, p(700, 200)),
        Err(Refusal::NoRoom)
    );
}

#[test]
fn four_turns_are_none_and_the_copy_takes_the_openings() {
    let was = house();
    let mut d = was.clone();
    let pivot = edit::middle(&d, &all(&d)).unwrap();
    assert_eq!(pivot, p(850, 500));
    edit::turn(&mut d, &all(&was), pivot).unwrap();
    // do eixo x para o y: o canto de cima à esquerda vai para cima à direita
    assert_eq!(d.regions[0].points[0], p(1150, 150));
    for _ in 0..3 {
        edit::turn(&mut d, &all(&was), pivot).unwrap();
    }
    assert_eq!(d, was);
    let made = edit::copy(&mut d, &all(&was), 700, 600).unwrap();
    assert_eq!(made.len(), 5);
    assert_eq!(d.walls[4].gaps, was.walls[0].gaps);
    assert_eq!(d.walls[4].a, p(1190, 800));
    assert_eq!(d.walls[..4], was.walls[..]);
}

/// Mover, girar, copiar e apagar valem para todo objeto dos mapas, também o de contorno próprio.
#[test]
fn every_object_moves_turns_copies_and_goes_away() {
    for (name, text) in MAPS {
        let (_, was) = make::from_map_text(text).unwrap();
        for i in 0..was.objects.len() {
            let (mut d, one) = (was.clone(), Chosen::from([Part::Object(i)]));
            edit::shift(&mut d, &one, 3, -2).unwrap();
            let on = |q: &Point| p(q.x() + 3, q.y() - 2);
            let moved: Vec<Point> = was.objects[i].outline.iter().map(on).collect();
            assert_eq!(d.objects[i].outline, moved, "{name}");
            edit::shift(&mut d, &one, -3, 2).unwrap();
            assert_eq!(d, was);
            let pivot = edit::middle(&d, &one).unwrap();
            edit::turn(&mut d, &one, pivot).unwrap();
            assert!(check(&d).map.is_some(), "{name}: girado");
            for _ in 0..3 {
                edit::turn(&mut d, &one, pivot).unwrap();
            }
            assert_eq!(d, was, "{name}: quatro quartos");
            assert_eq!(
                edit::shift(&mut d.clone(), &one, -5000, 0),
                Err(Refusal::OffMap)
            );
            assert_eq!(
                edit::vertex(&mut d, Part::Object(i), 0, p(1, 1)),
                Err(Refusal::Missing)
            );
            let made = edit::copy(&mut d, &one, 1, 1).unwrap();
            assert_eq!(made, Chosen::from([Part::Object(was.objects.len())]));
            assert_eq!(d.objects[i], was.objects[i]);
            edit::remove(&mut d, &made).unwrap();
            assert_eq!(d, was);
            edit::remove(&mut d, &one).unwrap();
            assert_eq!(d.objects.len() + 1, was.objects.len());
            assert!(!d.objects.contains(&was.objects[i]));
        }
    }
}

/// Todo tipo nasce com a medida de costume, passa no motor e chega inteiro ao texto do combate.
#[test]
fn every_kind_is_born_with_its_size_and_reaches_the_combat() {
    for kind in ObjectKind::ALL {
        for turned in [false, true] {
            let mut d = house();
            let made = objects::put(&mut d, kind, turned, p(800, 500)).unwrap();
            assert_eq!(made, Part::Object(0));
            let (w, h, height) = objects::usual(kind);
            let (w, h) = if turned { (h, w) } else { (w, h) };
            let o = d.objects[0].clone();
            assert_eq!((objects::size(&o), o.height), (Some((w, h)), height));
            assert_eq!(objects::middle(&o), Some(p(800, 500)));
            assert_eq!((o.own, o.own_weight), (None, None));
            let sides = if kind == ObjectKind::Barrel { 8 } else { 4 };
            assert_eq!(o.outline.len(), sides);
            let map = check(&d).map.unwrap();
            assert_eq!(map.objects(), std::slice::from_ref(&o));
            let text = make::combat_text(&d).unwrap();
            assert_eq!(make::from_map_text(&text).unwrap().1.objects, [o]);
            // no canto, encosta na borda
            let corner = objects::put(&mut d, kind, turned, p(2000, 0)).unwrap();
            assert_eq!(corner, Part::Object(1));
            assert_eq!(
                objects::middle(&d.objects[1]),
                Some(p(2000 - w + w / 2, h / 2))
            );
            assert!(check(&d).map.is_some());
        }
    }
    let mut small = Drawing::blank(100, 100);
    let was = small.clone();
    for turned in [false, true] {
        let r = objects::put(&mut small, ObjectKind::Table, turned, p(50, 50));
        assert_eq!(r, Err(Refusal::OffMap));
    }
    assert_eq!(small, was);
}

#[test]
fn an_object_changes_its_size_height_and_kind() {
    let mut d = house();
    objects::put(&mut d, ObjectKind::Table, true, p(800, 500)).unwrap();
    let table = d.objects[0].clone();
    let big = objects::resized(&table, (1000, 10)).unwrap();
    assert_eq!(objects::size(&big), Some((1000, 10)));
    assert_eq!(objects::middle(&big), Some(p(800, 500)));
    for bad in [(1001, 80), (80, 1001), (9, 80), (80, 9)] {
        assert_eq!(objects::resized(&table, bad), Err(Refusal::ObjectSize));
    }
    assert_eq!(objects::raised(&table, 1000).unwrap().height, 1000);
    assert_eq!(objects::raised(&table, 1).unwrap().height, 1);
    for bad in [0, 1001] {
        assert_eq!(objects::raised(&table, bad), Err(Refusal::ObjectSize));
    }
    // a medida de costume segue o tipo, no mesmo sentido
    let crated = objects::retyped(&table, ObjectKind::Crate).unwrap();
    assert_eq!(
        (objects::size(&crated), crated.height),
        (Some((60, 80)), 60)
    );
    // a escolhida fica, e os números próprios se vão
    let mut own = objects::raised(&big, 70).unwrap();
    own.own_weight = Some(7);
    own.own = Some(Toughness {
        absorption: 1,
        life: 2,
    });
    let barrel = objects::retyped(&own, ObjectKind::Barrel).unwrap();
    assert_eq!(
        (objects::size(&barrel), barrel.height),
        (Some((1000, 10)), 70)
    );
    assert_eq!((barrel.own, barrel.own_weight), (None, None));
    // o contorno próprio fica como veio, e não tem medida
    let mut odd = own.clone();
    odd.outline = vec![p(700, 400), p(800, 400), p(700, 500)];
    assert_eq!(objects::size(&odd), None);
    let odd_chest = objects::retyped(&odd, ObjectKind::BoundChest).unwrap();
    assert_eq!(odd_chest.outline, odd.outline);
    // só entra o que cabe no mapa
    objects::set(&mut d, 0, big.clone()).unwrap();
    assert_eq!(d.objects, std::slice::from_ref(&big));
    assert_eq!(objects::set(&mut d, 1, big.clone()), Err(Refusal::Missing));
    d.width = 1299;
    assert_eq!(objects::set(&mut d, 0, big), Err(Refusal::OffMap));
}

#[test]
fn removing_a_wall_and_its_opening_together_works() {
    let mut d = house();
    edit::remove(
        &mut d,
        &Chosen::from([
            Part::Wall(0),
            Part::Gap(0, 0),
            Part::Gap(0, 1),
            Part::Wall(2),
            Part::Region(0),
        ]),
    )
    .unwrap();
    assert_eq!((d.walls.len(), d.regions.len()), (2, 0));
    assert_eq!(d.walls[0].a, p(1200, 200));
}

#[test]
fn the_map_has_a_largest_side() {
    let mut d = house();
    assert_eq!(edit::resize(&mut d, 10_001, 500), Err(Refusal::OffMap));
    assert_eq!(edit::resize(&mut d, 500, 49), Err(Refusal::TooSmall));
    edit::resize(&mut d, 10_000, 600).unwrap();
    // o que ficou de fora segue no desenho, apontado
    assert!(d.walls.len() == 4 && !check(&d).problems.is_empty());
}

#[test]
fn the_pointer_takes_the_corner_then_the_wall_then_the_grid() {
    let d = house();
    let none = Chosen::new();
    let at = |x, y| {
        snap(&d, (x, y), 20.0, false, &none)
            .map(|s| (s.at, s.to))
            .unwrap()
    };
    assert_eq!(at(495.0, 195.0), (p(490, 200), To::Vertex));
    assert_eq!(at(1188.0, 500.4), (p(1200, 500), To::Wall(1, 300)));
    assert_eq!(at(820.0, 480.0), (p(800, 500), To::Grid));
    assert_eq!(at(-400.0, 9000.0), (p(0, 1500), To::Grid));
    // a 20 cm ainda puxa; a 21, não
    assert_eq!(at(1180.0, 500.0).1, To::Wall(1, 300));
    assert_eq!(at(1179.0, 500.0).1, To::Grid);
    // desligado, e sem puxar o que se arrasta
    let free = snap(&d, (495.4, 195.0), 20.0, true, &none).unwrap();
    assert_eq!((free.at, free.to), (p(495, 195), To::Free));
    let skip = all(&d);
    assert_eq!(
        snap(&d, (495.0, 195.0), 20.0, false, &skip).unwrap().to,
        To::Grid
    );
    assert!(snap(&d, (f64::NAN, 1.0), 20.0, false, &none).is_some());
}

#[test]
fn a_ramp_runs_along_its_longer_side_from_the_first_corner() {
    let slope = |a: Point, b: Point| {
        let mut d = Drawing::blank(3000, 2000);
        let made = edit::ramp(&mut d, a, b).unwrap();
        assert_eq!((made, check(&d).problems), (Part::Region(0), vec![]));
        match d.regions[0].slope.unwrap() {
            Slope::Ramp {
                from,
                z_from,
                to,
                z_to,
            } => (from, z_from, to, z_to),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        slope(p(900, 300), p(500, 100)),
        (p(900, 200), 0, p(500, 200), 100)
    );
    assert_eq!(
        slope(p(100, 100), p(300, 700)),
        (p(200, 100), 0, p(200, 700), 100)
    );
    // a que se faz de um piso pronto sobe do lado menor para o maior número
    for (points, from, to) in [
        (
            [p(0, 0), p(400, 0), p(400, 100), p(0, 100)],
            p(0, 50),
            p(400, 50),
        ),
        (
            [p(0, 0), p(100, 0), p(100, 400), p(0, 400)],
            p(50, 0),
            p(50, 400),
        ),
    ] {
        let want = Slope::Ramp {
            from,
            z_from: 5,
            to,
            z_to: 9,
        };
        assert_eq!(edit::ramp_over(&points, 5, 9), Some(want));
    }
    assert_eq!(edit::ramp_over(&[], 5, 9), None);
}

#[test]
fn the_ramp_path_goes_with_the_floor() {
    let mut d = Drawing::blank(3000, 2000);
    let made = edit::ramp(&mut d, p(500, 500), p(900, 700)).unwrap();
    let one = Chosen::from([made]);
    let path = |d: &Drawing| hit::points(d, made)[4..].to_vec();
    assert_eq!(path(&d), [p(500, 600), p(900, 600)]);
    edit::shift(&mut d, &one, 100, 50).unwrap();
    assert_eq!(path(&d), [p(600, 650), p(1000, 650)]);
    // as pontas do caminho se arrastam, e não se juntam
    edit::vertex(&mut d, made, 4, p(700, 650)).unwrap();
    edit::vertex(&mut d, made, 5, p(950, 650)).unwrap();
    assert_eq!(path(&d), [p(700, 650), p(950, 650)]);
    assert_eq!(
        edit::vertex(&mut d.clone(), made, 5, p(700, 650)),
        Err(Refusal::TooSmall)
    );
    assert_eq!(
        edit::vertex(&mut d, made, 6, p(1, 1)),
        Err(Refusal::Missing)
    );
    let was = d.clone();
    let pivot = edit::middle(&d, &one).unwrap();
    for _ in 0..4 {
        edit::turn(&mut d, &one, pivot).unwrap();
    }
    assert_eq!(d, was);
    let end = Slope::Ramp {
        from: p(1, 1),
        z_from: 0,
        to: p(1, 1),
        z_to: 9,
    };
    assert_eq!(
        edit::set_slope(&mut d, made, Some(end)),
        Err(Refusal::TooSmall)
    );
    // só o piso tem altura, e a parte tem de existir
    let hard = edit::rect(&mut d, RegionKind::Difficult, p(0, 0), p(100, 100)).unwrap();
    for part in [hard, Part::Region(9), Part::Wall(0)] {
        let r = edit::set_slope(&mut d, part, Some(Slope::Flat(1)));
        assert_eq!(r, Err(Refusal::Missing));
    }
}

#[test]
fn a_floor_goes_over_the_others() {
    let mut d = Drawing::blank(3000, 2000);
    let low = edit::level(&mut d, p(0, 0), p(500, 500)).unwrap();
    edit::rect(&mut d, RegionKind::Floor, p(0, 0), p(600, 600)).unwrap();
    assert_eq!(d.regions[0].slope, Some(Slope::Flat(edit::LEVEL)));
    let was = d.regions.clone();
    assert_eq!(edit::raise(&mut d, low), Ok(Part::Region(1)));
    assert_eq!(d.regions, [was[1].clone(), was[0].clone()]);
    for part in [Part::Region(2), Part::Wall(0)] {
        assert_eq!(edit::raise(&mut d, part), Err(Refusal::Missing));
    }
}

#[test]
fn the_edges_change_like_the_walls() {
    let mut d = Drawing::blank(3000, 2000);
    let line = [p(100, 100), p(100, 100), p(400, 100), p(400, 300)];
    let made = edit::edge(&mut d, &line).unwrap();
    assert_eq!(made, [Part::Edge(0), Part::Edge(1)]);
    assert_eq!(d.edges, [(line[1], line[2]), (line[2], line[3])]);
    assert_eq!(edit::edge(&mut d, &line[..2]), Err(Refusal::TooSmall));
    assert_eq!(
        edit::edge(&mut d, &[p(0, 0), p(3001, 0)]),
        Err(Refusal::OffMap)
    );
    assert!(check(&d).problems.is_empty());

    let both: Chosen = made.into_iter().collect();
    assert_eq!(edit::middle(&d, &both), Some(p(250, 200)));
    let copies = edit::copy(&mut d, &both, 50, 50).unwrap();
    assert_eq!(copies, Chosen::from([Part::Edge(2), Part::Edge(3)]));
    assert_eq!(d.edges[2], (p(150, 150), p(450, 150)));
    edit::vertex(&mut d, Part::Edge(2), 0, p(200, 150)).unwrap();
    edit::vertex(&mut d, Part::Edge(2), 1, p(300, 150)).unwrap();
    assert_eq!(d.edges[2], (p(200, 150), p(300, 150)));
    for (which, to, why) in [
        (1, p(200, 150), Refusal::TooSmall),
        (2, p(1, 1), Refusal::Missing),
    ] {
        let r = edit::vertex(&mut d.clone(), Part::Edge(2), which, to);
        assert_eq!(r, Err(why));
    }
    edit::remove(&mut d, &Chosen::from([Part::Edge(0), Part::Edge(2)])).unwrap();
    assert_eq!(
        d.edges,
        [(p(400, 100), p(400, 300)), (p(450, 150), p(450, 350))]
    );
}

/// A sala propõe 3 m acima do piso que há no meio dela. No fosso, conta do nível 0, que é o piso dela para o motor. As outras
/// ferramentas não põem teto.
#[test]
fn the_room_proposes_a_ceiling_above_its_floor() {
    let ceiling = |z: Option<i32>, ramp: bool| {
        let mut d = Drawing::blank(2000, 1500);
        if ramp {
            edit::ramp(&mut d, p(100, 400), p(1900, 1000)).unwrap();
        } else if let Some(z) = z {
            let level = edit::level(&mut d, p(600, 300), p(1100, 700)).unwrap();
            edit::set_slope(&mut d, level, Some(Slope::Flat(z))).unwrap();
        }
        edit::rect(&mut d, RegionKind::Floor, p(0, 0), p(2000, 1500)).unwrap();
        assert!(d.regions.iter().all(|r| r.ceiling.is_none()));
        edit::room(&mut d, p(500, 200), p(1200, 800)).unwrap();
        assert_eq!(check(&d).problems, []);
        assert_eq!(check::warnings(&d, check(&d).map.as_ref()), []);
        d.regions.last().unwrap().ceiling
    };
    assert_eq!(ceiling(None, false), Some(300));
    assert_eq!(ceiling(Some(250), false), Some(550));
    assert_eq!(ceiling(Some(-400), false), Some(300));
    assert_eq!(ceiling(None, true), Some(400));
}
