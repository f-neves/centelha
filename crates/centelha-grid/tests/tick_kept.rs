//! O que o fechamento do Tick escreve no `seguem`: a ordem que fica, até onde do caminho ela já foi, a que acaba, a
//! marca do alvo que saiu da vista, a ordem de parar em qualquer fase, e os mesmos Ticks em dois mundos. A leitura e o
//! `apply` do campo estão no `tick_going.rs`.

use centelha_grid::board::batch::filter;
use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, View, project};
use centelha_grid::board::wire::hash_text;
use centelha_grid::board::{
    Board, Event, EventKind, Going, Intent, Owner, Piece, Refusal, Role, apply, replay, undo,
    validate,
};
use centelha_grid::clock::{Action, ActionKind, ClockRefusal, Mode, MoveRefusal, Pace};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::{Timing, TimingPhase};
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// Uma sala de 20 por 10 m, com uma parede de y 0 a 500 em x = 1000: por baixo dela se passa.
fn room() -> Map {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 2000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [2000, 0], [2000, 1000], [0, 1000]]}],
        "muros": [{"de": [1000, 0], "ate": [1000, 500], "espessura": 10, "tapa": true}], "beiras": []}"#;
    Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()))
}

const ME: Owner = Owner::Player(7);

fn body(x: i32, y: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, y),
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

fn along(points: &[(i32, i32)], speed: i32) -> Order {
    Order::GoAlong {
        path: points.iter().map(|&(x, y)| p(x, y)).collect(),
        speed,
        jump: false,
    }
}

fn go(x: i32, y: i32, speed: i32) -> Order {
    Order::GoTo {
        dest: p(x, y),
        speed,
        jump: false,
    }
}

fn same(piece: u32, passed: u32) -> Going {
    Going::Same { piece, passed }
}

/// A mesa, com o histórico desde o começo.
#[derive(Clone)]
struct Table {
    map: Map,
    base: Board,
    board: Board,
    log: Vec<Event>,
}

impl Table {
    /// As peças na luta, livres desde o Tick 1.
    fn new(pieces: &[(u32, Piece)]) -> Self {
        Self::with(Mode::Pgr, pieces, &[])
    }

    fn with(mode: Mode, pieces: &[(u32, Piece)], hidden: &[(u32, Piece)]) -> Self {
        Self::on(room(), mode, pieces, hidden)
    }

    fn on(map: Map, mode: Mode, pieces: &[(u32, Piece)], hidden: &[(u32, Piece)]) -> Self {
        let base = Board::new(&map, mode);
        let mut t = Self {
            board: base.clone(),
            base,
            map,
            log: Vec::new(),
        };
        for &(piece, body) in pieces {
            t.act(&Intent::Place { piece, body });
        }
        for &(piece, body) in hidden {
            t.act(&Intent::PlaceHidden { piece, body });
        }
        let ids = pieces.iter().chain(hidden).map(|&(id, _)| (id, 12, 0));
        t.act(&Intent::Initiative {
            rolls: ids.collect(),
        });
        t
    }

    fn act(&mut self, intent: &Intent) -> Vec<Event> {
        let events = validate(&self.board, &self.map, Role::Master, intent)
            .unwrap_or_else(|w| bad(&format!("{intent:?}: {w}")));
        for e in &events {
            apply(&mut self.board, &self.map, e).unwrap_or_else(|w| bad(&w.to_string()));
        }
        self.log.extend(events.iter().cloned());
        events
    }

    fn order(&mut self, piece: u32, order: Order) {
        self.act(&Intent::Order { piece, order });
    }

    /// Fecha o Tick, e dá o `seguem`.
    fn tick(&mut self) -> Vec<Going> {
        let events = self.act(&Intent::CloseTick);
        match events.into_iter().next().map(|e| e.kind) {
            Some(EventKind::TickClosed { more, .. }) => more.going,
            _ => bad("tick"),
        }
    }

    fn at(&self, id: u32) -> (i32, i32) {
        let q = self.board.pieces().get(id).map(|b| (b.pos.x(), b.pos.y()));
        q.unwrap_or_else(|| bad("peça"))
    }

    fn left(&self, id: u32) -> Option<Order> {
        self.board.orders().get(id).cloned()
    }

    fn view(&self, before: Option<&View>) -> View {
        project(&self.board, &self.map, Audience::Players, before)
    }
}

