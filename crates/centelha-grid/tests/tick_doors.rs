//! A porta na luta: a ordem de usar, a ação no relógio, e o que o `tick` traz das portas (`usam`, `portas`, `barulho` e
//! `no_vao`). Primeiro a leitura estrita, o que o `apply` recusa, o instantâneo, e a secreta que o jogador não pode
//! descobrir, com eventos escritos à mão; no fim, o que as intenções e o fechamento escrevem.

use centelha_grid::board::batch::{ViewBatch, filter};
use centelha_grid::board::number::renumber_kind;
use centelha_grid::board::preview::preview;
use centelha_grid::board::view::{Audience, View, project};
use centelha_grid::board::wire::{
    WireError, batch_from_json, event_from_json, event_to_json, hash_text, intent_from_json,
    refusal_code, view_from_json, view_to_json,
};
use centelha_grid::board::{
    ApplyError, Board, BoardError, Event, EventKind, Going, Intent, Owner, Piece, Role, TickMore,
    apply, reaches_door, replay, starts_after, undo, validate,
};
use centelha_grid::clock::{
    Action, ActionKind, ClockEvent, ClockRefusal, Mode, MoveRefusal, OffBeat, Pace,
};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::ground::{JumpDown, Support};
use centelha_grid::map::{DoorState, Map};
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

/// Uma parede em x = 500, com a porta secreta 1 (y de 400 a 500), a porta comum 3 (de 600 a 700) e a janela 5 (de 800 a
/// 900). No mapa dos jogadores, a secreta some na parede, e a porta comum é a 1.
const SECRET: usize = 1;
const DOOR: usize = 3;
const WINDOW: usize = 5;

fn room() -> Map {
    room_opened_by("todos")
}

/// A mesma sala com a parede em cima de uma plataforma de 3 m, que começa em x = 400.
fn cliff() -> Map {
    let high = r#", {"tipo": "piso", "altura": 300, "pontos": [[400, 0], [1000, 0], [1000, 1000], [400, 1000]]}"#;
    room_with("todos", high, false)
}

/// A mesma sala, com a porta e a janela de quem as abre: `todos` ou `mestre`.
fn room_opened_by(who: &str) -> Map {
    room_with(who, "", false)
}

/// A mesma sala com outra parede inteira, em x = 700, e nela a porta secreta 8, em frente à secreta 1.
const BEHIND: usize = 8;

fn two_rooms() -> Map {
    room_and("todos", "", false, true)
}

fn room_with(who: &str, regions: &str, both: bool) -> Map {
    room_and(who, regions, both, false)
}

fn room_and(who: &str, regions: &str, both: bool, behind: bool) -> Map {
    let opening = |from: i32, kind: &str, secret: bool| {
        format!(
            r#"{{"de": [500, {from}], "ate": [500, {}], "espessura": 10, "tipo": "{kind}", "estado": "fechada",
            "secreta": {secret}, "quem_abre": "{who}"}}"#,
            from + 100
        )
    };
    let wall = |from: i32, to: i32| {
        format!(r#"{{"de": [500, {from}], "ate": [500, {to}], "espessura": 10, "tapa": true}}"#)
    };
    let mut walls = vec![
        wall(0, 400),
        opening(400, "porta", true),
        wall(500, 600),
        opening(600, "porta", both),
        wall(700, 800),
        opening(800, "janela", false),
        wall(900, 1000),
    ];
    if behind {
        let far = [wall(0, 400), opening(400, "porta", true), wall(500, 1000)];
        walls.extend(far.map(|w| w.replace("[500, ", "[700, ")));
    }
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}{regions}],
        "muros": [{}], "beiras": []}}"#,
        walls.join(",")
    );
    Map::from_json(&text).unwrap_or_else(|e| bad(&e.to_string()))
}

const ME: Owner = Owner::Player(7);

