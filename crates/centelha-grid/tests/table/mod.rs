//! O que os testes de completar a ação e de desfazer uma peça só dividem: a mesa com a porta secreta e o canto que o grupo não vê, os
//! dois mundos com o que o grupo recebeu de cada um, e as peças e ordens de exemplo.

// cada teste usa só uma parte
#![allow(dead_code)]

use centelha_grid::board::batch::filter;
use centelha_grid::board::view::{Audience, Memory, View, project, project_with};
use centelha_grid::board::{
    Board, Event, EventKind, Intent, Owner, Piece, Refusal, Rise, Role, apply, history, restore,
    undo, validate, wire,
};
use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
use centelha_grid::door::{DoorAction, DoorUse, sees_opening};
use centelha_grid::ground::Support;
use centelha_grid::map::{DoorState, Map};
use centelha_grid::sight::Viewer;
use centelha_grid::stance::Stance;
use centelha_grid::tick::Order;
use centelha_grid::timing::{Timing, TimingPhase};
use centelha_grid::{Dir, Point};
use proptest::prelude::*;

#[allow(clippy::panic)]
pub(crate) fn bad<T>(what: &str) -> T {
    panic!("{what}")
}

pub(crate) fn p(x: i32, y: i32) -> Point {
    Point::new(x, y).unwrap_or_else(|_| bad("ponto"))
}

/// A parede em x = 500 com a porta comum (1) e a secreta (2), e o canto do lado do grupo, atrás de um muro que tapa, com a
/// porta 6, que o grupo não vê.
pub(crate) const MAP: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
    "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]}], "beiras": [], "muros": [
    {"de": [500, 0], "ate": [500, 400], "espessura": 10, "tapa": true},
    {"de": [500, 400], "ate": [500, 500], "espessura": 10, "tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos"},
    {"de": [500, 500], "ate": [500, 600], "espessura": 10, "tipo": "porta", "estado": "fechada", "secreta": true, "quem_abre": "todos"},
    {"de": [500, 600], "ate": [500, 1000], "espessura": 10, "tapa": true},
    {"de": [0, 100], "ate": [260, 100], "espessura": 10, "tapa": true},
    {"de": [200, 0], "ate": [200, 10], "espessura": 10, "tapa": true},
    {"de": [200, 10], "ate": [200, 100], "espessura": 10, "tipo": "porta", "estado": "fechada", "secreta": false, "quem_abre": "todos"}]}"#;

