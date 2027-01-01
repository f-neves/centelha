//! O que o último Tick fez e a vista não conta em nenhum lugar: a peça de quem olha que parou antes do fim do caminho, a
//! porta que não fechou e o golpe que é agora.
//!
//! Tudo sai só do que o grupo vê: a vista de antes, o lote e a vista de depois. Dois mundos que mandam o mesmo lote dão a
//! mesma frase, e a da parada é sempre a mesma, seja qual for o motivo: uma diferente contaria que há alguém escondido.

use centelha_grid::Point;
use centelha_grid::board::batch::ViewBatch;
use centelha_grid::board::preview::board_of;
use centelha_grid::board::view::View;
use centelha_grid::board::{EventKind, Intent};
use centelha_grid::map::{DoorState, Map};
use centelha_grid::tick::Order;
use centelha_grid::timing::TimingPhase;

use super::{Seat, doors_match};
use crate::combat::{self, Held};

/// A parada, para o dono da peça.
pub const STOPPED: &str = "Sua peça parou antes do fim do caminho.";

/// A caminhada fora da luta que saiu da tela e ainda não se sabe onde acabou.
///
/// O servidor corta a rota em quem o grupo não vê, e nem ele nem a tela dizem por quê: só se compara onde a peça está com
/// o fim que se pediu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trip {
    piece: u32,
    route: Vec<Point>,
}

impl Trip {
    /// A de um gesto, se ele é de andar. A que acaba onde começa não conta: do lugar da peça não dá para saber se ela deu a
    /// volta ou nem saiu.
    pub fn of(intent: &Intent) -> Option<Self> {
        let Intent::Move { piece, route, .. } = intent else {
            return None;
        };
        let (&start, &end) = route.first().zip(route.last())?;
        if same_place(start, end) {
            return None;
        }
        Some(Self {
            piece: *piece,
            route: route.clone(),
        })
    }

    /// A peça parou na rota, antes do fim. Nada, se ela ainda está de onde saiu. A que não está na rota foi posta em outro
    /// lugar, e não parou.
    pub fn stopped(&self, seat: &Seat) -> Option<bool> {
        let (&start, &end) = self.route.first().zip(self.route.last())?;
        let Some(p) = seat.piece(self.piece) else {
            return Some(false);
        };
        if p.pos == start {
            return None;
        }
        let on = |w: &[Point]| near_line(p.pos, w[0], w[1]);
        Some(!same_place(p.pos, end) && self.route.windows(2).any(on))
    }
}

/// O ponto está sobre o trecho de `a` a `b`, a menos do arredondamento ao centímetro.
fn near_line(p: Point, a: Point, b: Point) -> bool {
    let to = |q: Point| (f64::from(q.x() - a.x()), f64::from(q.y() - a.y()));
    let ((px, py), (bx, by)) = (to(p), to(b));
    let len = bx.hypot(by);
    let (along, across) = (px * bx + py * by, px * by - py * bx);
    // as duas contas vêm multiplicadas pelo comprimento do trecho
    across.abs() <= 1.5 * len && along >= -1.5 * len && along <= (len + 1.5) * len
}

/// O que há para dizer desde o último desenho.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Since {
    tick: bool,
    /// As peças de quem olha que pararam, e onde acabava o caminho de cada uma, se a vista o diz.
    stopped: Vec<(u32, Option<Point>)>,
    held: Vec<Held>,
}

