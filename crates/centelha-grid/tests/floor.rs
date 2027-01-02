//! O chão visto na vista e no lote (`board::floor`): o que o jogador recebe, como o lote o faz crescer e o que o texto não
//! conta do chão que o grupo não viu.

mod table;

use centelha_grid::board::batch::{Change, ViewBatch, apply_batch, filter_with};
use centelha_grid::board::floor::FLOOR_BYTES;
use centelha_grid::board::view::{Audience, Memory, View, project_with};
use centelha_grid::board::{Board, Event, Intent, Owner, Role, apply, undo, validate, wire};
use centelha_grid::clock::Mode;
use centelha_grid::door::DoorAction;
use centelha_grid::geometry::{Point, point_in_polygon};
use centelha_grid::ground::Plane;
use centelha_grid::map::Map;
use proptest::prelude::*;
use table::{bad, p, piece};

const KEY: &str = "000102030405060708090a0b0c0d0e0f";

/// O que o grupo não vê do mapa: a altura, o tipo do chão e o que há de altura absoluta em volta.
#[derive(Debug, Clone, Copy)]
struct Hidden {
    /// Liso, rampa para leste, rampa para o sul ou sem região.
    kind: u8,
    z: i32,
    hard: bool,
    /// O teto, a tantos cm do ponto mais alto do piso.
    over: Option<i32>,
}

const FLAT: Hidden = Hidden {
    kind: 0,
    z: 0,
    hard: false,
    over: None,
};

