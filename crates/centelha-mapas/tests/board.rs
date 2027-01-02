//! O quadro do editor: cada ferramenta pelo ponteiro, a escolha, o teclado e a câmera.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

use centelha_grid::Point;
use centelha_grid::ground::Slope;
use centelha_grid::map::{DoorState, ObjectKind, OpeningKind, RegionKind};
use centelha_mapas::board::metres;
use centelha_mapas::edit::{Chosen, Refusal, WallLook};
use centelha_mapas::make::from_map_text;
use centelha_mapas::snap::To;
use centelha_mapas::view::View;
use centelha_mapas::{Board, Drawing, Opened, Part, Tool, hit, objects};
use proptest::prelude::*;

const TAVERN: &str = include_str!("../../centelha-web/art/grid/mapas/taverna.json");

/// Um quadro de 20 × 15 m em que 1 pixel é 1 cm, com a borda de 24 pixels.
fn board(drawing: Drawing, locked: bool) -> Board {
    let b = Board::open(
        Opened {
            name: None,
            drawing,
            locked,
        },
        (2048.0, 1548.0),
    );
    assert_eq!((b.view.scale, b.view.x, b.view.y), (1.0, 24.0, 24.0));
    b
}

fn blank() -> Board {
    board(Drawing::blank(2000, 1500), false)
}

fn px(x: i32, y: i32) -> (f64, f64) {
    (f64::from(x) + 24.0, f64::from(y) + 24.0)
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap()
}

fn click(b: &mut Board, x: i32, y: i32) -> Result<(), Refusal> {
    b.point(px(x, y), false);
    b.press(px(x, y), false, false)?;
    b.release(px(x, y), false)
}

fn drag(b: &mut Board, from: (i32, i32), to: (i32, i32)) -> Result<(), Refusal> {
    b.press(px(from.0, from.1), false, false)?;
    b.point(px(to.0, to.1), false);
    b.release(px(to.0, to.1), false)
}

/// Uma sala de 4 × 3 m com uma porta no muro de cima.
fn room() -> Board {
    let mut b = blank();
    b.take(Tool::Room).unwrap();
    drag(&mut b, (500, 500), (900, 800)).unwrap();
    b.take(Tool::Door).unwrap();
    click(&mut b, 700, 500).unwrap();
    b.take(Tool::Choose).unwrap();
    b
}

#[test]
fn the_room_is_a_drag_and_comes_chosen() {
    let mut b = blank();
    b.take(Tool::Room).unwrap();
    b.press(px(503, 498), false, false).unwrap();
    b.point(px(896, 803), false);
    // o meio do gesto já mostra a sala, sem a gravar
    let shown = b.shown();
    assert_eq!((shown.drawing.walls.len(), shown.chosen.len()), (4, 5));
    assert_eq!(shown.size.as_deref(), Some("4 m × 3 m"));
    assert!(b.editor().drawing().walls.is_empty() && b.busy());
    b.release(px(896, 803), false).unwrap();
    assert_eq!(b.editor().drawing(), &shown.drawing);
    assert_eq!(
        b.editor().drawing().regions[0].points,
        [p(500, 500), p(900, 500), p(900, 800), p(500, 800)]
    );
    // e se move inteira
    b.take(Tool::Choose).unwrap();
    drag(&mut b, (700, 650), (802, 651)).unwrap();
    assert_eq!(b.editor().drawing().regions[0].points[0], p(600, 500));
    assert_eq!(b.editor().drawing().walls[1].a, p(1000, 500));
    assert!(b.undo() && b.undo() && !b.undo());
    assert!(b.chosen().is_empty());

    // o clique sem arrasto, e a sala pequena demais, não fazem nada
    b.take(Tool::Room).unwrap();
    click(&mut b, 500, 500).unwrap();
    assert!(!b.busy());
    assert_eq!(drag(&mut b, (500, 500), (900, 510)), Err(Refusal::TooSmall));
    assert!(b.editor().drawing().walls.is_empty());
}

