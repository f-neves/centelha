//! A imagem do Mestre por baixo do desenho: o lugar, a escala, o desfazer e o campo estranho.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "arquivo de teste: a falha do teste é o aviso"
)]

mod common;

use centelha_mapas::edit::Refusal;
use centelha_mapas::guide::{APART_MIN, FileId, PLACE_MAX, SCALE_MAX, SIDE_MAX};
use centelha_mapas::{Board, Drawing, Guide, Part, Tool, file};
use common::{any_guide, p};
use proptest::prelude::*;
use serde_json::{Value, json};

const ID: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";

fn id() -> FileId {
    FileId::read(ID).unwrap()
}

fn guide(x: i32, y: i32, scale: i32) -> Guide {
    Guide::new(id(), (x, y), scale).unwrap()
}

/// O texto de um desenho com este campo `imagem`.
fn with(image: &Value) -> String {
    let d = Drawing::blank(2000, 1500);
    let mut v: Value = serde_json::from_str(&file::write(&d, None)).unwrap();
    v["imagem"] = image.clone();
    v.to_string()
}

fn good() -> Value {
    json!({ "arquivo": ID, "x": -50, "y": 20, "escala": 2540 })
}

#[test]
fn the_guide_is_kept_in_the_text() {
    let o = file::read(&with(&good())).unwrap();
    assert!(!o.locked);
    assert_eq!(o.drawing.guide, Some(guide(-50, 20, 2540)));
    let back: Value = serde_json::from_str(&file::write(&o.drawing, None)).unwrap();
    assert_eq!(back["imagem"], good());
    assert!(!file::write(&o.drawing, Some("Torre")).contains(ID));
    // o desenho de sempre não ganha o campo
    assert!(!file::write(&Drawing::blank(500, 500), None).contains("imagem"));
}

/// O campo estranho ou enorme, num arquivo que o Mestre abre: o desenho tranca, sem imagem nenhuma, e o resto dele aparece.
#[test]
fn a_strange_guide_locks_the_drawing_and_shows_no_image() {
    let long = "a".repeat(900_000);
    let files = [
        "https://exemplo.com/a.webp",
        "//exemplo.com/a",
        "../../outra-mesa/segredo",
        "data:image/svg+xml,<svg onload=alert(1)>",
        "",
        "0A1B2C3D-4E5F-4A6B-8C7D-9E8F7A6B5C4D",
        "0a1b2c3d4e5f4a6b8c7d9e8f7a6b5c4d",
        "0a1b2c3d4e5f4a6b8c7d9e8f7a6b5c4d----",
        "+a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d",
        "0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4g",
        " a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d",
        "{0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c}",
        "çççççççççççççççççç",
        long.as_str(),
    ];
    let mut odd: Vec<Value> = files
        .iter()
        .map(|f| json!({ "arquivo": f, "x": 0, "y": 0, "escala": 1000 }))
        .collect();
    for (key, value) in [
        ("arquivo", json!(7)),
        ("arquivo", json!([ID])),
        ("x", json!(PLACE_MAX + 1)),
        ("y", json!(-PLACE_MAX - 1)),
        ("x", json!(1.5)),
        ("x", json!(1e300)),
        ("y", json!(i64::MIN)),
        ("y", json!(u64::MAX)),
        ("y", json!("0")),
        ("escala", json!(0)),
        ("escala", json!(-1)),
        ("escala", json!(SCALE_MAX + 1)),
        ("escala", Value::Null),
        ("endereco", json!("https://exemplo.com/a.webp")),
    ] {
        let mut v = good();
        v[key] = value;
        odd.push(v);
    }
    for key in ["arquivo", "x", "y", "escala"] {
        let mut v = good();
        v.as_object_mut().unwrap().retain(|k, _| k != key);
        odd.push(v);
    }
    odd.extend([Value::Null, json!([good()]), json!(ID), json!(1), json!({})]);
    // uma lista funda, que a leitura do texto aguenta
    odd.push((0..100).fold(json!(1), |v, _| json!([v])));
    for image in &odd {
        let text = with(image);
        let said: String = image.to_string().chars().take(80).collect();
        let o = file::read(&text).unwrap();
        assert!(o.locked, "{said}");
        // com um campo a mais a imagem ainda se lê, mas só o uuid; sem ela, não há o que buscar
        assert!(
            o.drawing.guide.is_none() || image["arquivo"] == ID,
            "{said}"
        );
        let mut b = Board::open(o, (800.0, 600.0));
        assert_eq!(b.set_guide(None), Err(Refusal::Locked), "{said}");
        assert_eq!(b.editor().text(), Err(Refusal::Locked), "{said}");
        assert_eq!(b.shown().drawing.width, 2000);
    }
    // fundo demais, ou maior que o teto: nem abre
    let deep = with(&json!("X")).replace(
        "\"X\"",
        &format!("{}1{}", "[".repeat(5000), "]".repeat(5000)),
    );
    assert!(file::read(&deep).is_err());
    assert!(file::read(&with(&json!("a".repeat(file::MAX_BYTES)))).is_err());
}

