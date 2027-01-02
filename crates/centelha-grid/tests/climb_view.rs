//! A parede e o teto na vista do jogador (ADR 0024, item 7): o que ele vê do apoio, o que nunca vai, e a ordem por trechos dele. As provas
//! do segredo são de dois mundos, com igualdade exata do que chega ao grupo.

mod table;

use centelha_grid::Point;
use centelha_grid::board::batch::filter;
use centelha_grid::board::view::{Audience, LastSeen, Memory, SeenHold, View, project_with};
use centelha_grid::board::{
    Board, Climbing, Event, EventKind, Face, Hold, Intent, Owner, Piece, Refusal, Role, apply,
    foot_on, preview, validate, wire,
};
use centelha_grid::climb::Way;
use centelha_grid::clock::{Mode, Pace};
use centelha_grid::door::DoorAction;
use centelha_grid::geometry::Dir;
use centelha_grid::map::Map;
use centelha_grid::path::check_path;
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
        Self::of(&MAP.replace("TOP", top))
    }

    fn of(map: &str) -> Self {
        Self::on(Map::from_json(map).unwrap_or_else(|e| bad(&format!("{e}"))))
    }

    fn on(m: Map) -> Self {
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
        let events = answer?;
        for e in &events {
            let text = wire::event_to_json(e).unwrap_or_default();
            assert_eq!(wire::event_from_json(&text).as_ref(), Ok(e), "{text}");
        }
        self.events(&events);
        // o que se guardou se lê de volta
        let bytes = self.board.encode().unwrap_or_default();
        assert_eq!(Board::decode(&bytes).as_ref(), Ok(&self.board));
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
    fn spot(&self, wall: usize, face: Face, along: i32, z: i32) -> (Point, Option<Hold>) {
        let at = foot_on(&self.m, wall, face, along, 25).unwrap_or_else(|| bad("pé"));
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

/// Um lugar na parede: quase sempre nela, e às vezes muito além.
fn place() -> impl Strategy<Value = i32> {
    let edge = prop::sample::select(vec![131_068, 131_069, 131_000, 130_700, i32::MAX]);
    let far = (edge, any::<bool>()).prop_map(|(s, minus)| if minus { -s } else { s });
    prop_oneof![12 => 0..400_i32, 2 => -100..900_i32, 1 => far, 1 => Just(i32::MIN)]
}

fn bits(many: std::ops::Range<usize>) -> impl Strategy<Value = Vec<Bit>> {
    let low = prop::bool::weighted(0.3);
    let one = (
        1..=1000_i32,
        any::<bool>(),
        prop::bool::weighted(0.2),
        low,
        any::<bool>(),
    );
    let one = one.prop_map(|(cut, secret, shown, low, turned)| Bit {
        cut,
        secret,
        shown,
        low,
        turned,
    });
    // sem nenhum muro comum, não há parede em que começar
    prop::collection::vec(one, many).prop_map(|mut bits| {
        bits[0].shown = false;
        bits
    })
}

/// Uma altura, às vezes impossível.
fn height() -> impl Strategy<Value = i32> {
    let edge = prop::sample::select(vec![32_767, 32_768, -32_767, -32_768, i32::MAX, i32::MIN]);
    prop_oneof![12 => 10..290_i32, 1 => edge]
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
    let (at, hold) = w.spot(1, Face::Left, 40, 200);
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

/// A sala de uma parede só, de `at[0]` a `at[3]`, com a secreta de `at[1]` a `at[2]`; `turned` diz quais dos três pedaços vão ao contrário. O
/// primeiro mapa tem a parede inteira, na direção do primeiro pedaço, que é a que o grupo vê. `rest` são os outros muros.
fn rooms(at: [Point; 4], turned: [bool; 3], rest: &str) -> [String; 2] {
    let line = |(a, b): (Point, Point), turn: bool, more: &str| {
        let (a, b) = if turn { (b, a) } else { (a, b) };
        format!(
            r#"{{"de": [{}, {}], "ate": [{}, {}], "espessura": 20, {more}}}"#,
            a.x(),
            a.y(),
            b.x(),
            b.y()
        )
    };
    let plain = r#""tapa": true"#;
    let secret = r#""tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre""#;
    let parts = [
        line((at[0], at[1]), turned[0], plain),
        line((at[1], at[2]), turned[1], secret),
        line((at[2], at[3]), turned[2], plain),
    ];
    [line((at[0], at[3]), turned[0], plain), parts.join(",")].map(|walls| {
        format!(
            r#"{{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1600, "altura": 1200, "regioes": [
            {{"tipo": "piso", "pontos": [[0, 0], [1600, 0], [1600, 1200], [0, 1200]], "teto": 300}}], "beiras": [], "muros": [{walls}{rest}]}}"#
        )
    })
}

