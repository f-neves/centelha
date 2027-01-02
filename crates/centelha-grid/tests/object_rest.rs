//! Em que chão o objeto se apoia: o mais alto entre os cantos e o meio dele. O que cai por cima de um buraco fica na beira.

mod table;

use centelha_grid::board::objects::Kept;
use centelha_grid::board::view::{Audience, seen_now};
use centelha_grid::board::{Board, Intent, Owner, Role, apply, validate};
use centelha_grid::clock::Mode;
use centelha_grid::map::Map;
use centelha_grid::sight::{CoverLevel, Viewer};
use centelha_grid::stance::Stance;
use centelha_grid::{Dir, Point};
use table::{bad, p, piece};

/// Uma estante de 2 m de altura e 1 m de lado, que caída para o x crescente vai de (1000, 900) a (1200, 1000), com 1 m de altura.
/// `floors` são os pisos a mais. Um murinho de 1,4 m em y = 600 deixa ver só o que passa por cima dele.
fn shelf(floors: &str) -> Map {
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"beiras":[],
        "muros":[{{"de":[0,600],"ate":[2000,600],"espessura":0,"tapa":true,"topo":140}}],
        "regioes":[{{"tipo":"piso","pontos":[[0,0],[2000,0],[2000,2000],[0,2000]]}}{floors}],
        "objetos":[{{"tipo":"estante","pontos":[[900,900],[1000,900],[1000,1000],[900,1000]],"altura":200}}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

/// Um piso em `height`, de x = `from` a x = `to`, um pouco mais largo que a estante.
fn floor(height: i32, from: i32, to: i32) -> String {
    format!(
        r#",{{"tipo":"piso","altura":{height},"pontos":[[{from},880],[{to},880],[{to},1020],[{from},1020]]}}"#
    )
}

/// O tabuleiro com a estante já no chão, e uma peça do grupo em (1100, 400).
fn fallen(map: &Map) -> Board {
    let mut board = Board::new(map, Mode::Pgr);
    let body = piece(1100, 400, Owner::Player(1));
    let events = validate(&board, map, Role::Master, &Intent::Place { piece: 1, body });
    for e in events.unwrap_or_else(|e| bad(&e.to_string())) {
        assert_eq!(apply(&mut board, map, &e), Ok(()));
    }
    let o = &map.objects()[0];
    let east = Dir::new(1, 0).unwrap_or_else(|_| bad("rumo"));
    let center = o.center().unwrap_or_else(|| bad("centro"));
    let pose = o.posed((center, east, Some(east)), (map.width(), map.height()));
    assert!(pose.is_some());
    let kept = Kept {
        pose,
        ..Kept::default()
    };
    assert!(board.objects_mut().keep(map, 0, kept));
    board
}

/// O pé e o topo da estante caída.
fn heights(floors: &str) -> Option<(i32, i32)> {
    let map = shelf(floors);
    let now = fallen(&map).objects().furnish(&map);
    now.walls().last().and_then(|w| w.heights())
}

fn cover(floors: &str) -> CoverLevel {
    let map = shelf(floors);
    let now = fallen(&map).objects().furnish(&map);
    let at = |pos: Point| Viewer {
        pos,
        radius: 25,
        foot: 0,
        height: 170,
        stance: Stance::Upright,
    };
    let sight = now.sight();
    let ground = now.ground();
    let got = sight.cover(Some(&ground), at(p(1100, 700)), at(p(1100, 1050)));
    got.level
}

/// A estante fica nas duas beiras do buraco: cobre quem está atrás e aparece por cima do murinho como se ele não existisse.
#[test]
fn over_a_pit_it_rests_on_the_edges() {
    let pit = floor(-300, 1050, 1150);
    assert_eq!(heights(""), Some((0, 100)));
    assert_eq!(heights(&pit).map(|h| h.1), Some(100));
    assert_ne!(cover(""), CoverLevel::Open);
    assert_eq!(cover(&pit), cover(""));
    for floors in ["", &pit] {
        let map = shelf(floors);
        let seen = seen_now(&fallen(&map), &map, Audience::Players);
        assert!(seen.objects.contains(&0), "{floors}");
    }
}

/// Toda dentro do buraco, mesmo rente às paredes dele, ela fica no fundo.
#[test]
fn inside_the_pit_it_rests_on_the_bottom() {
    for (from, to) in [(980, 1220), (1000, 1200)] {
        assert_eq!(heights(&floor(-300, from, to)), Some((-300, -200)));
    }
}

/// Uma ponta só na beira, ou o meio num estrado, já a segura. Encostar num degrau não é apoiar: rente a ele, ela não sobe.
#[test]
fn an_end_or_the_middle_holds_it_and_a_touch_does_not() {
    assert_eq!(heights(&floor(-300, 1000, 1150)).map(|h| h.1), Some(100));
    assert_eq!(heights(&floor(50, 1060, 1140)), Some((0, 150)));
    // rente ao estrado, e com 2, 3 e 4 cm por cima dele
    for (from, top) in [(1200, 100), (1198, 100), (1197, 150), (1196, 150)] {
        assert_eq!(heights(&floor(50, from, 1400)), Some((0, top)), "{from}");
    }
    assert_eq!(heights(&floor(50, 800, 1000)), Some((0, 100)));
}

/// O topo da estante de pé, com o contorno `outline` no lugar do dela.
fn standing(outline: &str, floors: &str) -> Option<i32> {
    let old = "[[900,900],[1000,900],[1000,1000],[900,1000]]";
    let text = shelf(floors).to_json();
    assert!(text.contains(old), "{text}");
    let map = Map::from_json(&text.replace(old, outline)).unwrap_or_else(|e| bad(&e.to_string()));
    let now = Board::new(&map, Mode::Pgr).objects().furnish(&map);
    now.walls().last().and_then(|w| w.heights()).map(|h| h.1)
}

/// De pé, a conta é a mesma. E o objeto miúdo, até o menor que o mapa aceita, não lê o chão ao lado dele.
#[test]
fn standing_and_tiny() {
    let square = |side: i32| {
        let end = 900 + side;
        format!("[[900,900],[{end},900],[{end},{end}],[900,{end}]]")
    };
    assert_eq!(standing(&square(100), &floor(-300, 920, 980)), Some(200));
    for side in 1..=8 {
        let end = 900 + side;
        let beside = |from, to| standing(&square(side), &floor(50, from, to));
        assert_eq!(beside(end + 1, 1000), Some(200), "{side}");
        assert_eq!(beside(800, 899), Some(200), "{side}");
        assert_eq!(beside(800, 1000), Some(250), "{side}");
    }
}

/// Girada um oitavo, rente a um estrado também girado, ela não sobe; com uns 6 cm por cima dele, sobe.
#[test]
fn turned_beside_a_turned_step() {
    let top = |by: i32| {
        let corners = [(950, 879), (1021, 950), (1121, 850), (1050, 779)];
        let corners = corners.map(|(x, y)| format!("[{},{}]", x - by, y + by));
        let step = corners.join(",");
        let map = shelf(&format!(
            r#",{{"tipo":"piso","altura":50,"pontos":[{step}]}}"#
        ));
        let o = &map.objects()[0];
        let turn = Dir::new(1, 1).unwrap_or_else(|_| bad("rumo"));
        let pose = o.posed((p(950, 950), turn, None), (map.width(), map.height()));
        let outline = pose.as_ref().map(|q| q.outline.clone());
        let outline = outline.unwrap_or_else(|| bad("giro"));
        assert!(outline.contains(&p(950, 879)) && outline.contains(&p(1021, 950)));
        let mut board = Board::new(&map, Mode::Pgr);
        let kept = Kept {
            pose,
            ..Kept::default()
        };
        assert!(board.objects_mut().keep(&map, 0, kept));
        let now = board.objects().furnish(&map);
        now.walls().last().and_then(|w| w.heights()).map(|h| h.1)
    };
    assert_eq!([0, 4].map(top), [Some(200), Some(250)]);
}