#[test]
fn the_wall_goes_click_by_click_and_ends_with_escape_or_at_its_start() {
    let mut b = blank();
    b.take(Tool::Wall).unwrap();
    for (x, y) in [(100, 100), (400, 100), (400, 400)] {
        click(&mut b, x, y).unwrap();
    }
    b.point(px(100, 400), false);
    let shown = b.shown();
    assert_eq!(shown.line.len(), 4);
    assert_eq!(shown.size.as_deref(), Some("3 m"));
    // desfazer tira o último ponto, sem passo nenhum
    assert!(b.undo());
    assert_eq!(b.shown().line.len(), 3);
    click(&mut b, 400, 400).unwrap();
    b.escape().unwrap();
    assert_eq!(b.editor().drawing().walls.len(), 2);
    assert_eq!(b.chosen().len(), 2);
    assert_eq!(b.tool(), Tool::Wall);

    // o duplo clique repete o ponto, e acaba
    for (x, y) in [(1000, 100), (1400, 100), (1400, 100)] {
        click(&mut b, x, y).unwrap();
    }
    assert_eq!(b.shown().line.len(), 3);
    b.finish().unwrap();
    assert_eq!(b.editor().drawing().walls.len(), 3);
    // voltar ao começo fecha
    for (x, y) in [(1000, 600), (1400, 600), (1400, 900), (1001, 601)] {
        click(&mut b, x, y).unwrap();
    }
    assert!(!b.busy());
    let d = b.editor().drawing();
    assert_eq!((d.walls.len(), d.walls[5].b), (6, p(1000, 600)));
    // um ponto só não é muro, e trocar de ferramenta acaba a linha
    click(&mut b, 100, 1000).unwrap();
    b.take(Tool::Floor).unwrap();
    assert!(!b.busy());
    assert_eq!(b.editor().drawing().walls.len(), 6);
}

#[test]
fn the_floor_is_a_drag_or_a_polygon() {
    let mut b = blank();
    b.take(Tool::Floor).unwrap();
    drag(&mut b, (100, 100), (500, 300)).unwrap();
    b.take(Tool::Difficult).unwrap();
    for (x, y) in [(600, 600), (900, 600), (900, 900), (600, 600)] {
        click(&mut b, x, y).unwrap();
    }
    let d = b.editor().drawing();
    assert_eq!(d.regions.len(), 2);
    assert_eq!(d.regions[0].kind, RegionKind::Floor);
    assert_eq!(d.regions[1].kind, RegionKind::Difficult);
    // o começo não se repete
    assert_eq!(d.regions[1].points, [p(600, 600), p(900, 600), p(900, 900)]);
    // com dois pontos, não há área, e o clique no primeiro não a fecha
    click(&mut b, 1000, 1000).unwrap();
    click(&mut b, 1200, 1000).unwrap();
    click(&mut b, 1000, 1000).unwrap();
    assert_eq!(b.shown().line.len(), 3);
    b.escape().unwrap();
    assert_eq!(b.editor().drawing().regions.len(), 2);
}

#[test]
fn the_door_shows_where_it_would_be_and_needs_a_wall() {
    let mut b = blank();
    b.take(Tool::Room).unwrap();
    drag(&mut b, (500, 500), (900, 800)).unwrap();
    b.take(Tool::Window).unwrap();
    b.point(px(903, 642), false);
    let shown = b.shown();
    let gap = shown.drawing.walls[1].gaps[0];
    assert_eq!(
        (gap.from, gap.width, gap.part.kind),
        (90, 100, OpeningKind::Window)
    );
    assert!(b.editor().drawing().walls[1].gaps.is_empty());
    click(&mut b, 903, 642).unwrap();
    assert_eq!(b.editor().drawing(), &shown.drawing);
    assert_eq!(*b.chosen(), Chosen::from([Part::Gap(1, 0)]));
    // por cima de outra, a prévia diz por que não
    b.point(px(903, 642), false);
    assert_eq!(b.shown().refused, Some(Refusal::Taken));
    assert_eq!(click(&mut b, 903, 642), Err(Refusal::Taken));
    assert_eq!(click(&mut b, 700, 650), Err(Refusal::NoWall));
}