/// O muro do mapa em que fica o lugar `s` da parede que o grupo vê, com a face e o lugar nele. A parede é a dos pedaços 0 a 2, ou a do 0.
fn part_of(m: &Map, (face, s): (Face, i32), whole: &Map) -> Option<(usize, Face, i32)> {
    let order = |p: Point| (p.x(), p.y());
    let far = |p: Point, q: Point| {
        let d = |a: i32, b: i32| i64::from(a - b).pow(2);
        (d(p.x(), q.x()) + d(p.y(), q.y())).unsigned_abs().isqrt()
    };
    let far = |p, q| i32::try_from(far(p, q)).unwrap_or(0);
    let w = whole.walls()[0];
    let turned = order(w.a()) > order(w.b());
    let (from, flip) = if turned {
        (w.b(), true)
    } else {
        (w.a(), false)
    };
    let s = if flip { far(from, w.a()) - s } else { s };
    let parts = if m.walls().len() == whole.walls().len() {
        1
    } else {
        3
    };
    m.walls()[..parts].iter().enumerate().find_map(|(i, w)| {
        let (a, b) = (far(from, w.a()), far(from, w.b()));
        let along = if a <= b { s - a } else { a - s };
        let same = (a <= b) != flip;
        let other = if face == Face::Left {
            Face::Right
        } else {
            Face::Left
        };
        (a.min(b)..=a.max(b))
            .contains(&s)
            .then_some((i, if same { face } else { other }, along))
    })
}

/// O que o grupo mandou e recebeu em cada um dos dois mapas é igual, byte a byte.
fn same_told(maps: &[String; 2], run: impl Fn(&mut World, &Map)) -> Result<(), String> {
    let whole = Map::from_json(&maps[0]).unwrap_or_else(|e| bad(&format!("{e}")));
    let [plain, secret] = [0, 1].map(|i| {
        let mut w = World::of(&maps[i]);
        run(&mut w, &whole);
        w.told
    });
    let first = plain.iter().zip(&secret).find(|(a, b)| a != b);
    match first {
        Some((a, b)) => Err(format!("{a}\n\n{b}")),
        None => (plain.len() == secret.len())
            .then_some(())
            .ok_or_else(|| "o tamanho".into()),
    }
}

/// Um pedaço de uma parede: até que ponto dela vai, se é uma secreta (e se já se revelou), se é baixo, e se vai ao contrário.
#[derive(Debug, Clone, Copy)]
struct Bit {
    cut: i32,
    secret: bool,
    shown: bool,
    low: bool,
    turned: bool,
}