/// Um caminho em vários Ticks: a cada um, a ordem fica com o que falta, o passo é o que a pessoa escolheu, e ela acaba
/// quando a peça chega.
#[test]
fn the_path_goes_on_tick_after_tick() {
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    let route = [(200, 100), (400, 100), (400, 100), (400, 700)];
    t.order(1, along(&route, 900));
    // 2,50 m por Tick, a peça livre
    assert_eq!(t.tick(), [same(1, 1)]);
    assert_eq!(t.at(1), (350, 100));
    assert_eq!(t.left(1), Some(along(&route[1..], 900)));
    // 50 cm até a dobra, que está repetida no caminho, e 2 m para baixo
    assert_eq!(t.tick(), [same(1, 2)]);
    assert_eq!(t.at(1), (400, 300));
    assert_eq!(t.left(1), Some(along(&route[3..], 900)));
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (400, 550));
    // o instantâneo leva a ordem, e lido de volta anda igual
    let kept = t.board.encode().and_then(|b| Board::read(&b, &t.map));
    let mut other = t.clone();
    other.board = kept.unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(other.tick(), t.tick());
    assert_eq!(t.at(1), (400, 700));
    assert_eq!(t.left(1), None);
    assert_eq!(hash_text(&other.board), hash_text(&t.board));
}

/// Parada bem numa dobra, a dobra já passou, mesmo quando está repetida; e a que para onde o caminho cruza a si mesmo
/// segue do cruzamento mais adiante, se o passo do Tick chegava lá.
#[test]
fn at_a_corner_and_at_a_crossing() {
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    t.order(1, along(&[(350, 100), (350, 100), (350, 400)], 250));
    assert_eq!(t.tick(), [same(1, 2)]);
    assert_eq!(t.at(1), (350, 100));
    // uma volta de 2 m que cruza em (200, 200): o passo de 2,50 m passa pelo cruzamento duas vezes
    let ring = [(240, 200), (240, 240), (200, 240), (200, 100), (900, 100)];
    let mut t = Table::new(&[(1, body(150, 200, ME)), (2, body(252, 200, Owner::Master))]);
    t.order(1, along(&ring, 250));
    // a 2 a barra a 2 cm de encostar, em (200, 200)
    assert_eq!(t.tick(), [same(1, 3)]);
    assert_eq!(t.at(1), (200, 200));
}

/// O caminho que passa outra vez por onde ela parou, além do passo deste Tick, não pula para lá, nem quando o passo
/// escolhido é maior que o da fase. E o último ponto repetido acaba com a ordem.
#[test]
fn only_what_the_step_reaches_has_passed() {
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    let route = along(&[(600, 100), (100, 100)], 900);
    t.order(1, route.clone());
    // com 9 m ela voltaria por (350, 100), mas a peça livre anda 2,50 m
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (350, 100));
    assert_eq!(t.left(1), Some(route));
    let mut t = Table::new(&[(1, body(100, 100, ME))]);
    t.order(1, along(&[(200, 100), (200, 100)], 250));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (200, 100));
}

/// O salto acaba com a ordem, mesmo com caminho pela frente: ela está no chão de baixo, e a pessoa decide de novo.
#[test]
fn the_jump_ends_the_order() {
    let text = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 2000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [2000, 0], [2000, 1000], [0, 1000]]},
            {"tipo": "piso", "altura": 300, "pontos": [[0, 0], [400, 0], [400, 1000], [0, 1000]]}],
        "muros": [], "beiras": []}"#;
    let map = Map::from_json(text).unwrap_or_else(|e| bad(&e.to_string()));
    let mut t = Table::on(map, Mode::Pgr, &[(1, body(300, 500, ME))], &[]);
    t.order(
        1,
        Order::GoTo {
            dest: p(1500, 500),
            speed: 250,
            jump: true,
        },
    );
    let events = t.act(&Intent::CloseTick);
    let Some(EventKind::TickClosed { drops, more, .. }) = events.first().map(|e| &e.kind) else {
        return bad("tick");
    };
    assert_eq!(drops.iter().map(|d| d.0).collect::<Vec<_>>(), [1]);
    assert_eq!(more.going, []);
    assert!((401..1500).contains(&t.at(1).0), "{:?}", t.at(1));
    assert_eq!(t.left(1), None);
}

