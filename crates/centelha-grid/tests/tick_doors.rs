//! A porta na luta: a ordem de usar, a ação no relógio, e o que o `tick` traz das portas (`usam`, `portas`, `barulho` e
//! `no_vao`). Por enquanto o motor só lê e aplica: nenhuma intenção dá a ordem, e o fechamento não escreve nada disto.
//! Aqui estão a leitura estrita, o que o `apply` recusa, o instantâneo, e a secreta que o jogador não pode descobrir.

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
    apply, replay, undo, validate,
};
use centelha_grid::clock::{Action, ActionKind, ClockEvent, Mode, MoveRefusal, OffBeat, Pace};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::ground::{JumpDown, Support};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::timing::TimingPhase;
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
    let opening = |from: i32, kind: &str, secret: bool| {
        format!(
            r#"{{"de": [500, {from}], "ate": [500, {}], "espessura": 10, "tipo": "{kind}", "estado": "fechada",
            "secreta": {secret}, "quem_abre": "todos"}}"#,
            from + 100
        )
    };
    let wall = |from: i32, to: i32| {
        format!(r#"{{"de": [500, {from}], "ate": [500, {to}], "espessura": 10, "tapa": true}}"#)
    };
    let walls = [
        wall(0, 400),
        opening(400, "porta", true),
        wall(500, 600),
        opening(600, "porta", false),
        wall(700, 800),
        opening(800, "janela", false),
        wall(900, 1000),
    ];
    let text = format!(
        r#"{{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
        "regioes": [{{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}}],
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
        let map = room();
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

    /// Um evento que o motor ainda não escreve.
    fn put(&mut self, kind: EventKind) -> Result<(), ApplyError> {
        let seq = self.board.seq() + 1;
        self.take(&[Event { v: 1, seq, kind }])
    }

    fn give(&mut self, piece: u32, order: Order) -> Result<(), ApplyError> {
        self.put(EventKind::Ordered { piece, order })
    }

    /// O fechamento do Tick, com o que o motor ainda não escreve.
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

    /// A peça já está na porta, e a ação começa no Tick seguinte.
    fn at_door(&mut self, piece: u32, wall: usize, what: DoorUse) {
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
    for _ in 0..4 {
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

/// Ninguém dá a ordem nem declara a ação ainda, e a recusa é a mesma para qualquer muro: a porta secreta, a comum, a parede
/// e o que não existe.
#[test]
fn nobody_gives_it_yet() {
    let t = Table::new(Mode::Pgr);
    let code = |role: Role, intent: &Intent| {
        let got = validate(&t.board, &t.map, role, intent);
        got.err().map(|r| refusal_code(&r))
    };
    for role in [Role::Master, Role::Player(7)] {
        for wall in [SECRET, DOOR, WINDOW, 0, 99] {
            let order = Intent::Order {
                piece: 1,
                order: using(wall, DoorUse::Open, &[(450, 650)]),
            };
            assert_eq!(code(role, &order).as_deref(), Some("ordem_invalida"));
            let declare = Intent::Declare {
                piece: 1,
                action: door_action(wall, DoorUse::Open),
            };
            let want = Some("relogio_porta_pela_ordem");
            assert_eq!(code(role, &declare).as_deref(), want);
        }
    }
    let mut t = t;
    let declared = EventKind::Clock(ClockEvent::Declare {
        piece: 5,
        action: door_action(DOOR, DoorUse::Open),
    });
    assert_eq!(t.put(declared), Err(ApplyError::Mismatch));
}

/// A ordem só serve a uma porta do mapa. A janela não se usa, e a peça de jogador não usa a secreta que o grupo não conhece;
/// revelada, usa.
#[test]
fn the_order_fits_a_door() {
    let mut t = Table::new(Mode::Pgr);
    let order = |wall| using(wall, DoorUse::Open, &[(450, 450)]);
    for piece in [1, 3, 5] {
        for wall in [WINDOW, 0, 99] {
            assert_eq!(t.give(piece, order(wall)), Err(ApplyError::Mismatch));
        }
        assert_eq!(t.give(piece, order(DOOR)), Ok(()));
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
    for piece in [1, 5] {
        let order = using(DOOR, DoorUse::Open, &[(450, 650)]);
        assert_eq!(t.give(piece, order), Ok(()));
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
    let drop = JumpDown {
        segment: 0,
        edge: p(300, 700),
        land: p(300, 700),
        height: 100,
    };
    assert_eq!(raw(&|_, d| d.push((1, drop))), mismatch);
    // quem já está na porta, ou na Recuperação da queda, não começa outra
    let mut busy = t.clone();
    busy.close(users(&[5]));
    let order = using(DOOR, DoorUse::Close, &[(450, 650)]);
    assert_eq!(busy.give(5, order), Ok(()));
    assert_eq!(after(&busy, users(&[5])), Err(ApplyError::Mismatch));
    let mut fallen = t.clone();
    fallen.act(&Intent::Fall { piece: 5, rest: 1 });
    assert_eq!(after(&fallen, users(&[5])), Err(ApplyError::Mismatch));
}

/// As `portas` mudam o estado; o `barulho` e o `no_vao` só falam de porta que se fechou neste Tick.
#[test]
fn the_doors_change() {
    let (open, shut) = (DoorState::Open, DoorState::Closed);
    let t = Table::new(Mode::Pgr);
    let after = |t: &Table, more: TickMore| {
        let mut t = t.clone();
        t.take(&t.closing(more)).map(|()| t)
    };
    let state = |t: &Table, wall| t.board.doors().get(wall).map(|d| (d.state, d.revealed));
    let one = after(&t, doors(&[(SECRET, open, false), (DOOR, open, false)]));
    let one = one.unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(state(&one, SECRET), Some((open, false)));
    assert_eq!(state(&one, DOOR), Some((open, false)));
    let shown = after(&t, doors(&[(SECRET, open, true)]));
    let shown = shown.unwrap_or_else(|w| bad(&w.to_string()));
    assert_eq!(state(&shown, SECRET), Some((open, true)));
    for (from, list) in [
        // não muda, não é abertura, é janela, não existe
        (&t, vec![(DOOR, shut, false)]),
        (&t, vec![(0, open, false)]),
        (&t, vec![(WINDOW, open, false)]),
        (&t, vec![(99, open, false)]),
        // revela a que não é secreta, a que ficou fechada, e a já revelada
        (&t, vec![(DOOR, open, true)]),
        (&one, vec![(SECRET, shut, true)]),
        (&shown, vec![(SECRET, shut, true)]),
    ] {
        let got = after(from, doors(&list)).err();
        assert_eq!(got, Some(ApplyError::Mismatch), "{list:?}");
    }
    let close = |list: Vec<(usize, DoorState, bool)>, noise, in_gap| {
        let more = TickMore {
            noise,
            in_gap,
            ..doors(&list)
        };
        after(&one, more).map(|t| state(&t, DOOR))
    };
    let shuts = vec![(DOOR, shut, false)];
    let got = close(shuts.clone(), vec![(DOOR, 5)], vec![(DOOR, 1)]);
    assert_eq!(got, Ok(Some((shut, false))));
    for (list, noise, in_gap) in [
        (vec![], vec![(DOOR, 5)], vec![]),
        (vec![], vec![], vec![(DOOR, 5)]),
        (shuts.clone(), vec![(SECRET, 5)], vec![]),
        (shuts.clone(), vec![], vec![(SECRET, 5)]),
        (shuts.clone(), vec![(DOOR, 99)], vec![]),
        (shuts, vec![], vec![(DOOR, 99)]),
    ] {
        let got = close(list.clone(), noise.clone(), in_gap.clone());
        assert_eq!(
            got,
            Err(ApplyError::Mismatch),
            "{list:?} {noise:?} {in_gap:?}"
        );
    }
    // a que abriu neste Tick não fez barulho
    let more = TickMore {
        noise: vec![(DOOR, 5)],
        ..doors(&[(DOOR, open, false)])
    };
    assert!(after(&t, more).is_err());
    // fora de ordem ou repetida, pelo `apply`
    for list in [
        vec![(DOOR, open, false), (SECRET, open, false)],
        vec![(DOOR, open, false), (DOOR, shut, false)],
    ] {
        let mut board = t.board.clone();
        let events = t.closing(doors(&list));
        let first = events.first().unwrap_or_else(|| bad("tick"));
        assert!(apply(&mut board, &t.map, first).is_err());
    }
}

/// O Desfazer do Tick devolve a porta, a ordem e a peça livre; e o histórico refeito dá o mesmo estado.
#[test]
fn undoing_brings_the_door_back() {
    let mut t = Table::new(Mode::Pgr);
    let order = using(DOOR, DoorUse::Slam, &[(450, 650)]);
    assert_eq!(t.give(5, order), Ok(()));
    let before = t.board.clone();
    let more = TickMore {
        users: vec![5],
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
        let before = t.view(None);
        assert_eq!(
            t.give(piece, using(DOOR, DoorUse::Open, &[(450, 650)])),
            Ok(())
        );
        let events = &t.log[t.log.len() - 1..];
        let (batch, seen) = filter(Some(&before), &t.board, &t.map, Audience::Players, events);
        let own = |v: &View| {
            let q = v.pieces.iter().find(|q| q.piece == piece);
            q.and_then(|q| q.own.clone()).unwrap_or_else(|| bad("dono"))
        };
        let order = using(number, DoorUse::Open, &[(450, 650)]);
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
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => Just(Step::Close),
        1 => Just(Step::GiveUp),
        1 => Just(Step::Dropped),
        1 => Just(Step::Delay),
        1 => Just(Step::Fall),
        2 => (60..440_i32, 60..940_i32).prop_map(|(x, y)| Step::Walk(x, y)),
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
    ) {
        let mut a = Table::new(mode);
        if what != DoorUse::Open {
            a.close(doors(&[(SECRET, DoorState::Open, false)]));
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
        prop_assert_eq!(a.give(3, order), Ok(()));
        prop_assert_eq!(sent(&view, &a, &a.log[a.log.len() - 1..]).0, None);
        let first = [a.close(users(&[3])), b.close(TickMore::default())];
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
                    let turns = acting && matches!(phase, Some(TimingPhase::Blow(_)));
                    let state = if what == DoorUse::Open { DoorState::Open } else { DoorState::Closed };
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