#[test]
fn a_new_image_fits_the_map() {
    let map = (2000, 1500);
    for (size, scale) in [
        ((1000, 500), 2000),
        ((500, 1000), 1500),
        ((4096, 4096), 366),
        ((1, 1), SCALE_MAX),
    ] {
        let g = Guide::place(id(), size, map).unwrap();
        assert_eq!((g.corner(), g.scale()), ((0, 0), scale), "{size:?}");
        let (w, h) = g.covers(size);
        assert!(w <= 2000.0 && h <= 1500.0);
    }
    for size in [(0, 10), (10, 0), (SIDE_MAX + 1, 10), (10, SIDE_MAX + 1)] {
        assert_eq!(Guide::place(id(), size, map), Err(Refusal::GuideSize));
    }
    assert_eq!(Guide::place(id(), (1, 1), (0, 5)), Err(Refusal::GuideSize));
}

#[test]
fn two_points_and_a_distance_give_the_scale() {
    // 1 cm por ponto; entre os pontos há 300, e eram 6 m
    let g = guide(100, 200, 1000);
    let to = g.scaled(p(200, 300), p(500, 300), 600).unwrap();
    assert_eq!((to.corner(), to.scale(), to.file()), ((0, 100), 2000, id()));
    // na diagonal, e encolhendo
    let to = g.scaled(p(100, 200), p(400, 600), 250).unwrap();
    assert_eq!((to.corner(), to.scale()), ((100, 200), 500));
    let near = |cm| g.scaled(p(200, 300), p(200 + cm, 300), 600);
    assert_eq!(APART_MIN, 10.0);
    assert_eq!(near(9), Err(Refusal::GuidePoints));
    assert_eq!(near(0), Err(Refusal::GuidePoints));
    assert!(near(10).is_ok());
    for cm in [0, -5, i32::MAX] {
        assert_eq!(
            g.scaled(p(200, 300), p(500, 300), cm),
            Err(Refusal::GuideSize)
        );
    }
}

#[test]
fn the_guide_goes_past_the_map_but_not_too_far() {
    let g = guide(0, 0, 1000);
    assert_eq!(g.moved(-500, 9000).unwrap().corner(), (-500, 9000));
    assert!(g.moved(PLACE_MAX, -PLACE_MAX).is_ok());
    for (dx, dy) in [
        (PLACE_MAX + 1, 0),
        (0, -PLACE_MAX - 1),
        (i32::MIN, i32::MAX),
    ] {
        assert_eq!(g.moved(dx, dy), Err(Refusal::OffMap));
    }
}

/// Pôr, acertar, mover e tirar são um passo cada; a imagem conta como mudança por salvar.
#[test]
fn the_guide_undoes_and_redoes() {
    let o = file::read(&file::write(&Drawing::blank(2000, 1500), None)).unwrap();
    let mut b = Board::open(o, (800.0, 600.0));
    let first = Guide::place(id(), (1000, 750), (2000, 1500)).unwrap();
    let second = first.scaled(p(0, 0), p(1000, 0), 500).unwrap();
    let steps = [
        None,
        Some(first),
        Some(second),
        Some(second.moved(7, 8).unwrap()),
        None,
    ];
    for g in &steps[1..] {
        b.set_guide(*g).unwrap();
        assert_eq!(b.shown().drawing.guide, *g);
    }
    for g in steps[..4].iter().rev() {
        assert!(b.undo());
        assert_eq!(b.editor().drawing().guide, *g);
    }
    assert!(!b.undo() && !b.editor().dirty());
    assert!(b.redo() && b.editor().dirty());
    let text = b.editor().text().unwrap();
    b.stored(&text);
    assert!(!b.editor().dirty());
    // a mesma outra vez não é passo
    b.set_guide(Some(first)).unwrap();
    assert!(b.undo() && !b.undo());
}

/// Um quadro de 20 × 15 m com a imagem na escala dada, visto a 1 pixel por cm a partir do canto.
fn hand(g: Option<Guide>) -> Board {
    let d = Drawing {
        guide: g,
        ..Drawing::blank(2000, 1500)
    };
    let mut b = Board::open(file::read(&file::write(&d, None)).unwrap(), (800.0, 600.0));
    (b.view.scale, b.view.x, b.view.y) = (1.0, 0.0, 0.0);
    b
}

fn of(b: &Board) -> Guide {
    b.editor().drawing().guide.unwrap()
}