/// O caminho que vai e volta no mesmo Tick, até o ponto de partida: ela não saiu do lugar, mas andou, e segue dali. A
/// barrada no mesmo lugar, com um ponto do caminho já debaixo dela, acaba.
#[test]
fn there_and_back_is_not_standing_still() {
    let mut t = Table::new(&[(1, body(300, 300, ME))]);
    t.order(1, along(&[(400, 300), (100, 300)], 200));
    assert_eq!(t.tick(), [same(1, 1)]);
    assert_eq!(t.at(1), (300, 300));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (100, 300));
    let mut t = Table::new(&[(1, body(970, 200, ME))]);
    t.order(1, along(&[(970, 200), (1300, 200)], 200));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (970, 200));
}

/// O lugar do caminho é o mais perto de onde ela terminou, também quando o assentamento a pôs de lado.
#[test]
fn pushed_aside_it_goes_on_from_the_nearest_place() {
    // as duas chegam ao mesmo lugar no fim do Tick, e a de FAH menor cede
    let mut strong = body(600, 500, Owner::Master);
    strong.overhead_lift = 99;
    let mut t = Table::new(&[(1, body(100, 500, ME)), (2, strong)]);
    t.order(1, along(&[(340, 500), (340, 900)], 250));
    t.order(2, go(345, 500, 250));
    let going = t.tick();
    let at = t.at(1);
    assert_ne!(at, (340, 510), "alguém cedeu");
    // seja qual for o lugar, o que sobra termina no fim do caminho
    let Some(Order::GoAlong { path, .. }) = t.left(1) else {
        return bad("a ordem acabou");
    };
    assert_eq!(path.last(), Some(&p(340, 900)), "{going:?} {at:?}");
}

/// A que podia andar e não saiu do lugar para de tentar; a barrada tenta mais um Tick.
#[test]
fn barred_it_tries_once_more() {
    let mut t = Table::new(&[(1, body(800, 200, ME))]);
    t.order(1, go(1500, 200, 250));
    // para na parede: a borda encostada no eixo mais a metade da espessura
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (970, 200));
    assert_eq!(t.tick(), []);
    assert_eq!(t.at(1), (970, 200));
    assert_eq!(t.left(1), None);
}

/// Quem mira uma peça continua, também parada junto dela, e volta a andar quando ela se afasta.
#[test]
fn the_chase_goes_on() {
    for order in [
        Order::Follow {
            target: 2,
            speed: 250,
        },
        Order::Approach {
            target: 2,
            speed: 250,
            jump: false,
        },
    ] {
        let mut t = Table::new(&[(1, body(100, 700, ME)), (2, body(400, 700, Owner::Master))]);
        t.order(1, order.clone());
        for _ in 0..3 {
            assert_eq!(t.tick(), [same(1, 0)]);
        }
        let stood = t.at(1);
        assert_eq!(t.tick(), [same(1, 0)]);
        assert_eq!(t.at(1), stood);
        t.order(2, go(800, 700, 250));
        assert_eq!(t.tick(), [same(1, 0), same(2, 0)]);
        t.tick();
        assert!(t.at(1).0 > stood.0, "{:?}", t.at(1));
        assert_eq!(t.left(1), Some(order));
        // e acaba com o alvo
        t.act(&Intent::Remove { piece: 2 });
        assert!(!matches!(
            t.left(1),
            Some(Order::Follow { .. } | Order::Approach { .. })
        ));
    }
}

/// O alvo que sai da vista no Tick: a ordem da peça do jogador vira a ida até onde ele estava no começo do Tick. A do
/// Mestre, que vê tudo, continua. A que já parou na marca acabou.
#[test]
fn the_target_out_of_sight_leaves_the_mark() {
    let chase = Order::Follow {
        target: 2,
        speed: 250,
    };
    let start = |me: (i32, i32)| {
        let foe = body(960, 540, Owner::Master);
        let mut fast = foe;
        fast.pace.movement_cm = 900;
        let mut t = Table::new(&[
            (1, body(me.0, me.1, ME)),
            (2, fast),
            (3, body(500, 100, Owner::Master)),
        ]);
        t.order(1, chase.clone());
        t.order(3, chase.clone());
        // contorna a ponta da parede e some atrás dela
        t.order(2, along(&[(1040, 540), (1040, 200)], 900));
        t
    };
    let mut t = start((600, 200));
    let mark = Going::ToMark {
        piece: 1,
        mark: p(960, 540),
    };
    assert_eq!(t.tick(), [mark, same(3, 0)]);
    assert_eq!(t.left(1), Some(go(960, 540, 250)));
    assert_eq!(t.left(3), Some(chase.clone()));
    assert!(t.view(None).pieces.iter().all(|q| q.piece != 2));
    // a 1 vai até a marca e a ordem acaba ali
    for _ in 0..6 {
        t.act(&Intent::Order {
            piece: 3,
            order: along(&[], 0),
        });
        t.tick();
    }
    assert_eq!(t.at(1), (960, 540));
    assert_eq!(t.left(1), None);
    // a 2,50 m da marca, chega nela no mesmo Tick
    let mut t = start((710, 540));
    assert_eq!(t.tick(), [same(3, 0)]);
    assert_eq!(t.at(1), (960, 540));
    assert_eq!(t.left(1), None);
}

