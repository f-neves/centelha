//! Os `caminhos` do `tick`: a leitura estrita, a ida e volta, o tamanho, e a prova de que nada muda por causa deles, nem
//! no estado nem no que vai ao jogador. O `seguem` está em `tick_going.rs`, e as portas, em `tick_doors.rs`.

use centelha_grid::board::batch::{ViewBatch, filter, narrate};
use centelha_grid::board::number::renumber_kind;
use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::wire::{
    MAX_JSON_BYTES, WireError, batch_from_json, batch_to_json, event_from_json, event_to_json,
    hash_text, log_from_json,
};
use centelha_grid::board::{
    Board, DoorBlow, Event, EventKind, Face, Going, Hold, Intent, Leg, On, Owner, Piece, Rested,
    Role, TICK_END, TICK_PATH_POINTS_MAX, TICK_PATHS_MAX, Through, TickMore, apply, replay, undo,
    validate,
};
use centelha_grid::clock::{Mode, MoveRefusal, Pace};
use centelha_grid::door::Weapon;
use centelha_grid::ground::{JumpDown, Support};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::{Dir, Point};

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

fn text(e: &Event) -> String {
    event_to_json(e).unwrap_or_else(|why| bad(&why.to_string()))
}

/// Um `tick` com as posições `positions` e o fim `rest` depois dos campos de sempre.
fn tick_at(positions: &[(u32, i32, i32)], rest: &str) -> String {
    let at: Vec<String> = positions
        .iter()
        .map(|(id, x, y)| format!(r#"{{"peca":{id},"pos":[{x},{y}]}}"#))
        .collect();
    format!(
        r#"{{"v":1,"seq":1,"tipo":"tick","tick":1,"posicoes":[{}],"recusas":[],"saltos":[]{rest}}}"#,
        at.join(",")
    )
}

/// Um `tick` sem posições.
fn tick_with(rest: &str) -> String {
    tick_at(&[], rest)
}

/// Os caminhos vão e voltam: o de quem mudou de lugar e o de quem foi e voltou; vazios, não aparecem.
#[test]
fn the_paths_go_and_come_back() {
    let full = tick_at(
        &[(1, 100, 50)],
        r#","caminhos":[[1,[[0,0,0],[100,0,400],[100,50,1000]]],[4,[[5,5,0],[5,6,0],[5,5,3]]]]"#,
    );
    let event = event_from_json(&full).unwrap_or_else(|e| bad(&e.to_string()));
    let EventKind::TickClosed { more, .. } = &event.kind else {
        return bad("tick");
    };
    let paths = vec![
        (1, vec![(p(0, 0), 0), (p(100, 0), 400), (p(100, 50), 1000)]),
        (4, vec![(p(5, 5), 0), (p(5, 6), 0), (p(5, 5), 3)]),
    ];
    let going = Vec::new();
    let want = TickMore {
        going,
        paths,
        ..TickMore::default()
    };
    assert_eq!(more, &want);
    assert_eq!(text(&event), full);
    let plain = tick_with("");
    let event = event_from_json(&plain).unwrap_or_else(|e| bad(&e.to_string()));
    assert_eq!(text(&event), plain);
}

/// Um caminho da peça `id` com `n` pontos, que acaba em (9, 9).
fn to_nine(id: usize, n: usize) -> String {
    let mut points: Vec<String> = (1..n).map(|k| format!("[{k},0,{}]", k - 1)).collect();
    points.push(format!("[9,9,{TICK_END}]"));
    format!("[{id},[{}]]", points.join(","))
}

#[test]
fn the_malformed_is_refused() {
    let all: Vec<(u32, i32, i32)> = (0..300).map(|k| (k, 9, 9)).collect();
    let read =
        |list: &str| event_from_json(&tick_at(&all, &format!(r#","caminhos":{list}"#))).err();
    let many = |n: usize| {
        let list: Vec<String> = (0..n).map(|k| to_nine(k, 2)).collect();
        format!("[{}]", list.join(","))
    };
    let points = |n| format!("[{}]", to_nine(1, n));
    for good in [
        many(TICK_PATHS_MAX),
        points(2),
        points(TICK_PATH_POINTS_MAX),
        // o tempo igual, por arredondamento, e o da chegada antes do fim do Tick
        "[[1,[[0,0,0],[1,1,0],[9,9,0]]]]".to_owned(),
        // a que não está nas posições acaba onde começou
        "[[999,[[0,0,0],[1,1,5],[0,0,9]]]]".to_owned(),
    ] {
        assert_eq!(read(&good), None, "{good}");
    }
    let value = WireError::BadValue("caminhos");
    let range = WireError::OutOfRange("caminhos");
    let kind = WireError::WrongType("caminhos");
    let past = format!("[[1,[[0,0,0],[9,9,{}]]]]", TICK_END + 1);
    for (list, want) in [
        ("[]", &value),
        ("{}", &kind),
        ("null", &kind),
        ("[1]", &kind),
        ("[[1]]", &value),
        ("[[1,2]]", &value),
        ("[[1,[[0,0,0],[9,9,5]],0]]", &value),
        ("[[1,[1,2]]]", &kind),
        ("[[1,[[0,0,0],[9,9]]]]", &value),
        ("[[1,[[0,0,0],[9,9,-1]]]]", &range),
        (&past, &range),
        ("[[1,[[0,0,0],[9999999,1,5],[9,9,6]]]]", &range),
        ("[[-1,[[0,0,0],[9,9,5]]]]", &range),
        // não começa no 0, e o tempo que volta
        ("[[1,[[0,0,1],[9,9,5]]]]", &value),
        ("[[1,[[0,0,0],[1,1,5],[9,9,4]]]]", &value),
        // o ponto repetido em seguida
        ("[[1,[[0,0,0],[0,0,5],[9,9,6]]]]", &value),
        ("[[1,[[0,0,0],[9,9,5],[9,9,6]]]]", &value),
        // não acaba onde a peça ficou; a que não mudou de lugar não acaba onde começou
        ("[[1,[[0,0,0],[9,8,5]]]]", &value),
        ("[[1,[[0,0,0],[1,1,4],[0,0,5]]]]", &value),
        ("[[999,[[0,0,0],[9,9,5]]]]", &value),
        // fora de ordem, e a peça repetida
        ("[[2,[[0,0,0],[9,9,5]]],[1,[[0,0,0],[9,9,5]]]]", &value),
        ("[[1,[[0,0,0],[9,9,5]]],[1,[[0,0,0],[9,9,5]]]]", &value),
        (&points(1), &range),
        (&points(TICK_PATH_POINTS_MAX + 1), &range),
        (&many(TICK_PATHS_MAX + 1), &range),
    ] {
        let short: String = list.chars().take(90).collect();
        assert_eq!(read(list).as_ref(), Some(want), "{short}");
    }
}

/// O texto como o `jsonb` o devolve, com espaço depois de vírgula e de dois-pontos.
fn spaced(json: &str) -> String {
    json.replace(',', ", ").replace(':', ": ")
}

/// O maior `tick` de um tabuleiro cheio, com os números mais largos que a leitura aceita, cabe no teto do JSON de um
/// evento também com os espaços do `jsonb`, sozinho e na lista do histórico.
#[test]
fn the_largest_fits() {
    let far = p(-32_767, -32_767);
    let near = p(-32_767, -32_766);
    let ids = |n: u32| (0..n).map(|k| u32::MAX - 1024 + k);
    let drop = JumpDown {
        segment: u32::MAX,
        edge: far,
        land: far,
        height: i32::MIN,
    };
    // a maior queda que cabe entre dois chãos de um mapa
    let real = JumpDown {
        height: 65_534,
        ..drop
    };
    // quem saltou não segue: cada peça traz o salto, ou a recusa e a ordem que continua, que são menos
    let word = MoveRefusal::NotFirstTick;
    let path = (0..TICK_PATH_POINTS_MAX).map(|k| match k {
        0 => (far, 0),
        k if k % 2 == 0 => (far, TICK_END),
        _ => (near, TICK_END),
    });
    // cada porta que muda tem quem age nela, e quem age não anda nem salta
    let walls = |n: usize| (0..n).map(|k| 99_999 - 200 + k);
    let kind = |leapt: u32, doors: usize, windows: u32, locks: usize| EventKind::TickClosed {
        tick: u32::MAX,
        positions: ids(1024).map(|k| (k, far)).collect(),
        refused: ids(1024 - leapt).map(|k| (k, word)).collect(),
        drops: ids(1024)
            .skip(1024 - leapt as usize)
            .map(|k| (k, if locks > 0 { real } else { drop }))
            .collect(),
        more: TickMore {
            going: ids(1024 - leapt)
                .map(|piece| Going::ToMark { piece, mark: far })
                .collect(),
            users: Vec::new(),
            doors: walls(doors)
                .map(|w| (w, DoorState::Closed, false))
                .collect(),
            noise: walls(doors).zip(ids(1024)).collect(),
            in_gap: walls(doors).zip(ids(1024)).collect(),
            // a que se fecha à vista do grupo pode mudar o que ele sabe da tranca
            locks: walls(locks).map(|w| (w, false, false)).collect(),
            forced: Vec::new(),
            // quem salta ou age numa porta não se levanta no mesmo Tick
            risen: ids(if doors > 0 { 0 } else { 1024 - leapt })
                .map(|k| (k, false))
                .collect(),
            windows: ids(windows).map(|k| (k, 99_999, Through::Passed)).collect(),
            paths: ids(u32::try_from(TICK_PATHS_MAX).unwrap_or(0))
                .map(|k| (k, path.clone().collect()))
                .collect(),
            climbs: Vec::new(),
        },
    };
    let mut sizes = Vec::new();
    let cases = [
        (1024, 0, 0, 0),
        (824, 200, 0, 0),
        (512, 0, 0, 0),
        (1, 0, 0, 0),
        (0, 0, 0, 0),
        // o mesmo, e em todas muda também o que o grupo sabe da tranca: com a queda mais larga que o motor faz
        (824, 200, 0, 200),
    ];
    for (leapt, doors, windows, locks) in cases {
        let event = Event {
            v: 1,
            seq: 9_007_199_254_740_991,
            kind: kind(leapt, doors, windows, locks),
        };
        let json = spaced(&text(&event));
        assert!(json.len() <= MAX_JSON_BYTES, "{}", json.len());
        assert_eq!(event_from_json(&json).as_ref(), Ok(&event));
        assert_eq!(log_from_json(&format!("[{json}]")), Ok(vec![event]));
        sizes.push(json.len());
    }
    println!("{sizes:?} de {MAX_JSON_BYTES} B");
    // o maior é o de 200 portas que se fecham com barulho sobre alguém, e todas as outras peças saltando
    assert_eq!(sizes[..5].iter().max(), sizes.get(1), "{sizes:?}");
}

/// E um tabuleiro cheio com todas as peças na parede, cada uma com o apoio mais largo e, as que levam o desenho, com um, dois ou três
/// trechos; com portas que mudam e fazem barulho, ou sem elas.
#[test]
fn everyone_on_the_wall_fits() {
    let far = p(-32_767, -32_767);
    let (wall, face, along, z) = (99_999, Face::Left, 131_068, -32_767);
    let facing = Dir::new(-32_767, -32_767).unwrap_or_else(|_| bad("direção"));
    let hold = Some(Hold::Wall {
        wall,
        face,
        along,
        z,
        facing,
    });
    let leg = |n: usize| Leg {
        on: On::Wall(wall, face),
        points: vec![(along, z, TICK_END); n],
    };
    let first = |n: usize| {
        let mut leg = leg(n);
        leg.points[0].2 = 0;
        leg
    };
    let ids = |n: u32| (0..n).map(|k| u32::MAX - 1024 + k);
    let walls = || (0..200).map(|k| 99_999 - 200 + k);
    for legs in [
        vec![first(13)],
        vec![first(5), leg(6)],
        vec![first(3), leg(3), leg(3)],
    ] {
        // quem age na porta não está na parede
        for (climbers, doors) in [(1024, 0), (824, 200)] {
            let drawn = |k: usize| k < TICK_PATHS_MAX;
            let rested = |k: usize| Rested {
                hold,
                legs: drawn(k).then(|| legs.clone()).unwrap_or_default(),
            };
            let event = Event {
                v: 1,
                seq: 9_007_199_254_740_991,
                kind: EventKind::TickClosed {
                    tick: u32::MAX,
                    positions: ids(1024).map(|k| (k, far)).collect(),
                    refused: Vec::new(),
                    drops: Vec::new(),
                    more: TickMore {
                        going: ids(climbers)
                            .map(|piece| Going::Same { piece, passed: 255 })
                            .collect(),
                        doors: walls()
                            .take(doors)
                            .map(|w| (w, DoorState::Closed, false))
                            .collect(),
                        noise: walls().take(doors).zip(ids(1024)).collect(),
                        in_gap: walls().take(doors).zip(ids(1024)).collect(),
                        locks: walls().take(doors).map(|w| (w, false, false)).collect(),
                        climbs: (ids(climbers).enumerate())
                            .map(|(k, id)| (id, rested(k)))
                            .collect(),
                        ..TickMore::default()
                    },
                },
            };
            let json = spaced(&text(&event));
            println!("{} trechos, {doors} portas: {} B", legs.len(), json.len());
            assert!(json.len() <= MAX_JSON_BYTES, "{}", json.len());
            assert_eq!(event_from_json(&json).as_ref(), Ok(&event));
        }
    }
}

/// Um tabuleiro cheio com todas as peças passando por janelas e caindo do outro lado, no mesmo Tick, também cabe, com as
/// coordenadas, as quedas e os muros mais largos de um mapa, e com o número da peça que a página dá ou o maior que se lê.
#[test]
fn everyone_through_the_windows_fits() {
    let far = p(32_767, 32_767);
    let near = p(32_767, 32_766);
    let path = (0..TICK_PATH_POINTS_MAX).map(|k| match k {
        0 => (far, 0),
        k if k % 2 == 0 => (far, TICK_END),
        _ => (near, TICK_END),
    });
    let drop = JumpDown {
        segment: 1,
        edge: far,
        land: far,
        height: 65_534,
    };
    for first in [9_000, u32::MAX - 1024] {
        let ids = || (0..1024).map(|k| first + k);
        let event = Event {
            v: 1,
            seq: 9_007_199_254_740_991,
            kind: EventKind::TickClosed {
                tick: u32::MAX,
                positions: ids().map(|k| (k, far)).collect(),
                refused: Vec::new(),
                drops: ids().map(|k| (k, drop)).collect(),
                more: TickMore {
                    windows: ids().map(|k| (k, 9_999, Through::Passed)).collect(),
                    paths: ids()
                        .take(TICK_PATHS_MAX)
                        .map(|k| (k, path.clone().collect()))
                        .collect(),
                    ..TickMore::default()
                },
            },
        };
        let json = spaced(&text(&event));
        println!(
            "a partir da peça {first}: {} de {MAX_JSON_BYTES} B",
            json.len()
        );
        assert!(json.len() <= MAX_JSON_BYTES, "{}", json.len());
        assert_eq!(event_from_json(&json).as_ref(), Ok(&event));
    }
}

/// Com 256 peças no tabuleiro o `tick` traz os caminhos; com 257, nenhum, e não os de uma parte delas.
#[test]
fn too_many_pieces_and_no_path_at_all() {
    let m = Map::from_json(r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 4000, "altura": 4000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [4000, 0], [4000, 4000], [0, 4000]]}], "muros": [], "beiras": []}"#)
    .unwrap_or_else(|e| bad(&e.to_string()));
    let closed = |n: i32| {
        let mut board = Board::new(&m, Mode::Pgr);
        let mut act = |intent: &Intent| {
            let events = validate(&board, &m, Role::Master, intent);
            for e in events.unwrap_or_else(|w| bad(&w.to_string())) {
                apply(&mut board, &m, &e).unwrap_or_else(|w| bad(&w.to_string()));
            }
        };
        for (piece, k) in (1..).zip(0..n) {
            let mut one = body(0, Owner::Master);
            one.pos = p(100 + 200 * (k % 17), 100 + 200 * (k / 17));
            act(&Intent::Place { piece, body: one });
        }
        act(&Intent::Initiative {
            rolls: vec![(1, 12, 0), (2, 12, 0)],
        });
        for piece in 1..=2 {
            let to = p(120 + 200 * i32::try_from(piece - 1).unwrap_or(0), 180);
            let order = Order::GoAlong {
                path: vec![to],
                speed: 250,
                jump: false,
            };
            act(&Intent::Order { piece, order });
        }
        let events = validate(&board, &m, Role::Master, &Intent::CloseTick)
            .unwrap_or_else(|w| bad(&w.to_string()));
        match events.first().map(|e| &e.kind) {
            Some(EventKind::TickClosed {
                positions, more, ..
            }) => (positions.len(), more.paths.len()),
            _ => bad("tick"),
        }
    };
    assert_eq!(closed(256), (2, 2));
    assert_eq!(closed(257), (2, 0));
}

fn field() -> Map {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}],
        "muros": [{"de": [500, 0], "ate": [500, 1000], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "todos"}], "beiras": []}"#;
    Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()))
}