#[test]
fn dragging_moves_the_image_without_snapping() {
    let mut b = hand(Some(guide(0, 0, 1000)));
    b.take(Tool::MoveGuide).unwrap();
    b.press((100.0, 100.0), false, false).unwrap();
    assert!(b.busy());
    b.point((37.0, 113.0), false);
    // no meio do gesto já se vê, e ainda não é mudança
    assert_eq!(b.shown().drawing.guide.unwrap().corner(), (-63, 13));
    assert_eq!(b.shown().mark, None);
    assert!(!b.editor().dirty());
    b.release((37.0, 113.0), false).unwrap();
    assert_eq!(of(&b).corner(), (-63, 13));
    // as setas andam com ela, e não com o que se escolhe
    b.nudge(10, 0).unwrap();
    assert_eq!(of(&b).corner(), (-53, 13));
    assert!(b.undo() && b.undo() && !b.undo());
    assert_eq!(of(&b).corner(), (0, 0));
    // o clique sem andar não move
    b.press((100.0, 100.0), false, false).unwrap();
    b.release((101.0, 101.0), false).unwrap();
    assert!(!b.editor().dirty());
    // de mais longe que o limite, fica onde estava
    b.press((0.0, 0.0), false, false).unwrap();
    assert_eq!(b.release((3e6, 0.0), false), Err(Refusal::OffMap));
    assert!(!b.editor().dirty());
    // com outra ferramenta, as setas não mexem nela
    b.take(Tool::Choose).unwrap();
    let _ = b.nudge(10, 0);
    assert_eq!(of(&b).corner(), (0, 0));
}

#[test]
fn two_clicks_and_the_distance_set_the_scale() {
    let mut b = hand(Some(guide(0, 0, 1000)));
    assert_eq!(b.scale_guide(500), Err(Refusal::GuidePoints));
    b.take(Tool::ScaleGuide).unwrap();
    // fora do mapa também se clica: a imagem passa dele
    b.press((-100.0, 20.0), false, false).unwrap();
    assert_eq!(b.span(), [p(-100, 20)]);
    b.point((50.0, 20.0), false);
    assert_eq!(b.shown().line, [p(-100, 20), p(50, 20)]);
    assert_eq!(b.scale_guide(500), Err(Refusal::GuidePoints));
    b.press((100.0, 20.0), false, false).unwrap();
    b.point((700.0, 700.0), false);
    assert_eq!(b.shown().line, [p(-100, 20), p(100, 20)]);
    assert!(!b.editor().dirty());
    // a distância que não serve deixa os pontos
    assert_eq!(b.scale_guide(0), Err(Refusal::GuideSize));
    assert_eq!(b.span().len(), 2);
    b.scale_guide(400).unwrap();
    assert_eq!((of(&b).scale(), of(&b).corner()), (2000, (100, -20)));
    assert_eq!((b.tool(), b.span().len()), (Tool::Choose, 0));
    assert!(b.undo() && !b.undo());

    // o terceiro clique recomeça; desfazer tira um ponto por vez; Esc e a troca de ferramenta tiram todos
    b.take(Tool::ScaleGuide).unwrap();
    for x in [0.0, 50.0, 90.0] {
        b.press((x, 0.0), false, false).unwrap();
    }
    assert_eq!(b.span(), [p(90, 0)]);
    b.press((0.0, 0.0), false, false).unwrap();
    assert!(b.undo());
    assert_eq!(b.span(), [p(90, 0)]);
    b.take(Tool::MoveGuide).unwrap();
    assert!(b.span().is_empty());
    b.take(Tool::ScaleGuide).unwrap();
    b.press((0.0, 0.0), false, false).unwrap();
    b.escape().unwrap();
    assert!(b.span().is_empty() && b.tool() == Tool::Choose);

    // trocar de imagem no meio, ou refazer, larga os pontos: eles eram da imagem como ela estava
    b.take(Tool::ScaleGuide).unwrap();
    b.press((0.0, 0.0), false, false).unwrap();
    b.set_guide(Some(guide(5, 5, 1000))).unwrap();
    assert!(b.span().is_empty() && b.tool() == Tool::ScaleGuide);
    b.undo();
    b.press((0.0, 0.0), false, false).unwrap();
    assert!(b.redo() && b.span().is_empty());
}

