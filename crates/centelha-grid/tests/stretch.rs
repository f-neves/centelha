//! A prévia do trajeto: o que cabe neste Tick e o resto, pela conta do fechamento, e as portas que o grupo vê.

use centelha_grid::board::preview::{doors_in_sight, stretch as seen_stretch};
use centelha_grid::board::view::{Audience, project};
use centelha_grid::board::{Board, Intent, Owner, Piece, Role, Stretch, apply, stretch, validate};
use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
use centelha_grid::door::DoorAction;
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

fn map_with(regions: &str, walls: &str) -> Map {
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}{regions}],
        "muros": [{walls}], "beiras": []}}"#
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&format!("devia ler: {e}")))
}

fn piece(x: i32, y: i32, owner: Owner) -> Piece {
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

fn must(b: &mut Board, m: &Map, intent: &Intent) {
    let events = validate(b, m, Role::Master, intent)
        .unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
    for e in &events {
        apply(b, m, e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
    }
}

/// A peça 1 do jogador, na luta.
fn fight(m: &Map, body: Piece) -> Board {
    let mut b = Board::new(m, Mode::Pgr);
    must(&mut b, m, &Intent::Place { piece: 1, body });
    let rolls = vec![(1, 12, 3)];
    must(&mut b, m, &Intent::Initiative { rolls });
    b
}

fn along(path: Vec<Point>, speed: i32) -> Order {
    Order::GoAlong {
        path,
        speed,
        jump: false,
    }
}

/// A conta para o Mestre, conferida com a do jogador pela vista. Elas batem em todas as cenas que passam por aqui; com
/// a peça no vão de uma secreta não revelada, não (`the_piece_in_the_gap_of_the_unseen_secret`).
fn both(b: &Board, m: &Map, order: &Order) -> Option<Stretch> {
    let ours = stretch(b, m, 1, order);
    let view = project(b, m, Audience::Players, None);
    let players = b.doors().players_map(m).0;
    assert_eq!(seen_stretch(&view, &players, 1, order), ours);
    ours
}

/// O caminho com dobras se parte onde o passo acaba, e cada parte leva as dobras dela.
#[test]
fn the_path_splits_where_the_step_ends() {
    let m = map_with("", "");
    let b = fight(&m, piece(100, 100, Owner::Player(7)));
    let bend = [p(200, 100), p(200, 200), p(400, 200)];
    let go = |speed| both(&b, &m, &along(bend.to_vec(), speed));
    let split = |now: &[Point], rest: &[Point]| {
        Some(Stretch {
            now: now.to_vec(),
            rest: rest.to_vec(),
        })
    };
    let start = p(100, 100);
    assert_eq!(
        go(150),
        split(
            &[start, bend[0], p(200, 150)],
            &[p(200, 150), bend[1], bend[2]]
        )
    );
    // bem na dobra
    assert_eq!(
        go(100),
        split(&[start, bend[0]], &[bend[0], bend[1], bend[2]])
    );
    // o passo pedido não passa do de Batalha
    let most = split(
        &[start, bend[0], bend[1], p(250, 200)],
        &[p(250, 200), bend[2]],
    );
    assert_eq!((go(250), go(900)), (most.clone(), most));
    assert_eq!(go(0), split(&[start], &[start, bend[0], bend[1], bend[2]]));
    // quem chega não tem resto, e quem não tem para onde ir não anda
    let near = both(&b, &m, &along(vec![bend[0]], 250));
    assert_eq!(near, split(&[start, bend[0]], &[]));
    assert_eq!(both(&b, &m, &along(Vec::new(), 250)), split(&[start], &[]));
    let dest = p(400, 100);
    let straight = Order::GoTo {
        dest,
        speed: 250,
        jump: false,
    };
    assert_eq!(
        both(&b, &m, &straight),
        split(&[start, p(350, 100)], &[p(350, 100), dest])
    );
}

/// No Golpe a peça não anda; fora da luta, sem peça ou com um alvo, não há prévia.
#[test]
fn who_cannot_walk() {
    let m = map_with("", "");
    let mut b = fight(&m, piece(100, 100, Owner::Player(7)));
    let body = piece(500, 500, Owner::Player(7));
    must(&mut b, &m, &Intent::Place { piece: 2, body });
    let path = vec![p(300, 100)];
    let order = along(path, 250);
    assert_eq!(stretch(&b, &m, 2, &order), None);
    assert_eq!(stretch(&b, &m, 9, &order), None);
    for order in [
        Order::Approach {
            target: 2,
            speed: 250,
            jump: false,
        },
        Order::Follow {
            target: 2,
            speed: 250,
        },
    ] {
        assert_eq!(both(&b, &m, &order), None);
    }
    must(&mut b, &m, &Intent::CloseTick);
    must(&mut b, &m, &Intent::CloseTick);
    must(&mut b, &m, &Intent::CloseTick);
    let strike = ActionKind::Strike {
        charge: false,
        jumping: false,
        off_hand_guard: false,
        dual: false,
        ranged: false,
        reload: false,
    };
    let action = Action {
        timing: Timing::new(1, 1, 3).unwrap_or_else(|_| bad("régua")),
        kind: strike,
    };
    must(&mut b, &m, &Intent::Declare { piece: 1, action });
    must(&mut b, &m, &Intent::CloseTick);
    let start = b.pieces().get(1).map_or_else(|| bad("a 1"), |q| q.pos);
    let still = both(&b, &m, &order).unwrap_or_else(|| bad("na luta"));
    assert_eq!(still.now, [start]);
    assert_eq!(still.rest, [start, p(300, 100)]);
}

/// A porta que o grupo vê entra; a janela, a atrás do muro e a secreta, não. Os números são os do mapa dos jogadores, e
/// a secreta revelada entra nele.
#[test]
fn the_doors_to_show() {
    let gap = |y: i32, kind: &str, secret: bool| {
        format!(
            r#"{{"de": [500, {y}], "ate": [500, {}], "espessura": 10, "tipo": "{kind}", "estado": "fechada",
            "secreta": {secret}, "quem_abre": "todos"}}"#,
            y + 100
        )
    };
    let solid = |y: i32, to: i32| {
        format!(r#"{{"de": [500, {y}], "ate": [500, {to}], "espessura": 10, "tapa": true}}"#)
    };
    let far = r#"{"de": [800, 400], "ate": [800, 500], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"}"#;
    let walls = [
        solid(0, 200),
        gap(200, "porta", true),
        solid(300, 400),
        gap(400, "porta", false),
        gap(500, "janela", false),
        solid(600, 1000),
        far.to_owned(),
    ];
    let m = map_with("", &walls.join(","));
    let mut b = fight(&m, piece(300, 450, Owner::Player(7)));
    let show = |b: &Board| {
        let players = b.doors().players_map(&m).0;
        let doors = doors_in_sight(&project(b, &m, Audience::Players, None), &players);
        let ends = |w: usize| players.walls().get(w).map(|w| (w.a().x(), w.a().y()));
        doors.into_iter().filter_map(ends).collect::<Vec<_>>()
    };
    assert_eq!(show(&b), [(500, 400)]);
    let reveal = Intent::Door {
        piece: None,
        wall: 1,
        action: DoorAction::Reveal,
    };
    must(&mut b, &m, &reveal);
    assert_eq!(show(&b), [(500, 200), (500, 400)]);
}

fn end() -> impl Strategy<Value = (i32, i32)> {
    (30..970_i32, 30..970_i32)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// Sem ninguém por perto, a prévia acerta onde a peça termina o Tick: caminhos sorteados com muros, porta,
    /// plataforma, lama e salto, na peça comum e no enxame, livre ou com uma ação em curso. As duas partes juntas são o
    /// caminho da ordem, e a conta do jogador, pela vista, é a do Mestre.
    #[test]
    fn the_stretch_is_where_the_tick_ends(
        walls in prop::collection::vec((end(), end(), prop::option::of(5..200_i32)), 0..4),
        (level, edge) in (-300..300_i32, 200..800_i32),
        mud in any::<bool>(),
        start in end(),
        path in prop::collection::vec(end(), 1..5),
        speed in 0..400_i32,
        jump in any::<bool>(),
        swarm in any::<bool>(),
        busy in prop::option::of((1..4_u32, 0..5_u32)),
    ) {
        prop_assume!(walls.iter().all(|w| w.0 != w.1));
        let text: Vec<String> = walls.iter().map(|&(a, b, top)| {
            let top = top.map_or(String::new(), |t| format!(r#", "base": -500, "topo": {t}"#));
            format!(
                r#"{{"de": [{}, {}], "ate": [{}, {}], "espessura": 10, "tapa": false{top}}}"#,
                a.0, a.1, b.0, b.1
            )
        }).collect();
        let ground = format!(
            r#", {{"tipo": "piso", "altura": {level}, "pontos": [[{edge}, 0], [1000, 0], [1000, 1000], [{edge}, 1000]]}}"#
        );
        let mud = if mud {
            r#", {"tipo": "terreno-dificil", "pontos": [[0, 400], [1000, 400], [1000, 600], [0, 600]]}"#
        } else {
            ""
        };
        let m = map_with(&format!("{ground}{mud}"), &text.join(","));
        let mut body = piece(start.0, start.1, Owner::Player(7));
        if swarm {
            (body.radius, body.height, body.swarm) = (23, 3, Some(2));
        }
        let mut b = Board::new(&m, Mode::Pgr);
        let Ok(events) = validate(&b, &m, Role::Master, &Intent::Place { piece: 1, body }) else {
            return Ok(());
        };
        for e in &events {
            prop_assert!(apply(&mut b, &m, e).is_ok());
        }
        must(&mut b, &m, &Intent::Initiative { rolls: vec![(1, 12, 3)] });
        while b.clock().phase(1) != Some(TimingPhase::Idle) {
            must(&mut b, &m, &Intent::CloseTick);
        }
        if let Some((windup, wait)) = busy {
            let kind = ActionKind::Strike {
                charge: false,
                jumping: false,
                off_hand_guard: false,
                dual: false,
                ranged: false,
                reload: false,
            };
            let timing = Timing::new(windup, 1, 2).unwrap_or_else(|_| bad("régua"));
            must(&mut b, &m, &Intent::Declare { piece: 1, action: Action { timing, kind } });
            for _ in 0..wait {
                must(&mut b, &m, &Intent::CloseTick);
            }
        }
        let path: Vec<Point> = path.into_iter().map(|(x, y)| p(x, y)).collect();
        let order = Order::GoAlong { path: path.clone(), speed, jump };
        let ours = both(&b, &m, &order).unwrap_or_else(|| bad("na luta"));
        let from = b.pieces().get(1).map(|q| q.pos);
        prop_assert_eq!(ours.now.first().copied(), from);
        // as duas partes são o caminho, com a parada no meio
        let stop = ours.now.last().copied();
        prop_assert!(ours.rest.is_empty() || ours.rest.first().copied() == stop);
        let mut whole: Vec<Point> = from.into_iter().chain(path).collect();
        whole.dedup();
        let bends: Vec<Point> = whole.iter().skip(1).copied().collect();
        let mut seen: Vec<Point> = ours.now.iter().chain(&ours.rest).skip(1).copied().collect();
        seen.dedup();
        let mut left = bends.iter().peekable();
        for q in &seen {
            left.next_if(|b| *b == q);
        }
        prop_assert!(left.next().is_none(), "{:?} {:?}", bends, ours);
        prop_assert!(seen.len() <= bends.len() + 1, "{:?} {:?}", bends, ours);
        // o fechamento do Tick, com a ordem dada (no Golpe ela é recusada, e a peça não anda)
        if let Ok(events) = validate(&b, &m, Role::Master, &Intent::Order { piece: 1, order }) {
            for e in &events {
                prop_assert!(apply(&mut b, &m, e).is_ok());
            }
        }
        must(&mut b, &m, &Intent::CloseTick);
        prop_assert_eq!(stop, b.pieces().get(1).map(|q| q.pos));
    }
}

/// Quem corre anda mais que o passo de Batalha, e a prévia mostra o mesmo.
#[test]
fn the_run_goes_further() {
    let m = map_with("", "");
    let mut b = fight(&m, piece(100, 100, Owner::Player(7)));
    while b.clock().phase(1) != Some(TimingPhase::Idle) {
        must(&mut b, &m, &Intent::CloseTick);
    }
    let action = Action {
        timing: Timing::new(1, 1, 1).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Run,
    };
    must(&mut b, &m, &Intent::Declare { piece: 1, action });
    let order = along(vec![p(900, 100)], 900);
    let ours = both(&b, &m, &order).unwrap_or_else(|| bad("na luta"));
    let stop = ours.now.last().copied().unwrap_or_else(|| bad("a parada"));
    assert!(stop.x() > 350, "{ours:?}");
    must(&mut b, &m, &Intent::Order { piece: 1, order });
    must(&mut b, &m, &Intent::CloseTick);
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(stop));
}

/// A porta conta como está agora: fechada, a peça para nela; aberta, passa.
#[test]
fn the_door_as_it_is_now() {
    let door = r#"{"de": [200, 0], "ate": [200, 1000], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"}"#;
    let m = map_with("", door);
    let mut b = fight(&m, piece(100, 500, Owner::Player(7)));
    let order = along(vec![p(300, 500)], 250);
    let stop = |b: &Board| both(b, &m, &order).and_then(|s| s.now.last().copied());
    assert!(stop(&b).is_some_and(|q| q.x() < 175));
    let open = Intent::Door {
        piece: None,
        wall: 0,
        action: DoorAction::Open,
    };
    must(&mut b, &m, &open);
    assert_eq!(stop(&b), Some(p(300, 500)));
}

/// A porta que se fechou com a peça no vão não a prende: a prévia, como o Tick, a deixa sair para qualquer dos lados,
/// na peça comum e no enxame. Se o caminho volta à porta depois de sair, ela barra.
#[test]
fn the_piece_leaves_the_door_that_closed_on_it() {
    let door = r#"{"de": [500, 0], "ate": [500, 1000], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": false, "quem_abre": "todos"}"#;
    let m = map_with("", door);
    let act = |action| Intent::Door {
        piece: None,
        wall: 0,
        action,
    };
    for swarm in [None, Some(2)] {
        for out in [420, 580] {
            let mut body = piece(502, 500, Owner::Player(7));
            if swarm.is_some() {
                (body.radius, body.height, body.swarm) = (23, 3, swarm);
            }
            let mut b = Board::new(&m, Mode::Pgr);
            must(&mut b, &m, &act(DoorAction::Open));
            must(&mut b, &m, &Intent::Place { piece: 1, body });
            must(&mut b, &m, &act(DoorAction::Close));
            let rolls = vec![(1, 12, 3)];
            must(&mut b, &m, &Intent::Initiative { rolls });
            let (from, out, back) = (p(502, 500), p(out, 500), p(1000 - out, 500));
            let whole = both(&b, &m, &along(vec![out], 250));
            let now = vec![from, out];
            assert_eq!(whole, Some(Stretch { now, rest: vec![] }));
            let order = along(vec![out, back], 250);
            let ours = both(&b, &m, &order).unwrap_or_else(|| bad("na luta"));
            let stop = ours.now.last().copied().unwrap_or_else(|| bad("a parada"));
            assert_eq!(ours.now, [from, out, stop]);
            assert_eq!(ours.rest, [stop, back]);
            assert_eq!((stop.x() - 500).signum(), (out.x() - 500).signum());
            must(&mut b, &m, &Intent::Order { piece: 1, order });
            must(&mut b, &m, &Intent::CloseTick);
            assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(stop));
        }
    }
}

/// A secreta aberta e não revelada barra no Tick, como o muro que o grupo vê, e a prévia diz o mesmo, também ao Mestre.
#[test]
fn the_open_secret_bars_as_a_wall() {
    let door = r#"{"de": [200, 0], "ate": [200, 1000], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "todos"}"#;
    let m = map_with("", door);
    let mut b = Board::new(&m, Mode::Pgr);
    let open = Intent::Door {
        piece: None,
        wall: 0,
        action: DoorAction::Open,
    };
    must(&mut b, &m, &open);
    let body = piece(100, 500, Owner::Player(7));
    must(&mut b, &m, &Intent::Place { piece: 1, body });
    assert!(b.doors().all().iter().all(|d| !d.revealed));
    let rolls = vec![(1, 12, 3)];
    must(&mut b, &m, &Intent::Initiative { rolls });
    let order = along(vec![p(300, 500)], 250);
    let ours = both(&b, &m, &order).unwrap_or_else(|| bad("na luta"));
    let stop = ours.now.last().copied().unwrap_or_else(|| bad("a parada"));
    assert!(stop.x() < 175, "{ours:?}");
    must(&mut b, &m, &Intent::Order { piece: 1, order });
    must(&mut b, &m, &Intent::CloseTick);
    assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(stop));
}

