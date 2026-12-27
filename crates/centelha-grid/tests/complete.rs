//! Completar já o que a peça faz: a ordem anda inteira, a ação conta como feita, o Tick não muda, e as outras ficam. O que
//! o jogador recebe não conta mais do que contaria no Tick.

use centelha_grid::board::batch::filter;
use centelha_grid::board::number::renumber_kind;
use centelha_grid::board::view::{Audience, View, project};
use centelha_grid::board::{
    Board, Bump, Event, EventKind, Going, Intent, Owner, Piece, Refusal, Role, TickMore, apply,
    history, replay, restore, undo, validate, wire,
};
use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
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
    (0..38_u8, 0..6_usize, 30..970_i32, 30..970_i32, 0..12_u8)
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

/// Uma mesa com as peças dadas, todas na luta e livres.
#[derive(Clone)]
struct Fight {
    map: Map,
    board: Board,
}

impl Fight {
    fn on(map: &str, mode: Mode, pieces: &[(u32, Piece)]) -> Self {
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

    fn new(pieces: &[(u32, Piece)]) -> Self {
        Self::on(MAP, Mode::Pgr, pieces)
    }

    fn ask(&self, intent: &Intent) -> Result<Vec<Event>, Refusal> {
        validate(&self.board, &self.map, Role::Master, intent)
    }

    fn go(&mut self, intent: &Intent) -> Vec<Event> {
        let events = self
            .ask(intent)
            .unwrap_or_else(|why| bad(&format!("{intent:?}: {why}")));
        for e in &events {
            apply(&mut self.board, &self.map, e)
                .unwrap_or_else(|why| bad(&format!("{why}: {e:?}")));
        }
        events
    }

    fn order(&mut self, piece: u32, order: Order) {
        self.go(&Intent::Order { piece, order });
    }

    fn complete(&mut self, piece: u32) -> Vec<EventKind> {
        let events = self.go(&Intent::Complete { piece });
        events.into_iter().map(|e| e.kind).collect()
    }

    fn at(&self, id: u32) -> Point {
        self.board
            .pieces()
            .get(id)
            .map_or_else(|| bad("peça"), |q| q.pos)
    }

    fn door(&self, wall: usize) -> Option<DoorState> {
        self.board.doors().get(wall).map(|d| d.state)
    }

    fn free(&self, id: u32) -> bool {
        self.board.clock().phase(id) == Some(TimingPhase::Idle)
    }

    fn view(&self) -> View {
        project(&self.board, &self.map, Audience::Players, None)
    }
}

fn mine(x: i32, y: i32) -> Piece {
    piece(x, y, Owner::Player(7))
}

fn foe(x: i32, y: i32) -> Piece {
    piece(x, y, Owner::Master)
}

fn go_to(x: i32, y: i32) -> Order {
    Order::GoTo {
        dest: p(x, y),
        speed: 100,
        jump: false,
    }
}

fn along(path: &[(i32, i32)]) -> Order {
    Order::GoAlong {
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 100,
        jump: false,
    }
}

fn follow(target: u32) -> Order {
    Order::Follow { target, speed: 100 }
}

fn using(wall: usize, what: DoorUse, path: &[(i32, i32)]) -> Order {
    Order::Use {
        wall,
        what,
        path: path.iter().map(|&(x, y)| p(x, y)).collect(),
        speed: 100,
    }
}

fn halt() -> Order {
    along(&[])
}

fn action(windup: u32, blows: u32, recovery: u32, kind: ActionKind) -> Action {
    Action {
        timing: Timing::new(windup, blows, recovery).unwrap_or_else(|_| bad("régua")),
        kind,
    }
}

#[allow(clippy::type_complexity)]
fn completed(kind: &EventKind) -> (u32, Option<Point>, &[(u32, JumpDown)], &TickMore) {
    match kind {
        EventKind::Completed {
            piece,
            to,
            drops,
            more,
        } => (*piece, *to, drops, more),
        _ => bad(&format!("{kind:?}")),
    }
}

/// O caminho inteiro de uma vez, com as dobras: um evento só, o Tick não muda, e as outras ficam com a ordem e o lugar.
#[test]
fn the_whole_path_at_once() {
    let mut f = Fight::new(&[(1, mine(100, 300)), (2, foe(300, 800))]);
    f.order(1, along(&[(400, 300), (400, 900), (100, 900)]));
    f.order(2, go_to(450, 800));
    let before = f.clone();
    let kinds = f.complete(1);
    assert_eq!(kinds.len(), 1, "{kinds:?}");
    let (piece, to, drops, more) = completed(&kinds[0]);
    assert_eq!((piece, to, drops), (1, Some(p(100, 900)), &[][..]));
    let path: Vec<Point> = more.paths[0].1.iter().map(|q| q.0).collect();
    assert_eq!(path, [p(100, 300), p(400, 300), p(400, 900), p(100, 900)]);
    // o desenho vai do começo ao fim do tempo dele
    assert_eq!(more.paths[0].1.last().map(|q| q.1), Some(1000));
    assert_eq!(
        more,
        &TickMore {
            paths: more.paths.clone(),
            ..TickMore::default()
        }
    );
    assert_eq!(f.at(1), p(100, 900));
    assert_eq!(f.at(2), p(300, 800));
    assert!(!f.board.orders().contains(1));
    assert_eq!(f.board.orders().get(2), before.board.orders().get(2));
    assert_eq!(f.board.clock(), before.board.clock());
}

/// O muro, a porta fechada, a secreta e a peça no caminho barram: a peça vai até onde dá, e a ordem acaba.
#[test]
fn what_bars_still_bars() {
    for y in [200, 450, 550] {
        let mut f = Fight::new(&[(1, mine(300, y))]);
        f.order(1, go_to(700, y));
        f.complete(1);
        assert!((465..=470).contains(&f.at(1).x()), "{y}: {:?}", f.at(1));
        assert!(!f.board.orders().contains(1));
    }
    let mut f = Fight::new(&[(1, mine(300, 200)), (2, foe(300, 500))]);
    f.order(1, go_to(300, 900));
    f.complete(1);
    assert!((445..=450).contains(&f.at(1).y()), "{:?}", f.at(1));
}

/// Quem persegue vai até o alvo, uma vez.
#[test]
fn the_chase_goes_once() {
    let mut f = Fight::new(&[(1, mine(100, 300)), (2, foe(400, 900))]);
    f.order(1, follow(2));
    f.complete(1);
    let (a, b) = (f.at(1), f.at(2));
    let d2 = (a.x() - b.x()).pow(2) + (a.y() - b.y()).pow(2);
    assert!((50 * 50..=53 * 53).contains(&d2), "{a:?}");
    assert!(!f.board.orders().contains(1));
    let again = f.ask(&Intent::Complete { piece: 1 });
    assert_eq!(again, Err(Refusal::NothingToComplete));
}

/// A peça de jogador que persegue quem o grupo não vê (o Mestre deu a ordem) anda só o passo de um Tick, como no
/// fechamento: ir até lá contaria onde a escondida está. A do Mestre vai até o fim.
#[test]
fn the_chase_of_the_unseen_takes_one_step() {
    for (chaser, far) in [(mine(100, 300), 100), (foe(100, 300), 350)] {
        let mut f = Fight::new(&[(1, chaser), (2, foe(100, 700)), (3, mine(300, 300))]);
        f.go(&Intent::Hide {
            piece: 2,
            mark: false,
        });
        f.order(1, follow(2));
        let mut later = f.clone();
        f.complete(1);
        let walked = f.at(1).y() - 300;
        assert!((far - 3..=far).contains(&walked), "{walked}");
        if far == 100 {
            later.go(&Intent::CloseTick);
            assert_eq!(f.at(1), later.at(1));
            assert!(!later.board.orders().contains(1));
        }
        assert!(!f.board.orders().contains(1));
    }
}

/// Esse passo é o da fase: na Recuperação de uma queda, nenhum, esteja a escondida onde estiver; e na dívida, na mesma.
#[test]
fn the_chase_of_the_unseen_keeps_to_the_phase() {
    let ends = |x: i32, y: i32, fallen: bool| {
        let mut f = Fight::new(&[(1, mine(100, 300)), (2, foe(x, y)), (3, mine(300, 300))]);
        f.go(&Intent::Hide {
            piece: 2,
            mark: false,
        });
        f.order(1, follow(2));
        if fallen {
            f.go(&Intent::Fall { piece: 1, rest: 3 });
        } else {
            f.go(&Intent::Declare {
                piece: 1,
                action: action(1, 1, 1, ActionKind::Run),
            });
        }
        let mut later = f.clone();
        let before = f.view();
        let events = f.go(&Intent::Complete { piece: 1 });
        let tick = later.go(&Intent::CloseTick);
        // nem esbarra em quem está encostado nela
        assert_eq!(events.len(), tick.len());
        assert_eq!(f.at(1), later.at(1));
        assert!(!f.board.orders().contains(1));
        (f.at(1), lot(&f, &before, &events), f.view())
    };
    let (a, b) = (ends(100, 700, true), ends(700, 300, true));
    assert_eq!(a.0, p(100, 300));
    assert_eq!(a, b);
    for near in [350, 351, 352] {
        assert_eq!(ends(100, near, true), a, "{near}");
    }
    assert_ne!(ends(100, 700, false).0, p(100, 300));
}

/// Quem não anda (o passo 0, da ordem ou da peça) fica, e a ordem acaba.
#[test]
fn the_still_piece_stays() {
    let mut rooted = mine(100, 300);
    rooted.pace.movement_cm = 0;
    let mut slow = go_to(100, 500);
    if let Order::GoTo { speed, .. } = &mut slow {
        *speed = 0;
    }
    for (body, order) in [(rooted, go_to(100, 500)), (mine(100, 300), slow)] {
        let mut f = Fight::new(&[(1, body)]);
        f.order(1, order);
        let kinds = f.complete(1);
        assert_eq!(completed(&kinds[0]).1, None);
        assert_eq!(f.at(1), p(100, 300));
        assert!(!f.board.orders().contains(1));
    }
}

/// Só o Mestre completa, e só o que existe. A ordem de parar não é o que completar, e fica.
#[test]
fn what_is_refused() {
    let mut f = Fight::new(&[(1, mine(100, 300))]);
    let ask = Intent::Complete { piece: 1 };
    assert_eq!(f.ask(&ask), Err(Refusal::NothingToComplete));
    f.order(1, halt());
    assert_eq!(f.ask(&ask), Err(Refusal::NothingToComplete));
    assert_eq!(
        f.ask(&Intent::Complete { piece: 9 }),
        Err(Refusal::UnknownPiece)
    );
    f.order(1, go_to(100, 500));
    for role in [Role::Player(7), Role::Player(8)] {
        let got = validate(&f.board, &f.map, role, &ask);
        assert_eq!(got, Err(Refusal::MasterOnly));
    }
    assert!(f.ask(&ask).is_ok());
    // a ação com a ordem de parar: a ação acaba, e a ordem fica
    f.go(&Intent::Declare {
        piece: 1,
        action: strike(),
    });
    f.order(1, halt());
    f.complete(1);
    assert!(f.free(1));
    assert_eq!(f.board.orders().get(1), Some(&halt()));
}

/// O teto é 1 km de passo, no caminho inteiro, barrado ou não: o que passa é recusado, e nada muda.
#[test]
fn the_path_has_a_ceiling() {
    let zigzag = |n: usize| -> Vec<(i32, i32)> {
        (0..n)
            .map(|i| (100, if i % 2 == 0 { 900 } else { 300 }))
            .collect()
    };
    let mut f = Fight::new(&[(1, mine(100, 300))]);
    let mut path = zigzag(166);
    path.push((100, 700));
    f.order(1, along(&path));
    f.complete(1);
    // 166 trechos de 6 m e um de 4 m: 1.000 m justos
    assert_eq!(f.at(1), p(100, 700));
    let mut f = Fight::new(&[(1, mine(100, 300))]);
    path.push((101, 700));
    f.order(1, along(&path));
    let ask = Intent::Complete { piece: 1 };
    assert_eq!(f.ask(&ask), Err(Refusal::TooLong));
    let mut barred = vec![(100, 300), (700, 300)];
    barred.extend(zigzag(200));
    f.order(1, along(&barred));
    assert_eq!(f.ask(&ask), Err(Refusal::TooLong));
}

/// A ação acaba como feita: a peça fica livre no Tick de agora, em qualquer fase, e pode declarar outra já.
#[test]
fn the_action_is_done_now() {
    for ticks in 0..4 {
        let mut f = Fight::new(&[(1, mine(100, 300)), (2, foe(300, 800))]);
        for piece in [1, 2] {
            f.go(&Intent::Declare {
                piece,
                action: strike(),
            });
        }
        for _ in 0..ticks {
            f.go(&Intent::CloseTick);
        }
        let before = f.clone();
        if ticks == 4 {
            continue;
        }
        let kinds = f.complete(1);
        assert_eq!(
            completed(&kinds[0]),
            (1, None, &[][..], &TickMore::default())
        );
        assert!(f.free(1), "{ticks}");
        assert_eq!(f.board.clock().tick(), before.board.clock().tick());
        assert_eq!(f.board.clock().piece(2), before.board.clock().piece(2));
        let again = Intent::Declare {
            piece: 1,
            action: strike(),
        };
        assert!(f.ask(&again).is_ok());
    }
}

/// A Defesa que a ação deixaria no fim dela vale até a próxima ação, a mesma que o fim dos Ticks dela deixa.
#[test]
fn the_guard_is_the_one_the_end_leaves() {
    let kinds = [
        action(1, 3, 2, strike().kind),
        action(2, 1, 1, ActionKind::Run),
        action(1, 1, 1, ActionKind::Jump),
    ];
    let mut told = Vec::new();
    for mode in [Mode::Pgr, Mode::Simplified] {
        for action in kinds {
            let mut now = Fight::on(MAP, mode, &[(1, mine(100, 300))]);
            now.go(&Intent::Declare { piece: 1, action });
            let mut later = now.clone();
            now.complete(1);
            while !later.free(1) {
                later.go(&Intent::CloseTick);
            }
            let guard = now.board.clock().guard(1);
            assert_eq!(guard, later.board.clock().guard(1), "{mode:?} {action:?}");
            told.push(guard.unwrap_or(9));
            // dura: ainda vale com a peça livre, Ticks depois
            now.go(&Intent::CloseTick);
            now.go(&Intent::CloseTick);
            assert_eq!(now.board.clock().guard(1), guard);
        }
    }
    assert_eq!(told, [0, -4, 0, -6, -4, 0]);
}

/// A dívida da ação some com ela; a da ação que já acabou não é o que completar. A Recuperação de uma queda fica.
#[test]
fn the_debt_goes_and_the_fall_stays() {
    let mut f = Fight::new(&[(1, mine(100, 300))]);
    f.go(&Intent::Declare {
        piece: 1,
        action: action(1, 1, 3, strike().kind),
    });
    f.go(&Intent::CloseTick);
    f.go(&Intent::CloseTick);
    f.go(&Intent::OffBeat { piece: 1, ticks: 4 });
    assert_eq!(f.board.clock().debt(1), Some(4));
    let mut debt = f.clone();
    f.complete(1);
    assert_eq!(f.board.clock().debt(1), Some(0));
    assert!(f.free(1));

    while debt.board.clock().phase(1) != Some(TimingPhase::Debt) {
        debt.go(&Intent::CloseTick);
    }
    let ask = Intent::Complete { piece: 1 };
    assert_eq!(debt.ask(&ask), Err(Refusal::NothingToComplete));

    let mut f = Fight::new(&[(1, mine(100, 300))]);
    f.order(1, go_to(100, 500));
    f.go(&Intent::Fall { piece: 1, rest: 3 });
    f.complete(1);
    assert_eq!(f.at(1), p(100, 500));
    assert_eq!(f.board.clock().phase(1), Some(TimingPhase::FallRest));
}

/// A peça `piece`, que já está ao alcance da porta `wall`, com a ordem de abri-la e só a dívida de um ataque que acabou.
fn owing(f: &mut Fight, piece: u32, wall: usize) {
    f.go(&Intent::Declare {
        piece,
        action: strike(),
    });
    // livre, ela começaria já a ação na porta: com o ataque em curso, a ordem espera
    f.order(piece, using(wall, DoorUse::Open, &[]));
    f.go(&Intent::CloseTick);
    f.go(&Intent::CloseTick);
    f.go(&Intent::OffBeat { piece, ticks: 4 });
    while f.board.clock().phase(piece) != Some(TimingPhase::Debt) {
        f.go(&Intent::CloseTick);
    }
    assert!(f.board.orders().contains(piece));
    assert!(f.board.clock().action(piece).is_none());
}

/// A porta que muda pela ordem de usar não apaga a dívida de uma ação anterior, nem a comum nem a secreta. E, nos dois
/// mundos em que a secreta desconhecida já estava ou não aberta, o tempo da peça e a vista são os mesmos.
#[test]
fn the_door_does_not_pay_an_old_debt() {
    for wall in [1, 2] {
        let play = |opened: bool| {
            let y = if wall == 1 { 450 } else { 550 };
            let mut f = Fight::new(&[(1, mine(100, 60)), (3, foe(560, y))]);
            owing(&mut f, 3, wall);
            if opened {
                f.go(&Intent::Door {
                    piece: None,
                    wall,
                    action: DoorAction::Open,
                });
            }
            let (before, owed) = (f.view(), f.board.clock().debt(3));
            assert!(owed > Some(0));
            let events = f.go(&Intent::Complete { piece: 3 });
            assert_eq!(completed(&events[0].kind).3.doors.is_empty(), opened);
            assert_eq!(f.door(wall), Some(DoorState::Open));
            assert_eq!(f.board.clock().debt(3), owed, "muro {wall}");
            assert_eq!(f.board.clock().phase(3), Some(TimingPhase::Debt));
            let time = f.board.clock().guard(3);
            (lot(&f, &before, &events), f.view(), owed, time)
        };
        let (a, b) = (play(false), play(true));
        if wall == 2 {
            assert_eq!(a.0, None);
            assert_eq!(a, b);
        }
    }
}

/// A ordem e a ação juntas, como na Investida: as duas acabam.
#[test]
fn the_charge_walks_and_ends() {
    let mut f = Fight::new(&[(1, mine(100, 300)), (2, foe(300, 900))]);
    let ActionKind::Strike { ranged, .. } = strike().kind else {
        return bad("ataque");
    };
    f.go(&Intent::Declare {
        piece: 1,
        action: action(
            3,
            1,
            2,
            ActionKind::Strike {
                charge: true,
                jumping: false,
                off_hand_guard: false,
                dual: false,
                ranged,
                reload: false,
            },
        ),
    });
    f.order(1, follow(2));
    f.complete(1);
    assert!(f.at(1).y() > 800, "{:?}", f.at(1));
    assert!(f.free(1) && !f.board.orders().contains(1));
}

/// A ordem de usar: a peça vai até a porta, e ela muda já. Longe dela, a peça só anda.
#[test]
fn the_door_turns_now() {
    let mut f = Fight::new(&[(1, mine(200, 300))]);
    f.order(1, using(1, DoorUse::Open, &[(300, 450), (440, 450)]));
    let tick = f.board.clock().tick();
    let kinds = f.complete(1);
    assert_eq!(completed(&kinds[0]).3.doors, [(1, DoorState::Open, false)]);
    assert_eq!(f.door(1), Some(DoorState::Open));
    assert_eq!(f.at(1), p(440, 450));
    assert!(f.free(1));
    assert_eq!(f.board.clock().tick(), tick);
    // depressa, com barulho, que só o evento conta
    f.order(1, using(1, DoorUse::Slam, &[(430, 450), (440, 450)]));
    if f.board.orders().contains(1) {
        let kinds = f.complete(1);
        assert_eq!(completed(&kinds[0]).3.noise, [(1, 1)]);
    } else {
        // já ao alcance: a ação começou, e se completa do mesmo jeito
        let kinds = f.complete(1);
        assert_eq!(completed(&kinds[0]).3.noise, [(1, 1)]);
    }
    assert_eq!(f.door(1), Some(DoorState::Closed));

    let mut f = Fight::new(&[(1, mine(200, 300))]);
    f.order(1, using(1, DoorUse::Open, &[(200, 350)]));
    let kinds = f.complete(1);
    assert!(completed(&kinds[0]).3.doors.is_empty());
    assert_eq!(f.door(1), Some(DoorState::Closed));
    assert!(!f.board.orders().contains(1));
}

/// A ação na porta em curso, no Preparo e no Tick da Ação, muda a porta já.
#[test]
fn the_running_door_turns_now() {
    for ticks in 0..2 {
        let mut f = Fight::new(&[(1, mine(440, 450))]);
        f.order(1, using(1, DoorUse::Open, &[]));
        for _ in 0..ticks {
            f.go(&Intent::CloseTick);
        }
        assert_eq!(f.door(1), Some(DoorState::Closed));
        assert!(!f.free(1));
        f.complete(1);
        assert_eq!(f.door(1), Some(DoorState::Open));
        assert!(f.free(1));
    }
}

/// Quem abre a porta, no Tick da Ação, pode ter pago para sair da área, e ter a ordem de a fechar: feitas as duas, ela
/// está fechada, e nada mudou. A de outra porta, longe, não tira a da ação.
#[test]
fn the_order_comes_after_the_running_door() {
    let start = || {
        let mut f = Fight::new(&[(1, mine(440, 450))]);
        f.order(1, using(1, DoorUse::Open, &[]));
        f.go(&Intent::CloseTick);
        f.go(&Intent::OffBeatMove {
            piece: 1,
            route: vec![p(440, 450), p(250, 450)],
            expect: p(440, 450),
            area: true,
        });
        f
    };
    let mut f = start();
    f.order(1, using(1, DoorUse::Close, &[(440, 450)]));
    let kinds = f.complete(1);
    assert!(completed(&kinds[0]).3.doors.is_empty(), "{kinds:?}");
    assert_eq!(f.door(1), Some(DoorState::Closed));
    let mut f = start();
    f.order(1, using(6, DoorUse::Open, &[(250, 300)]));
    f.complete(1);
    assert_eq!(f.at(1), p(250, 300));
    assert_eq!(f.door(1), Some(DoorState::Open));
    assert_eq!(f.door(6), Some(DoorState::Closed));
}

/// A peça no vão, que o grupo vê, segura a porta: nada muda, e a ação acaba. A que ele não vê não a segura, e o evento diz
/// ao Mestre quem está no vão.
#[test]
fn the_gap_holds_as_in_the_tick() {
    for hidden in [false, true] {
        let mut f = Fight::new(&[(1, mine(420, 420)), (2, foe(700, 900))]);
        f.go(&Intent::Door {
            piece: None,
            wall: 1,
            action: DoorAction::Open,
        });
        f.order(1, using(1, DoorUse::Close, &[]));
        f.go(&Intent::Reposition {
            piece: 2,
            to: p(500, 450),
        });
        if hidden {
            f.go(&Intent::Hide {
                piece: 2,
                mark: false,
            });
        }
        let kinds = f.complete(1);
        let more = completed(&kinds[0]).3;
        let state = if hidden {
            DoorState::Closed
        } else {
            DoorState::Open
        };
        assert_eq!(f.door(1), Some(state));
        assert_eq!(more.in_gap.len(), usize::from(hidden));
        assert!(f.free(1));
    }
}

/// A ação na porta da ordem de usar deixa no tempo da peça o que deixaria nos Ticks dela: a Defesa que a Corrida deixou
/// acaba. Na secreta que o grupo não conhece, não, porque ele veria a mudança.
#[test]
fn the_door_leaves_the_time_as_its_ticks_would() {
    for (wall, y, guard) in [(1, 450, 0), (2, 550, -4)] {
        let mut f = Fight::new(&[(3, foe(560, 300))]);
        f.go(&Intent::Declare {
            piece: 3,
            action: action(1, 1, 1, ActionKind::Run),
        });
        f.complete(3);
        assert_eq!(f.board.clock().guard(3), Some(-4));
        f.order(3, using(wall, DoorUse::Open, &[(560, y)]));
        let mut later = f.clone();
        f.complete(3);
        assert_eq!(f.door(wall), Some(DoorState::Open));
        assert_eq!(f.board.clock().guard(3), Some(guard), "muro {wall}");
        while later.door(wall) == Some(DoorState::Closed) {
            later.go(&Intent::CloseTick);
        }
        assert_eq!(later.board.clock().guard(3), Some(guard), "muro {wall}");
    }
}

/// O aliado que abre a secreta desconhecida: o grupo a vê abrir, e ela se revela.
#[test]
fn the_secret_door_shows_when_it_opens() {
    let mut f = Fight::new(&[(1, mine(300, 550)), (3, foe(560, 550))]);
    f.order(3, using(2, DoorUse::Open, &[]));
    let kinds = f.complete(3);
    assert_eq!(completed(&kinds[0]).3.doors, [(2, DoorState::Open, true)]);
    let mut f = Fight::new(&[(1, mine(100, 60)), (3, foe(560, 550))]);
    f.order(3, using(2, DoorUse::Open, &[]));
    let before = f.view();
    let events = f.go(&Intent::Complete { piece: 3 });
    assert_eq!(
        completed(&events[0].kind).3.doors,
        [(2, DoorState::Open, false)]
    );
    // o grupo não a vê: nem um byte
    let (lot, view) = filter(Some(&before), &f.board, &f.map, Audience::Players, &events);
    assert_eq!((lot, view), (None, before));
}

/// O mapa com uma plataforma de 3 m à esquerda de x = 500.
const LEDGE: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 1000, "altura": 1000,
    "regioes": [{"tipo": "piso", "pontos": [[0, 0], [1000, 0], [1000, 1000], [0, 1000]]},
    {"tipo": "piso", "altura": 300, "pontos": [[0, 0], [500, 0], [500, 1000], [0, 1000]]}], "beiras": [], "muros": []}"#;