/// A parte escolhida pelo teclado ou pela lista de avisos é a que as setas movem: a imagem sai da mão.
#[test]
fn choosing_a_part_lets_go_of_the_image() {
    for tool in [Tool::MoveGuide, Tool::ScaleGuide] {
        for pick in [Board::next, |b: &mut Board| b.choose(Part::Wall(0))] {
            let mut b = hand(Some(guide(0, 0, 1000)));
            b.take(Tool::Wall).unwrap();
            for x in [100.0, 300.0] {
                b.press((x, 200.0), false, false).unwrap();
                b.release((x, 200.0), false).unwrap();
            }
            b.finish().unwrap();
            b.take(tool).unwrap();
            if tool == Tool::ScaleGuide {
                b.press((0.0, 0.0), false, false).unwrap();
            }
            pick(&mut b);
            assert_eq!((b.tool(), b.span().len()), (Tool::Choose, 0));
            assert_eq!(
                b.chosen().iter().copied().collect::<Vec<_>>(),
                [Part::Wall(0)]
            );
            let was = b.editor().drawing().walls[0].a;
            b.nudge(0, 10).unwrap();
            assert_eq!(b.editor().drawing().walls[0].a, p(was.x(), was.y() + 10));
            assert_eq!(of(&b).corner(), (0, 0));
        }
    }
}

/// Sem a imagem não há o que mover: a ferramenta cai da mão com ela.
#[test]
fn the_tools_go_with_the_image() {
    for tool in [Tool::MoveGuide, Tool::ScaleGuide] {
        let mut b = hand(None);
        b.take(tool).unwrap();
        assert_eq!(b.press((9.0, 9.0), false, false), Err(Refusal::Missing));
        let mut b = hand(None);
        b.set_guide(Some(guide(0, 0, 1000))).unwrap();
        b.take(tool).unwrap();
        b.press((0.0, 0.0), false, false).unwrap();
        b.drop_drag();
        b.undo();
        if tool == Tool::ScaleGuide {
            // o primeiro desfazer foi o ponto
            b.undo();
        }
        assert_eq!((b.editor().drawing().guide, b.tool()), (None, Tool::Choose));
        b.redo();
        b.take(tool).unwrap();
        b.set_guide(None).unwrap();
        assert_eq!(b.tool(), Tool::Choose);
    }
    // e no desenho trancado nada começa
    let text = with(&json!({ "arquivo": ID, "x": 0, "y": 0, "escala": 9, "luz": 1 }));
    let mut b = Board::open(file::read(&text).unwrap(), (800.0, 600.0));
    assert!(b.editor().drawing().guide.is_some());
    b.take(Tool::MoveGuide).unwrap();
    assert_eq!(b.press((9.0, 9.0), false, false), Err(Refusal::Locked));
}

#[test]
fn the_image_leaves_a_text_that_stays_as_it_was() {
    let rest = "{\"desenho\":2,\"luzes\":[1.5,{\"b\":1,\"a\":2}],\"largura\":5}";
    let image = format!("{{\"desenho\":2,\"imagem\":{{\"arquivo\":\"{ID}\"}},");
    let text = rest.replacen("{\"desenho\":2,", &image, 1);
    assert_eq!(file::without_guide(&text).unwrap(), rest);
    for other in [rest, "[1]", "não é nada"] {
        assert_eq!(file::without_guide(other), None);
    }
}

proptest! {
    /// Acertada a escala, a distância entre os dois pontos é a que se escreveu, e o primeiro não saiu do lugar.
    #[test]
    fn the_first_point_stays_and_the_second_is_at_the_distance(
        g in any_guide(), a in (0..10_000i32, 0..10_000i32), b in (0..10_000i32, 0..10_000i32), cm in 1..20_000i32,
    ) {
        let Ok(to) = g.scaled(p(a.0, a.1), p(b.0, b.1), cm) else { return Ok(()) };
        // o ponto da imagem que estava sob o clique, e onde ele ficou
        let now = |at: (i32, i32)| {
            let axis = |v: i32, old: i32, new: i32| {
                let dot = f64::from(v - old) * 1000.0 / f64::from(g.scale());
                f64::from(new) + dot * f64::from(to.scale()) / 1000.0
            };
            (axis(at.0, g.corner().0, to.corner().0), axis(at.1, g.corner().1, to.corner().1))
        };
        let (one, two) = (now(a), now(b));
        prop_assert!((one.0 - f64::from(a.0)).abs() <= 0.501 && (one.1 - f64::from(a.1)).abs() <= 0.501);
        // meio milésimo de escala por ponto da imagem entre os dois
        let dots = f64::from(a.0 - b.0).hypot(f64::from(a.1 - b.1)) * 1000.0 / f64::from(g.scale());
        let off = (one.0 - two.0).hypot(one.1 - two.1) - f64::from(cm);
        prop_assert!(off.abs() <= dots * 0.000_501 + 0.001, "{off}");
    }

    /// Só o uuid de sempre se lê, e volta igual.
    #[test]
    fn only_a_uuid_is_read(text in "[0-9a-fA-F+ -]{34,38}|.{0,40}") {
        if let Some(id) = FileId::read(&text) {
            prop_assert_eq!(id.to_string(), text);
        }
    }
}
