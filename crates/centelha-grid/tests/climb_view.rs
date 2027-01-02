//! A parede e o teto na vista do jogador (ADR 0024, item 7): o que ele vê do apoio, o que nunca vai, e a ordem por trechos dele. As provas
//! do segredo são de dois mundos, com igualdade exata do que chega ao grupo.

mod table;

use centelha_grid::Point;
use centelha_grid::board::batch::filter;
use centelha_grid::board::view::{Audience, LastSeen, Memory, SeenHold, View, project_with};
use centelha_grid::board::{
    Board, Climbing, Event, EventKind, Face, Hold, Intent, Owner, Piece, Refusal, Role, apply,
    foot, preview, validate, wire,
};
use centelha_grid::climb::Way;
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::door::DoorAction;
use centelha_grid::geometry::Dir;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use proptest::prelude::*;
use table::{bad, p, piece};

const ANA: Role = Role::Player(7);

/// Uma sala de teto 300: a parede de cima, `TOP`, a da direita, com uma porta no fim, e uma que separa o canto de baixo, à esquerda.
const MAP: &str = r#"{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1600, "altura": 1200, "regioes": [
    {"tipo": "piso", "pontos": [[0, 0], [1600, 0], [1600, 1200], [0, 1200]], "teto": 300}], "beiras": [], "muros": [TOP,
    {"de": [1400, 100], "ate": [1400, 700], "espessura": 20, "tapa": true},
    {"de": [1400, 700], "ate": [1400, 800], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos"},
    {"de": [0, 900], "ate": [600, 900], "espessura": 20, "tapa": true},
    {"de": [600, 900], "ate": [600, 1200], "espessura": 20, "tapa": true}]}"#;