/// Uma parede de `n` passos `(dx, dy)` nos pedaços `bits`, com um muro atravessado na emenda ou na ponta `cross.0`, de um lado ou do outro. Devolve o mapa e os números das que se revelam.
fn wall_of((dx, dy): (i32, i32), n: i32, bits: &[Bit], cross: (usize, bool)) -> (Map, Vec<usize>) {
    let at = |k: i32| (600 + k * dx, if dy < 0 { 850 } else { 250 } + k * dy);
    // de um corte ao outro: os que caem no mesmo ponto são um só
    let mut bits = bits.to_vec();
    bits.iter_mut().for_each(|b| b.cut = b.cut * n / 1000);
    bits.sort_by_key(|b| b.cut);
    bits.dedup_by_key(|b| b.cut);
    bits.retain(|b| b.cut > 0);
    bits.last_mut().into_iter().for_each(|b| b.cut = n);
    let (mut walls, mut shown, mut from) = (Vec::new(), Vec::new(), 0);
    for (i, b) in bits.iter().enumerate() {
        let (mut a, mut z) = (at(from), at(b.cut));
        if b.turned {
            (a, z) = (z, a);
        }
        let kind = if b.secret {
            r#""tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "mestre""#
                .to_owned()
        } else {
            r#""tapa": true"#.to_owned()
        };
        // a secreta baixa é a do muro baixo
        let top = if b.low { r#", "topo": 150"# } else { "" };
        walls.push(format!(
            r#"{{"de": [{}, {}], "ate": [{}, {}], "espessura": 20, {kind}{top}}}"#,
            a.0, a.1, z.0, z.1
        ));
        if b.secret && b.shown {
            shown.push(i);
        }
        from = b.cut;
    }
    let k = cross.0 % (bits.len() + 1);
    let (x, y) = at(if k == 0 { 0 } else { bits[k - 1].cut });
    let m = 150 / dx.abs().max(dy.abs()) * if cross.1 { 1 } else { -1 };
    walls.push(format!(
        r#"{{"de": [{x}, {y}], "ate": [{}, {}], "espessura": 20, "tapa": true}}"#,
        x - m * dy,
        y + m * dx
    ));
    let text = format!(
        r#"{{"version": 7, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1600, "altura": 1200, "regioes": [
        {{"tipo": "piso", "pontos": [[0, 0], [1600, 0], [1600, 1200], [0, 1200]], "teto": 300}}], "beiras": [], "muros": [{}]}}"#,
        walls.join(",")
    );
    let m = Map::from_json(&text).unwrap_or_else(|e| bad(&format!("{e} {text}")));
    (m, shown)
}

fn long(w: &centelha_grid::path::Wall) -> i32 {
    let d = |a: i32, b: i32| i64::from(a - b).pow(2);
    let far = d(w.a().x(), w.b().x()) + d(w.a().y(), w.b().y());
    i32::try_from(far.unsigned_abs().isqrt()).unwrap_or(0)
}

/// O lugar do mapa `m` que é o `(wall, face, along)` do mapa `seen`, o do grupo, num dos muros `from`, que aquele cobre.
fn same_place(
    (m, from): (&Map, &[usize]),
    seen: &Map,
    (wall, face, along): (usize, Face, i32),
) -> Option<(usize, Face, i32)> {
    let to = foot_on(seen, wall, face, along, 25)?;
    from.iter().find_map(|&i| {
        [Face::Left, Face::Right].into_iter().find_map(|f| {
            // as pontas arredondam na parede inteira: o pedaço pode ter 1 cm a mais
            let mut places = -1..=long(&m.walls()[i]) + 1;
            let s = places.find(|&s| foot_on(m, i, f, s, 25) == Some(to));
            s.map(|s| (i, f, s))
        })
    })
}