#[test]
fn choosing_takes_the_opening_the_wall_then_the_floor() {
    let mut b = room();
    click(&mut b, 700, 505).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Gap(0, 0)]));
    click(&mut b, 560, 505).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Wall(0)]));
    click(&mut b, 700, 650).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Region(0)]));
    // Shift junta e tira
    b.press(px(900, 650), true, false).unwrap();
    b.release(px(900, 650), false).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Region(0), Part::Wall(1)]));
    b.press(px(900, 650), true, false).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Region(0)]));
    // clicar fora solta
    click(&mut b, 1500, 1200).unwrap();
    assert!(b.chosen().is_empty());
    // o retângulo pega o que cabe inteiro nele
    drag(&mut b, (1000, 450), (850, 900)).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Wall(1)]));
    drag(&mut b, (1000, 400), (400, 900)).unwrap();
    assert_eq!(b.chosen().len(), 5);
    // e o clique num dos escolhidos fica só com ele
    click(&mut b, 900, 650).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Wall(1)]));
}

#[test]
fn the_box_and_the_thick_wall() {
    let mut b = room();
    // com Shift, o retângulo junta ao que já estava
    b.choose(Part::Region(0));
    b.press(px(1000, 450), true, false).unwrap();
    b.release(px(850, 900), false).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Region(0), Part::Wall(1)]));
    // quem passa do alto ou de baixo dele não entra
    b.take(Tool::Choose).unwrap();
    b.escape().unwrap();
    drag(&mut b, (1000, 600), (850, 900)).unwrap();
    assert!(b.chosen().is_empty());

    // o muro grosso se pega pela borda, e no cruzamento vale o último
    b.choose(Part::Wall(1));
    let look = WallLook {
        thickness: 100,
        base: None,
        top: None,
        hides: true,
    };
    b.set_wall(1, look).unwrap();
    b.take(Tool::Wall).unwrap();
    click(&mut b, 1000, 650).unwrap();
    click(&mut b, 1300, 650).unwrap();
    b.escape().unwrap();
    b.take(Tool::Choose).unwrap();
    click(&mut b, 1500, 1200).unwrap();
    click(&mut b, 948, 700).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Wall(1)]));
    b.nudge(100, 0).unwrap();
    click(&mut b, 1500, 1200).unwrap();
    click(&mut b, 1030, 650).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Wall(4)]));
}

#[test]
fn the_opening_slides_along_its_wall_and_stops_at_the_end() {
    let mut b = room();
    let from = |b: &Board| b.editor().drawing().walls[0].gaps[0].from;
    assert_eq!(from(&b), 160);
    drag(&mut b, (700, 500), (753, 900)).unwrap();
    assert_eq!(from(&b), 210);
    drag(&mut b, (750, 500), (1800, 500)).unwrap();
    assert_eq!(from(&b), 320);
    // a seta anda no sentido do muro: o de baixo corre para trás
    b.nudge(-10, 0).unwrap();
    assert_eq!(from(&b), 310);
    b.take(Tool::Door).unwrap();
    click(&mut b, 700, 800).unwrap();
    let low = b.editor().drawing().walls[2].gaps[0].from;
    b.nudge(10, 0).unwrap();
    assert_eq!(b.editor().drawing().walls[2].gaps[0].from, low - 10);
}

