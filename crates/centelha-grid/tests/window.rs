//! Passar pela janela aberta, na luta e fora dela: o Tick em que a peça aparece do outro lado, o destino, o que impede, e o
//! que o grupo não pode descobrir por aí.

mod table;

use centelha_grid::Point;
use centelha_grid::board::number::renumber_kind;
use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::wire::{
    batch_to_json, event_from_json, event_to_json, hash_text, intent_from_json, refusal_code,
    view_to_json,
};
use centelha_grid::board::{
    ApplyError, Board, Bump, Event, EventKind, Intent, Landing, Owner, Piece, Role, Through,
    TickMore, apply, preview, reaches_door, reaches_window, undo, validate, window_ahead,
};
use centelha_grid::clock::{ActionKind, ClockEvent, Mode};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::path::check_path;
use centelha_grid::tick::Order;
use centelha_grid::timing::TimingPhase;
use proptest::prelude::*;
use table::{World, bad, p, piece};

const ME: Owner = Owner::Player(7);
/// A janela aberta, de 1 m, e a fechada.
const OPEN: usize = 1;
const SHUT: usize = 3;

/// A parede em x = 500, com a janela aberta em y de 400 a 500 e a fechada de 600 a 700. `extra` são muros a mais, `base`, a do
/// peitoril da aberta, e `regions`, os níveis.
fn map_with(regions: &str, base: &str, extra: &str) -> Map {
    map_of(&map_text(regions, base, extra))
}

fn map_of(text: &str) -> Map {
    Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()))
}

/// A sala com a janela aberta que qualquer um fecha.
fn everyones() -> Map {
    map_of(&map_text("", "", "").replace("mestre", "todos"))
}

fn map_text(regions: &str, base: &str, extra: &str) -> String {
    format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
    "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}{regions}], "beiras": [], "muros": [
    {{"de": [500, 0], "ate": [500, 400], "espessura": 20, "tapa": true}},
    {{"de": [500, 400], "ate": [500, 500], "espessura": 20, "tipo": "janela", "estado": "aberta", "secreta": false, "quem_abre": "mestre"{base}}},
    {{"de": [500, 500], "ate": [500, 600], "espessura": 20, "tapa": true}},
    {{"de": [500, 600], "ate": [500, 700], "espessura": 20, "tipo": "janela", "estado": "fechada", "secreta": false, "quem_abre": "todos"}},
    {{"de": [500, 700], "ate": [500, 1000], "espessura": 20, "tapa": true}}{extra}]}}"#
    )
}

fn plain() -> Map {
    map_with("", "", "")
}

/// O nível de altura `z` do lado de lá da parede, a partir da face dela.
fn beyond(z: i32) -> String {
    format!(
        r#", {{"tipo": "piso", "altura": {z}, "pontos": [[510, 0], [1000, 0], [1000, 1000], [510, 1000]]}}"#
    )
}

/// O que o Tick diz das janelas, e quem esbarrou.
type Told = (Vec<(u32, usize, Through)>, Vec<(u32, Bump)>);

struct Scene {
    map: Map,
    w: World,
}

impl Scene {
    /// As peças de `bodies` na luta, com a mesma Iniciativa.
    fn new(map: Map, bodies: &[(u32, Piece)]) -> Self {
        let mut s = Self::calm(map, bodies);
        let rolls = bodies.iter().map(|b| (b.0, 12, 0)).collect();
        s.act(&Intent::Initiative { rolls });
        s
    }

    /// As mesmas peças fora da luta.
    fn calm(map: Map, bodies: &[(u32, Piece)]) -> Self {
        let w = World::new(Board::new(&map, Mode::Pgr), &map);
        let mut s = Self { map, w };
        for &(piece, body) in bodies {
            s.act(&Intent::Place { piece, body });
        }
        s
    }

    fn act(&mut self, intent: &Intent) -> Vec<Event> {
        let from = self.w.log.len();
        assert!(
            self.w.act(&self.map, Role::Master, intent, false),
            "{intent:?}: {:?}",
            self.code(Role::Master, intent)
        );
        let events = self.w.log[from..].to_vec();
        for e in &events {
            let text = event_to_json(e).unwrap_or_else(|w| bad(&w.to_string()));
            assert_eq!(event_from_json(&text).as_ref(), Ok(e), "{text}");
        }
        events
    }

    fn code(&self, role: Role, intent: &Intent) -> Option<String> {
        validate(&self.w.board, &self.map, role, intent)
            .err()
            .map(|r| refusal_code(&r).to_string())
    }

    fn pass(&mut self, piece: u32) {
        self.act(&through(piece, OPEN));
    }

    /// Fecha o Tick: o que ele diz das janelas, e quem esbarrou.
    fn tick(&mut self) -> Told {
        told(&self.act(&Intent::CloseTick))
    }

    fn at(&self, id: u32) -> Point {
        self.w.board.pieces().get(id).map_or(p(0, 0), |q| q.pos)
    }

    fn free(&self, id: u32) -> bool {
        self.w.board.clock().phase(id) == Some(TimingPhase::Idle)
    }

    fn shut(&mut self, wall: usize) {
        self.act(&Intent::Door {
            piece: None,
            wall,
            action: DoorAction::Close,
        });
    }
}

fn told(events: &[Event]) -> Told {
    let windows = events.iter().find_map(|e| match &e.kind {
        EventKind::TickClosed { more, .. } | EventKind::Completed { more, .. } => {
            Some(more.windows.clone())
        }
        _ => None,
    });
    let bumps = events.iter().filter_map(|e| match e.kind {
        EventKind::Bumped { piece, into, .. } => Some((piece, into)),
        _ => None,
    });
    (windows.unwrap_or_default(), bumps.collect())
}

fn through(piece: u32, wall: usize) -> Intent {
    Intent::Door {
        piece: Some(piece),
        wall,
        action: DoorAction::Pass,
    }
}

fn from_afar(piece: u32, wall: usize, path: &[(i32, i32)]) -> Intent {
    Intent::Order {
        piece,
        order: Order::Use {
            wall,
            what: DoorUse::Pass,
            path: path.iter().map(|&(x, y)| p(x, y)).collect(),
            speed: 250,
        },
    }
}

