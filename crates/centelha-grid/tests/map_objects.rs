//! Os objetos do mapa (versão 6): a leitura, as recusas, os números do tipo e o que a versão dos jogadores não traz.

use centelha_grid::board::objects::Objects;
use centelha_grid::ground::{Ground, GroundLevel, Slope};
use centelha_grid::map::{DoorState, Map, MapError, Object, ObjectKind, Toughness};
use centelha_grid::path::check_path;
use centelha_grid::{GridError, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("valor de teste inválido: {what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// Um mapa de 20 × 20 m com os campos `more` depois das beiras.
fn text(version: u8, more: &str) -> String {
    format!(
        r#"{{"version":{version},"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"regioes":[],"muros":[],"beiras":[]{more}}}"#
    )
}

fn read(text: &str) -> Map {
    Map::from_json(text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

fn err(objects: &str) -> MapError {
    match Map::from_json(&text(6, &format!(",\"objetos\":[{objects}]"))) {
        Err(GridError::Map(e)) => e,
        other => bad(&format!("devia recusar {objects}, deu {other:?}")),
    }
}

const SQUARE: &str = "[[100,100],[260,100],[260,180],[100,180]]";

fn object(kind: &str, points: &str, more: &str) -> String {
    format!(r#"{{"tipo":"{kind}","pontos":{points}{more}}}"#)
}

fn one(kind: &str, more: &str) -> Object {
    let o = object(kind, SQUARE, &format!(",\"altura\":80{more}"));
    let m = read(&text(6, &format!(",\"objetos\":[{o}]")));
    m.objects()
        .first()
        .cloned()
        .unwrap_or_else(|| bad("objeto"))
}

#[test]
fn it_reads_back_the_same() {
    let list = format!(
        ",\"objetos\":[{},{}]",
        object("mesa", SQUARE, ",\"altura\":80"),
        object(
            "estatua",
            "[[500,500],[600,500],[550,600]]",
            ",\"altura\":200,\"peso\":900,\"absorcao\":20,\"vida\":300"
        )
    );
    let t = text(6, &list);
    let m = read(&t);
    assert_eq!(m.objects().len(), 2);
    assert_eq!(m.to_json(), t);
    let parts = m.parts();
    assert_eq!(Map::from_parts(parts), Ok(m));
}

#[test]
fn a_map_without_objects_keeps_its_bytes() {
    for v in 1..=6 {
        let t = text(v, "");
        assert_eq!(read(&t).to_json(), t);
    }
    // a lista vazia não se escreve: o mesmo mapa tem um texto só
    assert_eq!(read(&text(6, ",\"objetos\":[]")).to_json(), text(6, ""));
    let parts = read(&text(6, "")).parts();
    assert_eq!(Map::from_parts(parts).map(|m| m.version()), Ok(4));
}

#[test]
fn only_version_six_has_them() {
    for v in 1..=5 {
        assert_eq!(
            Map::from_json(&text(v, ",\"objetos\":[]")),
            Err(GridError::Map(MapError::UnknownField("mapa")))
        );
    }
}

/// O peso, a Absorção e a Vida que o autor deu a cada tipo em 29/12/2026.
#[test]
fn the_numbers_of_each_kind() {
    let table = [
        ("cadeira", Some(5), Some((0, 5))),
        ("mesa", Some(40), Some((2, 20))),
        ("mesa-de-carvalho", Some(100), Some((4, 25))),
        ("caixote", Some(40), Some((4, 25))),
        ("bau-com-ferragens", Some(60), Some((6, 35))),
        ("barril", Some(100), Some((4, 25))),
        ("estante", Some(120), Some((2, 20))),
        ("estatua", None, None),
    ];
    assert_eq!(table.len(), ObjectKind::ALL.len());
    for (word, weight, tough) in table {
        let o = one(word, "");
        let tough = tough.map(|(absorption, life)| Toughness { absorption, life });
        assert_eq!((o.weight(), o.toughness()), (weight, tough), "{word}");
    }
}

#[test]
fn its_own_numbers_win() {
    let o = one("mesa", ",\"peso\":55,\"absorcao\":0,\"vida\":7");
    let own = Toughness {
        absorption: 0,
        life: 7,
    };
    assert_eq!((o.weight(), o.toughness()), (Some(55), Some(own)));
}

#[test]
fn refusals() {
    let table = |points: &str| object("mesa", points, ",\"altura\":80");
    let square = |more: &str| object("mesa", SQUARE, more);
    // o contorno: dois pontos, três na mesma reta, um vértice para dentro, um vértice no meio do lado, um lado que cruza
    // o outro, um ponto repetido e a estrela, que dobra sempre para o mesmo lado
    for points in [
        "[[0,0],[10,0]]",
        "[[0,0],[10,0],[20,0]]",
        "[[0,0],[100,0],[20,20],[0,100]]",
        "[[0,0],[50,0],[100,0],[100,100]]",
        "[[0,0],[100,100],[100,0],[0,100]]",
        "[[0,0],[100,0],[100,0],[0,100]]",
        "[[50,0],[80,100],[0,40],[100,40],[20,100]]",
    ] {
        assert_eq!(err(&table(points)), MapError::ObjectOutline, "{points}");
    }
    // nove vértices, fora do mapa e lado comprido demais
    for points in [
        "[[0,2],[1,1],[2,0],[4,0],[6,1],[7,2],[7,4],[5,6],[2,6]]",
        "[[0,0],[2001,0],[0,10]]",
        "[[0,0],[1001,0],[0,10]]",
        "[[0,0],[10,0],[0,1001]]",
    ] {
        assert_eq!(err(&table(points)), MapError::OutOfRange, "{points}");
    }
    assert!(
        Map::from_json(&text(
            6,
            &format!(",\"objetos\":[{}]", table("[[0,0],[1000,0],[0,1000]]"))
        ))
        .is_ok()
    );
    for more in [
        ",\"altura\":0",
        ",\"altura\":1001",
        ",\"altura\":80,\"peso\":0",
        ",\"altura\":80,\"peso\":1000001",
        ",\"altura\":80,\"absorcao\":-1,\"vida\":5",
        ",\"altura\":80,\"absorcao\":0,\"vida\":0",
        ",\"altura\":80,\"absorcao\":10001,\"vida\":5",
    ] {
        assert_eq!(err(&square(more)), MapError::OutOfRange, "{more}");
    }
    for (more, key) in [
        ("", "altura"),
        (",\"altura\":80,\"vida\":5", "absorcao"),
        (",\"altura\":80,\"absorcao\":5", "vida"),
    ] {
        assert_eq!(err(&square(more)), MapError::MissingField(key));
    }
    assert_eq!(
        err(&square(",\"altura\":80,\"cor\":1")),
        MapError::UnknownField("objeto")
    );
    assert_eq!(
        err(&object("sofa", SQUARE, ",\"altura\":80")),
        MapError::BadValue("tipo")
    );
}

#[test]
fn two_hundred_at_most() {
    let table = object("mesa", SQUARE, ",\"altura\":80");
    let list = |n: usize| {
        text(
            6,
            &format!(",\"objetos\":[{}]", vec![table.as_str(); n].join(",")),
        )
    };
    assert_eq!(read(&list(200)).objects().len(), 200);
    assert_eq!(
        Map::from_json(&list(201)),
        Err(GridError::Map(MapError::OutOfRange))
    );
}

/// Dois mapas que só diferem nos objetos dão ao jogador o mesmo mapa, byte a byte, com a mesma versão.
#[test]
fn the_players_get_none() {
    let door = r#"{"de":[0,500],"ate":[100,500],"espessura":10,"tipo":"porta","estado":"fechada","secreta":false,"quem_abre":"todos"}"#;
    let with_door = |t: String| t.replace("\"muros\":[]", &format!("\"muros\":[{door}]"));
    let table = format!(
        ",\"objetos\":[{}]",
        object("mesa", SQUARE, ",\"altura\":80")
    );
    for (some, none) in [
        (text(6, &table), text(4, "")),
        (with_door(text(6, &table)), with_door(text(4, ""))),
    ] {
        let (some, none) = (read(&some), read(&none));
        assert_eq!(some.players_json(), none.players_json());
        assert!(some.for_players().objects().is_empty());
        assert_eq!(some.for_players(), none.for_players());
        assert_eq!(
            some.for_players().without_floor(),
            none.for_players().without_floor()
        );
        assert!(some.without_floor().objects().is_empty());
    }
}

/// O pé vai ao chão mais baixo que o contorno toca, e o topo sai do mais alto entre os cantos e o centro.
#[test]
fn the_sides_stand_on_the_floor() {
    let o = one("mesa", "");
    let heights = |g: &Ground| -> Vec<_> { o.sides(g).iter().map(|w| w.heights()).collect() };
    assert_eq!(heights(&Ground::new(Vec::new())), vec![Some((0, 80)); 4]);
    let level = |points: Vec<Point>, z| Ground::new(vec![GroundLevel::new(points, Slope::Flat(z))]);
    // um estrado só debaixo do centro, e um só debaixo de um canto
    let middle = level(vec![p(170, 130), p(190, 130), p(190, 150), p(170, 150)], 30);
    assert_eq!(heights(&middle), vec![Some((0, 110)); 4]);
    let pit = level(vec![p(90, 90), p(110, 90), p(110, 110), p(90, 110)], -40);
    assert_eq!(heights(&pit), vec![Some((-40, 80)); 4]);
    // o centro no buraco: o pé desce com ele, e o topo fica, apoiado nos cantos
    let hole = level(
        vec![p(170, 130), p(190, 130), p(190, 150), p(170, 150)],
        -30,
    );
    assert_eq!(heights(&hole), vec![Some((-30, 80)); 4]);
    // os lados fecham a volta
    let ends: Vec<_> = o.sides(&middle).iter().map(|w| (w.a(), w.b())).collect();
    let (a, b, c, d) = (p(100, 100), p(260, 100), p(260, 180), p(100, 180));
    assert_eq!(ends, vec![(a, b), (b, c), (c, d), (d, a)]);
    assert_eq!(o.center(), Some(p(180, 140)));
}

/// A taverna, o mapa pronto com objetos: lê, traz os oito tipos, cada objeto tem o lugar dele e nenhum fica no caminho das portas.
#[test]
fn the_tavern_has_every_object() {
    let text = include_str!("../maps/taverna/mapa.json");
    let m = read(text);
    for kind in ObjectKind::ALL {
        assert!(m.objects().iter().any(|o| o.kind == kind), "{kind:?}");
    }
    let furnished = Objects::default().furnish(&m).into_owned();
    let walk = |route: &[(i32, i32)]| {
        let route: Vec<_> = route.iter().map(|&(x, y)| p(x, y)).collect();
        let open: Vec<_> = furnished
            .openings()
            .iter()
            .map(|o| (o.wall(), DoorState::Open))
            .collect();
        check_path(25, &route, &furnished.path_walls_with(&open), &[], &[]).is_ok()
    };
    // da rua ao depósito, com as portas abertas, sem encostar em nada
    assert!(walk(&[(600, 900), (720, 460), (950, 460), (1050, 460)]));
    // e a mesa barra quem vai reto
    assert!(!walk(&[(150, 240), (420, 240)]));
}