fn body(x: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, 500),
        radius: 25,
        facing: Dir::new(1, 0).unwrap_or_else(|_| bad("direção")),
        standing: true,
        side: u32::from(owner == Owner::Master),
        overhead_lift: 10,
        reach: 100,
        height: 170,
        support: Support::Biped,
        owner,
        pace: Pace {
            movement_cm: 250,
            dash_cm: 600,
            run_cm: 900,
        },
        key: None,
        swarm: None,
    }
}

/// O estado, o desfazer e o que o jogador recebe são os mesmos com ou sem caminhos.
#[test]
fn the_paths_change_nothing() {
    let m = field();
    let base = Board::new(&m, Mode::Pgr);
    let mut board = base.clone();
    let mut log: Vec<Event> = Vec::new();
    let order = Order::GoAlong {
        path: vec![p(100, 300), p(300, 300)],
        speed: 250,
        jump: false,
    };
    let steps = [
        Intent::Place {
            piece: 1,
            body: body(100, Owner::Player(7)),
        },
        Intent::Place {
            piece: 2,
            body: body(400, Owner::Master),
        },
        Intent::Place {
            piece: 3,
            body: body(800, Owner::Master),
        },
        Intent::Initiative {
            rolls: vec![(1, 12, 3), (2, 10, 0), (3, 9, 0)],
        },
        Intent::Order { piece: 1, order },
    ];
    for intent in &steps {
        for e in validate(&board, &m, Role::Master, intent).unwrap_or_else(|w| bad(&w.to_string()))
        {
            apply(&mut board, &m, &e).unwrap_or_else(|w| bad(&w.to_string()));
            log.push(e);
        }
    }
    let mut full = validate(&board, &m, Role::Master, &Intent::CloseTick)
        .unwrap_or_else(|w| bad(&w.to_string()));
    let Some(EventKind::TickClosed { more, .. }) = full.first_mut().map(|e| &mut e.kind) else {
        return bad("tick");
    };
    assert_eq!(more.paths.len(), 1);
    more.paths.push((
        3,
        vec![(p(800, 500), 0), (p(700, 500), 500), (p(800, 500), 1000)],
    ));
    let mut plain = full.clone();
    if let Some(EventKind::TickClosed { more, .. }) = plain.first_mut().map(|e| &mut e.kind) {
        more.paths.clear();
    }
    let view = project(&board, &m, Audience::Players, None);
    let end = |events: &[Event]| {
        let mut after = board.clone();
        for e in events {
            apply(&mut after, &m, e).unwrap_or_else(|w| bad(&w.to_string()));
        }
        let mut whole = log.clone();
        whole.extend(events.iter().cloned());
        let again = replay(&base, &m, &whole).unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(hash_text(&again), hash_text(&after));
        let sent = filter(Some(&view), &after, &m, Audience::Players, events);
        (hash_text(&after), sent)
    };
    assert_eq!(end(&full), end(&plain));
    let undone = |events: &[Event]| {
        let mut whole = log.clone();
        whole.extend(events.iter().cloned());
        let seq = events.last().map_or(0, |e| e.seq);
        let (_, back) = undo(&base, &m, Role::Master, &whole, seq, None)
            .unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(back.orders(), board.orders());
        assert_eq!(back.pieces(), board.pieces());
        hash_text(&back)
    };
    assert_eq!(undone(&full), undone(&plain));
    assert_ne!(undone(&full), end(&full).0);
}