fn strike() -> Action {
    Action {
        timing: Timing::new(1, 1, 2).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    }
}

/// Quem não pode andar nesta fase guarda a ordem, e volta a andar quando pode.
#[test]
fn the_blow_and_the_recovery_keep_the_order() {
    let mut t = Table::new(&[(1, body(100, 700, ME))]);
    let route = along(&[(300, 700), (900, 700)], 100);
    t.order(1, route.clone());
    t.act(&Intent::Declare {
        piece: 1,
        action: strike(),
    });
    let phase = |t: &Table| t.board.clock().phase(1);
    assert_eq!(phase(&t), Some(TimingPhase::Windup));
    assert_eq!(t.tick(), [same(1, 0)]);
    assert_eq!(t.at(1), (200, 700));
    for want in [
        TimingPhase::Blow(0),
        TimingPhase::Recovery,
        TimingPhase::Recovery,
    ] {
        assert_eq!(phase(&t), Some(want));
        assert_eq!(t.tick(), [same(1, 0)]);
        assert_eq!(t.at(1), (200, 700));
        assert_eq!(t.left(1), Some(route.clone()));
    }
    assert_eq!(phase(&t), Some(TimingPhase::Idle));
    assert_eq!(t.tick(), [same(1, 1)]);
    assert_eq!(t.at(1), (300, 700));
}

/// Parar vale em qualquer fase, e só parar: a ordem de andar segue recusada no Golpe e na Recuperação. Só o dono para a
/// dele, o Mestre para qualquer uma, a prévia da página concorda, e parar não mexe no relógio nem no lugar.
#[test]
fn stopping_works_in_every_phase() {
    let mut t = Table::new(&[(1, body(100, 700, ME)), (2, body(100, 300, ME))]);
    t.order(1, along(&[(900, 700)], 100));
    t.act(&Intent::Declare {
        piece: 1,
        action: strike(),
    });
    let stop = |piece| Intent::Order {
        piece,
        order: along(&[], 100),
    };
    let phases = [
        (TimingPhase::Windup, None),
        (TimingPhase::Blow(0), Some(MoveRefusal::Blow)),
        (TimingPhase::Recovery, Some(MoveRefusal::Recovery)),
        (TimingPhase::Recovery, Some(MoveRefusal::Recovery)),
        (TimingPhase::Idle, None),
    ];
    for (phase, why) in phases {
        assert_eq!(t.board.clock().phase(1), Some(phase));
        let kinds = |role, intent: &Intent| {
            validate(&t.board, &t.map, role, intent)
                .map(|all| all.into_iter().map(|e| e.kind).collect::<Vec<_>>())
        };
        let players = t.board.doors().players_map(&t.map).0;
        let ahead = |role, intent: &Intent| preview(&t.view(None), &players, role, intent);
        let walk = Intent::Order {
            piece: 1,
            order: along(&[(900, 700)], 100),
        };
        assert_eq!(kinds(Role::Player(7), &walk).err(), why.map(Refusal::Move));
        assert_eq!(ahead(Role::Player(7), &walk), kinds(Role::Player(7), &walk));
        // com ordem ou sem ordem (a 2), a resposta é a mesma
        for piece in [1, 2] {
            let want = Ok(vec![EventKind::Ordered {
                piece,
                order: along(&[], 100),
            }]);
            assert_eq!(kinds(Role::Player(7), &stop(piece)), want);
            assert_eq!(kinds(Role::Master, &stop(piece)), want);
            assert_eq!(ahead(Role::Player(7), &stop(piece)), want);
            assert_eq!(kinds(Role::Player(8), &stop(piece)), Err(Refusal::NotYours));
        }
        // parada: o lugar, a fase e o relógio são os de quem nunca teve ordem, e a fase não tem o que recusar
        let mut halted = t.clone();
        let clock = halted.board.clock().clone();
        halted.act(&stop(1));
        assert_eq!(halted.board.clock(), &clock);
        let was = halted.at(1);
        let events = halted.act(&Intent::CloseTick);
        assert_eq!(halted.at(1), was);
        assert_eq!(halted.left(1), None);
        assert!(
            matches!(&events[..], [Event { kind: EventKind::TickClosed { refused, more, .. }, .. }]
                if refused.is_empty() && more.going.is_empty()),
            "{events:?}"
        );
        t.tick();
        assert_eq!(halted.board.clock(), t.board.clock());
    }
    // fora do relógio, a recusa é a de sempre
    t.act(&Intent::Place {
        piece: 9,
        body: body(1500, 700, ME),
    });
    let out = validate(&t.board, &t.map, Role::Master, &stop(9));
    assert_eq!(
        out.map(|_| ()),
        Err(Refusal::Clock(ClockRefusal::UnknownPiece))
    );
}