/// 2 Ticks: no Preparo ela segue onde está, e no fechamento do Tick da Ação aparece do outro lado, livre. A Defesa é a de quem
/// usa a porta.
#[test]
fn two_ticks_and_it_is_across() {
    let mut s = Scene::new(plain(), &[(1, piece(450, 450, ME))]);
    let start = s.w.board.clone();
    s.pass(1);
    let guard = |s: &Scene| s.w.board.clock().guard(1);
    assert_eq!(guard(&s), Some(-2));
    assert_eq!(s.tick(), (vec![], vec![]));
    assert_eq!((s.at(1), guard(&s)), (p(450, 450), Some(-4)));
    let events = s.act(&Intent::CloseTick);
    assert_eq!(told(&events), (vec![(1, OPEN, Through::Passed)], vec![]));
    assert_eq!(
        (s.at(1), s.free(1), guard(&s)),
        (p(536, 450), true, Some(0))
    );
    let Some(EventKind::TickClosed { more, .. }) = events.first().map(|e| &e.kind) else {
        return bad("tick");
    };
    let want = vec![(p(450, 450), 0), (p(464, 450), 500), (p(536, 450), 1000)];
    assert_eq!(more.paths, vec![(1, want)]);
    // desfazer o Tick a põe de volta
    let seq = events.first().map_or(0, |e| e.seq);
    let (_, back) = undo(&s.w.base, &s.map, Role::Master, &s.w.log, seq, None)
        .unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(back.pieces().get(1).map(|q| q.pos), Some(p(450, 450)));
    assert_ne!(back.clock(), start.clock());
}

/// O instantâneo guarda a ação em curso e a ordem de ir até lá.
#[test]
fn the_snapshot_keeps_it() {
    let mut s = Scene::new(
        plain(),
        &[(1, piece(450, 450, ME)), (2, piece(200, 450, ME))],
    );
    s.pass(1);
    s.act(&from_afar(2, OPEN, &[(300, 450), (460, 450)]));
    let bytes = s.w.board.encode().unwrap_or_default();
    assert_eq!(Board::read(&bytes, &s.map).as_ref(), Ok(&s.w.board));
}

/// De longe, ela anda, chega e começa no Tick seguinte. A janela que se fecha no meio do caminho acaba com a ordem.
#[test]
fn from_afar_it_walks_first() {
    let mut s = Scene::new(plain(), &[(1, piece(200, 450, ME))]);
    s.act(&from_afar(1, OPEN, &[(460, 450)]));
    let mut ticks = 0;
    while s.at(1).x() < 500 && ticks < 9 {
        s.tick();
        ticks += 1;
    }
    assert_eq!((s.at(1), ticks), (p(536, 450), 3));

    let mut s = Scene::new(plain(), &[(1, piece(200, 450, ME))]);
    s.act(&from_afar(1, OPEN, &[(460, 450)]));
    s.shut(OPEN);
    for _ in 0..3 {
        assert_eq!(s.tick(), (vec![], vec![]));
    }
    assert!(s.free(1) && s.w.board.orders().get(1).is_none());
    assert!(s.at(1).x() < 500);
}

/// O destino é o mais perto dentro do vão: perto do canto, a peça passa encostada no lado dele, sem invadir o muro.
#[test]
fn it_lands_in_front_of_the_gap() {
    for (y, land) in [(380, 435), (420, 435), (450, 450), (480, 465), (520, 465)] {
        let mut s = Scene::new(plain(), &[(1, piece(440, y, ME))]);
        s.pass(1);
        s.tick();
        s.tick();
        assert_eq!(s.at(1), p(536, land), "{y}");
    }
    // e volta
    let mut s = Scene::new(plain(), &[(1, piece(560, 450, ME))]);
    s.pass(1);
    s.tick();
    s.tick();
    assert_eq!(s.at(1), p(464, 450));
}

