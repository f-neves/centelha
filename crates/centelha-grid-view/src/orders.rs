//! As ordens de movimento que as peças do combate ainda têm (tarefa 145): o que a tela do Mestre e a do jogador mostram em
//! cada peça, e a ordem de parar. Quem desenha é o `web::orders`.
//!
//! Saem todas do `Board` da tela. O do jogador vem da vista do grupo, que já não traz a ordem de quem ele não vê, nem a que
//! mira uma peça fora da vista.

use centelha_grid::Point;
use centelha_grid::board::{Board, Intent};
use centelha_grid::tick::Order;

/// Uma ordem, pronta para mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// A peça.
    pub piece: u32,
    /// O rótulo da peça.
    pub name: String,
    /// O que ela vai fazer: "Vai andar", "Vai seguir Corvo".
    pub text: String,
    /// Por onde ela quer ir, a partir de onde está: os pontos do caminho.
    pub way: Vec<Point>,
    /// A peça que ela mira: a linha vai até onde ela está na tela.
    pub target: Option<u32>,
    /// Quem olha pode mandar parar.
    pub stops: bool,
}

/// As ordens do tabuleiro, em ordem de peça. A de caminho vazio é a de parar, e não aparece.
pub fn shown(
    board: &Board,
    label: &dyn Fn(u32) -> String,
    stops: &dyn Fn(u32) -> bool,
) -> Vec<Shown> {
    let one = |(&piece, order): (&u32, &Order)| {
        let (text, way, target) = match order {
            Order::GoAlong { path, .. } if path.is_empty() => return None,
            Order::GoAlong { path, .. } => ("Vai andar".to_owned(), path.clone(), None),
            Order::GoTo { dest, .. } => ("Vai andar".to_owned(), vec![*dest], None),
            Order::Follow { target, .. } => (
                format!("Vai seguir {}", label(*target)),
                Vec::new(),
                Some(*target),
            ),
            Order::Approach { target, .. } => (
                format!("Vai de encontro a {}", label(*target)),
                Vec::new(),
                Some(*target),
            ),
        };
        Some(Shown {
            piece,
            name: label(piece),
            text,
            way,
            target,
            stops: stops(piece),
        })
    };
    board.orders().iter().filter_map(one).collect()
}

/// A ordem de parar: o caminho vazio, que troca a ordem que a peça tinha. `None` se ela não tem nenhuma.
pub fn stop_intent(board: &Board, piece: u32) -> Option<Intent> {
    let speed = match board.orders().get(piece)? {
        Order::GoAlong { path, .. } if path.is_empty() => return None,
        Order::GoAlong { speed, .. }
        | Order::GoTo { speed, .. }
        | Order::Follow { speed, .. }
        | Order::Approach { speed, .. } => *speed,
    };
    let order = Order::GoAlong {
        path: Vec::new(),
        speed,
        jump: false,
    };
    Some(Intent::Order { piece, order })
}

#[cfg(test)]
#[cfg(feature = "mestre")]
mod tests {
    use super::*;
    use crate::mesa::Table;
    use crate::mesa::tests::{log_through, map};
    use centelha_grid::board::{Event, Role, apply, validate};
    use centelha_grid::clock::Mode;

    fn act(board: &mut Board, table: &Table, role: Role, intent: &Intent) -> Vec<Event> {
        let events = validate(board, table.map(), role, intent).unwrap();
        for e in &events {
            apply(board, table.map(), e).unwrap();
        }
        events
    }

    fn p(x: i32, y: i32) -> Point {
        Point::new(x, y).unwrap()
    }

    /// Cada tipo de ordem aparece com o texto e a linha dela; mandada parar, some, e a peça não sai do lugar.
    #[test]
    fn every_order_shows_until_it_is_stopped() {
        let table = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let mut board = table.board().clone();
        let label = |id: u32| format!("Peça {id}");
        let see = |b: &Board| shown(b, &label, &|id| id == 1);
        assert_eq!(stop_intent(&board, 1), None);
        let ids: Vec<u32> = table
            .ids()
            .into_iter()
            .filter(|&n| table.in_clock(n))
            .collect();
        let other = ids.iter().copied().find(|&n| n != 1).unwrap();
        let speed = 250;
        let path = vec![p(440, 300), p(450, 320)];
        let orders = [
            (
                Order::GoAlong {
                    path: path.clone(),
                    speed,
                    jump: true,
                },
                ("Vai andar".to_owned(), path, None),
            ),
            (
                Order::GoTo {
                    dest: p(450, 320),
                    speed,
                    jump: false,
                },
                ("Vai andar".to_owned(), vec![p(450, 320)], None),
            ),
            (
                Order::Follow {
                    target: other,
                    speed,
                },
                (format!("Vai seguir Peça {other}"), vec![], Some(other)),
            ),
            (
                Order::Approach {
                    target: other,
                    speed,
                    jump: false,
                },
                (
                    format!("Vai de encontro a Peça {other}"),
                    vec![],
                    Some(other),
                ),
            ),
        ];
        for (order, (text, way, target)) in orders {
            act(
                &mut board,
                &table,
                Role::Master,
                &Intent::Order { piece: 1, order },
            );
            let want = Shown {
                piece: 1,
                name: "Peça 1".to_owned(),
                text,
                way,
                target,
                stops: true,
            };
            assert_eq!(see(&board), [want]);
            let stop = stop_intent(&board, 1).unwrap();
            act(&mut board, &table, Role::Master, &stop);
            assert_eq!(see(&board), []);
            // já parada, não há o que parar
            assert_eq!(stop_intent(&board, 1), None);
        }
        let at = board.pieces().get(1).unwrap().pos;
        act(&mut board, &table, Role::Master, &Intent::CloseTick);
        assert_eq!(board.pieces().get(1).unwrap().pos, at);
    }

    /// A de outra peça aparece, sem o botão para quem não pode parar.
    #[test]
    fn who_cannot_stop_it_only_sees_it() {
        let table = Table::open(&map(), Mode::Pgr, &log_through(14)).unwrap();
        let mut board = table.board().clone();
        let order = Order::GoTo {
            dest: p(450, 320),
            speed: 100,
            jump: false,
        };
        act(
            &mut board,
            &table,
            Role::Master,
            &Intent::Order { piece: 1, order },
        );
        let all = shown(&board, &|n| n.to_string(), &|_| false);
        assert_eq!(
            all.iter().map(|o| (o.piece, o.stops)).collect::<Vec<_>>(),
            [(1, false)]
        );
    }
}