/// A peça do jogador posta no vão de uma secreta não revelada, aberta ou fechada de novo: o Mestre e o Tick a deixam
/// sair do vão, e a prévia do jogador, que vê ali um muro, diz que ela fica parada: a divergência aceita. A pé ela não
/// chega ao vão: a recusa é a mesma do muro de verdade.
#[test]
fn the_piece_in_the_gap_of_the_unseen_secret() {
    let solid = |y: i32, to: i32| {
        format!(r#"{{"de": [500, {y}], "ate": [500, {to}], "espessura": 10, "tapa": true}}"#)
    };
    let secret = r#"{"de": [500, 40], "ate": [500, 160], "espessura": 10, "tipo": "porta", "estado": "fechada",
        "secreta": true, "quem_abre": "todos"}"#;
    let with = |gap: &str| {
        map_with(
            "",
            &[&solid(0, 40), gap, &solid(160, 1000)]
                .map(String::from)
                .join(","),
        )
    };
    let m = with(secret);
    let act = |action| Intent::Door {
        piece: None,
        wall: 1,
        action,
    };
    let (gap, out) = (p(500, 100), p(300, 100));
    let ready = |closed: bool, x: i32| {
        let mut b = Board::new(&m, Mode::Pgr);
        must(&mut b, &m, &act(DoorAction::Open));
        let body = piece(x, 100, Owner::Player(7));
        must(&mut b, &m, &Intent::Place { piece: 1, body });
        if closed {
            must(&mut b, &m, &act(DoorAction::Close));
        }
        assert!(b.doors().all().iter().all(|d| !d.revealed), "{closed} {x}");
        b
    };
    let walk = Intent::Move {
        piece: 1,
        route: vec![out, gap],
        expect: out,
    };
    let wall = with(&solid(40, 160));
    let mut plain = Board::new(&wall, Mode::Pgr);
    let body = piece(300, 100, Owner::Player(7));
    must(&mut plain, &wall, &Intent::Place { piece: 1, body });
    let refused = validate(&plain, &wall, Role::Player(7), &walk);
    assert!(refused.is_err(), "{refused:?}");
    for closed in [false, true] {
        let mut b = ready(closed, 500);
        let rolls = vec![(1, 12, 3)];
        must(&mut b, &m, &Intent::Initiative { rolls });
        let order = along(vec![out], 250);
        let split = |now: &[Point], rest: &[Point]| {
            Some(Stretch {
                now: now.to_vec(),
                rest: rest.to_vec(),
            })
        };
        assert_eq!(stretch(&b, &m, 1, &order), split(&[gap, out], &[]));
        let view = project(&b, &m, Audience::Players, None);
        let players = b.doors().players_map(&m).0;
        let theirs = seen_stretch(&view, &players, 1, &order);
        assert_eq!(theirs, split(&[gap], &[gap, out]));
        must(&mut b, &m, &Intent::Order { piece: 1, order });
        must(&mut b, &m, &Intent::CloseTick);
        assert_eq!(b.pieces().get(1).map(|q| q.pos), Some(out));

        let b = ready(closed, 300);
        assert_eq!(validate(&b, &m, Role::Player(7), &walk), refused);
    }
}