/// Desfazer cada Tick devolve a ordem de antes dele, e refazer o histórico dá o mesmo estado.
#[test]
fn undoing_goes_back_one_tick_at_a_time() {
    let mut t = Table::new(&[(1, body(100, 100, ME)), (2, body(900, 900, Owner::Master))]);
    t.order(1, along(&[(300, 100), (300, 400), (700, 400)], 250));
    t.order(
        2,
        Order::Follow {
            target: 1,
            speed: 200,
        },
    );
    let mut before = Vec::new();
    for _ in 0..4 {
        before.push((t.board.clone(), t.board.seq() + 1));
        t.tick();
        let again = replay(&t.base, &t.map, &t.log).unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(hash_text(&again), hash_text(&t.board));
    }
    let close = |b: &Board| {
        validate(b, &t.map, Role::Master, &Intent::CloseTick)
            .map(|all| all.into_iter().map(|e| e.kind).collect::<Vec<_>>())
    };
    let mut log = t.log.clone();
    while let Some((was, seq)) = before.pop() {
        let (events, back) = undo(&t.base, &t.map, Role::Master, &log, seq, None)
            .unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(back.orders(), was.orders());
        assert_eq!(back.pieces(), was.pieces());
        // fechado outra vez, o Tick é o mesmo
        assert_eq!(close(&back), close(&was));
        log.extend(events);
    }
}

/// O exemplo do plano: o passo da peça acaba junto de uma escondida. Com e sem ela, a peça para no mesmo ponto, e o que
/// o jogador recebe é igual, a ordem que sobra inclusive.
#[test]
fn the_step_that_ends_beside_the_hidden() {
    let send = |hidden: &[(u32, Piece)]| {
        let mut t = Table::with(Mode::Pgr, &[(1, body(100, 700, ME))], hidden);
        t.order(1, go(900, 700, 250));
        let view = t.view(None);
        let events = t.act(&Intent::CloseTick);
        let sent = filter(Some(&view), &t.board, &t.map, Audience::Players, &events);
        (t, sent)
    };
    let (alone, a) = send(&[]);
    let (barred, b) = send(&[(5, body(402, 700, Owner::Master))]);
    assert_eq!(alone.at(1), (350, 700));
    assert_eq!(a, b);
    assert_eq!(alone.left(1), Some(go(900, 700, 250)));
    // sem a ordem na vista, os dois mundos já eram iguais: é ela que se prova aqui
    assert!(
        a.1.pieces[0]
            .own
            .as_ref()
            .is_some_and(|o| o.order.is_some())
    );
    assert_eq!(barred.left(1), alone.left(1));
}

/// A vista sem as ordens: o que o grupo vê fora elas.
fn erase(v: &View) -> View {
    let mut v = v.clone();
    for q in &mut v.pieces {
        if let Some(own) = &mut q.own {
            own.order = None;
        }
    }
    v
}