/// As regiões de um lugar, e a mureta e as beiras dentro dele.
fn place(h: Hidden, (x0, y0, x1, y1): (i32, i32, i32, i32)) -> (Vec<String>, String, Vec<String>) {
    let z = h.z;
    let points = format!("[[{x0},{y0}],[{x1},{y0}],[{x1},{y1}],[{x0},{y1}]]");
    let floor = match h.kind {
        0 => format!(r#","altura":{z}"#),
        1 => format!(
            r#","rampa":{{"de":[{x0},{y0},{z}],"ate":[{x1},{y0},{}]}}"#,
            z - 170
        ),
        2 => format!(
            r#","rampa":{{"de":[{x0},{y0},{z}],"ate":[{x0},{y1},{}]}}"#,
            z - 90
        ),
        _ => String::new(),
    };
    let top = if h.kind == 3 { 0 } else { z };
    let over = h.over.map(|up| format!(r#","teto":{}"#, top + up));
    let over = over.unwrap_or_default();
    let mut regions = vec![format!(
        r#"{{"tipo":"piso","pontos":{points}{floor}{over}}}"#
    )];
    if h.hard {
        regions.push(format!(r#"{{"tipo":"terreno-dificil","pontos":{points}}}"#));
    }
    let y = (y0 + y1) / 2;
    let low = format!(
        r#"{{"de":[{},{y}],"ate":[{},{y}],"espessura":10,"tapa":true,"base":{},"topo":{}}}"#,
        x1 - 70,
        x1 - 40,
        z - 300,
        z + 100
    );
    let edges = if h.kind == 3 {
        Vec::new()
    } else {
        let (x, y) = (x1 - 30, y0 + 30);
        vec![format!(
            r#"{{"de":[{x},{y}],"ate":[{},{}]}}"#,
            x + 10,
            y + 40
        )]
    };
    (regions, low, edges)
}

/// A sala fechada do canto (só a porta 6 leva a ela), a do outro lado da parede, com a porta comum 1 e a secreta 2, e, do
/// lado do grupo, uma plataforma de 50 cm com a beira dela, uma mureta e um charco.
fn map(corner: Hidden, far: Hidden) -> Map {
    let (r1, w1, e1) = place(corner, (0, 0, 195, 95));
    let (r2, w2, e2) = place(far, (505, 0, 1000, 1000));
    let regions = [
        vec![
            r#"{"tipo":"piso","pontos":[[300,600],[450,600],[450,800],[300,800]],"altura":50}"#
                .to_owned(),
            r#"{"tipo":"terreno-dificil","pontos":[[300,200],[400,200],[400,300]]}"#.to_owned(),
        ],
        r1,
        r2,
    ]
    .concat();
    let edges = [
        vec![r#"{"de":[300,600],"ate":[300,800]}"#.to_owned()],
        e1,
        e2,
    ]
    .concat();
    let door = |ends: &str, secret: bool| {
        format!(
            r#"{{{ends},"espessura":10,"tipo":"porta","estado":"fechada","secreta":{secret},"quem_abre":"todos"}}"#
        )
    };
    let wall = |ends: &str| format!(r#"{{{ends},"espessura":10,"tapa":true}}"#);
    let walls = [
        wall(r#""de":[500,0],"ate":[500,400]"#),
        door(r#""de":[500,400],"ate":[500,500]"#, false),
        door(r#""de":[500,500],"ate":[500,600]"#, true),
        wall(r#""de":[500,600],"ate":[500,1000]"#),
        wall(r#""de":[0,100],"ate":[260,100]"#),
        wall(r#""de":[200,0],"ate":[200,10]"#),
        door(r#""de":[200,10],"ate":[200,100]"#, false),
        r#"{"de":[60,300],"ate":[160,300],"espessura":10,"tapa":true,"topo":100}"#.to_owned(),
        w1,
        w2,
    ];
    let version = if corner.over.or(far.over).is_some() {
        7
    } else {
        4
    };
    let text = format!(
        r#"{{"version":{version},"nome":"m","fonte":"Centelha","licenca":"x","largura":1000,"altura":1000,"regioes":[{}],"beiras":[{}],"muros":[{}]}}"#,
        regions.join(","),
        edges.join(","),
        walls.join(",")
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")))
}

/// A mesa, com o que o servidor guarda e o que o navegador de quem acompanha tem.
#[derive(Clone)]
struct Table {
    map: Map,
    board: Board,
    log: Vec<Event>,
    kept: View,
    browser: View,
    lots: Vec<String>,
}

impl Table {
    fn new(map: Map) -> Self {
        let board = Board::new(&map, Mode::Pgr);
        let kept = project_with(&board, &map, Audience::Players, Memory::Floor);
        Self {
            browser: kept.clone(),
            map,
            board,
            log: Vec::new(),
            kept,
            lots: Vec::new(),
        }
    }

    /// Manda o lote pelo texto, e confere que quem acompanha, quem lê a vista guardada e o servidor têm os mesmos bytes.
    fn send(&mut self, events: &[Event]) -> bool {
        let memory = Memory::View(&self.kept);
        let (lot, view) = filter_with(memory, &self.board, &self.map, Audience::Players, events);
        self.kept = view;
        if let Some(lot) = &lot {
            let text = wire::batch_to_json(lot).unwrap_or_else(|e| bad(&format!("{e}")));
            let read =
                wire::batch_from_json(&text).unwrap_or_else(|e| bad(&format!("{e}: {text}")));
            assert_eq!(&read, lot);
            self.browser =
                apply_batch(&self.browser, &read).unwrap_or_else(|e| bad(&format!("{e}")));
            self.lots.push(text);
        }
        assert_eq!(self.browser, self.kept);
        let whole = wire::view_to_json(&self.kept).unwrap_or_else(|e| bad(&format!("{e}")));
        let late = wire::view_from_json(&whole).unwrap_or_else(|e| bad(&format!("{e}: {whole}")));
        assert_eq!(late, self.kept);
        assert_eq!(late.hash(), self.browser.hash());
        lot.is_some()
    }

    /// Faz o gesto do Mestre; diz se saiu um lote.
    fn act(&mut self, intent: &Intent) -> bool {
        let events = validate(&self.board, &self.map, Role::Master, intent)
            .unwrap_or_else(|e| bad(&format!("{e}: {intent:?}")));
        for e in &events {
            apply(&mut self.board, &self.map, e).unwrap_or_else(|e| bad(&format!("{e}")));
        }
        let sent = self.send(&events);
        self.log.extend(events);
        sent
    }

    fn put(&mut self, id: u32, x: i32, y: i32, owner: Owner) -> bool {
        let body = piece(x, y, owner);
        self.act(&Intent::Place { piece: id, body })
    }

    fn to(&mut self, id: u32, x: i32, y: i32) -> bool {
        self.act(&Intent::Reposition {
            piece: id,
            to: p(x, y),
        })
    }

    fn door(&mut self, wall: usize, action: DoorAction) -> bool {
        self.act(&Intent::Door {
            piece: None,
            wall,
            action,
        })
    }

    fn at(&self, x: i32, y: i32) -> Option<(Plane, bool)> {
        let cell = |v: i32| usize::try_from(v / 25).unwrap_or(usize::MAX);
        self.floor().cell(cell(x), cell(y))
    }

    fn floor(&self) -> &centelha_grid::board::floor::SeenFloor {
        let floor = self.kept.floor.as_ref();
        floor.unwrap_or_else(|| bad("sem chão"))
    }

    fn map_text(&self) -> String {
        let players = self.board.doors().players_map(&self.map).0;
        players.without_floor().players_text()
    }
}

const ME: Owner = Owner::Player(7);

/// O que se vê do lado do grupo: a plataforma baixa, o charco, a beira e a mureta. Do outro lado, nada até a porta se abrir.
#[test]
fn the_floor_comes_with_what_is_in_it() {
    let far = Hidden {
        kind: 0,
        z: -40,
        hard: true,
        over: None,
    };
    let mut t = Table::new(map(FLAT, far));
    assert_eq!(t.floor().known().count(), 0);
    assert!(t.floor().walls().is_empty() && t.floor().edges().is_empty());
    t.put(1, 250, 450, ME);
    assert_eq!(t.at(250, 450), Some((Plane::flat(0), false)));
    assert_eq!(t.at(390, 230), Some((Plane::flat(0), true)));
    assert_eq!(t.at(400, 700), Some((Plane::flat(50), false)));
    assert_eq!((t.at(100, 50), t.at(700, 450)), (None, None));
    // a beira, em pedaços de uma célula, e a altura da mureta (o muro 7 do Mestre; a secreta juntou dois)
    assert!(t.floor().edges().contains(&[300, 625, 300, 650]));
    assert!(t.floor().edges().iter().all(|e| e[0] == 300 && e[2] == 300));
    let low = t.floor().walls();
    assert_eq!(
        low.iter().map(|w| (w.base, w.top)).collect::<Vec<_>>(),
        [(None, Some(100))]
    );
    t.door(1, DoorAction::Open);
    assert_eq!(t.at(700, 450), Some((Plane::flat(-40), true)));
    assert_eq!(t.at(100, 50), None);
    // o que já se viu fica, com a porta fechada
    t.door(1, DoorAction::Close);
    assert_eq!(t.at(700, 450), Some((Plane::flat(-40), true)));
}

/// A sala atrás da secreta, com teto e sem ele: tudo igual até o grupo ver o chão dela. Daí em diante o teto vem, e a leitura o confere.
#[test]
fn the_ceiling_comes_with_the_floor_under_it() {
    let far = Hidden {
        over: Some(310),
        ..FLAT
    };
    let mut plain = Table::new(map(FLAT, FLAT));
    let mut t = Table::new(map(FLAT, far));
    let over = |t: &Table, x: i32| {
        let cell = |v: i32| usize::try_from(v / 25).unwrap_or(usize::MAX);
        t.floor().ceiling(cell(x), cell(550))
    };
    for t in [&mut plain, &mut t] {
        t.put(1, 250, 450, ME);
    }
    assert_eq!((&t.lots, &t.kept), (&plain.lots, &plain.kept));
    for t in [&mut plain, &mut t] {
        t.door(2, DoorAction::Reveal);
    }
    assert_eq!((&t.lots, &t.kept), (&plain.lots, &plain.kept));
    for t in [&mut plain, &mut t] {
        t.door(2, DoorAction::Open);
    }
    assert!(over(&t, 700).is_some() && over(&t, 250).is_none());
    check_rebuilt(&t);
    // sem ele, a vista e o lote são os de sempre: nenhum dos dois leva a chave
    let text = |t: &Table| {
        let view = wire::view_to_json(&t.kept).unwrap_or_else(|e| bad(&format!("{e}")));
        (view, t.lots.last().cloned().unwrap_or_default())
    };
    let ((view, lot), (bare, bare_lot)) = (text(&t), text(&plain));
    assert!(view.contains(r#""tetos":["#) && lot.contains(r#""tetos":["#));
    assert!(!bare.contains("teto") && !bare_lot.contains("teto"));
    assert_ne!(t.kept.hash(), plain.kept.hash());
    // a leitura só aceita a lista que o motor escreve
    let from = view.find(r#","tetos":["#).unwrap_or(0);
    let to = from + view[from..].find(']').unwrap_or(0) + 1;
    let runs = &view[from + 10..to - 1];
    for odd in [
        String::new(),
        format!("1,310,{runs}"),
        format!("0,5,{runs}"),
        format!("{runs},1,5"),
        runs.replace("310", "null"),
        runs.replace("310", "40000"),
        runs.replacen("310", "", 1),
    ] {
        let text = format!(r#"{},"tetos":[{odd}]{}"#, &view[..from], &view[to..]);
        assert!(wire::view_from_json(&text).is_err(), "{odd}");
    }
}

/// A secreta revelada muda os números dos muros: as alturas acompanham, como as portas.
#[test]
fn the_wall_numbers_follow_the_revealed_secret() {
    let mut t = Table::new(map(FLAT, FLAT));
    t.put(1, 250, 450, ME);
    let wall = |t: &Table| t.floor().walls().first().map(|w| w.wall);
    let before = wall(&t);
    t.door(2, DoorAction::Reveal);
    let after = wall(&t);
    assert_ne!(before, after);
    let players = t.board.doors().players_map(&t.map).0;
    let heights = after.and_then(|w| players.walls().get(w)?.heights());
    assert_eq!(heights, Some((i32::MIN, 100)));
}

/// O combate sem o chão na vista segue sem ele, e o que perde a vista guardada recomeça com ele, do zero.
#[test]
fn the_view_itself_says_if_the_floor_goes() {
    let m = map(FLAT, FLAT);
    let t = Table::new(m.clone());
    let text = m.to_json();
    let snapshot = t.board.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let old = wire::view(&snapshot, &text, "jogadores", "", KEY);
    let new = wire::view(&snapshot, &text, "jogadores", "chao", KEY);
    assert!(!old.contains("chao") && new.contains(r#""chao":{"lado":[1000,1000]"#));
    let view = |reply: &str| {
        let body = reply.strip_prefix(r#"{"vista":"#).unwrap_or_default();
        body.split(r#","hash_visao""#)
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    for (first, floor) in [(old, false), (new, true)] {
        let next = wire::filter(&view(&first), &snapshot, &text, "jogadores", "[]", KEY);
        assert!(next.starts_with(r#"{"lote":null"#), "{next}");
        assert_eq!(next.contains(r#""chao""#), floor);
    }
    let lost = wire::filter("chao", &snapshot, &text, "jogadores", "[]", KEY);
    assert!(lost.contains(r#""tipo":"vista""#) && lost.contains(r#""chao""#));
}

/// O desfazer não esquece: a peça volta, e o chão que ela viu fica, na vista inteira e para quem acompanha.
#[test]
fn undoing_keeps_the_seen_floor() {
    let mut t = Table::new(map(FLAT, FLAT));
    let base = t.board.clone();
    t.put(1, 250, 450, ME);
    t.to(1, 700, 450);
    let seen = t.kept.floor.clone();
    let last = t.log.last().map_or(0, |e| e.seq);
    let (events, board) = undo(&base, &t.map, Role::Master, &t.log, last, None)
        .unwrap_or_else(|e| bad(&format!("{e}")));
    t.board = board;
    assert!(t.send(&events));
    assert!(t.at(700, 450).is_some());
    let count =
        |f: &Option<centelha_grid::board::floor::SeenFloor>| f.as_ref().map(|f| f.known().count());
    assert!(count(&t.kept.floor) >= count(&seen));
    assert!(
        t.lots
            .last()
            .is_some_and(|l| l.contains(r#""tipo":"vista""#))
    );
}

/// O aliado à vista ensina chão, e o escondido não: o texto do chão é o mesmo com ele e sem ele. A peça do Mestre só
/// ensina o chão embaixo dela, e só à vista.
#[test]
fn who_teaches_the_floor() {
    let ally = |hidden: bool| {
        let mut t = Table::new(map(FLAT, FLAT));
        t.put(1, 250, 450, ME);
        t.put(4, 700, 800, Owner::Master);
        assert_eq!(t.at(700, 800), None, "o grupo não vê a peça 4");
        if hidden {
            t.act(&Intent::Hide {
                piece: 4,
                mark: false,
            });
        }
        t.act(&Intent::Ally {
            piece: 4,
            shows_intents: false,
        });
        t
    };
    assert!(ally(false).at(900, 200).is_some());
    let mut without = Table::new(map(FLAT, FLAT));
    without.put(1, 250, 450, ME);
    let mut with = ally(true);
    assert_eq!(with.kept.floor, without.kept.floor);
    with.to(4, 800, 300);
    assert_eq!(with.kept.floor, without.kept.floor);

    // no fosso fundo, de longe, só o chão embaixo da criatura que se vê
    let pit = Hidden {
        kind: 0,
        z: -150,
        hard: false,
        over: None,
    };
    let mut t = Table::new(map(FLAT, pit));
    t.put(1, 250, 450, ME);
    t.door(1, DoorAction::Open);
    assert_eq!(t.at(530, 450), None, "a beira tapa");
    t.put(3, 540, 450, Owner::Master);
    let shown = t.kept.pieces.iter().any(|q| q.piece == 3);
    assert_eq!(t.at(540, 450).is_some(), shown);
    assert!(shown, "a cabeça da criatura passa da beira");
}

/// A criatura que o grupo já via e vira aliada começa a ensinar o chão no mesmo gesto, sem se mexer.
#[test]
fn the_new_ally_starts_to_teach() {
    let mut t = Table::new(map(FLAT, FLAT));
    t.put(1, 250, 450, ME);
    t.door(1, DoorAction::Open);
    t.put(4, 700, 450, Owner::Master);
    assert!(t.kept.pieces.iter().any(|q| q.piece == 4));
    assert_eq!(t.at(700, 50), None);
    t.act(&Intent::Ally {
        piece: 4,
        shows_intents: false,
    });
    assert!(t.at(700, 50).is_some());
}

/// A altura da mureta diagonal só vem com o chão visto encostado nela: o canto da caixa dela não basta.
#[test]
fn the_wall_height_needs_the_floor_beside_it() {
    let text = r#"{"version":3,"nome":"m","fonte":"m","licenca":"m","largura":1000,"altura":1000,"regioes":[],"beiras":[],
        "muros":[{"de":[100,100],"ate":[900,900],"espessura":10,"tapa":true,"topo":60},
        {"de":[600,0],"ate":[600,300],"espessura":10,"tapa":true},{"de":[600,300],"ate":[1000,300],"espessura":10,"tapa":true}]}"#;
    let mut t = Table::new(Map::from_json(text).unwrap_or_else(|e| bad(&format!("{e}"))));
    t.put(1, 800, 150, ME);
    assert!(t.at(700, 200).is_some() && t.at(500, 450).is_none());
    assert!(t.floor().walls().is_empty());
    t.to(1, 500, 300);
    assert_eq!(t.floor().walls().len(), 1);
}

/// Num mapa grande, com muita gente, a passada não acaba num gesto só. O que sobra não anda com o que o Mestre faz longe do
/// grupo, nem com a peça parada: só com o Tick, com uma porta ou com alguém do grupo que se mexe.
#[test]
fn the_rest_of_the_pass_waits_for_what_the_group_sees() {
    let text = r#"{"version":3,"nome":"m","fonte":"m","licenca":"m","largura":9000,"altura":9000,"regioes":[],"beiras":[],
        "muros":[{"de":[0,4500],"ate":[9000,4500],"espessura":10,"tapa":true}]}"#;
    let mut t = Table::new(Map::from_json(text).unwrap_or_else(|e| bad(&format!("{e}"))));
    for n in 0..12 {
        let at = i32::try_from(n).unwrap_or(0);
        t.put(n + 1, 300 + 700 * at, 300, ME);
    }
    let left = |t: &Table| !t.floor().known().is_settled();
    assert!(left(&t));
    let before = t.kept.clone();
    assert!(!t.put(50, 1000, 8000, Owner::Master));
    assert!(!t.to(50, 2000, 8000));
    assert_eq!(t.kept, before);
    t.act(&Intent::Initiative {
        rolls: vec![(1, 12, 6), (2, 12, 5)],
    });
    let count = t.floor().known().count();
    let mut ticks = 0;
    while left(&t) {
        t.act(&Intent::CloseTick);
        ticks += 1;
        assert!(ticks < 50, "a volta não acaba");
    }
    assert!(ticks > 0 && t.floor().known().count() >= count);
    assert_eq!(t.floor().known().count(), 360 * 180);
}

/// O maior mapa, todo em listras de uma célula: o texto do chão visto para perto de 1 MiB, a vista segue lida e gravada, o
/// Tick fecha, e quem anda ainda conhece o chão em que pisa.
#[test]
fn the_striped_map_stays_under_the_ceiling() {
    let side = 32_767;
    let stripe = |n: i32| {
        let (a, b) = (n * 50, n * 50 + 25);
        format!(
            r#"{{"tipo":"terreno-dificil","pontos":[[{a},0],[{b},0],[{b},{side}],[{a},{side}]]}}"#
        )
    };
    let stripes: Vec<String> = (0..655).map(stripe).collect();
    let text = format!(
        r#"{{"version":3,"nome":"m","fonte":"m","licenca":"m","largura":{side},"altura":{side},"regioes":[{}],"beiras":[],"muros":[]}}"#,
        stripes.join(",")
    );
    let mut t = Table::new(Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}"))));
    t.put(1, 4000, 4000, ME);
    let mut moves = 0;
    while t.floor().weight() < FLOOR_BYTES {
        moves += 1;
        assert!(moves < 12, "o teto não chega");
        t.to(1, 4000 + moves % 4 * 8000, 4000 + moves / 4 * 8000);
    }
    let count = t.floor().known().count();
    // onde ninguém esteve: só o chão encostado
    t.to(1, 32_000, 32_000);
    assert!(t.at(32_000, 32_000).is_some() && t.at(31_700, 32_000).is_none());
    assert!((1..80).contains(&(t.floor().known().count() - count)));
    t.act(&Intent::Initiative {
        rolls: vec![(1, 12, 6)],
    });
    t.act(&Intent::CloseTick);
    let view = wire::view_to_json(&t.kept).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(view.len() < wire::MAX_VIEW_BYTES / 2, "{}", view.len());
    // a conta do tamanho cobre o texto, sem sobrar muito
    let floor = view.len() - view.find(r#""chao":"#).unwrap_or(0);
    assert!((floor..floor + 400).contains(&t.floor().weight()));
}

/// A leitura recusa o que o motor não escreveria.
#[test]
fn the_strict_reading() {
    let mut t = Table::new(map(FLAT, FLAT));
    t.put(1, 250, 450, ME);
    let good = wire::view_to_json(&t.kept).unwrap_or_else(|e| bad(&format!("{e}")));
    assert!(wire::view_from_json(&good).is_ok());
    let odd = [
        (r#""lado":[1000,1000]"#, r#""lado":[1000,900]"#),
        (r#""lado":[1000,1000]"#, r#""lado":[1000,0]"#),
        (r#""em":0"#, r#""em":1600"#),
        (r#""faltam":0"#, r#""faltam":1601"#),
        (r#""planos":[[0,0,0,1]"#, r#""planos":[[0,0,0,2]"#),
        (r#""planos":[[0,0,0,1]"#, r#""planos":[[0,0,0,0]"#),
        (
            r#""planos":[[0,0,0,1],[0,0,50,1]]"#,
            r#""planos":[[0,0,0,1],[0,0,50,1],[0,0,60,1]]"#,
        ),
        (r#""faixas":["#, r#""faixas":[1,0,"#),
        (r#""faixas":["#, r#""faixas":[1,"#),
        (
            r#""beiras":[[300,600,300,625],"#,
            r#""beiras":[[300,600,300,625],[300,600,300,625],"#,
        ),
        (r#",null,100]]"#, r#",null,null]]"#),
        (r#",null,100]]"#, r#",100,100]]"#),
        (r#""vistas":""#, r#""vistas":"AAAA"#),
        (r#""vistas":""#, r#""vistas":"-"#),
        (r#"=","em""#, r#"","em""#),
    ];
    for (from, to) in odd {
        assert!(good.contains(from), "{from}: {good}");
        assert!(
            wire::view_from_json(&good.replacen(from, to, 1)).is_err(),
            "{to}"
        );
    }
    // o lote que não casa: o mesmo ganho duas vezes, e o ganho numa vista sem chão
    let fresh = Table::new(map(FLAT, FLAT)).kept;
    let mut one = fresh.clone();
    one.floor.clone_from(&t.kept.floor);
    let lot = ViewBatch::Diff {
        audience: Audience::Players,
        changes: centelha_grid::board::batch::diff(&fresh, &one),
        narration: Vec::new(),
    };
    assert_eq!(apply_batch(&fresh, &lot).as_ref(), Ok(&one));
    assert!(apply_batch(&one, &lot).is_err());
    // e o mesmo ganho escrito de outro jeito: uma faixa partida em duas
    let mut split = lot.clone();
    if let ViewBatch::Diff { changes, .. } = &mut split {
        for c in changes {
            if let Change::Floor(gain) = c {
                let (n, v) = gain.runs[0];
                gain.runs[0] = (n - 1, v);
                gain.runs.insert(0, (1, v));
            }
        }
    }
    assert_ne!(split, lot);
    assert!(apply_batch(&fresh, &split).is_err());
    let bare = View {
        floor: None,
        objects: Vec::new(),
        ..fresh
    };
    assert!(apply_batch(&bare, &lot).is_err());
}

/// A rampa que começa no chão do grupo e acaba onde ele não vê: o pedaço visto é o mesmo, com o fim perto ou longe, e na
/// mesma inclinação.
#[test]
fn the_seen_part_of_the_ramp_does_not_tell_its_end() {
    let seen = |end: i32| {
        let text = format!(
            r#"{{"version":3,"nome":"m","fonte":"m","licenca":"m","largura":2000,"altura":1000,"beiras":[],
            "regioes":[{{"tipo":"piso","pontos":[[300,0],[{end},0],[{end},1000],[300,1000]],
                "rampa":{{"de":[300,500,0],"ate":[{end},500,{}]}}}}],
            "muros":[{{"de":[1000,0],"ate":[1000,1000],"espessura":10,"tapa":true}}]}}"#,
            -(end - 300) / 5
        );
        let mut t = Table::new(Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e}"))));
        t.put(1, 100, 500, ME);
        t.to(1, 900, 500);
        t
    };
    let (near, far) = (seen(1100), seen(1900));
    assert_eq!(
        near.at(900, 500),
        Some((
            Plane {
                a: -1,
                b: 0,
                c: 300,
                d: 5
            },
            false
        ))
    );
    assert_eq!(near.kept, far.kept);
    assert_eq!(near.lots, far.lots);
    assert_eq!(near.map_text(), far.map_text());
}

/// O plano dá a altura do motor em cada ponto, entre as pontas da rampa e fora delas.
#[test]
fn the_plane_is_the_height() {
    let slope = |kind| Hidden {
        kind,
        z: 130,
        hard: false,
        over: None,
    };
    for kind in 0..4 {
        let m = map(slope(kind), slope(kind));
        let g = m.ground();
        for (x, y) in (0..1600).map(|n| (n % 40 * 25 + 12, n / 40 * 25 + 12)) {
            let plane = g.plane_at(p(x, y));
            let z = plane.a * i64::from(x) + plane.b * i64::from(y) + plane.c;
            assert_eq!(
                z.div_euclid(plane.d),
                i64::from(g.floor_at(p(x, y))),
                "{kind}: {x}, {y}"
            );
        }
    }
}

/// A rampa que acaba antes do polígono dela: o plano fica liso além das duas pontas.
#[test]
fn the_plane_beyond_the_ends_of_the_ramp() {
    let text = r#"{"version":3,"nome":"m","fonte":"m","licenca":"m","largura":1000,"altura":100,"beiras":[],"muros":[],
        "regioes":[{"tipo":"piso","pontos":[[0,0],[1000,0],[1000,100],[0,100]],"rampa":{"de":[300,50,20],"ate":[700,50,120]}}]}"#;
    let g = Map::from_json(text)
        .unwrap_or_else(|e| bad(&format!("{e}")))
        .ground();
    assert_eq!(g.plane_at(p(100, 50)), Plane::flat(20));
    assert_eq!(g.plane_at(p(900, 50)), Plane::flat(120));
    let middle = Plane {
        a: 1,
        b: 0,
        c: -220,
        d: 4,
    };
    assert_eq!(g.plane_at(p(500, 50)), middle);
}

/// O mapa montado do que se viu tem, no centro de cada célula vista, a altura e o terreno do mapa do Mestre, os muros vistos de
/// perto com as alturas deles e as mesmas beiras; na não vista, nada.
fn check_rebuilt(t: &Table) {
    let players = t.board.doors().players_map(&t.map).0;
    let bare = players.without_floor();
    let built = bare.with_floor(t.floor());
    let (real, seen) = (players.ground(), built.ground());
    let (hard, hard_seen) = (players.difficult(), built.difficult());
    let known = t.floor().known();
    for (i, j) in (0..known.rows()).flat_map(|j| (0..known.columns()).map(move |i| (i, j))) {
        let Some(at) = known.center(i, j) else {
            continue;
        };
        let inside = |list: &[Vec<Point>]| list.iter().any(|poly| point_in_polygon(at, poly));
        if known.has(i, j) {
            assert_eq!(seen.floor_at(at), real.floor_at(at), "{at:?}");
            assert_eq!(seen.surface_ceil(at), real.surface_ceil(at), "{at:?}");
            assert_eq!(inside(&hard_seen), inside(&hard), "{at:?}");
            assert_eq!(built.ceiling_at(at), players.ceiling_at(at), "{at:?}");
        } else {
            let covered = built
                .regions()
                .iter()
                .any(|r| point_in_polygon(at, r.points()));
            assert!(!covered && built.ceiling_at(at).is_none(), "{at:?}");
        }
    }
    let heights = t.floor().walls();
    for (k, (w, whole)) in built.walls().iter().zip(players.walls()).enumerate() {
        let known = heights.iter().any(|h| h.wall == k);
        assert_eq!(w.heights(), whole.heights().filter(|_| known), "{k}");
    }
    assert_eq!(built.edges().len(), t.floor().edges().len());
    assert_eq!(built.openings(), players.openings());
}

/// As células iguais viram poucos retângulos, sem um cobrir o outro.
#[test]
fn the_patches_are_few_and_apart() {
    let mut t = Table::new(map(FLAT, FLAT));
    t.put(1, 250, 450, ME);
    t.door(1, DoorAction::Open);
    t.to(1, 700, 450);
    check_rebuilt(&t);
    let patches = t.floor().patches();
    let area = |s: &[i32; 4]| (s[2] - s[0]) * (s[3] - s[1]);
    let cells = i32::try_from(t.floor().known().count()).unwrap_or(0);
    assert_eq!(
        patches.iter().map(|(s, _, _)| area(s)).sum::<i32>(),
        cells * 625
    );
    assert!(patches.len() < 80, "{}", patches.len());
    for (k, (a, _, _)) in patches.iter().enumerate() {
        let apart = |b: &[i32; 4]| a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
        assert!(patches[k + 1..].iter().all(|(b, _, _)| apart(b)), "{a:?}");
    }
}

fn hidden() -> impl Strategy<Value = Hidden> {
    let over = prop::option::of(1..900i32);
    (0..4u8, -900..900i32, any::<bool>(), over).prop_map(|(kind, z, hard, over)| Hidden {
        kind,
        z,
        hard,
        over,
    })
}

#[derive(Debug, Clone, Copy)]
enum Step {
    To(u32, i32, i32),
    Common(bool),
    Reveal,
    Master(i32, i32),
}

fn step(right: i32) -> impl Strategy<Value = Step> {
    prop_oneof![
        5 => (1..3u32, 30..right, 140..970i32).prop_map(|(id, x, y)| Step::To(id, x, y)),
        1 => any::<bool>().prop_map(Step::Common),
        1 => Just(Step::Reveal),
        2 => (30..90i32, 30..60i32).prop_map(|(x, y)| Step::Master(x, y)),
    ]
}

fn run(m: Map, steps: &[Step]) -> Table {
    let mut t = Table::new(m);
    t.put(1, 250, 450, ME);
    t.put(2, 350, 450, Owner::Player(8));
    t.put(9, 60, 50, Owner::Master);
    for s in steps {
        let intent = match *s {
            Step::To(piece, x, y) => Intent::Reposition { piece, to: p(x, y) },
            Step::Common(open) => Intent::Door {
                piece: None,
                wall: 1,
                action: if open {
                    DoorAction::Open
                } else {
                    DoorAction::Close
                },
            },
            Step::Reveal => Intent::Door {
                piece: None,
                wall: 2,
                action: DoorAction::Reveal,
            },
            Step::Master(x, y) => Intent::Reposition {
                piece: 9,
                to: p(x, y),
            },
        };
        if validate(&t.board, &t.map, Role::Master, &intent).is_ok() {
            t.act(&intent);
        }
    }
    t
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    /// Dois mapas que só diferem na sala que o grupo nunca vê (a altura, a rampa, o terreno, a beira e a mureta dela) dão os
    /// mesmos lotes, a mesma vista e o mesmo texto do mapa, byte a byte, com o grupo andando pelo resto do mapa. O
    /// `Table::send` confere, a cada lote, que quem acompanha e quem chega depois têm os bytes do servidor.
    #[test]
    fn two_worlds_with_another_unseen_room(
        rooms in (hidden(), hidden()),
        far in hidden(),
        steps in prop::collection::vec(step(970), 1..7),
    ) {
        let (a, b) = (run(map(rooms.0, far), &steps), run(map(rooms.1, far), &steps));
        prop_assert_eq!(&a.lots, &b.lots);
        prop_assert_eq!(&a.kept, &b.kept);
        prop_assert_eq!(a.map_text(), b.map_text());
        check_rebuilt(&a);
    }

    /// O mesmo com a sala grande, enquanto a porta fica fechada e o grupo do lado dele.
    #[test]
    fn two_worlds_with_another_far_side(
        far in (hidden(), hidden()),
        steps in prop::collection::vec(step(470), 1..5),
    ) {
        let shut: Vec<Step> = steps.into_iter().filter(|s| !matches!(s, Step::Common(_))).collect();
        let (a, b) = (run(map(FLAT, far.0), &shut), run(map(FLAT, far.1), &shut));
        prop_assert_eq!(&a.lots, &b.lots);
        prop_assert_eq!(&a.kept, &b.kept);
        prop_assert_eq!(a.map_text(), b.map_text());
    }
}

/// O texto inteiro do mapa sem chão, em mapas de alturas, versões, beiras e terrenos diferentes, é um só: nenhum campo, conhecido
/// ou não, leva uma altura.
#[test]
fn the_whole_map_text_tells_no_height() {
    let base = r#"{"version":3,"nome":"m","fonte":"m","licenca":"m","largura":800,"altura":900,"regioes":[],"beiras":[],
        "muros":[{"de":[0,400],"ate":[800,400],"espessura":10,"tapa":true},{"de":[70,60],"ate":[70,90],"espessura":10,"tapa":false}]}"#;
    let plain = Map::from_json(base).unwrap_or_else(|e| bad(&format!("{e}")));
    let text = plain.without_floor().players_text();
    let regions = r#""regioes":[{"tipo":"piso","pontos":[[0,0],[9,0],[9,9]],"altura":-777}]"#;
    let ramp = r#""regioes":[{"tipo":"piso","pontos":[[0,0],[9,0],[9,9]],"rampa":{"de":[0,0,-777],"ate":[9,0,555]}},
        {"tipo":"terreno-dificil","pontos":[[0,0],[9,0],[9,9]]}]"#;
    let tall = r#""espessura":10,"tapa":false,"base":-777,"topo":555"#;
    let others = [
        base.replace(r#""version":3"#, r#""version":1"#),
        base.replace(r#""version":3"#, r#""version":2"#)
            .replace(r#""regioes":[]"#, regions),
        base.replace(r#""version":3"#, r#""version":4"#)
            .replace(r#""regioes":[]"#, ramp),
        base.replace(r#""beiras":[]"#, r#""beiras":[{"de":[5,5],"ate":[99,77]}]"#),
        base.replace(r#""espessura":10,"tapa":false"#, tall),
    ];
    for t in others {
        let m = Map::from_json(&t).unwrap_or_else(|e| bad(&format!("{e}: {t}")));
        assert_eq!(m.without_floor().players_text(), text, "{t}");
        assert_eq!(
            Map::from_json(&text).map(|m| m.walls().len()),
            Ok(m.walls().len())
        );
    }
    // com aberturas, janelas inclusive, as alturas também não vão
    let sill = |z: &str| {
        let window = format!(
            r#""muros":[{{"de":[1,1],"ate":[99,1],"espessura":10,"tipo":"janela","estado":"fechada","secreta":false,"quem_abre":"todos"{z}}},"#
        );
        let t = base
            .replace(r#""version":3"#, r#""version":4"#)
            .replace(r#""muros":["#, &window);
        let m = Map::from_json(&t).unwrap_or_else(|e| bad(&format!("{e}: {t}")));
        m.without_floor().players_text()
    };
    assert_eq!(sill(""), sill(r#","base":-777,"topo":555"#));
}