impl Since {
    /// Junta o que o lote fez, entre as duas vistas. Diz se ele muda o que se diz: a vista inteira (o desfazer) apaga, e o
    /// lote sem Tick não muda nada.
    pub(super) fn add(
        &mut self,
        (before, after): (&View, &View),
        batch: &ViewBatch,
        map: &Map,
        me: Option<u32>,
    ) -> bool {
        let ViewBatch::Diff { narration, .. } = batch else {
            *self = Self::default();
            return true;
        };
        self.forget(after);
        let closed = |k: &EventKind| matches!(k, EventKind::TickClosed { .. });
        if !narration.iter().any(closed) {
            return false;
        }
        self.tick = true;
        self.stopped.extend(stopped(before, after, me));
        // as portas de um mapa não se conferem sobre os muros de outro
        if doors_match(before, map) && doors_match(after, map) {
            let (was, now) = (board_of(before, map), board_of(after, map));
            for h in combat::held(&was, &now, map, combat::closing(&was)) {
                self.held.retain(|o| o.wall != h.wall);
                self.held.push(h);
            }
        }
        true
    }

    /// O que um lote de antes deixou por dizer e já não vale: a porta que não está mais aberta, e a parada de quem ganhou
    /// outra ordem, chegou ao ponto ou saiu da vista.
    fn forget(&mut self, now: &View) {
        let open = |wall| {
            let mut doors = now.doors.iter();
            doors.any(|d| d.wall == wall && d.state == DoorState::Open)
        };
        self.held.retain(|h| open(h.wall));
        self.stopped.retain(|&(id, end)| halted(now, id, end));
    }

    /// As frases, com os nomes que `seat` mostra.
    pub(super) fn text(&self, seat: &Seat) -> String {
        let mut said = Vec::new();
        if !self.stopped.is_empty() {
            said.push(STOPPED.to_owned());
        }
        let who = |id| seat.called(id, "a ", "");
        said.extend(
            self.held
                .iter()
                .map(|h| combat::held_line(h, seat.map(), &who)),
        );
        if self.tick {
            let timed = seat.timed();
            let mut blows = combat::on_blow(seat.board());
            blows.retain(|id| timed.contains(id));
            said.extend(combat::strike_line(&blows, &|id| {
                seat.called(id, "da ", "de ")
            }));
        }
        said.join(" ")
    }
}

/// As peças de quem olha que tinham um caminho a andar, ficaram sem ordem e não estão no fim dele, que vem junto.
fn stopped<'a>(
    before: &'a View,
    after: &'a View,
    me: Option<u32>,
) -> impl Iterator<Item = (u32, Option<Point>)> + 'a {
    before.pieces.iter().filter_map(move |was| {
        if me.is_none() || Seat::owner(was) != me {
            return None;
        }
        let order = was.own.as_ref()?.order.as_ref()?;
        let path = match order {
            Order::GoAlong { path, .. } | Order::Use { path, .. } => path.as_slice(),
            Order::GoTo { dest, .. } => std::slice::from_ref(dest),
            _ => return None,
        };
        let &last = path.last()?;
        // o caminho que cruza um muro do mapa do grupo vem como o lugar da própria peça: não se sabe onde acaba, mas lá ela não
        // chega
        let end = path.iter().any(|&p| p != was.pos).then_some(last);
        let now = after.pieces.iter().find(|p| p.piece == was.piece)?;
        // quem chegou ao alcance da porta começou a ação nela, e não parou antes de nada
        let uses = end.is_none() || matches!(order, Order::Use { .. });
        let at_door = uses && now.own.as_ref()?.phase != Some(TimingPhase::Idle);
        (!at_door && halted(after, was.piece, end)).then_some((was.piece, end))
    })
}

/// A peça está sem ordem e fora do ponto `end`, se ele se sabe.
fn halted(now: &View, id: u32, end: Option<Point>) -> bool {
    now.pieces.iter().any(|p| {
        let idle = p.own.as_ref().is_some_and(|own| own.order.is_none());
        p.piece == id && idle && end.is_none_or(|end| !same_place(p.pos, end))
    })
}

/// O mesmo lugar, a menos do arredondamento ao centímetro.
fn same_place(a: Point, b: Point) -> bool {
    a.x().abs_diff(b.x()) <= 1 && a.y().abs_diff(b.y()) <= 1
}