/// Uma ordem pelas paredes do mapa `seen`, a partir de `(wall, face, s)`: pela mesma face, também além das pontas dela, por cima do muro, a outro muro,
/// ao chão e ao teto.
fn stroll(
    seen: &Map,
    (mut wall, mut face, mut s): (usize, Face, i32),
    steps: &[(u8, prop::sample::Index, i32, i32, bool)],
) -> Vec<Way> {
    let mut route = vec![Way::Wall {
        wall,
        face,
        points: vec![(s, 20)],
    }];
    for &(kind, at, far, z, side) in steps {
        let len = long(&seen.walls()[wall]);
        let add =
            |route: &mut Vec<Way>, wall: usize, face: Face, q: (i32, i32)| match route.last_mut() {
                Some(Way::Wall {
                    wall: w,
                    face: f,
                    points,
                }) if (*w, *f) == (wall, face) => points.push(q),
                _ => route.push(Way::Wall {
                    wall,
                    face,
                    points: vec![q],
                }),
            };
        match kind {
            0..=3 => {
                s = far * (len + 120) / 1000 - 60;
                add(&mut route, wall, face, (s, z));
            }
            4 | 5 => {
                // por cima, no mesmo lugar
                add(&mut route, wall, face, (s, 150));
                face = if face == Face::Left {
                    Face::Right
                } else {
                    Face::Left
                };
                add(&mut route, wall, face, (s, 150));
            }
            6..=8 => {
                // ao outro muro, na quina: a ponta, ou onde a base encosta nos dois
                let ends = [0, 35, len - 35, len];
                add(&mut route, wall, face, (ends[far as usize % 4], z));
                wall = at.index(seen.walls().len());
                let len = long(&seen.walls()[wall]);
                s = [0, 35, len - 35, len][far as usize / 4 % 4];
                face = if side { Face::Left } else { Face::Right };
                add(&mut route, wall, face, (s, z));
            }
            _ => {
                let Some(q) = foot_on(seen, wall, face, s, 25) else {
                    continue;
                };
                let there = p(q.x() + far % 50, q.y());
                route.push(if side {
                    Way::Floor(vec![q, there, q])
                } else {
                    Way::Ceiling(vec![q, there, q])
                });
                add(&mut route, wall, face, (s, z));
            }
        }
    }
    route
}

/// A recusa não conta a secreta: o lugar além de tudo se confere pelo número que o jogador mandou.
#[test]
fn the_far_place_tells_nothing() {
    let maps = rooms(
        [p(100, 100), p(300, 100), p(400, 100), p(600, 100)],
        [false; 3],
        "",
    );
    for s in [131_068, 131_069, 131_268, i32::MAX] {
        for far in [s, -s] {
            let run = |w: &mut World, _: &Map| {
                w.put(1, small(450, 135, Owner::Player(7)), climbs(200));
                let answer = w.order(ANA, 1, vec![up_the_top(&[(350, 100), (far, 100)])]);
                assert_eq!(answer.is_ok(), s == 131_068, "{far}");
                w.close();
            };
            same_told(&maps, run).unwrap_or_else(|e| bad(&format!("{far}: {e}")));
        }
    }
}