#[test]
fn a_chosen_end_is_dragged_and_does_not_snap_to_itself() {
    let mut b = blank();
    b.take(Tool::Wall).unwrap();
    click(&mut b, 100, 100).unwrap();
    click(&mut b, 400, 100).unwrap();
    b.take(Tool::Choose).unwrap();
    click(&mut b, 250, 100).unwrap();
    b.press(px(400, 100), false, false).unwrap();
    b.point(px(452, 103), false);
    assert_eq!(b.shown().size.as_deref(), Some("3,5 m"));
    b.release(px(452, 103), false).unwrap();
    assert_eq!(b.editor().drawing().walls[0].b, p(450, 100));
    // com Alt, sem encaixe
    b.press(px(450, 100), false, true).unwrap();
    b.release(px(473, 108), true).unwrap();
    assert_eq!(b.editor().drawing().walls[0].b, p(473, 108));
    // a ponta não gruda onde ela mesma estava
    b.press(px(473, 108), false, false).unwrap();
    b.release(px(480, 111), false).unwrap();
    assert_eq!(b.editor().drawing().walls[0].b, p(500, 100));
    assert!(b.undo());
    // com Shift, o clique na ponta tira o muro da escolha
    b.press(px(473, 108), true, false).unwrap();
    assert!(b.chosen().is_empty());
    b.choose(Part::Wall(0));
    // um tremor do ponteiro não é arrasto
    b.press(px(473, 108), false, true).unwrap();
    b.release(px(475, 110), true).unwrap();
    assert_eq!(b.editor().drawing().walls[0].b, p(473, 108));
}

#[test]
fn escape_drops_the_drag_then_the_tool_then_the_choice() {
    let mut b = room();
    let was = b.editor().drawing().clone();
    b.press(px(700, 650), false, false).unwrap();
    b.point(px(900, 900), false);
    assert_ne!(b.shown().drawing, was);
    b.escape().unwrap();
    b.release(px(900, 900), false).unwrap();
    assert_eq!(b.editor().drawing(), &was);
    b.take(Tool::Door).unwrap();
    b.escape().unwrap();
    assert_eq!((b.tool(), b.chosen().len()), (Tool::Choose, 1));
    b.escape().unwrap();
    assert!(b.chosen().is_empty());
}

#[test]
fn the_buttons_change_what_is_chosen_in_one_step() {
    let mut b = room();
    b.choose(Part::Region(0));
    b.copy().unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Region(1)]));
    b.nudge(50, 0).unwrap();
    let first = b.editor().drawing().regions[1].points[0];
    assert_eq!(first, p(600, 550));
    b.turn().unwrap();
    b.remove().unwrap();
    assert!(b.chosen().is_empty());
    assert_eq!(b.editor().drawing().regions.len(), 1);
    for _ in 0..4 {
        assert!(b.undo());
    }
    assert_eq!(b.editor().drawing().regions.len(), 1);
    assert!(b.redo());
    assert_eq!(b.editor().drawing().regions.len(), 2);

    // na borda de baixo e da direita, a cópia vai para o outro lado
    let mut b = blank();
    b.take(Tool::Floor).unwrap();
    drag(&mut b, (1800, 1300), (2000, 1500)).unwrap();
    b.copy().unwrap();
    assert_eq!(b.editor().drawing().regions[1].points[0], p(1750, 1250));
    // e a que ocupa o mapa inteiro não tem para onde ir
    drag(&mut b, (0, 0), (2000, 1500)).unwrap();
    assert_eq!(b.copy(), Err(Refusal::OffMap));
    assert_eq!(b.editor().drawing().regions.len(), 3);
}

#[test]
fn the_panel_changes_the_opening_the_wall_and_the_map() {
    let mut b = room();
    let mut gap = b.editor().drawing().walls[0].gaps[0];
    gap.part.initial = DoorState::Open;
    b.set_opening(0, 0, gap).unwrap();
    assert_eq!(b.editor().drawing().walls[0].gaps[0], gap);
    assert_eq!(*b.chosen(), Chosen::from([Part::Gap(0, 0)]));
    let look = WallLook {
        thickness: 40,
        base: Some(0),
        top: Some(100),
        hides: false,
    };
    b.choose(Part::Wall(0));
    b.set_wall(0, look).unwrap();
    assert_eq!(b.editor().drawing().walls[0].thickness, 40);
    b.resize(3000, 1000).unwrap();
    assert_eq!(b.editor().drawing().width, 3000);
    assert_eq!(*b.chosen(), Chosen::from([Part::Wall(0)]));
    assert_eq!(b.resize(10, 10), Err(Refusal::TooSmall));
}