/// O que recusa na hora, pelo que é fixo: a fechada, a porta, o vão estreito, o peitoril alto, o muro logo atrás, o chão alto.
#[test]
fn what_it_refuses() {
    let near = |body: Piece, map: Map, wall: usize| {
        let s = Scene::new(map.clone(), &[(1, body)]);
        let calm = Scene::calm(map, &[(1, body)]);
        let got = [&s, &calm].map(|s| s.code(Role::Player(7), &through(1, wall)));
        assert_eq!(got[0], got[1]);
        assert_eq!(got[0], s.code(Role::Master, &through(1, wall)));
        got[0].clone().unwrap_or_default()
    };
    let me = |x, y| piece(x, y, ME);
    assert_eq!(near(me(450, 450), plain(), OPEN), "");
    assert_eq!(near(me(450, 650), plain(), SHUT), "porta_esta_fechada");
    assert_eq!(near(me(450, 550), plain(), 2), "porta_nao_e_abertura");
    assert_eq!(near(me(300, 450), plain(), OPEN), "nao_alcanca");
    let big = |radius| Piece {
        radius,
        ..me(420, 450)
    };
    assert_eq!(near(big(40), plain(), OPEN), "");
    assert_eq!(near(big(41), plain(), OPEN), "porta_nao_cabe");
    let sill = |z: i32| map_with("", &format!(r#", "base": {z}"#), "");
    assert_eq!(near(me(450, 450), sill(100), OPEN), "");
    assert_eq!(near(me(450, 450), sill(101), OPEN), "porta_alta_demais");
    // o peitoril é da altura do chão de onde ela sai, e a peça maior passa por um mais alto
    let tall = Piece {
        height: 340,
        ..me(450, 450)
    };
    assert_eq!(near(tall, sill(200), OPEN), "");
    let behind = r#", {"de": [550, 300], "ate": [550, 600], "espessura": 20, "tapa": true}"#;
    assert_eq!(
        near(me(450, 450), map_with("", "", behind), OPEN),
        "lugar_ocupado"
    );
    let up = map_with(&beyond(300), "", "");
    assert_eq!(near(me(450, 450), up, OPEN), "subida");
}

/// Do outro lado o chão é mais baixo do que ela desce: na luta, ela passa e cai, e fora da luta, onde não há salto, recusa.
#[test]
fn the_lower_floor_is_a_fall() {
    let low = || map_with(&beyond(-300), "", "");
    let mut s = Scene::new(low(), &[(1, piece(450, 450, ME))]);
    s.pass(1);
    s.tick();
    let events = s.act(&Intent::CloseTick);
    assert_eq!(told(&events).0, vec![(1, OPEN, Through::Passed)]);
    let Some(EventKind::TickClosed { drops, .. }) = events.first().map(|e| &e.kind) else {
        return bad("tick");
    };
    let fall: Vec<_> = drops.iter().map(|d| (d.0, d.1.land, d.1.height)).collect();
    assert_eq!(fall, vec![(1, p(536, 450), 300)]);
    assert_eq!(s.at(1), p(536, 450));
    let s = Scene::calm(low(), &[(1, piece(450, 450, ME))]);
    assert_eq!(
        s.code(Role::Player(7), &through(1, OPEN)).as_deref(),
        Some("subida")
    );
}

/// Fora da luta ela passa na hora, sem gastar Ticks, e o caminho comum continua barrado.
#[test]
fn out_of_the_fight_it_just_moves() {
    let mut s = Scene::calm(plain(), &[(1, piece(450, 450, ME))]);
    let events = s.act(&through(1, OPEN));
    assert!(matches!(
        events.as_slice(),
        [Event { kind: EventKind::Moved { piece: 1, path, .. }, .. }]
            if path.as_slice() == [p(450, 450), p(464, 450), p(536, 450)]
    ));
    let walk = Intent::Move {
        piece: 1,
        route: vec![p(536, 450), p(450, 450)],
        expect: p(536, 450),
    };
    assert!(s.code(Role::Master, &walk).is_some());
    let nobody = Intent::Door {
        piece: None,
        wall: OPEN,
        action: DoorAction::Pass,
    };
    assert!(s.code(Role::Master, &nobody).is_some());
}

/// Fechada antes do fim, ela não passa: gastou os 2 Ticks e fica livre.
#[test]
fn shut_in_time_it_stays() {
    let mut s = Scene::new(plain(), &[(1, piece(450, 450, ME))]);
    s.pass(1);
    s.tick();
    s.shut(OPEN);
    assert_eq!(s.tick().0, vec![(1, OPEN, Through::Shut)]);
    assert_eq!((s.at(1), s.free(1)), (p(450, 450), true));
}

/// Uma de cada lado trocam de lugar. Duas do mesmo lado para o mesmo ponto: passa a de menor número.
#[test]
fn the_crossings() {
    let foe = |x, y| piece(x, y, Owner::Master);
    let mut s = Scene::new(plain(), &[(1, piece(464, 450, ME)), (2, foe(536, 450))]);
    // a de lá ocupa o destino, e quem joga a vê
    assert_eq!(
        s.code(Role::Player(7), &through(1, OPEN)).as_deref(),
        Some("lugar_ocupado")
    );
    s.act(&Intent::Reposition {
        piece: 2,
        to: p(570, 520),
    });
    s.pass(1);
    s.act(&Intent::Reposition {
        piece: 1,
        to: p(430, 380),
    });
    s.act(&Intent::Reposition {
        piece: 2,
        to: p(536, 450),
    });
    s.pass(2);
    s.act(&Intent::Reposition {
        piece: 1,
        to: p(464, 450),
    });
    s.tick();
    let both = vec![(1, OPEN, Through::Passed), (2, OPEN, Through::Passed)];
    assert_eq!(s.tick(), (both, vec![]));
    assert_eq!((s.at(1), s.at(2)), (p(536, 450), p(464, 450)));

    let mut s = Scene::new(plain(), &[(1, piece(440, 390, ME)), (2, foe(440, 510))]);
    s.pass(1);
    s.pass(2);
    s.tick();
    let one = vec![(1, OPEN, Through::Passed), (2, OPEN, Through::NoRoom)];
    assert_eq!(s.tick(), (one, vec![]));
    assert_eq!((s.at(1), s.at(2)), (p(536, 435), p(440, 510)));
    assert!(s.free(1) && s.free(2));
}

/// A que não passa continua no lugar dela, e quem ia para lá também não passa.
#[test]
fn who_stays_keeps_its_place() {
    let foe = |x, y| piece(x, y, Owner::Master);
    let put = |piece, x, y| Intent::Reposition { piece, to: p(x, y) };
    for held in [true, false] {
        let bodies = [
            (1, piece(440, 390, ME)),
            (2, foe(560, 480)),
            (3, foe(800, 800)),
        ];
        let mut s = Scene::new(plain(), &bodies);
        s.pass(2);
        s.act(&put(2, 560, 520));
        s.pass(1);
        s.act(&put(1, 440, 450));
        s.act(&put(2, 560, 480));
        if held {
            // no destino da 1, e fora do da 2, que é do mesmo lado que ela
            s.act(&put(3, 540, 402));
        }
        s.tick();
        let how = if held {
            Through::NoRoom
        } else {
            Through::Passed
        };
        let both = vec![(1, OPEN, how), (2, OPEN, how)];
        assert_eq!(s.tick(), (both, vec![]));
        let ends = if held {
            [p(440, 450), p(560, 480)]
        } else {
            [p(536, 450), p(464, 465)]
        };
        assert_eq!([s.at(1), s.at(2)], ends);
    }
}

/// Derrubada no Preparo, perde a ação; e no Tick da Ação também, ao contrário de quem está na porta.
#[test]
fn the_fall_stops_it() {
    for wait in [0, 1] {
        let mut s = Scene::new(plain(), &[(1, piece(450, 450, ME))]);
        s.pass(1);
        for _ in 0..wait {
            s.tick();
        }
        s.act(&Intent::Fall { piece: 1, rest: 2 });
        assert!(s.w.board.clock().action(1).is_none(), "{wait}");
        assert_eq!(s.tick(), (vec![], vec![]));
        assert_eq!(s.at(1), p(450, 450));
    }
}

/// O Mestre completa a passagem na hora, a que começou e a que ainda ia andar até lá.
#[test]
fn the_master_completes_it() {
    for ask in [through(1, OPEN), from_afar(1, OPEN, &[(460, 450)])] {
        let far = matches!(ask, Intent::Order { .. });
        let at = if far { p(300, 450) } else { p(450, 450) };
        let mut s = Scene::new(plain(), &[(1, piece(at.x(), at.y(), ME))]);
        s.act(&ask);
        let events = s.act(&Intent::Complete { piece: 1 });
        assert_eq!(told(&events).0, vec![(1, OPEN, Through::Passed)], "{ask:?}");
        assert_eq!((s.at(1), s.free(1)), (p(536, 450), true));
        assert!(s.w.board.orders().get(1).is_none());
        // o evento mexido não entra
        let seq = events.first().map_or(0, |e| e.seq);
        let before = replay_until(&s, seq);
        let mut other = events[0].clone();
        if let EventKind::Completed { more, .. } = &mut other.kind {
            more.windows = vec![(1, OPEN, Through::Shut)];
        }
        let mut board = before;
        assert_eq!(apply(&mut board, &s.map, &other), Err(ApplyError::Mismatch));
    }
}

fn replay_until(s: &Scene, seq: u64) -> Board {
    let mut board = s.w.base.clone();
    for e in s.w.log.iter().filter(|e| e.seq < seq) {
        apply(&mut board, &s.map, e).unwrap_or_else(|w| bad(&w.to_string()));
    }
    board
}

/// O `tick` traz as janelas de quem passava, e só elas: faltando, sobrando, com outro resultado ou outro muro, não entra.
#[test]
fn the_event_must_fit() {
    let mut s = Scene::new(
        plain(),
        &[(1, piece(450, 450, ME)), (2, piece(200, 200, ME))],
    );
    s.pass(1);
    s.tick();
    let before = s.w.board.clone();
    let good = s.act(&Intent::CloseTick)[0].clone();
    let with = |windows: &[(u32, usize, Through)], stay: bool| {
        let mut e = good.clone();
        if let EventKind::TickClosed {
            more, positions, ..
        } = &mut e.kind
        {
            more.windows = windows.to_vec();
            if stay {
                positions.clear();
                more.paths.clear();
            }
        }
        apply(&mut before.clone(), &s.map, &e)
    };
    let ok = (1, OPEN, Through::Passed);
    assert_eq!(with(&[ok], false), Ok(()));
    assert_eq!(with(&[(1, OPEN, Through::NoRoom)], true), Ok(()));
    for (windows, stay) in [
        (vec![], false),
        (vec![ok], true),
        (vec![(1, OPEN, Through::Shut)], true),
        (vec![(1, SHUT, Through::Passed)], false),
        (vec![(2, OPEN, Through::NoRoom)], true),
        (vec![ok, (2, OPEN, Through::NoRoom)], false),
    ] {
        assert_eq!(
            with(&windows, stay),
            Err(ApplyError::Mismatch),
            "{windows:?}"
        );
    }
    let text = event_to_json(&good).unwrap_or_default();
    assert!(text.contains(r#""janelas":[[1,1,"passou"]]"#), "{text}");
    for bad_one in [
        r#""janelas":[[1,1,"voou"]]"#,
        r#""janelas":[[1,1]]"#,
        r#""janelas":[[1,1,"passou"],[1,1,"passou"]]"#,
        r#""janelas":[]"#,
    ] {
        let other = text.replace(r#""janelas":[[1,1,"passou"]]"#, bad_one);
        assert!(event_from_json(&other).is_err(), "{bad_one}");
    }
}

/// O texto da intenção.
#[test]
fn the_intent_in_text() {
    let text = r#"{"v":1,"tipo":"porta","peca":1,"muro":1,"acao":"passar"}"#;
    assert_eq!(intent_from_json(text).ok(), Some(through(1, OPEN)));
}

/// A escondida no destino: o pedido de quem joga é aceito, a peça gasta o tempo e não passa. O grupo recebe o mesmo que
/// receberia se outra coisa qualquer que ele não vê a impedisse, e o Mestre sabe quem foi.
#[test]
fn the_hidden_one_in_the_way() {
    let foe = |x, y| piece(x, y, Owner::Master);
    let run = |at: (i32, i32)| {
        let mut s = Scene::new(plain(), &[(1, piece(450, 450, ME))]);
        let kept = s.w.lots.len();
        s.act(&Intent::PlaceHidden {
            piece: 9,
            body: foe(at.0, at.1),
        });
        s.act(&Intent::Initiative {
            rolls: vec![(9, 12, 0)],
        });
        s.tick();
        while !s.free(9) {
            s.tick();
        }
        // o Mestre, que a vê, ouve a recusa
        let master = s.code(Role::Master, &through(1, OPEN));
        assert_eq!(master.as_deref(), Some("lugar_ocupado"));
        assert!(s.w.act(&s.map, Role::Player(7), &through(1, OPEN), false));
        s.tick();
        let got = s.tick();
        assert_eq!((s.at(1), s.free(1)), (p(450, 450), true));
        s.tick();
        let view = view_to_json(&s.w.view).unwrap_or_default();
        (got, s.w.lots[kept..].to_vec(), view)
    };
    let still = run((536, 450));
    assert_eq!(
        still.0,
        (vec![(1, OPEN, Through::NoRoom)], vec![(1, Bump::Piece(9))])
    );
    // a do lado do destino, que só o toca
    let side = run((560, 490));
    assert_eq!((&still.1, &still.2), (&side.1, &side.2));
    assert!(
        still
            .1
            .iter()
            .all(|l| !l.contains("janelas") && !l.contains("ocupada"))
    );
    assert!(
        still.1.iter().all(|l| !l.contains("esbarrou")),
        "{:?}",
        still.1
    );
}

/// O que o Mestre faz com a escondida do segundo mundo, ou o jogador com a dele.
#[derive(Debug, Clone, Copy)]
enum Step {
    Close,
    Pass(u32),
    Walk(u32, i32, i32),
    Put(i32, i32),
    Fall(u32),
    Complete(u32),
    Window(bool),
    Use(u32, DoorUse),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        5 => Just(Step::Close),
        4 => prop::sample::select(vec![1, 2, 3, 9]).prop_map(Step::Pass),
        2 => (prop::sample::select(vec![1, 2, 3, 9]), 380..620_i32, 380..520_i32)
            .prop_map(|(id, x, y)| Step::Walk(id, x, y)),
        2 => (380..620_i32, 380..520_i32).prop_map(|(x, y)| Step::Put(x, y)),
        1 => prop::sample::select(vec![1, 9]).prop_map(Step::Fall),
        1 => prop::sample::select(vec![1, 3, 9]).prop_map(Step::Complete),
        1 => any::<bool>().prop_map(Step::Window),
        3 => (
            prop::sample::select(vec![1, 2, 3, 9]),
            prop::sample::select(vec![DoorUse::Open, DoorUse::Close, DoorUse::Slam]),
        )
            .prop_map(|(id, what)| Step::Use(id, what)),
    ]
}

/// A 3 ou a 9, do Mestre, vai abrir ou fechar a janela: ao lado dela, o pedido começa a ação (`declarar`); de longe, ou antes
/// de entrar na luta, fica guardado como ordem, e a ação começa num `tick`, ou acaba num completar, sem `declarar`.
fn is_to_use_it(k: &EventKind) -> bool {
    let (piece, what) = match k {
        EventKind::Clock(ClockEvent::Declare { piece, action }) => match action.kind {
            ActionKind::Door { what, .. } => (piece, what),
            _ => return false,
        },
        EventKind::Ordered {
            piece,
            order: Order::Use { what, .. },
        } => (piece, *what),
        _ => return false,
    };
    matches!(piece, 3 | 9) && what != DoorUse::Pass
}

/// Os dois mundos de [`the_window_in_two_worlds`], com a 9 começando em `start`.
fn two_worlds(steps: &[Step], start: (i32, i32)) -> Result<(), TestCaseError> {
    let map = everyones();
    let bodies = [
        (1, piece(450, 430, ME)),
        (2, piece(380, 470, ME)),
        (3, piece(620, 440, Owner::Master)),
    ];
    let mut a = Scene::new(map, &bodies);
    let mut b = Scene {
        map: a.map.clone(),
        w: a.w.clone(),
    };
    let hide = Intent::PlaceHidden {
        piece: 9,
        body: piece(start.0, start.1, Owner::Master),
    };
    b.act(&hide);
    b.act(&Intent::Initiative {
        rolls: vec![(9, 12, 0)],
    });
    for &step in steps {
        let ask = match step {
            Step::Close => Intent::CloseTick,
            Step::Pass(id) => through(id, OPEN),
            Step::Walk(id, x, y) => Intent::Order {
                piece: id,
                order: Order::GoTo {
                    dest: p(x, y),
                    speed: 100,
                    jump: false,
                },
            },
            Step::Put(x, y) => Intent::Reposition {
                piece: 9,
                to: p(x, y),
            },
            Step::Fall(piece) => Intent::Fall { piece, rest: 1 },
            Step::Complete(piece) => Intent::Complete { piece },
            Step::Window(open) => Intent::Door {
                piece: None,
                wall: OPEN,
                action: if open {
                    DoorAction::Open
                } else {
                    DoorAction::Close
                },
            },
            Step::Use(id, what) => using(id, OPEN, what, &[]),
        };
        let mine = matches!(
            step,
            Step::Pass(1 | 2) | Step::Walk(1 | 2, ..) | Step::Use(1 | 2, _)
        );
        let role = if mine { Role::Player(7) } else { Role::Master };
        if mine {
            let (x, y) = (a.code(role, &ask), b.code(role, &ask));
            prop_assert_eq!(x, y, "{:?}", step);
        }
        let only = matches!(
            step,
            Step::Pass(9)
                | Step::Use(9, _)
                | Step::Walk(9, ..)
                | Step::Put(..)
                | Step::Fall(9)
                | Step::Complete(9)
        );
        let from = b.w.log.len();
        let was = a.w.board.doors().get(OPEN).map(|d| d.state);
        let gave = b.w.act(&b.map, role, &ask, only);
        if !only {
            let same = a.w.act(&a.map, role, &ask, false);
            // o Mestre ouve da escondida: aí os mundos já são outros
            if same != gave {
                return Ok(());
            }
        }
        let seen = |w: &World| [1, 2, 3].map(|id| w.board.pieces().get(id).map(|q| q.pos));
        if seen(&a.w) != seen(&b.w) {
            let bumped = b.w.log[from..]
                .iter()
                .any(|e| matches!(e.kind, EventKind::Bumped { .. }));
            let passing = told(&b.w.log[from..])
                .0
                .iter()
                .any(|w| w.0 != 9 && w.2 == Through::NoRoom);
            prop_assert!(bumped || !passing, "{:?}", step);
            return Ok(());
        }
        // a janela que a escondida mexeu, ou que ela segurou para uma do Mestre, o grupo a vê mudar: só essas a mudam
        let window = |w: &World| w.board.doors().get(OPEN).map(|d| d.state);
        if window(&a.w) != window(&b.w) {
            prop_assert!(b.w.log.iter().any(|e| is_to_use_it(&e.kind)), "{:?}", step);
            // e o que ele vê é o mesmo que veria se a mão do Mestre a tivesse mexido, sem peça nenhuma
            if window(&a.w) == was {
                let hand = Intent::Door {
                    piece: None,
                    wall: OPEN,
                    action: if was == Some(DoorState::Open) {
                        DoorAction::Close
                    } else {
                        DoorAction::Open
                    },
                };
                prop_assert!(a.w.act(&a.map, Role::Master, &hand, false));
                prop_assert_eq!(&a.w.view, &b.w.view, "{:?}", step);
            }
            return Ok(());
        }
        prop_assert_eq!(&a.w.lots, &b.w.lots, "{:?}", step);
        prop_assert_eq!(&a.w.view, &b.w.view);
        // ninguém termina em cima de ninguém nem num muro
        let walls = b.map.walls();
        for (&id, q) in b.w.board.pieces().iter() {
            prop_assert!(
                check_path(q.radius, &[q.pos, q.pos], walls, &[], &[]).is_ok(),
                "{}",
                id
            );
        }
    }
    for w in [&a.w, &b.w] {
        let whole = project(&w.board, &a.map, Audience::Players, Some(&w.view));
        let text = view_to_json(&whole).unwrap_or_default();
        prop_assert!(!text.contains("janelas"));
    }
    Ok(())
}

proptest! {
    /// Dois mundos: no segundo há a mais a 9, escondida, que passa pela janela, disputa o lugar, cruza com as outras ou fica
    /// na frente, e também a abre, a fecha ou fica no vão dela. Enquanto ela não muda o que acontece com as peças que o
    /// grupo vê, ele recebe exatamente o mesmo; e quando muda, o Mestre recebe o `esbarrou`. O pedido do jogador tem a mesma resposta nos dois.
    #[test]
    fn the_window_in_two_worlds(
        steps in prop::collection::vec(step(), 1..14),
        start in prop::sample::select(vec![(536, 450), (545, 380), (430, 380), (440, 510), (560, 510), (300, 300)]),
    ) {
        two_worlds(&steps, start)?;
    }
}

/// A ordem de fechar guardada, com a 9 longe: posta ao lado da janela, a peça a fecha nos Ticks seguintes ou no completar,
/// sem `declarar` nenhum. O grupo só vê a janela se fechar. Dois casos que o sorteio achou.
#[test]
fn the_kept_order_closes_the_window() {
    let far = Step::Use(9, DoorUse::Close);
    let ticks = [
        far,
        Step::Put(535, 380),
        Step::Close,
        Step::Close,
        Step::Close,
    ];
    let at_once = [far, Step::Put(397, 400), Step::Complete(9)];
    for steps in [&ticks[..], &at_once] {
        let got = two_worlds(steps, (300, 300));
        assert!(got.is_ok(), "{got:?}");
    }
}

/// O que o jogador recebe não tem o campo `janelas`, nem quando a peça passa.
#[test]
fn the_field_is_the_masters() {
    let mut s = Scene::new(plain(), &[(1, piece(450, 450, ME))]);
    s.pass(1);
    s.tick();
    let before = s.w.view.clone();
    let events = s.act(&Intent::CloseTick);
    assert!(!told(&events).0.is_empty());
    let (lot, _) = centelha_grid::board::batch::filter(
        Some(&before),
        &s.w.board,
        &s.map,
        Audience::Players,
        &events,
    );
    let lot = lot.unwrap_or_else(|| bad("lote"));
    assert!(!batch_to_json(&lot).unwrap_or_default().contains("janelas"));
    assert_eq!(
        s.w.board.doors().get(OPEN).map(|d| d.state),
        Some(DoorState::Open)
    );
}

/// Vale onde cada uma terminou o Tick: quem anda até o destino no mesmo Tick chega antes, e a passagem não acontece.
#[test]
fn who_walks_there_gets_there_first() {
    let foe = piece(700, 450, Owner::Master);
    let mut s = Scene::new(plain(), &[(1, piece(450, 450, ME)), (2, foe)]);
    s.pass(1);
    s.tick();
    let order = Order::GoTo {
        dest: p(545, 450),
        speed: 250,
        jump: false,
    };
    s.act(&Intent::Order { piece: 2, order });
    assert_eq!(s.tick().0, vec![(1, OPEN, Through::NoRoom)]);
    assert_eq!((s.at(1), s.at(2)), (p(450, 450), p(545, 450)));
}

/// A aliada junto ao vão deixa passar, e a inimiga no mesmo lugar, não.
#[test]
fn the_ally_lets_it_through() {
    for (owner, want) in [(ME, None), (Owner::Master, Some("lugar_ocupado"))] {
        let bodies = [(1, piece(440, 390, ME)), (2, piece(464, 475, owner))];
        let s = Scene::new(plain(), &bodies);
        let got = s.code(Role::Player(7), &through(1, OPEN));
        assert_eq!(got.as_deref(), want);
    }
}

/// Um muro entre a peça e o vão: dali não passa, e quem ia a pé segue pelo caminho até onde dá.
#[test]
fn a_wall_before_the_gap() {
    let corner = r#", {"de": [450, 300], "ate": [450, 395], "espessura": 10, "tapa": true}"#;
    let map = map_with("", "", corner);
    let s = Scene::new(map.clone(), &[(1, piece(410, 380, ME))]);
    let got = s.code(Role::Player(7), &through(1, OPEN));
    assert_eq!(got.as_deref(), Some("nao_alcanca"));

    let mut s = Scene::new(map, &[(1, piece(410, 340, ME))]);
    let order = Order::Use {
        wall: OPEN,
        what: DoorUse::Pass,
        path: vec![p(410, 380), p(420, 450)],
        speed: 40,
    };
    s.act(&Intent::Order { piece: 1, order });
    let mut told = Vec::new();
    for _ in 0..12 {
        told.extend(s.tick().0);
    }
    assert_eq!(told, vec![(1, OPEN, Through::Passed)]);
}

/// Fora da luta, a escondida no destino também não se denuncia na resposta: a peça fica onde está, e o Mestre sabe.
#[test]
fn hidden_out_of_the_fight() {
    let mut s = Scene::calm(plain(), &[(1, piece(450, 450, ME))]);
    let body = piece(536, 450, Owner::Master);
    s.act(&Intent::PlaceHidden { piece: 9, body });
    let ask = through(1, OPEN);
    let events = validate(&s.w.board, &s.map, Role::Player(7), &ask);
    let kinds: Vec<_> = events.into_iter().flatten().map(|e| e.kind).collect();
    let bumped = EventKind::Bumped {
        piece: 1,
        into: Bump::Piece(9),
        pos: p(450, 450),
    };
    assert_eq!(kinds, vec![bumped]);
}

/// A troca de números põe a lista de novo em ordem de peça.
#[test]
fn renumbered_in_order() {
    let windows = vec![(1, OPEN, Through::Passed), (2, OPEN, Through::NoRoom)];
    let kind = EventKind::Completed {
        piece: 1,
        to: None,
        drops: vec![],
        more: TickMore {
            windows,
            ..TickMore::default()
        },
    };
    let EventKind::Completed { more, .. } = renumber_kind(&kind, &|n| 10 - n) else {
        return bad("completada");
    };
    let want = vec![(8, OPEN, Through::NoRoom), (9, OPEN, Through::Passed)];
    assert_eq!(more.windows, want);
}

/// Sai de uma área, no Tick da Ação, andando 120 cm sem sair do lugar: dá esse passo pago neste Tick.
fn dodge(s: &Scene, piece: u32) -> Intent {
    let here = s.at(piece);
    let there = p(here.x(), here.y() + 30);
    Intent::OffBeatMove {
        piece,
        route: vec![here, there, here, there, here],
        expect: here,
        area: true,
    }
}

/// Com a ação numa janela e a ordem de passar por outra, o completar passa por uma só: a da ordem, que vem depois.
#[test]
fn completing_two_windows_passes_through_one() {
    for path in [vec![], vec![(450, 640)]] {
        let mut s = Scene::new(plain(), &[(1, piece(450, 550, ME))]);
        s.act(&Intent::Door {
            piece: None,
            wall: SHUT,
            action: DoorAction::Open,
        });
        s.pass(1);
        s.tick();
        let step = dodge(&s, 1);
        s.act(&step);
        s.act(&from_afar(1, SHUT, &path));
        let events = s.act(&Intent::Complete { piece: 1 });
        assert_eq!(told(&events).0, vec![(1, SHUT, Through::Passed)]);
        assert_eq!(s.at(1).x(), 536);
        assert!(s.at(1).y() > 600, "{path:?}");
    }
    // a que só anda a tira do lugar, e a passagem se perde
    let mut s = Scene::new(plain(), &[(1, piece(450, 420, ME))]);
    s.pass(1);
    s.tick();
    let step = dodge(&s, 1);
    s.act(&step);
    let order = Order::GoTo {
        dest: p(450, 470),
        speed: 120,
        jump: false,
    };
    s.act(&Intent::Order { piece: 1, order });
    let events = s.act(&Intent::Complete { piece: 1 });
    assert_eq!((told(&events).0, s.at(1)), (vec![], p(450, 470)));
    // a ordem que não chega a lugar nenhum não tira a passagem em curso
    let mut s = Scene::new(plain(), &[(1, piece(450, 420, ME))]);
    s.act(&Intent::Door {
        piece: None,
        wall: SHUT,
        action: DoorAction::Open,
    });
    s.pass(1);
    s.tick();
    let step = dodge(&s, 1);
    s.act(&step);
    s.act(&from_afar(1, SHUT, &[]));
    let events = s.act(&Intent::Complete { piece: 1 });
    assert_eq!(told(&events).0, vec![(1, OPEN, Through::Passed)]);
}

proptest! {
    /// Quem age pode andar com o passo pago para sair de uma área, e as outras param em cima dela: o assentamento a põe ao
    /// lado, no alto de um degrau por onde se cai. Ainda assim, a queda dela é só a da janela, e termina onde ela terminou.
    #[test]
    fn pushed_and_through_the_window(
        steps in prop::option::of((-60..60_i32, -60..60_i32, any::<bool>())),
        goes in prop::collection::vec((380..470_i32, 380..520_i32, any::<bool>()), 3),
        lift in 0..20_u32,
        waits in 0..2_u8,
    ) {
        let low = r#", {"tipo": "piso", "altura": -300, "pontos": [[0, 0], [400, 0], [400, 1000], [0, 1000]]}"#;
        let map = map_with(&format!("{}{low}", beyond(-300)), "", "");
        let me = Piece { overhead_lift: lift, ..piece(440, 450, ME) };
        let bodies = [
            (1, me),
            (2, piece(440, 300, ME)),
            (3, piece(440, 600, ME)),
            (4, piece(440, 700, Owner::Master)),
        ];
        let mut s = Scene::new(map, &bodies);
        s.pass(1);
        for _ in 0..waits {
            s.tick();
        }
        if let Some((x, y, jump)) = steps {
            let step = dodge(&s, 1);
            if s.w.act(&s.map, Role::Master, &step, false) {
                let from = s.at(1);
                let dest = p(from.x() + x, from.y() + y);
                let order = Order::GoTo { dest, speed: 120, jump };
                // a com salto recusa: escrita à mão, está lá como se fosse de antes
                let kind = EventKind::Ordered { piece: 1, order };
                let event = Event { v: 1, seq: s.w.board.seq() + 1, kind };
                prop_assert_eq!(apply(&mut s.w.board, &s.map, &event), Ok(()));
                s.w.log.push(event);
            }
        }
        for (piece, &(x, y, jump)) in (2..).zip(&goes) {
            let order = Order::GoTo { dest: p(x, y), speed: 250, jump };
            s.w.act(&s.map, Role::Master, &Intent::Order { piece, order }, false);
        }
        for _ in waits..2 {
            for e in s.act(&Intent::CloseTick) {
                let EventKind::TickClosed { drops, more, .. } = &e.kind else { continue };
                let passed = more.windows.iter().any(|w| w.2 == Through::Passed);
                let mine: Vec<_> = drops.iter().filter(|d| d.0 == 1).collect();
                prop_assert_eq!(mine.len(), usize::from(passed));
                for d in mine {
                    prop_assert_eq!((d.1.land, d.1.height), (s.at(1), 300));
                }
            }
        }
    }
}

/// O que há do outro lado: o nível, a queda com a altura, ou por que não se passa. Para quem joga, só o chão que um olho do
/// grupo vê agora: se é o da peça que passa ou o de outra, não importa.
#[test]
fn what_lies_beyond() {
    let at = p(450, 450);
    let ahead = |map: &Map, more: &[(u32, Piece)], from: Point, wall: usize| {
        let bodies = [&[(1, piece(450, 450, ME))], more].concat();
        let s = Scene::new(map.clone(), &bodies);
        let view = project(&s.w.board, map, Audience::Players, None);
        let players = map.for_players();
        let code = |r: Result<Landing, _>| r.map_err(|why| refusal_code(&why).to_string());
        (
            code(window_ahead(&s.w.board, map, (1, from), wall)),
            code(preview::window_ahead(&view, &players, (1, from), wall)),
        )
    };
    let (level, fall) = (Ok(Landing::Level), Ok(Landing::Falls(300)));
    let same = |r: Result<Landing, String>| (r.clone(), r);
    let no = |code: &str| same(Err(code.to_string()));
    assert_eq!(ahead(&plain(), &[], at, OPEN), same(level.clone()));
    // a fechada também: a conta não lê o estado dela
    assert_eq!(ahead(&plain(), &[], p(450, 650), SHUT).0, level);
    let deep = map_with(&beyond(-300), "", "");
    assert_eq!(
        ahead(&deep, &[], at, OPEN),
        (fall.clone(), Ok(Landing::Unseen))
    );
    let friend = [(2, piece(700, 450, Owner::Player(8)))];
    assert_eq!(ahead(&deep, &friend, at, OPEN), same(fall.clone()));
    // a do Mestre que está lá embaixo não é olho do grupo
    let foe = [(2, piece(700, 450, Owner::Master))];
    assert_eq!(ahead(&deep, &foe, at, OPEN).1, Ok(Landing::Unseen));
    // a subida que o grupo não vê também não se diz
    let high = map_with(&beyond(150), "", "");
    let (master, player) = ahead(&high, &[], at, OPEN);
    assert_eq!(master, Err("subida".to_owned()));
    assert!([Err("subida".to_owned()), Ok(Landing::Unseen)].contains(&player));
    // o que o lado de cá e os muros dizem vem antes, com queda ou sem
    let sill = map_with(&beyond(-300), r#", "base": 120"#, "");
    assert_eq!(ahead(&sill, &[], at, OPEN), no("porta_alta_demais"));
    assert_eq!(ahead(&deep, &[], p(300, 450), OPEN), no("nao_alcanca"));
    assert_eq!(ahead(&deep, &[], at, 0), no("porta_nao_e_abertura"));
}

/// A porta e a janela têm cada uma a sua pergunta de alcance.
#[test]
fn the_reach_of_the_window() {
    let map = plain();
    let s = Scene::new(map.clone(), &[(1, piece(450, 450, ME))]);
    let b = &s.w.board;
    let window = |at, wall| reaches_window(b, &map, (1, at), wall);
    assert!(window(p(450, 450), OPEN) && window(p(450, 650), SHUT));
    assert!(!window(p(350, 450), OPEN) && !window(p(450, 450), 0) && !window(p(450, 450), 99));
    assert!(!reaches_window(b, &map, (9, p(450, 450)), OPEN));
    // e as duas valem na janela: também se abre e se fecha
    assert!(reaches_door(b, &map, (1, p(450, 450)), OPEN));
    // a porta ao lado se alcança como porta, e não como janela
    let door = r#", {"de": [420, 540], "ate": [480, 540], "espessura": 10, "tipo": "porta", "estado": "aberta", "secreta": false, "quem_abre": "todos"}"#;
    let map = map_with("", "", door);
    let s = Scene::new(map.clone(), &[(1, piece(450, 450, ME))]);
    let b = &s.w.board;
    assert!(reaches_door(b, &map, (1, p(450, 450)), 5));
    assert!(!reaches_window(b, &map, (1, p(450, 450)), 5));
}

fn gesture(piece: u32, wall: usize, action: DoorAction) -> Intent {
    Intent::Door {
        piece: Some(piece),
        wall,
        action,
    }
}

fn using(piece: u32, wall: usize, what: DoorUse, path: &[(i32, i32)]) -> Intent {
    let mut intent = from_afar(piece, wall, path);
    if let Intent::Order {
        order: Order::Use { what: w, .. },
        ..
    } = &mut intent
    {
        *w = what;
    }
    intent
}

/// O que o fechamento do Tick diz das aberturas e do barulho.
type Turned = (Vec<(usize, DoorState)>, Vec<(usize, u32)>);

fn turned(s: &mut Scene) -> Turned {
    let events = s.act(&Intent::CloseTick);
    let more = events.into_iter().find_map(|e| match e.kind {
        EventKind::TickClosed { more, .. } => Some(more),
        _ => None,
    });
    let more = more.unwrap_or_else(|| bad("tick"));
    let doors = more.doors.iter().map(|d| (d.0, d.1)).collect();
    (doors, more.noise)
}

/// Na luta, abrir e fechar a janela custam o mesmo que a porta: 2 Ticks, ou 1 ao fechar depressa, com barulho. O gesto simples,
/// o da tela antiga, começa a mesma ação.
#[test]
fn the_window_costs_what_the_door_costs() {
    let at = |wall| {
        if wall == OPEN {
            p(450, 450)
        } else {
            p(450, 650)
        }
    };
    let none = (Vec::new(), Vec::new());
    for (wall, what, action, state) in [
        (SHUT, DoorUse::Open, DoorAction::Open, DoorState::Open),
        (OPEN, DoorUse::Close, DoorAction::Close, DoorState::Closed),
    ] {
        let body = piece(at(wall).x(), at(wall).y(), Owner::Master);
        for ask in [gesture(1, wall, action), using(1, wall, what, &[])] {
            let mut s = Scene::new(plain(), &[(1, body)]);
            s.act(&ask);
            assert_eq!(s.w.board.clock().guard(1), Some(-2));
            assert_eq!(turned(&mut s), none);
            assert_eq!(s.w.board.clock().guard(1), Some(-4));
            assert_eq!(turned(&mut s), (vec![(wall, state)], Vec::new()));
            assert!(s.free(1));
        }
    }
    let mut s = Scene::new(plain(), &[(1, piece(450, 450, Owner::Master))]);
    s.act(&using(1, OPEN, DoorUse::Slam, &[]));
    assert_eq!(
        turned(&mut s),
        (vec![(OPEN, DoorState::Closed)], vec![(OPEN, 1)])
    );
    assert!(s.free(1));
}

/// O que não gasta Ticks: a peça fora da luta, e o Mestre pelo controle dele. A que só o Mestre abre recusa a peça de jogador,
/// e o gesto simples de longe recusa, como na porta.
#[test]
fn who_pays_nothing_and_who_may_not() {
    let bodies = [(1, piece(450, 650, ME)), (2, piece(450, 450, ME))];
    let mut calm = Scene::calm(plain(), &bodies);
    calm.act(&gesture(1, SHUT, DoorAction::Open));
    let open = |s: &Scene, wall| s.w.board.doors().get(wall).map(|d| d.state);
    assert_eq!(open(&calm, SHUT), Some(DoorState::Open));
    let mut s = Scene::new(plain(), &bodies);
    s.shut(OPEN);
    assert_eq!(open(&s, OPEN), Some(DoorState::Closed));
    assert!(s.free(1) && s.free(2));
    let s = Scene::new(plain(), &bodies);
    let close = gesture(2, OPEN, DoorAction::Close);
    for ask in [close, using(2, OPEN, DoorUse::Close, &[])] {
        assert_eq!(
            s.code(Role::Player(7), &ask).as_deref(),
            Some("porta_so_o_mestre_abre")
        );
    }
    let far = gesture(2, SHUT, DoorAction::Open);
    assert_eq!(
        s.code(Role::Player(7), &far).as_deref(),
        Some("nao_alcanca")
    );
}

/// Quem fecha e quem passa no mesmo Tick da Ação: a passagem vale, e a janela se fecha atrás dela. Quem fecha depressa um Tick
/// antes a impede.
#[test]
fn closing_against_who_passes() {
    let bodies = [
        (1, piece(450, 450, ME)),
        (2, piece(550, 540, Owner::Master)),
    ];
    let mut s = Scene::new(plain(), &bodies);
    s.pass(1);
    s.act(&using(2, OPEN, DoorUse::Close, &[]));
    s.tick();
    let more = s.act(&Intent::CloseTick);
    assert_eq!(told(&more).0, vec![(1, OPEN, Through::Passed)]);
    assert_eq!(
        s.w.board.doors().get(OPEN).map(|d| d.state),
        Some(DoorState::Closed)
    );
    assert!(s.at(1).x() > 500);
    let mut s = Scene::new(plain(), &bodies);
    s.pass(1);
    s.act(&using(2, OPEN, DoorUse::Slam, &[]));
    s.tick();
    assert_eq!(s.tick().0, vec![(1, OPEN, Through::Shut)]);
    assert!(s.at(1).x() < 500);
}

/// O combate gravado quando a janela mudava na hora também na luta se refaz igual: o evento `porta` de antes ainda vale, e não
/// mexe no tempo de ninguém. O hash é o do motor de antes da regra.
#[test]
fn the_old_log_is_replayed_the_same() {
    let bodies = [
        (1, piece(450, 650, ME)),
        (2, piece(550, 450, Owner::Master)),
    ];
    let mut s = Scene::new(plain(), &bodies);
    let mut old = |state, wall| {
        let kind = EventKind::Door {
            wall,
            state,
            revealed: false,
            told: None,
        };
        let seq = s.w.board.seq() + 1;
        let event = Event { v: 1, seq, kind };
        assert_eq!(apply(&mut s.w.board, &s.map, &event), Ok(()));
    };
    old(DoorState::Open, SHUT);
    old(DoorState::Closed, OPEN);
    old(DoorState::Closed, SHUT);
    assert!(s.free(1) && s.free(2));
    assert_eq!(hash_text(&s.w.board), "7f67495e4c8bcbd8");
}