fn spot() -> impl Strategy<Value = (i32, i32)> {
    // uma grade de 50 cm numa sala de 5 m: o caminho cruza, dobra e volta sobre si muitas vezes
    (1..10_i32, 1..10_i32).prop_map(|(x, y)| (x * 50, y * 50))
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 1500, max_global_rejects: 200_000, ..ProptestConfig::default() })]

    /// Dois mundos por até seis Ticks, o B com escondidas a mais, paradas ou andando: enquanto o resto da vista for
    /// igual, a ordem que sobra e o lote são iguais, byte a byte. O lugar só muda por um encontro, e aí a prova para.
    #[test]
    fn the_orders_left_in_two_worlds(
        starts in prop::collection::vec(spot(), 2),
        routes in prop::collection::vec((prop::collection::vec(spot(), 1..7), 50..300_i32), 2),
        lurkers in prop::collection::vec((spot(), prop::option::of(spot())), 1..4),
        chase in any::<bool>(),
    ) {
        let bodies: Vec<(u32, Piece)> = (1..).zip(&starts).map(|(id, &(x, y))| (id, body(x, y, ME))).collect();
        let hidden: Vec<(u32, Piece)> =
            (5..).zip(&lurkers).map(|(id, &((x, y), _))| (id, body(x + 7, y + 3, Owner::Master))).collect();
        let near = |p: &Piece, q: &Piece| {
            let (dx, dy) = (p.pos.x() - q.pos.x(), p.pos.y() - q.pos.y());
            dx * dx + dy * dy <= 52 * 52
        };
        let all: Vec<Piece> = bodies.iter().chain(&hidden).map(|&(_, b)| b).collect();
        for (k, x) in all.iter().enumerate() {
            prop_assume!(all[..k].iter().all(|y| !near(x, y)));
        }
        let mut a = Table::with(Mode::Pgr, &bodies, &[]);
        let mut b = Table::with(Mode::Pgr, &bodies, &hidden);
        for t in [&mut a, &mut b] {
            t.order(1, along(&routes[0].0, routes[0].1));
            let second = if chase { Order::Follow { target: 1, speed: 120 } } else { along(&routes[1].0, routes[1].1) };
            t.order(2, second);
        }
        for (&(id, _), (_, to)) in hidden.iter().zip(&lurkers) {
            if let Some((x, y)) = *to {
                b.order(id, go(x, y, 200));
            }
        }
        let (mut va, mut vb) = (a.view(None), b.view(None));
        prop_assert_eq!(&va, &vb);
        for _ in 0..6 {
            let [ra, rb] = [(&mut a, &va), (&mut b, &vb)].map(|(t, v)| {
                let events = t.act(&Intent::CloseTick);
                filter(Some(v), &t.board, &t.map, Audience::Players, &events)
            });
            if erase(&ra.1) != erase(&rb.1) {
                break;
            }
            prop_assert_eq!(&ra, &rb);
            (va, vb) = (ra.1, rb.1);
        }
    }

    /// Sem ninguém no caminho, a ordem de vários Ticks leva a peça ao fim, por cima do caminho, no tempo que o passo
    /// dá.
    #[test]
    fn the_whole_path_is_walked(
        start in spot(),
        route in prop::collection::vec(spot(), 1..8),
        speed in 30..=250_i32,
    ) {
        let mut t = Table::new(&[(1, body(start.0, start.1, ME))]);
        t.order(1, along(&route, speed));
        let mut points = vec![start];
        points.extend(&route);
        let long: f64 = points.windows(2).map(|w| f64::from(w[1].0 - w[0].0).hypot(f64::from(w[1].1 - w[0].1))).sum();
        let mut ticks = 0;
        while t.left(1).is_some() {
            t.tick();
            ticks += 1;
            prop_assert!(ticks <= 120);
            let (x, y) = t.at(1);
            let off = points.windows(2).map(|w| {
                let f = |v: (i32, i32)| (f64::from(v.0), f64::from(v.1));
                let ((ax, ay), (bx, by), (x, y)) = (f(w[0]), f(w[1]), f((x, y)));
                let (dx, dy) = (bx - ax, by - ay);
                let k = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
                (x - ax - k * dx).hypot(y - ay - k * dy)
            }).fold(f64::MAX, f64::min);
            // cada Tick recomeça do centímetro inteiro, e de lá mira a dobra seguinte: o desvio de um Tick soma no
            // outro
            prop_assert!(off <= 5.0, "{off} {:?}", (x, y));
        }
        prop_assert_eq!(t.at(1), route[route.len() - 1]);
        // o arredondamento custa menos de 1 cm por Tick
        let most = (long / f64::from(speed - 1)).ceil() + 1.0;
        prop_assert!(f64::from(ticks) <= most, "{ticks} Ticks, e cabia em {most}");
    }
}
