//! O objeto que cai (29/12/2026): quem está sob a faixa da queda, os dados pelo peso e quem tem força para o tombar.

mod table;

use centelha_grid::board::objects::Objects;
use centelha_grid::board::{Board, Intent, Owner, Piece, Role, apply, validate};
use centelha_grid::clock::Mode;
use centelha_grid::map::{Map, Pose};
use centelha_grid::rules::{falling_dice, topples};
use centelha_grid::{Dir, geometry};
use proptest::prelude::*;
use table::{bad, p, piece};

/// Uma estante de 2 m, com 40 cm no rumo da queda, e a dobradiça em x = 1000: caída para o x crescente, vai até 1200, com y de 900
/// a 1000 e 40 cm de altura. `floors` são os pisos a mais.
fn shelf(floors: &str) -> Map {
    let text = format!(
        r#"{{"version":6,"nome":"m","fonte":"Centelha","licenca":"x","largura":2000,"altura":2000,"beiras":[],"muros":[],
        "regioes":[{{"tipo":"piso","pontos":[[0,0],[2000,0],[2000,2000],[0,2000]]}}{floors}],
        "objetos":[{{"tipo":"estante","pontos":[[960,900],[1000,900],[1000,1000],[960,1000]],"altura":200}}]}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

/// Um piso em `height`, de x = `from` a x = `to`.
fn floor(height: i32, from: i32, to: i32) -> String {
    format!(
        r#",{{"tipo":"piso","altura":{height},"pontos":[[{from},0],[{to},0],[{to},2000],[{from},2000]]}}"#
    )
}

fn fall(map: &Map) -> Pose {
    let o = &map.objects()[0];
    let east = Dir::new(1, 0).unwrap_or_else(|_| bad("rumo"));
    let center = o.center().unwrap_or_else(|| bad("centro"));
    let pose = o.posed((center, east, Some(east)), (map.width(), map.height()));
    pose.unwrap_or_else(|| bad("queda"))
}

fn put(map: &Map, pieces: &[Piece]) -> Board {
    let mut board = Board::new(map, Mode::Pgr);
    for (id, body) in (1..).zip(pieces) {
        let it = Intent::Place {
            piece: id,
            body: *body,
        };
        let events = validate(&board, map, Role::Master, &it);
        for e in events.unwrap_or_else(|e| bad(&format!("{body:?}: {e}"))) {
            assert_eq!(apply(&mut board, map, &e), Ok(()));
        }
    }
    board
}

fn at(x: i32, y: i32) -> Piece {
    piece(x, y, Owner::Master)
}

fn caught(map: &Map, pieces: &[Piece]) -> Vec<u32> {
    Objects::beneath(&put(map, pieces), map, 0, &fall(map))
}

#[test]
fn the_strip_catches_who_is_in_it() {
    let map = shelf("");
    let outline = fall(&map).outline;
    assert_eq!(
        outline,
        [p(1000, 900), p(1200, 900), p(1200, 1000), p(1000, 1000)]
    );
    // no meio; a base entra 1 cm; só encosta; atrás dela; ao lado
    let pieces = [
        at(1100, 950),
        at(1224, 950),
        at(1100, 1025),
        at(900, 950),
        at(1100, 870),
    ];
    assert_eq!(caught(&map, &pieces), [1, 2]);
    // o enxame é pego pela base inteira, e não pelo raio de um só
    let wide = Piece {
        swarm: Some(2),
        ..at(1210, 950)
    };
    assert_eq!(caught(&map, &[wide]), [1]);
    // a caída e o enxame também, e a escondida conta para o Mestre
    let down = Piece {
        standing: false,
        ..at(1050, 950)
    };
    let swarm = Piece {
        swarm: Some(2),
        ..at(1180, 950)
    };
    let mut board = put(&map, &[down, swarm]);
    assert_eq!(Objects::beneath(&board, &map, 0, &fall(&map)), [1, 2]);
    let hide = Intent::Hide {
        piece: 2,
        mark: false,
    };
    let events = validate(&board, &map, Role::Master, &hide).unwrap_or_default();
    assert!(!events.is_empty());
    for e in events {
        assert_eq!(apply(&mut board, &map, &e), Ok(()));
    }
    assert_eq!(Objects::beneath(&board, &map, 0, &fall(&map)), [1, 2]);
}

/// Sem queda, sem objeto, ou já no chão ou em pedaços: ninguém.
#[test]
fn only_a_whole_standing_object_falls() {
    use centelha_grid::board::objects::Kept;
    use centelha_grid::door::Hurt;
    let map = shelf("");
    let board = put(&map, &[at(1100, 950)]);
    let to = fall(&map);
    assert_eq!(Objects::beneath(&board, &map, 0, &to), [1]);
    assert!(Objects::beneath(&board, &map, 1, &to).is_empty());
    let upright = Pose {
        fallen: None,
        ..to.clone()
    };
    assert!(Objects::beneath(&board, &map, 0, &upright).is_empty());
    let broken = Kept {
        hurt: Some(Hurt { left: 0, max: 20 }),
        ..Kept::default()
    };
    let lying = Kept {
        pose: Some(to.clone()),
        ..Kept::default()
    };
    for kept in [broken, lying] {
        let mut b = board.clone();
        assert!(b.objects_mut().keep(&map, 0, kept));
        assert!(Objects::beneath(&b, &map, 0, &to).is_empty());
    }
}

/// O chão de quem está na faixa: igual, mais alto e mais baixo que o da estante.
#[test]
fn the_ground_above_and_below() {
    // um degrau no meio da faixa, fora das pontas e do meio dela: o objeto se apoia no chão de antes
    let one = |height, x| {
        let map = shelf(&floor(height, 1110, 1190));
        !caught(&map, &[at(x, 950)]).is_empty()
    };
    // até o topo do objeto caído pega sempre; daí para cima, o arco: a 1,25 m da dobradiça ele passa a perto de 156 cm do chão
    assert!(one(0, 1150) && one(39, 1150));
    assert!(one(156, 1150));
    assert!(!one(157, 1150));
    // a 1,45 m, a perto de 137
    assert!(one(137, 1170));
    assert!(!one(138, 1170));
    // o arco pega o enxame pela base inteira: pelo raio de um só, a 1,48 m, seria perto de 134
    let map = shelf(&floor(150, 1110, 1190));
    let swarm = Piece {
        swarm: Some(2),
        ..at(1150, 950)
    };
    assert_eq!(caught(&map, &[swarm]), [1]);
    // na ponta da faixa o arco já está no chão, e só o objeto caído, de 40 cm, pega
    for (height, hit) in [(39, true), (40, false)] {
        let map = shelf(&floor(height, 1201, 2000));
        assert_eq!(!caught(&map, &[at(1224, 950)]).is_empty(), hit, "{height}");
    }
    // apoiada num estrado alto no meio da faixa, ela não chega a quem cabe embaixo dela
    for (height, hit) in [(169, true), (170, false)] {
        let map = shelf(&floor(height, 1060, 1140));
        assert_eq!(!caught(&map, &[at(1170, 950)]).is_empty(), hit, "{height}");
    }
    // com o chão mais alto na faixa toda, ela se apoia nele; à altura do topo dela de pé, ou acima, ninguém é pego
    let near = |height| {
        let map = shelf(&floor(height, 1001, 2000));
        !caught(&map, &[at(1026, 950)]).is_empty()
    };
    assert!(near(199));
    assert!(!near(200));
}

/// O buraco no meio da faixa: a estante fica apoiada nas duas pontas, e quem cabe todo embaixo escapa.
#[test]
fn who_fits_in_the_pit_escapes() {
    for (depth, hit) in [(169, true), (170, false), (400, false)] {
        let map = shelf(&floor(-depth, 1060, 1140));
        assert_eq!(!caught(&map, &[at(1100, 950)]).is_empty(), hit, "{depth}");
    }
}

#[test]
fn the_dice_and_the_strength() {
    let dice = [1, 35, 36, 220, 221, 1_800, 1_801].map(falling_dice);
    assert_eq!(
        dice,
        [Some(1), Some(1), Some(2), Some(2), Some(3), Some(3), None]
    );
    // P é 2 × 10, e metade do peso vai até ele
    assert_eq!([39, 40, 41].map(|kg| topples(10, kg)), [true, true, false]);
    assert!(!topples(0, 1) && topples(u32::MAX, u32::MAX));
}

proptest! {
    /// Num chão só, é pego quem tem a base dentro da faixa, e mais ninguém: tirados os pegos, a estante caída não fica em cima de
    /// ninguém.
    #[test]
    fn on_flat_ground_it_is_the_plan(list in prop::collection::vec((1000..1300_i32, 800..1100_i32), 1..6), turned in 0..8_i32) {
        let map = shelf("");
        let mut board = Board::new(&map, Mode::Pgr);
        for (id, &(x, y)) in (1..).zip(&list) {
            let it = Intent::Place { piece: id, body: at(x, y) };
            for e in validate(&board, &map, Role::Master, &it).unwrap_or_default() {
                prop_assert_eq!(apply(&mut board, &map, &e), Ok(()));
            }
        }
        let rumo = [(1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1), (0, -1), (1, -1)][turned as usize];
        let (Ok(east), Ok(to)) = (Dir::new(1, 0), Dir::new(rumo.0, rumo.1)) else {
            return Err(TestCaseError::reject("rumo"));
        };
        let o = &map.objects()[0];
        let pose = o.center().and_then(|c| o.posed((c, east, Some(to)), (2000, 2000)));
        let Some(pose) = pose else { return Err(TestCaseError::reject("queda")) };
        let got = Objects::beneath(&board, &map, 0, &pose);
        let sides = || pose.outline.iter().zip(pose.outline.iter().cycle().skip(1));
        let cross = |a: &geometry::Point, b: &geometry::Point, q: geometry::Point| {
            let (ux, uy) = (i64::from(b.x() - a.x()), i64::from(b.y() - a.y()));
            ux * i64::from(q.y() - a.y()) - uy * i64::from(q.x() - a.x())
        };
        let want: Vec<u32> = board.pieces().iter().filter(|(_, q)| {
            let within = sides().all(|(a, b)| cross(a, b, q.pos) >= 0) || sides().all(|(a, b)| cross(a, b, q.pos) <= 0);
            within || sides().any(|(a, b)| geometry::dist2_point_segment(q.pos, *a, *b).cmp_int(625).is_lt())
        }).map(|(&id, _)| id).collect();
        prop_assert_eq!(got, want);
    }
}
