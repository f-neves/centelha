//! O refazer: devolve o que o Mestre acabou de desfazer. O que o jogador recebe não depende do que o grupo não vê.

use centelha_grid::board::batch::{ViewBatch, filter};
use centelha_grid::board::view::{Audience, View, project};
use centelha_grid::board::{
    ApplyError, Board, Bump, Event, EventKind, Intent, Owner, Piece, Refusal, Role, apply, history,
    replay, restore, undo, validate, wire,
};
use centelha_grid::clock::{Action, ActionKind, ClockEvent, Mode, Pace};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::{MAX_CYCLE_TICKS, Timing, TimingPhase};
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// A parede em x = 500 com a porta comum (1) e a secreta (2), e o canto do lado do grupo, atrás de um muro que tapa, com a
/// porta 6, que o grupo não vê.
const MAP: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
    "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}], "beiras": [], "muros": [
    {"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
    {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos"},
    {"de": [500, 500], "ate": [500, 600], "espessura": 10, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "todos"},
    {"de": [500, 600], "ate": [500, 1000], "espessura": 10, "tapa": true},
    {"de": [0, 100], "ate": [260, 100], "espessura": 10, "tapa": true},
    {"de": [200, 0], "ate": [200, 10], "espessura": 10, "tapa": true},
    {"de": [200, 10], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos"}]}"#;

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

/// Um gesto feito: os números dos eventos dele, e se é dos que só o segundo mundo tem.
#[derive(Clone)]
struct Done {
    seqs: Vec<u64>,
    extra: bool,
}

/// Um dos dois mundos, com o que o grupo já recebeu dele.
#[derive(Clone)]
struct World {
    base: Board,
    log: Vec<Event>,
    board: Board,
    view: View,
    lots: Vec<String>,
    done: Vec<Done>,
    undone: Vec<Done>,
}

impl World {
    fn new(board: Board, m: &Map) -> Self {
        let view = project(&board, m, Audience::Players, None);
        Self {
            base: board.clone(),
            log: Vec::new(),
            board,
            view,
            lots: Vec::new(),
            done: Vec::new(),
            undone: Vec::new(),
        }
    }

    fn send(&mut self, m: &Map, events: &[Event]) {
        let (lot, view) = filter(Some(&self.view), &self.board, m, Audience::Players, events);
        self.lots
            .extend(lot.map(|b| wire::batch_to_json(&b).unwrap_or_else(|e| bad(&format!("{e}")))));
        self.view = view;
    }

    fn act(&mut self, m: &Map, role: Role, intent: &Intent, extra: bool) -> bool {
        let Ok(events) = validate(&self.board, m, role, intent) else {
            return false;
        };
        for e in &events {
            apply(&mut self.board, m, e).unwrap_or_else(|why| bad(&format!("{why}")));
        }
        self.send(m, &events);
        self.done.push(Done {
            seqs: events.iter().map(|e| e.seq).collect(),
            extra,
        });
        self.log.extend(events);
        self.undone.clear();
        true
    }

    /// Desfaz (ou refaz) o último gesto, um pedido por vez até ele sair (ou voltar) inteiro. Diz se todos os que saíram são
    /// só deste mundo: pôr à vista e esconder logo depois saem juntos.
    fn turn(&mut self, m: &Map, back: bool) -> Option<bool> {
        let take = |w: &mut Self| {
            let (from, to) = if back {
                (&mut w.done, &mut w.undone)
            } else {
                (&mut w.undone, &mut w.done)
            };
            let it = from.pop()?;
            to.push(it.clone());
            Some((it.seqs.len(), it.extra))
        };
        let (mut left, mut extra) = take(self)?;
        while left > 0 {
            let h = history(self.base.seq(), &self.log).unwrap_or_default();
            let list = if back { h.valid } else { h.undone };
            let seq = *list.last()?;
            let ask = (&self.base, m, Role::Master, &self.log[..], seq);
            let got = if back {
                undo(ask.0, ask.1, ask.2, ask.3, ask.4, None)
            } else {
                restore(ask.0, ask.1, ask.2, ask.3, ask.4)
            };
            let (events, board) = got.unwrap_or_else(|why| bad(&format!("{seq}: {why}")));
            self.board = board;
            self.send(m, &events);
            while left < events.len() {
                let more = take(self).unwrap_or_else(|| bad("mexeu em mais do que se fez"));
                left += more.0;
                extra &= more.1;
            }
            left -= events.len();
            self.log.extend(events);
        }
        Some(extra)
    }

    /// Desfaz ou refaz até passar por um gesto que os dois mundos têm.
    fn turn_shared(&mut self, m: &Map, back: bool) -> bool {
        while let Some(extra) = self.turn(m, back) {
            if !extra {
                return true;
            }
        }
        false
    }
}

type Pick = (u8, usize, i32, i32, u8);

fn arb_pick() -> impl Strategy<Value = Pick> {
    (0..29_u8, 0..6_usize, 30..970_i32, 30..970_i32, 0..12_u8)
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

/// O gesto do Mestre numa das peças `ids`.
fn intent_of(b: &Board, ids: &[u32], &(kind, k, x, y, n): &Pick) -> Intent {
    let id = ids[k % ids.len()];
    let other = ids[(k + 1 + usize::from(n)) % ids.len()];
    let at = b.pieces().get(id).map_or(p(x, y), |q| q.pos);
    let near = p(
        (at.x() + x / 5 - 97).clamp(30, 970),
        (at.y() + y / 5 - 97).clamp(30, 970),
    );
    let order = |order| Intent::Order { piece: id, order };
    let wall = [1, 2, 6][usize::from(n) % 3];
    match kind {
        0 | 1 => Intent::Reposition {
            piece: id,
            to: p(x, y),
        },
        2 => Intent::Reposition {
            piece: id,
            to: near,
        },
        3 | 4 => Intent::Move {
            piece: id,
            route: vec![at, near],
            expect: at,
        },
        5 | 6 => Intent::Hide {
            piece: id,
            mark: n % 2 == 0,
        },
        7 | 8 => Intent::Show { piece: id },
        9 => Intent::Remove { piece: id },
        10 => Intent::Place {
            piece: id,
            body: piece(x, y, Owner::Master),
        },
        11 => Intent::PlaceHidden {
            piece: id,
            body: piece(x, y, Owner::Master),
        },
        12 => Intent::Ally {
            piece: id,
            shows_intents: n % 2 == 0,
        },
        13 => Intent::Unally { piece: id },
        14..=16 => Intent::Door {
            piece: None,
            wall,
            action: [
                DoorAction::Open,
                DoorAction::Close,
                DoorAction::Reveal,
                DoorAction::Open,
            ][usize::from(n) / 3],
        },
        17 => order(Order::GoTo {
            dest: p(x, y),
            speed: 100,
            jump: false,
        }),
        18 => order(Order::Follow {
            target: other,
            speed: 100,
        }),
        19 => order(Order::Approach {
            target: other,
            speed: 100,
            jump: false,
        }),
        20 => order(Order::Use {
            wall,
            what: [DoorUse::Open, DoorUse::Close, DoorUse::Slam][usize::from(n) / 4],
            path: Vec::new(),
            speed: 100,
        }),
        21 => Intent::Declare {
            piece: id,
            action: strike(),
        },
        22 => Intent::Face {
            piece: id,
            facing: Dir::new(0, 1).unwrap_or_else(|_| bad("direção")),
        },
        23 => Intent::OffBeatMove {
            piece: id,
            route: vec![at, near],
            expect: at,
            area: n % 2 == 0,
        },
        26..=28 => Intent::PlaceHidden {
            piece: [5, 6, id][usize::from(n) % 3],
            body: piece(x, y, Owner::Master),
        },
        _ => Intent::CloseTick,
    }
}

/// O começo dos dois mundos: as peças 1 e 2 dos jogadores e a 3 e a 4 do Mestre na luta, com o que `first` sorteou. No
/// segundo, também as 11 a 14 do Mestre, onde o grupo não as vê.
fn worlds(m: &Map) -> (World, World) {
    let mut a = World::new(Board::new(m, Mode::Pgr), m);
    let put = |w: &mut World, id: u32, body: Piece, hidden: bool| {
        let it = if hidden {
            Intent::PlaceHidden { piece: id, body }
        } else {
            Intent::Place { piece: id, body }
        };
        assert!(w.act(m, Role::Master, &it, false));
    };
    put(&mut a, 1, piece(300, 450, Owner::Player(7)), false);
    put(&mut a, 2, piece(300, 800, Owner::Player(8)), false);
    put(&mut a, 3, piece(300, 250, Owner::Master), false);
    put(&mut a, 4, piece(650, 450, Owner::Master), false);
    let rolls = vec![(1, 12, 6), (2, 12, 5), (3, 12, 4), (4, 12, 3)];
    assert!(a.act(m, Role::Master, &Intent::Initiative { rolls }, false));
    let mut b = a.clone();
    put(&mut b, 11, piece(100, 600, Owner::Master), true);
    put(&mut b, 12, piece(420, 700, Owner::Master), true);
    put(&mut b, 13, piece(800, 900, Owner::Master), false);
    put(&mut b, 14, piece(60, 50, Owner::Master), false);
    // o último gesto do começo não é pôr: esconder depois dele sai sozinho
    let facing = Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
    let turn = Intent::Face { piece: 14, facing };
    assert!(b.act(m, Role::Master, &turn, false));
    // o começo não se desfaz, e nada dele conta como recebido
    let fresh = |mut w: World| {
        w.lots.clear();
        w.done.clear();
        w
    };
    (fresh(a), fresh(b))
}

/// O histórico da mesa vazia: a 1 do jogador e a 2 do Mestre, atrás da parede, nos eventos 1 e 2.
#[derive(Clone)]
struct Story {
    map: Map,
    start: Board,
    board: Board,
    log: Vec<Event>,
}

impl Story {
    fn new() -> Self {
        let map = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let start = Board::new(&map, Mode::Pgr);
        let mut s = Self {
            board: start.clone(),
            start,
            map,
            log: Vec::new(),
        };
        let body = piece(300, 450, Owner::Player(7));
        s.act(&Intent::Place { piece: 1, body });
        let body = piece(700, 700, Owner::Master);
        s.act(&Intent::Place { piece: 2, body });
        s
    }

    fn act(&mut self, it: &Intent) -> usize {
        self.act_as(Role::Master, it)
    }

    fn act_as(&mut self, role: Role, it: &Intent) -> usize {
        let events = validate(&self.board, &self.map, role, it)
            .unwrap_or_else(|why| bad(&format!("{it:?}: {why}")));
        let n = events.len();
        for e in events {
            self.push(e.kind);
        }
        n
    }

    fn push(&mut self, kind: EventKind) {
        let v = kind.version();
        let seq = self.last() + 1;
        let e = Event { v, seq, kind };
        apply(&mut self.board, &self.map, &e).unwrap_or_else(|why| bad(&format!("{e:?}: {why}")));
        self.log.push(e);
    }

    fn step(&mut self, x: i32) {
        self.act(&Intent::Reposition {
            piece: 1,
            to: p(x, 450),
        });
    }

    fn bump(&mut self) {
        let pos = self
            .board
            .pieces()
            .get(1)
            .map_or_else(|| bad("a 1"), |q| q.pos);
        let into = Bump::Piece(2);
        self.push(EventKind::Bumped {
            piece: 1,
            into,
            pos,
        });
    }

    fn last(&self) -> u64 {
        self.board.seq()
    }

    /// O estado no evento `from` e o histórico depois dele.
    fn since(&self, from: u64) -> (Board, Vec<Event>) {
        let (old, new): (Vec<Event>, Vec<Event>) =
            self.log.iter().cloned().partition(|e| e.seq <= from);
        let base = replay(&self.start, &self.map, &old);
        (base.unwrap_or_else(|why| bad(&format!("{why}"))), new)
    }

    fn take(&mut self, got: Result<(Vec<Event>, Board), Refusal>) -> Result<Vec<u64>, Refusal> {
        let (events, board) = got?;
        let of = |e: &Event| match e.kind {
            EventKind::Reverted { seq } | EventKind::Restored { seq } if e.v == 1 => seq,
            _ => bad(&format!("{e:?}")),
        };
        let seqs = events.iter().map(of).collect();
        self.log.extend(events);
        self.board = board;
        // a tela, que só tem o histórico, chega ao mesmo estado
        assert_eq!(self.since(self.last()).0.hash(), self.board.hash());
        Ok(seqs)
    }

    fn undo(&mut self, seq: u64) -> Result<Vec<u64>, Refusal> {
        self.take(undo(
            &self.start,
            &self.map,
            Role::Master,
            &self.log,
            seq,
            None,
        ))
    }

    fn redo_from(&mut self, from: u64, seq: u64) -> Result<Vec<u64>, Refusal> {
        let (base, log) = self.since(from);
        self.take(restore(&base, &self.map, Role::Master, &log, seq))
    }

    fn redo(&mut self, seq: u64) -> Result<Vec<u64>, Refusal> {
        self.redo_from(0, seq)
    }

    /// O estado sem o número do último evento, que o hash leva.
    fn state(&self) -> String {
        state(&self.board)
    }
}

fn state(b: &Board) -> String {
    let clock = b.clock();
    format!(
        "{:?} {:?} {:?} {:?} {:?} {:?}",
        b.pieces(),
        b.orders(),
        clock,
        b.doors(),
        b.hidden(),
        b.allies()
    )
}

/// Desfazer, refazer e desfazer: o estado volta ao mesmo, só com o número do evento adiante.
#[test]
fn undo_redo_undo() {
    let mut s = Story::new();
    let before = s.state();
    s.step(350);
    let (n, after) = (s.last(), s.state());
    assert_ne!(before, after);
    for _ in 0..3 {
        assert_eq!(s.undo(n), Ok(vec![n]));
        assert_eq!(s.state(), before);
        assert_eq!(s.redo(n), Ok(vec![n]));
        assert_eq!(s.state(), after);
    }
    assert_eq!(s.last(), n + 6);
    // depois de refazer, o evento é de novo o último que vale
    let h = history(0, &s.log).unwrap_or_default();
    assert_eq!((h.valid, h.undone), (vec![1, 2, n], vec![]));
}

/// Vários desfeitos voltam um por vez, do último desfeito ao primeiro, e um evento novo esvazia a lista, também o de um
/// jogador.
#[test]
fn one_at_a_time_until_something_new() {
    let mut s = Story::new();
    let mut states = vec![s.state()];
    for x in [350, 400, 440] {
        s.step(x);
        states.push(s.state());
    }
    for n in [5, 4, 3] {
        assert_eq!(s.undo(n), Ok(vec![n]));
    }
    assert_eq!(s.redo(4), Err(Refusal::NotLastUndone));
    assert_eq!(s.redo(3), Ok(vec![3]));
    assert_eq!(s.state(), states[1]);
    assert_eq!(s.redo(4), Ok(vec![4]));
    assert_eq!(s.state(), states[2]);
    let facing = Dir::new(0, 1).unwrap_or_else(|_| bad("direção"));
    s.act_as(Role::Player(7), &Intent::Face { piece: 1, facing });
    assert_eq!(s.redo(5), Err(Refusal::NothingToRedo));
    // desfeito o novo, só ele volta
    let new = s.last();
    assert_eq!(s.undo(new), Ok(vec![new]));
    assert_eq!(s.redo(5), Err(Refusal::NotLastUndone));
    assert_eq!(s.redo(new), Ok(vec![new]));
}

/// O que não muda o estado volta com o evento dele, desfeito num pedido só ou um por um; e o que foi desfeito sozinho volta
/// sozinho. O aviso de outro gesto não vem junto.
#[test]
fn the_bumps_come_back_with_their_event() {
    let mut s = Story::new();
    s.step(350);
    s.bump();
    s.bump();
    s.push(EventKind::BumpsOmitted { count: 3 });
    let after = s.state();
    let at_once = undo(&s.start, &s.map, Role::Master, &s.log, 3, Some(6));
    let mut whole = s.clone();
    assert_eq!(whole.take(at_once), Ok(vec![6, 5, 4, 3]));
    let mut single = s.clone();
    for n in [6, 5, 4, 3] {
        assert_eq!(single.undo(n), Ok(vec![n]));
    }
    for mut w in [whole, single] {
        assert_eq!(w.redo(3), Ok(vec![3, 4, 5, 6]));
        assert_eq!(w.state(), after);
        assert_eq!(w.last(), 14);
    }
    // só o último aviso
    assert_eq!(s.undo(6), Ok(vec![6]));
    assert_eq!(s.redo(6), Ok(vec![6]));
    // os de dois gestos: o primeiro volta sem o segundo
    s.step(400);
    let second = s.last();
    s.bump();
    for n in [second + 1, second, 6, 5, 4, 3] {
        assert_eq!(s.undo(n), Ok(vec![n]));
    }
    assert_eq!(s.redo(3), Ok(vec![3, 4, 5, 6]));
    assert_eq!(s.redo(second), Ok(vec![second, second + 1]));
}

/// A ordem de parar e a ação da porta que ela começou saem e voltam num pedido só.
#[test]
fn the_door_comes_back_with_the_stop() {
    let mut s = Story::new();
    s.step(440);
    let rolls = vec![(1, 12, 6)];
    s.act(&Intent::Initiative { rolls });
    let go = |path, speed| Order::GoAlong {
        path,
        speed,
        jump: false,
    };
    let order = go(vec![p(300, 450)], 100);
    s.act(&Intent::Order { piece: 1, order });
    let use_door = Order::Use {
        wall: 1,
        what: DoorUse::Open,
        path: Vec::new(),
        speed: 100,
    };
    let n = s.last() + 1;
    assert_eq!(
        s.act(&Intent::Order {
            piece: 1,
            order: use_door
        }),
        2
    );
    let after = s.state();
    let both = undo(&s.start, &s.map, Role::Master, &s.log, n, Some(n + 1));
    assert_eq!(s.take(both), Ok(vec![n + 1, n]));
    assert_eq!(s.redo(n), Ok(vec![n, n + 1]));
    assert_eq!(s.state(), after);
}

/// A peça posta já escondida sai e volta inteira, cada vez num pedido só: o grupo não a vê em nenhum momento.
#[test]
fn the_placed_hidden_comes_back_hidden() {
    let mut s = Story::new();
    let body = piece(300, 250, Owner::Master);
    s.act(&Intent::PlaceHidden { piece: 3, body });
    let (n, after) = (s.last(), s.state());
    let view = |s: &Story| project(&s.board, &s.map, Audience::Players, None);
    let seen = view(&s);
    for _ in 0..2 {
        assert_eq!(s.undo(n), Ok(vec![n, n - 1]));
        assert_eq!(view(&s), seen);
        assert_eq!(s.redo(n), Err(Refusal::NotLastUndone));
        assert_eq!(s.redo(n - 1), Ok(vec![n - 1, n]));
        assert_eq!(view(&s), seen);
        assert_eq!(s.state(), after);
    }
}

/// O fechamento mais cheio, de 256 eventos, volta inteiro num pedido só, e cabe nos 1.100 por intenção do banco.
#[test]
fn the_fullest_tick_comes_back_at_once() {
    let mut s = Story::new();
    s.step(350);
    for _ in 0..255 {
        s.bump();
    }
    let gone = undo(&s.start, &s.map, Role::Master, &s.log, 3, Some(258));
    assert_eq!(s.take(gone).map(|e| e.len()), Ok(256));
    assert_eq!(s.redo(3), Ok((3..=258).collect()));
}

/// Os esbarrões soltos, desfeitos um a um, podem passar do que cabe num pedido: o que sobra volta no seguinte.
#[test]
fn the_loose_bumps_over_the_limit_come_back_in_parts() {
    let mut s = Story::new();
    s.step(350);
    for _ in 0..257 {
        s.bump();
    }
    let after = s.state();
    for n in (4..=260).rev() {
        assert_eq!(s.undo(n), Ok(vec![n]));
    }
    // só eles, sem o evento de antes
    let mut alone = s.clone();
    assert_eq!(alone.redo(4), Ok((4..=259).collect()));
    assert_eq!(alone.redo(260), Ok(vec![260]));
    assert_eq!(alone.redo(260), Err(Refusal::NothingToRedo));
    assert_eq!(alone.state(), after);
    // com ele, sobram dois
    assert_eq!(s.undo(3), Ok(vec![3]));
    assert_eq!(s.redo(3), Ok((3..=258).collect()));
    assert_eq!(s.redo(4), Err(Refusal::NotLastUndone));
    assert_eq!(s.redo(259), Ok(vec![259, 260]));
    assert_eq!(s.state(), after);
}

/// As recusas e a ordem delas, e quando o servidor tem de descer a um base mais antigo.
#[test]
fn the_refusals() {
    let mut s = Story::new();
    let ask = |s: &Story, role, seq| restore(&s.start, &s.map, role, &s.log, seq).err();
    assert_eq!(ask(&s, Role::Player(7), 2), Some(Refusal::MasterOnly));
    assert_eq!(ask(&s, Role::Master, 2), Some(Refusal::NothingToRedo));
    let other = Map::from_json(&MAP.replace("1000, 0", "999, 0"));
    let other = other.unwrap_or_else(|e| bad(&format!("{e}")));
    let wrong = restore(&s.start, &other, Role::Master, &s.log, 2).err();
    assert_eq!(wrong, Some(Refusal::MapMismatch));
    let it = Intent::Restore { seq: 2 };
    let direct = |role| validate(&s.board, &s.map, role, &it);
    assert_eq!(direct(Role::Master), Err(Refusal::NeedsHistory));
    assert_eq!(direct(Role::Player(7)), Err(Refusal::MasterOnly));
    s.step(350);
    assert_eq!(s.undo(3), Ok(vec![3]));
    // o base com o evento desfeito, ou depois do desfazer: há um mais antigo que serve
    for from in [3, 4] {
        assert_eq!(
            s.clone().redo_from(from, 3),
            Err(Refusal::OlderBase),
            "{from}"
        );
    }
    for from in [0, 1, 2] {
        assert_eq!(s.clone().redo_from(from, 3), Ok(vec![3]), "{from}");
    }
    assert_eq!(s.redo(3), Ok(vec![3]));
    // o `restaurado` e o `desfeito` não se desfazem nem se refazem
    for seq in [4, 5] {
        assert_eq!(s.clone().undo(seq), Err(Refusal::UndoUndo));
        assert_eq!(s.clone().redo(seq), Err(Refusal::NothingToRedo));
    }
    // nada a refazer: com um evento comum depois do base, não se desce
    s.step(400);
    assert_eq!(s.clone().redo_from(5, 3), Err(Refusal::NothingToRedo));
    assert_eq!(s.clone().redo_from(6, 3), Err(Refusal::OlderBase));
    // e o `restaurado` não se aplica sozinho
    let kind = EventKind::Restored { seq: 3 };
    let e = Event { v: 1, seq: 7, kind };
    let alone = apply(&mut s.board, &s.map, &e);
    assert_eq!(alone, Err(ApplyError::NeedsHistory));
    s.log.push(e);
    let torn = replay(&s.start, &s.map, &s.log).err();
    assert_eq!(torn, Some(ApplyError::Mismatch));
    assert_eq!(s.redo(3), Err(Refusal::BadHistory));
}

/// O histórico em que o desfeito ou o restaurado não mira o topo da pilha dele não casa.
#[test]
fn the_history_only_turns_the_top() {
    let mut s = Story::new();
    s.step(350);
    s.step(400);
    let turned = |kinds: &[EventKind]| {
        let mut log = s.log.clone();
        for kind in kinds {
            let (seq, kind) = (log.len() as u64 + 1, kind.clone());
            log.push(Event { v: 1, seq, kind });
        }
        history(0, &log)
    };
    let (gone, back) = (
        |seq| EventKind::Reverted { seq },
        |seq| EventKind::Restored { seq },
    );
    assert_eq!(turned(&[gone(3)]), Err(ApplyError::Mismatch));
    assert_eq!(
        turned(&[gone(4), gone(3), back(4)]),
        Err(ApplyError::Mismatch)
    );
    let both = turned(&[gone(4), gone(3), back(3)]).unwrap_or_default();
    assert_eq!((both.valid, both.undone), (vec![1, 2, 3], vec![4]));
}

/// O refazer do que o grupo vê manda a vista inteira, como o desfazer, e o do que não muda a vista não manda nada.
#[test]
fn the_redo_sends_the_whole_view() {
    let mut s = Story::new();
    for (piece, to, told) in [(1, p(350, 450), true), (2, p(800, 800), false)] {
        s.act(&Intent::Reposition { piece, to });
        let n = s.last();
        assert_eq!(s.undo(n), Ok(vec![n]));
        let seen = project(&s.board, &s.map, Audience::Players, None);
        assert_eq!(s.redo(n), Ok(vec![n]));
        let events = s.log.last().cloned().into_iter().collect::<Vec<_>>();
        let (lot, view) = filter(Some(&seen), &s.board, &s.map, Audience::Players, &events);
        assert_eq!(lot, told.then_some(ViewBatch::Whole(view)));
    }
}

/// Pela chamada `desfazer`: a leitura estrita, a resposta e as recusas.
#[test]
fn the_wire() {
    let text = r#"{"v":1,"tipo":"restaurar","evento":3}"#;
    let it = Intent::Restore { seq: 3 };
    assert_eq!(wire::intent_to_json(&it).as_deref(), Ok(text));
    assert_eq!(wire::intent_from_json(text), Ok(it));
    for torn in [
        r#"{"v":1,"tipo":"restaurar"}"#,
        r#"{"v":1,"tipo":"restaurar","evento":3,"ate":3}"#,
        r#"{"v":1,"tipo":"restaurar","evento":-0}"#,
        r#"{"v":1,"tipo":"restaurar","evento":9007199254740992}"#,
        r#"{"v":2,"tipo":"restaurar","evento":3}"#,
    ] {
        assert!(wire::intent_from_json(torn).is_err(), "{torn}");
    }
    let event = r#"{"v":1,"seq":5,"tipo":"restaurado","evento":3}"#;
    let read = wire::event_from_json(event);
    let kind = EventKind::Restored { seq: 3 };
    assert_eq!(read, Ok(Event { v: 1, seq: 5, kind }));
    let mut s = Story::new();
    s.step(350);
    let none = s.log.clone();
    assert_eq!(s.undo(3), Ok(vec![3]));
    let base = s.start.encode().unwrap_or_else(|e| bad(&format!("{e}")));
    let ask = |role: &str, log: &[Event], it: &str| {
        let log: Vec<String> = log
            .iter()
            .map(|e| wire::event_to_json(e).unwrap_or_else(|e| bad(&format!("{e}"))))
            .collect();
        wire::undo_by_intent(&base, MAP, role, &format!("[{}]", log.join(",")), it)
    };
    let ok = ask("mestre", &s.log, text);
    assert!(
        ok.starts_with(&format!(r#"{{"eventos":[{event}],"hash":""#)),
        "{ok}"
    );
    let two = text.replace('3', "2");
    for (role, log, it, code) in [
        ("jogador:7", &s.log, text, "so_mestre"),
        ("mestre", &none, text, "nada_a_refazer"),
        ("mestre", &s.log, &two, "nao_e_o_ultimo_desfeito"),
    ] {
        let got = ask(role, log, it);
        assert!(got.starts_with(&format!(r#"{{"recusa":"{code}""#)), "{got}");
    }
}

/// O esconder sem marca logo depois de pôr a mesma peça à vista, em dois gestos: no histórico é o par da posta escondida.
fn hides_the_new(w: &World, it: &Intent) -> bool {
    let last = history(w.base.seq(), &w.log)
        .unwrap_or_default()
        .valid
        .pop();
    let put = w.log.iter().find(|e| Some(e.seq) == last).map(|e| &e.kind);
    matches!((put, it), (Some(EventKind::Placed { piece, .. }), Intent::Hide { piece: who, mark: false }) if piece == who)
}

/// O evento da segunda queda já diz os Ticks que valem, contados do Tick dele. E o histórico de antes desta regra, em que a
/// segunda encurtava a primeira, se refaz igual, até o hash.
#[test]
fn the_fall_event_says_what_holds_and_old_logs_stay() {
    let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
    let body = piece(300, 450, Owner::Player(7));
    let rolls = vec![(1, 12, 6)];
    let fall = |rest| Intent::Fall { piece: 1, rest };
    for it in [
        Intent::Place { piece: 1, body },
        Intent::Initiative { rolls },
        fall(4),
        Intent::CloseTick,
    ] {
        assert!(w.act(&m, Role::Master, &it, false), "{it:?}");
    }
    for (asked, said) in [(1, 3), (3, 3), (5, 5), (0, 0)] {
        let events = validate(&w.board, &m, Role::Master, &fall(asked));
        let events = events.unwrap_or_else(|why| bad(&format!("{why}")));
        let kind = EventKind::Clock(ClockEvent::Fall {
            piece: 1,
            rest: said,
        });
        assert_eq!(events.iter().map(|e| &e.kind).collect::<Vec<_>>(), [&kind]);
    }
    // o teto do pedido segue o de sempre
    let most = fall(MAX_CYCLE_TICKS);
    assert!(validate(&w.board, &m, Role::Master, &most).is_ok());
    let over = fall(MAX_CYCLE_TICKS + 1);
    assert!(validate(&w.board, &m, Role::Master, &over).is_err());

    // o evento antigo, com os Ticks da segunda queda
    let kind = EventKind::Clock(ClockEvent::Fall { piece: 1, rest: 1 });
    let old = Event {
        v: kind.version(),
        seq: w.board.seq() + 1,
        kind,
    };
    w.log.push(old);
    let again = replay(&w.base, &m, &w.log).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(wire::hash_text(&again), "97953418afd72fd9");
}

/// Desfazer a segunda queda devolve a Recuperação da primeira, e o refazer traz a segunda de volta.
#[test]
fn undoing_the_second_fall_brings_the_first_back() {
    let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    for (first, second, all) in [(3, 1, 3), (1, 3, 3), (3, 0, 3)] {
        let mut w = World::new(Board::new(&m, Mode::Pgr), &m);
        let body = piece(300, 450, Owner::Player(7));
        let rolls = vec![(1, 12, 6)];
        for it in [
            Intent::Place { piece: 1, body },
            Intent::Initiative { rolls },
            Intent::Fall {
                piece: 1,
                rest: first,
            },
        ] {
            assert!(w.act(&m, Role::Master, &it, false), "{it:?}");
        }
        // caída em cada um dos `rest` Ticks, e livre no seguinte
        let rests = |b: &Board, rest: u32| {
            let mut b = b.clone();
            for n in 0..rest {
                let phase = b.clock().phase(1);
                assert_eq!(phase, Some(TimingPhase::FallRest), "{first} {second} {n}");
                let events = validate(&b, &m, Role::Master, &Intent::CloseTick);
                for e in &events.unwrap_or_else(|why| bad(&format!("{why}"))) {
                    apply(&mut b, &m, e).unwrap_or_else(|why| bad(&format!("{why}")));
                }
            }
            let phase = b.clock().phase(1);
            assert_eq!(phase, Some(TimingPhase::Idle), "{first} {second}");
        };
        let one = w.board.clone();
        rests(&one, first);
        let fall = Intent::Fall {
            piece: 1,
            rest: second,
        };
        assert!(w.act(&m, Role::Master, &fall, false));
        let two = w.board.clone();
        rests(&two, all);
        assert_eq!(w.turn(&m, true), Some(false));
        assert_eq!(w.board.clock(), one.clock());
        assert_eq!(w.turn(&m, false), Some(false));
        assert_eq!(w.board.clock(), two.clock());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    /// Dois mundos: o segundo tem peças a mais, que o grupo não vê, e gestos do Mestre só com elas, no meio dos outros.
    /// Enquanto o que o grupo recebe é igual na ida, desfazer e refazer, quantas vezes for, também manda os mesmos bytes, e
    /// os gestos só do escondido não mandam nada.
    #[test]
    fn the_redo_in_two_worlds(
        steps in prop::collection::vec((arb_pick(), arb_pick(), 0..10_u8, 1..5_usize, 0..5_usize), 1..14),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (mut a, mut b) = worlds(&m);
        prop_assert_eq!(&a.view, &b.view);
        for (shared, only, what, back, again) in &steps {
            // o gesto só do segundo mundo: fica se o grupo não o nota
            if what % 2 == 0 {
                let mut only = *only;
                // as peças 5 e 6 são dos dois mundos
                if only.0 >= 26 {
                    only.0 = 11;
                }
                let it = intent_of(&b.board, &[11, 12, 13, 14], &only);
                let own = matches!(it, Intent::Door { wall: 6, .. })
                    || !matches!(it, Intent::Door { .. } | Intent::CloseTick);
                let mut trial = b.clone();
                if own && trial.act(&m, Role::Master, &it, true) && trial.lots == b.lots {
                    prop_assert_eq!(&trial.view, &b.view);
                    b = trial;
                    // um gesto novo esvazia o que se podia refazer: o Mestre do primeiro mundo também não refaz
                    a.undone.clear();
                }
            }
            if *what < 7 {
                let it = intent_of(&a.board, &[1, 2, 3, 4], shared);
                let role = match a.board.pieces().get(1) {
                    Some(_) if shared.4 == 0 => Role::Player(7),
                    _ => Role::Master,
                };
                if hides_the_new(&a, &it) {
                    continue;
                }
                let (mut x, mut y) = (a.clone(), b.clone());
                let ok = (x.act(&m, role, &it, false), y.act(&m, role, &it, false));
                // o que o escondido muda na ida (barra, corta, aparece) tem prova própria
                if ok != (true, true) || x.lots != y.lots || x.view != y.view {
                    continue;
                }
                (a, b) = (x, y);
            } else {
                for _ in 0..*back {
                    prop_assert_eq!(a.turn_shared(&m, true), b.turn_shared(&m, true));
                    prop_assert_eq!(&a.lots, &b.lots);
                    prop_assert_eq!(&a.view, &b.view);
                }
                for _ in 0..*again {
                    prop_assert_eq!(a.turn_shared(&m, false), b.turn_shared(&m, false));
                    prop_assert_eq!(&a.lots, &b.lots);
                    prop_assert_eq!(&a.view, &b.view);
                }
            }
        }
    }

    /// Gestos, desfazer e refazer ao acaso, contra as duas listas de um editor de texto, com o estado de cada passo; e o
    /// refazer a partir de um base em qualquer lugar: dá o mesmo, ou pede um mais antigo, e nunca um estado errado.
    #[test]
    fn like_a_text_editor(
        acts in prop::collection::vec((0..8_u8, 60..460_i32), 1..24),
        from in 0..40_u64,
    ) {
        let mut s = Story::new();
        // cada gesto: os números dos eventos dele, com o estado de antes e o de depois
        let mut done: Vec<(Vec<u64>, String, String)> = Vec::new();
        let mut undone: Vec<(Vec<u64>, String, String)> = Vec::new();
        for (kind, x) in acts {
            match kind {
                0..=2 => {
                    let (n, before) = (s.last(), s.state());
                    s.step(x);
                    for _ in 0..kind {
                        s.bump();
                    }
                    done.push(((n + 1..=s.last()).collect(), before, s.state()));
                    undone.clear();
                }
                3..=5 => {
                    let Some(it) = done.pop() else { continue };
                    for &n in it.0.iter().rev() {
                        prop_assert_eq!(s.undo(n), Ok(vec![n]));
                    }
                    prop_assert_eq!(&s.state(), &it.1);
                    undone.push(it);
                }
                _ => {
                    let from = from.min(s.last());
                    let (_, tail) = s.since(from);
                    let Some(it) = undone.pop() else {
                        let turns = |e: &Event| {
                            matches!(e.kind, EventKind::Reverted { .. } | EventKind::Restored { .. })
                        };
                        let why = s.clone().redo_from(from, 3);
                        if from == 0 || tail.iter().any(|e| !turns(e)) {
                            prop_assert!(matches!(why, Err(Refusal::NothingToRedo | Refusal::OlderBase)));
                        } else {
                            prop_assert_eq!(why, Err(Refusal::OlderBase));
                        }
                        prop_assert_eq!(s.redo(3), Err(Refusal::NothingToRedo));
                        continue;
                    };
                    let mut low = s.clone();
                    let got = low.redo_from(from, it.0[0]);
                    prop_assert_eq!(s.redo(it.0[0]), Ok(it.0.clone()));
                    prop_assert_eq!(&s.state(), &it.2);
                    match got {
                        Ok(seqs) => {
                            prop_assert_eq!(&seqs, &it.0);
                            prop_assert_eq!(low.board.hash(), s.board.hash());
                        }
                        Err(why) => {
                            prop_assert_eq!(why, Refusal::OlderBase);
                            // só quando o base já passou do que se refaz, ou desfaz ou refaz algo dele
                            let into = tail.iter().any(|e| matches!(e.kind,
                                EventKind::Reverted { seq } | EventKind::Restored { seq } if seq <= from));
                            prop_assert!(it.0[0] <= from || into);
                        }
                    }
                    done.push(it);
                }
            }
        }
    }
}