#[cfg(test)]
pub(super) mod tests {
    use centelha_grid::Dir;
    use centelha_grid::board::batch::filter;
    use centelha_grid::board::view::{Audience, project};
    use centelha_grid::board::{Board, Owner, Piece, Role, apply, validate, wire};
    use centelha_grid::clock::{Action, ActionKind, Mode, Pace};
    use centelha_grid::door::{DoorAction, DoorUse};
    use centelha_grid::ground::Support;
    use centelha_grid::timing::Timing;

    use super::super::keep::{Ask, Keeper, Need, News};
    use super::*;
    use crate::orders::stop_intent;

    /// Uma sala de 20 por 10 m, com uma porta aberta em x = 1000, de y 250 a 350.
    const ROOM: &str = r#"{"version": 4, "nome": "m", "fonte": "Centelha", "licenca": "x", "largura": 2000, "altura": 1000,
        "regioes": [{"tipo": "piso", "pontos": [[0, 0], [2000, 0], [2000, 1000], [0, 1000]]}],
        "muros": [{"de": [1000, 0], "ate": [1000, 250], "espessura": 10, "tapa": true},
            {"de": [1000, 250], "ate": [1000, 350], "espessura": 10, "tipo": "porta", "estado": "aberta",
                "secreta": false, "quem_abre": "todos"},
            {"de": [1000, 350], "ate": [1000, 1000], "espessura": 10, "tapa": true}], "beiras": []}"#;

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    pub(in crate::player) fn body(pos: Point, owner: Owner) -> Piece {
        Piece {
            pos,
            radius: 25,
            facing: Dir::new(1, 0).unwrap(),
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

    /// O servidor de um lado, e a tela de quem joga com a peça 1 do outro: só o texto do lote passa.
    struct World {
        map: Map,
        board: Board,
        sent: View,
        keeper: Keeper,
        number: u64,
    }

    impl World {
        fn new(others: &[(u32, Point, bool)]) -> Self {
            Self::open(p(100, 300), others, true)
        }

        fn open(start: Point, others: &[(u32, Point, bool)], fight: bool) -> Self {
            Self::on(ROOM, start, others, fight)
        }

        /// No mapa `room`, que para o grupo é o [`ROOM`].
        fn on(room: &str, start: Point, others: &[(u32, Point, bool)], fight: bool) -> Self {
            let map = Map::from_json(room).unwrap();
            let mut board = Board::new(&map, Mode::Pgr);
            let mut put = vec![Intent::Place {
                piece: 1,
                body: body(start, Owner::Player(7)),
            }];
            put.extend(others.iter().map(|&(piece, at, hidden)| {
                let body = body(at, Owner::Master);
                if hidden {
                    Intent::PlaceHidden { piece, body }
                } else {
                    Intent::Place { piece, body }
                }
            }));
            let ids = std::iter::once(1).chain(others.iter().map(|o| o.0));
            if fight {
                put.push(Intent::Initiative {
                    rolls: ids.map(|id| (id, 12, 0)).collect(),
                });
            }
            for i in &put {
                for e in validate(&board, &map, Role::Master, i).unwrap() {
                    apply(&mut board, &map, &e).unwrap();
                }
            }
            let sent = project(&board, &map, Audience::Players, None);
            let seat = Seat::open(
                &wire::view_to_json(&sent).unwrap(),
                &wire::view_hash_text(&sent),
                ROOM,
                Some(7),
                vec![(3, "Lobo".to_owned())],
            )
            .unwrap();
            let at = Ask {
                batch: 0,
                names: 0,
                map: 1,
            };
            let mut keeper = Keeper::new(seat, at);
            keeper.take();
            Self {
                map,
                board,
                sent,
                keeper,
                number: 0,
            }
        }

        /// O gesto entra, e o lote dele chega à tela. Devolve o que ela diz.
        fn act(&mut self, i: &Intent) -> Option<String> {
            self.push(i);
            self.keeper.take()?.said
        }

        /// O gesto entra, e o lote dele chega à tela antes de ela desenhar.
        fn push(&mut self, i: &Intent) {
            self.push_as(Role::Master, i);
        }

        fn push_as(&mut self, role: Role, i: &Intent) {
            let events = validate(&self.board, &self.map, role, i).unwrap();
            for e in &events {
                apply(&mut self.board, &self.map, e).unwrap();
            }
            let was = Some(&self.sent);
            let (batch, now) = filter(was, &self.board, &self.map, Audience::Players, &events);
            self.sent = now;
            // o que não muda a vista não tem lote
            let Some(batch) = batch else { return };
            self.number += 1;
            let news = News::Batch {
                number: self.number,
                hash: wire::view_hash_text(&self.sent),
                names: 0,
                text: Some(wire::batch_to_json(&batch).unwrap()),
            };
            assert_eq!(self.keeper.hear(news), Need::Nothing);
        }

        /// As falas dos Ticks fechados, até `n`.
        fn ticks(&mut self, n: usize) -> Vec<String> {
            (0..n)
                .map(|_| self.act(&Intent::CloseTick).unwrap_or_default())
                .collect()
        }

        fn at(&self) -> Point {
            self.board.pieces().get(1).unwrap().pos
        }
    }

    fn walk(to: Point) -> Intent {
        let order = Order::GoAlong {
            path: vec![to],
            speed: 100,
            jump: false,
        };
        Intent::Order { piece: 1, order }
    }

    fn close() -> Intent {
        let order = Order::Use {
            wall: 1,
            what: DoorUse::Close,
            path: Vec::new(),
            speed: 100,
        };
        Intent::Order { piece: 1, order }
    }

    /// Os dois mundos: a mesma parada, com uma peça escondida à frente e com uma à vista. As falas são as mesmas, Tick a
    /// Tick, e a frase vem uma vez só.
    #[test]
    fn the_stop_says_the_same_with_and_without_a_hidden_piece_ahead() {
        let told = |hidden| {
            let mut w = World::new(&[(3, p(350, 300), hidden)]);
            assert_eq!(w.act(&walk(p(700, 300))), None);
            let said = w.ticks(6);
            (said, w.at())
        };
        let (with, without) = (told(true), told(false));
        assert_eq!(with, without);
        assert_eq!(with.0.iter().filter(|s| *s == STOPPED).count(), 1);
        assert!(with.0.iter().all(|s| s.is_empty() || s == STOPPED));
        assert!(with.1.x() < 350, "{:?}", with.1);
    }

    /// A ordem que cruza um muro do mapa do grupo vem sem o caminho, e a parada se diz igual. Os dois mundos: um muro inteiro, e o
    /// mesmo muro com uma porta secreta fechada.
    #[test]
    fn the_stop_at_a_wall_is_told_with_and_without_a_secret_door_in_it() {
        let whole = r#"{"de": [1000, 350], "ate": [1000, 1000], "espessura": 10, "tapa": true}"#;
        assert_eq!(ROOM.matches(whole).count(), 1);
        let gap = ROOM.replace(
            whole,
            r#"{"de": [1000, 350], "ate": [1000, 600], "espessura": 10, "tapa": true},
            {"de": [1000, 600], "ate": [1000, 700], "espessura": 10, "tipo": "porta", "estado": "fechada",
                "secreta": true, "quem_abre": "todos"},
            {"de": [1000, 700], "ate": [1000, 1000], "espessura": 10, "tapa": true}"#,
        );
        let told = |map: &str| {
            let mut w = World::on(map, p(800, 650), &[], true);
            assert_eq!(w.act(&walk(p(1300, 650))), None);
            (w.ticks(8), w.at())
        };
        let (wall, secret) = (told(ROOM), told(&gap));
        assert_eq!(wall, secret);
        assert_eq!(wall.0.iter().filter(|s| *s == STOPPED).count(), 1);
        assert!(wall.0.iter().all(|s| s.is_empty() || s == STOPPED));
        assert!(wall.1.x() < 1000, "{:?}", wall.1);
    }

    /// Fora da luta, os dois mundos: quem barra está escondido, ou à vista de quem dobra a porta. A peça para no mesmo lugar, e
    /// a frase é a mesma. Quem o grupo já vê antes de sair não corta nada: o servidor recusa a rota inteira.
    #[test]
    fn the_walk_cut_outside_the_fight_says_the_same() {
        let me = Role::Player(7);
        let go = |route: &[Point]| Intent::Move {
            piece: 1,
            expect: route[0],
            route: route.to_vec(),
        };
        let turn = [p(900, 300), p(1100, 300), p(1100, 900)];
        let walk = Trip::of(&go(&turn)).unwrap();
        let cut = |hidden| {
            let mut w = World::open(turn[0], &[(3, p(1100, 700), hidden)], false);
            assert!(w.keeper.seat().piece(3).is_none(), "{hidden}");
            assert_eq!(walk.stopped(w.keeper.seat()), None);
            w.push_as(me, &go(&turn));
            let draw = w.keeper.take().unwrap();
            assert_eq!(draw.said, None);
            assert_eq!(draw.seat.piece(3).is_some(), !hidden);
            (walk.stopped(&draw.seat), w.at())
        };
        assert_eq!(cut(true), cut(false));
        assert_eq!(cut(true).0, Some(true));

        // a rota inteira, e a peça que o Mestre pôs em outro lugar
        let mut w = World::open(turn[0], &[], false);
        w.push_as(me, &go(&turn));
        assert_eq!(walk.stopped(w.keeper.seat()), Some(false));
        w.push(&Intent::Reposition {
            piece: 1,
            to: p(300, 700),
        });
        assert_eq!(walk.stopped(w.keeper.seat()), Some(false));

        let ahead = go(&[p(100, 300), p(700, 300)]);
        let w = World::open(p(100, 300), &[(3, p(350, 300), false)], false);
        assert!(validate(&w.board, &w.map, me, &ahead).is_err());

        // a volta inteira acaba onde começou
        assert!(Trip::of(&go(&[turn[0], turn[1], turn[0]])).is_none());

        // com quem barra encostado, a peça nem sai: não vem lote, e não há o que concluir da vista
        let mut w = World::open(p(100, 300), &[(3, p(151, 300), true)], false);
        w.push_as(me, &ahead);
        assert_eq!((w.number, w.at()), (0, p(100, 300)));
        assert_eq!(Trip::of(&ahead).unwrap().stopped(w.keeper.seat()), None);
    }

    /// Dois e três lotes antes de a tela desenhar: vale o que ainda é verdade no último.
    #[test]
    fn what_is_no_longer_true_is_not_told() {
        let set = |to, piece| Intent::Reposition { piece, to };
        // a porta presa num Tick, e fechada no seguinte
        let door = |shut: bool| {
            let mut w = World::new(&[(3, p(1500, 300), false)]);
            w.act(&set(p(940, 300), 1));
            w.act(&close());
            w.act(&set(p(1010, 300), 3));
            w.ticks(1);
            w.push(&Intent::CloseTick);
            if shut {
                w.push(&set(p(1500, 300), 3));
                let door = Intent::Door {
                    piece: None,
                    wall: 1,
                    action: DoorAction::Close,
                };
                w.push(&door);
            }
            w.keeper.take().unwrap().said.unwrap()
        };
        assert_eq!(door(false), "A porta não fechou: Lobo está no vão.");
        assert_eq!(door(true), "");

        // a parada, e depois outra ordem ou a peça posta no ponto
        let stop = |after: Option<Intent>| {
            let mut w = World::new(&[(3, p(350, 300), true)]);
            w.act(&walk(p(700, 300)));
            for _ in 0..6 {
                w.push(&Intent::CloseTick);
            }
            if let Some(i) = after {
                w.push(&i);
            }
            w.keeper.take().unwrap().said.unwrap()
        };
        assert_eq!(stop(None), STOPPED);
        assert_eq!(stop(Some(walk(p(200, 100)))), "");
        assert_eq!(stop(Some(set(p(700, 300), 1))), "");
    }

    /// Quem chega ao fim do caminho, quem o Mestre para e a peça de outra pessoa não dão a frase.
    #[test]
    fn only_the_stop_of_the_own_piece_before_the_end_is_told() {
        let mut w = World::new(&[]);
        w.act(&walk(p(350, 300)));
        assert_eq!(w.ticks(5), vec![String::new(); 5]);
        assert_eq!(w.at(), p(350, 300));

        let mut w = World::new(&[]);
        w.act(&walk(p(700, 300)));
        w.ticks(1);
        w.act(&stop_intent(&w.board, 1).unwrap());
        assert_eq!(w.ticks(2), vec![String::new(); 2]);

        let mut w = World::new(&[(3, p(350, 300), false)]);
        w.act(&walk(p(700, 300)));
        w.keeper = Keeper::new(
            Seat {
                me: Some(8),
                ..w.keeper.seat().clone()
            },
            w.keeper.ask(),
        );
        assert_eq!(w.ticks(6), vec![String::new(); 6]);
    }

    /// A porta que não fechou: com a peça do vão à vista, o motivo. A escondida não segura a porta de quem o grupo comanda
    /// (é o motor que decide): ela fecha, como com o vão livre, e nada se diz.
    #[test]
    fn the_door_that_did_not_close_only_blames_who_is_seen() {
        let told = |gap: Option<bool>| {
            let who: Vec<_> = gap
                .map(|hidden| (3, p(1500, 300), hidden))
                .into_iter()
                .collect();
            let mut w = World::new(&who);
            w.act(&Intent::Reposition {
                piece: 1,
                to: p(940, 300),
            });
            w.act(&close());
            if gap.is_some() {
                w.act(&Intent::Reposition {
                    piece: 3,
                    to: p(1010, 300),
                });
            }
            let said = w.ticks(4).concat();
            (
                said,
                w.board.doors().get(1).unwrap().state == DoorState::Open,
            )
        };
        assert_eq!(told(None), (String::new(), false));
        let held = "A porta não fechou: Lobo está no vão.".to_owned();
        assert_eq!(told(Some(false)), (held, true));
        assert_eq!(told(Some(true)), told(None));
    }

    /// O golpe se diz no Tick dele, e só o de quem o grupo vê na fita.
    #[test]
    fn the_strike_is_told_only_for_who_is_on_the_board_of_the_group() {
        for hidden in [false, true] {
            let mut w = World::new(&[(3, p(600, 600), hidden)]);
            for (piece, windup) in [(1, 1), (3, 2)] {
                let action = Action {
                    timing: Timing::new(windup, 1, 1).unwrap(),
                    kind: ActionKind::Strike {
                        charge: false,
                        jumping: false,
                        off_hand_guard: false,
                        dual: false,
                        ranged: false,
                        reload: false,
                    },
                };
                w.act(&Intent::Declare { piece, action });
            }
            let said = w.ticks(3);
            assert_eq!(said[0], "Golpe da sua peça neste Tick: hora de rolar.");
            // a peça do Mestre que não é aliada não mostra a ação ao grupo, escondida ou não
            assert_eq!(said[1..], ["", ""], "{hidden}");
        }
    }

    /// O desfazer manda a vista inteira, e o que se dizia sai.
    #[test]
    fn the_whole_view_takes_the_words_back() {
        let mut since = Since {
            tick: true,
            stopped: vec![(1, Some(p(700, 300)))],
            held: Vec::new(),
        };
        let w = World::new(&[]);
        let whole = ViewBatch::Whole(w.sent.clone());
        assert!(since.add((&w.sent, &w.sent), &whole, &w.map, Some(7)));
        assert_eq!(since, Since::default());
    }
}
