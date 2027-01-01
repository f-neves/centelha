//! As ferramentas, o encaixe e o desfazer.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_grid::map::{DoorState, OpeningKind, RegionKind};
use centelha_mapas::edit::{self, Chosen, Refusal};
use centelha_mapas::editor::STEPS;
use centelha_mapas::file::{self, Opened};
use centelha_mapas::snap::{To, snap};
use centelha_mapas::{Drawing, Editor, Gap, Part, check, make};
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
    let secret = Gap {
        part: centelha_grid::map::OpeningPart {
            secret: true,
            ..d.walls[0].gaps[0].part
        },
        ..g
    };
    assert_eq!(
        edit::set_opening(&mut d, 0, 0, secret),
        Err(Refusal::Reserved)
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

#[test]
fn what_this_editor_does_not_change_is_kept() {
    for (name, text) in MAPS {
        let (_, mut d) = make::from_map_text(text).unwrap();
        let was = d.clone();
        let parts: Vec<Part> = all(&d)
            .into_iter()
            .chain((0..d.edges.len()).map(Part::Edge))
            .chain((0..d.objects.len()).map(Part::Object))
            .filter(|&p| d.reserved(p))
            .collect();
        for part in parts {
            let one = Chosen::from([part]);
            for r in [
                edit::remove(&mut d, &one),
                edit::shift(&mut d, &one, 1, 1),
                edit::copy(&mut d, &one, 1, 1).map(drop),
            ] {
                assert_eq!(r, Err(Refusal::Reserved), "{name}: {part:?}");
            }
            assert_eq!(
                edit::vertex(&mut d, part, 0, p(1, 1)),
                Err(Refusal::Reserved),
                "{name}: {part:?}"
            );
            if let Part::Wall(w) = part {
                assert_eq!(
                    edit::opening(&mut d, w, OpeningKind::Door, 50),
                    Err(Refusal::Reserved)
                );
            }
        }
        assert_eq!(d, was, "{name}");
    }
    // a porta secreta do corredor está num muro reservado
    let (_, d) = make::from_map_text(MAPS[1].1).unwrap();
    assert!(d.reserved(Part::Wall(0)) && d.reserved(Part::Gap(0, 0)) && !d.reserved(Part::Wall(1)));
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