/// O muro de cima inteiro, e em três pedaços com uma secreta no meio, cada um numa direção.
const WHOLE: &str = r#"{"de": [100, 100], "ate": [1400, 100], "espessura": 20, "tapa": true}"#;
const PARTS: &str = r#"{"de": [100, 100], "ate": [500, 100], "espessura": 20, "tapa": true},
    {"de": [640, 100], "ate": [500, 100], "espessura": 20, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre"},
    {"de": [1400, 100], "ate": [640, 100], "espessura": 20, "tapa": true}"#;

fn pace(cm: i32) -> Pace {
    Pace {
        movement_cm: cm,
        dash_cm: 2 * cm,
        run_cm: 3 * cm,
    }
}

fn small(x: i32, y: i32, owner: Owner) -> Piece {
    let mut b = piece(x, y, owner);
    (b.radius, b.height) = (25, 40);
    b.pace = pace(300);
    b
}

fn climbs(cm: i32) -> Option<Climbing> {
    Some(Climbing {
        pace: pace(cm),
        ceiling: true,
    })
}

/// Uma mesa, e o que o grupo recebeu dela.
struct World {
    m: Map,
    board: Board,
    view: View,
    told: Vec<String>,
}

impl World {
    fn new(top: &str) -> Self {
        let m = Map::from_json(&MAP.replace("TOP", top)).unwrap_or_else(|e| bad(&format!("{e}")));
        let board = Board::new(&m, Mode::Pgr);
        let view = project_with(&board, &m, Audience::Players, Memory::Floor);
        let told = vec![wire::view_to_json(&view).unwrap_or_default()];
        Self {
            m,
            board,
            view,
            told,
        }
    }

    /// O mapa dos jogadores, e o muro dele com estas pontas.
    fn players(&self) -> Map {
        self.board.doors().players_map(&self.m).0
    }

    fn events(&mut self, events: &[Event]) {
        for e in events {
            apply(&mut self.board, &self.m, e).unwrap_or_else(|why| bad(&format!("{why} {e:?}")));
        }
        let (lot, view) = filter(
            Some(&self.view),
            &self.board,
            &self.m,
            Audience::Players,
            events,
        );
        let text = lot.map(|b| {
            let text = wire::batch_to_json(&b).unwrap_or_else(|e| bad(&format!("{e}")));
            assert_eq!(wire::batch_from_json(&text).as_ref(), Ok(&b), "{text}");
            text
        });
        self.told.extend(text);
        let text = wire::view_to_json(&view).unwrap_or_else(|e| bad(&format!("{e}")));
        assert_eq!(wire::view_from_json(&text).as_ref(), Ok(&view), "{text}");
        self.told.push(text);
        self.told.push(wire::view_hash_text(&view));
        self.view = view;
    }

    fn event(&mut self, kind: EventKind) {
        let (v, seq) = (kind.version(), self.board.seq() + 1);
        self.events(&[Event { v, seq, kind }]);
    }

    fn act(&mut self, role: Role, intent: &Intent) -> Result<(), Refusal> {
        let answer = validate(&self.board, &self.m, role, intent);
        if role != Role::Master {
            // a resposta também é do jogador
            self.told.push(format!("{:?}", answer.as_ref().err()));
            let text = wire::intent_to_json(intent).unwrap_or_default();
            assert_eq!(wire::intent_from_json(&text).as_ref(), Ok(intent), "{text}");
            let here = preview::preview(&self.view, &self.players(), role, intent);
            self.told.push(format!("{here:?}"));
            assert_eq!(here.err(), answer.as_ref().err().cloned(), "{text}");
        }
        self.events(&answer?);
        Ok(())
    }

    fn put(&mut self, id: u32, body: Piece, climbing: Option<Climbing>) {
        let it = match climbing {
            Some(climbing) => Intent::PlaceClimber {
                piece: id,
                body,
                climbing,
                hp: None,
                hidden: false,
            },
            None => Intent::Place { piece: id, body },
        };
        let text = wire::intent_to_json(&it).unwrap_or_default();
        assert_eq!(wire::intent_from_json(&text).as_ref(), Ok(&it), "{text}");
        assert_eq!(self.act(Role::Master, &it), Ok(()));
        let rolls = vec![(id, 12, 0)];
        assert_eq!(
            self.act(Role::Master, &Intent::Initiative { rolls }),
            Ok(())
        );
    }

    /// O apoio à mão do Mestre, no `pos` que bate com ele.
    fn hang(&mut self, piece: u32, to: Point, hold: Option<Hold>) {
        self.event(EventKind::Repositioned { piece, to, hold });
    }

    fn order(&mut self, role: Role, piece: u32, route: Vec<Way>) -> Result<(), Refusal> {
        let order = Order::Climb { route, speed: 300 };
        self.act(role, &Intent::Order { piece, order })
    }

    fn close(&mut self) {
        assert_eq!(self.act(Role::Master, &Intent::CloseTick), Ok(()));
    }

    fn seen(&self, id: u32) -> Option<&centelha_grid::board::view::SeenPiece> {
        self.view.pieces.iter().find(|q| q.piece == id)
    }

    /// O apoio no muro do Mestre `wall`, e o lugar dele.
    fn on(&self, wall: usize, face: Face, along: i32, z: i32) -> (Point, Option<Hold>) {
        let at = foot(&self.m.walls()[wall], face, along, 25).unwrap_or_else(|| bad("pé"));
        let facing = Dir::new(1, 2).unwrap_or_else(|_| bad("direção"));
        let hold = Hold::Wall {
            wall,
            face,
            along,
            z,
            facing,
        };
        (at, Some(hold))
    }
}

fn up_the_top(points: &[(i32, i32)]) -> Way {
    Way::Wall {
        wall: 0,
        face: Face::Right,
        points: points.to_vec(),
    }
}

/// O grupo vê o apoio da peça do Mestre, com as pontas do muro dele, e nunca o número do muro, o passo nem a permissão de teto. Da própria
/// peça o dono vê como ela escala. A marca guarda o apoio, e a vista com ele se lê de volta.
#[test]
fn what_the_players_see() {
    let mut w = World::new(PARTS);
    w.put(1, small(700, 400, Owner::Player(7)), climbs(200));
    w.put(3, small(900, 400, Owner::Master), climbs(170));
    assert!(
        w.seen(3)
            .is_some_and(|q| q.hold.is_none() && q.own.is_none())
    );
    // a secreta vai de 640 a 500: a direção dela é a contrária da do muro que o grupo vê
    let (at, hold) = w.on(1, Face::Left, 40, 200);
    w.hang(3, at, hold);
    let ends = (p(100, 100), p(1400, 100));
    let look = Dir::new(-1, 2).ok();
    let on = look.map(|look| SeenHold::Wall { ends, z: 200, look });
    assert_eq!(w.seen(3).map(|q| q.hold), Some(on));
    w.hang(1, p(700, 400), Some(Hold::Ceiling { z: 300 }));
    let own = w
        .seen(1)
        .map(|q| (q.hold, q.own.as_ref().and_then(|o| o.climbing)));
    assert_eq!(own, Some((Some(SeenHold::Ceiling { z: 300 }), climbs(200))));
    for text in &w.told {
        assert!(!text.contains("170,") || !text.contains("\"escalada\":{\"batalha\":170"));
        assert!(
            !text.contains("\"apoio\":{") && !text.contains("\"apoios\""),
            "{text}"
        );
    }
    // some atrás da parede do canto, e a marca diz onde estava
    w.hang(3, p(300, 1050), None);
    let mark = LastSeen {
        piece: 3,
        pos: at,
        tick: 1,
        hold: on,
    };
    assert_eq!(w.view.marks, [mark]);
    let text = wire::view_to_json(&w.view).unwrap_or_default();
    let told = r#""marcas":[{"peca":3,"pos":[600,135],"tick":1,"no_alto":{"em":"parede","pontas":[[100,100],[1400,100]],"z":200,"direcao":[-1,2]}}]"#;
    assert!(text.contains(told), "{text}");
    for (from, to) in [
        ("\"z\":200", "\"z\":null"),
        ("\"z\":200", "\"z\":200,\"muro\":1"),
        ("[[100,100],[1400,100]]", "[[100,100],[100,100]]"),
        ("[[100,100],[1400,100]]", "[[100,100]]"),
        ("\"em\":\"parede\"", "\"em\":\"ar\""),
    ] {
        assert!(
            wire::view_from_json(&text.replace(from, to)).is_err(),
            "{from} {to}"
        );
    }
}

/// O jogador dá a ordem por trechos à peça dele, nos números do mapa dele, e a vê de volta como a deu, até acabar.
#[test]
fn the_player_gives_the_order() {
    let mut w = World::new(PARTS);
    w.put(1, small(400, 300, Owner::Player(7)), climbs(200));
    let route = vec![
        Way::Floor(vec![p(400, 135)]),
        up_the_top(&[(300, 120), (900, 120), (900, 200)]),
    ];
    assert_eq!(w.order(ANA, 1, route.clone()), Ok(()));
    let shown = |w: &World| {
        let order = w.seen(1)?.own.as_ref()?.order.clone()?;
        match order {
            Order::Climb { route, .. } => Some(route),
            _ => Some(Vec::new()),
        }
    };
    assert_eq!(shown(&w), Some(route.clone()));
    let mut left = Vec::new();
    for _ in 0..30 {
        w.close();
        left.push(shown(&w));
    }
    // só perde pontos do começo
    for list in left.iter().flatten() {
        let whole: Vec<(i32, i32)> = vec![(300, 120), (900, 120), (900, 200)];
        let Some(Way::Wall { points, .. }) = list.last() else {
            bad("sem a parede")
        };
        assert!(whole.ends_with(points), "{list:?}");
    }
    assert_eq!(left.last(), Some(&None));
    assert_eq!(w.seen(1).map(|q| q.pos), Some(p(1000, 135)));
    // a do Mestre, o grupo não vê
    w.put(3, small(900, 400, Owner::Master), climbs(170));
    let up = vec![Way::Ceiling(vec![p(900, 400)])];
    assert!(w.order(Role::Master, 3, up).is_ok());
    assert!(w.seen(3).is_some_and(|q| q.own.is_none()));
}

/// A recusa da ordem do jogador usa só o que ele vê.
#[test]
fn the_player_is_refused_by_what_he_sees() {
    let mut w = World::new(PARTS);
    w.put(1, small(400, 300, Owner::Player(7)), climbs(200));
    let low = Climbing {
        ceiling: false,
        ..climbs(200).unwrap_or_else(|| bad("passo"))
    };
    w.put(2, small(700, 300, Owner::Player(7)), Some(low));
    w.put(4, small(1000, 300, Owner::Player(7)), None);
    w.put(5, small(1000, 500, Owner::Player(8)), climbs(200));
    let wall = |wall| {
        vec![Way::Wall {
            wall,
            face: Face::Right,
            points: vec![(10, 20)],
        }]
    };
    // no mapa dele: 0 o de cima, 1 o da direita, 2 a porta
    for (id, route, ok) in [
        (1, wall(1), true),
        (1, wall(2), false),
        (1, wall(5), false),
        (2, wall(0), true),
        (2, vec![Way::Ceiling(vec![p(700, 300)])], false),
        (4, wall(0), false),
    ] {
        let answer = w.order(ANA, id, route);
        assert_eq!(
            answer,
            if ok { Ok(()) } else { Err(Refusal::BadOrder) },
            "{id}"
        );
    }
    assert_eq!(w.order(ANA, 5, wall(0)), Err(Refusal::NotYours));
    // a secreta aberta que ele não conhece é muro: a ordem passa, e quem para a peça é o Tick. Ninguém a viu se abrir
    let mut w = World::new(PARTS);
    let open = Intent::Door {
        piece: None,
        wall: 1,
        action: DoorAction::Open,
    };
    assert_eq!(w.act(Role::Master, &open), Ok(()));
    w.put(1, small(400, 300, Owner::Player(7)), climbs(200));
    assert_eq!(w.view.doors.len(), 1);
    let over = vec![
        Way::Floor(vec![p(400, 135)]),
        up_the_top(&[(300, 30), (900, 30)]),
    ];
    assert_eq!(w.order(ANA, 1, over), Ok(()));
    for _ in 0..12 {
        w.close();
    }
    let at = w.seen(1).map(|q| q.pos);
    assert!(
        at.is_some_and(|q| q.y() == 135 && (460..=500).contains(&q.x())),
        "{at:?}"
    );
    assert!(
        w.told
            .iter()
            .all(|t| !t.contains("porta_") && !t.contains("[500,100]"))
    );
}

/// Uma escondida no teto é como nenhuma: no que o grupo recebe, e nas respostas ao jogador. E tanto faz se ela está no teto ou no chão,
/// com o grupo a vê-la ou não.
#[test]
fn the_hidden_on_the_ceiling_is_nobody() {
    let run = |who: Option<bool>, hide: bool| {
        let mut w = World::new(WHOLE);
        // com a peça que aparece nos dois mundos vão os mesmos números de evento, que o grupo não recebe
        w.put(1, small(400, 300, Owner::Player(7)), climbs(200));
        if let Some(high) = who {
            let at = if hide { p(800, 600) } else { p(300, 1050) };
            let it = Intent::PlaceClimber {
                piece: 3,
                body: small(at.x(), at.y(), Owner::Master),
                climbing: climbs(170).unwrap_or_else(|| bad("passo")),
                hp: None,
                hidden: hide,
            };
            assert_eq!(w.act(Role::Master, &it), Ok(()));
            w.hang(3, at, high.then_some(Hold::Ceiling { z: 300 }));
            if high {
                let rolls = vec![(3, 12, 0)];
                assert_eq!(w.act(Role::Master, &Intent::Initiative { rolls }), Ok(()));
                let walk = vec![Way::Ceiling(vec![p(at.x() + 60, at.y())])];
                assert_eq!(w.order(Role::Master, 3, walk), Ok(()));
            }
        }
        let route = vec![
            Way::Floor(vec![p(600, 500)]),
            Way::Ceiling(vec![p(600, 700)]),
        ];
        // sem parede ligando os dois, a ordem não leva ao teto
        assert_eq!(w.order(ANA, 1, route), Ok(()));
        for _ in 0..4 {
            w.close();
        }
        w.told.retain(|t| !t.is_empty());
        w.told.dedup();
        // quem entra e quem anda sem o grupo ver repete a vista de antes
        let mut seen: Vec<String> = Vec::new();
        for t in w.told {
            if !seen.contains(&t) {
                seen.push(t);
            }
        }
        seen
    };
    let nobody = run(None, true);
    assert!(nobody.len() > 6);
    assert_eq!(run(Some(true), true), nobody);
    assert_eq!(run(Some(false), true), nobody);
    assert_eq!(run(Some(true), false), nobody);
    assert_eq!(run(Some(false), false), nobody);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// A secreta que o grupo não conhece é muro comum, também com uma peça do jogador e uma do Mestre a subir nela: o que o grupo recebe é
    /// igual, byte a byte, nos dois mapas.
    #[test]
    fn the_secret_door_is_a_plain_wall(
        (from, z) in (50..1250_i32, 0..150_i32),
        legs in prop::collection::vec((0..3_u8, 30..1270_i32, 10..290_i32), 1..6),
        stops in prop::collection::vec(any::<prop::sample::Index>(), 0..3),
        (theirs, top) in (30..1270_i32, 30..280_i32), ticks in 1..9_usize,
    ) {
        let run = |map: &str| -> Result<Vec<String>, TestCaseError> {
            let mut w = World::new(map);
            w.put(1, small(700, 400, Owner::Player(7)), climbs(200));
            w.put(3, small(1000, 700, Owner::Master), climbs(170));
            // o Mestre fala nos muros dele: o mesmo lugar da parede
            let (wall, face, along) = match (map == PARTS, theirs) {
                (false, s) => (0, Face::Right, s),
                (true, s) if s <= 400 => (0, Face::Right, s),
                (true, s) if s <= 540 => (1, Face::Left, 540 - s),
                (true, s) => (2, Face::Left, 1300 - s),
            };
            let (at, Some(Hold::Wall { wall, face, along, z: high, .. })) = w.on(wall, face, along, top) else {
                bad("apoio")
            };
            let facing = Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
            w.hang(3, at, Some(Hold::Wall { wall, face, along, z: high, facing }));
            let mut points = vec![(from, z)];
            for (side, s, up) in &legs {
                let (x, y) = points.last().copied().unwrap_or_default();
                // às vezes para bem na emenda
                let s = if s % 5 == 0 { 400 } else { *s };
                points.push([(s, y), (x, *up), (s, *up)][usize::from(*side)]);
            }
            let route = vec![Way::Floor(vec![p(100 + from, 135)]), up_the_top(&points)];
            prop_assert_eq!(w.order(ANA, 1, route), Ok(()));
            for k in 0..ticks {
                w.close();
                // e dá outra ordem, de onde parou
                if let Some(i) = stops.get(k) {
                    let (s, up) = points[i.index(points.len())];
                    let on = w.seen(1).is_some_and(|q| q.hold.is_some());
                    if on {
                        let here = w.seen(1).map_or(0, |q| q.pos.x() - 100);
                        let z = match w.seen(1).and_then(|q| q.hold) {
                            Some(SeenHold::Wall { z, .. }) => z,
                            _ => up,
                        };
                        prop_assert_eq!(w.order(ANA, 1, vec![up_the_top(&[(here, z), (s, z), (s, up)])]), Ok(()));
                    }
                }
            }
            Ok(w.told)
        };
        let (plain, secret) = (run(WHOLE)?, run(PARTS)?);
        prop_assert_eq!(plain.len(), secret.len());
        for (a, b) in plain.iter().zip(&secret) {
            prop_assert_eq!(a, b);
        }
    }
}