/// O salto para baixo encerra a ordem no pouso, com a mesma queda que o Tick daria, e o Mestre decide o dano.
#[test]
fn the_jump_ends_it_with_the_fall() {
    let mut f = Fight::on(LEDGE, Mode::Pgr, &[(1, mine(300, 500))]);
    f.order(
        1,
        Order::GoTo {
            dest: p(800, 500),
            speed: 250,
            jump: true,
        },
    );
    let mut later = f.clone();
    let kinds = f.complete(1);
    let (_, to, drops, _) = completed(&kinds[0]);
    let tick = later.go(&Intent::CloseTick);
    let EventKind::TickClosed { drops: want, .. } = &tick[0].kind else {
        return bad("tick");
    };
    assert_eq!(drops, want);
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].1.height, 300);
    assert_eq!(to, Some(drops[0].1.land));
    assert_eq!(f.at(1), later.at(1));
    // sem o salto, a beira barra
    let mut f = Fight::on(LEDGE, Mode::Pgr, &[(1, mine(300, 500))]);
    f.order(1, go_to(800, 500));
    let kinds = f.complete(1);
    assert!(completed(&kinds[0]).2.is_empty());
    assert!((490..=500).contains(&f.at(1).x()), "{:?}", f.at(1));
}

/// Quem o grupo não via barra a peça: o `esbarrou` vem depois, e desfazer e refazer levam os dois.
#[test]
fn the_bump_comes_after_and_goes_with_it() {
    let mut f = Fight::new(&[(1, mine(100, 300)), (2, foe(100, 700))]);
    f.go(&Intent::Hide {
        piece: 2,
        mark: false,
    });
    f.order(1, go_to(100, 900));
    let base = f.board.clone();
    let log = f.go(&Intent::Complete { piece: 1 });
    let [first, bump] = &log[..] else {
        return bad(&format!("{log:?}"));
    };
    assert!(matches!(
        bump.kind,
        EventKind::Bumped {
            piece: 1,
            into: Bump::Piece(2),
            pos
        } if pos == f.at(1)
    ));
    let ask = |seq, until| undo(&base, &f.map, Role::Master, &log, seq, until);
    assert_eq!(ask(first.seq, None).err(), Some(Refusal::NotLast));
    let (gone, back) = ask(first.seq, Some(bump.seq)).unwrap_or_else(|w| bad(&format!("{w}")));
    assert_eq!(gone.len(), 2);
    assert_eq!(back.pieces(), base.pieces());
    assert_eq!(back.orders(), base.orders());
    assert_eq!(back.clock(), base.clock());
    let mut all = log.clone();
    all.extend(gone);
    let (again, board) = restore(&base, &f.map, Role::Master, &all, first.seq)
        .unwrap_or_else(|w| bad(&format!("{w}")));
    assert_eq!(again.len(), 2);
    assert_eq!(board.pieces(), f.board.pieces());
    assert_eq!(board.orders(), f.board.orders());
}