fn body(x: i32, y: i32, owner: Owner) -> Piece {
    Piece {
        pos: p(x, y),
        radius: 25,
        facing: Dir::new(1, 0).unwrap_or_else(|_| bad("direção")),
        standing: true,
        side: 0,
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

fn using(wall: usize, what: DoorUse, points: &[(i32, i32)]) -> Order {
    Order::Use {
        wall,
        what,
        path: points.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 200,
    }
}

fn door_action(wall: usize, what: DoorUse) -> Action {
    Action {
        timing: what.timing(),
        kind: ActionKind::Door { wall, what },
    }
}

/// A mesa: a 1 é do jogador; a 3 é aliada e mostra as intenções; a 5 é só do Mestre. Todas livres.
#[derive(Clone)]
struct Table {
    map: Map,
    base: Board,
    board: Board,
    log: Vec<Event>,
}

impl Table {
    fn new(mode: Mode) -> Self {
        Self::with(room(), mode)
    }

    fn with(map: Map, mode: Mode) -> Self {
        let base = Board::new(&map, mode);
        let mut t = Self {
            board: base.clone(),
            base,
            map,
            log: Vec::new(),
        };
        for (piece, body) in [
            (1, body(300, 700, ME)),
            (3, body(450, 450, Owner::Master)),
            (5, body(450, 650, Owner::Master)),
        ] {
            t.act(&Intent::Place { piece, body });
        }
        t.act(&Intent::Initiative {
            rolls: vec![(1, 12, 0), (3, 12, 0), (5, 12, 0)],
        });
        t.act(&Intent::Ally {
            piece: 3,
            shows_intents: true,
        });
        t
    }

    fn ask(&self, intent: &Intent) -> Vec<Event> {
        validate(&self.board, &self.map, Role::Master, intent)
            .unwrap_or_else(|w| bad(&format!("{intent:?}: {w}")))
    }

    fn act(&mut self, intent: &Intent) -> Vec<Event> {
        let events = self.ask(intent);
        self.take(&events).unwrap_or_else(|w| bad(&w.to_string()));
        events
    }

    /// Aplica os eventos, conferindo a ida e volta de cada um pelo texto. Na recusa, nada muda.
    fn take(&mut self, events: &[Event]) -> Result<(), ApplyError> {
        for e in events {
            let text = event_to_json(e).unwrap_or_else(|w| bad(&w.to_string()));
            assert_eq!(event_from_json(&text).as_ref(), Ok(e), "{text}");
            let before = self.board.clone();
            if let Err(why) = apply(&mut self.board, &self.map, e) {
                assert_eq!(self.board, before, "nada muda na recusa");
                return Err(why);
            }
            self.log.push(e.clone());
        }
        Ok(())
    }

    /// Um evento escrito à mão.
    fn put(&mut self, kind: EventKind) -> Result<(), ApplyError> {
        let seq = self.board.seq() + 1;
        self.take(&[Event { v: 1, seq, kind }])
    }

    fn give(&mut self, piece: u32, order: Order) -> Result<(), ApplyError> {
        self.put(EventKind::Ordered { piece, order })
    }

    /// O fechamento do Tick, com os campos da porta escritos à mão.
    fn closing(&self, extra: TickMore) -> Vec<Event> {
        let mut events = self.ask(&Intent::CloseTick);
        match events.first_mut().map(|e| &mut e.kind) {
            Some(EventKind::TickClosed { more, .. }) => {
                let done = |g: &Going| !extra.users.contains(&g.piece());
                *more = TickMore {
                    going: more.going.iter().copied().filter(done).collect(),
                    paths: more.paths.clone(),
                    ..extra
                };
            }
            _ => bad("tick"),
        }
        events
    }

    fn close(&mut self, extra: TickMore) -> Vec<Event> {
        let events = self.closing(extra);
        self.take(&events).unwrap_or_else(|w| bad(&w.to_string()));
        events
    }

    /// O fechamento do Tick, com a peça `piece` terminando em `at`.
    fn shoving(&self, piece: u32, at: Point, extra: TickMore) -> Vec<Event> {
        let mut events = self.closing(extra);
        if let Some(EventKind::TickClosed { positions, .. }) =
            events.first_mut().map(|e| &mut e.kind)
        {
            positions.retain(|q| q.0 != piece);
            positions.push((piece, at));
            positions.sort_unstable_by_key(|q| q.0);
        }
        events
    }

    fn state(&self, wall: usize) -> Option<DoorState> {
        self.board.doors().get(wall).map(|d| d.state)
    }

    /// O Mestre mexe na porta, pelo controle dele.
    fn master(&mut self, wall: usize, action: DoorAction) -> Vec<Event> {
        self.act(&Intent::Door {
            piece: None,
            wall,
            action,
        })
    }

    /// A porta fica aberta, sem ninguém do grupo a ver: a secreta continua escondida.
    fn open_unseen(&mut self, wall: usize) {
        let kind = EventKind::Door {
            wall,
            state: DoorState::Open,
            revealed: false,
            told: None,
        };
        self.put(kind).unwrap_or_else(|w| bad(&w.to_string()));
    }

    /// Põe a peça ao alcance da porta, do outro lado da parede, se ela ainda não está.
    fn stand(&mut self, piece: u32, wall: usize) {
        let y = [(SECRET, 450), (DOOR, 650), (WINDOW, 850)];
        let y = y.iter().find(|w| w.0 == wall).map_or(0, |w| w.1);
        if self
            .board
            .pieces()
            .get(piece)
            .is_none_or(|q| q.pos != p(450, y))
        {
            self.act(&Intent::Reposition {
                piece,
                to: p(550, y),
            });
        }
    }

    /// A peça, ao alcance, começa a ação na porta no Tick de agora.
    fn begin(&mut self, piece: u32, wall: usize, what: DoorUse) -> Vec<Event> {
        self.stand(piece, wall);
        let action = door_action(wall, what);
        self.put(EventKind::Clock(ClockEvent::Declare { piece, action }))
            .unwrap_or_else(|w| bad(&w.to_string()));
        self.log[self.log.len() - 1..].to_vec()
    }

    /// A peça já está na porta, e a ação começa no Tick seguinte.
    fn at_door(&mut self, piece: u32, wall: usize, what: DoorUse) {
        self.stand(piece, wall);
        let pos = self.board.pieces().get(piece).map(|q| q.pos);
        let pos = pos.unwrap_or_else(|| bad("peça"));
        let order = using(wall, what, &[(pos.x(), pos.y())]);
        self.give(piece, order)
            .unwrap_or_else(|w| bad(&w.to_string()));
        self.close(users(&[piece]));
    }

    fn view(&self, before: Option<&View>) -> View {
        project(&self.board, &self.map, Audience::Players, before)
    }

    /// A fase, a Defesa e se há ação em curso.
    fn now(&self, piece: u32) -> (Option<TimingPhase>, Option<i32>, bool) {
        let clock = self.board.clock();
        (
            clock.phase(piece),
            clock.guard(piece),
            clock.action(piece).is_some(),
        )
    }
}

fn users(list: &[u32]) -> TickMore {
    TickMore {
        users: list.to_vec(),
        ..TickMore::default()
    }
}

fn doors(list: &[(usize, DoorState, bool)]) -> TickMore {
    TickMore {
        doors: list.to_vec(),
        ..TickMore::default()
    }
}

/// Abrir e fechar levam um Tick de Preparo e o Tick da Ação, com −2 e −4 de Defesa; fechar depressa, só o da Ação. Não há
/// Recuperação, e quem está na porta não anda. Nos dois sistemas de tempo.
#[test]
fn the_ticks_of_the_door() {
    let (windup, blow, idle) = (TimingPhase::Windup, TimingPhase::Blow(0), TimingPhase::Idle);
    for mode in [Mode::Pgr, Mode::Simplified] {
        for (what, ticks) in [
            (DoorUse::Open, vec![(windup, -2), (blow, -4)]),
            (DoorUse::Close, vec![(windup, -2), (blow, -4)]),
            (DoorUse::Slam, vec![(blow, -4)]),
        ] {
            let mut t = Table::new(mode);
            t.at_door(5, DOOR, what);
            assert_eq!(t.board.orders().get(5), None);
            assert_eq!(t.board.clock().action(5), Some(door_action(DOOR, what)));
            assert_eq!(t.board.clock().declared_at(5), Some(2));
            for (phase, guard) in ticks {
                assert_eq!(t.now(5), (Some(phase), Some(guard), true), "{what:?}");
                let order = Order::GoTo {
                    dest: p(300, 650),
                    speed: 100,
                    jump: false,
                };
                let asked = Intent::Order { piece: 5, order };
                let got = validate(&t.board, &t.map, Role::Master, &asked);
                let code = got.err().map(|r| refusal_code(&r));
                assert_eq!(code.as_deref(), Some("passo_porta"));
                t.close(TickMore::default());
            }
            assert_eq!(t.now(5), (Some(idle), Some(0), false), "{what:?}");
        }
    }
}

/// Só o Preparo se interrompe; o Tick da Ação, não. E a desistência conta como a das outras ações.
#[test]
fn only_the_windup_is_interrupted() {
    let stops = [Intent::GiveUp { piece: 5 }, Intent::Dropped { piece: 5 }];
    for stop in &stops {
        let mut t = Table::new(Mode::Pgr);
        t.at_door(5, DOOR, DoorUse::Open);
        let mut acting = t.clone();
        t.act(stop);
        assert_eq!(t.now(5), (Some(TimingPhase::Idle), Some(0), false));
        acting.close(TickMore::default());
        assert!(validate(&acting.board, &acting.map, Role::Master, stop).is_err());
        let mut slam = Table::new(Mode::Pgr);
        slam.at_door(5, DOOR, DoorUse::Slam);
        assert!(validate(&slam.board, &slam.map, Role::Master, stop).is_err());
    }
}

/// A ordem de usar anda como a de caminho: o que falta segue no Tick seguinte, e parar a cancela.
#[test]
fn the_order_walks_like_a_path() {
    let far = [(300, 300), (450, 300), (450, 600)];
    let mut walk = Table::new(Mode::Pgr);
    walk.act(&Intent::Order {
        piece: 1,
        order: Order::GoAlong {
            path: far.iter().map(|&(x, y)| p(x, y)).collect(),
            speed: 200,
            jump: false,
        },
    });
    let mut t = Table::new(Mode::Pgr);
    let order = using(DOOR, DoorUse::Open, &far);
    assert_eq!(t.give(1, order.clone()), Ok(()));
    let mut stopped = t.clone();
    for _ in 0..3 {
        walk.close(TickMore::default());
        t.close(TickMore::default());
        assert_eq!(walk.board.pieces(), t.board.pieces());
        let left = |t: &Table| match t.board.orders().get(1) {
            Some(Order::GoAlong { path, .. } | Order::Use { path, .. }) => Some(path.clone()),
            _ => None,
        };
        assert_eq!(left(&walk), left(&t));
    }
    assert!(matches!(
        t.board.orders().get(1),
        Some(Order::Use {
            wall: DOOR,
            what: DoorUse::Open,
            path,
            speed: 200
        }) if path.len() < far.len()
    ));
    stopped.act(&Intent::Order {
        piece: 1,
        order: Order::GoAlong {
            path: Vec::new(),
            speed: 200,
            jump: false,
        },
    });
    stopped.close(TickMore::default());
    assert_eq!(stopped.board.orders().get(1), None);
}

/// Quem pode dar a ordem, e a que porta. A janela, a parede e o que não existe recusam igual, e para a peça de jogador
/// também a secreta que o grupo não conhece. A do Mestre a usa. O jogador fala no número do mapa dele. Declarar a ação
/// segue recusado: ela começa pela ordem.
#[test]
fn who_gives_the_order() {
    let t = Table::new(Mode::Pgr);
    let code = |role: Role, intent: &Intent| {
        let got = validate(&t.board, &t.map, role, intent);
        got.err().map(|r| refusal_code(&r))
    };
    let give = |piece: u32, wall: usize| Intent::Order {
        piece,
        order: using(wall, DoorUse::Open, &[(450, 650)]),
    };
    let none = Some("porta_nao_e_abertura");
    for wall in [0, 99] {
        for (role, piece) in [(Role::Master, 1), (Role::Master, 5), (Role::Player(7), 1)] {
            assert_eq!(code(role, &give(piece, wall)).as_deref(), none, "{wall}");
        }
    }
    assert_eq!(code(Role::Master, &give(1, SECRET)).as_deref(), none);
    assert_eq!(code(Role::Master, &give(5, SECRET)), None);
    assert_eq!(code(Role::Master, &give(1, DOOR)), None);
    // no mapa dele, a porta comum é o muro 1, e o 3 é a janela
    let mine = validate(&t.board, &t.map, Role::Player(7), &give(1, 1));
    let kinds = mine.map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
    let order = using(DOOR, DoorUse::Open, &[(450, 650)]);
    assert_eq!(kinds, Ok(vec![EventKind::Ordered { piece: 1, order }]));
    assert_eq!(code(Role::Player(7), &give(1, 3)), None);
    assert_eq!(code(Role::Master, &give(5, WINDOW)), None);
    // a de outro, a que não existe, e a medida fora do limite
    for piece in [5, 99] {
        let code = code(Role::Player(7), &give(piece, 1));
        assert_eq!(code.as_deref(), Some("nao_e_sua"));
    }
    let mut fast = give(1, DOOR);
    if let Intent::Order {
        order: Order::Use { speed, .. },
        ..
    } = &mut fast
    {
        *speed = -1;
    }
    assert_eq!(code(Role::Master, &fast).as_deref(), Some("ordem_invalida"));
    for wall in [SECRET, DOOR, WINDOW, 0, 99] {
        let declare = Intent::Declare {
            piece: 1,
            action: door_action(wall, DoorUse::Open),
        };
        let want = Some("relogio_porta_pela_ordem");
        assert_eq!(code(Role::Master, &declare).as_deref(), want);
    }
}

/// A ordem só serve a uma porta ou a uma janela do mapa, e a peça de jogador não usa a secreta que o grupo não conhece;
/// revelada, usa.
#[test]
fn the_order_fits_a_door() {
    let mut t = Table::new(Mode::Pgr);
    let order = |wall| using(wall, DoorUse::Open, &[(450, 450)]);
    for piece in [1, 3, 5] {
        for wall in [0, 99] {
            assert_eq!(t.give(piece, order(wall)), Err(ApplyError::Mismatch));
        }
        for wall in [DOOR, WINDOW] {
            assert_eq!(t.give(piece, order(wall)), Ok(()));
        }
    }
    assert_eq!(t.give(1, order(SECRET)), Err(ApplyError::Mismatch));
    assert_eq!(t.give(3, order(SECRET)), Ok(()));
    t.act(&Intent::Door {
        piece: None,
        wall: SECRET,
        action: DoorAction::Reveal,
    });
    assert_eq!(t.give(1, order(SECRET)), Ok(()));
}

type Change<'a> = &'a dyn Fn(&mut TickMore, &mut Vec<(u32, JumpDown)>);

/// O `usam` só vale para quem tem a ordem de usar, está livre, não saltou e não segue com a ordem.
#[test]
fn what_does_not_start_is_refused() {
    let mut t = Table::new(Mode::Pgr);
    t.stand(1, DOOR);
    for piece in [1, 5] {
        assert_eq!(t.give(piece, using(DOOR, DoorUse::Open, &[])), Ok(()));
    }
    let after = |t: &Table, more: TickMore| t.clone().take(&t.closing(more));
    assert_eq!(after(&t, users(&[1, 5])), Ok(()));
    // sem ordem de usar, fora do tabuleiro
    assert_eq!(after(&t, users(&[3])), Err(ApplyError::Mismatch));
    assert_eq!(after(&t, users(&[99])), Err(ApplyError::Mismatch));
    let raw = |change: Change| {
        let mut events = t.closing(users(&[1, 5]));
        if let Some(EventKind::TickClosed { more, drops, .. }) =
            events.first_mut().map(|e| &mut e.kind)
        {
            change(more, drops);
        }
        // só o `apply`: a leitura do texto já recusa a lista fora de ordem
        let (mut board, first) = (t.board.clone(), events.first());
        let got = apply(&mut board, &t.map, first.unwrap_or_else(|| bad("tick")));
        assert_eq!(got.is_ok(), board != t.board);
        got
    };
    assert_eq!(raw(&|_, _| {}), Ok(()));
    let mismatch = Err(ApplyError::Mismatch);
    assert_eq!(raw(&|m, _| m.users = vec![5, 1]), mismatch);
    assert_eq!(raw(&|m, _| m.users = vec![1, 1]), mismatch);
    let same = Going::Same {
        piece: 1,
        passed: 0,
    };
    assert_eq!(raw(&|m, _| m.going = vec![same]), mismatch);
    assert_eq!(raw(&|_, d| d.push((1, fell()))), mismatch);
    // quem ainda está na porta, ou na Recuperação da queda, no Tick seguinte não começa outra
    let mut busy = t.clone();
    busy.close(users(&[5]));
    let order = using(DOOR, DoorUse::Close, &[(450, 650)]);
    assert_eq!(busy.give(5, order), Ok(()));
    assert_eq!(after(&busy, users(&[5])), Err(ApplyError::Mismatch));
    let mut fallen = t.clone();
    fallen.act(&Intent::Fall { piece: 5, rest: 2 });
    assert_eq!(after(&fallen, users(&[5])), Err(ApplyError::Mismatch));
}

/// Quem está à porta com a ordem pendente começa no Tick em que fica livre, e não um depois: no fim da Recuperação da queda,
/// no de um golpe, e no da ação em outra porta.
#[test]
fn it_starts_in_the_tick_it_is_free() {
    let strike = Action {
        timing: Timing::new(1, 1, 2).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    };
    for (busy, ticks) in [
        (Intent::Fall { piece: 5, rest: 2 }, 2),
        (
            Intent::Declare {
                piece: 5,
                action: strike,
            },
            4,
        ),
    ] {
        let mut t = Table::new(Mode::Pgr);
        t.act(&busy);
        for left in (0..ticks).rev() {
            assert_eq!(t.give(5, using(DOOR, DoorUse::Open, &[])), Ok(()));
            if left == 0 {
                break;
            }
            assert_eq!(
                t.clone().take(&t.closing(users(&[5]))),
                Err(ApplyError::Mismatch)
            );
            t.close(TickMore::default());
        }
        assert_ne!(t.now(5).0, Some(TimingPhase::Idle));
        t.close(users(&[5]));
        assert_eq!(t.now(5), (Some(TimingPhase::Windup), Some(-2), true));
    }
    let mut t = Table::new(Mode::Pgr);
    t.begin(5, DOOR, DoorUse::Open);
    t.close(TickMore::default());
    assert_eq!(t.give(5, using(DOOR, DoorUse::Close, &[])), Ok(()));
    t.close(TickMore {
        users: vec![5],
        ..doors(&[(DOOR, DoorState::Open, false)])
    });
    assert_eq!(t.now(5), (Some(TimingPhase::Windup), Some(-2), true));
}

/// A secreta que se revela no mesmo Tick em que a aliada chega a ela já não é segredo quando a ação começa: a Defesa que a
/// aliada trazia do ataque acaba, como em qualquer outra ação. Sem a revelação, fica.
#[test]
fn revealed_in_the_tick_the_action_is_known() {
    let strike = Action {
        timing: Timing::new(1, 1, 1).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    };
    for revealed in [true, false] {
        let mut t = Table::new(Mode::Simplified);
        t.act(&Intent::Declare {
            piece: 3,
            action: strike,
        });
        t.close(TickMore::default());
        t.begin(5, SECRET, DoorUse::Open);
        t.close(TickMore::default());
        assert_eq!(t.now(3).0, Some(TimingPhase::Recovery));
        assert_eq!(t.give(3, using(SECRET, DoorUse::Close, &[])), Ok(()));
        t.close(TickMore {
            users: vec![3],
            ..doors(&[(SECRET, DoorState::Open, revealed)])
        });
        assert!(t.now(3).2);
        t.act(&Intent::GiveUp { piece: 3 });
        let (phase, guard, _) = t.now(3);
        assert_eq!(phase, Some(TimingPhase::Idle));
        assert_eq!(guard == Some(0), revealed, "{guard:?}");
    }
}

/// A secreta que outra peça revela no mesmo Tick não conta a que a aliada usa, se são duas.
#[test]
fn the_other_secret_stays_a_secret() {
    let mut t = Table::with(room_with("todos", "", true), Mode::Simplified);
    t.act(&Intent::Declare {
        piece: 3,
        action: Action {
            timing: centelha_grid::timing::MOVEMENT_TIMING,
            kind: ActionKind::Run,
        },
    });
    t.close(TickMore::default());
    t.act(&Intent::GiveUp { piece: 3 });
    t.close(TickMore::default());
    let carried = t.now(3).1;
    assert_ne!(carried, Some(0));
    t.begin(5, DOOR, DoorUse::Open);
    t.close(TickMore::default());
    assert_eq!(t.give(3, using(SECRET, DoorUse::Open, &[])), Ok(()));
    t.close(TickMore {
        users: vec![3],
        ..doors(&[(DOOR, DoorState::Open, true)])
    });
    t.act(&Intent::GiveUp { piece: 3 });
    assert_eq!(t.now(3), (Some(TimingPhase::Idle), carried, false));
}

/// O lugar em que a peça termina o Tick também a tira da porta: no Preparo, fora do alcance, ela perde a ação; ao alcance, ou
/// no Tick da Ação, não.
#[test]
fn the_tick_takes_it_out_of_reach() {
    let mut t = Table::new(Mode::Pgr);
    t.begin(5, DOOR, DoorUse::Open);
    let mut near = t.clone();
    let shoved = |t: &mut Table, x: i32, more: TickMore| {
        let events = t.shoving(5, p(x, 650), more);
        t.take(&events)
    };
    assert_eq!(shoved(&mut near, 440, TickMore::default()), Ok(()));
    assert_eq!(near.now(5).0, Some(TimingPhase::Blow(0)));
    let open = doors(&[(DOOR, DoorState::Open, false)]);
    assert_eq!(shoved(&mut near, 200, open), Ok(()));
    assert_eq!(near.state(DOOR), Some(DoorState::Open));
    assert_eq!(shoved(&mut t, 200, TickMore::default()), Ok(()));
    assert_eq!(t.now(5), (Some(TimingPhase::Idle), Some(0), false));
}

/// As `portas` mudam o estado, cada uma por quem está no Tick da Ação nela; o `barulho` é de quem a fecha depressa, e ele e o
/// `no_vao` só falam de porta que se fechou neste Tick.
#[test]
fn the_doors_change() {
    let (open, shut) = (DoorState::Open, DoorState::Closed);
    let after = |t: &Table, more: TickMore| {
        let mut t = t.clone();
        t.take(&t.closing(more)).map(|()| t)
    };
    let state = |t: &Table, wall| t.board.doors().get(wall).map(|d| (d.state, d.revealed));
    let refused = |t: &Table, more: TickMore| {
        let what = format!("{more:?}");
        // só o `apply`: a leitura do texto já recusa a lista fora de ordem
        let mut board = t.board.clone();
        let got = apply(&mut board, &t.map, &t.closing(more)[0]);
        assert_eq!(got, Err(ApplyError::Mismatch), "{what}");
        assert_eq!(board, t.board);
    };
    // a 3 na secreta e a 5 na comum, no Tick da Ação
    let both = |what: DoorUse, opened: bool| {
        let mut t = Table::new(Mode::Pgr);
        if opened {
            t.open_unseen(SECRET);
            t.open_unseen(DOOR);
        }
        t.begin(3, SECRET, what);
        t.begin(5, DOOR, what);
        if what != DoorUse::Slam {
            // no Preparo, a porta não muda
            let to = if opened { shut } else { open };
            refused(&t, doors(&[(DOOR, to, false)]));
            t.close(TickMore::default());
        }
        t
    };
    let t = both(DoorUse::Open, false);
    let one = after(&t, doors(&[(SECRET, open, false), (DOOR, open, false)]));
    let one = one.unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(state(&one, SECRET), Some((open, false)));
    assert_eq!(state(&one, DOOR), Some((open, false)));
    let shown = after(&t, doors(&[(SECRET, open, true)]));
    let shown = shown.unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(state(&shown, SECRET), Some((open, true)));
    // ninguém mais age nela
    refused(&one, doors(&[(DOOR, shut, false)]));
    refused(&Table::new(Mode::Pgr), doors(&[(DOOR, open, false)]));
    for list in [
        // não muda, não é abertura, é janela, não existe, revela a que não é secreta
        vec![(DOOR, shut, false)],
        vec![(0, open, false)],
        vec![(WINDOW, open, false)],
        vec![(99, open, false)],
        vec![(DOOR, open, true)],
        vec![(DOOR, open, false), (SECRET, open, false)],
        vec![(DOOR, open, false), (DOOR, shut, false)],
    ] {
        refused(&t, doors(&list));
    }
    // aberta por outra pessoa antes, já não muda; e a já revelada não se revela de novo
    let mut late = t.clone();
    late.master(DOOR, DoorAction::Open);
    refused(&late, doors(&[(DOOR, open, false)]));
    // e quem a abre não a fecha
    refused(&late, doors(&[(DOOR, shut, false)]));
    let mut known = t.clone();
    known.master(SECRET, DoorAction::Reveal);
    refused(&known, doors(&[(SECRET, open, true)]));
    let with = |list: &[(usize, DoorState, bool)], noise, in_gap| TickMore {
        noise,
        in_gap,
        ..doors(list)
    };
    // a que abriu neste Tick não fez barulho, e a fechada não se revela
    refused(&t, with(&[(DOOR, open, false)], vec![(DOOR, 5)], vec![]));
    let shuts = [(DOOR, shut, false)];
    let t = both(DoorUse::Slam, true);
    refused(&t, doors(&[(SECRET, shut, true)]));
    let got = after(&t, with(&shuts, vec![(DOOR, 5)], vec![(DOOR, 1)]));
    assert_eq!(got.map(|t| state(&t, DOOR)), Ok(Some((shut, false))));
    for (list, noise, in_gap) in [
        (&shuts[..0], vec![(DOOR, 5)], vec![]),
        (&shuts[..0], vec![], vec![(DOOR, 5)]),
        (&shuts[..], vec![(SECRET, 3)], vec![]),
        (&shuts[..], vec![], vec![(SECRET, 5)]),
        // de quem age noutra porta, de quem não age, e do que não existe
        (&shuts[..], vec![(DOOR, 3)], vec![]),
        (&shuts[..], vec![(DOOR, 1)], vec![]),
        (&shuts[..], vec![(DOOR, 99)], vec![]),
        (&shuts[..], vec![], vec![(DOOR, 99)]),
    ] {
        refused(&t, with(list, noise, in_gap));
    }
    // fechar devagar não faz barulho
    let slow = both(DoorUse::Close, true);
    assert!(after(&slow, doors(&shuts)).is_ok());
    refused(&slow, with(&shuts, vec![(DOOR, 5)], vec![]));
    // quem age não salta
    let mut events = t.closing(doors(&shuts));
    let mut board = t.board.clone();
    if let EventKind::TickClosed { drops, .. } = &mut events[0].kind {
        drops.push((5, fell()));
    }
    let got = apply(&mut board, &t.map, &events[0]);
    assert_eq!(got, Err(ApplyError::Mismatch));
}

fn fell() -> JumpDown {
    JumpDown {
        segment: 0,
        edge: p(450, 650),
        land: p(450, 650),
        height: 100,
    }
}

/// Quem já está ao alcance começa na hora, pelo evento de declarar: a Preparação é o Tick de agora. O `apply` confere a porta,
/// a régua, o alcance e a peça livre.
#[test]
fn who_is_at_the_door_starts_now() {
    let mut t = Table::new(Mode::Pgr);
    let events = t.begin(5, DOOR, DoorUse::Open);
    assert_eq!(events.len(), 1);
    assert_eq!(t.board.clock().tick(), 1);
    assert_eq!(t.now(5), (Some(TimingPhase::Windup), Some(-2), true));
    t.close(TickMore::default());
    assert_eq!(t.now(5), (Some(TimingPhase::Blow(0)), Some(-4), true));
    t.close(doors(&[(DOOR, DoorState::Open, false)]));
    assert_eq!(t.now(5), (Some(TimingPhase::Idle), Some(0), false));
    let mut t = Table::new(Mode::Pgr);
    let declare = |piece: u32, wall: usize, what: DoorUse| {
        EventKind::Clock(ClockEvent::Declare {
            piece,
            action: door_action(wall, what),
        })
    };
    // longe da porta e da janela, parede, e o que não existe
    for (piece, wall) in [
        (1, DOOR),
        (5, SECRET),
        (5, WINDOW),
        (5, 0),
        (5, 99),
        (99, DOOR),
    ] {
        let got = t.put(declare(piece, wall, DoorUse::Open));
        assert_eq!(got, Err(ApplyError::Mismatch), "{piece} {wall}");
    }
    // junto à janela, sim
    let mut near = t.clone();
    near.stand(5, WINDOW);
    assert_eq!(near.put(declare(5, WINDOW, DoorUse::Open)), Ok(()));
    // a peça de jogador na secreta que o grupo não conhece
    t.stand(1, SECRET);
    let open = declare(1, SECRET, DoorUse::Open);
    assert_eq!(t.put(open.clone()), Err(ApplyError::Mismatch));
    t.master(SECRET, DoorAction::Reveal);
    assert_eq!(t.put(open.clone()), Ok(()));
    // já ocupada
    assert_eq!(t.put(open), Err(ApplyError::Mismatch));
    // com a ordem de parar, que fica, e com a de andar, que o começo tira: a de parar antes dela é de quem escreve
    let order = |points: &[(i32, i32)]| Intent::Order {
        piece: 5,
        order: Order::GoAlong {
            path: points.iter().map(|&(x, y)| p(x, y)).collect(),
            speed: 100,
            jump: false,
        },
    };
    t.act(&order(&[(300, 650)]));
    let open = declare(5, DOOR, DoorUse::Open);
    let mut halted = t.clone();
    assert_eq!(t.put(open.clone()), Ok(()));
    assert_eq!(t.board.orders().get(5), None);
    halted.act(&order(&[]));
    assert_eq!(halted.put(open), Ok(()));
    assert!(halted.board.orders().get(5).is_some());
    // a régua é a do gesto
    let mut board = Table::new(Mode::Pgr).board;
    let action = Action {
        timing: DoorUse::Slam.timing(),
        ..door_action(DOOR, DoorUse::Open)
    };
    let kind = EventKind::Clock(ClockEvent::Declare { piece: 5, action });
    let seq = board.seq() + 1;
    let got = apply(&mut board, &room(), &Event { v: 1, seq, kind });
    assert_eq!(got, Err(ApplyError::Mismatch));
}

/// O que a tela pergunta antes do gesto: a peça já alcança a porta, e pode usá-la.
#[test]
fn the_screen_asks_if_the_piece_reaches() {
    let mut t = Table::new(Mode::Pgr);
    let at = |t: &Table, piece, wall| {
        let pos = t.board.pieces().get(piece).map_or(p(0, 0), |q| q.pos);
        reaches_door(&t.board, &t.map, (piece, pos), wall)
    };
    // de outro lugar, sem sair do dela
    assert!(reaches_door(&t.board, &t.map, (1, p(550, 650)), DOOR));
    assert!(!reaches_door(&t.board, &t.map, (5, p(200, 650)), DOOR));
    assert!(at(&t, 5, DOOR) && !at(&t, 1, DOOR) && !at(&t, 99, DOOR));
    for wall in [0, SECRET, WINDOW, 99] {
        assert!(!at(&t, 5, wall), "{wall}");
    }
    t.stand(5, WINDOW);
    assert!(at(&t, 5, WINDOW));
    for (piece, y) in [(1, 200), (3, 850)] {
        t.stand(piece, SECRET);
        assert_eq!(at(&t, piece, SECRET), piece == 3);
        t.act(&Intent::Reposition {
            piece,
            to: p(800, y),
        });
    }
    t.master(SECRET, DoorAction::Reveal);
    t.stand(1, SECRET);
    assert!(at(&t, 1, SECRET));
}

/// Só a porta tem ação sem Preparo: o relógio recusa a Corrida com a régua de fechar depressa.
#[test]
fn only_the_door_has_no_windup() {
    let mut clock = Table::new(Mode::Pgr).board.clock().clone();
    let action = Action {
        timing: DoorUse::Slam.timing(),
        kind: ActionKind::Run,
    };
    let got = clock.apply(ClockEvent::Declare { piece: 5, action });
    assert_eq!(got, Err(ClockRefusal::DoorByOrder));
}

/// A porta alcançada é a de onde a peça termina o Tick.
#[test]
fn the_reach_is_from_where_it_ends() {
    let mut t = Table::new(Mode::Pgr);
    // a 1 chega andando; a 5 está longe da janela e da secreta, e sai do alcance da porta
    assert_eq!(t.give(1, using(DOOR, DoorUse::Open, &[(450, 700)])), Ok(()));
    let mut near = t.clone();
    near.close(users(&[1]));
    assert_eq!(near.now(1).0, Some(TimingPhase::Windup));
    let mut away = Table::new(Mode::Pgr);
    away.stand(1, DOOR);
    let order = using(DOOR, DoorUse::Open, &[(850, 650)]);
    assert_eq!(away.give(1, order), Ok(()));
    let events = away.closing(users(&[1]));
    assert_eq!(away.take(&events), Err(ApplyError::Mismatch));
}

/// Tirada do alcance no Preparo, a peça perde a ação; no Tick da Ação, ou se continua ao alcance, não.
#[test]
fn out_of_reach_the_action_is_lost() {
    let to = |x: i32, y: i32| Intent::Reposition {
        piece: 5,
        to: p(x, y),
    };
    let mut t = Table::new(Mode::Pgr);
    t.begin(5, DOOR, DoorUse::Open);
    t.act(&to(450, 660));
    assert!(t.now(5).2);
    let mut blow = t.clone();
    t.act(&to(200, 650));
    assert_eq!(t.now(5), (Some(TimingPhase::Idle), Some(0), false));
    blow.close(TickMore::default());
    let mut walked = blow.clone();
    blow.act(&to(200, 650));
    assert_eq!(blow.now(5).0, Some(TimingPhase::Blow(0)));
    blow.close(doors(&[(DOOR, DoorState::Open, false)]));
    // a que anda pelo evento `movida` também
    let moved = EventKind::Moved {
        piece: 5,
        path: vec![p(450, 660), p(200, 660)],
        cost: 250_000,
        hold: None,
    };
    assert_eq!(walked.put(moved.clone()), Ok(()));
    assert!(walked.now(5).2);
    let mut t = Table::new(Mode::Pgr);
    t.begin(5, DOOR, DoorUse::Open);
    t.act(&to(450, 660));
    assert_eq!(t.put(moved), Ok(()));
    assert!(!t.now(5).2);
}

/// A queda no Preparo cancela a ação. No Tick da Ação a porta muda, e a peça entra na Recuperação da queda; o ataque cai como
/// sempre.
#[test]
fn the_fall_in_the_tick_of_the_action() {
    let fall = Intent::Fall { piece: 5, rest: 3 };
    let mut t = Table::new(Mode::Pgr);
    t.begin(5, DOOR, DoorUse::Open);
    let mut blow = t.clone();
    t.act(&fall);
    assert_eq!(t.now(5), (Some(TimingPhase::FallRest), Some(0), false));
    blow.close(TickMore::default());
    blow.act(&fall);
    assert_eq!(blow.now(5), (Some(TimingPhase::Blow(0)), Some(-4), true));
    let bytes = blow.board.encode().unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(Board::read(&bytes, &blow.map).as_ref(), Ok(&blow.board));
    blow.close(doors(&[(DOOR, DoorState::Open, false)]));
    // o Tick da queda foi o da Ação; sobram dois
    for _ in 0..2 {
        assert_eq!(blow.now(5), (Some(TimingPhase::FallRest), Some(0), false));
        blow.close(TickMore::default());
    }
    assert_eq!(blow.now(5).0, Some(TimingPhase::Idle));
    let mut t = Table::new(Mode::Pgr);
    let strike = intent_from_json(
        r#"{"v":1,"tipo":"declarar","peca":5,"acao":{"regua":[1,1,1],"tipo":"ataque","investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false}}"#,
    );
    t.act(&strike.unwrap_or_else(|w| bad(&w.to_string())));
    t.close(TickMore::default());
    assert_eq!(t.now(5).0, Some(TimingPhase::Blow(0)));
    t.act(&fall);
    assert_eq!(t.now(5), (Some(TimingPhase::FallRest), Some(0), false));
}

/// A ordem de usar de quem já está à porta não tem caminho. Quem não pode começar neste Tick, como quem caiu, a guarda, e o
/// Tick fecha.
#[test]
fn the_order_without_a_path_waits() {
    let mut t = Table::new(Mode::Pgr);
    let order = using(DOOR, DoorUse::Open, &[]);
    assert_eq!(t.give(5, order.clone()), Ok(()));
    t.act(&Intent::Fall { piece: 5, rest: 3 });
    for _ in 0..2 {
        let events = t.act(&Intent::CloseTick);
        let EventKind::TickClosed { more, .. } = &events[0].kind else {
            return bad("tick");
        };
        assert_eq!(
            more.going,
            [Going::Same {
                piece: 5,
                passed: 0
            }]
        );
        assert_eq!(t.board.orders().get(5), Some(&order));
    }
    t.close(users(&[5]));
    assert_eq!(t.now(5).0, Some(TimingPhase::Windup));
}

/// O Desfazer do Tick devolve a porta, a ordem e a peça livre; e o histórico refeito dá o mesmo estado.
#[test]
fn undoing_brings_the_door_back() {
    let mut t = Table::new(Mode::Pgr);
    t.begin(5, DOOR, DoorUse::Open);
    t.close(TickMore::default());
    t.stand(1, DOOR);
    assert_eq!(t.give(1, using(DOOR, DoorUse::Slam, &[])), Ok(()));
    let before = t.board.clone();
    let more = TickMore {
        users: vec![1],
        ..doors(&[(DOOR, DoorState::Open, false)])
    };
    t.close(more);
    let again = replay(&t.base, &t.map, &t.log).unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(again, t.board);
    let last = t.board.seq();
    let (_, back) = undo(&t.base, &t.map, Role::Master, &t.log, last, None)
        .unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(back.doors(), before.doors());
    assert_eq!(back.orders(), before.orders());
    assert_eq!(back.clock(), before.clock());
}

/// O instantâneo com a ordem e com a ação vai e volta, na versão 3. Trocado o que não serve, é recusado inteiro.
#[test]
fn the_snapshot_keeps_the_door() {
    for what in [DoorUse::Open, DoorUse::Close, DoorUse::Slam] {
        let mut t = Table::new(Mode::Pgr);
        t.at_door(5, DOOR, what);
        t.at_door(3, SECRET, what);
        assert_eq!(
            t.give(1, using(DOOR, what, &[(450, 650), (450, 640)])),
            Ok(())
        );
        let bytes = t.board.encode().unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(bytes.get(3), Some(&3));
        assert_eq!(Board::read(&bytes, &t.map).as_ref(), Ok(&t.board));
        // cada byte trocado por qualquer outro ou é recusado, ou dá outro estado que se grava igual
        for at in 4..bytes.len() {
            for value in [0, 1, 2, 3, 4, 5, 9, 127] {
                let mut other = bytes.clone();
                other[at] = value;
                if let Ok(b) = Board::decode(&other) {
                    assert_eq!(b.encode().as_ref(), Ok(&other), "{at} {value}");
                }
            }
        }
    }
    // com o mapa, a ordem e a ação numa janela são recusadas, e as da peça de jogador numa secreta que o grupo não conhece
    for piece in [1, 5] {
        let mut acting = Table::new(Mode::Pgr);
        acting.begin(piece, DOOR, DoorUse::Open);
        let mut ordered = Table::new(Mode::Pgr);
        let order = using(DOOR, DoorUse::Open, &[]);
        assert_eq!(ordered.give(piece, order), Ok(()));
        // o tipo e o uso antes do muro da ação; o tipo antes do muro da ordem
        let of_action = |w: &[u8]| matches!(w, [1, 3, _, 1, 1, 0, 1, 0, 3]);
        let bytes = [&acting, &ordered].map(|t| {
            let bytes = t.board.encode();
            bytes.unwrap_or_else(|w| bad(&w.to_string()))
        });
        let at = [
            bytes[0].windows(9).position(of_action).map(|k| k + 8),
            bytes[1]
                .windows(3)
                .rposition(|w| w == [4, 3, 0])
                .map(|k| k + 1),
        ];
        for (bytes, at) in bytes.iter().zip(at) {
            for (wall, fits) in [(DOOR, true), (SECRET, piece == 5), (WINDOW, true)] {
                let mut other = bytes.clone();
                other[at.unwrap_or_else(|| bad("muro"))] = u8::try_from(wall).unwrap_or(0);
                assert!(Board::decode(&other).is_ok());
                let got = Board::read(&other, &room()).err();
                assert_eq!(
                    got,
                    (!fits).then_some(BoardError::Invalid),
                    "{piece} {wall}"
                );
            }
        }
    }
    // a ordem ou a ação numa porta que o mapa não tem
    let mut t = Table::new(Mode::Pgr);
    assert_eq!(t.give(5, using(DOOR, DoorUse::Open, &[])), Ok(()));
    let bytes = t.board.encode().unwrap_or_else(|w| bad(&w.to_string()));
    // o tipo 4, o muro e o que se faz
    let at = bytes.windows(4).rposition(|w| w == [4, 3, 0, 0]);
    let mut other = bytes;
    other[at.unwrap_or_else(|| bad("ordem")) + 1] = 0;
    assert_eq!(Board::decode(&other).err(), Some(BoardError::Invalid));
    // e a ação: o tipo 3, o uso, a régua, o Tick em que começou, nenhuma pausa, e o muro
    let mut t = Table::new(Mode::Pgr);
    t.at_door(5, DOOR, DoorUse::Open);
    let mut bytes = t.board.encode().unwrap_or_else(|w| bad(&w.to_string()));
    let action = |w: &[u8]| matches!(w, [1, 3, _, 1, 1, 0, 2, 0, 3]);
    let at = bytes.windows(9).position(action);
    let at = at.unwrap_or_else(|| bad("ação")) + 8;
    for (wall, fits) in [(SECRET, true), (0, false)] {
        bytes[at] = u8::try_from(wall).unwrap_or(0);
        assert_eq!(Board::decode(&bytes).is_ok(), fits, "{wall}");
    }
}

fn tick_with(rest: &str) -> String {
    format!(
        r#"{{"v":1,"seq":1,"tipo":"tick","tick":1,"posicoes":[],"recusas":[],"saltos":[]{rest}}}"#
    )
}

/// A escrita canônica de cada campo, na ordem do formato.
#[test]
fn the_fields_go_and_come_back() {
    let full = tick_with(
        r#","seguem":[[2,0]],"usam":[1,5],"portas":[[1,"aberta",true],[3,"fechada",false]],"barulho":[[3,5]],"no_vao":[[3,9]]"#,
    );
    let event = event_from_json(&full).unwrap_or_else(|e| bad(&e.to_string()));
    let EventKind::TickClosed { more, .. } = &event.kind else {
        return bad("tick");
    };
    assert_eq!(more.users, [1, 5]);
    let (open, shut) = (DoorState::Open, DoorState::Closed);
    assert_eq!(more.doors, [(1, open, true), (3, shut, false)]);
    assert_eq!((&more.noise, &more.in_gap), (&vec![(3, 5)], &vec![(3, 9)]));
    assert_eq!(event_to_json(&event).as_ref(), Ok(&full));
    // os números de peça trocam, e o `usam` volta à ordem; os muros ficam
    let EventKind::TickClosed { more, .. } = renumber_kind(&event.kind, &|n| 100 - n) else {
        return bad("tick");
    };
    assert_eq!(more.users, [95, 99]);
    assert_eq!((more.noise, more.in_gap), (vec![(3, 95)], vec![(3, 91)]));
    // a narração do jogador não os aceita
    for field in [
        r#""usam":[1]"#,
        r#""portas":[[1,"aberta",true]]"#,
        r#""barulho":[[3,5]]"#,
        r#""no_vao":[[3,9]]"#,
    ] {
        let text = format!(
            r#"{{"v":1,"tipo":"diferenca","audiencia":"jogadores","diferenca":[],"narracao":[{{"tipo":"tick","tick":1,"recusas":[],"saltos":[],{field}}}]}}"#
        );
        let got = batch_from_json(&text);
        assert!(matches!(got, Err(WireError::UnknownField(_))), "{got:?}");
    }
}

/// A leitura estrita das listas.
#[test]
fn the_malformed_is_refused() {
    let read =
        |key: &str, list: &str| event_from_json(&tick_with(&format!(r#","{key}":{list}"#))).err();
    let list = |n: usize, one: &dyn Fn(usize) -> String| {
        format!("[{}]", (0..n).map(one).collect::<Vec<_>>().join(","))
    };
    let door = |k: usize| format!(r#"[{k},"aberta",false]"#);
    let pair = |k: usize| format!("[{k},1]");
    assert_eq!(read("usam", &list(1024, &|k| k.to_string())), None);
    assert_eq!(read("portas", &list(200, &door)), None);
    assert_eq!(read("barulho", &list(200, &pair)), None);
    let (value, range, kind) = (
        WireError::BadValue,
        WireError::OutOfRange,
        WireError::WrongType,
    );
    for key in ["usam", "portas", "barulho", "no_vao"] {
        assert_eq!(read(key, "[]"), Some(value(key)));
        assert_eq!(read(key, "null"), Some(kind(key)));
        assert_eq!(read(key, r#"["x"]"#), Some(kind(key)));
    }
    for (key, list, want) in [
        ("usam", "[2,1]".to_owned(), value("usam")),
        ("usam", "[1,1]".to_owned(), value("usam")),
        ("usam", "[-1]".to_owned(), range("usam")),
        ("usam", list(1025, &|k| k.to_string()), range("usam")),
        ("portas", r#"[[1,"aberta"]]"#.to_owned(), value("portas")),
        ("portas", r#"[[1,"aberta",0]]"#.to_owned(), value("portas")),
        (
            "portas",
            r#"[[1,"meio",false]]"#.to_owned(),
            value("portas"),
        ),
        (
            "portas",
            r#"[[2,"aberta",false],[1,"aberta",false]]"#.to_owned(),
            value("portas"),
        ),
        (
            "portas",
            r#"[[1,"aberta",false],[1,"fechada",false]]"#.to_owned(),
            value("portas"),
        ),
        ("portas", list(201, &door), range("portas")),
        ("barulho", "[[1]]".to_owned(), value("barulho")),
        ("barulho", "[[1,2,3]]".to_owned(), value("barulho")),
        ("barulho", "[[1,2],[1,3]]".to_owned(), value("barulho")),
        ("no_vao", list(201, &pair), range("no_vao")),
    ] {
        assert_eq!(read(key, &list), Some(want), "{key} {list:.60}");
    }
}

/// A ordem e a ação no texto: a régua da porta é uma só para cada uso, e as outras ações seguem pedindo o Preparo.
#[test]
fn the_order_and_the_action_in_text() {
    let order = |body: &str| {
        intent_from_json(&format!(
            r#"{{"v":1,"tipo":"ordem","peca":1,"ordem":{body}}}"#
        ))
    };
    let good = r#"{"tipo":"usar","muro":3,"acao":"fechar_depressa","pontos":[[1,2]],"passo":200}"#;
    let want = Intent::Order {
        piece: 1,
        order: using(3, DoorUse::Slam, &[(1, 2)]),
    };
    assert_eq!(order(good), Ok(want));
    for bad_one in [
        r#"{"tipo":"usar","muro":3,"acao":"revelar","pontos":[],"passo":200}"#,
        r#"{"tipo":"usar","acao":"abrir","pontos":[],"passo":200}"#,
        r#"{"tipo":"usar","muro":3,"pontos":[],"passo":200}"#,
        r#"{"tipo":"usar","muro":-1,"acao":"abrir","pontos":[],"passo":200}"#,
        r#"{"tipo":"usar","muro":3,"acao":"abrir","pontos":[],"passo":200,"salto":false}"#,
        r#"{"tipo":"caminho","muro":3,"pontos":[],"passo":200,"salto":false}"#,
    ] {
        assert!(order(bad_one).is_err(), "{bad_one}");
    }
    let action = |body: &str| {
        intent_from_json(&format!(
            r#"{{"v":1,"tipo":"declarar","peca":1,"acao":{body}}}"#
        ))
    };
    for (text, what) in [
        (
            r#"{"regua":[1,1,0],"tipo":"porta","muro":3,"acao":"abrir"}"#,
            DoorUse::Open,
        ),
        (
            r#"{"regua":[1,1,0],"tipo":"porta","muro":3,"acao":"fechar"}"#,
            DoorUse::Close,
        ),
        (
            r#"{"regua":[0,1,0],"tipo":"porta","muro":3,"acao":"fechar_depressa"}"#,
            DoorUse::Slam,
        ),
    ] {
        let want = Intent::Declare {
            piece: 1,
            action: door_action(3, what),
        };
        assert_eq!(action(text), Ok(want), "{text}");
    }
    let strike = r#""investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false"#;
    for bad_one in [
        r#"{"regua":[0,1,0],"tipo":"porta","muro":3,"acao":"abrir"}"#.to_owned(),
        r#"{"regua":[1,1,0],"tipo":"porta","muro":3,"acao":"fechar_depressa"}"#.to_owned(),
        r#"{"regua":[1,1,1],"tipo":"porta","muro":3,"acao":"abrir"}"#.to_owned(),
        r#"{"regua":[2,1,0],"tipo":"porta","muro":3,"acao":"abrir"}"#.to_owned(),
        r#"{"regua":[1,1,0],"tipo":"porta","acao":"abrir"}"#.to_owned(),
        format!(r#"{{"regua":[1,1,0],"tipo":"porta","muro":3,"acao":"abrir",{strike}}}"#),
        format!(r#"{{"regua":[0,1,0],"tipo":"ataque",{strike}}}"#),
        format!(r#"{{"regua":[0,1,0],"tipo":"corrida",{strike}}}"#),
        format!(r#"{{"regua":[1,1,0],"tipo":"ataque","muro":3,{strike}}}"#),
    ] {
        assert!(action(&bad_one).is_err(), "{bad_one}");
    }
}

/// O grupo vê a porta comum no número do mapa dele, na ordem, na ação e na narração.
#[test]
fn the_known_door_goes_with_its_number() {
    let (players, origin) = Table::new(Mode::Pgr).board.doors().players_map(&room());
    let number = origin.iter().position(|from| from[..] == [DOOR]);
    let number = number.unwrap_or_else(|| bad("porta"));
    assert_ne!(number, DOOR);
    assert!(players.openings().iter().any(|o| o.wall() == number));
    for piece in [1, 3] {
        let mut t = Table::new(Mode::Pgr);
        t.stand(piece, DOOR);
        let before = t.view(None);
        assert_eq!(
            t.give(piece, using(DOOR, DoorUse::Open, &[(550, 650)])),
            Ok(())
        );
        let events = &t.log[t.log.len() - 1..];
        let (batch, seen) = filter(Some(&before), &t.board, &t.map, Audience::Players, events);
        let own = |v: &View| {
            let q = v.pieces.iter().find(|q| q.piece == piece);
            q.and_then(|q| q.own.clone()).unwrap_or_else(|| bad("dono"))
        };
        let order = using(number, DoorUse::Open, &[(550, 650)]);
        assert_eq!(own(&seen).order.as_ref(), Some(&order));
        let Some(ViewBatch::Diff { narration, .. }) = batch else {
            return bad("lote");
        };
        assert_eq!(narration, [EventKind::Ordered { piece, order }]);
        t.close(users(&[piece]));
        let view = t.view(Some(&seen));
        assert_eq!(own(&view).order, None);
        assert_eq!(own(&view).phase, Some(TimingPhase::Windup));
        let text = view_to_json(&view).unwrap_or_else(|w| bad(&w.to_string()));
        assert!(text.contains(&format!(r#""tipo":"porta","muro":{number},"acao":"abrir""#)));
        assert_eq!(view_from_json(&text).as_ref(), Ok(&view));
    }
}

/// O que o grupo recebe: o lote e a vista, em texto também.
fn sent(
    before: &View,
    t: &Table,
    events: &[Event],
) -> (Option<ViewBatch>, View, Result<String, WireError>) {
    let (batch, view) = filter(Some(before), &t.board, &t.map, Audience::Players, events);
    let text = view_to_json(&view);
    (batch, view, text)
}

/// O que o Mestre faz com a aliada que está na secreta, quando ela tem ação em curso.
#[derive(Debug, Clone, Copy)]
enum Step {
    Close,
    GiveUp,
    Dropped,
    Delay,
    Fall,
    Walk(i32, i32),
    /// O Mestre manda a aliada parar.
    Stop,
    /// O Mestre põe a aliada noutro lugar: ao alcance da secreta, ou não.
    Put(bool),
    /// O Tick fecha com a aliada ao alcance da secreta, ou não: a empurraram.
    Shove(bool),
    /// A aliada livre começa outra vez, sem ordem.
    Begin(DoorUse),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => Just(Step::Close),
        1 => Just(Step::GiveUp),
        1 => Just(Step::Dropped),
        1 => Just(Step::Delay),
        1 => Just(Step::Fall),
        2 => (60..440_i32, 60..940_i32).prop_map(|(x, y)| Step::Walk(x, y)),
        2 => Just(Step::Stop),
        1 => any::<bool>().prop_map(Step::Put),
        1 => any::<bool>().prop_map(Step::Shove),
        2 => prop::sample::select(vec![DoorUse::Open, DoorUse::Close, DoorUse::Slam]).prop_map(Step::Begin),
    ]
}

proptest! {
    /// A aliada que mostra as intenções abre ou fecha uma secreta que o grupo não conhece, ou não faz nada: o grupo recebe
    /// o mesmo nos dois mundos, na vista, no lote e na narração, durante a ação, na interrupção e depois dela. E a prévia
    /// e a recusa de uma ordem do jogador que mire a aliada são as mesmas.
    #[test]
    fn the_secret_in_two_worlds(
        mode in prop_oneof![Just(Mode::Pgr), Just(Mode::Simplified)],
        what in prop_oneof![Just(DoorUse::Open), Just(DoorUse::Close), Just(DoorUse::Slam)],
        ran in any::<bool>(),
        steps in prop::collection::vec(step(), 1..9),
        opens in any::<bool>(),
        now in any::<bool>(),
    ) {
        let mut a = Table::new(mode);
        if what != DoorUse::Open {
            a.open_unseen(SECRET);
        }
        if ran {
            // a Corrida que ela parou deixa a Defesa que vale até a próxima ação
            let action = Action {
                timing: centelha_grid::timing::MOVEMENT_TIMING,
                kind: ActionKind::Run,
            };
            a.act(&Intent::Declare { piece: 3, action });
            a.close(TickMore::default());
            a.act(&Intent::GiveUp { piece: 3 });
            a.close(TickMore::default());
        }
        let mut b = a.clone();
        let mut view = a.view(None);
        let order = using(SECRET, what, &[(450, 450)]);
        let first = if now {
            [a.begin(3, SECRET, what), Vec::new()]
        } else {
            prop_assert_eq!(a.give(3, order), Ok(()));
            prop_assert_eq!(sent(&view, &a, &a.log[a.log.len() - 1..]).0, None);
            [a.close(users(&[3])), b.close(TickMore::default())]
        };
        let [got, want] = [sent(&view, &a, &first[0]), sent(&view, &b, &first[1])];
        prop_assert_eq!(&got, &want);
        view = got.1;
        prop_assert!(a.board.clock().action(3).is_some());
        for step in steps {
            let acting = a.board.clock().action(3).is_some();
            let phase = a.board.clock().phase(3);
            let only = |a: &mut Table, intent: &Intent| {
                let allowed = validate(&a.board, &a.map, Role::Master, intent).is_ok();
                if acting && allowed { a.act(intent) } else { Vec::new() }
            };
            let (ea, eb) = match step {
                Step::Close => {
                    // no Tick da Ação, a porta muda sem o grupo ver
                    let used = a.board.clock().action(3).and_then(|x| match x.kind {
                        ActionKind::Door { what, .. } => what.state(),
                        _ => None,
                    });
                    let state = used.unwrap_or(DoorState::Open);
                    let changes = a.board.doors().get(SECRET).is_some_and(|d| d.state != state);
                    let turns = changes && acting && matches!(phase, Some(TimingPhase::Blow(_)));
                    let more = if turns && opens { doors(&[(SECRET, state, false)]) } else { TickMore::default() };
                    (a.close(more), b.close(TickMore::default()))
                }
                Step::GiveUp => (only(&mut a, &Intent::GiveUp { piece: 3 }), Vec::new()),
                Step::Dropped => (only(&mut a, &Intent::Dropped { piece: 3 }), Vec::new()),
                Step::Delay => (only(&mut a, &Intent::Delay { piece: 3, ticks: 1 }), Vec::new()),
                Step::Fall => {
                    let fall = Intent::Fall { piece: 3, rest: 2 };
                    (a.act(&fall), b.act(&fall))
                }
                Step::Walk(x, y) => {
                    let order = Order::GoTo { dest: p(x, y), speed: 90, jump: false };
                    let walk = Intent::Order { piece: 1, order };
                    (a.act(&walk), b.act(&walk))
                }
                Step::Stop => {
                    let order = Order::GoAlong { path: Vec::new(), speed: 0, jump: false };
                    let stop = Intent::Order { piece: 3, order };
                    (a.act(&stop), b.act(&stop))
                }
                Step::Put(near) => {
                    let to = if near { p(550, 450) } else { p(700, 450) };
                    let put = Intent::Reposition { piece: 3, to };
                    (a.act(&put), b.act(&put))
                }
                Step::Shove(near) => {
                    let to = if near { p(550, 450) } else { p(700, 450) };
                    let events = [&a, &b].map(|t| t.shoving(3, to, TickMore::default()));
                    prop_assert_eq!(a.take(&events[0]), Ok(()));
                    prop_assert_eq!(b.take(&events[1]), Ok(()));
                    if acting && phase == Some(TimingPhase::Windup) {
                        prop_assert_eq!(a.board.clock().action(3).is_some(), near);
                    }
                    let [ea, eb] = events;
                    (ea, eb)
                }
                Step::Begin(what) => {
                    let action = door_action(SECRET, what);
                    let begun = a.put(EventKind::Clock(ClockEvent::Declare { piece: 3, action })).is_ok();
                    let from = a.log.len() - usize::from(begun);
                    (a.log[from..].to_vec(), Vec::new())
                }
            };
            let [got, want] = [sent(&view, &a, &ea), sent(&view, &b, &eb)];
            prop_assert_eq!(&got, &want, "{:?}", step);
            view = got.1;
            // fora de hora, a que está na secreta não age: a dívida dela correria noutro Tick
            if a.board.clock().action(3).is_some() {
                let route = vec![p(450, 450), p(400, 450)];
                let dodge = Intent::OffBeatMove { piece: 3, route, expect: p(450, 450), area: true };
                prop_assert!(validate(&a.board, &a.map, Role::Master, &dodge).is_err());
                let what = OffBeat::AreaDodge { cm: 50 };
                let dodge = EventKind::Clock(ClockEvent::OffBeat { piece: 3, what });
                prop_assert_eq!(a.clone().put(dodge), Err(ApplyError::Mismatch));
            }
            for order in [Order::Approach { target: 3, speed: 100, jump: false }, Order::Follow { target: 3, speed: 100 }] {
                let chase = Intent::Order { piece: 1, order };
                let asked = |t: &Table| validate(&t.board, &t.map, Role::Player(7), &chase)
                    .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
                prop_assert_eq!(asked(&a), asked(&b));
                let guess = |t: &Table| {
                    let (players, _) = t.board.doors().players_map(&t.map);
                    preview(&t.view(None), &players, Role::Player(7), &chase)
                };
                prop_assert_eq!(guess(&a), guess(&b));
            }
        }
    }
}

/// A ordem dada a uma aliada que está na secreta não aparece, e a recusa do passo dela não é narrada: qualquer das duas
/// contaria que ela está ocupada. O Mestre a vê no `tick`.
#[test]
fn the_busy_ally_says_nothing() {
    let order = Order::GoTo {
        dest: p(300, 450),
        speed: 100,
        jump: false,
    };
    // as recusas do `tick`, e as da narração
    let refused = |wall: usize| {
        let mut t = Table::new(Mode::Pgr);
        t.at_door(3, wall, DoorUse::Open);
        let before = t.view(None);
        assert_eq!(t.give(3, order.clone()), Ok(()));
        let (batch, view, _) = sent(&before, &t, &t.log[t.log.len() - 1..]);
        assert_eq!(batch.is_some(), wall == DOOR);
        let events = t.act(&Intent::CloseTick);
        let of = |kinds: Vec<EventKind>| match kinds.into_iter().next() {
            Some(EventKind::TickClosed { refused, .. }) => refused,
            _ => bad("tick"),
        };
        let Some(ViewBatch::Diff { narration, .. }) = sent(&view, &t, &events).0 else {
            return bad("lote");
        };
        let master = events.into_iter().map(|e| e.kind).collect();
        [of(master), of(narration)]
    };
    let one = vec![(3, MoveRefusal::Door)];
    assert_eq!(refused(SECRET), [one.clone(), vec![]]);
    // na porta que o grupo conhece, vai
    assert_eq!(refused(DOOR), [one.clone(), one]);
}

/// Numa porta conhecida a ação é como as outras: a Defesa da ação anterior acaba, e quem desiste não ataca no mesmo Tick.
/// Numa secreta que o grupo não conhece, o tempo fica como estava.
#[test]
fn the_known_door_counts_as_an_action() {
    let run = Action {
        timing: centelha_grid::timing::MOVEMENT_TIMING,
        kind: ActionKind::Run,
    };
    let after = |wall: usize| {
        let mut t = Table::new(Mode::Pgr);
        t.act(&Intent::Declare {
            piece: 3,
            action: run,
        });
        t.close(TickMore::default());
        t.close(TickMore::default());
        t.act(&Intent::GiveUp { piece: 3 });
        t.close(TickMore::default());
        let carried = t.board.clock().guard(3);
        assert!(carried < Some(0), "{carried:?}");
        t.at_door(3, wall, DoorUse::Open);
        t.act(&Intent::GiveUp { piece: 3 });
        let guard = t.board.clock().guard(3);
        let strike = intent_from_json(
            r#"{"v":1,"tipo":"declarar","peca":3,"acao":{"regua":[1,1,1],"tipo":"ataque","investida":false,"saltando":false,"guarda_outra_mao":false,"dupla":false,"distancia":false,"recarga":false}}"#,
        );
        let strike = strike.unwrap_or_else(|w| bad(&w.to_string()));
        let refused = validate(&t.board, &t.map, Role::Master, &strike).err();
        (guard == carried, guard, refused.map(|r| refusal_code(&r)))
    };
    let known = after(DOOR);
    assert_eq!((known.0, known.1), (false, Some(0)));
    assert!(known.2.is_some());
    let secret = after(SECRET);
    assert_eq!((secret.0, secret.2), (true, None));
}

/// A ordem de parar dada à aliada que está na secreta aparece, como apareceria com um muro comum no lugar dela; e a ação que
/// começa na hora só se narra na porta que o grupo conhece, com o número dela.
#[test]
fn the_stop_shows_and_the_start_does_not() {
    let stop = Order::GoAlong {
        path: Vec::new(),
        speed: 0,
        jump: false,
    };
    for wall in [SECRET, DOOR] {
        let mut t = Table::new(Mode::Pgr);
        t.stand(3, wall);
        let before = t.view(None);
        let events = t.begin(3, wall, DoorUse::Open);
        let (batch, view, _) = sent(&before, &t, &events);
        if wall == SECRET {
            assert_eq!((batch, &view), (None, &before));
        } else {
            let (_, origin) = t.board.doors().players_map(&t.map);
            let number = origin.iter().position(|from| from[..] == [DOOR]);
            let action = door_action(number.unwrap_or_else(|| bad("porta")), DoorUse::Open);
            let Some(ViewBatch::Diff { narration, .. }) = batch else {
                return bad("lote");
            };
            let told = EventKind::Clock(ClockEvent::Declare { piece: 3, action });
            assert_eq!(narration, [told]);
        }
        let events = t.act(&Intent::Order {
            piece: 3,
            order: stop.clone(),
        });
        let (batch, view, _) = sent(&view, &t, &events);
        let own = view.pieces.iter().find(|q| q.piece == 3);
        let order = own.and_then(|q| q.own.as_ref()?.order.clone());
        assert_eq!(order.as_ref(), Some(&stop));
        assert!(batch.is_some());
    }
}

/// Revelada a secreta no meio da ação, a aliada passa a aparecer com ela, no número novo do muro; e a interrupção de quem
/// está numa porta conhecida vai à narração.
#[test]
fn revealed_in_the_middle_it_shows() {
    let mut t = Table::new(Mode::Pgr);
    t.at_door(3, SECRET, DoorUse::Open);
    let running = |v: &View| {
        let q = v.pieces.iter().find(|q| q.piece == 3);
        let own = q.and_then(|q| q.own.clone()).unwrap_or_else(|| bad("dono"));
        let text = view_to_json(v).unwrap_or_else(|w| bad(&w.to_string()));
        (own.phase, text.contains(r#""tipo":"porta","muro":"#))
    };
    let before = t.view(None);
    assert_eq!(running(&before), (Some(TimingPhase::Idle), false));
    let events = t.act(&Intent::Door {
        piece: None,
        wall: SECRET,
        action: DoorAction::Reveal,
    });
    let (_, seen, text) = sent(&before, &t, &events);
    assert_eq!(running(&seen), (Some(TimingPhase::Windup), true));
    let (_, origin) = t.board.doors().players_map(&t.map);
    let number = origin.iter().position(|from| from[..] == [SECRET]);
    let number = number.unwrap_or_else(|| bad("porta"));
    let text = text.unwrap_or_else(|w| bad(&w.to_string()));
    assert!(text.contains(&format!(r#""tipo":"porta","muro":{number},"acao":"abrir""#)));
    let events = t.act(&Intent::GiveUp { piece: 3 });
    let Some(ViewBatch::Diff { narration, .. }) = sent(&seen, &t, &events).0 else {
        return bad("lote");
    };
    assert_eq!(narration.len(), 1);
    assert_ne!(hash_text(&t.board), hash_text(&t.base));
}

// O que as intenções e o fechamento escrevem.

fn gesture(piece: u32, wall: usize, action: DoorAction) -> Intent {
    Intent::Door {
        piece: Some(piece),
        wall,
        action,
    }
}

fn use_it(piece: u32, wall: usize, what: DoorUse, points: &[(i32, i32)]) -> Intent {
    Intent::Order {
        piece,
        order: using(wall, what, points),
    }
}

fn walk(piece: u32, points: &[(i32, i32)]) -> Intent {
    Intent::Order {
        piece,
        order: Order::GoAlong {
            path: points.iter().map(|&(x, y)| p(x, y)).collect(),
            speed: 200,
            jump: false,
        },
    }
}

impl Table {
    /// Fecha o Tick como o motor manda, e devolve o que ele escreveu da porta.
    fn tick(&mut self) -> TickMore {
        let events = self.act(&Intent::CloseTick);
        match events.into_iter().next().map(|e| e.kind) {
            Some(EventKind::TickClosed { more, .. }) => TickMore {
                paths: Vec::new(),
                ..more
            },
            _ => bad("tick"),
        }
    }

    fn put_at(&mut self, piece: u32, x: i32, y: i32) {
        self.act(&Intent::Reposition { piece, to: p(x, y) });
    }

    fn code(&self, role: Role, intent: &Intent) -> Option<String> {
        let got = validate(&self.board, &self.map, role, intent);
        got.err().map(|r| refusal_code(&r).to_string())
    }
}

/// Ao alcance, a ação começa na hora, pela ordem de usar e pelo gesto simples da porta, e a porta muda no fechamento do
/// Tick da Ação. Quem tinha ordem de andar para antes, na mesma intenção, e o Desfazer dos dois devolve a ordem.
#[test]
fn at_the_door_it_starts_now() {
    let shut = EventKind::Clock(ClockEvent::Declare {
        piece: 5,
        action: door_action(DOOR, DoorUse::Open),
    });
    let kinds = |e: &[Event]| e.iter().map(|e| e.kind.clone()).collect::<Vec<_>>();
    for ask in [
        gesture(5, DOOR, DoorAction::Open),
        use_it(5, DOOR, DoorUse::Open, &[]),
        use_it(5, DOOR, DoorUse::Open, &[(300, 650)]),
    ] {
        let mut t = Table::new(Mode::Pgr);
        assert_eq!(kinds(&t.act(&ask)), std::slice::from_ref(&shut));
        assert_eq!(t.tick(), TickMore::default());
        assert_eq!(t.state(DOOR), Some(DoorState::Closed));
        assert_eq!(t.tick(), doors(&[(DOOR, DoorState::Open, false)]));
        assert_eq!(t.now(5), (Some(TimingPhase::Idle), Some(0), false));

        let mut t = Table::new(Mode::Pgr);
        t.act(&walk(5, &[(300, 650)]));
        let before = t.board.clone();
        let events = t.act(&ask);
        let [stop, start] = events.as_slice() else {
            return bad("dois eventos");
        };
        assert!(
            matches!(&stop.kind, EventKind::Ordered { piece: 5, order: Order::GoAlong { path, .. } } if path.is_empty())
        );
        assert_eq!(start.kind, shut);
        assert!(starts_after(&stop.kind, &start.kind));
        assert!(!starts_after(&start.kind, &stop.kind));
        let back = |seq, until| undo(&t.base, &t.map, Role::Master, &t.log, seq, until);
        let (gone, undone) =
            back(stop.seq, Some(start.seq)).unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(gone.len(), 2);
        assert_eq!(
            (undone.orders(), undone.clock()),
            (before.orders(), before.clock())
        );
        // só para esse par
        let other = t.log[t.log.len() - 3].seq;
        assert!(back(other, Some(start.seq)).is_err());
        // já parada, só começa
        let mut t = Table::new(Mode::Pgr);
        t.act(&walk(5, &[]));
        assert_eq!(kinds(&t.act(&ask)), std::slice::from_ref(&shut));
    }
}

/// A ordem de parar de uma peça e a ação de outra não se desfazem juntas.
#[test]
fn only_the_same_piece_is_undone_together() {
    let mut t = Table::new(Mode::Pgr);
    t.stand(1, DOOR);
    let stop = t.act(&walk(1, &[]))[0].seq;
    let start = t.act(&gesture(5, DOOR, DoorAction::Open))[0].seq;
    assert!(undo(&t.base, &t.map, Role::Master, &t.log, stop, Some(start)).is_err());
    // nem a de parar com outra ação, nem a de andar com a da porta
    let ordered = |i: &Intent| match i {
        Intent::Order { piece, order } => EventKind::Ordered {
            piece: *piece,
            order: order.clone(),
        },
        _ => bad("ordem"),
    };
    let declare = |action| EventKind::Clock(ClockEvent::Declare { piece: 1, action });
    let run = Action {
        timing: centelha_grid::timing::MOVEMENT_TIMING,
        kind: ActionKind::Run,
    };
    let door = declare(door_action(DOOR, DoorUse::Open));
    let (halt, go) = (ordered(&walk(1, &[])), ordered(&walk(1, &[(300, 650)])));
    assert!(starts_after(&halt, &door));
    assert!(!starts_after(&halt, &declare(run)));
    assert!(!starts_after(&go, &door));
}

/// A porta que só o Mestre abre: a peça de jogador não a usa, nem pela mão do Mestre; a do Mestre usa.
#[test]
fn the_door_of_the_master() {
    let mut t = Table::with(room_opened_by("mestre"), Mode::Pgr);
    t.stand(1, DOOR);
    for ask in [
        use_it(1, DOOR, DoorUse::Open, &[]),
        gesture(1, DOOR, DoorAction::Open),
    ] {
        let code = t.code(Role::Master, &ask);
        assert_eq!(code.as_deref(), Some("porta_so_o_mestre_abre"));
    }
    t.act(&gesture(5, DOOR, DoorAction::Open));
    t.tick();
    assert_eq!(t.tick(), doors(&[(DOOR, DoorState::Open, false)]));
}

/// No meio de outra ação. No Preparo, em que se anda, a ordem fica para quando a peça estiver livre; no Golpe, recusa como
/// a de andar.
#[test]
fn in_the_middle_of_another_action() {
    let mut t = Table::new(Mode::Pgr);
    let action = Action {
        timing: Timing::new(1, 1, 1).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    };
    t.act(&Intent::Declare { piece: 5, action });
    let ask = gesture(5, DOOR, DoorAction::Open);
    let events = t.act(&ask);
    let order = Order::Use {
        wall: DOOR,
        what: DoorUse::Open,
        path: Vec::new(),
        speed: 250,
    };
    assert_eq!(events[0].kind, EventKind::Ordered { piece: 5, order });
    assert_eq!(events.len(), 1);
    t.tick();
    let walks = t.code(Role::Master, &walk(5, &[(300, 650)]));
    assert!(walks.is_some());
    assert_eq!(t.code(Role::Master, &ask), walks);
    assert!(t.board.orders().get(5).is_some());
}

/// Quem chega à porta andando no Preparo de outra ação, no fim do caminho, guarda a ordem, e abre a porta depois.
#[test]
fn it_arrives_in_the_windup_and_waits() {
    let mut t = Table::new(Mode::Pgr);
    let action = Action {
        timing: Timing::new(2, 1, 1).unwrap_or_else(|_| bad("régua")),
        kind: ActionKind::Strike {
            charge: false,
            jumping: false,
            off_hand_guard: false,
            dual: false,
            ranged: false,
            reload: false,
        },
    };
    t.put_at(5, 380, 650);
    t.act(&Intent::Declare { piece: 5, action });
    t.act(&use_it(5, DOOR, DoorUse::Open, &[(400, 650), (440, 650)]));
    let mut ticks = 0;
    while t.state(DOOR) == Some(DoorState::Closed) {
        t.tick();
        ticks += 1;
        assert!(ticks < 12);
    }
    assert_eq!(t.board.pieces().get(5).map(|q| q.pos), Some(p(440, 650)));
    assert!(ticks > 4);
}

/// Quem fica livre no próprio Tick que fecha, à porta com a ordem, começa a ação no seguinte.
#[test]
fn the_real_tick_starts_who_gets_free() {
    let mut t = Table::new(Mode::Pgr);
    t.act(&Intent::Fall { piece: 5, rest: 1 });
    assert_eq!(t.give(5, using(DOOR, DoorUse::Open, &[])), Ok(()));
    assert_eq!(t.now(5).0, Some(TimingPhase::FallRest));
    assert_eq!(t.tick(), users(&[5]));
    assert_eq!(t.now(5), (Some(TimingPhase::Windup), Some(-2), true));
}

/// Sai da área, no Tick da Ação, andando 120 cm sem sair do lugar. Dá 120 cm de passo pago neste Tick.
fn dodge(piece: u32, x: i32, y: i32) -> Intent {
    let (here, there) = (p(x, y), p(x, y + 30));
    Intent::OffBeatMove {
        piece,
        route: vec![here, there, here, there, here],
        expect: here,
        area: true,
    }
}

/// Com o passo pago, quem está no Tick da Ação anda, mas não salta: a ordem com salto recusa, e o salto da que já estivesse
/// lá não conta. O Tick fecha, e a porta muda. No Preparo não há passo pago, e o salto que estivesse lá também não conta.
#[test]
fn who_is_at_the_door_does_not_jump() {
    let mut t = Table::with(cliff(), Mode::Pgr);
    t.put_at(5, 430, 650);
    let order = |jump| Order::GoAlong {
        path: vec![p(300, 650)],
        speed: 250,
        jump,
    };
    let go = |jump| Intent::Order {
        piece: 5,
        order: order(jump),
    };
    // livre, ela salta
    let mut free = t.clone();
    free.act(&go(true));
    let events = free.act(&Intent::CloseTick);
    assert!(matches!(&events[0].kind, EventKind::TickClosed { drops, .. } if drops.len() == 1));
    t.act(&gesture(5, DOOR, DoorAction::Open));
    assert_eq!(t.give(5, order(true)), Ok(()));
    assert!(t.code(Role::Master, &dodge(5, 430, 650)).is_some());
    let no = Some("passo_porta");
    assert_eq!(t.code(Role::Master, &go(true)).as_deref(), no);
    t.tick();
    assert_eq!(t.now(5).0, Some(TimingPhase::Blow(0)));
    t.act(&dodge(5, 430, 650));
    assert_eq!(t.code(Role::Master, &go(true)).as_deref(), no);
    assert_eq!(t.code(Role::Master, &go(false)), None);
    // a ordem com salto que ficou de antes ainda está lá
    assert_eq!(t.board.orders().get(5), Some(&order(true)));
    let events = t.act(&Intent::CloseTick);
    let EventKind::TickClosed { drops, more, .. } = &events[0].kind else {
        return bad("tick");
    };
    assert_eq!(drops, &[]);
    assert_eq!(more.doors, [(DOOR, DoorState::Open, false)]);
}

/// O que não gasta Ticks: o Mestre pelo controle dele, a peça fora da luta. E o gesto simples de longe recusa,
/// como fora da luta.
#[test]
fn what_costs_no_ticks() {
    let mut t = Table::new(Mode::Pgr);
    let changed = |e: &[Event]| {
        matches!(
            e,
            [Event {
                kind: EventKind::Door { .. },
                ..
            }]
        )
    };
    assert!(changed(&t.master(DOOR, DoorAction::Open)));
    t.act(&Intent::Place {
        piece: 8,
        body: body(550, 650, ME),
    });
    assert!(changed(&t.act(&gesture(8, DOOR, DoorAction::Close))));
    t.put_at(8, 550, 850);
    assert!(changed(&t.act(&gesture(8, WINDOW, DoorAction::Open))));
    assert!(changed(&t.master(WINDOW, DoorAction::Close)));
    let far = gesture(1, DOOR, DoorAction::Open);
    assert_eq!(t.code(Role::Master, &far).as_deref(), Some("nao_alcanca"));
}

/// O chão atrás da porta fechada não muda nada: a pergunta da tela, o gesto fora da luta e a ordem na luta dão a mesma
/// resposta em cada ponto, e a mesma que sem desnível.
#[test]
fn the_floor_behind_the_door_says_nothing() {
    let answers = |behind: Option<i32>| {
        let region = behind.map_or(String::new(), |z| {
            format!(
                r#", {{"tipo": "piso", "altura": {z}, "pontos": [[500, 0], [1000, 0], [1000, 1000], [500, 1000]]}}"#
            )
        });
        // no mapa do jogador a porta é a 1
        let player = Role::Player(7);
        (380..=465)
            .map(|x| {
                let mut t = Table::with(room_with("todos", &region, false), Mode::Pgr);
                t.put_at(5, 300, 200);
                t.act(&Intent::Place {
                    piece: 8,
                    body: body(x, 650, ME),
                });
                // a 8 está fora da luta; a 1, no mesmo lugar, dentro
                let asked = reaches_door(&t.board, &t.map, (8, p(x, 650)), DOOR);
                let gesture = t.code(player, &gesture(8, 1, DoorAction::Open));
                assert_eq!(gesture, (!asked).then(|| "nao_alcanca".to_string()), "{x}");
                t.act(&Intent::Remove { piece: 8 });
                t.put_at(1, x, 650);
                let order = validate(&t.board, &t.map, player, &use_it(1, 1, DoorUse::Open, &[]))
                    .map(|e| e.into_iter().map(|e| e.kind).collect::<Vec<_>>());
                let starts = order.as_ref().is_ok_and(|k| {
                    matches!(k.as_slice(), [EventKind::Clock(ClockEvent::Declare { .. })])
                });
                assert_eq!(starts, asked, "{x}: {order:?}");
                (asked, order)
            })
            .collect::<Vec<_>>()
    };
    let plain = answers(None);
    assert_eq!(plain.iter().filter(|a| a.0).count(), 64);
    for z in [0, -150, 60, -250, -300, -400, 300] {
        assert_eq!(answers(Some(z)), plain, "{z}");
    }
}

/// Quem vem de longe anda, e a ação começa no Tick seguinte ao que chegou. A porta muda no Tick da Ação.
#[test]
fn from_afar_it_walks_and_then_starts() {
    for (what, state) in [
        (DoorUse::Open, DoorState::Open),
        (DoorUse::Slam, DoorState::Closed),
    ] {
        let mut t = Table::new(Mode::Pgr);
        t.put_at(5, 200, 200);
        if state == DoorState::Closed {
            t.master(DOOR, DoorAction::Open);
        }
        t.put_at(1, 300, 300);
        t.act(&use_it(1, DOOR, what, &[(300, 500), (450, 650)]));
        let first = t.tick();
        assert_eq!((first.going.len(), first.users.len()), (1, 0));
        let mut ticks = 1;
        while t.board.orders().get(1).is_some() {
            let more = t.tick();
            ticks += 1;
            assert_eq!(more.doors, []);
            if t.board.orders().get(1).is_none() {
                assert_eq!(more, users(&[1]));
            }
        }
        assert!(ticks > 1);
        assert_eq!(t.board.clock().action(1), Some(door_action(DOOR, what)));
        if what == DoorUse::Open {
            assert_eq!(t.tick(), TickMore::default());
        }
        let noise = if what == DoorUse::Slam {
            vec![(DOOR, 1)]
        } else {
            Vec::new()
        };
        assert_eq!(
            t.tick(),
            TickMore {
                noise,
                ..doors(&[(DOOR, state, false)])
            }
        );
        assert_eq!(t.now(1).0, Some(TimingPhase::Idle));
    }
}

/// A porta que já está como a peça queria: ao alcance, a ordem recusa; quem chega depois acaba a ordem sem gastar Ticks; e
/// quem já agia gasta os Ticks, e nada muda. Duas no mesmo Tick a mudam uma vez só.
#[test]
fn the_door_already_done() {
    let mut t = Table::new(Mode::Pgr);
    let near = use_it(5, DOOR, DoorUse::Close, &[]);
    assert_eq!(
        t.code(Role::Master, &near).as_deref(),
        Some("porta_ja_fechada")
    );
    let near = gesture(5, DOOR, DoorAction::Close);
    assert_eq!(
        t.code(Role::Master, &near).as_deref(),
        Some("porta_ja_fechada")
    );
    // a 1 vem de longe abrir a que o Mestre abre no caminho
    t.act(&use_it(1, DOOR, DoorUse::Open, &[(440, 702)]));
    t.act(&gesture(5, DOOR, DoorAction::Open));
    let open = t.master(DOOR, DoorAction::Open);
    assert_eq!(open.len(), 1);
    assert_eq!(t.tick(), TickMore::default());
    assert_eq!(t.now(1), (Some(TimingPhase::Idle), Some(0), false));
    assert_eq!(t.board.orders().get(1), None);
    assert_eq!(t.now(5).0, Some(TimingPhase::Blow(0)));
    assert_eq!(t.tick(), TickMore::default());
    assert_eq!(t.now(5).0, Some(TimingPhase::Idle));
    // e a que se abre no mesmo Tick em que ela chega também já está
    let mut t = Table::new(Mode::Pgr);
    t.act(&gesture(5, DOOR, DoorAction::Open));
    t.tick();
    t.act(&use_it(1, DOOR, DoorUse::Open, &[(440, 702)]));
    assert_eq!(t.tick(), doors(&[(DOOR, DoorState::Open, false)]));
    assert!(!t.now(1).2 && reaches_door(&t.board, &t.map, (1, p(440, 702)), DOOR));
    assert_eq!(t.board.pieces().get(1).map(|q| q.pos), Some(p(440, 702)));
    // duas juntas
    let mut t = Table::new(Mode::Pgr);
    t.stand(1, DOOR);
    for piece in [1, 5] {
        t.act(&gesture(piece, DOOR, DoorAction::Open));
    }
    t.tick();
    assert_eq!(t.tick(), doors(&[(DOOR, DoorState::Open, false)]));
    // aberta, a ordem de abrir recusa de quem está ao alcance; de longe, não diz como ela está
    let near = gesture(5, DOOR, DoorAction::Open);
    assert_eq!(
        t.code(Role::Master, &near).as_deref(),
        Some("porta_ja_aberta")
    );
    let mut far = t.clone();
    far.put_at(5, 200, 200);
    let ask = use_it(5, DOOR, DoorUse::Open, &[(440, 650)]);
    assert_eq!(far.code(Role::Master, &ask), None);
    // e duas a fecham depressa: o barulho é o da primeira
    for piece in [5, 1] {
        t.act(&use_it(piece, DOOR, DoorUse::Slam, &[]));
    }
    let slam = TickMore {
        noise: vec![(DOOR, 1)],
        ..doors(&[(DOOR, DoorState::Closed, false)])
    };
    assert_eq!(t.tick(), slam);
}

/// Quem chega à porta sem estar livre guarda a ordem, e começa quando fica livre.
#[test]
fn the_busy_piece_waits_at_the_door() {
    let mut t = Table::new(Mode::Pgr);
    t.act(&Intent::Fall { piece: 5, rest: 2 });
    assert!(t.now(5).0 != Some(TimingPhase::Idle));
    assert_eq!(
        t.give(5, using(DOOR, DoorUse::Open, &[(430, 650), (440, 650)])),
        Ok(())
    );
    let mut waited = 0;
    while !t.now(5).2 {
        let more = t.tick();
        assert!(t.board.orders().get(5).is_some() || more == users(&[5]));
        waited += 1;
        assert!(waited < 6);
    }
    assert!(waited > 1);
}

/// A peça no vão, ao fechar. A que o grupo vê segura a porta, e quem vai fechá-la já é avisado; a escondida só segura a
/// de quem o grupo não acompanha, e a porta de quem ele acompanha se fecha sobre ela, com o aviso ao Mestre.
#[test]
fn the_piece_in_the_gap() {
    let table = |hidden: bool| {
        let mut t = Table::new(Mode::Pgr);
        t.put_at(5, 200, 200);
        t.master(DOOR, DoorAction::Open);
        let place = |piece, body| {
            if hidden {
                Intent::PlaceHidden { piece, body }
            } else {
                Intent::Place { piece, body }
            }
        };
        t.act(&place(9, body(500, 650, Owner::Master)));
        t
    };
    // quem fecha: a de jogador, a aliada que mostra as intenções, e a do Mestre
    for (piece, shows) in [(1, true), (3, true), (5, false)] {
        for hidden in [false, true] {
            let holds = !hidden || !shows;
            let mut t = table(hidden);
            t.put_at(piece, 440, 650);
            let ask = gesture(piece, DOOR, DoorAction::Close);
            let want = holds.then_some("vao_ocupado");
            assert_eq!(
                t.code(Role::Master, &ask).as_deref(),
                want,
                "{piece} {hidden}"
            );
            // a que entra no vão depois de a ação começar
            let mut late = table(hidden);
            late.put_at(piece, 440, 650);
            late.put_at(9, 700, 650);
            late.act(&ask);
            late.tick();
            late.put_at(9, 500, 650);
            let closed = TickMore {
                in_gap: vec![(DOOR, 9)],
                ..doors(&[(DOOR, DoorState::Closed, false)])
            };
            let more = late.tick();
            assert_eq!(more, if holds { TickMore::default() } else { closed });
            assert_eq!(late.now(piece).0, Some(TimingPhase::Idle));
        }
    }
    // o que vale é onde ela está no fim do Tick da Ação: a que entra nele segura, e a que sai, não
    for (from, to, held) in [(600, 500, true), (500, 700, false)] {
        let mut t = table(false);
        t.put_at(1, 440, 650);
        t.put_at(9, 700, 650);
        t.act(&Intent::Initiative {
            rolls: vec![(9, 12, 0)],
        });
        t.act(&gesture(1, DOOR, DoorAction::Close));
        t.tick();
        t.put_at(9, from, 650);
        t.act(&walk(9, &[(to, 650)]));
        t.tick();
        let open = t.state(DOOR) == Some(DoorState::Open);
        assert_eq!(open, held, "{from} {to}");
    }
    // a aliada que não mostra as intenções é como as outras do Mestre
    let mut t = table(true);
    t.act(&Intent::Ally {
        piece: 3,
        shows_intents: false,
    });
    t.put_at(3, 440, 650);
    let ask = gesture(3, DOOR, DoorAction::Close);
    assert_eq!(t.code(Role::Master, &ask).as_deref(), Some("vao_ocupado"));
    // duas escondidas no vão: o aviso é da de menor número
    let mut t = table(true);
    t.act(&Intent::Remove { piece: 9 });
    for (piece, y) in [(10, 626), (9, 674)] {
        let small = Piece {
            radius: 20,
            ..body(500, y, Owner::Master)
        };
        t.act(&Intent::PlaceHidden { piece, body: small });
    }
    t.put_at(1, 440, 650);
    t.act(&gesture(1, DOOR, DoorAction::Close));
    t.tick();
    assert_eq!(t.tick().in_gap, [(DOOR, 9)]);
    // o enxame conta com 1 cm, seja qual for o raio do indivíduo: a vista não o traz, e a resposta não o conta
    for (x, held) in [(507, false), (506, false), (505, true)] {
        let mut t = table(false);
        t.act(&Intent::Remove { piece: 9 });
        t.put_at(1, 440, 650);
        let [thin, wide] = [1, 8].map(|each| {
            let mut t = t.clone();
            let swarm = Piece {
                swarm: Some(each),
                ..body(x, 650, Owner::Master)
            };
            t.act(&Intent::Place {
                piece: 11,
                body: swarm,
            });
            t
        });
        let view = thin.view(None);
        assert_eq!(view, wide.view(None));
        let mine = gesture(1, 1, DoorAction::Close);
        let (players, _) = t.board.doors().players_map(&t.map);
        let here = preview(&view, &players, Role::Player(7), &mine);
        assert_eq!(here.is_err(), held, "{x}");
        for mut t in [thin, wide] {
            assert_eq!(t.code(Role::Player(7), &mine).is_some(), held, "{x}");
            if !held {
                t.act(&gesture(1, DOOR, DoorAction::Close));
                t.tick();
                assert_eq!(t.tick().doors.len(), 1);
            }
        }
    }
    // a do jogador e a prévia dele dão a mesma recusa
    let mut t = table(false);
    t.put_at(1, 440, 650);
    let mine = gesture(1, 1, DoorAction::Close);
    let (players, _) = t.board.doors().players_map(&t.map);
    assert_eq!(
        t.code(Role::Player(7), &mine).as_deref(),
        Some("vao_ocupado")
    );
    let here = preview(&t.view(None), &players, Role::Player(7), &mine);
    assert_eq!(
        here.err().map(|r| refusal_code(&r)).as_deref(),
        Some("vao_ocupado")
    );
    // de longe a ordem vale: até lá, ela pode sair
    t.put_at(1, 300, 700);
    let far = use_it(1, DOOR, DoorUse::Close, &[(440, 650)]);
    assert_eq!(t.code(Role::Master, &far), None);
    // para abrir, o vão não conta: a porta que o Mestre fechou sobre a que o grupo vê se abre
    let mut t = table(false);
    t.master(DOOR, DoorAction::Close);
    t.put_at(1, 440, 650);
    let open = gesture(1, DOOR, DoorAction::Open);
    assert_eq!(t.code(Role::Master, &open), None);
    // e a fechada sobre a escondida também
    let mut t = table(true);
    t.master(DOOR, DoorAction::Close);
    t.put_at(1, 440, 650);
    t.act(&gesture(1, DOOR, DoorAction::Open));
    t.tick();
    assert_eq!(t.tick(), doors(&[(DOOR, DoorState::Open, false)]));
    // a encostada na porta não está no vão: 25 de raio e 5 de meia espessura
    let mut t = table(false);
    t.put_at(9, 530, 650);
    t.put_at(1, 440, 650);
    let close = gesture(1, DOOR, DoorAction::Close);
    assert_eq!(t.code(Role::Master, &close), None);
    t.put_at(9, 529, 650);
    assert_eq!(t.code(Role::Master, &close).as_deref(), Some("vao_ocupado"));
}

/// A do Mestre que abre uma secreta à vista de uma peça de jogador a revela; sem ninguém do grupo por perto, não.
#[test]
fn the_secret_opened_in_sight_is_revealed() {
    for near in [true, false] {
        let mut t = Table::new(Mode::Pgr);
        t.act(&Intent::Unally { piece: 3 });
        t.put_at(3, 550, 450);
        if near {
            t.put_at(1, 400, 450);
        } else {
            t.act(&Intent::Remove { piece: 1 });
        }
        t.act(&gesture(3, SECRET, DoorAction::Open));
        t.tick();
        assert_eq!(t.tick(), doors(&[(SECRET, DoorState::Open, near)]));
    }
}

/// O que se vê através de uma secreta aberta que o grupo não conhece não revela a outra, atrás dela: para ele a primeira é
/// muro. Conhecida a primeira, revela. No gesto do Mestre e na ação da peça.
#[test]
fn the_secret_behind_a_secret() {
    for (open, known, by_piece) in [
        (true, false, false),
        (true, false, true),
        (true, true, false),
        (true, true, true),
        (false, false, false),
        (false, false, true),
    ] {
        let mut t = Table::with(two_rooms(), Mode::Pgr);
        t.act(&Intent::Unally { piece: 3 });
        t.put_at(1, 300, 450);
        t.put_at(5, 750, 450);
        if open {
            t.open_unseen(SECRET);
        }
        if known {
            t.master(SECRET, DoorAction::Reveal);
        }
        if by_piece {
            t.act(&gesture(5, BEHIND, DoorAction::Open));
            t.tick();
            t.tick();
        } else {
            t.master(BEHIND, DoorAction::Open);
        }
        assert_eq!(t.state(BEHIND), Some(DoorState::Open));
        let revealed = t.board.doors().get(BEHIND).map(|d| d.revealed);
        assert_eq!(revealed, Some(known), "{open} {by_piece}");
    }
}

/// A aliada tem uma ordem que o grupo não vê, e o Mestre a manda abrir a porta comum ao lado: sai só o começo da ação, como
/// se ela não tivesse ordem nenhuma. O Desfazer devolve a ordem. A que ele via ganha a de parar.
#[test]
fn the_hidden_order_ends_without_a_word() {
    let across = Order::GoAlong {
        path: vec![p(400, 450), p(600, 450)],
        speed: 200,
        jump: false,
    };
    let after = Order::Approach {
        target: 9,
        speed: 200,
        jump: false,
    };
    let seen = Order::GoTo {
        dest: p(300, 700),
        speed: 200,
        jump: false,
    };
    let mut b = Table::new(Mode::Pgr);
    b.put_at(5, 200, 200);
    b.put_at(3, 440, 685);
    b.act(&Intent::PlaceHidden {
        piece: 9,
        body: body(700, 300, Owner::Master),
    });
    let ask = gesture(3, DOOR, DoorAction::Open);
    let secret = using(SECRET, DoorUse::Open, &[(450, 450)]);
    for (order, hidden) in [(secret, true), (across, true), (after, true), (seen, false)] {
        let mut a = b.clone();
        assert_eq!(a.give(3, order.clone()), Ok(()));
        let view = b.view(None);
        assert_eq!(a.view(None) == view, hidden, "{order:?}");
        let events = a.act(&ask);
        assert_eq!(events.len(), if hidden { 1 } else { 2 }, "{order:?}");
        if hidden {
            let mut b = b.clone();
            let plain = b.act(&ask);
            assert_eq!(sent(&view, &a, &events), sent(&view, &b, &plain));
            assert_eq!(a.board.orders().get(3), None);
            let last = events[0].seq;
            let (_, back) = undo(&a.base, &a.map, Role::Master, &a.log, last, None)
                .unwrap_or_else(|w| bad(&w.to_string()));
            assert_eq!(back.orders().get(3), Some(&order));
        }
    }
}

/// Um golpe da aliada.
fn strike(piece: u32) -> Intent {
    let kind = ActionKind::Strike {
        charge: false,
        jumping: false,
        off_hand_guard: false,
        dual: false,
        ranged: false,
        reload: false,
    };
    let timing = Timing::new(1, 1, 1).unwrap_or_else(|_| bad("régua"));
    Intent::Declare {
        piece,
        action: Action { timing, kind },
    }
}

/// No mesmo Tick, a aliada desiste de uma ação à vista, começa uma numa secreta e desiste dela: ela continua sem poder atacar
/// neste Tick, como se não tivesse mexido na secreta.
#[test]
fn giving_up_the_secret_keeps_the_other() {
    let mut t = Table::new(Mode::Pgr);
    t.act(&strike(3));
    t.act(&Intent::GiveUp { piece: 3 });
    let code = t.code(Role::Master, &strike(3));
    assert!(code.is_some());
    let before = (t.view(None), t.board.clock().clone());
    t.act(&gesture(3, SECRET, DoorAction::Open));
    t.act(&Intent::GiveUp { piece: 3 });
    assert_eq!((t.view(None), t.board.clock().clone()), before);
    assert_eq!(t.code(Role::Master, &strike(3)), code);
}

/// A ordem de parar só se desfaz com a ação da porta que vem logo depois dela: com um evento já desfeito no meio, não.
#[test]
fn only_the_next_is_undone_together() {
    let mut t = Table::new(Mode::Pgr);
    let stop = t.act(&walk(5, &[]))[0].seq;
    let mut near = t.clone();
    let middle = t.act(&walk(1, &[(200, 700)]))[0].seq;
    let undone = undo(&t.base, &t.map, Role::Master, &t.log, middle, None);
    let (gone, back) = undone.unwrap_or_else(|w| bad(&w.to_string()));
    t.log.extend(gone);
    t.board = back;
    for (t, fits) in [(&mut t, false), (&mut near, true)] {
        let start = t.act(&gesture(5, DOOR, DoorAction::Open))[0].seq;
        let got = undo(&t.base, &t.map, Role::Master, &t.log, stop, Some(start));
        assert_eq!(got.is_ok(), fits);
        assert!(undo(&t.base, &t.map, Role::Master, &t.log, start, None).is_ok());
    }
}

/// O Desfazer do Tick da Ação devolve a porta e o relógio; o do Tick em que ela chegou, a ordem.
#[test]
fn undoing_the_real_ticks() {
    let mut t = Table::new(Mode::Pgr);
    t.act(&use_it(1, DOOR, DoorUse::Open, &[(440, 702)]));
    for _ in 0..3 {
        let before = t.board.clone();
        let events = t.act(&Intent::CloseTick);
        assert_eq!(events.len(), 1);
        let (_, back) = undo(&t.base, &t.map, Role::Master, &t.log, events[0].seq, None)
            .unwrap_or_else(|w| bad(&w.to_string()));
        assert_eq!(back.doors(), before.doors());
        assert_eq!(back.clock(), before.clock());
        assert_eq!(back.orders(), before.orders());
        assert_eq!(back.pieces(), before.pieces());
    }
    assert_eq!(t.state(DOOR), Some(DoorState::Open));
}

/// Um gesto do sorteio dos dois mundos.
#[derive(Debug, Clone)]
enum Play {
    Tick,
    /// O jogador (`true`) ou a aliada usa a porta comum.
    Use(bool, DoorUse),
    /// Pelo gesto simples.
    Simple(bool, bool),
    GiveUp(bool),
    /// Paga para sair de uma área, no Tick da Ação.
    Dodge(bool),
    /// Anda, com salto ou não.
    Go(bool, i32, bool),
    /// A outra do jogador anda do lado de cá.
    Walk(i32, i32),
    /// A escondida, que só um dos mundos tem, muda de lugar do lado de lá, ou vai para o vão.
    Hidden(i32, i32),
    Gap,
}

fn play() -> impl Strategy<Value = Play> {
    let what = || prop::sample::select(vec![DoorUse::Open, DoorUse::Close, DoorUse::Slam]);
    prop_oneof![
        5 => Just(Play::Tick),
        3 => (any::<bool>(), what()).prop_map(|(a, b)| Play::Use(a, b)),
        2 => any::<(bool, bool)>().prop_map(|(a, b)| Play::Simple(a, b)),
        1 => any::<bool>().prop_map(Play::GiveUp),
        2 => any::<bool>().prop_map(Play::Dodge),
        2 => (any::<bool>(), 200..480_i32, any::<bool>()).prop_map(|(a, x, j)| Play::Go(a, x, j)),
        1 => (60..380_i32, 100..500_i32).prop_map(|(x, y)| Play::Walk(x, y)),
        1 => (560..900_i32, 60..940_i32).prop_map(|(x, y)| Play::Hidden(x, y)),
        2 => Just(Play::Gap),
    ]
}

proptest! {
    /// Uma escondida no vão, atrás da porta ou longe, ou nenhuma: o jogador e a aliada que mostra as intenções abrem,
    /// fecham e fecham depressa, e o grupo recebe o mesmo, da resposta de cada gesto à vista de cada Tick. E todo
    /// fechamento que o motor escreve se aplica, ao vivo e pelo histórico.
    #[test]
    fn the_gap_in_two_worlds(
        mode in prop_oneof![Just(Mode::Pgr), Just(Mode::Simplified)],
        open in any::<bool>(),
        afar in any::<bool>(),
        high in any::<bool>(),
        plays in prop::collection::vec(play(), 1..14),
    ) {
        let mut b = Table::with(if high { cliff() } else { room() }, mode);
        b.put_at(5, 200, 200);
        b.put_at(1, if afar { 300 } else { 440 }, 625);
        b.put_at(3, 440, 685);
        b.act(&Intent::Place { piece: 2, body: body(200, 400, ME) });
        b.act(&Intent::Initiative { rolls: vec![(2, 12, 0)] });
        if open {
            b.master(DOOR, DoorAction::Open);
        }
        let mut a = b.clone();
        a.act(&Intent::PlaceHidden { piece: 9, body: body(700, 650, Owner::Master) });
        let mut view = a.view(None);
        prop_assert_eq!(&view, &b.view(None));
        for play in plays {
            // quem fala, com o número do muro do mapa dele
            let who = |mine: bool| if mine { (Role::Player(7), 1, 1) } else { (Role::Master, 3, DOOR) };
            let (role, ask) = match play {
                Play::Tick => (Role::Master, Intent::CloseTick),
                Play::Use(mine, what) => {
                    let (role, piece, wall) = who(mine);
                    (role, use_it(piece, wall, what, &[(440, if mine { 625 } else { 685 })]))
                }
                Play::Simple(mine, opens) => {
                    let (role, piece, wall) = who(mine);
                    (role, gesture(piece, wall, if opens { DoorAction::Open } else { DoorAction::Close }))
                }
                Play::GiveUp(mine) => {
                    let (role, piece, _) = who(mine);
                    (role, Intent::GiveUp { piece })
                }
                Play::Dodge(mine) => {
                    let (role, piece, _) = who(mine);
                    let at = a.board.pieces().get(piece).map_or(p(0, 0), |q| q.pos);
                    (role, dodge(piece, at.x(), at.y()))
                }
                Play::Go(mine, x, jump) => {
                    let (role, piece, _) = who(mine);
                    let path = vec![p(x, if mine { 600 } else { 710 })];
                    (role, Intent::Order { piece, order: Order::GoAlong { path, speed: 250, jump } })
                }
                Play::Walk(x, y) => (Role::Player(7), walk(2, &[(x, y)])),
                Play::Hidden(x, y) => {
                    let to = Intent::Reposition { piece: 9, to: p(x, y) };
                    if validate(&a.board, &a.map, Role::Master, &to).is_ok() {
                        a.act(&to);
                    }
                    continue;
                }
                Play::Gap => {
                    // só com a porta aberta há vão; a que fica lá continua
                    let to = Intent::Reposition { piece: 9, to: p(500, 650) };
                    if validate(&a.board, &a.map, Role::Master, &to).is_ok() {
                        a.act(&to);
                    }
                    continue;
                }
            };
            let [ra, rb] = [&a, &b].map(|t| validate(&t.board, &t.map, role, &ask));
            prop_assert_eq!(
                ra.as_ref().err().map(refusal_code),
                rb.as_ref().err().map(refusal_code),
                "{:?}", ask
            );
            let (Ok(ea), Ok(eb)) = (ra, rb) else { continue };
            prop_assert_eq!(a.take(&ea), Ok(()));
            prop_assert_eq!(b.take(&eb), Ok(()));
            let [got, want] = [sent(&view, &a, &ea), sent(&view, &b, &eb)];
            prop_assert_eq!(&got, &want, "{:?}", ask);
            view = got.1;
            prop_assert_eq!(a.board.doors(), b.board.doors());
        }
        let again = replay(&a.base, &a.map, &a.log);
        prop_assert_eq!(again.as_ref(), Ok(&a.board));
    }
}

/// O que o Mestre faz com a aliada, no sorteio do que só ele sabe.
#[derive(Debug, Clone, Copy)]
enum Quiet {
    Tick,
    /// Junto das duas portas, ou só da comum.
    Put(bool),
    /// Só num dos mundos: fecha a secreta aberta, ou fica com a ordem de ir até ela.
    Secret(DoorUse),
    /// Usa a porta comum.
    Common(DoorUse),
    Strike,
    GiveUp,
    /// Anda, com uma ordem que o grupo vê.
    Go,
    /// A secreta de trás abre ou fecha: pelo Mestre, ou pela peça dele.
    Behind(bool, bool),
}

fn quiet() -> impl Strategy<Value = Quiet> {
    let shut = prop::sample::select(vec![DoorUse::Close, DoorUse::Slam]);
    let what = prop::sample::select(vec![DoorUse::Open, DoorUse::Close, DoorUse::Slam]);
    prop_oneof![
        3 => Just(Quiet::Tick),
        2 => any::<bool>().prop_map(Quiet::Put),
        4 => shut.prop_map(Quiet::Secret),
        3 => what.prop_map(Quiet::Common),
        2 => Just(Quiet::Strike),
        3 => Just(Quiet::GiveUp),
        1 => Just(Quiet::Go),
        2 => any::<(bool, bool)>().prop_map(|(a, b)| Quiet::Behind(a, b)),
    ]
}

proptest! {
    /// Num mundo há uma secreta aberta que o grupo não conhece, e a aliada mexe nela, tem ordem de ir a ela e desiste dela; no
    /// outro, a secreta está fechada, e ela não faz nada disso. O resto é igual: a porta comum, o golpe, a desistência, e
    /// a segunda secreta, atrás da primeira. O grupo recebe o mesmo, e o Mestre ouve as mesmas recusas.
    #[test]
    fn the_unknown_door_in_two_worlds(
        mode in prop_oneof![Just(Mode::Pgr), Just(Mode::Simplified)],
        steps in prop::collection::vec(quiet(), 1..16),
    ) {
        let mut b = Table::with(two_rooms(), mode);
        b.put_at(1, 300, 450);
        b.put_at(5, 750, 450);
        b.put_at(3, 440, 685);
        let mut a = b.clone();
        a.open_unseen(SECRET);
        let mut view = a.view(None);
        prop_assert_eq!(&view, &b.view(None));
        for step in steps {
            let busy = |t: &Table| t.board.clock().action(3).is_some();
            // ocupada na secreta, só num dos mundos: o Mestre não a manda fazer outra coisa
            let secret = busy(&a) && !busy(&b);
            let asks = match step {
                Quiet::Tick => [Some(Intent::CloseTick), Some(Intent::CloseTick)],
                Quiet::Secret(what) if !busy(&b) && b.board.orders().get(3).is_none() => {
                    let at = a.board.pieces().get(3).map_or(p(0, 0), |q| q.pos);
                    [Some(use_it(3, SECRET, what, &[(at.x(), at.y())])), None]
                }
                Quiet::GiveUp if secret => [Some(Intent::GiveUp { piece: 3 }), None],
                Quiet::Behind(mine, opens) => {
                    let action = if opens { DoorAction::Open } else { DoorAction::Close };
                    let ask = Intent::Door { piece: mine.then_some(5), wall: BEHIND, action };
                    [Some(ask.clone()), Some(ask)]
                }
                _ if secret => continue,
                Quiet::Secret(_) => continue,
                // a ordem da secreta a levaria de volta ao lugar de antes
                Quiet::Put(_) if a.board.orders().get(3) != b.board.orders().get(3) => continue,
                Quiet::Put(both) => {
                    let to = if both { p(460, 550) } else { p(440, 685) };
                    let put = Intent::Reposition { piece: 3, to };
                    [Some(put.clone()), Some(put)]
                }
                Quiet::Common(what) => [(); 2].map(|()| Some(use_it(3, DOOR, what, &[]))),
                Quiet::Strike => [(); 2].map(|()| Some(strike(3))),
                Quiet::GiveUp => [(); 2].map(|()| Some(Intent::GiveUp { piece: 3 })),
                Quiet::Go => [(); 2].map(|()| Some(walk(3, &[(430, 600)]))),
            };
            let alone = asks[1].is_none();
            let mut sides = Vec::new();
            for (t, ask) in [&mut a, &mut b].into_iter().zip(&asks) {
                let got = ask.as_ref().map(|i| validate(&t.board, &t.map, Role::Master, i));
                let (events, why) = match got {
                    Some(Ok(events)) => (events, None),
                    Some(Err(why)) => (Vec::new(), Some(refusal_code(&why))),
                    None => (Vec::new(), None),
                };
                prop_assert_eq!(t.take(&events), Ok(()));
                sides.push((sent(&view, t, &events), why));
            }
            let [got, want] = [&sides[0], &sides[1]];
            prop_assert_eq!(&got.0, &want.0, "{:?}", step);
            prop_assert!(alone || got.1 == want.1, "{:?} {:?} {:?}", step, got.1, want.1);
            view = got.0.1.clone();
        }
        let again = replay(&a.base, &a.map, &a.log);
        prop_assert_eq!(again.as_ref(), Ok(&a.board));
    }
}