#[test]
fn a_locked_drawing_is_only_seen() {
    let d = room().editor().drawing().clone();
    let mut b = board(d.clone(), true);
    b.press(px(700, 650), false, false).unwrap();
    b.point(px(900, 900), false);
    let shown = b.shown();
    assert_eq!((shown.refused, &shown.drawing), (Some(Refusal::Locked), &d));
    assert_eq!(b.release(px(900, 900), false), Err(Refusal::Locked));
    for tool in [
        Tool::Room,
        Tool::Wall,
        Tool::Door,
        Tool::Floor,
        Tool::Object(ObjectKind::Chair),
    ] {
        b.take(tool).unwrap();
        assert_eq!(click(&mut b, 700, 500), Err(Refusal::Locked));
        let shown = b.shown();
        assert_eq!((shown.mark, &shown.drawing), (None, &d));
    }
    b.choose(Part::Wall(0));
    assert_eq!(b.remove(), Err(Refusal::Locked));
    assert!(!b.busy());
    assert_eq!(b.editor().drawing(), &d);
}

/// Cada clique põe um objeto, de 10 em 10 cm, e o que se vê antes do clique é o que fica.
#[test]
fn each_click_puts_an_object_where_it_was_shown() {
    let mut b = room();
    b.choose(Part::Wall(1));
    b.take(Tool::Object(ObjectKind::Table)).unwrap();
    assert!(b.chosen().is_empty());
    b.point(px(703, 648), false);
    let shown = b.shown();
    assert_eq!(shown.mark.unwrap().at, p(700, 650));
    assert!(b.editor().drawing().objects.is_empty());
    click(&mut b, 703, 648).unwrap();
    let d = b.editor().drawing();
    assert_eq!(d.objects, shown.drawing.objects);
    assert_eq!(objects::middle(&d.objects[0]), Some(p(700, 650)));
    assert!(b.chosen().is_empty() && !b.busy());
    // G gira o próximo, e não o que já está no mapa
    b.turn().unwrap();
    click(&mut b, 560, 600).unwrap();
    b.press(px(703, 748), false, true).unwrap();
    let size = |b: &Board, i: usize| objects::size(&b.editor().drawing().objects[i]);
    assert_eq!(
        (size(&b, 0), size(&b, 1)),
        (Some((160, 80)), Some((80, 160)))
    );
    let third = &b.editor().drawing().objects[2];
    assert_eq!(objects::middle(third), Some(p(703, 748)));
    // no passo de 10 cm, e não no de 50 da grade
    let second = &b.editor().drawing().objects[1];
    assert_eq!(objects::middle(second), Some(p(560, 600)));
    // com um escolhido, o G é dele, mesmo com o objeto na mão
    b.choose(Part::Object(0));
    b.turn().unwrap();
    assert_eq!(size(&b, 0), Some((80, 160)));
    assert!(b.undo());
    b.choose(Part::Object(9));
    b.turn().unwrap();
    b.take(Tool::Object(ObjectKind::Barrel)).unwrap();
    click(&mut b, 0, 0).unwrap();
    assert_eq!(size(&b, 3), Some((60, 60)));
    for left in (0..4).rev() {
        assert!(b.undo());
        assert_eq!(b.editor().drawing().objects.len(), left);
    }
}