/// Um evento só: a peça sai da vista e a ordem de quem a perseguia vira a ida à marca dentro dele. O que o grupo não via não
/// vira nada, e desfazer devolve tudo.
#[test]
fn the_mark_goes_inside_the_event() {
    for seen in [true, false] {
        let mut f = Fight::new(&[(1, mine(300, 300)), (2, foe(400, 450)), (4, foe(900, 900))]);
        f.go(&Intent::Door {
            piece: None,
            wall: 1,
            action: DoorAction::Open,
        });
        f.order(1, follow(2));
        f.order(4, follow(2));
        f.order(2, along(&[(600, 450), (600, 900)]));
        if !seen {
            f.go(&Intent::Hide {
                piece: 2,
                mark: false,
            });
            f.order(1, follow(2));
        }
        let base = f.board.clone();
        let log = f.go(&Intent::Complete { piece: 2 });
        let done: Vec<&Event> = log
            .iter()
            .filter(|e| !matches!(e.kind, EventKind::Bumped { .. }))
            .collect();
        assert_eq!(done.len(), 1, "{log:?}");
        let marks = &completed(&done[0].kind).3.going;
        assert_eq!(f.board.orders().get(4), Some(&follow(2)));
        if seen {
            let mark = p(400, 450);
            assert_eq!(marks, &[Going::ToMark { piece: 1, mark }]);
            assert_eq!(f.board.orders().get(1), Some(&go_to(400, 450)));
        } else {
            assert!(marks.is_empty());
            assert_eq!(f.board.orders().get(1), Some(&follow(2)));
        }
        let last = log.last().map(|e| e.seq);
        let (gone, back) = undo(&base, &f.map, Role::Master, &log, done[0].seq, last)
            .unwrap_or_else(|w| bad(&format!("{w}")));
        assert_eq!(gone.len(), log.len());
        assert_eq!(back.orders(), base.orders());
    }
}