/// A ordem que sobe de um lado da secreta e desce do outro aparece igual, com um muro baixo no meio que a linha do chão cruzaria; e também
/// a do Mestre, que se dá no muro dele e continua em outro.
#[test]
fn the_order_across_the_secret_is_shown() {
    let low = r#", {"de": [350, 110], "ate": [350, 400], "espessura": 10, "tapa": false, "base": 0, "topo": 60}"#;
    let maps = rooms(
        [p(100, 100), p(300, 100), p(400, 100), p(600, 100)],
        [false; 3],
        low,
    );
    for role in [ANA, Role::Master] {
        let run = |w: &mut World, _: &Map| {
            w.put(1, small(150, 300, Owner::Player(7)), climbs(200));
            let route = vec![
                Way::Floor(vec![p(150, 135)]),
                up_the_top(&[(50, 120), (450, 120)]),
                Way::Floor(vec![p(550, 135), p(550, 300)]),
            ];
            assert_eq!(w.order(role, 1, route.clone()), Ok(()));
            let order = w.seen(1).and_then(|q| q.own.as_ref()?.order.clone());
            assert_eq!(order, Some(Order::Climb { route, speed: 300 }));
            for _ in 0..12 {
                w.close();
            }
            assert_eq!(w.seen(1).map(|q| q.pos), Some(p(550, 300)));
        };
        same_told(&maps, run).unwrap_or_else(|e| bad(&e));
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 400, ..ProptestConfig::default() })]

    /// Nenhuma secreta que o grupo não conhece se nota, em paredes de muitos pedaços: duas seguidas, na ponta e na quina, com muro atravessado na
    /// emenda, com pedaços de outro topo, abertas ou fechadas, e com outras já reveladas. O outro mundo é o mapa do grupo. Com a secreta aberta, a ordem
    /// e a resposta são iguais; no Tick a peça para nela.
    #[test]
    fn no_secret_is_told_by_the_walls(
        (dx, dy) in prop::sample::select(vec![(1, 0), (0, 1), (1, 1), (1, -1), (2, 1), (1, 3), (5, 2), (7, 11), (13, -4)]),
        size in 300..600_i32, cross in (any::<usize>(), any::<bool>()), open in prop::bool::weighted(0.15),
        bits in prop_oneof![4 => bits(2..7), 1 => bits(30..90)],
        (start, face, s) in (any::<prop::sample::Index>(), any::<bool>(), 0..=1000_i32),
        steps in prop::collection::vec((0..11_u8, any::<prop::sample::Index>(), 0..=1000_i32, 10..140_i32, any::<bool>()), 1..7),
        theirs in prop::option::of((any::<prop::sample::Index>(), any::<bool>(), 0..=1000_i32, 30..140_i32)), ticks in 1..7_usize,
    ) {
        let n = size / i32::max(i32::abs(dx), i32::abs(dy));
        let (m, shown) = wall_of((dx, dy), n, &bits, cross);
        let side = |left: bool| if left { Face::Left } else { Face::Right };
        let run = |m: &Map, shown: &[usize]| -> (Vec<String>, Map, bool) {
            let mut w = World::on(m.clone());
            for &wall in shown {
                let action = DoorAction::Reveal;
                assert_eq!(w.act(Role::Master, &Intent::Door { piece: None, wall, action }), Ok(()));
            }
            // as que o grupo não conhece se abrem sem ele ver
            let hidden = m.openings().iter().filter(|o| open && o.secret()).map(|o| o.wall()).filter(|i| !shown.contains(i));
            for wall in hidden.collect::<Vec<_>>() {
                let action = DoorAction::Open;
                assert_eq!(w.act(Role::Master, &Intent::Door { piece: None, wall, action }), Ok(()));
            }
            let (seen, from_wall) = w.board.doors().players_map(m);
            w.told.clear();
            let plain: Vec<usize> = (0..seen.walls().len()).filter(|i| seen.openings().iter().all(|o| o.wall() != *i)).collect();
            let place = |(at, left, s): (prop::sample::Index, bool, i32)| {
                let wall = plain[at.index(plain.len())];
                (wall, side(left), s * long(&seen.walls()[wall]) / 1000)
            };
            let from = place((start, face, s));
            let Some(at) = foot_on(&seen, from.0, from.1, from.2, 25) else { return (w.told, seen, false) };
            if check_path(25, &[at, at], seen.walls(), &[], &[]).is_err() {
                return (w.told, seen, false); // embaixo do muro atravessado
            }
            w.put(1, small(at.x(), at.y(), Owner::Player(7)), climbs(200));
            if let Some((i, left, s, z)) = theirs {
                let there = place((i, left, s));
                let to = foot_on(&seen, there.0, there.1, there.2, 25).unwrap_or_else(|| bad("pé"));
                // na diagonal, dois lugares seguidos podem dar o mesmo pé, e o do Mestre não seria o mesmo nos dois mapas
                let twice = [-1, 1].iter().any(|d| foot_on(&seen, there.0, there.1, there.2 + d, 25) == Some(to));
                let (wall, face, along) = same_place((m, &from_wall[there.0]), &seen, there).unwrap_or_else(|| bad("lugar"));
                let facing = Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
                // aberta, não segura quem o Mestre põe
                let holds = !open || m.openings().iter().all(|o| o.wall() != wall);
                if (to.x() - at.x()).pow(2) + (to.y() - at.y()).pow(2) > 2500 && holds && !twice {
                    w.put(3, small(1500, 1100, Owner::Master), climbs(170));
                    w.hang(3, to, Some(Hold::Wall { wall, face, along, z, facing }));
                }
            }
            let _ = w.order(ANA, 1, stroll(&seen, from, &steps));
            let mut up = false;
            for _ in 0..if open { 0 } else { ticks } {
                w.close();
                up |= w.seen(1).is_some_and(|q| q.hold.is_some());
            }
            (w.told, seen, up)
        };
        let (told, seen, _) = run(&m, &shown);
        // com a secreta aberta, o Mestre pode não achar onde pôr a dele
        prop_assume!(!open || theirs.is_none());
        let (plain, same, _) = run(&seen, &[]);
        prop_assert_eq!(seen.walls(), same.walls());
        prop_assert_eq!(told, plain);
    }

    /// O mesmo com a parede em qualquer direção, os pedaços virados para qualquer lado, e os lugares e as alturas também nos extremos.
    #[test]
    fn the_secret_door_is_a_plain_wall_in_any_direction(
        (dx, dy) in prop::sample::select(vec![(1, 0), (0, 1), (1, 1), (1, -1), (2, 1), (1, 3), (5, 2), (7, 11), (13, -4), (40, 9), (101, 37)]),
        (long, cuts) in (400..700_i32, (20..80_i32, 5..40_i32)), turned in any::<[bool; 3]>(), right in any::<bool>(),
        from in 30..370_i32, legs in prop::collection::vec((place(), height()), 1..6),
        theirs in prop::option::of((30..370_i32, 30..270_i32)), ticks in 1..9_usize, again in (place(), height()),
    ) {
        let n = long / i32::max(i32::abs(dx), i32::abs(dy));
        let (k1, k2) = (n * cuts.0 / 100, (n * (cuts.0 + cuts.1) / 100).min(n - 1));
        prop_assume!(k1 > 0 && k2 > k1);
        let at = |k: i32| p(450 + k * dx, if dy < 0 { 850 } else { 250 } + k * dy);
        let maps = rooms([at(0), at(k1), at(k2), at(n)], turned, "");
        let face = if right { Face::Right } else { Face::Left };
        let way = |points: Vec<(i32, i32)>| Way::Wall { wall: 0, face, points };
        let run = |w: &mut World, whole: &Map| {
            let foot = foot_on(whole, 0, face, from, 25).unwrap_or_else(|| bad("pé"));
            w.put(1, small(foot.x(), foot.y(), Owner::Player(7)), climbs(200));
            if let Some((s, z)) = theirs {
                let (wall, face, along) = part_of(&w.m, (face, s), whole).unwrap_or_else(|| bad("lugar"));
                let at = foot_on(whole, 0, if right { Face::Right } else { Face::Left }, s, 25).unwrap_or_else(|| bad("pé"));
                let apart = (at.x() - foot.x()).pow(2) + (at.y() - foot.y()).pow(2);
                if apart > 2500 {
                    w.put(3, small(1500, 1100, Owner::Master), climbs(170));
                    let facing = Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
                    w.hang(3, at, Some(Hold::Wall { wall, face, along, z, facing }));
                }
            }
            let mut points = vec![(from, 20)];
            points.extend(legs.iter().copied());
            let _ = w.order(ANA, 1, vec![way(points)]);
            for k in 0..ticks {
                w.close();
                if k == 2 {
                    let _ = w.order(ANA, 1, vec![way(vec![again, (200, 100)])]);
                }
            }
        };
        prop_assert_eq!(same_told(&maps, run), Ok(()));
    }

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
            let (at, Some(Hold::Wall { wall, face, along, z: high, .. })) = w.spot(wall, face, along, top) else {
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