/// O objeto se arrasta pelo meio, sem cair no eixo do muro, e se escolhe pelo retângulo, pela tecla e pelo clique.
#[test]
fn an_object_is_dragged_boxed_and_stepped_to() {
    let mut b = room();
    b.take(Tool::Object(ObjectKind::Table)).unwrap();
    click(&mut b, 700, 650).unwrap();
    b.take(Tool::Choose).unwrap();
    // perto do muro de cima (y 500): o meio vai ao passo, e não ao muro
    drag(&mut b, (720, 660), (744, 532)).unwrap();
    assert_eq!(b.chosen(), &Chosen::from([Part::Object(0)]));
    let middle = |b: &Board| objects::middle(&b.editor().drawing().objects[0]).unwrap();
    assert_eq!(middle(&b), p(720, 520));
    b.nudge(7, 0).unwrap();
    assert_eq!(middle(&b), p(727, 520));
    drag(&mut b, (727, 520), (2000, 520)).unwrap_err();
    assert_eq!(middle(&b), p(727, 520));
    b.turn().unwrap();
    assert_eq!(
        objects::size(&b.editor().drawing().objects[0]),
        Some((80, 160))
    );
    b.copy().unwrap();
    assert_eq!(b.chosen(), &Chosen::from([Part::Object(1)]));
    b.remove().unwrap();
    assert_eq!(b.editor().drawing().objects.len(), 1);
    b.choose(Part::Wall(3));
    b.next();
    assert_eq!(b.chosen(), &Chosen::from([Part::Object(0)]));
    b.next();
    assert_eq!(b.chosen(), &Chosen::from([Part::Region(0)]));
    // com o muro junto, o encaixe é o dele
    b.choose(Part::Region(0));
    drag(&mut b, (300, 300), (1100, 1100)).unwrap();
    assert!(b.chosen().contains(&Part::Object(0)) && b.chosen().contains(&Part::Wall(0)));
    drag(&mut b, (600, 700), (633, 700)).unwrap();
    assert_eq!(b.editor().drawing().regions[0].points[0], p(550, 500));
    assert_eq!(middle(&b), p(777, 520));
    assert!(b.undo());
    b.escape().unwrap();
    drag(&mut b, (300, 300), (480, 400)).unwrap();
    assert!(b.chosen().is_empty());
    drag(&mut b, (600, 440), (1100, 1100)).unwrap();
    assert!(b.chosen().contains(&Part::Object(0)) && !b.chosen().contains(&Part::Wall(0)));
}

#[test]
fn the_levels_the_ramps_and_the_edges_have_their_tools() {
    let mut b = blank();
    b.take(Tool::Level).unwrap();
    drag(&mut b, (100, 100), (500, 400)).unwrap();
    for (x, y) in [(600, 100), (900, 100), (900, 400), (600, 100)] {
        click(&mut b, x, y).unwrap();
    }
    let up = Some(Slope::Flat(100));
    let d = b.editor().drawing();
    assert_eq!((d.regions[0].slope, d.regions[1].slope), (up, up));
    b.take(Tool::Ramp).unwrap();
    // o clique sem arrasto não começa nada
    click(&mut b, 1000, 600).unwrap();
    assert!(!b.busy());
    drag(&mut b, (1000, 600), (600, 700)).unwrap();
    let path = [p(1000, 650), p(600, 650)];
    assert_eq!(
        hit::points(b.editor().drawing(), Part::Region(2))[4..],
        path
    );
    b.take(Tool::Edge).unwrap();
    for (x, y) in [(100, 1000), (400, 1000), (400, 1300)] {
        click(&mut b, x, y).unwrap();
    }
    b.escape().unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Edge(0), Part::Edge(1)]));

    // voltar ao começo fecha a volta, como no muro, e dois pontos já são uma beira
    for (x, y) in [(1000, 1000), (1300, 1000), (1300, 1300), (1000, 1000)] {
        click(&mut b, x, y).unwrap();
    }
    assert!(!b.busy());
    assert_eq!(b.editor().drawing().edges.len(), 5);
    click(&mut b, 1500, 1000).unwrap();
    click(&mut b, 1800, 1000).unwrap();
    b.finish().unwrap();
    assert_eq!(b.editor().drawing().edges.len(), 6);
    assert!(b.undo() && b.undo());

    // a beira se escolhe pela linha, e a ponta se arrasta
    b.take(Tool::Choose).unwrap();
    click(&mut b, 250, 1003).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Edge(0)]));
    b.press(px(100, 1000), false, false).unwrap();
    b.point(px(200, 1000), false);
    assert_eq!(b.shown().size.as_deref(), Some("2 m"));
    b.release(px(200, 1000), false).unwrap();
    assert_eq!(b.editor().drawing().edges[0], (p(200, 1000), p(400, 1000)));
    // a ponta não gruda onde ela mesma estava
    b.press(px(200, 1000), false, true).unwrap();
    b.release(px(223, 1008), true).unwrap();
    b.press(px(223, 1008), false, false).unwrap();
    b.release(px(229, 1012), false).unwrap();
    assert_eq!(b.editor().drawing().edges[0].0, p(250, 1000));
    drag(&mut b, (50, 900), (450, 1400)).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Edge(0), Part::Edge(1)]));

    b.set_slope(Part::Region(0), None).unwrap();
    assert_eq!(b.editor().drawing().regions[0].slope, None);
    b.raise(Part::Region(1)).unwrap();
    assert_eq!(*b.chosen(), Chosen::from([Part::Region(2)]));
    b.next();
    b.next();
    assert_eq!(*b.chosen(), Chosen::from([Part::Edge(1)]));
}