/// O que o `apply` recusa: o evento que não casa com o estado não muda nada.
#[test]
fn the_forged_event_is_refused() {
    let mut f = Fight::new(&[
        (1, mine(300, 300)),
        (2, foe(400, 800)),
        (3, foe(560, 450)),
        (4, foe(900, 900)),
    ]);
    f.order(1, go_to(300, 500));
    f.order(2, go_to(400, 900));
    f.order(3, using(1, DoorUse::Open, &[]));
    let drop = JumpDown {
        segment: 0,
        edge: p(300, 400),
        land: p(300, 500),
        height: 300,
    };
    let event = |piece, to: Option<Point>, drops, more| EventKind::Completed {
        piece,
        to,
        drops,
        more,
    };
    let more = TickMore::default;
    let opened = TickMore {
        doors: vec![(1, DoorState::Open, false)],
        ..more()
    };
    let to = Some(p(300, 500));
    let try_it = |kind: EventKind| {
        let mut b = f.board.clone();
        let e = Event {
            v: 1,
            seq: b.seq() + 1,
            kind,
        };
        let ok = apply(&mut b, &f.map, &e).is_ok();
        assert!(ok || b == f.board);
        ok
    };
    assert!(try_it(event(1, to, vec![], more())));
    assert!(try_it(event(1, None, vec![], more())));
    assert!(try_it(event(1, to, vec![(1, drop)], more())));
    assert!(try_it(event(3, None, vec![], opened.clone())));
    let mark = |piece, mark| TickMore {
        going: vec![Going::ToMark { piece, mark }],
        ..more()
    };
    for (n, kind) in [
        event(9, to, vec![], more()),
        // sem o que completar
        event(4, None, vec![], more()),
        // a que age na porta não tem ordem de andar
        event(3, to, vec![], more()),
        // não saiu do lugar
        event(1, Some(p(300, 300)), vec![], more()),
        // o salto sem sair do lugar, o de outra, e dois
        event(1, None, vec![(1, drop)], more()),
        event(1, to, vec![(2, drop)], more()),
        event(1, to, vec![(1, drop), (1, drop)], more()),
        // a porta que ela não usa, a que não muda, e o barulho de quem não a fecha
        event(1, to, vec![], opened.clone()),
        event(
            3,
            None,
            vec![],
            TickMore {
                doors: vec![(1, DoorState::Closed, false)],
                ..more()
            },
        ),
        event(
            3,
            None,
            vec![],
            TickMore {
                noise: vec![(1, 3)],
                ..opened.clone()
            },
        ),
        event(
            1,
            to,
            vec![],
            TickMore {
                users: vec![1],
                ..more()
            },
        ),
        event(
            1,
            to,
            vec![],
            TickMore {
                going: vec![Going::Same {
                    piece: 2,
                    passed: 0,
                }],
                ..more()
            },
        ),
        event(
            1,
            to,
            vec![],
            TickMore {
                paths: vec![(2, vec![(p(400, 800), 0), (p(300, 500), 1000)])],
                ..more()
            },
        ),
        // a marca de quem não persegue
        event(1, to, vec![], mark(3, p(400, 800))),
        event(1, to, vec![], mark(1, p(400, 800))),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(!try_it(kind), "{n}");
    }
    // a marca onde o alvo está, de quem o persegue e o via; e a mesma, longe dele ou fora da vista
    let mut g = Fight::new(&[(1, mine(300, 300)), (2, foe(400, 800))]);
    g.order(1, follow(2));
    g.order(2, go_to(400, 900));
    let try_mark = |g: &Fight, at| {
        let mut b = g.board.clone();
        let kind = event(2, Some(p(400, 900)), vec![], mark(1, at));
        let e = Event {
            v: 1,
            seq: b.seq() + 1,
            kind,
        };
        apply(&mut b, &g.map, &e).is_ok()
    };
    assert!(try_mark(&g, p(400, 800)));
    assert!(!try_mark(&g, p(400, 810)));
    // a da peça que completa acaba, e não vira marca
    let own = Event {
        v: 1,
        seq: g.board.seq() + 1,
        kind: event(1, Some(p(300, 500)), vec![], mark(1, p(400, 800))),
    };
    assert!(apply(&mut g.board.clone(), &g.map, &own).is_err());
    g.go(&Intent::Hide {
        piece: 2,
        mark: false,
    });
    g.order(1, follow(2));
    assert!(!try_mark(&g, p(400, 800)));
}