/// A narração do jogador não os traz, e recusa quem os escrever nela.
#[test]
fn the_narration_refuses_them() {
    let batch = |rest: &str| {
        format!(
            r#"{{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[{{"tipo":"tick","tick":1,"recusas":[],"saltos":[]{rest}}}]}}"#
        )
    };
    let plain = batch_from_json(&batch(""));
    assert!(plain.is_ok(), "{plain:?}");
    let got = batch_from_json(&batch(r#","caminhos":[[1,[[0,0,0],[1,1,1],[0,0,2]]]]"#));
    assert!(matches!(got, Err(WireError::UnknownField(_))), "{got:?}");
    // a tranca de verdade e quem forçou a fechadura são do Mestre
    for rest in [r#","trancas":[[1,true,true]]"#, r#","forcadas":[[1,1]]"#] {
        let got = batch_from_json(&batch(rest));
        assert!(matches!(got, Err(WireError::UnknownField(_))), "{got:?}");
    }
}

/// O golpe na porta traz o número do muro do Mestre e a Vida: não vai na narração, nem de escrever, nem de ler.
#[test]
fn a_blow_on_a_door_is_never_narrated() {
    let struck = EventKind::DoorStruck {
        piece: 1,
        wall: 1,
        blow: DoorBlow {
            damage: 14,
            bonus: 3,
            weapon: Weapon::Axe,
        },
        state: DoorState::Closed,
        revealed: false,
        hurt: None,
        told: None,
    };
    let m = field();
    let mut board = Board::new(&m, Mode::Pgr);
    let place = Intent::Place {
        piece: 1,
        body: body(100, Owner::Player(7)),
    };
    let mut events =
        validate(&board, &m, Role::Master, &place).unwrap_or_else(|w| bad(&w.to_string()));
    for e in &events {
        apply(&mut board, &m, e).unwrap_or_else(|w| bad(&w.to_string()));
    }
    let view = project(&board, &m, Audience::Players, None);
    for e in &mut events {
        e.kind = struck.clone();
    }
    assert!(!events.is_empty());
    assert_eq!(narrate(Audience::Players, &board, &view, &events), []);
    let text = r#"{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[{"tipo":"porta_golpeada","peca":1,"muro":1,"estado":"fechada","revelou":false,"ferida":null}]}"#;
    assert!(batch_from_json(text).is_err());
}

/// O lote não os escreve, mesmo que cheguem à narração.
#[test]
fn the_batch_never_writes_them() {
    let batch = |more| ViewBatch::Diff {
        audience: Audience::Players,
        changes: Vec::new(),
        narration: vec![EventKind::TickClosed {
            tick: 1,
            positions: Vec::new(),
            refused: Vec::new(),
            drops: Vec::new(),
            more,
        }],
    };
    let full = TickMore {
        going: vec![Going::Same {
            piece: 1,
            passed: 0,
        }],
        paths: vec![(1, vec![(p(0, 0), 0), (p(1, 1), 1)])],
        locks: vec![(1, true, true)],
        forced: vec![(1, 1)],
        ..TickMore::default()
    };
    let plain = batch_to_json(&batch(TickMore::default()));
    assert!(plain.is_ok());
    assert_eq!(batch_to_json(&batch(full)), plain);
}

/// Os números de peça trocam neles também, e a ordem volta a ser a das peças.
#[test]
fn the_pieces_are_renumbered() {
    let path = |x: i32| vec![(p(x, 0), 0), (p(x, 1), 1000)];
    let kind = |paths| EventKind::TickClosed {
        tick: 1,
        positions: Vec::new(),
        refused: Vec::new(),
        drops: Vec::new(),
        more: TickMore {
            paths,
            ..TickMore::default()
        },
    };
    let before = kind(vec![(1, path(1)), (2, path(2))]);
    let after = kind(vec![(98, path(2)), (99, path(1))]);
    assert_eq!(renumber_kind(&before, &|n| 100 - n), after);
}
