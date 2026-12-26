//! O desfazer, um pedido por vez: o que o jogador recebe não depende do que o grupo não vê, e o que sobra no meio de uma
//! intenção de vários eventos não mostra a ele uma peça que não estava à vista nem antes nem depois dela.

use centelha_grid::board::batch::filter;
use centelha_grid::board::view::{Audience, View, project};
use centelha_grid::board::{
    Board, Event, EventKind, Intent, Owner, Piece, Role, apply, undo, validate, wire,
};
use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
use centelha_grid::door::{DoorAction, DoorUse};
use centelha_grid::ground::Support;
use centelha_grid::map::Map;
use centelha_grid::tick::Order;
use centelha_grid::timing::Timing;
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
        true
    }

    /// O último evento que ainda vale.
    fn last_valid(&self) -> Option<u64> {
        let gone = |seq| {
            self.log
                .iter()
                .any(|d| d.kind == EventKind::Reverted { seq })
        };
        let holds = |e: &&Event| !matches!(e.kind, EventKind::Reverted { .. }) && !gone(e.seq);
        self.log.iter().rev().find(holds).map(|e| e.seq)
    }

    /// Um pedido: o último evento que vale. Diz quantos saíram.
    fn undo_one(&mut self, m: &Map) -> usize {
        let seq = self.last_valid().unwrap_or_else(|| bad("nada a desfazer"));
        let (events, board) = undo(&self.base, m, Role::Master, &self.log, seq, None)
            .unwrap_or_else(|why| bad(&format!("{seq}: {why}")));
        self.board = board;
        self.send(m, &events);
        let n = events.len();
        self.log.extend(events);
        n
    }

    /// Desfaz o último gesto, um pedido por vez até ele sair inteiro. Diz se todos os que saíram são só deste mundo: pôr à
    /// vista e esconder logo depois saem juntos.
    fn turn(&mut self, m: &Map) -> Option<bool> {
        let it = self.done.pop()?;
        let (mut left, mut extra) = (it.seqs.len(), it.extra);
        while left > 0 {
            let n = self.undo_one(m);
            while left < n {
                let more = self
                    .done
                    .pop()
                    .unwrap_or_else(|| bad("saiu mais do que se fez"));
                extra &= more.extra;
                left += more.seqs.len();
            }
            left -= n;
        }
        Some(extra)
    }

    /// Desfaz até passar por um gesto que os dois mundos têm.
    fn turn_shared(&mut self, m: &Map) -> bool {
        while let Some(extra) = self.turn(m) {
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

/// A ordem de parar com a ação da porta: desfeita só a ação, o grupo não recebe nada se a porta é uma secreta que ele não
/// conhece, e na comum vê a ação acabar.
#[test]
fn halfway_at_the_door() {
    let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
    for (wall, y, told) in [(2, 550, false), (1, 450, true)] {
        let (mut w, _) = worlds(&m);
        let mut act = |it: Intent| {
            assert!(w.act(&m, Role::Master, &it, false), "{it:?}");
        };
        act(Intent::Reposition {
            piece: 3,
            to: p(440, y),
        });
        act(Intent::Ally {
            piece: 3,
            shows_intents: true,
        });
        let order = |order| Intent::Order { piece: 3, order };
        act(order(Order::GoTo {
            dest: p(400, y),
            speed: 100,
            jump: false,
        }));
        act(order(Order::Use {
            wall,
            what: DoorUse::Open,
            path: Vec::new(),
            speed: 100,
        }));
        let kinds = w.log.iter().rev().take(2).map(|e| &e.kind);
        let kinds: Vec<&EventKind> = kinds.collect();
        assert!(
            matches!(kinds[..], [EventKind::Clock(_), EventKind::Ordered { .. }]),
            "{kinds:?}"
        );
        let n = w.lots.len();
        assert_eq!(w.undo_one(&m), 1);
        assert_eq!(w.lots.len() > n, told, "muro {wall}");
    }
}

/// O esconder sem marca logo depois de pôr a mesma peça à vista, em dois gestos: no histórico é o par da posta escondida.
fn hides_the_new(w: &World, it: &Intent) -> bool {
    let last = w.last_valid();
    let put = w.log.iter().find(|e| Some(e.seq) == last).map(|e| &e.kind);
    matches!((put, it), (Some(EventKind::Placed { piece, .. }), Intent::Hide { piece: who, mark: false }) if piece == who)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4000))]

    /// Dois mundos: o segundo tem peças a mais, que o grupo não vê, e gestos do Mestre só com elas, no meio dos outros.
    /// Enquanto o que o grupo recebe é igual na ida, desfazer também manda os mesmos bytes, e os gestos só do escondido não
    /// mandam nada.
    #[test]
    fn the_undo_in_two_worlds(
        steps in prop::collection::vec((arb_pick(), arb_pick(), 0..10_u8, 1..5_usize), 1..14),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (mut a, mut b) = worlds(&m);
        prop_assert_eq!(&a.view, &b.view);
        for (shared, only, what, back) in &steps {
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
                    prop_assert_eq!(a.turn_shared(&m), b.turn_shared(&m));
                    prop_assert_eq!(&a.lots, &b.lots);
                    prop_assert_eq!(&a.view, &b.view);
                }
            }
        }
    }

    /// Em qualquer intenção de vários eventos, cada pedido de desfazer deixa à vista do grupo só peças que ele via antes ou
    /// depois dela, no lugar de uma das duas vezes.
    #[test]
    fn halfway_nothing_new_shows(
        steps in prop::collection::vec(arb_pick(), 1..20),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (_, mut w) = worlds(&m);
        for pick in &steps {
            let it = intent_of(&w.board, &[1, 2, 3, 4, 11, 12, 13, 14], pick);
            let before = w.clone();
            if !w.act(&m, Role::Master, &it, false) {
                continue;
            }
            let mut left = w.done.last().map_or(0, |d| d.seqs.len());
            if left < 2 {
                continue;
            }
            let known: Vec<_> = before.view.pieces.iter().chain(&w.view.pieces).map(|q| (q.piece, q.pos)).collect();
            let mut back = w.clone();
            while left > 0 {
                left = left.saturating_sub(back.undo_one(&m));
                for q in &back.view.pieces {
                    prop_assert!(known.contains(&(q.piece, q.pos)), "{:?}: a {} aparece", it, q.piece);
                }
            }
            prop_assert_eq!(&back.view.pieces, &before.view.pieces);
        }
    }
}