pub(crate) fn piece(x: i32, y: i32, owner: Owner) -> Piece {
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
pub(crate) struct Done {
    pub(crate) seqs: Vec<u64>,
    pub(crate) extra: bool,
}

/// Um dos dois mundos, com o que o grupo já recebeu dele.
#[derive(Clone)]
pub(crate) struct World {
    pub(crate) base: Board,
    pub(crate) log: Vec<Event>,
    pub(crate) board: Board,
    pub(crate) view: View,
    pub(crate) lots: Vec<String>,
    pub(crate) done: Vec<Done>,
    pub(crate) undone: Vec<Done>,
}

impl World {
    pub(crate) fn new(board: Board, m: &Map) -> Self {
        // com o chão na vista: as provas de dois mundos valem para ele também
        let view = project_with(&board, m, Audience::Players, Memory::Floor);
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

    pub(crate) fn send(&mut self, m: &Map, events: &[Event]) {
        let (lot, view) = filter(Some(&self.view), &self.board, m, Audience::Players, events);
        self.lots
            .extend(lot.map(|b| wire::batch_to_json(&b).unwrap_or_else(|e| bad(&format!("{e}")))));
        self.view = view;
    }

    pub(crate) fn act(&mut self, m: &Map, role: Role, intent: &Intent, extra: bool) -> bool {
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
    pub(crate) fn turn(&mut self, m: &Map, back: bool) -> Option<bool> {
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
    pub(crate) fn turn_shared(&mut self, m: &Map, back: bool) -> bool {
        while let Some(extra) = self.turn(m, back) {
            if !extra {
                return true;
            }
        }
        false
    }
}

/// Alguma das peças `ids` vê a porta do canto, está lá dentro, ou a alcança com a mão, mesmo da quina do muro, sem a ver: quem
/// pode abri-la sabe da chave.
pub(crate) fn sees_corner(b: &Board, m: &Map, ids: &[u32]) -> bool {
    let eyes = ids.iter().filter_map(|&id| b.pieces().get(id));
    let eyes: Vec<Viewer> = eyes
        .map(|q| Viewer {
            pos: q.pos,
            radius: q.radius,
            foot: 0,
            height: q.height,
            stance: Stance::Upright,
        })
        .collect();
    let near = |v: &Viewer| v.pos.x() < 330 && v.pos.y() < 230;
    eyes.iter().any(near) || sees_opening(m, &b.doors().states(), &eyes, 6)
}

pub(crate) type Pick = (u8, usize, i32, i32, u8);

pub(crate) fn arb_pick() -> impl Strategy<Value = Pick> {
    (0..42_u8, 0..6_usize, 30..970_i32, 30..970_i32, 0..12_u8)
}

pub(crate) fn strike() -> Action {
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
pub(crate) fn intent_of(b: &Board, ids: &[u32], &(kind, k, x, y, n): &Pick) -> Intent {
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
        29..=35 => Intent::Complete { piece: id },
        36 => order(Order::GoTo {
            dest: p(x, y),
            speed: 250,
            jump: false,
        }),
        37 => order(Order::Use {
            wall,
            what: DoorUse::Open,
            path: vec![
                near,
                p(
                    if wall == 6 { 230 } else { 460 },
                    [55, 450, 550][usize::from(n) % 3],
                ),
            ],
            speed: 250,
        }),
        26..=28 => Intent::PlaceHidden {
            piece: [5, 6, id][usize::from(n) % 3],
            body: piece(x, y, Owner::Master),
        },
        38 => Intent::Down { piece: id },
        39..=41 => Intent::Stand {
            piece: id,
            how: [Rise::Action, Rise::OffBeat, Rise::Now][usize::from(kind) - 39],
        },
        _ => Intent::CloseTick,
    }
}

/// O começo dos dois mundos: as peças 1 e 2 dos jogadores e a 3 e a 4 do Mestre na luta, com o que `first` sorteou. No
/// segundo, também as 11 a 14 do Mestre, onde o grupo não as vê.
pub(crate) fn worlds(m: &Map) -> (World, World) {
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

/// Uma mesa com as peças dadas, todas na luta e livres.
#[derive(Clone)]
pub(crate) struct Fight {
    pub(crate) map: Map,
    pub(crate) board: Board,
}

impl Fight {
    pub(crate) fn on(map: &str, mode: Mode, pieces: &[(u32, Piece)]) -> Self {
        let map = Map::from_json(map).unwrap_or_else(|e| bad(&format!("{e}")));
        let board = Board::new(&map, mode);
        let mut f = Self { map, board };
        for &(piece, body) in pieces {
            f.go(&Intent::Place { piece, body });
        }
        let rolls = pieces.iter().map(|&(id, _)| (id, 12, 1)).collect();
        f.go(&Intent::Initiative { rolls });
        // todos entram: o Tick das iniciativas mais baixas passa
        for _ in 0..30 {
            let free = |id| f.board.clock().phase(id) == Some(TimingPhase::Idle);
            if pieces.iter().all(|&(id, _)| free(id)) {
                return f;
            }
            f.go(&Intent::CloseTick);
        }
        bad("ninguém entrou")
    }

    pub(crate) fn new(pieces: &[(u32, Piece)]) -> Self {
        Self::on(MAP, Mode::Pgr, pieces)
    }

    pub(crate) fn ask(&self, intent: &Intent) -> Result<Vec<Event>, Refusal> {
        validate(&self.board, &self.map, Role::Master, intent)
    }

    pub(crate) fn go(&mut self, intent: &Intent) -> Vec<Event> {
        let events = self
            .ask(intent)
            .unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
        for e in &events {
            apply(&mut self.board, &self.map, e)
                .unwrap_or_else(|why| bad(&format!("{why}: {e:?}")));
        }
        events
    }

    pub(crate) fn order(&mut self, piece: u32, order: Order) {
        self.go(&Intent::Order { piece, order });
    }

    pub(crate) fn complete(&mut self, piece: u32) -> Vec<EventKind> {
        let events = self.go(&Intent::Complete { piece });
        events.into_iter().map(|e| e.kind).collect()
    }

    pub(crate) fn at(&self, id: u32) -> Point {
        self.board
            .pieces()
            .get(id)
            .map_or_else(|| bad("peça"), |q| q.pos)
    }

    pub(crate) fn door(&self, wall: usize) -> Option<DoorState> {
        self.board.doors().get(wall).map(|d| d.state)
    }

    pub(crate) fn free(&self, id: u32) -> bool {
        self.board.clock().phase(id) == Some(TimingPhase::Idle)
    }

    pub(crate) fn view(&self) -> View {
        project(&self.board, &self.map, Audience::Players, None)
    }
}

pub(crate) fn mine(x: i32, y: i32) -> Piece {
    piece(x, y, Owner::Player(7))
}

pub(crate) fn foe(x: i32, y: i32) -> Piece {
    piece(x, y, Owner::Master)
}

pub(crate) fn go_to(x: i32, y: i32) -> Order {
    Order::GoTo {
        dest: p(x, y),
        speed: 100,
        jump: false,
    }
}

pub(crate) fn along(path: &[(i32, i32)]) -> Order {
    Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 100,
        jump: false,
    }
}

pub(crate) fn follow(target: u32) -> Order {
    Order::Follow { target, speed: 100 }
}

pub(crate) fn using(wall: usize, what: DoorUse, path: &[(i32, i32)]) -> Order {
    Order::Use {
        wall,
        what,
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 100,
    }
}

pub(crate) fn halt() -> Order {
    along(&[])
}

pub(crate) fn action(windup: u32, blows: u32, recovery: u32, kind: ActionKind) -> Action {
    Action {
        timing: Timing::new(windup, blows, recovery).unwrap_or_else(|_| bad("régua")),
        kind,
    }
}
