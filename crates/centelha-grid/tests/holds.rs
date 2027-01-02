//! O apoio na parede e no teto (ADR 0024, fatia 2): o instantâneo 8, o hash, os eventos e as recusas da leitura, sem gesto que o use.

mod table;

use centelha_grid::Dir;
use centelha_grid::board::{
    ApplyError, Board, BoardError, Climber, Climbing, Event, EventKind, Face, Hold, HpGesture,
    Intent, Owner, Role, VERSION, apply, foot, redo_piece, replay, undo, undo_piece, validate,
    wire,
};
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::geometry::dist2_segment_segment;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::path::Wall;
use centelha_grid::wounds::{Harm, Wounds};
use proptest::prelude::*;
use table::{World, bad, p, piece};

const GM: Role = Role::Master;

/// O teto de 300 vai até x = 600. Os muros: 0, até o teto, com a secreta (1) no fim; 2, torto e sem teto; 3, com topo; 4, com base;
/// 5, uma porta comum.
const MAP: &str = r#"{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1200, "altura": 1000,
    "regioes": [{"tipo": "piso", "pontos": [[0, 0], [600, 0], [600, 1000], [0, 1000]], "teto": 300}], "beiras": [], "muros": [
    {"de": [200, 400], "ate": [500, 400], "espessura": 20, "tapa": true},
    {"de": [500, 400], "ate": [600, 400], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre"},
    {"de": [700, 100], "ate": [1000, 500], "espessura": 15, "tapa": true},
    {"de": [100, 600], "ate": [300, 600], "espessura": 20, "tapa": true, "topo": 150},
    {"de": [100, 800], "ate": [300, 800], "espessura": 20, "tapa": true, "base": 100},
    {"de": [700, 700], "ate": [800, 700], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos"}]}"#;

fn the_map() -> Map {
    Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")))
}

fn up() -> Dir {
    Dir::new(0, 1).unwrap_or_else(|_| bad("direção"))
}

fn climbing(ceiling: bool) -> Climbing {
    Climbing {
        pace: Pace {
            movement_cm: 200,
            dash_cm: 300,
            run_cm: 0,
        },
        ceiling,
    }
}

fn wall(wall: usize, face: Face, along: i32, z: i32) -> Hold {
    Hold::Wall {
        wall,
        face,
        along,
        z,
        facing: up(),
    }
}

/// A 1 do jogador; a 3 do Mestre, que escala e vai ao teto; e a 4, que escala e não vai.
fn scene(m: &Map, climbs: bool) -> World {
    let mut w = World::new(Board::new(m, Mode::Pgr), m);
    for (id, at, owner, ceiling) in [
        (1, (300, 300), Owner::Player(7), None),
        (3, (400, 200), Owner::Master, Some(true)),
        (4, (900, 900), Owner::Master, Some(false)),
    ] {
        let body = piece(at.0, at.1, owner);
        let climbing = ceiling.filter(|_| climbs).map(climbing);
        let kind = EventKind::Placed {
            piece: id,
            body,
            hp: None,
            climbing,
        };
        assert_eq!(go(&mut w, m, kind), Ok(()));
    }
    w
}

/// Aplica o evento feito à mão, e confere o que se guarda, o JSON e o refazer pelos eventos.
fn go(w: &mut World, m: &Map, kind: EventKind) -> Result<(), ApplyError> {
    let e = Event {
        v: kind.version(),
        seq: w.board.seq() + 1,
        kind,
    };
    let text = wire::event_to_json(&e).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(wire::event_from_json(&text).as_ref(), Ok(&e), "{text}");
    let before = w.board.clone();
    if let Err(why) = apply(&mut w.board, m, &e) {
        assert_eq!(w.board, before);
        return Err(why);
    }
    w.send(m, std::slice::from_ref(&e));
    w.log.push(e);
    kept(&w.board, m);
    assert_eq!(replay(&w.base, m, &w.log).as_ref(), Ok(&w.board));
    Ok(())
}

fn kept(b: &Board, m: &Map) -> u8 {
    let bytes = b.encode().unwrap_or_default();
    assert_eq!(Board::read(&bytes, m).as_ref(), Ok(b));
    assert_eq!(bytes[3] == VERSION, !b.climbers().is_empty());
    bytes[3]
}

/// Leva a peça ao ponto do chão do apoio.
fn to(w: &mut World, m: &Map, id: u32, at: (i32, i32), hold: Option<Hold>) -> bool {
    let kind = EventKind::Repositioned {
        piece: id,
        to: p(at.0, at.1),
        hold,
    };
    go(w, m, kind).is_ok()
}

fn hold_of(b: &Board, id: u32) -> Option<Hold> {
    b.climbers().get(id).and_then(|c| c.hold)
}

#[test]
fn it_is_kept_and_it_is_version_eight() {
    let m = the_map();
    let plain = scene(&m, false);
    assert_eq!(kept(&plain.board, &m), 3);
    let mut w = scene(&m, true);
    assert_eq!(kept(&w.board, &m), 8);
    let floor = w.board.hash();
    assert_ne!(floor, plain.board.hash());
    let mut seen = vec![floor];
    // encostada de cada lado do muro 0, subindo, e no teto
    for (at, hold) in [
        ((300, 365), wall(0, Face::Left, 100, 100)),
        ((300, 365), wall(0, Face::Left, 100, 300)),
        ((300, 435), wall(0, Face::Right, 100, 300)),
        ((300, 435), Hold::Ceiling { z: 300 }),
    ] {
        assert!(to(&mut w, &m, 3, at, Some(hold)), "{hold:?}");
        assert_eq!(hold_of(&w.board, 3), Some(hold));
        seen.push(w.board.hash());
    }
    assert!(to(&mut w, &m, 3, (400, 200), None));
    assert_eq!(hold_of(&w.board, 3), None);
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), 5);
    // sem ninguém que escale, volta à versão e ao hash de antes
    for id in [3, 4] {
        assert_eq!(go(&mut w, &m, EventKind::Removed { piece: id }), Ok(()));
    }
    assert_eq!(kept(&w.board, &m), 3);
}

/// Os bytes da parte nova, um a um, e o que a leitura recusa.
#[test]
fn the_bytes_are_fixed_and_strict() {
    let m = the_map();
    let mut w = scene(&m, true);
    let on = wall(0, Face::Left, 100, 150);
    assert!(to(&mut w, &m, 3, (300, 365), Some(on)));
    let bytes = w.board.encode().unwrap_or_default();
    // duas: a 3 (200, 300, 0, com teto), na parede 0, à esquerda, s 100, z 150, para (0, 1); e a 4, sem teto, no chão
    let tail = [
        2, 3, 0x90, 3, 0xd8, 4, 0, 1, 1, 0, 0, 0xc8, 1, 0xac, 2, 0, 2, 4, 0x90, 3, 0xd8, 4, 0, 0, 0,
    ];
    let at = bytes.len() - tail.len();
    assert_eq!(bytes[at..], tail);
    let read = |tail: &[u8]| Board::read(&[&bytes[..at], tail].concat(), &m).err();
    let with = |i: usize, v: u8| {
        let mut t = tail;
        t[i] = v;
        read(&t)
    };
    let invalid = Some(BoardError::Invalid);
    assert_eq!(read(&tail), None);
    // a 8 sem ninguém na lista
    assert_eq!(read(&[0]), invalid);
    // o `pos` que não bate com a parede: o lugar ao longo dela, a face e o muro
    assert_eq!(with(11, 0xca), invalid);
    assert_eq!(with(10, 1), invalid);
    assert_eq!(with(9, 3), invalid);
    assert_eq!(with(9, 9), invalid);
    // só a altura muda: 100 serve
    assert_eq!(with(14, 1), None);
    // o apoio do ar e o que não existe
    assert_eq!(with(8, 3), invalid);
    assert_eq!(with(8, 4), invalid);
    assert_eq!(with(24, 3), invalid);
    // a direção sem reduzir, os sinais, a ordem, a peça que não existe, e o passo zerado
    assert_eq!(with(16, 4), invalid);
    assert_eq!(with(7, 2), invalid);
    assert_eq!(with(17, 3), Some(BoardError::Order));
    assert_eq!(with(17, 5), invalid);
    assert_eq!(read(&[1, 4, 0, 0, 0, 0, 0]), invalid);
    // o teto: só quem pode ir, e na altura dele
    let ceiling = |id: u8, may: u8, z: u8| read(&[1, id, 2, 0, 0, may, 2, z, 4]);
    assert_eq!(ceiling(3, 1, 0xd8), None);
    assert_eq!(ceiling(3, 0, 0xd8), invalid);
    assert_eq!(ceiling(3, 1, 0xda), invalid);
    // onde não há teto
    assert_eq!(ceiling(4, 1, 0xd8), invalid);
    // as versões de antes não levam a lista
    let mut seven = bytes.clone();
    seven[3] = 7;
    assert_eq!(Board::decode(&seven).err(), Some(BoardError::Trailing));
    for n in 0..tail.len() {
        assert!(read(&tail[..n]).is_some(), "{n}");
    }
    assert_eq!(
        read(&[&tail[..], &[0]].concat()),
        Some(BoardError::Trailing)
    );
}

#[test]
fn where_it_holds() {
    let m = the_map();
    let mut w = scene(&m, true);
    let right = Face::Right;
    for (id, at, hold, fits) in [
        // até o teto, e do chão em diante
        (3, (300, 435), wall(0, right, 100, 0), true),
        (3, (300, 435), wall(0, right, 100, 300), true),
        (3, (300, 435), wall(0, right, 100, 301), false),
        (3, (300, 435), wall(0, right, 100, -1), false),
        // as pontas do muro
        (3, (200, 435), wall(0, right, 0, 50), true),
        (3, (500, 435), wall(0, right, 300, 50), true),
        (3, (501, 435), wall(0, right, 301, 50), false),
        (3, (199, 435), wall(0, right, -1, 50), false),
        // a secreta que o grupo não conhece é muro; a porta comum não
        (3, (550, 435), wall(1, right, 50, 50), true),
        (4, (750, 735), wall(5, right, 50, 50), false),
        // o topo e a base do muro
        (3, (200, 635), wall(3, right, 100, 150), true),
        (3, (200, 635), wall(3, right, 100, 151), false),
        (3, (200, 835), wall(4, right, 100, 99), false),
        (3, (200, 835), wall(4, right, 100, 100), true),
        // sem topo nem teto, 2 m: a base de raio 25 encosta no muro 2, que vai por (3, 4)
        (4, (824, 320), wall(2, right, 250, 200), true),
        (4, (824, 320), wall(2, right, 250, 201), false),
        // quem não pode ir ao teto sobe a parede
        (4, (300, 435), wall(0, right, 100, 300), true),
        (4, (300, 435), Hold::Ceiling { z: 300 }, false),
        (3, (300, 435), Hold::Ceiling { z: 299 }, false),
        (3, (700, 900), Hold::Ceiling { z: 300 }, false),
        // quem não escala
        (1, (300, 435), wall(0, right, 100, 0), false),
        (1, (300, 435), Hold::Ceiling { z: 300 }, false),
    ] {
        assert_eq!(to(&mut w, &m, id, at, Some(hold)), fits, "{id} {hold:?}");
    }
    // no mapa sem teto, ninguém vai a ele
    let bare = Map::from_json(&MAP.replace(", \"teto\": 300", ""));
    let bare = bare.unwrap_or_else(|e| bad(&format!("{e}")));
    let mut w = scene(&bare, true);
    assert!(!to(
        &mut w,
        &bare,
        3,
        (300, 435),
        Some(Hold::Ceiling { z: 300 })
    ));
    assert!(to(
        &mut w,
        &bare,
        3,
        (300, 435),
        Some(wall(0, right, 100, 200))
    ));
    assert!(!to(
        &mut w,
        &bare,
        3,
        (300, 435),
        Some(wall(0, right, 100, 201))
    ));
}

/// O `movida` também diz o apoio final, e sem ele a peça volta ao chão.
#[test]
fn the_move_says_the_last_hold() {
    let m = the_map();
    let mut w = scene(&m, true);
    let walk = |from: (i32, i32), to: (i32, i32), hold| EventKind::Moved {
        piece: 3,
        path: vec![p(from.0, from.1), p(to.0, to.1)],
        cost: 1,
        hold,
    };
    let on = Some(wall(0, Face::Left, 200, 200));
    let wrong = walk((400, 200), (400, 364), on);
    assert_eq!(go(&mut w, &m, wrong), Err(ApplyError::Mismatch));
    assert_eq!(go(&mut w, &m, walk((400, 200), (400, 365), on)), Ok(()));
    assert_eq!(hold_of(&w.board, 3), on);
    assert_eq!(go(&mut w, &m, walk((400, 365), (400, 200), None)), Ok(()));
    assert_eq!(hold_of(&w.board, 3), None);
}

/// Quem cai, desmaia ou perde a parede está no chão.
#[test]
fn who_loses_the_hold_is_on_the_floor() {
    let m = the_map();
    let high = Some(Hold::Ceiling { z: 300 });
    let on_secret = Some(wall(1, Face::Right, 50, 100));
    let life = Wounds::new(10, 0, 0, 0).ok();
    let give = Intent::AdjustHp { piece: 3, hp: life };
    let hurt = |n| Intent::Hp {
        piece: 3,
        gesture: HpGesture::Hurt(Harm::Lethal, n),
    };
    let does = |w: &mut World, it: &Intent| {
        for e in validate(&w.board, &m, GM, it).unwrap_or_else(|e| bad(&format!("{it:?}: {e}"))) {
            assert_eq!(go(w, &m, e.kind), Ok(()));
        }
    };
    let mut w = scene(&m, true);
    assert!(to(&mut w, &m, 3, (550, 435), high));
    does(&mut w, &give);
    does(&mut w, &hurt(3));
    assert_eq!(hold_of(&w.board, 3), high);
    let mut down = w.clone();
    does(&mut down, &Intent::Down { piece: 3 });
    assert_eq!(hold_of(&down.board, 3), None);
    // caída, ela não sobe
    assert!(!to(&mut down, &m, 3, (550, 435), high));
    does(&mut w, &hurt(7));
    assert_eq!(hold_of(&w.board, 3), None);
    assert!(!to(&mut w, &m, 3, (550, 435), high));
    // a secreta que se abre, e a que só se revela. Quem está no teto fica
    for state in [DoorState::Open, DoorState::Closed] {
        let mut w = scene(&m, true);
        assert!(to(&mut w, &m, 3, (550, 435), on_secret));
        assert!(to(
            &mut w,
            &m,
            4,
            (550, 365),
            Some(wall(1, Face::Left, 50, 100))
        ));
        assert!(to(&mut w, &m, 4, (550, 365), None));
        let door = |state, revealed| EventKind::Door {
            wall: 1,
            state,
            revealed,
            told: None,
        };
        assert_eq!(go(&mut w, &m, door(DoorState::Open, true)), Ok(()));
        assert_eq!(hold_of(&w.board, 3), None);
        if state == DoorState::Closed {
            assert_eq!(go(&mut w, &m, door(state, false)), Ok(()));
        }
        assert!(!to(&mut w, &m, 3, (550, 435), on_secret));
        assert!(to(&mut w, &m, 3, (550, 435), high));
    }
}

/// Desfazer e refazer, o da mesa e o de uma peça só, em cada troca de apoio.
#[test]
fn it_goes_back_and_forth() {
    let m = the_map();
    let mut w = scene(&m, true);
    let mut states = vec![w.board.climbers().get(3).copied()];
    for (at, hold) in [
        ((300, 365), Some(wall(0, Face::Left, 100, 250))),
        ((300, 365), Some(Hold::Ceiling { z: 300 })),
        ((300, 200), Some(Hold::Ceiling { z: 300 })),
        ((300, 200), None),
    ] {
        assert!(to(&mut w, &m, 3, at, hold));
        states.push(w.board.climbers().get(3).copied());
    }
    let n = states.len() - 1;
    // o da mesa
    let last = w.board.seq();
    let back = undo(&w.base, &m, GM, &w.log, last, None);
    let (_, board) = back.unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(board.climbers().get(3).copied(), states[n - 1]);
    kept(&board, &m);
    // o da peça
    for (redo, order) in [
        (false, (0..n).rev().collect::<Vec<_>>()),
        (true, (1..=n).collect()),
    ] {
        for i in order {
            let turn = if redo { redo_piece } else { undo_piece };
            let (events, board) =
                turn(&w.base, &m, GM, &w.log, 3).unwrap_or_else(|e| bad(&format!("{e}")));
            for e in events {
                assert_eq!(go(&mut w, &m, e.kind), Ok(()));
            }
            assert_eq!(w.board, board);
            assert_eq!(w.board.climbers().get(3).copied(), states[i], "{redo} {i}");
        }
    }
    // também a retirada volta com o que tinha
    assert!(to(
        &mut w,
        &m,
        3,
        (300, 365),
        Some(wall(0, Face::Left, 100, 250))
    ));
    let had = w.board.climbers().get(3).copied();
    assert_eq!(go(&mut w, &m, EventKind::Removed { piece: 3 }), Ok(()));
    let (_, board) =
        undo_piece(&w.base, &m, GM, &w.log, 3).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(board.climbers().get(3).copied(), had);
}

/// A porta secreta em que a peça estava se abriu, só se revelou ou já se fechou: o desfazer dela não a devolve à porta, e segue para
/// trás.
#[test]
fn the_undo_goes_past_the_known_door() {
    let m = the_map();
    let door = |state, revealed| EventKind::Door {
        wall: 1,
        state,
        revealed,
        told: None,
    };
    let (open, shut) = (DoorState::Open, DoorState::Closed);
    let on = Some(wall(1, Face::Right, 50, 100));
    let high = Some(Hold::Ceiling { z: 300 });
    for (doors, leaves) in [
        (vec![door(open, true)], false),
        (vec![door(shut, true)], false),
        (vec![door(open, true), door(shut, false)], false),
        // e quem já saiu dali volta ao lugar, no chão
        (vec![door(open, true)], true),
    ] {
        let mut w = scene(&m, true);
        for (at, hold) in [
            ((300, 200), None),
            ((550, 435), on),
            ((550, 435), high),
            ((550, 435), on),
        ] {
            assert!(to(&mut w, &m, 3, at, hold));
        }
        for kind in &doors {
            assert_eq!(go(&mut w, &m, kind.clone()), Ok(()));
        }
        assert_eq!(hold_of(&w.board, 3), None);
        if leaves {
            assert!(to(&mut w, &m, 3, (300, 200), None));
        }
        let mut seen = Vec::new();
        while let Ok((events, board)) = undo_piece(&w.base, &m, GM, &w.log, 3) {
            for e in events {
                assert_eq!(go(&mut w, &m, e.kind), Ok(()));
            }
            assert_eq!(w.board, board);
            let at = board.pieces().get(3).map(|q| q.pos);
            seen.push((at, hold_of(&board, 3)));
            assert!(seen.len() < 9, "{seen:?}");
        }
        let there = Some(p(550, 435));
        let mut want = vec![
            (there, high),
            (there, None),
            (Some(p(300, 200)), None),
            (Some(p(400, 200)), None),
            (None, None),
        ];
        if leaves {
            want.insert(0, (there, None));
        }
        assert_eq!(seen, want, "{doors:?} {leaves}");
    }
}

/// O piso de outra região, acima do teto: ninguém se apoia dentro dele.
#[test]
fn the_ceiling_is_above_the_floor_there() {
    let goes = |z: i32| {
        let more = format!(
            r#""teto": 300}}, {{"tipo": "piso", "pontos": [[0, 0], [150, 0], [150, 150], [0, 150]], "altura": {z}}}"#
        );
        let m = Map::from_json(&MAP.replace(r#""teto": 300}"#, &more));
        let m = m.unwrap_or_else(|e| bad(&format!("{e}")));
        let mut w = scene(&m, true);
        let high = Some(Hold::Ceiling { z: 300 });
        assert!(to(&mut w, &m, 3, (400, 200), high));
        to(&mut w, &m, 3, (100, 100), high)
    };
    assert!(goes(299));
    assert!(!goes(300));
    assert!(!goes(400));
}

/// O que se escreve é o do ADR, e nada disso passa num pedido.
#[test]
fn the_wire_is_strict() {
    let m = the_map();
    let w = scene(&m, true);
    let text = |e: &Event| wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}")));
    let placed = text(&w.log[1]);
    let climbs = r#","escalada":{"batalha":200,"arranque":300,"corrida":0,"teto":true}"#;
    assert!(placed.contains(climbs), "{placed}");
    assert!(!text(&w.log[0]).contains("escalada"));
    let move_to = |hold: &str| {
        format!(r#"{{"v":1,"seq":4,"tipo":"reposicionada","peca":3,"destino":[300,365]{hold}}}"#)
    };
    let read = |hold: &str| wire::event_from_json(&move_to(hold));
    let on =
        r#","apoio":{"em":"parede","muro":0,"lado":"esquerda","s":100,"z":150,"direcao":[0,1]}"#;
    let high = r#","apoio":{"em":"teto","z":300}"#;
    for good in ["", on, high] {
        let e = read(good).unwrap_or_else(|e| bad(&format!("{good}: {e}")));
        assert_eq!(text(&e), move_to(good));
    }
    for wrong in [
        r#","apoio":null"#.to_owned(),
        r#","apoio":{"em":"chao"}"#.to_owned(),
        high.replace("teto", "ar"),
        high.replace("300", "300,\"muro\":1"),
        on.replace("esquerda", "cima"),
        on.replace("[0,1]", "[0,2]"),
        on.replace("\"s\":100,", ""),
    ] {
        assert!(read(&wrong).is_err(), "{wrong}");
    }
    for wrong in [
        placed.replace("\"batalha\":200", "\"batalha\":0"),
        placed.replace("\"corrida\":0", "\"corrida\":-1"),
        placed.replace(",\"teto\":true", ""),
        placed.replace(climbs, ",\"escalada\":null"),
    ] {
        assert_ne!(wrong, placed);
        assert!(wire::event_from_json(&wrong).is_err(), "{wrong}");
    }
    // o pedido de pôr não diz como ela escala
    let asked = placed.replace("\"seq\":2,", "").replace("colocada", "por");
    assert!(wire::intent_from_json(&asked).is_err());
    assert!(wire::intent_from_json(&asked.replace(climbs, "")).is_ok());
    // o apoio sem a escalada, na peça devolvida
    let body = placed
        .split_once("\"corpo\":")
        .map(|s| s.1.replace(climbs, ""));
    let body = body.unwrap_or_default();
    let back = |more: &str| {
        let body = body.trim_end_matches('}');
        format!(
            r#"{{"v":1,"seq":5,"tipo":"peca_devolvida","peca":3,"evento":4,"estado":{{"corpo":{body}}}{more}}}}}"#
        )
    };
    assert!(wire::event_from_json(&back("")).is_ok(), "{}", back(""));
    assert!(wire::event_from_json(&back(&format!("{climbs}{on}"))).is_ok());
    assert!(wire::event_from_json(&back(on)).is_err());
}

/// O que o grupo recebe não diz a escalada nem o apoio: o número do muro do Mestre mostraria a porta secreta.
#[test]
fn the_players_are_told_nothing() {
    let m = the_map();
    let told = |climbs: bool| {
        let mut w = scene(&m, climbs);
        let ally = EventKind::Allied {
            piece: 3,
            shows_intents: true,
        };
        assert_eq!(go(&mut w, &m, ally), Ok(()));
        let on = climbs.then(|| wall(1, Face::Left, 50, 200));
        let high = climbs.then_some(Hold::Ceiling { z: 300 });
        for (from, to, hold) in [((400, 200), (550, 365), on), ((550, 365), (400, 200), high)] {
            let kind = EventKind::Moved {
                piece: 3,
                path: vec![p(from.0, from.1), p(to.0, to.1)],
                cost: 7,
                hold,
            };
            assert_eq!(go(&mut w, &m, kind), Ok(()));
        }
        (w.lots, wire::view_to_json(&w.view).unwrap_or_default())
    };
    let (with, without) = (told(true), told(false));
    assert!(with.0.iter().any(|lot| lot.contains("movida")));
    assert_eq!(with.0.len(), without.0.len());
    for text in with.0.iter().chain([&with.1]) {
        for word in ["escalada", "parede", "\"teto\""] {
            assert!(!text.contains(word), "{text}");
        }
    }
}

/// A lista vale também com a Vida e com o relógio.
#[test]
fn it_goes_with_the_other_parts() {
    let m = the_map();
    let mut w = scene(&m, true);
    assert!(to(
        &mut w,
        &m,
        3,
        (300, 365),
        Some(wall(0, Face::Left, 100, 250))
    ));
    for it in [
        Intent::AdjustHp {
            piece: 3,
            hp: Wounds::new(10, 1, 0, 0).ok(),
        },
        Intent::Initiative {
            rolls: vec![(1, 12, 6), (3, 12, 5)],
        },
        Intent::CloseTick,
        Intent::CloseTick,
    ] {
        for e in validate(&w.board, &m, GM, &it).unwrap_or_else(|e| bad(&format!("{it:?}: {e}"))) {
            assert_eq!(go(&mut w, &m, e.kind), Ok(()));
        }
    }
    assert_eq!(kept(&w.board, &m), 8);
    let climber = Climber {
        climbing: climbing(true),
        hold: Some(wall(0, Face::Left, 100, 250)),
    };
    assert_eq!(w.board.climbers().get(3), Some(&climber));
}

/// Um lugar em que o primeiro vizinho livre não é o mais perto.
#[test]
fn the_foot_is_the_nearest() {
    let w = Wall::new(p(5000, 5000), p(4448, 5555), 14);
    let w = w.unwrap_or_else(|e| bad(&format!("{e:?}")));
    assert_eq!(foot(&w, Face::Right, 129, 12), Some(p(4895, 5078)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// A conta do `pos`: a base encosta no muro, do lado certo, sem o invadir, e a menos de 2 cm do lugar exato; e cada cm ao
    /// longo dele existe, e nenhum além.
    #[test]
    fn the_foot_touches_the_wall(
        (ax, ay, dx, dy) in (2000..3000i32, 2000..3000i32, -900..900i32, -900..900i32),
        (thickness, radius) in (1..60i32, 1..200i32),
        part in 0.0..=1.0f64,
        right in any::<bool>(),
    ) {
        prop_assume!((dx, dy) != (0, 0));
        let w = Wall::new(p(ax, ay), p(ax + dx, ay + dy), thickness);
        let w = w.unwrap_or_else(|e| bad(&format!("{e:?}")));
        let len = f64::from(dx).hypot(f64::from(dy));
        #[allow(clippy::cast_possible_truncation)]
        let along = (len * part).floor() as i32;
        let face = if right { Face::Right } else { Face::Left };
        let at = foot(&w, face, along, radius);
        let at = at.unwrap_or_else(|| bad(&format!("{w:?} {along}")));
        let reach = i128::from(2 * radius + thickness);
        let apart = dist2_segment_segment(at, at, w.a(), w.b());
        prop_assert!(apart.cmp_int(reach * reach / 4).is_ge());
        // o lugar exato: ao longo do eixo e para fora dele
        let (ux, uy) = (f64::from(dx) / len, f64::from(dy) / len);
        let out = f64::from(2 * radius + thickness) / 2.0 * if right { 1.0 } else { -1.0 };
        let (x, y) = (f64::from(at.x() - ax), f64::from(at.y() - ay));
        let s = f64::from(along);
        let off = (x - (s * ux - out * uy)).hypot(y - (s * uy + out * ux));
        prop_assert!(off < 2.0, "{off}");
        // e nenhum outro ponto livre está mais perto
        for (i, j) in (-3..=3).flat_map(|i| (-3..=3).map(move |j| (i, j))) {
            let q = p(at.x() + i, at.y() + j);
            let free = dist2_segment_segment(q, q, w.a(), w.b());
            // o que passa do limite por menos de 1 cm² fica de fora: pode ser só a sobra da divisão
            if free.cmp_int(reach * reach / 4 + 1).is_lt() {
                continue;
            }
            let (x, y) = (f64::from(q.x() - ax), f64::from(q.y() - ay));
            let d = (x - (s * ux - out * uy)).hypot(y - (s * uy + out * ux));
            prop_assert!(d > off - 1e-9, "{q:?} a {d}, e {at:?} a {off}");
        }
        // à direita de quem vai de `a` a `b`, com o y para baixo
        prop_assert_eq!(ux * y - uy * x > 0.0, right);
        #[allow(clippy::cast_possible_truncation)]
        let end = len.floor() as i32;
        prop_assert_eq!(foot(&w, face, end + 1, radius), None);
        prop_assert_eq!(foot(&w, face, -1, radius), None);
    }
}