/// O formato: o que é vazio não vem, a volta é a mesma, a leitura é estrita, e a renumeração troca todos os números.
#[test]
fn the_wire_is_strict() {
    let text = |kind: EventKind| {
        wire::event_to_json(&Event { v: 1, seq: 5, kind }).unwrap_or_else(|e| bad(&format!("{e}")))
    };
    let bare = text(EventKind::Completed {
        piece: 1,
        to: None,
        drops: vec![],
        more: TickMore::default(),
    });
    assert_eq!(bare, r#"{"v":1,"seq":5,"tipo":"completada","peca":1}"#);
    let full = EventKind::Completed {
        piece: 1,
        to: Some(p(7, 8)),
        drops: vec![(
            1,
            JumpDown {
                segment: 0,
                edge: p(5, 6),
                land: p(7, 8),
                height: 300,
            },
        )],
        more: TickMore {
            going: vec![Going::ToMark {
                piece: 2,
                mark: p(3, 4),
            }],
            doors: vec![(1, DoorState::Closed, false)],
            noise: vec![(1, 1)],
            in_gap: vec![(1, 3)],
            paths: vec![(1, vec![(p(3, 4), 0), (p(7, 8), 1000)])],
            users: vec![],
        },
    };
    let json = text(full.clone());
    let read = wire::event_from_json(&json).map(|e| e.kind);
    assert_eq!(read, Ok(full.clone()));
    let moved = renumber_kind(&full, &|n| n + 10);
    let (piece, _, drops, more) = completed(&moved);
    assert_eq!((piece, drops[0].0, more.paths[0].0), (11, 11, 11));
    assert_eq!(
        (more.going[0].piece(), more.noise[0], more.in_gap[0]),
        (12, (1, 11), (1, 13))
    );
    for (from, to) in [
        (r#""peca":1,"destino""#, r#""destino""#),
        (r#""destino":[7,8]"#, r#""destino":[7,9]"#),
        (r#""destino":[7,8]"#, r#""destino":null"#),
        (r#""seguem":[[2,0,[3,4]]]"#, r#""seguem":[]"#),
        (r#""seguem":"#, r#""usam":[2],"seguem":"#),
        (r#""seguem":"#, r#""tick":2,"seguem":"#),
        (
            r#""altura":300}]"#,
            r#""altura":300},{"peca":2,"trecho":0,"beira":[5,6],"pouso":[7,8],"altura":300}]"#,
        ),
    ] {
        let other = json.replacen(from, to, 1);
        assert_ne!(other, json, "{from}");
        assert!(wire::event_from_json(&other).is_err(), "{other}");
    }
    let empty = bare.replacen("}", r#","saltos":[]}"#, 1);
    assert!(wire::event_from_json(&empty).is_err());
    let ask = Intent::Complete { piece: 4 };
    let json = wire::intent_to_json(&ask).unwrap_or_else(|e| bad(&format!("{e}")));
    assert_eq!(json, r#"{"v":1,"tipo":"completar","peca":4}"#);
    assert_eq!(wire::intent_from_json(&json), Ok(ask));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1000))]

    /// Completar é um Tick só da peça, com passo de sobra: ela termina no mesmo lugar, com peças escondidas, a secreta e as
    /// portas no trajeto, e esbarra no mesmo. Assim, o que a barra não conta mais do que contaria no Tick.
    #[test]
    fn completing_is_one_long_tick(
        path in prop::collection::vec((30..970_i32, 30..970_i32), 1..6),
        foes in prop::collection::vec((30..970_i32, 30..970_i32, any::<bool>()), 0..7),
        open in any::<[bool; 2]>(),
        kind in 0..4_u8,
        radius in 10..45_i32,
    ) {
        let mut me = mine(300, 300);
        me.radius = radius;
        let mut f = Fight::new(&[(1, me)]);
        for (wall, open) in [1, 2].into_iter().zip(open) {
            if open {
                f.go(&Intent::Door { piece: None, wall, action: DoorAction::Open });
            }
        }
        for (id, &(x, y, hidden)) in (2..).zip(&foes) {
            let body = foe(x, y);
            let it = if hidden { Intent::PlaceHidden { piece: id, body } } else { Intent::Place { piece: id, body } };
            if let Ok(events) = f.ask(&it) {
                for e in &events {
                    apply(&mut f.board, &f.map, e).unwrap_or_else(|why| bad(&format!("{why}")));
                }
            }
        }
        let last = path[path.len() - 1];
        let order = match kind {
            0 if f.board.pieces().contains(2) => follow(2),
            1 => go_to(last.0, last.1),
            _ => along(&path),
        };
        f.order(1, order);
        let mut now = f.clone();
        let mut kinds = now.complete(1);
        // a mesma peça, com o passo no teto, num Tick
        let mut fast = f.clone();
        me.pace.movement_cm = 100_000;
        fast.go(&Intent::Remove { piece: 1 });
        fast.go(&Intent::Place { piece: 1, body: me });
        fast.go(&Intent::Initiative { rolls: vec![(1, 12, 1)] });
        while !fast.free(1) {
            fast.go(&Intent::CloseTick);
        }
        let mut quick = f.board.orders().get(1).cloned().unwrap_or_else(halt);
        let unseen = kind == 0 && matches!(quick, Order::Follow { .. })
            && !f.view().pieces.iter().any(|q| q.piece == 2);
        if let Order::GoTo { speed, .. } | Order::GoAlong { speed, .. } | Order::Follow { speed, .. } = &mut quick
            && !unseen
        {
            *speed = 100_000;
        }
        fast.order(1, quick);
        let mut tick: Vec<EventKind> = fast.go(&Intent::CloseTick).into_iter().map(|e| e.kind).collect();
        let (a, b) = (now.at(1), fast.at(1));
        // cada esbarrão é no lugar em que ela parou na própria execução; e, tirado o lugar, os dois contam os mesmos
        kinds.remove(0);
        tick.remove(0);
        for (all, end) in [(&kinds, a), (&tick, b)] {
            for k in all {
                if let EventKind::Bumped { piece, pos, .. } = k {
                    prop_assert_eq!((*piece, *pos), (1, end));
                }
            }
        }
        for k in kinds.iter_mut().chain(&mut tick) {
            if let EventKind::Bumped { pos, .. } = k {
                *pos = a;
            }
        }
        prop_assert_eq!(kinds, tick);
        let far = (a.x() - b.x()).abs().max((a.y() - b.y()).abs());
        // colada a alguém no começo, a parada depende do ponto inteiro, e o passo muda o ponto
        let glued = f.board.pieces().iter().any(|(id, q)| {
            let (x, y) = (i64::from(q.pos.x()) - 300, i64::from(q.pos.y()) - 300);
            *id != 1 && x * x + y * y < i64::from(q.radius + radius + 2).pow(2)
        });
        prop_assert!(far <= NEAR || glued, "{a:?} {b:?} {:?}", f.board.pieces());
        for (id, q) in f.board.pieces().iter().filter(|q| *q.0 != 1) {
            prop_assert_eq!(now.at(*id), q.pos);
        }
        prop_assert_eq!(now.board.orders().len(), 0);
    }
}

/// O arredondamento: o passo dos dois não é o mesmo, e a parada cai em instantes vizinhos.
const NEAR: i32 = 1;

/// A porta que no segundo mundo já estava aberta, porque o Mestre a abriu fora da vista: a peça chega a ela e não gasta a
/// ação. No que o grupo vê só muda o que o começo de uma ação muda no tempo da peça (o `agiu`, a Defesa de quem correu antes e
/// a ação fora de hora usada), e os Ticks contam o mesmo.
#[test]
fn the_door_already_open_tells_the_same_as_the_ticks() {
    let fields = |v: &str| {
        let time = v.find(r#""agiu":"#).unwrap_or_else(|| bad("agiu"));
        let flag = |name: &str| v.contains(&format!(r#""{name}":true"#));
        let guard = v[time..].contains(r#""defesa_ate_agir":-4"#);
        (flag("agiu"), guard, flag("fora_de_hora_usada"))
    };
    let arrive = |opened: bool, ticks: bool, past: u8| {
        let mut f = Fight::new(&[(1, mine(300, 450))]);
        if past > 0 {
            let kind = if past == 1 {
                ActionKind::Run
            } else {
                strike().kind
            };
            f.go(&Intent::Declare {
                piece: 1,
                action: action(1, 1, 2, kind),
            });
        }
        if past == 1 {
            f.complete(1);
        }
        if past == 2 {
            f.go(&Intent::CloseTick);
            f.go(&Intent::CloseTick);
            f.go(&Intent::OffBeat { piece: 1, ticks: 1 });
            while !f.free(1) {
                f.go(&Intent::CloseTick);
            }
        }
        if opened {
            let (piece, wall, action) = (None, 6, DoorAction::Open);
            f.go(&Intent::Door {
                piece,
                wall,
                action,
            });
        }
        let path = [(300, 150), (270, 140)];
        f.order(1, using(6, DoorUse::Open, &path));
        let before = f.view();
        if ticks {
            for _ in 0..8 {
                f.go(&Intent::CloseTick);
            }
        } else {
            let events = f.go(&Intent::Complete { piece: 1 });
            let turned = !completed(&events[0].kind).3.doors.is_empty();
            assert_eq!(turned, !opened);
        }
        assert_eq!(f.door(6), Some(DoorState::Open));
        let after = wire::view_to_json(&f.view()).unwrap_or_else(|e| bad(&format!("{e}")));
        let rest = after
            .replace(r#""agiu":true"#, r#""agiu":false"#)
            .replace(r#""defesa_ate_agir":-4"#, r#""defesa_ate_agir":0"#)
            .replace(
                r#""fora_de_hora_usada":true"#,
                r#""fora_de_hora_usada":false"#,
            );
        (before, fields(&after), rest)
    };
    let still = [
        (false, false, false),
        (true, true, false),
        (true, false, true),
    ];
    for ticks in [false, true] {
        for (past, still) in (0..).zip(still) {
            let (a, b) = (arrive(false, ticks, past), arrive(true, ticks, past));
            assert_eq!((a.1, b.1), ((true, false, false), still), "{ticks} {past}");
            assert_eq!((&a.0, &a.2), (&b.0, &b.2), "{ticks} {past}");
        }
    }
}

/// A escondida no vão segura a porta que a peça do Mestre fecha: num mundo a porta se fecha, e no outro fica aberta. O grupo
/// vê a porta, e o completar conta o mesmo que o fechamento do Tick.
#[test]
fn the_hidden_in_the_gap_holds_the_door_as_in_the_tick() {
    let shut = |hidden: bool, tick: bool| {
        let mut f = Fight::new(&[(1, mine(300, 450)), (3, foe(560, 450))]);
        let (piece, wall, action) = (None, 1, DoorAction::Open);
        f.go(&Intent::Door {
            piece,
            wall,
            action,
        });
        f.order(3, using(1, DoorUse::Slam, &[]));
        // entra no vão depois de a ação começar
        if hidden {
            let (piece, body) = (11, foe(500, 450));
            f.go(&Intent::PlaceHidden { piece, body });
        }
        let before = f.view();
        let events = if tick {
            f.go(&Intent::CloseTick)
        } else {
            f.go(&Intent::Complete { piece: 3 })
        };
        let sent = lot(&f, &before, &events).is_some_and(|l| l.contains("portas"));
        (f.door(1), f.view().doors, sent)
    };
    for tick in [false, true] {
        let (a, b) = (shut(false, tick), shut(true, tick));
        assert_eq!((a.0, a.2), (Some(DoorState::Closed), true), "{tick}");
        assert_eq!((b.0, b.2), (Some(DoorState::Open), false), "{tick}");
    }
    assert_eq!(shut(false, false), shut(false, true));
    assert_eq!(shut(true, false), shut(true, true));
}

/// O lote do grupo pelos eventos, desde a vista `before`.
fn lot(f: &Fight, before: &View, events: &[Event]) -> Option<String> {
    let (lot, _) = filter(Some(before), &f.board, &f.map, Audience::Players, events);
    lot.map(|b| wire::batch_to_json(&b).unwrap_or_else(|e| bad(&format!("{e}"))))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// Dois mundos: o segundo tem peças a mais, que o grupo não vê, e gestos do Mestre só com elas. Completar, desfazer e
    /// refazer, um pedido por vez, mandam os mesmos bytes, salvo nos casos que o contrato lista (`Complete`, no CONTRACTS.md).
    /// O pedido passa num se passa no outro.
    #[test]
    fn completing_in_two_worlds(
        steps in prop::collection::vec((arb_pick(), arb_pick(), 0..12_u8, 1..4_usize), 1..16),
        owed in prop::option::of((0..3_usize, any::<bool>())),
    ) {
        let m = Map::from_json(MAP).unwrap_or_else(|e| bad(&format!("{e}")));
        let (mut a, mut b) = worlds(&m);
        // uma peça começa ao lado de uma porta, com a ordem de abri-la e só a dívida de um ataque que acabou
        if let Some((k, again)) = owed {
            let (id, x, y, wall) = [(1, 460, 450, 1), (4, 540, 550, 2), (4, 540, 450, 1)][k];
            for w in [&mut a, &mut b] {
                let order = using(wall, DoorUse::Open, &[]);
                let first = [
                    Intent::Reposition { piece: id, to: p(x, y) },
                    Intent::Declare { piece: id, action: strike() },
                    Intent::Order { piece: id, order },
                    Intent::CloseTick,
                    Intent::CloseTick,
                    Intent::OffBeat { piece: id, ticks: 4 },
                ];
                while w.board.clock().phase(id) != Some(TimingPhase::Idle) {
                    prop_assert!(w.act(&m, Role::Master, &Intent::CloseTick, false));
                }
                for it in &first {
                    prop_assert!(w.act(&m, Role::Master, it, false), "{it:?}");
                }
                while w.board.clock().phase(id) != Some(TimingPhase::Debt) {
                    prop_assert!(w.act(&m, Role::Master, &Intent::CloseTick, false));
                }
                let debt = w.board.clock().debt(id);
                prop_assert!(debt > Some(0) && w.board.orders().contains(id));
            }
            prop_assert_eq!(&a.lots, &b.lots);
            prop_assert_eq!(&a.view, &b.view);
            let (mut x, mut y) = (a.clone(), b.clone());
            for w in [&mut x, &mut y] {
                let debt = w.board.clock().debt(id);
                let done = w.act(&m, Role::Master, &Intent::Complete { piece: id }, false);
                prop_assert!(done);
                prop_assert_eq!(w.board.clock().debt(id), debt);
            }
            // a porta que se abriu pode dar vista a quem só o segundo mundo tem, como no contrato
            if !y.view.pieces.iter().any(|q| q.piece > 10) {
                prop_assert_eq!(&x.lots, &y.lots);
                prop_assert_eq!(&x.view, &y.view);
                if again {
                    (a, b) = (x, y);
                }
            }
        }
        for (shared, only, what, turns) in &steps {
            if what % 2 == 0 {
                let mut only = *only;
                // as peças 5 e 6 são dos dois mundos
                if (26..=28).contains(&only.0) {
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
            if *what < 9 {
                let it = intent_of(&a.board, &[1, 2, 3, 4], shared);
                if hides_the_new(&a, &it) {
                    continue;
                }
                // a peça parada ganha antes o que completar: uma ordem, a ação na porta ou um golpe
                if let Intent::Complete { piece } = it
                    && a.board.orders().get(piece).is_none()
                    && a.board.clock().action(piece).is_none()
                {
                    let &(_, k, x, y, n) = shared;
                    let first = intent_of(&a.board, &[1, 2, 3, 4], &(17 + n % 5, k, x, y, n));
                    let ok = (a.act(&m, Role::Master, &first, false), b.act(&m, Role::Master, &first, false));
                    prop_assert_eq!(ok.0, ok.1);
                    prop_assert_eq!(&a.lots, &b.lots);
                    prop_assert_eq!(&a.view, &b.view);
                }
                let (mut x, mut y) = (a.clone(), b.clone());
                let ok = (x.act(&m, Role::Master, &it, false), y.act(&m, Role::Master, &it, false));
                if matches!(it, Intent::Complete { .. }) {
                    prop_assert_eq!(ok.0, ok.1);
                    // onde a peça parou, as portas que ela mudou e como todas ficaram
                    let shape = |w: &World| {
                        let n = w.done.last().map_or(0, |d| d.seqs.len());
                        let to = completed(&w.log[w.log.len() - n].kind);
                        let (to, turned) = (to.1, to.3.doors.clone());
                        (to, turned, [1, 2, 6].map(|d| w.board.doors().get(d).map(|d| d.state)))
                    };
                    // a peça que anda também pode chegar a ver quem só o segundo mundo tem atrás do muro; e o aliado a mais
                    // dá vista ao grupo
                    let found = y.view.pieces.iter().any(|q| q.piece > 10)
                        || y.board.allies().iter().any(|q| *q.0 > 10);
                    if ok.0 && !found && shape(&x) == shape(&y) {
                        prop_assert_eq!(&x.lots, &y.lots);
                        prop_assert_eq!(&x.view, &y.view);
                    }
                }
                // o que o escondido muda na ida (barra, corta, aparece) tem prova própria
                if ok != (true, true) || x.lots != y.lots || x.view != y.view {
                    continue;
                }
                (a, b) = (x, y);
            } else {
                for _ in 0..*turns {
                    prop_assert_eq!(a.turn_shared(&m, *what != 11), b.turn_shared(&m, *what != 11));
                    prop_assert_eq!(&a.lots, &b.lots);
                    prop_assert_eq!(&a.view, &b.view);
                }
            }
            for w in [&a, &b] {
                let again = replay(&w.base, &m, &w.log).unwrap_or_else(|e| bad(&format!("{e}")));
                prop_assert_eq!(wire::hash_text(&again), wire::hash_text(&w.board));
            }
        }
        for lot in a.lots.iter().chain(&b.lots) {
            for word in ["completada", "barulho", "no_vao", "caminhos", "esbarrou"] {
                prop_assert!(!lot.contains(word), "{}", lot);
            }
        }
    }
}

/// O esconder sem marca logo depois de pôr a mesma peça à vista, em dois gestos: no histórico é o par da posta escondida.
fn hides_the_new(w: &World, it: &Intent) -> bool {
    let h = history(w.base.seq(), &w.log).unwrap_or_default();
    let last = h.valid.last().copied();
    let put = w.log.iter().find(|e| Some(e.seq) == last).map(|e| &e.kind);
    matches!((put, it), (Some(EventKind::Placed { piece, .. }), Intent::Hide { piece: who, mark: false }) if piece == who)
}