#[test]
fn the_group_view_is_only_seen_and_any_change_leaves_it() {
    let mut b = room();
    let was = b.editor().drawing().clone();
    let group = Drawing::blank(300, 300);
    b.choose(Part::Wall(0));
    let show = |b: &mut Board| b.show_group(Some(Drawing::blank(300, 300)));
    show(&mut b);
    // a escolha se solta: o Delete não apaga o que não se vê
    b.remove().unwrap();
    assert_eq!(b.editor().drawing(), &was);
    assert!(!b.as_group());

    b.take(Tool::Wall).unwrap();
    click(&mut b, 100, 100).unwrap();
    show(&mut b);
    assert!(b.shown().line.is_empty() && !b.busy());
    b.press(px(700, 650), false, false).unwrap();
    b.point(px(900, 900), false);
    let shown = b.shown();
    assert_eq!((&shown.drawing, shown.chosen.len()), (&group, 0));
    b.release(px(900, 900), false).unwrap();
    assert_eq!(b.editor().drawing(), &was);
    assert!(b.as_group());
    b.escape().unwrap();
    assert!(!b.as_group());
    assert_eq!(b.shown().drawing, was);

    let leave: [fn(&mut Board); 3] = [
        |b| b.take(Tool::Wall).unwrap(),
        |b| assert!(b.undo()),
        |b| assert!(b.redo()),
    ];
    for act in leave {
        show(&mut b);
        act(&mut b);
        assert!(!b.as_group());
    }
}

#[test]
fn next_walks_every_part_and_comes_back() {
    let mut b = room();
    b.choose(Part::Region(0));
    let mut seen = Vec::new();
    for _ in 0..6 {
        b.next();
        seen.push(*b.chosen().first().unwrap());
    }
    assert_eq!(
        seen,
        [
            Part::Wall(0),
            Part::Gap(0, 0),
            Part::Wall(1),
            Part::Wall(2),
            Part::Wall(3),
            Part::Region(0)
        ]
    );
    let mut none = blank();
    none.next();
    assert!(none.chosen().is_empty());
}

#[test]
fn the_pointer_marks_the_snap_only_with_a_drawing_tool() {
    let mut b = room();
    b.point(px(511, 505), false);
    assert_eq!(b.shown().mark, None);
    b.take(Tool::Wall).unwrap();
    assert_eq!(b.shown().mark.unwrap().to, To::Wall(0, 21));
    b.leave();
    assert_eq!(b.shown().mark, None);
}

#[test]
fn metres_read_as_people_write_them() {
    for (cm, text) in [
        (400.0, "4 m"),
        (450.0, "4,5 m"),
        (12.0, "0,12 m"),
        (1000.0, "10 m"),
    ] {
        assert_eq!(metres(cm), text);
    }
}

#[test]
fn the_camera_keeps_the_point_under_the_pointer_and_its_limits() {
    let mut v = View::fit((2000, 1500), (800.0, 400.0));
    let at = (200.0, 100.0);
    let was = v.map(at);
    v.zoom(at, 1.7);
    let now = v.map(at);
    assert!((was.0 - now.0).abs() < 1e-6 && (was.1 - now.1).abs() < 1e-6);
    for _ in 0..50 {
        v.zoom(at, 2.0);
    }
    assert!((v.scale - 4.0).abs() < 1e-9);
    for _ in 0..50 {
        v.zoom(at, 0.5);
    }
    assert!((v.scale - 0.02).abs() < 1e-9);
    let was = v.map(at);
    v.pan(10.0, -4.0);
    let now = v.map((210.0, 96.0));
    assert!((was.0 - now.0).abs() < 1e-6 && (was.1 - now.1).abs() < 1e-6);
}

proptest! {
    /// Qualquer sequência de gestos: o que se vê no fim do arrasto é o que fica, e desfazer tudo volta ao começo.
    #[test]
    fn any_gestures_show_what_they_do_and_undo_to_the_start(
        steps in prop::collection::vec((0..14_u8, 0..2100_i32, 0..1600_i32, 0..2100_i32, 0..1600_i32, any::<bool>()), 1..30)
    ) {
        let start = from_map_text(TAVERN).unwrap().1;
        let mut b = Board::open(Opened { name: None, drawing: start.clone(), locked: false }, (1648.0, 1348.0));
        for (what, x0, y0, x1, y1, off) in steps {
            let tools = [Tool::Choose, Tool::Room, Tool::Wall, Tool::Door, Tool::Window, Tool::Floor, Tool::Difficult, Tool::Level, Tool::Ramp, Tool::Edge, Tool::Object(ObjectKind::Shelf), Tool::Object(ObjectKind::Barrel)];
            if let Some(tool) = tools.get(usize::from(what)) {
                let _ = b.take(*tool);
            } else if what == 12 {
                let _ = b.remove();
            } else {
                let _ = b.turn();
            }
            let _ = b.press(px(x0, y0), false, off);
            b.point(px(x1, y1), off);
            let (shown, drag) = (b.shown(), b.busy());
            let before = b.editor().drawing().clone();
            let end = b.release(px(x1, y1), off);
            let line = !b.shown().line.is_empty();
            if drag && !line && end.is_ok() && shown.refused.is_none() && shown.frame.is_none() && what != 3 && what != 4 {
                prop_assert_eq!(b.editor().drawing(), &shown.drawing);
            }
            if end.is_err() {
                prop_assert_eq!(b.editor().drawing(), &before);
            }
        }
        let _ = b.take(Tool::Choose);
        while b.undo() {}
        prop_assert_eq!(b.editor().drawing(), &start);
    }
}

/// O teto é um passo, como os outros: desfaz, refaz, vai com a cópia, e o que se escreve igual não conta.
#[test]
fn the_ceiling_is_a_step() {
    let mut b = room();
    let ceilings = |b: &Board| -> Vec<Option<i32>> {
        let d = b.editor().drawing();
        d.regions.iter().map(|r| r.ceiling).collect()
    };
    assert_eq!(ceilings(&b), [Some(300)]);
    b.choose(Part::Region(0));
    b.set_ceiling(Some(450)).unwrap();
    let was = b.clone();
    b.set_ceiling(Some(450)).unwrap();
    assert_eq!(b.editor().steps(), was.editor().steps());
    b.set_ceiling(None).unwrap();
    assert_eq!(ceilings(&b), [None]);
    for want in [Some(450), Some(300)] {
        assert!(b.undo());
        assert_eq!(ceilings(&b), [want]);
    }
    assert!(b.redo());
    assert_eq!(ceilings(&b), [Some(450)]);
    b.copy().unwrap();
    assert_eq!(ceilings(&b), [Some(450), Some(450)]);
    assert_eq!(*b.chosen(), Chosen::from([Part::Region(1)]));
    b.choose(Part::Wall(0));
    assert_eq!(b.set_ceiling(Some(200)), Err(Refusal::Missing));
}
